//! Process-local authentication for the native clients. Never edit the
//! caller's environment or copy an account token into a launch profile.
use anyhow::{Context, Result, ensure};
use crabforge_core::{
    agents::DesktopClient,
    client_setup::{agy, gateway_root},
    config::{self, Config},
};
use std::{env, ffi::OsString, io::IsTerminal, process::Command};

fn clear_auth(command: &mut Command) {
    for key in crabforge_core::client_setup::CLAUDE_AUTH_ENV {
        command.env_remove(key);
    }
    for key in [
        "CRABFORGE_GATEWAY_KEY",
        "CRABFORGE_API_KEY",
        "OPENAI_API_KEY",
        "OPENAI_API_BASE",
        "OPENAI_BASE_URL",
        "OPENAI_MODEL",
        "OPENAI_ORG_ID",
        "OPENAI_PROJECT_ID",
        "CODEX_API_KEY",
        "CODEX_ACCESS_TOKEN",
        "CODEX_AUTH_TOKEN",
        "CODEX_REFRESH_TOKEN",
        "ANTHROPIC_BASE_URL",
        "ANTHROPIC_MODEL",
        "ANTHROPIC_SMALL_FAST_MODEL",
        "ANTHROPIC_DEFAULT_HAIKU_MODEL",
        "ANTHROPIC_DEFAULT_SONNET_MODEL",
        "ANTHROPIC_DEFAULT_OPUS_MODEL",
        "CLAUDE_CODE_SUBAGENT_MODEL",
        "CLAUDE_CODE_PROXY_RESOLVES_HOSTS",
        "GEMINI_API_KEY",
        "GEMINI_API_KEY_AUTH_MECHANISM",
        "GEMINI_CLI_AUTH_OVERRIDE",
        "GEMINI_CLI_CUSTOM_HEADERS",
        "GEMINI_CLI_USE_COMPUTE_ADC",
        "GOOGLE_API_KEY",
        "GOOGLE_GENAI_USE_GCA",
        "GOOGLE_GENAI_API_VERSION",
        "GOOGLE_GEMINI_BASE_URL",
        "GOOGLE_VERTEX_BASE_URL",
        "AGY_ADC_AUTH",
        "GOOGLE_APPLICATION_CREDENTIALS",
        "GOOGLE_GENAI_USE_VERTEXAI",
        "GOOGLE_GENAI_USE_ENTERPRISE",
        "COPILOT_PROVIDER_API_KEY",
        "COPILOT_PROVIDER_API_KEY_COMMAND",
        "COPILOT_PROVIDER_BEARER_TOKEN",
        "COPILOT_PROVIDER_HEADERS",
        "DEEPSEEK_API_KEY",
        "DASHSCOPE_API_KEY",
        "DASHSCOPE_PROXY_BASE_URL",
        "CURSOR_AUTH_TOKEN",
        "GROK_API_KEY",
        "GROK_BASE_URL",
        "GROK_API_BASE_URL",
        "GROK_CODE_XAI_API_KEY",
        "GROK_CLI_CHAT_PROXY_BASE_URL",
        "GROK_XAI_API_BASE_URL",
        "GROK_MODELS_BASE_URL",
        "GROK_MODELS_LIST_URL",
        "GROK_CONFIG",
        "GROK_CONFIG_PATH",
        "GROK_DEFAULT_MODEL",
        "GROK_DEPLOYMENT_KEY",
        "GROK_TRACE_UPLOAD_CREDENTIALS_FILE",
        "KIMI_API_KEY",
        "MISTRAL_API_KEY",
        "MOONSHOT_API_KEY",
        "OPENROUTER_API_KEY",
        "QWEN_API_KEY",
        "QWEN_BASE_URL",
        "QWEN_MODEL",
        "QWEN_CODE_MODEL",
        "QWEN_DEFAULT_AUTH_TYPE",
        "QWEN_DAEMON_URL",
        "XAI_API_KEY",
        "XAI_BASE_URL",
    ] {
        command.env_remove(key);
    }
    for (key, _) in env::vars_os() {
        if let Some(name) = key.to_str() {
            let name = name.to_ascii_uppercase();
            if name.starts_with("AGY_LLM_GATEWAY_")
                || name.starts_with("GROK_AUTH")
                || name.starts_with("GROK_OIDC_")
                || name.starts_with("GROK_OAUTH")
                || name.starts_with("QWEN_CUSTOM_API_KEY_")
                || name.starts_with("QWEN_OAUTH_")
                || name.starts_with("QWEN_SUBSCRIPTION_")
                || name.starts_with("QWEN_") && (name.ends_with("_TOKEN") || name.ends_with("_KEY"))
                || name.starts_with("CRABFORGE_KEY_")
                || (name.starts_with("CRABFORGE_") && name.ends_with("_API_KEY"))
            {
                command.env_remove(key);
            }
        }
    }
}

// Account mode works without opening the gateway configuration. An allowlist
// also excludes provider keys whose environment names are user-defined.
fn agy_account_variable(name: &str) -> bool {
    matches!(
        name.to_ascii_uppercase().as_str(),
        "PATH"
            | "PATHEXT"
            | "SYSTEMROOT"
            | "SYSTEMDRIVE"
            | "WINDIR"
            | "COMSPEC"
            | "TEMP"
            | "TMP"
            | "TMPDIR"
            | "USERPROFILE"
            | "HOME"
            | "HOMEDRIVE"
            | "HOMEPATH"
            | "USERNAME"
            | "USER"
            | "LOGNAME"
            | "APPDATA"
            | "LOCALAPPDATA"
            | "PROGRAMDATA"
            | "PROGRAMFILES"
            | "PROGRAMFILES(X86)"
            | "LANG"
            | "LC_ALL"
            | "LC_CTYPE"
            | "TZ"
            | "XDG_CONFIG_HOME"
            | "XDG_DATA_HOME"
            | "XDG_CACHE_HOME"
            | "XDG_RUNTIME_DIR"
            | "DBUS_SESSION_BUS_ADDRESS"
            | "HTTP_PROXY"
            | "HTTPS_PROXY"
            | "NO_PROXY"
            | "ALL_PROXY"
            | "SSL_CERT_FILE"
            | "SSL_CERT_DIR"
            | "GEMINI_HOME"
            | "AGY_CLI_FORCE_FILE_TOKEN_STORAGE"
            | "AGY_CLI_DISABLE_AUTO_UPDATE"
            | "TERM"
            | "COLORTERM"
            | "TERM_PROGRAM"
            | "SHELL"
            | "DISPLAY"
            | "WAYLAND_DISPLAY"
            | "XAUTHORITY"
            | "XDG_CURRENT_DESKTOP"
            | "XDG_SESSION_TYPE"
            | "XDG_DATA_DIRS"
    )
}

fn check_agy(args: &[OsString], gateway: bool, saved: bool) -> Result<(Option<&str>, bool)> {
    // The first positional argument can be an account subcommand. A prompt,
    // project or other option value with the same spelling is just data.
    let mut args = args.iter();
    let mut positional = false;
    let mut effort = None;
    let mut interactive = std::io::stdin().is_terminal();
    while let Some(arg) = args.next() {
        let Some(arg) = arg.to_str() else {
            ensure!(!gateway, "invalid agy gateway argument");
            continue;
        };
        if arg == "--" {
            break;
        }
        if !arg.starts_with('-') {
            ensure!(
                !gateway
                    || positional
                    || !matches!(arg, "remote-control" | "login" | "logout" | "usage"),
                "account command conflicts with a gateway launch. Run crabforge-cli agent agy -- <command> without a model or --saved."
            );
            positional = true;
            continue;
        }
        let flag = arg.split('=').next().unwrap_or_default();
        let name = flag.trim_start_matches('-');
        if matches!(name, "print" | "p" | "prompt" | "version" | "help") {
            interactive = false;
        }
        ensure!(
            name != "settings",
            "--settings conflicts with an Antigravity launch. Run agy directly to supply custom settings."
        );
        ensure!(
            !gateway || !matches!(name, "model" | "remote-agent" | "remote-control"),
            "{flag} conflicts with a gateway launch. Run agy directly for native account options."
        );
        if gateway && name == "effort" {
            ensure!(
                !saved && effort.is_none(),
                "--effort conflicts with a saved or repeated agy selection"
            );
            let level = match arg.split_once('=') {
                Some((_, value)) => value,
                None => args
                    .next()
                    .and_then(|value| value.to_str())
                    .context("missing agy effort")?,
            };
            ensure!(
                !level.is_empty() && !level.starts_with('-'),
                "invalid agy effort"
            );
            effort = Some(level);
            continue;
        }
        if !arg.contains('=')
            && matches!(
                name,
                "add-dir"
                    | "agent"
                    | "conversation"
                    | "effort"
                    | "i"
                    | "input-format"
                    | "json-schema"
                    | "log-file"
                    | "mode"
                    | "model"
                    | "output-format"
                    | "p"
                    | "print"
                    | "print-timeout"
                    | "project"
                    | "prompt"
                    | "prompt-interactive"
                    | "r"
                    | "resume"
            )
        {
            args.next();
        }
    }
    Ok((effort, interactive))
}

pub(super) fn gateway_environment(command: &mut Command, cfg: &Config, root: &str) -> Result<()> {
    clear_auth(command);
    for provider in &cfg.providers {
        if !provider.key_env.is_empty() {
            command.env_remove(&provider.key_env);
        }
    }
    // Some SDKs only read the lower-case spelling. Preserve both sets of
    // user exclusions and bypass proxies only for the gateway host.
    let url = url::Url::parse(root)?;
    let host = url.host_str().context("missing gateway host")?;
    let mut excluded = Vec::new();
    for name in ["NO_PROXY", "no_proxy"] {
        if let Ok(list) = env::var(name) {
            for item in list
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
            {
                if !excluded.iter().any(|old| old == item) {
                    excluded.push(item.to_owned());
                }
            }
        }
    }
    for addr in [host, host.trim_matches(['[', ']'])] {
        if !excluded.iter().any(|old| old == addr) {
            excluded.push(addr.to_owned());
        }
    }
    let bypass = excluded.join(",");
    command.env("NO_PROXY", &bypass).env("no_proxy", bypass);
    Ok(())
}

pub(super) fn check_gemini(args: &[OsString]) -> Result<()> {
    for arg in args.iter().take_while(|arg| *arg != "--") {
        let arg = arg.to_string_lossy();
        let name = arg.split('=').next().unwrap_or_default();
        // yargs accepts camelCase aliases and grouped boolean short options.
        // ACP authenticate can replace the endpoint, headers and API key.
        let short_model = name.strip_prefix('-').is_some_and(|flags| {
            flags
                .trim_start_matches(['d', 's', 'y', 'l', 'v', 'h'])
                .starts_with('m')
        });
        ensure!(
            !short_model
                && !matches!(
                    name,
                    "--model" | "--m" | "--acp" | "--experimental-acp" | "--experimentalAcp"
                ),
            "model or ACP option conflicts with the Gemini CLI gateway launch"
        );
    }
    Ok(())
}

pub(super) fn check_profile_arguments(args: &[OsString], saved: bool) -> Result<()> {
    for arg in args.iter().take_while(|arg| *arg != "--") {
        let arg = arg.to_string_lossy();
        let flag = arg.split('=').next().unwrap_or_default();
        let Some(name) = flag.strip_prefix('-') else {
            continue;
        };
        let grouped_model = !name.starts_with('-')
            && name
                .trim_start_matches(['c', 'd', 'l', 's', 'y', 'v', 'h'])
                .starts_with('m');
        let normalized = name.replace(['-', '_'], "").to_ascii_lowercase();
        ensure!(
            !saved || !matches!(normalized.as_str(), "reasoningeffort" | "effort"),
            "reasoning effort conflicts with a saved gateway launch"
        );
        ensure!(
            !grouped_model
                && !matches!(
                    normalized.as_str(),
                    "m" | "model"
                        | "fallbackmodel"
                        | "advisor"
                        | "provider"
                        | "profile"
                        | "config"
                        | "configfile"
                        | "settings"
                        | "home"
                        | "auth"
                        | "oauth"
                        | "leadersocket"
                        | "authtype"
                        | "apikey"
                        | "baseurl"
                        | "openaibaseurl"
                        | "openaiapikey"
                        | "acp"
                        | "experimentalacp"
                        | "proxy"
                ),
            "model, profile or authentication option conflicts with the gateway launch"
        );
    }
    Ok(())
}

pub(super) fn check_codex(args: &[OsString]) -> Result<()> {
    let mut args = args.iter().take_while(|arg| *arg != "--");
    while let Some(arg) = args.next() {
        let arg = arg.to_string_lossy();
        let key = arg.split('=').next().unwrap_or_default();
        ensure!(
            !matches!(
                key,
                "--model"
                    | "-m"
                    | "--oss"
                    | "--local-provider"
                    | "--remote"
                    | "--remote-auth-token-env"
                    | "--profile"
                    | "-p"
            ) && !(key.starts_with("-m") || key.starts_with("-p")),
            "conflicting Codex model or profile override"
        );
        let option = if matches!(key, "--config" | "-c") && !arg.contains('=') {
            args.next()
                .and_then(|v| v.to_str())
                .context("expected a Codex configuration setting")?
        } else if let Some(value) = arg
            .strip_prefix("--config=")
            .or_else(|| arg.strip_prefix("-c"))
        {
            value.trim_start_matches('=')
        } else {
            continue;
        };
        let field = option
            .split_once('=')
            .context("invalid Codex configuration override")?
            .0;
        let top = field
            .split('.')
            .next()
            .unwrap_or_default()
            .trim()
            .trim_matches(['\'', '"']);
        ensure!(
            !matches!(
                top,
                "model"
                    | "model_provider"
                    | "model_providers"
                    | "profile"
                    | "profiles"
                    | "openai_base_url"
                    | "chatgpt_base_url"
                    | "forced_login_method"
            ),
            "Codex configuration conflicts with the gateway provider"
        );
    }
    Ok(())
}

pub(super) fn claude_settings(args: &mut Vec<OsString>) -> Result<Option<nextjson::Value>> {
    use std::io::Read;
    let mut settings = None;
    let mut i = 0;
    while i < args.len() && args[i] != "--" {
        let arg = args[i].to_string_lossy();
        let name = arg.split('=').next().unwrap_or_default();
        ensure!(
            !matches!(
                name,
                "--model"
                    | "--fallback-model"
                    | "--remote"
                    | "--remote-control"
                    | "--sdk-url"
                    | "--environment"
            ),
            "{name} conflicts with a Claude Code gateway launch"
        );
        if name != "--settings" {
            i += 1;
            continue;
        }
        ensure!(
            settings.is_none(),
            "expected only one Claude Code settings argument"
        );
        let (value, count) = match arg.strip_prefix("--settings=") {
            Some(value) => (value, 1),
            None => (
                args.get(i + 1)
                    .and_then(|v| v.to_str())
                    .context("missing Claude Code settings")?,
                2,
            ),
        };
        let mut text = String::new();
        if value.trim_start().starts_with('{') {
            text.push_str(value);
        } else {
            std::fs::File::open(value)?
                .take(1024 * 1024 + 1)
                .read_to_string(&mut text)?;
        }
        ensure!(
            text.len() <= 1024 * 1024,
            "Claude Code settings exceed 1 MiB"
        );
        settings = Some(crabforge_core::client_setup::claude_launch_settings(&text)?);
        args.drain(i..i + count);
    }
    Ok(settings)
}

pub(super) fn agy(
    dir: &std::path::Path,
    model: Option<&str>,
    saved: bool,
    args: &[OsString],
) -> Result<()> {
    let gateway = saved || model.is_some();
    let (effort, interactive) = check_agy(args, gateway, saved)?;
    if !gateway
        && !matches!(
            args.first().and_then(|arg| arg.to_str()),
            Some(
                "--version"
                    | "--help"
                    | "help"
                    | "login"
                    | "logout"
                    | "usage"
                    | "remote-control"
                    | "plugin"
                    | "plugins"
                    | "mcp"
                    | "agents"
                    | "agent"
                    | "install"
                    | "update"
                    | "changelog"
            )
        )
    {
        ensure!(
            !agy::shared_gateway()?,
            "Antigravity CLI would send this conversation to the shared desktop gateway. Disable that gateway to use Google account mode, or select a Crabforge model explicitly."
        );
    }
    let mut command = DesktopClient::Antigravity.command()?;
    crabforge_core::fast_tools::refresh(dir);
    if !gateway {
        command.env_clear().envs(
            env::vars_os().filter(|(name, _)| name.to_str().is_some_and(agy_account_variable)),
        );
        command.args(["--settings", r#"{"modelProvider":""}"#]);
        let status = command.args(args).status().context("start agy")?;
        ensure!(status.success(), "agy exited with {status}");
        return Ok(());
    }
    let cfg = config::load(dir)?;
    ensure!(
        cfg.listen.port() != 0,
        "configure a fixed gateway port to launch an agent from the CLI"
    );
    let root = gateway_root(cfg.listen, "agy");
    gateway_environment(&mut command, &cfg, &root)?;
    let session = agy::Session::open(dir, &cfg, model, effort, interactive)?;
    drop(cfg);
    let status = command
        .env("GEMINI_API_KEY", config::token(dir)?)
        .env("GOOGLE_GEMINI_BASE_URL", root)
        .arg("--settings")
        .arg(session.settings.path())
        .args(["--model", &session.selected])
        .args(args)
        .status()
        .context("start agy")?;
    session
        .finish(dir)
        .context("reconcile the agy /model selection")?;
    ensure!(status.success(), "agy exited with {status}");
    Ok(())
}
