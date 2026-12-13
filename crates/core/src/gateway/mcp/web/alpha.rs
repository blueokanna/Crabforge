//! Codex web.run is a standalone tool request. The model chooses the relay,
//! but only a managed search through a model generates a model turn.
use super::{
    Caller, Credentials, Gateway, Parts, Query, REPLY_LIMIT, Route, SEARCH, Target, Turn, WEB,
    admit, choices, external, revoked,
    selection::Answer,
    wire::{checked_member, encode_output},
};
use crate::gateway::{
    Api, Destination, accounts, classifier, effort, failure, keys, lanes, mcp, rate_limit, routing,
};
use crate::redaction::{Replacements, RequestMask};
use anyhow::{Context, Result, ensure};
use axum_core::response::{IntoResponse, Response};
use bytes::Bytes;
use futures_util::StreamExt;
use http::{Request, StatusCode, header};
use http_body_util::{BodyExt, Limited};
use nextjson::Value;
use std::{ops::Range, sync::Arc, time::Duration};
use tokio::{
    sync::OwnedSemaphorePermit,
    time::{Instant, timeout_at},
};

const API: Api<'static> = Api::Responses("alpha/search");

// Codex treats an HTTP error as fatal to the conversation. Report tool
// unavailability inside output, while keeping protocol and access errors HTTP.
fn output(text: &str) -> Response {
    let bytes =
        encode_output(br#"{"encrypted_output":null,"output":"#, text, b"}").unwrap_or_else(|_| {
            Bytes::from_static(
                br#"{"encrypted_output":null,"output":"Web search reply exceeds 2 MiB."}"#,
            )
        });
    ([(header::CONTENT_TYPE, "application/json")], bytes).into_response()
}

struct Search {
    body: Bytes,
    model: String,
    range: Range<usize>,
    queries: Vec<Query>,
    live: bool,
    query_only: bool,
    restore: Arc<Replacements>,
}

impl Search {
    fn parse(body: Bytes, count: u8, mask: Option<RequestMask>) -> Result<Self> {
        let mut v = crate::json::bounded_value(&body).context("Invalid search JSON")?;
        let model = v
            .get("model")
            .and_then(Value::as_str)
            .filter(|m| !m.trim().is_empty())
            .context("Missing model")?
            .to_owned();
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
        let mut query_only = false;
        if let Some(commands) = v.get("commands").filter(|v| !v.is_null()) {
            // Codex sends this option alongside the commands. It controls
            // answer length, independently of the provider's search context.
            let length = match commands.get("response_length").filter(|v| !v.is_null()) {
                None => None,
                Some(v) => Some(
                    ["short", "medium", "long"]
                        .into_iter()
                        .find(|&s| Some(s) == v.as_str())
                        .context("Invalid response length")?,
                ),
            };
            query_only = commands
                .as_object()
                .context("Invalid commands")?
                .iter()
                .all(|(key, value)| {
                    matches!(key, "search_query" | "image_query" | "response_length")
                        || value.is_null()
                        || value.as_array().is_some_and(|a| a.is_empty())
                });
            let mut entries = 0;
            for (key, images) in [("search_query", false), ("image_query", true)] {
                if let Some(list) = commands.get(key).filter(|v| !v.is_null()) {
                    let list = list.as_array().context("Expected an array of queries")?;
                    entries += list.len();
                    ensure!(entries <= 20, "Too many queries");
                    for entry in list {
                        if let Some(mut query) = Query::codex(entry, images, count)? {
                            query.response_length = length;
                            queries.push(query);
                        }
                    }
                }
            }
        }
        let (changed, restore) = mask
            .map(|mask| mask.apply(&mut v))
            .transpose()?
            .unwrap_or_default();
        let (body, range) = checked_member(body, &v, "model", changed)?;
        Ok(Self {
            body,
            model,
            range,
            queries,
            live,
            query_only,
            restore: Arc::new(restore),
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
    let slot = Arc::new(slot);
    let parsing = slot.clone();
    let Ok(Ok(search)) = tokio::task::spawn_blocking(move || {
        let _slot = parsing;
        Search::parse(body, count, mask)
    })
    .await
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
        origin: Some(route),
        deadline,
    };
    tokio::select! {
        biased;
        _=gw.mcp.shutdown.cancelled()=>failure(StatusCode::SERVICE_UNAVAILABLE,"Gateway stopped"),
        reply=timeout_at(deadline,turn.run(caller.clone(),route,search,permit))=>reply.unwrap_or_else(|_|output("Web search timed out.")),
    }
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
        if pin
            .as_ref()
            .is_some_and(|pin| !caller.access.allows_pin(pin))
        {
            return keys::forbidden();
        }
        let policy = self.policy(&self.cfg.web_search, None);
        caller.tool_policy = Some(policy);
        let mut own = None;
        let automatic = policy.automatic_search() && search.live;
        if gw.config.providers.iter().any(|p| {
            p.searches && !p.endpoints.responses.is_empty()
                || automatic && external::Search::may_have_plan(p)
        }) {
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
                // A native relay can also open a reference or search a private
                // index. Only override it when the whole command is supported
                // and this caller has a managed backend for the query.
                let relay = p.searches
                    && !p.remote_gateway
                    && matches!(
                        candidate.destination,
                        Destination::Upstream(_, Api::Responses("responses"), None)
                    );
                let prefer_plan = first
                    && relay
                    && self.cfg.search_all
                    && pin.is_none()
                    && search.live
                    && search.query_only
                    && !search.queries.is_empty();
                // Do not skip a preferred local route to find a later relay.
                if first && (!relay || prefer_plan) {
                    if automatic
                        && let Some(external::Search::Plan(mut plan)) =
                            external::Search::plan(gw, target)
                    {
                        plan.pin = pin.as_ref().map(|pin| pin.id.clone());
                        own = Some(plan);
                    }
                    if !relay
                        || own.is_some()
                        || choices(gw, &caller.access, self.cfg, None).next().is_some()
                    {
                        break;
                    }
                }
                if !relay {
                    continue;
                }
                first = false;
                let reply = self.relay(&caller, target, pin.as_ref(), &search).await;
                if !policy
                    .current_for(gw, &caller.access, &[(target, None)])
                    .await
                {
                    return keys::forbidden();
                }
                match reply {
                    Ok(response) => return response,
                    Err(error) if revoked(&error) => return keys::forbidden(),
                    Err(_) => (),
                }
            }
        }
        // Managed model calls acquire their own gateway slot.
        drop(permit);
        if pin.is_some() && own.is_none() {
            return output("Web search is unavailable on the selected account.");
        }
        if !search.live {
            return output(
                "The requested cached or indexed search mode is unavailable. No live search was made.",
            );
        }
        // A mixed command must stay intact even after a relay failure. Running
        // only its queries would lose the references the other actions need.
        if !search.query_only || search.queries.is_empty() {
            return output(
                "This service only supports search_query and image_query. Send page actions such as open, click or find separately to a compatible relay.",
            );
        }
        let Search { queries, .. } = search;
        drop(search.body);
        drop(search.restore);
        let mut answer = String::new();
        let mut routes = Vec::new();
        let multiple = queries.len() > 1;
        for (index, query) in queries.into_iter().enumerate() {
            let Answer { text, via, .. } = match self.managed(&caller, own.as_ref(), query).await {
                Ok(result) => result,
                Err(_) => return keys::forbidden(),
            };
            if !multiple {
                return output(&text);
            }
            routes.extend(via);
            if index > 0 {
                answer.push_str("\n\n");
            }
            answer.push_str(&format!("Search {}\n", index + 1));
            if answer.len() + text.len() > REPLY_LIMIT {
                return output("Web search reply exceeds 2 MiB.");
            }
            answer.push_str(&text);
        }
        // Earlier queries may have used different providers or groups. Check
        // them together against one settings snapshot before publishing any.
        if !policy.current_for(gw, &caller.access, &routes).await {
            return keys::forbidden();
        }
        output(&answer)
    }

    async fn managed(
        &self,
        caller: &Caller<'a>,
        own: Option<&external::Plan>,
        query: Query,
    ) -> Result<Answer> {
        let gw = self.gw;
        let query = Arc::new(query);
        // Account pins take precedence over both the API order and fallbacks.
        if let Some(plan) = own.filter(|plan| plan.pin.is_some()) {
            let policy = caller.tool_policy.context("Missing search policy")?;
            let result = self
                .external(caller, external::Search::Plan(plan.clone()), query)
                .await;
            ensure!(
                policy
                    .current_for(gw, &caller.access, &[(plan.target, None)])
                    .await,
                lanes::Refusal::Revoked
            );
            return match result {
                Ok(answer) => Ok(Answer {
                    via: Some((plan.target, None)),
                    ..answer
                }),
                Err(e) if revoked(&e) => Err(e),
                Err(_) => Ok(Answer::plain(
                    "Web search is unavailable on the selected account.",
                )),
            };
        }
        let mut choices = choices(gw, &caller.access, self.cfg, own).peekable();
        if choices.peek().is_none() {
            return Ok(Answer::plain(
                "No authorized web search service is available.",
            ));
        }
        match self.search(caller, query, choices).await {
            Ok(text) => Ok(text),
            Err(e) if revoked(&e) => Err(e),
            Err(_) => Ok(Answer::plain("Web search unavailable.")),
        }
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
        let body = search.parts(&p.wire_name(model));
        let length = body.iter().map(Bytes::len).sum::<usize>();
        ensure!(length <= mcp::SMALL_FRAME, "Search request exceeds 1 MiB");
        let admission = admit(
            gw,
            caller,
            &self.parts.headers,
            SEARCH,
            length,
            Some(target),
        )
        .await?;
        let scope = admission.scope(gw, caller);
        let (_, lease) = scope.take(&[scope.lane(p)?.for_api(target)]).await?;
        let client = lanes::Client {
            scope,
            lease: &lease,
            model,
        };
        let ((request, keys, id, permit), wait) = client
            .admit(|| async {
                let Credentials { permit, keys, id } =
                    admission.prepare(gw, caller, target, &client).await?;
                ensure!(
                    pin.is_none_or(|pin| pin.id == id),
                    "Search account unavailable"
                );
                let mut req = Request::post(url.as_str())
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ACCEPT, "application/json")
                    .header(header::ACCEPT_ENCODING, "identity")
                    .header(header::USER_AGENT, crate::USER_AGENT)
                    .header(header::CONTENT_LENGTH, length);
                for name in ["originator", "session_id", "x-codex-parent-thread-id"] {
                    if let Some(header) = self.parts.headers.get(name) {
                        req = req.header(name, header);
                    }
                }
                if let Some(key) = keys.first() {
                    req = crate::config::authenticate(
                        req,
                        &url,
                        "openai",
                        key,
                        p.endpoints.auth_header,
                    );
                }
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
        let run = gw.begin_web_tool(
            caller,
            admission.ticket.clone(),
            SEARCH,
            (&p.id, model),
            deadline,
        );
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
            let restore = search.restore.clone();
            let bytes = tokio::task::spawn_blocking(move || -> Result<Bytes> {
                let _permit = permit;
                let reply = crate::json::bounded_value(&bytes).context("Invalid search JSON")?;
                let (bytes, range) = checked_member(bytes, &reply, "output", false)?;
                ensure!(
                    reply.get("error").is_none_or(Value::is_null)
                        && reply
                            .get("encrypted_output")
                            .is_none_or(|v| v.is_null() || v.is_string())
                        && !contains_key(&reply, &keys),
                    "Invalid search reply"
                );
                let visible = reply["output"].as_str().context("Invalid search output")?;
                // Only replace the visible output literal. Keep opaque data,
                // metadata and numeric spellings byte-for-byte.
                match restore.restore_tool_text(visible)? {
                    Some(text) => encode_output(&bytes[..range.start], &text, &bytes[range.end..]),
                    None => Ok(bytes),
                }
            })
            .await??;
            status = 200;
            Ok(([(header::CONTENT_TYPE, "application/json")], bytes).into_response())
        })
        .await
        .unwrap_or_else(|_| {
            status = 504;
            Err(anyhow::anyhow!("Search timed out"))
        });
        let current = lease.current(model);
        if current && answer.is_ok() {
            lease.answered();
        }
        attempt.finish(status, current && answer.is_ok());
        run.finish(current && answer.is_ok());
        ensure!(current, lanes::Refusal::Revoked);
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

#[test]
fn masking_edits_only_sensitive_strings_on_both_sides_of_the_model() -> Result<()> {
    let raw = br#"{ "commands": {"search_query":[{"q" : "a@b.example"}]}, "v":1.00e-1, "mo\u0064el" :  "id", "extra":[ "ke\u0065p", "Bearer abcdefghijk"] }"#;
    let search = Search::parse(Bytes::from_static(raw), 6, Some(RequestMask::default()))?;
    let sent = search.parts("upstream").concat();
    assert_eq!(&sent,br#"{ "commands": {"search_query":[{"q" : "[REDACTED]"}]}, "v":1.00e-1, "mo\u0064el" :  "upstream", "extra":[ "ke\u0065p", "[REDACTED]"] }"#);
    Ok(())
}
