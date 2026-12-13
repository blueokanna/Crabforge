//! Claude Code can introduce tools in the message history. Kimi Code and
//! DeepSeek accept the definitions at top level and references in tool results.
//! DeepSeek also rejects client tool pairs replaying a server-owned ID.
use super::{Adapter, edit_array};
use crate::exchange::Response;
use crate::{
    anthropic_auth,
    config::AuthHeader,
    gateway::{lanes, patience},
};
use bytes::Bytes;

use nextjson::{Decoder, Value};
use std::{
    collections::HashSet,
    ops::Range,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Default)]
pub(in crate::gateway) struct Negotiation {
    pub(in crate::gateway) auth: OnceLock<AuthHeader>,
    deferred: AtomicBool,
}

impl Negotiation {
    pub(in crate::gateway) fn learned(&self) -> Option<Adapter> {
        self.deferred
            .load(Ordering::Relaxed)
            .then_some(Adapter::DeferredTools)
    }

    // Learn per Messages endpoint, only after it explicitly rejected a block
    // and then accepted the same request with the declarations promoted.
    pub(in crate::gateway) async fn send(
        &self,
        client: &lanes::Client<'_>,
        mut request: crate::exchange::Outbound,
    ) -> anyhow::Result<Response> {
        if !request
            .request
            .body
            .iter()
            .any(|part| relevant(part, false) || memchr::memmem::find(part, b"\\u").is_some())
        {
            return anthropic_auth::send(client, request, &self.auth).await;
        }
        let response = anthropic_auth::send(client, request.clone(), &self.auth).await?;
        if !matches!(response.status.as_u16(), 400 | 422)
            || response.headers.contains_key("content-encoding")
        {
            return Ok(response);
        }
        let (response, rejected) = patience::inspect_error(response, refusal).await;
        if !rejected {
            return Ok(response);
        }
        let body = match request.request.body.as_slice() {
            [body] => body.clone(),
            parts => Bytes::from(parts.concat()),
        };
        let Some(Ok(edited)) = Adapter::DeferredTools.rewrite(&body, None, false) else {
            return Ok(response);
        };
        drop(body);
        drop(response);
        request
            .request
            .headers
            .insert("content-length".into(), edited.len().to_string().into());
        request.request.body = vec![edited];
        client.scope.revalidate().await?;
        let response = anthropic_auth::send(client, request, &self.auth).await?;
        if response.status.is_success() {
            self.deferred.store(true, Ordering::Relaxed);
        }
        Ok(response)
    }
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
    let message = message.to_ascii_lowercase();
    // Ignore the provider's list of *accepted* variants in a serde error.
    let reason = message.split(", expected").next().unwrap_or_default();
    let rejected = [
        "unknown variant ",
        "unsupported content block type",
        "unsupported block type",
        "unknown block type",
        "unsupported type",
    ];
    rejected.iter().any(|prefix| {
        reason.split_once(prefix).is_some_and(|(_, name)| {
            let name = name.trim_start_matches([' ', ':', '`', '\'', '"']);
            matches!(
                name.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                    .next(),
                Some("tool_addition" | "tool_removal" | "tool_definition" | "tool_reference")
            )
        })
    })
}

pub(super) fn relevant(bytes: &[u8], deepseek: bool) -> bool {
    let has = |word: &[u8]| memchr::memmem::find(bytes, word).is_some();
    deepseek && has(b"srvtoolu_")
        || has(b"tool_addition")
        || has(b"tool_removal")
        || has(b"tool_reference")
        || has(b"tool_definition")
}

fn field(message: &[u8], name: &str) -> Option<Range<usize>> {
    let mut d = Decoder::new(message);
    d.begin_object().ok()?;
    while let Some(key) = d.object_key().ok()? {
        let start = d.save().pos();
        d.skip_value().ok()?;
        if key == name {
            return Some(start..d.save().pos());
        }
        if !d.object_entry_sep().ok()? {
            break;
        }
    }
    None
}

#[derive(nextjson::NsonDeserialize)]
struct Card {
    #[njson(rename = "type")]
    kind: String,
    id: Option<String>,
    name: Option<String>,
    tool_use_id: Option<String>,
}

fn replace(raw: &[u8], range: Range<usize>, replacement: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() - range.len() + replacement.len());
    out.extend_from_slice(&raw[..range.start]);
    out.extend_from_slice(replacement);
    out.extend_from_slice(&raw[range.end..]);
    out
}

fn name(raw: &[u8]) -> Option<String> {
    let value = &raw[field(raw, "name")?];
    if value.len() > 1024 {
        return None;
    }
    nextjson::from_slice::<String>(value)
        .ok()
        .filter(|s| !s.trim().is_empty())
}

#[derive(Default)]
struct Definitions {
    names: HashSet<String>,
    added: Vec<u8>,
}

impl Definitions {
    fn promote(&mut self, block: &[u8]) -> Option<String> {
        let raw = &block[field(block, "definition")?];
        let name = name(raw)?;
        if !raw[field(raw, "input_schema")?]
            .trim_ascii_start()
            .starts_with(b"{")
        {
            return None;
        }
        if self.names.insert(name.clone()) {
            if !self.added.is_empty() {
                self.added.push(b',');
            }
            self.added.extend_from_slice(raw);
        }
        Some(name)
    }

    fn result(&mut self, block: &[u8]) -> Option<Vec<u8>> {
        let range = field(block, "content")?;
        let blocks = edit_array(&block[range.clone()], |entry| {
            let card = nextjson::from_slice::<Card>(entry).ok()?;
            if card.kind != "tool_definition" {
                return None;
            }
            let name = self.promote(entry)?;
            nextjson::to_vec(&nextjson::json!({"type":"tool_reference","tool_name":name})).ok()
        })?;
        Some(replace(block, range, &blocks))
    }
}

pub(super) fn normalize(
    input: &[u8],
    history: Range<usize>,
    tools: Option<Range<usize>>,
    insert: usize,
    deepseek: bool,
    edits: &mut Vec<(Range<usize>, Vec<u8>)>,
) -> Option<()> {
    let messages = &input[history.clone()];
    let possible = |s: &[u8]| relevant(s, deepseek) || memchr::memmem::find(s, b"\\u").is_some();
    if !possible(messages) {
        return None;
    }
    let mut definitions = Definitions::default();
    if let Some(range) = &tools {
        let raw = &input[range.clone()];
        if !raw.trim_ascii().starts_with(b"[") {
            return None;
        }
        let mut d = Decoder::new(raw);
        d.begin_array().ok()?;
        while d.array_has_more().ok()? {
            let start = d.save().pos();
            d.skip_value().ok()?;
            if let Some(name) = name(&raw[start..d.save().pos()]) {
                definitions.names.insert(name);
            }
            if !d.array_entry_sep().ok()? {
                break;
            }
        }
        d.end_array().ok()?;
    }
    let mut removed = HashSet::new();
    let changed = edit_array(messages, |message| {
        if !possible(message) {
            return None;
        }
        let range = field(message, "content")?;
        let blocks = edit_array(&message[range.clone()], |block| {
            if !possible(block) {
                return None;
            }
            let card = nextjson::from_slice::<Card>(block).ok()?;
            match card.kind.as_str() {
                "tool_use" if deepseek && card.name.as_deref() != Some("advisor") => {
                    let id = card.id?;
                    if !id.starts_with("srvtoolu_") || id.len() > 1024 || removed.len() >= 1024 {
                        return None;
                    }
                    removed.insert(id);
                }
                "tool_result" if removed.contains(card.tool_use_id.as_deref()?) => (),
                "tool_result" => return definitions.result(block),
                "tool_addition" => {
                    let tool = &block[field(block, "tool")?];
                    if !tool.trim_ascii_start().starts_with(b"\"") {
                        match nextjson::from_slice::<Card>(tool).ok()?.kind.as_str() {
                            "tool_definition" => {
                                definitions.promote(tool)?;
                            }
                            "tool_reference" => (),
                            _ => return None,
                        }
                    }
                }
                "tool_removal" | "tool_reference" => (),
                _ => return None,
            }
            Some(Vec::new())
        })?;
        if blocks == b"[]" {
            return Some(Vec::new());
        }
        Some(replace(message, range, &blocks))
    })?;
    edits.push((history, changed));
    if !definitions.added.is_empty() {
        if let Some(range) = tools {
            let end = range.end - 1;
            if input[range.start..end].trim_ascii() != b"[" {
                definitions.added.insert(0, b',');
            }
            edits.push((end..end, definitions.added));
        } else {
            let mut added = br#","tools":["#.to_vec();
            added.extend_from_slice(&definitions.added);
            added.push(b']');
            edits.push((insert..insert, added));
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use crate::gateway::{Api, search::Adapter};
    use nextjson::{Value, json};

    #[test]
    fn deferred_definitions_join_tools_once_and_keep_nested_references() {
        let raw = r#"{"messages":[{"role":"system","content":[{"type":"tool_addition","tool":{"type":"tool_definition","definition":{"name":"lookup","input_schema":{"maximum":1.20e+2}}}}]},
        {"role":"user","content":[{"type":"tool_result","tool_use_id":"a","content":[{"type":"tool_definition","definition":{"name":"lookup","input_schema":{}}},{"type":"tool_\u0064efinition","definition":{"name":"web_fetch","input_schema":{}}},{"type":"text","text":"keep"}]},{"type":"tool_removal","tool":"lookup"}]}],"model":"local"}"#;
        for adapter in [Adapter::DeepSeek, Adapter::DeferredTools] {
            for (extra, count) in [
                ("", 2),
                (r#", "tools": [ ]"#, 2),
                (
                    r#", "tools": [{"name":"web_search","type":"web_search_20250305"}]"#,
                    3,
                ),
            ] {
                let input = format!("{}{extra}}}", &raw[..raw.len() - 1]);
                let bytes = adapter
                    .rewrite(input.as_bytes(), Some("daily"), false)
                    .unwrap()
                    .unwrap();
                let text = std::str::from_utf8(&bytes).unwrap();
                assert!(
                    text.contains("1.20e+2") && !text.contains("tool_definition"),
                    "{text}"
                );
                let value: Value =
                    nextjson::from_slice(&bytes).unwrap_or_else(|e| panic!("{e}: {text}"));
                assert_eq!(value["model"], json!("daily"));
                assert_eq!(value["tools"].as_array().unwrap().len(), count);
                assert_eq!(value["messages"].as_array().unwrap().len(), 1);
                let result = &value["messages"][0]["content"][0]["content"];
                assert_eq!(result[0]["tool_name"], json!("lookup"));
                assert_eq!(result[1]["tool_name"], json!("web_fetch"));
                assert_eq!(result[2]["text"], json!("keep"));
                assert!(adapter.rewrite(&bytes, None, false).is_none());
            }
        }
    }

    #[test]
    fn malformed_deferred_cards_stay_intact_and_existing_schemas_win() {
        for card in [
            json!({"type":"tool_addition","tool":{}}),
            json!({"type":"tool_addition","tool":{"type":"tool_definition","definition":{"name":"read_url","input_schema":[]}}}),
            json!({"type":"tool_result","tool_use_id":"a","content":{"type":"tool_definition","definition":{"name":"Read","input_schema":{}}}}),
        ] {
            let v = json!({"model":"m","messages":[{"role":"user","content":[card]}]});
            assert!(
                Adapter::DeferredTools
                    .rewrite(v.to_string().as_bytes(), None, false)
                    .is_none()
            );
        }
        let existing =
            json!({"name":"Read","description":"current","input_schema":{"type":"object"}});
        let v = json!({"model":"m","tools":[existing],"messages":[{"role":"user","content":[{"type":"tool_result","tool_use_id":"a","content":[{"type":"tool_definition","definition":{"name":"Read","description":"old","input_schema":{}}}]}]}]});
        let bytes = Adapter::DeferredTools
            .rewrite(v.to_string().as_bytes(), None, false)
            .unwrap()
            .unwrap();
        let result: Value = nextjson::from_slice(&bytes).unwrap();
        assert_eq!(result["tools"], json!([existing]));
        assert_eq!(
            result["messages"][0]["content"][0]["content"][0]["tool_name"],
            json!("Read")
        );
    }

    #[test]
    fn deepseek_replay_keeps_native_blocks_and_unrelated_functions() {
        let url = "https://api.deepseek.com/anthropic/v1/messages"
            .parse()
            .unwrap();
        let adapter = Adapter::at(Api::Messages("messages"), &url).unwrap();
        let body=br#"{"model":"p/local","temperature":1.20e-2,"messages":[
          {"role":"assistant","content":[{"type":"tool_use","name":"web_fetch","id":"srvtoolu_ds_a"}]},
          {"role":"user","content":[{"type":"tool_result","tool_use_id":"srvtoolu_ds_a"}]},
          {"role":"assistant","content":[{"type":"server_tool_use","id":"srvtoolu_native","name":"web_search"},{"type":"web_search_tool_result","tool_use_id":"srvtoolu_native"},{"type":"tool_use","id":"srvtoolu_b","name":"advisor"},{"type":"tool_use","id":"srvtool\u0075_c","name":"search_web"},{"type":"tool_use","id":"toolu_keep","name":"lookup","input":{"value":1.00e+2}}]},
          {"role":"user","content":[{"type":"tool_result","tool_use_id":"srvtoolu_b"},{"type":"tool_result","tool_use_id":"srvtoolu_c"},{"type":"tool_result","tool_use_id":"toolu_keep"},{"type":"text","text":"srvtoolu_ds_a"}]}]}"#;
        let bytes = adapter
            .rewrite(body, Some("deepseek-flash"), false)
            .unwrap()
            .unwrap();
        let v: Value = nextjson::from_slice(&bytes).unwrap();
        assert_eq!(v["model"], json!("deepseek-flash"));
        assert_eq!(v["messages"].as_array().unwrap().len(), 2);
        let a = &v["messages"][0]["content"];
        assert_eq!(a.as_array().unwrap().len(), 4);
        assert_eq!(a[0]["id"], json!("srvtoolu_native"));
        assert_eq!(a[2]["name"], json!("advisor"));
        assert_eq!(a[3]["name"], json!("lookup"));
        let u = &v["messages"][1]["content"];
        assert_eq!(u.as_array().unwrap().len(), 3);
        assert_eq!(u[2]["text"], json!("srvtoolu_ds_a"));
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.contains("1.20e-2") && text.contains("1.00e+2"));
        assert!(adapter.rewrite(&bytes, None, false).is_none());
    }
}
