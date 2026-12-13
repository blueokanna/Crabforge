//! Scheduled merges reuse the reviewed storage and merge paths. A saved job
//! authorizes just one section at one destination, independently of the others.
use crate::{
    backup_store::{Changed, Document, Limited, Store},
    config,
    gateway::keys::account_groups,
    memory,
};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::ErrorKind,
    path::Path,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;
use zeroize::{Zeroize, Zeroizing};

pub(crate) mod library;
pub(crate) mod named;
mod providers;
mod settings;
#[cfg(test)]
mod tests;

const LIMIT: usize = 128 * 1024;
const MAX_WAIT: i64 = 6 * 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Memory,
    Groups,
    Profiles,
    Settings,
    Agents,
    AgentFiles,
    Mcp,
    Providers,
    Commands,
    Subagents,
    Rules,
    Skills,
    Plugins,
    Hooks,
    Environment,
    Instructions,
    Usage,
}

const SECTIONS: [Section; 17] = [
    Section::Providers,
    Section::Memory,
    Section::Groups,
    Section::Profiles,
    Section::Settings,
    Section::Agents,
    Section::AgentFiles,
    Section::Mcp,
    Section::Commands,
    Section::Subagents,
    Section::Rules,
    Section::Skills,
    Section::Plugins,
    Section::Hooks,
    Section::Environment,
    Section::Instructions,
    Section::Usage,
];

pub struct Options<'a> {
    pub url: &'a str,
    pub user: &'a str,
    pub password: &'a str,
    pub passphrase: &'a str,
    pub revision: Option<&'a str>,
}

pub(crate) struct Transfer<'a> {
    pub store: Store,
    pub identity: String,
    pub passphrase: &'a str,
    pub revision: Option<&'a str>,
    pub active: Option<&'a dyn Fn() -> bool>,
    // A saved destination can be paused or replaced between preview and
    // apply. Bind the preview to that configuration, independently of status.
    schedule: Option<String>,
    // Identifies the protected credentials used for a saved snapshot. A
    // one-off apply at the same URL may have an entirely different passphrase.
    pub(crate) saved_revision: Option<String>,
}

pub(crate) struct Bundle {
    document: Option<Document>,
    pub format: String,
    pub sections: BTreeMap<String, Value>,
}

impl Bundle {
    pub fn revision(&self, transfer: &Transfer<'_>, mut digest: Sha256) -> String {
        if let Some(doc) = &self.document {
            digest.update(Sha256::digest(&doc.content));
            digest.update(doc.version.as_deref().unwrap_or_default());
        }
        transfer.reviewed_revision(hex::encode(digest.finalize()))
    }

    pub fn upload(mut self, transfer: &Transfer<'_>, section: &str, value: Value) -> Result<()> {
        self.sections.insert(section.into(), value);
        let bytes = config::encode_backup(&self.sections, transfer.passphrase, self.format)?;
        transfer.write(self.document.as_ref(), &bytes)
    }
}

impl<'a> Transfer<'a> {
    pub fn new(options: &Options<'a>) -> Result<Self> {
        ensure!(
            !options.passphrase.is_empty(),
            "enter the encrypted backup passphrase"
        );
        let store = Store::new(options.url, options.user, options.password)?;
        Ok(Self {
            identity: store.identity(options.user),
            store,
            passphrase: options.passphrase,
            revision: options.revision,
            active: None,
            schedule: None,
            saved_revision: None,
        })
    }

    pub fn reviewed_revision(&self, mut revision: String) -> String {
        if let Some(schedule) = &self.schedule {
            revision = hex::encode(
                Sha256::new()
                    .chain_update(revision)
                    .chain_update(schedule)
                    .finalize(),
            );
        }
        revision
    }

    pub fn applying(&self) -> bool {
        self.revision.is_some() || self.active.is_some()
    }

    pub fn check(&self) -> Result<()> {
        ensure!(self.active.is_none_or(|check| check()), "sync cancelled");
        Ok(())
    }

    pub fn bundle(&self) -> Result<Bundle> {
        let document = self.store.read()?;
        self.check()?;
        let (format, sections) = match &document {
            Some(doc) => config::decode_backup(&doc.content, self.passphrase)?,
            None => {
                let prefix = if self.store.legacy() {
                    config::LEGACY_FORMAT_PREFIX
                } else {
                    "crabforge"
                };
                (
                    format!("{prefix}-backup"),
                    BTreeMap::from([("version".into(), json!(2))]),
                )
            }
        };
        Ok(Bundle {
            document,
            format,
            sections,
        })
    }

    pub fn write(&self, previous: Option<&Document>, bytes: &[u8]) -> Result<()> {
        self.check()?;
        match self.active {
            Some(active) => self.store.write_while(previous, bytes, Some(active)),
            None => self.store.write(previous, bytes),
        }
    }
}

#[derive(NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Plan {
    revision: String,
    url: String,
    user: String,
    password: String,
    passphrase: String,
    identity: String,
    minutes: u8,
    attempted: i64,
    succeeded: i64,
    limited_until: i64,
    failed: bool,
}

impl Drop for Plan {
    fn drop(&mut self) {
        self.url.zeroize();
        self.user.zeroize();
        self.password.zeroize();
        self.passphrase.zeroize();
    }
}

fn now() -> i64 {
    crate::timestamps::now_seconds()
}

fn interval(minutes: u8) -> Result<()> {
    ensure!(
        matches!(minutes, 0 | 3 | 15 | 30 | 60),
        "choose manual sync or 3, 15, 30 or 60 minutes"
    );
    Ok(())
}

impl Plan {
    fn next(&self) -> Option<i64> {
        (self.minutes != 0).then(|| {
            self.limited_until
                .max(self.attempted.saturating_add(i64::from(self.minutes) * 60))
        })
    }

    fn view(&self) -> Result<Value> {
        // Never project user names, tokens, passphrases or endpoint queries
        // into desktop status, CLI output or the gateway's event history.
        let mut url = url::Url::parse(&self.url)?;
        url.set_query(None);
        Ok(json!({
            "configured":true, "destination":url.as_str(), "minutes":self.minutes,
            "revision":self.revision, "attempted":self.attempted, "succeeded":self.succeeded,
            "failed":self.failed, "limited_until":self.limited_until, "next":self.next()
        }))
    }

    fn seal(&self, root: &Path, section: Section) -> Result<Zeroizing<Vec<u8>>> {
        let plain = Zeroizing::new(nextjson::to_vec(self).map_err(anyhow::Error::msg)?);
        ensure!(plain.len() <= LIMIT / 2, "sync settings too large");
        let bytes = crate::local_secret::transform(root, section.file(), &plain, true)?;
        ensure!(bytes.len() <= LIMIT, "protected sync settings too large");
        Ok(bytes)
    }

    fn finish(&mut self, at: i64, error: Option<&anyhow::Error>) {
        let base = i64::from(self.minutes) * 60;
        let previous = self.limited_until.saturating_sub(self.attempted).max(base);
        self.attempted = at;
        self.failed = error.is_some();
        if !self.failed {
            self.succeeded = at;
        }
        self.limited_until = match error.and_then(|e| e.downcast_ref::<Limited>()) {
            Some(Limited(after)) => {
                let seconds = if after.is_zero() {
                    previous.saturating_mul(2).clamp(60, 1800.max(base))
                } else {
                    let delay = after
                        .as_secs()
                        .saturating_add(u64::from(after.subsec_nanos() != 0));
                    (delay.min(MAX_WAIT as u64) as i64).max(base)
                };
                at.saturating_add(seconds)
            }
            None => 0,
        };
    }
}

fn lock(root: &Path, name: &str) -> Result<File> {
    fs::create_dir_all(root)?;
    Ok(File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(name))?)
}

// A short state lock lets pause and removal take effect during network I/O.
// A separate, nonblocking run lock serializes all sections across gateways.
fn state_lock(root: &Path) -> Result<File> {
    let guard = lock(root, "backup-sync.lock")?;
    guard.lock()?;
    Ok(guard)
}

fn try_run_lock(root: &Path) -> Result<Option<File>> {
    let guard = lock(root, "backup-sync.run.lock")?;
    match guard.try_lock() {
        Ok(()) => Ok(Some(guard)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(error)) => Err(error.into()),
    }
}

fn run_lock(root: &Path) -> Result<File> {
    try_run_lock(root)?.context("backup sync already running")
}

fn new_revision() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(anyhow::Error::msg)?;
    Ok(hex::encode(bytes))
}

impl Section {
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "memory" => Ok(Self::Memory),
            "groups" => Ok(Self::Groups),
            "profiles" => Ok(Self::Profiles),
            "settings" => Ok(Self::Settings),
            "agents" => Ok(Self::Agents),
            "agent-files" => Ok(Self::AgentFiles),
            "mcp" => Ok(Self::Mcp),
            "providers" => Ok(Self::Providers),
            "commands" => Ok(Self::Commands),
            "subagents" => Ok(Self::Subagents),
            "rules" => Ok(Self::Rules),
            "skills" => Ok(Self::Skills),
            "plugins" => Ok(Self::Plugins),
            "hooks" => Ok(Self::Hooks),
            "environment" | "env" => Ok(Self::Environment),
            "instructions" => Ok(Self::Instructions),
            "usage" => Ok(Self::Usage),
            _ => anyhow::bail!("unknown sync section"),
        }
    }

    fn file(self) -> &'static str {
        match self {
            Self::Memory => "backup-sync-memory.bin",
            Self::Groups => "backup-sync-groups.bin",
            Self::Profiles => "backup-sync-profiles.bin",
            Self::Settings => "backup-sync-settings.bin",
            Self::Agents => "backup-sync-agents.bin",
            Self::AgentFiles => "backup-sync-agent-files.bin",
            Self::Mcp => "backup-sync-mcp.bin",
            Self::Providers => "backup-sync-providers.bin",
            Self::Commands => "backup-sync-commands.bin",
            Self::Subagents => "backup-sync-subagents.bin",
            Self::Rules => "backup-sync-rules.bin",
            Self::Skills => "backup-sync-skills.bin",
            Self::Plugins => "backup-sync-plugins.bin",
            Self::Hooks => "backup-sync-hooks.bin",
            Self::Environment => "backup-sync-environment.bin",
            Self::Instructions => "backup-sync-instructions.bin",
            Self::Usage => "backup-sync-usage.bin",
        }
    }

    fn bytes(self, root: &Path) -> Result<Option<Vec<u8>>> {
        match config::read_limited(&root.join(self.file()), LIMIT) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn open(self, root: &Path, bytes: &[u8]) -> Result<Plan> {
        let plain = crate::local_secret::transform(root, self.file(), bytes, false)?;
        let plan: Plan = nextjson::from_slice(&plain)
            .map_err(|_| anyhow::anyhow!("invalid saved sync settings"))?;
        interval(plan.minutes)?;
        Ok(plan)
    }

    fn load(self, root: &Path) -> Result<Option<(Plan, Vec<u8>)>> {
        self.bytes(root)?
            .map(|bytes| Ok((self.open(root, &bytes)?, bytes)))
            .transpose()
    }

    fn status(self, root: &Path) -> Result<Value> {
        let Some(bytes) = self.bytes(root)? else {
            return Ok(json!({"configured":false}));
        };
        match self.open(root, &bytes) {
            Ok(plan) => plan.view(),
            // Only removal may use this revision. Never overwrite an unreadable
            // plan or let a stale recovery dialog delete a replacement.
            Err(_) => Ok(json!({"configured":true,"unavailable":true,
                "revision":format!("unavailable-{}",hex::encode(Sha256::digest(&bytes)))})),
        }
    }

    fn merge(self, root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
        use crate::agent_files::{Kind, sync};
        transfer.check()?;
        match self {
            Self::Memory => nextjson::to_value(&memory::sync::merge(root, transfer)?)
                .map_err(anyhow::Error::msg),
            Self::Groups => account_groups::sync(root, transfer),
            Self::Profiles => crate::client_setup::profiles::sync(root, transfer),
            Self::Settings => settings::sync(root, transfer),
            Self::Agents => crate::client_setup::picker::sync(root, transfer),
            Self::AgentFiles => crate::client_setup::preferences::sync(root, transfer),
            Self::Mcp => crate::project_mcp::library::sync::merge(root, transfer),
            Self::Providers => providers::sync(root, transfer),
            Self::Commands => sync::merge(root, transfer, Kind::Command),
            Self::Subagents => sync::merge(root, transfer, Kind::Subagent),
            Self::Rules => crate::rules::sync::merge(root, transfer),
            Self::Skills => crate::skills::sync::merge(root, transfer),
            Self::Plugins => crate::plugin_bundles::sync::merge(root, transfer),
            Self::Hooks => crate::hooks::sync::merge(root, transfer),
            Self::Environment => crate::environment::sync::merge(root, transfer),
            Self::Instructions => crate::project_instructions::sets::sync::merge(root, transfer),
            Self::Usage => crate::usage::history::shared::sync(root, transfer),
        }
    }

    /// Persist credentials only when explicitly requested with a successful
    /// reviewed apply. A normal preview or one-off apply never changes a plan.
    pub fn synchronize(
        self,
        root: &Path,
        options: Options<'_>,
        every: Option<u8>,
    ) -> Result<Value> {
        // Initializing a repository backend can contact its API. Reject it
        // before passing storage credentials to any unsupported backend.
        if self == Self::Usage {
            ensure!(
                matches!(
                    url::Url::parse(options.url.trim())?.scheme(),
                    "https" | "http" | "s3"
                ),
                "usage sync requires WebDAV or S3"
            );
        }
        if let Some(minutes) = every {
            interval(minutes)?;
            ensure!(
                options.revision.is_some(),
                "scheduling requires a reviewed sync revision"
            );
        }
        let _run = options.revision.map(|_| run_lock(root)).transpose()?;
        let (schedule, original) = match self.load(root) {
            Ok(saved) => saved
                .map(|(plan, bytes)| (plan.revision.clone(), bytes))
                .unzip(),
            // An unrelated one-off merge needs only its own credentials. Bind
            // it to a distinct revision so it can never authorize a saved job.
            Err(_) if every.is_none() => (Some("unavailable".into()), None),
            Err(error) => return Err(error),
        };
        let active = || self.bytes(root).is_ok_and(|current| current == original);
        let mut transfer = Transfer::new(&options)?;
        transfer.schedule = schedule;
        let Some(minutes) = every else {
            return self.merge(root, &transfer);
        };
        transfer.active = Some(&active);
        let mut plan = Plan {
            revision: new_revision()?,
            url: options.url.trim().into(),
            user: options.user.into(),
            password: options.password.into(),
            passphrase: options.passphrase.into(),
            identity: transfer.identity.clone(),
            minutes,
            attempted: 0,
            succeeded: 0,
            limited_until: 0,
            failed: false,
        };
        // Check local credential protection before making any remote change.
        // Start the first interval at completion, even on a slow connection.
        plan.seal(root, self)?;
        transfer.saved_revision = Some(plan.revision.clone());
        let mut report = self.merge(root, &transfer)?;
        plan.finish(now(), None);
        let sealed = plan
            .seal(root, self)
            .context("sync applied, but scheduling failed")?;
        let _lock = state_lock(root)?;
        ensure!(
            self.bytes(root)? == original,
            "sync applied, but the schedule changed concurrently"
        );
        config::replace_contents(&root.join(self.file()), &sealed, None)
            .context("sync applied, but scheduling failed")?;
        report
            .as_object_mut()
            .context("missing sync report")?
            .insert("schedule".into(), plan.view()?);
        Ok(report)
    }

    /// Local CLI and desktop only. The desktop sends the revision of the
    /// displayed plan so a stale dialog cannot resume a different destination.
    pub fn manage(self, root: &Path, action: &str, expected: Option<&str>) -> Result<Value> {
        if action == "now" {
            return self
                .run(root, now(), true, expected, &CancellationToken::new())?
                .context("no saved sync destination");
        }
        let _lock = state_lock(root)?;
        if action == "status" {
            return self.status(root);
        }
        if action == "off" {
            // The CLI can also forget a record that this user can no longer decrypt.
            if let Some(expected) = expected {
                ensure!(
                    self.status(root)?.get("revision").and_then(Value::as_str) == Some(expected),
                    "sync schedule changed"
                );
            }
            let destination = if self == Self::Usage {
                self.load(root)
                    .ok()
                    .flatten()
                    .map(|(plan, _)| plan.identity.clone())
            } else {
                None
            };
            match fs::remove_file(root.join(self.file())) {
                Ok(()) => (),
                Err(e) if e.kind() == ErrorKind::NotFound => (),
                Err(e) => return Err(e.into()),
            }
            if self == Self::Usage {
                crate::usage::history::shared::forget(root, destination.as_deref())?;
            }
            return Ok(json!({"configured":false}));
        }
        let (mut plan, _) = self.load(root)?.context("no saved sync destination")?;
        ensure!(
            expected.is_none_or(|v| v == plan.revision),
            "sync schedule changed"
        );
        let minutes = if action == "manual" {
            0
        } else {
            action.parse().context("unknown sync action")?
        };
        interval(minutes)?;
        plan.minutes = minutes;
        plan.revision = new_revision()?;
        let bytes = plan.seal(root, self)?;
        config::replace_contents(&root.join(self.file()), &bytes, None)?;
        plan.view()
    }

    fn run(
        self,
        root: &Path,
        at: i64,
        force: bool,
        expected: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<Option<Value>> {
        if !force && !root.join(self.file()).try_exists()? {
            return Ok(None);
        }
        let Some(_run) = try_run_lock(root)? else {
            ensure!(!force, "backup sync already running");
            return Ok(None);
        };
        let Some((mut plan, original)) = self.load(root)? else {
            return Ok(None);
        };
        ensure!(
            expected.is_none_or(|v| v == plan.revision),
            "sync schedule changed"
        );
        if !force && plan.next().is_none_or(|due| due > at) {
            return Ok(None);
        }
        ensure!(plan.limited_until <= at, "backup storage is cooling down");
        let start = Instant::now();
        let active = || {
            !cancel.is_cancelled()
                && start.elapsed() < Duration::from_secs(3600)
                && self
                    .bytes(root)
                    .is_ok_and(|v| v.as_ref() == Some(&original))
        };
        let execute = || -> Result<Value> {
            ensure!(active(), "sync cancelled");
            let mut transfer = Transfer::new(&Options {
                url: &plan.url,
                user: &plan.user,
                password: &plan.password,
                passphrase: &plan.passphrase,
                revision: None,
            })?;
            ensure!(
                transfer.identity == plan.identity,
                "saved backup destination changed"
            );
            transfer.active = Some(&active);
            transfer.saved_revision = Some(plan.revision.clone());
            let result = self.merge(root, &transfer);
            // Retry only a definite failed precondition. Never replay an
            // ambiguous write, a changed preview, or a failed verification.
            if result.as_ref().is_err_and(|e| e.is::<Changed>()) {
                self.merge(root, &transfer)
            } else {
                result
            }
        };
        let result = execute();
        let _lock = state_lock(root)?;
        ensure!(
            !cancel.is_cancelled() && self.bytes(root)?.as_ref() == Some(&original),
            std::io::Error::new(ErrorKind::Interrupted, "sync cancelled")
        );
        plan.finish(
            at.saturating_add(start.elapsed().as_secs() as i64),
            result.as_ref().err(),
        );
        let bytes = plan.seal(root, self)?;
        config::replace_contents(&root.join(self.file()), &bytes, None)?;
        let mut view = plan.view()?;
        if force {
            let report = result.context("saved sync failed")?;
            view.as_object_mut()
                .unwrap()
                .insert("report".into(), report);
        }
        Ok(Some(view))
    }
}

pub(crate) async fn maintain(root: &Path) {
    let cancel = CancellationToken::new();
    let _guard = cancel.clone().drop_guard();
    tokio::time::sleep(Duration::from_secs(20)).await;
    let mut interval = tokio::time::interval(Duration::from_secs(60));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut failures = [None; SECTIONS.len()];
    loop {
        interval.tick().await;
        let root = root.to_owned();
        let cancel = cancel.clone();
        let worker = tokio::task::spawn_blocking(move || {
            for (section, last) in SECTIONS.into_iter().zip(&mut failures) {
                if cancel.is_cancelled() {
                    break;
                }
                // Never put network errors, user-supplied paths or backup data
                // in the gateway log. Keep the last category across idle ticks.
                let failure = match section.run(&root, now(), false, None, &cancel) {
                    Ok(None) if root.join(section.file()).exists() => continue,
                    Ok(Some(view)) if view["failed"].as_bool() == Some(true) => {
                        if view["limited_until"].as_i64().is_some_and(|t| t > 0) {
                            Some("storage temporarily limited requests")
                        } else {
                            Some("merge failed")
                        }
                    }
                    Ok(_) => None,
                    Err(error)
                        if error
                            .downcast_ref::<std::io::Error>()
                            .is_some_and(|e| e.kind() == ErrorKind::Interrupted) =>
                    {
                        continue;
                    }
                    Err(_) => Some("schedule unavailable"),
                };
                if failure != *last
                    && let Some(reason) = failure
                {
                    eprintln!("Scheduled {section:?} sync failed ({reason})");
                }
                *last = failure;
            }
            failures
        })
        .await;
        if let Ok(updated) = worker {
            failures = updated;
        }
    }
}
