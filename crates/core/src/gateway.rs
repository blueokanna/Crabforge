use std::{
    collections::BTreeMap,
    ops::Range,
    sync::{Arc, RwLock},
    time::Duration,
};

use crate::upstream::ForwardClient;
use anyhow::Result;
use axum_core::{
    body::Body,
    response::{IntoResponse, Response},
};
use bytes::Bytes;
use futures_util::StreamExt;
use http::{HeaderMap, Method, Request, StatusCode, header};
use nextjson::{NsonSerialize, json};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use url::Url;

mod accounts;
mod admin;
mod affinity;
mod classifier;
mod codex_catalog;
mod cors;
mod decision;
mod group_session;
pub(crate) use decision::{CLOUDFLARE_DECISION_MODELS, cloudflare_decision_base};
pub(crate) use decision::{GEMINI_MODEL as GEMINI_DECISION_MODEL, gemini_decision_base};
pub(crate) use decision::{VERCEL_EVALUATION_MODEL, vercel_evaluation_base};
mod effort;
mod first_content;
mod keepalive;
pub mod keys;
pub(crate) mod lanes;
mod mcp;
mod native;
mod patience;
mod portal;
mod quota;
mod rate_limit;
mod rules;
pub use native::{NativeProtocols, agent_protocols, native_protocols};
mod ollama;
pub(crate) mod otel;
mod round;
mod routing;
mod session;
mod telemetry;
mod tier;
mod video;

use crate::config::{AccountSubscription, Config, Provider};
use crate::media::{self, ark, dashscope, minimax, modelscope, speech};
use crate::translate::{self, Format};
use crate::webchat::{Site, WebPrompt};
pub use accounts::{local_directory, provider_accounts};
use round::Round;
use routing::Route;
use session::Caller;
use std::path::{Path, PathBuf};
use telemetry::ActiveAttempts;
pub use telemetry::{Attempt, History};

pub(crate) const BODY_LIMIT: usize = 8 * 1024 * 1024;
pub(crate) const MAX_IN_FLIGHT: usize = 16;

use crate::service::Connection;

#[derive(Clone, Copy)]
struct Target {
    provider: usize,
    model: usize,
    protocols: NativeProtocols,
}

pub struct Gateway {
    root: PathBuf,
    source_config: Config,
    usage_aliases: crate::config::UsageAliases,
    config: Arc<Config>,
    routes: BTreeMap<String, Route>,
    group_ids: Vec<String>,
    manual_members: BTreeMap<String, Vec<String>>,
    anthropic_auth: Vec<std::sync::OnceLock<crate::config::AuthHeader>>,
    workers_accounts: Vec<decision::AccountCache>,
    rate_limits: Vec<Arc<rate_limit::RateLimits>>,
    quotas: Vec<Arc<quota::Cache>>,
    speed_probes: Vec<crate::quota::Probes>,
    drains: Arc<crate::quota::drain::Choices>,
    measure_speed: bool,
    smallest_window: Option<u32>,
    // IDs already listed in group order, or hidden aliases of public IDs.
    skip_in_sorted_catalog: std::collections::BTreeSet<String>,
    ordered_group_refs: Vec<String>,
    rounds: BTreeMap<String, Arc<Round>>,
    key_rounds: Arc<std::sync::Mutex<round::KeyRounds>>,
    rules: BTreeMap<String, Vec<rules::Rule>>,
    classifier_cache: Arc<classifier::Cache>,
    turn_affinity: Arc<affinity::Cache>,
    group_sessions: Arc<std::sync::Mutex<group_session::Sessions>>,
    models: Bytes,
    client: Arc<ForwardClient>,
    vertex_tokens: BTreeMap<String, crate::vertex::auth::TokenCache>,
    modelscope_queues: Arc<modelscope::Queues>,
    video_key: Arc<tokio::sync::OnceCell<ring::hmac::Key>>,
    token: crate::config::GatewayKey,
    pub(crate) key_queue: Arc<keys::budget::Queue>,
    traffic: Arc<keys::traffic::Traffic>,
    lanes: Arc<lanes::Lanes>,
    provider_sessions: bool,
    mcp: Arc<mcp::Sessions>,
    signins: Arc<admin::Signins>,
    slots: Arc<Semaphore>,
    history: History,
    pub(crate) journal: Option<Arc<crate::usage::history::Writer>>,
    served: Arc<crate::usage::history::served::Served>,
    pub(crate) exporter: Option<Arc<otel::Exporter>>,
    active: Arc<ActiveAttempts>,
    offline: Arc<crate::offline::Backends>,
    browsers: Arc<crate::webchat::Browsers>,
    subscriptions: Arc<crate::codex_subscription::Threads>,
    antigravity: Arc<crate::antigravity_subscription::Sessions>,
    subscription_plugins: Arc<crate::subscription_plugins::Pool>,
    refreshed: RwLock<Option<Arc<Gateway>>>,
}

#[derive(NsonSerialize)]
struct Model<'a> {
    id: &'a str,
    object: &'static str,
    created: u64,
    owned_by: &'a str,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    free: bool,
    #[njson(skip_serializing_if = "Option::is_none")]
    context_window: Option<u32>,
    #[njson(skip_serializing_if = "Option::is_none")]
    max_context_window: Option<u32>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pricing: Option<crate::catalog::TokenRates>,
    #[njson(skip_serializing_if = "Option::is_none")]
    max_output_tokens: Option<u32>,
    #[njson(skip_serializing_if = "Option::is_none")]
    modalities: Option<&'a crate::catalog::Modalities>,
    native_endpoints: Vec<&'static str>,
    #[njson(skip_serializing_if = "Option::is_none")]
    preferred_endpoint: Option<&'static str>,
    #[njson(skip_serializing_if = "Option::is_none")]
    reasoning_levels: Option<&'a [String]>,
    #[njson(skip_serializing_if = "Option::is_none")]
    service_tiers: Option<&'a [crate::catalog::ServiceTier]>,
}

fn listed_model<'a>(id: &'a str, route: Route, config: &'a Config) -> Model<'a> {
    client_model(id, route, config, None)
}

fn client_model<'a>(
    id: &'a str,
    route: Route,
    config: &'a Config,
    agent: Option<&str>,
) -> Model<'a> {
    let mut protocols = route.protocols().expect("listed route");
    if let Some(agent) = agent {
        protocols = protocols.for_agent(config, agent, id);
    }
    let context_window = protocols.context_window();
    let max_output_tokens = protocols.max_output_tokens();
    let (free, pricing, spec, reasoning_levels, service_tiers) = if let Route::Model(t) = route {
        let provider = &config.providers[t.provider];
        let model = &provider.models[t.model];
        let pricing = config.prices(provider, model);
        (
            config.free_model(provider, model),
            pricing.map(Into::into),
            provider.catalog_specs.get(model),
            config.model_levels(provider, model),
            provider
                .model_directory
                .as_ref()
                .and_then(|directory| directory.service_tiers.get(model))
                .filter(|tiers| !tiers.is_empty())
                .map(Vec::as_slice),
        )
    } else {
        (false, None, None, &[][..], None)
    };
    Model {
        id,
        free,
        context_window,
        max_context_window: protocols.extended_window(),
        pricing,
        max_output_tokens,
        modalities: spec.and_then(|s| s.modalities.as_ref()),
        object: "model",
        created: 0,
        owned_by: match route {
            Route::Model(t) => &config.providers[t.provider].id,
            _ => "crabforge",
        },
        native_endpoints: protocols.endpoints(),
        preferred_endpoint: protocols.preferred_endpoint(),
        reasoning_levels: (!reasoning_levels.is_empty()).then_some(reasoning_levels),
        service_tiers,
    }
}

fn gemini_model(id: &str) -> nextjson::Value {
    json!({"name":format!("models/{id}"),"displayName":id,"supportedGenerationMethods":["generateContent","streamGenerateContent"]})
}

impl Gateway {
    pub(crate) fn stop_streams(&self) {
        self.mcp.shutdown();
        self.traffic.shutdown.cancel();
    }

    pub(crate) fn network_policy(&self) -> Result<(bool, Vec<ipnet::IpNet>)> {
        Ok((self.config.share_lan, self.config.networks()?))
    }
    pub(crate) fn use_browsers(gateway: &mut Arc<Self>, browsers: Arc<crate::webchat::Browsers>) {
        Arc::get_mut(gateway).expect("new gateway state").browsers = browsers;
    }

    pub(crate) fn update_catalog(
        &self,
        update: impl FnOnce(&Config) -> Result<Option<Config>>,
    ) -> Result<()> {
        let mut snapshot = self
            .refreshed
            .write()
            .unwrap_or_else(|error| error.into_inner());
        let previous = snapshot.as_deref().unwrap_or(self);
        let Some(config) = update(&previous.source_config)? else {
            return Ok(());
        };
        let mut next = router_with_client(
            config,
            self.token.clone(),
            self.history.clone(),
            &self.root,
            self.client.clone(),
        )?;
        let state = Arc::get_mut(&mut next).expect("new gateway state");
        state.slots = self.slots.clone();
        state.active = self.active.clone();
        state.journal = self.journal.clone();
        state.served = self.served.clone();
        state.key_queue = self.key_queue.clone();
        state.traffic = self.traffic.clone();
        state.lanes = self.lanes.clone();
        state.lanes.configure(&state.config);
        state.mcp = self.mcp.clone();
        state.signins = self.signins.clone();
        state.exporter = self.exporter.clone();
        state.offline = self.offline.clone();
        state.browsers = self.browsers.clone();
        state.subscriptions = self.subscriptions.clone();
        state.antigravity = self.antigravity.clone();
        state.subscription_plugins = self.subscription_plugins.clone();
        state.modelscope_queues = self.modelscope_queues.clone();
        state.video_key = self.video_key.clone();
        state.turn_affinity = self.turn_affinity.clone();
        state.group_sessions = self.group_sessions.clone();
        state.drains = self.drains.clone();
        state.key_rounds = self.key_rounds.clone();
        state.classifier_cache = self.classifier_cache.clone();
        let providers: BTreeMap<_, _> = previous
            .config
            .providers
            .iter()
            .zip(&previous.rate_limits)
            .zip(&previous.quotas)
            .map(|((p, limits), quota)| (p.id.as_str(), (p, limits, quota)))
            .collect();
        for ((p, limits), quota) in state
            .config
            .providers
            .iter()
            .zip(&mut state.rate_limits)
            .zip(&mut state.quotas)
        {
            if let Some(&(old, saved, cached)) = providers.get(p.id.as_str())
                && old.key_env == p.key_env
                && old.endpoints == p.endpoints
                && old.subscription_plugin == p.subscription_plugin
                && old.subscription() == p.subscription()
            {
                let listed = |model: &str| {
                    matches!(
                        state.routes.get(&format!("{}/{model}", p.id)),
                        Some(Route::Model(_))
                    )
                };
                saved.retain(listed);
                cached.retain(listed);
                *limits = saved.clone();
                *quota = cached.clone();
            }
        }
        for (id, round) in &mut state.rounds {
            let name = &id["group/".len()..];
            if let Some(saved) = previous.rounds.get(id)
                && previous.config.groups[name] == state.config.groups[name]
                && previous.config.group_weights.get(name) == state.config.group_weights.get(name)
            {
                *round = saved.clone();
            }
        }
        *snapshot = Some(next);
        Ok(())
    }

    fn listed_ids(&self) -> impl Iterator<Item = &String> {
        self.ordered_group_refs.iter().chain(
            self.routes
                .keys()
                .filter(|id| !self.skip_in_sorted_catalog.contains(*id)),
        )
    }

    pub(crate) fn browsers(&self) -> &Arc<crate::webchat::Browsers> {
        &self.browsers
    }

    pub(crate) async fn sign_out_subscription(&self, account: AccountSubscription) -> Result<()> {
        match account {
            AccountSubscription::Codex => self.subscriptions.logout(&self.root).await,
            AccountSubscription::Antigravity => self.antigravity.logout(&self.root).await,
        }
    }

    pub(crate) fn source_configuration(&self) -> Config {
        self.refreshed
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .as_deref()
            .unwrap_or(self)
            .source_config
            .clone()
    }
    fn resolve(&self, id: &str) -> Option<(&String, &Route)> {
        self.routes
            .get_key_value(id)
            .or_else(|| {
                self.routes
                    .get_key_value(&self.config.canonical_auto_ref(id)?)
            })
            .or_else(|| self.routes.get_key_value(&self.config.auto_stand_in(id)?))
            .or_else(|| self.routes.get_key_value(&self.config.renamed_model(id)?))
    }

    fn resolve_for(&self, id: &str, access: &keys::Access) -> Option<(&String, &Route)> {
        let resolved = self.resolve(id)?;
        if !access.named() || id.contains('/') || access.allows(self, *resolved.1) {
            return Some(resolved);
        }
        // An alias can shadow a permitted bare model. Never redirect a
        // qualified request to a different provider to satisfy a grant.
        self.config
            .providers
            .iter()
            .find_map(|p| {
                let pair = self.routes.get_key_value(&format!("{}/{id}", p.id))?;
                (matches!(pair.1, Route::Model(_)) && access.allows(self, *pair.1)).then_some(pair)
            })
            .or(Some(resolved))
    }
}

pub fn router(
    config: Config,
    token: String,
    history: History,
    root: &Path,
) -> Result<Arc<Gateway>> {
    router_with_key(config, token.into(), history, root)
}

pub(crate) fn router_with_key(
    config: Config,
    token: crate::config::GatewayKey,
    history: History,
    root: &Path,
) -> Result<Arc<Gateway>> {
    let enabled = config.usage_history;
    let mut app = router_with_client(config, token, history, root, ForwardClient::new())?;
    let state = Arc::get_mut(&mut app).expect("new gateway state");
    state.exporter = otel::Exporter::start(&state.config)?;
    if enabled {
        state.served.restore(root);
        state.journal = Some(crate::usage::history::Writer::start(
            root,
            &state.token.value,
            state.served.clone(),
        )?);
    }
    Ok(app)
}

fn router_with_client(
    config: Config,
    token: impl Into<crate::config::GatewayKey>,
    history: History,
    root: &Path,
    client: impl Into<Arc<ForwardClient>>,
) -> Result<Arc<Gateway>> {
    #[derive(NsonSerialize)]
    struct ModelList<'a> {
        object: &'static str,
        data: Vec<Model<'a>>,
    }
    let mut state = build_routes(config, token, history, root, client)?;
    state.lanes.configure(&state.config);
    state.models = Bytes::from(
        nextjson::to_vec(&ModelList {
            object: "list",
            data: state
                .listed_ids()
                .map(|id| listed_model(id, state.routes[id], &state.config))
                .collect(),
        })
        .map_err(anyhow::Error::msg)?,
    );
    Ok(Arc::new(state))
}

// Editing a key uses the same resolved groups and permissions as a request,
// without starting a service or materializing the full public catalog.
fn build_routes(
    mut config: Config,
    token: impl Into<crate::config::GatewayKey>,
    history: History,
    root: &Path,
    client: impl Into<Arc<ForwardClient>>,
) -> Result<Gateway> {
    config.validate()?;
    let source_config = config.clone();
    for p in &mut config.providers {
        crate::opencode::Console::fill_missing(&mut p.endpoints);
    }
    let token = token.into();
    anyhow::ensure!(!token.value.is_empty(), "empty gateway token");
    let mut routes = BTreeMap::new();
    let mut delisted = std::collections::BTreeSet::new();
    for (i, p) in config.providers.iter().enumerate() {
        for (j, m) in p.models.iter().enumerate() {
            let id = format!("{}/{m}", p.id);
            if config.disabled_providers.contains(&p.id) || p.delisted(m) {
                delisted.insert(id.clone());
                routes.insert(id, Route::Disabled);
                continue;
            }
            routes.insert(
                id,
                Route::Model(Target {
                    provider: i,
                    model: j,
                    protocols: NativeProtocols::model(p, m)
                        .with_compact(config.provider_compact(&p.id, m)),
                }),
            );
        }
    }
    let mut resolved = config.resolved_groups();
    let rules = rules::compile(&config, &resolved)?;
    let mut hidden_aliases = config.unlisted_model_ids(&resolved);
    hidden_aliases.extend(delisted);
    let ordered_group_refs = if config.group_display_order.is_empty() {
        vec![]
    } else {
        resolved.listed_refs(&config)
    };
    let manual_members = config
        .group_picks
        .keys()
        .filter(|name| !config.disabled_groups.contains(*name))
        .map(|name| {
            (
                name.clone(),
                resolved.display_members(&config, name).clone(),
            )
        })
        .collect();
    for (group, weights) in config
        .group_weights
        .iter_mut()
        .chain(&mut config.group_last_weights)
    {
        let original = std::mem::take(weights);
        for (id, target) in resolved
            .expanded
            .get(group)
            .unwrap_or(&config.groups[group])
            .iter()
            .zip(&resolved.members[group])
        {
            if let Some(weight) = original.get(id) {
                weights.insert(target.clone(), *weight);
            }
        }
    }
    // Keep the full member list for manual groups, whose selected member always wins.
    for (name, off) in &config.group_off {
        if !config.group_picks.contains_key(name) {
            let saved = resolved.expanded.get(name).unwrap_or(&config.groups[name]);
            let canonical = resolved
                .members
                .get_mut(name)
                .expect("validated route group");
            *canonical = saved
                .iter()
                .zip(std::mem::take(canonical))
                .filter_map(|(id, target)| (!off.contains(id)).then_some(target))
                .collect();
        }
    }
    config.groups = resolved.members;
    let mut group_ids = Vec::with_capacity(config.groups.len());
    for group in Config::group_order(&config.groups)? {
        let id = format!("group/{group}");
        if config.disabled_groups.contains(group) {
            hidden_aliases.insert(id.clone());
            routes.insert(id, Route::Disabled);
            continue;
        }
        let tools = config.groups[group].iter().any(|m| routes[m].tools());
        // Groups are built in dependency order. Fold each edge once, even for
        // nested groups shared by several parents.
        let protocols = NativeProtocols::group(
            config.group_context.get(group).copied().unwrap_or_default(),
            config.groups[group]
                .iter()
                .filter_map(|m| routes[m].protocols()),
        )
        .with_compact(config.provider_compact("group", group));
        routes.insert(
            id.clone(),
            Route::Group {
                tools,
                protocols,
                index: group_ids.len(),
            },
        );
        group_ids.push(id);
    }
    hidden_aliases.extend(resolved.public_refs.keys().cloned());
    for (alias, target) in resolved.aliases {
        let route = routes[&target];
        if matches!(route, Route::Disabled)
            && !alias.starts_with("group/")
            && !alias.starts_with("auto/")
        {
            continue;
        }
        if let std::collections::btree_map::Entry::Vacant(entry) = routes.entry(alias) {
            if matches!(route, Route::Disabled)
                || entry.key().starts_with("group/")
                || (entry.key().starts_with("auto/")
                    && resolved.public_refs.get(&target) != Some(entry.key()))
            {
                hidden_aliases.insert(entry.key().clone());
            }
            entry.insert(route);
        }
    }
    for p in &config.providers {
        for m in &p.models {
            let route = routes[&format!("{}/{m}", p.id)];
            if !matches!(route, Route::Disabled) {
                routes.entry(m.clone()).or_insert(route);
            }
        }
    }
    hidden_aliases.extend(ordered_group_refs.iter().cloned());
    let mut rounds: BTreeMap<_, _> = config
        .rotating_groups
        .iter()
        .map(|name| {
            (
                format!("group/{name}"),
                Arc::new(Round::Rotate(Default::default())),
            )
        })
        .collect();
    for (name, weights) in &config.group_weights {
        let weights = config.groups[name]
            .iter()
            .map(|id| weights.get(id).copied().unwrap_or(1))
            .collect();
        rounds.insert(format!("group/{name}"), Arc::new(Round::weighted(weights)));
    }
    Ok(Gateway {
        lanes: Arc::default(),
        provider_sessions: config.providers.iter().any(|p| p.max_sessions > 0),
        smallest_window: routes
            .values()
            .filter_map(|route| match route {
                Route::Model(t) => t.protocols.context_window(),
                _ => None,
            })
            .min(),
        usage_aliases: crate::config::UsageAliases::compile(&config)?,
        manual_members,
        rate_limits: config.providers.iter().map(|_| Arc::default()).collect(),
        quotas: config.providers.iter().map(|_| Arc::default()).collect(),
        speed_probes: (0..group_ids.len()).map(|_| Default::default()).collect(),
        drains: Arc::default(),
        measure_speed: config
            .group_quota
            .values()
            .any(|m| *m == crate::config::QuotaStrategy::Fast),
        anthropic_auth: (0..config.providers.len())
            .map(|_| Default::default())
            .collect(),
        workers_accounts: (0..config.providers.len())
            .map(|_| decision::AccountCache::default())
            .collect(),
        vertex_tokens: config
            .providers
            .iter()
            .filter(|p| p.endpoints.vertex.is_some() && p.key_env.is_empty())
            .map(|p| (p.id.clone(), Default::default()))
            .collect(),
        modelscope_queues: Default::default(),
        video_key: Arc::default(),
        rounds,
        key_rounds: Arc::default(),
        rules,
        classifier_cache: Default::default(),
        turn_affinity: Default::default(),
        group_sessions: Default::default(),
        group_ids,
        skip_in_sorted_catalog: hidden_aliases,
        ordered_group_refs,
        root: root.to_owned(),
        source_config,
        config: Arc::new(config),
        routes,
        models: Bytes::new(),
        client: client.into(),
        served: Arc::new(crate::usage::history::served::Served::new(&token.value)),
        key_queue: Arc::default(),
        traffic: Arc::default(),
        mcp: Arc::default(),
        signins: Arc::default(),
        token,
        slots: Arc::new(Semaphore::new(MAX_IN_FLIGHT)),
        history,
        journal: None,
        exporter: None,
        active: Arc::default(),
        offline: Arc::default(),
        browsers: Arc::default(),
        subscriptions: Arc::default(),
        antigravity: Arc::default(),
        subscription_plugins: Arc::default(),
        refreshed: Default::default(),
    })
}

#[derive(Clone, Copy)]
enum Api<'a> {
    Chat(&'a str),
    Responses(&'a str),
    Messages(&'a str),
    Gemini(&'a str),
}

#[derive(Clone)]
enum Destination<'a> {
    Upstream(Url, Api<'a>, Option<(Format, Format)>),
    Conversation(Conversation, Format),
    SubscriptionPlugin(Format),
    Offline(Option<(Format, Format)>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Conversation {
    Web(Site),
    Subscription(AccountSubscription),
}

impl<'a> Api<'a> {
    fn format(self) -> Option<Format> {
        match self {
            Self::Chat("chat/completions") => Some(Format::Chat),
            Self::Messages("messages") => Some(Format::Messages),
            Self::Responses("responses") => Some(Format::Responses),
            Self::Gemini("generateContent" | "streamGenerateContent") => Some(Format::Gemini),
            _ => None,
        }
    }

    fn destination(self, p: &Provider, model: &str) -> Option<Destination<'a>> {
        if p.offline_gguf.is_some() {
            return self.format().map(|from| {
                Destination::Offline((from != Format::Chat).then_some((from, Format::Chat)))
            });
        }
        if let Some(site) = p.web_site {
            return self
                .format()
                .map(|format| Destination::Conversation(Conversation::Web(site), format));
        }
        if let Some(account) = p.subscription() {
            return self.format().map(|format| {
                Destination::Conversation(Conversation::Subscription(account), format)
            });
        }
        if p.subscription_plugin.is_some() {
            return self.format().map(Destination::SubscriptionPlugin);
        }
        if matches!(self, Self::Chat(video::CREATE)) {
            return media::video::route(p, model)
                .map(|(_, url)| Destination::Upstream(url, self, None));
        }
        if media::video::only(p, model) {
            return None;
        }
        if let Self::Chat(path @ (decision::DECISIONS | decision::SYSTEM_ONE)) = self {
            let decisions = || {
                decision::decisions_url(p, model).map(|url| (url, Self::Chat(decision::DECISIONS)))
            };
            let system_one = || {
                decision::system_one_url(p, model)
                    .map(|url| (url, Self::Chat(decision::SYSTEM_ONE)))
                    .or_else(|| {
                        decision::gemini_url(p, model)
                            .map(|url| (url, Self::Gemini(decision::DECISIONS)))
                    })
            };
            let (url, native) = if path == decision::DECISIONS {
                decisions().or_else(system_one)?
            } else {
                system_one().or_else(decisions)?
            };
            return Some(Destination::Upstream(url, native, None));
        }
        if decision::only(p, model) {
            return None;
        }
        if let Some(url) = minimax::destination(&p.endpoints, model) {
            return matches!(self, Self::Chat("images/generations" | "images/edits"))
                .then_some(Destination::Upstream(url, Self::Chat(minimax::IMAGE), None));
        }
        if matches!(self, Self::Chat("images/generations" | "images/edits"))
            && let Some(url) =
                ark::destination(&p.endpoints).or_else(|| modelscope::destination(&p.endpoints))
        {
            return Some(Destination::Upstream(
                url,
                Self::Chat("images/generations"),
                None,
            ));
        }
        if ark::image_model(&p.endpoints, model) {
            return None;
        }
        if let Self::Chat(path) = self
            && let Some((url, native)) = dashscope::destination(p, model, path)
        {
            return Some(Destination::Upstream(url, Self::Chat(native), None));
        }
        if matches!(self, Self::Chat("audio/speech"))
            && speech::gemini_model(model)
            && (p.endpoints.vertex.is_some()
                || p.endpoints.chat.is_empty()
                || Url::parse(&p.endpoints.chat)
                    .is_ok_and(|url| url.host_str() == Some("generativelanguage.googleapis.com")))
        {
            let native = Api::Gemini("generateContent");
            if let Some(url) = native.url(p, model) {
                return Some(Destination::Upstream(url, native, None));
            }
        }
        // A relay can expose every HTTP API while a particular upstream model
        // accepts only one. Translate once at this gateway when the directory
        // identifies a reachable native endpoint. Other actions, including
        // token counting and embeddings, have their own forwarding rules.
        if let Some(from) = self.format()
            && let Some(hints) = p.model_protocols.get(model)
            && let Some(endpoints) = &hints.native_endpoints
        {
            let mut translated = None;
            for endpoint in hints.preferred_endpoint.iter().chain(endpoints) {
                use crate::catalog::RelayEndpoint;
                if !endpoints.contains(endpoint) {
                    continue;
                }
                let (api, to) = match endpoint {
                    RelayEndpoint::Chat => (Api::Chat("chat/completions"), Format::Chat),
                    RelayEndpoint::Messages => (Api::Messages("messages"), Format::Messages),
                    RelayEndpoint::Responses => (Api::Responses("responses"), Format::Responses),
                    RelayEndpoint::Decisions | RelayEndpoint::SystemOne | RelayEndpoint::Videos => {
                        continue;
                    }
                };
                if let Some(url) = api.url(p, model) {
                    if from == to {
                        return Some(Destination::Upstream(url, self, None));
                    }
                    translated.get_or_insert(Destination::Upstream(url, api, Some((from, to))));
                }
            }
            if translated.is_some() {
                return translated;
            }
            if endpoints.iter().any(|endpoint| {
                matches!(
                    endpoint,
                    crate::catalog::RelayEndpoint::Decisions
                        | crate::catalog::RelayEndpoint::SystemOne
                )
            }) {
                return None;
            }
        }
        if let Some(url) = self.url(p, model) {
            return Some(Destination::Upstream(url, self, None));
        }
        let from = self.format()?;
        [
            Api::Chat("chat/completions"),
            Api::Messages("messages"),
            Api::Responses("responses"),
            Api::Gemini("generateContent"),
        ]
        .into_iter()
        .find_map(|api| {
            Some(Destination::Upstream(
                api.url(p, model)?,
                api,
                Some((from, api.format()?)),
            ))
        })
    }
    fn url(self, p: &Provider, model: &str) -> Option<Url> {
        self.provider_url(p, model, true)
    }

    fn provider_url(self, p: &Provider, model: &str, prefer_native: bool) -> Option<Url> {
        if let Some(v) = &p.endpoints.vertex {
            let mut url = v.base().ok()?;
            let partner = model.contains('/');
            let claude = !partner && model.to_ascii_lowercase().starts_with("claude-");
            let mut seg = url.path_segments_mut().ok()?;
            match self {
                Self::Gemini(action) if !partner && !claude => {
                    seg.extend([
                        "publishers",
                        "google",
                        "models",
                        &format!("{model}:{action}"),
                    ]);
                }
                Self::Chat("chat/completions") if partner && !v.project.is_empty() => {
                    seg.extend(["endpoints", "openapi", "chat", "completions"]);
                }
                Self::Messages(path) if claude && !v.project.is_empty() => {
                    let name = if path == "messages/count_tokens" {
                        "count-tokens"
                    } else {
                        model
                    };
                    seg.extend([
                        "publishers",
                        "anthropic",
                        "models",
                        &format!("{name}:rawPredict"),
                    ]);
                }
                _ => return None,
            }
            drop(seg);
            if matches!(self, Self::Gemini("streamGenerateContent")) {
                url.set_query(Some("alt=sse"));
            }
            return Some(url);
        }
        let (base, path) = match self {
            Self::Chat(path) => (&p.endpoints.chat, path),
            Self::Responses(path) => (&p.endpoints.responses, path),
            Self::Messages(path) => (&p.endpoints.anthropic, path),
            Self::Gemini(action) => (&p.endpoints.gemini, action),
        };
        let protocol = match self {
            Self::Messages(_) => "anthropic",
            Self::Gemini(_) => "gemini",
            _ => "openai",
        };
        let mut url = crate::config::api_base(base, protocol).ok()?;
        if prefer_native && let Some(console) = crate::opencode::Console::at(&url) {
            let native = console.format(model);
            let family = match self {
                Self::Messages(_) => Some(Format::Messages),
                Self::Gemini(_) => Some(Format::Gemini),
                Self::Responses(_) => Some(Format::Responses),
                _ => self.format(),
            };
            if family == Some(Format::Gemini) && native.is_none()
                || family.zip(native).is_some_and(|(f, n)| f != n)
            {
                return None;
            }
        }
        if let Some((_, service)) = crate::bedrock::scope(&url) {
            let model = model.to_ascii_lowercase();
            let closed_gpt = model.contains("openai.gpt-") && !model.contains("gpt-oss");
            let claude = model.contains("anthropic.claude");
            if matches!(self, Self::Messages(_)) != claude
                || (matches!(self, Self::Responses(_)) && !closed_gpt)
            {
                return None;
            }
            if service == "bedrock-mantle"
                && matches!(url.path().trim_end_matches('/'), "/openai/v1" | "/v1")
                && matches!(self, Self::Chat(_) | Self::Responses(_))
            {
                url.set_path(if closed_gpt || model.starts_with("xai.") {
                    "/openai/v1"
                } else {
                    "/v1"
                });
            }
        }
        let needs_v1 =
            matches!(self, Self::Messages(_)) && !url.path().trim_end_matches('/').ends_with("/v1");
        {
            let mut seg = url.path_segments_mut().ok()?;
            seg.pop_if_empty();
            if needs_v1 {
                seg.push("v1");
            }
            if matches!(self, Self::Gemini(_)) {
                seg.push("models");
                let model = model.strip_prefix("models/").unwrap_or(model);
                let last = format!("{model}:{path}");
                seg.extend(last.split('/'));
            } else {
                seg.extend(path.split('/'));
            }
        }
        if matches!(self, Self::Gemini("streamGenerateContent")) {
            url.query_pairs_mut().append_pair("alt", "sse");
        }
        Some(url)
    }
}

pub(crate) fn failure(code: StatusCode, message: &str) -> Response {
    json_response(
        code,
        &json!({"error":{"message":message,"type":"gateway_error"}}),
    )
}

fn antigravity_failure(rejection: crate::antigravity_subscription::Rejection) -> Response {
    json_response(
        StatusCode::BAD_REQUEST,
        &json!({"error":{"message":rejection.to_string(),"type":"gateway_error","code":rejection.code()}}),
    )
}

fn unknown_model(id: &str) -> Response {
    let name: String = id.chars().take(128).collect();
    json_response(
        StatusCode::NOT_FOUND,
        &json!({"error": {
            "type": "invalid_request_error",
            "code": "model_not_found",
            "param": "model",
            "message": format!("Model {name:?} is not configured. Use an exact model ID from GET /v1/models or the Models page.")
        }}),
    )
}

fn unavailable(id: &str) -> Response {
    let message = if id.starts_with("group/") || id.starts_with("auto/") {
        "route group is switched off"
    } else {
        "model is no longer listed by its provider"
    };
    failure(StatusCode::NOT_FOUND, message)
}

pub(crate) fn json_response(status: StatusCode, value: &impl NsonSerialize) -> Response {
    match nextjson::to_vec(value) {
        Ok(bytes) => (status, [(header::CONTENT_TYPE, "application/json")], bytes).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

fn credential(headers: &HeaderMap) -> Option<&[u8]> {
    let mut selected = None;
    for name in ["authorization", "x-api-key", "x-goog-api-key"] {
        for value in headers.get_all(name) {
            let secret = if name == "authorization" {
                let (scheme, secret) = value.to_str().ok()?.split_once(' ')?;
                if !scheme.eq_ignore_ascii_case("bearer") {
                    return None;
                }
                secret.as_bytes()
            } else {
                value.as_bytes()
            };
            if selected.replace(secret).is_some_and(|old| old != secret) {
                return None;
            }
        }
    }
    selected
}

struct Selected {
    model: String,
    range: Range<usize>,
    tier: Option<&'static str>,
    field: Option<tier::Field>,
}

fn selection(bytes: &[u8], api: Api<'_>) -> nextjson::Result<Selected> {
    let mut decoder = nextjson::Decoder::new(bytes);
    decoder.begin_object()?;
    let mut model = None;
    let mut tier = None;
    let mut field = None;
    let mut fast = false;
    loop {
        let member = decoder.save().pos();
        let Some(key) = decoder.object_key()? else {
            break;
        };
        if key == "model" {
            if model.is_some() {
                return Err(nextjson::Error::custom("duplicate model field"));
            }
            let start = decoder.save().pos();
            let id = decoder.string()?.into_owned();
            let end = decoder.save().pos();
            let literal = bytes[start..end].trim_ascii_start();
            model = Some((id, end - literal.len()..end));
        } else if key == "service_tier" {
            if field.is_some() {
                return Err(nextjson::Error::custom("duplicate service_tier field"));
            }
            let start = decoder.save().pos();
            if bytes[start..].trim_ascii_start().starts_with(b"\"") {
                tier = crate::usage::outcome::tier(&decoder.string()?);
            } else {
                decoder.skip_value()?;
            }
            field = Some(tier::Field {
                member,
                value: start..decoder.save().pos(),
            });
        } else if key == "speed"
            && matches!(api, Api::Messages(_))
            && bytes[decoder.save().pos()..]
                .trim_ascii_start()
                .starts_with(b"\"")
        {
            fast = decoder.string()? == "fast";
        } else {
            decoder.skip_value()?;
        }
        if !decoder.object_entry_sep()? {
            break;
        }
    }
    decoder.end_object()?;
    decoder.end()?;
    let (model, range) = model.ok_or_else(|| nextjson::Error::custom("missing model field"))?;
    Ok(Selected {
        model,
        range,
        tier: if fast { Some("fast") } else { tier },
        field,
    })
}

pub(crate) async fn dispatch(
    root: &Arc<Gateway>,
    req: Request<impl Future<Output = Result<Bytes>>>,
) -> Response {
    let refreshed = root
        .refreshed
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    let gw = refreshed.as_ref().unwrap_or(root);
    let (parts, body) = req.into_parts();
    let source = parts.extensions.get::<Connection>().copied();
    if source == Some(Connection::Denied)
        || source == Some(Connection::Network) && !gw.config.share_lan
    {
        return failure(
            StatusCode::FORBIDDEN,
            "network access is disabled for this connection",
        );
    }
    let mut origins = parts.headers.get_all(header::ORIGIN).iter();
    let origin = origins.next();
    let allowed = origin.filter(|v| {
        v.to_str()
            .is_ok_and(|s| s == "app://obsidian.md" || gw.config.cors_origins.contains(s))
            && origins.next().is_none()
    });
    let preflight = allowed.is_some()
        && parts.method == Method::OPTIONS
        && parts
            .headers
            .contains_key(header::ACCESS_CONTROL_REQUEST_METHOD);
    let path = parts.uri.path().trim_start_matches('/');
    if let Some(resource) = path
        .strip_prefix("v1/crabforge/admin/")
        .or_else(|| path.strip_prefix("v1/magpie/admin/"))
    {
        let mut response = admin::serve(root, resource, &parts, body).await;
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            http::HeaderValue::from_static("no-store"),
        );
        return response;
    }
    if matches!(parts.method, Method::GET | Method::HEAD)
        && let Some(page) = portal::asset(path)
    {
        return page;
    }
    let (path, client) = crate::agents::client_by_path(path);
    let ollama = ollama::Endpoint::parse(path);
    let access = if !preflight
        && (origin.is_none() || allowed.is_some())
        && let Some(value) = credential(&parts.headers)
    {
        keys::authenticate(gw, value).await
    } else {
        None
    };
    let mut response = if preflight {
        cors::preflight(&parts.headers)
    } else if let Some(access) = access {
        if source == Some(Connection::Network) && !access.named() {
            failure(
                StatusCode::FORBIDDEN,
                "a named gateway key is required for network access",
            )
        } else if access.read_only
            && (parts.method != Method::GET
                || !matches!(
                    gateway_resource(path),
                    Some(
                        "limit"
                            | "me"
                            | "quotas"
                            | "concurrency"
                            | "route-events"
                            | "route-events/snapshot"
                    )
                ))
        {
            json_response(
                StatusCode::FORBIDDEN,
                &json!({"error":{"code":"gateway_key_read_only","message":"read-only gateway key"}}),
            )
        } else if let Some(resource) = path
            .strip_prefix("v1/crabforge/")
            .or_else(|| path.strip_prefix("v1/magpie/"))
            .filter(|s| *s == "keys" || s.starts_with("keys/"))
        {
            let mut response = keys::issued_keys(gw, resource, &parts, body, access).await;
            response.headers_mut().insert(
                header::CACHE_CONTROL,
                http::HeaderValue::from_static("no-store"),
            );
            response
        } else if let Some(route) = mcp::Route::parse(path) {
            let mut response = mcp::serve(gw, route, &parts, body, &access).await;
            response.headers_mut().insert(
                header::CACHE_CONTROL,
                http::HeaderValue::from_static("no-store"),
            );
            response
        } else if access.no_models()
            && !matches!(gateway_resource(path), Some("limit" | "me" | "concurrency"))
        {
            keys::no_model_access(path, ollama.is_some())
        } else if source != Some(Connection::Local) && accounts::has_pin(&parts.headers) {
            failure(
                StatusCode::FORBIDDEN,
                "account selection requires a local connection",
            )
        } else {
            let caller = Caller::new(client.map(|(_, name)| name), &parts.headers, access);
            let mut response = if let Some(endpoint) = ollama {
                endpoint.serve(gw, &caller, &parts, body).await
            } else {
                serve_http(gw, client, path, &parts, body, &caller).await
            };
            caller.set_response_headers(response.headers_mut());
            response
        }
    } else if ollama.is_some() {
        ollama::error(StatusCode::UNAUTHORIZED, "gateway key required")
    } else {
        failure(StatusCode::UNAUTHORIZED, "gateway key required")
    };
    let headers = response.headers_mut();
    headers.append(header::VARY, http::HeaderValue::from_static("Origin"));
    if let Some(origin) = allowed {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin.clone());
        headers.insert(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            http::HeaderValue::from_static("X-Crabforge-Session"),
        );
    }
    response
}

fn gateway_resource(path: &str) -> Option<&str> {
    let path = path.strip_prefix("v1/").unwrap_or(path);
    path.strip_prefix("crabforge/")
        .or_else(|| path.strip_prefix("magpie/"))
}

async fn serve_http(
    gw: &Arc<Gateway>,
    client: Option<crate::agents::ClientInfo>,
    path: &str,
    parts: &http::request::Parts,
    body: impl Future<Output = Result<Bytes>>,
    caller: &Caller<'_>,
) -> Response {
    let agent = client.map(|(_, name)| name);
    let access = &caller.access;
    if let Some(
        resource @ ("route"
        | "accounts"
        | "quotas"
        | "limit"
        | "me"
        | "concurrency"
        | "route-events"
        | "route-events/snapshot"),
    ) = gateway_resource(path)
    {
        if parts.method != Method::GET {
            return failure(StatusCode::METHOD_NOT_ALLOWED, "GET required");
        }
        if resource == "me" {
            return portal::summary(gw, access).await;
        }
        if matches!(
            resource,
            "concurrency" | "route-events" | "route-events/snapshot"
        ) {
            if !matches!(
                parts.extensions.get::<Connection>(),
                Some(Connection::Local | Connection::Network)
            ) {
                return keys::forbidden();
            }
            return match resource {
                "concurrency" => gw.traffic.snapshot(access, &gw.lanes),
                _ if !access.may_observe_routes() => keys::forbidden(),
                "route-events/snapshot" => gw.traffic.routes(),
                _ => gw.traffic.subscribe(gw, access, parts),
            };
        }
        if resource == "limit" {
            let Ok(status) = access.status(gw).await else {
                return failure(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "gateway key budget unavailable",
                );
            };
            let mut response = json_response(StatusCode::OK, &status);
            response.headers_mut().insert(
                header::CACHE_CONTROL,
                http::HeaderValue::from_static("no-store"),
            );
            return response;
        }
        if parts.extensions.get::<Connection>() != Some(&Connection::Local) {
            return failure(StatusCode::FORBIDDEN, "local owner connection required");
        }
        if access.named() && !(resource == "quotas" && access.quotas) {
            return keys::forbidden();
        }
        let query = parts.uri.query().unwrap_or_default();
        return if resource == "route" {
            gw.route_status(query, agent).await
        } else {
            gw.directory(
                resource == "quotas",
                query,
                access.named().then_some(access.as_ref()),
            )
            .await
        };
    }
    let path = path.strip_prefix("v1/").unwrap_or(path);
    if path == "web/models" {
        if parts.method != Method::GET {
            return failure(StatusCode::METHOD_NOT_ALLOWED, "GET required");
        }
        let mut models = Vec::new();
        let mut statuses = BTreeMap::new();
        for provider in &gw.config.providers {
            if let Some(site) = provider.web_site {
                let status = *statuses.entry(site.model()).or_insert_with(|| {
                    gw.browsers
                        .login_status(&gw.root, site)
                        .unwrap_or("profile_error")
                });
                models.extend(provider.models.iter().filter(|model| !provider.delisted(model) && access.lists(gw,gw.routes[&format!("{}/{model}",provider.id)])).map(|model| {
                    json!({"id":format!("{}/{model}", provider.id), "object":"model", "owned_by":provider.id, "site":site, "status":status})
                }));
            }
        }
        let mut response = json_response(StatusCode::OK, &json!({"object":"list", "data":models}));
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            http::HeaderValue::from_static("no-store"),
        );
        return response;
    }
    if let Some(id) = path.strip_prefix("videos/") {
        if parts.method != Method::GET {
            return failure(StatusCode::METHOD_NOT_ALLOWED, "GET required");
        }
        return video::retrieve(gw, id, parts, body, access).await;
    }
    if parts.method == Method::GET {
        if path == "codex/models" {
            return codex_catalog::response(gw, access, parts.uri.query());
        }
        let client = client.map(|(id, _)| id).filter(|id| {
            gw.config.agent_windows.contains_key(*id)
                || crate::config::Compact::supports_policy(id)
                    && gw.config.compact_policy(id) == crate::config::Compact::Off
        });
        if path == "models" {
            if access.named() || client.is_some() {
                let data: Vec<_> = access
                    .catalog(gw)
                    .map(|(name, id)| Model {
                        id: name,
                        ..client_model(id, gw.routes[id], &gw.config, client)
                    })
                    .collect();
                return json_response(StatusCode::OK, &json!({"object":"list","data":data}));
            }
            return (
                [(header::CONTENT_TYPE, "application/json")],
                gw.models.clone(),
            )
                .into_response();
        }
        if path == "v1beta/models" {
            return json_response(
                StatusCode::OK,
                &json!({"models":access.catalog(gw).map(|(name,_)|gemini_model(name)).collect::<Vec<_>>()}),
            );
        }
        if let Some((is_gemini, id)) = path
            .strip_prefix("models/")
            .map(|id| (false, id))
            .or_else(|| path.strip_prefix("v1beta/models/").map(|id| (true, id)))
        {
            let Ok(decoded) = percent_encoding::percent_decode_str(id).decode_utf8() else {
                return failure(StatusCode::BAD_REQUEST, "invalid model ID encoding");
            };
            let id = access.original(decoded.as_ref());
            let route = match gw.resolve_for(id, access) {
                Some((route, Route::Disabled)) => {
                    return unavailable(route);
                }
                None => return unknown_model(id),
                Some((_, route)) => route,
            };
            if !access.allows(gw, *route) {
                return if is_gemini {
                    keys::denied(Api::Gemini(""))
                } else {
                    keys::forbidden()
                };
            }
            return if is_gemini {
                json_response(StatusCode::OK, &gemini_model(id))
            } else {
                json_response(
                    StatusCode::OK,
                    &client_model(id, *route, &gw.config, client),
                )
            };
        }
    }
    let mut path_model = None;
    let web_path = path
        .strip_prefix("web/")
        .filter(|path| matches!(*path, "chat/completions" | "responses" | "messages"));
    let web_only = web_path.is_some();
    let path = web_path.unwrap_or(path);
    let api = match path {
        "chat/completions"
        | "embeddings"
        | "rerank"
        | decision::DECISIONS
        | decision::SYSTEM_ONE
        | "images/generations"
        | "images/edits"
        | "audio/speech"
        | "audio/transcriptions"
        | "audio/translations"
        | video::CREATE => Api::Chat(path),
        "responses" | "responses/compact" => Api::Responses(path),
        "messages" | "messages/count_tokens" => Api::Messages(path),
        _ => match path
            .strip_prefix("v1beta/models/")
            .and_then(|p| p.rsplit_once(':'))
        {
            Some((m, action @ ("generateContent" | "streamGenerateContent" | "countTokens"))) => {
                let Ok(decoded) = percent_encoding::percent_decode_str(m).decode_utf8() else {
                    return failure(StatusCode::BAD_REQUEST, "invalid model ID encoding");
                };
                path_model = Some(decoded);
                Api::Gemini(action)
            }
            _ => return failure(StatusCode::NOT_FOUND, "unknown gateway endpoint"),
        },
    };
    if parts.method != Method::POST {
        return failure(StatusCode::METHOD_NOT_ALLOWED, "POST required");
    }
    let (bytes, permit) = match gw.read_body(body).await {
        Ok(input) => input,
        Err((status, msg)) => return failure(status, msg),
    };
    let streaming = keepalive::protocol(api).filter(|_| first_content::requested(api, &bytes));
    let keepalive = parts
        .headers
        .get("x-crabforge-keepalive")
        .is_some_and(|v| v == "true");
    if !web_only
        && let Some((api, format)) = streaming
        && let Ok(Selected { model, .. }) = selection(&bytes, api)
        && (keepalive
            || matches!(gw.resolve(&model), Some((_, Route::Model(target)))
                if gw.config.providers[target.provider].subscription() == Some(AccountSubscription::Codex)))
    {
        let gateway = gw.clone();
        let headers = parts.headers.clone();
        let access = access.clone();
        let send = async move {
            let caller = Caller::new(agent, &headers, access);
            let input = Inbound {
                api,
                path_model: None,
                headers: &headers,
                bytes,
                ollama: None,
                classifier: false,
                parent_budget: None,
                web_only,
            };
            forward(&gateway, &caller, input, permit).await
        };
        return keepalive::send(send, format, model).await;
    }
    let input = Inbound {
        api,
        path_model: path_model.as_deref(),
        headers: &parts.headers,
        bytes,
        ollama: None,
        classifier: false,
        parent_budget: None,
        web_only,
    };
    let response = forward(gw, caller, input, permit).await;
    if streaming.is_some() {
        keepalive::relay(response)
    } else {
        response
    }
}

struct Inbound<'a> {
    api: Api<'a>,
    path_model: Option<&'a str>,
    headers: &'a HeaderMap,
    bytes: Bytes,
    ollama: Option<ollama::Output>,
    classifier: bool,
    parent_budget: Option<Arc<keys::budget::Reservation>>,
    web_only: bool,
}

async fn forward(
    gw: &Gateway,
    caller: &Caller<'_>,
    mut input: Inbound<'_>,
    permit: Arc<OwnedSemaphorePermit>,
) -> Response {
    let conversation = if input.classifier {
        None
    } else {
        keys::traffic::conversation(
            caller,
            input.api,
            input.headers,
            &input.bytes,
            gw.provider_sessions,
        )
    };
    if !caller.access.masks(gw)
        || !gw.config.restore_redactions
        || input.api.format().is_none()
        || input.classifier
    {
        return dispatch_model(gw, caller, input, permit, conversation).await;
    }
    // Validate the original wire representation before any JSON rewrite can collapse duplicate fields.
    if input.path_model.is_none() && selection(&input.bytes, input.api).is_err() {
        return failure(StatusCode::BAD_REQUEST, "expected one string model field");
    }
    let Ok((masked, replacements)) = crate::redaction::reversible(
        &input.bytes,
        gw.token.value.as_bytes(),
        caller.agent.as_deref(),
        caller.affinity(),
    ) else {
        return failure(StatusCode::BAD_REQUEST, "could not mask request");
    };
    if let Some(masked) = masked {
        input.bytes = masked;
    }
    let response = dispatch_model(gw, caller, input, permit, conversation).await;
    replacements.restore(response)
}

async fn dispatch_model(
    gw: &Gateway,
    caller: &Caller<'_>,
    input: Inbound<'_>,
    permit: Arc<OwnedSemaphorePermit>,
    conversation: Option<[u8; 32]>,
) -> Response {
    let mut log = telemetry::RequestLog::new(gw, input.headers, input.api);
    let response = dispatch_logged(gw, caller, input, permit.clone(), conversation, &mut log).await;
    log.finish(response, permit)
}

async fn dispatch_logged(
    gw: &Gateway,
    caller: &Caller<'_>,
    input: Inbound<'_>,
    permit: Arc<OwnedSemaphorePermit>,
    conversation: Option<[u8; 32]>,
    request_id: &mut telemetry::RequestLog,
) -> Response {
    let Inbound {
        api,
        path_model,
        headers,
        bytes,
        ollama,
        classifier,
        parent_budget,
        web_only,
    } = input;
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let multipart = ollama.is_none()
        && content_type
            .split(';')
            .next()
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("multipart/form-data"));
    if multipart && caller.access.masks(gw) {
        return failure(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "request redaction requires a JSON body; multipart uploads are disabled",
        );
    }
    let upload = if multipart {
        if !matches!(
            api,
            Api::Chat(
                "audio/transcriptions" | "audio/translations" | "images/edits" | video::CREATE
            )
        ) {
            return failure(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "this endpoint expects JSON",
            );
        }
        match crate::media::Upload::parse(content_type, bytes.clone()).await {
            Ok(upload) => Some(upload),
            Err(e) => return failure(StatusCode::BAD_REQUEST, &e.to_string()),
        }
    } else {
        None
    };
    // Check model selection before redaction can normalize the request JSON.
    let mut tier_field = None;
    let (requested, mut range) = match (path_model, &upload) {
        (_, Some(form)) => (form.model.clone(), None),
        (Some(m), _) => (m.to_owned(), None),
        _ => match selection(&bytes, api) {
            Ok(selected) => {
                if api.format().is_some() || matches!(api, Api::Responses("responses/compact")) {
                    request_id.tier_asked = selected.tier;
                }
                tier_field = selected.field;
                (selected.model, Some(selected.range))
            }
            Err(_) => {
                return failure(
                    StatusCode::BAD_REQUEST,
                    "expected a JSON object with one string model field",
                );
            }
        },
    };
    let asked = if classifier || ollama.is_some() {
        requested.as_str()
    } else {
        caller.access.original(&requested)
    };
    let mut native_tier = request_id.tier_asked;
    let bytes = if caller.access.masks(gw)
        && (!gw.config.restore_redactions || api.format().is_none() || classifier)
    {
        match crate::redaction::apply(&bytes) {
            Ok(Some(body)) => {
                if range.is_some() {
                    let Ok(updated) = selection(&body, api) else {
                        return failure(StatusCode::BAD_REQUEST, "invalid redacted model field");
                    };
                    range = Some(updated.range);
                    native_tier = updated.tier;
                    tier_field = updated.field;
                }
                body
            }
            Ok(None) => bytes,
            Err(_) => {
                return failure(
                    StatusCode::BAD_REQUEST,
                    "request redaction requires valid JSON",
                );
            }
        }
    } else {
        bytes
    };
    // A classifier is chosen by the group's saved policy. An alias supplied
    // by a client must never substitute another target for that policy.
    let resolved = if classifier {
        gw.resolve(asked)
    } else {
        gw.resolve_for(asked, &caller.access)
    };
    let Some((route_id, route)) = resolved else {
        return unknown_model(asked);
    };
    if matches!(route, Route::Disabled) {
        return unavailable(route_id);
    }
    if !classifier && !caller.access.allows(gw, *route) {
        return keys::denied(api);
    }
    if !classifier
        && !matches!(
            api,
            Api::Messages("messages/count_tokens") | Api::Gemini("countTokens")
        )
    {
        request_id.ticket = match gw.traffic.start(caller, asked, conversation) {
            Ok(ticket) => Some(ticket),
            Err(refusal) => return refusal.response(api),
        };
    }
    if classifier {
        request_id.budget = parent_budget;
    } else if caller.access.named() {
        // A policy, key or budget may have changed while the client uploaded
        // the request. Check even callers that had no limits at authentication.
        use keys::budget::Admission;
        loop {
            if let Some(ticket) = &request_id.ticket
                && let Err(refusal) = ticket.wait(gw, &caller.access).await
            {
                return refusal.response(api);
            }
            let readings = keys::budget::readings(gw, &caller.access).await;
            let direct = if let Route::Model(target) = route {
                let p = &gw.config.providers[target.provider];
                let model = &p.models[target.model];
                Some((
                    format!("{}/{model}", p.id),
                    gw.config
                        .quote(p, model, request_id.billing)
                        .map(|q| q.for_input(bytes.len().div_ceil(4) as u64)),
                ))
            } else {
                None
            };
            match keys::budget::admit(
                &gw.key_queue,
                &gw.root,
                &caller.access,
                request_id.ticket.clone(),
                readings,
                bytes.len(),
                direct,
            )
            .await
            {
                Ok(Admission::Wait) => continue,
                Ok(Admission::Allowed(hold)) => {
                    request_id.budget = hold;
                    break;
                }
                Ok(Admission::Spent(limit)) => return limit.response(api, &caller.access.name),
                Err(e) if e.is::<keys::budget::Revoked>() => return keys::denied(api),
                Err(_) => {
                    return failure(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "gateway key budget unavailable",
                    );
                }
            }
        }
    }
    let group_id = match route {
        Route::Group { index, .. } if !classifier => Some(gw.group_ids[*index].as_str()),
        _ => None,
    };
    let explicit_web = match route {
        Route::Model(target) if !classifier => {
            let provider = &gw.config.providers[target.provider];
            (provider.web_site.is_some()
                && asked.split_once('/') == Some((&provider.id, &provider.models[target.model])))
            .then_some((target.provider, target.model))
        }
        _ => None,
    };
    if web_only && explicit_web.is_none() {
        return failure(
            StatusCode::BAD_REQUEST,
            "use a qualified browser model ID from GET /v1/web/models",
        );
    }
    let needs_group_rules = !web_only
        && (matches!(route, Route::Group { .. }) || !route.fallbacks(&gw.config).is_empty());
    let picks = if needs_group_rules {
        match gw.current_picks().await {
            Ok(picks) => picks,
            Err(e) => return failure(StatusCode::SERVICE_UNAVAILABLE, &e.to_string()),
        }
    } else {
        BTreeMap::new()
    };
    let pin = match accounts::Pin::read(gw, *route, &picks, headers) {
        Ok(pin) => pin,
        Err(msg) => return failure(StatusCode::BAD_REQUEST, msg),
    };
    if let Some(pin) = &pin
        && (!caller.access.allowed_provider(pin.provider)
            || caller
                .access
                .accounts(pin.provider)
                .is_some_and(|ids| !ids.contains_key(&pin.id)))
    {
        return keys::denied(api);
    }
    // Skip parsing prompt text on ordinary short turns. The estimator uses
    // four bytes per token and inspects only the text and tool payloads.
    let check_window = needs_group_rules
        && gw
            .smallest_window
            .is_some_and(|n| bytes.len() as u64 * 100 >= u64::from(n) * 4 * 95);
    let facts = api
        .format()
        .filter(|_| {
            !classifier
                && (check_window
                    || !gw.rules.is_empty()
                    || (caller.session.is_some()
                        && group_id
                            .and_then(|id| id.strip_prefix("group/"))
                            .is_some_and(|name| {
                                matches!(
                                    gw.config.group_affinity.get(name),
                                    Some(
                                        crate::config::GroupAffinity::Turn
                                            | crate::config::GroupAffinity::Auto
                                    )
                                )
                            }))
                    || !gw.config.group_classifiers.is_empty()
                    || caller
                        .access
                        .routing
                        .quota(None)
                        .is_some_and(crate::config::QuotaStrategy::needs_tokens)
                    || gw.config.group_quota.values().any(|m| m.needs_tokens()))
                && needs_group_rules
        })
        .and_then(|format| rules::Facts::read(format, &bytes, caller, headers));
    let paused = std::sync::atomic::AtomicBool::new(false);
    let session = if let Some(group) = group_id {
        match gw.group_session(group, caller, facts.as_ref()) {
            Ok(session) => session,
            Err(error) => return failure(StatusCode::SERVICE_UNAVAILABLE, error),
        }
    } else {
        None
    };
    let rate_limited = rate_limit::SkippedLimits::default();
    let budget = request_id.budget.clone();
    let routing = routing::RequestRoute {
        window_tokens: facts
            .as_ref()
            .filter(|_| check_window)
            .map_or(0, |f| f.tokens),
        billing: request_id.billing,
        budget: budget.as_deref(),
        api,
        access: &caller.access,
        pin: pin.as_ref(),
        picks: &picks,
        facts: facts.as_ref(),
        session: session.as_deref(),
        paused: &paused,
        rate_limited: &rate_limited,
        classifier,
        explicit_web,
        web_only,
    };
    let mut candidates = patience::Attempts::new(gw.candidates(
        *route,
        routing,
        classifier::Classification::new(&permit, &caller.access, budget.as_ref()),
    ));
    if !candidates.has_more().await {
        if let Some(limit) = budget.as_ref().and_then(|b| b.refusal()) {
            return limit.response(api, &caller.access.name);
        }
        if let Some(response) = rate_limited.response() {
            return response;
        }
        if session.as_ref().is_some_and(|s| s.pinned()) {
            return failure(
                StatusCode::SERVICE_UNAVAILABLE,
                "the session's route cannot serve this request",
            );
        }
        if paused.load(std::sync::atomic::Ordering::Relaxed) {
            return failure(
                StatusCode::SERVICE_UNAVAILABLE,
                "route group has no available unpaused member",
            );
        }
        return failure(
            StatusCode::BAD_REQUEST,
            "model has no endpoint for this protocol",
        );
    }
    let mut requested_stream = None;
    let scope = lanes::Scope::new(
        gw,
        &caller.access,
        request_id.ticket.as_deref(),
        conversation,
    );
    let context = patience::Context {
        gateway: gw,
        scope,
        caller,
        pin: pin.as_ref().map(|p| p.id.as_str()),
        session: session.as_deref(),
        group: group_id.is_some(),
    };
    while let Some(mut candidate) = candidates.next().await {
        let patience::Acquired {
            mut lane,
            account,
            plugin: prepared,
        } = match candidates.acquire(&context, &mut candidate).await {
            Ok(lane) => lane,
            Err(lanes::Refusal::Revoked) => return keys::denied(api),
            Err(reason) => {
                if candidates.advance().await {
                    continue;
                }
                return reason.response(api);
            }
        };
        let p = &gw.config.providers[candidate.target.provider];
        let model = &p.models[candidate.target.model];
        let api_limits = candidate.api_limits(gw);
        // Another in-flight request can extend the window after route planning.
        if rate_limited.skip(api_limits.and_then(|limits| limits.active(model))) {
            drop(lane);
            if candidates.advance().await {
                continue;
            }
            break;
        }
        let (bytes, range, native_tier) = if !classifier
            && ollama.is_none()
            && matches!(api, Api::Chat("chat/completions") | Api::Responses(_))
        {
            let edit = tier::decide(
                caller.access.service_tier,
                native_tier,
                asked,
                p,
                model,
                &candidate.destination,
            );
            let (body, pos, sent) = edit.apply(
                &bytes,
                range.as_ref().expect("OpenAI model"),
                tier_field.as_ref(),
                native_tier,
            );
            (body, Some(pos), sent)
        } else {
            (bytes.clone(), range.clone(), native_tier)
        };
        if caller.access.named() {
            let price = || {
                gw.config
                    .quote(p, model, request_id.billing)
                    .map(|q| q.for_input(bytes.len().div_ceil(4) as u64))
            };
            let decision = if let Some(budget) = &budget {
                budget
                    .select(&caller.access, &p.id, model, bytes.len(), price)
                    .await
            } else {
                keys::budget::check_unlimited(&gw.key_queue, &gw.root, &caller.access)
                    .await
                    .map(|()| None)
            };
            match decision {
                Ok(None) => (),
                Ok(Some(limit)) => {
                    drop(lane);
                    drop(prepared);
                    if candidates.advance().await {
                        continue;
                    }
                    return limit.response(api, &caller.access.name);
                }
                Err(e) if e.is::<keys::budget::Revoked>() => return keys::denied(api),
                Err(_) => {
                    return failure(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "gateway key budget unavailable",
                    );
                }
            }
        }
        let attempt = gw.begin_attempt(
            request_id,
            caller,
            asked,
            &candidate,
            session.clone(),
            lane.as_ref().map_or(0, |l| l.queued_ms),
        );
        let record = |status| attempt.record(status);
        let retry_candidate = (!classifier
            && api.format().is_some()
            && !candidate.patience().is_zero()
            && matches!(candidate.destination, Destination::Upstream(..)))
        .then(|| candidate.clone());
        let first_content_timeout = candidates.first_content(gw, &candidate);
        let destination = candidate.destination;
        let mut offline_key = None;
        let (mut url, mut native, mut translation) = match destination {
            Destination::Upstream(url, native, translation) => (url, native, translation),
            Destination::Offline(translation) => {
                let weights = p.offline_gguf.as_deref().expect("offline provider path");
                match gw.offline.connect(&p.id, model, Path::new(weights)).await {
                    Ok((url, key)) => {
                        offline_key = Some(key);
                        (url, Api::Chat("chat/completions"), translation)
                    }
                    Err(error) => {
                        record(503);
                        drop(lane);
                        if candidates.advance().await {
                            continue;
                        }
                        return failure(
                            StatusCode::SERVICE_UNAVAILABLE,
                            &format!("offline model: {error:#}"),
                        );
                    }
                }
            }
            Destination::SubscriptionPlugin(format) => {
                use crate::subscription_plugins::Answer;
                let plugin = p
                    .subscription_plugin
                    .as_deref()
                    .expect("subscription plugin route");
                let converted = translate::convert_request(
                    format,
                    Format::Chat,
                    &bytes,
                    model,
                    None,
                    matches!(api, Api::Gemini("streamGenerateContent")),
                    |input, output| {
                        effort::translate(
                            format,
                            Format::Chat,
                            input,
                            output,
                            model,
                            candidate.effort,
                            gw.config.model_levels(p, model),
                        )
                    },
                );
                let converted = match converted {
                    Ok(body) => body,
                    Err(error) => {
                        record(400);
                        return failure(StatusCode::BAD_REQUEST, &error.to_string());
                    }
                };
                let answer = match prepared.expect("subscription selection") {
                    Err((status, message)) => Ok(Answer::Rejected(status, message)),
                    Ok(plan) => {
                        if plan.drain {
                            attempt.drain_provider(gw, &caller.access, &p.id, model);
                        }
                        plan.answer(
                            scope.for_attempt(&attempt, converted.tier),
                            plugin,
                            model,
                            &converted.body,
                            converted.stream,
                            lane.map(|l| (account, l)),
                        )
                        .await
                    }
                };
                let response = match answer {
                    Ok(Answer::Capacity(reason)) => {
                        let response = reason.response(api);
                        record(response.status().as_u16());
                        if !matches!(reason, lanes::Refusal::Revoked) && candidates.advance().await
                        {
                            continue;
                        }
                        return response;
                    }
                    Ok(Answer::Reply(response, measurement)) => {
                        let response =
                            attempt.measure(gw, candidate.target, response, measurement, None);
                        if format != Format::Chat {
                            translate::convert_reply(
                                response,
                                Format::Chat,
                                format,
                                asked,
                                converted.stream,
                                permit.clone(),
                            )
                            .await
                            .unwrap_or_else(|error| {
                                failure(StatusCode::BAD_GATEWAY, &error.to_string())
                            })
                        } else if let Some(out) = ollama {
                            out.convert(response).await.unwrap_or_else(|error| {
                                failure(StatusCode::BAD_GATEWAY, &error.to_string())
                            })
                        } else {
                            upstream_response(response, permit.clone())
                        }
                    }
                    Ok(Answer::Rejected(status, message)) => failure(status, &message),
                    Ok(Answer::AntigravityRejected {
                        rejection,
                        before_submit,
                    }) => {
                        if before_submit
                            && rejection
                                == crate::antigravity_subscription::Rejection::UnsupportedLocation
                            && candidates.has_more().await
                        {
                            record(400);
                            continue;
                        }
                        antigravity_failure(rejection)
                    }
                    Ok(Answer::Unavailable {
                        status,
                        retry_after,
                    }) => {
                        record(status.as_u16());
                        if candidates.advance().await {
                            continue;
                        }
                        let mut response = failure(
                            status,
                            "no subscription account is available for this model",
                        );
                        if let Some(seconds) = retry_after {
                            response
                                .headers_mut()
                                .insert(header::RETRY_AFTER, seconds.into());
                        }
                        return response;
                    }
                    Err(error) => failure(StatusCode::BAD_GATEWAY, &format!("{error:#}")),
                };
                record(response.status().as_u16());
                return response;
            }
            Destination::Conversation(conversation, format) => {
                let levels = gw.config.model_levels(p, model);
                let codex = conversation == Conversation::Subscription(AccountSubscription::Codex);
                let converted;
                let body = if format == Format::Chat {
                    bytes.as_ref()
                } else {
                    converted = match translate::convert_request(
                        format,
                        Format::Chat,
                        &bytes,
                        asked,
                        None,
                        matches!(api, Api::Gemini("streamGenerateContent")),
                        |input, output| {
                            if codex && !levels.is_empty() {
                                effort::translate(
                                    format,
                                    Format::Chat,
                                    input,
                                    output,
                                    model,
                                    candidate.effort,
                                    levels,
                                )?;
                            }
                            Ok(())
                        },
                    ) {
                        Ok(body) => body,
                        Err(e) => return failure(StatusCode::BAD_REQUEST, &e.to_string()),
                    };
                    &converted.body
                };
                let prompt = if codex {
                    WebPrompt::parse_codex(body)
                } else {
                    WebPrompt::parse(body)
                };
                let prompt = match prompt {
                    Ok(mut prompt) => {
                        if requested != asked {
                            prompt.set_model(asked);
                        }
                        prompt
                    }
                    Err(e) => {
                        record(400);
                        return failure(StatusCode::BAD_REQUEST, &e.to_string());
                    }
                };
                let stream = prompt.stream();
                let session = caller
                    .affinity()
                    .map(|id| (caller.agent.as_deref().unwrap_or(""), id));
                let attempt = Arc::new(attempt);
                if let Some(lane) = &lane
                    && let Err(reason) = lane.submit(model)
                {
                    let response = reason.response(api);
                    attempt.record(response.status().as_u16());
                    return response;
                }
                if let Some(tier) = prompt.service_tier().and_then(crate::usage::outcome::tier) {
                    attempt.sent(Some(tier));
                }
                let convert = async |response: Result<Response>,
                                     ollama: Option<ollama::Output>,
                                     lane| {
                    attempt.hold(lane);
                    let response = response.map(|response| {
                        attempt.measure(gw, candidate.target, response, None, None)
                    });
                    match response {
                        Ok(resp) if format != Format::Chat => translate::convert_reply(
                            resp,
                            Format::Chat,
                            format,
                            asked,
                            stream,
                            permit.clone(),
                        )
                        .await
                        .unwrap_or_else(|e| failure(StatusCode::BAD_GATEWAY, &e.to_string())),
                        Ok(resp) => match ollama {
                            Some(out) => out.convert(resp).await.unwrap_or_else(|e| {
                                failure(StatusCode::BAD_GATEWAY, &e.to_string())
                            }),
                            None => resp,
                        },
                        Err(e) if codex => {
                            failure(crate::codex_subscription::status(&e), &format!("{e:#}"))
                        }
                        Err(e) => match e
                            .downcast_ref::<crate::antigravity_subscription::Rejection>()
                        {
                            Some(rejection) => antigravity_failure(*rejection),
                            None => failure(crate::webchat::error_status(&e), &format!("{e:#}")),
                        },
                    }
                };
                let response = match conversation {
                    Conversation::Web(site) => {
                        let browser = match gw
                            .browsers
                            .start_turn(&gw.root, site, &p.id, model, session, &prompt)
                            .await
                        {
                            Ok(browser) => browser,
                            Err(error) => {
                                attempt.record(crate::webchat::error_status(&error).as_u16());
                                if crate::webchat::can_fallback(&error)
                                    && candidates.fallback(&mut lane).await
                                {
                                    continue;
                                }
                                return convert(Err(error), ollama, lane).await;
                            }
                        };
                        let attempt = attempt.clone();
                        let response = prompt
                            .answer(browser, permit.clone(), move |status| {
                                attempt.record(status)
                            })
                            .await;
                        return convert(response, ollama, lane).await;
                    }
                    Conversation::Subscription(AccountSubscription::Codex) => {
                        let effort = prompt
                            .reasoning_effort()
                            .and_then(|requested| {
                                effort::subscription(requested, candidate.effort, levels)
                            })
                            .map(str::to_owned);
                        let request = crate::codex_subscription::Request {
                            root: gw.root.clone(),
                            provider: p.id.clone(),
                            model: model.to_owned(),
                            session: session.map(|(client, id)| (client.to_owned(), id.to_owned())),
                            effort,
                        };
                        let attempt = attempt.clone();
                        let response = gw
                            .subscriptions
                            .answer(request, prompt, permit.clone(), move |status| {
                                attempt.record(status);
                            })
                            .await;
                        if response
                            .as_ref()
                            .is_err_and(|error| error.is::<crate::codex_subscription::Busy>())
                            && candidates.fallback(&mut lane).await
                        {
                            continue;
                        }
                        return convert(response, ollama, lane).await;
                    }
                    Conversation::Subscription(AccountSubscription::Antigravity) => {
                        gw.antigravity
                            .answer(&gw.root, &p.id, model, session, prompt)
                            .await
                    }
                };
                let response = convert(response, ollama, lane).await;
                attempt.record(response.status().as_u16());
                // The backend may already have submitted the turn when it failed.
                return response;
            }
        };
        let converted = if let Some((from, to)) = translation {
            match translate::convert_request(
                from,
                to,
                &bytes,
                model,
                if to == Format::Messages {
                    let info = candidate.target.protocols;
                    info.max_output_tokens()
                        .or_else(|| info.context_window().map(|n| n.min(16_384)))
                } else {
                    None
                },
                matches!(api, Api::Gemini("streamGenerateContent")),
                |input, output| {
                    effort::translate(
                        from,
                        to,
                        input,
                        output,
                        model,
                        candidate.effort,
                        gw.config.model_levels(p, model),
                    )
                },
            ) {
                Ok(body) => {
                    if body.stream && to == Format::Gemini {
                        url = Api::Gemini("streamGenerateContent")
                            .url(p, model)
                            .expect("validated Gemini endpoint");
                    }
                    Some(body)
                }
                Err(e) => {
                    // Go can translate on its side when the incoming protocol has
                    // features the converter cannot represent.
                    if crate::opencode::Console::request(&url) == Some(crate::opencode::Console::Go)
                        && let Some(direct) = api.provider_url(p, model, false)
                        && crate::opencode::Console::request(&direct)
                            == Some(crate::opencode::Console::Go)
                    {
                        url = direct;
                        native = api;
                        translation = None;
                        None
                    } else {
                        record(400);
                        drop(lane);
                        if candidates.advance().await {
                            continue;
                        }
                        return failure(StatusCode::BAD_REQUEST, &e.to_string());
                    }
                }
            }
        } else {
            None
        };
        let mut ark_drawing = None;
        let mut modelscope_drawing = None;
        let mut drawing_body = None;
        if let Api::Chat(path @ ("images/generations" | "images/edits")) = api
            && matches!(native, Api::Chat("images/generations"))
        {
            let edit = path == "images/edits";
            let prepared = if ark::host(&url) {
                ark::Drawing::prepare(model, &bytes, upload.as_ref(), edit).map(|(body, draw)| {
                    ark_drawing = Some(draw);
                    drawing_body = Some(body);
                })
            } else if modelscope::host(&url) {
                modelscope::Drawing::prepare(model, &bytes, upload.as_ref(), edit).map(
                    |(body, draw)| {
                        modelscope_drawing = Some(draw);
                        drawing_body = Some(body);
                    },
                )
            } else {
                Ok(())
            };
            if let Err(error) = prepared {
                record(400);
                drop(lane);
                if candidates.advance().await {
                    continue;
                }
                return failure(StatusCode::BAD_REQUEST, &error.to_string());
            }
        }
        let media = match (api, native) {
            (
                Api::Chat(path @ ("images/generations" | "images/edits")),
                Api::Chat(minimax::IMAGE),
            ) => minimax::request(model, &bytes, upload.as_ref(), path == "images/edits")
                .map(|(body, format)| Some((body, media::Reply::MiniMaxImage(format)))),
            (Api::Chat("audio/speech"), Api::Gemini(_)) => speech::Speech::gemini(&bytes)
                .map(|speech| Some((speech.body, media::Reply::GeminiSpeech(speech.format)))),
            (
                Api::Chat(path @ ("images/generations" | "images/edits")),
                Api::Chat(dashscope::MULTIMODAL),
            ) => dashscope::ImageRequest::read(
                model,
                &bytes,
                upload.as_ref(),
                path == "images/edits",
            )
            .map(|image| {
                Some((
                    image.body,
                    media::Reply::DashScopeImage {
                        inline: image.inline,
                    },
                ))
            }),
            (Api::Chat("audio/speech"), Api::Chat(dashscope::SPEECH)) => {
                dashscope::audio::speech(model, &bytes)
                    .map(|(body, format)| Some((body, media::Reply::DashScopeAudio(format))))
            }
            (
                Api::Chat(path @ ("audio/transcriptions" | "audio/translations")),
                Api::Chat(dashscope::MULTIMODAL),
            ) => dashscope::audio::transcription(
                model,
                upload.as_ref(),
                path == "audio/translations",
            )
            .map(|(body, format)| Some((body, media::Reply::DashScopeAudio(format)))),
            _ => Ok(None),
        };
        let (media_body, media_reply) = match media {
            Ok(media) => media.unzip(),
            Err(error) => {
                record(400);
                drop(lane);
                if candidates.advance().await {
                    continue;
                }
                return failure(StatusCode::BAD_REQUEST, &error.to_string());
            }
        };
        let video_kind = matches!(api, Api::Chat(video::CREATE))
            .then(|| media::video::Kind::for_create_url(p, &url));
        let video_body = if let Some(kind) = video_kind {
            match kind.request(model, &bytes, upload.as_ref()) {
                Ok(body) => body,
                Err(error) => {
                    record(400);
                    drop(lane);
                    if candidates.advance().await {
                        continue;
                    }
                    return failure(StatusCode::BAD_REQUEST, &error.to_string());
                }
            }
        } else {
            None
        };
        let media_body = media_body.or(drawing_body).or(video_body);
        let vercel_evaluation =
            matches!(native, Api::Chat(decision::SYSTEM_ONE)) && decision::vercel_evaluation(&url);
        let workers_ai =
            matches!(native, Api::Chat(decision::SYSTEM_ONE)) && decision::workers_ai(&url);
        let (decision_body, decision_reply) = match (api, native) {
            (Api::Chat(path @ (decision::DECISIONS | decision::SYSTEM_ONE)), native)
                if vercel_evaluation
                    || workers_ai
                    || !matches!(native, Api::Chat(action) if action == path) =>
            {
                let gemini = matches!(native, Api::Gemini(decision::DECISIONS));
                match decision::request(path, model, &bytes, &url, gemini) {
                    Ok((body, reply)) => (Some(body), Some(reply)),
                    Err(error) => {
                        record(400);
                        drop(lane);
                        if candidates.advance().await {
                            continue;
                        }
                        return failure(StatusCode::BAD_REQUEST, &format!("{error:#}"));
                    }
                }
            }
            _ => (None, None),
        };
        let rewritten = candidate
            .effort
            .zip(api.format())
            .filter(|_| translation.is_none())
            .and_then(|(effort, format)| {
                effort::rewrite(
                    format,
                    &bytes,
                    model,
                    range.is_some() && &requested != model,
                    effort,
                    gw.config.model_levels(p, model),
                )
            });
        let vertex_body = if p.endpoints.vertex.is_some()
            && let Api::Messages(path) = native
        {
            let data = converted.as_ref().map_or_else(
                || rewritten.as_deref().unwrap_or(&bytes),
                |body| body.body.as_slice(),
            );
            match crate::vertex::claude_body(&mut url, model, path == "messages/count_tokens", data)
            {
                Ok(body) => Some(body),
                Err(e) => {
                    record(400);
                    return failure(StatusCode::BAD_REQUEST, &e.to_string());
                }
            }
        } else {
            None
        };
        let mut request = Request::post(url.as_str());
        if crate::config::kimi_code(&url) {
            request = request.header(header::USER_AGENT, crate::USER_AGENT);
        }
        if video_kind == Some(media::video::Kind::DashScope) {
            request = request.header("x-dashscope-async", "enable");
        }
        if vercel_evaluation {
            request = request
                .header("ai-gateway-protocol-version", "0.0.1")
                .header("ai-gateway-auth-method", "api-key")
                .header("ai-model-id", model)
                .header("ai-evaluation-model-specification-version", "4");
        }
        if matches!(native, Api::Chat(decision::SYSTEM_ONE)) && ark::host(&url) {
            request = request.header("ark-beta-systemone-api", "true");
        }
        if crate::opencode::Console::request(&url).is_some() && native.format().is_some() {
            let seed = if caller.access.named() {
                caller.affinity()
            } else {
                headers
                    .get("x-opencode-session")
                    .and_then(|v| v.to_str().ok())
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .or(caller.session)
            };
            let key = gw.token.value.as_str();
            let seed_key = if gw.token.accept_legacy {
                key.strip_prefix(crate::config::GATEWAY_KEY_PREFIX)
                    .unwrap_or(key)
            } else {
                key
            };
            request = crate::opencode::conversation(request, seed, &bytes, seed_key);
        }
        if upload.is_none() || media_body.is_some() {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
        for h in [
            "accept",
            "anthropic-version",
            "anthropic-beta",
            "openai-beta",
        ] {
            if translation.is_none()
                && media_body.is_none()
                && decision_body.is_none()
                && ollama.is_none()
                && let Some(value) = headers.get(h)
            {
                request = request.header(h, value);
            }
        }
        if matches!(native, Api::Messages(_))
            && (translation.is_some() || !headers.contains_key("anthropic-version"))
        {
            request = request.header("anthropic-version", "2023-06-01");
        }
        let key = if p.key_env.is_empty() {
            offline_key
        } else {
            let Ok(Some(key)) = crate::config::provider_key(&gw.root, &p.key_env) else {
                record(503);
                drop(lane);
                if candidates.advance().await {
                    continue;
                }
                return failure(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "provider API key is unavailable",
                );
            };
            Some(key)
        };
        if let Some(grants) = caller.access.accounts(candidate.target.provider)
            && key
                .as_deref()
                .is_none_or(|key| !grants.contains_key(&accounts::key_id(gw, key)))
        {
            record(403);
            return keys::denied(api);
        }
        if let Some(pin) = &pin
            && key
                .as_deref()
                .is_none_or(|k| pin.id != accounts::key_id(gw, k))
        {
            record(403);
            return failure(
                StatusCode::FORBIDDEN,
                "provider credential does not match the requested account",
            );
        }
        let client = lanes::Client {
            scope: scope.for_attempt(
                &attempt,
                converted.as_ref().map_or(native_tier, |body| body.tier),
            ),
            lease: lane.as_deref().expect("HTTP upstream lease"),
            model,
        };
        if !p.key_env.is_empty()
            && key
                .as_deref()
                .is_none_or(|k| !client.lease.matches_key(&accounts::key_id(gw, k)))
        {
            record(503);
            return failure(
                StatusCode::SERVICE_UNAVAILABLE,
                "provider credential changed during selection",
            );
        }
        if workers_ai {
            match gw.workers_accounts[candidate.target.provider]
                .run_url(&url, model, &client, key.as_deref())
                .await
            {
                Ok(run_url) => {
                    url = run_url;
                    request = request.uri(url.as_str());
                }
                Err(error) => {
                    if let Some(reason) = error.downcast_ref::<lanes::Refusal>() {
                        let response = reason.response(api);
                        record(response.status().as_u16());
                        return response;
                    }
                    record(502);
                    drop(lane);
                    if candidates.advance().await {
                        continue;
                    }
                    return failure(StatusCode::BAD_GATEWAY, &error.to_string());
                }
            }
        }
        let video = if let Some(kind) = video_kind {
            match video::signer(gw, p, &url, key.as_deref(), &caller.access.id).await {
                Ok(signer) => Some((kind, signer)),
                Err(_) => {
                    record(500);
                    return failure(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "could not load the video job signing key",
                    );
                }
            }
        } else {
            None
        };
        let mut meter = None;
        if let Some(key) = key {
            if !p.key_env.is_empty() {
                meter = attempt.provider_key(gw, candidate.target.provider, &key);
            }
            let protocol = match native {
                Api::Gemini(_) => "gemini",
                Api::Messages(_) => "anthropic",
                _ => "openai",
            };
            request = if p.remote_gateway {
                request.header("x-api-key", key)
            } else if p.endpoints.vertex.is_some() {
                request.header("x-goog-api-key", key)
            } else {
                crate::config::authenticate(request, &url, protocol, &key, p.endpoints.auth_header)
            };
        } else if let Some(v) = &p.endpoints.vertex {
            match gw.vertex_tokens[&p.id].token(v).await {
                Ok(token) => {
                    request = request.header(header::AUTHORIZATION, format!("Bearer {token}"))
                }
                Err(e) => {
                    record(503);
                    drop(lane);
                    if candidates.advance().await {
                        continue;
                    }
                    return failure(StatusCode::SERVICE_UNAVAILABLE, &e.to_string());
                }
            }
        }
        let stream = converted.as_ref().is_some_and(|body| body.stream);
        let parts = if let Some(body) = vertex_body {
            vec![body.into()]
        } else if let Some(body) = media_body.or(decision_body) {
            vec![body]
        } else if let Some(upload) = &upload {
            request = request.header(header::CONTENT_TYPE, &upload.content_type);
            match upload.body(model) {
                Ok(parts) => parts,
                Err(e) => {
                    record(400);
                    return failure(StatusCode::BAD_REQUEST, &e.to_string());
                }
            }
        } else if let Some(converted) = converted {
            vec![converted.body.into()]
        } else if let Some(rewritten) = rewritten {
            vec![rewritten]
        } else {
            match &range {
                Some(r) if &requested != model => {
                    let wire = Bytes::from(nextjson::to_vec(model).expect("string serialization"));
                    vec![bytes.slice(..r.start), wire, bytes.slice(r.end..)]
                }
                _ => vec![bytes.clone()],
            }
        };
        let length: usize = parts.iter().map(Bytes::len).sum();
        let first_content = first_content_timeout.zip(native.format()).filter(|_| {
            *requested_stream.get_or_insert_with(|| first_content::requested(api, &bytes))
        });
        let metered = native.format().is_some()
            || matches!(
                native,
                Api::Chat("embeddings" | "rerank") | Api::Responses("responses/compact")
            );
        let mut measurement = meter.filter(|_| metered).and_then(|m| m.begin(model));
        let send = async {
            let mut request = request.header(header::CONTENT_LENGTH, length).body(parts)?;
            let upstream = if let Some(drawing) = ark_drawing {
                drawing.send(&client, request).await
            } else if let Some(drawing) = modelscope_drawing {
                drawing.send(&client, request, &gw.modelscope_queues).await
            } else if matches!(native, Api::Messages(_))
                && !p.key_env.is_empty()
                && p.endpoints.vertex.is_none()
                && !p.remote_gateway
            {
                let learned = &gw.anthropic_auth[candidate.target.provider];
                let unknown = learned.get().is_none();
                let result = crate::anthropic_auth::send(&client, request, learned).await;
                if unknown && let Some(&mode) = learned.get() {
                    let _ = crate::config::remember_auth(&gw.root, p, mode);
                }
                result
            } else {
                crate::bedrock::authenticate(&mut request, &url, &p.key_env)?;
                client.send(request).await
            }?;
            let upstream = match video_kind {
                Some(kind) => video::business_status(kind, upstream).await?,
                None => upstream,
            };
            match first_content {
                Some((_, format)) => first_content::wait(upstream, format).await,
                None => Ok(upstream),
            }
        };
        let result = if let Some((wait, _)) = first_content {
            match tokio::time::timeout(wait, send).await {
                Ok(result) => result,
                Err(_) => {
                    record(StatusCode::GATEWAY_TIMEOUT.as_u16());
                    continue;
                }
            }
        } else {
            send.await
        };
        let upstream = match result {
            Ok(resp) => resp,
            Err(error) if error.is::<lanes::Refusal>() => {
                let response = error.downcast::<lanes::Refusal>().unwrap().response(api);
                record(response.status().as_u16());
                return response;
            }
            Err(_) => {
                record(502);
                drop(lane);
                if candidates.advance().await {
                    continue;
                }
                return failure(StatusCode::BAD_GATEWAY, "upstream transport failed");
            }
        };
        let status = upstream.status();
        if metered {
            attempt.received(p.remote_gateway, &url, upstream.headers());
        }
        if status.is_client_error()
            && status != StatusCode::REQUEST_TIMEOUT
            && let Some(m) = measurement.take()
        {
            m.rejected();
        }
        if status == StatusCode::TOO_MANY_REQUESTS
            && let Some(limits) = api_limits
        {
            limits.observe(model, upstream.headers());
        }
        if !status.is_success() {
            let mut upstream = upstream;
            if status == StatusCode::TOO_MANY_REQUESTS
                || status.is_server_error()
                || status == StatusCode::REQUEST_TIMEOUT && retry_candidate.is_some()
            {
                if patience::retryable(status) {
                    upstream = candidates.observe(retry_candidate, upstream).await;
                }
                if candidates.fallback(&mut lane).await {
                    record(status.as_u16());
                    continue;
                }
                if let Some(retry_at) = candidates.replan() {
                    record(status.as_u16());
                    drop(upstream);
                    drop(lane);
                    tokio::time::sleep_until(retry_at).await;
                    continue;
                }
            }
            gw.quotas[candidate.target.provider].traffic(model).add(1);
            attempt.hold(lane);
            record(status.as_u16());
            return upstream_response(upstream, permit.clone());
        }
        if let Some((kind, signer)) = video {
            let response = video::created(
                upstream,
                &signer,
                p,
                model,
                kind,
                group_id.filter(|_| caller.access.named()),
            )
            .await;
            attempt.hold(lane);
            record(response.status().as_u16());
            return response;
        }
        let upstream = if metered {
            attempt.measure(gw, candidate.target, upstream, measurement, Some(&url))
        } else {
            gw.quotas[candidate.target.provider].traffic(model).add(1);
            upstream
        };
        let response = if let Some((to, from)) = translation {
            translate::convert_reply(upstream, from, to, asked, stream, permit.clone()).await
        } else if let Some(reply) = media_reply {
            reply.convert(upstream, &url, &client).await
        } else if let Some(reply) = decision_reply {
            reply.convert(upstream, asked).await
        } else {
            Ok(upstream_response(upstream, permit.clone()))
        };
        let response = match (response, &ollama) {
            (Ok(resp), Some(out)) => out.clone().convert(resp).await,
            (result, _) => result,
        };
        let response = match response {
            Ok(r) => r,
            Err(error) if error.is::<lanes::Refusal>() => {
                let response = error.downcast::<lanes::Refusal>().unwrap().response(api);
                record(response.status().as_u16());
                return response;
            }
            Err(error) => {
                record(502);
                drop(lane);
                if candidates.advance().await {
                    continue;
                }
                return failure(StatusCode::BAD_GATEWAY, &error.to_string());
            }
        };
        record(response.status().as_u16());
        if matches!(native, Api::Chat(minimax::IMAGE))
            && response.status() == StatusCode::TOO_MANY_REQUESTS
            && candidates.fallback(&mut lane).await
        {
            continue;
        }
        attempt.hold(lane);
        return response;
    }
    rate_limited
        .response()
        .unwrap_or_else(|| failure(StatusCode::BAD_GATEWAY, "no upstream available"))
}

fn upstream_response(upstream: Response, permit: impl Send + 'static) -> Response {
    let mut response = Response::builder().status(upstream.status());
    for h in [
        "content-type",
        "content-encoding",
        "content-range",
        "accept-ranges",
        "retry-after",
        "x-request-id",
        "request-id",
    ] {
        if let Some(v) = upstream.headers().get(h) {
            response = response.header(h, v);
        }
    }
    let body = upstream.into_body().into_data_stream().map(move |chunk| {
        let _keep = &permit;
        chunk
    });
    response
        .body(Body::from_stream(body))
        .expect("validated upstream headers")
}

impl Gateway {
    async fn read_body(
        &self,
        body: impl Future<Output = Result<Bytes>>,
    ) -> std::result::Result<(Bytes, Arc<OwnedSemaphorePermit>), (StatusCode, &'static str)> {
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| (StatusCode::TOO_MANY_REQUESTS, "gateway is busy"))?;
        let bytes = tokio::time::timeout(Duration::from_secs(30), body)
            .await
            .map_err(|_| (StatusCode::REQUEST_TIMEOUT, "request body timed out"))?
            .map_err(|_| {
                (
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "request exceeds 8 MiB or could not be read",
                )
            })?;
        Ok((bytes, Arc::new(permit)))
    }

    pub(crate) fn attempts(&self) -> (Vec<Attempt>, Vec<Attempt>) {
        self.active.snapshot(&self.history)
    }
}

pub fn status_text(status: u16) -> &'static str {
    courierust::courierust_http::StatusCode::from_u16(status)
        .canonical_reason()
        .unwrap_or("Unknown status")
}

#[cfg(test)]
mod console_test;

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn minimax_images_use_the_regional_native_endpoint() -> Result<()> {
        for (base, model, host) in [
            ("https://api.minimax.io/v1", "image-01", "api.minimax.io"),
            (
                "https://api.minimaxi.com/anthropic",
                "image-01-live",
                "api.minimaxi.com",
            ),
        ] {
            let p: Provider = nextjson::from_value(
                json!({"id":"draw","models":[model],"endpoints":{"anthropic":base}}),
            )
            .map_err(anyhow::Error::msg)?;
            for path in ["images/generations", "images/edits"] {
                let Some(Destination::Upstream(url, Api::Chat(minimax::IMAGE), None)) =
                    Api::Chat(path).destination(&p, model)
                else {
                    panic!("missing MiniMax destination for {path}");
                };
                assert_eq!(url.host_str(), Some(host));
                assert_eq!(url.path(), "/v1/image_generation");
            }
            assert!(
                Api::Chat("chat/completions")
                    .destination(&p, model)
                    .is_none()
            );
            assert!(NativeProtocols::model(&p, model).endpoints().is_empty());
        }
        let relay: Provider = nextjson::from_value(json!({"id":"relay","models":["image-01"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}))
            .map_err(anyhow::Error::msg)?;
        assert!(matches!(
            Api::Chat("images/edits").destination(&relay, "image-01"),
            Some(Destination::Upstream(_, Api::Chat("images/edits"), None))
        ));
        Ok(())
    }

    #[test]
    fn selection_locates_only_the_top_level_model_literal() {
        let bytes = br#"{ "extra": {"model": "nested"}, "mo\u0064el":  "x\u002fy" , "tail": [1] }"#;
        let api = Api::Chat("chat/completions");
        let Selected { model, range, .. } = selection(bytes, api).unwrap();
        assert_eq!(model, "x/y");
        assert_eq!(&bytes[range], br#""x\u002fy""#);
        let body = br#"{"speed":"fast","model":"m","service_\u0074ier":"auto","metadata":{"service_tier":"priority"}}"#;
        assert_eq!(selection(body, api).unwrap().tier, Some("auto"));
        assert_eq!(
            selection(body, Api::Messages("messages")).unwrap().tier,
            Some("fast")
        );
        assert_eq!(
            selection(br#"{"model":"m","service_tier":"private"}"#, api)
                .unwrap()
                .tier,
            None
        );
        for invalid in [
            r#"{"model":"x","model":"y"}"#,
            r#"{"model":1}"#,
            r#"{"model":"x",}"#,
            r#"{"model":"x"} []"#,
            r#"{"fields":{"model":"x"}}"#,
        ] {
            assert!(selection(invalid.as_bytes(), api).is_err(), "{invalid}");
        }
    }

    #[test]
    fn relay_routes_use_the_incoming_protocol_or_the_advertised_native_api() -> Result<()> {
        let p: Provider = nextjson::from_value(json!({"id":"relay","models":[],
        "endpoints":{"chat":"http://localhost/v1","responses":"http://localhost/v1","anthropic":"http://localhost"},
        "model_protocols":{
            "mixed":{"native_endpoints":[]},
            "picked":{"native_endpoints":["/v1/messages","/v1/responses"],"preferred_endpoint":"/v1/messages"},
            "text":{"native_endpoints":["/v1/chat/completions"]}
        }})).map_err(anyhow::Error::msg)?;
        for (model, api, expected, conversion) in [
            (
                "legacy",
                Api::Chat("chat/completions"),
                "/v1/chat/completions",
                None,
            ),
            ("mixed", Api::Responses("responses"), "/v1/responses", None),
            ("picked", Api::Responses("responses"), "/v1/responses", None),
            (
                "picked",
                Api::Chat("chat/completions"),
                "/v1/messages",
                Some((Format::Chat, Format::Messages)),
            ),
            (
                "text",
                Api::Messages("messages"),
                "/v1/chat/completions",
                Some((Format::Messages, Format::Chat)),
            ),
            ("picked", Api::Chat("embeddings"), "/v1/embeddings", None),
        ] {
            let Some(Destination::Upstream(url, _, converted)) = api.destination(&p, model) else {
                panic!("missing relay route for {model}")
            };
            assert_eq!(url.path(), expected);
            assert_eq!(converted, conversion);
        }
        Ok(())
    }

    #[test]
    fn console_routes_by_plan_and_preserves_custom_endpoints() -> Result<()> {
        for (base, mini, gemini) in [
            (
                "https://opencode.ai/zen/v1",
                "/zen/v1/chat/completions",
                "gemini-3-flash",
            ),
            (
                "https://opencode.ai/inference/go/openai/v1",
                "/inference/go/anthropic/v1/messages",
                "gemini-4-argon",
            ),
        ] {
            let mut p: Provider = nextjson::from_value(
                json!({"id":"my-console","models":[],"endpoints":{"chat":base}}),
            )
            .map_err(anyhow::Error::msg)?;
            crate::opencode::Console::fill_missing(&mut p.endpoints);
            let api = Api::Chat("chat/completions");
            let endpoint = |model| -> (Url, Option<(Format, Format)>) {
                let Some(Destination::Upstream(url, _, translation)) = api.destination(&p, model)
                else {
                    panic!("missing endpoint for {model}")
                };
                (url, translation)
            };
            let (url, translation) = endpoint("minimax-m2.7");
            assert_eq!(url.path(), mini);
            assert_eq!(translation.is_some(), base.contains("/go/"));
            let (url, translation) = endpoint("gpt-6-luna");
            assert!(url.path().ends_with("/openai/v1/responses"));
            assert_eq!(translation, Some((Format::Chat, Format::Responses)));
            let (url, translation) = endpoint(gemini);
            assert!(
                url.path()
                    .ends_with(&format!("/google/v1beta/models/{gemini}:generateContent"))
            );
            assert_eq!(translation, Some((Format::Chat, Format::Gemini)));
            assert!(Api::Gemini("countTokens").url(&p, "glm-5.3").is_none());
            assert!(
                Api::Gemini("generateContent")
                    .url(&p, "new-model")
                    .is_none()
            );
            assert_eq!(endpoint("new-model").1, None);
            p.endpoints.anthropic = "https://relay.example/own".into();
            crate::opencode::Console::fill_missing(&mut p.endpoints);
            assert_eq!(
                Api::Messages("messages")
                    .url(&p, "minimax-m2.7")
                    .unwrap()
                    .as_str(),
                "https://relay.example/own/v1/messages"
            );
        }
        Ok(())
    }

    #[test]
    fn bedrock_chooses_the_models_native_api_before_translation() -> Result<()> {
        let preset = nextjson::from_str::<Vec<nextjson::Value>>(crate::config::PRESETS)
            .map_err(anyhow::Error::msg)?
            .into_iter()
            .find(|p| p.get("id").and_then(nextjson::Value::as_str) == Some("bedrock"))
            .unwrap();
        let p = Provider {
            fallback: vec![],
            patience: -1,
            no_stand_in: false,
            model_protocols: Default::default(),
            model_reasoning_levels: Default::default(),
            upstream_names: Default::default(),
            catalog_specs: Default::default(),
            price_rate: None,
            rate_windows: Vec::new(),
            max_concurrency: None,
            account_concurrency: Default::default(),
            max_accounts: None,
            max_sessions: 0,
            max_rpm: 0,
            queue_limit: 0,
            queue_wait: 0,
            contexts: Default::default(),
            outputs: Default::default(),
            free_models: Default::default(),
            id: "aws".into(),
            catalog: String::new(),
            web_site: None,
            codex_subscription: false,
            antigravity_subscription: false,
            subscription_plugin: None,
            offline_gguf: None,
            endpoints: nextjson::from_value(preset["endpoints"].clone())
                .map_err(anyhow::Error::msg)?,
            key_env: String::new(),
            models: vec![],
            refresh_every: String::new(),
            auto_include: vec![],
            remote_gateway: false,
            model_directory: None,
        };
        for (api, model, expected_path, translated) in [
            (
                Api::Chat("chat/completions"),
                "global.anthropic.claude-sonnet-5",
                "/anthropic/v1/messages",
                true,
            ),
            (
                Api::Messages("messages"),
                "openai.gpt-oss-120b-1:0",
                "/openai/v1/chat/completions",
                true,
            ),
            (
                Api::Responses("responses"),
                "global.openai.gpt-6-sol",
                "/openai/v1/responses",
                false,
            ),
            (
                Api::Responses("responses"),
                "deepseek.v3.2",
                "/openai/v1/chat/completions",
                true,
            ),
        ] {
            let Some(Destination::Upstream(url, _, conversion)) = api.destination(&p, model) else {
                panic!("missing endpoint for {model}");
            };
            assert_eq!(url.path(), expected_path);
            assert_eq!(conversion.is_some(), translated);
        }
        Ok(())
    }
}
