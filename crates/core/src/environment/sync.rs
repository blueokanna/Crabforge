//! Magpie's WithoutSecrets projection carries names with empty values. Treat
//! values and assignments as local state, even for an innocuous-looking name.
use super::{MAX_LIBRARY, MAX_VALUE, Store, Variable, name_key};
use crate::{
    backup_sync::{Transfer, library},
    config, native_settings,
};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

struct Environment;

impl library::Schema for Environment {
    fn section(&self) -> &'static str {
        "env"
    }
    fn limit(&self) -> usize {
        MAX_LIBRARY
    }
    fn valid_name(&self, name: &str) -> bool {
        Variable::valid_name(name)
    }

    fn decode(&mut self, row: &Value) -> Result<(Value, bool)> {
        let fields = row.as_object().context("invalid environment definition")?;
        ensure!(
            fields
                .keys()
                .all(|k| matches!(k, "name" | "value" | "agents")),
            "unsupported environment fields"
        );
        let value = fields
            .get("value")
            .and_then(Value::as_str)
            .context("missing environment value")?;
        ensure!(
            value.len() <= MAX_VALUE && !value.contains('\0'),
            "invalid environment value"
        );
        Ok((
            row["name"].clone(),
            library::assigned(row)? || !value.is_empty(),
        ))
    }

    fn encode(&self, name: &str, _: Value) -> Value {
        json!({"name":name,"value":"","agents":[]})
    }

    fn label(&self, value: &Value) -> Vec<String> {
        vec![value.as_str().expect("validated variable name").to_owned()]
    }
}

pub(crate) fn merge(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let mut bundle = transfer.bundle()?;
    let path = config::private_subdirectories(root, &["environment"])?.join("library.json");
    let lock = || native_settings::lock_while(root, transfer.active);
    let mut store = {
        let _guard = lock()?;
        Store::load(&path)?
    };
    let original = Sha256::digest(store.contents()?);
    let mut local = library::Local::default();
    for (key, variable) in &store.variables {
        variable.validate()?;
        let name = &variable.name;
        ensure!(*key == name_key(name), "inconsistent environment name");
        local
            .entries
            .insert(name.clone(), Value::from(name.as_str()));
        if !variable.value.is_empty() || !variable.agents.is_empty() {
            local.protected.insert(name.clone());
        }
    }
    for record in store
        .applied
        .iter()
        .chain(store.pending.iter().map(|pending| &pending.applied))
    {
        local.protected.extend(record.values.keys().cloned());
    }
    // A pair of Unix names that aliases on Windows cannot safely share one
    // destination. Check before interpreting a change in case as a removal.
    let mut spellings = BTreeMap::new();
    let remote = bundle
        .sections
        .get("library")
        .and_then(|v| v.get("env"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| row.get("name")?.as_str())
        .filter(|s| Variable::valid_name(s));
    for name in local
        .entries
        .keys()
        .chain(&local.protected)
        .map(String::as_str)
        .chain(remote)
    {
        ensure!(
            spellings
                .insert(name.to_ascii_uppercase(), name)
                .is_none_or(|old| old == name),
            "ambiguous environment names across platforms"
        );
    }
    // Only public names and deletion eligibility influence the review token.
    // Keep the full store digest local for the final race check.
    let review = Sha256::digest(super::encode(&(
        &local.entries,
        &local.protected,
        &store.sync_baselines,
    ))?);
    let mut plan = library::prepare(
        &mut Environment,
        transfer,
        &mut bundle,
        &review,
        &mut store.sync_baselines,
        local,
    )?;
    for (name, value) in plan.downloads.drain(..) {
        let key = name_key(&name);
        if value.is_some() {
            ensure!(
                !store.variables.contains_key(&key),
                "environment name already exists"
            );
            store.variables.insert(
                key,
                Variable {
                    name,
                    value: String::new(),
                    agents: Default::default(),
                },
            );
        } else {
            store.variables.remove(&key);
        }
    }
    plan.publish(
        transfer,
        bundle,
        &path,
        move || store.contents(),
        || {
            let guard = lock()?;
            ensure!(
                Sha256::digest(Store::load(&path)?.contents()?) == original,
                "local variables changed during sync"
            );
            Ok(guard)
        },
    )
}
