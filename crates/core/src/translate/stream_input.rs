use super::search::{ResponseSearches, ServerCalls, citations::Citations};
use super::{Format, Part, array, field, read_reply_parts, read_turn, responses_finish, text};
use crate::json::unsigned;
use anyhow::{Context, Result, bail, ensure};
use nextjson::Value;
use std::collections::{BTreeMap, HashSet};

#[derive(Default)]
struct Function {
    id: String,
    name: String,
    arguments: String,
    input: Option<Value>,
}

impl Function {
    fn finish(self) -> Result<Part> {
        ensure!(
            !self.id.is_empty() && !self.name.is_empty(),
            "incomplete streamed function call"
        );
        let args = if self.arguments.is_empty() {
            self.input.context("missing function arguments")?
        } else {
            ensure!(
                self.input
                    .as_ref()
                    .is_none_or(|v| v.is_null() || v.as_object().is_some_and(|o| o.is_empty())),
                "conflicting function inputs"
            );
            super::function_arguments(&self.arguments)?
        };
        ensure!(args.is_object(), "expected function arguments object");
        Ok(Part::Call {
            id: self.id,
            name: self.name,
            args,
        })
    }
}

#[derive(Default)]
pub(super) struct Decoder {
    functions: BTreeMap<u64, Function>,
    server_tool: Option<(u64, Option<super::ServerInput>)>,
    server_calls: ServerCalls,
    searches: ResponseSearches,
    pub(super) citations: Citations,
    response_text: HashSet<(u64, u64)>,
    // Non-search outputs may begin with a delta or an item. Keep their
    // positions through the final snapshot to reject changes in either order.
    response_items: BTreeMap<u64, bool>,
    gemini_usage: crate::usage::Tokens,
    pub input: u64,
    pub output: u64,
    pub reason: Option<String>,
    pub done: bool,
}

fn index(v: &Value, key: &str) -> Result<u64> {
    unsigned(field(v, key)).context("missing stream index")
}

impl Decoder {
    pub(super) fn new(sources: bool) -> Self {
        Self {
            citations: Citations::new(sources),
            ..Self::default()
        }
    }

    fn usage(&mut self, v: &Value, input: &str, output: &str) {
        if let Some(n) = unsigned(field(v, input)) {
            self.input = n;
        }
        if let Some(n) = unsigned(field(v, output)) {
            self.output = n;
        }
    }

    pub fn read(&mut self, from: Format, data: &str) -> Result<Vec<Part>> {
        if from == Format::Chat && data == "[DONE]" {
            self.done = true;
            return Ok(vec![]);
        }
        let v: Value = nextjson::from_str(data).map_err(anyhow::Error::msg)?;
        self.frame(from, &v)
    }

    pub(super) fn frame(&mut self, from: Format, v: &Value) -> Result<Vec<Part>> {
        ensure!(v.get("error").is_none(), "upstream returned a stream error");
        match from {
            Format::Chat => self.chat(v),
            Format::Messages => self.messages(v),
            Format::Responses => self.responses(v),
            Format::Gemini => self.gemini(v),
        }
    }

    fn chat(&mut self, v: &Value) -> Result<Vec<Part>> {
        self.usage(field(v, "usage"), "prompt_tokens", "completion_tokens");
        // Some relays omit the empty choices array on a usage-only chunk.
        // end() still requires a finish reason on a real choice.
        if v.get("choices").is_none() && field(v, "usage").is_object() {
            return Ok(Vec::new());
        }
        let mut parts = vec![];
        for choice in array(v, "choices")? {
            ensure!(
                unsigned(field(choice, "index")).unwrap_or(0) == 0,
                "multiple stream choices"
            );
            let delta = field(choice, "delta");
            self.citations.openai(delta);
            ensure!(
                field(delta, "refusal").is_null(),
                "upstream refused the request"
            );
            if let Some(t) = field(delta, "content").as_str() {
                parts.push(Part::Text(t.into()));
            }
            if let Some(calls) = field(delta, "tool_calls").as_array() {
                for call in calls {
                    ensure!(
                        self.functions.len() < 1024
                            || self.functions.contains_key(&index(call, "index")?),
                        "too many pending functions"
                    );
                    let f = self.functions.entry(index(call, "index")?).or_default();
                    if let Some(s) = field(call, "id").as_str() {
                        f.id.push_str(s);
                    }
                    if let Some(s) = call.pointer("/function/name").and_then(Value::as_str) {
                        f.name.push_str(s);
                    }
                    if let Some(s) = call.pointer("/function/arguments").and_then(Value::as_str) {
                        f.arguments.push_str(s);
                    }
                }
            }
            if let Some(reason) = field(choice, "finish_reason").as_str() {
                self.reason = Some(reason.into());
                for f in std::mem::take(&mut self.functions).into_values() {
                    parts.push(f.finish()?);
                }
            }
        }
        Ok(parts)
    }

    fn messages(&mut self, v: &Value) -> Result<Vec<Part>> {
        let mut parts = vec![];
        match text(v, "type")? {
            "message_start" => self.usage(
                v.pointer("/message/usage").unwrap_or(&Value::Null),
                "input_tokens",
                "output_tokens",
            ),
            "content_block_start" => {
                let block = field(v, "content_block");
                ensure!(self.server_tool.is_none(), "overlapping server tool blocks");
                let pending = super::ServerInput::start(block);
                let server = pending.is_some() || self.server_calls.block(block)?;
                self.citations.message(block);
                if server {
                    let i = index(v, "index")?;
                    ensure!(!self.functions.contains_key(&i), "duplicate tool block");
                    self.server_tool = Some((i, pending));
                    return Ok(parts);
                }
                match text(block, "type")? {
                    "text" => parts.push(Part::Text(text(block, "text")?.into())),
                    "thinking" | "redacted_thinking" => (),
                    "tool_use" => {
                        let f = Function {
                            id: text(block, "id")?.into(),
                            name: text(block, "name")?.into(),
                            input: block.get("input").cloned(),
                            arguments: String::new(),
                        };
                        ensure!(
                            self.functions.len() < 1024
                                && self.functions.insert(index(v, "index")?, f).is_none(),
                            "duplicate function block"
                        );
                    }
                    other => bail!("unsupported streamed block {other}"),
                }
            }
            "content_block_delta" => {
                let delta = field(v, "delta");
                if let Some((i, pending)) = &mut self.server_tool {
                    ensure!(
                        index(v, "index")? == *i && text(delta, "type")? == "input_json_delta",
                        "invalid server tool delta"
                    );
                    if let Some(input) = pending {
                        input.push(delta)?;
                    }
                    return Ok(parts);
                }
                match text(delta, "type")? {
                    "text_delta" => parts.push(Part::Text(text(delta, "text")?.into())),
                    "citations_delta" => self.citations.anthropic(field(delta, "citation")),
                    "thinking_delta" | "signature_delta" => (),
                    "input_json_delta" => self
                        .functions
                        .get_mut(&index(v, "index")?)
                        .context("function delta without a start")?
                        .arguments
                        .push_str(text(delta, "partial_json")?),
                    other => bail!("unsupported streamed delta {other}"),
                }
            }
            "content_block_stop" => {
                let index = index(v, "index")?;
                if let Some((i, pending)) = self.server_tool.take() {
                    ensure!(index == i, "mismatched server tool block");
                    if let Some(input) = pending {
                        self.server_calls.start(&input.id, input.action())?;
                    }
                } else if let Some(f) = self.functions.remove(&index) {
                    parts.push(f.finish()?);
                }
            }
            "message_delta" => {
                self.usage(field(v, "usage"), "input_tokens", "output_tokens");
                self.reason = Some(text(field(v, "delta"), "stop_reason")?.into());
            }
            "message_stop" => self.done = true,
            "ping" => (),
            other => bail!("unsupported Messages event {other}"),
        }
        Ok(parts)
    }

    fn non_search(&mut self, i: u64) -> Result<&mut bool> {
        self.searches.check_other(i)?;
        ensure!(
            self.response_items.len() < crate::json::TREE_LIMIT
                || self.response_items.contains_key(&i),
            "too many response items"
        );
        Ok(self.response_items.entry(i).or_default())
    }

    fn search_index(&self, i: u64) -> Result<u64> {
        ensure!(
            !self.response_items.contains_key(&i),
            "search item changed type"
        );
        Ok(i)
    }

    fn completed_item(&mut self, i: u64, item: &Value, parts: &mut Vec<Part>) -> Result<()> {
        if field(item, "type").as_str() == Some("web_search_call") {
            return self.searches.completed(self.search_index(i)?, item);
        }
        let repeated = std::mem::replace(self.non_search(i)?, true);
        if self.citations.response_item(item) || repeated {
            return Ok(());
        }
        let turn = read_turn(Format::Responses, item)?;
        for (j, part) in turn.parts.into_iter().enumerate() {
            if !self.response_text.contains(&(i, j as u64)) {
                parts.push(part);
            }
        }
        Ok(())
    }

    fn responses(&mut self, v: &Value) -> Result<Vec<Part>> {
        let mut parts = vec![];
        let event = text(v, "type")?;
        match event {
            "response.output_text.delta" => {
                let i = index(v, "output_index")?;
                self.non_search(i)?;
                self.response_text.insert((i, index(v, "content_index")?));
                ensure!(
                    self.response_text.len() <= crate::json::TREE_LIMIT,
                    "too many response content blocks"
                );
                parts.push(Part::Text(text(v, "delta")?.into()));
            }
            "response.output_item.done" => {
                self.completed_item(index(v, "output_index")?, field(v, "item"), &mut parts)?
            }
            "response.output_text.annotation.added" => {
                if let Some(i) = v.get("output_index").and_then(unsigned) {
                    self.non_search(i)?;
                }
                self.citations.annotation(field(v, "annotation"))
            }
            "response.web_search_call.in_progress"
            | "response.web_search_call.searching"
            | "response.web_search_call.completed" => {
                let i = self.search_index(index(v, "output_index")?)?;
                self.searches.observe(
                    i,
                    v.get("item_id"),
                    event == "response.web_search_call.completed",
                )?;
            }
            "response.output_item.added" => {
                let item = field(v, "item");
                if field(item, "type").as_str() == Some("web_search_call") {
                    let i = self.search_index(index(v, "output_index")?)?;
                    self.searches.added(i, item)?;
                } else if let Some(i) = v.get("output_index").and_then(unsigned) {
                    self.non_search(i)?;
                }
            }
            "response.completed" | "response.incomplete" => {
                let reply = field(v, "response");
                for (i, item) in array(reply, "output")?.iter().enumerate() {
                    self.completed_item(i as u64, item, &mut parts)?;
                }
                self.searches.finish()?;
                self.usage(field(reply, "usage"), "input_tokens", "output_tokens");
                self.reason = Some(responses_finish(reply)?.into());
                self.done = true;
            }
            "response.created" | "response.in_progress" => (),
            "response.content_part.added"
            | "response.content_part.done"
            | "response.output_text.done"
            | "response.function_call_arguments.delta"
            | "response.function_call_arguments.done"
            | "response.reasoning_summary_part.added"
            | "response.reasoning_summary_part.done"
            | "response.reasoning_summary_text.delta"
            | "response.reasoning_summary_text.done"
            | "response.reasoning_text.delta"
            | "response.reasoning_text.done" => {
                if let Some(i) = v.get("output_index").and_then(unsigned) {
                    self.non_search(i)?;
                }
            }
            other => bail!("unsupported Responses event {other}"),
        }
        Ok(parts)
    }

    pub(super) fn gemini(&mut self, v: &Value) -> Result<Vec<Part>> {
        ensure!(
            v.is_object() && v.get("error").is_none(),
            "invalid Gemini frame"
        );
        let usage = v.get("usageMetadata");
        if let Some(usage) = usage {
            ensure!(usage.is_object(), "invalid Gemini usage");
            self.gemini_usage.read_gemini(usage);
            self.input = self.gemini_usage.input.unwrap_or_default();
            self.output = self.gemini_usage.output.unwrap_or_default();
        }
        let candidates = match v.get("candidates") {
            Some(c) => c
                .as_array()
                .context("invalid Gemini candidates")?
                .as_slice(),
            None => &[],
        };
        let mut parts = Vec::new();
        if let Some(block) = v.pointer("/promptFeedback/blockReason") {
            ensure!(
                block.as_str().is_some_and(|s| !s.is_empty())
                    && candidates.is_empty()
                    && self.reason.is_none(),
                "invalid Gemini block response"
            );
            self.reason = Some("SAFETY".into());
            self.done = true;
            return Ok(parts);
        }
        if let Some(candidate) = candidates.first() {
            ensure!(
                candidates.len() == 1
                    && candidate.is_object()
                    && candidate
                        .get("index")
                        .is_none_or(|i| unsigned(i) == Some(0)),
                "expected one Gemini candidate at index zero"
            );
            ensure!(self.reason.is_none(), "Gemini candidate after finish");
            self.citations.gemini(candidate);
            if let Some(reason) = candidate.get("finishReason") {
                let reason = match reason.as_str() {
                    Some(s @ ("STOP" | "MAX_TOKENS")) => s,
                    Some(
                        "SAFETY"
                        | "RECITATION"
                        | "BLOCKLIST"
                        | "PROHIBITED_CONTENT"
                        | "SPII"
                        | "IMAGE_SAFETY"
                        | "IMAGE_PROHIBITED_CONTENT"
                        | "IMAGE_RECITATION"
                        | "MODEL_ARMOR",
                    ) => "SAFETY",
                    _ => bail!("invalid Gemini finish reason"),
                };
                self.reason = Some(reason.into());
            }
            if let Some(content) = candidate.get("content") {
                ensure!(
                    content.is_object()
                        && content
                            .get("role")
                            .is_none_or(|r| r.as_str() == Some("model")),
                    "invalid Gemini content"
                );
                if let Some(blocks) = content.get("parts") {
                    ensure!(blocks.is_array(), "invalid Gemini parts");
                    parts = read_reply_parts(Format::Gemini, blocks)?;
                    parts.retain(|part| !matches!(part,Part::Text(s) if s.is_empty()));
                } else {
                    ensure!(self.reason.is_some(), "missing Gemini parts");
                }
            } else {
                ensure!(self.reason.is_some(), "empty Gemini candidate");
            }
        } else {
            ensure!(
                usage.is_some() || field(v, "promptFeedback").is_object(),
                "empty Gemini frame"
            );
        }
        // Some relays place the final counters in a separate event. A finish
        // with its own output count is complete even if HTTP stays open.
        self.done = self.reason.is_some()
            && v.pointer("/usageMetadata/candidatesTokenCount")
                .and_then(unsigned)
                .is_some();
        Ok(parts)
    }

    pub fn end(&self, from: Format) -> Result<&str> {
        self.server_calls.finish()?;
        ensure!(
            self.functions.is_empty()
                && self.server_tool.is_none()
                && (self.done || matches!(from, Format::Gemini | Format::Chat)),
            "upstream stream interrupted"
        );
        self.reason
            .as_deref()
            .context("stream has no finish reason")
    }
}
