use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::Subcommand;
use crabforge_core::{catalog, subscription_plugins};

#[derive(Subcommand)]
pub(super) enum Command {
    /// Browse a publisher's native adapter registry without running any executable.
    Browse { index: PathBuf },
    /// Install a native adapter from a local registry using a separately trusted digest.
    Install {
        index: PathBuf,
        id: String,
        #[arg(long)]
        sha256: String,
        #[arg(long)]
        runtime: Option<PathBuf>,
        #[arg(long = "env")]
        environment: Vec<String>,
    },
    /// Register a trusted local manifest and create its provider.
    Register { id: String, manifest: PathBuf },
    /// Read account connection status, models and remaining quota.
    Accounts { id: String },
    /// Start the selected account's provider sign-in.
    Login { id: String, account: String },
    /// Sign out the selected account.
    Logout { id: String, account: String },
}

pub(super) async fn run(root: &Path, command: Command) -> Result<()> {
    match command {
        Command::Browse { index } => {
            println!(
                "{}",
                nextjson::to_string_pretty(&subscription_plugins::browse_registry(&index)?)
                    .map_err(anyhow::Error::msg)?
            );
            Ok(())
        }
        Command::Install {
            index,
            id,
            sha256,
            runtime,
            environment,
        } => subscription_plugins::install_from_registry(
            root,
            &index,
            &id,
            &sha256,
            runtime.as_deref(),
            &environment,
        ),
        Command::Register { id, manifest } => subscription_plugins::register(root, &id, &manifest),
        Command::Accounts { id } => {
            let accounts = subscription_plugins::accounts(root, &id).await?;
            println!(
                "{}",
                nextjson::to_string_pretty(&accounts).map_err(anyhow::Error::msg)?
            );
            Ok(())
        }
        Command::Login {
            ref id,
            ref account,
        }
        | Command::Logout {
            ref id,
            ref account,
        } => {
            let login = matches!(command, Command::Login { .. });
            subscription_plugins::authorize(root, id, account, login).await?;
            for provider in subscription_plugins::refresh_registered_providers(root, id)? {
                catalog::refresh_provider(root, &provider).await?;
            }
            Ok(())
        }
    }
}
