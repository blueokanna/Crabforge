//! Management callers can supply a new credential, but cannot select an
//! environment variable, local executable, token file or browser profile.
use super::{
    Gateway, Response, StatusCode, catalog, config, failure, forbidden, keys::Access, ok, strings,
    text, unknown, visibility,
};
use crate::subscription_plugins::{self, AccountChanges};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use std::{path::Path, sync::Arc};

pub(super) fn list(cfg: &config::Config) -> Response {
    let resolved = cfg.resolved_groups();
    let private = visibility::PrivateRoutes::new(cfg, &resolved);
    let rows=cfg.providers.iter().filter(|p| !p.owner_only()).map(|p|json!({
        "id":p.id,"on":!cfg.disabled_providers.contains(&p.id),"models":p.models,"hasKey":!p.key_env.is_empty(),
        "fallback":p.fallback.iter().filter(|id| !private.contains(id)).collect::<Vec<_>>(),"patience":p.patience,"no_stand_in":p.no_stand_in,"native_fetch":p.native_fetch,"searches":p.searches,
        "price_rate":p.price_rate,"rate_windows":p.rate_windows,
        "max_concurrency":p.max_concurrency,"account_concurrency":p.account_concurrency,
        "max_accounts":p.max_accounts,"max_sessions":p.max_sessions,"max_rpm":p.max_rpm,
        "queue_limit":p.queue_limit,"queue_wait":p.queue_wait,
        "contexts":p.contexts,"outputs":p.outputs,"upstream_names":p.upstream_names,"model_ids":p.model_ids,"model_apis":p.model_apis,"fast_offered":p.fast_offered,
        "model_tiers":cfg.model_tiers.iter().filter_map(|(id,t)| id.split_once('/').filter(|(pid,_)| *pid == p.id).map(|(_,m)|(m,t))).collect::<std::collections::BTreeMap<_,_>>(),
        "subscription":p.subscription().is_some()||p.subscription_plugin.is_some(),
        "browser":p.web_site.is_some(),"offline":p.offline_gguf.is_some(),"remote":p.remote_gateway
    })).collect();
    ok(Value::Array(rows))
}

fn api(p: &config::Provider) -> bool {
    p.subscription().is_none()
        && p.subscription_plugin.is_none()
        && p.web_site.is_none()
        && p.offline_gguf.is_none()
        && p.endpoints.vertex.is_none()
}

fn fields(body: &Value, allowed: &[&str]) -> Result<()> {
    ensure!(
        body.as_object()
            .context("expected provider object")?
            .keys()
            .all(|k| k == "id" || allowed.contains(&k)),
        "unknown provider setting"
    );
    Ok(())
}

pub(super) async fn refresh(gw: &Arc<Gateway>, access: Arc<Access>, body: &Value) -> Response {
    let invalid = || failure(StatusCode::BAD_REQUEST, "expected an HTTP provider ID");
    let unavailable = || {
        failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "gateway management storage unavailable",
        )
    };
    let Ok(id) = fields(body, &[])
        .and_then(|()| text(body, "id"))
        .map(str::to_owned)
    else {
        return invalid();
    };
    let root = gw.root.clone();
    let authorization = access.clone();
    let prepared = tokio::task::spawn_blocking(move || -> Result<_> {
        let _lock = config::settings_lock(&root)?;
        if !authorization.check_admin_locked(&root, "")? {
            return Ok(Err(forbidden()));
        }
        Ok(config::load(&root)?
            .providers
            .into_iter()
            .find(|p| p.id == id && api(p))
            .ok_or_else(invalid))
    })
    .await;
    let provider = match prepared {
        Ok(Ok(Ok(provider))) => provider,
        Ok(Ok(Err(response))) => return response,
        _ => return unavailable(),
    };
    let Ok(fetched) =
        catalog::read_directory(&gw.root, &provider, &crate::webchat::Browsers::default()).await
    else {
        return failure(
            StatusCode::BAD_GATEWAY,
            "provider model directory unavailable",
        );
    };
    let gw = gw.clone();
    match tokio::task::spawn_blocking(move || -> Result<Response> {
        let lock = config::settings_lock(&gw.root)?;
        if !access.check_admin_locked(&gw.root, "")? {
            return Ok(forbidden());
        }
        let report = match catalog::write_directory_locked(&gw.root, &provider, fetched) {
            Ok(report) => report,
            Err(error) if error.is::<std::io::Error>() => return Err(error),
            Err(_) => {
                return Ok(failure(
                    StatusCode::CONFLICT,
                    "provider changed or directory is invalid",
                ));
            }
        };
        drop(lock);
        catalog::publish_catalog(&gw.root, &gw)?;
        Ok(ok(nextjson::to_value(&report).map_err(anyhow::Error::msg)?))
    })
    .await
    {
        Ok(Ok(response)) => response,
        _ => unavailable(),
    }
}

fn account(root: &Path, p: &config::Provider, route: &str, data: &Value) -> Result<Response> {
    let plugin = p
        .subscription_plugin
        .as_deref()
        .context("not a subscription plugin")?;
    let id = text(data, "account")?;
    let mut changes = AccountChanges::default();
    match route {
        "login/on" | "login/off" => {
            fields(data, &["account"])?;
            changes.enabled = Some(route == "login/on");
        }
        "provider/usefirst" => {
            fields(data, &["account"])?;
            changes.first = true;
        }
        "provider/accountcap" => {
            fields(data, &["account", "percent"])?;
            changes.max_used_percent = Some(
                nextjson::from_value(data.get("percent").context("missing cap")?.clone())
                    .map_err(anyhow::Error::msg)?,
            );
        }
        "provider/windowcap" => {
            fields(data, &["account", "percent", "window"])?;
            let percent = nextjson::from_value(data.get("percent").context("missing cap")?.clone())
                .map_err(anyhow::Error::msg)?;
            changes.window_caps = Some([(text(data, "window")?.to_owned(), percent)].into());
        }
        "provider/affinity" => {
            fields(data, &["account", "policy"])?;
            changes.session_policy = Some(text(data, "policy")?.into());
        }
        "provider/route" => {
            fields(data, &["account", "routing"])?;
            changes.routing = Some(text(data, "routing")?.into());
        }
        "login/configure" => {
            fields(data, &["account", "changes"])?;
            changes = nextjson::from_value(data.get("changes").context("missing changes")?.clone())
                .map_err(anyhow::Error::msg)?;
        }
        _ => return Ok(unknown()),
    }
    subscription_plugins::update_account_locked(root, plugin, id, changes)?;
    Ok(ok(json!({"id":p.id,"account":id})))
}

pub(super) fn edit(root: &Path, route: &str, data: Value) -> Result<Response> {
    let current = config::load(root)?;
    let mut cfg = current.clone();
    if route == "provider/arrange" {
        fields(&data, &["ids"])?;
        let ids = strings(&data, "ids")?;
        ensure!(!ids.is_empty(), "invalid provider order");
        visibility::arrange(&mut cfg.providers, &ids, |p| {
            (!p.owner_only()).then_some(p.id.as_str())
        })?;
    } else {
        let supported = matches!(
            route,
            "provider/save"
                | "provider/delete"
                | "provider/name"
                | "provider/model-id"
                | "provider/model-api"
                | "provider/model-tier"
                | "provider/model-fast-offered"
                | "provider/on"
                | "provider/off"
                | "provider/efforts"
                | "provider/models"
                | "provider/list"
                | "provider/route"
                | "provider/affinity"
                | "provider/accountcap"
                | "provider/concurrency"
                | "provider/account-concurrency"
                | "provider/at-once"
                | "provider/sessions"
                | "provider/queue"
                | "provider/rpm"
                | "provider/windowcap"
                | "provider/usefirst"
                | "login/on"
                | "login/off"
                | "login/configure"
                | "keys/set"
                | "keys/remove"
        );
        if !supported {
            return Ok(unknown());
        }
        let id = text(&data, "id")?;
        let index = cfg.providers.iter().position(|p| p.id == id);
        if route == "provider/save" && index.is_none() {
            ensure!(
                !cfg.former_providers.contains_key(id)
                    && !matches!(id, "auto" | "crabforge" | "group"),
                "reserved provider"
            );
            cfg.providers.push(
                nextjson::from_value(json!({"id":id,"models":[]})).map_err(anyhow::Error::msg)?,
            );
        }
        let index = index
            .or_else(|| (route == "provider/save").then(|| cfg.providers.len() - 1))
            .context("provider not found")?;
        let p = &mut cfg.providers[index];
        ensure!(!p.owner_only(), "provider not found");
        if data.get("fallback").is_some() {
            let resolved = current.resolved_groups();
            let private = visibility::PrivateRoutes::new(&current, &resolved);
            let requested = strings(&data, "fallback")?;
            ensure!(
                p.fallback
                    .iter()
                    .chain(&requested)
                    .all(|id| !private.contains(id)),
                "unavailable fallback"
            );
        }
        match route {
            "provider/save" => {
                fields(
                    &data,
                    &[
                        "models",
                        "endpoints",
                        "key",
                        "fallback",
                        "patience",
                        "no_stand_in",
                        "native_fetch",
                        "searches",
                        "refresh_every",
                        "auto_include",
                        "contexts",
                        "outputs",
                        "upstream_names",
                        "price_rate",
                        "rate_windows",
                        "max_concurrency",
                        "account_concurrency",
                        "max_accounts",
                        "max_sessions",
                        "max_rpm",
                        "queue_limit",
                        "queue_wait",
                        "catalog",
                    ],
                )?;
                ensure!(api(p), "expected an HTTP provider");
                let mut value = nextjson::to_value(&*p).map_err(anyhow::Error::msg)?;
                for (field, setting) in data.as_object().unwrap().iter() {
                    if field != "key" {
                        value
                            .as_object_mut()
                            .unwrap()
                            .insert(field.to_owned(), setting.clone());
                    }
                }
                let mut replacement: config::Provider =
                    nextjson::from_value(value).map_err(anyhow::Error::msg)?;
                replacement.reconcile_endpoints(p);
                if data.get("models").is_some() && data.get("upstream_names").is_none() {
                    replacement.retain_upstream_names();
                }
                ensure!(api(&replacement), "expected an HTTP provider");
                ensure!(
                    p.key_env.is_empty()
                        || p.endpoints == replacement.endpoints
                        || data.get("key").is_some(),
                    "changing a credential destination requires a new key"
                );
                *p = replacement;
            }
            "keys/set" => {
                fields(&data, &["key"])?;
                ensure!(api(p) && data.get("key").is_some(), "expected provider key");
            }
            "keys/remove" => {
                fields(&data, &[])?;
                ensure!(api(p), "expected HTTP provider");
                p.key_env.clear();
                p.account_concurrency.clear();
            }
            "provider/concurrency" | "provider/at-once" | "provider/sessions" | "provider/rpm" => {
                fields(&data, &["limit"])?;
                let limit: Option<u16> =
                    nextjson::from_value(data.get("limit").context("missing limit")?.clone())
                        .map_err(anyhow::Error::msg)?;
                match route {
                    "provider/concurrency" => p.max_concurrency = limit,
                    "provider/at-once" => p.max_accounts = limit,
                    "provider/sessions" => {
                        p.max_sessions = limit.context("expected numeric session limit")?
                    }
                    _ => p.max_rpm = limit.context("expected numeric RPM limit")?,
                }
            }
            "provider/queue" => {
                fields(&data, &["limit", "wait"])?;
                p.queue_limit =
                    nextjson::from_value(data.get("limit").context("missing queue limit")?.clone())
                        .map_err(anyhow::Error::msg)?;
                if let Some(wait) = data.get("wait") {
                    p.queue_wait =
                        nextjson::from_value(wait.clone()).map_err(anyhow::Error::msg)?;
                }
            }
            "provider/account-concurrency" => {
                fields(&data, &["account", "limit"])?;
                let account = text(&data, "account")?;
                let limit: Option<u16> =
                    nextjson::from_value(data.get("limit").context("missing limit")?.clone())
                        .map_err(anyhow::Error::msg)?;
                if let Some(limit) = limit {
                    ensure!(
                        super::super::provider_accounts(root, p)?
                            .iter()
                            .any(|id| id == account),
                        "unknown account"
                    );
                    p.account_concurrency.insert(account.into(), limit);
                } else {
                    p.account_concurrency.remove(account);
                }
            }
            "provider/delete" => {
                fields(&data, &[])?;
                cfg.providers.remove(index);
                cfg.former_providers.retain(|_, target| target != id);
                cfg.disabled_providers.remove(id);
            }
            "provider/name" => {
                fields(&data, &["name"])?;
                cfg.rename_provider(id, text(&data, "name")?)?;
            }
            "provider/model-id" => {
                fields(&data, &["model", "name"])?;
                let model = text(&data, "model")?;
                let name: Option<String> =
                    nextjson::from_value(data.get("name").context("missing name")?.clone())
                        .map_err(anyhow::Error::msg)?;
                cfg = cfg.renamed_model_id(&format!("{id}/{model}"), name.as_deref())?;
            }
            "provider/model-api" => {
                fields(&data, &["model", "api"])?;
                let choice = text(&data, "api")?;
                let api = (choice != "auto")
                    .then(|| config::ModelApi::parse(choice))
                    .transpose()?;
                p.set_model_api(text(&data, "model")?, api)?;
            }
            "provider/model-fast-offered" => {
                fields(&data, &["model", "on"])?;
                p.set_fast_offered(
                    text(&data, "model")?,
                    data.get("on")
                        .and_then(Value::as_bool)
                        .context("expected boolean on")?,
                )?;
            }
            "provider/model-tier" => {
                fields(&data, &["model", "tier", "agent"])?;
                let model = text(&data, "model")?;
                let tier: Option<String> =
                    nextjson::from_value(data.get("tier").context("missing tier")?.clone())
                        .map_err(anyhow::Error::msg)?;
                let agent = data
                    .get("agent")
                    .map(|_| text(&data, "agent").map(str::to_ascii_lowercase))
                    .transpose()?;
                cfg.set_model_tier(
                    &format!("{id}/{model}"),
                    agent.as_deref(),
                    config::ModelTier::parse(tier.as_deref().unwrap_or_default())?,
                )?;
            }
            "provider/on" | "provider/off" => {
                fields(&data, &[])?;
                if route == "provider/off" {
                    cfg.disabled_providers.insert(id.into());
                } else {
                    cfg.disabled_providers.remove(id);
                }
            }
            "provider/list" => {
                fields(&data, &[])?;
                return Ok(ok(json!(p.models)));
            }
            "provider/models" => {
                fields(&data, &["models"])?;
                ensure!(data.get("models").is_some(), "missing models");
                p.models = strings(&data, "models")?;
                p.retain_upstream_names();
            }
            "provider/efforts" => {
                fields(&data, &["model", "levels"])?;
                let model = text(&data, "model")?;
                ensure!(
                    p.models.iter().any(|m| m == model) && data.get("levels").is_some(),
                    "unknown model or missing levels"
                );
                let key = format!("{id}/{model}");
                let levels = strings(&data, "levels")?;
                if levels.is_empty() {
                    cfg.model_efforts.remove(&key);
                } else {
                    cfg.model_efforts.insert(key, levels);
                }
            }
            "provider/route" if data.get("account").is_none() => {
                fields(&data, &["fallback"])?;
                ensure!(data.get("fallback").is_some(), "missing fallback list");
                p.fallback = strings(&data, "fallback")?;
            }
            _ => return account(root, p, route, &data),
        }
    }
    let credential = if data.get("key").is_some() {
        Some((text(&data, "id")?, text(&data, "key")?))
    } else {
        None
    };
    let cfg = config::Config::parse(&cfg.to_json()?)?;
    config::save_locked(root, &current, cfg, credential)?;
    Ok(list(&config::load(root)?))
}
