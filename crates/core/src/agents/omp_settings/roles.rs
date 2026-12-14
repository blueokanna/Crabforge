use super::yaml;
use super::{configuration, persist, scope, source, thinking::single_model};
use crate::{
    agents::{omp_catalog, omp_profiles},
    config::Config,
};
use anyhow::{Context, Result, ensure};
use nextjson::{Map, Value};
use nextjson::{NsonDeserialize, NsonSerialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{ErrorKind, Write},
    path::Path,
};

pub const ROLES: &[&str] = &[
    "default", "task", "smol", "slow", "plan", "vision", "advisor", "commit", "tiny", "memory",
];

#[derive(NsonDeserialize, NsonSerialize)]
pub struct Roles {
    pub assignments: BTreeMap<String, Option<nextjson::Value>>,
    pub models: Vec<String>,
    // Legacy editor snapshots used JSON null for both missing and explicit YAML null.
    explicit_nulls: Option<BTreeSet<String>>,
}

fn gateway_catalog(cfg: &Config) -> Result<crate::gateway::AgentCatalog> {
    crate::gateway::AgentCatalog::new(cfg, &cfg.resolved_groups(), "omp")
}

pub fn read_roles(home: &Path, cfg: &Config) -> Result<Roles> {
    let (_, text) = source(home)?;
    let root = configuration(&text)?;
    let roles = root
        .get("modelRoles")
        .map(|v| v.as_object().context("modelRoles must be a mapping"))
        .transpose()?;
    let assignments: BTreeMap<String, Option<nextjson::Value>> = ROLES
        .iter()
        .map(|&name| Ok((name.into(), assignment(roles.and_then(|r| r.get(name))))))
        .collect::<Result<_>>()?;
    let mut models: BTreeSet<_> = gateway_catalog(cfg)?
        .ids
        .into_iter()
        .map(|id| format!("crabforge/{id}"))
        .collect();
    if let Some((_, _, catalog)) = omp_catalog::read_catalog(home)?
        && let Some(providers) = catalog.get("providers").and_then(Value::as_object)
    {
        for (name, provider) in providers.iter() {
            if name == "crabforge" {
                continue;
            };
            if let Some(entries) = provider.get("models").and_then(Value::as_array) {
                models.extend(
                    entries
                        .iter()
                        .filter_map(|m| m.get("id")?.as_str().filter(|id| !id.is_empty()))
                        .map(|id| format!("{name}/{id}")),
                );
            }
        }
    }
    let mut providers = BTreeSet::new();
    for assigned in assignments.values().flatten() {
        let values = assigned
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(std::slice::from_ref(assigned));
        for entry in values
            .iter()
            .filter_map(nextjson::Value::as_str)
            .flat_map(|v| v.split(','))
        {
            let entry = entry.trim();
            if let Some((name, _)) = entry.split_once('/')
                && name != "crabforge"
            {
                if let Some(role) = single_model(entry) {
                    models.insert(role.model);
                }
                providers.insert(name);
            }
        }
    }
    super::registry::add_provider_models(providers, &mut models);
    Ok(Roles {
        assignments,
        models: models.into_iter().collect(),
        explicit_nulls: Some(
            ROLES
                .iter()
                .copied()
                .filter(|name| roles.and_then(|r| r.get(name)).is_some_and(Value::is_null))
                .map(str::to_owned)
                .collect(),
        ),
    })
}

fn assignment(node: Option<&Value>) -> Option<Value> {
    node.filter(|v| !v.is_null()).cloned()
}

fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        result => Ok(result?),
    }
}

pub(super) fn forget_advisor_enable(home: &Path) -> Result<()> {
    remove_file(&home.join("crabforge-advisor-enabled"))
}

fn on_gateway(value: &Value) -> bool {
    value
        .as_str()
        .and_then(single_model)
        .is_some_and(|v| v.model.starts_with("crabforge/"))
}

fn references_gateway(value: &Value) -> bool {
    match value {
        Value::String(s) => s.split(',').any(|s| s.trim().starts_with("crabforge/")),
        Value::Array(s) => s.iter().any(references_gateway),
        Value::Object(m) => m.iter().any(|(k, v)| {
            k.split(',').any(|s| s.trim().starts_with("crabforge/")) || references_gateway(v)
        }),
        _ => false,
    }
}

fn needs_provider(root: &Map) -> bool {
    let referenced = [
        root.get("modelRoles"),
        root.get("retry").and_then(|v| v.get("fallbackChains")),
        root.get("task").and_then(|v| v.get("agentModelOverrides")),
    ];
    referenced.into_iter().flatten().any(references_gateway)
        || root
            .get("enabledModels")
            .and_then(Value::as_array)
            .is_some_and(|list| list.iter().any(|v| v.is_object() && references_gateway(v)))
}

// Keep just the role section. A restore may reuse its spelling only when
// replaying the current selection produces the exact bytes still on disk.
fn role_section(text: &str) -> Option<&str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let start = if text.starts_with("modelRoles:") {
        0
    } else {
        text.find("\nmodelRoles:")? + 1
    };
    let mut lines = text[start..].split_inclusive('\n');
    let first = lines.next()?;
    let len = first.len()
        + lines
            .take_while(|line| line.starts_with(' '))
            .map(str::len)
            .sum::<usize>();
    Some(&text[start..start + len])
}

fn remember(home: &Path, path: &Path, current: Option<&Value>, source: &str) -> Result<()> {
    let mut saved = Map::new();
    if let Some(value) = current {
        saved.insert("previous".into(), value.clone());
        if let Some(section) = role_section(source) {
            saved.insert("layout".into(), section.into());
        }
    }
    let text = yaml::render(&Value::Object(saved))?;
    ensure!(
        configuration(&text)?.get("previous") == current,
        "could not preserve the previous role assignment"
    );
    let mut tmp = tempfile::NamedTempFile::new_in(home)?;
    tmp.write_all(text.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

fn recalled(path: &Path) -> Result<Option<(Value, Option<String>)>> {
    let Some(text) = omp_profiles::read_text(path)? else {
        return Ok(None);
    };
    let mut saved = configuration(&text)?;
    let layout = saved
        .get("layout")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(saved.remove("previous").map(|v| (v, layout)))
}

/// Save one role while keeping the model catalog and its profile under the same lock.
pub fn save_role(
    home: &Path,
    cfg: &Config,
    name: &str,
    pick: Option<&str>,
    previous: Option<&Roles>,
) -> Result<()> {
    ensure!(ROLES.contains(&name), "unknown Oh My Pi role {name:?}");
    ensure!(
        pick.is_none_or(|p| !p.trim().is_empty() && !p.chars().any(char::is_control)),
        "invalid Oh My Pi model"
    );
    // A cold Bun launch may take several seconds. Never hold the profile lock
    // across an external process, including for a role that keeps other roles.
    let version = omp_profiles::installed()
        .ok()
        .and_then(|c| omp_catalog::installed_version(&c));
    let _lock = omp_profiles::lock(home)?;
    let (path, text) = source(home)?;
    let mut expected = configuration(&text)?;
    let current = expected
        .get("modelRoles")
        .map(|v| v.as_object().context("modelRoles must be a mapping"))
        .transpose()?
        .and_then(|v| v.get(name))
        .cloned();
    if let Some(old) = previous {
        let explicit_null = current.as_ref().is_some_and(Value::is_null);
        let current = assignment(current.as_ref());
        ensure!(
            old.explicit_nulls
                .as_ref()
                .is_none_or(|nulls| nulls.contains(name) == explicit_null)
                && old
                    .assignments
                    .get(name)
                    .is_some_and(|v| super::snapshot::same(v.as_ref(), current.as_ref())),
            "{name} role changed on disk; reopen the profile"
        );
    }
    let backup = home.join(format!("crabforge-role-{name}.yml"));
    crate::client_setup::check_gateway_file(&backup)?;
    let was_gateway = current.as_ref().is_some_and(on_gateway);
    let restore = if pick.is_none() && was_gateway {
        recalled(&backup)?
    } else {
        None
    };
    let picked = pick.map(str::trim).map(|s| {
        let old = current
            .as_ref()
            .and_then(Value::as_str)
            .and_then(single_model);
        match (single_model(s), old) {
            (Some(new), Some(old))
                if new.level.is_none() && new.model != old.model && old.level.is_some() =>
            {
                format!("{s}:{}", old.level.unwrap())
            }
            _ => s.to_owned(),
        }
    });
    let value = match (&picked, &restore) {
        (Some(s), _) => Some(Value::from(s)),
        (_, Some((value, _))) => Some(value.clone()),
        _ => None,
    };
    let crate::gateway::AgentCatalog { ids, protocols } = gateway_catalog(cfg)?;
    if let Some(role) = picked.as_deref().and_then(single_model)
        && let Some(id) = role.model.strip_prefix("crabforge/")
    {
        ensure!(
            ids.iter().any(|i| i == id),
            "model is missing from the gateway configuration: {id}"
        );
    }
    let takeover = value.as_ref().is_some_and(on_gateway) && !was_gateway;
    if let Some(v) = &value {
        yaml::section(&mut expected, "modelRoles")?.insert(name.into(), v.clone());
    } else if let Some(roles) = expected
        .get_mut("modelRoles")
        .and_then(Value::as_object_mut)
    {
        roles.remove(name);
        if roles.is_empty() {
            expected.remove("modelRoles");
        }
    }
    if name == "default"
        && let Some(role) = picked.as_deref().and_then(single_model)
    {
        scope::include_default(&mut expected, &role.model)?;
    }
    let marker = home.join("crabforge-advisor-enabled");
    let mut enabled_by_pick = false;
    if name == "advisor" {
        let enabled = expected.get("advisor").and_then(|v| v.get("enabled"));
        if picked.is_some() && enabled.is_none() {
            yaml::section(&mut expected, "advisor")?.insert("enabled".into(), true.into());
            enabled_by_pick = true;
        } else if picked.is_none()
            && crate::client_setup::check_gateway_file(&marker)?
            && enabled.and_then(Value::as_bool) == Some(true)
        {
            let advisor = expected
                .get_mut("advisor")
                .and_then(Value::as_object_mut)
                .context("invalid advisor settings")?;
            advisor.remove("enabled");
            if advisor.is_empty() {
                expected.remove("advisor");
            }
        }
    }
    let used = needs_provider(&expected);
    if !used {
        scope::without_gateway(&mut expected)?;
    }
    let expected = Value::Object(expected);
    let mut rendered = yaml::edit(&text, &expected)?;
    if let Some((_, Some(layout))) = restore
        && let Some(live) = role_section(&text)
        && let Some(updated) = role_section(&rendered)
        && let Ok(selected) = yaml::parse(live)
        && yaml::edit(&layout, &selected).is_ok_and(|replayed| replayed == live)
    {
        let candidate = rendered.replacen(updated, &layout, 1);
        if yaml::parse(&candidate).is_ok_and(|v| crate::json::equivalent(&v, &expected)) {
            rendered = candidate;
        }
    }
    let removal = if used {
        ensure!(
            cfg.listen.port() != 0,
            "configure a fixed gateway port before setting a gateway role"
        );
        omp_catalog::write_provider(
            home,
            &ids,
            &crate::client_setup::gateway_root(cfg.listen, "omp"),
            &protocols,
            version.as_ref(),
        )?;
        None
    } else {
        Some(omp_catalog::prepare_removal(home)?)
    };
    if takeover {
        remember(home, &backup, current.as_ref(), &text)?;
    }
    persist(home, &path, &text, &rendered)?;
    if enabled_by_pick {
        let mut tmp = tempfile::NamedTempFile::new_in(home)?;
        tmp.write_all(b"1")?;
        tmp.persist(&marker)?;
    }
    if let Some(remove) = removal {
        remove()?;
        remove_file(&home.join("crabforge-scope-history.json"))?;
    }
    if !value.as_ref().is_some_and(on_gateway) {
        remove_file(&backup)?;
    }
    if name == "advisor" && picked.is_none() {
        forget_advisor_enable(home)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config::parse(r#"{"providers":[{"id":"local","models":["a", "qwen3:8b"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}"#).unwrap()
    }

    #[test]
    fn credential_conflict_preserves_the_role_and_its_restore_point() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let cfg = config();
        let path = home.join("config.yml");
        let backup = home.join("crabforge-role-task.yml");
        let catalog = home.join("models.yml");
        let personal = "providers: {crabforge: {apiKey: PERSONAL}}\n";
        fs::write(&path, "modelRoles: {task: original/model}\n")?;
        fs::write(&catalog, personal)?;
        assert!(save_role(home, &cfg, "task", Some("crabforge/local/a"), None).is_err());
        assert!(!backup.exists());
        fs::remove_file(&catalog)?;
        save_role(home, &cfg, "task", Some("crabforge/local/a"), None)?;
        let saved = fs::read(&backup)?;
        let assigned = fs::read(&path)?;
        fs::write(&catalog, personal)?;
        assert!(save_role(home, &cfg, "task", None, None).is_err());
        assert_eq!(fs::read(backup)?, saved);
        assert_eq!(fs::read(path)?, assigned);
        assert_eq!(fs::read_to_string(catalog)?, personal);
        Ok(())
    }

    #[test]
    fn restores_flow_and_block_fallbacks_after_multiple_picks() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let cfg = config();
        let path = home.join("config.yaml");
        for node in [
            "[other/x, other/y:low]",
            "\n    - other/x\n    - other/y:low",
        ] {
            fs::write(
                &path,
                format!("# personal\nmodelRoles:\n  task: {node}\n  slow: other/qwen3:8b:high\n"),
            )?;
            let before = read_roles(home, &cfg)?;
            save_role(home, &cfg, "task", Some("crabforge/local/a"), Some(&before))?;
            assert!(save_role(home, &cfg, "task", None, Some(&before)).is_err());
            save_role(home, &cfg, "task", Some("crabforge/local/qwen3:8b"), None)?;
            save_role(home, &cfg, "task", None, None)?;
            let state = read_roles(home, &cfg)?;
            assert_eq!(before.assignments, state.assignments);
            let restored = fs::read_to_string(&path)?;
            assert!(restored.contains(node.trim_start()), "{restored}");
            assert!(restored.contains("# personal"));
            save_role(home, &cfg, "slow", Some("crabforge/local/qwen3:8b"), None)?;
            assert_eq!(
                read_roles(home, &cfg)?.assignments["slow"],
                Some("crabforge/local/qwen3:8b:high".into())
            );
            save_role(home, &cfg, "slow", None, None)?;
        }
        Ok(())
    }

    #[test]
    fn editor_snapshots_preserve_null_and_compare_nested_objects_by_key() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let path = home.join("config.yml");
        let cfg = config();
        let snapshot = || -> Result<Roles> {
            let json = nextjson::to_string(&read_roles(home, &cfg)?).map_err(anyhow::Error::msg)?;
            nextjson::from_str(&json).map_err(anyhow::Error::msg)
        };
        let missing = snapshot()?;
        fs::write(&path, "modelRoles: {task: null}\n")?;
        assert!(
            save_role(
                home,
                &cfg,
                "task",
                Some("crabforge/local/a"),
                Some(&missing)
            )
            .is_err()
        );
        let null = snapshot()?;
        save_role(home, &cfg, "task", Some("crabforge/local/a"), Some(&null))?;
        save_role(home, &cfg, "task", None, None)?;
        assert_eq!(
            configuration(&fs::read_to_string(&path)?)?["modelRoles"]["task"],
            Value::Null
        );
        fs::write(&path, "modelRoles: {task: {models: [a,b], priority: 1}}\n")?;
        let prior = snapshot()?;
        fs::write(&path, "modelRoles: {task: {priority: 1, models: [b,a]}}\n")?;
        assert!(save_role(home, &cfg, "task", Some("crabforge/local/a"), Some(&prior)).is_err());
        fs::write(&path, "modelRoles: {task: {priority: 1, models: [a,b]}}\n")?;
        save_role(home, &cfg, "task", Some("crabforge/local/a"), Some(&prior))?;
        save_role(home, &cfg, "task", None, None)?;
        assert_eq!(
            fs::read_to_string(&path)?,
            "modelRoles: {task: {priority: 1, models: [a,b]}}\n"
        );
        Ok(())
    }

    #[test]
    fn retaking_an_externally_edited_role_backs_up_the_new_assignment() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let cfg = config();
        let path = home.join("config.yml");
        fs::write(&path, "modelRoles: {task: first/model}\n")?;
        save_role(home, &cfg, "task", Some("crabforge/local/a"), None)?;
        let previous = read_roles(home, &cfg)?;
        let edited = "modelRoles: {task: [new/first, new/second:high]}\n";
        fs::write(&path, edited)?;
        assert!(
            save_role(
                home,
                &cfg,
                "task",
                Some("crabforge/local/a"),
                Some(&previous)
            )
            .is_err()
        );
        assert_eq!(fs::read_to_string(&path)?, edited);
        save_role(home, &cfg, "task", Some("crabforge/local/a"), None)?;
        save_role(home, &cfg, "task", None, None)?;
        assert_eq!(fs::read_to_string(path)?, edited);
        Ok(())
    }

    #[test]
    fn default_scope_and_advisor_follow_role_ownership() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        let cfg = config();
        let path = home.join("config.yml");
        fs::write(
            &path,
            "enabledModels:\n  - other/x\n  - crabforge/old\n  - {path: p, models: [other/y]}\n",
        )?;
        save_role(home, &cfg, "default", Some("crabforge/local/a"), None)?;
        let root = configuration(&fs::read_to_string(&path)?)?;
        assert_eq!(root["enabledModels"][2].as_str(), Some("crabforge/**"));
        save_role(home, &cfg, "advisor", Some("crabforge/local/a"), None)?;
        assert_eq!(super::super::read_advisor(home)?.review, "turn");
        save_role(home, &cfg, "advisor", None, None)?;
        assert_eq!(super::super::read_advisor(home)?.review, "inherit");
        save_role(home, &cfg, "advisor", Some("other/y"), None)?;
        super::super::save_advisor(
            home,
            None,
            &super::super::AdvisorChanges {
                review: Some("agent-end".into()),
                ..Default::default()
            },
        )?;
        save_role(home, &cfg, "advisor", None, None)?;
        assert_eq!(super::super::read_advisor(home)?.review, "agent-end");
        save_role(home, &cfg, "default", None, None)?;
        let root = configuration(&fs::read_to_string(&path)?)?;
        assert!(root.get("modelRoles").is_none());
        assert_eq!(root["enabledModels"].as_array().unwrap().len(), 2);
        assert!(!fs::read_to_string(home.join("models.yml"))?.contains("crabforge"));
        for enabled in [true, false] {
            fs::write(
                &path,
                format!("advisor: {{enabled: {enabled}, reviewMode: agent-end}}\n"),
            )?;
            save_role(home, &cfg, "advisor", Some("crabforge/local/a"), None)?;
            save_role(home, &cfg, "advisor", None, None)?;
            let settings = configuration(&fs::read_to_string(&path)?)?;
            assert_eq!(settings["advisor"]["enabled"].as_bool(), Some(enabled));
            assert_eq!(
                settings["advisor"]["reviewMode"].as_str(),
                Some("agent-end")
            );
        }
        Ok(())
    }
}
