//! Merge Markdown definitions without widening path scopes or publishing files.
use super::{MAX_RULE_FILE, MAX_STORE, Rule, Store, lock_library_while, validate_name};
use crate::backup_sync::{Transfer, library};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

struct Rules;

fn portable(mut rule: Rule) -> Result<Value> {
    rule.agents.clear();
    let normalized = rule.clone().normalize()?;
    ensure!(
        normalized.name == rule.name && normalized.paths == rule.paths,
        "rule scope requires local review"
    );
    ensure!(
        !std::iter::once(&normalized.body)
            .chain(&normalized.paths)
            .any(|text| crate::redaction::contains_sensitive_text(text)),
        "sensitive rule"
    );
    let value = nextjson::to_value(&normalized).map_err(anyhow::Error::msg)?;
    ensure!(
        crate::json::encoded_len(&value).map_err(anyhow::Error::msg)? <= MAX_RULE_FILE,
        "rule exceeds its size limit"
    );
    Ok(value)
}

impl library::Schema for Rules {
    fn section(&self) -> &'static str {
        "rules"
    }
    fn limit(&self) -> usize {
        MAX_STORE
    }
    fn valid_name(&self, name: &str) -> bool {
        validate_name(name).is_ok()
    }

    fn decode(&self, row: &Value) -> Result<(Value, bool)> {
        ensure!(
            crate::json::encoded_len(row).map_err(anyhow::Error::msg)? <= MAX_RULE_FILE,
            "remote rule exceeds its size limit"
        );
        let fields = row.as_object().context("invalid rule")?;
        ensure!(
            fields
                .keys()
                .all(|k| matches!(k, "name" | "body" | "paths" | "agents")),
            "unsupported rule fields"
        );
        let mut fields = fields.clone();
        let assigned = fields
            .insert("agents".into(), json!([]))
            .is_some_and(|v| !v.is_null() && !v.as_array().is_some_and(Vec::is_empty));
        if !fields.contains_key("paths") {
            fields.insert("paths".into(), json!([]));
        }
        let rule = nextjson::from_value(Value::Object(fields)).map_err(anyhow::Error::msg)?;
        Ok((portable(rule)?, assigned))
    }

    fn encode(&self, _: &str, definition: Value) -> Value {
        definition
    }

    fn label(&self, definition: &Value) -> Vec<String> {
        let size = definition["body"].as_str().expect("validated rule").len();
        let digest = hex::encode(Sha256::digest(definition.to_string()));
        let mut lines = vec![format!("{size} B · {}", &digest[..12])];
        lines.extend(
            definition["paths"]
                .as_array()
                .expect("validated paths")
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned),
        );
        lines
    }
}

pub(crate) fn merge(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let mut bundle = transfer.bundle()?;
    let folder = root.join("rules");
    let path = folder.join("library.json");
    let lock = || lock_library_while(&folder, transfer.active);
    let mut store = {
        let _guard = lock()?;
        Store::load(&path)?
    };
    let original = Sha256::digest(store.contents()?);
    let mut local = library::Local::default();
    for (id, rule) in &store.rules {
        ensure!(*id == rule.name, "inconsistent rule name");
        if !rule.agents.is_empty() {
            local.protected.insert(id.clone());
        }
        if let Ok(definition) = portable(rule.clone()) {
            local.entries.insert(id.clone(), definition);
        } else {
            local.skipped.insert(id.clone());
        }
    }
    local.protected.extend(
        store
            .applied
            .iter()
            .map(|p| p.target.name.clone())
            .chain(store.pending.iter().map(|p| p.target.name.clone())),
    );
    let mut plan = library::prepare(
        &Rules,
        transfer,
        &mut bundle,
        &original,
        &mut store.sync_baselines,
        local,
    )?;
    for (id, value) in plan.downloads.drain(..) {
        if let Some(value) = value {
            store
                .rules
                .insert(id, nextjson::from_value(value).map_err(anyhow::Error::msg)?);
        } else {
            store.rules.remove(&id);
        }
    }
    plan.publish(
        transfer,
        bundle,
        &path,
        move || store.contents(),
        || {
            let guard = lock()?;
            ensure!(
                Sha256::digest(Store::load(&path)?.contents()?) == original,
                "local rules changed during sync"
            );
            Ok(guard)
        },
    )
}
