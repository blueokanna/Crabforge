//! Search credentials stay in the gateway process. A single admission covers
//! the whole plan, with separate limits on concurrent provider exchanges.
use super::{
    Admission, Credentials, Query, REPLY_LIMIT as MAX_REPLY, Wire,
    provider::{Findings, Source, field, list},
    refusal, search_reply,
    selection::Answer,
};
use crate::{
    config::{SearchKeyPick, SearchService as Service},
    gateway::{
        Destination, Gateway, Target, lanes,
        session::Caller,
        telemetry::{Exchange, WebRun},
    },
    redaction::{Replacements, RequestMask},
    upstream::ForwardClient,
};
use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use courierust::courierust_http::HeaderValue;
use futures_util::{StreamExt, stream};

use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;
use url::Url;
use zeroize::Zeroizing;

mod plan;
mod reply;
pub(super) use plan::Plan;
pub(in crate::gateway) use reply::echoes;
#[cfg(test)]
mod tests;

type Keys = Zeroizing<Vec<String>>;
type Fingerprint = [u8; 32];

pub(in crate::gateway::mcp) enum Search {
    Services(Vec<Vec<Service>>),
    Plan(plan::Plan),
}

#[derive(Clone, Copy)]
enum Format {
    Service(Service),
    Kimi,
}

#[derive(Default)]
struct Rotation {
    next: usize,
    resting: BTreeMap<Fingerprint, Instant>,
}

pub(in crate::gateway::mcp) struct SearchPool {
    permits: Arc<Semaphore>,
    rotations: Mutex<BTreeMap<Service, Rotation>>,
    plan_limits: Cooldowns,
    api_limits: Cooldowns,
}

impl Default for SearchPool {
    fn default() -> Self {
        Self {
            permits: Arc::new(Semaphore::new(8)),
            rotations: Default::default(),
            plan_limits: Default::default(),
            api_limits: Default::default(),
        }
    }
}

// A positive Retry-After is independent of key ordering. In particular,
// another in-flight success must not wake the credential early.
#[derive(Default)]
struct Cooldowns(Mutex<BTreeMap<Fingerprint, tokio::time::Instant>>);

impl Cooldowns {
    fn remaining(&self, account: &Fingerprint) -> Option<Duration> {
        let limits = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let until = *limits.get(account)?;
        let left = until.saturating_duration_since(tokio::time::Instant::now());
        (!left.is_zero()).then_some(left)
    }

    fn pause(&self, account: Fingerprint, delay: Duration) {
        if delay.is_zero() {
            return;
        }
        let now = tokio::time::Instant::now();
        let until = now + delay.min(Duration::from_secs(86400));
        let mut limits = self.0.lock().unwrap_or_else(|e| e.into_inner());
        limits.retain(|_, expiry| *expiry > now);
        if limits.len() >= 1024
            && !limits.contains_key(&account)
            && let Some((&oldest, _)) = limits.iter().min_by_key(|(_, at)| **at)
        {
            limits.remove(&oldest);
        }
        let expiry = limits.entry(account).or_insert(until);
        *expiry = (*expiry).max(until);
    }
}

impl SearchPool {
    pub(in crate::gateway::mcp) async fn acquire(
        &self,
    ) -> Result<tokio::sync::OwnedSemaphorePermit> {
        Ok(self.permits.clone().acquire_owned().await?)
    }

    // Both the permit and the settings check can yield to a concurrent
    // exchange. A newly paused key must not create an attempt or send bytes.
    async fn api_permit(
        &self,
        account: &Fingerprint,
        current: impl Future<Output = bool>,
    ) -> Result<Option<tokio::sync::OwnedSemaphorePermit>> {
        if self.api_limits.remaining(account).is_some() {
            return Ok(None);
        }
        let permit = self.acquire().await?;
        ensure!(current.await, lanes::Refusal::Revoked);
        Ok(self
            .api_limits
            .remaining(account)
            .is_none()
            .then_some(permit))
    }

    fn order(
        &self,
        service: Service,
        keys: &[String],
        pick: SearchKeyPick,
        now: Instant,
    ) -> Vec<(usize, Fingerprint)> {
        let mut order: Vec<_> = keys
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let id = Sha256::new()
                    .chain_update(service.wire_value())
                    .chain_update([0])
                    .chain_update(k)
                    .finalize();
                (i, id.into())
            })
            .collect();
        if order.len() < 2 {
            return order;
        }
        let mut entries = self.rotations.lock().unwrap_or_else(|e| e.into_inner());
        let state = entries.entry(service).or_default();
        state
            .resting
            .retain(|hash, until| *until > now && order.iter().any(|(_, id)| id == hash));
        if pick == SearchKeyPick::Rotate {
            order.rotate_left(state.next % keys.len());
            state.next = (state.next + 1) % keys.len();
        }
        order.sort_by_key(|(_, id)| state.resting.get(id).copied());
        order
    }

    fn update(&self, service: Service, key: Fingerprint, until: Option<Instant>) {
        let mut entries = self.rotations.lock().unwrap_or_else(|e| e.into_inner());
        let state = entries.entry(service).or_default();
        if let Some(until) = until {
            state.resting.insert(key, until);
        } else {
            state.resting.remove(&key);
        }
    }
}

fn split_keys(raw: &str) -> Option<Keys> {
    let mut keys = Zeroizing::new(Vec::new());
    for k in raw
        .split(|c: char| c.is_ascii_whitespace() || matches!(c, ',' | ';'))
        .filter(|s| !s.is_empty())
    {
        if k.len() > 8192 || !k.bytes().all(|v| v.is_ascii_graphic()) {
            return None;
        }
        if !keys.iter().any(|prev| prev == k) {
            if keys.len() >= 32 {
                return None;
            }
            keys.push(k.to_owned());
        }
    }
    Some(keys)
}

impl Service {
    pub(crate) fn keys(self) -> Option<Keys> {
        let name = match self {
            Self::Brave => "CRABFORGE_BRAVE_API_KEY",
            Self::Tavily => "CRABFORGE_TAVILY_API_KEY",
            Self::Exa => "CRABFORGE_EXA_API_KEY",
            Self::Firecrawl => "CRABFORGE_FIRECRAWL_API_KEY",
            Self::You => "CRABFORGE_YOU_API_KEY",
            Self::DeepSeek => "CRABFORGE_DEEPSEEK_API_KEY",
            Self::Ollama => "CRABFORGE_OLLAMA_API_KEY",
            Self::Volcengine => "CRABFORGE_VOLCENGINE_API_KEY",
            Self::Wsa => "CRABFORGE_WSA_API_KEY",
            Self::TinyFish => "CRABFORGE_TINYFISH_API_KEY",
            Self::Jina => "CRABFORGE_JINA_API_KEY",
            Self::ContextDev => "CRABFORGE_CONTEXTDEV_API_KEY",
            Self::Searxng => "CRABFORGE_SEARXNG_API_KEY",
        };
        let raw = match std::env::var(name) {
            Ok(s) => Zeroizing::new(s),
            Err(std::env::VarError::NotPresent) => Zeroizing::default(),
            Err(_) => return None,
        };
        let mut keys = split_keys(&raw)?;
        if keys.is_empty() {
            if !matches!(self, Self::You | Self::ContextDev | Self::Searxng) {
                return None;
            }
            keys.push(String::new());
        }
        Some(keys)
    }

    pub(super) fn available(self) -> bool {
        self.keys().is_some() && (self != Self::Searxng || searxng_url().is_some())
    }

    fn request(
        self,
        q: &Query,
        key: &str,
        searxng: Option<Url>,
    ) -> Result<crate::exchange::Outbound> {
        let text = q.scoped();
        let clip = |n| text.chars().take(n).collect::<String>();
        let get = |url: Url| crate::exchange::Submission::get(url.as_str()).segments(vec![]);
        let today = || {
            jiff::tz::TimeZone::UTC
                .to_datetime(jiff::Timestamp::now())
                .date()
        };
        let mut request = match self {
            Self::Brave => {
                let mut url = Url::parse(if q.images {
                    "https://api.search.brave.com/res/v1/images/search"
                } else {
                    "https://api.search.brave.com/res/v1/web/search"
                })?;
                url.query_pairs_mut()
                    .append_pair("q", &text)
                    .append_pair("count", &q.count.to_string());
                if let Some(days) = q.days
                    && !q.images
                {
                    let end = today();
                    let start = end.checked_sub(jiff::Span::new().days(days as i64))?;
                    url.query_pairs_mut()
                        .append_pair("freshness", &format!("{start}to{end}"));
                }
                get(url)?
            }
            Self::Tavily => {
                let mut args = json!({"query":text,"search_depth":"basic","max_results":q.count,"include_images":q.images,"include_domains":q.allowed,"exclude_domains":q.blocked});
                if let Some(days) = q.days {
                    let start = today().checked_sub(jiff::Span::new().days(days as i64))?;
                    args.as_object_mut()
                        .unwrap()
                        .insert("start_date".into(), json!(start.to_string()));
                }
                post("https://api.tavily.com/search", args)?
            }
            Self::Exa => {
                let mut args = json!({"query":text,"numResults":q.count,"contents":{"text":{"maxCharacters":1500}}});
                if let Some(days) = q.days {
                    let start = jiff::Timestamp::now()
                        .checked_sub(jiff::SignedDuration::from_hours(24 * days as i64))?;
                    args.as_object_mut()
                        .unwrap()
                        .insert("startPublishedDate".into(), json!(start.to_string()));
                }
                post("https://api.exa.ai/search", args)?
            }
            Self::Firecrawl => {
                let mut args = json!({"query":text,"limit":q.count});
                if q.images {
                    args.as_object_mut()
                        .unwrap()
                        .insert("sources".into(), json!(["images"]));
                }
                post("https://api.firecrawl.dev/v2/search", args)?
            }
            Self::You if key.is_empty() => {
                let mut url = Url::parse("https://api.you.com/v1/agents/search")?;
                url.query_pairs_mut()
                    .append_pair("query", &text)
                    .append_pair("count", &q.count.to_string());
                get(url)?
            }
            Self::You => post(
                "https://ydc-index.io/v1/search",
                json!({"query":text,"count":q.count}),
            )?,
            Self::DeepSeek => post(
                "https://api.deepseek.com/v1/tools/search",
                json!({"query":clip(128),"count":q.count}),
            )?,
            Self::Ollama => post(
                "https://ollama.com/api/web_search",
                json!({"query":text,"max_results":q.count.min(10)}),
            )?,
            Self::Volcengine => post(
                "https://open.feedcoopapi.com/search_api/web_search",
                json!({"Query":clip(100),"SearchType":"web","Count":q.count,"Filter":{"NeedUrl":true}}),
            )?,
            Self::Wsa => post(
                "https://api.wsa.cloud.tencent.com/SearchPro",
                json!({"Query":text,"Cnt":q.count.div_ceil(10)*10}),
            )?,
            Self::TinyFish => {
                let mut url = Url::parse("https://api.search.tinyfish.ai/")?;
                url.query_pairs_mut().append_pair("query", &text);
                get(url)?
            }
            Self::Jina => {
                let mut r = post("https://s.jina.ai/", json!({"q":text,"num":q.count}))?;
                r.request.headers.insert(
                    "x-respond-with".into(),
                    HeaderValue::from_static("no-content"),
                );
                r
            }
            Self::ContextDev => post(
                "https://api.context.dev/v1/web/search",
                json!({"query":clip(500),"numResults":q.count}),
            )?,
            Self::Searxng => {
                let mut url = searxng.context("SearXNG endpoint unavailable")?;
                url.query_pairs_mut()
                    .append_pair("q", &text)
                    .append_pair("format", "json");
                if q.images {
                    url.query_pairs_mut().append_pair("categories", "images");
                }
                get(url)?
            }
        };
        headers(&mut request);
        if !key.is_empty() {
            let (name, value) = match self {
                Self::Brave => (
                    "x-subscription-token",
                    HeaderValue::from_bytes(key.as_bytes())?,
                ),
                Self::Exa | Self::You | Self::TinyFish => {
                    ("x-api-key", HeaderValue::from_bytes(key.as_bytes())?)
                }
                _ => ("authorization", bearer(key)?),
            };

            request.request.headers.insert(name.into(), value);
        }
        Ok(request)
    }
}

fn post(url: &str, value: Value) -> Result<crate::exchange::Outbound> {
    let bytes = nextjson::to_vec(&value).map_err(|_| anyhow::anyhow!("Cannot encode query"))?;
    crate::exchange::Submission::post(url)
        .header("content-type", "application/json")
        .header("content-length", bytes.len().to_string())
        .segments(vec![Bytes::from(bytes)])
}

pub(in crate::gateway) fn bearer(key: &str) -> Result<HeaderValue> {
    let value = HeaderValue::from_bytes(Zeroizing::new(format!("Bearer {key}")).as_bytes())?;

    Ok(value)
}

fn headers(request: &mut crate::exchange::Outbound) {
    request.request.headers.insert(
        "user-agent".into(),
        HeaderValue::from_static(crate::USER_AGENT),
    );
    request.request.headers.insert(
        "accept".into(),
        HeaderValue::from_static("application/json"),
    );
    request.request.headers.insert(
        "accept-encoding".into(),
        HeaderValue::from_static("identity"),
    );
}

fn searxng_url() -> Option<Url> {
    let raw = std::env::var("CRABFORGE_SEARXNG_URL").ok()?;
    endpoint(&raw)
}

// Only the gateway operator supplies the SearXNG base URL. The caller
// supplies query parameters, never a destination or authentication header.
fn endpoint(raw: &str) -> Option<Url> {
    let mut url = Url::parse(raw.trim()).ok()?;
    if !super::provider::fetchable(&url) || url.query().is_some() || url.fragment().is_some() {
        return None;
    }
    let base = url.path().trim_end_matches('/');
    if !base.ends_with("/search") {
        url.set_path(&format!("{base}/search"));
    }
    Some(url)
}

enum Outcome {
    Pages(u16, Vec<Source>),
    Refused(u16, Duration),
    Failed(u16),
}

pub(in crate::gateway) fn validate_headers(
    headers: &courierust::courierust_http::HeaderMap,
) -> Result<()> {
    ensure!(
        headers
            .get_all("content-encoding")
            .all(|v| v.as_bytes().eq_ignore_ascii_case(b"identity")),
        "Unsupported search reply encoding"
    );
    ensure!(
        headers.get_all("content-length").all(|v| v
            .to_str()
            .ok()
            .and_then(|n| n.parse::<usize>().ok())
            .is_some_and(|n| n <= MAX_REPLY)),
        "Search reply exceeds 2 MiB"
    );
    Ok(())
}

fn validate_pages(pages: &[Source], keys: &[String]) -> Result<()> {
    ensure!(
        !pages
            .iter()
            .flat_map(Source::fields)
            .any(|s| reply::echoes(s, keys)),
        "Search API returned invalid content"
    );
    Ok(())
}

async fn exchange(
    client: &ForwardClient,
    request: crate::exchange::Outbound,
    format: Format,
    query: Arc<Query>,
    keys: Arc<Keys>,
    permit: tokio::sync::OwnedSemaphorePermit,
    (limits, account): (&Cooldowns, Fingerprint),
) -> Result<Outcome> {
    let response = client
        .send(request)
        .await
        .context("Search API unavailable")?;
    let status = response.status.as_u16();
    let retry = crate::gateway::rate_limit::retry_after(&response.headers);
    if status == 429 {
        // Publish before releasing the permit to the next queued request.
        limits.pause(account, retry);
    }
    if matches!(format, Format::Kimi) && matches!(status, 400 | 403) {
        refusal::check(response).await?;
        return Ok(Outcome::Failed(status));
    }
    let refused = move |status| {
        Outcome::Refused(
            status,
            if retry.is_zero() && matches!(format, Format::Service(_)) {
                Duration::from_secs(if status == 429 { 60 } else { 600 })
            } else {
                retry.min(Duration::from_secs(86400))
            },
        )
    };
    if matches!(status, 401 | 402 | 403 | 429 | 432 | 433) {
        return Ok(refused(status));
    }
    if !response.status.is_success() {
        return Ok(Outcome::Failed(status));
    }
    validate_headers(&response.headers)?;
    let bytes = response
        .into_wire()
        .body
        .read(MAX_REPLY)
        .await
        .map_err(|_| anyhow::anyhow!("Search reply incomplete or exceeds 2 MiB"))?;
    tokio::task::spawn_blocking(move || -> Result<Outcome> {
        let _permit = permit;
        let value = search_reply(&bytes).context("Invalid search API reply")?;
        let pages = match format {
            Format::Service(service) => {
                if let Some(status) = reply::refusal(service, &value)? {
                    return Ok(refused(status));
                }
                reply::pages(service, &query, &value)?
            }
            Format::Kimi => {
                ensure!(!refusal::limited(&value), refusal::ProviderLimit(status));
                reply::kimi(&query, &value)?
            }
        };
        validate_pages(&pages, &keys)?;
        Ok(Outcome::Pages(status, pages))
    })
    .await
    .context("Search processing interrupted")?
}

async fn timed(
    attempt: Exchange<'_>,
    request: impl Future<Output = Result<Outcome>>,
) -> Result<Outcome> {
    let outcome = tokio::time::timeout(Duration::from_secs(30), request).await;
    let (status, found) = match &outcome {
        Ok(Ok(Outcome::Pages(status, pages))) => (*status, !pages.is_empty()),
        Ok(Ok(Outcome::Failed(status) | Outcome::Refused(status, _))) => (*status, false),
        Ok(Err(error)) => (
            error
                .downcast_ref::<refusal::ProviderLimit>()
                .filter(|e| e.0 >= 400)
                .map_or(502, |e| e.0),
            false,
        ),
        Err(_) => (504, false),
    };
    attempt.finish(status, found);
    outcome.context("Search API timed out")?
}

async fn ask(
    gw: &Gateway,
    caller: &Caller<'_>,
    service: Service,
    query: &Arc<Query>,
    run: &WebRun<'_>,
    fallback: bool,
) -> Result<Vec<Source>> {
    let keys = Arc::new(service.keys().context("Search API unavailable")?);
    let endpoint = if service == Service::Searxng {
        searxng_url()
    } else {
        None
    };
    let pool = &gw.mcp.searches;
    let policy = caller.tool_policy.context("Missing search policy")?;
    let super::Purpose::Services(services) = policy.purpose else {
        anyhow::bail!("Missing search API settings")
    };
    let options = services
        .get(service.wire_value())
        .copied()
        .unwrap_or_default();
    ensure!(!options.disabled, "Search API disabled");
    let mut last = None;
    for (i, hash) in pool.order(service, &keys, options.pick, Instant::now()) {
        let Some(permit) = pool
            .api_permit(&hash, policy.current(gw, &caller.access))
            .await?
        else {
            continue;
        };
        let key = &keys[i];
        let request = service
            .request(query, key, endpoint.clone())
            .context("Cannot prepare search API request")?;
        let attempt = run.exchange(service.wire_value(), key, fallback || last.is_some());
        let outcome = timed(
            attempt,
            exchange(
                &gw.client,
                request,
                Format::Service(service),
                query.clone(),
                keys.clone(),
                permit,
                (&pool.api_limits, hash),
            ),
        )
        .await?;
        match outcome {
            Outcome::Failed(status) => anyhow::bail!("Search API failed (HTTP {status})"),
            Outcome::Pages(_, pages) => {
                pool.update(service, hash, None);
                return Ok(pages);
            }
            Outcome::Refused(status, delay) => {
                if keys.len() > 1 {
                    pool.update(service, hash, Some(Instant::now() + delay));
                }
                last = Some(status);
            }
        }
    }
    let status = last.context("Search API credentials are cooling down after HTTP 429")?;
    anyhow::bail!("Search API failed (HTTP {status})")
}

fn merge(lists: Vec<Vec<Source>>, count: usize) -> Findings {
    let limit = if lists.len() > 1 {
        (2 * count).min(20)
    } else {
        count
    };
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut out = Findings::default();
    out.searched = true;
    for _ in 0..count {
        for pages in &mut lists {
            if let Some(source) = pages.next() {
                out.add(source, limit);
                if out.pages.len() == limit {
                    return out;
                }
            }
        }
    }
    out
}

impl Search {
    pub(super) fn target(&self) -> Option<Target> {
        match self {
            Self::Services(_) => None,
            Self::Plan(plan) => Some(plan.target),
        }
    }

    pub(super) async fn search(
        self,
        gw: &Gateway,
        caller: &Caller<'_>,
        mut query: Arc<Query>,
        admission: &Admission,
        run: &WebRun<'_>,
    ) -> Result<Answer> {
        let mut restore = Replacements::default();
        if caller.access.masks(gw) {
            let mut value = json!({"query":query.text});
            let mask = if gw.config.restore_redactions {
                RequestMask::scoped(
                    gw.token.value.as_bytes(),
                    caller.agent.as_deref(),
                    caller.affinity(),
                )
            } else {
                RequestMask::default()
            };
            let (changed, replacements) = mask.apply(&mut value)?;
            restore = replacements;
            if changed {
                Arc::make_mut(&mut query).text = value["query"]
                    .as_str()
                    .context("Invalid search text")?
                    .to_owned();
            }
        }
        let stages = match self {
            Self::Services(stages) => stages,
            Self::Plan(plan) => {
                let pages = plan.ask(gw, caller, admission, query.clone(), run).await?;
                let answer = merge(vec![pages], query.count).answer(&query)?;
                return Ok(Answer {
                    text: restore.tool_text(answer.text)?,
                    ..answer
                });
            }
        };
        let mut failure = None;
        let mut searched = false;
        for stage in stages {
            // Preserve configured order even if a later service replies first.
            let fallback = run.submitted();
            let mut calls = stream::iter(stage)
                .map(|service| ask(gw, caller, service, &query, run, fallback))
                .buffered(3);
            let mut lists = Vec::new();
            while let Some(reply) = calls.next().await {
                match reply {
                    Ok(pages) => {
                        searched = true;
                        lists.push(pages);
                    }
                    Err(e) if super::revoked(&e) => return Err(e),
                    Err(e) => failure = Some(e),
                }
            }
            if lists.iter().any(|list| !list.is_empty()) {
                let answer = merge(lists, query.count).answer(&query)?;
                return Ok(Answer {
                    text: restore.tool_text(answer.text)?,
                    ..answer
                });
            }
        }
        if searched {
            Ok(Answer::plain("No matching sources found."))
        } else {
            Err(failure.unwrap_or_else(|| anyhow::anyhow!("Search API unavailable")))
        }
    }
}
