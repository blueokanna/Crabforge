use super::{Conversation, Preview, Proposal, infer, model_gateway, prepare, publish};
use crate::{agents::NativeAgent, config, memory::on_disk_while, sessions};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    fs::{self, File, TryLockError},
    io::ErrorKind,
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const STATE: &str = "memory-distillation.json";
const MAX_STATE: usize = 256 * 1024;
const MAX_SESSIONS: usize = 400;
const PER_HOUR: usize = 30;
const QUIET: i64 = 30 * 60;
const HOUR: i64 = 60 * 60;

#[derive(Default, NsonDeserialize, NsonSerialize)]
pub struct State {
    options: Option<Options>,
    last: Option<Report>,
    done: BTreeMap<String, String>,
}

#[derive(Clone, PartialEq, NsonDeserialize, NsonSerialize)]
struct Options {
    model: String,
    days: i16,
    enabled_at: String,
    #[njson(default, skip_serializing_if = "String::is_empty")]
    revision: String,
}

#[derive(Clone, NsonDeserialize, NsonSerialize)]
pub struct Report {
    started: i64,
    finished: Option<i64>,
    model: String,
    #[njson(default)]
    attempted: usize,
    read: usize,
    proposed: usize,
    unreadable: usize,
    error: Option<String>,
}

impl State {
    fn load(dir: &Path) -> Result<Self> {
        let bytes = match config::read_limited(&dir.join(STATE), MAX_STATE) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error.into()),
        };
        nextjson::from_slice(&bytes)
            .map_err(anyhow::Error::msg)
            .context("read memory distillation state")
    }

    fn save(&self, dir: &Path) -> Result<()> {
        let bytes = nextjson::to_vec(self).map_err(anyhow::Error::msg)?;
        ensure!(
            bytes.len() <= MAX_STATE,
            "memory distillation state exceeds its size limit"
        );
        config::replace_contents(&dir.join(STATE), &bytes, None)
    }
}

pub(in crate::memory) fn open_lock(dir: &Path, name: &str) -> Result<File> {
    fs::create_dir_all(dir)?;
    Ok(File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(name))?)
}

fn state_lock(dir: &Path, active: Option<&dyn Fn() -> bool>) -> Result<(File, bool)> {
    let guard = open_lock(dir, "memory-distillation.lock")?;
    let waited = match guard.try_lock() {
        Ok(()) => false,
        Err(TryLockError::WouldBlock) => {
            config::acquire_lock(&guard, active)?;
            true
        }
        Err(error) => return Err(error.into()),
    };
    ensure!(
        active.is_none_or(|check| check()),
        "memory distillation cancelled"
    );
    Ok((guard, waited))
}

pub fn status(dir: &Path) -> Result<State> {
    State::load(dir)
}

pub fn configure(dir: &Path, model: Option<&str>, days: i16) -> Result<State> {
    let options = if let Some(model) = model {
        let model = model.trim();
        ensure!(
            !model.is_empty() && model.len() <= 512 && !model.chars().any(char::is_control),
            "choose a valid model or group route"
        );
        ensure!(
            matches!(days, -1 | 7 | 30 | 90 | 365),
            "choose 7, 30, 90, 365, or -1 days"
        );
        Some(Options {
            model: model.into(),
            days,
            enabled_at: OffsetDateTime::now_utc().format(&Rfc3339)?,
            revision: crate::memory::schedule_revision()?,
        })
    } else {
        None
    };
    let _guard = state_lock(dir, None)?;
    let mut state = State::load(dir)?;
    state.options = options;
    state.last = None;
    state.save(dir)?;
    Ok(state)
}

pub(crate) async fn hourly(dir: &Path) {
    let mut interval = tokio::time::interval(Duration::from_secs(60));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        if let Err(error) = run_at(dir, OffsetDateTime::now_utc().unix_timestamp(), false).await {
            eprintln!("Memory distillation: {error:#}");
        }
    }
}

pub async fn run(dir: &Path) -> Result<Report> {
    run_at(dir, OffsetDateTime::now_utc().unix_timestamp(), true)
        .await?
        .context("automatic distillation is disabled, was stopped, or is already running")
}

struct Run {
    _guard: File,
    options: Options,
    done: BTreeMap<String, String>,
}

fn begin(
    dir: &Path,
    now: i64,
    manual: bool,
    active: &dyn Fn() -> bool,
) -> Result<Option<(Arc<Run>, Report)>> {
    if State::load(dir)?.options.is_none() {
        return Ok(None);
    }
    let guard = open_lock(dir, "memory-distillation.run.lock")?;
    match guard.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(error) => return Err(error.into()),
    }

    let (options, report, done) = {
        let _guard = state_lock(dir, Some(active))?;
        let mut state = State::load(dir)?;
        let Some(options) = state.options.clone() else {
            return Ok(None);
        };
        let recent = state
            .last
            .filter(|last| !manual && last.started > now.saturating_sub(HOUR));
        let report = match recent {
            Some(last) if last.finished.is_some() => return Ok(None),
            Some(last) => last,
            None => Report {
                started: now,
                finished: None,
                model: options.model.clone(),
                attempted: 0,
                read: 0,
                proposed: 0,
                unreadable: 0,
                error: None,
            },
        };
        state.last = Some(report.clone());
        state.save(dir)?;
        (options, report, state.done)
    };
    Ok(Some((
        Arc::new(Run {
            _guard: guard,
            options,
            done,
        }),
        report,
    )))
}

struct Checkpoint<'a> {
    dir: &'a Path,
    options: &'a Options,
    report: &'a mut Report,
    active: &'a dyn Fn() -> bool,
}

impl Checkpoint<'_> {
    // Read transcripts outside the settings lock. If a writer made us wait,
    // check for revocation first, then repeat validation without the lock.
    fn save<V, T>(
        self,
        mut verify: impl FnMut() -> Result<V>,
        update: impl FnOnce(&mut State, &mut Report, V) -> Result<T>,
    ) -> Result<Option<T>> {
        loop {
            let verified = verify()?;
            let (_guard, waited) = state_lock(self.dir, Some(self.active))?;
            let mut state = State::load(self.dir)?;
            if state.options.as_ref() != Some(self.options) {
                return Ok(None);
            }
            if waited {
                continue;
            }
            let result = update(&mut state, self.report, verified)?;
            state.last = Some(self.report.clone());
            state.save(self.dir)?;
            return Ok(Some(result));
        }
    }

    fn reserve(
        self,
        scan: &mut Scan,
        latest: Option<BTreeSet<String>>,
        initialized: bool,
    ) -> Result<Option<()>> {
        let (dir, active) = (self.dir, self.active);
        // Discovery and reservation run on one worker. Only gateway setup
        // or a competing settings writer can introduce a wait between them.
        let mut fresh = !initialized;
        let Some(verified) = self.save(
            || {
                let Some(review) = &scan.ready else {
                    return Ok(false);
                };
                Ok(std::mem::take(&mut fresh)
                    || review
                        .source
                        .reviewed(dir, &review.preview.revision, active)?
                        .is_some())
            },
            |state, report, verified| {
                if let Some(latest) = latest {
                    state.done.retain(|key, _| latest.contains(key));
                }
                state.done.extend(scan.short.drain(..));
                report.unreadable += scan.unreadable;
                if verified {
                    report.attempted += 1;
                }
                Ok(verified)
            },
        )?
        else {
            return Ok(None);
        };
        if !verified {
            scan.ready = None;
        }
        Ok(Some(()))
    }

    fn record(self, review: Review, proposals: Vec<Proposal>) -> Result<Option<()>> {
        let (dir, active) = (self.dir, self.active);
        let pending = prepare(dir, &review.preview, proposals, active)?;
        // Verify after the duplicate scan and any waits. A changed source
        // must not be marked complete, even when the model returned no notes.
        self.save(
            || {
                review
                    .source
                    .reviewed(dir, &review.preview.revision, active)
            },
            |state, report, session| {
                if let Some(session) = session {
                    report.proposed += publish(session, pending, active)?.len();
                    state.done.insert(review.key, review.modified);
                }
                Ok(())
            },
        )
    }
}

impl Run {
    fn since(&self) -> Result<Option<OffsetDateTime>> {
        if self.options.days == -1 {
            return Ok(None);
        }
        let enabled = OffsetDateTime::parse(&self.options.enabled_at, &Rfc3339)?;
        Ok(enabled.checked_sub(time::Duration::days(i64::from(self.options.days))))
    }

    fn list(&self, dir: &Path, active: &dyn Fn() -> bool) -> Result<sessions::Listing> {
        let since = self.since()?.map(SystemTime::from);
        sessions::list_while(dir, None, MAX_SESSIONS, since, active)
    }

    // Retain earlier completions when the lookback narrows without reopening
    // expired logs. The current listing has priority within the 400 slots.
    fn keep_history(&self, latest: &mut BTreeSet<String>, since: Option<OffsetDateTime>) {
        let Some(since) = since else { return };
        let remaining = MAX_SESSIONS.saturating_sub(latest.len());
        if remaining == 0 {
            return;
        }
        let mut older: Vec<_> = self
            .done
            .iter()
            .filter(|(key, _)| !latest.contains(*key))
            .filter_map(|(key, modified)| {
                let time = OffsetDateTime::parse(modified, &Rfc3339).ok()?;
                (time < since).then_some((time, key))
            })
            .collect();
        older.sort_unstable_by(|a, b| b.cmp(a));
        latest.extend(
            older
                .into_iter()
                .take(remaining)
                .map(|(_, key)| key.clone()),
        );
    }

    // Keep the run lock through a pending disk write even if the awaiting
    // task is cancelled. Recheck the saved settings under the state lock.
    async fn checkpoint<T: Send + 'static>(
        self: &Arc<Self>,
        dir: &Path,
        report: &mut Report,
        update: impl FnOnce(Checkpoint<'_>) -> Result<Option<T>> + Send + 'static,
    ) -> Result<Option<T>> {
        let run = self.clone();
        let mut next = report.clone();
        let saved = on_disk_while(dir, move |dir, active| {
            let result = update(Checkpoint {
                dir,
                options: &run.options,
                report: &mut next,
                active,
            })?;
            Ok(result.map(|result| (next, result)))
        })
        .await?;
        let Some((saved, result)) = saved else {
            return Ok(None);
        };
        *report = saved;
        Ok(Some(result))
    }
}

async fn run_at(dir: &Path, now: i64, manual: bool) -> Result<Option<Report>> {
    let Some((run, mut report)) =
        on_disk_while(dir, move |dir, active| begin(dir, now, manual, active)).await?
    else {
        return Ok(None);
    };
    if manual || report.attempted < PER_HOUR {
        let listing = run.clone();
        let sessions = on_disk_while(dir, move |dir, active| listing.list(dir, active)).await;
        let result = match sessions {
            Ok(sessions) => process(dir, now, manual, &run, sessions, &mut report).await,
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            report.error = Some(error.to_string());
        }
    }
    report.finished = Some(OffsetDateTime::now_utc().unix_timestamp());
    let saved = run
        .checkpoint(dir, &mut report, |check| {
            check.save(|| Ok(()), |_, _, ()| Ok(()))
        })
        .await?;
    Ok(saved.map(|()| report))
}

struct Batch {
    agent: NativeAgent,
    profile: String,
    pending: HashMap<String, SystemTime>,
}

struct Review {
    source: Conversation,
    key: String,
    modified: String,
    preview: Preview,
}

// A batch stops at the first model request. Never retain conversation text
// or rely on directory contents from before an earlier model response.
#[derive(Default)]
struct Scan {
    short: Vec<(String, String)>,
    unreadable: usize,
    ready: Option<Review>,
}

fn next_conversation(
    dir: &Path,
    batches: &mut VecDeque<Batch>,
    active: &dyn Fn() -> bool,
) -> Result<Scan> {
    let mut scan = Scan::default();
    while let Some(batch) = batches.front_mut() {
        let agent = batch.agent;
        scan.unreadable += sessions::visit_listed(
            dir,
            agent,
            Path::new(&batch.profile),
            &mut batch.pending,
            active,
            |excerpt, listed| {
                let key = key(&excerpt.session);
                if excerpt.messages.len() < 2 {
                    scan.short.push((key, excerpt.session.modified));
                    return true;
                }
                let (session, preview) = Conversation::project(excerpt);
                let source = Conversation {
                    agent,
                    profile: Some(session.profile.into()),
                    id: session.id,
                    listed: Some(listed),
                };
                scan.ready = Some(Review {
                    source,
                    key,
                    modified: session.modified,
                    preview,
                });
                false
            },
        )?;
        if batch.pending.is_empty() {
            batches.pop_front();
        }
        if scan.ready.is_some() {
            break;
        }
    }
    Ok(scan)
}

async fn process(
    dir: &Path,
    now: i64,
    manual: bool,
    run: &Arc<Run>,
    sessions: sessions::Listing,
    report: &mut Report,
) -> Result<()> {
    let options = &run.options;
    let since = run.since()?;
    report.unreadable = sessions.unreadable;
    let quiet = OffsetDateTime::from_unix_timestamp(now.saturating_sub(QUIET))?;
    let mut latest = BTreeSet::new();
    let mut batches: VecDeque<Batch> = VecDeque::new();
    for session in sessions.sessions {
        let modified = OffsetDateTime::parse(&session.modified, &Rfc3339)?;
        let key = key(&session);
        let done = run.done.get(&key) == Some(&session.modified);
        latest.insert(key);
        if since.is_some_and(|since| modified < since) || modified > quiet || done {
            continue;
        }
        let Some(agent) = NativeAgent::by_id(session.agent) else {
            continue;
        };
        if let Some(batch) = batches.back_mut()
            && batch.agent == agent
            && batch.profile == session.profile
        {
            batch.pending.insert(session.id, modified.into());
        } else {
            batches.push_back(Batch {
                agent,
                profile: session.profile,
                pending: HashMap::from([(session.id, modified.into())]),
            });
        }
    }
    run.keep_history(&mut latest, since);
    let mut latest = Some(latest);
    let mut gateway = None;
    while !batches.is_empty() && (manual || report.attempted < PER_HOUR) {
        let prune = latest.take();
        let needs_gateway = gateway.is_none();
        // Commit short sessions together with the next durable reservation.
        let Some((remaining, initialized, ready)) = run
            .checkpoint(dir, report, move |check| {
                let mut scan = next_conversation(check.dir, &mut batches, check.active)?;
                let initialized = (needs_gateway && scan.ready.is_some())
                    .then(|| model_gateway(check.dir))
                    .transpose()?;
                Ok(check
                    .reserve(&mut scan, prune, initialized.is_some())?
                    .map(|()| (batches, initialized, scan.ready)))
            })
            .await?
        else {
            return Ok(());
        };
        batches = remaining;
        gateway = gateway.or(initialized);
        let Some(review) = ready else {
            continue;
        };
        let (router, token) = gateway.as_ref().context("memory gateway unavailable")?;
        let proposals = infer(router, token, &options.model, &review.preview).await?;
        report.read += 1;
        if run
            .checkpoint(dir, report, move |check| check.record(review, proposals))
            .await?
            .is_none()
        {
            return Ok(());
        }
    }
    Ok(())
}

fn key(session: &sessions::Session) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(
        nextjson::json!([session.agent, session.profile, session.id]).to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabforge_test_support::server::{Incoming, Json, Router, post, serve};
    use nextjson::{Value, json};
    use std::time::UNIX_EPOCH;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn short_sessions_share_progress_and_each_turn_rediscovers_the_remaining_logs()
    -> Result<()> {
        let home = tempfile::tempdir()?;
        let dir = home.path();
        let profile = dir.join("agents/pi/sessions");
        fs::create_dir_all(&profile)?;
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let quiet = UNIX_EPOCH + Duration::from_secs((now - QUIET) as u64);
        let write =
            |name: &str, id: &str, start: &str, second: bool, time: SystemTime| -> Result<()> {
                let path = profile.join(format!("{name}.jsonl"));
                let mut rows = format!(
                    "{}\n{}\n",
                    json!({"type":"session","id":id,"cwd":"/project"}),
                    json!({"type":"message","message":{"role":"user","content":start}})
                );
                if second {
                    rows.push_str(
                        r#"{"type":"message","message":{"role":"user","content":"Continue."}}"#,
                    );
                }
                fs::write(&path, rows)?;
                File::options().write(true).open(path)?.set_modified(time)?;
                Ok(())
            };
        write("a", "one", "Just one.", false, quiet)?;
        write("b", "two", "First review.", true, quiet)?;
        write("b2", "two", "Wrong copy.", true, quiet)?;
        write("c", "removed", "Removed.", true, quiet)?;
        write("d", "active", "Active again.", true, quiet)?;
        write("e", "three", "Last review.", true, quiet)?;
        write(
            "f",
            "busy",
            "Too recent.",
            true,
            quiet + Duration::from_millis(500),
        )?;
        let listing = sessions::list_in(
            [(NativeAgent::Pi, profile.clone())],
            MAX_SESSIONS,
            None,
            &|| true,
        )?;
        assert_eq!(listing.sessions.len(), 6);
        let expected: BTreeMap<_, _> = listing
            .sessions
            .iter()
            .filter(|s| matches!(s.id.as_str(), "one" | "three"))
            .map(|s| (key(s), s.modified.clone()))
            .collect();
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let settings = json!({"providers":[{"id":"local","models":["m"],"endpoints":{"chat":format!("http://{address}/v1")}}]});
        config::save(dir, &config::snapshot(dir)?, &settings.to_string())?;
        configure(dir, Some("local/m"), 7)?;
        let (run, mut report) = begin(dir, now, false, &|| true)?.context("initial run")?;
        let root = dir.to_owned();
        let (sent, mut received) = tokio::sync::mpsc::unbounded_channel();
        let router = Router::new().route(
            "/v1/chat/completions",
            post(move |request: Incoming| {
                let input: Value = nextjson::from_slice(&request.body).unwrap();
                let messages: Value =
                    nextjson::from_str(input["messages"][1]["content"].as_str().unwrap()).unwrap();
                let current = status(&root).unwrap();
                let attempt = current.last.unwrap().attempted;
                sent.send((attempt, current.done.len(), messages)).unwrap();
                if attempt == 1 {
                    // Invalidate both copies of the submitted conversation and two
                    // still-pending sessions while the first request is in flight.
                    for name in ["b", "b2", "c"] {
                        fs::remove_file(profile.join(format!("{name}.jsonl"))).unwrap();
                    }
                    fs::copy(profile.join("d.jsonl"), profile.join("d-new.jsonl")).unwrap();
                    File::options()
                        .write(true)
                        .open(profile.join("d-new.jsonl"))
                        .unwrap()
                        .set_modified(quiet + Duration::from_secs(1))
                        .unwrap();
                }
                async { Json(json!({"choices":[{"message":{"content":"[]"}}]})) }
            }),
        );
        let server = tokio::spawn(serve(listener, router));
        let unreadable = listing.unreadable;
        process(dir, now, false, &run, listing, &mut report).await?;
        server.abort();
        assert_eq!(
            received.try_recv()?,
            (1, 1, json!(["First review.", "Continue."]))
        );
        assert_eq!(
            received.try_recv()?,
            (2, 1, json!(["Last review.", "Continue."]))
        );
        assert!(received.try_recv().is_err());
        assert_eq!((report.attempted, report.read, report.proposed), (2, 2, 0));
        assert_eq!(report.unreadable, unreadable + 1);
        assert_eq!(status(dir)?.done, expected);
        assert!(!dir.join("memory.lock").exists());
        Ok(())
    }

    #[test]
    fn delayed_reservations_and_saves_require_the_listed_conversation() -> Result<()> {
        use std::cell::Cell;
        let home = tempfile::tempdir()?;
        let dir = home.path();
        let profile = dir.join("agents/pi/sessions");
        fs::create_dir_all(&profile)?;
        let log = profile.join("review.jsonl");
        let original = concat!(
            "{\"type\":\"session\",\"id\":\"review\",\"cwd\":\"/project\"}\n",
            "{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":\"Use metric units.\"}}\n",
            "{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":\"Continue.\"}}\n",
        );
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let listed = UNIX_EPOCH + Duration::from_secs((now - HOUR) as u64);
        let replace = |text: &str| -> Result<()> {
            fs::write(&log, text)?;
            File::options()
                .write(true)
                .open(&log)?
                .set_modified(listed)?;
            Ok(())
        };
        replace(original)?;
        let review = || -> Result<Review> {
            let source = Conversation {
                agent: NativeAgent::Pi,
                profile: Some(profile.clone()),
                id: "review".into(),
                listed: Some(listed),
            };
            let (session, preview) = source.snapshot(dir, &|| true)?;
            Ok(Review {
                source,
                key: key(&session),
                modified: session.modified,
                preview,
            })
        };
        configure(dir, Some("local/m"), 7)?;
        let (run, mut report) = begin(dir, now, false, &|| true)?.context("initial run")?;
        // Release the competing writer only once acquisition has blocked.
        // A content edit can preserve the file timestamp.
        let held = Cell::new(Some(state_lock(dir, None)?));
        let check = Checkpoint {
            dir,
            options: &run.options,
            report: &mut report,
            active: &|| {
                if let Some(other) = held.take() {
                    replace(&original.replace("metric", "imperial")).unwrap();
                    drop(other);
                }
                true
            },
        };
        let mut scan = Scan {
            ready: Some(review()?),
            ..Scan::default()
        };
        assert!(check.reserve(&mut scan, None, false)?.is_some());
        assert!(scan.ready.is_none());
        assert_eq!(report.attempted, 0);
        assert_eq!(status(dir)?.last.unwrap().attempted, 0);

        replace(original)?;
        let proposals = || {
            vec![Proposal {
                text: "Use metric units.".into(),
                quote: "Use metric units.".into(),
                kind: "preference".into(),
                scope: "global".into(),
                why: "Preference".into(),
            }]
        };
        let held = Cell::new(Some(crate::memory::lock_store(dir)?));
        let first = Cell::new(true);
        let edit_during_wait = || {
            if !first.replace(false)
                && let Some(writer) = held.take()
            {
                replace(&original.replace("metric", "imperial")).unwrap();
                drop(writer);
            }
            true
        };
        let check = Checkpoint {
            dir,
            options: &run.options,
            report: &mut report,
            active: &edit_during_wait,
        };
        assert!(check.record(review()?, proposals())?.is_some());
        assert!(held.take().is_none());
        assert!(status(dir)?.done.is_empty());
        replace(original)?;
        let submitted = review()?;
        // A newer copy with the same words is still inside its quiet period.
        let newer = profile.join("newer.jsonl");
        fs::write(&newer, original)?;
        let check = Checkpoint {
            dir,
            options: &run.options,
            report: &mut report,
            active: &|| true,
        };
        assert!(check.record(submitted, proposals())?.is_some());
        assert!(status(dir)?.done.is_empty());
        assert_eq!(report.proposed, 0);
        assert!(
            crate::memory::search(dir, Default::default())?
                .entries
                .is_empty()
        );
        fs::remove_file(&newer)?;
        File::options()
            .write(true)
            .open(&log)?
            .set_modified(listed - Duration::from_secs(1))?;
        assert!(review().is_err());
        Ok(())
    }

    #[tokio::test]
    async fn cancelled_checkpoint_retains_exclusive_ownership_until_saved() -> Result<()> {
        let home = tempfile::tempdir()?;
        let dir = home.path();
        let now = OffsetDateTime::now_utc().unix_timestamp();
        configure(dir, Some("local/m"), 7)?;
        let (run, mut report) = begin(dir, now, false, &|| true)?.context("initial run")?;
        let root = dir.to_owned();
        let (entered, waiting) = tokio::sync::oneshot::channel();
        let (resume, released) = std::sync::mpsc::channel();
        let task = tokio::spawn(async move {
            run.checkpoint(&root, &mut report, move |check| {
                check.save(
                    || Ok(()),
                    |_, report, ()| {
                        entered.send(()).unwrap();
                        released.recv_timeout(Duration::from_secs(5))?;
                        report.attempted += 1;
                        Ok(())
                    },
                )
            })
            .await
        });
        waiting.await?;
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        // This test uses one async worker. It must still be able to run a
        // competing request while the original disk operation is suspended.
        assert!(run_at(dir, now, false).await?.is_none());
        resume.send(())?;
        let (run, mut report) = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Some(pair) =
                    on_disk_while(dir, move |dir, active| begin(dir, now, false, active)).await?
                {
                    return Ok::<_, anyhow::Error>(pair);
                }
                tokio::task::yield_now().await;
            }
        })
        .await??;
        assert_eq!(report.attempted, 1);
        configure(dir, None, 7)?;
        assert!(
            run.checkpoint(dir, &mut report, |check| {
                check.save(
                    || Ok(()),
                    |_, _, ()| -> Result<()> { panic!("disabled schedule reached the write") },
                )
            })
            .await?
            .is_none()
        );
        let state = status(dir)?;
        assert!(state.options.is_none() && state.last.is_none());
        let mut replacement = configure(dir, Some("local/m"), 7)?;
        replacement.options.as_mut().unwrap().enabled_at = run.options.enabled_at.clone();
        replacement.save(dir)?;
        assert!(
            run.checkpoint(dir, &mut report, |check| {
                check.save(
                    || Ok(()),
                    |_, _, ()| -> Result<()> {
                        panic!("an older run reused a replacement schedule")
                    },
                )
            })
            .await?
            .is_none()
        );
        assert!(status(dir)?.last.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn hourly_distillation_resumes_and_keeps_verified_memories_for_review() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let now = OffsetDateTime::now_utc().unix_timestamp() + 40 * 86_400;
        assert!(run_at(root, now, false).await?.is_none());
        let profile = root.join("agents/pi/sessions");
        fs::create_dir_all(&profile)?;
        let log = profile.join("fixture.jsonl");
        fs::write(
            &log,
            concat!(
                "{\"type\":\"session\",\"id\":\"review-fixture\",\"cwd\":\"/project\"}\n",
                "{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":\"Always use metric units.\"}}\n",
                "{\"type\":\"message\",\"message\":{\"role\":\"assistant\",\"content\":\"Use dark mode.\"}}\n",
                "{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":\"Please continue.\"}}\n",
            ),
        )?;
        let modified = |time: i64| -> SystemTime {
            UNIX_EPOCH + Duration::from_secs(u64::try_from(time).unwrap())
        };
        let file = File::options().write(true).open(&log)?;
        file.set_modified(modified(now - 15 * 60))?;

        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let hits = requests.clone();
        let router = Router::new().route("/v1/chat/completions", post(move |Incoming { body, .. }| {
            let hits = hits.clone();
            async move {
                use std::sync::atomic::Ordering;
                hits.fetch_add(1, Ordering::Relaxed);
                let request: Value = nextjson::from_slice(&body).unwrap();
                let messages: Value = nextjson::from_str(request.pointer("/messages/1/content").unwrap().as_str().unwrap()).unwrap();
                assert_eq!(messages, json!(["Always use metric units.", "Please continue."]));
                let proposals = json!([
                    {"text":"Use metric units.","kind":"preference","scope":"global","why":"User preference","quote":"Always use metric units."},
                    {"text":"Use dark mode.","kind":"preference","scope":"global","why":"Assistant suggestion","quote":"Use dark mode."}
                ]);
                Json(json!({"choices":[{"message":{"content":proposals.to_string()}}]}))
            }
        }));
        let server = tokio::spawn(serve(listener, router));
        let settings = json!({"providers":[{"id":"local","models":["m"],"endpoints":{"chat":format!("http://{address}/v1")}}]});
        config::save(root, &config::snapshot(root)?, &settings.to_string())?;
        let mut state = configure(root, Some("local/m"), 7)?;
        state.options.as_mut().unwrap().enabled_at =
            OffsetDateTime::from_unix_timestamp(now)?.format(&Rfc3339)?;
        state.save(root)?;

        let first = run_at(root, now, false).await?.context("initial run")?;
        assert_eq!(first.read, 0);
        assert_eq!(first.error, None);
        assert!(run_at(root, now + HOUR - 1, false).await?.is_none());
        let second = run_at(root, now + HOUR, false)
            .await?
            .context("next hourly run")?;
        assert_eq!(second.error, None);
        assert_eq!((second.read, second.proposed), (1, 1));
        let mut state = status(root)?;
        let interrupted = state.last.as_mut().unwrap();
        interrupted.finished = None;
        interrupted.attempted = PER_HOUR;
        let completed = std::mem::take(&mut state.done);
        state.save(root)?;
        let resumed = run_at(root, now + HOUR + 1, false)
            .await?
            .context("interrupted hourly run")?;
        assert_eq!(
            (resumed.attempted, resumed.read, resumed.proposed),
            (PER_HOUR, 1, 1)
        );
        assert_eq!(requests.load(std::sync::atomic::Ordering::Relaxed), 1);
        let mut state = status(root)?;
        state.done = completed;
        state.save(root)?;
        let again = run_at(root, now + HOUR * 2, false)
            .await?
            .context("resumed run")?;
        assert_eq!((again.read, again.proposed), (0, 0));
        assert_eq!(requests.load(std::sync::atomic::Ordering::Relaxed), 1);
        let saved = crate::memory::search(root, Default::default())?;
        assert_eq!(saved.entries.len(), 1);
        assert_eq!(saved.entries[0].status, "candidate");
        assert_eq!(saved.entries[0].text, "Use metric units.");
        // Re-enable with a narrower lookback. Adding a newly processed short
        // session must not evict the completion of the older model request.
        let later = now + 8 * 86_400;
        let short = profile.join("short.jsonl");
        fs::write(
            &short,
            concat!(
                "{\"type\":\"session\",\"id\":\"short\",\"cwd\":\"/project\"}\n",
                "{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":\"Just one.\"}}\n",
            ),
        )?;
        File::options()
            .write(true)
            .open(&short)?
            .set_modified(modified(later - HOUR))?;
        for days in [7, 30] {
            let mut state = configure(root, Some("local/m"), days)?;
            state.options.as_mut().unwrap().enabled_at =
                OffsetDateTime::from_unix_timestamp(later)?.format(&Rfc3339)?;
            state.save(root)?;
            let report = run_at(root, later, false)
                .await?
                .context("changed lookback")?;
            assert_eq!((report.attempted, report.error), (0, None));
            assert_eq!(status(root)?.done.len(), 2);
        }
        assert_eq!(requests.load(std::sync::atomic::Ordering::Relaxed), 1);
        configure(root, None, 7)?;
        assert!(run_at(root, now + HOUR * 3, false).await?.is_none());
        server.abort();
        Ok(())
    }
}
