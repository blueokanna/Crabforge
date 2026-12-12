//! Last successful completion per authorization. Store only keyed identities
//! and timestamps. Disk snapshots share the opt-in history writer.
use super::{fingerprint, lock, open_file};
use crate::config;
use anyhow::{Result, ensure};
use ring::hmac;
use std::{
    collections::BTreeMap,
    io::Read,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const LIMIT: usize = 4096;
type Entries = BTreeMap<String, i64>;

fn now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp_nanos() as i64
}

fn trim(entries: &mut Entries, at: i64) {
    let first = at.saturating_sub(30 * 86400 * 1_000_000_000);
    entries.retain(|id, ts| {
        id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) && (first..=at).contains(ts)
    });
    if entries.len() > LIMIT {
        let mut order: Vec<_> = entries.values().copied().collect();
        let cutoff = *order.select_nth_unstable_by(LIMIT - 1, |a, b| b.cmp(a)).1;
        let mut ties = LIMIT - order.iter().filter(|&&ts| ts > cutoff).count();
        entries.retain(|_, ts| {
            if *ts != cutoff {
                return *ts > cutoff;
            }
            if ties == 0 {
                return false;
            }
            ties -= 1;
            true
        });
    }
}

fn load(dir: &Path) -> Result<Entries> {
    let Some(file) = open_file(&dir.join("served.json"), false)? else {
        return Ok(Entries::new());
    };
    let mut data = Vec::new();
    file.take(512 * 1024 + 1).read_to_end(&mut data)?;
    ensure!(data.len() <= 512 * 1024, "invalid served index size");
    nextjson::from_slice(&data).map_err(|_| anyhow::anyhow!("invalid served index"))
}

pub(crate) struct Served {
    secret: hmac::Key,
    entries: Mutex<Entries>,
    dirty: AtomicBool,
}

impl Served {
    pub(crate) fn new(key: &str) -> Self {
        Self {
            secret: hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes()),
            entries: Mutex::default(),
            dirty: false.into(),
        }
    }

    pub(crate) fn restore(&self, root: &Path) {
        let dir = root.join("usage");
        if !dir.exists() {
            return;
        }
        if let Ok(path) = config::private_subdirectories(root, &["usage"])
            && let Ok(mut entries) = load(&path)
        {
            let before = entries.len();
            trim(&mut entries, now());
            self.dirty.store(entries.len() != before, Ordering::Relaxed);
            *self.entries.lock().unwrap_or_else(|e| e.into_inner()) = entries;
        }
    }

    pub(crate) fn identity(&self, provider: &str, id: &str, revision: &str) -> String {
        fingerprint(
            &self.secret,
            b"served:account\0",
            &format!("{provider}\0{id}\0{revision}"),
        )
    }

    pub(crate) fn mark(&self, id: String) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let at = now();
        entries.insert(id, at);
        if entries.len() > LIMIT {
            trim(&mut entries, at);
        }
        self.dirty.store(true, Ordering::Release);
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let before = entries.len();
        trim(&mut entries, now());
        if entries.len() != before {
            self.dirty.store(true, Ordering::Release);
        }
        Snapshot {
            latest: entries
                .iter()
                .max_by_key(|(_, ts)| *ts)
                .map(|(key, _)| key.clone()),
            entries: entries.clone(),
        }
    }

    pub(super) fn save(&self, dir: &Path) -> Result<()> {
        if !self.dirty.swap(false, Ordering::AcqRel) {
            return Ok(());
        }
        let result = self.write(dir);
        if result.is_err() {
            self.dirty.store(true, Ordering::Release);
        }
        result
    }

    fn write(&self, dir: &Path) -> Result<()> {
        let _guard = lock(dir)?;
        let mut disk = load(dir)?;
        for (id, at) in self
            .entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
        {
            let timestamp = disk.entry(id.clone()).or_default();
            *timestamp = (*timestamp).max(*at);
        }
        trim(&mut disk, now());
        let data = nextjson::to_vec(&disk).map_err(anyhow::Error::msg)?;
        config::replace_contents(&dir.join("served.json"), &data, None)
    }
}

pub(crate) struct Snapshot {
    latest: Option<String>,
    entries: Entries,
}

impl Snapshot {
    pub(crate) fn annotate(&self, row: &mut nextjson::Value, id: &str) {
        if let Some(at) = self.entries.get(id)
            && let Ok(when) = OffsetDateTime::from_unix_timestamp_nanos(*at as i128)
            && let Ok(time) = when.format(&Rfc3339)
            && let Some(fields) = row.as_object_mut()
        {
            fields.insert("lastServedAt".into(), nextjson::Value::String(time));
            if self.latest.as_deref() == Some(id) {
                fields.insert("last".into(), nextjson::Value::Bool(true));
            }
        }
    }
}
