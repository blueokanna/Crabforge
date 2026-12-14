use anyhow::Result;
use crabforge_core::{
    config::{self, Config, Endpoints, Provider},
    service::Service,
    webchat::WebPrompt,
};
use crabforge_test_support::server::{Body, IntoResponse, Response};
use crabforge_test_support::server::{Incoming, Json, Router, post};
use nextjson::{Value, json};
use std::{collections::BTreeMap, net::SocketAddr};
use std::{convert::Infallible, sync::Arc, time::Duration};
use tokio::net::TcpListener;
use tokio::sync::Notify;

fn request(protocol: &str, model: &str, stream: bool) -> (String, Value) {
    match protocol {
        "chat" => (
            "/v1/chat/completions".into(),
            json!({"model":model,"messages":[{"role":"user","content":"city?"}],"stream":stream,"store":false}),
        ),
        "responses" => (
            "/v1/responses".into(),
            json!({"model":model,"input":"city?","stream":stream,"store":false}),
        ),
        "anthropic" => (
            "/v1/messages".into(),
            json!({"model":model,"messages":[{"role":"user","content":[{"type":"text","text":"city?"}]}],"max_tokens":37,"stream":stream}),
        ),
        "gemini" => (
            format!(
                "/v1beta/models/{model}:{}",
                if stream {
                    "streamGenerateContent"
                } else {
                    "generateContent"
                }
            ),
            json!({"contents":[{"role":"user","parts":[{"text":"city?"}]}]}),
        ),
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn codex_and_claude_code_tool_results_translate_to_chat() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}", listener.local_addr()?);
    let (send, mut received) = tokio::sync::mpsc::unbounded_channel();
    let router = Router::new().fallback(post(move |request: Incoming| {
        let send = send.clone();
        async move {
            send.send(request.body).unwrap();
            Json(json!({"choices":[{"message":{"role":"assistant","content":"Done"},"finish_reason":"stop"}]}))
        }
    }));
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, router));
    let root = tempfile::tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"chat","models":["m"],"model_reasoning_levels":{"m":["low"]},"endpoints":{"chat":endpoint}}]});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let service = Service::start(root.path()).await?;
    let key = config::token(root.path())?;
    let client = crabforge_test_support::Client::default();
    let model = "chat/m";
    let responses = json!({
        "model": model,
        "input": [
            {"type":"message","role":"user","content":[{"type":"input_text","text":"Read the fixture"}]},
            {"type":"function_call","call_id":"call_fixture","name":"read_file","arguments":"{}"},
            {"type":"function_call_output","call_id":"call_fixture","output":"fixture contents"}
        ],
        "tools": [{"type":"function","name":"read_file","strict":false,"parameters":{"type":"object"}}],
        "store": false, "stream": true, "parallel_tool_calls": false,
        "client_metadata": {"thread_id":"fixture"}, "prompt_cache_key": "fixture",
        "include": ["reasoning.encrypted_content"], "reasoning": {"effort":"low"},
        "text": {"format":{"type":"text"},"verbosity":"low"}
    });
    let messages = json!({
        "model": model,
        "messages": [
            {"role":"user","content":"Read the fixture"},
            {"role":"assistant","content":[{"type":"tool_use","id":"call_fixture","name":"read_file","input":{}}]},
            {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_fixture","content":"file missing","is_error":true}]},
            {"role":"system","content":"Continue using the client tools when needed."}
        ],
        "tools": [{"name":"read_file","input_schema":{"type":"object"}}],
        "tool_choice": {"type":"auto","disable_parallel_tool_use":true},
        "max_tokens": 2048, "stream": true,
        "context_management": {"edits":[{"type":"clear_thinking_20251015","keep":"all"}]}
    });
    for (path, body, output, completion) in [
        (
            "/agent/codex/v1/responses",
            responses,
            "fixture contents",
            "event: response.completed",
        ),
        (
            "/agent/claude/v1/messages?beta=true",
            messages,
            "Tool execution failed:\nfile missing",
            "event: message_stop",
        ),
    ] {
        let reply = client
            .post(format!("http://{}{path}", service.addr))
            .bearer_auth(&key)
            .body(body.to_string())
            .send()
            .await?;
        let status = reply.status().as_u16();
        let reply = reply.text().await?;
        assert_eq!(status, 200, "{path}: {reply}");
        assert!(reply.contains(completion), "{path}: {reply}");
        let chat = received.try_recv()?;
        let payload: Value = nextjson::from_slice(&chat).map_err(anyhow::Error::msg)?;
        assert_eq!(payload["parallel_tool_calls"], json!(false));
        assert_eq!(
            payload["messages"][2],
            json!({"role":"tool","tool_call_id":"call_fixture","content":output})
        );
        assert_eq!(payload["tools"][0]["function"]["name"], json!("read_file"));
        assert!(payload.get("client_metadata").is_none());
        assert!(payload.get("context_management").is_none());
        assert!(WebPrompt::parse(&chat)?.stream());
    }
    service.stop().await;
    upstream.abort();
    Ok(())
}

async fn vendor(
    Incoming {
        uri, headers, body, ..
    }: Incoming,
) -> Json {
    let req: Value = nextjson::from_slice(&body).unwrap();
    assert!(req.to_string().contains("city?"));
    assert!(!headers.contains_key("authorization"));
    let args = json!({"city":"上海"});
    let native = match uri.path() {
        "/chat/completions" => {
            json!({"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[{"type":"function","id":"call_7","function":{"name":"weather","arguments":args.to_string()}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":13,"completion_tokens":6}})
        }
        "/responses" => {
            json!({"status":"completed","output":[{"type":"function_call","call_id":"call_7","name":"weather","arguments":args.to_string()}],"usage":{"input_tokens":13,"output_tokens":6}})
        }
        "/v1/messages" => {
            assert_eq!(
                headers.get("anthropic-version").unwrap().to_str().unwrap(),
                "2023-06-01"
            );
            assert!(req["max_tokens"].as_u64().unwrap() > 0);
            json!({"content":[{"type":"tool_use","id":"call_7","name":"weather","input":args}],"stop_reason":"tool_use","usage":{"input_tokens":13,"output_tokens":6}})
        }
        "/v1beta/models/m:generateContent" | "/v1beta/models/m:streamGenerateContent" => {
            assert!(req.get("model").is_none());
            json!({"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"id":"call_7","name":"weather","args":args}}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":13,"candidatesTokenCount":6}})
        }
        path => panic!("unexpected vendor path {path}"),
    };
    Json(native)
}

#[tokio::test]
async fn token_limits_are_consistent_for_discovery_nested_groups_and_messages_defaults()
-> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}", listener.local_addr()?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let server = tokio::spawn(crabforge_test_support::server::serve(listener,Router::new().route("/v1/messages",post(move |Incoming {body,..}| {
        let request: Value = nextjson::from_slice(&body).unwrap();
        tx.send(request["max_tokens"].as_u64().unwrap()).unwrap();
        async { Json(json!({"content":[{"type":"text","text":"ok"}],"stop_reason":"end_turn","usage":{"input_tokens":1,"output_tokens":1}})) }
    }))));
    let root = tempfile::tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"anthropic","models":["claude-sonnet-4-5","unknown","extended"],"catalog_specs":{"extended":{"context_window":272000,"max_context_window":872000,"max_output_tokens":32000}},"endpoints":{"anthropic":endpoint}},
        {"id":"relay","models":["large","small"],"contexts":{"*":20000,"small":4000},"outputs":{"*":5000,"small":6000},
         "catalog_specs":{"small":{"context_window":1024,"max_output_tokens":512}},"endpoints":{"anthropic":endpoint}}
    ],"groups":{"nested":["relay/large","relay/small"],"all":["anthropic/claude-sonnet-4-5","group/nested"],
                "fixed":["relay/large"],"tight":["relay/small","relay/large"]},
       "group_context":{"tight":"smallest","fixed":"3k"},
       "agent_windows":{"codex":{"group/all":35000,"relay/*":16000},"pi":{"*":1500,"large":9000}},
       "model_compact":{"relay/*":12000,"relay/small":6000,"group/all":25000},
       "agent_compact":{"codex":150000,"grok":"off","claude":"window"},"agent_compact_pct":{"codex":80}});
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_string(),
    )?;
    let svc = Service::start(root.path()).await?;
    let client = crabforge_test_support::Client::default();
    let key = config::token(root.path())?;
    let base = format!("http://{}/v1", svc.addr);
    for (prefix, context, maximum) in [
        ("", 272000, Some(872000)),
        ("/agent/claude", 272000, Some(872000)),
        ("/agent/grok", 872000, None),
        ("/agent/pi", 1500, None),
    ] {
        let raw = client
            .get(format!(
                "http://{}{prefix}/v1/models/anthropic/extended",
                svc.addr
            ))
            .bearer_auth(&key)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let row: Value = nextjson::from_slice(&raw).unwrap();
        assert_eq!(row["context_window"], json!(context), "{prefix}");
        assert_eq!(
            row.get("max_context_window").and_then(Value::as_u64),
            maximum,
            "{prefix}"
        );
        let list = client
            .get(format!("http://{}{prefix}/v1/models", svc.addr))
            .bearer_auth(&key)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let list: Value = nextjson::from_slice(&list).unwrap();
        assert!(list["data"].as_array().unwrap().contains(&row), "{prefix}");
    }
    for (id, window, reply) in [
        ("anthropic/claude-sonnet-4-5", 200000, 64000),
        ("relay/large", 20000, 5000),
        ("relay/small", 4000, 4000),
        ("group/all", 200000, 4000),
        ("group/nested", 20000, 4000),
        ("group/tight", 4000, 4000),
        ("group/fixed", 3000, 3000),
    ] {
        let raw = client
            .get(format!("{base}/models/{id}"))
            .bearer_auth(&key)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let row: Value = nextjson::from_slice(&raw).unwrap();
        assert_eq!(row["context_window"], json!(window), "{id}");
        assert_eq!(row["max_output_tokens"], json!(reply), "{id}");
    }
    let raw = client
        .get(format!("{base}/codex/models"))
        .bearer_auth(&key)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let catalog: Value = nextjson::from_slice(&raw).unwrap();
    let codex = |id: &str| {
        catalog["models"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["slug"].as_str() == Some(id))
            .unwrap()
    };
    for (id, window, compact) in [
        ("group/all", 35000, 20000),
        ("group/nested", 20000, 4800),
        ("relay/large", 16000, 9600),
        ("anthropic/claude-sonnet-4-5", 200000, 120000),
    ] {
        assert_eq!(codex(id)["context_window"], json!(window), "{id}");
        assert_eq!(
            codex(id)["auto_compact_token_limit"],
            json!(compact),
            "{id}"
        );
    }
    let pi = format!("http://{}/agent/pi/v1/models", svc.addr);
    let raw = client
        .get(&pi)
        .bearer_auth(&key)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let pi_list: Value = nextjson::from_slice(&raw).unwrap();
    for (id, window, reply) in [("relay/large", 9000, 5000), ("group/all", 1500, 1500)] {
        let raw = client
            .get(format!("{pi}/{id}"))
            .bearer_auth(&key)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let row: Value = nextjson::from_slice(&raw).unwrap();
        assert_eq!(row["context_window"], json!(window));
        assert_eq!(row["max_output_tokens"], json!(reply));
        assert!(pi_list["data"].as_array().unwrap().contains(&row));
    }
    for (id, explicit, expected) in [
        ("anthropic/claude-sonnet-4-5", None, 64000),
        ("anthropic/unknown", None, 16384),
        ("relay/small", None, 4000),
        ("relay/small", Some(7100), 7100),
        ("group/fixed", None, 5000),
    ] {
        let mut payload = json!({"model":id,"input":"city?"});
        if let Some(tokens) = explicit {
            payload
                .as_object_mut()
                .unwrap()
                .insert("max_output_tokens".into(), json!(tokens));
        }
        client
            .post(format!("{base}/responses"))
            .bearer_auth(&key)
            .body(payload.to_string())
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        assert_eq!(rx.recv().await, Some(expected), "{id}");
    }
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn four_protocols_preserve_function_calls_and_usage_across_the_gateway() -> Result<()> {
    let bind: SocketAddr = "127.0.0.1:0".parse()?;
    let listener = TcpListener::bind(bind).await?;
    let base = format!("http://{}", listener.local_addr()?);
    let task = tokio::spawn(async move {
        crabforge_test_support::server::serve(listener, Router::new().fallback(post(vendor))).await
    });
    let root = tempfile::tempdir()?;
    let formats = ["chat", "responses", "anthropic", "gemini"];
    let cfg = Config {
        listen: bind,
        providers: formats
            .iter()
            .map(|name| Provider {
                patience: -1,
                fallback: vec![],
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
                id: name.to_string(),
                catalog: String::new(),
                web_site: None,
                codex_subscription: false,
                antigravity_subscription: false,
                subscription_plugin: None,
                offline_gguf: None,
                key_env: String::new(),
                models: vec!["m".into()],
                refresh_every: String::new(),
                auto_include: vec![],
                remote_gateway: false,
                searches: false,
                native_fetch: false,
                model_directory: None,
                endpoints: nextjson::from_value::<Endpoints>(nextjson::json!({(*name): &base}))
                    .unwrap(),
            })
            .collect(),
        groups: BTreeMap::new(),
        ..Default::default()
    };
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_json()?,
    )?;
    let service = Service::start(root.path()).await?;
    let key = config::token(root.path())?;
    let client = crabforge_test_support::Client::default();
    for from in formats {
        for to in formats.into_iter().filter(|to| *to != from) {
            for stream in [false, true] {
                let (path, body) = request(from, &format!("{to}/m"), stream);
                let r = client
                    .post(format!("http://{}{path}", service.addr))
                    .bearer_auth(&key)
                    .body(body.to_string())
                    .send()
                    .await?;
                let status = r.status().as_u16();
                let body = r.text().await?;
                assert_eq!(status, 200, "{from} -> {to}: {body}");
                if stream {
                    assert!(body.contains("call_7") && body.contains("weather"));
                    assert!(body.contains(match from {
                        "chat" => "[DONE]",
                        "anthropic" => "event: message_stop",
                        "responses" => "event: response.completed",
                        _ => "\"finishReason\":\"STOP\"",
                    }));
                    continue;
                }
                let reply: Value = nextjson::from_str(&body).map_err(anyhow::Error::msg)?;
                let (name,input,count)=match from {
            "chat"=>(&reply["choices"][0]["message"]["tool_calls"][0]["function"]["name"],nextjson::from_str(reply["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"].as_str().unwrap()).map_err(anyhow::Error::msg)?,&reply["usage"]["completion_tokens"]),
            "anthropic"=>(&reply["content"][0]["name"],reply["content"][0]["input"].clone(),&reply["usage"]["output_tokens"]),
            "responses"=>(&reply["output"][0]["name"],nextjson::from_str(reply["output"][0]["arguments"].as_str().unwrap()).map_err(anyhow::Error::msg)?,&reply["usage"]["output_tokens"]),
            _=>{let f=&reply["candidates"][0]["content"]["parts"][0]["functionCall"];(&f["name"],f["args"].clone(),&reply["usageMetadata"]["candidatesTokenCount"])},
        };
                assert_eq!(name.as_str(), Some("weather"));
                assert_eq!(input, json!({"city":"上海"}));
                assert_eq!(count, &json!(6));
            }
        }
    }
    let (path, mut body) = request("chat", "gemini/m", false);
    body.as_object_mut()
        .unwrap()
        .insert("store".into(), true.into());
    let response = client
        .post(format!("http://{}{path}", service.addr))
        .bearer_auth(&key)
        .body(body.to_string())
        .send()
        .await?;
    assert_eq!(response.status().as_u16(), 400);
    assert!(response.text().await?.contains("store"));
    service.stop().await;
    task.abort();
    let _ = task.await;
    Ok(())
}

#[tokio::test]
async fn translated_media_preserves_inline_images_audio_and_tool_order() -> Result<()> {
    use std::sync::Mutex;

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aCHwAAAAASUVORK5CYII=";
    const WAV: &str = "UklGRiQAAABXQVZFZm10IBAAAAABAAEAQB8AAIA+AAACABAAZGF0YQAAAAA=";
    let uri = format!("data:image/png;base64,{PNG}");
    let formats = ["chat", "responses", "anthropic", "gemini"];
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}", listener.local_addr()?);
    let captures = Arc::new(Mutex::new(Vec::new()));
    let router = Router::new().fallback(post({
        let captures = captures.clone();
        move |request: Incoming| {
            let captures = captures.clone();
            async move {
                captures
                    .lock()
                    .unwrap()
                    .push(nextjson::from_slice::<Value>(&request.body).unwrap());
                vendor(request).await
            }
        }
    }));
    let server =
        tokio::spawn(async move { crabforge_test_support::server::serve(listener, router).await });
    let dir = tempfile::tempdir()?;
    let providers: Vec<_> = formats
        .iter()
        .map(|name| json!({"id":name,"models":["m"],"endpoints":{(*name):base}}))
        .collect();
    let cfg = json!({"listen":"127.0.0.1:0","providers":providers});
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let client = crabforge_test_support::Client::default();
    let key = config::token(dir.path())?;
    let send = |from: &str, to: &str, input: Value| {
        let (path, mut body) = request(from, &format!("{to}/m"), false);
        body.as_object_mut()
            .unwrap()
            .extend(input.as_object().unwrap().clone());
        client
            .post(format!("http://{}{path}", service.addr))
            .bearer_auth(&key)
            .body(body.to_string())
            .send()
    };

    let image = |format| match format {
        "chat" => (
            "/messages/0/content",
            json!({"type":"image_url","image_url":{"url":uri,"detail":"auto"}}),
            json!({"type":"text","text":"city?"}),
        ),
        "responses" => (
            "/input/0/content",
            json!({"type":"input_image","image_url":uri,"detail":"auto"}),
            json!({"type":"input_text","text":"city?"}),
        ),
        "anthropic" => (
            "/messages/0/content",
            json!({"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}}),
            json!({"type":"text","text":"city?"}),
        ),
        "gemini" => (
            "/contents/0/parts",
            json!({"inlineData":{"mimeType":"image/png","data":PNG}}),
            json!({"text":"city?"}),
        ),
        _ => unreachable!(),
    };
    for from in formats {
        let (_, image_part, prompt) = image(from);
        let parts = json!([image_part, prompt]);
        let input = match from {
            "chat" | "anthropic" => json!({"messages":[{"role":"user","content":parts}]}),
            "responses" => json!({"input":[{"role":"user","content":parts}]}),
            "gemini" => json!({"contents":[{"role":"user","parts":parts}]}),
            _ => unreachable!(),
        };
        for to in formats.into_iter().filter(|to| *to != from) {
            let res = send(from, to, input.clone()).await?;
            assert_eq!(
                res.status().as_u16(),
                200,
                "{from} -> {to}: {}",
                res.text().await?
            );
            let (pointer, image_part, prompt) = image(to);
            assert_eq!(
                captures.lock().unwrap().last().unwrap().pointer(pointer),
                Some(&json!([image_part, prompt]))
            );
        }
    }

    let chat_audio = json!({"type":"input_audio","input_audio":{"format":"wav","data":WAV}});
    let gemini_audio = json!({"inlineData":{"mimeType":"audio/wav","data":WAV}});
    let res = send("chat", "gemini", json!({"messages":[
        {"role":"user","content":[{"type":"text","text":"city?"},chat_audio]},
        {"role":"assistant","content":null,"tool_calls":[{"id":"call_1","type":"function","function":{"name":"record","arguments":"{}"}}]},
        {"role":"tool","tool_call_id":"call_1","content":[{"type":"text","text":"recorded"},chat_audio]}
    ]})).await?;
    assert_eq!(res.status().as_u16(), 200, "{}", res.text().await?);
    {
        let bodies = captures.lock().unwrap();
        let sent = bodies.last().unwrap();
        assert_eq!(sent.pointer("/contents/0/parts/1"), Some(&gemini_audio));
        assert_eq!(
            sent.pointer("/contents/2/parts"),
            Some(&json!([
                {"functionResponse":{"id":"call_1","name":"record","response":{"output":"recorded"}}},
                gemini_audio
            ]))
        );
    }
    let res = send(
        "gemini",
        "chat",
        json!({"contents":[{"role":"user","parts":[
            {"text":"city?"},{"inline_data":{"mime_type":"audio/wav","data":WAV}}
        ]}]}),
    )
    .await?;
    assert_eq!(res.status().as_u16(), 200, "{}", res.text().await?);
    assert_eq!(
        captures
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .pointer("/messages/0/content/1"),
        Some(&chat_audio)
    );

    let remote = "https://example.invalid/city.png";
    let res = send(
        "responses",
        "anthropic",
        json!({"input":[{"role":"user","content":[
            {"type":"input_text","text":"city?"},{"type":"input_image","image_url":remote}
        ]}]}),
    )
    .await?;
    assert_eq!(res.status().as_u16(), 200, "{}", res.text().await?);
    assert_eq!(
        captures
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .pointer("/messages/0/content/1/source"),
        Some(&json!({"type":"url","url":remote}))
    );
    for (from, to, input, error) in [
        (
            "chat",
            "gemini",
            json!({"messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":remote}}]}]}),
            "requires base64 image data",
        ),
        (
            "responses",
            "chat",
            json!({"input":[{"role":"user","content":[{"type":"input_image","file_id":"file_123"}]}]}),
            "require a native endpoint",
        ),
        (
            "chat",
            "anthropic",
            json!({"messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":uri,"detail":"high"}}]}]}),
            "cannot preserve explicit image detail",
        ),
        (
            "chat",
            "responses",
            json!({"messages":[{"role":"user","content":[chat_audio]}]}),
            "cannot represent input audio",
        ),
    ] {
        let res = send(from, to, input).await?;
        assert_eq!(res.status().as_u16(), 400);
        let body = res.text().await?;
        assert!(body.contains(error), "{body}");
    }
    assert_eq!(captures.lock().unwrap().len(), 15);
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn relay_uses_a_reachable_native_endpoint_for_the_actual_request() -> Result<()> {
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}", upstream.local_addr()?);
    // The configured Chat URL would return a 404. Only Responses is native and reachable.
    let router = Router::new().route("/responses", post(vendor));
    let task =
        tokio::spawn(async move { crabforge_test_support::server::serve(upstream, router).await });
    let dir = tempfile::tempdir()?;
    let config = json!({"listen":"127.0.0.1:0", "providers":[{
        "id":"relay", "models":["m"], "endpoints":{"responses":base, "chat":base},
        "model_protocols":{"m":{"native_endpoints":["/v1/messages","/v1/responses"],"preferred_endpoint":"/v1/messages"}}
    }]});
    config::save(
        dir.path(),
        &config::snapshot(dir.path())?,
        &config.to_string(),
    )?;
    let service = Service::start(dir.path()).await?;
    let (path, body) = request("chat", "relay/m", false);
    let r = crabforge_test_support::Client::default()
        .post(format!("http://{}{path}", service.addr))
        .bearer_auth(config::token(dir.path())?)
        .body(body.to_string())
        .send()
        .await?
        .error_for_status()?;
    let reply: Value = nextjson::from_slice(&r.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(
        reply["choices"][0]["message"]["tool_calls"][0]["id"],
        json!("call_7")
    );
    service.stop().await;
    task.abort();
    Ok(())
}

async fn streaming_vendor(release: Arc<Notify>, Incoming { uri, body, .. }: Incoming) -> Response {
    let req: Value = nextjson::from_slice(&body).unwrap();
    let call = json!({"type":"function_call","call_id":"call_7","name":"weather","arguments":"{\"city\":\"上海\"}"});
    let (first, end) = match uri.path() {
        "/chat/completions" => (
            json!({"choices":[{"index":0,"delta":{"content":"先到"}}]}),
            vec![
                json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_7","function":{"name":"weather","arguments":"{\"city\":"}}]}}]}),
                json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"上海\"}"}}]},"finish_reason":"tool_calls"}]}),
                json!({"choices":[],"usage":{"prompt_tokens":13,"completion_tokens":6}}),
            ],
        ),
        "/v1/messages" => (
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"先到"}}),
            vec![
                json!({"type":"content_block_stop","index":0}),
                json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"call_7","name":"weather","input":{}}}),
                json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"city\":\"上海\"}"}}),
                json!({"type":"content_block_stop","index":1}),
                json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"input_tokens":13,"output_tokens":6}}),
                json!({"type":"message_stop"}),
            ],
        ),
        "/responses" => (
            json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":"先到"}),
            vec![
                json!({"type":"response.output_item.done","output_index":1,"item":call}),
                json!({"type":"response.completed","response":{"status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"先到"}]},call],"usage":{"input_tokens":13,"output_tokens":6}}}),
            ],
        ),
        "/relay/models/m:streamGenerateContent" => {
            assert_eq!(uri.query(), Some("alt=sse"));
            (
                json!({"candidates":[{"content":{"parts":[{"text":"先到"}]}}]}),
                vec![
                    json!({"candidates":[{"content":{"parts":[{"functionCall":{"id":"call_7","name":"weather","args":{"city":"上海"}}}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":13,"candidatesTokenCount":6}}),
                ],
            )
        }
        path => panic!("unexpected streaming upstream {path}"),
    };
    if !uri.path().contains("streamGenerateContent") {
        assert_eq!(req["stream"], json!(true));
    }
    let chat = uri.path() == "/chat/completions";
    let thoughts = match uri.path() {
        "/chat/completions" => {
            vec![json!({"choices":[{"delta":{"reasoning_content":"private scratchpad"}}]})]
        }
        "/v1/messages" => vec![
            json!({"type":"content_block_start","index":3,"content_block":{"type":"thinking","thinking":""}}),
            json!({"type":"content_block_delta","index":3,"delta":{"type":"thinking_delta","thinking":"private scratchpad"}}),
            json!({"type":"content_block_delta","index":3,"delta":{"type":"signature_delta","signature":"private signature"}}),
            json!({"type":"content_block_stop","index":3}),
        ],
        "/responses" => vec![
            json!({"type":"response.reasoning_summary_text.delta","output_index":3,"delta":"private scratchpad"}),
        ],
        _ => vec![
            json!({"candidates":[{"content":{"parts":[{"thought":true,"text":"private scratchpad"}]}}]}),
        ],
    };
    let body = async_stream::stream! {
        for value in thoughts { yield Ok(format!("data: {value}\r\n\r\n").into_bytes()); }
        let first = format!(": heartbeat\r\ndata: {first}\r\n\r\n").into_bytes();
        // Separate the first Chinese code point across transport chunks.
        let at = first.iter().position(|&c| c >= 128).unwrap() + 1;
        yield Ok::<_,Infallible>(first[..at].to_vec());
        yield Ok(first[at..].to_vec());
        release.notified().await;
        for value in end { yield Ok(format!("data: {value}\n\n").into_bytes()); }
        if chat { yield Ok(b"data: [DONE]\n\n".to_vec()); }
    };
    (
        [("content-type", "text/event-stream; charset=utf-8")],
        Body::from_stream(body),
    )
        .into_response()
}

#[tokio::test]
async fn translated_text_precedes_upstream_completion_in_all_twelve_directions() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}", listener.local_addr()?);
    let release = Arc::new(Notify::new());
    let signal = release.clone();
    let app = Router::new().fallback(post(move |request| {
        streaming_vendor(signal.clone(), request)
    }));
    let server =
        tokio::spawn(async move { crabforge_test_support::server::serve(listener, app).await });
    let dir = tempfile::tempdir()?;
    let formats = ["chat", "responses", "anthropic", "gemini"];
    let providers: Vec<_> = formats
        .iter()
        .map(|f| {
            // The relay's pasted SDK URL supplies its own path prefix.
            let url = if *f == "gemini" {
                format!("{base}/relay/models/m:generateContent")
            } else {
                base.clone()
            };
            json!({"id":f,"models":["m"],"endpoints":{*f:url}})
        })
        .collect();
    let cfg = json!({"listen":"127.0.0.1:0","providers":providers});
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let key = config::token(dir.path())?;
    let http = crabforge_test_support::Client::with_timeout(Duration::from_secs(6));
    for from in formats {
        for to in formats.into_iter().filter(|f| *f != from) {
            let (path, req) = request(from, &format!("{to}/m"), true);
            let mut resp = http
                .post(format!("http://{}{path}", service.addr))
                .bearer_auth(&key)
                .body(req.to_string())
                .send()
                .await?
                .error_for_status()?;
            let mut received = vec![];
            while !received
                .windows("先到".len())
                .any(|s| s == "先到".as_bytes())
            {
                received.extend_from_slice(&resp.chunk().await?.expect("missing first text delta"));
            }
            release.notify_one();
            received.extend_from_slice(&resp.bytes().await?);
            let wire = String::from_utf8(received)?;
            assert!(!wire.contains("private"), "{from} <- {to}: {wire}");
            for expected in ["call_7", "weather", "上海"] {
                assert!(wire.contains(expected), "{from} <- {to}: {wire}");
            }
            let frames: Vec<Value> = wire
                .lines()
                .filter_map(|s| s.strip_prefix("data: "))
                .filter(|s| *s != "[DONE]")
                .map(nextjson::from_str)
                .collect::<Result<_, _>>()
                .map_err(anyhow::Error::msg)?;
            let usage = match from {
                "chat" => &frames.last().unwrap()["usage"]["completion_tokens"],
                "anthropic" => &frames[frames.len() - 2]["usage"]["output_tokens"],
                "responses" => &frames.last().unwrap()["response"]["usage"]["output_tokens"],
                _ => &frames.last().unwrap()["usageMetadata"]["candidatesTokenCount"],
            };
            assert_eq!(usage, &json!(6), "{from} <- {to}");
        }
    }
    service.stop().await;
    server.abort();
    let _ = server.await;
    Ok(())
}

#[tokio::test]
async fn agy_builtin_gemini_routes_preserve_grants_and_live_model_choices() -> Result<()> {
    use crabforge_core::client_setup::{self, Client};
    use crabforge_core::gateway::keys::manage;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/v1beta", listener.local_addr()?);
    let (tx, mut calls) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().fallback(post(move |req: Incoming| {
        let sent: Value = nextjson::from_slice(&req.body).unwrap();
        tx.send((req.uri.path().to_owned(), sent)).unwrap();
        async move {
            Json(json!({"candidates":[{"content":{"role":"model","parts":[{"text":"ok"}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":10,"candidatesTokenCount":2,"totalTokenCount":12}}))
        }
    }));
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let initial = json!({"listen":"127.0.0.1:0","no_auto_groups":true,"mcp_router":true,"usage_history":true,"providers":[
        {"id":"a","models":["gemini-flash","gemini-alias","gemini-plain","missing/worker"],"endpoints":{"gemini":endpoint}},
        {"id":"b","models":["worker"],"endpoints":{"gemini":endpoint},"catalog_specs":{"worker":{"prices":{"input":2,"output":5}}}},
        {"id":"models","models":["gemini-custom"],"endpoints":{"gemini":endpoint}},
        {"id":"judge","models":["score"],"endpoints":{"decisions":endpoint}},
        {"id":"off","models":["paused"],"endpoints":{"gemini":endpoint}}
    ],"groups":{"team":["b/worker"],"offline":["b/worker"]},"disabled_groups":["offline"],"disabled_providers":["off"],"agy_subagent":"group/team"});
    let mut cfg = Config::parse(&initial.to_string())?;
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    let key = |name: &str, id: &str| manage(root, "add", "", name, vec![id.into()], vec![]);
    let direct = key("Direct", "b/worker")?;
    let group = key("Group", "group/team")?;
    let original = key("Original", "a/gemini-flash")?;
    let aliased = key("Named", "a/gemini-alias")?;
    manage(
        root,
        "aliases",
        aliased["id"].as_str().unwrap(),
        r#"{"gemini-flash":"a/gemini-alias"}"#,
        vec![],
        vec![],
    )?;
    let owner = config::token(root)?;
    let service = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    for header in ["x-crabforge-account", "x-magpie-account"] {
        let pinned = client
            .post(format!(
                "http://{}/agent/agy/v1beta/models/gemini-missing:generateContent",
                service.addr
            ))
            .bearer_auth(&owner)
            .header(header, "b/unknown")
            .body(r#"{"contents":[]}"#)
            .send()
            .await?;
        assert_eq!(pinned.status().as_u16(), 404);
        assert!(calls.try_recv().is_err());
    }
    let mut check = async |agent: &str, model: &str, key: &str, expected: &str| -> Result<()> {
        let body = json!({"contents":[{"role":"user","parts":[{"text":"hello"}]}],"generationConfig":{"thinkingConfig":{"thinkingLevel":"HIGH"}}});
        let reply = client
            .post(format!(
                "http://{}/agent/{agent}/v1beta/models/{model}:generateContent",
                service.addr
            ))
            .bearer_auth(key)
            .body(body.to_string())
            .send()
            .await?;
        let status = reply.status().as_u16();
        let response = reply.text().await?;
        if expected.is_empty() {
            assert!(matches!(status, 403 | 404), "{status} {response}");
            assert!(calls.try_recv().is_err());
        } else {
            assert_eq!(status, 200, "{agent} {model} {response}");
            let (path, sent) = calls.try_recv()?;
            assert_eq!(path, format!("/v1beta/models/{expected}:generateContent"));
            assert_eq!(
                sent.pointer("/generationConfig/thinkingConfig/thinkingLevel"),
                Some(&json!("HIGH"))
            );
        }
        Ok(())
    };
    let original = original["key"].as_str().unwrap();
    let group = group["key"].as_str().unwrap();
    let direct = direct["key"].as_str().unwrap();
    check("agy", "gemini-flash", &owner, "worker").await?;
    let attempt = &service.attempts().1[0];
    assert_eq!(attempt.agent.as_deref(), Some("Antigravity CLI"));
    assert_eq!(attempt.provider, "b");
    assert_eq!(attempt.upstream_model, "worker");
    assert_eq!(attempt.tokens.unwrap().estimated_usd, Some(30e-6));
    check("agy", "GEMINI-unknown", group, "worker").await?;
    check("agy", "models/gemini-flash", group, "worker").await?;
    check("agy", "models/gemini-custom", &owner, "gemini-custom").await?;
    check("agy", "a/gemini-plain", &owner, "gemini-plain").await?;
    check("gemini", "gemini-flash", &owner, "gemini-flash").await?;
    check("agy", "gemini-flash", original, "gemini-flash").await?;
    check("agy", "gemini-flash", direct, "").await?;
    check("agy", "gemini-unknown", original, "").await?;
    check(
        "agy",
        "gemini-flash",
        aliased["key"].as_str().unwrap(),
        "gemini-alias",
    )
    .await?;
    let apply = |cfg: &Config| -> Result<()> {
        config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
        service.reload_model_catalog()
    };
    for target in [
        "",
        "group/offline",
        "off/paused",
        "missing/worker",
        "judge/score",
        "b/gone",
    ] {
        cfg.agy_subagent = target.into();
        apply(&cfg)?;
        check("agy", "gemini-flash", &owner, "gemini-flash").await?;
    }
    cfg.listen = service.addr;
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    let profile = client_setup::install(root, Client::Agy, Some("a/gemini-flash"), None)?;
    let before = std::fs::read(&profile)?;
    let select = |key: &str, value: &str| {
        client.post(format!("http://{}/mcp/crabforge/settings",service.addr))
            .bearer_auth(key)
            .body(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"set_agent_model","arguments":{"agent":"agy","field":"subagent","value":value}}}).to_string())
            .send()
    };
    assert_eq!(select(direct, "b/worker").await?.status().as_u16(), 403);
    assert_eq!(config::load(root)?.agy_subagent, "b/gone");
    for (value, expected) in [
        ("b/worker", "worker"),
        ("", "gemini-flash"),
        ("b/worker", "worker"),
    ] {
        let response = select(&owner, value)
            .await?
            .error_for_status()?
            .text()
            .await?;
        let reply: Value = nextjson::from_str(&response).unwrap();
        let selection: Value =
            nextjson::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(selection["restart"], json!(false));
        assert_eq!(config::load(root)?.agy_subagent, value);
        check("agy", "gemini-flash", &owner, expected).await?;
    }
    assert_eq!(std::fs::read(&profile)?, before);
    cfg = config::load(root)?;
    check("agy", "gemini-flash", direct, "worker").await?;
    check("agy", "gemini-flash", group, "").await?;
    let renamed = cfg.renamed_model_id("b/worker", Some("assistant"))?;
    assert_eq!(renamed.agy_subagent, "b/assistant");
    apply(&renamed)?;
    check("agy", "gemini-flash", &owner, "worker").await?;
    let renamed = Config::parse(&initial.to_string())?.renamed_group("team", "workers")?;
    assert_eq!(renamed.agy_subagent, "group/workers");
    cfg.agy_subagent = "gemini-flash".into();
    assert!(cfg.validate().is_err());
    service.stop().await;
    upstream.abort();
    let history = crabforge_core::usage::history::report(root, 1, "model")?;
    let worker = &history.groups["b/worker"];
    assert_eq!(worker.requests, 6);
    assert_eq!(worker.priced, worker.requests);
    assert!((worker.tokens.estimated_usd.unwrap() - 180e-6).abs() < 1e-12);
    Ok(())
}

#[tokio::test]
async fn agy_translates_automatic_thinking_and_tool_schemas_without_exposing_thoughts() -> Result<()>
{
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}", listener.local_addr()?);
    let (tx, mut captured) = tokio::sync::mpsc::unbounded_channel();
    let router = Router::new().fallback(post(move |request: Incoming| {
        tx.send(nextjson::from_slice::<Value>(&request.body).unwrap()).unwrap();
        async move {
            Json(json!({"status":"completed","output":[{"type":"reasoning","summary":[{"type":"summary_text","text":"private"}]},{"type":"message","role":"assistant","content":[{"type":"output_text","text":"ready"}]}]}))
        }
    }));
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, router));
    let dir = tempfile::tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","agy_subagent":"local/deep","providers":[{"id":"local","models":["plain","deep"],"model_reasoning_levels":{"deep":["low","max"]},"endpoints":{"responses":endpoint}}]});
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let key = config::token(dir.path())?;
    let client = crabforge_test_support::Client::default();
    let schema = json!({"type":"object","additionalProperties":false,"required":["path"],"properties":{"path":{"type":"string","minLength":1}}});
    let tool = json!({"name":"read_file","parametersJsonSchema":schema});
    let send = |agent, model, thinking: Value, declaration: &Value| {
        let body = json!({"contents":[{"role":"user","parts":[{"text":"read"}]}],"generationConfig":{"thinkingConfig":thinking},"tools":[{"functionDeclarations":[declaration]}]});
        client
            .post(format!(
                "http://{}/agent/{agent}/v1beta/models/local/{model}:generateContent",
                service.addr
            ))
            .bearer_auth(&key)
            .body(body.to_string())
            .send()
    };
    let auto = json!({"includeThoughts":true,"thinkingBudget":-1});
    let maximum = json!({"includeThoughts":true,"thinkingLevel":"MAX"});
    for (agent, model, config, declaration) in [
        ("gemini", "deep", maximum.clone(), tool.clone()),
        ("agy", "plain", maximum.clone(), tool.clone()),
        (
            "agy",
            "deep",
            json!({"includeThoughts":"true","thinkingLevel":"MAX"}),
            tool.clone(),
        ),
        (
            "agy",
            "plain",
            auto.clone(),
            json!({"name":"read_file","parameters":{},"parametersJsonSchema":schema}),
        ),
        (
            "agy",
            "plain",
            auto.clone(),
            json!({"name":"read_file","parametersJsonSchema":[]}),
        ),
    ] {
        assert_eq!(
            send(agent, model, config, &declaration)
                .await?
                .status()
                .as_u16(),
            400
        );
    }
    assert!(captured.try_recv().is_err());
    for (model, config, expected) in [("plain", auto, None), ("deep", maximum, Some("max"))] {
        let reply = send("agy", model, config, &tool).await?;
        let status = reply.status().as_u16();
        let text = reply.text().await?;
        assert_eq!(status, 200, "{text}");
        assert!(text.contains("ready") && !text.contains("private"));
        let sent = captured.try_recv()?;
        assert_eq!(
            sent.pointer("/reasoning/effort").and_then(Value::as_str),
            expected
        );
        let [tool] = sent["tools"].as_array().unwrap().as_slice() else {
            panic!("expected one translated tool");
        };
        assert_eq!(tool["name"], json!("read_file"));
        assert_eq!(tool["type"], json!("function"));
        assert_eq!(tool["parameters"], schema);
        assert!(tool.get("parametersJsonSchema").is_none());
    }
    let replay = |agent: &str, model: &str, signature: Value, result: Value| {
        let body = json!({"contents":[
            {"role":"user","parts":[{"text":"read"}]},
            {"role":"model","parts":[{"text":"checking","thoughtSignature":"sdk-only"},{"functionCall":{"id":"call_1","name":"read_file","args":{"path":"note"}},"thoughtSignature":signature}]},
            {"role":"model","parts":result}
        ],"generationConfig":{"thinkingConfig":{"thinkingLevel":"HIGH"}},"tools":[{"functionDeclarations":[tool]}]});
        client
            .post(format!(
                "http://{}/agent/{agent}/v1beta/models/{model}:generateContent",
                service.addr
            ))
            .bearer_auth(&key)
            .body(body.to_string())
            .send()
    };
    let output = json!({"functionResponse":{"id":"call_1","name":"read_file","response":{"output":"file contents"}}});
    for (agent, signature, parts) in [
        ("gemini", json!("sdk-only"), json!([output])),
        ("agy", json!(true), json!([output])),
        ("agy", json!("sdk-only"), json!([output, {"text":"mixed"}])),
    ] {
        assert_eq!(
            replay(agent, "local/deep", signature, parts)
                .await?
                .status()
                .as_u16(),
            400
        );
    }
    assert!(captured.try_recv().is_err());
    let reply = replay("agy", "gemini-worker", json!("sdk-only"), json!([output])).await?;
    assert_eq!(reply.status().as_u16(), 200, "{}", reply.text().await?);
    let sent = captured.try_recv()?;
    assert_eq!(sent["model"], json!("deep"));
    assert_eq!(sent["reasoning"]["effort"], json!("max"));
    let [.., call, result] = sent["input"].as_array().unwrap().as_slice() else {
        panic!("missing replay")
    };
    assert_eq!(call["type"], json!("function_call"));
    assert_eq!(result["type"], json!("function_call_output"));
    assert_eq!(call["call_id"], json!("call_1"));
    assert_eq!(result["call_id"], call["call_id"]);
    assert!(result.to_string().contains("file contents"));
    assert!(!sent.to_string().contains("sdk-only"));
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn translated_reasoning_uses_the_target_wire_format_and_preserves_disabled_thinking()
-> Result<()> {
    use std::sync::Mutex;

    let captures = Arc::new(Mutex::new(Vec::new()));
    let seen = captures.clone();
    let router = Router::new().fallback(post(move |req: Incoming| {
        let seen = seen.clone();
        async move {
            let body: Value = nextjson::from_slice(&req.body).unwrap();
            seen.lock().unwrap().push(body);
            let answer = match req.uri.path() {
                "/chat/completions" => json!({"choices":[{"message":{"role":"assistant","content":"ready"},"finish_reason":"stop"}]}),
                "/responses" => json!({"status":"completed","output":[{"type":"reasoning","summary":[]},{"type":"message","role":"assistant","content":[{"type":"output_text","text":"ready"}]}]}),
                "/v1/messages" => json!({"content":[{"type":"thinking","thinking":"private","signature":"private"},{"type":"text","text":"ready"}],"stop_reason":"end_turn"}),
                "/v1beta/models/gemini-2.5-flash:generateContent" => json!({"candidates":[{"content":{"role":"model","parts":[{"thought":true,"text":"private"},{"text":"ready"}]},"finishReason":"STOP"}]}),
                other => panic!("unexpected upstream path {other}"),
            };
            Json(answer)
        }
    }));
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}", listener.local_addr()?);
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, router));
    let dir = tempfile::tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"chat","models":["m"],"endpoints":{"chat":&base},"model_reasoning_levels":{"m":["none","low","high"]}},
        {"id":"response","models":["m"],"endpoints":{"responses":&base},"model_reasoning_levels":{"m":["low","medium","high"]}},
        {"id":"anthropic","models":["local"],"model_ids":{"local":"claude-sonnet-4-6"},"endpoints":{"anthropic":&base},"model_reasoning_levels":{"local":["low","medium","high"]}},
        {"id":"google","models":["local"],"model_ids":{"local":"gemini-2.5-flash"},"endpoints":{"gemini":&base}},
    ],"groups":{"gemini":["google/local"]},"group_rules":{"gemini":[{
        "use":"google/local","useEffort":"xhigh","where":[{"field":"message","op":"starts","value":"city"}]
    }]}});
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let key = config::token(dir.path())?;
    let client = crabforge_test_support::Client::default();
    let send = |from: &str, model: &str, options: Value| {
        let (path, mut body) = request(from, model, false);
        body.as_object_mut()
            .unwrap()
            .extend(options.as_object().unwrap().clone());
        client
            .post(format!("http://{}{path}", service.addr))
            .bearer_auth(&key)
            .body(body.to_string())
            .send()
    };
    for (from, model, options, pointer, expected) in [
        (
            "chat",
            "group/gemini",
            json!({"reasoning_effort":"low"}),
            "/generationConfig/thinkingConfig/thinkingBudget",
            json!(24576),
        ),
        (
            "chat",
            "group/gemini",
            json!({"reasoning_effort":"none"}),
            "/generationConfig/thinkingConfig/thinkingBudget",
            json!(0),
        ),
        (
            "responses",
            "anthropic/local",
            json!({"reasoning":{"effort":"medium"}}),
            "/output_config/effort",
            json!("medium"),
        ),
        (
            "anthropic",
            "response/m",
            json!({"thinking":{"type":"enabled","budget_tokens":9000},"max_tokens":10000}),
            "/reasoning/effort",
            json!("medium"),
        ),
        (
            "gemini",
            "chat/m",
            json!({"generationConfig":{"thinkingConfig":{"thinkingLevel":"MEDIUM","includeThoughts":false}}}),
            "/reasoning_effort",
            json!("high"),
        ),
        (
            "gemini",
            "chat/m",
            json!({"generationConfig":{"thinkingConfig":{"thinkingBudget":0}}}),
            "/reasoning_effort",
            json!("none"),
        ),
    ] {
        let reply = send(from, model, options).await?;
        let status = reply.status().as_u16();
        let body = reply.text().await?;
        assert_eq!(status, 200, "{from} -> {model}: {body}");
        assert!(
            body.contains("ready") && !body.contains("private"),
            "{body}"
        );
        assert_eq!(
            captures.lock().unwrap().last().unwrap().pointer(pointer),
            Some(&expected)
        );
    }
    let reject = send(
        "responses",
        "chat/m",
        json!({"reasoning":{"effort":"high","summary":"detailed"}}),
    )
    .await?;
    assert_eq!(reject.status().as_u16(), 400);
    assert!(reject.text().await?.contains("reasoning summaries"));
    assert_eq!(captures.lock().unwrap().len(), 6);
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn translated_search_rejects_unknown_hosts_and_recovers_before_visible_output() -> Result<()>
{
    const SCOPED: &str = r#"{ "model":"group/search", "messages":[{"role":"user","content":"query"}], "web_search_options":{"search_context_size":"low"}, "tools":[{"type":"function","function":{"name":"lookup","parameters":{"maximum":1.20e+4}}}] }"#;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (tx, mut received) = tokio::sync::mpsc::unbounded_channel();
    let upstream = Router::new().fallback(post(move |Incoming {uri, body, ..}| {
        let path = uri.path().to_owned();
        tx.send((path.clone(),body)).unwrap();
        async move {
            if path=="/backup/chat/completions" {
                return Json(json!({"choices":[{"message":{"role":"assistant","content":"backup"},"finish_reason":"stop"}]})).into_response();
            }
            let chunks = async_stream::stream! {
                yield Ok::<_,Infallible>("data: {\"type\":\"response.created\"}\n\ndata: {\"type\":\"response.web_search_call.searching\",\"output_index\":0}\n\n");
                if path=="/stall/responses" {std::future::pending::<()>().await;}
                yield Ok("data: {\"type\":\"response.output_item.done\",\"output_index\":0,\"item\":{\"type\":\"web_search_call\",\"status\":\"failed\",\"action\":{\"query\":\"private\"}}}\n\n");
            };
            ([("content-type","text/event-stream")],Body::from_stream(chunks)).into_response()
        }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, upstream));
    let dir = tempfile::tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"relay","models":["gpt-4.1"],"endpoints":{"responses":format!("http://{addr}/relay")}},
        {"id":"stall","models":["m"],"endpoints":{"responses":format!("http://{addr}/stall")}},
        {"id":"good","models":["backup"],"endpoints":{"chat":format!("http://{addr}/backup")}}],
        "groups":{"search":["relay/gpt-4.1","good/backup"],"timeout":["stall/m","good/backup"]},"group_first_content":{"timeout":1}});
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let svc = Service::start(dir.path()).await?;
    let client = crabforge_test_support::Client::with_timeout(Duration::from_secs(6));
    let key = config::token(dir.path())?;
    let ask = |body: String| {
        client
            .post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(&key)
            .body(body)
            .send()
    };
    assert_eq!(
        ask(SCOPED.replace("group/search", "relay/gpt-4.1"))
            .await?
            .status()
            .as_u16(),
        400
    );
    ask(SCOPED.into())
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let (path, body) = received.try_recv()?;
    assert_eq!(path, "/backup/chat/completions");
    assert_eq!(body, SCOPED.replace("group/search", "backup"));
    for (model, first) in [
        ("group/search", "/relay/responses"),
        ("group/timeout", "/stall/responses"),
    ] {
        let (_, request) = request("chat", model, true);
        let answer = ask(request.to_string())
            .await?
            .error_for_status()?
            .text()
            .await?;
        assert!(
            answer.contains("backup") && !answer.contains("private"),
            "{answer}"
        );
        assert_eq!(received.try_recv()?.0, first);
        assert_eq!(received.try_recv()?.0, "/backup/chat/completions");
    }
    assert!(received.try_recv().is_err());
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn translated_streams_recover_before_output_and_release_slots_after_disconnect() -> Result<()>
{
    use crabforge_test_support::server::StatusCode;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let release = Arc::new(Notify::new());
    let attempts = Arc::new(AtomicUsize::new(0));
    let header = [("content-type", "text/event-stream")];
    let good_attempts = attempts.clone();
    let upstream = Router::new()
        .route("/early/chat/completions", post(move |_| async move {
            (header, "data: {\"error\":{\"message\":\"invalid\"}}\n\n")
        }))
        .route("/partial/chat/completions", post({
            let release = release.clone();
            move |_| {
                let release = release.clone();
                async move {
                    let body = async_stream::stream! {
                        yield Ok::<_, Infallible>("data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n");
                        release.notified().await;
                        yield Ok("data: {\"choices\":");
                    };
                    (header, Body::from_stream(body))
                }
            }
        }))
        .route("/good/chat/completions", post(move |_| {
            good_attempts.fetch_add(1, Ordering::SeqCst);
            async move {(header, "data: {\"choices\":[{\"delta\":{\"content\":\"restored\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n")}
        }));
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server =
        tokio::spawn(
            async move { crabforge_test_support::server::serve(listener, upstream).await },
        );
    let dir = tempfile::tempdir()?;
    let providers: Vec<_> = ["early", "partial", "good"]
        .iter()
        .map(
            |id| json!({"id":id,"models":["m"],"endpoints":{"chat":format!("http://{addr}/{id}")}}),
        )
        .collect();
    let cfg = json!({"listen":"127.0.0.1:0","providers":providers,"groups":{"recover":["early/m","good/m"],"cut":["partial/m","good/m"]}});
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let http = crabforge_test_support::Client::with_timeout(Duration::from_secs(10));
    let key = config::token(dir.path())?;
    let ask = |model| {
        let (path, body) = request("responses", model, true);
        http.post(format!("http://{}{path}", service.addr))
            .bearer_auth(&key)
            .body(body.to_string())
            .send()
    };
    let recovered = ask("group/recover")
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(
        recovered.contains("restored")
            && recovered.contains("event: response.incomplete")
            && recovered.contains("max_output_tokens")
    );
    let mut partial = ask("group/cut").await?.error_for_status()?;
    let mut received = Vec::new();
    while !received.windows(7).any(|s| s == b"partial") {
        received.extend_from_slice(&partial.chunk().await?.expect("expected a text delta"));
    }
    release.notify_one();
    assert!(
        partial.bytes().await.is_err(),
        "truncated SSE must abort the downstream body"
    );
    assert_eq!(attempts.load(Ordering::SeqCst), 1);

    let mut held = Vec::new();
    for _ in 0..16 {
        held.push(ask("partial/m").await?.error_for_status()?);
    }
    assert_eq!(ask("good/m").await?.status(), StatusCode::TOO_MANY_REQUESTS);
    drop(held);
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let response = ask("good/m").await?;
            if response.status() != StatusCode::TOO_MANY_REQUESTS {
                let text = response.error_for_status()?.text().await?;
                assert!(text.contains("restored"));
                return Ok::<_, anyhow::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await??;
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn incomplete_responses_and_cut_chat_streams_keep_their_wire_diagnostics() -> Result<()> {
    const COMPLETE: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n";
    const CUT: &str = "data: {\"id\":\"chat";
    let upstream = Router::new()
        .route(
            "/reason/responses",
            post(|input: Incoming| async move {
                let request: Value = nextjson::from_slice(&input.body).unwrap();
                let response = json!({"status":"incomplete","incomplete_details":{"reason":"upstream_truncated"},"output":[]});
                if request.get("stream").and_then(Value::as_bool) == Some(true) {
                    let frame = json!({"type":"response.incomplete","response":response});
                    ([("content-type", "text/event-stream")], format!("data: {frame}\n\n"))
                        .into_response()
                } else {
                    Json(response).into_response()
                }
            }),
        )
        .route(
            "/cut/chat/completions",
            post(|_: Incoming| async move {
                let body = async_stream::stream! {
                    yield Ok::<_, Infallible>(COMPLETE);
                    yield Ok(CUT);
                    tokio::time::sleep(Duration::from_secs(16)).await;
                };
                ([("content-type", "text/event-stream")], Body::from_stream(body))
            }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, upstream));
    let dir = tempfile::tempdir()?;
    let cfg = json!({"listen":"127.0.0.1:0","redact_requests":true,"providers":[
        {"id":"reason","models":["m"],"endpoints":{"responses":format!("http://{addr}/reason")}},
        {"id":"cut","models":["m"],"endpoints":{"chat":format!("http://{addr}/cut")}}
    ]});
    config::save(dir.path(), &config::snapshot(dir.path())?, &cfg.to_string())?;
    let service = Service::start(dir.path()).await?;
    let key = config::token(dir.path())?;
    let http = crabforge_test_support::Client::with_timeout(Duration::from_secs(25));
    let ask = |model, stream| {
        let (path, body) = request("chat", model, stream);
        http.post(format!("http://{}{path}", service.addr))
            .bearer_auth(&key)
            .header("x-crabforge-keepalive", "true")
            .body(body.to_string())
            .send()
    };
    for stream in [false, true] {
        let response = ask("reason/m", stream).await?;
        assert_eq!(response.status().as_u16(), 502);
        let body = response.text().await?;
        assert!(body.contains("upstream_truncated"), "{body}");
    }
    let body = ask("cut/m", true).await?.error_for_status()?.text().await?;
    assert_eq!(body, format!("{COMPLETE}{CUT}"));
    service.stop().await;
    upstream.abort();
    Ok(())
}
