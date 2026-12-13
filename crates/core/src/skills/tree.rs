use crate::config::read_limited;
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, btree_map::Entry as MapEntry},
    fs::{self, File, Metadata},
    io::Write,
    path::{Path, PathBuf},
};

pub(crate) mod portable;

pub(super) const MAX_BYTES: usize = 16 * 1024 * 1024;
pub(super) const MAX_ENTRIES: usize = 1024;
pub(super) const MAX_DEPTH: usize = 16;
pub(super) const DOCUMENT: &str = "SKILL.md";

#[derive(Clone)]
enum Entry {
    Directory,
    File { bytes: Vec<u8>, executable: bool },
}

#[derive(Default)]
pub(crate) struct Tree(BTreeMap<PathBuf, Entry>);

pub(crate) fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Directory junctions are reparse points, but are not all symlinks.
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

fn executable(_metadata: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        _metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        false
    }
}

pub(crate) fn windows_filename(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or_default().trim_end();
    let upper = base.to_ascii_uppercase();
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.contains(['\\', '/', ':', '<', '>', '"', '|', '?', '*'])
        && !name.chars().any(char::is_control)
        && !matches!(
            upper.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !upper
            .strip_prefix("COM")
            .or_else(|| upper.strip_prefix("LPT"))
            .is_some_and(|suffix| {
                suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_digit()
                    || matches!(suffix, "¹" | "²" | "³")
            })
}

impl Tree {
    pub(crate) fn executable_paths(value: Option<&nextjson::Value>) -> Result<BTreeSet<String>> {
        let mut paths = BTreeSet::new();
        if let Some(value) = value.filter(|v| !v.is_null()) {
            let modes = value.as_array().context("invalid executable list")?;
            ensure!(modes.len() <= MAX_ENTRIES, "too many executable files");
            for path in modes {
                let name = path.as_str().context("invalid executable path")?;
                ensure!(
                    name.len() <= 1024 && paths.insert(name.to_owned()),
                    "ambiguous executable path"
                );
            }
        }
        Ok(paths)
    }

    pub(crate) fn from_backup(
        files: BTreeMap<String, String>,
        executable: &BTreeSet<String>,
    ) -> Result<Self> {
        Self::from_encoded(
            files
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str())),
            executable,
        )
    }

    pub(super) fn from_encoded<'a>(
        files: impl ExactSizeIterator<Item = (&'a str, &'a str)>,
        executable: &BTreeSet<String>,
    ) -> Result<Self> {
        ensure!(files.len() <= MAX_ENTRIES, "too many skill files");
        let mut tree = Self::default();
        let mut remaining = MAX_BYTES;
        let mut marked = 0;
        let mut spellings = BTreeSet::new();
        for (name, encoded) in files {
            let mut components = name.split('/');
            let filename = components.next_back().unwrap_or_default();
            ensure!(
                components.clone().count() <= MAX_DEPTH
                    && name.len() <= 1024
                    && windows_filename(filename),
                "invalid skill path {name:?}"
            );
            let mut path = PathBuf::new();
            for component in components {
                ensure!(windows_filename(component), "invalid skill path {name:?}");
                path.push(component);
                match tree.0.entry(path.clone()) {
                    MapEntry::Occupied(entry) => ensure!(
                        matches!(entry.get(), Entry::Directory),
                        "skill path {name:?} crosses a file"
                    ),
                    MapEntry::Vacant(entry) => {
                        entry.insert(Entry::Directory);
                        Self::record_backup_path(&path, &mut spellings)?;
                    }
                }
            }
            path.push(filename);
            Self::record_backup_path(&path, &mut spellings)?;
            ensure!(
                spellings.len() <= MAX_ENTRIES,
                "source exceeds {MAX_ENTRIES} files and folders"
            );
            ensure!(
                encoded.len() <= remaining.div_ceil(3) * 4,
                "skill exceeds {MAX_BYTES} bytes"
            );
            let bytes = STANDARD
                .decode(encoded)
                .with_context(|| format!("invalid base64 for skill file {name:?}"))?;
            ensure!(bytes.len() <= remaining, "skill exceeds {MAX_BYTES} bytes");
            remaining -= bytes.len();
            let flagged = executable.contains(name);
            marked += usize::from(flagged);
            tree.0.insert(
                path,
                Entry::File {
                    bytes,
                    executable: cfg!(unix) && flagged,
                },
            );
        }
        ensure!(
            marked == executable.len(),
            "a backup skill marks a missing file executable"
        );
        Ok(tree)
    }

    fn record_backup_path(path: &Path, spellings: &mut BTreeSet<String>) -> Result<()> {
        ensure!(
            spellings.insert(path.to_string_lossy().to_uppercase()),
            "skill path {path:?} is ambiguous on Windows"
        );
        Ok(())
    }

    pub(crate) fn read(root: &Path) -> Result<Self> {
        let mut budget = MAX_BYTES;
        Self::read_shared(root, &mut budget)
    }

    pub(super) fn read_shared(root: &Path, budget: &mut usize) -> Result<Self> {
        let metadata = fs::symlink_metadata(root)?;
        ensure!(
            metadata.is_dir() && !is_link(&metadata),
            "expected a regular skill directory"
        );
        let mut tree = Self::default();
        let limit = (*budget).min(MAX_BYTES);
        let mut remaining = limit;
        let result = tree.scan(root, Path::new(""), 0, &mut remaining, false);
        *budget -= limit - remaining;
        result?;
        Ok(tree)
    }

    pub(crate) fn read_repository(root: &Path) -> Result<Self> {
        let metadata = fs::symlink_metadata(root)?;
        ensure!(
            metadata.is_dir() && !is_link(&metadata),
            "expected a regular plugin directory"
        );
        let mut tree = Self::default();
        let mut remaining = MAX_BYTES;
        tree.scan(root, Path::new(""), 0, &mut remaining, true)?;
        Ok(tree)
    }

    fn scan(
        &mut self,
        root: &Path,
        relative: &Path,
        depth: usize,
        remaining: &mut usize,
        omit_git_metadata: bool,
    ) -> Result<()> {
        ensure!(depth <= MAX_DEPTH, "skill path depth exceeds {MAX_DEPTH}");
        let mut names = std::collections::BTreeSet::new();
        for entry in fs::read_dir(root.join(relative))? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_str().context("skill filenames must be UTF-8")?;
            if omit_git_metadata && name.eq_ignore_ascii_case(".git") {
                continue;
            }
            ensure!(
                self.0.len() < MAX_ENTRIES,
                "source exceeds {MAX_ENTRIES} files and folders"
            );
            ensure!(
                windows_filename(name) && names.insert(name.to_uppercase()),
                "skill filename {name:?} is ambiguous or unsupported on Windows"
            );
            let path = relative.join(name);
            let metadata = fs::symlink_metadata(entry.path())?;
            ensure!(!is_link(&metadata), "linked skill entry {}", path.display());
            if metadata.is_dir() {
                self.0.insert(path.clone(), Entry::Directory);
                self.scan(root, &path, depth + 1, remaining, omit_git_metadata)?;
            } else {
                ensure!(
                    metadata.is_file(),
                    "expected a regular file at {}",
                    path.display()
                );
                let bytes = read_limited(&entry.path(), *remaining).with_context(|| {
                    format!("read skill file {} within the size limit", path.display())
                })?;
                *remaining -= bytes.len();
                self.0.insert(
                    path,
                    Entry::File {
                        bytes,
                        executable: executable(&metadata),
                    },
                );
            }
        }
        Ok(())
    }

    pub(super) fn document(&self) -> Result<&str> {
        match self.0.get(Path::new(DOCUMENT)) {
            Some(Entry::File { bytes, .. }) => Ok(std::str::from_utf8(bytes)?),
            _ => anyhow::bail!("a skill folder must contain {DOCUMENT}"),
        }
    }

    pub(crate) fn files(&self) -> impl Iterator<Item = &Path> {
        self.0.iter().filter_map(|(path, entry)| {
            matches!(entry, Entry::File { .. }).then_some(path.as_path())
        })
    }

    pub(super) fn portable_files(&self) -> impl Iterator<Item = (String, &[u8], bool)> {
        self.0.iter().filter_map(|(path, entry)| match entry {
            Entry::Directory => None,
            Entry::File { bytes, executable } => Some((
                path.to_str()
                    .expect("validated filename")
                    .replace('\\', "/"),
                bytes.as_slice(),
                *executable,
            )),
        })
    }

    pub(super) fn entry_count(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn subtree(&self, path: &Path) -> Self {
        Self(
            self.0
                .iter()
                .filter_map(|(file, entry)| {
                    let relative = file.strip_prefix(path).ok()?;
                    (!relative.as_os_str().is_empty())
                        .then(|| (relative.to_path_buf(), entry.clone()))
                })
                .collect(),
        )
    }

    pub(crate) fn text(&self, path: &Path) -> Result<Option<&str>> {
        match self.0.get(path) {
            Some(Entry::File { bytes, .. }) => Ok(Some(std::str::from_utf8(bytes)?)),
            _ => Ok(None),
        }
    }

    pub(crate) fn hash(&self) -> String {
        let mut hash = Sha256::new();
        for (path, entry) in &self.0 {
            for component in path.components() {
                let text = component.as_os_str().to_str().expect("validated filename");
                hash.update((text.len() as u64).to_be_bytes());
                hash.update(text);
            }
            hash.update(0u64.to_be_bytes());
            match entry {
                Entry::Directory => hash.update([0]),
                Entry::File { bytes, executable } => {
                    hash.update([1, u8::from(*executable)]);
                    hash.update((bytes.len() as u64).to_be_bytes());
                    hash.update(bytes);
                }
            }
        }
        hex::encode(hash.finalize())
    }

    // A Windows snapshot cannot store Unix execute bits. Only apply the
    // reviewed catalog metadata to the in-memory copy used to write a tar.
    pub(crate) fn restore_executables(&mut self, paths: &BTreeSet<String>) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut restored = 0;
        for (path, entry) in &mut self.0 {
            if let Entry::File { executable, .. } = entry
                && paths.contains(&path.to_string_lossy().replace('\\', "/"))
            {
                *executable = true;
                restored += 1;
            }
        }
        ensure!(restored == paths.len(), "invalid saved executable paths");
        Ok(())
    }

    pub(crate) fn write(&self, root: &Path) -> Result<()> {
        fs::create_dir(root)?;
        for (path, entry) in &self.0 {
            let path = root.join(path);
            match entry {
                Entry::Directory => fs::create_dir(path)?,
                Entry::File { bytes, executable } => {
                    let mut file = File::create_new(path)?;
                    file.write_all(bytes)?;
                    #[cfg(unix)]
                    if *executable {
                        use std::os::unix::fs::PermissionsExt;
                        let mut permissions = file.metadata()?.permissions();
                        permissions.set_mode(permissions.mode() | 0o111);
                        file.set_permissions(permissions)?;
                    }
                    #[cfg(not(unix))]
                    let _ = executable;
                    file.sync_all()?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn write_plugin_archive(&self, output: impl Write) -> Result<()> {
        let mut archive = tar::Builder::new(output);
        let root = Path::new("crabforge-plugin");
        for (path, entry) in &self.0 {
            let mut header = tar::Header::new_gnu();
            let bytes = match entry {
                Entry::Directory => {
                    header.set_entry_type(tar::EntryType::Directory);
                    header.set_mode(0o755);
                    &[][..]
                }
                Entry::File { bytes, executable } => {
                    header.set_entry_type(tar::EntryType::Regular);
                    header.set_mode(if *executable { 0o755 } else { 0o644 });
                    bytes.as_slice()
                }
            };
            header.set_size(bytes.len() as u64);
            archive.append_data(&mut header, root.join(path), bytes)?;
        }
        archive.finish()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_paths_must_be_portable_and_unambiguous() -> Result<()> {
        for invalid in [
            nextjson::json!(["run", "run"]),
            nextjson::json!([true]),
            nextjson::json!(["a".repeat(1025)]),
        ] {
            assert!(Tree::executable_paths(Some(&invalid)).is_err());
        }
        let empty = BTreeSet::new();
        for names in [
            vec!["../escape"],
            vec!["C:/escape"],
            vec!["scripts/../escape"],
            vec!["scripts\\tool"],
            vec!["scripts/con.txt"],
            vec!["scripts/x", "Scripts/y"],
            vec!["scripts/x", "scripts/X"],
            vec!["scripts", "scripts/x"],
        ] {
            let files = names
                .iter()
                .map(|name| ((*name).into(), String::new()))
                .collect();
            assert!(Tree::from_backup(files, &empty).is_err(), "{names:?}");
        }
        let files = BTreeMap::from([("scripts/readme".into(), "Zm9vAA==".into())]);
        let tree = Tree::from_backup(files, &BTreeSet::from(["scripts/readme".into()]))?;
        let root = tempfile::tempdir()?;
        let bundle = root.path().join("bundle");
        tree.write(&bundle)?;
        assert_eq!(fs::read(bundle.join("scripts/readme"))?, b"foo\0");
        assert_eq!(Tree::read(&bundle)?.hash(), tree.hash());
        Ok(())
    }
}
