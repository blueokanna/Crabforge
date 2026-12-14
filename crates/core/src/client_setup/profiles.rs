//! Named client model selections. Native files, credentials and arbitrary paths never enter the library.
use super::{Client, Edit, config, listed_models, native_settings, prepare};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
};

mod sync;
pub(crate) use sync::sync;

/// The first model in each list is the default for clients supporting a default.
pub type Profile = BTreeMap<String, Vec<String>>;
type Library = BTreeMap<String, Profile>;

fn load(data: &Path) -> Result<(Library, Option<String>)> {
    let file = native_settings::path(&data.join("client-profiles.json"))?;
    let text = native_settings::read(&file)?;
    let library =
        nextjson::from_str(text.as_deref().unwrap_or("{}")).map_err(anyhow::Error::msg)?;
    Ok((library, text))
}

fn encode(library: &Library) -> Result<String> {
    nextjson::to_string_pretty(library).map_err(anyhow::Error::msg)
}

pub fn snapshot(data: &Path) -> Result<String> {
    let _guard = native_settings::lock(data)?;
    encode(&load(data)?.0)
}

fn validate(config: &config::Config, profile: &mut Profile) -> Result<super::Catalog> {
    ensure!(!profile.is_empty(), "select at least one client");
    let groups = config.resolved_groups();
    let (models, catalog) = listed_models(config, &groups)?;
    let listed: HashSet<_> = models.into_iter().collect();
    for (client, models) in profile {
        let target = Client::parse(client)?;
        ensure!(!models.is_empty(), "{client} needs at least one model");
        let mut seen = HashSet::new();
        for model in models {
            if !listed.contains(model)
                && !config.is_variant_id(model)
                && let Some(current) = groups.client_reference(config, model)
            {
                *model = current;
            }
            ensure!(
                listed.contains(model)
                    || config.is_variant_id(model) && catalog.get(model).is_some_and(|p| p.text),
                "{client} model {model:?} is no longer listed"
            );
            if target == Client::Gemini {
                super::check_gemini_model(config.listen, model)?;
            } else if target == Client::Agy {
                super::agy::check_model(model)?;
            }
            ensure!(
                seen.insert(model.as_str()),
                "duplicate {client} model {model:?}"
            );
        }
    }
    Ok(catalog)
}

fn checked(data: &Path, previous: &str) -> Result<(Library, Option<String>)> {
    let (library, original) = load(data)?;
    ensure!(
        encode(&library)? == previous,
        "client profiles changed on disk, reload before continuing"
    );
    Ok((library, original))
}

fn validate_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name == name.trim()
            && name.len() <= 128
            && !name.chars().any(char::is_control),
        "invalid client profile name"
    );
    Ok(())
}

pub fn save(data: &Path, previous: &str, name: &str, profile: Option<Profile>) -> Result<String> {
    validate_name(name)?;
    let _guard = native_settings::lock(data)?;
    let (mut library, original) = checked(data, previous)?;
    if let Some(mut profile) = profile {
        validate(&config::load(data)?, &mut profile)?;
        library.insert(name.into(), profile);
    } else {
        library.remove(name).context("unknown client profile")?;
    }
    let text = encode(&library)?;
    let path = native_settings::path(&data.join("client-profiles.json"))?;
    native_settings::write(&path, original.as_deref(), Some(&text))?;
    Ok(text)
}

pub fn apply(data: &Path, previous: &str, name: &str) -> Result<Vec<PathBuf>> {
    let mut guard = native_settings::lock(data)?;
    let (mut library, _) = checked(data, previous)?;
    let mut profile = library.remove(name).context("unknown client profile")?;
    // A cold CLI can take seconds. Recheck the reviewed library after probing.
    let qwen_major = if profile.contains_key("qwen") {
        drop(guard);
        let version = super::qwen::installed_major(None);
        guard = native_settings::lock(data)?;
        checked(data, previous)?;
        version
    } else {
        None
    };
    let _guard = guard;
    let config = config::load(data)?;
    let catalog = validate(&config, &mut profile)?;
    let mut edits = Vec::new();
    let mut files = HashSet::new();
    let mut paths = Vec::new();
    for (id, models) in profile {
        let client = Client::parse(&id)?;
        let filtered;
        let metadata = if client == Client::Antigravity {
            &catalog
        } else {
            filtered = super::for_client(&config, client, &catalog, &models);
            &filtered
        };
        let (path, changes) = prepare(
            data,
            &config,
            metadata,
            client,
            super::Options {
                model: Some(&models[0]),
                ..Default::default()
            },
            &models,
            qwen_major,
        )
        .with_context(|| format!("cannot configure {id}"))?;
        paths.push(path);
        for edit in changes {
            ensure!(
                files.insert(edit.file.clone()),
                "two clients share a settings file"
            );
            edits.push(edit);
        }
    }
    commit(&edits)?;
    Ok(paths)
}

pub(super) fn commit(edits: &[Edit]) -> Result<()> {
    for (index, edit) in edits.iter().enumerate() {
        if let Err(error) = edit.commit() {
            let mut conflicts = Vec::new();
            for old in edits[..index].iter().rev() {
                if old.before.as_deref() != Some(&old.updated)
                    && native_settings::write(&old.file, Some(&old.updated), old.before.as_deref())
                        .is_err()
                {
                    conflicts.push(old.file.display().to_string());
                }
            }
            if !conflicts.is_empty() {
                return Err(error.context(format!("unable to roll back {}", conflicts.join(", "))));
            }
            return Err(error);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grok_launcher_follows_renames_and_advertises_only_the_requested_hidden_variant() -> Result<()>
    {
        use crate::{client_setup::launch_profile, gateway::AgentCatalog};
        let root = tempfile::tempdir()?;
        let cfg = config::Config::parse(
            r#"{
            "listen":"127.0.0.1:4312", "former_providers":{"old":"team"},
            "providers":[{"id":"team","models":["v4","chat","embedding-3"],
                "endpoints":{"chat":"https://relay.example/v1"},
                "model_reasoning_levels":{"v4":["low","high"]},
                "model_variants":{"v4":{"bare":false,"ids":["v4-low","v4-high"]}}}],
            "groups":{"work":["team/chat","team/v4"]},"group_unlists":["work"]
        }"#,
        )?
        .renamed_model_id("team/chat", Some("daily"))?
        .renamed_group("work", "current")?;
        for (old, current) in [
            ("old/chat", "team/daily"),
            ("old/v4-high", "team/v4-high"),
            ("group/work", "group/current"),
        ] {
            let (catalog, selected) = AgentCatalog::for_launch(&cfg, "grok", old)?;
            assert_eq!(selected, current);
            assert!(
                catalog
                    .ids
                    .iter()
                    .all(|id| id == current || id == "group/current"),
                "{:?}",
                catalog.ids
            );
            let (home, default) = launch_profile(
                root.path(),
                &cfg,
                Client::Grok,
                &catalog.ids,
                &selected,
                &catalog.protocols,
            )?;
            let file = std::fs::read_to_string(home.join("config.toml"))?;
            let doc = crate::toml_config::parse(&file)?;
            assert_eq!(default, format!("crabforge/{current}"));
            assert_eq!(doc["models"]["default"].as_str(), Some(default.as_str()));
            let models = doc["model"].as_object().unwrap();
            assert_eq!(models.len(), catalog.ids.len());
            assert_eq!(models[&default]["model"].as_str(), Some(current));
        }
        assert!(AgentCatalog::for_launch(&cfg, "qwen", "old/embedding-3").is_err());
        Ok(())
    }

    #[test]
    fn profiles_follow_renamed_groups_and_only_offer_conversational_models() -> Result<()> {
        let config = config::Config::parse(r#"{
            "listen":"127.0.0.1:4312",
            "providers":[{"id":"p","models":["art","embedding-3","chat","other"],
                "endpoints":{"chat":"https://example.org/v1"},
                "contexts":{"art":300000,"chat":32000,"other":64000},
                "outputs":{"art":10,"chat":4000,"other":8000},
                "catalog_specs":{"art":{"modalities":{"output":["image"]}},
                "chat":{"modalities":{"input":["image","text"]}},"other":{"modalities":{"input":["image","text"]}}}}],
            "model_efforts":{"p/chat":["low","medium","high"],"p/other":["low","high"]},
            "groups":{"team":["p/art","p/chat","p/other"],"nested":["group/team","p/embedding-3"],"media":["p/art"]}
        }"#)?.renamed_group("team","current")?;
        let mut selected = Profile::from([("grok".into(), vec!["group/team".into()])]);
        let catalog = validate(&config, &mut selected)?;
        assert_eq!(selected["grok"], ["group/current"]);
        let choices = super::super::available_models(&config)?;
        for name in ["group/current", "group/nested"] {
            assert!(choices.iter().any(|id| id == name));
            let info = catalog[name];
            assert_eq!(
                (info.context_window(), info.max_output_tokens()),
                (Some(64000), Some(4000))
            );
            assert!(info.images);
            assert_eq!(info.efforts, (1 << 2) | (1 << 4));
        }
        for name in ["group/media", "p/art", "p/embedding-3"] {
            assert!(!choices.iter().any(|id| id == name));
            selected.insert("qwen".into(), vec![name.into()]);
            assert!(validate(&config, &mut selected).is_err());
        }
        selected.remove("qwen");
        selected.get_mut("grok").unwrap().push("group/team".into());
        assert!(validate(&config, &mut selected).is_err());
        let mut config = config;
        config.disabled_groups.insert("current".into());
        selected.insert("grok".into(), vec!["group/team".into()]);
        assert!(validate(&config, &mut selected).is_err());
        Ok(())
    }

    #[test]
    fn rollback_respects_concurrent_edits_to_later_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let edits = ["a", "b", "c"].map(|file| Edit {
            file: native_settings::path(&dir.path().join(file)).unwrap(),
            before: None,
            updated: "new".into(),
        });
        std::fs::write(&edits[2].file, "external edit")?;
        assert!(commit(&edits).is_err());
        assert!(!edits[0].file.exists() && !edits[1].file.exists());
        assert_eq!(std::fs::read_to_string(&edits[2].file)?, "external edit");
        Ok(())
    }
}
