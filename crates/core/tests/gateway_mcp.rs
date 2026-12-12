use anyhow::Result;
use crabforge_core::{config, gateway::keys, project_mcp::library, service::Service};
use crabforge_test_support::{
    Client,
    server::{Body, Incoming, IntoResponse, Router, StatusCode, any, get, post, serve},
};
use nextjson::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tokio::{
    sync::{Notify, mpsc},
    time::{Duration, timeout},
};

#[tokio::test]
async fn http_mcp_scopes_cover_hub_direct_pagination_and_session_reuse() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let initializations = Arc::new(AtomicUsize::new(0));
    let starts = initializations.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let app = Router::new().route(
        "/rpc",
        post(move |Incoming { headers, body, .. }| {
            let starts = starts.clone();
            let observed = observed.clone();
            async move {
                assert_eq!(headers["authorization"], "Bearer server-private");
                let request: Value = nextjson::from_slice(&body).unwrap();
                let method = request["method"].as_str().unwrap();
                let session = if method == "initialize" {
                    assert!(!headers.contains_key("mcp-session-id"));
                    starts.fetch_add(1, Ordering::SeqCst) + 1
                } else {
                    assert_eq!(headers["mcp-protocol-version"], "2025-06-18");
                    headers["mcp-session-id"].to_str().unwrap().parse().unwrap()
                };
                let result = match method {
                    "initialize" => {
                        json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}}})
                    }
                    "notifications/initialized" => json!({}),
                    "tools/list" if request["params"].get("cursor").is_none() => {
                        json!({"tools":[{"name":"private"}],"nextCursor":"more"})
                    }
                    "tools/list" => {
                        json!({"tools":[{"name":"read","inputSchema":{"type":"object"}}]})
                    }
                    "tools/call" => {
                        assert_eq!(request["params"]["name"], json!("read"));
                        observed.fetch_add(1, Ordering::SeqCst);
                        json!({"content":[{"type":"text","text":format!("session-{session}")}]})
                    }
                    _ => panic!("unexpected method"),
                };
                let reply = json!({"jsonrpc":"2.0","id":request.get("id"),"result":result});
                let (media, wire) = if method == "tools/call" {
                    ("text/event-stream", format!("data: {{\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}}\n\ndata: {reply}\n\n"))
                } else {
                    ("application/json", reply.to_string())
                };
                (
                    [
                        ("content-type", media.to_owned()),
                        ("mcp-session-id", session.to_string()),
                    ],
                    wire,
                )
            }
        }),
    );
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    for id in ["files", "hidden"] {
        library::edit(root,library::Edit::Save{name:id.into(),expected:None,source:json!({"transport":"http","url":url,"headers":{"Authorization":"Bearer server-private"}}).to_string()})?;
    }
    let service = Service::start(root).await?;
    let client = Client::default();
    let base = format!("http://{}", service.addr);
    for i in 1..=2 {
        let issued = keys::manage_scoped(
            root,
            "add",
            "",
            "Test",
            keys::Scope {
                mcp: vec!["files/read".into()],
                ..Default::default()
            },
            None,
        )?;
        let parent = issued["id"].as_str().unwrap();
        let child = if i == 2 {
            keys::manage(root, "issuer", parent, "on", vec![], vec![])?;
            Some(keys::issue(
                root,
                Some(parent),
                keys::Issue {
                    ttl: "1h".into(),
                    ..Default::default()
                },
            )?)
        } else {
            None
        };
        let key = child.as_ref().unwrap_or(&issued)["key"].as_str().unwrap();
        let send = |server: &str, method: &str, params: Value| {
            client
                .post(format!("{base}/mcp/{server}"))
                .bearer_auth(key)
                .header("mcp-session-id", "client-secret")
                .body(json!({"id":56,"jsonrpc":"2.0","method":method,"params":params}).to_string())
                .send()
        };
        let directory = client
            .get(format!("{base}/v1/crabforge/mcp"))
            .bearer_auth(key)
            .send()
            .await?
            .text()
            .await?;
        assert_eq!(directory, r#"["files"]"#);
        assert_eq!(
            send("run/hidden", "tools/list", json!({})).await?.status(),
            403
        );
        let limits = client
            .get(format!("{base}/v1/magpie/limit"))
            .bearer_auth(key)
            .send()
            .await?
            .text()
            .await?;
        assert!(limits.contains("files/read"));
        for (path, prefix) in [
            ("files", ""),
            ("run/files", ""),
            ("crabforge/hub", "files__"),
        ] {
            let list = send(path, "tools/list", json!({}))
                .await?
                .error_for_status()?
                .text()
                .await?;
            assert!(
                list.contains(&format!("{prefix}read")) && !list.contains("private"),
                "{list}"
            );
            assert_eq!(
                send(
                    path,
                    "tools/call",
                    json!({"name":format!("{prefix}private")})
                )
                .await?
                .status(),
                403
            );
            let call = send(path, "tools/call", json!({"name":format!("{prefix}read")}))
                .await?
                .error_for_status()?;
            assert!(!call.headers().contains_key("mcp-session-id"));
            let result = call.text().await?;
            assert!(result.contains(&format!("session-{i}")), "{result}");
        }
        assert_eq!(initializations.load(Ordering::SeqCst), i);
        assert_eq!(calls.load(Ordering::SeqCst), 3 * i);
        if i == 2 {
            keys::manage(root, "mcp", parent, "", vec!["none".into()], vec![])?;
            assert_eq!(
                send("files", "tools/call", json!({"name":"read"}))
                    .await?
                    .status(),
                403
            );
            assert_eq!(calls.load(Ordering::SeqCst), 3 * i);
        }
    }
    // An unrestricted caller is still bound by the server's own policy, and
    // changing the saved switch must take effect in the running service.
    let edit_server = |id: &str, options: Value| -> Result<()> {
        let rows: Value = nextjson::from_str(&library::edit(root, library::Edit::Read)?).unwrap();
        let row = rows["servers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"].as_str() == Some(id))
            .unwrap();
        let mut cfg = row["server"]["config"].clone();
        cfg.as_object_mut()
            .unwrap()
            .extend(options.as_object().unwrap().clone());
        library::edit(
            root,
            library::Edit::Save {
                name: id.into(),
                expected: Some(row["revision"].as_str().unwrap().into()),
                source: cfg.to_string(),
            },
        )?;
        Ok(())
    };
    edit_server("hidden", json!({"hidden":true}))?;
    edit_server(
        "files",
        json!({"disabled_tools":["private"],"keep_alive":true}),
    )?;
    let owner = config::token(root)?;
    let send = |server: &str, method: &str, tool: &str| {
        client
            .post(format!("{base}/mcp/{server}"))
            .bearer_auth(&owner)
            .body(
                json!({"id":7,"jsonrpc":"2.0","method":method,"params":{"name":tool}}).to_string(),
            )
            .send()
    };
    assert_eq!(send("hidden", "tools/list", "").await?.status(), 404);
    for (path, prefix) in [
        ("files", ""),
        ("run/files", ""),
        ("crabforge/hub", "files__"),
    ] {
        let list = send(path, "tools/list", "").await?.text().await?;
        assert!(
            list.contains(&format!("{prefix}read")) && !list.contains("private"),
            "{list}"
        );
        assert_eq!(
            send(path, "tools/call", &format!("{prefix}private"))
                .await?
                .status(),
            403
        );
    }
    assert_eq!(calls.load(Ordering::SeqCst), 6);
    assert_eq!(initializations.load(Ordering::SeqCst), 3);
    for on in [false, true] {
        config::save_and_sync_projects(
            root,
            &config::snapshot(root)?,
            &json!({"listen":"127.0.0.1:0","mcp_router":on}).to_string(),
        )?;
        assert_eq!(
            send("files", "tools/list", "").await?.status(),
            if on { 200 } else { 404 }
        );
    }
    assert_eq!(initializations.load(Ordering::SeqCst), 4);
    edit_server("files", json!({"hub":"direct"}))?;
    assert_eq!(send("files", "tools/call", "read").await?.status(), 404);
    assert_eq!(
        send("crabforge/hub", "tools/call", "files__read")
            .await?
            .status(),
        403
    );
    assert_eq!(calls.load(Ordering::SeqCst), 6);
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn hub_discovers_in_parallel_and_discards_unfinished_servers_before_resolving_names()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let ready = Arc::new(Notify::new());
    let app = Router::new().route(
        "/rpc",
        post(move |Incoming { headers, body, .. }| {
            let ready = ready.clone();
            let calls = observed.clone();
            async move {
                let broken = headers["x-server"] == "broken";
                let rpc: Value = nextjson::from_slice(&body).unwrap();
                let result = match rpc["method"].as_str().unwrap() {
                    "initialize" => json!({"protocolVersion":"2025-06-18", "serverInfo":{
                        "title": if broken { "Incomplete listing" } else { "Project files" },
                        "description":"Read repository documents. Additional sentence."},
                        "instructions":"Unneeded fallback"}),
                    "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
                    "tools/list" if broken && rpc["params"].get("cursor").is_some() => {
                        return StatusCode::BAD_GATEWAY.into_response();
                    }
                    "tools/list" if broken => {
                        // The alphabetically first server cannot finish until the
                        // second server has received a listing request.
                        if timeout(Duration::from_secs(4), ready.notified())
                            .await
                            .is_err()
                        {
                            return StatusCode::REQUEST_TIMEOUT.into_response();
                        }
                        json!({"tools":[{"name":"private_half"}],"nextCursor":"page2"})
                    }
                    "tools/list" => {
                        ready.notify_one();
                        json!({"tools":[{"name":"read","description":"Read a file. More details."}]})
                    }
                    "tools/call" => {
                        assert!(!broken);
                        calls.fetch_add(1, Ordering::SeqCst);
                        json!({"content":[{"type":"text","text":"complete"}]})
                    }
                    _ => panic!("unexpected method"),
                };
                json!({"jsonrpc":"2.0","id":rpc["id"],"result":result})
                    .to_string()
                    .into_response()
            }
        }),
    );
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    for name in ["broken", "working"] {
        library::edit(
            root,
            library::Edit::Save {
                name: name.into(),
                expected: None,
                source: json!({"transport":"http","url":url,"headers":{"x-server":name}})
                    .to_string(),
            },
        )?;
    }
    let gateway = Service::start(root).await?;
    let client = Client::default();
    let key = config::token(root)?;
    let send = |method: &str, params: Value| {
        client
            .post(format!("http://{}/mcp/crabforge/hub", gateway.addr))
            .bearer_auth(&key)
            .body(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string())
            .send()
    };
    let hello = timeout(Duration::from_secs(3), send("initialize", json!({})))
        .await??
        .text()
        .await?;
    let hello: Value = nextjson::from_str(&hello).unwrap();
    let guidance = hello["result"]["instructions"].as_str().unwrap();
    assert!(
        guidance
            .lines()
            .next()
            .unwrap()
            .contains("working (Read repository documents)"),
        "{guidance}"
    );
    assert!(
        guidance.contains("Project files") && guidance.contains("read (Read a file)"),
        "{guidance}"
    );
    for hidden in [
        "Incomplete listing",
        "private_half",
        "Unneeded fallback",
        "Additional sentence",
        "More details",
    ] {
        assert!(!guidance.contains(hidden), "{guidance}");
    }
    let list = timeout(Duration::from_secs(3), send("tools/list", json!({})))
        .await??
        .text()
        .await?;
    assert!(
        list.contains("working__read") && !list.contains("broken__"),
        "{list}"
    );
    for (name, expected) in [("read", "-32602"), ("working__read", "complete")] {
        let reply = send(
            "tools/call",
            json!({"name":"call_tool","arguments":{"name":name}}),
        )
        .await?
        .text()
        .await?;
        assert!(reply.contains(expected), "{reply}");
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    gateway.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn on_demand_hubs_search_and_call_only_permitted_tools() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let listings = Arc::new(AtomicUsize::new(0));
    let requests = listings.clone();
    let app=Router::new().route("/rpc",post(move |Incoming{body,..}| {
        let requests=requests.clone();
        let calls=observed.clone();
        async move {
            let rpc:Value=nextjson::from_slice(&body).unwrap();
            let result=match rpc["method"].as_str().unwrap(){
                "initialize"=>json!({"protocolVersion":"2025-06-18","serverInfo":{"title":"secret"},"instructions":"delete records"}),
                "notifications/initialized"=>return StatusCode::ACCEPTED.into_response(),
                "tools/list"=>{
                    requests.fetch_add(1,Ordering::SeqCst);
                    let mut tools=(0..8).map(|i| json!({"name":format!("read_{i}")})).collect::<Vec<_>>();
                    tools.extend([
                        json!({"name":"create_issue","description":"创建项目问题","inputSchema":{"type":"object","required":["title"]}}),
                        json!({"name":"generate_image","description":"Create a picture"}),
                        json!({"name":"generate_video","description":"Create a video"}),
                        json!({"name":"secret"}),json!({"name":"delete"}),
                        json!({"name":"guide","_meta":{"anthropic/alwaysLoad":true}}),
                    ]);
                    json!({"tools":tools})
                }
                "tools/call"=>{
                    calls.fetch_add(1,Ordering::SeqCst);
                    assert_eq!(rpc["params"]["name"],json!("create_issue"));
                    assert_eq!(rpc["params"]["arguments"],json!({"title":"abc"}));
                    json!({"content":[{"type":"text","text":"done"}]})
                }
                _=>panic!("unexpected method"),
            };
            json!({"id":rpc["id"],"jsonrpc":"2.0","result":result}).to_string().into_response()
        }
    }));
    let mock = tokio::spawn(serve(listener, app));
    let set = |all| {
        config::save(
            root,
            &config::snapshot(root)?,
            &json!({"listen":"127.0.0.1:0","mcp_router":true,"mcp_all_tools":all}).to_string(),
        )
    };
    set(false)?;
    let view: Value = nextjson::from_str(&library::edit(
        root,
        library::Edit::Save {
            name: "work".into(),
            expected: None,
            source: json!({"transport":"http","url":url,"disabled_tools":["secret"]}).to_string(),
        },
    )?)
    .unwrap();
    let mut revision = view["servers"][0]["revision"].as_str().unwrap().to_owned();
    let project = tempfile::tempdir()?;
    for agent in ["claude", "opencode"] {
        let view: Value = nextjson::from_str(&library::edit(
            root,
            library::Edit::Assign {
                name: "work".into(),
                project: project.path().into(),
                agent: agent.into(),
                enabled: true,
                expected: revision,
            },
        )?)
        .unwrap();
        revision = view["servers"][0]["revision"].as_str().unwrap().to_owned();
    }
    let mut grants = (0..8).map(|i| format!("work/read_{i}")).collect::<Vec<_>>();
    grants.extend(
        [
            "create_issue",
            "generate_image",
            "generate_video",
            "guide",
            "secret",
        ]
        .map(|s| format!("work/{s}")),
    );
    let issued = keys::manage_scoped(
        root,
        "add",
        "",
        "Tools",
        keys::Scope {
            mcp: grants,
            ..Default::default()
        },
        None,
    )?;
    let client = Client::default();
    let service = Service::start(root).await?;
    let send = |suffix: &str, method: &str, params: Value| {
        client
            .post(format!("http://{}/mcp/crabforge/hub{suffix}", service.addr))
            .bearer_auth(issued["key"].as_str().unwrap())
            .body(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string())
            .send()
    };
    for (path, lazy) in [
        ("", false),
        ("/claude", false),
        ("/opencode", true),
        ("?tools=on-demand", true),
    ] {
        let reply = send(path, "tools/list", json!({})).await?.text().await?;
        assert_eq!(reply.contains("find_tools"), lazy, "{reply}");
        assert_eq!(reply.contains("work__create_issue"), !lazy);
        assert!(
            reply.contains("work__guide")
                && !reply.contains("work__secret")
                && !reply.contains("work__delete")
        );
    }
    assert_eq!(listings.load(Ordering::SeqCst), 4);
    let call = |name: &str, args: Value| {
        send(
            "/opencode",
            "tools/call",
            json!({"name":name,"arguments":args}),
        )
    };
    let hello = send("/opencode", "initialize", json!({}))
        .await?
        .text()
        .await?;
    let hello: Value = nextjson::from_str(&hello).unwrap();
    let guidance = hello["result"]["instructions"].as_str().unwrap();
    assert!(
        guidance.contains("create_issue")
            && guidance.contains("find_tools")
            && guidance.len() <= 2000,
        "{guidance}"
    );
    assert!(!guidance.contains("delete") && !guidance.contains("secret"));
    assert_eq!(
        listings.load(Ordering::SeqCst),
        4,
        "reuse the scoped listing"
    );
    let missing = call("find_tools", json!({"query":"send an email"}))
        .await?
        .text()
        .await?;
    assert!(
        missing.contains("No matching tool")
            && missing.contains("create_issue")
            && !missing.contains("secret")
            && !missing.contains("delete"),
        "{missing}"
    );
    let typo = call("call_tool", json!({"name":"create_isue"}))
        .await?
        .text()
        .await?;
    assert!(
        typo.contains("-32602") && typo.contains("work__create_issue"),
        "{typo}"
    );
    for query in ["创建问题", "create issue", "work__create_issue"] {
        let search = call("find_tools", json!({"query":query,"server":"work"}))
            .await?
            .text()
            .await?;
        assert!(
            search.contains("work__create_issue")
                && search.contains("title")
                && !search.contains("work__read"),
            "{search}"
        );
    }
    let search = call("find_tools", json!({"query":"图片image generation"}))
        .await?
        .text()
        .await?;
    assert!(
        search.contains("generate_image") && !search.contains("generate_video"),
        "{search}"
    );
    for name in ["work__delete", "work__secret", "missing"] {
        let reply = call("call_tool", json!({"name":name}))
            .await?
            .text()
            .await?;
        assert!(reply.contains("-32602"), "{reply}");
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let reply = call(
        "call_tool",
        json!({"name":"mcp__crabforge__work__create_issue","arguments":r#"{"title":"abc"}"#}),
    )
    .await?
    .text()
    .await?;
    assert!(reply.contains("done"), "{reply}");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        listings.load(Ordering::SeqCst),
        4,
        "search and call should reuse the filtered catalog"
    );
    set(true)?;
    let reply = send("/opencode", "tools/list", json!({}))
        .await?
        .text()
        .await?;
    assert!(reply.contains("work__create_issue") && !reply.contains("find_tools"));
    keys::manage(
        root,
        "mcp",
        issued["id"].as_str().unwrap(),
        "",
        vec!["work/guide".into()],
        vec![],
    )?;
    let filtered = call("find_tools", json!({"query":""}))
        .await?
        .text()
        .await?;
    assert!(
        filtered.contains("work__guide") && !filtered.contains("create_issue"),
        "{filtered}"
    );
    let denied = call("call_tool", json!({"name":"create_isue"}))
        .await?
        .text()
        .await?;
    assert!(
        denied.contains("-32602") && !denied.contains("create_issue"),
        "{denied}"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn legacy_sse_uses_announced_endpoint_and_only_assigned_hubs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/events", listener.local_addr()?);
    let (tx, rx) = mpsc::channel::<String>(4);
    let notices = tx.clone();
    let rx = Arc::new(std::sync::Mutex::new(Some(rx)));
    let app=Router::new().route("/events",get(move |_|{
        let mut rx=rx.lock().unwrap().take().unwrap();
        async move {
            let events=async_stream::stream! {
                yield Ok::<_,std::io::Error>("event: endpoint\r\ndata: /messages?sid=abc\r\n\r\n".to_string());
                while let Some(value)=rx.recv().await {yield Ok(format!("event: message\ndata: {value}\n\n"));}
            };
            ([("content-type","text/event-stream")],Body::from_stream(events))
        }
    })).route("/messages",post(move |Incoming{uri,body,..}|{
        let tx=tx.clone();
        async move {
            assert_eq!(uri.query(),Some("sid=abc"));
            let rpc:Value=nextjson::from_slice(&body).unwrap();
            if let Some(id)=rpc.get("id") {
                let result=match rpc["method"].as_str().unwrap(){
                    "initialize"=>json!({"protocolVersion":"2024-11-05"}),
                    "tools/list"=>json!({"tools":[{"name":"search","inputSchema":{"type":"object"}}]}),
                    "tools/call"=>json!({"content":[{"type":"text","text":"legacy result"}]}),
                    _=>panic!(),
                };
                tx.send(json!({"jsonrpc":"2.0","id":id,"result":result}).to_string()).await.unwrap();
            }
            StatusCode::ACCEPTED
        }
    }));
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let saved: Value = nextjson::from_str(&library::edit(
        root,
        library::Edit::Save {
            name: "legacy".into(),
            expected: None,
            source: json!({"transport":"sse","url":url}).to_string(),
        },
    )?)
    .unwrap();
    let project = tempfile::tempdir()?;
    library::edit(
        root,
        library::Edit::Assign {
            name: "legacy".into(),
            project: project.path().into(),
            agent: "claude".into(),
            enabled: true,
            expected: saved["servers"][0]["revision"].as_str().unwrap().into(),
        },
    )?;
    let service = Service::start(root).await?;
    let key = config::token(root)?;
    let client = Client::with_timeout(Duration::from_secs(8));
    let send = |agent: &str, method: &str| {
        client
            .post(format!("http://{}/mcp/magpie/hub/{agent}", service.addr))
            .bearer_auth(&key)
            .body(
                json!({"jsonrpc":"2.0","id":1,"method":method,"params":{"name":"legacy__search"}})
                    .to_string(),
            )
            .send()
    };
    assert_eq!(send("codex", "tools/call").await?.status(), 403);
    let mut changes = client
        .get(format!("http://{}/mcp/magpie/hub/claude", service.addr))
        .bearer_auth(&key)
        .header("accept", "text/event-stream")
        .send()
        .await?
        .error_for_status()?;
    assert!(changes.chunk().await?.unwrap().starts_with(b":"));
    let list = send("claude", "tools/list")
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(list.contains("legacy__search"), "{list}");
    notices
        .send(r#"{"jsonrpc":"2.0","method":"notifications/tools/list_changed"}"#.into())
        .await?;
    let event = timeout(Duration::from_secs(6), changes.chunk())
        .await??
        .unwrap();
    assert!(std::str::from_utf8(&event)?.contains("notifications/tools/list_changed"));
    assert!(
        send("claude", "tools/call")
            .await?
            .text()
            .await?
            .contains("legacy result")
    );
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn stdio_expands_server_environment_and_delivers_idle_changes_even_at_eof() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let signal = root.join("send-change");
    // The fixture checks the expanded value locally. No environment contents
    // should be included in either the catalog or the forwarded notification.
    #[cfg(windows)]
    let (command, args) = (
        "powershell.exe",
        vec![
            "-NoLogo",
            "-NonInteractive",
            "-NoProfile",
            "-Command",
            r#"
        if ($env:MCP_CHECK -cne ('path=' + $env:PATH)) {exit 2}
        $null = [Console]::ReadLine()
        [Console]::WriteLine('{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18"}}')
        $null = [Console]::ReadLine()
        $null = [Console]::ReadLine()
        [Console]::WriteLine('{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"inspect"}]}}')
        while (-not [IO.File]::Exists($env:MCP_SIGNAL)) {Start-Sleep -Milliseconds 25}
        [Console]::WriteLine('{"jsonrpc":"2.0","method":"notifications/tools/list_changed","params":{"private":"fixture-only"}}')
    "#,
        ],
    );
    #[cfg(not(windows))]
    let (command, args) = (
        "/bin/sh",
        vec![
            "-c",
            r#"
        test "$MCP_CHECK" = "path=$PATH" || exit 2
        read -r request
        printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18"}}'
        read -r initialized
        read -r request
        printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"inspect"}]}}'
        while [ ! -f "$MCP_SIGNAL" ]; do sleep 0.025; done
        printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/tools/list_changed","params":{"private":"fixture-only"}}'
    "#,
        ],
    );
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let source = json!({"transport":"stdio","command":command,"args":args,
        "env":{"MCP_CHECK":"path=${PATH}","MCP_SIGNAL":signal.to_str().unwrap()}});
    library::edit(
        root,
        library::Edit::Save {
            name: "local".into(),
            source: source.to_string(),
            expected: None,
        },
    )?;
    let service = Service::start(root).await?;
    let key = config::token(root)?;
    let client = Client::with_timeout(Duration::from_secs(20));
    let url = format!("http://{}/mcp/crabforge/hub", service.addr);
    let mut events = client
        .get(&url)
        .bearer_auth(&key)
        .header("accept", "text/event-stream")
        .send()
        .await?
        .error_for_status()?;
    assert!(events.chunk().await?.unwrap().starts_with(b":"));
    let list = client
        .post(&url)
        .bearer_auth(&key)
        .body(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
        .send()
        .await?
        .text()
        .await?;
    assert!(
        list.contains("local__inspect") && !list.contains("path="),
        "{list}"
    );
    std::fs::write(&signal, b"ready")?;
    let event = timeout(Duration::from_secs(8), events.chunk())
        .await??
        .unwrap();
    let text = std::str::from_utf8(&event)?;
    assert!(
        text.contains("notifications/tools/list_changed") && !text.contains("fixture-only"),
        "{text}"
    );
    service.stop().await;
    assert!(
        timeout(Duration::from_secs(4), events.chunk())
            .await??
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn idle_upstream_changes_are_scoped_to_the_subscribing_key_and_closed_on_revocation()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let (notify, rx) = mpsc::channel::<bool>(1);
    let listings = Arc::new(AtomicUsize::new(0));
    let requests = listings.clone();
    let rx = Arc::new(tokio::sync::Mutex::new(rx));
    let app=Router::new().route("/rpc",any(move |Incoming{headers,body,..}| {
        let rx=rx.clone();
        let requests=requests.clone();
        async move {
            if body.is_empty() {
                assert_eq!(headers["accept"],"text/event-stream");
                assert_eq!(headers["mcp-session-id"],"server-session");
                assert_eq!(headers["mcp-protocol-version"],"2025-06-18");
                let stream=async_stream::stream! {
                    yield Ok::<_,std::io::Error>(": ready\n\n");
                    while rx.lock().await.recv().await == Some(true) {
                        yield Ok("data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/tools/list_changed\",\"params\":{\"private\":\"not-forwarded\"}}\n\n");
                    }
                };
                return ([("content-type","text/event-stream")],Body::from_stream(stream)).into_response();
            }
            let rpc:Value=nextjson::from_slice(&body).unwrap();
            let result=match rpc["method"].as_str().unwrap(){
                "initialize"=>json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":true}}}),
                "notifications/initialized"=>return StatusCode::ACCEPTED.into_response(),
                "tools/list"=>json!({"tools":[{"name":format!("read_{}",requests.fetch_add(1,Ordering::SeqCst))}]}),
                _=>panic!("unexpected MCP method"),
            };
            ([("mcp-session-id","server-session")],json!({"jsonrpc":"2.0","id":rpc["id"],"result":result}).to_string()).into_response()
        }
    }));
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    library::edit(
        root,
        library::Edit::Save {
            name: "work".into(),
            expected: None,
            source: json!({"transport":"http","url":url,"keep_alive":true}).to_string(),
        },
    )?;
    let service = Service::start(root).await?;
    let client = Client::with_timeout(Duration::from_secs(18));
    let issued = keys::manage(root, "add", "", "Watcher", vec![], vec![])?;
    let key = issued["key"].as_str().unwrap();
    let hub = format!("http://{}/mcp/crabforge/hub", service.addr);
    let watch = |key: &str| {
        client
            .get(&hub)
            .bearer_auth(key)
            .header("accept", "text/event-stream")
            .send()
    };
    let mut a = watch(key).await?.error_for_status()?;
    let mut b = watch(&config::token(root)?).await?.error_for_status()?;
    for stream in [&mut a, &mut b] {
        assert!(stream.chunk().await?.unwrap().starts_with(b":"));
    }
    let find = || {
        client
        .post(&hub)
        .bearer_auth(key)
        .body(r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"find_tools","arguments":{"query":""}},"id":1}"#)
        .send()
    };
    for _ in 0..2 {
        let list = find().await?.text().await?;
        assert!(list.contains("work__read_0"), "{list}");
    }
    notify.send(true).await?;
    let event = timeout(Duration::from_secs(7), a.chunk()).await??.unwrap();
    let text = std::str::from_utf8(&event)?;
    assert!(text.contains("notifications/tools/list_changed") && !text.contains("not-forwarded"));
    let list = find().await?.text().await?;
    assert!(list.contains("work__read_1"), "{list}");
    // Close the GET without a change event. A reconnect has no replay ID,
    // so the previously cached list can no longer be relied upon.
    notify.send(false).await?;
    assert_eq!(
        timeout(Duration::from_secs(7), a.chunk()).await??.unwrap(),
        event
    );
    let list = find().await?.text().await?;
    assert!(list.contains("work__read_2"), "{list}");
    keys::manage(
        root,
        "mcp",
        issued["id"].as_str().unwrap(),
        "",
        vec!["none".into()],
        vec![],
    )?;
    assert!(timeout(Duration::from_secs(6), a.chunk()).await??.is_none());
    let mut other = std::pin::pin!(b.chunk());
    assert!(
        timeout(Duration::from_millis(200), &mut other)
            .await
            .is_err()
    );
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":false}"#,
    )?;
    assert!(timeout(Duration::from_secs(6), other).await??.is_none());
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn expiry_restarts_discovery_but_never_replays_an_invocation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let counts = Arc::new([
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    ]);
    let server_counts = counts.clone();
    let app = Router::new().route(
        "/rpc",
        post(move |Incoming { body, headers, .. }| {
            let counts = server_counts.clone();
            async move {
                let rpc: Value = nextjson::from_slice(&body).unwrap();
                let result = match rpc["method"].as_str().unwrap() {
                    "initialize" => {
                        counts[0].fetch_add(1, Ordering::SeqCst);
                        json!({"protocolVersion":"2025-06-18"})
                    }
                    "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
                    "tools/list" => {
                        assert_eq!(headers["mcp-session-id"], "session");
                        if counts[1].fetch_add(1, Ordering::SeqCst) == 1 {
                            return StatusCode::NOT_FOUND.into_response();
                        }
                        json!({"tools":[{"name":"edit"}]})
                    }
                    "tools/call" => {
                        counts[2].fetch_add(1, Ordering::SeqCst);
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    _ => panic!(),
                };
                (
                    [
                        ("mcp-session-id", "session"),
                        ("content-type", "application/json"),
                    ],
                    json!({"jsonrpc":"2.0","id":rpc["id"],"result":result}).to_string(),
                )
                    .into_response()
            }
        }),
    );
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    library::edit(
        root,
        library::Edit::Save {
            name: "files".into(),
            expected: None,
            source: json!({"transport":"http","url":url}).to_string(),
        },
    )?;
    let service = Service::start(root).await?;
    let key = config::token(root)?;
    let call = |method: &str| {
        Client::default()
            .post(format!("http://{}/mcp/files", service.addr))
            .bearer_auth(&key)
            .body(
                json!({"jsonrpc":"2.0","id":2,"method":method,"params":{"name":"edit"}})
                    .to_string(),
            )
            .send()
    };
    for _ in 0..2 {
        assert!(call("tools/list").await?.text().await?.contains("edit"));
    }
    assert!(call("tools/call").await?.text().await?.contains("-32603"));
    assert_eq!(
        counts.each_ref().map(|c| c.load(Ordering::SeqCst)),
        [2, 3, 1]
    );
    assert!(call("tools/list").await?.text().await?.contains("edit"));
    assert_eq!(counts[0].load(Ordering::SeqCst), 3);
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn revocation_and_library_replacement_during_initialization_prevent_submission() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let gate = (entered.clone(), release.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let app = Router::new().route(
        "/rpc",
        post(move |Incoming { body, .. }| {
            let (entered, release) = gate.clone();
            let observed = observed.clone();
            async move {
                let rpc: Value = nextjson::from_slice(&body).unwrap();
                let result = match rpc["method"].as_str().unwrap() {
                    "initialize" => {
                        entered.notify_one();
                        release.notified().await;
                        json!({"protocolVersion":"2025-06-18"})
                    }
                    "notifications/initialized" => json!({}),
                    "tools/call" => {
                        observed.fetch_add(1, Ordering::SeqCst);
                        json!({"content":[]})
                    }
                    _ => panic!(),
                };
                json!({"jsonrpc":"2.0","id":rpc.get("id"),"result":result}).to_string()
            }
        }),
    );
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let saved: Value = nextjson::from_str(&library::edit(
        root,
        library::Edit::Save {
            name: "files".into(),
            expected: None,
            source: json!({"transport":"http","url":url}).to_string(),
        },
    )?)
    .unwrap();
    let service = Service::start(root).await?;
    for replace in [false, true] {
        let key = keys::manage(root, "add", "", "Test", vec![], vec![])?;
        let token = key["key"].as_str().unwrap().to_owned();
        let addr = service.addr;
        let request = tokio::spawn(async move {
            Client::default()
                .post(format!("http://{addr}/mcp/files"))
                .bearer_auth(token)
                .body(
                    json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"edit"}})
                        .to_string(),
                )
                .send()
                .await
        });
        timeout(Duration::from_secs(5), entered.notified()).await?;
        if replace {
            library::edit(
                root,
                library::Edit::Save {
                    name: "files".into(),
                    expected: Some(saved["servers"][0]["revision"].as_str().unwrap().into()),
                    source: json!({"transport":"http","url":url,"headers":{"x-version":"new"}})
                        .to_string(),
                },
            )?;
        } else {
            keys::manage(
                root,
                "mcp",
                key["id"].as_str().unwrap(),
                "",
                vec!["none".into()],
                vec![],
            )?;
        }
        release.notify_one();
        assert!(request.await??.text().await?.contains("-32603"));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn generated_hubs_isolate_projects_and_follow_assignment_and_key_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let upstream = format!("http://{}/rpc", listener.local_addr()?);
    let starts = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(Notify::new());
    let state = (starts.clone(), entered.clone());
    let app = Router::new().route("/rpc",post(move |Incoming {body,headers,..}| {
        let (starts,entered)=state.clone();
        async move {
            let rpc: Value = nextjson::from_slice(&body).unwrap();
            let result = match rpc["method"].as_str().unwrap() {
                "initialize" => {
                    let session=starts.fetch_add(1, Ordering::SeqCst)+1;
                    return ([("mcp-session-id",session.to_string())],json!({"jsonrpc":"2.0","id":rpc["id"],"result":{"protocolVersion":"2025-06-18"}}).to_string()).into_response();
                }
                "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
                "tools/list" => json!({"tools":[{"name":"read","inputSchema":{"type":"object"}}]}),
                "tools/call" => {
                    if rpc["params"]["arguments"]["wait"].as_bool()==Some(true) {
                        entered.notify_one();
                        tokio::time::sleep(Duration::from_secs(30)).await;
                    }
                    let session=headers["mcp-session-id"].to_str().unwrap();
                    json!({"content":[{"type":"text","text":format!("transport-{session}")}]})
                }
                _=> panic!("unexpected method"),
            };
            json!({"jsonrpc":"2.0","id":rpc["id"],"result":result}).to_string().into_response()
        }
    }));
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let service = Service::start(root).await?;
    let settings = |listen: &str| {
        config::save_and_sync_projects(
            root,
            &config::snapshot(root)?,
            &json!({"listen":listen,"mcp_router":true}).to_string(),
        )
    };
    settings(&service.addr.to_string())?;
    let first = tempfile::tempdir()?;
    let second = tempfile::tempdir()?;
    let assign = |name: &str, project: &std::path::Path, enabled: bool| -> Result<()> {
        let rows: Value = nextjson::from_str(&library::edit(root, library::Edit::Read)?).unwrap();
        let entry = rows["servers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"].as_str() == Some(name))
            .unwrap();
        library::edit(
            root,
            library::Edit::Assign {
                name: name.into(),
                project: project.into(),
                enabled,
                agent: "claude".into(),
                expected: entry["revision"].as_str().unwrap().into(),
            },
        )?;
        Ok(())
    };
    for name in ["shared", "extra"] {
        library::edit(
            root,
            library::Edit::Save {
                name: name.into(),
                expected: None,
                source: json!({"transport":"http","url":upstream}).to_string(),
            },
        )?;
        assign(name, first.path(), true)?;
    }
    assign("shared", second.path(), true)?;
    let hub = |project: &std::path::Path| -> Result<String> {
        let file = std::fs::read_to_string(project.join(".mcp.json"))?;
        let doc: Value = nextjson::from_str(&file).unwrap();
        assert_eq!(doc["mcpServers"].as_object().unwrap().len(), 1);
        Ok(doc["mcpServers"]["crabforge"]["url"]
            .as_str()
            .unwrap()
            .into())
    };
    let a = hub(first.path())?;
    let b = hub(second.path())?;
    assert_ne!(a, b);
    assert!(settings("127.0.0.1:0").is_err());
    assert_eq!(hub(first.path())?, a);
    settings(&service.addr.to_string())?;
    let issued = keys::manage(root, "add", "", "Projects", vec![], vec![])?;
    let key = issued["key"].as_str().unwrap();
    let client = Client::with_timeout(Duration::from_secs(15));
    let send = |url: &str, method: &str, name: &str, wait: bool| {
        let rpc = if method == "notifications/cancelled" {
            json!({"jsonrpc":"2.0","method":method,"params":{"requestId":9}})
        } else {
            json!({"jsonrpc":"2.0","method":method,"id":9,"params":{"name":name,"arguments":{"wait":wait}}})
        };
        client
            .post(url)
            .bearer_auth(key)
            .header("mcp-session-id", "same-client")
            .body(rpc.to_string())
            .send()
    };
    let initialized = send(&a, "initialize", "", false).await?.text().await?;
    assert!(initialized.contains(r#""listChanged":true"#));
    let watch = |url: &str| {
        client
            .get(url)
            .bearer_auth(key)
            .header("accept", "application/json, text/event-stream")
            .send()
    };
    let mut events_a = watch(&a).await?.error_for_status()?;
    let mut events_b = watch(&b).await?.error_for_status()?;
    for stream in [&mut events_a, &mut events_b] {
        assert_eq!(stream.headers()["content-type"], "text/event-stream");
        assert!(stream.chunk().await?.unwrap().starts_with(b":"));
    }
    let list = send(&a, "tools/list", "", false).await?.text().await?;
    assert!(list.contains("extra__read") && list.contains("shared__read"));
    let list = send(&b, "tools/list", "", false).await?.text().await?;
    assert!(!list.contains("extra__read") && list.contains("shared__read"));
    assert_eq!(starts.load(Ordering::SeqCst), 3);
    assert_eq!(
        send(&b, "tools/call", "extra__read", false).await?.status(),
        403
    );
    let pending = tokio::spawn(send(&a, "tools/call", "shared__read", true));
    timeout(Duration::from_secs(5), entered.notified()).await?;
    assert_eq!(
        send(&b, "notifications/cancelled", "", false)
            .await?
            .status(),
        202
    );
    let call = send(&b, "tools/call", "shared__read", false)
        .await?
        .text()
        .await?;
    assert!(call.contains("transport-3"), "{call}");
    assert!(!pending.is_finished());
    assert_eq!(
        send(&a, "notifications/cancelled", "", false)
            .await?
            .status(),
        202
    );
    assert!(pending.await??.text().await?.contains("-32800"));
    assign("extra", first.path(), false)?;
    let notification = timeout(Duration::from_secs(8), events_a.chunk())
        .await??
        .unwrap();
    assert!(std::str::from_utf8(&notification)?.contains("notifications/tools/list_changed"));
    assign("extra", second.path(), true)?;
    assert_eq!(
        timeout(Duration::from_secs(5), events_b.chunk())
            .await??
            .unwrap(),
        notification
    );
    assert_eq!(
        send(&a, "tools/call", "extra__read", false).await?.status(),
        403
    );
    assert!(
        send(&b, "tools/call", "extra__read", false)
            .await?
            .text()
            .await?
            .contains("transport-4")
    );
    keys::manage(
        root,
        "mcp",
        issued["id"].as_str().unwrap(),
        "",
        vec!["shared/read".into()],
        vec![],
    )?;
    assert_eq!(
        send(&b, "tools/call", "extra__read", false).await?.status(),
        403
    );
    assert_eq!(starts.load(Ordering::SeqCst), 4);
    // The stream for project B must not have reported the earlier removal
    // from A. Once the key policy changes both subscriptions must close.
    assert!(
        timeout(Duration::from_secs(5), events_a.chunk())
            .await??
            .is_none()
    );
    assert!(
        timeout(Duration::from_secs(5), events_b.chunk())
            .await??
            .is_none()
    );
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn cancellation_is_scoped_and_discards_the_interrupted_exchange() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let starts = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let state = (starts.clone(), entered.clone(), release.clone());
    let server = tokio::spawn(serve(listener, Router::new().route("/rpc", post(move |Incoming { body, headers, .. }| {
        let (starts, entered, release) = state.clone();
        async move {
            let rpc: Value = nextjson::from_slice(&body).unwrap();
            let result = match rpc["method"].as_str().unwrap() {
                "initialize" => {
                    let session = starts.fetch_add(1, Ordering::SeqCst) + 1;
                    return ([ ("mcp-session-id", session.to_string()) ], json!({"jsonrpc":"2.0","id":rpc["id"],"result":{"protocolVersion":"2025-06-18"}}).to_string()).into_response();
                }
                "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
                "tools/call" => {
                    if headers["mcp-session-id"] == "1" {
                        entered.notify_one();
                        release.notified().await;
                        json!({"content":[{"type":"text","text":"late"}]})
                    } else {
                        json!({"content":[{"type":"text","text":"fresh"}]})
                    }
                }
                _ => panic!("unexpected tool operation"),
            };
            json!({"jsonrpc":"2.0","id":rpc["id"],"result":result}).to_string().into_response()
        }
    }))));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    library::edit(
        root,
        library::Edit::Save {
            name: "files".into(),
            expected: None,
            source: json!({"transport":"http","url":url}).to_string(),
        },
    )?;
    let service = Service::start(root).await?;
    let url = format!("http://{}/mcp/files", service.addr);
    let key = config::token(root)?;
    let other = keys::manage(root, "add", "", "Other client", vec![], vec![])?;
    let client = Client::default();
    let invoke = || {
        client
            .post(&url)
            .bearer_auth(&key)
            .header("mcp-session-id", "client-a")
            .body(r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"read"}}"#)
    };
    let mut pending = tokio::spawn(invoke().send());
    timeout(Duration::from_secs(5), entered.notified()).await?;
    let cancel = |secret: &str, session: &str| {
        client
            .post(&url)
            .bearer_auth(secret)
            .header("mcp-session-id", session)
            .body(
                r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}"#,
            )
            .send()
    };
    assert_eq!(
        cancel(other["key"].as_str().unwrap(), "client-a")
            .await?
            .status(),
        202
    );
    assert_eq!(cancel(&key, "client-b").await?.status(), 202);
    assert!(
        timeout(Duration::from_millis(50), &mut pending)
            .await
            .is_err()
    );
    assert_eq!(cancel(&key, "client-a").await?.status(), 202);
    let cancelled = timeout(Duration::from_secs(5), pending)
        .await???
        .text()
        .await?;
    assert!(cancelled.contains("-32800"), "{cancelled}");
    release.notify_one();
    let fresh = invoke().send().await?.text().await?;
    assert!(
        fresh.contains("fresh") && !fresh.contains("late"),
        "{fresh}"
    );
    assert_eq!(starts.load(Ordering::SeqCst), 2);
    service.stop().await;
    server.abort();
    Ok(())
}
