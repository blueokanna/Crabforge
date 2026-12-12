use super::{Api, Format};
use crate::translate::sse;
use anyhow::{Result, bail, ensure};
use axum_core::{body::Body, response::Response};
use bytes::BytesMut;
use futures_util::{StreamExt, stream};
use nextjson::{NsonDeserialize, Value};

const PRELUDE_LIMIT: usize = 8 * 1024 * 1024;

pub(super) fn requested(api: Api<'_>, bytes: &[u8]) -> bool {
    match api {
        Api::Gemini(action) => action == "streamGenerateContent",
        _ => {
            #[derive(NsonDeserialize)]
            struct Request {
                #[njson(default)]
                stream: bool,
            }
            api.format().is_some() && nextjson::from_slice::<Request>(bytes).is_ok_and(|r| r.stream)
        }
    }
}

pub(super) async fn wait(response: Response, format: Format) -> Result<Response> {
    if !response.status().is_success() || !sse::is_event_stream(response.headers()) {
        return Ok(response);
    }
    let (head, body) = response.into_parts();
    let mut chunks = body.into_data_stream();
    let mut prefix = BytesMut::new();
    let mut parser = sse::Parser::default();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk?;
        let remaining = PRELUDE_LIMIT - prefix.len();
        for &byte in chunk.iter().take(remaining) {
            if let Some((name, data)) = parser.push(byte)?
                && can_replay(format, &name, &data)
            {
                // Preserve single reads without copying. Coalesce fragmented preludes
                // only while the entire read fits in the prefetch buffer.
                let (first, rest) = if prefix.is_empty() {
                    (chunk, None)
                } else if chunk.len() <= remaining {
                    prefix.extend_from_slice(&chunk);
                    (prefix.freeze(), None)
                } else {
                    (prefix.freeze(), Some(chunk))
                };
                let replay = stream::iter(std::iter::once(first).chain(rest).map(Ok));
                return Ok(Response::from_parts(
                    head,
                    Body::from_stream(replay.chain(chunks)),
                ));
            }
        }
        ensure!(chunk.len() < remaining, "SSE prelude exceeds 8 MiB");
        prefix.extend_from_slice(&chunk);
    }
    parser.finish()?;
    bail!("upstream stream ended before content or a terminal event")
}

fn fields<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn present(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(values)) => !values.is_empty(),
        Some(Value::Object(entries)) => !entries.is_empty(),
        Some(_) => true,
    }
}

fn can_replay(format: Format, name: &str, data: &str) -> bool {
    if name == "error" || (format == Format::Chat && data.trim() == "[DONE]") {
        return true;
    }
    let Ok(event) = nextjson::from_str::<Value>(data) else {
        return false;
    };
    let kind = event
        .get("type")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(name);
    if kind == "error" || present(event.get("error")) {
        return true;
    }
    let delta = event.get("delta");
    let has = |value: &Value, keys: &[&str]| keys.iter().any(|key| present(value.get(key)));
    let type_of = |field| {
        event
            .get(field)
            .and_then(|v| v.get("type"))
            .and_then(Value::as_str)
    };
    match format {
        Format::Chat => fields(&event, "choices").any(|choice| {
            present(choice.get("finish_reason"))
                || choice.get("delta").is_some_and(|d| {
                    has(
                        d,
                        &[
                            "content",
                            "audio",
                            "refusal",
                            "reasoning_content",
                            "reasoning",
                            "tool_calls",
                            "function_call",
                        ],
                    )
                })
        }),
        Format::Responses => match kind {
            "response.completed" | "response.incomplete" | "response.failed" => true,
            "response.output_text.delta"
            | "response.refusal.delta"
            | "response.reasoning_summary_text.delta"
            | "response.reasoning_text.delta"
            | "response.function_call_arguments.delta"
            | "response.custom_tool_call_input.delta" => present(delta),
            "response.output_item.added" => {
                matches!(type_of("item"), Some("function_call" | "custom_tool_call"))
            }
            _ => false,
        },
        Format::Messages => match kind {
            "message_stop" => true,
            "content_block_delta" => {
                delta.is_some_and(|d| has(d, &["text", "thinking", "partial_json"]))
            }
            "content_block_start" => event.get("content_block").is_some_and(|block| {
                matches!(
                    type_of("content_block"),
                    Some("tool_use" | "server_tool_use")
                ) || has(block, &["text", "thinking", "data"])
            }),
            _ => false,
        },
        Format::Gemini => {
            present(event.pointer("/promptFeedback/blockReason"))
                || fields(&event, "candidates").any(|candidate| {
                    present(candidate.get("finishReason"))
                        || candidate.get("content").is_some_and(|content| {
                            fields(content, "parts").any(|part| {
                                has(
                                    part,
                                    &[
                                        "text",
                                        "functionCall",
                                        "inlineData",
                                        "fileData",
                                        "executableCode",
                                        "codeExecutionResult",
                                    ],
                                )
                            })
                        })
                })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Bytes;
    use http_body_util::BodyExt;

    #[tokio::test]
    async fn prefetch_rejects_empty_and_truncated_streams_and_replays_an_explicit_end() -> Result<()>
    {
        let response = |body| {
            http::Response::builder()
                .header(http::header::CONTENT_TYPE, "text/event-stream")
                .body(body)
        };
        for body in ["", ": heartbeat\r\n\r\n", "data: {"] {
            assert!(
                wait(response(Body::from(body))?, Format::Chat)
                    .await
                    .is_err()
            );
        }
        let chunks = [
            Bytes::from_static(b"\xef\xbb"),
            Bytes::from_static(b"\xbfdata: [DONE]\r\n\r\n"),
        ];
        let body = Body::from_stream(stream::iter(chunks.clone().map(Ok::<_, std::io::Error>)));
        let reply = wait(response(body)?, Format::Chat).await?;
        assert_eq!(
            reply.into_body().collect().await?.to_bytes(),
            chunks.concat()
        );
        Ok(())
    }

    #[test]
    fn terminal_and_policy_events_do_not_require_a_text_delta() {
        for (format, name, data) in [
            (
                Format::Chat,
                "",
                r#"{"choices":[{"delta":{},"finish_reason":"content_filter"}]}"#,
            ),
            (Format::Messages, "error", "provider error"),
            (Format::Responses, "", r#"{"type":"response.failed"}"#),
            (
                Format::Gemini,
                "",
                r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#,
            ),
            (
                Format::Gemini,
                "",
                r#"{"candidates":[{"finishReason":"STOP"}]}"#,
            ),
        ] {
            assert!(can_replay(format, name, data), "{format:?} {data}");
        }
    }
}
