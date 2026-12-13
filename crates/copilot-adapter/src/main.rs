mod protocol;
mod runtime;

use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use protocol::{Completion, Output, Rejected, Turn, text_field};
use runtime::Runtime;
use std::{
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{ExitCode, Stdio},
    time::Duration,
};
use tokio::{process::Command, time::Instant};

type Args = (PathBuf, PathBuf, String);

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let mut output = Output::new();
    let result = run(&mut output).await;
    if let Err(error) = result {
        if output.started() {
            return ExitCode::FAILURE;
        }
        let status = error
            .downcast_ref::<Rejected>()
            .copied()
            .unwrap_or(Rejected::new(502));
        if output.rejected(status).is_err() {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn args() -> Result<Args> {
    let mut args = env::args_os().skip(1);
    let runtime = PathBuf::from(args.next().context("missing Copilot runtime")?);
    let operation = args
        .next()
        .and_then(|arg| arg.into_string().ok())
        .context("missing operation")?;
    let account = PathBuf::from(
        env::var_os("CRABFORGE_SUBSCRIPTION_DIRECTORY").context("missing account directory")?,
    );
    ensure!(
        args.next().is_none() && runtime.is_absolute() && account.is_absolute(),
        Rejected::new(400)
    );
    ensure!(runtime.is_file(), Rejected::new(503));
    Ok((runtime, account.join("copilot"), operation))
}

async fn run(out: &mut Output) -> Result<()> {
    let (binary, profile, operation) = args()?;
    let input = protocol::read_input()?;
    let marker = profile.join("connected");
    let identity = match fs::read_to_string(&marker) {
        Ok(identity) if !identity.is_empty() => Some(identity),
        Ok(_) => None,
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let turn = if operation == "complete" {
        Some(Turn::parse(&input)?)
    } else {
        None
    };
    match operation.as_str() {
        "inspect" if identity.is_none() => return out.control(&json!({"connected": false})),
        "logout" if identity.is_none() => return out.control(&json!({})),
        "complete" if identity.is_none() => return Err(Rejected::unauthorized().into()),
        "inspect" | "login" | "logout" | "complete" => (),
        _ => return Err(Rejected::new(400).into()),
    }
    let workspace = profile.join("workspace");
    fs::create_dir_all(&workspace)?;
    let mut child = runtime_command(&binary, &profile, &workspace).spawn()?;
    let mut client = Runtime::new(
        child.stdout.take().context("missing runtime output")?,
        child.stdin.take().context("missing runtime input")?,
    );
    let result = async {
        client.verify_protocol().await?;
        match operation.as_str() {
            "login" => {
                let session = isolated_session(&mut client, &workspace, None).await?;
                let result = login(&mut client, &session).await;
                dispose(&mut client, &session).await;
                let authorized = result?;
                ensure!(
                    active_identity(&mut client).await?.as_deref() == Some(authorized.as_str()),
                    Rejected::new(401)
                );
                fs::write(&marker, authorized)?;
                out.control(&json!({}))
            }
            "logout" => {
                if active_identity(&mut client).await? == identity {
                    client
                        .call("account.logoutCurrent", json!({}), Duration::from_secs(6))
                        .await?;
                }
                match fs::remove_file(&marker) {
                    Ok(()) => (),
                    Err(error) if error.kind() == ErrorKind::NotFound => (),
                    Err(error) => return Err(error.into()),
                }
                out.control(&json!({}))
            }
            "inspect" => {
                let result = if active_identity(&mut client).await? == identity {
                    inspect(&mut client).await?
                } else {
                    json!({"connected": false})
                };
                out.control(&result)
            }
            _ => {
                ensure!(
                    active_identity(&mut client).await? == identity,
                    Rejected::unauthorized()
                );
                let turn = turn.as_ref().expect("parsed completion");
                let session = isolated_session(&mut client, &workspace, Some(turn)).await?;
                let result = complete(&mut client, &session, turn, out).await;
                dispose(&mut client, &session).await;
                result
            }
        }
    }
    .await;
    drop(client);
    let _ = child.kill().await;
    result
}

fn runtime_command(binary: &Path, profile: &Path, workspace: &Path) -> Command {
    let mut command = Command::new(binary);
    command
        .args(["--server", "--stdio", "--no-auto-update"])
        .current_dir(workspace)
        .env_clear()
        .env("COPILOT_HOME", profile)
        .env("COPILOT_TELEMETRY_DISABLED", "true")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for name in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "GH_CONFIG_DIR",
    ] {
        command.env(name, profile);
    }
    for name in [
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "TMPDIR",
        "LANG",
        "DBUS_SESSION_BUS_ADDRESS",
        "XDG_RUNTIME_DIR",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "ALL_PROXY",
        "NO_PROXY",
        "https_proxy",
        "http_proxy",
        "all_proxy",
        "no_proxy",
    ] {
        if let Some(value) = env::var_os(name) {
            command.env(name, value);
        }
    }
    // The absolute runtime path gets its OS libraries without inheriting CLI or token helpers.
    #[cfg(windows)]
    if let Some(system_root) = env::var_os("SystemRoot") {
        command.env("PATH", PathBuf::from(system_root).join("System32"));
    }
    #[cfg(not(windows))]
    command.env("PATH", profile);
    command
}

async fn active_identity(client: &mut Runtime) -> Result<Option<String>> {
    let auth = client
        .call("auth.getStatus", json!({}), Duration::from_secs(6))
        .await?;
    if auth.get("isAuthenticated").and_then(Value::as_bool) == Some(true)
        && matches!(text_field(&auth, "authType"), Some("account" | "user"))
        && auth.get("host").is_none_or(|host| {
            host.is_null()
                || host.as_str().is_some_and(|host| {
                    matches!(
                        host.trim_end_matches('/'),
                        "github.com" | "https://github.com"
                    )
                })
        })
    {
        return Ok(github_login(&auth));
    }
    Ok(None)
}

fn github_login(value: &Value) -> Option<String> {
    text_field(value, "login")
        .filter(|login| !login.is_empty())
        .map(str::to_ascii_lowercase)
}

fn reset_timestamp(date: &str) -> Option<i64> {
    let bytes = date.as_bytes();
    if bytes.get(4) != Some(&b'-')
        || !matches!(
            bytes,
            [.., b'Z' | b'z'] | [.., b'+' | b'-', _, _, b':', _, _]
        )
    {
        return None;
    }
    let at = tzcraft::Ticks::from_rfc3339(date).ok()?.timestamp().ok()?;
    (at >= 0).then_some(at)
}

async fn inspect(client: &mut Runtime) -> Result<Value> {
    let (catalog, quotas) = client.catalog_and_quota().await?;
    let models = catalog
        .get("models")
        .and_then(Value::as_array)
        .context("Copilot returned no model catalog")?;
    let ids = models
        .iter()
        .map(|model| {
            text_field(model, "id")
                .filter(|id| !id.is_empty())
                .context("Copilot model has no ID")
        })
        .collect::<Result<Vec<_>>>()?;
    let mut rows = Vec::new();
    if let Some(quotas) = quotas
        && let Some(snapshots) = quotas.get("quotaSnapshots")
    {
        for id in ["chat", "premium_interactions"] {
            let Some(quota) = snapshots.get(id) else {
                continue;
            };
            let reset_at = text_field(quota, "resetDate").and_then(reset_timestamp);
            let allows_overage = quota
                .get("usageAllowedWithExhaustedQuota")
                .and_then(Value::as_bool)
                == Some(true);
            let remaining = if quota.get("isUnlimitedEntitlement").and_then(Value::as_bool)
                == Some(true)
            {
                Some(100.0)
            } else {
                quota
                    .get("remainingPercentage")
                    .and_then(Value::as_f64)
                    .filter(|remaining| {
                        (0.0..=100.0).contains(remaining) && !(*remaining == 0.0 && allows_overage)
                    })
            };
            if id == "chat" {
                rows.push(json!({"id":id, "remaining_percent":remaining, "reset_at":reset_at}));
            } else {
                for (model_id, model) in ids.iter().zip(models) {
                    let multiplier = model
                        .get("billing")
                        .and_then(|billing| billing.get("multiplier"))
                        .and_then(Value::as_f64);
                    if multiplier.is_some_and(|value| value > 0.0) {
                        rows.push(json!({
                            "id": id, "model": model_id,
                            "remaining_percent": remaining, "reset_at": reset_at,
                        }));
                    }
                }
            }
        }
    }
    Ok(json!({"connected":true,"models":ids,"quotas":rows}))
}

async fn isolated_session(
    client: &mut Runtime,
    workspace: &Path,
    turn: Option<&Turn>,
) -> Result<String> {
    let session = uuid::Uuid::new_v4().to_string();
    let directory = workspace
        .to_str()
        .context("Copilot workspace path is not Unicode")?;
    // Keep the runtime in an isolated text-only session with no ambient tools or configuration.
    let mut options = json!({
        "sessionId": session,
        "workingDirectory": directory,
        "systemMessage": {"mode": "customize", "sections": {"environment_context": {"action": "remove"}}},
        "enableConfigDiscovery": false,
        "interaction": {
            "requestUserInput": false, "requestExitPlanMode": false,
            "requestAutoModeSwitch": false, "requestElicitation": false,
        },
        "tools": {"availableTools": []},
        "permissions": {"request": true},
        "agents": {"localDiscoveryOnly": true},
        "mcp": {"envValueMode": "direct", "enableApps": false, "oauthTokenStorage": "in-memory"},
        "state": {
            "embeddingCacheStorage": "in-memory", "skipEmbeddingRetrieval": true,
            "enableCrossSessionStore": false, "memory": {"enabled": false},
        },
        "instructions": {"onDemandDiscovery": false},
        "hooks": {"enableRepositoryHooks": false, "hasHandlers": false},
        "git": {"enableHostGitOperations": false},
        "skills": {"enabled": false},
        "github": {"telemetryEnabled": false},
        "experiments": {"enableExperimentalMode": false},
    });
    if let Some(turn) = turn {
        let options = options.as_object_mut().expect("session options object");
        options.insert("model".into(), json!(turn.model));
        options.insert("events".into(), json!({"streaming": turn.stream}));
        if let Some(effort) = &turn.effort {
            options.insert("inference".into(), json!({"reasoningEffort": effort}));
        }
    }
    client.set_session(Some(session.clone()));
    let result = async {
        let created = client
            .call("session.create", options, Duration::from_secs(10))
            .await?;
        ensure!(
            text_field(&created, "sessionId") == Some(&session),
            "Copilot runtime returned an unexpected session ID"
        );
        let updated = client
            .call(
                "session.options.update",
                json!({
                    "sessionId": session,
                    "instructions": {"skipCustomInstructions": true},
                    "agents": {"localDiscoveryOnly": true},
                    "git": {"coauthorEnabled": false},
                    "tools": {"manageScheduleEnabled": false},
                    "plugins": {"installed": []},
                    "skills": {"includedBuiltinSkills": []},
                }),
                Duration::from_secs(8),
            )
            .await?;
        ensure!(
            updated.get("success").and_then(Value::as_bool) == Some(true),
            "Copilot runtime rejected isolated session options"
        );
        Ok(session.clone())
    }
    .await;
    if result.is_err() {
        dispose(client, &session).await;
    }
    result
}

async fn dispose(client: &mut Runtime, session: &str) {
    for method in ["session.detach", "session.delete"] {
        let _ = client
            .call(
                method,
                json!({"sessionId": session}),
                Duration::from_millis(1500),
            )
            .await;
    }
    client.set_session(None);
}

async fn login(client: &mut Runtime, session: &str) -> Result<String> {
    let login = client
        .call(
            "session.accounts.login.begin",
            json!({
                "sessionId": session, "kind": "gitHub", "method": "web",
            }),
            Duration::from_secs(10),
        )
        .await?;
    let flow_id = text_field(&login, "flowId")
        .filter(|id| !id.is_empty())
        .context("Copilot did not start a login flow")?;
    let result = authorize(client, session, flow_id, &login).await;
    if result.is_err() {
        let _ = client
            .call(
                "session.accounts.login.cancel",
                json!({
                    "sessionId": session, "flowId": flow_id,
                }),
                Duration::from_secs(2),
            )
            .await;
    }
    result
}

async fn authorize(
    client: &mut Runtime,
    session: &str,
    flow_id: &str,
    login: &Value,
) -> Result<String> {
    let step = login
        .get("step")
        .context("Copilot login did not return a step")?;
    ensure!(
        text_field(step, "kind") == Some("open-url"),
        Rejected::new(502)
    );
    let mut url =
        url::Url::parse(text_field(step, "url").context("Copilot login returned no URL")?)?;
    ensure!(
        url.origin().ascii_serialization() == "https://github.com"
            && url.path() == "/login/oauth/authorize"
            && url.username().is_empty()
            && url.password().is_none(),
        Rejected::new(502)
    );
    let pairs: Vec<_> = url
        .query_pairs()
        .filter(|(key, _)| key != "prompt")
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    url.query_pairs_mut()
        .clear()
        .extend_pairs(pairs)
        .append_pair("prompt", "select_account");
    open::that_detached(url.as_str())?;
    let deadline = Instant::now() + Duration::from_secs(850);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        ensure!(!remaining.is_zero(), "Copilot authorization timed out");
        let step = client
            .call(
                "session.accounts.login.advance",
                json!({
                    "sessionId": session, "flowId": flow_id,
                }),
                remaining,
            )
            .await?;
        match text_field(&step, "kind") {
            Some("awaiting") => tokio::time::sleep(Duration::from_millis(150)).await,
            Some("completed") => {
                let result = step
                    .get("result")
                    .context("Copilot login did not return a result")?;
                return match text_field(result, "status") {
                    Some("completed") => github_login(result)
                        .context("Copilot authorization did not identify the GitHub account"),
                    Some("needs-plaintext-consent") => Err(Rejected::new(403).into()),
                    _ => Err(Rejected::new(401).into()),
                };
            }
            _ => return Err(Rejected::new(401).into()),
        }
    }
}

async fn complete(
    client: &mut Runtime,
    session: &str,
    turn: &Turn,
    out: &mut Output,
) -> Result<()> {
    let mut completion = Completion::new(out, turn);
    let mut provider_error = None;
    let result = client
        .call_with(
            "session.sendAndWait",
            json!({
                "sessionId": session, "prompt": turn.prompt,
            }),
            Duration::from_secs(240),
            |event| {
                let Some(data) = event.get("data") else {
                    return Ok(());
                };
                match text_field(event, "type") {
                    Some("session.error")
                        if text_field(data, "errorCode") == Some("rate_limited") =>
                    {
                        provider_error = Some(Rejected::rate_limited());
                    }
                    Some("assistant.message_delta") if is_root_event(event) => {
                        if let Some(text) = text_field(data, "deltaContent") {
                            completion.delta(text)?;
                        }
                    }
                    _ => (),
                }
                Ok(())
            },
        )
        .await;
    if let Some(error) = provider_error {
        return Err(error.into());
    }
    let result = result?;
    ensure!(
        result.get("aborted").and_then(Value::as_bool) == Some(false),
        "Copilot did not complete the turn"
    );
    let answer = result
        .get("response")
        .filter(|event| {
            text_field(event, "type") == Some("assistant.message") && is_root_event(event)
        })
        .and_then(|response| response.get("data"))
        .and_then(|data| text_field(data, "content"))
        .context("Copilot returned no text")?;
    completion.finish(answer)
}

fn is_root_event(event: &Value) -> bool {
    event
        .get("agentId")
        .is_none_or(|id| id.is_null() || id.as_str() == Some(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_reset_uses_whole_utc_seconds_and_rejects_invalid_dates() {
        assert_eq!(reset_timestamp("1970-01-01T05:30:01.999+05:30"), Some(1));
        assert_eq!(reset_timestamp("1969-12-31T23:30:00-00:30"), Some(0));
        assert_eq!(reset_timestamp("1969-12-31T23:59:59.999999999Z"), None);
        assert_eq!(reset_timestamp("2026-02-29T12:00:00Z"), None);
        assert_eq!(reset_timestamp("2026-01-01T00:00:00+05"), None);
        assert_eq!(reset_timestamp("+12026-01-01T00:00:00Z"), None);
    }
}
