use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use crabforge_core::{config, gateway};
use nextjson::json;
use std::path::Path;

#[derive(Subcommand)]
pub(super) enum Command {
    /// Concurrent requests per upstream credential, 1 to 1000, off or default.
    Concurrency {
        id: String,
        #[arg(value_parser = setting)]
        limit: Option<Setting>,
    },
    /// Override concurrency for an account ID or key fingerprint. Use default to inherit.
    #[command(alias = "account-limit")]
    AccountConcurrency {
        id: String,
        account: Option<String>,
        limit: Option<String>,
    },
    /// Maximum distinct credentials in use simultaneously, 1 to 1000, off or default.
    #[command(alias = "accounts-at-once")]
    AtOnce {
        id: String,
        #[arg(value_parser = setting)]
        limit: Option<Setting>,
    },
    /// Active conversations per upstream credential, 1 to 1000 or off.
    Sessions {
        id: String,
        #[arg(value_parser = number)]
        limit: Option<u16>,
    },
    /// Requests per minute per upstream credential, 1 to 10000 or off.
    Rpm {
        id: String,
        #[arg(value_parser = number)]
        limit: Option<u16>,
    },
    /// Waiting requests per credential and maximum wait in seconds. Zero removes a bound.
    Queue {
        id: String,
        #[arg(value_parser = number)]
        length: Option<u16>,
        #[arg(value_parser = number)]
        seconds: Option<u16>,
    },
}

#[derive(Clone, Copy)]
pub(super) struct Setting(pub Option<u16>);

pub(super) fn setting(text: &str) -> Result<Setting, String> {
    if text.trim().eq_ignore_ascii_case("default") {
        Ok(Setting(None))
    } else {
        number(text).map(|n| Setting(Some(n)))
    }
}

fn number(text: &str) -> Result<u16, String> {
    match text.trim().to_ascii_lowercase().as_str() {
        "off" | "none" => Ok(0),
        s if s.bytes().all(|b| b.is_ascii_digit()) => s.parse().map_err(|_| "invalid limit".into()),
        _ => Err("expected a non-negative integer or off".into()),
    }
}

pub(super) fn run(root: &Path, command: Command) -> Result<()> {
    let id = match &command {
        Command::Concurrency { id, .. }
        | Command::AtOnce { id, .. }
        | Command::AccountConcurrency { id, .. }
        | Command::Sessions { id, .. }
        | Command::Rpm { id, .. }
        | Command::Queue { id, .. } => id,
    };
    let previous = config::snapshot(root)?;
    let mut cfg = config::Config::parse(&previous)?;
    let p = cfg
        .providers
        .iter_mut()
        .find(|p| &p.id == id)
        .context("unknown provider")?;
    let mut accounts = None;
    let save = match command {
        Command::AccountConcurrency { account, limit, .. } => {
            let mut ids = gateway::provider_accounts(root, p)?;
            if let Some(account) = account {
                if matches!(limit.as_deref(), Some("default" | "inherit" | "provider")) {
                    ensure!(
                        p.account_concurrency.remove(&account).is_some() || ids.contains(&account),
                        "unknown account or key fingerprint"
                    );
                } else {
                    ensure!(ids.contains(&account), "unknown account or key fingerprint");
                    if let Some(value) = &limit {
                        p.account_concurrency
                            .insert(account.clone(), number(value).map_err(anyhow::Error::msg)?);
                    }
                }
                ids.retain(|id| id == &account);
            }
            accounts = Some(ids);
            limit.is_some()
        }
        Command::Queue {
            length, seconds, ..
        } => {
            if let Some(n) = length {
                p.queue_limit = n;
            }
            if let Some(n) = seconds {
                p.queue_wait = n;
            }
            length.is_some()
        }
        Command::Concurrency { limit, .. } => limit.map(|n| p.max_concurrency = n.0).is_some(),
        Command::AtOnce { limit, .. } => limit.map(|n| p.max_accounts = n.0).is_some(),
        Command::Sessions { limit, .. } => limit.map(|n| p.max_sessions = n).is_some(),
        Command::Rpm { limit, .. } => limit.map(|n| p.max_rpm = n).is_some(),
    };
    let result = json!({"id":p.id,"max_concurrency":p.max_concurrency,"account_concurrency":p.account_concurrency,
        "max_accounts":p.max_accounts,"max_sessions":p.max_sessions,"max_rpm":p.max_rpm,"queue_limit":p.queue_limit,"queue_wait":p.queue_wait,"accounts":accounts});
    if save {
        cfg.validate()?;
        config::save(root, &previous, &cfg.to_json()?)?;
    }
    println!("{result}");
    Ok(())
}
