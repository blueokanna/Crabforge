//! Exchange user definitions without publishing files or changing assignments.
use super::{Entry, Kind, MAX_DOCUMENT, MAX_LIBRARY, Store, native, validate_name};
use crate::{
    backup_sync::{Transfer, library},
    config,
    gateway::PrivateRoutes,
    native_settings,
};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

struct Resources<'a> {
    kind: Kind,
    private: PrivateRoutes<'a>,
}

impl Resources<'_> {
    fn portable(&self, mut entry: Entry) -> Result<Value> {
        entry.agents.clear();
        entry.validate(self.kind, native::user_agents(self.kind))?;
        if let Some(model) = entry.model.as_deref() {
            let route = model
                .strip_prefix("crabforge/")
                .or_else(|| model.strip_prefix("magpie/"))
                .unwrap_or(model);
            ensure!(
                !self.private.contains(model) && !self.private.contains(route),
                "personal model"
            );
        }
        ensure!(
            ![&entry.name, &entry.description, &entry.prompt]
                .into_iter()
                .chain(entry.model.iter())
                .chain(&entry.skills)
                .chain(&entry.mcp)
                .any(|s| crate::redaction::contains_sensitive_text(s)),
            "sensitive resource"
        );
        // Keep optional fields absent in a Magpie command. Capture the
        // assignment list explicitly so a new definition starts unassigned.
        let mut value = nextjson::to_value(&entry).map_err(anyhow::Error::msg)?;
        value.as_object_mut().unwrap().retain(|key, v| {
            !v.is_null() && (key == "agents" || !v.as_array().is_some_and(Vec::is_empty))
        });
        Ok(value)
    }
}

impl library::Schema for Resources<'_> {
    fn section(&self) -> &'static str {
        self.kind.folder()
    }
    fn limit(&self) -> usize {
        MAX_LIBRARY
    }
    fn valid_name(&self, name: &str) -> bool {
        validate_name(self.kind, name).is_ok()
    }

    fn decode(&self, row: &Value) -> Result<(Value, bool)> {
        ensure!(
            crate::json::encoded_len(row).map_err(anyhow::Error::msg)? <= MAX_DOCUMENT,
            "resource too large"
        );
        let fields = row.as_object().context("invalid resource")?;
        // A plugin, source receipt or tool restriction cannot be represented
        // by a plain prompt. Leave the whole record in the originating library.
        ensure!(
            fields.keys().all(
                |key| matches!(key, "name" | "description" | "prompt" | "agents")
                    || self.kind == Kind::Subagent
                        && matches!(key, "model" | "effort" | "mcp" | "skills")
            ),
            "unsupported resource"
        );
        let mut fields = fields.clone();
        let agents = fields.insert("agents".into(), json!([]));
        let assigned =
            agents.is_some_and(|a| !a.is_null() && !a.as_array().is_some_and(Vec::is_empty));
        let entry = nextjson::from_value(Value::Object(fields)).map_err(anyhow::Error::msg)?;
        Ok((self.portable(entry)?, assigned))
    }

    fn encode(&self, _: &str, definition: Value) -> Value {
        definition
    }

    fn label(&self, definition: &Value) -> Vec<String> {
        let bytes = definition["prompt"].as_str().unwrap_or_default().len();
        let hash = hex::encode(Sha256::digest(definition.to_string()));
        let mut lines = vec![format!("{bytes} B · {}", &hash[..12])];
        if let Some(model) = definition.get("model").and_then(Value::as_str) {
            lines.push(model.to_owned());
        }
        lines
    }
}

pub(crate) fn merge(root: &Path, transfer: &Transfer<'_>, kind: Kind) -> Result<Value> {
    let mut bundle = transfer.bundle()?;
    let file = root.join(kind.folder()).join("library.json");
    let lock = || -> Result<_> {
        Ok((
            native_settings::lock_while(root, transfer.active)?,
            config::settings_lock_while(root, transfer.active)?,
        ))
    };
    let (mut store, cfg) = {
        let _guards = lock()?;
        (Store::load(&file)?, config::load(root)?)
    };
    let digest = |store: &Store, cfg: &config::Config| -> Result<_> {
        Ok(Sha256::new()
            .chain_update(Sha256::digest(store.contents()?))
            .chain_update(Sha256::digest(cfg.to_json()?))
            .finalize())
    };
    let original = digest(&store, &cfg)?;
    let groups = cfg.resolved_groups();
    let resources = Resources {
        kind,
        private: PrivateRoutes::new(&cfg, &groups),
    };
    let mut local = library::Local::default();
    for (id, entry) in &store.entries {
        ensure!(*id == entry.name, "inconsistent resource name");
        if !entry.agents.is_empty() {
            local.protected.insert(id.clone());
        }
        match resources.portable(entry.clone()) {
            Ok(value) => {
                local.entries.insert(id.clone(), value);
            }
            Err(_) => {
                local.skipped.insert(id.clone());
            }
        }
    }
    local.protected.extend(
        store
            .applied
            .values()
            .map(|p| &p.target.name)
            .chain(store.pending.iter().map(|p| &p.target.name))
            .chain(store.imported.keys())
            .chain(store.projects.values().flat_map(|p| p.assigned_names()))
            .cloned(),
    );
    let mut plan = library::prepare(
        &resources,
        transfer,
        &mut bundle,
        &original,
        &mut store.sync_baselines,
        local,
    )?;
    for (name, value) in plan.downloads.drain(..) {
        if let Some(value) = value {
            let entry = nextjson::from_value(value).map_err(anyhow::Error::msg)?;
            store.entries.insert(name, entry);
        } else {
            store.entries.remove(&name);
        }
    }
    plan.publish(
        transfer,
        bundle,
        &file,
        move || store.contents(),
        || {
            let guards = lock()?;
            ensure!(
                digest(&Store::load(&file)?, &config::load(root)?)? == original,
                "local resources changed during sync"
            );
            Ok(guards)
        },
    )
}
