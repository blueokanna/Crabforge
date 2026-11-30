//! Managed ChatGPT authorization and thread execution over Codex App Server stdio.

use crate::{
    agents::DesktopClient,
    catalog::ModelCatalog,
    webchat::{Prefix, WebPrompt},
};
use anyhow::{Context, Result, bail, ensure};
use futures_util::StreamExt;
use nextjson::{NsonSerialize, Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    path::Path,
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::AsyncWriteExt,
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::{Mutex, oneshot},
    time::timeout,
};
use tokio_util::codec::{FramedRead, LinesCodec};

const RPC_TIMEOUT: Duration = Duration::from_secs(30);
const LOGIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const TURN_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_FRAME: usize = 4 * 1024 * 1024;
const MAX_THREADS: usize = 16;

struct Server {
    _child: Child,
    input: ChildStdin,
    output: FramedRead<ChildStdout, LinesCodec>,
    next_id: u64,
    early: VecDeque<Value>,
}

impl Server {
    async fn start(root: &Path) -> Result<Self> {
        ensure!(
            !cfg!(target_os = "android"),
            "Codex subscription requires a desktop gateway"
        );
        let home = std::path::absolute(root.join("codex-subscription"))?;
        let workspace = home.join("workspace");
        std::fs::create_dir_all(&workspace)?;
        let mut command = Command::from(DesktopClient::Codex.command()?);
        #[cfg(windows)]
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        let mut child = command
            .args(["app-server", "--stdio", "--strict-config"])
            .args([
                "--disable",
                "shell_tool",
                "--disable",
                "apps",
                "--disable",
                "plugins",
            ])
            .args([
                "--disable",
                "multi_agent",
                "--disable",
                "multi_agent_v2",
                "--disable",
                "skill_search",
            ])
            .args([
                "--config",
                "web_search=\"disabled\"",
                "--config",
                "mcp_servers={}",
            ])
            .args([
                "--config",
                "model_provider=\"openai\"",
                "--config",
                "forced_login_method=\"chatgpt\"",
            ])
            .args(["--config", "cli_auth_credentials_store=\"auto\""])
            .env("CODEX_HOME", home)
            .env_remove("OPENAI_API_KEY")
            .env_remove("CODEX_API_KEY")
            .env_remove("OPENAI_BASE_URL")
            .current_dir(workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context(
                "could not start official Codex CLI; install it on PATH or set CRABFORGE_CODEX",
            )?;
        let input = child.stdin.take().context("Codex input pipe unavailable")?;
        let stdout = child
            .stdout
            .take()
            .context("Codex output pipe unavailable")?;
        let mut server = Self {
            _child: child,
            input,
            output: FramedRead::new(stdout, LinesCodec::new_with_max_length(MAX_FRAME)),
            next_id: 0,
            early: VecDeque::new(),
        };
        server
            .call(
                "initialize",
                json!({
                    "clientInfo": {"name":"crabforge", "version": crate::VERSION},
                    "capabilities": {"experimentalApi": true}
                }),
                None,
            )
            .await
            .context("Codex App Server initialization failed")?;
        timeout(RPC_TIMEOUT, server.send(json!({"method":"initialized"}))).await??;
        Ok(server)
    }

    async fn send(&mut self, value: Value) -> Result<()> {
        let mut bytes = nextjson::to_vec(&value).map_err(anyhow::Error::msg)?;
        bytes.push(b'\n');
        self.input.write_all(&bytes).await?;
        Ok(())
    }

    async fn read(&mut self) -> Result<Value> {
        loop {
            let Some(line) = self.output.next().await.transpose()? else {
                bail!("Codex App Server closed its stdio connection");
            };
            let frame: Value = nextjson::from_str(&line)
                .map_err(|_| anyhow::anyhow!("invalid Codex App Server frame"))?;
            if frame.get("method").is_some()
                && let Some(id) = frame.get("id")
            {
                self.send(json!({"id":id,"error":{"code":-32601,"message":"Crabforge does not grant Codex local tool permissions"}})).await?;
                continue;
            }
            return Ok(frame);
        }
    }

    async fn call(
        &mut self,
        method: &str,
        params: Value,
        early_method: Option<&str>,
    ) -> Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        self.early.clear();
        timeout(RPC_TIMEOUT, async {
            self.send(json!({"id":id,"method":method,"params":params}))
                .await?;
            loop {
                let frame = self.read().await?;
                if frame.get("id").and_then(Value::as_u64) == Some(id) {
                    if let Some(error) = frame.get("error") {
                        let code = error
                            .get("code")
                            .and_then(Value::as_i64)
                            .unwrap_or_default();
                        bail!("Codex {method} failed (RPC {code})");
                    }
                    return frame
                        .get("result")
                        .cloned()
                        .context("Codex RPC result missing");
                }
                if let Some(wanted) = early_method
                    && let Some(method) = frame.get("method").and_then(Value::as_str)
                    && (method == wanted
                        || wanted == "turn/completed" && method == "item/completed")
                {
                    ensure!(
                        self.early.len() < 64,
                        "too many pending Codex notifications"
                    );
                    self.early.push_back(frame);
                }
            }
        })
        .await
        .with_context(|| format!("Codex {method} timed out"))?
    }

    async fn notification(&mut self) -> Result<Value> {
        if let Some(frame) = self.early.pop_front() {
            return Ok(frame);
        }
        self.read().await
    }

    async fn signed_in(&mut self) -> Result<bool> {
        let result = self
            .call("account/read", json!({"refreshToken":false}), None)
            .await?;
        Ok(result.pointer("/account/type").and_then(Value::as_str) == Some("chatgpt"))
    }

    async fn models(&mut self) -> Result<ModelCatalog> {
        ensure!(
            self.signed_in().await?,
            "sign in to ChatGPT in Crabforge's subscription panel"
        );
        let mut cursor = Value::Null;
        let mut seen_cursors = BTreeSet::new();
        let mut seen_models = BTreeSet::new();
        let mut catalog = ModelCatalog::default();
        for _ in 0..16 {
            let result = self
                .call(
                    "model/list",
                    json!({"cursor":cursor,"limit":100,"includeHidden":false}),
                    None,
                )
                .await?;
            for entry in result
                .get("data")
                .and_then(Value::as_array)
                .context("invalid Codex model directory")?
            {
                let Some(model) = entry
                    .get("model")
                    .and_then(Value::as_str)
                    .filter(|id| crate::config::valid_model_id(id))
                else {
                    continue;
                };
                if entry.get("hidden").and_then(Value::as_bool) == Some(true)
                    || !seen_models.insert(model.to_owned())
                {
                    continue;
                }
                catalog.models.push(model.to_owned());
                let tiers = service_tiers(entry);
                if !tiers.is_empty() {
                    catalog.model_service_tiers.insert(model.to_owned(), tiers);
                }
                if let Some(levels) = entry
                    .get("supportedReasoningEfforts")
                    .and_then(Value::as_array)
                {
                    let levels: Vec<_> = levels
                        .iter()
                        .filter_map(|entry| entry.get("reasoningEffort").and_then(Value::as_str))
                        .filter(|level| crate::config::effort::rank(level).is_some())
                        .map(str::to_owned)
                        .collect();
                    if !levels.is_empty() {
                        catalog
                            .model_reasoning_levels
                            .insert(model.to_owned(), levels);
                    }
                }
            }
            let Some(next) = result.get("nextCursor").and_then(Value::as_str) else {
                ensure!(
                    !catalog.models.is_empty(),
                    "Codex returned no visible models"
                );
                return Ok(catalog);
            };
            ensure!(
                seen_cursors.insert(next.to_owned()),
                "repeated Codex model directory cursor"
            );
            cursor = json!(next);
        }
        bail!("Codex model directory exceeds its page limit")
    }
}

fn service_tiers(entry: &Value) -> Vec<crate::catalog::ServiceTier> {
    let Some(tiers) = entry.get("serviceTiers").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    tiers
        .iter()
        .filter_map(|tier| {
            let id = tier.get("id")?.as_str()?.trim();
            if id.is_empty() || !seen.insert(id) {
                return None;
            }
            Some(crate::catalog::ServiceTier {
                id: id.to_owned(),
                name: tier
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .into(),
                description: tier
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
            })
        })
        .collect()
}

pub async fn models(root: &Path) -> Result<ModelCatalog> {
    timeout(Duration::from_secs(60), async {
        Server::start(root).await?.models().await
    })
    .await
    .context("Codex model directory timed out")?
}

pub(crate) async fn rate_limits(root: &Path) -> Result<Value> {
    timeout(Duration::from_secs(60), async {
        let mut server = Server::start(root).await?;
        ensure!(
            server.signed_in().await?,
            "sign in to ChatGPT in Crabforge's subscription panel"
        );
        server
            .call("account/rateLimits/read", Value::Null, None)
            .await
    })
    .await
    .context("Codex account usage timed out")?
}

#[derive(NsonSerialize)]
pub struct Authorization {
    pub url: String,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

impl Authorization {
    pub fn open(&self) -> Result<()> {
        open::that_detached(&self.url)
            .context("could not open OpenAI authorization in the system browser")
    }
}

pub enum Connection {
    Ready(ModelCatalog),
    Authorize(Authorization, Box<Login>),
}

pub struct Login {
    server: Server,
    id: String,
}

pub async fn connect(root: &Path, device_code: bool) -> Result<Connection> {
    let mut server = Server::start(root).await?;
    if server.signed_in().await? {
        return server.models().await.map(Connection::Ready);
    }
    let (kind, url_field, context) = if device_code {
        (
            "chatgptDeviceCode",
            "verificationUrl",
            "could not request a ChatGPT device code; check connectivity and that device authorization is enabled in ChatGPT settings",
        )
    } else {
        (
            "chatgpt",
            "authUrl",
            "could not start ChatGPT browser authorization; check for another Codex sign-in in progress or use a device code",
        )
    };
    let reply = server
        .call(
            "account/login/start",
            json!({"type":kind}),
            Some("account/login/completed"),
        )
        .await
        .context(context)?;
    ensure!(
        reply.get("type").and_then(Value::as_str) == Some(kind),
        "unexpected Codex login response"
    );
    let field = |key| {
        reply
            .get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .context("incomplete Codex login response")
    };
    let url = url::Url::parse(field(url_field)?)?;
    ensure!(
        url.scheme() == "https"
            && url.host_str() == Some("auth.openai.com")
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none(),
        "unexpected ChatGPT authorization URL"
    );
    let code = if device_code {
        let code = field("userCode")?;
        ensure!(
            code.len() <= 64
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'),
            "invalid Codex device code"
        );
        Some(code.to_owned())
    } else {
        None
    };
    Ok(Connection::Authorize(
        Authorization {
            url: url.into(),
            code,
        },
        Box::new(Login {
            server,
            id: field("loginId")?.to_owned(),
        }),
    ))
}

impl Login {
    pub async fn finish(
        mut self,
        mut cancel: oneshot::Receiver<()>,
    ) -> Result<Option<ModelCatalog>> {
        timeout(LOGIN_TIMEOUT, async {
            loop {
                let message = tokio::select! {
                    biased;
                    _ = &mut cancel => {
                        self.server
                            .call("account/login/cancel", json!({"loginId":self.id}), None)
                            .await?;
                        return Ok(None);
                    }
                    message = self.server.notification() => message?,
                };
                if message.get("method").and_then(Value::as_str) == Some("account/login/completed")
                    && message.pointer("/params/loginId").and_then(Value::as_str) == Some(&self.id)
                {
                    ensure!(
                        message.pointer("/params/success").and_then(Value::as_bool) == Some(true),
                        "ChatGPT authorization failed or expired"
                    );
                    break;
                }
            }
            self.server.models().await.map(Some)
        })
        .await
        .context("ChatGPT authorization expired")?
    }
}

pub async fn logout(root: &Path) -> Result<()> {
    Server::start(root)
        .await?
        .call("account/logout", json!({}), None)
        .await?;
    Ok(())
}

#[derive(Default)]
pub(crate) struct Threads(Mutex<Option<Runtime>>);

struct Runtime {
    server: Server,
    threads: VecDeque<Thread>,
}

struct Thread {
    key: (String, String, String, String),
    id: String,
    default_effort: Option<String>,
    prefix: Prefix,
}

impl Threads {
    pub(crate) async fn logout(&self, root: &Path) -> Result<()> {
        let mut state = self.0.lock().await;
        if let Some(mut runtime) = state.take()
            && runtime
                .server
                .call("account/logout", json!({}), None)
                .await
                .is_ok()
        {
            return Ok(());
        }
        logout(root).await
    }

    pub(crate) async fn answer(
        &self,
        root: &Path,
        provider: &str,
        model: &str,
        session: Option<(&str, &str)>,
        prompt: WebPrompt,
        effort: Option<&str>,
    ) -> Result<axum_core::response::Response> {
        timeout(TURN_TIMEOUT, async {
            let mut state = self.0.lock().await;
            let mut runtime = match state.take() {
                Some(rt) => rt,
                None => {
                    let mut server = Server::start(root).await?;
                    ensure!(
                        server.signed_in().await?,
                        "sign in to ChatGPT in Crabforge's subscription panel"
                    );
                    Runtime {
                        server,
                        threads: VecDeque::new(),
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
                for (index, thread) in runtime.threads.iter().enumerate().rev() {
                    if &thread.key == key && prompt.continues(thread.prefix)? {
                        previous = runtime.threads.remove(index);
                        break;
                    }
                }
            }
            let text = prompt.text(previous.as_ref().map(|thread| thread.prefix))?;
            let (id, default_effort) = match previous {
                Some(thread) => (thread.id, thread.default_effort),
                None => runtime.open_thread(model).await?,
            };
            let output = runtime
                .turn(
                    &id,
                    &text,
                    effort.or(default_effort.as_deref()),
                    prompt.service_tier(),
                )
                .await?;
            let (message, finish) = prompt.decode_reply(&output)?;
            if let Some(key) = key {
                runtime.threads.push_back(Thread {
                    key,
                    id,
                    default_effort,
                    prefix: prompt.prefix(&message)?,
                });
            } else {
                runtime.close_thread(&id).await?;
            }
            *state = Some(runtime);
            prompt.response(message, finish)
        })
        .await
        .context("Codex subscription turn timed out")?
    }
}

impl Runtime {
    async fn close_thread(&mut self, id: &str) -> Result<()> {
        self.server
            .call("thread/unsubscribe", json!({"threadId":id}), None)
            .await?;
        Ok(())
    }

    async fn open_thread(&mut self, model: &str) -> Result<(String, Option<String>)> {
        if self.threads.len() == MAX_THREADS
            && let Some(old) = self.threads.pop_front()
        {
            self.close_thread(&old.id).await?;
        }
        let result = self.server.call("thread/start", json!({
            "model":model, "allowProviderModelFallback":false, "approvalPolicy":"never",
            "sandbox":"read-only", "environments":[], "ephemeral":true,
            "baseInstructions":"Respond to the API client's messages. The API client performs its own tools. Do not use local or hosted tools."
        }), None).await?;
        let id = result
            .pointer("/thread/id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .context("missing Codex thread ID")?;
        let effort = result
            .get("reasoningEffort")
            .and_then(Value::as_str)
            .map(str::to_owned);
        Ok((id, effort))
    }

    async fn turn(
        &mut self,
        thread: &str,
        text: &str,
        effort: Option<&str>,
        service_tier: Option<&str>,
    ) -> Result<String> {
        const FINISHED: &str = "turn/completed";
        let mut params =
            json!({"threadId":thread,"input":[{"type":"text","text":text,"text_elements":[]}]});
        if let Some(effort) = effort {
            params
                .as_object_mut()
                .expect("turn parameters")
                .insert("effort".into(), effort.into());
        }
        if let Some(tier) = service_tier {
            params
                .as_object_mut()
                .expect("turn parameters")
                .insert("serviceTierForTurn".into(), tier.into());
        }
        let result = self
            .server
            .call("turn/start", params, Some(FINISHED))
            .await?;
        let id = result
            .pointer("/turn/id")
            .and_then(Value::as_str)
            .context("missing Codex turn ID")?;
        let mut output = String::new();
        let mut final_answer = false;
        loop {
            let frame = self.server.notification().await?;
            let Some(params) = frame.get("params") else {
                continue;
            };
            if params.get("threadId").and_then(Value::as_str) != Some(thread) {
                continue;
            }
            match frame.get("method").and_then(Value::as_str) {
                Some("item/completed")
                    if params.get("turnId").and_then(Value::as_str) == Some(id)
                        && params.pointer("/item/type").and_then(Value::as_str)
                            == Some("agentMessage") =>
                {
                    let text = params
                        .pointer("/item/text")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let phase = params.pointer("/item/phase").and_then(Value::as_str);
                    if phase == Some("final_answer") || (!final_answer && phase.is_none()) {
                        ensure!(
                            text.len() <= MAX_FRAME / 2,
                            "Codex response exceeds its size limit"
                        );
                        output = text.to_owned();
                        final_answer = phase.is_some();
                    }
                }
                Some(FINISHED)
                    if params.pointer("/turn/id").and_then(Value::as_str) == Some(id) =>
                {
                    ensure!(
                        params.pointer("/turn/status").and_then(Value::as_str) == Some("completed"),
                        "Codex turn failed; check the subscription status, model access and usage limits"
                    );
                    ensure!(
                        !output.is_empty(),
                        "Codex completed without an assistant answer"
                    );
                    return Ok(output);
                }
                _ => {}
            }
        }
    }
}
