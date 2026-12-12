use super::{GATEWAY_KEY_ENV, ManagedLimits, ModelList, gateway_url};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use toml_edit::{Array, DocumentMut, Item, Table, value};

const THRESHOLD: &str = "auto_compact_threshold_percent";
const WINDOW: &str = "context_window";
const EFFORTS: &[&str] = &["none", "minimal", "low", "medium", "high", "xhigh", "max"];

fn section<'a>(table: &'a mut Table, key: &str) -> Result<&'a mut Table> {
    table
        .entry(key)
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_mut()
        .with_context(|| format!("expected Grok Build table {key:?}"))
}

fn set(table: &mut Table, key: &str, mut next: Item) {
    if let Some(old) = table.get(key).and_then(Item::as_value)
        && let Some(new) = next.as_value_mut()
    {
        *new.decor_mut() = old.decor().clone();
    }
    table.insert(key, next);
}

fn number(
    table: &mut Table,
    limits: &mut ManagedLimits,
    id: &str,
    field: &str,
    desired: Option<u32>,
) -> Option<u32> {
    let current = table.get(field);
    let n = current
        .and_then(Item::as_integer)
        .and_then(|n| u32::try_from(n).ok());
    if current.is_some() && n.is_none() || !limits.update(format!("{field}/{id}"), n, desired) {
        return n;
    }
    if let Some(n) = desired {
        set(table, field, value(i64::from(n)));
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

fn owned(table: &Table, id: &str) -> bool {
    let string = |key: &str| table.get(key).and_then(Item::as_str);
    string("model") == Some(id)
        && string("env_key") == Some(GATEWAY_KEY_ENV)
        && string("base_url").is_some_and(|u| gateway_url(u, "/agent/grok/v1"))
        && !table.contains_key("api_key")
}

fn fingerprint(table: &Table) -> String {
    hex::encode(Sha256::digest(table.to_string()))
}

fn efforts(
    table: &mut Table,
    limits: &mut ManagedLimits,
    id: &str,
    levels: impl Iterator<Item = u8>,
) {
    let field = "reasoning_efforts";
    let mut values = Array::new();
    let mask = levels
        .filter(|&n| usize::from(n) < EFFORTS.len())
        .fold(0u32, |bits, n| bits | (1 << n));
    for (index, level) in EFFORTS.iter().enumerate() {
        if mask & (1 << index) != 0 {
            values.push(*level);
        }
    }
    let current = table.get(field).and_then(Item::as_array).and_then(|list| {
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
        set(table, field, value(values));
    }
}

pub(super) fn edit(
    source: &str,
    list: &ModelList<'_>,
    limits: &mut ManagedLimits,
) -> Result<String> {
    let mut doc: DocumentMut = source.parse().context("invalid Grok Build configuration")?;
    let session = doc.get("session").and_then(|v| v.get(THRESHOLD)).is_some();
    let pct = list.config.agent_compact_pct.get("grok").copied();
    let models = section(doc.as_table_mut(), "model")?;
    models.set_implicit(true);
    let wanted: HashSet<_> = list.models.iter().map(String::as_str).collect();
    models.retain(|name, item| {
        let Some(id) = name.strip_prefix("crabforge/") else {
            return true;
        };
        let Some(table) = item.as_table() else {
            return true;
        };
        wanted.contains(id) || !owned(table, id) || !limits.generated(&fingerprint(table))
    });
    for id in list.models {
        let key = format!("crabforge/{id}");
        let existing = models.contains_key(&key);
        let table = section(models, &key)?;
        let generated = !existing || limits.generated(&fingerprint(table));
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
            table.insert("model", value(id.as_str()));
            table.insert("name", value(id.as_str()));
            table.insert("env_key", value(GATEWAY_KEY_ENV));
        }
        set(table, "base_url", value(list.url.as_str()));
        let code = |value: &str| match value {
            "responses" => Some(1),
            "messages" => Some(2),
            "chat_completions" => Some(3),
            _ => None,
        };
        let current = table.get("api_backend");
        let previous = current.and_then(Item::as_str).and_then(code);
        if (current.is_none() || previous.is_some())
            && limits.update(format!("api_backend/{id}"), previous, code(backend))
        {
            set(table, "api_backend", value(backend));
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
            limits.remember(&fingerprint(table));
        }
    }
    let defaults = section(doc.as_table_mut(), "models")?;
    let previous = defaults.get("default").and_then(Item::as_str);
    if let Some(id) = list.selected.or_else(|| {
        (previous.is_none()
            || previous
                .and_then(|s| s.strip_prefix("crabforge/"))
                .is_some_and(|id| !wanted.contains(id)))
        .then(|| list.models[0].as_str())
    }) {
        set(defaults, "default", value(format!("crabforge/{id}")));
    }
    Ok(doc.to_string())
}
