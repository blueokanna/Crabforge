//! Short-lived credentials. Keep both scopes until route resolution so a
//! group grant never becomes a grant for direct calls to its members.
use super::{Access, Entry, Gateway, MAX_KEYS, Masking, Scope, budget, load_locked, save};
use crate::{
    config,
    gateway::{admin, failure, json_response},
};
use anyhow::{Context, Result, ensure};
use axum_core::response::Response;
use bytes::Bytes;
use http::{Method, StatusCode, request::Parts};
use jiff::{SignedDuration, Timestamp};
use nextjson::{NsonDeserialize, Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, path::Path, sync::Arc};
use zeroize::Zeroizing;

#[derive(Default, NsonDeserialize)]
#[njson(default, deny_unknown_fields)]
pub struct Issue {
    pub name: String,
    pub ttl: String,
    pub models: Vec<String>,
    pub accounts: Vec<String>,
    pub mcp: Vec<String>,
    pub tokens: Option<u64>,
    pub cost: Option<f64>,
    #[njson(rename = "readOnly")]
    pub read_only: bool,
}

pub(super) fn timestamp(seconds: i64) -> String {
    Timestamp::from_second(seconds)
        .map(|t| t.to_string())
        .unwrap_or_default()
}

fn ttl(value: &str) -> Result<i64> {
    let duration = value
        .trim()
        .parse::<SignedDuration>()
        .context("expected a duration such as 30m or 1h")?;
    ensure!(
        (60..=2_592_000).contains(&duration.as_secs()) && duration.subsec_nanos() == 0,
        "expected a whole number of seconds between 1m and 720h"
    );
    Ok(duration.as_secs())
}

impl Entry {
    fn active(&self, now: i64) -> bool {
        self.enabled && self.expires.is_none_or(|end| end > now)
    }

    pub(super) fn permanent(&self) -> bool {
        self.issuer.is_none() && self.expires.is_none()
    }

    fn may_issue(&self) -> bool {
        self.permanent() && self.enabled && self.issues && !self.read_only
    }
}

fn combined(child: [u8; 32], parent: [u8; 32]) -> [u8; 32] {
    Sha256::new()
        .chain_update(child)
        .chain_update(parent)
        .finalize()
        .into()
}

#[derive(Clone, Copy)]
pub(super) struct Owners {
    pub key: usize,
    pub issuer: Option<usize>,
}

impl Owners {
    pub fn limits(self, keys: &mut [Entry]) -> Vec<&mut budget::Limit> {
        keys.iter_mut()
            .enumerate()
            .filter(|(i, _)| *i == self.key || Some(*i) == self.issuer)
            .flat_map(|(_, key)| &mut key.limits)
            .collect()
    }
}

// Admission, account refresh and tool dispatch all compare the same policy.
// Turning off issuance prevents new keys. Disabling the key revokes access.
pub(super) fn authorized(
    root: &Path,
    keys: &[Entry],
    id: &str,
    expected: [u8; 32],
) -> Result<Option<Owners>> {
    let now = Timestamp::now().as_second();
    let Some(key) = keys.iter().position(|k| k.id == id && k.active(now)) else {
        return Ok(None);
    };
    let mut policy = keys[key].policy(root)?.0;
    let issuer = if let Some(id) = &keys[key].issuer {
        let Some(i) = keys
            .iter()
            .position(|p| p.id == *id && p.permanent() && p.active(now))
        else {
            return Ok(None);
        };
        policy = combined(policy, keys[i].policy(root)?.0);
        Some(i)
    } else {
        None
    };
    Ok((policy == expected).then_some(Owners { key, issuer }))
}

fn covers_mcp(grants: &BTreeSet<String>, name: &str) -> bool {
    grants.is_empty()
        || grants.contains(name)
        || name
            .split_once('/')
            .is_some_and(|(server, _)| grants.contains(server))
}

fn intersect_mcp(child: &mut BTreeSet<String>, parent: &BTreeSet<String>) {
    if parent.is_empty() {
        return;
    }
    if child.is_empty() {
        child.clone_from(parent);
        return;
    }
    let requested = std::mem::take(child);
    child.extend(requested.iter().filter(|v| covers_mcp(parent, v)).cloned());
    child.extend(parent.iter().filter(|v| covers_mcp(&requested, v)).cloned());
    if child.is_empty() {
        child.insert("none".into());
    }
}

impl Access {
    fn single(gw: &Gateway, mut key: Entry, now: i64) -> Result<Self> {
        ensure!(key.active(now), "gateway key unavailable");
        let mut access = Self::default();
        access.resolve_accounts(&gw.root, &gw.config, &gw.token.value, &mut key)?;
        // A personal ChatGPT sign-in belongs to the local owner. Represent
        // it as an unavailable account so nested groups, aliases, MCP and
        // temporary keys all follow the same eligibility check.
        for (index, provider) in gw.config.providers.iter().enumerate() {
            if provider.codex_subscription || provider.web_site == Some(crate::webchat::Site::ChatGPT) {
                access.accounts.get_or_insert_default().entry(index).or_default().clear();
            }
        }
        if !gw.config.former_providers.is_empty()
            || !gw.config.former_groups.is_empty()
            || gw
                .config
                .providers
                .iter()
                .any(|p| !p.former_models.is_empty())
        {
            access.renamed = Some(gw.config.clone());
        }
        access.issues = key.may_issue();
        if key.permanent() && !key.read_only {
            access.admin = key.admin;
            access.memory = key.memory;
        }
        access.id = key.id;
        access.name = key.name;
        access.limits = key.limits;
        access.models = key.models;
        access.aliases = key.aliases.into();
        access.service_tier = key.service_tier;
        access.routing = key.routing;
        access.mcp = key.mcp;
        access.quotas = key.quotas;
        access.chat_only = key.chat_only;
        access.expires = key.expires;
        access.read_only = key.read_only;
        access.redact = key.redact;
        access.max_concurrency = key.max_concurrency;
        access.max_sessions = key.max_sessions;
        Ok(access)
    }

    pub(super) fn resolve(gw: &Gateway, key: Entry, keys: Vec<Entry>) -> Result<Self> {
        let now = Timestamp::now().as_second();
        let Some(id) = &key.issuer else {
            return Self::single(gw, key, now);
        };
        let parent = keys
            .into_iter()
            .find(|p| p.id == *id && p.permanent())
            .context("issuer unavailable")?;
        let mut parent = Self::single(gw, parent, now)?;
        let mut child = Self::single(gw, key, now)?;
        child.policy = combined(child.policy, parent.policy);
        child.quotas &= parent.quotas;
        if child.routing.follows() {
            child.routing = parent.routing.clone();
        }
        child.read_only |= parent.read_only;
        if parent.redact == Masking::On {
            child.redact = Masking::On;
        }
        child.chat_only |= parent.chat_only;
        child.limits.append(&mut parent.limits);
        intersect_mcp(&mut child.mcp, &parent.mcp);
        child.inherit_accounts(parent);
        Ok(child)
    }

    pub(super) fn inherit_accounts(&mut self, parent: Access) {
        if let Some(accounts) = &mut self.accounts {
            for (index, pins) in accounts {
                if let Some(allowed) = parent.accounts(*index) {
                    pins.retain(|id, revision| allowed.get(id) == Some(revision));
                }
            }
        }
        self.issuer = Some(Box::new(parent));
    }

    pub(super) fn visible_models(&self, gw: &Gateway) -> BTreeSet<String> {
        let Some(parent) = &self.issuer else {
            return self.models.clone();
        };
        if self.models.is_empty() && !self.restricted_accounts() {
            return parent.models.clone();
        }
        if parent.models.is_empty() && !self.restricted_accounts() {
            return self.models.clone();
        }
        let mut ids = BTreeSet::new();
        for id in gw.listed_ids().filter(|id| id.contains('/')) {
            let route = gw.routes[id];
            if self.allows(gw, route) {
                match route {
                    super::Route::Model(t) => {
                        let p = &gw.config.providers[t.provider];
                        ids.insert(format!("{}/{}", p.id, p.models[t.model]));
                    }
                    super::Route::Group { index, .. } => {
                        ids.insert(gw.group_ids[index].clone());
                    }
                    super::Route::Disabled => (),
                }
            }
        }
        if ids.is_empty() {
            ids.insert("none".into());
        }
        ids
    }
}

fn validate_scope(root: &Path, parent: &mut Entry, child: &mut Entry) -> Result<()> {
    ensure!(parent.may_issue(), "gateway key cannot issue credentials");
    ensure!(
        child
            .mcp
            .iter()
            .all(|m| m == "none" || covers_mcp(&parent.mcp, m)),
        "MCP grant exceeds issuer permissions"
    );
    if child.models.is_empty() && child.accounts.is_empty() {
        return Ok(());
    }
    let cfg = config::load(root)?;
    let token = Zeroizing::new(config::token(root)?);
    let mut allowed = Access::default();
    allowed.resolve_accounts(root, &cfg, &token, parent)?;
    for model in child.models.iter().filter(|m| *m != "none") {
        let (provider, _) = model.split_once('/').context("invalid model grant")?;
        let index = cfg.providers.iter().position(|p| p.id == provider);
        ensure!(
            index.is_none_or(|i| allowed.allowed_provider(i))
                && (parent.models.is_empty()
                    || parent.models.contains(model)
                    || parent.models.contains(&format!("{provider}/*"))
                    || !parent.models.contains("none")
                        && index.is_some_and(|i| allowed.account_models.contains(&i))),
            "model grant exceeds issuer permissions"
        );
    }
    let mut requested = Access::default();
    requested.resolve_accounts(root, &cfg, &token, child)?;
    if requested.only_selected {
        for (index, pins) in requested.accounts.iter().flatten() {
            if requested.additional.contains(index) {
                continue;
            }
            ensure!(
                allowed.allowed_provider(*index)
                    && allowed.accounts(*index).is_none_or(|permitted| pins
                        .iter()
                        .all(|(id, revision)| permitted.get(id) == Some(revision))),
                "account grant exceeds issuer permissions"
            );
        }
    }
    Ok(())
}

pub fn issue(root: &Path, issuer: Option<&str>, request: Issue) -> Result<Value> {
    let _guard = config::settings_lock(root)?;
    let mut keys = load_locked(root)?;
    issue_locked(root, &mut keys, issuer, request)
}

fn issue_locked(
    root: &Path,
    keys: &mut Vec<Entry>,
    issuer: Option<&str>,
    request: Issue,
) -> Result<Value> {
    ensure!(keys.len() < MAX_KEYS, "gateway key limit reached");
    let now = Timestamp::now().as_second();
    let expires = now + ttl(&request.ttl)?;
    let label = if request.name.trim().is_empty() {
        format!("Issued {}", timestamp(now))
    } else {
        request.name
    };
    let scope = Scope {
        models: request.models,
        accounts: request.accounts,
        mcp: request.mcp,
    };
    let mut key = Entry::create(root, &label, scope)?;
    if let Some(id) = issuer {
        let parent = keys
            .iter_mut()
            .find(|p| p.id == id)
            .context("unknown issuer")?;
        validate_scope(root, parent, &mut key)?;
        key.issuer = Some(id.into());
    }
    key.expires = Some(expires);
    key.read_only = request.read_only;
    if request.tokens.is_some() || request.cost.is_some() {
        key.limits
            .push(budget::Limit::lifetime(now, request.tokens, request.cost)?);
    }
    let secret = key
        .rotate(None)?
        .context("could not generate gateway credential")?;
    let mut result = key.view();
    keys.push(key);
    save(root, keys)?;
    result
        .as_object_mut()
        .unwrap()
        .insert("key".into(), Value::String(secret));
    Ok(result)
}

enum Action {
    Issue(Issue),
    List,
    Revoke(String),
}

fn parse(bytes: &[u8]) -> Result<Issue> {
    let mut value: Value =
        nextjson::from_slice(bytes).map_err(|_| anyhow::anyhow!("expected JSON object"))?;
    let ttl = value
        .as_object_mut()
        .and_then(|o| o.get_mut("ttl"))
        .context("expected ttl")?;
    if let Some(n) = ttl.as_u64() {
        *ttl = Value::String(format!("{n}s"));
    }
    nextjson::from_value(value).map_err(|_| anyhow::anyhow!("invalid key issuance fields"))
}

fn execute(root: &Path, caller: &Access, action: Action) -> Result<Response> {
    let _guard = config::settings_lock(root)?;
    let mut keys = load_locked(root)?;
    let issuer = caller.named().then_some(caller.id.as_str());
    if let Some(id) = issuer
        && !authorized(root, &keys, id, caller.policy)?.is_some_and(|o| keys[o.key].may_issue())
    {
        return Ok(super::forbidden());
    }
    let owned = |key: &Entry| key.expires.is_some() && key.issuer.as_deref() == issuer;
    Ok(match action {
        Action::Issue(request) => match issue_locked(root, &mut keys, issuer, request) {
            Ok(value) => json_response(StatusCode::CREATED, &value),
            Err(_) => failure(
                StatusCode::BAD_REQUEST,
                "invalid lifetime, grants, budget or key limit",
            ),
        },
        Action::List => {
            let now = Timestamp::now().as_second();
            let rows = keys
                .iter()
                .filter(|k| owned(k))
                .map(|k| {
                    let mut value = k.view();
                    let fields = value.as_object_mut().unwrap();
                    fields.insert(
                        "expired".into(),
                        json!(k.expires.is_some_and(|end| end <= now)),
                    );
                    fields.insert("key".into(), json!(format!("****{}", k.suffix)));
                    value
                })
                .collect::<Vec<_>>();
            json_response(StatusCode::OK, &json!({"keys":rows}))
        }
        Action::Revoke(id) => {
            let Some(index) = keys.iter().position(|k| owned(k) && k.id == id) else {
                return Ok(failure(StatusCode::NOT_FOUND, "unknown issued key"));
            };
            keys.remove(index);
            save(root, &keys)?;
            json_response(StatusCode::OK, &json!({"revoked":id}))
        }
    })
}

pub(in crate::gateway) async fn serve(
    gw: &Arc<Gateway>,
    path: &str,
    parts: &Parts,
    body: impl Future<Output = Result<Bytes>>,
    caller: Arc<Access>,
) -> Response {
    if admin::source(parts).is_none() || caller.named() && !caller.issues {
        return super::forbidden();
    }
    let action = match (&parts.method, path.split_once('/')) {
        (&Method::GET, None) => Action::List,
        (&Method::DELETE, Some((_, id))) if !id.is_empty() && !id.contains('/') => {
            Action::Revoke(id.into())
        }
        (&Method::POST, None) => {
            let (bytes, _permit) = match gw.read_body(body).await {
                Ok(data) => data,
                Err((code, message)) => return failure(code, message),
            };
            if bytes.len() > config::MAX_CONFIG {
                return failure(StatusCode::PAYLOAD_TOO_LARGE, "key request exceeds 1 MiB");
            }
            match parse(&bytes) {
                Ok(request) => Action::Issue(request),
                Err(_) => {
                    return failure(StatusCode::BAD_REQUEST, "expected key parameters and ttl");
                }
            }
        }
        _ => {
            return failure(
                StatusCode::METHOD_NOT_ALLOWED,
                "expected GET, POST or DELETE by ID",
            );
        }
    };
    let root = gw.root.clone();
    match gw
        .key_queue
        .run(move || execute(&root, &caller, action))
        .await
    {
        Ok(Ok(response)) => response,
        _ => failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "gateway key storage unavailable",
        ),
    }
}
