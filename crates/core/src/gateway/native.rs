use super::{Api, Config, Format, Provider, ark, decision, minimax};
use crate::catalog::RelayEndpoint;
use crate::config::{Compact, GroupContext, ResolvedGroups};
use crate::media::video;
use std::collections::BTreeMap;
use std::num::NonZeroU32;

/// The wire protocols the upstream accepts directly, and the one to put in an agent's catalog.
#[derive(Clone, Copy, Default)]
pub struct NativeProtocols {
    context: Option<NonZeroU32>,
    full_context: Option<NonZeroU32>,
    output: Option<NonZeroU32>,
    compact: Option<NonZeroU32>,
    explicit_context: bool,
    claude: bool,
    chat: bool,
    responses: bool,
    messages: bool,
    decisions: bool,
    system_one: bool,
    videos: bool,
    decision_classifier: bool,
    decision_only: bool,
    pub(crate) max_tier: Option<crate::config::ModelTier>,
    pub(crate) priority: bool,
    pub(crate) text: bool,
    pub(crate) images: bool,
    pub(crate) efforts: u8,
    preferred: Option<Format>,
}

impl NativeProtocols {
    pub(crate) fn speeds(self) -> Option<&'static [crate::catalog::ServiceTier]> {
        let tiers = crate::catalog::ServiceTier::speeds(self.max_tier?);
        Some(if self.priority { tiers } else { &tiers[1..] })
    }

    pub(super) fn service_tiers(
        self,
        listed: Option<&[crate::catalog::ServiceTier]>,
    ) -> Option<&[crate::catalog::ServiceTier]> {
        use crate::catalog::ServiceTier;
        // A saved API can narrow the directory's offers. Retain upstream
        // labels when the directory and the selected protocol agree.
        listed
            .filter(|entries| {
                (self.chat || self.responses || self.max_tier.is_some())
                    && ServiceTier::maximum(entries) == self.max_tier
                    && self.priority == entries.iter().any(|t| t.id == "priority")
            })
            .or_else(|| self.speeds())
    }

    pub fn context_window(self) -> Option<u32> {
        self.context.map(NonZeroU32::get)
    }

    pub(super) fn extended_window(self) -> Option<u32> {
        self.full_context
            .filter(|n| Some(*n) > self.context)
            .map(NonZeroU32::get)
    }

    pub fn max_output_tokens(self) -> Option<u32> {
        self.output.map(NonZeroU32::get)
    }

    pub fn compact_at(self) -> Option<u32> {
        self.compact.map(NonZeroU32::get)
    }

    pub(crate) fn effort_levels(self) -> impl Iterator<Item = &'static str> {
        [
            "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
        ]
        .into_iter()
        .filter(move |level| {
            crate::config::effort::rank(level).is_some_and(|rank| self.efforts & (1 << rank) != 0)
        })
    }

    // Apply client presentation only after folding the whole route tree. An
    // agent override for one leaf never changes the capacity of another route.
    pub(crate) fn for_agent(mut self, cfg: &Config, agent: &str, id: &str) -> Self {
        if let Some(window) = cfg.agent_window(agent, id).and_then(NonZeroU32::new) {
            self.explicit_context = true;
            self.context = Some(window);
            self.full_context = Some(window);
            self.output = self.output.map(|n| n.min(window));
        }
        if !Compact::supports_policy(agent) {
            return self;
        }
        let policy = cfg.compact_policy(agent);
        if policy == Compact::Off {
            self.context = self.full_context.or(self.context);
        }
        let window = self.context_window();
        let default = match policy {
            Compact::At(n) => Some(n.get()),
            Compact::On
                if !(self.explicit_context
                    || agent == "grok" && !cfg.agent_compact.contains_key(agent)
                    || agent == "claude" && self.claude) =>
            {
                window.map(|_| 272_000)
            }
            _ => None,
        };
        let mut limit = self.compact_at().or(default);
        if agent == "codex"
            && let Some(&pct) = cfg.agent_compact_pct.get(agent)
        {
            let base = limit.into_iter().chain(window).min();
            limit = base.map(|n| ((u64::from(n) * u64::from(pct) / 100) as u32).max(1));
        }
        self.compact = limit
            .filter(|n| window.is_none_or(|w| *n < w))
            .and_then(NonZeroU32::new);
        self
    }

    pub(super) fn with_compact(mut self, compact: Option<NonZeroU32>) -> Self {
        self.compact = compact.or(self.compact);
        self
    }

    pub(super) fn catalog_model(config: &Config, p: &Provider, model: &str) -> Self {
        let mut info = Self::model(p, model).with_compact(config.provider_compact(&p.id, model));
        info.text = info.conversational(p, model);
        if info.text {
            info.images = p
                .catalog_specs
                .get(model)
                .and_then(|s| s.modalities.as_ref())
                .is_some_and(|m| m.input.iter().any(|kind| kind == "image"));
            for level in config.model_levels(p, model) {
                if let Some(rank) = crate::config::effort::rank(level) {
                    info.efforts |= 1 << rank;
                }
            }
        }
        info
    }

    pub(super) fn model(p: &Provider, model: &str) -> Self {
        let (context, output) = p.token_limits(model);
        let explicit_context = p.contexts.contains_key(model) || p.contexts.contains_key("*");
        let extended = p
            .catalog_specs
            .get(model)
            .and_then(|spec| spec.max_context_window);
        let full = if explicit_context {
            context
        } else {
            context.max(extended)
        };
        let protocols = Self::endpoints_for(p, model);
        let max_tier = p.tier_for(model, protocols);
        Self {
            context: context.and_then(NonZeroU32::new),
            full_context: full.and_then(NonZeroU32::new),
            output: output.and_then(NonZeroU32::new),
            explicit_context,
            max_tier,
            priority: p.has_priority(model, max_tier),
            claude: p.original_id(model).rsplit('/').next().is_some_and(|leaf| {
                let id = leaf.to_ascii_lowercase();
                id.starts_with("claude-") || id.contains("anthropic.claude-")
            }),
            ..protocols
        }
    }

    pub(crate) fn endpoints_for(p: &Provider, model: &str) -> Self {
        if p.offline_gguf.is_some()
            || p.web_site.is_some()
            || p.subscription().is_some()
            || p.subscription_plugin.is_some()
        {
            return Self {
                chat: true,
                preferred: Some(Format::Chat),
                ..Self::default()
            };
        }
        if let Some(&choice) = p.model_apis.get(model) {
            let preferred = choice.conversation().and_then(Api::format);
            return Self {
                chat: preferred == Some(Format::Chat),
                responses: preferred == Some(Format::Responses),
                messages: preferred == Some(Format::Messages),
                system_one: preferred.is_none(),
                decision_classifier: preferred.is_none(),
                decision_only: preferred.is_none(),
                preferred,
                ..Self::default()
            };
        }
        if video::only(p, model) {
            return Self {
                videos: true,
                ..Self::default()
            };
        }
        let original = p.original_id(model);
        if minimax::destination(&p.endpoints, original).is_some()
            || ark::image_model(&p.endpoints, original)
        {
            return Self::default();
        }
        if decision::only(p, model) {
            return Self {
                decisions: decision::decisions_url(p, model).is_some(),
                system_one: true,
                decision_classifier: true,
                decision_only: true,
                ..Self::default()
            };
        }
        let chat = Api::Chat("chat/completions").url(p, model).is_some();
        let responses_url = Api::Responses("responses").url(p, model);
        let responses = responses_url.is_some();
        let messages = Api::Messages("messages").url(p, model).is_some();
        let gemini = Api::Gemini("generateContent").url(p, model).is_some();
        let decisions = decision::decisions_url(p, model).is_some();
        let system_one = decision::system_one_url(p, model).is_some();
        let leaf = original
            .rsplit('/')
            .next()
            .unwrap_or(model)
            .to_ascii_lowercase();
        let openai = leaf.starts_with("gpt-")
            || leaf.starts_with("codex")
            || leaf
                .strip_prefix('o')
                .is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit()));
        let prefers_responses = responses_url.as_ref().is_some_and(|url| {
            url.host_str() == Some("api-inference.modelscope.cn")
                || p.id == "modelscope"
                || (openai
                    && (p.id == "copilot"
                        || matches!(url.host_str(), Some("api.openai.com" | "api.pipellm.ai"))
                        || crate::config::azure(url)))
                || (crate::bedrock::scope(url).is_some()
                    && leaf.contains("openai.gpt-")
                    && !leaf.contains("gpt-oss"))
        });
        let hints = p.model_protocols.get(model);
        let native = hints.and_then(|h| h.native_endpoints.as_ref());
        let chat = chat && native.is_none_or(|n| n.contains(&RelayEndpoint::Chat));
        let responses = responses && native.is_none_or(|n| n.contains(&RelayEndpoint::Responses));
        let messages = messages && native.is_none_or(|n| n.contains(&RelayEndpoint::Messages));
        let advertised = match hints.and_then(|h| h.preferred_endpoint) {
            Some(RelayEndpoint::Chat) if chat => Some(Format::Chat),
            Some(RelayEndpoint::Responses) if responses => Some(Format::Responses),
            Some(RelayEndpoint::Messages) if messages => Some(Format::Messages),
            _ => None,
        };
        let decision_only = (decisions || system_one)
            && !chat
            && !responses
            && !messages
            && (!gemini
                || native.is_some_and(|set| {
                    set.contains(&RelayEndpoint::Decisions)
                        || set.contains(&RelayEndpoint::SystemOne)
                }));
        let preferred = if decision_only || native.is_some_and(|set| set.is_empty()) {
            None
        } else if advertised.is_some() {
            advertised
        } else if prefers_responses && responses {
            Some(Format::Responses)
        } else if messages && (leaf.starts_with("claude") || leaf.contains("anthropic.claude")) {
            Some(Format::Messages)
        } else if chat {
            Some(Format::Chat)
        } else if gemini && leaf.starts_with("gemini") {
            Some(Format::Gemini)
        } else if responses {
            Some(Format::Responses)
        } else if messages {
            Some(Format::Messages)
        } else {
            gemini.then_some(Format::Gemini)
        };
        Self {
            chat,
            responses,
            messages,
            decisions,
            system_one,
            videos: video::route(p, model).is_some(),
            decision_only,
            decision_classifier: decision_only
                || decisions && p.original_id(model) == decision::LUNA
                || system_one
                    && matches!(
                        p.original_id(model),
                        "decision-model-preview" | "doubao-seed-2-1-lite-260915"
                    ),
            preferred,
            ..Self::default()
        }
    }

    pub(super) fn group(window: GroupContext, mut members: impl Iterator<Item = Self>) -> Self {
        let mut common = members.next().unwrap_or_default();
        let mut prefers_responses = common.preferred == Some(Format::Responses);
        for member in members {
            // Media and embedding routes can share the group, but do not
            // determine a chat client's window, output limit or protocol.
            if common.text != member.text {
                let videos = common.videos || member.videos;
                let classifier = common.decision_classifier || member.decision_classifier;
                if member.text {
                    common = member;
                    prefers_responses = member.preferred == Some(Format::Responses);
                }
                common.videos = videos;
                common.decision_classifier = classifier;
                continue;
            }
            // A classifier is never a conversation candidate. Its smaller
            // window or different protocol must not constrain a mixed group.
            if common.decision_only != member.decision_only {
                if common.decision_only {
                    common = member;
                    prefers_responses = member.preferred == Some(Format::Responses);
                }
                common.decision_classifier = true;
                continue;
            }
            let choose = |a: Option<NonZeroU32>, b| {
                if window == GroupContext::Smallest {
                    a.into_iter().chain(b).min()
                } else {
                    a.max(b)
                }
            };
            let selected = choose(common.context, member.context);
            common.full_context = choose(common.full_context, member.full_context);
            // Only the member that determines the advertised size can exempt
            // the group from the default working window. Preserve ties.
            common.explicit_context = (selected == common.context && common.explicit_context)
                || (selected == member.context && member.explicit_context);
            common.context = selected;
            common.claude &= member.claude;
            // A menu choice must work on every conversational fallback.
            common.efforts &= member.efforts;
            common.images &= member.images;
            common.max_tier = common.max_tier.max(member.max_tier);
            common.priority |= member.priority;
            common.output = common.output.into_iter().chain(member.output).min();
            common.compact = common.compact.into_iter().chain(member.compact).min();
            common.chat &= member.chat;
            common.responses &= member.responses;
            common.messages &= member.messages;
            common.decisions &= member.decisions;
            common.system_one &= member.system_one;
            common.videos |= member.videos;
            common.decision_classifier |= member.decision_classifier;
            prefers_responses |= member.preferred == Some(Format::Responses);
        }
        if let GroupContext::Fixed(n) = window {
            common.explicit_context = true;
            common.context = Some(n);
            common.full_context = Some(n);
        }
        if let (Some(context), Some(output)) = (common.context, common.output) {
            common.output = Some(output.min(context));
        }
        common.preferred = (common.responses && prefers_responses).then_some(Format::Responses);
        common
    }

    pub fn pi_api(self) -> &'static str {
        match self.preferred {
            Some(Format::Responses) => "openai-responses",
            Some(Format::Messages) => "anthropic-messages",
            Some(Format::Gemini) => "google-generative-ai",
            _ => "openai-completions",
        }
    }

    pub fn preferred_api(self) -> Option<super::ModelApi> {
        use super::ModelApi;
        Some(match self.preferred {
            Some(Format::Chat) => ModelApi::Chat,
            Some(Format::Responses) => ModelApi::Responses,
            Some(Format::Messages) => ModelApi::Anthropic,
            Some(Format::Gemini) => ModelApi::Gemini,
            None if self.system_one => ModelApi::Decide,
            None => return None,
        })
    }

    pub fn omp_api(self) -> &'static str {
        self.pi_api()
    }

    pub fn responds_natively(self) -> bool {
        self.responses
    }

    pub(crate) fn chats_natively(self) -> bool {
        self.chat
    }

    pub fn messages_natively(self) -> bool {
        self.messages
    }

    pub(crate) fn decision_classifier(self) -> bool {
        self.decision_classifier
    }

    pub(crate) fn decision_only(self) -> bool {
        self.decision_only
    }

    // This controls catalog presentation only. A shared OpenAI base URL may
    // serve several kinds without advertising per-model endpoint metadata.
    pub(crate) fn conversational(self, provider: &Provider, model: &str) -> bool {
        if self.preferred.is_none() {
            return false;
        }
        if let Some(m) = provider
            .catalog_specs
            .get(model)
            .and_then(|spec| spec.modalities.as_ref())
            .filter(|m| !m.output.is_empty())
        {
            return m.output.iter().any(|kind| kind == "text");
        }
        conversational_name(provider.original_id(model))
    }
}

pub(crate) fn conversational_name(id: &str) -> bool {
    let leaf = id.rsplit('/').next().unwrap_or(id);
    !leaf.split(['-', '_', '.']).any(|part| {
        [
            "embed",
            "embedding",
            "embeddings",
            "rerank",
            "reranker",
            "tts",
            "whisper",
        ]
        .iter()
        .any(|kind| part.eq_ignore_ascii_case(kind))
    }) && !leaf.starts_with("gpt-image-")
        && !leaf.starts_with("dall-e-")
}

impl NativeProtocols {
    pub(super) fn endpoints(self) -> Vec<&'static str> {
        [
            (self.chat, "/v1/chat/completions"),
            (self.responses, "/v1/responses"),
            (self.messages, "/v1/messages"),
            (self.decisions, "/v1/decisions"),
            (self.system_one, "/v1/systemone"),
            (self.videos, "/v1/videos"),
        ]
        .into_iter()
        .filter_map(|(served, path)| served.then_some(path))
        .collect()
    }

    pub(super) fn preferred_endpoint(self) -> Option<&'static str> {
        match self.preferred? {
            Format::Chat => Some("/v1/chat/completions"),
            Format::Responses => Some("/v1/responses"),
            Format::Messages => Some("/v1/messages"),
            Format::Gemini => None,
        }
    }
}

pub struct AgentCatalog {
    pub ids: Vec<String>,
    pub protocols: BTreeMap<String, NativeProtocols>,
}

impl AgentCatalog {
    pub fn new(config: &Config, groups: &ResolvedGroups, agent: &str) -> anyhow::Result<Self> {
        Self::build(config, groups, agent, config.agent_model_ids(groups), None)
    }

    /// Launchers accept exact legacy selections, including an explicitly
    /// requested hidden model. Other hidden models stay out of the menu.
    pub fn for_launch(
        config: &Config,
        agent: &str,
        requested: &str,
    ) -> anyhow::Result<(Self, String)> {
        let (catalog, model, _) = Self::resolve_launch(config, agent, requested, None)?;
        Ok((catalog, model))
    }

    /// Prefer the exact ID or its recorded rename before interpreting a client
    /// suffix. A known non-conversational model must still fail validation.
    pub(crate) fn resolve_launch<'a>(
        config: &Config,
        agent: &str,
        requested: &str,
        alternative: Option<(&str, &'a str)>,
    ) -> anyhow::Result<(Self, String, Option<&'a str>)> {
        let groups = config.resolved_groups();
        let ids = config.agent_model_ids(&groups);
        let resolve = |name: &str| {
            if ids.iter().any(|id| id == name) || config.is_variant_id(name) {
                Some(name.to_owned())
            } else {
                groups.client_reference(config, name)
            }
        };
        let (selected, suffix) = resolve(requested)
            .map(|id| (id, None))
            .or_else(|| {
                let (base, suffix) = alternative?;
                Some((resolve(base)?, Some(suffix)))
            })
            .ok_or_else(|| anyhow::anyhow!("model is missing from the gateway configuration"))?;
        let catalog = Self::build(config, &groups, agent, ids, Some(&selected))?;
        Ok((catalog, selected, suffix))
    }

    fn build(
        config: &Config,
        groups: &ResolvedGroups,
        agent: &str,
        mut ids: Vec<String>,
        selected: Option<&str>,
    ) -> anyhow::Result<Self> {
        // The agy menu synthesizes :effort IDs. Keep non-text identifiers in
        // its lookup table to reserve those names, never in the launch menu.
        let protocols =
            client_protocols(config, groups, agent, agent == "agy" && selected.is_some())?;
        let conversational = |id: &str| protocols.get(id).is_some_and(|p| p.text);
        let hidden = config.unlisted_model_ids(groups);
        ids.retain(|id| {
            conversational(id) && (selected == Some(id.as_str()) || !hidden.contains(id))
        });
        if let Some(id) = selected {
            anyhow::ensure!(
                conversational(id),
                "model is unavailable for conversations: {id}"
            );
            if !ids.iter().any(|m| m == id) {
                ids.push(id.to_owned());
            }
        }
        Ok(Self { ids, protocols })
    }
}

pub fn agent_protocols(
    config: &Config,
    groups: &ResolvedGroups,
    agent: &str,
) -> anyhow::Result<BTreeMap<String, NativeProtocols>> {
    client_protocols(config, groups, agent, false)
}

fn client_protocols(
    config: &Config,
    groups: &ResolvedGroups,
    agent: &str,
    reserve_non_text: bool,
) -> anyhow::Result<BTreeMap<String, NativeProtocols>> {
    let mut catalog = native_protocols(config, groups)?;
    catalog.retain(|id, info| {
        if info.text {
            *info = info.for_agent(config, agent, id);
        }
        info.text || reserve_non_text
    });
    Ok(catalog)
}

pub fn native_protocols(
    config: &Config,
    groups: &ResolvedGroups,
) -> anyhow::Result<BTreeMap<String, NativeProtocols>> {
    let mut catalog = BTreeMap::new();
    for provider in &config.providers {
        if provider.account_only() || config.disabled_providers.contains(&provider.id) {
            continue;
        }
        // Most providers already have all their endpoints. Do not duplicate a
        // large directory and its metadata just to expand Console defaults.
        let mut endpoints = provider.endpoints.clone();
        crate::opencode::Console::fill_missing(&mut endpoints);
        let expanded;
        let p = if endpoints != provider.endpoints {
            expanded = Provider {
                endpoints,
                ..provider.clone()
            };
            &expanded
        } else {
            provider
        };
        for model in p
            .models
            .iter()
            .chain(p.variant_ids())
            .filter(|m| !p.delisted(m))
        {
            catalog.insert(
                format!("{}/{model}", p.id),
                NativeProtocols::catalog_model(config, p, model),
            );
        }
    }
    for name in Config::group_order(&groups.members)? {
        if config.disabled_groups.contains(name) {
            continue;
        }
        let off = config
            .group_off
            .get(name)
            .filter(|_| !config.group_picks.contains_key(name));
        let members = &groups.members[name];
        let saved = groups.display_members(config, name);
        let common = NativeProtocols::group(
            config.group_context.get(name).copied().unwrap_or_default(),
            saved
                .iter()
                .zip(members)
                .filter(|(id, _)| !off.is_some_and(|off| off.contains(*id)))
                .filter_map(|(_, m)| catalog.get(m).copied()),
        );
        catalog.insert(
            format!("group/{name}"),
            common.with_compact(config.provider_compact("group", name)),
        );
    }
    for (id, target) in &groups.aliases {
        if let Some(&info) = catalog.get(target) {
            catalog.entry(id.clone()).or_insert(info);
        }
    }
    for p in &config.providers {
        for model in p.models.iter().chain(p.variant_ids()) {
            if let Some(&info) = catalog.get(&format!("{}/{model}", p.id)) {
                catalog.entry(model.clone()).or_insert(info);
            }
        }
    }
    Ok(catalog)
}

#[test]
fn tier_catalogs_follow_reachable_protocols_and_exact_directory_offers() -> anyhow::Result<()> {
    use crate::config::{ModelApi, ModelTier};
    let mut p: Provider = nextjson::from_value(nextjson::json!({
        "id":"relay","models":["gpt-6-astra","ultra","messages","empty","other"],
        "endpoints":{"responses":"https://api.openai.com/v1","chat":"https://api.openai.com/v1","anthropic":"https://relay.invalid"},
        "model_directory":{"fetched_at":1,"available":[],"service_tiers":{
            "gpt-6-astra":[{"id":"priority"}],"ultra":[{"id":"ultrafast"}],"messages":[{"id":"priority"}],"empty":[{"id":"priority"}],"other":[{"id":"flex"}]}},
        "model_protocols":{"messages":{"native_endpoints":["/v1/messages"]},"empty":{"native_endpoints":[]}}
    })).map_err(anyhow::Error::msg)?;
    for name in ["empty", "messages", "other"] {
        assert_eq!(p.max_tier(name), None);
    }
    assert_eq!(p.max_tier("gpt-6-astra"), Some(ModelTier::Priority));
    assert!(!p.supports_tier("ultra", ModelTier::Priority));
    let ultra = NativeProtocols::model(&p, "ultra");
    let entry = crate::client_setup::codex_catalog_entry("relay/ultra", 1, ultra);
    assert_eq!(entry["service_tiers"].as_array().unwrap().len(), 1);
    assert_eq!(entry["service_tiers"][0]["id"].as_str(), Some("ultrafast"));
    assert!(entry.get("additional_speed_tiers").is_none());
    let mixed = NativeProtocols::group(
        GroupContext::default(),
        [ultra, NativeProtocols::model(&p, "gpt-6-astra")].into_iter(),
    );
    assert_eq!(mixed.speeds().unwrap().len(), 2);
    p.set_model_api("ultra", Some(ModelApi::Chat))?;
    assert_eq!(p.max_tier("ultra"), None);
    p.set_model_api("messages", Some(ModelApi::Responses))?;
    assert_eq!(p.max_tier("messages"), Some(ModelTier::Priority));
    p.remote_gateway = true;
    p.model_directory.as_mut().unwrap().service_tiers.clear();
    assert_eq!(p.max_tier("gpt-6-astra"), None);
    Ok(())
}

#[test]
fn compaction_follows_the_member_that_sets_the_window() -> anyhow::Result<()> {
    let mut cfg = Config::parse(
        r#"{
        "providers":[{"id":"p","models":["manual","listed","claude-a","claude-b"],
          "endpoints":{"chat":"https://example.org/v1"}, "contexts":{"manual":500000},
          "catalog_specs":{"listed":{"context_window":800000,"max_context_window":1000000},"claude-a":{"context_window":600000},"claude-b":{"context_window":600000}}}],
        "groups":{"wide":["p/manual","p/listed"],"narrow":["p/listed","p/manual"],
          "claudes":["p/claude-a","p/claude-b"],"nested":["group/claudes"],"mixed":["group/claudes","p/listed"]},
        "group_context":{"narrow":"smallest"}
    }"#,
    )?;
    let groups = cfg.resolved_groups();
    let codex = agent_protocols(&cfg, &groups, "codex")?;
    assert_eq!(codex["group/wide"].compact_at(), Some(272000));
    assert_eq!(codex["group/narrow"].compact_at(), None);
    assert_eq!(codex["group/claudes"].compact_at(), Some(272000));
    let claude = agent_protocols(&cfg, &groups, "claude")?;
    assert_eq!(claude["group/nested"].compact_at(), None);
    assert_eq!(claude["group/mixed"].compact_at(), Some(272000));
    cfg.compact = Some(Compact::Off);
    cfg.agent_compact.insert("claude".into(), Compact::Window);
    let full = agent_protocols(&cfg, &groups, "codex")?;
    assert_eq!(full["group/wide"].context_window(), Some(1000000));
    assert_eq!(full["group/narrow"].context_window(), Some(500000));
    assert_eq!(
        agent_protocols(&cfg, &groups, "claude")?["group/wide"].context_window(),
        Some(800000)
    );
    assert_eq!(
        agent_protocols(&cfg, &groups, "opencode")?["group/wide"].context_window(),
        Some(800000)
    );
    cfg.model_compact.insert("p/claude-a".into(), 220000);
    cfg.agent_compact_pct.insert("codex".into(), 100);
    for agent in ["claude", "codex"] {
        let catalog = agent_protocols(&cfg, &groups, agent)?;
        assert_eq!(catalog["group/nested"].compact_at(), Some(220000));
        assert_eq!(catalog["p/manual"].compact_at(), None);
    }
    Ok(())
}
