//! Search runs at the selected upstream. Keep client functions on the ordinary
//! translation path and reject restrictions the destination cannot express.
use super::{Format, Map, Value, field, json, keys, text};
use anyhow::{Context, Result, bail, ensure};

pub(super) mod citations;
mod codex;
pub(crate) use codex::CodexSearch;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ServerAction {
    Search,
    Fetch,
}

impl ServerAction {
    // Earlier Responses implementations omit action or its discriminator.
    // An explicit unrecognized action must not be billed as a search.
    pub(crate) fn response(item: &Value) -> Option<Self> {
        if field(item, "type").as_str()? != "web_search_call" {
            return None;
        }
        let Some(action) = item.get("action") else {
            return Some(Self::Search);
        };
        match action.as_object()?.get("type") {
            None => Some(Self::Search),
            Some(kind) => match kind.as_str()? {
                "search" => Some(Self::Search),
                "open_page" | "find" | "find_in_page" => Some(Self::Fetch),
                _ => None,
            },
        }
    }

    pub(crate) fn block(block: &Value) -> Option<Self> {
        if field(block, "type").as_str()? != "server_tool_use" {
            return None;
        }
        Self::action(
            field(block, "name").as_str()?,
            field(block, "input"),
            field(block, "kind").as_str(),
        )
    }

    fn action(name: &str, input: &Value, kind: Option<&str>) -> Option<Self> {
        let action = field(input, "action");
        match (name, action.as_str()) {
            ("web_search", _) | ("deepseek_web_search", Some("search")) => Some(Self::Search),
            ("deepseek_web_search", Some("open_page" | "find_in_page"))
            | ("deepseek_read_url", Some("read_link")) => Some(Self::Fetch),
            ("deepseek_web_search", None)
                if action.is_null()
                    && (kind == Some("search")
                        || field(input, "queries")
                            .as_array()
                            .is_some_and(|v| !v.is_empty())
                        || field(input, "query")
                            .as_str()
                            .is_some_and(|s| !s.is_empty())) =>
            {
                Some(Self::Search)
            }
            _ => None,
        }
    }
}

// Keep a bounded fingerprint after completion so that reusing a long ID
// cannot turn one search into two distinct calls in the same reply.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct CallId([u8; 16]);

impl CallId {
    fn parse(id: &str) -> Result<Self> {
        use sha2::{Digest, Sha256};
        ensure!(
            !id.trim().is_empty() && id.len() <= 1024,
            "invalid server tool ID"
        );
        Ok(Self(
            Sha256::digest(id.as_bytes())[..16].try_into().unwrap(),
        ))
    }
}

#[derive(Default)]
struct Progress {
    id: Option<CallId>,
    done: bool,
    action: Option<ServerAction>,
}

// Progress events, output items and the final snapshot describe the same
// search. IDs can be absent, but must agree in both directions when supplied.
#[derive(Default)]
pub(crate) struct ResponseSearches {
    calls: std::collections::BTreeMap<u64, Progress>,
    ids: std::collections::BTreeSet<CallId>,
}

impl ResponseSearches {
    pub(super) fn added(&mut self, index: u64, item: &Value) -> Result<()> {
        let call = self.record(index, item.get("id"), false)?;
        // Some relays only attach the action to the completed item.
        if item.pointer("/action/type").is_some() {
            call.action(ServerAction::response(item))?;
        }
        Ok(())
    }

    pub(super) fn observe(&mut self, index: u64, id: Option<&Value>, complete: bool) -> Result<()> {
        self.record(index, id, complete).map(|_| ())
    }

    fn record(&mut self, index: u64, id: Option<&Value>, complete: bool) -> Result<&mut Progress> {
        ensure!(
            self.calls.len() < 1024 || self.calls.contains_key(&index),
            "too many upstream search calls"
        );
        let call = self.calls.entry(index).or_default();
        ensure!(!call.done || complete, "search resumed after completion");
        if let Some(id) = id {
            let id = CallId::parse(id.as_str().context("invalid search item ID")?)?;
            if let Some(previous) = call.id {
                ensure!(previous == id, "mismatched search item ID");
            } else {
                ensure!(self.ids.insert(id), "duplicate search item ID");
                call.id = Some(id);
            }
        }
        call.done = complete;
        Ok(call)
    }

    pub(crate) fn completed(&mut self, index: u64, item: &Value) -> Result<()> {
        ensure!(
            field(item, "status").as_str() == Some("completed"),
            "upstream web search failed"
        );
        self.record(index, item.get("id"), true)?
            .action(ServerAction::response(item))
    }

    pub(super) fn check_other(&self, index: u64) -> Result<()> {
        ensure!(!self.calls.contains_key(&index), "search item changed type");
        Ok(())
    }

    pub(super) fn finish(&self) -> Result<()> {
        ensure!(
            self.calls.values().all(|call| call.done),
            "incomplete upstream web search"
        );
        Ok(())
    }
}

impl Progress {
    fn action(&mut self, action: Option<ServerAction>) -> Result<()> {
        let action = action.context("invalid upstream web search action")?;
        ensure!(
            self.action.is_none_or(|previous| previous == action),
            "search item changed action"
        );
        self.action = Some(action);
        Ok(())
    }
}

// Some Messages streams split a DeepSeek action across input_json_delta
// events. Only hold the pending block until its matching stop event.
pub(crate) struct ServerInput {
    pub(crate) id: String,
    name: &'static str,
    search: bool,
    input: String,
}

impl ServerInput {
    pub(crate) fn start(block: &Value) -> Option<Self> {
        if field(block, "type").as_str()? != "server_tool_use" {
            return None;
        }
        let name = match field(block, "name").as_str()? {
            "deepseek_web_search" => "deepseek_web_search",
            "deepseek_read_url" => "deepseek_read_url",
            _ => return None,
        };
        let input = field(block, "input");
        if !(input.is_null() || input.as_object().is_some_and(|o| o.is_empty())) {
            return None;
        }
        let id = field(block, "id").as_str().unwrap_or_default();
        (id.len() <= 1024).then(|| Self {
            id: id.to_owned(),
            name,
            search: field(block, "kind").as_str() == Some("search"),
            input: String::new(),
        })
    }

    pub(crate) fn push(&mut self, delta: &Value) -> Result<()> {
        ensure!(
            text(delta, "type")? == "input_json_delta",
            "invalid server tool delta"
        );
        let s = text(delta, "partial_json")?;
        ensure!(
            self.input.len() + s.len() <= 64 * 1024,
            "server tool input exceeds 64 KiB"
        );
        self.input.push_str(s);
        Ok(())
    }

    pub(crate) fn action(&self) -> Option<ServerAction> {
        let input = if self.input.is_empty() {
            Value::Null
        } else {
            crate::json::bounded_value(self.input.as_bytes())?
        };
        ServerAction::action(self.name, &input, self.search.then_some("search"))
    }
}

#[derive(Default)]
pub(crate) struct ServerCalls {
    calls: std::collections::BTreeMap<CallId, Option<ServerAction>>,
    pending: usize,
}

impl ServerCalls {
    pub(super) fn start(&mut self, id: &str, action: Option<ServerAction>) -> Result<()> {
        let kind = action.context("unsupported server tool call")?;
        ensure!(
            self.pending < 128
                && self.calls.len() < 1024
                && self.calls.insert(CallId::parse(id)?, Some(kind)).is_none(),
            "invalid upstream server tool call"
        );
        self.pending += 1;
        Ok(())
    }

    fn complete(&mut self, block: &Value, expected: ServerAction) -> Result<()> {
        let id = CallId::parse(super::text(block, "tool_use_id")?)?;
        ensure!(
            self.calls.get_mut(&id).and_then(Option::take) == Some(expected),
            "mismatched upstream server tool result"
        );
        self.pending -= 1;
        Ok(())
    }

    pub(crate) fn block(&mut self, block: &Value) -> Result<bool> {
        match field(block, "type").as_str() {
            Some("server_tool_use") => {
                let id = super::text(block, "id")?;
                self.start(id, ServerAction::block(block))?;
            }
            Some("web_search_tool_result") => {
                self.complete(block, ServerAction::Search)?;
                ensure!(
                    field(block, "content").as_array().is_some_and(|pages| pages
                        .iter()
                        .all(|page| field(page, "type").as_str() == Some("web_search_result"))),
                    "upstream web search failed"
                );
            }
            Some("web_fetch_tool_result") => {
                self.complete(block, ServerAction::Fetch)?;
                ensure!(
                    block.pointer("/content/type").and_then(Value::as_str)
                        == Some("web_fetch_result"),
                    "upstream web fetch failed"
                );
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(crate) fn finish(&self) -> Result<()> {
        ensure!(self.pending == 0, "upstream web search has no result");
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Search {
    Responses,
    Ark,
    Messages,
    Chat,
    OpenRouter,
    Gemini,
}

pub(super) struct WebTool {
    target: Search,
    options: Map,
    required: bool,
}

fn search_tool(from: Format, tool: &Value) -> bool {
    let kind = field(tool, "type").as_str();
    match from {
        Format::Messages => matches!(kind, Some("web_search_20250305" | "web_search_20260209")),
        Format::Gemini => tool.get("googleSearch").is_some() || tool.get("google_search").is_some(),
        Format::Chat | Format::Responses => {
            matches!(kind, Some("web_search" | "web_search_preview"))
        }
    }
}

pub(crate) fn may_search(format: Format, bytes: &[u8]) -> bool {
    let has = |needle: &[u8]| memchr::memmem::find(bytes, needle).is_some();
    if format == Format::Gemini {
        has(b"googleSearch") || has(b"google_search") || has(b"\\u")
    } else {
        has(b"web_search") || has(b"\\u")
    }
}

pub(super) fn domain_filter(options: &mut Map) -> Result<()> {
    if let Some(mut filters) = options.remove("filters") {
        keys(&filters, &["allowed_domains"])?;
        let domains = filters
            .as_object_mut()
            .and_then(|m| m.remove("allowed_domains"))
            .context("missing allowed domains")?;
        ensure!(
            options.insert("allowed_domains".into(), domains).is_none(),
            "conflicting domain filters"
        );
    }
    Ok(())
}

impl Search {
    pub(super) fn extract(self, from: Format, request: &mut Value) -> Result<Option<WebTool>> {
        let Some((mut options, required)) = self.take(from, request)? else {
            return Ok(None);
        };
        self.adapt_options(from, &mut options)?;
        Ok(Some(WebTool {
            target: self,
            options,
            required,
        }))
    }

    pub(super) fn take(self, from: Format, request: &mut Value) -> Result<Option<(Map, bool)>> {
        let fields = request.as_object_mut().context("expected a JSON object")?;
        let mut options = if from == Format::Chat {
            fields.remove("web_search_options").filter(|v| !v.is_null())
        } else {
            None
        };
        if let Some(tools) = fields.get_mut("tools").and_then(Value::as_array_mut)
            && let Some(index) = tools.iter().position(|t| search_tool(from, t))
        {
            ensure!(
                !tools[index + 1..]
                    .iter()
                    .any(|tool| search_tool(from, tool)),
                "multiple hosted search tools"
            );
            let mut tool = tools.remove(index);
            if from == Format::Gemini {
                let map = tool.as_object_mut().context("invalid Google Search tool")?;
                ensure!(
                    map.len() == 1,
                    "cannot combine Google Search and other declarations in one tool"
                );
                tool = map
                    .remove("googleSearch")
                    .or_else(|| map.remove("google_search"))
                    .context("invalid Google Search tool")?;
                keys(&tool, &[])?;
            } else {
                let map = tool.as_object_mut().context("invalid web search tool")?;
                map.remove("type");
                if from == Format::Messages {
                    ensure!(
                        map.remove("name").as_ref().and_then(Value::as_str) == Some("web_search"),
                        "invalid web search tool name"
                    );
                }
            }
            ensure!(
                options.is_none() || tool.as_object().is_some_and(|v| v.is_empty()),
                "conflicting web search options"
            );
            options.get_or_insert(tool);
            if tools.is_empty() {
                fields.remove("tools");
            }
        }
        let Some(Value::Object(options)) = options else {
            ensure!(options.is_none(), "expected web search options object");
            return Ok(None);
        };
        let functions = fields
            .get("tools")
            .and_then(Value::as_array)
            .is_some_and(|v| !v.is_empty());
        if from == Format::Gemini
            && let Some(config) = fields.get("toolConfig").filter(|c| !c.is_null())
        {
            // Gemini's functionCallingConfig controls client functions only.
            // NONE must not disable Google Search, and ANY cannot be satisfied
            // by a server-side search instead of a client function.
            keys(config, &["functionCallingConfig"])?;
            let calling = field(config, "functionCallingConfig");
            keys(calling, &["mode", "allowedFunctionNames"])?;
            let names = field(calling, "allowedFunctionNames");
            match super::text(calling, "mode")? {
                "NONE" | "AUTO" if names.is_null() => {
                    if field(calling, "mode").as_str() == Some("NONE") {
                        if let Some(tools) = fields.get("tools").and_then(Value::as_array) {
                            for tool in tools {
                                super::request::gemini_declarations(tool)?;
                            }
                        }
                        fields.remove("tools");
                    }
                    fields.remove("toolConfig");
                }
                "ANY" if functions => {
                    let name = names
                        .as_array()
                        .filter(|list| list.len() == 1)
                        .and_then(|list| list[0].as_str())
                        .context(
                            "cannot require an unspecified client function alongside Google Search",
                        )?;
                    let mut matches = 0;
                    for tool in fields
                        .get("tools")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        matches += super::request::gemini_declarations(tool)?
                            .iter()
                            .filter(|decl| field(decl, "name").as_str() == Some(name))
                            .count();
                    }
                    ensure!(
                        matches == 1,
                        "Google Search requires an unambiguous declared client function"
                    );
                    // Keep the named function choice for translation. A hosted
                    // tool cannot participate in this turn, including on Codex.
                    return Ok(None);
                }
                _ => bail!("unsupported Google Search function configuration"),
            }
        }
        let mut required = false;
        if let Some(choice) = fields.get("tool_choice").filter(|v| !v.is_null()) {
            let mode = choice.as_str().or_else(|| field(choice, "type").as_str());
            let specific = matches!(mode, Some("web_search" | "web_search_preview"))
                || from == Format::Messages
                    && mode == Some("tool")
                    && field(choice, "name").as_str() == Some("web_search");
            if mode == Some("none") {
                if !functions {
                    fields.remove("tool_choice");
                    fields.remove("parallel_tool_calls");
                }
                return Ok(None);
            }
            if !specific && matches!(mode, Some("function" | "tool")) {
                ensure!(functions, "missing requested client function");
                // A forced client function excludes hosted calls on this turn.
                return Ok(None);
            }
            required = specific || !functions && matches!(mode, Some("required" | "any"));
            if !required && matches!(mode, Some("required" | "any")) {
                ensure!(
                    matches!(self, Self::Messages | Self::Responses | Self::Ark),
                    "cannot preserve required tool choice with web search"
                );
            }
            if required || !functions && mode == Some("auto") {
                fields.remove("tool_choice");
            }
        }
        if !functions && !matches!(self, Self::Messages | Self::Responses | Self::Ark) {
            fields.remove("parallel_tool_calls");
        }
        Ok(Some((options, required)))
    }

    fn adapt_options(self, from: Format, options: &mut Map) -> Result<()> {
        if let Some(access) = options.remove("external_web_access") {
            ensure!(
                access.as_bool() == Some(true),
                "cannot translate offline-only web search"
            );
        }
        if let Some(size) = options.get("search_context_size") {
            ensure!(
                matches!(size.as_str(), Some("low" | "medium" | "high")),
                "invalid search context size"
            );
            if !matches!(self, Self::Chat | Self::Responses) {
                options.remove("search_context_size");
            }
        }
        ensure!(
            self == Self::Messages || !options.contains_key("filters"),
            "destination cannot restrict web search domains"
        );
        domain_filter(options)?;
        if let Some(domains) = options.get("allowed_domains") {
            ensure!(domains.is_array(), "expected allowed domains");
            if self == Self::Responses {
                let mut filters = Map::new();
                filters.insert(
                    "allowed_domains".into(),
                    options.remove("allowed_domains").unwrap(),
                );
                options.insert("filters".into(), Value::Object(filters));
            }
        }
        if let Some(location) = options.get_mut("user_location") {
            ensure!(
                field(location, "type").as_str() == Some("approximate"),
                "unsupported search location"
            );
            if from == Format::Chat {
                keys(location, &["type", "approximate"])?;
                let Value::Object(mut approx) = location
                    .as_object_mut()
                    .unwrap()
                    .remove("approximate")
                    .context("missing approximate location")?
                else {
                    bail!("invalid approximate location")
                };
                ensure!(
                    approx.insert("type".into(), "approximate".into()).is_none(),
                    "conflicting search location type"
                );
                *location = Value::Object(approx);
            }
            keys(location, &["type", "city", "country", "region", "timezone"])?;
            if self == Self::Chat {
                location.as_object_mut().unwrap().remove("type");
                *location = json!({"type":"approximate","approximate":location});
            }
            if self == Self::Ark {
                // Ark accepts the same approximate location as a native
                // Responses request, except for the optional timezone hint.
                location.as_object_mut().unwrap().remove("timezone");
            }
        }
        let supported: &[&str] = match self {
            Self::Responses => &["user_location", "search_context_size", "filters"],
            Self::Ark => &["user_location"],
            Self::Chat => &["user_location", "search_context_size"],
            Self::Messages => &["user_location", "allowed_domains"],
            Self::OpenRouter | Self::Gemini => &[],
        };
        for key in options.keys() {
            ensure!(
                supported.contains(&key),
                "cannot translate web search setting {key}"
            );
        }
        Ok(())
    }
}

impl WebTool {
    pub(super) fn write(self, out: &mut Map) -> Result<()> {
        let Self {
            target,
            mut options,
            required,
        } = self;
        if required {
            let choice = match target {
                Search::Messages => json!({"type":"tool","name":"web_search"}),
                Search::Responses | Search::Ark => json!({"type":"web_search"}),
                _ => bail!("destination cannot force a web search"),
            };
            out.insert("tool_choice".into(), choice);
        }
        match target {
            Search::Chat => {
                out.insert("web_search_options".into(), Value::Object(options));
                return Ok(());
            }
            Search::OpenRouter => {
                out.insert("plugins".into(), json!([{"id":"web"}]));
                return Ok(());
            }
            Search::Messages => {
                options.insert("type".into(), "web_search_20250305".into());
                options.insert("name".into(), "web_search".into());
            }
            Search::Responses | Search::Ark => {
                options.insert("type".into(), "web_search".into());
            }
            Search::Gemini => {
                options.insert("googleSearch".into(), json!({}));
            }
        }
        let tool = Value::Object(options);
        if let Some(tools) = out.get_mut("tools").and_then(Value::as_array_mut) {
            tools.push(tool);
        } else {
            out.insert("tools".into(), Value::Array(vec![tool]));
        }
        Ok(())
    }
}
