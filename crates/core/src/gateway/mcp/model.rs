//! Built-in tools use the caller's normal admission, budgets and telemetry.
//! A group may only fall back to a route that speaks the tool's wire format.
use super::{Access, Gateway, tool_settings, vision, web};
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
    Web(web::Wire),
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
    pub(super) codex: bool,
    pub(super) purpose: Purpose<'a>,
}

impl Policy<'_> {
    pub(in crate::gateway) fn vision(self) -> bool {
        matches!(self.purpose, Purpose::Vision)
    }

    pub(in crate::gateway) fn accepts(self, gw: &Gateway, target: Target) -> bool {
        let auto = matches!(self.configured, "" | "auto");
        match self.purpose {
            Purpose::Vision => vision::accepts(gw, target, auto),
            Purpose::Services(_) => false,
            Purpose::Web(wire) => {
                let provider = crate::config::search_provider(self.configured);
                provider.is_none_or(|name| gw.config.providers[target.provider].id == name)
                    && wire.accepts(gw, target, auto || provider.is_some())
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
        let saved = tool_settings(gw, self.codex).await;
        saved.is_some_and(|cfg| {
            if self.network && !cfg.share_lan {
                return false;
            }
            match self.purpose {
                Purpose::Vision => cfg.vision == self.configured,
                Purpose::Web(_) => cfg.web_search == self.configured,
                // A saved pause must stop retries, later stages and publication
                // even when the gateway has not refreshed its catalog yet.
                Purpose::Services(previous) => {
                    cfg.web_search == self.configured
                        && self.configured.split([',', '+']).map(str::trim).all(|id| {
                            previous.get(id).copied().unwrap_or_default()
                                == cfg.search_apis.get(id).copied().unwrap_or_default()
                        })
                }
            }
        }) && !gw.mcp.shutdown.is_cancelled()
            && access.can_publish(gw).await
    }
}

pub(super) async fn invoke(
    gw: &Gateway,
    caller: &Caller<'_>,
    api: Api<'_>,
    path_model: Option<&str>,
    bytes: Bytes,
    restore: Replacements,
) -> Result<Value> {
    let permit = gw
        .slots
        .clone()
        .try_acquire_owned()
        .context("Gateway busy")?;
    let input = Inbound {
        api,
        path_model,
        headers: &HeaderMap::new(),
        bytes,
        ollama: None,
        origin: crate::gateway::Origin::Builtin(gw),
        parent_budget: None,
        web_only: false,
    };
    let response = restore.restore(Box::pin(forward(caller, input, Arc::new(permit))).await);
    let status = response.status();
    let body = Limited::new(response.into_body(), 2 * 1024 * 1024)
        .collect()
        .await
        .map_err(|_| anyhow::anyhow!("Incomplete model reply or reply exceeds 2 MiB"))?
        .to_bytes();
    ensure!(
        status.is_success(),
        "Model request failed (HTTP {})",
        status.as_u16()
    );
    let value = if body.len() > 128 * 1024 {
        tokio::task::spawn_blocking(move || crate::json::bounded_value(&body))
            .await
            .context("Model reply processing interrupted")?
    } else {
        crate::json::bounded_value(&body)
    };
    value.context("Invalid model reply")
}
