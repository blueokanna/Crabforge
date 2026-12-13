use super::{Message, *};
use std::collections::BTreeSet;

pub(super) fn normalize_message(message: &mut Message) -> Result<()> {
    if let Some(parts) = message.content.as_array() {
        let text = parts
            .iter()
            .map(|part| {
                ensure!(
                    part.get("type").and_then(Value::as_str) == Some("text"),
                    "web chat supports text content only"
                );
                part.get("text")
                    .and_then(Value::as_str)
                    .context("missing message text")
            })
            .collect::<Result<Vec<_>>>()?;
        message.content = json!(text.join("\n"));
    }
    if message.role == "tool" {
        ensure!(
            message
                .tool_call_id
                .as_ref()
                .is_some_and(|id| !id.is_empty()),
            "tool result requires a call ID"
        );
    }
    ensure!(
        message.content.as_str().is_some()
            || (message.role == "assistant" && message.content.is_null()),
        "web chat supports text content only"
    );
    ensure!(
        message.tool_calls.is_none() || message.role == "assistant",
        "tool calls require an assistant message"
    );
    Ok(())
}

pub(super) struct ToolTurn {
    marker: String,
    allowed: BTreeSet<String>,
    required: bool,
    parallel: bool,
}

#[derive(NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Call {
    name: String,
    arguments: Value,
}

#[derive(NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Calls {
    calls: Vec<Call>,
}

impl ToolTurn {
    pub(super) fn marker(&self) -> &str {
        &self.marker
    }

    pub(super) fn visible_prefix<'a>(&self, text: &'a str) -> Option<&'a str> {
        let text = text.trim_start();
        let possible_call = ["", "```\n", "```text\n"].into_iter().any(|fence| {
            fence.starts_with(text)
                || text.strip_prefix(fence).is_some_and(|body| {
                    self.marker.starts_with(body)
                        || body
                            .strip_prefix(&self.marker)
                            .is_some_and(|rest| rest.starts_with('\n'))
                })
        });
        (!self.required && !possible_call).then(|| text.trim_end())
    }

    pub(super) fn prepare(
        definitions: Option<Vec<Value>>,
        choice: Option<Value>,
        parallel: Option<bool>,
    ) -> Result<(Option<Self>, Option<String>)> {
        let definitions = definitions.unwrap_or_default();
        let choice = choice.as_ref().filter(|choice| !choice.is_null());
        if choice.and_then(Value::as_str) == Some("none") {
            return Ok((
                None,
                Some("Reply with text only. Do not request tools.".into()),
            ));
        }
        let mut allowed = BTreeSet::new();
        for definition in &definitions {
            let name = definition
                .pointer("/function/name")
                .and_then(Value::as_str)
                .context("tool requires a function name")?;
            ensure!(
                definition.get("type").and_then(Value::as_str) == Some("function")
                    && !name.is_empty(),
                "web chat supports client function tools only"
            );
            ensure!(
                allowed.insert(name.to_owned()),
                "duplicate function name {name}"
            );
        }
        let required = match choice {
            None => false,
            Some(choice) => match choice.as_str() {
                Some("auto") => false,
                Some("required") => true,
                _ => {
                    let name = choice
                        .pointer("/function/name")
                        .and_then(Value::as_str)
                        .filter(|_| choice.get("type").and_then(Value::as_str) == Some("function"))
                        .context("unsupported tool choice")?;
                    ensure!(
                        allowed.contains(name),
                        "tool choice references unknown function {name}"
                    );
                    allowed.retain(|tool| tool == name);
                    true
                }
            },
        };
        if allowed.is_empty() {
            ensure!(
                !required,
                "required tool choice has no function definitions"
            );
            return Ok((None, None));
        }
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce)
            .map_err(|e| anyhow::anyhow!("could not create tool marker: {e}"))?;
        let nonce = hex::encode(nonce);
        let marker = format!("CRABFORGE_CALL_{nonce}");
        let parallel = parallel.unwrap_or(true);
        let policy = if required {
            "Request a tool in this turn."
        } else {
            "Answer normally when you can reply without a tool."
        };
        let limit = if parallel {
            "Request at most eight independent tools."
        } else {
            "Request only one tool."
        };
        let definitions = nextjson::to_string(&definitions).map_err(anyhow::Error::msg)?;
        let instructions = format!(
            "You can request the client functions defined below. The client executes them and returns their results. {policy} {limit}\n\
             Allowed function names: {allowed:?}\n\
             To request a function, reply with only a fenced code block. Copy this marker on its own line, followed by a JSON object in this form:\n\
             {marker}\n\
             {{\"calls\":[{{\"name\":\"function_name\",\"arguments\":{{}}}}]}}. Arguments must be a JSON object matching the function schema.\n\
             Client functions:\n{definitions}"
        );
        Ok((
            Some(Self {
                marker,
                allowed,
                required,
                parallel,
            }),
            Some(instructions),
        ))
    }

    pub(super) fn decode(&self, text: &str) -> Result<(Value, &'static str)> {
        let text = text.trim();
        let payload = text
            .strip_prefix("```text\n")
            .or_else(|| text.strip_prefix("```\n"))
            .and_then(|body| body.strip_suffix("\n```"))
            .unwrap_or(text);
        let Some(payload) = payload
            .strip_prefix(&self.marker)
            .and_then(|body| body.strip_prefix('\n'))
        else {
            ensure!(
                !self.required,
                "web model did not return the required tool call"
            );
            return Ok((json!({"role":"assistant","content":text}), "stop"));
        };
        let Calls { calls } = nextjson::from_str(payload.trim())
            .map_err(anyhow::Error::msg)
            .context("web model returned invalid tool call JSON")?;
        let limit = if self.parallel { 8 } else { 1 };
        ensure!(
            (1..=limit).contains(&calls.len()),
            "web model exceeded the allowed tool call count"
        );
        let mut result = Vec::with_capacity(calls.len());
        for (index, call) in calls.into_iter().enumerate() {
            ensure!(
                self.allowed.contains(&call.name) && call.arguments.as_object().is_some(),
                "web model returned an invalid or undeclared function"
            );
            let id = format!("call_{}_{index}", &self.marker["CRABFORGE_CALL_".len()..]);
            let arguments = nextjson::to_string(&call.arguments).map_err(anyhow::Error::msg)?;
            result.push(json!({"id":id,"type":"function","function":{"name":call.name,"arguments":arguments}}));
        }
        Ok((
            json!({"role":"assistant","content":null,"tool_calls":result}),
            "tool_calls",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_marked_response_can_request_a_declared_function() -> Result<()> {
        let (turn, _) = ToolTurn::prepare(
            Some(vec![
                json!({"type":"function","function":{"name":"lookup"}}),
            ]),
            None,
            Some(false),
        )?;
        let turn = turn.unwrap();
        let body = r#"{"calls":[{"name":"lookup","arguments":{"query":"hello"}}]}"#;
        assert_eq!(turn.decode(body)?.1, "stop");
        let (message, finish) = turn.decode(&format!("{}\n{body}", turn.marker))?;
        assert_eq!(finish, "tool_calls");
        assert_eq!(
            message
                .pointer("/tool_calls/0/function/name")
                .and_then(Value::as_str),
            Some("lookup")
        );
        assert!(
            turn.decode(&format!(
                "{}\n{}",
                turn.marker,
                body.replace("lookup", "other")
            ))
            .is_err()
        );
        Ok(())
    }
}
