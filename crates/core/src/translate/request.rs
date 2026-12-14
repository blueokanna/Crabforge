use super::*;

pub struct Converted {
    pub body: Vec<u8>,
    pub tier: Option<&'static str>,
    pub reply: ReplyOptions,
}

#[derive(Default)]
pub struct ReplyOptions {
    pub stream: bool,
    pub(super) sources: bool,
    pub(super) namespaces: Namespaces,
}

#[cfg(test)]
impl ReplyOptions {
    pub fn new(stream: bool) -> Self {
        Self {
            stream,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub struct RequestOptions {
    pub default_output: Option<u32>,
    pub stream_in_path: bool,
    pub search: Option<Search>,
    pub agy: bool,
}

pub(super) fn gemini_declarations(tool: &Value) -> Result<&[Value]> {
    keys(tool, &["functionDeclarations"])?;
    let declarations = array(tool, "functionDeclarations")?;
    ensure!(
        !declarations.is_empty(),
        "empty Gemini function declarations"
    );
    for declaration in declarations {
        ensure!(
            !text(declaration, "name")?.trim().is_empty(),
            "empty Gemini function name"
        );
        let schema = declaration.get("parametersJsonSchema");
        let parameters = declaration.get("parameters");
        ensure!(
            !(schema.is_some() && parameters.is_some())
                && schema.or(parameters).is_none_or(Value::is_object),
            "invalid or conflicting Gemini function parameters"
        );
    }
    Ok(declarations)
}

pub(super) fn read_tools(format: Format, request: &Value) -> Result<Vec<Map>> {
    let Some(tools) = request.get("tools") else {
        return Ok(vec![]);
    };
    let mut definitions = vec![];
    for tool in tools.as_array().context("expected tools array")? {
        let schema = match format {
            Format::Chat => {
                ensure!(text(tool, "type")? == "function", "unsupported hosted tool");
                field(tool, "function")
            }
            Format::Responses => {
                ensure!(text(tool, "type")? == "function", "unsupported hosted tool");
                tool
            }
            Format::Messages => {
                ensure!(
                    tool.get("type").is_none() || field(tool, "type").as_str() == Some("custom"),
                    "unsupported hosted tool"
                );
                tool
            }
            Format::Gemini => {
                for declaration in gemini_declarations(tool)? {
                    let mut definition = declaration
                        .as_object()
                        .context("expected a function declaration object")?
                        .clone();
                    if let Some(schema) = definition.remove("parametersJsonSchema") {
                        definition.insert("parameters".into(), schema);
                    }
                    definitions.push(definition);
                }
                continue;
            }
        };
        ensure!(
            field(schema, "strict").as_bool() != Some(true),
            "strict tool validation requires a native endpoint"
        );
        let mut def = Map::new();
        def.insert("name".into(), text(schema, "name")?.into());
        def.insert(
            "parameters".into(),
            schema
                .get("input_schema")
                .or_else(|| schema.get("parameters"))
                .cloned()
                .unwrap_or_else(|| json!({"type":"object","properties":{}})),
        );
        if let Some(d) = schema.get("description") {
            def.insert("description".into(), d.clone());
        }
        definitions.push(def);
    }
    Ok(definitions)
}

pub(super) fn write_tools(format: Format, defs: Vec<Map>) -> Value {
    if format == Format::Gemini {
        return json!([{"functionDeclarations":defs}]);
    }
    Value::Array(
        defs.into_iter()
            .map(|mut d| match format {
                Format::Chat => json!({"type":"function","function":d}),
                Format::Responses => {
                    d.insert("type".into(), "function".into());
                    d.into()
                }
                Format::Messages => {
                    let parameters = d
                        .remove("parameters")
                        .unwrap_or_else(|| json!({"type":"object"}));
                    d.insert("input_schema".into(), parameters);
                    d.into()
                }
                Format::Gemini => unreachable!(),
            })
            .collect(),
    )
}

fn choice(from: Format, to: Format, v: &Value) -> Result<Value> {
    let mode = match from {
        Format::Messages => text(v, "type")?,
        Format::Gemini => text(field(v, "functionCallingConfig"), "mode")?,
        _ => v
            .as_str()
            .or_else(|| field(v, "type").as_str())
            .context("invalid tool choice")?,
    };
    let name = match from {
        Format::Messages | Format::Responses => field(v, "name").as_str(),
        Format::Chat => v.pointer("/function/name").and_then(Value::as_str),
        Format::Gemini => {
            let names = v
                .pointer("/functionCallingConfig/allowedFunctionNames")
                .unwrap_or(&Value::Null);
            ensure!(
                names.is_null() || names.as_array().is_some_and(|n| n.len() == 1),
                "cannot translate multiple allowed functions"
            );
            names
                .as_array()
                .and_then(|v| v.first())
                .and_then(Value::as_str)
        }
    };
    let mode = match mode {
        "auto" | "AUTO" => "auto",
        "any" | "required" | "ANY" => "required",
        "none" | "NONE" => "none",
        "function" | "tool" if name.is_some() => "required",
        _ => bail!("unsupported tool choice"),
    };
    Ok(match (to, name) {
        (Format::Chat, Some(n)) => json!({"type":"function","function":{"name":n}}),
        (Format::Responses, Some(n)) => json!({"type":"function","name":n}),
        (Format::Messages, Some(n)) => json!({"type":"tool","name":n}),
        (Format::Gemini, Some(n)) => {
            json!({"functionCallingConfig":{"mode":"ANY","allowedFunctionNames":[n]}})
        }
        (Format::Messages, None) => json!({"type":if mode=="required"{"any"}else{mode}}),
        (Format::Gemini, None) => {
            json!({"functionCallingConfig":{"mode":if mode=="required"{"ANY".into()}else{mode.to_uppercase()}}})
        }
        (_, None) => json!(mode),
    })
}

// agy 1.5 appends an SDK signature to translated calls and replays even
// function responses with role=model. Signatures belong to the Gemini wire.
fn normalize_agy(body: &mut Value) -> Result<()> {
    if let Some(thinking) = body
        .get_mut("generationConfig")
        .and_then(|g| g.get_mut("thinkingConfig"))
        .and_then(Value::as_object_mut)
        && thinking.get("includeThoughts").and_then(Value::as_bool) == Some(true)
    {
        thinking.remove("includeThoughts");
    }
    let Some(contents) = body.get_mut("contents").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    for turn in contents {
        if turn.get("role").and_then(Value::as_str) != Some("model") {
            continue;
        }
        let Some(parts) = turn.get_mut("parts").and_then(Value::as_array_mut) else {
            continue;
        };
        let mut results = 0;
        for part in &mut *parts {
            if part.get("functionResponse").is_some() {
                results += 1;
            } else if (part.get("functionCall").is_some() || part.get("text").is_some())
                && let Some(signature) = part.as_object_mut().unwrap().remove("thoughtSignature")
            {
                ensure!(signature.is_string(), "invalid Gemini thought signature");
            }
        }
        if results > 0 {
            ensure!(
                results == parts.len(),
                "mixed Gemini model and tool results"
            );
            *turn.get_mut("role").unwrap() = json!("user");
        }
    }
    Ok(())
}

pub fn convert_request(
    from: Format,
    to: Format,
    bytes: &[u8],
    model: &str,
    options: RequestOptions,
    reasoning: impl FnOnce(&Value, &mut Map) -> Result<()>,
) -> Result<Converted> {
    let RequestOptions {
        default_output,
        stream_in_path,
        search,
        agy,
    } = options;
    let mut v: Value = nextjson::from_slice(bytes).map_err(anyhow::Error::msg)?;
    // agy requests thought display on every turn, even with automatic thinking.
    // Translated replies carry only visible text and calls. Leave explicit
    // levels and malformed controls for the usual validation below.
    if agy && from == Format::Gemini {
        normalize_agy(&mut v)?;
    }
    if from == Format::Responses {
        namespaces::lift_client_tools(&mut v)?;
    }
    // A forced hosted tool is removed before translating client functions.
    // Preserve the Messages parallelism switch carried by that choice.
    let disable_parallel = (from == Format::Messages)
        .then(|| {
            v.pointer("/tool_choice/disable_parallel_tool_use")
                .and_then(Value::as_bool)
        })
        .flatten();
    let web = search
        .map(|target| target.extract(from, &mut v))
        .transpose()?
        .flatten();
    let namespaces = if from == Format::Responses {
        Namespaces::flatten(&mut v)?
    } else {
        Namespaces::default()
    };
    let allowed: &[&str] = match from {
        Format::Chat => &[
            "model",
            "messages",
            "stream",
            "tools",
            "tool_choice",
            "parallel_tool_calls",
            "temperature",
            "top_p",
            "max_tokens",
            "max_completion_tokens",
            "stop",
            "stream_options",
            "store",
            "n",
            "reasoning_effort",
            "service_tier",
        ],
        Format::Messages => &[
            "model",
            "system",
            "messages",
            "stream",
            "tools",
            "tool_choice",
            "temperature",
            "top_p",
            "max_tokens",
            "stop_sequences",
            "metadata",
            "thinking",
            "output_config",
            "context_management",
            "speed",
        ],
        Format::Responses => &[
            "model",
            "instructions",
            "input",
            "stream",
            "tools",
            "tool_choice",
            "parallel_tool_calls",
            "temperature",
            "top_p",
            "max_output_tokens",
            "store",
            "reasoning",
            "client_metadata",
            "prompt_cache_key",
            "include",
            "text",
            "service_tier",
        ],
        Format::Gemini => &[
            "contents",
            "systemInstruction",
            "generationConfig",
            "tools",
            "toolConfig",
        ],
    };
    keys(&v, allowed)?;
    let mut sources = false;
    if let Some(include) = v.get("include").filter(|include| !include.is_null()) {
        for entry in include
            .as_array()
            .context("expected a Responses include list")?
        {
            match entry.as_str() {
                Some("reasoning.encrypted_content") => (),
                Some("web_search_call.action.sources") => sources = web.is_some(),
                _ => bail!("cannot translate requested Responses extensions"),
            }
        }
    }
    if let Some(options) = v.get("text").filter(|options| !options.is_null()) {
        keys(options, &["format", "verbosity"])?;
        let format = field(options, "format");
        ensure!(
            format.is_null() || format == &json!({"type":"text"}),
            "structured output requires a native Responses endpoint"
        );
    }
    if let Some(context) = v
        .get("context_management")
        .filter(|context| !context.is_null())
    {
        ensure!(
            context == &json!({"edits":[{"type":"clear_thinking_20251015","keep":"all"}]}),
            "cannot translate Messages context edits"
        );
    }
    ensure!(
        matches!(field(&v, "store"), Value::Null | Value::Bool(false)),
        "translated requests only support store: false"
    );
    ensure!(
        field(&v, "n").is_null() || field(&v, "n") == &Value::from(1_u64),
        "only one translated completion is supported"
    );
    if let Some(options) = v.get("stream_options").filter(|v| !v.is_null()) {
        keys(options, &["include_usage"])?;
    }
    let stream = stream_in_path || field(&v, "stream").as_bool() == Some(true);
    let mut turns = vec![];
    let system = match from {
        Format::Messages => v.get("system"),
        Format::Responses => v.get("instructions"),
        Format::Gemini => v.pointer("/systemInstruction/parts"),
        _ => None,
    };
    if let Some(s) = system.filter(|s| !s.is_null()) {
        turns.push(Turn {
            role: "system".into(),
            parts: read_parts(from, s)?,
        });
    }
    let input = field(
        &v,
        match from {
            Format::Responses => "input",
            Format::Gemini => "contents",
            _ => "messages",
        },
    );
    if from == Format::Responses
        && let Some(t) = input.as_str()
    {
        turns.push(Turn {
            role: "user".into(),
            parts: vec![Part::Text(t.into())],
        });
    } else {
        for m in input.as_array().context("expected message array")? {
            // Search items are provider-owned history. Only the assistant's
            // visible answer is portable to a different API on the next turn.
            if from == Format::Responses && field(m, "type").as_str() == Some("web_search_call") {
                ensure!(
                    field(m, "status").as_str() == Some("completed"),
                    "incomplete search in conversation history"
                );
                continue;
            }
            let turn = read_turn(from, m)?;
            // Responses lists parallel calls and their outputs as separate
            // items. Chat needs a single assistant tool_calls array, and
            // Messages and Gemini expect one result turn for the whole batch.
            if from == Format::Responses
                && let Some(previous) = turns.last_mut()
                && matches!(
                    (previous.parts.last(), turn.parts.first()),
                    (Some(Part::Call { .. }), Some(Part::Call { .. }))
                        | (Some(Part::Result { .. }), Some(Part::Result { .. }))
                )
            {
                previous.parts.extend(turn.parts);
            } else {
                turns.push(turn);
            }
        }
    }
    let mut out = Map::new();
    if stream && to != Format::Gemini {
        out.insert("stream".into(), true.into());
        if to == Format::Chat {
            out.insert("stream_options".into(), json!({"include_usage": true}));
        }
    }
    if to != Format::Gemini {
        out.insert("model".into(), model.into());
    }
    if matches!(to, Format::Gemini | Format::Messages) {
        let leading = turns
            .iter()
            .take_while(|t| matches!(t.role.as_str(), "system" | "developer"))
            .count();
        let instructions = turns
            .drain(..leading)
            .map(|t| strings(&t.parts))
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            !turns
                .iter()
                .any(|t| matches!(t.role.as_str(), "system" | "developer")),
            "mid-conversation instructions require a native endpoint"
        );
        if !instructions.is_empty() {
            if to == Format::Gemini {
                out.insert(
                    "systemInstruction".into(),
                    json!({"parts":[{"text":instructions.join("\n\n")}]}),
                );
            } else {
                out.insert("system".into(), instructions.join("\n\n").into());
            }
        }
    }
    let messages = write_turns(to, &turns)?;
    ensure!(!messages.is_empty(), "empty conversation");
    if let Some(tier) = v.get("service_tier").filter(|tier| !tier.is_null()) {
        ensure!(tier.as_str().is_some(), "service_tier must be a string");
        if matches!(to, Format::Chat | Format::Responses) {
            out.insert("service_tier".into(), tier.clone());
        }
    }
    let message_key = match to {
        Format::Responses => "input",
        Format::Gemini => "contents",
        _ => "messages",
    };
    out.insert(message_key.into(), Value::Array(messages));
    let src = if from == Format::Gemini {
        field(&v, "generationConfig")
    } else {
        &v
    };
    if from == Format::Gemini && !src.is_null() {
        keys(
            src,
            &[
                "temperature",
                "topP",
                "maxOutputTokens",
                "stopSequences",
                "thinkingConfig",
            ],
        )?;
    }
    let mut options = Map::new();
    for (aliases, dest) in [
        (&["temperature"][..], "temperature"),
        (
            &["top_p", "topP"][..],
            if to == Format::Gemini {
                "topP"
            } else {
                "top_p"
            },
        ),
        (
            &[
                "max_tokens",
                "max_output_tokens",
                "max_completion_tokens",
                "maxOutputTokens",
            ][..],
            match to {
                Format::Responses => "max_output_tokens",
                Format::Gemini => "maxOutputTokens",
                _ => "max_tokens",
            },
        ),
        (
            &["stop", "stop_sequences", "stopSequences"][..],
            match to {
                Format::Messages => "stop_sequences",
                Format::Gemini => "stopSequences",
                _ => "stop",
            },
        ),
    ] {
        if let Some(val) = aliases
            .iter()
            .find_map(|k| src.get(k))
            .filter(|v| !v.is_null())
        {
            ensure!(
                dest != "stop" || to != Format::Responses,
                "Responses cannot preserve stop sequences"
            );
            let value = if dest.starts_with("stop") && to != Format::Chat && val.is_string() {
                json!([val])
            } else {
                val.clone()
            };
            options.insert(dest.into(), value);
        }
    }
    if to == Format::Messages && options.get("max_tokens").is_none() {
        options.insert("max_tokens".into(), default_output.unwrap_or(16_384).into());
    }
    if to == Format::Gemini {
        if !options.is_empty() {
            out.insert("generationConfig".into(), options.into());
        }
    } else {
        out.extend(options);
    }
    reasoning(&v, &mut out)?;
    if to == Format::Responses {
        out.insert("store".into(), false.into());
    }
    let defs = read_tools(from, &v)?;
    if web.is_some() && to == Format::Messages {
        ensure!(
            !defs
                .iter()
                .any(|def| def.get("name").and_then(Value::as_str) == Some("web_search")),
            "Messages cannot distinguish a client function named web_search from hosted search"
        );
    }
    if !defs.is_empty() {
        out.insert("tools".into(), write_tools(to, defs));
    }
    let tool_choice = v
        .get(if from == Format::Gemini {
            "toolConfig"
        } else {
            "tool_choice"
        })
        .filter(|v| !v.is_null());
    if let Some(c) = tool_choice {
        let key = if to == Format::Gemini {
            "toolConfig"
        } else {
            "tool_choice"
        };
        out.insert(key.into(), choice(from, to, c)?);
    }
    if let Some(web) = web {
        web.write(&mut out)?;
    }
    let parallel = match from {
        Format::Chat | Format::Responses => field(&v, "parallel_tool_calls").as_bool(),
        Format::Messages => disable_parallel.map(|disabled| !disabled),
        Format::Gemini => None,
    };
    if let Some(parallel) = parallel {
        match to {
            Format::Chat | Format::Responses => {
                out.insert("parallel_tool_calls".into(), parallel.into());
            }
            Format::Messages if !parallel && out.contains_key("tools") => {
                let mut choice = out
                    .remove("tool_choice")
                    .unwrap_or_else(|| json!({"type":"auto"}));
                if field(&choice, "type").as_str() != Some("none") {
                    choice
                        .as_object_mut()
                        .unwrap()
                        .insert("disable_parallel_tool_use".into(), true.into());
                }
                out.insert("tool_choice".into(), choice);
            }
            _ => (),
        }
    }
    Ok(Converted {
        tier: out
            .get("service_tier")
            .or_else(|| out.get("speed"))
            .and_then(Value::as_str)
            .and_then(crate::usage::outcome::tier),
        body: nextjson::to_vec(&out).map_err(anyhow::Error::msg)?,
        reply: ReplyOptions {
            stream,
            sources,
            namespaces,
        },
    })
}
