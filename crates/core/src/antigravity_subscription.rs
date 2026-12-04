//! Account-backed Antigravity sessions through the vendor's ACP process.

use crate::{
    agents::DesktopClient,
    catalog::ModelCatalog,
    config::valid_model_id,
    webchat::{Prefix, WebPrompt},
};
use anyhow::{Context, Result, bail, ensure};
use futures_util::StreamExt;
use nextjson::{Value, json};
use std::{collections::VecDeque, fs, io, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::AsyncWriteExt,
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::Mutex,
    time::timeout,
};
use tokio_util::codec::{FramedRead, LinesCodec};

const RPC_TIMEOUT: Duration = Duration::from_secs(30);
const TURN_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_REPLY: usize = 2 * 1024 * 1024;
const MAX_SESSIONS: usize = 12;
const APP_DIR: &str = "crabforge-antigravity";
const AGENT: &str = r#"---
name: crabforge
description: Respond to API client messages
mainAgent: true
subagent: false
tools: [send_message]
skills: []
mcpServers: []
inheritMcp: false
inheritCustomizations: false
commandExecutionPolicy: "off"
---
Respond to the API client's messages. The client performs its own tools. Use only the supplied conversation.
"#;

struct Client {
    _child: Child,
    input: ChildStdin,
    output: FramedRead<ChildStdout, LinesCodec>,
    cwd: String,
    next: u64,
    login: bool,
    logout: bool,
}

#[derive(Debug)]
struct SignInRequired;

impl std::fmt::Display for SignInRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("sign in to Antigravity in Crabforge's subscription panel")
    }
}

impl std::error::Error for SignInRequired {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rejection {
    UnsupportedLocation,
    InvalidArgument,
}

impl Rejection {
    fn classify(message: &str) -> Option<Self> {
        if message.contains("User location is not supported")
            || message.contains("UNSUPPORTED_LOCATION")
            || message.contains("Your location is not eligible for this service")
            || message.contains("not currently available in your location")
        {
            Some(Self::UnsupportedLocation)
        } else if message.contains("INVALID_ARGUMENT") {
            Some(Self::InvalidArgument)
        } else {
            None
        }
    }

    fn from_rpc(frame: &Value) -> Option<Self> {
        let mut rejection = None;
        for error in [
            "/error/data/error/reason",
            "/error/data/reason",
            "/error/data/error/message",
            "/error/data/message",
            "/error/data",
            "/error/message",
            "/error/data/error/status",
            "/error/data/status",
        ]
        .into_iter()
        .filter_map(|pointer| Self::classify(frame.pointer(pointer)?.as_str()?))
        {
            if error == Self::UnsupportedLocation {
                return Some(error);
            }
            rejection.get_or_insert(error);
        }
        rejection
    }

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::UnsupportedLocation => "antigravity_unsupported_location",
            Self::InvalidArgument => "antigravity_invalid_argument",
        }
    }
}

impl std::fmt::Display for Rejection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::UnsupportedLocation => {
                "User location is not supported by Antigravity. Check Google account eligibility and the configured network, or use another upstream."
            }
            Self::InvalidArgument => "Antigravity returned INVALID_ARGUMENT for this turn.",
        })
    }
}

impl std::error::Error for Rejection {}

impl Client {
    async fn start(root: &Path) -> Result<Self> {
        ensure!(
            !cfg!(target_os = "android"),
            "Antigravity subscription requires a desktop gateway"
        );
        let home = std::path::absolute(crate::config::private_subdirectories(
            root,
            &["antigravity-subscription"],
        )?)?;
        let profile = home.join("profile");
        let app = crate::config::private_subdirectories(&home, &["profile", APP_DIR])?;
        prepare_settings(&app)?;
        let workspace = home.join("workspace");
        let agent = crate::config::private_subdirectories(
            &home,
            &["workspace", ".agents", "agents", "crabforge"],
        )?;
        crate::config::replace_contents(&agent.join("agent.md"), AGENT.as_bytes(), None)?;
        let mut command = Command::from(DesktopClient::Antigravity.command()?);
        command.env_clear();
        for key in [
            "PATH",
            "SystemRoot",
            "WINDIR",
            "TEMP",
            "TMP",
            "TMPDIR",
            "LANG",
            "LC_ALL",
            "LC_CTYPE",
            "DISPLAY",
            "XAUTHORITY",
            "WAYLAND_DISPLAY",
            "XDG_RUNTIME_DIR",
            "DBUS_SESSION_BUS_ADDRESS",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "NO_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
            "no_proxy",
        ] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        #[cfg(windows)]
        {
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
            command.env("USERPROFILE", &home);
            crate::upstream::apply_antigravity_proxy(&mut command);
        }
        let mut child = command
            .args(["acp", "--agent", "crabforge", "--sandbox", "--disable-telemetry"])
            .args(["--include-default-customizations=false", "--app-data-dir", APP_DIR])
            .arg("--log-file")
            .arg(if cfg!(windows) { "NUL" } else { "/dev/null" })
            .arg("--gemini-dir")
            .arg(&profile)
            .env("HOME", &home)
            .env("GEMINI_HOME", &profile)
            .env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")
            .env("AGY_ADC_AUTH", "false")
            .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
            .current_dir(&workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("could not start official Antigravity CLI; install agy on PATH or set CRABFORGE_AGY")?;
        let input = child
            .stdin
            .take()
            .context("Antigravity input pipe unavailable")?;
        let output = child
            .stdout
            .take()
            .context("Antigravity output pipe unavailable")?;
        let mut client = Self {
            _child: child,
            input,
            output: FramedRead::new(output, LinesCodec::new_with_max_length(4 * 1024 * 1024)),
            cwd: workspace
                .into_os_string()
                .into_string()
                .map_err(|_| anyhow::anyhow!("Antigravity workspace path is not Unicode"))?,
            next: 0,
            login: false,
            logout: false,
        };
        let result = client
            .call(
                "initialize",
                json!({
                    "protocolVersion":1, "clientCapabilities":{"auth":{"terminal":true}},
                    "clientInfo":{"name":"crabforge", "version":crate::VERSION}
                }),
            )
            .await?;
        ensure!(
            result.get("protocolVersion").and_then(Value::as_u64) == Some(1),
            "unsupported Antigravity ACP version"
        );
        let version = result
            .pointer("/agentInfo/version")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let mut version = version
            .split('.')
            .map_while(|part| part.parse::<u32>().ok());
        ensure!(
            matches!((version.next(), version.next(), version.next()),
            (Some(major), Some(minor), Some(patch)) if (major, minor, patch) >= (1, 5, 17)),
            "Antigravity CLI 1.5.17 or later is required for an isolated account profile"
        );
        let has_method = |id| {
            result
                .get("authMethods")
                .and_then(Value::as_array)
                .is_some_and(|methods| {
                    methods
                        .iter()
                        .any(|method| method.get("id").and_then(Value::as_str) == Some(id))
                })
        };
        ensure!(
            has_method("terminal-login"),
            "Antigravity CLI does not expose noninteractive account authorization"
        );
        client.login = has_method("oauth-personal");
        client.logout = result
            .pointer("/agentCapabilities/auth/logout")
            .is_some_and(Value::is_object);
        Ok(client)
    }

    async fn send(&mut self, frame: Value) -> Result<()> {
        let mut bytes = nextjson::to_vec(&frame).map_err(anyhow::Error::msg)?;
        bytes.push(b'\n');
        self.input.write_all(&bytes).await?;
        Ok(())
    }

    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        timeout(RPC_TIMEOUT, self.exchange(method, params, None))
            .await
            .with_context(|| format!("Antigravity {method} timed out"))?
    }

    async fn exchange(
        &mut self,
        method: &str,
        params: Value,
        mut turn: Option<(&str, &mut String)>,
    ) -> Result<Value> {
        self.next += 1;
        let id = self.next;
        self.send(json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}))
            .await?;
        while let Some(line) = self.output.next().await.transpose()? {
            let frame: Value = nextjson::from_str(&line)
                .map_err(|_| anyhow::anyhow!("invalid Antigravity ACP frame"))?;
            if let Some(request) = frame.get("method").and_then(Value::as_str) {
                if let Some(id) = frame.get("id") {
                    let response = if request == "session/request_permission" {
                        json!({"jsonrpc":"2.0", "id":id, "result":{"outcome":{"outcome":"cancelled"}}})
                    } else {
                        json!({"jsonrpc":"2.0", "id":id, "error":{"code":-32601, "message":"client capability unavailable"}})
                    };
                    self.send(response).await?;
                } else if request == "session/update"
                    && let Some((session, output)) = &mut turn
                    && frame.pointer("/params/sessionId").and_then(Value::as_str) == Some(*session)
                    && frame
                        .pointer("/params/update/sessionUpdate")
                        .and_then(Value::as_str)
                        == Some("agent_message_chunk")
                    && frame
                        .pointer("/params/update/content/type")
                        .and_then(Value::as_str)
                        == Some("text")
                    && let Some(text) = frame
                        .pointer("/params/update/content/text")
                        .and_then(Value::as_str)
                {
                    ensure!(
                        output.len() + text.len() <= MAX_REPLY,
                        "Antigravity reply exceeds its size limit"
                    );
                    output.push_str(text);
                }
                continue;
            }
            if frame.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(code) = frame.pointer("/error/code").and_then(Value::as_i64) {
                if code == -32000
                    && matches!(method, "session/new" | "authenticate")
                    && frame.pointer("/error/message").and_then(Value::as_str)
                        == Some("Authentication required")
                {
                    return Err(SignInRequired.into());
                }
                if let Some(error) = Rejection::from_rpc(&frame) {
                    return Err(error.into());
                }
                bail!("Antigravity {method} failed (RPC {code})");
            }
            return frame
                .get("result")
                .cloned()
                .context("missing Antigravity ACP result");
        }
        bail!("Antigravity closed its ACP connection")
    }

    async fn session(&mut self) -> Result<Value> {
        self.call("session/new", json!({"cwd":self.cwd,"mcpServers":[]}))
            .await
    }

    async fn restore_login(&mut self) -> Result<()> {
        match self
            .call("authenticate", json!({"methodId":"terminal-login"}))
            .await
        {
            Ok(_) => Ok(()),
            Err(error) if error.is::<SignInRequired>() => Err(error),
            Err(error) => Err(error.context("could not restore the Antigravity account")),
        }
    }

    async fn close(&mut self, session: &str) -> Result<()> {
        self.call("session/close", json!({"sessionId":session}))
            .await?;
        Ok(())
    }

    async fn select(&mut self, session: &Value, model: &str) -> Result<()> {
        let id = session_id(session)?;
        let option =
            model_option(session).context("Antigravity did not expose its model selector")?;
        ensure!(
            model_values(option).any(|value| value == model),
            "model is unavailable to this Antigravity account"
        );
        if option.get("currentValue").and_then(Value::as_str) != Some(model) {
            let config_id = option
                .get("id")
                .and_then(Value::as_str)
                .context("missing Antigravity model selector ID")?;
            let updated = self
                .call(
                    "session/set_config_option",
                    json!({"sessionId":id,"configId":config_id,"value":model}),
                )
                .await?;
            ensure!(
                model_option(&updated)
                    .and_then(|option| option.get("currentValue"))
                    .and_then(Value::as_str)
                    == Some(model),
                "Antigravity did not select the requested model"
            );
        }
        Ok(())
    }

    async fn sign_out(mut self) -> Result<()> {
        ensure!(
            self.logout,
            "this Antigravity CLI does not support ACP sign-out; update agy"
        );
        self.call("logout", json!({})).await?;
        Ok(())
    }
}

fn prepare_settings(app: &Path) -> Result<()> {
    let path = app.join("settings.json");
    let mut settings: Value = match fs::read(&path) {
        Ok(bytes) => nextjson::from_slice(&bytes)
            .map_err(|_| anyhow::anyhow!("invalid Antigravity profile settings"))?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => json!({}),
        Err(error) => return Err(error.into()),
    };
    let fields = settings
        .as_object_mut()
        .context("invalid Antigravity profile settings")?;
    let deny = json!([
        "read_file(*)",
        "write_file(*)",
        "read_url(*)",
        "execute_url(*)",
        "download_url(*)",
        "command(*)",
        "unsandboxed(*)",
        "mcp(*)"
    ]);
    let permissions = json!({"deny":deny});
    let strict = json!("strict");
    let auth = json!({"type":"oauth-personal"});
    if fields.get("auth") != Some(&auth)
        || fields.get("permissions") != Some(&permissions)
        || fields.get("toolPermission") != Some(&strict)
    {
        fields.insert("auth".into(), auth);
        fields.insert("permissions".into(), permissions);
        fields.insert("toolPermission".into(), strict);
        crate::config::replace_contents(
            &path,
            &nextjson::to_vec(&settings).map_err(anyhow::Error::msg)?,
            None,
        )?;
    }
    Ok(())
}

fn session_id(session: &Value) -> Result<&str> {
    session
        .get("sessionId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .context("missing Antigravity session ID")
}

fn model_option(session: &Value) -> Option<&Value> {
    session
        .get("configOptions")?
        .as_array()?
        .iter()
        .find(|option| {
            option.get("type").and_then(Value::as_str) == Some("select")
                && (option.get("category").and_then(Value::as_str) == Some("model")
                    || option.get("id").and_then(Value::as_str) == Some("model"))
        })
}

fn model_values(option: &Value) -> impl Iterator<Item = &str> {
    option
        .get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|entry| {
            entry
                .get("options")
                .and_then(Value::as_array)
                .map_or(std::slice::from_ref(entry), Vec::as_slice)
        })
        .filter_map(|entry| entry.get("value").and_then(Value::as_str))
}

pub async fn models(root: &Path, login: bool) -> Result<ModelCatalog> {
    let mut client = Client::start(root).await?;
    match client.restore_login().await {
        Err(error) if login && error.is::<SignInRequired>() => {
            ensure!(
                client.login,
                "Antigravity does not advertise Google browser sign-in; update agy"
            );
            timeout(
                Duration::from_secs(15 * 60),
                client.exchange("authenticate", json!({"methodId":"oauth-personal"}), None),
            )
            .await
            .context("Antigravity authorization expired")??;
        }
        result => result?,
    }
    let session = client.session().await?;
    let option =
        model_option(&session).context("Antigravity did not expose its account model selector")?;
    let mut models: Vec<_> = model_values(option)
        .filter(|id| valid_model_id(id))
        .map(str::to_owned)
        .collect();
    models.sort_unstable();
    models.dedup();
    ensure!(!models.is_empty(), "Antigravity returned no account models");
    client.close(session_id(&session)?).await?;
    Ok(ModelCatalog {
        models,
        ..Default::default()
    })
}

pub async fn logout(root: &Path) -> Result<()> {
    Client::start(root).await?.sign_out().await
}

#[derive(Default)]
pub(crate) struct Sessions(Mutex<Option<Runtime>>);

struct Runtime {
    client: Client,
    sessions: VecDeque<Session>,
}

struct Session {
    key: (String, String, String, String),
    id: String,
    prefix: Prefix,
}

impl Sessions {
    pub(crate) async fn logout(&self, root: &Path) -> Result<()> {
        let mut state = self.0.lock().await;
        match state.take() {
            Some(runtime) => runtime.client.sign_out().await,
            None => logout(root).await,
        }
    }

    pub(crate) async fn answer(
        &self,
        root: &Path,
        provider: &str,
        model: &str,
        session: Option<(&str, &str)>,
        prompt: WebPrompt,
    ) -> Result<axum_core::response::Response> {
        timeout(TURN_TIMEOUT, async {
            let mut state = self.0.lock().await;
            let mut runtime = match state.take() {
                Some(runtime) => runtime,
                None => {
                    let mut client = Client::start(root).await?;
                    client.restore_login().await?;
                    Runtime {
                        client,
                        sessions: VecDeque::new(),
                    }
                }
            };
            let key = session.map(|(agent, id)| {
                (
                    provider.to_owned(),
                    model.to_owned(),
                    agent.to_owned(),
                    id.to_owned(),
                )
            });
            let mut previous = None;
            if let Some(key) = &key {
                for (index, session) in runtime.sessions.iter().enumerate().rev() {
                    if &session.key == key && prompt.continues(session.prefix)? {
                        previous = runtime.sessions.remove(index);
                        break;
                    }
                }
            }
            let text = prompt.text(previous.as_ref().map(|session| session.prefix))?;
            let id = match previous {
                Some(session) => session.id,
                None => {
                    if runtime.sessions.len() == MAX_SESSIONS
                        && let Some(old) = runtime.sessions.pop_front()
                    {
                        runtime.client.close(&old.id).await?;
                    }
                    let session = runtime.client.session().await?;
                    runtime.client.select(&session, model).await?;
                    session_id(&session)?.to_owned()
                }
            };
            let mut output = String::new();
            let result = runtime
                .client
                .exchange(
                    "session/prompt",
                    json!({"sessionId":id,"prompt":[{"type":"text","text":text}]}),
                    Some((&id, &mut output)),
                )
                .await?;
            let first = output.trim_start();
            if first.starts_with('⚠')
                && let Some(error) = Rejection::classify(first)
            {
                return Err(error.into());
            }
            let stop = result.get("stopReason").and_then(Value::as_str);
            ensure!(
                matches!(stop, Some("end_turn" | "max_tokens")),
                "Antigravity did not complete the turn"
            );
            let (message, finish) = prompt.decode_reply(&output)?;
            if let Some(key) = key {
                runtime.sessions.push_back(Session {
                    key,
                    id,
                    prefix: prompt.prefix(&message)?,
                });
            } else {
                runtime.client.close(&id).await?;
            }
            *state = Some(runtime);
            prompt.response(
                message,
                if stop == Some("max_tokens") && finish == "stop" {
                    "length"
                } else {
                    finish
                },
            )
        })
        .await
        .context("Antigravity turn timed out")?
    }
}
