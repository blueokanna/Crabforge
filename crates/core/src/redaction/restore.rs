use super::Replacements;
use crate::translate::sse;
use axum_core::{body::Body, response::Response};
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use http::header;
use nextjson::Value;
use std::{collections::BTreeMap, io};

const LIMIT: usize = crate::gateway::BODY_LIMIT;
const MARK: &str = "⟦cf_";
const TAG_LEN: usize = MARK.len() + 32 + '⟧'.len_utf8();

impl Replacements {
    pub(crate) fn tool_text(&self, text: String) -> anyhow::Result<String> {
        Ok(self.restore_tool_text(&text)?.unwrap_or(text))
    }

    pub(crate) fn restore_tool_text(&self, text: &str) -> anyhow::Result<Option<String>> {
        if self.0.is_empty() {
            return Ok(None);
        }
        const TOOL_LIMIT: usize = 2 * 1024 * 1024;
        // Include unchanged text and repeated secrets in the allocation bound.
        // Foreign tags require no copy or JSON rewrite.
        let mut size = 0;
        let mut copied = 0;
        for (at, secret) in self.matches(text) {
            size += at - copied + secret.len();
            anyhow::ensure!(size <= TOOL_LIMIT, "Restored tool reply exceeds 2 MiB");
            copied = at + TAG_LEN;
        }
        if copied == 0 {
            return Ok(None);
        }
        size += text.len() - copied;
        anyhow::ensure!(size <= TOOL_LIMIT, "Restored tool reply exceeds 2 MiB");
        Ok(Some(self.expand(text, false, &mut 0, size)?))
    }

    fn matches<'a>(&'a self, text: &'a str) -> impl Iterator<Item = (usize, &'a str)> {
        text.match_indices(MARK).filter_map(|(at, _)| {
            let tag = text.get(at..at + TAG_LEN)?;
            Some((at, self.0.get(tag)?.as_str()))
        })
    }

    fn expand(
        &self,
        text: &str,
        escaped: bool,
        expanded: &mut usize,
        capacity: usize,
    ) -> io::Result<String> {
        let mut result = String::with_capacity(capacity);
        let mut copied = 0;
        for (at, secret) in self.matches(text) {
            result.push_str(&text[copied..at]);
            *expanded = expanded.saturating_add(secret.len());
            if *expanded > LIMIT {
                return Err(io::Error::other("reply restoration limit exceeded"));
            }
            if escaped {
                let quoted =
                    nextjson::to_string(secret).map_err(|e| io::Error::other(e.to_string()))?;
                result.push_str(&quoted[1..quoted.len() - 1]);
            } else {
                result.push_str(secret);
            }
            copied = at + TAG_LEN;
        }
        result.push_str(&text[copied..]);
        Ok(result)
    }

    /// Only generated text and tool inputs are eligible. Leave metadata, signatures,
    /// headers, unsuccessful responses and foreign tags alone.
    pub(crate) fn restore(self, response: Response) -> Response {
        if self.0.is_empty()
            || !response.status().is_success()
            || response.headers().contains_key(header::CONTENT_ENCODING)
        {
            return response;
        }
        let events = sse::is_event_stream(response.headers());
        let lines = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/x-ndjson"));
        let (mut head, body) = response.into_parts();
        head.headers.remove(header::CONTENT_LENGTH);
        head.headers.remove(header::ETAG);
        head.headers.remove("content-digest");
        head.headers.remove("content-md5");
        let output = async_stream::try_stream! {
            let mut chunks = body.into_data_stream();
            let mut raw = BytesMut::new();
            let mut batch = Batch::default();
            let mut parser = sse::Parser::default();
            let mut line_empty = true;
            let mut after_cr = false;
            let mut passthrough = false;
            while let Some(chunk) = chunks.next().await {
                let chunk = chunk.map_err(io::Error::other)?;
                if passthrough { yield chunk; continue; }
                if !events && !lines {
                    if raw.len().saturating_add(chunk.len()) > LIMIT {
                        passthrough = true;
                        yield raw.split().freeze();
                        yield chunk;
                    } else { raw.extend_from_slice(&chunk); }
                    continue;
                }
                for (i, &byte) in chunk.iter().enumerate() {
                    if raw.len() >= 2 * 1024 * 1024 {
                        yield batch.drain()?;
                        yield raw.split().freeze();
                        yield chunk.slice(i..);
                        passthrough = true;
                        break;
                    }
                    raw.extend_from_slice(&[byte]);
                    let event = if events {
                        match parser.push(byte) {
                            Ok(event) => event,
                            Err(_) => {
                                yield batch.drain()?;
                                yield raw.split().freeze();
                                yield chunk.slice(i+1..);
                                passthrough = true;
                                break;
                            }
                        }
                    } else { None };
                    let skip_lf = after_cr && byte == b'\n';
                    after_cr = byte == b'\r';
                    if skip_lf { continue; }
                    if !matches!(byte, b'\n' | b'\r') { line_empty = false; continue; }
                    let complete = lines || line_empty;
                    line_empty = true;
                    if !complete { continue; }
                    let frame = raw.split().freeze();
                    let data = if lines { frame.as_ref() } else { event.as_ref().filter(|(name,_)| name != "error").map_or(&[][..], |(_, s)| s.as_bytes()) };
                    let done = data == b"[DONE]";
                    batch.push(&self, frame.clone(), data, events)?;
                    if done || batch.ready() { yield batch.drain()?; }
                }
            }
            if !raw.is_empty() && !passthrough {
                let frame = raw.freeze();
                if events {
                    if !batch.frames.is_empty() { yield batch.drain()?; }
                    yield frame;
                } else {
                    batch.push(&self, frame.clone(), &frame, false)?;
                }
            }
            if !batch.frames.is_empty() { yield batch.drain()?; }
        };
        Response::from_parts(
            head,
            Body::from_stream(output.map(|item: io::Result<Bytes>| item)),
        )
    }
}

struct Frame {
    raw: Bytes,
    changed: Option<Value>,
    event: bool,
}

/// Hold only a possible split tag and its intervening events. Independent choices,
/// content blocks and parallel tools use different channels.
#[derive(Default)]
struct Batch {
    frames: Vec<Frame>,
    tails: BTreeMap<String, String>,
    bytes: usize,
    expanded: usize,
}

impl Batch {
    fn ready(&self) -> bool {
        self.tails.is_empty() || self.frames.len() >= 128 || self.bytes >= 256 * 1024
    }

    fn push(
        &mut self,
        table: &Replacements,
        raw: Bytes,
        data: &[u8],
        event: bool,
    ) -> io::Result<()> {
        self.bytes += raw.len();
        let mut changed = None;
        if (!self.tails.is_empty()
            || data.contains(&0xe2)
            || data.windows(4).any(|s| s.eq_ignore_ascii_case(b"\\u27")))
            && let Ok(mut value) = nextjson::from_slice::<Value>(data)
        {
            let mut modified = false;
            visit(&mut value, "", Field::Root, &mut |path, text, escaped| {
                let prior = self.tails.remove(path);
                if prior.is_none() && !text.contains('⟦') {
                    return Ok(());
                }
                let mut joined = prior.unwrap_or_default();
                joined.push_str(text);
                if let Some(at) = joined.rfind('⟦') {
                    let tail = &joined[at..];
                    if tail.len() < TAG_LEN
                        && table
                            .0
                            .range(tail.to_owned()..)
                            .next()
                            .is_some_and(|(key, _)| key.starts_with(tail))
                    {
                        self.tails.insert(path.to_owned(), joined.split_off(at));
                    }
                }
                let result = table.expand(&joined, escaped, &mut self.expanded, joined.len())?;
                modified |= *text != result;
                *text = result;
                Ok(())
            })?;
            if modified {
                changed = Some(value);
            }
        }
        self.frames.push(Frame {
            raw,
            changed,
            event,
        });
        Ok(())
    }

    fn drain(&mut self) -> io::Result<Bytes> {
        self.bytes = 0;
        // Flush a literal unfinished prefix on EOF, [DONE] or the batch limit.
        for frame in self.frames.iter_mut().rev() {
            if self.tails.is_empty() {
                break;
            }
            if let Some(value) = &mut frame.changed {
                visit(value, "", Field::Root, &mut |path, text, _| {
                    if let Some(suffix) = self.tails.remove(path) {
                        text.push_str(&suffix);
                    }
                    Ok(())
                })?;
            }
        }
        self.tails.clear();
        if self.frames.len() == 1 && self.frames[0].changed.is_none() {
            return Ok(self.frames.pop().unwrap().raw);
        }
        let mut output = Vec::new();
        for frame in self.frames.drain(..) {
            let Some(value) = frame.changed else {
                output.extend_from_slice(&frame.raw);
                continue;
            };
            let json = nextjson::to_vec(&value).map_err(|e| io::Error::other(e.to_string()))?;
            if frame.event {
                // Preserve event names, ids, retry directives and comments around the data.
                for line in frame.raw.split(|b| matches!(b, b'\n' | b'\r')) {
                    let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
                    if !line.is_empty() && !line.starts_with(b"data:") && line != b"data" {
                        output.extend_from_slice(line);
                        output.push(b'\n');
                    }
                }
                output.extend_from_slice(b"data: ");
            }
            output.extend_from_slice(&json);
            if frame.event {
                output.extend_from_slice(b"\n\n");
            } else if frame.raw.ends_with(b"\n") || frame.raw.ends_with(b"\r") {
                output.push(b'\n');
            }
        }
        Ok(output.into())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Root,
    Choice,
    Message,
    Part,
    Tool,
    Input,
}

// Traverse protocol output containers only. Even a field called `text` or `arguments`
// inside echoed instructions, annotations, signatures or metadata must stay masked.
fn visit(
    value: &mut Value,
    path: &str,
    field: Field,
    f: &mut impl FnMut(&str, &mut String, bool) -> io::Result<()>,
) -> io::Result<()> {
    match value {
        Value::Array(values) => {
            for (i, value) in values.iter_mut().enumerate() {
                let index = value
                    .get("index")
                    .and_then(Value::as_u64)
                    .unwrap_or(i as u64);
                visit(value, &format!("{path}/{index}"), field, f)?;
            }
        }
        Value::Object(fields) => {
            let index = |key: &str| fields.get(key).and_then(Value::as_u64).unwrap_or(0);
            let channel = format!(
                "{path}:{}:{}:{}",
                index("index"),
                index("output_index"),
                index("content_index")
            );
            let kind = fields.get("type").and_then(Value::as_str).unwrap_or("");
            if field != Field::Input
                && matches!(kind, "error" | "response.failed" | "response.error")
            {
                return Ok(());
            }
            let args = kind == "response.function_call_arguments.delta";
            let text_delta = matches!(
                kind,
                "response.output_text.delta"
                    | "response.reasoning_text.delta"
                    | "response.reasoning_summary_text.delta"
                    | "response.refusal.delta"
            );
            let tool = matches!(kind, "tool_use" | "function_call" | "custom_tool_call");
            for (key, value) in fields.iter_mut() {
                let path = format!("{channel}/{}:{key}", key.len());
                if let Value::String(text) = value {
                    let eligible = match field {
                        Field::Input => true,
                        Field::Root => {
                            matches!(
                                key,
                                "output_text" | "response" | "text" | "refusal" | "arguments"
                            ) || key == "delta" && (args || text_delta)
                        }
                        Field::Choice => key == "text",
                        Field::Message | Field::Part => {
                            matches!(
                                key,
                                "content"
                                    | "text"
                                    | "reasoning_content"
                                    | "thinking"
                                    | "partial_json"
                                    | "refusal"
                            ) || (tool && matches!(key, "arguments" | "input"))
                        }
                        Field::Tool => key == "arguments",
                    };
                    if eligible {
                        f(
                            &path,
                            text,
                            field != Field::Input
                                && (matches!(key, "arguments" | "partial_json")
                                    || key == "delta" && args),
                        )?;
                    }
                } else {
                    let child = match (field, key) {
                        (Field::Input, _) => Field::Input,
                        (Field::Root, "choices") => Field::Choice,
                        (Field::Root, "response") => Field::Root,
                        (Field::Root, "candidates" | "output" | "message" | "item")
                        | (Field::Choice, "message" | "delta") => Field::Message,
                        (Field::Root, "content_block" | "delta" | "part")
                        | (
                            Field::Root | Field::Message | Field::Part,
                            "content" | "parts" | "summary",
                        ) => Field::Part,
                        (
                            Field::Message | Field::Part | Field::Tool,
                            "function" | "functionCall" | "function_call" | "tool_calls",
                        ) => Field::Tool,
                        (Field::Tool, "args" | "arguments") => Field::Input,
                        (Field::Part | Field::Message, "input" | "arguments") if tool => {
                            Field::Input
                        }
                        _ => continue,
                    };
                    visit(value, &path, child, f)?;
                }
            }
        }
        Value::String(text) if field == Field::Input => f(path, text, false)?,
        _ => (),
    }
    Ok(())
}
