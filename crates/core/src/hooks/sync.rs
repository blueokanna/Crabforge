//! Merge saved command hooks without invoking a shell or publishing native files.
use super::{Hook, MAX_ENTRY, MAX_LIBRARY, Store};
use crate::{
    backup_sync::{Transfer, library},
    config, native_settings,
    redaction::credentials,
};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

struct Hooks;

fn portable(mut hook: Hook) -> Result<Value> {
    hook.agents.clear();
    hook.validate()?;
    for field in [&hook.command, &hook.description, &hook.matcher] {
        ensure!(!credentials::command(field), "sensitive hook definition");
    }
    let value = nextjson::to_value(&hook).map_err(anyhow::Error::msg)?;
    ensure!(
        crate::json::encoded_len(&value).map_err(anyhow::Error::msg)? <= MAX_ENTRY,
        "hook exceeds its size limit"
    );
    Ok(value)
}

impl library::Schema for Hooks {
    fn section(&self) -> &'static str {
        "hooks"
    }
    fn limit(&self) -> usize {
        MAX_LIBRARY
    }
    fn valid_name(&self, name: &str) -> bool {
        Hook::valid_name(name)
    }

    fn decode(&mut self, row: &Value) -> Result<(Value, bool)> {
        ensure!(
            crate::json::encoded_len(row).map_err(anyhow::Error::msg)? <= MAX_ENTRY,
            "remote hook exceeds its size limit"
        );
        let fields = row.as_object().context("invalid hook")?;
        ensure!(
            fields.keys().all(|key| matches!(
                key,
                "name" | "event" | "description" | "matcher" | "command" | "timeout" | "agents"
            )),
            "unsupported hook fields"
        );
        let mut fields = fields.clone();
        let assigned = library::assigned(row)?;
        fields.insert("agents".into(), json!([]));
        let hook: Hook = nextjson::from_value(Value::Object(fields)).map_err(anyhow::Error::msg)?;
        ensure!(
            row.get("timeout")
                .is_none_or(|v| v.as_f64() == Some(f64::from(hook.timeout))),
            "invalid hook timeout"
        );
        Ok((portable(hook)?, assigned))
    }

    fn encode(&self, _: &str, definition: Value) -> Value {
        definition
    }

    fn label(&self, definition: &Value) -> Vec<String> {
        let event = definition["event"].as_str().expect("validated hook");
        let digest = hex::encode(Sha256::digest(definition.to_string()));
        vec![format!("{event} · {}", &digest[..12])]
    }
}

pub(crate) fn merge(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let mut bundle = transfer.bundle()?;
    let path = config::private_subdirectories(root, &["hooks"])?.join("library.json");
    let lock = || native_settings::lock_while(root, transfer.active);
    let mut store = {
        let _guard = lock()?;
        Store::load(&path)?
    };
    let original = Sha256::digest(store.contents()?);
    let mut local = library::Local::default();
    for (name, hook) in &store.hooks {
        ensure!(name == &hook.name, "inconsistent hook name");
        if !hook.agents.is_empty() {
            local.protected.insert(name.clone());
        }
        if let Ok(value) = portable(hook.clone()) {
            local.entries.insert(name.clone(), value);
        } else {
            local.skipped.insert(name.clone());
        }
    }
    // A project can use a hook with no global assignments. A receipt can
    // also outlive removal of its definition after a native file conflict.
    for project in store.projects.values() {
        local.protected.extend(project.hooks.keys().cloned());
    }
    for publication in store
        .publications
        .iter()
        .chain(store.pending.iter().map(|p| &p.publication))
    {
        local.protected.extend(
            publication
                .entries
                .iter()
                .map(|(id, entry)| entry.name.as_ref().unwrap_or(id).clone()),
        );
    }
    let mut plan = library::prepare(
        &mut Hooks,
        transfer,
        &mut bundle,
        &original,
        &mut store.sync_baselines,
        local,
    )?;
    for (name, value) in plan.downloads.drain(..) {
        if let Some(value) = value {
            store.hooks.insert(
                name,
                nextjson::from_value(value).map_err(anyhow::Error::msg)?,
            );
        } else {
            store.hooks.remove(&name);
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
                "local hooks changed during sync"
            );
            Ok(guard)
        },
    )
}
