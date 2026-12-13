//! Opt-in OTLP/HTTP export. The queue only accepts structured dispatch metadata.
use super::{Api, Attempt};
use crate::{
    upstream::ForwardClient,
    usage::{BodyError, Tokens},
};
use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use courierust::courierust_http::{HeaderMap, HeaderName, HeaderValue};

use nextjson::{Value, json};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    env,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{Mutex, mpsc},
    task::JoinHandle,
    time::{sleep, timeout},
};
use url::Url;

mod payload;

const BATCH: usize = 32;
const DEADLINE: Duration = Duration::from_secs(3);

pub(crate) fn endpoint(base: &str) -> Result<Url> {
    let mut url = Url::parse(base).context("invalid OTLP endpoint")?;
    ensure!(
        base.len() <= 2048
            && matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "expected OTLP HTTP(S) base URL without credentials, query or fragment"
    );
    url.path_segments_mut()
        .expect("HTTP URL")
        .pop_if_empty()
        .push("v1")
        .push("");
    Ok(url)
}

fn pairs(raw: &str) -> Result<BTreeMap<String, String>> {
    let mut entries = BTreeMap::new();
    if raw.is_empty() {
        return Ok(entries);
    }
    ensure!(raw.len() <= 16384, "OTLP parameters exceed 16 KiB");
    let decode = |s: &str| -> Result<String> {
        let bytes = s.trim().as_bytes();
        for (i, b) in bytes.iter().enumerate() {
            if *b == b'%' {
                ensure!(
                    bytes
                        .get(i + 1..i + 3)
                        .is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit)),
                    "invalid OTLP escape"
                );
            }
        }
        Ok(percent_encoding::percent_decode(bytes)
            .decode_utf8()?
            .into_owned())
    };
    for item in raw.split(',') {
        let (k, v) = item.split_once('=').context("expected OTLP name=value")?;
        let key = decode(k)?;
        ensure!(!key.is_empty(), "missing OTLP parameter name");
        entries.insert(key, decode(v)?);
    }
    Ok(entries)
}

fn flag(name: &str, default: bool) -> Result<bool> {
    match env::var(name) {
        Err(env::VarError::NotPresent) => Ok(default),
        Ok(s) if s.eq_ignore_ascii_case("true") => Ok(true),
        Ok(s) if s.eq_ignore_ascii_case("false") => Ok(false),
        _ => anyhow::bail!("expected true or false for {name}"),
    }
}

struct Collector {
    base: Url,
    headers: HeaderMap,
    metrics: bool,
    resource: Value,
    client: ForwardClient,
}

impl std::fmt::Debug for Collector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Collector")
            .field("metrics", &self.metrics)
            .finish_non_exhaustive()
    }
}

impl Collector {
    fn new(
        base: &str,
        headers: &str,
        metrics: bool,
        mut attributes: BTreeMap<String, String>,
    ) -> Result<Self> {
        let base = endpoint(base)?;
        let mut custom = HeaderMap::new();
        for (k, v) in pairs(headers)? {
            let name = HeaderName::from_bytes(k.as_bytes()).context("invalid OTLP header name")?;
            ensure!(
                !matches!(
                    name.as_str(),
                    "connection"
                        | "transfer-encoding"
                        | "host"
                        | "content-length"
                        | "content-type"
                        | "content-encoding"
                        | "upgrade"
                        | "trailer"
                        | "proxy-authorization"
                        | "expect"
                ),
                "reserved OTLP header"
            );
            let value =
                HeaderValue::from_bytes(v.as_bytes()).context("invalid OTLP header value")?;

            custom.insert(name, value);
        }
        attributes
            .entry("service.name".into())
            .or_insert_with(|| "crabforge".into());
        attributes
            .entry("service.version".into())
            .or_insert_with(|| crate::VERSION.into());
        let resource = json!({"attributes":attributes.into_iter().map(|(key,value)|json!({"key":key,"value":{"stringValue":value}})).collect::<Vec<_>>()});
        Ok(Self {
            base,
            headers: custom,
            metrics,
            resource,
            client: ForwardClient::directory(DEADLINE),
        })
    }

    async fn post(&self, signal: &str, bytes: Bytes) -> Result<Delivery> {
        let url = self.base.join(signal)?;
        let mut req = crate::exchange::Submission::post(url.as_str())
            .header("content-type", "application/json")
            .header("content-length", bytes.len().to_string())
            .segments(vec![bytes])?;
        req.request.headers.extend(self.headers.clone().into_vec());
        let response = self.client.send(req).await?;
        if matches!(response.status.as_u16(), 429 | 502 | 503 | 504) {
            return Ok(Delivery::Retry(super::rate_limit::retry_after(
                &response.headers,
            )));
        }
        if !response.status.is_success() {
            return Ok(Delivery::Rejected);
        }
        let body = response
            .into_wire()
            .body
            .read(64 * 1024)
            .await
            .map_err(|_| anyhow::anyhow!("invalid collector response"))?;
        if !body.is_empty() {
            let Ok(result) = nextjson::from_slice::<Value>(&body) else {
                return Ok(Delivery::Rejected);
            };
            if let Some(partial) = result.get("partialSuccess") {
                for key in ["rejectedSpans", "rejectedDataPoints"] {
                    if let Some(n) = partial.get(key)
                        && n.as_str() != Some("0")
                        && n.as_u64() != Some(0)
                    {
                        return Ok(Delivery::Rejected);
                    }
                }
            }
        }
        Ok(Delivery::Sent)
    }

    async fn send(&self, signal: &str, payload: Value) -> bool {
        let Ok(data) = nextjson::to_vec(&payload) else {
            return false;
        };
        let data = Bytes::from(data);
        for attempt in 0..3 {
            let wait = match timeout(DEADLINE, self.post(signal, data.clone())).await {
                Ok(Ok(Delivery::Sent)) => return true,
                Ok(Ok(Delivery::Rejected)) => break,
                Ok(Ok(Delivery::Retry(delay))) => delay,
                _ => Duration::ZERO,
            };
            if attempt < 2 {
                sleep(
                    wait.max(Duration::from_secs(1 << attempt))
                        .min(Duration::from_secs(60)),
                )
                .await;
            }
        }
        false
    }

    async fn run(self, mut input: mpsc::Receiver<Message>, failures: Arc<AtomicU64>) {
        let mut batch = Vec::with_capacity(BATCH);
        let mut ticks = tokio::time::interval(Duration::from_secs(5));
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        ticks.tick().await;
        let mut since = now();
        loop {
            let stop = tokio::select! {
                item=input.recv()=>match item {
                    Some(Message::Record(row))=>{batch.push(*row); if batch.len()<BATCH{continue;} false},
                    Some(Message::Stop)|None=>true,
                },
                _=ticks.tick()=>false,
            };
            if !batch.is_empty() {
                let end = now().max(since + 1);
                let traces = self.send("traces", payload::traces(&batch, &self.resource));
                let metrics = async {
                    !self.metrics
                        || self
                            .send(
                                "metrics",
                                payload::metrics(&batch, &self.resource, since, end),
                            )
                            .await
                };
                let (ok, measured) = tokio::join!(traces, metrics);
                if (!ok || !measured)
                    && failures.fetch_add(batch.len() as u64, Ordering::Relaxed) == 0
                {
                    eprintln!("OTLP batch failed or partially rejected");
                }
                batch.clear();
                since = end;
            }
            if stop {
                break;
            }
        }
    }
}

enum Delivery {
    Sent,
    Rejected,
    Retry(Duration),
}
enum Message {
    Record(Box<Record>),
    Stop,
}

pub(crate) struct Exporter {
    sender: mpsc::Sender<Message>,
    worker: Mutex<JoinHandle<()>>,
    failures: Arc<AtomicU64>,
}

impl Exporter {
    #[cfg(test)]
    pub(super) fn loopback(addr: std::net::SocketAddr) -> Result<Arc<Self>> {
        assert!(addr.ip().is_loopback());
        Ok(Self::spawn(Collector::new(
            &format!("http://{addr}"),
            "",
            false,
            BTreeMap::new(),
        )?))
    }

    pub(crate) fn start(cfg: &crate::config::Config) -> Result<Option<Arc<Self>>> {
        if !flag("CRABFORGE_OTEL_ENABLED", cfg.otel_enabled)? {
            return Ok(None);
        }
        let metrics = flag("CRABFORGE_OTEL_METRICS", cfg.otel_metrics)?;
        let mut attrs = pairs(&env::var("OTEL_RESOURCE_ATTRIBUTES").unwrap_or_default())
            .unwrap_or_else(|_| {
                eprintln!("ignoring invalid OTEL_RESOURCE_ATTRIBUTES");
                BTreeMap::new()
            });
        if let Ok(name) = env::var("OTEL_SERVICE_NAME")
            && !name.trim().is_empty()
        {
            attrs.insert("service.name".into(), name);
        }
        let base = env::var("CRABFORGE_OTEL_ENDPOINT").ok();
        let headers =
            zeroize::Zeroizing::new(env::var("CRABFORGE_OTEL_HEADERS").unwrap_or_default());
        ensure!(
            headers.is_empty() || base.is_some(),
            "set CRABFORGE_OTEL_ENDPOINT with CRABFORGE_OTEL_HEADERS"
        );
        let collector = Collector::new(
            base.as_deref().unwrap_or(&cfg.otel_endpoint),
            &headers,
            metrics,
            attrs,
        )?;
        Ok(Some(Self::spawn(collector)))
    }

    fn spawn(collector: Collector) -> Arc<Self> {
        let (sender, rx) = mpsc::channel(128);
        let failures = Arc::new(AtomicU64::new(0));
        let worker = Mutex::new(tokio::spawn(collector.run(rx, failures.clone())));
        Arc::new(Self {
            sender,
            worker,
            failures,
        })
    }

    pub(crate) async fn stop(&self) {
        let mut worker = self.worker.lock().await;
        if timeout(DEADLINE, async {
            let _ = self.sender.send(Message::Stop).await;
            let _ = (&mut *worker).await;
        })
        .await
        .is_err()
        {
            worker.abort();
        }
    }

    pub(crate) fn failures(&self) -> u64 {
        self.failures.load(Ordering::Relaxed)
    }
}

impl Drop for Exporter {
    fn drop(&mut self) {
        self.worker.get_mut().abort()
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}

fn parent(headers: &HeaderMap) -> Option<(&str, &str)> {
    let mut values = headers.get_all("traceparent");
    let raw = values.next()?.to_str().ok()?;
    if values.next().is_some() {
        return None;
    }
    let mut parts = raw.split('-');
    let (version, trace, span, flags) =
        (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let valid = |s: &str, n| {
        s.len() == n
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    (version == "00"
        && parts.next().is_none()
        && valid(trace, 32)
        && valid(span, 16)
        && valid(flags, 2)
        && !trace.bytes().all(|b| b == b'0')
        && !span.bytes().all(|b| b == b'0'))
    .then_some((trace, span))
}

pub(super) struct Trace {
    trace_id: String,
    parent: Option<String>,
    span: String,
    operation: &'static str,
    start: u64,
}

impl Trace {
    pub(super) fn new(headers: &HeaderMap, api: Api<'_>) -> Option<Arc<Self>> {
        let mut random = [0; 24];
        getrandom::fill(&mut random).ok()?;
        let remote = parent(headers);
        let operation = api.operation();
        Some(Arc::new(Self {
            trace_id: remote.map_or_else(|| hex::encode(&random[..16]), |(id, _)| id.to_owned()),
            parent: remote.map(|(_, s)| s.to_owned()),
            span: hex::encode(&random[16..]),
            operation,
            start: now(),
        }))
    }
}

pub(super) struct Span {
    exporter: Arc<Exporter>,
    trace: Arc<Trace>,
    start: u64,
    record: OnceLock<Record>,
    pub tokens: OnceLock<Tokens>,
    pub handed_on: AtomicBool,
}

struct Record {
    trace: Arc<Trace>,
    span: String,
    start: u64,
    end: u64,
    agent: &'static str,
    gateway_key: Option<String>,
    provider: String,
    model: String,
    asked: String,
    queued_ms: u64,
    request: u64,
    status: u16,
    error: Option<BodyError>,
    tokens: Option<Tokens>,
    last: bool,
}

impl Span {
    pub(super) fn new(exporter: &Arc<Exporter>, trace: &Arc<Trace>, queued_ms: u64) -> Self {
        Self {
            exporter: exporter.clone(),
            trace: trace.clone(),
            // Include admission in the attempt span. Subsequent exchanges
            // already run inside the span and only add to its wait attribute.
            start: now()
                .saturating_sub(queued_ms.saturating_mul(1_000_000))
                .max(trace.start),
            record: OnceLock::new(),
            tokens: OnceLock::new(),
            handed_on: false.into(),
        }
    }
    pub(super) fn record(&self, a: &Attempt) {
        let mut random = [0; 8];
        if getrandom::fill(&mut random).is_err() {
            self.exporter.failures.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let _ = self.record.set(Record {
            trace: self.trace.clone(),
            span: hex::encode(random),
            start: self.start,
            end: 0,
            agent: match a.agent.as_ref() {
                Some(Cow::Borrowed(name)) => name,
                _ => "unknown",
            },
            provider: a.provider.clone(),
            gateway_key: a.gateway_key.clone(),
            model: a.upstream_model.clone(),
            asked: a.model.clone(),
            queued_ms: a.queued_ms,
            request: a.request_id,
            status: a.status,
            error: None,
            tokens: None,
            last: false,
        });
    }
    pub(super) fn finish(mut self, error: Option<BodyError>, continuation_wait: u64) {
        if let Some(mut row) = self.record.take() {
            row.queued_ms = row.queued_ms.saturating_add(continuation_wait);
            row.end = now().max(row.start + 1);
            row.last = !*self.handed_on.get_mut();
            row.tokens = self.tokens.take();
            row.error = error;
            if self
                .exporter
                .sender
                .try_send(Message::Record(Box::new(row)))
                .is_err()
                && self.exporter.failures.fetch_add(1, Ordering::Relaxed) == 0
            {
                eprintln!("OTLP queue full or disconnected");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn otlp_endpoint_and_header_validation() -> Result<()> {
        for base in [
            "file:///tmp",
            "http://user:password@example.com/",
            "https://example.com?token=x",
            "http://example.com#x",
        ] {
            assert!(endpoint(base).is_err());
        }
        let base = "https://collector.example/otel";
        assert_eq!(
            endpoint(base)?.join("traces")?.as_str(),
            "https://collector.example/otel/v1/traces"
        );
        for invalid in [
            "host=x",
            "Content-Length=1",
            "bad",
            "auth=%0A",
            "auth=%0Z",
            "auth=%FF",
            "a=b,",
        ] {
            assert!(Collector::new(base, invalid, false, BTreeMap::new()).is_err());
        }
        let c = Collector::new(
            base,
            "Authorization=Bearer%20x%2Cy+z",
            false,
            BTreeMap::new(),
        )?;
        assert_eq!(
            c.headers.get("authorization").unwrap().to_str().unwrap(),
            "Bearer x,y+z"
        );
        assert!(!format!("{c:?}").contains("Bearer x,y+z"));
        assert_eq!(pairs("a=x,%61=y%3Db")?["a"], "y=b");
        Ok(())
    }
}
