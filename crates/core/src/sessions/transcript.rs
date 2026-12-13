//! Only conversation and tool records are visible to the session tools. Keep
//! the distiller's user-only excerpts independent of this richer projection.
use super::{Agent, Log, MAX_EXCERPT_SCAN, ScanReader, decode_line, flag, pi, string, user_text};
use crate::redaction;
use anyhow::{Result, ensure};
use nextjson::Value;
use std::{
    borrow::Cow,
    fs,
    io::{BufRead, BufReader, Read, Seek},
};

pub(super) struct Message {
    pub role: &'static str,
    pub text: String,
}

fn push<'a>(out: &mut Vec<Message>, role: &'static str, text: impl Into<Cow<'a, str>>) {
    let text = text.into();
    let trimmed = text.trim();
    if trimmed.is_empty() || (role == "user" && user_text(trimmed).is_none()) {
        return;
    }
    out.push(Message {
        role,
        text: if trimmed.len() == text.len() {
            text.into_owned()
        } else {
            trimmed.to_owned()
        },
    });
}

fn argument(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    let mut data = if let Some(text) = value.as_str() {
        if !crate::json::within_tree_limit(text.as_bytes()) {
            return "[Tool arguments too complex]".into();
        }
        let Ok(parsed) = nextjson::from_str::<Value>(text) else {
            if text.trim_start().starts_with(['{', '[']) {
                return "[Invalid tool arguments]".into();
            }
            return text.to_owned();
        };
        parsed
    } else {
        value.clone()
    };
    redaction::masked_value(&mut data);
    data.to_string()
}

fn tool(out: &mut Vec<Message>, name: &str, input: Option<&Value>) {
    push(out, "tool", format!("{name} {}", argument(input)));
}

fn text_parts(value: &Value) -> String {
    if let Some(s) = value.as_str() {
        return s.into();
    }
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| match string(part, "/type") {
            "text" | "output_text" | "input_text" => Some(string(part, "/text")),
            "content" if string(part, "/content/type") == "text" => {
                Some(string(part, "/content/text"))
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn blocks(out: &mut Vec<Message>, message: &Value, kind: &str) {
    let role = match message
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or_default()
    {
        "user" => "user",
        "assistant" => "assistant",
        "toolResult" | "tool" => "result",
        "" => match kind {
            "user" => "user",
            "assistant" => "assistant",
            _ => return,
        },
        _ => return,
    };
    let Some(content) = message.get("content") else {
        return;
    };
    if let Some(text) = content.as_str() {
        push(out, role, text);
        return;
    }
    let mut text = String::new();
    for block in content.as_array().into_iter().flatten() {
        match string(block, "/type") {
            "text" | "input_text" | "output_text" => {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(string(block, "/text"));
            }
            kind @ ("tool_use" | "toolCall" | "tool_result") => {
                push(out, role, std::mem::take(&mut text));
                if kind == "tool_result" {
                    if let Some(content) = block.get("content") {
                        push(out, "result", text_parts(content));
                    }
                } else {
                    tool(
                        out,
                        string(block, "/name"),
                        block.get("input").or_else(|| block.get("arguments")),
                    );
                }
            }
            _ => (),
        }
    }
    push(out, role, text);
}

#[derive(Default)]
struct Decoder {
    messages: Vec<Message>,
    codex_copy: Option<&'static str>,
    grok_chunk: Option<(&'static str, Option<u64>)>,
}

impl Decoder {
    fn codex(&mut self, row: &Value) {
        let Some(p) = row.get("payload") else { return };
        let kind = string(row, "/type");
        let (role, text, source) = match (kind, string(p, "/type")) {
            ("event_msg", "user_message") => ("user", string(p, "/message").to_owned(), "event"),
            ("event_msg", "agent_message") => {
                ("assistant", string(p, "/message").to_owned(), "event")
            }
            ("response_item", "message") => {
                let role = match string(p, "/role") {
                    "user" => "user",
                    "assistant" => "assistant",
                    _ => return,
                };
                (
                    role,
                    p.get("content").map(text_parts).unwrap_or_default(),
                    "item",
                )
            }
            ("response_item", "function_call" | "custom_tool_call") => {
                self.codex_copy = None;
                return tool(
                    &mut self.messages,
                    string(p, "/name"),
                    p.get("arguments").or_else(|| p.get("input")),
                );
            }
            ("response_item", "function_call_output" | "custom_tool_call_output") => {
                self.codex_copy = None;
                if let Some(output) = p.get("output") {
                    push(&mut self.messages, "result", text_parts(output));
                }
                return;
            }
            _ => return,
        };
        // Codex records the same turn as an event and a response item. Keep
        // genuine repeated prompts, even if they have exactly the same text.
        if let Some(old) = self.codex_copy.take()
            && old != source
            && let Some(previous) = self.messages.last()
            && previous.role == role
            && previous.text == text.trim()
        {
            return;
        }
        let index = self.messages.len();
        push(&mut self.messages, role, text);
        if self.messages.len() > index {
            self.codex_copy = Some(source);
        }
    }

    fn grok(&mut self, row: &Value) {
        let Some(update) = row.pointer("/params/update") else {
            return;
        };
        let previous = self.grok_chunk.take();
        if flag(update, "/_meta/hostTurn") {
            return;
        }
        let role = match string(update, "/sessionUpdate") {
            "user_message_chunk" => "user",
            "agent_message_chunk" => "assistant",
            "tool_call" => {
                return tool(
                    &mut self.messages,
                    string(update, "/title"),
                    update.get("rawInput"),
                );
            }
            "tool_call_update" => {
                if let Some(value) = update.get("content") {
                    push(&mut self.messages, "result", text_parts(value));
                }
                return;
            }
            _ => return,
        };
        if string(update, "/content/type") != "text" {
            return;
        }
        let key = (
            role,
            update.pointer("/_meta/promptIndex").and_then(Value::as_u64),
        );
        let text = string(update, "/content/text");
        if previous == Some(key)
            && let Some(message) = self.messages.last_mut()
        {
            message.text.push_str(text);
        } else {
            self.messages.push(Message {
                role,
                text: text.to_owned(),
            });
        }
        self.grok_chunk = Some(key);
    }
}

impl Log<'_> {
    // Use one open file for identity and content. A new file at the same path
    // between header selection and decoding cannot replace the chosen log.
    pub(super) fn open_transcript(
        &self,
        active: &dyn Fn() -> bool,
    ) -> Result<Option<(String, fs::File)>> {
        let file = fs::File::open(&self.path)?;
        let id = if self.agent == Agent::Grok {
            let Some(summary) = super::grok::summary(&self.path)? else {
                return Ok(None);
            };
            summary.id
        } else {
            let source = ScanReader {
                source: self.reader(&file)?,
                active,
            };
            let Some((id, _, _)) = self.header_fields(source, false)? else {
                return Ok(None);
            };
            id
        };
        Ok(Some((id, file)))
    }

    #[cfg(test)]
    fn transcript(
        &self,
        file: fs::File,
        expected: &str,
        active: &dyn Fn() -> bool,
    ) -> Result<Vec<Message>> {
        let mut messages = Vec::new();
        self.visit_messages(file, expected, active, &mut |m| {
            messages.push(m);
            true
        })?;
        Ok(messages)
    }

    // Returning false stops projecting messages. A later header can still
    // invalidate an earlier match, so validate the log through EOF.
    pub(super) fn visit_messages(
        &self,
        mut file: fs::File,
        expected: &str,
        active: &dyn Fn() -> bool,
        visit: &mut dyn FnMut(Message) -> bool,
    ) -> Result<()> {
        ensure!(active(), "session scan cancelled");
        if !self.path.extension().is_some_and(|ext| ext == "zst") {
            ensure!(
                file.metadata()?.len() <= MAX_EXCERPT_SCAN,
                "session exceeds the size limit"
            );
        }
        file.rewind()?;
        let mut emit = |mut message: Message| -> Result<bool> {
            ensure!(active(), "session scan cancelled");
            // Grok chunks become visible only after the last chunk arrives.
            if self.agent == Agent::Grok
                && (message.text.trim().is_empty()
                    || message.role == "user" && user_text(&message.text).is_none())
            {
                return Ok(true);
            }
            if let Cow::Owned(masked) = redaction::masked_text(&message.text) {
                message.text = masked;
            }
            Ok(visit(message))
        };
        if matches!(self.agent, Agent::Pi | Agent::Omp) {
            let mut messages = Vec::new();
            pi::visit_branch(
                file,
                self.agent == Agent::Omp,
                expected,
                pi::Projection::Conversation,
                active,
                |row| {
                    blocks(&mut messages, row, "message");
                    for message in messages.drain(..) {
                        if !emit(message)? {
                            return Ok(false);
                        }
                    }
                    Ok(true)
                },
            )?;
        } else {
            let mut decoder = Decoder::default();
            self.visit_rows(self.reader(file)?, expected, active, |row| {
                match self.agent {
                    Agent::Claude => {
                        if let kind @ ("user" | "assistant") = string(row, "/type")
                            && let Some(message) = row.get("message")
                        {
                            blocks(&mut decoder.messages, message, kind);
                        }
                    }
                    Agent::Codex => decoder.codex(row),
                    Agent::Grok => decoder.grok(row),
                    _ => unreachable!(),
                }
                // Only the final Codex record can still be paired with a copy,
                // and only the current Grok message can receive another chunk.
                let pending =
                    usize::from(decoder.codex_copy.is_some() || decoder.grok_chunk.is_some());
                let ready = decoder.messages.len() - pending;
                let mut keep_reading = true;
                for message in decoder.messages.drain(..ready) {
                    if !emit(message)? {
                        keep_reading = false;
                        break;
                    }
                }
                if !keep_reading {
                    decoder = Decoder::default();
                }
                Ok(keep_reading)
            })?;
            for message in decoder.messages {
                if !emit(message)? {
                    break;
                }
            }
        }
        Ok(())
    }

    // Memory previews and MCP have different projections, but must agree on
    // which rows belong to a session, including after the output limit is hit.
    pub(super) fn visit_rows(
        &self,
        source: impl Read,
        expected: &str,
        active: &dyn Fn() -> bool,
        mut project: impl FnMut(&Value) -> Result<bool>,
    ) -> Result<()> {
        let source = ScanReader { source, active };
        let mut reader = BufReader::new(source.take(MAX_EXCERPT_SCAN + 1));
        let mut line = Vec::new();
        let mut total = 0;
        let mut selected = false;
        let mut projecting = true;
        loop {
            ensure!(active(), "session scan cancelled");
            line.clear();
            let n = reader.read_until(b'\n', &mut line)?;
            if n == 0 {
                break;
            }
            total += n as u64;
            ensure!(total <= MAX_EXCERPT_SCAN, "session exceeds the size limit");
            // After filling a page, only another Codex header can change
            // its identity. The type string can use JSON Unicode escapes.
            if !projecting
                && (self.agent != Agent::Codex
                    || memchr::memmem::find(&line, b"session_meta").is_none()
                        && memchr::memmem::find(&line, br"\u").is_none())
            {
                ensure!(
                    crate::json::within_tree_limit(&line),
                    "session entry too complex"
                );
                continue;
            }
            let Some(row) = decode_line(&line) else {
                // Skipping an oversized header could associate the next
                // record with the wrong session. Reject the entire log.
                ensure!(
                    crate::json::within_tree_limit(&line),
                    "session entry too complex"
                );
                continue;
            };
            match self.agent {
                Agent::Codex if string(&row, "/type") == "session_meta" => {
                    ensure!(
                        super::codex_id(&row) == Some(expected),
                        "session identity changed"
                    );
                    selected = true;
                    // Memory extracts the project from this validated header.
                    if !projecting {
                        continue;
                    }
                }
                _ if !projecting => continue,
                Agent::Claude if !super::claude_visible(&row, expected, &mut selected) => continue,
                Agent::Codex if !selected => continue,
                _ => (),
            }
            projecting = project(&row)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn a_dense_session_header_cannot_splice_logs_or_expose_opaque_arguments() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("rollout-mixed.jsonl");
        let dense = format!(
            r#"{{"access_token":"private","data":[{}1]}}"#,
            "1,".repeat(32768)
        );
        for raw in [
            &dense,
            &dense[..dense.len() - 1],
            r#"{"access_token":"private""#,
        ] {
            assert!(!argument(Some(&json!(raw))).contains("private"));
        }
        let log = Log {
            agent: Agent::Codex,
            profile: dir.path(),
            path,
            modified: std::time::SystemTime::now(),
            archived: false,
        };
        fs::write(
            &log.path,
            format!(
                "{}\n{}\n{}\n",
                json!({"type":"session_meta","payload":{"id":"one"}}),
                format_args!(
                    r#"{{"type":"session_meta","payload":{{"id":"two"}},"extra":{dense}}}"#
                ),
                json!({"type":"event_msg","payload":{"type":"user_message","message":"foreign"}})
            ),
        )?;
        let (_, file) = log.open_transcript(&|| true)?.unwrap();
        assert!(log.transcript(file, "one", &|| true).is_err());
        Ok(())
    }

    #[test]
    fn packed_codex_pairs_preserve_repeated_prompts_and_tool_boundaries() -> Result<()> {
        use ruzstd::encoding::{CompressionLevel, compress_to_vec};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("rollout-example.jsonl.zst");
        let event =
            json!({"type":"event_msg","payload":{"type":"user_message","message":"same prompt"}});
        let item = json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"same prompt"}]}});
        let rows = [
            json!({"type":"session_meta","payload":{"id":"packed"}}),
            event.clone(),
            item.clone(),
            item,
            event,
            json!({"type":"response_item","payload":{"type":"reasoning","summary":"hidden"}}),
            json!({"type":"response_item","payload":{"type":"function_call","name":"check","arguments":"{\"access_token\":\"private\"}"}}),
            json!({"type":"response_item","payload":{"type":"function_call_output","output":"build complete"}}),
            json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"done"}]}}),
            json!({"type":"event_msg","payload":{"type":"agent_message","message":"done"}}),
        ];
        let text = rows
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(
            &path,
            compress_to_vec(text.as_bytes(), CompressionLevel::Fastest),
        )?;
        let log = Log {
            agent: Agent::Codex,
            profile: dir.path(),
            path,
            modified: std::time::SystemTime::now(),
            archived: true,
        };
        let messages = log.transcript(fs::File::open(&log.path)?, "packed", &|| true)?;
        assert_eq!(
            messages
                .iter()
                .map(|m| (m.role, m.text.as_str()))
                .collect::<Vec<_>>(),
            [
                ("user", "same prompt"),
                ("user", "same prompt"),
                ("tool", r#"check {"access_token":"[REDACTED]"}"#),
                ("result", "build complete"),
                ("assistant", "done")
            ]
        );
        assert!(
            log.transcript(fs::File::open(&log.path)?, "packed", &|| false)
                .is_err()
        );
        assert!(
            log.transcript(fs::File::open(&log.path)?, "different", &|| true)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn claude_and_grok_project_only_visible_messages_and_tools() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for (agent, rows) in [
            (
                Agent::Claude,
                vec![
                    json!({"type":"user","isMeta":true,"message":{"content":"generated"}}),
                    json!({"type":"assistant","isSidechain":true,"message":{"content":"subagent"}}),
                    json!({"type":"user","sessionId":"other","message":{"content":"foreign"}}),
                    json!({"type":"assistant","message":{"content":"foreign response"}}),
                    json!({"type":"user","sessionId":"selected","message":{"content":"a prompt"}}),
                    json!({"type":"assistant","message":{"content":[{"type":"thinking","thinking":"private"},{"type":"text","text":"a reply"},{"type":"tool_use","name":"review"}]}}),
                    json!({"type":"user","message":{"content":[{"type":"tool_result","content":[{"type":"text","text":"output"}]}]}}),
                ],
            ),
            (
                Agent::Grok,
                vec![
                    json!({"params":{"update":{"sessionUpdate":"user_message_chunk","_meta":{"hostTurn":true},"content":{"type":"text","text":"generated"}}}}),
                    json!({"params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"a "}}}}),
                    json!({"params":{"update":{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"prompt"}}}}),
                    json!({"params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"a reply"}}}}),
                    json!({"params":{"update":{"sessionUpdate":"tool_call","title":"review"}}}),
                    json!({"params":{"update":{"sessionUpdate":"tool_call_update","content":[{"type":"content","content":{"type":"text","text":"output"}}]}}}),
                ],
            ),
        ] {
            let path = dir.path().join("log.jsonl");
            fs::write(
                &path,
                rows.iter()
                    .map(Value::to_string)
                    .collect::<Vec<_>>()
                    .join("\n"),
            )?;
            let log = Log {
                agent,
                profile: dir.path(),
                path,
                modified: std::time::SystemTime::now(),
                archived: false,
            };
            let messages = log.transcript(fs::File::open(&log.path)?, "selected", &|| true)?;
            assert_eq!(
                messages
                    .iter()
                    .map(|m| (m.role, m.text.as_str()))
                    .collect::<Vec<_>>(),
                [
                    ("user", "a prompt"),
                    ("assistant", "a reply"),
                    ("tool", "review"),
                    ("result", "output")
                ]
            );
        }
        Ok(())
    }
}
