use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

const CALL: &str = "call_read_fixture";
const REPLY: &str = "CRABFORGE_FIXTURE_REPLY";
const MARKER: &str = "READ_ONLY_RESULT_6392";

fn frames(protocol: &str, name: &str, args: &Value, first: bool) -> String {
    let events = match protocol {
        "chat" => {
            let (delta, reason) = if first {
                (
                    json!({"role":"assistant","tool_calls":[{"index":0,"id":CALL,"type":"function","function":{"name":name,"arguments":args.to_string()}}]}),
                    "tool_calls",
                )
            } else {
                (json!({"role":"assistant","content":REPLY}), "stop")
            };
            let chunk = json!({"choices":[{"index":0,"delta":delta,"finish_reason":null}]});
            let stop = json!({"choices":[{"index":0,"delta":{},"finish_reason":reason}]});
            return format!("data: {chunk}\n\ndata: {stop}\n\ndata: [DONE]\n\n");
        }
        "responses" => {
            let item = if first {
                json!({"id":"fc_read","type":"function_call","call_id":CALL,"name":name,"arguments":args.to_string(),"status":"completed"})
            } else {
                json!({"id":"msg_reply","type":"message","role":"assistant","status":"completed","content":[{"type":"output_text","text":REPLY}]})
            };
            vec![
                json!({"type":"response.created","response":{"id":"resp_test","status":"in_progress","output":[]}}),
                json!({"type":"response.output_item.done","output_index":0,"item":item}),
                json!({"type":"response.completed","response":{"id":"resp_test","status":"completed","output":[item]}}),
            ]
        }
        "anthropic" => {
            let (block, delta, reason) = if first {
                (
                    json!({"type":"tool_use","id":CALL,"name":name,"input":{}}),
                    json!({"type":"input_json_delta","partial_json":args.to_string()}),
                    "tool_use",
                )
            } else {
                (
                    json!({"type":"text","text":""}),
                    json!({"type":"text_delta","text":REPLY}),
                    "end_turn",
                )
            };
            vec![
                json!({"type":"message_start","message":{"id":"msg_test","type":"message","role":"assistant","content":[],"usage":{"input_tokens":10,"output_tokens":0}}}),
                json!({"type":"content_block_start","index":0,"content_block":block}),
                json!({"type":"content_block_delta","index":0,"delta":delta}),
                json!({"type":"content_block_stop","index":0}),
                json!({"type":"message_delta","delta":{"stop_reason":reason},"usage":{"output_tokens":4}}),
                json!({"type":"message_stop"}),
            ]
        }
        _ => unreachable!(),
    };
    events
        .iter()
        .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
        .collect()
}

fn check_result(protocol: &str, body: &Value) {
    let messages = body
        .get("messages")
        .or_else(|| body.get("input"))
        .unwrap()
        .as_array()
        .unwrap();
    let [.., call, result] = messages.as_slice() else {
        panic!("missing tool exchange")
    };
    let (call_id, result_id) = match protocol {
        "chat" => {
            assert_eq!(call["role"], json!("assistant"));
            assert_eq!(result["role"], json!("tool"));
            (&call["tool_calls"][0]["id"], &result["tool_call_id"])
        }
        "responses" => {
            assert_eq!(call["type"], json!("function_call"));
            assert_eq!(result["type"], json!("function_call_output"));
            (&call["call_id"], &result["call_id"])
        }
        "anthropic" => {
            assert_eq!(call["role"], json!("assistant"));
            assert_eq!(result["role"], json!("user"));
            (
                &call["content"][0]["id"],
                &result["content"][0]["tool_use_id"],
            )
        }
        _ => unreachable!(),
    };
    assert_eq!(call_id, &json!(CALL));
    assert_eq!(result_id, call_id);
    assert!(result.to_string().contains(MARKER));
    assert!(!body.to_string().contains("thoughtSignature"));
}

// Use an isolated CLI home and deterministic loopback replies. A built-in
// worker tier is a fresh Gemini request, independent of the saved lead model.
#[tokio::test]
#[ignore = "requires Google's Antigravity CLI (agy) on PATH"]
async fn antigravity_builtin_worker_returns_to_the_saved_lead_through_a_group() -> Result<()> {
    const RESULT: &str = "WORKER_FIXTURE_784";
    for (tier, protocol) in [
        ("flash", "chat"),
        ("pro", "responses"),
        ("flash_lite", "anthropic"),
        ("inherit", "chat"),
    ] {
        let scratch = tempfile::tempdir()?;
        let root = scratch.path();
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let endpoint = format!("http://{}/v1", listener.local_addr()?);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let calls = AtomicUsize::new(0);
        let app = Router::new().fallback(post(move |request: Incoming| {
            let body: Value = nextjson::from_slice(&request.body).unwrap();
            // Inherit shares the lead's wire model. The read-only research
            // fixture receives its own task without the lead's tools.
            let worker = body["model"] == json!("worker")
                || tier == "inherit" && !body["tools"].to_string().contains("invoke_subagent");
            let first = calls.fetch_add(1, Ordering::Relaxed) == 0;
            let received = body.get("messages").is_some_and(|v| v.to_string().contains(RESULT));
            tx.send((worker, received)).unwrap();
            let data = if worker {
                assert!(body.to_string().contains("WORKER_PROMPT_369"));
                frames(protocol, "", &Value::Null, false).replace(REPLY, RESULT)
            } else {
                assert_eq!(body["model"], json!("lead"));
                let args = json!({"TypeName":"research","Role":"Fixture Reader","Model":tier,"Prompt":"WORKER_PROMPT_369"});
                let response = frames("chat", "invoke_subagent", &args, first);
                if received { response } else { response.replace(REPLY, "LEAD_WAITING") }
            };
            async move { ([("content-type", "text/event-stream")], data) }
        }));
        let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, app));
        let mut cfg = config::Config::parse(&json!({"listen":"127.0.0.1:0","no_auto_groups":true,
            "providers":[
                {"id":"main","models":["lead"],"endpoints":{"chat":endpoint}},
                {"id":"team","models":["worker"],"endpoints":{(protocol):endpoint},"model_reasoning_levels":{"worker":["low","medium","high"]}}
            ],"groups":{"work":["team/worker"]},"agy_subagent":"group/work"}).to_string())?;
        config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
        let service = Service::start(root).await?;
        cfg.listen = service.addr;
        config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
        let profile = crabforge_core::client_setup::install(
            root,
            crabforge_core::client_setup::Client::Agy,
            Some("main/lead"),
            None,
        )?;
        let before = fs::read(&profile)?;
        let output = timeout(
            Duration::from_secs(45),
            isolated_cli(root)
                .args([
                    "agent",
                    "agy",
                    "--saved",
                    "--",
                    "--print",
                    "Use the fixture worker",
                    "--print-timeout",
                    "30s",
                ])
                .output(),
        )
        .await??;
        let (_, attempts) = service.attempts();
        service.stop().await;
        upstream.abort();
        let history = nextjson::to_string(&attempts).map_err(anyhow::Error::msg)?;
        let mut events = Vec::new();
        while let Ok(event) = rx.try_recv() {
            events.push(event);
        }
        ensure!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains(REPLY),
            "agy {tier} {protocol} {events:?} {history} {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(events.iter().filter(|(worker, _)| *worker).count(), 1);
        assert_eq!(events.last(), Some(&(false, true)));
        assert_eq!(attempts.len(), events.len(), "{history}");
        assert!(
            attempts
                .iter()
                .all(|a| a.agent.as_deref() == Some("Antigravity CLI") && a.status == 200)
        );
        let routed = attempts.iter().filter(|a| a.provider == "team").count();
        assert_eq!(routed, usize::from(tier != "inherit"), "{history}");
        assert!(
            attempts.iter().all(|a| matches!(
                (
                    a.provider.as_str(),
                    a.upstream_model.as_str(),
                    a.model.as_str()
                ),
                ("team", "worker", "group/work") | ("main", "lead", "main/lead")
            )),
            "{history}"
        );
        assert_eq!(fs::read(profile)?, before);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires Google's Antigravity CLI (agy) on PATH"]
async fn antigravity_returns_real_tool_results_on_translated_streams() -> Result<()> {
    for (protocol, plugin) in [
        ("chat", false),
        ("responses", false),
        ("anthropic", false),
        ("chat", true),
    ] {
        let scratch = tempfile::tempdir()?;
        let root = scratch.path();
        let file = root.join("fixture.txt");
        fs::write(&file, MARKER)?;
        let settings = root.join(".gemini/antigravity-cli/settings.json");
        let permissions = json!({"permissions":{"allow":["mcp(fast-tools_fast/read_slices)"]}});
        let (name, args) = if plugin {
            fs::create_dir_all(settings.parent().unwrap())?;
            fs::write(&settings, permissions.to_string())?;
            let installed = isolated_cli(root)
                .args(["fast-tools", "on"])
                .output()
                .await?;
            ensure!(
                installed.status.success(),
                "{}",
                String::from_utf8_lossy(&installed.stderr)
            );
            assert_eq!(fs::read_to_string(&settings)?, permissions.to_string());
            (
                "mcp_fast-tools_fast_read_slices",
                json!({"toolSummary":"Read the fixture","cwd":root.to_str().unwrap(),"files":[{"path":"fixture.txt"}]}),
            )
        } else {
            ("read_file", json!({"Path":file.to_str().unwrap()}))
        };
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let endpoint = format!("http://{}/v1", listener.local_addr()?);
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let router = Router::new().fallback(post(move |request: Incoming| {
            let body: Value = nextjson::from_slice(&request.body).unwrap();
            let first = count.fetch_add(1, Ordering::Relaxed) == 0;
            let tool = body["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t.get("function").unwrap_or(t))
                .find(|t| t["name"] == json!(name))
                .unwrap();
            let schema = tool
                .get("parameters")
                .or_else(|| tool.get("input_schema"))
                .unwrap();
            if plugin {
                assert_eq!(schema["properties"]["files"]["type"], json!("array"));
                assert!(body.to_string().contains("Use this directory as cwd"));
            } else {
                assert_eq!(schema["properties"]["Path"]["type"], json!("string"));
                assert_eq!(schema["required"], json!(["Path"]));
            }
            assert_eq!(schema["additionalProperties"], json!(false));
            if !first {
                check_result(protocol, &body);
            }
            let data = frames(protocol, name, &args, first);
            async move { ([("content-type", "text/event-stream")], data) }
        }));
        let upstream = tokio::spawn(crabforge_test_support::server::serve(listener, router));
        let mut cfg = config::Config::parse(&json!({"listen":"127.0.0.1:0","providers":[{"id":"local","models":["m"],"endpoints":{(protocol):endpoint}}]}).to_string())?;
        config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
        let service = Service::start(root).await?;
        cfg.listen = service.addr;
        config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
        let out = timeout(
            Duration::from_secs(45),
            isolated_cli(root)
                .args([
                    "agent",
                    "agy",
                    "local/m",
                    "--",
                    "--print",
                    "Read fixture.txt",
                    "--print-timeout",
                    "30s",
                ])
                .output(),
        )
        .await??;
        service.stop().await;
        upstream.abort();
        ensure!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains(REPLY),
            "agy {protocol}: {} {}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        assert_eq!(calls.load(Ordering::Relaxed), 2, "{protocol}");
        assert_eq!(fs::read_to_string(&file)?, MARKER);
        if plugin {
            // The official CLI formats its settings on first use.
            assert_eq!(
                nextjson::from_slice::<Value>(&fs::read(settings)?).unwrap(),
                permissions
            );
        }
    }
    Ok(())
}
