//! Account-backed providers implemented by locally registered executables.

use crate::process_group::ProcessGroup;
use crate::{
    antigravity_subscription::Rejection as AntigravityRejection, catalog::ModelCatalog, config,
    webchat::WebPrompt,
};
use anyhow::{Context, Result, ensure};
use axum_core::{body::Body, response::Response};
use bytes::Bytes;
use futures_util::future::join_all;
use http::{StatusCode, header};
use nextjson::{NsonDeserialize, NsonSerialize, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    env, fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdout, Command},
    sync::Mutex as AsyncMutex,
    time::{Instant, timeout_at},
};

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

#[derive(Clone, Copy)]
enum Operation {
    Login,
    Logout,
    Catalog,
    Inspect,
    Complete,
}

impl Operation {
    fn command(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Logout => "logout",
            Self::Catalog | Self::Inspect => "inspect",
            Self::Complete => "complete",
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
    reset_first: bool,
    #[njson(default)]
    session_affinity: bool,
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
}

impl Manifest {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let manifest: Self = nextjson::from_slice(bytes)
            .map_err(|_| anyhow::anyhow!("invalid subscription plugin manifest"))?;
        ensure!(
            manifest.version == VERSION,
            "unsupported subscription plugin version"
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
            (1..=MAX_ACCOUNTS).contains(&manifest.accounts.len())
                && manifest
                    .accounts
                    .iter()
                    .all(|a| valid_id(&a.id) && ids.insert(&a.id)),
            "expected one to sixteen unique subscription account IDs"
        );
        for account in &manifest.accounts {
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

fn load(root: &Path, plugin: &str) -> Result<Manifest> {
    let path = manifest_path(root, plugin)?;
    let bytes = config::read_limited(&path, config::MAX_CONFIG)
        .context("subscription plugin needs to be registered on this machine")?;
    Manifest::parse(&bytes)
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
    let executable = Path::new(&manifest.command[0]);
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
    let mut settings = config::load(root)?;
    let provider_exists = settings
        .providers
        .iter()
        .any(|p| p.subscription_plugin.as_deref() == Some(plugin));
    if !provider_exists {
        ensure!(
            !settings.providers.iter().any(|p| p.id == plugin),
            "provider ID already in use"
        );
        settings.providers.push(
            nextjson::from_value(json!({
                "id":plugin, "subscription_plugin":plugin, "models":[], "refresh_every":"15m"
            }))
            .map_err(anyhow::Error::msg)?,
        );
    }
    settings.validate()?;
    if let Some(adapter) = adapter {
        adapter.publish(root)?;
    }
    if !registered {
        fs::create_dir_all(path.parent().context("missing plugin directory")?)?;
        config::replace_contents(&path, bytes, None)?;
    } else if provider_exists {
        return Ok(());
    }
    config::write_settings(root, &settings)
}

#[derive(Clone, Debug, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub struct Quota {
    pub id: String,
    pub remaining_percent: Option<f64>,
    pub reset_at: Option<u64>,
    pub model: Option<String>,
}

#[derive(Clone, Debug, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
struct AccountStatus {
    connected: bool,
    #[njson(default)]
    models: Vec<String>,
    #[njson(default)]
    quotas: Vec<Quota>,
}

impl AccountStatus {
    fn read(value: Value) -> Result<Self> {
        let status: Self = nextjson::from_value(value)
            .map_err(|_| anyhow::anyhow!("invalid subscription account status"))?;
        ensure!(
            status
                .models
                .iter()
                .all(|model| config::valid_model_id(model))
                && status.quotas.iter().all(|q| {
                    q.model.as_deref().is_none_or(config::valid_model_id)
                        && q.remaining_percent
                            .is_none_or(|n| (0.0..=100.0).contains(&n))
                }),
            "invalid model or quota in subscription account status"
        );
        Ok(status)
    }

    fn remaining(&self, model: &str, now: u64) -> Option<f64> {
        self.quotas
            .iter()
            .filter(|q| q.model.as_deref().is_none_or(|id| id == model))
            .filter(|q| q.reset_at.is_none_or(|reset| reset > now))
            .filter_map(|q| q.remaining_percent)
            .reduce(f64::min)
    }

    fn next_reset(&self, model: &str, now: u64) -> Option<u64> {
        self.quotas
            .iter()
            .filter(|q| q.model.as_deref().is_none_or(|id| id == model))
            .filter(|q| q.remaining_percent.is_some_and(|remaining| remaining > 0.0))
            .filter_map(|q| q.reset_at.filter(|reset| *reset > now))
            .min()
    }
}

#[derive(NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Head {
    version: u32,
    status: u16,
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
struct AccountInUse;

impl std::fmt::Display for AccountInUse {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("subscription account already has an active operation")
    }
}

impl std::error::Error for AccountInUse {}

async fn start(
    root: &Path,
    plugin: &str,
    manifest: &Manifest,
    account: &Account,
    operation: Operation,
    request: &[u8],
    deadline: Instant,
) -> Result<Exchange> {
    ensure!(deadline > Instant::now(), "subscription plugin timed out");
    let profile = std::path::absolute(config::private_subdirectories(
        root,
        &["subscription-accounts", plugin, &account.id],
    )?)?;
    let bundled_antigravity = plugin == "antigravity-plugin"
        && Path::new(&manifest.command[0])
            .file_stem()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("crabforge-antigravity"));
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
        Err(fs::TryLockError::WouldBlock) => return Err(AccountInUse.into()),
        Err(fs::TryLockError::Error(error)) => return Err(error.into()),
    }
    let mut command = Command::new(&manifest.command[0]);
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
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
    let status = StatusCode::from_u16(head.status)?;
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
    operation: Operation,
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
    let result = nextjson::from_slice(&body)
        .map_err(|_| anyhow::anyhow!("invalid subscription account response"))?;
    if matches!(operation, Operation::Login | Operation::Logout) {
        config::replace_contents(&profile(root, plugin, a).join(".crabforge-auth"), b"", None)?;
    }
    Ok(result)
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
    operation: Operation,
) -> Result<AccountStatus> {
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
        json!({"id":account.id, "disabled":account.disabled, "status":status, "error":error})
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
    let models: BTreeSet<_> = results
        .into_iter()
        .flatten()
        .filter(|s| s.connected)
        .flat_map(|s| s.models)
        .collect();
    Ok(ModelCatalog {
        models: models.into_iter().collect(),
        partial,
        ..Default::default()
    })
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
type SessionAffinity = Arc<Mutex<VecDeque<(SessionKey, usize)>>>;

pub(crate) struct SessionScope<'a> {
    pub provider: &'a str,
    pub client: &'a str,
    pub id: &'a str,
}

#[derive(Default)]
struct Reading {
    status: Option<AccountStatus>,
    rejection: Option<AntigravityRejection>,
    auth_modified: Option<SystemTime>,
    refresh_at: Option<Instant>,
    pause: Option<(Instant, StatusCode)>,
    model_pauses: BTreeMap<String, (Instant, StatusCode)>,
}

impl Reading {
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
    Reply(Response),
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

impl Pool {
    fn readings(&self, plugin: &str, manifest: &Manifest) -> (AccountReadings, SessionAffinity) {
        let mut cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
        cache.retain(|_, v| {
            v.used.elapsed() < LOGIN_TIMEOUT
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
            state.manifest = manifest.clone();
            state.accounts = manifest.accounts.iter().map(|_| Arc::default()).collect();
            state.affinity = Arc::default();
        }
        state.used = Instant::now();
        (state.accounts.clone(), state.affinity.clone())
    }

    pub(crate) async fn answer(
        &self,
        root: &Path,
        plugin: &str,
        model: &str,
        request: &[u8],
        stream: bool,
        session: Option<SessionScope<'_>>,
    ) -> Result<Answer> {
        let manifest = load(root, plugin)?;
        let deadline = Instant::now() + TURN_TIMEOUT;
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
        let (readings, affinity) = self.readings(plugin, &manifest);
        let session = session
            .filter(|_| manifest.session_affinity)
            .map(|session| {
                (
                    session.provider.to_owned(),
                    model.to_owned(),
                    session.client.to_owned(),
                    session.id.to_owned(),
                )
            });
        let preferred = session.as_ref().and_then(|key| {
            affinity
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .iter()
                .find(|(existing, _)| existing == key)
                .map(|(_, index)| *index)
        });
        let mut retry_after = None;
        let mut candidates = Vec::new();
        let results = join_all(manifest.accounts.iter().zip(&readings).map(|(a, state)| {
            let manifest = &manifest;
            async move {
                if a.disabled {
                    return None;
                }
                let busy = || {
                    Some(Ok((
                        a,
                        state,
                        (None, None),
                        Some((BUSY, StatusCode::SERVICE_UNAVAILABLE)),
                    )))
                };
                let Ok(mut cached) = state.try_lock() else {
                    return busy();
                };
                let modified = fs::metadata(profile(root, plugin, a).join(".crabforge-auth"))
                    .and_then(|m| m.modified())
                    .ok();
                if cached.auth_modified != modified {
                    *cached = Reading {
                        auth_modified: modified,
                        ..Default::default()
                    };
                }
                if let Some((until, status)) = cached.pause_for(model) {
                    if status == StatusCode::BAD_REQUEST {
                        return Some(Err(AntigravityRejection::UnsupportedLocation));
                    }
                    return Some(Ok((
                        a,
                        state,
                        (None, None),
                        Some((until.saturating_duration_since(Instant::now()), status)),
                    )));
                }
                if cached.refresh_at.is_none_or(|at| at <= Instant::now()) {
                    cached.rejection = None;
                    cached.status =
                        match inspect(root, plugin, manifest, a, Operation::Inspect).await {
                            Ok(status) => Some(status),
                            Err(error) if error.is::<AccountInUse>() => return busy(),
                            Err(error) => {
                                cached.rejection =
                                    error.downcast_ref::<AntigravityRejection>().copied();
                                None
                            }
                        };
                    let now = unix_seconds();
                    let delay = cached.status.as_ref().map_or(COOLDOWN, |status| {
                        status
                            .quotas
                            .iter()
                            .filter_map(|q| q.reset_at.filter(|reset| *reset > now))
                            .map(|reset| Duration::from_secs(reset - now))
                            .fold(FRESH, Duration::min)
                    });
                    cached.refresh_at = Some(Instant::now() + delay);
                }
                let now = unix_seconds();
                let (remaining, reset) = match &cached.status {
                    Some(status)
                        if !status.connected || !status.models.iter().any(|m| m == model) =>
                    {
                        return None;
                    }
                    Some(status) => (status.remaining(model, now), status.next_reset(model, now)),
                    None => return cached.rejection.map(Err),
                };
                if remaining == Some(0.0) {
                    let delay = cached.status.as_ref().and_then(|s| {
                        s.quotas
                            .iter()
                            .filter(|q| {
                                q.model.as_deref().is_none_or(|m| m == model)
                                    && q.remaining_percent == Some(0.0)
                            })
                            .filter_map(|q| q.reset_at.filter(|reset| *reset > now))
                            .max()
                    });
                    return Some(Ok((
                        a,
                        state,
                        (remaining, reset),
                        Some((
                            delay.map_or(FRESH, |reset| Duration::from_secs(reset - now)),
                            StatusCode::TOO_MANY_REQUESTS,
                        )),
                    )));
                }
                Some(Ok((a, state, (remaining, reset), None)))
            }
        }))
        .await;
        let mut status = StatusCode::SERVICE_UNAVAILABLE;
        let mut rejection = None;
        for (index, result) in results
            .into_iter()
            .enumerate()
            .filter_map(|(index, result)| result.map(|result| (index, result)))
        {
            let (a, state, (remaining, reset), paused) = match result {
                Ok(candidate) => candidate,
                Err(error) => {
                    rejection.get_or_insert(error);
                    continue;
                }
            };
            if let Some((pause, code)) = paused {
                let seconds = pause
                    .as_secs()
                    .saturating_add(u64::from(pause.subsec_nanos() != 0));
                if retry_after.is_none_or(|old| seconds < old) {
                    retry_after = Some(seconds);
                    status = code;
                }
            } else {
                candidates.push((index, a, state, remaining, reset));
            }
        }
        candidates.sort_by(|a, b| {
            (preferred != Some(a.0))
                .cmp(&(preferred != Some(b.0)))
                .then_with(|| {
                    if manifest.reset_first {
                        a.4.unwrap_or(u64::MAX).cmp(&b.4.unwrap_or(u64::MAX))
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
                .then_with(|| b.3.unwrap_or(-1.0).total_cmp(&a.3.unwrap_or(-1.0)))
        });
        for (index, account, state, _, _) in candidates {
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
            let exchange = match start(
                root,
                plugin,
                &manifest,
                account,
                Operation::Complete,
                request,
                deadline,
            )
            .await
            {
                Ok(exchange) => exchange,
                Err(error) if error.is::<AccountInUse>() => {
                    retry_after = Some(BUSY.as_secs());
                    status = StatusCode::SERVICE_UNAVAILABLE;
                    continue;
                }
                Err(error) => return Err(error),
            };
            if let Some(delay) = exchange.cooldown {
                cached.pause(model, exchange.status, delay);
            }
            if exchange.retryable
                && let Some(delay) = exchange.cooldown
            {
                let seconds = delay.as_secs();
                if retry_after.is_none_or(|old| seconds < old) {
                    retry_after = Some(seconds);
                    status = exchange.status;
                }
            } else if exchange.status == StatusCode::OK {
                drop(cached);
                let response = if let Some(prompt) = decode_tools {
                    let body = complete_json(exchange).await?;
                    let text = body
                        .pointer("/choices/0/message/content")
                        .and_then(Value::as_str)
                        .context("subscription plugin returned no tool turn text")?;
                    let (message, finish) = prompt.decode_reply(text)?;
                    prompt.response(message, finish)?
                } else {
                    reply(exchange, stream).await?
                };
                if let Some(key) = session {
                    let mut affinity = affinity.lock().unwrap_or_else(|error| error.into_inner());
                    affinity.retain(|(existing, _)| existing != &key);
                    if affinity.len() >= SESSION_AFFINITY_LIMIT {
                        affinity.pop_front();
                    }
                    affinity.push_back((key, index));
                }
                return Ok(Answer::Reply(response));
            } else {
                // An error after submission must not replay this request on another account.
                let status = exchange.status;
                let retryable = exchange.retryable;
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
        return Ok(http::Response::builder()
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                nextjson::to_vec(&body).map_err(anyhow::Error::msg)?,
            ))?);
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
    Ok(http::Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .body(Body::from_stream(output))?)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn quota_uses_the_lowest_applicable_unexpired_window() -> Result<()> {
        let status =
            AccountStatus::read(json!({"connected": true, "models": ["a", "b"], "quotas": [
                {"id":"old", "remaining_percent":0, "reset_at":100},
                {"id":"model", "remaining_percent":24, "model":"a"},
                {"id":"unknown"},
                {"id":"monthly", "remaining_percent":70}
            ]}))?;
        assert_eq!(status.remaining("a", 99), Some(0.0));
        assert_eq!(status.remaining("a", 100), Some(24.0));
        assert_eq!(status.remaining("b", 100), Some(70.0));
        Ok(())
    }
}
