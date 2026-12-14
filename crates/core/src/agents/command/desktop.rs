use super::{find_command, search_path};
use anyhow::Result;
use semver::Version;
use std::{
    collections::HashSet,
    env,
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    process::Command,
};

fn directory(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn install_dirs(binary: &str, mut paths: Vec<PathBuf>, home: Option<&Path>) -> Vec<PathBuf> {
    if binary == "agy" {
        // Older Antigravity editors put their own `agy` launcher on PATH.
        #[cfg(windows)]
        if let Some(local) = directory("LOCALAPPDATA") {
            paths.insert(0, local.join("agy/bin"));
        }
        #[cfg(unix)]
        if let Some(home) = home {
            paths.insert(0, home.join(".local/bin"));
        }
    }
    if binary == "qwen" {
        paths.extend(directory("QWEN_INSTALL_BIN_DIR"));
        paths.extend(directory("QWEN_INSTALL_LIB_DIR").map(|p| p.join("bin")));
        if let Some(root) = directory("QWEN_INSTALL_ROOT") {
            paths.push(root.join("bin"));
            #[cfg(windows)]
            paths.push(root.join("qwen-code/bin"));
            #[cfg(unix)]
            paths.push(root.join("lib/qwen-code/bin"));
        }
        #[cfg(unix)]
        paths.extend(directory("QWEN_INSTALL_LIB_PARENT").map(|p| p.join("qwen-code/bin")));
    }
    if let Some(home) = home {
        paths.push(home.join(".local/bin"));
        match binary {
            "agy" => paths.extend([
                home.join(".antigravity/bin"),
                home.join(".gemini/antigravity/bin"),
            ]),
            "codex" => paths.push(home.join(".codex/bin")),
            "claude" => paths.push(home.join(".claude/local/node_modules/.bin")),
            "opencode" => paths.push(home.join(".opencode/bin")),
            "kimi" => paths.push(home.join(".kimi/bin")),
            "grok" => paths.push(home.join(".grok/bin")),
            "qwen" => {
                paths.push(home.join(".qwen/bin"));
                #[cfg(unix)]
                paths.push(home.join(".local/lib/qwen-code/bin"));
            }
            _ => {}
        }
        paths.extend([home.join(".cargo/bin"), home.join(".bun/bin")]);
        #[cfg(windows)]
        paths.push(home.join("scoop/shims"));
    }
    paths.extend(directory("BUN_INSTALL").map(|p| p.join("bin")));
    paths.extend(directory("PNPM_HOME"));
    if let Some(prefix) = directory("NPM_CONFIG_PREFIX").or_else(|| directory("npm_config_prefix"))
    {
        paths.push(if cfg!(windows) {
            prefix
        } else {
            prefix.join("bin")
        });
    }
    #[cfg(windows)]
    {
        if let Some(local) = directory("LOCALAPPDATA") {
            match binary {
                "copilot" => paths.push(local.join("GitHubCopilotCLI")),
                "qwen" => paths.extend([
                    local.join("qwen-code/bin"),
                    local.join("qwen-code/qwen-code/bin"),
                ]),
                _ => {}
            }
            paths.extend([local.join("Microsoft/WinGet/Links"), local.join("pnpm")]);
        }
        paths.extend(directory("APPDATA").map(|p| p.join("npm")));
    }
    #[cfg(target_os = "macos")]
    paths.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    let mut seen = HashSet::new();
    paths.retain(|p| p.is_absolute() && seen.insert(p.clone()));
    paths
}

fn desktop_launcher(binary: &str, path: &Path) -> bool {
    let Some(dir) = path.parent() else {
        return true;
    };
    let component = |name: &str| dir.iter().any(|part| part.eq_ignore_ascii_case(name));
    let stem = path.file_stem().unwrap_or_default();
    if [
        "code",
        "code-insiders",
        "cursor",
        "antigravity",
        "antigravity ide",
    ]
    .iter()
    .any(|name| stem.eq_ignore_ascii_case(name))
        || dir.ends_with("Contents/MacOS")
        || dir.join("resources/app.asar").is_file()
    {
        return true;
    }
    match binary {
        "copilot" => {
            component("copilot-shim") || component("copilotCli") || component("WindowsApps")
        }
        "agy" => {
            component("Antigravity.app")
                || component("Antigravity IDE.app")
                || dir.parent().is_some_and(|root| {
                    root.join("Antigravity.exe").is_file()
                        || root.join("Antigravity IDE.exe").is_file()
                })
        }
        "codex" => {
            dir.ends_with("Microsoft/WindowsApps") || dir.join("resources/codex.exe").is_file()
        }
        "claude" => component("AnthropicClaude") || component("WindowsApps"),
        "opencode" => dir.join("resources/opencode-cli.exe").is_file(),
        _ => false,
    }
}

pub(super) fn is_cli_path(binary: &str, command: &Command) -> bool {
    let path = Path::new(command.get_program());
    !desktop_launcher(binary, path)
        && !path
            .canonicalize()
            .is_ok_and(|target| desktop_launcher(binary, &target))
}

fn claude_bundles(home: &Path) -> Vec<PathBuf> {
    let platform = match env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };
    let arch = match env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    let suffix = format!("-{platform}-{arch}");
    let mut candidates = Vec::new();
    let mut add = |version: &str, path: PathBuf| {
        if let Ok(version) = Version::parse(version)
            && version.pre.is_empty()
            && version.build.is_empty()
        {
            candidates.push((version, path));
        }
    };
    if let Ok(entries) = home.join(".local/share/claude/versions").read_dir() {
        for entry in entries.flatten() {
            if let Some(name) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.strip_suffix(env::consts::EXE_SUFFIX))
            {
                add(name, entry.path());
            }
        }
    }
    for editor in [".vscode", ".vscode-insiders", ".cursor", ".windsurf"] {
        let Ok(entries) = home.join(editor).join("extensions").read_dir() else {
            continue;
        };
        for entry in entries.flatten() {
            if let Some(name) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.strip_prefix("anthropic.claude-code-"))
            {
                add(
                    name.strip_suffix(&suffix).unwrap_or(name),
                    entry.path().join("resources/native-binary/claude"),
                );
            }
        }
    }
    candidates.sort_unstable_by(|a, b| b.cmp(a));
    candidates.into_iter().map(|(_, path)| path).collect()
}

fn bundles(binary: &str, home: Option<&Path>) -> Vec<PathBuf> {
    match binary {
        "codex" => super::bundled_codex(home),
        "claude" => home.map(claude_bundles).unwrap_or_default(),
        #[cfg(windows)]
        "opencode" => [
            directory("LOCALAPPDATA").map(|p| p.join("Programs")),
            directory("ProgramFiles"),
        ]
        .into_iter()
        .flatten()
        .map(|p| p.join("ai.opencode.desktop/resources/opencode-cli"))
        .collect(),
        #[cfg(target_os = "macos")]
        "opencode" => home
            .map(|p| p.join("Applications"))
            .into_iter()
            .chain([PathBuf::from("/Applications")])
            .map(|p| p.join("OpenCode.app/Contents/Resources/opencode-cli"))
            .collect(),
        _ => Vec::new(),
    }
}

pub(super) fn installed(binary: &str, package: &str, runtime: &str) -> Result<Command> {
    let home = env::home_dir();
    let paths = install_dirs(binary, search_path(), home.as_deref());
    let mut error = None;
    let mut lookup = |name: &OsStr, dir: &PathBuf, package: &str| {
        let command = match find_command(name, package, runtime, std::slice::from_ref(dir)) {
            Ok(command) => command?,
            Err(e) => {
                error.get_or_insert(e);
                return None;
            }
        };
        if !is_cli_path(binary, &command) {
            return None;
        }
        if matches!(binary, "agy" | "copilot" | "claude" | "opencode") {
            let version = crate::agents::client_version(&command, None)?;
            if binary == "opencode" && version.major < 2 {
                error.get_or_insert_with(|| {
                    anyhow::anyhow!("the gateway launcher requires OpenCode 2 or later")
                });
                return None;
            }
        }
        Some(command)
    };
    for dir in &paths {
        if let Some(command) = lookup(OsStr::new(binary), dir, package) {
            return Ok(command);
        }
    }
    if binary == "opencode" {
        for alias in ["opencode2", "opencode-cli"] {
            for dir in &paths {
                if let Some(command) = lookup(OsStr::new(alias), dir, package) {
                    return Ok(command);
                }
            }
        }
    }
    for path in bundles(binary, home.as_deref()) {
        if let (Some(dir), Some(name)) = (path.parent(), path.file_name())
            && let Some(command) = lookup(name, &dir.to_owned(), "")
        {
            return Ok(command);
        }
    }
    Err(error.unwrap_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, format!("install {binary} on PATH")).into()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn excludes_install_shims_and_electron_but_keeps_bundled_cli() -> Result<()> {
        let root = tempfile::tempdir()?;
        let app = root.path().join("ai.opencode.desktop");
        fs::create_dir_all(app.join("resources"))?;
        fs::write(app.join("resources/opencode-cli.exe"), "")?;
        assert!(!is_cli_path(
            "opencode",
            &Command::new(app.join("OpenCode.exe"))
        ));
        assert!(is_cli_path(
            "opencode",
            &Command::new(app.join("resources/opencode-cli.exe"))
        ));
        let codex = root.path().join("WindowsApps/OpenAI.Codex/app");
        fs::create_dir_all(codex.join("resources"))?;
        let cli = codex.join("resources/codex.exe");
        fs::write(&cli, "")?;
        assert!(is_cli_path("codex", &Command::new(cli)));
        for (client, file) in [
            ("codex", "WindowsApps/OpenAI.Codex/app/Codex.exe"),
            ("codex", "Microsoft/WindowsApps/codex.exe"),
            ("copilot", "Code/bin/copilot-shim/copilot.exe"),
            ("copilot", "github.copilot-chat/copilotCli/copilot"),
            ("agy", "Antigravity.app/Contents/Resources/app/bin/agy"),
            ("agy", "Google/Antigravity.exe"),
            ("claude", "AnthropicClaude/app-1.0/Claude.exe"),
        ] {
            assert!(!is_cli_path(client, &Command::new(root.path().join(file))));
        }
        assert!(is_cli_path(
            "copilot",
            &Command::new(root.path().join("GitHubCopilotCLI/copilot.exe"))
        ));
        Ok(())
    }

    #[test]
    fn claude_candidates_sort_native_versions_and_exclude_other_extensions() -> Result<()> {
        let root = tempfile::tempdir()?;
        let home = root.path();
        let versions = home.join(".local/share/claude/versions");
        fs::create_dir_all(&versions)?;
        let native = versions.join(format!("2.10.0{}", env::consts::EXE_SUFFIX));
        fs::write(&native, "")?;
        let extensions = home.join(".vscode/extensions");
        for name in [
            "anthropic.claude-code-2.9.1",
            "other.claude-code-9.9.9",
            "anthropic.claude-code-3.0.0-other-arch",
        ] {
            fs::create_dir_all(extensions.join(name))?;
        }
        assert_eq!(
            claude_bundles(home),
            [
                native,
                extensions.join("anthropic.claude-code-2.9.1/resources/native-binary/claude")
            ]
        );
        Ok(())
    }

    #[cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]
    #[test]
    fn npm_copilot_uses_the_matching_executable_without_running_a_cmd_file() -> Result<()> {
        let root = tempfile::tempdir()?;
        let prefix = root.path();
        let modules = prefix.join("node_modules/@github");
        let arch = if cfg!(target_arch = "x86_64") {
            "x64"
        } else {
            "arm64"
        };
        let native = modules.join(format!("copilot-win32-{arch}/copilot.exe"));
        fs::create_dir_all(native.parent().unwrap())?;
        fs::create_dir_all(modules.join("copilot"))?;
        fs::write(prefix.join("copilot.cmd"), "")?;
        fs::write(
            modules.join("copilot/package.json"),
            r#"{"bin":{"copilot":"npm-loader.js"}}"#,
        )?;
        fs::write(&native, "")?;
        let command = find_command(
            OsStr::new("copilot"),
            "@github/copilot",
            "node",
            &[prefix.to_owned()],
        )?
        .unwrap();
        assert_eq!(Path::new(command.get_program()), native);
        Ok(())
    }

    #[test]
    #[ignore = "checks locally installed clients with --version"]
    fn local_desktop_clients() {
        for id in [
            "agy",
            "claude",
            "copilot",
            "qwen",
            "opencode",
            "gemini",
            "grok",
            "kimi",
            "mimocode",
            "deveco",
            "goose",
            "pi",
            "omp",
            "omo",
            "mu",
            "crush",
            "vibe",
            "nanobot",
            "prime-agent",
        ] {
            match crate::agents::gateway_command(id) {
                Ok(cmd) => {
                    let version = crate::agents::client_version(&cmd, None)
                        .map(|v| format!("{}.{}.{}", v.major, v.minor, v.patch));
                    println!(
                        "{id} {}",
                        version.as_deref().unwrap_or("version unavailable")
                    );
                }
                Err(_) => println!("{id} unavailable"),
            }
        }
    }
}
