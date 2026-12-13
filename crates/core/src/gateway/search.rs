//! Native search options depend on the selected HTTP endpoint. Only edit this
//! candidate's request so a fallback can use the original tool definition.
use super::Api;
use crate::translate::Search;
use bytes::Bytes;
use nextjson::{Decoder, Value};
use url::Url;

pub(super) mod deepseek;
pub(super) mod messages;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Adapter {
    Ark,
    OpenRouter,
    DeepSeek,
    DeferredTools,
}

impl Adapter {
    pub(super) fn at(api: Api<'_>, url: &Url) -> Option<Self> {
        if url.scheme() != "https" || url.port().is_some() {
            return None;
        }
        match (api, url.host_str()?, url.path()) {
            (Api::Messages("messages"), "api.deepseek.com", "/anthropic/v1/messages") => {
                Some(Self::DeepSeek)
            }
            (Api::Messages("messages"), _, "/coding/v1/messages")
                if crate::config::kimi_code(url) =>
            {
                Some(Self::DeferredTools)
            }
            (
                Api::Responses("responses"),
                "ark.cn-beijing.volces.com",
                "/api/v3/responses" | "/api/coding/v3/responses" | "/api/plan/v3/responses",
            ) => Some(Self::Ark),
            (Api::Chat("chat/completions"), "openrouter.ai", "/api/v1/chat/completions") => {
                Some(Self::OpenRouter)
            }
            _ => None,
        }
    }
}

fn family(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix).is_some_and(|tail| {
        tail.is_empty()
            || tail.starts_with('-')
            || tail
                .strip_prefix('.')
                .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
    })
}

pub(super) fn chat_search_model(id: &str) -> bool {
    id.starts_with("gpt-") && id.contains("-search")
}

// Both MCP discovery and cross-protocol translation use the resolved wire
// protocol. Keep vendor-specific adapters ahead of relay declarations.
pub(super) fn capability(
    p: &crate::config::Provider,
    api: Api<'_>,
    url: &Url,
    id: &str,
) -> Option<Search> {
    if p.remote_gateway {
        return None;
    }
    hosted(api, url, id).or_else(|| declared(p, api))
}

pub(super) fn declared(p: &crate::config::Provider, api: Api<'_>) -> Option<Search> {
    match api {
        Api::Messages("messages") if p.searches && !p.endpoints.anthropic.is_empty() => {
            Some(Search::Messages)
        }
        Api::Responses("responses") if p.searches && !p.endpoints.responses.is_empty() => {
            Some(Search::Responses)
        }
        _ => None,
    }
}

pub(super) fn hosted(api: Api<'_>, url: &Url, id: &str) -> Option<Search> {
    if url.scheme() != "https" || url.port().is_some() {
        return None;
    }
    let is = |prefix: &str| family(id, prefix);
    let excludes = |words: &[&str]| !words.iter().any(|s| id.contains(s));
    match (api, url.host_str()?) {
        (Api::Chat("chat/completions"), "api.openai.com") if chat_search_model(id) => {
            Some(Search::Chat)
        }
        (Api::Chat("chat/completions"), "openrouter.ai") if Adapter::at(api, url).is_some() => {
            Some(Search::OpenRouter)
        }
        (Api::Responses("responses"), host) => match host {
            "api.openai.com"
                if ["gpt-4.1", "gpt-4o", "gpt-5", "gpt-6"].into_iter().any(is)
                    && excludes(&[
                        "-search",
                        "-audio",
                        "-realtime",
                        "-transcribe",
                        "-tts",
                        "-nano",
                        "-image",
                    ]) =>
            {
                Some(Search::Responses)
            }
            "api.x.ai" if is("grok-4") || is("grok-5") => Some(Search::Responses),
            "api.commandcode.ai"
                if matches!(
                    id,
                    "gpt-6-luna"
                        | "gpt-5.6-sol"
                        | "gpt-5.6-luna"
                        | "meta/muse-spark-1.2"
                        | "meta/muse-spark-1.2-contributor"
                        | "meta/muse-spark-1.3"
                        | "meta/muse-spark-1.3-contributor"
                        | "xai/grok-4.5"
                        | "xai/grok-4.6"
                        | "xai/grok-4.7"
                ) =>
            {
                Some(Search::Responses)
            }
            "api.deepseek.com" if deepseek(id) => Some(Search::Responses),
            "open.bigmodel.cn" | "api.z.ai" if url.path() == "/api/v1/responses" && is("glm-5") => {
                Some(Search::Responses)
            }
            "ark.cn-beijing.volces.com"
                if Adapter::at(api, url).is_some()
                    && (id == "ark-code-latest"
                        || [
                            "doubao-seed",
                            "deepseek-v4",
                            "glm-5",
                            "kimi-k2",
                            "kimi-k3",
                            "minimax-m3",
                        ]
                        .into_iter()
                        .any(is)) =>
            {
                Some(Search::Ark)
            }
            _ => None,
        },
        (Api::Messages("messages"), "api.commandcode.ai")
            if matches!(id, "claude-sonnet-5-5" | "claude-haiku-5-5") =>
        {
            Some(Search::Messages)
        }
        (Api::Messages("messages"), "api.anthropic.com")
            if [
                "claude-sonnet-4",
                "claude-opus-4",
                "claude-haiku-4",
                "claude-opus-5",
                "claude-sonnet-5",
            ]
            .into_iter()
            .any(is) =>
        {
            Some(Search::Messages)
        }
        (Api::Messages("messages"), "api.deepseek.com")
            if deepseek(id) && Adapter::at(api, url).is_some() =>
        {
            Some(Search::Messages)
        }
        (
            Api::Gemini("generateContent" | "streamGenerateContent"),
            "generativelanguage.googleapis.com",
        ) => {
            let id = id.trim_start_matches("models/");
            ((family(id, "gemini-2") || family(id, "gemini-3"))
                && excludes(&["image", "audio", "tts", "live", "embedding", "robotics"]))
            .then_some(Search::Gemini)
        }
        _ => None,
    }
}

fn deepseek(id: &str) -> bool {
    family(id, "deepseek-v4") || matches!(id, "deepseek-flash" | "deepseek-pro")
}

#[derive(nextjson::NsonDeserialize)]
struct Tool {
    #[njson(rename = "type")]
    kind: String,
}

fn unsupported(value: &Value, filter_results: bool) -> Option<&'static str> {
    if value
        .get("external_web_access")
        .is_some_and(|access| access.as_bool() != Some(true))
    {
        return Some("destination cannot preserve offline-only web search");
    }
    if !filter_results
        && [
            "filters",
            "allowed_domains",
            "blocked_domains",
            "excluded_domains",
        ]
        .iter()
        .any(|key| value.get(key).is_some())
    {
        return Some("destination cannot restrict web search domains");
    }
    None
}

fn tool(
    adapter: Adapter,
    raw: &[u8],
    filter_results: bool,
    rejection: &mut Option<&'static str>,
) -> Option<Vec<u8>> {
    if !raw.trim_ascii_start().starts_with(b"{") {
        return None;
    }
    let Tool { kind } = nextjson::from_slice(raw).ok()?;
    if !matches!(kind.as_str(), "web_search" | "web_search_preview") {
        return None;
    }
    let Some(mut value) = crate::json::bounded_value(raw) else {
        *rejection = Some("invalid web search tool");
        return None;
    };
    *rejection = rejection.or_else(|| unsupported(&value, filter_results));
    if adapter == Adapter::OpenRouter {
        return Some(Vec::new());
    }
    let fields = value.as_object_mut()?;
    let mut changed = kind != "web_search";
    let count = fields.len();
    fields.retain(|key, item| match key {
        "type" | "sources" | "limit" | "max_keyword" => true,
        "user_location" => {
            let Some(location) = item.as_object_mut() else {
                return false;
            };
            let len = location.len();
            location.retain(|name, _| matches!(name, "type" | "country" | "region" | "city"));
            changed |= location.len() != len;
            true
        }
        _ => false,
    });
    if !changed && fields.len() == count {
        return None;
    }
    fields.insert("type".into(), "web_search".into());
    nextjson::to_vec(&value).ok()
}

// Allocate an array only after the first change. A large client schema is
// copied verbatim and an unchanged array requires no list of element offsets.
fn edit_array(raw: &[u8], mut edit: impl FnMut(&[u8]) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let mut d = Decoder::new(raw);
    d.begin_array().ok()?;
    let mut out = None;
    while d.array_has_more().ok()? {
        let start = d.save().pos();
        d.skip_value().ok()?;
        let original = &raw[start..d.save().pos()];
        let edit = edit(original);
        if edit.is_some() && out.is_none() {
            let before = raw[..start].trim_ascii();
            out = Some(before.strip_suffix(b",").unwrap_or(before).to_vec());
        }
        let item = edit.as_deref().unwrap_or(original);
        if let Some(array) = &mut out
            && !item.is_empty()
        {
            if array.len() > 1 {
                array.push(b',');
            }
            array.extend_from_slice(item);
        }
        if !d.array_entry_sep().ok()? {
            break;
        }
    }
    d.end_array().ok()?;
    let mut array = out?;
    array.push(b']');
    Some(array)
}

fn ark_include(raw: &[u8]) -> Option<Vec<u8>> {
    let Value::Array(mut values) = crate::json::bounded_value(raw)? else {
        return None;
    };
    let count = values.len();
    if !values.iter().all(Value::is_string) {
        return None;
    }
    values.retain(|v| v.as_str() == Some("reasoning.encrypted_content"));
    if values.len() == count {
        return None;
    }
    nextjson::to_vec(&values).ok()
}

// Preserve the first web plugin's settings and all other plugin bytes.
fn web_plugin(raw: &[u8], enabled: bool) -> Option<std::borrow::Cow<'_, [u8]>> {
    let raw = raw.trim_ascii();
    #[derive(nextjson::NsonDeserialize)]
    struct Plugin {
        id: String,
    }
    if !raw.starts_with(b"[") || !raw.ends_with(b"]") {
        return None;
    }
    let mut found = false;
    let mut valid = true;
    let deduplicated = edit_array(raw, |item| {
        match nextjson::from_slice::<Plugin>(item) {
            Ok(p) if p.id == "web" => {
                if !enabled || found {
                    return Some(Vec::new());
                }
                found = true;
            }
            Ok(p) if !p.id.is_empty() => (),
            _ => valid = false,
        }
        None
    });
    if !valid {
        return None;
    }
    if found || !enabled {
        return Some(deduplicated.map_or(std::borrow::Cow::Borrowed(raw), std::borrow::Cow::Owned));
    }
    let mut out = raw[..raw.len() - 1].to_vec();
    if !out[1..].trim_ascii().is_empty() {
        out.push(b',');
    }
    out.extend_from_slice(br#"{"id":"web"}]"#);
    Some(out.into())
}

impl Adapter {
    // Preserve client schemas and numeric representations. Only decode the
    // search options, never materialize a second tree of conversation data.
    pub(super) fn rewrite(
        self,
        input: &[u8],
        model: Option<&str>,
        filter_results: bool,
    ) -> Option<Result<Bytes, &'static str>> {
        let contains = |s: &[u8]| memchr::memmem::find(input, s).is_some();
        let relevant = match self {
            Self::Ark => contains(b"web_search") || contains(b"\"include\""),
            Self::OpenRouter => {
                contains(b"web_search") || contains(b"\"plugins\"") && contains(b"\"tool_choice\"")
            }
            Self::DeepSeek | Self::DeferredTools => {
                messages::relevant(input, self == Self::DeepSeek)
            }
        };
        if !relevant && !contains(b"\\u") {
            return None;
        }
        let mut d = Decoder::new(input);
        d.begin_object().ok()?;
        let mut edits = Vec::new();
        let mut model_range = None;
        let mut history = None;
        let mut declarations = None;
        let mut plugins = None;
        let mut options = None;
        let mut tool_edit = None;
        let mut include = None;
        let mut rejection = None;
        let mut choice = None;
        let mut parallel = None;
        let mut functions = false;
        loop {
            let member = d.save().pos();
            let Some(key) = d.object_key().ok()? else {
                break;
            };
            let start = d.save().pos();
            d.skip_value().ok()?;
            let end = d.save().pos();
            match (self, key.as_ref()) {
                (_, "model") => model_range = Some(start..end),
                (Self::DeepSeek | Self::DeferredTools, "messages") => history = Some(start..end),
                (Self::DeepSeek | Self::DeferredTools, "tools") => declarations = Some(start..end),
                (Self::Ark | Self::OpenRouter, "tools") => {
                    tool_edit = edit_array(&input[start..end], |item| {
                        let edit = tool(self, item, filter_results, &mut rejection);
                        functions |= edit.is_none();
                        edit
                    })
                    .map(|bytes| (member, start..end, bytes))
                }
                (Self::Ark, "include") => {
                    include =
                        ark_include(&input[start..end]).map(|bytes| (member, start..end, bytes))
                }
                (Self::OpenRouter, "plugins") => plugins = Some((member, start..end)),
                (Self::OpenRouter, "tool_choice") => choice = Some((member, start..end)),
                (Self::OpenRouter, "parallel_tool_calls") => parallel = Some((member, end)),
                (Self::OpenRouter, "web_search_options")
                    if input[start..end].trim_ascii_start().starts_with(b"{") =>
                {
                    let Some(value) = crate::json::bounded_value(&input[start..end]) else {
                        return Some(Err("invalid web search options"));
                    };
                    rejection = rejection.or_else(|| unsupported(&value, filter_results));
                    options = Some((member, end))
                }
                _ => (),
            }
            if !d.object_entry_sep().ok()? {
                break;
            }
        }
        if let Some(error) = rejection {
            return Some(Err(error));
        }
        let range = model_range?;
        if let Some(history) = history {
            messages::normalize(
                input,
                history,
                declarations,
                range.end,
                self == Self::DeepSeek,
                &mut edits,
            )?;
        }
        let remove = |member, end| {
            (
                crate::json::member_range(input, member, end, range.start),
                Vec::new(),
            )
        };
        for (member, field, bytes) in [tool_edit, include].into_iter().flatten() {
            if bytes == b"[]" {
                edits.push(remove(member, field.end));
            } else {
                edits.push((field, bytes));
            }
        }
        if self == Self::OpenRouter {
            let requested = !edits.is_empty() || options.is_some();
            if !requested && plugins.is_none() {
                return None;
            }
            let mut enabled = true;
            if let Some((member, field)) = choice {
                let Some(value) = crate::json::bounded_value(&input[field.clone()]) else {
                    return Some(Err("invalid OpenRouter tool choice"));
                };
                let mode = value
                    .as_str()
                    .or_else(|| value.get("type").and_then(Value::as_str));
                enabled = !matches!(mode, Some("none" | "function"));
                if !requested && enabled {
                    return None;
                }
                if matches!(mode, Some("web_search" | "web_search_preview"))
                    || !functions && mode == Some("required")
                {
                    return Some(Err("OpenRouter cannot force a web search"));
                }
                if !functions && matches!(mode, Some("auto" | "none")) {
                    edits.push(remove(member, field.end));
                }
            }
            if !requested && enabled {
                return None;
            }
            if !functions && let Some((member, end)) = parallel {
                edits.push(remove(member, end));
            }
            if let Some((member, range)) = plugins {
                let Some(bytes) = web_plugin(&input[range.clone()], enabled) else {
                    return Some(Err("invalid OpenRouter plugins"));
                };
                if let std::borrow::Cow::Borrowed(_) = bytes {
                    if !requested {
                        return None;
                    }
                } else if bytes.as_ref() == b"[]" {
                    edits.push(remove(member, range.end));
                } else {
                    edits.push((range, bytes.into_owned()));
                }
            } else if enabled {
                edits.push((
                    range.end..range.end,
                    br#","plugins":[{"id":"web"}]"#.to_vec(),
                ));
            }
            if let Some((member, end)) = options {
                edits.push(remove(member, end));
            }
        }
        if edits.is_empty() {
            return None;
        }
        if let Some(name) = model {
            edits.push((range, nextjson::to_vec(name).ok()?));
        }
        edits.sort_unstable_by_key(|(range, _)| (range.start, range.end));
        let mut out = Vec::with_capacity(input.len());
        let mut pos = 0;
        for (range, bytes) in edits {
            out.extend_from_slice(input.get(pos..range.start)?);
            out.extend_from_slice(&bytes);
            pos = range.end;
        }
        out.extend_from_slice(input.get(pos..)?);
        Some(Ok(out.into()))
    }
}
