//! Client credentials are independent of gateway.key and provider secrets.
//! Only a digest and suffix of each secret are stored. Reloading the
//! bounded registry at admission makes revocation effective across processes.
use super::{Gateway, Route, accounts};
use crate::{config, subscription_plugins};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::ErrorKind,
    path::Path,
    sync::Arc,
};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

mod aliases;
pub mod budget;
mod groups;
mod issue;
mod names;
pub(super) mod traffic;
pub use groups::transfer as account_groups;
pub(super) use issue::serve as issued_keys;
pub use issue::{Issue, issue};
pub(crate) use names::before_edit;

string_enum! {
    #[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
    pub enum Admin {
        #[default]
        Off=>"off",
        Local=>"local",
        Any=>"any",
    }
}

string_enum! {
    #[derive(Clone, Copy, Default, PartialEq, Eq)]
    pub enum Masking {
        #[default]
        Follow => "follow" | "",
        On => "on",
        Off => "off",
    }
}

impl Masking {
    fn follows(&self) -> bool {
        *self == Self::Follow
    }
}

string_enum! {
    #[derive(Clone, Copy, Default, PartialEq, Eq)]
    pub enum ServiceTier {
        #[default]
        Follow => "follow" | "" | "asked" | "off",
        Standard => "standard" | "none" | "default" | "normal",
        Priority => "priority" | "fast",
        Ultrafast => "ultrafast",
    }
}

impl ServiceTier {
    fn follows(&self) -> bool {
        *self == Self::Follow
    }
}

string_enum! {
    #[derive(Clone, Copy, Default, PartialEq, Eq)]
    pub enum Routing {
        #[default]
        Follow => "follow" | "" | "group" | "default",
        Order => "order",
        Rotate => "rotate",
        Weight => "weight",
        Smart => "smart",
        Usage => "usage",
        Pace => "pace",
        Drain => "drain",
        PaceDrain => "pace-drain",
        Cheap => "cheap",
        Free => "free",
        Expiring => "expiring",
        FreeCheap => "free-cheap",
        Small => "fit" | "small",
        Fast => "fast",
    }
}

type KeyRouting = crate::routing_plugins::Strategy<Routing>;

impl std::str::FromStr for Routing {
    type Err = String;
    fn from_str(value: &str) -> Result<Self, String> {
        Self::from_wire(&value.to_ascii_lowercase())
            .ok_or_else(|| "expected follow or a group routing strategy other than manual".into())
    }
}

impl KeyRouting {
    fn follows(&self) -> bool {
        self.builtin() == Some(Routing::Follow)
    }

    pub(super) fn quota(
        &self,
        configured: Option<&config::GroupStrategy>,
    ) -> Option<config::QuotaStrategy> {
        self.builtin()?
            .quota(configured.and_then(config::GroupStrategy::builtin))
    }
}

impl Routing {
    fn quota(self, configured: Option<config::QuotaStrategy>) -> Option<config::QuotaStrategy> {
        use config::QuotaStrategy as Mode;
        Some(match self {
            Self::Follow => return configured,
            Self::Order | Self::Rotate | Self::Weight => return None,
            Self::Smart => Mode::Smart,
            Self::Usage => Mode::Usage,
            Self::Pace => Mode::Pace,
            Self::Drain => Mode::Drain,
            Self::PaceDrain => Mode::PaceDrain,
            Self::Cheap => Mode::Cheap,
            Self::Free => Mode::Free,
            Self::Expiring => Mode::Expiring,
            Self::FreeCheap => Mode::FreeCheap,
            Self::Small => Mode::Small,
            Self::Fast => Mode::Fast,
        })
    }
}

const FILE: &str = "gateway-keys.json";
const PREFIX: &str = "sk-forge-client-";
const MAX_KEYS: usize = 256;
const MAX_BYTES: usize = 512 * 1024;

pub(super) fn forbidden() -> crate::exchange::Response {
    denied(super::Api::Chat(""))
}

pub(super) fn no_model_access(path: &str, ollama: bool) -> crate::exchange::Response {
    let message = "gateway key has no model access";
    let path = path.strip_prefix("v1/").unwrap_or(path);
    let body = if ollama {
        json!({"error":message,"code":"gateway_key_mcp_only"})
    } else if path.starts_with("v1beta/") {
        json!({"error":{"code":403,"message":message,"status":"PERMISSION_DENIED","reason":"gateway_key_mcp_only"}})
    } else if path
        .strip_prefix("web/")
        .unwrap_or(path)
        .starts_with("messages")
    {
        json!({"type":"error","error":{"type":"permission_error","message":message,"code":"gateway_key_mcp_only"}})
    } else {
        json!({"error":{"type":"gateway_error","message":message,"code":"gateway_key_mcp_only"}})
    };
    super::json_response(courierust::courierust_http::StatusCode::FORBIDDEN, &body)
}

pub(super) fn denied(api: super::Api<'_>) -> crate::exchange::Response {
    let message = "gateway key does not allow this model or account";
    let body = match api {
        super::Api::Messages(_) => {
            json!({"type":"error","error":{"type":"permission_error","message":message,"code":"gateway_key_held"}})
        }
        super::Api::Gemini(_) => {
            json!({"error":{"code":403,"status":"PERMISSION_DENIED","message":message}})
        }
        _ => json!({"error":{"message":message,"type":"gateway_error","code":"gateway_key_held"}}),
    };
    super::json_response(courierust::courierust_http::StatusCode::FORBIDDEN, &body)
}

#[derive(NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
struct Entry {
    id: String,
    name: String,
    enabled: bool,
    digest: String,
    suffix: String,
    models: BTreeSet<String>,
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    aliases: BTreeMap<String, String>,
    #[njson(default, skip_serializing_if = "ServiceTier::follows")]
    service_tier: ServiceTier,
    #[njson(default, skip_serializing_if = "KeyRouting::follows")]
    routing: KeyRouting,
    #[njson(default, skip_serializing_if = "BTreeSet::is_empty")]
    mcp: BTreeSet<String>,
    accounts: BTreeMap<String, String>,
    #[njson(default)]
    quotas: bool,
    #[njson(default)]
    memory: bool,
    #[njson(default)]
    chat_only: bool,
    #[njson(default)]
    admin: Admin,
    #[njson(default)]
    issues: bool,
    #[njson(default)]
    read_only: bool,
    #[njson(default, skip_serializing_if = "Masking::follows")]
    redact: Masking,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    max_concurrency: Option<u16>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    max_sessions: Option<u16>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    issuer: Option<String>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    expires: Option<i64>,
    #[njson(default, skip_serializing_if = "Vec::is_empty")]
    limits: Vec<budget::Limit>,
}

fn load(root: &Path) -> Result<Vec<Entry>> {
    read_registry(root, false)
}

// A monitor tick covers every MCP subscription and transport. Parse the
// registry once, including temporary-key issuer checks for each unique policy.
pub(super) fn revoked_mcp_callers(
    root: &Path,
    mut callers: BTreeSet<(String, [u8; 32])>,
) -> BTreeSet<(String, [u8; 32])> {
    callers.retain(|(id, _)| !id.is_empty());
    if !callers.is_empty()
        && let Ok(keys) = load(root)
    {
        callers.retain(|(id, policy)| {
            !matches!(issue::authorized(root, &keys, id, *policy), Ok(Some(_)))
        });
    }
    callers
}

// Callers holding the settings lock can commit recovered charges before
// discarding their markers. Read-only snapshots never consume a charge.
fn load_locked(root: &Path) -> Result<Vec<Entry>> {
    read_registry(root, true)
}

fn read_registry(root: &Path, locked: bool) -> Result<Vec<Entry>> {
    let data = match config::read_limited(&root.join(FILE), MAX_BYTES) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut keys: Vec<Entry> =
        nextjson::from_slice(&data).map_err(|_| anyhow::anyhow!("invalid gateway key registry"))?;
    let mut ids = BTreeSet::new();
    let mut digests = BTreeSet::new();
    ensure!(
        keys.len() <= MAX_KEYS
            && keys.iter().all(|key| key.id.len() == 24
                && key.id.bytes().all(|b| b.is_ascii_hexdigit())
                && ids.insert(&key.id)
                && [key.max_concurrency, key.max_sessions]
                    .into_iter()
                    .flatten()
                    .all(|v| (1..=1000).contains(&v))
                && key.digest.len() == 64
                && digests.insert(&key.digest)),
        "invalid gateway key registry"
    );
    let now = jiff::Timestamp::now().as_second();
    let count = keys.len();
    keys.retain(|k| k.expires.is_none_or(|end| end > now - 3600));
    let mut live = BTreeMap::new();
    for key in &mut keys {
        ensure!(
            key.limits.len() <= 5,
            "invalid number of gateway key limits"
        );
        for limit in &mut key.limits {
            limit.advance(root, now, &mut live, locked)?;
        }
    }
    if locked && (keys.len() != count || live.values().any(Option::is_some)) {
        save(root, &keys)?;
        for (name, record) in live {
            if record.is_some() {
                let _ = std::fs::remove_file(root.join(name));
            }
        }
    }
    Ok(keys)
}

fn save(root: &Path, keys: &[Entry]) -> Result<()> {
    let bytes = nextjson::to_vec(&keys).map_err(anyhow::Error::msg)?;
    ensure!(
        bytes.len() <= MAX_BYTES,
        "gateway key registry exceeds 512 KiB"
    );
    config::replace_contents(&root.join(FILE), &bytes, None)
}

fn random<const N: usize>() -> Result<String> {
    let mut bytes = Zeroizing::new([0; N]);
    getrandom::fill(bytes.as_mut()).map_err(|_| anyhow::anyhow!("OS randomness unavailable"))?;
    Ok(hex::encode(bytes.as_slice()))
}

fn name(value: &str) -> Result<String> {
    let value = value.trim();
    ensure!(
        !value.is_empty() && value.len() <= 96 && !value.chars().any(char::is_control),
        "expected a gateway key name of 1 to 96 bytes"
    );
    Ok(value.into())
}

// Work upwards from personal providers. A group with even one shared
// member remains grantable. Dispatch checks every candidate again.
pub(super) fn personal_groups(cfg: &config::Config) -> BTreeSet<String> {
    let private: BTreeSet<_> = cfg
        .providers
        .iter()
        .filter(|p| p.owner_only())
        .map(|p| p.id.as_str())
        .collect();
    if private.is_empty() || cfg.groups.is_empty() {
        return BTreeSet::new();
    }
    let resolved = cfg.resolved_groups();
    let mut parents = BTreeMap::<&str, Vec<&str>>::new();
    let mut remaining = BTreeMap::new();
    let mut pending = Vec::new();
    for (group, members) in &resolved.members {
        let mut count = members.len();
        for member in members {
            if let Some(child) = member.strip_prefix("group/") {
                parents.entry(child).or_default().push(group);
            } else if member.split_once('/').is_some_and(|(p, _)| {
                private.contains(cfg.former_providers.get(p).map_or(p, String::as_str))
            }) {
                count -= 1;
            }
        }
        if count == 0 && !members.is_empty() {
            pending.push(group.as_str());
        }
        remaining.insert(group.as_str(), count);
    }
    let mut result = BTreeSet::new();
    while let Some(group) = pending.pop() {
        result.insert(group.to_owned());
        for &parent in parents.get(group).into_iter().flatten() {
            let count = remaining.get_mut(parent).expect("resolved group");
            *count -= 1;
            if *count == 0 {
                pending.push(parent);
            }
        }
    }
    result
}

fn models(root: &Path, values: Vec<String>) -> Result<BTreeSet<String>> {
    if values.is_empty() || values == ["all"] {
        return Ok(Default::default());
    }
    ensure!(values.len() <= 512, "too many model grants");
    if values == ["none"] {
        return Ok(values.into_iter().collect());
    }
    let config = config::load(root)?;
    let mut private = None;
    for value in &values {
        let (provider, model) = value
            .split_once('/')
            .context("expected provider/model or group/name")?;
        let found = if provider == "group" {
            model == "*"
                || config.groups.contains_key(model)
                    && !private
                        .get_or_insert_with(|| personal_groups(&config))
                        .contains(model)
        } else {
            config.providers.iter().any(|p| {
                p.id == provider
                    && !p.owner_only()
                    && (model == "*" || p.models.iter().chain(p.variant_ids()).any(|m| m == model))
            })
        };
        ensure!(found, "unknown gateway model {value}");
    }
    Ok(values.into_iter().collect())
}

fn grants(root: &Path, values: Vec<String>) -> Result<BTreeMap<String, String>> {
    if values.is_empty() || values == ["all"] {
        return Ok(Default::default());
    }
    ensure!(values.len() <= 128, "too many account grants");
    let cfg = config::load(root)?;
    let token = Zeroizing::new(config::token(root)?);
    let mut grants = BTreeMap::new();
    for value in values {
        let (provider, id) = value.split_once('/').context("expected provider/account")?;
        let p = cfg
            .providers
            .iter()
            .find(|p| p.id == provider && !p.owner_only())
            .context("unknown account provider")?;
        let binding = if let Some(plugin) = &p.subscription_plugin {
            subscription_plugins::account_revision(root, plugin, id)?
        } else {
            ensure!(!p.key_env.is_empty(), "provider has no selectable accounts");
            let key = Zeroizing::new(
                config::provider_key(root, &p.key_env)?.context("missing provider credential")?,
            );
            ensure!(
                accounts::fingerprint(&token, &key) == id,
                "unknown provider key fingerprint"
            );
            "key".to_owned()
        };
        grants.insert(value, binding);
    }
    Ok(grants)
}

impl Entry {
    fn create(root: &Path, label: &str, scope: Scope) -> Result<Self> {
        Ok(Self {
            id: random::<12>()?,
            name: name(label)?,
            enabled: true,
            digest: String::new(),
            suffix: String::new(),
            models: models(root, scope.models)?,
            aliases: BTreeMap::new(),
            service_tier: ServiceTier::Follow,
            routing: KeyRouting::default(),
            mcp: super::mcp::grants(root, scope.mcp)?,
            accounts: groups::bind(root, scope.accounts)?,
            quotas: false,
            memory: false,
            chat_only: false,
            admin: Admin::Off,
            issues: false,
            issuer: None,
            expires: None,
            read_only: false,
            redact: Masking::Follow,
            max_concurrency: None,
            max_sessions: None,
            limits: vec![],
        })
    }

    fn rotate(&mut self, custom: Option<&str>) -> Result<Option<String>> {
        let generated = custom
            .is_none()
            .then(|| random::<32>().map(|s| format!("{PREFIX}{s}")))
            .transpose()?;
        let key = custom
            .or(generated.as_deref())
            .context("missing gateway credential")?;
        self.digest = hex::encode(Sha256::digest(key.as_bytes()));
        self.suffix = key[key.len() - 4..].into();
        Ok(generated)
    }

    fn view(&self) -> Value {
        json!({
            "id":self.id,"name":self.name,"enabled":self.enabled,"suffix":self.suffix,
            "models":self.models,"mcp":self.mcp,"accounts":self.accounts.keys().collect::<Vec<_>>(),
            "aliases":self.aliases,"serviceTier":self.service_tier,"routing":self.routing,
            "limits":self.limits.iter().map(budget::Limit::owner_view).collect::<Vec<_>>(),
            "issuer":self.issuer,"expires":self.expires.map(issue::timestamp),"issues":self.issues,"readOnly":self.read_only,
            "quotas":self.quotas,"memory":self.memory,"kinds":if self.chat_only{"chat"}else{"all"},"admin":self.admin,"redact":self.redact,
            "maxConcurrency":self.max_concurrency.unwrap_or_default(),"maxSessions":self.max_sessions.unwrap_or_default()
        })
    }
}

/// Local administration shared by the native desktop bridge and CLI. Add and
/// rotate return the credential exactly once. List and edits return metadata.
pub fn manage(
    root: &Path,
    action: &str,
    id: &str,
    label: &str,
    model_ids: Vec<String>,
    account_ids: Vec<String>,
) -> Result<Value> {
    manage_with_secret(root, action, id, label, model_ids, account_ids, None)
}

pub fn manage_with_secret(
    root: &Path,
    action: &str,
    id: &str,
    label: &str,
    model_ids: Vec<String>,
    account_ids: Vec<String>,
    custom: Option<&str>,
) -> Result<Value> {
    let mut scope = Scope {
        models: model_ids,
        accounts: account_ids,
        ..Default::default()
    };
    if action == "mcp" {
        scope.mcp = std::mem::take(&mut scope.models);
    }
    manage_scoped(root, action, id, label, scope, custom)
}

#[derive(Default)]
pub struct Scope {
    pub models: Vec<String>,
    pub accounts: Vec<String>,
    pub mcp: Vec<String>,
}

pub fn manage_scoped(
    root: &Path,
    action: &str,
    id: &str,
    label: &str,
    scope: Scope,
    custom: Option<&str>,
) -> Result<Value> {
    let _guard = config::settings_lock(root)?;
    manage_locked(root, action, id, label, scope, custom)
}

pub(super) fn manage_locked(
    root: &Path,
    action: &str,
    id: &str,
    label: &str,
    scope: Scope,
    custom: Option<&str>,
) -> Result<Value> {
    let Scope {
        models: model_ids,
        accounts: account_ids,
        mcp,
    } = scope;
    if action == "mcp-servers" {
        return Ok(json!(
            crate::project_mcp::library::gateway_servers(root, None)?
                .into_iter()
                .filter_map(|(name, cfg)| cfg.grant.is_none().then_some(name))
                .chain([
                    super::mcp::MEMORY.into(),
                    super::mcp::VISION.into(),
                    super::mcp::IMAGE.into(),
                    super::mcp::WEB.into()
                ])
                .collect::<Vec<_>>()
        ));
    }
    if action == "groups" || action.starts_with("group-") {
        return groups::manage(root, action, label, account_ids);
    }
    let mut keys = load_locked(root)?;
    if !keys.is_empty() {
        let cfg = config::load(root)?;
        for key in &mut keys {
            key.resolve_names(&cfg)?;
        }
    }
    if let Some(secret) = custom {
        ensure!(
            matches!(action, "add" | "add-read-only" | "rotate"),
            "only creation and rotation accept a credential"
        );
        ensure!(
            (8..=256).contains(&secret.len())
                && secret.bytes().all(|b| b.is_ascii_graphic())
                && !secret.starts_with(config::GATEWAY_KEY_PREFIX),
            "expected 8 to 256 printable ASCII characters without spaces or a reserved prefix"
        );
        let digest = hex::encode(Sha256::digest(secret.as_bytes()));
        let owner = config::gateway_key(root)?;
        ensure!(
            !keys.iter().any(|k| k.digest == digest)
                && !(owner.accept_legacy
                    && owner.value.strip_prefix(config::GATEWAY_KEY_PREFIX) == Some(secret)),
            "gateway credential already in use"
        );
        for provider in config::load(root)?
            .providers
            .iter()
            .filter(|p| !p.key_env.is_empty())
        {
            if let Some(value) = config::provider_key(root, &provider.key_env)?.map(Zeroizing::new)
            {
                ensure!(
                    !bool::from(value.as_bytes().ct_eq(secret.as_bytes())),
                    "gateway credential already in use"
                );
            }
        }
    }
    if action == "list" {
        return Ok(Value::Array(keys.iter().map(Entry::view).collect()));
    }
    let mut issued = None;
    let result = if matches!(action, "add" | "add-read-only") {
        ensure!(keys.len() < MAX_KEYS, "gateway key limit reached");
        let mut entry = Entry::create(
            root,
            label,
            Scope {
                models: model_ids,
                accounts: account_ids,
                mcp,
            },
        )?;
        entry.read_only = action == "add-read-only";
        issued = entry.rotate(custom)?;
        let view = entry.view();
        keys.push(entry);
        view
    } else {
        let index = keys
            .iter()
            .position(|e| e.id == id)
            .context("unknown gateway key")?;
        if matches!(action, "aliases" | "alias-targets") {
            return aliases::edit(
                root,
                &mut keys,
                index,
                (action == "aliases").then_some(label),
            );
        }
        let entry = &mut keys[index];
        match action {
            "show" => return Ok(entry.view()),
            "rename" => entry.name = name(label)?,
            "rotate" => issued = entry.rotate(custom)?,
            "on" | "off" => entry.enabled = action == "on",
            "quotas-on" | "quotas-off" => entry.quotas = action == "quotas-on",
            "memory-on" | "memory-off" => {
                ensure!(
                    action == "memory-off" || (entry.permanent() && !entry.read_only),
                    "temporary or read-only keys cannot use gateway memory"
                );
                entry.memory = action == "memory-on";
            }
            "kinds-chat" | "kinds-all" => entry.chat_only = action == "kinds-chat",
            "redact" => {
                entry.redact = Masking::from_wire(label).context("expected follow, on or off")?;
            }
            "tier" => {
                let mode = label
                    .trim()
                    .replace(['-', '_', ' '], "")
                    .to_ascii_lowercase();
                entry.service_tier = ServiceTier::from_wire(&mode)
                    .context("expected follow, standard, fast or ultrafast")?;
            }
            "routing" => {
                entry.routing = label.trim().parse().map_err(anyhow::Error::msg)?;
            }
            "concurrency" | "sessions" => {
                let cap = match label {
                    "off" | "0" => None,
                    _ => Some(
                        label
                            .parse::<u16>()
                            .ok()
                            .filter(|n| (1..=1000).contains(n))
                            .context("expected 1 to 1000 or off")?,
                    ),
                };
                if action == "concurrency" {
                    entry.max_concurrency = cap;
                } else {
                    entry.max_sessions = cap;
                }
            }
            "access" => {
                entry.read_only = match label {
                    "read-only" => true,
                    "full" => false,
                    _ => anyhow::bail!("expected read-only or full"),
                };
                if entry.read_only {
                    // Restoring model access must not restore a privileged role.
                    entry.issues = false;
                    entry.admin = Admin::Off;
                    entry.memory = false;
                }
            }
            "admin" => {
                ensure!(
                    entry.expires.is_none() && !entry.read_only,
                    "temporary or read-only keys cannot administer the gateway"
                );
                entry.admin = Admin::from_wire(label).context("expected off, local or any")?
            }
            "issuer" => {
                ensure!(
                    entry.expires.is_none() && !entry.read_only,
                    "temporary or read-only keys cannot issue credentials"
                );
                entry.issues = match label {
                    "on" => true,
                    "off" => false,
                    _ => anyhow::bail!("expected on or off"),
                };
            }
            "models" => {
                ensure!(!model_ids.is_empty(), "specify models or all");
                entry.models = models(root, model_ids)?;
            }
            "mcp" => {
                ensure!(!mcp.is_empty(), "specify MCP servers, tools, none or all");
                entry.mcp = super::mcp::grants(root, mcp)?;
            }
            "accounts" => {
                ensure!(!account_ids.is_empty(), "specify accounts or all");
                let mut accounts = groups::bind(root, account_ids)?;
                groups::preserve(&entry.accounts, &mut accounts);
                entry.accounts = accounts;
            }
            "move" | "remove" => (),
            _ => anyhow::bail!("unknown gateway key action"),
        }
        let view = entry.view();
        if action == "move" {
            let place = label.parse::<usize>().context("expected a key position")?;
            ensure!((1..=keys.len()).contains(&place), "unknown key position");
            let moved = keys.remove(index);
            keys.insert(place - 1, moved);
        } else if action == "remove" {
            keys.remove(index);
            keys.retain(|k| k.issuer.as_deref() != Some(id));
        }
        view
    };
    save(root, &keys)?;
    let mut result = result;
    if let Some(key) = issued {
        result
            .as_object_mut()
            .unwrap()
            .insert("key".into(), Value::String(key));
    }
    Ok(result)
}

#[derive(Default)]
pub(super) struct Access {
    pub id: String,
    pub name: String,
    policy: [u8; 32],
    peer_owner: bool,
    renamed: Option<Arc<config::Config>>,
    limits: Vec<budget::Limit>,
    models: BTreeSet<String>,
    aliases: aliases::Aliases,
    pub(super) service_tier: ServiceTier,
    pub(super) routing: KeyRouting,
    pub mcp: BTreeSet<String>,
    pub quotas: bool,
    pub memory: bool,
    pub admin: Admin,
    pub read_only: bool,
    redact: Masking,
    max_concurrency: Option<u16>,
    max_sessions: Option<u16>,
    issues: bool,
    expires: Option<i64>,
    issuer: Option<Box<Access>>,
    chat_only: bool,
    only_selected: bool,
    additional: BTreeSet<usize>,
    account_models: BTreeSet<usize>,
    owner_only: BTreeSet<usize>,
    // An empty provider map means every selected identity is unavailable.
    accounts: Option<BTreeMap<usize, BTreeMap<String, String>>>,
}

impl Access {
    // The gateway key may also arrive over an authenticated peer tunnel.
    // Scope that key to shared providers and keep its MCP sessions, routing
    // state and cancellation IDs separate from the local owner's.
    fn peer(cfg: &config::Config) -> Self {
        let mut access = Self {
            peer_owner: true,
            policy: Sha256::digest(b"crabforge/peer-owner").into(),
            ..Self::default()
        };
        access.exclude_personal(cfg);
        access
    }

    fn exclude_personal(&mut self, cfg: &config::Config) {
        self.owner_only.extend(
            cfg.providers
                .iter()
                .enumerate()
                .filter_map(|(i, p)| p.owner_only().then_some(i)),
        );
    }

    pub(super) fn local_owner(&self) -> bool {
        !self.named() && !self.peer_owner
    }

    pub(super) fn may_observe_routes(&self) -> bool {
        self.limits.is_empty()
            && self.models.is_empty()
            && !self.restricted_accounts()
            && self.mcp.is_empty()
            && !self.chat_only
            && self.expires.is_none()
            && self.issuer.is_none()
    }

    pub(super) fn masks(&self, gw: &Gateway) -> bool {
        match self.redact {
            Masking::Follow => gw.config.redact_requests,
            Masking::On => true,
            Masking::Off => false,
        }
    }

    // A slow directory or usage read can outlive its key or its permissions.
    pub(super) async fn can_publish(&self, gw: &Gateway) -> bool {
        if !self.named() {
            return true;
        }
        let root = gw.root.clone();
        let id = self.id.clone();
        let policy = self.policy;
        let traffic = gw.traffic.clone();
        gw.key_queue
            .run(move || {
                load(&root)
                    .and_then(|keys| {
                        traffic.update(&keys);
                        issue::authorized(&root, &keys, &id, policy)
                    })
                    .is_ok_and(|owners| owners.is_some())
            })
            .await
            .unwrap_or(false)
    }

    pub(super) fn policy_id(&self) -> [u8; 32] {
        self.policy
    }
    pub(super) fn current(&self, root: &Path) -> Result<bool> {
        if !self.named() {
            return Ok(true);
        }
        let keys = load(root)?;
        Ok(issue::authorized(root, &keys, &self.id, self.policy)?.is_some())
    }
    // The body may have arrived after the administrator was disabled or
    // rotated. Re-read the caller and target inside the same write lock.
    pub(super) fn check_admin_locked(&self, root: &Path, target: &str) -> Result<bool> {
        let keys = load(root)?;
        let Some(current) = keys.iter().find(|k| {
            k.id == self.id && k.enabled && k.admin != Admin::Off && k.admin == self.admin
        }) else {
            return Ok(false);
        };
        Ok(current.policy(root)?.0 == self.policy
            && !keys
                .iter()
                .any(|k| k.id == target && (k.admin != Admin::Off || k.issues || k.memory)))
    }
    pub(super) fn no_models(&self) -> bool {
        self.models.contains("none") || self.issuer.as_ref().is_some_and(|p| p.no_models())
    }
    pub(super) fn named(&self) -> bool {
        !self.id.is_empty()
    }
    pub(super) fn restricted_accounts(&self) -> bool {
        !self.owner_only.is_empty()
            || self.accounts.is_some()
            || self
                .issuer
                .as_ref()
                .is_some_and(|p| p.restricted_accounts())
    }
    pub(super) fn accounts(&self, provider: usize) -> Option<&BTreeMap<String, String>> {
        self.accounts
            .as_ref()
            .and_then(|a| a.get(&provider))
            .or_else(|| self.issuer.as_ref()?.accounts(provider))
    }
    pub(super) fn allows_pin(&self, pin: &accounts::Pin) -> bool {
        self.allowed_provider(pin.provider)
            && self
                .accounts(pin.provider)
                .is_none_or(|ids| ids.contains_key(&pin.id))
    }
    pub(super) fn allowed_provider(&self, index: usize) -> bool {
        !self.owner_only.contains(&index)
            && self
                .issuer
                .as_ref()
                .is_none_or(|p| p.allowed_provider(index))
            && self
                .accounts
                .as_ref()
                .and_then(|a| a.get(&index))
                .map_or_else(
                    || !self.only_selected || self.additional.contains(&index),
                    |ids| !ids.is_empty(),
                )
    }
    pub(super) fn allows(&self, gw: &Gateway, route: Route) -> bool {
        if self.issuer.as_ref().is_some_and(|p| !p.allows(gw, route)) {
            return false;
        }
        match route {
            Route::Disabled => false,
            Route::Model(t) => {
                let provider = &gw.config.providers[t.provider];
                self.allowed_provider(t.provider)
                    && (self.models.is_empty()
                        || (!self.models.contains("none")
                            && self.account_models.contains(&t.provider))
                        || self.models.contains(&format!("{}/*", provider.id))
                        || self
                            .models
                            .contains(&format!("{}/{}", provider.id, provider.models[t.model])))
            }
            Route::Group { index, .. } => {
                let name = &gw.group_ids[index]["group/".len()..];
                if !gw.source_config.groups.contains_key(name) {
                    let members = &gw.config.groups[name];
                    let mut available = false;
                    for member in members {
                        match gw.routes[member] {
                            Route::Disabled => continue,
                            Route::Model(t) if self.allows(gw, Route::Model(t)) => available = true,
                            _ => return false,
                        }
                    }
                    return available;
                }
                if self.only_selected
                    && self.models.is_empty()
                    && gw.group_has(index, None, |t| !self.allowed_provider(t.provider))
                {
                    return false;
                }
                (self.models.is_empty()
                    || self.models.contains("group/*")
                    || self.models.contains(&gw.group_ids[index]))
                    && self.groups_available(gw, index)
            }
        }
    }
    pub(super) fn lists(&self, gw: &Gateway, route: Route) -> bool {
        self.allows(gw, route) && (!self.chat_only || self.conversational(gw, route))
    }
    // A mixed group may have a text member that this caller cannot use.
    // Only walk the graph when account grants can change the answer.
    pub(in crate::gateway) fn conversational(&self, gw: &Gateway, route: Route) -> bool {
        match route {
            Route::Model(t) => t.protocols.text && self.allowed_provider(t.provider),
            Route::Group {
                index, protocols, ..
            } => {
                protocols.text
                    && (!self.restricted_accounts()
                        || gw.group_has(index, None, |t| {
                            t.protocols.text && self.allowed_provider(t.provider)
                        }))
            }
            Route::Disabled => false,
        }
    }
    pub(super) fn quota_models(&self, gw: &Gateway) -> BTreeMap<usize, BTreeSet<usize>> {
        let mut visible = BTreeMap::<usize, BTreeSet<usize>>::new();
        let mut groups = BTreeSet::new();
        let mut stack = Vec::new();
        for route in gw.routes.values().copied() {
            if self.allows(gw, route) {
                stack.push(route);
            }
        }
        while let Some(route) = stack.pop() {
            match route {
                Route::Model(t) if self.allowed_provider(t.provider) => {
                    visible.entry(t.provider).or_default().insert(t.model);
                }
                Route::Group { index, .. } if groups.insert(index) => {
                    let name = &gw.group_ids[index]["group/".len()..];
                    stack.extend(gw.config.groups[name].iter().map(|m| gw.routes[m]));
                }
                _ => (),
            }
        }
        visible
    }
    fn groups_available(&self, gw: &Gateway, index: usize) -> bool {
        if !self.restricted_accounts() {
            return true;
        }
        gw.group_has(index, None, |t| self.allowed_provider(t.provider))
    }
    pub(super) fn group_contains(&self, gw: &Gateway, group: &str, target: super::Target) -> bool {
        let Some((_, route @ Route::Group { index, .. })) = gw.resolve(group) else {
            return false;
        };
        self.allowed_provider(target.provider)
            && self.allows(gw, *route)
            && gw.group_has(*index, None, |t| {
                t.provider == target.provider && t.model == target.model
            })
    }
    pub(super) async fn status(&self, gw: &Gateway) -> anyhow::Result<Value> {
        let updated = budget::refresh(gw, self).await?;
        let active = updated.as_deref().unwrap_or(&self.limits);
        let mut held = Vec::new();
        let models = self.visible_models(gw);
        if !models.is_empty() {
            held.push("models");
        }
        if !self.mcp.is_empty() {
            held.push("mcp");
        }
        if self.restricted_accounts() {
            held.push("accounts");
        }
        if !active.is_empty() {
            held.push("budget");
        }
        let concurrency = self.effective_cap(|k| k.max_concurrency);
        let sessions = self.effective_cap(|k| k.max_sessions);
        if concurrency.is_some() {
            held.push("concurrency");
        }
        if sessions.is_some() {
            held.push("sessions");
        }
        let limits = active.iter().map(budget::Limit::view).collect::<Vec<_>>();
        let limit = active
            .iter()
            .max_by(|a, b| a.compare(b))
            .map(budget::Limit::view);
        let mut status = json!({
            "limited":!limits.is_empty(),"limit":limit,"limits":limits,"heldTo":held,"models":models,
            "quotas":self.local_owner()||(self.quotas && !self.no_models()),"full":self.local_owner(),
            "memory":self.local_owner()||self.memory,
            "kinds":if self.chat_only{"chat"}else{"all"},"expires":self.expires.map(issue::timestamp),
            "readOnly":self.read_only,"issues":self.issues,"redact":self.redact,"masking":self.masks(gw),
            "serviceTier":self.service_tier,"routing":self.routing,
            "maxConcurrency":concurrency.unwrap_or_default(),"maxSessions":sessions.unwrap_or_default()
        });
        if !self.mcp.is_empty() {
            status
                .as_object_mut()
                .unwrap()
                .insert("mcp".into(), json!(self.mcp));
        }
        if self.quotas {
            let ids = self
                .quota_models(gw)
                .into_keys()
                .map(|i| &gw.config.providers[i].id)
                .collect::<Vec<_>>();
            status
                .as_object_mut()
                .unwrap()
                .insert("quotaProviders".into(), json!(ids));
        }
        Ok(status)
    }
}

pub(super) async fn authenticate_request(
    gw: &Arc<Gateway>,
    parts: &crate::exchange::Parts,
) -> Option<Arc<Access>> {
    let access = authenticate(gw, super::credential(&parts.headers)?).await?;
    if !access.named() && parts.source.as_ref() != Some(&super::Connection::Local) {
        return Some(
            gw.peer_access
                .get_or_init(|| Arc::new(Access::peer(&gw.config)))
                .clone(),
        );
    }
    Some(access)
}

pub(super) async fn authenticate(gw: &Arc<Gateway>, value: &[u8]) -> Option<Arc<Access>> {
    let token = &gw.token;
    if bool::from(value.ct_eq(token.value.as_bytes()))
        || token.accept_legacy
            && token
                .value
                .strip_prefix(config::GATEWAY_KEY_PREFIX)
                .is_some_and(|legacy| bool::from(value.ct_eq(legacy.as_bytes())))
    {
        static OWNER: std::sync::OnceLock<Arc<Access>> = std::sync::OnceLock::new();
        return Some(OWNER.get_or_init(Default::default).clone());
    }
    if !(8..=256).contains(&value.len()) || !value.iter().all(u8::is_ascii_graphic) {
        return None;
    }
    let digest = hex::encode(Sha256::digest(value));
    static READERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(16);
    let slot = READERS.try_acquire().ok()?;
    let queue = gw.key_queue.clone();
    let gw = gw.clone();
    queue
        .run(move || {
            let _slot = slot;
            let mut keys = load(&gw.root).ok()?;
            let index = keys
                .iter()
                .position(|k| bool::from(digest.as_bytes().ct_eq(k.digest.as_bytes())))?;
            gw.traffic.update(&keys);
            let key = keys.swap_remove(index);
            Access::resolve(&gw, key, keys).ok().map(Arc::new)
        })
        .await
        .ok()?
}
