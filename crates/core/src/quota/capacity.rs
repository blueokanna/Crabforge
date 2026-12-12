//! Infer relative window sizes only when local accounting covers the entire
//! observed period. A partial first window cannot provide a reliable estimate.
use super::{DAY, HOUR, WEEK};
use crate::usage::Tokens;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Capacity {
    usd: Option<f64>,
    tokens: f64,
}

impl Capacity {
    pub(super) fn ratio(self, shorter: Self) -> f64 {
        match (self.usd, shorter.usd) {
            (Some(a), Some(b)) if a > 0. && b > 0. => a / b,
            _ => self.tokens / shorter.tokens,
        }
    }
}

struct Counter {
    opened: u64,
    pending: usize,
    end: u64,
    span: u64,
    model: Option<String>,
    tokens: Option<u64>,
    usd: Option<f64>,
}

impl Counter {
    fn matches(&self, model: &str, started: u64) -> bool {
        self.opened <= started && self.model.as_deref().is_none_or(|id| id == model)
    }
}

pub(crate) struct Measurement {
    meter: Option<Arc<Meter>>,
    model: String,
    started: u64,
}

/// One instance per authorization. Outstanding streams keep the old instance
/// across credential changes so their usage cannot enter a new account's quota.
#[derive(Default)]
pub(crate) struct Meter(Mutex<Periods>);

#[derive(Default)]
struct Periods {
    generation: u64,
    counters: Vec<Counter>,
}

impl Meter {
    pub fn sample(
        &self,
        span: Option<u64>,
        end: Option<u64>,
        model: Option<&str>,
        left: Option<f64>,
        now: u64,
    ) -> Option<Capacity> {
        let (span, end, left) = (span?, end?, left?);
        if !matches!(span, HOUR..DAY | WEEK)
            || end <= now
            || end - now > span
            || !(0.0..=100.).contains(&left)
        {
            return None;
        }
        let mut periods = self.0.lock().unwrap_or_else(|e| e.into_inner());
        periods.counters.retain(|c| c.end > now);
        let Some(c) = periods
            .counters
            .iter()
            .find(|c| c.end == end && c.span == span && c.model.as_deref() == model)
        else {
            if periods.counters.len() < 32 && left == 100. {
                periods.generation += 1;
                let opened = periods.generation;
                periods.counters.push(Counter {
                    opened,
                    pending: 0,
                    end,
                    span,
                    model: model.map(str::to_owned),
                    tokens: Some(0),
                    usd: Some(0.),
                });
            }
            return None;
        };
        let used = 100. - left;
        let tokens = c.tokens?;
        (c.pending == 0 && tokens > 0 && used > 0.).then(|| Capacity {
            usd: c.usd.map(|value| value / used),
            tokens: tokens as f64 / used,
        })
    }

    // Register before sending. A new window opened while waiting for headers
    // must never receive this turn, even on a coarse monotonic clock.
    pub fn begin(self: &Arc<Self>, model: &str) -> Option<Measurement> {
        let mut periods = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let started = periods.generation;
        let mut found = false;
        for c in periods
            .counters
            .iter_mut()
            .filter(|c| c.matches(model, started))
        {
            c.pending += 1;
            found = true;
        }
        found.then(|| Measurement {
            meter: Some(self.clone()),
            model: model.into(),
            started,
        })
    }
}

impl Measurement {
    pub fn record(mut self, tokens: Option<Tokens>, now: u64) {
        self.finish(tokens, now, false);
    }

    pub fn rejected(mut self) {
        self.finish(None, 0, true);
    }

    fn finish(&mut self, tokens: Option<Tokens>, now: u64, rejected: bool) {
        let Some(meter) = self.meter.take() else {
            return;
        };
        let count = tokens.and_then(|t| t.input?.checked_add(t.output?));
        let cost = tokens.and_then(|t| t.estimated_usd);
        let mut periods = meter.0.lock().unwrap_or_else(|e| e.into_inner());
        periods.counters.retain(|c| c.end > now);
        for c in periods
            .counters
            .iter_mut()
            .filter(|c| c.matches(&self.model, self.started))
        {
            c.pending -= 1;
            if rejected {
                continue;
            }
            c.tokens = c.tokens.and_then(|n| n.checked_add(count?));
            c.usd = c.usd.zip(cost).map(|(a, b)| a + b);
        }
    }
}

impl Drop for Measurement {
    fn drop(&mut self) {
        // Submission may have succeeded even if the response never arrived.
        self.finish(None, 0, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quota::{FIVE_HOURS, Window};

    #[test]
    fn complete_windows_prefer_comparable_limits_then_cost_then_tokens() {
        let meter = Arc::new(Meter::default());
        let window = |span, model, left| Window {
            span: Some(span),
            measured: meter.sample(Some(span), Some(span), model, Some(left), 10),
            ..Default::default()
        };
        let record = |name, usd| {
            meter.begin(name).unwrap().record(
                Some(Tokens {
                    input: Some(20),
                    output: Some(5),
                    estimated_usd: usd,
                    ..Default::default()
                }),
                10,
            )
        };
        window(WEEK, None, 100.);
        window(FIVE_HOURS, Some("m"), 100.);
        window(FIVE_HOURS, Some("partial"), 85.);
        record("m", Some(1.));
        record("partial", Some(2.));
        let mut week = window(WEEK, None, 90.);
        let mut short = window(FIVE_HOURS, Some("m"), 80.);
        assert!((week.ratio(short) - 6.).abs() < 1e-9);
        assert_eq!(week.ratio(window(FIVE_HOURS, Some("partial"), 65.)), 7.);
        week.unit = Some("credits");
        short.unit = week.unit;
        week.limit = Some(100.);
        short.limit = Some(10.);
        assert_eq!(week.ratio(short), 10.);
        record("m", None);
        assert_eq!(
            window(WEEK, None, 80.).ratio(window(FIVE_HOURS, Some("m"), 60.)),
            3.
        );
        assert_eq!(
            window(WEEK, None, 99.9).ratio(window(FIVE_HOURS, Some("m"), 20.)),
            7.
        );
        let rejected = meter.begin("m").unwrap();
        assert!(window(WEEK, None, 80.).measured.is_none());
        rejected.rejected();
        assert!(window(WEEK, None, 80.).measured.is_some());
        drop(meter.begin("m").unwrap());
        assert!(window(WEEK, None, 80.).measured.is_none());
        meter.begin("m").unwrap().record(None, WEEK);
        assert!(meter.begin("m").is_none());
    }

    #[test]
    fn concurrent_turns_do_not_cross_windows_models_or_authorizations() {
        let first = Arc::new(Meter::default());
        let next = Arc::new(Meter::default());
        let sample = |meter: &Meter, model, end, left, now| {
            meter.sample(Some(FIVE_HOURS), Some(end), Some(model), Some(left), now)
        };
        let measured = Some(Tokens {
            input: Some(40),
            output: Some(10),
            ..Default::default()
        });
        sample(&first, "m", FIVE_HOURS, 100., 0);
        let slow = first.begin("m").unwrap();
        let fast = first.begin("m").unwrap();
        fast.record(measured, 1);
        assert!(sample(&first, "m", FIVE_HOURS, 90., 2).is_none());
        assert!(first.begin("other").is_none());
        sample(&next, "m", FIVE_HOURS, 100., 2);
        slow.record(measured, 3);
        assert_eq!(sample(&first, "m", FIVE_HOURS, 90., 3).unwrap().tokens, 10.);
        assert!(sample(&next, "m", FIVE_HOURS, 90., 3).is_none());
        let delayed = first.begin("m").unwrap();
        sample(&first, "m", FIVE_HOURS * 2, 100., FIVE_HOURS);
        delayed.record(measured, FIVE_HOURS + 1);
        assert!(sample(&first, "m", FIVE_HOURS * 2, 90., FIVE_HOURS + 2).is_none());
        first.begin("m").unwrap().record(
            Some(Tokens {
                input: Some(50),
                ..Default::default()
            }),
            FIVE_HOURS + 3,
        );
        first.begin("m").unwrap().record(measured, FIVE_HOURS + 4);
        assert!(sample(&first, "m", FIVE_HOURS * 2, 80., FIVE_HOURS + 5).is_none());
    }
}
