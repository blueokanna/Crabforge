//! Process-local authentication for the native clients. Never edit the
//! caller's environment or copy an account token into a launch profile.
use anyhow::{Context, Result, ensure};
use crabforge_core::{config::Config, gateway::NativeProtocols};
use nextjson::json;
use std::{env, ffi::OsString, process::Command};

fn clear_auth(command: &mut Command) {
    for key in crabforge_core::client_setup::CLAUDE_AUTH_ENV {
        command.env_remove(key);
    }
    for key in [
        "CRABFORGE_GATEWAY_KEY",
        "CRABFORGE_API_KEY",
        "OPENAI_API_KEY",
        "OPENAI_BASE_URL",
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
        "GOOGLE_API_KEY",
        "GOOGLE_GEMINI_BASE_URL",
        "GOOGLE_VERTEX_BASE_URL",
        "AGY_ADC_AUTH",
        "GOOGLE_APPLICATION_CREDENTIALS",
        "GOOGLE_GENAI_USE_VERTEXAI",
        "GOOGLE_GENAI_USE_ENTERPRISE",
    ] {
        command.env_remove(key);
    }
    for (key, _) in env::vars_os() {
        if let Some(name) = key.to_str() {
            let name = name.to_ascii_uppercase();
            if name.starts_with("AGY_LLM_GATEWAY_")
                || (name.starts_with("CRABFORGE_") && name.ends_with("_API_KEY"))
            {
                command.env_remove(key);
            }
        }
    }
}

pub(super) fn agy_account(command: &mut Command, args: &[OsString]) -> Result<()> {
    for arg in args.iter().take_while(|arg| *arg != "--") {
        let arg = arg.to_string_lossy();
        ensure!(
            !matches!(arg.split('=').next(), Some("--settings" | "-settings")),
            "--settings conflicts with an Antigravity account launch. Run agy directly to supply custom settings."
        );
    }
    clear_auth(command);
    command.args(["--settings", r#"{"modelProvider":""}"#]);
    Ok(())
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

pub(super) fn agy_gateway(
    command: &mut Command,
    root: &str,
    key: &str,
    model: &str,
    info: NativeProtocols,
    args: &[OsString],
) -> Result<()> {
    for arg in args.iter().take_while(|arg| *arg != "--") {
        let arg = arg.to_string_lossy();
        let name = arg.split('=').next().unwrap_or_default();
        ensure!(
            !matches!(
                name,
                "--settings"
                    | "-settings"
                    | "--model"
                    | "-model"
                    | "--remote-agent"
                    | "--remote-control"
                    | "-remote-agent"
                    | "-remote-control"
            ),
            "{name} conflicts with a gateway launch. Run agy directly for native account options."
        );
    }
    let mut entry = json!({"modelName": format!("gemini-api://{model}"), "label":model});
    let fields = entry.as_object_mut().unwrap();
    if let Some(window) = info.context_window() {
        fields.insert("maxTokens".into(), json!(window));
    }
    if let Some(output) = info.max_output_tokens() {
        fields.insert(
            "maxOutputTokens".into(),
            json!(output.min(info.context_window().unwrap_or(u32::MAX))),
        );
    }
    let settings =
        json!({"modelProvider":"gemini","customModelsConfig":{"customModels":{"crabforge":entry}}});
    command
        .env("GEMINI_API_KEY", key)
        .env("GOOGLE_GEMINI_BASE_URL", root)
        .args(["--settings", &settings.to_string(), "--model", "crabforge"]);
    Ok(())
}
