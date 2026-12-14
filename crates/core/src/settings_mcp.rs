//! Local settings tools shared by stdio and the loopback owner endpoint.
//! Build replies from allowlisted fields. Native errors can contain file
//! contents, paths or credentials and must never become tool results.
use crate::{
    client_setup,
    config::{self, Config},
    gateway,
    mcp_stdio::{self, rpc_error},
};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use std::{
    io::{BufRead, Write},
    path::Path,
};

mod fields;

pub fn serve(root: &Path, input: impl BufRead, output: impl Write) -> Result<()> {
    mcp_stdio::serve(input, output, |input| {
        let Some(method) = mcp_stdio::request_method(input) else {
            return Some(rpc_error(&Value::Null, -32600, "Invalid request"));
        };
        let Some(id) = input.get("id") else {
            return (!method.starts_with("notifications/"))
                .then(|| rpc_error(&Value::Null, -32600, "Missing request ID"));
        };
        let params = input.get("params").unwrap_or(&Value::Null);
        Some(reply(root, (method, params, id), None, &|| true))
    })
}

fn tools() -> Value {
    let tool = |name, description, properties: Value, required: &[&str]| {
        let read = !matches!(name, "set_setting" | "set_agent_model");
        json!({"name":name,"description":description,
            "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
            "annotations":{"readOnlyHint":read,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}})
    };
    let text = json!({"type":"string"});
    json!({"tools":[
        tool("get_config", "List configured providers, groups and supported local client model fields. Excludes credentials and sign-in details.",json!({}), &[]),
        tool("list_models", "List conversational models and groups matching every query word, their context, image input and effort levels.",json!({"query":text,"limit":{"type":"integer","minimum":1,"maximum":500,"default":100}}),&[]),
        tool("list_settings", "Show supported settings, defaults and which ones can be edited. Filter by part of a key.",json!({"query":text}),&[]),
        tool("set_setting", "Change one writable setting only when requested by the user. Pass null to reset it.",json!({"key":text,"value":{}}),&["key","value"]),
        tool("set_agent_model", "When requested by the user, select a listed model or effort in a connected client. Use get_config for fields. For agy, subagent selects a live gateway route for built-in Gemini requests. An empty value clears it. Restart the client if restart is true.",json!({"agent":text,"field":text,"value":text}),&["agent","value"])
    ]})
}

pub(crate) fn reply(
    root: &Path,
    (method, params, id): (&str, &Value, &Value),
    http: Option<&gateway::Gateway>,
    active: &dyn Fn() -> bool,
) -> Value {
    let result = match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .filter(|v| mcp_stdio::VERSIONS.contains(v))
                .unwrap_or(mcp_stdio::VERSIONS[0]);
            json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"crabforge-settings","version":crate::VERSION}})
        }
        "ping" => json!({}),
        "tools/list" => tools(),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let (allowed, failure): (&[&str], _) = match name {
                "get_config" => (&[], "Configuration unavailable or too large"),
                "list_models" => (
                    &["query", "limit"],
                    "Invalid model query or catalog unavailable",
                ),
                "list_settings" => (&["query"], "Invalid settings query or settings unavailable"),
                "set_setting" => (
                    &["key", "value"],
                    "Setting unavailable, read-only or invalid. Check list_settings for supported values.",
                ),
                "set_agent_model" => (
                    &["agent", "field", "value"],
                    "Check the connected client, its gateway address and its available model or effort choices.",
                ),
                _ => return rpc_error(id, -32602, "Unknown tool"),
            };
            let empty = json!({});
            let args = params.get("arguments").unwrap_or(&empty);
            if !args
                .as_object()
                .is_some_and(|m| m.keys().all(|key| allowed.contains(&key)))
            {
                return rpc_error(id, -32602, "Invalid tool arguments");
            }
            let output = call(root, name, args, http, active).ok().filter(|v| {
                crate::json::encoded_len(v).is_ok_and(|bytes| bytes <= config::MAX_CONFIG)
            });
            let failed = output.is_none();
            let text = output.map_or_else(|| failure.to_owned(), |v| v.to_string());
            json!({"isError":failed,"content":[{"type":"text","text":text}]})
        }
        _ => return rpc_error(id, -32601, "Method not found"),
    };
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

fn call(
    root: &Path,
    name: &str,
    args: &Value,
    http: Option<&gateway::Gateway>,
    active: &dyn Fn() -> bool,
) -> Result<Value> {
    let text = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .context("expected string")
    };
    let optional = |key, fallback| {
        if args.get(key).is_some() {
            text(key)
        } else {
            Ok(fallback)
        }
    };
    let query = optional("query", "")?;
    ensure!(
        query.len() <= 1024 && active(),
        "invalid query or cancelled"
    );
    // Take the native lock first. A waiting writer must not block revocation
    // of the HTTP router. Reload its switch under the settings lock.
    let _native = (name == "set_agent_model")
        .then(|| crate::native_settings::lock_while(root, Some(active)))
        .transpose()?;
    let _settings = matches!(name, "set_setting" | "set_agent_model")
        .then(|| config::settings_lock_while(root, Some(active)))
        .transpose()?;
    let cfg = config::load(root)?;
    ensure!(
        (http.is_none() || cfg.mcp_router) && active(),
        "unavailable"
    );
    match name {
        "list_settings" => Ok(fields::list(&cfg, query)),
        "set_setting" => {
            let key = text("key")?;
            let mut result = fields::set(
                root,
                cfg,
                key,
                args.get("value").context("missing value")?,
                active,
            )?;
            drop(_settings);
            // Vision and web search read the saved settings per request.
            // Routing defaults are part of the serving catalog snapshot.
            let restart = matches!(key, "groupFirstToken" | "groupPatience" | "classifyTimeout")
                && match http {
                    Some(app) => fields::publish(root, app, key).is_err(),
                    None => result.get("changed").and_then(Value::as_bool) == Some(true),
                };
            result
                .as_object_mut()
                .unwrap()
                .insert("restart".into(), json!(restart));
            Ok(result)
        }
        "list_models" => {
            let limit = match args.get("limit") {
                None | Some(Value::Null) => 100,
                Some(Value::String(n)) => n.parse::<u64>()?,
                Some(value) => crate::json::unsigned(value).context("invalid limit")?,
            };
            models(
                &cfg,
                query,
                active,
                if limit == 0 {
                    100
                } else {
                    limit.min(500) as usize
                },
            )
        }
        "get_config" => overview(root, &cfg, active),
        "set_agent_model" => {
            let field = optional("field", "model")?;
            let result = client_setup::picker::set(
                root,
                &cfg,
                text("agent")?,
                field,
                text("value")?,
                active,
            )?;
            drop(_settings);
            drop(_native);
            if field == "subagent"
                && let Some(app) = http
            {
                crate::catalog::publish_catalog(root, app)?;
            }
            Ok(result)
        }
        _ => anyhow::bail!("unknown tool"),
    }
}

fn models(cfg: &Config, query: &str, active: &dyn Fn() -> bool, limit: usize) -> Result<Value> {
    let groups = cfg.resolved_groups();
    let catalog = gateway::native_protocols(cfg, &groups)?;
    let query = query.to_lowercase();
    let words = query.split_whitespace().collect::<Vec<_>>();
    let mut entries = Vec::new();
    let mut more = 0;
    let mut remaining = config::MAX_CONFIG;
    for id in client_setup::choices(cfg, &groups, &catalog) {
        ensure!(active(), "cancelled");
        let group = groups.group_reference(cfg, &id);
        let name = group
            .as_deref()
            .and_then(|s| s.strip_prefix("group/"))
            .and_then(|s| cfg.group_labels.get(s))
            .unwrap_or(&id);
        if !words.is_empty() {
            let hay = format!("{id} {name}").to_lowercase();
            if !words.iter().all(|word| hay.contains(word)) {
                continue;
            }
        }
        if entries.len() >= limit {
            more += 1;
            continue;
        }
        let info = &catalog[&id];
        let efforts = info.effort_levels().collect::<Vec<_>>();
        let entry = json!({"id":id,"name":name,"efforts":efforts,"context":info.context_window(),"images":info.images,"group":group.is_some()});
        remaining = remaining
            .checked_sub(crate::json::encoded_len(&entry).map_err(anyhow::Error::msg)?)
            .context("catalog too large")?;
        entries.push(entry);
    }
    Ok(json!({"models":entries,"more":more}))
}

fn overview(root: &Path, cfg: &Config, active: &dyn Fn() -> bool) -> Result<Value> {
    let groups = cfg.resolved_groups();
    let mut remaining = config::MAX_CONFIG;
    let mut rows = Vec::new();
    for name in groups.ordered_names(&cfg.group_display_order) {
        ensure!(active(), "cancelled");
        let id = format!("group/{name}");
        let members = groups.display_members(cfg, name);
        remaining = remaining
            .checked_sub(crate::json::encoded_len(members).map_err(anyhow::Error::msg)?)
            .context("too many members")?;
        rows.push(json!({"id":groups.public_refs.get(&id).unwrap_or(&id),"name":cfg.group_labels.get(name).unwrap_or(name),
            "members":members,"off":cfg.disabled_groups.contains(name),"routing":cfg.group_strategy(name),"rules":cfg.group_rules.get(name).map_or(0,Vec::len)}));
    }
    let mut providers = Vec::new();
    for p in &cfg.providers {
        ensure!(active(), "cancelled");
        let subscription =
            p.subscription().is_some() || p.web_site.is_some() || p.subscription_plugin.is_some();
        let accounts = match &p.subscription_plugin {
            Some(plugin) => crate::subscription_plugins::account_revisions(root, plugin)
                .ok()
                .map(|v| v.len()),
            None => Some(usize::from(subscription || !p.key_env.is_empty())),
        };
        let kind = if subscription {
            "subscription"
        } else if p.offline_gguf.is_some() {
            "offline"
        } else {
            "custom"
        };
        providers.push(json!({"id":p.id,"name":p.id,"kind":kind,"accounts":accounts,"models":p.models.iter().filter(|id| !p.delisted(id)).count(),"off":cfg.disabled_providers.contains(&p.id),"fallback":p.fallback}));
    }
    let agents = client_setup::picker::agents(root, cfg, &groups, active)?;
    Ok(json!({"agents":agents,"providers":providers,"groups":rows}))
}
