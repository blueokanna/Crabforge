use super::*;
use crate::config;

fn settings() -> Value {
    json!({"web_search":"work/lookup","search_all":true,
        "providers":[{"id":"work","models":["daily","lookup"],"max_concurrency":1,
            "endpoints":{"chat":"https://relay.example.org/v1","responses":"https://relay.example.org/v1"},
            "model_apis":{"daily":"chat","lookup":"responses"}}],
        "groups":{"research":["work/daily"]}})
}

fn lookup(body: &Value) -> Value {
    assert_eq!(body["model"], json!("lookup"));
    assert_eq!(body["tools"][0]["type"], json!("web_search"));
    assert!(
        body["input"]
            .as_str()
            .unwrap()
            .starts_with("public question")
    );
    assert!(!body.to_string().contains("private prompt"));
    assert!(!body.to_string().contains("private-signature"));
    json!({"status":"completed","output":[{"type":"web_search_call","status":"completed","action":{"sources":[{"url":LINK},{"url":"https://badexample.org/blocked"}]}},
        {"type":"message","role":"assistant","content":[{"type":"output_text","text":"unfiltered summary"}]}],
        "usage":{"input_tokens":4,"output_tokens":2}})
}

fn model_reply(body: &Value, second: bool, stream: bool) -> Response {
    assert_eq!(body["model"], json!("daily"));
    assert!(body.get("web_search_options").is_none());
    let name = body
        .pointer("/tools/0/function/name")
        .and_then(Value::as_str)
        .unwrap();
    assert_eq!(name, "crabforge_web_search");
    let (delta, stop) = if second {
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.last().unwrap()["role"], json!("tool"));
        assert_eq!(messages.last().unwrap()["tool_call_id"], json!("call1"));
        assert_eq!(
            messages[messages.len() - 2]["reasoning_content"],
            json!("private-signature")
        );
        let content = messages.last().unwrap()["content"].as_str().unwrap();
        assert!(content.contains(LINK), "{content}");
        assert!(
            !content.contains("unfiltered") && !content.contains("blocked"),
            "{content}"
        );
        assert!(body.get("tool_choice").is_none());
        (
            json!({"role":"assistant","content":"Answer from sources"}),
            "stop",
        )
    } else {
        assert_eq!(
            body.pointer("/tool_choice/function/name"),
            Some(&json!(name))
        );
        let args = json!({"query":"public question"}).to_string();
        (
            json!({"role":"assistant","content":"Checking","reasoning_content":"private-signature","tool_calls":[{"index":0,"type":"function","id":"call1","function":{"name":name,"arguments":args}}]}),
            "tool_calls",
        )
    };
    let usage = json!({"prompt_tokens":5,"completion_tokens":3,"total_tokens":8});
    let close = [("connection", "close")];
    if stream {
        let event =
            json!({"choices":[{"index":0,"delta":delta,"finish_reason":stop}],"usage":usage});
        (
            close,
            [("content-type", "text/event-stream")],
            format!("data: {event}\n\ndata: [DONE]\n\n"),
        )
            .into_response()
    } else {
        (
            close,
            Json(json!({"choices":[{"message":delta,"finish_reason":stop}],"usage":usage})),
        )
            .into_response()
    }
}

fn question(stream: bool) -> Value {
    json!({"model":"group/research","input":"private prompt","stream":stream,
        "include":["web_search_call.action.sources"],"tool_choice":{"type":"web_search"},
        "tools":[{"type":"web_search","filters":{"allowed_domains":["example.org"]}}]})
}

fn native_reply(wire: Format, stream: bool, final_turn: bool, request: &Value) -> Response {
    let name = "crabforge_web_search";
    let args = json!({"query":"public question"});
    let signature = "private-signature";
    let answer = "Final answer";
    let raw = request.to_string();
    assert!(raw.contains(name), "{raw}");
    assert_eq!(raw.contains(LINK), final_turn, "{raw}");
    assert_eq!(
        raw.matches(signature).count(),
        usize::from(final_turn),
        "{raw}"
    );
    let (whole, frames) = match wire {
        Format::Chat => {
            let (message, end) = if final_turn {
                (json!({"role":"assistant","content":answer}), "stop")
            } else {
                (
                    json!({"role":"assistant","reasoning_content":signature,"tool_calls":[{"type":"function","id":"s","index":0,"function":{"name":name,"arguments":args.to_string()}}]}),
                    "tool_calls",
                )
            };
            (
                json!({"choices":[{"message":message,"finish_reason":end}]}),
                vec![json!({"choices":[{"delta":message,"finish_reason":end}]})],
            )
        }
        Format::Responses => {
            let output = if final_turn {
                json!([{"type":"message","role":"assistant","content":[{"type":"output_text","text":answer}]}])
            } else {
                json!([{"type":"reasoning","summary":[],"encrypted_content":signature},{"type":"function_call","call_id":"s","name":name,"arguments":args.to_string(),"status":"completed"}])
            };
            let whole = json!({"status":"completed","output":output});
            let mut frames = Vec::new();
            for (index, item) in output.as_array().unwrap().iter().enumerate() {
                frames.push(
                    json!({"type":"response.output_item.done","output_index":index,"item":item}),
                );
            }
            frames.push(json!({"type":"response.completed","response":whole}));
            (whole, frames)
        }
        Format::Gemini => {
            let part = if final_turn {
                json!({"text":answer})
            } else {
                json!({"functionCall":{"name":name,"args":args},"thoughtSignature":signature})
            };
            let whole = json!({"candidates":[{"content":{"role":"model","parts":[part]},"finishReason":"STOP"}]});
            (whole.clone(), vec![whole])
        }
        Format::Messages => {
            let (content, stop, mut frames) = if final_turn {
                let block = json!({"type":"text","text":answer});
                (
                    json!([block]),
                    "end_turn",
                    vec![
                        json!({"type":"content_block_start","index":0,"content_block":block}),
                        json!({"type":"content_block_stop","index":0}),
                    ],
                )
            } else {
                let call = json!({"type":"tool_use","id":"s","name":name,"input":args});
                (
                    json!([{"type":"thinking","thinking":"private-thought","signature":signature},call]),
                    "tool_use",
                    vec![
                        json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}),
                        json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"private-thought"}}),
                        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":signature}}),
                        json!({"type":"content_block_stop","index":0}),
                        json!({"type":"content_block_start","index":1,"content_block":call}),
                        json!({"type":"content_block_stop","index":1}),
                    ],
                )
            };
            frames.push(json!({"type":"message_delta","delta":{"stop_reason":stop}}));
            frames.push(json!({"type":"message_stop"}));
            (json!({"content":content,"stop_reason":stop}), frames)
        }
    };
    let close = [("connection", "close")];
    if !stream {
        return (close, Json(whole)).into_response();
    }
    let mut data = frames
        .into_iter()
        .map(|v| format!("data: {v}\n\n"))
        .collect::<String>();
    if wire == Format::Chat {
        data.push_str("data: [DONE]\n\n");
    }
    (close, [("content-type", "text/event-stream")], data).into_response()
}

#[tokio::test]
async fn hosted_search_preserves_private_signatures_on_every_model_wire() -> Result<()> {
    for (wire, api, endpoint) in [
        (Format::Chat, "chat", "https://relay.example.org/v1"),
        (Format::Messages, "anthropic", "https://relay.example.org"),
        (
            Format::Responses,
            "responses",
            "https://relay.example.org/v1",
        ),
        (Format::Gemini, "gemini", "https://relay.example.org"),
    ] {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let mut cfg = config::Config::parse(&settings().to_string())?;
        cfg.agy_subagent = "group/research".into();
        let work = &mut cfg.providers[0];
        match wire {
            Format::Messages => work.endpoints.anthropic = endpoint.into(),
            Format::Gemini => work.endpoints.gemini = endpoint.into(),
            _ => (),
        }
        work.model_apis
            .insert("daily".into(), config::ModelApi::parse(api)?);
        config::write_settings(root, &cfg)?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
        let gw = router_with_client(cfg, "owner".to_owned(), Default::default(), root, client)?;
        let server = tokio::spawn(async move {
            for step in 0..30 {
                let (tcp, _) = listener.accept().await?;
                let router = Router::new().fallback(post(move |req: Incoming| async move {
                    let body = crate::json::unique_object(&req.body).unwrap();
                    if step % 3 == 1 {
                        return ([("connection", "close")], Json(lookup(&body))).into_response();
                    }
                    native_reply(wire, step % 6 >= 3, step % 3 == 2, &body)
                }));
                serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
            }
            Ok::<_, anyhow::Error>(())
        });
        for (index, from) in FORMATS.into_iter().chain([Format::Gemini]).enumerate() {
            for stream in [false, true] {
                let (path, body) = request(from, stream);
                let agy_path;
                let path = if index == FORMATS.len() {
                    agy_path = format!("/agent/agy{}", path.replace("work/daily", "gemini-worker"));
                    &agy_path
                } else {
                    path
                };
                let (status, bytes) =
                    alpha::raw_call(&gw, path, "owner", body.to_string(), None).await?;
                let text = std::str::from_utf8(&bytes)?;
                assert_eq!(status, 200, "{from:?}->{wire:?} stream={stream} {text}");
                assert!(
                    text.contains("Final answer")
                        && !text.contains("private-")
                        && !text.contains("crabforge_web_search")
                        && !text.contains("public question"),
                    "{from:?}->{wire:?} {text}"
                );
                if stream {
                    let end = match from {
                        Format::Chat => "[DONE]",
                        Format::Responses => "event: response.completed",
                        Format::Messages => "event: message_stop",
                        Format::Gemini => "\"finishReason\":\"STOP\"",
                    };
                    assert_eq!(text.matches(end).count(), 1, "{text}");
                }
            }
        }
        server.await??;
        assert_eq!(gw.history.lock().unwrap().len(), 30);
    }
    Ok(())
}

#[tokio::test]
async fn hosted_search_uses_one_lane_without_recursion_and_tracks_each_exchange() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    config::save(root, &config::snapshot(root)?, &settings().to_string())?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
    let gw = router_with_client(
        config::load(root)?,
        "owner".to_owned(),
        Default::default(),
        root,
        client,
    )?;
    let server = tokio::spawn(async move {
        for step in 0..6 {
            let (tcp, _) = listener.accept().await?;
            let router = Router::new().fallback(post(move |req: Incoming| async move {
                let body = crate::json::unique_object(&req.body).unwrap();
                if step % 3 == 1 {
                    assert_eq!(req.uri.path(), "/v1/responses");
                    let found = lookup(&body);
                    return ([("connection", "close")], Json(found)).into_response();
                }
                assert_eq!(req.uri.path(), "/v1/chat/completions");
                model_reply(&body, step % 3 == 2, step >= 3)
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(())
    });
    // No spare request slot remains once the gateway admits the conversation.
    let _occupied = gw
        .slots
        .clone()
        .try_acquire_many_owned((MAX_IN_FLIGHT - 1) as u32)?;
    for stream in [false, true] {
        let (status, bytes) = alpha::raw_call(
            &gw,
            "/v1/responses",
            "owner",
            question(stream).to_string(),
            None,
        )
        .await?;
        let text = std::str::from_utf8(&bytes)?;
        assert_eq!(status, 200, "{text}");
        assert!(
            !text.contains("crabforge_web_search")
                && !text.contains("public question")
                && !text.contains("private-signature")
                && !text.contains("blocked"),
            "{text}"
        );
        let reply = if stream {
            assert_eq!(text.matches("event: response.created").count(), 1);
            assert_eq!(text.matches("event: response.completed").count(), 1);
            let last = text
                .lines()
                .filter_map(|line| line.strip_prefix("data: "))
                .next_back()
                .unwrap();
            crate::json::unique_object(last.as_bytes()).unwrap()["response"].clone()
        } else {
            crate::json::unique_object(&bytes).unwrap()
        };
        assert_eq!(
            reply["output"][0]["content"][0]["text"],
            json!("Checking\n\nAnswer from sources")
        );
        assert_eq!(
            reply["output"][1]["action"]["sources"],
            json!([{"type":"url","url":LINK}])
        );
        assert_eq!(reply["usage"]["total_tokens"], json!(16));
    }
    server.await??;
    let history = gw.history.lock().unwrap();
    assert_eq!(history.len(), 6);
    assert_eq!(history.iter().filter(|a| a.web_searches == 1).count(), 2);
    Ok(())
}

#[tokio::test]
async fn hosted_search_restores_original_secrets_only_in_the_client_reply() -> Result<()> {
    // This value is recognized only under a sensitive field name. Once it
    // appears in a query string a second pattern scan cannot protect it.
    const SECRET: &str = "private-fixture-value";
    for restore in [false, true] {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let mut cfg = config::Config::parse(&settings().to_string())?;
        cfg.redact_requests = true;
        cfg.restore_redactions = restore;
        config::write_settings(root, &cfg)?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
        let gw = router_with_client(cfg, "owner".to_owned(), Default::default(), root, client)?;
        let server = tokio::spawn(async move {
            for step in 0..6 {
                let (tcp, _) = listener.accept().await?;
                let router=Router::new().fallback(post(move |req:Incoming| async move {
                    let value=crate::json::unique_object(&req.body).unwrap();
                    let raw=value.to_string();
                    assert!(!raw.contains(SECRET) && !raw.contains("new@example.org"),"{step}");
                    let close=[("connection","close")];
                    if step%3==1 {
                        assert_eq!(value["model"],json!("lookup"));
                        let query = value["input"].as_str().unwrap();
                        assert!(query.contains(if restore {"⟦cf_"} else {"[REDACTED]"}));
                        return (close,Json(json!({"status":"completed","output":[{"type":"web_search_call","status":"completed","action":{"sources":[{"url":LINK,"title":"new@example.org"}]}}]}))).into_response();
                    }
                    let tag=value.pointer("/metadata/password").unwrap().as_str().unwrap();
                    assert!(if restore {tag.starts_with("⟦cf_")} else {tag=="[REDACTED]"});
                    let (message,reason)=if step%3==0 {
                        let args=json!({"query":format!("find {tag}")}).to_string();
                        (json!({"role":"assistant","tool_calls":[{"index":0,"id":"s","type":"function","function":{"name":"crabforge_web_search","arguments":args}}]}),"tool_calls")
                    } else {
                        assert!(raw.contains(LINK));
                        assert!(value["messages"][1]["tool_calls"][0]["function"]["arguments"].as_str().unwrap().contains(tag));
                        (json!({"role":"assistant","content":tag}),"stop")
                    };
                    if step>=3 {
                        let data=json!({"choices":[{"delta":message,"finish_reason":reason}]});
                        (close,[("content-type","text/event-stream")],format!("data: {data}\n\ndata: [DONE]\n\n")).into_response()
                    } else {
                        (close,Json(json!({"choices":[{"message":message,"finish_reason":reason}]}))).into_response()
                    }
                }));
                serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
            }
            Ok::<_, anyhow::Error>(())
        });
        for stream in [false, true] {
            let body = json!({"model":"work/daily","messages":[{"role":"user","content":"hello"}],"metadata":{"password":SECRET},"web_search_options":{},"stream":stream});
            let (status, raw) =
                alpha::raw_call(&gw, "/v1/chat/completions", "owner", body.to_string(), None)
                    .await?;
            let text = std::str::from_utf8(&raw)?;
            assert_eq!(status, 200, "{text}");
            assert_eq!(text.contains(SECRET), restore, "{text}");
            assert_eq!(text.contains("[REDACTED]"), !restore, "{text}");
            assert!(!text.contains("⟦cf_") && !text.contains("new@example.org"));
        }
        server.await??;
    }
    Ok(())
}

#[tokio::test]
async fn hosted_search_enforces_the_result_limit_across_model_rounds() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut cfg = config::Config::parse(&settings().to_string())?;
    cfg.search_count = Some(20);
    config::write_settings(root, &cfg)?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
    let gw = router_with_client(cfg, "owner".to_owned(), Default::default(), root, client)?;
    let server = tokio::spawn(async move {
        // Each batch returns just over 1 MiB. Only the last search in
        // the second batch exceeds the conversation-wide 2 MiB limit.
        for step in 0..16 {
            let (tcp, _) = listener.accept().await?;
            let router=Router::new().fallback(post(move |req:Incoming| async move {
                let body=crate::json::unique_object(&req.body).unwrap();
                let reply = if step % 8 == 0 {
                    assert_eq!(body["model"],json!("daily"));
                    assert_eq!(req.body.len()>1_048_576,step>0);
                    let calls=(0..7).map(|i| json!({"id":format!("s{step}-{i}"),"type":"function","function":{"name":"crabforge_web_search","arguments":r#"{"query":"question"}"#}})).collect::<Vec<_>>();
                    json!({"choices":[{"message":{"role":"assistant","tool_calls":calls},"finish_reason":"tool_calls"}]})
                } else {
                    assert_eq!(body["model"],json!("lookup"));
                    let path="p".repeat(7550);
                    let sources=(0..20).map(|i| json!({"url":format!("https://example.org/{i}/{path}")})).collect::<Vec<_>>();
                    json!({"status":"completed","output":[{"type":"web_search_call","status":"completed","action":{"sources":sources}}]})
                };
                ([("connection","close")],Json(reply)).into_response()
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(listener)
    });
    let (status, raw) = alpha::raw_call(
        &gw,
        "/v1/responses",
        "owner",
        question(false).to_string(),
        None,
    )
    .await?;
    assert_eq!(status, 502, "{}", std::str::from_utf8(&raw)?);
    let listener = tokio::time::timeout(Duration::from_secs(2), server).await???;
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
    assert_eq!(gw.slots.available_permits(), MAX_IN_FLIGHT);
    Ok(())
}

#[tokio::test]
async fn hosted_search_respects_scoped_budgets_after_a_group_fallback() -> Result<()> {
    use keys::budget;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut cfg = config::Config::parse(&settings().to_string())?;
    cfg.group_affinity
        .insert("research".into(), config::GroupAffinity::Strict);
    let work = &mut cfg.providers[0];
    work.models.push("primary".into());
    work.model_apis
        .insert("primary".into(), config::ModelApi::Chat);
    cfg.groups
        .get_mut("research")
        .unwrap()
        .insert(0, "work/primary".into());
    config::write_settings(root, &cfg)?;
    let issued = keys::manage_scoped(
        root,
        "add",
        "",
        "Research",
        keys::Scope {
            models: vec!["group/research".into(), "work/lookup".into()],
            mcp: vec!["crabforge:web-search/web_search".into()],
            ..Default::default()
        },
        None,
    )?;
    let id = issued["id"].as_str().unwrap();
    let key = issued["key"].as_str().unwrap();
    budget::edit(
        root,
        id,
        "total",
        budget::Options {
            tokens: Some(1),
            models: vec!["work/lookup".into()],
            ..Default::default()
        },
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
    let gw = router_with_client(cfg, "owner".to_owned(), Default::default(), root, client)?;
    let server = tokio::spawn(async move {
        // The second request shares the first request's session. Even
        // once the primary recovers, only the fallback can answer it.
        for step in 0..5 {
            let (tcp, _) = listener.accept().await?;
            let router = Router::new().fallback(post(move |req: Incoming| async move {
                let body = crate::json::unique_object(&req.body).unwrap();
                match step {
                    0 => {
                        assert_eq!(body["model"], json!("primary"));
                        assert!(!body.to_string().contains(LINK));
                        (
                            StatusCode::SERVICE_UNAVAILABLE,
                            [("connection", "close")],
                            "busy",
                        )
                            .into_response()
                    }
                    2 => ([("connection", "close")], Json(lookup(&body))).into_response(),
                    _ => model_reply(&body, step == 3, false),
                }
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(listener)
    });
    for expected in [200, 429] {
        let (status, reply) =
            alpha::raw_call(&gw, "/v1/responses", key, question(false).to_string(), None).await?;
        assert_eq!(status, expected, "{}", std::str::from_utf8(&reply)?);
        gw.key_queue.flush().await;
        let report = budget::edit(root, id, "list", Default::default())?;
        assert_eq!(report["limits"][0]["usedTokens"], json!(6), "{report}");
        assert_eq!(report["limits"][0]["reservedTokens"], json!(0), "{report}");
    }
    let listener = server.await??;
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
    assert_eq!(gw.slots.available_permits(), MAX_IN_FLIGHT);
    Ok(())
}

#[tokio::test]
async fn hosted_search_sanitizes_rejections_and_honors_the_original_models_cooldown() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut cfg = config::Config::parse(&settings().to_string())?;
    cfg.group_patience.insert("research".into(), -1);
    config::write_settings(root, &cfg)?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, tls) = tls_fixture("relay.example.org", listener.local_addr()?, None)?;
    let gw = router_with_client(cfg, "owner".to_owned(), Default::default(), root, client)?;
    let server = tokio::spawn(async move {
        for step in 0..3 {
            let (tcp, _) = listener.accept().await?;
            let router = Router::new().fallback(post(move |req: Incoming| async move {
                let body = crate::json::unique_object(&req.body).unwrap();
                match step {
                    0 => model_reply(&body, false, false),
                    1 => ([("connection", "close")], Json(lookup(&body))).into_response(),
                    _ => {
                        assert!(body.to_string().contains("private-signature"));
                        (
                            StatusCode::TOO_MANY_REQUESTS,
                            [("connection", "close"), ("retry-after", "120")],
                            Json(body),
                        )
                            .into_response()
                    }
                }
            }));
            serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
        }
        Ok::<_, anyhow::Error>(listener)
    });
    for _ in 0..2 {
        let req = crate::exchange::Parts::internal(
            courierust::courierust_http::Method::POST,
            "/v1/responses",
            crate::service::Connection::Local,
        )?
        .header("host", "127.0.0.1")?
        .header("authorization", "Bearer owner")?
        .header("content-type", "application/json")?;
        let payload = async { Ok(Bytes::from(question(false).to_string())) };
        let reply =
            tokio::time::timeout(Duration::from_secs(6), dispatch(&gw, (req, payload))).await?;
        assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
        assert!(rate_limit::retry_after(&reply.headers) > Duration::from_secs(100));
        let bytes = reply.into_wire().body.read(usize::MAX).await?;
        let text = std::str::from_utf8(&bytes)?;
        assert!(
            !text.contains("private")
                && !text.contains("crabforge_web_search")
                && !text.contains(LINK),
            "{text}"
        );
    }
    let listener = server.await??;
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
    assert!(gw.rate_limits[0].active("daily").is_some());
    assert!(gw.rate_limits[0].active("lookup").is_none());
    assert_eq!(gw.slots.available_permits(), MAX_IN_FLIGHT);
    Ok(())
}

#[tokio::test]
async fn hosted_search_stops_on_revocation_or_client_disconnect() -> Result<()> {
    for mode in [
        "disable",
        "replace",
        "disconnect",
        "withdraw-origin",
        "withdraw-result",
        "stream-disable",
        "stream-disconnect",
    ] {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        config::save(root, &config::snapshot(root)?, &settings().to_string())?;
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
        let stream = mode.starts_with("stream-");
        let steps = if mode == "withdraw-result" || stream {
            3
        } else {
            2
        };
        let server = tokio::spawn(async move {
            for step in 0..steps {
                let (tcp, _) = listener.accept().await?;
                let gate = gate.clone();
                let router = Router::new().fallback(post(move |req: Incoming| {
                    let (arrived, resume) = gate.clone();
                    async move {
                        let body = crate::json::unique_object(&req.body).unwrap();
                        if step + 1 == steps {
                            arrived.notify_one();
                            resume.notified().await;
                        }
                        if step == 1 {
                            return ([("connection", "close")], Json(lookup(&body)))
                                .into_response();
                        }
                        model_reply(&body, step == 2, stream)
                    }
                }));
                serve_io(tls.accept(tcp).await?, Arc::new(router)).await;
            }
            Ok::<_, anyhow::Error>(listener)
        });
        let mut request = Box::pin(alpha::raw_call(
            &gw,
            "/v1/responses",
            "owner",
            question(stream).to_string(),
            None,
        ));
        tokio::select! {
            result = &mut request => panic!("unexpected early result {result:?}"),
            _ = arrived.notified() => (),
        }
        if mode.ends_with("disconnect") {
            drop(request);
            resume.notify_one();
        } else {
            if mode.starts_with("withdraw-") {
                gw.update_catalog(|before| {
                    let mut next = before.clone();
                    let model = if mode == "withdraw-result" {
                        "lookup"
                    } else {
                        "daily"
                    };
                    next.providers[0]
                        .upstream_names
                        .insert(model.into(), "changed".into());
                    Ok(Some(next))
                })?;
            } else {
                let mut changed = config::load(root)?;
                if mode.ends_with("disable") {
                    changed.search_all = false;
                } else {
                    changed.web_search = "auto".into();
                }
                config::save(root, &config::snapshot(root)?, &changed.to_json()?)?;
            }
            resume.notify_one();
            if stream {
                assert!(
                    request.await.is_err(),
                    "a revoked stream must not terminate successfully"
                );
            } else {
                let (status, body) = request.await?;
                assert_eq!(status, 403, "{mode} {body:?}");
                assert!(!std::str::from_utf8(&body)?.contains(LINK));
            }
        }
        let listener = tokio::time::timeout(Duration::from_secs(5), server).await???;
        assert!(
            tokio::time::timeout(Duration::from_millis(50), listener.accept())
                .await
                .is_err()
        );
        assert!(gw.lanes.view(&Default::default()).data.is_empty());
        assert_eq!(gw.slots.available_permits(), MAX_IN_FLIGHT);
        assert_eq!(gw.history.lock().unwrap().len(), steps);
    }
    Ok(())
}
