mod protocol;

use anyhow::{Context, Result, ensure};
use copilot_sdk::{
    Client, ClientMode, CreateSessionOptions, MessageOptions,
    permission::deny_all,
    rpc::{
        AuthLoginAdvanceRequest, AuthLoginBeginRequest, AuthLoginCancelRequest, AuthLoginMethod,
        AuthLoginResultStatus, AuthLoginStep, LoginProviderKind,
    },
    session::Session,
};
use protocol::{Completion, Output, Rejected, Turn};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{ExitCode, Stdio},
    time::Duration,
};
use tokio::{process::Command, time::timeout};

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
    let mut child = runtime(&binary, &profile, &workspace)?.spawn()?;
    let client = Client::from_streams(
        ClientMode::Empty,
        child.stdout.take().context("missing runtime output")?,
        child.stdin.take().context("missing runtime input")?,
        workspace.clone(),
    )?;
    let result = async {
        timeout(Duration::from_secs(8), client.verify_protocol_version()).await??;
        match operation.as_str() {
            "login" => {
                let session = isolated_session(&client, &workspace, None).await?;
                let result = login(&session).await;
                dispose(&client, &session).await;
                let authorized = result?;
                ensure!(
                    active_identity(&client).await?.as_deref() == Some(authorized.as_str()),
                    Rejected::new(401)
                );
                fs::write(&marker, authorized)?;
                out.control(&json!({}))
            }
            "logout" => {
                if active_identity(&client).await? == identity {
                    client.rpc().account().logout_current().await?;
                }
                match fs::remove_file(&marker) {
                    Ok(()) => (),
                    Err(error) if error.kind() == ErrorKind::NotFound => (),
                    Err(error) => return Err(error.into()),
                }
                out.control(&json!({}))
            }
            "inspect" => {
                let result = if active_identity(&client).await? == identity {
                    inspect(&client).await?
                } else {
                    json!({"connected": false})
                };
                out.control(&result)
            }
            _ => {
                ensure!(
                    active_identity(&client).await? == identity,
                    Rejected::unauthorized()
                );
                let turn = turn.as_ref().expect("parsed completion");
                let session = isolated_session(&client, &workspace, Some(turn)).await?;
                let result = complete(&session, turn, out).await;
                dispose(&client, &session).await;
                result
            }
        }
    }
    .await;
    let _ = timeout(Duration::from_secs(2), client.stop()).await;
    let _ = child.kill().await;
    result
}

fn runtime(binary: &Path, profile: &Path, workspace: &Path) -> Result<Command> {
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
    Ok(command)
}

async fn active_identity(client: &Client) -> Result<Option<String>> {
    let auth = timeout(Duration::from_secs(6), client.get_auth_status()).await??;
    if auth.is_authenticated
        && matches!(auth.auth_type.as_deref(), Some("account" | "user"))
        && auth.host.as_deref().is_none_or(|host| {
            matches!(
                host.trim_end_matches('/'),
                "github.com" | "https://github.com"
            )
        })
    {
        return Ok(auth
            .login
            .filter(|login| !login.is_empty())
            .map(|login| login.to_ascii_lowercase()));
    }
    Ok(None)
}

async fn inspect(client: &Client) -> Result<Value> {
    let rpc = client.rpc();
    let account = rpc.account();
    let (models, quotas) = tokio::join!(
        timeout(Duration::from_secs(9), client.list_models()),
        timeout(Duration::from_secs(6), account.get_quota()),
    );
    let models = models??;
    let mut rows = Vec::new();
    if let Ok(Ok(quotas)) = quotas {
        for id in ["chat", "premium_interactions"] {
            let Some(quota) = quotas.quota_snapshots.get(id) else {
                continue;
            };
            let reset_at = quota
                .reset_date
                .as_deref()
                .and_then(|date| {
                    time::OffsetDateTime::parse(
                        date,
                        &time::format_description::well_known::Rfc3339,
                    )
                    .ok()
                })
                .map(time::OffsetDateTime::unix_timestamp)
                .filter(|at| *at >= 0);
            let remaining = quota.remaining_percentage;
            let remaining = if quota.is_unlimited_entitlement {
                Some(100.0)
            } else if (0.0..=100.0).contains(&remaining)
                && !(remaining == 0.0 && quota.usage_allowed_with_exhausted_quota)
            {
                Some(remaining)
            } else {
                None
            };
            if id == "chat" {
                rows.push(json!({"id":id, "remaining_percent":remaining, "reset_at":reset_at}));
            } else {
                rows.extend(models.iter().filter(|m| m.billing.as_ref().and_then(|b| b.multiplier).is_some_and(|n| n > 0.0))
                    .map(|m| json!({"id":id, "model":m.id, "remaining_percent":remaining, "reset_at":reset_at})));
            }
        }
    }
    Ok(
        json!({"connected":true,"models":models.into_iter().map(|m| m.id).collect::<Vec<_>>(),"quotas":rows}),
    )
}

async fn isolated_session(
    client: &Client,
    workspace: &Path,
    turn: Option<&Turn>,
) -> Result<Session> {
    let mut options = CreateSessionOptions::default()
        .with_working_directory(workspace)
        .with_tools(|tools| tools.with_available_tools(Vec::<String>::new()))
        .with_permissions(|permission| permission.with_on_request(deny_all()));
    options.enable_config_discovery = Some(false);
    if let Some(turn) = turn {
        options = options
            .with_model(&turn.model)
            .with_events(|events| events.with_streaming(turn.stream));
        if let Some(effort) = &turn.effort {
            options = options.with_inference(|inference| inference.with_reasoning_effort(effort));
        }
    }
    Ok(client.create_session(options).await?)
}

async fn dispose(client: &Client, session: &Session) {
    let _ = timeout(Duration::from_secs(3), async {
        let _ = session.disconnect().await;
        let _ = client.delete_session(session.id()).await;
    })
    .await;
}

async fn login(session: &Session) -> Result<String> {
    let rpc = session.rpc();
    let accounts = rpc.accounts();
    let flow = accounts.login();
    let login = flow
        .begin(AuthLoginBeginRequest {
            kind: LoginProviderKind::GitHub,
            method: Some(AuthLoginMethod::Web),
            ..Default::default()
        })
        .await?;
    let result = async {
        let AuthLoginStep::OpenUrl(step) = login.step else {
            return Err(Rejected::new(502).into());
        };
        let mut url = url::Url::parse(&step.url)?;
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
        open::that(url.as_str())?;
        loop {
            match flow
                .advance(AuthLoginAdvanceRequest {
                    flow_id: login.flow_id.clone(),
                    input: None,
                })
                .await?
            {
                AuthLoginStep::Awaiting(_) => tokio::time::sleep(Duration::from_millis(150)).await,
                AuthLoginStep::Completed(step)
                    if step.result.status == AuthLoginResultStatus::Completed =>
                {
                    return step
                        .result
                        .login
                        .filter(|login| !login.is_empty())
                        .map(|login| login.to_ascii_lowercase())
                        .context("Copilot authorization did not identify the GitHub account");
                }
                AuthLoginStep::Completed(step)
                    if step.result.status == AuthLoginResultStatus::NeedsPlaintextConsent =>
                {
                    return Err(Rejected::new(403).into());
                }
                _ => return Err(Rejected::new(401).into()),
            }
        }
    }
    .await;
    if result.is_err() {
        let _ = timeout(
            Duration::from_secs(2),
            flow.cancel(AuthLoginCancelRequest {
                flow_id: login.flow_id,
            }),
        )
        .await;
    }
    result
}

async fn complete(session: &Session, turn: &Turn, out: &mut Output) -> Result<()> {
    let mut completion = Completion::new(out, turn);
    let mut events = session.subscribe();
    let send = session.send_and_wait(
        MessageOptions::from(turn.prompt.as_str()).with_wait_timeout(Duration::from_secs(240)),
    );
    tokio::pin!(send);
    let mut provider_error = None;
    let result = loop {
        tokio::select! {
            biased;
            event = events.recv() => {
                let Ok(event) = event else { break send.await };
                match event.event_type.as_str() {
                    "session.error" if event.data["errorCode"].as_str() == Some("rate_limited") => {
                        provider_error = Some(Rejected::rate_limited());
                    }
                    "assistant.message_delta" if event.agent_id.is_none() => {
                        if let Some(text) = event.data["deltaContent"].as_str() {
                            completion.delta(text)?;
                        }
                    }
                    _ => (),
                }
            }
            result = &mut send => break result,
        }
    };
    if let Some(error) = provider_error {
        return Err(error.into());
    }
    let response = result?.context("Copilot returned no assistant response")?;
    let answer = response.data["content"]
        .as_str()
        .context("Copilot returned no text")?;
    completion.finish(answer)
}
