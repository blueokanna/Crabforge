use anyhow::{Context, Result, ensure};
use nextjson::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs,
    io::{ErrorKind, Read},
    path::Path,
};

pub(super) fn check_arguments(args: &[OsString]) -> Result<()> {
    for arg in args.iter().take_while(|arg| *arg != "--") {
        let value = arg.to_string_lossy();
        let name = value.split('=').next().unwrap_or_default();
        ensure!(
            !matches!(name, "--api-key" | "--provider" | "--model" | "--models"),
            "{name} conflicts with the Pi gateway launch"
        );
    }
    Ok(())
}

// Pi prefers an auth.json entry over the process key referenced in models.json.
// Inspect only the isolated profile and leave all existing credentials in place.
pub(super) fn check_auth(home: &Path) -> Result<()> {
    let file = match fs::File::open(home.join("auth.json")) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        other => other.context("cannot read Pi credentials")?,
    };
    let mut bytes = zeroize::Zeroizing::new(Vec::new());
    let limit = crabforge_core::config::MAX_CONFIG;
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "Pi credentials exceed 1 MiB");
    let mut reader = nextjson::Decoder::new(&bytes);
    let inspect = || -> nextjson::Result<bool> {
        reader.begin_object()?;
        while let Some(name) = reader.object_key()? {
            if name == "crabforge" { return Ok(true); }
            reader.skip_value()?;
            if !reader.object_entry_sep()? { break; }
        }
        reader.end_object()?;
        Ok(false)
    };
    ensure!(
        !inspect().map_err(|_| anyhow::anyhow!("invalid Pi auth.json"))?,
        "saved Pi credentials for crabforge conflict with the gateway key"
    );
    Ok(())
}

pub(super) fn check_provider(provider: &Map) -> Result<()> {
    ensure!(
        provider.get("apiKey").is_none_or(|key| matches!(key.as_str(),
            Some("CRABFORGE_GATEWAY_KEY" | "${CRABFORGE_GATEWAY_KEY}" | "$CRABFORGE_GATEWAY_KEY")))
            && !provider.contains_key("oauth"),
        "Pi provider credentials conflict with the gateway key"
    );
    let check_headers = |row: &Map| -> Result<()> {
        if let Some(headers) = row.get("headers") {
            let headers = headers.as_object().context("invalid Pi request headers")?;
            ensure!(headers.keys().all(|name| !matches!(name.trim().to_ascii_lowercase().as_str(),
                "authorization" | "proxy-authorization" | "x-api-key" | "x-goog-api-key" | "host")),
                "Pi request headers conflict with gateway authentication");
        }
        Ok(())
    };
    check_headers(provider)?;
    if let Some(overrides) = provider.get("modelOverrides") {
        for row in overrides.as_object().context("invalid Pi model overrides")?.values() {
            let row = row.as_object().context("invalid Pi model override")?;
            ensure!(!row.contains_key("baseUrl") && !row.contains_key("apiKey"),
                "Pi model override conflicts with the gateway connection");
            check_headers(row)?;
        }
    }
    Ok(())
}

/// Remember the protocols generated for each model so a catalog refresh can tell
/// a personal API override from an older gateway choice. The caller holds the profile lock.
pub(super) fn keep_model_apis(
    home: &Path,
    root: &str,
    existing: Option<&Value>,
    models: &mut [Value],
) -> Result<()> {
    let path = home.join("crabforge-model-apis.json");
    let previous: BTreeMap<String, BTreeSet<String>> = match fs::read(&path) {
        Ok(bytes) => nextjson::from_slice(&bytes)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("invalid {}", path.display()))?,
        Err(e) if e.kind() == ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(e.into()),
    };
    let saved: BTreeMap<_, _> = existing
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| Some((m.get("id")?.as_str()?, m)))
        .collect();
    let mut wanted = BTreeMap::new();
    for model in models {
        let id = model
            .get("id")
            .and_then(Value::as_str)
            .context("missing Pi model id")?
            .to_owned();
        let api = model
            .get("api")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let mut history = previous.get(&id).cloned().unwrap_or_default();
        if let Some(old) = saved.get(id.as_str())
            && let Some(custom) = old
                .get("api")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            && !history.is_empty()
            && custom != api
            && !history.contains(custom)
        {
            // Protocol edits may change the API prefix, but must not send the
            // shared gateway credential to another host, port or client.
            ensure!(matches!(custom, "openai-completions" | "openai-responses" | "anthropic-messages" | "google-generative-ai"),
                "unsupported Pi gateway model protocol");
            if let Some(url) = old.get("baseUrl") {
                let suffix = url.as_str().and_then(|s| s.strip_prefix(root));
                ensure!(matches!(suffix, Some("" | "/" | "/v1" | "/v1/" | "/v1beta" | "/v1beta/")),
                    "Pi model address conflicts with the gateway connection");
            }
            let fields = model
                .as_object_mut()
                .context("invalid generated Pi model")?;
            for key in ["api", "baseUrl", "compat"] {
                if let Some(value) = old.get(key) {
                    fields.insert(key.into(), value.clone());
                } else {
                    fields.remove(key);
                }
            }
        }
        history.insert(api);
        wanted.insert(id, history);
    }
    if wanted != previous {
        // Persist first. A retry after a failed models.json replacement still
        // recognizes both the old and the proposed protocol as gateway choices.
        super::write_catalog(&path, &wanted)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn personal_api_keeps_its_url_and_compat_until_removed() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let sync = |saved: Value, wanted: Value| -> Result<Value> {
            let mut models = [wanted];
            keep_model_apis(dir.path(), "http://127.0.0.1:9/agent/pi", Some(&json!([saved])), &mut models)?;
            Ok(models.into_iter().next().unwrap())
        };
        let chat = json!({"id":"relay/m"});
        let responses =
            json!({"id":"relay/m", "api":"openai-responses", "compat":{"supportsStrictMode":true}});
        let custom = json!({"id":"relay/m", "api":"anthropic-messages", "baseUrl":"http://127.0.0.1:9/agent/pi", "compat":{"forceAdaptiveThinking":true}});
        // No history in an older profile. A generated choice follows the upstream on refresh.
        assert_eq!(sync(custom.clone(), responses.clone())?, responses);
        assert_eq!(sync(responses.clone(), chat.clone())?, chat);
        for address in ["https://example.org", "http://127.0.0.1:99/agent/pi", "http://127.0.0.1:9/agent/pi/../other"] {
            let mut redirected = custom.clone();
            *redirected.get_mut("baseUrl").unwrap() = json!(address);
            assert!(sync(redirected, chat.clone()).is_err());
        }
        for target in [chat.clone(), responses.clone()] {
            assert!(crabforge_core::json::equivalent(
                &sync(custom.clone(), target)?,
                &custom
            ));
        }
        // The user clears the override, or restores an older generated API.
        assert_eq!(sync(chat.clone(), responses.clone())?, responses);
        assert_eq!(sync(responses.clone(), chat.clone())?, chat);
        Ok(())
    }
}
