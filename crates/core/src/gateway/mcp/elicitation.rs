//! Bridge server questions to the original HTTP call. A pooled upstream
//! connection never owns a downstream session or a client's answer.
use super::{Access, Dispatch, client_key, error};
use anyhow::{Context, Result, ensure};
use axum_core::{
    body::Body,
    response::{IntoResponse, Response},
};
use bytes::Bytes;
use futures_util::StreamExt;
use http::{StatusCode, header, request::Parts};
use http_body_util::BodyExt;
use nextjson::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    convert::Infallible,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{OwnedSemaphorePermit, mpsc, oneshot},
    time::{Instant, sleep_until},
};
use tokio_util::sync::CancellationToken;

pub(super) const CALL_WAIT: Duration = Duration::from_secs(120);
pub(super) const ANSWER_WAIT: Duration = Duration::from_secs(600);
const HEARTBEAT: Duration = Duration::from_secs(25);
type Key = [u8; 32];

pub(super) struct Session {
    key: Key,
    form: bool,
    url: bool,
    replaced: CancellationToken,
}

struct PendingAnswer {
    client: Key,
    url: bool,
    replaced: CancellationToken,
    sender: oneshot::Sender<Value>,
}

#[derive(Default)]
pub(super) struct Registry {
    clients: Mutex<VecDeque<Arc<Session>>>,
    pending: Mutex<BTreeMap<String, PendingAnswer>>,
}

fn session(access: &Access, parts: &Parts) -> Option<Key> {
    let sid = parts.headers.get("mcp-session-id")?;
    Some(client_key(access, parts.uri.path(), sid.as_bytes()))
}

impl Registry {
    // A pending confirmation holds the upstream session lock. Release it
    // before a replacement handshake tries to read that server's guidance.
    pub(super) fn withdraw(&self, access: &Access, parts: &Parts) {
        let Some(key) = session(access, parts) else {
            return;
        };
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = clients.iter().position(|c| c.key == key) {
            clients.remove(index).unwrap().replaced.cancel();
        }
    }

    pub(super) fn clear(&self) {
        self.clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    pub(super) fn initialize(&self, key: Key, params: &Value) {
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        // Reinitializing an existing session can withdraw a capability.
        // A question from the previous handshake must not survive it.
        if let Some(index) = clients.iter().position(|c| c.key == key) {
            clients.remove(index).unwrap().replaced.cancel();
        }
        let Some(caps) = params
            .pointer("/capabilities/elicitation")
            .and_then(Value::as_object)
        else {
            return;
        };
        // Clients using the original 2025-06-18 capability send {} for forms.
        let form = caps.is_empty() || caps.get("form").is_some_and(Value::is_object);
        let url = caps.get("url").is_some_and(Value::is_object);
        if form || url {
            if clients.len() == 256 {
                // Keep handshakes pinned for the duration of a call. At
                // most eight dispatch slots can hold a live reference.
                let Some(idle) = clients.iter().position(|c| Arc::strong_count(c) == 1) else {
                    return;
                };
                clients.remove(idle);
            }
            clients.push_back(Arc::new(Session {
                key,
                form,
                url,
                replaced: CancellationToken::new(),
            }));
        }
    }

    pub(super) fn client(&self, access: &Access, parts: &Parts) -> Option<Arc<Session>> {
        let key = session(access, parts)?;
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        let index = clients.iter().position(|v| v.key == key)?;
        let client = clients.remove(index)?;
        clients.push_back(client.clone());
        Some(client)
    }

    pub(super) fn answer(&self, access: &Access, parts: &Parts, input: Value) -> Response {
        let invalid = || error(&Value::Null, -32600, "Invalid request");
        let (Some(key), Some(id)) = (
            session(access, parts),
            input.get("id").and_then(Value::as_str),
        ) else {
            return invalid();
        };
        if input.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
            || id.len() != 32
            || input.as_object().is_none_or(|v| v.len() != 3)
        {
            return invalid();
        }
        let has_content = match (input.get("result"), input.get("error")) {
            (Some(result), None) if result.get("_meta").is_none_or(Value::is_object) => {
                match (
                    result.get("action").and_then(Value::as_str),
                    result.get("content"),
                ) {
                    (Some("accept" | "decline" | "cancel"), None) => false,
                    (Some("accept"), Some(Value::Object(fields)))
                        if fields.iter().all(|(_, v)| {
                            matches!(v, Value::String(_) | Value::Number(_) | Value::Bool(_))
                                || v.as_array().is_some_and(|a| a.iter().all(Value::is_string))
                        }) =>
                    {
                        true
                    }
                    _ => return invalid(),
                }
            }
            (None, Some(err))
                if err
                    .get("code")
                    .and_then(Value::as_number)
                    .is_some_and(|n| !n.is_f64())
                    && err.get("message").and_then(Value::as_str).is_some() =>
            {
                false
            }
            _ => return invalid(),
        };
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if pending
            .get(id)
            .is_none_or(|q| q.client != key || q.replaced.is_cancelled() || q.url && has_content)
        {
            return invalid();
        }
        let answer = pending.remove(id).unwrap();
        drop(pending);
        if answer.sender.send(input).is_err() {
            return invalid();
        }
        StatusCode::ACCEPTED.into_response()
    }
}

struct Ticket<'a> {
    registry: &'a Registry,
    id: String,
}

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        self.registry
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id);
    }
}

pub(super) struct Client {
    session: Arc<Session>,
    events: mpsc::Sender<Progress>,
}

enum Progress {
    Question(Bytes),
    Resumed,
}

// Only this method may cross from a server to the client. In particular,
// sampling, roots and server-initiated calls cannot inherit client access.
pub(super) async fn reply(call: Option<(&Dispatch, &str)>, mut message: Value) -> Result<Value> {
    let id = message.get("id").context("missing request id")?.clone();
    let unavailable = || crate::mcp_stdio::rpc_error(&id, -32601, "Method not found");
    if message.get("method").and_then(Value::as_str) != Some("elicitation/create") {
        return Ok(unavailable());
    }
    let Some((dispatch, server)) = call else {
        return Ok(unavailable());
    };
    let Some(client) = &dispatch.client else {
        return Ok(unavailable());
    };
    let invalid = || crate::mcp_stdio::rpc_error(&id, -32602, "Invalid elicitation parameters");
    let Some(Value::Object(mut params)) = message.as_object_mut().and_then(|m| m.remove("params"))
    else {
        return Ok(invalid());
    };
    let url = match params.get("mode") {
        None => false,
        Some(mode) => match mode.as_str() {
            Some("form") => false,
            Some("url") => true,
            _ => return Ok(invalid()),
        },
    };
    if client.session.replaced.is_cancelled()
        || url && !client.session.url
        || !url && !client.session.form
    {
        return Ok(unavailable());
    }
    if url {
        if params
            .get("url")
            .and_then(Value::as_str)
            .and_then(|s| url::Url::parse(s).ok())
            .is_none_or(|u| {
                u.scheme() != "https" || !u.username().is_empty() || u.password().is_some()
            })
            || params
                .get("elicitationId")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
            || params.contains_key("requestedSchema")
        {
            return Ok(invalid());
        }
    } else if !params.get("requestedSchema").is_some_and(|schema| {
        schema.get("type").and_then(Value::as_str) == Some("object")
            && schema.get("properties").is_some_and(Value::is_object)
    }) || params.contains_key("url")
        || params.contains_key("elicitationId")
    {
        return Ok(invalid());
    }
    let Some(text) = params.get("message").and_then(Value::as_str) else {
        return Ok(invalid());
    };
    let prefix = format!("{server}: ");
    if !text.starts_with(&prefix) {
        params.insert("message".into(), Value::String(format!("{prefix}{text}")));
    }
    let config = &dispatch.servers[server];
    dispatch.validate(server, config).await?;
    ensure!(
        !client.session.replaced.is_cancelled(),
        "MCP session replaced"
    );
    let registry = &dispatch.gw.mcp.questions;
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).map_err(|_| anyhow::anyhow!("MCP question unavailable"))?;
    let nonce = hex::encode(nonce);
    let (sender, mut receiver) = oneshot::channel();
    {
        let mut pending = registry.pending.lock().unwrap_or_else(|e| e.into_inner());
        ensure!(!pending.contains_key(&nonce), "duplicate MCP question");
        pending.insert(
            nonce.clone(),
            PendingAnswer {
                client: client.session.key,
                url,
                replaced: client.session.replaced.clone(),
                sender,
            },
        );
    }
    let ticket = Ticket {
        registry,
        id: nonce,
    };
    let question =
        json!({"jsonrpc":"2.0","id":ticket.id,"method":"elicitation/create","params":params});
    let frame = Bytes::from(format!("event: message\ndata: {question}\n\n"));
    ensure!(frame.len() <= super::MAX_FRAME, "oversized MCP question");
    client
        .events
        .send(Progress::Question(frame))
        .await
        .map_err(|_| anyhow::anyhow!("MCP call closed"))?;
    // Do not occupy a tool slot for another ten minutes if the caller loses
    // access or the operator withdraws this server while a dialog is open.
    let (subscriber, mut updates) = dispatch
        .gw
        .mcp
        .subscribe(&dispatch.gw.root, &dispatch.access);
    let fingerprint = config.fingerprint()?;
    let mut answer = loop {
        tokio::select! {
            biased;
            _ = client.session.replaced.cancelled() => anyhow::bail!("MCP session replaced"),
            _ = subscriber.stopped.cancelled() => anyhow::bail!("MCP authorization changed"),
            changed = updates.changed() => {
                changed?;
                let snapshot = updates.borrow_and_update().clone().context("MCP disabled")?;
                if snapshot.checked(&subscriber) {
                    ensure!((!dispatch.network || snapshot.share_lan) && snapshot.live.permits(server,dispatch.agent.as_deref(),&fingerprint), "MCP server changed");
                }
            },
            answer = &mut receiver => break answer?,
        }
    };
    client
        .events
        .send(Progress::Resumed)
        .await
        .map_err(|_| anyhow::anyhow!("MCP call closed"))?;
    dispatch.validate(server, config).await?;
    ensure!(
        !client.session.replaced.is_cancelled(),
        "MCP session replaced"
    );
    answer.as_object_mut().unwrap().insert("id".into(), id);
    Ok(answer)
}

enum Output {
    Frame(Bytes),
    Direct(Response),
}

// Drive the call in the response body, so dropping the client tears down
// the pending question, upstream transport and permit together. Preserve
// the ordinary JSON response and status until there is an actual question.
pub(super) async fn run(
    mut request: Dispatch,
    session: Arc<Session>,
    key: Key,
    params: Value,
    id: Value,
    slot: OwnedSemaphorePermit,
) -> Response {
    let (events, mut progress) = mpsc::channel(1);
    request.client = Some(Client { session, events });
    let mut output = Box::pin(async_stream::stream! {
        let _slot = slot;
        let pending = request.gw.mcp.begin(key);
        let mut call = Box::pin(request.execute("tools/call", &params, &id));
        let mut deadline = Instant::now() + CALL_WAIT;
        let mut streamed = false;
        let mut beat = Instant::now() + HEARTBEAT;
        let response = loop {
            tokio::select! {
                biased;
                _ = request.gw.mcp.shutdown.cancelled() => break error(&id,-32800,"Gateway stopped"),
                _ = pending.cancelled() => break error(&id,-32800,"Request cancelled"),
                _ = sleep_until(deadline) => break error(&id,-32000,"MCP server timed out"),
                next = progress.recv() => match next {
                    Some(Progress::Question(frame)) => {
                        streamed = true;
                        deadline = Instant::now() + ANSWER_WAIT;
                        beat = Instant::now() + HEARTBEAT;
                        yield Output::Frame(frame);
                    }
                    Some(Progress::Resumed) => deadline = Instant::now() + CALL_WAIT,
                    None => break error(&id,-32603,"MCP session closed"),
                },
                _ = sleep_until(beat), if streamed => {
                    beat = Instant::now() + HEARTBEAT;
                    yield Output::Frame(Bytes::from_static(b": crabforge\n\n"));
                }
                reply = &mut call => break reply.unwrap_or_else(|_| error(&id,-32603,"MCP server unavailable or invalid response")),
            }
        };
        drop(call);
        drop(pending);
        drop(_slot);
        if !streamed {
            yield Output::Direct(response);
        } else if let Ok(body) = response.into_body().collect().await {
            let body = body.to_bytes();
            let mut frame = Vec::with_capacity(body.len()+24);
            frame.extend_from_slice(b"event: message\ndata: ");
            frame.extend_from_slice(&body);
            frame.extend_from_slice(b"\n\n");
            yield Output::Frame(Bytes::from(frame));
        }
    });
    let first = match output.next().await {
        Some(Output::Direct(response)) => return response,
        Some(Output::Frame(first)) => first,
        None => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let stream = async_stream::stream! {
        yield Ok::<_,Infallible>(first);
        while let Some(Output::Frame(frame)) = output.next().await {yield Ok(frame);}
    };
    (
        [
            (header::CONTENT_TYPE, "text/event-stream"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Body::from_stream(stream),
    )
        .into_response()
}
