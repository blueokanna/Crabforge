use crate::{
    config::effort::{fitted, rank},
    translate::Format,
};
use bytes::Bytes;
use nextjson::{Value, json};

mod gemini;
mod translation;
pub(super) use gemini::thinking as gemini_thinking;
pub(super) use translation::{apply as translate, selector};

// Account eligibility can depend on the exact selector before a candidate
// is dispatched. Parse the original protocol at most once, only for families.
pub(super) struct Requested<'a> {
    input: &'a [u8],
    format: Option<Format>,
    level: std::sync::OnceLock<Option<String>>,
}

impl<'a> Requested<'a> {
    pub(super) fn new(input: &'a [u8], format: Option<Format>) -> Self {
        Self {
            input,
            format,
            level: Default::default(),
        }
    }

    pub(super) fn get(&self) -> Option<&str> {
        self.level
            .get_or_init(|| requested(self.format?, self.input))
            .as_deref()
    }

    pub(super) fn selector<'p>(
        &self,
        provider: &'p crate::config::Provider,
        model: &'p str,
        rule: Option<&str>,
    ) -> Option<&'p str> {
        self.format?;
        provider.model_variants.get(model)?;
        let level = self
            .get()
            .map(|l| if l == "none" { l } else { rule.unwrap_or(l) });
        Some(provider.sent_id(model, level))
    }
}

fn budget_level(n: i64) -> Option<&'static str> {
    Some(match n {
        -1 => "medium",
        0 => "none",
        1..=4096 => "low",
        4097..=10_000 => "medium",
        10_001..=24_000 => "high",
        24_001.. => "xhigh",
        _ => return None,
    })
}

// Read just the effort controls. Forwarded conversations can include very
// large media and tool arrays that don't need another materialized JSON tree.
pub(super) fn requested(format: Format, bytes: &[u8]) -> Option<String> {
    #[derive(nextjson::NsonDeserialize)]
    struct Request {
        reasoning_effort: Option<String>,
        reasoning: Option<Reasoning>,
        output_config: Option<Reasoning>,
        thinking: Option<Thinking>,
        #[njson(alias = "generationConfig")]
        generation_config: Option<Generation>,
    }
    #[derive(nextjson::NsonDeserialize)]
    struct Reasoning {
        effort: Option<String>,
    }
    #[derive(nextjson::NsonDeserialize)]
    struct Thinking {
        #[njson(rename = "type")]
        kind: Option<String>,
        budget_tokens: Option<i64>,
    }
    #[derive(nextjson::NsonDeserialize)]
    struct Generation {
        #[njson(alias = "thinkingConfig")]
        thinking_config: Option<Gemini>,
    }
    #[derive(nextjson::NsonDeserialize)]
    struct Gemini {
        #[njson(alias = "thinkingLevel")]
        thinking_level: Option<String>,
        #[njson(alias = "thinkingBudget")]
        thinking_budget: Option<i64>,
    }
    let r: Request = nextjson::from_slice(bytes).ok()?;
    let mut level = match format {
        Format::Chat => r.reasoning_effort,
        Format::Responses => r.reasoning?.effort,
        Format::Messages => {
            let kind = r.thinking.as_ref().and_then(|t| t.kind.as_deref());
            if kind == Some("disabled") {
                return Some("none".into());
            }
            r.output_config
                .and_then(|o| o.effort)
                .or_else(|| {
                    r.thinking
                        .as_ref()?
                        .budget_tokens
                        .and_then(budget_level)
                        .map(str::to_owned)
                })
                .or_else(|| (kind == Some("adaptive")).then(|| "high".into()))
        }
        Format::Gemini => {
            let g = r.generation_config?.thinking_config?;
            g.thinking_level
                .or_else(|| g.thinking_budget.and_then(budget_level).map(str::to_owned))
        }
    }?;
    level.make_ascii_lowercase();
    if level == "off" {
        return Some("none".into());
    }
    rank(&level).map(|_| level)
}

pub(super) fn subscription<'a>(
    requested: &'a str,
    rule: Option<&str>,
    levels: &'a [String],
) -> Option<&'a str> {
    if matches!(requested, "off" | "none") {
        return (levels.is_empty() || levels.iter().any(|level| level == "none")).then_some("none");
    }
    levels
        .iter()
        .find(|level| level.as_str() == rule.unwrap_or(requested))
        .map(String::as_str)
        .or_else(|| fitted(rule.unwrap_or(requested), levels.iter().map(String::as_str)))
        .or_else(|| (levels.is_empty() && rank(requested).is_some()).then_some(requested))
}

/// An effort selected in the model picker is part of the incoming request.
/// Apply it before group rules so translation and every fallback see it.
pub(super) fn with_level(format: Format, bytes: &[u8], level: &str) -> Option<Bytes> {
    fn object<'a>(parent: &'a mut nextjson::Map, name: &str) -> Option<&'a mut nextjson::Map> {
        if parent.get(name).is_none_or(Value::is_null) {
            parent.insert(name.into(), json!({}));
        }
        parent.get_mut(name)?.as_object_mut()
    }
    let mut body: Value = nextjson::from_slice(bytes).ok()?;
    let root = body.as_object_mut()?;
    match format {
        Format::Chat => {
            root.insert("reasoning_effort".into(), level.into());
        }
        Format::Responses => {
            object(root, "reasoning")?.insert("effort".into(), level.into());
        }
        Format::Messages => {
            object(root, "output_config")?.insert("effort".into(), level.into());
            root.insert("thinking".into(), json!({"type":"adaptive"}));
        }
        Format::Gemini => {
            let key = if root.contains_key("generation_config") {
                "generation_config"
            } else {
                "generationConfig"
            };
            let config = object(root, key)?;
            let key = if config.contains_key("thinking_config") {
                "thinking_config"
            } else {
                "thinkingConfig"
            };
            let thinking = object(config, key)?;
            for field in [
                "thinking_budget",
                "thinkingBudget",
                "thinking_level",
                "thinkingLevel",
            ] {
                thinking.remove(field);
            }
            let key = if key == "thinking_config" {
                "thinking_level"
            } else {
                "thinkingLevel"
            };
            thinking.insert(key.into(), level.to_ascii_uppercase().into());
        }
    }
    Some(nextjson::to_vec(&body).ok()?.into())
}

pub(super) fn rewrite(
    format: Format,
    bytes: &[u8],
    model: &str,
    rewrite_model: bool,
    requested: &str,
    levels: &[String],
) -> Option<Bytes> {
    let target = match format {
        Format::Gemini => requested,
        _ => fitted(requested, levels.iter().map(String::as_str))?,
    };
    let mut body: Value = nextjson::from_slice(bytes).ok()?;
    match format {
        Format::Chat => {
            let current = body.get("reasoning_effort")?.as_str()?;
            if !changes(current, target) {
                return None;
            }
            body.as_object_mut()?
                .insert("reasoning_effort".into(), target.into());
        }
        Format::Responses => {
            let reasoning = body.get_mut("reasoning")?.as_object_mut()?;
            if !changes(reasoning.get("effort")?.as_str()?, target) {
                return None;
            }
            reasoning.insert("effort".into(), target.into());
        }
        Format::Messages => messages(&mut body, target)?,
        Format::Gemini => gemini::rewrite(&mut body, model, target, levels)?,
    }
    if rewrite_model {
        body.as_object_mut()?.insert("model".into(), model.into());
    }
    Some(nextjson::to_vec(&body).ok()?.into())
}

fn changes(current: &str, target: &str) -> bool {
    let current = current.trim();
    !current.is_empty()
        && !current.eq_ignore_ascii_case("none")
        && !current.eq_ignore_ascii_case("off")
        && current != target
}

fn messages(body: &mut Value, target: &str) -> Option<()> {
    let adaptive = match body.pointer("/thinking/type")?.as_str()? {
        "adaptive" => true,
        "enabled" => false,
        _ => return None,
    };
    if !adaptive {
        let max = body.get("max_tokens").and_then(Value::as_u64).unwrap_or(0);
        let budget = budget(target)?;
        let budget = if max > 0 { budget.min(max - 1) } else { budget };
        if budget < 1024 {
            return None;
        }
        body.get_mut("thinking")?
            .as_object_mut()?
            .insert("budget_tokens".into(), budget.into());
    }
    if adaptive
        || body
            .pointer("/output_config/effort")
            .is_some_and(|value| !value.is_null())
    {
        if body.get("output_config").is_none_or(Value::is_null) {
            body.as_object_mut()?
                .insert("output_config".into(), json!({}));
        }
        body.get_mut("output_config")?
            .as_object_mut()?
            .insert("effort".into(), target.into());
    }
    Some(())
}

fn budget(level: &str) -> Option<u64> {
    Some(match rank(level)? {
        1 | 2 => 4096,
        3 => 10_000,
        4 => 24_000,
        5..=7 => 32_000,
        _ => return None,
    })
}
