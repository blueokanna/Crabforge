use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    env,
    fs::{self, File},
    io::{Read, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
};

use crate::exchange::Submission as RequestBuilder;
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize};
use tempfile::NamedTempFile;
use url::Url;
pub(crate) mod effort;
pub(crate) mod groups;
pub use groups::rules::{Classifiers, RoutingRule, RuleSet};
pub use groups::{GroupTemplate, TemplateBinding};
mod backup;
mod limits;
mod origins;
pub use limits::{Compact, GroupContext, parse_limit, parse_tokens};
mod pricing;
pub use pricing::{BillingTime, PriceTier, Quote, RateWindow};
mod rename;
mod search;
pub use search::{SearchApiSettings, SearchApis, SearchFirst, SearchKeyPick};
pub(crate) use search::{SearchService, named_searcher, search_plan, search_provider};
mod tiers;
pub use tiers::{GroupTiers, ModelTier};
mod usage_aliases;
pub(crate) use usage_aliases::UsageAliases;
// Version 1 backup and relay readers still accept identifiers emitted by older versions.
pub(crate) const LEGACY_FORMAT_PREFIX: &str = concat!("mag", "pie");
pub use crate::anthropic_auth::AuthHeader;
pub use backup::{
    BackupImportOptions, BackupSettingsMode, import_backup, import_backup_groups,
    import_backup_providers, import_backup_routing,
};
pub(crate) use backup::{
    DataCipher, MAX_BACKUP, decode_backup, encode_backup,
    library_entries as backup_library_entries, library_section as backup_library_section,
    open_backup as open_import_backup, provider_catalog,
};
pub use groups::{ImportedGroup, MemberPattern, ResolvedGroups};
pub use rename::rename_provider;

pub const MAX_CONFIG: usize = 1024 * 1024;
pub const MAX_MEMBER_WEIGHT: u32 = 1000;
pub const PRESETS: &str = include_str!("presets.json");

string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum GroupAffinity {
        Off => "off",
        Turn => "turn",
        Auto => "auto",
        Session => "session",
        Strict => "strict",
    }
}

impl GroupAffinity {
    pub fn parse(value: &str) -> Result<Self, String> {
        Self::from_wire(value).ok_or_else(|| "expected off, turn, auto, session or strict".into())
    }
}

string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum QuotaStrategy {
        Smart => "smart",
        Usage => "usage",
        Pace => "pace",
        Drain => "drain",
        PaceDrain => "pace-drain",
        Cheap => "cheap",
        Free => "free",
        Expiring => "expiring",
        FreeCheap => "free-cheap",
        Small => "small" | "fit",
        Fast => "fast" | "fastest" | "speed",
    }
}

impl std::str::FromStr for QuotaStrategy {
    type Err = String;
    fn from_str(value: &str) -> Result<Self, String> {
        Self::parse(value)
    }
}

pub type GroupStrategy = crate::routing_plugins::Strategy<QuotaStrategy>;

impl QuotaStrategy {
    pub fn parse(value: &str) -> Result<Self, String> {
        Self::from_wire(value).ok_or_else(|| {
            "expected smart, usage, pace, drain, pace-drain, cheap, free, expiring, free-cheap, small or fast".to_owned()
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Smart => "smart",
            Self::Usage => "usage",
            Self::Pace => "pace",
            Self::Drain => "drain",
            Self::PaceDrain => "pace-drain",
            Self::Cheap => "cheap",
            Self::Free => "free",
            Self::Expiring => "expiring",
            Self::FreeCheap => "free-cheap",
            Self::Small => "small",
            Self::Fast => "fast",
        }
    }

    pub(crate) fn accounts(self) -> Option<Self> {
        match self {
            Self::Cheap | Self::Free => None,
            Self::Small => Some(Self::Smart),
            Self::FreeCheap => Some(Self::Expiring),
            other => Some(other),
        }
    }

    pub(crate) fn by_pace(self) -> bool {
        matches!(self, Self::Pace | Self::PaceDrain)
    }

    pub(crate) fn drains(self) -> bool {
        matches!(self, Self::Drain | Self::PaceDrain)
    }

    pub(crate) fn needs_tokens(self) -> bool {
        matches!(self, Self::Small | Self::Cheap | Self::FreeCheap)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, NsonSerialize, NsonDeserialize)]
#[njson(default, deny_unknown_fields)]
pub struct Endpoints {
    #[njson(skip_serializing_if = "AuthHeader::is_default")]
    pub auth_header: AuthHeader,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub vertex: Option<crate::vertex::Vertex>,
    pub chat: String,
    pub responses: String,
    pub anthropic: String,
    pub gemini: String,
    #[njson(skip_serializing_if = "String::is_empty")]
    pub decisions: String,
    #[njson(skip_serializing_if = "String::is_empty")]
    pub systemone: String,
    #[njson(skip_serializing_if = "String::is_empty")]
    pub models_url: String,
}

string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ModelApi {
        Chat => "chat",
        Responses => "responses",
        Anthropic => "anthropic",
        Gemini => "gemini",
        Decide => "decide",
    }
}

impl ModelApi {
    pub fn parse(value: &str) -> Result<Self> {
        Self::from_wire(value)
            .context("expected chat, responses, anthropic, gemini, decide or auto")
    }
}

#[derive(Clone, Debug, NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
pub struct Provider {
    pub id: String,
    /// Ordered models.dev catalogs for matching vendor-specific model IDs.
    #[njson(default, skip_serializing_if = "String::is_empty")]
    pub catalog: String,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    pub web_site: Option<crate::webchat::Site>,
    #[njson(default, skip_serializing_if = "std::ops::Not::not")]
    pub codex_subscription: bool,
    #[njson(default, skip_serializing_if = "std::ops::Not::not")]
    pub antigravity_subscription: bool,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    pub subscription_plugin: Option<String>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    pub offline_gguf: Option<String>,
    #[njson(default)]
    pub endpoints: Endpoints,
    #[njson(default)]
    pub key_env: String,
    pub models: Vec<String>,
    /// Listed ID to the provider's original catalog ID, before wire overrides.
    #[njson(
        default,
        alias = "modelIDs",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub model_ids: BTreeMap<String, String>,
    /// Older local IDs referenced by existing grants, budgets and profiles.
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub former_models: BTreeMap<String, String>,
    /// User selections survive replacement of the discovered protocol hints.
    #[njson(
        default,
        alias = "modelAPIs",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub model_apis: BTreeMap<String, ModelApi>,
    /// Explicit priority capability on compatible HTTP providers. This does
    /// not select priority for requests that use the normal service tier.
    #[njson(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub fast_offered: BTreeSet<String>,
    /// HTTP request model names. The catalog, grants and accounting use `models`.
    #[njson(
        default,
        alias = "upstreamNames",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub upstream_names: BTreeMap<String, String>,
    #[njson(
        default,
        alias = "refreshEvery",
        skip_serializing_if = "String::is_empty"
    )]
    pub refresh_every: String,
    #[njson(default, alias = "autoInclude", skip_serializing_if = "Vec::is_empty")]
    pub auto_include: Vec<String>,
    #[njson(default, skip_serializing_if = "std::ops::Not::not")]
    pub remote_gateway: bool,
    /// Hosted search on a Messages or Responses relay, or a structured Chat plugin.
    #[njson(default, skip_serializing_if = "std::ops::Not::not")]
    pub searches: bool,
    /// Allow DeepSeek's own Messages API to open pages during hosted searches.
    #[njson(
        default,
        alias = "nativeFetch",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub native_fetch: bool,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    pub model_directory: Option<crate::catalog::ModelDirectory>,
    /// Backup model and route group IDs in the order to try for direct requests.
    #[njson(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback: Vec<String>,
    /// Seconds to retry busy upstreams on direct requests. Zero selects sixty seconds.
    #[njson(default = "disabled_patience", skip_serializing_if = "patience_is_off")]
    pub patience: i32,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    pub max_concurrency: Option<u16>,
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub account_concurrency: BTreeMap<String, u16>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    pub max_accounts: Option<u16>,
    #[njson(default, skip_serializing_if = "no_cap")]
    pub max_sessions: u16,
    #[njson(default, skip_serializing_if = "no_cap")]
    pub max_rpm: u16,
    #[njson(default, skip_serializing_if = "no_cap")]
    pub queue_limit: u16,
    #[njson(default, skip_serializing_if = "no_cap")]
    pub queue_wait: u16,
    #[njson(
        default,
        alias = "noStandIn",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub no_stand_in: bool,
    /// IDs the provider catalog explicitly marks free.
    #[njson(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub free_models: BTreeSet<String>,
    /// Protocol information advertised by an upstream gateway for individual models.
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_protocols: BTreeMap<String, crate::catalog::RelayProtocols>,
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_reasoning_levels: BTreeMap<String, Vec<String>>,
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_variants: BTreeMap<String, crate::catalog::EffortVariants>,
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub catalog_specs: BTreeMap<String, crate::catalog::ModelSpec>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    pub price_rate: Option<f64>,
    #[njson(default, skip_serializing_if = "Vec::is_empty")]
    pub rate_windows: Vec<RateWindow>,
    /// Known input context sizes in tokens, with an optional provider-wide `*` default.
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub contexts: BTreeMap<String, u32>,
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub outputs: BTreeMap<String, u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountSubscription {
    Codex,
    Antigravity,
}

impl Provider {
    fn supports_search_override(&self) -> bool {
        !self.remote_gateway
            && self.endpoints.vertex.is_none()
            && (!self.endpoints.anthropic.is_empty()
                || !self.endpoints.responses.is_empty()
                || self.subscription_plugin.is_some() && !self.account_only())
    }

    fn supports_native_fetch(&self) -> bool {
        !self.remote_gateway
            && self.endpoints.vertex.is_none()
            && api_base(&self.endpoints.anthropic, "anthropic").is_ok_and(|url| {
                url.scheme() == "https"
                    && url.port().is_none()
                    && url.host_str() == Some("api.deepseek.com")
                    && matches!(
                        url.path().trim_end_matches('/'),
                        "/anthropic" | "/anthropic/v1"
                    )
            })
    }

    /// Reconcile saved overrides when an editor replaces a provider's endpoints.
    /// Newly supplied settings still go through full validation.
    pub(crate) fn reconcile_endpoints(&mut self, previous: &Provider) {
        if self.endpoints == previous.endpoints && self.remote_gateway == previous.remote_gateway {
            return;
        }
        if previous.native_fetch && self.native_fetch && !self.supports_native_fetch() {
            self.native_fetch = false;
        }
        if previous.searches && self.searches && !self.supports_search_override() {
            self.searches = false;
        }
        if !self.model_apis.is_empty() {
            let choices = self.api_choices();
            self.model_apis.retain(|id, api| {
                previous.model_apis.get(id) != Some(api) || choices.contains(api)
            });
        }
        if !self.fast_offered.is_empty() && !self.can_offer_fast() {
            self.fast_offered
                .retain(|id| !previous.fast_offered.contains(id));
        }
    }

    pub fn api_choices(&self) -> Vec<ModelApi> {
        let e = &self.endpoints;
        if e.vertex.is_some()
            || self.subscription().is_some()
            || self.subscription_plugin.is_some()
            || self.offline_gguf.is_some()
            || self.web_site.is_some()
        {
            return vec![];
        }
        let mut choices = [
            (&e.chat, ModelApi::Chat),
            (&e.responses, ModelApi::Responses),
            (&e.anthropic, ModelApi::Anthropic),
            (&e.gemini, ModelApi::Gemini),
        ]
        .into_iter()
        .filter_map(|(url, api)| (!url.is_empty()).then_some(api))
        .collect::<Vec<_>>();
        let decision =
            !choices.is_empty() && !self.remote_gateway && crate::gateway::has_system_one(e);
        if choices.len() < 2 {
            choices.clear();
        }
        if decision {
            choices.push(ModelApi::Decide);
        }
        choices
    }

    pub fn set_model_api(&mut self, model: &str, api: Option<ModelApi>) -> Result<()> {
        ensure!(
            self.models.iter().any(|id| id == model)
                || api.is_none() && self.model_apis.contains_key(model),
            "unknown model {}/{model}",
            self.id
        );
        if let Some(api) = api {
            ensure!(
                self.api_choices().contains(&api),
                "{}: unavailable model API",
                self.id
            );
            self.model_apis.insert(model.to_owned(), api);
        } else {
            self.model_apis.remove(model);
        }
        Ok(())
    }

    pub fn original_id<'a>(&'a self, model: &'a str) -> &'a str {
        self.model_ids.get(model).map_or(model, String::as_str)
    }

    pub(crate) fn retain_upstream_names(&mut self) {
        if self.upstream_names.is_empty() {
            return;
        }
        let selected: HashSet<_> = self
            .models
            .iter()
            .chain(
                self.models
                    .iter()
                    .filter_map(|id| self.model_variants.get(id))
                    .flat_map(|v| v.members()),
            )
            .map(String::as_str)
            .collect();
        self.upstream_names
            .retain(|key, _| key == "*" || selected.contains(key.as_str()));
    }

    pub fn supports_wire_names(&self) -> bool {
        self.subscription().is_none()
            && self.subscription_plugin.is_none()
            && self.web_site.is_none()
            && self.offline_gguf.is_none()
            && (!self.endpoints.chat.is_empty()
                || !self.endpoints.responses.is_empty()
                || !self.endpoints.anthropic.is_empty()
                || self.endpoints.vertex.is_some())
    }

    pub fn supports_model_ids(&self) -> bool {
        self.supports_wire_names()
            || self.subscription().is_some()
            || self.subscription_plugin.is_some()
            || (!self.endpoints.gemini.is_empty()
                && self.web_site.is_none()
                && self.offline_gguf.is_none())
    }

    pub fn wire_name<'a>(&'a self, model: &'a str) -> std::borrow::Cow<'a, str> {
        self.wire_name_as(model, self.sent_id(model, None))
    }

    pub(crate) fn wire_name_as<'a>(
        &'a self,
        model: &'a str,
        own: &'a str,
    ) -> std::borrow::Cow<'a, str> {
        use std::borrow::Cow;
        let (pattern, source) = match self.upstream_names.get(model) {
            Some(name) => (Some(name), model),
            None => (self.upstream_names.get("*"), own),
        };
        match pattern {
            Some(pattern) if pattern.contains('*') => Cow::Owned(pattern.replace('*', source)),
            Some(name) => Cow::Borrowed(name),
            None => Cow::Borrowed(own),
        }
    }

    pub fn token_limits(&self, model: &str) -> (Option<u32>, Option<u32>) {
        let manual =
            |values: &BTreeMap<String, u32>| values.get(model).or_else(|| values.get("*")).copied();
        let spec = self.catalog_specs.get(model);
        let mut context = manual(&self.contexts)
            .or_else(|| spec.and_then(|s| s.context_window.or(s.max_context_window)));
        let mut output = manual(&self.outputs).or_else(|| spec?.max_output_tokens);
        if context.is_none() || output.is_none() {
            let (window, reply) = self.catalog_limits(model);
            context = context.or(window);
            output = output.or(reply);
        }
        (context, output.map(|n| n.min(context.unwrap_or(u32::MAX))))
    }

    pub fn subscription(&self) -> Option<AccountSubscription> {
        if self.codex_subscription {
            Some(AccountSubscription::Codex)
        } else if self.antigravity_subscription {
            Some(AccountSubscription::Antigravity)
        } else {
            None
        }
    }

    pub(crate) fn delisted(&self, model: &str) -> bool {
        self.model_directory
            .as_ref()
            .is_some_and(|list| list.delisted.contains(model))
    }

    /// Personal Antigravity profiles remain available for inspection and
    /// logout. Their entitlements cannot serve as a raw inference backend.
    pub fn account_only(&self) -> bool {
        self.antigravity_subscription
            || self.subscription_plugin.as_deref() == Some("antigravity-plugin")
    }

    pub(crate) fn owner_only(&self) -> bool {
        self.account_only()
            || self.codex_subscription
            || self.web_site == Some(crate::webchat::Site::ChatGPT)
    }
}

#[derive(Clone, Debug, NsonSerialize, NsonDeserialize)]
#[njson(default = "Config::default", deny_unknown_fields)]
pub struct Config {
    pub listen: SocketAddr,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    pub share_lan: bool,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    pub mcp_router: bool,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    pub mcp_all_tools: bool,
    #[njson(skip_serializing_if = "BTreeSet::is_empty")]
    pub mcp_session_agents: BTreeSet<String>,
    /// Route built-in Gemini selections from Antigravity CLI through this model or group.
    #[njson(skip_serializing_if = "String::is_empty")]
    pub agy_subagent: String,
    /// Empty selects an image-capable route visible to the caller. `off` disables analysis.
    #[njson(skip_serializing_if = "String::is_empty")]
    pub vision: String,
    /// Defaults for the generation MCP server. Turning off image_gen disables both tools.
    #[njson(skip_serializing_if = "String::is_empty")]
    pub image_gen: String,
    #[njson(skip_serializing_if = "String::is_empty")]
    pub video_gen: String,
    /// Empty selects a recognized native web search model. External services are opt-in.
    #[njson(skip_serializing_if = "String::is_empty")]
    pub web_search: String,
    /// Route eligible live conversation and Codex web.run queries through the search plan.
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    pub search_all: bool,
    /// Ordered alternatives for a named model, provider or group. Dormant for auto and API plans.
    #[njson(skip_serializing_if = "Vec::is_empty")]
    pub searcher_then: Vec<String>,
    /// Opt in to using a separate API plan alongside provider search.
    #[njson(skip_serializing_if = "String::is_empty")]
    pub search_api_plan: String,
    #[njson(skip_serializing_if = "SearchFirst::is_default")]
    pub search_first: SearchFirst,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub search_count: Option<u8>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub search_apis: SearchApis,
    #[njson(skip_serializing_if = "BTreeSet::is_empty")]
    pub allowed_ips: BTreeSet<String>,
    #[njson(skip_serializing_if = "BTreeSet::is_empty")]
    pub cors_origins: BTreeSet<String>,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    pub redact_requests: bool,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    pub restore_redactions: bool,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    pub usage_history: bool,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    pub otel_enabled: bool,
    #[njson(skip_serializing_if = "String::is_empty")]
    pub otel_endpoint: String,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    pub otel_metrics: bool,
    pub providers: Vec<Provider>,
    #[njson(skip_serializing_if = "BTreeSet::is_empty")]
    pub disabled_providers: BTreeSet<String>,
    /// Previous provider IDs accepted by saved client conversations.
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub former_providers: BTreeMap<String, String>,
    pub groups: BTreeMap<String, Vec<String>>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_templates: BTreeMap<String, TemplateBinding>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_match: BTreeMap<String, Vec<MemberPattern>>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_placed: BTreeMap<String, Vec<String>>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_labels: BTreeMap<String, String>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_notes: BTreeMap<String, String>,
    /// Seconds to wait for streamed content, or -1 to override the default with no deadline.
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_first_content: BTreeMap<String, i32>,
    #[njson(skip_serializing_if = "is_zero")]
    pub default_group_first_content: i32,
    /// Seconds to retry temporarily busy members. Zero inherits the enclosing group.
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_patience: BTreeMap<String, i32>,
    #[njson(skip_serializing_if = "patience_is_off")]
    pub default_group_patience: i32,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_rules: BTreeMap<String, Vec<RoutingRule>>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_classifiers: BTreeMap<String, Classifiers>,
    #[njson(skip_serializing_if = "is_zero")]
    pub classify_timeout: i32,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_off: BTreeMap<String, BTreeSet<String>>,
    /// Groups whose direct model members are omitted from client catalogs.
    #[njson(skip_serializing_if = "BTreeSet::is_empty")]
    pub group_unlists: BTreeSet<String>,
    #[njson(skip_serializing_if = "BTreeSet::is_empty")]
    pub disabled_groups: BTreeSet<String>,
    /// Group IDs in the user's preferred display order, including temporarily absent auto groups.
    #[njson(skip_serializing_if = "Vec::is_empty")]
    pub group_display_order: Vec<String>,
    /// Former group name to its current name, retained for saved client conversations.
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub former_groups: BTreeMap<String, String>,
    #[njson(skip_serializing_if = "std::ops::Not::not")]
    pub no_auto_groups: bool,
    #[njson(skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden_auto_groups: BTreeSet<String>,
    #[njson(skip_serializing_if = "BTreeSet::is_empty")]
    pub auto_group_skip: BTreeSet<String>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub model_same_as: BTreeMap<String, String>,
    #[njson(alias = "usageAliases", skip_serializing_if = "BTreeMap::is_empty")]
    pub usage_aliases: BTreeMap<String, String>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub model_efforts: BTreeMap<String, Vec<String>>,
    #[njson(alias = "modelTiers", skip_serializing_if = "BTreeMap::is_empty")]
    pub model_tiers: BTreeMap<String, ModelTier>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub agent_tiers: BTreeMap<String, BTreeMap<String, ModelTier>>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_tiers: BTreeMap<String, GroupTiers>,
    /// Rates in USD per million tokens, keyed by the upstream provider/model.
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub model_prices: BTreeMap<String, crate::usage::Prices>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub model_price_tiers: BTreeMap<String, Vec<PriceTier>>,
    #[njson(skip_serializing_if = "BTreeSet::is_empty")]
    pub rotating_groups: BTreeSet<String>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_quota: BTreeMap<String, GroupStrategy>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_affinity: BTreeMap<String, GroupAffinity>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_context: BTreeMap<String, GroupContext>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub agent_windows: BTreeMap<String, BTreeMap<String, u32>>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub model_compact: BTreeMap<String, u32>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub compact: Option<Compact>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub agent_compact: BTreeMap<String, Compact>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub agent_compact_pct: BTreeMap<String, u8>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_weights: BTreeMap<String, BTreeMap<String, u32>>,
    /// Member weights retained while a group uses another strategy.
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_last_weights: BTreeMap<String, BTreeMap<String, u32>>,
    /// A manual group routes only to its selected member, or its first if the selection is gone.
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_picks: BTreeMap<String, String>,
    /// Remember a manual choice while a group uses another strategy.
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_last_picks: BTreeMap<String, String>,
    pub peer_listen: String,
    pub allowed_peers: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            listen: ([127, 0, 0, 1], 3330).into(),
            share_lan: false,
            mcp_router: false,
            mcp_all_tools: false,
            mcp_session_agents: Default::default(),
            agy_subagent: String::new(),
            vision: String::new(),
            image_gen: String::new(),
            video_gen: String::new(),
            web_search: String::new(),
            search_all: false,
            searcher_then: Vec::new(),
            search_api_plan: String::new(),
            search_first: SearchFirst::default(),
            search_count: None,
            search_apis: SearchApis::default(),
            allowed_ips: Default::default(),
            cors_origins: BTreeSet::new(),
            redact_requests: false,
            restore_redactions: false,
            usage_history: false,
            otel_enabled: false,
            otel_endpoint: String::new(),
            otel_metrics: false,
            providers: vec![],
            disabled_providers: Default::default(),
            former_providers: BTreeMap::new(),
            groups: BTreeMap::new(),
            group_templates: BTreeMap::new(),
            group_match: BTreeMap::new(),
            group_placed: BTreeMap::new(),
            group_labels: BTreeMap::new(),
            group_notes: BTreeMap::new(),
            group_first_content: BTreeMap::new(),
            default_group_first_content: 0,
            group_patience: BTreeMap::new(),
            default_group_patience: disabled_patience(),
            group_rules: BTreeMap::new(),
            group_classifiers: BTreeMap::new(),
            classify_timeout: 0,
            group_off: BTreeMap::new(),
            group_unlists: BTreeSet::new(),
            disabled_groups: BTreeSet::new(),
            group_display_order: vec![],
            former_groups: BTreeMap::new(),
            no_auto_groups: false,
            hidden_auto_groups: BTreeSet::new(),
            auto_group_skip: BTreeSet::new(),
            model_same_as: BTreeMap::new(),
            usage_aliases: BTreeMap::new(),
            model_efforts: BTreeMap::new(),
            model_tiers: BTreeMap::new(),
            agent_tiers: BTreeMap::new(),
            group_tiers: BTreeMap::new(),
            model_prices: BTreeMap::new(),
            model_price_tiers: BTreeMap::new(),
            rotating_groups: BTreeSet::new(),
            group_quota: BTreeMap::new(),
            group_affinity: BTreeMap::new(),
            group_context: BTreeMap::new(),
            agent_windows: BTreeMap::new(),
            model_compact: BTreeMap::new(),
            compact: None,
            agent_compact: BTreeMap::new(),
            agent_compact_pct: BTreeMap::new(),
            group_weights: BTreeMap::new(),
            group_last_weights: BTreeMap::new(),
            group_picks: BTreeMap::new(),
            group_last_picks: BTreeMap::new(),
            peer_listen: String::new(),
            allowed_peers: vec![],
        }
    }
}

fn is_zero(value: &i32) -> bool {
    *value == 0
}

fn no_cap(value: &u16) -> bool {
    *value == 0
}

fn patience_is_off(value: &i32) -> bool {
    *value == disabled_patience()
}

fn disabled_patience() -> i32 {
    -1
}

pub(crate) fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 96
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

pub(crate) fn valid_model_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && id.split('/').all(|part| !matches!(part, "" | "." | ".."))
        && id.trim() == id
        && !id.chars().any(char::is_control)
}

pub(crate) fn valid_model_ref(id: &str) -> bool {
    id.split_once('/').is_some_and(|(provider, model)| {
        valid_id(provider) && provider != "group" && valid_model_id(model)
    })
}

pub(crate) fn valid_group_name(name: &str) -> bool {
    valid_id(name)
        || name.strip_prefix("auto-").is_some_and(|s| {
            !s.is_empty()
                && s.len() <= 256
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

pub fn endpoint(s: &str) -> Result<Url> {
    let mut u = catalog_url(s)?;
    if azure(&u) && u.query().is_some() && u.query_pairs().all(|(k, _)| k == "api-version") {
        u.set_query(None);
    }
    ensure!(u.query().is_none(), "API base must not contain a query");
    Ok(u)
}

pub(crate) fn catalog_url(s: &str) -> Result<Url> {
    let u = Url::parse(s).context("invalid endpoint URL")?;
    let host = u.host_str().context("endpoint needs a host")?;
    let ip = host
        .trim_matches(['[', ']'])
        .parse::<std::net::IpAddr>()
        .ok();
    ensure!(
        u.scheme() == "https"
            || (u.scheme() == "http"
                && (host == "localhost" || ip.is_some_and(|ip| ip.is_loopback()))),
        "use HTTPS or a loopback HTTP endpoint"
    );
    ensure!(
        u.username().is_empty() && u.password().is_none() && u.fragment().is_none(),
        "endpoint must not contain embedded credentials or a fragment"
    );
    if ip.is_none() {
        recurse_x::Name::from_ascii(host).map_err(|_| anyhow::anyhow!("invalid DNS hostname"))?;
    }
    Ok(u)
}

pub(crate) fn azure(url: &Url) -> bool {
    url.host_str().is_some_and(|host| {
        [
            ".openai.azure.com",
            ".cognitiveservices.azure.com",
            ".services.ai.azure.com",
        ]
        .iter()
        .any(|suffix| host.ends_with(suffix) && host.len() > suffix.len())
    })
}

pub(crate) fn api_base(s: &str, protocol: &str) -> Result<Url> {
    if protocol == "gemini" {
        // Accept either the base or an SDK method URL copied from the vendor.
        let s = s.trim();
        let mut url = if s.contains("://") {
            catalog_url(s)?
        } else {
            ensure!(
                !s.is_empty() && !s.starts_with('/'),
                "Gemini base needs a host"
            );
            catalog_url(&format!("https://{s}"))?
        };
        let path = url.path().trim_end_matches('/');
        let at = path.strip_suffix("/models").or_else(|| {
            let (prefix, model) = path.rsplit_once("/models/")?;
            (!model.contains('/')
                || model.ends_with(":generateContent")
                || model.ends_with(":streamGenerateContent")
                || model.ends_with(":countTokens"))
            .then_some(prefix)
        });
        if let Some(prefix) = at {
            let base = prefix.to_owned();
            url.set_path(&base);
            url.set_query(None);
        }
        if url.path() == "/" {
            url.set_path("/v1beta");
        }
        ensure!(url.query().is_none(), "API base must not contain a query");
        return Ok(url);
    }
    let mut url = endpoint(s)?;
    if azure(&url) && protocol != "anthropic" {
        url.set_path("/openai/v1");
    }
    Ok(url)
}

pub(crate) fn mantle(url: &Url) -> bool {
    url.host_str()
        .is_some_and(|h| h.starts_with("bedrock-mantle.") && h.ends_with(".api.aws"))
}

pub(crate) fn authenticate(
    mut request: RequestBuilder,
    url: &Url,
    protocol: &str,
    key: &str,
    mode: AuthHeader,
) -> RequestBuilder {
    for &name in api_key_headers(url, protocol, mode) {
        request = if name == "authorization" {
            request.header(name, format!("Bearer {key}"))
        } else {
            request.header(name, key)
        };
    }
    request
}

pub(crate) fn api_key_headers(
    url: &Url,
    protocol: &str,
    mode: AuthHeader,
) -> &'static [&'static str] {
    if azure(url) && protocol != "anthropic" {
        return &["api-key"];
    }
    if url.path().starts_with("/inference/") && crate::opencode::Console::request(url).is_some() {
        return &["authorization"];
    }
    match protocol {
        "anthropic" => {
            let host = url.host_str().unwrap_or("");
            let bedrock = (host.starts_with("bedrock-runtime.")
                || host.starts_with("bedrock-runtime-fips."))
                && (host.ends_with(".amazonaws.com") || host.ends_with(".amazonaws.com.cn"));
            if azure(url)
                || mantle(url)
                || bedrock
                || host == "anthropic.com"
                || host.ends_with(".anthropic.com")
            {
                &["x-api-key"]
            } else {
                match mode {
                    AuthHeader::ApiKey => &["x-api-key"],
                    AuthHeader::Bearer => &["authorization"],
                    AuthHeader::Both => &["x-api-key", "authorization"],
                }
            }
        }
        "gemini" => &["x-goog-api-key"],
        _ => &["authorization"],
    }
}

impl Config {
    /// Children precede parents so a group's capabilities can be computed once.
    pub(crate) fn group_order(groups: &BTreeMap<String, Vec<String>>) -> Result<Vec<&str>> {
        fn visit<'a>(
            groups: &'a BTreeMap<String, Vec<String>>,
            name: &'a str,
            path: &mut Vec<&'a str>,
            depths: &mut HashMap<&'a str, usize>,
            order: &mut Vec<&'a str>,
        ) -> Result<usize> {
            const MAX_NEST: usize = 8;
            ensure!(
                path.len() <= MAX_NEST,
                "group {name}: nesting exceeds {MAX_NEST} levels"
            );
            if let Some(depth) = depths.get(name) {
                return Ok(*depth);
            }
            ensure!(
                !path.contains(&name),
                "group {name}: circular group reference"
            );
            let members = groups
                .get(name)
                .with_context(|| format!("unknown group {name}"))?;
            path.push(name);
            let mut depth = 0;
            for child in members.iter().filter_map(|m| m.strip_prefix("group/")) {
                depth = depth.max(1 + visit(groups, child, path, depths, order)?);
            }
            path.pop();
            ensure!(
                depth <= MAX_NEST,
                "group {name}: nesting exceeds {MAX_NEST} levels"
            );
            depths.insert(name, depth);
            order.push(name);
            Ok(depth)
        }
        let mut order = Vec::new();
        let mut depths = HashMap::new();
        let mut path = Vec::new();
        for name in groups.keys() {
            visit(groups, name, &mut path, &mut depths, &mut order)?;
        }
        Ok(order)
    }

    pub(crate) fn networks(&self) -> Result<Vec<ipnet::IpNet>> {
        ensure!(
            self.allowed_ips.len() <= 256,
            "maximum 256 allowed addresses or networks"
        );
        self.allowed_ips
            .iter()
            .map(|entry| {
                if let Ok(ip) = entry.parse::<std::net::IpAddr>() {
                    return Ok(ip.to_canonical().into());
                }
                let net = entry
                    .parse::<ipnet::IpNet>()
                    .with_context(|| format!("invalid address or CIDR range {entry}"))?;
                ensure!(
                    net == net.trunc() && net.addr() == net.addr().to_canonical(),
                    "expected network address with CIDR prefix for {entry}"
                );
                Ok(net)
            })
            .collect()
    }

    pub fn validate(&self) -> Result<()> {
        self.networks()?;
        ensure!(
            self.mcp_session_agents
                .iter()
                .all(|id| crate::agents::NativeAgent::by_id(id).is_some()),
            "unsupported MCP session agent"
        );
        ensure!(
            self.agy_subagent.is_empty()
                || valid_model_ref(&self.agy_subagent)
                || self
                    .agy_subagent
                    .strip_prefix("group/")
                    .is_some_and(valid_group_name),
            "agy subagents require a qualified model or group ID"
        );
        for (name, selected) in [
            ("image recognition", &self.vision),
            ("image generation", &self.image_gen),
            ("video generation", &self.video_gen),
        ] {
            ensure!(
                matches!(selected.as_str(), "" | "off" | "auto")
                    || valid_model_ref(selected)
                    || selected
                        .strip_prefix("group/")
                        .is_some_and(valid_group_name),
                "{name} requires auto, off or a qualified model or group ID"
            );
        }
        ensure!(
            matches!(self.web_search.as_str(), "" | "off" | "auto")
                || search_plan(&self.web_search).is_some()
                || named_searcher(&self.web_search),
            "web search requires auto, off, a provider, a qualified model or group ID, or distinct search APIs joined with + (merge) or , (fallback)"
        );
        ensure!(
            search::valid_alternatives(&self.searcher_then),
            "searcher_then requires up to eight distinct providers, qualified models or groups"
        );
        ensure!(
            self.search_api_plan.is_empty() || search_plan(&self.search_api_plan).is_some(),
            "search_api_plan requires distinct search APIs joined with + (merge) or , (fallback)"
        );
        ensure!(
            self.search_count.is_none_or(|n| (1..=20).contains(&n)),
            "search count must be 1 to 20"
        );
        ensure!(
            self.valid_search_apis(),
            "unknown search API in search_apis"
        );
        if self.otel_enabled || !self.otel_endpoint.is_empty() {
            crate::gateway::otel::endpoint(&self.otel_endpoint)?;
        }
        ensure!(
            !self.restore_redactions || self.redact_requests,
            "reply restoration requires request redaction"
        );
        ensure!(
            origins::clean(&self.cors_origins)? == self.cors_origins,
            "browser origins must be canonical"
        );
        ensure!(
            self.listen.ip().is_loopback(),
            "gateway must listen on loopback"
        );
        self.validate_prices()?;
        for (id, levels) in &self.model_efforts {
            ensure!(valid_model_ref(id), "invalid model reference {id:?}");
            effort::validate_levels(levels, false).with_context(|| format!("model {id}"))?;
        }
        let mut ids = HashSet::new();
        let mut refs = HashSet::new();
        for p in &self.providers {
            ensure!(
                valid_id(&p.id) && p.id != "group" && ids.insert(&p.id),
                "invalid or duplicate provider id: {}",
                p.id
            );
            ensure!(
                p.max_concurrency.is_none_or(|n| n <= 1000)
                    && p.max_sessions <= 1000
                    && p.max_accounts.is_none_or(|n| n <= 1000),
                "{}: concurrency, account and session limits must be 0 to 1000",
                p.id
            );
            ensure!(
                p.max_rpm <= 10000 && p.queue_limit <= 10000 && p.queue_wait <= 3600,
                "{}: RPM and queue length must be 0 to 10000, queue wait must be 0 to 3600 seconds",
                p.id
            );
            ensure!(
                p.account_concurrency
                    .iter()
                    .all(|(id, limit)| *limit <= 1000
                        && if p.subscription_plugin.is_some() {
                            crate::subscription_plugins::valid_id(id)
                        } else {
                            !p.key_env.is_empty()
                                && id.len() == 32
                                && id
                                    .bytes()
                                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                        }),
                "{}: expected a subscription account ID or key fingerprint and a limit of 0 to 1000",
                p.id
            );
            ensure!(
                (-1..=240).contains(&p.patience),
                "{}: retry patience must be between -1 and 240 seconds",
                p.id
            );
            ensure!(
                p.key_env.is_empty()
                    || (p
                        .key_env
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                        && !p.key_env.as_bytes()[0].is_ascii_digit()),
                "invalid key environment variable"
            );
            ensure!(
                !p.searches || p.supports_search_override(),
                "{}: search requires a Messages or Responses endpoint or a structured Chat plugin",
                p.id
            );
            ensure!(
                !p.native_fetch || p.supports_native_fetch(),
                "{}: native_fetch requires the DeepSeek Messages endpoint",
                p.id
            );
            let bases = [
                &p.endpoints.chat,
                &p.endpoints.responses,
                &p.endpoints.anthropic,
                &p.endpoints.gemini,
                &p.endpoints.decisions,
                &p.endpoints.systemone,
            ];
            if let Some(path) = &p.offline_gguf {
                ensure!(
                    Path::new(path).is_absolute()
                        && p.web_site.is_none()
                        && p.subscription().is_none()
                        && p.subscription_plugin.is_none()
                        && p.key_env.is_empty()
                        && p.endpoints == Endpoints::default()
                        && p.models.len() == 1
                        && !p.remote_gateway
                        && p.model_directory.is_none()
                        && p.refresh_every.is_empty()
                        && p.auto_include.is_empty(),
                    "{}: an offline provider requires one model and only a local GGUF path",
                    p.id
                );
            } else if p.subscription().is_some() || p.subscription_plugin.is_some() {
                ensure!(
                    !(p.codex_subscription && p.antigravity_subscription)
                        && p.subscription_plugin.as_deref().is_none_or(|id| {
                            p.subscription().is_none() && crate::subscription_plugins::valid_id(id)
                        })
                        && p.web_site.is_none()
                        && p.key_env.is_empty()
                        && p.endpoints == Endpoints::default()
                        && !p.remote_gateway
                        && (p.subscription_plugin.is_some() || p.refresh_every.is_empty())
                        && p.auto_include.is_empty()
                        && p.models.iter().all(|model| p
                            .model_directory
                            .as_ref()
                            .is_some_and(|list| list.knows(model))),
                    "{}: subscription models must come from the signed-in account's catalog",
                    p.id
                );
            } else if let Some(site) = p.web_site {
                ensure!(
                    p.key_env.is_empty()
                        && p.endpoints.vertex.is_none()
                        && bases.iter().all(|s| s.is_empty())
                        && p.endpoints.models_url.is_empty(),
                    "web chat uses its browser sign-in only"
                );
                ensure!(
                    p.models.iter().all(|model| model == site.model()
                        || (site == crate::webchat::Site::Perplexity
                            && p.model_directory
                                .as_ref()
                                .is_some_and(|list| list.knows(model)))),
                    "web chat models must come from the signed-in account"
                );
            } else if let Some(vertex) = &p.endpoints.vertex {
                ensure!(
                    bases.iter().all(|s| s.is_empty()),
                    "Vertex generates its own protocol endpoints"
                );
                vertex.validate(!p.key_env.is_empty(), &p.endpoints.models_url)?;
            } else {
                ensure!(
                    bases.iter().any(|s| !s.is_empty()),
                    "{} has no endpoint",
                    p.id
                );
            }
            for (base, protocol) in bases.into_iter().zip([
                "chat",
                "responses",
                "anthropic",
                "gemini",
                "openai",
                "systemone",
            ]) {
                if !base.is_empty() {
                    api_base(base, protocol)?;
                }
            }
            if !p.endpoints.models_url.is_empty() {
                catalog_url(&p.endpoints.models_url)?;
            }
            crate::catalog::validate_refresh(p).with_context(|| format!("provider {}", p.id))?;
            ensure!(
                !p.models.is_empty()
                    || !p.auto_include.is_empty()
                    || p.subscription_plugin.is_some(),
                "{} has no models or automatic inclusion rules",
                p.id
            );
            for m in &p.models {
                ensure!(valid_model_id(m), "invalid model id");
                ensure!(
                    refs.insert(format!("{}/{m}", p.id)),
                    "duplicate model in {}",
                    p.id
                );
            }
            if !p.model_variants.is_empty() {
                p.validate_variants()?;
                for member in p.variant_ids() {
                    refs.insert(format!("{}/{member}", p.id));
                }
            }
            if !p.model_apis.is_empty() {
                let choices = p.api_choices();
                for (model, api) in &p.model_apis {
                    ensure!(
                        valid_model_id(model) && !model.contains('*') && choices.contains(api),
                        "{}/{model}: invalid model or unavailable API",
                        p.id
                    );
                }
            }
            if !p.fast_offered.is_empty() {
                ensure!(
                    p.can_offer_fast()
                        && p.fast_offered
                            .iter()
                            .all(|m| valid_model_id(m) && !m.contains('*')),
                    "{}: invalid Fast offer",
                    p.id
                );
            }
            if !p.upstream_names.is_empty()
                || !p.model_ids.is_empty()
                || !p.former_models.is_empty()
            {
                ensure!(
                    p.supports_model_ids()
                        && (p.upstream_names.is_empty() || p.supports_wire_names()),
                    "{}: model IDs require a conversation provider and upstream names require HTTP Chat, Responses or Messages",
                    p.id
                );
                let mut originals = HashSet::new();
                for (local, own) in &p.model_ids {
                    ensure!(
                        valid_model_id(local)
                            && valid_model_id(own)
                            && !local.contains('*')
                            && !own.contains('*')
                            && !p.model_ids.contains_key(own)
                            && p.former_models.get(own).is_none_or(|name| name == local)
                            && !refs.contains(&format!("{}/{own}", p.id))
                            && originals.insert(own),
                        "{}: invalid or conflicting catalog ID for {local}",
                        p.id
                    );
                }
                for (old, current) in &p.former_models {
                    ensure!(
                        valid_model_id(old)
                            && valid_model_id(current)
                            && !old.contains('*')
                            && !current.contains('*')
                            && !p.former_models.contains_key(current)
                            && !p.model_ids.contains_key(old)
                            && !refs.contains(&format!("{}/{old}", p.id)),
                        "{}: invalid former model ID {old}",
                        p.id
                    );
                }
                for (model, name) in &p.upstream_names {
                    ensure!(
                        model == "*" || refs.contains(&format!("{}/{model}", p.id)),
                        "{}: unknown model {model}",
                        p.id
                    );
                    ensure!(
                        valid_model_id(name) && !name.chars().any(char::is_whitespace),
                        "{}: invalid upstream name for {model}",
                        p.id
                    );
                }
                for model in &p.models {
                    let name = p.wire_name(model);
                    ensure!(
                        valid_model_id(&name),
                        "{}: invalid expanded upstream name for {model}",
                        p.id
                    );
                }
            }
            for (model, levels) in &p.model_reasoning_levels {
                ensure!(valid_model_id(model), "invalid model ID {model:?}");
                effort::validate_levels(levels, true)
                    .with_context(|| format!("model {}/{model}", p.id))?;
            }
            for (model, spec) in &p.catalog_specs {
                ensure!(
                    valid_model_id(model) && spec.valid(),
                    "invalid catalog metadata for {}/{model}",
                    p.id
                );
            }
            for (model, &tokens) in p.contexts.iter().chain(&p.outputs) {
                ensure!(
                    model == "*" || valid_model_id(model),
                    "invalid model ID {model:?}"
                );
                ensure!(
                    tokens > 0,
                    "token limit for {}/{model} must be positive",
                    p.id
                );
            }
        }
        ensure!(
            self.rotating_groups
                .iter()
                .all(|id| self.groups.contains_key(id)),
            "rotation references an unknown group"
        );
        self.validate_client_limits()?;
        self.validate_tiers()?;
        for group in self.group_context.keys() {
            ensure!(
                self.groups.contains_key(group),
                "context window references unknown group {group}"
            );
        }
        for group in self.group_affinity.keys() {
            ensure!(
                self.groups.contains_key(group),
                "session affinity references unknown group {group}"
            );
        }
        for group in self.group_quota.keys() {
            ensure!(
                self.groups.contains_key(group),
                "quota routing references unknown group {group}"
            );
            ensure!(
                !self.rotating_groups.contains(group)
                    && !self.group_weights.contains_key(group)
                    && !self.group_picks.contains_key(group),
                "conflicting routing strategies for {group}"
            );
        }
        ensure!(
            self.default_group_first_content >= -1
                && self.group_first_content.values().all(|&wait| wait >= -1),
            "first-content timeout must be -1, 0 or positive seconds"
        );
        ensure!(
            self.group_first_content
                .keys()
                .all(|id| self.groups.contains_key(id)),
            "first-content timeout references an unknown group"
        );
        ensure!(
            (-1..=240).contains(&self.default_group_patience)
                && self
                    .group_patience
                    .values()
                    .all(|wait| (-1..=240).contains(wait)),
            "retry patience must be between -1 and 240 seconds"
        );
        ensure!(
            self.group_patience
                .keys()
                .all(|id| self.groups.contains_key(id)),
            "retry patience references an unknown group"
        );
        let resolved = self.resolved_groups();
        ensure!(
            self.group_match
                .keys()
                .all(|id| self.groups.contains_key(id)),
            "patterns reference an unknown route group"
        );
        ensure!(
            self.group_placed
                .keys()
                .all(|id| self.group_match.contains_key(id)),
            "member placement requires a group with patterns"
        );
        ensure!(
            self.disabled_groups
                .iter()
                .all(|id| self.groups.contains_key(id)),
            "only saved route groups can be switched off"
        );
        ensure!(
            self.group_unlists
                .iter()
                .all(|name| self.groups.contains_key(name)),
            "member listing references an unknown group"
        );
        for (name, off) in &self.group_off {
            let members = self
                .groups
                .get(name)
                .context("disabled members for unknown group")?;
            ensure!(
                self.group_match.contains_key(name)
                    || self.group_picks.contains_key(name)
                    || members.iter().any(|m| !off.contains(m)),
                "all members of group {name} are switched off"
            );
        }
        ensure!(
            self.group_notes
                .keys()
                .all(|id| self.groups.contains_key(id)),
            "note for unknown route group"
        );
        ensure!(
            self.group_labels
                .iter()
                .all(|(id, label)| self.groups.contains_key(id)
                    && !label.trim().is_empty()
                    && !label.chars().any(char::is_control)),
            "invalid route group label"
        );
        let mut ordered = HashSet::new();
        ensure!(
            self.group_display_order
                .iter()
                .all(|name| valid_group_name(name) && ordered.insert(name)),
            "invalid or duplicate ID in group display order"
        );
        for (old, current) in &self.former_groups {
            ensure!(
                valid_group_name(old)
                    && !self.groups.contains_key(old)
                    && self.groups.contains_key(current),
                "invalid former route group {old}"
            );
        }
        for (group, members) in &resolved.members {
            ensure!(
                valid_group_name(group)
                    && (!members.is_empty()
                        || self.group_match.get(group).is_some_and(|p| !p.is_empty())),
                "invalid or empty route group"
            );
            let mut seen = HashSet::new();
            for m in members {
                ensure!(
                    (refs.contains(m) || m.starts_with("group/")) && seen.insert(m),
                    "group {group}: missing or duplicate member {m}"
                );
            }
        }
        for (group, rules) in &self.group_rules {
            let stored = self
                .groups
                .get(group)
                .context("routing rules reference an unknown group")?;
            let expanded = resolved.expanded.get(group).unwrap_or(stored);
            let members: HashSet<_> = stored
                .iter()
                .chain(expanded)
                .chain(&resolved.members[group])
                .map(String::as_str)
                .collect();
            for (index, rule) in rules.iter().enumerate() {
                rule.validate()
                    .with_context(|| format!("group {group}, rule {}", index + 1))?;
                ensure!(
                    rule.intent.is_empty()
                        || self
                            .group_classifiers
                            .get(group)
                            .is_some_and(|settings| !settings.classifier.is_empty()),
                    "group {group}, rule {}: intent requires a classifier",
                    index + 1
                );
                for target in rule.targets() {
                    ensure!(
                        members.contains(target),
                        "group {group}, rule {}: unknown member {target:?}",
                        index + 1
                    );
                }
            }
        }
        ensure!(
            (0..=60).contains(&self.classify_timeout),
            "classifier timeout must be between 0 and 60 seconds"
        );
        let classifier_models: HashSet<_> = self
            .providers
            .iter()
            .filter(|provider| provider.web_site.is_none())
            .flat_map(|provider| {
                provider
                    .models
                    .iter()
                    .map(|model| format!("{}/{model}", provider.id))
            })
            .collect();
        for (group, classifiers) in &self.group_classifiers {
            ensure!(
                self.groups.contains_key(group),
                "classifier references an unknown group {group}"
            );
            ensure!(
                classifiers.classify_prompt.chars().count() <= 4000,
                "group {group}: classifier prompt exceeds 4000 characters"
            );
            ensure!(
                classifiers
                    .intent_sure
                    .is_none_or(|sure| (0.0..=1.0).contains(&sure)),
                "group {group}: intentSure must be between 0 and 1"
            );
            ensure!(
                classifiers.effort.is_empty() || classifiers.automatic_effort(),
                "group {group}: effort must be auto or left to the client"
            );
            ensure!(
                !classifiers.automatic_effort() || !classifiers.classifier.is_empty(),
                "group {group}: automatic effort requires a classifier"
            );
            ensure!(
                !classifiers.classifier.is_empty() || classifiers.classifier_more.is_empty(),
                "group {group}: backup classifiers require a primary classifier"
            );
            let mut seen = HashSet::new();
            for target in classifiers.targets() {
                let model = self.renamed_model(target);
                let group_ref = resolved.group_reference(self, target);
                let canonical = model.as_deref().or(group_ref.as_deref()).unwrap_or(target);
                ensure!(
                    (classifier_models.contains(canonical)
                        || group_ref.as_deref() == Some(canonical)
                            && canonical.strip_prefix("group/") != Some(group))
                        && seen.insert(canonical.to_owned()),
                    "group {group}: invalid or duplicate classifier {target:?}"
                );
            }
        }
        ensure!(
            self.model_same_as
                .values()
                .all(|m| !m.trim().is_empty() && m.len() <= 256),
            "invalid equivalent model name"
        );
        UsageAliases::compile(self)?;
        Self::group_order(&resolved.members)?;
        for group in self.group_last_picks.keys() {
            ensure!(
                self.groups.contains_key(group) && !self.group_picks.contains_key(group),
                "invalid remembered selection for group {group}"
            );
        }
        for group in self.group_picks.keys() {
            ensure!(
                self.groups.contains_key(group),
                "manual selection references an unknown group {group}"
            );
            ensure!(
                !self.rotating_groups.contains(group) && !self.group_weights.contains_key(group),
                "group {group}: select one routing strategy"
            );
        }
        for (group, weights) in self.group_weights.iter().chain(&self.group_last_weights) {
            let members = self
                .groups
                .get(group)
                .context("weights reference an unknown group")?;
            ensure!(
                !self.group_weights.contains_key(group)
                    || (!self.rotating_groups.contains(group)
                        && !self.group_last_weights.contains_key(group)),
                "group {group}: select one routing strategy"
            );
            let members: HashSet<_> = members.iter().collect();
            for (id, weight) in weights {
                ensure!(
                    (members.contains(id)
                        || self
                            .group_match
                            .get(group)
                            .is_some_and(|r| r.iter().any(|r| r.matches(id, true))))
                        && (1..=MAX_MEMBER_WEIGHT).contains(weight),
                    "group {group}: invalid member or weight for {id} (expected 1 to {MAX_MEMBER_WEIGHT})"
                );
            }
        }
        if !self.peer_listen.is_empty() {
            crate::peer::listen_address(&self.peer_listen)?;
        }
        for id in &self.allowed_peers {
            crate::peer::allowed_peer_id(id)?;
        }
        Ok(())
    }

    pub fn parse(text: &str) -> Result<Self> {
        Self::parse_settings(text, None)
    }

    pub fn parse_edit(&self, text: &str) -> Result<Self> {
        Self::parse_settings(text, Some(self))
    }

    fn parse_settings(text: &str, previous: Option<&Self>) -> Result<Self> {
        ensure!(text.len() <= MAX_CONFIG, "configuration exceeds 1 MiB");
        let mut config: Self = nextjson::from_str(text).map_err(anyhow::Error::msg)?;
        for provider in &mut config.providers {
            if (!provider.fast_offered.is_empty() || !provider.model_apis.is_empty())
                && let Some(old) =
                    previous.and_then(|c| c.providers.iter().find(|p| p.id == provider.id))
            {
                provider.reconcile_endpoints(old);
            }
            // Imported mappings may have no local rename history. An existing
            // profile using the vendor ID must still resolve to this route.
            for (listed, own) in &provider.model_ids {
                provider
                    .former_models
                    .entry(own.clone())
                    .or_insert_with(|| listed.clone());
            }
            let mut seen = HashSet::new();
            provider.fallback = std::mem::take(&mut provider.fallback)
                .into_iter()
                .map(|id| id.trim().to_owned())
                .filter(|id| !id.is_empty() && seen.insert(id.clone()))
                .collect();
            provider.refresh_every = provider.refresh_every.trim().to_ascii_lowercase();
            seen.clear();
            provider.auto_include = std::mem::take(&mut provider.auto_include)
                .into_iter()
                .map(|pattern| pattern.trim().to_owned())
                .filter(|pattern| !pattern.is_empty() && seen.insert(pattern.clone()))
                .collect();
        }
        let active: HashSet<_> = config.providers.iter().map(|p| p.id.as_str()).collect();
        config
            .disabled_providers
            .retain(|id| active.contains(id.as_str()));
        config.former_providers.retain(|old, current| {
            valid_id(old)
                && old != "group"
                && !active.contains(old.as_str())
                && active.contains(current.as_str())
        });
        config.cors_origins = origins::clean(&config.cors_origins)?;
        config.group_match.retain(|_, rules| {
            let mut seen = HashSet::new();
            rules.retain(|rule| seen.insert(rule.as_str().to_owned()));
            !rules.is_empty()
        });
        config.group_placed.retain(|_, ids| {
            let mut seen = HashSet::new();
            ids.retain(|id| seen.insert(id.clone()));
            !ids.is_empty()
        });
        config.group_off.retain(|group, off| {
            if let Some(members) = config.groups.get(group) {
                off.retain(|m| {
                    members.contains(m)
                        || config
                            .group_match
                            .get(group)
                            .is_some_and(|r| r.iter().any(|r| r.matches(m, true)))
                });
            }
            !off.is_empty()
        });
        config.group_notes.retain(|_, note| {
            let line = note.split_whitespace().collect::<Vec<_>>().join(" ");
            *note = line
                .chars()
                .take(200)
                .collect::<String>()
                .trim_end()
                .to_owned();
            !note.is_empty()
        });
        config.refresh_templates()?;
        config.validate()?;
        Ok(config)
    }
}

pub fn data_dir() -> Result<PathBuf> {
    if let Some(path) = env::var_os("CRABFORGE_HOME") {
        let path = PathBuf::from(path);
        ensure!(path.is_absolute(), "CRABFORGE_HOME must be absolute");
        return Ok(path);
    }
    let root = if cfg!(windows) {
        env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"))
    } else {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
    };
    Ok(root
        .context("cannot locate user data folder")?
        .join(crate::APP_ID))
}

pub(crate) fn read_limited(path: &Path, limit: usize) -> std::io::Result<Vec<u8>> {
    read_open_file(File::open(path)?, limit)
}

pub(crate) fn open_regular_file(path: &Path) -> std::io::Result<(File, fs::Metadata)> {
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || crate::skills::tree::is_link(&metadata) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "expected a regular file",
        ));
    }
    Ok((file, metadata))
}

pub(crate) fn read_regular_limited(path: &Path, limit: usize) -> std::io::Result<Vec<u8>> {
    let (file, _) = open_regular_file(path)?;
    read_open_file(file, limit)
}

fn read_open_file(file: File, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "file exceeds size limit",
        ));
    }
    Ok(bytes)
}

pub fn load(dir: &Path) -> Result<Config> {
    match read_limited(&dir.join("settings.json"), MAX_CONFIG) {
        Ok(bytes) => Config::parse(std::str::from_utf8(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e.into()),
    }
}

pub fn snapshot(dir: &Path) -> Result<String> {
    load(dir)?.formatted()
}

impl Config {
    pub fn to_json(&self) -> Result<String> {
        nextjson::to_string(self).map_err(anyhow::Error::msg)
    }

    fn formatted(&self) -> Result<String> {
        nextjson::to_string_pretty(self).map_err(anyhow::Error::msg)
    }

    fn check_snapshot(&self, previous: &str) -> Result<()> {
        let formatted = self.formatted()?;
        if formatted == previous {
            return Ok(());
        }
        // An already-open client may have a snapshot formatted by an earlier release.
        let same = previous.len() <= MAX_CONFIG
            && nextjson::from_str::<Self>(previous)
                .is_ok_and(|old| old.formatted().is_ok_and(|old| old == formatted));
        ensure!(same, "configuration changed on disk; reload before saving");
        Ok(())
    }
}

/// Persist a learned choice only while the configured provider and endpoint still match.
/// Keep the settings lock and full configuration parse off the gateway runtime.
pub(crate) async fn remember_auth(dir: &Path, provider: &Provider, mode: AuthHeader) -> Result<()> {
    let dir = dir.to_owned();
    let id = provider.id.clone();
    let endpoint = provider.endpoints.anthropic.clone();
    let models_url = provider.endpoints.models_url.clone();
    let key_env = provider.key_env.clone();
    tokio::task::spawn_blocking(move || {
        // The live cache already has the selection. A busy editor must not
        // hold a successful upstream response indefinitely.
        let start = std::time::Instant::now();
        let _lock = settings_lock_while(
            &dir,
            Some(&|| start.elapsed() < std::time::Duration::from_secs(1)),
        )?;
        let mut cfg = load(&dir)?;
        if let Some(current) = cfg.providers.iter_mut().find(|p| p.id == id)
            && current.endpoints.auth_header == AuthHeader::Both
            && current.endpoints.anthropic == endpoint
            && current.endpoints.models_url == models_url
            && current.key_env == key_env
        {
            current.endpoints.auth_header = mode;
            write_settings(&dir, &cfg)?;
        }
        Ok(())
    })
    .await?
}

pub(crate) fn settings_lock(dir: &Path) -> Result<File> {
    settings_lock_while(dir, None)
}

pub(crate) fn settings_lock_while(dir: &Path, active: Option<&dyn Fn() -> bool>) -> Result<File> {
    fs::create_dir_all(dir)?;
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("settings.lock"))?;
    acquire_lock(&lock, active)?;
    Ok(lock)
}

/// Blocking callers can use the OS wait. MCP jobs must also release their
/// dispatch permit when the client disconnects while another process writes.
pub(crate) fn acquire_lock(file: &File, active: Option<&dyn Fn() -> bool>) -> Result<()> {
    let Some(active) = active else {
        return Ok(file.lock()?);
    };
    let mut delay = 2;
    loop {
        ensure!(active(), "operation cancelled");
        match file.try_lock() {
            Ok(()) => return Ok(()),
            Err(fs::TryLockError::WouldBlock) => {
                std::thread::sleep(std::time::Duration::from_millis(delay));
                delay = (delay * 2).min(50);
            }
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
}

pub fn save(dir: &Path, previous: &str, text: &str) -> Result<()> {
    save_configuration(dir, previous, text, None).map(|_| ())
}

/// Apply a local settings edit and reconcile project files only after releasing
/// the settings lock. A project conflict does not undo a saved router change.
pub fn save_and_sync_projects(dir: &Path, previous: &str, text: &str) -> Result<()> {
    if save_configuration(dir, previous, text, None)? {
        crate::project_mcp::library::sync_router(dir)
            .context("settings saved, project MCP sync incomplete")?;
    }
    Ok(())
}

pub fn save_with_provider_key(
    dir: &Path,
    previous: &str,
    text: &str,
    provider: &str,
    key: &str,
) -> Result<()> {
    save_configuration(dir, previous, text, Some((provider, key))).map(|_| ())
}

fn save_configuration(
    dir: &Path,
    previous: &str,
    text: &str,
    credential: Option<(&str, &str)>,
) -> Result<bool> {
    let _lock = settings_lock(dir)?;
    let current = load(dir)?;
    current.check_snapshot(previous)?;
    let cfg = current.parse_edit(text)?;
    let sync =
        current.mcp_router != cfg.mcp_router || (cfg.mcp_router && current.listen != cfg.listen);
    save_locked(dir, &current, cfg, credential)?;
    Ok(sync)
}

pub(crate) fn save_locked(
    dir: &Path,
    current: &Config,
    mut cfg: Config,
    credential: Option<(&str, &str)>,
) -> Result<()> {
    if let Some((_, key)) = credential {
        ensure!(!key.is_empty(), "provider API key is empty");
        validate_provider_key(key)?;
    }
    ensure!(
        !cfg.providers.iter().any(|p| p.id == "auto")
            || current.providers.iter().any(|p| p.id == "auto"),
        "provider ID auto is reserved for automatic model groups"
    );
    // Give a new credential its own reference so a failed settings write leaves
    // the previously active provider and credential untouched.
    let key_file = if let Some((provider, _)) = credential {
        let p = cfg
            .providers
            .iter_mut()
            .find(|p| p.id == provider)
            .context("provider not found")?;
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(|error| anyhow::anyhow!("OS randomness: {error}"))?;
        p.key_env = format!("CRABFORGE_KEY_{}", hex::encode_upper(random));
        Some(dir.join(&p.key_env))
    } else {
        None
    };
    crate::catalog::on_save(current, &mut cfg)?;
    cfg.refresh_templates()?;
    cfg.validate()?;
    crate::gateway::keys::before_edit(dir, current, &cfg)?;
    if let (Some((_, key)), Some(path)) = (credential, &key_file) {
        replace_contents(path, key.as_bytes(), None)?;
    }
    if let Err(error) = write_settings(dir, &cfg) {
        if let Some(path) = key_file {
            let _ = fs::remove_file(path);
        }
        return Err(error);
    }
    Ok(())
}

pub fn validate_provider_key(key: &str) -> Result<()> {
    ensure!(
        key.len() <= 4096 && key.bytes().all(|byte| byte.is_ascii_graphic()),
        "API key must contain at most 4096 printable ASCII characters without spaces"
    );
    Ok(())
}

pub fn provider_key(dir: &Path, name: &str) -> Result<Option<String>> {
    if name.is_empty() {
        return Ok(None);
    }
    if name.strip_prefix("CRABFORGE_KEY_").is_some_and(|suffix| {
        suffix.len() == 32 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
    }) {
        match read_regular_limited(&dir.join(name), 4096) {
            Ok(bytes) => {
                let value =
                    String::from_utf8(bytes).context("invalid local provider credential")?;
                validate_provider_key(&value)?;
                return Ok((!value.is_empty()).then_some(value));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => return Err(error).context("read local provider credential"),
        }
    }
    Ok(env::var(name).ok().filter(|key| !key.is_empty()))
}

pub(crate) fn settings_bytes(cfg: &Config) -> Result<Vec<u8>> {
    let bytes = cfg.formatted()?.into_bytes();
    ensure!(
        bytes.len() <= MAX_CONFIG,
        "formatted configuration exceeds 1 MiB"
    );
    Ok(bytes)
}

pub(crate) fn write_settings(dir: &Path, cfg: &Config) -> Result<()> {
    replace_contents(&dir.join("settings.json"), &settings_bytes(cfg)?, None)
}

pub(crate) fn replace_contents(
    destination: &Path,
    bytes: &[u8],
    permissions: Option<fs::Permissions>,
) -> Result<()> {
    replace_contents_with_time(destination, bytes, permissions, None)
}

pub(crate) fn replace_contents_with_time(
    destination: &Path,
    bytes: &[u8],
    permissions: Option<fs::Permissions>,
    modified: Option<std::time::SystemTime>,
) -> Result<()> {
    let dir = destination.parent().context("missing parent folder")?;
    #[cfg(not(windows))]
    let mut file = NamedTempFile::new_in(dir)?;
    #[cfg(windows)]
    let mut file = tempfile::Builder::new().make_in(dir, |path| {
        File::options().write(true).create_new(true).open(path)
    })?;
    if let Some(permissions) = permissions {
        file.as_file().set_permissions(permissions)?;
    }
    file.write_all(bytes)?;
    if let Some(modified) = modified {
        file.as_file().set_modified(modified)?;
    }
    file.as_file().sync_all()?;
    #[cfg(not(windows))]
    file.persist(destination)?;
    #[cfg(windows)]
    {
        let mut staged = file.into_temp_path();
        // std::fs::rename can replace a file held open by a reader that shares delete access.
        fs::rename(&staged, destination)
            .with_context(|| format!("cannot replace {}", destination.display()))?;
        staged.disable_cleanup(true);
    }
    Ok(())
}

pub(crate) fn private_file(
    dir: &Path,
    name: &str,
    create: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<Vec<u8>> {
    let path = dir.join(name);
    match read_limited(&path, 4096) {
        Ok(bytes) => return Ok(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    fs::create_dir_all(dir)?;
    let bytes = create()?;
    let mut f = NamedTempFile::new_in(dir)?;
    f.write_all(&bytes)?;
    f.as_file().sync_all()?;
    match f.persist_noclobber(&path) {
        Ok(_) => Ok(bytes),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
            Ok(read_limited(&path, 4096)?)
        }
        Err(e) => Err(e.error.into()),
    }
}

pub(crate) fn private_subdirectories(root: &Path, components: &[&str]) -> Result<PathBuf> {
    fs::create_dir_all(root)?;
    let mut path = root.to_owned();
    let mut directory = fs::DirBuilder::new();
    directory.recursive(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        directory.mode(0o700);
    }
    for &component in components {
        path.push(component);
        match directory.create(&path) {
            Ok(()) => (),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error.into()),
        }
        let metadata = fs::symlink_metadata(&path)?;
        ensure!(
            metadata.is_dir() && !crate::skills::tree::is_link(&metadata),
            "the account profile must use unlinked directories"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o077 != 0 {
                fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
            }
        }
    }
    Ok(path)
}

pub(crate) const GATEWAY_KEY_PREFIX: &str = "sk-forge-";

#[derive(Clone)]
pub(crate) struct GatewayKey {
    pub value: String,
    pub accept_legacy: bool,
}

impl From<String> for GatewayKey {
    fn from(value: String) -> Self {
        Self {
            value,
            accept_legacy: false,
        }
    }
}

pub(crate) fn gateway_key(dir: &Path) -> Result<GatewayKey> {
    let bytes = private_file(dir, "gateway.key", || {
        let mut b = [0; 32];
        getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("OS randomness: {e}"))?;
        Ok(format!("{GATEWAY_KEY_PREFIX}{}", hex::encode(b)).into_bytes())
    })?;
    if bytes.len() == 32 {
        return Ok(GatewayKey {
            value: format!("{GATEWAY_KEY_PREFIX}{}", hex::encode(bytes)),
            accept_legacy: true,
        });
    }
    let value = String::from_utf8(bytes).map_err(|_| anyhow::anyhow!("invalid gateway.key"))?;
    ensure!(
        value
            .strip_prefix(GATEWAY_KEY_PREFIX)
            .is_some_and(|suffix| {
                suffix.len() == 64 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
            }),
        "invalid gateway.key"
    );
    Ok(value.into())
}

pub fn token(dir: &Path) -> Result<String> {
    Ok(gateway_key(dir)?.value)
}

pub fn open_web(site: &str) -> Result<()> {
    open::that(crate::webchat::Site::from_name(site)?.url())?;
    Ok(())
}

pub fn open_plan_console(preset: &str) -> Result<()> {
    let url = match preset {
        "kimi-code" => "https://kimi.ai/code/console",
        "kimi-code-cn" => "https://www.kimi.com/code/console",
        "zai-coding" => "https://z.ai/manage-apikey/apikey-list",
        "zhipu-coding" => "https://bigmodel.cn/usercenter/proj-mgmt/apikeys",
        _ => anyhow::bail!("this provider has no subscription console"),
    };
    open::that_detached(url).context("open the provider's subscription console")
}

pub(crate) fn kimi_code(url: &url::Url) -> bool {
    url.scheme() == "https"
        && matches!(url.host_str(), Some("api.kimi.ai" | "api.kimi.com"))
        && url.path().starts_with("/coding/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_provider_keys_require_regular_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let name = "CRABFORGE_KEY_0123456789ABCDEF0123456789ABCDEF";
        let path = dir.path().join(name);
        fs::create_dir(&path)?;
        assert!(provider_key(dir.path(), name).is_err());
        fs::remove_dir(&path)?;
        fs::write(&path, b"fixture-key")?;
        assert_eq!(
            provider_key(dir.path(), name)?.as_deref(),
            Some("fixture-key")
        );
        #[cfg(unix)]
        {
            let alias = "CRABFORGE_KEY_FEDCBA9876543210FEDCBA9876543210";
            std::os::unix::fs::symlink(&path, dir.path().join(alias))?;
            assert!(provider_key(dir.path(), alias).is_err());
        }
        Ok(())
    }

    #[tokio::test]
    async fn learned_auth_respects_concurrent_credential_and_editor_changes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let initial = r#"{"providers":[{"id":"relay","models":["m"],"key_env":"FIRST","endpoints":{"anthropic":"https://relay.example.org"}}]}"#;
        save(root, &snapshot(root)?, initial)?;
        let original = load(root)?;
        let provider = &original.providers[0];
        let lock = settings_lock(root)?;
        let pending = remember_auth(root, provider, AuthHeader::Bearer);
        tokio::pin!(pending);
        // An editor has the lock. The runtime must remain responsive while
        // the choice is pending, then the write must use the latest settings.
        tokio::select! {
            result = &mut pending => panic!("write finished while locked: {result:?}"),
            _ = tokio::time::sleep(std::time::Duration::from_millis(20)) => (),
        }
        let mut changed = original.clone();
        changed.providers[0].key_env = "SECOND".into();
        write_settings(root, &changed)?;
        drop(lock);
        pending.await?;
        assert_eq!(
            load(root)?.providers[0].endpoints.auth_header,
            AuthHeader::Both
        );
        changed.providers[0].endpoints.auth_header = AuthHeader::ApiKey;
        write_settings(root, &changed)?;
        remember_auth(root, &changed.providers[0], AuthHeader::Bearer).await?;
        assert_eq!(
            load(root)?.providers[0].endpoints.auth_header,
            AuthHeader::ApiKey
        );
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn settings_remain_readable_during_atomic_replacement() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        let original = r#"{"listen":"127.0.0.1:3425"}"#;
        let updated = r#"{"listen":"127.0.0.1:3426"}"#;
        fs::write(&path, original)?;
        let previous = snapshot(dir.path())?;
        let mut reader = File::open(&path)?;

        save(dir.path(), &previous, updated)?;

        let mut old_contents = String::new();
        reader.read_to_string(&mut old_contents)?;
        assert_eq!(old_contents, original);
        assert_eq!(load(dir.path())?.listen.port(), 3426);
        assert!(save(dir.path(), &previous, original).is_err());
        Ok(())
    }

    #[test]
    fn legacy_settings_keep_defaults_wire_names_and_snapshot_equality() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let legacy = r#"{"listen":"[::1]:3425","providers":[{"id":"relay","models":["m"],"noStandIn":true,"endpoints":{"chat":"http://127.0.0.1:1/v1","auth_header":"both"},"model_protocols":{"m":{"native_endpoints":[],"preferred_endpoint":"/v1/messages"}}}],"groups":{"g":[]},"group_match":{"g":["relay/*"]}}"#;
        let legacy = legacy.replace(
            "preferred_endpoint",
            crate::catalog::LEGACY_RELAY_PREFERENCE,
        );
        fs::write(dir.path().join("settings.json"), &legacy)?;
        // Serialized by the legacy editor, including its default and omitted fields.
        let previous = r#"{"listen":"[::1]:3425","providers":[{"id":"relay","endpoints":{"chat":"http://127.0.0.1:1/v1","responses":"","anthropic":"","gemini":""},"key_env":"","models":["m"],"no_stand_in":true,"model_protocols":{"m":{"native_endpoints":[],"preferred_endpoint":"/v1/messages"}}}],"groups":{"g":[]},"group_match":{"g":["relay/*"]},"peer_listen":"","allowed_peers":[]}"#;
        let previous = previous.replace(
            "preferred_endpoint",
            crate::catalog::LEGACY_RELAY_PREFERENCE,
        );
        let before = snapshot(dir.path())?;
        assert!(before.contains("preferred_endpoint"));
        save(dir.path(), &previous, &legacy)?;
        let reordered: BTreeMap<String, nextjson::Value> = nextjson::from_str(&previous).unwrap();
        save(
            dir.path(),
            &nextjson::to_string(&reordered).unwrap(),
            &legacy,
        )?;
        assert_eq!(snapshot(dir.path())?, before);
        assert!(save(dir.path(), "{}", &legacy).is_err());
        assert_eq!(Config::parse("{}")?.listen, Config::default().listen);
        for invalid in [r#"{"providers":[],"providers":[]}"#, r#"{"unknown":0}"#] {
            assert!(Config::parse(invalid).is_err(), "{invalid}");
        }
        Ok(())
    }

    #[test]
    fn api_key_headers_match_vendor_and_protocol() -> Result<()> {
        for (base, protocol, header, value) in [
            (
                "https://resource.openai.azure.com/openai/deployments/old?api-version=2024-01-01",
                "chat",
                "api-key",
                "example",
            ),
            (
                "https://bedrock-mantle.us-east-1.api.aws/anthropic",
                "anthropic",
                "x-api-key",
                "example",
            ),
            (
                "https://bedrock-runtime.us-east-1.amazonaws.com/anthropic",
                "anthropic",
                "x-api-key",
                "example",
            ),
            (
                "https://bedrock-runtime.us-east-1.amazonaws.com/openai/v1",
                "chat",
                "authorization",
                "Bearer example",
            ),
            (
                "https://api.anthropic.com",
                "anthropic",
                "x-api-key",
                "example",
            ),
            (
                "https://generativelanguage.googleapis.com/v1beta",
                "gemini",
                "x-goog-api-key",
                "example",
            ),
            (
                "https://api.openai.com/v1",
                "chat",
                "authorization",
                "Bearer example",
            ),
        ] {
            let url = api_base(base, protocol)?;
            let request = authenticate(
                crate::exchange::Submission::get(url.as_str()),
                &url,
                protocol,
                "example",
                AuthHeader::Both,
            )
            .segments(Vec::new())?;
            assert_eq!(request.request.headers.len(), 1);
            assert_eq!(
                request
                    .request
                    .headers
                    .get(header)
                    .unwrap()
                    .to_str()
                    .unwrap(),
                value
            );
            if header == "api-key" {
                assert_eq!(request.url.path(), "/openai/v1");
            }
        }
        let url = api_base("https://api.deepseek.com/anthropic", "anthropic")?;
        let request = authenticate(
            crate::exchange::Submission::get(url.as_str()),
            &url,
            "anthropic",
            "example",
            AuthHeader::Both,
        )
        .segments(Vec::new())?;
        assert_eq!(
            request
                .request
                .headers
                .get("authorization")
                .unwrap()
                .to_str()
                .unwrap(),
            "Bearer example"
        );
        assert_eq!(
            request
                .request
                .headers
                .get("x-api-key")
                .unwrap()
                .to_str()
                .unwrap(),
            "example"
        );
        Ok(())
    }
}
