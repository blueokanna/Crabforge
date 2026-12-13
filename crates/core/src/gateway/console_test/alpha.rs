use super::*;
use crate::config;
use crabforge_test_support::server::Json;

use nextjson::Value;

const KEY: &str = "synthetic-relay-key";

async fn call(
    gw: &Arc<Gateway>,
    path: &str,
    key: &str,
    body: impl Into<Bytes>,
) -> Result<(u16, Value)> {
    let (status, bytes) = raw_call(gw, path, key, body, None).await?;
    Ok((
        status,
        crate::json::bounded_value(&bytes).context("missing JSON reply")?,
    ))
}

pub(super) async fn raw_call(
    gw: &Arc<Gateway>,
    path: &str,
    key: &str,
    body: impl Into<Bytes>,
    pin: Option<&str>,
) -> Result<(u16, Bytes)> {
    let body = body.into();
    let mut req = crate::exchange::Parts::internal(
        courierust::courierust_http::Method::POST,
        path,
        crate::service::Connection::Local,
    )?
    .header("host", "127.0.0.1")?
    .header("authorization", format!("Bearer {key}"))?
    .header("originator", "codex_cli_rs")?
    .header("session_id", "turn")?
    .header("x-openai-actor-authorization", "local-only")?
    .header("content-type", "application/json")?;
    if let Some(pin) = pin {
        req = req.header("x-crabforge-account", pin)?;
    }

    let payload = async { Ok(body) };
    let res = tokio::time::timeout(Duration::from_secs(6), dispatch(gw, (req, payload))).await?;
    let status = res.status.as_u16();
    let bytes = res.into_wire().body.read(usize::MAX).await?;
    Ok((status, bytes))
}

const OPAQUE_REPLY: &str = r#"{ "encrypted_output":"op\u0061que", "out\u0070ut" :  "QUERY" ,"results":[{"ref_id":"r","rank":1.000e-09}], "opaque":18446744073709551615 }"#;

fn fixture(step: usize, req: Incoming) -> Response {
    assert_eq!(
        req.headers.get("content-length").unwrap().to_str().unwrap(),
        req.body.len().to_string()
    );
    assert!(!req.headers.contains_key("x-openai-actor-authorization"));
    let body: Value = nextjson::from_slice(&req.body).unwrap();
    let close = [("connection", "close")];
    if matches!(step, 0 | 1 | 4 | 5 | 6 | 8) {
        assert_eq!(req.uri.path(), "/relay/v1/alpha/search");
        assert_eq!(
            req.headers.get("authorization").unwrap().to_str().unwrap(),
            format!("Bearer {KEY}")
        );
        assert_eq!(
            req.headers.get("originator").unwrap().to_str().unwrap(),
            "codex_cli_rs"
        );
        assert_eq!(
            req.headers.get("session_id").unwrap().to_str().unwrap(),
            "turn"
        );
        assert_eq!(body["model"], json!("upstream"));
        match step {
            0 => {
                let masked = body
                    .pointer("/commands/search_query/0/q")
                    .unwrap()
                    .as_str()
                    .unwrap();
                assert!(masked.contains("⟦cf_") && !masked.contains("person@example.org"));
                assert_eq!(
                    body.pointer("/settings/external_web_access"),
                    Some(&json!(false))
                );
                return (close, OPAQUE_REPLY.replace("QUERY", masked)).into_response();
            }
            4 => {
                return (close, Json(json!({"output":"synthetic%252Drelay%252Dkey"})))
                    .into_response();
            }
            5 => {
                return (
                    close,
                    r#"{"output":"ignored","results":[{"url":"hidden","\u0075rl":"public"}]}"#,
                )
                    .into_response();
            }
            6 => {
                assert!(std::str::from_utf8(&req.body).unwrap().contains("1.00e-1"));
                return (
                    close,
                    Json(json!({"output":"opened","encrypted_output":null})),
                )
                    .into_response();
            }
            8 => return (close, r#"{"output":"hidden","out\u0070ut":"public"}"#).into_response(),
            _ => return (StatusCode::BAD_REQUEST, close, KEY).into_response(),
        }
    }
    assert_eq!(req.uri.path(), "/managed/v1/responses");
    assert!(!req.headers.contains_key("authorization"));
    assert_eq!(body["model"], json!("small"));
    let input = body["input"].as_str().unwrap();
    if step == 2 {
        assert_eq!(input, "guide (site:docs.example.org)");
        assert_eq!(
            body.pointer("/tools/0/filters/allowed_domains"),
            Some(&json!(["docs.example.org"]))
        );
    } else if step == 3 {
        assert_eq!(input, "preview");
        assert!(body["instructions"].as_str().unwrap().contains("images"));
    } else {
        assert_eq!(step, 7);
        assert_eq!(input, "local first");
    }
    (close,Json(json!({"status":"completed","output":[{"type":"web_search_call","status":"completed","action":{"type":"search","sources":[{"url":"https://docs.example.org/guide"},{"url":"https://other.test/page"}]}},{"type":"message","content":[{"type":"output_text","text":"sources"}]}],"usage":{"input_tokens":2,"output_tokens":1}}))).into_response()
}

#[tokio::test]
async fn codex_web_run_rechecks_the_relay_and_saved_switch_before_publication() -> Result<()> {
    for mode in [
        "relay",
        "relay-limit",
        "switch",
        "relay-toggle",
        "managed-toggle",
        "managed",
        "managed-limit",
    ] {
        let managed = mode.starts_with("managed");
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let cfg = json!({"web_search":"relay/daily","search_all":mode == "managed-toggle","providers":[{"id":"relay","models":["daily"],"max_concurrency":1,
            "searches":true,"endpoints":{"responses":"https://relay.example.org/v1"}},
            {"id":"local","models":["chat"],"endpoints":{"chat":"https://relay.example.org/local"}},
            {"id":"extra","models":["mini"],"searches":true,"endpoints":{"responses":"https://relay.example.org/extra"}}]});
        config::save_with_provider_key(
            root,
            &config::snapshot(root)?,
            &cfg.to_string(),
            "relay",
            KEY,
        )?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
        let gw = router_with_client(
            config::load(root)?,
            "owner".to_owned(),
            Default::default(),
            root,
            client,
        )?;
        let arrived = Arc::new(tokio::sync::Notify::new());
        let resume = Arc::new(tokio::sync::Notify::new());
        let gate = (arrived.clone(), resume.clone());
        let server = tokio::spawn(async move {
            let (tcp, _) = listener.accept().await?;
            let router = Router::new().route(
                if managed { "/v1/responses" } else { "/v1/alpha/search" },
                post(move |_: Incoming| {
                    let (arrived, resume) = gate.clone();
                    async move {
                        arrived.notify_one();
                        resume.notified().await;
                        let close = [("connection", "close")];
                        if mode.ends_with("-limit") {
                            return (StatusCode::TOO_MANY_REQUESTS, close, "withdrawn reply").into_response();
                        }
                        let reply = if managed {
                            json!({"output":[{"type":"web_search_call","status":"completed","action":{"sources":[{"url":"https://docs.example.org/withdrawn","title":"withdrawn reply"}]}}]})
                        } else {
                            json!({"output":"withdrawn reply"})
                        };
                        (close, Json(reply)).into_response()
                    }
                }),
            );
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
            Ok::<_, anyhow::Error>(listener)
        });
        let request = call(
            &gw,
            "/v1/alpha/search",
            "owner",
            json!({"model":if managed && mode != "managed-toggle" { "local/chat" } else { "relay/daily" },"commands":{"search_query":[{"q":"test"}]}}).to_string(),
        );
        tokio::pin!(request);
        tokio::select! {
            reply=&mut request=>panic!("unexpected early reply {reply:?}"),
            _=arrived.notified()=>(),
        }
        if mode.ends_with("-toggle") {
            let mut next = config::load(root)?;
            next.search_all = !next.search_all;
            config::save(root, &config::snapshot(root)?, &next.to_json()?)?;
        } else if mode != "switch" {
            gw.update_catalog(|before| {
                let mut next = before.clone();
                next.providers[0].searches = false;
                Ok(Some(next))
            })?;
        } else {
            let mut next = config::load(root)?;
            next.web_search = "off".into();
            config::save(root, &config::snapshot(root)?, &next.to_json()?)?;
        }
        resume.notify_one();
        let (status, answer) = request.await?;
        assert_eq!(status, 403, "{answer}");
        assert!(!answer.to_string().contains("withdrawn reply"));
        let listener = tokio::time::timeout(Duration::from_secs(5), server).await???;
        assert!(
            tokio::time::timeout(Duration::from_millis(50), listener.accept())
                .await
                .is_err()
        );
        assert!(gw.lanes.view(&Default::default()).data.is_empty());
        assert_eq!(gw.slots.available_permits(), MAX_IN_FLIGHT);
        assert_eq!(gw.history.lock().unwrap().len(), 1);
    }
    Ok(())
}

#[tokio::test]
async fn codex_web_run_overrides_only_eligible_live_relay_queries() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = json!({"web_search":"managed/small","search_all":true,
        "providers":[{"id":"relay","models":["daily"],"searches":true,"endpoints":{"responses":"https://relay.example.org/v1"}},
        {"id":"managed","models":["small"],"endpoints":{"responses":"https://relay.example.org/managed/v1"}}],
        "groups":{"daily":["relay/daily","managed/small"]}});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &cfg.to_string(),
        "relay",
        KEY,
    )?;
    let limited = keys::manage(
        root,
        "add",
        "",
        "Limited",
        vec!["relay/daily".into()],
        vec![],
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
    let gw = router_with_client(
        config::load(root)?,
        "owner".to_owned(),
        Default::default(),
        root,
        client,
    )?;
    let cases = [
        "group",
        "failure",
        "cached",
        "index",
        "open",
        "open-failure",
        "pin",
        "restricted",
        "disabled",
    ];
    let server = tokio::spawn(async move {
        for case in cases {
            let (tcp, _) = listener.accept().await?;
            let router = Router::new().fallback(post(move |req: Incoming| async move {
                let close = [("connection", "close")];
                let body = crate::json::bounded_value(&req.body).unwrap();
                if matches!(case, "group" | "failure") {
                    assert_eq!(req.uri.path(), "/managed/v1/responses");
                    assert!(!req.headers.contains_key("authorization"));
                    assert_eq!(body["input"], json!("lookup"));
                    let instructions = body["instructions"].as_str().unwrap();
                    assert!(instructions.contains("last 7 days") && instructions.contains("short summary"));
                    assert_eq!(body.pointer("/tools/0/search_context_size"), Some(&json!("medium")));
                    if case == "failure" {
                        return (StatusCode::BAD_GATEWAY, close, "failed").into_response();
                    }
                    return (close,Json(json!({"output":[{"type":"web_search_call","status":"completed","action":{"sources":[{"url":"https://docs.example.org/managed"}]}}]}))).into_response();
                }
                assert_eq!(req.uri.path(), "/v1/alpha/search");
                assert_eq!(req.headers.get("authorization").unwrap().to_str().unwrap(), format!("Bearer {KEY}"));
                assert_eq!(body["model"], json!("daily"));
                assert_eq!(body.pointer("/commands/search_query/0/q"), Some(&json!("lookup")));
                assert_eq!(body.pointer("/commands/response_length"),Some(&json!("short")));
                assert_eq!(body.pointer("/commands/search_query/0/recency"),Some(&json!(7)));
                if case == "open-failure" {
                    assert_eq!(body.pointer("/commands/open/0/ref_id"), Some(&json!("old")));
                    return (StatusCode::BAD_GATEWAY, close, "failed").into_response();
                }
                (close,Json(json!({"output":"native", "encrypted_output":"opaque"}))).into_response()
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(listener)
    });
    let pin = accounts::key_id(&gw, KEY);
    for case in cases {
        let expected = match case {
            "group" => "docs.example.org/managed",
            "failure" => "unavailable",
            "open-failure" => "only supports",
            _ => "native",
        };
        let mode = match case {
            "cached" => json!(false),
            "index" => json!({"type":"index"}),
            _ => json!(true),
        };
        let open = if case.starts_with("open") {
            json!([{"ref_id":"old"}])
        } else {
            json!([])
        };
        let commands = json!({"search_query":[{"q":"lookup","recency":7}], "response_length":"short", "open":open, "click":null});
        let model = if case == "group" {
            "group/daily"
        } else {
            "relay/daily"
        };
        let body =
            json!({"model":model,"commands":commands,"settings":{"external_web_access":mode}});
        let key = if case == "restricted" {
            limited["key"].as_str().unwrap()
        } else {
            "owner"
        };
        if case == "disabled" {
            let mut next = config::load(root)?;
            next.search_all = false;
            config::save(root, &config::snapshot(root)?, &next.to_json()?)?;
        }
        let (status, bytes) = raw_call(
            &gw,
            "/alpha/search",
            key,
            body.to_string(),
            (case == "pin").then_some(pin.as_str()),
        )
        .await?;
        let reply = crate::json::bounded_value(&bytes).context("expected a JSON reply")?;
        assert_eq!(status, 200, "{case}: {reply}");
        assert!(
            reply["output"].as_str().unwrap().contains(expected),
            "{case}: {reply}"
        );
        assert_eq!(reply["encrypted_output"].is_null(), expected != "native");
    }
    let listener = tokio::time::timeout(Duration::from_secs(5), server).await???;
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
    assert_eq!(gw.history.lock().unwrap().len(), cases.len());
    Ok(())
}

#[tokio::test]
async fn codex_web_run_obeys_live_mode_grants_and_group_precedence() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = json!({"mcp_router":false,"web_search":"managed/small","redact_requests":true,"restore_redactions":true,
        "providers":[{"id":"relay","models":["daily"],"upstream_names":{"daily":"upstream"},"searches":true,"max_rpm":6,"queue_wait":1,"endpoints":{"responses":"https://relay.example.org/relay/v1"}},
        {"id":"managed","models":["small"],"endpoints":{"responses":"https://relay.example.org/managed/v1"}}],
        "groups":{"local":["managed/small","relay/daily"],"remote":["relay/daily","managed/small"]}});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &cfg.to_string(),
        "relay",
        KEY,
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
    let gw = router_with_client(
        config::load(root)?,
        "owner".to_string(),
        Default::default(),
        root,
        client,
    )?;
    let server = tokio::spawn(async move {
        for step in 0..9 {
            let (tcp, _) = listener.accept().await?;
            let routes = Router::new()
                .fallback(post(move |req: Incoming| async move { fixture(step, req) }));
            serve_io(tls.accept(tcp).await?, Arc::new(routes)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    let issue = |name: &str, tool: &str| {
        keys::manage_scoped(
            root,
            "add",
            "",
            name,
            keys::Scope {
                models: vec!["relay/daily".into()],
                mcp: vec![format!("crabforge:web-search/{tool}")],
                ..Default::default()
            },
            None,
        )
    };
    let allowed = issue("Research", "web_search")?;
    let reader = issue("Reader", "web_fetch")?;
    keys::manage(
        root,
        "aliases",
        allowed["id"].as_str().unwrap(),
        r#"{"Guide":"relay/daily"}"#,
        vec![],
        vec![],
    )?;
    let key = allowed["key"].as_str().unwrap();
    let path = "/v1/alpha/search";
    let cached=json!({"model":"relay/daily","commands":{"search_query":[{"q":"person@example.org"}]},"settings":{"external_web_access":false}}).to_string();
    assert_eq!(
        call(&gw, path, reader["key"].as_str().unwrap(), cached.clone())
            .await?
            .0,
        403
    );
    assert_eq!(
        call(&gw, path, key, r#"{"model":"managed/small"}"#)
            .await?
            .0,
        403
    );
    for invalid in [
        r#"{}"#,
        r#"{"model":"relay/daily","model":"managed/small"}"#,
        r#"{"model":"relay/daily","commands":{"search_query":"not an array"}}"#,
        r#"{"model":"relay/daily","commands":{"search_query":[{"q":"test","recency":-1}]}}"#,
        r#"{"model":"relay/daily","commands":{"image_query":[{"q":"test","recency":1.5}]}}"#,
        r#"{"model":"relay/daily","commands":{"search_query":[{"q":"test"}],"response_length":"all"}}"#,
        r#"{"model":"relay/daily","settings":{"external_web_access":"false"}}"#,
        r#"{"model":"relay/daily","settings":{"external_web_access":false,"external_web_\u0061ccess":true}}"#,
        r#"{"model":"relay/daily","commands":{"search_query":[{"q":"hidden","\u0071":"second"}]}}"#,
    ] {
        assert_eq!(call(&gw, path, key, invalid).await?.0, 400);
    }
    let (status, reply) = raw_call(
        &gw,
        "/agent/codex/v1/alpha/search",
        key,
        cached.replace("relay/daily", "guide"),
        None,
    )
    .await?;
    assert_eq!(status, 200, "{reply:?}");
    assert_eq!(reply, OPAQUE_REPLY.replace("QUERY", "person@example.org"));
    let live = json!({"model":"group/remote","commands":{"search_query":[{"q":"guide","domains":["docs.example.org"]}],"image_query":[{"q":"preview"}]}});
    let (status, reply) = call(&gw, "/alpha/search", "owner", live.to_string()).await?;
    assert_eq!(status, 200, "{reply}");
    let answer = reply["output"].as_str().unwrap();
    assert!(answer.contains("Search 2") && !answer.contains(KEY));
    assert_eq!(answer.matches("https://docs.example.org/guide").count(), 2);
    assert_eq!(answer.matches("https://other.test/page").count(), 1);
    for mode in [json!(false), json!({"type":"index"})] {
        let body = json!({"model":"relay/daily","commands":{"search_query":[{"q":"cached"}]},"settings":{"external_web_access":mode}});
        let (status, v) = call(&gw, path, "owner", body.to_string()).await?;
        assert_eq!(status, 200);
        assert!(v["output"].as_str().unwrap().contains("No live search"));
    }
    let page = r#"{"model":"relay/daily","commands":{"open":[{"ref_id":"ref"}]},"extra":1.00e-1}"#;
    let (_, reply) = call(&gw, path, key, page).await?;
    assert_eq!(reply["output"], json!("opened"));
    let local = json!({"model":"group/local","commands":{"search_query":[{"q":"local first"}]}});
    let (_, reply) = call(&gw, path, "owner", local.to_string()).await?;
    assert!(
        reply["output"]
            .as_str()
            .unwrap()
            .contains("docs.example.org")
    );
    for _ in 0..2 {
        let (_, reply) = call(&gw, path, key, cached.clone()).await?;
        assert!(reply["output"].as_str().unwrap().contains("No live search"));
    }
    tokio::time::timeout(Duration::from_secs(5), server).await???;
    let history = gw.history.lock().unwrap();
    assert_eq!(history.len(), 9);
    assert_eq!(
        history
            .iter()
            .filter(|a| a.provider == "relay" && a.tokens.is_none())
            .count(),
        6
    );
    assert_eq!(
        history
            .iter()
            .filter(|a| a.provider == "managed" && a.web_searches == 1)
            .count(),
        3
    );
    Ok(())
}

#[tokio::test]
async fn codex_web_run_uses_only_the_current_plans_allowance_then_distinct_authorized_providers()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut providers = vec![
        json!({"id":"plan","models":["daily"],"endpoints":{"responses":"https://api.kimi.ai/coding/v1"}}),
        json!({"id":"other","models":["chat"],"endpoints":{"chat":"https://api.kimi.ai/other"}}),
        json!({"id":"relay","models":["mini"],"searches":true,"endpoints":{"responses":"https://api.kimi.ai/relay"}}),
    ];
    for id in ["one", "excluded", "two", "three", "four"] {
        providers.push(json!({"id":id,"models":["mini","large"],"model_ids":{"mini":"gpt-5-mini","large":"gpt-5"},"endpoints":{"responses":format!("https://api.openai.com/{id}")}}));
    }
    let cfg = json!({"providers":providers,"web_search":"auto","redact_requests":true,"restore_redactions":true,"groups":{"work":["plan/daily","one/mini"]}});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &cfg.to_string(),
        "plan",
        KEY,
    )?;
    let issued = keys::manage(
        root,
        "add",
        "",
        "Team",
        [
            "group/work",
            "other/chat",
            "relay/*",
            "one/*",
            "two/*",
            "three/*",
            "four/*",
        ]
        .map(String::from)
        .into(),
        vec![],
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_hosts(
        &["api.kimi.ai", "api.openai.com"],
        listener.local_addr()?,
        None,
    )?;
    let gw = router_with_client(
        config::load(root)?,
        "owner".to_owned(),
        Default::default(),
        root,
        client,
    )?;
    let server = tokio::spawn(async move {
        for (i, expected) in [
            "/coding/v1/search",
            "/coding/v1/search",
            "/one/responses",
            "/two/responses",
            "/three/responses",
            "/one/responses",
            "/two/responses",
            "/three/responses",
        ]
        .into_iter()
        .enumerate()
        {
            let (tcp, _) = listener.accept().await?;
            let router=Router::new().fallback(post(move |req:Incoming| async move {
                assert_eq!(req.uri.path(),expected);
                let body=crate::json::bounded_value(&req.body).unwrap();
                assert!(!body.to_string().contains("name@example.org"));
                let close=[("connection","close")];
                if i<2 {
                    assert_eq!(req.headers.get("authorization").unwrap().to_str().unwrap(),format!("Bearer {KEY}"));
                    assert!(body["text_query"].as_str().unwrap().contains("⟦cf_"));
                    if i==0 {
                        return (close,Json(json!({"search_results":[{"url":"https://docs.example.org/plan","title":body["text_query"]}]}))).into_response();
                    }
                    return (StatusCode::TOO_MANY_REQUESTS,close,[("retry-after","60")],KEY).into_response();
                }
                assert!(!req.headers.contains_key("authorization"));
                assert_eq!(body["model"],json!("gpt-5-mini"));
                if expected=="/two/responses" {return (StatusCode::BAD_REQUEST,close,"failed").into_response();}
                let sources=if i==4 {json!([{"url":"https://docs.example.org/third"}])} else {json!([])};
                (close,Json(json!({"status":"completed","output":[{"type":"web_search_call","status":"completed","action":{"type":"search","sources":sources}}]}))).into_response()
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(listener)
    });
    let pin = accounts::key_id(&gw, KEY);
    let wrong = format!("plan/{}", accounts::key_id(&gw, "wrong-account"));
    for (model, account, expected) in [
        (
            "group/work",
            Some(wrong.as_str()),
            "unavailable on the selected account",
        ),
        ("group/work", Some(pin.as_str()), "name@example.org"),
        ("group/work", None, "docs.example.org/third"),
        (
            "group/work",
            Some(pin.as_str()),
            "unavailable on the selected account",
        ),
        ("other/chat", None, "No matching sources"),
    ] {
        let body =
            json!({"model":model,"commands":{"search_query":[{"q":"find name@example.org"}]}});
        let (status, bytes) = raw_call(
            &gw,
            "/alpha/search",
            issued["key"].as_str().unwrap(),
            body.to_string(),
            account,
        )
        .await?;
        let reply = crate::json::bounded_value(&bytes).context("expected a JSON reply")?;
        assert_eq!(status, 200, "{reply}");
        assert!(
            reply["output"].as_str().unwrap().contains(expected),
            "{reply}"
        );
        assert!(!reply.to_string().contains(KEY));
    }
    let listener = tokio::time::timeout(Duration::from_secs(4), server).await???;
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
    assert_eq!(gw.history.lock().unwrap().len(), 8);
    assert!(gw.rate_limits[0].active("daily").is_none());
    Ok(())
}

#[tokio::test]
async fn codex_web_run_glm_honors_cached_mode_explicit_search_and_retry_after() -> Result<()> {
    use crabforge_test_support::server::any;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = json!({"providers":[
        {"id":"coding","models":["main","secondary"],"max_concurrency":1,
        "endpoints":{"chat":"https://api.z.ai/api/coding/paas/v4","responses":"https://api.z.ai/api/v1"}},
        {"id":"chosen","models":["small"],"endpoints":{"responses":"https://api.z.ai/chosen"}}
    ]});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &cfg.to_string(),
        "coding",
        KEY,
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("api.z.ai", listener.local_addr()?, None)?;
    let gw = router_with_client(
        config::load(root)?,
        "owner".to_owned(),
        Default::default(),
        root,
        client,
    )?;
    let server = tokio::spawn(async move {
        for step in 0..9 {
            let (tcp, _) = listener.accept().await?;
            let router=Router::new().fallback(any(move |req:Incoming| async move {
                let close=[("connection","close")];
                if step==8 {
                    assert_eq!(req.uri.path(),"/chosen/responses");
                    assert!(!req.headers.contains_key("authorization"));
                    return (close,Json(json!({"output":[{"type":"web_search_call","status":"completed","action":{"sources":[{"url":"https://chosen.example.org/page"}]}}]}))).into_response();
                }
                assert_eq!(req.uri.path(),"/api/mcp/web_search_prime/mcp");
                assert_eq!(req.headers.get("authorization").unwrap().to_str().unwrap(),format!("Bearer {KEY}"));
                if step==3 || step==7 {
                    assert!(req.body.is_empty());
                    assert_eq!(req.headers.get("mcp-session-id").unwrap().to_str().unwrap(),"synthetic-session");
                    return (StatusCode::NO_CONTENT,close).into_response();
                }
                let body=crate::json::bounded_value(&req.body).unwrap();
                match step {
                    0 | 4 => {
                        assert_eq!(body["method"],json!("initialize"));
                        (close,[("mcp-session-id","synthetic-session")],Json(json!({"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}}}}))).into_response()
                    }
                    1 | 5 => {
                        assert_eq!(body["method"],json!("notifications/initialized"));
                        (StatusCode::ACCEPTED,close).into_response()
                    }
                    2 => {
                        assert_eq!(body["params"]["name"],json!("web_search_prime"));
                        assert_eq!(body["params"]["arguments"]["search_query"],json!("lookup"));
                        let hits=json!([{"url":"https://docs.example.org/glm"}]);
                        (close,Json(json!({"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":hits.to_string()}]}}))).into_response()
                    }
                    6 => {
                        assert_eq!(body["params"]["name"],json!("web_search_prime"));
                        (StatusCode::TOO_MANY_REQUESTS,close,[("retry-after","120")],KEY).into_response()
                    }
                    _ => unreachable!(),
                }
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(listener)
    });
    let pin = accounts::key_id(&gw, KEY);
    for (model, mode, account, expected) in [
        ("main", json!(false), None, "No live search"),
        ("main", json!({"type":"indexed"}), None, "No live search"),
        (
            "main",
            json!(true),
            Some(pin.as_str()),
            "docs.example.org/glm",
        ),
        (
            "main",
            json!(true),
            Some(pin.as_str()),
            "unavailable on the selected account",
        ),
        (
            "secondary",
            json!(true),
            Some(pin.as_str()),
            "unavailable on the selected account",
        ),
        ("secondary", json!(true), None, "chosen.example.org/page"),
    ] {
        if account.is_none() && mode == json!(true) {
            let mut next = config::load(root)?;
            next.web_search = "chosen/small".into();
            config::write_settings(root, &next)?;
        }
        let body = json!({"model":format!("coding/{model}"),"commands":{"search_query":[{"q":"lookup"}]},"settings":{"external_web_access":mode}});
        let (status, reply) =
            raw_call(&gw, "/alpha/search", "owner", body.to_string(), account).await?;
        let text = std::str::from_utf8(&reply)?;
        assert_eq!(status, 200, "{text}");
        assert!(text.contains(expected) && !text.contains(KEY), "{text}");
    }
    let listener = tokio::time::timeout(Duration::from_secs(3), server).await???;
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
    assert_eq!(gw.history.lock().unwrap().len(), 9);
    Ok(())
}

#[tokio::test]
async fn codex_web_run_only_uses_named_alternatives_and_rechecks_both_groups() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = config::Config::parse(&json!({
        "providers":[
            {"id":"local","models":["a","b"],"endpoints":{"chat":"https://relay.example.org/local"}},
            {"id":"first","models":["mini"],"searches":true,"endpoints":{"responses":"https://relay.example.org/first"}},
            {"id":"denied","models":["m"],"endpoints":{"responses":"https://relay.example.org/denied"}},
            {"id":"second","models":["a","b"],"max_concurrency":1,"queue_wait":5,"endpoints":{"responses":"https://relay.example.org/second"}}
        ],
        "groups":{"work":["group/source"],"source":["local/a","local/b"],
            "research":["group/destination"],"destination":["second/a","second/b"]},
        "group_picks":{"source":"local/a","destination":"second/a"},
        "web_search":"first/mini","searcher_then":["provider:first","denied/m","group/research"]
    }).to_string())?;
    config::write_settings(root, &cfg)?;
    let issued = keys::manage(
        root,
        "add",
        "",
        "Research",
        ["group/work", "first/*", "group/research"]
            .map(String::from)
            .into(),
        vec![],
    )?;
    let key = issued["key"].as_str().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
    let gw = router_with_client(
        cfg.clone(),
        "owner".to_owned(),
        Default::default(),
        root,
        client,
    )?;
    let server = tokio::spawn(async move {
        for (step, path) in ["/first/responses", "/second/responses", "/first/responses"]
            .into_iter()
            .enumerate()
        {
            let (tcp, _) = listener.accept().await?;
            let router = Router::new().fallback(post(move |req: Incoming| async move {
                assert_eq!(req.uri.path(), path);
                let close = [("connection", "close")];
                if step == 0 {
                    return (StatusCode::BAD_REQUEST, close, "declined").into_response();
                }
                let body = crate::json::bounded_value(&req.body).unwrap();
                let sources = if step == 1 {
                    assert_eq!(body["model"], json!("a"));
                    json!([{"url":"https://docs.example.org/backup"}])
                } else { json!([]) };
                let reply = json!({"output":[{"type":"web_search_call","status":"completed","action":{"type":"search","sources":sources}}]});
                (close, Json(reply)).into_response()
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(listener)
    });
    let request = || {
        call(
            &gw,
            "/alpha/search",
            key,
            r#"{"model":"group/work","commands":{"search_query":[{"q":"private"}]}}"#,
        )
    };
    for expected in ["docs.example.org/backup", "No matching sources"] {
        let (status, reply) = request().await?;
        assert_eq!(status, 200, "{reply}");
        assert!(
            reply["output"].as_str().unwrap().contains(expected),
            "{reply}"
        );
    }
    let listener = tokio::time::timeout(Duration::from_secs(5), server).await???;
    let owner = keys::Access::default();
    let scope = lanes::Scope::new(&gw, &owner, None, None);
    let mut queued = cfg;
    queued.web_search = "group/research".into();
    queued.searcher_then = vec!["first/mini".into()];
    for change in ["source", "destination", "fallback", "search-all"] {
        config::write_settings(root, &queued)?;
        let (_, held) = scope.take(&[scope.lane(&gw.config.providers[3])?]).await?;
        let mut pending = Box::pin(request());
        let wait = async {
            while !gw.lanes.view(&owner).data.values().any(|v| v.waiting > 0) {
                tokio::task::yield_now().await;
            }
        };
        tokio::select! {
            reply=&mut pending=>anyhow::bail!("early {change} reply: {reply:?}"),
            _=wait=>(),
        }
        let mut edited = queued.clone();
        match change {
            "search-all" => edited.search_all = true,
            "fallback" => edited.searcher_then.clear(),
            "source" => *edited.group_picks.get_mut(change).unwrap() = "local/b".into(),
            _ => *edited.group_picks.get_mut(change).unwrap() = "second/b".into(),
        }
        config::write_settings(root, &edited)?;
        drop(held);
        let (status, reply) = pending.await?;
        assert_eq!(status, 403, "{change} {reply}");
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn codex_web_run_and_mcp_only_expand_after_a_primary_provider_limit() -> Result<()> {
    use keys::budget;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut providers = vec![
        json!({"id":"local","models":["chat"],"endpoints":{"chat":"https://relay.example.org/local"}}),
    ];
    for id in ["first", "second", "denied", "third", "fourth", "fifth"] {
        providers.push(json!({"id":id,"models":["mini","large"],"model_ids":{"mini":"gpt-5-mini","large":"gpt-5"},
            "endpoints":{"responses":format!("https://api.openai.com/{id}")}}));
    }
    let mut cfg = config::Config::parse(
        &json!({"providers":providers, "mcp_router":true,
        "groups":{"backup":["second/mini"]},"web_search":"first/mini"})
        .to_string(),
    )?;
    config::write_settings(root, &cfg)?;
    let issued = keys::manage(
        root,
        "add",
        "",
        "Research",
        [
            "local/chat",
            "first/*",
            "second/*",
            "group/backup",
            "third/*",
            "fourth/*",
            "fifth/*",
        ]
        .map(String::from)
        .into(),
        vec![],
    )?;
    let key = issued["key"].as_str().unwrap();
    let id = issued["id"].as_str().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("api.openai.com", listener.local_addr()?, None)?;
    let gw = router_with_client(
        cfg.clone(),
        "owner".to_owned(),
        Default::default(),
        root,
        client,
    )?;
    let request = || {
        call(
            &gw,
            "/alpha/search",
            key,
            r#"{"model":"local/chat","commands":{"search_query":[{"q":"guide"}]}}"#,
        )
    };

    // A local model budget also returns HTTP 429. It must not send the
    // query to any of the other providers available to the same caller.
    budget::edit(
        root,
        id,
        "total",
        budget::Options {
            tokens: Some(1),
            models: vec!["first/mini".into()],
            ..Default::default()
        },
    )?;
    let server = tokio::spawn(async move {
        for (provider, status, code) in [
            ("first", 200, "empty"),
            // The secondary's 429 cannot widen the primary's ordinary failure.
            ("first", 403, "permission_denied"),
            ("second", 429, ""),
            // A completed, empty named search ends the query.
            ("first", 402, ""),
            ("second", 200, "empty"),
            // Skip both providers tried by name, including the group member.
            ("first", 429, "large"),
            ("second", 400, ""),
            ("third", 400, ""),
            ("fourth", 200, "hit"),
            // The same rules apply over MCP, with at most two more providers.
            ("first", 403, "insufficient_quota"),
            ("second", 400, ""),
            ("third", 200, "empty"),
            ("fourth", 400, ""),
            // A missing primary does not promote another refusal to primary.
            ("second", 429, ""),
            // An active primary cooldown is an upstream refusal. Automatic
            // selection skips the cooling second provider and the denied one.
            ("third", 200, "hit"),
        ] {
            let (tcp, _) = listener.accept().await?;
            let router = Router::new().fallback(post(move |req: Incoming| async move {
                assert_eq!(req.uri.path(), format!("/{provider}/responses"));
                let close = [("connection", "close")];
                if status != 200 {
                    if code == "large" {
                        return (StatusCode::TOO_MANY_REQUESTS, close, "x".repeat(2 * 1024 * 1024 + 1)).into_response();
                    }
                    let error = json!({"error":{"code":code,"message":"insufficient_quota"}});
                    return (StatusCode::from_u16(status), close, Json(error)).into_response();
                }
                let sources = if code == "hit" { json!([{"url":format!("https://docs.example.org/{provider}")}]) } else { json!([]) };
                (close, Json(json!({"output":[{"type":"web_search_call","status":"completed","action":{"sources":sources}}],"usage":{"input_tokens":2,"output_tokens":1}}))).into_response()
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(listener)
    });
    let (_, first) = request().await?;
    assert!(
        first["output"]
            .as_str()
            .unwrap()
            .contains("No matching sources"),
        "{first}"
    );
    let (status, reply) = request().await?;
    assert_eq!(status, 200);
    assert_eq!(reply["output"], json!("Web search unavailable."));
    assert_eq!(gw.history.lock().unwrap().len(), 1);
    let limits = budget::edit(root, id, "list", Default::default())?;
    assert_eq!(limits["limits"][0]["usedTokens"], json!(3));
    budget::edit(root, id, "off", Default::default())?;
    cfg.searcher_then = vec!["group/backup".into()];
    config::write_settings(root, &cfg)?;
    for expected in [
        "Web search unavailable",
        "No matching sources",
        "docs.example.org/fourth",
    ] {
        let (status, reply) = request().await?;
        assert_eq!(status, 200, "{reply}");
        assert!(
            reply["output"].as_str().unwrap().contains(expected),
            "{reply}"
        );
    }
    let (status, reply) = call(&gw, "/mcp/crabforge/web-search", key, r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"web_search","arguments":{"query":"guide"}}}"#).await?;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(
        reply.pointer("/result/isError"),
        Some(&json!(false)),
        "{reply}"
    );
    assert!(reply.to_string().contains("No matching sources"));
    cfg.web_search = "missing/mini".into();
    config::write_settings(root, &cfg)?;
    let (status, reply) = request().await?;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["output"], json!("Web search unavailable."));
    cfg.web_search = "first/mini".into();
    cfg.searcher_then.clear();
    config::write_settings(root, &cfg)?;
    let mut headers = courierust::courierust_http::HeaderMap::new();
    headers.insert(
        "retry-after".into(),
        courierust::courierust_http::HeaderValue::from_static("120"),
    );
    for (index, model) in [(1, "gpt-5-mini"), (2, "gpt-5-mini"), (2, "gpt-5")] {
        gw.rate_limits[index].observe(model, &headers);
    }
    let (status, reply) = request().await?;
    assert_eq!(status, 200, "{reply}");
    assert!(
        reply["output"]
            .as_str()
            .unwrap()
            .contains("docs.example.org/third"),
        "{reply}"
    );
    let listener = tokio::time::timeout(Duration::from_secs(3), server).await???;
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
    let history = gw.history.lock().unwrap();
    assert_eq!(history.len(), 15);
    assert_eq!(history.iter().filter(|a| a.status == 429).count(), 3);
    assert!(history.iter().all(|a| a.finished && a.body_error.is_none()));
    Ok(())
}

#[tokio::test]
async fn codex_web_run_checks_earlier_batch_results_before_delivery() -> Result<()> {
    for change in ["group", "provider", "unrelated"] {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let mut cfg = config::Config::parse(&json!({
            "providers":[
                {"id":"local","models":["chat"],"endpoints":{"chat":"https://relay.example.org/local"}},
                {"id":"main","models":["a"],"endpoints":{"responses":"https://relay.example.org/main"}},
                {"id":"extra","models":["a","b"],"searches":true,"endpoints":{"responses":"https://relay.example.org/extra"}}
            ],
            "groups":{"research":["extra/a","extra/b"],"other":["extra/a","extra/b"]},
            "group_picks":{"research":"extra/a","other":"extra/a"},
            "web_search":"main/a","searcher_then":["group/research"]
        }).to_string())?;
        config::write_settings(root, &cfg)?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
        let gw = router_with_client(
            cfg.clone(),
            "owner".to_owned(),
            Default::default(),
            root,
            client,
        )?;
        let serving = gw.clone();
        let server = tokio::spawn(async move {
            for (index, path) in ["/main/responses", "/extra/responses", "/main/responses"]
                .into_iter()
                .enumerate()
            {
                let (tcp, _) = listener.accept().await?;
                if index == 2 {
                    assert!(
                        !serving
                            .lanes
                            .view(&Default::default())
                            .data
                            .contains_key("extra")
                    );
                    if change == "provider" {
                        serving.update_catalog(|before| {
                            let mut next = before.clone();
                            next.providers[2].searches = false;
                            Ok(Some(next))
                        })?;
                    } else {
                        let name = if change == "group" {
                            "research"
                        } else {
                            "other"
                        };
                        cfg.group_picks.insert(name.into(), "extra/b".into());
                        config::write_settings(&serving.root, &cfg)?;
                    }
                }
                let router = Router::new().fallback(post(move |req: Incoming| async move {
                    assert_eq!(req.uri.path(), path);
                    let close = [("connection", "close")];
                    if index == 0 {
                        return (StatusCode::BAD_REQUEST, close, "unavailable").into_response();
                    }
                    let url = format!("https://docs.example.org/page-{index}");
                    (close, Json(json!({"output":[{"type":"web_search_call","status":"completed","action":{"sources":[{"url":url}]}}]}))).into_response()
                }));
                serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
            }
            Ok::<_, anyhow::Error>(())
        });
        let (status, reply) = call(
            &gw,
            "/alpha/search",
            "owner",
            r#"{"model":"local/chat","commands":{"search_query":[{"q":"first"},{"q":"second"}]}}"#,
        )
        .await?;
        tokio::time::timeout(Duration::from_secs(3), server).await???;
        if change == "unrelated" {
            assert_eq!(status, 200, "{reply}");
            let text = reply["output"].as_str().unwrap();
            assert!(
                text.contains("page-1") && text.contains("page-2"),
                "{reply}"
            );
        } else {
            assert_eq!(status, 403, "{change} {reply}");
            assert!(!reply.to_string().contains("docs.example.org"));
        }
    }
    Ok(())
}

#[tokio::test]
async fn codex_web_run_releases_both_budgets_when_queued_or_interrupted() -> Result<()> {
    use keys::budget;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = json!({
        "providers":[{"id":"relay","models":["daily","other"],"max_concurrency":1,"max_rpm":1,"queue_wait":5,
            "searches":true,"endpoints":{"responses":"https://relay.example.org/v1"}}],
        "groups":{"work":["group/switch"],"switch":["relay/daily","relay/other"],"separate":["relay/daily","relay/other"]},
        "group_picks":{"switch":"relay/daily","separate":"relay/daily"}
    });
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &cfg.to_string(),
        "relay",
        KEY,
    )?;
    let parent = keys::manage(root, "add", "", "Issuer", vec!["group/work".into()], vec![])?;
    let issuer = parent["id"].as_str().unwrap();
    keys::manage(root, "issuer", issuer, "on", vec![], vec![])?;
    budget::edit(
        root,
        issuer,
        "total",
        budget::Options {
            tokens: Some(1000),
            models: vec!["relay/daily".into()],
            ..Default::default()
        },
    )?;
    let issued = keys::issue(
        root,
        Some(issuer),
        keys::Issue {
            ttl: "1h".into(),
            tokens: Some(1000),
            ..Default::default()
        },
    )?;
    let key = issued["key"].as_str().unwrap();
    let child = issued["id"].as_str().unwrap();
    let check_holds = |pending: bool| -> Result<()> {
        for id in [issuer, child] {
            let report = budget::configure(root, id, "list", None, None, false)?;
            let limit = &report["limits"][0];
            assert_eq!(
                limit["reservedTokens"].as_u64().unwrap() > 0,
                pending,
                "{report}"
            );
            assert_eq!(limit["usedTokens"], json!(0));
        }
        Ok(())
    };
    let pick = |group: &str, member: &str| -> Result<()> {
        let mut updated = config::load(root)?;
        updated.group_picks.insert(group.into(), member.into());
        config::write_settings(root, &updated)
    };
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
    let gw = router_with_client(
        config::load(root)?,
        "owner".to_owned(),
        Default::default(),
        root,
        client,
    )?;
    let owner = keys::Access::default();
    let scope = lanes::Scope::new(&gw, &owner, None, None);
    let request = || {
        call(
            &gw,
            "/alpha/search",
            key,
            r#"{"model":"group/work","commands":{"search_query":[{"q":"private"}]}}"#,
        )
    };
    // No rejected or abandoned wait may consume the single RPM opening.
    for action in ["cancel", "switch", issuer, child, "separate"] {
        let (_, held) = scope.take(&[scope.lane(&gw.config.providers[0])?]).await?;
        let mut pending = Box::pin(request());
        let wait = async {
            while !gw.lanes.view(&owner).data.values().any(|v| v.waiting > 0) {
                tokio::task::yield_now().await;
            }
        };
        tokio::select! {
            reply=&mut pending=>anyhow::bail!("early {action} reply: {reply:?}"),
            _=wait=>(),
        }
        check_holds(true)?;
        match action {
            "cancel" => {
                drop(pending);
                drop(held);
            }
            "separate" => {
                pick(action, "relay/other")?;
                drop(held);
                let arrived = tokio::sync::oneshot::channel();
                let server = async {
                    let (tcp, _) = listener.accept().await?;
                    let tx = std::sync::Mutex::new(Some(arrived.0));
                    let routes = Router::new().route(
                        "/v1/alpha/search",
                        post(move |req: Incoming| {
                            let query = crate::json::bounded_value(&req.body).unwrap();
                            assert_eq!(query["model"], json!("daily"));
                            tx.lock().unwrap().take().unwrap().send(()).unwrap();
                            std::future::pending::<StatusCode>()
                        }),
                    );
                    serve_io(tls.accept(tcp).await?, Arc::new(routes)).await;
                    Ok::<_, anyhow::Error>(())
                };
                tokio::select! {
                    reply=&mut pending=>anyhow::bail!("unexpected reply: {reply:?}"),
                    result=server=>anyhow::bail!("unexpected upstream exit: {result:?}"),
                    received=arrived.1=>received?,
                }
                check_holds(true)?;
                drop(pending);
            }
            _ => {
                if action == "switch" {
                    pick(action, "relay/other")?;
                } else {
                    keys::manage(root, "off", action, "", vec![], vec![])?;
                }
                drop(held);
                let (status, reply) = pending.await?;
                assert_eq!(status, 403, "{action} {reply}");
                if action == "switch" {
                    pick(action, "relay/daily")?;
                } else {
                    keys::manage(root, "on", action, "", vec![], vec![])?;
                }
            }
        }
        gw.key_queue.flush().await;
        check_holds(false)?;
        assert!(gw.lanes.view(&owner).data.values().all(|v| v.waiting == 0));
        assert_eq!(gw.slots.available_permits(), MAX_IN_FLIGHT);
    }
    let history = gw.history.lock().unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].status, 0);
    assert!(history[0].body_error.is_some());
    Ok(())
}
