//! Provisioning API. Never accept browser requests or expose the local
//! credential store. Role changes are available only through local tools.
use super::{Connection, Gateway, credential, failure, json_response, keys};
use crate::exchange::Parts;
use crate::exchange::Response;
use crate::{catalog, config};
use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use courierust::courierust_http::{Method, StatusCode};
use nextjson::{Value, json};
use std::{net::IpAddr, path::Path, sync::Arc};
use tokio::sync::Semaphore;

mod providers;
mod routing;
mod signin;
mod visibility;
pub(super) use signin::Signins;
pub(crate) use visibility::PrivateRoutes;

fn forbidden() -> Response {
    json_response(
        StatusCode::FORBIDDEN,
        &json!({"error":{"code":"gateway_key_not_admin","message":"administrative access denied"}}),
    )
}

fn local_host(authority: &str) -> bool {
    let (host, rest) = if authority.starts_with('[') {
        let Some(end) = authority.find(']') else {
            return false;
        };
        let host = &authority[1..end];
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        (host, &authority[end + 1..])
    } else {
        authority.split_at(authority.find(':').unwrap_or(authority.len()))
    };
    if !rest.is_empty()
        && !rest.strip_prefix(':').is_some_and(|port| {
            port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok()
        })
    {
        return false;
    }
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.to_canonical().is_loopback())
}

#[cfg(test)]
#[test]
fn only_direct_loopback_authorities_are_local() {
    for host in [
        "127.0.0.1:3330",
        "[::1]",
        "[::ffff:127.0.0.1]:80",
        "LOCALHOST",
    ] {
        assert!(local_host(host), "{host}");
    }
    for host in [
        "127.0.0.1:",
        "localhost:invalid",
        "[::1]:99999",
        "foreign@localhost:80",
        "localhost@example.org",
        "127.0.0.1.example.org",
        "0.0.0.0",
    ] {
        assert!(!local_host(host), "{host}");
    }
}

pub(super) fn source(parts: &Parts) -> Option<Connection> {
    if parts.headers.contains_key("origin")
        || parts
            .headers
            .iter()
            .any(|(k, _)| k.as_str().starts_with("sec-fetch-"))
    {
        return None;
    }
    let source = parts.source?;
    match source {
        Connection::Local => {
            if parts.headers.get_all("host").count() != 1 {
                return None;
            }
            let host = parts.headers.get("host")?.to_str().ok()?;
            if !local_host(host) || !parts.authority.as_deref().is_none_or(local_host) {
                return None;
            }
        }
        Connection::Network => (),
        _ => return None,
    }
    Some(source)
}

pub(super) async fn serve(
    gw: &Arc<Gateway>,
    route: &str,
    parts: &Parts,
    body: impl Future<Output = Result<Bytes>>,
) -> Response {
    static SLOTS: Semaphore = Semaphore::const_new(4);
    let Some(source) = source(parts) else {
        return forbidden();
    };
    let Some(secret) = credential(&parts.headers) else {
        return failure(StatusCode::UNAUTHORIZED, "gateway key required");
    };
    let Some(access) = keys::authenticate(gw, secret).await else {
        return failure(StatusCode::UNAUTHORIZED, "gateway key required");
    };
    let signin = route == "signin" || route.starts_with("signin/");
    if access.admin == keys::Admin::Off
        || signin && source != Connection::Local
        || source == Connection::Network
            && (access.admin != keys::Admin::Any || !gw.config.share_lan)
    {
        return forbidden();
    }
    let Ok(slot) = SLOTS.try_acquire() else {
        return failure(StatusCode::TOO_MANY_REQUESTS, "management API busy");
    };
    if parts.method == Method::GET
        && matches!(
            route,
            "gateway-keys/account-windows" | "login/usage" | "accounts"
        )
    {
        let app = gw
            .refreshed
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let response = app
            .as_ref()
            .unwrap_or(gw)
            .directory(
                route != "accounts",
                parts.uri.query().unwrap_or_default(),
                super::accounts::Audience::Admin,
            )
            .await;
        return if response.status.is_success() && !access.can_publish(gw).await {
            forbidden()
        } else {
            response
        };
    }
    let body = match parts.method {
        Method::GET => None,
        Method::POST => {
            let (bytes, _permit) = match gw.read_body(body).await {
                Ok(body) => body,
                Err((code, msg)) => return failure(code, msg),
            };
            if bytes.len() > config::MAX_CONFIG {
                return failure(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "management input exceeds 1 MiB",
                );
            }
            let Some(mut value) = crate::json::unique_object(&bytes) else {
                return failure(
                    StatusCode::BAD_REQUEST,
                    "expected an unambiguous JSON object",
                );
            };
            let fields = value.as_object_mut().expect("validated management object");
            // Normalize Magpie's key ID before checking the protected target.
            if route.starts_with("gateway-keys/")
                && route != "gateway-keys/add-key"
                && let Some(id) = fields.remove("key")
            {
                if fields.contains_key("id") {
                    return failure(StatusCode::BAD_REQUEST, "ambiguous gateway key ID");
                }
                fields.insert("id".into(), id);
            }
            Some(value)
        }
        _ => return failure(StatusCode::METHOD_NOT_ALLOWED, "expected GET or POST"),
    };
    if signin {
        return signin::serve(gw, access, route, body).await;
    }
    if route == "provider/refresh"
        && let Some(body) = body.as_ref()
    {
        return providers::refresh(gw, access, body).await;
    }
    let gw = gw.clone();
    let route = route.to_owned();
    let result = tokio::task::spawn_blocking(move || -> Result<Response> {
        let _slot = slot;
        let root = &gw.root;
        let lock = config::settings_lock(root)?;
        let target = body
            .as_ref()
            .filter(|_| route.starts_with("gateway-keys/"))
            .and_then(|b| b.get("id"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !access.check_admin_locked(root, target)? {
            return Ok(forbidden());
        }
        let mut reload = false;
        let response = match body {
            None if route == "routing-plugins" => Ok(ok(gw.routing_plugins.status(root)?)),
            None => read(root, &route),
            Some(data)
                if route.starts_with("routing-groups/")
                    || route.starts_with("provider/")
                    || route.starts_with("keys/")
                    || route.starts_with("login/") =>
            {
                let response = if let Some(action) = route.strip_prefix("routing-groups/") {
                    routing::edit(root, action, data)
                } else {
                    providers::edit(root, &route, data)
                };
                reload = response.as_ref().is_ok_and(|res| res.status.is_success());
                response
            }
            Some(data) => change(root, &route, data),
        };
        drop(lock);
        if reload {
            catalog::publish_catalog(root, &gw)?;
        }
        match response {
            Ok(response) => Ok(response),
            Err(e) if e.downcast_ref::<std::io::Error>().is_some() => Err(e),
            Err(_) => Ok(failure(
                StatusCode::BAD_REQUEST,
                "invalid management action, parameters or configuration",
            )),
        }
    })
    .await;
    match result {
        Ok(Ok(response)) => response,
        _ => failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "gateway management storage unavailable",
        ),
    }
}

fn ok(value: Value) -> Response {
    json_response(StatusCode::OK, &value)
}
fn unknown() -> Response {
    failure(StatusCode::NOT_FOUND, "unknown management route")
}

fn read(root: &Path, route: &str) -> Result<Response> {
    let cfg = config::load(root)?;
    Ok(match route {
        "gateway-keys" | "account-groups" => {
            let action = if route == "gateway-keys" {
                "list"
            } else {
                "groups"
            };
            ok(keys::manage_locked(
                root,
                action,
                "",
                "",
                Default::default(),
                None,
            )?)
        }
        "gateway-keys/mcp" => ok(keys::manage_locked(
            root,
            "mcp-servers",
            "",
            "",
            Default::default(),
            None,
        )?),
        "providers" => providers::list(&cfg),
        "gateway-keys/models" => {
            let private = keys::personal_groups(&cfg);
            let mut models = cfg
                .groups
                .keys()
                .filter(|name| !private.contains(*name))
                .map(|name| format!("group/{name}"))
                .collect::<Vec<_>>();
            for p in cfg.providers.iter().filter(|p| !p.owner_only()) {
                models.extend(
                    p.models
                        .iter()
                        .filter(|m| !p.delisted(m))
                        .map(|m| format!("{}/{m}", p.id)),
                );
            }
            ok(json!(models))
        }
        "routing-groups" => routing::list(&cfg),
        "routing-templates" => ok(json!(cfg.template_previews(true))),
        _ if route.starts_with("routing-groups/") => {
            let id = percent_encoding::percent_decode_str(&route["routing-groups/".len()..])
                .decode_utf8()?;
            let id = cfg.group_name(&id);
            let resolved = cfg.resolved_groups();
            if !resolved.members.contains_key(&id)
                || visibility::private_groups(&cfg, &resolved).contains(&id)
            {
                return Ok(unknown());
            }
            ok(cfg.group_definition(&id)?)
        }
        _ => unknown(),
    })
}

fn text<'a>(data: &'a Value, field: &str) -> Result<&'a str> {
    data.get(field)
        .and_then(Value::as_str)
        .context("expected string")
}
fn strings(data: &Value, field: &str) -> Result<Vec<String>> {
    data.get(field)
        .cloned()
        .map(nextjson::from_value)
        .transpose()
        .map_err(anyhow::Error::msg)
        .map(Option::unwrap_or_default)
}

fn change(root: &Path, route: &str, mut data: Value) -> Result<Response> {
    let read_only = || {
        data.get("readOnly")
            .and_then(Value::as_bool)
            .context("expected readOnly flag")
    };
    let action = match route {
        "gateway-keys/add-key" => {
            if data.get("readOnly").is_some() && read_only()? {
                "add-read-only"
            } else {
                "add"
            }
        }
        "gateway-keys/access-key" => "access",
        "gateway-keys/redact-key" => "redact",
        "gateway-keys/tier-key" => "tier",
        "gateway-keys/routing-key" => "routing",
        "gateway-keys/aliases-key" => "aliases",
        "gateway-keys/concurrency-key" => "concurrency",
        "gateway-keys/sessions-key" => "sessions",
        "gateway-keys/move-key" => "move",
        "gateway-keys/reset-limit-key" => "reset",
        "gateway-keys/rename-key" => "rename",
        "gateway-keys/rotate-key" => "rotate",
        "gateway-keys/models-key" => "models",
        "gateway-keys/mcp-key" => "mcp",
        "gateway-keys/accounts-key" => "accounts",
        "gateway-keys/on-key" => "on",
        "gateway-keys/off-key" => "off",
        "gateway-keys/remove-key" => "remove",
        "gateway-keys/kinds-key" => match text(&data, "kinds")? {
            "chat" => "kinds-chat",
            "all" => "kinds-all",
            _ => anyhow::bail!("invalid model kind"),
        },
        "gateway-keys/quotas-key" => {
            if data
                .get("quotas")
                .and_then(Value::as_bool)
                .context("expected quota flag")?
            {
                "quotas-on"
            } else {
                "quotas-off"
            }
        }
        "gateway-keys/limit-key" => {
            let id = text(&data, "id")?.to_owned();
            let period = text(&data, "period")?.to_owned();
            let fields = data.as_object_mut().unwrap();
            fields.remove("id");
            fields.remove("period");
            let options = nextjson::from_value(data).map_err(anyhow::Error::msg)?;
            return Ok(ok(keys::budget::edit_locked(root, &id, &period, options)?));
        }
        "account-groups/add" => "group-add",
        "account-groups/set" => "group-set",
        "account-groups/remove" => "group-remove",
        _ => return Ok(unknown()),
    };
    // Only generated credentials can be issued through HTTP. An unrecognized
    // grant field must not silently create a key with unrestricted access.
    let fields: &[&str] = match action {
        "add" | "add-read-only" => &["name", "models", "accounts", "mcp", "readOnly"],
        "access" => &["id", "readOnly"],
        "redact" => &["id", "redact"],
        "tier" => &["id", "serviceTier"],
        "routing" => &["id", "routing"],
        "aliases" => &["id", "aliases"],
        "concurrency" => &["id", "maxConcurrency"],
        "sessions" => &["id", "maxSessions"],
        "move" | "reset" => &["id", "index"],
        "mcp" => &["id", "mcp"],
        "rename" => &["id", "name"],
        "group-add" | "group-set" => &["name", "accounts"],
        "group-remove" => &["name"],
        "models" => &["id", "models"],
        "accounts" => &["id", "accounts"],
        "quotas-on" | "quotas-off" => &["id", "quotas"],
        "kinds-chat" | "kinds-all" => &["id", "kinds"],
        _ => &["id"],
    };
    ensure!(
        data.as_object()
            .unwrap()
            .keys()
            .all(|k| fields.contains(&k)),
        "unexpected field"
    );
    let id = if fields.contains(&"id") {
        text(&data, "id")?
    } else {
        ""
    };
    // Magpie's move and reset actions use zero-based indices. The shared
    // registry and CLI number keys and limits starting at one.
    let index = || {
        data.get("index")
            .map(|n| {
                crate::json::unsigned(n)
                    .and_then(|i| usize::try_from(i).ok())
                    .and_then(|i| i.checked_add(1))
                    .context("invalid index")
            })
            .transpose()
    };
    let position;
    let name = match action {
        "access" => {
            if read_only()? {
                "read-only"
            } else {
                "full"
            }
        }
        "redact" => text(&data, "redact")?,
        "tier" => text(&data, "serviceTier")?,
        "routing" => text(&data, "routing")?,
        "aliases" => {
            let aliases = data
                .get("aliases")
                .filter(|v| v.is_object())
                .context("expected aliases object")?;
            position = aliases.to_string();
            &position
        }
        "concurrency" | "sessions" => {
            position = data
                .get(fields[1])
                .and_then(crate::json::unsigned)
                .context("expected a whole number")?
                .to_string();
            &position
        }
        "move" => {
            position = index()?.context("expected a position")?.to_string();
            &position
        }
        "reset" => {
            return Ok(ok(keys::budget::edit_locked(
                root,
                id,
                "reset",
                keys::budget::Options {
                    index: index()?,
                    ..Default::default()
                },
            )?));
        }
        _ if fields.contains(&"name") => text(&data, "name")?,
        _ => "",
    };
    Ok(ok(keys::manage_locked(
        root,
        action,
        id,
        name,
        keys::Scope {
            models: strings(&data, "models")?,
            accounts: strings(&data, "accounts")?,
            mcp: strings(&data, "mcp")?,
        },
        None,
    )?))
}
