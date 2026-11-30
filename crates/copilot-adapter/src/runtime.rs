use crate::protocol::text_field;
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use std::{collections::HashSet, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    process::{ChildStdin, ChildStdout},
    time::{Instant, timeout, timeout_at},
};

const MAX_HEADER: usize = 8192;
const MAX_FRAME: usize = 16 * 1024 * 1024;
const PROTOCOL_VERSION: u64 = 4;

pub type Runtime = Rpc<ChildStdout, ChildStdin>;

pub struct Rpc<R, W> {
    input: R,
    output: W,
    buffer: Vec<u8>,
    frame: Option<(usize, usize)>,
    next_id: u64,
    session: Option<String>,
    writing: bool,
}

#[derive(Debug)]
struct RpcError {
    method: String,
    code: i64,
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Copilot RPC {} failed ({})", self.method, self.code)
    }
}

impl std::error::Error for RpcError {}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> Rpc<R, W> {
    pub fn new(input: R, output: W) -> Self {
        Self {
            input,
            output,
            buffer: Vec::new(),
            frame: None,
            next_id: 1,
            session: None,
            writing: false,
        }
    }

    pub async fn verify_protocol(&mut self) -> Result<()> {
        let result = self
            .call(
                "connect",
                json!({"supportedTaskKinds": ["agent", "client", "shell"]}),
                Duration::from_secs(8),
            )
            .await?;
        ensure!(
            result.get("protocolVersion").and_then(Value::as_u64) == Some(PROTOCOL_VERSION),
            "Copilot runtime must support protocol version {PROTOCOL_VERSION}"
        );
        Ok(())
    }

    pub fn set_session(&mut self, session: Option<String>) {
        self.session = session;
    }

    pub async fn call(&mut self, method: &str, params: Value, limit: Duration) -> Result<Value> {
        self.call_with(method, params, limit, |_| Ok(())).await
    }

    pub async fn catalog_and_quota(&mut self) -> Result<(Value, Option<Value>)> {
        let now = Instant::now();
        let quota_deadline = now + Duration::from_secs(6);
        let catalog_deadline = now + Duration::from_secs(9);
        let catalog_id =
            timeout_at(catalog_deadline, self.request("models.list", json!({}))).await??;
        let quota_id =
            timeout_at(quota_deadline, self.request("account.getQuota", json!({}))).await??;
        let mut catalog = None;
        let mut quota = None;
        let mut waiting_for_quota = true;
        while catalog.is_none() || waiting_for_quota {
            let deadline = if waiting_for_quota {
                quota_deadline
            } else {
                catalog_deadline
            };
            let reply = match timeout_at(deadline, self.read_message()).await {
                Ok(Err(_)) if catalog.is_some() => break,
                Ok(reply) => reply?,
                Err(_) if waiting_for_quota => {
                    waiting_for_quota = false;
                    continue;
                }
                Err(error) => return Err(error).context("Copilot model catalog timed out"),
            };
            if let Some(method) = text_field(&reply, "method") {
                self.handle_request(method, &reply, |_| Ok(())).await?;
                continue;
            }
            match reply.get("id").and_then(Value::as_u64) {
                Some(id) if id == catalog_id => catalog = Some(rpc_result(reply, "models.list")?),
                Some(id) if id == quota_id && waiting_for_quota => {
                    quota = rpc_result(reply, "account.getQuota").ok();
                    waiting_for_quota = false;
                }
                _ => (),
            }
        }
        Ok((catalog.context("Copilot did not return a catalog")?, quota))
    }

    pub async fn call_with(
        &mut self,
        method: &str,
        params: Value,
        limit: Duration,
        mut event: impl FnMut(&Value) -> Result<()>,
    ) -> Result<Value> {
        timeout(limit, async {
            let id = self.request(method, params).await?;
            let mut observed_events = HashSet::new();
            let mut response = None;
            loop {
                let message = self.read_message().await?;
                if let Some(incoming_method) = text_field(&message, "method") {
                    self.handle_request(incoming_method, &message, |item| {
                        if method == "session.sendAndWait"
                            && let Some(id) = text_field(item, "id")
                        {
                            observed_events.insert(id.to_owned());
                        }
                        event(item)
                    })
                    .await?;
                } else if message.get("id").and_then(Value::as_u64) == Some(id) {
                    response = Some(message);
                }
                // Replies and notifications can arrive in either order. Deliver deltas and
                // provider errors through the completion event before returning the reply.
                if let Some(reply) = &response
                    && (method != "session.sendAndWait"
                        || completion_event(reply).is_none_or(|id| observed_events.contains(id)))
                {
                    return rpc_result(response.take().expect("matched reply"), method);
                }
            }
        })
        .await
        .with_context(|| format!("Copilot RPC {method} timed out"))?
    }

    async fn handle_request(
        &mut self,
        method: &str,
        message: &Value,
        event: impl FnOnce(&Value) -> Result<()>,
    ) -> Result<()> {
        if let Some(id) = message.get("id") {
            return self
                .write(json!({
                    "jsonrpc": "2.0", "id": id,
                    "error": {"code": -32601, "message": "Method not supported"},
                }))
                .await;
        }
        let Some(params) = message.get("params").filter(|params| {
            method == "session.event"
                && self
                    .session
                    .as_deref()
                    .is_some_and(|session| text_field(params, "sessionId") == Some(session))
        }) else {
            return Ok(());
        };
        let item = params
            .get("event")
            .context("Copilot session notification has no event")?;
        if text_field(item, "type") == Some("permission.requested")
            && let Some(data) = item.get("data")
            && data.get("resolvedByHook").and_then(Value::as_bool) != Some(true)
            && let Some(request_id) = text_field(data, "requestId").filter(|id| !id.is_empty())
        {
            self.request(
                "session.permissions.handlePendingPermissionRequest",
                json!({
                    "sessionId": self.session,
                    "requestId": request_id,
                    "result": {"kind": "reject"},
                }),
            )
            .await?;
        }
        event(item)
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<u64> {
        let id = self.next_id;
        self.next_id += 1;
        self.write(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await?;
        Ok(id)
    }

    async fn write(&mut self, message: Value) -> Result<()> {
        ensure!(!self.writing, "Copilot RPC stream has an unfinished write");
        let body = nextjson::to_vec(&message).map_err(anyhow::Error::msg)?;
        ensure!(
            body.len() <= MAX_FRAME,
            "Copilot RPC frame exceeds the size limit"
        );
        let header = format!("Content-Length: {}\r\n\r\n", body.len());
        self.writing = true;
        self.output.write_all(header.as_bytes()).await?;
        self.output.write_all(&body).await?;
        self.output.flush().await?;
        self.writing = false;
        Ok(())
    }

    async fn read_message(&mut self) -> Result<Value> {
        let message = self.read().await?;
        ensure!(
            text_field(&message, "jsonrpc") == Some("2.0"),
            "invalid Copilot JSON-RPC version"
        );
        Ok(message)
    }

    async fn read(&mut self) -> Result<Value> {
        loop {
            if let Some((start, end)) = self.frame {
                if self.buffer.len() >= end {
                    let value = nextjson::from_slice(&self.buffer[start..end])
                        .map_err(|_| anyhow::anyhow!("invalid Copilot RPC JSON"))?;
                    self.buffer.drain(..end);
                    self.frame = None;
                    return Ok(value);
                }
            } else if let Some(end) = self.buffer.windows(4).position(|part| part == b"\r\n\r\n") {
                ensure!(
                    end < MAX_HEADER,
                    "Copilot RPC header exceeds the size limit"
                );
                let start = end + 4;
                let length = content_length(&self.buffer[..end])?;
                self.frame = Some((start, start + length));
                continue;
            } else {
                ensure!(
                    self.buffer.len() < MAX_HEADER,
                    "Copilot RPC header exceeds the size limit"
                );
            }
            // Keep partial frames across RPC timeouts, including a split UTF-8 sequence.
            let mut chunk = [0; 8192];
            let size = self.input.read(&mut chunk).await?;
            ensure!(size != 0, "Copilot RPC stream closed before the reply");
            self.buffer.extend_from_slice(&chunk[..size]);
        }
    }
}

fn completion_event(reply: &Value) -> Option<&str> {
    reply
        .get("result")
        .or_else(|| reply.get("error").and_then(|error| error.get("data")))
        .and_then(|data| text_field(data, "completionEventId"))
}

fn rpc_result(mut reply: Value, method: &str) -> Result<Value> {
    if let Some(error) = reply.get("error") {
        let code = error
            .get("code")
            .and_then(Value::as_i64)
            .context("invalid Copilot RPC error")?;
        return Err(RpcError {
            method: method.to_owned(),
            code,
        }
        .into());
    }
    reply
        .as_object_mut()
        .and_then(|reply| reply.remove("result"))
        .context("Copilot RPC response has no result")
}

fn content_length(header: &[u8]) -> Result<usize> {
    let mut length = None;
    for line in std::str::from_utf8(header)?.split("\r\n") {
        let (name, value) = line.split_once(':').context("invalid Copilot RPC header")?;
        if name.eq_ignore_ascii_case("content-length") {
            ensure!(length.is_none(), "duplicate Copilot RPC content length");
            length = Some(value.trim().parse::<usize>()?);
        }
    }
    length
        .filter(|size| (1..=MAX_FRAME).contains(size))
        .context("invalid Copilot RPC content length")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{duplex, split};

    #[tokio::test]
    async fn completion_waits_for_its_event_after_the_rpc_reply() -> Result<()> {
        let (client, server) = duplex(4096);
        let (input, output) = split(client);
        let mut client = Rpc::new(input, output);
        client.set_session(Some("session".into()));
        let (input, output) = split(server);
        let mut server = Rpc::new(input, output);
        let runtime = async {
            let request = server.read_message().await?;
            server
                .write(json!({
                    "jsonrpc": "2.0", "id": request["id"],
                    "error": {"code": -32000, "data": {"completionEventId": "last"}},
                }))
                .await?;
            for session in ["other-session", "session"] {
                server.write(json!({
                    "jsonrpc": "2.0", "method": "session.event",
                    "params": {"sessionId": session, "event": {
                        "id": "last", "type": "session.error", "data": {"errorCode": "rate_limited"},
                    }},
                })).await?;
            }
            Ok::<_, anyhow::Error>(())
        };
        let mut events = Vec::new();
        let turn = client.call_with(
            "session.sendAndWait",
            json!({}),
            Duration::from_secs(2),
            |event| {
                events.push(event.clone());
                Ok(())
            },
        );
        let (result, runtime) = tokio::join!(turn, runtime);
        runtime?;
        assert!(result.unwrap_err().is::<RpcError>());
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0]["data"]["errorCode"].as_str(),
            Some("rate_limited")
        );
        Ok(())
    }
}
