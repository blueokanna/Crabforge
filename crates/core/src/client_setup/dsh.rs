use super::{Catalog, GATEWAY_KEY_ENV, ManagedLimits, exists};
use crate::agents::yaml;
use anyhow::{Context, Result, bail, ensure};
use nextjson::{Map, Value, json};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

const ID: &str = "llm-pi-ai-crabforge";
const PLUGIN: &str = "@deepseek-ai/dsh-llm-pi-ai/provider";
const PATCH: &str = "cordis.patch.yml";
const SETTINGS: &str = "settings.yaml";
const DESKTOP_KEY: &str = "CRABFORGE_API_KEY";

pub(super) fn default_path(base: &Path) -> Result<PathBuf> {
    let desktop = base.join("profiles/desktop");
    let settings = base.join(SETTINGS);
    let mut candidates = Vec::new();
    for file in [
        base.join(PATCH),
        desktop.join(PATCH),
        base.join("profiles/web").join(PATCH),
    ] {
        if exists(&file)? {
            candidates.push(file);
        }
    }
    if !exists(&desktop.join(PATCH))?
        && exists(&desktop.join("desktop.cordis.yml"))?
        && exists(&settings)?
    {
        candidates.push(settings);
    }
    match candidates.as_slice() {
        [file] => Ok(file.clone()),
        [] => bail!(
            "open DeepSeek Harness once, then select its settings.yaml or active cordis.patch.yml"
        ),
        _ => bail!(
            "multiple DeepSeek Harness configurations found; choose the file used by the active client"
        ),
    }
}

fn field(mapping: &Map, name: &str) -> Option<String> {
    let v = mapping.get(name)?;
    v.as_str()
        .map(str::to_owned)
        .or_else(|| v.as_u64().map(|n| n.to_string()))
}

struct Models<'a> {
    ids: &'a [String],
    catalog: &'a Catalog,
    limits: &'a mut ManagedLimits,
}

impl Models<'_> {
    fn update(&mut self, entry: &mut Map, id: &str) -> bool {
        let info = self.catalog.get(id).copied().unwrap_or_default();
        let mut changed = false;
        for (name, value) in [
            ("contextWindow", info.context_window()),
            ("maxTokens", info.max_output_tokens()),
        ] {
            let n = field(entry, name).and_then(|s| s.parse::<u32>().ok());
            if entry.get(name).is_some() && n.is_none() {
                continue;
            }
            if self.limits.update(format!("{name}/{id}"), n, value) {
                if let Some(value) = value {
                    entry.insert(name.into(), i64::from(value).into());
                } else {
                    entry.remove(name);
                }
                changed = true;
            }
        }
        changed
    }

    fn new_entry(&mut self, id: &str) -> Map {
        let mut entry = Map::new();
        entry.insert("id".into(), id.into());
        self.update(&mut entry, id);
        entry
    }
}

pub(super) fn edit(
    file: &Path,
    source: &str,
    root: &str,
    ids: &[String],
    catalog: &Catalog,
    limits: &mut ManagedLimits,
) -> Result<String> {
    let models = &mut Models {
        ids,
        catalog,
        limits,
    };
    let mut doc = yaml::parse(source).context("invalid DeepSeek Harness profile")?;
    let base = format!("{root}/v1");
    let changed = match file.file_name().and_then(|name| name.to_str()) {
        Some(PATCH) => edit_patch(
            doc.as_array_mut()
                .context("expected a DeepSeek Harness profile patch list")?,
            &base,
            models,
        )?,
        Some(SETTINGS) => edit_settings(
            doc.as_object_mut()
                .context("expected a DeepSeek Harness settings map")?,
            &base,
            models,
        )?,
        _ => bail!("choose a DeepSeek Harness settings.yaml or cordis.patch.yml file"),
    };
    if !changed {
        return Ok(source.to_owned());
    }
    yaml::edit(source, &doc)
}

fn edit_patch(sequence: &mut Vec<Value>, base: &str, models: &mut Models<'_>) -> Result<bool> {
    let mut owned = None;
    for (i, entry) in sequence.iter().enumerate() {
        let Some(row) = entry.as_object() else {
            continue;
        };
        ensure!(
            field(row, "id").as_deref() != Some(ID),
            "the DeepSeek Harness profile overrides the Crabforge plugin"
        );
        let shared_provider = row.get("config").and_then(|node| {
            node.as_object()?
                .get("providers")?
                .as_object()?
                .get("crabforge")
        });
        ensure!(
            shared_provider.is_none(),
            "the DeepSeek Harness profile already defines a shared Crabforge provider"
        );
        let Some(insert) = row.get("insert") else {
            continue;
        };
        let list = insert
            .as_array()
            .context("expected a DeepSeek Harness plugin insertion list")?;
        for (j, entry) in list.iter().enumerate() {
            let Some(plugin) = entry.as_object() else {
                continue;
            };
            let config = plugin.get("config");
            let config = config.as_ref().and_then(|node| node.as_object());
            if field(plugin, "id").as_deref() != Some(ID) {
                ensure!(
                    config
                        .and_then(|config| field(config, "provider"))
                        .as_deref()
                        != Some("crabforge"),
                    "the DeepSeek Harness profile already defines a Crabforge provider"
                );
                continue;
            }
            let config =
                config.context("invalid DeepSeek Harness Crabforge plugin configuration")?;
            ensure!(
                owned.is_none()
                    && field(plugin, "name").as_deref() == Some(PLUGIN)
                    && field(config, "provider").as_deref() == Some("crabforge")
                    && field(config, "api").as_deref() == Some("openai-completions")
                    && field(config, "apiKeyEnv").as_deref() == Some(GATEWAY_KEY_ENV)
                    && config.get("apiKey").is_none(),
                "the DeepSeek Harness Crabforge provider uses custom settings or credentials"
            );
            owned = Some((i, j));
        }
    }

    if let Some((i, j)) = owned {
        return update_provider(
            sequence[i]
                .get_mut("insert")
                .and_then(Value::as_array_mut)
                .and_then(|list| list.get_mut(j))
                .and_then(|v| v.get_mut("config"))
                .and_then(Value::as_object_mut)
                .context("missing plugin configuration")?,
            base,
            models,
            GATEWAY_KEY_ENV,
        );
    }
    let mut config = provider(base, models, GATEWAY_KEY_ENV);
    config
        .as_object_mut()
        .context("invalid provider")?
        .insert("provider".into(), "crabforge".into());
    sequence.push(json!({"insert":[{"id":ID,"name":PLUGIN,"config":config}]}));
    Ok(true)
}

fn edit_settings(settings: &mut Map, base: &str, models: &mut Models<'_>) -> Result<bool> {
    let providers = yaml::section(yaml::section(settings, "llm-pi-ai")?, "providers")?;
    if let Some(existing) = providers.get_mut("crabforge") {
        return update_provider(
            existing
                .as_object_mut()
                .context("invalid DeepSeek Harness Crabforge provider")?,
            base,
            models,
            DESKTOP_KEY,
        );
    }
    providers.insert("crabforge".into(), provider(base, models, DESKTOP_KEY));
    Ok(true)
}

fn provider(base: &str, models: &mut Models<'_>, key: &str) -> Value {
    let entries = models
        .ids
        .iter()
        .map(|id| Value::Object(models.new_entry(id)))
        .collect::<Vec<_>>();
    json!({"displayName":"Crabforge","apiKeyEnv":key,"api":"openai-completions","baseURL":base,"models":entries})
}

fn update_provider(
    config: &mut Map,
    base: &str,
    models: &mut Models<'_>,
    key: &str,
) -> Result<bool> {
    let old_base = field(config, "baseURL");
    ensure!(
        field(config, "apiKeyEnv").as_deref() == Some(key)
            && field(config, "api").as_deref() == Some("openai-completions")
            && config.get("apiKey").is_none()
            && old_base.as_deref().is_some_and(|url| url == base
                || url
                    .strip_prefix("http://")
                    .and_then(|url| url.strip_suffix("/agent/dsh/v1"))
                    .is_some_and(|addr| addr.parse::<SocketAddr>().is_ok())),
        "the DeepSeek Harness Crabforge provider uses custom settings or credentials"
    );
    let old_models = config.get("models");
    let old_models = old_models
        .as_ref()
        .and_then(|node| node.as_array())
        .context("expected a DeepSeek Harness model list")?;
    let mut previous = std::collections::BTreeMap::new();
    let mut ids = Vec::new();
    for entry in old_models {
        let id = entry
            .as_object()
            .and_then(|model| field(model, "id"))
            .context("invalid DeepSeek Harness model entry")?;
        ids.push(id.clone());
        ensure!(
            previous.insert(id, entry.clone()).is_none(),
            "duplicate DeepSeek Harness model ID"
        );
    }
    let mut changed = old_base.as_deref() != Some(base);
    for id in models.ids {
        if let Some(entry) = previous.get_mut(id).and_then(Value::as_object_mut) {
            changed |= models.update(entry, id);
        }
    }
    if old_base.as_deref() != Some(base) {
        config.insert("baseURL".into(), base.into());
    }
    if !changed && ids == models.ids {
        return Ok(false);
    }
    let entries = models
        .ids
        .iter()
        .map(|id| {
            previous
                .remove(id)
                .unwrap_or_else(|| Value::Object(models.new_entry(id)))
        })
        .collect();
    config.insert("models".into(), Value::Array(entries));
    Ok(true)
}
