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
    /// Update a plugin account and its pool policy without replacing the manifest.
    Configure {
        id: String,
        account: String,
        #[arg(long)]
        enabled: Option<bool>,
        /// Move to the front of the manifest for ties.
        #[arg(long)]
        first: bool,
        #[arg(long,value_parser=clap::value_parser!(u8).range(1..=100))]
        max_used_percent: Option<u8>,
        /// Override a named quota window or clear its override with ID=default.
        #[arg(long="window-cap", value_name="ID=PERCENT", value_parser=window_cap)]
        window_caps: Vec<(String, Option<u8>)>,
        /// Replace the exclusion list with the specified upstream model IDs.
        #[arg(long = "exclude", conflicts_with = "clear_exclusions")]
        excluded_models: Option<Vec<String>>,
        #[arg(long)]
        clear_exclusions: bool,
        /// Session policy for this plugin's entire account pool.
        #[arg(long,value_parser=["off","prefer","auto","session","strict"])]
        session_policy: Option<String>,
        /// Account order for direct calls and groups without their own quota policy.
        #[arg(
            long,
            value_name = "default|smart|usage|pace|drain|pace-drain|expiring|fast|PLUGIN/NAME"
        )]
        routing: Option<String>,
    },
    /// Start the selected account's provider sign-in.
    Login { id: String, account: String },
    /// Sign out the selected account.
    Logout { id: String, account: String },
}

fn window_cap(value: &str) -> Result<(String, Option<u8>), String> {
    let (id, n) = value.rsplit_once('=').ok_or("expected ID=PERCENT")?;
    let cap = if n == "default" {
        None
    } else {
        Some(
            n.parse::<u8>()
                .ok()
                .filter(|v| (1..=100).contains(v))
                .ok_or("expected 1 to 100 or default")?,
        )
    };
    Ok((id.to_owned(), cap))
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
        Command::Configure {
            id,
            account,
            enabled,
            first,
            max_used_percent,
            window_caps,
            excluded_models,
            clear_exclusions,
            session_policy,
            routing,
        } => subscription_plugins::update_account(
            root,
            &id,
            &account,
            subscription_plugins::AccountChanges {
                enabled,
                first,
                max_used_percent,
                window_caps: if window_caps.is_empty() {
                    None
                } else {
                    let count = window_caps.len();
                    let caps = window_caps
                        .into_iter()
                        .collect::<std::collections::BTreeMap<_, _>>();
                    anyhow::ensure!(caps.len() == count, "duplicate quota window ID");
                    Some(caps)
                },
                excluded_models: if clear_exclusions {
                    Some(Vec::new())
                } else {
                    excluded_models
                },
                session_policy,
                routing,
            },
        ),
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
