use super::{Catalog, GATEWAY_KEY_ENV, ManagedLimits, exists};
use anyhow::{Context, Result, bail, ensure};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};
use yaml_edit::{Mapping, Sequence, YamlFile};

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

fn field(mapping: &Mapping, name: &str) -> Option<String> {
    mapping
        .get(name)?
        .as_scalar()
        .map(|value| value.as_string())
}

struct Models<'a> {
    ids: &'a [String],
    catalog: &'a Catalog,
    limits: &'a mut ManagedLimits,
}

impl Models<'_> {
    fn update(&mut self, entry: &Mapping, id: &str) -> bool {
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
                    entry.set(name, i64::from(value));
                } else {
                    entry.remove(name);
                }
                changed = true;
            }
        }
        changed
    }

    fn new_entry(&mut self, id: &str) -> Mapping {
        let entry = Mapping::new();
        entry.set("id", id);
        self.update(&entry, id);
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
    let content = source.strip_prefix('\u{feff}').unwrap_or(source);
    let document: YamlFile = content
        .parse()
        .context("invalid DeepSeek Harness profile patch")?;
    ensure!(
        document.documents().count() == 1,
        "expected one DeepSeek Harness profile patch document"
    );
    let doc = document
        .document()
        .context("missing DeepSeek Harness configuration document")?;
    let base = format!("{root}/v1");
    let changed = match file.file_name().and_then(|name| name.to_str()) {
        Some(PATCH) => edit_patch(
            &doc.as_sequence()
                .context("expected a DeepSeek Harness profile patch list")?,
            &base,
            models,
        )?,
        Some(SETTINGS) => edit_settings(
            &doc.as_mapping()
                .context("expected a DeepSeek Harness settings map")?,
            &base,
            models,
        )?,
        _ => bail!("choose a DeepSeek Harness settings.yaml or cordis.patch.yml file"),
    };
    if !changed {
        return Ok(source.to_owned());
    }
    let mut updated = document.to_string();
    if content.contains("\r\n") && !content.replace("\r\n", "").contains('\n') {
        updated = updated.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    if source.starts_with('\u{feff}') {
        updated.insert(0, '\u{feff}');
    }
    Ok(updated)
}

fn edit_patch(sequence: &Sequence, base: &str, models: &mut Models<'_>) -> Result<bool> {
    let mut owned = None;
    for entry in sequence.values() {
        let Some(row) = entry.as_mapping() else {
            continue;
        };
        ensure!(
            field(row, "id").as_deref() != Some(ID),
            "the DeepSeek Harness profile overrides the Crabforge plugin"
        );
        let shared_provider = row.get("config").and_then(|node| {
            node.as_mapping()?
                .get("providers")?
                .as_mapping()?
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
            .as_sequence()
            .context("expected a DeepSeek Harness plugin insertion list")?;
        for entry in list.values() {
            let Some(plugin) = entry.as_mapping() else {
                continue;
            };
            let config = plugin.get("config");
            let config = config.as_ref().and_then(|node| node.as_mapping());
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
            owned = Some(config.clone());
        }
    }

    if let Some(config) = owned {
        return update_provider(&config, base, models, GATEWAY_KEY_ENV);
    }
    let config = provider(base, models, GATEWAY_KEY_ENV);
    config.set("provider", "crabforge");
    let plugin = Mapping::new();
    plugin.set("id", ID);
    plugin.set("name", PLUGIN);
    plugin.set("config", config);
    let inserts = Sequence::new();
    inserts.push(plugin);
    let row = Mapping::new();
    row.set("insert", inserts);
    sequence.push(row);
    Ok(true)
}

fn edit_settings(settings: &Mapping, base: &str, models: &mut Models<'_>) -> Result<bool> {
    let llm = section(settings, "llm-pi-ai")?;
    let providers = section(&llm, "providers")?;
    if let Some(existing) = providers.get("crabforge") {
        return update_provider(
            existing
                .as_mapping()
                .context("invalid DeepSeek Harness Crabforge provider")?,
            base,
            models,
            DESKTOP_KEY,
        );
    }
    providers.set("crabforge", provider(base, models, DESKTOP_KEY));
    Ok(true)
}

fn section(mapping: &Mapping, key: &str) -> Result<Mapping> {
    if let Some(node) = mapping.get(key) {
        return node
            .as_mapping()
            .cloned()
            .with_context(|| format!("expected a DeepSeek Harness {key} map"));
    }
    mapping.set(key, Mapping::new());
    mapping
        .get(key)
        .and_then(|node| node.as_mapping().cloned())
        .with_context(|| format!("could not create the DeepSeek Harness {key} map"))
}

fn provider(base: &str, models: &mut Models<'_>, key: &str) -> Mapping {
    let config = Mapping::new();
    config.set("displayName", "Crabforge");
    config.set("apiKeyEnv", key);
    config.set("api", "openai-completions");
    config.set("baseURL", base);
    let entries = Sequence::new();
    for id in models.ids {
        entries.push(models.new_entry(id));
    }
    config.set("models", entries);
    config
}

fn update_provider(
    config: &Mapping,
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
        .and_then(|node| node.as_sequence())
        .context("expected a DeepSeek Harness model list")?;
    let mut previous = std::collections::BTreeMap::new();
    let mut ids = Vec::new();
    for entry in old_models.values() {
        let id = entry
            .as_mapping()
            .and_then(|model| field(model, "id"))
            .context("invalid DeepSeek Harness model entry")?;
        ids.push(id.clone());
        ensure!(
            previous.insert(id, entry).is_none(),
            "duplicate DeepSeek Harness model ID"
        );
    }
    let mut changed = old_base.as_deref() != Some(base);
    for id in models.ids {
        if let Some(entry) = previous.get(id).and_then(|e| e.as_mapping()) {
            changed |= models.update(entry, id);
        }
    }
    if old_base.as_deref() != Some(base) {
        config.set("baseURL", base);
    }
    if ids == models.ids {
        return Ok(changed);
    }
    let entries = Sequence::new();
    for id in models.ids {
        match previous.remove(id) {
            Some(entry) => entries.push(entry),
            None => entries.push(models.new_entry(id)),
        }
    }
    config.set("models", entries);
    Ok(true)
}
