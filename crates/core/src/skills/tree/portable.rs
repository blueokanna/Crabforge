//! Embedded folders in Magpie backups. Skills and plugins share the same
//! path rules, portable mode bits and total remote attachment budget.
use super::Tree;
use crate::{
    backup_sync::library,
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

pub(crate) struct Folder {
    pub tree: Tree,
    pub exec: BTreeSet<String>,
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
    fn decode(row: &Value) -> Result<Self> {
        let exec = Tree::executable_paths(row.get("exec"))?;
        let files = row
            .get("files")
            .and_then(Value::as_object)
            .context("missing embedded files")?;
        ensure!(
            !files.is_empty() && files.len() <= super::MAX_ENTRIES,
            "invalid embedded file count"
        );
        let files = files
            .iter()
            .map(|(name, v)| Ok((name, v.as_str().context("invalid file")?)))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            tree: Tree::from_encoded(files.into_iter(), &exec)?,
            exec,
        })
    }

    // Hash portable paths and effective mode bits. On Windows the library
    // receipt supplies mode bits that cannot be recovered from the file.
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
                "private file in embedded folder"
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
        ensure!(marked == self.exec.len(), "missing executable file");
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

pub(crate) fn label(value: &Value) -> Vec<String> {
    vec![format!(
        "{} B · {}",
        value["bytes"],
        &value["hash"].as_str().unwrap()[..12]
    )]
}

#[derive(Default)]
struct Size {
    bytes: usize,
    entries: usize,
}

impl Size {
    fn add(&mut self, bytes: usize, entries: usize) -> Result<()> {
        self.bytes += bytes;
        self.entries += entries;
        self.check()
    }

    fn check(&self) -> Result<()> {
        ensure!(
            self.bytes <= MAX_BYTES && self.entries <= MAX_ENTRIES,
            "embedded collection exceeds 32 MiB or 32768 entries"
        );
        Ok(())
    }

    // Foreign rows may be absent from our projection. Measure their files
    // without decoding or copying the attachments a second time.
    fn retained(&mut self, row: &Value) -> Result<()> {
        let Some(files) = row.get("files").filter(|v| !v.is_null()) else {
            return Ok(());
        };
        let files = files.as_object().context("invalid retained files")?;
        self.add(0, files.len())?;
        let mut folders = BTreeSet::new();
        for (name, data) in files.iter() {
            let encoded = data.as_str().context("invalid retained attachment")?;
            self.add(encoded.trim_end_matches('=').len() * 3 / 4, 0)?;
            ensure!(name.len() <= 1024, "invalid retained file path");
            for (end, _) in name.match_indices('/') {
                if folders.insert(&name[..end]) {
                    self.add(0, 1)?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct Folders {
    uploads: BTreeMap<String, Folder>,
    sizes: BTreeMap<String, (usize, usize)>,
    local: Size,
    remote: Size,
}

impl Folders {
    pub fn read(&mut self, path: &Path, id: &str, hash: &str) -> Result<Tree> {
        let before = MAX_BYTES - self.local.bytes;
        let mut remaining = before;
        let tree = Tree::read_shared(path, &mut remaining)?;
        ensure!(tree.hash() == hash, "local snapshot changed");
        let size = (before - remaining, tree.entry_count());
        self.local.add(size.0, size.1)?;
        self.sizes.insert(id.to_owned(), size);
        Ok(tree)
    }

    pub fn include(
        &mut self,
        local: &mut library::Local,
        id: &str,
        folder: Folder,
        applying: bool,
    ) {
        match folder.summary() {
            Ok(summary) => {
                local.entries.insert(id.to_owned(), summary);
                if applying {
                    self.uploads.insert(id.to_owned(), folder);
                }
            }
            Err(_) => {
                local.skipped.insert(id.to_owned());
            }
        }
    }

    pub fn decode(&mut self, row: &Value) -> Result<(Folder, Value)> {
        self.remote.check()?;
        let folder = Folder::decode(row)?;
        let summary = folder.summary()?;
        self.remote.add(
            summary["bytes"].as_u64().unwrap() as usize,
            folder.tree.entry_count(),
        )?;
        Ok((folder, summary))
    }

    pub fn encode(&self, id: &str) -> Value {
        self.uploads[id].row(id)
    }

    pub fn check_upload(
        &self,
        rows: &[Value],
        changed: &BTreeSet<String>,
        other: Option<&Value>,
    ) -> Result<()> {
        let mut projected = Size::default();
        // Count replacements once and omit deleted folders.
        for &(size, count) in changed.iter().filter_map(|id| self.sizes.get(id)) {
            projected.add(size, count)?;
        }
        let retained = rows.iter().filter(|row| {
            !row.get("name")
                .and_then(Value::as_str)
                .is_some_and(|id| changed.contains(id))
        });
        let other = other
            .filter(|v| !v.is_null())
            .map(|v| v.as_array().context("invalid retained folder list"))
            .transpose()?;
        for row in retained.chain(other.into_iter().flatten()) {
            projected.retained(row)?;
        }
        Ok(())
    }

    pub fn check_downloads(&mut self, downloads: &[(String, Option<Value>)]) -> Result<()> {
        // A rejected row cannot hide exhaustion of the remote collection budget.
        self.remote.check()?;
        self.uploads.clear();
        for (id, _) in downloads {
            self.sizes.remove(id);
        }
        self.local = Size::default();
        for &(size, count) in self.sizes.values() {
            self.local.add(size, count)?;
        }
        Ok(())
    }

    pub fn stage(&mut self, summary: &Value, tree: &Tree) -> Result<()> {
        self.local.add(
            summary["bytes"].as_u64().unwrap() as usize,
            tree.entry_count(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_budget_counts_retained_attachments_and_shared_directories_once() {
        let rows = [
            json!({"name":"foreign","left":["missing"],"files":{"dir/a":"YQ==","dir/b":"YWI="}}),
            json!({"name":"replaced","files":{"file":"YQ=="}}),
            json!({"name":"deleted","files":{"file":"YQ=="}}),
        ];
        let changed = BTreeSet::from(["replaced".into(), "deleted".into()]);
        let mut folders = Folders::default();
        for (bytes, entries, fits) in [
            (MAX_BYTES - 3, MAX_ENTRIES - 3, true),
            (MAX_BYTES - 2, MAX_ENTRIES - 3, false),
            (MAX_BYTES - 3, MAX_ENTRIES - 2, false),
        ] {
            folders.sizes.insert("replaced".into(), (bytes, entries));
            assert_eq!(folders.check_upload(&rows, &changed, None).is_ok(), fits);
            folders.check_downloads(&[]).unwrap();
            assert_eq!(folders.local.add(3, 3).is_ok(), fits);
            let other = json!([{"name":"replaced","files":{"dir/a":"YQ=="}}]);
            assert!(folders.check_upload(&rows, &changed, Some(&other)).is_err());
        }
    }
}
