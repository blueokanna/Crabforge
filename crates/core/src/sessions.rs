use crate::agents::NativeAgent as Agent;
use anyhow::{Context, Result, ensure};
use nextjson::{NsonSerialize, Value};
use ruzstd::decoding::StreamingDecoder;
use std::{
    cmp::{Ordering, Reverse},
    collections::{BinaryHeap, HashMap, HashSet},
    env, fs,
    io::{BufRead, BufReader, ErrorKind, Read, Seek},
    path::{Path, PathBuf},
    time::SystemTime,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

mod grok;
pub mod mcp;
mod pi;
mod transcript;

const MAX_HEADER: u64 = 512 * 1024;
const MAX_CODEX_WINDOW: u64 = 16 * 1024 * 1024;
const MAX_EXCERPT_SCAN: u64 = 16 * 1024 * 1024;
const MAX_EXCERPT_CHARS: usize = 24_000;

// A single JSONL record can span the entire decoded file. Check between
// buffered reads as well as between records, including during decompression.
struct ScanReader<'a, R> {
    source: R,
    active: &'a dyn Fn() -> bool,
}

impl<R: Read> Read for ScanReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if !(self.active)() {
            return Err(std::io::Error::other("session scan cancelled"));
        }
        self.source.read(buf)
    }
}

impl<R: Seek> Seek for ScanReader<'_, R> {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.source.seek(pos)
    }
}

#[derive(NsonSerialize)]
pub struct Session {
    pub agent: &'static str,
    pub profile: String,
    pub id: String,
    pub cwd: String,
    pub title: String,
    pub modified: String,
    pub archived: bool,
}

#[derive(NsonSerialize)]
pub struct Listing {
    pub sessions: Vec<Session>,
    pub unreadable: usize,
}

pub(crate) struct Excerpt {
    pub session: Session,
    pub messages: Vec<String>,
}

#[derive(Clone, PartialEq, Eq)]
struct Log<'a> {
    agent: Agent,
    profile: &'a Path,
    path: PathBuf,
    modified: SystemTime,
    archived: bool,
}

// Newest first. An active log wins ties against its archived copy. Include
// the profile and agent because two clients can share a session directory.
impl Ord for Log<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        (
            Reverse(self.modified),
            self.archived,
            &self.path,
            self.agent.id(),
            self.profile,
        )
            .cmp(&(
                Reverse(other.modified),
                other.archived,
                &other.path,
                other.agent.id(),
                other.profile,
            ))
    }
}

impl PartialOrd for Log<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub fn list(dir: &Path, agent: Option<Agent>, limit: usize) -> Result<Listing> {
    list_while(dir, agent, limit, None, &|| true)
}

pub(crate) fn list_while(
    dir: &Path,
    agent: Option<Agent>,
    limit: usize,
    since: Option<SystemTime>,
    active: &dyn Fn() -> bool,
) -> Result<Listing> {
    let roots = [
        Agent::Claude,
        Agent::Codex,
        Agent::Grok,
        Agent::Omp,
        Agent::Pi,
    ]
    .into_iter()
    .filter(|item| agent.is_none_or(|agent| agent == *item))
    .flat_map(|agent| {
        session_profiles_while(dir, agent, active)
            .into_iter()
            .map(move |path| (agent, path))
    });
    list_in(roots, limit, since, active)
}

fn session_profiles_while(dir: &Path, agent: Agent, active: &dyn Fn() -> bool) -> Vec<PathBuf> {
    if !active() {
        return Vec::new();
    }
    let paths: Vec<_> = match agent {
        Agent::Pi => env::var_os("PI_CODING_AGENT_SESSION_DIR")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .into_iter()
            .chain(agent.home().map(|home| home.join("sessions")))
            .chain([dir.join("agents/pi/sessions")])
            .collect(),
        Agent::Grok => return agent.home().into_iter().collect(),
        Agent::Omp => omp_profiles(dir, active),
        _ => {
            return agent.home().map_or_else(Vec::new, |home| {
                profiles(agent, home, env::home_dir().as_deref(), active)
            });
        }
    };
    let mut seen = HashSet::new();
    paths
        .into_iter()
        .take_while(|_| active())
        .filter(|path| seen.insert(path.canonicalize().unwrap_or_else(|_| path.clone())))
        .collect()
}

fn omp_profiles(dir: &Path, active: &dyn Fn() -> bool) -> Vec<PathBuf> {
    let mut paths = vec![dir.join("agents/omp/sessions")];
    paths.extend(
        env::var_os("PI_CODING_AGENT_SESSION_DIR")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from),
    );
    paths.extend(
        env::var_os("PI_CODING_AGENT_DIR")
            .filter(|path| !path.is_empty())
            .map(|path| PathBuf::from(path).join("sessions")),
    );
    let mut config_roots = Vec::new();
    if let Some(home) = Agent::Omp.home() {
        paths.push(home.join("sessions"));
        config_roots.extend(home.parent().map(|parent| (parent.to_owned(), true)));
    }
    if cfg!(any(target_os = "linux", target_os = "macos"))
        && let Some(root) = env::var_os("XDG_DATA_HOME").filter(|path| !path.is_empty())
    {
        let root = PathBuf::from(root).join("omp");
        paths.push(root.join("sessions"));
        config_roots.push((root, false));
    }
    for (root, agent_subdirectory) in config_roots {
        for folder in fs::read_dir(root.join("profiles"))
            .into_iter()
            .flatten()
            .take_while(|_| active())
            .flatten()
        {
            if folder.file_type().is_ok_and(|kind| kind.is_dir()) {
                let mut path = folder.path();
                if agent_subdirectory {
                    path.push("agent");
                }
                paths.push(path.join("sessions"));
            }
        }
    }
    paths
}

fn profiles(
    agent: Agent,
    primary: PathBuf,
    user: Option<&Path>,
    active: &dyn Fn() -> bool,
) -> Vec<PathBuf> {
    let directories = |path: &Path| {
        fs::read_dir(path)
            .into_iter()
            .flatten()
            .take_while(|_| active())
            .filter_map(|entry| {
                let entry = entry.ok()?;
                entry.file_type().ok()?.is_dir().then(|| entry.path())
            })
    };

    let has_sessions = |path: &Path| match agent {
        Agent::Claude => path.join("projects").is_dir(),
        Agent::Codex => path.join("sessions").is_dir() || path.join("archived_sessions").is_dir(),
        Agent::Grok | Agent::Omp | Agent::Pi => false,
    };
    let mut seen: HashSet<_> = primary.canonicalize().into_iter().collect();
    let mut additional = Vec::new();
    let mut add = |path: PathBuf| {
        if let Ok(resolved) = path.canonicalize()
            && seen.insert(resolved)
        {
            additional.push(path);
        }
    };
    let parent = primary.parent().filter(|path| !path.as_os_str().is_empty());
    for root in user
        .into_iter()
        .chain(parent.filter(|path| Some(*path) != user))
    {
        for folder in directories(root).filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.trim_start_matches('.')
                        .to_ascii_lowercase()
                        .starts_with(agent.id())
                })
        }) {
            if has_sessions(&folder) {
                add(folder);
            } else {
                directories(&folder)
                    .filter(|path| has_sessions(path))
                    .for_each(&mut add);
            }
        }
    }
    additional.sort_unstable();
    let mut roots = vec![primary];
    roots.extend(additional);
    roots
}

pub(crate) fn list_in(
    roots: impl IntoIterator<Item = (Agent, PathBuf)>,
    limit: usize,
    since: Option<SystemTime>,
    active: &dyn Fn() -> bool,
) -> Result<Listing> {
    let roots: Vec<_> = roots.into_iter().collect();
    let mut result = Listing {
        sessions: Vec::new(),
        unreadable: 0,
    };
    let mut seen = HashSet::new();
    for log in ordered_logs(&roots, Filter::Recent(since), active) {
        let log = log?;
        match log.session(active) {
            Ok(Some(session)) if seen.insert((log.agent, log.profile, session.id.clone())) => {
                result.sessions.push(session);
                if result.sessions.len() == limit.clamp(1, 500) {
                    break;
                }
            }
            Ok(_) => (),
            Err(_) => result.unreadable += 1,
        }
    }
    ensure!(active(), "session scan cancelled");
    Ok(result)
}

fn known_profile(
    dir: &Path,
    agent: Agent,
    profile: &Path,
    active: &dyn Fn() -> bool,
) -> Result<PathBuf> {
    let resolved = profile
        .canonicalize()
        .context("cannot open client profile")?;
    session_profiles_while(dir, agent, active)
        .into_iter()
        .take_while(|_| active())
        .find(|path| path.canonicalize().is_ok_and(|path| path == resolved))
        .context("profile was not found among the client's local profiles")
}

pub(crate) fn excerpt(
    dir: &Path,
    agent: Agent,
    profile: Option<&Path>,
    id: &str,
    listed: Option<SystemTime>,
    active: &dyn Fn() -> bool,
) -> Result<Excerpt> {
    ensure!(active(), "session scan cancelled");
    let profiles = match profile {
        Some(profile) => vec![known_profile(dir, agent, profile, active)?],
        None if matches!(agent, Agent::Omp | Agent::Pi) => {
            session_profiles_while(dir, agent, active)
        }
        None => vec![agent.home().context("client profile is unavailable")?],
    };
    let roots: Vec<_> = profiles.into_iter().map(|path| (agent, path)).collect();
    let (log, file) = find_session(
        &roots,
        id,
        listed,
        active,
        "Specify --profile from the session listing",
    )?;
    selected_excerpt(log, file, id, listed, active)
}

// Inspect consecutive sessions from the same profile in one directory pass.
// Remove the newest identity before decoding so an unreadable or changed log
// can never expose an older copy. Stop as soon as the caller needs to await I/O.
pub(crate) fn visit_listed(
    dir: &Path,
    agent: Agent,
    profile: &Path,
    pending: &mut HashMap<String, SystemTime>,
    active: &dyn Fn() -> bool,
    mut visit: impl FnMut(Excerpt, SystemTime) -> bool,
) -> Result<usize> {
    ensure!(active(), "session scan cancelled");
    let Some(since) = pending.values().min().copied() else {
        return Ok(0);
    };
    let Ok(profile) = known_profile(dir, agent, profile, active) else {
        ensure!(active(), "session scan cancelled");
        return Ok(pending.drain().count());
    };
    let roots = [(agent, profile)];
    let requested;
    let filter = if agent == Agent::Grok {
        requested = pending.keys().cloned().collect();
        Filter::Listed(&requested, since)
    } else {
        Filter::Recent(Some(since))
    };
    let mut unreadable = 0;
    for log in ordered_logs(&roots, filter, active) {
        // A profile can disappear or become inaccessible between the listing
        // and the review. Leave the other profiles eligible for this run.
        let Ok(log) = log else { break };
        let Ok(Some((id, file))) = log.open_transcript(active) else {
            continue;
        };
        let Some(expected) = pending.remove(&id) else {
            continue;
        };
        if log.modified > expected {
            // A newly active session needs another quiet period. Its older
            // copy is no longer eligible, but the log isn't unreadable.
            if pending.is_empty() {
                break;
            }
            continue;
        }
        match selected_excerpt(log, file, &id, Some(expected), active) {
            Ok(excerpt) => {
                if !visit(excerpt, expected) {
                    ensure!(active(), "session scan cancelled");
                    return Ok(unreadable);
                }
            }
            Err(_) => unreadable += 1,
        }
        if pending.is_empty() {
            break;
        }
    }
    ensure!(active(), "session scan cancelled");
    Ok(unreadable + pending.drain().count())
}

fn selected_excerpt(
    log: Log<'_>,
    mut file: fs::File,
    id: &str,
    listed: Option<SystemTime>,
    active: &dyn Fn() -> bool,
) -> Result<Excerpt> {
    if let Some(expected) = listed {
        ensure!(
            log.modified == expected && file.metadata()?.modified()? == expected,
            "session changed since listing"
        );
    }
    let (session, messages) = if log.agent == Agent::Grok {
        let messages = grok::excerpt(file, active)?;
        // The summary lives beside the open transcript and may have changed.
        let summary = grok::summary(&log.path)?
            .filter(|summary| summary.id == id)
            .context("session identity changed")?;
        (log.grok_session(summary, &messages)?, messages)
    } else {
        // The title scan is deliberately short for listings. A transcript can
        // start with more than MAX_HEADER bytes of tool output. Get the project
        // from the same validated pass that supplies the actual user messages.
        file.rewind()?;
        let (cwd, messages) = log.read_excerpt(file, id, active)?;
        let title = message_title(messages.iter().map(String::as_str));
        (log.summary(id.to_owned(), cwd, title)?, messages)
    };
    ensure!(active(), "session scan cancelled");
    if let Some(expected) = listed {
        // A busy client may append another turn or replace the selected file
        // while we decode it. The quiet period starts over in either case.
        let current = fs::symlink_metadata(&log.path)?;
        ensure!(
            current.is_file() && current.modified()? == expected,
            "session changed during review"
        );
    }
    ensure!(!messages.is_empty(), "session contains no user messages");
    Ok(Excerpt { session, messages })
}

// Only copies in the same profile compete on modification time. A newer log
// with a valid identity owns the session even if its messages are empty or
// invalid. Check for ambiguity before decoding any selected conversation.
fn find_session<'a>(
    roots: &'a [(Agent, PathBuf)],
    id: &'a str,
    listed: Option<SystemTime>,
    active: &'a dyn Fn() -> bool,
    profile_hint: &str,
) -> Result<(Log<'a>, fs::File)> {
    let mut chosen = None;
    for root in roots {
        // For a scheduled review, a copy older than the listed revision
        // cannot be used. Still check every newer copy and timestamp tie.
        for log in ordered_logs(
            std::slice::from_ref(root),
            Filter::Session(id, listed),
            active,
        ) {
            let log = log.context("Cannot list the selected sessions")?;
            ensure!(active(), "Session scan cancelled");
            let Ok(Some((found, file))) = log.open_transcript(active) else {
                continue;
            };
            if found != id {
                continue;
            }
            ensure!(
                chosen.is_none(),
                "Multiple profiles contain this session. {profile_hint}"
            );
            chosen = Some((log, file));
            break;
        }
    }
    ensure!(active(), "Session scan cancelled");
    chosen.context("Session not found")
}

#[derive(Clone, Copy)]
enum Filter<'a> {
    Recent(Option<SystemTime>),
    Session(&'a str, Option<SystemTime>),
    Listed(&'a HashSet<String>, SystemTime),
}

impl Filter<'_> {
    fn matches_folder(self, entry: &fs::DirEntry) -> bool {
        match self {
            Self::Recent(_) => true,
            Self::Session(id, _) => entry.file_name() == id,
            Self::Listed(ids, _) => entry
                .file_name()
                .to_str()
                .is_some_and(|id| ids.contains(id)),
        }
    }
}

fn ordered_logs<'a>(
    roots: &'a [(Agent, PathBuf)],
    filter: Filter<'a>,
    active: &'a dyn Fn() -> bool,
) -> impl Iterator<Item = Result<Log<'a>>> {
    log_pages(roots, filter, active, 8192)
}

// Only paths that did not fit in the heap need another directory pass.
// A hash collision can cause extra traversal but cannot exclude a log. The
// bitset is allocated only on overflow and never leaves the current scan.
#[derive(Default)]
struct PendingDirs(Vec<u64>);

impl PendingDirs {
    const WORDS: usize = 1024;

    fn slot(dir: &Path) -> (usize, u64) {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        dir.hash(&mut hash);
        let key = hash.finish() as usize;
        ((key >> 6) % Self::WORDS, 1 << (key & 63))
    }

    fn include(&mut self, dir: &Path) {
        if self.0.is_empty() {
            self.0.resize(Self::WORDS, 0);
        }
        // Top-level roots are always visited. Codex has the deepest tree.
        for parent in dir.ancestors().take(MAX_DEPTH) {
            let (word, mask) = Self::slot(parent);
            self.0[word] |= mask;
        }
    }

    fn may_contain(&self, dir: &Path) -> bool {
        if self.0.is_empty() {
            return true;
        }
        let (word, mask) = Self::slot(dir);
        self.0[word] & mask != 0
    }
}

const MAX_DEPTH: usize = 3;

// Keep two pages of paths in the selection buffer. If it overflows, replace
// the oldest retained path in place so both pages survive each directory pass.
fn log_pages<'a>(
    roots: &'a [(Agent, PathBuf)],
    filter: Filter<'a>,
    active: &'a dyn Fn() -> bool,
    size: usize,
) -> impl Iterator<Item = Result<Log<'a>>> {
    let mut after: Option<Log<'a>> = None;
    let mut done = false;
    let mut page = Vec::new();
    let mut pending = PendingDirs::default();
    std::iter::from_fn(move || {
        if let Some(log) = page.pop() {
            if !active() {
                done = true;
                page.clear();
                return Some(Err(anyhow::anyhow!("session scan cancelled")));
            }
            return Some(Ok(log));
        }
        if done {
            return None;
        }
        done = true;
        let mut newest = None;
        let until = after.as_ref().map(|log| log.modified);
        let mut next = PendingDirs::default();
        let mut last_dir = PathBuf::new();
        let result = walk_logs(roots, filter, until, active, &pending, &mut |mut log| {
            if after.as_ref().is_some_and(|last| log <= *last) {
                return;
            }
            if newest.is_none() && page.len() < size * 2 {
                page.push(log);
                return;
            }
            let heap = newest.get_or_insert_with(|| BinaryHeap::from(std::mem::take(&mut page)));
            if let Some(mut oldest) = heap.peek_mut()
                && log < *oldest
            {
                std::mem::swap(&mut *oldest, &mut log);
            }
            // Include evicted entries as well as ones rejected immediately.
            if let Some(dir) = log.path.parent()
                && dir.as_os_str() != last_dir.as_os_str()
            {
                next.include(dir);
                dir.clone_into(&mut last_dir);
            }
        });
        if let Err(error) = result {
            done = true;
            page.clear();
            return Some(Err(error));
        }
        if let Some(heap) = newest {
            page = heap.into_vec();
            pending = next;
            done = false;
        }
        page.sort_unstable_by(|a, b| b.cmp(a));
        if !done {
            after = page.first().cloned();
        }
        page.pop().map(Ok)
    })
}

fn walk_logs<'a>(
    roots: &'a [(Agent, PathBuf)],
    filter: Filter<'_>,
    until: Option<SystemTime>,
    active: &dyn Fn() -> bool,
    pending: &PendingDirs,
    emit: &mut dyn FnMut(Log<'a>),
) -> Result<()> {
    let since = match filter {
        Filter::Recent(since) | Filter::Session(_, since) => since,
        Filter::Listed(_, since) => Some(since),
    };
    for (agent, home) in roots {
        ensure!(active(), "session scan cancelled");
        let mut scan = |root: &Path, depth, archived| {
            visit(
                root,
                depth,
                *agent,
                active,
                pending,
                filter,
                &mut |entry, modified| {
                    // Do not allocate a full path for logs excluded by the date
                    // filter or already emitted in a previous pass.
                    if since.is_some_and(|t| modified < t) || until.is_some_and(|t| modified > t) {
                        return;
                    }
                    emit(Log {
                        agent: *agent,
                        profile: home,
                        path: entry.path(),
                        modified,
                        archived,
                    });
                },
            )
        };
        match agent {
            Agent::Claude => scan(&home.join("projects"), 1, false)?,
            Agent::Codex => {
                scan(&home.join("sessions"), MAX_DEPTH, false)?;
                scan(&home.join("archived_sessions"), 0, true)?;
            }
            Agent::Grok => scan(&home.join("sessions"), 2, false)?,
            Agent::Pi | Agent::Omp => scan(home, 1, false)?,
        }
    }
    Ok(())
}

fn visit(
    root: &Path,
    depth: usize,
    agent: Agent,
    active: &dyn Fn() -> bool,
    pending: &PendingDirs,
    filter: Filter<'_>,
    emit: &mut dyn FnMut(&fs::DirEntry, SystemTime),
) -> Result<()> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).with_context(|| format!("cannot list {}", root.display())),
    };
    for entry in entries {
        ensure!(active(), "session scan cancelled");
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() && depth > 0 {
            // Grok validates the ID against its directory name in summary().
            // Compare discovered names only, never join a user-supplied ID.
            if agent == Agent::Grok && depth == 1 && !filter.matches_folder(&entry) {
                continue;
            }
            let path = entry.path();
            if pending.may_contain(&path) {
                visit(&path, depth - 1, agent, active, pending, filter, emit)?;
            }
        } else if kind.is_file()
            && let Some(name) = entry.file_name().to_str()
            && match agent {
                Agent::Claude => depth == 0 && name.ends_with(".jsonl"),
                Agent::Codex => {
                    name.starts_with("rollout-")
                        && (name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"))
                }
                Agent::Grok => depth == 0 && name == "updates.jsonl",
                Agent::Pi | Agent::Omp => name.ends_with(".jsonl"),
            }
        {
            match entry.metadata().and_then(|metadata| metadata.modified()) {
                Ok(modified) => emit(&entry, modified),
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(())
}

impl Log<'_> {
    fn session(&self, active: &dyn Fn() -> bool) -> Result<Option<Session>> {
        if self.agent == Agent::Grok {
            let Some(summary) = grok::summary(&self.path)? else {
                return Ok(None);
            };
            let messages = if summary.title.is_empty() {
                grok::messages(ScanReader {
                    source: fs::File::open(&self.path)?.take(MAX_HEADER),
                    active,
                })?
            } else {
                Vec::new()
            };
            return Ok(Some(self.grok_session(summary, &messages)?));
        }
        self.read_header(ScanReader {
            source: self.reader(fs::File::open(&self.path)?)?,
            active,
        })
    }

    fn grok_session(&self, summary: grok::Summary, messages: &[String]) -> Result<Session> {
        let title = if summary.title.is_empty() {
            message_title(messages.iter().map(String::as_str))
        } else {
            summary.title
        };
        self.summary(summary.id, summary.cwd, title)
    }

    fn reader<'file>(&self, file: impl Read + 'file) -> Result<Box<dyn Read + 'file>> {
        Ok(if self.path.extension().is_some_and(|ext| ext == "zst") {
            Box::new(StreamingDecoder::new_with_max_window_size(
                BufReader::new(file),
                MAX_CODEX_WINDOW,
            )?)
        } else {
            Box::new(file)
        })
    }

    fn read_header(&self, source: impl Read) -> Result<Option<Session>> {
        self.header_fields(source, true)?
            .map(|(id, cwd, title)| self.summary(id, cwd, title))
            .transpose()
    }

    // Lookups only need the validated identity until a log is selected. Avoid
    // rendering paths, timestamps, working directories and titles on misses.
    fn header_fields(
        &self,
        source: impl Read,
        need_title: bool,
    ) -> Result<Option<(String, String, String)>> {
        if matches!(self.agent, Agent::Pi | Agent::Omp) {
            let omp = self.agent == Agent::Omp;
            let shared = omp && pi::is_shared_root(self.profile);
            return pi::read_header(source.take(MAX_HEADER), omp, shared, need_title);
        }
        let mut reader = BufReader::new(source.take(MAX_HEADER));
        let mut bytes = Vec::new();
        let mut id = String::new();
        let mut cwd = String::new();
        let mut title = String::new();
        let mut selected = false;
        while reader.read_until(b'\n', &mut bytes)? > 0 {
            let row = decode_line(&bytes);
            bytes.clear();
            let Some(row) = row else { continue };
            let kind = string(&row, "/type");
            match self.agent {
                Agent::Claude => {
                    if !claude_visible(&row, &id, &mut selected) {
                        continue;
                    }
                    if id.is_empty() {
                        id = string(&row, "/sessionId").to_owned();
                    }
                    if need_title && cwd.is_empty() {
                        cwd = string(&row, "/cwd").to_owned();
                    }
                    if need_title && title.is_empty() && kind == "user" {
                        title = message_title(message_parts(row.pointer("/message/content")));
                    }
                }
                Agent::Codex => {
                    if kind == "session_meta" {
                        let Some(found) = codex_id(&row) else {
                            return Ok(None);
                        };
                        ensure!(id.is_empty() || id == found, "session identity changed");
                        id = found.to_owned();
                        if need_title {
                            cwd = string(&row, "/payload/cwd").to_owned();
                        }
                    } else if id.is_empty() {
                        continue;
                    } else if need_title
                        && title.is_empty()
                        && kind == "event_msg"
                        && string(&row, "/payload/type") == "user_message"
                    {
                        title = concise(string(&row, "/payload/message"));
                    } else if need_title
                        && title.is_empty()
                        && kind == "response_item"
                        && string(&row, "/payload/type") == "message"
                        && string(&row, "/payload/role") == "user"
                    {
                        title = message_title(message_parts(row.pointer("/payload/content")));
                    }
                }
                Agent::Grok => unreachable!("Grok uses a separate session summary"),
                Agent::Pi | Agent::Omp => unreachable!("Pi formats use a session header"),
            }
            if !id.is_empty() && (!need_title || !cwd.is_empty() && !title.is_empty()) {
                break;
            }
        }
        if id.is_empty() || need_title && title.is_empty() {
            return Ok(None);
        }
        Ok(Some((id, cwd, title)))
    }

    fn timestamp(&self) -> Result<String> {
        Ok(OffsetDateTime::from(self.modified).format(&Rfc3339)?)
    }

    fn summary(&self, id: String, cwd: String, title: String) -> Result<Session> {
        Ok(Session {
            agent: self.agent.id(),
            profile: self.profile.display().to_string(),
            id,
            cwd,
            title,
            archived: self.archived,
            modified: self.timestamp()?,
        })
    }

    fn read_excerpt(
        &self,
        file: fs::File,
        expected: &str,
        active: &dyn Fn() -> bool,
    ) -> Result<(String, Vec<String>)> {
        if matches!(self.agent, Agent::Pi | Agent::Omp) {
            let omp = self.agent == Agent::Omp;
            return pi::user_messages(
                file,
                omp,
                omp && pi::is_shared_root(self.profile),
                expected,
                active,
            );
        }
        let mut cwd = String::new();
        let mut native = Messages::default();
        let mut fallback = Messages::default();
        self.visit_rows(self.reader(file)?, expected, active, |row| {
            let kind = string(row, "/type");
            if cwd.is_empty() {
                match self.agent {
                    Agent::Claude => cwd.push_str(string(row, "/cwd")),
                    Agent::Codex if kind == "session_meta" => {
                        cwd.push_str(string(row, "/payload/cwd"))
                    }
                    _ => (),
                }
            }
            match self.agent {
                Agent::Claude if kind == "user" => {
                    native.push(message_parts(row.pointer("/message/content")));
                }
                Agent::Codex
                    if kind == "event_msg" && string(row, "/payload/type") == "user_message" =>
                {
                    native.push([string(row, "/payload/message")]);
                }
                Agent::Codex
                    if kind == "response_item"
                        && native.values.is_empty()
                        && string(row, "/payload/type") == "message"
                        && string(row, "/payload/role") == "user" =>
                {
                    fallback.push(message_parts(row.pointer("/payload/content")));
                }
                _ => {}
            }
            Ok(native.chars < MAX_EXCERPT_CHARS)
        })?;
        let messages = if native.values.is_empty() {
            fallback.values
        } else {
            native.values
        };
        Ok((cwd, messages))
    }
}

fn codex_id(row: &Value) -> Option<&str> {
    let id = string(row, "/payload/id");
    (!id.is_empty()
        && string(row, "/payload/parent_thread_id").is_empty()
        && row.pointer("/payload/source/subagent").is_none())
    .then_some(id)
}

// Claude can repeat a session ID or omit it on subsequent records. Do not
// attach a message to a conversation before the first explicit identity.
fn claude_visible(row: &Value, expected: &str, selected: &mut bool) -> bool {
    let hidden =
        flag(row, "/isSidechain") || flag(row, "/isMeta") || flag(row, "/isCompactSummary");
    if expected.is_empty() {
        *selected = false;
    }
    if let Some(id) = row.get("sessionId") {
        // Hidden rows can end a run of untagged messages, but cannot start it.
        let matches = id
            .as_str()
            .is_some_and(|id| !id.is_empty() && (expected.is_empty() || id == expected));
        *selected = matches && (*selected || !hidden);
    }
    *selected && !hidden
}

fn decode_line(bytes: &[u8]) -> Option<Value> {
    crate::json::bounded_value(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
}

#[derive(Default)]
struct Messages {
    chars: usize,
    values: Vec<String>,
}

impl Messages {
    fn push<'a>(&mut self, parts: impl IntoIterator<Item = &'a str>) {
        let wrappers = [
            "<command-name>",
            "<command-message>",
            "<command-args>",
            "<task-notification>",
            "Caveat: The messages below were generated",
        ];
        let mut text = String::new();
        for part in parts
            .into_iter()
            .filter_map(user_text)
            .filter(|part| !wrappers.iter().any(|prefix| part.starts_with(prefix)))
        {
            if self.chars == MAX_EXCERPT_CHARS {
                break;
            }
            if !text.is_empty() {
                text.push('\n');
                self.chars += 1;
            }
            for ch in part.chars().take(MAX_EXCERPT_CHARS - self.chars) {
                text.push(ch);
                self.chars += 1;
            }
        }
        if !text.is_empty() {
            self.values.push(text);
        }
    }
}

fn string<'a>(row: &'a Value, pointer: &str) -> &'a str {
    row.pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn flag(row: &Value, pointer: &str) -> bool {
    row.pointer(pointer)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn message_parts(content: Option<&Value>) -> impl Iterator<Item = &str> {
    content.and_then(Value::as_str).into_iter().chain(
        content
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|block| matches!(string(block, "/type"), "text" | "input_text"))
            .map(|block| string(block, "/text")),
    )
}

fn message_title<'a>(parts: impl Iterator<Item = &'a str>) -> String {
    parts
        .map(concise)
        .find(|title| !title.is_empty())
        .unwrap_or_default()
}

fn concise(text: &str) -> String {
    user_text(text)
        .and_then(|text| text.lines().next())
        .unwrap_or_default()
        .trim()
        .chars()
        .take(160)
        .collect()
}

fn user_text(text: &str) -> Option<&str> {
    let text = text.trim();
    let generated = [
        "<environment_context>",
        "<user_instructions>",
        "<local-command-",
        "<system-reminder>",
        "# AGENTS.md instructions",
    ];
    (!text.is_empty() && !generated.iter().any(|prefix| text.starts_with(*prefix))).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_excerpts_follow_the_selected_conversation_and_validate_late_headers() -> Result<()> {
        use nextjson::json;
        use ruzstd::encoding::{CompressionLevel, compress_to_vec};
        let dir = tempfile::tempdir()?;
        let mut log = Log {
            agent: Agent::Claude,
            profile: dir.path(),
            path: dir.path().join("mixed.jsonl"),
            modified: SystemTime::now(),
            archived: false,
        };
        fs::write(
            &log.path,
            concat!(
                "{\"type\":\"user\",\"message\":{\"content\":\"unattributed\"}}\n",
                "{\"type\":\"assistant\",\"sessionId\":\"chosen\"}\n",
                "{\"type\":\"user\",\"sessionId\":\"other\",\"cwd\":\"/other\",\"message\":{\"content\":\"foreign\"}}\n",
                "{\"type\":\"user\",\"message\":{\"content\":\"still foreign\"}}\n",
                "{\"type\":\"user\",\"sessionId\":\"chosen\",\"cwd\":\"/chosen\",\"message\":{\"content\":\"selected\"}}\n",
                "{\"type\":\"user\",\"isCompactSummary\":true,\"message\":{\"content\":\"summary\"}}\n",
                "{\"type\":\"user\",\"message\":{\"content\":\"continued\"}}\n",
                "{\"type\":\"user\",\"sessionId\":\"other\",\"isMeta\":true}\n",
                "{\"type\":\"user\",\"message\":{\"content\":\"after foreign metadata\"}}\n",
                "{\"type\":\"user\",\"sessionId\":\"chosen\",\"isSidechain\":true}\n",
                "{\"type\":\"user\",\"message\":{\"content\":\"still unconfirmed\"}}\n",
                "{\"type\":\"user\",\"sessionId\":\"chosen\",\"message\":{\"content\":\"resumed\"}}\n",
            ),
        )?;
        let header = log.session(&|| true)?.unwrap();
        assert_eq!(
            (&*header.id, &*header.cwd, &*header.title),
            ("chosen", "/chosen", "selected")
        );
        let (cwd, messages) = log.read_excerpt(fs::File::open(&log.path)?, "chosen", &|| true)?;
        assert_eq!(cwd, "/chosen");
        assert_eq!(messages, ["selected", "continued", "resumed"]);
        let mut visible = Vec::new();
        log.visit_messages(
            fs::File::open(&log.path)?,
            "chosen",
            &|| true,
            &mut |message| {
                visible.push(message.text);
                true
            },
        )?;
        assert_eq!(visible, ["selected", "continued", "resumed"]);

        log.agent = Agent::Codex;
        log.path = dir.path().join("rollout-mixed.jsonl.zst");
        let prompt = |text: &str| json!({"type":"event_msg","payload":{"type":"user_message","message":text}});
        let meta = json!({"type":"session_meta","payload":{"id":"chosen","cwd":"/chosen"}});
        let text = "文".repeat(MAX_EXCERPT_CHARS);
        let body = format!("{}\n{meta}\n{}\n", prompt("before"), prompt(&text));
        let read = |raw: &str| -> Result<_> {
            fs::write(
                &log.path,
                compress_to_vec(raw.as_bytes(), CompressionLevel::Fastest),
            )?;
            log.read_excerpt(fs::File::open(&log.path)?, "chosen", &|| true)
        };
        let (cwd, messages) = read(&body)?;
        assert_eq!(cwd, "/chosen");
        assert_eq!(messages, [text]);
        assert!(log.session(&|| true)?.unwrap().title.starts_with('文'));
        for last in [
            r#"{"type":"session\u005fmeta","payload":{"id":"other"}}"#,
            r#"{"type":"session_meta","payload":{"id":"chosen","parent_thread_id":"parent"}}"#,
            r#"{"type":"session_meta","payload":{"id":"chosen","source":{"subagent":{}}}}"#,
        ] {
            assert!(
                read(&format!("{body}{last}"))
                    .unwrap_err()
                    .to_string()
                    .contains("identity")
            );
        }
        Ok(())
    }

    #[test]
    fn a_newer_empty_session_cannot_revive_an_old_memory_preview() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let profile = root.join("agents/pi/sessions");
        fs::create_dir_all(&profile)?;
        let old = profile.join("older.jsonl");
        let header = r#"{"type":"session","id":"sample","cwd":"/work"}"#;
        fs::write(
            &old,
            format!(
                "{header}\n{}",
                r#"{"type":"message","message":{"role":"user","content":"old prompt"}}"#
            ),
        )?;
        fs::File::options()
            .write(true)
            .open(&old)?
            .set_modified(SystemTime::UNIX_EPOCH)?;
        let preview = || excerpt(root, Agent::Pi, Some(&profile), "sample", None, &|| true);
        assert_eq!(preview()?.messages, ["old prompt"]);
        fs::write(profile.join("latest.jsonl"), header)?;
        assert!(preview().is_err());
        assert!(pi::user_messages(fs::File::open(old)?, false, false, "other", &|| true).is_err());
        Ok(())
    }

    #[test]
    fn memory_preview_finds_the_first_prompt_beyond_the_listing_window() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let profile = root.join("agents/pi/sessions");
        fs::create_dir_all(&profile)?;
        let log = format!(
            "{}\n{}\n{}\n",
            r#"{"type":"session","id":"late","cwd":"/chosen"}"#,
            nextjson::json!({"type":"message","message":{"role":"toolResult","content":"x".repeat(MAX_HEADER as usize)}}),
            r#"{"type":"message","message":{"role":"user","content":"real prompt"}}"#
        );
        fs::write(profile.join("late.jsonl"), &log)?;
        let preview = excerpt(root, Agent::Pi, Some(&profile), "late", None, &|| true)?;
        assert_eq!(preview.session.cwd, "/chosen");
        assert_eq!(preview.messages, ["real prompt"]);
        assert!(
            pi::user_messages(std::io::Cursor::new(log), true, true, "late", &|| true).is_err()
        );
        Ok(())
    }

    #[test]
    fn cancelled_memory_scans_discard_partial_listings_and_interrupt_long_records() -> Result<()> {
        use std::cell::Cell;
        let home = tempfile::tempdir()?;
        let root = home.path();
        assert!(list_while(root, None, 400, None, &|| false).is_err());
        let log = format!(
            "{}\n{}\n{}\n",
            r#"{"type":"session","id":"one","cwd":"/project"}"#,
            r#"{"type":"message","message":{"role":"user","content":"first"}}"#,
            nextjson::json!({"type":"message","message":{"role":"toolResult","content":"x".repeat(MAX_HEADER as usize)}}),
        );
        let path = root.join("one.jsonl");
        fs::write(&path, log)?;
        // One very long line follows the visible message. Cancellation has to
        // reach buffered reads even when there is no next record to visit.
        for agent in [
            Agent::Pi,
            Agent::Omp,
            Agent::Grok,
            Agent::Claude,
            Agent::Codex,
        ] {
            let checks = Cell::new(0);
            let active = || {
                checks.set(checks.get() + 1);
                checks.get() < 16
            };
            let file = fs::File::open(&path)?;
            let error = if agent == Agent::Grok {
                grok::excerpt(file, &active).unwrap_err()
            } else {
                let log = Log {
                    agent,
                    profile: root,
                    path: path.clone(),
                    modified: SystemTime::now(),
                    archived: false,
                };
                log.read_excerpt(file, "one", &active).unwrap_err()
            };
            assert!(
                error.to_string().contains("cancelled"),
                "{}: {error:#}",
                agent.id()
            );
        }
        Ok(())
    }

    #[test]
    fn overflow_revisits_pending_subtrees_in_global_order() -> Result<()> {
        use std::{cell::Cell, time::Duration};
        let dir = tempfile::tempdir()?;
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let mut roots = Vec::new();
        for i in 0..2 {
            let home = dir.path().join(format!("profile-{i}"));
            for day in 1..=8 {
                let folder = home.join(format!("sessions/2026/01/{day:02}"));
                fs::create_dir_all(&folder)?;
                for n in 0..15 {
                    fs::File::create(folder.join(format!("rollout-{n:02}.jsonl")))?
                        .set_modified(time + Duration::from_secs(day))?;
                }
            }
            fs::create_dir(home.join("archived_sessions"))?;
            fs::File::create(home.join("archived_sessions/rollout-0.jsonl"))?
                .set_modified(time + Duration::from_secs(4))?;
            roots.push((Agent::Codex, home));
        }
        let filter = Filter::Recent(Some(time));
        let expected = ordered_logs(&roots, filter, &|| true).collect::<Result<Vec<_>>>()?;
        assert_eq!(expected.len(), 242);
        // A batch cuts across equal times, profiles and archive boundaries.
        // Older entries in the first profile can be evicted by the second.
        let checks = Cell::new(0);
        let active = || {
            checks.set(checks.get() + 1);
            true
        };
        let found = log_pages(&roots, filter, &active, 13).collect::<Result<Vec<_>>>()?;
        assert!(found == expected);
        // Ten full directory passes would visit over 2,400 files alone.
        assert!(checks.get() < 2400, "{} checks", checks.get());
        Ok(())
    }

    #[test]
    fn grok_lookup_checks_every_project_and_validates_the_folder_identity() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let roots = [(Agent::Grok, dir.path().to_owned())];
        for (project, folder, id) in [
            ("a", "same", "same"),
            ("b", "same", "different"),
            ("c", "other", "same"),
        ] {
            let path = dir.path().join("sessions").join(project).join(folder);
            fs::create_dir_all(&path)?;
            fs::write(path.join("updates.jsonl"), "")?;
            fs::write(
                path.join("summary.json"),
                format!(r#"{{"info":{{"id":"{id}"}}}}"#),
            )?;
        }
        let logs = ordered_logs(&roots, Filter::Session("same", None), &|| true)
            .collect::<Result<Vec<_>>>()?;
        assert_eq!(logs.len(), 2);
        let mut matches = 0;
        for log in logs {
            if log.open_transcript(&|| true)?.is_some() {
                matches += 1;
            }
        }
        assert_eq!(matches, 1);
        assert!(
            ordered_logs(&roots, Filter::Session("../a/same", None), &|| true)
                .next()
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn session_pages_preserve_equal_timestamps_and_stop_on_cancellation() -> Result<()> {
        use std::time::Duration;
        let dir = tempfile::tempdir()?;
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let roots = [(Agent::Codex, dir.path().to_owned())];
        for folder in ["sessions", "archived_sessions"] {
            let root = dir.path().join(folder);
            fs::create_dir(&root)?;
            for i in (0..13).rev() {
                fs::File::create(root.join(format!("rollout-{i:02}.jsonl")))?.set_modified(
                    if i == 12 {
                        time - Duration::from_secs(1)
                    } else {
                        time
                    },
                )?;
            }
        }
        let found = log_pages(&roots, Filter::Recent(Some(time)), &|| true, 3)
            .map(|r| {
                r.map(|l| {
                    (
                        l.archived,
                        l.path.file_name().unwrap().to_string_lossy().into_owned(),
                    )
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let expected = [false, true]
            .into_iter()
            .flat_map(|archived| (0..12).map(move |i| (archived, format!("rollout-{i:02}.jsonl"))))
            .collect::<Vec<_>>();
        assert_eq!(found, expected);
        // Both pages fit in the existing selection buffer. The second half
        // must not depend on re-enumerating the directory after the first.
        let mut cached = log_pages(&roots, Filter::Recent(Some(time)), &|| true, 12);
        assert_eq!(
            cached.by_ref().take(12).collect::<Result<Vec<_>>>()?.len(),
            12
        );
        let archived = dir.path().join("archived_sessions");
        let moved = dir.path().join("moved");
        fs::rename(&archived, &moved)?;
        assert_eq!(cached.collect::<Result<Vec<_>>>()?.len(), 12);
        fs::rename(&moved, &archived)?;
        let active = std::cell::Cell::new(true);
        let check = || active.get();
        let mut logs = log_pages(&roots, Filter::Recent(None), &check, 1);
        assert!(logs.next().unwrap().is_ok());
        active.set(false);
        assert!(logs.next().unwrap().is_err());
        assert!(logs.next().is_none());
        Ok(())
    }

    #[test]
    fn finds_local_sessions_and_excludes_agent_generated_context() -> Result<()> {
        let home = tempfile::tempdir()?;
        let claude = home.path().join("claude");
        let codex = home.path().join("codex");
        let projects = claude.join("projects/example");
        let active = codex.join("sessions/2026/11/27");
        let archived = codex.join("archived_sessions");
        for path in [&projects, &active, &archived] {
            fs::create_dir_all(path)?;
        }
        fs::write(
            projects.join("example.jsonl"),
            concat!(
                "{\"type\":\"user\",\"sessionId\":\"example\",\"cwd\":\"/project\",\"isMeta\":true,\"message\":{\"content\":\"side input\"}}\n",
                "{\"type\":\"user\",\"sessionId\":\"example\",\"cwd\":\"/project\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Review the build\"}]}}\n",
            ),
        )?;
        fs::write(
            archived.join("rollout-old.jsonl"),
            concat!(
                "{\"type\":\"session_meta\",\"payload\":{\"id\":\"older\",\"cwd\":\"/project\"}}\n",
                "{\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"<environment_context>\"}]}}\n",
                "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"Verify the test\"}}\n",
            ),
        )?;
        fs::write(
            active.join("rollout-subagent.jsonl"),
            concat!(
                "{\"type\":\"session_meta\",\"payload\":{\"id\":\"child\",\"source\":{\"subagent\":{\"thread_spawn\":{}}}}}\n",
                "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"a delegated task\"}}\n",
            ),
        )?;
        let result = list_in(
            [(Agent::Claude, claude), (Agent::Codex, codex)],
            20,
            None,
            &|| true,
        )?;
        assert_eq!(result.sessions.len(), 2);
        assert_eq!(result.unreadable, 0);
        assert!(result.sessions.iter().any(|entry| entry.id == "example"
            && entry.title == "Review the build"
            && !entry.archived));
        assert!(result.sessions.iter().any(|entry| entry.id == "older"
            && entry.title == "Verify the test"
            && entry.archived));
        Ok(())
    }

    #[test]
    fn reads_packed_codex_sessions_and_counts_decode_failures() -> Result<()> {
        use ruzstd::encoding::{CompressionLevel, compress_to_vec};

        let home = tempfile::tempdir()?;
        let archived = home.path().join("archived_sessions");
        fs::create_dir(&archived)?;
        let records = concat!(
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"packed\",\"cwd\":\"/project\"}}\n",
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"Verify the archive\"}}\n",
        );
        let packed = compress_to_vec(records.as_bytes(), CompressionLevel::Fastest);
        fs::write(archived.join("rollout-archive.jsonl.zst"), &packed)?;
        fs::write(archived.join("rollout-truncated.jsonl.zst"), &packed[..8])?;

        let result = list_in([(Agent::Codex, home.path().to_owned())], 20, None, &|| true)?;
        assert_eq!(result.unreadable, 1);
        assert_eq!(result.sessions.len(), 1);
        let entry = &result.sessions[0];
        assert_eq!(entry.id, "packed");
        assert_eq!(entry.title, "Verify the archive");
        assert_eq!(entry.cwd, "/project");
        assert!(entry.archived);
        Ok(())
    }

    #[test]
    fn discovers_sibling_and_nested_profiles_with_sessions() -> Result<()> {
        let root = tempfile::tempdir()?;
        let user = root.path().join("user");
        let primary = root.path().join("accounts/codex");
        let sibling = root.path().join("accounts/.codex-work");
        let nested = user.join(".codex-profiles/testing");
        for folder in [
            primary.join("sessions"),
            sibling.join("sessions"),
            nested.join("archived_sessions"),
            user.join("unrelated/sessions"),
            user.join(".codex-misplaced/level1/level2/sessions"),
        ] {
            fs::create_dir_all(folder)?;
        }
        assert_eq!(
            profiles(Agent::Codex, primary.clone(), Some(&user), &|| true),
            [primary, sibling, nested]
        );
        let calls = std::cell::Cell::new(0);
        let primary = root.path().join("accounts/codex");
        let stopped = profiles(Agent::Codex, primary.clone(), Some(&user), &|| {
            calls.set(calls.get() + 1);
            false
        });
        assert_eq!(stopped, [primary]);
        assert!(calls.get() <= 2);
        Ok(())
    }
}
