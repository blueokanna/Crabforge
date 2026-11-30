use super::{SignInRequired, Site, browser_profile};
use anyhow::{Result, bail};
use http::StatusCode;
use nextjson::Value;
use std::{fmt, fs, path::Path};

#[derive(Clone, Copy, Debug)]
pub(super) enum Pause {
    Restricted,
    Verification,
    RateLimit,
}

impl Pause {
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
    match fs::read(path(root, site)) {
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

pub(super) fn clear(root: &Path, site: Site) -> Result<()> {
    match fs::remove_file(path(root, site)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}
