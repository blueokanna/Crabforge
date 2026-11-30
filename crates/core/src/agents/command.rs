use anyhow::{Context, Result};
use std::{
    env,
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Copy)]
pub enum DesktopClient {
    Codex,
    Antigravity,
    Claude,
}

impl DesktopClient {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "codex" => Some(Self::Codex),
            "agy" => Some(Self::Antigravity),
            "claude" => Some(Self::Claude),
            _ => None,
        }
    }

    pub fn open_installation(self) -> Result<()> {
        let url = match self {
            Self::Codex => "https://developers.openai.com/codex/cli",
            Self::Antigravity => "https://antigravity.google/docs/cli-install",
            Self::Claude => "https://code.claude.com/docs/en/setup",
        };
        open::that_detached(url).context("open the official CLI installation guide")
    }

    pub fn command(self) -> Result<Command> {
        let (binary, package, setting) = match self {
            Self::Codex => ("codex", "@openai/codex", "CRABFORGE_CODEX"),
            Self::Antigravity => ("agy", "", "CRABFORGE_AGY"),
            Self::Claude => ("claude", "@anthropic-ai/claude-code", "CRABFORGE_CLAUDE"),
        };
        if let Some(value) = env::var_os(setting).filter(|value| !value.is_empty()) {
            let path = Path::new(&value);
            let command = match (path.parent(), path.file_name()) {
                (Some(dir), Some(name)) if dir.as_os_str().is_empty() => {
                    find_command(name, package, "node", &search_path())?
                }
                (Some(dir), Some(name)) => {
                    find_command(name, package, "node", &[std::path::absolute(dir)?])?
                }
                _ => None,
            };
            return command.with_context(|| format!("{setting} does not point to a usable CLI"));
        }

        let mut paths = search_path();
        if let Some(home) = env::home_dir() {
            paths.push(home.join(".local/bin"));
            if matches!(self, Self::Antigravity) {
                paths.extend([
                    home.join(".antigravity/bin"),
                    home.join(".gemini/antigravity/bin"),
                ]);
            }
        }
        #[cfg(windows)]
        if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            if matches!(self, Self::Antigravity) {
                paths.push(local.join("agy/bin"));
            }
            paths.push(local.join("Microsoft/WinGet/Links"));
        }
        #[cfg(windows)]
        if let Some(app_data) = env::var_os("APPDATA").map(PathBuf::from) {
            paths.push(app_data.join("npm"));
        }
        find_command(OsStr::new(binary), package, "node", &paths)?.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("install {binary} or set {setting} to its executable path"),
            )
            .into()
        })
    }
}

fn search_path() -> Vec<PathBuf> {
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .collect()
}

#[cfg(not(windows))]
fn find_command(
    binary: &OsStr,
    _package: &str,
    _runtime: &str,
    paths: &[PathBuf],
) -> Result<Option<Command>> {
    use std::os::unix::fs::PermissionsExt;
    Ok(paths.iter().map(|dir| dir.join(binary)).find_map(|path| {
        let meta = path.metadata().ok()?;
        (meta.is_file() && meta.permissions().mode() & 0o111 != 0).then(|| Command::new(path))
    }))
}

#[cfg(not(windows))]
pub fn installed_command(binary: &str, _package: &str, _runtime: &str) -> Result<Command> {
    Ok(Command::new(binary))
}

/// Resolve npm launchers without a command shell, preserving the client's argument boundaries.
#[cfg(windows)]
pub fn installed_command(binary: &str, package: &str, runtime: &str) -> Result<Command> {
    find_command(OsStr::new(binary), package, runtime, &search_path())?.ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, format!("install {binary} on PATH")).into()
    })
}

#[cfg(windows)]
fn find_command(
    binary: &OsStr,
    package: &str,
    runtime: &str,
    paths: &[PathBuf],
) -> Result<Option<Command>> {
    use anyhow::ensure;
    let name = Path::new(binary);
    let extension = name.extension();
    for dir in paths.iter().filter(|dir| dir.is_absolute()) {
        if extension.is_none_or(|ext| ext.eq_ignore_ascii_case("exe")) {
            let exe = dir.join(name.with_extension("exe"));
            if exe.is_file() {
                return Ok(Some(Command::new(exe)));
            }
        }
        if package.is_empty()
            || extension.is_some_and(|ext| !ext.eq_ignore_ascii_case("cmd"))
            || !dir.join(name.with_extension("cmd")).is_file()
        {
            continue;
        }
        let modules = if dir.ends_with(".bin") {
            dir.parent().unwrap().to_owned()
        } else {
            dir.join("node_modules")
        };
        let package_dir = modules.join(package);
        let manifest = package_dir.join("package.json");
        if !manifest.is_file() {
            continue;
        }
        let windows_target = match std::env::consts::ARCH {
            "x86_64" => Some(("x64", "x86_64-pc-windows-msvc")),
            "aarch64" => Some(("arm64", "aarch64-pc-windows-msvc")),
            _ => None,
        };
        if package == "@openai/codex"
            && let Some((arch, target)) = windows_target
        {
            let platform_package = format!("@openai/codex-win32-{arch}");
            let native = Path::new("vendor").join(target).join("bin/codex.exe");
            for base in [package_dir.join("node_modules"), modules.clone()] {
                let candidate = base.join(&platform_package).join(&native);
                if candidate.is_file() {
                    return Ok(Some(Command::new(candidate)));
                }
            }
        }
        let meta: nextjson::Value =
            nextjson::from_slice(&std::fs::read(manifest)?).map_err(anyhow::Error::msg)?;
        let bin = meta.get("bin").context("missing npm client entry point")?;
        let binary = name
            .file_stem()
            .and_then(OsStr::to_str)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let entry = bin
            .get(&binary)
            .and_then(nextjson::Value::as_str)
            .or_else(|| bin.as_str())
            .context("missing npm client entry point")?;
        let script = package_dir.join(entry);
        ensure!(
            script.is_file(),
            "missing client entry point {}",
            script.display()
        );
        if script
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            return Ok(Some(Command::new(script)));
        }
        let mut command = Command::new(runtime);
        command.arg(script);
        return Ok(Some(command));
    }
    Ok(None)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn resolves_the_native_claude_entry_from_a_windows_npm_install() -> Result<()> {
        let prefix = tempfile::tempdir()?;
        let package = prefix.path().join("node_modules/@anthropic-ai/claude-code");
        let native = package.join("bin/claude.exe");
        fs::create_dir_all(package.join("bin"))?;
        fs::write(prefix.path().join("claude.cmd"), "")?;
        fs::write(&native, "")?;
        fs::write(
            package.join("package.json"),
            r#"{"bin":{"claude":"bin/claude.exe"}}"#,
        )?;

        for binary in ["claude", "CLAUDE.CMD"] {
            let command = find_command(
                OsStr::new(binary),
                "@anthropic-ai/claude-code",
                "node",
                &[prefix.path().to_owned()],
            )?
            .context("Claude Code CLI should resolve")?;
            assert_eq!(Path::new(command.get_program()), native);
        }
        Ok(())
    }
}
