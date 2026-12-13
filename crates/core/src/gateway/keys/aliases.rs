//! Client model names are local to one key. Resolve once at the boundary so
//! the normal route, budget and account checks always see the actual target.
use super::{Access, Entry, Gateway, Route, config, save};
use crate::gateway::{ForwardClient, build_routes};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use std::{collections::BTreeMap, path::Path};

const MAX_NAMES: usize = 200;
const MAX_BYTES: usize = 120;

#[derive(Default)]
pub(super) struct Aliases(BTreeMap<String, (String, String)>);

impl From<BTreeMap<String, String>> for Aliases {
    fn from(names: BTreeMap<String, String>) -> Self {
        Self(
            names
                .into_iter()
                .map(|(name, target)| (name.to_lowercase(), (name, target)))
                .collect(),
        )
    }
}

impl Access {
    pub(in crate::gateway) fn original<'a>(&'a self, name: &'a str) -> &'a str {
        if self.aliases.0.is_empty() || name.len() > MAX_BYTES * 3 {
            return name;
        }
        self.aliases
            .0
            .get(&name.to_lowercase())
            .map_or(name, |(_, id)| id)
    }

    pub(in crate::gateway) fn agent_catalog<'a>(
        &'a self,
        gw: &'a Gateway,
    ) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.catalog(gw)
            .filter(|(_, id)| self.conversational(gw, gw.routes[*id]))
    }

    // Keep metadata and client-specific limits keyed by the original ID.
    // Use the canonical group ID for auto/... entries. A name shadowing a
    // different route must never advertise that other route's capabilities.
    pub(in crate::gateway) fn catalog<'a>(
        &'a self,
        gw: &'a Gateway,
    ) -> impl Iterator<Item = (&'a str, &'a str)> {
        let mut names = BTreeMap::<&str, Vec<&str>>::new();
        for (name, target) in self.aliases.0.values() {
            names.entry(target).or_default().push(name);
        }
        gw.listed_ids()
            .filter(|id| self.lists(gw, gw.routes[*id]))
            .flat_map(move |id| {
                let canonical = match gw.routes[id] {
                    Route::Group { index, .. } if id.starts_with("auto/") => &gw.group_ids[index],
                    _ => id,
                };
                let aliases = names.remove(canonical.as_str());
                let plain = aliases.is_none() && self.original(id) == id;
                aliases
                    .into_iter()
                    .flatten()
                    .map(move |name| (name, id.as_str()))
                    .chain(plain.then_some((id.as_str(), id.as_str())))
            })
    }
}

fn grants(gw: &Gateway, entry: &mut Entry) -> Result<Access> {
    let mut access = Access::default();
    access.resolve_accounts(&gw.root, &gw.config, &gw.token.value, entry)?;
    access.models.clone_from(&entry.models);
    Ok(access)
}

fn target<'a>(gw: &'a Gateway, access: &Access, id: &str) -> Option<&'a str> {
    let (key, route) = gw.resolve(id)?;
    if !access.allows(gw, *route) {
        return None;
    }
    match route {
        Route::Group { index, .. } => Some(&gw.group_ids[*index]),
        Route::Model(t) => {
            let p = &gw.config.providers[t.provider];
            (key.split_once('/') == Some((&p.id, &p.models[t.model]))).then_some(key)
        }
        Route::Disabled => None,
    }
}

pub(super) fn edit(
    root: &Path,
    keys: &mut [Entry],
    index: usize,
    input: Option<&str>,
) -> Result<Value> {
    let proposed: Option<BTreeMap<String, String>> = input
        .map(nextjson::from_str)
        .transpose()
        .map_err(|_| anyhow::anyhow!("expected a map of model names to targets"))?;
    if let Some(names) = &proposed {
        ensure!(
            names.len() <= MAX_NAMES,
            "at most {MAX_NAMES} model names per key"
        );
        if names.is_empty() {
            keys[index].aliases.clear();
            save(root, keys)?;
            return Ok(keys[index].view());
        }
    }
    let gw = build_routes(
        config::load(root)?,
        config::gateway_key(root)?,
        Default::default(),
        root,
        ForwardClient::new(),
    )?;
    let mut access = grants(&gw, &mut keys[index])?;
    if let Some(id) = keys[index].issuer.clone() {
        let parent = keys
            .iter_mut()
            .find(|k| k.id == id)
            .context("issuer unavailable")?;
        access.inherit_accounts(grants(&gw, parent)?);
    }
    let Some(proposed) = proposed else {
        return Ok(json!(
            gw.routes
                .keys()
                .filter(|id| id.contains('/') && target(&gw, &access, id) == Some(id.as_str()))
                .collect::<Vec<_>>()
        ));
    };
    let mut names = BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    for (name, id) in proposed {
        let (name, id) = (name.trim(), id.trim());
        if name.is_empty() && id.is_empty() {
            continue;
        }
        let lower = name.to_lowercase();
        ensure!(
            !name.is_empty()
                && name.len() <= MAX_BYTES
                && !lower.starts_with("re:")
                && !name
                    .chars()
                    .any(|c| c.is_control() || c.is_whitespace() || c == '*'),
            "expected one model name of at most {MAX_BYTES} bytes without patterns"
        );
        ensure!(
            id.len() <= 300
                && id.contains('/')
                && !id.starts_with('/')
                && !id.ends_with('/')
                && !id.contains('*')
                && !id.starts_with("re:"),
            "expected provider/model or group/name"
        );
        let real =
            target(&gw, &access, id).context("unknown or unauthorized model alias target")?;
        ensure!(
            lower != id.to_lowercase() && lower != real.to_lowercase(),
            "model name must differ from its target"
        );
        ensure!(seen.insert(lower), "duplicate model name");
        names.insert(name.to_owned(), real.to_owned());
    }
    keys[index].aliases = names;
    save(root, keys)?;
    Ok(keys[index].view())
}
