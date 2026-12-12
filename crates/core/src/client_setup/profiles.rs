//! Named client model selections. Native files, credentials and arbitrary paths never enter the library.
use super::{Client, Edit, config, listed_models, native_settings, prepare};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
};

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

fn validate(config: &config::Config, profile: &Profile) -> Result<()> {
    ensure!(!profile.is_empty(), "select at least one client");
    let listed: HashSet<_> = listed_models(config)?.into_iter().collect();
    for (client, models) in profile {
        Client::parse(client)?;
        ensure!(!models.is_empty(), "{client} needs at least one model");
        let mut seen = HashSet::new();
        for model in models {
            ensure!(
                listed.contains(model),
                "{client} model {model:?} is no longer listed"
            );
            ensure!(seen.insert(model), "duplicate {client} model {model:?}");
        }
    }
    Ok(())
}

fn checked(data: &Path, previous: &str) -> Result<(Library, Option<String>)> {
    let (library, original) = load(data)?;
    ensure!(
        encode(&library)? == previous,
        "client profiles changed on disk, reload before continuing"
    );
    Ok((library, original))
}

pub fn save(data: &Path, previous: &str, name: &str, profile: Option<Profile>) -> Result<String> {
    ensure!(
        !name.is_empty()
            && name == name.trim()
            && name.len() <= 128
            && !name.chars().any(char::is_control),
        "invalid client profile name"
    );
    let _guard = native_settings::lock(data)?;
    let (mut library, original) = checked(data, previous)?;
    if let Some(profile) = profile {
        validate(&config::load(data)?, &profile)?;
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
    let _guard = native_settings::lock(data)?;
    let (mut library, _) = checked(data, previous)?;
    let profile = library.remove(name).context("unknown client profile")?;
    let config = config::load(data)?;
    validate(&config, &profile)?;
    let catalog = super::native_protocols(&config, &config.resolved_groups())?;
    let mut edits = Vec::new();
    let mut files = HashSet::new();
    let mut paths = Vec::new();
    for (id, models) in profile {
        let client = Client::parse(&id)?;
        let (path, changes) = prepare(
            data,
            &config,
            &catalog,
            client,
            Some(&models[0]),
            None,
            &models,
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
