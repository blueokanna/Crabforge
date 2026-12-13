//! Authenticated MCP endpoints for the local server library. A server can
//! ask questions only on the owning tool call's negotiated event stream.
use super::{
    Gateway, failure, json_response,
    keys::{self, Access},
};
use crate::project_mcp::library::{self, Config};
use anyhow::{Result, ensure};
use axum_core::response::{IntoResponse, Response};
use bytes::Bytes;
use http::{Method, StatusCode, request::Parts};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::ControlFlow,
    path::Path,
    sync::Arc,
};
use tokio::time::timeout;

mod about;
mod builtin;
mod discovery;
mod elicitation;
mod events;
mod generation;
pub use generation::generation_models;
pub(super) use generation::{measured_images, video_allowed};
mod memory;
mod model;
mod search;
mod session;
mod transport;
pub(super) mod vision;
mod web;
pub(super) use model::Policy;
pub(super) const GENERATION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15 * 60);
pub(super) use session::Sessions;
pub(super) use web::{Page, bearer, echoes, validate_headers};
pub(super) use web::{SearchRoutes, alpha_search, hosted_search, search_refusal};

pub(super) async fn search_permit(gw: &Gateway) -> Result<tokio::sync::OwnedSemaphorePermit> {
    gw.mcp.searches.acquire().await
}
pub use web::search_providers;

// Library names cannot contain a colon. A pre-existing library grant must
// never start granting a built-in tool when its display name collides.
pub(super) const MEMORY: &str = "crabforge:memory";
pub(super) const VISION: &str = "crabforge:vision";
pub(super) const IMAGE: &str = "crabforge:image";
pub(super) const WEB: &str = "crabforge:web-search";
pub(super) const SMALL_FRAME: usize = 1024 * 1024;

const MAX_FRAME: usize = 2 * 1024 * 1024;
use crate::mcp_stdio::VERSIONS;

// The desktop and the serving gateway may be different processes. Consult the
// saved switch independently of the catalog loaded at gateway startup.
#[derive(nextjson::NsonDeserialize, Default)]
#[njson(default)]
struct Settings {
    mcp_router: bool,
    mcp_all_tools: bool,
    mcp_session_agents: BTreeSet<String>,
    vision: String,
    image_gen: String,
    video_gen: String,
    web_search: String,
    search_all: bool,
    searcher_then: Vec<String>,
    search_api_plan: String,
    search_first: crate::config::SearchFirst,
    search_apis: crate::config::SearchApis,
    group_picks: BTreeMap<String, String>,
    search_count: Option<u8>,
    share_lan: bool,
}

fn settings(root: &Path) -> Option<Settings> {
    saved_settings(root).filter(|state| state.mcp_router)
}

fn saved_settings(root: &Path) -> Option<Settings> {
    let bytes =
        crate::config::read_limited(&root.join("settings.json"), crate::config::MAX_CONFIG).ok()?;
    nextjson::from_slice::<Settings>(&bytes).ok()
}

// Native search requests are independent of MCP discovery.
// A gateway started with an in-memory configuration may have no settings file.
async fn tool_settings(gw: &Gateway, native: bool) -> Option<Settings> {
    let root = gw.root.clone();
    let cfg = gw.config.clone();
    tokio::task::spawn_blocking(move || {
        if !native {
            return settings(&root);
        }
        if root.join("settings.json").try_exists().ok()? {
            return saved_settings(&root);
        }
        Some(Settings {
            web_search: cfg.web_search.clone(),
            search_all: cfg.search_all,
            searcher_then: cfg.searcher_then.clone(),
            search_api_plan: cfg.search_api_plan.clone(),
            search_first: cfg.search_first,
            search_apis: cfg.search_apis.clone(),
            search_count: cfg.search_count,
            group_picks: cfg.group_picks.clone(),
            share_lan: cfg.share_lan,
            ..Default::default()
        })
    })
    .await
    .ok()
    .flatten()
}

pub(super) fn grants(root: &Path, mut entries: Vec<String>) -> Result<BTreeSet<String>> {
    if entries.is_empty() || entries == ["all"] {
        return Ok(Default::default());
    }
    if entries != ["none"] {
        ensure!(entries.len() <= 512, "too many MCP grants");
        let servers = library::gateway_servers(root, None)?;
        for entry in &mut entries {
            let (name, tool) = entry
                .split_once('/')
                .map_or((entry.as_str(), None), |(s, t)| (s, Some(t)));
            if name == WEB
                || (matches!(name, "magpie-web-search" | "crabforge-web-search")
                    && !servers.contains_key(name))
            {
                ensure!(tool.is_none_or(web::known), "unknown web search tool");
                *entry = tool.map_or_else(|| WEB.into(), |tool| format!("{WEB}/{tool}"));
                continue;
            }
            if name == IMAGE
                || (matches!(name, "magpie-image" | "crabforge-image")
                    && !servers.contains_key(name))
            {
                ensure!(
                    tool.is_none_or(generation::known),
                    "unknown generation tool"
                );
                *entry = tool.map_or_else(|| IMAGE.into(), |tool| format!("{IMAGE}/{tool}"));
                continue;
            }
            if name == VISION
                || (matches!(name, "magpie-vision" | "crabforge-vision")
                    && !servers.contains_key(name))
            {
                ensure!(
                    tool.is_none_or(|name| name == vision::TOOL),
                    "unknown vision tool"
                );
                *entry = tool.map_or_else(|| VISION.into(), |tool| format!("{VISION}/{tool}"));
                continue;
            }
            if name == MEMORY
                || (matches!(name, "magpie-memory" | "crabforge-memory")
                    && !servers.contains_key(name))
            {
                ensure!(
                    tool.is_none_or(crate::memory::mcp::known_tool),
                    "unknown memory tool"
                );
                *entry = tool.map_or_else(|| MEMORY.into(), |tool| format!("{MEMORY}/{tool}"));
                continue;
            }
            ensure!(
                !matches!(name, "none" | "all")
                    && servers.get(name).is_some_and(|s| s.grant.is_none())
                    && tool.is_none_or(library::valid_tool),
                "unknown MCP server or invalid tool"
            );
        }
    }
    Ok(entries.into_iter().collect())
}

impl Access {
    fn server(&self, name: &str) -> bool {
        self.mcp.is_empty()
            || self.mcp.contains(name)
            || self
                .mcp
                .iter()
                .any(|s| s.split_once('/').is_some_and(|(id, _)| id == name))
    }
    fn tool(&self, server: &str, tool: &str) -> bool {
        library::valid_tool(tool)
            && (self.mcp.is_empty()
                || self.mcp.contains(server)
                || self.mcp.contains(&format!("{server}/{tool}")))
    }
}

#[derive(Clone, Copy)]
pub(super) enum Route<'a> {
    Directory,
    Builtins(&'static str),
    Memory(&'static str),
    Vision(&'static str),
    Generation(&'static str),
    ImageFile(&'a str),
    Web(&'static str),
    Sessions(&'static str),
    Settings(&'static str),
    Hub(Option<&'a str>),
    Server(&'a str),
}

impl<'a> Route<'a> {
    pub(super) fn parse(path: &'a str) -> Option<Self> {
        let path = path.strip_prefix("v1/").unwrap_or(path);
        match path {
            "crabforge/mcp" => return Some(Self::Directory),
            "crabforge/mcp/builtins" => return Some(Self::Builtins("crabforge")),
            "magpie/mcp" => return Some(Self::Builtins("magpie")),
            "mcp/crabforge/memory" => return Some(Self::Memory("crabforge")),
            "mcp/magpie/memory" => return Some(Self::Memory("magpie")),
            "mcp/crabforge/vision" => return Some(Self::Vision("crabforge")),
            "mcp/magpie/vision" => return Some(Self::Vision("magpie")),
            "mcp/crabforge/image" => return Some(Self::Generation("crabforge")),
            "mcp/magpie/image" => return Some(Self::Generation("magpie")),
            "mcp/crabforge/web-search" => return Some(Self::Web("crabforge")),
            "mcp/magpie/web-search" => return Some(Self::Web("magpie")),
            "mcp/crabforge/sessions" => return Some(Self::Sessions("crabforge")),
            "mcp/magpie/sessions" => return Some(Self::Sessions("magpie")),
            "mcp/crabforge/settings" => return Some(Self::Settings("crabforge")),
            "mcp/magpie/settings" => return Some(Self::Settings("magpie")),
            _ => (),
        }
        if let Some(file) = path
            .strip_prefix("mcp/crabforge/image/files/")
            .or_else(|| path.strip_prefix("mcp/magpie/image/files/"))
        {
            return Some(Self::ImageFile(file));
        }
        let tail = path.strip_prefix("mcp/")?;
        for prefix in ["crabforge/hub", "magpie/hub"] {
            if tail == prefix {
                return Some(Self::Hub(None));
            }
            if let Some(agent) = tail.strip_prefix(prefix).and_then(|s| s.strip_prefix('/')) {
                return Some(Self::Hub(Some(agent)));
            }
        }
        Some(Self::Server(tail.strip_prefix("run/").unwrap_or(tail)))
    }
}

fn denied() -> Response {
    json_response(
        StatusCode::FORBIDDEN,
        &json!({"error":{"code":"gateway_key_no_mcp","message":"MCP access denied"}}),
    )
}

fn result(id: &Value, value: Value) -> Response {
    json_response(
        StatusCode::OK,
        &json!({"jsonrpc":"2.0","id":id,"result":value}),
    )
}

fn error(id: &Value, code: i32, message: &str) -> Response {
    json_response(
        StatusCode::OK,
        &json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}),
    )
}

fn request_key(access: &Access, parts: &Parts, id: &Value) -> [u8; 32] {
    let session = parts
        .headers
        .get("mcp-session-id")
        .map_or(&[][..], |v| v.as_bytes());
    Sha256::new()
        .chain_update(client_key(access, parts.uri.path(), session))
        .chain_update(id.to_string())
        .finalize()
        .into()
}

fn client_key(access: &Access, path: &str, session: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(access.policy_id())
        .chain_update((access.id.len() as u64).to_be_bytes())
        .chain_update(&access.id)
        .chain_update((path.len() as u64).to_be_bytes())
        .chain_update(path)
        .chain_update((session.len() as u64).to_be_bytes())
        .chain_update(session)
        .finalize()
        .into()
}

pub(super) async fn serve(
    gw: &Arc<Gateway>,
    route: Route<'_>,
    parts: &Parts,
    body: impl Future<Output = Result<Bytes>>,
    access: &Arc<Access>,
) -> Response {
    if access.mcp.contains("none")
        || matches!(route,Route::Server(name) if !access.server(name))
        || matches!(route, Route::Memory(_)) && !memory::allowed(parts, access)
        || matches!(route, Route::Vision(_)) && !vision::allowed(parts, access)
        || matches!(route, Route::Generation(_) | Route::ImageFile(_))
            && !generation::allowed(parts, access)
        || matches!(route, Route::Web(_)) && !web::allowed(parts, access)
        || matches!(route, Route::Sessions(_) | Route::Settings(_))
            && !builtin::local_owner(parts, access)
    {
        return denied();
    }
    let busy = || failure(StatusCode::TOO_MANY_REQUESTS, "MCP router busy");
    if let Route::ImageFile(path) = route {
        return generation::download(gw, parts, access, path).await;
    }
    let Ok(input_slot) = gw.mcp.capacity.inputs.try_acquire() else {
        return busy();
    };
    let subscribe = matches!(route, Route::Server(_) | Route::Hub(_))
        && parts.method == Method::GET
        && events::accepts(&parts.headers);
    let mut large_frame = None;
    let mut parsed = if subscribe {
        None
    } else if matches!(route, Route::Directory | Route::Builtins(_)) {
        if parts.method != Method::GET {
            return failure(StatusCode::METHOD_NOT_ALLOWED, "GET required");
        }
        None
    } else {
        if parts.method != Method::POST {
            return failure(StatusCode::METHOD_NOT_ALLOWED, "POST required");
        }
        let limit = match route {
            Route::Sessions(_) | Route::Web(_) | Route::Settings(_) => SMALL_FRAME,
            Route::Vision(_) | Route::Generation(_) => {
                // Keep small requests, including cancellation, available when
                // the large image upload slots are in use.
                if parts
                    .headers
                    .get(http::header::CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok()?.parse::<usize>().ok())
                    .is_none_or(|n| n > MAX_FRAME)
                {
                    let Ok(slot) = gw.mcp.capacity.images.clone().try_acquire_owned() else {
                        return busy();
                    };
                    large_frame = Some(Arc::new(slot));
                }
                vision::FRAME
            }
            _ => MAX_FRAME,
        };
        let (bytes, _permit) = match gw.read_body_limited(body, limit).await {
            Ok(v) => v,
            Err((code, message)) => return failure(code, message),
        };
        let input = if bytes.len() > 128 * 1024 {
            let held = large_frame.clone();
            tokio::task::spawn_blocking(move || {
                let _held = (held, _permit);
                crate::json::unique_object(&bytes)
            })
            .await
            .ok()
            .flatten()
        } else {
            crate::json::unique_object(&bytes)
        };
        let Some(input) = input else {
            return error(&Value::Null, -32700, "Parse error");
        };
        Some(input)
    };
    // Recheck after body upload, including cancellation notifications.
    let Some(current) = keys::authenticate_request(gw, parts).await else {
        return denied();
    };
    if current.id != access.id || current.policy_id() != access.policy_id() {
        return denied();
    }
    let network = parts.extensions.get::<crate::service::Connection>()
        == Some(&crate::service::Connection::Network);
    let mut rpc = None;
    if let Some(input) = &parsed {
        if transport::session_id(&parts.headers).is_err() {
            return error(
                input.get("id").unwrap_or(&Value::Null),
                -32602,
                "Invalid session ID",
            );
        }
        // A question already holds its call's dispatch permit. Its reply
        // must remain deliverable even when all eight calls are waiting.
        if matches!(route, Route::Hub(_) | Route::Server(_)) && input.get("method").is_none() {
            return gw
                .mcp
                .questions
                .answer(access, parts, parsed.take().unwrap());
        }
        let Some(method) = crate::mcp_stdio::request_method(input) else {
            return error(&Value::Null, -32600, "Invalid request");
        };
        let params = input.get("params").unwrap_or(&Value::Null);
        let Some(id) = input.get("id") else {
            if method == "notifications/cancelled"
                && let Some(id) = params.get("requestId")
                && crate::mcp_stdio::valid_id(id)
            {
                gw.mcp.cancel(request_key(access, parts, id));
            }
            return if method.starts_with("notifications/") {
                StatusCode::ACCEPTED.into_response()
            } else {
                error(&Value::Null, -32600, "Missing request ID")
            };
        };
        rpc = Some((method, params, id));
    }
    let Ok(slot) = gw.mcp.capacity.dispatches.clone().try_acquire_owned() else {
        return busy();
    };
    drop(input_slot);
    if let Route::Vision(brand) | Route::Generation(brand) = route {
        let Some((method, _, id)) = rpc else {
            return denied();
        };
        let (method, id) = (method.to_owned(), id.clone());
        let params = parsed
            .take()
            .and_then(|mut input| input.as_object_mut()?.remove("params"))
            .unwrap_or(Value::Null);
        if matches!(route, Route::Generation(_)) {
            return Box::pin(generation::serve(
                gw,
                parts,
                access,
                brand,
                (&method, params, &id),
                large_frame,
            ))
            .await;
        }
        return vision::serve(
            gw,
            parts,
            access,
            brand,
            (&method, params, &id),
            large_frame,
        )
        .await;
    }
    if matches!(
        route,
        Route::Memory(_)
            | Route::Sessions(_)
            | Route::Builtins(_)
            | Route::Web(_)
            | Route::Settings(_)
    ) {
        return builtin::serve(gw, parts, access, route, rpc, slot).await;
    }
    let agent = match route {
        Route::Hub(agent) => agent,
        _ => None,
    };
    let root = gw.root.clone();
    let filter = agent.map(str::to_owned);
    let (mut servers, all_tools, share_lan) = match tokio::task::spawn_blocking(move || {
        settings(&root).map(|s| {
            library::gateway_servers(&root, filter.as_deref())
                .map(|v| (v, s.mcp_all_tools, s.share_lan))
        })
    })
    .await
    {
        Ok(Some(Ok(servers))) => servers,
        Ok(None) => {
            gw.mcp.stop_all();
            return failure(StatusCode::NOT_FOUND, "MCP router disabled");
        }
        _ => return failure(StatusCode::SERVICE_UNAVAILABLE, "MCP library unavailable"),
    };
    if network && !share_lan {
        return denied();
    }
    let owner = builtin::local_owner(parts, access);
    servers.retain(|name, server| {
        (owner || server.grant.is_none())
            && access.server(name)
            && !matches!(route,Route::Server(id) if id!=name)
    });
    if gw.mcp.shutdown.is_cancelled() {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "MCP gateway stopped");
    }
    if matches!(route, Route::Server(_)) && servers.is_empty() {
        return failure(StatusCode::NOT_FOUND, "unknown MCP server");
    }
    if subscribe {
        return events::subscribe(gw, route, access, &servers, all_tools, network, owner);
    }
    let Some((method, params, id)) = rpc else {
        return json_response(StatusCode::OK, &json!(servers.keys().collect::<Vec<_>>()));
    };
    let request = Dispatch {
        gw: gw.clone(),
        access: access.clone(),
        agent: agent.map(str::to_owned),
        network,
        client: None,
        servers,
        hub: matches!(route, Route::Hub(_)),
        on_demand: !all_tools
            && matches!(route, Route::Hub(_))
            && search::on_demand(agent, parts.uri.query()),
    };
    match method {
        "ping" | "logging/setLevel" => return result(id, json!({})),
        "initialize" => gw.mcp.questions.withdraw(access, parts),
        "tools/list" | "tools/call" => (),
        _ => return error(id, -32601, "Method not found"),
    }
    let key = request_key(access, parts, id);
    if method == "tools/call"
        && events::accepts(&parts.headers)
        && let Some(client) = gw.mcp.questions.client(access, parts)
    {
        let id = id.clone();
        let params = parsed
            .take()
            .and_then(|mut data| data.as_object_mut()?.remove("params"))
            .unwrap_or(Value::Null);
        return elicitation::run(request, client, key, params, id, slot).await;
    }
    let pending = gw.mcp.begin(key);
    tokio::select! {
        biased;
        _ = gw.mcp.shutdown.cancelled() => error(id, -32800, "Gateway stopped"),
        _ = pending.cancelled() => error(id, -32800, "Request cancelled"),
        response = timeout(elicitation::CALL_WAIT, request.execute(method, params, id)) => match response {
            Ok(Ok(response)) if method == "initialize" => builtin::with_session(parts, id, response, |sid| {
                gw.mcp.questions.initialize(client_key(access, parts.uri.path(), sid.as_bytes()), params);
            }),
            Ok(Ok(response)) => response,
            Ok(Err(_)) => error(id, -32603, "MCP server unavailable or invalid response"),
            Err(_) => error(id, -32000, "MCP server timed out"),
        }
    }
}

struct Dispatch {
    gw: Arc<Gateway>,
    access: Arc<Access>,
    agent: Option<String>,
    network: bool,
    client: Option<elicitation::Client>,
    servers: BTreeMap<String, Config>,
    hub: bool,
    on_demand: bool,
}

impl Dispatch {
    async fn execute(&self, method: &str, params: &Value, id: &Value) -> Result<Response> {
        if method == "initialize" {
            let requested = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .filter(|v| VERSIONS.contains(v))
                .unwrap_or(VERSIONS[0]);
            let mut hello = json!({"protocolVersion":requested,"capabilities":{"tools":{"listChanged":true}},"serverInfo":{"name":"crabforge","version":env!("CARGO_PKG_VERSION")}});
            if self.hub {
                let summary = self.describe().await?;
                hello
                    .as_object_mut()
                    .unwrap()
                    .insert("instructions".into(), Value::String(summary));
            }
            return Ok(result(id, hello));
        }
        if method == "tools/list" {
            let (definitions, generations) = self.discover().await?;
            let tools = if self.on_demand && definitions.len() > 10 {
                let index = self.index(&definitions, generations);
                search::list(definitions, &index)
            } else {
                definitions.into_iter().map(|entry| entry.spec).collect()
            };
            return Ok(result(id, json!({"tools":tools})));
        }
        let Some(mut tool) = params.get("name").and_then(Value::as_str) else {
            return Ok(error(id, -32602, "Tool name required"));
        };
        let mut arguments = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        if !arguments.is_object() {
            return Ok(error(id, -32602, "Expected a tool arguments object"));
        }
        if self.hub && tool == "find_tools" {
            let Some(query) = search::Query::parse(&arguments) else {
                return Ok(error(id, -32602, "Invalid search query or server"));
            };
            let (tools, complete) = self.search_index().await?;
            let found = tokio::task::spawn_blocking(move || query.find(&tools, complete)).await?;
            return Ok(result(id, found));
        }
        let resolved;
        if self.hub && tool == "call_tool" {
            let Some((target, args)) = search::call(arguments) else {
                return Ok(error(
                    id,
                    -32602,
                    "Expected a tool name and an arguments object",
                ));
            };
            let (index, complete) = self.search_index().await?;
            let Some(name) = search::resolve(&index, &target, complete) else {
                return Ok(error(
                    id,
                    -32602,
                    &search::unknown(&index, &target, complete),
                ));
            };
            resolved = name;
            tool = &resolved;
            arguments = args;
        }
        let mut matches = self.servers.iter().filter_map(|(server, cfg)| {
            let short = if self.hub {
                tool.strip_prefix(server)?.strip_prefix("__")?
            } else {
                tool
            };
            (!cfg.disabled_tools.contains(short) && self.access.tool(server, short))
                .then_some((server, cfg, short))
        });
        let Some((server, cfg, short)) = matches.next() else {
            return Ok(denied());
        };
        if matches.next().is_some() {
            return Ok(error(
                id,
                -32602,
                "Ambiguous tool name, use the server endpoint",
            ));
        }
        let (reply, _) = self
            .exchange(
                server,
                cfg,
                "tools/call",
                json!({"name":short,"arguments":arguments}),
                |reply, _| Ok(ControlFlow::Break(reply)),
            )
            .await?;
        Ok(result(id, reply))
    }
}
