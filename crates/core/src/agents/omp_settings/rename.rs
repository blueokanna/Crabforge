use super::yaml;
use super::{configuration, roles::ROLES, scope, source};
use crate::agents::{omp_catalog, omp_profiles};
use anyhow::{Context, Result, ensure};
use nextjson::{Map, Value};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
};

pub(crate) fn rename_provider(dir: &Path, from: &str, to: &str) -> Result<()> {
    let profiles = omp_profiles::installed().and_then(|cmd| omp_profiles::list(dir, &cmd));
    let homes = match profiles {
        Ok(profiles) => profiles.into_iter().map(|p| p.directory).collect(),
        Err(e)
            if e.downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.kind() == ErrorKind::NotFound) =>
        {
            vec![dir.join("agents/omp")]
        }
        Err(e) => return Err(e),
    };
    for home in homes.into_iter().filter(|p| p.is_dir()) {
        let _lock = omp_profiles::lock(&home)?;
        rename_profile(&home, from, to)
            .with_context(|| format!("updating {} after provider rename", home.display()))?;
    }
    Ok(())
}

fn rename_profile(home: &Path, from: &str, to: &str) -> Result<()> {
    let prefix = format!("crabforge/{from}/");
    let rename = |value: &str| {
        value
            .split(',')
            .map(|part| {
                let model = part.trim_start_matches([' ', '\t']);
                if let Some(rest) = model.strip_prefix(&prefix) {
                    format!("{}crabforge/{to}/{rest}", &part[..part.len() - model.len()])
                } else {
                    part.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    let (path, text) = source(home)?;
    let mut expected = configuration(&text)?;
    scope::rename_history(home, expected.get("enabledModels"), rename)?;
    for (parent, field) in [
        (None, "modelRoles"),
        (Some("retry"), "fallbackChains"),
        (None, "enabledModels"),
        (Some("task"), "agentModelOverrides"),
    ] {
        let value = match parent {
            Some(parent) => expected.get_mut(parent).and_then(|v| v.get_mut(field)),
            None => expected.get_mut(field),
        };
        if let Some(value) = value {
            edit_refs(value, &rename)?;
        }
    }
    if !text.is_empty() {
        let rendered = yaml::edit(&text, &Value::Object(expected))?;
        super::persist(home, &path, &text, &rendered)?;
    }
    for role in ROLES {
        let backup = home.join(format!("crabforge-role-{role}.yml"));
        if !crate::client_setup::check_gateway_file(&backup)? {
            continue;
        }
        let text = fs::read_to_string(&backup)?;
        let mut expected = configuration(&text)?;
        if let Some(value) = expected.get_mut("previous") {
            edit_refs(value, &rename)?;
        }
        let rendered = yaml::edit(&text, &Value::Object(expected))?;
        if rendered != text {
            let mut tmp = tempfile::NamedTempFile::new_in(home)?;
            tmp.write_all(rendered.as_bytes())?;
            tmp.as_file().sync_all()?;
            ensure!(
                fs::read_to_string(&backup)? == text,
                "saved {role} role changed on disk"
            );
            tmp.persist(backup)?;
        }
    }
    if let Some(path) = omp_catalog::catalog_path(home) {
        let text = fs::read_to_string(&path)?;
        let mut catalog = configuration(&text)?;
        if let Some(models) = catalog
            .get_mut("providers")
            .and_then(|v| v.get_mut("crabforge"))
            .and_then(|p| p.get_mut("models"))
            .and_then(Value::as_array_mut)
        {
            let mut changed = false;
            for model in models {
                if let Some(id) = model.get_mut("id")
                    && let Some((provider, name)) = id.as_str().and_then(|m| m.split_once('/'))
                    && provider == from
                {
                    *id = format!("{to}/{name}").into();
                    changed = true;
                }
            }
            if changed {
                omp_catalog::persist_catalog(home, Some(&path), Some(&text), &catalog)?;
            }
        }
    }
    Ok(())
}

fn edit_refs(value: &mut Value, rename: &impl Fn(&str) -> String) -> Result<()> {
    match value {
        Value::String(text) => *text = rename(text),
        Value::Array(list) => {
            for item in list {
                edit_refs(item, rename)?;
            }
        }
        Value::Object(map) => {
            let mut next = Map::new();
            for (key, mut item) in std::mem::take(map) {
                if key != "path" {
                    edit_refs(&mut item, rename)?;
                }
                let key = rename(&key);
                ensure!(
                    !next.contains_key(&key),
                    "duplicate model key after rename: {key}"
                );
                next.insert(key, item);
            }
            *map = next;
        }
        _ => {}
    }
    Ok(())
}
