//! Replace numeric fields independently. Removing an entire model requires a
//! matching digest of the complete generated entry, including optional fields.
//! Receipts are published and rolled back with the native settings file.
use super::{Catalog, json_object, jsonc};
use anyhow::Result;
use nextjson::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct ManagedLimits {
    pub saved: BTreeMap<String, u32>,
    pub next: BTreeMap<String, u32>,
}

impl ManagedLimits {
    pub fn generated(&self, digest: &str) -> bool {
        self.saved.contains_key(&format!("generated/{digest}"))
    }

    pub fn remember(&mut self, digest: &str) {
        self.next.insert(format!("generated/{digest}"), 1);
    }

    pub fn update(&mut self, key: String, current: Option<u32>, desired: Option<u32>) -> bool {
        if current.is_some() && self.saved.get(&key).copied() != current {
            return false;
        }
        if let Some(value) = desired {
            self.next.insert(key, value);
        }
        current != desired
    }

    pub fn claude(
        &mut self,
        mut text: String,
        models: &[String],
        catalog: &Catalog,
        percent: Option<u8>,
    ) -> Result<String> {
        let config = json_object(&text)?;
        let first = models
            .first()
            .and_then(|id| catalog.get(id))
            .and_then(|p| p.context_window());
        // Environment variables apply to every model in a Claude Code process.
        // Mixed profiles use per-model settings instead of a global override.
        let common = first.filter(|_| {
            models
                .iter()
                .all(|id| catalog.get(id).and_then(|p| p.context_window()) == first)
        });
        for (key, desired) in [
            ("CLAUDE_CODE_MAX_CONTEXT_TOKENS", common),
            ("CLAUDE_AUTOCOMPACT_PCT_OVERRIDE", percent.map(u32::from)),
        ] {
            let current = config.get("env").and_then(|env| env.get(key));
            let n = current
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<u32>().ok());
            if current.is_some() && n.is_none() {
                continue;
            }
            if self.update(key.into(), n, desired) {
                text = jsonc::parse(&text, &["env"])?
                    .expect("Claude gateway environment")
                    .edit(&text, key, desired.map(|n| json!(n.to_string())).as_ref())?;
            }
        }
        let mut settings = config
            .get("modelSettings")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let Some(entries) = settings.as_object_mut() else {
            return Ok(text);
        };
        let mut desired = BTreeMap::new();
        for id in models {
            if let Some(info) = catalog.get(id)
                && let Some(n) = info
                    .compact_at()
                    .or_else(|| info.context_window().filter(|_| common.is_none()))
            {
                desired.insert(id.clone(), Some(n.clamp(100_000, 1_000_000)));
            }
        }
        for id in self
            .saved
            .keys()
            .filter_map(|key| key.strip_prefix("model/"))
        {
            desired.entry(id.to_owned()).or_default();
        }
        let mut changed = false;
        for (id, limit) in desired {
            let current = entries
                .get(&id)
                .and_then(|entry| entry.get("autoCompactWindow"));
            let n = current
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());
            if current.is_some() && n.is_none() || entries.get(&id).is_some_and(|v| !v.is_object())
            {
                continue;
            }
            if !self.update(format!("model/{id}"), n, limit) {
                continue;
            }
            changed = true;
            if let Some(n) = limit {
                if let Some(entry) = entries.get_mut(&id).and_then(Value::as_object_mut) {
                    entry.insert("autoCompactWindow".into(), json!(n));
                } else {
                    entries.insert(id, json!({"autoCompactWindow":n}));
                }
            } else if let Some(entry) = entries.get_mut(&id).and_then(Value::as_object_mut) {
                entry.remove("autoCompactWindow");
                if entry.is_empty() {
                    entries.remove(&id);
                }
            }
        }
        if changed {
            text = jsonc::sync_object(
                &text,
                &["modelSettings"],
                config.get("modelSettings").unwrap_or(&Value::Null),
                &settings,
            )?;
        }
        Ok(text)
    }
}
