//! Version and profile lookups have no reason to inherit provider credentials.
use anyhow::{Result, ensure};
use std::{
    env,
    io::{Read, Seek},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(crate) fn client_probe(
    command: &Command,
    args: &[&str],
    profile: Option<&str>,
) -> Result<String> {
    let mut probe = Command::new(command.get_program());
    probe.args(command.get_args()).env_clear();
    for name in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "WINDIR",
        "SystemDrive",
        "ComSpec",
        "TEMP",
        "TMP",
        "TMPDIR",
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "PI_CONFIG_DIR",
        "QWEN_HOME",
        "BUN_INSTALL",
    ] {
        if let Some(value) = env::var_os(name) {
            probe.env(name, value);
        }
    }
    // The standalone Qwen distribution uses its launcher's absolute path.
    for (name, value) in command.get_envs() {
        if name == "QWEN_CODE_LAUNCHER_PATH"
            && let Some(path) = value
        {
            probe.env(name, path);
        }
    }
    if let Some(profile) = profile {
        probe.env("OMP_PROFILE", profile);
        if !profile.is_empty() {
            probe.args(["--profile", profile]);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        probe.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    // A descendant may keep stdout open after the CLI exits. A private file
    // avoids waiting indefinitely for EOF on a pipe.
    let mut output = tempfile::tempfile()?;
    let version = args == ["--version"];
    let stderr = if version {
        probe
            .env("NO_COLOR", "1")
            .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
        Stdio::from(output.try_clone()?)
    } else {
        Stdio::null()
    };
    let mut child = probe
        .args(args)
        .stdin(Stdio::null())
        .stderr(stderr)
        .stdout(output.try_clone()?)
        .spawn()?;
    // Bun loads the full Oh My Pi bundle even for `config path`. On a cold
    // Windows install that alone can take longer than the Qwen version check.
    let timeout = Duration::from_secs(if profile.is_some() { 15 } else { 6 });
    let deadline = Instant::now() + timeout;
    const LIMIT: u64 = 32 * 1024;
    let status = (|| loop {
        if let Some(status) = child.try_wait()? {
            return Ok::<_, anyhow::Error>(status);
        }
        ensure!(
            Instant::now() < deadline,
            "client lookup timed out after {timeout:?}"
        );
        ensure!(
            output.metadata()?.len() <= LIMIT,
            "client lookup output too large"
        );
        std::thread::sleep(Duration::from_millis(20));
    })();
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let status = status?;
    ensure!(status.success(), "client lookup exited with {status}");
    output.rewind()?;
    let mut text = String::new();
    output.take(LIMIT + 1).read_to_string(&mut text)?;
    ensure!(text.len() as u64 <= LIMIT, "client lookup output too large");
    Ok(text)
}

pub(crate) fn client_version(command: &Command, profile: Option<&str>) -> Option<semver::Version> {
    parse_version(&client_probe(command, &["--version"], profile).ok()?)
}

pub(crate) fn parse_version(output: &str) -> Option<semver::Version> {
    use std::sync::LazyLock;
    static COLOR: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap());
    let clean = COLOR.replace_all(output, "");
    // VS Code and derivatives print the editor version, commit and architecture.
    if clean
        .lines()
        .any(|line| line.trim().len() == 40 && line.trim().bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    static LABEL: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?ix)^(?:(?:(?:github\s+)?copilot|(?:google\s+)?antigravity|agy|claude\s+code|qwen(?:[\s-]+code)?|opencode|oh\s+my\s+pi|omp)(?:\s+cli)?[\s:/]+)?(?:version[\s:]+)?v?([0-9]\S*)").unwrap()
    });
    clean.lines().find_map(|line| {
        let captures = LABEL.captures(line.trim().trim_start_matches('\u{feff}'))?;
        semver::Version::parse(&captures[1]).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_versions_ignore_runtime_warnings_and_editor_builds() {
        for (text, version) in [
            (
                "Node.js v22.1.0\r\n\x1b[33mQwen Code v1.0.0-rc.2\x1b[0m",
                "1.0.0-rc.2",
            ),
            ("2.1.33 (Claude Code)", "2.1.33"),
            ("Antigravity CLI version: v1.5.30+win64", "1.5.30+win64"),
            ("GitHub Copilot CLI 1.0.125\nCommit: abc", "1.0.125"),
            ("opencode v2.5.1", "2.5.1"),
            ("omp/v18.1.6", "18.1.6"),
        ] {
            assert_eq!(parse_version(text).unwrap().to_string(), version);
        }
        assert!(parse_version("1.107.0\n0123456789012345678901234567890123456789\nx64").is_none());
        assert!(parse_version("update available 1.1.0").is_none());
    }
}
