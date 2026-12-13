use anyhow::Result;
use crabforge_core::project_instructions as instructions;
use std::path::{Path, PathBuf};

#[derive(clap::Subcommand)]
pub(super) enum Command {
    /// Show the ordered library, local additions and revision.
    List,
    /// Create or replace a set, including its full client assignment.
    Save {
        id: String,
        #[arg(long)]
        name: String,
        /// Copy the Markdown into the library.
        #[arg(long, required_unless_present = "link", conflicts_with = "link")]
        from: Option<PathBuf>,
        /// Read this local Markdown file at publication time. Use an absolute path.
        #[arg(long, required_unless_present = "from")]
        link: Option<PathBuf>,
        /// Repeat for each recipient. Antigravity and agy share one file.
        #[arg(long = "agent", value_parser = recipients())]
        agents: Vec<String>,
        /// Include this set in previews for its assigned clients.
        #[arg(long)]
        enable: bool,
        #[arg(long)]
        revision: String,
    },
    /// Save a client-specific suffix locally. An empty file clears it.
    Extra {
        #[arg(value_parser = recipients())]
        agent: String,
        #[arg(long)]
        from: PathBuf,
        #[arg(long)]
        revision: String,
    },
    /// Change the local composition order. The default set always comes first.
    Move {
        id: String,
        #[arg(value_parser=["up","down"])]
        direction: String,
        #[arg(long)]
        revision: String,
    },
    /// Remove a definition from the library without changing native files.
    Remove {
        id: String,
        #[arg(long)]
        revision: String,
    },
    /// Preview the managed Markdown or apply it with the returned revision.
    Publish {
        #[arg(value_parser = recipients())]
        agent: String,
        #[arg(long, requires = "apply")]
        revision: Option<String>,
        #[arg(long, requires = "revision")]
        apply: bool,
        /// Update the published instructions when a linked file changes.
        #[arg(long, requires = "apply")]
        follow: bool,
    },
    /// Stop linked updates and keep the last published instructions.
    StopFollowing {
        #[arg(value_parser = recipients())]
        agent: String,
        #[arg(long)]
        revision: String,
    },
    /// Merge names and Markdown with an encrypted backup.
    SyncDefinitions(Box<super::backup_sync::Sync>),
}

pub(super) fn recipients() -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(instructions::user_agents())
}

impl Command {
    pub(super) fn run(self, dir: &Path) -> Result<()> {
        use instructions::sets::{self, Edit, Set};
        let (edit, revision) = match self {
            Self::List => {
                println!("{}", sets::library(dir, None)?);
                return Ok(());
            }
            Self::Save {
                id,
                name,
                from,
                link,
                agents,
                enable,
                revision,
            } => (
                Edit::Save(Set {
                    id,
                    name,
                    text: from
                        .as_deref()
                        .map(instructions::read_markdown)
                        .transpose()?
                        .unwrap_or_default(),
                    file: link
                        .map(|file| {
                            file.into_os_string().into_string().map_err(|_| {
                                anyhow::anyhow!("instruction source path is not UTF-8")
                            })
                        })
                        .transpose()?,
                    on: enable,
                    agents,
                }),
                revision,
            ),
            Self::Extra {
                agent,
                from,
                revision,
            } => (
                Edit::Extra {
                    agent,
                    text: instructions::read_markdown(&from)?,
                },
                revision,
            ),
            Self::Move {
                id,
                direction,
                revision,
            } => (
                Edit::Move {
                    id,
                    up: direction == "up",
                },
                revision,
            ),
            Self::Remove { id, revision } => (Edit::Remove(id), revision),
            Self::StopFollowing { agent, revision } => (Edit::StopFollowing(agent), revision),
            Self::Publish {
                agent,
                revision,
                apply,
                follow,
            } => {
                let expected = if apply { revision.as_deref() } else { None };
                println!("{}", sets::preview(dir, &agent, expected, follow)?);
                return Ok(());
            }
            Self::SyncDefinitions(sync) => {
                return sync.execute(dir, crabforge_core::backup_sync::Section::Instructions);
            }
        };
        println!("{}", sets::library(dir, Some((edit, &revision)))?);
        Ok(())
    }
}

#[derive(clap::Args)]
pub(super) struct Edit {
    agent: String,
    /// UTF-8 Markdown to put inside the managed block.
    #[arg(long, group = "change")]
    from: Option<PathBuf>,
    /// Remove just the managed instructions.
    #[arg(long, group = "change")]
    clear: bool,
    /// Restore the previous file version if the current revision matches.
    #[arg(long, group = "change")]
    restore: bool,
    /// Reject the edit if the file has changed since this revision was read.
    #[arg(long)]
    revision: Option<String>,
}

impl Edit {
    pub(super) fn run(self, dir: &Path, project: Option<&Path>) -> Result<()> {
        let read = || match project {
            Some(path) => instructions::read(dir, path, &self.agent),
            None => instructions::read_agent(dir, &self.agent),
        };
        let mut view = read()?;
        if self.from.is_some() || self.clear || self.restore {
            let text = self
                .from
                .as_deref()
                .map(instructions::read_markdown)
                .transpose()?
                .unwrap_or_default();
            let text = (!self.restore).then_some(text.as_str());
            let revision = self.revision.as_deref().unwrap_or(&view.revision);
            match project {
                Some(path) => instructions::edit(dir, path, &self.agent, revision, text)?,
                None => instructions::edit_agent(dir, &self.agent, revision, text)?,
            }
            view = read()?;
        }
        println!(
            "{}",
            nextjson::to_string(&view).map_err(anyhow::Error::msg)?
        );
        Ok(())
    }
}
