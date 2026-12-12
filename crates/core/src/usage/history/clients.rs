//! Self-service exposes per-key totals only. Share one bounded scan between
//! callers and keep its lock until the blocking read actually exits.
use super::{DAYS, MAX_GROUPS, Totals, first_day, today, visit_at};
use anyhow::{Result, ensure};
use jiff::civil::Date;
use nextjson::NsonSerialize;
use std::{
    collections::BTreeMap,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

#[derive(Clone, Default, NsonSerialize)]
pub(crate) struct Usage {
    today: Totals,
    week: Totals,
    month: Totals,
}

struct Snapshot {
    day: Date,
    at: Instant,
    clients: BTreeMap<String, Usage>,
}

#[derive(Default)]
pub(crate) struct Cache(Arc<Mutex<Option<Snapshot>>>);

impl Cache {
    pub(crate) async fn get(&self, root: &Path, id: &str) -> Result<Usage> {
        let day = today();
        let mut cached = self.0.clone().lock_owned().await;
        if let Some(snapshot) = cached.as_ref()
            && snapshot.day == day
            && snapshot.at.elapsed() < Duration::from_secs(15)
        {
            return Ok(snapshot.clients.get(id).cloned().unwrap_or_default());
        }
        let root = root.to_owned();
        let id = id.to_owned();
        tokio::task::spawn_blocking(move || {
            let week = first_day(day, 7)?;
            let mut clients = BTreeMap::<String, Usage>::new();
            visit_at(&root, day, DAYS, |date, row, _| {
                let key = row.gateway_key_id.as_deref().unwrap_or_default();
                if !key.is_empty()
                    && (key.len() != 24 || !key.bytes().all(|b| b.is_ascii_hexdigit()))
                {
                    return Ok(());
                }
                ensure!(
                    clients.len() < MAX_GROUPS || clients.contains_key(key),
                    "too many client identities"
                );
                let totals = clients.entry(key.to_owned()).or_default();
                totals.month.add(&row);
                if date >= week {
                    totals.week.add(&row);
                }
                if date == day {
                    totals.today.add(&row);
                }
                Ok(())
            })?;
            let result = clients.get(&id).cloned().unwrap_or_default();
            *cached = Some(Snapshot {
                day,
                at: Instant::now(),
                clients,
            });
            Ok(result)
        })
        .await?
    }
}
