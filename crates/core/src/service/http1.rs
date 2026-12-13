use crate::gateway::{self, Gateway};
use anyhow::Result;
use axum_core::response::{IntoResponse, Response};
use bytes::Bytes;
use courierust::{
    courierust_h1::{encode_chunk, write_response_head},
    courierust_http as wire,
};
use futures_util::StreamExt;
use http::{HeaderValue, Method, StatusCode, Version, header};
use http_body::Body as _;
use std::{sync::Arc, time::Duration};
use time::{OffsetDateTime, macros::format_description};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::mpsc,
    time::timeout,
};

mod request;
use super::Connection;
use request::Input;

pub(super) async fn serve(
    io: impl AsyncRead + AsyncWrite + Unpin,
    app: &Arc<Gateway>,
    source: Connection,
) -> Result<()> {
    let (mut read, mut write) = tokio::io::split(io);
    let (tx, chunks) = mpsc::channel(1);
    let mut input = Input::new(chunks);
    let receive = async move {
        let mut buffer = [0; 8192];
        loop {
            let n = read.read(&mut buffer).await?;
            if n == 0 || tx.send(Bytes::copy_from_slice(&buffer[..n])).await.is_err() {
                return Ok(());
            }
        }
    };
    tokio::select! {
        result = receive => result,
        result = exchanges(&mut input, &mut write, app,source) => result,
    }
}

async fn exchanges(
    input: &mut Input,
    out: &mut (impl AsyncWrite + Unpin),
    app: &Arc<Gateway>,
    source: Connection,
) -> Result<()> {
    loop {
        let head = timeout(Duration::from_secs(15), input.head()).await;
        // A pooled connection has no request to answer while its buffer is empty.
        if head.is_err() && input.is_empty() {
            break;
        }
        let parsed = head
            .map_err(|_| StatusCode::REQUEST_TIMEOUT)
            .and_then(|result| result);
        let head = match parsed {
            Ok(head) => head,
            Err(status) => {
                respond(out, status.into_response(), Version::HTTP_11, false, false).await?;
                break;
            }
        };
        let version = head.request.version();
        let headers_only = head.request.method() == Method::HEAD;
        let mut body_complete = head.framing.is_empty();
        let limit = gateway::body_limit(head.request.uri().path());
        let mut request = head.request.map(|()| async {
            let body = input
                .body(head.framing, head.expect_continue, limit, out)
                .await?;
            body_complete = true;
            Ok(body)
        });
        // A proxy can connect over loopback on behalf of a remote client.
        // Forwarding headers can only remove local privileges, never add them.
        let source = if source == Connection::Local
            && request.headers().keys().any(|name| {
                matches!(
                    name.as_str(),
                    "forwarded"
                        | "x-forwarded-for"
                        | "x-real-ip"
                        | "cf-connecting-ip"
                        | "true-client-ip"
                        | "tailscale-user-login"
                )
            }) {
            Connection::Network
        } else {
            source
        };
        request.extensions_mut().insert(source);
        let response = gateway::dispatch(app, request).await;
        if !respond(
            out,
            response,
            version,
            headers_only,
            head.keep_alive && body_complete,
        )
        .await?
        {
            if !body_complete {
                // An early rejection can cross the client's first body write.
                // Closing the socket with unread TCP data can reset the stream
                // before the peer gets the HTTP error, particularly on Windows.
                out.shutdown().await?;
                let _ = timeout(
                    Duration::from_millis(250),
                    input.discard_upload(head.framing),
                )
                .await;
                return Ok(());
            }
            break;
        }
    }
    out.shutdown().await?;
    Ok(())
}

async fn respond(
    out: &mut (impl AsyncWrite + Unpin),
    response: Response,
    version: Version,
    head: bool,
    mut keep_alive: bool,
) -> Result<bool> {
    let (parts, body) = response.into_parts();
    let status = parts.status;
    let bodyless = status.is_informational()
        || status == StatusCode::NO_CONTENT
        || status == StatusCode::NOT_MODIFIED;
    let length = body.size_hint().exact();
    let chunked = !head && !bodyless && length.is_none() && version == Version::HTTP_11;
    if !head && !bodyless && length.is_none() && !chunked {
        keep_alive = false;
    }
    let mut headers = parts.headers;
    headers.remove(header::CONTENT_LENGTH);
    headers.remove(header::TRANSFER_ENCODING);
    if !bodyless && let Some(length) = length {
        headers.insert(header::CONTENT_LENGTH, length.into());
    }
    if chunked {
        headers.insert(
            header::TRANSFER_ENCODING,
            HeaderValue::from_static("chunked"),
        );
    }
    if !keep_alive {
        headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
    } else if version == Version::HTTP_10 {
        headers.insert(header::CONNECTION, HeaderValue::from_static("keep-alive"));
    }
    if let http::header::Entry::Vacant(entry) = headers.entry(header::DATE) {
        let date = OffsetDateTime::now_utc().format(format_description!(
            "[weekday repr:short], [day] [month repr:short] [year] [hour]:[minute]:[second] GMT"
        ))?;
        entry.insert(HeaderValue::from_str(&date)?);
    }
    let mut wire_headers = wire::HeaderMap::new();
    for (name, value) in &headers {
        wire_headers.append(
            wire::HeaderName::from_bytes(name.as_str().as_bytes())?,
            wire::HeaderValue::from_bytes(value.as_bytes())?,
        );
    }
    let version = if version == Version::HTTP_10 {
        wire::Version::HTTP_10
    } else {
        wire::Version::HTTP_11
    };
    let mut bytes = Vec::new();
    write_response_head(&mut bytes, status.as_u16().into(), version, &wire_headers)?;
    out.write_all(&bytes).await?;
    out.flush().await?;
    if head || bodyless {
        return Ok(keep_alive);
    }
    let mut stream = body.into_data_stream();
    while let Some(data) = stream.next().await {
        let data = data?;
        if data.is_empty() {
            continue;
        }
        if chunked {
            for part in data.chunks(16 * 1024) {
                bytes.clear();
                encode_chunk(part, &mut bytes);
                out.write_all(&bytes).await?;
            }
        } else {
            out.write_all(&data).await?;
        }
        out.flush().await?;
    }
    if chunked {
        out.write_all(b"0\r\n\r\n").await?;
        out.flush().await?;
    }
    Ok(keep_alive)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn vision_framing_checks_the_total_before_reading_oversized_chunks() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let raw = r#"{"mcp_router":true,"providers":[{"id":"r","models":["eye"],"endpoints":{"chat":"https://example.org/v1"},"catalog_specs":{"eye":{"modalities":{"input":["image","text"]}}}}]}"#;
        std::fs::write(dir.path().join("settings.json"), raw)?;
        let app = gateway::router(
            crate::config::Config::parse(raw)?,
            "fixture".into(),
            Default::default(),
            dir.path(),
        )?;
        let tail = r#""jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let ping = format!("1\r\n{{\r\n{:x}\r\n{tail}\r\n0\r\n\r\n", tail.len());
        for (path, framing, payload, expected) in [
            (
                "mcp/crabforge/vision",
                "Content-Length: 33554433\r\nExpect: 100-continue",
                "",
                413,
            ),
            (
                "mcp/magpie/vision",
                "Transfer-Encoding: chunked",
                "1\r\n{\r\n2000000\r\n",
                413,
            ),
            (
                "v1/chat/completions",
                "Transfer-Encoding: chunked",
                "800001\r\n",
                413,
            ),
            (
                "mcp/crabforge/vision",
                "Transfer-Encoding: chunked",
                ping.as_str(),
                200,
            ),
        ] {
            let (mut client, server) = tokio::io::duplex(4096);
            let request = format!(
                "POST /{path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer fixture\r\n{framing}\r\nConnection: close\r\n\r\n{payload}"
            );
            let (served, received) = tokio::join!(serve(server, &app, Connection::Local), async {
                client.write_all(request.as_bytes()).await?;
                let mut response = String::new();
                timeout(Duration::from_secs(5), client.read_to_string(&mut response)).await??;
                assert!(
                    response.starts_with(&format!("HTTP/1.1 {expected} ")),
                    "{path} {response}"
                );
                if expected == 200 {
                    assert!(response.contains(r#""result":{}"#), "{response}");
                }
                Ok::<_, anyhow::Error>(())
            });
            received?;
            served?;
        }
        Ok(())
    }

    #[tokio::test]
    async fn sharing_requires_a_named_key_and_never_grants_local_privileges() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let key = gateway::keys::manage(dir.path(), "add", "", "Laptop", vec![], vec![])?;
        let secret = key["key"].as_str().unwrap();
        let app = gateway::router(
            crate::config::Config {
                share_lan: true,
                ..Default::default()
            },
            "owner".into(),
            Default::default(),
            dir.path(),
        )?;
        for (source, k, path, extra, status) in [
            (Connection::Network, "owner", "models", "", 403),
            (Connection::Network, "invalid", "models", "", 401),
            (Connection::Network, secret, "models", "", 200),
            (
                Connection::Denied,
                secret,
                "models",
                "X-Real-IP: 127.0.0.1\r\n",
                403,
            ),
            (Connection::Peer, "owner", "crabforge/accounts", "", 403),
            (
                Connection::Local,
                "owner",
                "models",
                "Forwarded: for=127.0.0.1\r\n",
                403,
            ),
            (
                Connection::Local,
                secret,
                "crabforge/limit",
                "X-Forwarded-For: 127.0.0.1\r\n",
                200,
            ),
            (
                Connection::Network,
                secret,
                "models",
                "X-Crabforge-Account: x/y\r\n",
                403,
            ),
            (Connection::Local, "owner", "crabforge/accounts", "", 200),
        ] {
            let (mut client, server) = tokio::io::duplex(4096);
            let request = format!(
                "GET /v1/{path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {k}\r\n{extra}Connection: close\r\n\r\n"
            );
            let (served, reply) = tokio::join!(serve(server, &app, source), async {
                client.write_all(request.as_bytes()).await?;
                let mut reply = String::new();
                client.read_to_string(&mut reply).await?;
                Ok::<_, std::io::Error>(reply)
            });
            served?;
            let reply = reply?;
            assert!(
                reply.starts_with(&format!("HTTP/1.1 {status} ")),
                "{source:?} {path} {reply}"
            );
        }
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn early_rejection_flushes_before_discarding_a_late_upload() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let app = gateway::router(
            Default::default(),
            "fixture".into(),
            Default::default(),
            dir.path(),
        )?;
        for framing in ["Content-Length: 4096", "Transfer-Encoding: chunked"] {
            let (mut client, server) = tokio::io::duplex(512);
            let request = format!(
                "POST /v1/responses HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer unknown\r\n{framing}\r\n\r\n"
            );
            let (served, received) = tokio::join!(serve(server, &app, Connection::Local), async {
                client.write_all(request.as_bytes()).await?;
                let mut response = String::new();
                client.read_to_string(&mut response).await?;
                assert!(response.starts_with("HTTP/1.1 401 "), "{response}");
                assert!(response.contains("connection: close"));
                // The client can finish a write already in flight after the
                // server half-closes. Never make it wait for a body reader.
                client.write_all(&[b'x'; 4096]).await?;
                Ok::<_, std::io::Error>(())
            });
            received?;
            served?;
        }
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn idle_connection_closes_and_partial_request_times_out() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let app = gateway::router(
            Default::default(),
            "fixture".into(),
            Default::default(),
            dir.path(),
        )?;
        for (next, timed_out) in [("", false), ("GET /v1/models HTTP/1.1\r\n", true)] {
            let (mut client, server) = tokio::io::duplex(4096);
            let request = format!(
                "GET /v1/models HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer fixture\r\n\r\n{next}"
            );
            let (served, reply) = tokio::join!(serve(server, &app, Connection::Local), async {
                client.write_all(request.as_bytes()).await?;
                let mut reply = String::new();
                client.read_to_string(&mut reply).await?;
                Ok::<_, std::io::Error>(reply)
            });
            served?;
            let reply = reply?;
            assert!(reply.starts_with("HTTP/1.1 200 "), "{reply}");
            assert!(reply.contains(r#"{"object":"list","data":[]}"#));
            assert_eq!(reply.contains("HTTP/1.1 408 "), timed_out, "{reply}");
        }
        Ok(())
    }
}
