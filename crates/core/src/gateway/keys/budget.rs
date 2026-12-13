//! Admission and settlement share a FIFO per gateway. The file lock also
//! serializes independent processes using the same settings directory.
use super::{load_locked as load, random, save};
use crate::{
    config,
    usage::{Prices, Tokens},
};
use anyhow::{Context, Result, ensure};
use jiff::{Span, Timestamp, tz::TimeZone};
use nextjson::{NsonDeserialize, NsonSerialize, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tempfile::NamedTempFile;
use tokio::sync::oneshot;

type Job = Box<dyn FnOnce() + Send>;

#[derive(Default)]
pub(crate) struct Queue(Mutex<VecDeque<Job>>);

impl Queue {
    // A worker is needed only while jobs are queued. Keep the front marker
    // in the queue during execution so producers never launch a second worker.
    fn push(self: &Arc<Self>, job: Job, settlement: bool) -> Result<()> {
        let mut pending = self.0.lock().unwrap_or_else(|e| e.into_inner());
        // An admitted request must always be able to enqueue its settlement.
        // The number outstanding is bounded by the inference permits.
        ensure!(
            settlement || pending.len() < 128,
            "gateway key storage busy"
        );
        pending.push_back(job);
        if pending.len() == 1 {
            let queue = self.clone();
            tokio::task::spawn_blocking(move || {
                loop {
                    let job = {
                        let mut pending = queue.0.lock().unwrap_or_else(|e| e.into_inner());
                        std::mem::replace(pending.front_mut().unwrap(), Box::new(|| {}))
                    };
                    job();
                    let mut pending = queue.0.lock().unwrap_or_else(|e| e.into_inner());
                    pending.pop_front();
                    if pending.is_empty() {
                        return;
                    }
                }
            });
        }
        Ok(())
    }

    pub(super) async fn run<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T> {
        let (tx, rx) = oneshot::channel();
        self.push(
            Box::new(move || {
                let _ = tx.send(work());
            }),
            false,
        )?;
        Ok(rx.await?)
    }

    pub(crate) async fn flush(self: &Arc<Self>) {
        if !self.0.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
            let (tx, rx) = oneshot::channel();
            let _ = self.push(
                Box::new(move || {
                    let _ = tx.send(());
                }),
                true,
            );
            let _ = rx.await;
        }
    }
}

fn seconds(period: &str) -> Result<i64> {
    let (n, unit, max) = if let Some(days) = period.strip_suffix('d') {
        (days, 86400, 3650)
    } else {
        (
            period
                .strip_suffix('h')
                .context("expected day, week, month, total, Nd or Nh")?,
            3600,
            8760,
        )
    };
    let count = n.parse::<i64>()?;
    ensure!(
        (1..=max).contains(&count) && n == count.to_string(),
        "invalid budget interval"
    );
    Ok(count * unit)
}

fn end(period: &str, now: i64, anchor: i64) -> Result<Option<i64>> {
    let zone = TimeZone::system();
    let day = zone.to_datetime(Timestamp::from_second(now)?).date();
    let next = match period {
        "total" => return Ok(None),
        "day" => day.tomorrow()?,
        "week" => {
            day.checked_add(Span::new().days(7 - i64::from(day.weekday().to_monday_zero_offset())))?
        }
        "month" => day.first_of_month().checked_add(Span::new().months(1))?,
        period => {
            let stride = seconds(period)?;
            return Ok(Some(now + stride - (now - anchor).rem_euclid(stride)));
        }
    };
    Ok(Some(zone.to_timestamp(next.at(0, 0, 0, 0))?.as_second()))
}

fn nanos(usd: f64) -> u64 {
    (usd * 1e9).round() as u64
}

mod account;
#[cfg(test)]
mod tests;
use account::Window;
pub(in crate::gateway) use account::{readings, refresh};

// A lock per request lets an independent process discard abandoned holds even
// if other gateways are still serving the same key. No deadline can safely
// distinguish an abandoned reservation from a long-running stream.
struct Lease {
    name: String,
    _file: NamedTempFile,
}

type Recovered = BTreeMap<String, Counts>;

impl Lease {
    fn acquire(root: &Path) -> Result<Self> {
        let file = tempfile::Builder::new()
            .prefix(".gateway-hold-")
            .rand_bytes(24)
            .tempfile_in(root)?;
        file.as_file().try_lock()?;
        let name = file
            .path()
            .file_name()
            .unwrap()
            .to_str()
            .context("invalid reservation name")?
            .to_owned();
        Ok(Self { name, _file: file })
    }

    // A locked marker represents live work. Once unlocked, an empty marker
    // was abandoned, while a nonempty marker holds a deferred settlement.
    fn recover(root: &Path, name: &str) -> Result<Option<Recovered>> {
        ensure!(
            name.strip_prefix(".gateway-hold-")
                .is_some_and(|id| id.len() == 24 && id.bytes().all(|b| b.is_ascii_alphanumeric())),
            "invalid reservation name"
        );
        let path = root.join(name);
        let file = match fs::File::options().read(true).write(true).open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Some(Default::default()));
            }
            Err(e) => return Err(e.into()),
        };
        match file.try_lock() {
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(e) => Err(e.into()),
            Ok(()) => {
                let mut data = Vec::new();
                file.take(4097).read_to_end(&mut data)?;
                if data.is_empty() {
                    return Ok(Some(Default::default()));
                }
                ensure!(data.len() <= 4096, "oversized deferred budget settlement");
                let counts = nextjson::from_slice(&data)
                    .map_err(|_| anyhow::anyhow!("invalid deferred budget settlement"))?;
                Ok(Some(counts))
            }
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, NsonDeserialize, NsonSerialize)]
struct Estimate {
    tokens: u64,
    cost: u64,
}

fn matches_model(models: &BTreeSet<String>, id: &str) -> bool {
    models.is_empty()
        || models.contains(id)
        || id
            .split_once('/')
            .is_some_and(|(provider, _)| models.contains(&format!("{provider}/*")))
}

#[derive(NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub(in crate::gateway) struct Limit {
    period: String,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    account: Option<Window>,
    generation: String,
    since: i64,
    until: Option<i64>,
    tokens: Option<u64>,
    cost: Option<f64>,
    count_cache: bool,
    input: u64,
    cached: u64,
    output: u64,
    nanos: u64,
    calls: u64,
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    pending: BTreeMap<String, Estimate>,
    #[njson(default, skip_serializing_if = "BTreeSet::is_empty")]
    models: BTreeSet<String>,
}

impl Limit {
    fn new(
        period: &str,
        now: i64,
        account: Option<Window>,
        models: BTreeSet<String>,
        tokens: Option<u64>,
        cost: Option<f64>,
        count_cache: bool,
    ) -> Result<Self> {
        Ok(Self {
            period: period.into(),
            generation: random::<12>()?,
            since: now,
            until: if account.is_some() {
                None
            } else {
                end(period, now, now)?
            },
            account,
            tokens,
            cost,
            count_cache,
            models,
            input: 0,
            cached: 0,
            output: 0,
            nanos: 0,
            calls: 0,
            pending: Default::default(),
        })
    }

    pub(super) fn lifetime(now: i64, tokens: Option<u64>, cost: Option<f64>) -> Result<Self> {
        validate_caps(tokens, cost)?;
        Self::new("total", now, None, BTreeSet::new(), tokens, cost, false)
    }

    pub(super) fn resolve_names(&mut self, cfg: &config::Config) {
        super::names::models(cfg, &mut self.models);
        if let Some(window) = &mut self.account {
            super::names::resolve(cfg, &mut window.pin);
        }
    }
    pub(super) fn account_reference(&self) -> Option<&String> {
        self.account.as_ref().map(|w| &w.pin)
    }

    pub(super) fn model_references(&self) -> impl Iterator<Item = &String> {
        self.models.iter()
    }

    fn reset(&mut self, now: i64, anchor: i64) -> Result<()> {
        if self.account.is_none() {
            self.until = end(&self.period, now, anchor)?;
        }
        self.generation = random::<12>()?;
        self.since = now;
        self.calls = 0;
        self.input = 0;
        self.output = 0;
        self.cached = 0;
        self.nanos = 0;
        self.pending.clear();
        Ok(())
    }
    pub(super) fn advance(
        &mut self,
        root: &Path,
        now: i64,
        live: &mut BTreeMap<String, Option<Recovered>>,
        recover: bool,
    ) -> Result<()> {
        if let Some(window) = &mut self.account
            && self.until.is_none_or(|t| t <= now)
        {
            window.used = None;
        }
        if let Some(until) = self.until
            && until <= now
            && self.account.is_none()
        {
            self.reset(now, until)?;
        }
        if !recover || self.pending.is_empty() {
            return Ok(());
        }
        for name in self.pending.keys() {
            if !live.contains_key(name) {
                live.insert(name.clone(), Lease::recover(root, name)?);
            }
        }
        let mut pending = std::mem::take(&mut self.pending);
        pending.retain(|name, _| {
            let Some(recovered) = &live[name] else {
                return true;
            };
            if let Some(counts) = recovered.get(&self.generation) {
                self.record(counts);
            }
            false
        });
        self.pending = pending;
        Ok(())
    }
    fn record(&mut self, counts: &Counts) {
        self.input = self.input.saturating_add(counts.input);
        self.output = self.output.saturating_add(counts.output);
        self.cached = self.cached.saturating_add(counts.cached);
        self.nanos = self.nanos.saturating_add(counts.nanos);
        if counts.input > 0 || counts.output > 0 {
            self.calls = self.calls.saturating_add(1);
        }
    }
    fn used(&self) -> u64 {
        let input = if self.count_cache {
            self.input
        } else {
            self.input.saturating_sub(self.cached)
        };
        input.saturating_add(self.output)
    }
    fn reserved(&self) -> Estimate {
        self.pending
            .values()
            .fold(Estimate { tokens: 0, cost: 0 }, |sum, v| Estimate {
                tokens: sum.tokens.saturating_add(v.tokens),
                cost: sum.cost.saturating_add(v.cost),
            })
    }
    fn spent(&self) -> bool {
        self.spent_with(Estimate::default())
    }
    fn spent_with(&self, measured: Estimate) -> bool {
        let reserved = self.reserved();
        self.account.as_ref().is_some_and(Window::stopped)
            || self.tokens.is_some_and(|cap| {
                self.used()
                    .saturating_add(reserved.tokens)
                    .saturating_add(measured.tokens)
                    >= cap
            })
            || self.cost.is_some_and(|cap| {
                self.nanos
                    .saturating_add(reserved.cost)
                    .saturating_add(measured.cost)
                    >= nanos(cap)
            })
    }
    pub(super) fn compare(&self, other: &Self) -> std::cmp::Ordering {
        let pressure = |l: &Self| {
            let held = l.reserved();
            let tokens = l.tokens.map_or(0., |cap| {
                l.used().saturating_add(held.tokens) as f64 / cap as f64
            });
            let cost = l.cost.map_or(0., |cap| {
                l.nanos.saturating_add(held.cost) as f64 / nanos(cap) as f64
            });
            let account = l
                .account
                .as_ref()
                .and_then(|a| a.used.zip(a.stop_at))
                .map_or(0., |(used, stop)| used / stop);
            tokens.max(cost).max(account)
        };
        match (self.spent(), other.spent()) {
            (true, true) => self
                .until
                .unwrap_or(i64::MAX)
                .cmp(&other.until.unwrap_or(i64::MAX)),
            (false, false) => pressure(self).total_cmp(&pressure(other)),
            (a, b) => a.cmp(&b),
        }
    }
    pub(super) fn owner_view(&self) -> Value {
        let mut v = self.view();
        if let Some(window) = &self.account {
            let fields = v.as_object_mut().unwrap();
            fields.insert("account".into(), json!(window.pin));
            fields.insert("accountWindow".into(), json!(window.window));
            fields.insert("stopAt".into(), json!(window.stop_at));
            fields.insert("accountUsed".into(), json!(window.used));
        }
        v
    }
    fn reset_at(&self) -> Option<i64> {
        self.until.filter(|t| *t > Timestamp::now().as_second())
    }
    pub(super) fn view(&self) -> Value {
        let held = self.reserved();
        json!({"window":self.period,"models":self.models,"since":self.since,"resetsAt":self.reset_at(),
            "tokens":self.tokens,"cost":self.cost,"countCache":self.count_cache,
            "usedTokens":self.used(),"usedCost":self.nanos as f64/1e9,
            "reservedTokens":held.tokens,"reservedCost":held.cost as f64/1e9,
            "leftTokens":self.tokens.map(|cap|cap.saturating_sub(self.used()).saturating_sub(held.tokens)),
            "leftCost":self.cost.map(|cap|nanos(cap).saturating_sub(self.nanos).saturating_sub(held.cost) as f64/1e9),"spent":self.spent()})
    }
}

/// Changes to caps preserve the current cycle. Resets invalidate outstanding holds.
pub fn configure(
    root: &Path,
    id: &str,
    period: &str,
    tokens: Option<u64>,
    cost: Option<f64>,
    count_cache: bool,
) -> Result<Value> {
    edit(
        root,
        id,
        period,
        Options {
            tokens,
            cost,
            count_cache,
            ..Default::default()
        },
    )
}

#[derive(Default, NsonDeserialize)]
#[njson(default, deny_unknown_fields)]
pub struct Options {
    pub tokens: Option<u64>,
    pub cost: Option<f64>,
    pub count_cache: bool,
    pub models: Vec<String>,
    pub index: Option<usize>,
    pub add: bool,
    pub account: Option<String>,
    pub window: Option<String>,
    pub stop_at: Option<f64>,
}

fn validate_caps(tokens: Option<u64>, cost: Option<f64>) -> Result<()> {
    ensure!(
        tokens != Some(0) && cost.is_none_or(|v| (1e-9..=1e9).contains(&v)),
        "invalid gateway key limit"
    );
    Ok(())
}

pub fn edit(root: &Path, id: &str, period: &str, options: Options) -> Result<Value> {
    let _guard = config::settings_lock(root)?;
    edit_locked(root, id, period, options)
}

pub(in crate::gateway) fn edit_locked(
    root: &Path,
    id: &str,
    period: &str,
    options: Options,
) -> Result<Value> {
    let Options {
        tokens,
        cost,
        count_cache,
        models,
        index,
        add,
        account,
        window,
        stop_at,
    } = options;
    let mut keys = load(root)?;
    let key = keys
        .iter_mut()
        .find(|k| k.id == id)
        .context("unknown gateway key")?;
    let now = Timestamp::now().as_second();
    key.resolve_names(&config::load(root)?)?;
    let limits = &mut key.limits;
    let account = if period == "account" {
        Some(Window::new(root, account, window, stop_at)?)
    } else {
        ensure!(
            account.is_none() && window.is_none() && stop_at.is_none(),
            "account options require an account window"
        );
        None
    };
    if let Some(n) = index {
        ensure!((1..=limits.len()).contains(&n), "unknown budget number");
    }
    match period {
        "list" | "off" | "reset" | "remove" => {
            ensure!(
                tokens.is_none()
                    && cost.is_none()
                    && !count_cache
                    && models.is_empty()
                    && !add
                    && (index.is_none() || matches!(period, "reset" | "remove")),
                "unexpected limit options"
            );
            match period {
                "off" => limits.clear(),
                "remove" => {
                    limits.remove(index.context("specify a budget number")? - 1);
                }
                "reset" => {
                    ensure!(!limits.is_empty(), "this key has no limit to reset");
                    for (i, limit) in limits.iter_mut().enumerate() {
                        if index.is_none_or(|n| n == i + 1) {
                            limit.reset(now, now)?;
                        }
                    }
                }
                _ => return Ok(key.view()),
            }
        }
        _ => {
            ensure!(
                models
                    .iter()
                    .all(|m| m.contains('/') && !m.starts_with("group/")),
                "expected provider/model or provider/*"
            );
            let models = super::models(root, models)?;
            ensure!(
                tokens.is_some() || cost.is_some() || stop_at.is_some(),
                "specify a token or USD limit"
            );
            validate_caps(tokens, cost)?;
            let existing = limits.iter().position(|l| {
                l.period == period
                    && l.models == models
                    && l.account.as_ref().map(Window::scope) == account.as_ref().map(Window::scope)
            });
            ensure!(
                !add || existing.is_none() && index.is_none(),
                "duplicate budget or unexpected index"
            );
            if let Some(i) = existing {
                ensure!(index.is_none_or(|n| n == i + 1), "duplicate budget");
                let limit = &mut limits[i];
                if let (Some(old), Some(new)) = (&mut limit.account, account) {
                    ensure!(
                        old.revision == new.revision,
                        "account authorization changed, remove the old limit before rebinding"
                    );
                    old.stop_at = stop_at;
                }
                limit.tokens = tokens;
                limit.cost = cost;
                limit.count_cache = count_cache;
            } else {
                let limit = Limit::new(period, now, account, models, tokens, cost, count_cache)?;
                if let Some(i) = index {
                    limits[i - 1] = limit;
                } else if !add && !limits.is_empty() {
                    ensure!(
                        limits.len() == 1,
                        "use add to set a new window alongside multiple limits"
                    );
                    limits[0] = limit;
                } else {
                    ensure!(limits.len() < 5, "up to five limits per gateway key");
                    limits.push(limit);
                }
            }
        }
    }
    let view = key.view();
    save(root, &keys)?;
    Ok(view)
}

struct Hold {
    generation: String,
    models: BTreeSet<String>,
    measured: Counts,
}

#[derive(Default, NsonDeserialize, NsonSerialize)]
pub(super) struct Counts {
    input: u64,
    cached: u64,
    output: u64,
    nanos: u64,
}

impl Counts {
    fn estimate(&self, count_cache: bool) -> Estimate {
        let input = if count_cache {
            self.input
        } else {
            self.input.saturating_sub(self.cached)
        };
        Estimate {
            tokens: input.saturating_add(self.output),
            cost: self.nanos,
        }
    }
}

struct Charge {
    root: PathBuf,
    id: String,
    issuer: Option<String>,
    holds: Vec<Hold>,
    lease: Lease,
}

impl Charge {
    fn defer(mut self) -> Result<()> {
        let counts = self
            .holds
            .into_iter()
            .map(|h| (h.generation, h.measured))
            .collect::<BTreeMap<_, _>>();
        let data = nextjson::to_vec(&counts).map_err(anyhow::Error::msg)?;
        self.lease._file.write_all(&data)?;
        self.lease._file.as_file().sync_all()?;
        self.lease._file.keep().map_err(|e| e.error)?;
        Ok(())
    }

    fn settle(&self) -> Result<()> {
        let _guard = config::settings_lock(&self.root)?;
        let mut keys = load(&self.root)?;
        // A child may have been revoked while a response was streaming. Its
        // issuer still pays for the submitted work, unless its window reset.
        let mut changed = false;
        for limit in keys
            .iter_mut()
            .filter(|k| k.id == self.id || Some(k.id.as_str()) == self.issuer.as_deref())
            .flat_map(|k| &mut k.limits)
        {
            let Some(hold) = self.holds.iter().find(|h| h.generation == limit.generation) else {
                continue;
            };
            if limit.pending.remove(&self.lease.name).is_none() {
                continue;
            }
            limit.record(&hold.measured);
            changed = true;
        }
        if changed {
            save(&self.root, &keys)?;
        }
        Ok(())
    }
}

pub(crate) struct Reservation {
    queue: Arc<Queue>,
    charge: Mutex<Option<Charge>>,
    blocked: Vec<Refusal>,
    skipped: Mutex<Option<usize>>,
}

impl Reservation {
    // A classifier, quota lookup or retry may have taken place since admission.
    // Recheck both owners and update the same lease for each selected tariff.
    pub(in crate::gateway) async fn select(
        self: &Arc<Self>,
        access: &super::Access,
        provider: &str,
        model: &str,
        bytes: usize,
        price: impl FnOnce() -> Option<Prices>,
    ) -> Result<Option<Refusal>> {
        let root = {
            let charge = self.charge.lock().unwrap_or_else(|e| e.into_inner());
            charge
                .as_ref()
                .context("reservation already settled")?
                .root
                .clone()
        };
        let target = format!("{provider}/{model}");
        let id = access.id.clone();
        let policy = access.policy;
        let input = bytes.div_ceil(4).max(1) as u64;
        let price = price();
        let reservation = self.clone();
        self.queue
            .run(move || {
                let _guard = config::settings_lock(&root)?;
                let mut keys = load(&root)?;
                let owners = super::issue::authorized(&root, &keys, &id, policy)?.ok_or(Revoked)?;
                let guard = reservation.charge.lock().unwrap_or_else(|e| e.into_inner());
                let charge = guard.as_ref().context("reservation already settled")?;
                ensure!(charge.id == id, Revoked);
                let lease = &charge.lease.name;
                let limits = owners.limits(&mut keys);
                ensure!(limits.len() == charge.holds.len(), Revoked);
                let mut refused = None;
                let mut changed = false;
                for limit in limits {
                    let hold = charge
                        .holds
                        .iter()
                        .find(|h| h.generation == limit.generation)
                        .ok_or(Revoked)?;
                    if !matches_model(&hold.models, &target) {
                        continue;
                    }
                    // Exclude our own estimate, but include usage already reported
                    // by earlier attempts sharing this reservation.
                    let held = limit.pending.remove(lease).ok_or(Revoked)?;
                    let measured = hold.measured.estimate(limit.count_cache);
                    if limit.spent_with(measured) {
                        let denial = Refusal::new(limit, hold.models.clone());
                        if refused.as_ref().is_none_or(|old: &Refusal| {
                            old.until.unwrap_or(i64::MAX) < denial.until.unwrap_or(i64::MAX)
                        }) {
                            refused = Some(denial);
                        }
                    } else {
                        changed |= reserve(limit, input, price, lease, held, measured);
                    }
                }
                drop(guard);
                if changed && refused.is_none() {
                    save(&root, &keys)?;
                }
                Ok(refused)
            })
            .await?
    }

    pub(crate) fn skips(&self, provider: &str, model: &str) -> bool {
        if self.blocked.is_empty() {
            return false;
        }
        let id = format!("{provider}/{model}");
        let Some((index, _)) = self
            .blocked
            .iter()
            .enumerate()
            .filter(|(_, b)| matches_model(&b.models, &id))
            .max_by_key(|(_, b)| b.until.unwrap_or(i64::MAX))
        else {
            return false;
        };
        let mut skipped = self.skipped.lock().unwrap_or_else(|e| e.into_inner());
        if skipped.is_none_or(|i| {
            self.blocked[i].until.unwrap_or(i64::MAX)
                > self.blocked[index].until.unwrap_or(i64::MAX)
        }) {
            *skipped = Some(index);
        }
        true
    }
    pub(crate) fn refusal(&self) -> Option<&Refusal> {
        (*self.skipped.lock().unwrap_or_else(|e| e.into_inner())).map(|i| &self.blocked[i])
    }
    pub(crate) fn add(&self, model: &str, t: Tokens) {
        if let Some(charge) = self
            .charge
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
        {
            for hold in &mut charge.holds {
                if !matches_model(&hold.models, model) {
                    continue;
                }
                let counts = &mut hold.measured;
                let input = t.input.unwrap_or_default();
                counts.input = counts.input.saturating_add(input);
                counts.cached = counts.cached.saturating_add(t.cache_read.min(input));
                counts.output = counts.output.saturating_add(t.output.unwrap_or_default());
                counts.nanos = counts
                    .nanos
                    .saturating_add(nanos(t.estimated_usd.unwrap_or_default()));
            }
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let Some(charge) = self
            .charge
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        else {
            return;
        };
        let _ = self.queue.push(
            Box::new(move || {
                for delay in [5, 25, 100, 0] {
                    match charge.settle() {
                        Ok(()) => return,
                        Err(e) if delay == 0 => {
                            if let Err(recovery) = charge.defer() {
                                eprintln!("gateway key settlement failed: {e}, recovery write failed: {recovery}");
                            }
                            return;
                        },
                        Err(_) => std::thread::sleep(std::time::Duration::from_millis(delay)),
                    }
                }
            }),
            true,
        );
    }
}

pub(crate) enum Admission {
    Wait,
    Allowed(Option<Arc<Reservation>>),
    Spent(Refusal),
}

#[derive(Debug)]
pub(in crate::gateway) struct Revoked;

impl std::fmt::Display for Revoked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("gateway key or permissions changed")
    }
}
impl std::error::Error for Revoked {}

#[derive(Debug)]
pub(crate) struct Refusal {
    period: String,
    until: Option<i64>,
    models: BTreeSet<String>,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("gateway key budget exhausted")
    }
}

impl std::error::Error for Refusal {}

impl Refusal {
    fn new(l: &Limit, models: BTreeSet<String>) -> Self {
        Self {
            period: l.period.clone(),
            until: l.reset_at(),
            models,
        }
    }
    pub(in crate::gateway) fn response(
        &self,
        api: crate::gateway::Api<'_>,
        name: &str,
    ) -> crate::exchange::Response {
        use courierust::courierust_http::StatusCode;
        let scope = if self.models.is_empty() {
            String::new()
        } else {
            format!(
                " for {}",
                self.models
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let reset = match self.until {
            Some(t) => format!(
                "resets at {}",
                Timestamp::from_second(t)
                    .map(|t| t.to_string())
                    .unwrap_or_else(|_| t.to_string())
            ),
            None if self.period == "account" => "waiting for a current account window".to_owned(),
            None => "reset or raise the limit to resume".to_owned(),
        };
        let message = format!(
            "gateway key {name} reached its {} limit{scope}, {reset}",
            self.period
        );
        let body = match api {
            crate::gateway::Api::Messages(_) => {
                json!({"type":"error","error":{"type":"rate_limit_error","message":message,"code":"gateway_key_limit","resetsAt":self.until}})
            }
            crate::gateway::Api::Gemini(_) => {
                json!({"error":{"message":message,"code":429,"status":"RESOURCE_EXHAUSTED","resetsAt":self.until}})
            }
            _ => {
                json!({"error":{"message":message,"code":"gateway_key_limit","type":"rate_limit_error","resetsAt":self.until}})
            }
        };
        let mut response = crate::gateway::json_response(StatusCode::TOO_MANY_REQUESTS, &body);
        if let Some(until) = self.until {
            let seconds = until.saturating_sub(Timestamp::now().as_second()).max(1) as u64;
            response
                .headers
                .insert("retry-after".into(), seconds.to_string().into());
        } else if self.period == "account" {
            response
                .headers
                .insert("retry-after".into(), 300u64.to_string().into());
        }
        response
    }
}

fn reserve(
    limit: &mut Limit,
    input: u64,
    price: Option<Prices>,
    lease: &str,
    previous: Estimate,
    measured: Estimate,
) -> bool {
    let output = limit.output.checked_div(limit.calls).unwrap_or_default();
    let tokens = input.saturating_add(output);
    let cost = price.map_or_else(
        || limit.nanos.checked_div(limit.calls).unwrap_or_default(),
        |p| nanos((input as f64 * p.input + output as f64 * p.output) / 1e6),
    );
    let next = Estimate {
        tokens: tokens.saturating_add(measured.tokens).max(previous.tokens),
        cost: cost.saturating_add(measured.cost).max(previous.cost),
    };
    limit.pending.insert(lease.to_owned(), next);
    previous != next
}

// A key without limits at admission has no lease. Reject a delayed dispatch
// if an administrator has since added a budget to either owner.
pub(in crate::gateway) async fn check_unlimited(
    queue: &Arc<Queue>,
    root: &Path,
    access: &super::Access,
) -> Result<()> {
    let root = root.to_owned();
    let id = access.id.clone();
    let policy = access.policy;
    queue
        .run(move || {
            let mut keys = super::load(&root)?;
            let owners = super::issue::authorized(&root, &keys, &id, policy)?.ok_or(Revoked)?;
            ensure!(owners.limits(&mut keys).is_empty(), Revoked);
            Ok(())
        })
        .await?
}

pub(in crate::gateway) async fn admit(
    queue: &Arc<Queue>,
    root: &Path,
    access: &super::Access,
    ticket: Option<Arc<super::traffic::Ticket>>,
    readings: account::Readings,
    bytes: usize,
    direct: Option<(String, Option<Prices>)>,
) -> Result<Admission> {
    let root = root.to_owned();
    let id = access.id.clone();
    let policy = access.policy;
    let renamed = access.renamed.clone();
    let worker = queue.clone();
    queue
        .run(move || {
            let _guard = config::settings_lock(&root)?;
            let mut keys = load(&root)?;
            let owners = super::issue::authorized(&root, &keys, &id, policy)?.ok_or(Revoked)?;
            if let Some(ticket) = ticket
                && !ticket.commit(&keys)
            {
                // A lower cap took effect during upload or quota inspection.
                // Return to the queue before creating any budget holds.
                return Ok(Admission::Wait);
            }
            let issuer = owners.issuer.map(|i| keys[i].id.clone());
            let mut limits = owners.limits(&mut keys);
            let changed = readings.apply(&mut limits)?;
            if limits.is_empty() {
                return Ok(Admission::Allowed(None));
            }
            // Keep request-specific aliases out of the stored registry. A
            // later catalog may already have renamed the provider again.
            let scopes = limits
                .iter()
                .map(|limit| {
                    let mut models = limit.models.clone();
                    if let Some(cfg) = &renamed {
                        super::names::models(cfg, &mut models);
                    }
                    models
                })
                .collect::<Vec<_>>();
            let applies = |models: &BTreeSet<String>| {
                models.is_empty()
                    || direct
                        .as_ref()
                        .is_some_and(|(id, _)| matches_model(models, id))
            };
            if let Some((limit, models)) = limits
                .iter()
                .zip(&scopes)
                .filter(|(l, models)| applies(models) && l.spent())
                .max_by_key(|(l, _)| l.until.unwrap_or(i64::MAX))
            {
                let refusal = Refusal::new(limit, models.clone());
                if changed {
                    save(&root, &keys)?;
                }
                return Ok(Admission::Spent(refusal));
            }
            let mut holds = Vec::new();
            let mut blocked = Vec::new();
            let lease = Lease::acquire(&root)?;
            for (limit, models) in limits.into_iter().zip(scopes) {
                holds.push(Hold {
                    generation: limit.generation.clone(),
                    models: models.clone(),
                    measured: Default::default(),
                });
                if limit.spent() {
                    blocked.push(Refusal::new(limit, models));
                    continue;
                }
                let applies_now = applies(&models);
                if applies_now {
                    reserve(
                        limit,
                        bytes.div_ceil(4).max(1) as u64,
                        direct.as_ref().and_then(|(_, p)| *p),
                        &lease.name,
                        Estimate::default(),
                        Estimate::default(),
                    );
                } else {
                    // A later fallback may use this model. Keep a recovery
                    // reference without reserving tokens for an unchosen route.
                    limit
                        .pending
                        .insert(lease.name.clone(), Estimate { tokens: 0, cost: 0 });
                }
            }
            // Publish reservations and generation IDs in one atomic replacement.
            save(&root, &keys)?;
            Ok(Admission::Allowed(Some(Arc::new(Reservation {
                blocked,
                skipped: Default::default(),
                queue: worker,
                charge: Mutex::new(Some(Charge {
                    root,
                    id,
                    issuer,
                    holds,
                    lease,
                })),
            }))))
        })
        .await?
}
