//! Local account discovery and explicit selection. Only provider-scoped IDs
//! cross this boundary. Adapter commands, profile paths and keys stay private.
use super::{Gateway, Provider, Route, failure, listed_model};
use crate::exchange::{IntoResponse, Response};
use crate::{config, usage};
use courierust::courierust_http::{HeaderMap, StatusCode};
use nextjson::{Value, json};
use ring::hmac;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};
use tzcraft::Ticks;
use zeroize::Zeroizing;

const HEADERS: [&str; 2] = ["x-crabforge-account", "x-magpie-account"];
const DIRECTORY_LIMIT: usize = 8 * 1024 * 1024;

pub(super) fn has_pin(headers: &HeaderMap) -> bool {
    HEADERS.iter().any(|name| headers.contains_key(name))
}

pub(super) fn key_id(gw: &Gateway, key: &str) -> String {
    fingerprint(&gw.token.value, key)
}

/// Local identifiers for editing lane limits. No network or adapter calls.
pub fn provider_accounts(root: &std::path::Path, p: &Provider) -> anyhow::Result<Vec<String>> {
    if let Some(plugin) = &p.subscription_plugin {
        return Ok(
            crate::subscription_plugins::account_revisions(root, plugin)?
                .into_keys()
                .collect(),
        );
    }
    if !p.key_env.is_empty()
        && let Some(key) = config::provider_key(root, &p.key_env)?
    {
        let key = Zeroizing::new(key);
        return Ok(vec![fingerprint(&config::gateway_key(root)?.value, &key)]);
    }
    Ok(Vec::new())
}

pub(super) fn fingerprint(token: &str, key: &str) -> String {
    let secret = hmac::Key::new(hmac::HMAC_SHA256, token.as_bytes());
    usage::history::fingerprint(&secret, b"usage:key\0", key)
}

pub(super) struct Pin {
    pub provider: usize,
    pub id: String,
}

impl Pin {
    fn group_provider(
        gw: &Gateway,
        route: Route,
        picks: &BTreeMap<String, usize>,
        id: &str,
    ) -> Result<usize, &'static str> {
        let mut pending = vec![route];
        let mut seen = BTreeSet::new();
        let mut providers = BTreeSet::new();
        while let Some(route) = pending.pop() {
            match route {
                Route::Group { index, .. } if seen.insert(index) => {
                    let name = &gw.group_ids[index]["group/".len()..];
                    pending.extend(
                        gw.live_members(name, picks)
                            .iter()
                            .filter_map(|m| gw.routes.get(m).copied()),
                    );
                }
                Route::Model(t) => {
                    providers.insert(t.provider);
                }
                _ => (),
            }
        }
        let mut found = None;
        for index in providers {
            let p = &gw.config.providers[index];
            let matches = if let Some(plugin) = &p.subscription_plugin {
                crate::subscription_plugins::has_account(&gw.root, plugin, id)
                    .map_err(|_| "cannot resolve account, use provider/account")?
            } else if id.len() == 32 && !p.key_env.is_empty() {
                config::provider_key(&gw.root, &p.key_env)
                    .map_err(|_| "cannot resolve key, use provider/account")?
                    .map(Zeroizing::new)
                    .is_some_and(|key| key_id(gw, &key) == id)
            } else {
                false
            };
            if matches && found.replace(index).is_some() {
                return Err("ambiguous account, use provider/account");
            }
        }
        found.ok_or("unknown account in group")
    }

    pub(super) fn read(
        gw: &Gateway,
        route: Route,
        picks: &BTreeMap<String, usize>,
        headers: &HeaderMap,
    ) -> Result<Option<Self>, &'static str> {
        let mut pins = HEADERS.into_iter().flat_map(|name| headers.get_all(name));
        let Some(raw) = pins.next() else {
            return Ok(None);
        };
        if pins.next().is_some() || raw.len() > 512 {
            return Err("expected one account ID");
        }
        let decoded = percent_encoding::percent_decode(raw.as_bytes())
            .decode_utf8()
            .map_err(|_| "invalid account ID encoding")?;
        let direct = match route {
            Route::Model(t) => Some(t.provider),
            _ => None,
        };
        let (provider, id) = if let Some((provider, id)) = decoded.split_once('/') {
            let index = gw
                .config
                .providers
                .iter()
                .position(|p| p.id == provider)
                .ok_or("unknown account provider")?;
            if direct.is_some_and(|i| i != index) {
                return Err("account belongs to another provider");
            }
            (index, id)
        } else {
            let index = match direct {
                Some(index) => index,
                None => Self::group_provider(gw, route, picks, &decoded)?,
            };
            (index, decoded.as_ref())
        };
        let p = &gw.config.providers[provider];
        let valid = if p.subscription_plugin.is_some() {
            crate::subscription_plugins::valid_id(id)
        } else {
            !p.key_env.is_empty() && id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit())
        };
        if !valid {
            return Err("expected a registered subscription account or API key fingerprint");
        }
        Ok(Some(Self {
            provider,
            id: id.to_owned(),
        }))
    }
}

#[derive(Default)]
struct Query {
    provider: Option<String>,
    models: Option<bool>,
    kept: bool,
}

impl Query {
    fn parse(raw: &str, quotas: bool) -> Option<Self> {
        let mut q = Self::default();
        for (k, v) in url::form_urlencoded::parse(raw.as_bytes()) {
            match (k.as_ref(), v.as_ref()) {
                ("provider", id) if q.provider.is_none() && !id.is_empty() => {
                    q.provider = Some(id.to_owned())
                }
                ("models", value @ ("1" | "full")) if !quotas && q.models.is_none() => {
                    q.models = Some(value == "full")
                }
                ("kept", "1") if !q.kept => q.kept = true,
                _ => return None,
            }
        }
        Some(q)
    }
}

struct Directory(Vec<u8>);

/// Read a one-shot account directory with the same filters as the loopback API.
/// This path starts neither a listener nor a telemetry writer.
pub async fn local_directory(
    root: &std::path::Path,
    quotas: bool,
    provider: Option<String>,
    models: Option<bool>,
) -> anyhow::Result<String> {
    let config = config::load(root)?;
    let app = super::router_with_client(
        config,
        config::gateway_key(root)?,
        Default::default(),
        root,
        crate::upstream::ForwardClient::new(),
    )?;
    if app.config.usage_history {
        app.served.restore(root);
    }
    let query = Query {
        provider,
        models,
        kept: false,
    };
    let mut rows = tokio::time::timeout(
        Duration::from_secs(30),
        app.directory_rows(quotas, query, Audience::Owner),
    )
    .await
    .map_err(|_| anyhow::anyhow!("account directory lookup timed out"))?
    .map_err(|(_, message)| anyhow::anyhow!(message))?;
    rows.0.push(b']');
    Ok(String::from_utf8(rows.0)?)
}

type DirectoryError = (StatusCode, &'static str);

#[derive(Clone, Copy)]
pub(super) enum Audience<'a> {
    Owner,
    Admin,
    Key(&'a super::keys::Access),
}

impl Directory {
    fn push(&mut self, row: Value) -> Result<(), DirectoryError> {
        let bytes = nextjson::to_vec(&row).map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not encode account directory",
            )
        })?;
        if self.0.len() + bytes.len() + 2 > DIRECTORY_LIMIT {
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "filter the directory by provider or request model IDs only",
            ));
        }
        if self.0.len() > 1 {
            self.0.push(b',');
        }
        self.0.extend_from_slice(&bytes);
        Ok(())
    }
}

impl Gateway {
    pub(super) async fn directory(
        &self,
        quotas: bool,
        query: &str,
        audience: Audience<'_>,
    ) -> Response {
        static READERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
        let Some(query) = Query::parse(query, quotas) else {
            return failure(StatusCode::BAD_REQUEST, "invalid directory parameters");
        };
        let Ok(_slot) = READERS.try_acquire() else {
            return failure(StatusCode::TOO_MANY_REQUESTS, "account directory busy");
        };
        match tokio::time::timeout(
            Duration::from_secs(30),
            self.directory_rows(quotas, query, audience),
        )
        .await
        {
            Ok(Ok(mut rows)) => {
                if let Audience::Key(access) = audience
                    && !access.can_publish(self).await
                {
                    return super::keys::forbidden();
                }
                rows.0.push(b']');
                (
                    [
                        ("content-type", "application/json"),
                        ("cache-control", "no-store"),
                    ],
                    rows.0,
                )
                    .into_response()
            }
            Ok(Err((status, message))) => failure(status, message),
            Err(_) => failure(
                StatusCode::GATEWAY_TIMEOUT,
                "account directory lookup timed out",
            ),
        }
    }

    fn account_models(
        &self,
        p: &Provider,
        allowed: Option<&[String]>,
        full: bool,
    ) -> Result<Value, DirectoryError> {
        let selected = allowed.map(|ids| ids.iter().map(String::as_str).collect::<BTreeSet<_>>());
        let mut models = Vec::new();
        let mut bytes = 0;
        for model in p.listed_models() {
            if selected
                .as_ref()
                .is_some_and(|ids| !p.selectors(model).any(|id| ids.contains(id)))
            {
                continue;
            }
            let id = format!("{}/{model}", p.id);
            let Some(route @ Route::Model(_)) = self.routes.get(&id) else {
                continue;
            };
            let entry = if full {
                json!(listed_model(&id, *route, &self.config))
            } else {
                json!(model)
            };
            bytes += entry.to_string().len() + 1;
            if bytes > DIRECTORY_LIMIT {
                return Err((StatusCode::PAYLOAD_TOO_LARGE, "request model IDs only"));
            }
            models.push(entry);
        }
        Ok(Value::Array(models))
    }

    async fn directory_rows(
        &self,
        quotas: bool,
        q: Query,
        audience: Audience<'_>,
    ) -> Result<Directory, DirectoryError> {
        let mut rows = Directory(vec![b'[']);
        let access = match audience {
            Audience::Key(key) => Some(key),
            Audience::Owner | Audience::Admin => None,
        };
        let visible = access.map(|a| a.quota_models(self));
        let served = quotas.then(|| self.served.snapshot());
        for (index, p) in self.config.providers.iter().enumerate() {
            if (!matches!(audience, Audience::Owner) && p.owner_only())
                || q.provider.as_ref().is_some_and(|id| id != &p.id)
                || visible.as_ref().is_some_and(|v| !v.contains_key(&index))
            {
                continue;
            }
            let grants = access.and_then(|a| a.accounts(index));
            let enabled = !self.config.disabled_providers.contains(&p.id);
            if let Some(plugin) = &p.subscription_plugin {
                let names = p
                    .model_ids
                    .iter()
                    .map(|(local, own)| (own.as_str(), local.as_str()))
                    .collect::<BTreeMap<_, _>>();
                let permitted = visible.as_ref().map(|v| {
                    v[&index]
                        .iter()
                        .flat_map(|&i| p.selectors(&p.models[i]))
                        .collect::<BTreeSet<_>>()
                });
                let allowed =
                    |model: &str| permitted.as_ref().is_none_or(|set| set.contains(model));
                let cached_only = q.kept || (!quotas && q.models.is_none());
                let Ok(accounts) = self
                    .subscription_plugins
                    .directory_filtered(&self.root, plugin, cached_only, None, grants)
                    .await
                else {
                    rows.push(
                        json!({"provider":p.id,"on":false,"error":"account directory unavailable"}),
                    )?;
                    continue;
                };
                for account in accounts {
                    let status = account.status.as_ref();
                    if grants.is_some_and(|g| {
                        account
                            .revision
                            .as_ref()
                            .is_none_or(|r| g.get(&account.id) != Some(&format!("{plugin}/{r}")))
                    }) || (access.is_some()
                        && (!account.enabled
                            || status.is_some_and(|s| !s.models.iter().any(|m| allowed(m)))))
                    {
                        continue;
                    }
                    let connected = status.map(|s| s.connected);
                    let mut row = json!({"provider":p.id,"id":account.id,"pin":format!("{}/{}",p.id,account.id),
                        "on":enabled&&account.enabled,"connected":connected,"kind":if quotas {"subscription"}else{"account"}});
                    if let (Some(snapshot), Some(revision)) = (&served, &account.revision) {
                        snapshot.annotate(
                            &mut row,
                            &self.served.identity(&p.id, &account.id, revision),
                        );
                    }
                    let fields = row.as_object_mut().expect("account object");
                    if quotas {
                        if let Some(status) = status {
                            let windows=status.quotas.iter().filter(|w|w.model.as_deref().is_none_or(allowed)).map(|w| {
                                let timestamp = |seconds: u64| {
                                    let time = Ticks::from_timestamp(i64::try_from(seconds).ok()?, 0).ok()?;
                                    crate::timestamps::rfc3339(time).ok()
                                };
                                let model = w.model.as_deref().map(|id| names.get(id).copied().unwrap_or(id));
                                json!({"name":w.id,"model":model,"remaining":w.remaining_percent,"used":w.remaining_percent.map(|n|100.0-n),
                                    "resetsAt":w.reset_at.and_then(timestamp),"duration_seconds":w.duration_seconds,
                                    "limit":w.limit,"unit":w.unit,"expiresAt":w.expires_at.and_then(timestamp),"expiring":w.expiring})
                            }).collect();
                            fields.insert("windows".into(), Value::Array(windows));
                        }
                    } else if let Some(full) = q.models {
                        let models = status
                            .filter(|s| s.connected)
                            .map_or(&[][..], |s| s.models.as_slice());
                        fields.insert("models".into(), self.account_models(p, Some(models), full)?);
                    }
                    rows.push(row)?;
                }
                continue;
            }
            let mut row = if !p.key_env.is_empty() {
                let Some(key) = config::provider_key(&self.root, &p.key_env)
                    .ok()
                    .flatten()
                    .map(Zeroizing::new)
                else {
                    rows.push(json!({"provider":p.id,"kind":"key","on":false}))?;
                    continue;
                };
                let id = key_id(self, &key);
                if grants.is_some_and(|g| !g.contains_key(&id)) {
                    continue;
                }
                json!({"provider":p.id,"id":id,"pin":format!("{}/{id}",p.id),"on":enabled,"kind":"key"})
            } else if p.subscription().is_some() {
                json!({"provider":p.id,"on":enabled,"kind":if quotas{"subscription"}else{"account"}})
            } else {
                continue;
            };
            if let (Some(snapshot), Some(id)) = (&served, row.get("id").and_then(Value::as_str)) {
                let identity = self.served.identity(&p.id, id, "key");
                snapshot.annotate(&mut row, &identity);
            }
            let fields = row.as_object_mut().expect("provider object");
            if quotas {
                let id = fields.get("id").and_then(Value::as_str);
                if let Some(report) = self.quotas[index].read(self, index, q.kept, id).await.1 {
                    fields.insert("plan".into(), json!(report.plan));
                    fields.insert("api_available".into(), json!(report.api_available));
                    let windows=report.windows.iter().map(|w|json!({
                        "name":w.name,"used":w.used_percent,"remaining":w.used_percent.map(|n|100.0-n),
                        "resetsAt":w.resets_at,"duration_seconds":w.duration_seconds,"balance":w.balance,
                        "unit":w.unit,"consumed":w.used,"limit":w.limit,"aside":w.aside
                    })).collect();
                    fields.insert("windows".into(), Value::Array(windows));
                }
            } else if let Some(full) = q.models {
                fields.insert("models".into(), self.account_models(p, None, full)?);
            }
            rows.push(row)?;
        }
        Ok(rows)
    }
}
