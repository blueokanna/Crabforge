use super::*;
use anyhow::Context;
use crabforge_test_support::{
    Client,
    server::{Incoming, IntoResponse, Response, Router, get, post, serve_io},
};
use tokio::net::TcpListener;
use tokio_rustls::{TlsAcceptor, rustls};
mod alpha;
mod deepseek;
mod hosted_search;

fn tls_fixture(
    host: &'static str,
    address: std::net::SocketAddr,
    bypass: Option<Vec<String>>,
) -> Result<(ForwardClient, TlsAcceptor)> {
    tls_hosts(&[host], address, bypass)
}

fn tls_hosts(
    hosts: &[&'static str],
    address: std::net::SocketAddr,
    bypass: Option<Vec<String>>,
) -> Result<(ForwardClient, TlsAcceptor)> {
    let key = rcgen::KeyPair::generate()?;
    let names: Vec<_> = hosts.iter().map(|host| (*host).to_owned()).collect();
    let certificate = rcgen::CertificateParams::new(names)?.self_signed(&key)?;
    let cert = certificate.der();
    let hosts = hosts.to_vec();
    let client = ForwardClient::with_resolver(bypass, Some(cert), move |host, port| match host {
        "127.0.0.1" => ([127, 0, 0, 1], port).into(),
        host if hosts.contains(&host) => address,
        host => panic!("unexpected fixture host {host:?}"),
    });
    let server = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_no_client_auth()
    .with_single_cert(
        vec![cert.clone()],
        rustls_pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
    )?;
    Ok((client, TlsAcceptor::from(Arc::new(server))))
}

#[tokio::test]
async fn settings_mcp_updates_the_running_router_and_rechecks_waiting_edits() -> Result<()> {
    use crate::config;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut cfg = Config {
        mcp_router: true,
        share_lan: true,
        ..Default::default()
    };
    config::write_settings(root, &cfg)?;
    let gateway = router(cfg.clone(), "owner".into(), Default::default(), root)?;
    let call = |source, key: &'static str, seconds: i32| {
        let app = &gateway;
        async move {
            let payload = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"set_setting","arguments":{"key":key,"value":seconds}}});
            let request = crate::exchange::Parts::internal(
                courierust::courierust_http::Method::POST,
                "/mcp/crabforge/settings",
                source,
            )?
            .header("host", "localhost")?
            .header("authorization", "Bearer owner")?;
            let payload = async move { Ok(Bytes::from(payload.to_string())) };
            Ok::<_, anyhow::Error>(dispatch(app, (request, payload)).await.status)
        }
    };
    for source in [Connection::Peer, Connection::Network] {
        assert_eq!(
            call(source, "groupFirstToken", 1).await?,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(config::load(root)?.default_group_first_content, 0);
    cfg.usage_history = true;
    config::write_settings(root, &cfg)?;
    for (key, value) in [
        ("groupFirstToken", 4),
        ("groupPatience", 13),
        ("classifyTimeout", 8),
    ] {
        assert_eq!(call(Connection::Local, key, value).await?, StatusCode::OK);
    }
    let current = gateway.source_configuration();
    assert_eq!(
        (
            current.default_group_first_content,
            current.default_group_patience,
            current.classify_timeout
        ),
        (4, 13, 8)
    );
    assert!(!current.usage_history && config::load(root)?.usage_history);

    // Block after dispatch. A model edit takes the native lock before the
    // settings lock, so its presence proves this request passed admission.
    let held = config::settings_lock(root)?;
    let request = crate::exchange::Parts::internal(
        courierust::courierust_http::Method::POST,
        "/mcp/magpie/settings",
        Connection::Local,
    )?
    .header("host", "localhost")?
    .header("authorization", "Bearer owner")?;
    let payload = async {
        Ok(Bytes::from_static(br#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"set_agent_model","arguments":{"agent":"codex","value":"p/m"}}}"#))
    };
    let pending = dispatch(&gateway, (request, payload));
    tokio::pin!(pending);
    tokio::select! {
        _ = &mut pending => panic!("settings lock was not acquired"),
        result = tokio::time::timeout(Duration::from_secs(5),async {
            while !root.join("native-settings.lock").exists() {tokio::time::sleep(Duration::from_millis(5)).await;}
        }) => result?,
    }
    let mut saved = config::load(root)?;
    saved.mcp_router = false;
    config::write_settings(root, &saved)?;
    drop(held);
    assert_eq!(pending.await.status, StatusCode::FORBIDDEN);
    assert_eq!(
        call(Connection::Local, "groupPatience", 40).await?,
        StatusCode::NOT_FOUND
    );
    assert_eq!(config::load(root)?.default_group_patience, 13);
    Ok(())
}

#[tokio::test]
async fn peer_gateway_key_filters_personal_catalogs_and_dispatches_only_shared_members()
-> Result<()> {
    use crate::{catalog, config};

    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut models = catalog::ModelCatalog::default();
    models.models.push("owner-model".into());
    catalog::sync_subscription_models(root, config::AccountSubscription::Codex, models)?;
    let mut cfg = config::load(root)?;
    for provider in [
        json!({"id":"browser","web_site":"chatgpt","models":["chatgpt-web"]}),
        json!({"id":"public","models":["shared"],"endpoints":{"chat":"https://relay.example.org/v1"}}),
    ] {
        cfg.providers
            .push(nextjson::from_value(provider).map_err(anyhow::Error::msg)?);
    }
    cfg.groups.insert(
        "private".into(),
        vec!["chatgpt-subscription/owner-model".into()],
    );
    cfg.groups
        .insert("nested".into(), vec!["group/private".into()]);
    cfg.groups.insert(
        "mixed".into(),
        vec!["group/nested".into(), "public/shared".into()],
    );
    cfg.former_providers
        .insert("formerly".into(), "chatgpt-subscription".into());
    config::write_settings(root, &cfg)?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
    let gateway = router_with_client(cfg, "owner".to_owned(), Default::default(), root, client)?;
    let call = |source: Connection, path: &'static str, model: Option<&'static str>| {
        let gw = &gateway;
        async move {
            let (request, body) = match model {
                Some(model) => (
                    crate::exchange::Parts::internal(Method::POST, path, source)?,
                    Bytes::from(
                        json!({"model":model,"messages":[{"role":"user","content":"hello"}]})
                            .to_string(),
                    ),
                ),
                None => (
                    crate::exchange::Parts::internal(Method::GET, path, source)?,
                    Bytes::new(),
                ),
            };
            let req = request
                .header("host", "localhost")?
                .header("authorization", "Bearer owner")?
                .header("content-type", "application/json")?
                .header("x-crabforge-session", "same-session")?;
            let payload = async { Ok(body) };
            let res =
                tokio::time::timeout(Duration::from_secs(6), dispatch(gw, (req, payload))).await?;
            let status = res.status.as_u16();
            let bytes = res.into_wire().body.read(usize::MAX).await?;
            Ok::<_, anyhow::Error>((status, String::from_utf8(bytes.to_vec())?))
        }
    };
    let (status, local) = call(Connection::Local, "/v1/models", None).await?;
    assert_eq!(status, 200);
    assert!(local.contains("owner-model") && local.contains("group/nested"));
    for path in [
        "/v1/models",
        "/v1/web/models",
        "/v1beta/models",
        "/v1/codex/models",
        "/v1/models?format=antigravity",
        "/v1/crabforge/me",
        "/v1/crabforge/limit",
    ] {
        let (status, body) = call(Connection::Peer, path, None).await?;
        assert_eq!(status, 200, "{path} {body}");
        for restricted in [
            "owner-model",
            "group/private",
            "group/nested",
            "chatgpt-web",
            "chatgpt-subscription",
        ] {
            assert!(!body.contains(restricted), "{path} {body}");
        }
        if path == "/v1/models" {
            assert!(body.contains("public/shared") && body.contains("group/mixed"));
        } else if path == "/v1/crabforge/limit" {
            let status = crate::json::unique_object(body.as_bytes()).unwrap();
            for name in ["full", "memory", "quotas"] {
                assert_eq!(status[name], json!(false));
            }
        }
    }
    for model in [
        "chatgpt-subscription/owner-model",
        "owner-model",
        "formerly/owner-model",
        "group/private",
        "group/nested",
        "browser/chatgpt-web",
    ] {
        let (status, body) = call(Connection::Peer, "/v1/chat/completions", Some(model)).await?;
        assert_eq!(status, 403, "{model} {body}");
    }
    let server = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await?;
        let router = Router::new().route(
            "/v1/chat/completions",
            post(|req: Incoming| async move {
                assert_eq!(
                    crate::json::unique_object(&req.body).unwrap()["model"],
                    json!("shared")
                );
                (
                    [("connection", "close")],
                    r#"{"choices":[{"message":{"role":"assistant","content":"received"}}]}"#,
                )
                    .into_response()
            }),
        );
        serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        Ok::<_, anyhow::Error>(())
    });
    let (status, reply) = call(
        Connection::Peer,
        "/v1/chat/completions",
        Some("group/mixed"),
    )
    .await?;
    assert_eq!(status, 200, "{reply}");
    assert!(reply.contains("received"));
    server.await??;
    Ok(())
}

#[tokio::test]
async fn console_go_forwards_untranslatable_input_in_its_original_protocol() -> Result<()> {
    const BODY: &str = r#"{ "model": "go/minimax-m2.7", "messages": [{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,aGk=","detail":"high"}}]}] }"#;
    const REPLY: &str = r#"{"choices":[{"message":{"content":"received"}}]}"#;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let bypass =
        std::env::var_os("CRABFORGE_TEST_PROXY_ROUTE").map(|_| ForwardClient::environment_bypass());
    let (client, tls) = tls_fixture("opencode.ai", address, bypass)?;
    let upstream = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await?;
        let tls = tls.accept(tcp).await?;
        let upstream = Router::new().route(
            "/inference/go/openai/v1/chat/completions",
            post(|Incoming { headers, body, .. }| async move {
                assert_eq!(
                    headers.get("x-opencode-session").unwrap().to_str().unwrap(),
                    "test-turn"
                );
                assert_eq!(
                    headers.get("user-agent").unwrap().to_str().unwrap(),
                    crate::USER_AGENT
                );
                assert!(!headers.contains_key("authorization"));
                assert_eq!(body, BODY.replace("go/minimax-m2.7", "minimax-m2.7"));
                ([("connection", "close")], REPLY)
            }),
        );
        serve_io(tls, Arc::new(upstream)).await;
        Ok::<_, anyhow::Error>(())
    });
    let cfg = nextjson::from_value(
        json!({"providers":[{"id":"go","models":["minimax-m2.7"],"endpoints":{"chat":format!("https://opencode.ai:{}/inference/go/openai/v1",address.port())}}]}),
    ).map_err(anyhow::Error::msg)?;
    let root = tempfile::tempdir()?;
    let router = router_with_client(
        cfg,
        "gateway-key".to_owned(),
        Default::default(),
        root.path(),
        client,
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let gateway = listener.local_addr()?;
    let task = tokio::spawn(crate::service::serve_local(listener, router));
    let reply = Client::with_timeout(Duration::from_secs(8))
        .post(format!("http://{gateway}/v1/chat/completions"))
        .bearer_auth("gateway-key")
        .header("x-opencode-session", "test-turn")
        .body(BODY)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    task.abort();
    upstream.await??;
    assert_eq!(reply, REPLY);
    Ok(())
}

#[tokio::test]
async fn minimax_gateway_retries_a_vendor_rate_limit_on_the_next_group_member() -> Result<()> {
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("api.minimax.io", upstream.local_addr()?, None)?;
    let upstream = tokio::spawn(async move {
        for model in ["image-01-live", "image-01"] {
            let (tcp, _) = upstream.accept().await?;
            let socket = tls.accept(tcp).await?;
            let routes = Router::new().route(
                "/v1/image_generation",
                post(move |Incoming { headers, body, .. }| async move {
                    let request: nextjson::Value = nextjson::from_slice(&body).unwrap();
                    assert_eq!(request["model"], json!(model));
                    assert_eq!(request["prompt"], json!("A field of blue flowers"));
                    assert_eq!(request["aspect_ratio"], json!("16:9"));
                    assert_eq!(request["response_format"], json!("url"));
                    assert_eq!(headers.get("content-type").unwrap().to_str().unwrap(), "application/json");
                    assert!(!headers.contains_key("authorization"));
                    let reply = if model == "image-01-live" {
                        json!({"base_resp":{"status_code":1002}})
                    } else {
                        json!({"base_resp":{"status_code":0},"data":{"image_urls":["https://example.com/flowers.png"]}})
                    };
                    ([("connection", "close")], reply.to_string()).into_response()
                }),
            );
            serve_io(socket, Arc::new(routes)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    let config = nextjson::from_value(json!({
        "providers":[{"id":"images","models":["image-01-live","image-01"],
                      "endpoints":{"chat":"https://api.minimax.io/v1"}}],
        "groups":{"draw":["images/image-01-live","images/image-01"]}
    }))
    .map_err(anyhow::Error::msg)?;
    let root = tempfile::tempdir()?;
    let history = History::default();
    let router = router_with_client(
        config,
        "gateway-key".to_owned(),
        history.clone(),
        root.path(),
        client,
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let gateway = tokio::spawn(crate::service::serve_local(listener, router));
    let response = Client::with_timeout(Duration::from_secs(8))
        .post(format!("http://{addr}/v1/images/generations"))
        .bearer_auth("gateway-key")
        .body(
            json!({"model":"group/draw","size":"16:9","prompt":"A field of blue flowers"})
                .to_string(),
        )
        .send()
        .await;
    let body = response?.error_for_status()?.bytes().await?;
    gateway.abort();
    tokio::time::timeout(Duration::from_secs(8), upstream).await???;
    let response: nextjson::Value = nextjson::from_slice(&body).map_err(anyhow::Error::msg)?;
    assert_eq!(
        response.pointer("/data/0/url"),
        Some(&json!("https://example.com/flowers.png"))
    );
    assert_eq!(
        history
            .lock()
            .unwrap()
            .iter()
            .map(|attempt| attempt.status)
            .collect::<Vec<_>>(),
        [429, 200]
    );
    Ok(())
}

#[tokio::test]
async fn deepseek_native_fetch_matches_tools_and_retries_only_named_refusals() -> Result<()> {
    use crabforge_test_support::server::Json;
    const BODY: &str = r#"{ "tools":[{"type":"web_search_20250305","name":"web_search"}], "model":"work/daily", "thinking":{"type":"adaptive"}, "output_config":{"effort":"high"}, "messages":[{"role":"user","content":"page"}],"temperature":1.00e-1 }"#;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("api.deepseek.com", listener.local_addr()?, None)?;
    let upstream = tokio::spawn(async move {
        for step in 0..6 {
            let (tcp, _) = listener.accept().await?;
            let router=Router::new().route("/anthropic/v1/messages",post(move |Incoming{body,headers,..}|async move {
                assert_eq!(headers.get("x-api-key").unwrap().to_str().unwrap(),"synthetic-provider-key");
                assert_eq!(headers.get("content-length").unwrap().to_str().unwrap(),body.len().to_string());
                let v:nextjson::Value=nextjson::from_slice(&body).unwrap();
                let close=[("connection","close")];
                let name=if step==5 {"deepseek-v4.1-flash-2026"} else {"deepseek-flash"};
                assert_eq!(v["model"],json!(name));
                if matches!(step,3|4) {
                    assert_eq!(body,BODY.replace("work/daily",name));
                } else {
                    assert_eq!(v["tools"],json!([{"type":"deepseek_web_search","name":"deepseek_web_search"},{"type":"deepseek_read_url","name":"deepseek_read_url"}]));
                }
                if step==0 {
                    assert_eq!(v["thinking"]["type"],json!("enabled"));
                    let frames=[
                        json!({"type":"content_block_start","index":0,"content_block":{"type":"server_tool_use","name":"deepseek_web_search","id":"s","input":{}}}),
                        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"action\":\"open_"}}),
                        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"page\",\"url\":\"https://hidden.example/\"}"}}),
                        json!({"type":"content_block_stop","index":0}),
                        json!({"type":"content_block_start","index":1,"content_block":{"type":"web_fetch_tool_result","tool_use_id":"s","content":{"type":"web_fetch_result"},"signature":"hidden"}}),
                        json!({"type":"content_block_stop","index":1}),
                        json!({"type":"content_block_start","index":2,"content_block":{"type":"text","text":"Answer"}}),
                        json!({"type":"content_block_delta","index":2,"delta":{"type":"citations_delta","citation":{"type":"web_search_result_location","url":"https://example.org/guide"}}}),
                        json!({"type":"content_block_stop","index":2}),
                        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"input_tokens":100,"output_tokens":15}}),
                        json!({"type":"message_stop"}),
                    ];
                    let data=frames.iter().map(|v|format!("data: {v}\n\n")).collect::<String>();
                    return (close,[("content-type","text/event-stream")],data).into_response();
                }
                assert!(std::str::from_utf8(&body).unwrap().contains("1.00e-1"));
                if step==1 || step==2 {
                    let message=if step==1 {"tools: invalid schema"} else {"tools: `deepseek_read_url` is unavailable"};
                    return (StatusCode::BAD_REQUEST,close,Json(json!({"error":{"message":message}}))).into_response();
                }
                (close,Json(json!({"content":[{"type":"text","text":"ok"}],"stop_reason":"end_turn"}))).into_response()
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    let dir = tempfile::tempdir()?;
    let cfg = json!({"providers":[{"id":"work","models":["daily","deepseek-v4.1-flash-2026"],"model_ids":{"daily":"deepseek-flash"},
        "model_reasoning_levels":{"daily":["low","high"]},"native_fetch":true,"max_concurrency":1,
        "endpoints":{"anthropic":"https://api.deepseek.com/anthropic","auth_header":"x-api-key"}}]});
    assert!(
        Config::parse(
            &cfg.to_string()
                .replace("api.deepseek.com/", "api.deepseek.com.example/")
        )
        .is_err()
    );
    crate::config::save_with_provider_key(
        dir.path(),
        &crate::config::snapshot(dir.path())?,
        &cfg.to_string(),
        "work",
        "synthetic-provider-key",
    )?;
    let router = router_with_client(
        crate::config::load(dir.path())?,
        "owner".to_owned(),
        Default::default(),
        dir.path(),
        client,
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let gateway = tokio::spawn(crate::service::serve_local(listener, router));
    let http = Client::with_timeout(Duration::from_secs(8));
    let call = |path: &str| {
        http.post(format!("http://{addr}/v1/{path}"))
            .bearer_auth("owner")
    };
    let answer=call("responses").body(json!({"model":"work/daily","input":"page","stream":true,"tools":[{"type":"web_search"}],"reasoning":{"effort":"high"}}).to_string()).send().await?.error_for_status()?.text().await?;
    assert!(
        answer.contains("response.completed")
            && answer.contains("example.org/guide")
            && !answer.contains("hidden"),
        "{answer}"
    );
    let invalid = call("messages").body(BODY).send().await?;
    assert_eq!(invalid.status().as_u16(), 400);
    assert!(invalid.text().await?.contains("invalid schema"));
    for model in ["daily", "daily", "deepseek-v4.1-flash-2026"] {
        call("messages")
            .body(BODY.replace("daily", model))
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
    }
    gateway.abort();
    tokio::time::timeout(Duration::from_secs(8), upstream).await???;
    Ok(())
}

#[tokio::test]
async fn ark_responses_search_preserves_client_tools_and_original_fallback_body() -> Result<()> {
    use crabforge_test_support::server::Json;
    const HOST: &str = "ark.cn-beijing.volces.com";
    const MODEL: &str = "doubao-seed-2.1-pro";
    const BODY: &str = r#"{ "include":["web_search_call.action.sources","reasoning.encrypted_content"], "model":"group/web", "input":"keep", "tools":[{"type":"function","name":"web_search","parameters":{"maximum":1.20e+4}},{"type":"web_search_preview","sources":["doubao"],"limit":6,"max_keyword":3,"external_web_access":true,"user_location":{"type":"approximate","city":"Suzhou","country":"CN","region":"Jiangsu","timezone":"Asia/Shanghai"}}], "metadata":{"include":["nested"]} }"#;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture(HOST, listener.local_addr()?, None)?;
    let upstream = tokio::spawn(async move {
        for first in [true, false] {
            let (tcp, _) = listener.accept().await?;
            let socket = tls.accept(tcp).await?;
            let routes = Router::new().route("/api/coding/v3/responses", post(move |Incoming { body, .. }| async move {
                let v: nextjson::Value = nextjson::from_slice(&body).unwrap();
                assert_eq!(v["model"], json!(MODEL));
                let close = [("connection", "close")];
                if first {
                    assert!(v.get("include").is_none());
                    assert_eq!(v["tools"], json!([{"type":"web_search"}]));
                    assert!(v["input"].as_str().unwrap().contains("site:example.org"));
                    let reply = json!({"status":"completed","output":[{"type":"web_search_call","status":"completed"},
                        {"type":"message","content":[{"type":"output_text","text":"Results","annotations":[
                            {"type":"url_citation","url":"https://example.org/guide","title":"Guide"},
                            {"type":"url_citation","url":"https://elsewhere.example"}]}]}]});
                    return (close,Json(reply)).into_response();
                }
                assert_eq!(v["include"], json!(["reasoning.encrypted_content"]));
                assert_eq!(v["metadata"]["include"], json!(["nested"]));
                assert!(std::str::from_utf8(&body).unwrap().contains(r#""maximum":1.20e+4"#));
                assert!(crate::json::equivalent(&v["tools"][1], &json!({"type":"web_search","sources":["doubao"],"limit":6,"max_keyword":3,"user_location":{"type":"approximate","city":"Suzhou","country":"CN","region":"Jiangsu"}})));
                (StatusCode::TOO_MANY_REQUESTS,close,Json(json!({"error":{"message":"busy"}}))).into_response()
            }));
            serve_io(socket, Arc::new(routes)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    search_with_relay(
        client,
        json!({"responses":format!("https://{HOST}/api/coding/v3")}),
        MODEL,
        "/responses",
        BODY,
    )
    .await?;
    tokio::time::timeout(Duration::from_secs(8), upstream).await???;
    Ok(())
}

#[tokio::test]
async fn openrouter_chat_search_uses_native_plugins_and_isolates_fallback() -> Result<()> {
    use crabforge_test_support::server::Json;
    const HOST: &str = "openrouter.ai";
    const MODEL: &str = "openai/gpt-5-mini";
    const BODY: &str = r#"{ "model":"group/web", "messages":[{"role":"user","content":"keep"}],"web_search_options":{"search_context_size":"high"}, "tools":[{"type":"web_search_preview"},{"type":"function","function":{"name":"web_search","parameters":{"maximum":1.20e+4}}}], "plugins":[{"id":"file-parser"},{"id":"web","engine":"native"}] }"#;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture(HOST, listener.local_addr()?, None)?;
    let upstream = tokio::spawn(async move {
        for request in 0..3 {
            let (tcp, _) = listener.accept().await?;
            let socket = tls.accept(tcp).await?;
            let routes = Router::new().route("/api/v1/chat/completions", post(move |Incoming { body, .. }| async move {
                let v: nextjson::Value = nextjson::from_slice(&body).unwrap();
                assert_eq!(v["model"],json!(MODEL));
                assert!(v.get("web_search_options").is_none());
                let close = [("connection", "close")];
                if request == 1 {
                    assert_eq!(v["messages"][0]["content"],json!("translated"));
                    assert_eq!(v["plugins"],json!([{"id":"web"}]));
                    assert_eq!(v["tools"][0]["function"]["name"],json!("lookup"));
                    let reply = json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"Answer","annotations":[
                        {"type":"url_citation","url_citation":{"url":"https://example.org/source"}}]}}]});
                    return (close,Json(reply)).into_response();
                }
                if request == 0 {
                    assert!(v.get("tools").is_none());
                    assert_eq!(v["plugins"],json!([{"id":"web"}]));
                    assert!(v["messages"][1]["content"].as_str().unwrap().contains("site:example.org"));
                    let reply = json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"Results","annotations":[
                        {"type":"url_citation","url_citation":{"url":"https://example.org/guide","title":"Guide"}},
                        {"type":"url_citation","url_citation":{"url":"https://elsewhere.example"}}]}}]});
                    return (close, Json(reply)).into_response();
                }
                assert_eq!(v["plugins"],json!([{"id":"file-parser"},{"id":"web","engine":"native"}]));
                assert_eq!(v["tools"].as_array().unwrap().len(),1);
                assert_eq!(v["tools"][0]["function"]["name"],json!("web_search"));
                assert!(std::str::from_utf8(&body).unwrap().contains(r#""maximum":1.20e+4"#));
                (StatusCode::TOO_MANY_REQUESTS,close,Json(json!({"error":{"message":"busy"}}))).into_response()
            }));
            serve_io(socket, Arc::new(routes)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    search_with_relay(
        client,
        json!({"chat":"https://openrouter.ai/api/v1","anthropic":"https://openrouter.ai/api"}),
        MODEL,
        "/chat/completions",
        BODY,
    )
    .await?;
    tokio::time::timeout(Duration::from_secs(8), upstream).await???;
    Ok(())
}

async fn search_with_relay(
    client: ForwardClient,
    endpoints: nextjson::Value,
    model: &str,
    path: &'static str,
    original: &'static str,
) -> Result<()> {
    use crabforge_test_support::server::{Json, serve};
    let relay = TcpListener::bind("127.0.0.1:0").await?;
    let other = relay.local_addr()?;
    let relay = tokio::spawn(serve(
        relay,
        Router::new().route(
            path,
            post(move |Incoming { body, .. }| async move {
                assert_eq!(body, original.replace("group/web", "backup"));
                Json(if path == "/responses" { json!({"status":"completed","output":[]}) } else { json!({"choices":[{"message":{"role":"assistant","content":"done"},"finish_reason":"stop"}]}) })
            }),
        ),
    ));
    let root = tempfile::tempdir()?;
    let config = json!({"mcp_router":true,"web_search":"auto","providers":[
        {"id":"a","models":["daily"],"model_ids":{"daily":model},"endpoints":endpoints},
        {"id":"b","models":["backup"],"endpoints":{"responses":format!("http://{other}"),"chat":format!("http://{other}")}}],
        "groups":{"web":["a/daily","b/backup"]}});
    crate::config::save(
        root.path(),
        &crate::config::snapshot(root.path())?,
        &config.to_string(),
    )?;
    let router = router_with_client(
        crate::config::load(root.path())?,
        "gateway-key".to_owned(),
        Default::default(),
        root.path(),
        client,
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let gateway = tokio::spawn(crate::service::serve_local(listener, router));
    let client = Client::with_timeout(Duration::from_secs(8));
    let call = |path: &str| {
        client
            .post(format!("http://{addr}{path}"))
            .bearer_auth("gateway-key")
            .header("content-type", "application/json")
    };
    let answer = call("/mcp/crabforge/web-search").body(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"web_search","arguments":{"query":"manual","allowed_domains":["example.org"]}}}).to_string()).send().await?.error_for_status()?.text().await?;
    assert!(
        answer.contains("example.org/guide") && !answer.contains("elsewhere"),
        "{answer}"
    );
    let scoped = json!({"model":"a/daily","input":"restricted","tools":[{"type":"web_search","filters":{"allowed_domains":["example.org"]}}]});
    let refused = call("/v1/responses")
        .body(scoped.to_string())
        .send()
        .await?;
    assert_eq!(refused.status().as_u16(), 400);
    if path == "/chat/completions" {
        let body = json!({"model":"a/daily","input":"translated","tools":[{"type":"web_search"},{"type":"function","name":"lookup"}]});
        let reply = call("/v1/responses")
            .body(body.to_string())
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let reply: nextjson::Value = nextjson::from_slice(&reply).map_err(anyhow::Error::msg)?;
        assert_eq!(
            reply["output"][0]["content"][0]["text"],
            json!("Answer\n\n[1] <https://example.org/source>")
        );
    }
    call(&format!("/v1{path}"))
        .body(original)
        .send()
        .await?
        .error_for_status()?;
    gateway.abort();
    relay.abort();
    Ok(())
}

#[tokio::test]
async fn ark_gateway_rewrites_multipart_edits_and_keeps_successful_draws() -> Result<()> {
    const HOST: &str = "ark.cn-beijing.volces.com";
    const MODEL: &str = "ep-image-fixture";
    const SEEDREAM: &str = "doubao-seedream-5-0-pro";
    const PNG: &str = "iVBORw0KGgpmaXh0dXJl";
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture(HOST, upstream.local_addr()?, None)?;
    let upstream = tokio::spawn(async move {
        for i in 0..5 {
            let (tcp, _) = upstream.accept().await?;
            let socket = tls.accept(tcp).await?;
            let routes = Router::new().route(
                "/api/v3/images/generations",
                post(move |Incoming { headers, body, .. }| async move {
                    let request: nextjson::Value = nextjson::from_slice(&body).unwrap();
                    assert_eq!(headers.get("content-type").unwrap().to_str().unwrap(), "application/json");
                    assert!(request.get("resolution").is_none());
                    if i >= 3 {
                        assert_eq!(request["model"], json!(SEEDREAM));
                        assert_eq!(request["size"], json!(if i == 3 { "2816x1584" } else { "2848x1600" }));
                        assert_eq!(request["response_format"], json!("url"));
                        let (status, reply) = if i == 3 {
                            (StatusCode::UNPROCESSABLE_ENTITY, json!({"error":{"message":"unsupported size"}}))
                        } else {
                            (StatusCode::OK, json!({"data":[{"url":"https://example.com/drawn.png"}]}))
                        };
                        return (status, [("connection", "close"), ("x-request-id", "ark-tier-fixture")], reply.to_string()).into_response();
                    }
                    assert_eq!(request["model"], json!(MODEL));
                    assert_eq!(request["size"], json!("2848x1600"));
                    assert_eq!(request["watermark"], json!(true));
                    assert_eq!(request["response_format"], json!("b64_json"));
                    assert_eq!(request.pointer("/sequential_image_generation_options/max_images"), Some(&json!(3)));
                    assert_eq!(request["image"], json!([format!("data:image/png;base64,{PNG}"), "https://example.com/second.png"]));
                    assert!(request.get("n").is_none());
                    let (status, reply) = if i == 1 {
                        (StatusCode::TOO_MANY_REQUESTS, json!({"error":{"message":"busy"}}))
                    } else {
                        (StatusCode::OK, json!({"data":[{"b64_json":PNG,"sample":i}],"usage":{"generated_images":1,"total_tokens":4}}))
                    };
                    (status, [("connection", "close"), ("x-request-id", "ark-fixture")], reply.to_string()).into_response()
                }),
            );
            serve_io(socket, Arc::new(routes)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    let config = nextjson::from_value(json!({
        "providers":[{"id":"ark","models":[MODEL,SEEDREAM],"endpoints":{"responses":format!("https://{HOST}/api/v3")}}]
    })).map_err(anyhow::Error::msg)?;
    let root = tempfile::tempdir()?;
    let router = router_with_client(
        config,
        "gateway-key".to_owned(),
        Default::default(),
        root.path(),
        client,
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let gateway = tokio::spawn(crate::service::serve_local(listener, router));
    let body = concat!(
        "--fixture\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nark/ep-image-fixture\r\n",
        "--fixture\r\nContent-Disposition: form-data; name=\"prompt\"\r\n\r\nA portrait\r\n",
        "--fixture\r\nContent-Disposition: form-data; name=\"size\"\r\n\r\n16:9\r\n",
        "--fixture\r\nContent-Disposition: form-data; name=\"n\"\r\n\r\n3\r\n",
        "--fixture\r\nContent-Disposition: form-data; name=\"watermark\"\r\n\r\ntrue\r\n",
        "--fixture\r\nContent-Disposition: form-data; name=\"image[]\"\r\n\r\ndata:image/png;base64,iVBORw0KGgpmaXh0dXJl\r\n",
        "--fixture\r\nContent-Disposition: form-data; name=\"image[]\"\r\n\r\nhttps://example.com/second.png\r\n",
        "--fixture\r\nContent-Disposition: form-data; name=\"sequential_image_generation_options\"\r\n\r\n{\"max_images\":3}\r\n",
        "--fixture--\r\n",
    );
    let reply = Client::with_timeout(Duration::from_secs(8))
        .post(format!("http://{addr}/v1/images/edits"))
        .bearer_auth("gateway-key")
        .header("content-type", "multipart/form-data; boundary=fixture")
        .body(body)
        .send()
        .await?
        .error_for_status()?;
    assert_eq!(
        reply
            .headers()
            .get("x-request-id")
            .unwrap()
            .to_str()
            .unwrap(),
        "ark-fixture"
    );
    let value: nextjson::Value =
        nextjson::from_slice(&reply.bytes().await?).map_err(anyhow::Error::msg)?;
    let tiered = Client::with_timeout(Duration::from_secs(8))
        .post(format!("http://{addr}/v1/images/generations"))
        .bearer_auth("gateway-key")
        .header("content-type", "application/json")
        .body(json!({"model":format!("ark/{SEEDREAM}"), "prompt":"A wide scene", "size":"16:9", "resolution":"4k", "response_format":"url"}).to_string())
        .send()
        .await?
        .error_for_status()?;
    assert_eq!(
        tiered
            .headers()
            .get("x-request-id")
            .unwrap()
            .to_str()
            .unwrap(),
        "ark-tier-fixture"
    );
    let tiered: nextjson::Value =
        nextjson::from_slice(&tiered.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(
        tiered.pointer("/data/0/url"),
        Some(&json!("https://example.com/drawn.png"))
    );
    gateway.abort();
    tokio::time::timeout(Duration::from_secs(8), upstream).await???;
    assert_eq!(
        value["data"],
        json!([{"b64_json":PNG,"sample":0},{"b64_json":PNG,"sample":2}])
    );
    assert_eq!(value.pointer("/usage/generated_images"), Some(&json!(2)));
    assert_eq!(value.pointer("/usage/total_tokens"), Some(&json!(8)));
    Ok(())
}

#[tokio::test]
async fn ark_video_maps_seedance_tasks_and_streams_the_signed_result() -> Result<()> {
    use crabforge_test_support::server::Json;
    const HOST: &str = "ark.cn-beijing.volces.com";
    const MODEL: &str = "doubao-seedance-2-0-260128";
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let address = upstream.local_addr()?;
    let (client, tls) = tls_fixture(HOST, address, None)?;
    let origin = format!("https://{HOST}:{}", address.port());
    let asset = format!("{origin}/film.mp4?signature=fixture");
    let server = tokio::spawn(async move {
        for step in 0..5 {
            let (tcp, _) = upstream.accept().await?;
            let socket = tls.accept(tcp).await?;
            let asset = asset.clone();
            let routes = Router::new()
                .route("/api/v3/contents/generations/tasks", post(move |Incoming { body, .. }| async move {
                    assert_eq!(step, 0);
                    let request: nextjson::Value = nextjson::from_slice(&body).unwrap();
                    assert_eq!(request["model"], json!(MODEL));
                    assert_eq!(request["duration"], json!(-1));
                    assert_eq!(request["resolution"], json!("4k"));
                    assert_eq!(request["ratio"], json!("16:9"));
                    assert_eq!(request.pointer("/content/0/text"), Some(&json!("A cloud crosses the sky")));
                    assert_eq!(request.pointer("/content/1/role"), Some(&json!("first_frame")));
                    assert_eq!(request.pointer("/content/2/role"), Some(&json!("last_frame")));
                    assert_eq!(request.pointer("/content/3/image_url/url"), Some(&json!("https://example.test/reference.png")));
                    assert_eq!(request["return_last_frame"], json!(true));
                    ([("connection", "close")], Json(json!({"id":"seedance-task-1"})))
                }))
                .route("/api/v3/contents/generations/tasks/seedance-task-1", get(move |Incoming { headers, .. }| {
                    let asset = asset.clone();
                    async move {
                        assert!(!headers.contains_key("range"));
                        let reply = match step {
                            1 => json!({"id":"seedance-task-1","status":"running","progress":20}),
                            2 => json!({"id":"seedance-task-1","status":"succeeded","content":{"video_url":"http://127.0.0.1/unrelated"}}),
                            3 => json!({"id":"seedance-task-1","status":"succeeded","duration":4,"content":{"video_url":asset}}),
                            _ => panic!("unexpected video status request {step}"),
                        };
                        ([("connection", "close")], Json(reply))
                    }
                }))
                .route("/film.mp4", get(move |Incoming { uri, headers, .. }| async move {
                    assert_eq!(step, 4);
                    assert_eq!(uri.query(), Some("signature=fixture"));
                    assert_eq!(headers.get("range").unwrap().to_str().unwrap(), "bytes=2-4");
                    assert!(!headers.contains_key("authorization"));
                    (StatusCode::PARTIAL_CONTENT, [("connection","close"), ("content-type","video/mp4"), ("content-range","bytes 2-4/5")], Bytes::from_static(b"\0\x01\xff"))
                }));
            serve_io(socket, Arc::new(routes)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    let config = nextjson::from_value(json!({"providers":[{
        "id":"ark", "models":[MODEL], "endpoints":{"chat":origin}
    }]}))
    .map_err(anyhow::Error::msg)?;
    let root = tempfile::tempdir()?;
    let router = router_with_client(
        config,
        "gateway-key".to_owned(),
        Default::default(),
        root.path(),
        client,
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let gateway = tokio::spawn(crate::service::serve_local(listener, router));
    let client = Client::with_timeout(Duration::from_secs(8));
    let path = format!("http://{addr}/v1/videos");
    let create = client.post(&path).bearer_auth("gateway-key").body(json!({
        "model":format!("ark/{MODEL}"), "prompt":"A cloud crosses the sky", "size":"3840x2160", "seconds":"-1",
        "input_reference":"https://example.test/start.png", "last_frame":{"url":"https://example.test/end.png"},
        "reference_images":["https://example.test/reference.png"], "return_last_frame":true
    }).to_string()).send().await?.error_for_status()?;
    let created: nextjson::Value =
        nextjson::from_slice(&create.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(created["status"], json!("queued"));
    let id = created["id"].as_str().unwrap();
    let content = format!("{path}/{id}/content");
    assert_eq!(
        client
            .get(&content)
            .bearer_auth("gateway-key")
            .send()
            .await?
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        client
            .get(&content)
            .bearer_auth("gateway-key")
            .send()
            .await?
            .status(),
        StatusCode::BAD_GATEWAY
    );
    let result = client
        .get(&content)
        .header("range", "bytes=2-4")
        .bearer_auth("gateway-key")
        .send()
        .await?;
    assert_eq!(result.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        result
            .headers()
            .get("content-range")
            .unwrap()
            .to_str()
            .unwrap(),
        "bytes 2-4/5"
    );
    assert_eq!(result.bytes().await?, Bytes::from_static(b"\0\x01\xff"));
    gateway.abort();
    tokio::time::timeout(Duration::from_secs(8), server).await???;
    Ok(())
}

#[tokio::test]
async fn vendor_video_tasks_use_native_paths_and_stream_content() -> Result<()> {
    use crabforge_test_support::server::Json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    for (host, model, create, poll) in [
        (
            "api.x.ai",
            "grok-imagine-video",
            "/v1/videos/generations",
            "/v1/videos/fixture-1",
        ),
        (
            "api.minimax.cn",
            "MiniMax-H3-Max",
            "/v2/video_generation",
            "/v2/query/video_generation/fixture-1",
        ),
        (
            "dashscope.aliyuncs.com",
            "wan3.0-video",
            "/api/v1/services/aigc/video-generation/video-synthesis",
            "/api/v1/tasks/fixture-1",
        ),
    ] {
        let vendor = TcpListener::bind("127.0.0.1:0").await?;
        let addr = vendor.local_addr()?;
        let (forward, tls) = tls_fixture(host, addr, None)?;
        let origin = format!("https://{host}:{}", addr.port());
        let asset = format!("{origin}/film.mp4?signature=fixture");
        let minimax = host == "api.minimax.cn";
        let server = tokio::spawn(async move {
            let polls = AtomicUsize::new(0);
            let routes = Router::new()
                .route("/chat/completions", post(|Incoming { body, .. }| async move {
                    let fields: nextjson::Value = nextjson::from_slice(&body).unwrap();
                    assert_eq!(fields["model"], json!("text"));
                    ([("connection", "close")], Json(json!({"model":"text","choices":[{"message":{"role":"assistant","content":"Clouds"},"finish_reason":"stop"}]})))
                }))
                .route(create, post(move |Incoming { headers, body, .. }| async move {
                    let fields: nextjson::Value = nextjson::from_slice(&body).unwrap();
                    let fallback = minimax && fields["model"] == json!("MiniMax-H3-Lite");
                    if !fallback {
                        assert_eq!(fields["model"], json!(model));
                    }
                    let reply = match host {
                        "api.x.ai" => {
                            assert_eq!(fields["duration"], json!(4));
                            assert_eq!(fields["resolution"], json!("720p"));
                            assert_eq!(fields["aspect_ratio"], json!("9:16"));
                            assert_eq!(fields.pointer("/image/url"), Some(&json!("https://example.test/start.png")));
                            json!({"request_id":"fixture-1"})
                        }
                        "api.minimax.cn" => {
                            assert_eq!(fields["duration"], json!(if fallback { 4 } else { 5 }));
                            assert_eq!(fields["resolution"], json!("768P"));
                            assert_eq!(fields.pointer("/content/1/role"), Some(&json!("first_frame")));
                            assert!(fields.get("ratio").is_none());
                            if fallback || fields.pointer("/content/0/text") == Some(&json!("Busy")) {
                                json!({"base_resp":{"status_code":1002}})
                            } else {
                                json!({"task_id":"fixture-1","base_resp":{"status_code":0}})
                            }
                        }
                        _ => {
                            assert_eq!(headers.get("x-dashscope-async").unwrap().to_str().unwrap(), "enable");
                            assert_eq!(fields.pointer("/input/media/0/type"), Some(&json!("first_frame")));
                            assert_eq!(fields.pointer("/parameters/resolution"), Some(&json!("1080P")));
                            json!({"output":{"task_id":"fixture-1","task_status":"PENDING"}})
                        }
                    };
                    ([("connection", "close")], Json(reply))
                }))
                .route(poll, get(move |Incoming { headers, .. }| {
                    let asset = asset.clone();
                    let id = if polls.fetch_add(1, Ordering::Relaxed) == 0 { "different-job" } else { "fixture-1" };
                    async move {
                        assert!(!headers.contains_key("range"));
                        let reply = match host {
                            "api.x.ai" if id == "fixture-1" => json!({"status":"done","video":{"duration":5,"url":asset}}),
                            "api.x.ai" => json!({"request_id":id,"status":"done","video":{"duration":5,"url":asset}}),
                            "api.minimax.cn" => json!({"task":{"id":id,"status":"succeeded","duration":5,"content":{"url":asset}}}),
                            _ => json!({"output":{"task_id":id,"task_status":"SUCCEEDED","video_url":asset},"usage":{"duration":5}}),
                        };
                        ([("connection", "close")], Json(reply))
                    }
                }))
                .route("/film.mp4", get(|Incoming { headers, uri, .. }| async move {
                    assert_eq!(uri.query(), Some("signature=fixture"));
                    assert_eq!(headers.get("range").unwrap().to_str().unwrap(), "bytes=1-2");
                    assert!(!headers.contains_key("authorization"));
                    assert!(!headers.contains_key("x-api-key"));
                    (StatusCode::PARTIAL_CONTENT, [("connection","close"), ("content-range","bytes 1-2/3"), ("content-type","video/mp4")], Bytes::from_static(b"\x01\xff"))
                }));
            let routes = Arc::new(routes);
            for _ in 0..(6 + 2 * usize::from(minimax)) {
                let (tcp, _) = vendor.accept().await?;
                serve_io(tls.accept(tcp).await?, routes.clone()).await;
            }
            Ok::<_, anyhow::Error>(())
        });
        let mut models = vec!["text", model];
        let mut members = vec!["vendor/text".to_owned()];
        if minimax {
            models.push("MiniMax-H3-Lite");
            members.push("vendor/MiniMax-H3-Lite".into());
        }
        let direct = format!("vendor/{model}");
        members.push(direct.clone());
        let config = nextjson::from_value(json!({
            "providers":[{"id":"vendor","models":models,"patience":-1,"endpoints":{"chat":origin}}],
            "groups":{"films":members},
            "group_patience":{"films":-1}
        }))
        .map_err(anyhow::Error::msg)?;
        let root = tempfile::tempdir()?;
        let router = router_with_client(
            config,
            "gateway-key".to_owned(),
            Default::default(),
            root.path(),
            forward,
        )?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let base = format!("http://{}/v1", listener.local_addr()?);
        let gateway = tokio::spawn(crate::service::serve_local(listener, router));
        let client = Client::with_timeout(Duration::from_secs(8));
        let catalog = client
            .get(format!("{base}/models"))
            .bearer_auth("gateway-key")
            .send()
            .await?
            .error_for_status()?;
        let catalog: nextjson::Value =
            nextjson::from_slice(&catalog.bytes().await?).map_err(anyhow::Error::msg)?;
        let catalog = catalog["data"].as_array().unwrap();
        for (id, endpoints) in [
            (direct.as_str(), json!(["/v1/videos"])),
            ("group/films", json!(["/v1/chat/completions", "/v1/videos"])),
        ] {
            let row = catalog
                .iter()
                .find(|row| row["id"] == json!(id))
                .context("missing video model or group")?;
            assert_eq!(row["native_endpoints"], endpoints, "{id}");
        }
        let chat = client.post(format!("{base}/chat/completions"))
            .bearer_auth("gateway-key")
            .body(json!({"model":"group/films", "messages":[{"role":"user","content":"Name the film"}]}).to_string())
            .send().await?.error_for_status()?;
        let chat: nextjson::Value =
            nextjson::from_slice(&chat.bytes().await?).map_err(anyhow::Error::msg)?;
        assert_eq!(
            chat.pointer("/choices/0/message/content"),
            Some(&json!("Clouds"))
        );
        let create = |route: &str, prompt| {
            client
                .post(format!("{base}/videos"))
                .bearer_auth("gateway-key")
                .body(
                    json!({
                        "model":route, "prompt":prompt, "seconds":4, "size":"1080x1920",
                        "input_reference":"https://example.test/start.png"
                    })
                    .to_string(),
                )
        };
        if minimax {
            assert_eq!(
                create(&direct, "Busy").send().await?.status(),
                StatusCode::TOO_MANY_REQUESTS
            );
        }
        let created = create("group/films", "Clouds over a lake")
            .send()
            .await?
            .error_for_status()?;
        let created: nextjson::Value =
            nextjson::from_slice(&created.bytes().await?).map_err(anyhow::Error::msg)?;
        assert_eq!(created["status"], json!("queued"));
        assert_eq!(created["model"], json!(direct));
        let job = format!("{base}/videos/{}", created["id"].as_str().unwrap());
        assert_eq!(
            client
                .get(&job)
                .bearer_auth("gateway-key")
                .send()
                .await?
                .status(),
            StatusCode::BAD_GATEWAY
        );
        let status = client
            .get(&job)
            .bearer_auth("gateway-key")
            .send()
            .await?
            .error_for_status()?;
        let status: nextjson::Value =
            nextjson::from_slice(&status.bytes().await?).map_err(anyhow::Error::msg)?;
        assert_eq!(status["status"], json!("completed"));
        assert_eq!(status["seconds"], json!("5"));
        let video = client
            .get(format!("{job}/content"))
            .bearer_auth("gateway-key")
            .header("range", "bytes=1-2")
            .send()
            .await?;
        assert_eq!(video.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            video
                .headers()
                .get("content-range")
                .unwrap()
                .to_str()
                .unwrap(),
            "bytes 1-2/3"
        );
        assert_eq!(video.bytes().await?, Bytes::from_static(b"\x01\xff"));
        gateway.abort();
        tokio::time::timeout(Duration::from_secs(8), server).await???;
    }
    Ok(())
}

#[tokio::test]
async fn gateway_redacts_json_before_forwarding_and_fallback() -> Result<()> {
    const HOST: &str = "redaction.example";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture(HOST, listener.local_addr()?, None)?;
    let task = tokio::spawn(async move {
        for (model, status) in [
            ("first", StatusCode::TOO_MANY_REQUESTS),
            ("second", StatusCode::OK),
        ] {
            let (socket, _) = listener.accept().await?;
            let router = Router::new().route(
                "/v1/chat/completions",
                post(move |Incoming { body, headers, .. }| async move {
                    assert_eq!(
                        headers.get("authorization").unwrap().to_str().unwrap(),
                        "Bearer fixture-provider-key"
                    );
                    let request: nextjson::Value = nextjson::from_slice(&body).unwrap();
                    assert_eq!(request["model"], json!(model));
                    assert_eq!(
                        request["messages"][0]["content"],
                        json!("Contact [REDACTED]")
                    );
                    assert_eq!(request["metadata"]["password"], json!("[REDACTED]"));
                    (
                        status,
                        [("connection", "close")],
                        r#"{"choices":[{"message":{"content":"received"}}]}"#,
                    )
                }),
            );
            serve_io(tls.accept(socket).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    let root = tempfile::tempdir()?;
    let previous = crate::config::snapshot(root.path())?;
    let settings = json!({"redact_requests": true,
        "providers":[{"id":"fixture","models":["first","second"],"endpoints":{"chat":format!("https://{HOST}/v1")}}],
        "groups":{"retry":["fixture/first","fixture/second"]}}).to_string();
    crate::config::save_with_provider_key(
        root.path(),
        &previous,
        &settings,
        "fixture",
        "fixture-provider-key",
    )?;
    assert!(
        crate::config::save_with_provider_key(
            root.path(),
            &previous,
            &settings,
            "fixture",
            "stale-key"
        )
        .is_err()
    );
    let saved = crate::config::snapshot(root.path())?;
    assert!(!saved.contains("fixture-provider-key"));
    let router = router_with_client(
        Config::parse(&saved)?,
        "gateway-key".to_owned(),
        Default::default(),
        root.path(),
        client,
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/agent/dsh/v1", listener.local_addr()?);
    let gateway = tokio::spawn(crate::service::serve_local(listener, router));
    let client = Client::with_timeout(Duration::from_secs(8));
    assert_eq!(
        client
            .post(format!("{base}/audio/transcriptions"))
            .bearer_auth("gateway-key")
            .header("content-type", "multipart/form-data; boundary=fixture")
            .body("multipart fixture")
            .send()
            .await?
            .status(),
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
    client.post(format!("{base}/chat/completions"))
        .bearer_auth("gateway-key")
        .body(r#"{ "messages": [{"role":"user","content":"Contact test@example.net"}], "model": "group/retry", "metadata":{"password":"a fixture"} }"#)
        .send().await?.error_for_status()?;
    gateway.abort();
    tokio::time::timeout(Duration::from_secs(8), task).await???;
    Ok(())
}

#[tokio::test]
async fn deepseek_usage_returns_the_actual_currency_balance_and_api_status() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("api.deepseek.com", listener.local_addr()?, None)?;
    let task = tokio::spawn(async move {
        let (socket, _) = listener.accept().await?;
        let router = Router::new().route("/user/balance", get(|Incoming { headers, body, .. }| async move {
            assert_eq!(headers.get("authorization").unwrap().to_str().unwrap(), "Bearer fixture-only");
            assert!(body.is_empty());
            ([("connection", "close")], r#"{"is_available":false,"balance_infos":[{"currency":"CNY","total_balance":"12.34","granted_balance":"2.34","topped_up_balance":"10.00"},{"currency":"USD","total_balance":"-0.25"}]}"#)
        }));
        serve_io(tls.accept(socket).await?, Arc::new(router)).await;
        Ok::<_, anyhow::Error>(())
    });
    let cfg = Config::parse(
        r#"{"providers":[{"id":"renamed","models":["fixture"],"key_env":"DEEPSEEK_FIXTURE","endpoints":{"chat":"https://api.deepseek.com/v1"}}]}"#,
    )?;
    assert_eq!(crate::usage::available(&cfg), ["renamed"]);
    let report = crate::usage::report(&cfg.providers[0], &client, "fixture-only").await?;
    assert_eq!(report.api_available, Some(false));
    assert_eq!(report.windows.len(), 2);
    assert_eq!(report.windows[0].balance, Some(12.34));
    assert_eq!(report.windows[0].unit.as_deref(), Some("CNY"));
    assert_eq!(report.windows[1].balance, Some(-0.25));
    assert_eq!(report.windows[1].unit.as_deref(), Some("USD"));
    tokio::time::timeout(Duration::from_secs(8), task).await???;
    Ok(())
}

#[tokio::test]
async fn subscription_usage_keeps_the_plan_key_on_the_vendor_and_rejects_redirects() -> Result<()> {
    use crabforge_test_support::server::Json;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("opencode.ai", listener.local_addr()?, None)?;
    let server = tokio::spawn(async move {
        for step in 0..2 {
            let (tcp, _) = listener.accept().await?;
            let socket = tls.accept(tcp).await?;
            let app = Router::new().route("/zen/go/v1/usage", get(move |Incoming { headers, body, .. }| async move {
                assert_eq!(headers.get("authorization").unwrap().to_str().unwrap(), "Bearer fixture-only");
                assert_eq!(headers.get("accept-language").unwrap().to_str().unwrap(), "en-US,en");
                assert!(!headers.get("x-opencode-session").unwrap().to_str().unwrap().is_empty());
                assert!(body.is_empty());
                let (status, reply) = if step == 0 {
                    (StatusCode::OK, json!({"usage":{"rolling":{"percent":42,"resetsAt":"2026-11-29T12:00:00Z"}}}))
                } else {
                    (StatusCode::FOUND, json!({}))
                };
                (status, [("connection", "close"), ("location", "/never")], Json(reply))
            }));
            serve_io(socket, Arc::new(app)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    let config = Config::parse(
        r#"{"providers":[{"id":"go","models":["fixture"],"key_env":"GO_FIXTURE","endpoints":{"chat":"https://opencode.ai/inference/go/openai/v1"}}]}"#,
    )?;
    assert_eq!(crate::usage::available(&config), ["go"]);
    let provider = &config.providers[0];
    let report = crate::usage::report(provider, &client, "fixture-only").await?;
    assert_eq!(report.windows[0].used_percent, Some(42.0));
    let error = crate::usage::report(provider, &client, "fixture-only")
        .await
        .err()
        .context("redirect was accepted")?;
    assert!(error.to_string().contains("HTTP 302"));
    tokio::time::timeout(Duration::from_secs(8), server).await???;
    Ok(())
}

#[tokio::test]
async fn modelscope_gateway_polls_images_and_keeps_partial_results() -> Result<()> {
    const HOST: &str = "api-inference.modelscope.cn";
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfixture";
    const KEY_ENV: &str = "CRABFORGE_TEST_MODELSCOPE_BEARER";
    const KEY: &str = "modelscope-fixture-key";
    if std::env::var(KEY_ENV).as_deref() != Ok(KEY) {
        let output = tokio::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "gateway::console_test::modelscope_gateway_polls_images_and_keeps_partial_results",
            ])
            .env(KEY_ENV, KEY)
            .output()
            .await?;
        anyhow::ensure!(
            output.status.success(),
            "ModelScope credential fixture failed: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return Ok(());
    }
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let address = upstream.local_addr()?;
    let (client, tls) = tls_fixture(HOST, address, None)?;
    let origin = format!("https://{HOST}:{}", address.port());
    let asset = format!("{origin}/result.png");
    let upstream = tokio::spawn(async move {
        for index in 0..6 {
            let (tcp, _) = upstream.accept().await?;
            let socket = tls.accept(tcp).await?;
            let asset = asset.clone();
            let routes = Router::new()
                .route("/v1/images/generations", post(move |Incoming { headers, body, .. }| async move {
                    assert_eq!(headers.get("x-modelscope-async-mode").unwrap().to_str().unwrap(), "true");
                    assert_eq!(headers.get("content-type").unwrap().to_str().unwrap(), "application/json");
                    assert_eq!(headers.get("authorization").unwrap().to_str().unwrap(), concat!("Bearer ", "modelscope-fixture-key"));
                    let request: nextjson::Value = nextjson::from_slice(&body).unwrap();
                    assert_eq!(request, json!({"model":"Qwen/Image-Edit","prompt":"Draw a crab","size":"1024x1024","image_url":["data:image/png;base64,iVBORw0KGgpmaXh0dXJl","https://example.com/second.png"]}));
                    let (status, reply) = match index {
                        0 => (StatusCode::TOO_MANY_REQUESTS, json!({"message":"user queue is full"})),
                        1 => (StatusCode::OK, json!({"task_id":"drawing-1"})),
                        5 => (StatusCode::SERVICE_UNAVAILABLE, json!({"message":"service unavailable"})),
                        _ => panic!("unexpected image start at step {index}"),
                    };
                    (status, [("connection", "close")], reply.to_string())
                }))
                .route("/v1/tasks/drawing-1", get(move |Incoming { headers, body, .. }| {
                    let asset = asset.clone();
                    async move {
                        assert_eq!(headers.get("x-modelscope-task-type").unwrap().to_str().unwrap(), "image_generation");
                        assert!(!headers.contains_key("x-modelscope-async-mode"));
                        assert_eq!(headers.get("authorization").unwrap().to_str().unwrap(), concat!("Bearer ", "modelscope-fixture-key"));
                        assert!(body.is_empty());
                        let reply = match index {
                            2 => return (StatusCode::TOO_MANY_REQUESTS, [("connection", "close")], "retry the status read".to_owned()),
                            3 => json!({"task_status":"SUCCEED","output_images":[asset]}),
                            _ => panic!("unexpected image poll at step {index}"),
                        };
                        (StatusCode::OK, [("connection", "close")], reply.to_string())
                    }
                }))
                .route("/result.png", get(move |Incoming { headers, .. }| async move {
                    assert_eq!(index, 4);
                    assert!(!headers.contains_key("authorization"));
                    ([("connection", "close")], Bytes::from_static(PNG))
                }));
            serve_io(socket, Arc::new(routes)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    let config = nextjson::from_value(json!({"providers":[{
        "id":"modelscope","key_env":KEY_ENV,"models":["Qwen/Image-Edit"],"endpoints":{"chat":format!("{origin}/v1")}
    }]}))
    .map_err(anyhow::Error::msg)?;
    let root = tempfile::tempdir()?;
    let router = router_with_client(
        config,
        "gateway-key".to_owned(),
        Default::default(),
        root.path(),
        client,
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let gateway = tokio::spawn(crate::service::serve_local(listener, router));
    let body = [
        b"--fixture\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nmodelscope/Qwen/Image-Edit\r\n\
          --fixture\r\nContent-Disposition: form-data; name=\"prompt\"\r\n\r\nDraw a crab\r\n\
          --fixture\r\nContent-Disposition: form-data; name=\"size\"\r\n\r\n1024x1024\r\n\
          --fixture\r\nContent-Disposition: form-data; name=\"n\"\r\n\r\n2\r\n\
          --fixture\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\nb64_json\r\n\
          --fixture\r\nContent-Disposition: form-data; name=\"image[]\"; filename=\"first.png\"\r\nContent-Type: image/png\r\n\r\n".as_slice(),
        PNG,
        b"\r\n--fixture\r\nContent-Disposition: form-data; name=\"image[]\"\r\n\r\nhttps://example.com/second.png\r\n--fixture--\r\n",
    ].concat();
    let reply = Client::with_timeout(Duration::from_secs(15))
        .post(format!("http://{addr}/v1/images/edits"))
        .bearer_auth("gateway-key")
        .header("content-type", "multipart/form-data; boundary=fixture")
        .body_bytes(body)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    gateway.abort();
    tokio::time::timeout(Duration::from_secs(5), upstream).await???;
    let value: nextjson::Value = nextjson::from_slice(&reply).map_err(anyhow::Error::msg)?;
    assert_eq!(
        value.get("data"),
        Some(&json!([{"b64_json":"iVBORw0KGgpmaXh0dXJl"}]))
    );
    Ok(())
}

#[tokio::test]
async fn https_response_crosses_connect_and_no_proxy_bypasses_it() -> Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, copy_bidirectional};
    let proxy = TcpListener::bind("127.0.0.1:0").await?;
    let address = proxy.local_addr()?;
    let relay = tokio::spawn(async move {
        let (socket, _) = proxy.accept().await?;
        let mut reader = BufReader::new(socket);
        let mut request = String::new();
        reader.read_line(&mut request).await?;
        let port: u16 = request
            .trim_end()
            .strip_prefix("CONNECT opencode.ai:")
            .and_then(|line| line.strip_suffix(" HTTP/1.1"))
            .expect("CONNECT authority")
            .parse()?;
        loop {
            let mut line = String::new();
            anyhow::ensure!(reader.read_line(&mut line).await? > 0, "incomplete CONNECT");
            if line == "\r\n" {
                break;
            }
        }
        let mut upstream =
            tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
        let mut socket = reader.into_inner();
        socket
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await?;
        copy_bidirectional(&mut socket, &mut upstream).await?;
        Ok::<_, anyhow::Error>(proxy)
    });
    // Keep the test runner's and other requests' proxy environment intact.
    let exchange = |bypass: &'static str| async move {
        let output = tokio::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "gateway::console_test::console_go_forwards_untranslatable_input_in_its_original_protocol"])
            .env_remove("https_proxy").env_remove("no_proxy")
            .env("HTTPS_PROXY", format!("http://{address}"))
            .env("NO_PROXY", bypass).env("CRABFORGE_TEST_PROXY_ROUTE", "1")
            .kill_on_drop(true).output().await?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        anyhow::ensure!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}"
        );
        Ok::<_, anyhow::Error>(())
    };
    exchange("").await?;
    let proxy = tokio::time::timeout(Duration::from_secs(8), relay).await???;
    exchange("opencode.ai").await?;
    // The listener stayed live for the second request. A queued connection here
    // would indicate an unexpected proxy dial even if the request also went direct.
    assert!(
        tokio::time::timeout(Duration::from_millis(50), proxy.accept())
            .await
            .is_err()
    );
    Ok(())
}
