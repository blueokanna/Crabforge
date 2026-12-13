//! Merge complete embedded bundles into the catalog. Project ledgers protect
//! pinned versions without opening a project or invoking an installer.
use super::{
    Bundle, Catalog, Tree, encode_index, inspect, is_link, lock_library_while, project, read_index,
    read_limited, snapshot, valid_name,
};
use crate::{
    backup_sync::{Transfer, library},
    config,
    skills::tree::portable::{self, Folder, Folders},
};
use anyhow::{Context, Result, ensure};
use nextjson::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::ErrorKind,
    path::Path,
};

#[derive(Default)]
struct Plugins {
    folders: Folders,
    remote: BTreeMap<String, (Bundle, Tree)>,
}

// Magpie validates the entire backup against pluginSlug. Leave longer
// native names local instead of truncating them into another bundle's ID.
fn portable_name(id: &str) -> bool {
    valid_name(id) && id.len() <= 40 && id.trim_matches(['-', '_']) == id
}

impl library::Schema for Plugins {
    fn section(&self) -> &'static str {
        "plugins"
    }
    fn limit(&self) -> usize {
        super::MAX_INDEX
    }
    fn valid_name(&self, name: &str) -> bool {
        portable_name(name)
    }

    fn decode(&mut self, row: &Value) -> Result<(Value, bool)> {
        let fields = row.as_object().context("invalid plugin")?;
        ensure!(
            fields.keys().all(|key| matches!(
                key,
                "name"
                    | "description"
                    | "version"
                    | "source"
                    | "pick"
                    | "agents"
                    | "off"
                    | "files"
                    | "exec"
                    | "left"
                    | "taken"
            )),
            "unsupported plugin fields"
        );
        ensure!(
            ["left", "taken"].iter().all(|key| row
                .get(key)
                .is_none_or(|v| v.is_null() || v.as_array().is_some_and(Vec::is_empty))),
            "incomplete plugin"
        );
        ensure!(
            ["description", "version", "source", "pick"]
                .iter()
                .all(|key| row.get(key).is_none_or(|v| v.as_str().is_some()))
                && row.get("off").is_none_or(|v| v.as_bool().is_some()),
            "invalid plugin metadata"
        );
        let protected = library::assigned(row)?
            || row.get("off").and_then(Value::as_bool) != Some(true)
            || fields.contains_key("source")
            || fields.contains_key("pick");
        let (folder, summary) = self.folders.decode(row)?;
        let mut bundle = inspect(&folder.tree, String::new())?;
        ensure!(
            row["name"].as_str() == Some(&bundle.name),
            "plugin name differs from manifest"
        );
        if !cfg!(unix) {
            bundle.exec = folder.exec;
        }
        let custom = [
            ("description", &bundle.description),
            ("version", &bundle.version),
        ]
        .into_iter()
        .any(|(key, value)| {
            row.get(key)
                .and_then(Value::as_str)
                .is_some_and(|s| s != value)
        });
        self.remote
            .insert(bundle.name.clone(), (bundle, folder.tree));
        Ok((summary, protected || custom))
    }

    fn check_upload(
        &self,
        rows: &[Value],
        changed: &BTreeSet<String>,
        library: &Map,
    ) -> Result<()> {
        self.folders
            .check_upload(rows, changed, library.get("skills"))
    }

    fn encode(&self, name: &str, _: Value) -> Value {
        let mut row = self.folders.encode(name);
        row.as_object_mut()
            .unwrap()
            .insert("off".into(), json!(true));
        row
    }

    fn label(&self, value: &Value) -> Vec<String> {
        portable::label(value)
    }
}

fn assignments(dir: &Path, transfer: &Transfer<'_>) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    let mut remaining = 16 * 1024 * 1024usize;
    let mut count = 0;
    for agent in ["claude", "codex", "antigravity", "pi"] {
        let directory = dir.join(format!("{agent}-projects"));
        match directory.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
            Ok(meta) => ensure!(
                meta.is_dir() && !is_link(&meta),
                "invalid plugin assignment directory"
            ),
        }
        for entry in fs::read_dir(&directory)? {
            transfer.check()?;
            count += 1;
            ensure!(count <= 4096, "too many plugin project records");
            let path = entry?.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let meta = path.symlink_metadata()?;
            ensure!(
                meta.is_file() && !is_link(&meta),
                "invalid plugin project record"
            );
            let data = read_limited(&path, remaining.min(project::MAX_LEDGER))?;
            remaining -= data.len();
            let record =
                crate::json::unique_object(&data).context("invalid plugin project record")?;
            for state in
                std::iter::once(&record).chain(record.get("pending").filter(|v| !v.is_null()))
            {
                let entries = state
                    .get("entries")
                    .and_then(Value::as_object)
                    .context("invalid plugin assignments")?;
                for name in entries.keys() {
                    ensure!(valid_name(name), "invalid assigned plugin name");
                    names.insert(name.to_ascii_lowercase());
                }
            }
        }
    }
    Ok(names)
}

fn revision(catalog: &Catalog, assigned: &BTreeSet<String>) -> Result<[u8; 32]> {
    Ok(Sha256::new()
        .chain_update(encode_index(catalog)?)
        .chain_update(super::encode(assigned)?)
        .finalize()
        .into())
}

pub(crate) fn merge(root: &Path, transfer: &Transfer<'_>) -> Result<Value> {
    let mut backup = transfer.bundle()?;
    let dir = config::private_subdirectories(root, &["plugin-bundles"])?;
    let objects = config::private_subdirectories(&dir, &["objects"])?;
    let path = dir.join("index.json");
    let lock = || lock_library_while(&dir, transfer.active);
    let (mut catalog, assigned) = {
        let _guard = lock()?;
        (read_index(&path)?, assignments(&dir, transfer)?)
    };
    let original = revision(&catalog, &assigned)?;
    let mut local = library::Local::default();
    let mut plugins = Plugins::default();
    let mut spellings = BTreeMap::new();
    let remote = backup
        .sections
        .get("library")
        .and_then(|lib| lib.get("plugins"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| row.get("name")?.as_str())
        .filter(|id| valid_name(id));
    let baseline = catalog
        .sync_baselines
        .get(&transfer.identity)
        .into_iter()
        .flat_map(|base| base.keys().map(String::as_str));
    for id in catalog
        .bundles
        .values()
        .map(|b| b.name.as_str())
        .chain(baseline)
        .chain(remote)
    {
        let key = id.to_ascii_lowercase();
        if assigned.contains(&key) {
            local.protected.insert(id.to_owned());
        }
        ensure!(
            spellings.insert(key, id).is_none_or(|old| old == id),
            "ambiguous plugin name across devices"
        );
    }
    for bundle in catalog.bundles.values() {
        transfer.check()?;
        let id = &bundle.name;
        if !portable_name(id) {
            local.skipped.insert(id.clone());
            continue;
        }
        let tree = plugins
            .folders
            .read(&objects.join(&bundle.content), id, &bundle.content)?;
        ensure!(
            inspect(&tree, String::new())?.name == *id,
            "plugin snapshot name changed"
        );
        plugins.folders.include(
            &mut local,
            id,
            Folder {
                tree,
                exec: bundle.exec.clone(),
            },
            transfer.applying(),
        );
    }
    let mut plan = library::prepare(
        &mut plugins,
        transfer,
        &mut backup,
        &original,
        &mut catalog.sync_baselines,
        local,
    )?;
    plugins.folders.check_downloads(&plan.downloads)?;
    let mut staged = Vec::new();
    for (name, value) in plan.downloads.drain(..) {
        let key = name.to_ascii_lowercase();
        if let Some(value) = value {
            let (mut bundle, tree) = plugins
                .remote
                .remove(&name)
                .context("missing plugin snapshot")?;
            plugins.folders.stage(&value, &tree)?;
            if let Some(existing) = catalog.bundles.get(&key) {
                bundle.source.clone_from(&existing.source);
            }
            staged.push((bundle.content.clone(), tree));
            catalog.bundles.insert(key, bundle);
        } else {
            catalog.bundles.remove(&key);
        }
    }
    drop(plugins);
    plan.publish(
        transfer,
        backup,
        &path,
        move || encode_index(&catalog),
        || {
            let guard = lock()?;
            let current = read_index(&path)?;
            ensure!(
                revision(&current, &assignments(&dir, transfer)?)? == original,
                "plugin library or assignments changed during sync"
            );
            config::private_subdirectories(&dir, &["objects"])?;
            for bundle in current
                .bundles
                .values()
                .filter(|bundle| portable_name(&bundle.name))
            {
                transfer.check()?;
                ensure!(
                    Tree::read(&objects.join(&bundle.content))?.hash() == bundle.content,
                    "plugin snapshot changed during sync"
                );
            }
            for (hash, tree) in staged {
                transfer.check()?;
                snapshot(&objects, &hash, &tree)?;
            }
            Ok(guard)
        },
    )
}
