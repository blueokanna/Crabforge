//! Route templates use the same model identities, capabilities and base prices
//! as the gateway. Only the generated routing fields follow catalog changes.
use super::{Config, Provider};
use crate::{
    config::{Classifiers, RoutingRule},
    gateway::NativeProtocols,
};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize};
use sha2::{Digest, Sha256};
use std::{cmp::Ordering, sync::Mutex};

fn digest(fields: &impl NsonSerialize) -> Result<[u8; 32]> {
    struct Sink(Sha256);
    impl nextjson::Write for Sink {
        fn write_all(&mut self, bytes: &[u8]) -> nextjson::Result<()> {
            self.0.update(bytes);
            Ok(())
        }
    }
    let mut sink = Sink(Sha256::new());
    nextjson::to_writer(&mut sink, fields).map_err(anyhow::Error::msg)?;
    Ok(sink.0.finalize().into())
}

#[derive(Clone, Debug, NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
pub struct TemplateBinding {
    pub kind: String,
    generated: String,
    // Administrative templates must keep the same audience on later catalog refreshes.
    #[njson(default, skip_serializing_if = "std::ops::Not::not")]
    shared_only: bool,
}

#[derive(Clone, Debug, Default, NsonSerialize)]
pub struct GroupTemplate {
    pub kind: &'static str,
    pub id: &'static str,
    pub name: &'static str,
    pub routing: &'static str,
    pub members: Vec<String>,
    #[njson(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<RoutingRule>,
    #[njson(skip_serializing_if = "String::is_empty")]
    pub classifier: String,
    #[njson(skip_serializing_if = "str::is_empty")]
    pub need: &'static str,
    #[njson(skip_serializing_if = "String::is_empty")]
    pub why: String,
}

const TEMPLATES: [(&str, &str, &str, &str); 6] = [
    ("smart", "smart-split", "Route by task complexity", "order"),
    ("thrifty", "cheap-first", "Low cost first", "order"),
    ("steady", "never-stuck", "Provider fallback", "order"),
    ("plan", "plan-first", "Plan first", "order"),
    ("fast", "fastest-first", "Fastest first", "fast"),
    ("even", "spread-evenly", "Round robin", "rotate"),
];

struct Candidate<'a> {
    provider: &'a Provider,
    model: &'a str,
    released: u32,
    output: f64,
    maker: bool,
    small: bool,
    tiny: bool,
    images: bool,
    reasoning: bool,
    plan: bool,
}

fn plan(p: &Provider) -> bool {
    if p.subscription().is_some() || p.subscription_plugin.is_some() {
        return true;
    }
    if p.remote_gateway || p.web_site.is_some() || p.offline_gguf.is_some() {
        return false;
    }
    let catalog = p.catalog_ids().split([',', ' ']).next().unwrap_or_default();
    if catalog.split('-').any(|word| word == "plan") || catalog == "opencode-go" || p.copilot() {
        return true;
    }
    [
        &p.endpoints.chat,
        &p.endpoints.responses,
        &p.endpoints.anthropic,
    ]
    .into_iter()
    .any(|base| {
        let Ok(url) = crate::config::endpoint(base) else {
            return false;
        };
        if url.scheme() != "https" || url.port().is_some() {
            return false;
        }
        let path = url.path();
        match url.host_str().unwrap_or_default() {
            "api.kimi.com" | "api.kimi.ai" => path.starts_with("/coding"),
            "api.z.ai" | "open.bigmodel.cn" => path.starts_with("/api/coding/"),
            "api.stepfun.com" | "api.stepfun.ai" => path.starts_with("/step_plan"),
            "qianfan.baidubce.com" => path.contains("/tokenplan/"),
            "tokenhub.tencentmaas.com"
            | "tokenhub-intl.tencentmaas.com"
            | "api.modelarts-maas.com" => path.starts_with("/plan/"),
            "ark.cn-beijing.volces.com" => {
                path.starts_with("/api/plan") || path.starts_with("/api/coding")
            }
            "opencode.ai" => {
                crate::opencode::Console::at(&url) == Some(crate::opencode::Console::Go)
            }
            host => {
                host.starts_with("token-plan.")
                    || host.starts_with("token-plan-") && host.ends_with(".xiaomimimo.com")
            }
        }
    })
}

fn size(name: &str) -> (bool, bool) {
    let mut small = false;
    for part in name.split(|c: char| !c.is_ascii_alphanumeric() && c != '.') {
        match part {
            "nano" | "lite" | "tiny" => return (true, true),
            "mini" | "flash" | "haiku" | "small" | "air" | "turbo" | "fast" | "instant"
            | "highspeed" => small = true,
            _ => {
                if let Some(n) = part.strip_suffix('b').and_then(|s| s.parse::<f64>().ok()) {
                    if n <= 15.0 {
                        return (true, true);
                    }
                    small |= n <= 72.0;
                }
            }
        }
    }
    (small, false)
}

impl Candidate<'_> {
    fn id(&self) -> String {
        format!("{}/{}", self.provider.id, self.model)
    }
    fn leaf(&self) -> &str {
        self.model.rsplit('/').next().unwrap_or(self.model)
    }

    fn strongest(&self, other: &Self) -> Ordering {
        other
            .maker
            .cmp(&self.maker)
            .then((other.output >= 10.).cmp(&(self.output >= 10.)))
            .then(self.small.cmp(&other.small))
            .then(other.released.cmp(&self.released))
            .then(other.output.total_cmp(&self.output))
    }

    fn economy(&self, other: &Self) -> Ordering {
        other
            .maker
            .cmp(&self.maker)
            .then(self.tiny.cmp(&other.tiny))
            .then(other.released.cmp(&self.released))
            .then(other.output.total_cmp(&self.output))
    }

    fn cheaper_than(&self, best: &Self) -> bool {
        let smaller = self.small && !best.small;
        if self.output > 0. && best.output > 0. {
            self.output <= best.output / 4. || smaller && self.output < best.output
        } else {
            smaller
        }
    }
}

struct Ranking<'a> {
    models: Vec<Candidate<'a>>,
    decision: Option<String>,
}

impl<'a> Ranking<'a> {
    fn new(cfg: &'a Config, shared_only: bool) -> Self {
        let mut models = Vec::new();
        let mut decision = None;
        for p in cfg
            .providers
            .iter()
            .filter(|p| !p.account_only() && !cfg.disabled_providers.contains(&p.id))
            .filter(|p| !shared_only || !p.owner_only())
        {
            let plan = plan(p);
            for model in p.listed_models().filter(|m| !p.delisted(m)) {
                let protocols = NativeProtocols::endpoints_for(p, model);
                if protocols.decision_classifier() {
                    decision.get_or_insert_with(|| format!("{}/{model}", p.id));
                }
                if !protocols.conversational(p, model) {
                    continue;
                }
                let lower = model.to_ascii_lowercase();
                if [
                    "embed",
                    "rerank",
                    "image",
                    "dall-e",
                    "tts",
                    "whisper",
                    "audio",
                    "realtime",
                    "transcribe",
                    "moderation",
                    "ocr",
                    "veo",
                    "sora",
                    "speech",
                    "research",
                    "guard",
                    "computer-use",
                ]
                .iter()
                .any(|word| lower.contains(word))
                {
                    continue;
                }
                let (traits, maker) = p.catalog_traits(model);
                let modalities = p
                    .catalog_specs
                    .get(model)
                    .and_then(|s| s.modalities.as_ref());
                if traits.non_text && modalities.is_none_or(|m| m.output.is_empty()) {
                    continue;
                }
                let images = modalities
                    .filter(|m| !m.input.is_empty())
                    .map_or(traits.images, |m| m.input.iter().any(|s| s == "image"));
                let output = maker
                    .or_else(|| {
                        cfg.prices(p, model)
                            .map(|v| v.output * p.price_rate.unwrap_or(1.))
                    })
                    .unwrap_or_default();
                if output > 100. {
                    continue;
                }
                let (small, tiny) = size(&lower);
                let reasoning = traits.reasoning
                    || cfg
                        .model_levels(p, model)
                        .iter()
                        .any(|level| level != "none");
                models.push(Candidate {
                    provider: p,
                    model,
                    released: traits.released,
                    output,
                    maker: maker.is_some(),
                    small,
                    tiny,
                    images,
                    reasoning,
                    plan,
                });
            }
        }
        Self { models, decision }
    }

    fn templates(&self) -> [GroupTemplate; 6] {
        // Stable sorts retain configured provider and model order on ties.
        let mut strong: Vec<_> = self.models.iter().collect();
        strong.sort_by(|a, b| a.strongest(b));
        let mut cheap = Vec::new();
        if let Some(best) = strong.first() {
            cheap.extend(self.models.iter().filter(|m| m.cheaper_than(best)));
            cheap.sort_by(|a, b| a.economy(b));
        }
        TEMPLATES.map(|(kind, id, name, routing)| {
            let mut t = GroupTemplate {
                kind,
                id,
                name,
                routing,
                ..Default::default()
            };
            let Some(&best) = strong.first() else {
                return t.unavailable("provider", "Add a provider with a chat model");
            };
            match kind {
                "even" => {
                    t.distinct(
                        strong
                            .iter()
                            .copied()
                            .filter(|m| m.leaf().eq_ignore_ascii_case(best.leaf())),
                        4,
                    );
                }
                "steady" | "fast" | "plan" => {
                    if kind == "plan" {
                        if !strong.iter().any(|m| m.plan) {
                            return t.unavailable("plan", "Add a subscription or token plan");
                        }
                        t.distinct(
                            strong
                                .iter()
                                .copied()
                                .filter(|m| m.plan)
                                .chain(strong.iter().copied().filter(|m| !m.plan)),
                            3,
                        );
                    } else {
                        t.distinct(strong.iter().copied(), 3);
                    }
                    if t.members.len() < 2 {
                        return t.unavailable(
                            "providers",
                            "Add chat models from at least two providers",
                        );
                    }
                }
                _ => return self.split(t, best, &cheap),
            }
            t
        })
    }

    fn classifier(&self, low: &Candidate<'_>) -> Option<String> {
        self.decision
            .clone()
            .or_else(|| {
                self.models
                    .iter()
                    .filter(|m| {
                        m.provider.web_site.is_none()
                            && m.output > 0.
                            && m.output <= low.output
                            && !m.reasoning
                            && !m.tiny
                    })
                    .min_by(|a, b| a.output.total_cmp(&b.output))
                    .map(Candidate::id)
            })
            .or_else(|| low.provider.web_site.is_none().then(|| low.id()))
    }

    fn split(
        &self,
        mut t: GroupTemplate,
        best: &Candidate<'_>,
        cheap: &[&Candidate<'_>],
    ) -> GroupTemplate {
        let Some(&low) = cheap.first() else {
            return t.unavailable("cheap", "Add a lower-cost chat model");
        };
        if t.kind == "smart" {
            let Some(classifier) = self.classifier(low) else {
                return t.unavailable("classifier", "Add a model that supports classification");
            };
            t.classifier = classifier;
            t.members = vec![best.id(), low.id()];
            t.rules.push(RoutingRule {
                target: low.id(),
                compact: true,
                ..Default::default()
            });
        } else {
            t.members.push(low.id());
            if let Some(other) = cheap
                .iter()
                .filter(|m| m.provider.id != low.provider.id)
                .min_by_key(|m| m.leaf().eq_ignore_ascii_case(low.leaf()))
            {
                t.members.push(other.id());
            }
            t.members.push(best.id());
            t.rules.push(RoutingRule {
                target: best.id(),
                effort: "high".into(),
                ..Default::default()
            });
        }
        if best.images && !low.images {
            t.rules.push(RoutingRule {
                target: best.id(),
                images: true,
                ..Default::default()
            });
        }
        if t.kind == "smart" {
            for (model, intent) in [
                (
                    best,
                    "Complex work such as design, debugging, planning or multi-file changes",
                ),
                (
                    low,
                    "Routine work such as a short question, small edit, lookup or command",
                ),
            ] {
                t.rules.push(RoutingRule {
                    target: model.id(),
                    intent: intent.into(),
                    ..Default::default()
                });
            }
        }
        t
    }
}

impl GroupTemplate {
    fn unavailable(self, need: &'static str, why: &str) -> Self {
        Self {
            need,
            why: why.into(),
            kind: self.kind,
            id: self.id,
            name: self.name,
            routing: self.routing,
            ..Default::default()
        }
    }

    fn distinct<'a, 'b: 'a>(
        &mut self,
        candidates: impl Iterator<Item = &'a Candidate<'b>>,
        limit: usize,
    ) {
        let mut providers = Vec::with_capacity(limit);
        for model in candidates {
            if !providers.contains(&model.provider.id.as_str()) {
                providers.push(model.provider.id.as_str());
                self.members.push(model.id());
                if providers.len() == limit {
                    break;
                }
            }
        }
    }

    fn apply(&self, cfg: &mut Config, id: &str, shared_only: bool) -> Result<()> {
        ensure!(self.need.is_empty(), "{}", self.why);
        cfg.groups.insert(id.into(), self.members.clone());
        cfg.restore_group_routing(id, self.routing, None, Default::default());
        cfg.group_rules.remove(id);
        cfg.group_classifiers.remove(id);
        if !self.rules.is_empty() {
            cfg.group_rules.insert(id.into(), self.rules.clone());
        }
        if !self.classifier.is_empty() {
            cfg.group_classifiers.insert(
                id.into(),
                Classifiers {
                    classifier: self.classifier.clone(),
                    ..Default::default()
                },
            );
        }
        cfg.group_templates.insert(
            id.into(),
            TemplateBinding {
                kind: self.kind.into(),
                generated: cfg.template_digest(id, self.kind)?,
                shared_only,
            },
        );
        Ok(())
    }
}

impl Config {
    pub fn routing_templates(&self) -> [GroupTemplate; 6] {
        self.template_previews(false)
    }

    pub(crate) fn template_previews(&self, shared_only: bool) -> [GroupTemplate; 6] {
        // The running service rereads settings every five seconds. Only the
        // latest six small results are retained, never provider configurations.
        struct Preview {
            key: [u8; 32],
            templates: [GroupTemplate; 6],
        }
        static LAST: Mutex<Option<Preview>> = Mutex::new(None);
        let inputs = (
            shared_only,
            &self.providers,
            &self.disabled_providers,
            &self.model_prices,
            &self.model_same_as,
            &self.model_efforts,
        );
        let Ok(key) = digest(&inputs) else {
            return Ranking::new(self, shared_only).templates();
        };
        if let Some(hit) = LAST
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .filter(|v| v.key == key)
        {
            return hit.templates.clone();
        }
        let templates = Ranking::new(self, shared_only).templates();
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Preview {
            key,
            templates: templates.clone(),
        });
        templates
    }

    pub fn add_template(&mut self, kind: &str, name: &str) -> Result<String> {
        self.add_scoped_template(kind, name, false)
    }

    pub(crate) fn add_scoped_template(
        &mut self,
        kind: &str,
        name: &str,
        shared_only: bool,
    ) -> Result<String> {
        let template = self
            .template_previews(shared_only)
            .into_iter()
            .find(|t| t.kind == kind)
            .context("unknown route template")?;
        let resolved = self.resolved_groups();
        let name = if name.trim().is_empty() {
            template.name
        } else {
            name.trim()
        };
        ensure!(!name.chars().any(char::is_control), "invalid group name");
        let (label, _) = self.free_group_name(&resolved, name, None);
        let id = self.free_group_id(&resolved, template.id);
        template.apply(self, &id, shared_only)?;
        self.group_labels.insert(id.clone(), label);
        self.group_display_order = resolved
            .ordered_names(&self.group_display_order)
            .into_iter()
            .cloned()
            .chain(std::iter::once(id.clone()))
            .collect();
        self.validate()?;
        Ok(id)
    }

    // Store the last generated selection. Comparing against today's catalog
    // would mistake a catalog update for a manual edit, or overwrite an edit
    // made in the same transaction as a provider change.
    fn template_digest(&self, id: &str, kind: &str) -> Result<String> {
        let fields = (
            kind,
            self.groups.get(id),
            self.group_strategy(id),
            self.group_rules.get(id).filter(|v| !v.is_empty()),
            self.group_classifiers.get(id).filter(|v| !v.is_empty()),
        );
        Ok(hex::encode(digest(&fields)?))
    }

    pub(crate) fn refresh_templates(&mut self) -> Result<()> {
        if self.group_templates.is_empty() {
            return Ok(());
        }
        let mut previews = [None, None];
        for (id, binding) in std::mem::take(&mut self.group_templates) {
            if !self.groups.contains_key(&id)
                || self.group_match.contains_key(&id)
                || self.group_placed.contains_key(&id)
                || self.group_off.contains_key(&id)
                || self.group_weights.contains_key(&id)
                || self.group_picks.contains_key(&id)
                || self.group_last_weights.contains_key(&id)
                || self.group_last_picks.contains_key(&id)
                || self.template_digest(&id, &binding.kind)? != binding.generated
            {
                continue;
            }
            let all = previews[usize::from(binding.shared_only)]
                .get_or_insert_with(|| self.template_previews(binding.shared_only));
            let t = all
                .iter()
                .find(|t| t.kind == binding.kind)
                .context("unknown route template")?;
            if t.need.is_empty() {
                t.apply(self, &id, binding.shared_only)?;
            } else {
                // A temporarily unavailable plan or provider may return later.
                // Explicit deletions, unlike disablement or delisting, would
                // leave dangling members or a classifier and prevent saving.
                self.retain_template_members(id, binding)?;
            }
        }
        Ok(())
    }

    fn retain_template_members(&mut self, id: String, mut binding: TemplateBinding) -> Result<()> {
        let configured = |target: &str| {
            let (provider, model) = target.split_once('/')?;
            self.providers.iter().find(|p| {
                p.id == provider
                    && (!binding.shared_only || !p.owner_only())
                    && p.models.iter().any(|m| m == model)
            })
        };
        let members = self.groups.get_mut(&id).expect("bound template group");
        members.retain(|m| configured(m).is_some());
        ensure!(
            !members.is_empty(),
            "group {id}: removing every template member requires replacing or removing the group"
        );
        let classifier = members.len() > 1
            && self
                .group_classifiers
                .get(&id)
                .is_some_and(|c| configured(&c.classifier).is_some_and(|p| p.web_site.is_none()));
        if !classifier {
            self.group_classifiers.remove(&id);
        }
        if let Some(rules) = self.group_rules.get_mut(&id) {
            rules.retain(|rule| {
                members.len() > 1
                    && members.contains(&rule.target)
                    && (classifier || rule.intent.is_empty())
            });
            if rules.is_empty() {
                self.group_rules.remove(&id);
            }
        }
        binding.generated = self.template_digest(&id, &binding.kind)?;
        self.group_templates.insert(id, binding);
        Ok(())
    }

    pub(in crate::config) fn remap_templates(&mut self) -> Result<()> {
        for (id, mut binding) in std::mem::take(&mut self.group_templates) {
            binding.generated = self.template_digest(&id, &binding.kind)?;
            self.group_templates.insert(id, binding);
        }
        self.refresh_templates()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    fn catalog() -> Result<Config> {
        Config::parse(
            r#"{
          "providers":[
            {"id":"a","endpoints":{"chat":"https://example.org"},"models":["large","mini","8b","audio","premium"],
             "catalog_specs":{"large":{"modalities":{"input":["image","text"],"output":["text"]}}}},
            {"id":"b","endpoints":{"chat":"https://api.kimi.ai/coding/v1"},"models":["vendor/LARGE","mini","flash"]},
            {"id":"judge","endpoints":{"decisions":"https://example.org"},"models":["decide"]},
            {"id":"blocked","endpoints":{"chat":"https://example.org"},"models":["gpt-6-astra"]}
          ],"disabled_providers":["blocked"],"model_prices":{
            "a/large":{"input":1,"output":20},"a/mini":{"input":1,"output":6},"a/8b":{"input":1,"output":7},
            "a/audio":{"input":1,"output":90},"a/premium":{"input":1,"output":101},
            "b/vendor/LARGE":{"input":1,"output":15},"b/mini":{"input":1,"output":5},"b/flash":{"input":1,"output":2}
          }}"#,
        )
    }

    #[test]
    fn ranks_chat_models_and_keeps_classifier_and_fallback_roles_distinct() -> Result<()> {
        let mut cfg = catalog()?;
        let [smart, thrifty, steady, plan, fast, even] = cfg.routing_templates();
        assert_eq!(smart.members, ["a/large", "a/mini"]);
        assert_eq!(smart.classifier, "judge/decide");
        assert!(smart.rules[0].compact && smart.rules[1].images);
        assert_eq!(smart.rules[2].target, "a/large");
        assert_eq!(smart.rules[3].target, "a/mini");
        assert_eq!(thrifty.members, ["a/mini", "b/flash", "a/large"]);
        assert_eq!(thrifty.rules[0].effort, "high");
        assert_eq!(steady.members, ["a/large", "b/vendor/LARGE"]);
        assert_eq!(plan.members, ["b/vendor/LARGE", "a/large"]);
        assert_eq!(fast.members, steady.members);
        assert_eq!(even.members, steady.members);
        for t in [smart, thrifty, steady, plan, fast, even] {
            let id = cfg.add_template(t.kind, "")?;
            assert_eq!(cfg.group_strategy(&id), t.routing);
            assert_eq!(cfg.groups[&id], t.members);
        }
        cfg.disabled_providers.insert("judge".into());
        cfg.refresh_templates()?;
        assert_eq!(cfg.group_classifiers["smart-split"].classifier, "b/flash");
        cfg.disabled_providers.insert("b".into());
        cfg.refresh_templates()?;
        assert_eq!(cfg.groups["plan-first"], ["b/vendor/LARGE", "a/large"]);
        assert_eq!(cfg.routing_templates()[3].need, "plan");
        assert!(cfg.add_template("plan", "").is_err());
        assert_eq!(cfg.groups["spread-evenly"], ["a/large"]);
        Ok(())
    }

    #[test]
    fn catalog_reselection_survives_renames_and_respects_simultaneous_manual_edits() -> Result<()> {
        let mut cfg = catalog()?;
        let first = cfg.add_template("smart", "Team")?;
        let second = cfg.add_template("smart", "Team")?;
        assert_eq!(second, "smart-split-2");
        assert_eq!(cfg.group_labels[&second], "Team 2");
        cfg = cfg.renamed_group(&first, "work")?;
        cfg.rename_provider("a", "main")?;
        cfg.edit_group(
            "work",
            json!({"note":"Daily work","context":"smallest"}),
            false,
        )?;
        cfg.group_rules.get_mut(&second).unwrap()[2].intent = "Manual intent".into();
        cfg.disabled_providers.clear();
        cfg = Config::parse(&cfg.to_json()?)?;
        assert_eq!(cfg.groups["work"][0], "blocked/gpt-6-astra");
        assert_eq!(cfg.group_rules["work"][2].target, "blocked/gpt-6-astra");
        assert_eq!(cfg.group_notes["work"], "Daily work");
        assert_eq!(cfg.groups[&second][0], "main/large");
        assert_eq!(cfg.group_rules[&second][2].intent, "Manual intent");
        assert!(!cfg.group_templates.contains_key(&second));
        assert!(!cfg.share_group("work")?.contains("generated"));
        let snapshot = cfg.to_json()?;
        for action in ["classifier", "member", "strategy", "off"] {
            let mut edited = Config::parse(&snapshot)?;
            match action {
                "classifier" => {
                    edited.group_classifiers.get_mut("work").unwrap().classifier =
                        "main/mini".into()
                }
                "member" => edited.groups.get_mut("work").unwrap().reverse(),
                "strategy" => {
                    edited.rotating_groups.insert("work".into());
                }
                _ => {
                    edited
                        .group_off
                        .entry("work".into())
                        .or_default()
                        .insert("blocked/gpt-6-astra".into());
                }
            }
            let parsed = Config::parse(&edited.to_json()?)?;
            assert!(parsed.group_templates.is_empty(), "{action}");
        }
        Ok(())
    }

    #[test]
    fn unavailable_templates_follow_surviving_members_and_recover_after_removal() -> Result<()> {
        let mut cfg = catalog()?;
        let smart = cfg.add_template("smart", "")?;
        let plan = cfg.add_template("plan", "")?;
        let providers = cfg.providers.clone();
        cfg.providers.truncate(1);
        cfg.providers[0].models.truncate(1);
        cfg = Config::parse(&cfg.to_json()?)?;
        for id in [&smart, &plan] {
            assert_eq!(cfg.groups[id], ["a/large"]);
            assert!(cfg.group_templates.contains_key(id));
            assert!(!cfg.group_classifiers.contains_key(id) && !cfg.group_rules.contains_key(id));
        }
        cfg.providers.clear();
        assert!(
            Config::parse(&cfg.to_json()?)
                .unwrap_err()
                .to_string()
                .contains("every template member")
        );
        cfg.providers = providers;
        cfg.disabled_providers.insert("blocked".into());
        let restored = Config::parse(&cfg.to_json()?)?;
        assert_eq!(restored.groups[&plan], ["b/vendor/LARGE", "a/large"]);
        assert_eq!(
            restored.group_classifiers[&smart].classifier,
            "judge/decide"
        );
        assert_eq!(restored.group_rules[&smart].len(), 4);
        Ok(())
    }

    #[test]
    fn maker_price_release_and_capabilities_are_independent_of_relay_discounts() -> Result<()> {
        let mut cfg = Config::parse(
            r#"{"providers":[{"id":"relay","endpoints":{"chat":"https://example.org"},"models":["gpt-5","gpt-6-astra","spark-mini","special"]}],
        "model_prices":{"relay/gpt-6-astra":{"input":0,"output":0},"relay/spark-mini":{"input":1,"output":2},"relay/special":{"input":1,"output":75}}}"#,
        )?;
        let [smart, _, steady, _, _, even] = cfg.routing_templates();
        assert_eq!(smart.members, ["relay/gpt-6-astra", "relay/gpt-5"]);
        assert!(!smart.rules.iter().any(|rule| rule.images));
        cfg.providers[0].models.remove(0);
        let [smart, ..] = cfg.routing_templates();
        assert_eq!(smart.members, ["relay/gpt-6-astra", "relay/spark-mini"]);
        assert!(smart.rules[1].images);
        assert_eq!(steady.need, "providers");
        assert_eq!(even.members, ["relay/gpt-6-astra"]);
        Ok(())
    }
}
