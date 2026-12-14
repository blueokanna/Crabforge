use crate::config::{AccountSubscription, AuthHeader, Endpoints, api_base, api_key_headers};
use crate::upstream::ForwardClient;
use anyhow::{Context, Result, bail, ensure};
use courierust::courierust_http::{HeaderMap, HeaderName, HeaderValue};

use nextjson::NsonDeserialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::Path,
    time::Duration,
};
use url::Url;
mod builtin;
pub use builtin::fixed_models;
mod refresh;
mod specs;
mod variants;
pub use refresh::sync_subscription_models;
pub use refresh::{ModelDirectory, RefreshedModels, refresh_provider};
pub(crate) use refresh::{
    maintain, on_save, publish_catalog, read_directory, refresh_provider_using,
    sync_perplexity_models, sync_subscription_models_locked, validate_refresh,
    write_directory_locked,
};
pub(crate) use specs::TokenRates;
pub use specs::{CreditRate, Modalities, ModelSpec};
pub use variants::EffortVariants;

/// Include the local lists in the catalog shown by both the CLI and Flutter.
pub fn presets() -> Result<String> {
    use nextjson::{Value, json};
    let mut entries: Vec<Value> =
        nextjson::from_str(crate::config::PRESETS).map_err(anyhow::Error::msg)?;
    for entry in &mut entries {
        let entry = entry
            .as_object_mut()
            .context("expected a provider preset object")?;
        let bases = nextjson::from_value(
            entry
                .get("endpoints")
                .context("missing preset endpoints")?
                .clone(),
        )
        .map_err(anyhow::Error::msg)?;
        if entry.get("id").and_then(Value::as_str) == Some("fireworks-nexus") {
            entry.insert("models".into(), json!(["auto"]));
        } else if let Some(ids) = fixed_models(&bases) {
            entry.insert("models".into(), json!(ids));
        }
    }
    nextjson::to_string_pretty(&entries).map_err(anyhow::Error::msg)
}

#[derive(nextjson::NsonDeserialize)]
struct List {
    #[njson(default)]
    data: Vec<Entry>,
    #[njson(default)]
    models: Vec<Entry>,
    #[njson(rename = "nextPageToken")]
    next: Option<String>,
    has_more: Option<bool>,
    last_id: Option<String>,
}
#[derive(nextjson::NsonDeserialize)]
struct Entry {
    id: Option<String>,
    name: Option<String>,
    free: Option<nextjson::Value>,
    native_endpoints: Option<nextjson::Value>,
    preferred_endpoint: Option<nextjson::Value>,
    reasoning_levels: Option<nextjson::Value>,
    #[njson(alias = "serviceTiers")]
    service_tiers: Option<nextjson::Value>,
    #[njson(rename = "supportedGenerationMethods")]
    methods: Option<Vec<String>>,
    #[njson(flatten)]
    extra: BTreeMap<String, nextjson::Value>,
}

string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub enum RelayEndpoint {
        Chat => "/v1/chat/completions",
        Responses => "/v1/responses",
        Messages => "/v1/messages",
        Decisions => "/v1/decisions",
        SystemOne => "/v1/systemone",
        Videos => "/v1/videos",
    }
}

pub(crate) const LEGACY_RELAY_PREFERENCE: &str = concat!("mag", "pie_prefers");

#[derive(Clone, Debug, Default, PartialEq, Eq, nextjson::NsonSerialize)]
pub struct RelayProtocols {
    #[njson(skip_serializing_if = "Option::is_none")]
    pub native_endpoints: Option<BTreeSet<RelayEndpoint>>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub preferred_endpoint: Option<RelayEndpoint>,
}

impl<'de> NsonDeserialize<'de> for RelayProtocols {
    fn nextdecode_into<D: nextjson::FormatDecoder<'de>>(
        decoder: &mut D,
        out: &mut nextjson::DecodeSlot<Self>,
    ) -> std::result::Result<(), D::Error> {
        let mut native_endpoints = None;
        let mut preferred_endpoint = None;
        decoder.begin_object()?;
        while let Some(key) = decoder.object_key()? {
            match key.as_ref() {
                "native_endpoints" if native_endpoints.is_none() => {
                    native_endpoints = Some(Option::nextdecode(decoder)?);
                }
                "native_endpoints" => {
                    return Err(nextjson::Error::duplicate_field("native_endpoints").into());
                }
                "preferred_endpoint" | LEGACY_RELAY_PREFERENCE if preferred_endpoint.is_none() => {
                    preferred_endpoint = Some(Option::nextdecode(decoder)?);
                }
                "preferred_endpoint" | LEGACY_RELAY_PREFERENCE => {
                    return Err(nextjson::Error::duplicate_field("preferred_endpoint").into());
                }
                _ => return Err(nextjson::Error::unknown_field(key.into_owned()).into()),
            }
            if !decoder.object_entry_sep()? {
                break;
            }
        }
        decoder.end_object()?;
        out.write(Self {
            native_endpoints: native_endpoints.flatten(),
            preferred_endpoint: preferred_endpoint.flatten(),
        });
        Ok(())
    }
}

impl Entry {
    fn relay_protocols(&self) -> Option<RelayProtocols> {
        let known = |value: &nextjson::Value| RelayEndpoint::from_wire(value.as_str()?);
        let preferred_endpoint = self
            .preferred_endpoint
            .as_ref()
            .or_else(|| self.extra.get(LEGACY_RELAY_PREFERENCE))
            .and_then(known);
        let mut native_endpoints: Option<BTreeSet<_>> = self
            .native_endpoints
            .as_ref()
            .and_then(nextjson::Value::as_array)
            .map(|values| values.iter().filter_map(known).collect());
        let outputs = self
            .extra
            .get("output_modalities")
            .or_else(|| {
                let modalities = self.extra.get("modalities")?;
                modalities
                    .get("output")
                    .or_else(|| modalities.get("output_modalities"))
            })
            .and_then(nextjson::Value::as_array);
        let video_only = ["kind", "type"].iter().any(|field| {
            self.extra
                .get(*field)
                .and_then(nextjson::Value::as_str)
                .is_some_and(|kind| kind.eq_ignore_ascii_case("video"))
        }) || self.extra.get("domain").and_then(nextjson::Value::as_str)
            == Some("VideoGeneration")
            || outputs.is_some_and(|outputs| {
                outputs.iter().any(|value| value.as_str() == Some("video"))
                    && !outputs.iter().any(|value| value.as_str() == Some("text"))
            });
        if video_only {
            native_endpoints
                .get_or_insert_with(BTreeSet::new)
                .insert(RelayEndpoint::Videos);
        }
        (preferred_endpoint.is_some() || native_endpoints.is_some()).then_some(RelayProtocols {
            native_endpoints,
            preferred_endpoint,
        })
    }
}

struct Source {
    url: Url,
    api: &'static str,
    deployments: bool,
}

fn protocol_bases(bases: &Endpoints) -> [(&String, &'static str); 6] {
    [
        (&bases.chat, "chat"),
        (&bases.responses, "chat"),
        (&bases.anthropic, "anthropic"),
        (&bases.gemini, "gemini"),
        (&bases.decisions, "decisions"),
        (&bases.systemone, "systemone"),
    ]
}

fn decision_only(bases: &Endpoints) -> bool {
    protocol_bases(bases)
        .into_iter()
        .all(|(base, api)| api == "systemone" || base.is_empty())
}

fn sources(bases: &Endpoints) -> Result<Vec<Source>> {
    let gemini_decision = crate::gateway::gemini_decision_base(bases).is_some();
    let vercel_evaluation = crate::gateway::vercel_evaluation_base(&bases.systemone).is_some();
    let workers_ai = crate::gateway::cloudflare_decision_base(&bases.systemone).is_some();
    let protocols = protocol_bases(bases);
    if !bases.models_url.is_empty() {
        let api = if bases.vertex.is_some() || gemini_decision && decision_only(bases) {
            "gemini"
        } else {
            protocols
                .iter()
                .find(|(base, _)| !base.is_empty())
                .context("configure an API endpoint first")?
                .1
        };
        return Ok(vec![Source {
            url: crate::config::catalog_url(&bases.models_url)?,
            api,
            deployments: false,
        }]);
    }
    let ai_studio_pair = bases.chat.trim_end_matches('/')
        == "https://generativelanguage.googleapis.com/v1beta/openai"
        && bases.gemini.trim_end_matches('/') == "https://generativelanguage.googleapis.com/v1beta";
    let mut sources = Vec::new();
    for (base, api) in protocols {
        if base.is_empty()
            || api == "systemone" && (gemini_decision || vercel_evaluation || workers_ai)
            || (ai_studio_pair
                && base.trim_end_matches('/')
                    == "https://generativelanguage.googleapis.com/v1beta/openai")
        {
            continue;
        }
        let address = api_base(base, api)?;
        let (url, api) = match crate::opencode::Console::at(&address) {
            Some(console) => (console.models_url(&address), "chat"),
            None => (list_url(address, api)?, api),
        };
        if api == "anthropic"
            && url.host_str() == Some("openrouter.ai")
            && (!bases.chat.is_empty() || !bases.responses.is_empty())
        {
            // Its Messages directory repeats the Chat models with unusable prefixes.
            continue;
        }
        if sources
            .iter()
            .any(|s: &Source| s.url == url && s.api == api)
        {
            continue;
        }
        let deployments = crate::config::azure(&url) && api == "chat";
        sources.push(Source {
            url,
            api,
            deployments,
        });
    }
    ensure!(!sources.is_empty(), "configure an API endpoint first");
    Ok(sources)
}

fn list_url(mut url: Url, api: &str) -> Result<Url> {
    if crate::config::mantle(&url) && url.path().trim_end_matches('/') == "/openai/v1" {
        url.set_path("/v1");
    }
    let clean_path = url.path().trim_end_matches('/');
    let decision = matches!(api, "decisions" | "systemone");
    let append_v1 =
        api == "anthropic" && !clean_path.ends_with("/v1") || decision && clean_path.is_empty();
    let strip_method = decision && clean_path.rsplit('/').next() == Some(api);
    {
        let mut path = url
            .path_segments_mut()
            .map_err(|_| anyhow::anyhow!("invalid API base"))?;
        path.pop_if_empty();
        if strip_method {
            path.pop();
        }
        if append_v1 {
            path.push("v1");
        }
        path.push("models");
    }
    if api == "gemini" {
        url.query_pairs_mut().append_pair("pageSize", "1000");
    }
    Ok(url)
}

#[cfg(test)]
#[test]
fn openai_preset_uses_one_upstream_catalog() -> Result<()> {
    let presets: Vec<nextjson::Value> =
        nextjson::from_str(&presets()?).map_err(anyhow::Error::msg)?;
    let entry = presets
        .iter()
        .find(|entry| entry.get("id").and_then(nextjson::Value::as_str) == Some("openai"))
        .context("OpenAI preset missing")?;
    let bases = nextjson::from_value(entry["endpoints"].clone()).map_err(anyhow::Error::msg)?;
    assert!(fixed_models(&bases).is_none());
    let locations = sources(&bases)?;
    assert_eq!(locations.len(), 1);
    assert_eq!(
        locations[0].url.as_str(),
        "https://api.openai.com/v1/models"
    );
    assert_eq!(locations[0].api, "chat");
    Ok(())
}

#[cfg(test)]
#[test]
fn modelark_preset_uses_the_documented_data_plane_catalog() -> Result<()> {
    let presets: Vec<nextjson::Value> =
        nextjson::from_str(&presets()?).map_err(anyhow::Error::msg)?;
    let entry = presets
        .iter()
        .find(|entry| entry["id"].as_str() == Some("byteplus-modelark"))
        .context("ModelArk preset missing")?;
    let bases: Endpoints =
        nextjson::from_value(entry["endpoints"].clone()).map_err(anyhow::Error::msg)?;
    assert_eq!(bases.chat, "https://ark.ap-southeast.bytepluses.com/api/v3");
    assert_eq!(bases.responses, bases.chat);
    assert!(fixed_models(&bases).is_none());
    let locations = sources(&bases)?;
    assert_eq!(locations.len(), 1);
    assert_eq!(
        locations[0].url.as_str(),
        "https://ark.ap-southeast.bytepluses.com/api/v3/models"
    );
    Ok(())
}

#[cfg(test)]
#[test]
fn console_catalogs_deduplicate_by_plan_and_allow_an_explicit_override() -> Result<()> {
    let mut bases: Endpoints = nextjson::from_value(nextjson::json!({
            "chat":"https://opencode.ai/zen/go/v1", "gemini":"https://opencode.ai/inference/go/google/v1beta",
            "anthropic":"https://opencode.ai/inference/anthropic"})).map_err(anyhow::Error::msg)?;
    let locations = sources(&bases)?;
    assert_eq!(
        locations
            .iter()
            .map(|s| (s.url.as_str(), s.api))
            .collect::<Vec<_>>(),
        [
            ("https://opencode.ai/inference/go/v1/models", "chat"),
            ("https://opencode.ai/inference/v1/models", "chat")
        ]
    );
    bases.models_url = "https://relay.example/account/models".into();
    let locations = sources(&bases)?;
    assert_eq!(locations.len(), 1);
    assert_eq!(locations[0].url.as_str(), bases.models_url);
    Ok(())
}

/// Merge complete protocol catalogs in configuration order. A broken page
/// invalidates that source only. Discovery never changes the saved model IDs.
pub async fn discover(bases: &Endpoints, key_env: &str) -> Result<Vec<String>> {
    Ok(discover_catalog(bases, key_env).await?.models)
}

#[derive(Clone, Default, nextjson::NsonSerialize)]
pub struct ModelCatalog {
    pub models: Vec<String>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub catalog_specs: BTreeMap<String, ModelSpec>,
    pub free_models: std::collections::BTreeSet<String>,
    pub model_protocols: BTreeMap<String, RelayProtocols>,
    pub model_reasoning_levels: BTreeMap<String, Vec<String>>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub model_variants: BTreeMap<String, EffortVariants>,
    // ACP labels can disagree with the suffixes of the selector values.
    // Only the resolved effort-to-value mapping belongs in saved settings.
    #[njson(skip)]
    pub(crate) antigravity_labels: BTreeMap<String, String>,
    #[njson(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) model_service_tiers: BTreeMap<String, Vec<ServiceTier>>,
    #[njson(skip)]
    pub learned_auth: Option<crate::config::AuthHeader>,
    #[njson(skip)]
    pub(crate) partial: bool,
    // Recheck the local authorization after waiting for the settings lock.
    #[njson(skip)]
    pub(crate) codex_revision: Option<crate::codex_subscription::Revision>,
}

impl ModelCatalog {
    /// Rewrite a fresh vendor directory once. A vendor entry whose ID is
    /// already a local name must not overwrite the renamed model's metadata.
    pub fn listed_as(mut self, provider: &crate::config::Provider) -> Self {
        if provider.supports_wire_names() || provider.antigravity_selectors() {
            self.fold_variants(&provider.endpoints, provider.remote_gateway, Some(provider));
        }
        if provider.model_ids.is_empty() && provider.former_models.is_empty() {
            return self;
        }
        let names: BTreeMap<_, _> = provider
            .model_ids
            .iter()
            .map(|(id, own)| (own.as_str(), id.as_str()))
            .collect();
        let listed = |id: String| {
            if let Some(name) = names.get(id.as_str()) {
                Some((*name).to_owned())
            } else if provider.model_ids.contains_key(&id)
                || provider.former_models.contains_key(&id)
            {
                None
            } else {
                Some(id)
            }
        };
        fn remap<T>(
            map: BTreeMap<String, T>,
            listed: impl Fn(String) -> Option<String>,
        ) -> BTreeMap<String, T> {
            map.into_iter()
                .filter_map(|(key, value)| Some((listed(key)?, value)))
                .collect()
        }
        self.models = self.models.into_iter().filter_map(listed).collect();
        self.free_models = self.free_models.into_iter().filter_map(listed).collect();
        self.catalog_specs = remap(self.catalog_specs, listed);
        self.model_protocols = remap(self.model_protocols, listed);
        self.model_reasoning_levels = remap(self.model_reasoning_levels, listed);
        self.model_variants = remap(self.model_variants, listed);
        self.model_service_tiers = remap(self.model_service_tiers, listed);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, nextjson::NsonDeserialize, nextjson::NsonSerialize)]
pub(crate) struct ServiceTier {
    pub id: String,
    #[njson(default)]
    pub name: String,
    #[njson(default)]
    pub description: String,
}

impl ServiceTier {
    pub(crate) fn maximum(tiers: &[Self]) -> Option<crate::config::ModelTier> {
        use crate::config::ModelTier;
        tiers
            .iter()
            .filter_map(|tier| match tier.id.as_str() {
                "priority" => Some(ModelTier::Priority),
                "ultrafast" => Some(ModelTier::Ultrafast),
                _ => None,
            })
            .max()
    }

    pub(crate) fn speeds(max: crate::config::ModelTier) -> &'static [Self] {
        static SPEEDS: std::sync::LazyLock<[ServiceTier; 2]> = std::sync::LazyLock::new(|| {
            [
                ServiceTier::named("priority"),
                ServiceTier::named("ultrafast"),
            ]
        });
        match max {
            crate::config::ModelTier::Priority => &SPEEDS[..1],
            crate::config::ModelTier::Ultrafast => &SPEEDS[..],
        }
    }

    pub(crate) fn named(id: &str) -> Self {
        Self {
            id: id.into(),
            name: match id {
                "priority" => "Fast",
                "ultrafast" => "Ultrafast",
                _ => id,
            }
            .into(),
            description: String::new(),
        }
    }

    pub(crate) fn read(value: Option<&nextjson::Value>) -> Vec<Self> {
        use nextjson::Value;
        let mut seen = HashSet::new();
        value
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|tier| {
                let id = tier.as_str().or_else(|| tier.get("id")?.as_str())?.trim();
                if id.is_empty()
                    || id.len() > 64
                    || !id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                    || !seen.insert(id)
                {
                    return None;
                }
                let mut entry = Self::named(id);
                if let Some(name) = tier
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| s.len() <= 128)
                {
                    entry.name = name.to_owned();
                }
                if let Some(description) = tier
                    .get("description")
                    .and_then(Value::as_str)
                    .filter(|s| s.len() <= 1024)
                {
                    entry.description = description.to_owned();
                }
                Some(entry)
            })
            .take(16)
            .collect()
    }
}

pub async fn discover_catalog(bases: &Endpoints, key_env: &str) -> Result<ModelCatalog> {
    discover_directory(bases, key_env, false).await
}

pub async fn discover_directory(
    bases: &Endpoints,
    key_env: &str,
    remote: bool,
) -> Result<ModelCatalog> {
    let catalog =
        discover_with_key(&crate::config::data_dir()?, bases, key_env, remote, None).await?;
    Ok(catalog.for_endpoints(bases, remote))
}

pub async fn discover_with_key(
    dir: &Path,
    bases: &Endpoints,
    key_env: &str,
    remote: bool,
    inline_key: Option<&str>,
) -> Result<ModelCatalog> {
    if let Some(key) = inline_key {
        crate::config::validate_provider_key(key)?;
    }
    if let Some(v) = &bases.vertex {
        v.validate(
            inline_key.is_some() || !key_env.is_empty(),
            &bases.models_url,
        )?;
    }
    if let Some(ids) = fixed_models(bases) {
        return Ok(ModelCatalog {
            models: ids.iter().map(|&id| id.to_owned()).collect(),
            ..Default::default()
        });
    }
    let builtin_decisions = bases
        .models_url
        .is_empty()
        .then(|| {
            if crate::gateway::gemini_decision_base(bases).is_some() {
                Some([crate::gateway::GEMINI_DECISION_MODEL].as_slice())
            } else if crate::gateway::vercel_evaluation_base(&bases.systemone).is_some() {
                Some([crate::gateway::VERCEL_EVALUATION_MODEL].as_slice())
            } else if crate::gateway::cloudflare_decision_base(&bases.systemone).is_some() {
                Some(crate::gateway::CLOUDFLARE_DECISION_MODELS)
            } else {
                None
            }
        })
        .flatten();
    if let Some(models) = builtin_decisions.filter(|_| decision_only(bases)) {
        return Ok(ModelCatalog {
            models: models.iter().map(|model| (*model).to_owned()).collect(),
            ..Default::default()
        });
    }
    let sources = if remote {
        let url = if bases.models_url.is_empty() {
            let (base, api) = protocol_bases(bases)
                .into_iter()
                .find(|(base, _)| !base.is_empty())
                .context("configure a remote gateway API endpoint first")?;
            list_url(api_base(base, api)?, api)?
        } else {
            crate::config::catalog_url(&bases.models_url)?
        };
        vec![Source {
            url,
            api: "remote",
            deployments: false,
        }]
    } else {
        sources(bases)?
    };
    let key = if let Some(key) = inline_key {
        Some(key.to_owned())
    } else if key_env.is_empty() {
        None
    } else {
        Some(
            crate::config::provider_key(dir, key_env)?
                .context("provider API key is unavailable")?,
        )
    }
    .map(zeroize::Zeroizing::new);
    let mut errors = Vec::new();
    let mut catalog = ModelCatalog::default();
    let mut seen = HashSet::new();
    let bearer = match (&bases.vertex, &key) {
        (Some(vertex), None) => Some(
            crate::vertex::auth::TokenCache::default()
                .token(vertex)
                .await?,
        ),
        _ => None,
    };
    let mut auth = CatalogAuth {
        key: key.as_ref().map(|key| key.as_str()),
        bearer: bearer.as_deref(),
        mode: bases.auth_header,
        learned: None,
    };
    for source in sources {
        match fetch(&source, &mut auth).await {
            Ok(page) => {
                catalog
                    .models
                    .extend(page.models.into_iter().filter(|m| seen.insert(m.clone())));
                catalog.free_models.extend(page.free_models);
                for (id, tiers) in page.model_service_tiers {
                    catalog.model_service_tiers.entry(id).or_insert(tiers);
                }
                for (id, spec) in page.catalog_specs {
                    catalog.catalog_specs.entry(id).or_default().merge(spec);
                }
                for (id, protocols) in page.model_protocols {
                    catalog.model_protocols.entry(id).or_insert(protocols);
                }
                for (id, levels) in page.model_reasoning_levels {
                    catalog.model_reasoning_levels.entry(id).or_insert(levels);
                }
            }
            Err(e) => {
                let mut location = source.url;
                location.set_query(None);
                errors.push(format!("{} {}: {e:#}", source.api, location));
            }
        }
    }
    ensure!(!catalog.models.is_empty(), "{}", errors.join("; "));
    if key.is_some() {
        let additional_models = builtin_decisions
            .into_iter()
            .chain(crate::media::minimax::catalog_models(bases));
        for model in additional_models.flatten() {
            if seen.insert((*model).to_owned()) {
                catalog.models.push((*model).to_owned());
            }
        }
        if !remote {
            for model in crate::media::video::builtin_models(bases) {
                if seen.insert(model.to_owned()) {
                    catalog.models.push(model.to_owned());
                }
            }
        }
    }
    catalog.learned_auth = auth.learned;
    catalog.partial = !errors.is_empty();
    Ok(catalog)
}

pub async fn discover_provider(
    dir: &std::path::Path,
    provider: &crate::config::Provider,
) -> Result<Vec<String>> {
    if let Some(plugin) = &provider.subscription_plugin {
        return Ok(crate::subscription_plugins::models(dir, plugin)
            .await?
            .listed_as(provider)
            .models);
    }
    if let Some(account) = provider.subscription() {
        return Ok(discover_account(dir, account)
            .await?
            .listed_as(provider)
            .models);
    }
    let catalog = discover_with_key(
        dir,
        &provider.endpoints,
        &provider.key_env,
        provider.remote_gateway,
        None,
    )
    .await?;
    if let Some(mode) = catalog.learned_auth {
        let _ = crate::config::remember_auth(dir, provider, mode).await;
    }
    Ok(catalog.listed_as(provider).models)
}

async fn discover_account(root: &Path, account: AccountSubscription) -> Result<ModelCatalog> {
    match account {
        AccountSubscription::Codex => crate::codex_subscription::models(root).await,
        AccountSubscription::Antigravity => {
            crate::antigravity_subscription::models(root, false).await
        }
    }
}

const MAX_CATALOG: usize = 4 * 1024 * 1024;
const PAGE_TIMEOUT: Duration = Duration::from_secs(15);

struct CatalogAuth<'a> {
    key: Option<&'a str>,
    bearer: Option<&'a str>,
    mode: AuthHeader,
    learned: Option<AuthHeader>,
}

impl CatalogAuth<'_> {
    async fn page(
        &mut self,
        client: &ForwardClient,
        url: &Url,
        api: &str,
    ) -> Result<(u16, bytes::Bytes)> {
        let mut headers = HeaderMap::new();
        if crate::opencode::Console::request(url).is_some() || crate::config::kimi_code(url) {
            headers.insert(
                "user-agent".into(),
                HeaderValue::from_static(crate::USER_AGENT),
            );
        }
        if api == "anthropic" {
            headers.insert(
                "anthropic-version".into(),
                HeaderValue::from_static("2023-06-01"),
            );
        }
        if matches!(api, "decisions" | "systemone") {
            headers.insert(
                "x-crabforge-deciders".into(),
                HeaderValue::from_static("true"),
            );
        }
        if api == "remote" {
            headers.insert("x-magpie-drawers".into(), HeaderValue::from_static("1"));
            headers.insert("x-magpie-deciders".into(), HeaderValue::from_static("1"));
            headers.insert("x-magpie-videomakers".into(), HeaderValue::from_static("1"));
        }
        if let Some(token) = self.bearer {
            headers.insert(
                "authorization".into(),
                HeaderValue::from_bytes(format!("Bearer {token}").as_bytes())?,
            );
        } else if let Some(key) = self.key {
            let names = if api == "remote" {
                &["x-api-key"]
            } else {
                api_key_headers(url, api, self.learned.unwrap_or(self.mode))
            };
            for &name in names {
                let value = if name == "authorization" {
                    HeaderValue::from_bytes(format!("Bearer {key}").as_bytes())?
                } else {
                    HeaderValue::from_bytes(key.as_bytes())?
                };
                headers.insert(name.into(), value);
            }
        } else if crate::bedrock::scope(url).is_some() {
            for (name, value) in crate::bedrock::catalog_headers(url)?.into_vec() {
                headers.insert(
                    HeaderName::from_bytes(name.as_str().as_bytes())?,
                    HeaderValue::from_bytes(value.as_bytes())?,
                );
            }
        }
        let negotiate = api == "anthropic"
            && headers.contains_key("authorization")
            && headers.contains_key("x-api-key");
        let mut reply = get(client, url, headers.clone()).await?;
        if negotiate
            && reply.0 == 401
            && crate::anthropic_auth::conflict(&reply.1[..reply.1.len().min(64 * 1024)])
        {
            for (mode, remove) in [
                (AuthHeader::ApiKey, "authorization"),
                (AuthHeader::Bearer, "x-api-key"),
            ] {
                let mut single = headers.clone();
                single.remove(remove);
                reply = get(client, url, single).await?;
                if (200..300).contains(&reply.0) {
                    self.learned = Some(mode);
                }
                if !matches!(reply.0, 401 | 403) {
                    break;
                }
            }
        }
        Ok(reply)
    }
}

async fn get(client: &ForwardClient, url: &Url, headers: HeaderMap) -> Result<(u16, bytes::Bytes)> {
    for attempt in 0..2 {
        let mut request = crate::exchange::Submission::get(url.as_str()).segments(Vec::new())?;
        request.request.headers = headers.clone();
        let result = async {
            let response = client.send(request).await?;
            let status = response.status.as_u16();
            let body = response.into_wire().body.read(MAX_CATALOG).await?;
            Ok::<_, anyhow::Error>((status, body))
        }
        .await;
        match result {
            Err(error)
                if attempt == 0
                    && error.downcast_ref::<courierust::Error>().is_some_and(|e| {
                        use courierust::ErrorKind;
                        matches!(
                            e.kind,
                            ErrorKind::Timeout
                                | ErrorKind::Io
                                | ErrorKind::UnexpectedEof
                                | ErrorKind::Canceled
                        )
                    }) =>
            {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Err(error)
                if error
                    .downcast_ref::<courierust::Error>()
                    .is_some_and(|e| e.kind == courierust::ErrorKind::Timeout) =>
            {
                bail!(
                    "connection or response timed out; check the API address and network or HTTPS_PROXY settings"
                );
            }
            result => return result.context("model catalog request failed"),
        }
    }
    unreachable!("bounded retry returns on its final attempt")
}

async fn fetch(source: &Source, auth: &mut CatalogAuth<'_>) -> Result<ModelCatalog> {
    let Source {
        ref url,
        api,
        deployments,
    } = *source;
    let client = ForwardClient::directory(PAGE_TIMEOUT);
    let mut budget = MAX_CATALOG;
    let mut cursors = HashSet::new();
    let mut catalog = ModelCatalog::default();
    let mut page = url.clone();
    if deployments {
        page.set_path("/openai/deployments");
        page.set_query(Some("api-version=2022-12-01"));
    }
    for _ in 0..32 {
        let (status, bytes) = auth.page(&client, &page, api).await?;
        if deployments && page.path() == "/openai/deployments" && !(200..300).contains(&status) {
            page = url.clone();
            continue;
        }
        if !(200..300).contains(&status) {
            let hint = match status {
                401 => "; check the API key and the configured authentication method",
                403 => "; check the key's project permissions and account access",
                404 => "; check the API base or set an explicit model directory URL",
                429 => "; wait for the provider's rate limit to reset",
                300..=399 => "; configure the canonical model directory URL",
                _ => "",
            };
            bail!("model catalog returned HTTP {status}{hint}");
        }
        ensure!(bytes.len() <= budget, "model catalog exceeds 4 MiB");
        budget -= bytes.len();
        let entries: List = nextjson::from_slice(&bytes)
            .map_err(|e| anyhow::anyhow!("invalid model catalog: {e}"))?;
        for entry in entries.data.into_iter().chain(entries.models) {
            if api == "gemini"
                && entry.methods.as_ref().is_some_and(|methods| {
                    !methods.is_empty() && !methods.iter().any(|s| s == "generateContent")
                })
            {
                continue;
            }
            if let Some(id) = entry.id.as_deref().or(entry.name.as_deref()) {
                let id = if api == "gemini" {
                    id.strip_prefix("models/").unwrap_or(id)
                } else {
                    id
                };
                if !id.is_empty() {
                    let spec = entry.spec();
                    if spec != ModelSpec::default() && crate::config::valid_model_id(id) {
                        catalog
                            .catalog_specs
                            .entry(id.to_owned())
                            .or_default()
                            .merge(spec);
                    }
                    if entry.free.as_ref().and_then(nextjson::Value::as_bool) == Some(true) {
                        catalog.free_models.insert(id.to_owned());
                    }
                    let tiers = ServiceTier::read(entry.service_tiers.as_ref());
                    if !tiers.is_empty() {
                        catalog
                            .model_service_tiers
                            .entry(id.to_owned())
                            .or_insert(tiers);
                    }
                    if let Some(hints) = entry.relay_protocols() {
                        catalog
                            .model_protocols
                            .entry(id.to_owned())
                            .or_insert(hints);
                    }
                    if let Some(values) = entry
                        .reasoning_levels
                        .as_ref()
                        .and_then(nextjson::Value::as_array)
                    {
                        let mut seen = HashSet::new();
                        let levels = values
                            .iter()
                            .filter_map(nextjson::Value::as_str)
                            .filter(|level| {
                                crate::config::effort::rank(level).is_some() && seen.insert(*level)
                            })
                            .map(str::to_owned)
                            .collect::<Vec<_>>();
                        if !levels.is_empty() {
                            catalog
                                .model_reasoning_levels
                                .entry(id.to_owned())
                                .or_insert(levels);
                        }
                    }
                    catalog.models.push(id.to_owned());
                }
            }
        }
        let cursor = if api == "gemini" {
            entries
                .next
                .filter(|v| !v.is_empty())
                .map(|v| ("pageToken", v))
        } else if api == "anthropic" && entries.has_more == Some(true) {
            Some((
                "after_id",
                entries.last_id.context("missing catalog cursor")?,
            ))
        } else {
            None
        };
        let Some((key, value)) = cursor else {
            if catalog.models.is_empty() && deployments && page.path() == "/openai/deployments" {
                page = url.clone();
                continue;
            }
            ensure!(!catalog.models.is_empty(), "upstream returned no model IDs");
            return Ok(catalog);
        };
        ensure!(
            !value.is_empty() && cursors.insert(value.clone()),
            "invalid or repeated model catalog cursor"
        );
        page = url.clone();
        if url.query_pairs().any(|(k, _)| k == key) {
            page.set_query(None);
            page.query_pairs_mut()
                .extend_pairs(url.query_pairs().filter(|(k, _)| k != key));
        }
        page.query_pairs_mut().append_pair(key, &value);
    }
    bail!("model catalog exceeds 32 pages")
}
