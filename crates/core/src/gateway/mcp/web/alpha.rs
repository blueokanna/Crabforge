//! Codex web.run is a standalone tool request. The model chooses the relay,
//! but only a managed search through a model generates a model turn.
use super::{
    Admission, Caller, Gateway, Parts, Policy, Purpose, Query, Route, SEARCH, Settings, Target,
    WEB, Wire, admit, select,
};
use crate::gateway::{
    Api, Destination, accounts, admin, classifier, effort, failure, json_response, keys, lanes,
    mcp, rate_limit, routing, selection,
};
use crate::redaction::{Replacements, RequestMask};
use crate::service::Connection;
use anyhow::{Context, Result, ensure};
use axum_core::response::{IntoResponse,Response};
use bytes::Bytes;
use futures_util::StreamExt;
use http::{Request, StatusCode, header};
use http_body_util::{BodyExt, Limited};
use nextjson::{Value, json};
use std::{ops::Range, sync::Arc, time::Duration};
use tokio::{
    sync::OwnedSemaphorePermit,
    time::{Instant, timeout_at},
};
use zeroize::Zeroizing;

const API: Api<'static> = Api::Responses("alpha/search");
const REPLY_LIMIT: usize = 2 * 1024 * 1024;

// Codex treats an HTTP error as fatal to the conversation. Report tool
// unavailability inside output, while keeping protocol and access errors HTTP.
fn output(text: &str) -> Response {
    json_response(
        StatusCode::OK,
        &json!({"encrypted_output":null,"output":text}),
    )
}

struct Search {
    body: Bytes,
    model: String,
    range: Range<usize>,
    queries: Vec<Query>,
    live: bool,
    restore: Replacements,
}

impl Search {
    fn parse(mut body: Bytes, count: u8, mask: Option<RequestMask>) -> Result<Self> {
        let mut v = crate::json::bounded_value(&body).context("Invalid search request")?;
        let mut selected =
            selection(&body, API).map_err(|_| anyhow::anyhow!("Expected one model"))?;
        ensure!(!selected.model.trim().is_empty(), "Missing model");
        let settings = v.get("settings").filter(|s| !s.is_null());
        ensure!(
            settings.is_none_or(Value::is_object),
            "Invalid search settings"
        );
        let live = match settings.and_then(|s| s.get("external_web_access")) {
            None | Some(Value::Null) => true,
            Some(mode) if mode.is_object() => false,
            Some(mode) => mode.as_bool().context("Invalid web access mode")?,
        };
        let mut queries = Vec::new();
        if let Some(commands) = v.get("commands").filter(|v| !v.is_null()) {
            ensure!(commands.is_object(), "Invalid commands");
            let mut entries = 0;
            for (key, images) in [("search_query", false), ("image_query", true)] {
                if let Some(list) = commands.get(key).filter(|v| !v.is_null()) {
                    let list = list.as_array().context("Expected an array of queries")?;
                    entries += list.len();
                    ensure!(entries <= 20, "Too many queries");
                    for entry in list {
                        if let Some(query) = Query::codex(entry, images, count)? {
                            queries.push(query);
                        }
                    }
                }
            }
        }
        let mut restore = Replacements::default();
        if let Some(mask) = mask {
            let (changed, table) = mask.apply(&mut v)?;
            restore = table;
            if changed {
                body = nextjson::to_vec(&v).map_err(anyhow::Error::msg)?.into();
                ensure!(body.len() <= mcp::SMALL_FRAME, "Masked request too large");
                selected =
                    selection(&body, API).map_err(|_| anyhow::anyhow!("Invalid masked model"))?;
            }
        }
        Ok(Self {
            body,
            model: selected.model,
            range: selected.range,
            queries,
            live,
            restore,
        })
    }

    fn parts(&self, wire: &str) -> Vec<Bytes> {
        if wire == self.model {
            return vec![self.body.clone()];
        }
        vec![
            self.body.slice(..self.range.start),
            Bytes::from(nextjson::to_vec(wire).expect("model string")),
            self.body.slice(self.range.end..),
        ]
    }
}

pub(in crate::gateway) async fn alpha_search(
    gw: &Gateway,
    parts: &Parts,
    caller: &Caller<'_>,
    body: impl Future<Output = Result<Bytes>>,
) -> Response {
    if !caller.access.tool(WEB, SEARCH) {
        return keys::forbidden();
    }
    let Ok(slot) = gw.mcp.capacity.dispatches.clone().try_acquire_owned() else {
        return failure(StatusCode::TOO_MANY_REQUESTS, "Search busy");
    };
    let (body, permit) = match gw.read_body_limited(body, mcp::SMALL_FRAME).await {
        Ok(pair) => pair,
        Err((status, msg)) => return failure(status, msg),
    };
    let Some(cfg) = mcp::tool_settings(gw, true).await else {
        return failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "Search settings unavailable",
        );
    };
    let count = cfg.search_count.unwrap_or(6).clamp(1, 20);
    let mask = caller.access.masks(gw).then(|| {
        if gw.config.restore_redactions {
            RequestMask::scoped(
                gw.token.value.as_bytes(),
                caller.agent.as_deref(),
                caller.affinity(),
            )
        } else {
            RequestMask::default()
        }
    });
    let slot=Arc::new(slot);
    let parsing=slot.clone();
    let Ok(Ok(search)) =
        tokio::task::spawn_blocking(move || {
            let _slot=parsing;
            Search::parse(body, count, mask)
        }).await
    else {
        return failure(StatusCode::BAD_REQUEST, "Invalid web search request");
    };
    let id = caller.access.original(&search.model);
    let Some((_, &route)) = gw.resolve_for(id, &caller.access) else {
        return crate::gateway::unknown_model(id);
    };
    if !caller.access.allows(gw, route) || !caller.access.conversational(gw, route) {
        return keys::forbidden();
    }
    if cfg.web_search == "off" {
        return output("Web search is disabled.");
    }
    let deadline = Instant::now() + Duration::from_secs(120);
    let turn = Turn {
        gw,
        parts,
        cfg: &cfg,
        deadline,
    };
    tokio::select! {
        biased;
        _=gw.mcp.shutdown.cancelled()=>failure(StatusCode::SERVICE_UNAVAILABLE,"Gateway stopped"),
        reply=timeout_at(deadline,turn.run(caller.clone(),route,search,permit))=>reply.unwrap_or_else(|_|output("Web search timed out.")),
    }
}

struct Turn<'a> {
    gw: &'a Gateway,
    parts: &'a Parts,
    cfg: &'a Settings,
    deadline: Instant,
}

impl<'a> Turn<'a> {
    async fn run(
        &self,
        mut caller: Caller<'a>,
        route: Route,
        search: Search,
        permit: Arc<OwnedSemaphorePermit>,
    ) -> Response {
        let gw = self.gw;
        let picks = gw.picks_from(&self.cfg.group_picks);
        let pin = match accounts::Pin::read(gw, route, &picks, &self.parts.headers) {
            Ok(pin) => pin,
            Err(msg) => return failure(StatusCode::BAD_REQUEST, msg),
        };
        let policy = Policy {
            configured: &self.cfg.web_search,
            network: admin::source(self.parts) == Some(Connection::Network),
            codex: true,
            purpose: Purpose::Web(Wire::External),
        };
        caller.tool_policy = Some(policy);
        if gw
            .config
            .providers
            .iter()
            .any(|p| p.searches && !p.endpoints.responses.is_empty())
        {
            let request = routing::RequestRoute {
                api: Api::Responses("responses"),
                access: &caller.access,
                picks: &picks,
                pin: pin.as_ref(),
                orders: &crate::routing_plugins::Orders::new(&gw.routing_plugins, &gw.root),
                effort: &effort::Requested::new(&[], None),
                direct_tier: None,
                window_tokens: 0,
                billing: Default::default(),
                budget: None,
                facts: None,
                session: None,
                paused: &Default::default(),
                rate_limited: &rate_limit::SkippedLimits::default(),
                classifier: false,
                tool_policy: None,
                explicit_web: None,
                allow_fallbacks: false,
            };
            let classification = classifier::Classification::new(&permit, &caller.access, None);
            let mut candidates = std::pin::pin!(gw.candidates(route, request, classification));
            let mut first = true;
            while let Some(candidate) = candidates.next().await {
                let target = candidate.target;
                if candidate.cooldown(gw).is_some() || !target.protocols.text {
                    continue;
                }
                let p = &gw.config.providers[target.provider];
                // Do not skip a preferred local route to find a later relay.
                if !p.searches
                    || p.remote_gateway
                    || !matches!(
                        candidate.destination,
                        Destination::Upstream(_, Api::Responses("responses"), None)
                    )
                {
                    if first {
                        break;
                    }
                    continue;
                }
                first = false;
                let reply = self.relay(&caller, target, pin.as_ref(), &search).await;
                if !policy.current(gw, &caller.access).await {
                    return keys::forbidden();
                }
                match reply {
                    Ok(response) => return response,
                    Err(error) if matches!(error.downcast_ref::<lanes::Refusal>(),Some(lanes::Refusal::Revoked)) => return keys::forbidden(),
                    Err(_) => (),
                }
            }
        }
        // Managed model calls acquire their own gateway slot.
        drop(permit);
        if pin.is_some() {
            return output("Web search is unavailable on the selected account.");
        }
        if !search.live {
            return output(
                "The requested cached or indexed search mode is unavailable. No live search was made.",
            );
        }
        if search.queries.is_empty() {
            return output(
                "Use search_query or image_query. This search service cannot open, click or find within a page.",
            );
        }
        let mut answer = String::new();
        let multiple = search.queries.len() > 1;
        for (index, query) in search.queries.into_iter().enumerate() {
            let Some(backend) = select(
                gw,
                &caller.access,
                &self.cfg.web_search,
                &self.cfg.group_picks,
                &self.cfg.search_apis,
            ) else {
                return output("No authorized web search service is available.");
            };
            let policy = backend.policy(self.cfg, self.parts, true);
            caller.tool_policy = Some(policy);
            let result = backend
                .search(gw, &caller, self.parts, query, self.deadline)
                .await;
            if !policy.current(gw, &caller.access).await {
                return keys::forbidden();
            }
            if index > 0 {
                answer.push_str("\n\n");
            }
            if multiple {
                answer.push_str(&format!("Search {}\n", index + 1));
            }
            answer.push_str(result.as_deref().unwrap_or("Web search unavailable."));
            if answer.len() > REPLY_LIMIT {
                return output("Web search reply exceeds 2 MiB.");
            }
        }
        output(&answer)
    }

    async fn relay(
        &self,
        caller: &Caller<'_>,
        target: Target,
        pin: Option<&accounts::Pin>,
        search: &Search,
    ) -> Result<Response> {
        let gw = self.gw;
        let p = &gw.config.providers[target.provider];
        let model = &p.models[target.model];
        let url = API.url(p, model).context("Search endpoint unavailable")?;
        let Admission {
            ticket,
            session,
            _hold: hold,
        } = admit(
            gw,
            caller,
            &self.parts.headers,
            SEARCH,
            search.body.len(),
            Some(target),
        )
        .await?;
        let mut scope = lanes::Scope::new(gw, &caller.access, Some(&ticket), session);
        scope.tool_policy = caller.tool_policy.as_ref();
        let (_, lease) = scope.take(&[scope.lane(p)?.for_api(target)]).await?;
        let client = lanes::Client {
            scope,
            lease: &lease,
            model,
        };
        let body = search.parts(&p.wire_name(model));
        let ((request, keys, id, permit), wait) = client
            .admit(|| async {
                let permit = mcp::search_permit(gw).await?;
                scope.revalidate().await?;
                if let Some(hold)=&hold {
                    ensure!(hold.select(&caller.access,&p.id,model,search.body.len(),||None).await?.is_none(),"Search budget exhausted");
                } else if caller.access.named() {
                    crate::gateway::keys::budget::check_unlimited(&gw.key_queue,&gw.root,&caller.access).await?;
                }
                let mut req = Request::post(url.as_str())
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ACCEPT, "application/json")
                    .header(header::ACCEPT_ENCODING, "identity")
                    .header(header::USER_AGENT, crate::USER_AGENT)
                    .header(
                        header::CONTENT_LENGTH,
                        body.iter().map(Bytes::len).sum::<usize>(),
                    );
                for name in ["originator", "session_id", "x-codex-parent-thread-id"] {
                    if let Some(header) = self.parts.headers.get(name) {
                        req = req.header(name, header);
                    }
                }
                let mut keys = Zeroizing::new(Vec::new());
                let mut id = String::new();
                if !p.key_env.is_empty() {
                    keys.push(
                        crate::config::provider_key(&gw.root, &p.key_env)?
                            .context("Missing provider key")?,
                    );
                    id = accounts::key_id(gw, &keys[0]);
                    ensure!(lease.matches_key(&id), "Provider key changed");
                    req = crate::config::authenticate(
                        req,
                        &url,
                        "openai",
                        &keys[0],
                        p.endpoints.auth_header,
                    );
                }
                ensure!(
                    pin.is_none_or(|pin| pin.id == id)
                        && caller
                            .access
                            .accounts(target.provider)
                            .is_none_or(|a| a.contains_key(&id)),
                    "Search account unavailable"
                );
                let mut request = req.body(body.clone())?;
                for name in ["authorization", "api-key", "x-api-key"] {
                    if let Some(header) = request.headers_mut().get_mut(name) {
                        header.set_sensitive(true);
                    }
                }
                Ok((request, keys, id, permit))
            })
            .await?;
        let deadline = self.deadline.min(Instant::now() + Duration::from_secs(30));
        let run = gw.begin_web_tool(caller, ticket, SEARCH, (&p.id, model), deadline);
        let attempt = run.plan_exchange(model, id, lease.queued_ms.saturating_add(wait));
        let mut status = 502;
        let answer = timeout_at(deadline, async {
            let response = gw.client.send(request).await?;
            if response.status() == StatusCode::TOO_MANY_REQUESTS {
                gw.lanes.observe_limit(
                    &gw.rate_limits[target.provider],
                    p.original_id(model),
                    response.headers(),
                );
            }
            if !response.status().is_success() {
                status = response.status().as_u16();
                anyhow::bail!("Search declined");
            }
            super::validate_headers(response.headers())?;
            let bytes = Limited::new(response.into_body(), REPLY_LIMIT)
                .collect()
                .await
                .map_err(|_| anyhow::anyhow!("Invalid search reply"))?
                .to_bytes();
            let (bytes, mut value) = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let reply = crate::json::bounded_value(&bytes).context("Invalid search reply")?;
                ensure!(
                    reply.get("error").is_none_or(Value::is_null)
                        && reply.get("output").is_some_and(Value::is_string)
                        && reply
                            .get("encrypted_output")
                            .is_none_or(|v| v.is_null() || v.is_string())
                        && !contains_key(&reply, &keys),
                    "Invalid search reply"
                );
                Ok::<_, anyhow::Error>((bytes,reply))
            })
            .await??;
            ensure!(lease.current(model), lanes::Refusal::Revoked);
            // Keep encrypted data and unknown metadata byte-for-byte unless
            // restoring a request-scoped placeholder in the visible output.
            let bytes = if let Some(output) = search.restore.restore_tool_text(value["output"].as_str().unwrap())? {
                value.as_object_mut().unwrap().insert("output".into(), Value::String(output));
                let restored = nextjson::to_vec(&value).map_err(anyhow::Error::msg)?;
                ensure!(restored.len()<=REPLY_LIMIT,"Search reply exceeds 2 MiB");
                Bytes::from(restored)
            } else { bytes };
            status = 200;
            Ok(([(header::CONTENT_TYPE,"application/json")],bytes).into_response())
        })
        .await
        .unwrap_or_else(|_| {
            status = 504;
            Err(anyhow::anyhow!("Search timed out"))
        });
        if answer.is_ok() {
            lease.answered();
        }
        attempt.finish(status, answer.is_ok());
        run.finish(answer.is_ok());
        answer
    }
}

fn contains_key(v: &Value, keys: &[String]) -> bool {
    if keys.is_empty() {
        return false;
    }
    match v {
        Value::String(s) => super::echoes(s, keys),
        Value::Array(a) => a.iter().any(|v| contains_key(v, keys)),
        Value::Object(m) => m
            .iter()
            .any(|(k, v)| super::echoes(k, keys) || contains_key(v, keys)),
        _ => false,
    }
}
