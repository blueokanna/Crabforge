//! Citation spans refer to provider-specific blocks. Preserve public links as
//! endnotes when translating, without inventing offsets or exposing tool input.
use super::super::{Value, field, json};
use anyhow::{Result, ensure};
use std::fmt::Write;
use url::Url;

#[derive(Default)]
pub(in crate::translate) struct Citations {
    links: Vec<(String, bool)>,
    bytes: usize,
    sources: bool,
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    field(v, key).as_array().map_or(&[], Vec::as_slice)
}

impl Citations {
    pub(in crate::translate) fn new(sources: bool) -> Self {
        Self {
            sources,
            ..Self::default()
        }
    }

    fn add(&mut self, raw: &Value) {
        self.link(raw, true);
    }

    fn link(&mut self, raw: &Value, cited: bool) {
        const MAX: usize = 64 * 1024;
        let Some(raw) = raw.as_str().filter(|s| s.len() <= 8192) else {
            return;
        };
        let Ok(url) = Url::parse(raw) else { return };
        if matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.as_str().len() <= 8192
        {
            if let Some((_, seen)) = self.links.iter_mut().find(|(v, _)| v == url.as_str()) {
                *seen |= cited;
                return;
            }
            // Prefer citations over additional, uncited results, even when
            // a large results block arrived before the first text delta.
            while self.links.len() >= 32 || self.bytes + url.as_str().len() > MAX {
                if !cited {
                    return;
                }
                let Some(i) = self.links.iter().rposition(|(_, seen)| !seen) else {
                    return;
                };
                self.bytes -= self.links.remove(i).0.len();
            }
            self.bytes += url.as_str().len();
            self.links.push((url.into(), cited));
        }
    }

    pub(in crate::translate) fn annotation(&mut self, a: &Value) {
        if field(a, "type").as_str() == Some("url_citation") {
            self.add(field(a.get("url_citation").unwrap_or(a), "url"));
        }
    }

    pub(in crate::translate) fn openai(&mut self, block: &Value) {
        for a in list(block, "annotations") {
            self.annotation(a);
        }
    }

    pub(in crate::translate) fn response_item(&mut self, item: &Value) -> Result<bool> {
        match field(item, "type").as_str() {
            Some("reasoning") => return Ok(true),
            Some("web_search_call") => {
                ensure!(
                    field(item, "status").as_str() == Some("completed")
                        && super::ServerAction::response(item).is_some(),
                    "upstream web search failed"
                );
                return Ok(true);
            }
            Some("message") => {
                for block in list(item, "content") {
                    if field(block, "type").as_str() == Some("output_text") {
                        self.openai(block);
                    }
                }
            }
            _ => (),
        }
        Ok(false)
    }

    pub(in crate::translate) fn anthropic(&mut self, citation: &Value) {
        if field(citation, "type").as_str() == Some("web_search_result_location") {
            self.add(field(citation, "url"));
        }
    }

    pub(in crate::translate) fn message(&mut self, block: &Value) {
        if self.sources && field(block, "type").as_str() == Some("web_search_tool_result") {
            for page in list(block, "content") {
                self.link(field(page, "url"), false);
            }
        }
        if field(block, "type").as_str() == Some("text") {
            for citation in list(block, "citations") {
                self.anthropic(citation);
            }
        }
    }

    pub(in crate::translate) fn gemini(&mut self, candidate: &Value) {
        for chunk in list(field(candidate, "groundingMetadata"), "groundingChunks") {
            self.add(field(field(chunk, "web"), "uri"));
        }
    }

    // A translated search exposes only the URLs the provider returned. Its
    // internal queries, encrypted results and raw tool arguments stay private.
    pub(in crate::translate) fn search_item(&self, reason: &str, id: &str) -> Option<Value> {
        if !self.sources
            || self.links.is_empty()
            || !matches!(
                reason,
                "stop" | "STOP" | "end_turn" | "stop_sequence" | "tool_use" | "tool_calls"
            )
        {
            return None;
        }
        let sources = self
            .links
            .iter()
            .filter(|(_, cited)| *cited)
            .chain(self.links.iter().filter(|(_, cited)| !*cited))
            .map(|(url, _)| json!({"type":"url","url":url}))
            .collect::<Vec<_>>();
        Some(
            json!({"id":format!("ws_{id}"),"type":"web_search_call","status":"completed","action":{"type":"search","sources":sources}}),
        )
    }

    pub(in crate::translate) fn endnotes(&self, reason: &str) -> Option<String> {
        if !self.links.iter().any(|(_, seen)| *seen)
            || !matches!(reason, "stop" | "STOP" | "end_turn" | "stop_sequence")
        {
            return None;
        }
        let mut text = String::with_capacity(self.bytes + self.links.len() * 10 + 1);
        text.push('\n');
        for (i, (link, _)) in self.links.iter().filter(|(_, seen)| *seen).enumerate() {
            write!(&mut text, "\n[{}] <{link}>", i + 1).unwrap();
        }
        Some(text)
    }
}
