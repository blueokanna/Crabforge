use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use crabforge_core::{config::parse_tokens, gateway::keys};
use std::{
    io::{self, BufRead, IsTerminal, Read},
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

#[derive(Subcommand)]
pub(super) enum Command {
    /// Print the new credential once. Repeat --model and --account to restrict it at creation.
    Add {
        name: String,
        /// Use --key - to read an existing credential from standard input.
        #[arg(long)]
        key: Option<String>,
        #[arg(long = "model")]
        models: Vec<String>,
        #[arg(long = "account")]
        accounts: Vec<String>,
        /// Repeat for allowed servers or server/tool pairs. Use none to deny all MCP access.
        #[arg(long)]
        mcp: Vec<String>,
        /// Permit only usage, limits and authorized quota and activity queries.
        #[arg(long)]
        read_only: bool,
    },
    /// Print a short-lived credential once. Use --json to include its ID and expiry.
    Issue {
        /// Lifetime between 1m and 720h.
        #[arg(long)]
        ttl: String,
        #[arg(long, default_value = "")]
        name: String,
        /// Bound this key to an enabled issuer's grants and budgets.
        #[arg(long)]
        from: Option<String>,
        #[arg(long, alias = "model", value_delimiter = ',')]
        models: Vec<String>,
        #[arg(long, alias = "account", value_delimiter = ',')]
        accounts: Vec<String>,
        #[arg(long, value_delimiter = ',')]
        mcp: Vec<String>,
        #[arg(long, value_parser=parse_tokens)]
        tokens: Option<u64>,
        #[arg(long)]
        cost: Option<f64>,
        #[arg(long)]
        read_only: bool,
        #[arg(long)]
        json: bool,
    },
    /// Allow a named key to issue short-lived credentials.
    Issuer {
        id: String,
        #[arg(value_parser=["on","off"])]
        state: String,
    },
    /// List key IDs and scope without exposing credentials.
    List,
    /// Override the requested group's strategy. Use follow to restore inheritance.
    Routing {
        id: String,
        mode: Option<String>,
    },
    /// Show or set the OpenAI service tier (follow, standard, fast, ultrafast).
    Tier {
        id: String,
        mode: Option<String>,
    },
    /// Show or replace model names with NAME=provider/model pairs. Use none to clear.
    Aliases {
        id: String,
        names: Vec<String>,
    },
    /// Show or change read-only access. Full access keeps all configured grants and limits.
    Access {
        id: String,
        #[arg(value_parser=["read-only", "full"])]
        mode: Option<String>,
    },
    /// Show or override outgoing request masking for a key.
    #[command(alias = "masking")]
    Redact {
        id: String,
        #[arg(value_parser=["follow", "on", "off"])]
        mode: Option<String>,
    },
    /// Move a key to a position in the list, starting at one.
    Move {
        id: String,
        place: usize,
    },
    /// Show or set the maximum number of in-flight requests (1–1000 or off).
    Concurrency {
        id: String,
        cap: Option<String>,
    },
    /// Show or set the number of active conversations (1–1000 or off). Idle conversations expire after 30 minutes.
    Sessions {
        id: String,
        cap: Option<String>,
    },
    /// Manage reusable sets of pinned accounts. Use @NAME or !@NAME in account grants.
    Groups {
        #[command(subcommand)]
        command: GroupCommand,
    },
    /// Allow or deny read access to the key's own quota directory on loopback.
    Quotas {
        id: String,
        #[arg(value_parser=["on","off"])]
        state: String,
    },
    /// Permit a permanent key to use the built-in memory server within its MCP grants.
    Memory {
        id: String,
        #[arg(value_parser=["on","off"])]
        state: String,
    },
    /// Choose all models or chat models only for discovery. Does not grant access.
    Kinds {
        id: String,
        #[arg(value_parser=["chat","all"])]
        kinds: String,
    },
    /// Grant management API access to a named key. Only a local operator can change this setting.
    Admin {
        id: String,
        #[arg(value_parser=["off","local","any"])]
        level: String,
    },
    /// Set day, week, month, total, Nh, Nd or account limits. Use add PERIOD, list, reset [N], remove N or off.
    Limit {
        id: String,
        period: String,
        argument: Option<String>,
        #[arg(long = "model", value_delimiter = ',')]
        models: Vec<String>,
        #[arg(long)]
        account: Option<String>,
        #[arg(long)]
        window: Option<String>,
        #[arg(long)]
        stop_at: Option<f64>,
        #[arg(long,value_parser=parse_tokens)]
        tokens: Option<u64>,
        #[arg(long)]
        cost: Option<f64>,
        #[arg(long)]
        count_cache: bool,
    },
    Rename {
        id: String,
        name: String,
    },
    /// Replace a credential while retaining its ID, scope and enabled state.
    Rotate {
        id: String,
        /// Use --key - to read a replacement from standard input.
        #[arg(long)]
        key: Option<String>,
    },
    On {
        id: String,
    },
    Off {
        id: String,
    },
    Remove {
        id: String,
    },
    /// Replace allowed models using provider/model, provider/*, group/name, all or none.
    Models {
        id: String,
        #[arg(required = true)]
        models: Vec<String>,
    },
    /// Replace allowed MCP servers and tools using server, server/tool, all or none.
    Mcp {
        id: String,
        #[arg(required = true)]
        entries: Vec<String>,
    },
    /// Set allowed pins, provider/!id exclusions, @groups, !@groups or all.
    Accounts {
        id: String,
        #[arg(required = true)]
        accounts: Vec<String>,
    },
}

#[derive(Subcommand)]
pub(super) enum GroupCommand {
    List,
    /// Write an encrypted account group backup to a new file. Reads the passphrase on stdin.
    Export {
        file: PathBuf,
    },
    /// Preview an encrypted account group import, or apply nonconflicting additions.
    Import {
        file: PathBuf,
        #[arg(long)]
        apply: bool,
    },
    /// Preview or apply encrypted account group sync with WebDAV, S3, Azure Blob or a private GitHub repository.
    Sync(Box<super::backup_sync::Sync>),
    Add {
        name: String,
        #[arg(required = true)]
        accounts: Vec<String>,
    },
    Set {
        name: String,
        #[arg(required = true)]
        accounts: Vec<String>,
    },
    Remove {
        name: String,
    },
}

fn credential(source: Option<String>) -> Result<Option<Zeroizing<String>>> {
    let Some(source) = source else {
        return Ok(None);
    };
    ensure!(source == "-", "use --key - to read from standard input");
    if io::stdin().is_terminal() {
        return Ok(Some(Zeroizing::new(rpassword::prompt_password(
            "Gateway key: ",
        )?)));
    }
    let mut secret = Zeroizing::new(String::new());
    io::stdin().lock().take(259).read_line(&mut secret)?;
    if secret.ends_with('\n') {
        secret.pop();
        if secret.ends_with('\r') {
            secret.pop();
        }
    }
    Ok(Some(secret))
}

pub(super) fn run(root: &Path, command: Command) -> Result<()> {
    let mut custom = None;
    let mut mcp = Vec::new();
    let (action, id, label, models, accounts) = match command {
        Command::Limit {
            id,
            period,
            argument,
            models,
            account,
            window,
            stop_at,
            tokens,
            cost,
            count_cache,
        } => {
            let add = period == "add";
            let (period, index) = if add {
                (argument.context("specify a budget period")?, None)
            } else {
                ensure!(
                    argument.is_none() || matches!(period.as_str(), "remove" | "reset"),
                    "unexpected budget argument"
                );
                (period, argument.map(|s| s.parse()).transpose()?)
            };
            println!(
                "{}",
                keys::budget::edit(
                    root,
                    &id,
                    &period,
                    keys::budget::Options {
                        tokens,
                        cost,
                        count_cache,
                        models,
                        index,
                        add,
                        account,
                        window,
                        stop_at
                    }
                )?
            );
            return Ok(());
        }
        Command::Add {
            name,
            key,
            models,
            accounts,
            mcp: entries,
            read_only,
        } => {
            mcp = entries;
            custom = credential(key)?;
            (
                if read_only { "add-read-only" } else { "add" },
                String::new(),
                name,
                models,
                accounts,
            )
        }
        Command::Issuer { id, state } => ("issuer", id, state, vec![], vec![]),
        Command::Issue {
            ttl,
            name,
            from,
            models,
            accounts,
            mcp,
            tokens,
            cost,
            read_only,
            json,
        } => {
            let clean = |ids: Vec<String>| ids.into_iter().map(|id| id.trim().to_owned()).collect();
            let result = keys::issue(
                root,
                from.as_deref(),
                keys::Issue {
                    ttl,
                    name,
                    models: clean(models),
                    accounts: clean(accounts),
                    mcp: clean(mcp),
                    tokens,
                    cost,
                    read_only,
                },
            )?;
            if json {
                println!("{result}");
            } else {
                println!(
                    "{}",
                    result["key"]
                        .as_str()
                        .context("missing issued credential")?
                );
            }
            return Ok(());
        }
        Command::List => ("list", String::new(), String::new(), vec![], vec![]),
        Command::Concurrency { id, cap: None }
        | Command::Routing { id, mode: None }
        | Command::Tier { id, mode: None }
        | Command::Sessions { id, cap: None }
        | Command::Access { id, mode: None }
        | Command::Redact { id, mode: None } => ("show", id, String::new(), vec![], vec![]),
        Command::Access {
            id,
            mode: Some(mode),
        } => ("access", id, mode, vec![], vec![]),
        Command::Routing {
            id,
            mode: Some(mode),
        } => ("routing", id, mode, vec![], vec![]),
        Command::Redact {
            id,
            mode: Some(mode),
        } => ("redact", id, mode, vec![], vec![]),
        Command::Tier {
            id,
            mode: Some(mode),
        } => ("tier", id, mode, vec![], vec![]),
        Command::Aliases { id, names } if names.is_empty() => {
            ("show", id, String::new(), vec![], vec![])
        }
        Command::Aliases { id, names } => {
            let mut aliases = std::collections::BTreeMap::new();
            if names != ["none"] {
                for pair in &names {
                    let (name, model) = pair
                        .split_once('=')
                        .context("expected NAME=provider/model or none")?;
                    ensure!(
                        aliases.insert(name, model).is_none(),
                        "duplicate model name"
                    );
                }
            }
            (
                "aliases",
                id,
                nextjson::json!(aliases).to_string(),
                vec![],
                vec![],
            )
        }
        Command::Move { id, place } => ("move", id, place.to_string(), vec![], vec![]),
        Command::Concurrency { id, cap: Some(cap) } => ("concurrency", id, cap, vec![], vec![]),
        Command::Sessions { id, cap: Some(cap) } => ("sessions", id, cap, vec![], vec![]),
        Command::Admin { id, level } => ("admin", id, level, vec![], vec![]),
        Command::Kinds { id, kinds } => (
            if kinds == "chat" {
                "kinds-chat"
            } else {
                "kinds-all"
            },
            id,
            String::new(),
            vec![],
            vec![],
        ),
        Command::Memory { id, state } => (
            if state == "on" {
                "memory-on"
            } else {
                "memory-off"
            },
            id,
            String::new(),
            vec![],
            vec![],
        ),
        Command::Quotas { id, state } => (
            if state == "on" {
                "quotas-on"
            } else {
                "quotas-off"
            },
            id,
            String::new(),
            vec![],
            vec![],
        ),
        Command::Groups { command } => {
            let (action, name, accounts) = match command {
                GroupCommand::Export { file } => {
                    println!(
                        "{}",
                        keys::account_groups::export(root, &file, &super::backup_passphrase()?)?
                    );
                    return Ok(());
                }
                GroupCommand::Import { file, apply } => {
                    println!(
                        "{}",
                        keys::account_groups::import(
                            root,
                            &file,
                            &super::backup_passphrase()?,
                            apply
                        )?
                    );
                    return Ok(());
                }
                GroupCommand::Sync(sync) => {
                    let (url, password) = sync.destination()?;
                    println!(
                        "{}",
                        keys::account_groups::synchronize(
                            root,
                            &url,
                            sync.user(),
                            &password,
                            &super::backup_passphrase()?,
                            sync.apply.as_deref()
                        )?
                    );
                    return Ok(());
                }
                GroupCommand::List => ("groups", String::new(), vec![]),
                GroupCommand::Add { name, accounts } => ("group-add", name, accounts),
                GroupCommand::Set { name, accounts } => ("group-set", name, accounts),
                GroupCommand::Remove { name } => ("group-remove", name, vec![]),
            };
            (action, String::new(), name, vec![], accounts)
        }
        Command::Rename { id, name } => ("rename", id, name, vec![], vec![]),
        Command::Rotate { id, key } => {
            custom = credential(key)?;
            ("rotate", id, String::new(), vec![], vec![])
        }
        Command::On { id } => ("on", id, String::new(), vec![], vec![]),
        Command::Off { id } => ("off", id, String::new(), vec![], vec![]),
        Command::Remove { id } => ("remove", id, String::new(), vec![], vec![]),
        Command::Models { id, models } => ("models", id, String::new(), models, vec![]),
        Command::Mcp { id, entries } => {
            mcp = entries;
            ("mcp", id, String::new(), vec![], vec![])
        }
        Command::Accounts { id, accounts } => ("accounts", id, String::new(), vec![], accounts),
    };
    println!(
        "{}",
        keys::manage_scoped(
            root,
            action,
            &id,
            &label,
            keys::Scope {
                models,
                accounts,
                mcp
            },
            custom.as_ref().map(|v| v.as_str())
        )?
    );
    Ok(())
}
