use anyhow::{Context, Result};
use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Command,
};

mod desktop;

#[derive(Clone, Copy)]
pub enum DesktopClient {
    Codex,
    Antigravity,
    Gemini,
    Claude,
    Copilot,
    Grok,
    OpenCode,
    Qwen,
}

impl DesktopClient {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "codex" => Some(Self::Codex),
            "agy" => Some(Self::Antigravity),
            "gemini" => Some(Self::Gemini),
            "claude" => Some(Self::Claude),
            "copilot" => Some(Self::Copilot),
            "grok" => Some(Self::Grok),
            "opencode" => Some(Self::OpenCode),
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
            Self::Gemini => "https://geminicli.com/docs/get-started/installation/",
            Self::Claude => "https://code.claude.com/docs/en/setup",
            Self::Copilot => {
                "https://docs.github.com/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli"
            }
            Self::Grok => "https://docs.grok.com/build/overview",
            Self::OpenCode => "https://opencode.ai/docs/",
            Self::Qwen => "https://github.com/QwenLM/qwen-code#installation",
        };
        open::that_detached(url).context("open the official CLI installation guide")
    }

    pub fn command(self) -> Result<Command> {
        let (binary, package, setting) = match self {
            Self::Codex => ("codex", "@openai/codex", "CRABFORGE_CODEX"),
            Self::Antigravity => ("agy", "", "CRABFORGE_AGY"),
            Self::Gemini => ("gemini", "@google/gemini-cli", "CRABFORGE_GEMINI"),
            Self::Claude => ("claude", "@anthropic-ai/claude-code", "CRABFORGE_CLAUDE"),
            Self::Copilot => ("copilot", "@github/copilot", "CRABFORGE_COPILOT"),
            Self::Grok => ("grok", "", "CRABFORGE_GROK"),
            Self::OpenCode => ("opencode", "@opencode/cli", "CRABFORGE_OPENCODE"),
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
            return command
                .filter(|cmd| desktop::is_cli_path(binary, cmd))
                .with_context(|| format!("{setting} does not point to a usable CLI"));
        }

        desktop::installed(binary, package, "node")
            .with_context(|| format!("install {binary} or set {setting} to its executable path"))
    }
}

fn bundled_codex(home: Option<&Path>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(home) = home {
        for editor in [".vscode", ".vscode-insiders", ".cursor", ".windsurf"] {
            paths.extend(codex_extension_bins(&home.join(editor).join("extensions")));
        }
        #[cfg(target_os = "macos")]
        paths.push(home.join("Applications/Codex.app/Contents/Resources"));
    }
    #[cfg(target_os = "macos")]
    paths.push(PathBuf::from("/Applications/Codex.app/Contents/Resources"));
    #[cfg(windows)]
    {
        if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            paths.push(local.join("Programs/Codex/resources"));
        }
        paths.extend(store_codex_resources());
    }
    paths.into_iter().map(|dir| dir.join("codex")).collect()
}

fn codex_extension_bins(extensions: &Path) -> Vec<PathBuf> {
    let arch = env::consts::ARCH;
    let os = match env::consts::OS {
        "macos" => "darwin",
        os => os,
    };
    let platform = if cfg!(windows) { "win32" } else { os };
    let vs_arch = match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        arch => arch,
    };
    let suffix = format!("-{platform}-{vs_arch}");
    let mut versions = Vec::new();
    if let Ok(entries) = extensions.read_dir() {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(version) = name
                .to_str()
                .and_then(|s| s.strip_prefix("openai.chatgpt-"))
            else {
                continue;
            };
            let Ok(version) =
                semver::Version::parse(version.strip_suffix(&suffix).unwrap_or(version))
            else {
                continue;
            };
            if version.pre.is_empty() && version.build.is_empty() {
                versions.push((
                    version,
                    entry.path().join("bin").join(format!("{os}-{arch}")),
                ));
            }
        }
    }
    versions.sort_unstable_by(|a, b| b.cmp(a));
    versions.into_iter().map(|(_, path)| path).collect()
}

#[cfg(windows)]
fn store_codex_resources() -> Option<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS},
        Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily},
    };
    // The Store application entry point launches the GUI. Only its bundled CLI speaks stdio.
    let family = windows_sys::core::w!("OpenAI.Codex_2p2nqsd0c76g0");
    let (mut count, mut len) = (0, 0);
    // SAFETY: Query lengths first. The returned name pointers refer to `buffer`,
    // which stays alive until the last GetPackagePathByFullName call.
    unsafe {
        if GetPackagesByPackageFamily(family, &mut count, null_mut(), &mut len, null_mut())
            != ERROR_INSUFFICIENT_BUFFER
        {
            return None;
        }
        let mut names = vec![null_mut(); count as usize];
        let mut buffer = vec![0u16; len as usize];
        if GetPackagesByPackageFamily(
            family,
            &mut count,
            names.as_mut_ptr(),
            &mut len,
            buffer.as_mut_ptr(),
        ) != ERROR_SUCCESS
        {
            return None;
        }
        for name in names.into_iter().take(count as usize) {
            let mut size = 0;
            if GetPackagePathByFullName(name, &mut size, null_mut()) != ERROR_INSUFFICIENT_BUFFER {
                continue;
            }
            let mut path = vec![0u16; size as usize];
            if GetPackagePathByFullName(name, &mut size, path.as_mut_ptr()) == ERROR_SUCCESS
                && size > 0
            {
                let dir = PathBuf::from(OsString::from_wide(&path[..size as usize - 1]))
                    .join("app/resources");
                if dir.join("codex.exe").is_file() {
                    return Some(dir);
                }
            }
        }
    }
    None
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
        "deveco" => "@deveco/deveco-code",
        "mimocode" => return installed_command("mimo", "@mimo-ai/cli", "node"),
        "kimi" => "@moonshot-ai/kimi-code",
        "pi" => "@earendil-works/pi-coding-agent",
        "mu" => "mu-agent",
        "omo" => "omo-ai",
        "omp" => return super::omp_profiles::installed(),
        "goose" | "vibe" | "crush" | "nanobot" | "prime-agent" => "",
        _ => anyhow::bail!("unknown gateway launcher"),
    };
    installed_command(id, package, "node")
}

/// Resolve npm launchers without a command shell, preserving the client's argument boundaries.
pub fn installed_command(binary: &str, package: &str, runtime: &str) -> Result<Command> {
    desktop::installed(binary, package, runtime)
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
        if package == "@github/copilot"
            && let Some((arch, _)) = windows_target
        {
            let native = format!("@github/copilot-win32-{arch}/copilot.exe");
            for base in [package_dir.join("node_modules"), modules.clone()] {
                let candidate = base.join(&native);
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
    #[cfg(target_arch = "x86_64")]
    fn bundled_codex_prefers_newest_usable_matching_extension() -> Result<()> {
        let root = tempfile::tempdir()?;
        let bin = |name: &str| root.path().join(name).join("bin/windows-x86_64");
        for name in [
            "openai.chatgpt-26.9.1-win32-x64",
            "openai.chatgpt-26.10.2-win32-x64",
            "openai.chatgpt-27.10.1-win32-arm64",
            "other.chatgpt-99.0.0-win32-x64",
        ] {
            fs::create_dir_all(bin(name))?;
            fs::write(bin(name).join("codex.exe"), "")?;
        }
        fs::create_dir_all(bin("openai.chatgpt-26.12.1-win32-x64"))?;
        let paths = codex_extension_bins(root.path());
        let cmd = find_command(OsStr::new("codex"), "", "", &paths)?.unwrap();
        assert_eq!(
            Path::new(cmd.get_program()),
            bin("openai.chatgpt-26.10.2-win32-x64").join("codex.exe")
        );
        Ok(())
    }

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
