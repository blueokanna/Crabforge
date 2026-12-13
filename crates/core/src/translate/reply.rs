use super::*;
use super::{sse, stream_input::Decoder, stream_output::Encoder};
use crate::exchange::{Body, IntoResponse, Response};
use courierust::courierust_http::StatusCode;
use futures_util::StreamExt;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::OwnedSemaphorePermit;

const REPLY_LIMIT: usize = 2 * 1024 * 1024;

pub(crate) mod hosted;

struct Reply {
    parts: Vec<Part>,
    search: Option<Value>,
    limited: bool,
    filtered: bool,
    input: u64,
    output: u64,
    id: String,
    created: u64,
}

impl Reply {
    fn read(format: Format, v: &Value, sources: bool) -> Result<Self> {
        let mut citations = search::citations::Citations::new(sources);
        let (parts, end, input, output) = match format {
            Format::Chat => {
                let c = array(v, "choices")?
                    .first()
                    .context("empty upstream choices")?;
                let m = field(c, "message");
                let refusal = field(m, "refusal");
                ensure!(refusal.is_null(), "upstream refused the request: {refusal}");
                citations.openai(m);
                (
                    read_turn(format, m)?.parts,
                    text(c, "finish_reason")?,
                    v.pointer("/usage/prompt_tokens"),
                    v.pointer("/usage/completion_tokens"),
                )
            }
            Format::Messages => {
                let mut calls = search::ServerCalls::default();
                for block in array(v, "content")? {
                    calls.block(block)?;
                    citations.message(block);
                }
                calls.finish()?;
                (
                    read_reply_parts(format, field(v, "content"))?,
                    text(v, "stop_reason")?,
                    v.pointer("/usage/input_tokens"),
                    v.pointer("/usage/output_tokens"),
                )
            }
            Format::Gemini => {
                let mut decoder = Decoder::new(sources);
                let parts = decoder.gemini(v)?;
                return Self::complete(
                    parts,
                    decoder.end(format)?,
                    decoder.input,
                    decoder.output,
                    &decoder.citations,
                );
            }
            Format::Responses => {
                let mut parts = vec![];
                let mut searches = ResponseSearches::default();
                for (index, item) in array(v, "output")?.iter().enumerate() {
                    if field(item, "type").as_str() == Some("web_search_call") {
                        searches.completed(index as u64, item)?;
                        continue;
                    }
                    if citations.response_item(item) {
                        continue;
                    }
                    parts.extend(read_turn(format, item)?.parts);
                }
                (
                    parts,
                    responses_finish(v)?,
                    v.pointer("/usage/input_tokens"),
                    v.pointer("/usage/output_tokens"),
                )
            }
        };
        Self::complete(
            parts,
            end,
            input.and_then(crate::json::unsigned).unwrap_or(0),
            output.and_then(crate::json::unsigned).unwrap_or(0),
            &citations,
        )
    }

    fn complete(
        mut parts: Vec<Part>,
        end: &str,
        input: u64,
        output: u64,
        citations: &search::citations::Citations,
    ) -> Result<Self> {
        let limited = matches!(
            end,
            "length" | "max_tokens" | "MAX_TOKENS" | "max_output_tokens"
        );
        let filtered = matches!(end, "content_filter" | "SAFETY" | "refusal");
        ensure!(
            limited
                || filtered
                || matches!(
                    end,
                    "stop" | "end_turn" | "STOP" | "tool_calls" | "tool_use" | "stop_sequence"
                ),
            "unsupported upstream finish reason {end}"
        );
        ensure!(
            parts.iter().any(visible) || limited || filtered,
            "upstream returned an empty reply"
        );
        ensure!(
            parts.iter().all(|p| !matches!(p, Part::Result { .. })),
            "unexpected tool result in reply"
        );
        if let Some(notes) = citations.endnotes(end)
            && matches!(parts.last(),Some(Part::Text(last)) if !last.is_empty())
        {
            let mut remaining = REPLY_LIMIT - notes.len();
            for part in &parts {
                charge(&mut remaining, part)?;
            }
            if let Some(Part::Text(last)) = parts.last_mut() {
                last.push_str(&notes);
            }
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
        let id = format!("cf_{}", now.as_nanos());
        Ok(Self {
            parts,
            search: citations.search_item(end, &id),
            limited,
            filtered,
            input,
            output,
            id,
            created: now.as_secs(),
        })
    }

    // The upstream may send deltas even when the caller expects one JSON
    // response. Merge adjacent text as it arrives and keep tool boundaries.
    async fn collect(upstream: Response, from: Format, sources: bool) -> Result<Self> {
        let frames = sse::data(upstream.into_wire().body.into_data_stream());
        futures_util::pin_mut!(frames);
        let mut decoder = Decoder::new(sources);
        let mut parts = Vec::new();
        let mut budget = REPLY_LIMIT;
        while let Some(frame) = frames.next().await {
            let data = frame?;
            for part in decoder.read(from, &data)? {
                charge(&mut budget, &part)?;
                if let (Some(Part::Text(previous)), Part::Text(delta)) = (parts.last_mut(), &part) {
                    previous.push_str(delta);
                } else {
                    parts.push(part);
                }
            }
            if decoder.done {
                break;
            }
        }
        Self::complete(
            parts,
            decoder.end(from)?,
            decoder.input,
            decoder.output,
            &decoder.citations,
        )
    }

    fn encode(self, format: Format, model: &str, namespaces: &Namespaces) -> Result<Value> {
        let calls = self.parts.iter().any(|p| matches!(p, Part::Call { .. }));
        let mut items = write_turns(
            format,
            &[Turn {
                role: "assistant".into(),
                parts: self.parts,
            }],
        )?;
        let i = self.input;
        let o = self.output;
        let id = self.id;
        let total = i.saturating_add(o);
        Ok(match format {
            Format::Chat => {
                json!({"id":format!("chatcmpl-{id}"),"object":"chat.completion","created":self.created,"model":model,"choices":[{"index":0,"message":items.pop().unwrap_or_else(||json!({"role":"assistant","content":""})),"finish_reason":if self.limited{"length"}else if self.filtered{"content_filter"}else if calls{"tool_calls"}else{"stop"}}],"usage":{"prompt_tokens":i,"completion_tokens":o,"total_tokens":total}})
            }
            Format::Messages => {
                json!({"id":format!("msg_{id}"),"type":"message","role":"assistant","content":items.first().and_then(|m|m.get("content")).cloned().unwrap_or_else(||json!([])),"model":model,"stop_reason":if self.limited{"max_tokens"}else if self.filtered{"refusal"}else if calls{"tool_use"}else{"end_turn"},"stop_sequence":null,"usage":{"input_tokens":i,"output_tokens":o}})
            }
            Format::Gemini => {
                json!({"responseId":id,"modelVersion":model,"candidates":[{"index":0,"content":items.pop().unwrap_or_else(||json!({"role":"model","parts":[]})),"finishReason":if self.limited{"MAX_TOKENS"}else if self.filtered{"SAFETY"}else{"STOP"}}],"usageMetadata":{"promptTokenCount":i,"candidatesTokenCount":o,"totalTokenCount":total}})
            }
            Format::Responses => {
                let interrupted = self.limited || self.filtered;
                let state = if interrupted {
                    "incomplete"
                } else {
                    "completed"
                };
                for (n, item) in items.iter_mut().enumerate() {
                    let prefix = if text(item, "type")? == "message" {
                        "msg"
                    } else {
                        namespaces.restore(item);
                        "fc"
                    };
                    let item = item.as_object_mut().context("expected output item")?;
                    item.insert("id".into(), format!("{prefix}_{id}_{n}").into());
                    item.insert("status".into(), state.into());
                    if let Some(content) = item.get_mut("content").and_then(Value::as_array_mut) {
                        for p in content {
                            p.as_object_mut()
                                .context("expected output part")?
                                .insert("annotations".into(), json!([]));
                        }
                    }
                }
                items.extend(self.search);
                json!({"id":format!("resp_{id}"),"object":"response","created_at":self.created,"model":model,"status":state,"error":null,"incomplete_details":if interrupted{json!({"reason":if self.limited{"max_output_tokens"}else{"content_filter"}})}else{Value::Null},"output":items,"usage":{"input_tokens":i,"output_tokens":o,"total_tokens":total}})
            }
        })
    }
}

fn visible(part: &Part) -> bool {
    !matches!(part, Part::Text(text) if text.is_empty())
}

fn charge(budget: &mut usize, part: &Part) -> Result<()> {
    let cost = match part {
        Part::Text(text) => text.len(),
        Part::Call { id, name, args } => {
            id.len()
                + name.len()
                + crate::json::encoded_len(args).map_err(anyhow::Error::msg)?
                + size_of::<Part>()
        }
        _ => bail!("unexpected content in upstream reply"),
    };
    *budget = budget
        .checked_sub(cost)
        .context("translated reply exceeds 2 MiB")?;
    Ok(())
}

fn live(
    upstream: Response,
    from: Format,
    mut encoder: Encoder,
    sources: bool,
    permit: std::sync::Arc<OwnedSemaphorePermit>,
) -> impl futures_util::Stream<Item = Result<String>> {
    async_stream::try_stream! {
        let _permit = permit;
        let frames = sse::data(upstream.into_wire().body.into_data_stream());
        futures_util::pin_mut!(frames);
        let mut decoder = Decoder::new(sources);
        let mut started = false;
        let mut text = false;
        while let Some(frame) = frames.next().await {
            let data = frame?;
            let parts = decoder.read(from,&data)?;
            // Metadata, hidden reasoning and server tool events alone must
            // not commit a translated stream before a usable reply arrives.
            for part in parts.into_iter().filter(visible) {
                if !started { encoder.start(decoder.input); started = true; }
                text = matches!(part, Part::Text(_));
                encoder.part(part)?;
            }
            let out = encoder.drain();
            if !out.is_empty() { yield out; }
            if decoder.done { break; }
        }
        let end=decoder.end(from)?;
        if !started {
            if !matches!(end,"length"|"max_tokens"|"MAX_TOKENS"|"max_output_tokens"|"content_filter"|"SAFETY"|"refusal") {
                Err(anyhow::anyhow!("upstream returned an empty reply"))?;
            }
            encoder.start(decoder.input);
        }
        if text && let Some(notes)=decoder.citations.endnotes(end) {encoder.part(Part::Text(notes))?;}
        let item=decoder.citations.search_item(end,encoder.id());
        encoder.finish(end,decoder.input,decoder.output,item)?;
        yield encoder.drain();
    }
}

pub async fn convert_reply(
    upstream: Response,
    from: Format,
    to: Format,
    model: &str,
    options: ReplyOptions,
    permit: std::sync::Arc<OwnedSemaphorePermit>,
) -> Result<Response> {
    const SSE_HEADERS: [(&str, &str); 1] = [("content-type", "text/event-stream")];
    let ReplyOptions {
        stream,
        sources,
        namespaces,
    } = options;
    if sse::is_event_stream(&upstream.headers) {
        if !stream {
            let reply = Reply::collect(upstream, from, sources).await?;
            return Ok(crate::gateway::json_response(
                StatusCode::OK,
                &reply.encode(to, model, &namespaces)?,
            ));
        }
        let mut frames = Box::pin(live(
            upstream,
            from,
            Encoder::new(to, model, namespaces)?,
            sources,
            permit,
        ));
        let first = frames
            .next()
            .await
            .context("empty upstream event stream")??;
        let body = futures_util::stream::once(async move { Ok(first) }).chain(frames);
        return Ok((SSE_HEADERS, Body::from_stream(body)).into_response());
    }
    let mut bytes = vec![];
    let mut chunks = upstream.into_wire().body.into_data_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk?;
        ensure!(
            bytes.len() + chunk.len() <= REPLY_LIMIT,
            "translated reply exceeds 2 MiB"
        );
        bytes.extend_from_slice(&chunk);
    }
    let reply = Reply::read(
        from,
        &nextjson::from_slice(&bytes).map_err(anyhow::Error::msg)?,
        sources,
    )?;
    if !stream {
        return Ok(crate::gateway::json_response(
            StatusCode::OK,
            &reply.encode(to, model, &namespaces)?,
        ));
    }
    let mut encoder = Encoder::new(to, model, namespaces)?;
    encoder.start(reply.input);
    for part in reply.parts {
        encoder.part(part)?;
    }
    let reason = if reply.limited {
        "length"
    } else if reply.filtered {
        "content_filter"
    } else {
        "stop"
    };
    encoder.finish(reason, reply.input, reply.output, reply.search)?;
    Ok((SSE_HEADERS, encoder.drain()).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn buffered_streams_require_a_complete_turn_and_keep_tool_boundaries() -> Result<()> {
        let input =
            |data: &str| ([("content-type", "text/event-stream")], data.to_owned()).into_response();
        let start = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"one\"}]}}]}\n\n";
        for tail in [
            "",
            "data: {\"error\":{}}\n\n",
            "data: {\"candidates\":[{\"finishReason\":\"STOP\"}]}\n",
        ] {
            assert!(
                Reply::collect(input(&format!("{start}{tail}")), Format::Gemini, false)
                    .await
                    .is_err()
            );
        }
        let end = json!({"candidates":[{"content":{"parts":[{"functionCall":{"name":"lookup","args":{"x":42}},"thoughtSignature":"hidden"},{"text":"two"}]},"finishReason":"STOP"}]});
        let reply = Reply::collect(
            input(&format!("{start}data: {end}\n\n")),
            Format::Gemini,
            false,
        )
        .await?
        .encode(Format::Messages, "listed", &Namespaces::default())?;
        assert_eq!(reply["stop_reason"], json!("tool_use"));
        assert_eq!(reply["content"][0]["text"], json!("one"));
        assert_eq!(reply["content"][1]["input"]["x"], json!(42));
        assert_eq!(reply["content"][2]["text"], json!("two"));
        assert!(!reply.to_string().contains("hidden"));
        Ok(())
    }

    #[tokio::test]
    async fn gemini_validates_candidates_and_counts_wire_bytes_before_yielding() {
        let input = |wire: String| ([("content-type", "text/event-stream")], wire).into_response();
        let first =
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"answer\"}]}}]}\n\n";
        let end = "data: {\"candidates\":[{\"finishReason\":\"STOP\"}]}\n\n";
        for malformed in [
            json!({"candidates":{}}),
            json!({"candidates":[null]}),
            json!({"candidates":[{"finishReason":true}]}),
            json!({"candidates":[{"content":{"parts":"bad"}}]}),
            json!({"candidates":[{"content":{"parts":[{"text":"hidden","thought":1}]}}]}),
            json!({"candidates":[{"content":{"parts":[{"functionCall":{"name":"x","args":[]}}]}}]}),
            json!({"candidates":[{"index":-1,"content":{"parts":[{"text":"bad"}]}}]}),
            json!({"candidates":[{"content":{"parts":[{"text":"a"}]}},{"content":{"parts":[{"text":"b"}]}}]}),
        ] {
            let wire = format!("{first}data: {malformed}\n\n{end}");
            assert!(
                Reply::collect(input(wire), Format::Gemini, false)
                    .await
                    .is_err(),
                "{malformed}"
            );
        }
        assert!(
            Reply::collect(input(format!("{first}{end}{first}")), Format::Gemini, false)
                .await
                .is_err()
        );
        let oversized = format!(
            "{}{}{}",
            format!(":{}\n", "x".repeat(1024 * 1024 - 2)).repeat(16),
            first,
            end
        );
        let failure = Reply::collect(input(oversized), Format::Gemini, false)
            .await
            .err()
            .unwrap();
        assert!(failure.to_string().contains("16 MiB"));
        let block = json!({"promptFeedback":{"blockReason":"SAFETY"},"usageMetadata":{"promptTokenCount":7}});
        let filtered = Reply::collect(input(format!("data: {block}\n\n")), Format::Gemini, false)
            .await
            .unwrap();
        assert!(filtered.filtered && filtered.parts.is_empty() && filtered.input == 7);
    }

    #[tokio::test]
    async fn unknown_responses_incomplete_reason_does_not_become_a_normal_stop_or_limit() {
        for (reason, message) in [
            ("upstream_truncated", "upstream_truncated"),
            ("stop", "upstream incomplete response: stop"),
        ] {
            let response =
                json!({"status":"incomplete","incomplete_details":{"reason":reason},"output":[]});
            let frame = json!({"type":"response.incomplete","response":response});
            for (wire, streamed) in [
                (("application/json", response.to_string()), false),
                (("text/event-stream", format!("data: {frame}\n\n")), true),
            ] {
                let permit = std::sync::Arc::new(
                    std::sync::Arc::new(tokio::sync::Semaphore::new(1))
                        .try_acquire_owned()
                        .unwrap(),
                );
                let upstream = ([("content-type", wire.0)], wire.1).into_response();
                let error = convert_reply(
                    upstream,
                    Format::Responses,
                    Format::Chat,
                    "m",
                    ReplyOptions::new(streamed),
                    permit,
                )
                .await
                .unwrap_err();
                assert!(error.to_string().contains(message), "{error}");
            }
        }
    }
}
