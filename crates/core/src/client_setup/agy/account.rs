//! agy reads the desktop gateway even with a session-only empty modelProvider.
//! Report only whether it would redirect a Google account conversation.
use super::native_settings;
use crate::project_mcp::jsonc;
use anyhow::{Context, Result, ensure};
use std::{
    env,
    path::{Path, PathBuf},
};

fn admin_path() -> Option<PathBuf> {
    #[cfg(windows)]
    return env::var_os("ProgramData")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|dir| dir.join("Antigravity/admin_settings.json"));
    #[cfg(target_os = "macos")]
    return Some("/Library/Application Support/Antigravity/admin_settings.json".into());
    #[cfg(not(any(windows, target_os = "macos")))]
    Some("/etc/antigravity/admin_settings.json".into())
}

pub fn shared_gateway() -> Result<bool> {
    let home = env::home_dir().context("missing user home")?;
    configured(
        &home.join(".gemini/config/config.json"),
        admin_path().as_deref(),
    )
    .map_err(|_| anyhow::anyhow!("unable to check the shared Antigravity gateway settings"))
}

fn configured(user: &Path, admin: Option<&Path>) -> Result<bool> {
    let mut enabled = true;
    let mut address = false;
    for file in std::iter::once(user).chain(admin) {
        let Some(source) = native_settings::read(&native_settings::path(file)?)? else {
            continue;
        };
        if source.trim().is_empty() {
            continue;
        }
        let document = jsonc::unique_document(&source)?;
        let Some(gateway) = document.get("gateway").filter(|v| !v.is_null()) else {
            continue;
        };
        ensure!(gateway.is_object(), "invalid gateway settings");
        if let Some(flag) = gateway.get("enabled") {
            enabled = flag.as_bool().context("invalid gateway enabled flag")?;
        }
        if let Some(url) = gateway.get("url") {
            address = !url
                .as_str()
                .context("invalid gateway address")?
                .trim()
                .is_empty();
        }
    }
    Ok(enabled && address)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn agy_shared_gateway_honors_user_and_managed_settings() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let user = dir.path().join("config.json");
        let admin = dir.path().join("admin_settings.json");
        let active = || configured(&user, Some(&admin));
        assert!(!active()?);
        let original = "\u{feff}{\n // desktop\n \"gateway\":{\"url\":\"http://127.0.0.1:3330\",\"apiKey\":\"private\"}}";
        fs::write(&user, original)?;
        assert!(active()?);
        fs::write(&admin, r#"{"gateway":{"enabled":false}}"#)?;
        assert!(!active()?);
        assert_eq!(fs::read_to_string(&user)?, original);
        fs::write(&user, r#"{"gateway":{"enabled":false}}"#)?;
        fs::write(
            &admin,
            r#"{"gateway":{"enabled":true,"url":"https://gateway.invalid"}}"#,
        )?;
        assert!(active()?);
        fs::write(&admin, r#"{"gateway":{"enabled":true,"enabled":false}}"#)?;
        assert!(active().is_err());
        fs::remove_file(admin)?;
        assert!(!configured(&user, None)?);
        Ok(())
    }
}
