use crate::{config, gateway::native_protocols, native_settings, project_mcp::jsonc};
use anyhow::{Context, Result, bail, ensure};
use nextjson::{
    Map, Value,
    formats::{Format, Json5},
    json,
};
use std::{
    env,
    io::ErrorKind,
    net::SocketAddr,
    path::{Path, PathBuf},
};
use toml_edit::{DocumentMut, value};

mod dsh;

pub const GATEWAY_KEY_ENV: &str = "CRABFORGE_GATEWAY_KEY";
const OPENCODE_PACKAGE: &str = "@opencode/ai/providers/openai-compatible";
const OPENCODE_SCHEMA: &str = "https://opencode.ai/config.json";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Client {
    Opencode,
    Codex,
    Claude,
    Dsh,
}

impl Client {
    pub fn parse(name: &str) -> Result<Self> {
        Ok(match name {
            "opencode" => Self::Opencode,
            "codex" => Self::Codex,
            "claude" => Self::Claude,
            "dsh" => Self::Dsh,
            _ => bail!("unsupported client configuration target"),
        })
    }

    fn id(self) -> &'static str {
        match self {
            Self::Opencode => "opencode",
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Dsh => "dsh",
        }
    }

    fn default_path(self) -> Result<PathBuf> {
        let home = || {
            env_path(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .context("cannot locate the user configuration directory")
        };
        Ok(match self {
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

pub fn gateway_root(mut address: SocketAddr, client: &str) -> String {
    address.set_ip(match address.ip() {
        std::net::IpAddr::V4(ip) if ip.is_unspecified() => std::net::Ipv4Addr::LOCALHOST.into(),
        std::net::IpAddr::V6(ip) if ip.is_unspecified() => std::net::Ipv6Addr::LOCALHOST.into(),
        ip => ip,
    });
    format!("http://{address}/agent/{client}")
}

pub fn opencode_provider(root: &str, models: &[String]) -> Value {
    let models: Map = models
        .iter()
        .map(|id| (id.clone(), json!({"name":id})))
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
    json!({
        "slug":model, "display_name":model, "supported_reasoning_levels":[],
        "shell_type":"unified_exec", "visibility":"list", "supported_in_api":true,
        "priority":priority,
        "base_instructions":"You are a coding assistant. Use the available tools when needed to complete the user's task.",
        "default_reasoning_summary":"none", "support_verbosity":false,
        "truncation_policy":{"mode":"bytes","limit":10000},
        "experimental_supported_tools":[], "use_responses_lite":false,
    })
}

pub fn install(
    data: &Path,
    client: Client,
    model: Option<&str>,
    file: Option<&Path>,
) -> Result<PathBuf> {
    let config = config::load(data)?;
    ensure!(
        config.listen.port() != 0,
        "save a fixed gateway port before configuring a client"
    );
    let groups = config.resolved_groups();
    let hidden = config.unlisted_model_ids(&groups);
    let mut models = groups.listed_refs(&config);
    models.extend(config.providers.iter().flat_map(|provider| {
        provider
            .models
            .iter()
            .filter(|name| !provider.delisted(name))
            .map(|name| format!("{}/{name}", provider.id))
    }));
    models.retain(|id| !hidden.contains(id));
    let mut seen = std::collections::HashSet::new();
    models.retain(|id| seen.insert(id.clone()));
    ensure!(!models.is_empty(), "the gateway has no listed models");
    if let Some(model) = model {
        ensure!(
            models.iter().any(|id| id == model),
            "select a listed gateway model by its full ID"
        );
    }
    let file = match file {
        Some(file) => file.to_owned(),
        None => client.default_path()?,
    };
    let file = native_settings::path(&file)?;
    let _lock = native_settings::lock(data)?;
    let before = native_settings::read(&file)?;
    let root = gateway_root(config.listen, client.id());
    let updated = match client {
        Client::Opencode => {
            edit_opencode(before.as_deref().unwrap_or("{}\n"), &root, &models, model)?
        }
        Client::Claude => {
            let protocols = native_protocols(&config, &groups)?;
            let translated = models.iter().any(|id| {
                !protocols
                    .get(id)
                    .is_some_and(|protocol| protocol.messages_natively())
            });
            edit_claude(
                before.as_deref().unwrap_or("{}\n"),
                &root,
                &models,
                model,
                translated,
            )?
        }
        Client::Codex => edit_codex(&file, before.as_deref(), &root, &models, model)?,
        Client::Dsh => dsh::edit(
            &file,
            before
                .as_deref()
                .context("select an existing DeepSeek Harness configuration file")?,
            &root,
            &models,
        )?,
    };
    if before.as_deref() != Some(&updated) {
        native_settings::write(&file, before.as_deref(), Some(&updated))?;
    }
    Ok(native_settings::conventional_path(&file))
}

fn json_object(source: &str) -> Result<Value> {
    jsonc::parse(source, &[])?;
    Json5
        .decode(source.trim_start_matches('\u{feff}').as_bytes())
        .map_err(anyhow::Error::msg)
}

fn edit_opencode(
    source: &str,
    root: &str,
    models: &[String],
    model: Option<&str>,
) -> Result<String> {
    let value = json_object(source)?;
    ensure!(
        value.pointer("/provider/crabforge").is_none(),
        "this file already defines a legacy Crabforge provider"
    );
    let provider = opencode_provider(root, models);
    let existing =
        jsonc::parse(source, &["providers"])?.and_then(|parent| parent.value(source, "crabforge"));
    if let Some(existing) = existing {
        let old = json_object(existing)?;
        let old_ids: Vec<_> = old
            .get("models")
            .and_then(Value::as_object)
            .context("the Crabforge provider has custom settings")?
            .keys()
            .map(str::to_owned)
            .collect();
        let old_root = old
            .pointer("/settings/baseURL")
            .and_then(Value::as_str)
            .and_then(|url| url.strip_suffix("/agent/opencode/v1"))
            .and_then(|origin| origin.strip_prefix("http://"))
            .and_then(|address| address.parse::<SocketAddr>().ok())
            .context("the Crabforge provider has a custom endpoint")?;
        ensure!(
            old == opencode_provider(&gateway_root(old_root, "opencode"), &old_ids),
            "the Crabforge provider has custom settings; merge it in OpenCode"
        );
    }
    let mut text = source.to_owned();
    if value.get("$schema").is_none() {
        text = jsonc::set(&text, &[], "$schema", json!(OPENCODE_SCHEMA))?;
    }
    if existing.is_none() || value.pointer("/providers/crabforge") != Some(&provider) {
        text = jsonc::set(&text, &["providers"], "crabforge", provider)?;
    }
    if let Some(model) = model {
        let selected = json!(format!("crabforge/{model}"));
        if value.get("model") != Some(&selected) {
            text = jsonc::set(&text, &[], "model", selected)?;
        }
    }
    Ok(text)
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
    ensure!(
        [
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "ANTHROPIC_CUSTOM_HEADERS",
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDE_CODE_USE_VERTEX",
            "CLAUDE_CODE_USE_FOUNDRY",
            "CLAUDE_CODE_USE_MANTLE",
            "CLAUDE_CODE_USE_AWS"
        ]
        .into_iter()
        .all(|key| env.and_then(|env| env.get(key)).is_none())
            && value.get("apiKeyHelper").is_none(),
        "Claude Code already has credential or provider settings in this file; use a separate settings file or the Crabforge launcher"
    );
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

pub const CLAUDE_TRANSLATION_ENV: [(&str, &str); 2] = [
    ("CLAUDE_CODE_EFFORT_LEVEL", "auto"),
    ("CLAUDE_CODE_DISABLE_THINKING", "1"),
];

fn edit_codex(
    file: &Path,
    before: Option<&str>,
    root: &str,
    models: &[String],
    model: Option<&str>,
) -> Result<String> {
    const MANAGED: &str = "# Crabforge gateway profile\n";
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
        before.is_none_or(|text| text.starts_with(MANAGED)),
        "this Codex profile already exists and is managed outside Crabforge"
    );
    let mut doc: DocumentMut = before.map(str::parse).transpose()?.unwrap_or_default();
    let selected = model
        .or_else(|| {
            doc.get("model")
                .and_then(|value| value.as_str())
                .filter(|id| models.iter().any(|model| model == id))
        })
        .unwrap_or(&models[0]);
    doc["model"] = value(selected.to_owned());
    if before.is_none() {
        doc["model_provider"] = value("crabforge");
        doc["model_reasoning_summary"] = value("none");
        doc["web_search"] = value("disabled");
        doc["features"]["tool_search"] = value(false);
        doc["features"]["multi_agent"] = value(false);
        let provider = &mut doc["model_providers"]["crabforge"];
        provider["name"] = value("Crabforge");
        provider["wire_api"] = value("responses");
        provider["env_key"] = value(GATEWAY_KEY_ENV);
    } else {
        let provider = doc
            .get("model_providers")
            .and_then(|providers| providers.get("crabforge"));
        ensure!(
            doc.get("model_provider").and_then(|item| item.as_str()) == Some("crabforge")
                && provider
                    .and_then(|table| table.get("wire_api"))
                    .and_then(|item| item.as_str())
                    == Some("responses")
                && provider
                    .and_then(|table| table.get("env_key"))
                    .and_then(|item| item.as_str())
                    == Some(GATEWAY_KEY_ENV)
                && provider
                    .and_then(|table| table.get("base_url"))
                    .and_then(|item| item.as_str())
                    .is_some_and(|url| url == format!("{root}/v1")
                        || url
                            .strip_prefix("http://")
                            .and_then(|url| url.strip_suffix("/agent/codex/v1"))
                            .is_some_and(|addr| addr.parse::<SocketAddr>().is_ok())),
            "this Codex profile uses custom provider settings"
        );
    }
    doc["model_providers"]["crabforge"]["base_url"] = value(format!("{root}/v1"));
    let catalog: Vec<_> = models
        .iter()
        .enumerate()
        .map(|(index, model)| codex_model(model, index + 1))
        .collect();
    let catalog =
        nextjson::to_string_pretty(&json!({"models":catalog})).map_err(anyhow::Error::msg)?;
    // Publish the catalog first at a content-specific path. Readers of the previous
    // profile can keep using its catalog while the profile itself is replaced.
    use sha2::{Digest, Sha256};
    let catalog_path = native_settings::path(&file.with_file_name(format!(
        "crabforge-models-{}.json",
        hex::encode(Sha256::digest(catalog.as_bytes()))
    )))?;
    match native_settings::read(&catalog_path)? {
        Some(old) => ensure!(old == catalog, "the Codex catalog file was modified"),
        None => native_settings::write(&catalog_path, None, Some(&catalog))?,
    }
    doc["model_catalog_json"] = value(
        native_settings::conventional_path(&catalog_path)
            .to_str()
            .context("Codex catalog path must be UTF-8")?,
    );
    if before.is_some() {
        Ok(doc.to_string())
    } else {
        Ok(format!("{MANAGED}{doc}"))
    }
}
