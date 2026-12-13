use super::{
    Access, Gateway, Route, VERSIONS, denied, error, failure, json_response, memory, request_key,
    result, settings,
};
use crate::exchange::Parts;
use crate::exchange::Response;
use crate::{gateway::admin, service::Connection, sessions::mcp};
use courierust::courierust_http::{HeaderValue, StatusCode};
use nextjson::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::sync::OwnedSemaphorePermit;

pub(super) fn local_owner(parts: &Parts, access: &Access) -> bool {
    access.local_owner() && admin::source(parts) == Some(Connection::Local)
}

// Separate clients sharing a gateway key can reuse JSON-RPC request IDs.
// Even stateless tools use the session header to scope cancellation.
pub(super) fn with_session(
    parts: &Parts,
    id: &Value,
    mut response: Response,
    remember: impl FnOnce(&HeaderValue),
) -> Response {
    let session = match parts.headers.get("mcp-session-id") {
        Some(sid)
            if (1..=256).contains(&sid.len())
                && sid.as_bytes().iter().all(u8::is_ascii_graphic) =>
        {
            sid.clone()
        }
        Some(_) => return error(id, -32602, "Invalid session ID"),
        None => {
            let mut bytes = [0; 16];
            if getrandom::fill(&mut bytes).is_err() {
                return error(id, -32603, "Session unavailable");
            }
            HeaderValue::from_bytes(hex::encode(bytes).as_bytes()).unwrap()
        }
    };
    remember(&session);
    response.headers.insert("mcp-session-id".into(), session);
    response
}

pub(super) fn initialize(
    parts: &Parts,
    params: &Value,
    id: &Value,
    name: &str,
    remember: impl FnOnce(&HeaderValue),
) -> Response {
    let version = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .filter(|v| VERSIONS.contains(v))
        .unwrap_or(VERSIONS[0]);
    let response = result(
        id,
        json!({"protocolVersion":version,"capabilities":{"tools":{}},
        "serverInfo":{"name":name,"version":env!("CARGO_PKG_VERSION")}}),
    );
    with_session(parts, id, response, remember)
}

pub(super) async fn serve(
    gw: &Arc<Gateway>,
    parts: &Parts,
    access: &Arc<Access>,
    route: Route<'_>,
    rpc: Option<(&str, &Value, &Value)>,
    slot: OwnedSemaphorePermit,
) -> Response {
    let root = gw.root.clone();
    let Some(cfg) = tokio::task::spawn_blocking(move || settings(&root))
        .await
        .ok()
        .flatten()
    else {
        gw.mcp.stop_all();
        return failure(StatusCode::NOT_FOUND, "MCP router disabled");
    };
    if parts.source.as_ref() == Some(&Connection::Network) && !cfg.share_lan
        || gw.mcp.shutdown.is_cancelled()
        || !access.can_publish(gw).await
    {
        return denied();
    }
    if let Route::Web(brand) = route
        && let Some(rpc) = rpc
    {
        return super::web::serve(gw, parts, access, &cfg, brand, rpc, slot).await;
    }
    if let Route::Builtins(brand) = route {
        let product = if brand == "magpie" {
            "Magpie"
        } else {
            "Crabforge"
        };
        let server = |name: &str, title: &str| json!({"name":format!("{brand}-{name}"),"title":format!("{product} {title}"),"path":format!("/mcp/{brand}/{name}")});
        let mut servers = Vec::new();
        if super::web::allowed(parts, access)
            && super::web::choices(gw, access, &cfg, None).next().is_some()
        {
            servers.push(server("web-search", "Web Search"));
        }
        if super::vision::allowed(parts, access)
            && super::vision::model(gw, access, &cfg.vision, &cfg.group_picks).is_some()
        {
            servers.push(server("vision", "Image Recognition"));
        }
        if memory::allowed(parts, access) {
            servers.push(server("memory", "Memory"));
        }
        if super::generation::available(gw, parts, access, &cfg) {
            servers.push(server("image", "Image and Video Generation"));
        }
        if !cfg.mcp_session_agents.is_empty() && local_owner(parts, access) {
            servers.push(server("sessions", "Sessions"));
        }
        if local_owner(parts, access) {
            servers.push(server("settings", "Settings"));
        }
        let body = if admin::source(parts).is_some() {
            json!({"servers":servers,"signedIn":[]})
        } else {
            json!({"servers":servers})
        };
        return json_response(StatusCode::OK, &body);
    }
    let Some((method, params, id)) = rpc else {
        return denied();
    };
    if let Route::Memory(brand) = route {
        return memory::serve(gw, parts, access, brand, (method, params, id), slot).await;
    }
    if let Route::Settings(brand) = route {
        if method == "initialize" {
            return initialize(parts, params, id, &format!("{brand}-settings"), |_| {});
        }
        if method != "tools/call" {
            return json_response(
                StatusCode::OK,
                &crate::settings_mcp::reply(&gw.root, (method, params, id), Some(gw), &|| true),
            );
        }
        let pending = gw.mcp.begin(request_key(access, parts, id));
        let cancel = pending.cancellation();
        let shutdown = gw.mcp.shutdown.clone();
        let request = id.clone();
        let params = params.clone();
        let app = gw.clone();
        let call = tokio::task::spawn_blocking(move || {
            let _slot = slot;
            let active = || !cancel.is_cancelled() && !shutdown.is_cancelled();
            let output = crate::settings_mcp::reply(
                &app.root,
                ("tools/call", &params, &request),
                Some(&app),
                &active,
            );
            (active() && settings(&app.root).is_some()).then_some(output)
        });
        return tokio::select! {
            biased;
            _ = gw.mcp.shutdown.cancelled() => error(id,-32800,"Gateway stopped"),
            _ = pending.cancelled() => error(id,-32800,"Request cancelled"),
            reply = tokio::time::timeout(Duration::from_secs(30), call) => match reply {
                Ok(Ok(Some(v))) => json_response(StatusCode::OK,&v),
                Ok(Ok(None)) => denied(),
                Err(_) => error(id,-32000,"Settings request timed out"),
                _ => error(id,-32603,"Settings unavailable"),
            }
        };
    }
    let Route::Sessions(brand) = route else {
        return denied();
    };
    let agents = cfg.mcp_session_agents;
    if agents.is_empty() {
        return failure(StatusCode::NOT_FOUND, "Sessions MCP disabled");
    }
    if method != "tools/call" {
        let reply = json_response(
            StatusCode::OK,
            &mcp::reply(
                &gw.root,
                brand,
                &agents,
                (method, params, id),
                None,
                &|| true,
            ),
        );
        return if method == "initialize" {
            with_session(parts, id, reply, |_| {})
        } else {
            reply
        };
    }
    let Ok(scan) = gw.mcp.capacity.session_scans.clone().try_acquire_owned() else {
        return failure(StatusCode::TOO_MANY_REQUESTS, "Session reader busy");
    };
    let pending = gw.mcp.begin(request_key(access, parts, id));
    let cancel = pending.cancellation();
    let shutdown = gw.mcp.shutdown.clone();
    let request = id.clone();
    let current_session =
        crate::gateway::session::Caller::new(None, &parts.headers, access.clone())
            .session
            .map(str::to_owned);
    let params = params.clone();
    let root = gw.root.clone();
    let call = tokio::task::spawn_blocking(move || {
        let _permits = (slot, scan);
        let current = || settings(&root).is_some_and(|s| s.mcp_session_agents == agents);
        let active = mcp::scan_guard(
            || !cancel.is_cancelled() && !shutdown.is_cancelled(),
            &current,
        );
        if !active() || !current() {
            return None;
        }
        let output = mcp::reply(
            &root,
            brand,
            &agents,
            ("tools/call", &params, &request),
            current_session.as_deref(),
            &active,
        );
        (active() && current()).then_some(output)
    });
    tokio::select! {
        biased;
        _ = gw.mcp.shutdown.cancelled() => error(id,-32800,"Gateway stopped"),
        _ = pending.cancelled() => error(id,-32800,"Request cancelled"),
        reply = tokio::time::timeout(Duration::from_secs(30), call) => match reply {
            Ok(Ok(Some(v))) => json_response(StatusCode::OK,&v),
            Ok(Ok(None)) => denied(),
            Err(_) => error(id,-32000,"Session request timed out"),
            _ => error(id,-32603,"Sessions unavailable"),
        }
    }
}
