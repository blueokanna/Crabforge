use super::*;
use crabforge_test_support::server::{IntoResponse, Response, serve};

const QUERY: &str = "lookup person@example.org";
const HIT: &str = "https://docs.example.org/fixture-hit";

fn events(frames: &[Value]) -> Response {
    let body = frames
        .iter()
        .map(|v| format!("event: {}\ndata: {v}\n\n", v["type"].as_str().unwrap()))
        .collect::<String>();
    ([("content-type", "text/event-stream")], body).into_response()
}

#[tokio::test]
async fn inherited_provider_credentials_stop_setup_and_launch_without_editing_files() -> Result<()>
{
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let cfg = json!({"listen":"127.0.0.1:3330","providers":[{"id":"local","models":["m"],"endpoints":{"responses":"http://127.0.0.1:1/v1"}}]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let base = root.join("config.toml");
    let profile = root.join("crabforge.config.toml");
    let cli = || {
        let mut cmd = isolated_cli(root);
        cmd.env("CODEX_HOME", root)
            .env("CRABFORGE_CODEX", env::current_exe().unwrap());
        cmd
    };
    let setup = ["client-setup", "codex", "--model", "local/m"];
    let other = "[model_providers.other]\nexperimental_bearer_token='personal-fixture'\n";
    fs::write(
        &base,
        format!(
            "{other}[model_providers.crabforge]\nmodel_catalog_url='http://127.0.0.1:3330/v1/codex/models'\n"
        ),
    )?;
    let result = cli().args(setup).output().await?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let saved = fs::read(&profile)?;
    for conflict in [
        "env_key = 'personal-fixture'",
        "experimental_bearer_token = 'personal-fixture'",
        "auth = { command = 'personal-fixture' }",
        "requires_openai_auth = true",
        "http_headers = { X-Private = 'personal-fixture' }",
        "env_http_headers = { X-Private = 'personal-fixture' }",
        "query_params = { key = 'personal-fixture' }",
        "model_catalog_url = 'http://127.0.0.1:3331/v1/codex/models'",
        "name = 'personal-fixture",
    ] {
        let source = format!("{other}[model_providers.crabforge]\n{conflict}\n");
        fs::write(&base, &source)?;
        for args in [
            &setup[..],
            &["agent", "codex", "--saved"],
            &["agent", "codex", "local/m"],
        ] {
            let out = cli().args(args).output().await?;
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success() && error.contains("config.toml"));
            assert!(!error.contains("personal-fixture"));
            assert_eq!(fs::read_to_string(&base)?, source);
            assert_eq!(fs::read(&profile)?, saved);
        }
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires the Codex CLI on PATH"]
async fn interrupted_streams_and_unavailable_responses_are_submitted_once() -> Result<()> {
    use crabforge_test_support::server::StatusCode;
    for partial in [true, false] {
        let scratch = tempfile::tempdir()?;
        let root = scratch.path();
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let cfg = json!({"listen":listener.local_addr()?.to_string(),"providers":[{"id":"local","models":["m"],"endpoints":{"responses":"http://127.0.0.1:1/v1"}}]});
        config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
        let key = config::token(root)?;
        let (tx, mut requests) = tokio::sync::mpsc::unbounded_channel();
        let app = Router::new().route("/agent/codex/v1/responses", post(move |req: Incoming| {
            let tx = tx.clone();
            async move {
                tx.send(req).unwrap();
                if !partial {
                    return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"error":{"type":"server_error","message":"temporarily unavailable"}}))).into_response();
                }
                events(&[
                    json!({"type":"response.created","response":{"id":"resp_1","status":"in_progress","output":[]}}),
                    json!({"type":"response.output_item.added","output_index":0,"item":{"id":"msg_1","type":"message","role":"assistant","status":"in_progress","content":[]}}),
                    json!({"type":"response.output_text.delta","item_id":"msg_1","output_index":0,"content_index":0,"delta":"partial"}),
                ])
            }
        }));
        let server = tokio::spawn(serve(listener, app));
        let setup = isolated_cli(root)
            .env("CODEX_HOME", root)
            .args(["client-setup", "codex", "--model", "local/m"])
            .output()
            .await?;
        ensure!(
            setup.status.success(),
            "{}",
            String::from_utf8_lossy(&setup.stderr)
        );
        for selection in ["local/m", "--saved"] {
            let mut cmd = isolated_cli(root);
            cmd.env("CODEX_HOME", root).args([
                "agent",
                "codex",
                selection,
                "--",
                "exec",
                "--ephemeral",
                "--skip-git-repo-check",
                "--strict-config",
                "--sandbox",
                "read-only",
                "fixture",
            ]);
            let out = timeout(Duration::from_secs(35), cmd.output()).await??;
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success() && !error.contains(&key));
            assert!(
                error.contains(if partial { "stream" } else { "503" }),
                "{error}"
            );
            let request = requests.try_recv()?;
            assert!(
                request
                    .headers
                    .get("authorization")
                    .is_some_and(|v| v.to_str().ok() == Some(&format!("Bearer {key}")))
            );
            assert!(
                requests.try_recv().is_err(),
                "Codex resubmitted {selection}"
            );
        }
        server.abort();
    }
    Ok(())
}

fn responses(item: Value, turn: usize) -> Response {
    let id = format!("resp_{turn}");
    events(&[
        json!({"type":"response.created","response":{"id":id,"object":"response","status":"in_progress","output":[]}}),
        json!({"type":"response.output_item.added","output_index":0,"item":item}),
        json!({"type":"response.output_item.done","output_index":0,"item":item}),
        json!({"type":"response.completed","response":{"id":id,"object":"response","status":"completed","model":"m","output":[item],"usage":{"input_tokens":12,"output_tokens":2,"total_tokens":14}}}),
    ])
}

fn messages(continued: bool, args: &Value) -> Response {
    let (block, delta, reason) = if continued {
        (
            json!({"type":"text","text":""}),
            json!({"type":"text_delta","text":"SEARCH_DONE"}),
            "end_turn",
        )
    } else {
        (
            json!({"type":"tool_use","id":"call1","name":"web__run","input":{}}),
            json!({"type":"input_json_delta","partial_json":args.to_string()}),
            "tool_use",
        )
    };
    events(&[
        json!({"type":"message_start","message":{"type":"message","role":"assistant","content":[],"usage":{"input_tokens":12,"output_tokens":0}}}),
        json!({"type":"content_block_start","index":0,"content_block":block}),
        json!({"type":"content_block_delta","index":0,"delta":delta}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":reason},"usage":{"output_tokens":2}}),
        json!({"type":"message_stop"}),
    ])
}

fn reply(request: &Incoming) -> Response {
    let body: Value = nextjson::from_slice(&request.body).unwrap();
    let args = json!({"search_query":[{"q":QUERY,"recency":7}],"response_length":"short"});
    match request.uri.path() {
        "/search/responses" => Json(json!({"status":"completed","output":[{"type":"web_search_call","status":"completed","action":{"type":"search","sources":[{"url":HIT}]}}]})).into_response(),
        "/native/alpha/search" => Json(json!({"output":"CACHED_HIT","encrypted_output":null})).into_response(),
        "/native/responses" => {
            let search = body["tools"].as_array().unwrap().iter().any(|tool|tool.get("name")==Some(&json!("web")));
            let continued = body["input"].as_array().unwrap().iter().any(|item|item.get("type")==Some(&json!("function_call_output")));
            if !search || continued {
                responses(json!({"id":"msg_2","type":"message","status":"completed","role":"assistant","content":[{"type":"output_text","text":"SEARCH_DONE","annotations":[]}]}), 2)
            } else {
                responses(json!({"id":"fc_1","type":"function_call","namespace":"web","name":"run","call_id":"call1","arguments":args.to_string()}), 1)
            }
        }
        "/chat/chat/completions" => {
            let (delta, finish) = if body["messages"].as_array().unwrap().iter().any(|item|item["role"]==json!("tool")) {
                (json!({"content":"SEARCH_DONE"}), "stop")
            } else {
                (json!({"tool_calls":[{"index":0,"id":"call1","type":"function","function":{"name":"web__run","arguments":args.to_string()}}]}), "tool_calls")
            };
            let chunk = json!({"choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
            ([("content-type", "text/event-stream")],format!("data: {chunk}\n\ndata: [DONE]\n\n")).into_response()
        }
        "/messages/v1/messages" => {
            let last = body["messages"].as_array().unwrap().last().unwrap();
            messages(last.pointer("/content/0/tool_use_id") == Some(&json!("call1")), &args)
        }
        "/gemini/models/m:streamGenerateContent" => {
            let last = body["contents"].as_array().unwrap().last().unwrap();
            let part = if last.pointer("/parts/0/functionResponse/id") == Some(&json!("call1")) {
                assert_eq!(last.pointer("/parts/0/functionResponse/name"), Some(&json!("web__run")));
                json!({"text":"SEARCH_DONE"})
            } else {
                json!({"functionCall":{"id":"call1","name":"web__run","args":args}})
            };
            let chunk = json!({"candidates":[{"index":0,"content":{"role":"model","parts":[part]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":12,"candidatesTokenCount":2,"totalTokenCount":14}});
            ([("content-type", "text/event-stream")],format!("data: {chunk}\n\n")).into_response()
        }
        other => panic!("unexpected upstream path {other}"),
    }
}

#[tokio::test]
#[ignore = "requires Codex CLI with standalone_web_search on PATH"]
async fn web_run_continues_through_native_and_translated_routes() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}", listener.local_addr()?);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().fallback(post(move |request: Incoming| {
        let tx = tx.clone();
        async move {
            let response = reply(&request);
            tx.send(request).unwrap();
            response
        }
    }));
    let server = tokio::spawn(serve(listener, app));
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let home = root.join("codex");
    fs::create_dir(&home)?;
    let mut cfg = json!({"listen":"127.0.0.1:0","web_search":"search/small","search_all":true,"redact_requests":true,"providers":[
        {"id":"native","searches":true,"models":["m"],"model_reasoning_levels":{"m":["low","medium","high"]},"endpoints":{"responses":format!("{endpoint}/native")}},
        {"id":"chat","models":["m"],"endpoints":{"chat":format!("{endpoint}/chat")}},
        {"id":"messages","models":["m"],"endpoints":{"anthropic":format!("{endpoint}/messages")}},
        {"id":"gemini","models":["m"],"endpoints":{"gemini":format!("{endpoint}/gemini")}},
        {"id":"search","models":["small"],"endpoints":{"responses":format!("{endpoint}/search")}}
    ]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let service = Service::start(root).await?;
    cfg.as_object_mut()
        .unwrap()
        .insert("listen".into(), json!(service.addr.to_string()));
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let key = config::token(root)?;
    enum Launch {
        Profile,
        Agent,
        Lite,
    }
    for (model, mode, launch) in [
        ("native/m", "live", Launch::Profile),
        ("native/m", "cached", Launch::Agent),
        ("chat/m", "live", Launch::Agent),
        ("messages/m", "live", Launch::Agent),
        ("gemini/m", "live", Launch::Agent),
        ("chat/m", "live", Launch::Lite),
        ("native/m", "off", Launch::Profile),
    ] {
        let mut command = if matches!(launch, Launch::Agent) {
            let mut command = isolated_cli(root);
            command.args(["agent", "codex", model, "--web-run", mode, "--"]);
            command
        } else {
            let out = isolated_cli(root)
                .env("CODEX_HOME", &home)
                .args(["client-setup", "codex", "--model", model, "--web-run", mode])
                .output()
                .await?;
            ensure!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            if mode == "off" {
                use tokio::io::AsyncWriteExt;
                let mut picker = isolated_cli(root)
                    .env("CODEX_HOME", &home)
                    .args(["mcp", "settings"])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()?;
                let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
                    "name":"set_agent_model","arguments":{"agent":"codex","field":"effort","value":"high"}}});
                picker
                    .stdin
                    .take()
                    .unwrap()
                    .write_all(format!("{request}\n").as_bytes())
                    .await?;
                let reply = timeout(Duration::from_secs(10), picker.wait_with_output()).await??;
                let reply: Value =
                    nextjson::from_slice(&reply.stdout).map_err(anyhow::Error::msg)?;
                assert_eq!(
                    reply.pointer("/result/isError"),
                    Some(&json!(false)),
                    "{reply}"
                );
            }
            let mut command = if matches!(launch, Launch::Profile) {
                let mut command = isolated_cli(root);
                command
                    .env("OPENAI_API_KEY", "unrelated")
                    .args(["agent", "codex", "--saved"]);
                if mode == "off" {
                    fs::rename(
                        home.join("crabforge.config.toml"),
                        home.join("work.config.toml"),
                    )?;
                    command.args(["--profile", "work"]);
                }
                command.arg("--");
                command
            } else {
                let mut command = isolated_command(Command::new("codex"), root);
                command
                    .env("CRABFORGE_GATEWAY_KEY", &key)
                    .args(["-p", "crabforge"]);
                command
            };
            if matches!(launch, Launch::Lite) {
                // Exercise a separate client catalog without changing the managed profile.
                let doc = crabforge_core::toml_config::parse(&fs::read_to_string(
                    home.join("crabforge.config.toml"),
                )?)?;
                let catalog = fs::read(doc["model_catalog_json"].as_str().unwrap())?;
                let mut data =
                    nextjson::from_slice::<Value>(&catalog).map_err(anyhow::Error::msg)?;
                let models = data
                    .as_object_mut()
                    .unwrap()
                    .get_mut("models")
                    .unwrap()
                    .as_array_mut()
                    .unwrap();
                for entry in models {
                    let fields = entry.as_object_mut().unwrap();
                    assert_eq!(
                        fields.insert("use_responses_lite".into(), true.into()),
                        Some(false.into())
                    );
                }
                let path = home.join("lite.json");
                fs::write(&path, data.to_string())?;
                command.args([
                    "-c",
                    &format!("model_catalog_json={}", json!(path.to_str().unwrap())),
                ]);
            }
            command
        };
        command.env("CODEX_HOME", &home).args([
            "exec",
            "--ephemeral",
            "--skip-git-repo-check",
            "--strict-config",
            "--sandbox",
            "read-only",
            "fixture",
        ]);
        let out = timeout(Duration::from_secs(35), command.output()).await??;
        ensure!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("SEARCH_DONE"),
            "{model} {mode}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        if mode == "off" {
            let request = rx.try_recv()?;
            assert_eq!(request.uri.path(), "/native/responses");
            assert!(!request.headers.contains_key("x-openai-actor-authorization"));
            let body: Value = nextjson::from_slice(&request.body).map_err(anyhow::Error::msg)?;
            assert_eq!(body.pointer("/reasoning/effort"), Some(&json!("high")));
            assert!(body["tools"].as_array().unwrap().iter().all(|tool| {
                tool.get("name") != Some(&json!("web"))
                    && tool.get("type") != Some(&json!("web_search"))
            }));
            assert!(rx.try_recv().is_err());
            continue;
        }
        let turn = match model {
            "chat/m" => "/chat/chat/completions",
            "messages/m" => "/messages/v1/messages",
            "gemini/m" => "/gemini/models/m:streamGenerateContent",
            _ => "/native/responses",
        };
        let cached = mode == "cached";
        let search = if cached {
            "/native/alpha/search"
        } else {
            "/search/responses"
        };
        for (i, path) in [turn, search, turn].into_iter().enumerate() {
            let request = rx.try_recv()?;
            assert_eq!(request.uri.path(), path);
            assert!(!request.headers.contains_key("authorization"));
            assert!(!request.headers.contains_key("x-openai-actor-authorization"));
            let raw = std::str::from_utf8(&request.body)?;
            assert!(!raw.contains(&key) && !raw.contains("person@example.org"));
            let body: Value = nextjson::from_str(raw).map_err(anyhow::Error::msg)?;
            if i == 1 {
                assert!(raw.contains("lookup [REDACTED]"));
                if cached {
                    assert_eq!(
                        body.pointer("/commands/response_length"),
                        Some(&json!("short"))
                    );
                    assert_eq!(
                        body.pointer("/commands/search_query/0/recency"),
                        Some(&json!(7))
                    );
                    assert_eq!(
                        body.pointer("/settings/external_web_access"),
                        Some(&json!(false))
                    );
                } else {
                    assert_eq!(body.pointer("/tools/0/type"), Some(&json!("web_search")));
                    let instructions = body["instructions"].as_str().unwrap();
                    assert!(
                        instructions.contains("last 7 days")
                            && instructions.contains("short summary")
                    );
                }
            } else {
                let tools = body["tools"].as_array().unwrap();
                if matches!(launch, Launch::Lite) {
                    assert!(
                        tools.iter().any(|t| t.pointer("/function/name")
                            == Some(&json!("functions__exec_command")))
                    );
                    assert_eq!(body.get("parallel_tool_calls"), Some(&json!(false)));
                }
                let name = json!("web__run");
                assert!(tools.iter().any(|t| {
                    match model {
                        "chat/m" => t.pointer("/function/name") == Some(&name),
                        "messages/m" => t.get("name") == Some(&name),
                        "gemini/m" => t["functionDeclarations"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|f| f.get("name") == Some(&name)),
                        _ => {
                            t.get("name") == Some(&json!("web"))
                                && t.pointer("/tools/0/name") == Some(&json!("run"))
                        }
                    }
                }));
                if i == 2 {
                    assert!(raw.contains(if cached { "CACHED_HIT" } else { HIT }));
                }
            }
        }
        assert!(rx.try_recv().is_err());
    }
    server.abort();
    Ok(())
}
