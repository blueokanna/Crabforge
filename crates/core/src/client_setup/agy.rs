//! A saved choice is a Crabforge launch preference. The official CLI reads
//! a temporary, credential-free model menu for just the requested process.
use super::{Catalog, Client, Edit, antigravity, config, native_settings};
use crate::gateway::AgentCatalog;
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize, json};
use std::{
    collections::HashSet,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

#[derive(NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
pub(super) struct Profile {
    pub model: String,
    pub effort: String,
    // A named profile pins the menu. Standalone setup follows the catalog.
    #[njson(default, skip_serializing_if = "Option::is_none")]
    models: Option<Vec<String>>,
}

pub(super) fn levels<'a>(
    cfg: &'a config::Config,
    catalog: &'a Catalog,
    id: &'a str,
) -> impl Iterator<Item = &'static str> + 'a {
    catalog
        .get(id)
        .copied()
        .into_iter()
        .flat_map(|info| info.effort_levels())
        .filter(move |level| {
            matches!(*level, "low" | "medium" | "high" | "xhigh" | "max")
                && !antigravity::reserved(cfg, catalog, &format!("{id}:{level}"))
        })
}

impl Profile {
    pub(super) fn parse(source: &str) -> Result<Self> {
        crate::json::unique_object(source.as_bytes()).context("invalid agy launch profile")?;
        let profile: Self = nextjson::from_str(source)
            .map_err(|_| anyhow::anyhow!("invalid agy launch profile"))?;
        if let Some(ids) = &profile.models {
            let mut seen = HashSet::new();
            ensure!(
                ids.contains(&profile.model) && ids.iter().all(|id| seen.insert(id)),
                "invalid agy model menu"
            );
        }
        Ok(profile)
    }

    // Keep a pinned menu pinned across renames. Preserve unavailable entries
    // so a temporarily disconnected provider can return to its old position.
    pub(super) fn resolve(&mut self, cfg: &config::Config, catalog: &Catalog) {
        let groups = std::cell::OnceCell::new();
        let resolve = |id: &mut String| {
            if !catalog.contains_key(id)
                && let Some(current) = groups
                    .get_or_init(|| cfg.resolved_groups())
                    .client_reference(cfg, id)
            {
                *id = current;
            }
        };
        resolve(&mut self.model);
        if let Some(ids) = &mut self.models {
            let mut seen = HashSet::new();
            ids.retain_mut(|id| {
                resolve(id);
                seen.insert(id.clone())
            });
        }
    }

    pub(super) fn select(
        &mut self,
        cfg: &config::Config,
        catalog: &Catalog,
        id: &str,
        effort: &str,
    ) -> Result<()> {
        ensure!(
            self.models
                .as_ref()
                .is_none_or(|models| models.iter().any(|v| v == id))
                && catalog.get(id).is_some_and(|info| info.text),
            "model unavailable in the agy menu"
        );
        ensure!(
            effort.is_empty() || levels(cfg, catalog, id).any(|l| l == effort),
            "effort unavailable in the agy menu"
        );
        self.model = id.into();
        self.effort = effort.into();
        Ok(())
    }

    pub(super) fn encode(&self) -> Result<String> {
        nextjson::to_string_pretty(self).map_err(anyhow::Error::msg)
    }
}

pub fn gateway_efforts(data: &Path, model: &str) -> Result<Vec<String>> {
    let cfg = config::load(data)?;
    let (models, catalog) = super::listed_models(&cfg, &cfg.resolved_groups())?;
    ensure!(
        models.iter().any(|id| id == model),
        "model unavailable in the agy menu"
    );
    Ok(levels(&cfg, &catalog, model).map(str::to_owned).collect())
}

pub(super) fn prepare(
    data: &Path,
    cfg: &config::Config,
    catalog: &Catalog,
    id: &str,
    effort: Option<&str>,
    models: Option<&[String]>,
) -> Result<(PathBuf, Vec<Edit>)> {
    let file = native_settings::path(&Client::Agy.default_path(data)?)?;
    let before = native_settings::read(&file)?;
    let mut profile = Profile {
        model: String::new(),
        effort: String::new(),
        models: models.map(<[String]>::to_vec),
    };
    profile.select(cfg, catalog, id, effort.unwrap_or_default())?;
    Ok((
        native_settings::conventional_path(&file),
        vec![Edit {
            file,
            before,
            updated: profile.encode()?,
        }],
    ))
}

fn key(id: &str, level: &str) -> String {
    if level.is_empty() {
        format!("crabforge/{id}")
    } else {
        format!("crabforge/{id}:{level}")
    }
}

/// `None` here is an explicit request to use the saved gateway profile.
/// Account launches never enter this path.
pub fn launch(
    data: &Path,
    cfg: &config::Config,
    requested: Option<&str>,
) -> Result<(tempfile::NamedTempFile, String)> {
    let mut saved = if requested.is_none() {
        let _lock = native_settings::lock(data)?;
        let file = native_settings::path(&Client::Agy.default_path(data)?)?;
        Some(Profile::parse(
            &native_settings::read(&file)?.context("run client-setup agy --model <id> first")?,
        )?)
    } else {
        None
    };
    let id = requested
        .or_else(|| saved.as_ref().map(|v| v.model.as_str()))
        .context("missing agy model")?;
    let (mut catalog, model) = AgentCatalog::for_launch(cfg, "agy", id)?;
    if let Some(profile) = &mut saved {
        profile.resolve(cfg, &catalog.protocols);
    }
    let effort = saved.as_ref().map_or("", |v| v.effort.as_str());
    if let Some(models) = saved.as_ref().and_then(|p| p.models.as_ref()) {
        let listed = catalog.ids.iter().collect::<HashSet<_>>();
        catalog.ids = models
            .iter()
            .filter(|id| {
                listed.contains(*id) || cfg.is_variant_id(id) && catalog.protocols.contains_key(*id)
            })
            .cloned()
            .collect();
    }
    ensure!(
        catalog.ids.contains(&model)
            && (effort.is_empty() || levels(cfg, &catalog.protocols, &model).any(|l| l == effort)),
        "saved agy selection is no longer available"
    );
    let mut file = tempfile::Builder::new()
        .prefix("crabforge-agy-")
        .suffix(".json")
        .tempfile()?;
    {
        // Avoid the Windows command-line limit and a second in-memory copy
        // of the expanded menu for large relay catalogs.
        let mut out = BufWriter::new(file.as_file_mut());
        out.write_all(br#"{"modelProvider":"gemini","customModelsConfig":{"customModels":{"#)?;
        let mut first = true;
        for id in &catalog.ids {
            let info = catalog.protocols[id];
            for level in std::iter::once("").chain(levels(cfg, &catalog.protocols, id)) {
                if !first {
                    out.write_all(b",")?;
                }
                first = false;
                let name = key(id, level);
                let mut entry = json!({"modelName":format!("gemini-api://{id}"),"label":&name["crabforge/".len()..]});
                let fields = entry.as_object_mut().unwrap();
                if !level.is_empty() {
                    fields.insert("thinkingLevel".into(), json!(level));
                }
                if let Some(window) = info.context_window() {
                    fields.insert("maxTokens".into(), json!(window));
                }
                if let Some(output) = info.max_output_tokens() {
                    fields.insert(
                        "maxOutputTokens".into(),
                        json!(output.min(info.context_window().unwrap_or(u32::MAX))),
                    );
                }
                write!(out, "{}:{}", json!(name), entry)?;
            }
        }
        out.write_all(b"}}}")?;
        out.flush()?;
    }
    Ok((file, key(&model, effort)))
}
