use super::{Gateway, routing::Candidate};
use crate::{
    config::QuotaStrategy,
    quota::{Allowance, Recent, Speed},
    routing_plugins::Seat,
    usage,
};
use futures_util::{StreamExt, stream};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex as SyncMutex},
    time::Duration,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::{
    sync::Mutex,
    time::{Instant, timeout},
};

#[derive(Default)]
pub(super) struct Cache {
    report: Mutex<Option<Reading>>,
    meter: SyncMutex<Option<(String, Arc<crate::quota::Meter>)>>,
    traffic: SyncMutex<BTreeMap<String, Arc<Recent>>>,
    speeds: SyncMutex<BTreeMap<String, Arc<Speed>>>,
}

struct Reading {
    expires: Instant,
    credential: Option<String>,
    allowance: Allowance,
    report: Option<Arc<usage::Report>>,
}

impl Cache {
    pub(super) fn meter(&self, id: &str) -> Option<Arc<crate::quota::Meter>> {
        self.meter
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .filter(|(key, _)| key == id)
            .map(|(_, meter)| meter.clone())
    }

    pub(super) fn speed(&self, model: &str) -> Arc<Speed> {
        let mut speeds = self.speeds.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(saved) = speeds.get(model) {
            return saved.clone();
        }
        speeds.entry(model.to_owned()).or_default().clone()
    }

    pub(super) fn traffic(&self, model: &str) -> Arc<Recent> {
        let mut traffic = self.traffic.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(saved) = traffic.get(model) {
            return saved.clone();
        }
        traffic.entry(model.to_owned()).or_default().clone()
    }

    pub(super) fn retain(&self, listed: impl Fn(&str) -> bool) {
        self.speeds
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|model, _| listed(model));
        self.traffic
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|model, _| listed(model));
    }

    pub(super) async fn read(
        &self,
        gateway: &Gateway,
        index: usize,
        kept: bool,
        expected_key: Option<&str>,
    ) -> (Allowance, Option<Arc<usage::Report>>) {
        let provider = &gateway.config.providers[index];
        if !usage::supported(provider) {
            return Default::default();
        }
        let mut saved = if kept {
            let Ok(saved) = self.report.try_lock() else {
                return Default::default();
            };
            saved
        } else {
            self.report.lock().await
        };
        let key = crate::config::provider_key(&gateway.root, &provider.key_env)
            .ok()
            .flatten()
            .map(zeroize::Zeroizing::new);
        if !provider.key_env.is_empty() && key.is_none() {
            *saved = None;
            *self.meter.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return Default::default();
        }
        let credential = key.as_ref().map(|s| super::accounts::key_id(gateway, s));
        if expected_key.is_some() && expected_key != credential.as_deref() {
            return Default::default();
        }
        if let Some(entry) = saved.as_ref()
            && entry.expires > Instant::now()
            && entry.credential == credential
        {
            return (entry.allowance, entry.report.clone());
        }
        if kept {
            return Default::default();
        }
        let mut allowance = Allowance::default();
        let mut ttl = 15;
        let report = timeout(Duration::from_secs(4), async {
            match key {
                Some(key) => usage::report(provider, &gateway.client, &key).await,
                None => usage::read_provider(&gateway.root, provider, &gateway.client, false).await,
            }
        })
        .await
        .ok()
        .and_then(Result::ok)
        .map(Arc::new);
        if let Some(report) = &report {
            if let (Some(journal), Some(id)) = (&gateway.journal, &credential)
                && !provider.owner_only()
            {
                journal.quota(report, id);
            }
            let now = OffsetDateTime::now_utc().unix_timestamp().max(0) as u64;
            let meter = credential.as_ref().map(|id| {
                let mut entry = self.meter.lock().unwrap_or_else(|e| e.into_inner());
                if let Some((key, meter)) = entry.as_ref()
                    && key == id
                {
                    return meter.clone();
                }
                let meter = Arc::new(crate::quota::Meter::default());
                *entry = Some((id.clone(), meter.clone()));
                meter
            });
            ttl = 60;
            let windows: Vec<_> = report
                .windows
                .iter()
                .filter(|w| !w.aside)
                .map(|window| {
                    let reset = window
                        .resets_at
                        .as_deref()
                        .and_then(|v| OffsetDateTime::parse(v, &Rfc3339).ok())
                        .map(|v| v.unix_timestamp().max(0) as u64);
                    if let Some(reset) = reset.filter(|end| *end > now) {
                        ttl = ttl.min(reset - now);
                    }
                    crate::quota::Window {
                        measured: meter.as_ref().and_then(|m| {
                            m.sample(
                                window.duration_seconds,
                                reset,
                                None,
                                window.used_percent.map(|n| 100. - n),
                                now,
                            )
                        }),
                        left: window.used_percent.map(|n| 100.0 - n),
                        reset,
                        span: window.duration_seconds,
                        limit: window.limit,
                        unit: window.unit.as_deref(),
                        ..Default::default()
                    }
                })
                .collect();
            allowance = Allowance::from_windows(windows, now);
            allowance.set_plan(report.plan.as_deref());
            if report.api_available == Some(false) {
                allowance.remaining = Some(0.0);
            }
        }
        *saved = Some(Reading {
            expires: Instant::now() + Duration::from_secs(ttl),
            credential,
            allowance,
            report: report.clone(),
        });
        (allowance, report)
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct Rank {
    pub(super) retained: bool,
    allowance: Allowance,
    price: Option<(f64, f64)>,
    context: Option<u32>,
    too_small: bool,
    seconds: Option<f64>,
    probe: bool,
}

impl Rank {
    fn seat(allowance: Allowance, provider: &crate::config::Provider, model: usize) -> Seat {
        Seat::new(
            format!(
                "{}/{}",
                provider.id,
                provider.original_id(&provider.models[model])
            ),
            provider.subscription_plugin.is_some() || provider.subscription().is_some(),
            allowance,
        )
    }
    pub(super) fn remaining(self) -> Option<f64> {
        self.allowance.remaining
    }

    pub(super) fn compare(self, other: Self, mode: QuotaStrategy) -> std::cmp::Ordering {
        if mode != QuotaStrategy::Drain && self.retained != other.retained {
            return other.retained.cmp(&self.retained);
        }
        let price = |a: Self| a.price.unwrap_or((f64::INFINITY, f64::INFINITY));
        let prices = || {
            price(self)
                .0
                .total_cmp(&price(other).0)
                .then_with(|| price(self).1.total_cmp(&price(other).1))
        };
        let depleted = |a: Self| a.allowance.remaining == Some(0.0);
        let smart = || {
            self.allowance
                .compare(other.allowance, QuotaStrategy::Smart)
        };
        match mode {
            QuotaStrategy::Cheap => prices(),
            QuotaStrategy::Free => other.allowance.free.cmp(&self.allowance.free),
            QuotaStrategy::FreeCheap => self.allowance.free_first(other.allowance, prices),
            QuotaStrategy::Small => {
                let class = |a: Self| {
                    (
                        depleted(a),
                        a.too_small,
                        a.allowance.band() >= 2,
                        a.context.unwrap_or(u32::MAX),
                    )
                };
                class(self).cmp(&class(other)).then_with(smart)
            }
            QuotaStrategy::Fast => {
                let seconds = |a: Self| {
                    if a.probe {
                        -1.0
                    } else {
                        a.seconds.unwrap_or(f64::INFINITY)
                    }
                };
                seconds(self).total_cmp(&seconds(other))
            }
            mode => self.allowance.compare(other.allowance, mode),
        }
    }
}

impl Gateway {
    /// Read quota metadata once per provider. Neither prompts nor credentials are
    /// shared between members. A slow quota endpoint must not stall group dispatch.
    pub(super) async fn quota_ranks(
        &self,
        requested: Option<QuotaStrategy>,
        targets: Vec<(usize, &Candidate<'_>)>,
        group: usize,
        request: super::routing::RequestRoute<'_>,
    ) -> (BTreeMap<usize, Rank>, Vec<Seat>) {
        let mode = requested.unwrap_or(QuotaStrategy::Smart);
        let tokens = request.facts.map_or(0, |f| f.tokens);
        let pin = request.pin.map(|pin| pin.id.as_str());
        let access = request.access;
        let retained = if mode.drains() && pin.is_none() {
            self.drains
                .current(access.policy_id(), &self.group_ids[group])
        } else {
            None
        };
        let retained = retained.as_ref();
        let mut by_provider = BTreeMap::<usize, Vec<_>>::new();
        for (position, (_, candidate)) in targets
            .iter()
            .enumerate()
            .filter(|_| mode.accounts().is_some())
        {
            let target = candidate.target;
            // A custom strategy can observe a suspended route. Do not send
            // a quota request through a provider that is asking us to wait.
            if requested.is_none() && candidate.cooldown(self).is_some() {
                continue;
            }
            if mode == QuotaStrategy::Fast
                && self.config.providers[target.provider]
                    .subscription_plugin
                    .is_none()
            {
                continue;
            }
            by_provider
                .entry(target.provider)
                .or_default()
                .push((target.model, position));
        }
        let mut quotas = BTreeMap::new();
        {
            let candidates = targets.as_slice();
            let reads = stream::iter(by_provider)
                .map(|(index, models)| async move {
                    let provider = &self.config.providers[index];
                    let grants = access.accounts(index);
                    let readings = if let Some(plugin) = &provider.subscription_plugin {
                        let ids: Vec<_> = models
                            .iter()
                            .map(|&(i, position)| {
                                candidates[position]
                                    .1
                                    .selector
                                    .unwrap_or_else(|| provider.original_id(&provider.models[i]))
                            })
                            .collect();
                        let free: Vec<_> = models
                            .iter()
                            .map(|&(i, _)| self.config.free_model(provider, &provider.models[i]))
                            .collect();
                        self.subscription_plugins
                            .allowances(
                                &self.root,
                                plugin,
                                &ids,
                                crate::subscription_plugins::Ranking {
                                    orders: request.orders,
                                    plugin_group: requested.is_none(),
                                    free: &free,
                                    strategy: mode.accounts().unwrap_or(QuotaStrategy::Smart),
                                    pin,
                                    grants,
                                    retained,
                                    provider: &provider.id,
                                },
                            )
                            .await
                            .unwrap_or_default()
                    } else {
                        let pin = pin.or_else(|| grants?.keys().next().map(String::as_str));
                        let (allowance, report) =
                            self.quotas[index].read(self, index, false, pin).await;
                        let with_windows = |model| {
                            report
                                .as_ref()
                                .filter(|_| requested.is_none())
                                .map(|report| {
                                    let mut seat = Rank::seat(allowance, provider, model);
                                    seat.windows(
                                        report.windows.iter().filter(|w| !w.aside).map(|w| {
                                            crate::quota::Window {
                                                span: w.duration_seconds,
                                                reset: w
                                                    .resets_at
                                                    .as_deref()
                                                    .and_then(|v| {
                                                        OffsetDateTime::parse(v, &Rfc3339).ok()
                                                    })
                                                    .map(|t| t.unix_timestamp().max(0) as u64),
                                                ..Default::default()
                                            }
                                        }),
                                        OffsetDateTime::now_utc().unix_timestamp().max(0) as u64,
                                    );
                                    Box::new(seat)
                                })
                        };
                        let retained = retained.filter(|pick| {
                            if pick.account().is_some()
                                || !models.iter().any(|&(i, _)| {
                                    pick.matches(
                                        &provider.id,
                                        provider.original_id(&provider.models[i]),
                                    )
                                })
                            {
                                return false;
                            }
                            if provider.key_env.is_empty() {
                                return pick.credential.is_none();
                            }
                            let Some(id) = pick.credential.as_deref() else {
                                return false;
                            };
                            crate::config::provider_key(&self.root, &provider.key_env)
                                .ok()
                                .flatten()
                                .map(zeroize::Zeroizing::new)
                                .is_some_and(|key| super::accounts::key_id(self, &key) == id)
                        });
                        models
                            .iter()
                            .map(|&(model, _)| crate::subscription_plugins::Rating {
                                seat: with_windows(model),
                                allowance,
                                retained: (mode == QuotaStrategy::Drain
                                    || allowance.remaining != Some(0.0))
                                    && retained.is_some_and(|p| {
                                        p.matches(
                                            &provider.id,
                                            provider.original_id(&provider.models[model]),
                                        )
                                    }),
                                seconds: None,
                            })
                            .collect()
                    };
                    (index, models, readings)
                })
                .buffer_unordered(4);
            tokio::pin!(reads);
            let _ = timeout(Duration::from_secs(12), async {
                while let Some((provider, models, readings)) = reads.next().await {
                    for ((model, _), value) in models.into_iter().zip(readings) {
                        quotas.insert((provider, model), value);
                    }
                }
            })
            .await;
        }
        let now = Instant::now();
        let mut ranks = BTreeMap::<usize, Rank>::new();
        let mut seats = Vec::new();
        let name = &self.group_ids[group]["group/".len()..];
        let weights = self
            .config
            .group_weights
            .get(name)
            .or_else(|| self.config.group_last_weights.get(name));
        let known = requested.is_none() && quotas.values().any(|v| v.allowance.remaining.is_some());
        for (branch, candidate) in targets {
            let target = candidate.target;
            let key = (target.provider, target.model);
            let mut missing = crate::subscription_plugins::Rating::default();
            let rating = quotas.get_mut(&key).unwrap_or(&mut missing);
            let mut rank = Rank {
                allowance: rating.allowance,
                retained: rating.retained,
                seconds: rating.seconds,
                ..Default::default()
            };
            let provider = &self.config.providers[target.provider];
            let model = &provider.models[target.model];
            if matches!(
                mode,
                QuotaStrategy::Free | QuotaStrategy::Expiring | QuotaStrategy::FreeCheap
            ) {
                rank.allowance.free |= self.config.free_model(provider, model);
            }
            match mode {
                QuotaStrategy::Cheap | QuotaStrategy::FreeCheap => {
                    rank.price = self
                        .config
                        .quote(provider, model, request.billing)
                        .map(|quote| {
                            let p = quote.for_input(tokens as u64);
                            (p.input + p.output, p.cache_read.unwrap_or(p.input))
                        });
                }
                QuotaStrategy::Small => {
                    rank.context = target.protocols.context_window();
                    rank.too_small = rank.context.is_some_and(|limit| tokens > limit as usize);
                }
                QuotaStrategy::Fast if provider.subscription_plugin.is_none() => {
                    rank.seconds = self.quotas[target.provider]
                        .speeds
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get(provider.original_id(model))
                        .and_then(|s| s.seconds(now));
                }
                _ => (),
            }
            if provider.subscription_plugin.is_none()
                && (requested.is_none() || mode == QuotaStrategy::Usage || mode.by_pace())
            {
                let traffic = self.quotas[target.provider]
                    .traffic
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if let Some(recent) = traffic.get(provider.original_id(model)) {
                    rank.allowance.recent = recent.at(now);
                }
            }
            if requested.is_none() {
                let mut seat = rating
                    .seat
                    .take()
                    .map(|s| *s)
                    .unwrap_or_else(|| Rank::seat(rank.allowance, provider, target.model));
                seat.tokens = rank.allowance.recent;
                seat.resting |= candidate.cooldown(self).is_some();
                seat.weight = weights
                    .and_then(|w| w.get(self.config.groups[name].get(branch)?))
                    .copied()
                    .unwrap_or(1);
                seat.learns = provider.codex_subscription
                    && known
                    && !seat.known
                    && self.subscriptions.learns(now);
                seats.push(seat);
            }
            let best = ranks.entry(branch).or_insert(rank);
            let retained = rank.retained || best.retained;
            if rank.compare(*best, mode).is_lt() {
                *best = rank;
            }
            if mode == QuotaStrategy::Drain {
                best.retained = retained;
            }
        }
        if mode.by_pace() {
            let top = ranks
                .values()
                .map(|r| r.allowance)
                .filter(|a| a.band() < 2)
                .map(Allowance::pace)
                .fold(0.0, f64::max);
            for rank in ranks.values_mut() {
                rank.allowance.pace_band(top);
            }
        }
        if mode == QuotaStrategy::Fast {
            let top = ranks
                .values()
                .filter_map(|r| r.seconds)
                .fold(f64::INFINITY, f64::min);
            let unknown = ranks.values().filter(|r| r.seconds.is_none()).count();
            if request.session.is_none_or(|s| s.preferred.is_none())
                && let Some(index) = self.speed_probes[group].choose(unknown, top.is_finite())
                && let Some(rank) = ranks
                    .values_mut()
                    .filter(|r| r.seconds.is_none())
                    .nth(index)
            {
                rank.probe = true;
            }
            for rank in ranks.values_mut() {
                rank.seconds = Some(crate::quota::speed_rank(rank.seconds, top));
            }
        }
        (ranks, seats)
    }
}
