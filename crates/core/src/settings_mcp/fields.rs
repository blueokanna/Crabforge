use super::*;
use crate::preferences::{self, FIELDS, field};

pub(super) fn list(cfg: &Config, query: &str) -> Value {
    let defaults = Config::default();
    let query = query.to_ascii_lowercase();
    let mut rows = Vec::new();
    for field in FIELDS {
        if !field.key.to_ascii_lowercase().contains(&query) {
            continue;
        }
        let mut row = json!({
            "key":field.key,"type":field.kind,"what":field.description,"writable":field.write.is_some(),
            "value":(field.read)(cfg),"default":(field.read)(&defaults)
        });
        if field.key == "searchFirst" {
            row.as_object_mut()
                .unwrap()
                .insert("choices".into(), json!(["provider", "api"]));
        }
        rows.push(row);
    }
    Value::Array(rows)
}

// Read the latest saved value while serializing catalog publications. A
// concurrent save must never be undone by a delayed settings response.
pub(super) fn publish(root: &Path, app: &gateway::Gateway, key: &str) -> Result<()> {
    let field = field(key)?;
    app.update_catalog(|current| {
        let saved = config::load(root)?;
        let value = (field.read)(&saved);
        if value == (field.read)(current) {
            return Ok(None);
        }
        let mut next = current.clone();
        field.write.context("read-only")?(&mut next, &value)?;
        Ok(Some(next))
    })
}

pub(super) fn set(
    root: &Path,
    cfg: Config,
    key: &str,
    value: &Value,
    active: &dyn Fn() -> bool,
) -> Result<Value> {
    let field = field(key)?;
    let previous = (field.read)(&cfg);
    let cfg = preferences::edit(cfg, [(key, value)])?;
    let current = (field.read)(&cfg);
    if previous != current {
        ensure!(active(), "cancelled");
        config::write_settings(root, &cfg)?;
    }
    Ok(json!({"key":key,"previous":previous,"value":current,"changed":previous!=current}))
}
