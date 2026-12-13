mod attachment;
mod namespaces;
mod reply;
mod request;
mod search;
pub(crate) mod sse;
mod stream_input;
mod stream_output;

use anyhow::{Context, Result, bail, ensure};
use attachment::Attachment;
use namespaces::Namespaces;
use nextjson::{Map, Value, json};
use std::collections::HashMap;

pub use reply::convert_reply;
pub(crate) use reply::hosted;
pub use request::{ReplyOptions, RequestOptions, convert_request};
pub use search::Search;
pub(crate) use search::{
    CodexSearch, ResponseSearches, ServerAction, ServerCalls, ServerInput, may_search,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Chat,
    Responses,
    Messages,
    Gemini,
}

#[derive(Debug)]
enum Part {
    Text(String),
    Attachment(Attachment),
    Call {
        id: String,
        name: String,
        args: Value,
    },
    Result {
        id: String,
        output: String,
        attachments: Vec<Attachment>,
    },
}

struct Turn {
    role: String,
    parts: Vec<Part>,
}

// Optional protocol fields treat an absent key and explicit JSON null alike.
fn field<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&Value::Null)
}

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    field(v, key)
        .as_str()
        .with_context(|| format!("expected string {key}"))
}

fn function_arguments(raw: &str) -> Result<Value> {
    crate::json::unique_object(raw.as_bytes()).context("invalid or ambiguous function arguments")
}

fn responses_finish(v: &Value) -> Result<&str> {
    match text(v, "status")? {
        "completed" => Ok("stop"),
        "incomplete" => {
            let reason = v
                .pointer("/incomplete_details/reason")
                .and_then(Value::as_str)
                .context("upstream incomplete response omitted its reason")?;
            ensure!(
                matches!(reason, "max_output_tokens" | "content_filter"),
                "upstream incomplete response: {reason}"
            );
            Ok(reason)
        }
        other => bail!("upstream response status {other}"),
    }
}

fn array<'a>(v: &'a Value, key: &str) -> Result<&'a Vec<Value>> {
    field(v, key)
        .as_array()
        .with_context(|| format!("expected array {key}"))
}
fn keys(v: &Value, allowed: &[&str]) -> Result<()> {
    for key in v.as_object().context("expected a JSON object")?.keys() {
        ensure!(allowed.contains(&key), "cannot translate field {key}");
    }
    Ok(())
}
fn strings(parts: &[Part]) -> Result<String> {
    parts
        .iter()
        .map(|p| match p {
            Part::Text(s) => Ok(s.as_str()),
            _ => bail!("expected text content"),
        })
        .collect()
}

fn read_parts(format: Format, content: &Value) -> Result<Vec<Part>> {
    read_content(format, content, false)
}

fn read_reply_parts(format: Format, content: &Value) -> Result<Vec<Part>> {
    read_content(format, content, true)
}

fn read_content(format: Format, content: &Value, reply: bool) -> Result<Vec<Part>> {
    if let Some(s) = content.as_str() {
        return Ok(vec![Part::Text(s.into())]);
    }
    let mut parts = vec![];
    for p in content
        .as_array()
        .context("expected text or content blocks")?
    {
        if reply && format == Format::Gemini {
            ensure!(
                p.get("thought").is_none_or(|t| t.as_bool().is_some()),
                "invalid Gemini thought flag"
            );
        }
        if reply
            && match format {
                Format::Messages => matches!(
                    field(p, "type").as_str(),
                    Some(
                        "thinking"
                            | "redacted_thinking"
                            | "server_tool_use"
                            | "web_search_tool_result"
                            | "web_fetch_tool_result"
                    )
                ),
                Format::Gemini => field(p, "thought").as_bool() == Some(true),
                _ => false,
            }
        {
            continue;
        }
        if !reply && let Some(attachment) = Attachment::read(format, p)? {
            parts.push(Part::Attachment(attachment));
            continue;
        }
        let part = match format {
            Format::Gemini => {
                if let Some(s) = field(p, "text").as_str() {
                    let allowed: &[&str] = if reply {
                        &["text", "thought", "thoughtSignature"]
                    } else {
                        &["text"]
                    };
                    keys(p, allowed)?;
                    Part::Text(s.into())
                } else if let Some(call) = p.get("functionCall") {
                    if reply {
                        keys(p, &["functionCall", "thoughtSignature", "thought"])?;
                    } else {
                        keys(p, &["functionCall"])?;
                    }
                    let name = text(call, "name")?;
                    if reply {
                        ensure!(
                            !name.trim().is_empty()
                                && call
                                    .get("id")
                                    .is_none_or(|id| id.as_str().is_some_and(|s| !s.is_empty()))
                                && call.get("args").is_none_or(Value::is_object),
                            "invalid Gemini function call"
                        );
                    }
                    Part::Call {
                        id: field(call, "id").as_str().unwrap_or(name).into(),
                        name: name.into(),
                        args: call.get("args").cloned().unwrap_or_else(|| json!({})),
                    }
                } else if let Some(result) = p.get("functionResponse") {
                    ensure!(!reply, "unexpected Gemini function response");
                    keys(p, &["functionResponse"])?;
                    let name = text(result, "name")?;
                    Part::Result {
                        id: field(result, "id").as_str().unwrap_or(name).into(),
                        output: field(result, "response").to_string(),
                        attachments: vec![],
                    }
                } else {
                    bail!("unsupported Gemini part")
                }
            }
            _ => match text(p, "type")? {
                "text" | "input_text" | "output_text" => Part::Text(text(p, "text")?.into()),
                "tool_use" if format == Format::Messages => Part::Call {
                    id: text(p, "id")?.into(),
                    name: text(p, "name")?.into(),
                    args: field(p, "input").clone(),
                },
                "tool_result" if format == Format::Messages => {
                    let output = strings(&read_parts(format, field(p, "content"))?)?;
                    Part::Result {
                        id: text(p, "tool_use_id")?.into(),
                        output: if field(p, "is_error").as_bool() == Some(true) {
                            format!("Tool execution failed:\n{output}")
                        } else {
                            output
                        },
                        attachments: vec![],
                    }
                }
                other => bail!("cannot translate content block {other}"),
            },
        };
        parts.push(part);
    }
    Ok(parts)
}

fn read_turn(format: Format, m: &Value) -> Result<Turn> {
    if format == Format::Responses {
        match field(m, "type").as_str() {
            Some("function_call") => {
                // Requests have already mapped declared names. An unhandled
                // namespace on an upstream reply must not call a flat tool.
                ensure!(
                    field(m, "namespace").is_null(),
                    "unexpected function namespace"
                );
                return Ok(Turn {
                    role: "assistant".into(),
                    parts: vec![Part::Call {
                        id: text(m, "call_id")?.into(),
                        name: text(m, "name")?.into(),
                        args: function_arguments(text(m, "arguments")?)?,
                    }],
                });
            }
            Some("function_call_output") => {
                let output = match field(m, "output") {
                    Value::String(s) => s.clone(),
                    Value::Array(parts) => parts
                        .iter()
                        .map(|part| {
                            ensure!(
                                text(part, "type")? == "input_text",
                                "expected text tool output"
                            );
                            text(part, "text")
                        })
                        .collect::<Result<String>>()?,
                    _ => bail!("invalid tool output"),
                };
                return Ok(Turn {
                    role: "user".into(),
                    parts: vec![Part::Result {
                        id: text(m, "call_id")?.into(),
                        output,
                        attachments: vec![],
                    }],
                });
            }
            None | Some("message") => (),
            other => bail!("cannot translate Responses input item {other:?}"),
        }
    }
    let role = field(m, "role")
        .as_str()
        .or((format == Format::Gemini).then_some("user"))
        .context("message has no role")?;
    let mut parts = match (format, role) {
        (Format::Chat, "tool") => {
            let mut output = String::new();
            let mut attachments = vec![];
            for part in read_parts(format, field(m, "content"))? {
                match part {
                    Part::Text(text) => output.push_str(&text),
                    Part::Attachment(attachment) => attachments.push(attachment),
                    _ => bail!("unsupported Chat tool result"),
                }
            }
            vec![Part::Result {
                id: text(m, "tool_call_id")?.into(),
                output,
                attachments,
            }]
        }
        (Format::Gemini, _) => read_parts(format, field(m, "parts"))?,
        (Format::Chat, "assistant") if field(m, "content").is_null() => vec![],
        _ => read_parts(format, field(m, "content"))?,
    };
    if format == Format::Chat
        && let Some(calls) = m.get("tool_calls").and_then(Value::as_array)
    {
        for call in calls {
            ensure!(
                text(call, "type")? == "function",
                "unsupported Chat tool call"
            );
            let f = field(call, "function");
            parts.push(Part::Call {
                id: text(call, "id")?.into(),
                name: text(f, "name")?.into(),
                args: function_arguments(text(f, "arguments")?)?,
            });
        }
    }
    let role = match role {
        "system" | "developer" | "user" | "assistant" => role,
        "model" if format == Format::Gemini => "assistant",
        "tool" if format == Format::Chat => "user",
        _ => bail!("unsupported message role {role}"),
    };
    Ok(Turn {
        role: role.into(),
        parts,
    })
}

fn write_turns(format: Format, turns: &[Turn]) -> Result<Vec<Value>> {
    let mut out = vec![];
    let mut call_names = HashMap::new();
    for turn in turns {
        let role = &turn.role;
        let mut parts = vec![];
        let mut calls = vec![];
        for part in &turn.parts {
            match part {
                Part::Text(text) => parts.push(match format {
                    Format::Chat => json!(text),
                    Format::Responses => {
                        let kind = if role == "assistant" {
                            "output_text"
                        } else {
                            "input_text"
                        };
                        json!({"type":kind,"text":text})
                    }
                    Format::Messages => json!({"type":"text","text":text}),
                    Format::Gemini => json!({"text":text}),
                }),
                Part::Attachment(attachment) => {
                    ensure!(role == "user", "attachments require a user turn");
                    parts.push(attachment.write(format)?);
                }
                Part::Call { id, name, args } => {
                    ensure!(
                        role == "assistant" && args.is_object(),
                        "invalid function call"
                    );
                    call_names.insert(id, name);
                    match format {
                        Format::Chat => calls.push(json!({"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}})),
                        Format::Messages => parts.push(json!({"type":"tool_use","id":id,"name":name,"input":args})),
                        Format::Gemini => parts.push(json!({"functionCall":{"id":id,"name":name,"args":args}})),
                        Format::Responses => {
                            if !parts.is_empty() {
                                out.push(json!({"type":"message","role":role,"content":std::mem::take(&mut parts)}));
                            }
                            out.push(json!({"type":"function_call","call_id":id,"name":name,"arguments":args.to_string()}));
                        }
                    }
                }
                Part::Result {
                    id,
                    output,
                    attachments,
                } => {
                    ensure!(
                        attachments.is_empty() || format == Format::Gemini,
                        "this endpoint cannot represent tool attachments"
                    );
                    match format {
                        Format::Chat | Format::Responses => {
                            if !parts.is_empty() {
                                let content = if format == Format::Chat {
                                    chat_content(std::mem::take(&mut parts))
                                } else {
                                    Value::Array(std::mem::take(&mut parts))
                                };
                                if format == Format::Chat {
                                    out.push(json!({"role":role,"content":content}));
                                } else {
                                    out.push(
                                        json!({"type":"message","role":role,"content":content}),
                                    );
                                }
                            }
                            out.push(if format == Format::Chat {
                                json!({"role":"tool","tool_call_id":id,"content":output})
                            } else {
                                json!({"type":"function_call_output","call_id":id,"output":output})
                            });
                        }
                        Format::Messages => parts
                            .push(json!({"type":"tool_result","tool_use_id":id,"content":output})),
                        Format::Gemini => {
                            let name = call_names
                                .get(id)
                                .context("function response has no matching call")?;
                            let data = nextjson::from_str::<Value>(output)
                                .ok()
                                .filter(Value::is_object)
                                .unwrap_or_else(|| json!({"output":output}));
                            parts.push(
                                json!({"functionResponse":{"id":id,"name":name,"response":data}}),
                            );
                            for attachment in attachments {
                                parts.push(attachment.write(format)?);
                            }
                        }
                    }
                }
            }
        }
        if parts.is_empty() && calls.is_empty() {
            continue;
        }
        out.push(match format {
            Format::Chat => {
                let content = chat_content(parts);
                if calls.is_empty() {
                    json!({"role":role,"content":content})
                } else {
                    json!({"role":role,"content":content,"tool_calls":calls})
                }
            }
            Format::Responses => json!({"type":"message","role":role,"content":parts}),
            Format::Messages => json!({"role":role,"content":parts}),
            Format::Gemini => {
                json!({"role":if role=="assistant"{"model"}else{"user"},"parts":parts})
            }
        });
    }
    Ok(out)
}

fn chat_content(parts: Vec<Value>) -> Value {
    if parts.iter().all(Value::is_string) {
        return Value::from(parts.iter().filter_map(Value::as_str).collect::<String>());
    }
    Value::Array(
        parts
            .into_iter()
            .map(|part| match part.as_str() {
                Some(text) => json!({"type":"text","text":text}),
                None => part,
            })
            .collect(),
    )
}
