use super::{ModelCatalog, discover_account, discover_with_key};
use crate::{
    config::{self, AccountSubscription, Config, Provider},
    gateway::Gateway,
    webchat::{Browsers, Site},
};
use anyhow::{Context, Result, bail, ensure};
use nextjson::{NsonDeserialize, NsonSerialize};
use regex::{Regex, RegexBuilder};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::time::Instant;

const MIN_INTERVAL: Duration = Duration::from_secs(600);
const RETRY_INTERVAL: Duration = Duration::from_secs(900);
const FETCH_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq, NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
pub struct ModelDirectory {
    fetched_at: u64,
    // Distinguish a freshly queried directory from metadata copied through a
    // source edit, even if the contents and second of discovery are identical.
    #[njson(skip_serializing_if = "Option::is_none")]
    revision: Option<u64>,
    available: BTreeSet<String>,
    #[njson(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) delisted: BTreeSet<String>,
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) service_tiers: BTreeMap<String, Vec<super::ServiceTier>>,
    // A renamed family's local ID must survive a temporary split without
    // treating an unrelated renamed standalone model as a family.
    #[njson(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) former_families: BTreeSet<String>,
}

impl ModelDirectory {
    fn next_revision(provider: &Provider) -> Option<u64> {
        provider
            .model_directory
            .as_ref()
            .map(|d| d.revision.unwrap_or_default().wrapping_add(1))
    }

    pub(crate) fn rename(&mut self, from: &str, to: &str) {
        for ids in [
            &mut self.available,
            &mut self.delisted,
            &mut self.former_families,
        ] {
            if ids.remove(from) {
                ids.insert(to.to_owned());
            }
        }
        if let Some(tiers) = self.service_tiers.remove(from) {
            self.service_tiers.insert(to.to_owned(), tiers);
        }
    }

    pub(crate) fn knows(&self, id: &str) -> bool {
        self.available.contains(id) || self.delisted.contains(id)
    }
}

#[derive(NsonSerialize)]
pub struct RefreshedModels {
    pub models: Vec<String>,
    pub added: Vec<String>,
    pub delisted: Vec<String>,
}

fn interval(raw: &str, remote: bool) -> Result<Option<Duration>> {
    let raw = raw.trim().to_ascii_lowercase();
    match raw.as_str() {
        "" => return Ok(remote.then_some(MIN_INTERVAL)),
        "off" | "never" | "no" | "none" | "0" | "-" => return Ok(None),
        _ => {}
    }
    let read = || -> Option<Duration> {
        let mut text = raw.as_str();
        let mut seconds = 0.0;
        while !text.is_empty() {
            let unit = text.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
            let number: f64 = text[..unit].parse().ok()?;
            let (suffix, scale) = [
                ("ms", 0.001),
                ("us", 0.000_001),
                ("µs", 0.000_001),
                ("μs", 0.000_001),
                ("ns", 0.000_000_001),
                ("s", 1.0),
                ("m", 60.0),
                ("h", 3600.0),
                ("d", 86400.0),
            ]
            .into_iter()
            .find(|(suffix, _)| text[unit..].starts_with(suffix))?;
            seconds += number * scale;
            text = &text[unit + suffix.len()..];
        }
        Duration::try_from_secs_f64(seconds).ok()
    };
    let duration = read().context("use a refresh interval such as 10m, 6h, 1d or off")?;
    ensure!(
        duration >= MIN_INTERVAL,
        "a model directory can refresh at most every 10 minutes"
    );
    Ok(Some(duration))
}

fn patterns(rules: &[String]) -> Result<Vec<Regex>> {
    rules
        .iter()
        .map(|rule| {
            let (expression, insensitive) = if let Some(re) = rule.strip_prefix("re:") {
                ensure!(!re.is_empty(), "empty automatic model regular expression");
                (re.to_owned(), false)
            } else {
                ensure!(rule.contains('*'), "automatic model rule must use * or re:");
                (
                    rule.split('*')
                        .map(regex::escape)
                        .collect::<Vec<_>>()
                        .join(".*"),
                    true,
                )
            };
            RegexBuilder::new(&format!(r"\A(?:{expression})\z"))
                .case_insensitive(insensitive)
                .size_limit(256 * 1024)
                .build()
                .context("invalid automatic model rule")
        })
        .collect()
}

fn owns_directory(provider: &Provider) -> bool {
    provider.subscription().is_some()
        || provider.subscription_plugin.is_some()
        || provider.web_site == Some(Site::Perplexity)
        || (provider.web_site.is_none()
            && super::fixed_models(&provider.endpoints).is_none()
            && (provider.endpoints.vertex.is_some()
                || [
                    &provider.endpoints.chat,
                    &provider.endpoints.responses,
                    &provider.endpoints.anthropic,
                    &provider.endpoints.gemini,
                ]
                .into_iter()
                .any(|endpoint| !endpoint.is_empty())))
}

pub(crate) fn validate_refresh(provider: &Provider) -> Result<()> {
    if provider.refresh_every.is_empty()
        && provider.auto_include.is_empty()
        && !provider.remote_gateway
        && provider.model_directory.is_none()
    {
        return Ok(());
    }
    ensure!(
        owns_directory(provider),
        "this provider does not manage a model directory"
    );
    if provider.web_site.is_some() {
        ensure!(
            provider.refresh_every.is_empty()
                && provider.auto_include.is_empty()
                && !provider.remote_gateway,
            "browser model directories refresh on sign-in or on demand"
        );
    }
    interval(&provider.refresh_every, provider.remote_gateway)?;
    patterns(&provider.auto_include)?;
    if let Some(list) = &provider.model_directory {
        let history_only = list.fetched_at == 0
            && !list.former_families.is_empty()
            && list.delisted.is_empty()
            && list.service_tiers.is_empty();
        // A previously folded family can have its original name back while
        // split. Its former local name still points to it until rediscovery.
        let mut unmapped: BTreeSet<_> = list
            .former_families
            .iter()
            .filter(|id| !provider.model_ids.contains_key(*id))
            .collect();
        if !unmapped.is_empty() {
            for target in provider.former_models.values() {
                unmapped.remove(target);
            }
        }
        ensure!(
            (!list.available.is_empty() || provider.subscription_plugin.is_some() || history_only)
                && unmapped.is_empty()
                && list
                    .former_families
                    .iter()
                    .all(|id| config::valid_model_id(id)
                        && !provider.model_variants.contains_key(id))
                && list.available.iter().all(|id| config::valid_model_id(id)),
            "invalid cached model directory"
        );
        ensure!(
            list.delisted.is_disjoint(&list.available)
                && list.delisted.iter().all(|id| config::valid_model_id(id)),
            "invalid delisted models"
        );
    }
    Ok(())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn same_directory(a: &config::Endpoints, b: &config::Endpoints) -> bool {
    // A learned authentication header is an outcome of discovery. With an
    // explicit conversational directory, decision endpoints are unrelated.
    a.chat == b.chat
        && a.responses == b.responses
        && a.anthropic == b.anthropic
        && a.gemini == b.gemini
        && a.vertex == b.vertex
        && a.models_url == b.models_url
        && (a.decisions == b.decisions && a.systemone == b.systemone
            || !a.models_url.is_empty()
                && [&a.chat, &a.responses, &a.anthropic, &a.gemini]
                    .iter()
                    .any(|base| !base.is_empty()))
}

fn same_source(a: &Provider, b: &Provider) -> bool {
    a.key_env == b.key_env
        && a.remote_gateway == b.remote_gateway
        && a.web_site == b.web_site
        && a.subscription() == b.subscription()
        && a.subscription_plugin == b.subscription_plugin
        && same_directory(&a.endpoints, &b.endpoints)
}

fn take_matching(
    provider: &mut Provider,
    rules: &[Regex],
    ids: impl IntoIterator<Item = String>,
) -> Vec<String> {
    let mut selected: BTreeSet<_> = provider.models.iter().cloned().collect();
    let taken: Vec<_> = ids
        .into_iter()
        .filter(|id| rules.iter().any(|rule| rule.is_match(id)) && selected.insert(id.clone()))
        .collect();
    provider.models.splice(..0, taken.iter().cloned());
    taken
}

pub(super) fn apply_catalog(
    provider: &mut Provider,
    mut fetched: ModelCatalog,
) -> Result<RefreshedModels> {
    ensure!(
        !fetched.partial,
        "part of the upstream model directory was unavailable"
    );
    fetched.models.retain(|id| config::valid_model_id(id));
    let available: BTreeSet<_> = fetched.available();
    ensure!(
        !available.is_empty() || provider.subscription_plugin.is_some(),
        "upstream returned no valid model IDs"
    );
    let former_families = fetched.former_families(provider);
    let revision = ModelDirectory::next_revision(provider);
    let (mut before, mut delisted) = provider
        .model_directory
        .take()
        .map(|list| (list.available, list.delisted))
        .unwrap_or_default();
    for (model, family) in &provider.model_variants {
        before.insert(model.clone());
        before.extend(family.ids.iter().cloned());
    }
    let rules = patterns(&provider.auto_include)?;
    // When a family splits, the caller may still name any surviving member
    // directly. Do not promote members of an unselected directory entry.
    if !provider.model_variants.is_empty() {
        let mut active: BTreeSet<_> = provider.variant_ids().collect();
        for model in &provider.models {
            active.remove(model);
        }
        let survivors: Vec<_> = fetched
            .models
            .iter()
            .filter(|m| active.contains(m))
            .cloned()
            .collect();
        provider.models.extend(survivors);
    }
    let added = take_matching(
        provider,
        &rules,
        fetched
            .models
            .iter()
            .filter(|id| !before.contains(*id))
            .cloned(),
    );
    delisted.retain(|id| !available.contains(id) && provider.models.contains(id));
    let removed: Vec<String> = provider
        .models
        .iter()
        .filter(|id| {
            before.contains(*id) && !available.contains(*id) && delisted.insert((*id).clone())
        })
        .cloned()
        .collect();
    provider.catalog_specs = fetched.catalog_specs;
    provider
        .catalog_specs
        .retain(|id, _| available.contains(id));
    provider
        .free_models
        .retain(|id| !before.contains(id) && !available.contains(id));
    provider.free_models.extend(
        fetched
            .free_models
            .into_iter()
            .filter(|id| available.contains(id)),
    );
    provider
        .model_protocols
        .retain(|id, _| !before.contains(id));
    provider.model_protocols.extend(
        fetched
            .model_protocols
            .into_iter()
            .filter(|(id, _)| available.contains(id)),
    );
    provider
        .model_reasoning_levels
        .retain(|id, _| !before.contains(id));
    provider.model_reasoning_levels.extend(
        fetched
            .model_reasoning_levels
            .into_iter()
            .filter(|(id, _)| available.contains(id)),
    );
    provider.model_variants = fetched.model_variants;
    if let Some(mode) = fetched.learned_auth {
        provider.endpoints.auth_header = mode;
    }
    provider.model_directory = Some(ModelDirectory {
        fetched_at: now(),
        revision,
        service_tiers: fetched
            .model_service_tiers
            .into_iter()
            .filter(|(id, tiers)| {
                available.contains(id)
                    && (!tiers.is_empty() || provider.model_variants.contains_key(id))
            })
            .collect(),
        available,
        delisted,
        former_families,
    });
    Ok(RefreshedModels {
        models: fetched.models,
        added,
        delisted: removed,
    })
}

impl ModelCatalog {
    /// Preview a full directory for the provider editor. Reuse the refresh
    /// rules for delisting, renamed families and tier intersections without
    /// writing settings or changing the user's current selection.
    pub fn preview(
        self,
        provider: &mut Provider,
        endpoints: config::Endpoints,
        remote: bool,
        key_env: &str,
        replacing_key: bool,
    ) -> Result<Vec<String>> {
        ensure!(
            !self.partial,
            "part of the upstream model directory was unavailable"
        );
        let changed = replacing_key
            || provider.key_env != key_env
            || provider.remote_gateway != remote
            || !same_directory(&provider.endpoints, &endpoints);
        let old_endpoints = std::mem::replace(&mut provider.endpoints, endpoints);
        let old_remote = std::mem::replace(&mut provider.remote_gateway, remote);
        // Folding needs the previous family's identity even when the key or
        // endpoint changes. Clear the old availability only after mapping IDs.
        let fetched = self.listed_as(provider);
        if !fetched.models.iter().any(|id| config::valid_model_id(id)) {
            provider.endpoints = old_endpoints;
            provider.remote_gateway = old_remote;
            bail!("upstream returned no valid model IDs");
        }
        let revision = ModelDirectory::next_revision(provider);
        let history = changed.then(|| fetched.former_families(provider));
        if changed {
            clear_directory(provider);
        }
        let report = apply_catalog(provider, fetched)?;
        if !owns_directory(provider) {
            provider.model_directory = None;
        } else if let Some(history) = history
            && let Some(directory) = &mut provider.model_directory
        {
            directory.revision = revision;
            directory.former_families = history;
        }
        Ok(report.models)
    }

    fn former_families(&self, provider: &Provider) -> BTreeSet<String> {
        provider
            .model_directory
            .iter()
            .flat_map(|d| &d.former_families)
            .chain(provider.model_variants.keys())
            .filter(|id| {
                provider.model_ids.contains_key(*id) && !self.model_variants.contains_key(*id)
            })
            .cloned()
            .collect()
    }

    fn available(&self) -> BTreeSet<String> {
        self.models
            .iter()
            .chain(self.model_variants.values().flat_map(|v| &v.ids))
            .cloned()
            .collect()
    }

    /// An explicit sync replaces the selection. Never remove local settings
    /// on the strength of one successful page from a partial directory.
    pub fn sync_selection(self, provider: &mut Provider) -> Result<Vec<String>> {
        ensure!(
            !self.partial,
            "part of the upstream model directory was unavailable"
        );
        let catalog = self.listed_as(provider);
        ensure!(
            !catalog.models.is_empty()
                && catalog.models.iter().all(|id| config::valid_model_id(id)),
            "empty or invalid model directory"
        );
        provider.models.clone_from(&catalog.models);
        let available = catalog.available();
        let former_families = catalog.former_families(provider);
        provider
            .upstream_names
            .retain(|key, _| key == "*" || available.contains(key));
        provider.model_directory = owns_directory(provider).then(|| ModelDirectory {
            fetched_at: now(),
            revision: ModelDirectory::next_revision(provider),
            former_families,
            available,
            delisted: Default::default(),
            service_tiers: catalog.model_service_tiers,
        });
        provider.free_models = catalog.free_models;
        provider.catalog_specs = catalog.catalog_specs;
        provider.model_protocols = catalog.model_protocols;
        provider.model_reasoning_levels = catalog.model_reasoning_levels;
        provider.model_variants = catalog.model_variants;
        if let Some(mode) = catalog.learned_auth {
            provider.endpoints.auth_header = mode;
        }
        Ok(catalog.models)
    }
}

fn clear_directory(provider: &mut Provider) {
    provider.model_directory = None;
    provider.catalog_specs.clear();
    provider.model_protocols.clear();
    provider.model_reasoning_levels.clear();
    provider.model_variants.clear();
    provider.free_models.clear();
}

pub(crate) fn on_save(previous: &Config, updated: &mut Config) -> Result<()> {
    for provider in &mut updated.providers {
        let Some(old) = previous.providers.iter().find(|p| p.id == provider.id) else {
            continue;
        };
        if !same_source(old, provider)
            && (provider.model_directory.is_none()
                || provider.model_directory == old.model_directory)
        {
            // Metadata copied through a source edit is stale. A fresh preview
            // already carries a replacement directory for the new source.
            if provider.model_directory.is_some() {
                clear_directory(provider);
            } else {
                if provider.catalog_specs == old.catalog_specs {
                    provider.catalog_specs.clear();
                }
                if provider.model_protocols == old.model_protocols {
                    provider.model_protocols.clear();
                }
                if provider.model_variants == old.model_variants {
                    provider.model_variants.clear();
                }
                if provider.model_reasoning_levels == old.model_reasoning_levels {
                    provider.model_reasoning_levels.clear();
                }
                if provider.free_models == old.free_models {
                    provider.free_models.clear();
                }
            }
            // Editors may already have omitted stale metadata. Keep only the
            // provenance of surviving local mappings, never availability,
            // selectors or capabilities from the previous credential.
            if owns_directory(provider) {
                let former_families: BTreeSet<_> = old
                    .model_directory
                    .iter()
                    .flat_map(|d| &d.former_families)
                    .chain(old.model_variants.keys())
                    .filter(|id| {
                        old.model_ids.contains_key(*id)
                            && old.model_ids.get(*id) == provider.model_ids.get(*id)
                            && !provider.model_variants.contains_key(*id)
                    })
                    .cloned()
                    .collect();
                if !former_families.is_empty() {
                    provider.model_directory = Some(ModelDirectory {
                        fetched_at: 0,
                        revision: ModelDirectory::next_revision(old),
                        available: BTreeSet::new(),
                        delisted: BTreeSet::new(),
                        service_tiers: BTreeMap::new(),
                        former_families,
                    });
                }
            }
            continue;
        }
        if provider.auto_include != old.auto_include
            && let Some(list) = &provider.model_directory
        {
            let rules = provider
                .auto_include
                .iter()
                .filter(|rule| !old.auto_include.contains(rule))
                .cloned()
                .collect::<Vec<_>>();
            let members: BTreeSet<_> = provider
                .model_variants
                .values()
                .flat_map(|v| &v.ids)
                .collect();
            let ids = list
                .available
                .iter()
                .filter(|id| !members.contains(id))
                .cloned()
                .collect::<Vec<_>>();
            take_matching(provider, &patterns(&rules)?, ids);
        }
    }
    Ok(())
}

pub async fn refresh_provider(root: &Path, id: &str) -> Result<RefreshedModels> {
    refresh_provider_using(root, id, &Browsers::default()).await
}

pub(crate) async fn refresh_provider_using(
    root: &Path,
    id: &str,
    browsers: &Browsers,
) -> Result<RefreshedModels> {
    let config = config::load(root)?;
    let provider = config
        .providers
        .iter()
        .find(|p| p.id == id)
        .context("provider not found")?;
    refresh(root, provider, browsers).await
}

pub(crate) fn sync_perplexity_models(root: &Path, models: Vec<String>) -> Result<()> {
    let _lock = config::settings_lock(root)?;
    let mut config = config::load(root)?;
    let mut changed = false;
    for provider in &mut config.providers {
        if provider.web_site == Some(Site::Perplexity) {
            apply_web_catalog(provider, models.clone())?;
            changed = true;
        }
    }
    if changed {
        config.refresh_templates()?;
        config.validate()?;
        config::write_settings(root, &config)?;
    }
    Ok(())
}

pub fn sync_subscription_models(
    root: &Path,
    account: AccountSubscription,
    fetched: ModelCatalog,
) -> Result<RefreshedModels> {
    let _lock = config::settings_lock(root)?;
    sync_subscription_models_locked(root, account, fetched)
}

pub(crate) fn sync_subscription_models_locked(
    root: &Path,
    account: AccountSubscription,
    fetched: ModelCatalog,
) -> Result<RefreshedModels> {
    let _authorization = fetched
        .codex_revision
        .map(|r| r.lock_current(root))
        .transpose()?;
    let id = match account {
        AccountSubscription::Codex => "chatgpt-subscription",
        AccountSubscription::Antigravity => "antigravity-subscription",
    };
    let current = config::load(root)?;
    let mut settings = current.clone();
    if !settings
        .providers
        .iter()
        .any(|p| p.subscription() == Some(account))
    {
        ensure!(
            !settings.providers.iter().any(|p| p.id == id),
            "provider ID {id} already in use"
        );
        settings.providers.push(
            nextjson::from_value(nextjson::json!({
                "id":id, "models":[],
                "codex_subscription":account == AccountSubscription::Codex,
                "antigravity_subscription":account == AccountSubscription::Antigravity
            }))
            .map_err(anyhow::Error::msg)?,
        );
    }
    let mut report = None;
    for p in settings
        .providers
        .iter_mut()
        .filter(|p| p.subscription() == Some(account))
    {
        report = Some(apply_account_catalog(p, fetched.clone().listed_as(p))?);
    }
    settings.refresh_templates()?;
    settings.validate()?;
    crate::gateway::keys::before_edit(root, &current, &settings)?;
    config::write_settings(root, &settings)?;
    report.context("subscription provider missing")
}

fn apply_account_catalog(p: &mut Provider, fetched: ModelCatalog) -> Result<RefreshedModels> {
    let mut known: BTreeSet<_> = p.models.iter().cloned().collect();
    let added: Vec<_> = fetched
        .models
        .iter()
        .filter(|id| known.insert((*id).clone()))
        .cloned()
        .collect();
    p.models.extend(added.iter().cloned());
    let mut report = apply_catalog(p, fetched)?;
    report.added = added;
    Ok(report)
}

fn apply_web_catalog(provider: &mut Provider, models: Vec<String>) -> Result<RefreshedModels> {
    apply_account_catalog(
        provider,
        ModelCatalog {
            models,
            ..Default::default()
        },
    )
}

async fn refresh(root: &Path, provider: &Provider, browsers: &Browsers) -> Result<RefreshedModels> {
    let fetched = read_directory(root, provider, browsers).await?;
    let _lock = config::settings_lock(root)?;
    write_directory_locked(root, provider, fetched)
}

pub(crate) async fn read_directory(
    root: &Path,
    provider: &Provider,
    browsers: &Browsers,
) -> Result<ModelCatalog> {
    ensure!(
        owns_directory(provider),
        "this provider does not manage a model directory"
    );
    tokio::time::timeout(FETCH_TIMEOUT, async {
        if let Some(plugin) = &provider.subscription_plugin {
            return crate::subscription_plugins::models(root, plugin).await;
        }
        if let Some(account) = provider.subscription() {
            return discover_account(root, account).await;
        }
        if let Some(site) = provider.web_site {
            return Ok(ModelCatalog {
                models: browsers.account_models(root, site).await?,
                ..Default::default()
            });
        }
        discover_with_key(
            root,
            &provider.endpoints,
            &provider.key_env,
            provider.remote_gateway,
            None,
        )
        .await
    })
    .await
    .context("upstream model directory timed out")?
    .map(|catalog| catalog.listed_as(provider))
}

pub(crate) fn write_directory_locked(
    root: &Path,
    provider: &Provider,
    fetched: ModelCatalog,
) -> Result<RefreshedModels> {
    let _authorization = fetched
        .codex_revision
        .map(|r| r.lock_current(root))
        .transpose()?;
    let mut config = config::load(root)?;
    let retained = if provider.model_variants.is_empty() {
        Vec::new()
    } else {
        // Saved groups and exact overrides may refer to implicit members. Keep
        // those selections subject to normal delisting when a family breaks up.
        let selected: BTreeSet<_> = provider.models.iter().collect();
        let current: BTreeSet<_> = fetched
            .model_variants
            .values()
            .flat_map(|v| &v.ids)
            .collect();
        let pinned: BTreeSet<_> = config
            .groups
            .values()
            .flatten()
            .chain(config.providers.iter().flat_map(|p| &p.fallback))
            .filter_map(|id| id.split_once('/'))
            .filter_map(|(pid, model)| (pid == provider.id).then_some(model))
            .collect();
        provider
            .variant_ids()
            .filter(|m| {
                !selected.contains(m)
                    && !current.contains(m)
                    && (pinned.contains(m.as_str()) || provider.upstream_names.contains_key(*m))
            })
            .cloned()
            .collect()
    };
    let p = config
        .providers
        .iter_mut()
        .find(|p| p.id == provider.id)
        .context("provider removed during catalog refresh")?;
    if nextjson::to_string(p).map_err(anyhow::Error::msg)?
        != nextjson::to_string(provider).map_err(anyhow::Error::msg)?
    {
        bail!("provider changed during catalog refresh");
    }
    p.models.extend(retained);
    let report = if p.subscription_plugin.is_some() {
        let mut fetched = fetched;
        if fetched.partial {
            // A partial selector list cannot determine whether a family split
            // or which labels are shared by all eligible accounts.
            ensure!(
                !p.antigravity_selectors(),
                "incomplete Antigravity account directory"
            );
            let mut models: BTreeSet<_> = fetched.models.into_iter().collect();
            if let Some(previous) = &p.model_directory {
                models.extend(previous.available.iter().cloned());
            }
            fetched.models = models.into_iter().collect();
            fetched.partial = false;
        }
        apply_account_catalog(p, fetched)?
    } else if p.subscription().is_some() || p.web_site.is_some() {
        apply_account_catalog(p, fetched)?
    } else {
        apply_catalog(p, fetched)?
    };
    config.refresh_templates()?;
    config.validate()?;
    config::write_settings(root, &config)?;
    Ok(report)
}

async fn refresh_due(root: &Path, active: &Config, attempted: &mut BTreeMap<String, Instant>) {
    let Ok(cfg) = config::load(root) else {
        return;
    };
    attempted.retain(|id, _| cfg.providers.iter().any(|p| &p.id == id));
    for p in &cfg.providers {
        if cfg.disabled_providers.contains(&p.id)
            || p.web_site.is_some()
            || !active
                .providers
                .iter()
                .any(|old| old.id == p.id && same_source(old, p))
        {
            continue;
        }
        let Ok(Some(every)) = interval(&p.refresh_every, p.remote_gateway) else {
            continue;
        };
        let elapsed = p
            .model_directory
            .as_ref()
            .map(|list| now().saturating_sub(list.fetched_at));
        if elapsed.is_some_and(|seconds| Duration::from_secs(seconds) < every)
            || attempted
                .get(&p.id)
                .is_some_and(|last| last.elapsed() < every.min(RETRY_INTERVAL))
        {
            continue;
        }
        attempted.insert(p.id.clone(), Instant::now());
        if let Err(error) = refresh(root, p, &Browsers::default()).await {
            eprintln!("Could not refresh models for {}: {error:#}", p.id);
        }
    }
}

pub(crate) fn publish_catalog(root: &Path, app: &Gateway) -> Result<()> {
    app.update_catalog(|active| {
        let mut updated = config::load(root)?;
        updated.listen = active.listen;
        updated.share_lan = active.share_lan;
        updated.allowed_ips.clone_from(&active.allowed_ips);
        updated.peer_listen.clone_from(&active.peer_listen);
        updated.allowed_peers.clone_from(&active.allowed_peers);
        updated.cors_origins.clone_from(&active.cors_origins);
        updated.redact_requests = active.redact_requests;
        updated.restore_redactions = active.restore_redactions;
        updated.usage_history = active.usage_history;
        updated.otel_enabled = active.otel_enabled;
        updated.otel_metrics = active.otel_metrics;
        updated.otel_endpoint.clone_from(&active.otel_endpoint);
        Ok((updated.to_json()? != active.to_json()?).then_some(updated))
    })
}

pub(crate) async fn maintain(root: &Path, app: Arc<Gateway>) {
    tokio::join!(
        async {
            let mut ticks = tokio::time::interval(Duration::from_secs(5));
            ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticks.tick().await;
                let plugins = app.routing_plugins.clone();
                let path = root.to_owned();
                let _ = tokio::task::spawn_blocking(move || plugins.reload(&path)).await;
                if let Err(error) = publish_catalog(root, &app) {
                    eprintln!("Could not update the gateway model directory: {error:#}");
                }
            }
        },
        async {
            let mut attempted = BTreeMap::new();
            let mut ticks = tokio::time::interval_at(
                Instant::now() + Duration::from_secs(30),
                Duration::from_secs(60),
            );
            ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticks.tick().await;
                refresh_due(root, &app.source_configuration(), &mut attempted).await;
            }
        }
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{gateway, service};
    use courierust::courierust_http::StatusCode;
    use crabforge_test_support::{
        Client,
        server::{Incoming, Router, get, post, serve},
    };
    use nextjson::{Value, json};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::{net::TcpListener, sync::Notify};

    #[test]
    fn relay_editor_preview_replaces_directory_and_rejects_partial_results() -> Result<()> {
        let mut cfg = Config::parse(
            r#"{"providers":[{"id":"r","models":["v4","manual"],"endpoints":{"chat":"https://relay.example/v1"},"contexts":{"manual":8192}}]}"#,
        )?;
        let p = &mut cfg.providers[0];
        let source = p.endpoints.clone();
        let mut raw = ModelCatalog {
            models: vec!["v4-low".into(), "v4-high".into()],
            ..Default::default()
        };
        for id in &raw.models {
            raw.model_service_tiers.insert(
                id.clone(),
                vec![super::super::ServiceTier {
                    id: "priority".into(),
                    name: "Fast".into(),
                    description: String::new(),
                }],
            );
        }
        assert_eq!(
            raw.clone().preview(p, source.clone(), false, "", false)?,
            ["v4"]
        );
        assert_eq!(
            p.model_directory.as_ref().unwrap().service_tiers["v4"][0].id,
            "priority"
        );
        let mut next = cfg.clone();
        let p = &mut next.providers[0];
        raw.model_service_tiers.remove("v4-low");
        raw.preview(p, source.clone(), false, "", false)?;
        assert!(p.model_directory.as_ref().unwrap().service_tiers["v4"].is_empty());
        let sparse = ModelCatalog {
            models: vec!["v4-low".into()],
            ..Default::default()
        };
        sparse.preview(p, source.clone(), false, "", false)?;
        assert!(p.delisted("v4") && !p.delisted("manual"));
        assert_eq!(p.models, ["v4", "manual", "v4-low"]);
        let mut updated = cfg.clone();
        updated.providers[0].endpoints.chat = "https://new.example/v1".into();
        on_save(&cfg, &mut updated)?;
        let p = &updated.providers[0];
        assert!(p.model_directory.is_none() && p.model_variants.is_empty());
        assert_eq!(p.contexts["manual"], 8192);
        let bad = ModelCatalog {
            partial: true,
            models: vec!["m".into()],
            ..Default::default()
        };
        assert!(
            bad.preview(&mut cfg.providers[0], source, false, "", false)
                .is_err()
        );
        cfg.validate()
    }

    #[test]
    fn editor_preserves_learned_auth_and_rejects_new_incompatible_overrides() -> Result<()> {
        let mut cfg = Config::parse(
            r#"{"providers":[{"id":"r","models":["v4"],
            "endpoints":{"chat":"https://relay.example/v1","anthropic":"https://relay.example"},
            "model_apis":{"v4":"chat"},"fast_offered":["v4"]}]}"#,
        )?;
        let p = &mut cfg.providers[0];
        let fetched = ModelCatalog {
            models: vec!["v4-low".into(), "v4-high".into()],
            learned_auth: Some(config::AuthHeader::ApiKey),
            ..Default::default()
        };
        fetched.preview(p, p.endpoints.clone(), false, "", false)?;
        let mut edit = cfg.clone();
        edit.providers[0].endpoints.auth_header = config::AuthHeader::Bearer;
        assert_eq!(
            cfg.providers[0].endpoints.auth_header,
            config::AuthHeader::ApiKey
        );
        on_save(&cfg, &mut edit)?;
        assert_eq!(
            edit.providers[0].model_directory,
            cfg.providers[0].model_directory
        );
        assert_eq!(edit.providers[0].sent_id("v4", Some("high")), "v4-high");
        edit.providers[0].endpoints.chat.clear();
        let copy = cfg.parse_edit(&edit.to_json()?)?;
        assert!(
            copy.providers[0].model_apis.is_empty() && copy.providers[0].fast_offered.is_empty()
        );
        edit.providers[0]
            .model_apis
            .insert("v4".into(), config::ModelApi::Responses);
        assert!(cfg.parse_edit(&edit.to_json()?).is_err());
        edit.providers[0].model_apis.clear();
        edit.providers[0].fast_offered.insert("another".into());
        assert!(cfg.parse_edit(&edit.to_json()?).is_err());
        Ok(())
    }

    #[test]
    fn relay_editor_rediscovery_survives_key_rotation_and_protocol_changes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let mut initial = Config::parse(
            r#"{"providers":[{"id":"r","models":["v4"],
            "endpoints":{"chat":"https://relay.example/v1","responses":"https://relay.example/v1"},
            "fast_offered":["v4"],"model_apis":{"v4":"responses"}}]}"#,
        )?;
        let raw = || ModelCatalog {
            models: vec!["v4-low".into(), "v4-high".into()],
            ..Default::default()
        };
        let source = initial.providers[0].endpoints.clone();
        raw().preview(&mut initial.providers[0], source.clone(), false, "", false)?;
        let initial = initial.renamed_model_id("r/v4", Some("daily"))?;
        config::save(root, &config::snapshot(root)?, &initial.to_json()?)?;
        let mut fresh = config::load(root)?;
        let p = &mut fresh.providers[0];
        let last = p.model_directory.as_ref().unwrap().fetched_at;
        assert_eq!(raw().preview(p, source, false, "", true)?, ["daily"]);
        p.model_directory.as_mut().unwrap().fetched_at = last;
        config::save_with_provider_key(
            root,
            &config::snapshot(root)?,
            &fresh.to_json()?,
            "r",
            "replacement",
        )?;
        let mut saved = config::load(root)?;
        let p = &mut saved.providers[0];
        assert!(p.model_directory.is_some());
        assert_eq!(p.sent_id("daily", Some("high")), "v4-high");
        assert!(p.fast_offered.contains("daily") && p.model_apis.contains_key("daily"));
        let snapshot = config::snapshot(root)?;
        config::save_with_provider_key(root, &snapshot, &saved.to_json()?, "r", "next")?;
        let mut saved = config::load(root)?;
        let p = &mut saved.providers[0];
        let history = p.model_directory.as_ref().unwrap();
        assert!(
            history.available.is_empty()
                && history.service_tiers.is_empty()
                && p.model_variants.is_empty()
        );
        assert!(history.former_families.contains("daily"));
        let restored = saved.renamed_model_id("r/daily", None)?;
        let mut again = restored.renamed_model_id("r/v4", Some("again"))?;
        let p = &mut again.providers[0];
        apply_catalog(p, raw().listed_as(p))?;
        assert_eq!(p.sent_id("again", Some("low")), "v4-low");
        let history = p.model_directory.as_mut().unwrap();
        history.former_families.insert("again".into());
        assert!(validate_refresh(p).is_err());
        let mut orphan = saved.clone();
        let p = &mut orphan.providers[0];
        p.model_directory
            .as_mut()
            .unwrap()
            .former_families
            .insert("unrelated".into());
        assert!(validate_refresh(p).is_err());
        let mut editor = saved.clone();
        let p = &mut editor.providers[0];
        p.model_directory = None;
        p.key_env = "CRABFORGE_DIFFERENT_KEY".into();
        on_save(&saved, &mut editor)?;
        let p = &mut editor.providers[0];
        assert_eq!(
            raw().preview(
                p,
                p.endpoints.clone(),
                false,
                "CRABFORGE_DIFFERENT_KEY",
                false
            )?,
            ["daily"]
        );
        assert_eq!(p.sent_id("daily", Some("low")), "v4-low");
        let p = &mut saved.providers[0];
        p.endpoints.responses.clear();
        config::save(root, &config::snapshot(root)?, &saved.to_json()?)?;
        let mut saved = config::load(root)?;
        let p = &mut saved.providers[0];
        assert!(p.model_apis.is_empty() && p.fast_offered.contains("daily"));
        p.endpoints.anthropic = std::mem::take(&mut p.endpoints.chat);
        config::save(root, &config::snapshot(root)?, &saved.to_json()?)?;
        assert!(config::load(root)?.providers[0].fast_offered.is_empty());
        Ok(())
    }

    #[test]
    fn renamed_relay_families_survive_splits_and_exclude_members_from_patterns() -> Result<()> {
        let mut cfg = Config::parse(
            r#"{"providers":[{"id":"r","models":["v4"],"endpoints":{"chat":"https://relay.example/v1"}}],"groups":{"all":[]},"group_match":{"all":["r/*"]}}"#,
        )?;
        let directory = |models: &[&str]| ModelCatalog {
            models: models.iter().map(|id| id.to_string()).collect(),
            ..Default::default()
        };
        let folded = || directory(&["v4-low", "v4-high", "v5-low", "v5-high"]);
        let p = &mut cfg.providers[0];
        apply_catalog(p, folded().listed_as(p))?;
        let mut cfg = cfg.renamed_model_id("r/v4", Some("daily"))?;
        let p = &mut cfg.providers[0];
        let split = directory(&["v4-low", "v5-low"]).listed_as(p);
        assert_eq!(apply_catalog(p, split)?.delisted, ["daily"]);
        assert_eq!(p.models, ["daily", "v4-low"]);
        assert!(p.delisted("daily") && !p.delisted("v4-low"));
        let mut cfg = Config::parse(&cfg.to_json()?)?;
        let p = &mut cfg.providers[0];
        apply_catalog(p, folded().listed_as(p))?;
        assert!(!p.delisted("daily"));
        assert_eq!(p.sent_id("daily", Some("high")), "v4-high");
        assert_eq!(p.sent_id("v4-low", Some("high")), "v4-low");
        assert_eq!(cfg.resolved_groups().members["all"], ["r/daily"]);
        cfg.validate()
    }

    #[tokio::test]
    async fn account_tiers_follow_the_live_model_directory() -> Result<()> {
        let root = tempfile::tempdir()?;
        std::fs::write(
            root.path().join("settings.json"),
            r#"{"listen":"127.0.0.1:0"}"#,
        )?;
        let catalog = ModelCatalog {
            models: vec!["alpha".into(), "beta".into()],
            model_service_tiers: BTreeMap::from([(
                "alpha".into(),
                vec![super::super::ServiceTier {
                    id: "ultrafast".into(),
                    name: "Ultrafast".into(),
                    description: String::new(),
                }],
            )]),
            ..Default::default()
        };
        sync_subscription_models(root.path(), AccountSubscription::Codex, catalog)?;
        let service = service::Service::start(root.path()).await?;
        let client = Client::default();
        let key = config::token(root.path())?;
        let get = || async {
            let response = client
                .get(format!("http://{}/v1/models", service.addr))
                .bearer_auth(&key)
                .send()
                .await?;
            assert_eq!(response.status(), StatusCode::OK);
            nextjson::from_str::<Value>(&response.text().await?).map_err(anyhow::Error::msg)
        };
        let first = get().await?;
        let rows = first["data"].as_array().unwrap();
        assert_eq!(rows[0]["id"].as_str(), Some("alpha"));
        assert_eq!(
            rows[0]["service_tiers"][0]["id"].as_str(),
            Some("ultrafast")
        );
        assert!(rows[1].get("service_tiers").is_none());
        sync_subscription_models(
            root.path(),
            AccountSubscription::Codex,
            ModelCatalog {
                models: vec!["alpha".into(), "beta".into()],
                ..Default::default()
            },
        )?;
        service.reload_model_catalog()?;
        assert!(get().await?["data"][0].get("service_tiers").is_none());
        service.stop().await;
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn disconnected_plugin_delists_models_in_the_running_gateway() -> Result<()> {
        let root = tempfile::tempdir()?;
        let mut cfg = Config::parse(
            r#"{"providers":[{"id":"plugin","subscription_plugin":"plugin","models":[]}]}"#,
        )?;
        apply_account_catalog(
            &mut cfg.providers[0],
            ModelCatalog {
                models: vec!["demo".to_owned()],
                ..Default::default()
            },
        )?;
        config::write_settings(root.path(), &cfg)?;
        let app = gateway::router(
            cfg.clone(),
            "fixture-key".into(),
            Default::default(),
            root.path(),
        )?;
        let path = root.path().to_owned();
        let running = app.clone();
        let maintenance = tokio::spawn(async move { maintain(&path, running).await });
        tokio::task::yield_now().await;

        let report = apply_account_catalog(&mut cfg.providers[0], ModelCatalog::default())?;
        assert_eq!(report.delisted, ["demo"]);
        cfg.validate()?;
        config::write_settings(root.path(), &cfg)?;
        assert!(
            app.source_configuration().providers[0]
                .model_directory
                .as_ref()
                .unwrap()
                .available
                .contains("demo")
        );

        tokio::time::sleep(Duration::from_secs(6)).await;
        let active = app.source_configuration();
        let directory = active.providers[0].model_directory.as_ref().unwrap();
        assert!(directory.available.is_empty());
        assert!(directory.delisted.contains("demo"));
        maintenance.abort();
        Ok(())
    }

    #[tokio::test]
    async fn live_provider_save_routes_with_credentials_and_preserves_renamed_references()
    -> Result<()> {
        let upstream = TcpListener::bind("127.0.0.1:0").await?;
        let origin = format!("http://{}/v1", upstream.local_addr()?);
        let fixture = Router::new()
            .route(
                "/account/models",
                get(|Incoming { headers, .. }| async move {
                    if headers
                        .get("authorization")
                        .is_some_and(|value| value.as_bytes() == b"Bearer fixture-upstream")
                    {
                        (
                            StatusCode::OK,
                            json!({"data":[{"id":"account-model"}]}).to_string(),
                        )
                    } else {
                        (StatusCode::UNAUTHORIZED, String::new())
                    }
                }),
            )
            .route(
                "/v1/chat/completions",
                post(|Incoming { headers, body, .. }| async move {
                    assert_eq!(
                        headers.get("authorization").unwrap().to_str().unwrap(),
                        "Bearer fixture-upstream"
                    );
                    let request: Value = nextjson::from_slice(&body).unwrap();
                    assert_eq!(request["model"], json!("account-model"));
                    json!({"choices":[]}).to_string()
                }),
            );
        let upstream = tokio::spawn(serve(upstream, fixture));
        let root = tempfile::tempdir()?;
        let dir = root.path();
        config::save(dir, &config::snapshot(dir)?, r#"{"listen":"127.0.0.1:0"}"#)?;
        let gateway = service::Service::start(dir).await?;
        let client_key = config::token(dir)?;
        let client = Client::default();
        let send = |model: &str| {
            client
                .post(format!(
                    "http://{}/agent/opencode/v1/chat/completions",
                    gateway.addr
                ))
                .bearer_auth(&client_key)
                .header("content-type", "application/json")
                .body(
                    json!({"model":model,"messages":[{"role":"user","content":"hello"}]})
                        .to_string(),
                )
                .send()
        };
        assert_eq!(
            send("new/account-model").await?.status(),
            StatusCode::NOT_FOUND
        );
        let catalog_url = format!("{}/account/models", origin.trim_end_matches("/v1"));
        let updated = json!({"listen":"127.0.0.1:0","providers":[{"id":"new","endpoints":{"chat":origin,"responses":origin,"models_url":catalog_url},"models":["account-model"]}],"groups":{"kept":["new/account-model"]}});
        let endpoints = nextjson::from_value(updated["providers"][0]["endpoints"].clone())
            .map_err(anyhow::Error::msg)?;
        let error = discover_with_key(dir, &endpoints, "", false, Some("invalid-fixture-key"))
            .await
            .err()
            .context("catalog accepted an invalid key")?;
        assert!(error.to_string().contains("401"), "{error:#}");
        config::save_with_provider_key(
            dir,
            &config::snapshot(dir)?,
            &updated.to_string(),
            "new",
            "fixture-upstream",
        )?;
        gateway.reload_model_catalog()?;
        assert_eq!(send("new/account-model").await?.status(), StatusCode::OK);
        assert_eq!(
            refresh_provider(dir, "new").await?.models,
            ["account-model"]
        );
        config::rename_provider(dir, &config::snapshot(dir)?, "new", "renamed")?;
        gateway.reload_model_catalog()?;
        for model in ["new/account-model", "renamed/account-model", "group/kept"] {
            assert_eq!(send(model).await?.status(), StatusCode::OK, "{model}");
        }
        gateway.stop().await;
        upstream.abort();
        Ok(())
    }

    #[tokio::test]
    async fn perplexity_entitlements_update_open_code_catalog() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path();
        let timed = Config::parse(
            r#"{"providers":[{"id":"perplexity-web","web_site":"perplexity","models":["perplexity-web"],"refresh_every":"10m"}]}"#,
        );
        assert!(timed.err().is_some_and(|error| {
            format!("{error:#}")
                .contains("browser model directories refresh on sign-in or on demand")
        }));
        config::save(
            dir,
            &config::snapshot(dir)?,
            r#"{"listen":"127.0.0.1:0","providers":[{"id":"perplexity-web","web_site":"perplexity","models":["perplexity-web"]}]}"#,
        )?;
        sync_perplexity_models(
            dir,
            vec!["perplexity-web".into(), "previously-configured".into()],
        )?;
        let server = service::Service::start(dir).await?;
        let key = config::token(dir)?;
        let base = format!("http://{}/agent/opencode/models", server.addr);
        let client = Client::default();
        let model = "perplexity-web/gpt-6.2-sol";
        let status = |model: &str| {
            client
                .get(format!("{base}/{model}"))
                .bearer_auth(&key)
                .send()
        };
        assert_eq!(status(model).await?.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            status("perplexity-web/previously-configured")
                .await?
                .status(),
            StatusCode::OK
        );

        sync_perplexity_models(dir, vec!["perplexity-web".into(), "gpt-6.2-sol".into()])?;
        server.reload_model_catalog()?;
        assert_eq!(status(model).await?.status(), StatusCode::OK);
        assert_eq!(
            status("perplexity-web/previously-configured")
                .await?
                .status(),
            StatusCode::NOT_FOUND
        );

        sync_perplexity_models(dir, vec!["perplexity-web".into()])?;
        server.reload_model_catalog()?;
        assert_eq!(status(model).await?.status(), StatusCode::NOT_FOUND);
        let provider = &config::load(dir)?.providers[0];
        assert!(provider.models.iter().any(|model| model == "gpt-6.2-sol"));
        assert!(
            provider
                .model_directory
                .as_ref()
                .unwrap()
                .delisted
                .contains("gpt-6.2-sol")
        );
        server.stop().await;
        Ok(())
    }

    #[tokio::test]
    async fn scheduled_refresh_publishes_new_models_and_keeps_deselections() -> Result<()> {
        let calls = Arc::new(AtomicUsize::new(0));
        let state = calls.clone();
        let upstream = TcpListener::bind("127.0.0.1:0").await?;
        let origin = format!("http://{}/v1", upstream.local_addr()?);
        let upstream = tokio::spawn(serve(upstream, Router::new().route(
            "/v1/models", get(move |Incoming { headers, .. }| {
                let call = state.fetch_add(1, Ordering::Relaxed);
                async move {
                    assert_eq!(headers.get("x-magpie-drawers").unwrap().to_str().unwrap(), "1");
                    assert_eq!(headers.get("x-magpie-deciders").unwrap().to_str().unwrap(), "1");
                    assert_eq!(headers.get("x-magpie-videomakers").unwrap().to_str().unwrap(), "1");
                    let payload = match call {
                        0 => json!({"data":[{"id":"keep"},{"id":"steady"},{"id":"vendor/old"},{"id":"chat-muted"}]}),
                        1 => json!({"data":[{"id":"keep","rate":0.03,"rateWas":0.29,"free":false,"pricing":{"prompt":"0.00000029","completion":"0.000002","input_cache_read":"0.00000001"},"context_length":8192,"max_context_window":32768,"top_provider":{"max_completion_tokens":4096},"architecture":{"input_modalities":["text","image"],"output_modalities":["text"]}},{"id":"steady"},{"id":"chat-muted"},{"id":"CHAT-new","free":true,"native_endpoints":["/v1/chat/completions"],"reasoning_levels":["low","high"]},{"id":"embed-new"}]}),
                        3 => json!({"data":[{"id":"keep"},{"id":"steady"},{"id":"chat-old","free":true,"context_length":12},{"id":"vendor/old","context_length":8000,"reasoning_levels":["low"],"native_endpoints":["/v1/chat/completions"]},{"id":"chat-muted"},{"id":"CHAT-new"},{"id":"embed-new"}]}),
                        _ => return (StatusCode::SERVICE_UNAVAILABLE, String::new()),
                    };
                    (StatusCode::OK, payload.to_string())
                }
            })
        ).route("/v1/chat/completions", post(|Incoming { body, .. }| async move {
            let request: Value = nextjson::from_slice(&body).expect("chat request");
            json!({"model":request["model"],"choices":[]}).to_string()
        }))));
        let root = tempfile::tempdir()?;
        let dir = root.path();
        let settings = json!({"providers":[{
            "id":"relay","endpoints":{"chat":origin},"models":["keep","steady","chat-old","chat-muted"],
            "remote_gateway":true,"auto_include":["chat-*"],"model_ids":{"chat-old":"vendor/old"}
        }],"groups":{"backup":["relay/chat-old","relay/keep"],"stable":["relay/keep","relay/steady"]},"rotating_groups":["stable"]});
        config::save(dir, &config::snapshot(dir)?, &settings.to_string())?;
        let active = config::load(dir)?;
        let gateway = gateway::router(
            active.clone(),
            "fixture-key".into(),
            Default::default(),
            dir,
        )?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let base = format!("http://{}", listener.local_addr()?);
        let server = tokio::spawn(service::serve_local(listener, gateway.clone()));
        let client = Client::default();
        let next_member = || async {
            let response = client
                .post(format!("{base}/v1/chat/completions"))
                .bearer_auth("fixture-key")
                .header("content-type", "application/json")
                .body(
                    json!({"model":"group/stable","messages":[{"role":"user","content":"hello"}]})
                        .to_string(),
                )
                .send()
                .await?
                .error_for_status()?
                .bytes()
                .await?;
            let response: Value = nextjson::from_slice(&response).map_err(anyhow::Error::msg)?;
            Ok::<_, anyhow::Error>(response["model"].clone())
        };
        assert_eq!(next_member().await?, json!("keep"));
        let mut attempted = BTreeMap::new();
        refresh_due(dir, &active, &mut attempted).await;
        let previous = config::snapshot(dir)?;
        let mut disk = config::load(dir)?;
        disk.providers[0].models.retain(|id| id != "chat-muted");
        config::save(dir, &previous, &disk.to_json()?)?;
        refresh_due(dir, &active, &mut attempted).await;
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        let result = refresh_provider(dir, "relay").await?;
        assert_eq!(result.added, ["CHAT-new"]);
        assert_eq!(result.delisted, ["chat-old"]);
        publish_catalog(dir, &gateway)?;
        assert_eq!(next_member().await?, json!("steady"));
        let catalog = client
            .get(format!("{base}/v1/models"))
            .bearer_auth("fixture-key")
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let catalog: Value = nextjson::from_slice(&catalog).map_err(anyhow::Error::msg)?;
        let keep = catalog["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["id"] == json!("relay/keep"))
            .unwrap();
        assert_eq!(
            keep["pricing"],
            json!({"prompt":"0.00000029","completion":"0.000002","input_cache_read":"0.00000001"})
        );
        assert_eq!(keep["context_window"], json!(8192));
        assert_eq!(keep["rate"].as_f64(), Some(0.03));
        assert_eq!(keep["rateWas"].as_f64(), Some(0.29));
        assert_eq!(keep["free"], json!(false));
        assert_eq!(keep["max_context_window"], json!(32768));
        assert_eq!(keep["max_output_tokens"], json!(4096));
        assert_eq!(keep["modalities"]["input"], json!(["text", "image"]));
        let ids: BTreeSet<_> = catalog["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            BTreeSet::from([
                "CHAT-new",
                "group/backup",
                "group/stable",
                "keep",
                "relay/CHAT-new",
                "relay/keep",
                "relay/steady",
                "steady"
            ])
        );
        let dropped = client
            .get(format!("{base}/v1/models/relay/chat-old"))
            .bearer_auth("fixture-key")
            .send()
            .await?;
        assert_eq!(dropped.status(), StatusCode::NOT_FOUND);
        let saved = config::snapshot(dir)?;
        assert!(refresh_provider(dir, "relay").await.is_err());
        assert_eq!(config::snapshot(dir)?, saved);
        let mut reopened = config::load(dir)?;
        assert!(reopened.providers[0].free_models.contains("CHAT-new"));
        assert_eq!(
            reopened
                .prices(&reopened.providers[0], "keep")
                .unwrap()
                .input,
            0.29
        );
        assert_eq!(
            reopened.providers[0].model_reasoning_levels["CHAT-new"],
            ["low", "high"]
        );
        reopened.providers[0]
            .auto_include
            .push("re:embed-.*".into());
        config::save(dir, &saved, &reopened.to_json()?)?;
        let provider = &config::load(dir)?.providers[0];
        assert!(provider.models.iter().any(|model| model == "embed-new"));
        assert!(!provider.models.iter().any(|model| model == "chat-muted"));
        assert!(refresh_provider(dir, "relay").await?.added.is_empty());
        let restored = &config::load(dir)?.providers[0];
        assert!(!restored.catalog_specs.contains_key("keep"));
        assert_eq!(restored.catalog_specs.len(), 1);
        assert_eq!(restored.token_limits("chat-old").0, Some(8000));
        assert!(!restored.free_models.contains("chat-old"));
        assert_eq!(restored.model_reasoning_levels["chat-old"], ["low"]);
        assert!(restored.model_protocols.contains_key("chat-old"));
        assert!(!restored.models.iter().any(|m| m == "vendor/old"));
        publish_catalog(dir, &gateway)?;
        let restored = client
            .get(format!("{base}/v1/models/relay/chat-old"))
            .bearer_auth("fixture-key")
            .send()
            .await?;
        assert_eq!(restored.status(), StatusCode::OK);
        server.abort();
        upstream.abort();
        Ok(())
    }

    #[tokio::test]
    async fn refresh_rejects_partial_sources_and_concurrent_provider_edits() -> Result<()> {
        let failures = Arc::new(AtomicUsize::new(0));
        let fixture_failures = failures.clone();
        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let fixture_entered = entered.clone();
        let fixture_release = release.clone();
        let upstream = TcpListener::bind("127.0.0.1:0").await?;
        let origin = format!("http://{}", upstream.local_addr()?);
        let server = tokio::spawn(serve(
            upstream,
            Router::new()
                .route(
                    "/v1/models",
                    get(|_| async { json!({"data":[{"id":"listed"}]}).to_string() }),
                )
                .route(
                    "/missing/models",
                    get(move |_| {
                        fixture_failures.fetch_add(1, Ordering::Relaxed);
                        async { StatusCode::SERVICE_UNAVAILABLE }
                    }),
                )
                .route(
                    "/held/models",
                    get(move |_| {
                        let entered = fixture_entered.clone();
                        let release = fixture_release.clone();
                        async move {
                            entered.notify_one();
                            release.notified().await;
                            json!({"data":[{"id":"late"}]}).to_string()
                        }
                    }),
                ),
        ));
        let root = tempfile::tempdir()?;
        let dir = root.path();
        let settings = json!({"providers":[{"id":"test","models":["listed"],"auto_include":["*"],"refresh_every":"6h",
            "endpoints":{"chat":format!("{origin}/v1"),"responses":format!("{origin}/missing")}}]});
        config::save(dir, &config::snapshot(dir)?, &settings.to_string())?;
        let before = config::snapshot(dir)?;
        let error = refresh_provider(dir, "test")
            .await
            .err()
            .context("expected partial refresh to fail")?;
        assert!(
            error
                .to_string()
                .contains("part of the upstream model directory")
        );
        assert_eq!(config::snapshot(dir)?, before);

        let active = config::load(dir)?;
        let mut attempted = BTreeMap::new();
        refresh_due(dir, &active, &mut attempted).await;
        assert_eq!(failures.load(Ordering::Relaxed), 2);
        attempted.insert("test".into(), Instant::now() - Duration::from_secs(14 * 60));
        refresh_due(dir, &active, &mut attempted).await;
        assert_eq!(failures.load(Ordering::Relaxed), 2);
        attempted.insert("test".into(), Instant::now() - Duration::from_secs(15 * 60));
        refresh_due(dir, &active, &mut attempted).await;
        assert_eq!(failures.load(Ordering::Relaxed), 3);
        assert_eq!(config::snapshot(dir)?, before);

        let mut edited = active;
        edited.providers[0].endpoints.models_url = format!("{origin}/held/models");
        config::save(dir, &before, &edited.to_json()?)?;
        let data_dir = dir.to_owned();
        let attempt = tokio::spawn(async move { refresh_provider(&data_dir, "test").await });
        tokio::time::timeout(Duration::from_secs(10), entered.notified()).await?;
        edited.providers[0].models = vec!["saved-while-fetching".into()];
        config::save(dir, &config::snapshot(dir)?, &edited.to_json()?)?;
        let newer = config::snapshot(dir)?;
        release.notify_one();
        let error = attempt
            .await?
            .err()
            .context("expected the concurrent edit to reject refresh")?;
        assert!(
            error
                .to_string()
                .contains("provider changed during catalog refresh")
        );
        assert_eq!(config::snapshot(dir)?, newer);
        server.abort();
        Ok(())
    }
}
