use anyhow::{Context, Result, ensure};
use nextjson::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs,
    io::Read,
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
    let path = home.join("auth.json");
    if !super::check_gateway_file(&path)? {
        return Ok(());
    }
    let file = fs::File::open(path).context("cannot read Pi credentials")?;
    let mut bytes = zeroize::Zeroizing::new(Vec::new());
    let limit = crabforge_core::config::MAX_CONFIG;
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "Pi credentials exceed 1 MiB");
    let inspect = || -> nextjson::Result<bool> {
        let mut reader = nextjson::Decoder::new(&bytes);
        reader.begin_object()?;
        while let Some(name) = reader.object_key()? {
            if name == "crabforge" {
                return Ok(true);
            }
            reader.skip_value()?;
            if !reader.object_entry_sep()? {
                break;
            }
        }
        reader.end_object()?;
        reader.end()?;
        Ok(false)
    };
    ensure!(
        !inspect().map_err(|_| anyhow::anyhow!("invalid Pi auth.json"))?,
        "saved Pi credentials for crabforge conflict with the gateway key"
    );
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
    let previous: BTreeMap<String, BTreeSet<String>> =
        crabforge_core::client_setup::read_gateway_history(&path)?.unwrap_or_default();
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
            ensure!(
                matches!(
                    custom,
                    "openai-completions"
                        | "openai-responses"
                        | "anthropic-messages"
                        | "google-generative-ai"
                ),
                "unsupported Pi gateway model protocol"
            );
            if let Some(url) = old.get("baseUrl") {
                let suffix = url.as_str().and_then(|s| s.strip_prefix(root));
                ensure!(
                    matches!(
                        suffix,
                        Some("" | "/" | "/v1" | "/v1/" | "/v1beta" | "/v1beta/")
                    ),
                    "Pi model address conflicts with the gateway connection"
                );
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
    fn saved_auth_does_not_replace_the_gateway_credential() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("auth.json");
        check_auth(dir.path())?;
        let unrelated = r#"{"personal":{"type":"api_key","key":"private"},"other":["crabforge"]}"#;
        fs::write(&path, unrelated)?;
        check_auth(dir.path())?;
        for input in [
            r#"{"personal":{"key":"private"},"crab\u0066orge":{"key":"private"}}"#,
            r#"{"crabforge":{},"crabforge":null}"#,
            r#"{} {"crabforge":{}}"#,
            r#"{"personal":{"key":"private"}"#,
        ] {
            fs::write(&path, input)?;
            let error = check_auth(dir.path()).unwrap_err();
            assert!(!format!("{error:#}").contains("private"));
            assert_eq!(fs::read_to_string(&path)?, input);
        }
        Ok(())
    }

    #[test]
    fn credential_conflicts_leave_the_pi_catalog_and_history_untouched() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().join("agents/pi");
        fs::create_dir_all(&home)?;
        let path = home.join("models.json");
        let update = || {
            super::super::pi_profile(
                dir.path(),
                "pi",
                vec!["local/m".into()],
                "http://127.0.0.1:9/agent/pi",
                &BTreeMap::new(),
            )
        };
        for input in [
            r#"{"providers":{"crabforge":{"apiKey":"private"},"crab\u0066orge":{}}}"#,
            r#"{"providers":{}} {"providers":{"crabforge":{"apiKey":"private"}}}"#,
        ] {
            fs::write(&path, input)?;
            assert!(update().is_err());
            assert_eq!(fs::read_to_string(&path)?, input);
            assert!(!home.join("crabforge-model-apis.json").exists());
        }
        for row in [
            json!({"apiKey":"private"}),
            json!({"oauth":"radius"}),
            json!({"headers":{"aUThorization":"private"}}),
            json!({"models":[{"id":"local/m","headers":{"Cookie":"private"}}]}),
            json!({"models":[{"id":"local/m","apiKey":"private"}]}),
            json!({"modelOverrides":{"local/m":{"headers":{"X-Api-Key":"private"}}}}),
            json!({"modelOverrides":{"local/m":{"baseUrl":"https://example.org"}}}),
        ] {
            let data = nextjson::to_vec(&json!({"providers":{"crabforge":row}})).unwrap();
            fs::write(&path, &data)?;
            let error = update().unwrap_err();
            assert!(!format!("{error:#}").contains("private"));
            assert_eq!(fs::read(&path)?, data);
            assert!(!home.join("crabforge-model-apis.json").exists());
        }
        fs::write(
            &path,
            r#"{"providers":{"crabforge":{"headers":{"X-Profile":"work"},"modelOverrides":{"local/m":{"contextWindow":32000}}}}}"#,
        )?;
        update()?;
        let catalog = fs::read(&path)?;
        update()?;
        assert_eq!(fs::read(&path)?, catalog);
        let doc: Value = nextjson::from_slice(&catalog).unwrap();
        let provider = &doc["providers"]["crabforge"];
        assert_eq!(provider["headers"]["X-Profile"], json!("work"));
        assert_eq!(
            provider["modelOverrides"]["local/m"]["contextWindow"],
            json!(32000)
        );
        assert_eq!(provider["apiKey"], json!("${CRABFORGE_GATEWAY_KEY}"));
        let history = home.join("crabforge-model-apis.json");
        for invalid in [
            r#"{"local/m":["openai-responses"],"local/\u006d":[]}"#,
            r#"{} {}"#,
        ] {
            fs::write(&history, invalid)?;
            assert!(update().is_err());
            assert_eq!(fs::read_to_string(&history)?, invalid);
            assert_eq!(fs::read(&path)?, catalog);
        }
        Ok(())
    }

    #[test]
    fn gateway_flags_are_reserved_before_the_native_prompt_separator() -> Result<()> {
        for flag in [
            "--api-key=private",
            "--provider",
            "--model=other",
            "--models",
        ] {
            let error = check_arguments(&[flag.into()]).unwrap_err();
            assert!(!error.to_string().contains("private"));
            check_arguments(&["--no-tools".into(), "--".into(), flag.into()])?;
        }
        Ok(())
    }

    #[test]
    fn personal_api_keeps_its_url_and_compat_until_removed() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let sync = |saved: Value, wanted: Value| -> Result<Value> {
            let mut models = [wanted];
            keep_model_apis(
                dir.path(),
                "http://127.0.0.1:9/agent/pi",
                Some(&json!([saved])),
                &mut models,
            )?;
            Ok(models.into_iter().next().unwrap())
        };
        let chat = json!({"id":"relay/m"});
        let responses =
            json!({"id":"relay/m", "api":"openai-responses", "compat":{"supportsStrictMode":true}});
        let custom = json!({"id":"relay/m", "api":"anthropic-messages", "baseUrl":"http://127.0.0.1:9/agent/pi", "compat":{"forceAdaptiveThinking":true}});
        // No history in an older profile. A generated choice follows the upstream on refresh.
        assert_eq!(sync(custom.clone(), responses.clone())?, responses);
        assert_eq!(sync(responses.clone(), chat.clone())?, chat);
        for address in [
            "https://example.org",
            "http://127.0.0.1:99/agent/pi",
            "http://127.0.0.1:9/agent/pi/../other",
        ] {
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
