use crate::exchange::{Body, Response};
use crate::gateway::lanes::Client;
use anyhow::Result;
use bytes::Bytes;
use courierust::courierust_http::StatusCode;
use futures_util::{StreamExt, stream};
use std::sync::OnceLock;

string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum AuthHeader {
        #[default] Both => "" | "both",
        ApiKey => "x-api-key",
        Bearer => "bearer",
    }
}

impl AuthHeader {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::Both
    }
}

pub(crate) fn conflict(body: &[u8]) -> bool {
    let text = String::from_utf8_lossy(body).to_ascii_lowercase();
    text.contains("x-api-key")
        && text.contains("authorization")
        && [
            "同时",
            "并存",
            "共存",
            "只能使用一个",
            "只能选择一个",
            "只能有一个",
            "cannot both",
            "can't both",
            "can not both",
            "cannot be both",
            "not both",
            "together",
            "at the same time",
            "simultaneous",
            "mutually exclusive",
            "only one of",
            "only one auth",
            "only one header",
            "both present",
            "both be present",
            "both provided",
            "both be provided",
        ]
        .iter()
        .any(|phrase| text.contains(phrase))
}

/// Inspect a bounded prefix while retaining the original response for unrelated 401s.
async fn inspect(response: Response) -> Result<(bool, Response)> {
    let (parts, body) = response.split();
    let mut data = body.into_data_stream();
    let mut prefix = Vec::new();
    let mut tail = Bytes::new();
    const LIMIT: usize = 64 * 1024;
    while prefix.len() < LIMIT
        && let Some(next) = data.next().await
    {
        let mut chunk = next?;
        let size = chunk.len().min(LIMIT - prefix.len());
        prefix.extend_from_slice(&chunk.split_to(size));
        tail = chunk;
    }
    let refused = conflict(&prefix);
    let body = Body::from_stream(stream::iter([Ok(Bytes::from(prefix)), Ok(tail)]).chain(data));
    Ok((refused, parts.with_body(body)))
}

/// Only a third-party Messages request initially carrying both provider credentials
/// may negotiate. Other protocols retain their original transport and signing path.
pub(crate) async fn send(
    client: &Client<'_>,
    mut request: crate::exchange::Outbound,
    learned: &OnceLock<AuthHeader>,
) -> Result<Response> {
    if !request.request.headers.contains_key("authorization")
        || !request.request.headers.contains_key("x-api-key")
    {
        return client.send(request).await;
    }
    let single = |r: &mut crate::exchange::Outbound, mode: AuthHeader| match mode {
        AuthHeader::ApiKey => {
            r.request.headers.remove("authorization");
        }
        AuthHeader::Bearer => {
            r.request.headers.remove("x-api-key");
        }
        AuthHeader::Both => {}
    };
    if let Some(&mode) = learned.get() {
        single(&mut request, mode);
        return client.send(request).await;
    }
    let response = client.send(request.clone()).await?;
    if response.status != StatusCode::UNAUTHORIZED {
        return Ok(response);
    }
    let (refused, mut response) = inspect(response).await?;
    if refused {
        for mode in [AuthHeader::ApiKey, AuthHeader::Bearer] {
            let mut attempt = request.clone();
            single(&mut attempt, mode);
            response = client.send(attempt).await?;
            if !matches!(
                response.status,
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            ) {
                if response.status.is_success() {
                    let _ = learned.set(mode);
                }
                break;
            }
        }
    }
    Ok(response)
}
