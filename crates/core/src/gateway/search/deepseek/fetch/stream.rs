//! Forward visible blocks immediately. Retain one bounded round for replay
//! if the model requests a page, hiding only the gateway's function calls.
use super::*;
use futures_util::{Stream, StreamExt};

struct Block {
    index: u64,
    value: Value,
    args: String,
    hidden: bool,
}

fn index(v: &Value) -> Result<u64> {
    v.get("index")
        .and_then(crate::json::unsigned)
        .context("Missing Messages block index")
}

impl Block {
    fn start(v: &Value) -> Result<Self> {
        let index = index(v)?;
        let value = v
            .get("content_block")
            .filter(|b| b.is_object())
            .context("Missing Messages block")?
            .clone();
        Ok(Self {
            index,
            hidden: managed(&value),
            value,
            args: String::new(),
        })
    }

    fn delta(&mut self, event: &Value) -> Result<()> {
        ensure!(self.index == index(event)?, "Mismatched Messages delta");
        let delta = event.get("delta").context("Missing Messages delta")?;
        let ty = kind(&self.value);
        let field = match (ty, kind(delta)) {
            ("text", "text_delta") => "text",
            ("thinking", "thinking_delta") => "thinking",
            ("thinking", "signature_delta") => "signature",
            ("tool_use" | "server_tool_use", "input_json_delta") => {
                self.args.push_str(
                    delta
                        .get("partial_json")
                        .and_then(Value::as_str)
                        .context("Invalid tool delta")?,
                );
                let limit = if self.hidden { 64 * 1024 } else { MAX_REPLY };
                ensure!(self.args.len() <= limit, "Tool arguments too large");
                return Ok(());
            }
            ("text", "citations_delta") => {
                let citation = delta
                    .get("citation")
                    .filter(|c| c.is_object())
                    .context("Invalid citation")?;
                let map = self.value.as_object_mut().context("Invalid text block")?;
                if !map.contains_key("citations") {
                    map.insert("citations".into(), json!([]));
                }
                map.get_mut("citations")
                    .and_then(Value::as_array_mut)
                    .context("Invalid citations")?
                    .push(citation.clone());
                return Ok(());
            }
            _ => bail!("Unsupported Messages delta"),
        };
        let text = delta
            .get(field)
            .and_then(Value::as_str)
            .context("Invalid Messages text")?;
        let map = self
            .value
            .as_object_mut()
            .context("Invalid Messages block")?;
        match map.get_mut(field) {
            Some(Value::String(s)) => s.push_str(text),
            None => {
                map.insert(field.into(), text.into());
            }
            _ => bail!("Invalid Messages text"),
        }
        Ok(())
    }

    fn finish(mut self, event: &Value) -> Result<Value> {
        ensure!(self.index == index(event)?, "Mismatched Messages stop");
        if !self.args.is_empty() {
            ensure!(
                self.value
                    .get("input")
                    .is_none_or(|v| v.is_null() || v.as_object().is_some_and(|o| o.is_empty())),
                "Conflicting Messages tool arguments"
            );
            let input = crate::json::bounded_value(self.args.as_bytes())
                .filter(Value::is_object)
                .context("Invalid tool arguments")?;
            self.value
                .as_object_mut()
                .context("Invalid tool block")?
                .insert("input".into(), input);
        }
        Ok(self.value)
    }
}

#[derive(Default)]
struct Message {
    started: bool,
    current: Option<Block>,
    blocks: Vec<Value>,
    terminal: Option<Value>,
}

impl Message {
    fn event(&mut self, v: Value, first: bool, visible: &mut u64) -> Result<Option<Bytes>> {
        let ty = kind(&v);
        ensure!(
            self.started || matches!(ty, "ping" | "message_start"),
            "Missing Messages start"
        );
        let index = match ty {
            "ping" => None,
            "message_start" => {
                ensure!(
                    !self.started
                        && v.get("message").is_some_and(Value::is_object)
                        && v.pointer("/message/content")
                            .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty)),
                    "Invalid Messages start"
                );
                self.started = true;
                if !first {
                    return Ok(None);
                }
                None
            }
            "content_block_start" => {
                ensure!(
                    self.current.is_none() && self.terminal.is_none() && self.blocks.len() < 1024,
                    "Invalid Messages block sequence"
                );
                let block = Block::start(&v)?;
                ensure!(
                    block.index == self.blocks.len() as u64,
                    "Unexpected Messages block index"
                );
                let hidden = block.hidden;
                self.current = Some(block);
                if hidden {
                    return Ok(None);
                }
                Some(*visible)
            }
            "content_block_delta" => {
                let block = self.current.as_mut().context("Unmatched Messages delta")?;
                block.delta(&v)?;
                if block.hidden {
                    return Ok(None);
                }
                Some(*visible)
            }
            "content_block_stop" => {
                let block = self.current.take().context("Unmatched Messages stop")?;
                let hidden = block.hidden;
                self.blocks.push(block.finish(&v)?);
                if hidden {
                    return Ok(None);
                }
                *visible += 1;
                Some(*visible - 1)
            }
            "message_delta" => {
                ensure!(
                    self.current.is_none() && self.terminal.is_none(),
                    "Invalid Messages finish"
                );
                self.terminal = Some(v);
                return Ok(None);
            }
            _ => bail!("Unexpected DeepSeek stream event"),
        };
        encode(v, index).map(Some)
    }

    fn finish(self) -> Result<(Vec<Value>, Value)> {
        ensure!(
            self.started && self.current.is_none(),
            "Interrupted DeepSeek stream"
        );
        let end = self.terminal.context("Missing Messages finish")?;
        Ok((self.blocks, end))
    }
}

fn encode(mut v: Value, index: Option<u64>) -> Result<Bytes> {
    if let Some(i) = index {
        v.as_object_mut()
            .context("Invalid Messages event")?
            .insert("index".into(), i.into());
    }
    Ok(Bytes::from(format!("event: {}\ndata: {v}\n\n", kind(&v))))
}

impl Turn {
    pub(super) fn stream(self, response: Response) -> Response {
        Response::from_wire(
            courierust::courierust_http::Response::ok()
                .header("content-type", "text/event-stream")
                .with_body(Body::from_stream(self.events(response))),
        )
    }

    fn events(mut self, mut response: Response) -> impl Stream<Item = Result<Bytes>> {
        async_stream::try_stream! {
            let mut visible = 0;
            let mut remaining = 16 * 1024 * 1024usize;
            let end = loop {
                if !sse::is_event_stream(&response.headers) {
                    Err(anyhow::anyhow!("Expected a Messages stream"))?;
                }
                let mut message = Message::default();
                {
                    // End this round at its protocol terminator. Drop the old
                    // socket and settle its meter before awaiting a page.
                    let mut meter = self.meter();
                    let frames = sse::data_with_limit(response.into_wire().body.into_data_stream(), &mut remaining);
                    futures_util::pin_mut!(frames);
                    loop {
                        let data = frames.next().await.context("Interrupted DeepSeek stream")??;
                        let v = crate::json::bounded_value(data.as_bytes()).context("Invalid Messages event")?;
                        meter.read(&v);
                        if kind(&v) == "message_stop" { break; }
                        if let Some(bytes) = message.event(v, self.rounds == 0, &mut visible)? {
                            yield bytes;
                        }
                    }
                }
                let (blocks, mut end) = message.finish()?;
                let reason = end.pointer("/delta/stop_reason").and_then(Value::as_str).context("Missing stop reason")?;
                if let Some(next) = self.follow(&blocks, reason).await? {
                    response = next;
                    continue;
                }
                if self.rounds > 0
                    && let Some(usage) = end.as_object_mut().and_then(|o|o.get_mut("usage")).and_then(Value::as_object_mut)
                    && let Some(output) = self.usage.output() {
                    usage.insert("output_tokens".into(), output.into());
                }
                break end;
            };
            drop(self);
            yield encode(end, None)?;
            yield Bytes::from_static(b"event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n");
        }
    }
}
