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
            "account/read" => json!({"account":{"type":"chatgpt"}}),
            "thread/start" => {
                assert_eq!(params["sandbox"], json!("read-only"));
                assert_eq!(params["approvalPolicy"], json!("never"));
                assert_eq!(params["ephemeral"], json!(true));
                assert_eq!(params["model"], json!("gpt-5.4"));
                let config = &params["config"];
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
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut models = catalog::ModelCatalog::default();
    models.models.push("gpt-5.4".into());
    catalog::sync_subscription_models(root, config::AccountSubscription::Codex, models)?;
    let mut cfg = config::load(root)?;
    cfg.listen = "127.0.0.1:0".parse()?;
    cfg.search_all = true;
    cfg.redact_requests = true;
    cfg.restore_redactions = true;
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
    server.stop().await;
    Ok(())
}
