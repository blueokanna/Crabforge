use super::object_section;
use anyhow::Result;
use nextjson::json;
use std::{io::Write, path::Path};
use tempfile::NamedTempFile;

pub(super) fn profile(home: &Path, root: &str, model: &str) -> Result<NamedTempFile> {
    let mut config = super::read_gateway_json(&home.join("config.json"))?;
    let defaults = object_section(object_section(&mut config, "agents")?, "defaults")?;
    defaults.remove("modelPreset");
    defaults.remove("model_preset");
    defaults.insert("provider".into(), json!("crabforge"));
    defaults.insert("model".into(), json!(format!("crabforge/{model}")));
    object_section(&mut config, "providers")?.insert(
        "crabforge".into(),
        json!({
            "apiBase": format!("{root}/v1"), "apiKey": "${CRABFORGE_GATEWAY_KEY}",
            "extraHeaders": {"User-Agent":"nanobot"}
        }),
    );
    // nanobot keeps sessions beside the config. Isolate the selection for each
    // invocation while allowing the client to reopen its own session history.
    let mut file = tempfile::Builder::new()
        .prefix("launch-")
        .suffix(".json")
        .tempfile_in(home)?;
    file.write_all(&nextjson::to_vec(&config).map_err(anyhow::Error::msg)?)?;
    file.flush()?;
    Ok(file)
}
