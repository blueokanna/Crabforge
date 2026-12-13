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
    Grok,
    Qwen,
}

impl DesktopClient {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "codex" => Some(Self::Codex),
            "agy" => Some(Self::Antigravity),
            "claude" => Some(Self::Claude),
            "grok" => Some(Self::Grok),
            "qwen" => Some(Self::Qwen),
            _ => None,
        }
    }

    pub fn open_installation(self) -> Result<()> {
        let url = match self {
            Self::Codex => "https://developers.openai.com/codex/cli",
            Self::Antigravity => {
                "https://antigravity.google/docs/getting-started/?tab=cli#download-and-install"
            }
            Self::Claude => "https://code.claude.com/docs/en/setup",
            Self::Grok => "https://docs.grok.com/build/overview",
            Self::Qwen => "https://github.com/QwenLM/qwen-code#installation",
        };
        open::that_detached(url).context("open the official CLI installation guide")
    }

    pub fn command(self) -> Result<Command> {
        let (binary, package, setting) = match self {
            Self::Codex => ("codex", "@openai/codex", "CRABFORGE_CODEX"),
            Self::Antigravity => ("agy", "", "CRABFORGE_AGY"),
            Self::Claude => ("claude", "@anthropic-ai/claude-code", "CRABFORGE_CLAUDE"),
            Self::Grok => ("grok", "", "CRABFORGE_GROK"),
            Self::Qwen => ("qwen", "@qwen-code/qwen-code", "CRABFORGE_QWEN"),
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
        // The official installer can skip PATH registration. Prefer its native
        // location over old desktop launchers with the same name.
        #[cfg(windows)]
        if matches!(self, Self::Antigravity)
            && let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from)
        {
            paths.push(local.join("agy/bin"));
        }
        if matches!(self, Self::Qwen) {
            for (variable, suffix) in [
                ("QWEN_INSTALL_BIN_DIR", ""),
                ("QWEN_INSTALL_LIB_DIR", "bin"),
                ("QWEN_INSTALL_ROOT", "bin"),
            ] {
                if let Some(path) = env::var_os(variable)
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                {
                    paths.push(path.join(suffix));
                }
            }
        }
        if let Some(home) = env::home_dir() {
            paths.push(home.join(".local/bin"));
            if matches!(self, Self::Grok) {
                paths.push(home.join(".grok/bin"));
            }
            if matches!(self, Self::Qwen) {
                paths.push(home.join(".qwen/bin"));
            }
            if matches!(self, Self::Antigravity) {
                paths.extend([
                    home.join(".antigravity/bin"),
                    home.join(".gemini/antigravity/bin"),
                ]);
            }
        }
        #[cfg(windows)]
        if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            if matches!(self, Self::Qwen) {
                paths.push(local.join("qwen-code/bin"));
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

/// Resolve the same launcher for desktop discovery and `agent` execution. An
/// unknown gateway path must never be interpreted as a program name.
pub fn gateway_command(id: &str) -> Result<Command> {
    if let Some(client) = DesktopClient::from_id(id) {
        return client.command();
    }
    let package = match id {
        "copilot" => "@github/copilot",
        "deveco" => "@deveco/deveco-code",
        "gemini" => "@google/gemini-cli",
        "mimocode" => return installed_command("mimo", "@mimo-ai/cli", "node"),
        "kimi" => "@moonshot-ai/kimi-code",
        "pi" => "@earendil-works/pi-coding-agent",
        "mu" => "mu-agent",
        "omo" => "omo-ai",
        "omp" => return super::omp_profiles::installed(),
        "opencode" => "@opencode/cli",
        "goose" | "vibe" | "crush" | "nanobot" | "prime-agent" => "",
        _ => anyhow::bail!("unknown gateway launcher"),
    };
    installed_command(id, package, "node")
}

/// Resolve npm launchers without a command shell, preserving the client's argument boundaries.
pub fn installed_command(binary: &str, package: &str, runtime: &str) -> Result<Command> {
    let mut paths = search_path();
    if let Some(home) = env::home_dir() {
        paths.extend([home.join(".local/bin"), home.join(".cargo/bin")]);
    }
    #[cfg(windows)]
    if let Some(app_data) = env::var_os("APPDATA").map(PathBuf::from) {
        paths.push(app_data.join("npm"));
    }
    paths.retain(|path| path.is_absolute());
    find_command(OsStr::new(binary), package, runtime, &paths)?.ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, format!("install {binary} on PATH")).into()
    })
}

// The standalone Windows installer writes a forwarding shim in <root>/bin
// and a self-contained distribution in <root>/qwen-code. A path override
// can also point directly at the distribution's own bin/qwen.cmd.
#[cfg(windows)]
fn standalone_qwen(dir: &Path) -> Option<Command> {
    if !dir.ends_with("bin") {
        return None;
    }
    let root = dir.parent()?;
    for dist in [root.join("qwen-code"), root.to_owned()] {
        let entry = dist.join("lib/cli-entry.js");
        let launcher = dist.join("bin/qwen.cmd");
        if !entry.is_file() || !launcher.is_file() {
            continue;
        }
        for runtime in ["node/node.exe", "bun/bun.exe"] {
            let exe = dist.join(runtime);
            if exe.is_file() {
                let mut command = Command::new(exe);
                command.arg(entry).env("QWEN_CODE_LAUNCHER_PATH", launcher);
                return Some(command);
            }
        }
    }
    None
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
            if package == "@qwen-code/qwen-code"
                && name
                    .file_stem()
                    .is_some_and(|s| s.eq_ignore_ascii_case("qwen"))
                && let Some(command) = standalone_qwen(dir)
            {
                return Ok(Some(command));
            }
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
        let bytes = crate::config::read_limited(&manifest, 1024 * 1024)?;
        let meta = crate::json::bounded_value(&bytes).context("invalid npm client manifest")?;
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
        ensure!(
            Path::new(entry).components().all(|part| matches!(
                part,
                std::path::Component::CurDir | std::path::Component::Normal(_)
            )),
            "npm client entry must be relative to its package"
        );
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
        // A bare `node` can resolve against the project working directory on
        // Windows. Resolve before the child receives a gateway credential.
        let runtime = Path::new(runtime).with_extension("exe");
        let executable = std::iter::once(dir.clone())
            .chain(search_path())
            .map(|path| path.join(&runtime))
            .find(|path| path.is_file())
            .context("install the npm client's runtime on PATH")?;
        let mut command = Command::new(executable);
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
    fn standalone_qwen_uses_the_bundled_runtime_and_entry_without_a_shell() -> Result<()> {
        let prefix = tempfile::tempdir()?;
        let root = prefix.path().join("Qwen Code");
        let dist = root.join("qwen-code");
        for dir in [
            root.join("bin"),
            dist.join("bin"),
            dist.join("lib"),
            dist.join("node"),
        ] {
            fs::create_dir_all(dir)?;
        }
        let resolve = |bin| {
            find_command(
                OsStr::new("qwen.cmd"),
                "@qwen-code/qwen-code",
                "node",
                &[bin],
            )
        };
        fs::write(root.join("bin/qwen.cmd"), "")?;
        fs::write(dist.join("bin/qwen.cmd"), "")?;
        fs::write(dist.join("lib/cli-entry.js"), "")?;
        assert!(resolve(root.join("bin"))?.is_none());
        fs::write(dist.join("node/node.exe"), "")?;
        for bin in [root.join("bin"), dist.join("bin")] {
            let command = resolve(bin)?.context("missing Qwen standalone command")?;
            assert_eq!(Path::new(command.get_program()), dist.join("node/node.exe"));
            assert!(command.get_args().eq([dist.join("lib/cli-entry.js")]));
            assert!(
                command
                    .get_envs()
                    .any(|(name, value)| name == "QWEN_CODE_LAUNCHER_PATH"
                        && value.map(Path::new) == Some(&dist.join("bin/qwen.cmd")))
            );
        }
        Ok(())
    }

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
