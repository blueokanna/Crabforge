use super::*;
use crate::config;
use crabforge_test_support::server::Json;
use http_body_util::BodyExt;
use nextjson::Value;

const KEY: &str = "synthetic-relay-key";

async fn call(
    gw: &Arc<Gateway>,
    path: &str,
    key: &str,
    body: impl Into<Bytes>,
) -> Result<(u16, Value)> {
    let body = body.into();
    let req = Request::post(path)
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .header("originator", "codex_cli_rs")
        .header("session_id", "turn")
        .header("x-openai-actor-authorization", "local-only")
        .header(header::CONTENT_TYPE, "application/json")
        .body(async { Ok(body) })?;
    let res = tokio::time::timeout(Duration::from_secs(6), dispatch(gw, req)).await?;
    let status = res.status().as_u16();
    let bytes = res.into_body().collect().await?.to_bytes();
    Ok((
        status,
        crate::json::bounded_value(&bytes).context("missing JSON reply")?,
    ))
}

fn fixture(step: usize, req: Incoming) -> Response {
    assert_eq!(
        req.headers[header::CONTENT_LENGTH],
        req.body.len().to_string()
    );
    assert!(!req.headers.contains_key("x-openai-actor-authorization"));
    let body: Value = nextjson::from_slice(&req.body).unwrap();
    let close = [("connection", "close")];
    if matches!(step, 0 | 1 | 4 | 5 | 6 | 8) {
        assert_eq!(req.uri.path(), "/relay/v1/alpha/search");
        assert_eq!(req.headers[header::AUTHORIZATION], format!("Bearer {KEY}"));
        assert_eq!(req.headers["originator"], "codex_cli_rs");
        assert_eq!(req.headers["session_id"], "turn");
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
                return (close,Json(json!({"output":masked,"encrypted_output":"opaque","results":[{"ref_id":"r"}]}))).into_response();
            }
            4 => {
                return (close, Json(json!({"output":"synthetic%252Drelay%252Dkey"})))
                    .into_response();
            }
            5 => return (close, Json(json!({"output":42}))).into_response(),
            6 => {
                assert!(std::str::from_utf8(&req.body).unwrap().contains("1.00e-1"));
                return (
                    close,
                    Json(json!({"output":"opened","encrypted_output":null})),
                )
                    .into_response();
            }
            _ => return (StatusCode::BAD_REQUEST, close, KEY).into_response(),
        }
    }
    assert_eq!(req.uri.path(), "/managed/v1/responses");
    assert!(!req.headers.contains_key(header::AUTHORIZATION));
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
    for disable_relay in [true, false] {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let cfg = json!({"providers":[{"id":"relay","models":["daily"],"max_concurrency":1,
            "searches":true,"endpoints":{"responses":"https://relay.example.org/v1"}}]});
        config::save_with_provider_key(root,&config::snapshot(root)?,&cfg.to_string(),"relay",KEY)?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let (client,tls) = tls_fixture("relay.example.org",listener.local_addr()?,None)?;
        let gw = router_with_client(config::load(root)?,"owner".to_owned(),Default::default(),root,client)?;
        let arrived = Arc::new(tokio::sync::Notify::new());
        let resume = Arc::new(tokio::sync::Notify::new());
        let gate = (arrived.clone(),resume.clone());
        let server=tokio::spawn(async move {
            let (tcp,_)=listener.accept().await?;
            let router=Router::new().route("/v1/alpha/search",post(move |_:Incoming| {
                let (arrived,resume)=gate.clone();
                async move {
                    arrived.notify_one();
                    resume.notified().await;
                    ([("connection","close")],Json(json!({"output":"withdrawn reply"})))
                }
            }));
            serve_io(tls.accept(tcp).await?,Arc::new(router)).await;
            Ok::<_,anyhow::Error>(listener)
        });
        let request=call(&gw,"/v1/alpha/search","owner",r#"{"model":"relay/daily","commands":{"search_query":[{"q":"test"}]}}"#);
        tokio::pin!(request);
        tokio::select! {
            reply=&mut request=>panic!("unexpected early reply {reply:?}"),
            _=arrived.notified()=>(),
        }
        if disable_relay {
            gw.update_catalog(|before| {
                let mut next=before.clone();
                next.providers[0].searches=false;
                Ok(Some(next))
            })?;
        } else {
            let mut next=config::load(root)?;
            next.web_search="off".into();
            config::save(root,&config::snapshot(root)?,&next.to_json()?)?;
        }
        resume.notify_one();
        let (status,answer)=request.await?;
        assert_eq!(status,403,"{answer}");
        assert!(!answer.to_string().contains("withdrawn reply"));
        let listener=tokio::time::timeout(Duration::from_secs(5),server).await???;
        assert!(tokio::time::timeout(Duration::from_millis(50),listener.accept()).await.is_err());
        assert!(gw.lanes.view(&Default::default()).data.is_empty());
        assert_eq!(gw.slots.available_permits(),MAX_IN_FLIGHT);
        assert_eq!(gw.history.lock().unwrap().len(),1);
    }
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
        r#"{"model":"relay/daily","settings":{"external_web_access":"false"}}"#,
    ] {
        assert_eq!(call(&gw, path, key, invalid).await?.0, 400);
    }
    let (status, reply) = call(&gw, "/agent/codex/v1/alpha/search", key, cached.clone()).await?;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["output"], json!("person@example.org"));
    assert_eq!(reply["encrypted_output"], json!("opaque"));
    assert_eq!(reply["results"][0]["ref_id"], json!("r"));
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
