//! Exchange reusable definitions only. Downloads are disabled until a local
//! editor enables them. No project publication or transport runs during sync.
use super::{Config, MAX_LIBRARY, Server, Store, lock_library_while, name, oauth};
use crate::backup_sync::{Transfer, library};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

const ALIASES: [(&str, &str); 3] = [
    ("disabled_tools", "disabledTools"),
    ("idle_timeout", "idleTimeout"),
    ("keep_alive", "keepAlive"),
];

// Canonical field order comes from Config. Magpie uses camelCase here.
fn portable(config: &Config) -> Result<Value> {
    config.validate()?;
    ensure!(config.portable(), "device-local MCP transport");
    let mut value = nextjson::to_value(config).map_err(anyhow::Error::msg)?;
    let fields = value.as_object_mut().context("invalid MCP definition")?;
    fields.remove("hidden");
    for (local, remote) in ALIASES {
        if let Some(v) = fields.remove(local) {
            fields.insert(remote.into(), v);
        }
    }
    fields.retain(|_, value| !value.is_null());
    Ok(value)
}

struct Servers;

impl library::Schema for Servers {
    fn section(&self) -> &'static str {
        "mcp"
    }
    fn limit(&self) -> usize {
        MAX_LIBRARY
    }
    fn valid_name(&self, id: &str) -> bool {
        name(id).is_ok()
    }

    fn decode(&self, row: &Value) -> Result<(Value, bool)> {
        ensure!(
            crate::json::encoded_len(row).map_err(anyhow::Error::msg)? <= super::super::MAX_SERVER,
            "remote MCP definition exceeds its size limit"
        );
        for (local, remote) in ALIASES {
            ensure!(
                row.get(local).is_none() || row.get(remote).is_none(),
                "ambiguous MCP definition"
            );
        }
        let mut fields = row.as_object().context("invalid MCP definition")?.clone();
        let protected = row.get("hidden").and_then(Value::as_bool) != Some(true)
            || row.get("note").is_some()
            || row
                .get("agents")
                .is_some_and(|v| !v.as_array().is_some_and(Vec::is_empty));
        for field in ["name", "agents", "note"] {
            fields.remove(field);
        }
        let config: Config = nextjson::from_value(Value::Object(fields))
            .map_err(|_| anyhow::anyhow!("unsupported MCP definition"))?;
        Ok((portable(&config)?, protected))
    }

    fn encode(&self, id: &str, mut row: Value) -> Value {
        let fields = row.as_object_mut().expect("validated definition");
        fields.insert("name".into(), json!(id));
        fields.insert("hidden".into(), json!(true));
        row
    }

    fn label(&self, value: &Value) -> Vec<String> {
        let transport = value
            .get("transport")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let endpoint = value
            .get("url")
            .and_then(Value::as_str)
            .and_then(|s| url::Url::parse(s).ok())
            .map(|url| url.origin().ascii_serialization())
            .or_else(|| {
                Path::new(value.get("command")?.as_str()?)
                    .file_name()?
                    .to_str()
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        // Exclude arguments, headers and the path of a capability URL.
        let digest = hex::encode(Sha256::digest(value.to_string()));
        vec![format!("{transport} · {endpoint} · {}", &digest[..12])]
    }
}

pub(crate) fn merge(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let mut bundle = transfer.bundle()?;
    let dir = root.join("project-mcp");
    let path = dir.join("library.json");
    let mut store = {
        let _lock = lock_library_while(&dir, transfer.active)?;
        Store::load(&path)?
    };
    let original = Sha256::digest(store.contents()?);
    let mut local = library::Local::default();
    for (id, server) in &store.servers {
        name(id)?;
        if server.oauth.is_some() {
            local.skipped.insert(id.clone());
            continue;
        }
        if !server.config.hidden || !server.assignments.is_empty() {
            local.protected.insert(id.clone());
        }
        if let Ok(value) = portable(&server.config)
            && crate::json::encoded_len(&value).map_err(anyhow::Error::msg)?
                + id.len()
                + br#","name":"","hidden":true"#.len()
                <= super::super::MAX_SERVER
        {
            local.entries.insert(id.clone(), value);
        } else {
            local.skipped.insert(id.clone());
        }
    }
    local.protected.extend(
        store
            .applied
            .iter()
            .map(|p| p.name.clone())
            .chain(store.pending.iter().map(|p| p.name.clone())),
    );
    let mut plan = library::prepare(
        &Servers,
        transfer,
        &mut bundle,
        &original,
        &mut store.sync_baselines,
        local,
    )?;
    for (id, value) in plan.downloads.drain(..) {
        if let Some(value) = value {
            let mut config: Config = nextjson::from_value(value).map_err(anyhow::Error::msg)?;
            config.hidden = true;
            store.servers.insert(
                id,
                Server {
                    config,
                    assignments: Default::default(),
                    oauth: None,
                    instance: oauth::random()?,
                },
            );
        } else {
            store.servers.remove(&id);
        }
    }
    plan.publish(
        transfer,
        bundle,
        &path,
        move || store.contents(),
        || {
            let guard = lock_library_while(&dir, transfer.active)?;
            ensure!(
                Sha256::digest(Store::load(&path)?.contents()?) == original,
                "local MCP library changed during sync"
            );
            Ok(guard)
        },
    )
}
