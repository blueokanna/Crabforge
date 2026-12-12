//! A subscription period changes only on a confirmed reading from the same login.
use super::{Limit, load, save};
use crate::{
    config,
    gateway::{
        Gateway,
        keys::{Access, grants},
    },
};
use anyhow::{Context, Result, ensure};
use jiff::Timestamp;
use nextjson::{NsonDeserialize, NsonSerialize};
use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
pub(super) struct Window {
    pub pin: String,
    pub revision: String,
    pub window: String,
    pub stop_at: Option<f64>,
    pub used: Option<f64>,
    #[njson(default)]
    checked_at: i64,
}

struct Reading {
    until: i64,
    used: Option<f64>,
}

enum Report {
    Subscription(Vec<crate::subscription_plugins::Quota>),
    Provider(Arc<crate::usage::Report>),
}

impl Window {
    pub(super) fn new(
        root: &Path,
        pin: Option<String>,
        window: Option<String>,
        stop_at: Option<f64>,
    ) -> Result<Self> {
        let pin = pin.context("specify an account pin")?;
        let window = window.context("specify the account window name")?;
        ensure!(
            !window.trim().is_empty()
                && window.len() <= 256
                && !window.chars().any(char::is_control),
            "invalid account window"
        );
        ensure!(
            stop_at.is_none_or(|n| n > 0. && n <= 100.),
            "expected a stop percentage above 0 and at most 100"
        );
        ensure!(
            pin.split_once('/')
                .is_some_and(|(_, id)| !id.starts_with('!')),
            "expected a single account pin"
        );
        let revision = grants(root, vec![pin.clone()])?
            .remove(&pin)
            .context("unknown account pin")?;
        Ok(Self {
            pin,
            window,
            revision,
            stop_at,
            used: None,
            checked_at: 0,
        })
    }
    pub(super) fn scope(&self) -> (&str, &str) {
        (&self.pin, &self.window)
    }
    pub(super) fn stopped(&self) -> bool {
        self.stop_at
            .is_some_and(|cap| self.used.is_none_or(|used| used >= cap))
    }
    async fn report(&self, gw: &Gateway) -> Option<Report> {
        let (provider, id) = self.pin.split_once('/')?;
        let (index, p) = gw
            .config
            .providers
            .iter()
            .enumerate()
            .find(|(_, p)| p.id == provider)?;
        if let Some(plugin) = &p.subscription_plugin {
            let row = gw
                .subscription_plugins
                .directory_filtered(
                    &gw.root,
                    plugin,
                    false,
                    Some(id),
                    Some(&BTreeMap::from([(id.to_owned(), self.revision.clone())])),
                )
                .await
                .ok()?
                .pop()?;
            if format!("{plugin}/{}", row.revision?) != self.revision {
                return None;
            }
            Some(Report::Subscription(
                row.status.filter(|s| s.connected)?.quotas,
            ))
        } else {
            if self.revision != "key" {
                return None;
            }
            gw.quotas[index]
                .read(gw, index, false, Some(id))
                .await
                .1
                .map(Report::Provider)
        }
    }

    fn read(&self, report: &Report) -> Option<Reading> {
        match report {
            Report::Subscription(quotas) => {
                let mut matches = quotas.iter().filter(|q| q.id == self.window);
                let q = matches.next()?;
                if matches.next().is_some() {
                    return None;
                }
                Some(Reading {
                    until: i64::try_from(q.reset_at?).ok()?,
                    used: q.remaining_percent.map(|v| 100. - v),
                })
            }
            Report::Provider(report) => {
                let mut matches = report.windows.iter().filter(|q| q.name == self.window);
                let q = matches.next()?;
                if matches.next().is_some() {
                    return None;
                }
                let until = OffsetDateTime::parse(q.resets_at.as_deref()?, &Rfc3339)
                    .ok()?
                    .unix_timestamp();
                Some(Reading {
                    until,
                    used: q.used_percent,
                })
            }
        }
    }
}

impl Limit {
    fn apply_reading(&mut self, now: i64, started: i64, reading: Option<Reading>) -> Result<bool> {
        let Some(account) = self.account.as_mut() else {
            return Ok(false);
        };
        // Overlapping callers can finish out of order. A late response must
        // not undo a newer refusal, including a failed quota refresh.
        if started < account.checked_at && account.checked_at / 1_000_000_000 <= now {
            return Ok(false);
        }
        account.checked_at = started;
        let Some(reading) =
            reading.filter(|r| r.until > now && Timestamp::from_second(r.until).is_ok())
        else {
            // Keep the last confirmed boundary and counters while offline. An
            // unknown percentage cannot authorize a stop-at constrained turn.
            account.used = None;
            return Ok(true);
        };
        account.used = reading.used.filter(|n| (0.0..=100.0).contains(n));
        if let Some(previous) = self.until
            && previous <= now
        {
            self.reset(previous, previous)?;
        }
        self.until = Some(reading.until);
        Ok(true)
    }
}

#[derive(Default)]
pub(in crate::gateway) struct Readings {
    started: i64,
    windows: Vec<(String, Option<Reading>)>,
}

impl Readings {
    pub(super) fn apply(self, limits: &mut [&mut Limit]) -> Result<bool> {
        let mut changed = false;
        let now = Timestamp::now().as_second();
        for (generation, reading) in self.windows {
            if let Some(limit) = limits.iter_mut().find(|l| l.generation == generation) {
                changed |= limit.apply_reading(now, self.started, reading)?;
            }
        }
        Ok(changed)
    }
}

pub(in crate::gateway) async fn readings(gw: &Gateway, access: &Access) -> Readings {
    // Keep network and adapter work outside the cross-process settings lock.
    let started = OffsetDateTime::now_utc().unix_timestamp_nanos() as i64;
    // The issuer, child and model-specific budgets may all depend on the
    // same login. Read its windows together from a single authorized snapshot.
    let mut accounts = BTreeMap::new();
    for limit in &access.limits {
        if let Some(window) = &limit.account {
            accounts
                .entry((&window.pin, &window.revision))
                .or_insert_with(Vec::new)
                .push((&limit.generation, window));
        }
    }
    let snapshots =
        futures_util::future::join_all(accounts.into_values().map(|limits| async move {
            let report = tokio::time::timeout(Duration::from_secs(5), limits[0].1.report(gw))
                .await
                .ok()
                .flatten();
            (limits, report)
        }))
        .await;
    let mut windows = Vec::new();
    for (limits, report) in snapshots {
        for (generation, window) in limits {
            windows.push((
                generation.clone(),
                report.as_ref().and_then(|r| window.read(r)),
            ));
        }
    }
    Readings { started, windows }
}

pub(in crate::gateway) async fn refresh(
    gw: &Gateway,
    access: &Access,
) -> Result<Option<Vec<Limit>>> {
    if !access.limits.iter().any(|l| l.account.is_some()) {
        return Ok(None);
    }
    let readings = readings(gw, access).await;
    let root = gw.root.clone();
    let id = access.id.clone();
    let policy = access.policy;
    let renamed = access.renamed.clone();
    gw.key_queue
        .run(move || {
            let _guard = config::settings_lock(&root)?;
            let mut keys = load(&root)?;
            let owners = super::super::issue::authorized(&root, &keys, &id, policy)?
                .context("gateway key permissions changed")?;
            if readings.apply(&mut owners.limits(&mut keys))? {
                save(&root, &keys)?;
            }
            let mut limits = std::mem::take(&mut keys[owners.key].limits);
            if let Some(i) = owners.issuer {
                limits.append(&mut keys[i].limits);
            }
            if let Some(cfg) = renamed {
                for limit in &mut limits {
                    limit.resolve_names(&cfg);
                }
            }
            Ok(Some(limits))
        })
        .await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn missing_late_and_expired_readings_cannot_reopen_a_window() -> Result<()> {
        let mut limit: Limit = nextjson::from_str(&json!({
            "period":"account", "since":10, "until":20, "tokens":100,
            "generation":"first", "input":32,"output":20,"cached":0,
            "calls":1,"count_cache":false,"nanos":4,
            "account":{"pin":"work/a","revision":"work/1","window":"week","stop_at":80.0,"used":70.0}
        }).to_string()).map_err(anyhow::Error::msg)?;
        let sample = |until, used| {
            Some(Reading {
                until,
                used: Some(used),
            })
        };
        limit.apply_reading(15, 2, sample(20, 81.0))?;
        assert!(limit.spent());
        assert!(!limit.apply_reading(16, 1, sample(20, 2.0))?);
        assert!(limit.spent());
        limit.apply_reading(19, 4, None)?;
        assert!(!limit.apply_reading(19, 3, sample(20, 2.0))?);
        assert!(limit.spent());
        limit.apply_reading(21, 5, sample(20, 1.0))?;
        assert_eq!(limit.used(), 52);
        assert_eq!(limit.generation, "first");
        assert!(limit.spent());
        limit.apply_reading(22, 6, sample(30, 1.0))?;
        assert_eq!(limit.since, 20);
        assert_eq!(limit.used(), 0);
        assert_ne!(limit.generation, "first");
        assert!(!limit.spent());
        limit.input = 15;
        limit.apply_reading(23, 7, sample(31, 5.0))?;
        assert_eq!(limit.used(), 15);
        Ok(())
    }
}
