//! DeepSeek runs its page reader on the upstream. The ordinary Messages
//! request remains available for a single explicit tool refusal.
use crate::exchange::Response;
use crate::{
    anthropic_auth,
    config::AuthHeader,
    gateway::{Target, lanes, patience},
};
use bytes::Bytes;
use courierust::courierust_http::StatusCode;
use nextjson::{Decoder, Value};
use std::{
    collections::BTreeSet,
    ops::Range,
    sync::{Mutex, OnceLock},
};

mod fetch;
pub(in crate::gateway) use fetch::{Context, RoundUsage};

const TOOLS: &[u8] = br#"[{"type":"deepseek_web_search","name":"deepseek_web_search"},{"type":"deepseek_read_url","name":"deepseek_read_url"}]"#;

pub(in crate::gateway) fn flash(model: &str) -> bool {
    model == "deepseek-flash" || model.starts_with("deepseek-v4.1-flash")
}

struct Plan {
    tools: Range<usize>,
    messages_end: usize,
    native: bool,
}

fn client_tools(raw: &[u8]) -> Option<bool> {
    let mut d = Decoder::new(raw);
    d.begin_array().ok()?;
    let mut search = false;
    let mut clients = false;
    while d.array_has_more().ok()? {
        d.begin_object().ok()?;
        let mut kind = None;
        let mut name = None;
        let mut schema = false;
        let mut extra = false;
        while let Some(key) = d.object_key().ok()? {
            match key.as_ref() {
                "name" if name.is_none() => name = Some(d.string().ok()?),
                "type" if kind.is_none() => kind = Some(d.string().ok()?),
                "name" | "type" => return None,
                "input_schema" => {
                    if schema || !raw[d.save().pos()..].trim_ascii_start().starts_with(b"{") {
                        return None;
                    }
                    schema = true;
                    d.skip_value().ok()?;
                }
                _ => {
                    extra = true;
                    d.skip_value().ok()?;
                }
            }
            if !d.object_entry_sep().ok()? {
                break;
            }
        }
        d.end_object().ok()?;
        let name = name?;
        match kind.as_deref() {
            Some("web_search_20250305" | "web_search_20260209")
                if !search && !schema && !extra && name == "web_search" =>
            {
                search = true
            }
            Some("custom") | None if schema && !name.trim().is_empty() => {
                if [
                    "webfetch",
                    "web_fetch",
                    "fetch_url",
                    "read_url",
                    "web_search",
                ]
                .iter()
                .any(|s| name.trim().eq_ignore_ascii_case(s))
                {
                    return None;
                }
                clients = true;
            }
            _ => return None,
        }
        if !d.array_entry_sep().ok()? {
            break;
        }
    }
    d.end_array().ok()?;
    search.then_some(clients)
}

// Only replace an unscoped declaration. Unknown options may constrain what
// can be fetched. Avoid deserializing the conversation or function schemas.
fn scan(body: &[u8]) -> Option<Plan> {
    let contains = |s: &[u8]| memchr::memmem::find(body, s).is_some();
    if !contains(b"web_search") && !contains(b"\\u") {
        return None;
    }
    let mut d = Decoder::new(body);
    d.begin_object().ok()?;
    let mut tools = None;
    let mut thinking = None;
    let mut messages_end = None;
    let mut choice = false;
    while let Some(key) = d.object_key().ok()? {
        let start = d.save().pos();
        d.skip_value().ok()?;
        let end = d.save().pos();
        let raw = &body[start..end];
        let small = || {
            (raw.len() <= 4096)
                .then(|| crate::json::bounded_value(raw))
                .flatten()
        };
        match key.as_ref() {
            "tools" => {
                if tools.is_some() {
                    return None;
                }
                tools = Some((start..end, client_tools(raw)?));
            }
            "tool_choice" => {
                let value = small()?;
                if choice
                    || !value.is_null()
                        && (value.get("type")?.as_str()? != "auto"
                            || !value
                                .as_object()?
                                .keys()
                                .all(|k| matches!(k, "type" | "disable_parallel_tool_use")))
                {
                    return None;
                }
                choice = true;
            }
            "thinking" => {
                if thinking.is_some() {
                    return None;
                }
                let value = small()?;
                thinking = Some(
                    !value.is_null()
                        && match value.get("type")?.as_str()? {
                            "enabled" | "adaptive" => true,
                            "disabled" => false,
                            _ => return None,
                        },
                );
            }
            // A deferred tool can also be spelled with an escaped type.
            "messages" => {
                let entries = raw.trim_ascii().strip_prefix(b"[")?.strip_suffix(b"]")?;
                if messages_end.is_some() || entries.trim_ascii().is_empty() || deferred(raw) {
                    return None;
                }
                messages_end = Some(end - 1);
            }
            _ => (),
        }
        if !d.object_entry_sep().ok()? {
            break;
        }
    }
    d.end_object().ok()?;
    let (tools, clients) = tools?;
    Some(Plan {
        tools,
        messages_end: messages_end?,
        native: !clients && thinking.unwrap_or(false),
    })
}

fn deferred(raw: &[u8]) -> bool {
    if ![b"tool_addition".as_slice(), b"tool_definition", b"\\u"]
        .iter()
        .any(|s| memchr::memmem::find(raw, s).is_some())
    {
        return false;
    }
    // Inspect strings without allocating a second copy of the message tree.
    let mut rest = raw;
    while let Some(i) = memchr::memchr(b'"', rest) {
        let mut d = Decoder::new(&rest[i..]);
        let Ok(value) = d.string() else { return true };
        if matches!(value.as_ref(), "tool_addition" | "tool_definition") {
            return true;
        }
        rest = &rest[i + d.save().pos()..];
    }
    false
}

fn refusal(bytes: &[u8], complete: bool) -> bool {
    if !complete {
        return false;
    }
    let Some(error) = crate::json::bounded_value(bytes) else {
        return false;
    };
    let Some(message) = error
        .pointer("/error/message")
        .or_else(|| error.get("message"))
        .and_then(Value::as_str)
    else {
        return false;
    };
    let message = message.trim().to_ascii_lowercase();
    (message.contains("deepseek_web_search") || message.contains("deepseek_read_url"))
        && (message.starts_with("tools:")
            || message.starts_with("tool_choice:")
            || message.starts_with("the server-side tool calls")
            || message.starts_with("unsupported tool"))
}

// Apply the model edit and tool edit against the same wire offsets. A blank
// slice at messages_end is the insertion point for future tool rounds.
fn prepare(parts: &[Bytes], original: &Bytes) -> Option<(Vec<Bytes>, Option<usize>)> {
    let mut edits = Vec::with_capacity(3);
    let body = match parts {
        [body] => body,
        [before, model, after] => {
            edits.push((
                before.len()..original.len().checked_sub(after.len())?,
                model.clone(),
            ));
            original
        }
        _ => return None,
    };
    let plan = scan(body)?;
    if plan.native {
        edits.push((plan.tools, Bytes::from_static(TOOLS)));
    } else {
        let end = plan.tools.end - 1;
        edits.push((end..end, Bytes::from_static(fetch::DECLARATION)));
        edits.push((plan.messages_end..plan.messages_end, Bytes::new()));
    }
    edits.sort_unstable_by_key(|(range, _)| range.start);
    let mut out = Vec::with_capacity(2 * edits.len() + 1);
    let mut pos = 0;
    let mut slot = None;
    for (range, value) in edits {
        if pos > range.start || range.end < range.start || range.end > body.len() {
            return None;
        }
        out.push(body.slice(pos..range.start));
        if value.is_empty() {
            slot = Some(out.len());
        }
        out.push(value);
        pos = range.end;
    }
    out.push(body.slice(pos..));
    Some((out, slot))
}

#[derive(Default)]
pub(in crate::gateway) struct Negotiation(Mutex<BTreeSet<(usize, usize)>>);

impl Negotiation {
    pub(in crate::gateway) async fn send(
        &self,
        client: &lanes::Client<'_>,
        request: crate::exchange::Outbound,
        auth: &OnceLock<AuthHeader>,
        context: Context<'_>,
        original: &Bytes,
    ) -> anyhow::Result<Response> {
        let target = context.target;
        let key = (target.provider, target.model);
        let refused = || self.0.lock().unwrap_or_else(|e| e.into_inner());
        let uri = &request.url;
        if uri.scheme() != "https"
            || uri.host_str() != Some("api.deepseek.com")
            || uri.port().is_some()
            || uri.path() != "/anthropic/v1/messages"
        {
            return anthropic_auth::send(client, request, auth).await;
        }
        let Some((parts, slot)) = prepare(&request.request.body, original) else {
            return anthropic_auth::send(client, request, auth).await;
        };
        if slot.is_none() && refused().contains(&key)
            || slot.is_some() && context.provider().key_env.is_empty()
        {
            return anthropic_auth::send(client, request, auth).await;
        }
        let mut native = request.clone();
        let length: usize = parts.iter().map(Bytes::len).sum();
        native
            .request
            .headers
            .insert("content-length".into(), length.to_string().into());
        native.request.body = parts;
        if let Some(slot) = slot {
            return context.send(client, native, auth, slot).await;
        }
        let response = anthropic_auth::send(client, native, auth).await?;
        if response.status != StatusCode::BAD_REQUEST
            || response.headers.contains_key("content-encoding")
        {
            return Ok(response);
        }
        let (response, rejected) = patience::inspect_error(response, refusal).await;
        if !rejected {
            return Ok(response);
        }
        drop(response);
        client.scope.revalidate().await?;
        let response = anthropic_auth::send(client, request, auth).await?;
        if response.status.is_success() {
            refused().insert(key);
        }
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn native_tools_preserve_restrictions_and_require_an_explicit_refusal() {
        let base = json!({"thinking":{"type":"enabled"},"tools":[{"type":"web_search_20250305","name":"web_search"}],"messages":[{"role":"user","content":"text"}]});
        assert!(scan(base.to_string().as_bytes()).unwrap().native);
        for extra in [
            json!({"thinking":{"type":"disabled"}}),
            json!({"tools":[base["tools"][0],{"name":"lookup","input_schema":{}}]}),
            json!({"tools":[{"name":"web_search","type":"web_search_20250305","max_uses":2}]}),
            json!({"tools":[{"name":"web_search","type":"web_search_20250305","allowed_domains":["example.org"]}]}),
            json!({"messages":[{"role":"user","content":[{"type":"tool_addition"}]}]}),
            json!({"tool_choice":{"type":"any"}}),
            json!({"tool_choice":{"type":"tool","name":"web_search"}}),
        ] {
            let mut body = base.clone();
            body.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let raw = body
                .to_string()
                .replace("tool_addition", "tool_\\u0061ddition");
            assert!(
                !scan(raw.as_bytes()).is_some_and(|plan| plan.native),
                "{raw}"
            );
        }
        let refusal_body=br#"{"error":{"message":"tools: other tools cannot be used together with `deepseek_read_url`"}}"#;
        assert!(refusal(refusal_body, true));
        assert!(!refusal(refusal_body, false));
        assert!(!refusal(
            br#"{"error":{"message":"tools: invalid schema"},"input":"deepseek_read_url"}"#,
            true
        ));
        assert!(!refusal(
            br#"{"error":{"message":"messages: cannot continue deepseek_web_search"}}"#,
            true
        ));
    }
}
