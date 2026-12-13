//! Process-local authentication for the native clients. Never edit the
//! caller's environment or copy an account token into a launch profile.
use anyhow::{Context, Result, ensure};
use crabforge_core::{config::Config, gateway::NativeProtocols};
use nextjson::json;
use std::{env, ffi::OsString, process::Command};

fn clear_auth(command: &mut Command) {
    for key in [
        "CRABFORGE_GATEWAY_KEY", "CRABFORGE_API_KEY", "OPENAI_API_KEY", "OPENAI_BASE_URL",
        "OPENAI_ORG_ID", "OPENAI_PROJECT_ID", "CODEX_API_KEY", "CODEX_ACCESS_TOKEN",
        "CODEX_AUTH_TOKEN", "CODEX_REFRESH_TOKEN", "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN",
        "ANTHROPIC_BASE_URL", "ANTHROPIC_CUSTOM_HEADERS", "CLAUDE_CODE_OAUTH_TOKEN",
        "CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR", "CLAUDE_CODE_API_KEY_FILE_DESCRIPTOR",
        "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_FOUNDRY", "CLAUDE_CODE_USE_MANTLE",
        "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_AWS", "GEMINI_API_KEY", "GOOGLE_API_KEY",
        "GOOGLE_GEMINI_BASE_URL", "GOOGLE_VERTEX_BASE_URL", "AGY_ADC_AUTH",
        "GOOGLE_GENAI_USE_VERTEXAI", "GOOGLE_GENAI_USE_ENTERPRISE",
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

pub(super) fn agy_account(command: &mut Command) {
    clear_auth(command);
    command.args(["--settings", r#"{"modelProvider":""}"#]);
}

pub(super) fn gateway_environment(command: &mut Command, cfg: &Config, root: &str) -> Result<()> {
    clear_auth(command);
    command.env_remove("GOOGLE_APPLICATION_CREDENTIALS");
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
            for item in list.split(',').map(str::trim).filter(|item| !item.is_empty()) {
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
            !matches!(name, "--settings" | "-settings" | "--model" | "-model" | "--remote-agent" | "--remote-control"),
            "{name} conflicts with a gateway launch. Run agy directly for native account options."
        );
    }
    let mut entry = json!({"modelName": format!("gemini-api://{model}"), "label":model});
    let fields = entry.as_object_mut().unwrap();
    if let Some(window) = info.context_window() {
        fields.insert("maxTokens".into(), json!(window));
    }
    if let Some(output) = info.max_output_tokens() {
        fields.insert("maxOutputTokens".into(), json!(output.min(info.context_window().unwrap_or(u32::MAX))));
    }
    let settings = json!({"modelProvider":"gemini","customModelsConfig":{"customModels":{"crabforge":entry}}});
    command
        .env("GEMINI_API_KEY", key)
        .env("GOOGLE_GEMINI_BASE_URL", root)
        .args(["--settings", &settings.to_string(), "--model", "crabforge"]);
    Ok(())
}
