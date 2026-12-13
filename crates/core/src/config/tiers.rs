use super::{Config, ModelApi, Provider, valid_id, valid_model_ref};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;

string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub enum ModelTier {
        Priority => "priority" | "fast",
        Ultrafast => "ultrafast" | "ultra" | "ultra-fast" | "ultra_fast",
    }
}

impl ModelTier {
    pub fn parse(value: &str) -> Result<Option<Self>> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "off" | "none" | "usual" | "standard" | "default" => Ok(None),
            other => Self::from_wire(other)
                .map(Some)
                .context("expected usual, fast or ultrafast"),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Priority => "priority",
            Self::Ultrafast => "ultrafast",
        }
    }
}

#[derive(Clone, Debug, Default, nextjson::NsonSerialize, nextjson::NsonDeserialize)]
#[njson(default, deny_unknown_fields)]
pub struct GroupTiers {
    #[njson(skip_serializing_if = "Option::is_none")]
    pub speed: Option<ModelTier>,
    /// Missing members inherit the group speed. An explicit null follows the client.
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub members: BTreeMap<String, Option<ModelTier>>,
}

impl GroupTiers {
    pub fn is_empty(&self) -> bool {
        self.speed.is_none() && self.members.is_empty()
    }
    pub(crate) fn for_member(&self, member: &str) -> Option<ModelTier> {
        self.members.get(member).copied().unwrap_or(self.speed)
    }
}

fn snapshot(base: &str, model: &str, dashed: bool) -> bool {
    let Some(prefix) = model.get(..base.len()) else {
        return false;
    };
    if !prefix.eq_ignore_ascii_case(base) {
        return false;
    }
    if base.len() == model.len() {
        return true;
    }
    let Some(date) = model[base.len()..].strip_prefix('-') else {
        return false;
    };
    date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit())
        || dashed
            && date.len() == 10
            && date.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 4 | 7) {
                    b == b'-'
                } else {
                    b.is_ascii_digit()
                }
            })
}

impl Provider {
    pub fn can_offer_fast(&self) -> bool {
        self.supports_wire_names()
            && !self.remote_gateway
            && self.endpoints.vertex.is_none()
            && [&self.endpoints.responses, &self.endpoints.chat]
                .into_iter()
                .any(|base| {
                    !base.is_empty()
                        && super::endpoint(base).is_ok_and(|u| crate::bedrock::scope(&u).is_none())
                })
    }

    pub fn set_fast_offered(&mut self, model: &str, offered: bool) -> Result<()> {
        ensure!(
            self.models.iter().any(|m| m == model) || !offered && self.fast_offered.contains(model),
            "unknown model {model}"
        );
        if offered {
            ensure!(
                self.can_offer_fast(),
                "Fast offers require an HTTP Chat or Responses endpoint"
            );
            self.fast_offered.insert(model.into());
        } else {
            self.fast_offered.remove(model);
        }
        Ok(())
    }

    /// Resolve vendor rules against the original model, never a local display
    /// name or a relay's wire template. Directory offers use the listed ID.
    pub fn max_tier(&self, model: &str) -> Option<ModelTier> {
        self.tier_for(
            model,
            crate::gateway::NativeProtocols::endpoints_for(self, model),
        )
    }

    pub fn supports_tier(&self, model: &str, tier: ModelTier) -> bool {
        let max = self.max_tier(model);
        max == Some(tier) || (tier == ModelTier::Priority && self.has_priority(model, max))
    }

    pub fn has_priority(&self, model: &str, max: Option<ModelTier>) -> bool {
        match max {
            None => false,
            Some(ModelTier::Priority) => true,
            Some(ModelTier::Ultrafast) => {
                self.fast_offered.contains(model)
                    || self
                        .model_directory
                        .as_ref()
                        .and_then(|d| d.service_tiers.get(model))
                        .is_none_or(|list| {
                            list.is_empty() || list.iter().any(|t| t.id == "priority")
                        })
            }
        }
    }

    pub(crate) fn tier_for(
        &self,
        model: &str,
        api: crate::gateway::NativeProtocols,
    ) -> Option<ModelTier> {
        use ModelTier::{Priority, Ultrafast};
        let e = &self.endpoints;
        if e.vertex.is_some() || api.decision_only() {
            return None;
        }
        let own = self.original_id(model);
        let directory = self
            .model_directory
            .as_ref()
            .and_then(|d| d.service_tiers.get(model))
            .filter(|tiers| !tiers.is_empty() || self.model_variants.contains_key(model));
        let maximum = directory.and_then(|list| crate::catalog::ServiceTier::maximum(list));
        if self.subscription_plugin.is_some() || self.codex_subscription {
            return maximum.or_else(|| {
                (directory.is_none() && self.codex_subscription && own.starts_with("gpt-"))
                    .then_some(Priority)
            });
        }
        if own
            .get(..7)
            .is_some_and(|s| s.eq_ignore_ascii_case("claude-"))
            && api.messages_natively()
            && !self.remote_gateway
            && !e.anthropic.is_empty()
            && super::endpoint(&e.anthropic)
                .is_ok_and(|url| url.host_str() == Some("api.anthropic.com"))
            && [
                "claude-opus-4-8",
                "claude-opus-5",
                "claude-opus-5-5",
                "claude-fable-5-2",
            ]
            .iter()
            .any(|id| snapshot(id, own, false))
        {
            return Some(Priority);
        }
        let leaf = own.rsplit('/').next()?;
        let gpt = leaf
            .get(..4)
            .is_some_and(|s| s.eq_ignore_ascii_case("gpt-"))
            || leaf
                .strip_prefix(['o', 'O'])
                .is_some_and(|id| id.starts_with(|c: char| c.is_ascii_digit()));
        let offered = self.fast_offered.contains(model) || maximum.is_some();
        if !offered && (!gpt || self.remote_gateway || directory.is_some()) {
            return None;
        }
        let (url, api) = [
            (&e.responses, ModelApi::Responses, api.responds_natively()),
            (&e.chat, ModelApi::Chat, api.chats_natively()),
        ]
        .into_iter()
        .filter(|(url, _, active)| !url.is_empty() && *active)
        .filter_map(|(url, api, _)| Some((super::endpoint(url).ok()?, api)))
        .find(|(url, _)| crate::bedrock::scope(url).is_none())?;
        if api == ModelApi::Chat && url.host_str() == Some("api.openai.com") {
            return (self.fast_offered.contains(model) || self.has_priority(model, maximum))
                .then_some(Priority);
        }
        let ultra = maximum == Some(Ultrafast)
            || !self.remote_gateway
                && directory.is_none()
                && ["gpt-6.2-astra", "gpt-6.2-sol", "gpt-6-astra", "gpt-6.1-sol"]
                    .iter()
                    .any(|id| snapshot(id, leaf, true));
        Some(if ultra { Ultrafast } else { Priority })
    }
}

impl Config {
    pub fn set_group_tier(
        &mut self,
        name: &str,
        member: Option<&str>,
        value: Option<&str>,
    ) -> Result<()> {
        ensure!(self.groups.contains_key(name), "unknown group {name}");
        let mut policy = self.group_tiers.get(name).cloned().unwrap_or_default();
        if let Some(id) = member {
            if let Some(value) = value {
                let tier = ModelTier::parse(value)?;
                ensure!(
                    valid_model_ref(id)
                        && !id.starts_with("auto/")
                        && self
                            .resolved_groups()
                            .members
                            .get(name)
                            .is_some_and(|members| members.iter().any(|m| m == id)),
                    "expected a direct model member of {name}"
                );
                let (provider, model) = id.split_once('/').context("expected provider/model")?;
                if let Some(speed) = tier {
                    ensure!(
                        self.providers
                            .iter()
                            .find(|p| p.id == provider)
                            .is_some_and(|p| p.supports_tier(model, speed)),
                        "{id} does not offer {}",
                        speed.id()
                    );
                }
                policy.members.insert(id.into(), tier);
            } else {
                policy.members.remove(id);
            }
        } else {
            policy.speed = ModelTier::parse(value.unwrap_or_default())?;
        }
        if policy.is_empty() {
            self.group_tiers.remove(name);
        } else {
            self.group_tiers.insert(name.to_owned(), policy);
        }
        Ok(())
    }

    pub fn model_tier(&self, id: &str, agent: Option<&str>) -> Option<ModelTier> {
        match agent {
            Some(agent) => self.agent_tiers.get(agent)?.get(id).copied(),
            None => self.model_tiers.get(id).copied(),
        }
    }

    pub fn set_model_tier(
        &mut self,
        id: &str,
        agent: Option<&str>,
        tier: Option<ModelTier>,
    ) -> Result<()> {
        let (provider, model) = id.split_once('/').context("expected provider/model")?;
        if let Some(agent) = agent {
            ensure!(
                valid_id(agent) && !agent.bytes().any(|b| b.is_ascii_uppercase()),
                "invalid client ID"
            );
        }
        let p = self
            .providers
            .iter()
            .find(|p| p.id == provider)
            .context("unknown provider")?;
        ensure!(
            p.models.iter().any(|m| m == model)
                || tier.is_none() && self.model_tier(id, agent).is_some(),
            "unknown model {id}"
        );
        if let Some(tier) = tier {
            ensure!(
                p.supports_tier(model, tier),
                "{id} does not offer {}",
                tier.id()
            );
            let map = match agent {
                Some(agent) => self.agent_tiers.entry(agent.to_owned()).or_default(),
                None => &mut self.model_tiers,
            };
            map.insert(id.into(), tier);
        } else if let Some(agent) = agent {
            if let Some(map) = self.agent_tiers.get_mut(agent) {
                map.remove(id);
                if map.is_empty() {
                    self.agent_tiers.remove(agent);
                }
            }
        } else {
            self.model_tiers.remove(id);
        }
        Ok(())
    }

    pub(super) fn validate_tiers(&self) -> Result<()> {
        // Catalog refreshes may temporarily withdraw a capability. Keep the
        // preference and check the selected endpoint again on each attempt.
        for agent in self.agent_tiers.keys() {
            ensure!(
                valid_id(agent) && !agent.bytes().any(|b| b.is_ascii_uppercase()),
                "invalid client ID {agent}"
            );
        }
        for id in self
            .model_tiers
            .keys()
            .chain(self.agent_tiers.values().flat_map(|m| m.keys()))
        {
            ensure!(
                valid_model_ref(id) && !id.contains('*'),
                "invalid model tier target {id}"
            );
        }
        for (name, policy) in &self.group_tiers {
            ensure!(self.groups.contains_key(name), "unknown group {name}");
            for member in policy.members.keys() {
                ensure!(
                    valid_model_ref(member)
                        && !member.starts_with("auto/")
                        && !member.contains('*'),
                    "invalid group tier target {member}"
                );
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn tier_support_uses_the_original_model_and_active_api() -> Result<()> {
        use ModelTier::{Priority, Ultrafast};
        let mut provider: Provider = nextjson::from_value(json!({"id":"p","models":["local","claude","gpt-6-astra"],
            "model_ids":{"local":"vendor/GPT-6.2-SOL-20261130","claude":"CLAUDE-OPUS-5-5-20260501","gpt-6-astra":"regular"},
            "endpoints":{"chat":"https://api.openai.com/v1","responses":"https://api.openai.com/v1","anthropic":"https://api.anthropic.com","gemini":"https://generativelanguage.googleapis.com"}
        })).map_err(anyhow::Error::msg)?;
        assert_eq!(provider.max_tier("local"), Some(Ultrafast));
        assert_eq!(provider.max_tier("gpt-6-astra"), None);
        assert_eq!(provider.max_tier("gpt-6-astra-2026-12-01"), Some(Ultrafast));
        assert_eq!(provider.max_tier("gpt-6-astra-preview"), Some(Priority));
        assert_eq!(provider.max_tier("claude"), Some(Priority));
        assert_eq!(provider.max_tier("claude-fable-5-1"), None);
        assert_eq!(provider.max_tier("claude-opus-5-5-20260101-extra"), None);
        for api in [ModelApi::Gemini, ModelApi::Chat, ModelApi::Anthropic] {
            provider.set_model_api("local", Some(api))?;
            assert_eq!(provider.max_tier("local"), None);
        }
        provider.set_model_api("local", Some(ModelApi::Responses))?;
        assert_eq!(provider.max_tier("local"), Some(Ultrafast));
        provider.set_model_api("claude", Some(ModelApi::Chat))?;
        assert_eq!(provider.max_tier("claude"), None);
        provider.remote_gateway = true;
        assert!(provider.set_fast_offered("local", true).is_err());
        assert_eq!(provider.max_tier("local"), None);
        Ok(())
    }
}
