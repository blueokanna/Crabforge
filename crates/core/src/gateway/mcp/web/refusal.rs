//! Quota refusals can change where a query is sent. Only classify responses
//! from a provider, never a local queue, session or gateway budget refusal.
use crate::gateway::rate_limit::Upstream;
use axum_core::{body::Body, response::Response};
use http_body_util::{BodyExt, Limited};
use nextjson::Value;
use std::time::Duration;

#[derive(Debug)]
pub(in crate::gateway::mcp) struct ProviderLimit(pub u16);

impl std::fmt::Display for ProviderLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Search provider quota, credit or rate limit reached")?;
        if self.0 >= 400 {
            write!(f, " (HTTP {})", self.0)?;
        }
        Ok(())
    }
}

impl std::error::Error for ProviderLimit {}

pub(super) fn limited(reply: &Value) -> bool {
    reply.get("error").is_some_and(limit_code)
}

pub(super) fn limit_code(error: &Value) -> bool {
    ["code", "type", "status"].into_iter().any(|key| {
        matches!(
            error.get(key).and_then(Value::as_str),
            Some(
                "insufficient_quota"
                    | "quota_exceeded"
                    | "billing_hard_limit_reached"
                    | "insufficient_balance"
                    | "insufficient_credits"
                    | "rate_limit_exceeded"
                    | "rate_limit_error"
                    | "RESOURCE_EXHAUSTED"
            )
        )
    })
}

// A definitive status needs no body. Ambiguous statuses require a complete
// envelope, even if a prefix by itself would be valid JSON.
pub(super) async fn check(response: Response) -> Result<(), ProviderLimit> {
    check_with(response, limited).await
}

pub(super) async fn check_with(
    response: Response,
    classify: impl FnOnce(&Value) -> bool,
) -> Result<(), ProviderLimit> {
    let status = response.status().as_u16();
    let refused = match status {
        402 | 429 => true,
        400 | 403 => {
            let read = Limited::new(response.into_body(), 8192).collect();
            if let Ok(Ok(data)) = tokio::time::timeout(Duration::from_secs(1), read).await {
                super::search_reply(&data.to_bytes())
                    .as_ref()
                    .is_some_and(classify)
            } else {
                false
            }
        }
        _ => false,
    };
    if refused {
        Err(ProviderLimit(status))
    } else {
        Ok(())
    }
}

// Consume before RequestLog wraps the body. Discarding a vendor error is
// intentional and must not be recorded as a client disconnect.
pub(in crate::gateway) async fn search_refusal(response: Response) -> Response {
    let mut reply = Response::new(Body::empty());
    *reply.status_mut() = response.status();
    if check(response).await.is_err() {
        reply.extensions_mut().insert(Upstream);
    }
    reply
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Bytes;
    use futures_util::{StreamExt, stream};
    use tokio::time::Instant;

    #[tokio::test(start_paused = true)]
    async fn refusal_status_and_complete_envelopes_bound_the_wait() {
        let error = r#"{"error":{"code":"insufficient_quota"}}"#;
        let stalled = || {
            Body::from_stream(
                stream::iter([Ok::<_, std::io::Error>(Bytes::from_static(
                    error.as_bytes(),
                ))])
                .chain(stream::pending()),
            )
        };
        let response = |status: u16, body| Response::builder().status(status).body(body).unwrap();
        let start = Instant::now();
        for status in [402, 429, 500] {
            let reply = search_refusal(response(status, stalled())).await;
            assert_eq!(reply.status(), status);
            assert_eq!(
                reply.extensions().get::<Upstream>().is_some(),
                status != 500
            );
        }
        assert_eq!(start.elapsed(), Duration::ZERO);
        for status in [400, 403] {
            let start = Instant::now();
            assert!(check(response(status, stalled())).await.is_ok());
            assert_eq!(start.elapsed(), Duration::from_secs(1));
        }
        for size in [8192, 8193] {
            let body = Body::from(format!("{error:<size$}"));
            assert_eq!(check(response(400, body)).await.is_err(), size == 8192);
        }
        for ambiguous in [
            r#"{"error":{},"err\u006fr":{"code":"quota_exceeded"}}"#,
            r#"{"error":{"code":"invalid_request","c\u006fde":"quota_exceeded"}}"#,
            r#"{"error":{"code":"quota_exceeded"},"data":[{"id":3,"id":2}]}"#,
        ] {
            assert!(super::super::search_reply(ambiguous.as_bytes()).is_none());
            assert!(check(response(403, Body::from(ambiguous))).await.is_ok());
        }
    }
}
