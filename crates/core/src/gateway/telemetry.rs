use super::search::deepseek::RoundUsage;
use super::{Caller, Gateway, routing::Candidate};
use crate::usage::{BodyError, history::Event};
use axum_core::{body::Body, response::Response};
use http::{StatusCode, header};
use http_body::Body as HttpBody;
use nextjson::NsonSerialize;
use nextjson::json;
mod web;
use std::{
    borrow::Cow,
    collections::{BTreeMap, VecDeque},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};
pub(super) use web::{Exchange, WebRun};

#[derive(Clone, Default, NsonSerialize)]
pub struct Attempt {
    pub id: u64,
    pub request_id: u64,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub gateway_key: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub(crate) gateway_key_id: Option<String>,
    pub finished: bool,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub first_token_ms: Option<u64>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub tokens_per_second: Option<f64>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub body_error: Option<BodyError>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub rule: Option<RuleMatch>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    pub agent: Option<Cow<'static, str>>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub native_session: Option<String>,
    pub at: u64,
    pub model: String,
    pub provider: String,
    pub upstream_model: String,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub sent_model: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub credits: Option<f64>,
    pub web_searches: u64,
    pub page_reads: u64,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub usage_model: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub served_model: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub tier_asked: Option<&'static str>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub tier_sent: Option<&'static str>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub tier_served: Option<&'static str>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub upstream_stop: Option<&'static str>,
    pub swapped: bool,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub context_tokens: Option<u32>,
    #[njson(skip_serializing_if = "Vec::is_empty")]
    pub via: Vec<String>,
    pub status: u16,
    pub reason: &'static str,
    pub elapsed_ms: u64,
    pub queued_ms: u64,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<crate::usage::Tokens>,
}

#[derive(Clone, NsonSerialize)]
pub struct RuleMatch {
    pub index: usize,
    pub pick: Option<&'static str>,
}

pub type History = Arc<Mutex<VecDeque<Attempt>>>;

#[derive(Default)]
pub(super) struct ActiveAttempts(
    Mutex<BTreeMap<u64, (Instant, Attempt)>>,
    tokio::sync::Notify,
);

#[derive(Default)]
pub(super) struct RequestLog {
    pub tier_asked: Option<&'static str>,
    pub ticket: Option<Arc<super::keys::traffic::Ticket>>,
    pub billing: crate::config::BillingTime,
    pub budget: Option<Arc<super::keys::budget::Reservation>>,
    operation: &'static str,
    tries: u32,
    id: Option<u64>,
    completion: Option<Arc<Completion>>,
    trace: Option<Arc<super::otel::Trace>>,
}

impl RequestLog {
    pub(super) fn new(gw: &Gateway, headers: &http::HeaderMap, api: super::Api<'_>) -> Self {
        Self {
            operation: api.operation(),
            trace: gw
                .exporter
                .as_ref()
                .and_then(|_| super::otel::Trace::new(headers, api)),
            ..Default::default()
        }
    }

    // A token report can finish at [DONE] before the HTTP body ends. Media
    // and error bodies may have no observer at all. Hold capacity until EOF.
    pub(super) fn finish(
        self,
        mut response: Response,
        permit: Arc<tokio::sync::OwnedSemaphorePermit>,
    ) -> Response {
        // Stamp the final attempt after any protocol conversion. Never pass
        // arbitrary vendor headers through to a downstream gateway.
        if let Some(completion) = &self.completion
            && let Some(tier) = completion.tier_sent.get()
        {
            let headers = response.headers_mut();
            headers.insert("x-magpie-tier-sent", http::HeaderValue::from_static(tier));
            headers.remove("x-magpie-tier-unsaid");
            if completion.tier_unsaid.get().is_some() {
                headers.insert("x-magpie-tier-unsaid", http::HeaderValue::from_static("1"));
            }
        }
        let lane = self.completion.as_ref().and_then(|c| c.lane.get()).cloned();
        if self.ticket.is_none() && lane.is_none() {
            return response;
        }
        let status = response.status().as_u16();
        if response.body().is_end_stream() {
            if let Some(ticket) = self.ticket {
                ticket.status(status);
            }
            return response;
        }
        response.map(|body| {
            Body::new(TrackedBody {
                body,
                // The observer settles budgets and affinity at the protocol
                // terminator even if the HTTP connection remains open.
                completion: self.completion.filter(|c| c.observed.get().is_none()),
                _lane: lane,
                ticket: self.ticket,
                status,
                ended: false,
                _permit: permit,
            })
        })
    }
}

struct TrackedBody {
    body: Body,
    completion: Option<Arc<Completion>>,
    _lane: Option<Arc<super::lanes::Lease>>,
    ticket: Option<Arc<super::keys::traffic::Ticket>>,
    status: u16,
    ended: bool,
    _permit: Arc<tokio::sync::OwnedSemaphorePermit>,
}

impl Drop for TrackedBody {
    fn drop(&mut self) {
        if !self.ended
            && let Some(c) = &self.completion
        {
            let _ = c.body_error.set(BodyError::Cancelled);
        }
    }
}

impl HttpBody for TrackedBody {
    type Data = bytes::Bytes;
    type Error = <Body as HttpBody>::Error;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        use std::task::Poll;
        let frame = std::pin::Pin::new(&mut self.body).poll_frame(cx);
        match &frame {
            Poll::Ready(Some(Err(_))) => {
                if let Some(c) = &self.completion {
                    let _ = c.body_error.set(BodyError::Failed);
                }
                self.ended = true;
                if let Some(ticket) = &self.ticket {
                    ticket.status(502);
                }
            }
            Poll::Ready(value) if !self.ended && (value.is_none() || self.body.is_end_stream()) => {
                self.ended = true;
                if let Some(ticket) = &self.ticket {
                    ticket.status(self.status);
                }
            }
            _ => (),
        }
        frame
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }
    fn size_hint(&self) -> http_body::SizeHint {
        self.body.size_hint()
    }
}

struct Completion {
    measure_speed: bool,
    tier_sent: OnceLock<&'static str>,
    tier_unsaid: OnceLock<()>,
    lane: OnceLock<Arc<super::lanes::Lease>>,
    ticket: Option<Arc<super::keys::traffic::Ticket>>,
    started: Instant,
    drain: OnceLock<Box<crate::quota::drain::Turn>>,
    plugin: OnceLock<Arc<crate::subscription_plugins::PendingBinding>>,
    budget: Option<Arc<super::keys::budget::Reservation>>,
    id: u64,
    history: History,
    active: Arc<ActiveAttempts>,
    event: Option<Box<Event>>,
    span: Option<Box<super::otel::Span>>,
    served: Arc<crate::usage::history::served::Served>,
    identity: OnceLock<String>,
    status: OnceLock<u16>,
    observed: OnceLock<()>,
    rounds: OnceLock<RoundUsage>,
    binding: Option<Affinity>,
    body_error: OnceLock<BodyError>,
}

impl Completion {
    fn publish(
        &self,
        tokens: Option<crate::usage::Tokens>,
        served: crate::usage::outcome::Reported,
        timing: Option<crate::usage::tokens::Timing>,
    ) {
        if let Some(event) = &self.event {
            event.measurement(
                tokens,
                served.clone(),
                timing.map(|t| t.first.as_millis() as u64),
            );
        }
        if let (Some(span), Some(t)) = (&self.span, tokens) {
            let _ = span.tokens.set(t);
        }
        if let Some(binding) = &self.binding {
            binding.cache.record(tokens);
        }
        let error = self.body_error.get().copied();
        if tokens.is_none()
            && error.is_none()
            && served.model.is_none()
            && served.credits.is_none()
            && served.web_searches == 0
            && served.page_reads == 0
            && served.tier.is_none()
            && served.stop.is_none()
            && timing.is_none()
        {
            return;
        }
        let update = |attempt: &mut Attempt| {
            if let Some(t) = timing {
                attempt.first_token_ms = Some(t.first.as_millis() as u64);
                attempt.tokens_per_second = tokens.and_then(|v| v.output).and_then(|n| t.rate(n));
            }
            attempt.tokens = tokens;
            attempt.credits = served.credits;
            attempt.web_searches = served.web_searches;
            attempt.page_reads = served.page_reads;
            attempt.body_error = error;
            attempt.tier_served = served.tier;
            attempt.upstream_stop = served.stop;
            if let Some(model) = served.model {
                attempt.served_model = Some(model.id);
                attempt.swapped = model.swapped;
            }
        };
        let mut pending = self.active.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, attempt)) = pending.get_mut(&self.id) {
            update(attempt);
        } else if let Some(attempt) = self
            .history
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter_mut()
            .rev()
            .find(|a| a.id == self.id)
        {
            update(attempt);
        }
    }
}

impl Drop for Completion {
    fn drop(&mut self) {
        let continuation_wait = self.rounds.get().map_or(0, RoundUsage::queued_ms);
        // A continuation can fail admission or be cancelled before the client
        // response exists. Keep the rounds already charged to the caller.
        if self.observed.get().is_none()
            && let Some(rounds) = self.rounds.take()
        {
            let (tokens, served) = rounds.snapshot();
            self.publish(tokens, served, None);
        }
        let elapsed_ms = self.started.elapsed().as_millis() as u64;
        let status = self.status.get().copied().unwrap_or_default();
        // A translator that rejects an invalid body drops the raw stream before
        // EOF. Its 502 is an upstream failure, even when the observer saw a drop.
        let error = match (status, self.body_error.get().copied()) {
            (502, None | Some(BodyError::Cancelled)) if self.observed.get().is_some() => {
                Some(BodyError::Failed)
            }
            (_, error) => error,
        };
        let success = (200..300).contains(&status) && error.is_none();
        if success && let Some(lane) = self.lane.get() {
            lane.answered();
        }
        if let Some(ticket) = &self.ticket {
            ticket.completed(self.id, status, error, elapsed_ms);
        }
        if let Some(drain) = self.drain.take()
            && error != Some(BodyError::Cancelled)
        {
            drain.finish(success);
        }
        if success && let Some(plugin) = self.plugin.take() {
            plugin.answered(self.id);
        }
        if success && let Some(id) = self.identity.take() {
            self.served.mark(id);
        }
        if success && let Some(binding) = self.binding.take() {
            binding.selection.answered(
                self.id,
                binding.provider,
                binding.model,
                binding.cache,
                binding.account.into_inner(),
            );
        }
        if let Some(span) = self.span.take() {
            span.finish(error, continuation_wait);
        }
        if let Some(event) = self.event.take() {
            event.finish(error, elapsed_ms);
        }
        let mut log = self.history.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(attempt) = log.iter_mut().rev().find(|a| a.id == self.id) {
            attempt.finished = true;
            attempt.queued_ms = attempt.queued_ms.saturating_add(continuation_wait);
            attempt.body_error = error;
            attempt.elapsed_ms = elapsed_ms;
            self.active.1.notify_waiters();
        }
    }
}

static NEXT_ATTEMPT: AtomicU64 = AtomicU64::new(1);

struct AttemptOptions {
    shareable: bool,
    measure_speed: bool,
    tier_unsaid: OnceLock<()>,
    drain: OnceLock<Box<crate::quota::drain::Turn>>,
    binding: Option<Affinity>,
}

impl Gateway {
    pub(super) fn begin_attempt(
        &self,
        request: &mut RequestLog,
        caller: &Caller<'_>,
        model: &str,
        candidate: &Candidate<'_>,
        session: Option<Arc<super::group_session::Selection>>,
        queued_ms: u64,
    ) -> PendingAttempt {
        let id = NEXT_ATTEMPT.fetch_add(1, Ordering::Relaxed);
        let started = Instant::now();
        let provider = &self.config.providers[candidate.target.provider];
        if let Some(previous) = request.completion.take() {
            if let Some(event) = &previous.event {
                event.handed_on();
            }
            if let Some(span) = &previous.span {
                span.handed_on.store(true, Ordering::Relaxed);
            }
        }
        let queued_ms = queued_ms
            + request.ticket.as_ref().map_or(0, |t| {
                t.routed(id, &provider.id, &provider.models[candidate.target.model])
            });
        let attempt = Attempt {
            id,
            request_id: *request.id.get_or_insert(id),
            gateway_key: caller.access.named().then(|| caller.access.name.clone()),
            gateway_key_id: caller.access.named().then(|| caller.access.id.clone()),
            finished: false,
            first_token_ms: None,
            tokens_per_second: None,
            body_error: None,
            group: caller.session.and_then(|_| {
                let (_, super::Route::Group { index, .. }) = self.resolve(model)? else {
                    return None;
                };
                self.group_ids[*index]
                    .strip_prefix("group/")
                    .map(str::to_owned)
            }),
            rule: candidate.rule.as_deref().cloned(),
            effort: candidate.effort.map(str::to_owned),
            agent: caller.agent.clone(),
            session: caller.session.map(str::to_owned),
            native_session: caller.native_session.map(str::to_owned),
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            model: model.into(),
            provider: provider.id.clone(),
            upstream_model: provider.models[candidate.target.model].clone(),
            sent_model: None,
            credits: None,
            web_searches: 0,
            page_reads: 0,
            usage_model: self
                .usage_aliases
                .get(&provider.models[candidate.target.model])
                .map(str::to_owned),
            served_model: None,
            tier_asked: request.tier_asked,
            tier_sent: None,
            tier_served: None,
            upstream_stop: None,
            swapped: false,
            account: None,
            context_tokens: candidate.target.protocols.context_window(),
            via: candidate.via.iter().map(|name| (*name).into()).collect(),
            status: 0,
            reason: "",
            elapsed_ms: 0,
            queued_ms,
            tokens: None,
        };
        let drain = OnceLock::new();
        if let Some(group) = candidate.drain_group {
            let _ = drain.set(Box::new(crate::quota::drain::Turn::new(
                &self.drains,
                caller.access.policy_id(),
                Some(group),
                id,
                &provider.id,
                candidate
                    .selector
                    .filter(|_| provider.subscription_plugin.is_some())
                    .unwrap_or_else(|| {
                        provider.original_id(&provider.models[candidate.target.model])
                    }),
            )));
        }
        self.track_attempt(
            request,
            started,
            attempt,
            AttemptOptions {
                shareable: crate::usage::history::shared::api_provider(provider),
                measure_speed: self.measure_speed
                    || caller.access.routing.builtin() == Some(super::keys::Routing::Fast),
                tier_unsaid: if provider.subscription()
                    == Some(crate::config::AccountSubscription::Codex)
                {
                    OnceLock::from(())
                } else {
                    OnceLock::new()
                },
                drain,
                binding: session
                    .filter(|s| s.policy != crate::config::GroupAffinity::Off)
                    .map(|selection| Affinity {
                        selection,
                        cache: Arc::default(),
                        account: OnceLock::new(),
                        provider: provider.id.clone(),
                        model: provider
                            .original_id(&provider.models[candidate.target.model])
                            .to_owned(),
                    }),
            },
        )
    }

    fn track_attempt(
        &self,
        request: &mut RequestLog,
        started: Instant,
        attempt: Attempt,
        options: AttemptOptions,
    ) -> PendingAttempt {
        let id = attempt.id;
        let queued_ms = attempt.queued_ms;
        self.active.start(started, attempt);
        request.tries += 1;
        let completion =
            Arc::new(Completion {
                measure_speed: options.measure_speed,
                tier_sent: OnceLock::new(),
                tier_unsaid: options.tier_unsaid,
                lane: OnceLock::new(),
                ticket: request.ticket.clone(),
                started,
                drain: options.drain,
                binding: options.binding,
                plugin: OnceLock::new(),
                budget: request.budget.clone(),
                id,
                served: self.served.clone(),
                identity: OnceLock::new(),
                status: OnceLock::new(),
                observed: OnceLock::new(),
                rounds: OnceLock::new(),
                history: self.history.clone(),
                active: self.active.clone(),
                body_error: OnceLock::new(),
                event: Event::new(
                    self.journal.as_ref(),
                    self.routing_plugins.observers(),
                    request.billing,
                    request.operation,
                    request.tries,
                    options.shareable,
                ),
                span: self.exporter.as_ref().zip(request.trace.as_ref()).map(
                    |(exporter, trace)| {
                        Box::new(super::otel::Span::new(exporter, trace, queued_ms))
                    },
                ),
            });
        request.completion = Some(completion.clone());
        PendingAttempt {
            completion,
            wire: Mutex::default(),
            billing: request.billing,
            started: tokio::time::Instant::now(),
        }
    }

    fn session_attempts(&self, session: &str, agent: Option<&str>) -> Vec<Attempt> {
        let pending = self.active.0.lock().unwrap_or_else(|p| p.into_inner());
        let history = self.history.lock().unwrap_or_else(|p| p.into_inner());
        let matching = history
            .iter()
            .chain(pending.values().map(|(_, a)| a))
            .filter(|a| {
                a.session.as_deref() == Some(session)
                    && agent.is_none_or(|name| a.agent.as_deref() == Some(name))
            });
        let Some(latest) = matching.clone().map(|a| a.request_id).max() else {
            return Vec::new();
        };
        let mut attempts: Vec<_> = matching
            .filter(|a| a.request_id == latest)
            .cloned()
            .collect();
        attempts.sort_unstable_by_key(|a| a.id);
        attempts
    }

    pub(super) async fn route_status(&self, query: &str, agent: Option<&str>) -> Response {
        static WAITERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(16);
        let mut session = None;
        let mut after = None;
        let mut wait = None;
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            match key.as_ref() {
                "session"
                    if session.is_none()
                        && matches!(value.len(), 1..=128)
                        && value.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
                        && value.trim() == value =>
                {
                    session = Some(value)
                }
                "after"
                    if after.is_none()
                        && let Ok(n) = value.parse::<u64>() =>
                {
                    after = Some(n)
                }
                "wait"
                    if wait.is_none()
                        && let Ok(n @ 0..=60) = value.parse::<u64>() =>
                {
                    wait = Some(n)
                }
                _ => {
                    return super::failure(
                        StatusCode::BAD_REQUEST,
                        "expected session, after and wait of 0 to 60 seconds",
                    );
                }
            }
        }
        let Some(session) = session else {
            return super::failure(StatusCode::BAD_REQUEST, "session required");
        };
        let deadline =
            tokio::time::Instant::now() + std::time::Duration::from_secs(wait.unwrap_or_default());
        let mut permit = None;
        let (seq, attempts) = loop {
            // Register before inspecting the log, including when the session is still unknown.
            let changed = self.active.1.notified();
            let rows = self.session_attempts(&session, agent);
            let seq = rows.last().map_or(0, |a| {
                a.id * 4 + u64::from(!a.reason.is_empty()) + u64::from(a.finished)
            });
            if tokio::time::Instant::now() >= deadline || after.is_none_or(|last| seq > last) {
                break (seq, rows);
            }
            if permit.is_none() {
                let Ok(slot) = WAITERS.try_acquire() else {
                    return super::failure(
                        StatusCode::TOO_MANY_REQUESTS,
                        "too many waiting route queries",
                    );
                };
                permit = Some(slot);
            }
            let _ = tokio::time::timeout_at(deadline, changed).await;
        };
        let route = attempts.last().map(|last| {
            let model = |a:&Attempt| format!("{}/{}",a.provider,a.upstream_model);
            let tries = attempts.iter().map(|a| {
                let fail = if a.status>=400 || a.reason=="Cancelled" {json!(a.reason)} else {json!(a.body_error)};
                json!({"model":model(a), "served_model":a.served_model, "swapped":a.swapped, "status":a.status,
                    "wire":a.sent_model, "credits":a.credits,"web_searches":a.web_searches,"page_reads":a.page_reads,
                    "tier":a.tier_sent, "tier_served":a.tier_served, "upstream_stop":a.upstream_stop,
                    "effort":a.effort, "fail":fail, "elapsed_ms":a.elapsed_ms, "queued_ms":a.queued_ms,
                    "first_token_ms":a.first_token_ms, "tokens_per_second":a.tokens_per_second})
            }).collect::<Vec<_>>();
            let served = last.finished && (200..300).contains(&last.status) && last.body_error.is_none();
            json!({
                "asked":last.model, "tier_asked":last.tier_asked, "group":last.group, "rule":last.rule,
                "model":model(last), "effort":last.effort, "tries":tries,
                "done":last.finished, "status":last.finished.then_some(last.status),
                "served":served.then(||model(last)), "tokens":last.tokens, "credits":last.credits, "body_error":last.body_error
            })
        });
        let mut response = super::json_response(StatusCode::OK, &json!({"seq":seq,"route":route}));
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            http::HeaderValue::from_static("no-store"),
        );
        response
    }
}

impl ActiveAttempts {
    fn start(&self, started: Instant, attempt: Attempt) {
        let notify = attempt.session.is_some();
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(attempt.id, (started, attempt));
        if notify {
            self.1.notify_waiters();
        }
    }

    fn record(&self, history: &History, id: u64, status: u16, update: impl FnOnce(&mut Attempt)) {
        let mut active = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let Some((started, mut attempt)) = active.remove(&id) else {
            return;
        };
        attempt.status = status;
        attempt.reason = if status == 0 {
            "Cancelled"
        } else {
            super::status_text(status)
        };
        attempt.elapsed_ms = started.elapsed().as_millis() as u64;
        update(&mut attempt);
        let mut log = history.lock().unwrap_or_else(|p| p.into_inner());
        if log.len() == 128 {
            log.pop_front();
        }
        log.push_back(attempt);
        self.1.notify_waiters();
    }

    pub(super) fn snapshot(&self, history: &History) -> (Vec<Attempt>, Vec<Attempt>) {
        let active = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let history = history.lock().unwrap_or_else(|p| p.into_inner());
        let pending = active
            .values()
            .rev()
            .map(|(started, attempt)| {
                let mut attempt = attempt.clone();
                attempt.elapsed_ms = started.elapsed().as_millis() as u64;
                attempt
            })
            .collect();
        (pending, history.iter().rev().cloned().collect())
    }
}

struct Affinity {
    selection: Arc<super::group_session::Selection>,
    cache: Arc<crate::subscription_plugins::CacheActivity>,
    account: OnceLock<std::sync::Weak<crate::quota::Recent>>,
    provider: String,
    model: String,
}

pub(super) struct PendingAttempt {
    wire: Mutex<Option<String>>,
    completion: Arc<Completion>,
    billing: crate::config::BillingTime,
    started: tokio::time::Instant,
}

impl PendingAttempt {
    pub(super) fn start_rounds(&self) -> RoundUsage {
        self.completion
            .rounds
            .get_or_init(RoundUsage::default)
            .clone()
    }

    pub(super) fn sent_model(&self, name: &str) {
        // A trusted adapter can report a more specific variant after it has
        // accepted the request. Both the active view and swap check use it.
        let mut wire = self.wire.lock().unwrap_or_else(|e| e.into_inner());
        if wire.as_deref() == Some(name) {
            return;
        }
        let mut active = self
            .completion
            .active
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((_, attempt)) = active.get_mut(&self.completion.id) {
            *wire = (name != attempt.upstream_model).then(|| name.to_owned());
            attempt.sent_model.clone_from(&wire);
        }
    }

    pub(super) fn sent(&self, tier: Option<&'static str>) {
        if let Some((_, attempt)) = self
            .completion
            .active
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(&self.completion.id)
        {
            attempt.tier_sent = tier;
        }
    }

    pub(super) fn queued(&self, ms: u64) {
        if ms > 0
            && let Some((_, attempt)) = self
                .completion
                .active
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_mut(&self.completion.id)
        {
            attempt.queued_ms += ms;
        }
    }

    pub(super) fn hold(&self, lane: Option<Arc<super::lanes::Lease>>) {
        if let Some(lane) = lane {
            let _ = self.completion.lane.set(lane);
        }
    }

    pub(super) fn drain_provider(
        &self,
        gateway: &Gateway,
        access: &super::keys::Access,
        provider: &str,
        model: &str,
    ) {
        self.completion.drain.get_or_init(|| {
            Box::new(crate::quota::drain::Turn::new(
                &gateway.drains,
                access.policy_id(),
                None,
                self.completion.id,
                provider,
                model,
            ))
        });
    }
    pub(super) fn provider_key(
        &self,
        gw: &Gateway,
        index: usize,
        key: &str,
    ) -> Option<Arc<crate::quota::Meter>> {
        let c = &self.completion;
        let provider = &gw.config.providers[index].id;
        let id = super::accounts::key_id(gw, key);
        let meter = gw.quotas[index].meter(&id);
        if let Some(turn) = c.drain.get() {
            let _ = turn.credential.set(id.clone());
        }
        let _ = c.identity.set(c.served.identity(provider, &id, "key"));
        if let Some(event) = &c.event {
            event.key(id);
        }
        meter
    }
    pub(super) fn received(&self, remote: bool, url: &url::Url, headers: &http::HeaderMap) {
        if remote
            && let Some(value) = headers
                .get("x-magpie-tier-sent")
                .and_then(|v| v.to_str().ok())
        {
            if value == "none" {
                self.sent(None);
            } else if let Some(tier) = crate::usage::outcome::tier(value) {
                self.sent(Some(tier));
            }
        }
        if url.host_str() == Some("chatgpt.com")
            || remote
                && headers
                    .get("x-magpie-tier-unsaid")
                    .is_some_and(|v| v == "1")
        {
            let _ = self.completion.tier_unsaid.set(());
        }
    }

    pub(super) fn measure(
        &self,
        gw: &Gateway,
        target: super::Target,
        mut response: axum_core::response::Response,
        measurement: Option<crate::quota::Measurement>,
        endpoint: Option<&url::Url>,
    ) -> axum_core::response::Response {
        let provider = &gw.config.providers[target.provider];
        let synthetic = endpoint.is_none() && provider.subscription_plugin.is_none();
        let model = &provider.models[target.model];
        let mut prices = crate::usage::tokens::Rates::new(
            &gw.config,
            target.provider,
            target.model,
            self.billing,
        );
        prices.ambiguous_tier = self.completion.tier_unsaid.get().is_some();
        prices.sent_model = self.wire.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut account_speed = None;
        let account = response
            .extensions_mut()
            .remove::<crate::subscription_plugins::ServedBy>()
            .map(|served| {
                account_speed = served.speed;
                let c = &self.completion;
                self.hold(Some(served.lane));
                if let Some(binding) = served.binding {
                    let _ = c.plugin.set(binding);
                }
                if let Some(turn) = c.drain.get() {
                    let _ = turn.account.set(Arc::downgrade(&served.recent));
                }
                let _ = c.identity.set(c.served.identity(
                    &provider.id,
                    &served.account,
                    &served.revision,
                ));
                if let Some(binding) = c.binding.as_ref() {
                    let _ = binding.account.set(Arc::downgrade(&served.recent));
                }
                if let Some((_, attempt)) = c
                    .active
                    .0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(&c.id)
                {
                    attempt.account = Some(served.account);
                }
                served.recent
            });
        let traffic = gw.quotas[target.provider].traffic(provider.original_id(model));
        traffic.add(1);
        let speed = (self.completion.measure_speed
            && provider.subscription_plugin.is_none()
            && crate::translate::sse::is_event_stream(response.headers()))
        .then(|| gw.quotas[target.provider].speed(provider.original_id(model)))
        .or(account_speed);
        let c = self.completion.clone();
        let budget_model = c
            .budget
            .as_ref()
            .map(|_| format!("{}/{model}", provider.id));
        let ticket = c.ticket.clone();
        let attempt_id = c.id;
        if response.status().is_success() && response.status() != StatusCode::NO_CONTENT {
            let _ = c.observed.set(());
        }
        crate::usage::tokens::observe(
            response,
            prices,
            self.started,
            move |elapsed| {
                if let Some(ticket) = ticket {
                    ticket.first(attempt_id, elapsed);
                }
            },
            move |mut tokens, error, mut served, timing| {
                // Managed tool rounds have already charged the reservation at
                // each model response, using that round's own context tariff.
                if let Some(rounds) = c.rounds.get() {
                    (tokens, served) = rounds.snapshot();
                } else if let (Some(budget), Some(model), Some(t)) =
                    (&c.budget, &budget_model, tokens)
                {
                    budget.add(model, t);
                }
                if synthetic {
                    served.stop = None;
                }
                if let Some(measurement) = measurement {
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs();
                    // Partial usage remains billable but cannot calibrate a full allowance.
                    measurement.record(tokens.filter(|_| error.is_none()), now);
                }
                let output = tokens.and_then(|t| t.output);
                if let (Some(t), Some(n), Some(stats)) = (timing, output, speed) {
                    stats.observe(t.first.as_secs_f64(), t.generation.as_secs_f64(), n);
                }
                if let Some(error) = error {
                    let _ = c.body_error.set(error);
                }
                if let Some(tokens) = tokens {
                    let n = tokens
                        .input
                        .unwrap_or_default()
                        .saturating_add(tokens.output.unwrap_or_default())
                        .saturating_sub(1);
                    traffic.add(n);
                    if let Some(account) = account {
                        account.add(n);
                    }
                }
                c.publish(tokens, served, timing);
            },
        )
    }

    pub(super) fn record(&self, status: u16) {
        let c = &self.completion;
        c.active.record(&c.history, c.id, status, |attempt| {
            if status == 0 {
                let _ = c.body_error.set(BodyError::Cancelled);
            }
            if let Some(event) = &c.event {
                event.record(attempt, attempt.id != attempt.request_id);
            }
            if let Some(span) = &c.span {
                span.record(attempt);
            }
            let _ = c.status.set(status);
            let _ = c.tier_sent.set(attempt.tier_sent.unwrap_or("none"));
        });
    }
}

impl Drop for PendingAttempt {
    fn drop(&mut self) {
        self.record(0);
    }
}
