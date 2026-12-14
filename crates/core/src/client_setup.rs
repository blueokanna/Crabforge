use crate::toml_config;
use crate::{
    config,
    gateway::{NativeProtocols, native_protocols},
    native_settings,
    project_mcp::jsonc,
};
use anyhow::{Context, Result, bail, ensure};
use nextjson::{
    Map, Value,
    formats::{Format, Json5},
    json,
};
use std::{
    collections::BTreeMap,
    env,
    io::ErrorKind,
    net::SocketAddr,
    path::{Path, PathBuf},
};

pub mod agy;
mod antigravity;
mod codex;
pub use codex::{CodexWebRun, configure_codex_gateway};
mod dsh;
mod grok;
mod launch;
pub use launch::{
    check_gateway_file, check_gemini_model, gateway_directory, gateway_lock, gemini_home,
    read_gateway_file, read_gateway_history, read_gateway_json, saved_native_profile,
};
mod limits;
pub(crate) mod picker;
pub mod preferences;
pub use picker::saved_launch;
mod qwen;
use limits::ManagedLimits;
pub mod profiles;

pub const GATEWAY_KEY_ENV: &str = "CRABFORGE_GATEWAY_KEY";

// Native clients merge global, provider and model headers before sending.
pub(crate) fn conflicts_with_gateway_auth(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "authorization"
            | "proxy-authorization"
            | "x-api-key"
            | "api-key"
            | "x-goog-api-key"
            | "x-auth-token"
            | "host"
            | "cookie"
    )
}

fn safe_headers(headers: Option<&Value>) -> bool {
    headers.is_none_or(|v| {
        v.as_object()
            .is_some_and(|fields| fields.keys().all(|name| !conflicts_with_gateway_auth(name)))
    })
}

const OPENCODE_PACKAGE: &str = "@opencode/ai/providers/openai-compatible";
const OPENCODE_SCHEMA: &str = "https://opencode.ai/config.json";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Client {
    Agy,
    Gemini,
    Antigravity,
    Opencode,
    Codex,
    Claude,
    Dsh,
    Grok,
    Qwen,
}

impl Client {
    pub fn parse(name: &str) -> Result<Self> {
        Ok(match name {
            "agy" => Self::Agy,
            "gemini" => Self::Gemini,
            "antigravity" => Self::Antigravity,
            "opencode" => Self::Opencode,
            "codex" => Self::Codex,
            "claude" => Self::Claude,
            "dsh" => Self::Dsh,
            "grok" => Self::Grok,
            "qwen" => Self::Qwen,
            _ => bail!("unsupported client configuration target"),
        })
    }

    fn id(self) -> &'static str {
        match self {
            Self::Agy => "agy",
            Self::Gemini => "gemini",
            Self::Antigravity => "antigravity",
            Self::Opencode => "opencode",
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Dsh => "dsh",
            Self::Grok => "grok",
            Self::Qwen => "qwen",
        }
    }

    fn default_path(self, data: &Path) -> Result<PathBuf> {
        let home = || {
            env_path(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .context("cannot locate the user configuration directory")
        };
        Ok(match self {
            Self::Agy | Self::Gemini => data.join(format!("{}-gateway.json", self.id())),
            Self::Antigravity => home()?.join(".gemini/config/config.json"),
            Self::Opencode => {
                if let Some(file) = env_path("OPENCODE_CONFIG") {
                    file
                } else {
                    let base = match env_path("OPENCODE_CONFIG_DIR") {
                        Some(dir) => dir,
                        None => match env_path("XDG_CONFIG_HOME") {
                            Some(dir) => dir.join("opencode"),
                            None => home()?.join(".config/opencode"),
                        },
                    };
                    let json = base.join("opencode.json");
                    let jsonc = base.join("opencode.jsonc");
                    ensure!(
                        !exists(&json)? || !exists(&jsonc)?,
                        "both opencode.json and opencode.jsonc exist; select the configuration file"
                    );
                    if exists(&jsonc)? { jsonc } else { json }
                }
            }
            Self::Codex => codex_home()?.join("crabforge.config.toml"),
            Self::Grok => env_path("GROK_HOME")
                .map_or_else(|| home().map(|p| p.join(".grok")), Ok)?
                .join("config.toml"),
            Self::Qwen => env_path("QWEN_HOME")
                .map_or_else(|| home().map(|p| p.join(".qwen")), Ok)?
                .join("settings.json"),
            Self::Claude => env_path("CLAUDE_CONFIG_DIR")
                .map_or_else(|| home().map(|p| p.join(".claude")), Ok)?
                .join("crabforge.settings.json"),
            Self::Dsh => {
                let base =
                    env_path("DSH_HOME").map_or_else(|| home().map(|p| p.join(".dsh")), Ok)?;
                dsh::default_path(&base)?
            }
        })
    }
}

fn codex_home() -> Result<PathBuf> {
    env_path("CODEX_HOME").map_or_else(
        || {
            env_path(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map(|path| path.join(".codex"))
                .context("cannot locate the Codex configuration directory")
        },
        Ok,
    )
}

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn exists(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn local_address(mut address: SocketAddr) -> SocketAddr {
    address.set_ip(match address.ip() {
        std::net::IpAddr::V4(ip) if ip.is_unspecified() => std::net::Ipv4Addr::LOCALHOST.into(),
        std::net::IpAddr::V6(ip) if ip.is_unspecified() => std::net::Ipv6Addr::LOCALHOST.into(),
        ip => ip,
    });
    address
}

pub fn gateway_root(address: SocketAddr, client: &str) -> String {
    format!("http://{}/agent/{client}", local_address(address))
}

pub fn opencode_provider(root: &str, models: &[String]) -> Value {
    opencode_catalog(root, models, &BTreeMap::new())
}

type Catalog = BTreeMap<String, NativeProtocols>;

struct ModelList<'a> {
    config: &'a config::Config,
    catalog: &'a Catalog,
    models: &'a [String],
    selected: Option<&'a str>,
    url: String,
}

impl ModelList<'_> {
    fn provider_model<'a>(&self, id: &'a str) -> Option<(&config::Provider, &'a str)> {
        let (provider, model) = id.split_once('/')?;
        let p = self.config.providers.iter().find(|p| p.id == provider)?;
        Some((p, model))
    }

    fn efforts(&self, id: &str) -> impl Iterator<Item = u8> {
        let mask = self.catalog.get(id).map_or(0, |info| info.efforts);
        (0..8).filter(move |rank| mask & (1 << rank) != 0)
    }
}

fn gateway_url(url: &str, suffix: &str) -> bool {
    url.strip_prefix("http://")
        .and_then(|s| s.strip_suffix(suffix))
        .is_some_and(|address| address.parse::<SocketAddr>().is_ok())
}

pub fn opencode_catalog(root: &str, models: &[String], catalog: &Catalog) -> Value {
    let models: Map = models
        .iter()
        .map(|id| {
            let mut row = json!({"name":id});
            if let Some(info) = catalog.get(id) {
                let mut limit = Map::new();
                if let Some(n) = info.context_window() {
                    limit.insert("context".into(), n.into());
                }
                if let Some(n) = info.max_output_tokens() {
                    limit.insert("output".into(), n.into());
                }
                if !limit.is_empty() {
                    row.as_object_mut()
                        .unwrap()
                        .insert("limit".into(), limit.into());
                }
            }
            (id.clone(), row)
        })
        .collect();
    json!({
        "name":"Crabforge", "env":[GATEWAY_KEY_ENV], "package":OPENCODE_PACKAGE,
        "settings":{"baseURL":format!("{root}/v1")}, "models":models
    })
}

pub fn claude_picker(models: &[String]) -> Value {
    let options: Vec<_> = models
        .iter()
        .map(|id| json!({"model":id,"label":id}))
        .collect();
    json!({"options":options,"replaceBuiltInOptions":true})
}

pub fn codex_model(model: &str, priority: usize) -> Value {
    codex_entry(model, priority, None, None)
}

pub fn codex_entry(
    model: &str,
    priority: usize,
    window: Option<u32>,
    compact: Option<u32>,
) -> Value {
    let mut entry = json!({
        "slug":model, "display_name":model, "supported_reasoning_levels":[],
        "shell_type":"unified_exec", "visibility":"list", "supported_in_api":true,
        "priority":priority,
        "base_instructions":"You are a coding assistant. Use the available tools when needed to complete the user's task.",
        "default_reasoning_summary":"none", "support_verbosity":false,
        "truncation_policy":{"mode":"bytes","limit":10000},
        "experimental_supported_tools":[], "use_responses_lite":false,
    });
    if let Some(n) = window {
        entry
            .as_object_mut()
            .unwrap()
            .insert("context_window".into(), n.into());
    }
    if let Some(n) = compact {
        entry
            .as_object_mut()
            .unwrap()
            .insert("auto_compact_token_limit".into(), n.into());
    }
    entry
}

pub fn codex_catalog_entry(
    model: &str,
    priority: usize,
    info: crate::gateway::NativeProtocols,
) -> Value {
    let mut entry = codex_entry(model, priority, info.context_window(), info.compact_at());
    let levels = info.effort_levels().collect::<Vec<_>>();
    let fields = entry.as_object_mut().unwrap();
    fields.insert("supports_parallel_tool_calls".into(), true.into());
    fields.insert(
        "supports_reasoning_summaries".into(),
        (!levels.is_empty()).into(),
    );
    if let Some(&first) = levels.first() {
        let default = ["medium", "high"]
            .into_iter()
            .find(|v| levels.contains(v))
            .unwrap_or(first);
        fields.insert("default_reasoning_level".into(), default.into());
        let choices = levels
            .into_iter()
            .map(|level| json!({"effort":level,"description":level}))
            .collect();
        fields.insert("supported_reasoning_levels".into(), Value::Array(choices));
    }
    if let Some(tiers) = info.speeds() {
        fields.insert("service_tiers".into(), json!(tiers));
        if info.priority {
            fields.insert("additional_speed_tiers".into(), json!(["fast"]));
        }
    }
    entry
}

pub fn install(
    data: &Path,
    client: Client,
    model: Option<&str>,
    file: Option<&Path>,
) -> Result<PathBuf> {
    install_with_options(
        data,
        client,
        Options {
            model,
            file,
            ..Default::default()
        },
    )
}

#[derive(Default)]
pub struct Options<'a> {
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    pub file: Option<&'a Path>,
    pub web_run: Option<CodexWebRun>,
}

pub fn install_with_options(data: &Path, client: Client, options: Options<'_>) -> Result<PathBuf> {
    let Options {
        model,
        effort,
        file,
        web_run,
    } = options;
    ensure!(
        client == Client::Codex || web_run.is_none(),
        "--web-run applies to Codex"
    );
    ensure!(
        effort.is_none() || matches!(client, Client::Agy | Client::Grok) && model.is_some(),
        "explicit effort requires an agy or Grok model"
    );
    let qwen_major = (client == Client::Qwen)
        .then(|| qwen::installed_major(None))
        .flatten();
    let _lock = native_settings::lock(data)?;
    let _settings = config::settings_lock(data)?;
    let config = config::load(data)?;
    let groups = config.resolved_groups();
    let (mut models, base) = listed_models(&config, &groups)?;
    let (model, effort) = match (client, model) {
        (Client::Agy | Client::Grok, _) if effort.is_some() => (model, effort),
        (Client::Antigravity | Client::Agy, Some(id))
            if !antigravity::reserved(&config, &base, id) =>
        {
            if let Some((name, effort)) = id.rsplit_once(':')
                && crate::config::effort::rank(effort).is_some_and(|r| r > 0)
            {
                (Some(name), Some(effort))
            } else {
                (model, None)
            }
        }
        _ => (model, None),
    };
    let renamed = model
        .filter(|&id| !models.iter().any(|m| m == id) && !config.is_variant_id(id))
        .and_then(|id| groups.client_reference(&config, id));
    let model = renamed.as_deref().or(model);
    if let Some(id) = model
        && config.is_variant_id(id)
        && base.get(id).is_some_and(|p| p.text)
    {
        models.push(id.to_owned());
    }
    let (path, edits) = if matches!(client, Client::Agy | Client::Gemini) {
        ensure!(
            file.is_none(),
            "{} uses a Crabforge launch profile",
            client.id()
        );
        let id = model.with_context(|| format!("select a gateway model for {}", client.id()))?;
        ensure!(
            models.iter().any(|m| m == id),
            "select a listed gateway model by its full ID"
        );
        launch::prepare(data, &config, &base, client, id, effort, None)?
    } else if client == Client::Antigravity {
        ensure!(
            model.is_none_or(|id| models.iter().any(|m| m == id)),
            "select a listed gateway model by its full ID"
        );
        antigravity::prepare(data, &config, &base, model, effort, file, None)?
    } else {
        let catalog = for_client(&config, client, &base, &models);
        prepare(
            data,
            &config,
            &catalog,
            client,
            Options {
                model,
                file,
                web_run,
                effort,
            },
            &models,
            qwen_major,
        )?
    };
    profiles::commit(&edits)?;
    Ok(path)
}

/// Build a launcher-owned home without touching the user's native profile.
pub fn launch_profile(
    data: &Path,
    config: &config::Config,
    client: Client,
    models: &[String],
    model: &str,
    catalog: &Catalog,
) -> Result<(PathBuf, String)> {
    launch_profile_for_command(data, config, client, models, model, catalog, None)
}

/// Probe the selected launcher before writing version-dependent Qwen settings.
pub fn launch_profile_for_command(
    data: &Path,
    config: &config::Config,
    client: Client,
    models: &[String],
    model: &str,
    catalog: &Catalog,
    launcher: Option<&std::process::Command>,
) -> Result<(PathBuf, String)> {
    let name = launch::filename(client)?;
    ensure!(
        config.listen.port() != 0,
        "configure a fixed gateway port before launching a client"
    );
    ensure!(
        models
            .iter()
            .all(|id| catalog.get(id).is_some_and(|info| info.text)),
        "launcher profile contains an unavailable conversation model"
    );
    let home = gateway_directory(data, &[client.id()])?;
    let file = home.join(name);
    let qwen_major = (client == Client::Qwen)
        .then(|| qwen::installed_major(launcher))
        .flatten();
    let _lock = native_settings::lock(data)?;
    publish_launch(
        data,
        config,
        catalog,
        client,
        Options {
            model: Some(model),
            file: Some(&file),
            effort: (client == Client::Grok).then_some(""),
            ..Default::default()
        },
        models,
        qwen_major,
    )
}

fn publish_launch(
    data: &Path,
    config: &config::Config,
    catalog: &Catalog,
    client: Client,
    options: Options<'_>,
    models: &[String],
    qwen_major: Option<u64>,
) -> Result<(PathBuf, String)> {
    let model = options.model.context("missing launch model")?;
    let (target, edits) = prepare(data, config, catalog, client, options, models, qwen_major)?;
    let selected = if client == Client::Qwen {
        let profile = edits
            .iter()
            .find(|edit| native_settings::conventional_path(&edit.file) == target)
            .context("missing Qwen settings")?;
        json_object(&profile.updated)?
            .pointer("/model/name")
            .and_then(Value::as_str)
            .context("missing Qwen model")?
            .to_owned()
    } else {
        format!("crabforge/{model}")
    };
    profiles::commit(&edits)?;
    Ok((
        target.parent().context("missing launcher home")?.to_owned(),
        selected,
    ))
}

/// The picker also works before the user chooses a permanent listening port.
pub fn available_models(config: &config::Config) -> Result<Vec<String>> {
    let groups = config.resolved_groups();
    let catalog = native_protocols(config, &groups)?;
    Ok(choices(config, &groups, &catalog))
}

pub fn gateway_efforts(data: &Path, client: Client, model: &str) -> Result<Vec<String>> {
    let cfg = config::load(data)?;
    let (models, catalog) = listed_models(&cfg, &cfg.resolved_groups())?;
    ensure!(
        models.iter().any(|id| id == model),
        "model unavailable in the client menu"
    );
    Ok(match client {
        Client::Agy => agy::levels(&cfg, &catalog, model)
            .map(str::to_owned)
            .collect(),
        Client::Grok => catalog[model]
            .effort_levels()
            .filter(|level| grok::EFFORTS.contains(level))
            .map(str::to_owned)
            .collect(),
        _ => bail!("unsupported client effort menu"),
    })
}

fn listed_models(
    config: &config::Config,
    groups: &config::ResolvedGroups,
) -> Result<(Vec<String>, Catalog)> {
    ensure!(
        config.listen.port() != 0,
        "save a fixed gateway port before configuring a client"
    );
    let catalog = native_protocols(config, groups)?;
    let models = choices(config, groups, &catalog);
    ensure!(
        !models.is_empty(),
        "the gateway has no listed conversational models"
    );
    Ok((models, catalog))
}

pub(crate) fn choices(
    config: &config::Config,
    groups: &config::ResolvedGroups,
    catalog: &Catalog,
) -> Vec<String> {
    let hidden = config.unlisted_model_ids(groups);
    let mut models = groups.listed_refs(config);
    models.extend(
        config
            .providers
            .iter()
            .filter(|p| !p.account_only() && !config.disabled_providers.contains(&p.id))
            .flat_map(|provider| {
                provider
                    .models
                    .iter()
                    .filter(|name| !provider.delisted(name))
                    .map(|name| format!("{}/{name}", provider.id))
            }),
    );
    let mut seen = std::collections::HashSet::new();
    models.retain(|id| {
        !hidden.contains(id)
            && catalog.get(id).is_some_and(|info| info.text)
            && seen.insert(id.clone())
    });
    models
}

struct Edit {
    file: PathBuf,
    before: Option<String>,
    updated: String,
}

impl Edit {
    fn commit(&self) -> Result<()> {
        if self.before.as_deref() != Some(&self.updated) {
            native_settings::write(&self.file, self.before.as_deref(), Some(&self.updated))?;
        }
        Ok(())
    }
}

fn for_client(
    config: &config::Config,
    client: Client,
    base: &Catalog,
    models: &[String],
) -> Catalog {
    models
        .iter()
        .filter_map(|id| {
            base.get(id)
                .map(|info| (id.clone(), info.for_agent(config, client.id(), id)))
        })
        .collect()
}

fn prepare(
    data: &Path,
    config: &config::Config,
    catalog: &Catalog,
    client: Client,
    options: Options<'_>,
    models: &[String],
    qwen_major: Option<u64>,
) -> Result<(PathBuf, Vec<Edit>)> {
    let Options {
        model,
        file,
        web_run,
        ..
    } = options;
    if let Some(model) = model {
        ensure!(
            models.iter().any(|id| id == model),
            "select a listed gateway model by its full ID"
        );
    }
    if client == Client::Antigravity {
        return antigravity::prepare(data, config, catalog, model, None, file, Some(models));
    }
    if matches!(client, Client::Agy | Client::Gemini) {
        return launch::prepare(
            data,
            config,
            catalog,
            client,
            model.context("missing gateway model")?,
            None,
            Some(models),
        );
    }
    let file = match file {
        Some(file) => file.to_owned(),
        None => client.default_path(data)?,
    };
    let file = native_settings::path(&file)?;
    let before = native_settings::read(&file)?;
    let root = gateway_root(config.listen, client.id());
    use sha2::{Digest, Sha256};
    let id = hex::encode(Sha256::digest(file.as_os_str().as_encoded_bytes()));
    let mut limits = ManagedLimits::default();
    let mut receipt = None;
    let mut edits = Vec::new();
    if matches!(
        client,
        Client::Claude | Client::Dsh | Client::Grok | Client::Qwen
    ) {
        let path = native_settings::path(&data.join(format!("{}-limits-{id}.json", client.id())))?;
        let previous = native_settings::read(&path)?;
        if let Some(text) = &previous {
            limits.saved = nextjson::from_str(text).map_err(anyhow::Error::msg)?;
        }
        receipt = Some(Edit {
            file: path,
            before: previous,
            updated: String::new(),
        });
    }
    let updated = match client {
        Client::Antigravity | Client::Agy | Client::Gemini => unreachable!("handled separately"),
        Client::Grok | Client::Qwen => {
            let list = ModelList {
                config,
                catalog,
                models,
                selected: model,
                url: format!("{root}/v1"),
            };
            if client == Client::Grok {
                grok::edit(
                    before.as_deref().unwrap_or_default(),
                    &list,
                    &mut limits,
                    options.effort,
                )?
            } else {
                qwen::edit(
                    before.as_deref().unwrap_or("{}\n"),
                    &list,
                    &mut limits,
                    qwen_major,
                )?
            }
        }
        Client::Opencode => {
            let path = native_settings::path(&data.join(format!("opencode-catalog-{id}.sha256")))?;
            let previous = native_settings::read(&path)?;
            let provider = opencode_catalog(&root, models, catalog);
            let (text, managed) = edit_opencode(
                before.as_deref().unwrap_or("{}\n"),
                &provider,
                model,
                previous.as_deref(),
            )?;
            if managed {
                receipt = Some(Edit {
                    file: path,
                    before: previous,
                    updated: catalog_digest(&provider),
                });
            }
            text
        }
        Client::Claude => {
            let translated = models.iter().any(|id| {
                !catalog
                    .get(id)
                    .is_some_and(|protocol| protocol.messages_natively())
            });
            let text = edit_claude(
                before.as_deref().unwrap_or("{}\n"),
                &root,
                models,
                model,
                translated,
            )?;
            limits.claude(
                text,
                models,
                catalog,
                config.agent_compact_pct.get("claude").copied(),
            )?
        }
        Client::Codex => {
            let (profile, catalog) = edit_codex(
                &file,
                before.as_deref(),
                &root,
                models,
                model,
                catalog,
                web_run,
            )?;
            edits.push(catalog);
            profile
        }
        Client::Dsh => dsh::edit(
            &file,
            before
                .as_deref()
                .context("select an existing DeepSeek Harness configuration file")?,
            &root,
            models,
            catalog,
            &mut limits,
        )?,
    };
    if let Some(edit) = &mut receipt
        && edit.updated.is_empty()
    {
        if limits.next.is_empty() && edit.before.is_none() {
            receipt = None;
        } else {
            edit.updated = nextjson::to_string(&limits.next).map_err(anyhow::Error::msg)?;
        }
    }
    let path = native_settings::conventional_path(&file);
    edits.push(Edit {
        file,
        before,
        updated,
    });
    edits.extend(receipt);
    Ok((path, edits))
}

fn json_object(source: &str) -> Result<Value> {
    jsonc::parse(source, &[])?;
    Json5
        .decode(source.trim_start_matches('\u{feff}').as_bytes())
        .map_err(anyhow::Error::msg)
}

fn catalog_digest(provider: &Value) -> String {
    use sha2::{Digest, Sha256};
    fn hash(value: &Value, digest: &mut Sha256) {
        if let Some(map) = value.as_object() {
            let mut entries = map.iter().collect::<Vec<_>>();
            entries.sort_unstable_by(|a, b| a.0.cmp(b.0));
            digest.update(b"{");
            for (key, child) in entries {
                digest.update((key.len() as u64).to_le_bytes());
                digest.update(key.as_bytes());
                hash(child, digest);
            }
            digest.update(b"}");
        } else if let Some(items) = value.as_array() {
            digest.update(b"[");
            for child in items {
                hash(child, digest);
            }
            digest.update(b"]");
        } else {
            digest.update(value.to_string());
            digest.update(b",");
        }
    }
    let mut digest = Sha256::new();
    hash(provider, &mut digest);
    hex::encode(digest.finalize())
}

fn edit_opencode(
    source: &str,
    provider: &Value,
    model: Option<&str>,
    previous: Option<&str>,
) -> Result<(String, bool)> {
    let value = json_object(source)?;
    ensure!(
        value.pointer("/provider/crabforge").is_none(),
        "this file already defines a legacy Crabforge provider"
    );
    let mut text = source.to_owned();
    if value.get("$schema").is_none() {
        text = jsonc::set(&text, &[], "$schema", json!(OPENCODE_SCHEMA))?;
    }
    let managed;
    if let Some(old) = value.pointer("/providers/crabforge") {
        (text, managed) = merge_opencode_provider(text, old, provider, previous)?;
    } else {
        text = jsonc::set(&text, &["providers"], "crabforge", provider.clone())?;
        managed = true;
    }
    if let Some(model) = model {
        let selected = json!(format!("crabforge/{model}"));
        if value.get("model") != Some(&selected) {
            text = jsonc::set(&text, &[], "model", selected)?;
        }
    }
    Ok((text, managed))
}

fn merge_opencode_provider(
    mut text: String,
    old: &Value,
    provider: &Value,
    previous: Option<&str>,
) -> Result<(String, bool)> {
    const PROVIDER: &[&str] = &["providers", "crabforge"];
    const SETTINGS: &[&str] = &["providers", "crabforge", "settings"];
    const MODELS: &[&str] = &["providers", "crabforge", "models"];
    jsonc::parse(&text, PROVIDER)?;
    jsonc::parse(&text, SETTINGS)?;
    let existing_models = jsonc::parse(&text, MODELS)?;
    ensure!(
        old.get("package").and_then(Value::as_str) == Some(OPENCODE_PACKAGE),
        "the Crabforge provider uses a different OpenCode package"
    );
    let old_url = old
        .pointer("/settings/baseURL")
        .and_then(Value::as_str)
        .context("the Crabforge provider has no gateway address")?;
    let old_root = old_url
        .trim_end_matches('/')
        .strip_suffix("/v1")
        .filter(|root| {
            root.strip_prefix("http://")
                .and_then(|rest| rest.strip_suffix("/agent/opencode"))
                .is_some_and(|address| {
                    address.parse::<SocketAddr>().is_ok()
                        || address
                            .strip_prefix("localhost:")
                            .is_some_and(|port| port.parse::<u16>().is_ok())
                })
        })
        .context("the Crabforge provider points to a different endpoint")?;
    let old_ids: Vec<_> = existing_models
        .iter()
        .flat_map(|models| models.keys().map(str::to_owned))
        .collect();
    // Only a previously generated catalog can be replaced as a snapshot.
    let generated = previous.map_or_else(
        || old == &opencode_provider(old_root, &old_ids),
        |hash| catalog_digest(old) == hash,
    );

    let new_url = &provider["settings"]["baseURL"];
    if Some(old_url) != new_url.as_str() {
        text = jsonc::set(&text, SETTINGS, "baseURL", new_url.clone())?;
    }
    if old.pointer("/settings/apiKey").is_none() && old.get("env").is_none() {
        text = jsonc::set(&text, PROVIDER, "env", provider["env"].clone())?;
    }
    let new_models = &provider["models"];
    if existing_models.is_none() {
        return Ok((
            jsonc::set(&text, PROVIDER, "models", new_models.clone())?,
            generated,
        ));
    }
    let old_models = &old["models"];
    if generated {
        if old_models != new_models {
            text = jsonc::sync_object(&text, MODELS, old_models, new_models)?;
        }
        return Ok((text, true));
    }
    let mut merged = None;
    for (id, model) in new_models
        .as_object()
        .expect("generated model catalog")
        .iter()
    {
        if old_models.get(id).is_none() {
            let all = merged.get_or_insert_with(|| old_models.clone());
            all.as_object_mut()
                .expect("validated OpenCode models")
                .insert(id.to_owned(), model.clone());
        }
    }
    if let Some(all) = merged {
        text = jsonc::sync_object(&text, MODELS, old_models, &all)?;
    }
    Ok((text, false))
}

/// Accept project customizations only when they leave the launcher's
/// authentication and endpoint selection intact.
pub fn claude_launch_settings(source: &str) -> Result<Value> {
    let value = json_object(source)?;
    jsonc::parse(source, &["env"])?;
    ensure!(
        !value
            .get("env")
            .and_then(Value::as_object)
            .is_some_and(|env| env
                .keys()
                .any(|name| name.eq_ignore_ascii_case("ANTHROPIC_BASE_URL"))),
        "Claude Code settings override the gateway address"
    );
    check_claude_credentials(&value)?;
    Ok(value)
}

fn edit_claude(
    source: &str,
    root: &str,
    models: &[String],
    model: Option<&str>,
    translated: bool,
) -> Result<String> {
    let value = json_object(source)?;
    let env = value.get("env");
    if let Some(vars) = env.and_then(Value::as_object) {
        ensure!(
            vars.keys().all(|key| key == "ANTHROPIC_BASE_URL"
                || !key.eq_ignore_ascii_case("ANTHROPIC_BASE_URL")),
            "Claude Code already has a differently cased gateway address in this file"
        );
    }
    if let Some(old) = env.and_then(|e| e.get("ANTHROPIC_BASE_URL")) {
        ensure!(
            old.as_str().is_some_and(|url| url == root
                || url
                    .strip_prefix("http://")
                    .and_then(|url| url.strip_suffix("/agent/claude"))
                    .and_then(|addr| addr.parse::<SocketAddr>().ok())
                    .is_some()),
            "Claude Code already has a different gateway in this file"
        );
    }
    check_claude_credentials(&value)?;
    let mut text = source.to_owned();
    let url = json!(root);
    if env.and_then(|env| env.get("ANTHROPIC_BASE_URL")) != Some(&url) {
        text = jsonc::set(&text, &["env"], "ANTHROPIC_BASE_URL", url)?;
    }
    if translated {
        for (key, default) in CLAUDE_TRANSLATION_ENV {
            if env.and_then(|env| env.get(key)).is_none() {
                text = jsonc::set(&text, &["env"], key, json!(default))?;
            }
        }
    }
    let picker = claude_picker(models);
    if value.get("modelPicker") != Some(&picker) {
        ensure!(
            value.get("modelPicker").is_none_or(|old| {
                let Some(rows) = old.get("options").and_then(Value::as_array) else {
                    return false;
                };
                let ids: Option<Vec<_>> = rows
                    .iter()
                    .map(|row| row.get("model").and_then(Value::as_str).map(str::to_owned))
                    .collect();
                ids.is_some_and(|ids| old == &claude_picker(&ids))
            }),
            "this Claude Code file has a custom model picker"
        );
        text = jsonc::set(&text, &[], "modelPicker", picker)?;
    }
    if let Some(model) = model {
        let selected = json!(model);
        if value.get("model") != Some(&selected) {
            text = jsonc::set(&text, &[], "model", selected)?;
        }
    }
    Ok(text)
}

pub const CLAUDE_AUTH_ENV: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_CUSTOM_HEADERS",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR",
    "CLAUDE_CODE_API_KEY_FILE_DESCRIPTOR",
    "CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CLAUDE_CODE_USE_MANTLE",
    "CLAUDE_CODE_USE_AWS",
];

fn check_claude_credentials(value: &Value) -> Result<()> {
    ensure!(
        value
            .get("env")
            .is_none_or(
                |env| env
                    .as_object()
                    .is_some_and(|vars| vars.keys().all(|name| !CLAUDE_AUTH_ENV
                        .iter()
                        .any(|key| key.eq_ignore_ascii_case(name))))
            )
            && value.get("apiKeyHelper").is_none(),
        "Claude Code already has credential or provider settings in this file; use a separate settings file or the Crabforge launcher"
    );
    Ok(())
}

pub const CLAUDE_TRANSLATION_ENV: [(&str, &str); 2] = [
    ("CLAUDE_CODE_EFFORT_LEVEL", "auto"),
    ("CLAUDE_CODE_DISABLE_THINKING", "1"),
];

const CODEX_MANAGED: &str = "# Crabforge gateway profile\n";

fn edit_codex(
    file: &Path,
    before: Option<&str>,
    root: &str,
    models: &[String],
    model: Option<&str>,
    metadata: &Catalog,
    web_run: Option<CodexWebRun>,
) -> Result<(String, Edit)> {
    ensure!(
        file.file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".config.toml"))
            .is_some_and(|name| !name.is_empty()),
        "choose a Codex profile named <profile>.config.toml"
    );
    let default = native_settings::path(&codex_home()?.join("crabforge.config.toml"))?;
    ensure!(
        file.parent() == default.parent(),
        "choose a profile directly inside CODEX_HOME ({}); Codex -p reads profiles there",
        default
            .parent()
            .context("missing Codex configuration directory")?
            .display()
    );
    ensure!(
        before.is_none_or(|text| text.starts_with(CODEX_MANAGED)),
        "this Codex profile already exists and is managed outside Crabforge"
    );
    let original = before
        .and_then(|text| text.strip_prefix(CODEX_MANAGED))
        .unwrap_or_default();
    let mut doc = toml_config::parse(original)?;
    let selected = model
        .or_else(|| {
            doc.get("model")
                .and_then(|value| value.as_str())
                .filter(|id| models.iter().any(|model| model == id))
        })
        .unwrap_or(&models[0])
        .to_owned();
    let levels = metadata
        .get(&selected)
        .copied()
        .unwrap_or_default()
        .effort_levels()
        .collect::<Vec<_>>();
    codex::select(&mut doc, &selected, &levels)?;
    if before.is_none() {
        doc.insert("model_provider".into(), "crabforge".into());
        doc.insert("model_reasoning_summary".into(), "none".into());
        doc.insert("web_search".into(), "disabled".into());
        doc.insert(
            "features".into(),
            json!({"tool_search":false,"multi_agent":false}),
        );
        doc.insert("model_providers".into(), json!({"crabforge":{"name":"Crabforge","wire_api":"responses","env_key":GATEWAY_KEY_ENV}}));
    } else {
        let url = codex::gateway_endpoint(&doc)?;
        ensure!(
            url == format!("{root}/v1") || gateway_url(url, "/agent/codex/v1"),
            "this Codex profile uses custom provider settings"
        );
    }
    codex::configure_profile(&mut doc, root)?;
    if let Some(mode) = web_run {
        mode.apply(&mut doc)?;
    }
    let catalog: Vec<_> = models
        .iter()
        .enumerate()
        .map(|(index, model)| {
            let info = metadata.get(model).copied().unwrap_or_default();
            codex_catalog_entry(model, index + 1, info)
        })
        .collect();
    let catalog =
        nextjson::to_string_pretty(&json!({"models":catalog})).map_err(anyhow::Error::msg)?;
    use sha2::{Digest, Sha256};
    let catalog_path = native_settings::path(&file.with_file_name(format!(
        "crabforge-models-{}.json",
        hex::encode(Sha256::digest(catalog.as_bytes()))
    )))?;
    let existing = native_settings::read(&catalog_path)?;
    ensure!(
        existing.as_ref().is_none_or(|old| *old == catalog),
        "the Codex catalog file was modified"
    );
    doc.insert(
        "model_catalog_json".into(),
        Value::from(
            native_settings::conventional_path(&catalog_path)
                .to_str()
                .context("Codex catalog path must be UTF-8")?,
        ),
    );
    let profile = format!("{CODEX_MANAGED}{}", toml_config::render(original, &doc)?);
    Ok((
        profile,
        Edit {
            file: catalog_path,
            before: existing,
            updated: catalog,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_into_opencode_jsonc_with_an_inline_key() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let data = temp.path().join("gateway");
        let file = temp.path().join("opencode.jsonc");
        config::save(
            &data,
            &config::snapshot(&data)?,
            r#"{"listen":"127.0.0.1:4343","providers":[{"id":"api","models":["existing","nested/new"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}"#,
        )?;
        let before = r#"{
  "model": "another/default",
  "providers": {
    "another": {"name": "Another"},
    "crabforge": {
      "name": "Crabforge",
      "package": "@opencode/ai/providers/openai-compatible",
      "settings": {
        // Credential provisioned in OpenCode.
        "apiKey": "sk-forge-fixture",
        "baseURL": "http://127.0.0.1:3330/agent/opencode/v1",
        "headerTimeout": 42000,
      },
      "models": {
        // Local display preference.
        "api/existing": {"name":"My Model","limit":{"output":8192}},
        "manual/model": {"name":"manual/model"},
      },
    },
  },
}
"#;
        std::fs::write(&file, before)?;
        install(&data, Client::Opencode, None, Some(&file))?;
        let after = std::fs::read_to_string(&file)?;
        let mut expected = before
            .replace("127.0.0.1:3330", "127.0.0.1:4343")
            .replace(
                "\"manual/model\": {\"name\":\"manual/model\"},",
                "\"manual/model\": {\"name\":\"manual/model\"},\n        \"api/nested/new\": {\"name\":\"api/nested/new\"},",
            );
        expected.insert_str(
            expected.rfind('}').unwrap(),
            "  \"$schema\": \"https://opencode.ai/config.json\"\n",
        );
        assert_eq!(json_object(&after)?, json_object(&expected)?);
        assert!(after.contains("// Credential provisioned in OpenCode."));
        assert!(after.contains("// Local display preference."));
        install(&data, Client::Opencode, None, Some(&file))?;
        assert_eq!(std::fs::read_to_string(&file)?, after);
        Ok(())
    }

    #[test]
    fn grok_profiles_preserve_session_and_per_model_choices() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let file = root.join("config.toml");
        std::fs::write(&file, "# profile\n[model.personal]\nmodel = 'private'\n")?;
        let save = |policy: Value, pct: Value| {
            config::save(root,&config::snapshot(root)?,&json!({
            "providers":[{"id":"p","models":["big","small"],"endpoints":{"responses":"http://localhost:9999/v1"},
                "catalog_specs":{"big":{"context_window":1000000},"small":{"context_window":160000}}}],
            "model_efforts":{"p/big":["high","low"]},"agent_compact":policy,"agent_compact_pct":pct
        }).to_string())
        };
        let refresh = || -> Result<Map> {
            install(root, Client::Grok, Some("p/big"), Some(&file))?;
            toml_config::parse(&std::fs::read_to_string(&file)?)
        };
        let big = "crabforge/p/big";
        let small = "crabforge/p/small";
        let key = "auto_compact_threshold_percent";
        save(json!({}), json!({}))?;
        let first = refresh()?;
        assert_eq!(first["models"]["default"].as_str(), Some(big));
        let row = &first["model"][big];
        assert_eq!(row["env_key"].as_str(), Some(GATEWAY_KEY_ENV));
        assert!(row.get("api_key").is_none());
        assert_eq!(row["api_backend"].as_str(), Some("responses"));
        assert_eq!(row["reasoning_efforts"][0].as_str(), Some("low"));
        assert!(row.get(key).is_none());
        save(json!({"grok":"on"}), json!({}))?;
        assert_eq!(refresh()?["model"][big][key].as_i64(), Some(27));
        save(json!({"grok":300000}), json!({"grok":65}))?;
        let second = refresh()?;
        assert_eq!(second["model"][big][key].as_i64(), Some(19));
        assert_eq!(second["model"][small][key].as_i64(), Some(65));
        let custom = std::fs::read_to_string(&file)?
            .replace("= 19\n", "= 51 # custom\n")
            .replace("= 1000000\n", "= 800000\n");
        std::fs::write(&file, format!("{custom}\n[session]\n{key} = 72\n"))?;
        save(json!({}), json!({"grok":75}))?;
        let third = refresh()?;
        assert_eq!(third["model"][big][key].as_i64(), Some(51));
        assert_eq!(third["model"][big]["context_window"].as_i64(), Some(800000));
        assert!(third["model"][small].get(key).is_none());
        assert_eq!(
            third["model"]["personal"]["model"].as_str(),
            Some("private")
        );
        assert!(std::fs::read_to_string(&file)?.contains("# custom"));
        let conflict = std::fs::read_to_string(&file)?.replace("env_key =", "api_key =");
        std::fs::write(&file, &conflict)?;
        assert!(refresh().is_err());
        assert_eq!(std::fs::read_to_string(&file)?, conflict);
        Ok(())
    }

    #[test]
    fn removing_models_and_migrating_clients_preserves_customized_rows() -> Result<()> {
        let cfg = config::Config::parse(
            r#"{"providers":[{"id":"p","models":["a","b","c"],"contexts":{"*":123000},"endpoints":{"chat":"https://example.org/v1"}}]}"#,
        )?;
        let models = ["p/a".to_owned(), "p/b".to_owned(), "p/c".to_owned()];
        for client in ["grok", "qwen"] {
            let catalog = crate::gateway::agent_protocols(&cfg, &cfg.resolved_groups(), client)?;
            let mut limits = ManagedLimits::default();
            let mut edit = |src: &str, count: usize, version| -> Result<String> {
                let list = ModelList {
                    config: &cfg,
                    catalog: &catalog,
                    models: &models[..count],
                    selected: Some("p/a"),
                    url: format!("http://127.0.0.1:3330/agent/{client}/v1"),
                };
                let updated = if client == "grok" {
                    grok::edit(src, &list, &mut limits, None)?
                } else {
                    qwen::edit(src, &list, &mut limits, Some(version))?
                };
                limits.saved = std::mem::take(&mut limits.next);
                Ok(updated)
            };
            if client == "grok" {
                let original = edit("", 3, 0)?;
                let mut doc = toml_config::parse(&original)?;
                let model = doc
                    .get_mut("model")
                    .unwrap()
                    .get_mut("crabforge/p/b")
                    .unwrap()
                    .as_object_mut()
                    .unwrap();
                model.insert("context_window".into(), 765432.into());
                model.insert("api_backend".into(), "messages".into());
                let refreshed = edit(&toml_config::render(&original, &doc)?, 3, 0)?;
                let result = toml_config::parse(&edit(&refreshed, 1, 0)?)?;
                let entries = &result["model"];
                assert_eq!(
                    entries["crabforge/p/b"]["context_window"].as_i64(),
                    Some(765432)
                );
                assert_eq!(
                    entries["crabforge/p/b"]["api_backend"].as_str(),
                    Some("messages")
                );
                assert!(entries.get("crabforge/p/c").is_none(), "{result:?}");
            } else {
                let initial = edit("{}", 3, 0)?.replace("\"name\":\"p/b\"", "\"name\":\"custom\"");
                let upgraded = edit(&initial, 3, 1)?;
                let legacy = &json_object(&upgraded)?["modelProviders"]["openai"];
                assert_eq!(legacy.as_array().unwrap().len(), 1);
                assert_eq!(legacy[0]["name"].as_str(), Some("custom"));
                let custom =
                    upgraded.replace("\"displayName\":\"p/b\"", "\"displayName\":\"custom 1.x\"");
                let trimmed = edit(&custom, 1, 1)?;
                let reduced = json_object(&trimmed)?;
                let entries = &reduced["providers"]["crabforge"]["models"];
                assert_eq!(entries.as_array().unwrap().len(), 2);
                assert_eq!(entries[1]["displayName"].as_str(), Some("custom 1.x"));
                let restored = json_object(&edit(&trimmed, 1, 0)?)?;
                assert_eq!(
                    restored["providers"]["crabforge"],
                    reduced["providers"]["crabforge"]
                );
                assert_eq!(
                    restored["modelProviders"]["openai"][0]["name"].as_str(),
                    Some("custom")
                );
            }
        }
        Ok(())
    }

    #[test]
    fn agy_explicit_effort_respects_exact_ids_renames_and_missing_saved_models() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let cfg = config::Config::parse(
            r#"{"providers":[{"id":"p","models":["m","m:low"],
            "model_reasoning_levels":{"m":["low","high"]},
            "endpoints":{"gemini":"http://127.0.0.1:1/v1beta"}}]}"#,
        )?;
        let entry = |cfg: &config::Config, id| -> Result<Value> {
            let (file, selected) = agy::launch(root, cfg, Some(id))?;
            let menu = crate::json::unique_object(&std::fs::read(file.path())?)
                .context("ambiguous model menu")?;
            Ok(menu["customModelsConfig"]["customModels"][&selected[..]].clone())
        };
        let exact = entry(&cfg, "p/m:low")?;
        assert_eq!(exact["modelName"], json!("gemini-api://p/m:low"));
        assert!(exact.get("thinkingLevel").is_none());
        let high = entry(&cfg, "p/m:high")?;
        assert_eq!(high["modelName"], json!("gemini-api://p/m"));
        assert_eq!(high["thinkingLevel"], json!("high"));
        assert!(entry(&cfg, "p/m:medium").is_err());
        let special = config::Config::parse(
            r#"{"providers":[{"id":"models","models":["team's model","team%20model","a..b"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}"#,
        )?;
        assert_eq!(
            entry(&special, "models/team's model")?["modelName"],
            json!("gemini-api://models/models/team%27s%20model")
        );
        assert_eq!(
            entry(&special, "models/a..b")?["modelName"],
            json!("gemini-api://models/models/a%2E%2Eb")
        );
        assert!(entry(&special, "models/team%20model").is_err());
        let renamed = cfg.renamed_model_id("p/m:low", Some("new"))?;
        assert_eq!(
            entry(&renamed, "p/m:low")?["modelName"],
            json!("gemini-api://p/new")
        );
        let mut delisted = cfg.clone();
        delisted.providers[0].model_directory = Some(
            nextjson::from_str(r#"{"fetched_at":1,"available":["m"],"delisted":["m:low"]}"#)
                .map_err(anyhow::Error::msg)?,
        );
        assert!(entry(&delisted, "p/m:low").is_err());
        assert!(entry(&delisted, "m:low").is_err());
        let mut decisions = cfg.clone();
        decisions.providers[0]
            .model_apis
            .insert("m:low".into(), config::ModelApi::Decide);
        assert!(entry(&decisions, "p/m:low").is_err());
        let (file, _) = agy::launch(root, &decisions, Some("p/m"))?;
        let menu = crate::json::unique_object(&std::fs::read(file.path())?)
            .context("ambiguous model menu")?;
        let choices = &menu["customModelsConfig"]["customModels"];
        assert!(choices.get("crabforge/p/m:low").is_none());
        assert!(choices.get("crabforge/m:low").is_none());
        let mut disabled = cfg.clone();
        disabled.disabled_providers.insert("p".into());
        assert!(entry(&disabled, "p/m:high").is_err());
        let saved = root.join("agy-gateway.json");
        let missing = r#"{"model":"p/m:high","effort":""}"#;
        std::fs::write(&saved, missing)?;
        assert!(agy::launch(root, &cfg, None).is_err());
        assert_eq!(std::fs::read_to_string(saved)?, missing);
        Ok(())
    }

    #[test]
    fn grok_effort_changes_follow_the_selected_menu_and_preserve_failed_edits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let file = root.join("custom.toml");
        let input = r#"{"listen":"127.0.0.1:4312","providers":[{"id":"p","models":["m","m:high","simple"],
            "model_reasoning_levels":{"m":["low","high"],"m:high":["low"]},
            "endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}"#;
        config::save(root, &config::snapshot(root)?, input)?;
        let select = |model, effort| {
            install_with_options(
                root,
                Client::Grok,
                Options {
                    model: Some(model),
                    effort,
                    file: Some(&file),
                    ..Default::default()
                },
            )
        };
        assert_eq!(gateway_efforts(root, Client::Grok, "p/m")?, ["low", "high"]);
        select("p/m", Some("high"))?;
        let first = std::fs::read_to_string(&file)?;
        assert_eq!(
            toml_config::parse(&first)?["models"]["default_reasoning_effort"],
            json!("high")
        );
        assert!(select("p/m:high", Some("high")).is_err());
        assert_eq!(std::fs::read_to_string(&file)?, first);
        let refresh = || install(root, Client::Grok, None, Some(&file));
        let narrowed = input.replace(r#"["low","high"]"#, r#"["low"]"#);
        config::save(root, &config::snapshot(root)?, &narrowed)?;
        refresh()?;
        let doc = toml_config::parse(&std::fs::read_to_string(&file)?)?;
        assert_eq!(doc["models"]["default_reasoning_effort"], json!("low"));
        config::save(root, &config::snapshot(root)?, input)?;
        select("p/m", Some("high"))?;
        select("p/m:high", None)?;
        let doc = toml_config::parse(&std::fs::read_to_string(&file)?)?;
        assert_eq!(doc["models"]["default"], json!("crabforge/p/m:high"));
        assert_eq!(doc["models"]["default_reasoning_effort"], json!("low"));
        select("p/simple", None)?;
        let doc = toml_config::parse(&std::fs::read_to_string(&file)?)?;
        assert!(doc["models"].get("default_reasoning_effort").is_none());
        Ok(())
    }

    #[test]
    fn launcher_profiles_reject_inherited_auth_and_ambiguous_model_ids_before_publication()
    -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let cfg = config::Config::parse(
            r#"{"listen":"127.0.0.1:4312","providers":[{"id":"p","models":["m"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}"#,
        )?;
        let missing = std::process::Command::new(root.join("missing"));
        for client in [Client::Grok, Client::Qwen] {
            let (menu, model) = crate::gateway::AgentCatalog::for_launch(&cfg, client.id(), "p/m")?;
            let launch = || {
                launch_profile_for_command(
                    root,
                    &cfg,
                    client,
                    &menu.ids,
                    &model,
                    &menu.protocols,
                    Some(&missing),
                )
            };
            let (home, _) = launch()?;
            let file = home.join(launch::filename(client)?);
            let source = std::fs::read_to_string(&file)?;
            let receipt = std::fs::read_dir(root)?
                .filter_map(Result::ok)
                .find(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(&format!("{}-limits-", client.id()))
                })
                .context("missing launcher ownership receipt")?
                .path();
            let original_receipt = std::fs::read(&receipt)?;
            let invalid = if client == Client::Grok {
                vec![
                    source.replace(
                        "[models]",
                        "[models]\nextra_headers = { Authorization = 'private-fixture' }",
                    ),
                    source.replace(
                        "env_key =",
                        "env_http_headers = { X-Api-Key = 'private-fixture' }\nenv_key =",
                    ),
                    source.replace("env_key =", "model_provider = 'private-fixture'\nenv_key ="),
                    source.replace(
                        "env_key =",
                        "query_params = { access_token = 'private-fixture' }\nenv_key =",
                    ),
                ]
            } else {
                vec![
                    source.replace("\"openai\":[", r#""openai":[{"id":"p/m","envKey":"private-fixture"},"#),
                    source.replace("\"envKey\":", r#""generationConfig":{"customHeaders":{"Authorization":"private-fixture"}},"envKey":"#),
                    source.replace("\"envKey\":", r#""envKey":"private-fixture","envKey":"#),
                    source.replace("\"selectedType\":", r#""apiKey":"private-fixture","selectedType":"#),
                ]
            };
            for input in invalid {
                assert_ne!(input, source);
                std::fs::write(&file, &input)?;
                let error = launch().unwrap_err();
                assert!(!format!("{error:#}").contains("private-fixture"));
                assert!(saved_native_profile(root, &cfg, client, Some(&file), &missing).is_err());
                assert_eq!(std::fs::read_to_string(&file)?, input);
                assert_eq!(std::fs::read(&receipt)?, original_receipt);
                assert!(!home.join("saved").exists());
            }
        }
        Ok(())
    }

    #[test]
    fn saved_native_launch_isolates_personal_providers_and_follows_gateway_renames() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let cfg = config::Config::parse(
            r#"{
            "listen":"127.0.0.1:4312", "providers":[{"id":"local","models":["m","outside"],
            "endpoints":{"chat":"http://127.0.0.1:1/v1"}}], "model_efforts":{"local/m":["low","high"]}
        }"#,
        )?;
        let renamed = cfg.renamed_model_id("local/m", Some("renamed"))?;
        let missing = std::process::Command::new(root.join("missing"));
        let launch = |config: &config::Config, client, path: &Path| {
            saved_native_profile(root, config, client, Some(path), &missing)
        };
        for (client, input, selection) in [
            (
                Client::Grok,
                r#"
                [features]
                campaigns = true
                [models]
                default = "crabforge/local/m"
                default_reasoning_effort = "high"
                [model.personal]
                api_key = "private-fixture"
                [model."crabforge/local/m"]
                base_url = "http://127.0.0.1:4312/agent/grok/v1"
                env_key = "CRABFORGE_GATEWAY_KEY"
                model = "local/m"
                reasoning_efforts = ["high"]
            "#,
                "crabforge/local/renamed",
            ),
            (
                Client::Qwen,
                r#"{
                "security":{"auth":{"selectedType":"openai"}},
                "model":{"name":"local/m","baseUrl":"http://127.0.0.1:4312/agent/qwen/v1"},
                "modelProviders":{"openai":[{"id":"personal","apiKey":"private-fixture"},
                  {"id":"local/m","envKey":"CRABFORGE_GATEWAY_KEY","baseUrl":"http://127.0.0.1:4312/agent/qwen/v1"}]}
            }"#,
                "local/renamed",
            ),
            (
                Client::Qwen,
                r#"{
                "security":{"auth":{"selectedType":"openai"}}, "model":{"name":"crabforge/local/m"},
                "providers":{"personal":{"apiKey":"private-fixture"},"crabforge":{
                  "baseUrl":"http://127.0.0.1:4312/agent/qwen/v1","apiKey":"${CRABFORGE_GATEWAY_KEY}",
                  "model":"local/m","models":[{"model":"local/m"}]}}
            }"#,
                "crabforge/local/renamed",
            ),
        ] {
            let source = root.join("custom file");
            std::fs::write(&source, input)?;
            let (home, selected) = launch(&renamed, client, &source)?;
            assert_eq!(selected, selection);
            let target = home.join(launch::filename(client)?);
            let generated = std::fs::read_to_string(&target)?;
            assert!(!generated.contains("private-fixture") && !generated.contains("outside"));
            if client == Client::Grok {
                let doc = toml_config::parse(&generated)?;
                assert_eq!(doc["models"]["default_reasoning_effort"], json!("high"));
                assert_eq!(doc["features"]["campaigns"], json!(false));
            } else {
                assert_eq!(json_object(&generated)?["model"]["name"], json!(selection));
            }
            let another = root.join("another file");
            std::fs::write(&another, input)?;
            assert_ne!(launch(&cfg, client, &another)?.0, home);
            let mut disabled = renamed.clone();
            disabled.disabled_providers.insert("local".into());
            assert!(launch(&disabled, client, &source).is_err());
            assert_eq!(std::fs::read_to_string(&source)?, input);
            for bad in [
                input.replace(":4312/", ":4313/"),
                input.replace("CRABFORGE_GATEWAY_KEY", "PERSONAL_KEY"),
            ] {
                std::fs::write(&source, bad)?;
                assert!(launch(&renamed, client, &source).is_err());
                assert_eq!(std::fs::read_to_string(&target)?, generated);
            }
        }
        Ok(())
    }

    #[test]
    #[cfg(any(unix, windows))]
    fn gateway_homes_reject_redirects_into_personal_profiles() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        std::fs::create_dir(root.join("personal"))?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("personal"), root.join("agents"))?;
        #[cfg(windows)]
        assert!(
            std::process::Command::new("cmd.exe")
                .current_dir(root)
                .args(["/d", "/c", "mklink", "/J", "agents", "personal"])
                .output()?
                .status
                .success()
        );
        assert!(gemini_home(root).is_err());
        let cfg = config::Config::parse(
            r#"{"listen":"127.0.0.1:4312","providers":[{"id":"p","models":["m"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}"#,
        )?;
        for client in [Client::Qwen, Client::Grok] {
            let (menu, selected) =
                crate::gateway::AgentCatalog::for_launch(&cfg, client.id(), "p/m")?;
            assert!(
                launch_profile(root, &cfg, client, &menu.ids, &selected, &menu.protocols).is_err()
            );
        }
        assert!(std::fs::read_dir(root.join("personal"))?.next().is_none());
        Ok(())
    }

    #[test]
    fn qwen_launcher_uses_the_selected_command_to_choose_its_profile_format() -> Result<()> {
        let root = tempfile::tempdir()?;
        let cfg = config::Config::parse(
            r#"{"listen":"127.0.0.1:4312","providers":[{"id":"local","models":["m"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}"#,
        )?;
        let (catalog, model) = crate::gateway::AgentCatalog::for_launch(&cfg, "qwen", "local/m")?;
        for (banner, expected) in [("v1.0.0-rc.2", "crabforge/local/m"), ("0.30.0", "local/m")] {
            #[cfg(windows)]
            let mut command = std::process::Command::new("cmd.exe");
            #[cfg(windows)]
            command.args(["/d", "/c", "echo", banner]);
            #[cfg(unix)]
            let mut command = std::process::Command::new("sh");
            #[cfg(unix)]
            command.args(["-c", "echo \"$1\" >&2", "qwen", banner]);
            let (_, selected) = launch_profile_for_command(
                root.path(),
                &cfg,
                Client::Qwen,
                &catalog.ids,
                &model,
                &catalog.protocols,
                Some(&command),
            )?;
            assert_eq!(selected, expected);
        }
        Ok(())
    }

    #[test]
    fn qwen_upgrades_managed_entries_and_keeps_manual_values_and_annotations() -> Result<()> {
        let mut cfg = config::Config::parse(
            r#"{
            "providers":[{"id":"p","models":["m","n"],"endpoints":{"chat":"https://example.org/v1"},
            "outputs":{"m":32768,"n":150000},
            "catalog_specs":{"m":{"context_window":250000,"modalities":{"input":["image","pdf"]}}}}],
            "model_efforts":{"p/m":["high","low"]},"agent_windows":{"qwen":{"p/n":128000}},"agent_compact_pct":{"qwen":65}
        }"#,
        )?;
        let models = ["p/m".to_owned(), "p/n".to_owned()];
        let mut limits = ManagedLimits::default();
        let mut refresh = |cfg: &config::Config, source: &str, version| -> Result<String> {
            let catalog = crate::gateway::agent_protocols(cfg, &cfg.resolved_groups(), "qwen")?;
            let list = ModelList {
                config: cfg,
                catalog: &catalog,
                models: &models,
                selected: Some("p/n"),
                url: "http://127.0.0.1:9789/agent/qwen/v1".into(),
            };
            let text = qwen::edit(source, &list, &mut limits, version)?;
            limits.saved = std::mem::take(&mut limits.next);
            Ok(text)
        };
        let initial = "\u{feff}// settings\n{\"context\":{\"keep\":true},\"modelProviders\":{\"openai\":[/* business */{\"id\":\"work\"}]}}\n";
        let first = refresh(&cfg, initial, None)?;
        let old = json_object(&first)?;
        assert_eq!(old["model"]["name"], json!("p/n"));
        assert_eq!(old["context"]["autoCompactThreshold"].as_f64(), Some(0.65));
        let rows = &old["modelProviders"]["openai"];
        assert_eq!(
            rows[1]["generationConfig"]["modalities"],
            json!({"image":true,"pdf":true})
        );
        assert_eq!(
            rows[2]["generationConfig"]["contextWindowSize"],
            json!(128000)
        );
        assert_eq!(rows[1]["envKey"], json!(GATEWAY_KEY_ENV));
        assert!(!first.contains("maxOutputTokens"));
        assert_eq!(refresh(&cfg, &first, Some(0))?, first);
        cfg.agent_compact_pct.insert("qwen".into(), 100);
        let second = refresh(&cfg, &first, Some(0))?;
        assert_eq!(
            json_object(&second)?["context"]["autoCompactThreshold"].as_f64(),
            Some(1.)
        );
        let modern = refresh(&cfg, &second, Some(1))?;
        assert!(modern.starts_with("\u{feff}// settings") && modern.contains("/* business */"));
        let new = json_object(&modern)?;
        assert_eq!(new["modelProviders"]["openai"], json!([{"id":"work"}]));
        assert_eq!(new["context"], json!({"keep":true}));
        assert!(new["model"].get("baseUrl").is_none());
        assert_eq!(new["model"]["name"], json!("crabforge/p/n"));
        let p = &new["providers"]["crabforge"];
        assert_eq!(p["model"], json!("p/n"));
        assert_eq!(p["apiKey"], json!("${CRABFORGE_GATEWAY_KEY}"));
        assert_eq!(
            p["models"][0]["capabilities"]["thinking"]["supportedEffortLevels"],
            json!(["low", "high"])
        );
        assert_eq!(p["models"][0]["capabilities"]["vision"], json!(true));
        assert_eq!(p["models"][0]["maxOutputTokens"], json!(32768));
        assert_eq!(p["models"][1]["maxOutputTokens"], json!(128000));
        let edited = modern
            .replace("32768", "12000")
            .replace("\"contextWindow\":128000", "\"contextWindow\":123456")
            .replace("\"vision\":true", "\"vision\":false");
        let edited = refresh(&cfg, &edited, None)?;
        let current = json_object(&edited)?;
        let entries = &current["providers"]["crabforge"]["models"];
        assert_eq!(entries[0]["maxOutputTokens"], json!(12000));
        assert_eq!(entries[1]["maxOutputTokens"], json!(123456));
        assert_eq!(refresh(&cfg, &edited, None)?, edited);
        let provider = &mut cfg.providers[0];
        provider.outputs.clear();
        provider
            .model_reasoning_levels
            .insert("m".into(), vec!["extra_high".into(), "light".into()]);
        provider
            .catalog_specs
            .get_mut("m")
            .unwrap()
            .modalities
            .as_mut()
            .unwrap()
            .input = vec!["text".into()];
        let changed = json_object(&refresh(&cfg, &edited, Some(1))?)?;
        assert_eq!(
            changed["providers"]["crabforge"]["models"][0]["maxOutputTokens"],
            json!(12000)
        );
        assert!(
            changed["providers"]["crabforge"]["models"][1]
                .get("maxOutputTokens")
                .is_none()
        );
        let capabilities = &changed["providers"]["crabforge"]["models"][0]["capabilities"];
        assert_eq!(capabilities["vision"], json!(false));
        assert_eq!(
            capabilities["thinking"]["supportedEffortLevels"],
            json!(["low", "xhigh"])
        );
        assert_eq!(
            changed["providers"]["crabforge"]["models"][1]["contextWindow"],
            json!(123456)
        );
        let manual = first.replace("0.65", "0.42");
        let kept = refresh(&cfg, &manual, Some(0))?;
        assert_eq!(
            json_object(&kept)?["context"]["autoCompactThreshold"].as_f64(),
            Some(0.42)
        );
        Ok(())
    }

    #[test]
    fn client_catalogs_refresh_limits_and_keep_manual_edits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let save = |size: u32| {
            config::save(root, &config::snapshot(root)?, &json!({"providers":[
            {"id":"api","models":["a","b"],"contexts":{"*":size,"b":8000},"outputs":{"a":3000,"b":1000},"endpoints":{"chat":"https://example.org/v1"}}
        ],"groups":{"work":["api/a","api/b"]}}).to_string())
        };
        save(16000)?;
        let path = root.join("opencode.jsonc");
        let install_catalog = || install(root, Client::Opencode, None, Some(&path));
        install_catalog()?;
        let read = || -> Result<Value> {
            Ok(
                json_object(&std::fs::read_to_string(&path)?)?["providers"]["crabforge"]["models"]
                    .clone(),
            )
        };
        assert_eq!(
            read()?["group/work"]["limit"],
            json!({"context":16000,"output":1000})
        );
        let annotated = std::fs::read_to_string(&path)?.replace(
            "\"context\":16000,\"output\":1000",
            "\"output\":1000, /* retain this comment */ \"context\":16000",
        );
        assert!(annotated.contains("retain this comment"));
        std::fs::write(&path, annotated)?;
        save(32000)?;
        install_catalog()?;
        assert_eq!(read()?["group/work"]["limit"]["context"], json!(32000));
        assert!(std::fs::read_to_string(&path)?.contains("retain this comment"));
        let cfg = config::load(root)?;
        let catalog = native_protocols(&cfg, &cfg.resolved_groups())?;
        let pi = crate::agents::pi_model(
            "group/work",
            "http://localhost",
            "openai-completions",
            catalog.get("group/work"),
            "pi",
        );
        let row = nextjson::to_value(&pi).unwrap();
        assert_eq!(row["contextWindow"], json!(32000));
        assert_eq!(row["maxTokens"], json!(1000));
        let custom = std::fs::read_to_string(&path)?.replace("32000", "18000");
        std::fs::write(&path, &custom)?;
        save(64000)?;
        install_catalog()?;
        assert_eq!(std::fs::read_to_string(&path)?, custom);
        Ok(())
    }

    #[test]
    fn harness_limits_refresh_both_file_formats_and_retain_custom_fields() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let provider = |window: u32, output: u32| {
            config::save(root,&config::snapshot(root)?,&json!({
            "providers":[{"id":"api","models":["m"],"contexts":{"m":90000},"outputs":{"m":output},"endpoints":{"chat":"http://localhost:12345/v1"}}],
            "agent_windows":{"dsh":{"api/m":window}}
        }).to_string())
        };
        for (file, initial) in [
            ("cordis.patch.yml", "- id: unrelated\n"),
            ("settings.yaml", "theme: dark\n"),
        ] {
            let path = root.join(file);
            std::fs::write(&path, initial)?;
            let apply = || -> Result<String> {
                install(root, Client::Dsh, None, Some(&path))?;
                Ok(std::fs::read_to_string(&path)?)
            };
            provider(65000, 7000)?;
            let first = apply()?;
            assert!(
                first.contains("contextWindow: 65000") && first.contains("maxTokens: 7000"),
                "{first}"
            );
            assert_eq!(first, apply()?);
            std::fs::write(&path, first.replace("7000", "6000"))?;
            provider(81000, 10000)?;
            let second = apply()?;
            assert!(
                second.contains("contextWindow: 81000") && second.contains("maxTokens: 6000"),
                "{second}"
            );
            assert_eq!(second, apply()?);
        }
        Ok(())
    }

    #[test]
    fn refreshes_the_generated_open_code_catalog() -> Result<()> {
        let models = ["api/new".into()];
        let root = "http://127.0.0.1:3330/agent/opencode";
        let (source, _) = edit_opencode(
            "{}",
            &opencode_provider(root, &["api/old".into()]),
            None,
            None,
        )?;
        let provider = opencode_provider(root, &models);
        let (updated, _) = edit_opencode(&source, &provider, Some("api/new"), None)?;
        let config = json_object(&updated)?;
        assert_eq!(
            config["providers"]["crabforge"],
            opencode_provider(root, &models)
        );
        assert_eq!(config["model"], json!("crabforge/api/new"));
        let unrelated = source.replace(root, "https://example.invalid");
        let error = edit_opencode(&unrelated, &provider, None, None).unwrap_err();
        assert_eq!(
            error.to_string(),
            "the Crabforge provider points to a different endpoint"
        );
        Ok(())
    }
}
