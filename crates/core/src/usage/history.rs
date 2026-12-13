//! Bounded local accounting. Keep the history schema independent of live route
//! telemetry so adding a field there cannot accidentally persist client data.
use super::{BodyError, Tokens};
use crate::{config, gateway::Attempt};
use anyhow::{Result, ensure};
use jiff::{Span, Timestamp, civil::Date, tz::TimeZone};
use nextjson::{NsonDeserialize, NsonSerialize};
use ring::hmac;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
};

const DAYS: u8 = 30;
const MAX_DAY: u64 = 32 * 1024 * 1024;
const MAX_ROW: u64 = 16 * 1024;
const MAX_GROUPS: usize = 4096;

pub(crate) mod clients;
pub(crate) mod served;
pub(crate) mod shared;
pub use shared::quotas::quota_history;

#[derive(Default, NsonDeserialize, NsonSerialize)]
struct Row {
    at: u64,
    // A delayed fallback can start in a different billing window from admission.
    #[njson(default, skip_serializing_if = "Option::is_none")]
    billing: Option<config::BillingTime>,
    request: String,
    attempt: u64,
    // Capture the provider kind at dispatch. A personal route may later be
    // removed and its ID reused by a completely different API provider.
    #[njson(default)]
    shareable: bool,
    #[njson(default)]
    tries: u32,
    retried: bool,
    agent: Option<String>,
    session: Option<String>,
    model: String,
    provider: String,
    upstream_model: String,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    sent_model: Option<String>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    credits: Option<f64>,
    #[njson(default)]
    web_searches: u64,
    #[njson(default)]
    page_reads: u64,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    served_model: Option<String>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    tier_asked: Option<String>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    tier_sent: Option<String>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    tier_served: Option<String>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    upstream_stop: Option<String>,
    #[njson(default)]
    swapped: bool,
    account: Option<String>,
    provider_key_id: Option<String>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    gateway_key_id: Option<String>,
    status: u16,
    body_error: Option<BodyError>,
    elapsed_ms: u64,
    handed_on: bool,
    tokens: Option<Tokens>,
    #[njson(default, skip_serializing_if = "Vec::is_empty")]
    rounds: Vec<super::tokens::PricedRound>,
}

fn today() -> Date {
    TimeZone::system().to_datetime(Timestamp::now()).date()
}

fn first_day(end: Date, days: u8) -> Result<Date> {
    ensure!(
        (1..=DAYS).contains(&days),
        "usage history covers 1 to 30 days"
    );
    Ok(end.checked_sub(Span::new().days(i64::from(days - 1)))?)
}

fn prune(dir: &Path, end: Date) -> Result<()> {
    let first = first_day(end, DAYS)?;
    for file in fs::read_dir(dir)? {
        let file = file?;
        let name = file.file_name();
        if let Some(date) = name.to_str().and_then(|s| s.strip_suffix(".jsonl"))
            && let Ok(day) = date.parse::<Date>()
            && day < first
            && day.to_string() == date
            && file.file_type()?.is_file()
        {
            match fs::remove_file(file.path()) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
                _ => (),
            }
        }
    }
    Ok(())
}

fn open_file(path: &Path, write: bool) -> Result<Option<File>> {
    match fs::symlink_metadata(path) {
        Ok(m) => ensure!(
            m.is_file() && !crate::skills::tree::is_link(&m),
            "invalid usage history file"
        ),
        Err(e) if e.kind() == ErrorKind::NotFound && !write => return Ok(None),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    let mut options = OpenOptions::new();
    options.read(true).write(write).create(write);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    Ok(Some(options.open(path)?))
}

// Windows file locks also deny reads. Lock a separate file during each append
// and while taking a size snapshot, so long exports never hold up the writer.
fn lock(dir: &Path) -> Result<File> {
    let file = open_file(&dir.join(".write.lock"), true)?.expect("created usage lock");
    let mut delay = 1;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if delay <= 16 => {
                thread::sleep(std::time::Duration::from_millis(delay));
                delay *= 2;
            }
            Err(error) => return Err(error.into()),
        }
    }
}

fn append(dir: &Path, day: Date, row: &Row) -> Result<()> {
    let mut bytes = nextjson::to_vec(row).map_err(anyhow::Error::msg)?;
    bytes.push(b'\n');
    ensure!(
        bytes.len() as u64 <= MAX_ROW,
        "usage event exceeds the record limit"
    );
    let _guard = lock(dir)?;
    let mut file =
        open_file(&dir.join(format!("{day}.jsonl")), true)?.expect("created daily history");
    let end = file.seek(SeekFrom::End(0))?;
    ensure!(
        end.saturating_add(bytes.len() as u64 + 1) <= MAX_DAY,
        "daily usage file reached 32 MiB"
    );
    if end > 0 {
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        file.read_exact(&mut last)?;
        // Isolate a partial line left by an interrupted write.
        if last[0] != b'\n' {
            file.write_all(b"\n")?;
        }
    }
    file.write_all(&bytes)?;
    Ok(())
}

enum Job {
    Append(Box<Row>),
    Quota(shared::quotas::Sample),
    Flush(tokio::sync::oneshot::Sender<()>),
}

pub(crate) struct Writer {
    pub(crate) clients: clients::Cache,
    sender: Option<mpsc::SyncSender<Job>>,
    thread: Option<thread::JoinHandle<()>>,
    failed: Arc<AtomicU64>,
    key: hmac::Key,
    instance: String,
}

impl Writer {
    pub(crate) fn start(root: &Path, key: &str, served: Arc<served::Served>) -> Result<Arc<Self>> {
        let dir = config::private_subdirectories(root, &["usage"])?;
        let mut instance = [0; 12];
        getrandom::fill(&mut instance).map_err(|e| anyhow::anyhow!("usage instance: {e}"))?;
        let mut current = today();
        prune(&dir, current)?;
        let (sender, receiver) = mpsc::sync_channel(256);
        let failed = Arc::new(AtomicU64::new(0));
        let errors = failed.clone();
        let thread = thread::Builder::new()
            .name("crabforge-usage".into())
            .spawn(move || {
                let sync = || {
                    if let Err(error) = served.save(&dir)
                        && errors.fetch_add(1, Ordering::Relaxed) == 0
                    {
                        eprintln!("usage index write: {error}");
                    }
                };
                let interval = std::time::Duration::from_secs(5);
                let mut check = std::time::Instant::now();
                loop {
                    if check.elapsed() >= interval {
                        check = std::time::Instant::now();
                        let now = today();
                        sync();
                        if current != now {
                            served.snapshot();
                            match prune(&dir, now) {
                                Ok(()) => current = now,
                                Err(e) => eprintln!("usage history cleanup: {e}"),
                            }
                        }
                    }
                    let job = match receiver.recv_timeout(interval.saturating_sub(check.elapsed()))
                    {
                        Ok(job) => job,
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    };
                    match job {
                        Job::Quota(sample) => {
                            if let Err(error) = sample.save(&dir)
                                && errors.fetch_add(1, Ordering::Relaxed) == 0
                            {
                                eprintln!("quota history write: {error}");
                            }
                        }
                        Job::Flush(ack) => {
                            sync();
                            let _ = ack.send(());
                        }
                        Job::Append(row) => {
                            let result = Timestamp::from_second(row.at as i64)
                                .map_err(anyhow::Error::from)
                                .and_then(|at| {
                                    let day = TimeZone::system().to_datetime(at).date();
                                    append(&dir, day, &row)
                                });
                            if let Err(e) = result
                                && errors.fetch_add(1, Ordering::Relaxed) == 0
                            {
                                eprintln!("usage history write: {e}");
                            }
                        }
                    }
                }
                sync();
            })?;
        Ok(Arc::new(Self {
            clients: Default::default(),
            sender: Some(sender),
            thread: Some(thread),
            failed,
            key: hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes()),
            instance: hex::encode(instance),
        }))
    }

    pub(crate) fn failures(&self) -> u64 {
        self.failed.load(Ordering::Relaxed)
    }

    pub(crate) fn quota(&self, report: &super::Report, credential: &str) {
        if let Some(sample) = shared::quotas::Sample::new(report, credential)
            && self
                .sender
                .as_ref()
                .unwrap()
                .try_send(Job::Quota(sample))
                .is_err()
        {
            self.failed.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(crate) async fn flush(&self) {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let sender = self.sender.as_ref().unwrap().clone();
        let _ = tokio::task::spawn_blocking(move || sender.send(Job::Flush(tx))).await;
        let _ = rx.await;
    }
}

pub(crate) fn fingerprint(key: &hmac::Key, domain: &[u8], value: &str) -> String {
    let mut mac = hmac::Context::with_key(key);
    mac.update(domain);
    mac.update(value.as_bytes());
    hex::encode(&mac.sign().as_ref()[..16])
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

/// The dispatch guard and the body observer may finish in either order. The
/// request owns a third reference until it returns or starts another attempt.
pub(crate) struct Event {
    writer: Option<Arc<Writer>>,
    observers: Option<crate::routing_plugins::Observers>,
    operation: &'static str,
    shareable: bool,
    tries: u32,
    time_ms: u64,
    billing: config::BillingTime,
    record: OnceLock<Row>,
    measurement: OnceLock<(Option<Tokens>, super::outcome::Reported, Option<u64>)>,
    key: OnceLock<String>,
    handed_on: AtomicBool,
}

impl Event {
    pub(crate) fn new(
        writer: Option<&Arc<Writer>>,
        observers: Option<crate::routing_plugins::Observers>,
        billing: config::BillingTime,
        operation: &'static str,
        tries: u32,
        shareable: bool,
    ) -> Option<Box<Self>> {
        if writer.is_none() && observers.is_none() {
            return None;
        }
        Some(Box::new(Self {
            writer: writer.cloned(),
            time_ms: if observers.is_some() {
                Timestamp::now().as_millisecond().max(0) as u64
            } else {
                0
            },
            observers,
            operation,
            shareable,
            tries,
            billing,
            record: OnceLock::new(),
            measurement: OnceLock::new(),
            key: OnceLock::new(),
            handed_on: AtomicBool::new(false),
        }))
    }
    pub(crate) fn handed_on(&self) {
        self.handed_on.store(true, Ordering::Relaxed);
    }
    pub(crate) fn key(&self, id: String) {
        let _ = self.key.set(id);
    }
    pub(crate) fn search_key(&self, service: &str, key: &str) {
        if let Some(writer) = &self.writer {
            let domain = format!("usage:search-key\0{service}\0");
            self.key(fingerprint(&writer.key, domain.as_bytes(), key));
        }
    }
    pub(crate) fn measurement(
        &self,
        tokens: Option<Tokens>,
        served: super::outcome::Reported,
        ttft: Option<u64>,
    ) {
        let _ = self.measurement.set((tokens, served, ttft));
    }
    pub(crate) fn record(&self, a: &Attempt, retried: bool) {
        let _ = self.record.set(Row {
            at: a.at,
            billing: (config::BillingTime::at(a.at) != Some(self.billing)).then_some(self.billing),
            request: self
                .writer
                .as_ref()
                .map(|w| format!("{}-{}", w.instance, a.request_id))
                .unwrap_or_default(),
            attempt: a.id,
            shareable: self.shareable,
            tries: self.tries,
            retried,
            // Unknown User-Agent product strings are supplied by the client.
            agent: a.agent.as_ref().and_then(|agent| match agent {
                std::borrow::Cow::Borrowed(name) => Some((*name).to_owned()),
                std::borrow::Cow::Owned(raw) => Some(fingerprint(
                    &self.writer.as_ref()?.key,
                    b"usage:agent\0",
                    raw,
                )),
            }),
            session: a.session.as_ref().and_then(|v| {
                Some(fingerprint(
                    &self.writer.as_ref()?.key,
                    b"usage:session\0",
                    v,
                ))
            }),
            model: a.model.clone(),
            provider: a.provider.clone(),
            upstream_model: a.upstream_model.clone(),
            sent_model: a.sent_model.clone(),
            credits: None,
            web_searches: 0,
            page_reads: 0,
            served_model: None,
            tier_asked: a.tier_asked.map(str::to_owned),
            tier_sent: a.tier_sent.map(str::to_owned),
            tier_served: None,
            upstream_stop: None,
            swapped: false,
            account: a.account.clone(),
            provider_key_id: self.key.get().cloned(),
            gateway_key_id: a.gateway_key_id.clone(),
            status: a.status,
            body_error: None,
            elapsed_ms: a.elapsed_ms,
            handed_on: false,
            tokens: None,
            rounds: Vec::new(),
        });
    }
    pub(crate) fn finish(mut self, error: Option<BodyError>, elapsed_ms: u64) {
        if let Some(mut row) = self.record.take() {
            row.elapsed_ms = elapsed_ms;
            // A search can be cancelled between a refused exchange and the
            // next dispatch, while waiting for capacity or a policy check.
            if (200..300).contains(&row.status)
                || (self.operation == "web_search" && error == Some(BodyError::Cancelled))
            {
                row.body_error = error;
            }
            let mut first = None;
            if let Some((tokens, served, ttft)) = self.measurement.take() {
                first = ttft;
                row.tokens = tokens;
                if served.rounds.len() > 1 {
                    row.rounds = served.rounds;
                }
                row.credits = served.credits;
                row.web_searches = served.web_searches;
                row.page_reads = served.page_reads;
                row.tier_served = served.tier.map(str::to_owned);
                row.upstream_stop = served.stop.map(str::to_owned);
                if let Some(model) = served.model {
                    row.served_model = Some(model.id);
                    row.swapped = model.swapped;
                }
            }
            row.handed_on = *self.handed_on.get_mut();
            if let Some(observers) = self.observers {
                // Explicit projection. The local history can retain additional
                // identifiers which must never reach a JavaScript callback.
                let t = row.tokens.unwrap_or_default();
                let mut value = nextjson::json!({
                    "time":self.time_ms, "operation":self.operation, "agent":row.agent.as_deref().unwrap_or_default(),
                    "provider":row.provider, "model":row.upstream_model, "requested":row.model,
                    "input":t.input.unwrap_or_default(),"output":t.output.unwrap_or_default(),
                    "cacheRead":t.cache_read,"cacheWrite":t.cache_write,"reasoning":t.reasoning,
                    "ms":elapsed_ms,"ttftMs":first.unwrap_or_default(),"status":row.status,"rejected":false,
                    "tries":self.tries,"cost":t.estimated_usd
                });
                let fields = value.as_object_mut().unwrap();
                for (key, text) in [
                    ("providerAccount", &row.account),
                    ("providerKeyId", &row.provider_key_id),
                    ("callerKeyId", &row.gateway_key_id),
                    ("served", &row.served_model),
                ] {
                    if let Some(text) = text {
                        fields.insert(key.into(), text.as_str().into());
                    }
                }
                if let Some(error) = error {
                    fields.insert("errType".into(), nextjson::json!(error));
                }
                observers.publish(&value);
            }
            let Some(writer) = self.writer else {
                return;
            };
            if writer
                .sender
                .as_ref()
                .unwrap()
                .try_send(Job::Append(Box::new(row)))
                .is_err()
                && writer.failed.fetch_add(1, Ordering::Relaxed) == 0
            {
                eprintln!("usage history queue is full or disconnected");
            }
        }
    }
}

fn visit(
    root: &Path,
    days: u8,
    visit: impl FnMut(Date, Row, &config::UsageAliases) -> Result<()>,
) -> Result<u64> {
    visit_at(root, today(), days, visit)
}

fn visit_at(
    root: &Path,
    end: Date,
    days: u8,
    mut visit: impl FnMut(Date, Row, &config::UsageAliases) -> Result<()>,
) -> Result<u64> {
    let mut day = first_day(end, days)?;
    if !root.join("usage").try_exists()? {
        return Ok(0);
    }
    let dir = config::private_subdirectories(root, &["usage"])?;
    // Use one settings snapshot for the whole export, including the self-service
    // totals. Deleted providers keep their original estimate. Budgets are settled
    // separately at dispatch and never read this ledger.
    let cfg = config::load(root)?;
    let aliases = config::UsageAliases::compile(&cfg)?;
    let providers: BTreeMap<_, _> = cfg.providers.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut invalid = 0;
    let mut line = Vec::new();
    while day <= end {
        if let Some(file) = open_file(&dir.join(format!("{day}.jsonl")), false)? {
            // Read a fixed snapshot so new appends cannot keep an export alive.
            let size = {
                let _guard = lock(&dir)?;
                file.metadata()?.len()
            };
            ensure!(
                size <= MAX_DAY,
                "usage file for {day} exceeds the daily limit"
            );
            let mut reader = BufReader::new(file.take(size));
            loop {
                line.clear();
                if (&mut reader).take(MAX_ROW).read_until(b'\n', &mut line)? == 0 {
                    break;
                }
                if !line.ends_with(b"\n") {
                    reader.skip_until(b'\n')?;
                    invalid += 1;
                    continue;
                }
                match nextjson::from_slice::<Row>(&line) {
                    Ok(mut row) => {
                        if let Some(tokens) = &mut row.tokens
                            && let Some(p) = providers.get(
                                cfg.former_providers
                                    .get(&row.provider)
                                    .unwrap_or(&row.provider)
                                    .as_str(),
                            )
                            && let Some(time) =
                                row.billing.or_else(|| config::BillingTime::at(row.at))
                        {
                            let model = p
                                .former_models
                                .get(&row.upstream_model)
                                .unwrap_or(&row.upstream_model);
                            if row.rounds.is_empty() {
                                tokens.reprice(
                                    &cfg,
                                    p,
                                    time,
                                    model,
                                    row.served_model.as_deref(),
                                    row.swapped,
                                );
                            } else {
                                let mut total = Tokens::default();
                                for part in &mut row.rounds {
                                    part.tokens.reprice(
                                        &cfg,
                                        p,
                                        time,
                                        model,
                                        part.model.as_ref().map(|m| m.id.as_str()),
                                        part.model.as_ref().is_some_and(|m| m.swapped),
                                    );
                                    total.accumulate(part.tokens);
                                }
                                tokens.estimated_usd = total.estimated_usd;
                            }
                        }
                        visit(day, row, &aliases)?
                    }
                    Err(_) => invalid += 1,
                }
            }
        }
        day = day.tomorrow()?;
    }
    Ok(invalid)
}

#[derive(Clone, Default, NsonSerialize)]
pub struct Totals {
    pub web_searches: u64,
    pub page_reads: u64,
    pub attempts: u64,
    pub requests: u64,
    pub failed: u64,
    pub cancelled: u64,
    pub retried: u64,
    pub measured: u64,
    pub priced: u64,
    pub swapped: u64,
    pub credited: u64,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub credits: Option<f64>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub credit_provider: Option<String>,
    pub tokens: Tokens,
}

impl Totals {
    fn add(&mut self, row: &Row) {
        self.attempts += 1;
        self.web_searches = self.web_searches.saturating_add(row.web_searches);
        self.page_reads = self.page_reads.saturating_add(row.page_reads);
        self.swapped += u64::from(row.swapped);
        // Providers define their own units. Mixed totals retain coverage only.
        if let Some(value) = row.credits {
            if self.credited == 0 {
                self.credit_provider = Some(row.provider.clone());
                self.credits = Some(value);
            } else if self.credit_provider.as_deref() == Some(&row.provider) {
                self.credits = self.credits.map(|n| n + value).filter(|n| n.is_finite());
            } else {
                self.credit_provider = None;
                self.credits = None;
            }
            self.credited += 1;
        }
        if !row.handed_on {
            self.requests += 1;
            if row.status == 0 || row.body_error == Some(BodyError::Cancelled) {
                self.cancelled += 1;
            } else if !(200..300).contains(&row.status) || row.body_error.is_some() {
                self.failed += 1;
            } else if row.retried {
                self.retried += 1;
            }
        }
        if let Some(t) = row.tokens {
            self.measured += 1;
            self.tokens.accumulate(t);
            self.priced += u64::from(t.estimated_usd.is_some());
        }
    }
}

#[derive(Default, NsonSerialize)]
pub struct Report {
    pub days: u8,
    pub by: String,
    pub total: Totals,
    pub groups: BTreeMap<String, Totals>,
    pub invalid_rows: u64,
    pub other: Totals,
}

pub fn report(root: &Path, days: u8, by: &str) -> Result<Report> {
    report_with_shared(root, days, by, false)
}

/// Only the local CLI and desktop can opt into the downloaded snapshot. The
/// gateway's accounting, per-key totals and CSV always read the local ledger.
pub fn report_with_shared(root: &Path, days: u8, by: &str, shared: bool) -> Result<Report> {
    let end = today();
    let first = first_day(end, days)?;
    ensure!(
        if shared {
            matches!(by, "device" | "model" | "client" | "day")
        } else {
            matches!(
                by,
                "model"
                    | "account"
                    | "session"
                    | "day"
                    | "client"
                    | "route"
                    | "device"
                    | "key"
                    | "gateway-key"
            )
        },
        "invalid usage dimension"
    );
    let mut report = Report {
        days,
        by: by.to_owned(),
        ..Default::default()
    };
    let mut count = |day: Date, row: Row, aliases: &config::UsageAliases, device: &str| {
        report.total.add(&row);
        let alias = (by == "model")
            .then(|| aliases.get(&row.upstream_model))
            .flatten();
        let label = match by {
            "model" => format!("{}/{}", row.provider, alias.unwrap_or(&row.upstream_model)),
            "account" => format!(
                "{} · {}",
                row.provider,
                row.account.as_deref().unwrap_or("—")
            ),
            "key" => format!(
                "{} · {}",
                row.provider,
                row.provider_key_id.as_deref().unwrap_or("—")
            ),
            "session" => {
                let label = format!(
                    "{} · {}",
                    row.agent.as_deref().unwrap_or("—"),
                    row.session.as_deref().unwrap_or("—")
                );
                match &row.gateway_key_id {
                    Some(key) => format!("{key} · {label}"),
                    None => label,
                }
            }
            "client" => row.agent.clone().unwrap_or_else(|| "—".into()),
            "gateway-key" => row.gateway_key_id.as_deref().unwrap_or("owner").into(),
            "route" => row.model.clone(),
            "device" => device.to_owned(),
            _ => day.to_string(),
        };
        if report.groups.len() >= MAX_GROUPS && !report.groups.contains_key(&label) {
            report.other.add(&row);
        } else {
            let group = report.groups.entry(label).or_default();
            group.add(&row);
            if alias.is_some() && group.priced < group.measured {
                group.tokens.estimated_usd = None;
            }
        }
    };
    let invalid = visit_at(root, end, days, |day, row, aliases| {
        count(day, row, aliases, "this");
        Ok(())
    })?;
    if shared {
        let aliases = config::UsageAliases::compile(&config::load(root)?)?;
        shared::visit(root, first, end, |day, device, row| {
            count(day, row, &aliases, device)
        })?;
    }
    report.invalid_rows = invalid;
    Ok(report)
}

/// Quote arbitrary model names and prevent spreadsheet formula evaluation.
fn cell(value: &str) -> String {
    let prefix = if value.trim_start().starts_with(['=', '+', '-', '@'])
        || value.starts_with(['\t', '\r', '\n'])
    {
        "'"
    } else {
        ""
    };
    format!("\"{prefix}{}\"", value.replace('"', "\"\""))
}

pub fn csv(root: &Path, days: u8, mut out: impl Write) -> Result<u64> {
    writeln!(
        out,
        "at,request_id,attempt,agent,session,model,provider,upstream_model,account,provider_key_id,status,elapsed_ms,input_tokens,output_tokens,cache_read_tokens,cache_write_tokens,reasoning_tokens,estimated_usd,retried,handed_on,body_error,gateway_key_id,served_model,swapped,cache_write_1h_tokens,tier_asked,tier_sent,tier_served,upstream_stop,credits,sent_model,web_searches,page_reads\r"
    )?;
    visit(root, days, |_, row, _| {
        let t = row.tokens.unwrap_or_default();
        let value = |n: Option<u64>| n.map(|v| v.to_string()).unwrap_or_default();
        let mut fields = vec![
            row.at.to_string(),
            cell(&row.request),
            row.attempt.to_string(),
            cell(row.agent.as_deref().unwrap_or_default()),
            cell(row.session.as_deref().unwrap_or_default()),
            cell(&row.model),
            cell(&row.provider),
            cell(&row.upstream_model),
            cell(row.account.as_deref().unwrap_or_default()),
            cell(row.provider_key_id.as_deref().unwrap_or_default()),
            row.status.to_string(),
            row.elapsed_ms.to_string(),
            value(t.input),
            value(t.output),
        ];
        fields.extend(
            [t.cache_read, t.cache_write, t.reasoning].map(|n| value(row.tokens.map(|_| n))),
        );
        fields.extend([
            t.estimated_usd.map(|n| n.to_string()).unwrap_or_default(),
            (row.retried
                && !row.handed_on
                && (200..300).contains(&row.status)
                && row.body_error.is_none())
            .to_string(),
            row.handed_on.to_string(),
            row.body_error
                .map(|e| nextjson::to_string(&e).expect("body error enum"))
                .unwrap_or_default(),
            cell(row.gateway_key_id.as_deref().unwrap_or_default()),
            cell(row.served_model.as_deref().unwrap_or_default()),
            row.swapped.to_string(),
            value(row.tokens.map(|_| t.cache_write_1h)),
            cell(row.tier_asked.as_deref().unwrap_or_default()),
            cell(row.tier_sent.as_deref().unwrap_or_default()),
            cell(row.tier_served.as_deref().unwrap_or_default()),
            cell(row.upstream_stop.as_deref().unwrap_or_default()),
            row.credits.map(|n| n.to_string()).unwrap_or_default(),
            cell(row.sent_model.as_deref().unwrap_or_default()),
            row.web_searches.to_string(),
            row.page_reads.to_string(),
        ]);
        writeln!(out, "{}\r", fields.join(","))?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_formula_prefixes_delimiters_and_embedded_quotes() {
        assert_eq!(cell("  =a,\"b\""), "\"'  =a,\"\"b\"\"\"");
        assert_eq!(cell("\t@name"), "\"'\t@name\"");
        assert_eq!(cell("normal"), "\"normal\"");
    }

    fn sample() -> Row {
        Row {
            at: Timestamp::now().as_second() as u64,
            billing: None,
            request: "req".into(),
            attempt: 1,
            shareable: true,
            tries: 1,
            retried: false,
            agent: None,
            session: None,
            model: "m".into(),
            provider: "p".into(),
            upstream_model: "m".into(),
            sent_model: None,
            credits: None,
            web_searches: 0,
            page_reads: 0,
            served_model: None,
            tier_asked: None,
            tier_sent: None,
            tier_served: None,
            upstream_stop: None,
            swapped: false,
            account: None,
            provider_key_id: None,
            gateway_key_id: None,
            status: 200,
            body_error: None,
            elapsed_ms: 1,
            handed_on: false,
            tokens: None,
            rounds: Vec::new(),
        }
    }

    #[test]
    fn mixed_credit_units_keep_coverage_and_per_provider_subtotals() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = config::private_subdirectories(root.path(), &["usage"])?;
        let mut row = sample();
        for (id, credits) in [
            ("p", None),
            ("p", Some(0.)),
            ("q", Some(0.75)),
            ("p", Some(0.125)),
        ] {
            row.provider = id.into();
            row.credits = credits;
            append(&dir, today(), &row)?;
        }
        let r = report(root.path(), 1, "model")?;
        assert_eq!(
            (r.total.attempts, r.total.credited, r.total.measured),
            (4, 3, 0)
        );
        assert_eq!((r.total.credit_provider, r.total.credits), (None, None));
        assert_eq!(r.groups["p/m"].credited, 2);
        assert_eq!(r.groups["p/m"].credits, Some(0.125));
        assert_eq!(r.groups["q/m"].credits, Some(0.75));
        Ok(())
    }

    #[test]
    fn aliases_merge_after_pricing_but_leave_route_and_csv_ids_intact() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = config::private_subdirectories(root.path(), &["usage"])?;
        let mut cfg = config::Config::parse(
            r#"{
            "providers":[{"id":"p","models":["vendor/Model_A-20260801","target"],"endpoints":{"chat":"https://example.org"}}],
            "usageAliases":{"model-a":"other","other":"target"},
            "model_prices":{"p/target":{"input":5,"output":1},"p/vendor/Model_A-20260801":{"input":3,"output":1}}
        }"#,
        )?;
        let save = |cfg: &config::Config| {
            fs::write(root.path().join("settings.json"), cfg.to_json().unwrap())
        };
        save(&cfg)?;
        let mut row = sample();
        row.tokens = Some(Tokens {
            input: Some(1_000_000),
            output: Some(0),
            ..Default::default()
        });
        for model in &cfg.providers[0].models {
            row.model.clone_from(model);
            row.upstream_model.clone_from(model);
            append(&dir, today(), &row)?;
        }
        let merged = report(root.path(), 1, "model")?;
        assert_eq!(merged.groups.len(), 1);
        assert_eq!(merged.groups["p/target"].tokens.estimated_usd, Some(8.));
        assert_eq!(report(root.path(), 1, "route")?.groups.len(), 2);
        let mut bytes = vec![];
        csv(root.path(), 1, &mut bytes)?;
        assert!(String::from_utf8(bytes)?.contains("vendor/Model_A-20260801"));
        cfg.model_prices.remove("p/vendor/Model_A-20260801");
        save(&cfg)?;
        let partial = report(root.path(), 1, "model")?;
        assert_eq!(partial.groups["p/target"].tokens.estimated_usd, None);
        assert_eq!(partial.total.tokens.estimated_usd, Some(5.));
        cfg.usage_aliases.clear();
        save(&cfg)?;
        assert_eq!(report(root.path(), 1, "model")?.groups.len(), 2);
        Ok(())
    }

    #[test]
    fn reports_reprice_each_attempt_at_admission_without_rewriting_the_ledger() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = config::private_subdirectories(root.path(), &["usage"])?;
        let day = today();
        let mut row = sample();
        row.at = 7200;
        row.billing = config::BillingTime::at(3600);
        row.swapped = true;
        row.served_model = Some("other".into());
        row.tokens = Some(Tokens {
            input: Some(11),
            output: Some(2),
            cache_write: 3,
            cache_write_1h: 2,
            estimated_usd: Some(9.),
            ..Default::default()
        });
        append(&dir, day, &row)?;
        let path = dir.join(format!("{day}.jsonl"));
        let original = fs::read(&path)?;
        let mut cfg = config::Config::parse(
            r#"{
            "former_providers":{"p":"renamed"},
            "providers":[{"id":"renamed","models":["m","other"],"endpoints":{"chat":"https://example.org"},
                "rate_windows":[{"start":"01:00","end":"02:00","rate":2}]}],
            "model_prices":{"renamed/other":{"input":1,"output":2}},
            "model_price_tiers":{"renamed/other":[{"above":10,"prices":{"input":2,"output":3,"cache_write":4,"cache_write_1h":5}}]}
        }"#,
        )?;
        let save = |cfg: &config::Config| {
            fs::write(root.path().join("settings.json"), cfg.to_json().unwrap())
        };
        save(&cfg)?;
        let cost = || report(root.path(), 1, "model").map(|r| r.total.tokens.estimated_usd);
        assert_eq!(cost()?, Some(72. / 1e6));
        let mut bytes = Vec::new();
        csv(root.path(), 1, &mut bytes)?;
        assert!(String::from_utf8(bytes)?.contains(",0.000072,"));
        cfg.model_prices
            .insert("renamed/m".into(), Default::default());
        save(&cfg)?;
        assert_eq!(cost()?, Some(0.));
        cfg.model_prices.clear();
        cfg.model_price_tiers.clear();
        save(&cfg)?;
        assert_eq!(cost()?, None);
        assert_eq!(fs::read(path)?, original);
        Ok(())
    }

    #[test]
    fn snapshot_releases_the_lock_and_excludes_concurrent_appends() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = config::private_subdirectories(root.path(), &["usage"])?;
        let day = today();
        append(&dir, day, &sample())?;
        let mut rows = 0;
        let invalid = visit(root.path(), 1, |_, _, _| {
            rows += 1;
            if rows == 1 {
                append(&dir, day, &sample())?;
            }
            Ok(())
        })?;
        assert_eq!((rows, invalid), (1, 0));
        assert_eq!(report(root.path(), 1, "day")?.total.requests, 2);
        let guard = lock(&dir)?;
        assert!(append(&dir, day, &sample()).is_err());
        drop(guard);
        append(&dir, day, &sample())?;
        let mut bytes = Vec::new();
        assert_eq!(csv(root.path(), 1, &mut bytes)?, 0);
        assert_eq!(String::from_utf8(bytes)?.lines().count(), 4);
        Ok(())
    }

    #[tokio::test]
    async fn full_history_file_reports_dropped_records_and_recovers() -> Result<()> {
        let root = tempfile::tempdir()?;
        let writer = Writer::start(
            root.path(),
            "test-key",
            Arc::new(served::Served::new("test-key")),
        )?;
        let path = root.path().join("usage").join(format!("{}.jsonl", today()));
        let file = File::create(&path)?;
        file.set_len(MAX_DAY)?;
        let enqueue = || {
            writer
                .sender
                .as_ref()
                .unwrap()
                .send(Job::Append(Box::new(sample())))
                .unwrap();
        };
        enqueue();
        writer.flush().await;
        assert_eq!(writer.failures(), 1);
        file.set_len(0)?;
        drop(file);
        fs::write(&path, vec![b'x'; MAX_ROW as usize + 1])?;
        enqueue();
        drop(writer);
        let report = report(root.path(), 1, "route")?;
        assert_eq!((report.invalid_rows, report.total.requests), (1, 1));
        Ok(())
    }
}
