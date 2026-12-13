use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use crabforge_core::hooks::{self, Edit, ProjectAssignment};
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Subcommand)]
pub(super) enum Command {
    /// List saved hooks, native assignments and existing hooks available for adoption.
    List,
    /// Preview or stage command hooks from an encrypted backup.
    ImportBackup {
        file: PathBuf,
        /// Repeat to select several hook names. The default selects all hooks.
        #[arg(long = "name")]
        names: Vec<String>,
        /// Save definitions to the shared library for later publication.
        #[arg(long)]
        apply: bool,
    },
    /// Read a hook definition as JSON from standard input and publish it.
    Save {
        /// Existing hook name, including when editing without renaming.
        #[arg(long, requires = "revision")]
        old: Option<String>,
        #[arg(long, requires = "old")]
        revision: Option<String>,
    },
    /// Adopt an unchanged native command hook in place.
    Adopt { key: String, name: String },
    /// Remove the installed hook selected by its current discovery key and keep a backup.
    RemoveInstalled { key: String },
    /// Restore an installed-hook backup if the native file is unchanged since removal.
    Restore { id: String },
    /// Remove a hook and its unchanged managed copies.
    Remove {
        name: String,
        #[arg(long)]
        revision: String,
    },
    /// Retry the native assignments.
    Sync,
    /// Merge saved command hooks with an encrypted backup. Downloads start unassigned.
    SyncDefinitions(Box<super::backup_sync::Sync>),
    /// Block a prompt containing recognized sensitive text in a native prompt hook.
    PrivacyGuard,
    /// Assign a shared hook to project clients. Omit --agent to withdraw it.
    Assign {
        name: String,
        #[arg(long)]
        revision: String,
        #[arg(long = "agent")]
        agents: Vec<String>,
    },
}

pub(super) fn run(dir: &Path, project: Option<&Path>, command: Command) -> Result<()> {
    let edit = match command {
        Command::List => Edit::Read,
        Command::ImportBackup { file, names, apply } => {
            ensure!(
                project.is_none(),
                "import backup hooks into the shared library"
            );
            let passphrase = super::backup_passphrase()?;
            let report = hooks::import_backup(dir, &file, &passphrase, &names, apply)?;
            println!(
                "{}",
                nextjson::to_string_pretty(&report).map_err(anyhow::Error::msg)?
            );
            return Ok(());
        }
        Command::Save { old, revision } => {
            let mut source = String::new();
            io::stdin()
                .take(hooks::MAX_ENTRY as u64 + 1)
                .read_to_string(&mut source)?;
            ensure!(
                source.len() <= hooks::MAX_ENTRY,
                "hook document exceeds 64 KiB"
            );
            Edit::Save {
                source,
                previous: old.zip(revision),
            }
        }
        Command::Adopt { key, name } => Edit::Adopt { key, name },
        Command::RemoveInstalled { key } => Edit::RemoveInstalled { key },
        Command::Restore { id } => Edit::Restore { id },
        Command::Remove { name, revision } => Edit::Remove { name, revision },
        Command::Sync => Edit::Sync,
        Command::SyncDefinitions(sync) => {
            ensure!(project.is_none(), "sync hooks from the user library");
            return sync.execute(dir, crabforge_core::backup_sync::Section::Hooks);
        }
        Command::PrivacyGuard => return privacy_guard(),
        Command::Assign {
            name,
            revision,
            agents,
        } => Edit::Assign(ProjectAssignment {
            name,
            revision,
            agents,
        }),
    };
    let result = match project {
        Some(project) => hooks::edit_project(dir, project, edit),
        None => hooks::edit(dir, edit),
    }?;
    println!("{result}");
    Ok(())
}

fn privacy_guard() -> Result<()> {
    const LIMIT: usize = 1024 * 1024;
    let mut input = Vec::new();
    io::stdin().take(LIMIT as u64 + 1).read_to_end(&mut input)?;
    ensure!(input.len() <= LIMIT, "prompt hook input exceeds 1 MiB");
    let event: nextjson::Value =
        nextjson::from_slice(&input).map_err(|_| anyhow::anyhow!("invalid prompt hook JSON"))?;
    let prompt = event
        .get("prompt")
        .and_then(nextjson::Value::as_str)
        .context("expected the prompt hook's prompt field")?;
    if crabforge_core::redaction::contains_sensitive_text(prompt) {
        let reason =
            "Crabforge detected sensitive text. Remove it from the prompt before submitting.";
        let result = if event
            .get("hook_event_name")
            .and_then(nextjson::Value::as_str)
            == Some("beforeSubmitPrompt")
        {
            nextjson::json!({"continue": false, "user_message": reason})
        } else {
            nextjson::json!({"decision": "block", "reason": reason})
        };
        println!("{result}");
    }
    Ok(())
}
