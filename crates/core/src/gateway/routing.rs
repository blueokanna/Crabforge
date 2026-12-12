use super::{
    Api, Config, Destination, Gateway, NativeProtocols, Round, Target, affinity,
    classifier::{Choice, Classification, Question},
};
use crate::config::QuotaStrategy;
use futures_util::{Stream, StreamExt, stream};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    num::NonZeroU32,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[derive(Clone, Copy)]
pub(super) enum Route {
    Disabled,
    Model(Target),
    Group {
        tools: bool,
        index: usize,
        protocols: NativeProtocols,
    },
}

impl Route {
    pub(super) fn fallbacks(self, config: &Config) -> &[String] {
        match self {
            Self::Model(t) => &config.providers[t.provider].fallback,
            _ => &[],
        }
    }
    pub(super) fn protocols(self) -> Option<NativeProtocols> {
        match self {
            Self::Disabled => None,
            Self::Model(target) => Some(target.protocols),
            Self::Group { protocols, .. } => Some(protocols),
        }
    }
    pub(super) fn tools(self) -> bool {
        match self {
            Self::Disabled => false,
            Self::Model(_) => true,
            Self::Group { tools, .. } => tools,
        }
    }
}

#[derive(Clone)]
pub(super) struct Candidate<'a> {
    pub target: Target,
    pub destination: Destination<'a>,
    pub via: Vec<&'a str>,
    // Configuration has whole-second precision. Only materialize Durations
    // for attempts that are actually dispatched.
    first_content_secs: Option<NonZeroU32>,
    pub later_member: bool,
    pub cooling: bool,
    patience_secs: u32,
    pub quota: Option<QuotaStrategy>,
    pub drain_group: Option<&'a str>,
    pub effort: Option<&'a str>,
    pub rule: Option<Box<super::telemetry::RuleMatch>>,
}

impl Candidate<'_> {
    pub(super) fn first_content(&self) -> Option<Duration> {
        self.first_content_secs
            .map(|n| Duration::from_secs(n.get().into()))
    }

    pub(super) fn patience(&self) -> Duration {
        Duration::from_secs(self.patience_secs.into())
    }

    pub(super) fn api_limits<'a>(
        &self,
        gateway: &'a Gateway,
    ) -> Option<&'a super::rate_limit::RateLimits> {
        matches!(self.destination, Destination::Upstream(..))
            .then(|| gateway.rate_limits[self.target.provider].as_ref())
    }

    fn cooldown(&self, gateway: &Gateway) -> Option<super::rate_limit::Window> {
        self.api_limits(gateway)?
            .active(&gateway.config.providers[self.target.provider].models[self.target.model])
    }
}

enum Plan<'a> {
    Model(Candidate<'a>),
    Group {
        index: usize,
        round: Option<std::sync::Arc<Round>>,
        quota: Option<QuotaStrategy>,
        branches: Vec<(usize, Plan<'a>)>,
        preferred: usize,
        classify: Option<Box<Decision<'a>>>,
        remember: Option<Box<Remember>>,
    },
}

// Defer tight windows across the entire group tree. Otherwise a failed large
// member in a subgroup can send a long turn to its short sibling too early.
#[derive(Default)]
struct Pending<'a> {
    ready: Vec<Plan<'a>>,
    later: VecDeque<Plan<'a>>,
    minimum: u32,
}

impl<'a> Pending<'a> {
    fn pop(&mut self) -> Option<Plan<'a>> {
        self.ready.pop().or_else(|| {
            self.minimum = 0;
            self.later.pop_front()
        })
    }
}

// Use the same eligibility checks when looking ahead for a fitting subgroup,
// computing quota ranks and deciding whether a fallback is available.
#[derive(Clone, Copy)]
struct Eligible<'a> {
    gateway: &'a Gateway,
    emitted: &'a HashSet<(usize, usize)>,
    unrestricted: bool,
    skipped: &'a super::rate_limit::SkippedLimits,
}

impl Eligible<'_> {
    fn accepts(self, candidate: &Candidate<'_>, minimum: u32) -> bool {
        let target = candidate.target;
        target
            .protocols
            .context_window()
            .is_none_or(|n| n >= minimum)
            && !self.emitted.contains(&(target.provider, target.model))
            && (!self.unrestricted || !self.gateway.config.providers[target.provider].no_stand_in)
            && !self.skipped.skip(candidate.cooldown(self.gateway))
    }
}

impl Plan<'_> {
    fn windows(&self, visit: &mut impl FnMut(&Candidate<'_>)) {
        match self {
            Self::Model(c) => visit(c),
            Self::Group { branches, .. } => {
                for (_, branch) in branches {
                    branch.windows(visit);
                }
            }
        }
    }

    fn minimum_window(&self, tokens: usize, eligible: Eligible<'_>) -> u32 {
        if tokens == 0 {
            return 0;
        }
        let mut largest = 0;
        let mut smallest = u32::MAX;
        self.windows(&mut |candidate| {
            if let Some(n) = candidate.target.protocols.context_window() {
                smallest = smallest.min(n);
                if n > largest && n as usize >= tokens && eligible.accepts(candidate, 0) {
                    largest = n;
                }
            }
        });
        // If even the largest fit is at 95%, it is still a better choice
        // than a window the conversation has already outgrown.
        let minimum = u64::from(largest).min(tokens as u64 * 100 / 95 + 1) as u32;
        if minimum > smallest { minimum } else { 0 }
    }

    fn has_model(&self, eligible: Eligible<'_>, minimum: u32) -> bool {
        match self {
            Self::Model(c) => eligible.accepts(c, minimum),
            Self::Group { branches, .. } => {
                branches.iter().any(|(_, p)| p.has_model(eligible, minimum))
            }
        }
    }

    fn affinity(&self, session: &super::group_session::Selection) -> (bool, usize) {
        match self {
            Self::Model(c) => {
                let id = (c.target.provider, c.target.model);
                (
                    session.preferred != Some(id),
                    session.loads.get(&id).copied().unwrap_or_default(),
                )
            }
            Self::Group { branches, .. } => branches
                .iter()
                .map(|(_, p)| p.affinity(session))
                .min()
                .unwrap_or((true, usize::MAX)),
        }
    }

    fn eligible_targets(
        &self,
        branch: usize,
        targets: &mut Vec<(usize, Target)>,
        eligible: Eligible<'_>,
        minimum: u32,
    ) {
        match self {
            Self::Model(candidate) => {
                if eligible.accepts(candidate, minimum) {
                    targets.push((branch, candidate.target));
                }
            }
            Self::Group { branches, .. } => {
                for (_, plan) in branches {
                    plan.eligible_targets(branch, targets, eligible, minimum);
                }
            }
        }
    }
}

struct Decision<'a> {
    route: Route,
    settings: &'a crate::config::Classifiers,
    intents: Vec<&'a str>,
    automatic: bool,
    via: Vec<&'a str>,
    outer_limits: Limits<'a>,
}

struct Remember {
    key: affinity::Key,
    decision: affinity::Decision,
    replaced: Option<Option<usize>>,
}

#[derive(Default)]
struct Visited {
    models: HashSet<(usize, usize)>,
    groups: HashSet<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct RequestRoute<'a> {
    pub window_tokens: usize,
    pub billing: crate::config::BillingTime,
    pub budget: Option<&'a super::keys::budget::Reservation>,
    pub access: &'a super::keys::Access,
    pub pin: Option<&'a super::accounts::Pin>,
    pub api: Api<'a>,
    pub picks: &'a BTreeMap<String, usize>,
    pub facts: Option<&'a super::rules::Facts>,
    pub session: Option<&'a super::group_session::Selection>,
    pub paused: &'a AtomicBool,
    pub rate_limited: &'a super::rate_limit::SkippedLimits,
    pub classifier: bool,
    pub explicit_web: Option<(usize, usize)>,
    pub web_only: bool,
}

#[derive(Clone, Copy)]
struct Limits<'a> {
    in_group: bool,
    drain_group: Option<usize>,
    rule: Option<usize>,
    quota: Option<QuotaStrategy>,
    first_content: Option<i32>,
    patience: i32,
    group_effort: Option<&'a str>,
    member_effort: Option<&'a str>,
    automatic_effort: Option<&'static str>,
}

impl<'a> Limits<'a> {
    fn within(
        self,
        config: &Config,
        id: &'a str,
        index: usize,
        quota: Option<QuotaStrategy>,
    ) -> Self {
        let group = &id["group/".len()..];
        let inherit = |values: &BTreeMap<String, i32>, enclosing| {
            values
                .get(group)
                .copied()
                .filter(|&s| s != 0)
                .unwrap_or(enclosing)
        };
        Self {
            // A nested route selected for a parent belongs to the parent's drain
            // scope. Calling the subgroup directly has an independent choice.
            drain_group: self
                .drain_group
                .or_else(|| quota.is_some_and(QuotaStrategy::drains).then_some(index)),
            quota: quota.or(self.quota),
            first_content: self
                .first_content
                .map(|seconds| inherit(&config.group_first_content, seconds)),
            patience: inherit(&config.group_patience, self.patience),
            ..self
        }
    }

    fn for_member(mut self, primary: Option<&'a super::rules::Rule>, member: &str) -> Self {
        if let Some(rule) = primary.filter(|rule| !rule.use_effort.is_empty()) {
            self.group_effort.get_or_insert(&rule.use_effort);
            if rule.targets.iter().any(|target| target == member) {
                self.member_effort.get_or_insert(&rule.use_effort);
            }
        }
        self
    }
}

impl Gateway {
    // Snapshot all manual choices once per request, including nested groups. Membership
    // stays with the running configuration, while CLI and desktop picks take effect immediately.
    pub(super) async fn current_picks(&self) -> anyhow::Result<BTreeMap<String, usize>> {
        if self.manual_members.is_empty() {
            return Ok(BTreeMap::new());
        }
        #[derive(nextjson::NsonDeserialize)]
        struct Picks {
            #[njson(default)]
            group_picks: BTreeMap<String, String>,
        }
        let path = self.root.join("settings.json");
        let saved = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
            let bytes = crate::config::read_limited(&path, crate::config::MAX_CONFIG)?;
            Ok(nextjson::from_slice::<Picks>(&bytes)
                .map_err(|e| anyhow::anyhow!("invalid group picks: {e}"))?
                .group_picks)
        })
        .await??;
        Ok(self
            .manual_members
            .iter()
            .map(|(name, members)| {
                let pick = saved.get(name).unwrap_or(&self.config.group_picks[name]);
                let index = members.iter().position(|m| m == pick).unwrap_or(0);
                (name.clone(), index)
            })
            .collect())
    }

    pub(super) fn live_members(&self, name: &str, picks: &BTreeMap<String, usize>) -> &[String] {
        let members = &self.config.groups[name];
        match picks.get(name) {
            Some(&index) => members.get(index..=index).unwrap_or_default(),
            None => members,
        }
    }

    pub(super) fn candidates<'a>(
        &'a self,
        route: Route,
        request: RequestRoute<'a>,
        classification: Classification<'a>,
    ) -> impl Stream<Item = Candidate<'a>> + Send + 'a {
        let fallbacks = if request.web_only || request.pin.is_some() {
            &[]
        } else {
            route.fallbacks(&self.config)
        };
        let backups = fallbacks.iter().filter_map(|id| {
            let (_, backup) = self.resolve(id)?;
            if !request.access.allows(self, *backup) {
                return None;
            }
            Some((
                *backup,
                matches!(backup, Route::Group { .. }).then_some(id.as_str()),
            ))
        });
        let roots = std::iter::once((route, None)).chain(backups);
        let requested_group = matches!(route, Route::Group { .. });
        let limits = Limits {
            in_group: false,
            drain_group: None,
            rule: None,
            quota: None,
            first_content: requested_group.then_some(self.config.default_group_first_content),
            patience: match route {
                Route::Model(target) => self.config.providers[target.provider].patience,
                _ => self.config.default_group_patience,
            },
            group_effort: None,
            member_effort: None,
            automatic_effort: None,
        };
        // A direct request keeps its origin even when the primary lacks this protocol.
        let unrestricted =
            matches!(route, Route::Model(t) if !self.config.providers[t.provider].no_stand_in);
        let state = (
            roots,
            Pending::default(),
            Visited::default(),
            HashSet::new(),
            unrestricted,
            classification,
            BTreeMap::new(),
        );
        stream::unfold(
            state,
            move |(
                mut roots,
                mut pending,
                mut seen,
                mut emitted,
                mut unrestricted,
                mut classification,
                mut judged,
            )| async move {
                loop {
                    let eligible = Eligible {
                        gateway: self,
                        emitted: &emitted,
                        unrestricted,
                        skipped: request.rate_limited,
                    };
                    let plan = pending.pop().or_else(|| {
                        roots.find_map(|(root, group)| {
                            let mut via = group.into_iter().collect();
                            let plan =
                                self.expand(root, &request, &mut via, &mut seen, limits, None)?;
                            pending.minimum = plan.minimum_window(request.window_tokens, eligible);
                            Some(plan)
                        })
                    })?;
                    match plan {
                        Plan::Model(mut candidate) => {
                            let restricted =
                                self.config.providers[candidate.target.provider].no_stand_in;
                            if restricted && unrestricted {
                                continue;
                            }
                            if !emitted.insert((candidate.target.provider, candidate.target.model))
                            {
                                continue;
                            }
                            unrestricted |= !restricted;
                            candidate.cooling = request.rate_limited.skip(candidate.cooldown(self));
                            if candidate.cooling && !requested_group {
                                continue;
                            }
                            // Check for a viable fallback without spending a nested group's turn.
                            candidate.later_member = requested_group
                                && !candidate.cooling
                                && pending.ready.iter().chain(&pending.later).any(|p| {
                                    p.has_model(
                                        Eligible {
                                            gateway: self,
                                            emitted: &emitted,
                                            unrestricted,
                                            skipped: request.rate_limited,
                                        },
                                        0,
                                    )
                                });
                            return Some((
                                candidate,
                                (
                                    roots,
                                    pending,
                                    seen,
                                    emitted,
                                    unrestricted,
                                    classification,
                                    judged,
                                ),
                            ));
                        }
                        Plan::Group {
                            index,
                            round,
                            quota,
                            mut branches,
                            preferred,
                            classify,
                            remember,
                        } => {
                            if let Some(mut decision) = classify {
                                if !branches.iter().any(|(_, plan)| plan.has_model(eligible, 0)) {
                                    continue;
                                }
                                let Route::Group { index, .. } = decision.route else {
                                    unreachable!("classifier route group")
                                };
                                let key = (index, decision.automatic);
                                let choice = if let Some(&choice) = judged.get(&key) {
                                    choice
                                } else {
                                    let facts = request.facts.expect("classifier request facts");
                                    let choice = classification
                                        .choose(
                                            self,
                                            &self.group_ids[index],
                                            facts,
                                            Question {
                                                settings: decision.settings,
                                                intents: &decision.intents,
                                                automatic: decision.automatic,
                                            },
                                        )
                                        .await;
                                    judged.insert(key, choice);
                                    choice
                                };
                                if let Some(choice) = choice {
                                    // Assign shared descendants in the chosen rule order. A model already
                                    // attempted through another branch still runs only once per round.
                                    let mut available = Visited {
                                        models: emitted.clone(),
                                        groups: HashSet::new(),
                                    };
                                    pending.ready.extend(self.expand(
                                        decision.route,
                                        &request,
                                        &mut decision.via,
                                        &mut available,
                                        decision.outer_limits,
                                        Some(choice),
                                    ));
                                    continue;
                                }
                            }
                            if let Some(remember) = remember
                                && branches.iter().any(|(_, plan)| plan.has_model(eligible, 0))
                            {
                                let Remember {
                                    key,
                                    decision,
                                    replaced,
                                } = *remember;
                                self.turn_affinity.remember(key, decision, replaced);
                            }
                            let mut preferred = preferred;
                            if pending.minimum != 0
                                && branches
                                    .iter()
                                    .any(|(_, p)| !p.has_model(eligible, pending.minimum))
                            {
                                let mut later_preferred = 0;
                                let mut ready = Vec::with_capacity(branches.len());
                                let mut later = Vec::new();
                                for (pos, branch) in branches.into_iter().enumerate() {
                                    if branch.1.has_model(eligible, pending.minimum) {
                                        ready.push(branch);
                                    } else {
                                        later_preferred += usize::from(pos < preferred);
                                        later.push(branch);
                                    }
                                }
                                preferred -= later_preferred;
                                branches = ready;
                                pending.later.push_back(Plan::Group {
                                    index,
                                    round: if branches.is_empty() {
                                        round.clone()
                                    } else {
                                        None
                                    },
                                    quota,
                                    branches: later,
                                    preferred: later_preferred,
                                    classify: None,
                                    remember: None,
                                });
                                if branches.is_empty() {
                                    continue;
                                }
                            }
                            let mut ranks = BTreeMap::new();
                            if preferred != 0 && preferred < branches.len() {
                                pending.ready.push(Plan::Group {
                                    index,
                                    round,
                                    quota,
                                    branches: branches.split_off(preferred),
                                    preferred: 0,
                                    classify: None,
                                    remember: None,
                                });
                            } else if preferred == 0 && (round.is_some() || quota.is_some()) {
                                // A subgroup spends its turn only when forwarding reaches it.
                                // Exclude cooled members from quota scoring and round-robin
                                // turns. Keep their plans for a possible recovery while queued.
                                let deferred = pending.ready.len();
                                pending.ready.extend(
                                    branches
                                        .extract_if(.., |(_, plan)| !plan.has_model(eligible, 0))
                                        .map(|(_, plan)| plan),
                                );
                                pending.ready[deferred..].reverse();
                                if let Some(round) = round {
                                    round.order(&mut branches);
                                } else if let Some(mode) = quota
                                    && branches.len() > 1
                                {
                                    let mut targets = Vec::new();
                                    for (index, plan) in &branches {
                                        plan.eligible_targets(
                                            *index,
                                            &mut targets,
                                            eligible,
                                            pending.minimum,
                                        );
                                    }
                                    ranks = self.quota_ranks(mode, targets, index, request).await;
                                    let rank =
                                        |i: &usize| ranks.get(i).copied().unwrap_or_default();
                                    if mode == QuotaStrategy::Drain {
                                        crate::quota::drain::order(
                                            &mut branches,
                                            |(i, _)| rank(i).retained,
                                            |(i, _)| rank(i).remaining() == Some(0.0),
                                        );
                                    } else {
                                        branches.sort_by(|(a, _), (b, _)| {
                                            rank(a).compare(rank(b), mode)
                                        });
                                    }
                                }
                            }
                            if let Some(session) = request
                                .session
                                .filter(|s| s.preferred.is_some() || !s.loads.is_empty())
                            {
                                branches.sort_by_cached_key(|(index, plan)| {
                                    let (other, load) = plan.affinity(session);
                                    let remaining = ranks.get(index).and_then(|r| r.remaining());
                                    let low = remaining.is_some_and(|n| n <= 10.0);
                                    let spent = remaining.is_some_and(|n| n <= 2.0);
                                    (other || spent, if low { usize::MAX } else { load })
                                });
                            }
                            pending
                                .ready
                                .extend(branches.into_iter().rev().map(|(_, plan)| plan));
                        }
                    }
                }
            },
        )
        .fuse()
    }

    fn member_context(&self, id: &str, picks: &BTreeMap<String, usize>) -> Option<u32> {
        match *self.routes.get(id)? {
            Route::Disabled => None,
            Route::Model(target) => target.protocols.context_window(),
            Route::Group { index, .. } => self
                .live_members(&self.group_ids[index]["group/".len()..], picks)
                .iter()
                .filter_map(|id| self.member_context(id, picks))
                .min(),
        }
    }

    fn expand<'a>(
        &'a self,
        route: Route,
        request: &RequestRoute<'a>,
        via: &mut Vec<&'a str>,
        seen: &mut Visited,
        limits: Limits<'a>,
        choice: Option<Choice<'a>>,
    ) -> Option<Plan<'a>> {
        let index = match route {
            Route::Disabled => return None,
            Route::Group { index, .. } => index,
            Route::Model(target) => {
                if !request.access.allowed_provider(target.provider) {
                    return None;
                }
                if request
                    .pin
                    .is_some_and(|pin| pin.provider != target.provider)
                {
                    return None;
                }
                if request.session.is_some_and(|s| !s.allows(target)) {
                    return None;
                }
                if !seen.models.insert((target.provider, target.model)) {
                    return None;
                }
                let p = &self.config.providers[target.provider];
                if request
                    .budget
                    .is_some_and(|b| b.skips(&p.id, &p.models[target.model]))
                {
                    return None;
                }
                if p.web_site.is_some()
                    && request.explicit_web != Some((target.provider, target.model))
                {
                    return None;
                }
                return request
                    .api
                    .destination(p, &p.models[target.model])
                    .filter(|destination| {
                        !request.classifier || matches!(destination, Destination::Upstream(..))
                    })
                    .map(|destination| Candidate {
                        rule: limits.rule.map(|index| {
                            Box::new(super::telemetry::RuleMatch {
                                index,
                                pick: limits.automatic_effort,
                            })
                        }),
                        quota: limits.quota,
                        drain_group: limits
                            .drain_group
                            .filter(|_| request.pin.is_none())
                            .map(|i| self.group_ids[i].as_str()),
                        target,
                        destination,
                        via: via.clone(),
                        later_member: false,
                        cooling: false,
                        first_content_secs: limits
                            .first_content
                            .and_then(|n| u32::try_from(n).ok())
                            .and_then(NonZeroU32::new),
                        patience_secs: match limits.patience {
                            0 => 60,
                            seconds => seconds.max(0) as u32,
                        },
                        effort: limits
                            .member_effort
                            .or(limits.group_effort)
                            .or(limits.automatic_effort),
                    })
                    .map(Plan::Model);
            }
        };
        if !seen.groups.insert(index) {
            return None;
        }
        let id = &self.group_ids[index];
        let name = &id["group/".len()..];
        let members = self.live_members(name, request.picks);
        use super::keys::Routing;
        // Only the requested group can take a key override. Manual picks,
        // classifiers, fallback routes and nested groups retain their policy.
        let routing = if !limits.in_group
            && via.is_empty()
            && !request.classifier
            && !request.picks.contains_key(name)
        {
            request.access.routing
        } else {
            Routing::Follow
        };
        let configured = routing.quota(self.config.group_quota.get(name).copied());
        let outer_limits = limits;
        let mut limits = outer_limits.within(&self.config, id, index, configured);
        let facts = request.facts.filter(|_| !request.picks.contains_key(name));
        let rules = self.rules.get(name).map_or(&[][..], Vec::as_slice);
        let settings = self.config.group_classifiers.get(name);
        let key = facts
            .filter(|_| !rules.is_empty() || settings.is_some())
            .and_then(super::rules::Facts::affinity_turn)
            .map(|turn| affinity::Key::new(id, turn));
        let held = facts
            .filter(|facts| facts.continued())
            .and(key)
            .and_then(|key| self.turn_affinity.get(key));
        let intent = held
            .as_ref()
            .and_then(|held| held.intent.as_deref())
            .or_else(|| choice.and_then(|choice| choice.intent));
        let effort = held
            .as_ref()
            .and_then(|held| held.effort)
            .or_else(|| choice.and_then(|choice| choice.effort));
        limits.automatic_effort = limits.automatic_effort.or(effort);
        let classify = facts
            .filter(|_| request.pin.is_none() && choice.is_none() && held.is_none())
            .zip(settings)
            .and_then(|(facts, settings)| {
                // The smart template has exactly two routes. Its compaction and
                // image rules decide the entire order before either intent can
                // apply. Avoid sending these turns to a classifier as well.
                if self
                    .config
                    .group_templates
                    .get(name)
                    .is_some_and(|t| t.kind == "smart")
                    && rules
                        .iter()
                        .take_while(|r| !r.has_intent())
                        .any(|r| r.matches(facts))
                {
                    return None;
                }
                let intents = super::rules::intents(rules, facts);
                let automatic = settings.automatic_effort()
                    && facts.requests_reasoning()
                    && limits.automatic_effort.is_none()
                    && limits.member_effort.is_none()
                    && limits.group_effort.is_none();
                (automatic || !intents.is_empty()).then(|| {
                    Box::new(Decision {
                        route,
                        settings,
                        intents,
                        automatic,
                        via: via.clone(),
                        outer_limits,
                    })
                })
            });
        let ordered = facts.filter(|_| !rules.is_empty()).map(|facts| {
            let ordered = super::rules::ordered(
                members,
                rules,
                facts,
                intent,
                held.as_ref().map(|held| held.rule),
                |id| self.member_context(id, request.picks),
            );
            if ordered.members.len() < members.len() {
                request.paused.store(true, Ordering::Relaxed);
            }
            ordered
        });
        let grew = ordered.as_ref().is_some_and(|ordered| ordered.grew);
        let (mut ordered, primary) = ordered.map_or((None, None), |order| {
            (Some(order.members.into_iter()), order.primary)
        });
        if !limits.in_group {
            limits.in_group = true;
            limits.rule = primary.map(|r| r.index);
        }
        let remember = key
            .filter(|_| classify.is_none() && (held.is_none() || grew))
            .map(|key| {
                Box::new(Remember {
                    key,
                    decision: affinity::Decision {
                        rule: primary.map(|rule| rule.index),
                        intent: intent.map(str::to_owned),
                        effort,
                    },
                    replaced: held.as_ref().map(|held| held.rule),
                })
            });
        let mut original = members.iter().enumerate();
        let mut preferred_count = 0;
        let mut branches = Vec::new();
        let next = || match &mut ordered {
            Some(ranked) => ranked.next(),
            None => original.next().map(|(i, id)| (false, i, id.as_str())),
        };
        for (preferred, i, member) in std::iter::from_fn(next) {
            let child = self.routes[member];
            let nested = matches!(child, Route::Group { .. });
            if nested {
                via.push(member);
            }
            let choices = self.expand(
                child,
                request,
                via,
                seen,
                limits.for_member(primary, member),
                None,
            );
            if nested {
                via.pop();
            }
            if let Some(plan) = choices {
                preferred_count += usize::from(preferred);
                branches.push((i, plan));
            }
        }
        let quota = configured.or_else(|| limits.quota.filter(|mode| mode.drains()));
        (!branches.is_empty()).then(|| Plan::Group {
            index: if quota.is_some_and(QuotaStrategy::drains) {
                limits.drain_group.unwrap_or(index)
            } else {
                index
            },
            round: match routing {
                Routing::Follow => self.rounds.get(id).cloned(),
                Routing::Rotate | Routing::Weight => Some(self.key_round(
                    name,
                    request.access.policy_id(),
                    routing == Routing::Weight,
                )),
                _ => None,
            },
            quota,
            branches,
            preferred: preferred_count,
            classify,
            remember,
        })
    }
}
