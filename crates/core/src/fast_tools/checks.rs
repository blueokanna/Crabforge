use super::*;
use crate::process_group::ProcessGroup;
use std::{
    process::Stdio,
    sync::LazyLock,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    sync::Semaphore,
};

static SLOTS: Semaphore = Semaphore::const_new(8);

// Never let an inherited Gemini gateway key or provider environment variable
// become part of a build script's environment or its captured diagnostics.
fn prepare(command: &mut Command, root: &Path) {
    command
        .env_clear()
        .envs(std::env::vars_os().filter(|(k, v)| {
            let key = k.to_string_lossy().to_ascii_uppercase();
            if matches!(key.as_str(), "HTTP_PROXY" | "HTTPS_PROXY") {
                return !v.to_string_lossy().contains('@');
            }
            matches!(
                key.as_str(),
                "PATH"
                    | "PATHEXT"
                    | "SYSTEMROOT"
                    | "WINDIR"
                    | "SYSTEMDRIVE"
                    | "COMSPEC"
                    | "HOME"
                    | "USERPROFILE"
                    | "APPDATA"
                    | "LOCALAPPDATA"
                    | "HOMEDRIVE"
                    | "HOMEPATH"
                    | "PROGRAMFILES"
                    | "PROGRAMFILES(X86)"
                    | "PROGRAMDATA"
                    | "TEMP"
                    | "TMP"
                    | "TMPDIR"
                    | "LANG"
                    | "LC_ALL"
                    | "USER"
                    | "USERNAME"
                    | "XDG_CACHE_HOME"
                    | "XDG_CONFIG_HOME"
                    | "CARGO_HOME"
                    | "RUSTUP_HOME"
                    | "RUSTUP_TOOLCHAIN"
                    | "CARGO_TARGET_DIR"
                    | "GOPATH"
                    | "GOROOT"
                    | "JAVA_HOME"
                    | "ANDROID_HOME"
                    | "FLUTTER_ROOT"
                    | "PUB_CACHE"
                    | "VIRTUAL_ENV"
                    | "NO_PROXY"
                    | "SSL_CERT_FILE"
                    | "SSL_CERT_DIR"
            )
        }))
        .env("NO_COLOR", "1")
        .current_dir(root)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
}

async fn drain(
    mut pipe: impl AsyncRead + Unpin,
    limit: usize,
    tail: bool,
) -> std::io::Result<String> {
    let mut buffer = [0u8; 8192];
    let mut bytes = Vec::new();
    let mut truncated = false;
    loop {
        let n = pipe.read(&mut buffer).await?;
        if n == 0 {
            break;
        }
        if tail {
            bytes.extend_from_slice(&buffer[..n]);
            if bytes.len() > limit {
                bytes.drain(..bytes.len() - limit);
                truncated = true;
            }
        } else {
            let keep = n.min(limit - bytes.len());
            bytes.extend_from_slice(&buffer[..keep]);
            truncated |= keep < n;
        }
    }
    if truncated && !tail {
        bytes.extend_from_slice(b"\n[truncated]");
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

async fn capture(
    mut command: Command,
    seconds: u64,
    tail: bool,
    limit: usize,
) -> Result<(i32, String, String)> {
    tokio::time::timeout(Duration::from_secs(seconds), async {
        let _slot = SLOTS.acquire().await?;
        let (mut child, _group) = ProcessGroup::spawn(&mut command)?;
        let stdout = child.stdout.take().context("missing child stdout")?;
        let stderr = child.stderr.take().context("missing child stderr")?;
        let (status, out, err) = tokio::try_join!(
            child.wait(),
            drain(stdout, limit, tail),
            drain(stderr, LIMIT, tail)
        )?;
        Ok((status.code().unwrap_or(-1), out, err))
    })
    .await
    .context("timed out")?
}

pub(super) async fn git(root: &Path, args: &[&str], timeout: u64) -> Result<String> {
    let mut command = Command::new("git");
    prepare(&mut command, root);
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .args([
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=",
            "-c",
            "color.ui=false",
        ])
        .args(args);
    let limit = if args.contains(&"-z") {
        8 * 1024 * 1024
    } else {
        LIMIT
    };
    let (code, out, err) = capture(command, timeout, false, limit).await?;
    ensure!(
        code == 0 || code == 1 && args.first() == Some(&"grep"),
        "Git exited with {code} {}",
        err.trim()
    );
    Ok(out)
}

fn shell(line: &str) -> Command {
    #[cfg(windows)]
    {
        let mut command = Command::new("powershell.exe");
        command.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", line]);
        command
    }
    #[cfg(unix)]
    {
        let mut command = Command::new(if Path::new("/bin/bash").exists() {
            "/bin/bash"
        } else {
            "/bin/sh"
        });
        command.args(["-c", line]);
        command
    }
}

fn tail(text: &str) -> String {
    static ANSI: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"\x1b(?:\[[0-9;?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\))").unwrap()
    });
    let clean = ANSI.replace_all(text, "");
    let mut lines = clean
        .trim_end()
        .lines()
        .rev()
        .take(40)
        .map(|s| s.rsplit('\r').next().unwrap_or_default())
        .collect::<Vec<_>>();
    lines.reverse();
    let out = lines.join("\n");
    out[out.ceil_char_boundary(out.len().saturating_sub(2400))..].to_string()
}

pub(super) async fn check(root: &Path, line: &str, name: &str, seconds: u64) -> (bool, String) {
    let mut command = shell(line);
    prepare(&mut command, root);
    let now = Instant::now();
    let outcome = capture(command, seconds, true, LIMIT).await;
    let elapsed = now.elapsed().as_secs_f32();
    let name = clip(name, 80);
    match outcome {
        Ok((0, _, _)) => (true, format!("ok  {name} ({elapsed:.1}s)")),
        Ok((code, out, err)) => (
            false,
            format!(
                "FAIL {name} (exit {code}, {elapsed:.1}s)\n{}",
                tail(&format!("{out}\n{err}"))
            ),
        ),
        Err(e) => (false, format!("FAIL {name} ({elapsed:.1}s) {e}")),
    }
}

pub(super) async fn run(root: &Path, args: &Value) -> Result<String> {
    let commands = items(args, "commands", 8)?;
    let mut jobs = Vec::new();
    for c in commands {
        let line = if let Some(text) = c.as_str() {
            text
        } else {
            required(c, "cmd")?
        };
        ensure!(
            !line.trim().is_empty() && line.len() <= 32768 && !line.contains('\0'),
            "invalid command"
        );
        let name = c.get("name").and_then(Value::as_str).unwrap_or(line);
        jobs.push(check(root, line, name, number(c, "timeout", 300, 1800)?));
    }
    let results = futures_util::future::join_all(jobs).await;
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let mut summary = format!("{passed} of {} passed", commands.len());
    for (_, result) in results {
        summary.push('\n');
        let share = 7900 / commands.len();
        if result.len() > share
            && let Some((header, body)) = result.split_once('\n')
        {
            // Keep the failure diagnostic at the end even for eight noisy checks.
            summary.push_str(header);
            summary.push_str("\n…\n");
            let start = body
                .len()
                .saturating_sub(share.saturating_sub(header.len() + 5));
            summary.push_str(&body[body.ceil_char_boundary(start)..]);
        } else {
            summary.push_str(&clip(&result, share));
        }
    }
    Ok(summary)
}
