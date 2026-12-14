use super::{Config, MemberPattern, load, settings_lock, valid_id, valid_model_id, write_settings};
use anyhow::{Context, Result, ensure};
use std::path::Path;

pub fn rename_provider(dir: &Path, previous: &str, from: &str, to: &str) -> Result<()> {
    let _lock = settings_lock(dir)?;
    let mut cfg = load(dir)?;
    cfg.check_snapshot(previous)?;
    let to = to.trim();
    if from == to {
        ensure!(
            cfg.providers.iter().any(|p| p.id == from),
            "unknown provider"
        );
        return Ok(());
    }
    // Retrying after one profile failed resumes the remaining profile edits.
    if cfg
        .former_providers
        .get(from)
        .is_none_or(|current| current != to)
    {
        let previous = cfg.clone();
        cfg.rename_provider(from, to)?;
        crate::gateway::keys::before_edit(dir, &previous, &cfg)?;
        write_settings(dir, &cfg)?;
    }
    crate::agents::omp_settings::rename_provider(dir, from, to)
        .with_context(|| format!("provider renamed. Retry profile migration with crabforge-cli provider rename {from} {to}"))?;
    Ok(())
}

impl Config {
    /// An exact choice saved before a family was folded remains selectable by
    /// its old ID. It is not a new entry in the public model picker.
    pub fn is_variant_id(&self, id: &str) -> bool {
        let Some((provider, model)) = id.split_once('/') else {
            return false;
        };
        self.providers.iter().any(|p| {
            p.id == provider
                && !self.disabled_providers.contains(provider)
                && !p.delisted(model)
                && p.variant_ids().any(|member| member == model)
        })
    }

    /// Resolve an older qualified model ID only while its provider still offers that model.
    pub fn renamed_model(&self, id: &str) -> Option<String> {
        let (former, model) = id.split_once('/')?;
        let current = self
            .former_providers
            .get(former)
            .map_or(former, String::as_str);
        let provider = self.providers.iter().find(|p| p.id == current)?;
        let model = match provider.former_models.get(model) {
            Some(id) => id.as_str(),
            None if former != current => model,
            None => return None,
        };
        provider
            .models
            .iter()
            .chain(provider.variant_ids())
            .any(|m| m == model)
            .then(|| format!("{current}/{model}"))
    }

    /// Return a complete validated edit. Old grants and limits are resolved
    /// against the same settings snapshot as the visible directory.
    pub fn renamed_model_id(&self, id: &str, new: Option<&str>) -> Result<Self> {
        let (provider, from) = id.split_once('/').context("expected provider/model")?;
        let provider = self
            .former_providers
            .get(provider)
            .map_or(provider, String::as_str);
        let mut cfg = self.clone();
        let p = cfg
            .providers
            .iter_mut()
            .find(|p| p.id == provider)
            .context("unknown provider")?;
        ensure!(
            p.supports_model_ids(),
            "listing IDs require a conversation provider"
        );
        // A directory sync can remove a model from the selection without
        // removing its listing preference. Editing that preference must not
        // re-enable the route.
        let current = p.former_models.get(from).cloned();
        let from = current.as_deref().unwrap_or(from);
        let id = format!("{provider}/{from}");
        let index = p.models.iter().position(|m| m == from);
        ensure!(
            index.is_some() || p.model_ids.contains_key(from),
            "unknown model"
        );
        let own = p.original_id(from).to_owned();
        let to = new.map(str::trim).unwrap_or(&own);
        if to == from {
            return Ok(cfg);
        }
        ensure!(
            to == own
                || valid_model_id(to)
                    && !to.contains('*')
                    && !to.starts_with('-')
                    && !to.starts_with("group/"),
            "invalid catalog ID"
        );
        ensure!(
            !p.models.iter().any(|m| m == to)
                && !p.model_ids.contains_key(to)
                && !p.model_directory.as_ref().is_some_and(|d| d.knows(to))
                && p.former_models.get(to).is_none_or(|target| target == from),
            "catalog ID already in use: {to}"
        );
        fn move_entry<T>(
            map: &mut std::collections::BTreeMap<String, T>,
            from: &str,
            to: &str,
        ) -> Result<()> {
            ensure!(!map.contains_key(to), "conflicting settings for {to}");
            if let Some(entry) = map.remove(from) {
                map.insert(to.to_owned(), entry);
            }
            Ok(())
        }
        if let Some(index) = index {
            to.clone_into(&mut p.models[index]);
        }
        p.model_ids.remove(from);
        if to != own {
            p.model_ids.insert(to.into(), own.clone());
        }
        p.former_models.remove(to);
        for target in p.former_models.values_mut().filter(|v| *v == from) {
            to.clone_into(target);
        }
        p.former_models.insert(from.into(), to.into());
        move_entry(&mut p.catalog_specs, from, to)?;
        move_entry(&mut p.model_protocols, from, to)?;
        move_entry(&mut p.model_apis, from, to)?;
        ensure!(
            !p.fast_offered.contains(to),
            "conflicting Fast offer for {to}"
        );
        if p.fast_offered.remove(from) {
            p.fast_offered.insert(to.into());
        }
        move_entry(&mut p.model_reasoning_levels, from, to)?;
        move_entry(&mut p.model_variants, from, to)?;
        move_entry(&mut p.upstream_names, from, to)?;
        move_entry(&mut p.contexts, from, to)?;
        move_entry(&mut p.outputs, from, to)?;
        if p.free_models.remove(from) {
            p.free_models.insert(to.into());
        }
        if let Some(directory) = &mut p.model_directory {
            directory.rename(from, to);
        }
        for window in &mut p.rate_windows {
            for model in &mut window.models {
                if model == from {
                    to.clone_into(model);
                }
            }
        }
        let target = format!("{provider}/{to}");
        cfg.remap_model_refs(
            |old| (old == id).then(|| target.clone()),
            |glob| glob.eq_ignore_ascii_case(&id).then(|| target.clone()),
        )?;
        cfg.remap_templates()?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub(crate) fn rename_provider(&mut self, from: &str, to: &str) -> Result<()> {
        let index = self
            .providers
            .iter()
            .position(|p| p.id == from)
            .context("unknown provider")?;
        ensure!(
            valid_id(to) && !matches!(to, "auto" | "group" | "crabforge"),
            "invalid or reserved provider ID {to:?}"
        );
        ensure!(
            !self.providers.iter().any(|p| p.id == to),
            "provider {to} already exists"
        );
        let provider = &mut self.providers[index];
        if provider.catalog.is_empty() {
            provider.catalog = super::groups::default_catalog(from).to_owned();
        }
        provider.id = to.to_owned();
        for entry in std::iter::once(&mut self.web_search).chain(&mut self.searcher_then) {
            if super::search_provider(entry) == Some(from) {
                *entry = if entry == from && super::search_provider(to).is_some() {
                    to.to_owned()
                } else {
                    format!("provider:{to}")
                };
            }
        }
        if self.disabled_providers.remove(from) {
            self.disabled_providers.insert(to.to_owned());
        }
        let prefix = format!("{from}/");
        let rename = |id: &str| {
            id.strip_prefix(&prefix)
                .map(|model| format!("{to}/{model}"))
        };
        self.remap_model_refs(rename, |glob| {
            let (provider, tail) = glob.split_once('/')?;
            provider
                .eq_ignore_ascii_case(from)
                .then(|| format!("{to}/{tail}"))
        })?;
        if self.auto_group_skip.remove(from) {
            self.auto_group_skip.insert(to.to_owned());
        }
        self.former_providers.remove(to);
        for current in self.former_providers.values_mut().filter(|id| *id == from) {
            *current = to.to_owned();
        }
        self.former_providers.insert(from.to_owned(), to.to_owned());
        self.remap_templates()?;
        self.validate()
    }

    fn remap_model_refs(
        &mut self,
        rename: impl Fn(&str) -> Option<String> + Copy,
        pattern: impl Fn(&str) -> Option<String>,
    ) -> Result<()> {
        self.rename_client_limits(rename)?;
        for current in [
            &mut self.agy_subagent,
            &mut self.vision,
            &mut self.image_gen,
            &mut self.video_gen,
            &mut self.web_search,
        ]
        .into_iter()
        .chain(&mut self.searcher_then)
        {
            if let Some(id) = rename(current) {
                *current = id;
            }
        }
        for members in self
            .groups
            .values_mut()
            .chain(self.group_placed.values_mut())
            .chain(self.providers.iter_mut().map(|p| &mut p.fallback))
        {
            for id in members {
                if let Some(new) = rename(id) {
                    *id = new;
                }
            }
        }
        for rules in self.group_match.values_mut() {
            for rule in rules {
                let text = rule.as_str();
                let (qualifier, glob) = text
                    .strip_prefix("free:")
                    .map_or(("", text), |s| ("free:", s));
                if let Some(new) = pattern(glob) {
                    *rule = MemberPattern::try_from(format!("{qualifier}{new}"))?;
                }
            }
        }
        for off in self.group_off.values_mut() {
            *off = std::mem::take(off)
                .into_iter()
                .map(|id| rename(&id).unwrap_or(id))
                .collect();
        }
        for rule in self.group_rules.values_mut().flatten() {
            rule.remap(|id| Some(rename(id).unwrap_or_else(|| id.to_owned())));
        }
        for classifiers in self.group_classifiers.values_mut() {
            classifiers.rename_targets(rename);
        }
        for pick in self
            .group_picks
            .values_mut()
            .chain(self.group_last_picks.values_mut())
        {
            if let Some(new) = rename(pick) {
                *pick = new;
            }
        }
        for weights in self
            .group_weights
            .values_mut()
            .chain(self.group_last_weights.values_mut())
        {
            *weights = std::mem::take(weights)
                .into_iter()
                .map(|(id, weight)| (rename(&id).unwrap_or(id), weight))
                .collect();
        }
        self.model_same_as = std::mem::take(&mut self.model_same_as)
            .into_iter()
            .map(|(id, model)| (rename(&id).unwrap_or(id), model))
            .collect();
        for tiers in std::iter::once(&mut self.model_tiers).chain(self.agent_tiers.values_mut()) {
            for (id, tier) in std::mem::take(tiers) {
                let id = rename(&id).unwrap_or(id);
                ensure!(
                    tiers.insert(id, tier).is_none_or(|old| old == tier),
                    "conflicting model speeds"
                );
            }
        }
        for policy in self.group_tiers.values_mut() {
            for (id, tier) in std::mem::take(&mut policy.members) {
                let id = rename(&id).unwrap_or(id);
                ensure!(
                    policy
                        .members
                        .insert(id, tier)
                        .is_none_or(|old| old == tier),
                    "conflicting member speeds"
                );
            }
        }
        for (id, tiers) in std::mem::take(&mut self.model_price_tiers) {
            let id = rename(&id).unwrap_or(id);
            ensure!(
                self.model_price_tiers
                    .get(&id)
                    .is_none_or(|saved| saved == &tiers),
                "conflicting price tiers for {id:?}"
            );
            self.model_price_tiers.insert(id, tiers);
        }
        for (id, prices) in std::mem::take(&mut self.model_prices) {
            let id = rename(&id).unwrap_or(id);
            ensure!(
                self.model_prices
                    .get(&id)
                    .is_none_or(|saved| saved == &prices),
                "conflicting token prices for {id:?}"
            );
            self.model_prices.insert(id, prices);
        }
        for (id, levels) in std::mem::take(&mut self.model_efforts) {
            let id = rename(&id).unwrap_or(id);
            ensure!(
                self.model_efforts
                    .get(&id)
                    .is_none_or(|saved| saved == &levels),
                "conflicting reasoning levels for {id:?}"
            );
            self.model_efforts.insert(id, levels);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_search_renames_do_not_switch_to_external_services() -> Result<()> {
        let mut cfg = Config::parse(
            r#"{"web_search":"daily","searcher_then":["daily","daily/m","group/research"],"groups":{"research":["daily/m"]},"providers":[{"id":"daily","models":["m"],"endpoints":{"chat":"http://localhost/v1"}}]}"#,
        )?;
        cfg.rename_provider("daily", "deepseek")?;
        assert_eq!(cfg.web_search, "provider:deepseek");
        cfg.rename_provider("deepseek", "brave")?;
        assert_eq!(cfg.web_search, "provider:brave");
        cfg = cfg.renamed_group("research", "docs")?;
        assert_eq!(
            cfg.searcher_then,
            ["provider:brave", "brave/m", "group/docs"]
        );
        cfg.web_search = "brave".into();
        cfg.rename_provider("brave", "daily")?;
        assert_eq!(cfg.web_search, "brave");
        Ok(())
    }

    #[test]
    fn former_names_follow_the_provider_until_reclaimed() -> Result<()> {
        let mut cfg = Config::parse(
            r#"{"providers":[{"id":"auto","models":["m"],"endpoints":{"chat":"http://localhost/v1"}},{"id":"other","models":["n"],"endpoints":{"chat":"http://localhost/v1"}}]}"#,
        )?;
        cfg.rename_provider("auto", "first")?;
        cfg.rename_provider("first", "second")?;
        let mut cfg = Config::parse(&cfg.to_json()?)?;
        assert_eq!(cfg.renamed_model("auto/m").as_deref(), Some("second/m"));
        assert!(cfg.renamed_model("first/n").is_none());
        cfg.rename_provider("other", "first")?;
        assert!(cfg.renamed_model("first/m").is_none());
        assert_eq!(cfg.renamed_model("other/n").as_deref(), Some("first/n"));
        Ok(())
    }
}
