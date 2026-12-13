use super::{Config, Dispatch, MAX_FRAME, elicitation};
use crate::exchange::Response;
use crate::{process_group::ProcessGroup, translate::sse, upstream::ForwardClient};
use anyhow::{Context, Result, bail, ensure};
use bytes::Bytes;
use courierust::courierust_http::{HeaderMap, HeaderName, HeaderValue, Method};
use futures_util::{StreamExt, stream::BoxStream};

use nextjson::{Value, json};
use std::{process::Stdio, sync::Arc, time::Duration};
use tokio::{
    io::AsyncWriteExt,
    process::{Child, ChildStdin, Command},
    sync::Semaphore,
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
    client: Arc<Connections>,
    headers: HeaderMap,
    grant: Option<super::library::oauth::Grant>,
    events: Option<Inbox>,
    changes: Changes,
    watcher: Option<Reader>,
}

// Persistent GET streams, tool calls and their answers have independent
// bounded worker pools. A full library must leave inference and replies live.
pub(super) struct Connections {
    client: Arc<ForwardClient>,
    streams: Arc<Semaphore>,
    calls: Arc<Semaphore>,
    replies: Arc<Semaphore>,
}

impl Connections {
    pub(super) fn new(client: Arc<ForwardClient>, capacity: usize) -> Self {
        Self {
            client,
            streams: Arc::new(Semaphore::new(capacity)),
            calls: Arc::new(Semaphore::new(8)),
            replies: Arc::new(Semaphore::new(4)),
        }
    }

    async fn send(
        &self,
        mut request: crate::exchange::Outbound,
        reply: bool,
        grant: Option<&super::library::oauth::Grant>,
    ) -> Result<Response> {
        // Reserve capacity before loading a token. Logout can invalidate the
        // grant while a tool is queued behind long-lived streams or calls.
        let workers = if reply {
            &self.replies
        } else if request.request.method == Method::GET {
            &self.streams
        } else {
            &self.calls
        };
        let slot = workers.clone().acquire_owned().await?;
        // The blocking reader runs ahead of the SSE parser. Its socket
        // deadline has to cover the wait for a person to answer as well.
        let read = (!reply)
            .then_some(elicitation::CALL_WAIT + elicitation::ANSWER_WAIT + elicitation::CALL_WAIT);
        let Some(grant) = grant else {
            return self.client.send_on(request, slot, read).await;
        };
        let bearer = grant.bearer().await?;
        ensure!(
            request
                .request
                .headers
                .insert("authorization".into(), bearer.clone())
                .is_none(),
            "conflicting MCP authorization"
        );
        let authorization = grant.clone();
        let pending = bearer.clone();
        let response = self
            .client
            .send_checked(request, slot, read, move || {
                authorization.validate_submission(&pending)
            })
            .await?;
        if response.status == courierust::courierust_http::StatusCode::UNAUTHORIZED {
            grant.refused(&bearer).await?;
        }
        Ok(response)
    }
}

pub(super) fn events(response: Response) -> Events {
    let mut stream = response.into_wire().body.into_data_stream();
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
    let message = crate::json::rpc_object(bytes).context("invalid MCP message")?;
    ensure!(
        message.get("jsonrpc").and_then(Value::as_str) == Some("2.0"),
        "invalid RPC response"
    );
    Ok(message)
}

pub(super) fn session_id(headers: &HeaderMap) -> Result<Option<HeaderValue>> {
    let mut values = headers.get_all("mcp-session-id");
    let Some(session) = values.next().cloned() else {
        return Ok(None);
    };
    ensure!(
        values.next().is_none()
            && (1..=1024).contains(&session.len())
            && session.as_bytes().iter().all(u8::is_ascii_graphic),
        "invalid MCP session"
    );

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
        if message.get("id").is_some()
            && (message.get("method").is_some()
                || message.get("id").and_then(crate::json::unsigned) == Some(id))
        {
            return Ok(message);
        }
    }
    bail!("MCP event stream ended")
}

impl Remote {
    async fn send(&mut self, method: Method, body: Vec<Bytes>, reply: bool) -> Result<Response> {
        let mut request =
            crate::exchange::Submission::new(method, self.url.as_str()).segments(body)?;
        request.request.headers.clone_from(&self.headers);
        let response = self
            .client
            .send(request, reply, self.grant.as_ref())
            .await?;
        if response.status == courierust::courierust_http::StatusCode::NOT_FOUND
            && self.headers.contains_key("mcp-session-id")
        {
            return Err(Expired.into());
        }
        ensure!(response.status.is_success(), "MCP request refused");
        Ok(response)
    }

    async fn open(client: Arc<Connections>, cfg: &Config, changes: Changes) -> Result<Self> {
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
            let header = HeaderValue::from_bytes(value.as_bytes())?;

            ensure!(
                headers.insert(key, header).is_none(),
                "duplicate MCP header"
            );
            Ok(())
        })?;
        let mut remote = Self {
            client,
            grant: cfg.grant.clone(),
            url,
            headers,
            events: None,
            changes,
            watcher: None,
        };
        if cfg.transport == "sse" {
            remote.headers.insert(
                "accept".into(),
                HeaderValue::from_static("text/event-stream"),
            );
            let reply = remote.send(Method::GET, vec![], false).await?;
            ensure!(
                sse::is_event_stream(&reply.headers),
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
            "accept".into(),
            HeaderValue::from_static("application/json, text/event-stream"),
        );
        remote.headers.insert(
            "content-type".into(),
            HeaderValue::from_static("application/json"),
        );
        Ok(remote)
    }

    async fn post(&mut self, bytes: Vec<u8>, id: Option<u64>) -> Result<Option<Response>> {
        if let (Some(inbox), Some(id)) = (&self.events, id) {
            inbox.expect(id);
        }
        let response = self
            .send(Method::POST, vec![bytes.into()], id.is_none())
            .await?;
        if id.is_none() || self.events.is_some() {
            return Ok(None);
        }
        if id == Some(1)
            && let Some(session) = session_id(&response.headers)?
        {
            self.headers.insert("mcp-session-id".into(), session);
        }
        Ok(Some(response))
    }

    fn watch(&mut self) {
        // Streamable HTTP has a separate GET for unsolicited notifications.
        // A legacy SSE transport already owns a continuous response stream.
        if self.events.is_some() {
            return;
        }
        let client = self.client.clone();
        let grant = self.grant.clone();
        let url = self.url.clone();
        let changes = self.changes.clone();
        let mut headers = self.headers.clone();
        headers.remove("content-type");
        headers.insert(
            "accept".into(),
            HeaderValue::from_static("text/event-stream"),
        );
        self.watcher = Some(Reader(tokio::spawn(async move {
            let mut delay = 1;
            let mut retry = false;
            loop {
                let mut retry_after = Duration::ZERO;
                let Ok(mut request) =
                    crate::exchange::Submission::get(url.as_str()).segments(vec![])
                else {
                    break;
                };
                request.request.headers.clone_from(&headers);
                if let Ok(Ok(response)) = tokio::time::timeout(
                    Duration::from_secs(20),
                    client.send(request, false, grant.as_ref()),
                )
                .await
                {
                    let status = response.status;
                    if status == courierust::courierust_http::StatusCode::NOT_FOUND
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
                        retry_after = crate::gateway::rate_limit::retry_after(&response.headers);
                    }
                    if status.is_success() {
                        if !sse::is_event_stream(&response.headers) {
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
        client: Arc<Connections>,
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
            remote.headers.insert(
                "mcp-protocol-version".into(),
                HeaderValue::from_bytes(version.as_bytes())?,
            );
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

    pub(super) async fn request(
        &mut self,
        id: u64,
        method: &str,
        params: Value,
        call: Option<(&Dispatch, &str)>,
    ) -> Result<Value> {
        let response = self
            .send(
                Some(id),
                json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}),
            )
            .await?;
        let mut stream = match response {
            Some(response) if sse::is_event_stream(&response.headers) => Some(events(response)),
            Some(response) => {
                let bytes = response
                    .into_wire()
                    .body
                    .read(MAX_FRAME)
                    .await
                    .map_err(|_| anyhow::anyhow!("invalid MCP body"))?;
                return rpc_result(decode(&bytes)?, id);
            }
            None => None,
        };
        let mut count = 0;
        loop {
            let message = match &mut *self {
                Self::Stdio(process) => process.output.reply().await?,
                Self::Http(remote) => match &mut remote.events {
                    Some(inbox) => inbox.reply().await?,
                    None => {
                        receive(
                            stream.as_mut().context("missing MCP stream")?,
                            id,
                            &remote.changes,
                        )
                        .await?
                    }
                },
            };
            if message.get("method").is_none() {
                return rpc_result(message, id);
            }
            ensure!(count < 16, "too many server requests");
            count += 1;
            let answer = elicitation::reply(call, message).await?;
            self.send(None, answer).await?;
        }
    }

    async fn send(&mut self, id: Option<u64>, message: Value) -> Result<Option<Response>> {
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
                Ok(None)
            }
        }
    }
}
