//! Built-in tools use the caller's normal admission, budgets and telemetry.
//! A group may only fall back to a route that speaks the tool's wire format.
use super::{Access, Gateway, Settings, generation, tool_settings, vision, web};
use crate::{
    gateway::{Api, Inbound, Route, Target, forward, session::Caller},
    redaction::Replacements,
};
use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use http::HeaderMap;
use http_body_util::{BodyExt, Limited};
use nextjson::Value;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(super) enum Purpose<'a> {
    Vision,
    Generation(generation::Kind),
    Web(web::Wire),
    // The client model asks for searches. A continuation stays on the
    // model which produced the call, including when it came from a group.
    Conversation(Option<(usize, usize)>),
    Services(&'a crate::config::SearchApis),
}

pub(super) enum Availability {
    Ready,
    Cooling,
    Unavailable,
}

#[derive(Clone, Copy)]
pub(in crate::gateway) struct Policy<'a> {
    pub(super) configured: &'a str,
    pub(super) network: bool,
    pub(super) native: bool,
    pub(super) purpose: Purpose<'a>,
    pub(super) scope: Option<Selection<'a>>,
}

// A native request may originate in one group and delegate search to another.
// Keep both roots tied to the same saved choices through queueing and delivery.
#[derive(Clone, Copy)]
pub(super) struct Selection<'a> {
    saved: &'a Settings,
    origin: Option<usize>,
    backend: Option<usize>,
    previous: &'a [(Target, Option<usize>)],
}

impl<'a> Policy<'a> {
    pub(super) fn bind(
        mut self,
        cfg: &'a Settings,
        origin: Option<Route>,
        backend: Option<Route>,
    ) -> Self {
        let group = |route| match route {
            Route::Group { index, .. } => Some(index),
            _ => None,
        };
        self.scope = Some(Selection {
            saved: cfg,
            origin: origin.and_then(group),
            backend: backend.and_then(group),
            previous: &[],
        });
        self
    }

    pub(super) fn with_results(mut self, results: &'a [(Target, Option<usize>)]) -> Self {
        if let Some(scope) = &mut self.scope {
            scope.previous = results;
        }
        self
    }

    pub(in crate::gateway) fn picks(
        self,
        gw: &Gateway,
    ) -> Option<std::collections::BTreeMap<String, usize>> {
        self.scope
            .filter(|s| s.backend.is_some())
            .map(|s| gw.picks_from(&s.saved.group_picks))
    }

    pub(in crate::gateway) fn masks_input(self) -> bool {
        matches!(self.purpose, Purpose::Vision | Purpose::Generation(_))
    }

    pub(in crate::gateway) fn generation(self) -> bool {
        matches!(self.purpose, Purpose::Generation(_))
    }

    pub(in crate::gateway) fn web(self) -> bool {
        matches!(self.purpose, Purpose::Web(_) | Purpose::Services(_))
    }

    pub(in crate::gateway) fn automatic_search(self) -> bool {
        matches!(self.configured, "" | "auto") && matches!(self.purpose, Purpose::Web(_))
    }

    pub(in crate::gateway) fn conversation(self) -> bool {
        matches!(self.purpose, Purpose::Conversation(_))
    }

    pub(in crate::gateway) fn continuing(self) -> bool {
        matches!(self.purpose, Purpose::Conversation(Some(_)))
    }

    pub(in crate::gateway) fn accepts(self, gw: &Gateway, target: Target) -> bool {
        let auto = matches!(self.configured, "" | "auto");
        match self.purpose {
            Purpose::Vision => vision::accepts(gw, target, auto),
            Purpose::Generation(kind) => kind.accepts(gw, target, self.configured),
            Purpose::Conversation(selected) => {
                let p = &gw.config.providers[target.provider];
                target.protocols.text
                    && !p.owner_only()
                    && !p.remote_gateway
                    && p.web_site.is_none()
                    && selected.is_none_or(|t| t == (target.provider, target.model))
            }
            Purpose::Services(_) => false,
            Purpose::Web(wire) => {
                let selection = if auto {
                    web::Selection::Automatic
                } else if let Some(name) = crate::config::search_provider(self.configured) {
                    if gw.config.providers[target.provider].id != name {
                        return false;
                    }
                    web::Selection::Provider
                } else {
                    web::Selection::Route
                };
                wire.accepts(gw, target, selection)
            }
        }
    }

    pub(super) fn availability(
        self,
        gw: &Gateway,
        access: &Access,
        route: Route,
        picks: &std::collections::BTreeMap<String, String>,
    ) -> Availability {
        if !access.allows(gw, route) {
            return Availability::Unavailable;
        }
        let mut state = Availability::Unavailable;
        let mut ready = |t: Target| {
            if !access.allowed_provider(t.provider) || !self.accepts(gw, t) {
                return false;
            }
            if t.api_cooldown(gw).is_none() {
                return true;
            }
            state = Availability::Cooling;
            false
        };
        let available = match route {
            Route::Model(t) => ready(t),
            Route::Group { index, .. } => gw.group_has(index, Some(picks), ready),
            Route::Disabled => false,
        };
        if available {
            Availability::Ready
        } else {
            state
        }
    }

    pub(in crate::gateway) async fn current(self, gw: &Gateway, access: &Access) -> bool {
        self.current_for(gw, access, self.scope.map_or(&[], |s| s.previous))
            .await
    }

    pub(super) async fn current_for(
        self,
        gw: &Gateway,
        access: &Access,
        replies: &[(Target, Option<usize>)],
    ) -> bool {
        // A plugin manifest can be withdrawn on disk before the active
        // catalog is replaced, including between queries in the same turn.
        if (self.web() || self.conversation()) && !replies.is_empty() {
            let plugins = replies
                .iter()
                .filter_map(|(target, _)| {
                    gw.config.providers[target.provider]
                        .subscription_plugin
                        .clone()
                })
                .collect::<std::collections::BTreeSet<_>>();
            if !plugins.is_empty() {
                let root = gw.root.clone();
                if !tokio::task::spawn_blocking(move || {
                    plugins
                        .iter()
                        .all(|plugin| crate::subscription_plugins::searches(&root, plugin))
                })
                .await
                .unwrap_or(false)
                {
                    return false;
                }
            }
        }
        let saved = tool_settings(gw, self.native).await;
        saved.is_some_and(|cfg| {
            if self.network && !cfg.share_lan {
                return false;
            }
            if let Some(scope) = self.scope {
                if [scope.origin, scope.backend]
                    .into_iter()
                    .flatten()
                    .chain(replies.iter().filter_map(|(_, group)| *group))
                    .any(|index| {
                        gw.picks_changed(index, &scope.saved.group_picks, &cfg.group_picks)
                    })
                {
                    return false;
                }
                if self.native && cfg.search_all != scope.saved.search_all
                    || (self.web() || self.conversation()) && !cfg.same_search(scope.saved)
                {
                    return false;
                }
            }
            match self.purpose {
                Purpose::Vision => cfg.vision == self.configured,
                Purpose::Generation(kind) => {
                    cfg.image_gen != "off" && kind.setting(&cfg) == self.configured
                }
                Purpose::Web(_) => self.scope.is_some() || cfg.web_search == self.configured,
                Purpose::Conversation(_) => cfg.search_all && self.scope.is_some(),
                // A saved pause must stop retries, later stages and publication
                // even when the gateway has not refreshed its catalog yet.
                Purpose::Services(previous) => {
                    (cfg.web_search == self.configured
                        || cfg.additional_apis() == Some(self.configured))
                        && cfg.same_apis(self.configured, previous)
                }
            }
        }) && !gw.mcp.shutdown.is_cancelled()
            && access.can_publish(gw).await
            && replies
                .iter()
                .all(|(target, _)| gw.lanes.tool_current(&gw.config, *target))
    }
}

impl Settings {
    fn same_apis(&self, plan: &str, previous: &crate::config::SearchApis) -> bool {
        plan.split([',', '+']).map(str::trim).all(|id| {
            previous.get(id).copied().unwrap_or_default()
                == self.search_apis.get(id).copied().unwrap_or_default()
        })
    }

    fn same_search(&self, saved: &Settings) -> bool {
        self.web_search == saved.web_search
            && (crate::config::search_plan(&self.web_search).is_none()
                || self.same_apis(&self.web_search, &saved.search_apis))
            && (!crate::config::named_searcher(&self.web_search)
                || self.searcher_then == saved.searcher_then)
            && self.additional_apis() == saved.additional_apis()
            && self.additional_apis().is_none_or(|plan| {
                self.search_first == saved.search_first && self.same_apis(plan, &saved.search_apis)
            })
    }
}

pub(super) async fn invoke(
    gw: &Gateway,
    caller: &Caller<'_>,
    api: Api<'_>,
    path_model: Option<&str>,
    bytes: Bytes,
    restore: Replacements,
    tried: Option<&mut std::collections::BTreeSet<usize>>,
) -> Result<(Value, Option<Target>)> {
    let permit = match caller.tool_permit {
        Some(slot) => slot.clone(),
        None => Arc::new(
            gw.slots
                .clone()
                .try_acquire_owned()
                .context("Gateway busy")?,
        ),
    };
    let search = tried.is_some();
    let mut served = None;
    let input = Inbound {
        api,
        path_model,
        headers: &HeaderMap::new(),
        bytes,
        ollama: None,
        origin: crate::gateway::Origin::Builtin {
            gw,
            tried,
            served: &mut served,
        },
        parent_budget: None,
        web_only: false,
    };
    let response = restore.restore(Box::pin(forward(caller, input, permit)).await);
    let status = response.status();
    let limited = response
        .extensions()
        .get::<crate::gateway::rate_limit::Upstream>()
        .is_some();
    let collected = Limited::new(response.into_body(), 2 * 1024 * 1024)
        .collect()
        .await;
    if let Some(target) = served {
        ensure!(
            gw.lanes.tool_current(&gw.config, target),
            crate::gateway::lanes::Refusal::Revoked
        );
    }
    let body = collected
        .map_err(|_| anyhow::anyhow!("Incomplete model reply or reply exceeds 2 MiB"))?
        .to_bytes();
    if search {
        ensure!(!limited, web::ProviderLimit(status.as_u16()));
        if served.is_none() && status == http::StatusCode::FORBIDDEN {
            return Err(crate::gateway::lanes::Refusal::Revoked.into());
        }
        if status == http::StatusCode::TOO_MANY_REQUESTS {
            return Err(web::LocalLimit.into());
        }
    }
    ensure!(
        status.is_success(),
        "Model request failed (HTTP {})",
        status.as_u16()
    );
    let decode = if search {
        web::search_reply
    } else {
        crate::json::bounded_value
    };
    let value = if body.len() > 128 * 1024 {
        tokio::task::spawn_blocking(move || decode(&body))
            .await
            .context("Model reply processing interrupted")?
    } else {
        decode(&body)
    };
    Ok((value.context("Invalid model reply")?, served))
}
