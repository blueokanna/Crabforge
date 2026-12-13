use super::{SignInRequired, Site, browser_profile};
use anyhow::{Result, bail};
use courierust::courierust_http::StatusCode;
use nextjson::Value;
use std::{
    fmt, fs,
    path::Path,
    time::{Duration, SystemTime},
};

const RATE_LIMIT_RECOVERY: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug)]
pub(super) enum Pause {
    Restricted,
    Verification,
    RateLimit,
}

impl Pause {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Restricted => "restricted",
            Self::Verification => "verification_required",
            Self::RateLimit => "rate_limited",
        }
    }

    fn wire(self) -> &'static [u8] {
        match self {
            Self::Restricted => b"restricted",
            Self::Verification => b"verification",
            Self::RateLimit => b"rate-limit",
        }
    }

    fn status(self) -> StatusCode {
        match self {
            Self::Restricted | Self::Verification => StatusCode::FORBIDDEN,
            Self::RateLimit => StatusCode::TOO_MANY_REQUESTS,
        }
    }
}

impl fmt::Display for Pause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self {
            Self::Restricted => "the provider restricted web access (HTTP 403)",
            Self::Verification => "the provider requested browser verification",
            Self::RateLimit => "the provider rate-limited web access (HTTP 429)",
        };
        write!(
            f,
            "{reason}; web automation is paused until sign-in is verified in the provider window"
        )
    }
}

impl std::error::Error for Pause {}

#[derive(Debug)]
pub(super) struct Busy;

impl fmt::Display for Busy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the web profile is busy; wait for the current turn or sign-in to finish")
    }
}

impl std::error::Error for Busy {}

#[derive(Debug)]
pub(super) struct SubmissionUncertain;

impl fmt::Display for SubmissionUncertain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the previous web turn may still be active; review it in the provider window and verify sign-in before sending another request")
    }
}

impl std::error::Error for SubmissionUncertain {}

#[derive(Debug)]
pub(super) struct PromptTooLarge;

impl fmt::Display for PromptTooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("web chat turn exceeds 128 KiB")
    }
}

impl std::error::Error for PromptTooLarge {}

pub(crate) fn can_fallback(error: &anyhow::Error) -> bool {
    !error.is::<SubmissionUncertain>() && !error.is::<PromptTooLarge>()
}

pub(crate) fn status(error: &anyhow::Error) -> StatusCode {
    if let Some(pause) = error.downcast_ref::<Pause>() {
        return pause.status();
    }
    if error.is::<SignInRequired>() {
        return StatusCode::UNAUTHORIZED;
    }
    if error.is::<Busy>() {
        return StatusCode::TOO_MANY_REQUESTS;
    }
    if error.is::<SubmissionUncertain>() {
        return StatusCode::CONFLICT;
    }
    if error.is::<PromptTooLarge>() {
        return StatusCode::BAD_REQUEST;
    }
    StatusCode::BAD_GATEWAY
}

pub(super) fn check_page(value: &Value) -> Result<()> {
    match value.get("error").and_then(Value::as_str) {
        Some("restricted") => return Err(Pause::Restricted.into()),
        Some("verification") => return Err(Pause::Verification.into()),
        Some("sign-in") => return Err(SignInRequired.into()),
        Some("connection") => {
            bail!("Chrome stopped at an error page; check the site connection in regular Chrome")
        }
        Some("origin") => {
            return Err(anyhow::Error::new(Pause::Verification)
                .context("the web provider redirected outside its chat site"));
        }
        Some("conversation-changed") => {
            bail!("the web conversation changed while Chrome was processing the turn")
        }
        _ => (),
    }
    match value.get("status").and_then(Value::as_u64) {
        Some(401) => Err(SignInRequired.into()),
        Some(403 | 451) => Err(Pause::Restricted.into()),
        Some(429) => Err(Pause::RateLimit.into()),
        Some(status @ 400..=599) => bail!("the web provider returned HTTP {status}"),
        _ => Ok(()),
    }
}

fn path(root: &Path, site: Site) -> std::path::PathBuf {
    browser_profile(root, site).join("crabforge.web-paused")
}

pub(super) fn check(root: &Path, site: Site) -> Result<()> {
    match crate::config::read_limited(&path(root, site), 32) {
        Ok(state) => Err(match state.as_slice() {
            b"verification" => Pause::Verification,
            b"rate-limit" => Pause::RateLimit,
            _ => Pause::Restricted,
        }
        .into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn record(root: &Path, site: Site, pause: Pause) -> Result<()> {
    crate::config::replace_contents(&path(root, site), pause.wire(), None)
}

pub(super) fn check_recovery(root: &Path, site: Site, now: SystemTime) -> Result<()> {
    match check(root, site) {
        Ok(()) => return Ok(()),
        Err(error) if matches!(error.downcast_ref::<Pause>(), Some(Pause::RateLimit)) => (),
        Err(error) if error.is::<Pause>() => return Ok(()),
        Err(error) => return Err(error),
    }
    let recorded = fs::metadata(path(root, site))?.modified()?;
    let elapsed = now.duration_since(recorded).unwrap_or_default();
    let remaining = RATE_LIMIT_RECOVERY.saturating_sub(elapsed);
    if !remaining.is_zero() {
        let seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0);
        return Err(anyhow::Error::new(Pause::RateLimit).context(format!(
            "wait at least {seconds} seconds before verifying this rate-limited profile"
        )));
    }
    Ok(())
}

pub(super) fn clear(root: &Path, site: Site) -> Result<()> {
    remove_state(&path(root, site))
}

fn submission_path(root: &Path, site: Site) -> std::path::PathBuf {
    browser_profile(root, site).join("crabforge.web-submitted")
}

pub(super) fn check_submission(root: &Path, site: Site) -> Result<()> {
    match fs::symlink_metadata(submission_path(root, site)) {
        Ok(_) => Err(SubmissionUncertain.into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

// Written while holding the profile lock, before sending the submit command.
// The marker contains no prompt, account identity or browser credentials.
pub(super) fn mark_submission(root: &Path, site: Site) -> Result<()> {
    let path = submission_path(root, site);
    let file = fs::File::create_new(&path).map_err(|error| match error.kind() {
        std::io::ErrorKind::AlreadyExists => anyhow::Error::new(SubmissionUncertain),
        _ => error.into(),
    })?;
    file.sync_all()?;
    #[cfg(unix)]
    fs::File::open(path.parent().expect("the profile is the parent"))?.sync_all()?;
    Ok(())
}

pub(super) fn clear_submission(root: &Path, site: Site) -> Result<()> {
    remove_state(&submission_path(root, site))
}

fn remove_state(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submission_marker_is_exclusive_and_isolated_from_other_profiles() -> Result<()> {
        let root = tempfile::tempdir()?;
        let site = Site::DeepSeek;
        fs::create_dir_all(browser_profile(root.path(), site))?;
        mark_submission(root.path(), site)?;
        assert_eq!(fs::metadata(submission_path(root.path(), site))?.len(), 0);
        assert!(
            mark_submission(root.path(), site)
                .unwrap_err()
                .is::<SubmissionUncertain>()
        );
        assert!(
            check_submission(root.path(), site)
                .unwrap_err()
                .is::<SubmissionUncertain>()
        );
        check_submission(root.path(), Site::ChatGPT)?;
        clear_submission(root.path(), site)?;
        check_submission(root.path(), site)
    }

    #[test]
    fn rate_limit_recovery_requires_a_cooldown_and_explicit_clear() -> Result<()> {
        let root = tempfile::tempdir()?;
        let site = Site::DeepSeek;
        fs::create_dir_all(browser_profile(root.path(), site))?;
        record(root.path(), site, Pause::RateLimit)?;
        let recorded = fs::metadata(path(root.path(), site))?.modified()?;
        assert!(
            check_recovery(root.path(), site, recorded)
                .unwrap_err()
                .is::<Pause>()
        );
        check_recovery(root.path(), site, recorded + RATE_LIMIT_RECOVERY)?;
        assert!(check(root.path(), site).unwrap_err().is::<Pause>());
        clear(root.path(), site)?;
        check(root.path(), site)
    }
}
