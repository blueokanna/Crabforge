//! Antigravity 2.30 moved its desktop settings without migrating 2.29's file.
//! Stage both versions together and leave the API key to the process environment.
use super::{
    Catalog, Client, Edit, catalog_digest, gateway_root, json_object, jsonc, native_settings,
};
use crate::{
    config::Config,
    gateway::antigravity_catalog::{Item, menu},
};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

// The native catalog excludes disabled and delisted routes. Their exact
// qualified names still take priority over a synthesized effort suffix.
pub(super) fn reserved(config: &Config, catalog: &Catalog, id: &str) -> bool {
    catalog.contains_key(id)
        || config.renamed_model(id).is_some()
        || config.providers.iter().any(|p| {
            (p.delisted(id) || config.disabled_providers.contains(&p.id))
                && p.models.iter().chain(p.variant_ids()).any(|m| m == id)
        })
        || id.split_once('/').is_some_and(|(provider, model)| {
            if provider == "group" {
                return config.disabled_groups.contains(model);
            }
            config.providers.iter().any(|p| {
                p.id == provider
                    && (p.delisted(model) || config.disabled_providers.contains(provider))
                    && p.models.iter().chain(p.variant_ids()).any(|m| m == model)
            })
        })
}

pub(super) fn managed(value: &Value) -> Value {
    json!({"gateway":value.get("gateway"), "list":value.pointer("/models/list"),
        "source":value.pointer("/models/listSource")})
}

fn stage(data: &Path, file: PathBuf, gateway: &Value, models: &Value) -> Result<[Edit; 2]> {
    let before = native_settings::read(&file)?;
    let source = before.as_deref().unwrap_or("{}\n");
    let initial = json_object(source)?;
    let id = hex::encode(Sha256::digest(file.as_os_str().as_encoded_bytes()));
    let receipt = native_settings::path(&data.join(format!("antigravity-catalog-{id}.sha256")))?;
    let previous = native_settings::read(&receipt)?;
    let existing = managed(&initial);
    let empty = existing.as_object().unwrap().values().all(Value::is_null);
    ensure!(
        empty || previous.as_deref() == Some(catalog_digest(&existing).as_str()),
        "Antigravity gateway or model list is not managed by Crabforge or was edited in {}",
        file.display()
    );
    let mut updated = initial.clone();
    let root = updated
        .as_object_mut()
        .context("expected an Antigravity settings object")?;
    root.insert("gateway".into(), gateway.clone());
    if !root.contains_key("models") {
        root.insert("models".into(), json!({}));
    }
    let fields = root
        .get_mut("models")
        .and_then(Value::as_object_mut)
        .context("expected an Antigravity models object")?;
    for key in ["list", "listSource", "defaultModelId"] {
        if let Some(value) = models.get(key) {
            fields.insert(key.into(), value.clone());
        } else if key != "defaultModelId" {
            fields.remove(key);
        }
    }
    let digest = catalog_digest(&managed(&updated));
    Ok([
        Edit {
            file,
            updated: jsonc::sync_document(source, &initial, &updated)?,
            before,
        },
        Edit {
            file: receipt,
            before: previous,
            updated: digest,
        },
    ])
}

pub(super) fn start_model(
    config: &Config,
    catalog: &Catalog,
    id: &str,
    requested: Option<&str>,
) -> Result<String> {
    let info = catalog
        .get(id)
        .filter(|p| p.text)
        .context("unknown Antigravity model")?;
    let list = menu(
        std::iter::once(Item {
            id,
            label: id,
            info: info.for_agent(config, "antigravity", id),
        }),
        Some(id),
        |key| reserved(config, catalog, key),
    );
    let start = choose_start(&list, id, requested)?;
    ensure!(
        requested.is_none_or(|want| start == format!("{id}:{want}")),
        "effort unavailable"
    );
    Ok(start)
}

fn choose_start(
    list: &[crate::gateway::antigravity_catalog::Entry],
    id: &str,
    requested: Option<&str>,
) -> Result<String> {
    if list.iter().any(|e| e.model_id == id) {
        return Ok(id.to_owned());
    }
    let mut levels = list
        .iter()
        .filter_map(|e| e.model_id.strip_prefix(id)?.strip_prefix(':'));
    let picked = requested
        .and_then(|want| crate::config::effort::fitted(want, levels.clone()))
        .or_else(|| levels.clone().find(|&l| l == "medium"))
        .or_else(|| levels.next())
        .context("missing Antigravity start model")?;
    Ok(format!("{id}:{picked}"))
}

pub(super) fn prepare(
    data: &Path,
    config: &Config,
    catalog: &Catalog,
    selected: Option<&str>,
    requested: Option<&str>,
    file: Option<&Path>,
    profile: Option<&[String]>,
) -> Result<(PathBuf, Vec<Edit>)> {
    let root = gateway_root(config.listen, "antigravity");
    let gateway = json!({"enabled":true,"url":root,"wireProtocol":"openai"});
    let mut settings = json!({});
    let fields = settings.as_object_mut().unwrap();
    let single = selected.map(str::to_owned).into_iter().collect::<Vec<_>>();
    let ids = profile.unwrap_or(&single);
    let items =
        ids.iter()
            .map(|id| {
                let info = catalog.get(id).filter(|p| p.text).with_context(|| {
                    format!("Antigravity requires a conversational model: {id}")
                })?;
                let label = id
                    .strip_prefix("group/")
                    .and_then(|name| config.group_labels.get(name))
                    .unwrap_or(id);
                Ok(Item {
                    id,
                    label,
                    info: info.for_agent(config, "antigravity", id),
                })
            })
            .collect::<Result<Vec<_>>>()?;
    let list = menu(items.into_iter(), selected, |key| {
        reserved(config, catalog, key)
    });
    if let Some(id) = selected {
        // A bare menu item wins over a real model named e.g. `id:medium`.
        let start = choose_start(&list, id, requested)?;
        fields.insert("defaultModelId".into(), start.into());
    }
    if profile.is_some() || selected.is_some_and(|id| config.is_variant_id(id)) {
        // Saved profiles pin a subset. A remote list would expose the full catalog.
        fields.insert("list".into(), json!(list));
    } else {
        let mut url = url::Url::parse(&format!("{root}/v1/models?format=antigravity"))?;
        if let Some(id) = selected {
            url.query_pairs_mut().append_pair("start", id);
        }
        fields.insert("listSource".into(), url.as_str().into());
    }
    let primary = match file {
        Some(path) => path.to_owned(),
        None => Client::Antigravity.default_path(data)?,
    };
    let mut targets = vec![native_settings::path(&primary)?];
    if file.is_none() {
        let home = primary
            .ancestors()
            .nth(3)
            .context("missing Antigravity home")?;
        targets.push(native_settings::path(
            &home.join(".antigravity/settings.json"),
        )?);
    }
    let path = native_settings::conventional_path(&targets[0]);
    let mut edits = Vec::new();
    for target in targets {
        edits.extend(stage(data, target, &gateway, &settings)?);
    }
    Ok((path, edits))
}
