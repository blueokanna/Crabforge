use super::*;
use crate::usage::history;
use crabforge_test_support::server::Json;

use nextjson::Value;

const RESOURCE: &str = "https://1.1.1.1/fixture";
const KEY: &str = "synthetic-deepseek-key";

fn fixture(step: usize, req: Incoming) -> Response {
    let v: Value = nextjson::from_slice(&req.body).unwrap();
    let close = [("connection", "close")];
    assert_eq!(
        req.headers.get("content-length").unwrap().to_str().unwrap(),
        req.body.len().to_string()
    );
    if step % 3 == 1 {
        assert_eq!(req.uri.path(), "/v1/tools/fetch");
        assert_eq!(v, json!({"url":RESOURCE}));
        assert_eq!(
            req.headers.get("authorization").unwrap().to_str().unwrap(),
            format!("Bearer {KEY}")
        );
        assert!(!req.headers.contains_key("x-api-key"));
        let content = if step == 7 {
            "synthetic%252Ddeepseek%252Dkey"
        } else {
            "a山海湖"
        };
        return (close, Json(json!({"title":"Guide","content":content}))).into_response();
    }
    assert_eq!(req.uri.path(), "/anthropic/v1/messages");
    assert_eq!(req.headers.get("x-api-key").unwrap().to_str().unwrap(), KEY);
    assert!(!req.headers.contains_key("authorization"));
    assert_eq!(v["model"], json!("deepseek-flash"));
    let tools = v["tools"].as_array().unwrap();
    assert_eq!(tools.last().unwrap()["name"], json!("web_fetch"));
    assert!(tools.iter().any(|t| t["name"] == json!("web_search")));
    let stream = (3..6).contains(&step);
    if stream {
        assert_eq!(tools[0]["name"], json!("lookup"));
        assert_eq!(v["stream"], json!(true));
    } else {
        assert!(std::str::from_utf8(&req.body).unwrap().contains("1.00e-1"));
    }
    let first = step.is_multiple_of(3);
    let call = json!({"type":"tool_use","id":"internal","name":"web_fetch","input":{"url":RESOURCE,"offset":1,"max_chars":2}});
    let (blocks, reason, input, output) = if first {
        assert_eq!(v["messages"].as_array().unwrap().len(), 1);
        let mut blocks = vec![json!({"type":"text","text":"before"}), call.clone()];
        if step == 6 {
            blocks.push(json!({"type":"tool_use","name":"web_fetch","id":"local","input":{"url":"http://127.0.0.1/private"}}));
        } else if step == 9 {
            blocks.push(json!({"type":"tool_use","name":"lookup","id":"client","input":{}}));
        }
        (blocks, "tool_use", 10, 4)
    } else {
        let messages = v["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 3);
        assert!(crate::json::equivalent(&messages[1]["content"][1], &call));
        let results = messages[2]["content"].as_array().unwrap();
        assert_eq!(results[0]["tool_use_id"], json!("internal"));
        if step == 8 {
            assert_eq!(results.len(), 2);
            assert!(results.iter().all(|r| r["is_error"] == json!(true)));
            assert!(!v.to_string().contains("synthetic"));
        } else {
            let page = results[0]["content"].as_str().unwrap();
            assert!(
                page.contains("山海") && page.contains("offset=3") && !page.contains('湖'),
                "{page}"
            );
        }
        (
            vec![json!({"type":"text","text":"after"})],
            "end_turn",
            40,
            6,
        )
    };
    if !stream {
        return (close,Json(json!({"type":"message","role":"assistant","content":blocks,"stop_reason":reason,"usage":{"input_tokens":input,"output_tokens":output}}))).into_response();
    }
    let mut events = vec![
        json!({"type":"message_start","message":{"id":"round","role":"assistant","usage":{"input_tokens":input}}}),
    ];
    for (i, block) in blocks.iter().enumerate() {
        let mut start = block.clone();
        if i == 1 {
            start
                .as_object_mut()
                .unwrap()
                .insert("input".into(), json!({}));
        }
        events.push(json!({"type":"content_block_start","index":i,"content_block":start}));
        if i == 1 {
            events.push(json!({"type":"content_block_delta","index":i,"delta":{"type":"input_json_delta","partial_json":block["input"].to_string()}}));
        }
        events.push(json!({"type":"content_block_stop","index":i}));
    }
    events.push(json!({"type":"message_delta","delta":{"stop_reason":reason},"usage":{"output_tokens":output}}));
    events.push(json!({"type":"message_stop"}));
    let data = events
        .iter()
        .map(|e| format!("data: {e}\n\n"))
        .collect::<String>();
    (close, [("content-type", "text/event-stream")], data).into_response()
}

fn config(root: &std::path::Path) -> Result<Config> {
    // Use a flat test tariff instead of the weekday DeepSeek peak rate. The
    // normal rate outside a custom window is also 1, including at midnight.
    let cfg = json!({"providers":[{"id":"work","models":["daily"],"model_ids":{"daily":"deepseek-flash"},"nativeFetch":true,"max_concurrency":1,"max_rpm":10,"queue_wait":1,
        "rate_windows":[{"start":"00:00","end":"12:00","rate":1}],
        "endpoints":{"anthropic":"https://api.deepseek.com/anthropic","auth_header":"x-api-key"}}],
        "model_prices":{"work/daily":{"input":1,"output":2}},"model_price_tiers":{"work/daily":[{"above":20,"prices":{"input":2,"output":3}}]}});
    crate::config::save_with_provider_key(
        root,
        &crate::config::snapshot(root)?,
        &cfg.to_string(),
        "work",
        KEY,
    )?;
    crate::config::load(root)
}

const BODY: &str = r#"{"messages":[{"role":"user","content":"page"}],"model":"work/daily","temperature":1.00e-1,"thinking":{"type":"disabled"},"tools":[{"type":"web_search_20250305","name":"web_search"}]}"#;

#[tokio::test]
async fn deepseek_fetch_rounds_keep_the_lane_and_price_each_prompt() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("api.deepseek.com", listener.local_addr()?, None)?;
    let server = tokio::spawn(async move {
        for step in 0..10 {
            let (tcp, _) = listener.accept().await?;
            let routes = Router::new().fallback(post(move |req| async move { fixture(step, req) }));
            serve_io(tls.accept(tcp).await?, Arc::new(routes)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    let dir = tempfile::tempdir()?;
    let history = History::default();
    let mut router = router_with_client(
        config(dir.path())?,
        "owner".to_owned(),
        history.clone(),
        dir.path(),
        client,
    )?;
    let journal = history::Writer::start(dir.path(), "owner", router.served.clone())?;
    Arc::get_mut(&mut router).unwrap().journal = Some(journal.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let gateway = tokio::spawn(crate::service::serve_local(listener, router));
    let client = Client::with_timeout(Duration::from_secs(8));
    let call = |path: &str| {
        client
            .post(format!("http://{addr}/v1/{path}"))
            .bearer_auth("owner")
    };
    for step in 0..4 {
        let response=if step==1 {
            call("responses").body(json!({"model":"work/daily","stream":true,"input":"page","tools":[{"type":"web_search"},{"type":"function","name":"lookup"}]}).to_string())
        }else{call("messages").body(BODY)}.send().await?;
        let status = response.status();
        let answer = response.text().await?;
        assert_eq!(status.as_u16(), 200, "{answer}");
        assert!(
            !answer.contains("internal")
                && !answer.contains("web_fetch")
                && !answer.contains(RESOURCE),
            "{answer}"
        );
        if step == 3 {
            assert!(answer.contains("lookup"));
            continue;
        }
        assert!(
            answer.contains("before") && answer.contains("after"),
            "{answer}"
        );
        if step == 1 {
            assert!(
                answer.contains("response.completed") && answer.contains("\"output_tokens\":10"),
                "{answer}"
            );
        }
        let log = history.lock().unwrap();
        let attempt = log.back().unwrap();
        let t = attempt.tokens.unwrap();
        assert_eq!(
            (t.input, t.output, attempt.page_reads),
            (Some(50), Some(10), 1)
        );
        assert!((t.estimated_usd.unwrap() - 116e-6).abs() < 1e-12);
    }
    assert_eq!(
        call("messages").body(BODY).send().await?.status().as_u16(),
        429
    );
    gateway.abort();
    tokio::time::timeout(Duration::from_secs(8), server).await???;
    journal.flush().await;
    let totals = history::report(dir.path(), 1, "model")?.total;
    assert_eq!(
        (totals.requests, totals.page_reads, totals.tokens.input),
        (4, 3, Some(160))
    );
    assert!((totals.tokens.estimated_usd.unwrap() - 366e-6).abs() < 1e-12);
    // A later price change must still apply the threshold to 10 and 40
    // independently. Pricing a single 50-token prompt here would cost more.
    let mut cfg = crate::config::load(dir.path())?;
    cfg.model_prices.get_mut("work/daily").unwrap().input = 4.;
    crate::config::save(
        dir.path(),
        &crate::config::snapshot(dir.path())?,
        &nextjson::to_string(&cfg).unwrap(),
    )?;
    let repriced = history::report(dir.path(), 1, "model")?.total;
    assert!((repriced.tokens.estimated_usd.unwrap() - 486e-6).abs() < 1e-12);
    Ok(())
}

async fn messages(gw: &Arc<Gateway>, key: &str) -> crate::exchange::Response {
    send_messages(gw, key, Bytes::from_static(BODY.as_bytes())).await
}

async fn send_messages(gw: &Arc<Gateway>, key: &str, body: Bytes) -> crate::exchange::Response {
    let req = crate::exchange::Parts::internal(
        courierust::courierust_http::Method::POST,
        "/v1/messages",
        crate::service::Connection::Local,
    )
    .unwrap()
    .header("x-api-key", key)
    .unwrap()
    .header("content-type", "application/json")
    .unwrap();
    let payload = async { Ok(body) };
    dispatch(gw, (req, payload)).await
}

#[tokio::test]
async fn client_fetch_declarations_keep_ownership_after_tool_promotion() -> Result<()> {
    const NAMES: [&str; 4] = ["WebFetch", "web_fetch", "fetch_url", "read_url"];
    let dir = tempfile::tempdir()?;
    let cfg = config(dir.path())?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("api.deepseek.com", listener.local_addr()?, None)?;
    let gw = router_with_client(
        cfg,
        "owner".to_owned(),
        History::default(),
        dir.path(),
        client,
    )?;
    let server = tokio::spawn(async move {
        for name in NAMES {
            let (tcp, _) = listener.accept().await?;
            let routes = Router::new().route("/anthropic/v1/messages", post(move |req: Incoming| async move {
                let body: Value = nextjson::from_slice(&req.body).unwrap();
                let tools = body["tools"].as_array().unwrap();
                assert_eq!(tools.len(), 2);
                assert_eq!(tools[0]["name"], json!("web_search"));
                assert_eq!(tools[1]["name"], json!(name));
                assert_eq!(tools[1]["description"], json!("client-owned"));
                assert!(!body["messages"].to_string().contains("tool_definition"));
                ([("connection","close")], Json(json!({"content":[{"type":"tool_use","name":name,"id":"client","input":{"url":RESOURCE}}],"stop_reason":"tool_use"})))
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(routes)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    for (i, name) in NAMES.into_iter().enumerate() {
        let definition =
            json!({"name":name,"description":"client-owned","input_schema":{"type":"object"}});
        let card = json!({"type":"tool_definition","definition":definition});
        let history = if i % 2 == 0 {
            json!({"type":"tool_addition","tool":card})
        } else {
            json!({"type":"tool_result","tool_use_id":"id","content":[card]})
        };
        let mut tools = vec![json!({"type":"web_search_20250305","name":"web_search"})];
        if i >= 2 {
            tools.push(definition);
        }
        let raw = json!({"model":"work/daily","thinking":{"type":"enabled"},"tools":tools,
            "messages":[{"role":"user","content":[history,{"type":"text","text":"page"}]}]});
        let response = tokio::time::timeout(
            Duration::from_secs(4),
            send_messages(&gw, "owner", raw.to_string().into()),
        )
        .await?;
        assert_eq!(response.status.as_u16(), 200);
        let answer: Value =
            nextjson::from_slice(&response.into_wire().body.read(usize::MAX).await?).unwrap();
        assert_eq!(answer["content"][0]["name"], json!(name));
        assert_eq!(answer["stop_reason"], json!("tool_use"));
    }
    tokio::time::timeout(Duration::from_secs(4), server).await???;
    let history = gw.history.lock().unwrap();
    assert_eq!(history.len(), 4);
    assert!(history.iter().all(|attempt| attempt.page_reads == 0));
    Ok(())
}

#[tokio::test]
async fn relay_normalizes_deferred_tools_only_after_a_specific_refusal() -> Result<()> {
    const RAW: &str = r#"{"model":"work/daily","temperature":1.00e-1,"tools":[{"name":"ToolSearch","input_schema":{}}],"messages":[{"role":"user","content":[{"type":"tool_result","tool_use_id":"id","content":[{"type":"tool_definition","definition":{"name":"Read","input_schema":{"type":"object"}}}]}]}]}"#;
    let dir = tempfile::tempdir()?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
    let cfg = Config::parse(
        r#"{"providers":[{"id":"work","models":["daily"],"upstream_names":{"daily":"vendor"},"max_rpm":6,"queue_wait":1,"endpoints":{"anthropic":"https://relay.example.org"}}]}"#,
    )?;
    let gw = router_with_client(
        cfg,
        "owner".to_owned(),
        History::default(),
        dir.path(),
        client,
    )?;
    let server = tokio::spawn(async move {
        for step in 0..6 {
            let (tcp, _) = listener.accept().await?;
            let routes=Router::new().route("/v1/messages",post(move |req:Incoming|async move {
                assert_eq!(req.headers.get("content-length").unwrap().to_str().unwrap(),req.body.len().to_string());
                if matches!(step,0|1|3) {
                    assert_eq!(req.body,RAW.replace("work/daily","vendor"));
                } else {
                    let body:Value=nextjson::from_slice(&req.body).unwrap();
                    assert_eq!(body["model"],json!("vendor"));
                    assert_eq!(body["tools"][1]["name"],json!("Read"));
                    assert_eq!(body["messages"][0]["content"][0]["content"][0]["tool_name"],json!("Read"));
                    assert!(std::str::from_utf8(&req.body).unwrap().contains("1.00e-1"));
                }
                let close=[("connection","close")];
                let message=match step {
                    0=>"unknown variant `document`, expected one of `tool_definition`, `text`",
                    1|3=>"messages[0].content: unknown variant `tool_definition`, expected `tool_reference`",
                    2=>"invalid schema",
                    _=>return (close,Json(json!({"content":[{"type":"text","text":"accepted"}],"stop_reason":"end_turn"}))).into_response(),
                };
                (StatusCode::UNPROCESSABLE_ENTITY,close,Json(json!({"error":{"message":message}}))).into_response()
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(routes)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    for (status, marker) in [
        (422, "document"),
        (422, "invalid schema"),
        (200, "accepted"),
        (200, "accepted"),
        (429, ""),
    ] {
        let res = tokio::time::timeout(
            Duration::from_secs(4),
            send_messages(&gw, "owner", Bytes::from_static(RAW.as_bytes())),
        )
        .await?;
        assert_eq!(res.status.as_u16(), status);
        assert!(
            std::str::from_utf8(&res.into_wire().body.read(usize::MAX).await?)?.contains(marker)
        );
    }
    tokio::time::timeout(Duration::from_secs(4), server).await???;
    Ok(())
}

#[tokio::test]
async fn deepseek_partial_streams_settle_before_publishing_failure_or_cancellation() -> Result<()> {
    use crate::usage::BodyError;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = config(root)?;
    let key = keys::manage(root, "add", "", "reader", vec![], vec![])?;
    let id = key["id"].as_str().unwrap();
    keys::budget::edit(
        root,
        id,
        "total",
        keys::budget::Options {
            tokens: Some(10_000),
            ..Default::default()
        },
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("api.deepseek.com", listener.local_addr()?, None)?;
    let mut gw = router_with_client(cfg, "owner".to_owned(), History::default(), root, client)?;
    let journal = history::Writer::start(root, "owner", gw.served.clone())?;
    Arc::get_mut(&mut gw).unwrap().journal = Some(journal.clone());
    let server = tokio::spawn(async move {
        for mode in 0..3 {
            let (tcp, _) = listener.accept().await?;
            let router=Router::new().route("/anthropic/v1/messages",post(move |req:Incoming|async move {
                assert!(std::str::from_utf8(&req.body).unwrap().contains("web_fetch"));
                let mut frames=vec![
                    json!({"type":"message_start","message":{"id":"s","usage":{"input_tokens":10,"output_tokens":1}}}),
                    json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":"visible"}}),
                    json!({"type":"content_block_stop","index":0}),
                    json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"internal","name":"web_fetch","input":{"url":RESOURCE}}}),
                    json!({"type":"content_block_stop","index":1}),
                    json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":4}}),
                ];
                if mode==2 {
                    frames.push(json!({"type":"message_start","message":{"id":"other"}}));
                    frames.push(json!({"type":"message_stop"}));
                }
                let body=frames.into_iter().map(|event|format!("data: {event}\n\n")).collect::<String>();
                ([("connection","close"),("content-type","text/event-stream")],body)
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(listener)
    });
    let query = Bytes::from(BODY.replacen('{', r#"{"stream":true,"#, 1));
    for mode in 0..3 {
        let response = send_messages(&gw, key["key"].as_str().unwrap(), query.clone()).await;
        assert_eq!(response.status.as_u16(), 200);
        let mut body = response.into_wire().body;
        let mut visible = String::new();
        loop {
            let frame = futures_util::StreamExt::next(&mut body)
                .await
                .context("premature clean EOF")?;
            let Ok(frame) = frame else {
                assert_ne!(mode, 0);
                break;
            };
            visible.push_str(std::str::from_utf8(&frame)?);
            if mode == 0 && visible.contains("visible") {
                break;
            }
        }
        drop(body);
        assert!(
            visible.contains("visible")
                && !visible.contains("web_fetch")
                && !visible.contains("message_stop")
        );
        assert_eq!(gw.slots.available_permits(), MAX_IN_FLIGHT);
        assert!(
            gw.lanes
                .view(&Default::default())
                .data
                .values()
                .all(|lane| lane.busy == 0 && lane.waiting == 0)
        );
        gw.key_queue.flush().await;
        let limits = keys::budget::configure(root, id, "list", None, None, false)?;
        assert_eq!(limits["limits"][0]["usedTokens"], json!(11 + 14 * mode));
        assert_eq!(limits["limits"][0]["reservedTokens"], json!(0));
        let log = gw.history.lock().unwrap();
        let attempt = log.back().unwrap();
        assert!(attempt.finished);
        assert_eq!(attempt.page_reads, 0);
        assert_eq!(
            attempt.body_error,
            Some(if mode == 0 {
                BodyError::Cancelled
            } else {
                BodyError::Failed
            })
        );
        let t = attempt
            .tokens
            .with_context(|| format!("missing partial stream usage for mode {mode}"))?;
        assert_eq!(
            (t.input, t.output),
            (Some(10), Some(if mode == 0 { 1 } else { 4 }))
        );
    }
    let listener = tokio::time::timeout(Duration::from_secs(5), server).await???;
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
    journal.flush().await;
    let totals = history::report(root, 1, "model")?.total;
    assert_eq!(
        (totals.requests, totals.tokens.input, totals.tokens.output),
        (3, Some(30), Some(9))
    );
    Ok(())
}

#[tokio::test]
async fn deepseek_fetch_stops_at_issuer_budget_and_preserves_large_first_reply_usage() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = config(root)?;
    let parent = keys::manage(root, "add", "", "issuer", vec![], vec![])?;
    let id = parent["id"].as_str().unwrap();
    keys::manage(root, "issuer", id, "on", vec![], vec![])?;
    keys::budget::edit(
        root,
        id,
        "total",
        keys::budget::Options {
            models: vec!["work/daily".to_string()],
            tokens: Some(14),
            ..Default::default()
        },
    )?;
    let child = keys::issue(
        root,
        Some(id),
        keys::Issue {
            ttl: "1h".into(),
            tokens: Some(500),
            ..Default::default()
        },
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("api.deepseek.com", listener.local_addr()?, None)?;
    let server = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await?;
        let router=Router::new().route("/anthropic/v1/messages",post(|_:Incoming|async {
            let big="x".repeat(520*1024);
            ([("connection","close")],Json(json!({"content":[{"type":"text","text":big},{"type":"tool_use","name":"web_fetch","id":"a","input":{"url":RESOURCE}}],"stop_reason":"tool_use","usage":{"input_tokens":10,"output_tokens":4}})))
        }));
        serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        Ok::<_, anyhow::Error>(listener)
    });
    let gw = router_with_client(cfg, "owner".to_owned(), History::default(), root, client)?;
    let response = messages(&gw, child["key"].as_str().unwrap()).await;
    assert_eq!(response.status.as_u16(), 429);
    let data = response.into_wire().body.read(usize::MAX).await?;
    assert!(std::str::from_utf8(&data)?.contains("gateway_key_limit"));
    let listener = server.await??;
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
    gw.key_queue.flush().await;
    for owner in [id, child["id"].as_str().unwrap()] {
        let view = keys::budget::configure(root, owner, "list", None, None, false)?;
        assert_eq!(view["limits"][0]["usedTokens"], json!(14));
        assert_eq!(view["limits"][0]["reservedTokens"], json!(0));
        assert_eq!(view["limits"][0]["usedCost"].as_f64(), Some(18e-6));
    }
    let log = gw.history.lock().unwrap();
    let attempt = log.back().unwrap();
    assert_eq!(
        (
            attempt.status,
            attempt.tokens.unwrap().input,
            attempt.page_reads
        ),
        (429, Some(10), 0)
    );
    Ok(())
}

#[tokio::test]
async fn continuation_queue_time_reaches_history_and_export_once() -> Result<()> {
    for cancel in [false, true] {
        let dir = tempfile::tempdir()?;
        let mut cfg = config(dir.path())?;
        cfg.providers[0].max_rpm = 2;
        cfg.providers[0].queue_wait = 90;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let (client, tls) = tls_fixture("api.deepseek.com", listener.local_addr()?, None)?;
        let server = tokio::spawn(async move {
            for step in 0..if cancel { 2 } else { 3 } {
                let (tcp, _) = listener.accept().await?;
                let routes =
                    Router::new().fallback(post(move |req| async move { fixture(step, req) }));
                serve_io(tls.accept(tcp).await?, Arc::new(routes)).await;
            }
            Ok::<_, anyhow::Error>(())
        });
        let collector = TcpListener::bind("127.0.0.1:0").await?;
        let exporter = otel::Exporter::loopback(collector.local_addr()?)?;
        let traces = tokio::spawn(async move {
            let (tcp, _) = collector.accept().await?;
            let (tx, mut rx) = tokio::sync::mpsc::channel(1);
            let router = Router::new().route(
                "/v1/traces",
                post(move |req: Incoming| {
                    tx.try_send(req.body).unwrap();
                    async { ([("connection", "close")], "{}") }
                }),
            );
            serve_io(tcp, Arc::new(router)).await;
            let body = rx.recv().await.context("missing trace")?;
            Ok::<Value, anyhow::Error>(nextjson::from_slice(&body).unwrap())
        });
        let mut gw = router_with_client(
            cfg,
            "owner".to_owned(),
            History::default(),
            dir.path(),
            client,
        )?;
        Arc::get_mut(&mut gw).unwrap().exporter = Some(exporter.clone());
        let mut request = Box::pin(messages(&gw, "owner"));
        // Freeze time only while advancing the RPM wait. Keep TLS and the
        // collector on a live clock to avoid automatic timeout advancement.
        tokio::time::timeout(Duration::from_secs(5), async {
            while !gw.lanes.view(&Default::default()).requests.values().any(|(phase,_)| *phase=="rpm") {
                tokio::select! {
                    response=&mut request=>panic!("unexpected answer before RPM wait {}",response.status.as_u16()),
                    _=tokio::time::sleep(Duration::from_millis(1))=>(),
                }
            }
        }).await?;
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(4)).await;
        tokio::time::resume();
        if cancel {
            drop(request);
        } else {
            gw.update_catalog(|config| {
                let mut cfg = config.clone();
                cfg.providers[0].max_rpm = 3;
                Ok(Some(cfg))
            })?;
            let response = tokio::time::timeout(Duration::from_secs(5), request).await?;
            assert_eq!(response.status.as_u16(), 200);
            response.into_wire().body.read(usize::MAX).await?;
        }
        tokio::time::timeout(Duration::from_secs(5), server).await???;
        let queued = {
            let history = gw.history.lock().unwrap();
            assert_eq!(history.len(), 1);
            let row = &history[0];
            assert_eq!(row.status, if cancel { 0 } else { 200 });
            assert!(row.finished);
            assert_eq!(row.page_reads, 1);
            assert!((4000..8000).contains(&row.queued_ms), "{}", row.queued_ms);
            row.queued_ms
        };
        exporter.stop().await;
        assert_eq!(exporter.failures(), 0);
        let batch = tokio::time::timeout(Duration::from_secs(5), traces).await???;
        let spans = batch
            .pointer("/resourceSpans/0/scopeSpans/0/spans")
            .unwrap()
            .as_array()
            .unwrap();
        let waits = spans
            .iter()
            .flat_map(|s| s["attributes"].as_array().unwrap())
            .filter(|a| a["key"].as_str() == Some("crabforge.queued_ms"))
            .map(|a| a["value"]["intValue"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(waits, [queued.to_string()]);
    }
    Ok(())
}

#[tokio::test]
async fn deepseek_fetch_cancellation_and_withdrawal_stop_before_continuation() -> Result<()> {
    for mode in ["withdraw", "rotate", "cancel"] {
        let cancel = mode == "cancel";
        let dir = tempfile::tempdir()?;
        let cfg = config(dir.path())?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let (client, tls) = tls_fixture("api.deepseek.com", listener.local_addr()?, None)?;
        let gw = router_with_client(
            cfg,
            "owner".to_owned(),
            History::default(),
            dir.path(),
            client,
        )?;
        let arrived = Arc::new(tokio::sync::Notify::new());
        let resume = Arc::new(tokio::sync::Notify::new());
        let gate = (arrived.clone(), resume.clone());
        let server = tokio::spawn(async move {
            for step in 0..2 {
                let (tcp, _) = listener.accept().await?;
                let gate = gate.clone();
                let router = Router::new().fallback(post(move |req: Incoming| {
                    let (arrived, resume) = gate.clone();
                    async move {
                        if step == 1 {
                            assert_eq!(req.uri.path(), "/v1/tools/fetch");
                            arrived.notify_one();
                            resume.notified().await;
                        }
                        fixture(step, req)
                    }
                }));
                serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
            }
            Ok::<_, anyhow::Error>(listener)
        });
        let mut request = Box::pin(messages(&gw, "owner"));
        tokio::select! {
            response=&mut request=>panic!("premature answer {}",response.status.as_u16()),
            result=tokio::time::timeout(Duration::from_secs(4),arrived.notified())=>result?,
        }
        if cancel {
            drop(request);
            resume.notify_one();
        } else {
            if mode == "rotate" {
                let root = dir.path();
                let cfg = crate::config::load(root)?;
                crate::config::save_with_provider_key(
                    root,
                    &crate::config::snapshot(root)?,
                    &nextjson::to_string(&cfg).unwrap(),
                    "work",
                    "new-synthetic-key",
                )?;
                gw.update_catalog(|_| Ok(Some(crate::config::load(root)?)))?;
            } else {
                gw.update_catalog(|config| {
                    let mut cfg = config.clone();
                    cfg.providers[0].native_fetch = false;
                    Ok(Some(cfg))
                })?;
            }
            resume.notify_one();
            let response = request.await;
            assert_eq!(response.status.as_u16(), 503);
            response.into_wire().body.read(usize::MAX).await?;
        }
        let listener = tokio::time::timeout(Duration::from_secs(4), server).await???;
        assert!(
            tokio::time::timeout(Duration::from_millis(50), listener.accept())
                .await
                .is_err()
        );
        assert_eq!(gw.slots.available_permits(), MAX_IN_FLIGHT);
        assert!(gw.lanes.view(&Default::default()).data.is_empty());
        let mut permits = Vec::new();
        for _ in 0..8 {
            permits.push(
                tokio::time::timeout(Duration::from_secs(1), mcp::search_permit(&gw)).await??,
            );
        }
        let log = gw.history.lock().unwrap();
        assert_eq!(log.len(), 1);
        let attempt = log.back().unwrap();
        assert_eq!(attempt.status, if cancel { 0 } else { 503 });
        assert_eq!(
            (attempt.tokens.unwrap().output, attempt.page_reads),
            (Some(4), 1)
        );
        assert!(attempt.finished);
    }
    Ok(())
}

#[tokio::test]
async fn deepseek_fetch_refusals_do_not_switch_readers_or_exceed_the_turn_limit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut cfg = config(dir.path())?;
    // Eight model submissions including the last chance to answer, plus
    // twelve actual page reads. The following request must be rate limited.
    cfg.providers[0].max_rpm = 20;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("api.deepseek.com", listener.local_addr()?, None)?;
    let gw = router_with_client(
        cfg,
        "owner".to_owned(),
        History::default(),
        dir.path(),
        client,
    )?;
    let server = tokio::spawn(async move {
        for round in 0..8 {
            let (tcp, _) = listener.accept().await?;
            let router=Router::new().route("/anthropic/v1/messages",post(move |req:Incoming|async move {
                let payload:Value=nextjson::from_slice(&req.body).unwrap();
                let messages=payload["messages"].as_array().unwrap();
                assert_eq!(messages.len(),1+2*round);
                if round>0 {
                    let results=messages.last().unwrap()["content"].as_array().unwrap();
                    assert_eq!(results.len(),2);
                    for (i,result) in results.iter().enumerate() {
                        assert_eq!(result["tool_use_id"],json!(format!("r{}-{i}",round-1)));
                        assert_eq!(result["is_error"],json!(true));
                        let text=result["content"].as_str().unwrap();
                        assert_eq!(text.contains("limit"),round==7);
                        assert!(!text.contains(KEY));
                    }
                }
                let (reason,blocks)=if round==7 {
                    ("end_turn",vec![json!({"type":"text","text":"finished"})])
                } else {
                    ("tool_use",(0..2).map(|i|json!({"type":"tool_use","name":"web_fetch","id":format!("r{round}-{i}"),"input":{"url":RESOURCE}})).collect())
                };
                ([("connection","close")],Json(json!({"content":blocks,"stop_reason":reason,"usage":{"input_tokens":10,"output_tokens":4}})))
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
            if round < 6 {
                for _ in 0..2 {
                    let (tcp, _) = listener.accept().await?;
                    let pages = Router::new().route(
                        "/v1/tools/fetch",
                        post(|req: Incoming| async move {
                            assert_eq!(
                                req.headers.get("authorization").unwrap().to_str().unwrap(),
                                format!("Bearer {KEY}")
                            );
                            (StatusCode::FORBIDDEN, [("connection", "close")], KEY)
                        }),
                    );
                    serve_io(tls.accept(tcp).await?, Arc::new(pages)).await;
                }
            }
        }
        Ok::<_, anyhow::Error>(())
    });
    let answer = tokio::time::timeout(Duration::from_secs(8), messages(&gw, "owner")).await?;
    assert_eq!(answer.status.as_u16(), 200);
    let body = answer.into_wire().body.read(usize::MAX).await?;
    let v: Value = nextjson::from_slice(&body).unwrap();
    assert_eq!(v["content"], json!([{"type":"text","text":"finished"}]));
    assert_eq!(v["usage"]["output_tokens"], json!(32));
    tokio::time::timeout(Duration::from_secs(3), server).await???;
    assert_eq!(messages(&gw, "owner").await.status.as_u16(), 429);
    let log = gw.history.lock().unwrap();
    let attempt = log.front().unwrap();
    assert_eq!(
        (attempt.page_reads, attempt.tokens.unwrap().input),
        (12, Some(80))
    );
    Ok(())
}
