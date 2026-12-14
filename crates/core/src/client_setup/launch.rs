//! Local gateway choices for clients that accept a model at launch. A named
//! profile pins the menu. Standalone setup follows the live catalog.
use super::{Catalog, Client, Edit, Options, agy, config, native_settings, picker, qwen};
use crate::gateway::AgentCatalog;
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    net::SocketAddr,
    path::{Path, PathBuf},
};

#[derive(NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
pub(super) struct Profile {
    pub model: String,
    pub effort: String,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<Vec<String>>,
}

pub fn check_gemini_model(listen: SocketAddr, model: &str) -> Result<()> {
    ensure!(
        listen.ip().is_loopback() || listen.ip().is_unspecified(),
        "Gemini CLI requires a loopback gateway for HTTP"
    );
    ensure!(
        !model.contains("..") && !model.contains(['?', '&', '#', '%', '\\']),
        "Gemini CLI cannot address this model ID. Assign a gateway alias."
    );
    Ok(())
}

/// Keep each launcher-owned directory below the gateway's agents folder.
pub fn gateway_directory(data: &Path, path: &[&str]) -> Result<PathBuf> {
    ensure!(
        !path.is_empty()
            && path
                .iter()
                .all(|s| config::valid_id(s) && !s.ends_with('.')),
        "invalid gateway client directory"
    );
    let agents = config::private_subdirectories(data, &["agents"])?;
    Ok(std::path::absolute(config::private_subdirectories(
        &agents, path,
    )?)?)
}

pub fn gemini_home(data: &Path) -> Result<PathBuf> {
    let profile = gateway_directory(data, &["gemini", ".gemini"])?;
    for name in ["settings.json", ".env"] {
        check_gateway_file(&profile.join(name))?;
    }
    Ok(profile.parent().context("missing Gemini home")?.to_owned())
}

/// A launcher must never import or replace a linked personal file. A missing
/// file is a new profile, including when only its parent directory exists.
pub fn check_gateway_file(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(metadata) => {
            ensure!(
                metadata.is_file() && !crate::skills::tree::is_link(&metadata),
                "expected an unlinked gateway file at {}",
                path.display()
            );
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

pub fn gateway_lock(home: &Path) -> Result<std::fs::File> {
    let path = home.join("crabforge.lock");
    check_gateway_file(&path)?;
    let guard = std::fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    guard.lock()?;
    Ok(guard)
}

pub fn read_gateway_file(path: &Path) -> Result<Option<Vec<u8>>> {
    if !check_gateway_file(path)? {
        return Ok(None);
    }
    // A generated catalog can include several protocol entries per model.
    Ok(Some(config::read_limited(path, 16 * 1024 * 1024)?))
}

pub fn read_gateway_history<T: for<'de> NsonDeserialize<'de>>(path: &Path) -> Result<Option<T>> {
    let Some(bytes) = read_gateway_file(path)? else {
        return Ok(None);
    };
    crate::json::unique_object_with_limit(&bytes, 512 * 1024)
        .with_context(|| format!("invalid or ambiguous JSON in {}", path.display()))?;
    nextjson::from_slice(&bytes)
        .map(Some)
        .map_err(|_| anyhow::anyhow!("invalid gateway history in {}", path.display()))
}

pub fn read_gateway_json(path: &Path) -> Result<nextjson::Map> {
    let Some(bytes) = read_gateway_file(path)? else {
        return Ok(nextjson::Map::new());
    };
    crate::json::unique_object_with_limit(&bytes, 512 * 1024)
        .and_then(nextjson::Value::into_object)
        .with_context(|| format!("invalid or ambiguous JSON in {}", path.display()))
}

pub(super) fn filename(client: Client) -> Result<&'static str> {
    match client {
        Client::Grok => Ok("config.toml"),
        Client::Qwen => Ok("settings.json"),
        _ => anyhow::bail!("unsupported launcher profile"),
    }
}

/// Read the native selection without lending personal configuration or other
/// providers to the gateway process. Keep history separate for custom files.
pub fn saved_native_profile(
    data: &Path,
    cfg: &config::Config,
    client: Client,
    profile: Option<&Path>,
    launcher: &std::process::Command,
) -> Result<(PathBuf, String)> {
    let name = filename(client)?;
    ensure!(
        cfg.listen.port() != 0,
        "configure a fixed gateway port first"
    );
    let groups = cfg.resolved_groups();
    let catalog = AgentCatalog::new(cfg, &groups, client.id())?;
    let qwen_major = (client == Client::Qwen)
        .then(|| qwen::installed_major(Some(launcher)))
        .flatten();
    let _lock = native_settings::lock(data)?;
    let file = match profile {
        Some(path) => native_settings::path(path)?,
        None => native_settings::path(&client.default_path(data)?)?,
    };
    let source = native_settings::read(&file)?
        .with_context(|| format!("run client-setup {} --model <id> first", client.id()))?;
    let url = format!("{}/v1", super::gateway_root(cfg.listen, client.id()));
    let listed: HashSet<_> = catalog.ids.iter().map(String::as_str).collect();
    let rename = |id: &str| {
        if listed.contains(id) || cfg.is_variant_id(id) {
            None
        } else {
            groups.client_reference(cfg, id)
        }
    };
    let choice = picker::launcher_menu(data, client, &file, source, &url, |id| {
        catalog
            .protocols
            .get(rename(id).as_deref().unwrap_or(id))
            .copied()
    })?;
    let selected = rename(&choice.model).unwrap_or(choice.model);
    let mut seen = HashSet::new();
    let models: Vec<_> = choice
        .models
        .into_iter()
        .map(|id| rename(&id).unwrap_or(id))
        .filter(|id| {
            (listed.contains(id.as_str())
                || cfg.is_variant_id(id) && catalog.protocols.contains_key(id))
                && seen.insert(id.clone())
        })
        .collect();
    ensure!(
        models.contains(&selected),
        "saved model unavailable in the gateway catalog"
    );
    let digest = hex::encode(Sha256::digest(file.as_os_str().as_encoded_bytes()));
    let home = gateway_directory(data, &[client.id(), "saved", &digest])?;
    let target = home.join(name);
    ensure!(
        native_settings::path(&target)? != file,
        "choose a native settings file outside the launch directory"
    );
    super::publish_launch(
        data,
        cfg,
        &catalog.protocols,
        client,
        Options {
            model: Some(&selected),
            file: Some(&target),
            effort: choice.effort.as_deref(),
            ..Default::default()
        },
        &models,
        qwen_major.or(choice.qwen_major),
    )
}

impl Profile {
    pub(super) fn parse(source: &str, client: Client) -> Result<Self> {
        let invalid = || format!("invalid {} launch profile", client.id());
        crate::json::unique_object(source.as_bytes()).with_context(invalid)?;
        let profile: Self =
            nextjson::from_str(source).map_err(|_| anyhow::Error::msg(invalid()))?;
        ensure!(
            client == Client::Agy || profile.effort.is_empty(),
            invalid()
        );
        if let Some(ids) = &profile.models {
            let mut seen = HashSet::new();
            ensure!(
                ids.contains(&profile.model) && ids.iter().all(|id| seen.insert(id)),
                "invalid {} model menu",
                client.id()
            );
        }
        Ok(profile)
    }

    // Keep unavailable entries so a disconnected provider can return to its
    // original position. Renames can collapse two menu items onto one ID.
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
        client: Client,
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
            "model unavailable in the {} menu",
            client.id()
        );
        if client == Client::Gemini {
            check_gemini_model(cfg.listen, id)?;
        } else if client == Client::Agy {
            agy::check_model(id)?;
        }
        ensure!(
            effort.is_empty()
                || client == Client::Agy && agy::levels(cfg, catalog, id).any(|v| v == effort),
            "effort unavailable in the {} menu",
            client.id()
        );
        self.model = id.into();
        self.effort = effort.into();
        Ok(())
    }

    pub(super) fn encode(&self) -> Result<String> {
        nextjson::to_string_pretty(self).map_err(anyhow::Error::msg)
    }
}

pub(super) fn prepare(
    data: &Path,
    cfg: &config::Config,
    catalog: &Catalog,
    client: Client,
    id: &str,
    effort: Option<&str>,
    models: Option<&[String]>,
) -> Result<(PathBuf, Vec<Edit>)> {
    let file = native_settings::path(&client.default_path(data)?)?;
    let before = native_settings::read(&file)?;
    if let Some(source) = &before {
        Profile::parse(source, client)?;
    }
    let mut profile = Profile {
        model: String::new(),
        effort: String::new(),
        models: models.map(<[String]>::to_vec),
    };
    profile.select(client, cfg, catalog, id, effort.unwrap_or_default())?;
    Ok((
        native_settings::conventional_path(&file),
        vec![Edit {
            file,
            before,
            updated: profile.encode()?,
        }],
    ))
}
