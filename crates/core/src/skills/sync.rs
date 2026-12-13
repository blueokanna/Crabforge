//! Exchange complete, embedded skill folders. Only the library index publishes
//! a snapshot. No sync operation follows a source URL or writes an agent home.
use super::{
    Skill, Store, Tree, details, groups, lock_library_while, snapshot, snapshot_path,
    tree::portable::{self, Folder, Folders},
    validate_name,
};
use crate::backup_sync::{Transfer, library};
use anyhow::{Context, Result, ensure};
use nextjson::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Default)]
struct Skills {
    groups: groups::Sync,
    folders: Folders,
    remote: BTreeMap<String, (Skill, Tree)>,
}

impl library::Schema for Skills {
    fn section(&self) -> &'static str {
        "skills"
    }
    fn limit(&self) -> usize {
        super::MAX_LIBRARY
    }
    fn valid_name(&self, name: &str) -> bool {
        validate_name(name).is_ok()
    }

    fn decode(&mut self, row: &Value) -> Result<(Value, bool)> {
        let fields = row.as_object().context("invalid skill")?;
        ensure!(
            fields.keys().all(|key| matches!(
                key,
                "name"
                    | "files"
                    | "agents"
                    | "exec"
                    | "left"
                    | "fetch"
                    | "source"
                    | "from"
                    | "note"
                    | "router"
            )),
            "unsupported skill fields"
        );
        ensure!(
            row.get("fetch").is_none_or(|v| v.as_bool() == Some(false))
                && row
                    .get("left")
                    .is_none_or(|v| v.is_null() || v.as_array().is_some_and(Vec::is_empty)),
            "incomplete skill"
        );
        ensure!(
            ["from", "note", "router"]
                .iter()
                .all(|key| row.get(key).is_none_or(|v| v.as_str().is_some()))
                && row
                    .get("source")
                    .is_none_or(|v| v.is_null() || v.as_object().is_some()),
            "invalid skill metadata"
        );
        let protected = library::assigned(row)?
            || ["source", "from", "note", "router"]
                .iter()
                .any(|key| fields.contains_key(key));
        let (folder, summary) = self.folders.decode(row)?;
        let (name, description) = details(&folder.tree)?;
        ensure!(
            row["name"].as_str() == Some(&name),
            "skill name differs from SKILL.md"
        );
        let skill = Skill {
            name: name.clone(),
            description,
            source: String::new(),
            agents: Vec::new(),
            content: folder.tree.hash(),
            exec: if cfg!(unix) {
                BTreeSet::new()
            } else {
                folder.exec
            },
        };
        self.remote.insert(name, (skill, folder.tree));
        Ok((summary, protected))
    }

    fn related(
        &mut self,
        library: &mut Map,
        agreed: &library::Entries,
        removed: &BTreeSet<&String>,
        scheduled: bool,
    ) -> Result<library::Related> {
        self.groups.merge(library, agreed, removed, scheduled)
    }

    fn check_upload(
        &self,
        rows: &[Value],
        changed: &BTreeSet<String>,
        library: &Map,
    ) -> Result<()> {
        self.folders
            .check_upload(rows, changed, library.get("plugins"))
    }

    fn encode(&self, name: &str, _: Value) -> Value {
        self.folders.encode(name)
    }
    fn label(&self, value: &Value) -> Vec<String> {
        portable::label(value)
    }
}

pub(crate) fn merge(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let mut bundle = transfer.bundle()?;
    let dir = crate::config::private_subdirectories(root, &["skills"])?;
    crate::config::private_subdirectories(&dir, &["snapshots"])?;
    let path = dir.join("library.json");
    let lock = || lock_library_while(&dir, transfer.active);
    let mut store = {
        let _guard = lock()?;
        Store::load(&path)?
    };
    let original = Sha256::digest(store.contents()?);
    let mut local = library::Local::default();
    let mut skills = Skills {
        groups: groups::Sync {
            local: std::mem::take(&mut store.groups),
            base: store
                .group_baselines
                .remove(&transfer.identity)
                .unwrap_or_default(),
        },
        ..Default::default()
    };
    for (id, skill) in &store.skills {
        transfer.check()?;
        validate_name(id)?;
        ensure!(*id == skill.name, "inconsistent skill name");
        let tree =
            skills
                .folders
                .read(&snapshot_path(&dir, &skill.content)?, id, &skill.content)?;
        ensure!(details(&tree)?.0 == *id, "skill snapshot changed");
        if !skill.agents.is_empty() {
            local.protected.insert(id.clone());
        }
        skills.folders.include(
            &mut local,
            id,
            Folder {
                tree,
                exec: skill.exec.clone(),
            },
            transfer.applying(),
        );
    }
    local.protected.extend(
        store
            .applied
            .iter()
            .map(|p| &p.target.name)
            .chain(store.pending.iter().map(|p| &p.target.name))
            .cloned(),
    );
    let mut plan = library::prepare(
        &mut skills,
        transfer,
        &mut bundle,
        &original,
        &mut store.sync_baselines,
        local,
    )?;
    skills.folders.check_downloads(&plan.downloads)?;
    let mut staged = Vec::new();
    for (name, value) in plan.downloads.drain(..) {
        if let Some(value) = value {
            let (mut skill, tree) = skills
                .remote
                .remove(&name)
                .context("missing skill snapshot")?;
            if let Some(existing) = store.skills.get(&name) {
                skill.source.clone_from(&existing.source);
            }
            skills.folders.stage(&value, &tree)?;
            staged.push((skill.content.clone(), tree));
            store.skills.insert(name, skill);
        } else {
            store.skills.remove(&name);
        }
    }
    store.groups = skills.groups.local;
    store.prune_groups();
    if !skills.groups.base.is_empty() {
        store
            .group_baselines
            .insert(transfer.identity.clone(), skills.groups.base);
    }
    drop((skills.folders, skills.remote));
    plan.publish(
        transfer,
        bundle,
        &path,
        move || store.contents(),
        || {
            let guard = lock()?;
            let current = Store::load(&path)?;
            ensure!(
                Sha256::digest(current.contents()?) == original,
                "local skills changed during sync"
            );
            for skill in current.skills.values() {
                transfer.check()?;
                ensure!(
                    super::current(&snapshot_path(&dir, &skill.content)?)?.as_deref()
                        == Some(&skill.content),
                    "skill snapshot changed during sync"
                );
            }
            for (hash, tree) in staged {
                transfer.check()?;
                snapshot(&dir, &hash, &tree)?;
            }
            Ok(guard)
        },
    )
}
