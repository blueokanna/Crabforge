use anyhow::Result;
use crabforge_core::{
    config,
    gateway::{
        keys::{self, budget, manage},
        local_directory,
    },
    service::Service,
};
use crabforge_test_support::{
    Client, Response,
    server::{Router, post, serve},
};
use nextjson::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::{sync::Notify, time::timeout};

async fn data(response: Response) -> Result<Value> {
    let raw = response.error_for_status()?.bytes().await?;
    nextjson::from_slice(&raw).map_err(anyhow::Error::msg)
}

#[tokio::test]
async fn upstream_queues_span_eof_and_group_turns_move_to_ready_members() -> Result<()> {
    use crabforge_test_support::server::{Body, Bytes, Incoming, StatusCode};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (sent, mut calls) = tokio::sync::mpsc::unbounded_channel();
    let release = Arc::new(Notify::new());
    let gate = release.clone();
    let server = tokio::spawn(serve(listener,Router::new().route("/{provider}/chat/completions",post(move |Incoming {param, body,..}| {
        let gate = gate.clone();
        let data: Value = nextjson::from_slice(&body).unwrap();
        let message = data["messages"][0]["content"].as_str().unwrap().to_owned();
        sent.send((param.clone(),message.clone())).unwrap();
        async move {
            if message == "pause" {
                return (StatusCode::TOO_MANY_REQUESTS, [("retry-after","1")], Body::from("busy"));
            }
            if message == "error" {
                let body = async_stream::stream! {
                    yield Ok::<_,std::convert::Infallible>(Bytes::from_static(b"over"));
                    gate.notified().await;
                    yield Ok(Bytes::from_static(b"loaded"));
                };
                return (StatusCode::SERVICE_UNAVAILABLE, [("content-type","text/plain")], Body::from_stream(body));
            }
            let chunks = async_stream::stream! {
                if message == "reorder" {
                    yield Ok(Bytes::from_static(b": waiting\n\n"));
                    if param == "b" { std::future::pending::<()>().await; }
                    gate.notified().await;
                }
                yield Ok::<_,std::convert::Infallible>(Bytes::from_static(b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n"));
                if message == "hold" {
                    // Only a is released by the test. Other streams are cancelled
                    // and a disconnected mock may still be polling its body.
                    if param == "a" {gate.notified().await;} else {std::future::pending::<()>().await;}
                }
            };
            (StatusCode::OK,[("content-type","text/event-stream")],Body::from_stream(chunks))
        }
    }))));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"a","models":["m","n"],"max_concurrency":1,"queue_limit":1,"fallback":["b/m"],"endpoints":{"chat":format!("http://{addr}/a")}},
        {"id":"b","models":["m"],"max_concurrency":1,"endpoints":{"chat":format!("http://{addr}/b")}},
        {"id":"timed","models":["m"],"max_concurrency":1,"queue_wait":1,"queue_limit":1,"endpoints":{"chat":format!("http://{addr}/timed")}},
        {"id":"paced","models":["m"],"max_rpm":1,"queue_wait":1,"endpoints":{"chat":format!("http://{addr}/paced")}},
        {"id":"chat","models":["m","n"],"max_sessions":1,"endpoints":{"chat":format!("http://{addr}/chat")}}],
        "groups":{"team":["a/m","b/m"],"rotate":["a/m","b/m"]},
        "rotating_groups":["rotate"],"group_first_content":{"team":1}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let key = manage(root, "add", "", "Client", vec![], vec![])?;
    let id = key["id"].as_str().unwrap();
    manage(root, "concurrency", id, "4", vec![], vec![])?;
    let svc = Service::start(root).await?;
    let client = Client::default();
    let token = config::token(root)?;
    let send = |model: &str, text: &str, session: &str| {
        client
            .post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(key["key"].as_str().unwrap())
            .header("x-magpie-session", session)
            .body(
                json!({"model":model,"messages":[{"role":"user","content":text}],"stream":true})
                    .to_string(),
            )
            .send()
    };
    let wait = async |lane: &str, count: u64| -> Result<Value> {
        timeout(Duration::from_secs(4), async {
            loop {
                let state = data(
                    client
                        .get(format!("http://{}/v1/crabforge/concurrency", svc.addr))
                        .bearer_auth(&token)
                        .send()
                        .await?,
                )
                .await?;
                if state["data"][lane]["waiting"].as_u64() == Some(count) {
                    return Ok(state);
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await?
    };
    let mut receive = async |provider: &str, message: &str| -> Result<()> {
        let call = timeout(Duration::from_secs(3), calls.recv())
            .await?
            .unwrap();
        assert_eq!(call, (provider.to_owned(), message.to_owned()));
        Ok(())
    };
    let mut a = send("a/m", "hold", "one").await?.error_for_status()?;
    receive("a", "hold").await?;
    assert!(String::from_utf8_lossy(&a.chunk().await?.unwrap()).contains("[DONE]"));
    let direct = tokio::spawn(send("a/n", "direct", "two"));
    let state = wait("a", 1).await?;
    assert_eq!(state["keys"][id]["busy"], json!(2));
    assert_eq!(state["data"]["a"]["busy"], json!(1));
    assert_eq!(state["data"]["a"]["limit"], json!(1));
    assert_eq!(state["active"][1]["phase"], json!("slot"));
    let b = send("group/team", "hold", "three")
        .await?
        .error_for_status()?;
    receive("b", "hold").await?;
    let moving = tokio::spawn(send("group/team", "move", "four"));
    wait("b", 1).await?;
    drop(b);
    receive("b", "move").await?;
    moving.await??.error_for_status()?.text().await?;
    release.notify_one();
    a.text().await?;
    receive("a", "direct").await?;
    direct.await??.error_for_status()?.text().await?;
    assert!(
        svc.attempts()
            .1
            .iter()
            .any(|a| a.session.as_deref() == Some("two") && a.queued_ms > 0)
    );
    let held = send("timed/m", "hold", "one").await?.error_for_status()?;
    receive("timed", "hold").await?;
    let waiting = tokio::spawn(send("timed/m", "wait", "two"));
    wait("timed", 1).await?;
    let full = send("timed/m", "full", "three").await?;
    assert_eq!(full.status().as_u16(), 429);
    assert!(full.text().await?.contains("queue_full"));
    let expired = timeout(Duration::from_secs(4), waiting).await???;
    assert_eq!(expired.status().as_u16(), 429);
    assert!(expired.text().await?.contains("queue_timeout"));
    drop(held);
    for (model, msg, thread) in [
        ("paced/m", "first", "one"),
        ("chat/m", "first", "one"),
        ("chat/n", "continue", "one"),
    ] {
        send(model, msg, thread)
            .await?
            .error_for_status()?
            .text()
            .await?;
        receive(model.split_once('/').unwrap().0, msg).await?;
    }
    let rate = send("paced/m", "rate", "one").await?;
    assert_eq!(rate.status().as_u16(), 429);
    assert!(
        rate.headers()
            .get("retry-after")
            .unwrap()
            .to_str()?
            .parse::<usize>()?
            > 1
    );
    let denied = send("chat/n", "other", "two").await?;
    assert_eq!(denied.status().as_u16(), 429);
    assert_eq!(
        denied.headers().get("x-should-retry").unwrap().to_str()?,
        "false"
    );
    assert!(denied.text().await?.contains("account_sessions"));
    let mut a = send("a/m", "hold", "one").await?.error_for_status()?;
    a.chunk().await?.unwrap();
    receive("a", "hold").await?;
    assert_eq!(send("b/m", "pause", "two").await?.status().as_u16(), 429);
    receive("b", "pause").await?;
    let recovered = tokio::spawn(send("group/rotate", "recovered", "three"));
    wait("a", 1).await?;
    receive("b", "recovered").await?;
    recovered.await??.error_for_status()?.text().await?;
    // The configured last member goes first. Its prelude must stay private
    // until timeout. The original first member now streams without a deadline.
    let reordered = tokio::spawn(send("group/team", "reorder", "reordered"));
    receive("b", "reorder").await?;
    wait("a", 1).await?;
    release.notify_one();
    a.text().await?;
    receive("a", "reorder").await?;
    let mut reply = timeout(Duration::from_secs(4), reordered)
        .await???
        .error_for_status()?;
    assert_eq!(reply.chunk().await?.unwrap(), ": waiting\n\n");
    release.notify_one();
    assert!(reply.text().await?.contains("[DONE]"));
    let attempts = svc.attempts().1;
    assert_eq!(
        attempts
            .iter()
            .rev()
            .filter(|a| a.session.as_deref() == Some("reordered"))
            .map(|a| (a.provider.as_str(), a.status))
            .collect::<Vec<_>>(),
        [("b", 504), ("a", 200)]
    );

    let mut failed = send("b/m", "error", "failed").await?;
    receive("b", "error").await?;
    assert_eq!(failed.status().as_u16(), 503);
    assert_eq!(failed.chunk().await?.unwrap(), "over");
    let after = tokio::spawn(send("b/m", "after", "later"));
    wait("b", 1).await?;
    release.notify_one();
    assert_eq!(failed.text().await?, "loaded");
    receive("b", "after").await?;
    after.await??.error_for_status()?.text().await?;
    assert!(calls.try_recv().is_err());
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn published_rotation_releases_old_waiters_without_replaying_their_requests() -> Result<()> {
    use crabforge_test_support::server::{Body, Bytes, Incoming};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (sent, mut calls) = tokio::sync::mpsc::unbounded_channel();
    let release = Arc::new(Notify::new());
    let gate = release.clone();
    let server = tokio::spawn(serve(listener, Router::new().route("/v1/chat/completions", post(move |Incoming{headers,..}| {
        let gate = gate.clone();
        sent.send(headers.get("authorization").unwrap().to_str().unwrap().to_owned()).unwrap();
        async move {
            let chunks = async_stream::stream! {
                yield Ok::<_,std::convert::Infallible>(Bytes::from_static(b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n"));
                gate.notified().await;
            };
            ([("content-type","text/event-stream")],Body::from_stream(chunks))
        }
    }))));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"p","models":["m"],"max_concurrency":1,"endpoints":{"chat":format!("http://{addr}/v1")}}]});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &cfg.to_string(),
        "p",
        "original-fixture",
    )?;
    let svc = Service::start(root).await?;
    let client = Client::default();
    let token = config::token(root)?;
    let lane = || -> Result<String> {
        let cfg = config::load(root)?;
        let ids = crabforge_core::gateway::provider_accounts(root, &cfg.providers[0])?;
        Ok(format!("p#{}", ids[0]))
    };
    let send = || {
        client
            .post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(&token)
            .body(r#"{"model":"p/m","stream":true,"messages":[{"role":"user","content":"hello"}]}"#)
            .send()
    };
    let view = async || {
        data(
            client
                .get(format!("http://{}/v1/crabforge/concurrency", svc.addr))
                .bearer_auth(&token)
                .send()
                .await?,
        )
        .await
    };
    let original = lane()?;
    let mut active = send().await?.error_for_status()?;
    active.chunk().await?.unwrap();
    assert_eq!(calls.recv().await.unwrap(), "Bearer original-fixture");
    let queued = tokio::spawn(send());
    timeout(Duration::from_secs(4), async {
        while view().await?["data"][original.as_str()]["waiting"] != json!(1) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    let saved = config::snapshot(root)?;
    config::save_with_provider_key(root, &saved, &saved, "p", "replacement-fixture")?;
    svc.reload_model_catalog()?;
    assert_eq!(
        timeout(Duration::from_secs(3), queued)
            .await???
            .status()
            .as_u16(),
        503
    );
    let replacement = lane()?;
    assert_ne!(original, replacement);
    let mut next = timeout(Duration::from_secs(3), send())
        .await??
        .error_for_status()?;
    next.chunk().await?.unwrap();
    assert_eq!(calls.recv().await.unwrap(), "Bearer replacement-fixture");
    let state = view().await?;
    for id in [original, replacement] {
        assert_eq!(state["data"][id.as_str()]["busy"], json!(1));
        assert_eq!(state["data"][id.as_str()]["waiting"], json!(0));
    }
    release.notify_waiters();
    active.text().await?;
    next.text().await?;
    assert!(calls.try_recv().is_err());
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn fallback_classifier_can_reuse_the_failed_models_only_slot_and_costs_one_rpm() -> Result<()>
{
    use crabforge_test_support::server::{Incoming, StatusCode};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (sent, mut calls) = tokio::sync::mpsc::unbounded_channel();
    let server = tokio::spawn(serve(
        listener,
        Router::new().route(
            "/v1/chat/completions",
            post(move |Incoming { body, .. }| {
                let request: Value = nextjson::from_slice(&body).unwrap();
                let model = request["model"].as_str().unwrap().to_owned();
                sent.send(model.clone()).unwrap();
                async move {
                    let (status, content) = match model.as_str() {
                        "failed" => (StatusCode::SERVICE_UNAVAILABLE, "busy"),
                        "judge" => (StatusCode::OK, "1"),
                        _ => (StatusCode::OK, model.as_str()),
                    };
                    (
                        status,
                        json!({"choices":[{"message":{"content":content}}]}).to_string(),
                    )
                }
            }),
        ),
    ));
    let cfg = json!({"listen":"127.0.0.1:0","classify_timeout":6,
        "providers":[{"id":"p","models":["failed","judge","ordinary","review"],"max_concurrency":1,"max_rpm":3,"queue_wait":4,"endpoints":{"chat":format!("http://{addr}/v1")}}],
        "groups":{"outer":["p/failed","group/inner"],"inner":["p/ordinary","p/review"]},
        "group_classifiers":{"inner":{"classifier":"p/judge"}},
        "group_rules":{"inner":[{"use":"p/review","intent":"Review report"}]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let svc = Service::start(root).await?;
    let client = Client::default();
    let token = config::token(root)?;
    let send = |model: &str| {
        client
            .post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(&token)
            .body(
                json!({"model":model,"messages":[{"role":"user","content":"Review it"}]})
                    .to_string(),
            )
            .send()
    };
    let reply = timeout(Duration::from_secs(3), send("group/outer")).await??;
    assert_eq!(
        data(reply).await?["choices"][0]["message"]["content"],
        json!("review")
    );
    for expected in ["failed", "judge", "review"] {
        assert_eq!(calls.try_recv()?, expected);
    }
    let refused = send("p/ordinary").await?;
    assert_eq!(refused.status().as_u16(), 429);
    assert!(refused.text().await?.contains("rpm_limit"));
    assert!(calls.try_recv().is_err());
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn messages_auth_negotiation_counts_each_exchange_without_reacquiring_a_slot() -> Result<()> {
    use crabforge_test_support::server::{Incoming, StatusCode};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (sent, mut calls) = tokio::sync::mpsc::unbounded_channel();
    let (collector, mut traces) = tokio::sync::mpsc::unbounded_channel();
    let server = tokio::spawn(serve(
        listener,
        Router::new()
            .route(
                "/v1/traces",
                post(move |Incoming { body, .. }| {
                    collector
                        .send(nextjson::from_slice::<Value>(&body).unwrap())
                        .unwrap();
                    async { (StatusCode::OK, "{}") }
                }),
            )
            .route(
                "/v1/messages",
                post(move |Incoming { headers, .. }| {
                    let bearer = headers.contains_key("authorization");
                    let api_key = headers.contains_key("x-api-key");
                    sent.send((bearer, api_key)).unwrap();
                    async move {
                        match (bearer, api_key) {
                            (true, true) => (
                                StatusCode::UNAUTHORIZED,
                                "x-api-key and Authorization cannot both be present",
                            ),
                            (false, true) => (
                                StatusCode::UNAUTHORIZED,
                                "unsupported authentication header",
                            ),
                            (true, false) => (
                                StatusCode::OK,
                                r#"{"type":"message","content":[{"type":"text","text":"ready"}]}"#,
                            ),
                            _ => panic!("missing provider credential"),
                        }
                    }
                }),
            ),
    ));
    let cfg = json!({"listen":"127.0.0.1:0","otel_enabled":true,"otel_endpoint":format!("http://{addr}"),"providers":[{"id":"messages","models":["m"],"max_concurrency":1,
        "max_rpm":2,"queue_wait":1,"endpoints":{"anthropic":format!("http://{addr}/v1")}}]});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &cfg.to_string(),
        "messages",
        "fixture-secret",
    )?;
    let svc = Service::start(root).await?;
    let client = Client::default();
    let token = config::token(root)?;
    let send = || {
        client.post(format!("http://{}/v1/messages",svc.addr)).bearer_auth(&token)
        .body(r#"{"model":"messages/m","speed":"fast","max_tokens":4,"messages":[{"role":"user","content":"hello"}]}"#).send()
    };
    let first = send().await?;
    assert_eq!(first.status().as_u16(), 429);
    assert!(first.text().await?.contains("rpm_limit"));
    assert_eq!(calls.try_recv()?, (true, true));
    assert_eq!(calls.try_recv()?, (false, true));
    assert!(calls.try_recv().is_err());
    let mut cfg = config::load(root)?;
    cfg.providers[0].queue_wait = 120;
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    svc.reload_model_catalog()?;
    let negotiating = tokio::spawn(send());
    let wait_for_rpm = async |busy: u64| {
        timeout(Duration::from_secs(5), async {
            loop {
                let view = data(
                    client
                        .get(format!("http://{}/v1/crabforge/concurrency", svc.addr))
                        .bearer_auth(&token)
                        .send()
                        .await?,
                )
                .await?;
                if view.pointer("/active/0/phase").and_then(Value::as_str) == Some("rpm") {
                    assert_eq!(view["waiting"], json!(1));
                    let lane = view["data"].as_object().unwrap().iter().next().unwrap().1;
                    if lane["busy"] == json!(busy) {
                        assert_eq!(lane["waiting"], json!(1 - busy));
                        return Ok::<_, anyhow::Error>(());
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await?
    };
    // First wait for admission, then wait within the same attempt while
    // negotiating the last authentication scheme. Both waits count once.
    wait_for_rpm(0).await?;
    tokio::time::sleep(Duration::from_millis(35)).await;
    cfg.providers[0].max_rpm = 4;
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    svc.reload_model_catalog()?;
    wait_for_rpm(1).await?;
    tokio::time::sleep(Duration::from_millis(35)).await;
    cfg.providers[0].max_rpm = 5;
    cfg.providers[0].queue_wait = 1;
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    svc.reload_model_catalog()?;
    assert!(
        timeout(Duration::from_secs(5), negotiating)
            .await???
            .error_for_status()?
            .text()
            .await?
            .contains("ready")
    );
    for pair in [(true, true), (false, true), (true, false)] {
        assert_eq!(calls.try_recv()?, pair);
    }
    let attempts = svc.attempts().1;
    let success = attempts.iter().find(|a| a.status == 200).unwrap();
    assert!(success.queued_ms >= 60);
    assert_eq!(
        (success.tier_asked, success.tier_sent, success.tier_served),
        (Some("fast"), Some("fast"), None)
    );
    assert_eq!(send().await?.status().as_u16(), 429);
    assert!(calls.try_recv().is_err());
    svc.stop().await;
    let mut spans = vec![];
    while let Ok(batch) = traces.try_recv() {
        spans.extend_from_slice(
            batch
                .pointer("/resourceSpans/0/scopeSpans/0/spans")
                .unwrap()
                .as_array()
                .unwrap(),
        );
    }
    let queued: Vec<_> = spans
        .iter()
        .filter(|s| s.to_string().contains("crabforge.queued_ms"))
        .collect();
    assert_eq!(queued.len(), 1);
    let child = queued[0];
    let attr = child["attributes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["key"] == json!("crabforge.queued_ms"))
        .unwrap();
    assert_eq!(
        attr["value"]["intValue"],
        json!(success.queued_ms.to_string())
    );
    let parent = spans
        .iter()
        .find(|s| s["spanId"] == child["parentSpanId"])
        .unwrap();
    let time = |span: &Value, field: &str| span[field].as_str().unwrap().parse::<u64>().unwrap();
    let start = time(child, "startTimeUnixNano");
    let end = time(child, "endTimeUnixNano");
    assert!(start >= time(parent, "startTimeUnixNano") && end <= time(parent, "endTimeUnixNano"));
    assert!(end - start >= success.queued_ms * 1_000_000);
    server.abort();
    Ok(())
}

#[tokio::test]
async fn admission_rechecks_the_issuer_and_child_after_continue() -> Result<()> {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
    };
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"test","models":["a","b"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}],"groups":{"shared":["test/a"]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let issuer = manage(
        root,
        "add",
        "",
        "Parent",
        vec!["group/shared".into()],
        vec![],
    )?;
    let id = issuer["id"].as_str().unwrap();
    manage(root, "issuer", id, "on", vec![], vec![])?;
    let key = keys::issue(
        root,
        Some(id),
        keys::Issue {
            ttl: "1h".into(),
            ..Default::default()
        },
    )?;
    let secret = key["key"].as_str().unwrap();
    let gateway = Service::start(root).await?;
    let body = r#"{"model":"group/shared","messages":[]}"#;
    let start = |token: &str, path: &str, len: usize| {
        let addr = gateway.addr;
        let headers = format!(
            "POST /v1/{path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: {len}\r\nExpect: 100-continue\r\nConnection: close\r\n\r\n"
        );
        async move {
            let mut socket = TcpStream::connect(addr).await?;
            socket.write_all(headers.as_bytes()).await?;
            let mut prelude = [0; 25];
            timeout(Duration::from_secs(5), socket.read_exact(&mut prelude)).await??;
            assert_eq!(&prelude, b"HTTP/1.1 100 Continue\r\n\r\n");
            Ok::<_, anyhow::Error>(socket)
        }
    };
    async fn finish(mut socket: TcpStream, body: &str) -> Result<()> {
        socket.write_all(body.as_bytes()).await?;
        let mut reply = String::new();
        timeout(Duration::from_secs(5), socket.read_to_string(&mut reply)).await??;
        assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");
        Ok(())
    }
    let pending = start(secret, "chat/completions", body.len()).await?;
    manage(root, "models", id, "", vec!["test/b".into()], vec![])?;
    finish(pending, body).await?;
    manage(root, "models", id, "", vec!["group/shared".into()], vec![])?;
    let pending = start(secret, "chat/completions", body.len()).await?;
    let path = root.join("gateway-keys.json");
    let mut keys: Value = nextjson::from_slice(&std::fs::read(&path)?).unwrap();
    let child = keys
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|k| k["id"] == key["id"])
        .unwrap();
    child
        .as_object_mut()
        .unwrap()
        .insert("expires".into(), json!(jiff::Timestamp::now().as_second()));
    std::fs::write(&path, keys.to_string())?;
    finish(pending, body).await?;
    let issue = r#"{"ttl":"1h"}"#;
    let pending = start(
        issuer["key"].as_str().unwrap(),
        "crabforge/keys",
        issue.len(),
    )
    .await?;
    manage(root, "issuer", id, "off", vec![], vec![])?;
    finish(pending, issue).await?;
    gateway.stop().await;
    Ok(())
}

#[tokio::test]
async fn issued_credentials_follow_live_grants_and_have_an_isolated_lifecycle() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"work","models":["a","b"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}},
        {"id":"other","models":["c"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}
    ],"groups":{"team":["work/a","other/c"]}});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &cfg.to_string(),
        "work",
        "work-test-only",
    )?;
    let rows: Value =
        nextjson::from_str(&local_directory(root, false, Some("work".into()), None).await?)
            .unwrap();
    let pin = rows[0]["pin"].as_str().unwrap();
    manage(root, "group-add", "", "Office", vec![], vec![pin.into()])?;
    let parent = manage(
        root,
        "add",
        "",
        "Controller",
        vec!["work/*".into()],
        vec!["@Office".into()],
    )?;
    let id = parent["id"].as_str().unwrap();
    let token = parent["key"].as_str().unwrap();
    let other = manage(root, "add", "", "Other", vec![], vec![])?;
    let other_secret = other["key"].as_str().unwrap();
    manage(
        root,
        "issuer",
        other["id"].as_str().unwrap(),
        "on",
        vec![],
        vec![],
    )?;
    let service = Service::start(root).await?;
    let client = Client::default();
    let base = format!("http://{}/v1", service.addr);
    let issue = |key: &str, request: Value| {
        client
            .post(format!("{base}/magpie/keys"))
            .bearer_auth(key)
            .body(request.to_string())
            .send()
    };
    let get = |key: &str, path: &str| client.get(format!("{base}/{path}")).bearer_auth(key).send();
    let revoke = |key: &str, target: &str| {
        client
            .delete(format!("{base}/crabforge/keys/{target}"))
            .bearer_auth(key)
            .send()
    };
    assert_eq!(
        issue(token, json!({"ttl":"1h"})).await?.status().as_u16(),
        403
    );
    manage(root, "issuer", id, "on", vec![], vec![])?;
    for invalid in [
        json!({}),
        json!({"ttl":"59s"}),
        json!({"ttl":60.5}),
        json!({"ttl":2592001}),
        json!({"ttl":60,"admin":"local"}),
        json!({"ttl":"1h","models":["other/c"]}),
        json!({"ttl":"1h","tokens":0}),
    ] {
        assert_eq!(
            issue(token, invalid.clone()).await?.status().as_u16(),
            400,
            "{invalid}"
        );
    }
    for body in [
        r#"{"ttl":60,"\u0074tl":3600}"#,
        r#"{"ttl":60,"readOnly":true,"readOnly":false}"#,
    ] {
        let response = client
            .post(format!("{base}/crabforge/keys"))
            .bearer_auth(token)
            .body(body)
            .send()
            .await?;
        assert_eq!(response.status().as_u16(), 400);
    }
    assert_eq!(
        client
            .post(format!("{base}/crabforge/keys"))
            .bearer_auth(token)
            .header("sec-fetch-site", "same-origin")
            .body(r#"{"ttl":60}"#)
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    let response = issue(
        token,
        json!({"ttl":60,"name":"Job","models":["work/*"],"accounts":[pin]}),
    )
    .await?;
    assert_eq!(response.status().as_u16(), 201);
    assert_eq!(
        response.headers().get("cache-control").unwrap().to_str()?,
        "no-store"
    );
    let key = data(response).await?;
    let child = key["key"].as_str().unwrap();
    let child_id = key["id"].as_str().unwrap();
    assert_eq!(
        issue(child, json!({"ttl":60})).await?.status().as_u16(),
        403
    );
    assert_eq!(revoke(other_secret, child_id).await?.status().as_u16(), 404);
    assert_eq!(revoke(token, id).await?.status().as_u16(), 404);
    assert_eq!(
        data(get(other_secret, "crabforge/keys").await?).await?["keys"],
        json!([])
    );
    let list = data(get(token, "crabforge/keys").await?).await?;
    assert_eq!(list["keys"][0]["id"], key["id"]);
    assert!(
        !list.to_string().contains(child)
            && !std::fs::read_to_string(root.join("gateway-keys.json"))?.contains(child)
    );
    let models = data(get(child, "models").await?).await?;
    assert!(models.to_string().contains("work/b") && !models.to_string().contains("other/c"));
    manage(root, "routing", id, "fast", vec![], vec![])?;
    manage(root, "tier", id, "fast", vec![], vec![])?;
    manage(
        root,
        "aliases",
        id,
        r#"{"Parent":"work/b"}"#,
        vec![],
        vec![],
    )?;
    let inherited = data(get(child, "magpie/limit").await?).await?;
    assert_eq!(inherited["routing"], json!("fast"));
    assert_eq!(inherited["serviceTier"], json!("follow"));
    assert_eq!(get(child, "models/Parent").await?.status().as_u16(), 404);
    manage(
        root,
        "aliases",
        child_id,
        r#"{"Job":"work/b"}"#,
        vec![],
        vec![],
    )?;
    manage(root, "routing", child_id, "order", vec![], vec![])?;
    manage(root, "models", id, "", vec!["work/a".into()], vec![])?;
    let limits = data(get(child, "crabforge/limit").await?).await?;
    assert_eq!(limits["models"], json!(["work/a"]));
    assert_eq!(limits["routing"], json!("order"));
    assert_eq!(get(child, "models/job").await?.status().as_u16(), 403);
    assert!(
        manage(
            root,
            "aliases",
            child_id,
            r#"{"Job":"work/b"}"#,
            vec![],
            vec![]
        )
        .is_err()
    );
    assert_eq!(
        client
            .post(format!("{base}/chat/completions"))
            .bearer_auth(child)
            .body(r#"{"model":"work/b","messages":[]}"#)
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    manage(root, "accounts", id, "", vec![], vec!["!@Office".into()])?;
    assert_eq!(data(get(child, "models").await?).await?["data"], json!([]));
    manage(root, "accounts", id, "", vec![], vec!["@Office".into()])?;
    manage(root, "off", id, "", vec![], vec![])?;
    assert_eq!(get(child, "models").await?.status().as_u16(), 401);
    manage(root, "on", id, "", vec![], vec![])?;
    let display = data(issue(token, json!({"ttl":"720h","readOnly":true})).await?).await?;
    let display = display["key"].as_str().unwrap();
    let summary = data(get(display, "crabforge/me").await?).await?;
    assert_eq!(summary["readOnly"], json!(true));
    assert_eq!(summary["models"], json!([]));
    get(display, "magpie/limit").await?.error_for_status()?;
    for path in [
        "v1/models",
        "v1/codex/models",
        "v1/models/work/a",
        "api/tags",
        "v1beta/models",
        "v1/videos/job",
        "mcp/crabforge/hub",
        "v1/magpie/mcp",
        "agent/codex/v1/models",
        "v1/crabforge/keys",
    ] {
        let denied = client
            .get(format!("http://{}/{path}", service.addr))
            .bearer_auth(display)
            .header("accept", "text/event-stream")
            .send()
            .await?;
        assert_eq!(denied.status().as_u16(), 403, "{path}");
        assert!(denied.text().await?.contains("gateway_key_read_only"));
    }
    for path in ["v1/responses", "api/chat", "mcp/crabforge/hub"] {
        let denied = client
            .post(format!("http://{}/{path}", service.addr))
            .bearer_auth(display)
            .body("{}")
            .send()
            .await?;
        assert_eq!(denied.status().as_u16(), 403);
        assert!(denied.text().await?.contains("gateway_key_read_only"));
    }
    assert_eq!(revoke(token, child_id).await?.status().as_u16(), 200);
    assert_eq!(get(child, "magpie/limit").await?.status().as_u16(), 401);
    let expired = data(issue(token, json!({"ttl":"1m"})).await?).await?;
    let registry = root.join("gateway-keys.json");
    let mut disk: Value = nextjson::from_slice(&std::fs::read(&registry)?).unwrap();
    let expiry = jiff::Timestamp::now().as_second();
    let record = disk
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| e["id"] == expired["id"])
        .unwrap();
    record
        .as_object_mut()
        .unwrap()
        .insert("expires".into(), json!(expiry));
    std::fs::write(&registry, disk.to_string())?;
    assert_eq!(
        get(expired["key"].as_str().unwrap(), "models")
            .await?
            .status()
            .as_u16(),
        401
    );
    let listing = data(get(token, "magpie/keys").await?).await?;
    assert_eq!(listing["keys"][1]["expired"], json!(true));
    let record = disk.as_array_mut().unwrap().last_mut().unwrap();
    record
        .as_object_mut()
        .unwrap()
        .insert("expires".into(), json!(expiry - 3600));
    std::fs::write(&registry, disk.to_string())?;
    let listing = data(get(token, "magpie/keys").await?).await?;
    assert_eq!(listing["keys"].as_array().unwrap().len(), 1);
    assert!(!std::fs::read_to_string(&registry)?.contains(expired["id"].as_str().unwrap()));
    manage(root, "remove", id, "", vec![], vec![])?;
    assert_eq!(get(display, "models").await?.status().as_u16(), 401);
    service.stop().await;
    Ok(())
}

#[tokio::test]
async fn route_events_resume_across_fallback_and_revoke_an_idle_display() -> Result<()> {
    use crabforge_test_support::server::{Body, Bytes, Incoming, StatusCode};
    use futures_util::{StreamExt, stream};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/v1", listener.local_addr()?);
    config::save(
        root,
        &config::snapshot(root)?,
        &json!({"listen":"127.0.0.1:0",
        "providers":[{"id":"work","models":["first","second"],"endpoints":{"chat":endpoint}}],
        "groups":{"team":["work/first","work/second"]}})
        .to_string(),
    )?;
    let release = Arc::new(Notify::new());
    let gate = release.clone();
    let server = tokio::spawn(serve(listener, Router::new().route("/v1/chat/completions", post(move |Incoming{body,..}| {
        let gate = gate.clone();
        async move {
            let data: Value = nextjson::from_slice(&body).unwrap();
            if data["model"] == json!("first") {
                return (StatusCode::BAD_GATEWAY, [("content-type","text/plain")], Body::from("private-error"));
            }
            let chunks = stream::once(async {Ok::<_,std::convert::Infallible>(Bytes::from_static(b"data: {\"choices\":[{\"delta\":{\"content\":\"private-reply\"}}]}\n\n"))})
                .chain(stream::once(async move {gate.notified().await; Ok(Bytes::from_static(b"data: [DONE]\n\n"))}));
            (StatusCode::OK,[("content-type","text/event-stream")],Body::from_stream(chunks))
        }
    }))));
    let display = manage(root, "add-read-only", "", "private-display", vec![], vec![])?;
    let limited = manage(
        root,
        "add-read-only",
        "",
        "Limited",
        vec!["group/team".into()],
        vec![],
    )?;
    let key = display["key"].as_str().unwrap();
    let svc = Service::start(root).await?;
    let client = Client::default();
    let base = format!("http://{}/v1/magpie/route-events", svc.addr);
    let snapshot = |token: &str| {
        client
            .get(format!("{base}/snapshot"))
            .bearer_auth(token)
            .send()
    };
    assert_eq!(
        snapshot(limited["key"].as_str().unwrap())
            .await?
            .status()
            .as_u16(),
        403
    );
    let initial = data(snapshot(key).await?).await?;
    assert_eq!(initial["routes"], json!([]));
    let rejected = client
        .get(format!("{base}?after=invalid:0"))
        .bearer_auth(key)
        .send()
        .await?;
    assert_eq!(rejected.status().as_u16(), 409);
    assert!(rejected.text().await?.contains("snapshot_required"));
    let mut events = client
        .get(format!(
            "{base}?after={}",
            initial["cursor"].as_str().unwrap()
        ))
        .bearer_auth(key)
        .send()
        .await?
        .error_for_status()?;
    assert_eq!(
        events.headers().get("cache-control").unwrap().to_str()?,
        "no-store"
    );
    assert!(events.chunk().await?.unwrap().starts_with(b":"));
    let call = tokio::spawn(client.post(format!("http://{}/v1/chat/completions",svc.addr))
        .bearer_auth(config::token(root)?).header("user-agent","private-client/1").header("x-magpie-session","private-session")
        .body(json!({"model":"group/team","stream":true,"messages":[{"role":"user","content":"private-prompt"}]}).to_string()).send());
    let read = async |stream: &mut Response, count: usize| -> Result<Vec<Value>> {
        let mut received = Vec::new();
        timeout(Duration::from_secs(5), async {
            let mut wire = Vec::new();
            while received.len() < count {
                let chunk = stream.chunk().await?.expect("route stream closed");
                wire.extend_from_slice(&chunk);
                while let Some(end) = wire.windows(2).position(|w| w == b"\n\n") {
                    let frame = std::str::from_utf8(&wire[..end])?;
                    assert!(!frame.contains("private-"));
                    assert!(!frame.contains(key));
                    let raw = frame
                        .lines()
                        .find_map(|line| line.strip_prefix("data: "))
                        .unwrap();
                    let event: Value = nextjson::from_str(raw).map_err(anyhow::Error::msg)?;
                    assert!(frame.starts_with(&format!(
                        "id: {}\nevent: route\n",
                        event["cursor"].as_str().unwrap()
                    )));
                    received.push(event);
                    wire.drain(..end + 2);
                }
            }
            Ok::<_, anyhow::Error>(())
        })
        .await??;
        Ok(received)
    };
    let start = read(&mut events, 5).await?;
    assert_eq!(
        start
            .iter()
            .map(|e| e["kind"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "request_started",
            "attempt_started",
            "attempt_finished",
            "attempt_started",
            "first_content"
        ]
    );
    assert_eq!(start[2]["route"]["failed"], json!(true));
    assert_eq!(start[4]["route"]["attempt"], json!(2));
    assert_eq!(start[4]["route"]["fallback"], json!(true));
    assert_eq!(start[4]["route"]["phase"], json!("responding"));
    let active = data(snapshot(key).await?).await?;
    assert_eq!(active["active"], json!(1));
    assert_eq!(active["routes"][0], start[4]["route"]);
    let view = data(
        client
            .get(format!("http://{}/v1/magpie/concurrency", svc.addr))
            .bearer_auth(key)
            .send()
            .await?,
    )
    .await?;
    assert_eq!(view["requests"], json!(1));
    assert_eq!(view["data"]["work"]["busy"], json!(1));
    assert_eq!(view["active"][0]["provider"], json!("work"));
    assert!(!view.to_string().contains("private-"));
    drop(events);
    release.notify_one();
    assert!(call.await??.text().await?.contains("private-reply"));
    let mut resumed = client
        .get(format!(
            "http://{}/v1/crabforge/route-events?after=bad",
            svc.addr
        ))
        .bearer_auth(key)
        .header("last-event-id", active["cursor"].as_str().unwrap())
        .send()
        .await?
        .error_for_status()?;
    assert!(resumed.chunk().await?.unwrap().starts_with(b":"));
    let end = read(&mut resumed, 2).await?;
    assert_eq!(end[0]["kind"], json!("attempt_finished"));
    assert_eq!(end[1]["kind"], json!("request_finished"));
    assert_eq!(end[1]["route"]["id"], start[0]["route"]["id"]);
    assert_eq!(end[1]["route"]["failed"], json!(false));
    assert_eq!(end[1]["active"], json!(0));
    manage(
        root,
        "off",
        display["id"].as_str().unwrap(),
        "",
        vec![],
        vec![],
    )?;
    assert!(
        timeout(Duration::from_secs(4), resumed.chunk())
            .await??
            .is_none()
    );
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn shared_slots_span_streams_and_cancelled_or_revoked_waiters_never_dispatch() -> Result<()> {
    use crabforge_test_support::server::{Body, Bytes, Incoming};
    use futures_util::{StreamExt, stream};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/v1", listener.local_addr()?);
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"work","models":["m"],"endpoints":{"chat":endpoint}}],"groups":{"shared":["work/m"]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let (tx, mut upstream) = tokio::sync::mpsc::unbounded_channel();
    let release = Arc::new(Notify::new());
    let gate = release.clone();
    let server = tokio::spawn(serve(
        listener,
        Router::new().route(
            "/v1/chat/completions",
            post(move |Incoming { body, .. }| {
                let gate = gate.clone();
                let tx = tx.clone();
                async move {
                    let data: Value = nextjson::from_slice(&body).unwrap();
                    tx.send(data["messages"][0]["content"].as_str().unwrap().to_owned())
                        .unwrap();
                    let chunks = stream::once(async {
                        Ok::<_, std::convert::Infallible>(Bytes::from_static(
                            b"data: {\"choices\":[{\"delta\":{\"content\":\"live\"}}]}\n\n",
                        ))
                    })
                    .chain(stream::once(async move {
                        gate.notified().await;
                        Ok(Bytes::from_static(b"data: [DONE]\n\n"))
                    }));
                    (
                        [("content-type", "text/event-stream")],
                        Body::from_stream(chunks),
                    )
                }
            }),
        ),
    ));
    let parent = manage(root, "add", "", "Parent", vec![], vec![])?;
    let id = parent["id"].as_str().unwrap();
    for (action, value) in [("issuer", "on"), ("concurrency", "1"), ("sessions", "2")] {
        manage(root, action, id, value, vec![], vec![])?;
    }
    let issue = || {
        keys::issue(
            root,
            Some(id),
            keys::Issue {
                ttl: "1h".into(),
                ..Default::default()
            },
        )
    };
    let first = issue()?;
    let second = issue()?;
    let revoke = issue()?;
    let third = issue()?;
    let svc = Service::start(root).await?;
    let client = Client::default();
    let owner = config::token(root)?;
    let details = data(
        client
            .get(format!("http://{}/v1/crabforge/me", svc.addr))
            .bearer_auth(first["key"].as_str().unwrap())
            .send()
            .await?,
    )
    .await?;
    assert_eq!(details["maxConcurrency"], json!(1));
    assert_eq!(details["maxSessions"], json!(2));
    let send = |key: &Value, session: &str, text: &str| {
        client.post(format!("http://{}/v1/chat/completions",svc.addr))
        .bearer_auth(key["key"].as_str().unwrap()).header("x-magpie-session",session)
        .body(json!({"model":"group/shared","stream":true,"messages":[{"role":"user","content":text}]}).to_string()).send()
    };
    let snapshot = async |token: &str| -> Result<Value> {
        data(
            client
                .get(format!("http://{}/v1/magpie/concurrency", svc.addr))
                .bearer_auth(token)
                .send()
                .await?,
        )
        .await
    };
    let wait = async |requests, waiting| -> Result<Value> {
        timeout(Duration::from_secs(6), async {
            loop {
                let state = snapshot(&owner).await?;
                if state["requests"].as_u64() == Some(requests)
                    && state["waiting"].as_u64() == Some(waiting)
                {
                    return Ok(state);
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await?
    };
    let mut receive = async || -> Result<String> {
        Ok(timeout(Duration::from_secs(5), upstream.recv())
            .await?
            .unwrap())
    };
    let live = tokio::spawn(send(&first, "thread-a", "private prompt"));
    assert_eq!(receive().await?, "private prompt");
    // The test HTTP client performs a blocking send. Close a real socket
    // here so cancellation reaches the server while the request is queued.
    use tokio::io::AsyncWriteExt;
    let mut cancelled = tokio::net::TcpStream::connect(svc.addr).await?;
    let body = r#"{"model":"group/shared","stream":true,"messages":[{"role":"user","content":"cancelled"}]}"#;
    cancelled.write_all(format!("POST /v1/chat/completions HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nx-magpie-session: thread-b\r\nContent-Length: {}\r\n\r\n{body}", svc.addr,second["key"].as_str().unwrap(),body.len()).as_bytes()).await?;
    let state = wait(2, 1).await?;
    assert_eq!(state["object"], json!("concurrency"));
    assert!(crabforge_core::json::equivalent(
        &state["keys"][id],
        &json!({"limit":1,"busy":1,"waiting":1})
    ));
    assert!(crabforge_core::json::equivalent(
        &state["data"]["work"],
        &json!({"limit":0,"busy":1,"waiting":0})
    ));
    assert_eq!(state["active"][0]["provider"], json!("work"));
    assert_eq!(state["active"][1]["phase"], json!("slot"));
    assert!(!state.to_string().contains("private prompt"));
    let mine = snapshot(second["key"].as_str().unwrap()).await?;
    assert_eq!(mine["requests"], json!(1));
    assert_eq!(mine["keys"], json!({}));
    assert_eq!(mine["data"], json!({}));
    assert!(!mine.to_string().contains("thread-"));
    let full = timeout(
        Duration::from_secs(3),
        send(&second, "thread-c", "rejected"),
    )
    .await??;
    assert_eq!(full.status().as_u16(), 429);
    assert_eq!(
        full.headers().get("x-should-retry").unwrap().to_str()?,
        "false"
    );
    assert!(!full.headers().contains_key("retry-after"));
    assert!(full.text().await?.contains("gateway_key_sessions"));
    drop(cancelled);
    wait(1, 0).await?;
    let revoked = tokio::spawn(send(&revoke, "thread-c", "revoked"));
    wait(2, 1).await?;
    let next = tokio::spawn(send(&second, "thread-a", "second"));
    wait(3, 2).await?;
    let last = tokio::spawn(send(&third, "thread-c", "third"));
    wait(4, 3).await?;
    manage(
        root,
        "off",
        revoke["id"].as_str().unwrap(),
        "",
        vec![],
        vec![],
    )?;
    release.notify_one();
    assert!(live.await??.text().await?.contains("[DONE]"));
    assert_eq!(revoked.await??.status().as_u16(), 403);
    assert_eq!(receive().await?, "second");
    wait(2, 1).await?;
    release.notify_one();
    assert!(next.await??.text().await?.contains("[DONE]"));
    assert_eq!(receive().await?, "third");
    release.notify_one();
    assert!(last.await??.text().await?.contains("[DONE]"));
    wait(0, 0).await?;
    assert_eq!(
        send(&first, "thread-b", "new").await?.status().as_u16(),
        429
    );
    assert!(svc.attempts().1.iter().any(|a| a.queued_ms > 0));
    // Increasing the issuer cap wakes the oldest sibling without a new
    // model request. Lowering it leaves both live streams intact.
    let a = tokio::spawn(send(&first, "thread-a", "a"));
    assert_eq!(receive().await?, "a");
    let b = tokio::spawn(send(&second, "thread-c", "b"));
    wait(2, 1).await?;
    manage(root, "concurrency", id, "2", vec![], vec![])?;
    assert_eq!(receive().await?, "b");
    manage(root, "concurrency", id, "1", vec![], vec![])?;
    let c = tokio::spawn(send(&third, "thread-a", "c"));
    let state = wait(3, 1).await?;
    assert_eq!(state["keys"][id]["busy"], json!(2));
    release.notify_one();
    wait(2, 1).await?;
    manage(root, "concurrency", id, "off", vec![], vec![])?;
    assert_eq!(receive().await?, "c");
    release.notify_one();
    wait(1, 0).await?;
    release.notify_one();
    for reply in [a, b, c] {
        assert!(reply.await??.text().await?.contains("[DONE]"));
    }
    wait(0, 0).await?;
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn sibling_calls_share_holds_and_revocation_does_not_cancel_parent_settlement() -> Result<()>
{
    shared_parent_budget("work/m", vec![]).await?;
    shared_parent_budget("group/shared", vec!["work/*".into()]).await
}

async fn shared_parent_budget(route: &str, models: Vec<String>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/v1", listener.local_addr()?);
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"work","models":["m"],"endpoints":{"chat":endpoint}}],"groups":{"shared":["work/m"]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let gate = (entered.clone(), release.clone());
    let upstream = tokio::spawn(serve(listener, Router::new().route("/v1/chat/completions", post(move |_| {
        let (entered,release) = gate.clone();
        async move {
            entered.notify_one();
            release.notified().await;
            ([("content-type","application/json")],r#"{"choices":[{"message":{"role":"assistant","content":"ok"}}],"usage":{"prompt_tokens":7,"completion_tokens":3}}"#)
        }
    }))));
    let parent = manage(root, "add", "", "Controller", vec![], vec![])?;
    let id = parent["id"].as_str().unwrap();
    manage(root, "issuer", id, "on", vec![], vec![])?;
    budget::edit(
        root,
        id,
        "total",
        budget::Options {
            tokens: Some(20),
            models,
            ..Default::default()
        },
    )?;
    let issue = || {
        keys::issue(
            root,
            Some(id),
            keys::Issue {
                ttl: "1h".into(),
                tokens: Some(10),
                ..Default::default()
            },
        )
    };
    let first = issue()?;
    let second = issue()?;
    let svc = Service::start(root).await?;
    let client = Client::default();
    let send = |entry: &Value| {
        client
            .post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(entry["key"].as_str().unwrap())
            .body(
                json!({"model":route,"messages":[{"role":"user","content":"x".repeat(100)}]})
                    .to_string(),
            )
            .send()
    };
    let call = tokio::spawn(send(&first));
    timeout(Duration::from_secs(5), entered.notified()).await?;
    assert_eq!(
        timeout(Duration::from_secs(5), send(&second))
            .await??
            .status()
            .as_u16(),
        429
    );
    manage(
        root,
        "remove",
        first["id"].as_str().unwrap(),
        "",
        vec![],
        vec![],
    )?;
    release.notify_one();
    data(call.await??).await?;
    release.notify_one();
    data(send(&second).await?).await?;
    let status = data(
        client
            .get(format!("http://{}/v1/crabforge/limit", svc.addr))
            .bearer_auth(second["key"].as_str().unwrap())
            .send()
            .await?,
    )
    .await?;
    assert_eq!(status["limits"][0]["usedTokens"], json!(10));
    assert_eq!(status["limits"][1]["usedTokens"], json!(20));
    assert_eq!(status["limits"][1]["reservedTokens"], json!(0));
    assert_eq!(send(&parent).await?.status().as_u16(), 429);
    budget::configure(root, id, "reset", None, None, false)?;
    assert_eq!(send(&second).await?.status().as_u16(), 429);
    svc.stop().await;
    upstream.abort();
    Ok(())
}
