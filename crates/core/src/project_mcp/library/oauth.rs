//! Browser authorization belongs to a single local library entry. The library
//! holds account labels and random references to separately sealed credentials.
use super::{Config, Server, Store, encode, lock_library};
use crate::{config, local_secret};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use http::HeaderValue;
use nextjson::{NsonDeserialize, NsonSerialize};
use std::{
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::task::spawn_blocking;
use zeroize::{Zeroize, Zeroizing};

mod accounts;
pub(super) use accounts::Accounts;
use accounts::commit;
pub use accounts::{accounts, remove_account, select_account, sign_out};
mod browser;
mod protocol;
#[cfg(test)]
mod tests;

fn now() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

pub(super) fn random() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(anyhow::Error::msg)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub(super) fn compatible(cfg: &Config) -> bool {
    matches!(cfg.transport.as_str(), "http" | "sse")
        && cfg
            .url
            .as_deref()
            .is_some_and(|s| protocol::endpoint(s).is_ok())
        && cfg.headers.as_ref().is_none_or(|headers| {
            !headers
                .keys()
                .any(|k| k.eq_ignore_ascii_case("authorization"))
        })
}

impl Server {
    pub(super) fn sign_in_status(&self) -> Option<&'static str> {
        if self.oauth.is_some() {
            Some("connected")
        } else {
            (self.config.shared() && compatible(&self.config)).then_some("available")
        }
    }

    pub(super) fn attach_grant(&mut self, root: &Path, name: &str) -> Result<()> {
        if let Some(accounts) = &self.oauth {
            ensure!(
                compatible(&self.config),
                "incompatible authorized MCP server"
            );
            self.config.grant = Some(Grant::new(
                root,
                name,
                &accounts.active,
                &accounts.epoch,
                &self.config,
            )?);
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Grant {
    root: PathBuf,
    name: String,
    id: String,
    pub(super) epoch: String,
    url: String,
    config: [u8; 32],
}

#[derive(NsonDeserialize, NsonSerialize)]
struct Record {
    token_url: String,
    resource: String,
    client_id: String,
    method: String,
    secret: String,
    access: String,
    refresh: String,
    expires: i64,
    renew: i64,
    retry: i64,
    failures: u8,
    #[njson(default)]
    renewed_at: i64,
}

impl Drop for Record {
    fn drop(&mut self) {
        self.secret.zeroize();
        self.access.zeroize();
        self.refresh.zeroize();
    }
}

fn folder(root: &Path) -> Result<PathBuf> {
    config::private_subdirectories(root, &["project-mcp", "oauth"])
}

fn record_path(root: &Path, id: &str) -> Result<PathBuf> {
    ensure!(
        id.len() == 43
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
        "invalid MCP authorization identity"
    );
    Ok(folder(root)?.join(format!("{id}.bin")))
}

fn forget(root: &Path, id: &str) -> Result<()> {
    match fs::remove_file(record_path(root, id)?) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        other => Ok(other?),
    }
}

impl Grant {
    fn new(root: &Path, name: &str, id: &str, epoch: &str, cfg: &Config) -> Result<Self> {
        Ok(Self {
            root: root.to_owned(),
            name: name.to_owned(),
            id: id.to_owned(),
            epoch: epoch.to_owned(),
            url: cfg.url.clone().context("missing MCP URL")?,
            config: cfg.fingerprint()?,
        })
    }

    fn context(&self) -> String {
        format!(
            "mcp-oauth/{}/{}",
            self.id,
            super::hash(&format!("{}\0{}", self.name, self.url))
        )
    }

    fn check(&self, rotated: Option<&Record>) -> Result<()> {
        let store = Store::load(&self.root.join("project-mcp/library.json"))?;
        let server = store
            .servers
            .get(&self.name)
            .context("MCP server removed")?;
        let accounts = server.oauth.as_ref().context("MCP authorization removed")?;
        ensure!(
            server.config.url.as_ref() == Some(&self.url)
                && accounts.entries.iter().any(|a| a.id == self.id),
            "MCP account removed"
        );
        // Rotation invalidates the old refresh token even if the user has
        // selected another account. Preserve it only for the same record.
        if let Some(record) = rotated {
            self.save(record)?;
        }
        ensure!(
            accounts.active == self.id
                && accounts.epoch == self.epoch
                && server.config.shared()
                && server.config.fingerprint()? == self.config,
            "MCP authorization changed"
        );
        Ok(())
    }

    fn load(&self) -> Result<Record> {
        let bytes = config::read_limited(&record_path(&self.root, &self.id)?, 256 * 1024)?;
        let plain = local_secret::transform(&self.root, &self.context(), &bytes, false)?;
        nextjson::from_slice(&plain).map_err(|_| anyhow::anyhow!("invalid MCP authorization"))
    }

    fn save(&self, record: &Record) -> Result<()> {
        let plain = Zeroizing::new(encode(record)?);
        let bytes = local_secret::transform(&self.root, &self.context(), plain.as_bytes(), true)?;
        ensure!(bytes.len() <= 256 * 1024, "MCP credentials too large");
        config::replace_contents(&record_path(&self.root, &self.id)?, &bytes, None)
    }

    // Serialize refreshes across scopes, processes and the background GET.
    // A waiting task never occupies a blocking worker while it waits.
    async fn locked(&self) -> Result<(File, Record)> {
        let grant = self.clone();
        let file = spawn_blocking(move || -> Result<_> {
            let path = folder(&grant.root)?.join(format!("{}.lock", super::hash(&grant.name)));
            Ok(File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(path)?)
        })
        .await??;
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(fs::TryLockError::WouldBlock) => {
                    tokio::time::sleep(Duration::from_millis(75)).await
                }
                Err(fs::TryLockError::Error(e)) => return Err(e.into()),
            }
        }
        let grant = self.clone();
        let record = spawn_blocking(move || {
            grant.check(None)?;
            grant.load()
        })
        .await??;
        Ok((file, record))
    }

    async fn publish(&self, lock: File, record: Record) -> Result<Record> {
        let grant = self.clone();
        spawn_blocking(move || {
            let _lock = lock;
            let _library = lock_library(&grant.root.join("project-mcp"))?;
            grant.check(Some(&record))?;
            Ok(record)
        })
        .await?
    }

    pub(crate) async fn bearer(&self) -> Result<HeaderValue> {
        let (lock, mut record) = self.locked().await?;
        if !record.refresh.is_empty() && now() >= record.renew && now() >= record.retry {
            // Once submitted, finish persisting a rotated refresh token even
            // when the requesting tool is cancelled. Logout still wins.
            let grant = self.clone();
            record = tokio::spawn(async move {
                if let Err(error) = protocol::exchange(&mut record, None).await {
                    if error.is::<protocol::InvalidGrant>() {
                        record.refresh.zeroize();
                        record.access.zeroize();
                    } else {
                        let delay = (30_i64 << record.failures.min(5)).min(900);
                        let hinted = error.downcast_ref::<protocol::Retry>().map_or(0, |e| e.0);
                        record.retry = now() + delay.max(hinted);
                        record.failures = record.failures.saturating_add(1);
                    }
                }
                grant.publish(lock, record).await
            })
            .await??;
        }
        ensure!(
            !record.access.is_empty() && record.expires > now(),
            "MCP sign-in requires renewal"
        );
        let mut value = HeaderValue::from_str(&format!("Bearer {}", record.access))?;
        value.set_sensitive(true);
        Ok(value)
    }

    pub(crate) fn validate_submission(&self, bearer: &HeaderValue) -> Result<()> {
        let record = self.load()?;
        ensure!(
            !record.access.is_empty()
                && record.expires > now()
                && bearer.as_bytes().strip_prefix(b"Bearer ") == Some(record.access.as_bytes()),
            "MCP credentials changed before submission"
        );
        self.check(None)
    }

    // Invalidate only the exact token that received a 401. Never replay a
    // tool invocation, including after a successful renewal.
    pub(crate) async fn refused(&self, used: &HeaderValue) -> Result<()> {
        let (lock, mut record) = self.locked().await?;
        if used.as_bytes().strip_prefix(b"Bearer ") == Some(record.access.as_bytes()) {
            record.access.zeroize();
            record.renew = 0;
            if record.renewed_at > 0 && now().saturating_sub(record.renewed_at) < 30 {
                record.refresh.zeroize();
            }
            self.publish(lock, record).await?;
        }
        Ok(())
    }
}

fn target(root: &Path, name: &str, revision: &str, label: Option<&str>) -> Result<String> {
    let store = Store::load(&root.join("project-mcp/library.json"))?;
    let server = store.current(name, revision)?;
    accounts::validate_label(server.oauth.as_ref(), label)?;
    server.config.validate()?;
    ensure!(
        server.config.shared() && compatible(&server.config),
        "select a shared HTTPS server without an Authorization header"
    );
    server.config.url.clone().context("missing MCP endpoint")
}

pub async fn sign_in(
    root: &Path,
    name: &str,
    revision: &str,
    client_id: Option<&str>,
    label: Option<&str>,
    cancel: &tokio::sync::Notify,
) -> Result<bool> {
    let (dir, key, expected) = (root.to_owned(), name.to_owned(), revision.to_owned());
    let label = label.map(|s| s.trim().to_owned());
    let checked = label.clone();
    let url = spawn_blocking(move || target(&dir, &key, &expected, checked.as_deref())).await??;
    let record = tokio::select! {
        biased;
        _=cancel.notified()=>return Ok(false),
        result=browser::login(&url,client_id,|url|open::that_detached(url).map_err(|_|anyhow::anyhow!("could not open the sign-in page")))=>result?,
    };
    let (dir, key, expected) = (root.to_owned(), name.to_owned(), revision.to_owned());
    spawn_blocking(move || commit(&dir, &key, &expected, record, label)).await??;
    Ok(true)
}
