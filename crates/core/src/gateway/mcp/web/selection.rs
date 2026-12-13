//! Resolve named search alternatives lazily against the caller's grants and
//! current cooldowns. Automatic model selection and API plans have their own
//! retry rules and never enter the named list.
use super::{
    Access, Backend, Caller, Gateway, Operation, Parts, Policy, Purpose, Query, Route, Settings,
    Target, Wire, external, lanes, refusal::ProviderLimit, select, select_provider, standalone,
};
use crate::{
    config::{SearchFirst, named_searcher},
    gateway::keys::budget,
    service::Connection,
};
use anyhow::{Result, ensure};
use std::{collections::BTreeSet, sync::Arc};
use tokio::time::Instant;

pub(super) fn revoked(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<lanes::Refusal>(),
        Some(lanes::Refusal::Revoked)
    ) || error.is::<budget::Revoked>()
}

#[derive(PartialEq)]
enum Identity {
    Model(usize, usize),
    Group(usize),
    Services,
}

impl Backend<'_> {
    fn identity(&self, gw: &Gateway) -> Identity {
        let target = match self {
            Self::Model(_, id) => match gw.routes[*id] {
                Route::Model(target) => target,
                Route::Group { index, .. } => return Identity::Group(index),
                Route::Disabled => unreachable!("disabled search route"),
            },
            Self::External(plan) => match plan.target() {
                Some(target) => target,
                None => return Identity::Services,
            },
        };
        Identity::Model(target.provider, target.model)
    }
}

impl Settings {
    // API-only selections and the global off switch take precedence. Merely
    // installing credentials or saving key preferences never shares a query.
    pub(in crate::gateway::mcp) fn additional_apis(&self) -> Option<&str> {
        (!self.search_api_plan.is_empty()
            && (matches!(self.web_search.as_str(), "" | "auto")
                || named_searcher(&self.web_search)))
        .then_some(&self.search_api_plan)
    }
}

pub(in crate::gateway::mcp) fn choices<'a>(
    gw: &'a Gateway,
    access: &'a Access,
    cfg: &'a Settings,
    own: Option<&external::Plan>,
) -> impl Iterator<Item = (&'a str, Backend<'a>)> {
    let mut tried = Vec::new();
    let named = named_searcher(&cfg.web_search);
    let alternatives = cfg
        .searcher_then
        .iter()
        .take(if named { 8 } else { 0 })
        .filter(|name| named_searcher(name));
    let configured = std::iter::once(&cfg.web_search)
        .chain(alternatives)
        .filter_map(move |name| {
            let backend = select(gw, access, name, &cfg.group_picks, &cfg.search_apis)?;
            if named && !cfg.searcher_then.is_empty() {
                let id = backend.identity(gw);
                if tried.contains(&id) {
                    return None;
                }
                tried.push(id);
            }
            Some((name.as_str(), backend))
        });
    let apis = move |first| {
        cfg.additional_apis()
            .filter(move |_| cfg.search_first == first)
            .into_iter()
            .filter_map(move |name| {
                let backend = super::api_plan(crate::config::search_plan(name)?, &cfg.search_apis)?;
                Some((name, backend))
            })
    };
    let coding = own
        .cloned()
        .map(|plan| ("auto", Backend::External(external::Search::Plan(plan))));
    apis(SearchFirst::Api)
        .chain(coding)
        .chain(configured)
        .chain(apis(SearchFirst::Provider))
}

pub(super) struct Turn<'a> {
    pub gw: &'a Gateway,
    pub parts: &'a Parts,
    pub cfg: &'a Settings,
    pub origin: Option<Route>,
    pub deadline: Instant,
}

// Preserve the actual model and the selected group for a later batch check.
// External service plans have no model and use the saved API settings instead.
pub(super) struct Answer {
    pub text: String,
    pub sources: Vec<String>,
    pub via: Option<(Target, Option<usize>)>,
}

impl Answer {
    pub(super) fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            sources: Vec::new(),
            via: None,
        }
    }
}

impl<'a> Turn<'a> {
    pub(super) fn policy(&self, configured: &'a str, backend: Option<&Backend<'_>>) -> Policy<'a> {
        let (purpose, route) = match backend {
            Some(Backend::Model(wire, id)) => (Purpose::Web(*wire), Some(self.gw.routes[*id])),
            Some(Backend::External(external::Search::Services(_))) => {
                (Purpose::Services(&self.cfg.search_apis), None)
            }
            None if crate::config::search_plan(configured).is_some() => {
                (Purpose::Services(&self.cfg.search_apis), None)
            }
            _ => (Purpose::Web(Wire::External), None),
        };
        Policy {
            configured,
            network: self.parts.extensions.get::<Connection>() == Some(&Connection::Network),
            native: self.origin.is_some(),
            scope: None,
            purpose,
        }
        .bind(self.cfg, self.origin, route)
    }

    pub(super) async fn external(
        &self,
        caller: &Caller<'_>,
        plan: external::Search,
        query: Arc<Query>,
    ) -> Result<Answer> {
        standalone(
            self.gw,
            caller,
            &self.parts.headers,
            Operation::Search(query, plan),
            self.deadline,
        )
        .await
    }

    pub(super) async fn search(
        &self,
        caller: &Caller<'_>,
        query: Arc<Query>,
        mut choices: std::iter::Peekable<impl Iterator<Item = (&'a str, Backend<'a>)>>,
    ) -> Result<Answer> {
        const FOLLOW_UPS: usize = 2;
        let mut attempt = caller.clone();
        let mut last = None;
        let mut empty = None;
        let mut tried = BTreeSet::new();
        let mut remaining = 0;
        // An unavailable primary can leave an alternative first in the
        // iterator. Its refusal must not enable automatic selection.
        loop {
            // Finish automatic provider retries before moving to a trailing
            // API plan. A completed search with no hits is still an answer.
            let providers_done = choices.peek().is_none_or(|(_, backend)| {
                self.cfg.search_first == SearchFirst::Provider
                    && matches!(backend, Backend::External(external::Search::Services(_)))
            });
            let (name, backend) = if providers_done
                && remaining > 0
                && let Some(next) = select_provider(self.gw, &caller.access, None, Some(&tried))
            {
                remaining -= 1;
                ("auto", next)
            } else if providers_done && empty.is_some() {
                break;
            } else if let Some(choice) = choices.next() {
                // Only the first automatically chosen model starts a sequence.
                // A coding plan has a separate allowance and goes before it.
                if providers_done {
                    remaining = 0;
                } else if matches!(choice.0, "" | "auto") && matches!(choice.1, Backend::Model(..))
                {
                    remaining = FOLLOW_UPS;
                }
                choice
            } else {
                break;
            };
            let policy = self.policy(name, Some(&backend));
            attempt.tool_policy = Some(policy);
            let group = match backend.identity(self.gw) {
                Identity::Group(index) => Some(index),
                Identity::Model(provider, _) => {
                    tried.insert(provider);
                    None
                }
                Identity::Services => None,
            };
            let mut no_pages = false;
            let result = match backend {
                Backend::External(plan) => {
                    let via = plan.target().map(|target| (target, None));
                    self.external(&attempt, plan, query.clone())
                        .await
                        .map(|answer| Answer { via, ..answer })
                }
                Backend::Model(wire, model) => wire
                    .search(self.gw, &attempt, model, &query, &mut tried)
                    .await
                    .and_then(|(found, target)| {
                        no_pages = found.pages.is_empty();
                        found.answer(&query).map(|answer| Answer {
                            via: Some((target, group)),
                            ..answer
                        })
                    }),
            };
            let via = result.as_ref().ok().and_then(|answer| answer.via);
            ensure!(
                policy
                    .current_for(self.gw, &caller.access, via.as_slice())
                    .await,
                lanes::Refusal::Revoked
            );
            match result {
                Ok(answer) if no_pages && policy.automatic_search() => empty = Some(answer),
                Err(error) if !revoked(&error) => {
                    if name == self.cfg.web_search
                        && named_searcher(name)
                        && (error.is::<ProviderLimit>()
                            || matches!(
                                error.downcast_ref::<lanes::Refusal>(),
                                Some(lanes::Refusal::Cooling(_))
                            ))
                    {
                        remaining = FOLLOW_UPS;
                    }
                    last = Some(error);
                }
                result => return result,
            }
        }
        if let Some(answer) = empty {
            ensure!(
                answer
                    .via
                    .is_none_or(|(t, _)| self.gw.lanes.tool_current(&self.gw.config, t)),
                lanes::Refusal::Revoked
            );
            return Ok(answer);
        }
        Err(last
            .unwrap_or_else(|| anyhow::anyhow!("No authorized web search service is available.")))
    }
}
