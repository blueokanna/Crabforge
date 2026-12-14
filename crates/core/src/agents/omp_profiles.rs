use anyhow::{Context, Result, ensure};
use std::{
    env,
    ffi::OsString,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
};

fn selected(explicit: Option<&str>) -> String {
    explicit
        .map(str::to_owned)
        .or_else(|| env::var("OMP_PROFILE").ok())
        .or_else(|| env::var("PI_PROFILE").ok())
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn valid_name(name: &str) -> bool {
    let alnum = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
    let device = name.split('.').next().unwrap_or_default();
    let numbered = device
        .strip_prefix("com")
        .or_else(|| device.strip_prefix("lpt"));
    name.len() <= 64
        && name.bytes().next().is_some_and(alnum)
        && name.bytes().all(|c| alnum(c) || b"._-".contains(&c))
        && !name.ends_with('.')
        && name != "default"
        && !matches!(device, "aux" | "nul" | "con" | "prn")
        && !numbered.is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
}

fn config_path(command: &Command, profile: &str) -> Result<PathBuf> {
    let out = super::client_probe(command, &["config", "path"], Some(profile))
        .with_context(|| format!("could not resolve Oh My Pi profile {profile:?}"))?;
    let path = PathBuf::from(out.trim());
    ensure!(
        path.is_absolute() && path.ends_with("agent"),
        "Oh My Pi reported an unexpected agent directory"
    );
    Ok(path)
}

pub struct Profile {
    pub name: String,
    pub active: bool,
    pub directory: PathBuf,
}

pub fn installed() -> Result<Command> {
    super::installed_command("omp", "@oh-my-pi/pi-coding-agent", "bun")
}

pub(super) fn read_text(path: &Path) -> Result<Option<String>> {
    crate::client_setup::read_gateway_file(path)?
        .map(String::from_utf8)
        .transpose()
        .with_context(|| format!("invalid UTF-8 in {}", path.display()))
}

fn check_directory(path: &Path) -> Result<()> {
    match path.symlink_metadata() {
        Ok(meta) => ensure!(
            meta.is_dir() && !crate::skills::tree::is_link(&meta),
            "expected an unlinked Oh My Pi directory at {}",
            path.display()
        ),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

fn check_profile(home: &Path) -> Result<()> {
    if let Some(parent) = home.parent() {
        if let Some(profiles) = parent.parent().filter(|p| p.ends_with("profiles")) {
            check_directory(profiles)?;
            check_directory(parent)?;
        } else if parent.ends_with("agents") {
            check_directory(parent)?;
        }
    }
    check_directory(home)
}

/// Serialize changes to the model catalog and settings for the selected profile.
pub fn lock(home: &Path) -> Result<fs::File> {
    check_profile(home)?;
    fs::create_dir_all(home)?;
    let file = crate::client_setup::gateway_lock(home)?;
    // Validate both sides of the catalog/scope update before publishing either.
    for name in [
        "models.yml",
        "models.yaml",
        "models.json",
        "config.yml",
        "config.yaml",
        "crabforge-omp-protocol.json",
        "crabforge-scope-history.json",
        "crabforge-advisor-enabled",
    ] {
        crate::client_setup::check_gateway_file(&home.join(name))?;
    }
    Ok(file)
}

pub fn list(dir: &Path, command: &Command) -> Result<Vec<Profile>> {
    let default = config_path(command, "")?;
    let root = default
        .parent()
        .context("missing Oh My Pi config root")?
        .join("profiles");
    let active = selected(None);
    ensure!(
        active.is_empty() || active == "default" || valid_name(&active),
        "invalid Oh My Pi profile {active:?}"
    );
    let mut names = std::collections::BTreeSet::new();
    check_directory(&root)?;
    match fs::read_dir(&root) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                if let Some(name) = entry.file_name().to_str()
                    && valid_name(name)
                    && entry.file_type()?.is_dir()
                    && !crate::skills::tree::is_link(&entry.path().symlink_metadata()?)
                {
                    names.insert(name.to_owned());
                }
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    if valid_name(&active) {
        names.insert(active.clone());
    }
    let active = if active.is_empty() {
        "default"
    } else {
        active.as_str()
    };
    Ok(
        std::iter::once(("default", std::path::absolute(dir.join("agents/omp"))?))
            .chain(
                names
                    .iter()
                    .map(|name| (name.as_str(), root.join(name).join("agent"))),
            )
            .map(|(name, directory)| Profile {
                name: name.into(),
                active: active == name,
                directory,
            })
            .collect(),
    )
}

pub fn settings_directory(dir: &Path, explicit: Option<&str>) -> Result<PathBuf> {
    let profile = selected(explicit);
    if profile.is_empty() || profile == "default" {
        return crate::client_setup::gateway_directory(dir, &["omp"]);
    }
    agent_directory(dir, &mut installed()?, Some(&profile))
}

pub fn agent_directory(
    dir: &Path,
    command: &mut Command,
    explicit: Option<&str>,
) -> Result<PathBuf> {
    let profile = selected(explicit);
    let home = if profile.is_empty() || profile == "default" {
        command.env("OMP_PROFILE", "");
        crate::client_setup::gateway_directory(dir, &["omp"])?
    } else {
        ensure!(valid_name(&profile), "invalid Oh My Pi profile {profile:?}");
        let path = config_path(command, &profile)?;
        ensure!(
            path.ends_with(Path::new("profiles").join(&profile).join("agent")),
            "Oh My Pi reported an unexpected directory for {profile}"
        );
        check_profile(&path)?;
        command.env("OMP_PROFILE", profile);
        path
    };
    command
        .env_remove("PI_PROFILE")
        .env("PI_CODING_AGENT_DIR", &home);
    Ok(home)
}

/// The launcher prepends --provider and --model. From there the native client's
/// bootstrap scans all launch arguments up to its own --. String flags consume
/// even a flag-looking value, while optional and extension flags do not.
pub fn native_profile(args: &[OsString]) -> Result<Option<&str>> {
    let mut selected = None;
    let mut tokens = args.iter();
    while let Some(token) = tokens.next() {
        let Some(flag) = token.to_str() else { continue };
        match flag {
            "--" => break,
            flag if matches!(
                flag.split('=').next(),
                Some("--provider" | "--api-key" | "--model" | "--models")
            ) =>
            {
                anyhow::bail!(
                    "provider or model option conflicts with the Oh My Pi gateway launch"
                );
            }
            "--profile" => {
                let name = tokens
                    .next()
                    .and_then(|n| n.to_str())
                    .filter(|n| !n.is_empty() && !n.starts_with('-'))
                    .context("Oh My Pi --profile requires a name")?;
                selected = Some(name);
            }
            flag if flag.starts_with("--profile=") => {
                let name = &flag["--profile=".len()..];
                ensure!(!name.is_empty(), "Oh My Pi --profile requires a name");
                selected = Some(name);
            }
            "--cwd"
            | "--config"
            | "--add-dir"
            | "--mode"
            | "--fork"
            | "--smol"
            | "--slow"
            | "--goal"
            | "--prewalk-into"
            | "--plan-yolo-into"
            | "--max-time"
            | "--warn-cost"
            | "--max-cost"
            | "--service-tier"
            | "--spinner-interval"
            | "--max-fps"
            | "--motion"
            | "--system-prompt"
            | "--system-prompt-template"
            | "--append-system-prompt"
            | "--provider-session-id"
            | "--prompt-cache-key"
            | "--session-dir"
            | "--tools"
            | "--thinking"
            | "--export"
            | "--hook"
            | "--extension"
            | "-e"
            | "--trusted-extension"
            | "--plugin-dir"
            | "--skills"
            | "--approval-mode" => {
                tokens.next();
            }
            _ => (),
        }
    }
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn respects_native_launch_argument_boundaries() {
        for (args, selected) in [
            (vec!["--system-prompt", "--profile", "work"], None),
            (vec!["--system-prompt", "--api-key", "--", "--model"], None),
            (
                vec![
                    "--session",
                    "--profile=first",
                    "--plan",
                    "--profile",
                    "last",
                ],
                Some("last"),
            ),
            (
                vec!["--profile=work", "--", "--profile=other"],
                Some("work"),
            ),
        ] {
            let args: Vec<_> = args.into_iter().map(OsString::from).collect();
            assert_eq!(native_profile(&args).unwrap(), selected);
        }
        for option in [
            "--model",
            "--provider=other",
            "--models",
            "--api-key=private",
        ] {
            let error = native_profile(&[option.into()]).unwrap_err();
            assert!(!error.to_string().contains("private"));
        }
        for name in [
            "work.",
            "con.device",
            "aux",
            "com0",
            "lpt9.d",
            "A",
            "../escape",
            "default",
        ] {
            assert!(!valid_name(name));
        }
    }
}
