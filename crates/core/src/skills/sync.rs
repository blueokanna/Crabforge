//! Exchange complete, embedded skill folders. Only the library index publishes
//! a snapshot. No sync operation follows a source URL or writes an agent home.
use super::{
    Skill, Store, Tree, details, groups, lock_library_while, snapshot, snapshot_path, validate_name,
};
use crate::{
    backup_sync::{Transfer, library},
    redaction::{contains_sensitive_bytes, contains_sensitive_text},
};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use nextjson::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_ENTRIES: usize = 32 * 1024;

struct Folder {
    tree: Tree,
    exec: BTreeSet<String>,
}

fn private_path(path: &str) -> bool {
    path.split('/').any(|part| {
        let name = part.to_ascii_lowercase();
        matches!(
            name.as_str(),
            ".git"
                | ".ssh"
                | ".env"
                | ".npmrc"
                | ".netrc"
                | "_netrc"
                | ".git-credentials"
                | ".pypirc"
                | ".aws"
                | ".gnupg"
                | "application_default_credentials.json"
                | "credentials.json"
                | "auth.json"
                | "id_rsa"
                | "id_ed25519"
        ) || name.starts_with(".env.")
            || [".pem", ".key", ".p12", ".pfx"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
    })
}

impl Folder {
    // Hash portable paths and effective mode bits. A Windows snapshot has no
    // Unix mode bits on disk, so its library receipt supplies those instead.
    fn summary(&self) -> Result<Value> {
        let mut hash = Sha256::new();
        let mut size = 0usize;
        let mut marked = 0;
        for (name, bytes, executable) in self.tree.portable_files() {
            ensure!(
                name.len() <= 1024
                    && !private_path(&name)
                    && !contains_sensitive_text(&name)
                    && !contains_sensitive_bytes(bytes),
                "private skill file"
            );
            let flagged = self.exec.contains(&name);
            marked += usize::from(flagged);
            size += bytes.len();
            hash.update((name.len() as u64).to_be_bytes());
            hash.update(name);
            hash.update([u8::from(executable || flagged)]);
            hash.update((bytes.len() as u64).to_be_bytes());
            hash.update(bytes);
        }
        ensure!(marked == self.exec.len(), "missing executable skill file");
        Ok(json!({"bytes":size,"hash":hex::encode(hash.finalize())}))
    }

    fn row(&self, id: &str) -> Value {
        let mut files = Map::new();
        let mut exec = Vec::new();
        for (name, bytes, executable) in self.tree.portable_files() {
            if executable || self.exec.contains(&name) {
                exec.push(name.clone());
            }
            files.insert(name, Value::String(STANDARD.encode(bytes)));
        }
        let mut row = Map::new();
        row.insert("name".into(), json!(id));
        row.insert("agents".into(), json!([]));
        row.insert("files".into(), Value::Object(files));
        if !exec.is_empty() {
            row.insert("exec".into(), json!(exec));
        }
        Value::Object(row)
    }
}

#[derive(Default)]
struct Skills {
    groups: groups::Sync,
    local: BTreeMap<String, Folder>,
    local_sizes: BTreeMap<String, (usize, usize)>,
    remote: BTreeMap<String, (Skill, Tree)>,
    remote_bytes: usize,
    remote_entries: usize,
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
        let exec = Tree::executable_paths(row.get("exec"))?;
        let files = row
            .get("files")
            .and_then(Value::as_object)
            .context("missing skill files")?;
        ensure!(
            files.len() <= super::tree::MAX_ENTRIES,
            "too many skill files"
        );
        let files = files
            .iter()
            .map(|(name, value)| Ok((name, value.as_str().context("invalid file")?)))
            .collect::<Result<Vec<_>>>()?;
        let tree = Tree::from_encoded(files.into_iter(), &exec)?;
        let (name, description) = details(&tree)?;
        ensure!(
            row["name"].as_str() == Some(&name),
            "skill name differs from SKILL.md"
        );
        let folder = Folder { tree, exec };
        let summary = folder.summary()?;
        self.remote_bytes += summary["bytes"].as_u64().unwrap() as usize;
        self.remote_entries += folder.tree.entry_count();
        ensure!(self.within_limit(), "remote skill collection too large");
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
        let mut bytes = MAX_BYTES;
        let mut entries = MAX_ENTRIES;
        // Replacements count once. A missing local entry is a deletion.
        for (size, count) in changed.iter().filter_map(|id| self.local_sizes.get(id)) {
            bytes = bytes
                .checked_sub(*size)
                .context("merged skill collection too large")?;
            entries = entries
                .checked_sub(*count)
                .context("too many skill files")?;
        }
        // Foreign and protected rows can be absent from the local projection.
        // Measure their files without decoding or copying any attachments.
        // Magpie shares one embedded-file budget across skills and plugins.
        let plugins = library
            .get("plugins")
            .filter(|v| !v.is_null())
            .map(|v| v.as_array().context("invalid retained plugin list"))
            .transpose()?;
        let retained = rows.iter().filter(|row| {
            !row.get("name")
                .and_then(Value::as_str)
                .is_some_and(|id| changed.contains(id))
        });
        for row in retained.chain(plugins.into_iter().flatten()) {
            let Some(files) = row.get("files").and_then(Value::as_object) else {
                continue;
            };
            let mut folders = BTreeSet::new();
            entries = entries
                .checked_sub(files.len())
                .context("too many skill files")?;
            for (name, data) in files.iter() {
                let encoded = data.as_str().context("invalid retained skill attachment")?;
                let size = encoded.trim_end_matches('=').len() * 3 / 4;
                bytes = bytes
                    .checked_sub(size)
                    .context("merged skill collection too large")?;
                ensure!(name.len() <= 1024, "invalid retained skill path");
                for (end, _) in name.match_indices('/') {
                    if folders.insert(&name[..end]) {
                        entries = entries.checked_sub(1).context("too many skill files")?;
                    }
                }
            }
        }
        Ok(())
    }

    fn encode(&self, name: &str, _: Value) -> Value {
        self.local[name].row(name)
    }

    fn label(&self, value: &Value) -> Vec<String> {
        vec![format!(
            "{} B · {}",
            value["bytes"],
            &value["hash"].as_str().unwrap()[..12]
        )]
    }
}

impl Skills {
    fn within_limit(&self) -> bool {
        self.remote_bytes <= MAX_BYTES && self.remote_entries <= MAX_ENTRIES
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
    let mut bytes = MAX_BYTES;
    let mut entries = MAX_ENTRIES;
    for (id, skill) in &store.skills {
        transfer.check()?;
        validate_name(id)?;
        ensure!(*id == skill.name, "inconsistent skill name");
        let before = bytes;
        let tree = Tree::read_shared(&snapshot_path(&dir, &skill.content)?, &mut bytes)?;
        skills
            .local_sizes
            .insert(id.clone(), (before - bytes, tree.entry_count()));
        entries = entries
            .checked_sub(tree.entry_count())
            .context("too many skill files")?;
        ensure!(
            tree.hash() == skill.content && details(&tree)?.0 == *id,
            "skill snapshot changed"
        );
        if !skill.agents.is_empty() {
            local.protected.insert(id.clone());
        }
        let folder = Folder {
            tree,
            exec: skill.exec.clone(),
        };
        match folder.summary() {
            Ok(summary) => {
                local.entries.insert(id.clone(), summary);
                if transfer.applying() {
                    skills.local.insert(id.clone(), folder);
                }
            }
            Err(_) => {
                local.skipped.insert(id.clone());
            }
        }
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
    ensure!(skills.within_limit(), "remote skill collection too large");
    let mut sizes = skills.local_sizes;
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
            sizes.insert(
                name.clone(),
                (
                    value["bytes"].as_u64().unwrap() as usize,
                    tree.entry_count(),
                ),
            );
            staged.push((skill.content.clone(), tree));
            store.skills.insert(name, skill);
        } else {
            store.skills.remove(&name);
            sizes.remove(&name);
        }
    }
    check_sizes(sizes.values())?;
    store.groups = skills.groups.local;
    store.prune_groups();
    if !skills.groups.base.is_empty() {
        store
            .group_baselines
            .insert(transfer.identity.clone(), skills.groups.base);
    }
    drop((skills.local, skills.remote));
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

fn check_sizes<'a>(sizes: impl Iterator<Item = &'a (usize, usize)>) -> Result<()> {
    let (mut bytes, mut entries) = (MAX_BYTES, MAX_ENTRIES);
    for (size, count) in sizes {
        bytes = bytes
            .checked_sub(*size)
            .context("merged skill collection too large")?;
        entries = entries
            .checked_sub(*count)
            .context("too many skill files")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup_sync::library::Schema;

    #[test]
    fn remote_budget_counts_retained_attachments_and_shared_directories_once() {
        let rows = [
            json!({"name":"foreign","left":["missing"],"files":{"dir/a":"YQ==","dir/b":"YWI="}}),
            json!({"name":"replaced","files":{"file":"YQ=="}}),
            json!({"name":"deleted","files":{"file":"YQ=="}}),
        ];
        let changed = BTreeSet::from(["replaced".into(), "deleted".into()]);
        let mut skills = Skills::default();
        for (bytes, entries, fits) in [
            (MAX_BYTES - 3, MAX_ENTRIES - 3, true),
            (MAX_BYTES - 2, MAX_ENTRIES - 3, false),
            (MAX_BYTES - 3, MAX_ENTRIES - 2, false),
        ] {
            skills
                .local_sizes
                .insert("replaced".into(), (bytes, entries));
            assert_eq!(
                skills.check_upload(&rows, &changed, &Map::new()).is_ok(),
                fits
            );
            assert_eq!(check_sizes([(bytes, entries), (3, 3)].iter()).is_ok(), fits);
            let library = json!({"plugins":[{"name":"replaced","files":{"dir/a":"YQ=="}}]});
            assert!(
                skills
                    .check_upload(&rows, &changed, library.as_object().unwrap())
                    .is_err()
            );
        }
    }
}
