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
    let mut child = probe
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(output.try_clone()?)
        .spawn()?;
    // Bun loads the full Oh My Pi bundle even for `config path`. On a cold
    // Windows install that alone can take longer than the Qwen version check.
    let timeout = Duration::from_secs(if profile.is_some() { 15 } else { 3 });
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
