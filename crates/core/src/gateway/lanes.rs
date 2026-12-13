//! One queue per upstream credential, shared by every model and gateway key.
//! Only the small set of in-flight requests participates in arbitration.
use super::{
    Api, Config, Gateway, Provider, Target, accounts, json_response,
    keys::{
        self, Access,
        traffic::{Conversations, Session, Ticket},
    },
    rate_limit::RateLimits,
    telemetry::PendingAttempt,
};
use crate::exchange::Response;
use courierust::courierust_http::StatusCode;
use nextjson::{NsonSerialize, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{sync::Notify, time::Instant};

// Allow one second for differences in connection setup time at the vendor.
const MINUTE: Duration = Duration::from_secs(61);
const RPM_WAIT: Duration = Duration::from_secs(120);
const CHECK: Duration = Duration::from_secs(2);

#[derive(Default, Clone, Copy)]
struct Policy {
    concurrency: u16,
    accounts: u16,
    sessions: u16,
    rpm: u16,
    queue: u16,
    wait: u16,
}

fn provider(lane: &str) -> &str {
    lane.split_once(['#', '@']).map_or(lane, |(name, _)| name)
}

#[derive(Clone)]
pub(crate) struct Choice {
    name: String,
    target: Option<(usize, usize)>,
    cooldown: Cooldown,
}

#[derive(Clone, Copy)]
enum Cooldown {
    None,
    Account(Instant),
    Model,
}

impl Choice {
    pub(crate) fn new(name: String) -> Self {
        Self {
            name,
            target: None,
            cooldown: Cooldown::None,
        }
    }

    pub(crate) fn paused(name: String, until: Instant) -> Self {
        Self {
            name,
            target: None,
            cooldown: Cooldown::Account(until),
        }
    }

    pub(crate) fn account_paused(&self) -> bool {
        matches!(self.cooldown, Cooldown::Account(until) if Instant::now() < until)
    }

    pub(super) fn set_target(&mut self, target: Target) {
        self.target = Some((target.provider, target.model));
    }

    pub(super) fn for_api(mut self, target: Target) -> Self {
        self.cooldown = Cooldown::Model;
        self.set_target(target);
        self
    }
}

#[derive(Default)]
struct History {
    sent: VecDeque<Instant>,
    sessions: Conversations,
}

impl History {
    fn prune(&mut self, now: Instant) -> bool {
        while self.sent.front().is_some_and(|t| *t + MINUTE <= now) {
            self.sent.pop_front();
        }
        self.sessions.prune(now);
        !self.sent.is_empty() || !self.sessions.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Slot,
    Rpm,
    Reserved,
    Sent,
    // An additional exchange is waiting for RPM while retaining its slot.
    ExchangeRpm(u64),
}

impl Phase {
    fn waiting(self) -> bool {
        matches!(self, Self::Slot | Self::Rpm)
    }
}

struct Turn {
    lane: String,
    request: Option<u64>,
    phase: Phase,
    session: Option<Session>,
    answered: bool,
}

#[derive(Default)]
struct State {
    next: u64,
    current: Option<Arc<Config>>,
    policies: HashMap<String, Policy>,
    defaults: HashMap<String, (u16, u16)>,
    overrides: HashMap<String, u16>,
    turns: BTreeMap<u64, Turn>,
    history: HashMap<String, History>,
    sweep: Option<Instant>,
}

#[derive(Default)]
pub(super) struct Lanes {
    state: Mutex<State>,
    changed: Notify,
}

#[derive(Default, NsonSerialize)]
pub(super) struct Counts {
    pub busy: u16,
    pub waiting: u16,
    pub limit: u16,
}

#[derive(Default)]
pub(super) struct View {
    pub data: BTreeMap<String, Counts>,
    pub requests: HashMap<u64, (&'static str, String)>,
}

impl Lanes {
    // The HTTP lease ends at EOF. A batched tool can still be processing
    // other queries when a previously used route is removed or rotated.
    pub(super) fn tool_current(&self, config: &Arc<Config>, target: Target) -> bool {
        let old = &config.providers[target.provider];
        let state = self.lock();
        state.policies.contains_key(&old.id)
            && state.current.as_ref().is_some_and(|current| {
                Arc::ptr_eq(current, config)
                    || compatible_model(current, old, Some(&old.models[target.model]), true)
            })
    }

    pub(super) fn observe_limit(
        &self,
        limits: &RateLimits,
        model: &str,
        headers: &courierust::courierust_http::HeaderMap,
    ) {
        if limits.observe(model, headers) {
            self.changed.notify_waiters();
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn configure(&self, config: &Arc<Config>) {
        let mut state = self.lock();
        state.current = Some(config.clone());
        state.policies.clear();
        state.overrides.clear();
        state.defaults.retain(|plugin, _| {
            config
                .providers
                .iter()
                .any(|p| p.subscription_plugin.as_ref() == Some(plugin))
        });
        for p in &config.providers {
            if config.disabled_providers.contains(&p.id) {
                continue;
            }
            let defaults = p
                .subscription_plugin
                .as_ref()
                .and_then(|name| state.defaults.get(name))
                .copied()
                .unwrap_or_default();
            state.policies.insert(
                p.id.clone(),
                Policy {
                    concurrency: p.max_concurrency.unwrap_or(defaults.0),
                    accounts: p.max_accounts.unwrap_or(defaults.1),
                    sessions: p.max_sessions,
                    rpm: p.max_rpm,
                    queue: p.queue_limit,
                    wait: p.queue_wait,
                },
            );
            let separator = if p.subscription_plugin.is_some() {
                '@'
            } else {
                '#'
            };
            for (id, &limit) in &p.account_concurrency {
                state
                    .overrides
                    .insert(format!("{}{separator}{id}", p.id), limit);
            }
        }
        drop(state);
        self.changed.notify_waiters();
    }

    // Use the same validated manifest as account selection. A plugin can
    // change its defaults independently of a gateway catalog refresh.
    pub(super) fn plugin_defaults(&self, plugin: &str, defaults: (u16, u16)) {
        let mut state = self.lock();
        if state.defaults.get(plugin).copied().unwrap_or_default() == defaults {
            return;
        }
        let Some(config) = state.current.clone() else {
            return;
        };
        state.defaults.insert(plugin.to_owned(), defaults);
        for p in &config.providers {
            if p.subscription_plugin.as_deref() == Some(plugin)
                && let Some(policy) = state.policies.get_mut(&p.id)
            {
                policy.concurrency = p.max_concurrency.unwrap_or(defaults.0);
                policy.accounts = p.max_accounts.unwrap_or(defaults.1);
            }
        }
        drop(state);
        self.changed.notify_waiters();
    }

    pub(super) fn view(&self, access: &Access) -> View {
        let mut view = View::default();
        let state = self.lock();
        for turn in state.turns.values() {
            let name = provider(&turn.lane);
            if let Some(request) = turn.request {
                let phase = match turn.phase {
                    Phase::Slot => "slot",
                    Phase::Rpm | Phase::ExchangeRpm(_) => "rpm",
                    _ => "upstream",
                };
                view.requests.insert(request, (phase, name.into()));
            }
            if !access.may_observe_routes() {
                continue;
            }
            let lane = if access.named() { name } else { &turn.lane };
            let count = view.data.entry(lane.into()).or_default();
            if !access.named() {
                count.limit = state.policy(lane).map_or(0, |p| p.concurrency);
            }
            if turn.phase.waiting() {
                count.waiting += 1;
            } else {
                count.busy += 1;
            }
        }
        view
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    Revoked,
    Unavailable,
    Sessions,
    Full,
    Timeout,
    Rate(Duration),
    Cooling(Duration),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "upstream admission failed ({self:?})")
    }
}

impl std::error::Error for Refusal {}

impl Refusal {
    pub(super) fn response(self, api: Api<'_>) -> Response {
        let (code, message, retry) = match self {
            Self::Revoked => return keys::denied(api),
            Self::Cooling(wait) => return super::rate_limit::response(wait),
            Self::Unavailable => {
                return super::failure(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "upstream configuration changed",
                );
            }
            Self::Sessions => (
                "account_sessions",
                "Active conversation limit reached on all eligible accounts.",
                None,
            ),
            Self::Full => ("queue_full", "The upstream request queue is full.", Some(1)),
            Self::Timeout => (
                "queue_timeout",
                "The upstream request exceeded its queue wait limit.",
                Some(1),
            ),
            Self::Rate(wait) => (
                "rpm_limit",
                "The upstream requests-per-minute limit has been reached.",
                Some(wait.as_secs() + u64::from(wait.subsec_nanos() != 0)),
            ),
        };
        let error = json!({"type":"rate_limit_error","code":code,"message":message});
        let body = match api {
            Api::Messages(_) => json!({"type":"error","error":error}),
            Api::Gemini(_) => {
                json!({"error":{"code":429,"status":"RESOURCE_EXHAUSTED","message":message,"reason":code}})
            }
            _ => json!({"error":error}),
        };
        let mut response = json_response(StatusCode::TOO_MANY_REQUESTS, &body);
        if let Some(seconds) = retry {
            response
                .headers
                .insert("retry-after".into(), seconds.max(1).to_string().into());
        } else {
            response.headers.insert(
                "x-should-retry".into(),
                courierust::courierust_http::HeaderValue::from_static("false"),
            );
        }
        response
    }
}

struct Wait {
    phase: Phase,
    until: Option<Instant>,
}

#[derive(Default)]
struct Occupancy {
    slots_full: bool,
    reserved: usize,
    before: usize,
    queued: usize,
}

// Only the newest `limit` submissions constrain the next rolling window,
// including after a live reduction. Earlier waiters consume the next openings.
fn opening(sent: &VecDeque<Instant>, limit: usize, ahead: usize, now: Instant) -> Option<Instant> {
    let used = sent.len().min(limit);
    let position = used + ahead;
    if position < limit {
        return None;
    }
    let origin = sent
        .get(sent.len() - used + position % limit)
        .copied()
        .unwrap_or(now);
    Some(origin + MINUTE * (position / limit) as u32)
}

impl State {
    fn policy(&self, lane: &str) -> Option<Policy> {
        let mut policy = *self.policies.get(provider(lane))?;
        if let Some(&limit) = self.overrides.get(lane) {
            policy.concurrency = limit;
        }
        Some(policy)
    }

    // Recheck a provisional grant against dispatched work and earlier grants.
    // Later reservations must not block the first submitter after a reduction.
    fn occupancy(
        &self,
        id: u64,
        lane: &str,
        session: Option<Session>,
        policy: Policy,
        submitting: bool,
    ) -> Result<Occupancy, Refusal> {
        let mut busy = 0;
        let mut occupied = Occupancy::default();
        let mut active = HashSet::new();
        let mut pending = HashSet::new();
        let sessions = self.history.get(lane).map(|h| &h.sessions);
        for (&other, turn) in &self.turns {
            if submitting && turn.phase == Phase::Reserved && other >= id {
                continue;
            }
            if turn.lane == lane {
                if turn.phase.waiting() {
                    occupied.before += usize::from(other < id);
                    occupied.queued += usize::from(other != id);
                } else {
                    busy += 1;
                    occupied.reserved += usize::from(
                        turn.phase == Phase::Reserved
                            || matches!(turn.phase, Phase::ExchangeRpm(order) if order < id),
                    );
                    if policy.sessions > 0
                        && session.is_some()
                        && turn.phase == Phase::Reserved
                        && let Some(s) = turn.session
                        && sessions.is_none_or(|seen| !seen.contains(&s))
                    {
                        pending.insert(s);
                    }
                }
            } else if policy.accounts > 0
                && !turn.phase.waiting()
                && provider(&turn.lane) == provider(lane)
            {
                active.insert(&turn.lane);
            }
        }
        if policy.sessions > 0
            && let Some(s) = session
            && !pending.contains(&s)
        {
            let remaining = policy.sessions.saturating_sub(pending.len() as u16);
            if sessions.map_or(remaining == 0, |seen| seen.full(s, remaining)) {
                return Err(Refusal::Sessions);
            }
        }
        occupied.slots_full = (policy.concurrency > 0 && busy >= policy.concurrency)
            || (busy == 0 && policy.accounts > 0 && active.len() >= usize::from(policy.accounts));
        Ok(occupied)
    }

    // Queue positions remain stable when a later request has a free alternative.
    fn check(
        &mut self,
        id: u64,
        lane: &str,
        session: Option<Session>,
        start: Instant,
        now: Instant,
    ) -> Result<Option<Wait>, Refusal> {
        let policy = self.policy(lane).ok_or(Refusal::Unavailable)?;
        let deadline = (policy.wait > 0).then(|| start + Duration::from_secs(policy.wait.into()));
        if deadline.is_some_and(|end| now >= end) {
            return Err(Refusal::Timeout);
        }
        if self.history.get_mut(lane).is_some_and(|h| !h.prune(now)) {
            self.history.remove(lane);
        }
        let Occupancy {
            slots_full,
            reserved,
            before,
            queued,
        } = self.occupancy(id, lane, session, policy, false)?;
        let rpm = self
            .history
            .get(lane)
            .filter(|h| policy.rpm > 0 && !h.sent.is_empty())
            .and_then(|h| opening(&h.sent, usize::from(policy.rpm), reserved + before, now));
        let rate_full = policy.rpm > 0 && (rpm.is_some() || reserved >= usize::from(policy.rpm));
        if !slots_full && !rate_full && before == 0 {
            return Ok(None);
        }
        if policy.queue > 0
            && queued >= usize::from(policy.queue)
            && self.turns.get(&id).is_none_or(|turn| turn.lane != lane)
        {
            return Err(Refusal::Full);
        }
        if rate_full && !slots_full {
            let end = deadline.map_or(start + RPM_WAIT, |d| d.min(start + RPM_WAIT));
            if let Some(at) = rpm
                && at > end
            {
                return Err(Refusal::Rate(at - now));
            }
            if now >= end {
                return Err(Refusal::Timeout);
            }
            return Ok(Some(Wait {
                phase: Phase::Rpm,
                until: Some(rpm.unwrap_or(end)),
            }));
        }
        Ok(Some(Wait {
            phase: Phase::Slot,
            until: deadline,
        }))
    }

    fn choose(
        &mut self,
        lease: &mut Lease,
        scope: Scope<'_>,
        lanes: &[Choice],
        start: Instant,
        enqueue: bool,
    ) -> Result<Result<usize, Wait>, Refusal> {
        // Assign arrival order in the same critical section as admission.
        let id = if lease.id == 0 {
            self.next + 1
        } else {
            lease.id
        };
        let Scope {
            request,
            session,
            gateway,
            ..
        } = scope;
        let now = Instant::now();
        if !self.history.is_empty() && self.sweep.is_none_or(|t| now >= t) {
            self.history.retain(|_, h| h.prune(now));
            self.sweep = Some(now + MINUTE);
        }
        let mut first: Option<(&String, Wait)> = None;
        let mut refused = None;
        let mut recovery: Option<Instant> = None;
        let mut cooling: Option<Duration> = None;
        for (index, choice) in lanes.iter().enumerate() {
            let lane = &choice.name;
            let target = choice
                .target
                .map(|(p, m)| (p, gateway.config.providers[p].models[m].as_str()));
            // A published removal or rotation invalidates waiters even if an
            // older stream still occupies the credential indefinitely.
            if !lease.compatible(self, lane, target.map(|(_, model)| model)) {
                refused.get_or_insert(Refusal::Unavailable);
                continue;
            }
            let paused = match (choice.cooldown, target) {
                (Cooldown::Account(at), _) => (at > now).then_some(at),
                (Cooldown::Model, Some((p, model))) => {
                    if let Some(window) = gateway.rate_limits[p]
                        .active(gateway.config.providers[p].original_id(model))
                    {
                        let wait = window.remaining(now);
                        cooling = Some(cooling.map_or(wait, |t| t.min(wait)));
                        let Some(at) = window.deadline() else {
                            continue;
                        };
                        Some(at)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(at) = paused {
                recovery = Some(recovery.map_or(at, |t| t.min(at)));
                continue;
            }
            match self.check(id, lane, session, start, now) {
                Ok(None) => {
                    if let (Cooldown::Model, Some((p, _))) = (choice.cooldown, target) {
                        lease.limits = Some((p, gateway.rate_limits[p].clone()));
                    }
                    self.next = self.next.max(id);
                    lease.id = id;
                    let previous = self.turns.insert(
                        id,
                        Turn {
                            lane: lane.clone(),
                            request,
                            phase: Phase::Reserved,
                            session,
                            answered: false,
                        },
                    );
                    if previous.is_some_and(|t| t.lane != *lane) {
                        lease.pool.changed.notify_waiters();
                    }
                    return Ok(Ok(index));
                }
                Ok(Some(wait)) => {
                    if let Some((_, prior)) = &mut first {
                        if let Some(at) = wait.until {
                            prior.until = Some(prior.until.map_or(at, |t| t.min(at)));
                        }
                    } else {
                        first = Some((lane, wait));
                    }
                }
                Err(reason) => {
                    refused.get_or_insert(reason);
                }
            }
        }
        let Some((lane, mut wait)) = first else {
            return Err(refused
                .or_else(|| cooling.map(Refusal::Cooling))
                .unwrap_or(Refusal::Unavailable));
        };
        if let Some(at) = recovery {
            wait.until = Some(wait.until.map_or(at, |t| t.min(at)));
        }
        if !enqueue {
            return Ok(Err(wait));
        }
        self.next = self.next.max(id);
        lease.id = id;
        let turn = self.turns.entry(id).or_insert_with(|| Turn {
            lane: lane.clone(),
            request,
            phase: wait.phase,
            session: None,
            answered: false,
        });
        if turn.lane != *lane {
            turn.lane.clone_from(lane);
            lease.pool.changed.notify_waiters();
        }
        turn.phase = wait.phase;
        Ok(Err(wait))
    }
}

pub(crate) struct Lease {
    pool: Arc<Lanes>,
    config: Arc<Config>,
    limits: Option<(usize, Arc<RateLimits>)>,
    check_modalities: bool,
    id: u64,
    pub(crate) queued_ms: u64,
}

impl Lease {
    pub(super) fn current(&self, model: &str) -> bool {
        let state = self.pool.lock();
        state.turns.get(&self.id).is_some_and(|turn| {
            state.policy(&turn.lane).is_some() && self.compatible(&state, &turn.lane, Some(model))
        })
    }

    pub(super) fn matches_key(&self, fingerprint: &str) -> bool {
        self.pool.lock().turns.get(&self.id).is_some_and(|t| {
            t.lane
                .split_once('#')
                .is_some_and(|(_, id)| id == fingerprint)
        })
    }

    // A saved key is rotated by assigning a new key_env. The old key file
    // can still exist, so checking its fingerprint alone is insufficient.
    fn compatible(&self, state: &State, lane: &str, model: Option<&str>) -> bool {
        let Some(current) = &state.current else {
            return false;
        };
        if Arc::ptr_eq(current, &self.config) {
            return true;
        }
        let name = provider(lane);
        let Some(old) = self.config.providers.iter().find(|p| p.id == name) else {
            return false;
        };
        compatible_model(current, old, model, self.check_modalities)
    }
}

fn compatible_model(
    current: &Config,
    old: &Provider,
    model: Option<&str>,
    check_modalities: bool,
) -> bool {
    current.providers.iter().any(|p| {
        p.id == old.id
            && p.key_env == old.key_env
            && p.endpoints == old.endpoints
            && p.subscription_plugin == old.subscription_plugin
            && p.subscription() == old.subscription()
            && p.web_site == old.web_site
            && p.offline_gguf == old.offline_gguf
            && p.remote_gateway == old.remote_gateway
            && (!old.native_fetch || p.native_fetch)
            && (!old.searches || p.searches)
            && model.is_none_or(|m| {
                p.models.iter().any(|name| name == m)
                    && !p.delisted(m)
                    && p.original_id(m) == old.original_id(m)
                    && p.same_submission(old, m)
                    && (!check_modalities
                        || p.catalog_specs.get(m).and_then(|s| s.modalities.as_ref())
                            == old.catalog_specs.get(m).and_then(|s| s.modalities.as_ref()))
                    && p.model_apis.get(m) == old.model_apis.get(m)
                    && p.fast_offered.contains(m) == old.fast_offered.contains(m)
                    && p.model_directory
                        .as_ref()
                        .and_then(|d| d.service_tiers.get(m))
                        == old
                            .model_directory
                            .as_ref()
                            .and_then(|d| d.service_tiers.get(m))
                    && p.model_protocols.get(m) == old.model_protocols.get(m)
            })
    })
}

impl Lease {
    // An unsent reservation blocks other admissions but consumes no RPM.
    // Multiple HTTP exchanges in one attempt share its concurrency permit.
    fn send_at(&self, model: &str, start: Instant) -> Result<Option<Instant>, Refusal> {
        let mut state = self.pool.lock();
        let turn = state.turns.get(&self.id).ok_or(Refusal::Unavailable)?;
        let policy = state.policy(&turn.lane).ok_or(Refusal::Unavailable)?;
        if !self.compatible(&state, &turn.lane, Some(model)) {
            return Err(Refusal::Unavailable);
        }
        let now = Instant::now();
        let first = turn.phase == Phase::Reserved;
        // Preparation can await credentials and budgets after reservation.
        // Only a first submission can move to a different model at this point.
        if first
            && let Some((p, limits)) = &self.limits
            && let Some(window) = limits.active(self.config.providers[*p].original_id(model))
        {
            return Err(Refusal::Cooling(window.remaining(now)));
        }
        let lane = turn.lane.clone();
        let session = turn.session.filter(|_| policy.sessions > 0);
        let phase = turn.phase;
        if first && (policy.concurrency > 0 || policy.accounts > 0 || session.is_some()) {
            if let Some(h) = state.history.get_mut(&lane) {
                h.sessions.prune(now);
            }
            if state
                .occupancy(self.id, &lane, session, policy, true)?
                .slots_full
            {
                // No wait here. An adapter may already own its profile lock.
                return Err(Refusal::Unavailable);
            }
        }
        if policy.rpm > 0 {
            let limit = usize::from(policy.rpm);
            // A retry joins the RPM queue at the time of the exchange. The
            // original turn ID would let a long-running job skip other waits.
            let order = match phase {
                Phase::ExchangeRpm(order) => order,
                _ => state.next + 1,
            };
            let mut reserved = 0;
            let mut busy = 0;
            let mut earlier = 0;
            for (&id, t) in state.turns.iter().filter(|(_, t)| t.lane == lane) {
                busy += usize::from(!t.phase.waiting());
                match t.phase {
                    Phase::Reserved if !first || id < self.id => reserved += 1,
                    Phase::ExchangeRpm(n) if !first && n < order => reserved += 1,
                    Phase::Rpm if !first && id < order => earlier += 1,
                    _ => (),
                }
            }
            // A queued turn cannot use an opening until it has a slot. A
            // held exchange must be able to finish and release that slot.
            reserved += if policy.concurrency == 0 {
                earlier
            } else {
                earlier.min(usize::from(policy.concurrency).saturating_sub(busy))
            };
            let history = state.history.entry(lane.clone()).or_default();
            history.prune(now);
            if let Some(at) = opening(&history.sent, limit, reserved, now) {
                let wait = if policy.wait == 0 {
                    RPM_WAIT
                } else {
                    RPM_WAIT.min(Duration::from_secs(policy.wait.into()))
                };
                if first || at > start + wait {
                    return Err(Refusal::Rate(at - now));
                }
                state.next = state.next.max(order);
                state.turns.get_mut(&self.id).unwrap().phase = Phase::ExchangeRpm(order);
                return Ok(Some(at));
            }
            history.sent.push_back(now);
        }
        if first && let Some(s) = session {
            state.history.entry(lane).or_default().sessions.enter(s);
        }
        let turn = state.turns.get_mut(&self.id).unwrap();
        if first {
            turn.session = session;
        }
        turn.phase = Phase::Sent;
        drop(state);
        if policy.rpm > 0 {
            self.pool.changed.notify_waiters();
        }
        Ok(None)
    }

    pub(crate) fn submit(&self, model: &str) -> Result<(), Refusal> {
        self.send_at(model, Instant::now()).map(|_| ())
    }

    pub(super) fn answered(&self) {
        if let Some(turn) = self.pool.lock().turns.get_mut(&self.id) {
            turn.answered = true;
        }
    }
}

pub(crate) struct Client<'a> {
    pub(super) scope: Scope<'a>,
    pub(super) lease: &'a Lease,
    pub(super) model: &'a str,
}

impl Client<'_> {
    pub(crate) fn generation(&self) -> bool {
        self.scope
            .tool_policy
            .is_some_and(|policy| policy.generation())
    }

    pub(crate) async fn send(
        &self,
        request: crate::exchange::Outbound,
    ) -> anyhow::Result<Response> {
        self.admit(|| async {
            if self.scope.tool_policy.is_some() {
                self.scope.revalidate().await?;
            }
            Ok(())
        })
        .await?;
        let client = &self.scope.gateway.client;
        if self.generation() {
            return client
                .send_with_read_timeout(request, super::mcp::GENERATION_TIMEOUT)
                .await;
        }
        client.send(request).await
    }

    // Follow-up requests share a turn, but each needs its own RPM opening.
    // Release exchange-specific resources while waiting, then prepare them
    // again against the current credentials and permissions before charging.
    pub(super) async fn admit<T, F: Future<Output = anyhow::Result<T>>>(
        &self,
        prepare: impl Fn() -> F,
    ) -> anyhow::Result<(T, u64)> {
        let start = Instant::now();
        let gw = self.scope.gateway;
        let mut queued = None;
        loop {
            let ready = prepare().await?;
            let change = self.lease.pool.changed.notified();
            let Some(at) = self.lease.send_at(self.model, start)? else {
                self.scope.submitted();
                let ms = queued
                    .as_ref()
                    .map_or(0, |_| (start.elapsed().as_millis() as u64).max(1));
                return Ok((ready, ms));
            };
            drop(ready);
            queued.get_or_insert_with(|| QueueTime(self.scope.attempt, start));
            tokio::select! {
                _ = gw.traffic.shutdown.cancelled() => return Err(Refusal::Unavailable.into()),
                _ = change => (),
                _ = tokio::time::sleep_until(at.min(Instant::now() + CHECK)) => (),
            }
            if !self.scope.access.can_publish(gw).await {
                return Err(Refusal::Revoked.into());
            }
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if self.id == 0 {
            return;
        }
        let mut state = self.pool.lock();
        let Some(turn) = state.turns.remove(&self.id) else {
            return;
        };
        if turn.phase != Phase::Reserved
            && let Some(session) = turn.session
            && let Some(h) = state.history.get_mut(&turn.lane)
        {
            h.sessions.leave(session, turn.answered);
            if h.sessions.is_empty() && h.sent.is_empty() {
                state.history.remove(&turn.lane);
            }
        }
        drop(state);
        self.pool.changed.notify_waiters();
    }
}

// Only waits after begin_attempt need a live update. Include interrupted
// waits and the time spent on accounts rejected before submission.
#[derive(Clone, Copy)]
enum Dispatch<'a> {
    Attempt(&'a PendingAttempt),
    // A response stream can outlive PendingAttempt. Its follow-ups share
    // the original wire name and tier, and only add to the queue duration.
    Continuation(&'a AtomicU64),
}

struct QueueTime<'a>(Option<Dispatch<'a>>, Instant);

impl Drop for QueueTime<'_> {
    fn drop(&mut self) {
        let ms = (self.1.elapsed().as_millis() as u64).max(1);
        match self.0 {
            Some(Dispatch::Attempt(attempt)) => attempt.queued(ms),
            Some(Dispatch::Continuation(wait)) => {
                wait.fetch_add(ms, Ordering::Relaxed);
            }
            None => (),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Scope<'a> {
    pub(super) tool_policy: Option<&'a super::mcp::Policy<'a>>,
    gateway: &'a Gateway,
    access: &'a Access,
    request: Option<u64>,
    session: Option<Session>,
    attempt: Option<Dispatch<'a>>,
    tier: Option<&'static str>,
    wire: Option<&'a str>,
}

impl<'a> Scope<'a> {
    pub(crate) fn root(&self) -> &'a std::path::Path {
        &self.gateway.root
    }

    pub(super) fn new(
        gateway: &'a Gateway,
        access: &'a Access,
        ticket: Option<&Ticket>,
        session: Option<Session>,
    ) -> Self {
        Self {
            gateway,
            access,
            request: ticket.map(Ticket::id),
            tool_policy: None,
            session,
            attempt: None,
            tier: None,
            wire: None,
        }
    }

    pub(super) fn for_attempt(
        self,
        attempt: &'a PendingAttempt,
        tier: Option<&'static str>,
        wire: Option<&'a str>,
    ) -> Self {
        Self {
            attempt: Some(Dispatch::Attempt(attempt)),
            tier,
            wire,
            ..self
        }
    }

    pub(super) fn for_continuation(self, wait: &'a AtomicU64) -> Self {
        Self {
            attempt: Some(Dispatch::Continuation(wait)),
            ..self
        }
    }

    pub(crate) fn submitted(self) {
        if let Some(name) = self.wire {
            self.sent_model(name);
        }
        if let Some(Dispatch::Attempt(attempt)) = self.attempt {
            attempt.sent(self.tier);
        }
    }

    pub(crate) async fn revalidate(self) -> Result<(), Refusal> {
        let current = match self.tool_policy {
            Some(policy) => policy.current(self.gateway, self.access).await,
            None => self.access.can_publish(self.gateway).await,
        };
        if !current {
            return Err(Refusal::Revoked);
        }
        Ok(())
    }

    pub(crate) fn sent_model(self, name: &str) {
        if let Some(Dispatch::Attempt(attempt)) = self.attempt {
            attempt.sent_model(name);
        }
    }

    pub(crate) fn has_wire_override(self) -> bool {
        self.wire.is_some()
    }

    pub(crate) fn with_tier(self, tier: Option<&'static str>) -> Self {
        Self { tier, ..self }
    }

    pub(crate) fn tier(self) -> Option<&'static str> {
        self.tier
    }

    pub(super) fn lane(&self, p: &Provider) -> Result<Choice, Refusal> {
        if p.key_env.is_empty() {
            return Ok(Choice::new(p.id.clone()));
        }
        let key = crate::config::provider_key(&self.gateway.root, &p.key_env)
            .ok()
            .flatten()
            .ok_or(Refusal::Unavailable)?;
        Ok(Choice::new(format!(
            "{}#{}",
            p.id,
            accounts::key_id(self.gateway, &zeroize::Zeroizing::new(key))
        )))
    }

    fn lease(self) -> Lease {
        Lease {
            pool: self.gateway.lanes.clone(),
            config: self.gateway.config.clone(),
            limits: None,
            check_modalities: self.tool_policy.is_some(),
            id: 0,
            queued_ms: 0,
        }
    }

    // Reserve the available slot before returning. A separate readiness check
    // can lose a race and leave a group waiting despite a free alternative.
    pub(super) fn try_take(self, lanes: &[Choice]) -> Option<(usize, Arc<Lease>)> {
        if lanes.is_empty() || self.gateway.traffic.shutdown.is_cancelled() {
            return None;
        }
        let mut lease = self.lease();
        let index = self
            .gateway
            .lanes
            .lock()
            .choose(&mut lease, self, lanes, Instant::now(), false)
            .ok()?
            .ok()?;
        Some((index, Arc::new(lease)))
    }

    pub(crate) async fn take(self, lanes: &[Choice]) -> Result<(usize, Arc<Lease>), Refusal> {
        let pool = &self.gateway.lanes;
        let mut lease = self.lease();
        let start = Instant::now();
        let mut check = start + CHECK;
        let mut queued = None;
        loop {
            let changed = pool.changed.notified();
            if self.gateway.traffic.shutdown.is_cancelled() {
                return Err(Refusal::Unavailable);
            }
            let decision = pool.lock().choose(&mut lease, self, lanes, start, true)?;
            let wait = match decision {
                Ok(index) => {
                    if queued.is_some() {
                        lease.queued_ms = (start.elapsed().as_millis() as u64).max(1);
                        self.revalidate().await?;
                    }
                    return Ok((index, Arc::new(lease)));
                }
                Err(wait) => wait,
            };
            queued.get_or_insert_with(|| QueueTime(self.attempt, start));
            if Instant::now() >= check {
                self.revalidate().await?;
                check = Instant::now() + CHECK;
                continue;
            }
            tokio::select! {
                _ = self.gateway.traffic.shutdown.cancelled() => return Err(Refusal::Unavailable),
                _ = changed => (),
                _ = tokio::time::sleep_until(wait.until.map_or(check,|t| t.min(check))) => (),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::poll;
    use tokio::time::advance;

    fn gateway(limits: nextjson::Value) -> Arc<Gateway> {
        let mut p = json!({"id":"p","models":["m"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}});
        for (id, value) in limits.as_object().unwrap().iter() {
            p.as_object_mut()
                .unwrap()
                .insert(id.to_owned(), value.clone());
        }
        let cfg = Config::parse(&json!({"providers":[p]}).to_string()).unwrap();
        super::super::router(
            cfg,
            "testing".into(),
            Default::default(),
            std::path::Path::new("."),
        )
        .unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn continuation_wait_includes_interrupted_rpm_admission() {
        let gw = gateway(json!({"max_rpm":1,"max_concurrency":1}));
        let access = Access::default();
        let wait = AtomicU64::default();
        let scope = Scope::new(&gw, &access, None, None);
        let (_, lane) = scope.take(&[Choice::new("p".into())]).await.unwrap();
        lane.submit("m").unwrap();
        let client = Client {
            lease: &lane,
            scope: scope.for_continuation(&wait),
            model: "m",
        };
        let mut pending = Box::pin(client.admit(|| async { Ok(()) }));
        assert!(poll!(&mut pending).is_pending());
        advance(Duration::from_millis(375)).await;
        drop(pending);
        assert_eq!(wait.load(Ordering::Relaxed), 375);
        assert_eq!(gw.lanes.lock().history["p"].sent.len(), 1);
        let (_, elapsed) = client.admit(|| async { Ok(()) }).await.unwrap();
        assert_eq!(elapsed, 60625);
        assert_eq!(wait.load(Ordering::Relaxed), 61000);
        let mut revoked = Box::pin(client.admit(|| async { Ok(()) }));
        assert!(poll!(&mut revoked).is_pending());
        advance(Duration::from_millis(220)).await;
        let mut next = (*gw.config).clone();
        next.disabled_providers.insert("p".into());
        gw.lanes.configure(&Arc::new(next));
        let err = revoked.await.unwrap_err();
        assert!(matches!(
            err.downcast_ref::<Refusal>(),
            Some(Refusal::Unavailable)
        ));
        assert_eq!(wait.load(Ordering::Relaxed), 61220);
        assert_eq!(gw.lanes.lock().history["p"].sent.len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn withdrawing_native_fetch_wakes_waiters_without_spending_rpm() {
        let gw = gateway(
            json!({"endpoints":{"anthropic":"https://api.deepseek.com/anthropic"},"nativeFetch":true,"max_concurrency":1,"max_rpm":3}),
        );
        let access = Access::default();
        let scope = Scope::new(&gw, &access, None, None);
        let routes = [Choice::new("p".into())];
        let (_, active) = scope.take(&routes).await.unwrap();
        active.submit("m").unwrap();
        let mut waiter = Box::pin(scope.take(&routes));
        assert!(poll!(&mut waiter).is_pending());
        let mut next = (*gw.config).clone();
        next.providers[0].native_fetch = false;
        gw.lanes.configure(&Arc::new(next));
        assert_eq!(waiter.await.err(), Some(Refusal::Unavailable));
        assert_eq!(active.submit("m"), Err(Refusal::Unavailable));
        assert_eq!(gw.lanes.lock().history["p"].sent.len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn live_cooldowns_move_queued_turns_and_cancel_unsent_reservations() {
        let gw = gateway(
            json!({"models":["local","backup"],"model_ids":{"local":"vendor"},"max_concurrency":1,"max_rpm":2}),
        );
        let access = Access::default();
        let scope = Scope::new(&gw, &access, None, None);
        let choice = |name| {
            let super::super::Route::Model(target) = gw.routes[name] else {
                unreachable!()
            };
            Choice::new("p".into()).for_api(target)
        };
        let routes = [choice("p/local"), choice("p/backup")];
        let pause = |id, seconds| {
            let mut headers = courierust::courierust_http::HeaderMap::new();
            headers.insert(
                "retry-after".into(),
                courierust::courierust_http::HeaderValue::from_static(seconds),
            );
            gw.lanes.observe_limit(&gw.rate_limits[0], id, &headers);
        };
        let (_, busy) = scope.take(&routes).await.unwrap();
        busy.submit("local").unwrap();
        let mut waiting = Box::pin(scope.take(&routes));
        assert!(poll!(&mut waiting).is_pending());
        pause("vendor", "12");
        drop(busy);
        let (index, reserved) = waiting.await.unwrap();
        assert_eq!(index, 1);
        pause("backup", "3");
        let limited = Refusal::Cooling(Duration::from_secs(3));
        assert_eq!(reserved.submit("backup"), Err(limited));
        drop(reserved);
        assert_eq!(scope.take(&routes).await.err(), Some(limited));
        assert_eq!(gw.lanes.lock().history["p"].sent.len(), 1);
        advance(Duration::from_secs(3)).await;
        let (index, retry) = scope.take(&routes).await.unwrap();
        assert_eq!(index, 1);
        retry.submit("backup").unwrap();
        assert_eq!(gw.lanes.lock().history["p"].sent.len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn unsubmitted_reservations_cancel_without_consuming_rolling_capacity() {
        let gw = gateway(json!({"max_rpm":2}));
        let access = Access::default();
        let scope = Scope::new(&gw, &access, None, None);
        let one = [Choice::new("p#one".into())];
        let (_, first) = scope.take(&one).await.unwrap();
        let (_, cancelled) = scope.take(&one).await.unwrap();
        let mut third = Box::pin(scope.take(&one));
        assert!(poll!(&mut third).is_pending());
        drop(cancelled);
        let (_, second) = third.await.unwrap();
        first.submit("m").unwrap();
        advance(Duration::from_secs(4)).await;
        second.submit("m").unwrap();
        let siblings = [one[0].clone(), Choice::new("p#two".into())];
        assert_eq!(scope.take(&siblings).await.unwrap().0, 1);
        let mut queued = Box::pin(scope.take(&one));
        assert!(poll!(&mut queued).is_pending());
        advance(Duration::from_secs(56)).await;
        assert!(poll!(&mut queued).is_pending());
        advance(Duration::from_secs(1)).await;
        let (_, lease) = queued.await.unwrap();
        assert_eq!(lease.queued_ms, 57000);
        lease.submit("m").unwrap();
        let mut cfg = (*gw.config).clone();
        cfg.providers[0].max_rpm = 1;
        cfg.providers[0].queue_wait = 5;
        gw.lanes.configure(&Arc::new(cfg));
        assert_eq!(scope.take(&one).await.err(), Some(Refusal::Rate(MINUTE)));
        assert_eq!(
            lease.send_at("m", Instant::now()),
            Err(Refusal::Rate(MINUTE))
        );
    }

    #[tokio::test(start_paused = true)]
    async fn rpm_orders_followup_exchanges_by_wait_time_and_releases_cancelled_places() {
        let gw = gateway(json!({"max_rpm":2, "max_concurrency":2}));
        let access = Access::default();
        let scope = Scope::new(&gw, &access, None, None);
        let lanes = [Choice::new("p#one".into())];
        let (_, a) = scope.take(&lanes).await.unwrap();
        let (_, b) = scope.take(&lanes).await.unwrap();
        let start = Instant::now();
        a.submit("m").unwrap();
        advance(Duration::from_secs(10)).await;
        b.submit("m").unwrap();
        let retry = Instant::now();
        assert_eq!(b.send_at("m", retry), Ok(Some(start + MINUTE)));
        assert_eq!(a.send_at("m", retry), Ok(Some(retry + MINUTE)));
        advance(Duration::from_secs(51)).await;
        // Even if the later waiter gets polled first, the first opening
        // belongs to b. Cancellation returns it immediately.
        assert_eq!(a.send_at("m", retry), Ok(Some(retry + MINUTE)));
        drop(b);
        let mut incoming = Box::pin(scope.take(&lanes));
        assert!(poll!(&mut incoming).is_pending());
        assert_eq!(a.send_at("m", retry), Ok(None));
        assert!(poll!(&mut incoming).is_pending());
        advance(Duration::from_secs(10)).await;
        let (_, c) = incoming.await.unwrap();
        c.submit("m").unwrap();
        assert_eq!(c.queued_ms, 10000);
    }

    #[tokio::test(start_paused = true)]
    async fn account_slots_and_idle_sessions_survive_resize_and_release_failed_turns() {
        let gw = gateway(json!({"max_accounts":1,"max_sessions":1,"max_concurrency":1}));
        let access = Access::default();
        let a = Scope::new(&gw, &access, None, Some([1; 32]));
        let b = Scope::new(&gw, &access, None, Some([2; 32]));
        let one = [Choice::new("p@one".into())];
        let two = [Choice::new("p@two".into())];
        let (_, first) = a.take(&one).await.unwrap();
        first.submit("m").unwrap();
        first.answered();
        let mut other = Box::pin(b.take(&two));
        let mut same = Box::pin(a.take(&one));
        assert!(poll!(&mut other).is_pending());
        assert!(poll!(&mut same).is_pending());
        let mut cfg = (*gw.config).clone();
        cfg.providers[0].max_concurrency = Some(2);
        gw.lanes.configure(&Arc::new(cfg));
        let (_, next) = same.await.unwrap();
        drop(first);
        assert!(poll!(&mut other).is_pending());
        drop(next);
        let (_, failed) = other.await.unwrap();
        failed.submit("m").unwrap();
        drop(failed);
        assert!(a.take(&two).await.is_ok());
        advance(Duration::from_secs(1799)).await;
        assert_eq!(b.take(&one).await.err(), Some(Refusal::Sessions));
        advance(Duration::from_secs(1)).await;
        assert!(b.take(&one).await.is_ok());
        assert!(gw.lanes.lock().turns.is_empty());
        assert!(gw.lanes.lock().history.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn reductions_before_submission_honor_active_turns_then_earlier_reservations() {
        let gw =
            gateway(json!({"max_concurrency":3,"max_accounts":2,"max_sessions":3,"max_rpm":5}));
        let access = Access::default();
        let scope = |n| Scope::new(&gw, &access, None, Some([n; 32]));
        let one = [Choice::new("p#one".into())];
        let two = [Choice::new("p#two".into())];
        let (_, earlier) = scope(1).take(&one).await.unwrap();
        let (_, later) = scope(2).take(&one).await.unwrap();
        let (_, active) = scope(3).take(&one).await.unwrap();
        let (_, sibling) = scope(4).take(&two).await.unwrap();
        assert_eq!(scope(4).take(&one).await.err(), Some(Refusal::Sessions));
        active.submit("m").unwrap();
        let mut cfg = (*gw.config).clone();
        let p = &mut cfg.providers[0];
        p.max_accounts = Some(1);
        p.max_sessions = 2;
        gw.lanes.configure(&Arc::new(cfg.clone()));
        assert_eq!(sibling.submit("m"), Err(Refusal::Unavailable));
        assert_eq!(later.submit("m"), Err(Refusal::Sessions));
        drop((sibling, later));
        let (_, duplicate) = scope(1).take(&one).await.unwrap();
        cfg.providers[0].account_concurrency.insert("one".into(), 2);
        gw.lanes.configure(&Arc::new(cfg.clone()));
        assert_eq!(duplicate.submit("m"), Err(Refusal::Unavailable));
        earlier.submit("m").unwrap();
        drop(duplicate);
        cfg.providers[0].max_concurrency = Some(1);
        cfg.providers[0].max_sessions = 1;
        cfg.providers[0].account_concurrency.clear();
        gw.lanes.configure(&Arc::new(cfg));
        // A second HTTP exchange of an existing request keeps its lease.
        active.submit("m").unwrap();
        assert_eq!(gw.lanes.lock().history["p#one"].sent.len(), 3);
        drop((earlier, active));
        assert!(scope(4).take(&one).await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn queued_relay_variants_recheck_non_default_members_before_submission() {
        let relay = |high: &str| {
            gateway(json!({"max_concurrency":1,"queue_limit":1,"models":["v3"],
            "model_reasoning_levels":{"v3":["low","medium","high"]},
            "model_variants":{"v3":{"bare":false,"ids":["v3-low","v3-medium",high]}}}))
        };
        let gw = relay("v3-high");
        let access = Access::default();
        let scope = Scope::new(&gw, &access, None, None);
        let super::super::Route::Model(target) = gw.routes["p/v3"] else {
            unreachable!()
        };
        let mut choice = Choice::new("p".into());
        choice.set_target(target);
        let choices = [choice];
        let (_, active) = scope.take(&choices).await.unwrap();
        let mut queued = Box::pin(scope.take(&choices));
        assert!(poll!(&mut queued).is_pending());
        // Pinning every effort to the old default must still retire a queued
        // request whose requested variant used a different wire ID.
        let mut pinned = (*gw.config).clone();
        pinned.providers[0]
            .upstream_names
            .insert("v3".into(), "v3-medium".into());
        gw.lanes.configure(&Arc::new(pinned));
        assert_eq!(active.submit("v3"), Err(Refusal::Unavailable));
        let new = relay("v3-High");
        gw.lanes.configure(&new.config);
        assert_eq!(active.submit("v3"), Err(Refusal::Unavailable));
        assert_eq!(queued.await.err(), Some(Refusal::Unavailable));
    }

    #[tokio::test(start_paused = true)]
    async fn queued_models_follow_removal_and_shared_credentials_keep_one_fifo_position() {
        let gw = gateway(json!({"max_concurrency":1,"queue_limit":1}));
        let access = Access::default();
        let scope = Scope::new(&gw, &access, None, None);
        let mut model = Choice::new("p".into());
        let super::super::Route::Model(target) = gw.routes["p/m"] else {
            unreachable!()
        };
        model.set_target(target);
        let candidates = [model.clone(), model];
        let (_, active) = scope.take(&candidates).await.unwrap();
        active.submit("m").unwrap();
        let mut queued = Box::pin(scope.take(&candidates));
        assert!(poll!(&mut queued).is_pending());
        assert_eq!(gw.lanes.view(&access).data["p"].waiting, 1);
        assert_eq!(scope.take(&candidates).await.err(), Some(Refusal::Full));
        let mut renamed = (*gw.config).clone();
        renamed.providers[0]
            .upstream_names
            .insert("*".into(), "vendor/*".into());
        gw.lanes.configure(&Arc::new(renamed));
        assert_eq!(queued.await.err(), Some(Refusal::Unavailable));
        gw.lanes.configure(&gw.config);
        let mut queued = Box::pin(scope.take(&candidates));
        assert!(poll!(&mut queued).is_pending());
        let mut cfg = (*gw.config).clone();
        cfg.providers[0].models = vec!["replacement".into()];
        gw.lanes.configure(&Arc::new(cfg));
        assert_eq!(queued.await.err(), Some(Refusal::Unavailable));
        assert_eq!(gw.lanes.view(&access).data["p"].busy, 1);
        drop(active);
        assert!(gw.lanes.lock().turns.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn queue_deadlines_cancellation_and_rotation_precede_dispatch() {
        let gw = gateway(
            json!({"max_concurrency":1,"queue_limit":1,"queue_wait":2,"key_env":"OLD_KEY"}),
        );
        let access = Access::default();
        let scope = Scope::new(&gw, &access, None, None);
        let lane = [Choice::new("p#one".into())];
        let (_, first) = scope.take(&lane).await.unwrap();
        let mut pending = Box::pin(scope.take(&lane));
        assert!(poll!(&mut pending).is_pending());
        assert_eq!(scope.take(&lane).await.err(), Some(Refusal::Full));
        drop(pending);
        let mut expired = Box::pin(scope.take(&lane));
        assert!(poll!(&mut expired).is_pending());
        advance(Duration::from_secs(2)).await;
        drop(first);
        assert_eq!(expired.await.err(), Some(Refusal::Timeout));
        let (_, held) = scope.take(&lane).await.unwrap();
        let mut cfg = (*gw.config).clone();
        cfg.providers[0].key_env = "NEW_KEY".into();
        gw.lanes.configure(&Arc::new(cfg));
        assert_eq!(held.submit("m"), Err(Refusal::Unavailable));
        drop(held);
        assert!(gw.lanes.lock().turns.is_empty());
    }
}
