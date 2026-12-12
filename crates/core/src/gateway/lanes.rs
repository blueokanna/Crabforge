//! One queue per upstream credential, shared by every model and gateway key.
//! Only the small set of in-flight requests participates in arbitration.
use super::{
    Api, Gateway, Provider, accounts, json_response,
    keys::{
        self, Access,
        traffic::{Conversations, Session, Ticket},
    },
};
use axum_core::response::Response;
use http::{StatusCode, header};
use nextjson::{NsonSerialize, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex, MutexGuard},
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
    policies: HashMap<String, Policy>,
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
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn configure(&self, providers: &[Provider]) {
        let mut state = self.lock();
        state.policies.clear();
        state.overrides.clear();
        for p in providers {
            state.policies.insert(
                p.id.clone(),
                Policy {
                    concurrency: p.max_concurrency,
                    accounts: p.max_accounts,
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

    pub(super) fn view(&self, access: &Access) -> View {
        let mut view = View::default();
        let state = self.lock();
        for turn in state.turns.values() {
            let name = provider(&turn.lane);
            if let Some(request) = turn.request {
                let phase = match turn.phase {
                    Phase::Slot => "slot",
                    Phase::Rpm => "rpm",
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

#[derive(Debug, Clone, Copy)]
pub(crate) enum Refusal {
    Revoked,
    Unavailable,
    Sessions,
    Full,
    Timeout,
    Rate(Duration),
}

impl Refusal {
    pub(super) fn response(self, api: Api<'_>) -> Response {
        let (code, message, retry) = match self {
            Self::Revoked => return keys::denied(api),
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
                .headers_mut()
                .insert(header::RETRY_AFTER, seconds.max(1).into());
        } else {
            response
                .headers_mut()
                .insert("x-should-retry", http::HeaderValue::from_static("false"));
        }
        response
    }
}

struct Wait {
    phase: Phase,
    until: Option<Instant>,
}

impl State {
    fn policy(&self, lane: &str) -> Option<Policy> {
        let mut policy = *self.policies.get(provider(lane))?;
        if let Some(&limit) = self.overrides.get(lane) {
            policy.concurrency = limit;
        }
        Some(policy)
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
        let mut busy = 0;
        let mut reserved = 0;
        let mut before = 0;
        let mut active = HashSet::new();
        for (&other, turn) in &self.turns {
            if turn.lane == lane {
                if turn.phase.waiting() {
                    before += usize::from(other < id);
                } else {
                    busy += 1;
                    reserved += usize::from(turn.phase == Phase::Reserved);
                }
            } else if policy.accounts > 0
                && !turn.phase.waiting()
                && provider(&turn.lane) == provider(lane)
            {
                active.insert(&turn.lane);
            }
        }
        let history = self.history.get_mut(lane);
        let mut rpm = None;
        if let Some(history) = history {
            history.prune(now);
            if policy.sessions > 0
                && session.is_some_and(|s| history.sessions.full(s, policy.sessions))
            {
                return Err(Refusal::Sessions);
            }
            if policy.rpm > 0 {
                let limit = usize::from(policy.rpm);
                let n = history.sent.len() + reserved + before;
                if n >= limit && !history.sent.is_empty() {
                    let index = n % limit;
                    let at = history.sent.get(index).copied().unwrap_or(now);
                    rpm = Some(at + MINUTE * (n / limit) as u32);
                }
            }
        }
        let slots_full = (policy.concurrency > 0 && busy >= policy.concurrency)
            || (busy == 0 && policy.accounts > 0 && active.len() >= usize::from(policy.accounts));
        let rate_full = policy.rpm > 0 && (rpm.is_some() || reserved >= usize::from(policy.rpm));
        if !slots_full && !rate_full && before == 0 {
            return Ok(None);
        }
        if policy.queue > 0 && before >= usize::from(policy.queue) && !self.turns.contains_key(&id)
        {
            return Err(Refusal::Full);
        }
        let deadline = (policy.wait > 0).then(|| start + Duration::from_secs(policy.wait.into()));
        if deadline.is_some_and(|end| now >= end) {
            return Err(Refusal::Timeout);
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
        id: u64,
        request: Option<u64>,
        lanes: &[String],
        session: Option<Session>,
        start: Instant,
    ) -> Result<Result<usize, Wait>, Refusal> {
        let now = Instant::now();
        if !self.history.is_empty() && self.sweep.is_none_or(|t| now >= t) {
            self.history.retain(|_, h| h.prune(now));
            self.sweep = Some(now + MINUTE);
        }
        let mut first = None;
        let mut refused = None;
        for (index, lane) in lanes.iter().enumerate() {
            match self.check(id, lane, session, start, now) {
                Ok(None) => {
                    let policy = self.policy(lane).unwrap();
                    let session = session.filter(|_| policy.sessions > 0);
                    if let Some(s) = session {
                        self.history
                            .entry(lane.clone())
                            .or_default()
                            .sessions
                            .enter(s);
                    }
                    self.turns.insert(
                        id,
                        Turn {
                            lane: lane.clone(),
                            request,
                            phase: Phase::Reserved,
                            session,
                            answered: false,
                        },
                    );
                    return Ok(Ok(index));
                }
                Ok(Some(wait)) => {
                    if let Some((_, prior)) = &mut first {
                        let prior: &mut Wait = prior;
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
        let Some((lane, wait)) = first else {
            return Err(refused.unwrap_or(Refusal::Unavailable));
        };
        let turn = self.turns.entry(id).or_insert_with(|| Turn {
            lane: lane.clone(),
            request,
            phase: wait.phase,
            session: None,
            answered: false,
        });
        if turn.lane != *lane {
            turn.lane.clone_from(lane);
        }
        turn.phase = wait.phase;
        Ok(Err(wait))
    }
}

pub(crate) struct Lease {
    pool: Arc<Lanes>,
    id: u64,
    pub(crate) queued_ms: u64,
}

impl Lease {
    pub(super) fn matches_key(&self, fingerprint: &str) -> bool {
        self.pool.lock().turns.get(&self.id).is_some_and(|t| {
            t.lane
                .split_once('#')
                .is_some_and(|(_, id)| id == fingerprint)
        })
    }

    // Unsent reservations constrain concurrent admissions but consume no RPM.
    pub(crate) fn submit(&self) {
        let mut state = self.pool.lock();
        let Some(turn) = state.turns.get_mut(&self.id) else {
            return;
        };
        if turn.phase != Phase::Reserved {
            return;
        }
        turn.phase = Phase::Sent;
        let lane = turn.lane.clone();
        if state.policy(&lane).is_some_and(|p| p.rpm > 0) {
            state
                .history
                .entry(lane)
                .or_default()
                .sent
                .push_back(Instant::now());
            drop(state);
            self.pool.changed.notify_waiters();
        }
    }

    pub(super) fn answered(&self) {
        if let Some(turn) = self.pool.lock().turns.get_mut(&self.id) {
            turn.answered = true;
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut state = self.pool.lock();
        let Some(turn) = state.turns.remove(&self.id) else {
            return;
        };
        if let Some(session) = turn.session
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

#[derive(Clone, Copy)]
pub(crate) struct Scope<'a> {
    gateway: &'a Gateway,
    access: &'a Access,
    request: Option<u64>,
    session: Option<Session>,
}

impl<'a> Scope<'a> {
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
            session,
        }
    }

    pub(super) fn lane(&self, p: &Provider) -> Result<String, Refusal> {
        if p.key_env.is_empty() {
            return Ok(p.id.clone());
        }
        let key = crate::config::provider_key(&self.gateway.root, &p.key_env)
            .ok()
            .flatten()
            .ok_or(Refusal::Unavailable)?;
        Ok(format!(
            "{}#{}",
            p.id,
            accounts::key_id(self.gateway, &zeroize::Zeroizing::new(key))
        ))
    }

    pub(super) fn ready(&self, lane: &str) -> bool {
        let now = Instant::now();
        matches!(
            self.gateway
                .lanes
                .lock()
                .check(u64::MAX, lane, self.session, now, now),
            Ok(None)
        )
    }

    pub(crate) async fn take(self, lanes: &[String]) -> Result<(usize, Arc<Lease>), Refusal> {
        let pool = &self.gateway.lanes;
        let id = {
            let mut state = pool.lock();
            state.next += 1;
            state.next
        };
        let mut lease = Lease {
            pool: pool.clone(),
            id,
            queued_ms: 0,
        };
        let start = Instant::now();
        let mut check = start + CHECK;
        let mut queued = false;
        loop {
            let changed = pool.changed.notified();
            if self.gateway.traffic.shutdown.is_cancelled() {
                return Err(Refusal::Unavailable);
            }
            let decision = pool
                .lock()
                .choose(id, self.request, lanes, self.session, start)?;
            let wait = match decision {
                Ok(index) => {
                    if queued {
                        lease.queued_ms = (start.elapsed().as_millis() as u64).max(1);
                        if !self.access.can_publish(self.gateway).await {
                            return Err(Refusal::Revoked);
                        }
                    }
                    return Ok((index, Arc::new(lease)));
                }
                Err(wait) => wait,
            };
            queued = true;
            if Instant::now() >= check {
                if !self.access.can_publish(self.gateway).await {
                    return Err(Refusal::Revoked);
                }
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
