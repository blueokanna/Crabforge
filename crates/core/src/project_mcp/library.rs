use super::{Edit as NativeEdit, View as NativeView, edit_native, json_document, name, target};
use crate::{config::read_limited, project_instructions::replace};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
};
use toml_edit::{Array, DocumentMut, InlineTable, value};
use url::Url;

mod backup;
pub mod oauth;
pub(crate) mod sync;
mod variables;
pub use backup::import_backup;
pub(crate) use variables::expand;

const MAX_LIBRARY: usize = 4 * 1024 * 1024;

#[derive(PartialEq, Eq, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub(crate) struct Config {
    pub(crate) transport: String,
    pub(crate) command: Option<String>,
    pub(crate) args: Option<Vec<String>>,
    pub(crate) env: Option<BTreeMap<String, String>>,
    pub(crate) url: Option<String>,
    pub(crate) headers: Option<BTreeMap<String, String>>,
    #[njson(skip_serializing_if = "Option::is_none")]
    opencode_protocol: Option<String>,
    #[njson(default, skip_serializing_if = "std::ops::Not::not")]
    hidden: bool,
    #[njson(default, skip_serializing_if = "String::is_empty")]
    hub: String,
    #[njson(
        default,
        alias = "disabledTools",
        skip_serializing_if = "BTreeSet::is_empty"
    )]
    pub(crate) disabled_tools: BTreeSet<String>,
    #[njson(
        default,
        alias = "idleTimeout",
        skip_serializing_if = "Option::is_none"
    )]
    idle_timeout: Option<u32>,
    #[njson(
        default,
        alias = "keepAlive",
        skip_serializing_if = "std::ops::Not::not"
    )]
    keep_alive: bool,
    #[njson(skip)]
    pub(crate) grant: Option<oauth::Grant>,
}

pub(crate) fn valid_tool(name: &str) -> bool {
    (1..=128).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

impl Config {
    pub(crate) fn fingerprint(&self) -> Result<[u8; 32]> {
        let mut digest = Sha256::new().chain_update(encode(self)?);
        if let Some(grant) = &self.grant {
            digest.update(grant.epoch.as_bytes());
        }
        Ok(digest.finalize().into())
    }

    fn shared(&self) -> bool {
        !self.hidden && self.hub != "direct"
    }

    pub(crate) fn idle(&self) -> Option<std::time::Duration> {
        (!self.keep_alive).then(|| {
            std::time::Duration::from_secs(u64::from(
                self.idle_timeout
                    .filter(|&seconds| seconds > 0)
                    .unwrap_or(600),
            ))
        })
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.hub.as_str(), "" | "shared" | "direct"),
            "MCP hub must be shared or direct"
        );
        ensure!(
            self.disabled_tools.len() <= 8192 && self.disabled_tools.iter().all(|s| valid_tool(s)),
            "invalid disabled MCP tool name or too many tools"
        );
        ensure!(
            !self.keep_alive || self.idle_timeout.unwrap_or_default() == 0,
            "choose either an idle timeout or keep-alive for MCP"
        );
        ensure!(
            self.opencode_protocol.as_deref().is_none_or(|protocol| {
                self.transport == "stdio" && matches!(protocol, "auto" | "legacy" | "2026-07-28")
            }),
            "OpenCode protocol for stdio must be auto, legacy or 2026-07-28"
        );
        match self.transport.as_str() {
            "stdio" => ensure!(
                self.command
                    .as_deref()
                    .is_some_and(|text| !text.trim().is_empty())
                    && self.url.is_none()
                    && self.headers.is_none(),
                "a stdio server needs a command and accepts args and env"
            ),
            "http" | "sse" => {
                let url = Url::parse(self.url.as_deref().context("the server needs a URL")?)?;
                ensure!(
                    matches!(url.scheme(), "http" | "https")
                        && url.has_host()
                        && url.username().is_empty()
                        && url.password().is_none()
                        && self.command.is_none()
                        && self.args.is_none()
                        && self.env.is_none(),
                    "a remote server needs an HTTP or HTTPS URL and accepts headers"
                );
            }
            _ => anyhow::bail!("MCP transport must be stdio, http or sse"),
        }
        Ok(())
    }

    fn native(&self, agent: &str) -> Result<String> {
        self.check_direct()?;
        ensure!(
            self.disabled_tools.is_empty() || agent == "codex",
            "{agent} requires the MCP router to enforce disabled tools"
        );
        let stdio = self.transport == "stdio";
        let command = self.command.as_deref().unwrap_or_default();
        let args = self.args.as_deref().unwrap_or_default();
        let url = self.url.as_deref().unwrap_or_default();
        let sse = self.transport == "sse";
        ensure!(
            !sse || !matches!(
                agent,
                "agy" | "antigravity" | "codex" | "grok" | "pi" | "trae-cn"
            ),
            "{agent} project MCP requires stdio or streamable HTTP"
        );
        if matches!(agent, "codex" | "grok") {
            let mut document = DocumentMut::new();
            if !self.disabled_tools.is_empty() {
                document["disabled_tools"] = value(
                    self.disabled_tools
                        .iter()
                        .map(String::as_str)
                        .collect::<Array>(),
                );
            }
            let (key, fields) = if stdio {
                document["command"] = value(command);
                document["args"] = value(args.iter().map(String::as_str).collect::<Array>());
                ("env", &self.env)
            } else {
                document["url"] = value(url);
                (
                    if agent == "codex" {
                        "http_headers"
                    } else {
                        "headers"
                    },
                    &self.headers,
                )
            };
            if let Some(fields) = fields {
                if agent == "codex" {
                    self.codex_fields(&mut document, key, fields)?;
                    return Ok(document.to_string());
                }
                let mut table = InlineTable::new();
                for (key, val) in fields {
                    table.insert(key, val.as_str().into());
                }
                document[key] = value(table);
            }
            return Ok(document.to_string());
        }
        let typed = matches!(agent, "claude" | "codebuddy" | "droid" | "zcode");
        let entry = if stdio && agent == "opencode" {
            let command = std::iter::once(command)
                .chain(args.iter().map(String::as_str))
                .collect::<Vec<_>>();
            let mut entry =
                nextjson::Map::from_iter([("type", json!("local")), ("command", json!(command))]);
            if let Some(env) = &self.env {
                entry.insert("environment".into(), json!(Self::opencode_fields(env)?));
            }
            if let Some(protocol) = &self.opencode_protocol {
                entry.insert("protocol".into(), json!(protocol));
            }
            entry
        } else if stdio {
            let mut entry =
                nextjson::Map::from_iter([("command", json!(command)), ("args", json!(args))]);
            if typed {
                entry.insert("type".into(), json!("stdio"));
            }
            if let Some(env) = &self.env {
                entry.insert("env".into(), json!(env));
            }
            entry
        } else {
            let key = match agent {
                "agy" | "antigravity" => "serverUrl",
                "qwen" if !sse => "httpUrl",
                _ => "url",
            };
            let mut entry = nextjson::Map::from_iter([(key, json!(url))]);
            if agent == "opencode" {
                entry.insert("type".into(), json!("remote"));
            } else if typed || matches!(agent, "qoder" | "qoder-cn") {
                entry.insert("type".into(), json!(self.transport));
            }
            if let Some(headers) = &self.headers {
                let headers = if agent == "opencode" {
                    json!(Self::opencode_fields(headers)?)
                } else {
                    json!(headers)
                };
                entry.insert("headers".into(), headers);
            }
            entry
        };
        encode(&nextjson::Value::Object(entry))
    }
}

pub(crate) fn bundle_config(server_name: &str, source: &nextjson::Value) -> Result<String> {
    use nextjson::Value;
    name(server_name)?;
    let object = source
        .as_object()
        .context("expected an MCP server object")?;
    ensure!(
        object
            .keys()
            .all(|key| matches!(key, "type" | "command" | "args" | "env" | "url" | "headers")),
        "the MCP server uses unsupported fields"
    );
    let transport = match object.get("type") {
        Some(value) => value.as_str().context("expected an MCP transport string")?,
        None if object.get("url").is_some() => "http",
        None => "stdio",
    };
    let mut converted = object.clone();
    converted.remove("type");
    converted.insert("transport".into(), json!(transport));
    let config: Config =
        nextjson::from_value(Value::Object(converted)).map_err(anyhow::Error::msg)?;
    config.validate()?;
    encode(&config)
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, NsonDeserialize, NsonSerialize)]
struct Assignment {
    project: String,
    agent: String,
}

const HUB: &str = "crabforge";

impl Assignment {
    fn routed(&self) -> bool {
        matches!(
            self.agent.as_str(),
            "claude" | "codex" | "grok" | "opencode" | "qwen"
        )
    }

    fn matches_scope(&self, scope: &str) -> bool {
        match scope.split_once('/') {
            None => self.agent == scope,
            Some((agent, project)) => self.agent == agent && hash(&self.project) == project,
        }
    }

    fn hub(&self, listen: std::net::SocketAddr) -> Result<String> {
        use crate::client_setup::{GATEWAY_KEY_ENV, local_address};
        ensure!(
            listen.port() != 0,
            "a fixed gateway port is required to sync the MCP router"
        );
        let url = format!(
            "http://{}/mcp/crabforge/hub/{}/{}",
            local_address(listen),
            self.agent,
            hash(&self.project)
        );
        let bearer = format!("Bearer ${{{GATEWAY_KEY_ENV}}}");
        match self.agent.as_str() {
            "codex" | "grok" => {
                let mut doc = DocumentMut::new();
                doc["url"] = value(url);
                if self.agent == "codex" {
                    doc["bearer_token_env_var"] = value(GATEWAY_KEY_ENV);
                } else {
                    let mut headers = InlineTable::new();
                    headers.insert("Authorization", bearer.into());
                    doc["headers"] = value(headers);
                }
                Ok(doc.to_string())
            }
            "claude" => {
                encode(&json!({"type":"http","url":url,"headers":{"Authorization":bearer}}))
            }
            "qwen" => encode(&json!({"httpUrl":url,"headers":{"Authorization":bearer}})),
            "opencode" => encode(
                &json!({"type":"remote","url":url,"headers":{"Authorization":format!("Bearer {{env:{GATEWAY_KEY_ENV}}}")}}),
            ),
            _ => anyhow::bail!("unsupported MCP router client"),
        }
    }
}

#[derive(NsonDeserialize, NsonSerialize)]
struct Server {
    config: Config,
    assignments: BTreeSet<Assignment>,
    #[njson(default, skip_serializing_if = "Option::is_none")]
    oauth: Option<oauth::Accounts>,
    #[njson(default, skip_serializing_if = "String::is_empty")]
    instance: String,
}

#[derive(Clone, PartialEq, Eq, NsonDeserialize, NsonSerialize)]
struct Placement {
    name: String,
    assignment: Assignment,
    path: String,
    content: String,
}

#[derive(NsonDeserialize, NsonSerialize)]
struct Pending {
    name: String,
    assignment: Assignment,
    path: String,
    revision: String,
    content: Option<String>,
}

#[derive(Default, NsonDeserialize, NsonSerialize)]
struct Store {
    servers: BTreeMap<String, Server>,
    applied: Vec<Placement>,
    pending: Option<Pending>,
    // Publish definitions and their comparison digests in the same replace.
    #[njson(default, skip_serializing_if = "BTreeMap::is_empty")]
    sync_baselines: BTreeMap<String, crate::backup_sync::named::Baseline>,
}

#[derive(NsonSerialize)]
struct Entry<'a> {
    name: &'a str,
    revision: String,
    server: &'a Server,
    #[njson(skip_serializing_if = "Option::is_none")]
    sign_in: Option<&'static str>,
}

#[derive(Clone, NsonSerialize)]
struct Status {
    name: String,
    project: String,
    agent: String,
    path: Option<String>,
    status: &'static str,
    detail: Option<String>,
}

#[derive(NsonSerialize)]
struct Report<'a> {
    servers: Vec<Entry<'a>>,
    placements: Vec<Status>,
}

struct Reconciliation<'a> {
    dir: &'a Path,
    path: &'a Path,
    sync: bool,
}

pub enum Edit {
    Read,
    Save {
        name: String,
        source: String,
        expected: Option<String>,
    },
    Assign {
        name: String,
        project: PathBuf,
        agent: String,
        enabled: bool,
        expected: String,
    },
    Remove {
        name: String,
        expected: String,
    },
    Sync,
}

fn encode(data: &impl NsonSerialize) -> Result<String> {
    nextjson::to_string(data).map_err(anyhow::Error::msg)
}

fn hash(data: &str) -> String {
    hex::encode(Sha256::digest(data))
}

fn revision(server: &Server) -> Result<String> {
    Ok(hash(&encode(server)?))
}

fn placement_view(dir: &Path, assignment: &Assignment) -> Result<NativeView> {
    edit_native(
        dir,
        Path::new(&assignment.project),
        &assignment.agent,
        NativeEdit::Read,
        |_| Ok(()),
    )
}

impl Store {
    fn load(path: &Path) -> Result<Self> {
        match read_limited(path, MAX_LIBRARY) {
            Ok(bytes) => {
                let mut store: Self = nextjson::from_slice(&bytes).map_err(anyhow::Error::msg)?;
                for server in store.servers.values_mut() {
                    server
                        .assignments
                        .retain(|assignment| assignment.agent != "gemini");
                }
                store
                    .applied
                    .retain(|record| record.assignment.agent != "gemini");
                if store
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.assignment.agent == "gemini")
                {
                    store.pending = None;
                }
                Ok(store)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
    }

    fn contents(&self) -> Result<String> {
        let text = encode(self)?;
        ensure!(
            text.len() <= MAX_LIBRARY,
            "MCP library exceeds its size limit"
        );
        Ok(text)
    }

    fn save(&self, path: &Path) -> Result<()> {
        replace(path, &self.contents()?)
    }

    fn current(&self, name: &str, expected: &str) -> Result<&Server> {
        let server = self
            .servers
            .get(name)
            .context("MCP library entry was removed")?;
        ensure!(
            revision(server)? == expected,
            "MCP library entry changed; reload it"
        );
        Ok(server)
    }

    fn finish(&mut self, path: &Path, committed: bool) -> Result<()> {
        let pending = self
            .pending
            .take()
            .context("missing MCP library operation")?;
        let original = self.applied.clone();
        if committed {
            self.applied
                .retain(|record| record.name != pending.name || record.path != pending.path);
            if let Some(content) = &pending.content {
                self.applied.push(Placement {
                    name: pending.name.clone(),
                    assignment: pending.assignment.clone(),
                    path: pending.path.clone(),
                    content: content.clone(),
                });
            }
        }
        if let Err(error) = self.save(path) {
            self.pending = Some(pending);
            self.applied = original;
            return Err(error);
        }
        Ok(())
    }

    fn recover(&mut self, dir: &Path, path: &Path) -> Result<()> {
        if let Some(pending) = &self.pending {
            let view = placement_view(dir, &pending.assignment)
                .with_context(|| format!("recover MCP library operation at {}", pending.path))?;
            let committed = view.path == pending.path && view.revision == pending.revision;
            self.finish(path, committed)?;
        }
        Ok(())
    }

    fn publish(
        &mut self,
        workspace: &Reconciliation<'_>,
        name: &str,
        assignment: &Assignment,
        previous: NativeView,
        source: Option<String>,
    ) -> Result<&'static str> {
        let Reconciliation { dir, path, sync } = *workspace;
        let current = previous.servers.get(name);
        let owned = self
            .applied
            .iter()
            .find(|record| record.name == name && record.path == previous.path);
        if let Some(current) = current {
            if owned.is_none_or(|record| record.content != hash(current)) {
                return Ok("conflict");
            }
        } else if source.is_none() {
            if sync && owned.is_some() {
                self.applied
                    .retain(|record| record.name != name || record.path != previous.path);
                self.save(path)?;
            }
            return Ok("removed");
        }
        let remove = source.is_none();
        let edit = if let Some(source) = source {
            if let Some(current) = current {
                let same = if previous.syntax == "toml" {
                    current.trim() == source.trim()
                } else {
                    encode(&json_document(current)?)? == source
                };
                if same {
                    return Ok("applied");
                }
            }
            NativeEdit::Save {
                name: name.into(),
                source,
                expected: Some(previous.revision),
                replace: current.is_some(),
            }
        } else {
            NativeEdit::Remove {
                name: name.into(),
                expected: previous.revision,
            }
        };
        if !sync || self.pending.is_some() {
            return Ok("pending");
        }
        let result = edit_native(
            dir,
            Path::new(&assignment.project),
            &assignment.agent,
            edit,
            |after| {
                let content = after.servers.get(name).map(|text| hash(text));
                ensure!(
                    content.is_none() == remove,
                    "another MCP entry with that name exists"
                );
                self.pending = Some(Pending {
                    name: name.into(),
                    assignment: assignment.clone(),
                    path: after.path.clone(),
                    revision: after.revision.clone(),
                    content,
                });
                self.save(path)
            },
        );
        if result.is_ok() {
            self.finish(path, true)?;
        } else {
            self.recover(dir, path)?;
        }
        result?;
        Ok(if remove { "removed" } else { "applied" })
    }
}

/// A single read covers the entire pool, including project-specific sessions.
struct LiveServer {
    fingerprint: [u8; 32],
    assignments: BTreeSet<String>,
    private: bool,
}
pub(crate) struct LiveServers(BTreeMap<String, LiveServer>);

impl LiveServers {
    pub(crate) fn visible<'a>(
        &'a self,
        scope: Option<&'a str>,
        owner: bool,
    ) -> impl Iterator<Item = (&'a str, &'a [u8; 32])> {
        self.0.iter().filter_map(move |(name, server)| {
            ((owner || !server.private) && scope.is_none_or(|s| server.assignments.contains(s)))
                .then_some((name.as_str(), &server.fingerprint))
        })
    }

    pub(crate) fn read(dir: &Path) -> Result<Self> {
        let store = Store::load(&dir.join("project-mcp/library.json"))?;
        let mut current = BTreeMap::new();
        for (name, mut server) in store.servers {
            if server.config.shared() && server.config.validate().is_ok() {
                server.attach_grant(dir, &name)?;
                // Do the path hashing once on the blocking reader. An event
                // stream only needs to test membership in its own scope.
                let mut scopes = BTreeSet::new();
                for assignment in server.assignments {
                    scopes.insert(format!(
                        "{}/{}",
                        assignment.agent,
                        hash(&assignment.project)
                    ));
                    scopes.insert(assignment.agent);
                }
                current.insert(
                    name,
                    LiveServer {
                        fingerprint: server.config.fingerprint()?,
                        assignments: scopes,
                        private: server.oauth.is_some(),
                    },
                );
            }
        }
        Ok(Self(current))
    }

    pub(crate) fn permits(&self, name: &str, scope: Option<&str>, fingerprint: &[u8; 32]) -> bool {
        self.0.get(name).is_some_and(|server| {
            fingerprint == &server.fingerprint
                && scope.is_none_or(|scope| server.assignments.contains(scope))
        })
    }
}

/// Read one atomically published snapshot without applying project edits.
pub(crate) fn gateway_servers(dir: &Path, agent: Option<&str>) -> Result<BTreeMap<String, Config>> {
    let store = Store::load(&dir.join("project-mcp/library.json"))?;
    let mut entries = BTreeMap::new();
    for (id, mut server) in store.servers {
        if !server.config.shared() {
            continue;
        }
        if agent.is_some_and(|a| {
            !server
                .assignments
                .iter()
                .any(|entry| entry.matches_scope(a))
        }) {
            continue;
        }
        name(&id)?;
        server.config.validate()?;
        server.attach_grant(dir, &id)?;
        entries.insert(id, server.config);
    }
    Ok(entries)
}

fn lock_library(library: &Path) -> Result<File> {
    lock_library_while(library, None)
}

fn lock_library_while(library: &Path, active: Option<&dyn Fn() -> bool>) -> Result<File> {
    fs::create_dir_all(library)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(library.join("library.lock"))?;
    crate::config::acquire_lock(&lock, active)?;
    Ok(lock)
}

pub fn edit(dir: &Path, edit: Edit) -> Result<String> {
    let (store, placements) = reconcile(dir, edit, false)?;
    let servers = store
        .servers
        .iter()
        .map(|(name, server)| {
            Ok(Entry {
                name,
                revision: revision(server)?,
                server,
                sign_in: server.sign_in_status(),
            })
        })
        .collect::<Result<_>>()?;
    encode(&Report {
        servers,
        placements,
    })
}

/// Reconcile supported project files after a router or address change. Never
/// return the library data (which can contain upstream credentials) here.
pub fn sync_router(dir: &Path) -> Result<()> {
    if !dir.join("project-mcp/library.json").try_exists()? {
        return Ok(());
    }
    let (_, placements) = reconcile(dir, Edit::Sync, true)?;
    let mut issues = placements
        .iter()
        .filter(|s| !matches!(s.status, "applied" | "removed"));
    if let Some(first) = issues.next() {
        anyhow::bail!(
            "{} project MCP entries need attention. {} ({}, {}) — {}",
            1 + issues.count(),
            first.name,
            first.agent,
            first.project,
            first.detail.as_deref().unwrap_or(first.status)
        );
    }
    Ok(())
}

fn reconcile(dir: &Path, edit: Edit, router_only: bool) -> Result<(Store, Vec<Status>)> {
    let library = dir.join("project-mcp");
    let _lock = lock_library(&library)?;
    let path = library.join("library.json");
    let mut store = Store::load(&path)?;
    let settings = crate::config::load(dir)?;
    let routed =
        |a: &Assignment, config: &Config| settings.mcp_router && a.routed() && config.shared();
    let sync = !matches!(edit, Edit::Read);
    if sync {
        store.recover(dir, &path)?;
    }
    match edit {
        Edit::Read | Edit::Sync => {}
        Edit::Save {
            name: key,
            source,
            expected,
        } => {
            name(&key)?;
            ensure!(
                source.len() <= super::MAX_SERVER,
                "MCP library entry exceeds its size limit"
            );
            let config: Config = nextjson::from_str(&source).map_err(anyhow::Error::msg)?;
            config.validate()?;
            let assignments = if let Some(expected) = expected {
                store.current(&key, &expected)?.assignments.clone()
            } else {
                ensure!(
                    !store.servers.contains_key(&key),
                    "MCP server already exists in the library"
                );
                BTreeSet::new()
            };
            for assignment in assignments
                .iter()
                .filter(|a| !config.hidden && !routed(a, &config))
            {
                config.native(&assignment.agent)?;
            }
            let previous = store.servers.get(&key);
            let oauth = previous
                .filter(|s| {
                    s.config.url == config.url
                        && s.config.transport == config.transport
                        && oauth::compatible(&config)
                })
                .and_then(|s| s.oauth.clone());
            let detached = previous
                .and_then(|s| s.oauth.as_ref())
                .filter(|_| oauth.is_none())
                .cloned();
            store.servers.insert(
                key,
                Server {
                    config,
                    assignments,
                    oauth,
                    instance: oauth::random()?,
                },
            );
            store.save(&path)?;
            if let Some(accounts) = detached {
                accounts.forget(dir)?;
            }
        }
        Edit::Assign {
            name,
            project,
            agent,
            enabled,
            expected,
        } => {
            target(&agent)?;
            let server = store.current(&name, &expected)?;
            let project = project.canonicalize().context("open the project folder")?;
            ensure!(project.is_dir(), "expected a project folder");
            let assignment = Assignment {
                project: project
                    .into_os_string()
                    .into_string()
                    .ok()
                    .context("project path is not UTF-8")?,
                agent,
            };
            let mut assignments = server.assignments.clone();
            if enabled {
                if !server.config.hidden && !routed(&assignment, &server.config) {
                    server.config.native(&assignment.agent)?;
                }
                assignments.insert(assignment);
            } else {
                assignments.remove(&assignment);
            }
            store
                .servers
                .get_mut(&name)
                .expect("validated server")
                .assignments = assignments;
            store.save(&path)?;
        }
        Edit::Remove { name, expected } => {
            store.current(&name, &expected)?;
            let removed = store.servers.remove(&name);
            store.save(&path)?;
            if let Some(accounts) = removed.and_then(|s| s.oauth) {
                accounts.forget(dir)?;
            }
        }
    }

    let mut placements = Vec::new();
    let workspace = Reconciliation {
        dir,
        path: &path,
        sync,
    };
    let mut desired = BTreeMap::<(String, Assignment), Vec<String>>::new();
    for (name, server) in &store.servers {
        for assignment in &server.assignments {
            if server.config.hidden || (router_only && !assignment.routed()) {
                continue;
            }
            let target = if routed(assignment, &server.config) {
                HUB
            } else {
                name
            };
            desired
                .entry((target.to_owned(), assignment.clone()))
                .or_default()
                .push(name.clone());
        }
    }
    let mut kept = BTreeSet::new();
    let mut blocked = BTreeSet::new();
    for ((name, assignment), members) in desired {
        let result = placement_view(dir, &assignment);
        let mut status = Status::new(&name, &assignment);
        let applied = (|| {
            let view = result?;
            status.path = Some(view.path.clone());
            let through_hub = routed(&assignment, &store.servers[&members[0]].config);
            ensure!(members.iter().all(|member| routed(&assignment, &store.servers[member].config) == through_hub), "a direct server named crabforge conflicts with the MCP hub");
            let source = if through_hub {
                assignment.hub(settings.listen)?
            } else {
                store.servers[&name].config.native(&assignment.agent)?
            };
            let location = (name.clone(), view.path.clone());
            let outcome = store.publish(&workspace, &name, &assignment, view, Some(source));
            if matches!(outcome, Ok("applied" | "pending")) {
                kept.insert(location);
            }
            outcome
        })();
        // Keep the last working placement until the replacement is published.
        if !matches!(applied, Ok("applied")) {
            blocked.insert(assignment.clone());
        }
        status.record(applied);
        placements.extend(members.into_iter().map(|name| Status {
            name,
            ..status.clone()
        }));
    }
    for old in store.applied.clone() {
        // A failed transition must not keep a revoked direct assignment alive.
        // Retain only the hub or a server that is still assigned here.
        let replacing = store
            .servers
            .get(&old.name)
            .map_or(old.name == HUB, |server| {
                !server.config.hidden
                    && server.assignments.contains(&old.assignment)
                    && server.config.disabled_tools.is_empty()
                    && server.config.check_direct().is_ok()
            });
        // Claude and CodeBuddy can both own the same .mcp.json entry. A
        // router-only pass skips CodeBuddy, but it still needs its direct row.
        let shared_direct = router_only
            && old.assignment.agent == "claude"
            && store.servers.get(&old.name).is_some_and(|server| {
                !server.config.hidden
                    && server.assignments.iter().any(|other| {
                        other.agent == "codebuddy"
                            && other.project == old.assignment.project
                            && placement_view(dir, other).is_ok_and(|view| view.path == old.path)
                    })
            });
        if shared_direct
            || (router_only && !old.assignment.routed())
            || (replacing && blocked.contains(&old.assignment))
            || kept.contains(&(old.name.clone(), old.path.clone()))
        {
            continue;
        }
        let mut status = Status::new(&old.name, &old.assignment);
        status.path = Some(old.path.clone());
        status.record((|| {
            let view = placement_view(dir, &old.assignment)?;
            ensure!(
                view.path == old.path,
                "project MCP configuration moved; restore the original path to sync it"
            );
            store.publish(&workspace, &old.name, &old.assignment, view, None)
        })());
        if let Some(existing) = placements.iter_mut().find(|s| {
            s.name == status.name && s.project == status.project && s.agent == status.agent
        }) {
            // A retained direct entry and its replacement hub share a row.
            // Show the cleanup conflict so an applied hub cannot hide it.
            if status.status != "removed" && existing.status == "applied" {
                *existing = status;
            }
        } else {
            placements.push(status);
        }
    }
    placements.sort_by(|a, b| {
        (&a.name, &a.project, &a.agent, &a.path).cmp(&(&b.name, &b.project, &b.agent, &b.path))
    });
    Ok((store, placements))
}

impl Status {
    fn new(name: &str, assignment: &Assignment) -> Self {
        Self {
            name: name.into(),
            project: assignment.project.clone(),
            agent: assignment.agent.clone(),
            path: None,
            status: "error",
            detail: None,
        }
    }

    fn record(&mut self, result: Result<&'static str>) {
        match result {
            Ok(status) => self.status = status,
            Err(error) => self.detail = Some(format!("{error:#}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::Value;

    const SERVER: &str =
        r#"{"transport":"stdio","command":"diagnostics","args":["--measure"],"env":{"UNIT":"ms"}}"#;

    fn report(dir: &Path, change: Edit) -> Result<Value> {
        nextjson::from_str(&edit(dir, change)?).map_err(anyhow::Error::msg)
    }

    fn server_revision(view: &Value) -> String {
        view.pointer("/servers/0/revision")
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn shared_credentials_stay_out_of_projects_and_a_failed_hub_cannot_bypass_exclusions()
    -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join("data");
        let file = root.path().join(".mcp.json");
        let toggle = |port: u16, on: bool| {
            crate::config::save_and_sync_projects(
                &dir,
                &crate::config::snapshot(&dir)?,
                &json!({"listen":format!("127.0.0.1:{port}"),"mcp_router":on}).to_string(),
            )
        };
        let save = |source: String, expected| {
            report(
                &dir,
                Edit::Save {
                    name: "private".into(),
                    source,
                    expected,
                },
            )
        };
        let first = save(SERVER.into(), None)?;
        let assigned = report(
            &dir,
            Edit::Assign {
                name: "private".into(),
                project: root.path().into(),
                agent: "claude".into(),
                enabled: true,
                expected: server_revision(&first),
            },
        )?;
        assert!(toggle(0, true).is_err());
        assert!(fs::read_to_string(&file)?.contains("diagnostics"));
        let restricted = save(
            r#"{"transport":"stdio","command":"diagnostics","disabled_tools":["write"]}"#.into(),
            Some(server_revision(&assigned)),
        )?;
        assert!(!fs::read_to_string(&file)?.contains("diagnostics"));
        toggle(4001, true)?;
        let private = save(r#"{"transport":"http","url":"https://example.org/rpc","headers":{"Authorization":"Bearer fixture-private"}}"#.into(),Some(server_revision(&restricted)))?;
        let error = toggle(4001, false).unwrap_err();
        assert!(!format!("{error:#}").contains("fixture-private"));
        report(&dir, Edit::Sync)?;
        let text = fs::read_to_string(&file)?;
        assert!(text.contains("/mcp/crabforge/hub/") && !text.contains("fixture-private"));
        save(r#"{"transport":"http","url":"https://example.org/rpc","headers":{"Authorization":"Bearer ${MCP_CREDENTIAL}"}}"#.into(),Some(server_revision(&private)))?;
        let text = fs::read_to_string(&file)?;
        assert!(text.contains("${MCP_CREDENTIAL}") && !text.contains("/mcp/crabforge/hub/"));
        Ok(())
    }

    #[test]
    fn automatic_router_sync_respects_shared_files_and_per_server_policy() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join("data");
        let project = root.path();
        let file = project.join(".mcp.json");
        let set = |port: u16, on: bool| {
            crate::config::save_and_sync_projects(
                &dir,
                &crate::config::snapshot(&dir)?,
                &json!({"listen":format!("127.0.0.1:{port}"),"mcp_router":on}).to_string(),
            )
        };
        let save = |extra: Value, expected| {
            let mut config = json!({"transport":"stdio","command":"diagnostics"});
            config
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            report(
                &dir,
                Edit::Save {
                    name: "check".into(),
                    source: config.to_string(),
                    expected,
                },
            )
        };
        let assign = |agent: &str, enabled: bool, current: &Value| {
            report(
                &dir,
                Edit::Assign {
                    name: "check".into(),
                    project: project.into(),
                    agent: agent.into(),
                    enabled,
                    expected: server_revision(current),
                },
            )
        };
        let saved = save(json!({}), None)?;
        let first = assign("claude", true, &saved)?;
        let both = assign("codebuddy", true, &first)?;
        set(3133, true)?;
        let text = fs::read_to_string(&file)?;
        assert!(
            text.contains("diagnostics") && text.contains("3133/mcp/"),
            "{text}"
        );
        let just_claude = assign("codebuddy", false, &both)?;
        assert!(!fs::read_to_string(&file)?.contains("diagnostics"));
        set(3135, true)?;
        let text = fs::read_to_string(&file)?;
        assert!(text.contains("3135/mcp/"));
        assert!(set(0, true).is_err());
        assert_eq!(text, fs::read_to_string(&file)?);
        set(3133, true)?;
        let direct = save(json!({"hub":"direct"}), Some(server_revision(&just_claude)))?;
        assert!(gateway_servers(&dir, None)?.is_empty());
        let text = fs::read_to_string(&file)?;
        assert!(text.contains("diagnostics") && !text.contains("/mcp/"));
        let hidden = save(json!({"hidden":true}), Some(server_revision(&direct)))?;
        assert!(!fs::read_to_string(&file)?.contains("diagnostics"));
        assert!(gateway_servers(&dir, None)?.is_empty());
        let enabled = save(json!({"keep_alive":true}), Some(server_revision(&hidden)))?;
        assert_eq!(gateway_servers(&dir, None)?["check"].idle(), None);
        assert!(fs::read_to_string(&file)?.contains("3133/mcp/"));
        set(3133, false)?;
        assert!(fs::read_to_string(&file)?.contains("diagnostics"));
        assert!(
            save(
                json!({"disabled_tools":["write"]}),
                Some(server_revision(&enabled))
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn failed_router_transition_cleans_revoked_entries_and_reports_manual_edits() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join("data");
        let file = root.path().join(".mcp.json");
        let revision = |name: &str| -> Result<String> {
            let rows = report(&dir, Edit::Read)?;
            let row = rows["servers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["name"].as_str() == Some(name))
                .unwrap();
            Ok(row["revision"].as_str().unwrap().into())
        };
        for name in ["alpha", "beta"] {
            report(
                &dir,
                Edit::Save {
                    name: name.into(),
                    source: SERVER.into(),
                    expected: None,
                },
            )?;
            report(
                &dir,
                Edit::Assign {
                    name: name.into(),
                    project: root.path().into(),
                    agent: "claude".into(),
                    enabled: true,
                    expected: revision(name)?,
                },
            )?;
        }
        let manual = fs::read_to_string(&file)?.replacen("diagnostics", "mine", 1);
        fs::write(&file, &manual)?;
        let save = |listen: &str| {
            crate::config::save_and_sync_projects(
                &dir,
                &crate::config::snapshot(&dir)?,
                &json!({"listen":listen,"mcp_router":true}).to_string(),
            )
        };
        assert!(save("127.0.0.1:0").is_err());
        let doc = json_document(&manual)?;
        let modified = if doc["mcpServers"]["alpha"]["command"] == json!("mine") {
            "alpha"
        } else {
            "beta"
        };
        let remove = if modified == "alpha" { "beta" } else { "alpha" };
        report(
            &dir,
            Edit::Remove {
                name: remove.into(),
                expected: revision(remove)?,
            },
        )?;
        assert!(!fs::read_to_string(&file)?.contains("diagnostics"));
        let error = save("127.0.0.1:4223").unwrap_err();
        assert!(format!("{error:#}").contains("conflict"));
        let text = fs::read_to_string(&file)?;
        assert!(text.contains("mine") && text.contains("4223/mcp/"));
        assert_eq!(
            report(&dir, Edit::Read)?["placements"][0]["status"],
            json!("conflict")
        );
        Ok(())
    }

    #[test]
    fn routed_assignments_share_one_endpoint_per_project_and_switch_back_safely() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join("data");
        let first = root.path().join("first");
        let second = root.path().join("second");
        fs::create_dir(&first)?;
        fs::create_dir(&second)?;
        let toggle = |on: bool| {
            crate::config::save(
                &dir,
                &crate::config::snapshot(&dir)?,
                &json!({"listen":"127.0.0.1:3133","mcp_router":on}).to_string(),
            )
        };
        let assign = |name: &str, project: &Path, agent: &str| -> Result<Value> {
            let view = report(&dir, Edit::Read)?;
            let server = view["servers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["name"] == json!(name))
                .unwrap();
            report(
                &dir,
                Edit::Assign {
                    name: name.into(),
                    agent: agent.into(),
                    project: project.into(),
                    enabled: true,
                    expected: server["revision"].as_str().unwrap().into(),
                },
            )
        };
        for name in ["alpha", "beta"] {
            report(
                &dir,
                Edit::Save {
                    name: name.into(),
                    expected: None,
                    source: SERVER.into(),
                },
            )?;
        }
        assign("alpha", &first, "codex")?;
        let file = first.join(".codex/config.toml");
        let direct = fs::read_to_string(&file)?;
        assert!(direct.contains("[mcp_servers.alpha]"));
        fs::write(
            &file,
            format!("{direct}\n[mcp_servers.crabforge]\ncommand = 'custom'\n"),
        )?;
        toggle(true)?;
        assert_eq!(
            report(&dir, Edit::Sync)?["placements"][0]["status"],
            json!("conflict")
        );
        assert!(fs::read_to_string(&file)?.contains("[mcp_servers.alpha]"));
        fs::write(&file, &direct)?;
        assign("beta", &first, "codex")?;
        assign("beta", &second, "codex")?;
        let hub = |file: &Path| -> Result<String> {
            let text = fs::read_to_string(file)?;
            let doc: DocumentMut = text.parse()?;
            assert_eq!(doc["mcp_servers"].as_table().unwrap().len(), 1);
            assert!(!text.contains("diagnostics"));
            let entry = &doc["mcp_servers"]["crabforge"];
            assert_eq!(
                entry["bearer_token_env_var"].as_str(),
                Some("CRABFORGE_GATEWAY_KEY")
            );
            Ok(entry["url"]
                .as_str()
                .unwrap()
                .strip_prefix("http://127.0.0.1:3133/mcp/crabforge/hub/")
                .unwrap()
                .into())
        };
        let one = hub(&file)?;
        let two = hub(&second.join(".codex/config.toml"))?;
        assert_ne!(one, two);
        assert_eq!(gateway_servers(&dir, Some(&one))?.len(), 2);
        assert_eq!(
            gateway_servers(&dir, Some(&two))?
                .into_keys()
                .collect::<Vec<_>>(),
            ["beta"]
        );
        for (agent, path) in [
            ("claude", ".mcp.json"),
            ("grok", ".grok/config.toml"),
            ("qwen", ".qwen/settings.json"),
            ("opencode", "opencode.json"),
        ] {
            let report = assign("alpha", &first, agent)?;
            assert!(
                report["placements"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|row| row["status"] == json!("applied")),
                "{report}"
            );
            let text = fs::read_to_string(first.join(path))?;
            assert!(
                text.contains(&format!("/hub/{agent}/"))
                    && text.contains("CRABFORGE_GATEWAY_KEY")
                    && !text.contains("diagnostics"),
                "{text}"
            );
        }
        toggle(false)?;
        report(&dir, Edit::Sync)?;
        let restored = fs::read_to_string(file)?;
        assert!(
            restored.contains("[mcp_servers.alpha]")
                && restored.contains("[mcp_servers.beta]")
                && !restored.contains("crabforge")
        );
        Ok(())
    }

    #[test]
    fn synchronizes_shared_transport_and_leaves_the_users_entries() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join("data");
        let project = root.path();
        fs::create_dir(project.join(".agents"))?;
        let antigravity = project.join(".agents/mcp_config.json");
        fs::write(
            &antigravity,
            "{\n// keep this comment\n\"context\": {},\n\"mcpServers\": {\"existing\": {\"command\": \"mine\"}}\n}\n",
        )?;
        let saved = report(
            &dir,
            Edit::Save {
                name: "diagnostics".into(),
                source: SERVER.into(),
                expected: None,
            },
        )?;
        let assign = |agent: &str, view: &Value| Edit::Assign {
            name: "diagnostics".into(),
            project: project.into(),
            agent: agent.into(),
            enabled: true,
            expected: server_revision(view),
        };
        let first = report(&dir, assign("antigravity", &saved))?;
        assert!(report(&dir, assign("codex", &saved)).is_err());
        let second = report(&dir, assign("codex", &first))?;
        let settings = project.join(".codex/config.toml");
        let codex = fs::read_to_string(&settings)?;
        assert!(codex.contains("[mcp_servers.diagnostics]"));
        assert!(codex.contains("env = { UNIT = \"ms\" }"));
        let antigravity_text = fs::read_to_string(&antigravity)?;
        assert!(antigravity_text.contains("// keep this comment"));
        assert!(antigravity_text.contains("\"existing\": {\"command\": \"mine\"}"));
        fs::write(
            &antigravity,
            antigravity_text.replace("\"--measure\"", "/* local note */ \"--measure\""),
        )?;
        let updated = report(
            &dir,
            Edit::Save {
                name: "diagnostics".into(),
                source: SERVER.replace("--measure", "--retrieve"),
                expected: Some(server_revision(&second)),
            },
        )?;
        assert_eq!(
            updated.pointer("/placements/0/status").unwrap(),
            &json!("conflict")
        );
        let changed = fs::read_to_string(&settings)?;
        assert!(changed.contains("--retrieve"));
        report(&dir, Edit::Sync)?;
        assert_eq!(changed, fs::read_to_string(&settings)?);
        let removed = report(
            &dir,
            Edit::Remove {
                name: "diagnostics".into(),
                expected: server_revision(&updated),
            },
        )?;
        assert_eq!(
            removed.pointer("/placements/0/status").unwrap(),
            &json!("conflict")
        );
        assert_eq!(
            removed.pointer("/placements/1/status").unwrap(),
            &json!("removed")
        );
        assert!(!fs::read_to_string(settings)?.contains("diagnostics"));
        let antigravity_text = fs::read_to_string(antigravity)?;
        assert!(
            antigravity_text.contains("/* local note */") && antigravity_text.contains("existing")
        );
        Ok(())
    }

    #[test]
    fn recovers_native_write_without_claiming_an_unowned_server() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join("data");
        let assignment = Assignment {
            project: root
                .path()
                .canonicalize()?
                .into_os_string()
                .into_string()
                .unwrap(),
            agent: "claude".into(),
        };
        let path = dir.join("project-mcp/library.json");
        let name = "diagnostics";
        let mut store = Store::default();
        let source = r#"{"command":"diagnostics"}"#.to_owned();
        edit_native(
            &dir,
            root.path(),
            "claude",
            NativeEdit::Save {
                name: name.into(),
                source,
                expected: None,
                replace: false,
            },
            |after| {
                store.pending = Some(Pending {
                    name: name.into(),
                    assignment: assignment.clone(),
                    path: after.path.clone(),
                    revision: after.revision.clone(),
                    content: Some(hash(&after.servers[name])),
                });
                store.save(&path)
            },
        )?;
        let result = report(&dir, Edit::Sync)?;
        assert_eq!(
            result.pointer("/placements/0/status").unwrap(),
            &json!("removed")
        );
        let native = placement_view(&dir, &assignment)?;
        assert!(native.servers.is_empty());
        assert!(Store::load(&path)?.pending.is_none());
        Ok(())
    }
}
