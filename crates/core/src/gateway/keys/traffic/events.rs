//! A display receives only catalog names and request progress. Keep the
//! cursor, active requests and replay ring under the same short-lived lock.
use super::{Access, BodyError, Gateway, State, Traffic};
use crate::exchange::Parts;
use crate::exchange::{Body, IntoResponse, Response};
use crate::gateway::{failure, json_response, keys};
use bytes::Bytes;
use courierust::courierust_http::StatusCode;
use nextjson::{NsonSerialize, json};
use std::{borrow::Cow, collections::VecDeque, convert::Infallible, sync::Arc, time::Duration};
use tokio::{
    sync::{Notify, Semaphore, watch},
    time::Instant,
};

const KEEP: usize = 512;
const BEAT: Duration = Duration::from_secs(15);
const CHECK: Duration = Duration::from_secs(1);
const COALESCE: Duration = Duration::from_millis(50);

// A permission check covers only events already recorded when it began.
// Each connection has a separate watch channel so a slow writer cannot
// miss a revocation when the same key is enabled again later.
pub(super) struct Reader {
    key: String,
    policy: [u8; 32],
    checked: watch::Sender<Option<u64>>,
}

impl Reader {
    fn valid(&self, root: &std::path::Path, entries: &[keys::Entry]) -> bool {
        let Ok(Some(owner)) = keys::issue::authorized(root, entries, &self.key, self.policy) else {
            return false;
        };
        // Budget counters change without a change of the key policy digest.
        owner.issuer.is_none() && entries[owner.key].limits.is_empty()
    }

    fn publish(&self, sequence: Option<u64>) {
        self.checked.send_if_modified(|value| {
            if value.is_none() || *value == sequence {
                return false;
            }
            *value = sequence;
            true
        });
    }
}

#[derive(NsonSerialize)]
pub(super) struct Activity {
    id: String,
    pub(super) time: String,
    pub(super) agent: &'static str,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub(super) provider: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    attempt: u32,
    fallback: bool,
    phase: &'static str,
    #[njson(skip_serializing_if = "Option::is_none")]
    status: Option<u16>,
    failed: bool,
    ms: u64,
    #[njson(skip_serializing_if = "Option::is_none")]
    ttft_ms: Option<u64>,
}

impl Activity {
    pub(super) fn new(id: u64, agent: Option<&Cow<'static, str>>) -> Self {
        Self {
            id: id.to_string(),
            time: jiff::Timestamp::now().to_string(),
            // Unknown user agents can contain arbitrary client-supplied text.
            agent: match agent {
                Some(Cow::Borrowed(name)) => name,
                _ => "Other",
            },
            provider: None,
            model: None,
            attempt: 0,
            fallback: false,
            phase: "started",
            status: None,
            failed: false,
            ms: 0,
            ttft_ms: None,
        }
    }

    pub(super) fn attempt(&mut self, provider: &str, model: &str) {
        self.attempt += 1;
        self.fallback = self.attempt > 1;
        self.provider = Some(provider.to_owned());
        self.model = Some(model[..model.floor_char_boundary(512)].to_owned());
        self.phase = "attempt";
        self.status = None;
        self.failed = false;
        self.ms = 0;
        self.ttft_ms = None;
    }

    pub(super) fn first(&mut self, elapsed: Duration) {
        self.phase = "responding";
        self.ttft_ms = Some((elapsed.as_millis() as u64).max(1));
    }

    pub(super) fn completed(&mut self, status: u16, error: Option<BodyError>, ms: u64) {
        self.phase = "attempt_done";
        self.ms = ms;
        let cancelled = error == Some(BodyError::Cancelled) || status == 0;
        self.status = Some(if cancelled { 499 } else { status });
        self.failed = !cancelled && (status >= 400 || error.is_some());
    }

    pub(super) fn done(&mut self, outcome: Option<u16>, elapsed: Duration) {
        self.phase = "done";
        self.ms = elapsed.as_millis() as u64;
        self.status = Some(outcome.unwrap_or(499));
        self.failed = outcome.is_some_and(|s| s != 499 && (s >= 400 || self.failed));
    }
}

#[derive(Default)]
pub(super) struct Log {
    epoch: String,
    sequence: u64,
    frames: VecDeque<Bytes>,
}

impl Log {
    fn cursor(&self) -> String {
        format!("{}:{}", self.epoch, self.sequence)
    }

    fn parse(&self, cursor: &str) -> Option<u64> {
        let (epoch, value) = cursor.split_once(':')?;
        if self.epoch.is_empty()
            || epoch != self.epoch
            || !value.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let n = value.parse().ok()?;
        self.after(n).map(|_| n)
    }

    fn after(&self, n: u64) -> Option<usize> {
        let count = usize::try_from(self.sequence.checked_sub(n)?).ok()?;
        self.frames.len().checked_sub(count)
    }

    pub(super) fn push(&mut self, kind: &str, active: usize, route: &Activity, changed: &Notify) {
        // A reader must start with a snapshot. Until the first one, no
        // cursor can refer to a past event, so avoid all serialization.
        if self.epoch.is_empty() {
            return;
        }
        self.sequence += 1;
        let cursor = self.cursor();
        let data = json!({"cursor":cursor,"kind":kind,"active":active,"route":route});
        if self.frames.len() == KEEP {
            self.frames.pop_front();
        }
        self.frames.push_back(Bytes::from(format!(
            "id: {cursor}\nevent: route\ndata: {data}\n\n"
        )));
        changed.notify_waiters();
    }
}

impl State {
    pub(super) fn note(&mut self, id: u64, kind: &str, changed: &Notify) {
        self.events.push(
            kind,
            self.requests.len(),
            &self.requests[&id].activity,
            changed,
        );
    }
}

fn no_store(mut response: Response) -> Response {
    response.headers.insert(
        "cache-control".into(),
        courierust::courierust_http::HeaderValue::from_static("no-store"),
    );
    response
}

impl Traffic {
    fn monitor(
        self: &Arc<Self>,
        gw: &Gateway,
        access: &Access,
        seq: u64,
    ) -> (Arc<Reader>, watch::Receiver<Option<u64>>) {
        let (checked, changes) = watch::channel(Some(seq));
        let reader = Arc::new(Reader {
            key: access.id.clone(),
            policy: access.policy_id(),
            checked,
        });
        let mut readers = self.readers.lock().unwrap_or_else(|p| p.into_inner());
        let launch = readers.is_empty();
        readers.retain(|r| r.strong_count() > 0);
        readers.push(Arc::downgrade(&reader));
        if launch {
            let queue = gw.key_queue.clone();
            let root = gw.root.clone();
            let feed = self.clone();
            tokio::spawn(async move {
                loop {
                    let changed = feed.events_changed.notified();
                    let live = {
                        let mut readers = feed.readers.lock().unwrap_or_else(|p| p.into_inner());
                        let mut live = Vec::new();
                        readers.retain(|weak| {
                            if let Some(reader) = weak.upgrade()
                                && !reader.checked.is_closed()
                                && reader.checked.borrow().is_some()
                            {
                                live.push(reader);
                                true
                            } else {
                                false
                            }
                        });
                        if live.is_empty() {
                            return;
                        }
                        live
                    };
                    let seq = feed.lock().events.sequence;
                    let dir = root.clone();
                    let result = queue
                        .run(move || {
                            let entries = keys::load(&dir).ok();
                            for reader in live {
                                let valid = entries
                                    .as_ref()
                                    .is_some_and(|entries| reader.valid(&dir, entries));
                                reader.publish(valid.then_some(seq));
                            }
                        })
                        .await;
                    if result.is_err() {
                        let mut readers = feed.readers.lock().unwrap_or_else(|p| p.into_inner());
                        for reader in readers.drain(..).filter_map(|r| r.upgrade()) {
                            reader.checked.send_replace(None);
                        }
                        return;
                    };
                    tokio::select! {
                        _ = feed.shutdown.cancelled() => return,
                        _ = tokio::time::sleep(CHECK) => (),
                        _ = changed => tokio::time::sleep(COALESCE).await,
                    }
                }
            });
        }
        drop(readers);
        self.events_changed.notify_waiters();
        (reader, changes)
    }

    pub(in crate::gateway) fn routes(&self) -> Response {
        let mut state = self.lock();
        if state.events.epoch.is_empty() {
            let Ok(epoch) = super::super::random::<16>() else {
                return failure(StatusCode::SERVICE_UNAVAILABLE, "route cursor unavailable");
            };
            state.events.epoch = epoch;
        }
        let routes = state
            .requests
            .values()
            .map(|r| &r.activity)
            .collect::<Vec<_>>();
        let body = json!({"cursor":state.events.cursor(),"active":routes.len(),"routes":routes});
        drop(state);
        no_store(json_response(StatusCode::OK, &body))
    }

    pub(in crate::gateway) fn subscribe(
        self: &Arc<Self>,
        gw: &Gateway,
        access: &Arc<Access>,
        parts: &Parts,
    ) -> Response {
        static READERS: Semaphore = Semaphore::const_new(16);
        let cursor = parts
            .headers
            .get("last-event-id")
            .and_then(|v| v.to_str().ok())
            .filter(|v| !v.is_empty())
            .map(Cow::Borrowed)
            .or_else(|| {
                url::form_urlencoded::parse(parts.uri.query()?.as_bytes())
                    .find(|(k, _)| k == "after")
                    .map(|(_, v)| v)
            });
        let reset = json!({"error":"snapshot_required","snapshot":format!("{}/snapshot", parts.uri.path())});
        let Some(mut seq) = cursor.and_then(|c| self.lock().events.parse(&c)) else {
            return no_store(json_response(StatusCode::CONFLICT, &reset));
        };
        let Ok(slot) = READERS.try_acquire() else {
            return failure(StatusCode::TOO_MANY_REQUESTS, "route event streams busy");
        };
        let mut authorization = access.named().then(|| self.monitor(gw, access, seq));
        let feed = self.clone();
        let stream = async_stream::stream! {
            let _slot = slot;
            let mut beat = Instant::now() + BEAT;
            yield Ok::<_, Infallible>(Bytes::from_static(b": connected\n\n"));
            loop {
                if feed.shutdown.is_cancelled() { break; }
                let changed = feed.events_changed.notified();
                let checked = match &mut authorization {
                    Some((_, rx)) => match *rx.borrow_and_update() {Some(n) => n, None => break},
                    None => u64::MAX,
                };
                let next = {
                    let state = feed.lock();
                    let log = &state.events;
                    log.after(seq).map(|at| if seq < checked {log.frames.get(at).cloned()} else {None})
                };
                match next {
                    None => {
                        yield Ok(Bytes::from(format!("event: reset\ndata: {reset}\n\n")));
                        break;
                    }
                    Some(Some(frame)) => {
                        seq += 1;
                        yield Ok(frame);
                        continue;
                    }
                    Some(None) => (),
                }
                tokio::select! {
                    biased;
                    _ = feed.shutdown.cancelled() => break,
                    _ = async {
                        if let Some((_,rx)) = &mut authorization {let _ = rx.changed().await;}
                        else {changed.await;}
                    } => (),
                    _ = tokio::time::sleep_until(beat) => {
                        beat = Instant::now() + BEAT;
                        yield Ok(Bytes::from_static(b"event: heartbeat\ndata: {}\n\n"));
                    }
                }
            }
        };
        no_store(
            (
                [
                    ("content-type", "text/event-stream"),
                    ("x-accel-buffering", "no"),
                ],
                Body::from_stream(stream),
            )
                .into_response(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::StreamExt;

    #[tokio::test]
    async fn slow_display_resets_after_overflow_and_stays_revoked_after_reenable()
    -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let key = keys::manage(root, "add-read-only", "", "Display", vec![], vec![])?;
        let gw = crate::gateway::router(
            crate::config::load(root)?,
            "owner".into(),
            Default::default(),
            root,
        )?;
        let feed = &gw.traffic;
        let access = keys::authenticate(&gw, key["key"].as_str().unwrap().as_bytes())
            .await
            .unwrap();
        let owner = Arc::new(Access::default());
        let connect = || {
            assert_eq!(feed.routes().status, StatusCode::OK);
            Parts::new(
                courierust::courierust_http::Method::GET,
                format!(
                    "/v1/crabforge/route-events?after={}",
                    feed.lock().events.cursor()
                )
                .parse()
                .unwrap(),
            )
        };
        let push = || {
            feed.lock().events.push(
                "request_started",
                1,
                &Activity::new(1, None),
                &feed.events_changed,
            )
        };
        let original = connect();
        let mut slow = feed
            .subscribe(&gw, &owner, &original)
            .into_wire()
            .body
            .into_data_stream();
        assert!(slow.next().await.unwrap()?.starts_with(b": connected"));
        for _ in 0..=KEEP {
            push();
        }
        assert!(slow.next().await.unwrap()?.starts_with(b"event: reset\n"));
        assert!(slow.next().await.is_none());
        assert_eq!(
            feed.subscribe(&gw, &owner, &original).status,
            StatusCode::CONFLICT
        );
        let parts = connect();
        let mut named = feed
            .subscribe(&gw, &access, &parts)
            .into_wire()
            .body
            .into_data_stream();
        let mut active = feed
            .subscribe(&gw, &owner, &parts)
            .into_wire()
            .body
            .into_data_stream();
        assert!(named.next().await.unwrap()?.starts_with(b":"));
        assert!(active.next().await.unwrap()?.starts_with(b":"));
        let reader = feed.readers.lock().unwrap()[0].upgrade().unwrap();
        let mut checks = reader.checked.subscribe();
        push();
        tokio::time::timeout(Duration::from_secs(4), checks.changed()).await??;
        assert_eq!(
            *checks.borrow_and_update(),
            Some(feed.lock().events.sequence)
        );
        let id = key["id"].as_str().unwrap();
        keys::manage(root, "off", id, "", vec![], vec![])?;
        push();
        tokio::time::timeout(Duration::from_secs(4), checks.changed()).await??;
        assert_eq!(*checks.borrow(), None);
        keys::manage(root, "on", id, "", vec![], vec![])?;
        push();
        assert!(named.next().await.is_none());
        assert!(active.next().await.unwrap()?.starts_with(b"id: "));
        gw.stop_streams();
        assert!(active.next().await.is_none());
        Ok(())
    }

    #[test]
    fn cursor_covers_exactly_the_retained_interval_in_its_own_epoch() {
        let mut log = Log {
            epoch: "running".into(),
            ..Default::default()
        };
        let changed = Notify::new();
        let route = Activity::new(1, None);
        let initial = log.cursor();
        for _ in 0..KEEP {
            log.push("request_started", 1, &route, &changed);
        }
        assert_eq!(log.parse(&initial), Some(0));
        log.push("request_finished", 0, &route, &changed);
        assert!(log.parse(&initial).is_none());
        assert_eq!(log.parse("running:1"), Some(1));
        assert!(log.parse("other:1").is_none());
        assert!(log.parse(&format!("running:{}", KEEP + 2)).is_none());
        assert_eq!(log.after(log.sequence), Some(KEEP));
        assert!(log.frames[0].starts_with(b"id: running:2\n"));
    }
}
