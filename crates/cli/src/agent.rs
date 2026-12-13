use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use crabforge_core::agents::{gateway_command, omp_catalog, omp_profiles, pi_model};
use crabforge_core::client_setup::{
    CLAUDE_TRANSLATION_ENV, GATEWAY_KEY_ENV, claude_picker, codex_catalog_entry, gateway_root,
    opencode_catalog,
};
use crabforge_core::gateway::{AgentCatalog, NativeProtocols};
use crabforge_core::{config, toml_config};
use nextjson::{Map, Value, json};
mod crush;
mod kimi;
mod nanobot;
mod native;
mod pi;
mod vibe;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum Agent {
    Codex,
    Copilot,
    Crush,
    Claude,
    Deveco,
    #[value(alias = "gemini-cli")]
    Gemini,
    Kimi,
    #[value(alias = "mimo")]
    Mimocode,
    Nanobot,
    Mu,
    Omo,
    Omp,
    Opencode,
    #[value(name = "prime-agent")]
    Prime,
    Pi,
    Goose,
    Grok,
    #[value(alias = "agy")]
    Antigravity,
    Qwen,
    Vibe,
}

impl Agent {
    pub(crate) fn omp_profiles(dir: &Path) -> Result<()> {
        for profile in omp_profiles::list(dir, &omp_profiles::installed()?)? {
            let state = if profile.active {
                "active"
            } else {
                "available"
            };
            println!("{}\t{state}\t{}", profile.name, profile.directory.display());
        }
        Ok(())
    }
    pub(crate) fn launch(
        self,
        dir: &Path,
        model: Option<&str>,
        saved: bool,
        profile: Option<&str>,
        web_run: Option<crabforge_core::client_setup::CodexWebRun>,
        args: Vec<OsString>,
    ) -> Result<()> {
        ensure!(
            profile.is_none()
                || matches!(self, Self::Omp)
                || saved && matches!(self, Self::Codex | Self::Claude),
            "--profile requires Oh My Pi or a saved Codex or Claude Code launch"
        );
        ensure!(
            web_run.is_none() || matches!(self, Self::Codex),
            "--web-run applies to Codex"
        );
        if matches!(self, Self::Antigravity) {
            return native::agy(dir, model, saved, &args);
        }
        if matches!(self, Self::Pi | Self::Mu | Self::Omo | Self::Prime) {
            pi::check_arguments(&args)?;
        }
        if matches!(self, Self::Gemini) {
            native::check_gemini(&args)?;
        }
        ensure!(
            !saved || matches!(self, Self::Claude | Self::Codex),
            "--saved applies to Antigravity CLI, Claude Code and Codex"
        );
        let cfg = config::load(dir)?;
        ensure!(
            cfg.listen.port() != 0,
            "configure a fixed gateway port to launch an agent from the CLI"
        );
        let binary = match self {
            Self::Codex => "codex",
            Self::Copilot => "copilot",
            Self::Crush => "crush",
            Self::Claude => "claude",
            Self::Deveco => "deveco",
            Self::Gemini => "gemini",
            Self::Mimocode => "mimo",
            Self::Kimi => "kimi",
            Self::Nanobot => "nanobot",
            Self::Mu => "mu",
            Self::Omo => "omo",
            Self::Omp => "omp",
            Self::Opencode => "opencode",
            Self::Prime => "prime-agent",
            Self::Pi => "pi",
            Self::Goose => "goose",
            Self::Grok => "grok",
            Self::Antigravity => unreachable!(),
            Self::Qwen => "qwen",
            Self::Vibe => "vibe",
        };
        let agent_id = if matches!(self, Self::Mimocode) {
            "mimocode"
        } else {
            binary
        };
        let root = gateway_root(cfg.listen, agent_id);
        let (menu, selected, saved_settings) = if saved {
            use crabforge_core::client_setup::{Client, saved_launch};
            saved_launch(dir, &cfg, Client::parse(agent_id)?, profile)?
        } else {
            let model = model.context("a gateway model ID is required for this client")?;
            let (menu, selected) = AgentCatalog::for_launch(&cfg, agent_id, model)?;
            (menu, selected, None)
        };
        let AgentCatalog {
            ids,
            protocols: catalog,
        } = menu;
        let model = selected.as_str();
        let key = config::token(dir)?;
        let mut command = gateway_command(agent_id)?;
        native::gateway_environment(&mut command, &cfg, &root)?;
        let mut args = args;
        let claude_custom = if matches!(self, Self::Claude) {
            let custom = native::claude_settings(&mut args)?;
            ensure!(
                !saved || custom.is_none(),
                "--settings conflicts with a saved Claude Code launch"
            );
            saved_settings.or(custom)
        } else {
            None
        };
        let mut args = args.into_iter();
        let mut session_guard = None;
        let claude_settings;
        let nanobot_config;
        let opencode_config;
        let mut codex_catalog;
        let mut crush_server = None;
        match self {
            Self::Gemini => {
                ensure!(
                    cfg.listen.ip().is_loopback() || cfg.listen.ip().is_unspecified(),
                    "Gemini CLI requires a loopback gateway for HTTP"
                );
                ensure!(
                    !model.contains("..") && !model.contains(['?', '&', '#', '%', '\\']),
                    "Gemini CLI cannot address this model ID. Assign a gateway alias."
                );
                let home = std::path::absolute(dir.join("agents/gemini"))?;
                fs::create_dir_all(&home)?;
                // The CLI creates .gemini under this root. Keep Google sign-in,
                // Antigravity settings and the user's .env out of the launch.
                command
                    .env("GEMINI_CLI_HOME", home)
                    .env("GEMINI_CLI_AUTH_OVERRIDE", "gemini-api-key")
                    .env("GOOGLE_GENAI_USE_GCA", "false")
                    .env("GOOGLE_GENAI_USE_VERTEXAI", "false")
                    .env("GOOGLE_GENAI_API_VERSION", "v1beta")
                    .env("GEMINI_CLI_CUSTOM_HEADERS", "")
                    .env("GEMINI_API_KEY_AUTH_MECHANISM", "x-goog-api-key")
                    .env("GEMINI_API_KEY", key)
                    .env("GOOGLE_GEMINI_BASE_URL", root);
                // The Google SDK treats these prefixes as resource names.
                if model.starts_with("models/") || model.starts_with("tunedModels/") {
                    command.args(["--model", &format!("models/{model}")]);
                } else {
                    command.args(["--model", model]);
                }
            }
            Self::Opencode | Self::Deveco | Self::Mimocode => {
                let selected = format!("crabforge/{model}");
                let (variable, profile) = if matches!(self, Self::Opencode) {
                    command.arg("--standalone");
                    (
                        "OPENCODE_CONFIG",
                        json!({
                        "model":selected, "agents":{"title":{"model":selected}},
                         "providers":{"crabforge":opencode_catalog(&root, &ids, &catalog)}
                        }),
                    )
                } else {
                    let models = ids
                        .into_iter()
                        .map(|id| (id.clone(), json!({"name":id})))
                        .collect::<Map>();
                    let variable = if matches!(self, Self::Mimocode) {
                        "MIMOCODE_CONFIG"
                    } else {
                        "DEVECO_CONFIG"
                    };
                    (
                        variable,
                        json!({
                            "model":selected, "small_model":selected,
                            "provider":{"crabforge":{
                                "npm":"@ai-sdk/openai-compatible", "name":"Crabforge",
                                "options":{"baseURL":format!("{root}/v1"), "apiKey":"{env:CRABFORGE_GATEWAY_KEY}"}, "models":models
                            }}
                        }),
                    )
                };
                let home = std::path::absolute(dir.join("agents").join(agent_id))?;
                fs::create_dir_all(&home)?;
                opencode_config = tempfile::Builder::new()
                    .prefix("gateway-")
                    .suffix(".json")
                    .tempfile_in(home)?;
                opencode_config
                    .as_file()
                    .write_all(&nextjson::to_vec(&profile).map_err(anyhow::Error::msg)?)?;
                command
                    .env(variable, opencode_config.path())
                    .env(GATEWAY_KEY_ENV, key);
            }
            Self::Crush => {
                crush::configure(&mut command, dir, &root, model, ids, &catalog)?;
                command.env("CRABFORGE_GATEWAY_KEY", key);
                if args
                    .as_slice()
                    .first()
                    .is_some_and(|a| a == "run" || a == "r")
                {
                    crush_server = Some(crush::RunServer::start(&mut command)?);
                    command.arg(args.next().unwrap()).args([
                        "--model",
                        &format!("crabforge/{model}"),
                        "--small-model",
                        &format!("crabforge/{model}"),
                    ]);
                }
            }
            Self::Codex => {
                native::check_codex(args.as_slice())?;
                if saved {
                    command.args(["-p", profile.unwrap_or("crabforge")]);
                }
                command.env("CRABFORGE_GATEWAY_KEY", key).args([
                    "-c",
                    "model_provider=\"crabforge\"",
                    "-c",
                    "model_providers.crabforge.name=\"Crabforge\"",
                    "-c",
                    "model_providers.crabforge.wire_api=\"responses\"",
                    "-c",
                    "model_providers.crabforge.env_key=\"CRABFORGE_GATEWAY_KEY\"",
                    "-c",
                    &format!("model_providers.crabforge.base_url=\"{root}/v1\""),
                ]);
                let info = catalog[model];
                if !saved && (!info.responds_natively() || web_run.is_some()) {
                    // Known model names can otherwise enable Responses Lite and
                    // hosted tools from Codex's bundled catalog.
                    codex_catalog = tempfile::NamedTempFile::new()?;
                    let catalog = json!({"models":[codex_catalog_entry(model, 1, info)]});
                    codex_catalog
                        .write_all(&nextjson::to_vec(&catalog).map_err(anyhow::Error::msg)?)?;
                    let path = codex_catalog
                        .path()
                        .to_str()
                        .context("Codex model catalog path is not UTF-8")?;
                    command.args([
                        "-c",
                        &format!("model_catalog_json={}", json!(path)),
                        "-c",
                        "model_reasoning_summary=\"none\"",
                        "-c",
                        "features.tool_search=false",
                        "-c",
                        "features.multi_agent=false",
                    ]);
                    web_run
                        .unwrap_or(crabforge_core::client_setup::CodexWebRun::Off)
                        .configure(&mut command);
                } else if !saved && let Some(window) = info.context_window() {
                    command.args(["-c", &format!("model_context_window={window}")]);
                }
                if !saved && let Some(limit) = info.compact_at() {
                    command.args(["-c", &format!("model_auto_compact_token_limit={limit}")]);
                }
            }
            Self::Copilot => {
                command
                    .env(
                        "COPILOT_HOME",
                        std::path::absolute(dir.join("agents/copilot"))?,
                    )
                    .env("COPILOT_PROVIDER_TYPE", "openai")
                    .env("COPILOT_PROVIDER_WIRE_API", "completions")
                    .env("COPILOT_PROVIDER_TRANSPORT", "http")
                    .env("COPILOT_PROVIDER_BASE_URL", format!("{root}/v1"))
                    .env("COPILOT_PROVIDER_API_KEY", key)
                    .env("COPILOT_PROVIDER_WIRE_MODEL", model)
                    .env_remove("COPILOT_PROVIDER_MODEL_ID")
                    .env_remove("COPILOT_PROVIDERS_CONFIG")
                    .env_remove("COPILOT_PROVIDER_API_KEY_COMMAND")
                    .env_remove("COPILOT_PROVIDER_BEARER_TOKEN")
                    .env_remove("COPILOT_PROVIDER_HEADERS");
            }
            Self::Claude => {
                let info = catalog[model];
                for (name, value) in [
                    ("CLAUDE_CODE_MAX_CONTEXT_TOKENS", info.context_window()),
                    (
                        "CLAUDE_CODE_AUTO_COMPACT_WINDOW",
                        info.compact_at().map(|n| n.clamp(100_000, 1_000_000)),
                    ),
                    (
                        "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE",
                        cfg.agent_compact_pct.get("claude").copied().map(u32::from),
                    ),
                ] {
                    if !saved
                        && let Some(value) = value
                        && std::env::var_os(name).is_none()
                    {
                        command.env(name, value.to_string());
                    }
                }
                if !info.messages_natively() {
                    for (key, default) in CLAUDE_TRANSLATION_ENV {
                        if std::env::var_os(key).is_none() {
                            command.env(key, default);
                        }
                    }
                }
                command
                    // Claude reapplies project env on trust, edits and /cd. Use
                    // its host routing contract so those changes cannot replace
                    // the process credential or select another cloud provider.
                    .env("CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST", "1")
                    .env("ANTHROPIC_BASE_URL", &root)
                    .env("ANTHROPIC_AUTH_TOKEN", &key)
                    .env("ANTHROPIC_DEFAULT_MODEL", model)
                    .env("ANTHROPIC_CUSTOM_MODEL_OPTION", model)
                    .env_remove("ANTHROPIC_CUSTOM_MODEL_OPTION_NAME")
                    .env_remove("ANTHROPIC_CUSTOM_MODEL_OPTION_DESCRIPTION")
                    .env_remove("ANTHROPIC_CUSTOM_MODEL_OPTION_SUPPORTED_CAPABILITIES")
                    .env("CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY", "1");
                if cfg.mcp_router {
                    command.env(GATEWAY_KEY_ENV, key);
                }
                {
                    // Discovery filters out IDs that don't contain Claude or Anthropic.
                    // Use the full gateway catalog so translated providers appear as well.
                    let mut settings = claude_custom.unwrap_or_else(|| json!({}));
                    let fields = settings.as_object_mut().expect("validated Claude settings");
                    if !fields.contains_key("modelPicker") {
                        fields.insert("modelPicker".into(), claude_picker(&ids));
                    }
                    // Older clients also need the endpoint at CLI precedence.
                    if !fields.contains_key("env") {
                        fields.insert("env".into(), json!({}));
                    }
                    fields
                        .get_mut("env")
                        .and_then(nextjson::Value::as_object_mut)
                        .expect("validated Claude environment")
                        .insert("ANTHROPIC_BASE_URL".into(), json!(root));
                    // A file keeps Windows command lines short, even with large model catalogs.
                    claude_settings = tempfile::Builder::new().suffix(".json").tempfile()?;
                    claude_settings
                        .as_file()
                        .write_all(&nextjson::to_vec(&settings).map_err(anyhow::Error::msg)?)?;
                    command.arg("--settings").arg(claude_settings.path());
                }
            }
            Self::Pi | Self::Mu | Self::Omo | Self::Prime => {
                let profile_var = match self {
                    Self::Mu => "MU_AGENT_DIR",
                    Self::Omo => "OMO_CODING_AGENT_DIR",
                    Self::Prime => "PRIME_AGENT_CODING_AGENT_DIR",
                    _ => "PI_CODING_AGENT_DIR",
                };
                command
                    .env(profile_var, pi_profile(dir, binary, ids, &root, &catalog)?)
                    .env("CRABFORGE_GATEWAY_KEY", key)
                    .args(["--provider", "crabforge"]);
            }
            Self::Omp => {
                let native = omp_profiles::native_profile(args.as_slice())?;
                let home = omp_profiles::agent_directory(dir, &mut command, native.or(profile))?;
                omp_catalog::profile(
                    &home,
                    &ids,
                    &root,
                    &catalog,
                    omp_catalog::installed_version(&command).as_ref(),
                )?;
                command
                    .env("CRABFORGE_GATEWAY_KEY", key)
                    .args(["--provider", "crabforge"]);
            }
            Self::Goose => {
                command
                    .env("GOOSE_PATH_ROOT", goose_profile(dir, ids, &root)?)
                    .env("GOOSE_PROVIDER", "crabforge")
                    .env("GOOSE_MODEL", model)
                    .env("CRABFORGE_GATEWAY_KEY", key);
            }
            Self::Antigravity => unreachable!(),
            Self::Grok | Self::Qwen => {
                use crabforge_core::client_setup::{Client, launch_profile};
                let (client, variable) = if matches!(self, Self::Grok) {
                    (Client::Grok, "GROK_HOME")
                } else {
                    (Client::Qwen, "QWEN_HOME")
                };
                let (home, selected) = launch_profile(dir, &cfg, client, &ids, model, &catalog)?;
                command
                    .env(variable, home)
                    .env(GATEWAY_KEY_ENV, key)
                    .args(["--model", &selected]);
            }
            Self::Kimi => {
                let home = std::path::absolute(dir.join("agents/kimi"))?;
                kimi::profile(&home, ids, &root)?;
                command
                    .env("KIMI_CODE_HOME", home)
                    .env("CRABFORGE_GATEWAY_KEY", key)
                    .args(["--model", &format!("crabforge/{model}")]);
            }
            Self::Nanobot => {
                let home = std::path::absolute(dir.join("agents/nanobot"))?;
                nanobot_config = nanobot::profile(&home, &root, model)?;
                command
                    .env("CRABFORGE_GATEWAY_KEY", key)
                    .arg("--home")
                    .arg(home)
                    .args(["agent", "--config"])
                    .arg(nanobot_config.path());
            }
            Self::Vibe => {
                let home = vibe::profile(dir, ids, &root)?;
                session_guard = Some(vibe::session_directory(&mut command, &home)?);
                command
                    .env("VIBE_HOME", home)
                    .env("CRABFORGE_GATEWAY_KEY", key)
                    .args(["--model", &format!("crabforge/{model}")]);
            }
        }
        if !matches!(
            self,
            Self::Goose
                | Self::Gemini
                | Self::Grok
                | Self::Qwen
                | Self::Vibe
                | Self::Crush
                | Self::Kimi
                | Self::Nanobot
                | Self::Opencode
                | Self::Mimocode
                | Self::Deveco
        ) {
            command.args(["--model", model]);
        }
        let status = command
            .args(args)
            .status()
            .with_context(|| format!("start {binary}"))?;
        drop(session_guard);
        if let Some(server) = crush_server {
            server.finish()?;
        }
        ensure!(status.success(), "{binary} exited with {status}");
        Ok(())
    }
}

fn write_catalog(path: &Path, catalog: &impl nextjson::NsonSerialize) -> Result<()> {
    let folder = path.parent().context("missing catalog directory")?;
    fs::create_dir_all(folder)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(&nextjson::to_vec_pretty(catalog).map_err(anyhow::Error::msg)?)?;
    file.flush()?;
    file.persist(path)?;
    Ok(())
}

fn edit_toml(home: &Path, edit: impl FnOnce(&mut Map) -> Result<()>) -> Result<()> {
    fs::create_dir_all(home)?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(home.join("crabforge.lock"))?;
    lock.lock()?;
    let path = home.join("config.toml");
    let original = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let mut doc =
        toml_config::parse(&original).with_context(|| format!("invalid {}", path.display()))?;
    edit(&mut doc)?;
    let updated = toml_config::render(&original, &doc)?;
    if updated != original {
        let mut file = tempfile::NamedTempFile::new_in(home)?;
        file.write_all(updated.as_bytes())?;
        file.flush()?;
        file.persist(path)?;
    }
    Ok(())
}

fn pi_profile(
    dir: &Path,
    binary: &str,
    ids: Vec<String>,
    root: &str,
    protocols: &BTreeMap<String, NativeProtocols>,
) -> Result<PathBuf> {
    let home = std::path::absolute(dir.join("agents").join(binary))?;
    fs::create_dir_all(&home)?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(home.join("crabforge.lock"))?;
    lock.lock()?;
    if binary == "pi" {
        pi::check_auth(&home)?;
    }
    let key_ref = if binary == "prime-agent" {
        "CRABFORGE_GATEWAY_KEY"
    } else {
        "${CRABFORGE_GATEWAY_KEY}"
    };
    edit_json_object(&home.join("models.json"), "providers", |providers| {
        let provider =
            object_section(providers, "crabforge").context("invalid Pi gateway provider")?;
        crabforge_core::agents::check_pi_provider(provider)?;
        if !provider.contains_key("api") {
            provider.insert("api".into(), "openai-completions".into());
        }
        let api = provider
            .get("api")
            .and_then(Value::as_str)
            .context("invalid Pi provider API")?;
        let base = match api {
            "openai-completions" | "openai-responses" => format!("{root}/v1"),
            "anthropic-messages" => root.to_owned(),
            "google-generative-ai" => format!("{root}/v1beta"),
            other => anyhow::bail!("unsupported gateway protocol for {binary}: {other}"),
        };
        let mut models: Vec<_> = ids
            .iter()
            .map(|id| nextjson::to_value(&pi_model(id, root, api, protocols.get(id), binary)))
            .collect::<nextjson::Result<_>>()
            .map_err(anyhow::Error::msg)?;
        provider.insert("baseUrl".into(), base.into());
        provider.insert("apiKey".into(), key_ref.into());
        if binary == "pi" {
            let compat = object_section(provider, "compat")
                .context("invalid Pi provider compatibility settings")?;
            if !compat.contains_key("sendSessionAffinityHeaders") {
                compat.insert("sendSessionAffinityHeaders".into(), true.into());
            }
        }
        pi::keep_model_apis(&home, root, provider.get("models"), &mut models)?;
        provider.insert("models".into(), Value::Array(models));
        Ok(())
    })?;
    Ok(home)
}

fn object_section<'a>(parent: &'a mut Map, key: &str) -> Result<&'a mut Map> {
    if !parent.contains_key(key) {
        parent.insert(key.into(), json!({}));
    }
    parent
        .get_mut(key)
        .and_then(Value::as_object_mut)
        .with_context(|| format!("expected an object for {key}"))
}

fn edit_json_object(
    path: &Path,
    field: &str,
    edit: impl FnOnce(&mut Map) -> Result<()>,
) -> Result<()> {
    let original = match fs::read(path) {
        Ok(bytes) => nextjson::from_slice::<Map>(&bytes)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("invalid {}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(e.into()),
    };
    let mut doc = original.clone();
    let entries = object_section(&mut doc, field)
        .with_context(|| format!("invalid {field} in {}", path.display()))?;
    edit(entries)?;
    if doc != original {
        write_catalog(path, &doc)?;
    }
    Ok(())
}

fn goose_profile(dir: &Path, ids: Vec<String>, root: &str) -> Result<PathBuf> {
    let home = std::path::absolute(dir.join("agents/goose"))?;
    let models: Vec<_> = ids.into_iter().map(|name| json!({"name":name})).collect();
    let catalog = json!({"name":"crabforge", "engine":"openai", "display_name":"Crabforge", "base_url":format!("{root}/v1"), "api_key_env":"CRABFORGE_GATEWAY_KEY", "dynamic_models":false, "skip_canonical_filtering":true, "models":models});
    write_catalog(
        &home.join("config/custom_providers/crabforge.json"),
        &catalog,
    )?;
    Ok(home)
}
