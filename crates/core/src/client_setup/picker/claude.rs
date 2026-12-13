//! Claude Code reads the process override first, then the model-specific
//! setting. Only older Claude models and other vendors read the global level.
use super::{Catalog, connected};
use anyhow::{Context, Result};
use nextjson::{Value, json};
use regex::Regex;
use std::sync::LazyLock;

const OVERRIDE: &str = "CLAUDE_CODE_EFFORT_LEVEL";
const DISABLED: &str = "CLAUDE_CODE_DISABLE_THINKING";
const LEVEL: &str = "effortLevel";

fn family(id: &str) -> Option<String> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)claude-(opus|sonnet|haiku|fable)-([0-9]+)(?:[-.]([0-9]{1,2}))?(?:[^0-9]|$)",
        )
        .unwrap()
    });
    let parts = NAME.captures(id)?;
    let mut name = format!("claude-{}-{}", parts[1].to_ascii_lowercase(), &parts[2]);
    if let Some(minor) = parts.get(3) {
        name.push('-');
        name.push_str(minor.as_str());
    }
    Some(name)
}

fn global(name: Option<&str>) -> bool {
    matches!(
        name,
        None | Some(
            "claude-opus-4"
                | "claude-sonnet-4"
                | "claude-opus-4-5"
                | "claude-sonnet-4-5"
                | "claude-haiku-4-5"
                | "claude-opus-4-6"
                | "claude-sonnet-4-6"
                | "claude-opus-4-7"
                | "claude-opus-4-8"
                | "claude-opus-5"
                | "claude-sonnet-5"
                | "claude-fable-5"
                | "claude-fable-5-1"
        )
    )
}

fn text<'a>(doc: &'a Value, key: &str) -> Result<Option<&'a str>> {
    doc.get(key)
        .map(|v| v.as_str().context("invalid Claude Code effort"))
        .transpose()
}

struct Menu<'a> {
    name: Option<String>,
    levels: Vec<&'static str>,
    selected: Option<&'a str>,
}

impl Menu<'_> {
    // Claude Code floors a saved preference to a supported level. The
    // gateway enumerates levels in ascending order, including sparse menus.
    fn effective(&self) -> Result<Option<&'static str>> {
        let Some(requested) = self.selected else {
            return Ok(None);
        };
        if self.levels.is_empty() {
            return Ok(None);
        }
        connected(matches!(
            requested,
            "low" | "medium" | "high" | "xhigh" | "max"
        ))?;
        let rank = crate::config::effort::rank(requested);
        Ok(self
            .levels
            .iter()
            .copied()
            .rev()
            .find(|level| crate::config::effort::rank(level) <= rank)
            .or_else(|| self.levels.first().copied()))
    }
}

fn menu<'a>(doc: &'a Value, catalog: &Catalog, id: &str) -> Result<Menu<'a>> {
    let env = doc.get("env").context("missing Claude Code environment")?;
    connected(env.as_object().is_some_and(|map| {
        map.keys().all(|key| {
            [OVERRIDE, DISABLED]
                .iter()
                .all(|&k| key == k || !key.eq_ignore_ascii_case(k))
        })
    }))?;
    let name = family(id);
    let custom = text(env, OVERRIDE)?;
    // The translation profile deliberately disables thinking. Keep that
    // policy and any user-managed environment override intact.
    if text(env, DISABLED)?.is_some_and(|v| !matches!(v, "0" | "false" | ""))
        || custom == Some("auto")
    {
        return Ok(Menu {
            name,
            levels: Vec::new(),
            selected: None,
        });
    }
    let settings = doc.get("modelSettings");
    connected(settings.is_none_or(Value::is_object))?;
    let row = name.as_ref().and_then(|key| settings?.get(key));
    connected(row.is_none_or(Value::is_object))?;
    let own = row.map(|v| text(v, LEVEL)).transpose()?.flatten();
    let top = if global(name.as_deref()) {
        text(doc, LEVEL)?
    } else {
        None
    };
    let selected = [custom, own, top]
        .into_iter()
        .flatten()
        .find(|v| !v.is_empty() && *v != "auto");
    let ceiling = row
        .map(|v| text(v, "maxEffortLevel"))
        .transpose()?
        .flatten()
        .map(|v| crate::config::effort::rank(v).context("invalid Claude Code effort limit"))
        .transpose()?;
    let info = catalog.get(id).copied().unwrap_or_default();
    // A setting for other models is dormant on clients that cannot send it.
    // In particular, keep it when switching to a legacy or translated model.
    if !info.messages_natively()
        || matches!(
            name.as_deref(),
            Some("claude-haiku-4-5" | "claude-sonnet-4-5" | "claude-opus-4" | "claude-sonnet-4")
        )
        || name.is_none() && id.to_ascii_lowercase().contains("claude-3")
    {
        return Ok(Menu {
            name,
            levels: Vec::new(),
            selected: None,
        });
    }
    let levels: Vec<_> = info
        .effort_levels()
        .filter(|level| {
            if !matches!(*level, "low" | "medium" | "high" | "xhigh" | "max")
                || ceiling.is_some_and(|limit| {
                    crate::config::effort::rank(level).is_none_or(|v| v > limit)
                })
            {
                return false;
            }
            match name.as_deref() {
                Some("claude-opus-4-5") => matches!(*level, "low" | "medium" | "high"),
                Some("claude-opus-4-6" | "claude-sonnet-4-6") => *level != "xhigh",
                _ => true,
            }
        })
        .collect();
    Ok(Menu {
        name,
        selected: if levels.is_empty() { None } else { selected },
        levels,
    })
}

pub(super) fn selection(
    doc: &Value,
    catalog: &Catalog,
    current: &str,
    request: Option<(&str, Option<&str>)>,
) -> Result<(Option<String>, Option<Value>)> {
    let active = menu(doc, catalog, current)?;
    let effective = active.effective()?;
    let effort = (!active.levels.is_empty()).then(|| effective.unwrap_or_default().into());
    let Some((id, wanted)) = request else {
        return Ok((effort, None));
    };
    let target = menu(doc, catalog, id)?;
    let mut updated = doc.clone();
    let root = updated.as_object_mut().unwrap();
    root.insert("model".into(), json!(id));
    let level = match wanted {
        Some(level) => level,
        None => target.effective()?.unwrap_or_default(),
    };
    connected(level.is_empty() || target.levels.contains(&level))?;
    if target.selected.unwrap_or_default() == level {
        return Ok((effort, Some(updated)));
    }
    let env = root
        .get_mut("env")
        .and_then(Value::as_object_mut)
        .context("invalid Claude Code environment")?;
    connected(
        env.get(OVERRIDE)
            .is_none_or(|value| value.as_str() == Some("max")),
    )?;
    if level == "max" {
        env.insert(OVERRIDE.into(), json!(level));
    } else {
        env.remove(OVERRIDE);
        // Older clients mirrored the per-model choice at the top level.
        // Clear that copy on reset, leaving a different global preference alone.
        let mirrored = level.is_empty()
            && target.name.as_deref().is_some_and(|name| {
                let own = doc
                    .get("modelSettings")
                    .and_then(|rows| rows.get(name))
                    .and_then(|row| row.get(LEVEL));
                own.is_some() && own == doc.get(LEVEL)
            });
        if global(target.name.as_deref()) || mirrored {
            if level.is_empty() {
                root.remove(LEVEL);
            } else {
                root.insert(LEVEL.into(), json!(level));
            }
        }
        if let Some(name) = target.name {
            if level.is_empty() {
                if let Some(row) = root
                    .get_mut("modelSettings")
                    .and_then(|v| v.get_mut(&name))
                    .and_then(Value::as_object_mut)
                {
                    row.remove(LEVEL);
                }
            } else {
                if !root.contains_key("modelSettings") {
                    root.insert("modelSettings".into(), json!({}));
                }
                let rows = root
                    .get_mut("modelSettings")
                    .and_then(Value::as_object_mut)
                    .unwrap();
                if !rows.contains_key(&name) {
                    rows.insert(name.clone(), json!({}));
                }
                rows.get_mut(&name)
                    .and_then(Value::as_object_mut)
                    .unwrap()
                    .insert(LEVEL.into(), json!(level));
            }
        }
    }
    Ok((effort, Some(updated)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, gateway::native_protocols};

    #[test]
    fn claude_reset_respects_other_models_limits_and_translation() -> Result<()> {
        let cfg = Config::parse(
            r#"{"providers":[
            {"id":"p","models":["claude-opus-5.5","claude-sonnet-4-5","claude-opus-4-6"],"endpoints":{"anthropic":"https://relay.example"},
             "model_reasoning_levels":{"claude-opus-5.5":["low","medium","high","max"],"claude-opus-4-6":["low","high","xhigh","max"]}},
            {"id":"q","models":["chat"],"endpoints":{"chat":"https://relay.example/v1"},"model_reasoning_levels":{"chat":["low","high"]}}
        ]}"#,
        )?;
        let catalog = native_protocols(&cfg, &cfg.resolved_groups())?;
        let model = "p/claude-opus-5.5";
        let older = "p/claude-sonnet-4-5";
        let switch = |doc: &Value, id: &str, wanted: Option<&str>| -> Result<Value> {
            Ok(selection(
                doc,
                &catalog,
                doc["model"].as_str().unwrap(),
                Some((id, wanted)),
            )?
            .1
            .unwrap())
        };
        let doc = json!({"model":model,"env":{},"effortLevel":"low","modelSettings":{"claude-opus-5-5":{"effortLevel":"medium","maxEffortLevel":"high"},"unrelated":{"effortLevel":"high"}}});
        assert!(switch(&doc, model, Some("max")).is_err());
        let reset = switch(&doc, model, Some(""))?;
        assert_eq!(reset["effortLevel"], json!("low"));
        assert_eq!(
            reset["modelSettings"]["claude-opus-5-5"],
            json!({"maxEffortLevel":"high"})
        );
        assert_eq!(
            reset["modelSettings"]["unrelated"],
            doc["modelSettings"]["unrelated"]
        );
        assert_eq!(switch(&reset, model, Some(""))?, reset);
        let mirror = switch(&doc, model, Some("low"))?;
        assert!(switch(&mirror, model, Some(""))?.get(LEVEL).is_none());
        let dormant = switch(&doc, older, None)?;
        assert_eq!(dormant[LEVEL], doc[LEVEL]);
        assert!(selection(&dormant, &catalog, older, None)?.0.is_none());
        assert_eq!(switch(&dormant, model, None)?, doc);
        assert!(switch(&doc, "q/chat", Some("high")).is_err());
        assert!(switch(&doc, "p/claude-opus-4-6", Some("xhigh")).is_err());
        let opus = "p/claude-opus-4-6";
        let sparse = json!({"model":model,"env":{},"effortLevel":"medium"});
        let fitted = switch(&sparse, opus, None)?;
        assert_eq!(
            fitted["modelSettings"]["claude-opus-4-6"][LEVEL],
            json!("low")
        );
        let clamped = json!({"model":opus,"env":{},"effortLevel":"xhigh"});
        assert_eq!(
            selection(&clamped, &catalog, opus, None)?.0.as_deref(),
            Some("high")
        );
        assert_eq!(switch(&clamped, opus, None)?[LEVEL], json!("high"));
        let unsupported = json!({"model":opus,"env":{},"effortLevel":"unknown"});
        assert!(selection(&unsupported, &catalog, opus, None).is_err());
        for env in [
            json!({"CLAUDE_CODE_EFFORT_LEVEL":"medium"}),
            json!({"CLAUDE_CODE_DISABLE_THINKING":"1"}),
            json!({"CLAUDE_CODE_EFFORT_LEVEL":"auto"}),
        ] {
            let mut custom = doc.clone();
            *custom.get_mut("env").unwrap() = env;
            assert!(switch(&custom, model, Some("high")).is_err());
            assert_eq!(switch(&custom, older, None)?["env"], custom["env"]);
        }
        Ok(())
    }
}
