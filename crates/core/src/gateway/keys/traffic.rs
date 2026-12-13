//! Per-gateway admission and activity. One ticket spans all retries and the
//! response body. Internal classification runs under the original ticket.
use super::{Access, Entry, Gateway, MAX_KEYS};
use crate::exchange::Response;
use crate::gateway::{Api, Caller, decision, json_response, lanes};
use crate::usage::BodyError;
use courierust::courierust_http::{HeaderMap, StatusCode};
use nextjson::{Decoder, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::{sync::Notify, time::Instant};
use tokio_util::sync::CancellationToken;

mod events;

const IDLE: Duration = Duration::from_secs(30 * 60);
pub(in crate::gateway) type Session = [u8; 32];

impl Access {
    fn owners(&self) -> impl Iterator<Item = &Self> {
        std::iter::once(self).chain(self.issuer.as_deref())
    }

    pub(super) fn effective_cap(&self, cap: fn(&Self) -> Option<u16>) -> Option<u16> {
        self.owners().filter_map(cap).min()
    }

    pub(in crate::gateway) fn tracks_sessions(&self, provider_sessions: bool) -> bool {
        provider_sessions || self.effective_cap(|k| k.max_sessions).is_some()
    }
}

// Read only the opening turn. Never build a second JSON tree for long
// multimodal requests, and never store a prompt in the activity registry.
fn opening(body: &[u8]) -> nextjson::Result<&[u8]> {
    let mut d = Decoder::new(body);
    d.begin_object()?;
    while let Some(field) = d.object_key()? {
        if matches!(field.as_ref(), "messages" | "contents" | "input" | "prompt") {
            let start = d.save().pos();
            if !body[start..].trim_ascii_start().starts_with(b"[") {
                d.skip_value()?;
                return Ok(body[start..d.save().pos()].trim_ascii());
            }
            d.begin_array()?;
            while d.array_has_more()? {
                let start = d.save().pos();
                d.skip_value()?;
                let item = body[start..d.save().pos()].trim_ascii();
                if let Some(content) = message_content(item)? {
                    return Ok(content);
                }
                if !d.array_entry_sep()? {
                    break;
                }
            }
            break;
        }
        d.skip_value()?;
        if !d.object_entry_sep()? {
            break;
        }
    }
    Ok(body)
}

fn message_content(item: &[u8]) -> nextjson::Result<Option<&[u8]>> {
    if !item.starts_with(b"{") {
        return Ok(Some(item));
    }
    let mut d = Decoder::new(item);
    d.begin_object()?;
    let mut content = item;
    while let Some(key) = d.object_key()? {
        match key.as_ref() {
            "role" => {
                if matches!(d.string()?.as_ref(), "system" | "developer") {
                    return Ok(None);
                }
            }
            "content" | "parts" => {
                let start = d.save().pos();
                d.skip_value()?;
                content = item[start..d.save().pos()].trim_ascii();
            }
            _ => d.skip_value()?,
        }
        if !d.object_entry_sep()? {
            break;
        }
    }
    Ok(Some(content))
}

pub(in crate::gateway) fn named_session(
    caller: &Caller<'_>,
    headers: &HeaderMap,
) -> Option<Session> {
    let name = headers
        .get("x-codex-parent-thread-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(caller.native_session)
        .or(caller.session)?;
    Some(
        Sha256::new()
            .chain_update(caller.agent.as_deref().unwrap_or_default())
            .chain_update(b"\0id\0")
            .chain_update(&name.as_bytes()[..name.len().min(128)])
            .finalize()
            .into(),
    )
}

pub(in crate::gateway) fn conversation(
    caller: &Caller<'_>,
    api: Api<'_>,
    headers: &HeaderMap,
    body: &[u8],
    provider_sessions: bool,
) -> Option<Session> {
    if !caller.access.tracks_sessions(provider_sessions)
        || api.format().is_none()
            && !matches!(
                api,
                Api::Responses("responses/compact") | Api::Chat(decision::SYSTEM_ONE)
            )
    {
        return None;
    }
    if let Some(id) = named_session(caller, headers) {
        return Some(id);
    }
    let mut hash = Sha256::new().chain_update(caller.agent.as_deref().unwrap_or_default());
    if let Some(opening) = caller.vision_opening {
        hash.update(b"\0vision\0");
        hash.update(opening);
    } else {
        hash.update(b"\0opening\0");
        let first = opening(body).unwrap_or(body);
        // Some clients reserialize the first user message on later turns.
        // Normalize escapes for ordinary text without copying large uploads.
        if first.len() <= 64 * 1024
            && first.starts_with(b"\"")
            && let Ok(text) = Decoder::new(first).string()
        {
            hash.update(text.as_bytes());
        } else {
            hash.update(first);
        }
    }
    Some(hash.finalize().into())
}

#[derive(Default)]
struct Seen {
    active: usize,
    last: Option<Instant>,
}

#[derive(Default)]
pub(in crate::gateway) struct Conversations {
    seen: HashMap<Session, Seen>,
    next_expiry: Option<Instant>,
}

impl Conversations {
    pub(in crate::gateway) fn prune(&mut self, now: Instant) {
        // A queue wake can inspect many accounts. Scan the idle set only
        // when the earliest possible expiry has actually been reached.
        if self.next_expiry.is_none_or(|at| at > now) {
            return;
        }
        self.next_expiry = None;
        self.seen.retain(|_, v| {
            if v.active > 0 {
                return true;
            }
            let Some(at) = v.last.map(|last| last + IDLE).filter(|at| *at > now) else {
                return false;
            };
            self.next_expiry = Some(self.next_expiry.map_or(at, |old| old.min(at)));
            true
        });
    }

    pub(in crate::gateway) fn full(&self, session: Session, cap: u16) -> bool {
        self.seen.len() >= usize::from(cap) && !self.seen.contains_key(&session)
    }

    pub(in crate::gateway) fn contains(&self, session: &Session) -> bool {
        self.seen.contains_key(session)
    }

    pub(in crate::gateway) fn enter(&mut self, id: Session) {
        self.seen.entry(id).or_default().active += 1;
    }

    pub(in crate::gateway) fn leave(&mut self, id: Session, answered: bool) {
        let Some(seen) = self.seen.get_mut(&id) else {
            return;
        };
        seen.active -= 1;
        if answered {
            seen.last = Some(Instant::now());
        }
        if seen.active == 0 {
            if let Some(last) = seen.last {
                let at = last + IDLE;
                self.next_expiry = Some(self.next_expiry.map_or(at, |old| old.min(at)));
            } else {
                self.seen.remove(&id);
            }
        }
    }

    pub(in crate::gateway) fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}

struct Request {
    access: Arc<Access>,
    model: String,
    session: Option<String>,
    conversation: Option<Session>,
    activity: events::Activity,
    attempt_id: u64,
    outcome: Option<u16>,
    answered: bool,
    since: Instant,
    slot: Slot,
    queued_ms: u64,
}

#[derive(PartialEq, Eq)]
enum Slot {
    Waiting(Instant),
    Granted,
    Committed,
}

#[derive(Default)]
struct State {
    next: u64,
    requests: BTreeMap<u64, Request>,
    caps: HashMap<String, u16>,
    sessions: HashMap<String, Conversations>,
    events: events::Log,
}

impl State {
    fn enter(&mut self, access: &Access, session: Session, now: Instant) -> Result<(), u16> {
        for owner in access.owners() {
            let Some(cap) = owner.max_sessions else {
                continue;
            };
            if let Some(seen) = self.sessions.get_mut(&owner.id) {
                seen.prune(now);
                if seen.full(session, cap) {
                    return Err(cap);
                }
            }
        }
        for owner in access.owners().filter(|k| k.max_sessions.is_some()) {
            let sessions = match self.sessions.get_mut(&owner.id) {
                Some(sessions) => sessions,
                None => self.sessions.entry(owner.id.clone()).or_default(),
            };
            sessions.enter(session);
        }
        Ok(())
    }

    fn leave(&mut self, access: &Access, id: Session, answered: bool) {
        for owner in access.owners().filter(|k| k.max_sessions.is_some()) {
            let Some(map) = self.sessions.get_mut(&owner.id) else {
                continue;
            };
            map.leave(id, answered);
            if map.is_empty() {
                self.sessions.remove(&owner.id);
            }
        }
    }

    // The gateway's body permits bound this set. Grant both slots together
    // in arrival order, skipping a child already at its independent cap.
    fn promote(&mut self, arriving: Option<u64>) -> bool {
        let now = Instant::now();
        let mut granted = false;
        let mut changes = Vec::new();
        let mut running = HashMap::<&str, u16>::new();
        for r in self.requests.values().filter(|r| r.slot == Slot::Committed) {
            for key in r.access.owners().filter(|k| k.named()) {
                *running.entry(&key.id).or_default() += 1;
            }
        }
        for (id, r) in &self.requests {
            if r.slot == Slot::Committed {
                continue;
            }
            if r.access.owners().any(|k| {
                self.caps
                    .get(&k.id)
                    .is_some_and(|&max| running.get(k.id.as_str()).copied().unwrap_or(0) >= max)
            }) {
                if r.slot == Slot::Granted {
                    changes.push((*id, Slot::Waiting(now)));
                }
                continue;
            }
            if matches!(r.slot, Slot::Waiting(_)) {
                changes.push((*id, Slot::Granted));
            }
            for key in r.access.owners().filter(|k| k.named()) {
                *running.entry(&key.id).or_default() += 1;
            }
        }
        for (id, slot) in changes {
            let r = self.requests.get_mut(&id).unwrap();
            if let Slot::Waiting(since) = r.slot {
                granted = true;
                if Some(id) != arriving {
                    r.queued_ms += (now.duration_since(since).as_millis() as u64).max(1);
                }
            }
            r.slot = slot;
        }
        granted
    }
}

#[derive(Default)]
pub(in crate::gateway) struct Traffic {
    state: Mutex<State>,
    changed: Notify,
    events_changed: Notify,
    readers: Mutex<Vec<std::sync::Weak<events::Reader>>>,
    pub(in crate::gateway) shutdown: CancellationToken,
}

pub(in crate::gateway) struct Ticket {
    traffic: Arc<Traffic>,
    id: u64,
}

pub(in crate::gateway) enum Refusal {
    Full(u16),
    Revoked,
}

impl Refusal {
    pub(in crate::gateway) fn response(self, api: Api<'_>) -> Response {
        match self {
            Self::Full(max) => full(api, max),
            Self::Revoked => super::denied(api),
        }
    }
}

impl Traffic {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    // Registry reads are serialized by the key queue. Rebalance only
    // uncommitted requests. Already dispatched streams keep their places.
    pub(super) fn update(&self, keys: &[Entry]) {
        let mut state = self.lock();
        if state.sessions.len() >= MAX_KEYS {
            let live = keys
                .iter()
                .map(|k| k.id.as_str())
                .collect::<std::collections::HashSet<_>>();
            state.sessions.retain(|key, _| live.contains(key.as_str()));
        }
        let caps = keys
            .iter()
            .filter_map(|k| Some((&k.id, k.max_concurrency?)));
        if caps.clone().count() == state.caps.len()
            && caps.clone().all(|(id, n)| state.caps.get(id) == Some(&n))
        {
            return;
        }
        state.caps = caps.map(|(id, n)| (id.clone(), n)).collect();
        if state.promote(None) {
            drop(state);
            self.changed.notify_waiters();
        }
    }

    pub(in crate::gateway) fn start(
        self: &Arc<Self>,
        caller: &Caller<'_>,
        model: &str,
        session: Option<Session>,
    ) -> Result<Arc<Ticket>, Refusal> {
        let access = &caller.access;
        let since = Instant::now();
        let id = {
            let mut state = self.lock();
            let capped = access.owners().any(|k| state.caps.contains_key(&k.id));
            if let Some(session) = session
                && let Err(cap) = state.enter(access, session, since)
            {
                return Err(Refusal::Full(cap));
            }
            state.next += 1;
            let id = state.next;
            state.requests.insert(
                id,
                Request {
                    access: access.clone(),
                    model: model.to_owned(),
                    activity: events::Activity::new(id, caller.agent.as_ref()),
                    attempt_id: 0,
                    outcome: None,
                    answered: false,
                    session: caller.session.map(str::to_owned),
                    conversation: session,
                    since,
                    slot: if capped {
                        Slot::Waiting(since)
                    } else if access.named() {
                        Slot::Granted
                    } else {
                        Slot::Committed
                    },
                    queued_ms: 0,
                },
            );
            if capped {
                state.promote(Some(id));
            }
            state.note(id, "request_started", &self.events_changed);
            id
        };
        Ok(Arc::new(Ticket {
            traffic: self.clone(),
            id,
        }))
    }

    pub(in crate::gateway) fn snapshot(&self, access: &Access, lanes: &lanes::Lanes) -> Response {
        let global = access.may_observe_routes();
        let state = self.lock();
        let mut waiting = 0;
        let mut active = Vec::new();
        let mut keys = BTreeMap::<&str, lanes::Counts>::new();
        let lanes::View { data, requests } = lanes.view(access);
        for (id, r) in &state.requests {
            if !global && r.access.id != access.id {
                continue;
            }
            waiting += usize::from(matches!(r.slot, Slot::Waiting(_)));
            for key in r
                .access
                .owners()
                .filter(|k| !access.named() || k.id == access.id)
            {
                if let Some(&cap) = state.caps.get(&key.id) {
                    let lane = keys.entry(&key.id).or_default();
                    lane.limit = cap;
                    if matches!(r.slot, Slot::Waiting(_)) {
                        lane.waiting += 1;
                    } else {
                        lane.busy += 1;
                    }
                }
            }
            let mut row = json!({"id":id,"model":r.model,"agent":r.activity.agent,"started":r.activity.time,
                "ms":r.since.elapsed().as_millis() as u64});
            let fields = row.as_object_mut().unwrap();
            if matches!(r.slot, Slot::Waiting(_)) {
                fields.insert("phase".into(), json!("slot"));
            } else if let Some((phase, _)) = requests.get(id) {
                fields.insert("phase".into(), json!(phase));
                waiting += usize::from(*phase != "upstream");
            }
            if global
                && let Some(provider) = requests
                    .get(id)
                    .map(|(_, p)| p)
                    .or(r.activity.provider.as_ref())
            {
                fields.insert("provider".into(), json!(provider));
            }
            if !access.named()
                && let Some(session) = &r.session
            {
                fields.insert("session".into(), json!(session));
            }
            active.push(row);
        }
        let body = json!({"object":"concurrency","requests":active.len(),"waiting":waiting,"tools":0,"data":data,"keys":keys,"active":active});
        drop(state);
        // This gateway does not park a Claude subscription turn between
        // a tool call and its result. There are no pending tool turns.
        let mut response = json_response(StatusCode::OK, &body);
        response.headers.insert(
            "cache-control".into(),
            courierust::courierust_http::HeaderValue::from_static("no-store"),
        );
        response
    }
}

impl Ticket {
    pub(in crate::gateway) fn id(&self) -> u64 {
        self.id
    }

    pub(in crate::gateway) async fn wait(
        &self,
        gw: &Gateway,
        access: &Access,
    ) -> Result<(), Refusal> {
        let mut check = Instant::now() + Duration::from_secs(2);
        loop {
            let wake = self.traffic.changed.notified();
            if !matches!(
                self.traffic.lock().requests[&self.id].slot,
                Slot::Waiting(_)
            ) {
                return Ok(());
            }
            if Instant::now() >= check {
                if !access.can_publish(gw).await {
                    return Err(Refusal::Revoked);
                }
                check = Instant::now() + Duration::from_secs(2);
                continue;
            }
            tokio::select! {
                _ = self.traffic.shutdown.cancelled() => return Err(Refusal::Revoked),
                _ = tokio::time::sleep_until(check) => (),
                _ = wake => (),
            }
        }
    }

    pub(super) fn commit(&self, keys: &[Entry]) -> bool {
        self.traffic.update(keys);
        let mut state = self.traffic.lock();
        let Some(request) = state.requests.get_mut(&self.id) else {
            return false;
        };
        if matches!(request.slot, Slot::Waiting(_)) {
            return false;
        }
        request.slot = Slot::Committed;
        true
    }

    pub(in crate::gateway) fn routed(&self, attempt: u64, provider: &str, model: &str) -> u64 {
        let mut state = self.traffic.lock();
        let Some(r) = state.requests.get_mut(&self.id) else {
            return 0;
        };
        r.attempt_id = attempt;
        r.activity.attempt(provider, model);
        let queued = std::mem::take(&mut r.queued_ms);
        state.note(self.id, "attempt_started", &self.traffic.events_changed);
        queued
    }

    pub(in crate::gateway) fn first(&self, attempt: u64, first: Duration) {
        let mut state = self.traffic.lock();
        if let Some(r) = state.requests.get_mut(&self.id)
            && r.attempt_id == attempt
        {
            r.activity.first(first);
            state.note(self.id, "first_content", &self.traffic.events_changed);
        }
    }

    pub(in crate::gateway) fn completed(
        &self,
        attempt: u64,
        status: u16,
        error: Option<BodyError>,
        elapsed_ms: u64,
    ) {
        let mut state = self.traffic.lock();
        if let Some(r) = state.requests.get_mut(&self.id)
            && r.attempt_id == attempt
        {
            r.answered = (200..300).contains(&status) && error.is_none();
            if r.answered {
                r.outcome.get_or_insert(status);
            }
            r.activity.completed(status, error, elapsed_ms);
            state.note(self.id, "attempt_finished", &self.traffic.events_changed);
        }
    }

    pub(in crate::gateway) fn status(&self, status: u16) {
        if let Some(r) = self.traffic.lock().requests.get_mut(&self.id) {
            r.outcome = Some(status);
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let mut state = self.traffic.lock();
        if let Some(mut r) = state.requests.remove(&self.id) {
            if let Some(session) = r.conversation {
                state.leave(
                    &r.access,
                    session,
                    r.answered && r.outcome.is_some_and(|s| (200..300).contains(&s)),
                );
            }
            r.activity.done(r.outcome, r.since.elapsed());
            let active = state.requests.len();
            state.events.push(
                "request_finished",
                active,
                &r.activity,
                &self.traffic.events_changed,
            );
        }
        if state
            .requests
            .values()
            .any(|r| matches!(r.slot, Slot::Waiting(_)))
            && state.promote(None)
        {
            drop(state);
            self.traffic.changed.notify_waiters();
        }
    }
}

fn full(api: Api<'_>, max: u16) -> Response {
    let message = format!(
        "Active conversation limit reached ({max}). Continue an existing conversation or wait until one has been idle for 30 minutes."
    );
    let error = json!({"type":"rate_limit_error","code":"gateway_key_sessions","message":message});
    let body = match api {
        Api::Messages(_) => json!({"type":"error","error":error}),
        Api::Gemini(_) => {
            json!({"error":{"code":429,"status":"RESOURCE_EXHAUSTED","message":message,"reason":"gateway_key_sessions"}})
        }
        _ => json!({"error":error}),
    };
    let mut response = json_response(StatusCode::TOO_MANY_REQUESTS, &body);
    response.headers.insert(
        "x-should-retry".into(),
        courierust::courierust_http::HeaderValue::from_static("false"),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_admission_is_atomic_and_idle_time_starts_after_completion() {
        let mut state = State::default();
        let key = Access {
            id: "child".into(),
            max_sessions: Some(2),
            issuer: Some(Box::new(Access {
                id: "parent".into(),
                max_sessions: Some(1),
                ..Default::default()
            })),
            ..Default::default()
        };
        let now = Instant::now();
        let a = [1; 32];
        let b = [2; 32];
        state.enter(&key, a, now).unwrap();
        state.enter(&key, a, now).unwrap();
        state.leave(&key, a, true);
        assert_eq!(state.enter(&key, b, now + IDLE * 2), Err(1));
        assert_eq!(state.sessions["child"].seen.len(), 1);
        state.leave(&key, a, true);
        let last = state.sessions["parent"].seen[&a].last.unwrap();
        assert_eq!(
            state.enter(&key, b, last + IDLE - Duration::from_secs(1)),
            Err(1)
        );
        state.enter(&key, b, last + IDLE).unwrap();
        state.leave(&key, b, false);
        assert!(state.sessions.is_empty());
    }

    #[test]
    fn unnamed_turns_follow_the_opening_message_across_repeated_history() {
        let headers = HeaderMap::new();
        let caller = Caller::new(
            None,
            &headers,
            Arc::new(Access {
                max_sessions: Some(1),
                ..Default::default()
            }),
        );
        let id = |body| {
            conversation(
                &caller,
                Api::Chat("chat/completions"),
                &headers,
                body,
                false,
            )
        };
        let first = id(br#"{"messages":[{"role":"system","content":"rules"},{"role":"user","content":"hello"}]}"#);
        assert!(first.is_some());
        assert_eq!(
            first,
            id(br#"{ "messages": [ { "content": "he\u006clo", "role": "user" } ] }"#)
        );
        assert_eq!(first, id(br#"{"messages":[{"role":"user","content":"hello"},{"role":"assistant","content":"response"}]}"#));
        assert_ne!(
            first,
            id(br#"{"messages":[{"role":"user","content":"other"}]}"#)
        );
        assert_eq!(opening(br#"{"input": "plain"}"#).unwrap(), br#""plain""#);
        let mut parent = HeaderMap::new();
        parent.insert("x-codex-parent-thread-id".into(), "parent".into());
        let parent_id =
            |body| conversation(&caller, Api::Responses("responses"), &parent, body, false);
        assert_eq!(parent_id(b"first"), parent_id(b"other"));
        assert!(conversation(&caller, Api::Chat("embeddings"), &parent, b"{}", false).is_none());
    }
}
