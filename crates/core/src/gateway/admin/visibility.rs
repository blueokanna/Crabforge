//! A mixed group can be granted for inference. Its full definition, including
//! pinned members, classifiers and inactive routing choices, belongs to the owner.
use crate::config::{Config, ResolvedGroups};
use anyhow::{Result, ensure};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct PrivateRoutes<'a> {
    providers: BTreeSet<&'a str>,
    groups: BTreeSet<String>,
    cfg: &'a Config,
    resolved: &'a ResolvedGroups,
}

impl<'a> PrivateRoutes<'a> {
    pub(super) fn new(cfg: &'a Config, resolved: &'a ResolvedGroups) -> Self {
        let providers = cfg
            .providers
            .iter()
            .filter(|p| p.owner_only())
            .map(|p| p.id.as_str())
            .collect();
        let mut routes = Self {
            providers,
            groups: BTreeSet::new(),
            cfg,
            resolved,
        };
        if routes.providers.is_empty() {
            return routes;
        }
        let mut parents = BTreeMap::<String, Vec<&str>>::new();
        let mut pending = Vec::new();
        for (id, members) in &resolved.members {
            let references = members
                .iter()
                .chain(cfg.group_placed.get(id).into_iter().flatten())
                .chain(cfg.group_off.get(id).into_iter().flatten())
                .chain(
                    cfg.group_tiers
                        .get(id)
                        .into_iter()
                        .flat_map(|t| t.members.keys()),
                )
                .chain(cfg.group_weights.get(id).into_iter().flat_map(|w| w.keys()))
                .chain(
                    cfg.group_last_weights
                        .get(id)
                        .into_iter()
                        .flat_map(|w| w.keys()),
                )
                .chain(cfg.group_picks.get(id))
                .chain(cfg.group_last_picks.get(id))
                .map(String::as_str)
                .chain(
                    cfg.group_classifiers
                        .get(id)
                        .into_iter()
                        .flat_map(|c| c.targets()),
                )
                .chain(
                    cfg.group_rules
                        .get(id)
                        .into_iter()
                        .flatten()
                        .flat_map(|r| r.targets()),
                )
                .chain(
                    cfg.group_match
                        .get(id)
                        .into_iter()
                        .flatten()
                        .map(|pattern| {
                            let text = pattern.as_str();
                            text.strip_prefix("free:").unwrap_or(text)
                        }),
                );
            for reference in references {
                if routes.personal_provider(reference) {
                    pending.push(id.as_str());
                    break;
                }
                if let Some(group) = routes.group(reference) {
                    parents.entry(group).or_default().push(id);
                }
            }
        }
        while let Some(id) = pending.pop() {
            if routes.groups.insert(id.to_owned()) {
                pending.extend(parents.remove(id).unwrap_or_default());
            }
        }
        routes
    }

    fn personal_provider(&self, reference: &str) -> bool {
        reference.split_once('/').is_some_and(|(id, _)| {
            let current = self.cfg.former_providers.get(id).map_or(id, String::as_str);
            self.providers.contains(current)
        })
    }

    fn group(&self, reference: &str) -> Option<String> {
        if !reference.starts_with("group/") && !reference.starts_with("auto/") {
            return None;
        }
        let canonical = self.resolved.group_reference(self.cfg, reference)?;
        Some(canonical["group/".len()..].to_owned())
    }

    pub(super) fn contains(&self, reference: &str) -> bool {
        let reference = reference.trim();
        if self.providers.is_empty() {
            return false;
        }
        self.personal_provider(reference)
            || self
                .group(reference)
                .is_some_and(|group| self.groups.contains(&group))
            || self
                .resolved
                .aliases
                .get(reference)
                .and_then(|id| id.strip_prefix("group/"))
                .is_some_and(|id| self.groups.contains(id))
            || self.cfg.providers.iter().any(|p| {
                p.owner_only()
                    && p.models
                        .iter()
                        .chain(p.variant_ids())
                        .any(|model| model == reference)
            })
            || self
                .cfg
                .auto_stand_in(reference)
                .is_some_and(|id| self.personal_provider(&id))
    }
}

pub(super) fn private_groups(cfg: &Config, resolved: &ResolvedGroups) -> BTreeSet<String> {
    PrivateRoutes::new(cfg, resolved).groups
}

// Apply a partial, stable order only to the slots visible to the caller.
pub(super) fn arrange<T>(
    items: &mut [T],
    requested: &[String],
    name: impl Fn(&T) -> Option<&str>,
) -> Result<()> {
    let mut ranks = BTreeMap::new();
    for (index, id) in requested.iter().enumerate() {
        ensure!(ranks.insert(id.as_str(), index).is_none(), "duplicate ID");
    }
    let mut slots = Vec::new();
    let mut visible = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if let Some(id) = name(item) {
            slots.push(index);
            visible.push((ranks.remove(id).unwrap_or(usize::MAX), index));
        }
    }
    ensure!(ranks.is_empty(), "unknown ID");
    visible.sort_unstable();
    let mut destination: Vec<_> = (0..items.len()).collect();
    for ((_, from), to) in visible.into_iter().zip(slots) {
        destination[from] = to;
    }
    for index in 0..items.len() {
        while destination[index] != index {
            let next = destination[index];
            items.swap(index, next);
            destination.swap(index, next);
        }
    }
    Ok(())
}
