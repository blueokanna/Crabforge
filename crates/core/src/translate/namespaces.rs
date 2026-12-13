//! Responses groups client functions under namespaces. Chat, Messages and
//! Gemini use one flat name. Only names declared by this request can be
//! expanded again when the model replies.
use super::{Context, HashMap, Result, Value, ensure, field, keys, text};
use std::{collections::HashSet, sync::Arc};

type Functions = HashMap<String, (Arc<str>, String)>;

// Codex Responses Lite puts client tools in a leading developer item. A
// later declaration could change the meaning of previous calls. Leave those
// items to the normal history validator, which requires a native endpoint.
pub(super) fn lift_client_tools(request: &mut Value) -> Result<()> {
    let Some(fields) = request.as_object_mut() else {
        return Ok(());
    };
    let Some(input) = fields.get_mut("input").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    let Some(first) = input
        .first()
        .filter(|item| field(item, "type").as_str() == Some("additional_tools"))
    else {
        return Ok(());
    };
    keys(first, &["type", "role", "id", "tools"])?;
    ensure!(
        text(first, "role")? == "developer"
            && first.get("id").is_none_or(Value::is_string)
            && field(first, "tools").as_array().is_some_and(|tools| {
                !tools.is_empty()
                    && tools.iter().all(|t| {
                        matches!(field(t, "type").as_str(), Some("namespace" | "function"))
                    })
            }),
        "expected developer client tools"
    );
    let mut item = input.remove(0);
    let tools = item.as_object_mut().unwrap().remove("tools").unwrap();
    ensure!(
        fields
            .get("tools")
            .is_none_or(|t| t.as_array().is_some_and(|a| a.is_empty())),
        "conflicting Responses tool declarations"
    );
    fields.insert("tools".into(), tools);
    // All visible turns are retained. Opaque reasoning items are still
    // rejected by read_turn, as are nonportable reasoning controls.
    if let Some(config) = fields.get_mut("reasoning").and_then(Value::as_object_mut)
        && let Some(context) = config.remove("context")
    {
        ensure!(
            context.as_str() == Some("all_turns"),
            "unsupported reasoning context"
        );
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Namespaces(Option<Box<Functions>>);

fn wire_name(namespace: &str, name: &str) -> Result<String> {
    ensure!(
        [namespace, name]
            .into_iter()
            .all(|part| !part.trim().is_empty()
                && part.len() <= 256
                && !part.chars().any(char::is_control)),
        "invalid namespaced function name"
    );
    let joined = format!("{namespace}__{name}");
    if joined.len() <= 64
        && joined
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        && !namespace.contains("__")
        && !namespace.ends_with('_')
    {
        return Ok(joined);
    }
    // A fixed digest keeps long identifiers within the vendor's 64-byte
    // limit. The separator cannot occur in either validated component.
    use sha2::{Digest, Sha256};
    let digest = Sha256::new()
        .chain_update(namespace)
        .chain_update([0])
        .chain_update(name)
        .finalize();
    Ok(format!("cf_ns_{}", hex::encode(&digest[..16])))
}

impl Namespaces {
    pub(super) fn flatten(request: &mut Value) -> Result<Self> {
        let Some(fields) = request.as_object_mut() else {
            return Ok(Self::default());
        };
        let mut functions = Functions::new();
        let mut flat = HashSet::new();
        let history = fields
            .get("input")
            .and_then(Value::as_array)
            .is_some_and(|items| items.iter().any(|item| !field(item, "namespace").is_null()));
        if let Some(tools) = fields.get_mut("tools").and_then(Value::as_array_mut)
            && (history
                || tools
                    .iter()
                    .any(|t| field(t, "type").as_str() == Some("namespace")))
        {
            for mut tool in std::mem::take(tools) {
                if text(&tool, "type")? != "namespace" {
                    if let Some(name) = field(&tool, "name").as_str() {
                        ensure!(
                            !functions.contains_key(name) && flat.insert(name.to_owned()),
                            "ambiguous function name"
                        );
                    }
                    tools.push(tool);
                    continue;
                }
                keys(&tool, &["type", "name", "description", "tools"])?;
                let namespace: Arc<str> = text(&tool, "name")?.into();
                let members = tool
                    .as_object_mut()
                    .and_then(|o| o.get_mut("tools"))
                    .and_then(Value::as_array_mut)
                    .filter(|a| !a.is_empty())
                    .context("expected functions in a Responses namespace")?;
                for mut member in members.drain(..) {
                    ensure!(
                        text(&member, "type")? == "function",
                        "unsupported namespaced tool"
                    );
                    let name = text(&member, "name")?;
                    let wire = wire_name(&namespace, name)?;
                    ensure!(
                        !flat.contains(&wire)
                            && functions
                                .insert(wire.clone(), (namespace.clone(), name.to_owned()))
                                .is_none(),
                        "ambiguous namespaced function"
                    );
                    member
                        .as_object_mut()
                        .unwrap()
                        .insert("name".into(), wire.into());
                    tools.push(member);
                }
            }
        }
        // Older turns may mention tools no longer offered. Keep their wire
        // spelling stable without adding them to the reply mapping.
        let rewrite = |call: &mut Value, forced: bool| -> Result<()> {
            let ns = field(call, "namespace");
            let name = text(call, "name")?;
            if ns.is_null() {
                ensure!(
                    !functions.contains_key(name),
                    "ambiguous unqualified function"
                );
                return Ok(());
            }
            let namespace = ns.as_str().context("invalid function namespace")?;
            let wire = wire_name(namespace, name)?;
            ensure!(
                !flat.contains(&wire),
                "function history conflicts with a flat tool"
            );
            if forced {
                ensure!(
                    functions.contains_key(&wire),
                    "unknown namespaced tool choice"
                );
            }
            let object = call.as_object_mut().unwrap();
            object.remove("namespace");
            object.insert("name".into(), wire.into());
            Ok(())
        };
        if let Some(choice) = fields.get_mut("tool_choice")
            && field(choice, "type").as_str() == Some("function")
        {
            rewrite(choice, true)?;
        }
        if (history || !functions.is_empty())
            && let Some(input) = fields.get_mut("input").and_then(Value::as_array_mut)
        {
            for item in input {
                if field(item, "type").as_str() == Some("function_call") {
                    rewrite(item, false)?;
                }
            }
        }
        Ok(Self((!functions.is_empty()).then(|| Box::new(functions))))
    }

    pub(super) fn restore(&self, item: &mut Value) {
        if let Some(functions) = &self.0
            && let Some((ns, name)) = field(item, "name").as_str().and_then(|n| functions.get(n))
        {
            let object = item.as_object_mut().expect("function call");
            object.insert("namespace".into(), ns.as_ref().into());
            object.insert("name".into(), name.as_str().into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::{Format, ReplyOptions, convert_reply, convert_request};
    use axum_core::response::IntoResponse;
    use http_body_util::BodyExt;
    use nextjson::json;

    fn convert(to: Format, value: &Value) -> Result<(Value, ReplyOptions)> {
        let request = convert_request(
            Format::Responses,
            to,
            value.to_string().as_bytes(),
            "model",
            Default::default(),
            |_, _| Ok(()),
        )?;
        Ok((
            nextjson::from_slice(&request.body).map_err(anyhow::Error::msg)?,
            request.reply,
        ))
    }

    #[tokio::test]
    async fn parallel_calls_choices_and_results_retain_namespace_and_call_id() -> Result<()> {
        let request = json!({
            "tools":[{"type":"function","name":"run"},
                {"type":"namespace","name":"web","tools":[{"type":"function","name":"run","description":"Search"}]}],
            "tool_choice":{"type":"function","namespace":"web","name":"run"},
            "input":[{"role":"user","content":"search"},
                {"type":"function_call","call_id":"a","name":"run","arguments":"{}"},
                {"type":"function_call","call_id":"b","namespace":"web","name":"run","arguments":"{}"},
                {"type":"function_call_output","call_id":"a","output":"ok"},
                {"type":"function_call_output","call_id":"b","output":[{"type":"input_text","text":"first"},{"type":"input_text","text":" second"}]}]
        });
        for (format, definition, choice, call, result, answer) in [
            (
                Format::Chat,
                "/tools/1/function/name",
                "/tool_choice/function/name",
                "/messages/1/tool_calls/1/function/name",
                "/messages/3/content",
                json!({"choices":[{"message":{"role":"assistant","tool_calls":[{"id":"c","type":"function","function":{"name":"web__run","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}),
            ),
            (
                Format::Messages,
                "/tools/1/name",
                "/tool_choice/name",
                "/messages/1/content/1/name",
                "/messages/2/content/1/content",
                json!({"content":[{"type":"tool_use","name":"web__run","id":"c","input":{}}],"stop_reason":"tool_use"}),
            ),
            (
                Format::Gemini,
                "/tools/0/functionDeclarations/1/name",
                "/toolConfig/functionCallingConfig/allowedFunctionNames/0",
                "/contents/1/parts/1/functionCall/name",
                "/contents/2/parts/1/functionResponse/response/output",
                json!({"candidates":[{"finishReason":"STOP","content":{"parts":[{"functionCall":{"id":"c","name":"web__run","args":{}}}]}}]}),
            ),
        ] {
            for stream in [false, true] {
                let mut request = request.clone();
                request
                    .as_object_mut()
                    .unwrap()
                    .insert("stream".into(), stream.into());
                let (body, options) = convert(format, &request)?;
                for path in [definition, choice, call] {
                    assert_eq!(body.pointer(path), Some(&json!("web__run")), "{body}");
                }
                assert_eq!(body.pointer(result), Some(&json!("first second")), "{body}");
                let permit = Arc::new(tokio::sync::Semaphore::new(1)).try_acquire_owned()?;
                let reply = convert_reply(
                    answer.to_string().into_response(),
                    format,
                    Format::Responses,
                    "model",
                    options,
                    Arc::new(permit),
                )
                .await?;
                let bytes = reply.into_body().collect().await?.to_bytes();
                let text = std::str::from_utf8(&bytes)?;
                assert!(!text.contains("web__run"));
                let item = if stream {
                    let events = text
                        .lines()
                        .filter_map(|l| l.strip_prefix("data: "))
                        .map(|l| nextjson::from_str::<Value>(l).map_err(anyhow::Error::msg))
                        .collect::<Result<Vec<_>>>()?;
                    for kind in [
                        "response.output_item.added",
                        "response.function_call_arguments.done",
                        "response.output_item.done",
                    ] {
                        let event = events.iter().find(|ev| ev["type"] == json!(kind)).unwrap();
                        let call = event.get("item").unwrap_or(event);
                        assert_eq!(call["namespace"], json!("web"));
                        assert_eq!(call["name"], json!("run"));
                    }
                    events.last().unwrap()["response"]["output"][0].clone()
                } else {
                    nextjson::from_str::<Value>(text).unwrap()["output"][0].clone()
                };
                assert_eq!(item["namespace"], json!("web"));
                assert_eq!(item["name"], json!("run"));
                assert_eq!(item["call_id"], json!("c"));
            }
        }
        Ok(())
    }

    #[test]
    fn lite_declarations_are_scoped_to_the_leading_developer_item() -> Result<()> {
        let tool =
            json!({"type":"namespace","name":"web","tools":[{"type":"function","name":"run"}]});
        let header = json!({"type":"additional_tools","id":"t1","role":"developer","tools":[tool]});
        let prompt = json!({"role":"user","content":"question"});
        let request = json!({"input":[header,prompt],"reasoning":{"context":"all_turns"},"parallel_tool_calls":false});
        let standard =
            json!({"tools":[tool],"input":[prompt],"reasoning":{},"parallel_tool_calls":false});
        for format in [Format::Chat, Format::Messages, Format::Gemini] {
            let (body, options) = convert(format, &request)?;
            assert_eq!(body, convert(format, &standard)?.0);
            let mut item = json!({"name":"web__run"});
            options.namespaces.restore(&mut item);
            assert_eq!(item["namespace"], json!("web"));
            assert_eq!(item["name"], json!("run"));
        }
        for invalid in [
            json!({"input":[prompt,header]}),
            json!({"input":[header,header,prompt]}),
            json!({"input":[header,prompt],"tools":[tool]}),
            json!({"input":[header,prompt],"reasoning":{"context":"last_turn"}}),
            json!({"input":[header,prompt,{"type":"reasoning","encrypted_content":"opaque"}]}),
            json!({"input":[{"type":"additional_tools","role":"user","tools":[tool]},prompt]}),
            json!({"input":[{"type":"additional_tools","role":"developer","tools":[{"type":"web_search"}]},prompt]}),
        ] {
            assert!(convert(Format::Chat, &invalid).is_err(), "{invalid}");
        }
        Ok(())
    }

    #[test]
    fn only_current_unambiguous_declarations_can_restore_names() -> Result<()> {
        let tool =
            json!({"type":"namespace","name":"web","tools":[{"type":"function","name":"run"}]});
        let flat = json!({"type":"function","name":"web__run"});
        let history = json!({"type":"function_call","call_id":"old","namespace":"web","name":"run","arguments":"{}"});
        for invalid in [
            json!({"tools":[flat,tool],"input":"hello"}),
            json!({"tools":[tool,flat],"input":"hello"}),
            json!({"tools":[tool,tool],"input":"hello"}),
            json!({"tools":[flat],"input":[history]}),
            json!({"tools":[tool],"input":"hello","tool_choice":flat}),
            json!({"tools":[tool],"input":"hello","tool_choice":{"type":"function","name":"run","namespace":"other"}}),
            json!({"input":[{"type":"function_call_output","call_id":"a","output":[{"type":"input_image","image_url":"https://example.org"}]}]}),
        ] {
            assert!(convert(Format::Chat, &invalid).is_err(), "{invalid}");
        }
        let long = "长".repeat(60);
        let request = json!({"tools":[{"type":"namespace","name":long,"tools":[{"type":"function","name":"run"}]}],"input":[history]});
        let (body, options) = convert(Format::Chat, &request)?;
        let wire = body
            .pointer("/tools/0/function/name")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(wire.len() <= 64 && wire.is_ascii());
        let mut call = json!({"name":wire});
        options.namespaces.restore(&mut call);
        assert_eq!(call["namespace"], json!(long));
        let mut old = json!({"name":"web__run"});
        options.namespaces.restore(&mut old);
        assert!(old.get("namespace").is_none());
        Ok(())
    }
}
