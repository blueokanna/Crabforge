//! Live hosted search for client conversations. All inner requests bypass
//! HTTP ingress, including searches that use the same upstream as the model.
use super::*;
use crate::exchange::{Body, IntoResponse};
use crate::{
    gateway::{
        Api, Inbound, Origin, antigravity_catalog, forward, json_response, keepalive, keys, mcp,
    },
    translate::{
        Format,
        hosted::{Conversation, Event},
    },
};
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use tokio::time::{Instant, timeout_at};

struct Run {
    gateway: Arc<Gateway>,
    parts: Parts,
    access: Arc<Access>,
    agent: Option<std::borrow::Cow<'static, str>>,
    cfg: Settings,
    route: Route,
    api: Api<'static>,
    model: String,
    permit: Arc<OwnedSemaphorePermit>,
    _slot: OwnedSemaphorePermit,
}

pub(in crate::gateway) async fn hosted_search(
    gw: &Arc<Gateway>,
    parts: &Parts,
    caller: &Caller<'_>,
    api: Api<'_>,
    path_model: Option<&str>,
    bytes: &Bytes,
    permit: &Arc<OwnedSemaphorePermit>,
) -> Option<Response> {
    let (api, format) = match api {
        Api::Gemini("generateContent") => (Api::Gemini("generateContent"), Format::Gemini),
        Api::Gemini("streamGenerateContent") => {
            (Api::Gemini("streamGenerateContent"), Format::Gemini)
        }
        api => keepalive::protocol(api)?,
    };
    if !crate::translate::may_search(format, bytes) {
        return None;
    }
    let cfg = mcp::tool_settings(gw, true).await?;
    if !cfg.search_all || cfg.web_search == "off" || !caller.access.tool(WEB, SEARCH) {
        return None;
    }
    let model = match path_model {
        Some(m) => m.to_owned(),
        None => crate::gateway::selection(bytes, api).ok()?.model,
    };
    let id = antigravity_catalog::agy_subagent(gw, caller, api, &parts.headers, &model)
        .or_else(|| antigravity_catalog::pick(gw, &caller.access, &model).map(|(id, _)| id))
        .unwrap_or_else(|| caller.access.original(&model));
    let (_, &route) = gw.resolve_for(id, &caller.access)?;
    if !caller.access.allows(gw, route) || !caller.access.conversational(gw, route) {
        return None;
    }
    let policy = Policy {
        configured: &cfg.web_search,
        network: false,
        native: true,
        purpose: Purpose::Conversation(None),
        scope: None,
    };
    if matches!(
        policy.availability(gw, &caller.access, route, &cfg.group_picks),
        Availability::Unavailable
    ) || choices(gw, &caller.access, &cfg, None).next().is_none()
    {
        return None;
    }
    let raw = bytes.clone();
    let parsing = permit.clone();
    let requested = model.clone();
    let mask = caller.access.masks(gw).then(|| {
        if gw.config.restore_redactions {
            crate::redaction::RequestMask::scoped(
                gw.token.value.as_bytes(),
                caller.agent.as_deref(),
                caller.affinity(),
            )
        } else {
            crate::redaction::RequestMask::default()
        }
    });
    let prepared = tokio::task::spawn_blocking(move || {
        let _permit = parsing;
        let value = crate::json::unique_object(&raw).context("Invalid search request")?;
        let stream = matches!(api, Api::Gemini("streamGenerateContent"))
            || format != Format::Gemini
                && value.get("stream").and_then(Value::as_bool) == Some(true);
        // Leave native-only features, including location and private indexes,
        // on their original wire. Masking failures must never cause fallback.
        let Ok(Some(mut conversation)) = Conversation::prepare(format, value, &requested, stream)
        else {
            return Ok::<_, anyhow::Error>(None);
        };
        let restore = mask
            .map(|mask| conversation.mask(mask))
            .transpose()?
            .unwrap_or_default();
        Ok(Some((conversation, stream, restore)))
    })
    .await;
    let Ok(Ok(prepared)) = prepared else {
        return Some(failure(StatusCode::BAD_REQUEST, "Invalid search request"));
    };
    let (conversation, stream, restore) = prepared?;
    let count = cfg.search_count.unwrap_or(6).clamp(1, 20);
    let Ok(scope) = Query::scope(&conversation.options, count) else {
        return Some(failure(StatusCode::BAD_REQUEST, "Invalid search filters"));
    };
    let Ok(slot) = gw.mcp.capacity.dispatches.clone().try_acquire_owned() else {
        return Some(failure(StatusCode::TOO_MANY_REQUESTS, "Search busy"));
    };
    let run = Run {
        gateway: gw.clone(),
        parts: parts.clone(),
        access: caller.access.clone(),
        agent: caller.agent.clone(),
        cfg,
        api,
        route,
        model: model.clone(),
        permit: permit.clone(),
        _slot: slot,
    };
    let send = async move { restore.restore(run.start(conversation, scope).await) };
    Some(
        if stream
            && parts
                .headers
                .get("x-crabforge-keepalive")
                .is_some_and(|v| v.as_bytes() == b"true")
        {
            keepalive::send(send, format, model).await
        } else {
            send.await
        },
    )
}

enum Output {
    Http(Response),
    Data(Bytes),
}

impl Run {
    async fn start(self, conversation: Conversation, scope: Query) -> Response {
        let deadline = Instant::now() + Duration::from_secs(300);
        let api = self.api;
        let shutdown = self.gateway.mcp.shutdown.clone();
        let mut events = Box::pin(self.rounds(conversation, scope, deadline));
        let mut output = Box::pin(async_stream::try_stream! {
            loop {
                let next = tokio::select! {
                    biased;
                    _ = shutdown.cancelled() => Err(anyhow::anyhow!("Gateway stopped")),
                    result = timeout_at(deadline, events.next()) => result.context("Search timed out"),
                }?;
                let Some(event) = next else { break };
                yield event?;
            }
        });
        let first = match output.next().await {
            Some(Ok(Output::Http(reply))) => return reply,
            Some(Ok(Output::Data(chunk))) => chunk,
            Some(Err(e)) if revoked(&e) => return keys::forbidden(),
            Some(Err(e)) if e.is::<lanes::Refusal>() => {
                return e.downcast::<lanes::Refusal>().unwrap().response(api);
            }
            Some(Err(e))
                if e.is::<LocalLimit>() || e.is::<budget::Refusal>() || e.is::<ProviderLimit>() =>
            {
                return failure(StatusCode::TOO_MANY_REQUESTS, "Search limit reached");
            }
            _ => return failure(StatusCode::BAD_GATEWAY, "Incomplete managed search reply"),
        };
        let rest = output.map(|event| match event? {
            Output::Http(_) => anyhow::bail!("Managed conversation interrupted"),
            Output::Data(chunk) => Ok(chunk),
        });
        let body = futures_util::stream::once(async move { Ok(first) }).chain(rest);
        (
            [("content-type", "text/event-stream")],
            Body::from_stream(body),
        )
            .into_response()
    }

    fn rounds(
        self,
        mut conversation: Conversation,
        scope: Query,
        deadline: Instant,
    ) -> impl Stream<Item = Result<Output>> {
        async_stream::try_stream! {
            let gw = &self.gateway;
            let mut caller = Caller::new(None, &self.parts.headers, self.access.clone());
            caller.agent = self.agent;
            caller.tool_permit = Some(&self.permit);
            let origin = Some(self.route);
            let turn = Turn { gw, parts: &self.parts, cfg: &self.cfg, origin, deadline };
            let mut policy = turn.policy(&self.cfg.web_search, None).bind(&self.cfg, origin, origin);
            let mut selected = None;
            let mut routes = Vec::new();
            let mut remaining = REPLY_LIMIT;
            loop {
                policy.purpose = Purpose::Conversation(selected);
                let mut served = None;
                let response = {
                    let mut model_caller = caller.clone();
                    model_caller.tool_policy = Some(policy.with_results(&routes));
                    let input = Inbound {
                        api: self.api,
                        path_model: matches!(self.api, Api::Gemini(_)).then_some(&self.model),
                        headers: &self.parts.headers,
                        bytes: conversation.request()?,
                        ollama: None,
                        origin: Origin::Conversation { gw, served: &mut served, replay: &conversation.replay },
                        parent_budget: None,
                        web_only: false,
                    };
                    Box::pin(forward(&model_caller, input, self.permit.clone())).await
                };
                if !response.status.is_success() {
                    // An upstream rejection can echo the private tool schema,
                    // previous search results or a signed thinking block.
                    let reply = if served.is_some() {
                        let mut error = failure(response.status, "Model rejected the search conversation");
                        let retry = crate::gateway::rate_limit::retry_after(&response.headers);
                        if !retry.is_zero() {
                            let seconds = retry.as_secs().saturating_add(u64::from(retry.subsec_nanos() != 0));
                            error.headers.insert("retry-after".into(), seconds.to_string().into());
                        }
                        error
                    } else { response };
                    yield Output::Http(reply);
                    break;
                }
                let target = served.context("Missing conversation target")?;
                selected = Some((target.provider, target.model));
                let mut batch = None;
                {
                    let mut reply = Box::pin(conversation.read(response, &self.model));
                    let mut next_check = Instant::now();
                    while let Some(event) = reply.next().await {
                        match event? {
                            Event::Data(bytes, last) => {
                                if last || Instant::now() >= next_check {
                                    check(policy, gw, &caller, &routes, target).await?;
                                    next_check = Instant::now() + Duration::from_secs(1);
                                }
                                yield Output::Data(bytes);
                            }
                            Event::Search(queries) => batch = Some(queries),
                            Event::Json(value) => {
                                check(policy, gw, &caller, &routes, target).await?;
                                yield Output::Http(json_response(StatusCode::OK, &value));
                            }
                        }
                    }
                }
                // Release the model's HTTP lease and budget reservation before
                // admitting a search, including on a concurrency-one account.
                let Some(queries) = batch else { break };
                let mut answers = Vec::with_capacity(queries.len());
                let mut sources = Vec::new();
                for query in queries {
                    check(policy, gw, &caller, &routes, target).await?;
                    let query = Arc::new(Query { text: query, ..scope.clone() });
                    let backend = choices(gw, &caller.access, &self.cfg, None).peekable();
                    let answer = Box::pin(turn.search(&caller, query, backend)).await?;
                    remaining = remaining.checked_sub(answer.text.len()).context("Search results too large")?;
                    routes.extend(answer.via);
                    sources.extend(answer.sources);
                    answers.push(answer.text);
                }
                check(policy, gw, &caller, &routes, target).await?;
                conversation.results(answers, sources)?;
            }
        }
    }
}

async fn check(
    policy: Policy<'_>,
    gw: &Gateway,
    caller: &Caller<'_>,
    routes: &[(Target, Option<usize>)],
    target: Target,
) -> Result<()> {
    ensure!(
        policy.current_for(gw, &caller.access, routes).await
            && gw.lanes.tool_current(&gw.config, target),
        lanes::Refusal::Revoked
    );
    Ok(())
}
