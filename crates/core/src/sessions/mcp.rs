//! Local session tools use the same profile discovery and active-branch rules
//! as the desktop. A supplied session reference never becomes a file path.
use super::{Agent, Log, ordered_logs, session_profiles_while, transcript::Message};
use crate::{
    config,
    mcp_stdio::{self, VERSIONS, rpc_error},
    redaction,
};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use regex::{Regex, RegexBuilder};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::{BTreeSet, HashMap},
    io::{BufRead, Write},
    path::Path,
    time::{Duration, SystemTime},
};
use tokio::time::Instant;

mod page;
mod seen;

const DEFAULT_CHARS: usize = 20_000;
const MAX_CHARS: usize = 100_000;
const MAX_HITS: usize = 50;
const SEARCH: &str = "search_sessions";
const READ: &str = "read_session";

// A full directory pass can outlive the enabled-agent list. Check the
// settings periodically, latch a revocation, and always check at publication.
pub(crate) fn scan_guard(
    active: impl Fn() -> bool,
    allowed: impl Fn() -> bool,
) -> impl Fn() -> bool {
    let next = Cell::new(Some(Instant::now() + Duration::from_secs(1)));
    move || {
        let Some(at) = next.get() else { return false };
        if !active() {
            next.set(None);
            return false;
        }
        if Instant::now() >= at {
            if !allowed() {
                next.set(None);
                return false;
            }
            next.set(Some(Instant::now() + Duration::from_secs(1)));
        }
        true
    }
}

fn tools() -> Value {
    let tool = |name, title, description, properties: Value, required| {
        json!({"name":name,"title":title,"description":description,
            "inputSchema":{"type":"object","properties":properties,"required":[required],"additionalProperties":false},
            "annotations":{"readOnlyHint":true,"openWorldHint":false}})
    };
    let search = tool(
        SEARCH,
        "Search sessions",
        "Find recent local conversations. Every word must occur in one message, tool call or result. Quote adjacent words. Use read_session with an agent:id from the results.",
        json!({"query":{"type":"string"},"agent":{"type":"string"},"days":{"type":"integer","minimum":1},"limit":{"type":"integer","minimum":1,"maximum":MAX_HITS,"default":10}}),
        "query",
    );
    let read = tool(
        READ,
        "Read session",
        "Read numbered messages from a local conversation. Pass the profile from search_sessions to disambiguate identical session IDs. Start at from (zero-based), or use find to include the match and up to three preceding messages. Use full for longer messages and tool results.",
        json!({"session":{"type":"string"},"profile":{"type":"string","pattern":"^[0-9a-f]{24}$"},"find":{"type":"string"},"from":{"type":"integer","minimum":0},"max_chars":{"type":"integer","minimum":1000,"maximum":MAX_CHARS,"default":DEFAULT_CHARS},"full":{"type":"boolean","default":false}}),
        "session",
    );
    json!({"tools":[search,read]})
}

fn agent(name: &str) -> Result<Agent> {
    let name = name.trim().to_ascii_lowercase();
    match name.as_str() {
        "claude code" | "claude-code" => Ok(Agent::Claude),
        "oh my pi" | "oh-my-pi" => Ok(Agent::Omp),
        "grok build" => Ok(Agent::Grok),
        _ => Agent::by_id(&name).context("Unknown session agent"),
    }
}

struct Query(Vec<Regex>);

impl Query {
    fn parse(text: &str) -> Result<Self> {
        ensure!(text.len() <= 1024, "Query too long");
        let mut terms = Vec::new();
        for (i, part) in text.split('"').enumerate() {
            let words = part.split_whitespace().map(regex::escape);
            if i % 2 == 1 {
                terms.push(words.collect::<Vec<_>>().join(r"\s+"));
            } else {
                terms.extend(words);
            }
        }
        terms.retain(|term| term.chars().any(char::is_alphanumeric));
        ensure!(
            !terms.is_empty() && terms.len() <= 32,
            "Specify between 1 and 32 words or phrases"
        );
        Ok(Self(
            terms
                .into_iter()
                .map(|s| RegexBuilder::new(&s).case_insensitive(true).build())
                .collect::<Result<_, _>>()?,
        ))
    }

    fn position(&self, message: &Message, active: &dyn Fn() -> bool) -> Option<usize> {
        let hit = self.0[0].find(&message.text)?;
        self.0[1..]
            .iter()
            .all(|q| active() && q.is_match(&message.text))
            .then_some(hit.start())
    }

    // Keep only a title and one excerpt while the decoder checks the rest of
    // the log. As in read_session, a spoken match takes priority over a tool.
    fn search(
        &self,
        log: &Log<'_>,
        file: std::fs::File,
        id: &str,
        active: &dyn Fn() -> bool,
    ) -> Result<Option<String>> {
        let mut title = None;
        let mut hit = None;
        let mut spoken = false;
        let mut index = 0;
        log.visit_messages(file, id, active, &mut |message| {
            if title.is_none() && message.role == "user" {
                title = Some(super::concise(&message.text));
            }
            let voice = matches!(message.role, "user" | "assistant");
            if !spoken
                && (voice || hit.is_none())
                && let Some(pos) = self.position(&message, active)
            {
                let excerpt = window(&message.text, pos, 500)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                hit = Some(format!("[{index}] {} · {excerpt}", message.role));
                spoken = voice;
            }
            index += 1;
            !spoken || title.is_none()
        })?;
        let Some(row) = hit else { return Ok(None) };
        let heading = Heading::new(log, id)?;
        Ok(Some(format!(
            "{}\n{row}",
            heading.render(title.as_deref().unwrap_or_default())
        )))
    }
}

fn window(text: &str, hit: usize, size: usize) -> &str {
    if text.len() <= size {
        return text;
    }
    // `hit` is a byte offset in the original UTF-8 text, never in a folded copy.
    let start = text[..hit]
        .char_indices()
        .rev()
        .nth(size / 3)
        .map_or(0, |(i, _)| i);
    let end = text[start..]
        .char_indices()
        .nth(size)
        .map_or(text.len(), |(i, _)| start + i);
    let start = if end == text.len() {
        text.char_indices()
            .rev()
            .nth(size.saturating_sub(1))
            .map_or(0, |(i, _)| i)
    } else {
        start
    };
    &text[start..end]
}

fn profile_id(path: &Path) -> String {
    hex::encode(&Sha256::digest(path.as_os_str().as_encoded_bytes())[..12])
}

struct Heading {
    reference: String,
    modified: String,
}

impl Heading {
    fn new(log: &Log<'_>, id: &str) -> Result<Self> {
        Ok(Self {
            reference: format!(
                "{}:{id} · profile={}",
                log.agent.id(),
                profile_id(log.profile)
            ),
            modified: log.timestamp()?,
        })
    }

    fn render(&self, title: &str) -> String {
        let title = redaction::masked_text(title);
        format!(
            "{} · {} · {}",
            self.reference,
            window(&title, 0, 120),
            self.modified
        )
    }
}

fn count(args: &Value, key: &str) -> Result<Option<usize>> {
    args.get(key)
        .map(|v| {
            v.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .or_else(|| v.as_str()?.trim().parse().ok())
                .context("Expected a non-negative integer")
        })
        .transpose()
}

fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args.get(key).map_or(Ok(""), |v| {
        v.as_str().map(str::trim).context("Expected a string")
    })
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && !id.chars().any(char::is_control) && id.trim() == id
}

fn call(
    dir: &Path,
    allowed: &BTreeSet<String>,
    tool: &str,
    args: &Value,
    current: Option<&str>,
    active: &dyn Fn() -> bool,
) -> Result<String> {
    ensure!(args.is_object(), "Expected a tool arguments object");
    ensure!(!allowed.is_empty(), "No agents enabled for Sessions MCP");
    if tool == READ {
        let (name, id) = text(args, "session")?
            .split_once(':')
            .filter(|(_, id)| valid_id(id))
            .context("Expected an agent:id from search_sessions")?;
        let agent = agent(name)?;
        ensure!(allowed.contains(agent.id()), "Session agent is disabled");
        let profile = text(args, "profile")?;
        let roots = session_profiles_while(dir, agent, active)
            .into_iter()
            .filter(|path| profile.is_empty() || profile_id(path) == profile)
            .map(|path| (agent, path))
            .collect::<Vec<_>>();
        let (log, file) = super::find_session(
            &roots,
            id,
            None,
            active,
            "Pass the profile from search_sessions",
        )?;
        return page::read(&log, file, id, args, active);
    }
    let name = text(args, "agent")?;
    let selected = (!name.is_empty()).then(|| agent(name)).transpose()?;
    let query = Query::parse(text(args, "query")?)?;
    ensure!(
        selected.is_none_or(|a| allowed.contains(a.id())),
        "Session agent is disabled"
    );
    let roots = allowed
        .iter()
        .filter_map(|a| Agent::by_id(a))
        .filter(|a| selected.is_none_or(|s| s == *a))
        .flat_map(|a| {
            session_profiles_while(dir, a, active)
                .into_iter()
                .map(move |p| (a, p))
        })
        .collect::<Vec<_>>();
    ensure!(active(), "Session scan cancelled");
    let limit = count(args, "limit")?
        .filter(|v| *v > 0)
        .unwrap_or(10)
        .min(MAX_HITS);
    let since = count(args, "days")?.filter(|v| *v > 0).and_then(|days| {
        SystemTime::now().checked_sub(Duration::from_secs((days as u64).saturating_mul(86400)))
    });
    let logs = ordered_logs(&roots, super::Filter::Recent(since), active);
    let profiles: HashMap<_, _> = roots
        .iter()
        .map(|(agent, path)| {
            let profile = profile_id(path);
            let prefix = Sha256::new()
                .chain_update(agent.id())
                .chain_update([0])
                .chain_update(profile);
            ((agent.id(), path.as_path()), prefix)
        })
        .collect();
    let mut seen = seen::Seen::default();
    let mut hits = Vec::new();
    let mut skipped = 0;
    let mut more = false;
    for log in logs {
        ensure!(active(), "Session scan cancelled");
        let log = log.context("Cannot list the selected sessions")?;
        let (id, file) = match log.open_transcript(active) {
            Ok(Some(s)) => s,
            Ok(None) => continue,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        if !valid_id(&id) || current == Some(&id) {
            continue;
        }
        let prefix = &profiles[&(log.agent.id(), log.profile)];
        // Record even unreadable and non-matching copies before searching.
        let digest = prefix.clone().chain_update(&id).finalize();
        let key = digest[..16].try_into().unwrap();
        if !seen
            .record(key)
            .context("Cannot track session identities")?
        {
            continue;
        }
        let result = query.search(&log, file, &id, active);
        if matches!(result, Ok(None))
            || !seen
                .newest(&key, active)
                .context("Cannot verify the newest session copy")?
        {
            continue;
        }
        if let Ok(Some(hit)) = result {
            if hits.len() == limit {
                more = true;
                break;
            }
            hits.push(hit);
        } else {
            skipped += 1;
        }
    }
    ensure!(active(), "Session scan cancelled");
    let mut result = if hits.is_empty() {
        "No matching sessions.".to_owned()
    } else {
        hits.join("\n\n") + "\nUse read_session with session=agent:id and the matching profile."
    };
    if more {
        result.push_str(if limit == MAX_HITS {
            "\nNarrow the results with agent, days or more words."
        } else {
            "\nMore results available. Increase limit up to 50."
        });
    }
    if skipped > 0 {
        result.push_str(&format!(
            "\nSkipped {skipped} unreadable or oversized logs."
        ));
    }
    Ok(result)
}

pub(crate) fn reply(
    dir: &Path,
    brand: &str,
    agents: &BTreeSet<String>,
    (method, params, id): (&str, &Value, &Value),
    current: Option<&str>,
    active: &dyn Fn() -> bool,
) -> Value {
    let result = match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .filter(|v| VERSIONS.contains(v))
                .unwrap_or(VERSIONS[0]);
            json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":format!("{brand}-sessions"),"version":env!("CARGO_PKG_VERSION")},"instructions":"Search and read conversations from enabled local agents."})
        }
        "ping" | "logging/setLevel" => json!({}),
        "tools/list" => tools(),
        "tools/call" => {
            let Some(name @ (SEARCH | READ)) = params.get("name").and_then(Value::as_str) else {
                return rpc_error(id, -32602, "Unknown session tool");
            };
            match call(
                dir,
                agents,
                name,
                params.get("arguments").unwrap_or(&Value::Null),
                current,
                active,
            ) {
                Ok(text) => json!({"content":[{"type":"text","text":text}]}),
                Err(e) => json!({"isError":true,"content":[{"type":"text","text":e.to_string()}]}),
            }
        }
        _ => return rpc_error(id, -32601, "Method not found"),
    };
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

pub fn serve(dir: &Path, input: impl BufRead, output: impl Write) -> Result<()> {
    mcp_stdio::serve(input, output, |message| {
        let id = message.get("id")?;
        let Some(method) = message.get("method").and_then(Value::as_str).filter(|_| {
            message.get("jsonrpc").and_then(Value::as_str) == Some("2.0")
                && (id.is_string() || id.as_number().is_some())
        }) else {
            return Some(rpc_error(&Value::Null, -32600, "Invalid request"));
        };
        let Ok(agents) = config::load(dir).map(|c| c.mcp_session_agents) else {
            return Some(rpc_error(id, -32603, "Session settings unavailable"));
        };
        let started = Instant::now();
        let current = || config::load(dir).is_ok_and(|cfg| cfg.mcp_session_agents == agents);
        let active = scan_guard(|| started.elapsed() < Duration::from_secs(30), &current);
        let output = reply(
            dir,
            "crabforge",
            &agents,
            (method, message.get("params").unwrap_or(&Value::Null), id),
            std::env::var("CODEX_THREAD_ID")
                .or_else(|_| std::env::var("CLAUDE_CODE_SESSION_ID"))
                .ok()
                .as_deref(),
            &active,
        );
        if started.elapsed() >= Duration::from_secs(30) {
            return Some(rpc_error(id, -32000, "Session request timed out"));
        }
        if method == "tools/call" && (!active() || !current()) {
            return Some(rpc_error(id, -32800, "Session permissions changed"));
        }
        Some(output)
    })
}

#[test]
fn search_keeps_visible_indexes_and_rejects_late_identity_changes() -> Result<()> {
    use std::fs::{self, File};
    let dir = tempfile::tempdir()?;
    let log = super::Log {
        agent: Agent::Codex,
        profile: dir.path(),
        path: dir.path().join("rollout-1.jsonl"),
        modified: SystemTime::now(),
        archived: false,
    };
    let rows = [
        json!({"type":"session_meta","payload":{"id":"one"}}),
        json!({"type":"response_item","payload":{"type":"function_call_output","output":"needle tool"}}),
        json!({"type":"event_msg","payload":{"type":"user_message","message":"Start here"}}),
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":"Start here"}}),
        json!({"type":"event_msg","payload":{"type":"agent_message","message":"needle answer for reader@example.org"}}),
        json!({"type":"event_msg","payload":{"type":"agent_message","message":"later needle"}}),
    ];
    let body = rows
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(&log.path, &body)?;
    let (session, file) = log.open_transcript(&|| true)?.unwrap();
    let q = Query::parse("needle")?;
    let excerpt = q.search(&log, file, &session, &|| true)?.unwrap();
    assert!(
        excerpt.contains("Start here") && excerpt.contains("[2] assistant · needle answer"),
        "{excerpt}"
    );
    assert!(!excerpt.contains("reader@example.org") && !excerpt.contains("later needle"));
    let read = |args: Value| page::read(&log, File::open(&log.path)?, &session, &args, &|| true);
    let answer = read(json!({"find":"needle"}))?;
    assert!(
        answer.contains("[2] assistant\nneedle answer") && !answer.contains("reader@example.org")
    );
    let foreign = json!({"type":"session_meta","payload":{"id":"other"}});
    fs::write(&log.path, format!("{body}\n{foreign}"))?;
    assert!(read(json!({"from":0})).is_err());
    assert!(
        q.search(&log, File::open(&log.path)?, &session, &|| true)
            .is_err()
    );
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn permissions_removed_mid_scan_stay_revoked_after_reenable() {
    let enabled = Cell::new(true);
    let checks = Cell::new(0);
    let active = scan_guard(
        || true,
        || {
            checks.set(checks.get() + 1);
            enabled.get()
        },
    );
    for _ in 0..8192 {
        assert!(active());
    }
    assert_eq!(checks.get(), 0);
    tokio::time::advance(Duration::from_secs(1)).await;
    assert!(active());
    enabled.set(false);
    tokio::time::advance(Duration::from_secs(1)).await;
    assert!(!active());
    enabled.set(true);
    tokio::time::advance(Duration::from_secs(2)).await;
    assert!(!active());
    assert_eq!(checks.get(), 2);
}
