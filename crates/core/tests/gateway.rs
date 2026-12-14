use anyhow::Result;
use crabforge_core::{
    config::{self, Config, Endpoints, Provider},
    peer,
    service::Service,
};
use crabforge_test_support::server::{Body, Bytes, Incoming, Router, StatusCode, post};
use futures_util::{StreamExt, stream};
use nextjson::{Value, json};
use std::{collections::BTreeMap, convert::Infallible, net::SocketAddr, time::Duration};
use tempfile::tempdir;
use tokio::{net::TcpListener, sync::watch, time::timeout};

fn ephemeral() -> SocketAddr {
    ([127, 0, 0, 1], 0).into()
}

#[tokio::test]
async fn revocation_while_receiving_a_body_blocks_an_initially_unlimited_client() -> Result<()> {
    use crabforge_core::gateway::keys::manage;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let dir = tempdir()?;
    let root = dir.path();
    let upstream = TcpListener::bind(ephemeral()).await?;
    let settings = json!({"listen":"127.0.0.1:0","providers":[{"id":"work","models":["m"],"endpoints":{"chat":format!("http://{}/v1",upstream.local_addr()?)}}]});
    config::save(root, &config::snapshot(root)?, &settings.to_string())?;
    let client = manage(root, "add", "", "slow", vec![], vec![])?;
    let key = client["key"].as_str().unwrap();
    let service = Service::start(root).await?;
    let mut conn = tokio::net::TcpStream::connect(service.addr).await?;
    let body = r#"{"model":"work/m","messages":[{"role":"user","content":"hello"}]}"#;
    let head = format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {key}\r\nContent-Length: {}\r\nConnection: close\r\nExpect: 100-continue\r\n\r\n",
        service.addr,
        body.len()
    );
    conn.write_all(head.as_bytes()).await?;
    let mut received = [0u8; 25];
    timeout(Duration::from_secs(5), conn.read_exact(&mut received)).await??;
    assert_eq!(&received, b"HTTP/1.1 100 Continue\r\n\r\n");
    manage(
        root,
        "off",
        client["id"].as_str().unwrap(),
        "",
        vec![],
        vec![],
    )?;
    conn.write_all(body.as_bytes()).await?;
    let mut response = String::new();
    timeout(Duration::from_secs(5), conn.read_to_string(&mut response)).await??;
    assert!(response.starts_with("HTTP/1.1 403"), "{response}");
    assert!(
        timeout(Duration::from_millis(50), upstream.accept())
            .await
            .is_err()
    );
    service.stop().await;
    Ok(())
}

#[tokio::test]
async fn masked_chat_restores_only_current_outputs_and_preserves_metering() -> Result<()> {
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route("/v1/chat/completions", post(move |Incoming {body, ..}| {
        let send = send.clone();
        async move {
            let data: Value = nextjson::from_slice(&body).unwrap();
            let tag = data["messages"][0]["content"].as_str().unwrap();
            send.send(data.clone()).unwrap();
            let usage = json!({"prompt_tokens":20,"completion_tokens":3});
            if data["stream"] == json!(true) {
                let mut wire = String::new();
                for (index, text) in [(0,&tag[..12]),(1,tag),(0,&tag[12..])] {
                    let delta = json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":index,"function":{"arguments":text}}]}}]});
                    wire.push_str(&format!("data: {delta}\n\n"));
                }
                wire.push_str(&format!("data: {}\n\ndata: [DONE]\n\n",json!({"choices":[],"usage":usage})));
                ([("content-type","text/event-stream")],wire)
            } else {
                ([("content-type","application/json")],json!({"metadata":{"text":tag,"input":{"arguments":tag}},"choices":[{"message":{"content":tag}}],"usage":usage}).to_string())
            }
        }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","redact_requests":true,"restore_redactions":true,
        "model_prices":{"p/m":{"input":1,"output":5}},
        "providers":[{"id":"p","models":["m"],"endpoints":{"chat":base}}]});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let svc = Service::start(root.path()).await?;
    let key = config::token(root.path())?;
    let client = crabforge_test_support::Client::default();
    let request = |content: &str, stream: bool| {
        client.post(format!("http://{}/v1/chat/completions", svc.addr))
        .bearer_auth(&key).header("x-crabforge-session","same")
        .body(json!({"model":"p/m","stream":stream,"messages":[{"role":"user","content":content}]}).to_string()).send()
    };
    let email = "alice@example.org";
    let text = request(email, false)
        .await?
        .error_for_status()?
        .text()
        .await?;
    let answer: Value = nextjson::from_str(&text).map_err(anyhow::Error::msg)?;
    let sent = receive.recv().await.unwrap();
    let tag = sent["messages"][0]["content"].as_str().unwrap();
    assert!(tag.starts_with("⟦cf_") && !sent.to_string().contains(email));
    assert_eq!(answer["metadata"]["text"], json!(tag));
    assert_eq!(answer["metadata"]["input"]["arguments"], json!(tag));
    assert_eq!(answer["choices"][0]["message"]["content"], json!(email));
    let foreign = request(tag, false)
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(!foreign.contains(email) && foreign.contains(tag));
    receive.recv().await.unwrap();
    let reply = request(email, true)
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert_eq!(reply.matches(email).count(), 2, "{reply}");
    assert!(reply.contains("data: [DONE]"));
    assert_eq!(
        receive.recv().await.unwrap()["messages"][0]["content"],
        json!(tag)
    );
    for attempt in svc.attempts().1 {
        let tokens = attempt.tokens.unwrap();
        assert_eq!(
            (tokens.input, tokens.output, tokens.estimated_usd),
            (Some(20), Some(3), Some(35e-6))
        );
    }
    let rejected = client
        .post(format!("http://{}/v1/audio/transcriptions", svc.addr))
        .bearer_auth(&key)
        .header("content-type", "multipart/form-data; boundary=test")
        .body("--test--\r\n")
        .send()
        .await?;
    assert_eq!(rejected.status().as_u16(), 415);
    assert!(receive.try_recv().is_err());
    svc.stop().await;
    assert!(!root.path().join("usage").exists());
    server.abort();
    Ok(())
}

#[tokio::test]
async fn per_key_masking_tracks_live_issuer_and_global_policy() -> Result<()> {
    use crabforge_core::gateway::keys::{Issue, issue, manage};
    let dir = tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let upstream = format!("http://{}/v1", listener.local_addr()?);
    let (seen, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route(
        "/v1/chat/completions",
        post(move |Incoming { body, .. }| {
            let seen = seen.clone();
            async move {
                let data: Value = nextjson::from_slice(&body).unwrap();
                let text = data["messages"][0]["content"].as_str().unwrap();
                seen.send(text.to_owned()).unwrap();
                crabforge_test_support::server::Json(
                    json!({"choices":[{"message":{"content":text}}]}),
                )
            }
        }),
    );
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let client = crabforge_test_support::Client::default();
    let parent = manage(root, "add", "", "Issuer", vec![], vec![])?;
    let id = parent["id"].as_str().unwrap();
    let update = |action, id, value| manage(root, action, id, value, vec![], vec![]);
    update("issuer", id, "on")?;
    let child = issue(
        root,
        Some(id),
        Issue {
            ttl: "10m".into(),
            ..Default::default()
        },
    )?;
    let cid = child["id"].as_str().unwrap();
    let secret = child["key"].as_str().unwrap();
    let email = "fixture@example.org";
    for global in [false, true] {
        let cfg = json!({"listen":"127.0.0.1:0","redact_requests":global,"restore_redactions":global,
            "providers":[{"id":"p","models":["m"],"endpoints":{"chat":upstream}}]});
        config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
        let gateway = Service::start(root).await?;
        let url = format!("http://{}/v1/chat/completions", gateway.addr);
        let send = || {
            client
                .post(&url)
                .bearer_auth(secret)
                .body(
                    json!({"model":"p/m","messages":[{"role":"user","content":email}]}).to_string(),
                )
                .send()
        };
        for (issuer, own, masked) in [
            ("follow", "follow", global),
            ("off", "follow", global),
            ("on", "off", true),
            ("follow", "off", false),
            ("off", "on", true),
        ] {
            update("redact", id, issuer)?;
            update("redact", cid, own)?;
            let reply = send().await?.error_for_status()?.text().await?;
            let text = requests.recv().await.unwrap();
            assert_eq!(text.contains(email), !masked, "{global} {issuer} {own}");
            assert_eq!(reply.contains(email), !masked || global);
        }
        let readonly = update("access", id, "read-only")?;
        assert_eq!(readonly["issues"], json!(false));
        assert_eq!(send().await?.status().as_u16(), 403);
        assert!(requests.try_recv().is_err());
        update("access", id, "full")?;
        gateway.stop().await;
    }
    server.abort();
    Ok(())
}

#[tokio::test]
async fn web_http_endpoint_requires_the_gateway_key_and_never_uses_api_fallback() -> Result<()> {
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let (seen, mut upstream) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().observe(seen).route("/v1/chat/completions", post(|_| async {
        crabforge_test_support::server::Json(json!({"choices":[{"message":{"role":"assistant","content":"API fallback"},"finish_reason":"stop"}]}))
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let settings = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"browser","web_site":"deepseek","models":["deepseek-web"],"fallback":["api/fixture"]},
        {"id":"api","models":["fixture"],"endpoints":{"chat":base}}
    ]});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &settings.to_string(),
    )?;
    let gateway = Service::start(root.path()).await?;
    let base = format!("http://{}/v1", gateway.addr);
    let key = config::token(root.path())?;
    let client = crabforge_test_support::Client::default();
    let discovery = format!("{base}/web/models");
    assert_eq!(
        client.get(&discovery).send().await?.status(),
        StatusCode::UNAUTHORIZED
    );
    let response = client
        .get(&discovery)
        .bearer_auth(&key)
        .send()
        .await?
        .error_for_status()?;
    assert_eq!(
        response.headers().get("cache-control").unwrap().to_str()?,
        "no-store"
    );
    let listing: Value =
        nextjson::from_slice(&response.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(listing["data"].as_array().unwrap().len(), 1);
    assert_eq!(
        listing["data"][0]["id"].as_str(),
        Some("browser/deepseek-web")
    );
    assert_eq!(
        listing["data"][0]["status"].as_str(),
        Some("sign_in_required")
    );

    let send = |path: &str, model: &str| {
        client
            .post(format!("{base}/{path}"))
            .bearer_auth(&key)
            .body(json!({"model":model,"messages":[{"role":"user","content":"test"}]}).to_string())
            .send()
    };
    assert_eq!(
        send("web/chat/completions", "api/fixture").await?.status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send("web/chat/completions", "browser/deepseek-web")
            .await?
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let stream = client.post(format!("{base}/web/chat/completions"))
        .bearer_auth(&key)
        .header("X-Crabforge-Keepalive", "true")
        .body(json!({"model":"browser/deepseek-web","messages":[{"role":"user","content":"test"}],"stream":true}).to_string())
        .send().await?;
    assert_eq!(stream.status(), StatusCode::UNAUTHORIZED);
    assert!(upstream.try_recv().is_err());
    assert_eq!(
        send("chat/completions", "browser/deepseek-web")
            .await?
            .status(),
        StatusCode::OK
    );
    assert_eq!(upstream.try_recv()?, "/v1/chat/completions");
    gateway.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn regional_responses_use_each_configured_api_key_and_base_path() -> Result<()> {
    use crabforge_test_support::server::{Json, serve};

    let listener = TcpListener::bind(ephemeral()).await?;
    let address = listener.local_addr()?;
    let presets: Vec<Value> =
        nextjson::from_str(&crabforge_core::catalog::presets()?).map_err(anyhow::Error::msg)?;
    let mut app = Router::new();
    let mut providers = Vec::new();
    let providers_and_routes = [
        ("volcengine-api", "/volcengine-api/api/v3/responses"),
        ("byteplus-modelark", "/byteplus-modelark/api/v3/responses"),
        (
            "qwen-responses-cn",
            "/qwen-responses-cn/compatible-mode/v1/responses",
        ),
    ];
    for (id, route) in providers_and_routes {
        let preset = presets
            .iter()
            .find(|preset| preset["id"].as_str() == Some(id))
            .unwrap();
        let original = url::Url::parse(preset["endpoints"]["responses"].as_str().unwrap())?;
        let prefix = format!("/{id}{}", original.path());
        assert_eq!(format!("{prefix}/responses"), route);
        app = app.route(
            route,
            post(move |Incoming { headers, body, .. }| async move {
                assert_eq!(
                    headers.get("authorization").unwrap().to_str().unwrap(),
                    format!("Bearer fixture-{id}")
                );
                let request: Value = nextjson::from_slice(&body).unwrap();
                assert_eq!(request["model"].as_str(), Some("fixture-model"));
                assert_eq!(request["input"].as_str(), Some("你好"));
                Json(json!({"id":id,"object":"response","status":"completed","output":[]}))
            }),
        );
        providers.push(json!({"id":id,"models":["fixture-model"],
            "endpoints":{"responses":format!("http://{address}{prefix}")}}));
    }
    let server = tokio::spawn(serve(listener, app));
    let root = tempdir()?;
    let mut settings = json!({"listen":"127.0.0.1:0","providers":providers}).to_string();
    for (id, _) in providers_and_routes {
        config::save_with_provider_key(
            root.path(),
            &config::snapshot(root.path())?,
            &settings,
            id,
            &format!("fixture-{id}"),
        )?;
        settings = config::load(root.path())?.to_json()?;
    }
    let gateway = Service::start(root.path()).await?;
    let token = config::token(root.path())?;
    let client = crabforge_test_support::Client::default();
    for (id, _) in providers_and_routes {
        let response = client
            .post(format!("http://{}/v1/responses", gateway.addr))
            .bearer_auth(&token)
            .body(json!({"model":format!("{id}/fixture-model"),"input":"你好"}).to_string())
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let response: Value = nextjson::from_slice(&response).map_err(anyhow::Error::msg)?;
        assert_eq!(response["id"].as_str(), Some(id));
    }
    gateway.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn signed_out_web_provider_falls_back_only_for_a_group() -> Result<()> {
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let (seen, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().observe(seen).route(
        "/v1/chat/completions",
        post(|Incoming { body, .. }| async move {
            let request: Value = nextjson::from_slice(&body).unwrap();
            assert_eq!(request["model"].as_str(), Some("api-model"));
            assert_eq!(request.pointer("/messages/0/content"), Some(&json!("original turn")));
            crabforge_test_support::server::Json(json!({"choices":[{"message":{"role":"assistant","content":"fallback"},"finish_reason":"stop"}]}))
        }),
    );
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let root = tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"browser","web_site":"deepseek","models":["deepseek-web"]},
        {"id":"api","models":["api-model"],"endpoints":{"chat":format!("http://{addr}/v1")}}
    ],"groups":{"chat":["browser/deepseek-web","api/api-model"]}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let gateway = Service::start(root.path()).await?;
    let token = config::token(root.path())?;
    let client = crabforge_test_support::Client::default();
    let send = |model: &str| {
        client
            .post(format!("http://{}/v1/chat/completions", gateway.addr))
            .bearer_auth(&token)
            .body(
                json!({"model":model,"messages":[{"role":"user","content":"original turn"}]})
                    .to_string(),
            )
            .send()
    };
    assert_eq!(
        send("browser/deepseek-web").await?.status(),
        StatusCode::UNAUTHORIZED
    );
    assert!(requests.try_recv().is_err());
    let reply: Value = nextjson::from_slice(
        &send("group/chat")
            .await?
            .error_for_status()?
            .bytes()
            .await?,
    )
    .map_err(anyhow::Error::msg)?;
    assert_eq!(
        reply.pointer("/choices/0/message/content"),
        Some(&json!("fallback"))
    );
    assert_eq!(requests.try_recv()?, "/v1/chat/completions");
    assert!(requests.try_recv().is_err());
    gateway.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn gateway_key_prefix_preserves_existing_clients() -> Result<()> {
    let client = crabforge_test_support::Client::default();
    for legacy in [false, true] {
        let root = tempdir()?;
        let file = root.path().join("gateway.key");
        if legacy {
            std::fs::write(&file, [42; 32])?;
        }
        std::fs::write(
            root.path().join("settings.json"),
            r#"{"listen":"127.0.0.1:0"}"#,
        )?;
        let service = Service::start(root.path()).await?;
        let key = config::token(root.path())?;
        let raw = key.strip_prefix("sk-forge-").expect("gateway key prefix");
        assert_eq!(raw.len(), 64);
        assert!(raw.bytes().all(|b| b.is_ascii_hexdigit()));
        if legacy {
            assert_eq!(std::fs::read(&file)?, [42; 32]);
            assert_eq!(raw, "2a".repeat(32));
        } else {
            assert_eq!(std::fs::read(&file)?, key.as_bytes());
        }
        let url = format!("http://{}/v1/models", service.addr);
        for (header, prefix) in [
            ("authorization", "Bearer "),
            ("x-api-key", ""),
            ("x-goog-api-key", ""),
        ] {
            for (value, status) in [
                (&*key, 200),
                (raw, if legacy { 200 } else { 401 }),
                ("sk-forge-invalid", 401),
            ] {
                let response = client
                    .get(&url)
                    .header(header, format!("{prefix}{value}"))
                    .send()
                    .await?;
                assert_eq!(response.status().as_u16(), status);
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn decision_apis_preserve_native_requests_and_translate_group_fallbacks() -> Result<()> {
    use crabforge_test_support::server::{IntoResponse, Json};
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let (seen, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().observe(seen)
        .route("/native/decisions", post(|Incoming {body, ..}: Incoming| async move {
            let value: Value = nextjson::from_slice(&body).unwrap();
            match value["model"].as_str().unwrap() {
                "luna" if value.get("prompt_cache_key").is_some() => {
                    assert_eq!(&body[..], br#"{ "model" : "luna", "input": "direct", "questions": [{"type":"predicate"}], "prompt_cache_key": "keep" }"#);
                    (StatusCode::OK, "{\"native\":true}").into_response()
                }
                "luna" => {
                    assert_eq!(value["questions"][0]["name"], json!("z"));
                    assert_eq!(value["questions"][1]["name"], json!("a"));
                    assert_eq!(value["questions"][1]["choices"][0]["value"], json!("second"));
                    assert_eq!(value["questions"][2]["levels"][0]["label"], json!("small"));
                    assert_eq!(value.pointer("/input/0/content/0/data/document"), Some(&json!(123)));
                    assert_eq!(value.pointer("/input/0/content/1/image_url"), Some(&json!("https://example.org/receipt.png")));
                    ([("x-request-id", "fixture"), ("set-cookie", "private=1")], Json(json!({"model":"luna","answers":[
                        {"type":"choice","name":"a","choice":"first","confidence":0.8,"probabilities":[{"value":"first","probability":0.9}]},
                        {"type":"predicate","name":"z","probability":0.75},
                        {"type":"score","name":"work","score":0.9,"probabilities":[{"label":"small","probability":0.1},{"label":"large","probability":0.9}]}
                    ],"usage":{"input_tokens":30,"output_tokens":4}}))).into_response()
                }
                "busy" => (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "7")], "busy").into_response(),
                model => panic!("unexpected model {model}"),
            }
        }))
        .route("/fallback/systemone", post(|Incoming {body, ..}: Incoming| async move {
            let value: Value = nextjson::from_slice(&body).unwrap();
            assert_eq!(value["model"], json!("jev"));
            if value["state"].as_str() == Some("direct") {
                assert_eq!(value.get("vendor_extension"), Some(&json!([1, 2])));
                return Json(json!({"native":true}));
            }
            assert_eq!(value.pointer("/state/messages/0/content"), Some(&json!("A receipt\n{\"total\":42}")));
            assert_eq!(value.pointer("/state/messages/1/refusal"), Some(&json!("Unable to read it")));
            assert_eq!(value["images"], json!(["data:image/png;base64,AAAA"]));
            assert_eq!(value.pointer("/questions/question_2/type"), Some(&json!("noul")));
            assert_eq!(value.pointer("/questions/choice/criteria/true"), Some(&json!("Approved")));
            assert_eq!(value.pointer("/questions/work/criteria/1"), Some(&json!("large: Extensive")));
            assert!(value.get("prompt_cache_key").is_none());
            Json(json!({"answers":{
                "question_2":{"noul":0.25},"choice":{"choice":"true","probabilities":{"true":0.9,"false":0.1}},
                "work":{"score":0.8,"probabilities":{"large: Extensive":0.8,"0":0.2}}
            },"usage":{"input_tokens":12,"output_tokens":3}}))
        }))
        .route("/v4/ai/evaluation-model", post(|Incoming {body, headers, ..}: Incoming| async move {
            assert_eq!(headers.get("ai-model-id").unwrap().to_str().unwrap(), "typesafe-ai/jev");
            assert_eq!(headers.get("ai-gateway-protocol-version").unwrap().to_str().unwrap(), "0.0.1");
            assert_eq!(headers.get("ai-gateway-auth-method").unwrap().to_str().unwrap(), "api-key");
            assert_eq!(headers.get("ai-evaluation-model-specification-version").unwrap().to_str().unwrap(), "4");
            let value: Value = nextjson::from_slice(&body).unwrap();
            assert!(value.get("model").is_none());
            assert_eq!(value.get("state"), Some(&json!("Invoice for 42")));
            assert_eq!(value.pointer("/questions/valid/type"), Some(&json!("boolean")));
            assert_eq!(value.pointer("/questions/category/type"), Some(&json!("choice")));
            Json(json!({"answers":{
                "valid":{"type":"boolean","probability":0.95},
                "category":{"type":"choice","choice":"invoice","probabilities":{"invoice":0.875,"other":0.125}}
            },"usage":{"inputTokens":40,"outputTokens":1}}))
        }))
        .route("/client/v4/accounts/team7/ai/run/@cf/cloudflare/clef", post(|Incoming { body, .. }: Incoming| async move {
            let value: Value = nextjson::from_slice(&body).unwrap();
            assert_eq!(value.get("model"), Some(&json!("clef")));
            assert_eq!(value.pointer("/questions/valid/type"), Some(&json!("noul")));
            assert!(value.get("input").is_none());
            Json(json!({"success":true,"result":{"answers":{"valid":{"type":"noul","noul":0.95}},
                "usage":{"input_tokens":20}}}))
        }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let dir = tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"openai","models":["luna","busy"],"endpoints":{"decisions":format!("http://{addr}/native/decisions/")}},
        {"id":"jev","models":["jev"],"endpoints":{"systemone":format!("http://{addr}/fallback")}},
        {"id":"chat","models":["m"],"endpoints":{"chat":format!("http://{addr}/chat/v1")}},
        {"id":"vercel","models":["typesafe-ai/jev"],"endpoints":{
            "chat":format!("http://{addr}/chat/v1"),"systemone":format!("http://{addr}/v4/ai/")}},
        {"id":"workers","models":["@cf/cloudflare/clef"],"endpoints":{
            "systemone":format!("http://{addr}/client/v4/accounts/team7/")}}
    ],"groups":{"judges":["chat/m","openai/busy","jev/jev"]}});
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let gateway = Service::start(dir.path()).await?;
    let token = config::token(dir.path())?;
    let base = format!("http://{}/v1", gateway.addr);
    let client = crabforge_test_support::Client::default();
    let send = |path: &str, body: String| {
        client
            .post(format!("{base}/{path}"))
            .bearer_auth(&token)
            .body(body)
            .send()
    };

    let native = send("decisions", r#"{ "model" : "openai/luna", "input": "direct", "questions": [{"type":"predicate"}], "prompt_cache_key": "keep" }"#.into()).await?;
    assert_eq!(native.text().await?, "{\"native\":true}");
    assert_eq!(requests.try_recv()?, "/native/decisions");
    let native = send(
        "systemone",
        json!({"model":"jev/jev","state":"direct","questions":{},"vendor_extension":[1,2]})
            .to_string(),
    )
    .await?;
    assert_eq!(native.text().await?, "{\"native\":true}");
    assert_eq!(requests.try_recv()?, "/fallback/systemone");

    let evaluation = send("systemone", json!({"model":"vercel/typesafe-ai/jev","state":"Invoice for 42",
        "questions":{"valid":{"type":"noul"},"category":{"type":"choice","criteria":["invoice","other"]}}}).to_string())
        .await?.error_for_status()?;
    let evaluation: Value =
        nextjson::from_slice(&evaluation.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(
        evaluation.pointer("/answers/valid/type"),
        Some(&json!("noul"))
    );
    assert_eq!(
        evaluation.pointer("/answers/valid/noul"),
        Some(&json!(0.95))
    );
    assert_eq!(
        evaluation.pointer("/answers/category/confidence"),
        Some(&json!(0.75))
    );
    assert_eq!(evaluation.pointer("/usage/input_tokens"), Some(&json!(40)));
    assert_eq!(requests.try_recv()?, "/v4/ai/evaluation-model");

    let evaluation = send(
        "decisions",
        json!({"model":"vercel/typesafe-ai/jev","input":"Invoice for 42",
        "questions":[{"type":"predicate","name":"valid"},{"type":"choice","name":"category",
            "choices":[{"value":"invoice"},{"value":"other"}]}]})
        .to_string(),
    )
    .await?
    .error_for_status()?;
    let evaluation: Value =
        nextjson::from_slice(&evaluation.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(
        evaluation.pointer("/answers/0/probability"),
        Some(&json!(0.95))
    );
    assert_eq!(
        evaluation.pointer("/answers/1/choice"),
        Some(&json!("invoice"))
    );
    assert_eq!(evaluation.pointer("/usage/total_tokens"), Some(&json!(41)));
    assert_eq!(requests.try_recv()?, "/v4/ai/evaluation-model");

    let clef = send(
        "decisions",
        json!({"model":"workers/@cf/cloudflare/clef","input":"receipt",
        "questions":[{"type":"predicate","name":"valid"}]})
        .to_string(),
    )
    .await?
    .error_for_status()?;
    let clef: Value = nextjson::from_slice(&clef.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(clef.pointer("/answers/0/probability"), Some(&json!(0.95)));
    assert_eq!(clef.pointer("/usage/total_tokens"), Some(&json!(20)));
    assert_eq!(
        requests.try_recv()?,
        "/client/v4/accounts/team7/ai/run/@cf/cloudflare/clef"
    );

    let system_one = json!({"model":"openai/luna","state":{"document":123},"images":["https://example.org/receipt.png"],"questions":{
        "z":{"type":"noul","instructions":"Readable?"},"a":{"type":"choice","criteria":{"second":"Corresponding page","first":null}},
        "work":{"type":"score","criteria":["small","large"]}
    }});
    let reply = send("systemone", system_one.to_string())
        .await?
        .error_for_status()?;
    assert_eq!(
        reply.headers().get("x-request-id").unwrap().to_str()?,
        "fixture"
    );
    assert!(!reply.headers().contains_key("set-cookie"));
    let reply: Value = nextjson::from_slice(&reply.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(reply.pointer("/answers/z/noul"), Some(&json!(0.75)));
    assert_eq!(
        reply["answers"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["z", "a", "work"]
    );
    assert_eq!(reply.pointer("/answers/a/choice"), Some(&json!("first")));
    assert_eq!(
        reply.pointer("/answers/work/probabilities/large"),
        Some(&json!(0.9))
    );
    assert_eq!(reply.pointer("/usage/output_tokens"), Some(&json!(4)));
    assert_eq!(requests.try_recv()?, "/native/decisions");

    let request = json!({"model":"group/judges","prompt_cache_key":"cache","input":[
        {"role":"user","content":[{"type":"input_text","text":"A receipt"},{"type":"input_json","data":{"total":42}},
            {"type":"input_image","image_url":"data:image/png;base64,AAAA"}]},
        {"role":"assistant","content":[{"type":"refusal","refusal":"Unable to read it"}]}
    ],"questions":[{"type":"predicate","instructions":"Valid?"},{"type":"choice","name":"choice","choices":[{"value":true,"description":"Approved"},{"value":false}]},
        {"type":"score","name":"work","levels":[{"label":"small"},{"label":"large","description":"Extensive"}]},{"type":"predicate","name":"question_1"}]});
    let reply = send("decisions", request.to_string())
        .await?
        .error_for_status()?;
    let reply: Value = nextjson::from_slice(&reply.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(reply.pointer("/answers/0/name"), Some(&Value::Null));
    assert_eq!(reply.pointer("/answers/0/probability"), Some(&json!(0.25)));
    assert_eq!(reply.pointer("/answers/1/choice"), Some(&json!(true)));
    assert_eq!(
        reply.pointer("/answers/1/probabilities/1/value"),
        Some(&json!(false))
    );
    assert_eq!(
        reply.pointer("/answers/2/probabilities/1/label"),
        Some(&json!("large"))
    );
    assert_eq!(reply.pointer("/answers/3/type"), Some(&json!("refusal")));
    assert_eq!(reply.pointer("/usage/total_tokens"), Some(&json!(15)));
    assert_eq!(requests.try_recv()?, "/native/decisions");
    assert_eq!(requests.try_recv()?, "/fallback/systemone");

    let rejected = send("decisions", json!({"model":"jev/jev","input":[{"type":"function_call","name":"search"}],"questions":[{"type":"predicate"}]}).to_string()).await?;
    assert_eq!(rejected.status().as_u16(), 400);
    assert!(rejected.text().await?.contains("input[0]"));
    let rejected = send("systemone", json!({"model":"openai/luna","state":"test","audio":["data:audio/wav;base64,AAAA"],"questions":{"x":{"type":"noul"}}}).to_string()).await?;
    assert_eq!(rejected.status().as_u16(), 400);
    assert!(rejected.text().await?.contains("audio"));
    assert_eq!(
        send(
            "chat/completions",
            json!({"model":"vercel/typesafe-ai/jev"}).to_string()
        )
        .await?
        .status()
        .as_u16(),
        400
    );
    assert_eq!(
        send("decisions", json!({"model":"chat/m"}).to_string())
            .await?
            .status()
            .as_u16(),
        400
    );
    assert!(requests.try_recv().is_err());
    gateway.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn generated_groups_route_real_turns_and_skip_unnecessary_classification() -> Result<()> {
    use crabforge_test_support::server::{IntoResponse, Json};
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let (seen, mut attempts) = tokio::sync::mpsc::unbounded_channel();
    let decisions = seen.clone();
    let app = Router::new()
        .route("/judge/decisions", post(move |Incoming { body, .. }| {
            let decisions = decisions.clone();
            async move {
                let value: Value = nextjson::from_slice(&body).unwrap();
                let message = value.pointer("/input/0/content/0/data/message").unwrap().as_str().unwrap();
                decisions.send("judge".to_owned()).unwrap();
                let choice = if message == "Design the migration" { "1" } else { "2" };
                Json(json!({"answers":[{"type":"choice","name":"intent","choice":choice,"confidence":1.0}]}))
            }
        }))
        .route("/chat/chat/completions", post(move |Incoming { body, .. }| {
            let seen = seen.clone();
            async move {
                let value: Value = nextjson::from_slice(&body).unwrap();
                let model = value["model"].as_str().unwrap();
                seen.send(model.to_owned()).unwrap();
                if model == "mini" && value["messages"][0]["content"] == json!("Retry elsewhere") {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
                Json(json!({"choices":[{"message":{"role":"assistant","content":model}}]})).into_response()
            }
        }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let dir = tempdir()?;
    let mut cfg = Config::parse(
        &json!({"listen":"127.0.0.1:0","providers":[
        {"id":"judge","models":["decide"],"endpoints":{"decisions":format!("http://{addr}/judge")}},
        {"id":"chat","models":["large","mini"],"endpoints":{"chat":format!("http://{addr}/chat")},
         "catalog_specs":{"large":{"modalities":{"input":["text","image"],"output":["text"]}}}}
    ],"model_prices":{"chat/large":{"input":1,"output":20},"chat/mini":{"input":1,"output":3}}})
        .to_string(),
    )?;
    let smart = cfg.add_template("smart", "")?;
    let low = cfg.add_template("thrifty", "")?;
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_json()?)?;
    let gateway = Service::start(dir.path()).await?;
    let token = config::token(dir.path())?;
    let client = crabforge_test_support::Client::default();
    let url = format!("http://{}/v1/chat/completions", gateway.addr);
    let image = json!([{"type":"text","text":"Read this"},{"type":"image_url","image_url":{"url":"data:image/png;base64,AA=="}}]);
    for (group, content, effort, expected) in [
        (
            &smart,
            json!("Design the migration"),
            "medium",
            vec!["judge", "large"],
        ),
        (&smart, json!("List files"), "medium", vec!["judge", "mini"]),
        (
            &smart,
            json!("You are performing a CONTEXT CHECKPOINT COMPACTION."),
            "medium",
            vec!["mini"],
        ),
        (&smart, image.clone(), "medium", vec!["large"]),
        (&low, image, "low", vec!["large"]),
        (&low, json!("Investigate"), "high", vec!["large"]),
        (&low, json!("Small change"), "medium", vec!["mini"]),
        (
            &low,
            json!("Retry elsewhere"),
            "medium",
            vec!["mini", "large"],
        ),
    ] {
        let body = json!({"model":format!("group/{group}"),"reasoning_effort":effort,"messages":[{"role":"user","content":content}]});
        let response = client
            .post(&url)
            .bearer_auth(&token)
            .body(body.to_string())
            .send()
            .await?
            .error_for_status()?;
        let reply: Value =
            nextjson::from_slice(&response.bytes().await?).map_err(anyhow::Error::msg)?;
        let order = std::iter::from_fn(|| attempts.try_recv().ok()).collect::<Vec<_>>();
        assert_eq!(order, expected, "{body}");
        assert_eq!(
            reply["choices"][0]["message"]["content"],
            json!(expected.last().unwrap())
        );
    }
    gateway.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn decision_classifier_applies_native_confidence_and_keeps_automatic_effort() -> Result<()> {
    use crabforge_test_support::server::Json;
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let (seen, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().observe(seen)
        .route("/judge/decisions", post(|Incoming { body, .. }: Incoming| async move {
            let value: Value = nextjson::from_slice(&body).unwrap();
            assert_eq!(value["model"], json!("gpt-6-luna"));
            let message = value.pointer("/input/0/content/0/data/message").unwrap().as_str().unwrap();
            assert_eq!(value.pointer("/questions/0/name"), Some(&json!("intent")));
            let intent = if message == "Declined" {
                json!({"type":"refusal","name":"intent"})
            } else {
                json!({"type":"choice","name":"intent","choice":"1","confidence":0.9,
                    "probabilities":[{"value":"1","probability":0.65},{"value":"0","probability":0.35}]})
            };
            let mut answers = vec![intent];
            if let Some(name) = value.pointer("/questions/1/name") {
                assert_eq!(name, &json!("effort"));
                answers.push(json!({"type":"score","name":"effort","score":2.0}));
            }
            Json(json!({"answers":answers}))
        }))
        .route("/chat/chat/completions", post(|Incoming { body, .. }: Incoming| async move {
            let value: Value = nextjson::from_slice(&body).unwrap();
            let model = value["model"].as_str().unwrap();
            if model == "backup" {
                return Json(json!({"choices":[{"message":{"content":"1"}}]}));
            }
            Json(json!({"selected":model,"effort":value.get("reasoning_effort")}))
        }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let dir = tempdir()?;
    let members = json!(["chat/usual", "chat/review"]);
    let rule = json!([{"intent":"Review a report","use":"chat/review"}]);
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"judge","models":["gpt-6-luna"],"endpoints":{"decisions":format!("http://{addr}/judge")}},
        {"id":"chat","models":["usual","review","backup"],"endpoints":{"chat":format!("http://{addr}/chat")},
            "model_reasoning_levels":{"usual":["medium","high"],"review":["medium","high"]}}
    ],"groups":{"default":members,"zero":members,"recover":members},"group_rules":{"default":rule,"zero":rule,"recover":rule},
      "group_classifiers":{
        "default":{"classifier":"judge/gpt-6-luna","effort":"auto"},
        "zero":{"classifier":"judge/gpt-6-luna","intentSure":0},
        "recover":{"classifier":"judge/gpt-6-luna","classifierMore":["chat/backup"]}
    }});
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let gateway = Service::start(dir.path()).await?;
    let token = config::token(dir.path())?;
    let url = format!("http://{}/v1/chat/completions", gateway.addr);
    let client = crabforge_test_support::Client::default();
    for (group, message, model, effort) in [
        ("default", "Review", "usual", "high"),
        ("zero", "Review", "review", "medium"),
        ("recover", "Declined", "review", "medium"),
    ] {
        let body = json!({"model":format!("group/{group}"),"reasoning_effort":"medium","messages":[{"role":"user","content":message}]});
        let reply = client
            .post(&url)
            .bearer_auth(&token)
            .body(body.to_string())
            .send()
            .await?
            .error_for_status()?;
        let reply: Value =
            nextjson::from_slice(&reply.bytes().await?).map_err(anyhow::Error::msg)?;
        assert_eq!(reply["selected"], json!(model));
        assert_eq!(reply["effort"], json!(effort));
        assert_eq!(requests.try_recv()?, "/judge/decisions");
        if group == "recover" {
            assert_eq!(requests.try_recv()?, "/chat/chat/completions");
        }
        assert_eq!(requests.try_recv()?, "/chat/chat/completions");
    }
    assert!(requests.try_recv().is_err());
    gateway.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn native_endpoints_follow_models_aliases_and_enabled_group_members() -> Result<()> {
    let root = tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"both","models":["gpt-5"],"catalog_specs":{"gpt-5":{"credits":{"rate":0.03,"rate_was":0.29}}},"contexts":{"*":8192},"endpoints":{"responses":"https://api.openai.com/v1","chat":"https://api.openai.com/v1"}},
        {"id":"response","models":["r"],"free_models":["r"],"endpoints":{"responses":"http://127.0.0.1:1/v1"}},
        {"id":"text","models":["claude-a"],"endpoints":{"chat":"http://127.0.0.1:1/v1","anthropic":"http://127.0.0.1:1"}}],
        "model_prices":{"both/gpt-5":{"input":1.5,"output":5}},
        "groups":{"pool":["both/gpt-5","response/r"],"paused":["text/claude-a"],"outer":["group/pool","group/paused","text/claude-a"],"mixed":["group/pool","text/claude-a"]},
        "group_off":{"outer":["text/claude-a"]},"disabled_groups":["paused"],"former_groups":{"old":"outer"}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let svc = Service::start(root.path()).await?;
    let http = crabforge_test_support::Client::default();
    let key = config::token(root.path())?;
    let url = format!("http://{}/v1/models", svc.addr);
    let get = |url: String| http.get(url).bearer_auth(&key);
    let catalog: Value = nextjson::from_slice(
        &get(url.clone())
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?,
    )
    .map_err(anyhow::Error::msg)?;
    for (id, paths, preferred) in [
        (
            "gpt-5",
            json!(["/v1/chat/completions", "/v1/responses"]),
            json!("/v1/responses"),
        ),
        (
            "text/claude-a",
            json!(["/v1/chat/completions", "/v1/messages"]),
            json!("/v1/messages"),
        ),
        (
            "group/outer",
            json!(["/v1/responses"]),
            json!("/v1/responses"),
        ),
        (
            "group/old",
            json!(["/v1/responses"]),
            json!("/v1/responses"),
        ),
        ("group/mixed", json!([]), Value::Null),
        (
            "response/r",
            json!(["/v1/responses"]),
            json!("/v1/responses"),
        ),
    ] {
        let detail: Value = nextjson::from_slice(
            &get(format!("{url}/{id}"))
                .send()
                .await?
                .error_for_status()?
                .bytes()
                .await?,
        )
        .map_err(anyhow::Error::msg)?;
        assert_eq!(detail["native_endpoints"], paths, "{id}");
        if id == "gpt-5" {
            assert_eq!(
                detail["pricing"],
                json!({"prompt":"0.0000015","completion":"0.000005"})
            );
            assert_eq!(detail["context_window"], json!(8192));
            assert_eq!(detail["rate"].as_f64(), Some(0.03));
            assert_eq!(detail["rateWas"].as_f64(), Some(0.29));
            assert_eq!(detail["free"], json!(false));
        } else if id == "response/r" {
            assert_eq!(detail["rate"].as_f64(), Some(0.));
            assert_eq!(detail["rateWas"].as_f64(), Some(0.));
            assert_eq!(detail["free"], json!(true));
        } else {
            assert!(detail.get("pricing").is_none());
            assert!(
                ["rate", "rateWas", "free"]
                    .iter()
                    .all(|key| detail.get(key).is_none())
            );
        }
        assert_eq!(
            detail.get("preferred_endpoint"),
            (!preferred.is_null()).then_some(&preferred),
            "{id}"
        );
        let listed = catalog["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == json!(id));
        assert_eq!(listed, (id != "group/old").then_some(&detail));
    }
    svc.stop().await;
    Ok(())
}

#[tokio::test]
async fn cheap_route_uses_estimated_context_but_settles_at_reported_usage() -> Result<()> {
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let app = Router::new().route("/v1/chat/completions", post(|Incoming {body,..}| async move {
        let request: Value = nextjson::from_slice(&body).unwrap();
        ([("content-type","application/json")],json!({"model":request["model"],"usage":{"prompt_tokens":101,"completion_tokens":10}}).to_string())
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"a","models":["short"],"price_rate":0.5,"endpoints":{"chat":base}},
        {"id":"b","models":["flat"],"endpoints":{"chat":base}}],
        "groups":{"cost":["b/flat","a/short"]},"group_quota":{"cost":"cheap"},
        "model_prices":{"a/*":{"input":3,"output":3},"b/flat":{"input":2,"output":2}},
        "model_price_tiers":{"a/*":[{"above":100,"prices":{"input":10,"output":12}}]}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let svc = Service::start(root.path()).await?;
    let key = config::token(root.path())?;
    let http = crabforge_test_support::Client::default();
    for (size, expected, cost) in [(400, "short", 565.), (404, "flat", 222.)] {
        let body =
            json!({"model":"group/cost","messages":[{"role":"user","content":"x".repeat(size)}]});
        let response = http
            .post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(&key)
            .body(body.to_string())
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        assert!(response.contains(expected), "{response}");
        let attempts = svc.attempts().1;
        assert_eq!(attempts[0].tokens.unwrap().estimated_usd, Some(cost / 1e6));
    }
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn group_ranking_considers_prices_context_and_recent_stream_speed() -> Result<()> {
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let first_seen = std::sync::Arc::new(tokio::sync::Notify::new());
    let release = first_seen.clone();
    let app = Router::new().route(
        "/v1/chat/completions",
        post(move |Incoming { body, .. }| {
            let release = release.clone();
            async move {
                let request: Value = nextjson::from_slice(&body).unwrap();
                let model = request["model"].as_str().unwrap().to_owned();
                let first = format!(
                    "data: {}\n\n",
                    json!({"choices":[{"delta":{"content":model}}]})
                );
                let tokens = if model == "large" { 2 } else { 201 };
                let stream = stream::once(async move { Ok::<_, Infallible>(Bytes::from(first)) })
                    .chain(stream::once(async move {
                        // Keep the two events in different reads even on a busy test host.
                        release.notified().await;
                        tokio::time::sleep(Duration::from_millis(15)).await;
                        Ok(Bytes::from(format!(
                            "data: {}\n\ndata: [DONE]\n\n",
                            json!({"usage":{"prompt_tokens":42,"completion_tokens":tokens}})
                        )))
                    }));
                (
                    [("content-type", "text/event-stream")],
                    Body::from_stream(stream),
                )
            }
        }),
    );
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"p","models":["small","large","free","unknown"],
        "contexts":{"large":1000},"free_models":["free","large"],"endpoints":{"chat":base},
        "catalog_specs":{"small":{"context_window":100,"prices":{"input":2,"output":3,"cache_read":0.1}},"large":{"context_window":10,"prices":{"input":0,"output":0}}}}],
        "groups":{"cheap":["p/unknown","p/large","p/small"],"free":["p/large","p/free"],"small":["p/unknown","p/large","p/small"],"fast":["p/large","p/small"],
            "first":["p/small","group/long"],"long":["p/large"],"fixed":["p/small","p/large"],"pinned":["p/small","p/large"]},
        "group_context":{"first":"smallest","long":10,"fixed":1000000},"group_picks":{"pinned":"p/small"},
        "group_quota":{"cheap":"cheap","free":"free","small":"small","fast":"fast"},
        "model_prices":{"p/large":{"input":2,"output":3,"cache_read":1}}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let svc = Service::start(root.path()).await?;
    let key = config::token(root.path())?;
    let http = crabforge_test_support::Client::default();
    for (group, size, expected) in [
        ("small", 4, "small"),
        ("small", 1000, "large"),
        ("cheap", 4, "small"),
        ("free", 4, "free"),
        ("fast", 4, "small"),
        ("first", 376, "small"),
        ("first", 380, "large"),
        ("fixed", 380, "large"),
        ("pinned", 380, "small"),
        ("small", 380, "large"),
    ] {
        let body = json!({"model":format!("group/{group}"),"stream":true,"messages":[{"role":"user","content":"x".repeat(size)}]});
        let mut response = http
            .post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(&key)
            .body(body.to_string())
            .send()
            .await?
            .error_for_status()?;
        let first = response.chunk().await?.expect("first content event");
        first_seen.notify_one();
        let response = format!("{}{}", std::str::from_utf8(&first)?, response.text().await?);
        assert!(
            response.contains(&format!("\"content\":\"{expected}\"")),
            "{group} returned {response}"
        );
    }
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn long_turns_exhaust_fitting_leaves_before_shorter_nested_fallbacks() -> Result<()> {
    let dir = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let url = format!("http://{}/v1", listener.local_addr()?);
    let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = calls.clone();
    let mock = Router::new().route("/v1/chat/completions",post(move |Incoming{body,..}| {
        let request:Value = nextjson::from_slice(&body).unwrap();
        let model = request["model"].as_str().unwrap().to_owned();
        seen.lock().unwrap().push(model.clone());
        async move {
            let status = match model.as_str() {
                "busy" => StatusCode::SERVICE_UNAVAILABLE,
                "limited" => StatusCode::TOO_MANY_REQUESTS,
                _ => StatusCode::OK,
            };
            (status, [("content-type","application/json"),("retry-after","60")], json!({"model":model,"choices":[{"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}).to_string())
        }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, mock));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"api","models":["short","busy","long","unknown","limited","judge"],"endpoints":{"chat":url},
        "contexts":{"short":100,"busy":200,"long":300,"limited":500}}],
        "groups":{"nested":["api/short","api/busy"],"sticky":["group/nested","api/long"],"strict":["api/short","api/long"],"missing":["api/unknown","api/long"],
            "warm":["api/limited","api/long"],"decide":["api/short","api/limited"],"outer":["group/decide","api/long"],"tools":["api/short","api/long"]},
        "group_rules":{"decide":[{"use":"api/short","intent":"simple task"}]},
        "group_classifiers":{"decide":{"classifier":"api/judge"}},"group_quota":{"decide":"cheap"},
        "group_affinity":{"sticky":"session","strict":"strict"},"group_context":{"nested":500,"sticky":25}});
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let svc = Service::start(dir.path()).await?;
    let key = config::token(dir.path())?;
    let client = crabforge_test_support::Client::default();
    for (name, tokens, expected) in [
        ("sticky", 94, &["short"][..]),
        ("sticky", 95, &["busy", "long"]),
        ("sticky", 1, &["long"]),
        ("strict", 1, &["short"]),
        ("strict", 95, &["short"]),
        ("missing", 110, &["unknown"]),
        ("nested", 195, &["busy", "short"]),
        ("warm", 20, &["limited", "long"]),
        // A cooled-down large model must not make the subgroup look viable
        // or trigger its classifier before the fitting sibling succeeds.
        ("outer", 95, &["long"]),
        ("outer", 94, &["judge", "short"]),
    ] {
        let data = json!({"model":format!("group/{name}"),"messages":[{"role":"user","content":"x".repeat(tokens*4)}]});
        client
            .post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(&key)
            .header("x-crabforge-session", "long-turn")
            .body(data.to_string())
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        assert_eq!(
            std::mem::take(&mut *calls.lock().unwrap()),
            expected,
            "{name} with {tokens} tokens"
        );
    }
    // The prompt and namespaced call take 12 bytes. A 368-byte tool
    // result reaches 95 tokens whether Codex sends a string or text blocks.
    let prompt = json!({"role":"user","content":"look"});
    let call = json!({"type":"function_call","namespace":"web","name":"run","arguments":"{}","call_id":"a"});
    let history = |output: Value| json!([prompt,call,{"type":"function_call_output","call_id":"a","output":output}]);
    let prefix = "界".repeat(120);
    let tools = json!([{"type":"namespace","name":"web","tools":[{"type":"function","name":"run","description":"x".repeat(380)}]}]);
    for (input, expected) in [
        (history(json!(format!("{prefix}1234567"))), "short"),
        (history(json!(format!("{prefix}12345678"))), "long"),
        (
            history(
                json!([{"type":"input_text","text":prefix},{"type":"input_text","text":"1234567"}]),
            ),
            "short",
        ),
        (
            history(
                json!([{"type":"input_text","text":prefix},{"type":"input_text","text":"12345678"}]),
            ),
            "long",
        ),
        (
            json!([{"type":"additional_tools","role":"developer","tools":tools},prompt]),
            "long",
        ),
    ] {
        client
            .post(format!("http://{}/v1/responses", svc.addr))
            .bearer_auth(&key)
            .body(json!({"model":"group/tools","input":input}).to_string())
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        assert_eq!(std::mem::take(&mut *calls.lock().unwrap()), [expected]);
    }
    // Messages uses a structured input and nests the result in a user turn.
    // The prompt, name and {"q":"界"} take 18 UTF-8 bytes together.
    for (tail, expected) in [("1", "short"), ("12", "long")] {
        for output in [
            json!(format!("{prefix}{tail}")),
            json!([{"type":"text","text":prefix},{"type":"text","text":tail}]),
        ] {
            let body = json!({"model":"group/tools","max_tokens":8,"messages":[prompt,
                {"role":"assistant","content":[{"type":"tool_use","name":"run","id":"a","input":{"q":"界"}}]},
                {"role":"user","content":[{"type":"tool_result","tool_use_id":"a","content":output}]}]});
            client
                .post(format!("http://{}/v1/messages", svc.addr))
                .bearer_auth(&key)
                .body(body.to_string())
                .send()
                .await?
                .error_for_status()?
                .text()
                .await?;
            assert_eq!(std::mem::take(&mut *calls.lock().unwrap()), [expected]);
        }
    }
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn session_route_tracks_fallback_and_stream_outcomes_before_transport_eof() -> Result<()> {
    use crabforge_core::usage::history;
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let (release, ready) = watch::channel(false);
    let app = Router::new().route("/{id}/chat/completions",post(move |Incoming{param,body,..}| {
        let mut ready=ready.clone();
        async move {
            let status=if param=="busy" {StatusCode::SERVICE_UNAVAILABLE} else {StatusCode::OK};
            let s=async_stream::stream! {
                if status.is_success() {
                    yield Ok::<_,Infallible>(Bytes::from_static(b"data: {\"usage\":{\"prompt_tokens\":7}}\n\n"));
                    let req:Value=nextjson::from_slice(&body).unwrap();
                    match req["messages"][0]["content"].as_str().unwrap(){
                        "ok"=>{
                            ready.wait_for(|v| *v).await.unwrap();
                            yield Ok(Bytes::from_static(b"data: {\"service_tier\":\"default\",\"usage\":{\"credit\":0},\"choices\":[{\"finish_reason\":\"stop\"}]}\n\n"));
                            yield Ok(Bytes::from_static(b"data: [DONE]\n\n"));
                            std::future::pending::<()>().await;
                        }
                        "error"=>yield Ok(Bytes::from_static(b"event: error\ndata: {\"error\":{}}\n\n")),
                        "drop"=>std::future::pending::<()>().await,
                        _=>yield Ok(Bytes::from_static(b"data: {")),
                    }
                }
            };
            (status,[("content-type","text/event-stream")],Body::from_stream(s))
        }
    }));
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","usage_history":true,"providers":[
        {"id":"busy","models":["m"],"endpoints":{"chat":format!("http://{addr}/busy")}},
        {"id":"p","models":["m"],"upstream_names":{"*":"relay/*-fast"},"endpoints":{"chat":format!("http://{addr}/ok")}}],
        "groups":{"work":["p/m","busy/m"]},"former_groups":{"past":"work"},
        "group_affinity":{"work":"strict"},"group_rules":{"work":[{"use":"busy/m","agents":["claude"]}]}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let svc = Service::start(root.path()).await?;
    let token = config::token(root.path())?;
    let client = crabforge_test_support::Client::default();
    let base = format!("http://{}/v1", svc.addr);
    let get = |q: &str| {
        client
            .get(format!("{base}/crabforge/route?{q}"))
            .bearer_auth(&token)
            .send()
    };
    let send = |session: &str, action: &str| {
        client.post(format!("{base}/chat/completions")).bearer_auth(&token)
        .header("user-agent","claude-cli/2.1").header("x-magpie-session",session)
        .body(json!({"model":"group/past","stream":true,"service_tier":"priority","messages":[{"role":"user","content":action}]}).to_string()).send()
    };
    let parse = async |response: crabforge_test_support::Response| -> Result<Value> {
        assert_eq!(
            response.headers().get("cache-control").unwrap().to_str()?,
            "no-store"
        );
        nextjson::from_slice(&response.error_for_status()?.bytes().await?)
            .map_err(anyhow::Error::msg)
    };
    assert_eq!(
        client
            .get(format!("{base}/magpie/route?session=s"))
            .send()
            .await?
            .status()
            .as_u16(),
        401
    );
    for bad in [
        "session=",
        "session=s&session=t",
        "session=s&wait=61",
        "after=4",
    ] {
        assert_eq!(get(bad).await?.status().as_u16(), 400);
    }
    assert!(parse(get("session=s").await?).await?["route"].is_null());
    let mut stream = send("s", "ok").await?.error_for_status()?;
    assert!(stream.chunk().await?.is_some());
    let snapshot = parse(get("session=s").await?).await?;
    let route = &snapshot["route"];
    assert_eq!(route["asked"], json!("group/past"));
    assert_eq!(route["tier_asked"], json!("priority"));
    assert_eq!(route["tries"][0]["tier"], json!("priority"));
    assert!(route["tries"][0]["tier_served"].is_null());
    assert_eq!(route["group"], json!("work"));
    assert_eq!(route["rule"]["index"], json!(0));
    assert_eq!(route["tries"][0]["status"], json!(503));
    assert!(route["tries"][0]["wire"].is_null());
    assert_eq!(route["tries"][1]["wire"], json!("relay/m-fast"));
    assert!(route["credits"].is_null());
    assert_eq!(route["model"], json!("p/m"));
    assert_eq!(route["done"], json!(false));
    assert!(parse(get("session=other").await?).await?["route"].is_null());
    assert_eq!(send("s", "ok").await?.status().as_u16(), 503);
    let follow = format!(
        "{base}/magpie/route?session=s&after={}&wait=5",
        snapshot["seq"]
    );
    let (result, ()) = tokio::join!(client.get(follow).bearer_auth(&token).send(), async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        release.send_replace(true);
    });
    let done = parse(result?).await?;
    assert_eq!(done["route"]["served"], json!("p/m"));
    assert_eq!(done["route"]["tries"][1]["tier"], json!("priority"));
    assert_eq!(done["route"]["tries"][1]["tier_served"], json!("default"));
    assert_eq!(done["route"]["tries"][1]["upstream_stop"], json!("stop"));
    assert_eq!(done["route"]["credits"].as_f64(), Some(0.));
    assert_eq!(done["route"]["tries"][1]["credits"].as_f64(), Some(0.));
    assert_eq!(done["route"]["tokens"]["input"], json!(7));
    drop(stream);
    for (action, expected) in [
        ("error", "failed"),
        ("truncated", "incomplete"),
        ("drop", "cancelled"),
    ] {
        let mut stream = send(action, action).await?.error_for_status()?;
        if action == "drop" {
            assert!(stream.chunk().await?.is_some());
            drop(stream);
        } else {
            stream.bytes().await?;
        }
        let mut report = parse(get(&format!("session={action}")).await?).await?;
        if report["route"]["done"] == json!(false) {
            report = parse(get(&format!("session={action}&after={}&wait=3", report["seq"])).await?)
                .await?;
        }
        assert_eq!(report["route"]["body_error"], json!(expected), "{report}");
        assert!(report["route"]["served"].is_null());
    }
    svc.stop().await;
    upstream.abort();
    let report = history::report(root.path(), 1, "session")?.total;
    assert_eq!(
        (
            report.requests,
            report.attempts,
            report.retried,
            report.failed,
            report.cancelled
        ),
        (4, 8, 1, 2, 1)
    );
    assert_eq!(report.tokens.input, Some(28));
    Ok(())
}

#[tokio::test]
async fn otlp_groups_attempts_omits_private_data_and_drains_on_stop() -> Result<()> {
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}", listener.local_addr()?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let dropped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let app=Router::new().route("/{provider}/chat/completions",post(|Incoming{param,..}|async move {
        if param=="busy" {return (StatusCode::SERVICE_UNAVAILABLE,"{}".to_owned());}
        (StatusCode::OK,json!({"choices":[{"message":{"content":"private-reply"}}],"usage":{"prompt_tokens":10,"completion_tokens":4}}).to_string())
    })).route("/collector/v1/{signal}",post(move |Incoming{param,headers,body,..}| {
        assert_eq!(headers.get("content-type").unwrap().to_str().unwrap(),"application/json");
        assert!(!headers.contains_key("authorization"));
        let retry=param=="traces" && !dropped.swap(true,std::sync::atomic::Ordering::Relaxed);
        tx.send((param,nextjson::from_slice::<Value>(&body).unwrap())).unwrap();
        async move { (if retry {StatusCode::SERVICE_UNAVAILABLE}else{StatusCode::OK},"{}") }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","otel_enabled":true,"otel_metrics":true,"otel_endpoint":format!("{base}/collector/"),
        "providers":[{"id":"busy","models":["m"],"endpoints":{"chat":format!("{base}/busy")}},
         {"id":"ok","models":["m"],"endpoints":{"chat":format!("{base}/ok")}}],
        "model_prices":{"ok/m":{"input":2,"output":4}},"groups":{"g":["busy/m","ok/m"]}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let service = Service::start(root.path()).await?;
    let key = config::token(root.path())?;
    let trace = "01abcdef0123456789abcdef01234567";
    let parent = "ab0123456789cdef";
    let response = crabforge_test_support::Client::default()
        .post(format!("http://{}/v1/chat/completions", service.addr))
        .bearer_auth(&key)
        .header("x-session-id", "private-session")
        .header("user-agent", "private-product/2")
        .header("traceparent", format!("00-{trace}-{parent}-01"))
        .body(r#"{"model":"group/g","messages":[{"role":"user","content":"private-prompt"}]}"#)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(response.contains("private-reply"));
    service.stop().await;
    assert!(!root.path().join("usage").exists());
    let mut traces = Vec::new();
    let mut metrics = Vec::new();
    while let Ok((signal, payload)) = rx.try_recv() {
        let text = payload.to_string();
        assert!(!text.contains("private-") && !text.contains(&key));
        match signal.as_str() {
            "traces" => traces.push(payload),
            "metrics" => metrics.push(payload),
            _ => panic!("unexpected signal"),
        }
    }
    assert_eq!(traces.len(), 2);
    assert_eq!(traces[0], traces[1]);
    let spans = traces[0]
        .pointer("/resourceSpans/0/scopeSpans/0/spans")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(spans.len(), 3);
    assert!(spans.iter().all(|s| s["traceId"] == json!(trace)));
    assert_eq!(spans[2]["parentSpanId"], json!(parent));
    for child in &spans[..2] {
        assert_eq!(child["parentSpanId"], spans[2]["spanId"]);
    }
    assert_eq!(spans[0]["status"]["code"], json!(2));
    assert_eq!(spans[1]["status"]["code"], json!(1));
    assert!(spans[1].to_string().contains("crabforge.estimated_usd"));
    assert!(!spans[2].to_string().contains("gen_ai.usage"));
    assert_eq!(metrics.len(), 1);
    let histograms = metrics[0]
        .pointer("/resourceMetrics/0/scopeMetrics/0/metrics")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(histograms.len(), 2);
    let points = histograms[1]["histogram"]["dataPoints"].as_array().unwrap();
    assert_eq!(points.len(), 2);
    assert_eq!(
        points
            .iter()
            .map(|p| p["sum"].as_f64().unwrap())
            .sum::<f64>(),
        14.0
    );
    server.abort();
    Ok(())
}

#[tokio::test]
async fn scoped_stream_budget_settles_before_eof_and_filters_group_members_after_restart()
-> Result<()> {
    use crabforge_core::gateway::keys::{budget, manage_with_secret};
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let (sent, mut calls) = tokio::sync::mpsc::unbounded_channel();
    let app=Router::new().route("/{provider}/chat/completions",post(move |Incoming{param,..}|{
        sent.send(param).unwrap();
        async move{
            let stream=async_stream::stream!{
                yield Ok::<_,Infallible>(Bytes::from_static(b"data: {\"usage\":{\"prompt_tokens\":8,\"completion_tokens\":2}}\n\ndata: [DONE]\n\n"));
                std::future::pending::<()>().await;
            };
            ([("content-type","text/event-stream")],Body::from_stream(stream))
        }
    }));
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"a","models":["m"],"endpoints":{"chat":format!("http://{addr}/a")}},
        {"id":"b","models":["n"],"endpoints":{"chat":format!("http://{addr}/b")}}],
        "groups":{"outer":["group/inner"],"inner":["a/m","b/n"]},"model_prices":{"a/m":{"input":1,"output":2}}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let secret = "existing-client-key";
    let key = manage_with_secret(
        root.path(),
        "add",
        "",
        "Remote",
        vec![],
        vec![],
        Some(secret),
    )?;
    let id = key["id"].as_str().unwrap();
    budget::configure(root.path(), id, "total", Some(100), None, false)?;
    budget::edit(
        root.path(),
        id,
        "total",
        budget::Options {
            models: vec!["a/*".into()],
            cost: Some(0.000012),
            add: true,
            ..Default::default()
        },
    )?;
    let client = crabforge_test_support::Client::default();
    let post = |svc: &Service, model: &str| {
        client
            .post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(secret)
            .body(json!({"model":model,"messages":[],"stream":true}).to_string())
            .send()
    };
    let status = async |svc: &Service| -> Result<Value> {
        let data = client
            .get(format!("http://{}/v1/magpie/limit", svc.addr))
            .bearer_auth(secret)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        nextjson::from_slice(&data).map_err(anyhow::Error::msg)
    };
    let svc = Service::start(root.path()).await?;
    let stream = post(&svc, "group/outer").await?.error_for_status()?;
    assert_eq!(calls.recv().await.as_deref(), Some("a"));
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let value = status(&svc).await?;
            if value["limit"]["spent"] == json!(true) {
                assert_eq!(value["limit"]["models"], json!(["a/*"]));
                assert_eq!(value["limit"]["leftCost"].as_f64(), Some(0.));
                assert_eq!(value["limits"][0]["reservedTokens"], json!(0));
                break Ok::<_, anyhow::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await??;
    drop(stream);
    svc.stop().await;
    let svc = Service::start(root.path()).await?;
    assert_eq!(post(&svc, "m").await?.status().as_u16(), 429);
    assert!(calls.try_recv().is_err());
    let stream = post(&svc, "group/outer").await?.error_for_status()?;
    assert_eq!(calls.recv().await.as_deref(), Some("b"));
    drop(stream);
    svc.stop().await;
    let view = budget::configure(root.path(), id, "list", None, None, false)?;
    assert_eq!(view["limits"][1]["usedTokens"], json!(10));
    assert!(!root.path().join("usage").exists());
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn plugins_observe_rate_limits_but_cannot_resubmit_cooling_models() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app=Router::new().fallback(post(move |Incoming{body,..}| {
        let tx=tx.clone();
        async move {
            let data:Value=nextjson::from_slice(&body).unwrap();
            let name=data["model"].as_str().unwrap();
            tx.send(name.to_owned()).unwrap();
            let status=if name=="remote" { StatusCode::TOO_MANY_REQUESTS } else {StatusCode::OK};
            (status,[("retry-after","600"),("content-type","application/json")],json!({"model":name,"choices":[{"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}).to_string())
        }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let module = root.join("order.mjs");
    std::fs::write(
        &module,
        r#"export const strategies = {choose: (pool,seats) => {
        if (seats.length!==3 || seats[0].key!=='p/remote' || !seats[0].resting || seats[1].resting || seats[2].resting) return [0,1,2];
        return [0,2,1];
    }}"#,
    )?;
    crabforge_core::routing_plugins::install(root, "priority", &module, None)?;
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"p","models":["local","first","second"],"model_ids":{"local":"remote"},"endpoints":{"chat":base}}],
        "groups":{"pool":["p/local","p/first","p/second"]},"group_quota":{"pool":"priority/choose"}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let gateway = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let owner = config::token(root)?;
    for (model, status) in [("p/local", 429), ("group/pool", 200), ("p/local", 429)] {
        let response = client
            .post(format!("http://{}/v1/chat/completions", gateway.addr))
            .bearer_auth(&owner)
            .body(json!({"model":model,"messages":[]}).to_string())
            .send()
            .await?;
        assert_eq!(response.status().as_u16(), status);
        response.bytes().await?;
    }
    assert_eq!(rx.try_recv()?, "remote");
    assert_eq!(rx.try_recv()?, "second");
    assert!(rx.try_recv().is_err());
    gateway.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn key_routing_applies_to_the_requested_group_and_keeps_independent_cursors() -> Result<()> {
    use crabforge_core::gateway::keys::{Issue, issue, manage};
    use crabforge_core::routing_plugins;
    let dir = tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let app = Router::new().fallback(post(|Incoming { body, .. }| async move {
        let data: Value = nextjson::from_slice(&body).unwrap();
        let model = data["model"].as_str().unwrap();
        let status = if model == "failed" {StatusCode::SERVICE_UNAVAILABLE} else {StatusCode::OK};
        (status, [("content-type","application/json")],json!({"model":model,"choices":[{"message":{"role":"assistant","content":"private-reply"},"finish_reason":"stop"}],"usage":{"prompt_tokens":32,"completion_tokens":4}}).to_string())
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"a","models":["top","light","gift","dual"],"contexts":{"top":2000,"light":500},"free_models":["gift"],"endpoints":{"chat":base,"responses":base,"anthropic":base}},
        {"id":"b","models":["dual","failed"],"endpoints":{"chat":base},"fallback":["group/bill"]}],
        "model_prices":{"a/top":{"input":10,"output":15},"a/light":{"input":1,"output":2}},
        "groups":{"mix":["a/top","a/gift"],"bill":["a/top","a/light"],"pinned":["a/top","a/gift"],
        "nested":["group/inner","a/light"],"inner":["a/top","a/gift"],"rotating":["a/top","a/light"],
        "custom":["a/top","a/light","a/gift"], "outer":["group/custom","a/dual"]},
        "group_quota":{"custom":"local/byTTFT"},
        "former_groups":{"legacy":"mix"},"group_last_weights":{"bill":{"a/light":3}},
        "group_picks":{"pinned":"a/top"},"rotating_groups":["rotating"]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let owner = config::token(root)?;
    let parent = manage(root, "add", "", "Client", vec![], vec![])?;
    let id = parent["id"].as_str().unwrap();
    let secret = parent["key"].as_str().unwrap();
    let edit = |action: &str, value: &str| manage(root, action, id, value, vec![], vec![]);
    edit("issuer", "on")?;
    let child = issue(
        root,
        Some(id),
        Issue {
            ttl: "1h".into(),
            ..Default::default()
        },
    )?;
    let issued = child["key"].as_str().unwrap();
    let service = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let send = async |token: &str, path: &str, model: &str| -> Result<String> {
        let response = client.post(format!("http://{}/v1/{path}",service.addr)).bearer_auth(token)
            .header("x-crabforge-session", "private-session")
            .body(json!({"model":model,"messages":[{"role":"user","content":"hello"}],"input":"hello","max_tokens":32}).to_string())
            .send().await?.error_for_status()?;
        let data: Value =
            nextjson::from_slice(&response.bytes().await?).map_err(anyhow::Error::msg)?;
        Ok(data["model"].as_str().unwrap().to_owned())
    };
    let chat = async |token: &str, model: &str| send(token, "chat/completions", model).await;
    let aliases = edit(
        "aliases",
        r#"{"Review":"group/legacy","Pair":"auto/dual","a/top":"a/light","Office":"a/top"}"#,
    )?;
    assert_eq!(aliases["aliases"]["Review"], json!("group/mix"));
    let catalog = client
        .get(format!("http://{}/v1/models", service.addr))
        .bearer_auth(secret)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(
        catalog.contains("\"Pair\"") && !catalog.contains("auto/dual"),
        "{catalog}"
    );
    assert_eq!(catalog.matches("\"id\":\"a/top\"").count(), 1);
    assert_eq!(chat(secret, "Office").await?, "top");
    assert_eq!(chat(secret, "a/top").await?, "light");
    edit("routing", "free")?;
    for path in ["chat/completions", "messages", "responses"] {
        assert_eq!(send(secret, path, "REVIEW").await?, "gift");
    }
    assert_eq!(chat(&owner, "group/mix").await?, "top");
    assert_eq!(chat(issued, "group/mix").await?, "gift");
    assert_eq!(chat(secret, "group/pinned").await?, "top");
    assert_eq!(chat(secret, "group/nested").await?, "top");
    assert_eq!(chat(secret, "group/bill").await?, "top");
    edit("routing", "free-cheap")?;
    assert_eq!(chat(secret, "group/bill").await?, "light");
    assert_eq!(chat(secret, "b/failed").await?, "top");
    edit("routing", "fit")?;
    assert_eq!(chat(secret, "group/bill").await?, "light");
    edit("routing", "rotate")?;
    for key in [secret, issued, &owner] {
        assert_eq!(chat(key, "group/rotating").await?, "top");
    }
    let before = config::snapshot(root)?;
    let mut reloaded = config::load(root)?;
    reloaded.providers[0].contexts.insert("top".into(), 4096);
    config::save(root, &before, &reloaded.to_json()?)?;
    service.reload_model_catalog()?;
    for key in [&owner, issued, secret] {
        assert_eq!(chat(key, "group/rotating").await?, "light");
    }
    edit("routing", "weight")?;
    for expected in ["light", "top", "light", "light"] {
        assert_eq!(chat(secret, "group/bill").await?, expected);
    }
    edit("routing", "order")?;
    for _ in 0..2 {
        assert_eq!(chat(secret, "group/rotating").await?, "top");
    }
    let share = config::load(root)?.share_group("custom")?;
    assert!(share.contains("local/byTTFT"));
    assert_eq!(chat(&owner, "group/custom").await?, "top");
    let module = root.join("local.mjs");
    let options = root.join("options.json");
    std::fs::write(&options, r#"{"first":2}"#)?;
    std::fs::write(
        &module,
        r#"
        let turn = 0, last = '';
        export async function onUsage(row, opts) {
            if (JSON.stringify(row).match(/private-|hello|sk-forge|session|request_id|requestId/i) ||
                opts.first !== 2 || row.time < 1000000000000 || row.input !== 32 || row.output !== 4 ||
                row.operation !== 'chat' || row.status !== 200 || row.provider !== 'a') throw Error('bad usage');
            last = row.model;
        }
        export const strategies = {
          byTTFT: {order(pool, seats, opts) {
            if (pool !== 'group/custom' || seats[0].key !== 'a/top' || seats[0].account || seats[1].weight !== 1 ||
                typeof process !== 'undefined' || typeof fetch !== 'undefined' || JSON.stringify(seats).includes('hello')) throw Error();
            return ++turn % 2 === 1 ? [opts.first, 0, 1] : [1, 2, 0];
          }},
          Reverse: async (pool, seats) => seats.map((_,i)=>i).reverse(),
          ByUsage: (_, seats) => last === 'gift' && seats[1].weight === 3 ? [1,0] : [0,1],
          bad: () => [1, 1],
          fail: () => {throw Error('rejected')}
        }"#,
    )?;
    routing_plugins::install(root, "local", &module, Some(&options))?;
    assert_eq!(chat(&owner, "group/custom").await?, "gift");
    let provisioner = manage(root, "add", "", "Audit", vec!["none".into()], vec![])?;
    manage(
        root,
        "admin",
        provisioner["id"].as_str().unwrap(),
        "local",
        vec![],
        vec![],
    )?;
    let stats = async || -> Result<Value> {
        let response = client
            .get(format!(
                "http://{}/v1/crabforge/admin/routing-plugins",
                service.addr
            ))
            .bearer_auth(provisioner["key"].as_str().unwrap())
            .send()
            .await?
            .error_for_status()?;
        let data = response.text().await?;
        assert!(
            !data.contains("options") && !data.contains("source") && !data.contains("private-")
        );
        nextjson::from_str(&data).map_err(anyhow::Error::msg)
    };
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let view = stats().await?;
            if view[0]["rows"] == json!(1) {
                assert_eq!(view[0]["orders"], json!(1));
                assert_eq!(view[0]["failures"], json!(0));
                assert_eq!(view[0]["onUsage"], json!(true));
                return Ok::<_, anyhow::Error>(());
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await??;
    edit("routing", "local/ByUsage")?;
    assert_eq!(chat(issued, "group/bill").await?, "light");
    edit("routing", "order")?;
    assert_eq!(chat(secret, "group/custom").await?, "top");
    assert_eq!(chat(secret, "group/outer").await?, "light");
    assert_eq!(
        edit("routing", "local/Reverse")?["routing"],
        json!("local/Reverse")
    );
    assert_eq!(chat(issued, "group/bill").await?, "light");
    assert_eq!(chat(secret, "group/pinned").await?, "top");
    assert_eq!(chat(secret, "b/failed").await?, "top");
    for invalid in ["a b/c", "a/b/c", "/bad", "bad/", "bad/.name", "manual"] {
        assert!(edit("routing", invalid).is_err());
    }
    for mode in ["local/bad", "local/fail", "local/absent"] {
        edit("routing", mode)?;
        assert_eq!(chat(secret, "group/bill").await?, "top");
    }
    assert!(stats().await?[0]["failures"].as_u64().unwrap() >= 2);
    routing_plugins::change(root, "local", Some(false))?;
    assert_eq!(chat(&owner, "group/custom").await?, "top");
    routing_plugins::change(root, "local", Some(true))?;
    assert_eq!(chat(&owner, "group/custom").await?, "gift");
    std::fs::write(&module, "export const strategies = {byTTFT: () => [1,0,2]}")?;
    routing_plugins::install(root, "local", &module, None)?;
    assert_eq!(chat(&owner, "group/custom").await?, "light");
    routing_plugins::change(root, "local", None)?;
    assert_eq!(chat(&owner, "group/custom").await?, "top");
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn direct_and_group_tiers_follow_the_selected_model_and_live_client_policy() -> Result<()> {
    use crabforge_core::gateway::keys::manage;
    let dir = tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}", listener.local_addr()?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().fallback(post(move |Incoming { body, .. }| {
        let input: Value = nextjson::from_slice(&body).unwrap();
        let failed = input["model"] == json!("gpt-error");
        tx.send(input).unwrap();
        async move {
            (if failed { StatusCode::BAD_GATEWAY } else { StatusCode::OK }, [("content-type", "application/json")],
            r#"{"choices":[{"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}"#)
        }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"relay","models":["local","gpt-other","plain"],"model_ids":{"local":"vendor/GPT-6-astra-2026-09-14"},"endpoints":{"chat":base}},
        {"id":"down","models":["gpt-error"],"endpoints":{"chat":base},"fallback":["relay/local"]}],
        "groups":{"team":["relay/local"],"outer":["group/team"],"slow":["relay/gpt-other"]},
        "group_tiers":{"outer":{"speed":"ultrafast"},"slow":{"speed":"ultrafast"}},
        "model_tiers":{"down/gpt-error":"priority"}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let admin = manage(root, "add", "", "Admin", vec![], vec![])?;
    let id = admin["id"].as_str().unwrap();
    manage(root, "admin", id, "local", vec![], vec![])?;
    let key = admin["key"].as_str().unwrap();
    let service = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let url = format!("http://{}", service.addr);
    let post = |path: &str, data: Value| {
        client
            .post(format!("{url}/{path}"))
            .bearer_auth(key)
            .body(data.to_string())
            .send()
    };
    let edit = |action: &str, body| post(&format!("v1/crabforge/admin/{action}"), body);
    let chat = |model: &str| {
        post(
            "v1/chat/completions",
            json!({"model":model,"messages":[{"role":"user","content":"hello"}]}),
        )
    };
    edit(
        "provider/model-tier",
        json!({"id":"relay","model":"local","tier":"ultrafast"}),
    )
    .await?
    .error_for_status()?;
    edit(
        "provider/model-tier",
        json!({"id":"relay","model":"local","tier":"fast","agent":"claude"}),
    )
    .await?
    .error_for_status()?;
    assert!(
        edit(
            "provider/model-tier",
            json!({"id":"relay","model":"plain","tier":"fast"})
        )
        .await?
        .status()
        .is_client_error()
    );
    assert!(
        edit(
            "routing-groups/tier",
            json!({"id":"outer","member":"group/team","tier":"fast"})
        )
        .await?
        .status()
        .is_client_error()
    );
    for path in ["v1/models", "v1/codex/models"] {
        let body = client
            .get(format!("{url}/{path}"))
            .bearer_auth(key)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        let catalog: Value = nextjson::from_str(&body).unwrap();
        let (list, field) = if path == "v1/models" {
            ("data", "id")
        } else {
            ("models", "slug")
        };
        for model in ["relay/local", "group/outer"] {
            let item = catalog[list]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v[field].as_str() == Some(model))
                .unwrap();
            assert_eq!(item["service_tiers"][1]["id"], json!("ultrafast"));
            if field == "slug" {
                assert_eq!(item["additional_speed_tiers"], json!(["fast"]));
            }
        }
    }
    let next = |rx: &mut tokio::sync::mpsc::UnboundedReceiver<Value>, tier: Option<&str>| {
        let sent = rx.try_recv().unwrap();
        assert_eq!(
            sent.get("service_tier").and_then(Value::as_str),
            tier,
            "{sent}"
        );
        sent
    };
    chat("relay/local")
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    assert_eq!(
        next(&mut rx, Some("ultrafast"))["model"],
        json!("vendor/GPT-6-astra-2026-09-14")
    );
    post("agent/claude/v1/messages",json!({"model":"relay/local","max_tokens":32,"messages":[{"role":"user","content":"hello"}]})).await?.error_for_status()?.bytes().await?;
    next(&mut rx, Some("priority"));
    manage(root, "tier", id, "standard", vec![], vec![])?;
    chat("relay/local")
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    next(&mut rx, Some("ultrafast"));
    chat("down/gpt-error")
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    next(&mut rx, Some("priority"));
    next(&mut rx, None);
    chat("group/outer")
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    next(&mut rx, None);
    manage(root, "tier", id, "follow", vec![], vec![])?;
    edit("routing-groups/tier", json!({"id":"team","tier":"fast"}))
        .await?
        .error_for_status()?;
    for model in ["group/outer", "group/slow"] {
        chat(model).await?.error_for_status()?.bytes().await?;
        next(&mut rx, Some("priority"));
    }
    post(
        "v1/chat/completions",
        json!({"model":"group/team","service_tier":"ultrafast","messages":[]}),
    )
    .await?
    .error_for_status()?
    .bytes()
    .await?;
    next(&mut rx, Some("ultrafast"));
    for (value, expected) in [
        (json!("usual"), None),
        (json!("ultrafast"), Some("ultrafast")),
        (Value::Null, Some("priority")),
    ] {
        edit(
            "routing-groups/tier",
            json!({"id":"team","member":"relay/local","tier":value}),
        )
        .await?
        .error_for_status()?;
        chat("group/outer")
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        next(&mut rx, expected);
    }
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn fast_offer_retries_only_a_refused_field_and_learns_per_protocol() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}", listener.local_addr()?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().fallback(post(move |Incoming {uri, body, ..}| {
        let input: Value = nextjson::from_slice(&body).unwrap();
        tx.send(String::from_utf8(body.to_vec()).unwrap()).unwrap();
        async move {
            let (status, body) = if input.get("bad").is_some() {
                (StatusCode::BAD_REQUEST, r#"{"error":{"param":"temperature","message":"Unsupported parameter: service_tier"}}"#)
            } else if uri.path() == "/chat/completions" && input.get("service_tier").is_some() {
                (StatusCode::UNPROCESSABLE_ENTITY, r#"{"detail":[{"type":"extra_forbidden","loc":["body","service_tier"]}]}"#)
            } else { (StatusCode::OK, r#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}]}"#) };
            (status, [("content-type","application/json")], body)
        }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"relay","models":["local"],"model_ids":{"local":"vendor"},"endpoints":{"chat":base,"responses":base}}]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    use crabforge_core::gateway::keys::manage;
    let admin = manage(root, "add", "", "Admin", vec![], vec![])?;
    manage(
        root,
        "admin",
        admin["id"].as_str().unwrap(),
        "local",
        vec![],
        vec![],
    )?;
    let service = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let token = admin["key"].as_str().unwrap();
    let request = |path: &str, body: &'static str| {
        client
            .post(format!("http://{}/v1/{path}", service.addr))
            .bearer_auth(token)
            .body(body)
            .send()
    };
    request(
        "crabforge/admin/provider/model-fast-offered",
        r#"{"id":"relay","model":"local","on":true}"#,
    )
    .await?
    .error_for_status()?;
    let chat = |body| request("chat/completions", body);
    chat(r#"{"model":"relay/local","messages":[]}"#)
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    assert!(!rx.try_recv()?.contains("service_tier"));
    let error =
        chat(r#"{"model":"relay/local","service_tier":"priority","messages":[],"bad":true}"#)
            .await?;
    assert_eq!(error.status().as_u16(), 400);
    assert!(error.text().await?.contains("temperature"));
    assert!(rx.try_recv()?.contains("priority"));
    assert!(rx.try_recv().is_err());
    let body = r#"{"service_tier":"priority", "model":"relay/local", "n":1.20e+4,"metadata":{"service_tier":"keep"},"messages":[]}"#;
    for first in [true, false] {
        let response = chat(body).await?.error_for_status()?;
        assert_eq!(
            response
                .headers()
                .get("x-magpie-tier-sent")
                .unwrap()
                .to_str()?,
            "none"
        );
        response.bytes().await?;
        if first {
            assert!(rx.try_recv()?.contains("priority"));
        }
        assert_eq!(
            rx.try_recv()?,
            r#"{ "model":"vendor", "n":1.20e+4,"metadata":{"service_tier":"keep"},"messages":[]}"#
        );
        assert!(rx.try_recv().is_err());
        let attempt = &service.attempts().1[0];
        assert_eq!(attempt.tier_asked, Some("priority"));
        assert_eq!(attempt.tier_sent, None);
    }
    request(
        "responses",
        r#"{"model":"relay/local","input":"hello","service_tier":"priority"}"#,
    )
    .await?
    .error_for_status()?
    .bytes()
    .await?;
    assert!(rx.try_recv()?.contains("priority"));
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn key_aliases_use_real_permissions_and_tiers_follow_each_submission() -> Result<()> {
    use crabforge_core::gateway::keys::manage;
    let dir = tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let (send, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let handler = move |Incoming { uri, body, .. }: Incoming| {
        let path = uri.path().to_owned();
        let data: Value = nextjson::from_slice(&body).unwrap();
        send.send((path.clone(), data.clone())).unwrap();
        async move {
            let error = path.starts_with("/fail/");
            let stream = data.get("stream").and_then(Value::as_bool) == Some(true);
            let (content, reply) = if stream {
                (
                    "text/event-stream",
                    concat!(
                        "data: {\"service_tier\":\"flex\",\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\n",
                        "data: {\"service_tier\":\"default\",\"choices\":[{\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n"
                    ),
                )
            } else {
                (
                    "application/json",
                    r#"{"model":"m","service_tier":"default","choices":[{"message":{"content":"ok"},"finish_reason":"stop"}]}"#,
                )
            };
            (
                if error {
                    StatusCode::BAD_GATEWAY
                } else {
                    StatusCode::OK
                },
                [
                    ("content-type", content),
                    (
                        "x-magpie-tier-sent",
                        if error { "none" } else { "ultrafast" },
                    ),
                    ("x-magpie-tier-unsaid", "1"),
                ],
                reply,
            )
        }
    };
    let app = Router::new()
        .route("/{provider}/chat/completions", post(handler.clone()))
        .route("/local/responses", post(handler.clone()))
        .route("/gem/models/{action}", post(handler));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"p","models":["m"],"endpoints":{"chat":format!("http://{addr}/local"),"responses":format!("http://{addr}/local"),"gemini":format!("http://{addr}/gem")}},
        {"id":"mirror","models":["n"],"remote_gateway":true,"endpoints":{"chat":format!("http://{addr}/remote")}},
        {"id":"down","models":["q"],"remote_gateway":true,"endpoints":{"chat":format!("http://{addr}/fail")}}],
        "groups":{"review":["down/q","p/m"]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let key = manage(
        root,
        "add",
        "",
        "Test",
        vec!["p/m".into(), "group/review".into()],
        vec![],
    )?;
    let id = key["id"].as_str().unwrap();
    let secret = key["key"].as_str().unwrap();
    let set = |action: &str, value: &str| manage(root, action, id, value, vec![], vec![]);
    let svc = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let url = |path: &str| format!("http://{}/{path}", svc.addr);
    let fetch = |path: &str| client.get(url(path)).bearer_auth(secret).send();
    let call = |path: &str, data: Value| {
        client
            .post(url(path))
            .bearer_auth(secret)
            .body(data.to_string())
            .send()
    };
    assert!(set("aliases", r#"{"Other":"mirror/n"}"#).is_err());
    set("aliases", r#"{"My/Model":"p/m","Review":"group/review"}"#)?;
    set("tier", "fast")?;
    for path in ["v1/models", "v1/codex/models", "api/tags", "v1beta/models"] {
        let list = fetch(path).await?.error_for_status()?.text().await?;
        assert!(
            list.contains("My/Model")
                && list.contains("Review")
                && !list.contains("p/m")
                && !list.contains("group/review"),
            "{list}"
        );
    }
    let detail = fetch("v1/models/MY%2Fmodel")
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert_eq!(
        nextjson::from_str::<Value>(&detail).unwrap()["id"],
        json!("p/m")
    );
    assert_eq!(
        client
            .get(url("v1/models/Review"))
            .bearer_auth(config::token(root)?)
            .send()
            .await?
            .status()
            .as_u16(),
        404
    );
    let res=call("v1/chat/completions",json!({"service_tier":"flex","model":"REVIEW","messages":[],"metadata":{"service_tier":"batch"}})).await?.error_for_status()?;
    assert_eq!(
        res.headers().get("x-magpie-tier-sent").unwrap().to_str()?,
        "priority"
    );
    assert!(!res.headers().contains_key("x-magpie-tier-unsaid"));
    res.bytes().await?;
    for model in ["q", "m"] {
        let (_, data) = requests.recv().await.unwrap();
        assert_eq!(data["model"], json!(model));
        assert_eq!(data["service_tier"], json!("priority"));
        assert_eq!(data["metadata"]["service_tier"], json!("batch"));
    }
    let attempts = svc.attempts().1;
    assert_eq!(attempts[0].model, "group/review");
    assert_eq!(attempts[0].tier_asked, Some("flex"));
    assert_eq!(attempts[0].tier_sent, Some("priority"));
    assert_eq!(attempts[0].tier_served, Some("default"));
    assert_eq!(attempts[1].tier_sent, None);
    set("tier", "standard")?;
    let res = call(
        "v1/responses",
        json!({"model":"My/Model","input":"hi","service_tier":"priority"}),
    )
    .await?
    .error_for_status()?;
    assert_eq!(
        res.headers().get("x-magpie-tier-sent").unwrap().to_str()?,
        "none"
    );
    res.bytes().await?;
    let (_, data) = requests.recv().await.unwrap();
    assert_eq!(data, json!({"model":"m","input":"hi"}));
    set("tier", "ultrafast")?;
    for (model, expected) in [("m", "priority"), ("my/model", "ultrafast")] {
        call("v1/chat/completions", json!({"model":model,"messages":[]}))
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        assert_eq!(
            requests.recv().await.unwrap().1["service_tier"],
            json!(expected)
        );
    }
    call(
        "v1beta/models/my%2FModel:generateContent",
        json!({"contents":[]}),
    )
    .await?
    .error_for_status()?
    .bytes()
    .await?;
    let (path, data) = requests.recv().await.unwrap();
    assert_eq!(path, "/gem/models/m:generateContent");
    assert_eq!(data, json!({"contents":[]}));
    manage(root, "models", id, "", vec!["mirror/n".into()], vec![])?;
    assert_eq!(
        call("v1/chat/completions", json!({"model":"my/model"}))
            .await?
            .status()
            .as_u16(),
        403
    );
    assert_eq!(fetch("v1/models/review").await?.status().as_u16(), 403);
    assert!(!fetch("v1/models").await?.text().await?.contains("Review"));
    set("tier", "follow")?;
    for stream in [false, true] {
        let res = call(
            "v1/chat/completions",
            json!({"model":"mirror/n","messages":[],"service_tier":"fast","stream":stream}),
        )
        .await?
        .error_for_status()?;
        assert_eq!(
            res.headers().get("x-magpie-tier-sent").unwrap().to_str()?,
            "ultrafast"
        );
        assert_eq!(
            res.headers()
                .get("x-magpie-tier-unsaid")
                .unwrap()
                .to_str()?,
            "1"
        );
        res.bytes().await?;
        assert_eq!(
            requests.recv().await.unwrap().1["service_tier"],
            json!("priority")
        );
        let last = &svc.attempts().1[0];
        assert_eq!(last.tier_sent, Some("ultrafast"));
        assert_eq!(last.tier_served, stream.then_some("flex"));
    }
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn named_keys_filter_catalogs_and_fallback_and_follow_live_revocation() -> Result<()> {
    use crabforge_core::gateway::keys::manage;
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let (sent, mut calls) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route(
        "/{provider}/chat/completions",
        post(move |Incoming { param, headers, .. }| {
            sent.send((param.clone(), headers)).unwrap();
            async move {
                if param == "bad" {
                    (StatusCode::SERVICE_UNAVAILABLE, "{}")
                } else {
                    (
                        StatusCode::OK,
                        r#"{"usage":{"prompt_tokens":8,"completion_tokens":2}}"#,
                    )
                }
            }
        }),
    );
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let name = "CRABFORGE_KEY_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let cfg = json!({"listen":"127.0.0.1:0","usage_history":true,"providers":[
        {"id":"bad","models":["a","text-embedding-3-small","picture"],"catalog_specs":{"picture":{"modalities":{"output":["image"]}}},"endpoints":{"chat":format!("http://{addr}/bad")},"fallback":["ok/b"]},
        {"id":"ok","models":["b"],"key_env":name,"endpoints":{"chat":format!("http://{addr}/ok")}}],
        "groups":{"outer":["group/inner"],"inner":["bad/a","ok/b"]}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    std::fs::write(root.path().join(name), "provider-secret")?;
    let svc = Service::start(root.path()).await?;
    let base = format!("http://{}", svc.addr);
    let owner = config::token(root.path())?;
    let key = manage(
        root.path(),
        "add",
        "",
        "Laptop",
        vec!["bad/*".into()],
        vec![],
    )?;
    let id = key["id"].as_str().unwrap();
    let secret = key["key"].as_str().unwrap();
    let change = |action: &str, models: Vec<String>, accounts: Vec<String>| {
        manage(root.path(), action, id, "Laptop", models, accounts)
    };
    assert!(!std::fs::read_to_string(root.path().join("gateway-keys.json"))?.contains(secret));
    assert!(!change("list", vec![], vec![])?.to_string().contains(secret));
    let client = crabforge_test_support::Client::default();
    let get = |path: &str, k: &str| {
        client
            .get(format!("{base}/{path}"))
            .header("x-api-key", k)
            .send()
    };
    let post = |model: &str, k: &str| {
        client
            .post(format!("{base}/v1/chat/completions"))
            .bearer_auth(k)
            .body(json!({"model":model,"messages":[]}).to_string())
            .send()
    };
    for path in [
        "v1/models",
        "v1/codex/models?client_version=0.166.0",
        "api/tags",
        "v1beta/models",
        "agent/claude/v1/models",
    ] {
        let list = get(path, secret).await?.error_for_status()?.text().await?;
        for model in ["bad/text-embedding-3-small", "bad/picture"] {
            assert_eq!(list.contains(model), path == "v1/models", "{path}: {list}");
        }
        assert!(
            list.contains("bad/a") && !list.contains("ok/b") && !list.contains("group/"),
            "{list}"
        );
    }
    for path in [
        "agent/claude/v1/models/bad%2Fpicture",
        "v1beta/models/bad%2Fpicture",
    ] {
        assert_eq!(get(path, secret).await?.status().as_u16(), 404, "{path}");
    }
    change("kinds-chat", vec![], vec![])?;
    for path in ["v1/models", "v1beta/models", "api/tags", "v1/codex/models"] {
        let list = get(path, secret).await?.error_for_status()?.text().await?;
        assert!(
            list.contains("bad/a") && !list.contains("embedding") && !list.contains("picture"),
            "{list}"
        );
    }
    assert_eq!(
        get("v1/models/bad/picture", secret)
            .await?
            .status()
            .as_u16(),
        200
    );
    for header in [
        "forwarded",
        "x-forwarded-for",
        "x-real-ip",
        "cf-connecting-ip",
        "true-client-ip",
        "tailscale-user-login",
    ] {
        let proxied = client
            .get(format!("{base}/v1/magpie/accounts"))
            .bearer_auth(&owner)
            .header(header, "127.0.0.1")
            .send()
            .await?;
        assert_eq!(proxied.status().as_u16(), 403);
    }
    let proxied = client
        .post(format!("{base}/v1/chat/completions"))
        .bearer_auth(&owner)
        .header("x-forwarded-for", "127.0.0.1")
        .header("x-magpie-account", "ok/unknown")
        .body("{}")
        .send()
        .await?;
    assert_eq!(proxied.status().as_u16(), 403);
    change("kinds-all", vec![], vec![])?;
    assert!(
        get("v1/models", secret)
            .await?
            .text()
            .await?
            .contains("text-embedding-3-small")
    );
    for (endpoint, field, value) in [
        ("v1/messages", "type", "permission_error"),
        (
            "v1beta/models/ok%2Fb:generateContent",
            "status",
            "PERMISSION_DENIED",
        ),
    ] {
        let rejected = client
            .post(format!("{base}/{endpoint}"))
            .bearer_auth(secret)
            .body(r#"{"model":"ok/b","messages":[]}"#)
            .send()
            .await?;
        assert_eq!(rejected.status().as_u16(), 403);
        let body: Value = nextjson::from_slice(&rejected.bytes().await?).unwrap();
        assert_eq!(body["error"][field], json!(value));
    }
    for path in [
        "v1/models/b",
        "v1beta/models/ok%2Fb",
        "v1/magpie/quotas",
        "v1/crabforge/accounts",
        "v1/magpie/route?session=x",
    ] {
        assert_eq!(get(path, secret).await?.status().as_u16(), 403);
    }
    assert_eq!(
        client
            .get(format!("{base}/v1/models"))
            .bearer_auth(secret)
            .header("x-api-key", &owner)
            .send()
            .await?
            .status()
            .as_u16(),
        401
    );
    for model in ["ok/b", "b", "group/outer"] {
        assert_eq!(post(model, secret).await?.status().as_u16(), 403);
    }
    assert_eq!(post("a", secret).await?.status().as_u16(), 503);
    assert_eq!(calls.recv().await.unwrap().0, "bad");
    assert!(calls.try_recv().is_err());
    change("models", vec!["group/outer".into()], vec![])?;
    assert_eq!(post("bad/a", secret).await?.status().as_u16(), 403);
    assert_eq!(post("group/inner", secret).await?.status().as_u16(), 403);
    let pin = client_directory(&format!("{base}/v1"), &owner).await?[0]["pin"]
        .as_str()
        .unwrap()
        .to_string();
    change("accounts", vec![], vec![pin.clone()])?;
    change("models", vec!["all".into()], vec![])?;
    let listings = get("v1/models", secret).await?.text().await?;
    assert!(
        listings.contains("ok/b")
            && !listings.contains("bad/a")
            && !listings.contains("group/outer")
    );
    change("models", vec!["bad/a".into()], vec![])?;
    let listings = get("v1/models", secret).await?.text().await?;
    assert!(
        listings.contains("ok/b") && listings.contains("bad/a") && !listings.contains("embedding")
    );
    change("models", vec!["group/outer".into()], vec![])?;
    let limit = |period: &str, tokens| {
        crabforge_core::gateway::keys::budget::configure(
            root.path(),
            id,
            period,
            tokens,
            None,
            false,
        )
    };
    limit("5h", Some(10))?;
    assert!(
        post("group/outer", secret)
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("usage")
    );
    let (provider, headers) = calls.recv().await.unwrap();
    assert_eq!(provider, "ok");
    assert_eq!(
        headers.get("authorization").unwrap().to_str().unwrap(),
        "Bearer provider-secret"
    );
    let spent = post("group/outer", secret).await?;
    assert_eq!(spent.status().as_u16(), 429);
    assert!(spent.headers().contains_key("retry-after"));
    let value: Value =
        nextjson::from_str(&get("v1/crabforge/limit", secret).await?.text().await?).unwrap();
    assert_eq!(value["limit"]["spent"], json!(true));
    assert_eq!(value["limit"]["reservedTokens"], json!(0));
    assert_eq!(value["limit"]["usedTokens"], json!(10));
    assert!(
        get("v1/magpie/limit", secret)
            .await?
            .text()
            .await?
            .contains("accounts")
    );
    svc.flush_usage().await;
    let portal = client
        .get(format!("{base}/me"))
        .send()
        .await?
        .error_for_status()?;
    assert!(portal.headers().contains_key("content-security-policy"));
    assert!(!portal.text().await?.contains(secret));
    assert_eq!(
        client
            .get(format!("{base}/v1/crabforge/me"))
            .send()
            .await?
            .status()
            .as_u16(),
        401
    );
    // A second key cannot select a different client's totals through a query.
    let other = manage(root.path(), "add", "", "Other", vec!["none".into()], vec![])?;
    let other_secret = other["key"].as_str().unwrap();
    for path in [
        "v1/models",
        "v1/codex/models",
        "api/tags",
        "v1beta/models",
        "v1/web/models",
        "v1/magpie/quotas",
    ] {
        assert_eq!(get(path, other_secret).await?.status().as_u16(), 403);
    }
    let denied = client
        .post(format!("{base}/v1/messages"))
        .bearer_auth(other_secret)
        .body("invalid JSON")
        .send()
        .await?;
    assert_eq!(denied.status().as_u16(), 403);
    assert!(denied.text().await?.contains("gateway_key_mcp_only"));
    let hidden = get(&format!("v1/crabforge/me?id={id}"), other_secret)
        .await?
        .error_for_status()?;
    let hidden: Value = nextjson::from_slice(&hidden.bytes().await?).unwrap();
    assert_eq!(hidden["models"], json!([]));
    assert_eq!(hidden["limits"], json!([]));
    assert_eq!(hidden["usage"]["month"]["attempts"], json!(0));
    let own = get("v1/magpie/me", secret).await?.error_for_status()?;
    assert_eq!(
        own.headers().get("cache-control").unwrap().to_str()?,
        "private, no-store"
    );
    let own = own.text().await?;
    for protected in [&pin[..], "ok/b", "bad/a", id, secret, "Other"] {
        assert!(!own.contains(protected), "{own}");
    }
    let own: Value = nextjson::from_str(&own).unwrap();
    assert!(own["models"].to_string().contains("outer"));
    assert_eq!(own["limits"][0]["usedTokens"], json!(10));
    for period in ["today", "week", "month"] {
        assert_eq!(own["usage"][period]["attempts"], json!(2));
    }
    std::fs::write(root.path().join(name), "replacement")?;
    assert_eq!(post("group/outer", secret).await?.status().as_u16(), 403);
    assert!(calls.try_recv().is_err());
    let rotated = change("rotate", vec![], vec![])?;
    assert_eq!(rotated["id"], key["id"]);
    assert_eq!(rotated["limits"][0]["usedTokens"], json!(10));
    let new_key = rotated["key"].as_str().unwrap();
    assert_eq!(get("v1/models", secret).await?.status().as_u16(), 401);
    assert_eq!(get("v1/models", new_key).await?.status().as_u16(), 200);
    change("off", vec![], vec![])?;
    assert_eq!(get("v1/models", new_key).await?.status().as_u16(), 401);
    change("on", vec![], vec![])?;
    assert_eq!(get("v1/models", new_key).await?.status().as_u16(), 200);
    change("remove", vec![], vec![])?;
    assert_eq!(get("v1/models", new_key).await?.status().as_u16(), 401);
    assert_eq!(get("v1/models", &owner).await?.status().as_u16(), 200);
    svc.stop().await;
    let report = crabforge_core::usage::history::report(root.path(), 1, "gateway-key")?;
    assert_eq!(report.groups[id].attempts, 2);
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn account_pins_reject_rotated_credentials_and_never_reach_upstreams() -> Result<()> {
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let (sent, mut received) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route(
        "/v1/chat/completions",
        post(move |Incoming { headers, .. }| {
            sent.send(headers).unwrap();
            async { "{}" }
        }),
    );
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let name = "CRABFORGE_KEY_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"p","models":["m"],"key_env":name,"endpoints":{"chat":format!("http://{addr}/v1")}}]});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    std::fs::write(root.path().join(name), "upstream-secret")?;
    let service = Service::start(root.path()).await?;
    let key = config::token(root.path())?;
    let base = format!("http://{}/v1", service.addr);
    let body = client_directory(&base, &key).await?;
    assert!(!body.to_string().contains("upstream-secret"));
    let pin = body[0]["pin"].as_str().unwrap();
    let send = || {
        crabforge_test_support::Client::default()
            .post(format!("{base}/chat/completions"))
            .bearer_auth(&key)
            .header("x-crabforge-account", pin)
            .body(r#"{"model":"p/m","messages":[]}"#)
    };
    assert_eq!(
        send()
            .header("x-magpie-account", pin)
            .send()
            .await?
            .status()
            .as_u16(),
        400
    );
    assert_eq!(send().send().await?.error_for_status()?.text().await?, "{}");
    let headers = received.recv().await.unwrap();
    assert!(
        !headers.contains_key("x-crabforge-account") && !headers.contains_key("x-magpie-account")
    );
    assert_eq!(
        headers.get("authorization").unwrap().to_str().unwrap(),
        "Bearer upstream-secret"
    );
    let quotas = || async {
        let bytes = crabforge_test_support::Client::default()
            .get(format!("{base}/magpie/quotas?kept=1"))
            .bearer_auth(&key)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        nextjson::from_slice::<Value>(&bytes).map_err(anyhow::Error::msg)
    };
    assert_eq!(quotas().await?[0]["last"], json!(true));
    std::fs::write(root.path().join(name), "new-secret")?;
    assert!(quotas().await?[0].get("lastServedAt").is_none());
    assert_ne!(
        client_directory(&base, &key).await?[0]["pin"],
        body[0]["pin"]
    );
    assert_eq!(send().send().await?.status().as_u16(), 403);
    assert!(received.try_recv().is_err());
    service.stop().await;
    assert!(!root.path().join("usage").exists());
    server.abort();
    Ok(())
}

async fn client_directory(base: &str, key: &str) -> Result<Value> {
    let reply = crabforge_test_support::Client::default()
        .get(format!("{base}/crabforge/accounts?models=1"))
        .bearer_auth(key)
        .send()
        .await?
        .error_for_status()?;
    nextjson::from_slice(&reply.bytes().await?).map_err(anyhow::Error::msg)
}

#[tokio::test]
async fn gemini_aggregation_is_atomic_across_failures_and_late_usage() -> Result<()> {
    use crabforge_core::usage::BodyError;
    use crabforge_test_support::server::{IntoResponse, Json};
    let home = tempdir()?;
    let root = home.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}", listener.local_addr()?);
    let app = Router::new().fallback(post(|Incoming {uri,body,..}: Incoming| async move {
        let request: Value = nextjson::from_slice(&body).unwrap();
        if uri.path()=="/chat/completions" {
            assert_eq!(request["messages"][0]["content"],json!("original"));
            assert_eq!(request["model"],json!("backup"));
            return Json(json!({"choices":[{"message":{"role":"assistant","content":"retried"},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"completion_tokens":3}})).into_response();
        }
        assert_eq!(uri.query(),Some("alt=sse"));
        let mut events = vec![Bytes::from_static(b"data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"partial\"}]}}],\"usageMetadata\":{\"promptTokenCount\":7,\"candidatesTokenCount\":2,\"thoughtsTokenCount\":1}}\n\n")];
        let mut stall = false;
        match uri.path() {
            "/v1beta/models/bad:streamGenerateContent" => events.push(Bytes::from_static(b"data: {\"candidates\":[{\"content\":{\"parts\":false},\"finishReason\":\"STOP\"}]}\n\n")),
            "/v1beta/models/large:streamGenerateContent" => {
                let block=Bytes::from(format!("data: {}\n\n",json!({"candidates":[{"content":{"parts":[{"text":"z".repeat(1024*1024)}]}}]})));
                events.extend([block.clone(),block]);
            },
            "/v1beta/models/late:streamGenerateContent" => {
                events.push(Bytes::from_static(b"data: {\"candidates\":[{\"finishReason\":\"STOP\"}]}\n\n"));
                events.push(Bytes::from_static(b"data: {\"usageMetadata\":{\"candidatesTokenCount\":5,\"thoughtsTokenCount\":3}}\n\n"));
                stall=true;
            },
            path => panic!("unexpected Gemini path {path}"),
        }
        let frames=stream::iter(events.into_iter().map(Ok::<_,Infallible>)).chain(stream::pending().take(usize::from(stall)));
        ([("content-type","text/event-stream")],Body::from_stream(frames)).into_response()
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"google","models":["bad","large","late"],"endpoints":{"chat":base,"gemini":base},"model_apis":{"bad":"gemini","large":"gemini","late":"gemini"}},
        {"id":"other","models":["backup"],"endpoints":{"chat":base}}
    ],"groups":{"bad":["google/bad","other/backup"],"large":["google/large","other/backup"],"late":["google/late","other/backup"]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let service = Service::start(root).await?;
    for name in ["bad", "large", "late"] {
        let response = timeout(Duration::from_secs(10),crabforge_test_support::Client::default()
            .post(format!("http://{}/v1/chat/completions",service.addr)).bearer_auth(config::token(root)?)
            .body(json!({"model":format!("group/{name}"),"messages":[{"role":"user","content":"original"}]}).to_string()).send()).await??;
        let response: Value = nextjson::from_slice(&response.error_for_status()?.bytes().await?)
            .map_err(anyhow::Error::msg)?;
        let attempts = service.attempts().1;
        let current = &attempts[0];
        assert_eq!(current.status, 200);
        if name == "late" {
            assert_eq!(
                response["choices"][0]["message"]["content"],
                json!("partial")
            );
            assert_eq!(response["usage"]["total_tokens"], json!(15));
            assert_eq!(current.provider, "google");
            let usage = current.tokens.unwrap();
            assert_eq!(
                (usage.input, usage.output, usage.reasoning),
                (Some(7), Some(8), 3)
            );
            assert_eq!(current.upstream_stop, Some("STOP"));
            assert!(current.body_error.is_none());
        } else {
            assert_eq!(
                response["choices"][0]["message"]["content"],
                json!("retried")
            );
            assert_eq!(current.provider, "other");
            let failed = &attempts[1];
            assert_eq!(failed.request_id, current.request_id);
            assert_eq!(failed.provider, "google");
            assert_eq!(failed.status, 502);
            assert_eq!(failed.body_error, Some(BodyError::Failed));
            let usage = failed.tokens.unwrap();
            assert_eq!(
                (usage.input, usage.output, usage.reasoning),
                (Some(7), Some(3), 1)
            );
        }
    }
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn live_model_api_overrides_directory_hints_and_isolates_decision_turns() -> Result<()> {
    use crabforge_core::gateway::keys::manage;
    use crabforge_test_support::server::{IntoResponse, Json};
    let dir = tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}", listener.local_addr()?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let router = Router::new().fallback(post(move |Incoming {uri,body,..}: Incoming| {
        let input: Value = nextjson::from_slice(&body).unwrap();
        tx.send((uri.to_string(), input)).unwrap();
        async move {
            if uri.path() == "/v1beta/models/native:streamGenerateContent" {
                return ([("content-type", "text/event-stream")],
                    concat!(
                        "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"thought\":true,\"text\":\"internal\"},{\"text\":\"now \"}]}}]}\n\n",
                        "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"ready\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":7,\"candidatesTokenCount\":3}}\n\n"
                    )
                ).into_response();
            }
            Json(match uri.path() {
                "/responses" => json!({"status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"ready"}]}]}),
                "/v1/messages" => json!({"content":[{"type":"text","text":"ready"}],"stop_reason":"end_turn"}),
                "/v1beta/models/native:generateContent" => json!({"candidates":[{"content":{"role":"model","parts":[{"text":"ready"}]},"finishReason":"STOP"}]}),
                "/chat/completions" => json!({"choices":[{"message":{"role":"assistant","content":"ready"},"finish_reason":"stop"}]}),
                "/v1/systemone" => json!({"answers":{"valid":{"noul":0.9}}}),
                path => panic!("unexpected upstream path {path}"),
            }).into_response()
        }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, router));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{
        "id":"relay","models":["local"],"modelIDs":{"local":"native"},"upstream_names":{"*":"vendor/*"},
        "model_directory":{"fetched_at":1,"available":["local"],"service_tiers":{"local":[{"id":"priority","name":"Express"},{"id":"ultrafast"}]}},
        "endpoints":{"chat":base,"responses":base,"anthropic":base,"gemini":base,"systemone":base,"decisions":base},
        "model_protocols":{"local":{"native_endpoints":["/v1/responses"],"preferred_endpoint":"/v1/responses"}}
    },{"id":"text","models":["other"],"endpoints":{"chat":base}}],
    "groups":{"daily":["relay/local"],"nested":["group/daily"],"mixed":["group/daily","text/other"]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let admin = manage(root, "add", "", "Admin", vec![], vec![])?;
    manage(
        root,
        "admin",
        admin["id"].as_str().unwrap(),
        "local",
        vec![],
        vec![],
    )?;
    let service = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let url = format!("http://{}/v1", service.addr);
    let request = |path: &str, data: Value| {
        client
            .post(format!("{url}/{path}"))
            .bearer_auth(admin["key"].as_str().unwrap())
            .body(data.to_string())
            .send()
    };
    for (choice, expected) in [
        ("chat", "/chat/completions"),
        (
            "gemini",
            "/v1beta/models/native:streamGenerateContent?alt=sse",
        ),
        ("anthropic", "/v1/messages"),
        ("responses", "/responses"),
        ("decide", "/v1/systemone"),
        ("auto", "/responses"),
    ] {
        request(
            "crabforge/admin/provider/model-api",
            json!({"id":"relay","model":"local","api":choice}),
        )
        .await?
        .error_for_status()?;
        for (catalog, rows, name) in [("models", "data", "id"), ("codex/models", "models", "slug")]
        {
            let reply = client
                .get(format!("{url}/{catalog}"))
                .bearer_auth(admin["key"].as_str().unwrap())
                .send()
                .await?
                .error_for_status()?
                .bytes()
                .await?;
            let value: Value = nextjson::from_slice(&reply).map_err(anyhow::Error::msg)?;
            for id in ["relay/local", "group/nested", "group/mixed"] {
                let entry = value[rows]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|row| row[name].as_str() == Some(id));
                let offers = entry
                    .and_then(|row| row.get("service_tiers"))
                    .and_then(Value::as_array);
                if matches!(choice, "chat" | "responses" | "auto") {
                    let offers = offers.expect("missing active tiers");
                    assert_eq!(offers[1]["id"], json!("ultrafast"));
                    if catalog == "models" && id == "relay/local" {
                        assert_eq!(offers[0]["name"], json!("Express"));
                    }
                } else {
                    assert!(offers.is_none(), "{choice} {catalog} {id} {offers:?}");
                }
            }
        }
        if matches!(choice, "decide" | "auto") {
            for path in [
                "v1/codex/models",
                "v1beta/models",
                "agent/codex/v1/models",
                "api/tags",
            ] {
                let list = client
                    .get(format!("http://{}/{path}", service.addr))
                    .bearer_auth(admin["key"].as_str().unwrap())
                    .send()
                    .await?
                    .error_for_status()?
                    .text()
                    .await?;
                for id in ["relay/local", "group/daily", "group/nested"] {
                    assert_eq!(
                        list.contains(id),
                        choice == "auto",
                        "{path} {choice} {list}"
                    );
                }
                assert!(list.contains("group/mixed"), "{path}: {list}");
            }
            let cfg = config::load(root)?;
            let agent =
                crabforge_core::gateway::AgentCatalog::new(&cfg, &cfg.resolved_groups(), "omp")?;
            assert_eq!(
                agent.ids.iter().any(|id| id == "group/nested"),
                choice == "auto"
            );
            assert!(agent.ids.iter().any(|id| id == "group/mixed"));
        }
        let answer = request(
            "chat/completions",
            json!({"model":"group/daily","messages":[{"role":"user","content":"ok"}]}),
        )
        .await?;
        if choice == "decide" {
            assert!(answer.status().is_client_error());
            assert!(rx.try_recv().is_err());
            request(
                "systemone",
                json!({"model":"relay/local","state":"text","questions":{"valid":{"type":"noul"}}}),
            )
            .await?
            .error_for_status()?;
        } else {
            let status = answer.status();
            let body = answer.text().await?;
            if choice == "gemini" {
                let value: Value = nextjson::from_str(&body).map_err(anyhow::Error::msg)?;
                assert_eq!(
                    value["choices"][0]["message"]["content"],
                    json!("now ready")
                );
                assert_eq!(value["usage"]["total_tokens"], json!(10));
            }
            assert!(
                status.is_success() && body.contains("ready"),
                "{choice} {status} {body}"
            );
        }
        let (path, input) = rx.try_recv()?;
        assert_eq!(path, expected, "{choice}");
        match choice {
            "gemini" => {
                assert!(input.get("model").is_none() && input.get("contents").is_some());
                for (path, payload, text, tokens) in [
                    (
                        "messages",
                        json!({"model":"relay/local","max_tokens":64,"messages":[{"role":"user","content":"hello"}]}),
                        "/content/0/text",
                        "/usage/output_tokens",
                    ),
                    (
                        "responses",
                        json!({"model":"relay/local","input":"hello"}),
                        "/output/0/content/0/text",
                        "/usage/output_tokens",
                    ),
                ] {
                    let body = request(path, payload)
                        .await?
                        .error_for_status()?
                        .bytes()
                        .await?;
                    let value: Value = nextjson::from_slice(&body).map_err(anyhow::Error::msg)?;
                    assert_eq!(value.pointer(text), Some(&json!("now ready")));
                    assert_eq!(value.pointer(tokens), Some(&json!(3)));
                    assert_eq!(rx.try_recv()?.0, expected);
                }
                let native = json!({"contents":[{"role":"user","parts":[{"text":"native"}]}],"generationConfig":{"temperature":0.2}});
                let response = client
                    .post(format!(
                        "http://{}/v1beta/models/relay/local:streamGenerateContent?alt=sse",
                        service.addr
                    ))
                    .bearer_auth(admin["key"].as_str().unwrap())
                    .body(native.to_string())
                    .send()
                    .await?
                    .error_for_status()?;
                assert!(response.text().await?.contains("ready"));
                let stream = "/v1beta/models/native:streamGenerateContent?alt=sse";
                assert_eq!(rx.try_recv()?, (stream.to_owned(), native));
                let translated = request("chat/completions",json!({"model":"relay/local","messages":[{"role":"user","content":"translated"}],"stream":true})).await?.error_for_status()?.text().await?;
                assert!(
                    translated.contains("ready") && translated.contains("[DONE]"),
                    "{translated}"
                );
                let (path, input) = rx.try_recv()?;
                assert_eq!(path, stream);
                assert_eq!(
                    input
                        .pointer("/contents/0/parts/0/text")
                        .and_then(Value::as_str),
                    Some("translated")
                );
            }
            "decide" => assert_eq!(input["model"], json!("native")),
            _ => assert_eq!(input["model"], json!("vendor/native")),
        }
    }
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn relay_variants_preserve_grants_and_submit_the_fitted_wire_id() -> Result<()> {
    use crabforge_core::{
        catalog,
        gateway::{AgentCatalog, keys::manage},
    };
    use crabforge_test_support::server::get;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let dir = tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let removed = Arc::new(AtomicBool::new(false));
    let changed = removed.clone();
    let list = get(move |_: Incoming| {
        let mut data = vec![
            json!({"id":"alpha-4-High","context_window":64000,"max_output_tokens":8000,"input_modalities":["text","image"]}),
            json!({"id":"alpha-4-medium","context_window":120000,"max_output_tokens":4000,"input_modalities":["text","image"]}),
        ];
        if !changed.load(Ordering::Relaxed) {
            data.push(
                json!({"id":"alpha-4-low","context_window":32000,"input_modalities":["text"]}),
            );
        }
        async move { json!({"data":data}).to_string() }
    });
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let receive = move |Incoming { uri, body, .. }: Incoming| {
        let data: Value = nextjson::from_slice(&body).unwrap();
        let model = data
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        tx.send((uri.path().to_owned(), data)).unwrap();
        async move {
            ([("content-type","application/json")], json!({"id":"c","model":model,"choices":[{"index":0,"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}).to_string())
        }
    };
    let mut app = Router::new().route("/v1/models", list);
    for path in [
        "/v1/chat/completions",
        "/v1/responses",
        "/v1/messages",
        "/v1/messages/count_tokens",
        "/v1/models/alpha-4-High:generateContent",
    ] {
        app = app.route(path, post(receive.clone()));
    }
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let mut cfg = Config::parse(&json!({"listen":"127.0.0.1:0","providers":[{
        "id":"r","models":["alpha-4-low"],"upstream_names":{"*":"relay/*"},
        "endpoints":{"chat":base,"responses":base,"anthropic":base,"gemini":base,"models_url":format!("{base}/models")}
    }],"groups":{"pinned":["r/alpha-4-low"]}}).to_string())?;
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    let key = manage(
        root,
        "add",
        "",
        "Low only",
        vec!["r/alpha-4-low".into()],
        vec![],
    )?;
    let limited = key["key"].as_str().unwrap();
    let p = &mut cfg.providers[0];
    let discovery = catalog::discover_with_key(root, &p.endpoints, "", false, None).await?;
    assert_eq!(discovery.sync_selection(p)?, ["alpha-4"]);
    assert_eq!(p.token_limits("alpha-4"), (Some(32000), Some(4000)));
    assert_eq!(
        p.catalog_specs["alpha-4"]
            .modalities
            .as_ref()
            .unwrap()
            .input,
        ["text"]
    );
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    let restored = config::load(root)?;
    let agents = AgentCatalog::new(&restored, &restored.resolved_groups(), "codex")?;
    assert!(agents.ids.iter().any(|s| s == "r/alpha-4"));
    assert!(!agents.ids.iter().any(|s| s.ends_with("-low")));
    let owner = config::token(root)?;
    let svc = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let url = format!("http://{}", svc.addr);
    let models = client
        .get(format!("{url}/v1/models"))
        .bearer_auth(&owner)
        .send()
        .await?
        .text()
        .await?;
    assert!(
        models.contains("r/alpha-4")
            && !models.contains("alpha-4-low")
            && !models.contains("alpha-4-High"),
        "{models}"
    );
    let call = |key: &str, path: &str, body: Value| {
        client
            .post(format!("{url}/{path}"))
            .bearer_auth(key)
            .body(body.to_string())
            .send()
    };
    for (key, path, body, expected) in [
        (
            owner.as_str(),
            "v1/chat/completions",
            json!({"model":"r/alpha-4","messages":[]}),
            "relay/alpha-4-medium",
        ),
        (
            &owner,
            "v1/chat/completions",
            json!({"model":"r/alpha-4","reasoning_effort":"xhigh","messages":[]}),
            "relay/alpha-4-High",
        ),
        (
            &owner,
            "v1/responses",
            json!({"model":"alpha-4","input":"hi","reasoning":{"effort":"LOW"}}),
            "relay/alpha-4-low",
        ),
        (
            &owner,
            "v1/messages",
            json!({"model":"r/alpha-4","messages":[],"thinking":{"type":"enabled","budget_tokens":30000}}),
            "relay/alpha-4-High",
        ),
        (
            &owner,
            "v1/messages/count_tokens",
            json!({"model":"r/alpha-4","messages":[],"thinking":{"type":"adaptive"},"output_config":{"effort":"low"}}),
            "relay/alpha-4-low",
        ),
        (
            &owner,
            "v1/chat/completions",
            json!({"model":"group/pinned","messages":[],"reasoning_effort":"high"}),
            "relay/alpha-4-low",
        ),
        (
            limited,
            "v1/chat/completions",
            json!({"model":"r/alpha-4-low","messages":[],"reasoning_effort":"high"}),
            "relay/alpha-4-low",
        ),
    ] {
        let reply = call(key, path, body).await?;
        let status = reply.status().as_u16();
        let text = reply.text().await?;
        assert_eq!(status, 200, "{path} {text}");
        let (_, forwarded) = rx.try_recv()?;
        assert_eq!(forwarded["model"].as_str(), Some(expected), "{path}");
        if path == "v1/chat/completions" && expected.ends_with("High") {
            assert_eq!(forwarded["reasoning_effort"].as_str(), Some("high"));
        }
        let attempt = &svc.attempts().1[0];
        assert_eq!(attempt.sent_model.as_deref(), Some(expected));
        assert!(!attempt.swapped);
    }
    for id in ["r/alpha-4", "r/alpha-4-High", "alpha-4"] {
        assert_eq!(
            call(
                limited,
                "v1/chat/completions",
                json!({"model":id,"messages":[]})
            )
            .await?
            .status()
            .as_u16(),
            403
        );
    }
    call(
        &owner,
        "v1beta/models/r/alpha-4:generateContent",
        json!({"contents":[],"generationConfig":{"thinkingConfig":{"thinkingLevel":"HIGH"}}}),
    )
    .await?
    .error_for_status()?
    .bytes()
    .await?;
    assert_eq!(rx.try_recv()?.0, "/v1/models/alpha-4-High:generateContent");
    removed.store(true, Ordering::Relaxed);
    let report = catalog::refresh_provider(root, "r").await?;
    assert_eq!(report.delisted, ["alpha-4-low"]);
    svc.reload_model_catalog()?;
    assert_ne!(
        call(
            limited,
            "v1/chat/completions",
            json!({"model":"r/alpha-4-low","messages":[]})
        )
        .await?
        .status()
        .as_u16(),
        200
    );
    call(
        &owner,
        "v1/chat/completions",
        json!({"model":"r/alpha-4","reasoning_effort":"low","messages":[]}),
    )
    .await?
    .error_for_status()?
    .bytes()
    .await?;
    assert_eq!(
        rx.try_recv()?.1["model"].as_str(),
        Some("relay/alpha-4-medium")
    );
    assert!(rx.try_recv().is_err());
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn antigravity_menu_respects_key_aliases_exact_names_and_the_entry_limit() -> Result<()> {
    use crabforge_core::gateway::keys::manage;
    let dir = tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route("/v1/chat/completions", post(move |Incoming {body,..}| {
        tx.send(nextjson::from_slice::<Value>(&body).unwrap()).unwrap();
        async { r#"{"choices":[{"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]}"# }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let mut ids = vec!["alpha-4".to_owned(), "real".into(), "real:high".into()];
    ids.extend((0..27).map(|i| format!("z{i}")));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{
        "id":"r","models":ids,"endpoints":{"chat":base},
        "model_variants":{"alpha-4":{"bare":false,"ids":["alpha-4-low","alpha-4-medium","alpha-4-High"]}},
        "model_reasoning_levels":{"alpha-4":["low","medium","high"], "real":["low","high"], "z0":["low","high"]},
        "catalog_specs":{"alpha-4":{"context_window":90000,"max_output_tokens":8888,"modalities":{"input":["text","image"]}}}
    }],"agent_windows":{"antigravity":{"r/alpha-4":50000}}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let alias = manage(root, "add", "", "Design", vec!["r/alpha-4".into()], vec![])?;
    manage(
        root,
        "aliases",
        alias["id"].as_str().unwrap(),
        r#"{"Daily":"r/alpha-4"}"#,
        vec![],
        vec![],
    )?;
    let key = alias["key"].as_str().unwrap();
    let owner = config::token(root)?;
    let svc = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let menu = async |token: &str| -> Result<Value> {
        let bytes = client
            .get(format!("http://{}/v1/models?format=antigravity", svc.addr))
            .bearer_auth(token)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        nextjson::from_slice(&bytes).map_err(anyhow::Error::msg)
    };
    let full = menu(&owner).await?;
    let list = full["list"].as_array().unwrap();
    assert_eq!(list.len(), 32, "{full}");
    for name in ["r/real", "r/real:high", "r/alpha-4:medium", "r/z0", "r/z26"] {
        assert!(
            list.iter()
                .any(|item| item["modelId"].as_str() == Some(name)),
            "{name}"
        );
    }
    let granted = menu(key).await?;
    assert_eq!(granted["list"].as_array().unwrap().len(), 3, "{granted}");
    assert!(!granted.to_string().contains("alpha-4"));
    let high = &granted["list"][2];
    assert_eq!(high["modelId"], json!("Daily:high"));
    assert_eq!(high["displayName"], json!("Daily (High)"));
    assert_eq!(high["supportsImages"], json!(true));
    assert_eq!(high["supportsThinking"], json!(true));
    assert_eq!(high["maxTokens"], json!(50000));
    assert_eq!(high["maxOutputTokens"], json!(8888));
    let load = |token: &str, start: &str| {
        client
            .get(format!(
                "http://{}/agent/antigravity/v1/models?format=antigravity&start={start}",
                svc.addr
            ))
            .bearer_auth(token)
            .send()
    };
    let bytes = load(&owner, "r%2Fz0")
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let started: Value = nextjson::from_slice(&bytes).unwrap();
    let list = started["list"].as_array().unwrap();
    assert_eq!(list.len(), 31);
    for name in ["r/alpha-4", "r/z0:low", "r/z0:high"] {
        assert!(
            list.iter()
                .any(|entry| entry["modelId"].as_str() == Some(name)),
            "{started}"
        );
    }
    let bytes = load(key, "r%2Fz0")
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    assert_eq!(nextjson::from_slice::<Value>(&bytes).unwrap(), granted);
    let chat = |token: &str, model: &str| {
        client
            .post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(token)
            .body(json!({"model":model,"messages":[]}).to_string())
            .send()
    };
    chat(key, "Daily:high")
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let sent = rx.try_recv()?;
    assert_eq!(sent["model"], json!("alpha-4-High"));
    assert_eq!(sent["reasoning_effort"], json!("high"));
    assert_eq!(chat(key, "r/real:high").await?.status().as_u16(), 403);
    chat(&owner, "r/real:high")
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let exact = rx.try_recv()?;
    assert_eq!(exact["model"], json!("real:high"));
    assert!(exact.get("reasoning_effort").is_none());
    let mut large = config::load(root)?;
    let p = &mut large.providers[0];
    p.models.extend((27..48).map(|i| format!("z{i}")));
    p.model_reasoning_levels.insert(
        "z47".into(),
        vec!["low".into(), "medium".into(), "high".into()],
    );
    large
        .groups
        .insert("review".into(), vec!["r/z47".into(), "r/z0".into()]);
    config::save(root, &config::snapshot(root)?, &large.to_json()?)?;
    svc.reload_model_catalog()?;
    for (start, expected) in [
        ("r%2Fz47", &["r/z47:low", "r/z47:medium", "r/z47:high"][..]),
        (
            "group%2Freview",
            &["group/review:low", "group/review:high"][..],
        ),
    ] {
        let bytes = load(&owner, start)
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let served: Value = nextjson::from_slice(&bytes).unwrap();
        let ids = served["list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["modelId"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), 32);
        assert!(expected.iter().all(|name| ids.contains(name)), "{ids:?}");
        if start == "r%2Fz47" {
            assert!(ids.ends_with(expected));
        }
        assert!(!ids.contains(&"group/review:medium"));
    }
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn antigravity_effort_survives_protocol_translation_and_http_fallback() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route("/v1/chat/completions", post(move |Incoming{body,..}| {
        let request:Value=nextjson::from_slice(&body).unwrap();
        let id=request["model"].as_str().unwrap().to_owned();
        tx.send(request).unwrap();
        async move {
            let status = if id.starts_with("first-") {StatusCode::SERVICE_UNAVAILABLE} else {StatusCode::OK};
            (status,[("content-type","application/json")],json!({"id":"result","model":id,"choices":[{"index":0,"message":{"role":"assistant","content":"complete"},"finish_reason":"stop"}]}).to_string())
        }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{
        "id":"r","models":["first-1","second-2"],"endpoints":{"chat":base},
        "model_variants":{"first-1":{"bare":false,"ids":["first-1-low","first-1-high"]},
            "second-2":{"bare":false,"ids":["second-2-low","second-2-high"]}},
        "model_reasoning_levels":{"first-1":["low","high"],"second-2":["low","high"]}
    }],"groups":{"review":["r/first-1","group/backup"],"backup":["r/second-2"]},
    "group_rules":{"review":[{"use":"r/first-1","effort":"low","useEffort":"high"}],
        "backup":[{"use":"r/second-2","effort":"low","useEffort":"low"}]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let owner = config::token(root)?;
    let svc = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    for (path, body, expected) in [
        (
            "v1/responses",
            json!({"model":"group/review:low","input":"review","reasoning":{"effort":"high"}}),
            "second-2-low",
        ),
        (
            "v1/messages",
            json!({"model":"r/second-2:high","messages":[{"role":"user","content":"review"}],"max_tokens":2048,"thinking":{"type":"disabled"}}),
            "second-2-high",
        ),
        (
            "v1beta/models/r/second-2%3Alow:generateContent",
            json!({"contents":[{"role":"user","parts":[{"text":"review"}]}],"generationConfig":{"thinkingConfig":{"thinkingBudget":20000}}}),
            "second-2-low",
        ),
    ] {
        let reply = client
            .post(format!("http://{}/{path}", svc.addr))
            .bearer_auth(&owner)
            .body(body.to_string())
            .send()
            .await?;
        let status = reply.status().as_u16();
        let text = reply.text().await?;
        assert_eq!(status, 200, "{path} {text}");
        assert!(text.contains("complete"), "{text}");
        if path == "v1/responses" {
            let first = rx.try_recv()?;
            assert_eq!(first["model"], json!("first-1-high"));
            assert_eq!(first["reasoning_effort"], json!("high"));
        }
        let request = rx.try_recv()?;
        assert_eq!(request["model"], json!(expected), "{path} {request}");
        assert_eq!(
            request["reasoning_effort"],
            json!(expected.rsplit_once('-').unwrap().1)
        );
        assert!(rx.try_recv().is_err());
    }
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn relay_variants_stream_translated_turns_and_settle_distinct_model_budgets() -> Result<()> {
    use crabforge_core::gateway::keys::{budget, manage};
    let dir = tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route("/v1/chat/completions", post(move |Incoming {body,..}| {
        let sent: Value = nextjson::from_slice(&body).unwrap();
        let model = sent["model"].as_str().unwrap().to_owned();
        tx.send(sent).unwrap();
        async move {
            let start = json!({"id":"c","model":model,"choices":[{"index":0,"delta":{"role":"assistant","content":"complete"}}]});
            let end = json!({"id":"c","model":model,"choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":7,"completion_tokens":3}});
            ([("content-type","text/event-stream")], format!("data: {start}\n\ndata: {end}\n\ndata: [DONE]\n\n"))
        }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{
        "id":"r", "models":["daily"], "model_ids":{"daily":"alpha-4"},
        "model_variants":{"daily":{"bare":false,"ids":["alpha-4-low","alpha-4-High"]}},
        "model_reasoning_levels":{"daily":["low","high"]},
        "upstream_names":{"*":"vendor/*","alpha-4-High":"fixed"},
        "model_apis":{"daily":"chat"},"endpoints":{"chat":base,"responses":base}
    }],"groups":{"review":["r/daily"]},
    "group_rules":{"review":[{"use":"r/daily","effort":"on","useEffort":"xhigh"}]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let key = manage(root, "add", "", "Review", vec![], vec![])?;
    let id = key["id"].as_str().unwrap();
    for model in ["r/daily", "r/alpha-4-High"] {
        budget::edit(
            root,
            id,
            "total",
            budget::Options {
                models: vec![model.into()],
                tokens: Some(10),
                add: true,
                ..Default::default()
            },
        )?;
    }
    let svc = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let call = |path: &str, body: Value| {
        client
            .post(format!("http://{}/v1/{path}", svc.addr))
            .bearer_auth(key["key"].as_str().unwrap())
            .body(body.to_string())
            .send()
    };
    let family = json!({"model":"group/review","stream":true,"input":"review this","reasoning":{"effort":"low"}});
    let reply = call("responses", family.clone())
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(
        reply.contains("response.completed") && reply.contains("complete"),
        "{reply}"
    );
    let forwarded = rx.try_recv()?;
    assert_eq!(forwarded["model"], json!("vendor/alpha-4-High"));
    assert_eq!(forwarded["reasoning_effort"], json!("high"));
    assert_eq!(call("responses", family).await?.status().as_u16(), 429);
    let direct = json!({"model":"r/alpha-4-High","stream":true,"messages":[{"role":"user","content":"review"}]});
    call("chat/completions", direct.clone())
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    assert_eq!(rx.try_recv()?["model"], json!("fixed"));
    assert_eq!(
        call("chat/completions", direct).await?.status().as_u16(),
        429
    );
    assert!(rx.try_recv().is_err());
    svc.stop().await;
    let view = budget::configure(root, id, "list", None, None, false)?;
    for n in [0, 1] {
        assert_eq!(view["limits"][n]["usedTokens"], json!(10));
        assert_eq!(view["limits"][n]["reservedTokens"], json!(0));
    }
    server.abort();
    Ok(())
}

#[tokio::test]
async fn wire_names_follow_the_outgoing_protocol_without_changing_routes_or_tariffs() -> Result<()>
{
    use crabforge_core::usage::history;
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let upstream = move |Incoming { uri, body, .. }: Incoming| {
        let data: Value = nextjson::from_slice(&body).unwrap();
        let name = data["model"].as_str().unwrap().to_owned();
        tx.send((uri.path().to_owned(), name.clone())).unwrap();
        async move {
            let (mime, text) = if data.get("stream").and_then(Value::as_bool) == Some(true) {
                let start = json!({"id":"c","model":name,"choices":[{"index":0,"delta":{"role":"assistant","content":"ok"}}]});
                let end = json!({"id":"c","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"completion_tokens":3,"credit":0.01}});
                (
                    "text/event-stream",
                    format!("data: {start}\n\ndata: {end}\n\ndata: [DONE]\n\n"),
                )
            } else {
                let mut usage = json!({"prompt_tokens":5,"completion_tokens":3});
                if name != "plain" {
                    usage
                        .as_object_mut()
                        .unwrap()
                        .insert("credit".into(), json!(0));
                }
                ("application/json",json!({"id":"c","model":name,"choices":[{"index":0,"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}],"usage":usage}).to_string())
            };
            (
                [("content-type", mime), ("x-magpie-sent-model", "spoofed")],
                text,
            )
        }
    };
    let mut app = Router::new();
    for path in [
        "/chat/completions",
        "/v1/messages",
        "/v1/messages/count_tokens",
        "/responses",
        "/images/generations",
    ] {
        app = app.route(path, post(upstream.clone()));
    }
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let base = format!("http://{addr}");
    let cfg = json!({"listen":"127.0.0.1:0","usage_history":true,"providers":[
        {"id":"relay","models":["m"],"upstream_names":{"*":"vendor/*-preview"},"endpoints":{"chat":base},"catalog_specs":{"m":{"prices":{"input":2,"output":5}},"vendor/m-preview":{"prices":{"input":300,"output":400}}}},
        {"id":"native","models":["m"],"upstream_names":{"m":"actual"},"endpoints":{"responses":base,"anthropic":base,"chat":base}},
        {"id":"plain","models":["plain"],"endpoints":{"chat":base}}
    ]});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let svc = Service::start(root.path()).await?;
    let token = config::token(root.path())?;
    let client = crabforge_test_support::Client::default();
    let url = format!("http://{}/v1", svc.addr);
    let list = client
        .get(format!("{url}/models"))
        .bearer_auth(&token)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(list.contains("relay/m") && !list.contains("vendor/m-preview"));
    for (path, model, stream, sent) in [
        (
            "chat/completions",
            "relay/m",
            false,
            Some("vendor/m-preview"),
        ),
        ("messages", "relay/m", true, Some("vendor/m-preview")),
        ("responses", "relay/m", false, Some("vendor/m-preview")),
        ("messages/count_tokens", "native/m", false, Some("actual")),
        ("messages", "native/m", false, Some("actual")),
        ("responses", "native/m", false, Some("actual")),
        ("images/generations", "native/m", false, None),
        ("chat/completions", "plain/plain", false, None),
    ] {
        let body = match path {
            "responses" => json!({"model":model,"input":"hi","stream":stream}),
            "images/generations" => json!({"model":model,"prompt":"sky"}),
            _ => {
                json!({"model":model,"messages":[{"role":"user","content":"hi"}],"max_tokens":16,"stream":stream})
            }
        };
        let reply = client
            .post(format!("{url}/{path}"))
            .bearer_auth(&token)
            .body(body.to_string())
            .send()
            .await?;
        assert!(!reply.headers().contains_key("x-magpie-sent-model"));
        let status = reply.status().as_u16();
        let text = reply.text().await?;
        assert_eq!(status, 200, "{path}: {text}");
        let (actual_path, actual_name) = rx.try_recv()?;
        let routed = model.split_once('/').unwrap().1;
        assert_eq!(actual_name, sent.unwrap_or(routed), "{path}");
        let attempt = &svc.attempts().1[0];
        assert_eq!(attempt.upstream_model, routed);
        assert_eq!(attempt.sent_model.as_deref(), sent);
        assert!(!attempt.swapped);
        if model == "relay/m" {
            assert_eq!(actual_path, "/chat/completions");
            assert_eq!(attempt.served_model.as_deref(), sent);
            assert_eq!(attempt.credits, Some(if stream { 0.01 } else { 0. }));
            assert_eq!(attempt.tokens.unwrap().estimated_usd, Some(25e-6));
        } else if model == "plain/plain" {
            assert_eq!(attempt.credits, None);
        }
    }
    svc.stop().await;
    server.abort();
    let report = history::report(root.path(), 1, "model")?;
    assert_eq!(
        report.groups["relay/m"].tokens.estimated_usd,
        Some(3. * 25e-6)
    );
    assert_eq!(report.groups["relay/m"].credited, 3);
    assert_eq!(report.groups["relay/m"].credits, Some(0.01));
    assert_eq!(report.groups["plain/plain"].credits, None);
    assert_eq!(report.total.credits, None);
    Ok(())
}

#[tokio::test]
async fn durable_usage_counts_fallback_once_and_preserves_key_attribution() -> Result<()> {
    use crabforge_core::usage::history;
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let app=Router::new().route("/{provider}/chat/completions",post(|Incoming{param,body,..}| async move {
        let data:Value = nextjson::from_slice(&body).unwrap();
        if param=="bad" {
            assert_eq!(data["model"], json!("first-m"));
            return (StatusCode::SERVICE_UNAVAILABLE,[("content-type","application/json")],"{}".to_owned());
        }
        assert_eq!(data["model"],json!("vendor/current"));
        let usage=json!({"model":"resolved","usage":{"credit":0.005,"prompt_tokens":23,"completion_tokens":5,"prompt_tokens_details":{"cached_tokens":3}}});
        let card=json!({"magpie_search":{"query":"private-text"}});
        let end=json!({"usage":{"credit":0.01,"magpie_searches":2},"service_tier":"flex","choices":[{"finish_reason":"tool_calls"}]});
        (StatusCode::OK,[("content-type","text/event-stream")],format!("data: {usage}\n\ndata: {card}\n\ndata: {end}\n\ndata: [DONE]\n\n"))
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let name = "CRABFORGE_KEY_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let cfg = json!({"listen":"127.0.0.1:0","usage_history":true,"providers":[
        {"id":"bad","models":["m"],"upstream_names":{"*":"first-*"},"endpoints":{"chat":format!("http://{addr}/bad")}},
        {"id":"p","models":["m"],"upstream_names":{"*":"second-*","m":"vendor/current"},"key_env":name,"endpoints":{"chat":format!("http://{addr}/ok")},"catalog_specs":{"resolved":{"prices":{"input":1,"output":4,"cache_read":0}}}}],
        "groups":{"work":["bad/m","p/m"]},"model_prices":{"bad/resolved":{"input":20,"output":50}}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let client = crabforge_test_support::Client::default();
    let token = config::token(root.path())?;
    let dir = root.path().join("usage");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("2000-01-01.jsonl"), "old")?;
    std::fs::write(dir.join("notes.jsonl"), "keep")?;
    for secret in ["secret-before-rotation", "secret-after-rotation"] {
        std::fs::write(root.path().join(name), secret)?;
        let quotas =
            || crabforge_core::gateway::local_directory(root.path(), true, Some("p".into()), None);
        assert!(!quotas().await?.contains("lastServedAt"));
        let svc = Service::start(root.path()).await?;
        let req = |model: &str| {
            client.post(format!("http://{}/v1/chat/completions",svc.addr)).bearer_auth(&token)
            .header("user-agent","private-product/1").header("x-session-id","sensitive-identifier").body(json!({"stream":true,"model":model,"service_tier":"auto","messages":[{"role":"user","content":"private-text"}]}).to_string()).send()
        };
        assert!(
            req("group/work")
                .await?
                .error_for_status()?
                .text()
                .await?
                .contains("[DONE]")
        );
        assert_eq!(req("bad/m").await?.status().as_u16(), 503);
        assert!(svc.attempts().1.iter().any(|a| a.swapped
            && a.upstream_model == "m"
            && a.sent_model.as_deref() == Some("vendor/current")
            && a.credits == Some(0.01)
            && a.web_searches == 2
            && a.tier_asked == Some("auto")
            && a.tier_sent == Some("auto")
            && a.tier_served == Some("flex")
            && a.upstream_stop == Some("tool_calls")
            && a.served_model.as_deref() == Some("resolved")));
        svc.flush_usage().await;
        assert_eq!(svc.usage_failures(), 0);
        svc.stop().await;
        let restored: Value = nextjson::from_str(&quotas().await?).unwrap();
        assert_eq!(restored[0]["last"], json!(true));
        assert!(restored[0]["lastServedAt"].as_str().unwrap().ends_with('Z'));
        let index = std::fs::read_to_string(dir.join("served.json"))?;
        assert!(!index.contains(secret) && !index.contains(restored[0]["id"].as_str().unwrap()));
    }
    server.abort();
    assert!(!dir.join("2000-01-01.jsonl").exists() && dir.join("notes.jsonl").exists());
    let report = history::report(root.path(), 7, "key")?;
    let total = report.total;
    assert_eq!(total.swapped, 2);
    assert_eq!((total.web_searches, total.page_reads), (4, 0));
    assert_eq!((total.credits, total.credited), (Some(0.02), 2));
    assert_eq!(
        (total.requests, total.attempts, total.retried, total.failed),
        (4, 6, 2, 2)
    );
    assert_eq!(
        (
            total.measured,
            total.priced,
            total.tokens.cache_read,
            total.tokens.estimated_usd
        ),
        (2, 2, 6, Some(80e-6))
    );
    assert_eq!(report.groups.len(), 3);
    assert_eq!(history::report(root.path(), 30, "session")?.groups.len(), 1);
    let mut bytes = Vec::new();
    assert_eq!(history::csv(root.path(), 1, &mut bytes)?, 0);
    let csv = String::from_utf8(bytes)?;
    assert_eq!(csv.lines().count(), 7);
    assert!(
        csv.lines()
            .next()
            .unwrap()
            .ends_with("upstream_stop,credits,sent_model,web_searches,page_reads")
    );
    assert_eq!(
        csv.lines()
            .filter(|line| line.ends_with(r#",,"first-m",0,0"#))
            .count(),
        4
    );
    assert_eq!(
        csv.lines()
            .filter(|line| line.ends_with(
                r#""resolved",true,0,"auto","auto","flex","tool_calls",0.01,"vendor/current",2,0"#
            ))
            .count(),
        2
    );
    let day = std::fs::read_dir(&dir)?
        .flatten()
        .find(|f| {
            f.file_name() != "notes.jsonl" && f.path().extension().is_some_and(|e| e == "jsonl")
        })
        .unwrap()
        .path();
    let log = std::fs::read_to_string(&day)?;
    for value in [
        "private-text",
        "secret-before-rotation",
        "secret-after-rotation",
        "sensitive-identifier",
        "private-product",
        &token,
    ] {
        assert!(!csv.contains(value) && !log.contains(value));
    }
    std::fs::write(day, format!("{log}{{\"partial\":"))?;
    let report = history::report(root.path(), 30, "day")?;
    assert_eq!((report.total.requests, report.invalid_rows), (4, 1));
    Ok(())
}

#[tokio::test]
async fn group_affinity_follows_successful_leaf_turns_and_cache_reports() -> Result<()> {
    let root = tempdir()?;
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let app = Router::new().route(
        "/v1/chat/completions",
        post(|Incoming { body, .. }| async move {
            let request: Value = nextjson::from_slice(&body).unwrap();
            let model = request["model"].as_str().unwrap();
            let input = request["messages"][0]["content"].as_str().unwrap();
            let status = if model == "a" && input == "fail" {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::OK
            };
            let n = if input == "long" { 2048 } else { 12 };
            (
                status,
                [("content-type", "application/json")],
                json!({"model":model,"usage":{"prompt_tokens":n,"completion_tokens":2}})
                    .to_string(),
            )
        }),
    );
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"p","models":["a","b","c"],"endpoints":{"chat":base}}],
      "groups":{"strict":["group/inner","p/c"],"inner":["p/a","p/b"],"balanced":["p/a","p/b"],
        "auto":["p/a","p/b"],"turn":["p/a","p/b"],"off":["p/a","p/b"],"session":["p/a","p/b"]},
      "group_affinity":{"strict":"strict","balanced":"session","auto":"auto","turn":"turn","off":"off","session":"session"},
      "rotating_groups":["strict","inner","auto","turn","off"],"group_quota":{"balanced":"smart"}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let svc = Service::start(root.path()).await?;
    let key = config::token(root.path())?;
    let http = crabforge_test_support::Client::default();
    let request = |group: &str, session: &str, prompt: &str, tool: bool| {
        let mut messages = vec![json!({"role":"user","content":prompt})];
        if tool {
            messages.extend([
                json!({"role":"assistant","content":"call"}),
                json!({"role":"tool","content":"result"}),
            ]);
        }
        http.post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(&key)
            .header("x-session-id", session)
            .body(json!({"model":format!("group/{group}"),"messages":messages}).to_string())
            .send()
    };
    for (group, id, prompt, tool, expected) in [
        ("strict", "s", "start", false, "a"),
        ("strict", "s", "more", false, "a"),
        ("off", "s", "start", false, "a"),
        ("off", "s", "start", true, "b"),
        ("auto", "s", "short", false, "a"),
        ("auto", "s", "long", false, "b"),
        ("auto", "s", "again", false, "b"),
        ("turn", "s", "question", false, "a"),
        ("turn", "s", "question", true, "a"),
        ("session", "s", "fail", false, "b"),
        ("session", "s", "start", false, "b"),
        ("balanced", "s", "first", false, "a"),
        ("balanced", "t", "second", false, "b"),
        ("balanced", "t", "third", false, "b"),
    ] {
        let body = request(group, id, prompt, tool)
            .await?
            .error_for_status()?
            .text()
            .await?;
        let data: Value = nextjson::from_str(&body).unwrap();
        assert_eq!(
            data["model"].as_str(),
            Some(expected),
            "{group} {prompt}: {body}"
        );
    }
    let count = svc.attempts().1.len();
    assert_eq!(
        request("strict", "s", "fail", false)
            .await?
            .status()
            .as_u16(),
        503
    );
    assert_eq!(svc.attempts().1.len(), count + 1);
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn rotating_groups_share_turns_only_among_compatible_members() -> Result<()> {
    let listener = TcpListener::bind(ephemeral()).await?;
    let upstream = listener.local_addr()?;
    let app = Router::new().route(
        "/{provider}/embeddings",
        post(
            |Incoming {
                 param: id, body, ..
             }| async move {
                let input: Value = nextjson::from_slice(&body).unwrap();
                assert_eq!(
                    input["model"].as_str(),
                    Some(if id == "a" { "vendor/embed" } else { "m" })
                );
                let status = if id == "busy" {
                    StatusCode::TOO_MANY_REQUESTS
                } else {
                    StatusCode::OK
                };
                (status, id)
            },
        ),
    );
    let server =
        tokio::spawn(async move { crabforge_test_support::server::serve(listener, app).await });
    let root = tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
       {"id":"a","models":["m"],"model_ids":{"m":"vendor/embed"},"upstream_names":{"*":"chat/*"},"endpoints":{"chat":format!("http://{upstream}/a")}},
       {"id":"b","models":["m"],"endpoints":{"anthropic":format!("http://{upstream}/b")}},
       {"id":"c","models":["m"],"endpoints":{"chat":format!("http://{upstream}/c")}},
       {"id":"d","models":["m"],"endpoints":{"chat":format!("http://{upstream}/d")}},
       {"id":"busy","models":["m"],"endpoints":{"chat":format!("http://{upstream}/busy")}}],
       "groups":{"pool":["a/m","b/m","c/m"],"weighted":["a/m","b/m","c/m"],
                 "least":["a/m","b/m","c/m"],
                 "fallback":["a/m","busy/m","c/m"], "outer":["group/first","group/second","busy/m","c/m"],
                 "first":["busy/m","a/m"],"second":["b/m","c/m"],
                 "nested":["group/inner","d/m"],"inner":["a/m","c/m"],
                 "nested-weight":["group/inner-weight","d/m"],"inner-weight":["a/m","c/m"]},
       "group_quota":{"least":"usage"},
       "rotating_groups":["pool","outer","nested","inner"], "group_weights":{"weighted":{"a/m":3,"b/m":50},"fallback":{"busy/m":1000},"nested-weight":{"group/inner-weight":3},"inner-weight":{"c/m":2}}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let svc = Service::start(root.path()).await?;
    let http = crabforge_test_support::Client::default();
    let key = config::token(root.path())?;
    let request = |group: &str| {
        http.post(format!("http://{}/v1/embeddings", svc.addr))
            .bearer_auth(&key)
            .body(json!({"model":format!("group/{group}"), "input":"sample"}).to_string())
    };
    for (group, sequence) in [
        ("least", ["a", "c", "a", "c"]),
        ("pool", ["a", "c", "a", "c"]),
        ("weighted", ["a", "a", "c", "a"]),
        ("outer", ["a", "c", "a", "c"]),
        ("nested", ["a", "d", "c", "d"]),
        ("nested-weight", ["c", "a", "d", "c"]),
    ] {
        for expected in sequence {
            let reply = request(group).send().await?.error_for_status()?;
            assert_eq!(reply.text().await?, expected);
        }
    }
    let replies = futures_util::future::try_join_all((0..16).map(|_| {
        let req = request("weighted");
        async move { req.send().await?.error_for_status()?.text().await }
    }))
    .await?;
    assert_eq!(replies.iter().filter(|id| *id == "a").count(), 12);
    assert_eq!(replies.iter().filter(|id| *id == "c").count(), 4);
    assert_eq!(
        request("fallback")
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?,
        "a"
    );
    {
        let history = svc.history.lock().unwrap();
        let attempts: Vec<_> = history
            .iter()
            .filter(|a| a.model == "group/fallback")
            .map(|a| (a.provider.as_str(), a.status))
            .collect();
        assert_eq!(attempts, [("busy", 429), ("a", 200)]);
        let nested: Vec<_> = history
            .iter()
            .filter(|a| a.model == "group/outer")
            .map(|a| (a.provider.as_str(), a.via[0].as_str()))
            .collect();
        assert_eq!(
            nested,
            [
                ("busy", "group/first"),
                ("a", "group/first"),
                ("c", "group/second")
            ]
            .repeat(2)
        );
    }
    svc.stop().await;
    server.abort();
    Ok(())
}

#[test]
fn invalid_nested_group_edits_preserve_the_saved_graph() -> Result<()> {
    let dir = tempdir()?;
    let mut cfg = json!({"providers":[{"id":"p","models":["m"],"endpoints":{"chat":"http://localhost:8080"}}],"groups":{"g0":["p/m"]}});
    for i in 1..=8 {
        cfg.get_mut("groups")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert(format!("g{i}"), json!([format!("group/g{}", i - 1)]));
    }
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let saved = config::snapshot(dir.path())?;
    for (id, member) in [
        ("g0", "group/g8"),
        ("g8", "group/g8"),
        ("g9", "group/g8"),
        ("g2", "group/missing"),
    ] {
        let mut invalid = cfg.clone();
        invalid
            .get_mut("groups")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert(id.into(), json!([member]));
        assert!(config::save(dir.path(), &saved, &invalid.to_string()).is_err());
        assert_eq!(config::snapshot(dir.path())?, saved);
    }
    Ok(())
}

#[tokio::test]
async fn route_group_streams_first_chunk_before_upstream_finishes() -> Result<()> {
    let (release, gate) = watch::channel(false);
    let mock=Router::new().route("/busy/chat/completions",post(|_|async{StatusCode::TOO_MANY_REQUESTS}))
        .route("/ready/chat/completions",post(move |Incoming {headers, body, ..}|{
            let mut gate=gate.clone();async move {
                assert!(!headers.contains_key("authorization"));
                assert!(!headers.contains_key("cookie"));
                assert_eq!(nextjson::from_slice::<Value>(&body).unwrap(),json!({"model":"family/m","messages":[{"role":"user","content":"group/test"}],"stream":true}));
                let first=stream::once(async{Ok::<_,Infallible>(Bytes::from_static(b"data: first\n\n"))});
                let last=stream::once(async move {gate.wait_for(|v|*v).await.unwrap(); Ok(Bytes::from_static(b"data: [DONE]\n\n"))});
                ([("content-type","text/event-stream")],Body::from_stream(first.chain(last)))
            }
        }));
    let listener = TcpListener::bind(ephemeral()).await?;
    let upstream = listener.local_addr()?;
    let upstream_task = tokio::spawn(async move {
        crabforge_test_support::server::serve(listener, mock)
            .await
            .unwrap()
    });
    let dir = tempdir()?;
    let providers = ["busy", "ready"].map(|id| Provider {
        fallback: vec![],
        patience: -1,
        no_stand_in: false,
        model_protocols: Default::default(),
        model_reasoning_levels: Default::default(),
        model_variants: Default::default(),
        upstream_names: Default::default(),
        model_ids: Default::default(),
        former_models: Default::default(),
        model_apis: Default::default(),
        fast_offered: Default::default(),
        catalog_specs: Default::default(),
        price_rate: None,
        rate_windows: Vec::new(),
        max_concurrency: None,
        account_concurrency: Default::default(),
        max_accounts: None,
        max_sessions: 0,
        max_rpm: 0,
        queue_limit: 0,
        queue_wait: 0,
        contexts: Default::default(),
        outputs: Default::default(),
        free_models: Default::default(),
        catalog: String::new(),
        web_site: None,
        codex_subscription: false,
        antigravity_subscription: false,
        subscription_plugin: None,
        offline_gguf: None,
        id: id.into(),
        endpoints: Endpoints {
            chat: format!("http://{upstream}/{id}"),
            ..Default::default()
        },
        key_env: String::new(),
        models: vec!["family/m".into()],
        refresh_every: String::new(),
        auto_include: vec![],
        remote_gateway: false,
        searches: false,
        native_fetch: false,
        model_directory: None,
    });
    let cfg = Config {
        listen: ephemeral(),
        providers: providers.into(),
        groups: BTreeMap::from([(
            "test".into(),
            vec!["busy/family/m".into(), "ready/family/m".into()],
        )]),
        ..Default::default()
    };
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_json()?)?;
    let service = Service::start(dir.path()).await?;
    let client = crabforge_test_support::Client::default();
    let url = format!("http://{}/v1/chat/completions", service.addr);
    let key = config::token(dir.path())?;
    assert_eq!(client.post(&url).send().await?.status().as_u16(), 401);
    assert_eq!(
        client
            .post(&url)
            .bearer_auth(&key)
            .header("Origin", "null")
            .send()
            .await?
            .status()
            .as_u16(),
        401
    );
    let mut response=client.post(url).bearer_auth(key).header("cookie","private").body(r#"{"model":"group/test","messages":[{"role":"user","content":"group/test"}],"stream":true}"#).send().await?;
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        timeout(Duration::from_secs(5), response.chunk())
            .await??
            .unwrap(),
        "data: first\n\n"
    );
    release.send(true)?;
    assert_eq!(response.bytes().await?, "data: [DONE]\n\n");
    assert_eq!(
        service
            .history
            .lock()
            .unwrap()
            .iter()
            .map(|a| a.status)
            .collect::<Vec<_>>(),
        [429, 200]
    );
    service.stop().await;
    upstream_task.abort();
    let _ = upstream_task.await;
    Ok(())
}

#[tokio::test]
async fn group_first_content_deadline_holds_preludes_and_respects_nested_overrides() -> Result<()> {
    const SLOW_PRELUDE: &str = "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n";
    const FAST_PRELUDE: &str =
        ": ready\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}\r\n\r\n";
    const DONE: &str = "data: [DONE]\n\n";
    const JSON_REPLY: &str = r#"{"choices":[{"message":{"content":"complete"}}]}"#;
    let (release_slow, slow) = watch::channel(false);
    let (release_fast, fast) = watch::channel(false);
    let mock = Router::new()
        .route(
            "/slow/chat/completions",
            post(move |_| {
                let mut slow = slow.clone();
                async move {
                    let prelude = stream::once(async {
                        Ok::<_, Infallible>(Bytes::from_static(SLOW_PRELUDE.as_bytes()))
                    });
                    let done = stream::once(async move {
                        slow.wait_for(|v| *v).await.unwrap();
                        Ok(Bytes::from_static(DONE.as_bytes()))
                    });
                    (
                        [("content-type", "text/event-stream")],
                        Body::from_stream(prelude.chain(done)),
                    )
                }
            }),
        )
        .route(
            "/ready/chat/completions",
            post(move |_| {
                let mut fast = fast.clone();
                async move {
                    let bytes = FAST_PRELUDE.as_bytes();
                    let split = FAST_PRELUDE.find('你').unwrap() + 1;
                    let chunks = stream::iter([
                        Ok::<_, Infallible>(Bytes::from_static(&bytes[..split])),
                        Ok(Bytes::from_static(&bytes[split..])),
                    ]);
                    let done = stream::once(async move {
                        fast.wait_for(|v| *v).await.unwrap();
                        Ok(Bytes::from_static(DONE.as_bytes()))
                    });
                    (
                        [("content-type", "text/event-stream; charset=utf-8")],
                        Body::from_stream(chunks.chain(done)),
                    )
                }
            }),
        )
        .route(
            "/busy/chat/completions",
            post(|_| async { StatusCode::SERVICE_UNAVAILABLE }),
        )
        .route(
            "/cut/chat/completions",
            post(|_| async { ([("content-type", "text/event-stream")], SLOW_PRELUDE) }),
        )
        .route(
            "/json/chat/completions",
            post(|_| async {
                tokio::time::sleep(Duration::from_millis(1100)).await;
                ([("content-type", "application/json")], JSON_REPLY)
            }),
        );
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, mock));
    let dir = tempdir()?;
    let cfg = json!({
        "listen":"127.0.0.1:0",
        "providers":[
            {"id":"slow","models":["m"],"endpoints":{"chat":format!("http://{addr}/slow")}},
            {"id":"ready","models":["m"],"endpoints":{"chat":format!("http://{addr}/ready")}},
            {"id":"cut","models":["m"],"endpoints":{"chat":format!("http://{addr}/cut")}},
            {"id":"busy","models":["m"],"endpoints":{"chat":format!("http://{addr}/busy")}},
            {"id":"other","models":["m"],"endpoints":{"chat":format!("http://{addr}/ready")}},
            {"id":"json","models":["m"],"endpoints":{"chat":format!("http://{addr}/json")}}
        ],
        "groups":{
            "timed":["group/inherits","ready/m","group/rotating"],
            "cut":["cut/m","ready/m"],
            "inherits":["slow/m"],
            "wait":["group/untimed","ready/m"],
            "untimed":["slow/m"],
            "last":["busy/m","slow/m"],
            "rotating":["busy/m","other/m"],
            "json":["json/m","ready/m"]
        },
        "rotating_groups":["rotating"],
        "default_group_first_content":1,
        "group_first_content":{"untimed":-1}
    });
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let client = crabforge_test_support::Client::default();
    let url = format!("http://{}/v1/chat/completions", service.addr);
    let token = config::token(dir.path())?;
    let send = |group: &str, streaming: bool| {
        client
            .post(&url)
            .bearer_auth(&token)
            .body(
                json!({
                    "model":group,"messages":[{"role":"user","content":"hello"}],"stream":streaming
                })
                .to_string(),
            )
            .send()
    };
    let mut response = timeout(Duration::from_secs(5), send("group/timed", true)).await??;
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        timeout(Duration::from_secs(3), response.chunk())
            .await??
            .unwrap(),
        FAST_PRELUDE
    );
    let json = timeout(Duration::from_secs(5), send("group/json", false)).await??;
    assert_eq!(json.status().as_u16(), 200);
    assert_eq!(json.text().await?, JSON_REPLY);
    release_fast.send(true)?;
    assert_eq!(
        timeout(Duration::from_secs(3), response.bytes()).await??,
        DONE
    );

    // Inspecting the nested fallback must leave its first turn intact.
    let rotated = timeout(Duration::from_secs(5), send("group/rotating", true)).await??;
    assert_eq!(rotated.status().as_u16(), 200);
    assert_eq!(rotated.text().await?, format!("{FAST_PRELUDE}{DONE}"));

    let recovered = send("group/cut", true).await?;
    assert_eq!(recovered.status().as_u16(), 200);
    assert_eq!(recovered.text().await?, format!("{FAST_PRELUDE}{DONE}"));
    {
        let history = service.history.lock().unwrap();
        let attempts: Vec<_> = history.iter().rev().take(3).collect();
        assert_eq!(attempts[0].request_id, attempts[1].id);
        assert_eq!(attempts[1].request_id, attempts[1].id);
        assert_ne!(attempts[1].request_id, attempts[2].request_id);
    }

    // Both requests expose their prelude while the slow upstream is still waiting.
    let mut waits = Vec::new();
    for group in ["group/wait", "group/last"] {
        let mut response = timeout(Duration::from_secs(5), send(group, true)).await??;
        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(
            timeout(Duration::from_secs(3), response.chunk())
                .await??
                .unwrap(),
            SLOW_PRELUDE
        );
        waits.push(response);
    }
    release_slow.send(true)?;
    for response in waits {
        assert_eq!(
            timeout(Duration::from_secs(3), response.bytes()).await??,
            DONE
        );
    }
    assert_eq!(
        service
            .history
            .lock()
            .unwrap()
            .iter()
            .map(|a| (a.provider.as_str(), a.status))
            .collect::<Vec<_>>(),
        [
            ("slow", 504),
            ("ready", 200),
            ("json", 200),
            ("busy", 503),
            ("other", 200),
            ("cut", 502),
            ("ready", 200),
            ("slow", 200),
            ("busy", 503),
            ("slow", 200)
        ]
    );
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn opted_in_sse_wait_keeps_first_content_fallback_and_late_errors() -> Result<()> {
    const COMMENT: &str = ": keepalive\n\n";
    const REPLY: &str =
        "data: {\"choices\":[{\"delta\":{\"content\":\"backup\"}}]}\n\ndata: [DONE]\n\n";
    let (release, held) = watch::channel(false);
    let mock = Router::new().route(
        "/{provider}/chat/completions",
        post(move |Incoming { param: id, .. }| {
            let mut held = held.clone();
            async move {
                if id == "ready" {
                    return (
                        StatusCode::OK,
                        [("content-type", "text/event-stream")],
                        REPLY,
                    );
                }
                if id != "busy" {
                    held.wait_for(|value| *value).await.unwrap();
                }
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    [("retry-after", "7")],
                    r#"{"error":{"message":"upstream busy"}}"#,
                )
            }
        }),
    );
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, mock));
    let dir = tempdir()?;
    let providers = ["slow", "ready", "busy"].map(
        |id| json!({"id":id,"models":["m"],"endpoints":{"chat":format!("http://{addr}/{id}")}}),
    );
    let cfg = json!({
        "listen":"127.0.0.1:0","providers":providers,
        "groups":{"pool":["slow/m","ready/m"]},"group_first_content":{"pool":4}
    });
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let token = config::token(dir.path())?;
    let client = crabforge_test_support::Client::with_timeout(Duration::from_secs(12));
    let url = format!("http://{}/v1/chat/completions", service.addr);
    let send = |model: &str, keepalive: bool| {
        client
            .post(&url)
            .bearer_auth(&token)
            .header("x-crabforge-keepalive", keepalive.to_string())
            .body(
                json!({"model":model,"messages":[{"role":"user","content":"hello"}],"stream":true})
                    .to_string(),
            )
            .send()
    };
    let fast_error = send("busy/m", true).await?;
    assert_eq!(fast_error.status().as_u16(), 429);
    assert_eq!(
        fast_error.headers().get("retry-after").unwrap().to_str()?,
        "7"
    );
    let (fallback, late) = tokio::join!(send("group/pool", true), send("slow/m", true));
    let mut fallback = fallback?;
    let mut late = late?;
    for response in [&mut fallback, &mut late] {
        assert_eq!(response.status().as_u16(), 200);
        assert_eq!(response.chunk().await?.unwrap(), COMMENT);
    }
    assert_eq!(fallback.text().await?, REPLY);
    let unchanged = send("slow/m", false);
    tokio::pin!(unchanged);
    assert!(
        timeout(Duration::from_millis(50), unchanged.as_mut())
            .await
            .is_err()
    );
    release.send(true)?;
    let unchanged = unchanged.await?;
    assert_eq!(unchanged.status().as_u16(), 429);
    assert_eq!(
        unchanged.headers().get("retry-after").unwrap().to_str()?,
        "7"
    );
    let body = late.text().await?;
    let error: Value = nextjson::from_str(body.strip_prefix("data: ").unwrap().trim())
        .map_err(anyhow::Error::msg)?;
    assert_eq!(error["error"]["status"], json!(429));
    assert_eq!(error["error"]["retry_after"], json!("7"));
    assert!(
        service
            .history
            .lock()
            .unwrap()
            .iter()
            .any(|a| a.provider == "slow" && a.status == 504)
    );
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn api_rate_limit_skips_the_same_model_across_requests_and_catalog_refreshes() -> Result<()> {
    let listener = TcpListener::bind(ephemeral()).await?;
    let address = listener.local_addr()?;
    let (seen, mut calls) = tokio::sync::mpsc::unbounded_channel();
    let mock = Router::new().observe(seen).route(
        "/{provider}/chat/completions",
        post(|request: Incoming| async move {
            use crabforge_test_support::server::IntoResponse;
            let body: Value = nextjson::from_slice(&request.body).unwrap();
            if request.param == "paid" && body["model"].as_str() == Some("a") {
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    [("retry-after", "3600")],
                    "quota window",
                )
                    .into_response()
            } else {
                (StatusCode::OK, "ready").into_response()
            }
        }),
    );
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, mock));
    let dir = tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"paid","models":["a","b"],"endpoints":{"chat":format!("http://{address}/paid")}},
        {"id":"backup","models":["a"],"endpoints":{"chat":format!("http://{address}/backup")}}
    ],"groups":{"pool":["paid/a","backup/a"]}});
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let client = crabforge_test_support::Client::default();
    let url = format!("http://{}/v1/chat/completions", service.addr);
    let key = config::token(dir.path())?;
    let send = |id: &str| {
        client
            .post(&url)
            .bearer_auth(&key)
            .body(json!({"model":id,"messages":[]}).to_string())
            .send()
    };

    let first = send("paid/a").await?;
    assert_eq!(first.status().as_u16(), 429);
    assert_eq!(
        first.headers().get("retry-after").unwrap().to_str()?,
        "3600"
    );
    assert_eq!(first.text().await?, "quota window");
    assert_eq!(calls.try_recv()?, "/paid/chat/completions");
    let cached = send("paid/a").await?;
    assert_eq!(cached.status().as_u16(), 429);
    let delay: u64 = cached
        .headers()
        .get("retry-after")
        .unwrap()
        .to_str()?
        .parse()?;
    assert!((3500..=3600).contains(&delay));
    assert!(calls.try_recv().is_err());
    // The two providers advertising `a` share an automatic group alias.
    assert_eq!(send("a").await?.text().await?, "ready");
    assert_eq!(calls.try_recv()?, "/backup/chat/completions");

    let previous = config::snapshot(dir.path())?;
    let mut settings = config::load(dir.path())?.renamed_model_id("paid/a", Some("local"))?;
    settings.providers.reverse();
    config::save(dir.path(), &previous, &settings.to_json()?)?;
    service.reload_model_catalog()?;
    assert_eq!(send("paid/local").await?.status().as_u16(), 429);
    assert_eq!(send("paid/a").await?.status().as_u16(), 429);
    assert!(calls.try_recv().is_err());
    assert_eq!(send("group/pool").await?.text().await?, "ready");
    assert_eq!(calls.try_recv()?, "/backup/chat/completions");
    assert_eq!(send("paid/b").await?.text().await?, "ready");
    assert_eq!(calls.try_recv()?, "/paid/chat/completions");
    assert!(calls.try_recv().is_err());
    assert_eq!(service.history.lock().unwrap().len(), 4);
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn patience_retries_busy_members_within_group_or_direct_provider_budgets() -> Result<()> {
    use crabforge_test_support::server::IntoResponse;
    use std::sync::{Arc, Mutex};
    use tokio::time::Instant;

    let calls = Arc::new(Mutex::new(Vec::new()));
    let attempts = calls.clone();
    let mock = Router::new().route(
        "/v1/chat/completions",
        post(move |request: Incoming| {
            let attempts = attempts.clone();
            async move {
                let request: Value = nextjson::from_slice(&request.body).unwrap();
                let model = request["model"].as_str().unwrap();
                let mut calls = attempts.lock().unwrap();
                let count = calls.iter().filter(|(name, _)| name == model).count();
                calls.push((model.to_owned(), Instant::now()));
                let (status, delay, body) = match (model, count) {
                    ("first", _) => (StatusCode::TOO_MANY_REQUESTS, "2", "busy"),
                    ("second", 0 | 1) => (StatusCode::SERVICE_UNAVAILABLE, "0", "busy"),
                    ("second", _) => (StatusCode::OK, "0", "ready"),
                    ("direct", 0 | 1) | ("legacy", _) => {
                        (StatusCode::SERVICE_UNAVAILABLE, "0", "busy")
                    }
                    ("quota", _) => (StatusCode::TOO_MANY_REQUESTS, "0", "insufficient_quota"),
                    ("future", _) => (
                        StatusCode::SERVICE_UNAVAILABLE,
                        "Sat, 01 Jan 2050 00:00:00 GMT",
                        "future retry",
                    ),
                    _ => (StatusCode::OK, "0", "ready"),
                };
                if model == "undated" {
                    (
                        StatusCode::TOO_MANY_REQUESTS,
                        "Rate limited. Please retry later.",
                    )
                        .into_response()
                } else {
                    (status, [("retry-after", delay)], body).into_response()
                }
            }
        }),
    );
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, mock));
    let dir = tempdir()?;
    let cfg = json!({
        "listen":"127.0.0.1:0",
        "providers":[
            {"id":"fixture","models":["first","second","quota","future","direct","undated"],
             "patience":3,"endpoints":{"chat":format!("http://{addr}/v1")}},
            {"id":"legacy","models":["legacy"],"endpoints":{"chat":format!("http://{addr}/v1")}}
        ],
        "groups":{
            "pool":["fixture/first","fixture/second"],
            "off":["group/no-retry"],
            "no-retry":["fixture/second"],
            "direct-off":["fixture/direct"],
            "quota":["fixture/quota"],
            "future":["fixture/future"],
            "undated":["fixture/undated"]
        },
        "default_group_patience":3,
        "group_patience":{"no-retry":-1,"direct-off":-1}
    });
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let url = format!("http://{}/v1/chat/completions", service.addr);
    let token = config::token(dir.path())?;
    let client = crabforge_test_support::Client::with_timeout(Duration::from_secs(5));
    let send = |model: &str| {
        client
            .post(&url)
            .bearer_auth(&token)
            .body(json!({"model":model,"messages":[{"role":"user","content":"hello"}]}).to_string())
            .send()
    };

    let off = send("group/off").await?;
    assert_eq!(off.status().as_u16(), 503);
    assert_eq!(off.text().await?, "busy");
    let exhausted = send("group/quota").await?;
    assert_eq!(exhausted.status().as_u16(), 429);
    assert_eq!(exhausted.text().await?, "insufficient_quota");
    let undated = send("group/undated").await?;
    assert_eq!(undated.status().as_u16(), 429);
    assert_eq!(undated.text().await?, "Rate limited. Please retry later.");
    let future = send("group/future").await?;
    assert_eq!(future.status().as_u16(), 503);
    assert_eq!(future.text().await?, "future retry");
    let retried = send("group/pool").await?;
    assert_eq!(retried.status().as_u16(), 200);
    assert_eq!(retried.text().await?, "ready");
    assert_eq!(send("group/direct-off").await?.status().as_u16(), 503);
    let direct = send("fixture/direct").await?;
    assert_eq!(direct.status().as_u16(), 200);
    assert_eq!(direct.text().await?, "ready");
    assert_eq!(send("legacy/legacy").await?.status().as_u16(), 503);
    let calls = calls.lock().unwrap().clone();
    assert_eq!(
        calls
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        [
            "second", "quota", "undated", "undated", "future", "first", "second", "first",
            "second", "direct", "direct", "direct", "legacy"
        ],
    );
    assert!(calls[3].1.duration_since(calls[2].1) >= Duration::from_secs(2));
    assert!(calls[7].1.duration_since(calls[5].1) >= Duration::from_secs(2));
    assert!(calls[11].1.duration_since(calls[10].1) >= Duration::from_secs(2));
    assert_eq!(
        service
            .history
            .lock()
            .unwrap()
            .iter()
            .map(|attempt| attempt.status)
            .collect::<Vec<_>>(),
        [
            503, 429, 429, 429, 503, 429, 503, 429, 200, 503, 503, 200, 503
        ],
    );
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn group_rules_order_compatible_members_and_respect_pauses_and_manual_picks() -> Result<()> {
    let mock = Router::new().route(
        "/v1/chat/completions",
        post(|request: Incoming| async move {
            let body: Value = nextjson::from_slice(&request.body).unwrap();
            let model = body["model"].as_str().unwrap();
            let status = if model == "busy" {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::OK
            };
            (status, model.to_owned())
        }),
    );
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, mock));
    let dir = tempdir()?;
    let cfg = json!({
        "listen":"127.0.0.1:0",
        "providers":[{"id":"fixture","models":["usual","busy","second","paused"],
            "endpoints":{"chat":format!("http://{addr}/v1")}}],
        "groups":{
            "inner":["fixture/usual","fixture/paused","fixture/second","fixture/busy"],
            "outer":["group/inner"],
            "manual":["fixture/usual","fixture/paused"],
            "closed":["fixture/paused"]
        },
        "rotating_groups":["inner"],
        "group_picks":{"manual":"fixture/paused"},
        "group_rules":{
            "inner":[
                {"use":"fixture/paused","pause":true,"agents":["claude"]},
                {"use":"fixture/busy","more":["fixture/paused","fixture/second"],"folders":["C:/work/repo"],
                 "where":[{"field":"message","op":"matches","value":"/^review\\b/"},
                    {"field":"effort","op":"gte","value":"medium"},
                    {"field":"subagent","op":"not"}]},
                {"use":"fixture/second","images":true}
            ],
            "manual":[{"use":"fixture/paused","pause":true,"agents":["claude"]}],
            "closed":[{"use":"fixture/paused","pause":true,"agents":["claude"]}]
        }
    });
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let url = format!("http://{}/v1/chat/completions", service.addr);
    let token = config::token(dir.path())?;
    let client = crabforge_test_support::Client::default();
    let send = |group: &str, user: Value, subagent: bool| {
        let mut request = client
            .post(&url)
            .bearer_auth(&token)
            .header("user-agent", "claude-cli/2.1.332");
        if subagent {
            request = request.header("x-claude-code-agent-id", "reviewer");
        }
        request.body(json!({"model":group,"reasoning_effort":"high","messages":[
            {"role":"developer","content":"<env>\nWorking directory: /mnt/c/work/repo/src\n</env>"},
            {"role":"user","content":user}
        ]}).to_string()).send()
    };
    let response = send("group/outer", json!("Review the result"), false).await?;
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(response.text().await?, "second");
    let response = send("group/outer", json!("Review the result"), true).await?;
    assert_eq!(response.text().await?, "usual");
    let image =
        json!([{"type":"image_url","image_url":{"url":"https://example.invalid/image.png"}}]);
    assert_eq!(
        send("group/outer", image, false).await?.text().await?,
        "second"
    );
    assert_eq!(
        send("group/manual", json!("hello"), false)
            .await?
            .text()
            .await?,
        "paused"
    );
    assert_eq!(
        send("group/closed", json!("hello"), false)
            .await?
            .status()
            .as_u16(),
        503
    );
    assert_eq!(
        service
            .history
            .lock()
            .unwrap()
            .iter()
            .map(|attempt| attempt.status)
            .collect::<Vec<_>>(),
        [503, 200, 200, 200, 200]
    );
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn intent_classifier_is_called_only_on_reached_groups_and_uses_backups() -> Result<()> {
    let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = calls.clone();
    let mock = Router::new().route(
        "/v1/chat/completions",
        post(move |request: Incoming| {
            let seen = seen.clone();
            async move {
                let body: Value = nextjson::from_slice(&request.body).unwrap();
                let model = body["model"].as_str().unwrap();
                let first_call = {
                    let mut seen = seen.lock().unwrap();
                    let first_call = !seen.iter().any(|call| call == model);
                    seen.push(model.to_owned());
                    first_call
                };
                match model {
                    "slow" => {
                        tokio::time::sleep(Duration::from_secs(3)).await;
                        (StatusCode::SERVICE_UNAVAILABLE, String::new())
                    }
                    "decide" => {
                        assert_eq!(body["stream"].as_bool(), Some(false));
                        let messages = body["messages"].as_array().unwrap();
                        assert_eq!(messages.len(), 2);
                        let system = messages[0]["content"].as_str().unwrap();
                        assert!(system.starts_with("Judge which task was requested."));
                        let prompt: Value =
                            nextjson::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
                        assert_eq!(
                            prompt["previous_user_message"].as_str(),
                            Some("Open the report")
                        );
                        assert_eq!(
                            prompt["previous_assistant_reply"].as_str(),
                            Some("It is open")
                        );
                        assert_eq!(
                            prompt["kinds"],
                            json!([{"number":1,"intent":"Review report"}])
                        );
                        let label = if prompt["message"].as_str() == Some("Review it") {
                            "1"
                        } else {
                            "0"
                        };
                        (
                            StatusCode::OK,
                            json!({"choices":[{"message":{"content":label}}]}).to_string(),
                        )
                    }
                    "changing" => {
                        let prompt: Value =
                            nextjson::from_str(body["messages"][1]["content"].as_str().unwrap())
                                .unwrap();
                        let kinds = prompt["kinds"].as_array().unwrap();
                        let label = match kinds.as_slice() {
                            [general] if general["intent"].as_str() == Some("General review") => {
                                "0"
                            }
                            [general, deep]
                                if general["intent"].as_str() == Some("General review")
                                    && deep["intent"].as_str() == Some("Deep review") =>
                            {
                                "2"
                            }
                            _ => panic!("unexpected classifier kinds: {kinds:?}"),
                        };
                        (
                            StatusCode::OK,
                            json!({"choices":[{"message":{"content":label}}]}).to_string(),
                        )
                    }
                    "transient" if first_call => (StatusCode::SERVICE_UNAVAILABLE, String::new()),
                    "transient" => (
                        StatusCode::OK,
                        json!({"choices":[{"message":{"content":"1"}}]}).to_string(),
                    ),
                    "confidence" | "confidence-backup" => {
                        assert!(
                            body["messages"][0]["content"]
                                .as_str()
                                .unwrap()
                                .contains("include a confidence number")
                        );
                        let prompt: Value =
                            nextjson::from_str(body["messages"][1]["content"].as_str().unwrap())
                                .unwrap();
                        let answer = match (model, prompt["message"].as_str().unwrap()) {
                            (_, "Thanks") => json!({"intent":0}),
                            (_, "Low confidence") => json!({"intent":1,"confidence":0.4}),
                            ("confidence", "Out of range") => json!({"intent":1,"confidence":1.1}),
                            _ => json!({"intent":1,"confidence":0.6}),
                        };
                        (
                            StatusCode::OK,
                            json!({"choices":[{"message":{"content":answer.to_string()}}]})
                                .to_string(),
                        )
                    }
                    _ => (StatusCode::OK, model.to_owned()),
                }
            }
        }),
    );
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, mock));
    let dir = tempdir()?;
    let cfg = json!({
        "listen":"127.0.0.1:0",
        "classify_timeout":2,
        "providers":[{"id":"fixture","models":["slow","decide","changing","transient","usual","review","deep","confidence","confidence-backup"],
            "endpoints":{"chat":format!("http://{addr}/v1")}}],
        "groups":{
            "outer":["fixture/usual","group/intent"],
            "intent":["fixture/usual","fixture/review"],
            "classifier":["fixture/decide"],
            "changing":["fixture/usual","fixture/review","fixture/deep"],
            "transient":["fixture/usual","fixture/review"],
            "manual":["fixture/usual","fixture/review"],
            "threshold":["fixture/usual","fixture/review"]
        },
        "group_picks":{"manual":"fixture/usual"},
        "group_rules":{
            "intent":[{"use":"fixture/review","intent":"Review report"}],
            "changing":[{"use":"fixture/review","intent":"General review"},
                        {"use":"fixture/deep","intent":"Deep review","effort":"high"}],
            "transient":[{"use":"fixture/review","intent":"Review report"}],
            "manual":[{"use":"fixture/review","intent":"Review report"}],
            "threshold":[{"use":"fixture/review","intent":"Review report"}]
        },
        "group_classifiers":{
            "intent":{"classifier":"fixture/slow","classifierMore":["group/classifier"],"classifyPrompt":"Judge which task was requested."},
            "changing":{"classifier":"fixture/changing"},
            "transient":{"classifier":"fixture/transient"},
            "manual":{"classifier":"fixture/decide","intentSure":0},
            "threshold":{"classifier":"fixture/confidence","classifierMore":["fixture/confidence-backup"],"intentSure":0.6}
        }
    });
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let url = format!("http://{}/v1/chat/completions", service.addr);
    let token = config::token(dir.path())?;
    let client = crabforge_test_support::Client::with_timeout(Duration::from_secs(5));
    let send = |group: &str, message: &str, with_tools: bool, reasoning: &str| {
        let mut messages = vec![
            json!({"role":"system","content":"Internal system instructions"}),
            json!({"role":"user","content":"Open the report"}),
            json!({"role":"assistant","content":"It is open"}),
            json!({"role":"user","content":message}),
        ];
        if with_tools {
            messages.extend([
                json!({"role":"assistant","content":"Checking the report"}),
                json!({"role":"tool","content":"Tool output","tool_call_id":"report"}),
            ]);
        }
        let request = json!({"model":group,"messages":messages,"reasoning_effort":reasoning});
        client
            .post(&url)
            .bearer_auth(&token)
            .header("x-session-id", "intent-fixture")
            .body(request.to_string())
            .send()
    };
    assert_eq!(
        send("group/outer", "Review it", false, "none")
            .await?
            .text()
            .await?,
        "usual"
    );
    assert_eq!(
        send("group/manual", "Review it", false, "none")
            .await?
            .text()
            .await?,
        "usual"
    );
    let (first, concurrent) = tokio::join!(
        send("group/intent", "Review it", false, "none"),
        send("group/intent", "Review it", false, "none"),
    );
    assert_eq!(first?.text().await?, "review");
    assert_eq!(concurrent?.text().await?, "review");
    assert_eq!(
        send("group/intent", "Review it", true, "high")
            .await?
            .text()
            .await?,
        "review"
    );
    assert_eq!(
        send("group/intent", "Thanks", false, "none")
            .await?
            .text()
            .await?,
        "usual"
    );
    assert_eq!(
        *calls.lock().unwrap(),
        [
            "usual", "usual", "slow", "decide", "review", "review", "review", "slow", "decide",
            "usual"
        ]
    );

    calls.lock().unwrap().clear();
    for (group, with_tools, reasoning, expected) in [
        ("group/changing", false, "none", "usual"),
        ("group/changing", false, "none", "usual"),
        ("group/changing", true, "high", "usual"),
        ("group/changing", false, "high", "deep"),
        ("group/changing", false, "high", "deep"),
        ("group/changing", false, "none", "usual"),
        ("group/transient", false, "none", "usual"),
        ("group/transient", true, "high", "review"),
        ("group/transient", false, "none", "review"),
    ] {
        assert_eq!(
            send(group, "Review it", with_tools, reasoning)
                .await?
                .text()
                .await?,
            expected
        );
    }
    assert_eq!(
        *calls.lock().unwrap(),
        [
            "changing",
            "usual",
            "usual",
            "usual",
            "changing",
            "deep",
            "deep",
            "usual",
            "transient",
            "usual",
            "transient",
            "review",
            "review"
        ]
    );

    calls.lock().unwrap().clear();
    for (message, with_tools, expected) in [
        ("Low confidence", false, "usual"),
        ("Low confidence", true, "usual"),
        ("Review it", false, "review"),
        ("Out of range", false, "review"),
        ("Thanks", false, "usual"),
    ] {
        assert_eq!(
            send("group/threshold", message, with_tools, "none")
                .await?
                .text()
                .await?,
            expected
        );
    }
    assert_eq!(
        *calls.lock().unwrap(),
        [
            "confidence",
            "usual",
            "usual",
            "confidence",
            "review",
            "confidence",
            "confidence-backup",
            "review",
            "confidence",
            "usual",
        ]
    );
    calls.lock().unwrap().clear();
    let limited = crabforge_core::gateway::keys::manage(
        dir.path(),
        "add",
        "",
        "Reviewer",
        vec!["group/threshold".into()],
        vec![],
    )?;
    let as_reviewer = |model: &str| {
        client
            .post(&url)
            .bearer_auth(limited["key"].as_str().unwrap())
            .header("x-session-id", "intent-fixture")
            .body(
                json!({"model":model,"messages":[{"role":"user","content":"Review it"}]})
                    .to_string(),
            )
            .send()
    };
    assert_eq!(
        as_reviewer("fixture/confidence").await?.status().as_u16(),
        403
    );
    assert_eq!(
        as_reviewer("group/threshold").await?.text().await?,
        "review"
    );
    assert_eq!(*calls.lock().unwrap(), ["confidence", "review"]);
    let config = config::load(dir.path())?;
    let shared = config.share_group("intent")?;
    let (restored, report) = config.import_group(&shared, false)?;
    assert_eq!(
        restored.group_classifiers[&report.id].classifier_more,
        ["group/classifier"]
    );
    assert_eq!(restored.group_rules[&report.id][0].intent, "Review report");
    for (group, threshold) in [("threshold", 0.6), ("manual", 0.0)] {
        let (restored, report) = config.import_group(&config.share_group(group)?, false)?;
        assert_eq!(
            restored.group_classifiers[&report.id].intent_sure,
            Some(threshold)
        );
    }
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn tool_continuation_holds_the_rule_until_paused_or_outgrown() -> Result<()> {
    let mock = Router::new().route(
        "/v1/chat/completions",
        post(|request: Incoming| async move {
            let body: Value = nextjson::from_slice(&request.body).unwrap();
            format!(
                "{}:{}",
                body["model"].as_str().unwrap(),
                body["reasoning_effort"].as_str().unwrap()
            )
        }),
    );
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, mock));
    let root = tempdir()?;
    let cfg = json!({
        "listen":"127.0.0.1:0",
        "providers":[{"id":"fixture","models":["small","large","backup"],
            "contexts":{"*":1000,"small":100},
            "model_reasoning_levels":{"small":["medium","high"],"large":["medium","high"]},
            "endpoints":{"chat":format!("http://{addr}/v1")}}],
        "groups":{"review":["fixture/backup","fixture/large","fixture/small","group/manual"],
            "manual":["fixture/large","fixture/backup"]},
        "group_picks":{"manual":"fixture/large"},
        "group_rules":{"review":[
            {"use":"fixture/small","pause":true,"folders":["C:/paused"]},
            {"use":"fixture/large","tokens":95,"useEffort":"high"},
            {"use":"fixture/small","effort":"low","where":[{"field":"effort","op":"is","value":"low"}],"useEffort":"medium"}
        ]}
    });
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let service = Service::start(root.path()).await?;
    let url = format!("http://{}/v1/chat/completions", service.addr);
    let token = config::token(root.path())?;
    let client = crabforge_test_support::Client::default();
    let send = |session: &str, effort: &str, result: Option<usize>, paused: bool, new: bool| {
        let mut messages = vec![json!({"role":"user","content":"Review the report"})];
        if paused {
            messages.insert(
                0,
                json!({"role":"system","content":"Working directory: C:/paused"}),
            );
        }
        if let Some(size) = result {
            messages.push(
                json!({"role":"assistant","tool_calls":[{"id":"report","type":"function",
                "function":{"name":"report","arguments":"{}"}}]}),
            );
            messages
                .push(json!({"role":"tool","tool_call_id":"report","content":"x".repeat(size)}));
        }
        if new {
            messages.push(json!({"role":"user","content":"Check it again"}));
        }
        client
            .post(&url)
            .bearer_auth(&token)
            .header("x-session-id", session)
            .body(
                json!({"model":"group/review","messages":messages,"reasoning_effort":effort})
                    .to_string(),
            )
            .send()
    };
    for (session, effort, result, paused, new, expected) in [
        ("original", "low", None, false, false, "small:medium"),
        ("original", "high", Some(8), false, false, "small:medium"),
        ("different", "high", Some(8), false, false, "backup:high"),
        ("original", "high", Some(8), true, false, "backup:high"),
        ("original", "high", Some(8), false, true, "backup:high"),
        ("original", "low", Some(400), false, false, "large:high"),
        ("original", "low", Some(8), false, false, "large:high"),
    ] {
        assert_eq!(
            send(session, effort, result, paused, new)
                .await?
                .text()
                .await?,
            expected
        );
    }
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn gemini_effort_fits_the_native_model_on_each_attempt() -> Result<()> {
    use crabforge_test_support::server::IntoResponse;
    use std::sync::{Arc, Mutex};

    let calls = Arc::new(Mutex::new(Vec::<(String, Value)>::new()));
    let seen = calls.clone();
    let mock = Router::new()
        .route(
            "/v1/chat/completions",
            post(|_: Incoming| async {
                json!({"choices":[{"message":{"content":"{\"intent\":0,\"effort\":\"medium\"}"}}]})
                    .to_string()
            }),
        )
        .fallback(post(move |req: Incoming| {
            let seen = seen.clone();
            async move {
                let path = req.uri.path();
                let model = path
                    .split('/')
                    .next_back()
                    .unwrap()
                    .split(':')
                    .next()
                    .unwrap();
                let body: Value = nextjson::from_slice(&req.body).unwrap();
                assert!(body.get("model").is_none());
                seen.lock().unwrap().push((model.to_owned(), body));
                if model == "gemini-4-neon" {
                    (StatusCode::SERVICE_UNAVAILABLE, "busy").into_response()
                } else if path.ends_with(":streamGenerateContent") {
                    (
                        [("content-type", "text/event-stream")],
                        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"ready\"}]},\"finishReason\":\"STOP\"}]}\r\n\r\n",
                    )
                        .into_response()
                } else {
                    (StatusCode::OK, "ready").into_response()
                }
            }
        }));
    let listener = TcpListener::bind(ephemeral()).await?;
    let base = format!("http://{}", listener.local_addr()?);
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, mock));
    let root = tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"google","models":["gemini-4-neon","gemini-2.5-flash","gemini-3.1-pro-preview","custom"],"endpoints":{"gemini":&base}},
        {"id":"classifier","models":["judge"],"endpoints":{"chat":format!("{base}/v1")}}
    ],"groups":{
        "fixed":["google/gemini-4-neon","google/gemini-2.5-flash"],
        "automatic":["google/gemini-3.1-pro-preview"],
        "unknown":["google/custom"]
    },"group_rules":{"fixed":[{"use":"google/gemini-4-neon","more":["google/gemini-2.5-flash"],"useEffort":"xhigh",
        "where":[{"field":"message","op":"starts","value":"review"}]}],
        "unknown":[{"use":"google/custom","useEffort":"high","where":[{"field":"message","op":"starts","value":"review"}]}]},
    "group_classifiers":{"automatic":{"classifier":"classifier/judge","effort":"auto"}}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let service = Service::start(root.path()).await?;
    let token = config::token(root.path())?;
    let client = crabforge_test_support::Client::default();
    let send = |group: &str, action: &str, options: Value| {
        let mut body = json!({"contents":[{"role":"user","parts":[{"text":"Review the report"}]}]});
        body.as_object_mut()
            .unwrap()
            .extend(options.as_object().unwrap().clone());
        client
            .post(format!(
                "http://{}/v1beta/models/group/{group}:{action}",
                service.addr
            ))
            .bearer_auth(&token)
            .body(body.to_string())
            .send()
    };
    let options = json!({"generationConfig":{"temperature":0.7,"thinkingConfig":{"thinkingLevel":"LOW","includeThoughts":true}}});
    let reply = send("fixed", "streamGenerateContent", options).await?;
    assert_eq!(reply.status().as_u16(), 200);
    assert_eq!(
        reply.text().await?,
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"ready\"}]},\"finishReason\":\"STOP\"}]}\r\n\r\n"
    );
    let options = json!({"generation_config":{"thinking_config":{"thinking_budget":-1,"include_thoughts":false}}});
    assert_eq!(
        send("automatic", "generateContent", options)
            .await?
            .status()
            .as_u16(),
        200
    );
    let options = json!({"generationConfig":{"thinkingConfig":{"thinkingBudget":0}}});
    assert_eq!(
        send("fixed", "generateContent", options)
            .await?
            .status()
            .as_u16(),
        200
    );
    let options = json!({"generationConfig":{"thinkingConfig":{"thinkingLevel":"LOW"}}});
    assert_eq!(
        send("unknown", "generateContent", options.clone())
            .await?
            .status()
            .as_u16(),
        200
    );
    let calls = calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 6);
    assert_eq!(calls[0].0, "gemini-4-neon");
    assert_eq!(calls[1].0, "gemini-2.5-flash");
    assert_eq!(calls[2].0, "gemini-3.1-pro-preview");
    assert_eq!(
        calls[0].1["generationConfig"],
        json!({"temperature":0.7,"thinkingConfig":{"includeThoughts":true,"thinkingLevel":"XHIGH"}})
    );
    assert_eq!(
        calls[1].1["generationConfig"],
        json!({"temperature":0.7,"thinkingConfig":{"includeThoughts":true,"thinkingBudget":24576}})
    );
    assert_eq!(
        calls[2].1["generation_config"]["thinking_config"],
        json!({"include_thoughts":false,"thinking_level":"MEDIUM"})
    );
    for (_, body) in &calls[3..5] {
        assert_eq!(
            body["generationConfig"]["thinkingConfig"],
            json!({"thinkingBudget":0})
        );
    }
    assert_eq!(calls[5].0, "custom");
    assert_eq!(calls[5].1["generationConfig"], options["generationConfig"]);
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn route_rule_effort_fits_each_model_and_preserves_native_options() -> Result<()> {
    use std::sync::{Arc, Mutex};

    let calls = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen = calls.clone();
    let answer = move |request: Incoming| {
        let seen = seen.clone();
        async move {
            let body: Value = nextjson::from_slice(&request.body).unwrap();
            let status = if body["model"].as_str() == Some("primary") {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::OK
            };
            seen.lock().unwrap().push(body);
            (status, "reply")
        }
    };
    let mock = Router::new()
        .route("/v1/chat/completions", post(answer.clone()))
        .route("/v1/responses", post(answer.clone()))
        .route("/v1/messages", post(answer));
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, mock));
    let dir = tempdir()?;
    let base = format!("http://{addr}/v1");
    let cfg = json!({
        "listen":"127.0.0.1:0",
        "providers":[{"id":"fixture", "models":["primary","backup","unknown"],
            "model_reasoning_levels":{"primary":["low","medium"]},
            "endpoints":{"chat":base,"responses":base,"anthropic":base}}],
        "model_efforts":{"fixture/primary":["low"],"fixture/backup":["low","high","xhigh"]},
        "groups":{
            "outer":["fixture/primary","group/nested"],
            "nested":["fixture/backup"],
            "unknown":["fixture/unknown"]
        },
        "group_rules":{
            "outer":[{"use":"fixture/primary","effort":"on","useEffort":"high"}],
            "nested":[{"use":"fixture/backup","effort":"on","useEffort":"max"}],
            "unknown":[{"use":"fixture/unknown","effort":"on","useEffort":"high"}]
        }
    });
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let token = config::token(dir.path())?;
    let client = crabforge_test_support::Client::with_timeout(Duration::from_secs(5));
    let send = |path: &str, body: Value| {
        client
            .post(format!("http://{}/v1/{path}", service.addr))
            .bearer_auth(&token)
            .body(body.to_string())
            .send()
    };
    assert_eq!(
        send(
            "chat/completions",
            json!({"model":"group/outer","reasoning_effort":"low",
        "messages":[{"role":"user","content":"Review"}]})
        )
        .await?
        .status()
        .as_u16(),
        200
    );
    assert_eq!(
        send(
            "chat/completions",
            json!({"model":"group/unknown","reasoning_effort":"low",
        "messages":[{"role":"user","content":"Review"}]})
        )
        .await?
        .status()
        .as_u16(),
        200
    );
    assert_eq!(
        send(
            "responses",
            json!({"model":"group/nested","input":"Review",
        "reasoning":{"effort":"low","summary":"auto","context":"all_turns"}})
        )
        .await?
        .status()
        .as_u16(),
        200
    );
    assert_eq!(send("messages", json!({"model":"group/nested","max_tokens":5000,
        "thinking":{"type":"enabled","budget_tokens":1024},"output_config":{"effort":"low","format":{"type":"json_schema"}},
        "messages":[{"role":"user","content":"Review"}]})).await?.status().as_u16(), 200);
    assert_eq!(
        send(
            "messages",
            json!({"model":"group/nested","max_tokens":5000,
        "thinking":{"type":"adaptive"},"messages":[{"role":"user","content":"Review"}]})
        )
        .await?
        .status()
        .as_u16(),
        200
    );
    assert_eq!(
        send(
            "responses",
            json!({"model":"group/nested","input":"Title",
        "reasoning":{"effort":"none"}})
        )
        .await?
        .status()
        .as_u16(),
        200
    );

    let requests = calls.lock().unwrap().clone();
    assert_eq!(requests.len(), 7);
    assert_eq!(requests[0]["model"].as_str(), Some("primary"));
    assert_eq!(requests[0]["reasoning_effort"].as_str(), Some("medium"));
    assert_eq!(requests[1]["model"].as_str(), Some("backup"));
    assert_eq!(requests[1]["reasoning_effort"].as_str(), Some("xhigh"));
    assert_eq!(requests[2]["reasoning_effort"].as_str(), Some("low"));
    assert_eq!(requests[3]["reasoning"]["effort"].as_str(), Some("xhigh"));
    assert_eq!(requests[3]["reasoning"]["summary"].as_str(), Some("auto"));
    assert_eq!(
        requests[3]["reasoning"]["context"].as_str(),
        Some("all_turns")
    );
    assert_eq!(
        requests[4]["thinking"]["budget_tokens"].as_u64(),
        Some(4999)
    );
    assert_eq!(
        requests[4]["output_config"]["effort"].as_str(),
        Some("xhigh")
    );
    assert_eq!(
        requests[4]["output_config"]["format"]["type"].as_str(),
        Some("json_schema")
    );
    assert_eq!(
        requests[5]["output_config"]["effort"].as_str(),
        Some("xhigh")
    );
    assert_eq!(requests[6]["reasoning"]["effort"].as_str(), Some("none"));
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn automatic_effort_shares_the_intent_verdict_and_flows_into_subgroups() -> Result<()> {
    use std::sync::{Arc, Mutex};

    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    let mock = Router::new().route(
        "/v1/chat/completions",
        post(move |request: Incoming| {
            let seen = seen.clone();
            async move {
                let body: Value = nextjson::from_slice(&request.body).unwrap();
                let model = body["model"].as_str().unwrap();
                let effort = body
                    .get("reasoning_effort")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let reply = match model {
                    "primary" => "invalid JSON",
                    "backup" => {
                        let question: Value =
                            nextjson::from_str(body["messages"][1]["content"].as_str().unwrap())
                                .unwrap();
                        if question["kinds"].as_array().unwrap().is_empty() {
                            "{\"effort\":\"high\"}"
                        } else {
                            "{\"intent\":1,\"effort\":\"high\",\"confidence\":0.6}"
                        }
                    }
                    _ => "done",
                };
                seen.lock().unwrap().push((model.to_owned(), effort));
                json!({"choices":[{"message":{"role":"assistant","content":reply}}]}).to_string()
            }
        }),
    );
    let listener = TcpListener::bind(ephemeral()).await?;
    let addr = listener.local_addr()?;
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, mock));
    let dir = tempdir()?;
    let cfg = json!({
        "listen":"127.0.0.1:0",
        "providers":[{"id":"fixture", "models":["ordinary","reasoner","primary","backup"],
            "endpoints":{"chat":format!("http://{addr}/v1")}}],
        "model_efforts":{"fixture/reasoner":["low","xhigh"]},
        "groups":{"outer":["fixture/ordinary","group/nested"],"nested":["fixture/reasoner"]},
        "group_rules":{"outer":[{"use":"group/nested","intent":"Review","effort":"on"}]},
        "group_classifiers":{
            "outer":{"effort":"auto","classifier":"fixture/primary","classifierMore":["fixture/backup"],"intentSure":0.6},
            "nested":{"effort":"auto","classifier":"fixture/backup"}
        }
    });
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let config = config::load(dir.path())?;
    let share = config.share_group("outer")?;
    let (copied, report) = config.import_group(&share, false)?;
    assert_eq!(copied.group_classifiers[&report.id].effort, "auto");
    let service = Service::start(dir.path()).await?;
    let token = config::token(dir.path())?;
    let client = crabforge_test_support::Client::with_timeout(Duration::from_secs(5));
    let send = |group: &str, effort: &str, continuation: bool| {
        let mut messages = vec![json!({"role":"user","content":"Review the report"})];
        if continuation {
            messages.extend([
                json!({"role":"assistant","tool_calls":[{"id":"lookup","type":"function",
                    "function":{"name":"read_report","arguments":"{}"}}]}),
                json!({"role":"tool","tool_call_id":"lookup","content":"The report is ready"}),
            ]);
        }
        let body =
            json!({"model":format!("group/{group}"),"reasoning_effort":effort,"messages":messages});
        client
            .post(format!("http://{}/v1/chat/completions", service.addr))
            .bearer_auth(&token)
            .header("X-Session-ID", "auto-effort")
            .body(body.to_string())
            .send()
    };
    for (group, effort, continuation) in [
        ("outer", "low", false),
        ("outer", "medium", true),
        ("outer", "none", false),
        ("nested", "low", false),
    ] {
        assert_eq!(
            send(group, effort, continuation).await?.status().as_u16(),
            200
        );
    }
    let calls = calls.lock().unwrap().clone();
    assert_eq!(
        calls
            .iter()
            .map(|(model, effort)| (model.as_str(), effort.as_deref()))
            .collect::<Vec<_>>(),
        [
            ("primary", None),
            ("backup", None),
            ("reasoner", Some("xhigh")),
            ("reasoner", Some("xhigh")),
            ("ordinary", Some("none")),
            ("backup", None),
            ("reasoner", Some("xhigh")),
        ]
    );
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn quic_peer_identity_and_gateway_key_are_both_required() -> Result<()> {
    let server_dir = tempdir()?;
    let client_dir = tempdir()?;
    let client_key = peer::identity(client_dir.path())?;
    let allowed = client_key.public().to_peer_id();
    assert_eq!(
        peer::identity(client_dir.path())?.public().to_peer_id(),
        allowed
    );
    let cfg = Config {
        listen: ephemeral(),
        peer_listen: "/ip4/127.0.0.1/udp/0/quic-v1".into(),
        allowed_peers: vec![allowed.to_string()],
        ..Default::default()
    };
    config::save(
        server_dir.path(),
        &config::snapshot(server_dir.path())?,
        &cfg.to_json()?,
    )?;
    let service = Service::start(server_dir.path()).await?;
    let address = service.peer.as_ref().unwrap().address.to_string();
    let (local, task) = peer::tunnel(client_key, &address, ephemeral()).await?;
    let url = format!("http://{local}/v1/models");
    let http = crabforge_test_support::Client::with_timeout(Duration::from_secs(5));
    assert_eq!(http.get(&url).send().await?.status().as_u16(), 401);
    let response = http
        .get(&url)
        .bearer_auth(config::token(server_dir.path())?)
        .send()
        .await?;
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        nextjson::from_slice::<Value>(&response.bytes().await?).map_err(anyhow::Error::msg)?,
        json!({"object":"list","data":[]})
    );
    let stranger = libp2p::identity::Keypair::generate_ed25519();
    for path in [
        "crabforge/accounts",
        "magpie/quotas",
        "crabforge/route?session=test",
    ] {
        let response = http
            .get(format!("http://{local}/v1/{path}"))
            .bearer_auth(config::token(server_dir.path())?)
            .send()
            .await?;
        assert_eq!(response.status().as_u16(), 403);
    }
    if let Ok((untrusted, denied)) = peer::tunnel(stranger, &address, ephemeral()).await {
        // The dialer can complete TLS just before the listener rejects its identity.
        let response = http
            .get(format!("http://{untrusted}/v1/models"))
            .bearer_auth(config::token(server_dir.path())?)
            .send()
            .await;
        assert!(response.is_err());
        denied.abort();
        let _ = denied.await;
    }
    task.abort();
    let _ = task.await;
    service.stop().await;
    Ok(())
}

#[test]
fn concurrent_edit_and_corrupt_file_preserve_disk_state() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path();
    let old = config::snapshot(path)?;
    let changed = Config {
        listen: ephemeral(),
        ..Default::default()
    }
    .to_json()?;
    config::save(path, &old, &changed)?;
    assert!(config::save(path, &old, &old).is_err());
    assert_eq!(config::load(path)?.listen, ephemeral());
    std::fs::write(path.join("settings.json"), b"{")?;
    assert!(config::save(path, &old, &old).is_err());
    assert_eq!(std::fs::read(path.join("settings.json"))?, b"{");
    Ok(())
}
