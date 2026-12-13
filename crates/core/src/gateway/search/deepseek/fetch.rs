//! A web_fetch call belongs to this turn, its original API key and its lane.
//! No external reader or direct page download participates in these rounds.
use super::{
    AuthHeader, Bytes, OnceLock, Request, Response, StatusCode, Target, Value, anthropic_auth,
    header, lanes,
};
use crate::{
    config::{self, BillingTime, Provider},
    gateway::{
        BODY_LIMIT, Gateway, accounts,
        keys::{Access, budget},
        mcp,
        telemetry::PendingAttempt,
    },
    translate::sse,
    usage::{
        Tokens,
        outcome::Reported,
        tokens::{self, PricedRound, Rates},
    },
};
use anyhow::{Context as _, Result, bail, ensure};
use axum_core::body::Body;
use http_body_util::{BodyExt, Limited};
use nextjson::json;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::time::timeout;
use zeroize::Zeroizing;

mod stream;

pub(super) const DECLARATION:&[u8]=br#",{"name":"web_fetch","description":"Read a public HTTP(S) page as text. Use the returned character offset to continue reading a long page.","input_schema":{"type":"object","properties":{"url":{"type":"string"},"max_chars":{"type":"integer","default":20000,"maximum":100000},"offset":{"type":"integer","minimum":0}},"required":["url"]}}"#;
const MAX_REPLY: usize = 2 * 1024 * 1024;
const MAX_ROUNDS: usize = 6;
const MAX_CALLS: usize = 12;

pub(in crate::gateway) struct Context<'a> {
    pub gateway: &'a Arc<Gateway>,
    pub target: Target,
    pub access: &'a Arc<Access>,
    pub lane: &'a Arc<lanes::Lease>,
    pub budget: Option<&'a Arc<budget::Reservation>>,
    pub billing: BillingTime,
    pub wire: &'a str,
    pub attempt: &'a PendingAttempt,
}

#[derive(Clone, Default)]
pub(in crate::gateway) struct RoundUsage(Arc<Aggregate>);

#[derive(Default)]
struct Aggregate {
    measured: Mutex<(Option<Tokens>, Reported)>,
    queued_ms: AtomicU64,
}

impl RoundUsage {
    pub(in crate::gateway) fn snapshot(&self) -> (Option<Tokens>, Reported) {
        self.0
            .measured
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub(in crate::gateway) fn queued_ms(&self) -> u64 {
        self.0.queued_ms.load(Ordering::Relaxed)
    }

    fn output(&self) -> Option<u64> {
        self.0
            .measured
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .0?
            .output
    }

    fn record(&self, counts: Option<Tokens>, outcome: Reported) {
        let mut data = self.0.measured.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = counts {
            data.0.get_or_insert_default().accumulate(t);
            data.1.rounds.push(PricedRound {
                tokens: t,
                model: outcome.model.clone(),
            });
        }
        let prior = &mut data.1;
        prior.web_searches = prior.web_searches.saturating_add(outcome.web_searches);
        prior.page_reads = prior.page_reads.saturating_add(outcome.page_reads);
        prior.stop = outcome.stop;
        prior.tier = outcome.tier.or(prior.tier);
        if outcome.model.is_some() {
            prior.model = outcome.model;
        }
        if let Some(n) = outcome.credits {
            prior.credits = Some(prior.credits.unwrap_or_default() + n).filter(|v| v.is_finite());
        }
    }
}

struct Turn {
    gw: Arc<Gateway>,
    access: Arc<Access>,
    target: Target,
    lane: Arc<lanes::Lease>,
    budget: Option<Arc<budget::Reservation>>,
    billing: BillingTime,
    wire: String,
    request: Request<Vec<Bytes>>,
    slot: usize,
    usage: RoundUsage,
    rounds: usize,
    calls: usize,
}

impl Context<'_> {
    pub(super) fn provider(&self) -> &Provider {
        &self.gateway.config.providers[self.target.provider]
    }

    pub(super) async fn send(
        self,
        client: &lanes::Client<'_>,
        request: Request<Vec<Bytes>>,
        auth: &OnceLock<AuthHeader>,
        slot: usize,
    ) -> Result<Response> {
        let response = anthropic_auth::send(client, request.clone(), auth).await?;
        if !response.status().is_success() {
            return Ok(response);
        }
        let usage = self.attempt.start_rounds();
        let turn = Turn {
            gw: self.gateway.clone(),
            access: self.access.clone(),
            target: self.target,
            lane: self.lane.clone(),
            budget: self.budget.cloned(),
            billing: self.billing,
            wire: self.wire.to_owned(),
            request,
            slot,
            usage,
            rounds: 0,
            calls: 0,
        };
        if sse::is_event_stream(response.headers()) {
            Ok(turn.stream(response))
        } else {
            turn.json(response).await
        }
    }
}

fn kind(v: &Value) -> &str {
    v.get("type").and_then(Value::as_str).unwrap_or_default()
}
fn managed(v: &Value) -> bool {
    kind(v) == "tool_use" && v.get("name").and_then(Value::as_str) == Some("web_fetch")
}

impl Turn {
    fn provider(&self) -> &Provider {
        &self.gw.config.providers[self.target.provider]
    }
    fn model(&self) -> &str {
        &self.provider().models[self.target.model]
    }

    // Settle each model response before admitting the next submission. The
    // combined client answer need not contain all of the billable prompts.
    fn meter(&self) -> tokens::MessageMeter<impl FnOnce(Option<Tokens>, Reported) + '_> {
        let mut rates = Rates::new(
            &self.gw.config,
            self.target.provider,
            self.target.model,
            self.billing,
        );
        rates.sent_model = Some(self.wire.clone());
        rates.meter(|counts, outcome| {
            if let (Some(b), Some(t)) = (&self.budget, counts) {
                b.add(&format!("{}/{}", self.provider().id, self.model()), t);
            }
            self.usage.record(counts, outcome);
        })
    }

    async fn submit(
        &self,
        mut request: Request<Vec<Bytes>>,
        page: bool,
    ) -> Result<(
        Response,
        Option<(tokio::sync::OwnedSemaphorePermit, Zeroizing<String>)>,
    )> {
        let gw = &self.gw;
        let p = self.provider();
        let model = self.model();
        let client = lanes::Client {
            scope: lanes::Scope::new(gw, &self.access, None, None)
                .for_continuation(&self.usage.0.queued_ms),
            lease: &self.lane,
            model,
        };
        let bytes = request.body().iter().map(Bytes::len).sum::<usize>();
        ensure!(
            bytes <= BODY_LIMIT,
            "DeepSeek tool history exceeds the request limit"
        );
        request
            .headers_mut()
            .insert(header::CONTENT_LENGTH, bytes.into());
        let (guard, _) = client
            .admit(|| async {
                let permit = if page {
                    Some(mcp::search_permit(gw).await?)
                } else {
                    None
                };
                client.scope.revalidate().await?;
                if let Some(b) = &self.budget {
                    let price = || {
                        gw.config
                            .quote(p, model, self.billing)
                            .map(|q| q.for_input(bytes.div_ceil(4) as u64))
                    };
                    if let Some(limit) = b
                        .select(&self.access, &p.id, model, bytes, price)
                        .await
                        .map_err(|_| lanes::Refusal::Revoked)?
                    {
                        return Err(limit.into());
                    }
                } else if self.access.named() {
                    budget::check_unlimited(&gw.key_queue, &gw.root, &self.access)
                        .await
                        .map_err(|_| lanes::Refusal::Revoked)?;
                }
                let key = Zeroizing::new(
                    config::provider_key(&gw.root, &p.key_env)
                        .ok()
                        .flatten()
                        .ok_or(lanes::Refusal::Unavailable)?,
                );
                let id = accounts::key_id(gw, &key);
                if !self.lane.matches_key(&id)
                    || self
                        .access
                        .accounts(self.target.provider)
                        .is_some_and(|a| !a.contains_key(&id))
                    || gw.traffic.shutdown.is_cancelled()
                {
                    return Err(lanes::Refusal::Unavailable.into());
                }
                if let Some(permit) = permit {
                    let bearer = mcp::bearer(&key)?;
                    Ok(Some((permit, key, bearer)))
                } else {
                    Ok(None)
                }
            })
            .await?;
        let guard = if let Some((permit, key, bearer)) = guard {
            request.headers_mut().insert(header::AUTHORIZATION, bearer);
            let mut usage = self
                .usage
                .0
                .measured
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            usage.1.page_reads = usage.1.page_reads.saturating_add(1);
            Some((permit, key))
        } else {
            match gw.messages[self.target.provider].auth.get() {
                Some(AuthHeader::ApiKey) => {
                    request.headers_mut().remove(header::AUTHORIZATION);
                }
                Some(AuthHeader::Bearer) => {
                    request.headers_mut().remove("x-api-key");
                }
                _ => (),
            }
            None
        };
        let response = gw.client.send(request).await?;
        if !page && response.status() == StatusCode::TOO_MANY_REQUESTS {
            gw.lanes.observe_limit(
                &gw.rate_limits[self.target.provider],
                p.original_id(model),
                response.headers(),
            );
        }
        Ok((response, guard))
    }

    async fn fetch(&self, input: &Value) -> Result<String> {
        let page = mcp::Page::parse(input, self.access.masks(&self.gw))?;
        page.check_addresses().await?;
        let payload = Bytes::from(json!({"url":page.url.as_str()}).to_string());
        let request = Request::post("https://api.deepseek.com/v1/tools/fetch")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json")
            .header(header::ACCEPT_ENCODING, "identity")
            .header(header::USER_AGENT, crate::USER_AGENT)
            .body(vec![payload])?;
        let (response, guard) = self.submit(request, true).await?;
        ensure!(response.status() == StatusCode::OK, "Page unavailable");
        mcp::validate_headers(response.headers())?;
        let data = Limited::new(response.into_body(), MAX_REPLY)
            .collect()
            .await
            .map_err(|_| anyhow::anyhow!("Incomplete page"))?
            .to_bytes();
        tokio::task::spawn_blocking(move || {
            let (_permit, key) = guard.context("Missing page credential")?;
            let v = crate::json::bounded_value(&data).context("Invalid page")?;
            ensure!(
                v.get("error").is_none_or(Value::is_null),
                "Page unavailable"
            );
            let title = v.get("title").and_then(Value::as_str).unwrap_or_default();
            let content = v
                .get("content")
                .and_then(Value::as_str)
                .context("Missing page text")?;
            // Check before slicing so the requested window cannot expose a
            // fragment of an echoed key, including encoded redirect values.
            ensure!(
                ![page.url.as_str(), title, content]
                    .iter()
                    .any(|text| mcp::echoes(text, std::slice::from_ref(&*key))),
                "Invalid page"
            );
            page.provider_text(title, content)
        })
        .await?
    }

    async fn follow(&mut self, blocks: &[Value], reason: &str) -> Result<Option<Response>> {
        if !blocks.iter().any(managed) {
            return Ok(None);
        }
        ensure!(reason == "tool_use", "Incomplete DeepSeek page call");
        // The client must answer its own functions. Do not send any page
        // from a mixed batch or continue with a missing client result.
        if blocks.iter().any(|v| kind(v) == "tool_use" && !managed(v)) {
            return Ok(None);
        }
        let calls = blocks.iter().filter(|v| managed(v));
        let mut ids = std::collections::BTreeSet::new();
        for call in calls.clone() {
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .context("Missing page call ID")?;
            ensure!(
                !id.is_empty() && id.len() <= 1024 && ids.insert(id) && ids.len() <= MAX_CALLS,
                "Invalid page call batch"
            );
        }
        ensure!(self.rounds <= MAX_ROUNDS, "Too many DeepSeek tool rounds");
        let mut results = Vec::with_capacity(ids.len());
        for call in calls {
            let result = if self.calls >= MAX_CALLS || self.rounds == MAX_ROUNDS {
                Err("The page reading limit was reached. Answer using the available information.")
            } else {
                self.calls += 1;
                let args = call.get("input").unwrap_or(&Value::Null);
                match timeout(Duration::from_secs(30), self.fetch(args)).await {
                    Ok(Ok(text)) => Ok(text),
                    Ok(Err(e)) if e.is::<lanes::Refusal>() || e.is::<budget::Refusal>() => {
                        return Err(e);
                    }
                    _ => Err("DeepSeek could not read this public page."),
                }
            };
            let failed = result.is_err();
            let content = result.unwrap_or_else(str::to_owned);
            results.push(json!({"type":"tool_result","tool_use_id":call["id"],"is_error":failed,"content":content}));
        }
        // Keep the exact upstream blocks for its own history, including any
        // opaque signatures. Only the visible blocks return to the client.
        let assistant = json!({"role":"assistant","content":blocks});
        let user = json!({"role":"user","content":results});
        let addition = Bytes::from(format!(",{assistant},{user}"));
        self.request.body_mut().insert(self.slot, addition);
        self.slot += 1;
        self.rounds += 1;
        let (response, _) = self.submit(self.request.clone(), false).await?;
        ensure!(
            response.status().is_success(),
            "DeepSeek continuation failed"
        );
        Ok(Some(response))
    }

    async fn json(mut self, mut response: Response) -> Result<Response> {
        let mut visible = Vec::new();
        let mut remaining = MAX_REPLY;
        loop {
            mcp::validate_headers(response.headers())?;
            let data = Limited::new(response.into_body(), remaining)
                .collect()
                .await
                .map_err(|_| anyhow::anyhow!("Incomplete DeepSeek reply"))?
                .to_bytes();
            remaining -= data.len();
            let mut reply = crate::json::bounded_value(&data).context("Invalid DeepSeek reply")?;
            self.meter().read(&reply);
            ensure!(
                reply.get("error").is_none_or(Value::is_null),
                "DeepSeek returned an error"
            );
            let reason = reply
                .get("stop_reason")
                .and_then(Value::as_str)
                .context("Missing stop reason")?;
            let blocks = reply
                .get("content")
                .and_then(Value::as_array)
                .context("Missing message content")?;
            if self.rounds == 0 && !blocks.iter().any(managed) {
                return Ok(Response::builder()
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(data))?);
            }
            let next = self.follow(blocks, reason).await?;
            let fields = reply.as_object_mut().context("Invalid message")?;
            let Some(Value::Array(content)) = fields.remove("content") else {
                bail!("Invalid message content")
            };
            visible.extend(content.into_iter().filter(|v| !managed(v)));
            if let Some(next) = next {
                response = next;
                continue;
            }
            fields.insert("content".into(), Value::Array(visible));
            if let Some(usage) = fields.get_mut("usage").and_then(Value::as_object_mut)
                && let Some(output) = self.usage.output()
            {
                usage.insert("output_tokens".into(), output.into());
            }
            return Ok(crate::gateway::json_response(StatusCode::OK, &reply));
        }
    }
}
