//! Resolve persisted scopes against the catalog that serves the request. The
//! settings file is the commit point for a rename, even across a restart.
use super::{Entry, groups, load_locked, save};
use crate::config::{self, Config};
use anyhow::{Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(super) fn resolve(cfg: &Config, id: &mut String) {
    let Some((provider, tail)) = id.split_once('/') else {
        return;
    };
    if provider == "group" {
        if let Some(name) = cfg.former_groups.get(tail) {
            *id = format!("group/{name}");
        }
    } else if let Some(name) = cfg.former_providers.get(provider) {
        *id = format!("{name}/{tail}");
    }
}

pub(super) fn models(cfg: &Config, values: &mut BTreeSet<String>) {
    if cfg.former_groups.is_empty() && cfg.former_providers.is_empty() {
        return;
    }
    *values = std::mem::take(values)
        .into_iter()
        .map(|mut id| {
            resolve(cfg, &mut id);
            id
        })
        .collect();
}

pub(super) fn pins(cfg: &Config, values: &mut BTreeMap<String, String>) -> Result<()> {
    if !cfg.former_providers.is_empty() {
        for (mut pin, revision) in std::mem::take(values) {
            resolve(cfg, &mut pin);
            ensure!(
                values.insert(pin, revision).is_none(),
                "conflicting account grants after provider rename"
            );
        }
    }
    Ok(())
}

impl Entry {
    pub(super) fn resolve_names(&mut self, cfg: &Config) -> Result<()> {
        models(cfg, &mut self.models);
        for target in self.aliases.values_mut() {
            resolve(cfg, target);
        }
        pins(cfg, &mut self.accounts)?;
        for limit in &mut self.limits {
            limit.resolve_names(cfg);
        }
        Ok(())
    }
}

// While the old catalog is still authoritative, replace references to any
// aliases about to disappear. Each replacement is equivalent under that
// catalog, so interruption between files leaves the old policy intact.
pub(crate) fn before_edit(root: &Path, old: &Config, next: &Config) -> Result<()> {
    let retired = old
        .former_providers
        .iter()
        .any(|(id, target)| next.former_providers.get(id) != Some(target))
        || old
            .former_groups
            .iter()
            .any(|(id, target)| next.former_groups.get(id) != Some(target));
    let previous = old
        .providers
        .iter()
        .map(|p| p.id.as_str())
        .collect::<BTreeSet<_>>();
    let added = next
        .providers
        .iter()
        .map(|p| p.id.as_str())
        .chain(next.former_providers.keys().map(String::as_str))
        .filter(|id| !previous.contains(id) && !old.former_providers.contains_key(*id))
        .collect::<BTreeSet<_>>();
    let added_groups = next
        .groups
        .keys()
        .chain(next.former_groups.keys())
        .filter(|g| !old.groups.contains_key(*g) && !old.former_groups.contains_key(*g))
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    if !retired && added.is_empty() && added_groups.is_empty() {
        return Ok(());
    }
    let mut keys = load_locked(root)?;
    let mut groups = groups::read_raw(root)?;
    let check = |id: &str| -> Result<()> {
        if let Some((provider, name)) = id.split_once('/') {
            ensure!(
                !(added.contains(provider) || provider == "group" && added_groups.contains(name)),
                "a gateway key or account group still references {id}, remove that scope before reusing its name"
            );
        }
        Ok(())
    };
    for key in &mut keys {
        key.resolve_names(old)?;
        for id in key
            .accounts
            .keys()
            .chain(key.models.iter())
            .chain(key.aliases.values())
            .chain(key.limits.iter().flat_map(|l| l.references()))
        {
            check(id)?;
        }
    }
    for members in groups.values_mut() {
        pins(old, members)?;
        for id in members.keys() {
            check(id)?;
        }
    }
    if retired {
        if !groups.is_empty() {
            config::replace_contents(&root.join(groups::FILE), &groups::encode(&groups)?, None)?;
        }
        if !keys.is_empty() {
            save(root, &keys)?;
        }
    }
    Ok(())
}
