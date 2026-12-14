use anyhow::{Context, Result};
use nextjson::{Map, Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub(super) fn profile(dir: &Path, ids: Vec<String>, root: &str) -> Result<PathBuf> {
    let home = super::gateway_directory(dir, &["vibe"])?;
    super::edit_toml(&home, |doc| {
        let providers = tables(doc, "providers")?;
        providers.retain(|p| p.get("name").and_then(Value::as_str) != Some("crabforge"));
        providers.push(json!({
            "name": "crabforge", "api_base": format!("{root}/v1"),
            "api_style": "openai", "backend": "generic", "api_key_env_var": "CRABFORGE_GATEWAY_KEY"
        }));
        let models = tables(doc, "models")?;
        models.retain(|m| m.get("provider").and_then(Value::as_str) != Some("crabforge"));
        for id in ids {
            models.push(json!({
                "alias": format!("crabforge/{id}"), "name": id,
                "provider": "crabforge", "thinking_levels": ["off"]
            }));
        }
        Ok(())
    })?;
    Ok(home)
}

/// Vibe materializes plugin blobs under the session store on startup. Two
/// Windows processes cannot rename the same open blob into that store.
pub(super) fn session_directory(command: &mut Command, home: &Path) -> Result<fs::File> {
    for slot in 0usize.. {
        let path = home.join(format!("session-{slot}.lock"));
        super::check_gateway_file(&path)?;
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        match lock.try_lock() {
            Ok(()) => {
                if slot > 0 && std::env::var_os("VIBE_SESSION_LOGGING__SAVE_DIR").is_none() {
                    command.env(
                        "VIBE_SESSION_LOGGING__SAVE_DIR",
                        home.join(format!("logs/parallel-{slot}")),
                    );
                }
                return Ok(lock);
            }
            Err(fs::TryLockError::WouldBlock) => continue,
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
    unreachable!()
}

fn tables<'a>(doc: &'a mut Map, name: &str) -> Result<&'a mut Vec<Value>> {
    if !doc.contains_key(name) {
        doc.insert(name.into(), json!([]));
    }
    doc.get_mut(name)
        .and_then(Value::as_array_mut)
        .filter(|rows| rows.iter().all(Value::is_object))
        .with_context(|| format!("invalid Vibe {name} array"))
}
