use axum_core::response::Response;
use http::{HeaderMap, StatusCode, header};
use std::{
    collections::BTreeMap,
    sync::{Mutex, RwLock},
    time::Duration,
};
use time::{OffsetDateTime, format_description::well_known::Rfc2822};
use tokio::time::Instant;

pub(super) fn retry_after(headers: &HeaderMap) -> Duration {
    let Some(value) = headers
        .get(header::RETRY_AFTER)
        .and_then(|h| h.to_str().ok())
    else {
        return Duration::ZERO;
    };
    let value = value.trim();
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        return Duration::from_secs(value.parse().unwrap_or(u64::MAX));
    }
    OffsetDateTime::parse(value, &Rfc2822)
        .ok()
        .and_then(|date| Duration::try_from(date - OffsetDateTime::now_utc()).ok())
        .unwrap_or_default()
}

#[derive(Clone, Copy)]
pub(super) struct Window {
    start: Instant,
    delay: Duration,
}

impl Window {
    pub(super) fn deadline(self) -> Option<Instant> {
        self.start.checked_add(self.delay)
    }

    pub(super) fn remaining(self, now: Instant) -> Duration {
        self.delay
            .saturating_sub(now.saturating_duration_since(self.start))
    }
}

/// A provider only allocates entries for models that actually return a retry window.
#[derive(Default)]
pub(super) struct RateLimits(RwLock<BTreeMap<String, Window>>);

impl RateLimits {
    pub(super) fn observe(&self, model: &str, headers: &HeaderMap) -> bool {
        let delay = retry_after(headers);
        if delay.is_zero() {
            return false;
        }
        let mut limits = self.0.write().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        limits.retain(|_, window| !window.remaining(now).is_zero());
        if limits
            .get(model)
            .is_none_or(|window| window.remaining(now) < delay)
        {
            limits.insert(model.to_owned(), Window { start: now, delay });
            return true;
        }
        false
    }

    pub(super) fn active(&self, model: &str) -> Option<Window> {
        self.0
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(model)
            .copied()
            .filter(|window| !window.remaining(Instant::now()).is_zero())
    }

    pub(super) fn retain(&self, listed: impl Fn(&str) -> bool) {
        let now = Instant::now();
        self.0
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|id, window| !window.remaining(now).is_zero() && listed(id));
    }
}

/// When every compatible choice is cooling down, report the first time any can serve.
#[derive(Default)]
pub(super) struct SkippedLimits(Mutex<Option<Window>>);

impl SkippedLimits {
    pub(super) fn skip(&self, active: Option<Window>) -> bool {
        let Some(window) = active else { return false };
        let now = Instant::now();
        let mut first = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if first.is_none_or(|other| window.remaining(now) < other.remaining(now)) {
            *first = Some(window);
        }
        true
    }

    pub(super) fn response(&self) -> Option<Response> {
        let window = (*self.0.lock().unwrap_or_else(|e| e.into_inner()))?;
        Some(response(window.remaining(Instant::now())))
    }
}

// Internal provenance only. A gateway key or queue can also return HTTP 429,
// but that must never be interpreted as an upstream quota refusal.
#[derive(Clone, Copy)]
pub(super) struct Upstream;

pub(super) fn response(delay: Duration) -> Response {
    let seconds = delay
        .as_secs()
        .saturating_add(u64::from(delay.subsec_nanos() != 0));
    let mut response = super::failure(
        StatusCode::TOO_MANY_REQUESTS,
        "upstream model is rate limited",
    );
    response.extensions_mut().insert(Upstream);
    response
        .headers_mut()
        .insert(header::RETRY_AFTER, seconds.into());
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn overlapping_limits_expire_at_the_latest_deadline() {
        let limits = RateLimits::default();
        let set = |model, value| {
            let mut headers = HeaderMap::new();
            headers.insert(header::RETRY_AFTER, http::HeaderValue::from_static(value));
            limits.observe(model, &headers);
        };
        set("a", "10");
        tokio::time::advance(Duration::from_secs(6)).await;
        set("a", "2");
        set("b", "1");
        let skipped = SkippedLimits::default();
        assert!(skipped.skip(limits.active("a")));
        assert!(skipped.skip(limits.active("b")));
        assert_eq!(
            skipped.response().unwrap().headers()[header::RETRY_AFTER],
            "1"
        );
        tokio::time::advance(Duration::from_secs(3)).await;
        assert!(limits.active("a").is_some());
        assert!(limits.active("b").is_none());
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(limits.active("a").is_none());
        set("a", "184467440737095516160");
        assert!(limits.active("a").is_some());
    }
}
