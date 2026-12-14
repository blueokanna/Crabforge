use super::{Caller, Gateway, group_session, lanes, routing::Candidate};
use crate::exchange::{Body, Response};
use crate::subscription_plugins::{GroupChoice, Prepared, Selection};
use bytes::BytesMut;
use courierust::courierust_http::StatusCode;
use futures_util::{Stream, StreamExt, stream};
use std::{collections::VecDeque, pin::Pin, sync::Arc, time::Duration};
use tokio::time::Instant;

const MAX_ROUNDS: u32 = 12;
const MAX_DELAY: Duration = Duration::from_secs(30);
const ERROR_PREFIX: usize = 8192;

pub(super) fn retryable(status: StatusCode) -> bool {
    matches!(
        status.as_u16(),
        408 | 429 | 500 | 502 | 503 | 504 | 520..=524 | 529
    )
}

// Keep the original response stream available if no retry fits the remaining budget.
pub(super) async fn inspect_error(
    response: Response,
    check: impl FnOnce(&[u8], bool) -> bool,
) -> (Response, bool) {
    let (head, body) = response.split();
    let mut stream = body.into_data_stream();
    let mut replay = Vec::new();
    let mut prefix = BytesMut::new();
    let finish = tokio::time::timeout(Duration::from_secs(1), async {
        while let Some(chunk) = stream.next().await {
            let Ok(bytes) = &chunk else {
                replay.push(chunk);
                return None;
            };
            prefix.extend_from_slice(&bytes[..bytes.len().min(ERROR_PREFIX - prefix.len())]);
            replay.push(chunk);
            if prefix.len() == ERROR_PREFIX || replay.len() >= 256 {
                return Some(false);
            }
        }
        Some(true)
    })
    .await
    .ok()
    .flatten();
    let matched = finish.is_some_and(|complete| check(&prefix, complete));
    let body = Body::from_stream(stream::iter(replay).chain(stream));
    (head.with_body(body), matched)
}

fn busy(prefix: &[u8], complete: bool) -> bool {
    if !complete {
        return false;
    }
    let text = String::from_utf8_lossy(prefix).to_ascii_lowercase();
    ![
        "insufficient_quota",
        "billing_hard_limit",
        "billing_not_active",
        "insufficient credits",
        "insufficient balance",
        "quota exhausted",
        "quota has been exhausted",
        "queued the request",
        "this plan's queue:",
    ]
    .iter()
    .any(|word| text.contains(word))
}

struct Waiting<'a> {
    candidate: Candidate<'a>,
    ready: Instant,
}

pub(super) struct Context<'a> {
    pub orders: &'a crate::routing_plugins::Orders<'a>,
    pub requested_tier: Option<&'static str>,
    pub gateway: &'a Gateway,
    pub scope: lanes::Scope<'a>,
    pub caller: &'a Caller<'a>,
    pub pin: Option<&'a str>,
    pub session: Option<&'a group_session::Selection>,
    pub group: bool,
    pub codex_identity: Option<crate::codex_subscription::Revision>,
}

type PluginPlan = Result<Box<Prepared>, (StatusCode, String)>;

pub(super) struct Acquired {
    pub lane: Option<Arc<lanes::Lease>>,
    pub account: usize,
    pub plugin: Option<PluginPlan>,
}

impl Context<'_> {
    // A group can promote a later member while it waits. Bind the account
    // when Codex first enters arbitration, before any of its lanes can wait.
    fn lane(
        &mut self,
        provider: &crate::config::Provider,
    ) -> Result<lanes::Choice, lanes::Refusal> {
        if provider.codex_subscription && self.codex_identity.is_none() {
            self.codex_identity = Some(
                crate::codex_subscription::identity(&self.gateway.root)
                    .map_err(|_| lanes::Refusal::Unavailable)?,
            );
        }
        self.scope.lane(provider)
    }

    async fn choices(
        &mut self,
        candidate: &Candidate<'_>,
        lanes: &mut Vec<lanes::Choice>,
    ) -> Result<Option<PluginPlan>, lanes::Refusal> {
        let gw = self.gateway;
        let target = candidate.target;
        let p = &gw.config.providers[target.provider];
        let Some(plugin) = p.subscription_plugin.as_deref() else {
            let mut lane = self.lane(p)?;
            if candidate.api_limits(gw).is_some() {
                lane = lane.for_api(target);
            } else {
                lane.set_target(target);
            }
            lanes.push(lane);
            return Ok(None);
        };
        let model = &p.models[target.model];
        let own = candidate.selector.unwrap_or_else(|| p.original_id(model));
        let retained = gw.drains.current(
            self.caller.access.policy_id(),
            candidate.drain_group.unwrap_or(&format!("{}/{own}", p.id)),
        );
        let mut prepared =
            gw.subscription_plugins
                .prepare(
                    &gw.root,
                    plugin,
                    own,
                    Selection {
                        orders: self.orders,
                        tier: match (candidate.tier, self.requested_tier) {
                            (Some(crate::config::ModelTier::Ultrafast), _)
                            | (_, Some("ultrafast")) => Some(crate::config::ModelTier::Ultrafast),
                            (tier, Some("priority" | "fast")) => {
                                tier.or(Some(crate::config::ModelTier::Priority))
                            }
                            (tier, _) => tier,
                        },
                        free_model: gw.config.free_model(p, model),
                        provider: &p.id,
                        grants: self.caller.access.accounts(target.provider),
                        pin: self.pin,
                        client: self.caller.agent.as_deref().unwrap_or(""),
                        session: self.caller.affinity(),
                        affinity: self.session.map(|s| GroupChoice {
                            policy: s.policy,
                            session: &s.session,
                            preferred: s.preferred == Some((target.provider, target.model)),
                            account: s.account.as_ref(),
                        }),
                        strategy: candidate.quota,
                        retained: retained.as_ref(),
                    },
                )
                .await;
        if let Ok(plan) = &mut prepared {
            gw.lanes.plugin_defaults(plugin, plan.defaults());
            for lane in &mut plan.lanes {
                lane.set_target(target);
            }
            lanes.extend(plan.lanes.iter().cloned());
        }
        Ok(Some(prepared))
    }
}

pub(super) struct Attempts<'a, S: Stream<Item = Candidate<'a>>> {
    initial: Pin<Box<stream::Fuse<S>>>,
    next: Option<Candidate<'a>>,
    later_member: bool,
    current: VecDeque<Candidate<'a>>,
    cooling: Vec<Candidate<'a>>,
    waiting: Vec<Waiting<'a>>,
    started: Option<Instant>,
    rounds: u32,
}

impl<'a, S: Stream<Item = Candidate<'a>>> Attempts<'a, S> {
    pub(super) fn new(candidates: S) -> Self {
        Self {
            initial: Box::pin(candidates.fuse()),
            next: None,
            later_member: false,
            current: VecDeque::new(),
            cooling: Vec::new(),
            waiting: Vec::new(),
            started: None,
            rounds: 0,
        }
    }

    // Cooldowns alone never create a queue. Keep these members as options
    // only if a usable member later needs to wait for capacity.
    async fn pull(&mut self) -> Option<Candidate<'a>> {
        while let Some(candidate) = self.initial.next().await {
            if !candidate.cooling {
                return Some(candidate);
            }
            self.cooling.push(candidate);
        }
        None
    }

    pub(super) async fn has_more(&mut self) -> bool {
        if self.current.is_empty() && self.next.is_none() {
            self.next = self.pull().await;
        }
        !self.current.is_empty() || self.next.is_some()
    }

    pub(super) async fn next(&mut self) -> Option<Candidate<'a>> {
        if let Some(candidate) = self.current.pop_front() {
            return Some(candidate);
        }
        let next = match self.next.take() {
            Some(candidate) => Some(candidate),
            None => self.pull().await,
        };
        self.later_member = next.as_ref().is_some_and(|c| c.later_member);
        next
    }

    // Arbitration can move the last member ahead of an occupied one. Apply
    // the deadline in dispatch order, without running a nested classifier.
    pub(super) fn first_content(
        &self,
        gw: &Gateway,
        candidate: &Candidate<'_>,
    ) -> Option<Duration> {
        let timeout = candidate.first_content()?;
        let fallback = self.later_member
            || self
                .current
                .iter()
                .any(|other| other.cooldown(gw).is_none());
        fallback.then_some(timeout)
    }

    // A synchronous end of the route list leaves the final error body in
    // charge of its lease. Lazy classification can need that same slot.
    pub(super) async fn fallback(&mut self, lane: &mut Option<Arc<lanes::Lease>>) -> bool {
        let mut more = std::pin::pin!(self.has_more());
        if let std::task::Poll::Ready(ready) = futures_util::poll!(more.as_mut()) {
            return ready;
        }
        drop(lane.take());
        more.await
    }

    // Only expand a group's remaining branches when its preferred credential
    // is busy. A direct model's configured backups are never queue shortcuts.
    pub(super) async fn acquire(
        &mut self,
        context: &mut Context<'_>,
        candidate: &mut Candidate<'a>,
    ) -> Result<Acquired, lanes::Refusal> {
        let gw = context.gateway;
        let scope = context.scope;
        let mut choices = Vec::new();
        let first = context.choices(candidate, &mut choices).await?;
        if choices.is_empty()
            || (!context.group && choices.iter().all(lanes::Choice::account_paused))
        {
            return Ok(Acquired {
                lane: None,
                account: 0,
                plugin: first,
            });
        }
        let grant = if context.group {
            scope.try_take(&choices)
        } else {
            Some(scope.take(&choices).await?)
        };
        if let Some((account, lease)) = grant {
            return Ok(Acquired {
                lane: Some(lease),
                account,
                plugin: first,
            });
        }
        let mut positions = vec![(0, 0, first)];
        let mut pending = VecDeque::new();
        let mut ready = None;
        while let Some(other) = self.next().await {
            if other.cooldown(gw).is_some() {
                self.cooling.push(other);
                continue;
            }
            let start = choices.len();
            if let Ok(plan) = context.choices(&other, &mut choices).await
                && start < choices.len()
            {
                positions.push((start, pending.len() + 1, plan));
            }
            pending.push_back(other);
            if let Some((account, lease)) = scope.try_take(&choices[start..]) {
                ready = Some((start + account, lease));
                break;
            }
        }
        pending.append(&mut self.current);
        self.current = pending;
        let active = choices.len();
        let result = if let Some(grant) = ready {
            Ok(grant)
        } else if choices.iter().all(lanes::Choice::account_paused) {
            // A cooldown by itself does not start a queue. Preserve the
            // adapter's original refusal and its Retry-After header.
            return Ok(Acquired {
                lane: None,
                account: 0,
                plugin: positions.remove(0).2,
            });
        } else {
            self.cooling.retain(|other| {
                let Ok(lane) = context.lane(&gw.config.providers[other.target.provider]) else {
                    return false;
                };
                choices.push(lane.for_api(other.target));
                true
            });
            scope.take(&choices).await
        };
        let (index, lease) = match result {
            Ok(choice) => choice,
            Err(reason) => {
                // Each of these alternatives already participated in this wait.
                // Do not restart the queue deadline once per model.
                for (_, pos, _) in positions.into_iter().skip(1).rev() {
                    self.current.remove(pos - 1);
                }
                return Err(reason);
            }
        };
        if index >= active {
            let next = self.cooling.remove(index - active);
            self.current.push_front(std::mem::replace(candidate, next));
            return Ok(Acquired {
                lane: Some(lease),
                account: 0,
                plugin: None,
            });
        }
        let (offset, pos, plugin) = positions
            .into_iter()
            .rev()
            .find(|(start, ..)| *start <= index)
            .unwrap();
        if pos > 0 {
            let next = self.current.remove(pos - 1).expect("queued route");
            self.current.push_front(std::mem::replace(candidate, next));
        }
        Ok(Acquired {
            lane: Some(lease),
            account: index - offset,
            plugin,
        })
    }

    pub(super) async fn advance(&mut self) -> bool {
        if self.has_more().await {
            return true;
        }
        let Some(retry_at) = self.replan() else {
            return false;
        };
        tokio::time::sleep_until(retry_at).await;
        true
    }

    pub(super) async fn observe(
        &mut self,
        candidate: Option<Candidate<'a>>,
        response: Response,
    ) -> Response {
        let Some(candidate) = candidate.filter(|_| self.rounds < MAX_ROUNDS) else {
            return response;
        };
        let delay = super::rate_limit::retry_after(&response.headers);
        if delay > candidate.patience() {
            return response;
        }
        let wait = if delay.is_zero() {
            Duration::from_secs(2 << self.rounds).min(MAX_DELAY)
        } else {
            delay
        };
        let ready = Instant::now() + wait;
        let (response, busy) = inspect_error(response, busy).await;
        if busy {
            self.waiting.push(Waiting { candidate, ready });
        }
        response
    }

    pub(super) fn replan(&mut self) -> Option<Instant> {
        self.later_member = false;
        if self.waiting.is_empty() || self.rounds == MAX_ROUNDS {
            return None;
        }
        let now = Instant::now();
        let started = *self.started.get_or_insert(now);
        self.waiting
            .retain(|entry| now.max(entry.ready) <= started + entry.candidate.patience());
        let retry_at = self.waiting.iter().map(|entry| entry.ready).min()?.max(now);
        let mut deferred = Vec::new();
        for entry in self.waiting.drain(..) {
            if entry.ready <= retry_at {
                self.current.push_back(entry.candidate);
            } else {
                deferred.push(entry);
            }
        }
        self.waiting = deferred;
        self.rounds += 1;
        Some(retry_at)
    }
}
