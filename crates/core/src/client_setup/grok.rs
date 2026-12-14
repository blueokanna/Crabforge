use super::{GATEWAY_KEY_ENV, ManagedLimits, ModelList, NativeProtocols, gateway_url};
use crate::toml_config::{self, table as section};
use anyhow::{Context, Result, ensure};
use nextjson::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

const THRESHOLD: &str = "auto_compact_threshold_percent";
const WINDOW: &str = "context_window";
pub(super) const EFFORTS: &[&str] = &["none", "minimal", "low", "medium", "high", "xhigh", "max"];
pub(super) const EFFORT: &str = "default_reasoning_effort";

fn number(
    table: &mut Map,
    limits: &mut ManagedLimits,
    id: &str,
    field: &str,
    desired: Option<u32>,
) -> Option<u32> {
    let current = table.get(field);
    let n = current
        .and_then(Value::as_i64)
        .and_then(|n| u32::try_from(n).ok());
    if current.is_some() && n.is_none() || !limits.update(format!("{field}/{id}"), n, desired) {
        return n;
    }
    if let Some(n) = desired {
        table.insert(field.into(), i64::from(n).into());
    } else {
        table.remove(field);
    }
    desired
}

fn percent(window: Option<u32>, compact: Option<u32>, pct: Option<u8>) -> Option<u32> {
    let window = window.filter(|n| *n > 0)?;
    let tokens = compact.unwrap_or(window).min(window);
    let share = u64::from(pct.unwrap_or(100));
    let result = (u64::from(tokens) * share / u64::from(window)).max(1);
    (result < 100).then_some(result as u32)
}

pub(super) fn owned(table: &Map, id: &str) -> bool {
    let string = |key: &str| table.get(key).and_then(Value::as_str);
    string("model") == Some(id)
        && string("env_key") == Some(GATEWAY_KEY_ENV)
        && string("base_url").is_some_and(|u| gateway_url(u, "/agent/grok/v1"))
        && [
            "api_key",
            "model_provider",
            "api_base_url",
            "auth_provider_command",
        ]
        .iter()
        .all(|&field| !table.contains_key(field))
        && super::safe_headers(table.get("extra_headers"))
        && super::safe_headers(table.get("env_http_headers"))
        && table.get("query_params").is_none_or(|params| {
            params.as_object().is_some_and(|values| {
                values.keys().all(|name| {
                    !matches!(
                        name.trim().to_ascii_lowercase().as_str(),
                        "key"
                            | "api_key"
                            | "apikey"
                            | "api-key"
                            | "token"
                            | "access_token"
                            | "authorization"
                    )
                })
            })
        })
}

pub(super) fn check_defaults(doc: &Map) -> Result<()> {
    let models = doc.get("models");
    ensure!(
        super::safe_headers(models.and_then(|v| v.get("extra_headers")))
            && super::safe_headers(models.and_then(|v| v.get("env_http_headers"))),
        "Grok Build global headers conflict with gateway authentication"
    );
    Ok(())
}

pub(super) fn levels(table: &Map, info: NativeProtocols) -> Result<Vec<&'static str>> {
    if table
        .get("supports_reasoning_effort")
        .and_then(Value::as_bool)
        == Some(false)
    {
        return Ok(Vec::new());
    }
    let menu = table
        .get("reasoning_efforts")
        .map(|v| v.as_array().context("invalid Grok effort menu"))
        .transpose()?;
    Ok(info
        .effort_levels()
        .filter(|level| {
            EFFORTS.contains(level)
                && menu.is_some_and(|items| items.iter().any(|v| v.as_str() == Some(*level)))
        })
        .collect())
}

pub(super) fn select(
    doc: &mut Map,
    id: &str,
    menu: &[&str],
    wanted: Option<&str>,
    explicit: bool,
) -> Result<()> {
    // An xAI campaign can replace a default chosen in setup, MCP or sync.
    if explicit {
        section(doc, "features")?.insert("campaigns".into(), false.into());
    }
    let defaults = section(doc, "models")?;
    defaults.insert("default".into(), format!("crabforge/{id}").into());
    let target = match wanted {
        Some("") => None,
        Some(level) => {
            ensure!(
                menu.contains(&level),
                "reasoning effort unavailable for this Grok model"
            );
            Some(level)
        }
        None => {
            let Some(current) = defaults.get(EFFORT) else {
                return Ok(());
            };
            let level = current.as_str().context("invalid Grok effort")?;
            if menu.contains(&level) {
                return Ok(());
            }
            ensure!(EFFORTS.contains(&level), "unknown Grok reasoning effort");
            crate::config::effort::fitted(level, menu.iter().copied())
        }
    };
    if let Some(level) = target {
        defaults.insert(EFFORT.into(), level.into());
    } else {
        defaults.remove(EFFORT);
    }
    Ok(())
}

// Existing ownership receipts hash the TOML assignments without the table heading.
fn fingerprint(table: &Map) -> Result<String> {
    Ok(hex::encode(Sha256::digest(toml_config::fields(table)?)))
}

fn efforts(
    table: &mut Map,
    limits: &mut ManagedLimits,
    id: &str,
    levels: impl Iterator<Item = u8>,
) {
    let field = "reasoning_efforts";
    let mut values = Vec::new();
    let mask = levels
        .filter(|&n| usize::from(n) < EFFORTS.len())
        .fold(0u32, |bits, n| bits | (1 << n));
    for (index, level) in EFFORTS.iter().enumerate() {
        if mask & (1 << index) != 0 {
            values.push(Value::from(*level));
        }
    }
    let current = table.get(field).and_then(Value::as_array).and_then(|list| {
        list.iter().try_fold(0u32, |bits, v| {
            let name = v.as_str()?;
            Some(bits | 1 << EFFORTS.iter().position(|s| *s == name)?)
        })
    });
    if table.contains_key(field) && current.is_none()
        || !limits.update(
            format!("{field}/{id}"),
            current,
            (mask != 0).then_some(mask),
        )
    {
        return;
    }
    if mask == 0 {
        table.remove(field);
    } else {
        table.insert(field.into(), Value::Array(values));
    }
}

pub(super) fn edit(
    source: &str,
    list: &ModelList<'_>,
    limits: &mut ManagedLimits,
    effort: Option<&str>,
) -> Result<String> {
    let mut doc = toml_config::parse(source).context("invalid Grok Build configuration")?;
    check_defaults(&doc)?;
    let session = doc.get("session").and_then(|v| v.get(THRESHOLD)).is_some();
    let pct = list.config.agent_compact_pct.get("grok").copied();
    let models = section(&mut doc, "model")?;
    let wanted: HashSet<_> = list.models.iter().map(String::as_str).collect();
    models.retain(|name, item| {
        let Some(id) = name.strip_prefix("crabforge/") else {
            return true;
        };
        let Some(table) = item.as_object() else {
            return true;
        };
        wanted.contains(id)
            || !owned(table, id)
            || !fingerprint(table).is_ok_and(|digest| limits.generated(&digest))
    });
    for id in list.models {
        let key = format!("crabforge/{id}");
        let existing = models.contains_key(&key);
        let table = section(models, &key)?;
        let generated =
            !existing || fingerprint(table).is_ok_and(|digest| limits.generated(&digest));
        ensure!(
            !existing || owned(table, id),
            "Grok Build model {key:?} uses custom credentials or an unrelated endpoint"
        );
        let info = list.catalog.get(id).copied().unwrap_or_default();
        let backend = if info.responds_natively() {
            "responses"
        } else if info.messages_natively() {
            "messages"
        } else {
            "chat_completions"
        };
        if !existing {
            table.insert("model".into(), id.as_str().into());
            table.insert("name".into(), id.as_str().into());
            table.insert("env_key".into(), GATEWAY_KEY_ENV.into());
        }
        table.insert("base_url".into(), list.url.as_str().into());
        let code = |value: &str| match value {
            "responses" => Some(1),
            "messages" => Some(2),
            "chat_completions" => Some(3),
            _ => None,
        };
        let current = table.get("api_backend");
        let previous = current.and_then(Value::as_str).and_then(code);
        if (current.is_none() || previous.is_some())
            && limits.update(format!("api_backend/{id}"), previous, code(backend))
        {
            table.insert("api_backend".into(), backend.into());
        }
        let window = number(table, limits, id, WINDOW, info.context_window());
        let threshold = if session {
            None
        } else {
            percent(window, info.compact_at(), pct)
        };
        number(table, limits, id, THRESHOLD, threshold);
        efforts(table, limits, id, list.efforts(id));
        if generated {
            limits.remember(&fingerprint(table)?);
        }
    }
    let previous = doc
        .get("models")
        .and_then(|m| m.get("default"))
        .and_then(Value::as_str);
    // A refresh can narrow the current model's effort menu without changing
    // its ID. Leave the defaults alone if a personal model is selected.
    let selected = list.selected.or_else(|| match previous {
        None => Some(list.models[0].as_str()),
        Some(name) => {
            let id = name.strip_prefix("crabforge/")?;
            Some(wanted.get(id).copied().unwrap_or(&list.models[0]))
        }
    });
    if let Some(id) = selected {
        let table = doc["model"]
            .get(&format!("crabforge/{id}"))
            .and_then(Value::as_object)
            .context("missing Grok model")?;
        let menu = levels(table, list.catalog.get(id).copied().unwrap_or_default())?;
        select(&mut doc, id, &menu, effort, list.selected.is_some())?;
    }
    toml_config::render(source, &doc)
}
