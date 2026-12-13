//! Local Markdown sources and the opt-in, per-recipient publication record.
//! No source is opened while listing, importing or synchronizing a library.
use super::{
    MAX_DOCUMENT, Store, TARGETS, agent_target, compose, library_lock, path, replace, target,
};
use crate::{native_settings::conventional_path, project_instructions as instructions};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    time::Duration,
};

fn local_path(path: &Path) -> Result<()> {
    ensure!(path.is_absolute(), "use the full path to a Markdown file");
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        ensure!(
            matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
                && !path.components().any(
                    |c| matches!(c, Component::Normal(s) if s.to_string_lossy().contains(':'))
                ),
            "expected a local file on a drive"
        );
    }
    Ok(())
}

#[derive(PartialEq)]
struct SourceVersion {
    #[cfg(any(unix, windows))]
    id: (u64, u64),
    size: u64,
    modified: std::time::SystemTime,
}

fn open_source(path: &Path) -> Result<(File, SourceVersion)> {
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && !crate::skills::tree::is_link(&meta),
        "expected a regular instruction source"
    );
    #[cfg(unix)]
    let id = {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            meta.nlink() == 1,
            "instruction sources cannot be hard links"
        );
        (meta.dev(), meta.ino())
    };
    #[cfg(windows)]
    let id = {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: `file` owns a live handle and `info` is writable for this call.
        let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
        ensure!(
            ok != 0 && info.nNumberOfLinks == 1,
            "expected a single local instruction source"
        );
        (
            u64::from(info.dwVolumeSerialNumber),
            u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow),
        )
    };
    let version = SourceVersion {
        #[cfg(any(unix, windows))]
        id,
        size: meta.len(),
        modified: meta.modified()?,
    };
    Ok((file, version))
}

struct Sources {
    library: PathBuf,
    native: instructions::user::NativeFiles,
    remaining: u64,
}

impl Sources {
    fn new(dir: &Path) -> Result<Self> {
        let library = dir.join("project-instructions").canonicalize()?;
        let native = instructions::user::NativeFiles::resolve();
        Ok(Self {
            library,
            native,
            remaining: MAX_DOCUMENT,
        })
    }

    fn read(&mut self, source: &str) -> Result<String> {
        let path = Path::new(source);
        local_path(path)?;
        let real = path
            .canonicalize()
            .context("cannot resolve linked Markdown file")?;
        ensure!(
            conventional_path(&real) == path
                && !real.starts_with(&self.library)
                && !self.native.contains(&real)?,
            "linked file moved or is a managed instruction file"
        );
        let (file, version) = open_source(path)?;
        // Charge the original bytes. Trimming a whitespace-heavy file must
        // not let a single refresh read hundreds of MiB across the library.
        self.remaining = self
            .remaining
            .checked_sub(version.size)
            .context("linked instruction files exceed 256 KiB in total")?;
        ensure!(
            path.canonicalize()? == real,
            "linked instruction file changed"
        );
        let mut text = String::new();
        (&file)
            .take(version.size + 1)
            .read_to_string(&mut text)
            .context("cannot read linked UTF-8 Markdown")?;
        ensure!(
            text.len() as u64 == version.size
                && path.canonicalize()? == real
                && open_source(path)?.1 == version,
            "linked instruction file changed while reading"
        );
        let text = compose([text])?;
        ensure!(!text.is_empty(), "linked instruction file is empty");
        Ok(text)
    }
}

pub(super) fn resolve(dir: &Path, source: &str) -> Result<String> {
    let file = Path::new(source.trim());
    let file = match file.strip_prefix("~") {
        Ok(relative) => std::env::home_dir()
            .context("missing home directory")?
            .join(relative),
        Err(_) => file.to_owned(),
    };
    local_path(&file)?;
    let meta = file
        .symlink_metadata()
        .context("cannot open linked Markdown file")?;
    ensure!(
        meta.is_file() && !crate::skills::tree::is_link(&meta),
        "choose a regular Markdown file"
    );
    let path = conventional_path(&file.canonicalize()?);
    let name = path
        .to_str()
        .context("instruction source path is not UTF-8")?;
    Sources::new(dir)?.read(name)?;
    Ok(name.into())
}

pub(super) struct Selection {
    pub text: String,
    pub files: Vec<String>,
    definition: String,
}

impl Store {
    fn definition(&self, agent: &str) -> Result<String> {
        let selected = self.selected(agent).collect::<Vec<_>>();
        Ok(digest(
            nextjson::to_vec(&(&selected, self.extra.get(agent))).map_err(anyhow::Error::msg)?,
        ))
    }

    pub(super) fn selection(
        &self,
        dir: &Path,
        agent: &str,
        active: &dyn Fn() -> bool,
    ) -> Result<Selection> {
        let definition = self.definition(agent)?;
        let mut sources = None;
        let mut files = Vec::new();
        let mut parts = Vec::new();
        let mut remaining = MAX_DOCUMENT as usize;
        for set in self.selected(agent) {
            ensure!(active(), "instruction publication cancelled");
            let text = match &set.file {
                Some(file) => {
                    if sources.is_none() {
                        sources = Some(Sources::new(dir)?);
                    }
                    files.push(file.clone());
                    sources
                        .as_mut()
                        .unwrap()
                        .read(file)
                        .with_context(|| format!("cannot read instruction set {}", set.id))?
                }
                None => set.text.clone(),
            };
            remaining = remaining
                .checked_sub(text.len())
                .context("composed instructions exceed 256 KiB")?;
            parts.push(text);
        }
        let text = compose(parts.iter().chain(self.extra.get(agent)))?;
        Ok(Selection {
            text,
            files,
            definition,
        })
    }
}

fn digest(bytes: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[derive(NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Receipt {
    target: String,
    definition: String,
    published: String,
    pending: Option<String>,
}

fn record(dir: &Path, agent: &str) -> PathBuf {
    dir.join("project-instructions")
        .join(format!("linked-{agent}.json"))
}

fn receipt(dir: &Path, agent: &str) -> Result<Option<Receipt>> {
    let path = record(dir, agent);
    match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(meta) => ensure!(
            meta.is_file() && !crate::skills::tree::is_link(&meta),
            "invalid linked publication record"
        ),
    }
    let bytes = crate::config::read_limited(&path, 2048)?;
    let value = crate::json::unique_object_with_limit(&bytes, 32)
        .context("invalid linked publication record")?;
    Ok(Some(
        nextjson::from_value(value).map_err(anyhow::Error::msg)?,
    ))
}

pub(super) fn following(dir: &Path) -> Vec<&'static str> {
    TARGETS
        .into_iter()
        .filter(|agent| record(dir, agent).is_file())
        .collect()
}

pub(super) fn stop_changed(dir: &Path, store: &Store) -> Result<()> {
    for agent in following(dir) {
        if let Some(state) = receipt(dir, agent)?
            && state.definition != store.definition(agent)?
        {
            stop(dir, agent)?;
        }
    }
    Ok(())
}

pub(in crate::project_instructions) fn stop(dir: &Path, agent: &str) -> Result<()> {
    match fs::remove_file(record(dir, target(agent)?)) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        status => Ok(status?),
    }
}

fn save(dir: &Path, agent: &str, state: &Receipt) -> Result<()> {
    replace(
        &record(dir, agent),
        &nextjson::to_string(state).map_err(anyhow::Error::msg)?,
    )
}

pub(super) fn publish(
    dir: &Path,
    agent: &str,
    current: &instructions::View,
    selection: &Selection,
    follow: bool,
) -> Result<()> {
    ensure!(
        !selection.text.is_empty(),
        "no instructions selected for this client"
    );
    ensure!(
        !follow || !selection.files.is_empty(),
        "no linked instruction files selected"
    );
    instructions::write_locked(
        dir,
        || agent_target(agent),
        &current.revision,
        Some(&selection.text),
        instructions::Section::Instructions,
    )?;
    if !follow {
        return stop(dir, agent);
    }
    let state = Receipt {
        target: digest(&current.path),
        definition: selection.definition.clone(),
        published: digest(&selection.text),
        pending: None,
    };
    save(dir, agent, &state)
        .context("instructions published, but linked updates could not be enabled")
}

fn refresh(dir: &Path, store: &Store, agent: &str, active: &dyn Fn() -> bool) -> Result<()> {
    let Some(mut state) = receipt(dir, agent)? else {
        return Ok(());
    };
    let current = instructions::read_agent(dir, agent)?;
    let published = digest(&current.text);
    if state.target != digest(&current.path)
        || state.definition != store.definition(agent)?
        || (published != state.published && state.pending.as_ref() != Some(&published))
    {
        return stop(dir, agent);
    }
    let selection = store.selection(dir, agent, active)?;
    if selection.files.is_empty() {
        return stop(dir, agent);
    }
    let next = digest(&selection.text);
    if !active() || (published == next && state.pending.is_none()) {
        return Ok(());
    }
    if published != next {
        // Recover either side of an interrupted file replacement. The next
        // check accepts only the last published text or this exact update.
        state.published = published;
        state.pending = Some(next.clone());
        save(dir, agent, &state)?;
        instructions::write_locked(
            dir,
            || agent_target(agent),
            &current.revision,
            Some(&selection.text),
            instructions::Section::Instructions,
        )?;
    }
    state.published = next;
    state.pending = None;
    save(dir, agent, &state)
}

fn refresh_all(dir: &Path, active: &dyn Fn() -> bool) -> Result<()> {
    if following(dir).is_empty() {
        return Ok(());
    }
    let _guard = library_lock(dir, Some(active))?;
    let store = Store::load(&path(dir))?;
    for agent in following(dir) {
        if !active() {
            break;
        }
        if let Err(error) = refresh(dir, &store, agent, active)
            && active()
        {
            eprintln!("Linked instructions for {agent}: {error}");
        }
    }
    Ok(())
}

pub(crate) async fn maintain(dir: &Path) {
    let mut interval = tokio::time::interval(Duration::from_secs(60));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        if let Err(error) = crate::memory::on_disk_while(dir, refresh_all).await {
            eprintln!("Linked instructions: {error}");
        }
    }
}
