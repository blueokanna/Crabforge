//! Shared memory is a local privilege. A named key needs a separate grant
//! even on loopback, and can never supply a path to inspect on this machine.
use super::{Access, Gateway, MEMORY, builtin, denied, error, request_key, result, settings};
use crate::{
    agents, config,
    gateway::admin,
    memory::{self, mcp},
    service::Connection,
};
use anyhow::{Context, Result, ensure};
use axum_core::response::Response;
use http::{HeaderMap, HeaderValue, header::USER_AGENT, request::Parts};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::OwnedSemaphorePermit;

pub(super) fn allowed(parts: &Parts, access: &Access) -> bool {
    access.server(MEMORY)
        && match admin::source(parts) {
            Some(Connection::Local) => !access.named() || access.memory,
            Some(Connection::Network) => access.memory,
            _ => false,
        }
}

fn agent(name: &str) -> Option<&'static str> {
    let display = agents::client_name(name)?;
    agents::CLIENTS.iter().find_map(|&(id, label)| {
        (label.eq_ignore_ascii_case(name.trim()) || label == display).then_some(id)
    })
}

struct Client {
    key: [u8; 32],
    agent: &'static str,
    seen: Instant,
}

#[derive(Default)]
pub(super) struct Clients(Mutex<VecDeque<Client>>);

impl Clients {
    pub(super) fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    fn session(
        &self,
        access: &Access,
        sid: &HeaderValue,
        initialize: Option<&Value>,
    ) -> Option<&'static str> {
        let key: [u8; 32] = Sha256::new()
            .chain_update(access.policy_id())
            .chain_update(&access.id)
            .chain_update([0])
            .chain_update(sid.as_bytes())
            .finalize()
            .into();
        let mut clients = self.0.lock().unwrap_or_else(|e| e.into_inner());
        while clients
            .front()
            .is_some_and(|c| c.seen.elapsed() > Duration::from_secs(1800))
        {
            clients.pop_front();
        }
        let previous = clients
            .iter()
            .position(|c| c.key == key)
            .and_then(|i| clients.remove(i));
        let agent = match initialize {
            Some(params) => agent(params.pointer("/clientInfo/name")?.as_str()?)?,
            None => previous?.agent,
        };
        if clients.len() == 256 {
            clients.pop_front();
        }
        clients.push_back(Client {
            key,
            agent,
            seen: Instant::now(),
        });
        Some(agent)
    }
}

fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)?
        .to_str()
        .ok()
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

fn caller(
    gw: &Gateway,
    access: &Access,
    headers: &HeaderMap,
    params: &Value,
) -> Option<&'static str> {
    [
        params
            .get("_meta")
            .and_then(|m| m.get("crabforge/client"))
            .and_then(Value::as_str),
        params
            .get("_meta")
            .and_then(|m| m.get("magpie/client"))
            .and_then(Value::as_str),
        text(headers, "x-crabforge-mcp-client"),
        text(headers, "x-magpie-mcp-client"),
        text(headers, USER_AGENT.as_str()),
    ]
    .into_iter()
    .flatten()
    .find_map(agent)
    .or_else(|| {
        gw.mcp
            .memory_clients
            .session(access, headers.get("mcp-session-id")?, None)
    })
}

fn folders(headers: &HeaderMap, params: &Value) -> Vec<PathBuf> {
    if let Some(roots) = params
        .get("_meta")
        .and_then(|m| m.get("crabforge/roots").or_else(|| m.get("magpie/roots")))
    {
        return roots
            .as_array()
            .into_iter()
            .flatten()
            .take(16)
            .filter_map(|root| {
                let url = url::Url::parse(root.as_str()?).ok()?;
                (url.scheme() == "file" && url.host_str().is_none())
                    .then(|| url.to_file_path().ok())?
            })
            .collect();
    }
    text(headers, "x-crabforge-cwd")
        .or_else(|| text(headers, "x-magpie-cwd"))
        .map(PathBuf::from)
        .into_iter()
        .collect()
}

fn project(
    access: &Access,
    dirs: &[PathBuf],
    hint: Option<&str>,
    explicit: Option<&str>,
) -> Result<Option<String>> {
    let explicit = explicit.map(str::trim).filter(|s| !s.is_empty());
    if !access.named() {
        let mut dirs = dirs.iter().filter(|p| p.is_absolute());
        if let Some(name) = explicit {
            let path = Path::new(name);
            if path.is_absolute() {
                return Ok(Some(memory::project_key(path)?));
            }
            if !name.starts_with("dir:")
                && let Some(key) = dirs.find_map(|d| memory::project_key(&d.join(path)).ok())
            {
                return Ok(Some(key));
            }
        } else if let Some(key) = dirs.find_map(|d| memory::project_key(d).ok()) {
            return Ok(Some(key));
        }
    }
    let Some(key) = explicit.or(hint) else {
        return Ok(None);
    };
    ensure!(
        key.len() <= 512 && !key.chars().any(char::is_control),
        "invalid project key"
    );
    if let Some(path) = key.strip_prefix("dir:") {
        ensure!(!path.is_empty(), "missing project path");
        if access.named() {
            let prefix = format!("dir:remote:{}:", access.id);
            return Ok(Some(if key.starts_with(&prefix) {
                key.into()
            } else {
                format!("{prefix}{path}")
            }));
        }
    } else {
        ensure!(
            !key.contains(['\\', '@', '?', '#'])
                && key.contains('/')
                && key.split('/').all(|s| !matches!(s, "" | "." | "..")),
            "expected repository key"
        );
    }
    Ok(Some(key.into()))
}

fn tools(access: &Access) -> Value {
    let mut tools = mcp::tools(Some(if access.named() {
        "Project key from memory_context"
    } else {
        "Project folder or repository key"
    }));
    tools.retain(|tool| access.tool(MEMORY, tool["name"].as_str().unwrap()));
    json!({"tools":tools})
}

pub(super) async fn serve(
    gw: &Arc<Gateway>,
    parts: &Parts,
    access: &Arc<Access>,
    brand: &'static str,
    (method, params, id): (&str, &Value, &Value),
    slot: OwnedSemaphorePermit,
) -> Response {
    let network = parts.extensions.get::<Connection>() == Some(&Connection::Network);
    let enabled = move |root: &Path| settings(root).is_some_and(|s| !network || s.share_lan);
    let name = format!("{brand}-memory");
    match method {
        "initialize" => {
            return builtin::initialize(parts, params, id, &name, |session| {
                gw.mcp.memory_clients.session(access, session, Some(params));
            });
        }
        "ping" | "logging/setLevel" => return result(id, json!({})),
        "tools/list" => return result(id, tools(access)),
        "tools/call" => (),
        _ => return error(id, -32601, "Method not found"),
    }
    let Some(tool) = params
        .get("name")
        .and_then(Value::as_str)
        .filter(|t| mcp::known_tool(t))
    else {
        return error(id, -32602, "Unknown memory tool");
    };
    if !access.tool(MEMORY, tool) {
        return denied();
    }
    let mut args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let Some(fields) = args.as_object_mut() else {
        return error(id, -32602, "Expected tool arguments");
    };
    let explicit = fields.remove("project");
    if explicit
        .as_ref()
        .is_some_and(|v| !v.is_string() || tool == "memory_forget")
    {
        return error(id, -32602, "Invalid project");
    }
    let hint = text(&parts.headers, "x-crabforge-memory-project-key")
        .or_else(|| text(&parts.headers, "x-magpie-memory-project-key"))
        .map(str::to_owned);
    let dirs = if access.named() {
        Vec::new()
    } else {
        folders(&parts.headers, params)
    };
    let agent = caller(gw, access, &parts.headers, params);
    let pending = gw.mcp.begin(request_key(access, parts, id));
    let cancel = pending.cancellation();
    let shutdown = gw.mcp.shutdown.clone();
    let access = access.clone();
    let tool = tool.to_owned();
    let root = gw.root.clone();
    let call = tokio::task::spawn_blocking(move || -> Result<Option<Value>> {
        let _slot = slot;
        let active = || !cancel.is_cancelled() && !shutdown.is_cancelled();
        let live = || active() && enabled(&root) && access.current(&root).unwrap_or(false);
        if !live() {
            return Ok(None);
        }
        let Ok(key) = project(
            &access,
            &dirs,
            hint.as_deref(),
            explicit.as_ref().and_then(Value::as_str),
        ) else {
            return Ok(Some(tool_error("Invalid or unavailable project")));
        };
        let server = mcp::Server::new(&root, agent, key.as_deref())?.while_active(&active);
        let output = server.call(&tool, Some(args), || {
            let lock = config::settings_lock_while(&root, Some(&active))?;
            ensure!(live(), "MCP authorization changed");
            Ok(lock)
        });
        if !live() {
            return Ok(None);
        }
        let mut value = match output {
            Ok(v) => v,
            Err(_) => {
                return Ok(Some(tool_error(
                    "Check the arguments, active scope and memory ID",
                )));
            }
        };
        if tool == "memory_context" {
            let fields = value.as_object_mut().context("invalid memory context")?;
            fields.insert(
                "server".into(),
                json!({"name":name,"version":env!("CARGO_PKG_VERSION")}),
            );
            fields.insert("agent".into(), json!(agent.map(|id| json!({"id":id}))));
            fields.insert(
                "project".into(),
                json!(key.map(|k| json!({"key":k,"scope":format!("project:{k}")}))),
            );
        }
        Ok(Some(
            json!({"content":[{"type":"text","text":value.to_string()}],"structuredContent":value}),
        ))
    });
    tokio::select! {
        biased;
        _ = gw.mcp.shutdown.cancelled() => error(id,-32800,"Gateway stopped"),
        _ = pending.cancelled() => error(id,-32800,"Request cancelled"),
        reply = tokio::time::timeout(Duration::from_secs(30), call) => match reply {
            Ok(Ok(Ok(Some(v)))) => result(id,v),
            Ok(Ok(Ok(None))) => denied(),
            Err(_) => error(id,-32000,"Memory request timed out"),
            _ => error(id,-32603,"Memory unavailable"),
        }
    }
}

fn tool_error(message: &str) -> Value {
    json!({"isError":true,"content":[{"type":"text","text":message}]})
}
