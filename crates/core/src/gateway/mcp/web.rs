//! Search and public page reading are separate grants under one MCP server.
use super::{
    Access, Gateway, Settings, WEB, builtin, denied, error, failure,
    model::{Availability, Policy, Purpose},
    request_key, result,
};
use crate::{
    gateway::{
        Route, Target, admin,
        keys::{budget, traffic},
        lanes,
        session::Caller,
    },
    service::Connection,
};
use anyhow::{Context, Result, ensure};
use axum_core::response::Response;
use http::{StatusCode, request::Parts};
use nextjson::{Value, json};
use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio::sync::OwnedSemaphorePermit;

mod alpha;
pub(in crate::gateway) use alpha::alpha_search;
mod external;
mod fetch;
mod provider;
mod query;
pub(super) use external::SearchPool;
pub(in crate::gateway) use external::{bearer, echoes, validate_headers};
pub(in crate::gateway) use fetch::Page;
pub(super) use provider::Wire;
use query::Query;

const SEARCH: &str = "web_search";
const FETCH: &str = "web_fetch";

enum Operation {
    Fetch(
        fetch::Page,
        OwnedSemaphorePermit,
        tokio_util::sync::CancellationToken,
    ),
    Search(Query, external::Search),
}

pub(super) fn known(name: &str) -> bool {
    matches!(name, SEARCH | FETCH)
}

pub(super) fn allowed(parts: &Parts, access: &Access) -> bool {
    admin::source(parts).is_some() && (access.tool(WEB, SEARCH) || access.tool(WEB, FETCH))
}

pub(super) enum Backend<'a> {
    Model(Wire, &'a str),
    External(external::Search),
}

// Capabilities belong to an immutable catalog. Access decisions must be
// repeated for every caller, even when they use the same subscription.
#[derive(Default)]
pub(in crate::gateway) struct SearchRoutes(OnceLock<Vec<OnceLock<ProviderRoutes>>>);

#[derive(Default)]
struct ProviderRoutes {
    native: Vec<SearchRoute>,
    plans: Vec<Target>,
}

impl SearchRoutes {
    fn provider(&self, gw: &Gateway, index: usize) -> &ProviderRoutes {
        let providers = self.0.get_or_init(|| {
            gw.config
                .providers
                .iter()
                .map(|_| OnceLock::new())
                .collect()
        });
        providers[index].get_or_init(|| {
            let p = &gw.config.providers[index];
            let mut routes = ProviderRoutes::default();
            let plans = external::Search::may_have_plan(p);
            for name in &p.models {
                let id = format!("{}/{name}", p.id);
                let Some(&Route::Model(target)) = gw.routes.get(&id) else {
                    continue;
                };
                if !target.protocols.text || gw.skip_in_sorted_catalog.contains(&id) {
                    continue;
                }
                if let Some(wire) = SearchRoute::PREFERENCE
                    .into_iter()
                    .find(|w| w.supports(p, name, true))
                {
                    routes.native.push(SearchRoute { id, target, wire });
                } else if plans && external::Search::supports_plan(p, name) {
                    routes.plans.push(target);
                }
            }
            routes.native.sort_by_cached_key(|r| r.rank(gw));
            routes
        })
    }
}

struct SearchRoute {
    id: String,
    target: Target,
    wire: Wire,
}

impl SearchRoute {
    const PREFERENCE: [Wire; 4] = [Wire::Messages, Wire::Responses, Wire::Chat, Wire::Gemini];

    fn protocol(&self) -> usize {
        Self::PREFERENCE
            .iter()
            .position(|wire| *wire == self.wire)
            .expect("native search route")
    }

    // Prefer a small model within a provider. Base tariffs are catalog data.
    // Actual requests still use the applicable rate at submission time.
    fn rank(&self, gw: &Gateway) -> (usize, bool, bool, u64, usize) {
        let t = self.target;
        let p = &gw.config.providers[t.provider];
        let model = &p.models[t.model];
        let id = p.original_id(model);
        let other = id.split_once('/').is_some_and(|(vendor, _)| {
            !matches!(vendor, "anthropic" | "openai" | "google" | "x-ai")
        });
        let small = id
            .split(['-', '/', '.'])
            .any(|part| matches!(part, "haiku" | "mini" | "flash" | "luna"));
        let price = gw
            .config
            .prices(p, model)
            .map_or(f64::INFINITY, |v| v.input + v.output);
        (self.protocol(), other, !small, price.to_bits(), t.model)
    }
}

/// Provider-only settings use the same native capability checks as the
/// gateway. The editor needs no live gateway, credentials or network probe.
pub fn search_providers(config: &crate::config::Config) -> Vec<String> {
    let hidden = config.unlisted_model_ids(&config.resolved_groups());
    config
        .providers
        .iter()
        .filter(|p| {
            let plans = external::Search::may_have_plan(p);
            !p.remote_gateway
                && !config.disabled_providers.contains(&p.id)
                && p.models.iter().any(|name| {
                    !p.delisted(name)
                        && !hidden.contains(&format!("{}/{name}", p.id))
                        && (SearchRoute::PREFERENCE
                            .iter()
                            .any(|wire| wire.supports(p, name, true))
                            || plans && external::Search::supports_plan(p, name))
                        && crate::gateway::NativeProtocols::catalog_model(config, p, name).text
                })
        })
        .map(|p| p.id.clone())
        .collect()
}

#[cfg(test)]
fn backend<'a>(gw: &'a Gateway, access: &Access, configured: &str) -> Option<Backend<'a>> {
    select(
        gw,
        access,
        configured,
        &gw.config.group_picks,
        &gw.config.search_apis,
    )
}

pub(super) fn select<'a>(
    gw: &'a Gateway,
    access: &Access,
    configured: &str,
    picks: &std::collections::BTreeMap<String, String>,
    services: &crate::config::SearchApis,
) -> Option<Backend<'a>> {
    if configured == "off" {
        return None;
    }
    if let Some(mut stages) = crate::config::search_plan(configured) {
        for stage in &mut stages {
            stage.retain(|s| {
                !services.get(s.wire_value()).is_some_and(|o| o.disabled) && s.available()
            });
        }
        stages.retain(|s| !s.is_empty());
        return (!stages.is_empty())
            .then_some(Backend::External(external::Search::Services(stages)));
    }
    if access.no_models() {
        return None;
    }
    let provider = crate::config::search_provider(configured);
    if provider.is_none() && !matches!(configured, "" | "auto") {
        let (id, route) = gw.resolve(configured)?;
        if let Route::Model(target) = *route
            && let Some(plan) = external::Search::plan(gw, target)
        {
            return access.allows(gw, *route).then_some(Backend::External(plan));
        }
        let mut cooling = None;
        for wire in Wire::NATIVE {
            let policy = Policy {
                configured,
                network: false,
                codex: false,
                purpose: Purpose::Web(wire),
            };
            match policy.availability(gw, access, *route, picks) {
                Availability::Ready => return Some(Backend::Model(wire, id)),
                Availability::Cooling => {
                    cooling.get_or_insert(Backend::Model(wire, id));
                }
                Availability::Unavailable => (),
            }
        }
        return cooling;
    }
    // Build capabilities only for providers in scope. Within a protocol the
    // first configured provider wins. A ready route always beats a cooling one.
    let mut ready: Option<&SearchRoute> = None;
    let mut cooling: Option<&SearchRoute> = None;
    for (index, p) in gw.config.providers.iter().enumerate() {
        if provider.is_some_and(|name| p.id != name)
            || p.remote_gateway
            || gw.config.disabled_providers.contains(&p.id)
            || !access.allowed_provider(index)
        {
            continue;
        }
        let routes = gw.search_routes.provider(gw, index);
        for route in &routes.native {
            if ready.is_some_and(|best| best.protocol() <= route.protocol()) {
                break;
            }
            if !access.allows(gw, Route::Model(route.target)) {
                continue;
            }
            if route.target.api_cooldown(gw).is_none() {
                ready = Some(route);
                break;
            }
            if cooling.is_none_or(|best| route.protocol() < best.protocol()) {
                cooling = Some(route);
            }
        }
        if provider.is_some() {
            if ready.is_none() && cooling.is_none() {
                let &target = routes
                    .plans
                    .iter()
                    .find(|&&t| access.allows(gw, Route::Model(t)))?;
                return external::Search::plan(gw, target).map(Backend::External);
            }
            break;
        }
        if ready.is_some_and(|best| best.protocol() == 0) {
            break;
        }
    }
    ready.or(cooling).map(|r| Backend::Model(r.wire, &r.id))
}

fn tools(access: &Access, count: u8) -> Value {
    let mut list = Vec::new();
    if access.tool(WEB, SEARCH) {
        list.push(json!({"name":SEARCH,"title":"Web search","description":"Search the public web and return sources. Domain restrictions apply to the returned links. Recency and image search depend on the provider.",
            "inputSchema":{"type":"object","required":["query"],"properties":{
                "query":{"type":"string","description":"What to search for"},"count":{"type":"integer","minimum":1,"maximum":20,"default":count},
                "allowed_domains":{"type":"array","items":{"type":"string"},"maxItems":20},"blocked_domains":{"type":"array","items":{"type":"string"},"maxItems":20},
                "recency_days":{"type":"integer","minimum":1,"maximum":3650},"images":{"type":"boolean"},
                "search_context_size":{"type":"string","enum":["low","medium","high"]}}},
            "annotations":{"readOnlyHint":true,"openWorldHint":true}}));
    }
    if access.tool(WEB, FETCH) {
        list.push(json!({"name":FETCH,"title":"Web fetch","description":"Read a public HTTP(S) page as text or Markdown. Continue from the returned character offset for longer pages.",
            "inputSchema":{"type":"object","required":["url"],"properties":{"url":{"type":"string"},"max_chars":{"type":"integer","default":20000,"maximum":100000},"offset":{"type":"integer","minimum":0}}},
            "annotations":{"readOnlyHint":true,"openWorldHint":true}}));
    }
    json!({"tools":list})
}

struct Admission {
    ticket: Arc<traffic::Ticket>,
    session: Option<traffic::Session>,
    _hold: Option<Arc<budget::Reservation>>,
}

// Searches through a model use forward(). A standalone API call or page read
// still waits for caller and issuer concurrency and holds their global budgets
// until completion, without inventing model token charges.
async fn admit(
    gw: &Gateway,
    caller: &Caller<'_>,
    headers: &http::HeaderMap,
    tool: &'static str,
    bytes: usize,
    target: Option<Target>,
) -> Result<Admission> {
    let provider = target.map(|t| &gw.config.providers[t.provider]);
    let session = if caller
        .access
        .tracks_sessions(provider.is_some_and(|p| p.max_sessions > 0))
    {
        traffic::named_session(caller, headers)
    } else {
        None
    };
    let ticket = gw
        .traffic
        .start(caller, tool, session)
        .map_err(|reason| match reason {
            traffic::Refusal::Full(_) => {
                anyhow::anyhow!("Active conversation limit reached (HTTP 429)")
            }
            traffic::Refusal::Revoked => anyhow::anyhow!("Gateway key unavailable"),
        })?;
    let access = &caller.access;
    let _hold = if access.named() {
        loop {
            ticket
                .wait(gw, access)
                .await
                .map_err(|_| anyhow::anyhow!("Gateway key unavailable"))?;
            let readings = budget::readings(gw, access).await;
            match budget::admit(
                &gw.key_queue,
                &gw.root,
                access,
                Some(ticket.clone()),
                readings,
                bytes,
                target.map(|t| {
                    let p = &gw.config.providers[t.provider];
                    (format!("{}/{}", p.id, p.models[t.model]), None)
                }),
            )
            .await
            .context("Gateway key budget unavailable")?
            {
                budget::Admission::Wait => continue,
                budget::Admission::Spent(_) => {
                    ticket.status(429);
                    anyhow::bail!("Gateway key budget exhausted (HTTP 429)");
                }
                budget::Admission::Allowed(hold) => break hold,
            }
        }
    } else {
        None
    };
    let policy = caller.tool_policy.as_ref().context("Missing tool policy")?;
    ensure!(policy.current(gw, access).await, "Web search unavailable");
    Ok(Admission {
        ticket,
        session,
        _hold,
    })
}

async fn standalone(
    gw: &Gateway,
    caller: &Caller<'_>,
    headers: &http::HeaderMap,
    operation: Operation,
    deadline: tokio::time::Instant,
) -> Result<String> {
    let (tool, bytes, target) = match &operation {
        Operation::Fetch(page, ..) => (FETCH, page.url.as_str().len(), None),
        Operation::Search(query, plan) => (SEARCH, query.text.len(), plan.target()),
    };
    let Admission {
        ticket,
        session,
        _hold,
    } = admit(gw, caller, headers, tool, bytes, target).await?;
    let provider = target.map(|t| &gw.config.providers[t.provider]);
    let policy = caller.tool_policy.as_ref().context("Missing tool policy")?;
    let mut scope = lanes::Scope::new(gw, &caller.access, Some(&ticket), session);
    scope.tool_policy = Some(policy);
    let route = match provider {
        Some(p) => (p.id.as_str(), SEARCH),
        None if tool == FETCH => (WEB, "direct"),
        None => (WEB, policy.configured),
    };
    let run = gw.begin_web_tool(caller, ticket, tool, route, deadline);
    let answer = match operation {
        Operation::Fetch(page, slot, cancel) => {
            let attempt = run.exchange("direct", "", false);
            let result = page.read(gw, caller, slot, cancel).await;
            attempt.finish(if result.is_ok() { 200 } else { 502 }, result.is_ok());
            result
        }
        Operation::Search(query, plan) => plan.search(gw, caller, query, scope, &run).await,
    };
    run.finish(answer.is_ok());
    answer
}

impl Backend<'_> {
    fn policy<'a>(&self, cfg: &'a Settings, parts: &Parts, codex: bool) -> Policy<'a> {
        Policy {
            configured: &cfg.web_search,
            network: admin::source(parts) == Some(Connection::Network),
            codex,
            purpose: match self {
                Self::Model(wire, _) => Purpose::Web(*wire),
                Self::External(external::Search::Services(_)) => {
                    Purpose::Services(&cfg.search_apis)
                }
                Self::External(_) => Purpose::Web(Wire::External),
            },
        }
    }

    async fn search(
        self,
        gw: &Gateway,
        caller: &Caller<'_>,
        parts: &Parts,
        query: Query,
        deadline: tokio::time::Instant,
    ) -> Result<String> {
        match self {
            Self::External(plan) => {
                standalone(
                    gw,
                    caller,
                    &parts.headers,
                    Operation::Search(query, plan),
                    deadline,
                )
                .await
            }
            Self::Model(wire, model) => wire.search(gw, caller, model, query).await,
        }
    }
}

pub(super) async fn serve(
    gw: &Gateway,
    parts: &Parts,
    access: &Arc<Access>,
    cfg: &Settings,
    brand: &str,
    (method, params, id): (&str, &Value, &Value),
    slot: OwnedSemaphorePermit,
) -> Response {
    if method.len() > 128 || id.as_str().is_some_and(|s| s.len() > 1024) {
        return error(&Value::Null, -32600, "Invalid request");
    }
    let Some(backend) = select(
        gw,
        access,
        &cfg.web_search,
        &cfg.group_picks,
        &cfg.search_apis,
    ) else {
        return failure(StatusCode::NOT_FOUND, "No web search route available");
    };
    let count = cfg.search_count.unwrap_or(6).clamp(1, 20);
    let name = match method {
        "initialize" => {
            return builtin::initialize(parts, params, id, &format!("{brand}-web-search"), |_| {});
        }
        "ping" | "logging/setLevel" => return result(id, json!({})),
        "tools/list" => return result(id, tools(access, count)),
        "tools/call" => match params.get("name").and_then(Value::as_str) {
            Some(name) if known(name) && access.tool(WEB, name) => name,
            Some(name) if known(name) => return denied(),
            _ => return error(id, -32602, "Unknown web search tool"),
        },
        _ => return error(id, -32601, "Method not found"),
    };
    let Some(args) = params.get("arguments").filter(|v| v.is_object()) else {
        return error(id, -32602, "Expected tool arguments");
    };
    let policy = backend.policy(cfg, parts, false);
    let pending = gw.mcp.begin(request_key(access, parts, id));
    let (_, client) = crate::agents::client_by_path(parts.uri.path().trim_start_matches('/'));
    let mut caller = Caller::new(client.map(|(_, name)| name), &parts.headers, access.clone());
    caller.agent.get_or_insert("mcp/web-search".into());
    caller.tool_policy = Some(policy);
    let seconds = if name == FETCH { 30 } else { 120 };
    let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
    let call = async {
        if name == FETCH {
            let page = fetch::Page::parse(args, access.masks(gw))?;
            return standalone(
                gw,
                &caller,
                &parts.headers,
                Operation::Fetch(page, slot, pending.cancellation()),
                deadline,
            )
            .await;
        }
        let query = Query::parse(args, count)?;
        backend.search(gw, &caller, parts, query, deadline).await
    };
    tokio::select! {
        biased;
        _ = gw.mcp.shutdown.cancelled() => error(id,-32800,"Gateway stopped"),
        _ = pending.cancelled() => error(id,-32800,"Request cancelled"),
        reply = tokio::time::timeout_at(deadline,call) => {
            if !policy.current(gw,access).await {return denied()}
            let (text, failed) = match reply {
                Ok(Ok(text)) => (text, false),
                Ok(Err(e)) => (e.to_string(), true),
                Err(_) => return error(id,-32000,"Web request timed out"),
            };
            result(id,json!({"content":[{"type":"text","text":text}],"isError":failed}))
        }
    }
}
