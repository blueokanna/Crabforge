//! Exercise HTTP ingress, protocol conversion and thread reuse together.
//! Only this test process handles the child App Server's stdio.
use super::*;
use crabforge_core::catalog;
use std::io::BufRead;

pub(super) fn app_server() -> Result<()> {
    for variable in ["OPENAI_API_KEY", "OPENAI_BASE_URL", "CRABFORGE_CODEX"] {
        ensure!(env::var_os(variable).is_none(), "unexpected {variable}");
    }
    let mut threads = std::collections::BTreeMap::new();
    for line in std::io::stdin().lock().lines() {
        let frame: Value = nextjson::from_str(&line?).map_err(anyhow::Error::msg)?;
        let params = frame.get("params").unwrap_or(&Value::Null);
        let result = match frame["method"].as_str().unwrap() {
            "initialize" => json!({}),
            "initialized" => continue,
            "accountSession/list" => {
                assert_eq!(params["refreshWorkspaceMetadata"], json!(false));
                let home = std::path::PathBuf::from(env::var_os("CODEX_HOME").unwrap());
                let account = fs::read_to_string(home.join("fixture-account"))?;
                if matches!(account.as_str(), "key" | "legacy@example.org") {
                    println!(
                        "{}",
                        json!({"id":frame["id"],"error":{"code":-32601,"message":"unknown method"}})
                    );
                    continue;
                }
                let failure = match account.as_str() {
                    "session-error" => Some((-32603, "lookup failed")),
                    "invalid-request" => Some((-32600, "invalid request")),
                    "old-cli@example.org" => {
                        Some((-32600, "unknown variant `accountSession/list`"))
                    }
                    _ => None,
                };
                if let Some((code, message)) = failure {
                    println!(
                        "{}",
                        json!({"id":frame["id"],"error":{"code":code,"message":message}})
                    );
                    continue;
                }
                let workspace = fs::read_to_string(home.join("fixture-workspace"))
                    .unwrap_or_else(|_| "personal".into());
                let active = json!({"isActive":true,"sessionId":"current","userId":account,"selectedWorkspaceAccountId":workspace});
                match account.as_str() {
                    "null-response" => Value::Null,
                    "two-active" => json!({"activeSessionId":"current","sessions":[active,active]}),
                    "duplicate-id" => {
                        json!({"activeSessionId":"current","sessions":[active,{"sessionId":"current","isActive":false,"userId":"other"}]})
                    }
                    "blank-id" => {
                        json!({"activeSessionId":" ","sessions":[{"sessionId":" ","isActive":true,"userId":account,"selectedWorkspaceAccountId":workspace}]})
                    }
                    "mismatched-id" => json!({"activeSessionId":"stale","sessions":[active]}),
                    _ => json!({"activeSessionId":"current","sessions":[active]}),
                }
            }
            "account/read" => {
                let home = std::path::PathBuf::from(env::var_os("CODEX_HOME").unwrap());
                match fs::read_to_string(home.join("fixture-account")).as_deref() {
                    Ok("key") => json!({"account":{"type":"apiKey"}}),
                    Ok(email) => json!({"account":{"type":"chatgpt","email":email}}),
                    Err(_) => json!({"account":{"type":"chatgpt"}}),
                }
            }
            "account/rateLimits/read" => {
                let home = std::path::PathBuf::from(env::var_os("CODEX_HOME").unwrap());
                let attempts = home.join("fixture-quota-reads");
                let first = !attempts.exists();
                fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(attempts)?
                    .write_all(b"r")?;
                let mode = fs::read_to_string(home.join("fixture-quota"))?;
                if matches!(mode.as_str(), "switch" | "switch-after-read") {
                    fs::write(home.join("fixture-workspace"), "switched")?;
                }
                if mode == "null" {
                    println!("{}", json!({"id":frame["id"],"result":null}));
                    continue;
                }
                if (first && mode != "switch-after-read") || mode == "offline" {
                    let message = match mode.as_str() {
                        "denied" => "failed to fetch rate limits: HTTP 403",
                        "expired" => "failed to fetch rate limits: HTTP 401",
                        "limited" => "failed to fetch rate limits: HTTP 429",
                        "unknown" => "backend error",
                        _ => "failed to fetch rate limits: error sending request for url",
                    };
                    let error = if mode == "structured" {
                        json!({"code":-32603,"message":message,"data":{"httpStatusCode":429}})
                    } else {
                        json!({"code":-32603,"message":message})
                    };
                    println!("{}", json!({"id":frame["id"],"error":error}));
                    continue;
                }
                json!({"rateLimits":{"primary":{"usedPercent":17,"windowDurationMins":300}}})
            }
            "model/list" => {
                let home = std::path::PathBuf::from(env::var_os("CODEX_HOME").unwrap());
                if home.join("fixture-switch-during-list").exists() {
                    fs::write(home.join("fixture-workspace"), "other")?;
                    json!({"data":[{"model":"other-workspace-model"}]})
                } else {
                    json!({"data":[{"model":"gpt-5.4"}]})
                }
            }
            "config/read" => json!({"config":{"mcp_servers":{"local":{"command":"fixture"}}}}),
            "thread/start" => {
                let home = std::path::PathBuf::from(env::var_os("CODEX_HOME").unwrap());
                if home.join("fixture-fail-thread").exists() {
                    println!(
                        "{}",
                        json!({"id":frame["id"],"error":{"code":-32603,"message":"thread unavailable"}})
                    );
                    continue;
                }
                assert_eq!(params["sandbox"], json!("read-only"));
                assert_eq!(params["approvalPolicy"], json!("never"));
                assert_eq!(params["ephemeral"], json!(true));
                assert_eq!(params["model"], json!("gpt-5.4"));
                let mut scoped = params["config"].clone();
                if home.join("fixture-account").exists() {
                    assert_eq!(
                        scoped.as_object_mut().unwrap().remove("mcp_servers"),
                        Some(json!({"local":{"enabled":false}}))
                    );
                    assert_eq!(params["developerInstructions"], json!(""));
                }
                let config = &scoped;
                let mode = config["web_search"].as_str().unwrap();
                assert!(
                    config
                        .as_object()
                        .unwrap()
                        .keys()
                        .all(|k| matches!(k, "web_search" | "tools"))
                );
                let id = format!("{mode}-{}", threads.len());
                threads.insert(id.clone(), config.clone());
                if home.join("fixture-switch-during-open").exists() {
                    fs::write(home.join("fixture-workspace"), "other")?;
                }
                json!({"thread":{"id":id}})
            }
            "thread/unsubscribe" => json!({}),
            "turn/start" => {
                let id = params["threadId"].as_str().unwrap();
                let prompt = params["input"][0]["text"].as_str().unwrap();
                assert!(!prompt.contains("web_search_options") && !prompt.contains("googleSearch"));
                let mode = &threads[id];
                let text = if let Some(marker) = prompt
                    .split_ascii_whitespace()
                    .find(|s| s.starts_with("CRABFORGE_CALL_"))
                {
                    assert!(prompt.contains("lookup"));
                    format!(
                        "{marker}\n{}",
                        json!({"calls":[{"name":"lookup","arguments":{"query":"test"}}]})
                    )
                } else {
                    let kind = if prompt.starts_with("Continue the conversation") {
                        "continued"
                    } else {
                        "fresh"
                    };
                    format!("{id} {kind}")
                };
                writeln!(
                    fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open("turns")?,
                    "{mode}"
                )?;
                println!("{}", json!({"id":frame["id"],"result":{"turn":{"id":"t"}}}));
                println!(
                    "{}",
                    json!({"method":"item/completed","params":{"threadId":id,"turnId":"t","item":{"type":"agentMessage","phase":"final_answer","text":text}}})
                );
                println!(
                    "{}",
                    json!({"method":"turn/completed","params":{"threadId":id,"turn":{"id":"t","status":"completed"}}})
                );
                continue;
            }
            method => anyhow::bail!("unexpected RPC {method}"),
        };
        println!("{}", json!({"id":frame["id"],"result":result}));
    }
    Ok(())
}

pub(super) async fn exercise() -> Result<()> {
    use crabforge_test_support::server::{Json, Router, post, serve};

    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut initial = catalog::ModelCatalog::default();
    initial.models.push("gpt-5.4".into());
    catalog::sync_subscription_models(root, config::AccountSubscription::Codex, initial)?;
    let mut cfg = config::load(root)?;
    cfg.listen = "127.0.0.1:0".parse()?;
    cfg.search_all = true;
    cfg.redact_requests = true;
    cfg.restore_redactions = true;
    let busy = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/v1", busy.local_addr()?);
    cfg.providers.push(
        nextjson::from_value(json!({
            "id":"first", "models":["m"], "max_concurrency":1, "endpoints":{"chat":endpoint}
        }))
        .map_err(anyhow::Error::msg)?,
    );
    cfg.groups.insert(
        "mixed".into(),
        vec!["first/m".into(), "chatgpt-subscription/gpt-5.4".into()],
    );
    let backup_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    cfg.providers.push(
        nextjson::from_value(json!({
            "id":"backup", "models":["m"],
            "endpoints":{"chat":format!("http://{}/v1", backup_listener.local_addr()?)}
        }))
        .map_err(anyhow::Error::msg)?,
    );
    cfg.groups.insert(
        "failover".into(),
        vec!["chatgpt-subscription/gpt-5.4".into(), "backup/m".into()],
    );
    let backup = tokio::spawn(serve(backup_listener, Router::new().route(
        "/v1/chat/completions",
        post(|_| async { Json(json!({"choices":[{"message":{"role":"assistant","content":"fallback reply"},"finish_reason":"stop"}]})) }),
    )));
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    let server = Service::start(root).await?;
    let token = config::token(root)?;
    let client = crabforge_test_support::Client::with_timeout(Duration::from_secs(10));
    let send = |path: &str, data: String| {
        client
            .post(format!("http://{}/{path}", server.addr))
            .bearer_auth(&token)
            .header("content-type", "application/json")
            .header("x-crabforge-session", "fixed")
            .body(data)
            .send()
    };
    let model = "chatgpt-subscription/gpt-5.4";
    let mut messages = vec![json!({"role":"user","content":"initial"})];
    let live = json!({});
    let cached = json!({"external_web_access":false});
    let restricted = json!({"external_web_access":false,"search_context_size":"low","user_location":{"type":"approximate","approximate":{"country":"GB"}}});
    for (options, expected) in [
        (Some(&live), "live-0 fresh"),
        (Some(&live), "live-0 continued"),
        (Some(&cached), "cached-1 fresh"),
        (Some(&restricted), "cached-2 fresh"),
        (None, "disabled-3 fresh"),
        (None, "disabled-3 continued"),
        (None, "disabled-4 fresh"),
        (None, "disabled-5 fresh"),
    ] {
        if expected == "disabled-4 fresh" {
            messages[0] = json!({"role":"user","content":"changed history"});
        } else if expected == "disabled-5 fresh" {
            let last = messages.len() - 2;
            messages[last] = json!({"role":"assistant","content":"changed last reply"});
        }
        let mut body = json!({"model":model,"messages":messages});
        if let Some(options) = options {
            body.as_object_mut()
                .unwrap()
                .insert("web_search_options".into(), options.clone());
        }
        let response = send("v1/chat/completions", body.to_string()).await?;
        let status = response.status().as_u16();
        let text = response.text().await?;
        assert_eq!(status, 200, "{text}");
        assert!(text.contains(expected), "{expected}: {text}");
        messages.push(json!({"role":"assistant","content":expected}));
        messages.push(json!({"role":"user","content":"continue"}));
    }
    for (path, body, answer) in [
        (
            "v1/responses",
            json!({"input":"query","model":model,"stream":true,"tools":[{"type":"web_search_preview","external_web_access":false}]}),
            "cached-6 fresh",
        ),
        (
            "v1/messages",
            json!({"messages":[{"role":"user","content":"query"}],"model":model,"max_tokens":100,"tools":[{"type":"web_search_20250305","name":"web_search","allowed_domains":["example.org"]}]}),
            "live-7 fresh",
        ),
        (
            "v1beta/models/chatgpt-subscription/gpt-5.4:generateContent",
            json!({"contents":[{"role":"user","parts":[{"text":"query"}]}],"tools":[{"googleSearch":{}}]}),
            "live-8 fresh",
        ),
    ] {
        let reply = send(path, body.to_string()).await?;
        let status = reply.status().as_u16();
        let text = reply.text().await?;
        assert_eq!(status, 200, "{path} {text}");
        assert!(text.contains(answer), "{path} {text}");
    }
    let functions = [
        (
            "v1/chat/completions",
            json!({"model":model,"messages":[{"role":"user","content":"query"}],"web_search_options":{},"tools":[{"type":"function","function":{"name":"lookup"}}]}),
        ),
        (
            "v1/responses",
            json!({"model":model,"input":"query","tools":[{"type":"web_search"},{"type":"function","name":"lookup"}],"tool_choice":{"type":"function","name":"lookup"}}),
        ),
        (
            "v1/messages",
            json!({"model":model,"messages":[{"role":"user","content":"query"}],"max_tokens":100,"tools":[{"type":"web_search_20250305","name":"web_search"},{"name":"lookup","input_schema":{"type":"object"}}],"tool_choice":{"type":"tool","name":"lookup"}}),
        ),
        (
            "v1beta/models/chatgpt-subscription/gpt-5.4:generateContent",
            json!({"contents":[{"role":"user","parts":[{"text":"query"}]}],"tools":[{"googleSearch":{}},{"functionDeclarations":[{"name":"lookup"}]}],"toolConfig":{"functionCallingConfig":{"mode":"ANY","allowedFunctionNames":["lookup"]}}}),
        ),
    ];
    for (path, body) in functions {
        let reply = send(path, body.to_string()).await?;
        let status = reply.status().as_u16();
        let text = reply.text().await?;
        assert_eq!(status, 200, "{path} {text}");
        assert!(
            text.contains("lookup") && text.contains("test") && !text.contains("CRABFORGE_CALL_"),
            "{path} {text}"
        );
    }
    for body in [
        json!({"model":model,"input":"a@example.org","tools":[{"type":"web_search","max_uses":2}]}).to_string(),
        json!({"model":model,"input":"query","tools":[{"type":"web_search"}],"config":{"features":{"shell_tool":true}}}).to_string(),
        r#"{"model":"chatgpt-subscription/gpt-5.4","input":"a@example.org","tools":[{"type":"web_search","external_web_access":false,"external_web_\u0061ccess":true}]}"#.to_string(),
    ] {
        assert_eq!(send("v1/responses",body).await?.status().as_u16(),400);
    }
    let log = fs::read_to_string(root.join("codex-subscription/workspace/turns"))?;
    let turns = log
        .lines()
        .map(nextjson::from_str::<Value>)
        .collect::<nextjson::Result<Vec<_>>>()
        .map_err(anyhow::Error::msg)?;
    assert_eq!(turns.len(), 15);
    assert_eq!(
        turns[3].pointer("/tools/web_search/location/country"),
        Some(&json!("GB"))
    );
    assert_eq!(turns[4], json!({"web_search":"disabled"}));
    assert_eq!(
        turns[9].pointer("/tools/web_search/allowed_domains"),
        Some(&json!(["example.org"]))
    );
    assert_eq!(turns[11]["web_search"], json!("live"));
    for config in &turns[12..] {
        assert_eq!(config, &json!({"web_search":"disabled"}));
    }
    use crabforge_core::codex_subscription::{link_local, local_status, logout, models};
    let account =
        std::path::PathBuf::from(env::var_os("CODEX_HOME").unwrap()).join("fixture-account");
    for invalid in [
        "key",
        "session-error",
        "null-response",
        "invalid-request",
        "two-active",
        "duplicate-id",
        "blank-id",
        "mismatched-id",
        " ",
    ] {
        fs::write(&account, invalid)?;
        assert!(link_local(root).await.is_err(), "linked {invalid:?}");
    }
    for legacy in ["legacy@example.org", "old-cli@example.org"] {
        fs::write(&account, legacy)?;
        link_local(root).await?;
        assert!(local_status(root).await?.available);
        logout(root).await?;
    }
    fs::write(&account, "owner@example.org")?;
    let login = account.with_file_name("fixture-login");
    for mode in ["ambiguous", "oversized"] {
        fs::write(&login, mode)?;
        assert!(link_local(root).await.is_err());
    }
    fs::remove_file(&login)?;
    let switch = account.with_file_name("fixture-switch-during-list");
    let workspace = account.with_file_name("fixture-workspace");
    let revision = fs::read(root.join("codex-authorization.id"))?;
    let before = config::snapshot(root)?;
    fs::write(&switch, "")?;
    assert!(link_local(root).await.is_err());
    assert_eq!(config::snapshot(root)?, before);
    assert_eq!(fs::read(root.join("codex-authorization.id"))?, revision);
    fs::remove_file(&switch)?;
    fs::remove_file(&workspace)?;
    assert!(local_status(root).await?.available);
    link_local(root).await?;
    fs::write(&login, "unknown")?;
    assert!(local_status(root).await?.available);
    fs::write(&workspace, "other")?;
    assert!(!local_status(root).await?.available);
    fs::remove_file(&workspace)?;
    fs::remove_file(&login)?;
    let body = json!({"model":model,"input":"linked"}).to_string();
    assert_eq!(
        send("v1/responses", body.clone()).await?.status().as_u16(),
        200
    );
    // Keep the first provider occupied. Arbitration promotes the linked
    // subscription, whose revision was not attached to the first provider.
    {
        let messages = json!([{"role":"user","content":"promoted"}]);
        let post = |model: &str| {
            send(
                "v1/chat/completions",
                json!({"model":model,"messages":messages}).to_string(),
            )
        };
        let mut first = std::pin::pin!(post("first/m"));
        let _connection = tokio::select! {
            result = &mut first => anyhow::bail!("first request ended early: {}", result?.status()),
            connection = busy.accept() => connection?,
        };
        let reply = post("group/mixed").await?;
        let status = reply.status().as_u16();
        let text = reply.text().await?;
        assert_eq!(status, 200, "{text}");
        assert!(text.contains("fresh"), "{text}");
    }
    let mut stale = models(root).await?;
    assert!(
        !nextjson::to_string(&stale)
            .unwrap()
            .contains("codex_revision")
    );
    stale.models.push("stale-model".into());
    let reads = account.with_file_name("fixture-quota-reads");
    for (mode, count) in [
        ("recover", 2),
        ("offline", 2),
        ("denied", 1),
        ("expired", 1),
        ("limited", 1),
        ("unknown", 1),
        ("structured", 1),
        ("null", 1),
        ("switch-after-read", 1),
        ("switch", 1),
    ] {
        fs::write(account.with_file_name("fixture-quota"), mode)?;
        let result = crabforge_core::usage::provider(root, "chatgpt-subscription").await;
        if mode == "recover" {
            assert_eq!(result?.windows[0].used_percent, Some(17.0));
        } else {
            assert!(result.is_err(), "unexpected quota for {mode}");
        }
        assert_eq!(fs::read(&reads)?.len(), count, "quota calls for {mode}");
        fs::remove_file(&reads)?;
        if workspace.exists() {
            fs::remove_file(&workspace)?;
        }
    }
    fs::write(&workspace, "different-workspace")?;
    assert!(!local_status(root).await?.available);
    assert!(link_local(root).await.is_err());
    fs::remove_file(workspace)?;
    let switch = account.with_file_name("fixture-switch-during-open");
    let log = root.join("codex-subscription/workspace/turns");
    let before = fs::read(&log)?;
    let open_failure = account.with_file_name("fixture-fail-thread");
    fs::write(&open_failure, "")?;
    let fallback = send(
        "v1/chat/completions",
        json!({
            "model":"group/failover", "messages":[{"role":"user","content":"preflight failure"}]
        })
        .to_string(),
    )
    .await?;
    let fallback_status = fallback.status().as_u16();
    let fallback_body = fallback.text().await?;
    assert_eq!(fallback_status, 200, "{fallback_body}");
    assert!(fallback_body.contains("fallback reply"), "{fallback_body}");
    assert_eq!(fs::read(&log)?, before);
    fs::remove_file(&open_failure)?;
    fs::write(&switch, "")?;
    for stream in [false, true] {
        let request = json!({"model":model,"input":"changed workspace", "stream":stream});
        let response = send("v1/responses", request.to_string()).await?;
        assert_ne!(response.status().as_u16(), 200);
        let workspace = account.with_file_name("fixture-workspace");
        assert_eq!(fs::read_to_string(&workspace)?, "other");
        fs::remove_file(&workspace)?;
        assert_eq!(fs::read(&log)?, before);
    }
    fs::remove_file(&switch)?;
    fs::write(&account, "other@example.org")?;
    assert!(!local_status(root).await?.available);
    assert!(models(root).await.is_err());
    assert_ne!(send("v1/responses", body).await?.status().as_u16(), 200);
    logout(root).await?;
    let snapshot = config::snapshot(root)?;
    assert!(
        catalog::sync_subscription_models(root, config::AccountSubscription::Codex, stale).is_err()
    );
    assert_eq!(config::snapshot(root)?, snapshot);
    let status = local_status(root).await?;
    assert!(status.disconnected && !status.linked && status.available);
    assert!(models(root).await.is_err());
    server.stop().await;
    backup.abort();
    Ok(())
}
