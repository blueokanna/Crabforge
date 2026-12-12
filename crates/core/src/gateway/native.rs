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
    preferred: Option<Format>,
}

impl NativeProtocols {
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
        Self {
            context: context.and_then(NonZeroU32::new),
            full_context: full.and_then(NonZeroU32::new),
            output: output.and_then(NonZeroU32::new),
            explicit_context,
            claude: model.rsplit('/').next().is_some_and(|leaf| {
                let id = leaf.to_ascii_lowercase();
                id.starts_with("claude-") || id.contains("anthropic.claude-")
            }),
            ..Self::endpoints_for(p, model)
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
        if video::only(p, model) {
            return Self {
                videos: true,
                ..Self::default()
            };
        }
        if minimax::destination(&p.endpoints, model).is_some()
            || ark::image_model(&p.endpoints, model)
        {
            return Self::default();
        }
        if decision::only(p, model) {
            return Self {
                decisions: decision::decisions_url(p, model).is_some(),
                system_one: true,
                decision_classifier: true,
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
        let leaf = model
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
        let preferred = if native.is_some_and(|set| set.is_empty()) {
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
            decision_classifier: (decisions || system_one) && preferred.is_none()
                || decisions && model == decision::LUNA
                || system_one
                    && matches!(
                        model,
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

    pub fn omp_api(self) -> &'static str {
        self.pi_api()
    }

    pub fn responds_natively(self) -> bool {
        self.responses
    }

    pub fn messages_natively(self) -> bool {
        self.messages
    }

    pub(crate) fn decision_classifier(self) -> bool {
        self.decision_classifier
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
        let leaf = model.rsplit('/').next().unwrap_or(model);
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

pub fn agent_protocols(
    config: &Config,
    groups: &ResolvedGroups,
    agent: &str,
) -> anyhow::Result<BTreeMap<String, NativeProtocols>> {
    let mut catalog = native_protocols(config, groups)?;
    for (id, info) in &mut catalog {
        *info = info.for_agent(config, agent, id);
    }
    Ok(catalog)
}

pub fn native_protocols(
    config: &Config,
    groups: &ResolvedGroups,
) -> anyhow::Result<BTreeMap<String, NativeProtocols>> {
    let mut catalog = BTreeMap::new();
    for provider in &config.providers {
        if config.disabled_providers.contains(&provider.id) {
            continue;
        }
        let mut p = provider.clone();
        crate::opencode::Console::fill_missing(&mut p.endpoints);
        for model in p.models.iter().filter(|m| !p.delisted(m)) {
            catalog.insert(
                format!("{}/{model}", p.id),
                NativeProtocols::model(&p, model)
                    .with_compact(config.provider_compact(&p.id, model)),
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
        for model in &p.models {
            if let Some(&info) = catalog.get(&format!("{}/{model}", p.id)) {
                catalog.entry(model.clone()).or_insert(info);
            }
        }
    }
    Ok(catalog)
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
