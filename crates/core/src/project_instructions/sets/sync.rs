//! Magpie keeps switches and display names in `instructions.sets`, and Markdown
//! in `texts`. Only the name and Markdown travel between installations.
use super::{
    DEFAULT, MAX_LIBRARY, MAX_SETS, Set, Store, compose, library_lock, path, valid_id, valid_name,
};
use crate::{
    backup_sync::{Transfer, library},
    redaction::contains_sensitive_bytes,
};
use anyhow::{Context, Result, bail, ensure};
use nextjson::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

#[derive(Default)]
struct Sets {
    metadata: Map,
    legacy_active: Option<String>,
    remote_order: BTreeMap<String, usize>,
    local_order: BTreeMap<String, usize>,
}

fn portable(name: &str, text: &str) -> Result<Value> {
    ensure!(
        valid_name(name)
            && !contains_sensitive_bytes(name.as_bytes())
            && !contains_sensitive_bytes(text.as_bytes()),
        "private or unsupported instruction set"
    );
    Ok(json!({"name":name,"text":compose([text])?}))
}

impl library::Schema for Sets {
    fn section(&self) -> &'static str {
        "instructions"
    }
    fn limit(&self) -> usize {
        MAX_LIBRARY
    }
    fn valid_name(&self, id: &str) -> bool {
        valid_id(id)
    }

    fn take_rows(&mut self, library: &mut Map) -> Result<Option<Vec<Value>>> {
        let mut texts = match library.remove("texts") {
            Some(Value::Object(map)) => map,
            None | Some(Value::Null) => Map::new(),
            _ => bail!("invalid instruction texts"),
        };
        self.metadata = match library.remove("instructions") {
            Some(Value::Object(map)) => map,
            None | Some(Value::Null) if texts.is_empty() => {
                self.metadata.insert("each".into(), json!(true));
                self.metadata.insert("agents".into(), json!([]));
                return Ok(None);
            }
            _ => bail!("invalid instruction metadata"),
        };
        let each = self
            .metadata
            .get("each")
            .map(|v| v.as_bool().context("invalid instruction mode"))
            .transpose()?
            .unwrap_or(false);
        let mut sets = match self.metadata.remove("sets") {
            Some(Value::Array(sets)) => sets,
            None | Some(Value::Null) => Vec::new(),
            _ => bail!("invalid instruction sets"),
        };
        ensure!(sets.len() <= MAX_SETS, "too many remote instruction sets");
        let active = self
            .metadata
            .get("active")
            .map(|v| v.as_str().context("invalid active instruction set"))
            .transpose()?
            .unwrap_or_default();
        let has = |id: &str| {
            sets.iter()
                .any(|s| s.get("id").and_then(Value::as_str) == Some(id))
        };
        if !each {
            // Adding an entry named by a dangling legacy selector could enable
            // it immediately. Reject that damaged layout before any write.
            ensure!(
                active.is_empty() || active == DEFAULT || has(active),
                "unknown legacy instruction set"
            );
            self.legacy_active = Some(if active.is_empty() { DEFAULT } else { active }.into());
        }
        if !has(DEFAULT)
            && (texts.contains_key(DEFAULT) || self.legacy_active.as_deref() == Some(DEFAULT))
        {
            sets.insert(0, json!({"id":DEFAULT,"name":""}));
        }
        let mut rows = Vec::with_capacity(sets.len());
        for (pos, meta) in sets.into_iter().enumerate() {
            let id = meta
                .get("id")
                .and_then(Value::as_str)
                .context("missing instruction set ID")?
                .to_owned();
            ensure!(
                self.remote_order.insert(id.clone(), pos).is_none(),
                "duplicate instruction set ID"
            );
            let mut row = Map::new();
            if let Some(text) = texts.remove(&id) {
                row.insert("text".into(), text);
            }
            row.insert("name".into(), Value::from(id));
            row.insert("meta".into(), meta);
            rows.push(Value::Object(row));
        }
        ensure!(texts.is_empty(), "orphaned instruction text in backup");
        Ok(Some(rows))
    }

    fn put_rows(&mut self, library: &mut Map, mut rows: Vec<Value>) -> Result<()> {
        // Preserve existing order and append new rows in their source order.
        rows.sort_by_key(|r| {
            let id = r["name"].as_str().unwrap();
            self.remote_order
                .get(id)
                .copied()
                .unwrap_or_else(|| self.remote_order.len() + self.local_order[id])
        });
        let mut sets = Vec::with_capacity(rows.len());
        let mut texts = Map::new();
        for row in rows {
            let mut row = row.into_object().unwrap();
            let id = row.remove("name").unwrap();
            if let Some(text) = row.remove("text") {
                texts.insert(id.as_str().unwrap().to_owned(), text);
            }
            sets.push(row.remove("meta").unwrap());
        }
        self.metadata.insert("sets".into(), Value::Array(sets));
        library.insert(
            "instructions".into(),
            Value::Object(std::mem::take(&mut self.metadata)),
        );
        library.insert("texts".into(), Value::Object(texts));
        Ok(())
    }

    fn decode(&mut self, row: &Value) -> Result<(Value, bool)> {
        let id = row["name"].as_str().unwrap();
        let meta = &row["meta"];
        let fields = meta.as_object().context("invalid instruction set")?;
        ensure!(
            fields
                .keys()
                .all(|key| matches!(key, "id" | "name" | "on" | "agents" | "picked" | "file"))
                && fields.get("file").is_none_or(|v| v.as_str() == Some("")),
            "linked or unsupported instruction set"
        );
        let flag = |key: &str| {
            fields
                .get(key)
                .map(|v| v.as_bool().context("invalid instruction switch"))
                .transpose()
                .map(Option::unwrap_or_default)
        };
        let on = flag("on")?;
        let picked = flag("picked")?;
        let protected =
            library::assigned(meta)? || on || picked || self.legacy_active.as_deref() == Some(id);
        let name = fields
            .get("name")
            .and_then(Value::as_str)
            .context("missing instruction set name")?;
        let text = row
            .get("text")
            .map(|v| v.as_str().context("invalid instruction text"))
            .transpose()?
            .unwrap_or_default();
        Ok((portable(name, text)?, protected))
    }

    fn check_upload(
        &self,
        rows: &[Value],
        changed: &std::collections::BTreeSet<String>,
        _: &Map,
    ) -> Result<()> {
        let retained = rows
            .iter()
            .filter(|r| !changed.contains(r["name"].as_str().unwrap()))
            .count();
        ensure!(
            retained
                + changed
                    .iter()
                    .filter(|id| self.local_order.contains_key(*id))
                    .count()
                <= MAX_SETS,
            "too many remote instruction sets"
        );
        Ok(())
    }

    fn encode(&self, id: &str, value: Value) -> Value {
        json!({"name":id,"meta":{"id":id,"name":value["name"],"on":false},"text":value["text"]})
    }

    fn label(&self, value: &Value) -> Vec<String> {
        let hash = hex::encode(Sha256::digest(value.to_string()));
        vec![format!(
            "{} B · {}",
            value["text"].as_str().unwrap().len(),
            &hash[..12]
        )]
    }
}

pub(crate) fn merge(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let mut bundle = transfer.bundle()?;
    let file = path(root);
    let lock = || library_lock(root, transfer.active);
    let mut store = {
        let _guard = lock()?;
        Store::load(&file)?
    };
    let original = Sha256::digest(store.contents()?);
    let mut local = library::Local::default();
    let mut schema = Sets::default();
    for (i, set) in store.sets.iter().enumerate() {
        schema.local_order.insert(set.id.clone(), i);
        if set.file.is_some() {
            local.skipped.insert(set.id.clone());
            continue;
        }
        if set.on || !set.agents.is_empty() {
            local.protected.insert(set.id.clone());
        }
        match portable(&set.name, &set.text) {
            Ok(value) => {
                local.entries.insert(set.id.clone(), value);
            }
            Err(_) => {
                local.skipped.insert(set.id.clone());
            }
        }
    }
    let mut plan = library::prepare(
        &mut schema,
        transfer,
        &mut bundle,
        &original,
        &mut store.baselines,
        local,
    )?;
    plan.downloads
        .sort_by_key(|(id, _)| schema.remote_order.get(id).copied());
    for (id, definition) in plan.downloads.drain(..) {
        if let Some(value) = definition {
            let set = Set {
                name: value["name"].as_str().unwrap().to_owned(),
                text: value["text"].as_str().unwrap().to_owned(),
                file: None,
                on: false,
                agents: Vec::new(),
                id,
            };
            if let Ok(index) = store.index(&set.id) {
                store.sets[index] = set;
            } else if set.id == DEFAULT {
                store.sets.insert(0, set);
            } else {
                store.sets.push(set);
            }
        } else {
            store.sets.retain(|set| set.id != id);
        }
    }
    plan.publish(
        transfer,
        bundle,
        &file,
        move || store.contents(),
        || {
            let guard = lock()?;
            ensure!(
                Sha256::digest(Store::load(&file)?.contents()?) == original,
                "local instructions changed during sync"
            );
            Ok(guard)
        },
    )
}
