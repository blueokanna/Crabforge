use super::{Record, Value, json};
use std::collections::BTreeMap;

fn text(key: &str, value: &str) -> Value {
    json!({"key":key,"value":{"stringValue":value}})
}
fn integer(key: &str, value: u64) -> Value {
    json!({"key":key,"value":{"intValue":value.to_string()}})
}

impl Record {
    fn error_type(&self) -> Option<String> {
        if self.status == 0 {
            return Some("cancelled".into());
        }
        if !(200..300).contains(&self.status) {
            return Some(self.status.to_string());
        }
        self.error
            .and_then(|e| json!(e).as_str().map(str::to_owned))
    }

    fn span(&self, parent: bool) -> Value {
        let trace = &self.trace;
        let mut attributes = vec![
            text("gen_ai.operation.name", trace.operation),
            text("crabforge.agent", self.agent),
            integer("crabforge.request.id", self.request),
        ];
        if let Some(name) = &self.gateway_key {
            attributes.push(text("crabforge.gateway_key.name", name));
        }
        if self.status > 0 {
            attributes.push(integer("http.response.status_code", self.status.into()));
        }
        let error = self.error_type();
        if let Some(kind) = &error {
            attributes.push(text("error.type", kind));
        }
        if self.agent != "unknown" {
            attributes.push(text("gen_ai.agent.name", self.agent));
        }
        let (name, start, id, ancestor, kind) = if parent {
            attributes.push(text("gen_ai.request.model", &self.asked));
            (
                format!("gateway {}", trace.operation),
                trace.start,
                &trace.span,
                trace.parent.as_ref(),
                2,
            )
        } else {
            attributes.push(text("gen_ai.provider.name", &self.provider));
            attributes.push(text("gen_ai.request.model", &self.model));
            if self.queued_ms > 0 {
                attributes.push(integer("crabforge.queued_ms", self.queued_ms));
            }
            if let Some(t) = self.tokens {
                if let Some(n) = t.input {
                    attributes.push(integer("gen_ai.usage.input_tokens", n));
                }
                if let Some(n) = t.output {
                    attributes.push(integer("gen_ai.usage.output_tokens", n));
                }
                attributes.push(integer(
                    "gen_ai.usage.cache_read.input_tokens",
                    t.cache_read,
                ));
                attributes.push(integer(
                    "gen_ai.usage.cache_creation.input_tokens",
                    t.cache_write,
                ));
                attributes.push(integer("gen_ai.usage.reasoning.output_tokens", t.reasoning));
                if let Some(cost) = t.estimated_usd {
                    attributes.push(
                        json!({"key":"crabforge.estimated_usd","value":{"doubleValue":cost}}),
                    );
                    attributes.push(text(
                        "langfuse.observation.cost_details",
                        &json!({"total":cost}).to_string(),
                    ));
                }
            }
            (
                format!("{} {}", trace.operation, self.model),
                self.start,
                &self.span,
                Some(&trace.span),
                3,
            )
        };
        let mut span = json!({"traceId":trace.trace_id,"spanId":id,"name":name,"kind":kind,"startTimeUnixNano":start.to_string(),"endTimeUnixNano":self.end.to_string(),"attributes":attributes,"status":{"code":if error.is_some(){2}else{1}}});
        if let Some(ancestor) = ancestor {
            span.as_object_mut()
                .unwrap()
                .insert("parentSpanId".into(), json!(ancestor));
        }
        span
    }
}

pub(super) fn traces(batch: &[Record], resource: &Value) -> Value {
    let mut spans = Vec::with_capacity(batch.len() * 2);
    for row in batch {
        spans.push(row.span(false));
        if row.last {
            spans.push(row.span(true));
        }
    }
    json!({"resourceSpans":[{"resource":resource,"scopeSpans":[{"scope":{"name":"crabforge.gateway"},"spans":spans}]}]})
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Series<'a> {
    operation: &'a str,
    agent: &'a str,
    provider: &'a str,
    model: &'a str,
    error: Option<String>,
    direction: Option<&'static str>,
}

fn histogram(batch: &[Record], start: u64, end: u64, tokens: bool) -> Option<Value> {
    let (name, unit, bounds): (_, _, &[f64]) = if tokens {
        (
            "gen_ai.client.token.usage",
            "{token}",
            &[
                1., 4., 16., 64., 256., 1024., 4096., 16384., 65536., 262144., 1048576.,
            ],
        )
    } else {
        (
            "gen_ai.client.operation.duration",
            "s",
            &[
                0.01, 0.05, 0.1, 0.25, 0.5, 1., 2., 4., 8., 16., 32., 64., 128., 256.,
            ],
        )
    };
    let mut series = BTreeMap::<Series<'_>, Vec<f64>>::new();
    for row in batch {
        let mut add = |direction, value| {
            series
                .entry(Series {
                    operation: row.trace.operation,
                    agent: row.agent,
                    provider: &row.provider,
                    model: &row.model,
                    error: row.error_type(),
                    direction,
                })
                .or_default()
                .push(value);
        };
        if tokens {
            if let Some(t) = row.tokens {
                if let Some(n) = t.input {
                    add(Some("input"), n as f64);
                }
                if let Some(n) = t.output {
                    add(Some("output"), n as f64);
                }
            }
        } else {
            add(None, (row.end - row.start) as f64 / 1e9);
        }
    }
    if series.is_empty() {
        return None;
    }
    let mut points = Vec::with_capacity(series.len());
    for (key, values) in series {
        let mut attrs = vec![
            text("gen_ai.operation.name", key.operation),
            text("gen_ai.provider.name", key.provider),
            text("gen_ai.request.model", key.model),
            text("crabforge.agent", key.agent),
        ];
        if let Some(error) = key.error {
            attrs.push(text("error.type", &error));
        }
        if let Some(direction) = key.direction {
            attrs.push(text("gen_ai.token.type", direction));
        }
        let mut buckets = vec![0u64; bounds.len() + 1];
        for n in &values {
            buckets[bounds.partition_point(|b| b < n)] += 1;
        }
        let counts = buckets
            .into_iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>();
        points.push(json!({"attributes":attrs,"startTimeUnixNano":start.to_string(),"timeUnixNano":end.to_string(),"count":values.len().to_string(),"sum":values.iter().sum::<f64>(),"explicitBounds":bounds,"bucketCounts":counts}));
    }
    Some(
        json!({"name":name,"unit":unit,"histogram":{"aggregationTemporality":1,"dataPoints":points}}),
    )
}

pub(super) fn metrics(batch: &[Record], resource: &Value, start: u64, end: u64) -> Value {
    let metrics = [false, true]
        .into_iter()
        .filter_map(|tokens| histogram(batch, start, end, tokens))
        .collect::<Vec<_>>();
    json!({"resourceMetrics":[{"resource":resource,"scopeMetrics":[{"scope":{"name":"crabforge.gateway"},"metrics":metrics}]}]})
}
