//! Comparable routing signals. Unreported or expired allowances stay unknown.
use crate::config::QuotaStrategy;
use std::{cmp::Ordering, sync::Mutex};
use tokio::time::Instant;

mod capacity;
pub(crate) use capacity::{Capacity, Measurement, Meter};
pub(crate) mod drain;

/// Compare all streams against a single best sample. Pairwise tolerances would
/// produce a non-transitive ordering when three measurements are close.
#[derive(Default)]
pub(crate) struct Probes(std::sync::atomic::AtomicUsize);

impl Probes {
    pub fn choose(&self, unknown: usize, measured: bool) -> Option<usize> {
        if unknown == 0 {
            return None;
        }
        let turn = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let interval = if measured { 5 } else { 1 };
        turn.is_multiple_of(interval)
            .then_some(turn / interval % unknown)
    }
}

pub(crate) fn speed_rank(seconds: Option<f64>, best: f64) -> f64 {
    match seconds {
        Some(n) if n <= best * 1.1 => best,
        Some(n) => n,
        None => f64::INFINITY,
    }
}

#[derive(Default)]
pub(crate) struct Speed(Mutex<Option<(Instant, f64, f64)>>);

impl Speed {
    pub fn observe(&self, first_seconds: f64, generating_seconds: f64, tokens: u64) {
        if tokens < 2 || generating_seconds < 0.001 {
            return;
        }
        let sample = first_seconds + 200.0 * generating_seconds / (tokens - 1) as f64;
        let mut saved = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let (sum, weight) = saved
            .filter(|(at, _, _)| now.duration_since(*at).as_secs() < 3600)
            .map_or((0.0, 0.0), |(at, total, n)| {
                let decay = (-(now - at).as_secs_f64() / 1200.0).exp2();
                (total * decay, n * decay)
            });
        *saved = Some((now, sum + sample, weight + 1.0));
    }

    pub fn seconds(&self, now: Instant) -> Option<f64> {
        let (at, total, weight) = (*self.0.lock().unwrap_or_else(|e| e.into_inner()))?;
        (now.saturating_duration_since(at).as_secs() < 3600).then_some(total / weight)
    }
}

/// Exponentially decayed traffic. One hour halves the weight of an observation.
#[derive(Default)]
pub(crate) struct Recent(Mutex<Option<(Instant, f64)>>);

impl Recent {
    pub fn at(&self, now: Instant) -> f64 {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .map_or(0.0, |(at, n)| {
                n * (-now.saturating_duration_since(at).as_secs_f64() / 3600.0).exp2()
            })
    }

    pub fn add(&self, count: u64) {
        let mut saved = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let prior = saved.map_or(0.0, |(at, n)| {
            n * (-(now - at).as_secs_f64() / 3600.0).exp2()
        });
        *saved = Some((now, prior + count as f64));
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Allowance {
    pub remaining: Option<f64>,
    pub reset: Option<u64>,
    pub free: bool,
    lapse: Option<u64>,
    weekly_reset: Option<u64>,
    rate: Option<f64>,
    pub recent: f64,
}

const WEEK: u64 = 604800;
const FIVE_HOURS: u64 = 18000;
const HOUR: u64 = 3600;
const DAY: u64 = 86400;

#[derive(Clone, Copy, Default)]
pub(crate) struct Window<'a> {
    pub measured: Option<Capacity>,
    pub left: Option<f64>,
    pub reset: Option<u64>,
    pub span: Option<u64>,
    pub limit: Option<f64>,
    pub unit: Option<&'a str>,
    pub expires_at: Option<u64>,
    pub expiring: Option<f64>,
}

impl Window<'_> {
    fn expiring_share(self, left: f64) -> f64 {
        match (self.expiring, self.limit) {
            (Some(n), Some(total)) if total > 0.0 => (n / total * 100.).clamp(0., left),
            _ => left,
        }
    }

    pub(crate) fn renewal(self, now: u64) -> Option<u64> {
        let reset = self
            .reset
            .filter(|t| *t > now)
            .or_else(|| self.span.filter(|n| *n > 0).map(|n| now.saturating_add(n)));
        let Some(expiry) = self
            .expires_at
            .filter(|t| *t > now && self.expiring != Some(0.))
        else {
            return reset;
        };
        // If every remaining credit carries over, nothing is lost at reset.
        if self
            .remaining(now)
            .is_some_and(|left| left > 0. && self.expiring_share(left) >= left)
        {
            return Some(expiry);
        }
        Some(reset.map_or(expiry, |t| t.min(expiry)))
    }

    fn remaining(self, now: u64) -> Option<f64> {
        self.left
            .filter(|n| (0.0..=100.0).contains(n) && self.reset.is_none_or(|end| end > now))
    }

    fn rate(self, left: f64, now: u64) -> Option<f64> {
        if self.span.is_some_and(|n| n < HOUR) {
            return None;
        }
        let hourly = |share: f64, end: u64| share / ((end - now) as f64 / 3600.).max(1.);
        let Some(expires) = self.expires_at.filter(|t| *t > now) else {
            return self.reset.map(|end| hourly(left, end));
        };
        let expiring = self.expiring_share(left);
        // Credits that carry over do not have to be spent before this reset.
        let loss = self.reset.map_or(0., |end| {
            hourly(if expires > end { left - expiring } else { left }, end)
        });
        Some(loss.max(hourly(expiring, expires)))
    }

    fn ratio(self, shorter: Self) -> f64 {
        let span = shorter.span.unwrap_or(FIVE_HOURS) as f64;
        let max = WEEK as f64 / span;
        if let (Some(week), Some(short), Some(unit)) = (self.limit, shorter.limit, self.unit)
            && shorter.unit == Some(unit)
            && !unit.is_empty()
            && short > 0.
            && (1.0..=max).contains(&(week / short))
        {
            return week / short;
        }
        if let (Some(week), Some(short)) = (self.measured, shorter.measured) {
            let ratio = week.ratio(short);
            if (1.0..=max).contains(&ratio) {
                return ratio;
            }
        }
        (7.0 * FIVE_HOURS as f64 / span).clamp(1., max)
    }
}

impl Allowance {
    pub fn from_windows<'a>(
        windows: impl IntoIterator<Item = Window<'a>, IntoIter: Clone>,
        now: u64,
    ) -> Self {
        let windows = windows.into_iter();
        let mut result = Self::default();
        let mut week: Option<(f64, Window<'a>)> = None;
        let mut long_rate = None;
        let mut long_remaining = None;
        let minimum = |slot: &mut Option<f64>, value: f64| {
            *slot = Some(slot.map_or(value, |old| old.min(value)));
        };
        for w in windows.clone() {
            let Some(left) = w.remaining(now) else {
                continue;
            };
            if let Some(end) = w
                .expires_at
                .filter(|end| *end > now && w.expiring != Some(0.0))
            {
                result.lapse = Some(result.lapse.map_or(end, |old| old.min(end)));
            }
            minimum(&mut result.remaining, left);
            if let Some(reset) = w.reset {
                result.reset = Some(result.reset.map_or(reset, |r| r.min(reset)));
                if w.span == Some(WEEK) {
                    result.weekly_reset = Some(result.weekly_reset.map_or(reset, |r| r.min(reset)));
                }
            }
            if w.span.is_none_or(|span| span >= HOUR) {
                minimum(&mut long_remaining, left);
            }
            let Some(rate) = w.rate(left, now) else {
                continue;
            };
            match w.span {
                Some(WEEK) if week.is_none_or(|(r, _)| rate < r) => week = Some((rate, w)),
                Some(DAY..) => minimum(&mut long_rate, rate),
                None if w.expires_at.is_some_and(|end| end > now) => minimum(&mut long_rate, rate),
                _ => (),
            }
        }
        let mut short_rate = None;
        for w in windows.filter(|w| matches!(w.span, Some(HOUR..DAY))) {
            if let Some(rate) = w.remaining(now).and_then(|left| w.rate(left, now)) {
                let ratio = week.map_or(1.0, |(_, weekly)| weekly.ratio(w));
                minimum(&mut short_rate, rate / ratio);
            }
        }
        // A short window limits a weekly budget. Without a week, prefer the
        // short budget, then a dated balance, then the standard weekly estimate.
        result.rate = Some(
            week.map(|(rate, _)| short_rate.map_or(rate, |short| rate.min(short)))
                .or(short_rate)
                .or(long_rate)
                .unwrap_or_else(|| long_remaining.unwrap_or(100.0) / 168.0),
        );
        result
    }

    pub fn pace(self) -> f64 {
        self.rate
            .unwrap_or_else(|| self.remaining.unwrap_or(100.0) / 168.0)
    }

    pub fn pace_band(&mut self, fastest: f64) {
        if self.pace() >= fastest * 0.9 && self.band() < 2 {
            self.rate = Some(fastest);
        }
    }

    pub fn band(self) -> u8 {
        match self.remaining {
            Some(0.0) => 4,
            Some(n) if n <= 2.0 => 3,
            Some(n) if n <= 10.0 => 2,
            None => 1,
            Some(_) => 0,
        }
    }

    pub fn set_plan(&mut self, plan: Option<&str>) {
        if let Some(plan) = plan {
            let name = plan.to_ascii_lowercase();
            self.free = ["free", "trial", "免费", "试用", "體驗", "体验"]
                .iter()
                .any(|word| name.contains(word));
        }
    }

    // Equal hours preserve the configured order. An undated balance comes last.
    fn expiry_hour(self) -> u64 {
        self.reset
            .into_iter()
            .chain(self.lapse)
            .min()
            .unwrap_or(u64::MAX)
            / HOUR
    }

    pub fn free_first(self, other: Self, paid: impl FnOnce() -> Ordering) -> Ordering {
        let class = |a: Self| if a.band() >= 3 { 2 } else { u8::from(!a.free) };
        let expiry = || self.expiry_hour().cmp(&other.expiry_hour());
        class(self)
            .cmp(&class(other))
            .then_with(|| match class(self) {
                0 => expiry(),
                1 => paid().then_with(expiry),
                _ => self.compare(other, QuotaStrategy::Smart),
            })
    }

    /// Lower sorts first. A balance without a reset never implies a weekly window.
    pub fn compare(self, other: Self, strategy: QuotaStrategy) -> Ordering {
        if strategy == QuotaStrategy::Drain {
            return (self.remaining == Some(0.0)).cmp(&(other.remaining == Some(0.0)));
        }
        if strategy == QuotaStrategy::Expiring {
            return self.free_first(other, || self.compare(other, QuotaStrategy::Smart));
        }
        let remaining = || {
            other
                .remaining
                .unwrap_or(-1.0)
                .total_cmp(&self.remaining.unwrap_or(-1.0))
        };
        let traffic = || self.recent.total_cmp(&other.recent);
        if strategy == QuotaStrategy::Usage {
            return other
                .remaining
                .unwrap_or(100.0)
                .total_cmp(&self.remaining.unwrap_or(100.0))
                .then_with(traffic);
        }
        let band = |a: Self| {
            if strategy.by_pace() && a.remaining.is_none() {
                0
            } else {
                a.band()
            }
        };
        band(self).cmp(&band(other)).then_with(|| {
            if self.band() >= 2 {
                return remaining().then_with(traffic);
            }
            if strategy.by_pace() {
                return other.pace().total_cmp(&self.pace()).then_with(traffic);
            }
            let hours = |a: Self| {
                (
                    a.weekly_reset.or(a.reset).unwrap_or(u64::MAX) / 3600,
                    a.reset.unwrap_or(u64::MAX) / 3600,
                )
            };
            hours(self).cmp(&hours(other)).then_with(remaining)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(left: f64, reset: u64, span: u64) -> Window<'static> {
        Window {
            left: Some(left),
            reset: Some(reset),
            span: Some(span),
            ..Default::default()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn speed_weights_recent_completions_and_expires_idle_models() {
        let speed = Speed::default();
        speed.observe(1.0, 4.0, 201);
        tokio::time::advance(std::time::Duration::from_secs(1200)).await;
        speed.observe(1.0, 1.0, 201);
        assert_eq!(speed.seconds(Instant::now()), Some(3.0));
        tokio::time::advance(std::time::Duration::from_secs(3600)).await;
        assert_eq!(speed.seconds(Instant::now()), None);
    }

    #[test]
    fn routing_modes_respect_expiry_exhaustion_and_competing_weekly_windows() {
        let mut early =
            Allowance::from_windows([window(40., 7300, WEEK), window(0., 100, WEEK)], 100);
        let late_week = window(90., 14500, WEEK);
        let daily = window(60., 200, 86400);
        let late = Allowance::from_windows([late_week, daily], 100);
        assert!(early.compare(late, QuotaStrategy::Smart).is_lt());
        assert!(late.compare(early, QuotaStrategy::Usage).is_lt());
        assert!(late.compare(early, QuotaStrategy::Pace).is_lt());
        let late = Allowance::from_windows([late_week, daily, window(30., 14500, WEEK)], 100);
        assert!(early.compare(late, QuotaStrategy::Pace).is_lt());
        early.remaining = Some(0.0);
        for strategy in [
            QuotaStrategy::Smart,
            QuotaStrategy::Pace,
            QuotaStrategy::Usage,
        ] {
            assert!(early.compare(Allowance::default(), strategy).is_gt());
        }
    }

    #[test]
    fn expiring_balances_use_the_first_live_loss_and_keep_hour_ties_stable() {
        let now = 10 * HOUR;
        let account = |left, reset, lapse, expiring, plan| {
            let mut a = Allowance::from_windows(
                [Window {
                    left: Some(left),
                    reset,
                    expires_at: lapse,
                    expiring,
                    limit: Some(100.),
                    ..Default::default()
                }],
                now,
            );
            a.set_plan(Some(plan));
            a
        };
        let early = account(
            20.,
            Some(now + DAY),
            Some(now + HOUR + 900),
            Some(10.),
            "TRIAL",
        );
        let tied = account(90., Some(now + HOUR), None, None, "免费");
        let late = account(30., Some(now + 2 * HOUR), None, None, "Free");
        let unknown = account(50., None, None, None, "體驗");
        let paid = account(88., Some(now + 1), None, None, "Plus");
        let low = account(2., Some(now + 1), None, None, "Free");
        let exhausted = account(0., Some(now + 1), None, None, "Free");
        let compare = |a: Allowance, b| a.compare(b, QuotaStrategy::Expiring);
        assert_eq!(compare(early, tied), Ordering::Equal);
        assert_eq!(early.pace(), 10. / 1.25);
        for date in [Some(now), Some(now - 1)] {
            assert_eq!(
                compare(account(50., None, date, Some(10.), "trial"), unknown),
                Ordering::Equal
            );
        }
        assert_eq!(
            compare(
                account(50., None, Some(now + 1), Some(0.), "trial"),
                unknown
            ),
            Ordering::Equal
        );
        let mut order = [exhausted, paid, unknown, early, low, late, tied];
        order.sort_by(|a, b| compare(*a, *b));
        assert_eq!(
            order.map(|a| a.remaining.unwrap()),
            [20., 90., 30., 50., 88., 2., 0.]
        );
        assert!(early.free_first(paid, || unreachable!()).is_lt());
        assert!(low.free_first(paid, || unreachable!()).is_gt());
    }

    #[test]
    fn pace_ties_include_the_exact_ninety_percent_boundary() {
        let now = 1000;
        let allowance = |left, seconds| {
            Allowance::from_windows(
                [Window {
                    left: Some(left),
                    reset: Some(now + seconds),
                    span: Some(WEEK),
                    ..Default::default()
                }],
                now,
            )
        };
        let fastest = allowance(20., 2 * HOUR).pace();
        let mut tied = allowance(90., 10 * HOUR);
        let mut slower = allowance(90., 10 * HOUR + 1);
        tied.pace_band(fastest);
        slower.pace_band(fastest);
        assert_eq!(tied.pace(), fastest);
        assert!(slower.pace() < fastest * 0.9);
    }

    #[test]
    fn pace_scales_each_short_window_before_comparing_and_ignores_rate_caps() {
        let reading = Allowance::from_windows(
            [
                window(60.0, 360000, WEEK),
                window(8.0, 7200, 7200),
                window(15.0, 18000, FIVE_HOURS),
            ],
            0,
        );
        assert!((reading.pace() - 4.0 / 17.5).abs() < 1e-9);
        let cap = Allowance::from_windows([window(40.0, 60, 60)], 0);
        assert_eq!(cap.remaining, Some(40.0));
        assert_eq!(cap.pace(), Allowance::default().pace());
    }

    #[tokio::test(start_paused = true)]
    async fn decay_near_exhaustion_and_short_window_limits() {
        let traffic = Recent::default();
        traffic.add(80);
        tokio::time::advance(std::time::Duration::from_secs(3600)).await;
        traffic.add(10);
        assert_eq!(traffic.at(Instant::now()), 50.0);
        let mut a = Allowance::from_windows(
            [window(60., 360000, WEEK), window(12., 16200, FIVE_HOURS)],
            0,
        );
        let b = Allowance::from_windows([window(50., 360000, WEEK)], 0);
        assert!(b.compare(a, QuotaStrategy::Pace).is_lt());
        a.remaining = Some(10.0);
        let unknown = Allowance::default();
        assert!(b.compare(unknown, QuotaStrategy::Smart).is_lt());
        assert!(unknown.compare(a, QuotaStrategy::Smart).is_lt());
        assert!(unknown.compare(b, QuotaStrategy::Usage).is_lt());
    }
}
