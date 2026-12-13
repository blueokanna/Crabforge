//! Custom HTTP relays and Antigravity can list one model per reasoning level.
//! Retain the exact vendor selector values alongside the public family ID.
use super::{ModelCatalog, RelayEndpoint};
use crate::config::{self, Endpoints, Provider, effort};
use anyhow::{Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize};
use std::{
    collections::{BTreeMap, HashSet},
    sync::LazyLock,
};
use url::Url;

const LEVELS: [&str; 5] = ["minimal", "low", "medium", "high", "xhigh"];

fn split(id: &str) -> Option<(&str, &'static str)> {
    let (base, suffix) = id.rsplit_once('-')?;
    let level = LEVELS
        .into_iter()
        .find(|s| s.eq_ignore_ascii_case(suffix))?;
    let leaf = base.rsplit('/').next()?;
    (leaf.bytes().any(|b| b.is_ascii_digit())
        && config::valid_model_id(base)
        && config::valid_model_id(id)
        && !base.contains('*'))
    .then_some((base, level))
}

fn antigravity_id(id: &str) -> Option<(&str, &'static str)> {
    let (base, level) = if let Some(base) = id.strip_suffix("-extra-high") {
        (base, "xhigh")
    } else if let Some(base) = id.strip_suffix("-extra-low") {
        (base, "minimal")
    } else {
        let (base, suffix) = id.rsplit_once('-')?;
        (base, LEVELS.into_iter().find(|s| *s == suffix)?)
    };
    (config::valid_model_id(id) && config::valid_model_id(base) && !base.contains('*'))
        .then_some((base, level))
}

fn antigravity_label(name: &str) -> Option<&'static str> {
    let (_, level) = name.strip_suffix(')')?.rsplit_once(" (")?;
    match level.to_ascii_lowercase().as_str() {
        "extra high" => Some("xhigh"),
        "extra low" => Some("minimal"),
        _ => LEVELS.into_iter().find(|s| s.eq_ignore_ascii_case(level)),
    }
}

fn relay(bases: &Endpoints, remote: bool) -> bool {
    if remote || bases.vertex.is_some() || super::fixed_models(bases).is_some() {
        return false;
    }
    // Profiles have no permanent preset identifier. Recognize vendor hosts
    // even after a profile has been copied or renamed.
    static VENDORS: LazyLock<HashSet<String>> = LazyLock::new(|| {
        let presets: Vec<nextjson::Value> =
            nextjson::from_str(config::PRESETS).expect("built-in presets");
        presets
            .iter()
            .filter_map(|p| p.get("endpoints")?.as_object())
            .flat_map(|e| e.values())
            .filter_map(|v| Some(Url::parse(v.as_str()?).ok()?.host_str()?.to_owned()))
            .collect()
    });
    let mut any = false;
    for base in [
        &bases.chat,
        &bases.responses,
        &bases.anthropic,
        &bases.gemini,
    ] {
        if base.is_empty() {
            continue;
        }
        let Ok(url) = Url::parse(base) else {
            return false;
        };
        if config::azure(&url)
            || crate::bedrock::scope(&url).is_some()
            || url.host_str().is_none_or(|host| VENDORS.contains(host))
        {
            return false;
        }
        any = true;
    }
    any && (!bases.chat.is_empty() || !bases.responses.is_empty() || !bases.anthropic.is_empty())
}

#[derive(Clone, Debug, PartialEq, Eq, NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
pub struct EffortVariants {
    bare: bool,
    // Some ACP menus label even the unsuffixed selector with an effort.
    // Keep it out of `ids` so it can never hide the family or its local ID.
    #[njson(skip_serializing_if = "Option::is_none")]
    bare_level: Option<String>,
    pub(super) ids: Vec<String>,
}

impl EffortVariants {
    pub(crate) fn members(&self) -> &[String] {
        &self.ids
    }

    fn at<'a>(
        &'a self,
        base: &'a str,
        requested: Option<&str>,
        levels: &[String],
        antigravity: bool,
    ) -> &'a str {
        let level = requested.filter(|s| effort::rank(s).is_some());
        if self.bare && self.bare_level.is_none() && level.is_none() {
            return base;
        }
        let default = if antigravity {
            if levels.iter().any(|l| l == "high") {
                "high"
            } else {
                "xhigh"
            }
        } else {
            "medium"
        };
        let target = effort::fitted(level.unwrap_or(default), levels.iter().map(String::as_str));
        self.ids
            .iter()
            .zip(self.member_levels(levels))
            .find(|(_, l)| Some(l.as_str()) == target)
            .map_or(base, |(id, _)| id)
    }

    fn member_levels<'a>(&'a self, levels: &'a [String]) -> impl Iterator<Item = &'a String> {
        levels
            .iter()
            .filter(|level| Some(*level) != self.bare_level.as_ref())
    }
}

impl Provider {
    pub(crate) fn antigravity_selectors(&self) -> bool {
        self.antigravity_subscription
            || self.subscription_plugin.as_deref() == Some("antigravity-plugin")
    }

    pub(crate) fn sent_id<'a>(&'a self, model: &'a str, level: Option<&str>) -> &'a str {
        let own = self.original_id(model);
        self.model_variants
            .get(model)
            .zip(self.model_reasoning_levels.get(model))
            .map_or(own, |(family, levels)| {
                family.at(own, level, levels, self.antigravity_selectors())
            })
    }

    pub(crate) fn variant_ids(&self) -> impl Iterator<Item = &String> {
        (!self.model_variants.is_empty())
            .then_some(&self.models)
            .into_iter()
            .flatten()
            .filter_map(|id| self.model_variants.get(id))
            .flat_map(|v| &v.ids)
    }

    /// Vendor selectors which an account can actually advertise for this ID.
    pub(crate) fn selectors<'a>(&'a self, model: &'a str) -> impl Iterator<Item = &'a str> {
        let family = self.model_variants.get(model);
        family
            .is_none_or(|v| v.bare)
            .then(|| self.original_id(model))
            .into_iter()
            .chain(
                family
                    .into_iter()
                    .flat_map(|v| v.ids.iter().map(String::as_str)),
            )
    }

    /// Explicit references to a member keep working when a catalog folds it.
    /// Automatic lists and rules should still see only the selected family.
    pub(crate) fn listed_models(&self) -> impl Iterator<Item = &String> {
        let hidden: HashSet<_> = self.variant_ids().collect();
        self.models.iter().filter(move |id| !hidden.contains(id))
    }

    pub(crate) fn same_submission(&self, previous: &Self, model: &str) -> bool {
        let family = self.model_variants.get(model);
        family == previous.model_variants.get(model)
            && self.wire_name(model) == previous.wire_name(model)
            && family.is_none_or(|v| {
                self.model_reasoning_levels.get(model) == previous.model_reasoning_levels.get(model)
                    && v.ids
                        .iter()
                        .all(|id| self.wire_name_as(model, id) == previous.wire_name_as(model, id))
            })
    }

    pub(crate) fn validate_variants(&self) -> Result<()> {
        let agy = self.antigravity_selectors();
        ensure!(
            agy || self.supports_wire_names() && relay(&self.endpoints, self.remote_gateway),
            "{}: effort variants require a custom HTTP relay or Antigravity",
            self.id
        );
        let originals: HashSet<_> = self.model_ids.values().collect();
        for (id, family) in &self.model_variants {
            let base = self.original_id(id);
            let levels = self
                .model_reasoning_levels
                .get(id)
                .map_or(&[][..], Vec::as_slice);
            let mut unique = HashSet::new();
            ensure!(
                ((2..=LEVELS.len()).contains(&family.ids.len())
                    || agy && family.bare && family.ids.len() == 1)
                    && levels.len() == family.ids.len() + usize::from(family.bare_level.is_some())
                    && family.bare_level.as_ref().is_none_or(|l| {
                        agy && family.bare && LEVELS.contains(&l.as_str()) && levels.contains(l)
                    })
                    && levels
                        .windows(2)
                        .all(|w| effort::rank(&w[0]) < effort::rank(&w[1]))
                    && family.ids.iter().zip(family.member_levels(levels)).all(
                        |(member, level)| {
                            (if agy {
                                LEVELS.contains(&level.as_str())
                                    && antigravity_id(member).is_some_and(|(b, _)| b == base)
                            } else {
                                split(member) == Some((base, level.as_str()))
                            }) && unique.insert(member)
                                && !originals.contains(member)
                                && !self.model_ids.contains_key(member)
                                && !self.former_models.contains_key(member)
                                && !self.model_variants.contains_key(member)
                                && config::valid_model_id(&self.wire_name_as(id, member))
                                && config::valid_model_id(&self.wire_name(member))
                        }
                    ),
                "invalid effort variants for {}/{id}",
                self.id
            );
        }
        Ok(())
    }
}

impl ModelCatalog {
    /// Initial discovery, before a provider has any local listing preferences.
    pub fn for_endpoints(mut self, bases: &Endpoints, remote: bool) -> Self {
        self.fold_variants(bases, remote, None);
        self
    }

    pub(super) fn fold_variants(
        &mut self,
        bases: &Endpoints,
        remote: bool,
        provider: Option<&Provider>,
    ) {
        let agy = provider.is_some_and(Provider::antigravity_selectors);
        if self.partial || !self.model_variants.is_empty() || !agy && !relay(bases, remote) {
            return;
        }
        let split = if agy { antigravity_id } else { split };
        let mut found = BTreeMap::<&str, Vec<(&str, &str)>>::new();
        let mut blocked = HashSet::new();
        let mut named = HashSet::new();
        let mut renamed_families = HashSet::new();
        if let Some(p) = provider {
            named.extend(
                p.model_ids
                    .keys()
                    .chain(p.former_models.keys())
                    .map(String::as_str),
            );
            named.extend(p.model_ids.values().map(String::as_str));
            for (local, own) in &p.model_ids {
                if p.model_variants.contains_key(local)
                    || p.model_directory
                        .as_ref()
                        .is_some_and(|d| d.former_families.contains(local))
                {
                    renamed_families.insert(own.as_str());
                }
            }
        }
        let listed: HashSet<_> = self.models.iter().map(String::as_str).collect();
        for id in &self.models {
            let Some((base, level)) = split(id) else {
                continue;
            };
            if named.contains(id.as_str()) || !agy && !self.chat_model(id) {
                blocked.insert(base);
                continue;
            }
            found.entry(base).or_default().push((level, id));
        }
        if found.is_empty() {
            return;
        }
        let mut member_of = BTreeMap::new();
        for (base, variants) in found {
            let bare = listed.contains(base);
            if variants.len() + usize::from(agy && bare) < 2
                || variants.len() > LEVELS.len()
                || blocked.contains(base)
                || (!agy && bare && !self.chat_model(base))
                || named.contains(base) && !renamed_families.contains(base)
                || split(base).is_some()
            {
                continue;
            }
            let mut entries = BTreeMap::new();
            if agy {
                // Use ACP's labels only as a complete, one-to-one mapping.
                // Mixing inferred and named levels can reverse two selections.
                for id in variants
                    .iter()
                    .map(|&(_, id)| id)
                    .chain(bare.then_some(base))
                {
                    if let Some(level) = self
                        .antigravity_labels
                        .get(id)
                        .and_then(|s| antigravity_label(s))
                    {
                        entries.insert(level, id);
                    }
                }
            }
            let bare_level = if agy && entries.len() == variants.len() + usize::from(bare) {
                entries
                    .iter()
                    .find_map(|(level, id)| (*id == base).then(|| (*level).to_owned()))
            } else {
                entries.clear();
                entries.extend(variants.iter().copied());
                None
            };
            if entries.len() != variants.len() + usize::from(bare_level.is_some()) {
                continue;
            }
            let ids: Vec<_> = LEVELS
                .into_iter()
                .filter_map(|l| {
                    entries
                        .get(l)
                        .filter(|id| **id != base)
                        .map(|id| (*id).to_owned())
                })
                .collect();
            let family = EffortVariants {
                bare,
                bare_level,
                ids,
            };
            let levels: Vec<_> = LEVELS
                .into_iter()
                .filter(|l| entries.contains_key(l))
                .map(str::to_owned)
                .collect();
            let default = family.at(base, None, &levels, agy);
            let members = || {
                variants
                    .iter()
                    .map(|&(_, id)| id)
                    .chain(bare.then_some(base))
            };
            let mut spec = self.catalog_specs.get(default).cloned().unwrap_or_default();
            let specs = || members().filter_map(|m| self.catalog_specs.get(m));
            if spec.credits.is_some()
                && !members().all(|m| {
                    self.catalog_specs.get(m).and_then(|s| s.credits.as_ref())
                        == spec.credits.as_ref()
                })
            {
                spec.credits = None;
            }
            spec.context_window = specs()
                .filter_map(|s| s.context_window.or(s.max_context_window))
                .min();
            spec.max_context_window = specs()
                .filter_map(|s| s.max_context_window.or(s.context_window))
                .min();
            spec.max_output_tokens = specs().filter_map(|s| s.max_output_tokens).min();
            if let Some(media) = &mut spec.modalities {
                media.input.retain(|kind| {
                    kind == "text"
                        || members().all(|m| {
                            self.catalog_specs
                                .get(m)
                                .and_then(|s| s.modalities.as_ref())
                                .is_some_and(|m| m.input.contains(kind))
                        })
                });
            }
            let mut protocols = self
                .model_protocols
                .get(default)
                .cloned()
                .unwrap_or_default();
            for hint in
                members().filter_map(|m| self.model_protocols.get(m)?.native_endpoints.as_ref())
            {
                protocols
                    .native_endpoints
                    .get_or_insert_with(|| hint.clone())
                    .retain(|e| hint.contains(e));
            }
            if let Some(common) = &protocols.native_endpoints {
                if !common.iter().any(|e| {
                    matches!(
                        e,
                        RelayEndpoint::Chat | RelayEndpoint::Messages | RelayEndpoint::Responses
                    )
                }) {
                    continue;
                }
                protocols.preferred_endpoint =
                    protocols.preferred_endpoint.filter(|e| common.contains(e));
            }
            if protocols != Default::default() {
                self.model_protocols.insert(base.into(), protocols);
            }
            if spec != Default::default() {
                self.catalog_specs.insert(base.into(), spec);
            } else {
                self.catalog_specs.remove(base);
            }
            if members().all(|m| self.free_models.contains(m)) {
                self.free_models.insert(base.into());
            } else {
                self.free_models.remove(base);
            }
            let mut tiers = self
                .model_service_tiers
                .get(default)
                .cloned()
                .unwrap_or_default();
            tiers.retain(|tier| {
                members().all(|m| {
                    self.model_service_tiers
                        .get(m)
                        .is_some_and(|v| v.iter().any(|t| t.id == tier.id))
                })
            });
            // An explicit empty intersection is distinct from missing tier data.
            if members().any(|id| self.model_service_tiers.contains_key(id)) {
                self.model_service_tiers.insert(base.into(), tiers);
            }
            for member in members() {
                member_of.insert(member, base);
            }
            self.model_reasoning_levels.insert(base.into(), levels);
            self.model_variants.insert(base.into(), family);
        }
        if !member_of.is_empty() {
            let mut seen = HashSet::new();
            self.models = self
                .models
                .iter()
                .filter_map(|id| match member_of.get(id.as_str()) {
                    Some(&base) => seen.insert(base).then(|| base.to_owned()),
                    None => Some(id.clone()),
                })
                .collect();
        }
    }

    fn chat_model(&self, id: &str) -> bool {
        if let Some(media) = self
            .catalog_specs
            .get(id)
            .and_then(|s| s.modalities.as_ref())
            && !media.output.is_empty()
        {
            return media.output.iter().any(|kind| kind == "text");
        }
        crate::gateway::conversational_name(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use nextjson::json;

    fn catalog(ids: &[&str]) -> ModelCatalog {
        ModelCatalog {
            models: ids.iter().map(|s| (*s).to_owned()).collect(),
            ..Default::default()
        }
    }

    fn config() -> Result<Config> {
        Config::parse(&json!({"providers":[{"id":"r","models":["manual"],"endpoints":{"chat":"https://relay.example/v1"}}]}).to_string())
    }

    #[test]
    fn relay_variants_respect_names_protocols_and_provenance() -> Result<()> {
        let mut cfg = config()?;
        let p = &mut cfg.providers[0];
        let ids = [
            "org2/vision-low",
            "org2/vision-high",
            "v2-low",
            "v2-high",
            "v2-HIGH",
            "v3-high",
            "v3-max",
            "a4-low",
            "a4-high",
            "a5-low",
            "a5-high",
            "a6-medium",
            "a6-none",
            "embedding-1-low",
            "embedding-1-high",
            "v7-low",
            "v7-high",
            "v8-minimal",
            "v8-xhigh",
        ];
        p.model_ids = BTreeMap::from([
            ("daily".into(), "a4-low".into()),
            ("a5".into(), "another".into()),
        ]);
        let mut input = catalog(&ids);
        for (id, protocol) in [
            ("v7-low", RelayEndpoint::Chat),
            ("v7-high", RelayEndpoint::Messages),
        ] {
            input.model_protocols.insert(
                id.into(),
                super::super::RelayProtocols {
                    native_endpoints: Some([protocol].into()),
                    preferred_endpoint: Some(protocol),
                },
            );
        }
        let output = input.clone().listed_as(p);
        let mut expected = ids[..ids.len() - 2].to_vec();
        expected[7] = "daily";
        expected.push("v8");
        assert_eq!(output.models, expected);
        assert_eq!(output.model_reasoning_levels["v8"], ["minimal", "xhigh"]);
        assert_eq!(input.clone().for_endpoints(&p.endpoints, true).models, ids);
        for url in [
            "https://api.openai.com/v1",
            "https://openrouter.ai/api/v1",
            "https://project.openai.azure.com/openai/v1",
            "https://bedrock-runtime.us-east-1.amazonaws.com/openai/v1",
        ] {
            p.endpoints.chat = url.into();
            assert_eq!(input.clone().listed_as(p).models.len(), ids.len(), "{url}");
        }
        Ok(())
    }

    #[test]
    fn relay_variants_with_disjoint_tiers_do_not_infer_fast() -> Result<()> {
        let mut cfg = config()?;
        let p = &mut cfg.providers[0];
        let mut models = catalog(&["gpt-6.2-astra-low", "gpt-6.2-astra-high"]);
        for (model, tier) in models.models.iter().zip(["ultrafast", "priority"]) {
            models
                .model_service_tiers
                .insert(model.clone(), vec![super::super::ServiceTier::named(tier)]);
        }
        models.sync_selection(p)?;
        assert_eq!(p.max_tier("gpt-6.2-astra"), None);
        assert_eq!(
            p.max_tier("gpt-6.2-astra-high"),
            Some(config::ModelTier::Priority)
        );
        Ok(())
    }

    #[test]
    fn relay_variants_keep_exact_ids_and_reject_invalid_cached_mappings() -> Result<()> {
        let mut cfg = config()?;
        let ids = [
            "a1-High", "other", "a1-low", "b2-low", "b2", "b2-high", "c3-low", "c3-xhigh",
        ];
        let p = &mut cfg.providers[0];
        assert_eq!(
            catalog(&ids).sync_selection(p)?,
            ["a1", "other", "b2", "c3"]
        );
        assert_eq!(p.wire_name("a1"), "a1-High");
        assert_eq!(p.wire_name("b2"), "b2");
        assert_eq!(p.wire_name("c3"), "c3-low");
        assert_eq!(p.sent_id("b2", Some("medium")), "b2-high");
        assert_eq!(p.sent_id("a1", Some("none")), "a1-low");
        assert_eq!(p.sent_id("a1-low", Some("high")), "a1-low");
        let mut renamed = cfg.renamed_model_id("r/a1", Some("daily"))?;
        let p = &mut renamed.providers[0];
        assert_eq!(
            catalog(&ids).sync_selection(p)?,
            ["daily", "other", "b2", "c3"]
        );
        assert_eq!(p.sent_id("daily", Some("max")), "a1-High");
        p.upstream_names.insert("*".into(), "relay/*".into());
        assert_eq!(p.wire_name("daily"), "relay/a1-High");
        p.upstream_names.insert("daily".into(), "p/*".into());
        assert_eq!(p.wire_name("daily"), "p/daily");
        renamed.validate()?;
        renamed.providers[0]
            .model_variants
            .get_mut("daily")
            .unwrap()
            .ids[0] = "b2-low".into();
        assert!(renamed.validate().is_err());
        Ok(())
    }
}
