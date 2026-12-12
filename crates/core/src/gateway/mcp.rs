//! Authenticated, stateless MCP endpoint for the local server library. Only
//! tool operations cross the boundary. Never proxy arbitrary JSON-RPC methods.
use super::{
    Gateway, credential, failure, json_response,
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
    time::Duration,
};
use tokio::{sync::Semaphore, time::timeout};

mod about;
mod discovery;
mod events;
mod search;
mod session;
mod transport;
pub(super) use session::Sessions;

const MAX_FRAME: usize = 2 * 1024 * 1024;
const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

// The desktop and the serving gateway may be different processes. Consult the
// saved switch independently of the catalog loaded at gateway startup.
#[derive(nextjson::NsonDeserialize, Default)]
#[njson(default)]
struct Settings {
    mcp_router: bool,
    mcp_all_tools: bool,
}

fn settings(root: &Path) -> Option<Settings> {
    let bytes =
        crate::config::read_limited(&root.join("settings.json"), crate::config::MAX_CONFIG).ok()?;
    nextjson::from_slice::<Settings>(&bytes)
        .ok()
        .filter(|state| state.mcp_router)
}

pub(super) fn grants(root: &Path, entries: Vec<String>) -> Result<BTreeSet<String>> {
    if entries.is_empty() || entries == ["all"] {
        return Ok(Default::default());
    }
    if entries != ["none"] {
        ensure!(entries.len() <= 512, "too many MCP grants");
        let servers = library::gateway_servers(root, None)?;
        for entry in &entries {
            let (name, tool) = entry
                .split_once('/')
                .map_or((entry.as_str(), None), |(s, t)| (s, Some(t)));
            ensure!(
                !matches!(name, "none" | "all")
                    && servers.contains_key(name)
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
    Hub(Option<&'a str>),
    Server(&'a str),
}

impl<'a> Route<'a> {
    pub(super) fn parse(path: &'a str) -> Option<Self> {
        let path = path.strip_prefix("v1/").unwrap_or(path);
        if matches!(path, "crabforge/mcp" | "magpie/mcp") {
            return Some(Self::Directory);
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
    let path = parts.uri.path();
    Sha256::new()
        .chain_update(access.policy_id())
        .chain_update((access.id.len() as u64).to_be_bytes())
        .chain_update(&access.id)
        .chain_update((path.len() as u64).to_be_bytes())
        .chain_update(path)
        .chain_update((session.len() as u64).to_be_bytes())
        .chain_update(session)
        .chain_update(id.to_string())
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
    static INPUTS: Semaphore = Semaphore::const_new(8);
    static DISPATCHES: Semaphore = Semaphore::const_new(8);
    if access.mcp.contains("none") || matches!(route,Route::Server(name) if !access.server(name)) {
        return denied();
    }
    let busy = || failure(StatusCode::TOO_MANY_REQUESTS, "MCP router busy");
    let Ok(input_slot) = INPUTS.try_acquire() else {
        return busy();
    };
    let subscribe = !matches!(route, Route::Directory)
        && parts.method == Method::GET
        && events::accepts(&parts.headers);
    let parsed = if subscribe {
        None
    } else if matches!(route, Route::Directory) {
        if parts.method != Method::GET {
            return failure(StatusCode::METHOD_NOT_ALLOWED, "GET required");
        }
        None
    } else {
        if parts.method != Method::POST {
            return failure(StatusCode::METHOD_NOT_ALLOWED, "POST required");
        }
        let (bytes, _permit) = match gw.read_body(body).await {
            Ok(v) => v,
            Err((code, message)) => return failure(code, message),
        };
        if bytes.len() > MAX_FRAME {
            return failure(StatusCode::PAYLOAD_TOO_LARGE, "MCP message exceeds 2 MiB");
        }
        let Ok(input) = nextjson::from_slice::<Value>(&bytes) else {
            return error(&Value::Null, -32700, "Parse error");
        };
        Some(input)
    };
    // Recheck after body upload, including cancellation notifications.
    let Some(current) =
        keys::authenticate(gw, credential(&parts.headers).unwrap_or_default()).await
    else {
        return denied();
    };
    if current.id != access.id || current.policy_id() != access.policy_id() {
        return denied();
    }
    let mut rpc = None;
    if let Some(input) = &parsed {
        let Some(method) = input
            .get("method")
            .and_then(Value::as_str)
            .filter(|_| input.get("jsonrpc").and_then(Value::as_str) == Some("2.0"))
        else {
            return error(&Value::Null, -32600, "Invalid request");
        };
        let params = input.get("params").unwrap_or(&Value::Null);
        let Some(id) = input.get("id") else {
            if method == "notifications/cancelled"
                && let Some(id) = params.get("requestId")
                && (id.is_string() || id.as_number().is_some())
            {
                gw.mcp.cancel(request_key(access, parts, id));
            }
            return if method.starts_with("notifications/") {
                StatusCode::ACCEPTED.into_response()
            } else {
                error(&Value::Null, -32600, "Missing request ID")
            };
        };
        if !id.is_string() && id.as_number().is_none() {
            return error(&Value::Null, -32600, "Invalid request ID");
        }
        rpc = Some((method, params, id));
    }
    let Ok(_slot) = DISPATCHES.try_acquire() else {
        return busy();
    };
    drop(input_slot);
    let agent = match route {
        Route::Hub(agent) => agent,
        _ => None,
    };
    let root = gw.root.clone();
    let filter = agent.map(str::to_owned);
    let (mut servers, all_tools) = match tokio::task::spawn_blocking(move || {
        settings(&root).map(|s| {
            library::gateway_servers(&root, filter.as_deref()).map(|v| (v, s.mcp_all_tools))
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
    servers.retain(|name, _| access.server(name) && !matches!(route,Route::Server(id) if id!=name));
    if gw.mcp.shutdown.is_cancelled() {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "MCP gateway stopped");
    }
    if matches!(route, Route::Server(_)) && servers.is_empty() {
        return failure(StatusCode::NOT_FOUND, "unknown MCP server");
    }
    if subscribe {
        return events::subscribe(gw, route, access, &servers, all_tools);
    }
    let Some((method, params, id)) = rpc else {
        return json_response(StatusCode::OK, &json!(servers.keys().collect::<Vec<_>>()));
    };
    let request = Dispatch {
        gw,
        access,
        agent,
        servers,
        hub: matches!(route, Route::Hub(_)),
        on_demand: !all_tools
            && matches!(route, Route::Hub(_))
            && search::on_demand(agent, parts.uri.query()),
    };
    match method {
        "ping" | "logging/setLevel" => return result(id, json!({})),
        "initialize" | "tools/list" | "tools/call" => (),
        _ => return error(id, -32601, "Method not found"),
    }
    let pending = gw.mcp.begin(request_key(access, parts, id));
    tokio::select! {
        biased;
        _ = gw.mcp.shutdown.cancelled() => error(id, -32800, "Gateway stopped"),
        _ = pending.cancelled() => error(id, -32800, "Request cancelled"),
        response = timeout(Duration::from_secs(120), request.execute(method, params, id)) => match response {
            Ok(Ok(response)) => response,
            Ok(Err(_)) => error(id, -32603, "MCP server unavailable or invalid response"),
            Err(_) => error(id, -32000, "MCP server timed out"),
        }
    }
}

struct Dispatch<'a> {
    gw: &'a Gateway,
    access: &'a Arc<Access>,
    agent: Option<&'a str>,
    servers: BTreeMap<String, Config>,
    hub: bool,
    on_demand: bool,
}

impl Dispatch<'_> {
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
