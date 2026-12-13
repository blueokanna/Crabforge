use anyhow::Result;
use crabforge_core::toml_config::table;
use nextjson::{Value, json};
use std::{collections::HashSet, path::Path};

pub(super) fn profile(home: &Path, ids: Vec<String>, root: &str) -> Result<()> {
    super::edit_toml(home, |doc| {
        let provider = table(table(doc, "providers")?, "crabforge")?;
        provider.remove("api_key");
        provider.insert("type".into(), "kimi".into());
        provider.insert("base_url".into(), format!("{root}/v1").into());
        provider.insert("api_key_env".into(), "CRABFORGE_GATEWAY_KEY".into());
        let models = table(doc, "models")?;
        let current: HashSet<_> = ids.iter().map(String::as_str).collect();
        models.retain(|key, row| {
            key.strip_prefix("crabforge/")
                .is_none_or(|id| current.contains(id))
                || row.get("provider").and_then(Value::as_str) != Some("crabforge")
        });
        for id in ids {
            let model = table(models, &format!("crabforge/{id}"))?;
            model.insert("provider".into(), "crabforge".into());
            model.insert("model".into(), id.into());
            if !model.contains_key("max_context_size") {
                model.insert("max_context_size".into(), 128000.into());
            }
            if !model.contains_key("capabilities") {
                model.insert("capabilities".into(), json!(["tool_use"]));
            }
        }
        Ok(())
    })
}
