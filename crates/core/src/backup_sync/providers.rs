//! Share the API catalog a client can select from. A provider's identity
//! includes every endpoint. Never retarget a local or remote credential.
use super::{Transfer, named};
use crate::{
    config::{self, Config, Provider},
    upstream::ForwardClient,
};
use anyhow::{Context, Result, bail, ensure};
use nextjson::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use url::Url;

type Catalogs = BTreeMap<String, Value>;
const ENDPOINTS: [&str; 5] = ["chat", "responses", "anthropic", "gemini", "modelsURL"];
const COMMON: [&str; 3] = ["models", "contexts", "catalog"];
const EXTENSIONS: [&str; 2] = ["outputs", "modelReasoningLevels"];

fn fields(legacy: bool) -> impl Iterator<Item = &'static str> {
    COMMON
        .into_iter()
        .chain(EXTENSIONS.into_iter().filter(move |_| !legacy))
}

fn portable_text(text: &str) -> bool {
    let Ok(decoded) = percent_encoding::percent_decode_str(text).decode_utf8() else {
        return false;
    };
    !decoded.contains(['?', '#', '\\'])
        && !decoded.chars().any(char::is_control)
        && !crate::redaction::contains_sensitive_text(&decoded)
        && !crate::redaction::contains_sensitive_text(text)
}

fn portable_url(text: &str) -> bool {
    let Ok(url) = config::catalog_url(text) else {
        return false;
    };
    url.scheme() == "https"
        && url.query().is_none()
        && ForwardClient::public_host(&url)
        && portable_text(text)
}

// Build a new object using an explicit field list. Even the variable name
// or on-disk reference used to locate a credential belongs to one device.
fn project(p: &Provider, legacy: bool) -> Option<Value> {
    let e = &p.endpoints;
    if matches!(p.id.as_str(), "auto" | "group")
        || p.subscription().is_some()
        || p.web_site.is_some()
        || p.subscription_plugin.is_some()
        || p.offline_gguf.is_some()
        || p.remote_gateway
        || e.vertex.is_some()
        || !e.decisions.is_empty()
        || !e.systemone.is_empty()
        || p.models.is_empty()
        || !p.model_ids.is_empty()
        || !p.former_models.is_empty()
        || !p.upstream_names.is_empty()
        || !p.model_variants.is_empty()
        || p.models.iter().any(|m| p.delisted(m))
        || !portable_text(&p.id)
        || !portable_text(&p.catalog)
        || p.models
            .iter()
            .chain(p.contexts.keys())
            .any(|id| !portable_text(id))
        || !legacy
            && p.outputs
                .keys()
                .chain(p.model_reasoning_levels.keys())
                .any(|id| !portable_text(id))
    {
        return None;
    }
    let mut row = Map::new();
    row.insert("id".into(), json!(p.id));
    for (key, url) in ENDPOINTS.into_iter().zip([
        &e.chat,
        &e.responses,
        &e.anthropic,
        &e.gemini,
        &e.models_url,
    ]) {
        if !url.is_empty() {
            if !portable_url(url) {
                return None;
            }
            row.insert(key.into(), json!(url));
        }
    }
    if !e.auth_header.is_default() {
        row.insert("authHeader".into(), json!(e.auth_header));
    }
    row.insert("models".into(), json!(p.models));
    if !p.catalog.is_empty() {
        row.insert("catalog".into(), json!(p.catalog));
    }
    if !p.contexts.is_empty() {
        row.insert("contexts".into(), json!(p.contexts));
    }
    if !legacy {
        if !p.outputs.is_empty() {
            row.insert("outputs".into(), json!(p.outputs));
        }
        if !p.model_reasoning_levels.is_empty() {
            row.insert(
                "modelReasoningLevels".into(),
                json!(p.model_reasoning_levels),
            );
        }
    }
    Some(Value::Object(row))
}

fn incoming(row: &Value, legacy: bool) -> Option<Value> {
    // Preserve Magpie-specific fields in the source. Never import a login,
    // a credential, a local-only record or a different kind of transport.
    let mut projection = Map::new();
    let mut remaining = config::MAX_CONFIG;
    for (key, value) in row.as_object()?.iter() {
        match key {
            _ if matches!(key, "id" | "authHeader")
                || ENDPOINTS.contains(&key)
                || fields(legacy).any(|field| field == key) =>
            {
                // Bound cloned fields before building the typed decoder's token stream.
                remaining = remaining.checked_sub(crate::json::encoded_len(value).ok()?)?;
                projection.insert(key.to_owned(), value.clone());
            }
            "name" | "key" | "keyName" | "keys" | "icon" | "iconFrom" | "website" | "keysUrl"
            | "off" | "offUntil" | "family" | "note" | "was" | "gave" | "geminiFilled"
            | "baseAPI" | "refreshEvery" | "autoInclude" | "patience" | "fallback"
            | "maxConcurrency" | "maxAccounts" | "maxSessions" | "maxRPM" | "queueLimit"
            | "queueWait" | "noStandIn" | "searches" | "nativeFetch" | "countFree" => {}
            "preset" if !matches!(value.as_str(), Some("remote-gateway" | "remote-magpie")) => {}
            _ if value.is_null()
                || value.as_bool() == Some(false)
                || value.as_str() == Some("") => {}
            _ => return None,
        }
    }
    let p = config::provider_catalog(Value::Object(projection)).ok()?;
    let cfg = Config {
        providers: vec![p],
        ..Default::default()
    };
    cfg.validate().ok()?;
    project(&cfg.providers[0], legacy)
}

fn same_service(a: &Value, b: &Value) -> bool {
    ENDPOINTS
        .into_iter()
        .chain(["authHeader"])
        .all(|key| a.get(key) == b.get(key))
}

fn changes(before: &Catalogs, after: &Catalogs) -> Vec<Value> {
    fn describe(row: Option<&Value>) -> Option<Vec<String>> {
        let row = row?;
        let mut lines = Vec::new();
        for key in ENDPOINTS {
            if let Some(url) = row
                .get(key)
                .and_then(Value::as_str)
                .and_then(|text| Url::parse(text).ok())
            {
                lines.push(format!("{key} · {}", url.origin().ascii_serialization()));
            }
        }
        let models = row.get("models")?.as_array()?;
        let hash = hex::encode(Sha256::digest(row.to_string()));
        lines.push(format!("{} · {}", models.len(), &hash[..12]));
        lines.extend(
            models
                .iter()
                .take(16)
                .filter_map(Value::as_str)
                .map(str::to_owned),
        );
        if models.len() > 16 {
            lines.push(format!("… +{}", models.len() - 16));
        }
        Some(lines)
    }
    named::changed(before, after)
        .into_iter()
        .map(|id| {
            json!({"name":id,"before":describe(before.get(id)),"after":describe(after.get(id))})
        })
        .collect()
}

fn apply_catalogs(
    cfg: &Config,
    merged: &Catalogs,
    download: &BTreeSet<&String>,
    legacy: bool,
) -> Result<Config> {
    let mut next = cfg.clone();
    let mut additions = download.clone();
    for p in &mut next.providers {
        if !additions.remove(&p.id) {
            continue;
        }
        let catalog = config::provider_catalog(merged[&p.id].clone())?;
        ensure!(
            p.endpoints == catalog.endpoints,
            "provider endpoints changed"
        );
        p.models = catalog.models;
        p.catalog = catalog.catalog;
        p.contexts = catalog.contexts;
        if !legacy {
            p.outputs = catalog.outputs;
            p.model_reasoning_levels = catalog.model_reasoning_levels;
        }
    }
    for id in additions {
        let provider = config::provider_catalog(merged[id].clone())?;
        next.disabled_providers.insert(id.clone());
        next.providers.push(provider);
    }
    crate::catalog::on_save(cfg, &mut next)?;
    next.refresh_templates()?;
    next.validate()?;
    Ok(next)
}

pub(super) fn sync(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let mut bundle = transfer.bundle()?;
    let legacy = bundle.format == format!("{}-backup", config::LEGACY_FORMAT_PREFIX);
    let path = root.join(format!("providers-sync-{}.json", transfer.identity));
    let lock = || config::settings_lock_while(root, transfer.active);
    let (cfg, base) = {
        let _guard = lock()?;
        let base = named::baseline(&path, config::MAX_CONFIG)?;
        ensure!(
            base.is_empty() || root.join("settings.json").try_exists()?,
            "local settings disappeared"
        );
        (config::load(root)?, base)
    };
    let mut rows = match bundle.sections.remove("providers") {
        None | Some(Value::Null) if base.is_empty() => Vec::new(),
        Some(Value::Array(rows)) => rows,
        _ => bail!("missing or invalid remote providers"),
    };
    let mut local = Catalogs::new();
    let mut remote = Catalogs::new();
    let mut skipped = BTreeSet::new();
    let mut positions = BTreeMap::new();
    let scheduled = transfer.active.is_some() && transfer.revision.is_none();
    for p in &cfg.providers {
        if let Some(row) = project(p, legacy)
            && (!scheduled || base.contains_key(&p.id))
        {
            local.insert(p.id.clone(), row);
        } else {
            skipped.insert(p.id.clone());
        }
    }
    let mut remaining = config::MAX_CONFIG;
    for (index, row) in rows.iter().enumerate() {
        let id = row
            .get("id")
            .and_then(Value::as_str)
            .context("missing remote provider ID")?;
        if !config::valid_id(id) {
            continue;
        }
        ensure!(
            positions.insert(id.to_owned(), index).is_none(),
            "duplicate remote provider ID"
        );
        if let Some(aliases) = row.get("was").and_then(Value::as_array) {
            for alias in aliases.iter().filter_map(Value::as_str) {
                if local.contains_key(alias) {
                    skipped.insert(alias.to_owned());
                }
            }
        }
        if cfg.former_providers.contains_key(id) || skipped.contains(id) {
            skipped.insert(id.to_owned());
            continue;
        }
        let Some(value) = incoming(row, legacy) else {
            skipped.insert(id.to_owned());
            continue;
        };
        remaining = remaining
            .checked_sub(crate::json::encoded_len(&value).map_err(anyhow::Error::msg)?)
            .context("provider catalogs exceed 1 MiB")?;
        if local.get(id).is_some_and(|p| !same_service(p, &value)) {
            skipped.insert(id.to_owned());
        }
        remote.insert(id.to_owned(), value);
    }
    // Removing a provider could orphan local grants, groups, keys or remote
    // references. A previously agreed name missing on one side stays local.
    for id in base.keys() {
        if local.contains_key(id) != remote.contains_key(id) {
            skipped.insert(id.clone());
        }
    }
    for id in &skipped {
        local.remove(id);
        remote.remove(id);
    }
    let merged = named::merge(&local, &remote, &base, "provider catalog")?;
    let upload = named::changed(&remote, &merged);
    let download = named::changed(&local, &merged);
    let next = if download.is_empty() {
        None
    } else {
        let next = apply_catalogs(&cfg, &merged, &download, legacy)?;
        Some((config::settings_bytes(&next)?, next))
    };
    let mut baseline = named::fingerprint(&merged)?;
    for id in &skipped {
        if let Some(previous) = base.get(id) {
            baseline.insert(id.clone(), previous.clone());
        }
    }
    let state = nextjson::to_vec(&baseline).map_err(anyhow::Error::msg)?;
    ensure!(
        state.len() <= config::MAX_CONFIG,
        "provider sync baseline exceeds 1 MiB"
    );
    let original = cfg.to_json()?;
    let digest = Sha256::new()
        .chain_update(b"crabforge/providers/v1\0")
        .chain_update(&transfer.identity)
        .chain_update(&original)
        .chain_update(nextjson::to_vec(&base).map_err(anyhow::Error::msg)?)
        .chain_update(&state);
    let revision = bundle.revision(transfer, digest);
    ensure!(
        transfer.revision.is_none_or(|r| r == revision),
        "provider catalogs changed, preview the sync again"
    );
    let skipped: Vec<_> = skipped
        .iter()
        .map(|id| crate::redaction::masked_text(id).into_owned())
        .collect();
    let report = json!({
        "revision":revision, "applied":transfer.applying(), "upload":upload,
        "download":download, "skipped":skipped,
        "localChanges":changes(&local,&merged), "remoteChanges":changes(&remote,&merged)
    });
    let check = || -> Result<_> {
        let guard = lock()?;
        ensure!(
            config::load(root)?.to_json()? == original
                && named::baseline(&path, config::MAX_CONFIG)? == base,
            "local providers changed during sync"
        );
        if let Some((_, next)) = &next {
            // A catalog merge never retires aliases. This only checks for
            // newly occupied names in existing gateway grants and groups.
            crate::gateway::keys::before_edit(root, &cfg, next)?;
        }
        transfer.check()?;
        Ok(guard)
    };
    if !transfer.applying() || !upload.is_empty() && next.is_some() {
        drop(check()?);
    }
    if !transfer.applying() {
        return Ok(report);
    }
    if !upload.is_empty() {
        for id in upload {
            let source = &merged[id];
            if let Some(&index) = positions.get(id) {
                let target = rows[index]
                    .as_object_mut()
                    .context("invalid remote provider")?;
                for key in fields(legacy) {
                    if let Some(value) = source.get(key) {
                        target.insert(key.into(), value.clone());
                    } else {
                        target.remove(key);
                    }
                }
            } else {
                let mut entry = source.clone();
                let target = entry.as_object_mut().unwrap();
                target.insert("name".into(), json!(id));
                target.insert("off".into(), json!(true));
                rows.push(entry);
            }
        }
        bundle.upload(transfer, "providers", Value::Array(rows))?;
    }
    let _guard = check()?;
    if let Some((bytes, _)) = next {
        config::replace_contents(&root.join("settings.json"), &bytes, None)?;
    }
    if baseline != base {
        config::replace_contents(&path, &state, None)?;
    }
    Ok(report)
}
