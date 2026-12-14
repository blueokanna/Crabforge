use super::yaml;
use crate::gateway::NativeProtocols;
use anyhow::{Context, Result};
use nextjson::{Map, Value};
use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

use super::omp_profiles as profiles;
mod protocol;

pub fn installed_version(command: &Command) -> Option<semver::Version> {
    super::client_version(command, Some(""))
}

fn sync_user_agent(provider: &mut Map, version: Option<&semver::Version>) -> Result<()> {
    let headers = yaml::section(provider, "headers")?;
    let mut customized = false;
    headers.retain(|key, value| {
        if !key.eq_ignore_ascii_case("user-agent") {
            return true;
        }
        let ours = value.as_str().is_some_and(|v| {
            v == "omp"
                || v.strip_prefix("omp/")
                    .is_some_and(|s| semver::Version::parse(s.trim_start_matches('v')).is_ok())
        });
        customized |= !ours;
        !ours
    });
    if !customized && version.is_none_or(|v| *v < semver::Version::new(18, 1, 6)) {
        let ua = version.map_or_else(|| "omp".to_owned(), |v| format!("omp/{v}"));
        headers.insert("User-Agent".into(), ua.into());
    }
    if headers.is_empty() {
        provider.remove("headers");
    }
    Ok(())
}

pub fn sync(dir: &Path, selected: Option<&str>) -> Result<usize> {
    configure(dir, selected, None)
}

pub fn read_protocol(dir: &Path, selected: Option<&str>) -> Result<String> {
    let home = profiles::settings_directory(dir, selected)?;
    let _lock = profiles::lock(&home)?;
    let preference = protocol::Preference::load(&home)?;
    Ok(preference
        .effective(protocol::catalog_api(&home)?.as_deref())
        .to_owned())
}

pub fn set_protocol(
    dir: &Path,
    selected: Option<&str>,
    choice: &str,
    previous: Option<&str>,
) -> Result<()> {
    configure(dir, selected, Some((choice, previous)))?;
    Ok(())
}

fn configure(
    dir: &Path,
    selected: Option<&str>,
    change: Option<(&str, Option<&str>)>,
) -> Result<usize> {
    let cfg = crate::config::load(dir)?;
    anyhow::ensure!(
        cfg.listen.port() != 0,
        "configure a fixed gateway port before syncing Oh My Pi"
    );
    let mut command = profiles::installed()?;
    let home = profiles::agent_directory(dir, &mut command, selected)?;
    let groups = cfg.resolved_groups();
    let crate::gateway::AgentCatalog { ids, protocols } =
        crate::gateway::AgentCatalog::new(&cfg, &groups, "omp")?;
    let count = ids.len();
    let version = installed_version(&command);
    let _lock = profiles::lock(&home)?;
    super::omp_settings::sync_scope(&home, &ids, || {
        write_provider_with_protocol(
            &home,
            &ids,
            &crate::client_setup::gateway_root(cfg.listen, "omp"),
            &protocols,
            version.as_ref(),
            change,
        )
    })?;
    Ok(count)
}

pub fn profile(
    home: &Path,
    ids: &[String],
    root: &str,
    protocols: &BTreeMap<String, NativeProtocols>,
    version: Option<&semver::Version>,
) -> Result<()> {
    let _lock = profiles::lock(home)?;
    super::omp_settings::sync_scope(home, ids, || {
        write_provider(home, ids, root, protocols, version)
    })
}

fn catalog_path(home: &Path) -> Result<Option<PathBuf>> {
    // omp reads these in priority order and can migrate the older JSON file.
    for name in ["models.yml", "models.yaml", "models.json"] {
        let path = home.join(name);
        if crate::client_setup::check_gateway_file(&path)? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

pub(super) fn read_catalog(home: &Path) -> Result<Option<(PathBuf, String, Map)>> {
    let Some(path) = catalog_path(home)? else {
        return Ok(None);
    };
    let text = profiles::read_text(&path)?.context("Oh My Pi catalog moved")?;
    let doc = if path.extension().is_some_and(|s| s == "json") {
        crate::json::unique_object_with_limit(text.as_bytes(), 512 * 1024)
            .and_then(Value::into_object)
            .context("invalid legacy Oh My Pi catalog")?
    } else {
        yaml::configuration(&text)?
    };
    Ok(Some((path, text, doc)))
}

pub(super) fn write_provider(
    home: &Path,
    ids: &[String],
    root: &str,
    protocols: &BTreeMap<String, NativeProtocols>,
    version: Option<&semver::Version>,
) -> Result<()> {
    write_provider_with_protocol(home, ids, root, protocols, version, None)
}

fn write_provider_with_protocol(
    home: &Path,
    ids: &[String],
    root: &str,
    protocols: &BTreeMap<String, NativeProtocols>,
    version: Option<&semver::Version>,
    change: Option<(&str, Option<&str>)>,
) -> Result<()> {
    let (path, source, mut doc) = match read_catalog(home)? {
        Some((path, text, doc)) => (Some(path), Some(text), doc),
        None => (None, None, Map::new()),
    };
    let providers = yaml::section(&mut doc, "providers")?;
    let provider = yaml::section(providers, "crabforge")?;
    super::check_pi_provider(provider)?;
    let original = provider.clone();
    let mut preference = protocol::Preference::load(home)?;
    let file_api = provider
        .get("api")
        .map(|v| v.as_str().context("invalid omp provider API"))
        .transpose()?;
    if let Some((choice, previous)) = change {
        anyhow::ensure!(
            previous.is_none_or(|v| v == preference.effective(file_api)),
            "Oh My Pi protocol changed on disk; reopen the profile"
        );
        preference.select(choice, file_api)?;
    }
    let selection = preference.effective(file_api);
    let automatic = selection == protocol::AUTO;
    let api = if automatic {
        "openai-completions"
    } else {
        selection
    };
    let base = match api {
        "openai-completions" | "openai-responses" => format!("{root}/v1"),
        "anthropic-messages" => root.to_owned(),
        "google-generative-ai" => format!("{root}/v1beta"),
        other => anyhow::bail!("unsupported gateway protocol for omp: {other}"),
    };
    let models: Vec<_> = ids
        .iter()
        .map(|id| {
            let info = protocols.get(id);
            let mut model = super::pi_model(id, root, api, info.filter(|_| automatic), "omp");
            if !automatic && let Some(info) = info {
                model.context_window = info.context_window();
                model.max_tokens = info.max_output_tokens();
            }
            model
        })
        .collect();
    let models = nextjson::to_value(&models).map_err(anyhow::Error::msg)?;
    provider.insert("api".into(), api.into());
    provider.remove("auth");
    provider.insert("baseUrl".into(), base.into());
    provider.insert("apiKey".into(), "CRABFORGE_GATEWAY_KEY".into());
    provider.insert("models".into(), models);
    sync_user_agent(provider, version)?;
    if version.is_some_and(|v| *v >= semver::Version::new(16, 0, 6)) {
        let compat = yaml::section(provider, "compat")?;
        if !compat.contains_key("promptCacheSessionHeader") {
            compat.insert(
                "promptCacheSessionHeader".into(),
                "x-session-affinity".into(),
            );
        }
    } else if let Some(compat) = provider.get_mut("compat").and_then(Value::as_object_mut)
        && compat
            .get("promptCacheSessionHeader")
            .and_then(Value::as_str)
            == Some("x-session-affinity")
    {
        compat.remove("promptCacheSessionHeader");
    }
    if change.is_some() {
        preference.persist(home)?;
    }
    if *provider != original {
        persist_catalog(home, path.as_deref(), source.as_deref(), &doc)?;
    }
    preference.applied(home)
}

pub(super) fn prepare_removal(home: &Path) -> Result<impl FnOnce() -> Result<()> + '_> {
    let edit = removal(home)?;
    Ok(move || {
        if let Some((path, original, expected)) = edit {
            persist_catalog(home, Some(&path), Some(&original), &expected)?;
        }
        Ok(())
    })
}

fn removal(home: &Path) -> Result<Option<(PathBuf, String, Map)>> {
    let Some((path, original, mut expected)) = read_catalog(home)? else {
        return Ok(None);
    };
    let Some(providers) = expected.get_mut("providers").and_then(Value::as_object_mut) else {
        return Ok(None);
    };
    let Some(provider) = providers.get("crabforge") else {
        return Ok(None);
    };
    super::check_pi_provider(provider.as_object().context("invalid Oh My Pi provider")?)?;
    providers.remove("crabforge");
    Ok(Some((path, original, expected)))
}

pub(super) fn persist_catalog(
    home: &Path,
    path: Option<&Path>,
    source: Option<&str>,
    expected: &Map,
) -> Result<()> {
    let legacy = path.and_then(Path::extension).is_some_and(|s| s == "json");
    let value = Value::Object(expected.clone());
    let rendered = if legacy || source.is_none() {
        yaml::render(&value)?
    } else {
        yaml::edit(source.unwrap_or_default(), &value)?
    };
    let mut tmp = tempfile::NamedTempFile::new_in(home)?;
    tmp.write_all(rendered.as_bytes())?;
    tmp.as_file().sync_all()?;
    anyhow::ensure!(
        catalog_path(home)?.as_deref() == path
            && path
                .map(profiles::read_text)
                .transpose()?
                .flatten()
                .as_deref()
                == source,
        "model catalog changed while saving"
    );
    if let Some(path) = path.filter(|_| !legacy) {
        tmp.persist(path)?;
    } else {
        tmp.persist_noclobber(home.join("models.yml"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn invalid_profile_inputs_do_not_publish_a_partial_catalog() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let setup = || {
            profile(
                home,
                &["lab/m".into()],
                "http://127.0.0.1:1234/agent/omp",
                &BTreeMap::new(),
                None,
            )
        };
        let legacy = home.join("models.json");
        let invalid = r#"{"providers":{"crabforge":{"apiKey":"private"},"crab\u0066orge":{}}}"#;
        fs::write(&legacy, invalid)?;
        assert!(setup().is_err());
        assert_eq!(fs::read_to_string(&legacy)?, invalid);
        fs::remove_file(legacy)?;
        for (name, input) in [
            (
                "crabforge-scope-history.json",
                r#"{"saved":{"entries":[],"emptied":true,"emptied":false},"pending":null}"#,
            ),
            (
                "crabforge-omp-protocol.json",
                r#"{"choice":"auto","generated":[],"choice":"openai-responses","replacing":null}"#,
            ),
            ("config.yml", "enabledModels: [oops\n"),
        ] {
            let path = home.join(name);
            fs::write(&path, input)?;
            assert!(setup().is_err(), "accepted {name}");
            assert_eq!(fs::read_to_string(&path)?, input);
            assert!(!home.join("models.yml").exists());
            fs::remove_file(path)?;
        }
        fs::create_dir(home.join("crabforge-scope-history.json"))?;
        assert!(setup().is_err());
        assert!(!home.join("models.yml").exists());
        Ok(())
    }

    #[test]
    fn preserve_credentials_on_catalog_refresh_and_removal() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("models.yml");
        let text = "providers:\n  crabforge: {auth: personal, models: []}\n";
        fs::write(&path, text)?;
        assert!(
            write_provider(
                dir.path(),
                &[],
                "http://127.0.0.1:3330/agent/omp",
                &BTreeMap::new(),
                None
            )
            .is_err()
        );
        assert!(prepare_removal(dir.path()).is_err());
        assert_eq!(fs::read_to_string(path)?, text);
        Ok(())
    }

    #[test]
    fn protocol_picks_override_hand_edits_and_restore_native_model_apis() -> Result<()> {
        use crate::{config::Config, gateway::native_protocols};
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let cfg = Config::parse(
            r#"{"providers":[{"id":"local","models":["m"],"endpoints":{"responses":"http://127.0.0.1:1/v1"}}]}"#,
        )?;
        let protocols = native_protocols(&cfg, &cfg.resolved_groups())?;
        let sync = || {
            write_provider(
                home,
                &["local/m".to_owned()],
                "http://127.0.0.1:3425/agent/omp",
                &protocols,
                None,
            )
        };
        let path = home.join("models.yaml");
        fs::write(
            &path,
            "providers:\n  crabforge: {api: anthropic-messages}\n",
        )?;
        let current = || -> Result<Value> {
            Ok(yaml::parse(&fs::read_to_string(&path)?)?["providers"]["crabforge"].clone())
        };
        sync()?;
        assert_eq!(current()?["api"].as_str(), Some("anthropic-messages"));
        for choice in ["openai-completions", "auto"] {
            let mut preference = protocol::Preference::load(home)?;
            preference.select(choice, protocol::catalog_api(home)?.as_deref())?;
            preference.persist(home)?;
            // A fresh process can finish the write after the preference was recorded.
            sync()?;
            sync()?;
            let provider = current()?;
            assert_eq!(provider["api"].as_str(), Some("openai-completions"));
            assert_eq!(
                provider["models"][0].get("api").and_then(Value::as_str),
                (choice == "auto").then_some("openai-responses")
            );
        }
        Ok(())
    }

    #[test]
    fn catalog_updates_keep_unrelated_yaml_and_preserve_legacy_json() -> Result<()> {
        for (file, text) in [
            (
                "models.yml",
                "# mine\nproviders:\n  personal: {models: []} # keep\n",
            ),
            (
                "models.yaml",
                "providers: {personal: {models: []}} # keep\n",
            ),
            ("models.json", r#"{"providers":{"personal":{"models":[]}}}"#),
        ] {
            let dir = tempfile::tempdir()?;
            let home = dir.path();
            let path = home.join(file);
            fs::write(&path, text)?;
            write_provider(
                home,
                &["lab/m".to_owned()],
                "http://127.0.0.1:1234/agent/omp",
                &BTreeMap::new(),
                None,
            )?;
            let dest = catalog_path(home)?.unwrap();
            let after = fs::read_to_string(&dest)?;
            assert!(after.contains("lab/m"));
            if file.ends_with("json") {
                assert_eq!(fs::read_to_string(path)?, text);
            } else {
                assert!(after.contains("# keep"));
            }
            let remove = prepare_removal(home)?;
            remove()?;
            assert_eq!(
                yaml::configuration(&fs::read_to_string(dest)?)?,
                yaml::configuration(text)?
            );
        }
        Ok(())
    }

    #[test]
    fn user_agent_follows_client_upgrades_and_preserves_custom_headers() -> Result<()> {
        let mut provider: Map =
            yaml::configuration("headers:\n  X-Route: test\n  User-Agent: omp\n")?;
        for (version, agent) in [
            (Some("18.1.5"), Some("omp/18.1.5")),
            (Some("18.1.6"), None),
            (None, Some("omp")),
        ] {
            let version = version.map(semver::Version::parse).transpose()?;
            sync_user_agent(&mut provider, version.as_ref())?;
            assert_eq!(
                provider["headers"]
                    .get("User-Agent")
                    .and_then(Value::as_str),
                agent
            );
            assert_eq!(provider["headers"]["X-Route"].as_str(), Some("test"));
        }
        provider.insert("headers".into(), yaml::parse("user-agent: my-relay/2")?);
        sync_user_agent(&mut provider, None)?;
        assert_eq!(provider["headers"].as_object().unwrap().len(), 1);
        assert_eq!(
            provider["headers"]["user-agent"].as_str(),
            Some("my-relay/2")
        );
        Ok(())
    }
}
