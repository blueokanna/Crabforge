//! Observe reported usage without changing the upstream body or requesting extra events.
use super::outcome::Reported;
use crate::{json::unsigned, translate::sse};
use axum_core::{body::Body, response::Response};
use bytes::BytesMut;
use futures_util::StreamExt;
use http::header;
use nextjson::{NsonDeserialize, NsonSerialize, Value};
use std::sync::Arc;
use tokio::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
pub struct Prices {
    pub input: f64,
    pub output: f64,
    pub cache_read: Option<f64>,
    pub cache_write: Option<f64>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub cache_write_1h: Option<f64>,
}

impl Prices {
    pub(crate) fn free(self) -> bool {
        self.input == 0.0
            && self.output == 0.0
            && self.cache_read.unwrap_or_default() == 0.0
            && self.cache_write.unwrap_or_default() == 0.0
            && self.cache_write_1h.unwrap_or_default() == 0.0
    }

    pub(crate) fn valid(self) -> bool {
        [
            Some(self.input),
            Some(self.output),
            self.cache_read,
            self.cache_write,
            self.cache_write_1h,
        ]
        .into_iter()
        .flatten()
        .all(|n| (0.0..=1e9).contains(&n))
    }

    pub(crate) fn scaled(self, factor: f64) -> Self {
        Self {
            input: self.input * factor,
            output: self.output * factor,
            cache_read: self.cache_read.map(|n| n * factor),
            cache_write: self.cache_write.map(|n| n * factor),
            cache_write_1h: self.cache_write_1h.map(|n| n * factor),
        }
    }

    fn estimate(self, tokens: &Tokens) -> Option<f64> {
        let plain = tokens
            .input?
            .checked_sub(tokens.cache_read)?
            .checked_sub(tokens.cache_write)?;
        let short = tokens.cache_write.checked_sub(tokens.cache_write_1h)?;
        let write = self.cache_write.unwrap_or(self.input);
        Some(
            (plain as f64 * self.input
                + tokens.output? as f64 * self.output
                + tokens.cache_read as f64 * self.cache_read.unwrap_or(self.input)
                + short as f64 * write
                + tokens.cache_write_1h as f64 * self.cache_write_1h.unwrap_or(write))
                / 1_000_000.0,
        )
    }
}

/// Input includes cache operations. Output includes reasoning when reported by the API.
#[derive(Clone, Copy, Default, Debug, PartialEq, NsonSerialize, NsonDeserialize)]
pub struct Tokens {
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cache_read: u64,
    pub cache_write: u64,
    /// Included in cache_write, never added to input a second time.
    #[njson(default)]
    pub cache_write_1h: u64,
    pub reasoning: u64,
    pub estimated_usd: Option<f64>,
}

impl Tokens {
    pub(super) fn reprice(
        &mut self,
        cfg: &crate::config::Config,
        provider: &crate::config::Provider,
        time: crate::config::BillingTime,
        asked: &str,
        served: Option<&str>,
        swapped: bool,
    ) {
        let mut quote = cfg.quote(provider, asked, time);
        if quote.as_ref().is_none_or(|q| swapped && !q.manual())
            && let Some(name) = served
            && let Some(actual) = cfg.quote(provider, name, time)
        {
            quote = Some(actual);
        }
        self.estimated_usd = quote.and_then(|q| q.for_input(self.input?).estimate(self));
    }

    fn read_value(&mut self, body: &Value) {
        let Some(usage) = body
            .get("usage")
            .or_else(|| body.pointer("/message/usage"))
            .or_else(|| body.pointer("/response/usage"))
            .or_else(|| body.get("usageMetadata"))
        else {
            return;
        };
        let number = |path: &str| usage.pointer(path).and_then(unsigned);
        if let Some(input) = number("/promptTokenCount") {
            self.input = Some(input);
            self.cache_read = number("/cachedContentTokenCount").unwrap_or_default();
            self.reasoning = number("/thoughtsTokenCount").unwrap_or_default();
            if let Some(output) = number("/candidatesTokenCount") {
                self.output = output.checked_add(self.reasoning);
            }
            return;
        }
        if let Some(input) = number("/prompt_tokens").or_else(|| number("/input_tokens")) {
            // Anthropic reports cache reads and writes outside input_tokens.
            let read = number("/cache_read_input_tokens").unwrap_or_default();
            let long = number("/cache_creation/ephemeral_1h_input_tokens");
            let short = number("/cache_creation/ephemeral_5m_input_tokens");
            let writes = number("/cache_creation_input_tokens");
            // Some message_delta events repeat the total without the duration split.
            if long.is_some() || short.is_some() || writes != Some(self.cache_write) {
                self.cache_write_1h = long.unwrap_or_default();
            }
            self.cache_write = writes.unwrap_or_else(|| {
                self.cache_write_1h
                    .saturating_add(short.unwrap_or_default())
            });
            self.cache_read = number("/prompt_tokens_details/cached_tokens")
                .or_else(|| number("/input_tokens_details/cached_tokens"))
                .or_else(|| number("/prompt_cache_hit_tokens"))
                .unwrap_or(read);
            self.input = input
                .checked_add(read)
                .and_then(|n| n.checked_add(self.cache_write));
        }
        if let Some(output) = number("/completion_tokens").or_else(|| number("/output_tokens")) {
            self.output = Some(output);
        }
        if let Some(n) = number("/completion_tokens_details/reasoning_tokens")
            .or_else(|| number("/output_tokens_details/reasoning_tokens"))
        {
            self.reasoning = n;
        }
    }
}

string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum BodyError {
        Cancelled => "cancelled",
        Failed => "failed",
        Incomplete => "incomplete",
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ServedModel {
    pub id: String,
    pub swapped: bool,
}

// Resolve the first model identity against the dispatch snapshot. Keep the
// numeric price after releasing that snapshot, even for a long stream.
#[cfg_attr(test, derive(Default))]
pub(crate) struct Rates {
    pub(crate) ambiguous_tier: bool,
    price: Option<Prices>,
    tiers: Vec<crate::config::PriceTier>,
    time: crate::config::BillingTime,
    manual: bool,
    lookup: Option<(Arc<crate::config::Config>, usize, usize)>,
    reported: Reported,
}

impl Rates {
    pub(crate) fn new(
        config: &Arc<crate::config::Config>,
        index: usize,
        model: usize,
        time: crate::config::BillingTime,
    ) -> Self {
        let provider = &config.providers[index];
        let mut rates = Self {
            ambiguous_tier: false,
            time,
            lookup: Some((config.clone(), index, model)),
            price: None,
            tiers: Vec::new(),
            manual: false,
            reported: Reported::default(),
        };
        if let Some(quote) = config.quote(provider, &provider.models[model], time) {
            rates.set(quote);
        }
        rates
    }

    fn set(&mut self, quote: crate::config::Quote<'_>) {
        self.manual = quote.manual();
        self.price = Some(quote.prices);
        self.tiers = quote
            .tiers
            .iter()
            .map(|t| crate::config::PriceTier {
                above: t.above,
                prices: quote.adjust(t.prices),
            })
            .collect();
    }

    fn estimate(&self, counts: &Tokens) -> Option<f64> {
        let input = counts.input?;
        self.tiers
            .iter()
            .rev()
            .find(|tier| input > tier.above)
            .map_or(self.price?, |tier| tier.prices)
            .estimate(counts)
    }

    fn reported(&mut self, body: &Value) {
        // The model is often known on the first event. The tier and stop
        // reason can arrive independently on any later event.
        self.reported.read(body, self.ambiguous_tier);
        if self.lookup.is_none() {
            return;
        }
        let Some(name) = body
            .get("model")
            .or_else(|| body.pointer("/response/model"))
            .or_else(|| body.pointer("/message/model"))
            .or_else(|| body.get("modelVersion"))
            .and_then(Value::as_str)
            .filter(|s| crate::config::valid_model_id(s))
        else {
            return;
        };
        if let Some((config, index, model)) = self.lookup.take() {
            let provider = &config.providers[index];
            let asked = &provider.models[model];
            let swapped = !config.same_response_model(provider, asked, name);
            let quote = config.quote(provider, name, self.time);
            // A provider controls the reply body. Never copy an arbitrary
            // unrecognized string into the local ledger as a model ID.
            if (swapped || name.contains('/') && name != asked)
                && quote.as_ref().is_none_or(|q| q.source == "provider")
                && !provider.catalog_specs.contains_key(name)
                && !provider.models.iter().any(|m| m == name)
            {
                return;
            }
            if (self.price.is_none() || (swapped && !self.manual))
                && let Some(quote) = quote
            {
                self.set(quote);
            }
            self.reported.model = Some(ServedModel {
                id: name.into(),
                swapped,
            });
        }
    }
}

fn body_error(body: &Value) -> Option<BodyError> {
    if body.get("error").is_some_and(|e| !e.is_null())
        || body
            .pointer("/response/error")
            .is_some_and(|e| !e.is_null())
    {
        return Some(BodyError::Failed);
    }
    match body
        .get("status")
        .or_else(|| body.pointer("/response/status"))
        .and_then(Value::as_str)
    {
        Some("failed" | "cancelled") => Some(BodyError::Failed),
        Some("incomplete") => Some(BodyError::Incomplete),
        _ => None,
    }
}

// An HTTP 200 only acknowledges the response head. Keep partial usage even if
// the provider reports an error later, or the consumer stops reading.
struct Report<F: FnOnce(Option<Tokens>, Option<BodyError>, Reported, Option<Timing>)> {
    counts: Tokens,
    prices: Rates,
    publish: Option<F>,
    cache: Option<Arc<crate::subscription_plugins::CacheActivity>>,
    error: Option<BodyError>,
    timing: Option<Timing>,
}

impl<F: FnOnce(Option<Tokens>, Option<BodyError>, Reported, Option<Timing>)> Report<F> {
    fn finish(&mut self) {
        let Some(publish) = self.publish.take() else {
            return;
        };
        let measured = self.counts.input.is_some() || self.counts.output.is_some();
        self.counts.estimated_usd = self.prices.estimate(&self.counts);
        if let Some(cache) = &self.cache {
            cache.record(self.error.is_none().then_some(self.counts));
        }
        self.prices.lookup = None;
        publish(
            measured.then_some(self.counts),
            self.error,
            std::mem::take(&mut self.prices.reported),
            self.timing,
        );
    }
}

impl<F: FnOnce(Option<Tokens>, Option<BodyError>, Reported, Option<Timing>)> Drop for Report<F> {
    fn drop(&mut self) {
        self.finish();
    }
}

fn generated(event: &Value) -> bool {
    [
        "/choices/0/delta/content",
        "/choices/0/delta/reasoning_content",
        "/choices/0/delta/tool_calls/0/function/arguments",
        "/delta/text",
        "/delta/thinking",
        "/delta/partial_json",
        "/delta",
        "/candidates/0/content/parts/0/text",
    ]
    .iter()
    .any(|key| {
        event
            .pointer(key)
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
    })
}

#[derive(Clone, Copy)]
pub(crate) struct Timing {
    pub first: std::time::Duration,
    pub generation: std::time::Duration,
}

impl Timing {
    pub fn rate(self, output: u64) -> Option<f64> {
        (output >= 2 && self.generation.as_millis() >= 1)
            .then(|| (output - 1) as f64 / self.generation.as_secs_f64())
    }
}

#[derive(Default)]
struct Events {
    first: Option<Instant>,
    finished_choice: bool,
}

impl Events {
    fn timing(&self, start: Instant) -> Option<Timing> {
        self.first.map(|first| Timing {
            first: first - start,
            generation: first.elapsed(),
        })
    }

    fn read(
        &mut self,
        name: &str,
        data: &str,
        counts: &mut Tokens,
        prices: &mut Rates,
    ) -> Option<Result<(), BodyError>> {
        if data.trim() == "[DONE]"
            && !matches!(name, "error" | "response.failed" | "response.incomplete")
        {
            return Some(Ok(()));
        }
        if !matches!(
            name,
            "error"
                | "response.failed"
                | "response.incomplete"
                | "message_stop"
                | "response.completed"
        ) && self.first.is_some()
            && !(prices.lookup.is_some() && data.contains("\"model"))
            && ![
                "\"usage",
                "\\u",
                "\"error\"",
                "\"response.failed\"",
                "\"response.incomplete\"",
                "\"response.completed\"",
                "\"message_stop\"",
                "\"finish_reason\"",
                "\"service_tier\"",
                "\"stop_reason\"",
                "\"finishReason\"",
                "\"blockReason\"",
            ]
            .iter()
            .any(|k| data.contains(k))
        {
            return None;
        }
        let parsed = nextjson::from_str::<Value>(data).ok();
        let event = parsed.as_ref().unwrap_or(&Value::Null);
        prices.reported(event);
        counts.read_value(event);
        let kind = event.get("type").and_then(Value::as_str).unwrap_or(name);
        if matches!(name, "error" | "response.failed")
            || matches!(kind, "error" | "response.failed")
        {
            return Some(Err(BodyError::Failed));
        }
        if let Some(error) = body_error(event) {
            return Some(Err(error));
        }
        if name == "response.incomplete" || kind == "response.incomplete" {
            return Some(Err(BodyError::Incomplete));
        }
        if parsed.is_none() && matches!(name, "response.completed" | "message_stop") {
            return Some(Err(BodyError::Incomplete));
        }
        if self.first.is_none() && generated(event) {
            self.first = Some(Instant::now());
        }
        // Chat may send the usage chunk after finish_reason. Wait for [DONE]
        // or a clean EOF, so those counts are included in the measurement.
        self.finished_choice |= event
            .pointer("/choices/0/finish_reason")
            .is_some_and(|v| !v.is_null());
        let gemini = event
            .pointer("/candidates/0/finishReason")
            .is_some_and(|v| !v.is_null());
        self.finished_choice |= gemini;
        (matches!(kind, "message_stop" | "response.completed")
            || (gemini && counts.output.is_some())
            || event.pointer("/promptFeedback/blockReason").is_some())
        .then_some(Ok(()))
    }
}

pub(crate) fn observe(
    response: Response,
    prices: Rates,
    start: Instant,
    first_content: impl FnOnce(std::time::Duration) + Send + 'static,
    publish: impl FnOnce(Option<Tokens>, Option<BodyError>, Reported, Option<Timing>) + Send + 'static,
) -> Response {
    if !response.status().is_success() || response.status() == http::StatusCode::NO_CONTENT {
        return response;
    }
    let encoded = response
        .headers()
        .get(header::CONTENT_ENCODING)
        .is_some_and(|v| !v.as_bytes().eq_ignore_ascii_case(b"identity"));
    let streaming = !encoded && sse::is_event_stream(response.headers());
    let expect_json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(';').next())
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("application/json"));
    let (mut parts, body) = response.into_parts();
    let mut report = Report {
        counts: Tokens::default(),
        prices,
        publish: Some(publish),
        cache: parts.extensions.remove(),
        error: Some(BodyError::Cancelled),
        timing: None,
    };
    let output = async_stream::stream! {
        let mut chunks = body.into_data_stream();
        let mut parser = sse::Parser::default();
        let mut json = BytesMut::new();
        let mut reading = !encoded;
        let mut events = Events::default();
        let mut first_content = Some(first_content);
        while let Some(chunk) = chunks.next().await {
            if chunk.is_err() {
                report.error=Some(BodyError::Failed);
                report.finish();
                reading=false;
            }
            if let Ok(bytes) = &chunk && reading {
                if streaming {
                    for &byte in bytes {
                        match parser.push(byte) {
                            Ok(Some((name, data))) => {
                                let result = events.read(&name,&data,&mut report.counts, &mut report.prices);
                                if let Some(first) = events.first && let Some(callback) = first_content.take() {
                                    callback(first - start);
                                }
                                if let Some(result) = result {
                                    report.error=result.err();
                                    if report.error.is_none() {
                                        report.timing = events.timing(start);
                                    }
                                    report.finish();
                                    reading=false;
                                    break;
                                }
                            }
                            Ok(_) => (),
                            Err(_) => {
                                report.error=Some(BodyError::Incomplete);
                                report.finish();
                                reading = false;
                                break;
                            }
                        }
                    }
                } else if json.len().saturating_add(bytes.len()) <= 512 * 1024 {
                    json.extend_from_slice(bytes);
                } else {
                    json = BytesMut::new();
                    reading = false;
                }
            }
            yield chunk;
        }
        report.error = if !reading { None } else if streaming {
            if events.finished_choice && parser.finish().is_ok() {
                report.timing = events.timing(start);
                None
            } else {
                Some(BodyError::Incomplete)
            }
        } else {
            match nextjson::from_slice::<Value>(&json) {
                Ok(body)=>{
                    report.prices.reported(&body);
                    report.counts.read_value(&body);
                    body_error(&body)
                }
                Err(_)=>expect_json.then_some(BodyError::Incomplete),
            }
        };
        drop(report);
    };
    Response::from_parts(parts, Body::from_stream(output))
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    #[tokio::test]
    async fn reported_models_distinguish_aliases_from_swaps_and_keep_manual_rates()
    -> anyhow::Result<()> {
        use nextjson::json;
        let settings = json!({"providers":[{"id":"relay","models":["chat","free","alias","other","unknown"],
            "endpoints":{"chat":"http://127.0.0.1:1/v1"},"catalog_specs":{
                "chat":{"prices":{"input":1,"output":2}},"alias":{"prices":{"input":3,"output":5}},
                "other":{"prices":{"input":7,"output":11}}}}],
            "model_same_as":{"relay/alias":"other"},"model_prices":{"relay/free":{"input":0,"output":0}}});
        let cfg = Arc::new(crate::config::Config::parse(&settings.to_string())?);
        for (asked, reported, cost, swap) in [
            (0, "other", 18., Some(true)),
            (0, "unknown", 3., Some(true)),
            (0, "chat-2026-01-01", 3., Some(false)),
            (1, "other", 0., Some(true)),
            (2, "other", 8., Some(false)),
            (0, "untrusted reply text", 3., None),
            (0, "secret-prefix/chat", 3., None),
        ] {
            let body =
                json!({"response":{"model":reported,"usage":{"input_tokens":1,"output_tokens":1}}})
                    .to_string();
            let response = Response::builder()
                .header("content-type", "application/json")
                .body(Body::from(body.clone()))?;
            let (send, receive) = tokio::sync::oneshot::channel();
            let measured = observe(
                response,
                Rates::new(&cfg, 0, asked, Default::default()),
                Instant::now(),
                |_| (),
                move |t, e, served, _| {
                    send.send((t, e, served)).unwrap();
                },
            );
            assert_eq!(measured.into_body().collect().await?.to_bytes(), body);
            let (counts, error, served) = receive.await?;
            assert_eq!(error, None);
            assert_eq!(
                counts.unwrap().estimated_usd,
                Some(cost / 1e6),
                "{reported}"
            );
            assert_eq!(
                served.model.as_ref().map(|s| (s.id.as_str(), s.swapped)),
                swap.map(|s| (reported, s))
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn cache_durations_count_once_and_switch_the_whole_call_to_the_context_tier()
    -> anyhow::Result<()> {
        use nextjson::json;
        let cfg = Arc::new(crate::config::Config::parse(&json!({
            "providers":[{"id":"p","models":["claude-x","m"],"price_rate":0.5,"endpoints":{"chat":"https://example.org"}}],
            "model_prices":{"p/*":{"input":1,"output":2,"cache_read":0.5,"cache_write":3}},
            "model_price_tiers":{"p/*":[{"above":44,"prices":{"input":4,"output":8,"cache_read":1,"cache_write":5}}]}
        }).to_string())?);
        for (model, long, expected) in [(0, 2, 86.5), (1, 2, 83.5), (0, 1, 27.)] {
            let start = json!({"message":{"usage":{"input_tokens":10,"cache_read_input_tokens":30,
                "cache_creation":{"ephemeral_5m_input_tokens":3,"ephemeral_1h_input_tokens":long}}}});
            let end = json!({"usage":{"input_tokens":10,"cache_read_input_tokens":30,"cache_creation_input_tokens":3+long,"output_tokens":9}});
            let wire = format!("data: {start}\n\ndata: {end}\n\ndata: [DONE]\n\n");
            let response = Response::builder()
                .header("content-type", "text/event-stream")
                .body(Body::from(wire.clone()))?;
            let (tx, rx) = tokio::sync::oneshot::channel();
            let measured = observe(
                response,
                Rates::new(&cfg, 0, model, Default::default()),
                Instant::now(),
                |_| (),
                move |t, e, _, _| {
                    assert_eq!(e, None);
                    tx.send(t.unwrap()).unwrap();
                },
            );
            assert_eq!(measured.into_body().collect().await?.to_bytes(), wire);
            let counts = rx.await?;
            assert_eq!(
                (counts.input, counts.cache_write, counts.cache_write_1h),
                (Some(43 + long), 3 + long, long)
            );
            assert_eq!(counts.estimated_usd, Some(expected / 1e6));
        }
        Ok(())
    }

    #[tokio::test]
    async fn split_events_use_final_cumulative_counts_and_preserve_wire_bytes() -> anyhow::Result<()>
    {
        let wire = concat!(
            "event: message_start\r\ndata: {\"message\":{\"usage\":{\"input_tokens\":10,\"cache_read_input_tokens\":30,\"cache_creation_input_tokens\":5,\"output_tokens\":1}}}\r\n\r\n",
            "data: {\"usage\":{\"output_tokens\":9}}\n\ndata: [DONE]\n\n"
        );
        let body = Body::from_stream(futures_util::stream::iter(
            wire.as_bytes().chunks(3).map(Ok::<_, std::io::Error>),
        ));
        let response = Response::builder()
            .header("content-type", "text/event-stream")
            .body(body)?;
        let (send, receive) = tokio::sync::oneshot::channel();
        let prices = Prices {
            input: 2.0,
            output: 4.0,
            cache_read: Some(0.5),
            cache_write: Some(3.0),
            cache_write_1h: None,
        };
        let measured = observe(
            response,
            Rates {
                price: Some(prices),
                ..Default::default()
            },
            Instant::now(),
            |_| (),
            move |t, error, _, _| {
                assert_eq!(error, None);
                send.send(t.unwrap()).unwrap()
            },
        );
        assert_eq!(measured.into_body().collect().await?.to_bytes(), wire);
        let counts = receive.await?;
        assert_eq!((counts.input, counts.output), (Some(45), Some(9)));
        assert_eq!(counts.estimated_usd, Some(86.0 / 1e6));
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn speed_requires_a_successful_terminator_and_does_not_wait_for_eof() -> anyhow::Result<()>
    {
        use std::time::Duration;
        for (last, expected) in [
            ("data: [DONE]\n\n", Some(3.0)),
            ("data: {\"error\":{\"code\":503}}\n\ndata: [DONE]\n\n", None),
            ("data: {", None),
        ] {
            let (tx, rx) = tokio::sync::oneshot::channel();
            let body = Body::from_stream(async_stream::stream! {
                tokio::time::sleep(Duration::from_secs(1)).await;
                yield Ok::<_,std::io::Error>("data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n");
                tokio::time::sleep(Duration::from_secs(2)).await;
                yield Ok("data: {\"usage\":{\"completion_tokens\":201}}\n\n");
                yield Ok(last);
            });
            let response = Response::builder()
                .header("content-type", "text/event-stream")
                .body(body)?;
            let mut stream = observe(
                response,
                Rates::default(),
                Instant::now(),
                |elapsed| assert_eq!(elapsed, Duration::from_secs(1)),
                move |counts, _, _, timing| {
                    let seconds = timing.and_then(|t| {
                        Some(t.first.as_secs_f64() + 200. / t.rate(counts?.output?)?)
                    });
                    tx.send(seconds).unwrap();
                },
            )
            .into_body()
            .into_data_stream();
            for _ in 0..3 {
                stream.next().await.unwrap()?;
            }
            drop(stream);
            assert_eq!(rx.await?, expected);
        }
        Ok(())
    }

    #[tokio::test]
    async fn tier_and_stop_survive_late_events_without_usage_or_a_reported_model()
    -> anyhow::Result<()> {
        for (mime, wire, tier, stop, error) in [
            (
                "text/event-stream",
                concat!(
                    "data: {\"message\":{\"usage\":{\"service_tier\":\"standard\"}}}\n\n",
                    "data: {\"delta\":{\"text\":\"hello\"}}\n\n",
                    "data: {\"delta\":{\"stop_reason\":\"end_turn\"}}\n\n",
                    "event: message_stop\ndata: {}\n\n"
                ),
                Some("standard"),
                Some("end_turn"),
                None,
            ),
            (
                "text/event-stream",
                concat!(
                    "data: {\"response\":{\"service_tier\":\"auto\"}}\n\n",
                    "data: {\"delta\":\"hello\"}\n\n",
                    "data: {\"service_tier\":\"priority\"}\n\n",
                    "event: response.completed\ndata: {\"response\":{\"status\":\"completed\"}}\n\n"
                ),
                Some("priority"),
                Some("completed"),
                None,
            ),
            (
                "application/json",
                r#"{"service_tier":"default","status":"incomplete"}"#,
                Some("default"),
                Some("incomplete"),
                Some(BodyError::Incomplete),
            ),
            (
                "application/json",
                r#"{"candidates":[{"finishReason":"MAX_TOKENS"}]}"#,
                None,
                Some("MAX_TOKENS"),
                None,
            ),
            (
                "application/json",
                r#"{"usage":{"service_tier":"token-issued"},"choices":[{"finish_reason":"private","message":{"service_tier":"priority"}}]}"#,
                None,
                None,
                None,
            ),
        ] {
            let response = Response::builder()
                .header("content-type", mime)
                .body(Body::from(wire))?;
            let (tx, rx) = tokio::sync::oneshot::channel();
            let response = observe(
                response,
                Rates::default(),
                Instant::now(),
                |_| (),
                move |t, e, report, _| {
                    tx.send((t, e, report.tier, report.stop)).unwrap();
                },
            );
            assert_eq!(response.into_body().collect().await?.to_bytes(), wire);
            let (counts, observed, got_tier, got_stop) = rx.await?;
            assert!(counts.is_none());
            assert_eq!(
                (got_tier, got_stop, observed),
                (tier, stop, error),
                "{wire}"
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn response_failures_keep_partial_usage_and_never_change_the_body() -> anyhow::Result<()>
    {
        let cases: &[(&str, &[u8], BodyError)] = &[
            (
                "application/json",
                br#"{"status":"incomplete","usage":{"input_tokens":7}}"#,
                BodyError::Incomplete,
            ),
            (
                "application/json",
                br#"{"error":{"message":"late"},"usage":{"input_tokens":7}}"#,
                BodyError::Failed,
            ),
            (
                "text/event-stream",
                b"data: {\"usage\":{\"input_tokens\":7}}\n\ndata: \xff\n\ndata: [DONE]\n\n",
                BodyError::Incomplete,
            ),
            (
                "text/event-stream",
                b"data: {\"usage\":{\"input_tokens\":7}}\n\nevent: error\ndata: [DONE]\n\n",
                BodyError::Failed,
            ),
        ];
        for &(mime, wire, expected) in cases {
            let response = Response::builder()
                .header("content-type", mime)
                .body(Body::from(wire.to_vec()))?;
            let (tx, rx) = tokio::sync::oneshot::channel();
            let response = observe(
                response,
                Rates::default(),
                Instant::now(),
                |_| (),
                move |t, e, _, _| tx.send((t, e)).unwrap(),
            );
            assert_eq!(response.into_body().collect().await?.to_bytes(), wire);
            let (counts, error) = rx.await?;
            assert_eq!(error, Some(expected));
            assert_eq!(counts.unwrap().input, Some(7));
        }
        Ok(())
    }

    #[test]
    fn counts_reasoning_once_and_preserves_unknowns() {
        let mut counts = Tokens::default();
        counts.read_value(&nextjson::json!({"response":{"usage":{"input_tokens":50,"input_tokens_details":{"cached_tokens":30},"output_tokens":9,"output_tokens_details":{"reasoning_tokens":4}}}}));
        assert_eq!(
            (
                counts.input,
                counts.cache_read,
                counts.output,
                counts.reasoning
            ),
            (Some(50), 30, Some(9), 4)
        );
        counts.read_value(&nextjson::json!({"usageMetadata":{"promptTokenCount":10,"candidatesTokenCount":3,"thoughtsTokenCount":5}}));
        assert_eq!(
            (counts.input, counts.output, counts.reasoning),
            (Some(10), Some(8), 5)
        );
        let mut missing = Tokens::default();
        missing.read_value(&nextjson::json!({"usage":{"prompt_tokens":4.5,"completion_tokens":3}}));
        assert_eq!((missing.input, missing.output), (None, Some(3)));
    }
}
