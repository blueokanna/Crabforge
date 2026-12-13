//! History is observational. Only fresh provider readings create local points.
//! A downloaded series can never supply the gateway's allowance or reset time.
use super::{FOLDER, cached, hash, lock, read, report_index, wire::label};
use crate::{
    config,
    usage::{HOUR, MONTH, Report, WEEK},
};
use anyhow::{Context, Result, ensure};
use jiff::Timestamp;
use nextjson::{NsonDeserialize, NsonSerialize, Value};
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::LazyLock,
};

const LIMIT: usize = 8 * 1024 * 1024;
const KEEP: i64 = 45 * 86400;
const FILE: &str = "quota-history.json";
type History = BTreeMap<String, BTreeMap<String, Vec<Point>>>;

#[derive(NsonDeserialize, NsonSerialize)]
struct Point {
    at: String,
    left: f64,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    start: Option<String>,
    #[njson(default, rename = "resetsAt", skip_serializing_if = "Option::is_none")]
    reset: Option<String>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    limit: Option<f64>,
}

fn seconds(value: &str) -> Result<i64> {
    Ok(value
        .parse::<Timestamp>()
        .context("invalid quota timestamp")?
        .as_second())
}
fn time(at: i64) -> String {
    Timestamp::from_second(at)
        .expect("validated timestamp")
        .to_string()
}

fn window_span(name: &str, duration: Option<u64>) -> Option<u64> {
    if let Some(seconds) = duration.filter(|v| *v > 0) {
        return Some(seconds);
    }
    static DURATION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b([0-9]+)\s*-?\s*(min|minute|h|hr|hour|d|day|w|wk|week|month)s?\b").unwrap()
    });
    let name = name.to_ascii_lowercase();
    if let Some(m) = DURATION.captures(&name) {
        let unit = match &m[2] {
            "min" | "minute" => 60,
            "h" | "hr" | "hour" => HOUR,
            "d" | "day" => 24 * HOUR,
            "w" | "wk" | "week" => WEEK,
            _ => MONTH,
        };
        return m[1]
            .parse::<u64>()
            .ok()?
            .checked_mul(unit)
            .filter(|v| *v > 0);
    }
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .find_map(|word| match word {
            "hourly" | "hour" => Some(HOUR),
            "daily" | "day" => Some(24 * HOUR),
            "weekly" | "week" => Some(WEEK),
            "monthly" | "month" => Some(MONTH),
            _ => None,
        })
}

fn cycle_start(reset: i64, span: u64) -> Option<String> {
    let at = Timestamp::from_second(reset).ok()?;
    let start = if span == MONTH {
        // A monthly renewal on the 31st clamps to the previous month's last day.
        let utc = jiff::tz::TimeZone::UTC;
        let date = utc
            .to_datetime(at)
            .checked_sub(jiff::Span::new().months(1))
            .ok()?;
        utc.to_timestamp(date).ok()?
    } else {
        Timestamp::from_second(reset.checked_sub(span.try_into().ok()?)?).ok()?
    };
    Some(start.to_string())
}

impl Point {
    fn cycle(&self, previous: &Self, gap: i64) -> bool {
        let refill = self.left > previous.left + 5.;
        match (&self.reset, &previous.reset) {
            (None, None) => refill,
            (Some(new), Some(old)) => {
                let before = seconds(old).expect("normalized deadline");
                let moved = seconds(new).expect("normalized deadline") - before;
                let rolling = moved > 0 && (moved - gap).abs() <= 300;
                before <= seconds(&self.at).expect("normalized time")
                    || (!rolling && moved.abs() <= 300 && refill)
                    || moved > gap + 300
                    || moved < -300
            }
            _ => true,
        }
    }
}

fn compact(points: &mut Vec<Point>, now: i64, local: bool) -> Result<()> {
    let mut ordered = Vec::with_capacity(points.len());
    for mut point in points.drain(..) {
        let at = seconds(&point.at)?;
        if !(now - KEEP..=now + 300).contains(&at) {
            continue;
        }
        ensure!(
            (0.0..=100.0).contains(&point.left)
                && point.limit.is_none_or(|n| n.is_finite() && n >= 0.),
            "invalid quota reading"
        );
        point.at = time(at);
        for date in [&mut point.start, &mut point.reset].into_iter().flatten() {
            *date = time(seconds(date)?);
        }
        if let (Some(start), Some(reset)) = (&point.start, &point.reset)
            && seconds(reset)? - seconds(start)? == MONTH as i64
        {
            point.start = cycle_start(seconds(reset)?, MONTH);
        }
        ordered.push((at, point));
    }
    ordered.sort_by_key(|(at, _)| *at);
    let mut last = 0;
    for (at, point) in ordered {
        if at == last {
            continue;
        }
        if let Some(previous) = points.last()
            && !point.cycle(previous, at - last)
        {
            let mut replace = at - last < 30;
            if local && points.len() >= 2 {
                let start = &points[points.len() - 2];
                let first = seconds(&start.at)?;
                let flat = (start.left - previous.left).abs() < 0.05
                    && (point.left - previous.left).abs() < 0.05
                    && start.limit == previous.limit
                    && previous.limit == point.limit;
                replace |= !previous.cycle(start, last - first) && (flat || at - first < 300);
            }
            if replace {
                points.pop();
            }
        }
        points.push(point);
        last = at;
    }
    points.drain(..points.len().saturating_sub(6000));
    Ok(())
}

fn parse(data: &[u8]) -> Result<History> {
    ensure!(data.len() <= LIMIT, "quota history too large");
    let value =
        crate::json::unique_object_with_limit(data, 384 * 1024).context("invalid quota history")?;
    nextjson::from_value(value).map_err(|_| anyhow::anyhow!("invalid quota history"))
}

fn merge(into: &mut History, history: History, external: bool, local: bool) -> Result<()> {
    let now = Timestamp::now().as_second();
    for (key, windows) in history {
        let (provider, user) = key.split_once('|').context("invalid quota account")?;
        if !label(provider) || user.len() > 1024 || (!external && !opaque(user)) {
            continue;
        }
        // Never persist names or emails from a foreign account. An opaque
        // Crabforge series ID is already scoped to its source installation.
        let key = if external && !opaque(user) {
            format!(
                "{provider}|cf-{}",
                &hash(format!("{provider}\0{}", user.to_lowercase()))[..32]
            )
        } else {
            key
        };
        for (name, mut points) in windows {
            if !label(&name) {
                continue;
            }
            let line = into
                .entry(key.clone())
                .or_default()
                .entry(name)
                .or_default();
            line.append(&mut points);
            compact(line, now, local)?;
        }
    }
    into.retain(|_, windows| {
        windows.retain(|_, line| !line.is_empty());
        !windows.is_empty()
    });
    ensure!(
        into.values().map(BTreeMap::len).sum::<usize>() <= 1024
            && into
                .values()
                .flat_map(BTreeMap::values)
                .map(Vec::len)
                .sum::<usize>()
                <= 64000,
        "quota history too large"
    );
    Ok(())
}

fn opaque(user: &str) -> bool {
    user.strip_prefix("cf-")
        .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn encode(history: &History) -> Result<Vec<u8>> {
    let bytes = nextjson::to_vec(history).map_err(anyhow::Error::msg)?;
    ensure!(bytes.len() <= LIMIT, "quota history too large");
    Ok(bytes)
}

pub(super) fn normalize(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut result = History::new();
    merge(&mut result, parse(bytes)?, true, false)?;
    encode(&result)
}

fn current(dir: &Path) -> Result<History> {
    let mut result = History::new();
    if let Some(bytes) = read(&dir.join(FILE), LIMIT)? {
        merge(&mut result, parse(&bytes)?, false, false)?;
    }
    Ok(result)
}

pub(super) fn own(root: &Path, providers: &BTreeSet<&str>) -> Result<Option<Vec<u8>>> {
    let mut result = current(&root.join("usage"))?;
    result.retain(|key, _| {
        key.split_once('|')
            .is_some_and(|(provider, user)| providers.contains(provider) && opaque(user))
    });
    (!result.is_empty()).then(|| encode(&result)).transpose()
}

pub(crate) struct Sample(History);

impl Sample {
    pub(crate) fn from_key(root: &Path, report: &Report, key: &str) -> Option<Self> {
        let token = zeroize::Zeroizing::new(config::token(root).ok()?);
        let secret = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, token.as_bytes());
        Self::new(
            report,
            &super::super::fingerprint(&secret, b"usage:key\0", key),
        )
    }

    pub(crate) fn new(report: &Report, credential: &str) -> Option<Self> {
        if !label(&report.provider) || report.provider.contains('|') {
            return None;
        }
        let mut windows = BTreeMap::new();
        let now = Timestamp::now().as_second();
        for window in &report.windows {
            let Some(used) = window.used_percent.filter(|value| value.is_finite()) else {
                continue;
            };
            if !label(&window.name) {
                continue;
            }
            let Ok(reset) = window.resets_at.as_deref().map(seconds).transpose() else {
                continue;
            };
            if reset.is_some_and(|at| at <= now) {
                continue;
            }
            let start = reset.and_then(|at| {
                cycle_start(at, window_span(&window.name, window.duration_seconds)?)
            });
            windows.insert(
                window.name.clone(),
                vec![Point {
                    at: time(now),
                    left: ((100. - used).clamp(0., 100.) * 100.).round() / 100.,
                    start,
                    reset: reset.map(time),
                    limit: window
                        .limit
                        .filter(|n| reset.is_none() && *n > 0. && n.is_finite()),
                }],
            );
        }
        let id = hash(format!("quota-series\0{}\0{credential}", report.provider));
        (!windows.is_empty()).then(|| {
            Self(BTreeMap::from([(
                format!("{}|cf-{}", report.provider, &id[..32]),
                windows,
            )]))
        })
    }

    pub(crate) fn save(self, dir: &Path) -> Result<()> {
        let lock =
            super::open_file(&dir.join(".quota.lock"), true)?.context("missing quota lock")?;
        lock.lock()?;
        let mut history = current(dir)?;
        merge(&mut history, self.0, false, true)?;
        config::replace_contents(&dir.join(FILE), &encode(&history)?, None)
    }
}

pub fn quota_history(root: &Path, shared: bool) -> Result<Value> {
    let mut history = current(&config::private_subdirectories(root, &["usage"])?)?;
    if shared && root.join(FOLDER).try_exists()? {
        let folder = config::private_subdirectories(root, &[FOLDER])?;
        let _guard = lock(&folder)?;
        for (name, entry) in report_index(root, &folder)?.entries {
            if name.ends_with(".magpie-quotas") && entry.source.is_none() {
                merge(
                    &mut history,
                    parse(&cached(&folder, &entry)?)?,
                    false,
                    false,
                )?;
            }
        }
    }
    let mut data = nextjson::to_value(&history).map_err(anyhow::Error::msg)?;
    // A straight line across a reset would suggest a gradual refill. Mark
    // cycle boundaries in the display projection only, using the same rules
    // as sampling, so the chart can leave a gap between billing periods.
    for (account, windows) in history {
        for (name, line) in windows {
            let points = data
                .get_mut(&account)
                .and_then(|item| item.get_mut(&name))
                .and_then(Value::as_array_mut)
                .context("invalid quota series")?;
            for (i, pair) in line.windows(2).enumerate() {
                if pair[1].cycle(&pair[0], seconds(&pair[1].at)? - seconds(&pair[0].at)?) {
                    points[i + 1]
                        .as_object_mut()
                        .context("invalid quota point")?
                        .insert("newCycle".into(), Value::Bool(true));
                }
            }
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn quota_months_clamp_at_leap_days_and_duration_metadata_takes_precedence() -> Result<()> {
        for (name, expected) in [
            ("Monthly", MONTH),
            ("API · Month", MONTH),
            ("7d", WEEK),
            ("Weekly quota", WEEK),
            ("5-hour", 5 * HOUR),
            ("15 minutes", 900),
        ] {
            assert_eq!(window_span(name, None), Some(expected));
        }
        assert_eq!(window_span("Weekly", Some(HOUR)), Some(HOUR));
        assert_eq!(window_span("Unknown", None), None);
        assert_eq!(window_span("18446744073709551615 weeks", None), None);
        for (year, last) in [(2024, 29), (2025, 28)] {
            let reset = seconds(&format!("{year}-03-31T12:15:00Z"))?;
            let expected = format!("{year}-02-{last}T12:15:00Z");
            assert_eq!(cycle_start(reset, MONTH), Some(expected.clone()));
            let mut line = vec![Point {
                at: time(reset - 1),
                left: 3.,
                start: Some(time(reset - MONTH as i64)),
                reset: Some(time(reset)),
                limit: None,
            }];
            compact(&mut line, reset, false)?;
            assert_eq!(line[0].start, Some(expected));
        }
        Ok(())
    }

    #[test]
    fn quota_sampling_preserves_exact_thresholds_and_separate_refills() -> Result<()> {
        let now = Timestamp::now().as_second();
        let sample = |at, left| Point {
            at: time(now - 600 + at),
            left,
            start: None,
            reset: None,
            limit: None,
        };
        for (gap, count) in [(29, 1), (30, 2)] {
            let mut points = vec![sample(0, 85.), sample(gap, 81.)];
            compact(&mut points, now, false)?;
            assert_eq!(points.len(), count);
        }
        for (gap, count) in [(299, 2), (300, 3)] {
            let mut points = vec![sample(0, 85.), sample(60, 81.), sample(gap, 65.)];
            compact(&mut points, now, true)?;
            assert_eq!(points.len(), count);
        }
        let mut points = vec![sample(0, 10.), sample(10, 99.), sample(11, 95.)];
        compact(&mut points, now, true)?;
        assert_eq!(points.len(), 2);
        assert_eq!(points[1].left, 95.);
        Ok(())
    }

    #[test]
    fn quota_series_keep_refill_and_reset_boundaries_and_discard_expired_points() -> Result<()> {
        let now = Timestamp::now().as_second();
        let point = |ago: i64, left: f64, end: i64| Point {
            at: time(now - ago),
            left,
            reset: Some(time(now + end)),
            start: None,
            limit: None,
        };
        let mut points = vec![
            point(KEEP + 1, 45., -86400),
            point(3600, 40., -15),
            point(1800, 40., -15),
            point(600, 40., -15),
            point(20, 20., -15),
            point(10, 100., 3500),
            point(3, 99., 3500),
        ];
        compact(&mut points, now, true)?;
        assert_eq!(
            points
                .iter()
                .map(|p| seconds(&p.at).unwrap() - now)
                .collect::<Vec<_>>(),
            [-3600, -600, -20, -3]
        );
        assert!(!point(0, 70., 4050).cycle(&point(450, 35., 3600), 450));
        assert!(point(0, 70., 3600).cycle(&point(450, 35., 3600), 450));
        let root = tempfile::tempdir()?;
        let dir = config::private_subdirectories(root.path(), &["usage"])?;
        let id = "api|cf-00000000000000000000000000000000";
        Sample(BTreeMap::from([(
            id.into(),
            BTreeMap::from([("hour".into(), points)]),
        )]))
        .save(&dir)?;
        let view = quota_history(root.path(), false)?;
        assert_eq!(view[id]["hour"][3]["newCycle"], json!(true));
        assert!(!std::fs::read_to_string(dir.join(FILE))?.contains("newCycle"));
        Ok(())
    }

    #[test]
    fn quota_history_separates_credentials_and_strips_foreign_account_names() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = config::private_subdirectories(root.path(), &["usage"])?;
        let report = Report {
            provider: "api".into(),
            plan: None,
            api_available: None,
            windows: vec![crate::usage::Window::percent("week", 35., 604800, None)],
        };
        for account in ["first", "first", "second"] {
            Sample::new(&report, account).unwrap().save(&dir)?;
        }
        let view = quota_history(root.path(), false)?;
        assert_eq!(view.as_object().unwrap().len(), 2);
        assert!(!view.to_string().contains("first"));
        let at = Timestamp::now().to_string();
        let text=json!({"api|person@example.com":{"week":[{"at":at,"left":20}]},"api|PERSON@example.com":{"week":[{"at":at,"left":20}]}}).to_string();
        let cleaned = normalize(text.as_bytes())?;
        assert_eq!(parse(&cleaned)?.len(), 1);
        assert!(!std::str::from_utf8(&cleaned)?.contains('@'));
        assert!(normalize(text.replace("20}", "101}").as_bytes()).is_err());
        assert!(
            normalize(
                text.replace("\"left\":20", r#""left":20,"left":30"#)
                    .as_bytes()
            )
            .is_err()
        );
        Ok(())
    }
}
