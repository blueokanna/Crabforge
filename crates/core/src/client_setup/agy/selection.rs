//! The interactive CLI writes its /model choice to the user's settings even
//! when --settings supplies a temporary menu. Only reconcile names offered
//! by this launch. Never copy the user's settings into the gateway menu.
use super::{Client, Profile, config, native_settings, supported};
use crate::client_setup::{jsonc, listed_models};
use anyhow::{Context, Result, ensure};
use nextjson::Value;
use std::path::{Path, PathBuf};

pub(super) struct Selection {
    file: PathBuf,
    original: Option<Value>,
    saved: Option<String>,
    menu: Vec<(String, u8)>,
}

impl Selection {
    pub(super) fn capture(home: &Path, saved: Option<String>) -> Result<Self> {
        let file = home
            .canonicalize()?
            .join(".gemini/antigravity-cli/settings.json");
        let original = native_settings::read(&file)?
            .map(|text| jsonc::unique_document(&text))
            .transpose()?
            .and_then(|doc| doc.get("model").cloned());
        ensure!(
            original.as_ref().is_none_or(Value::is_string),
            "invalid native agy model"
        );
        Ok(Self {
            file,
            original,
            saved,
            menu: Vec::new(),
        })
    }

    pub(super) fn offer(&mut self, id: String, efforts: u8) {
        self.menu.push((id, efforts));
    }

    fn resolve<'a>(&self, name: &'a str) -> Option<(&'a str, &'a str)> {
        let id = name.strip_prefix("crabforge/")?;
        if self.menu.iter().any(|(model, _)| model == id) {
            return Some((id, ""));
        }
        let (model, level) = id.rsplit_once(':')?;
        let bit = 1 << config::effort::rank(level)?;
        (supported(level)
            && self
                .menu
                .iter()
                .any(|(id, levels)| id == model && levels & bit != 0))
        .then_some((model, level))
    }

    pub(super) fn finish(self, data: &Path, selected: &str) -> Result<()> {
        let Some(text) = native_settings::read(&self.file)? else {
            return Ok(());
        };
        let doc = jsonc::unique_document(&text)?;
        let Some(name) = doc.get("model").and_then(Value::as_str) else {
            return Ok(());
        };
        let Some((model, effort)) = self.resolve(name) else {
            return Ok(());
        };
        if self.original.as_ref() == doc.get("model")
            || doc
                .pointer("/customModelsConfig/customModels")
                .and_then(Value::as_object)
                .is_some_and(|items| {
                    items.iter().any(|(key, entry)| {
                        key == name || entry.get("label").and_then(Value::as_str) == Some(name)
                    })
                })
        {
            return Ok(());
        }
        let updated = jsonc::parse(&text, &[])?
            .context("expected native agy settings")?
            .edit(&text, "model", self.original.as_ref())?;
        native_settings::write(&self.file, Some(&text), Some(&updated))?;

        let Some(before) = self.saved.filter(|_| name != selected) else {
            return Ok(());
        };
        let _lock = native_settings::lock(data)?;
        let file = native_settings::path(&Client::Agy.default_path(data)?)?;
        if native_settings::read(&file)?.as_ref() != Some(&before) {
            return Ok(());
        }
        let _settings = config::settings_lock(data)?;
        let cfg = config::load(data)?;
        let (listed, catalog) = listed_models(&cfg, &cfg.resolved_groups())?;
        ensure!(
            listed.iter().any(|id| id == model) || cfg.is_variant_id(model),
            "selected agy model is no longer listed"
        );
        let mut profile = Profile::parse(&before, Client::Agy)?;
        profile.resolve(&cfg, &catalog);
        profile.select(Client::Agy, &cfg, &catalog, model, effort)?;
        native_settings::write(&file, Some(&before), Some(&profile.encode()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client_setup::agy::prepare;
    use nextjson::json;
    use std::fs;

    fn setup(root: &Path) -> Result<(config::Config, PathBuf, PathBuf)> {
        let settings = json!({"listen":"127.0.0.1:3322", "no_auto_groups":true,
            "providers":[{"id":"p","models":["lead","other","other:low","outside","gemini-base"],
            "model_reasoning_levels":{"other":["low","high"]},"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]});
        config::save(root, &config::snapshot(root)?, &settings.to_string())?;
        let native = root.join(".gemini/antigravity-cli/settings.json");
        fs::create_dir_all(native.parent().unwrap())?;
        let saved = root.join("agy-gateway.json");
        fs::write(
            &saved,
            r#"{"model":"p/lead","effort":"","models":["p/lead","p/other","p/other:low"]}"#,
        )?;
        Ok((config::load(root)?, native, saved))
    }

    #[test]
    fn agy_model_picker_restores_native_selection_and_respects_saved_menu() -> Result<()> {
        let scratch = tempfile::tempdir()?;
        let root = scratch.path();
        let (cfg, native, saved) = setup(root)?;
        let personal = r#"{"model":"personal","customModelsConfig":{"customModels":{"personal":{"modelName":"private-value"}}}}"#;
        fs::write(&native, personal)?;
        let open = || prepare(root, &cfg, None, None, Some(root));
        let session = open()?;
        let menu = fs::read_to_string(session.settings.path())?;
        assert!(!menu.contains("private-value") && !menu.contains("\"label\""));
        assert_eq!(fs::read_to_string(&native)?, personal);
        let current = "\u{feff}{\r\n  // other edits\r\n  \"trustedWorkspaces\": [\"new\"],\r\n  \"model\": \"crabforge/p/other:high\"\r\n}\r\n";
        fs::write(&native, current)?;
        session.finish(root)?;
        assert_eq!(
            fs::read_to_string(&native)?,
            current.replace("crabforge/p/other:high", "personal")
        );
        let profile = || Profile::parse(&fs::read_to_string(&saved)?, Client::Agy);
        assert_eq!(profile()?.model, "p/other");
        assert_eq!(profile()?.effort, "high");
        let session = open()?;
        assert_eq!(session.selected, "crabforge/p/other:high");
        fs::write(&native, current.replace(":high", ":low"))?;
        session.finish(root)?;
        assert_eq!(profile()?.model, "p/other:low");
        assert!(profile()?.effort.is_empty());
        assert_eq!(
            profile()?.models.unwrap(),
            ["p/lead", "p/other", "p/other:low"]
        );
        for other in [
            "p/lead",
            "gemini-3.8-flash",
            "crabforge/p/outside",
            "crabforge/p/other:max",
        ] {
            let session = open()?;
            let edited = json!({"model":other}).to_string();
            fs::write(&native, &edited)?;
            session.finish(root)?;
            assert_eq!(fs::read_to_string(&native)?, edited);
            assert_eq!(profile()?.model, "p/other:low");
        }
        Ok(())
    }

    #[test]
    fn agy_picker_preserves_explicit_launches_personal_names_and_concurrent_saves() -> Result<()> {
        let scratch = tempfile::tempdir()?;
        let root = scratch.path();
        let (mut cfg, native, saved) = setup(root)?;
        let original = fs::read(&saved)?;
        let session = prepare(root, &cfg, Some("p/lead"), None, Some(root))?;
        let menu = fs::read_to_string(session.settings.path())?;
        assert!(!menu.contains("crabforge/gemini-base"));
        assert!(menu.contains("crabforge/p/gemini-base"));
        let picked = r#"{"model":"crabforge/p/other","keep":true}"#;
        fs::write(&native, picked)?;
        session.finish(root)?;
        assert_eq!(fs::read_to_string(&native)?, r#"{"keep":true}"#);
        assert_eq!(fs::read(&saved)?, original);
        let session = prepare(root, &cfg, None, None, Some(root))?;
        let personal = r#"{"model":"crabforge/p/other","customModelsConfig":{"customModels":{"mine":{"label":"crabforge/p/other"}}}}"#;
        fs::write(&native, personal)?;
        session.finish(root)?;
        assert_eq!(fs::read_to_string(&native)?, personal);
        assert_eq!(fs::read(&saved)?, original);
        fs::write(&native, r#"{"model":"local"}"#)?;
        let session = prepare(root, &cfg, None, None, Some(root))?;
        let newer = r#"{"model":"p/outside","effort":""}"#;
        fs::write(&saved, newer)?;
        fs::write(&native, picked)?;
        session.finish(root)?;
        assert_eq!(
            fs::read_to_string(&native)?,
            picked.replace("crabforge/p/other", "local")
        );
        assert_eq!(fs::read_to_string(&saved)?, newer);
        cfg.agy_subagent = "p/other".into();
        assert!(prepare(root, &cfg, Some("gemini-base"), None, None).is_err());
        assert!(prepare(root, &cfg, Some("p/gemini-base"), None, None).is_ok());
        Ok(())
    }
}
