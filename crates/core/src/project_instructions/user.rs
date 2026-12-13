//! Resolve user documents independently of project settings or launch profiles.
use super::{CODEX_FILES, PI_FILES, context_filename, context_profile, instruction_owner, profile};
use crate::{agents::NativeAgent, rules::resolved_folder, skills::tree};
use anyhow::{Context, Result, bail, ensure};
use std::{
    env,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

pub(super) const TARGETS: [&str; 11] = [
    "agy", "claude", "codex", "dsh", "grok", "omp", "opencode", "pi", "qoder", "qoder-cn", "qwen",
];

fn root(agent: &str) -> Result<PathBuf> {
    let folder = match agent {
        "agy" => {
            let home = env::home_dir()
                .context("missing home directory")?
                .canonicalize()?;
            let config = home.join(".gemini/config");
            ensure!(
                resolved_folder(&config)? == config,
                "Antigravity configuration directory was redirected"
            );
            return Ok(config);
        }
        "opencode" => env::var_os("OPENCODE_CONFIG_DIR")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| profile("XDG_CONFIG_HOME", ".config").map(|path| path.join("opencode"))),
        "dsh" => profile("DSH_HOME", ".dsh"),
        _ => match context_profile(agent) {
            Some((key, folder)) => profile(key, folder),
            None => NativeAgent::by_id(agent)
                .context("unsupported user instructions agent")?
                .home(),
        },
    }
    .context("cannot locate the agent's configuration folder")?;
    resolved_folder(&std::path::absolute(folder)?)
}

fn candidates(agent: &str) -> &'static [&'static str] {
    match agent {
        "agy" => &["GEMINI.md"],
        "claude" => &["CLAUDE.md"],
        "codex" => CODEX_FILES,
        "pi" => PI_FILES,
        "qwen" => &["QWEN.md"],
        _ => &["AGENTS.md"],
    }
}

fn regular(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() && !tree::is_link(&meta) => Ok(true),
        Ok(_) => bail!("expected a regular file at {}", path.display()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn configured(agent: &str, root: &Path) -> Result<Option<PathBuf>> {
    if context_profile(agent).is_none() {
        return Ok(None);
    }
    let settings = root.join("settings.json");
    if !regular(&settings)? {
        return Ok(None);
    }
    let Some(name) = context_filename(&settings)? else {
        return Ok(None);
    };
    let relative = Path::new(&name);
    ensure!(
        relative.components().all(|part| matches!(part, Component::Normal(s) if s.to_str().is_some_and(tree::windows_filename)))
            && relative.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "md" | "markdown" | "txt")),
        "expected a relative Markdown or text filename in context.fileName"
    );
    let path = root.join(relative);
    let parent = path.parent().context("missing instruction parent folder")?;
    ensure!(
        resolved_folder(parent)? == parent,
        "user instruction folder was redirected"
    );
    Ok(Some(path))
}

pub(super) fn agent_target(agent: &str) -> Result<PathBuf> {
    let agent = instruction_owner(agent);
    ensure!(
        TARGETS.contains(&agent),
        "unsupported user instructions agent"
    );
    let root = root(agent)?;
    if let Some(path) = configured(agent, &root)? {
        regular(&path)?;
        return Ok(path);
    }
    let names = candidates(agent);
    for name in names {
        let path = root.join(name);
        if regular(&path)? {
            return path.canonicalize().map_err(Into::into);
        }
    }
    Ok(root.join(if matches!(agent, "codex" | "pi") {
        "AGENTS.md"
    } else {
        names[0]
    }))
}

// A higher-priority file can appear or disappear between automatic updates.
// Exclude all native candidates, including dormant Pi and Codex documents.
pub(super) struct NativeFiles(Vec<(&'static str, PathBuf)>);

impl NativeFiles {
    pub(super) fn resolve() -> Self {
        // A profile that cannot resolve cannot currently be published to.
        // Rebuild this list on every selection so a repaired profile is
        // protected before the next read, including automatic refreshes.
        Self(
            TARGETS
                .into_iter()
                .filter_map(|agent| root(agent).ok().map(|root| (agent, root)))
                .collect(),
        )
    }

    pub(super) fn contains(&self, file: &Path) -> Result<bool> {
        for (agent, root) in &self.0 {
            if !file.starts_with(root) {
                continue;
            }
            for name in candidates(agent) {
                let candidate = root.join(name);
                if candidate == file || candidate.canonicalize().is_ok_and(|p| p == file) {
                    return Ok(true);
                }
            }
            if let Some(path) = configured(agent, root)?
                && (path == file || path.canonicalize().is_ok_and(|p| p == file))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
