//! Render a bounded read_session page while the decoder validates the entire
//! log. A later spoken match can replace a provisional tool match.
use super::{DEFAULT_CHARS, Heading, MAX_CHARS, Message, Query, count, text, window};
use crate::sessions::{Log, concise};
use anyhow::{Context, Result, ensure};
use nextjson::Value;
use std::{collections::VecDeque, fs::File};

struct Page {
    body: String,
    remaining: Option<usize>,
}

impl Page {
    fn start(
        focus: String,
        index: usize,
        before: &VecDeque<Message>,
        room: usize,
        full: bool,
    ) -> Self {
        let mut remaining = room.saturating_sub(focus.chars().count());
        let mut context = Vec::new();
        for (i, message) in before.iter().rev().enumerate() {
            let row = line(index - i - 1, message, 0, remaining, full);
            let Some(left) = remaining.checked_sub(row.chars().count()) else {
                break;
            };
            remaining = left;
            context.push(row);
        }
        let body = if context.is_empty() {
            focus
        } else {
            let mut body = String::new();
            body.extend(context.into_iter().rev());
            body.push_str(&focus);
            body
        };
        Self {
            body,
            remaining: Some(remaining),
        }
    }

    fn append(&mut self, index: usize, message: &Message, full: bool) {
        let Some(room) = self.remaining else { return };
        let row = line(index, message, 0, room, full);
        self.remaining = room.checked_sub(row.chars().count());
        if self.remaining.is_some() {
            self.body.push_str(&row);
        } else {
            let flag = if full { ", full=true" } else { "" };
            self.body.push_str(&format!(
                "[More messages. Use read_session with from={index}{flag}]"
            ));
        }
    }
}

fn preview_limit(message: &Message, room: usize, full: bool) -> usize {
    match (full, message.role) {
        (true, _) => room,
        (_, "tool" | "result") => room.min(400),
        _ => room.min(8000),
    }
}

fn line(index: usize, message: &Message, pos: usize, room: usize, full: bool) -> String {
    let shown = window(&message.text, pos, preview_limit(message, room, full));
    let mut row = format!("[{index}] {}\n{shown}\n", message.role);
    if shown.len() < message.text.len() {
        if full {
            row.push_str("[Message exceeds this page's character budget]\n");
        } else {
            row.push_str(&format!(
                "[Shortened. Use read_session with from={index}, full=true]\n"
            ));
        }
    }
    row
}

pub(super) fn read(
    log: &Log<'_>,
    file: File,
    id: &str,
    args: &Value,
    active: &dyn Fn() -> bool,
) -> Result<String> {
    let full = args.get("full").is_some_and(|v| {
        v.as_bool() == Some(true)
            || v.as_u64() == Some(1)
            || v.as_str()
                .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
    });
    let max = count(args, "max_chars")?
        .filter(|&v| v > 0)
        .unwrap_or(DEFAULT_CHARS)
        .clamp(1000, MAX_CHARS);
    let from = count(args, "from")?;
    let find = text(args, "find")?;
    let mut query = (from.is_none() && !find.is_empty())
        .then(|| Query::parse(find))
        .transpose()?;
    let heading = Heading::new(log, id)?;
    let mut header = None;
    let mut page: Option<Page> = None;
    let mut before = VecDeque::new();
    let mut next = 0;
    log.visit_messages(file, id, active, &mut |mut message| {
        let index = next;
        next += 1;
        if header.is_none() && message.role == "user" {
            header = Some(heading.render(&concise(&message.text)));
        }
        let spoken = matches!(message.role, "user" | "assistant");
        let hit = match &query {
            Some(q) if spoken || page.is_none() => q.position(&message, active),
            Some(_) => None,
            None => (index == from.unwrap_or(0) && page.is_none()).then_some(0),
        };
        if let Some(pos) = hit {
            // A log can start with a tool. Reserve the title until the first
            // visible user message arrives, even if this page fills earlier.
            let heading_chars = header.as_ref().map_or_else(
                || heading.render("").chars().count() + 120,
                |s| s.chars().count(),
            );
            let room = max.saturating_sub(heading_chars + 90);
            let focus = line(index, &message, pos, room.saturating_sub(96), full);
            page = Some(Page::start(focus, index, &before, room, full));
            if spoken {
                query = None;
                before.clear();
            }
        } else if let Some(p) = &mut page {
            p.append(index, &message, full);
        }
        if query.is_some() {
            // Most records will never become context. Keep their original
            // strings and render only at a hit. An extra scalar distinguishes
            // a shortened preview from a complete one, even for four-byte UTF-8.
            let bytes = 4 * (preview_limit(&message, max, full) + 1);
            if message.text.capacity() > bytes {
                message.text = message.text[..message.text.floor_char_boundary(bytes)].to_owned();
            }
            if before.len() == 3 {
                before.pop_front();
            }
            before.push_back(message);
        }
        query.is_some() || header.is_none() || page.as_ref().is_none_or(|p| p.remaining.is_some())
    })
    .context("Cannot read this session. Check the log identity, format and 16 MiB limit")?;
    ensure!(active(), "Session scan cancelled");
    let page = page.context(if query.is_some() {
        "No message or tool call matches every word"
    } else {
        "No message at the requested position"
    })?;
    let mut result = header.unwrap_or_else(|| heading.render(""));
    result.push('\n');
    result.push_str(&page.body);
    Ok(result)
}

#[test]
fn a_full_tool_page_can_be_replaced_and_a_late_header_invalidates_it() -> Result<()> {
    use crate::sessions::Agent;
    use nextjson::json;
    use std::{io::Write, time::SystemTime};
    let dir = tempfile::tempdir()?;
    let log = Log {
        agent: Agent::Codex,
        profile: dir.path(),
        path: dir.path().join("rollout-read.jsonl"),
        modified: SystemTime::now(),
        archived: false,
    };
    let mut out = File::create(&log.path)?;
    let event = |message: &str| json!({"type":"event_msg","payload":{"type":"agent_message","message":message}});
    let tool = |output: &str| json!({"type":"response_item","payload":{"type":"function_call_output","output":output}});
    let large = "文".repeat(12_000);
    for value in [
        json!({"type":"session_meta","payload":{"id":"read"}}),
        tool(&format!("{large} lookup")),
        tool(&large),
        json!({"type":"event_msg","payload":{"type":"user_message","message":"Visible title"}}),
        event("context zero"),
        event("context one"),
        event("context two"),
        event("context three"),
        event("lookup answer"),
        tool(&large),
        event("outside this page"),
    ] {
        writeln!(out, "{value}")?;
    }
    let (session, _) = log.open_transcript(&|| true)?.unwrap();
    let run = |args: Value| read(&log, File::open(&log.path)?, &session, &args, &|| true);
    let find = json!({"find":"lookup","max_chars":1000,"full":true});
    let answer = run(find.clone())?;
    assert!(answer.chars().count() <= 1000 && answer.contains("Visible title"));
    assert!(
        answer.contains("[7] assistant\nlookup answer") && answer.contains("from=8, full=true"),
        "{answer}"
    );
    assert!(!answer.contains("context zero") && !answer.contains("outside this page"));
    assert_eq!(answer.matches("context ").count(), 3);
    let first = run(json!({"from":0,"find":"lookup","max_chars":1000,"full":true}))?;
    assert!(first.contains("Visible title") && first.contains("from=1, full=true"));
    assert!(first.chars().count() <= 1000 && !first.contains("lookup answer"));
    let result = run(json!({"find":"lookup 文","max_chars":1000,"full":true}))?;
    assert!(result.contains("文 lookup") && !result.contains("lookup answer"));
    let last = run(json!({"from":9}))?;
    assert!(last.contains("[9] assistant\noutside this page") && !last.contains("More messages"));
    assert!(run(json!({"from":10})).is_err());
    writeln!(
        out,
        r#"{{"type":"session\u005fmeta","payload":{{"id":"other"}}}}"#
    )?;
    assert!(run(find).is_err());
    Ok(())
}
