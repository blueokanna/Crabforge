//! Private continuation data belongs only to the model that requested the
//! search. Insert it after routing, masking and protocol translation, so a
//! classifier, search service or client never receives a reasoning block.
use super::*;
mod responses;

#[derive(Default)]
pub(crate) struct Replay(Vec<(String, Round)>);

pub(super) struct Round {
    pub wire: Format,
    reasoning: String,
    blocks: Vec<Value>,
    thinking: Option<(u64, String, String)>,
    calls: usize,
    signatures: Vec<(usize, String)>,
    responses: responses::Calls,
    pending: usize,
    block_index: Option<u64>,
    last_block: Option<u64>,
    stopped: bool,
}

fn spend(budget: &mut usize, amount: usize) -> Result<()> {
    *budget = budget
        .checked_sub(amount)
        .context("Model reply exceeds 2 MiB")?;
    Ok(())
}

impl Round {
    pub fn new(wire: Format) -> Self {
        Self {
            wire,
            reasoning: String::new(),
            blocks: Vec::new(),
            thinking: None,
            calls: 0,
            signatures: Vec::new(),
            responses: responses::Calls::default(),
            pending: REPLY_LIMIT,
            block_index: None,
            last_block: None,
            stopped: false,
        }
    }

    fn chat(&mut self, message: &Value, budget: &mut usize) -> Result<()> {
        ensure!(
            message
                .get("role")
                .is_none_or(|v| v.as_str() == Some("assistant")),
            "Invalid assistant role"
        );
        if let Some(calls) = message.get("tool_calls").filter(|v| !v.is_null()) {
            for call in calls.as_array().context("Invalid tool calls")? {
                ensure!(
                    call.get("type")
                        .is_none_or(|v| v.as_str() == Some("function")),
                    "Invalid Chat tool type"
                );
                let function = field(call, "function");
                for value in [
                    call.get("id"),
                    function.get("name"),
                    function.get("arguments"),
                ]
                .into_iter()
                .flatten()
                .filter(|v| !v.is_null())
                {
                    spend(
                        &mut self.pending,
                        value.as_str().context("Invalid function delta")?.len(),
                    )?;
                }
            }
        }
        if let Some(s) = field(message, "reasoning_content").as_str() {
            spend(budget, s.len())?;
            self.reasoning.push_str(s);
        }
        Ok(())
    }

    fn gemini(&mut self, value: &Value, budget: &mut usize) -> Result<()> {
        if let Some(parts) = value
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
        {
            for part in parts {
                if field(part, "thought").as_bool() == Some(true)
                    || part.get("functionCall").is_none()
                {
                    continue;
                }
                let call = field(part, "functionCall");
                keys(call, &["id", "name", "args"])?;
                if let Some(signature) = part.get("thoughtSignature") {
                    let signature = signature.as_str().context("Invalid thought signature")?;
                    spend(budget, signature.len() + size_of::<(usize, String)>())?;
                    self.signatures.push((self.calls, signature.to_owned()));
                }
                self.calls += 1;
            }
        }
        Ok(())
    }

    fn block(&mut self, block: &Value, budget: &mut usize) -> Result<()> {
        ensure!(self.blocks.len() < 128, "Too many reasoning blocks");
        spend(
            budget,
            crate::json::encoded_len(block).map_err(anyhow::Error::msg)?,
        )?;
        self.blocks.push(block.clone());
        Ok(())
    }

    fn response(&mut self, reply: &Value, budget: &mut usize) -> Result<()> {
        let output = array(reply, "output")?;
        self.responses.finish(output)?;
        for item in output {
            if field(item, "type").as_str() == Some("reasoning")
                && item.get("encrypted_content").is_some_and(Value::is_string)
            {
                self.block(item, budget)?;
            }
        }
        Ok(())
    }

    pub fn whole(&mut self, value: &Value, budget: &mut usize) -> Result<()> {
        match self.wire {
            Format::Chat => self.chat(
                value
                    .pointer("/choices/0/message")
                    .context("Missing message")?,
                budget,
            ),
            Format::Gemini => self.gemini(value, budget),
            Format::Responses => self.response(value, budget),
            Format::Messages => {
                for block in array(value, "content")? {
                    if matches!(
                        field(block, "type").as_str(),
                        Some("thinking" | "redacted_thinking")
                    ) {
                        self.block(block, budget)?;
                    }
                }
                Ok(())
            }
        }
    }

    pub fn frame(&mut self, frame: &Value, budget: &mut usize) -> Result<()> {
        match self.wire {
            Format::Chat => {
                if let Some(choices) = frame.get("choices").and_then(Value::as_array) {
                    ensure!(choices.len() <= 1, "Ambiguous model choices");
                    if let Some(choice) = choices.first() {
                        ensure!(!self.stopped, "Chat delta after completion");
                        self.chat(field(choice, "delta"), budget)?;
                        self.stopped = !field(choice, "finish_reason").is_null();
                    }
                }
            }
            Format::Gemini => self.gemini(frame, budget)?,
            Format::Responses => match text(frame, "type")? {
                "response.completed" | "response.incomplete" => {
                    let reply = field(frame, "response");
                    ensure!(
                        field(reply, "error").is_null()
                            && text(frame, "type")?.strip_prefix("response.")
                                == Some(text(reply, "status")?),
                        "Conflicting completion status"
                    );
                    self.response(reply, budget)?;
                }
                event => self.responses.frame(event, frame)?,
            },
            Format::Messages => self.message_event(frame, budget)?,
        }
        Ok(())
    }

    fn message_event(&mut self, frame: &Value, budget: &mut usize) -> Result<()> {
        let event = text(frame, "type")?;
        ensure!(
            !self.stopped || matches!(event, "message_stop" | "ping"),
            "Content after stop"
        );
        match event {
            "content_block_start" => {
                let index = position(frame, "index")?;
                ensure!(
                    self.block_index.is_none() && self.last_block.is_none_or(|last| index > last),
                    "Overlapping or repeated content block"
                );
                self.block_index = Some(index);
                let block = field(frame, "content_block");
                match text(block, "type")? {
                    "thinking" => {
                        let thought = field(block, "thinking").as_str().unwrap_or_default();
                        let signature = field(block, "signature").as_str().unwrap_or_default();
                        spend(budget, thought.len() + signature.len())?;
                        self.thinking = Some((index, thought.to_owned(), signature.to_owned()));
                    }
                    "redacted_thinking" => self.block(block, budget)?,
                    "tool_use" => spend(
                        &mut self.pending,
                        crate::json::encoded_len(block).map_err(anyhow::Error::msg)?,
                    )?,
                    _ => (),
                }
            }
            "content_block_delta" => {
                ensure!(
                    self.block_index == Some(position(frame, "index")?),
                    "Mismatched content block delta"
                );
                let delta = field(frame, "delta");
                let Some((_, thought, signature)) = self.thinking.as_mut() else {
                    match text(delta, "type")? {
                        "input_json_delta" => {
                            spend(&mut self.pending, text(delta, "partial_json")?.len())?
                        }
                        "thinking_delta" | "signature_delta" => bail!("Unexpected thinking delta"),
                        _ => (),
                    }
                    return Ok(());
                };
                let (out, value) = match text(delta, "type")? {
                    "thinking_delta" => (thought, text(delta, "thinking")?),
                    "signature_delta" => (signature, text(delta, "signature")?),
                    _ => bail!("Invalid thinking delta"),
                };
                spend(budget, value.len())?;
                out.push_str(value);
            }
            "content_block_stop" => {
                self.last_block = self.block_index.take();
                ensure!(
                    self.last_block == Some(position(frame, "index")?),
                    "Mismatched content block stop"
                );
                if let Some((index, thought, signature)) = self.thinking.take() {
                    ensure!(
                        index == position(frame, "index")? && self.blocks.len() < 128,
                        "Invalid thinking block"
                    );
                    self.blocks
                        .push(json!({"type":"thinking","thinking":thought,"signature":signature}));
                }
            }
            "message_delta" => {
                ensure!(self.block_index.is_none(), "Incomplete content block");
                self.stopped = true;
            }
            _ => (),
        }
        Ok(())
    }
}

fn position(value: &Value, key: &str) -> Result<u64> {
    crate::json::unsigned(field(value, key)).context("Missing stream index")
}

impl Replay {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn push(&mut self, round: Round, parts: &[Part]) -> Result<()> {
        if !round.blocks.is_empty() || !round.reasoning.is_empty() || !round.signatures.is_empty() {
            let id = parts
                .iter()
                .find_map(|p| match p {
                    Part::Call { id, .. } => Some(id),
                    _ => None,
                })
                .context("Missing search call")?;
            self.0.push((id.clone(), round));
        }
        Ok(())
    }

    pub(crate) fn apply(
        &self,
        format: Format,
        bytes: &mut Vec<u8>,
        model: Option<&str>,
    ) -> Result<()> {
        if self.is_empty() {
            return Ok(());
        }
        let mut value = crate::json::unique_object(bytes).context("Invalid continuation")?;
        let fields = value.as_object_mut().unwrap();
        if let Some(model) = model {
            fields.insert("model".into(), model.into());
        }
        let key = match format {
            Format::Chat | Format::Messages => "messages",
            Format::Gemini => "contents",
            Format::Responses => "input",
        };
        let history = fields
            .get_mut(key)
            .and_then(Value::as_array_mut)
            .context("Missing history")?;
        for (id, round) in &self.0 {
            ensure!(format == round.wire, "Continuation protocol changed");
            // Always match from the tail. A client may have supplied an older
            // message with the same ID in its original conversation.
            let i = history
                .iter()
                .rposition(|m| match format {
                    Format::Chat => {
                        m.pointer("/tool_calls/0/id").and_then(Value::as_str) == Some(id)
                    }
                    Format::Responses => {
                        field(m, "type").as_str() == Some("function_call")
                            && field(m, "call_id").as_str() == Some(id)
                    }
                    Format::Messages => field(m, "content").as_array().is_some_and(|parts| {
                        parts
                            .iter()
                            .any(|part| field(part, "id").as_str() == Some(id))
                    }),
                    Format::Gemini => field(m, "parts").as_array().is_some_and(|parts| {
                        parts.iter().any(|part| {
                            part.pointer("/functionCall/id").and_then(Value::as_str) == Some(id)
                        })
                    }),
                })
                .context("Missing native function call")?;
            match format {
                Format::Chat => {
                    history[i]
                        .as_object_mut()
                        .unwrap()
                        .insert("reasoning_content".into(), round.reasoning.clone().into());
                }
                Format::Responses => {
                    history.splice(i..i, round.blocks.iter().cloned());
                }
                Format::Messages => {
                    let parts = history[i]
                        .as_object_mut()
                        .unwrap()
                        .get_mut("content")
                        .unwrap()
                        .as_array_mut()
                        .unwrap();
                    parts.splice(..0, round.blocks.iter().cloned());
                }
                Format::Gemini => {
                    let parts = history[i]
                        .as_object_mut()
                        .unwrap()
                        .get_mut("parts")
                        .unwrap()
                        .as_array_mut()
                        .unwrap();
                    let mut calls = parts
                        .iter_mut()
                        .filter(|p| p.get("functionCall").is_some())
                        .collect::<Vec<_>>();
                    ensure!(calls.len() == round.calls, "Gemini call count changed");
                    for (index, signature) in &round.signatures {
                        calls[*index]
                            .as_object_mut()
                            .unwrap()
                            .insert("thoughtSignature".into(), signature.clone().into());
                    }
                }
            }
        }
        *bytes = nextjson::to_vec(&value).map_err(anyhow::Error::msg)?;
        ensure!(
            bytes.len() <= crate::gateway::BODY_LIMIT,
            "Continuation too large"
        );
        Ok(())
    }
}
