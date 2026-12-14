//! A saved choice is a Crabforge launch preference. The official CLI reads
//! a temporary, credential-free model menu for just the requested process.
use super::{Catalog, Client, antigravity, config, launch::Profile, native_settings};
use crate::gateway::AgentCatalog;
use anyhow::{Context, Result, ensure};
use nextjson::json;
use std::{
    collections::HashSet,
    io::{BufWriter, Write},
    path::Path,
};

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
            Client::Agy,
        )?)
    } else {
        None
    };
    let id = requested
        .or_else(|| saved.as_ref().map(|v| v.model.as_str()))
        .context("missing agy model")?;
    // Saved model and effort are separate fields. Never reinterpret a missing
    // saved ID as a different model with an effort suffix.
    let suffix = requested
        .and_then(|s| s.rsplit_once(':'))
        .filter(|(_, level)| !level.is_empty());
    let (mut catalog, model, explicit) = AgentCatalog::resolve_launch(cfg, "agy", id, suffix)?;
    ensure!(
        explicit.is_none() || !antigravity::reserved(cfg, &catalog.protocols, id),
        "agy model unavailable"
    );
    if let Some(profile) = &mut saved {
        profile.resolve(cfg, &catalog.protocols);
    }
    let effort = saved
        .as_ref()
        .map_or(explicit.unwrap_or_default(), |v| v.effort.as_str());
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
        "agy model or reasoning effort is unavailable"
    );
    let mut file = tempfile::Builder::new()
        .prefix("crabforge-agy-")
        .suffix(".json")
        .tempfile()?;
    {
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
