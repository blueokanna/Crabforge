use super::{Config, MAX_FRAME};
use crate::{process_group::ProcessGroup, translate::sse, upstream::ForwardClient};
use anyhow::{Context, Result, bail, ensure};
use axum_core::response::Response;
use bytes::Bytes;
use futures_util::{StreamExt, stream::BoxStream};
use http::{HeaderMap, HeaderName, HeaderValue, Method, Request, header};
use http_body_util::{BodyExt, Limited};
use nextjson::{Value, json};
use std::{process::Stdio, sync::Arc, time::Duration};
use tokio::{
    io::AsyncWriteExt,
    process::{Child, ChildStdin, Command},
};
use url::Url;

mod inbox;
pub(super) use inbox::{ChangeLog, Changes};
use inbox::{Inbox, Reader};

type Events = BoxStream<'static, Result<(String, String)>>;

#[derive(Debug)]
pub(super) struct Expired;

impl std::fmt::Display for Expired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MCP server session expired")
    }
}
impl std::error::Error for Expired {}

pub(super) enum Transport {
    Stdio(Box<Process>),
    Http(Box<Remote>),
}

pub(super) struct Process {
    child: Child,
    _group: ProcessGroup,
    input: ChildStdin,
    output: Inbox,
}

pub(super) struct Remote {
    url: Url,
    client: Arc<ForwardClient>,
    headers: HeaderMap,
    events: Option<Inbox>,
    changes: Changes,
    watcher: Option<Reader>,
}

pub(super) fn events(response: Response) -> Events {
    let mut stream = response.into_body().into_data_stream();
    Box::pin(async_stream::try_stream! {
        let mut parser=sse::Parser::default();
        while let Some(chunk)=stream.next().await {
            for byte in chunk? {
                if let Some(frame)=parser.push(byte)?{yield frame;}
            }
        }
        parser.finish()?;
    })
}

pub(super) fn decode(bytes: &[u8]) -> Result<Value> {
    let message = nextjson::from_slice::<Value>(bytes).map_err(anyhow::Error::msg)?;
    ensure!(
        message.get("jsonrpc").and_then(Value::as_str) == Some("2.0"),
        "invalid RPC response"
    );
    Ok(message)
}

pub(super) fn session_id(headers: &HeaderMap) -> Result<Option<HeaderValue>> {
    let mut values = headers.get_all("mcp-session-id").iter();
    let Some(mut session) = values.next().cloned() else {
        return Ok(None);
    };
    ensure!(
        values.next().is_none()
            && (1..=1024).contains(&session.len())
            && session.as_bytes().iter().all(u8::is_ascii_graphic),
        "invalid MCP session"
    );
    session.set_sensitive(true);
    Ok(Some(session))
}

pub(super) fn rpc_result(mut message: Value, id: u64) -> Result<Value> {
    ensure!(
        message.get("method").is_none()
            && message.get("id").and_then(crate::json::unsigned) == Some(id)
            && message.get("error").is_none_or(Value::is_null),
        "MCP request failed"
    );
    message
        .as_object_mut()
        .and_then(|m| m.remove("result"))
        .filter(Value::is_object)
        .context("missing MCP result")
}

async fn receive(stream: &mut Events, id: u64, changes: &Changes) -> Result<Value> {
    while let Some(event) = stream.next().await {
        let (name, data) = event?;
        if !matches!(name.as_str(), "" | "message") {
            continue;
        }
        let message = decode(data.as_bytes())?;
        changes.observe(&message);
        if message.get("method").is_none()
            && message.get("id").and_then(crate::json::unsigned) == Some(id)
        {
            return Ok(message);
        }
    }
    bail!("MCP event stream ended")
}

impl Remote {
    async fn send(&mut self, method: Method, body: Vec<Bytes>) -> Result<Response> {
        let mut request = Request::builder()
            .method(method)
            .uri(self.url.as_str())
            .body(body)?;
        request.headers_mut().clone_from(&self.headers);
        let response = self.client.send(request).await?;
        if response.status() == http::StatusCode::NOT_FOUND
            && self.headers.contains_key("mcp-session-id")
        {
            return Err(Expired.into());
        }
        ensure!(response.status().is_success(), "MCP request refused");
        Ok(response)
    }

    async fn open(client: Arc<ForwardClient>, cfg: &Config, changes: Changes) -> Result<Self> {
        let url = Url::parse(cfg.url.as_deref().context("missing MCP URL")?)?;
        let mut headers = HeaderMap::new();
        super::library::expand(cfg.headers.as_ref(), |key, value| {
            let key = HeaderName::from_bytes(key.as_bytes())?;
            ensure!(
                !matches!(
                    key.as_str(),
                    "host"
                        | "connection"
                        | "content-length"
                        | "transfer-encoding"
                        | "upgrade"
                        | "mcp-session-id"
                        | "mcp-protocol-version"
                        | "expect"
                        | "trailer"
                        | "te"
                ),
                "reserved MCP header"
            );
            let mut header = HeaderValue::from_str(value)?;
            header.set_sensitive(true);
            ensure!(
                headers.insert(key, header).is_none(),
                "duplicate MCP header"
            );
            Ok(())
        })?;
        let mut remote = Self {
            client,
            url,
            headers,
            events: None,
            changes,
            watcher: None,
        };
        if cfg.transport == "sse" {
            remote.headers.insert(
                header::ACCEPT,
                HeaderValue::from_static("text/event-stream"),
            );
            let reply = remote.send(Method::GET, vec![]).await?;
            ensure!(
                sse::is_event_stream(reply.headers()),
                "expected SSE endpoint"
            );
            let mut stream = events(reply);
            let (name, endpoint) = stream.next().await.context("missing SSE endpoint")??;
            let endpoint = remote.url.join(&endpoint)?;
            ensure!(
                name == "endpoint"
                    && endpoint.origin() == remote.url.origin()
                    && endpoint.username().is_empty()
                    && endpoint.password().is_none(),
                "invalid SSE endpoint"
            );
            remote.url = endpoint;
            remote.events = Some(Inbox::sse(stream, remote.changes.clone()));
        }
        remote.headers.insert(
            header::ACCEPT,
            HeaderValue::from_static("application/json, text/event-stream"),
        );
        remote.headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        Ok(remote)
    }

    async fn post(&mut self, bytes: Vec<u8>, id: Option<u64>) -> Result<Value> {
        if let (Some(inbox), Some(id)) = (&self.events, id) {
            inbox.expect(id);
        }
        let response = self.send(Method::POST, vec![bytes.into()]).await?;
        let Some(id) = id else {
            return Ok(Value::Null);
        };
        if let Some(stream) = &mut self.events {
            return stream.reply().await;
        }
        if id == 1
            && let Some(session) = session_id(response.headers())?
        {
            self.headers.insert("mcp-session-id", session);
        }
        if sse::is_event_stream(response.headers()) {
            return receive(&mut events(response), id, &self.changes).await;
        }
        let bytes = Limited::new(response.into_body(), MAX_FRAME)
            .collect()
            .await
            .map_err(|_| anyhow::anyhow!("invalid MCP body"))?
            .to_bytes();
        decode(&bytes)
    }

    fn watch(&mut self) {
        // Streamable HTTP has a separate GET for unsolicited notifications.
        // A legacy SSE transport already owns a continuous response stream.
        if self.events.is_some() {
            return;
        }
        let client = self.client.clone();
        let url = self.url.clone();
        let changes = self.changes.clone();
        let mut headers = self.headers.clone();
        headers.remove(header::CONTENT_TYPE);
        headers.insert(
            header::ACCEPT,
            HeaderValue::from_static("text/event-stream"),
        );
        self.watcher = Some(Reader(tokio::spawn(async move {
            let mut delay = 1;
            let mut retry = false;
            loop {
                let mut retry_after = Duration::ZERO;
                let Ok(mut request) = Request::get(url.as_str()).body(vec![]) else {
                    break;
                };
                request.headers_mut().clone_from(&headers);
                if let Ok(Ok(response)) =
                    tokio::time::timeout(Duration::from_secs(20), client.send(request)).await
                {
                    let status = response.status();
                    if status == http::StatusCode::NOT_FOUND
                        && headers.contains_key("mcp-session-id")
                    {
                        changes.invalidate();
                        break;
                    }
                    if (status.is_client_error() && !matches!(status.as_u16(), 408 | 429))
                        || status.is_redirection()
                    {
                        break;
                    }
                    if matches!(status.as_u16(), 429 | 503) {
                        retry_after = crate::gateway::rate_limit::retry_after(response.headers());
                    }
                    if status.is_success() {
                        if !sse::is_event_stream(response.headers()) {
                            break;
                        }
                        // Without replay IDs the server cannot tell us about
                        // a tools change that occurred while disconnected.
                        if retry {
                            changes.invalidate();
                        }
                        let mut stream = events(response);
                        while let Some(Ok((kind, data))) = stream.next().await {
                            if matches!(kind.as_str(), "" | "message")
                                && let Ok(message) = decode(data.as_bytes())
                            {
                                changes.observe(&message);
                                delay = 1;
                            }
                            tokio::task::consume_budget().await;
                        }
                    }
                }
                retry = true;
                tokio::time::sleep(Duration::from_secs(delay).max(retry_after)).await;
                delay = (delay * 2).min(60);
            }
        })));
    }
}

impl Transport {
    pub(super) async fn open(
        client: Arc<ForwardClient>,
        cfg: &Config,
        changes: Changes,
    ) -> Result<Self> {
        if cfg.transport != "stdio" {
            return Ok(Self::Http(Box::new(
                Remote::open(client, cfg, changes).await?,
            )));
        }
        let mut cmd = Command::new(cfg.command.as_deref().context("missing MCP command")?);
        cmd.env_clear();
        for key in [
            "HOME",
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "PATH",
            "PATHEXT",
            "SystemRoot",
            "COMSPEC",
            "TEMP",
            "TMP",
            "TMPDIR",
            "LANG",
            "LC_ALL",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        super::library::expand(cfg.env.as_ref(), |name, value| {
            cmd.env(name, value);
            Ok(())
        })?;
        cmd.args(cfg.args.as_deref().unwrap_or_default())
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let (mut child, group) = ProcessGroup::spawn(&mut cmd)?;
        let input = child.stdin.take().context("missing MCP input")?;
        let output = Inbox::stdio(child.stdout.take().context("missing MCP output")?, changes);
        Ok(Self::Stdio(Box::new(Process {
            child,
            _group: group,
            input,
            output,
        })))
    }

    pub(super) fn closed(&mut self) -> bool {
        match self {
            Self::Stdio(process) => {
                process.output.closed() || !matches!(process.child.try_wait(), Ok(None))
            }
            Self::Http(remote) => remote.events.as_ref().is_some_and(Inbox::closed),
        }
    }

    pub(super) async fn initialized(&mut self, version: &str, watch: bool) -> Result<()> {
        if let Self::Http(remote) = self {
            remote
                .headers
                .insert("mcp-protocol-version", HeaderValue::from_str(version)?);
        }
        self.send(
            None,
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        )
        .await?;
        if watch && let Self::Http(remote) = self {
            remote.watch();
        }
        Ok(())
    }

    pub(super) async fn request(&mut self, id: u64, method: &str, params: Value) -> Result<Value> {
        let message = self
            .send(
                Some(id),
                json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}),
            )
            .await?;
        rpc_result(message, id)
    }

    async fn send(&mut self, id: Option<u64>, message: Value) -> Result<Value> {
        let mut bytes = nextjson::to_vec(&message).map_err(anyhow::Error::msg)?;
        ensure!(bytes.len() <= MAX_FRAME, "MCP message too large");
        match self {
            Self::Http(remote) => remote.post(bytes, id).await,
            Self::Stdio(process) => {
                let Process { input, output, .. } = process.as_mut();
                if let Some(id) = id {
                    output.expect(id);
                }
                bytes.push(b'\n');
                input.write_all(&bytes).await?;
                input.flush().await?;
                if id.is_some() {
                    output.reply().await
                } else {
                    Ok(Value::Null)
                }
            }
        }
    }
}
