use super::{Grant, Record, Store, forget, lock_library, now, random};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize, json};
use std::path::Path;

#[derive(Clone, NsonDeserialize, NsonSerialize)]
pub(in crate::project_mcp::library) struct Accounts {
    pub(super) active: String,
    pub(super) epoch: String,
    pub(super) entries: Vec<Account>,
}

#[derive(Clone, NsonDeserialize, NsonSerialize)]
pub(super) struct Account {
    pub(super) id: String,
    label: String,
    at: i64,
}

impl Accounts {
    pub(in crate::project_mcp::library) fn forget(&self, root: &Path) -> Result<()> {
        let mut result = Ok(());
        for item in &self.entries {
            result = result.and(forget(root, &item.id));
        }
        result
    }
}

pub(super) fn validate_label(accounts: Option<&Accounts>, label: Option<&str>) -> Result<()> {
    let Some(label) = label else { return Ok(()) };
    ensure!(
        !label.trim().is_empty() && label.len() <= 256 && !label.chars().any(char::is_control),
        "invalid MCP account label"
    );
    if let Some(accounts) = accounts {
        ensure!(accounts.entries.len() < 32, "MCP account limit reached");
        let normalized = label.to_lowercase();
        ensure!(
            accounts
                .entries
                .iter()
                .all(|a| a.label.to_lowercase() != normalized),
            "MCP account label already in use"
        );
    }
    Ok(())
}

// Explicit inspection only. Gateway discovery never decrypts a set of idle
// accounts and the status projection never contains provider credentials.
pub fn accounts(root: &Path, name: &str) -> Result<String> {
    let store = Store::load(&root.join("project-mcp/library.json"))?;
    let server = store.servers.get(name).context("MCP server removed")?;
    let mut rows = Vec::new();
    if let Some(accounts) = &server.oauth {
        for account in &accounts.entries {
            let grant = Grant::new(root, name, &account.id, &accounts.epoch, &server.config)?;
            let (state, retry) = match grant.load() {
                Err(_) => ("unavailable", None),
                Ok(r) if r.refresh.is_empty() && (r.access.is_empty() || r.expires <= now()) => {
                    ("expired", None)
                }
                Ok(r) if r.retry > now() => ("waiting", Some(r.retry)),
                Ok(_) => ("saved", None),
            };
            rows.push(json!({"id":account.id,"label":account.label,"active":account.id==accounts.active,"at":account.at,"state":state,"retryAt":retry}));
        }
    }
    Ok(json!({"revision":super::super::revision(server)?,"accounts":rows}).to_string())
}

pub(super) fn commit(
    root: &Path,
    name: &str,
    revision: &str,
    record: Record,
    label: Option<String>,
) -> Result<()> {
    let dir = root.join("project-mcp");
    let _lock = lock_library(&dir)?;
    let path = dir.join("library.json");
    let mut store = Store::load(&path)?;
    let server = store.current(name, revision)?;
    validate_label(server.oauth.as_ref(), label.as_deref())?;
    let mut entries = server
        .oauth
        .as_ref()
        .map(|a| a.entries.clone())
        .unwrap_or_default();
    let id = random()?;
    let epoch = random()?;
    let mut old = None;
    if let Some(existing) = &server.oauth
        && label.is_none()
    {
        let account = entries
            .iter_mut()
            .find(|a| a.id == existing.active)
            .context("missing active MCP account")?;
        old = Some(std::mem::replace(&mut account.id, id.clone()));
        account.at = now();
    } else {
        entries.push(Account {
            id: id.clone(),
            label: label.unwrap_or_default(),
            at: now(),
        });
    }
    let grant = Grant::new(root, name, &id, &epoch, &server.config)?;
    grant.save(&record)?;
    store.servers.get_mut(name).unwrap().oauth = Some(Accounts {
        active: id.clone(),
        epoch,
        entries,
    });
    if let Err(error) = store.save(&path) {
        let _ = forget(root, &id);
        return Err(error);
    }
    if let Some(id) = old {
        forget(root, &id)?;
    }
    Ok(())
}

enum Change<'a> {
    Select(&'a str),
    Remove(&'a str),
    Clear,
}

fn update(root: &Path, name: &str, revision: &str, change: Change<'_>) -> Result<()> {
    let dir = root.join("project-mcp");
    let _lock = lock_library(&dir)?;
    let path = dir.join("library.json");
    let mut store = Store::load(&path)?;
    store.current(name, revision)?;
    let server = store.servers.get_mut(name).unwrap();
    let mut accounts = server.oauth.take().context("MCP server is signed out")?;
    let removed = match change {
        Change::Clear => {
            server.instance = random()?;
            store.save(&path)?;
            return accounts.forget(root);
        }
        Change::Select(id) => {
            ensure!(
                accounts.entries.iter().any(|a| a.id == id),
                "unknown MCP account"
            );
            if accounts.active == id {
                return Ok(());
            }
            accounts.active = id.into();
            // Returning to an earlier account must never revive an old session.
            accounts.epoch = random()?;
            None
        }
        Change::Remove(id) => {
            let index = accounts
                .entries
                .iter()
                .position(|a| a.id == id)
                .context("unknown MCP account")?;
            let item = accounts.entries.remove(index);
            if accounts.active == id
                && let Some(first) = accounts.entries.first()
            {
                accounts.active.clone_from(&first.id);
                accounts.epoch = random()?;
            }
            Some(item.id)
        }
    };
    if accounts.entries.is_empty() {
        server.instance = random()?;
    } else {
        server.oauth = Some(accounts);
    }
    store.save(&path)?;
    if let Some(id) = removed {
        forget(root, &id)?;
    }
    Ok(())
}

pub fn select_account(root: &Path, name: &str, revision: &str, id: &str) -> Result<()> {
    update(root, name, revision, Change::Select(id))
}
pub fn remove_account(root: &Path, name: &str, revision: &str, id: &str) -> Result<()> {
    update(root, name, revision, Change::Remove(id))
}
pub fn sign_out(root: &Path, name: &str, revision: &str) -> Result<()> {
    update(root, name, revision, Change::Clear)
}
