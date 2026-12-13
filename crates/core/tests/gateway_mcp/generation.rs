use super::*;
use crabforge_test_support::server::Json;
use keys::budget;

const PNG: &str = "iVBORw0KGgpmaXh0dXJl";
const IMAGE: &[u8] = b"\x89PNG\r\n\x1a\nfixture";

fn call(name: &str, args: Value) -> Value {
    json!({"name":name,"arguments":args})
}

#[tokio::test]
async fn generation_large_catalog_keeps_the_selected_model_and_limits_schema_size() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let models = (1..=100)
        .map(|i| format!("gpt-image-{i}"))
        .collect::<Vec<_>>();
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"providers":[{"id":"render","models":models,"endpoints":{"chat":"http://127.0.0.1:1/v1"}}],"image_gen":"render/gpt-image-97"});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let (choices, _) = crabforge_core::gateway::generation_models(&config::load(root)?)?;
    assert_eq!(choices.len(), 100);
    let svc = Service::start(root).await?;
    let key = config::token(root)?;
    let client = Client::default();
    let rpc = |method: &str, params: Value| {
        client
            .post(format!("http://{}/mcp/crabforge/image", svc.addr))
            .bearer_auth(&key)
            .body(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string())
            .send()
    };
    let listing = data(rpc("tools/list", json!({})).await?).await?;
    let menu = &listing["result"]["tools"][0]["inputSchema"]["properties"]["model"];
    assert!(menu.get("enum").is_none());
    assert!(
        menu["description"]
            .as_str()
            .unwrap()
            .contains("100 available routes")
    );
    assert_eq!(menu["default"], json!("render/gpt-image-97"));
    let selection = data(
        rpc(
            "crabforge/media_model",
            json!({"tool":"generate_image","model":"render/gpt-image-88"}),
        )
        .await?,
    )
    .await?;
    assert_eq!(selection["result"]["model"], json!("render/gpt-image-88"));
    svc.stop().await;
    Ok(())
}

#[tokio::test]
async fn generation_menus_match_saved_groups_and_only_accept_supported_defaults() -> Result<()> {
    use crabforge_core::gateway::generation_models;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"providers":[
        {"id":"x","models":["gpt-image-1","text","hidden","clip"],"endpoints":{"chat":"http://127.0.0.1:1/v1"},
        "model_ids":{"hidden":"gpt-image-2"},"model_protocols":{"clip":{"native_endpoints":["/v1/videos"]}}},
        {"id":"y","models":["gpt-image-1"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}},
        {"id":"z","models":["gpt-image-3"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}
    ],"disabled_providers":["z"],"groups":{"art":["x/hidden"],"mix":["group/art","x/clip"],"manual":["group/mix","x/text"],"paused":["x/text","x/hidden"]},
    "group_display_order":["art","manual"],"group_picks":{"manual":"x/text"},"group_off":{"paused":["x/hidden"]},
    "group_unlists":["art"],"image_gen":"group/manual"});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let token = config::token(root)?;
    let service = Service::start(root).await?;
    let client = Client::default();
    let rpc = |server: &str, method: &str, params: Value| {
        client
            .post(format!("http://{}/mcp/crabforge/{server}", service.addr))
            .bearer_auth(&token)
            .body(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string())
            .send()
    };
    let change = |key: &str, value: &str| {
        rpc(
            "settings",
            "tools/call",
            call("set_setting", json!({"key":key,"value":value})),
        )
    };
    let select = |params| rpc("image", "crabforge/media_model", params);
    let mut saved = config::load(root)?;
    let (images, videos) = generation_models(&saved)?;
    assert!(
        images.iter().any(|id| id.starts_with("auto/")),
        "{images:?}"
    );
    assert!(images.contains(&"group/mix".into()) && images.contains(&"group/art".into()));
    assert_eq!(images.len(), 5, "{images:?}");
    assert_eq!(videos, ["group/mix", "x/clip"]);
    let list = data(rpc("image", "tools/list", json!({})).await?).await?;
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 3);
    for (tool, mut expected) in tools.iter().zip([images, videos]) {
        let mut live: Vec<String> =
            nextjson::from_value(tool["inputSchema"]["properties"]["model"]["enum"].clone())
                .map_err(anyhow::Error::msg)?;
        live.sort();
        expected.sort();
        assert_eq!(live, expected);
    }
    assert_eq!(
        tools[0]["inputSchema"]["required"],
        json!(["prompt", "model"])
    );
    for params in [
        json!({"tool":"generate_image"}),
        json!({"tool":"generate_image","model":"gpt-image-1"}),
    ] {
        assert_eq!(
            data(select(params).await?).await?["error"]["code"],
            json!(-32602)
        );
    }
    for (key, value) in [
        ("imageGen", "x/text"),
        ("imageGen", "x/hidden"),
        ("videoGen", "group/art"),
        ("imageGen", "group/paused"),
        ("imageGen", "z/gpt-image-3"),
    ] {
        assert_eq!(
            data(change(key, value).await?).await?["result"]["isError"],
            json!(true)
        );
    }
    assert_eq!(config::load(root)?.image_gen, "group/manual");
    let before = config::snapshot(root)?;
    saved.pick_member("manual", "group/mix")?;
    config::save(root, &before, &saved.to_json()?)?;
    for (key, tool) in [
        ("imageGen", "generate_image"),
        ("videoGen", "generate_video"),
    ] {
        assert_eq!(
            data(change(key, "group/manual").await?).await?["result"]["isError"],
            json!(false)
        );
        assert_eq!(
            data(select(json!({"tool":tool})).await?).await?["result"]["model"],
            json!("group/manual")
        );
    }
    assert_eq!(
        data(change("imageGen", "group/art").await?).await?["result"]["isError"],
        json!(false)
    );
    assert_eq!(
        data(select(json!({"tool":"generate_image"})).await?).await?["result"]["model"],
        json!("group/art")
    );
    for key in ["videoGen", "imageGen"] {
        assert_eq!(
            data(change(key, "off").await?).await?["result"]["isError"],
            json!(false)
        );
        let list = rpc("image", "tools/list", json!({})).await?;
        if key == "imageGen" {
            assert_eq!(list.status().as_u16(), 404);
        } else {
            let reply = data(list).await?;
            assert!(!reply.to_string().contains("generate_video"));
            assert!(reply.to_string().contains("generate_image"));
        }
    }
    for key in ["imageGen", "videoGen"] {
        let reset = rpc(
            "settings",
            "tools/call",
            call("set_setting", json!({"key":key,"value":null})),
        )
        .await?;
        assert_eq!(data(reset).await?["result"]["isError"], json!(false));
    }
    let cfg = config::load(root)?;
    assert!(cfg.image_gen.is_empty() && cfg.video_gen.is_empty());
    assert_eq!(
        data(rpc("image", "tools/list", json!({})).await?).await?["result"]["tools"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    service.stop().await;
    Ok(())
}

#[tokio::test]
async fn generation_cancel_and_revocation_release_the_only_lane_before_and_after_handoff()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let app = Router::new().route(
        "/v1/images/generations",
        post(move |Incoming { body, .. }| {
            let args: Value = nextjson::from_slice(&body).unwrap();
            let prompt = args["prompt"].as_str().unwrap().to_owned();
            tx.send(prompt.clone()).unwrap();
            async move {
                if prompt != "finish" {
                    std::future::pending::<()>().await;
                }
                Json(json!({"data":[{"b64_json":PNG}]}))
            }
        }),
    );
    let upstream = tokio::spawn(serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"providers":[{"id":"x","models":["gpt-image-1"],"max_concurrency":1,"queue_wait":10,"endpoints":{"chat":format!("http://{addr}/v1")}}]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let owner = config::token(root)?;
    let guest = keys::manage(root, "add", "", "Renderer", vec![], vec![])?;
    let secret = guest["key"].as_str().unwrap();
    let service = Service::start(root).await?;
    let client = Client::default();
    let rpc = |key: &str, session: &str, body: Value| {
        client
            .post(format!("http://{}/mcp/crabforge/image", service.addr))
            .bearer_auth(key)
            .header("mcp-session-id", session)
            .body(body.to_string())
            .send()
    };
    let draw = |key: &str, prompt: &str| {
        rpc(
            key,
            "a",
            json!({"jsonrpc":"2.0","method":"tools/call","id":7,"params":call("generate_image",json!({"prompt":prompt}))}),
        )
    };
    let cancel =
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}});
    let first = tokio::spawn(draw(secret, "hold"));
    assert_eq!(
        timeout(Duration::from_secs(5), rx.recv()).await?.unwrap(),
        "hold"
    );
    for (key, session) in [(&owner[..], "a"), (secret, "b")] {
        assert_eq!(
            rpc(key, session, cancel.clone()).await?.status().as_u16(),
            202
        );
        assert!(!first.is_finished());
    }
    assert_eq!(rpc(secret, "a", cancel).await?.status().as_u16(), 202);
    assert_eq!(
        data(timeout(Duration::from_secs(3), first).await???).await?["error"]["code"],
        json!(-32800)
    );
    let second = tokio::spawn(draw(secret, "withdraw"));
    assert_eq!(
        timeout(Duration::from_secs(5), rx.recv()).await?.unwrap(),
        "withdraw"
    );
    keys::manage(
        root,
        "mcp",
        guest["id"].as_str().unwrap(),
        "",
        vec!["none".into()],
        vec![],
    )?;
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(6)).await;
    tokio::time::resume();
    assert_eq!(
        timeout(Duration::from_secs(3), second)
            .await???
            .status()
            .as_u16(),
        403
    );
    let another = keys::manage(root, "add", "", "Pending renderer", vec![], vec![])?;
    let pending_key = another["key"].as_str().unwrap();
    let third = tokio::spawn(draw(pending_key, "background"));
    assert_eq!(
        timeout(Duration::from_secs(5), rx.recv()).await?.unwrap(),
        "background"
    );
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(21)).await;
    tokio::time::resume();
    let background = data(timeout(Duration::from_secs(5), third).await???).await?;
    let id = &background["result"]["_meta"]["usemagpie.ai/pending"];
    assert!(id.as_str().unwrap().starts_with("gen_"));
    keys::manage(
        root,
        "mcp",
        another["id"].as_str().unwrap(),
        "",
        vec!["none".into()],
        vec![],
    )?;
    let poll = rpc(
        pending_key,
        "a",
        json!({"jsonrpc":"2.0","method":"tools/call","id":8,"params":call("generation_result",json!({"id":id}))}),
    );
    assert_eq!(poll.await?.status().as_u16(), 403);
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(6)).await;
    tokio::time::resume();
    let response = data(timeout(Duration::from_secs(5), draw(&owner, "finish")).await??).await?;
    assert_eq!(response["result"]["isError"], json!(false), "{response}");
    assert_eq!(rx.try_recv()?, "finish");
    assert!(rx.try_recv().is_err());
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn generation_catalog_grants_edits_and_authenticated_files() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let upstream = format!("http://{}/v1", listener.local_addr()?);
    let (send, mut received) = mpsc::unbounded_channel();
    let draw = move |Incoming {
                         body, uri, headers, ..
                     }| {
        assert!(!headers.contains_key("authorization"));
        send.send((
            uri.path().to_owned(),
            nextjson::from_slice::<Value>(&body).unwrap(),
        ))
        .unwrap();
        async {
            Json(
                json!({"data":[{"b64_json":PNG}],"padding":"x".repeat(600*1024),"usage":{"input_tokens":5,"output_tokens":4}}),
            )
        }
    };
    let app = Router::new()
        .route("/v1/images/generations", post(draw.clone()))
        .route("/v1/images/edits", post(draw));
    let server = tokio::spawn(serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"redact_requests":true,"restore_redactions":true,"providers":[
        {"id":"r","models":["text","draw","other"],"model_ids":{"draw":"gpt-image-1"},"upstream_names":{"draw":"vendor-draw"},"endpoints":{"chat":upstream},
        "catalog_specs":{"text":{"modalities":{"output":["text"]}},"other":{"modalities":{"output":["image"]}}}}
    ],"groups":{"art":["r/text","r/draw"]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let owner = config::token(root)?;
    let create = |label: &str, grant: &str| {
        keys::manage_scoped(
            root,
            "add",
            "",
            label,
            keys::Scope {
                models: vec!["r/draw".into()],
                mcp: vec![grant.into()],
                ..Default::default()
            },
            None,
        )
    };
    assert!(create("Invalid", "crabforge:image/analyze_image").is_err());
    let issued = create("Draw", "magpie-image")?;
    assert_eq!(issued["mcp"], json!(["crabforge:image"]));
    let id = issued["id"].as_str().unwrap();
    let key = issued["key"].as_str().unwrap();
    keys::manage(
        root,
        "aliases",
        id,
        r#"{"canvas":"r/draw"}"#,
        vec![],
        vec![],
    )?;
    let limited = create("Only draw", "crabforge:image/generate_image")?;
    let other = limited["key"].as_str().unwrap();
    budget::edit(
        root,
        id,
        "total",
        budget::Options {
            tokens: Some(9),
            models: vec!["r/draw".into()],
            ..Default::default()
        },
    )?;
    let svc = Service::start(root).await?;
    let base = format!("http://{}", svc.addr);
    let client = Client::default();
    let rpc = |key: &str, method: &str, params: Value| {
        client
            .post(format!("{base}/mcp/magpie/image"))
            .bearer_auth(key)
            .body(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string())
    };
    let catalog = data(
        client
            .get(format!("{base}/v1/crabforge/mcp/builtins"))
            .bearer_auth(key)
            .send()
            .await?,
    )
    .await?;
    assert_eq!(catalog["servers"][0]["path"], json!("/mcp/crabforge/image"));
    let list = data(rpc(key, "tools/list", json!({})).send().await?).await?;
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 2, "{list}");
    assert_eq!(
        tools[0]["inputSchema"]["properties"]["model"]["enum"],
        json!(["canvas"])
    );
    assert!(!list.to_string().contains("r/draw"));
    assert_eq!(tools[1]["name"], json!("generation_result"));
    let held = data(rpc(other, "tools/list", json!({})).send().await?).await?;
    assert_eq!(held["result"]["tools"].as_array().unwrap().len(), 1);
    assert_eq!(
        rpc(
            other,
            "tools/call",
            call("generation_result", json!({"id":"x"}))
        )
        .send()
        .await?
        .status()
        .as_u16(),
        403
    );
    assert_eq!(
        rpc(&owner, "tools/list", json!({}))
            .header("sec-fetch-mode", "cors")
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    let selected = data(
        rpc(key, "magpie/media_model", json!({"tool":"generate_image"}))
            .send()
            .await?,
    )
    .await?;
    assert_eq!(selected["result"]["model"], json!("canvas"));
    let file = root.join("still.png");
    std::fs::write(&file, IMAGE)?;
    let ask = |key: &str, args: Value| rpc(key, "tools/call", call("generate_image", args)).send();
    for args in [
        json!({"prompt":"a","model":"r/other"}),
        json!({"prompt":"a","model":"r/draw"}),
        json!({"prompt":"a","n":5}),
        json!({"prompt":"a","reference_images":[file.to_str().unwrap()]}),
        json!({"prompt":"a","reference_images":["http://127.0.0.1:90/a"]}),
        json!({"prompt":"a","reference_images":["data:image/png;base64,YmFk"]}),
    ] {
        let err = data(ask(key, args).await?).await?;
        assert_eq!(err["result"]["isError"], json!(true), "{err}");
    }
    assert!(received.try_recv().is_err());
    let generated = data(
        ask(
            key,
            json!({"prompt":"A green leaf","model":"canvas","quality":"high"}),
        )
        .await?,
    )
    .await?;
    let result = &generated["result"];
    assert_eq!(result["isError"], json!(false), "{generated}");
    assert_eq!(result["content"][1]["data"], json!(PNG));
    let (path, request) = received.try_recv()?;
    assert_eq!(path, "/v1/images/generations");
    // Wire templates only apply to conversation APIs. Generation submits the vendor ID.
    assert_eq!(request["model"], json!("gpt-image-1"));
    assert_eq!(request["quality"], json!("high"));
    assert!(request.get("response_format").is_none());
    let url = result["_meta"]["usemagpie.ai/files"][0]["url"]
        .as_str()
        .unwrap();
    assert!(url.starts_with(&format!("{base}/mcp/magpie/image/files/")));
    let download = |secret: &str| client.get(url).bearer_auth(secret).send();
    assert_eq!(download(other).await?.status().as_u16(), 404);
    assert_eq!(download(&owner).await?.status().as_u16(), 404);
    let response = download(key).await?;
    assert_eq!(
        response.headers().get("cache-control").unwrap().to_str()?,
        "no-store"
    );
    assert_eq!(
        response.headers().get("content-type").unwrap().to_str()?,
        "image/png"
    );
    assert_eq!(response.bytes().await?.as_ref(), IMAGE);
    let spent = data(ask(key, json!({"prompt":"again"})).await?).await?;
    assert!(spent.to_string().contains("429"), "{spent}");
    assert!(received.try_recv().is_err());
    let edited = data(ask(&owner,json!({"prompt":"A leaf","model":"group/art","reference_images":[file.to_str().unwrap()]})).await?).await?;
    assert_eq!(edited["result"]["isError"], json!(false), "{edited}");
    let (path, request) = received.try_recv()?;
    assert_eq!(path, "/v1/images/edits");
    assert!(request.get("response_format").is_none());
    assert_eq!(request["model"], json!("gpt-image-1"));
    assert_eq!(
        request["images"][0]["image_url"],
        json!(format!("data:image/png;base64,{PNG}"))
    );
    let before = config::snapshot(root)?;
    let mut cfg = config::Config::parse(&before)?;
    cfg.image_gen = "off".into();
    config::save(root, &before, &cfg.to_json()?)?;
    assert_eq!(download(key).await?.status().as_u16(), 404);
    assert_eq!(
        ask(&owner, json!({"prompt":"a"})).await?.status().as_u16(),
        404
    );
    server.abort();
    Ok(())
}

#[tokio::test]
async fn generation_video_waits_for_completion_and_binds_the_download_to_the_key() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let upstream = format!("http://{}/v1", listener.local_addr()?);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let signal = started.clone();
    let gate = release.clone();
    let calls = AtomicUsize::new(0);
    let app = Router::new()
        .route(
            "/v1/videos",
            post(move |Incoming { body, .. }| {
                tx.send(nextjson::from_slice::<Value>(&body).unwrap())
                    .unwrap();
                async { Json(json!({"id":"remote-video","status":"queued"})) }
            }),
        )
        .route(
            "/v1/videos/remote-video",
            get(|_| async { Json(json!({"id":"remote-video","status":"completed"})) }),
        )
        .route(
            "/v1/videos/remote-video/content",
            get(move |_| {
                let hold = calls.fetch_add(1, Ordering::SeqCst) != 0;
                let signal = signal.clone();
                let gate = gate.clone();
                async move {
                    if hold {
                        signal.notify_one();
                        gate.notified().await;
                    }
                    ([("content-type", "video/mp4")], "fixture")
                }
            }),
        );
    let server = tokio::spawn(serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"providers":[{"id":"v","models":["short"],"model_ids":{"short":"movie"},"model_protocols":{"short":{"native_endpoints":["/v1/videos"]}},"endpoints":{"responses":upstream}}],"groups":{"cinema":["v/short"]},"video_gen":"group/cinema"});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let issued = keys::manage_scoped(
        root,
        "add",
        "",
        "Movie",
        keys::Scope {
            models: vec!["group/cinema".into()],
            mcp: vec!["crabforge:image".into()],
            ..Default::default()
        },
        None,
    )?;
    let key = issued["key"].as_str().unwrap();
    let svc = Service::start(root).await?;
    let base = format!("http://{}", svc.addr);
    let client = Client::with_timeout(Duration::from_secs(15));
    let rpc = |method: &str, params: Value| {
        client
            .post(format!("{base}/mcp/crabforge/image"))
            .bearer_auth(key)
            .body(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string())
            .send()
    };
    let tools = data(rpc("tools/list", json!({})).await?).await?;
    assert_eq!(
        tools["result"]["tools"][0]["name"],
        json!("generate_video"),
        "{tools}"
    );
    let ask = |seconds: u64| {
        rpc(
            "tools/call",
            call(
                "generate_video",
                json!({"prompt":"Ocean waves","seconds":seconds,"image":format!("data:image/png;base64,{PNG}")}),
            ),
        )
    };
    assert_eq!(
        data(ask(16).await?).await?["result"]["isError"],
        json!(true)
    );
    let reply = data(ask(4).await?).await?;
    assert_eq!(reply["result"]["isError"], json!(false), "{reply}");
    let sent = rx.try_recv()?;
    assert_eq!(sent["model"], json!("movie"));
    assert_eq!(sent["seconds"], json!("4"));
    assert_eq!(
        sent["input_reference"]["image_url"],
        json!(format!("data:image/png;base64,{PNG}"))
    );
    assert!(rx.try_recv().is_err());
    let url = reply["result"]["_meta"]["usemagpie.ai/files"][0]["url"]
        .as_str()
        .unwrap();
    assert!(url.starts_with(&format!("{base}/v1/videos/video_")) && url.ends_with("/content"));
    assert_eq!(
        client
            .get(url)
            .bearer_auth(config::token(root)?)
            .send()
            .await?
            .status()
            .as_u16(),
        404
    );
    assert_eq!(
        client
            .get(url)
            .bearer_auth(key)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?
            .as_ref(),
        b"fixture"
    );
    let reading = tokio::spawn(client.get(url).bearer_auth(key).send());
    timeout(Duration::from_secs(5), started.notified()).await?;
    let before = config::snapshot(root)?;
    let mut cfg = config::Config::parse(&before)?;
    cfg.video_gen = "off".into();
    config::save(root, &before, &cfg.to_json()?)?;
    release.notify_one();
    let response = timeout(Duration::from_secs(5), reading).await???;
    assert_eq!(response.status().as_u16(), 404);
    assert_eq!(
        response.headers().get("cache-control").unwrap().to_str()?,
        "no-store"
    );
    assert_ne!(response.bytes().await?.as_ref(), b"fixture");
    assert_eq!(
        client
            .get(url)
            .bearer_auth(key)
            .send()
            .await?
            .status()
            .as_u16(),
        404
    );
    assert_eq!(
        data(rpc("tools/list", json!({})).await?).await?["result"]["tools"],
        json!([])
    );
    server.abort();
    Ok(())
}

#[tokio::test]
async fn generation_pending_job_survives_the_post_and_expires_without_resubmission() -> Result<()> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let upstream = format!("http://{}/v1", listener.local_addr()?);
    let release = Arc::new(Notify::new());
    let gate = release.clone();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut file = IMAGE.to_vec();
    file.resize(5 * 1024 * 1024 + 1, b'a');
    let encoded = Arc::new(STANDARD.encode(&file));
    let app = Router::new().route(
        "/v1/images/generations",
        post(move |Incoming { body, .. }| {
            let args: Value = nextjson::from_slice(&body).unwrap();
            tx.send(args).unwrap();
            let gate = gate.clone();
            let encoded = encoded.clone();
            async move {
                gate.notified().await;
                Json(json!({"data":[{"b64_json":encoded.as_str()}]}))
            }
        }),
    );
    let server = tokio::spawn(serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"redact_requests":true,"providers":[{"id":"r","models":["gpt-image-1"],"endpoints":{"chat":upstream}}]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let issued = keys::manage(root, "add", "", "Draw", vec![], vec![])?;
    let key = issued["key"].as_str().unwrap();
    let owner = config::token(root)?;
    let svc = Service::start(root).await?;
    let url = format!("http://{}/mcp/crabforge/image", svc.addr);
    let client = Client::with_timeout(Duration::from_secs(60));
    let rpc = |secret: &str, name: &str, args: Value| {
        client
            .post(&url)
            .bearer_auth(secret)
            .body(
                json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":call(name,args)})
                    .to_string(),
            )
            .send()
    };
    let first = tokio::spawn(rpc(
        key,
        "generate_image",
        json!({"prompt":"Portrait for someone@example.org"}),
    ));
    let submitted = timeout(Duration::from_secs(5), rx.recv()).await?.unwrap();
    assert!(!submitted.to_string().contains("someone@example.org"));
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(21)).await;
    tokio::time::resume();
    let reply = data(timeout(Duration::from_secs(5), first).await???).await?;
    let pending = reply
        .pointer("/result/_meta/usemagpie.ai~1pending")
        .and_then(Value::as_str)
        .expect("pending job ID");
    let poll = |token: &str| rpc(token, "generation_result", json!({"id":pending}));
    assert_eq!(
        data(poll(&owner).await?).await?["result"]["isError"],
        json!(true)
    );
    release.notify_one();
    let reply = data(poll(key).await?).await?;
    assert_eq!(reply["result"]["isError"], json!(false), "{reply}");
    let info = &reply["result"]["_meta"]["usemagpie.ai/files"][0];
    assert_eq!(info["inline"], json!(false));
    assert_eq!(reply["result"]["content"].as_array().unwrap().len(), 1);
    let file_url = info["url"].as_str().unwrap();
    let get = || client.get(file_url).bearer_auth(key).send();
    let mut interrupted = get().await?;
    assert_eq!(
        interrupted
            .headers()
            .get("cache-control")
            .unwrap()
            .to_str()?,
        "no-store"
    );
    assert!(interrupted.chunk().await?.unwrap().len() < file.len());
    drop(interrupted);
    let (a, b) = tokio::try_join!(get(), get())?;
    let (a, b) = tokio::try_join!(a.bytes(), b.bytes())?;
    assert!(a == file && b == file);
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(3601)).await;
    tokio::time::resume();
    assert_eq!(get().await?.status().as_u16(), 404);
    assert_eq!(
        data(poll(key).await?).await?["result"]["isError"],
        json!(true)
    );
    assert!(rx.try_recv().is_err());
    server.abort();
    Ok(())
}

#[tokio::test]
async fn generation_falls_back_only_on_a_definite_refusal() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let upstream = format!("http://{}", listener.local_addr()?);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let app = Router::new()
        .route(
            "/first/images/generations",
            post(move |Incoming { body, .. }| async move {
                let input: Value = nextjson::from_slice(&body).unwrap();
                match input["prompt"].as_str().unwrap() {
                    "malformed" => (StatusCode::OK, "invalid private-fixture").into_response(),
                    "bad-image" => Json(json!({"data":[{"b64_json":"bm90IGFuIGltYWdl"}]})).into_response(),
                    "bad-base64" => Json(json!({"data":[{"b64_json":"!"}]})).into_response(),
                    "duplicate" => format!(r#"{{"data":[],"d\u0061ta":[{{"b64_json":"{PNG}"}}]}}"#).into_response(),
                    "oversized" => {
                        // A valid result concealed behind oversized metadata must not be published.
                        let chunks = async_stream::stream! {
                            yield Ok::<_,std::convert::Infallible>(b"{\"padding\":\"".to_vec());
                            for _ in 0..128 { yield Ok(vec![b'a'; 256*1024]); }
                            yield Ok(format!(r#"","data":[{{"b64_json":"{PNG}"}}]}}"#).into_bytes());
                        };
                        ([("content-type","application/json")], Body::from_stream(chunks)).into_response()
                    }
                    "timeout" => StatusCode::REQUEST_TIMEOUT.into_response(),
                    "busy" => StatusCode::TOO_MANY_REQUESTS.into_response(),
                    _ => (StatusCode::BAD_GATEWAY, "private-fixture").into_response(),
                }
            }),
        )
        .route(
            "/second/images/generations",
            post(move |Incoming { body, .. }| {
                tx.send(nextjson::from_slice::<Value>(&body).unwrap())
                    .unwrap();
                async { Json(json!({"data":[{"b64_json":PNG}]})) }
            }),
        );
    let server = tokio::spawn(serve(listener, app));
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"image_gen":"group/render","providers":[
        {"id":"p","models":["gpt-image-1"],"endpoints":{"chat":format!("{upstream}/first")}},
        {"id":"q","models":["gpt-image-1"],"endpoints":{"chat":format!("{upstream}/second")}}
    ],"groups":{"render":["p/gpt-image-1","q/gpt-image-1"]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let svc = Service::start(root).await?;
    let key = config::token(root)?;
    let client = Client::default();
    let ask = |prompt: &str| {
        client.post(format!("http://{}/mcp/crabforge/image",svc.addr)).bearer_auth(&key).body(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":call("generate_image",json!({"prompt":prompt}))}).to_string()).send()
    };
    for prompt in [
        "upstream",
        "malformed",
        "bad-image",
        "bad-base64",
        "duplicate",
        "oversized",
        "timeout",
    ] {
        let err = data(ask(prompt).await?).await?;
        assert_eq!(err["result"]["isError"], json!(true), "{err}");
        assert!(!err.to_string().contains("private-fixture"));
        assert!(rx.try_recv().is_err());
    }
    let ok = data(ask("busy").await?).await?;
    assert_eq!(ok["result"]["isError"], json!(false), "{ok}");
    assert_eq!(rx.try_recv()?["prompt"], json!("busy"));
    server.abort();
    Ok(())
}
