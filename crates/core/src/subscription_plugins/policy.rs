use super::{Manifest, config, manifest_path};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, Value, json};
use std::path::Path;

string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SessionPolicy {
        Off => "off",
        Prefer => "prefer",
        Auto => "auto",
        Session => "session",
        Strict => "strict",
    }
}

#[derive(Default, NsonDeserialize)]
#[njson(default, deny_unknown_fields)]
pub struct AccountChanges {
    pub enabled: Option<bool>,
    pub first: bool,
    pub max_used_percent: Option<u8>,
    pub window_caps: Option<std::collections::BTreeMap<String, Option<u8>>>,
    pub excluded_models: Option<Vec<String>>,
    pub session_policy: Option<String>,
    pub routing: Option<String>,
}

/// Edit routing metadata only. Command lines and profile locations stay private to the registry.
pub fn update_account(root: &Path, plugin: &str, id: &str, changes: AccountChanges) -> Result<()> {
    let _guard = config::settings_lock(root)?;
    update_account_locked(root, plugin, id, changes)
}

pub(crate) fn update_account_locked(
    root: &Path,
    plugin: &str,
    id: &str,
    changes: AccountChanges,
) -> Result<()> {
    let path = manifest_path(root, plugin)?;
    let before = config::read_limited(&path, config::MAX_CONFIG)?;
    let manifest = Manifest::parse(&before)?;
    let index = manifest
        .accounts
        .iter()
        .position(|a| a.id == id)
        .context("subscription account not found")?;
    let mut value: Value = nextjson::from_slice(&before).map_err(anyhow::Error::msg)?;
    let fields = value.as_object_mut().context("expected manifest object")?;
    if let Some(policy) = changes.session_policy {
        ensure!(
            SessionPolicy::from_wire(&policy).is_some(),
            "unknown session policy"
        );
        fields.insert("session_policy".into(), json!(policy));
    }
    if let Some(routing) = changes.routing {
        if routing == "default" {
            fields.remove("routing");
        } else {
            let mode = routing
                .parse::<config::GroupStrategy>()
                .ok()
                .filter(|mode| mode.builtin().is_none_or(|m| m.accounts() == Some(m)))
                .context("unknown account routing strategy")?;
            fields.insert("routing".into(), json!(mode));
        }
    }
    let accounts = fields
        .get_mut("accounts")
        .and_then(Value::as_array_mut)
        .context("missing account list")?;
    let account = accounts[index].as_object_mut().context("invalid account")?;
    if let Some(enabled) = changes.enabled {
        account.insert("disabled".into(), json!(!enabled));
    }
    if let Some(cap) = changes.max_used_percent {
        account.insert("max_used_percent".into(), json!(cap));
    }
    if let Some(edits) = changes.window_caps {
        let mut caps = manifest.accounts[index].window_caps.clone();
        for (id, percent) in edits {
            ensure!(super::valid_window_id(&id), "invalid quota window ID");
            if let Some(n) = percent {
                caps.insert(id, n);
            } else {
                caps.remove(&id);
            }
        }
        if caps.is_empty() {
            account.remove("window_caps");
        } else {
            account.insert("window_caps".into(), json!(caps));
        }
    }
    if let Some(models) = changes.excluded_models {
        account.insert("excluded_models".into(), json!(models));
    }
    if changes.first {
        accounts[..=index].rotate_right(1);
    }
    let bytes = nextjson::to_vec(&value).map_err(anyhow::Error::msg)?;
    ensure!(
        bytes.len() <= config::MAX_CONFIG,
        "plugin manifest exceeds 1 MiB"
    );
    Manifest::parse(&bytes)?;
    ensure!(
        before == config::read_limited(&path, config::MAX_CONFIG)?,
        "plugin settings changed, reload before continuing"
    );
    config::replace_contents(&path, &bytes, None)
}
