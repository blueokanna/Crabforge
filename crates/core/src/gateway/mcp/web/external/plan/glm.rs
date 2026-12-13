//! A GLM Coding Plan exposes search over Streamable HTTP. Each search owns a
//! fresh MCP session bound to the same provider credential for its lifetime.
use super::*;
use crate::{gateway::mcp::transport, mcp_stdio::VERSIONS, translate::sse};
use axum_core::{body::Body, response::Response};
use tokio::time::{Instant, timeout_at};

#[cfg(test)]
mod tests;

pub(super) const PATH: &str = "/api/mcp/web_search_prime/mcp";
const VERSION: &str = "2025-03-26";
const CLOSE_WAIT: Duration = Duration::from_secs(3);

pub(super) fn recognizes(url: &Url, chat: &str) -> bool {
    // The pay-as-you-go API shares the Anthropic base with the plan. Require
    // the plan's Chat base and an effective model endpoint on that same origin.
    url.scheme() == "https"
        && url.port().is_none()
        && matches!(url.host_str(), Some("api.z.ai" | "open.bigmodel.cn"))
        && matches!(
            url.path(),
            "/api/coding/paas/v4/chat/completions"
                | "/api/v1/responses"
                | "/api/anthropic/v1/messages"
        )
        && crate::config::endpoint(chat).is_ok_and(|base| {
            base.origin() == url.origin()
                && base.path().trim_end_matches('/') == "/api/coding/paas/v4"
        })
}

#[derive(Default)]
struct Session {
    id: Option<HeaderValue>,
    version: Option<HeaderValue>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Initialize,
    Notify,
    Search,
    Close,
}

impl Step {
    fn operation(self) -> &'static str {
        match self {
            Self::Initialize => "initialize",
            Self::Notify => "notifications/initialized",
            Self::Search => "web_search_prime",
            Self::Close => "close",
        }
    }

    fn request(self, url: &Url, query: &Query, session: &Session) -> Result<Request<Vec<Bytes>>> {
        let mut req = match self {
            Self::Initialize => post(
                url.as_str(),
                json!({
                    "jsonrpc":"2.0", "id":1, "method":"initialize",
                    "params":{"protocolVersion":VERSION, "capabilities":{},
                        "clientInfo":{"name":"crabforge-search","version":env!("CARGO_PKG_VERSION")}}
                }),
            )?,
            Self::Notify => post(
                url.as_str(),
                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            )?,
            Self::Search => post(
                url.as_str(),
                json!({
                    "jsonrpc":"2.0", "id":2, "method":"tools/call",
                    "params":{"name":"web_search_prime","arguments":{"search_query":query.scoped()}}
                }),
            )?,
            Self::Close => Request::delete(url.as_str()).body(Vec::new())?,
        };
        headers(&mut req);
        let headers = req.headers_mut();
        headers.insert(
            header::ACCEPT,
            HeaderValue::from_static("application/json, text/event-stream"),
        );
        if let Some(id) = &session.id {
            headers.insert("mcp-session-id", id.clone());
        }
        if let Some(version) = &session.version {
            headers.insert("mcp-protocol-version", version.clone());
        }
        Ok(req)
    }
}

// Read only through the matching message. A server may leave the event
// stream open, and may send notifications before answering tools/call.
async fn rpc(response: Response, id: u64, permit: &Arc<OwnedSemaphorePermit>) -> Result<Value> {
    let event_stream = sse::is_event_stream(response.headers());
    let response = response.map(|body| Body::new(Limited::new(body, MAX_REPLY)));
    let mut events = if event_stream {
        transport::events(response)
    } else {
        let bytes = response
            .into_body()
            .collect()
            .await
            .context("Incomplete GLM reply")?
            .to_bytes();
        return transport::rpc_result(decode(bytes, permit).await?, id);
    };
    for _ in 0..256 {
        let (name, data) = events
            .next()
            .await
            .context("Missing GLM search reply")?
            .context("Invalid GLM event stream")?;
        if !matches!(name.as_str(), "" | "message") {
            continue;
        }
        let message = decode(data.into(), permit).await?;
        if message.get("method").is_none()
            && message.get("id").and_then(crate::json::unsigned) == Some(id)
        {
            return transport::rpc_result(message, id);
        }
    }
    anyhow::bail!("Too many GLM search events")
}

async fn decode(bytes: Bytes, permit: &Arc<OwnedSemaphorePermit>) -> Result<Value> {
    let small = bytes.len() <= 64 * 1024;
    let parse = move || {
        ensure!(
            crate::json::within_tree_limit(&bytes),
            "GLM search reply too complex"
        );
        transport::decode(&bytes).context("Invalid GLM search reply")
    };
    if small {
        return parse();
    }
    let permit = permit.clone();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        parse()
    })
    .await
    .context("GLM search processing interrupted")?
}

impl Session {
    async fn parse(
        &mut self,
        response: Response,
        step: Step,
        query: Arc<Query>,
        mut keys: Arc<Keys>,
        permit: OwnedSemaphorePermit,
    ) -> Result<Vec<Source>> {
        validate_headers(response.headers())?;
        let permit = Arc::new(permit);
        match step {
            Step::Initialize => {
                self.id = transport::session_id(response.headers())?;
                let result = rpc(response, 1, &permit).await?;
                let version = field(&result, "protocolVersion");
                ensure!(VERSIONS.contains(&version), "Unsupported GLM MCP protocol");
                self.version = Some(HeaderValue::from_str(version)?);
            }
            Step::Search => {
                let result = rpc(response, 2, &permit).await?;
                if let Some(id) = &self.id {
                    Arc::make_mut(&mut keys).push(id.to_str()?.to_owned());
                }
                return tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    let pages = reply::glm(&query, &result)?;
                    validate_pages(&pages, &keys)?;
                    Ok(pages)
                })
                .await
                .context("GLM search processing interrupted")?;
            }
            Step::Notify | Step::Close => {
                Limited::new(response.into_body(), MAX_REPLY)
                    .collect()
                    .await
                    .map_err(|_| anyhow::anyhow!("Invalid GLM acknowledgment"))?;
            }
        }
        Ok(Vec::new())
    }

    async fn exchange(
        &mut self,
        dispatch: &Dispatch<'_>,
        step: Step,
        query: &Arc<Query>,
    ) -> Result<Vec<Source>> {
        let mut req = step.request(&dispatch.plan.url, query, self)?;
        let submit = dispatch.submit(&mut req, step.operation());
        let close_by = Instant::now() + CLOSE_WAIT;
        let Submission {
            mut attempt,
            keys,
            permit,
        } = if step == Step::Close {
            timeout_at(close_by, submit).await??
        } else {
            submit.await?
        };
        if step == Step::Close {
            attempt = attempt.auxiliary();
        }
        let mut status = 502;
        let request = async {
            let response = dispatch
                .gw
                .client
                .send(req)
                .await
                .context("GLM search unavailable")?;
            status = response.status().as_u16();
            ensure!(
                response.status().is_success(),
                "GLM search failed (HTTP {status})"
            );
            let pages = self
                .parse(response, step, query.clone(), keys, permit)
                .await
                .inspect_err(|_| status = 502)?;
            Ok(pages)
        };
        let deadline = if step == Step::Close {
            close_by
        } else {
            Instant::now() + Duration::from_secs(30)
        };
        let result = timeout_at(deadline, request).await;
        if result.is_err() {
            status = 504;
        }
        if matches!(step, Step::Initialize | Step::Notify) && matches!(&result, Ok(Ok(_))) {
            attempt = attempt.auxiliary();
        }
        attempt.finish(
            status,
            matches!(&result, Ok(Ok(pages)) if !pages.is_empty()),
        );
        result.context("GLM search timed out")?
    }
}

pub(super) async fn search(dispatch: &Dispatch<'_>, query: Arc<Query>) -> Result<Vec<Source>> {
    let mut session = Session::default();
    let result = async {
        session.exchange(dispatch, Step::Initialize, &query).await?;
        session.exchange(dispatch, Step::Notify, &query).await?;
        session.exchange(dispatch, Step::Search, &query).await
    }
    .await;
    // Session termination is optional and must respect the same live policy,
    // RPM and credential checks. Never detach work after cancellation.
    if session.id.is_some() && dispatch.run.remaining() > CLOSE_WAIT {
        let _ = session.exchange(dispatch, Step::Close, &query).await;
    }
    result
}
