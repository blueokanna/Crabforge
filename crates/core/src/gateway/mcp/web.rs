//! Search and public page reading are separate grants under one MCP server.
use super::{
    Access, Gateway, Settings, WEB, builtin, denied, error, failure,
    model::{Availability, Policy, Purpose},
    request_key, result,
};
use crate::exchange::Parts;
use crate::exchange::Response;
use crate::gateway::{
    Route, Target, accounts, admin,
    keys::{budget, traffic},
    lanes,
    session::Caller,
};
use anyhow::{Context, Result, ensure};
use courierust::courierust_http::StatusCode;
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
pub(super) use fetch::public as public_url;
mod hosted;
pub(in crate::gateway) use hosted::hosted_search;
mod provider;
mod query;
mod refusal;
mod selection;
mod wire;
pub(super) use external::SearchPool;
pub(in crate::gateway) use external::{bearer, echoes, validate_headers};
pub(in crate::gateway) use fetch::Page;
pub(super) use provider::{Selection, Wire};
use query::Query;
pub(super) use refusal::ProviderLimit;
pub(in crate::gateway) use refusal::search_refusal;
pub(super) use selection::choices;
use selection::{Turn, revoked};
pub(super) use wire::search_reply;

const SEARCH: &str = "web_search";
const FETCH: &str = "web_fetch";
const REPLY_LIMIT: usize = 2 * 1024 * 1024;

// A local limit is reportable as 429 but never authorizes automatic escalation.
#[derive(Debug)]
pub(super) struct LocalLimit;

impl std::fmt::Display for LocalLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Gateway search limit reached (HTTP 429)")
    }
}

impl std::error::Error for LocalLimit {}

enum Operation {
    Fetch(
        fetch::Page,
        OwnedSemaphorePermit,
        tokio_util::sync::CancellationToken,
    ),
    Search(Arc<Query>, external::Search),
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
                if let Some((wire, selection)) = SearchRoute::preferred(p, name) {
                    routes.native.push(SearchRoute {
                        id,
                        target,
                        wire,
                        selection,
                    });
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
    selection: Selection,
}

impl SearchRoute {
    const PREFERENCE: [Wire; 4] = [Wire::Messages, Wire::Responses, Wire::Chat, Wire::Gemini];

    // A declared Messages relay must not hide a recognized Responses API
    // for the same model. Prefer a recognized wire when both are available.
    fn preferred(p: &crate::config::Provider, name: &str) -> Option<(Wire, Selection)> {
        let mut declared = None;
        for wire in Self::PREFERENCE {
            if let Some(selection) = wire.eligibility(p, name, false) {
                if selection == Selection::Automatic {
                    return Some((wire, selection));
                }
                declared.get_or_insert((wire, selection));
            }
        }
        declared
    }

    fn priority(wire: Wire, selection: Selection) -> usize {
        if selection != Selection::Automatic {
            return Self::PREFERENCE.len();
        }
        Self::PREFERENCE
            .iter()
            .position(|candidate| *candidate == wire)
            .expect("native search route")
    }

    fn protocol(&self) -> usize {
        Self::priority(self.wire, self.selection)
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
    let mut ranked = config
        .providers
        .iter()
        .filter(|p| !p.remote_gateway && !config.disabled_providers.contains(&p.id))
        .filter_map(|p| {
            let first = SearchRoute::PREFERENCE
                .iter()
                .position(|wire| wire.configured(p))?;
            let plans = external::Search::may_have_plan(p);
            let mut best = None;
            // Use the same per-model choice as dispatch. A declared relay or
            // coding plan follows the providers eligible for automatic search.
            for name in &p.models {
                if p.delisted(name)
                    || !hidden.is_empty() && hidden.contains(&format!("{}/{name}", p.id))
                {
                    continue;
                }
                let rank = match SearchRoute::preferred(p, name) {
                    Some((wire, scope)) => SearchRoute::priority(wire, scope),
                    None if best.is_none() && plans && external::Search::supports_plan(p, name) => {
                        SearchRoute::PREFERENCE.len()
                    }
                    None => continue,
                };
                if best.is_none_or(|previous| rank < previous)
                    && crate::gateway::NativeProtocols::endpoints_for(p, name)
                        .conversational(p, name)
                {
                    best = Some(rank);
                    if rank == first {
                        break;
                    }
                }
            }
            best.map(|rank| (rank, p.id.clone()))
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, id)| id).collect()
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

fn api_plan<'a>(
    mut stages: Vec<Vec<crate::config::SearchService>>,
    services: &crate::config::SearchApis,
) -> Option<Backend<'a>> {
    for stage in &mut stages {
        stage
            .retain(|s| !services.get(s.wire_value()).is_some_and(|o| o.disabled) && s.available());
    }
    stages.retain(|s| !s.is_empty());
    (!stages.is_empty()).then_some(Backend::External(external::Search::Services(stages)))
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
    if let Some(stages) = crate::config::search_plan(configured) {
        return api_plan(stages, services);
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
                native: false,
                purpose: Purpose::Web(wire),
                scope: None,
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
    select_provider(gw, access, provider, None)
}

fn select_provider<'a>(
    gw: &'a Gateway,
    access: &Access,
    provider: Option<&str>,
    tried: Option<&std::collections::BTreeSet<usize>>,
) -> Option<Backend<'a>> {
    // Build capabilities only for providers in scope. Within a protocol the
    // first configured provider wins. A ready route always beats a cooling one.
    let mut ready: Option<&SearchRoute> = None;
    let mut cooling: Option<&SearchRoute> = None;
    for (index, p) in gw.config.providers.iter().enumerate() {
        if provider.is_some_and(|name| p.id != name)
            || tried.is_some_and(|seen| seen.contains(&index))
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
            if provider.is_none() && route.selection != Selection::Automatic {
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
    ready
        .or(if tried.is_none() { cooling } else { None })
        .map(|r| Backend::Model(r.wire, &r.id))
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
    hold: Option<Arc<budget::Reservation>>,
    bytes: usize,
}

struct Credentials {
    permit: OwnedSemaphorePermit,
    keys: zeroize::Zeroizing<Vec<String>>,
    id: String,
}

impl Admission {
    fn scope<'a>(&self, gw: &'a Gateway, caller: &'a Caller<'_>) -> lanes::Scope<'a> {
        let mut scope = lanes::Scope::new(gw, &caller.access, Some(&self.ticket), self.session);
        scope.tool_policy = caller.tool_policy.as_ref();
        scope
    }

    // Each exchange can wait behind another user or an RPM limit. Recheck
    // the original reservation and credential after every such wait.
    async fn prepare(
        &self,
        gw: &Gateway,
        caller: &Caller<'_>,
        target: Target,
        client: &lanes::Client<'_>,
    ) -> Result<Credentials> {
        let permit = super::search_permit(gw).await?;
        let p = &gw.config.providers[target.provider];
        if let Some(hold) = &self.hold {
            if let Some(limit) = hold
                .select(&caller.access, &p.id, client.model, self.bytes, || None)
                .await?
            {
                return Err(limit.into());
            }
        } else if caller.access.named() {
            budget::check_unlimited(&gw.key_queue, &gw.root, &caller.access).await?;
        }
        client.scope.revalidate().await?;
        let mut keys = zeroize::Zeroizing::new(Vec::new());
        let mut id = String::new();
        if !p.key_env.is_empty() {
            keys.push(
                crate::config::provider_key(&gw.root, &p.key_env)
                    .ok()
                    .flatten()
                    .context("Search credential unavailable")?,
            );
            crate::config::validate_provider_key(&keys[0])?;
            id = accounts::key_id(gw, &keys[0]);
            ensure!(client.lease.matches_key(&id), lanes::Refusal::Revoked);
        }
        ensure!(
            caller
                .access
                .accounts(target.provider)
                .is_none_or(|grants| grants.contains_key(&id)),
            lanes::Refusal::Revoked
        );
        Ok(Credentials { permit, keys, id })
    }
}

// Searches through a model use forward(). A standalone API call or page read
// still waits for caller and issuer concurrency and holds their global budgets
// until completion, without inventing model token charges.
async fn admit(
    gw: &Gateway,
    caller: &Caller<'_>,
    headers: &courierust::courierust_http::HeaderMap,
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
            traffic::Refusal::Revoked => lanes::Refusal::Revoked.into(),
        })?;
    let access = &caller.access;
    let hold = if access.named() {
        loop {
            ticket
                .wait(gw, access)
                .await
                .map_err(|_| lanes::Refusal::Revoked)?;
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
                budget::Admission::Spent(limit) => {
                    ticket.status(429);
                    return Err(limit.into());
                }
                budget::Admission::Allowed(hold) => break hold,
            }
        }
    } else {
        None
    };
    let policy = caller.tool_policy.as_ref().context("Missing tool policy")?;
    ensure!(policy.current(gw, access).await, lanes::Refusal::Revoked);
    Ok(Admission {
        ticket,
        session,
        hold,
        bytes,
    })
}

async fn standalone(
    gw: &Gateway,
    caller: &Caller<'_>,
    headers: &courierust::courierust_http::HeaderMap,
    operation: Operation,
    deadline: tokio::time::Instant,
) -> Result<selection::Answer> {
    let (tool, bytes, target) = match &operation {
        Operation::Fetch(page, ..) => (FETCH, page.url.as_str().len(), None),
        Operation::Search(query, plan) => (SEARCH, query.text.len(), plan.target()),
    };
    let admission = admit(gw, caller, headers, tool, bytes, target).await?;
    let provider = target.map(|t| &gw.config.providers[t.provider]);
    let policy = caller.tool_policy.as_ref().context("Missing tool policy")?;
    let route = match provider {
        Some(p) => (p.id.as_str(), SEARCH),
        None if tool == FETCH => (WEB, "direct"),
        None => (WEB, policy.configured),
    };
    let run = gw.begin_web_tool(caller, admission.ticket.clone(), tool, route, deadline);
    let answer = match operation {
        Operation::Fetch(page, slot, cancel) => {
            let attempt = run.exchange("direct", "", false);
            let result = page.read(gw, caller, slot, cancel).await;
            attempt.finish(if result.is_ok() { 200 } else { 502 }, result.is_ok());
            result.map(selection::Answer::plain)
        }
        Operation::Search(query, plan) => plan.search(gw, caller, query, &admission, &run).await,
    };
    run.finish(answer.is_ok());
    answer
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
    let mut choices = choices(gw, access, cfg, None).peekable();
    if choices.peek().is_none() {
        return failure(StatusCode::NOT_FOUND, "No web search route available");
    }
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
    let pending = gw.mcp.begin(request_key(access, parts, id));
    let (_, client) = crate::agents::client_by_path(parts.uri.path().trim_start_matches('/'));
    let mut caller = Caller::new(client.map(|(_, name)| name), &parts.headers, access.clone());
    caller.agent.get_or_insert("mcp/web-search".into());
    let seconds = if name == FETCH { 30 } else { 120 };
    let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
    let turn = Turn {
        gw,
        parts,
        cfg,
        origin: None,
        deadline,
    };
    let policy = turn.policy(&cfg.web_search, None);
    caller.tool_policy = Some(policy);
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
            .await
            .map(|answer| answer.text);
        }
        let query = Query::parse(args, count)?;
        turn.search(&caller, Arc::new(query), choices)
            .await
            .map(|answer| answer.text)
    };
    tokio::select! {
        biased;
        _ = gw.mcp.shutdown.cancelled() => error(id,-32800,"Gateway stopped"),
        _ = pending.cancelled() => error(id,-32800,"Request cancelled"),
        reply = tokio::time::timeout_at(deadline,call) => {
            if (name == FETCH || reply.is_err()) && !policy.current(gw,access).await {return denied()}
            let (text, failed) = match reply {
                Ok(Ok(text)) => (text, false),
                Ok(Err(e)) if revoked(&e) => return denied(),
                Ok(Err(e)) => (e.to_string(), true),
                Err(_) => return error(id,-32000,"Web request timed out"),
            };
            result(id,json!({"content":[{"type":"text","text":text}],"isError":failed}))
        }
    }
}
