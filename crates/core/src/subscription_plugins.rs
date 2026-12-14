//! Account-backed providers implemented by locally registered executables.

use crate::exchange::{Body, Response};
use crate::process_group::ProcessGroup;
use crate::{
    antigravity_subscription::Rejection as AntigravityRejection, catalog::ModelCatalog, config,
    config::QuotaStrategy, gateway::lanes::Choice, quota::Allowance, webchat::WebPrompt,
};
use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use courierust::courierust_http::StatusCode;
use futures_util::future::join_all;
use nextjson::{NsonDeserialize, NsonSerialize, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    env, fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, Weak},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdout, Command},
    sync::{Mutex as AsyncMutex, Semaphore},
    time::{Instant, timeout, timeout_at},
};

mod policy;
pub(crate) use policy::update_account_locked;
pub use policy::{AccountChanges, SessionPolicy, update_account};
mod registry;
pub use registry::{browse_registry, install_from_registry};

const VERSION: u32 = 1;
const MAX_ACCOUNTS: usize = 16;
const MAX_CATALOG: u64 = 1024 * 1024;
const MAX_HEADER: u64 = 4096;
const MAX_REPLY: usize = 32 * 1024 * 1024;
const INSPECT_TIMEOUT: Duration = Duration::from_secs(25);
const TURN_TIMEOUT: Duration = Duration::from_secs(300);
const LOGIN_TIMEOUT: Duration = Duration::from_secs(900);
const FRESH: Duration = Duration::from_secs(60);
const COOLDOWN: Duration = Duration::from_secs(30);
const BUSY: Duration = Duration::from_secs(1);
const SESSION_AFFINITY_LIMIT: usize = 128;

// A quota or directory read may launch both an adapter and the official CLI.
// Login and inference use their own per-account locks and never need a scan slot.
static INSPECTION_SLOTS: Semaphore = Semaphore::const_new(4);

#[derive(Clone, Copy)]
enum Operation<'a> {
    Login,
    Logout,
    Catalog,
    Inspect,
    Complete(
        AuthStamp,
        &'a crate::gateway::lanes::Lease,
        &'a str,
        crate::gateway::lanes::Scope<'a>,
    ),
}

impl Operation<'_> {
    fn command(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Logout => "logout",
            Self::Catalog | Self::Inspect => "inspect",
            Self::Complete(..) => "complete",
        }
    }
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !matches!(id, "con" | "prn" | "aux" | "nul")
        && !((id.starts_with("com") || id.starts_with("lpt"))
            && id.len() == 4
            && id.as_bytes()[3].is_ascii_digit())
}

#[derive(Clone, Debug, PartialEq, Eq, NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Manifest {
    version: u32,
    command: Vec<String>,
    accounts: Vec<Account>,
    #[njson(default)]
    text_prompt: bool,
    #[njson(default)]
    searches: bool,
    #[njson(default)]
    reset_first: bool,
    #[njson(default)]
    session_affinity: bool,
    session_policy: Option<SessionPolicy>,
    #[njson(default, alias = "maxConcurrency")]
    max_concurrency: u16,
    #[njson(default, alias = "maxAccounts")]
    max_accounts: u16,
    routing: Option<config::GroupStrategy>,
}

#[derive(Clone, Debug, PartialEq, Eq, NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Account {
    id: String,
    #[njson(default)]
    args: Vec<String>,
    #[njson(default)]
    env: Vec<String>,
    #[njson(default)]
    disabled: bool,
    max_used_percent: Option<u8>,
    #[njson(default)]
    window_caps: BTreeMap<String, u8>,
    #[njson(default)]
    excluded_models: Vec<String>,
}

impl Account {
    fn serves(&self, model: &str) -> bool {
        !self.disabled && !self.excluded_models.iter().any(|m| m == model)
    }

    fn capped_until(&self, status: &AccountStatus, model: &str, now: u64) -> Option<Duration> {
        status
            .quotas
            .iter()
            .filter(|q| {
                let cap = self
                    .window_caps
                    .get(&q.id)
                    .copied()
                    .or(self.max_used_percent)
                    .unwrap_or(100);
                q.model.as_deref().is_none_or(|id| id == model)
                    && q.reset_at.is_none_or(|end| end > now)
                    && q.remaining_percent
                        .is_some_and(|n| n <= f64::from(100 - cap))
            })
            .map(|q| {
                q.reset_at
                    .map_or(FRESH, |end| Duration::from_secs(end - now))
            })
            .max()
    }
}

impl Manifest {
    fn policy(&self) -> SessionPolicy {
        self.session_policy.unwrap_or(if self.session_affinity {
            SessionPolicy::Prefer
        } else {
            SessionPolicy::Off
        })
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let manifest: Self = nextjson::from_slice(bytes)
            .map_err(|_| anyhow::anyhow!("invalid subscription plugin manifest"))?;
        ensure!(
            manifest.version == VERSION,
            "unsupported subscription plugin version"
        );
        ensure!(
            !(manifest.text_prompt && manifest.searches),
            "hosted search requires a structured Chat adapter"
        );
        let executable = manifest.command.first().context("missing plugin command")?;
        ensure!(
            Path::new(executable).is_absolute(),
            "plugin executable must have an absolute path"
        );
        ensure!(
            !cfg!(windows)
                || Path::new(executable)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")),
            "subscription plugin requires an executable .exe on Windows"
        );
        let mut ids = BTreeSet::new();
        ensure!(
            manifest.max_concurrency <= 1000 && manifest.max_accounts <= 1000,
            "plugin concurrency and simultaneous account limits must be 0 to 1000"
        );
        ensure!(
            manifest
                .routing
                .as_ref()
                .and_then(config::GroupStrategy::builtin)
                .is_none_or(|m| m.accounts() == Some(m)),
            "invalid account routing strategy"
        );
        ensure!(
            (1..=MAX_ACCOUNTS).contains(&manifest.accounts.len())
                && manifest
                    .accounts
                    .iter()
                    .all(|a| valid_id(&a.id) && ids.insert(&a.id)),
            "expected one to sixteen unique subscription account IDs"
        );
        for account in &manifest.accounts {
            ensure!(
                account
                    .max_used_percent
                    .is_none_or(|n| (1..=100).contains(&n)),
                "account usage cap must be between 1 and 100 percent"
            );
            ensure!(
                account.window_caps.len() <= 128
                    && account
                        .window_caps
                        .iter()
                        .all(|(id, n)| valid_window_id(id) && (1..=100).contains(n)),
                "expected up to 128 named quota windows with caps between 1 and 100 percent"
            );
            ensure!(
                account
                    .excluded_models
                    .iter()
                    .all(|id| config::valid_model_id(id)),
                "invalid model exclusion"
            );
            ensure!(
                account.env.iter().all(|key| {
                    !key.is_empty()
                        && !key.as_bytes()[0].is_ascii_digit()
                        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                        && !key.to_ascii_uppercase().starts_with("CRABFORGE_")
                }),
                "invalid subscription plugin environment variable"
            );
        }
        Ok(manifest)
    }

    fn account(&self, id: &str) -> Result<&Account> {
        self.accounts
            .iter()
            .find(|a| a.id == id)
            .context("subscription account not found")
    }
}

fn manifest_path(root: &Path, plugin: &str) -> Result<PathBuf> {
    ensure!(valid_id(plugin), "invalid subscription plugin ID");
    Ok(root
        .join("subscription-plugins")
        .join(format!("{plugin}.json")))
}

pub(crate) fn has_account(root: &Path, plugin: &str, id: &str) -> Result<bool> {
    Ok(load(root, plugin)?.account(id).is_ok())
}

pub(crate) fn account_revisions(root: &Path, plugin: &str) -> Result<BTreeMap<String, String>> {
    let manifest = load(root, plugin)?;
    Ok(manifest
        .accounts
        .iter()
        .filter(|a| !a.disabled)
        .filter_map(|a| {
            let stamp = auth_stamp(&profile(root, plugin, a)).ok()?;
            Some((a.id.clone(), format!("{plugin}/{}", revision(stamp))))
        })
        .collect())
}

pub(crate) fn account_revision(root: &Path, plugin: &str, id: &str) -> Result<String> {
    let manifest = load(root, plugin)?;
    let account = manifest.account(id)?;
    ensure!(!account.disabled, "disabled subscription account");
    Ok(format!(
        "{plugin}/{}",
        revision(auth_stamp(&profile(root, plugin, account))?)
    ))
}

fn load(root: &Path, plugin: &str) -> Result<Manifest> {
    let path = manifest_path(root, plugin)?;
    let bytes = config::read_limited(&path, config::MAX_CONFIG)
        .context("subscription plugin needs to be registered on this machine")?;
    Manifest::parse(&bytes)
}

pub(crate) fn searches(root: &Path, plugin: &str) -> bool {
    plugin != "antigravity-plugin" && load(root, plugin).is_ok_and(|m| m.searches)
}

fn profile(root: &Path, plugin: &str, account: &Account) -> PathBuf {
    root.join("subscription-accounts")
        .join(plugin)
        .join(&account.id)
}

pub fn register(root: &Path, plugin: &str, source: &Path) -> Result<()> {
    let bytes = config::read_limited(source, config::MAX_CONFIG)?;
    register_manifest(root, plugin, &bytes, None)
}

fn register_manifest(
    root: &Path,
    plugin: &str,
    bytes: &[u8],
    adapter: Option<registry::InstallArtifact<'_>>,
) -> Result<()> {
    let path = manifest_path(root, plugin)?;
    let manifest = Manifest::parse(bytes)?;
    ensure!(
        plugin != "antigravity-plugin" || !manifest.searches,
        "Antigravity profiles cannot serve hosted searches"
    );
    let executable = Path::new(&manifest.command[0]);
    ensure!(
        plugin == "antigravity-plugin" || !bundled_antigravity(executable),
        "register the Antigravity profile adapter as antigravity-plugin"
    );
    if adapter
        .as_ref()
        .is_none_or(|adapter| adapter.path != executable)
    {
        ensure!(
            executable.is_file(),
            "subscription plugin executable is missing"
        );
    }
    let _lock = config::settings_lock(root)?;
    let mut registered = false;
    if adapter.is_some() {
        match config::read_limited(&path, config::MAX_CONFIG) {
            Ok(existing) => {
                ensure!(
                    Manifest::parse(&existing)? == manifest,
                    "a different plugin is already registered under this ID"
                );
                registered = true;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
    }
    let current = config::load(root)?;
    let mut settings = current.clone();
    let mut provider_exists = false;
    let mut changed = false;
    for provider in settings
        .providers
        .iter_mut()
        .filter(|p| p.subscription_plugin.as_deref() == Some(plugin))
    {
        provider_exists = true;
        changed |= provider.searches != manifest.searches;
        provider.searches = manifest.searches;
    }
    if !provider_exists {
        ensure!(
            !settings.providers.iter().any(|p| p.id == plugin),
            "provider ID already in use"
        );
        settings.providers.push(
            nextjson::from_value(json!({
                "id":plugin, "subscription_plugin":plugin, "models":[], "refresh_every":"15m", "searches":manifest.searches
            }))
            .map_err(anyhow::Error::msg)?,
        );
    }
    settings.validate()?;
    crate::gateway::keys::before_edit(root, &current, &settings)?;
    if let Some(adapter) = adapter {
        adapter.publish(root)?;
    }
    if !registered {
        fs::create_dir_all(path.parent().context("missing plugin directory")?)?;
        config::replace_contents(&path, bytes, None)?;
    } else if provider_exists && !changed {
        return Ok(());
    }
    config::write_settings(root, &settings)
}

fn valid_window_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && id.trim() == id && !id.chars().any(char::is_control)
}

#[derive(Clone, Debug, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub struct Quota {
    pub id: String,
    #[njson(skip)]
    measured: Option<crate::quota::Capacity>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub duration_seconds: Option<u64>,
    pub remaining_percent: Option<f64>,
    pub reset_at: Option<u64>,
    pub model: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub limit: Option<f64>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub expiring: Option<f64>,
}

impl Quota {
    fn span(&self) -> Option<u64> {
        self.duration_seconds.or_else(|| {
            self.id
                .split(|ch: char| !ch.is_ascii_alphanumeric())
                .any(|word| {
                    ["weekly", "week", "7d"]
                        .iter()
                        .any(|id| word.eq_ignore_ascii_case(id))
                })
                .then_some(604800)
        })
    }
}

#[derive(Clone, Debug, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub(crate) struct AccountStatus {
    pub(crate) connected: bool,
    #[njson(skip_serializing_if = "Option::is_none")]
    plan: Option<String>,
    #[njson(default)]
    pub(crate) models: Vec<String>,
    #[njson(
        default,
        alias = "modelLabels",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    model_labels: BTreeMap<String, String>,
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    rates: BTreeMap<String, crate::catalog::CreditRate>,
    #[njson(
        default,
        alias = "serviceTiers",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    service_tiers: BTreeMap<String, BTreeSet<config::ModelTier>>,
    #[njson(default)]
    pub(crate) quotas: Vec<Quota>,
}

impl AccountStatus {
    fn read(value: Value) -> Result<Self> {
        let status: Self = nextjson::from_value(value)
            .map_err(|_| anyhow::anyhow!("invalid subscription account status"))?;
        if !status.rates.is_empty()
            || !status.service_tiers.is_empty()
            || !status.model_labels.is_empty()
        {
            let listed: BTreeSet<_> = status.models.iter().collect();
            ensure!(
                status
                    .model_labels
                    .iter()
                    .all(|(id, label)| listed.contains(id) && label.len() <= 512),
                "invalid subscription model label"
            );
            ensure!(
                status
                    .service_tiers
                    .keys()
                    .all(|model| listed.contains(model)),
                "invalid subscription service tiers"
            );
            ensure!(
                status
                    .rates
                    .iter()
                    .all(|(model, rate)| listed.contains(model) && rate.valid()),
                "invalid subscription credit rate"
            );
        }
        ensure!(
            status.plan.as_deref().is_none_or(valid_window_id)
                && status
                    .models
                    .iter()
                    .all(|model| config::valid_model_id(model))
                && status.quotas.iter().all(|q| {
                    valid_window_id(&q.id)
                        && q.model.as_deref().is_none_or(config::valid_model_id)
                        && q.unit.as_deref().is_none_or(valid_window_id)
                        && q.limit.is_none_or(|n| n.is_finite() && n > 0.)
                        && q.expiring.is_none_or(|n| {
                            q.expires_at.is_some()
                                && q.limit.is_some_and(|cap| (0.0..=cap).contains(&n))
                        })
                        && q.remaining_percent
                            .is_none_or(|n| (0.0..=100.0).contains(&n))
                }),
            "invalid model or quota in subscription account status"
        );
        Ok(status)
    }

    // An Ultrafast-only account cannot serve Priority. Never upgrade a
    // request to a potentially more expensive tier to fill a gap.
    fn tier(&self, model: &str, requested: config::ModelTier) -> Option<config::ModelTier> {
        self.service_tiers
            .get(model)?
            .range(..=requested)
            .next_back()
            .copied()
    }

    fn windows<'a>(
        &'a self,
        model: &'a str,
    ) -> impl Iterator<Item = crate::quota::Window<'a>> + Clone {
        self.quotas
            .iter()
            .filter(move |q| q.model.as_deref().is_none_or(|id| id == model))
            .map(|quota| crate::quota::Window {
                left: quota.remaining_percent,
                reset: quota.reset_at,
                span: quota.span(),
                measured: quota.measured,
                limit: quota.limit,
                unit: quota.unit.as_deref(),
                expires_at: quota.expires_at,
                expiring: quota.expiring,
            })
    }

    fn allowance(&self, model: &str, now: u64) -> Allowance {
        let mut value = Allowance::from_windows(self.windows(model), now);
        value.set_plan(self.plan.as_deref());
        value
    }
}

#[derive(NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Head {
    version: u32,
    status: u16,
    sent_model: Option<String>,
    #[njson(default)]
    retryable: bool,
    retry_after: Option<u64>,
}

struct Exchange {
    _process_group: ProcessGroup,
    child: Child,
    output: BufReader<ChildStdout>,
    status: StatusCode,
    retryable: bool,
    cooldown: Option<Duration>,
    deadline: Instant,
    _account_lock: fs::File,
}

#[derive(Debug)]
enum Busy {
    Account,
    InspectionQueue,
}

impl std::fmt::Display for Busy {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Account => "subscription account already has an active operation",
            Self::InspectionQueue => "subscription account inspection queue is busy",
        })
    }
}

impl std::error::Error for Busy {}

async fn start(
    root: &Path,
    plugin: &str,
    manifest: &Manifest,
    account: &Account,
    operation: Operation<'_>,
    request: &[u8],
    deadline: Instant,
) -> Result<Exchange> {
    ensure!(deadline > Instant::now(), "subscription plugin timed out");
    let profile = std::path::absolute(config::private_subdirectories(
        root,
        &["subscription-accounts", plugin, &account.id],
    )?)?;
    let bundled_antigravity = bundled_antigravity(Path::new(&manifest.command[0]));
    ensure!(
        !matches!(operation, Operation::Complete(..))
            || (!bundled_antigravity && plugin != "antigravity-plugin"),
        "Antigravity account credentials cannot serve gateway inference. Use agy directly or configure a Gemini API endpoint."
    );
    if bundled_antigravity {
        config::private_subdirectories(&profile, &["home", ".gemini", "antigravity-cli"])?;
        config::private_subdirectories(&profile, &["workspace", ".agents", "agents", "crabforge"])?;
    }
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(profile.join(".crabforge-operation"))?;
    match lock.try_lock() {
        Ok(()) => (),
        Err(fs::TryLockError::WouldBlock) => return Err(Busy::Account.into()),
        Err(fs::TryLockError::Error(error)) => return Err(error.into()),
    }
    // Login, logout and another manifest edit may have finished while a different
    // account was being inspected. Recheck before writing a prompt to the adapter.
    if let Operation::Complete(expected, ..) = operation {
        ensure!(
            auth_stamp(&profile)? == expected && &load(root, plugin)? == manifest,
            "subscription account changed during selection"
        );
    } else if matches!(operation, Operation::Login | Operation::Logout) {
        // An adapter can change credentials and then fail, time out or be
        // cancelled. Invalidate old bindings before it can touch the profile.
        ensure!(
            &load(root, plugin)? == manifest,
            "subscription account changed during authorization"
        );
        let mut generation = [0; 16];
        getrandom::fill(&mut generation)
            .map_err(|_| anyhow::anyhow!("cannot generate account revision"))?;
        config::replace_contents(&profile.join(".crabforge-auth"), &generation, None)?;
    }
    let executable = Path::new(&manifest.command[0]);
    #[cfg(not(windows))]
    let mut command = Command::new(executable);
    #[cfg(windows)]
    let mut command = {
        // CreateProcessW needs a verbatim path when the digest directory pushes
        // the executable past the legacy MAX_PATH limit.
        let mut command = if manifest.command[0].encode_utf16().count() >= 260 {
            let path =
                fs::canonicalize(executable).context("could not resolve subscription plugin")?;
            ensure!(
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")),
                "subscription plugin requires an executable .exe on Windows"
            );
            Command::new(path)
        } else {
            Command::new(executable)
        };
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        command
    };
    command.env_clear();
    for key in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "TMPDIR",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "DISPLAY",
        "XAUTHORITY",
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
        "DBUS_SESSION_BUS_ADDRESS",
    ] {
        if let Some(value) = env::var_os(key) {
            command.env(key, value);
        }
    }
    // Keep the environment allowlist for third-party adapters. The bundled
    // executable also needs the user's transport settings on existing installs.
    if bundled_antigravity {
        for key in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "NO_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
            "no_proxy",
        ] {
            if let Some(value) = env::var_os(key) {
                command.env(key, value);
            }
        }
    }
    for key in &account.env {
        command.env_remove(key);
        if let Some(value) = env::var_os(key) {
            command.env(key, value);
        }
    }
    if matches!(operation, Operation::Catalog) {
        if plugin == "antigravity-plugin" {
            command.env("CRABFORGE_SUBSCRIPTION_MODEL_LABELS", "1");
        }
        command.env("CRABFORGE_SUBSCRIPTION_CATALOG_ONLY", "1");
    }
    command
        .args(&manifest.command[1..])
        .args(&account.args)
        .arg(operation.command())
        .current_dir(&profile)
        .env("CRABFORGE_SUBSCRIPTION_ACCOUNT", &account.id)
        .env("CRABFORGE_SUBSCRIPTION_DIRECTORY", &profile)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let (mut child, process_group) =
        ProcessGroup::spawn(&mut command).context("could not start subscription plugin")?;
    let mut input = child
        .stdin
        .take()
        .context("subscription plugin input unavailable")?;
    let mut output = BufReader::new(
        child
            .stdout
            .take()
            .context("subscription plugin output unavailable")?,
    );
    let head: Head = timeout_at(deadline, async {
        if let Operation::Complete(_, lane, model, scope) = operation {
            scope.revalidate().await?;
            lane.submit(model)?;
            scope.submitted();
        }
        input.write_all(request).await?;
        input.write_all(b"\n").await?;
        drop(input);
        let mut bytes = Vec::new();
        (&mut output)
            .take(MAX_HEADER)
            .read_until(b'\n', &mut bytes)
            .await?;
        ensure!(
            bytes.last() == Some(&b'\n'),
            "missing or oversized subscription plugin response header"
        );
        nextjson::from_slice(&bytes)
            .map_err(|_| anyhow::anyhow!("invalid subscription plugin response header"))
    })
    .await
    .context("subscription plugin timed out")??;
    ensure!(
        head.version == VERSION,
        "unsupported subscription plugin response version"
    );
    ensure!(
        (100..=999).contains(&head.status),
        "invalid subscription plugin status"
    );
    let status = StatusCode::from_u16(head.status);
    if (status.is_success() || !head.retryable)
        && let Operation::Complete(_, _, model, scope) = operation
        && let Some(name) = head.sent_model.as_deref()
        && (name != model || scope.has_wire_override())
        && config::valid_model_id(name)
        && !name.chars().any(char::is_whitespace)
        && !name.contains('*')
    {
        scope.sent_model(name);
    }
    ensure!(
        status == StatusCode::OK || status.is_client_error() || status.is_server_error(),
        "invalid subscription plugin status"
    );
    let can_pause = matches!(head.status, 401 | 403 | 429 | 503);
    let cooldown = (can_pause && (head.retryable || head.retry_after.is_some())).then(|| {
        head.retry_after
            .map_or(COOLDOWN, |s| Duration::from_secs(s.clamp(1, 86400)))
    });
    Ok(Exchange {
        _process_group: process_group,
        _account_lock: lock,
        child,
        output,
        status,
        retryable: head.retryable && (can_pause || status == StatusCode::BAD_REQUEST),
        cooldown,
        deadline,
    })
}

async fn control(
    root: &Path,
    plugin: &str,
    manifest: &Manifest,
    a: &Account,
    operation: Operation<'_>,
) -> Result<Value> {
    let limit = if matches!(operation, Operation::Login) {
        LOGIN_TIMEOUT
    } else {
        INSPECT_TIMEOUT
    };
    let mut exchange = start(
        root,
        plugin,
        manifest,
        a,
        operation,
        b"{}",
        Instant::now() + limit,
    )
    .await?;
    if exchange.status != StatusCode::OK {
        let status = exchange.status.as_u16();
        if let Some(error) = exchange.antigravity_rejection().await {
            return Err(error.into());
        }
        anyhow::bail!("subscription plugin {}: HTTP {status}", operation.command());
    }
    let mut body = Vec::new();
    timeout_at(exchange.deadline, async {
        (&mut exchange.output)
            .take(MAX_CATALOG + 1)
            .read_to_end(&mut body)
            .await?;
        ensure!(
            body.len() as u64 <= MAX_CATALOG,
            "subscription account response too large"
        );
        ensure!(
            exchange.child.wait().await?.success(),
            "subscription plugin exited unsuccessfully"
        );
        Ok::<_, anyhow::Error>(())
    })
    .await
    .context("subscription account response timed out")??;
    nextjson::from_slice(&body)
        .map_err(|_| anyhow::anyhow!("invalid subscription account response"))
}

fn bundled_antigravity(path: &Path) -> bool {
    path.file_stem()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("crabforge-antigravity"))
}

pub async fn authorize(root: &Path, plugin: &str, account: &str, sign_in: bool) -> Result<()> {
    let manifest = load(root, plugin)?;
    let account = manifest.account(account)?;
    ensure!(
        !sign_in || !account.disabled,
        "subscription account is disabled"
    );
    let operation = if sign_in {
        Operation::Login
    } else {
        Operation::Logout
    };
    control(root, plugin, &manifest, account, operation).await?;
    Ok(())
}

async fn inspect(
    root: &Path,
    plugin: &str,
    manifest: &Manifest,
    account: &Account,
    operation: Operation<'_>,
) -> Result<AccountStatus> {
    let _slot = timeout(INSPECT_TIMEOUT, INSPECTION_SLOTS.acquire())
        .await
        .map_err(|_| Busy::InspectionQueue)??;
    AccountStatus::read(control(root, plugin, manifest, account, operation).await?)
}

pub async fn accounts(root: &Path, plugin: &str) -> Result<Value> {
    let manifest = load(root, plugin)?;
    let rows = join_all(manifest.accounts.iter().map(|account| async {
        let (status, error) = if account.disabled {
            (None, None)
        } else {
            match inspect(root, plugin, &manifest, account, Operation::Inspect).await {
                Ok(status) => (Some(status), None),
                Err(error) => (None, Some(error.to_string())),
            }
        };
        json!({"id":account.id, "disabled":account.disabled, "status":status, "error":error,
            "max_used_percent":account.max_used_percent.unwrap_or(100), "excluded_models":account.excluded_models,
            "window_caps":account.window_caps,
            "session_policy":manifest.policy(), "routing":manifest.routing})
    }))
    .await;
    Ok(json!(rows))
}

pub(crate) async fn models(root: &Path, plugin: &str) -> Result<ModelCatalog> {
    let manifest = load(root, plugin)?;
    let results = join_all(
        manifest
            .accounts
            .iter()
            .filter(|a| !a.disabled)
            .map(|account| inspect(root, plugin, &manifest, account, Operation::Catalog)),
    )
    .await;
    let partial = results.iter().any(Result::is_err);
    if partial
        && results.iter().all(Result::is_err)
        && let Some(error) = results
            .iter()
            .filter_map(|result| result.as_ref().err())
            .find_map(|error| error.downcast_ref::<AntigravityRejection>())
    {
        return Err((*error).into());
    }
    ensure!(
        results.is_empty() || results.iter().any(Result::is_ok),
        "subscription plugin account directories are unavailable"
    );
    // Only publish a plan rate when every eligible account agrees. A missing
    // or conflicting reading must not make a paid model look free.
    let mut models = BTreeMap::new();
    let mut labels = BTreeMap::new();
    let mut offers = BTreeMap::<String, BTreeSet<config::ModelTier>>::new();
    for (account, status) in manifest
        .accounts
        .iter()
        .filter(|a| !a.disabled)
        .zip(results)
        .filter_map(|(account, status)| Some((account, status.ok()?)))
        .filter(|(_, s)| s.connected)
    {
        for id in status.models.into_iter().filter(|id| account.serves(id)) {
            if plugin == "antigravity-plugin" {
                // Mixing labels from unrelated account menus can invert the
                // meaning of a selector. Use only unanimous labels.
                let label = status.model_labels.get(&id).cloned();
                labels
                    .entry(id.clone())
                    .and_modify(|prior| {
                        if *prior != label {
                            *prior = None;
                        }
                    })
                    .or_insert(label);
            }
            if !manifest.text_prompt
                && let Some(tiers) = status.service_tiers.get(&id)
            {
                offers.entry(id.clone()).or_default().extend(tiers);
            }
            let rate = status.rates.get(&id).copied();
            models
                .entry(id)
                .and_modify(|old| {
                    if *old != rate {
                        *old = None;
                    }
                })
                .or_insert(rate);
        }
    }
    let mut catalog = ModelCatalog {
        partial,
        antigravity_labels: labels
            .into_iter()
            .filter_map(|(id, label)| Some((id, label?)))
            .collect(),
        ..Default::default()
    };
    for (model, rate) in models {
        if let Some(tiers) = offers.remove(&model)
            && !tiers.is_empty()
        {
            catalog.model_service_tiers.insert(
                model.clone(),
                tiers
                    .into_iter()
                    .map(|t| crate::catalog::ServiceTier::named(t.id()))
                    .collect(),
            );
        }
        if !partial && let Some(rate) = rate {
            if rate.rate == 0. {
                catalog.free_models.insert(model.clone());
            }
            catalog
                .catalog_specs
                .entry(model.clone())
                .or_default()
                .credits = Some(Box::new(rate));
        }
        catalog.models.push(model);
    }
    Ok(catalog)
}

pub fn refresh_registered_providers(root: &Path, plugin: &str) -> Result<Vec<String>> {
    Ok(config::load(root)?
        .providers
        .into_iter()
        .filter(|p| p.subscription_plugin.as_deref() == Some(plugin))
        .map(|p| p.id)
        .collect())
}

#[derive(Default)]
pub(crate) struct Pool(Mutex<BTreeMap<String, CachedPlugin>>);

struct CachedPlugin {
    manifest: Manifest,
    accounts: AccountReadings,
    affinity: SessionAffinity,
    used: Instant,
}

type SessionKey = (String, String, String, String);
type AccountReadings = Vec<Arc<AsyncMutex<Reading>>>;
type SessionAffinity = Arc<Mutex<Sessions>>;
const SESSION_RECENCY: Duration = Duration::from_secs(30 * 60);

#[derive(Default)]
struct Sessions {
    bindings: VecDeque<Binding>,
    selecting: BTreeMap<SessionKey, Weak<()>>,
    probes: BTreeMap<String, crate::quota::Probes>,
}

impl Sessions {
    // A guard lives only through account selection and publication of the binding.
    // A dropped/cancelled request automatically releases it.
    fn reserve(&mut self, key: &SessionKey) -> Option<Arc<()>> {
        self.selecting.retain(|_, guard| guard.strong_count() != 0);
        if self.selecting.contains_key(key) {
            return None;
        }
        let guard = Arc::new(());
        self.selecting.insert(key.clone(), Arc::downgrade(&guard));
        Some(guard)
    }
}

struct Binding {
    attempt: u64,
    key: SessionKey,
    account: Weak<AsyncMutex<Reading>>,
    identity: Weak<crate::quota::Recent>,
    used: Instant,
    cache: Arc<CacheActivity>,
}

pub(crate) struct PendingBinding {
    affinity: SessionAffinity,
    key: SessionKey,
    account: Weak<AsyncMutex<Reading>>,
    identity: Weak<crate::quota::Recent>,
    cache: Arc<CacheActivity>,
    _reservation: Option<Arc<()>>,
}

impl PendingBinding {
    pub(crate) fn answered(&self, attempt: u64) {
        let mut sessions = self.affinity.lock().unwrap_or_else(|e| e.into_inner());
        let bindings = &mut sessions.bindings;
        if bindings
            .iter()
            .any(|b| b.key == self.key && b.attempt > attempt)
        {
            return;
        }
        bindings.retain(|b| b.key != self.key);
        if bindings.len() >= SESSION_AFFINITY_LIMIT {
            bindings.pop_front();
        }
        bindings.push_back(Binding {
            attempt,
            key: self.key.clone(),
            account: self.account.clone(),
            identity: self.identity.clone(),
            used: Instant::now(),
            cache: self.cache.clone(),
        });
    }
}

// A new response gets a private counter so late usage from an older stream cannot
// change the decision for the last turn. A missing report keeps only an in-flight turn.
#[derive(Default)]
pub(crate) struct CacheActivity(std::sync::atomic::AtomicU8);

impl CacheActivity {
    pub(crate) fn cacheable(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Relaxed) == 1
    }

    pub(crate) fn record(&self, usage: Option<crate::usage::Tokens>) {
        let cacheable = usage.is_some_and(|tokens| {
            tokens.cache_read.saturating_add(tokens.cache_write) >= 1024
                || (tokens.cache_read == 0
                    && tokens.cache_write == 0
                    && tokens.input.unwrap_or(0) >= 1024)
        });
        self.0.store(
            if cacheable { 1 } else { 2 },
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}

impl Binding {
    fn prefers(&self, policy: SessionPolicy) -> bool {
        policy != SessionPolicy::Auto
            || (self.used.elapsed() < Duration::from_secs(300)
                && self.cache.0.load(std::sync::atomic::Ordering::Relaxed) != 2)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct GroupChoice<'a> {
    pub policy: config::GroupAffinity,
    pub session: &'a str,
    pub preferred: bool,
    pub account: Option<&'a Weak<crate::quota::Recent>>,
}

#[derive(Clone, Copy)]
pub(crate) struct Selection<'a> {
    pub orders: &'a crate::routing_plugins::Orders<'a>,
    pub tier: Option<config::ModelTier>,
    pub free_model: bool,
    pub provider: &'a str,
    pub grants: Option<&'a BTreeMap<String, String>>,
    pub pin: Option<&'a str>,
    pub client: &'a str,
    pub session: Option<&'a str>,
    pub affinity: Option<GroupChoice<'a>>,
    pub strategy: Option<QuotaStrategy>,
    pub retained: Option<&'a crate::quota::drain::Pick>,
}

// Selection owns only identities and a strict-session reservation. No
// inspection mutex or adapter process lock is held during a capacity wait.
pub(crate) struct Prepared {
    pub lanes: Vec<Choice>,
    pub drain: bool,
    prepared_at: Instant,
    manifest: Manifest,
    accounts: Vec<(usize, Arc<AsyncMutex<Reading>>, Weak<crate::quota::Recent>)>,
    session: Option<SessionKey>,
    policy: SessionPolicy,
    affinity: SessionAffinity,
    reservation: Option<Arc<()>>,
    constrained: bool,
    status: StatusCode,
    retry_after: Option<u64>,
    rejection: Option<AntigravityRejection>,
}

impl Prepared {
    pub(crate) fn text_prompt(&self) -> bool {
        self.manifest.text_prompt
    }

    pub(crate) fn searches(&self) -> bool {
        self.manifest.searches
    }

    pub(crate) fn defaults(&self) -> (u16, u16) {
        (self.manifest.max_concurrency, self.manifest.max_accounts)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Ranking<'a> {
    pub orders: &'a crate::routing_plugins::Orders<'a>,
    pub plugin_group: bool,
    pub free: &'a [bool],
    pub strategy: QuotaStrategy,
    pub pin: Option<&'a str>,
    pub grants: Option<&'a BTreeMap<String, String>>,
    pub retained: Option<&'a crate::quota::drain::Pick>,
    pub provider: &'a str,
}

#[derive(Default, Clone)]
pub(crate) struct Rating {
    pub seat: Option<Box<crate::routing_plugins::Seat>>,
    pub allowance: Allowance,
    pub retained: bool,
    pub seconds: Option<f64>,
}

impl Rating {
    fn resting(&self) -> bool {
        self.seat.as_ref().is_some_and(|seat| seat.resting)
    }
}

pub(crate) type AuthStamp = Option<([u8; 16], SystemTime)>;

fn revision(auth: AuthStamp) -> String {
    auth.map(|(bytes, ts)| {
        format!(
            "{}-{}",
            hex::encode(bytes),
            ts.duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos()
        )
    })
    .unwrap_or_default()
}

fn auth_stamp(directory: &Path) -> Result<AuthStamp> {
    use std::io::Read;
    let mut file = match fs::File::open(directory.join(".crabforge-auth")) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let metadata = file.metadata()?;
    let mut generation = [0; 16];
    // Older gateways used an empty marker and its modification time alone.
    if metadata.len() != 0 {
        ensure!(
            metadata.len() == 16,
            "invalid subscription account revision"
        );
        file.read_exact(&mut generation)?;
    }
    Ok(Some((generation, metadata.modified()?)))
}

#[derive(Default)]
struct Reading {
    recent: Arc<crate::quota::Recent>,
    meter: Arc<crate::quota::Meter>,
    speeds: BTreeMap<String, Arc<crate::quota::Speed>>,
    status: Option<AccountStatus>,
    rejection: Option<AntigravityRejection>,
    auth: AuthStamp,
    inspected_at: Option<Instant>,
    refresh_at: Option<Instant>,
    pause: Option<(Instant, StatusCode)>,
    model_pauses: BTreeMap<String, (Instant, StatusCode)>,
}

struct Eligible<'a> {
    seat: Option<Box<crate::routing_plugins::Seat>>,
    tier: Option<config::ModelTier>,
    index: usize,
    account: &'a Account,
    state: &'a Arc<AsyncMutex<Reading>>,
    allowance: Allowance,
    identity: Weak<crate::quota::Recent>,
    seconds: Option<f64>,
}

enum Availability<'a> {
    Ready(Eligible<'a>),
    Paused(Duration, StatusCode),
    Cooling(
        Instant,
        StatusCode,
        Weak<crate::quota::Recent>,
        Option<Box<crate::routing_plugins::Seat>>,
    ),
    Rejected(AntigravityRejection),
}

impl Reading {
    fn seat(
        &self,
        provider: &str,
        account: &Account,
        model: &str,
        allowance: Allowance,
        now: u64,
    ) -> Box<crate::routing_plugins::Seat> {
        let mut seat = crate::routing_plugins::Seat::new(
            format!("{provider}@{}", account.id),
            true,
            allowance,
        );
        seat.revision = self.auth;
        seat.resting = self
            .model_pauses
            .get(model)
            .is_some_and(|(until, _)| *until > Instant::now());
        if let Some(status) = &self.status {
            seat.windows(status.windows(model), now);
        }
        Box::new(seat)
    }

    fn speed(&mut self, model: &str) -> Arc<crate::quota::Speed> {
        if let Some(value) = self.speeds.get(model) {
            return value.clone();
        }
        if self.speeds.len() >= 128 {
            let now = Instant::now();
            self.speeds.retain(|_, s| s.seconds(now).is_some());
            if self.speeds.len() >= 128 {
                self.speeds.pop_first();
            }
        }
        self.speeds.entry(model.to_owned()).or_default().clone()
    }

    fn permitted(&self, grants: Option<&BTreeMap<String, String>>, plugin: &str, id: &str) -> bool {
        grants.is_none_or(|g| {
            g.get(id)
                .is_some_and(|v| *v == format!("{plugin}/{}", revision(self.auth)))
        })
    }

    fn check_identity(&mut self, root: &Path, plugin: &str, account: &Account) -> Result<()> {
        let auth = auth_stamp(&profile(root, plugin, account))?;
        if self.auth != auth {
            *self = Self {
                auth,
                ..Default::default()
            };
        }
        Ok(())
    }

    async fn refresh(
        &mut self,
        root: &Path,
        plugin: &str,
        manifest: &Manifest,
        account: &Account,
    ) -> Result<(), Busy> {
        if self.refresh_at.is_some_and(|at| at > Instant::now()) {
            return Ok(());
        }
        self.rejection = None;
        self.status = match inspect(root, plugin, manifest, account, Operation::Inspect).await {
            Ok(status) => Some(status),
            Err(error) => match error.downcast::<Busy>() {
                Ok(busy) => return Err(busy),
                Err(error) => {
                    self.rejection = error.downcast_ref::<AntigravityRejection>().copied();
                    None
                }
            },
        };
        let now = unix_seconds();
        if let Some(status) = self.status.as_mut().filter(|s| s.connected) {
            for q in &mut status.quotas {
                q.measured = self.meter.sample(
                    q.span(),
                    q.reset_at,
                    q.model.as_deref(),
                    q.remaining_percent,
                    now,
                );
            }
        }
        let delay = self.status.as_ref().map_or(COOLDOWN, |status| {
            status
                .quotas
                .iter()
                .flat_map(|q| [q.reset_at, q.expires_at])
                .flatten()
                .filter(|t| *t > now)
                .map(|reset| Duration::from_secs(reset - now))
                .fold(FRESH, Duration::min)
        });
        let inspected_at = Instant::now();
        self.inspected_at = Some(inspected_at);
        self.refresh_at = Some(inspected_at + delay);
        Ok(())
    }

    fn pause_for(&mut self, model: &str) -> Option<(Instant, StatusCode)> {
        let now = Instant::now();
        self.model_pauses.retain(|_, (until, _)| *until > now);
        self.pause
            .filter(|(until, _)| *until > now)
            .or_else(|| self.model_pauses.get(model).copied())
    }

    fn pause(&mut self, model: &str, status: StatusCode, delay: Duration) {
        let until = Instant::now() + delay;
        if status == StatusCode::TOO_MANY_REQUESTS {
            self.model_pauses.insert(model.to_owned(), (until, status));
        } else {
            self.pause = Some((until, status));
        }
        self.refresh_at = None;
    }
}

pub(crate) enum Answer {
    Capacity(crate::gateway::lanes::Refusal),
    Reply(Response, Option<crate::quota::Measurement>),
    Rejected(StatusCode, String),
    AntigravityRejected {
        rejection: AntigravityRejection,
        before_submit: bool,
    },
    Unavailable {
        status: StatusCode,
        retry_after: Option<u64>,
    },
}

#[derive(Clone)]
pub(crate) struct ServedBy {
    pub lane: Arc<crate::gateway::lanes::Lease>,
    pub account: String,
    pub revision: String,
    pub recent: Arc<crate::quota::Recent>,
    pub speed: Option<Arc<crate::quota::Speed>>,
    pub binding: Option<Arc<PendingBinding>>,
}

impl Exchange {
    async fn antigravity_rejection(mut self) -> Option<AntigravityRejection> {
        if self.status != StatusCode::BAD_REQUEST {
            return None;
        }
        let mut body = Vec::new();
        let limit = self.deadline.min(Instant::now() + Duration::from_secs(2));
        match timeout_at(
            limit,
            (&mut self.output)
                .take(MAX_HEADER + 1)
                .read_to_end(&mut body),
        )
        .await
        {
            Ok(Ok(size)) if size as u64 <= MAX_HEADER => (),
            _ => return None,
        }
        match nextjson::from_slice::<Value>(&body)
            .ok()?
            .pointer("/error/code")?
            .as_str()?
        {
            "antigravity_unsupported_location" => Some(AntigravityRejection::UnsupportedLocation),
            "antigravity_invalid_argument" => Some(AntigravityRejection::InvalidArgument),
            _ => None,
        }
    }
}

pub(crate) struct AccountView {
    pub id: String,
    pub revision: Option<String>,
    pub enabled: bool,
    pub status: Option<AccountStatus>,
}

impl Pool {
    pub(crate) async fn directory_filtered(
        &self,
        root: &Path,
        plugin: &str,
        kept: bool,
        only: Option<&str>,
        grants: Option<&BTreeMap<String, String>>,
    ) -> Result<Vec<AccountView>> {
        let manifest = load(root, plugin)?;
        let (readings, _) = self.readings(plugin, &manifest);
        let rows = join_all(
            manifest
                .accounts
                .iter()
                .zip(&readings)
                .filter(|(account, _)| {
                    only.is_none_or(|id| id == account.id)
                        && grants.is_none_or(|g| g.contains_key(&account.id))
                })
                .map(|(account, state)| {
                    let manifest = &manifest;
                    async move {
                        let mut row = AccountView {
                            id: account.id.clone(),
                            revision: None,
                            enabled: !account.disabled,
                            status: None,
                        };
                        if account.disabled {
                            return row;
                        }
                        // An account-window budget has its own deadline and needs
                        // the refresh already in progress. A directory listing
                        // can skip a busy row without blocking unrelated accounts.
                        let mut reading = if only.is_some() && !kept {
                            state.lock().await
                        } else if let Ok(reading) = state.try_lock() {
                            reading
                        } else {
                            return row;
                        };
                        if reading.check_identity(root, plugin, account).is_err() {
                            return row;
                        }
                        if !reading.permitted(grants, plugin, &account.id) {
                            return row;
                        }
                        row.revision = Some(revision(reading.auth));
                        if !kept
                            && reading
                                .refresh(root, plugin, manifest, account)
                                .await
                                .is_err()
                        {
                            return row;
                        }
                        if only.is_some()
                            && (reading.check_identity(root, plugin, account).is_err()
                                || !reading.permitted(grants, plugin, &account.id))
                        {
                            row.revision = None;
                            return row;
                        }
                        if reading.refresh_at.is_some_and(|at| at > Instant::now())
                            && let Some(status) = &reading.status
                        {
                            let mut view = status.clone();
                            view.models.retain(|id| account.serves(id));
                            view.model_labels.retain(|id, _| account.serves(id));
                            view.rates.retain(|id, _| account.serves(id));
                            view.service_tiers.retain(|id, _| account.serves(id));
                            row.status = Some(view);
                        }
                        row
                    }
                }),
        )
        .await;
        Ok(rows)
    }
    fn readings(&self, plugin: &str, manifest: &Manifest) -> (AccountReadings, SessionAffinity) {
        let mut cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
        cache.retain(|_, v| {
            v.used.elapsed() < SESSION_RECENCY
                || v.accounts.iter().any(|account| {
                    account.try_lock().map_or(true, |cached| {
                        let now = Instant::now();
                        cached.pause.is_some_and(|(until, _)| until > now)
                            || cached.model_pauses.values().any(|(until, _)| *until > now)
                    })
                })
        });
        let state = cache
            .entry(plugin.to_owned())
            .or_insert_with(|| CachedPlugin {
                manifest: manifest.clone(),
                accounts: Vec::new(),
                affinity: Arc::default(),
                used: Instant::now(),
            });
        if state.manifest != *manifest || state.accounts.is_empty() {
            let same_command = state.manifest.command == manifest.command;
            state.accounts = manifest
                .accounts
                .iter()
                .map(|account| {
                    state
                        .manifest
                        .accounts
                        .iter()
                        .zip(&state.accounts)
                        .find(|(old, _)| {
                            same_command
                                && old.id == account.id
                                && old.args == account.args
                                && old.env == account.env
                        })
                        .map(|(_, reading)| Arc::clone(reading))
                        .unwrap_or_default()
                })
                .collect();
            if manifest.policy() == SessionPolicy::Off {
                state.affinity = Arc::default();
            }
            state.manifest = manifest.clone();
        }
        state.used = Instant::now();
        (state.accounts.clone(), state.affinity.clone())
    }

    /// Inspect each enabled account at most once, even when the group advertises
    /// several models from this adapter. The inference path shares these readings.
    pub(crate) async fn allowances(
        &self,
        root: &Path,
        plugin: &str,
        models: &[&str],
        ranking: Ranking<'_>,
    ) -> Result<Vec<Rating>> {
        let Ranking {
            orders,
            plugin_group,
            free,
            strategy,
            pin,
            grants,
            retained,
            provider,
        } = ranking;
        let manifest = load(root, plugin)?;
        // Rank a provider by the account its own policy would use. A group
        // still compares the resulting readings using the group's strategy.
        let plugin_order = manifest
            .routing
            .as_ref()
            .and_then(config::GroupStrategy::plugin);
        let strategy = manifest
            .routing
            .as_ref()
            .and_then(config::GroupStrategy::builtin)
            .unwrap_or(strategy);
        let (readings, _) = self.readings(plugin, &manifest);
        let mut accounts = join_all(manifest.accounts.iter().zip(&readings).map(|(a, state)| {
            let manifest = &manifest;
            async move {
                if a.disabled
                    || pin.is_some_and(|id| id != a.id)
                    || grants.is_some_and(|g| !g.contains_key(&a.id))
                {
                    return None;
                }
                let mut cached = state.try_lock().ok()?;
                cached.check_identity(root, plugin, a).ok()?;
                if !cached.permitted(grants, plugin, &a.id) {
                    return None;
                }
                let checked = Instant::now();
                if cached.pause.is_some_and(|(until, _)| until > checked) {
                    return None;
                }
                cached.model_pauses.retain(|_, (until, _)| *until > checked);
                let custom = plugin_group || plugin_order.is_some();
                let ready = models
                    .iter()
                    .any(|m| a.serves(m) && !cached.model_pauses.contains_key(*m));
                if !ready && !custom {
                    return None;
                }
                if ready && (plugin_order.is_some() || strategy != QuotaStrategy::Fast) {
                    cached.refresh(root, plugin, manifest, a).await.ok()?;
                }
                let status = cached.status.as_ref().filter(|s| s.connected)?;
                let listed: BTreeSet<_> = status.models.iter().map(String::as_str).collect();
                let now = unix_seconds();
                Some(
                    models
                        .iter()
                        .zip(free)
                        .map(|(&model, &free_model)| {
                            (a.serves(model)
                                && listed.contains(model)
                                && (!custom || a.capped_until(status, model, now).is_none())
                                && (custom || !cached.model_pauses.contains_key(model)))
                            .then(|| {
                                let mut value = status.allowance(model, now);
                                value.free |= free_model;
                                if a.capped_until(status, model, now).is_some() {
                                    value.remaining = Some(0.0);
                                }
                                value.recent = cached.recent.at(Instant::now());
                                Rating {
                                    seat: custom
                                        .then(|| cached.seat(provider, a, model, value, now)),
                                    allowance: value,
                                    retained: (strategy == QuotaStrategy::Drain
                                        || value.remaining != Some(0.0))
                                        && retained
                                            .filter(|p| p.matches(provider, model))
                                            .and_then(|p| p.account())
                                            .is_some_and(|id| {
                                                id.ptr_eq(&Arc::downgrade(&cached.recent))
                                            }),
                                    seconds: cached
                                        .speeds
                                        .get(model)
                                        .and_then(|s| s.seconds(Instant::now())),
                                }
                            })
                        })
                        .collect::<Vec<_>>(),
                )
            }
        }))
        .await;
        if let Some(strategy) = plugin_order {
            let mut heads = Vec::with_capacity(models.len());
            for (i, model) in models.iter().enumerate() {
                let mut ratings = accounts
                    .iter_mut()
                    .filter_map(|ratings| ratings.as_mut()?[i].take())
                    .collect::<Vec<_>>();
                if ratings.len() < 2 {
                    heads.push(
                        ratings
                            .pop()
                            .filter(|r| plugin_group || !r.resting())
                            .unwrap_or_default(),
                    );
                    continue;
                }
                if ratings.iter().all(Rating::resting) {
                    heads.push(if plugin_group {
                        ratings.swap_remove(0)
                    } else {
                        Rating::default()
                    });
                    continue;
                }
                let mut seats = Vec::with_capacity(ratings.len());
                ratings.retain_mut(|r| {
                    let ready = !r.resting();
                    seats.push(if plugin_group && ready {
                        r.seat.as_deref().expect("account strategy seat").clone()
                    } else {
                        *r.seat.take().expect("account strategy seat")
                    });
                    ready
                });
                let head = orders
                    .accounts(strategy, provider, model, seats)
                    .await
                    .map_or(0, |order| order[0]);
                heads.push(ratings.swap_remove(head));
            }
            return Ok(heads);
        }
        let mut best: Vec<Option<Rating>> = vec![None; models.len()];
        for account in accounts.into_iter().flatten() {
            for (allowance, best) in account.into_iter().zip(&mut best) {
                let Some(rating) = allowance else { continue };
                let retained = rating.retained || best.as_ref().is_some_and(|r| r.retained);
                if best.as_ref().is_none_or(|old| {
                    if rating.resting() != old.resting() {
                        !rating.resting()
                    } else if strategy != QuotaStrategy::Drain && rating.retained != old.retained {
                        rating.retained
                    } else if strategy == QuotaStrategy::Fast {
                        rating.seconds.unwrap_or(f64::INFINITY)
                            < old.seconds.unwrap_or(f64::INFINITY)
                    } else {
                        rating.allowance.compare(old.allowance, strategy).is_lt()
                    }
                }) {
                    *best = Some(rating);
                }
                if strategy == QuotaStrategy::Drain
                    && let Some(best) = best
                {
                    best.retained = retained;
                }
            }
        }
        Ok(best.into_iter().map(Option::unwrap_or_default).collect())
    }

    pub(crate) async fn prepare(
        &self,
        root: &Path,
        plugin: &str,
        model: &str,
        selection: Selection<'_>,
    ) -> Result<Box<Prepared>, (StatusCode, String)> {
        let manifest =
            load(root, plugin).map_err(|e| (StatusCode::BAD_GATEWAY, format!("{e:#}")))?;
        if let Some(pin) = selection.pin
            && !manifest.account(pin).is_ok_and(|a| a.serves(model))
        {
            return Err((
                StatusCode::FORBIDDEN,
                "account is disabled, unknown or excluded from this model".into(),
            ));
        }
        let (readings, affinity) = self.readings(plugin, &manifest);
        use config::GroupAffinity;
        let group = selection
            .affinity
            .filter(|_| manifest.policy() != SessionPolicy::Strict);
        let policy = match group.map(|g| g.policy) {
            None => manifest.policy(),
            Some(GroupAffinity::Off) => SessionPolicy::Off,
            Some(GroupAffinity::Turn | GroupAffinity::Auto) => SessionPolicy::Prefer,
            Some(GroupAffinity::Session) => SessionPolicy::Session,
            Some(GroupAffinity::Strict) => SessionPolicy::Strict,
        };
        let required = selection
            .affinity
            .filter(|g| g.policy == GroupAffinity::Strict && g.preferred);
        if required.is_some_and(|g| g.account.is_none()) {
            return Err((
                StatusCode::SERVICE_UNAVAILABLE,
                "the session's subscription identity has changed".into(),
            ));
        }
        let plugin_order = manifest
            .routing
            .as_ref()
            .and_then(config::GroupStrategy::plugin);
        let strategy = match &manifest.routing {
            Some(mode) => mode.builtin(),
            None => selection.strategy.and_then(QuotaStrategy::accounts),
        };
        let session = group
            .map(|g| g.session)
            .or(selection.session)
            .filter(|_| policy != SessionPolicy::Off)
            .map(|id| {
                (
                    selection.provider.to_owned(),
                    model.to_owned(),
                    selection.client.to_owned(),
                    id.to_owned(),
                )
            });
        let reservation =
            if let Some(key) = session.as_ref().filter(|_| policy == SessionPolicy::Strict) {
                let Some(guard) = affinity
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .reserve(key)
                else {
                    return Err((
                        StatusCode::SERVICE_UNAVAILABLE,
                        "subscription session already has a pending turn".into(),
                    ));
                };
                Some(guard)
            } else {
                None
            };
        let mut loads = BTreeMap::new();
        let preferred = session.as_ref().and_then(|key| {
            let mut sessions = affinity.lock().unwrap_or_else(|error| error.into_inner());
            let bindings = &mut sessions.bindings;
            while bindings
                .front()
                .is_some_and(|b| b.used.elapsed() >= SESSION_RECENCY)
            {
                bindings.pop_front();
            }
            if policy != SessionPolicy::Strict {
                bindings
                    .retain(|b| b.account.strong_count() != 0 && b.identity.strong_count() != 0);
            }
            let preferred = bindings
                .iter()
                .find(|b| &b.key == key && b.prefers(policy) && group.is_none_or(|g| g.preferred));
            if preferred.is_none()
                && plugin_order.is_none()
                && matches!(policy, SessionPolicy::Session | SessionPolicy::Strict)
                && !matches!(
                    strategy,
                    Some(
                        QuotaStrategy::Fast
                            | QuotaStrategy::PaceDrain
                            | QuotaStrategy::Drain
                            | QuotaStrategy::Expiring
                    )
                )
            {
                for b in bindings.iter().filter(|b| {
                    b.used.elapsed() < SESSION_RECENCY
                        && b.key.0 == selection.provider
                        && b.key.1 == model
                }) {
                    *loads.entry(b.account.as_ptr() as usize).or_insert(0usize) += 1;
                }
            }
            preferred.map(|b| (b.account.clone(), b.identity.clone()))
        });
        let bound = policy == SessionPolicy::Strict && preferred.is_some();
        let is_preferred = |account| {
            preferred
                .as_ref()
                .is_some_and(|(saved, _)| saved.ptr_eq(&Arc::downgrade(account)))
        };
        let mut retry_after = None;
        let mut candidates = Vec::new();
        let results = join_all(manifest.accounts.iter().zip(&readings).enumerate().map(
            |(index, (a, state))| {
                let manifest = &manifest;
                let preferred = &preferred;
                async move {
                    if selection.pin.is_some_and(|id| id != a.id)
                        || selection.grants.is_some_and(|g| !g.contains_key(&a.id))
                        || !a.serves(model)
                        || (bound && !is_preferred(state))
                    {
                        return None;
                    }
                    let busy = || Some(Availability::Paused(BUSY, StatusCode::SERVICE_UNAVAILABLE));
                    let Ok(mut cached) = state.try_lock() else {
                        return busy();
                    };
                    cached.check_identity(root, plugin, a).ok()?;
                    if !cached.permitted(selection.grants, plugin, &a.id) {
                        return None;
                    }
                    if required
                        .and_then(|g| g.account)
                        .is_some_and(|identity| !identity.ptr_eq(&Arc::downgrade(&cached.recent)))
                    {
                        return None;
                    }
                    if bound
                        && preferred
                            .as_ref()
                            .is_some_and(|(_, old)| !old.ptr_eq(&Arc::downgrade(&cached.recent)))
                    {
                        return None;
                    }
                    if let Some((until, status)) = cached.pause_for(model) {
                        if status == StatusCode::BAD_REQUEST {
                            return Some(Availability::Rejected(
                                AntigravityRejection::UnsupportedLocation,
                            ));
                        }
                        // Do not inspect a suspended account. Only expose a
                        // cached, authorized model-specific rate limit.
                        let seat = plugin_order.and_then(|_| {
                            let info = cached.status.as_ref()?;
                            let now = unix_seconds();
                            if status != StatusCode::TOO_MANY_REQUESTS
                                || !info.connected
                                || !info.models.iter().any(|m| m == model)
                                || a.capped_until(info, model, now).is_some()
                            {
                                return None;
                            }
                            let mut value = info.allowance(model, now);
                            value.recent = cached.recent.at(Instant::now());
                            let mut seat = cached.seat(selection.provider, a, model, value, now);
                            seat.resting = true;
                            Some(seat)
                        });
                        return Some(Availability::Cooling(
                            until,
                            status,
                            Arc::downgrade(&cached.recent),
                            seat,
                        ));
                    }
                    if let Err(reason) = cached.refresh(root, plugin, manifest, a).await {
                        // An active adapter can outlive the reading. Keep the
                        // account in contention, then refresh before submission.
                        if !matches!(reason, Busy::Account) || cached.status.is_none() {
                            return busy();
                        }
                    }
                    let now = unix_seconds();
                    let allowance = match &cached.status {
                        Some(status)
                            if !status.connected || !status.models.iter().any(|m| m == model) =>
                        {
                            return None;
                        }
                        Some(status) => {
                            if let Some(delay) = a.capped_until(status, model, now) {
                                return Some(Availability::Paused(
                                    delay,
                                    StatusCode::TOO_MANY_REQUESTS,
                                ));
                            }
                            let mut value = status.allowance(model, now);
                            value.free |= selection.free_model;
                            value.recent = cached.recent.at(Instant::now());
                            value
                        }
                        None => return cached.rejection.map(Availability::Rejected),
                    };
                    Some(Availability::Ready(Eligible {
                        seat: plugin_order
                            .map(|_| cached.seat(selection.provider, a, model, allowance, now)),
                        tier: selection
                            .tier
                            .filter(|_| !manifest.text_prompt)
                            .and_then(|requested| cached.status.as_ref()?.tier(model, requested)),
                        index,
                        account: a,
                        state,
                        allowance,
                        identity: Arc::downgrade(&cached.recent),
                        seconds: cached
                            .speeds
                            .get(model)
                            .and_then(|s| s.seconds(Instant::now())),
                    }))
                }
            },
        ))
        .await;
        let mut status = StatusCode::SERVICE_UNAVAILABLE;
        let mut rejection = None;
        let mut cooling = Vec::new();
        let mut seats = Vec::new();
        for (index, result) in results.into_iter().enumerate() {
            let Some(result) = result else { continue };
            let (pause, code) = match result {
                Availability::Ready(mut candidate) => {
                    if let Some(seat) = candidate.seat.take() {
                        seats.push(*seat);
                    }
                    candidates.push(candidate);
                    continue;
                }
                Availability::Rejected(error) => {
                    rejection.get_or_insert(error);
                    continue;
                }
                Availability::Paused(pause, code) => (pause, code),
                Availability::Cooling(until, code, identity, seat) => {
                    if let Some(seat) = seat {
                        seats.push(*seat);
                    }
                    cooling.push((index, until, identity));
                    (until.saturating_duration_since(Instant::now()), code)
                }
            };
            let seconds = pause
                .as_secs()
                .saturating_add(u64::from(pause.subsec_nanos() != 0));
            if retry_after.is_none_or(|old| seconds < old) {
                retry_after = Some(seconds);
                status = code;
            }
        }
        if let Some(mode) = plugin_order
            && seats.len() > 1
            && !candidates.is_empty()
            && let Some(order) = selection
                .orders
                .accounts(mode, selection.provider, model, seats)
                .await
        {
            crate::routing_plugins::apply(&mut candidates, &order);
        }
        let drain = strategy.is_some_and(QuotaStrategy::drains) && selection.pin.is_none();
        let retained = if drain {
            selection
                .retained
                .filter(|p| p.matches(selection.provider, model))
                .and_then(|p| p.account())
        } else {
            None
        };
        if strategy == Some(QuotaStrategy::Drain) {
            crate::quota::drain::order(
                &mut candidates,
                |c| retained.is_some_and(|id| id.ptr_eq(&c.identity)),
                |c| c.allowance.remaining == Some(0.0),
            );
        }
        if strategy.is_some_and(QuotaStrategy::by_pace) {
            let top = candidates
                .iter()
                .map(|a| a.allowance)
                .filter(|a| a.band() < 2)
                .map(Allowance::pace)
                .fold(0.0, f64::max);
            for candidate in &mut candidates {
                candidate.allowance.pace_band(top);
            }
        }
        let sticky = |candidate: &Eligible| {
            (preferred
                .as_ref()
                .is_some_and(|(_, identity)| identity.ptr_eq(&candidate.identity))
                || group
                    .filter(|g| g.preferred)
                    .and_then(|g| g.account)
                    .is_some_and(|a| a.ptr_eq(&candidate.identity)))
                && (strategy.is_none() || candidate.allowance.remaining.is_none_or(|n| n > 2.0))
        };
        if strategy == Some(QuotaStrategy::Fast) && candidates.len() > 1 {
            let best = candidates
                .iter()
                .filter_map(|c| c.seconds)
                .fold(f64::INFINITY, f64::min);
            let unknown = candidates.iter().filter(|c| c.seconds.is_none()).count();
            let probe = if unknown > 0 && !candidates.iter().any(sticky) {
                let mut sessions = affinity.lock().unwrap_or_else(|e| e.into_inner());
                if sessions.probes.len() >= 128 && !sessions.probes.contains_key(model) {
                    sessions.probes.pop_first();
                }
                sessions
                    .probes
                    .entry(model.to_owned())
                    .or_default()
                    .choose(unknown, best.is_finite())
            } else {
                None
            };
            let mut unseen = 0;
            for candidate in &mut candidates {
                let mut seconds = crate::quota::speed_rank(candidate.seconds, best);
                if candidate.seconds.is_none() {
                    if probe == Some(unseen) {
                        seconds = -1.;
                    }
                    unseen += 1;
                }
                candidate.seconds = Some(seconds);
            }
        }
        candidates.sort_by(|a, b| {
            let preference = sticky(b).cmp(&sticky(a)).then_with(|| b.tier.cmp(&a.tier));
            if plugin_order.is_some() || strategy == Some(QuotaStrategy::Drain) {
                return preference;
            }
            let draining = |c: &Eligible| {
                c.allowance.remaining != Some(0.0)
                    && retained.is_some_and(|id| id.ptr_eq(&c.identity))
            };
            let load = |state: &Arc<AsyncMutex<Reading>>, value: Allowance| {
                if loads.is_empty() {
                    0
                } else if value.remaining.is_some_and(|n| n <= 10.0) {
                    usize::MAX
                } else {
                    loads
                        .get(&(Arc::as_ptr(state) as usize))
                        .copied()
                        .unwrap_or_default()
                }
            };
            preference
                .then_with(|| draining(b).cmp(&draining(a)))
                .then_with(|| load(a.state, a.allowance).cmp(&load(b.state, b.allowance)))
                .then_with(|| {
                    if strategy == Some(QuotaStrategy::Fast) {
                        a.seconds
                            .partial_cmp(&b.seconds)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    } else if let Some(mode) = strategy {
                        a.allowance.compare(b.allowance, mode)
                    } else if manifest.reset_first {
                        a.allowance
                            .reset
                            .unwrap_or(u64::MAX)
                            .cmp(&b.allowance.reset.unwrap_or(u64::MAX))
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
                .then_with(|| {
                    if matches!(
                        strategy,
                        Some(QuotaStrategy::Fast | QuotaStrategy::Expiring)
                    ) {
                        return std::cmp::Ordering::Equal;
                    }
                    b.allowance
                        .remaining
                        .unwrap_or(-1.0)
                        .total_cmp(&a.allowance.remaining.unwrap_or(-1.0))
                })
        });
        let lane = |a: &Account| format!("{}@{}", selection.provider, a.id);
        let mut lanes = candidates
            .iter()
            .map(|c| Choice::new(lane(c.account)))
            .collect::<Vec<_>>();
        let mut accounts = candidates
            .into_iter()
            .map(|c| (c.index, c.state.clone(), c.identity))
            .collect::<Vec<_>>();
        // Recovered accounts yield to the ranked choices. Their identity,
        // fresh reading and model eligibility are checked again at dispatch.
        for (index, until, identity) in cooling {
            lanes.push(Choice::paused(lane(&manifest.accounts[index]), until));
            accounts.push((index, readings[index].clone(), identity));
        }
        Ok(Box::new(Prepared {
            lanes,
            accounts,
            prepared_at: Instant::now(),
            drain,
            manifest,
            session,
            policy,
            affinity,
            reservation,
            constrained: bound || required.is_some() || selection.pin.is_some(),
            status,
            retry_after,
            rejection,
        }))
    }
}

impl Prepared {
    pub(crate) async fn answer(
        self,
        scope: crate::gateway::lanes::Scope<'_>,
        provider: &config::Provider,
        (listed, model): (&str, &str),
        request: &[u8],
        stream: bool,
        mut grant: Option<(usize, Arc<crate::gateway::lanes::Lease>)>,
    ) -> Result<Answer> {
        let root = scope.root();
        let plugin = provider
            .subscription_plugin
            .as_deref()
            .expect("subscription plugin route");
        let Self {
            mut lanes,
            accounts: mut candidates,
            prepared_at,
            manifest,
            session,
            policy,
            affinity,
            reservation,
            constrained,
            mut status,
            mut retry_after,
            mut rejection,
            ..
        } = self;
        let mut deadline = Instant::now() + TURN_TIMEOUT;
        let rewritten;
        let (request, stream, decode_tools) = if manifest.text_prompt {
            let Ok(prompt) = WebPrompt::parse(request) else {
                return Ok(Answer::Rejected(
                    StatusCode::BAD_REQUEST,
                    "invalid subscription prompt".into(),
                ));
            };
            let Ok(text) = prompt.text(None) else {
                return Ok(Answer::Rejected(
                    StatusCode::BAD_REQUEST,
                    "subscription prompt exceeds its size limit".into(),
                ));
            };
            let decode_tools = prompt.has_tools();
            let stream = stream && !decode_tools;
            let body = json!({"model":model,"messages":[{"role":"user","content":text}],
                "stream":stream,"reasoning_effort":prompt.reasoning_effort()});
            rewritten = nextjson::to_vec(&body).map_err(anyhow::Error::msg)?;
            (rewritten.as_slice(), stream, decode_tools.then_some(prompt))
        } else {
            (request, stream, None)
        };
        while !candidates.is_empty() {
            let (chosen, lane) = if let Some(choice) = grant.take() {
                choice
            } else if lanes.iter().all(Choice::account_paused) {
                break;
            } else {
                match scope.take(&lanes).await {
                    Ok(choice) => {
                        deadline += Duration::from_millis(choice.1.queued_ms);
                        choice
                    }
                    Err(reason) => return Ok(Answer::Capacity(reason)),
                }
            };
            lanes.remove(chosen);
            let (index, state, identity) = candidates.remove(chosen);
            let account = &manifest.accounts[index];
            let Ok(mut cached) = state.try_lock() else {
                retry_after = Some(BUSY.as_secs());
                status = StatusCode::SERVICE_UNAVAILABLE;
                continue;
            };
            if let Some((until, code)) = cached.pause_for(model) {
                if code == StatusCode::BAD_REQUEST {
                    rejection = Some(AntigravityRejection::UnsupportedLocation);
                    continue;
                }
                let seconds = until
                    .saturating_duration_since(Instant::now())
                    .as_secs()
                    .saturating_add(1);
                if retry_after.is_none_or(|old| seconds < old) {
                    retry_after = Some(seconds);
                    status = code;
                }
                continue;
            }
            if !identity.ptr_eq(&Arc::downgrade(&cached.recent)) {
                continue;
            }
            if lane.queued_ms > 0 || cached.refresh_at.is_none_or(|at| at <= Instant::now()) {
                cached.check_identity(root, plugin, account)?;
                // A queued request can outlive an account's tier or selector.
                // Share newer inspections across turns already in the queue.
                if lane.queued_ms > 0
                    && (matches!(scope.tier(), Some("priority" | "ultrafast"))
                        || provider.antigravity_selectors())
                    && cached.inspected_at.is_none_or(|at| at <= prepared_at)
                {
                    cached.refresh_at = None;
                }
                if !identity.ptr_eq(&Arc::downgrade(&cached.recent))
                    || cached
                        .refresh(root, plugin, &manifest, account)
                        .await
                        .is_err()
                {
                    continue;
                }
            }
            if !cached.status.as_ref().is_some_and(|s| {
                s.connected
                    && s.models.iter().any(|m| m == model)
                    && account.capped_until(s, model, unix_seconds()).is_none()
            }) {
                continue;
            }
            let measurement = cached.meter.begin(model);
            let auth = cached.auth;
            let tier = match scope.tier() {
                Some(speed @ ("priority" | "ultrafast")) => config::ModelTier::parse(speed)?
                    .and_then(|requested| cached.status.as_ref()?.tier(model, requested))
                    .map(config::ModelTier::id),
                other => other,
            };
            // The operation lock protects the profile. Other turns must be
            // able to read this account and queue while we await headers.
            drop(cached);
            // The catalog is a union. A pinned, busy or newly refreshed
            // account can offer a lower tier than the selected route.
            let adjusted;
            let request = if tier != scope.tier() {
                let mut body: Value = nextjson::from_slice(request).map_err(anyhow::Error::msg)?;
                let fields = body
                    .as_object_mut()
                    .context("invalid subscription request")?;
                if let Some(tier) = tier {
                    fields.insert("service_tier".into(), tier.into());
                } else {
                    fields.remove("service_tier");
                }
                adjusted = nextjson::to_vec(&body).map_err(anyhow::Error::msg)?;
                adjusted.as_slice()
            } else {
                request
            };
            let exchange = match start(
                root,
                plugin,
                &manifest,
                account,
                Operation::Complete(auth, &lane, listed, scope.with_tier(tier)),
                request,
                deadline,
            )
            .await
            {
                Ok(exchange) => exchange,
                Err(error) if error.is::<crate::gateway::lanes::Refusal>() => {
                    if let Some(m) = measurement {
                        m.rejected();
                    }
                    return Ok(Answer::Capacity(error.downcast()?));
                }
                Err(error) if error.is::<Busy>() => {
                    if let Some(m) = measurement {
                        m.rejected();
                    }
                    retry_after = Some(BUSY.as_secs());
                    status = StatusCode::SERVICE_UNAVAILABLE;
                    continue;
                }
                Err(error) => return Err(error),
            };
            let mut cached = state.lock().await;
            if let Some(delay) = exchange.cooldown {
                cached.pause(model, exchange.status, delay);
            }
            if exchange.retryable
                && let Some(delay) = exchange.cooldown
            {
                if let Some(m) = measurement {
                    m.rejected();
                }
                let seconds = delay.as_secs();
                if retry_after.is_none_or(|old| seconds < old) {
                    retry_after = Some(seconds);
                    status = exchange.status;
                }
            } else if exchange.status == StatusCode::OK {
                let recent = cached.recent.clone();
                let speed = stream.then(|| cached.speed(model));
                let revision = revision(cached.auth);
                recent.add(1);
                drop(cached);
                let mut response = if let Some(prompt) = decode_tools {
                    let body = complete_json(exchange).await?;
                    let usage = crate::usage::tokens::AdapterUsage::read(&body);
                    let decoded = body
                        .pointer("/choices/0/message/content")
                        .and_then(Value::as_str)
                        .filter(|_| !usage.failed())
                        .context("subscription plugin returned no tool turn text")
                        .and_then(|text| prompt.decode_reply(text))
                        .and_then(|(message, finish)| prompt.response(message, finish));
                    let mut response = decoded.unwrap_or_else(|_| {
                        crate::gateway::failure(
                            StatusCode::BAD_GATEWAY,
                            "invalid subscription tool reply",
                        )
                    });
                    response.meta.usage = Some(usage);
                    response
                } else {
                    reply(exchange, stream).await?
                };
                let binding = session.map(|key| {
                    let cache = Arc::new(CacheActivity::default());
                    if policy == SessionPolicy::Auto {
                        response.meta.cache = Some(cache.clone());
                    }
                    Arc::new(PendingBinding {
                        key,
                        affinity,
                        account: Arc::downgrade(&state),
                        identity: Arc::downgrade(&recent),
                        cache,
                        _reservation: reservation,
                    })
                });
                response.meta.served = Some(ServedBy {
                    lane,
                    account: account.id.clone(),
                    speed,
                    binding,
                    revision,
                    recent,
                });
                return Ok(Answer::Reply(response, measurement));
            } else {
                // An error after submission must not replay this request on another account.
                let status = exchange.status;
                let retryable = exchange.retryable;
                if retryable && let Some(m) = measurement {
                    m.rejected();
                }
                if let Some(error) = exchange.antigravity_rejection().await {
                    if error == AntigravityRejection::UnsupportedLocation {
                        // Regional eligibility is account-wide. Auth changes invalidate the reading.
                        cached.pause(model, StatusCode::BAD_REQUEST, COOLDOWN);
                        if retryable {
                            rejection = Some(error);
                            continue;
                        }
                    }
                    return Ok(Answer::AntigravityRejected {
                        rejection: error,
                        before_submit: false,
                    });
                }
                return Ok(Answer::Rejected(
                    status,
                    "subscription plugin rejected the request".into(),
                ));
            }
        }
        if constrained {
            return Ok(Answer::Rejected(
                status,
                "the session's subscription account is unavailable".into(),
            ));
        }
        if retry_after.is_none()
            && let Some(error) = rejection
        {
            return Ok(Answer::AntigravityRejected {
                rejection: error,
                before_submit: true,
            });
        }
        Ok(Answer::Unavailable {
            status,
            // Long reset windows stay in the pool. Agent clients can immediately
            // continue their own model fallback chain.
            retry_after: retry_after.filter(|seconds| *seconds <= COOLDOWN.as_secs()),
        })
    }
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

async fn complete_json(mut exchange: Exchange) -> Result<Value> {
    let mut bytes = Vec::new();
    timeout_at(exchange.deadline, async {
        (&mut exchange.output)
            .take(MAX_REPLY as u64 + 1)
            .read_to_end(&mut bytes)
            .await?;
        ensure!(
            bytes.len() <= MAX_REPLY,
            "subscription plugin reply too large"
        );
        ensure!(
            exchange.child.wait().await?.success(),
            "subscription plugin exited unsuccessfully"
        );
        Ok::<_, anyhow::Error>(())
    })
    .await
    .context("subscription reply timed out")??;
    nextjson::from_slice(&bytes).map_err(|_| anyhow::anyhow!("invalid subscription JSON reply"))
}

async fn reply(exchange: Exchange, stream: bool) -> Result<Response> {
    if !stream {
        let body = complete_json(exchange).await?;
        ensure!(body.is_object(), "invalid subscription JSON reply");
        return Ok(crate::exchange::reply(
            "application/json",
            Body::from(nextjson::to_vec(&body).map_err(anyhow::Error::msg)?),
        ));
    }
    let output = async_stream::try_stream! {
        let mut exchange = exchange;
        let mut size = 0;
        let mut buffer = vec![0; 16 * 1024];
        let mut parser = crate::translate::sse::Parser::default();
        let mut done = false;
        loop {
            let read = timeout_at(exchange.deadline, exchange.output.read(&mut buffer)).await
                .map_err(io::Error::other)??;
            if read == 0 {
                break;
            }
            size += read;
            if size > MAX_REPLY {
                Err(io::Error::other("subscription plugin reply too large"))?;
            }
            for &byte in &buffer[..read] {
                if let Some((_, data)) = parser.push(byte).map_err(io::Error::other)? {
                    done = data.trim() == "[DONE]";
                }
            }
            yield Bytes::copy_from_slice(&buffer[..read]);
        }
        let status = timeout_at(exchange.deadline, exchange.child.wait()).await.map_err(io::Error::other)??;
        parser.finish().map_err(io::Error::other)?;
        if !status.success() || !done {
            Err(io::Error::other("subscription plugin did not complete its reply"))?;
        }
    };
    let output = futures_util::StreamExt::map(output, |chunk: io::Result<Bytes>| chunk);
    Ok(crate::exchange::reply(
        "text/event-stream",
        Body::from_stream(output),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn account_state_follows_the_profile_through_manifest_edits() -> Result<()> {
        let pool = Pool::default();
        let mut manifest = Manifest::parse(
            json!({"version":1,"command":[env::current_exe()?.to_string_lossy()],
            "session_affinity":true,"accounts":[{"id":"work"},{"id":"home"}]})
            .to_string()
            .as_bytes(),
        )?;
        let (first, affinity) = pool.readings("adapter", &manifest);
        first[0]
            .lock()
            .await
            .pause("m", StatusCode::TOO_MANY_REQUESTS, COOLDOWN);
        let key = ("p".into(), "m".into(), "client".into(), "s".into());
        let identity = Arc::downgrade(&first[0].lock().await.recent);
        affinity.lock().unwrap().bindings.push_back(Binding {
            attempt: 1,
            key,
            account: Arc::downgrade(&first[0]),
            identity,
            used: Instant::now(),
            cache: Arc::default(),
        });
        manifest.accounts.reverse();
        manifest.reset_first = true;
        let (reordered, affinity) = pool.readings("adapter", &manifest);
        assert!(reordered[0].lock().await.pause_for("m").is_none());
        assert!(reordered[1].lock().await.pause_for("m").is_some());
        let preferred = affinity.lock().unwrap().bindings[0]
            .account
            .upgrade()
            .unwrap();
        assert!(Arc::ptr_eq(&preferred, &reordered[1]));
        manifest.accounts[1].args.push("new-profile".into());
        let (replaced, _) = pool.readings("adapter", &manifest);
        assert!(replaced[1].lock().await.pause_for("m").is_none());
        assert!(
            !replaced
                .iter()
                .any(|account| Arc::ptr_eq(account, &preferred))
        );
        Ok(())
    }

    #[test]
    fn model_rate_limit_does_not_pause_or_replace_another_model() {
        let mut cached = Reading::default();
        let delay = Duration::from_secs(20_000);
        cached.pause("claude", StatusCode::TOO_MANY_REQUESTS, delay);
        assert_eq!(cached.pause_for("gemini"), None);
        cached.pause("gemini", StatusCode::TOO_MANY_REQUESTS, COOLDOWN);
        let (claude, _) = cached.pause_for("claude").unwrap();
        let (gemini, _) = cached.pause_for("gemini").unwrap();
        assert!(claude > gemini);
        cached.pause("gemini", StatusCode::UNAUTHORIZED, COOLDOWN);
        assert_eq!(
            cached.pause_for("claude").unwrap().1,
            StatusCode::UNAUTHORIZED
        );
        cached.pause("gemini", StatusCode::BAD_REQUEST, COOLDOWN);
        assert_eq!(
            cached.pause_for("claude").unwrap().1,
            StatusCode::BAD_REQUEST
        );
    }

    #[test]
    fn registration_creates_provider_before_account_has_a_catalog() -> Result<()> {
        let root = tempfile::tempdir()?;
        let manifest = root.path().join("local.json");
        fs::write(
            &manifest,
            json!({
                "version":1, "command":[env::current_exe()?.to_string_lossy()],
                "accounts":[{"id":"main"}]
            })
            .to_string(),
        )?;
        register(root.path(), "example", &manifest)?;
        let settings = config::load(root.path())?;
        let provider = &settings.providers[0];
        assert_eq!(provider.subscription_plugin.as_deref(), Some("example"));
        assert!(provider.models.is_empty());
        Ok(())
    }

    #[test]
    fn pace_uses_only_matching_units_and_unexpired_credit_tranches() -> Result<()> {
        let status = AccountStatus::read(json!({"connected":true,"quotas":[
            {"id":"month","model":"early","duration_seconds":2592000,"remaining_percent":100,"reset_at":2419200,"limit":500,"expiring":70,"expires_at":50400},
            {"id":"plan","model":"later","duration_seconds":2592000,"remaining_percent":80,"reset_at":36000,"limit":500,"expiring":300,"expires_at":360000},
            {"id":"month","model":"unknown-amount","remaining_percent":50,"reset_at":604800,"expires_at":7200},
            {"id":"weekly","model":"limited","remaining_percent":60,"reset_at":360000,"limit":1000,"unit":"credits"},
            {"id":"short","model":"limited","duration_seconds":18000,"remaining_percent":12,"reset_at":16200,"limit":100,"unit":"credits"},
            {"id":"rate","model":"limited","duration_seconds":60,"remaining_percent":40,"reset_at":60}
        ]}))?;
        let check = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} != {b}");
        check(status.allowance("early", 0).pace(), 1.0);
        check(status.allowance("later", 0).pace(), 2.0);
        check(status.allowance("unknown-amount", 0).pace(), 25.0);
        check(status.allowance("early", 50400).pace(), 100.0 / 658.0);
        check(status.allowance("limited", 0).pace(), 12.0 / 10.0 / 4.5);
        let mut different = status.clone();
        different.quotas[4].unit = Some("tokens".into());
        check(different.allowance("limited", 0).pace(), 12.0 / 7.0 / 4.5);
        different.quotas[4].unit = Some("credits".into());
        different.quotas[4].limit = Some(10.0);
        check(different.allowance("limited", 0).pace(), 12.0 / 7.0 / 4.5);
        for invalid in [
            json!({"id":"bad","limit":0}),
            json!({"id":"bad","expiring":1,"limit":2}),
            json!({"id":"bad","expiring":3,"limit":2,"expires_at":42}),
        ] {
            assert!(AccountStatus::read(json!({"connected":true,"quotas":[invalid]})).is_err());
        }
        Ok(())
    }

    #[test]
    fn quota_uses_the_lowest_applicable_unexpired_window() -> Result<()> {
        let status =
            AccountStatus::read(json!({"connected": true, "models": ["a", "b"], "quotas": [
                {"id":"old", "remaining_percent":0, "reset_at":100},
                {"id":"model", "remaining_percent":24, "model":"a"},
                {"id":"unknown"},
                {"id":"monthly", "remaining_percent":70}
            ]}))?;
        assert_eq!(status.allowance("a", 99).remaining, Some(0.0));
        assert_eq!(status.allowance("a", 100).remaining, Some(24.0));
        assert_eq!(status.allowance("b", 100).remaining, Some(70.0));
        Ok(())
    }
}
