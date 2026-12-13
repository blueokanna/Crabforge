//! Local groups keep the credential revision from the time each member was
//! selected. Resolve references again at admission so edits take effect live.
use super::{Access, Entry, MAX_BYTES, accounts, grants, load};
use crate::{config, subscription_plugins};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::ErrorKind,
    path::Path,
};
use zeroize::Zeroizing;

pub(super) const FILE: &str = "gateway-account-groups.json";
pub mod transfer;
type Grants = BTreeMap<String, String>;
type Groups = BTreeMap<String, Grants>;

fn read(root: &Path) -> Result<Groups> {
    let mut groups = read_raw(root)?;
    if !groups.is_empty() {
        let cfg = config::load(root)?;
        for group in groups.values_mut() {
            super::names::pins(&cfg, group)?;
        }
    }
    Ok(groups)
}

pub(super) fn read_raw(root: &Path) -> Result<Groups> {
    let data = match config::read_limited(&root.join(FILE), MAX_BYTES) {
        Ok(data) => data,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => return Err(e.into()),
    };
    let groups: Groups = nextjson::from_slice(&data)
        .map_err(|_| anyhow::anyhow!("invalid gateway account groups"))?;
    validate(&groups)?;
    Ok(groups)
}

fn validate(groups: &Groups) -> Result<()> {
    ensure!(groups.len() <= 128, "too many gateway account groups");
    for (name, group) in groups {
        ensure!(
            super::name(name)? == *name && !name.contains(['!', '@', '/']),
            "invalid gateway account group name"
        );
        ensure!(
            !group.is_empty()
                && group.len() <= 128
                && group.iter().all(|(pin, rev)| !rev.is_empty()
                    && pin.split_once('/').is_some_and(|(p, id)| !p.is_empty()
                        && !id.is_empty()
                        && !id.starts_with('!'))),
            "invalid gateway account group members"
        );
    }
    Ok(())
}

pub(super) fn encode(groups: &Groups) -> Result<Vec<u8>> {
    validate(groups)?;
    let bytes = nextjson::to_vec(groups).map_err(anyhow::Error::msg)?;
    ensure!(bytes.len() <= MAX_BYTES, "account groups exceed 512 KiB");
    Ok(bytes)
}

pub(super) fn manage(
    root: &Path,
    action: &str,
    label: &str,
    members: Vec<String>,
) -> Result<Value> {
    let mut groups = read(root)?;
    if action != "groups" {
        let name = super::name(label)?;
        ensure!(
            !name.contains(['@', '!', '/']),
            "invalid account group name"
        );
        let exists = groups.contains_key(&name);
        match action {
            "group-add" | "group-set" => {
                ensure!(
                    exists == (action == "group-set"),
                    "account group already exists or is missing"
                );
                ensure!(exists || groups.len() < 128, "too many account groups");
                ensure!(
                    !members.is_empty()
                        && members.iter().all(|s| s
                            .split_once('/')
                            .is_some_and(|(_, id)| !id.starts_with('!'))),
                    "select at least one account pin"
                );
                let mut bindings = grants(root, members)?;
                if let Some(previous) = groups.get(&name) {
                    preserve(previous, &mut bindings);
                }
                groups.insert(name, bindings);
            }
            "group-remove" => {
                ensure!(exists, "unknown account group");
                let include = format!("@{name}");
                let exclude = format!("!{include}");
                ensure!(
                    !load(root)?
                        .iter()
                        .any(|k| k.accounts.contains_key(&include)
                            || k.accounts.contains_key(&exclude)),
                    "account group is used by a gateway key"
                );
                groups.remove(&name);
            }
            _ => anyhow::bail!("unknown account group action"),
        }
        let bytes = encode(&groups)?;
        config::replace_contents(&root.join(FILE), &bytes, None)?;
    }
    Ok(Value::Array(
        groups
            .iter()
            .map(|(name, g)| json!({"name":name,"accounts":g.keys().collect::<Vec<_>>()}))
            .collect(),
    ))
}

pub(super) fn preserve(old: &Grants, new: &mut Grants) {
    for (pin, binding) in new {
        if let Some(original) = old.get(pin) {
            binding.clone_from(original);
        }
    }
}

pub(super) fn bind(root: &Path, values: Vec<String>) -> Result<Grants> {
    if values.is_empty() || values == ["all"] {
        return Ok(Default::default());
    }
    ensure!(values.len() <= 128, "too many account grants");
    let mut groups = None;
    let mut requested = Vec::new();
    let mut negative = BTreeSet::new();
    let mut positive = BTreeSet::new();
    let mut result = Grants::new();
    for value in values {
        if let Some(name) = value.strip_prefix('@').or_else(|| value.strip_prefix("!@")) {
            if groups.is_none() {
                groups = Some(read(root)?);
            }
            ensure!(
                groups.as_ref().unwrap().contains_key(name),
                "unknown account group"
            );
            result.insert(value, "group".into());
        } else {
            let (provider, id) = value
                .split_once('/')
                .context("expected provider/account or @group")?;
            if let Some(id) = id.strip_prefix('!') {
                let pin = format!("{provider}/{id}");
                negative.insert(pin.clone());
                requested.push(pin);
            } else {
                positive.insert(value.clone());
                requested.push(value);
            }
        }
    }
    ensure!(
        positive.is_disjoint(&negative),
        "conflicting account grants"
    );
    for (pin, revision) in grants(root, requested)? {
        let name = if negative.contains(&pin) {
            pin.replacen('/', "/!", 1)
        } else {
            pin
        };
        result.insert(name, revision);
    }
    Ok(result)
}

fn current(root: &Path, token: &str, p: &config::Provider) -> Result<Grants> {
    if let Some(plugin) = &p.subscription_plugin {
        return subscription_plugins::account_revisions(root, plugin);
    }
    if !p.key_env.is_empty()
        && let Some(key) = config::provider_key(root, &p.key_env)?.map(Zeroizing::new)
    {
        return Ok(BTreeMap::from([(
            accounts::fingerprint(token, &key),
            "key".to_owned(),
        )]));
    }
    Ok(Default::default())
}

impl Entry {
    // A slow quota read must not allow a rotated secret or a replaced grant
    // to reserve against the new policy. Include only referenced groups.
    pub(super) fn policy(&self, root: &Path) -> Result<([u8; 32], Groups)> {
        let mut groups = if self.accounts.values().any(|v| v == "group") {
            read_raw(root)?
        } else {
            Groups::new()
        };
        groups.retain(|name, _| {
            self.accounts.contains_key(&format!("@{name}"))
                || self.accounts.contains_key(&format!("!@{name}"))
        });
        let mut hash = Sha256::new().chain_update(&self.digest);
        hash.update([
            self.read_only as u8,
            self.issues as u8,
            self.chat_only as u8,
            self.quotas as u8,
            self.memory as u8,
            self.redact as u8,
            self.service_tier as u8,
            self.routing.builtin().map_or(u8::MAX, |mode| mode as u8),
            self.admin as u8,
        ]);
        if let Some(id) = self.routing.plugin() {
            hash.update((id.len() as u64).to_le_bytes());
            hash.update(id);
        }
        // Request capacity is checked live with the budget reservation. A
        // resize must not invalidate queued work or change session affinity.
        hash.update(self.max_sessions.unwrap_or_default().to_le_bytes());
        hash.update(self.expires.unwrap_or_default().to_le_bytes());
        hash.update(self.issuer.as_deref().unwrap_or_default());
        hash.update(nextjson::to_vec(&self.models).map_err(anyhow::Error::msg)?);
        if !self.aliases.is_empty() {
            hash.update(nextjson::to_vec(&self.aliases).map_err(anyhow::Error::msg)?);
        }
        hash.update(nextjson::to_vec(&self.mcp).map_err(anyhow::Error::msg)?);
        hash.update(nextjson::to_vec(&self.accounts).map_err(anyhow::Error::msg)?);
        hash.update(nextjson::to_vec(&groups).map_err(anyhow::Error::msg)?);
        Ok((hash.finalize().into(), groups))
    }
}

impl Access {
    pub(super) fn resolve_accounts(
        &mut self,
        root: &Path,
        cfg: &config::Config,
        token: &str,
        entry: &mut Entry,
    ) -> Result<()> {
        let (policy, mut groups) = entry.policy(root)?;
        self.policy = policy;
        // Compare the original policy on disk when checking revocation. Resolve
        // aliases only after that comparison has a stable input.
        entry.resolve_names(cfg)?;
        if !cfg.former_providers.is_empty() {
            for members in groups.values_mut() {
                super::names::pins(cfg, members)?;
            }
        }
        // Apply the same restriction when authorizing aliases, child keys
        // and requests, including keys without explicit account filters.
        for (index, p) in cfg.providers.iter().enumerate() {
            if p.account_only()
                || p.codex_subscription
                || p.web_site == Some(crate::webchat::Site::ChatGPT)
            {
                self.owner_only.insert(index);
            }
        }
        if entry.accounts.is_empty() {
            return Ok(());
        }
        let mut included = BTreeMap::<&str, BTreeSet<(&str, &str)>>::new();
        let mut excluded = BTreeMap::<&str, BTreeSet<&str>>::new();
        let mut expand = |pin, binding, negative: bool| -> Result<()> {
            let pin: &str = pin;
            let (provider, id) = pin.split_once('/').context("invalid account pin")?;
            if negative || id.starts_with('!') {
                excluded
                    .entry(provider)
                    .or_default()
                    .insert(id.strip_prefix('!').unwrap_or(id));
            } else {
                included.entry(provider).or_default().insert((id, binding));
            }
            Ok(())
        };
        for (pin, binding) in &entry.accounts {
            if binding == "group" {
                let name = pin
                    .trim_start_matches('!')
                    .strip_prefix('@')
                    .context("invalid group reference")?;
                for (id, binding) in groups.get(name).context("unknown account group")? {
                    expand(id.as_str(), binding.as_str(), pin.starts_with('!'))?;
                }
            } else {
                expand(pin.as_str(), binding.as_str(), false)?;
            }
        }
        let mut resolved = BTreeMap::new();
        self.only_selected = !included.is_empty();
        for (index, p) in cfg.providers.iter().enumerate() {
            let positives = included.get(p.id.as_str());
            let negatives = excluded.get(p.id.as_str());
            let explicit = entry.models.iter().any(|m| {
                m.split_once('/')
                    .is_some_and(|(provider, _)| provider == p.id)
            });
            if explicit && positives.is_none() {
                self.additional.insert(index);
            }
            if positives.is_none() && negatives.is_none() {
                continue;
            }
            let mut valid = current(root, token, p).unwrap_or_default();
            valid.retain(|id, rev| {
                positives.is_none_or(|v| v.contains(&(id.as_str(), rev.as_str())))
                    && negatives.is_none_or(|v| !v.contains(id.as_str()))
            });
            if positives.is_some()
                && !explicit
                && entry.models.iter().any(|m| !m.starts_with("group/"))
            {
                self.account_models.insert(index);
            }
            if positives.is_some() || explicit || !self.only_selected {
                resolved.insert(index, valid);
            }
        }
        self.accounts = Some(resolved);
        Ok(())
    }
}
