use anyhow::{Context, Result, ensure};
use crabforge_core::{config, service::Service};
use crabforge_test_support::server::{Incoming, Json, Router, post};
use nextjson::{Value, json};
use std::{env, fs, process::Stdio, time::Duration};
use tokio::{net::TcpListener, process::Command, time::timeout};

#[path = "agents/agy.rs"]
mod agy;
#[path = "agents/codex.rs"]
mod codex;
#[path = "agents/fast_tools.rs"]
mod fast_tools;

#[tokio::test]
async fn conflicting_launch_options_are_rejected_before_a_client_starts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let settings = json!({"listen":"127.0.0.1:3330","providers":[{"id":"local","models":["m"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]});
    config::save(root, &config::snapshot(root)?, &settings.to_string())?;
    let file = root.join("custom.json");
    fs::write(
        &file,
        r#"{"env":{"anthropic_base_url":"http://127.0.0.1:1"}}"#,
    )?;
    let native = isolated_cli(root)
        .env("CRABFORGE_AGY", env::current_exe()?)
        .args(["agent", "agy", "--", "--settings={}"])
        .output()
        .await?;
    assert!(
        !native.status.success() && String::from_utf8_lossy(&native.stderr).contains("conflicts")
    );
    for (client, flag) in [
        ("grok", "--reasoning-effort=low"),
        ("grok", "--effort=high"),
        ("agy", "--effort=high"),
        ("agy", "-effort=low"),
    ] {
        let output = isolated_cli(root)
            .args(["agent", client, "--saved", "--", flag])
            .output()
            .await?;
        assert!(
            !output.status.success()
                && String::from_utf8_lossy(&output.stderr).contains("conflicts")
        );
    }
    for (client, args, expected) in [
        ("gemini", vec!["-m", "other"], "conflicts"),
        ("gemini", vec!["--model=other"], "conflicts"),
        ("gemini", vec!["--m=other"], "conflicts"),
        ("gemini", vec!["-dm", "other"], "conflicts"),
        ("gemini", vec!["--acp"], "conflicts"),
        ("gemini", vec!["--experimental-acp=true"], "conflicts"),
        ("gemini", vec!["--experimentalAcp"], "conflicts"),
        ("grok", vec!["--model=other"], "conflicts"),
        ("grok", vec!["--config", "private"], "conflicts"),
        ("grok", vec!["--oauth"], "conflicts"),
        ("grok", vec!["--leader-socket=other"], "conflicts"),
        ("qwen", vec!["-cm", "other"], "conflicts"),
        ("qwen", vec!["--openaiApiKey=not-for-output"], "conflicts"),
        ("qwen", vec!["--openai-base-url=other"], "conflicts"),
        ("qwen", vec!["--auth-type", "other"], "conflicts"),
        ("qwen", vec!["--fallback-model", "other"], "conflicts"),
        ("qwen", vec!["--acp"], "conflicts"),
        ("pi", vec!["--api-key=not-for-output"], "conflicts"),
        ("prime-agent", vec!["--provider", "other"], "conflicts"),
        ("agy", vec!["--settings={}"], "conflicts"),
        ("agy", vec!["--effort", "high", "-effort=low"], "conflicts"),
        ("agy", vec!["--remote-agent"], "conflicts"),
        ("agy", vec!["remote-control", "status"], "conflicts"),
        (
            "agy",
            vec!["--mode", "plan", "usage", "--json"],
            "conflicts",
        ),
        ("agy", vec!["login"], "conflicts"),
        ("agy", vec!["logout"], "conflicts"),
        ("agy", vec!["--print", "--", "--settings={}"], "conflicts"),
        (
            "claude",
            vec!["--environment", "ccpool_fixture"],
            "conflicts",
        ),
        (
            "codex",
            vec![
                "exec",
                "-c",
                "model_providers.crabforge.base_url='http://127.0.0.1:1'",
            ],
            "conflicts",
        ),
        (
            "codex",
            vec!["--config=model_provider=elsewhere"],
            "conflicts",
        ),
        (
            "claude",
            vec!["--settings", file.to_str().unwrap()],
            "gateway address",
        ),
        (
            "claude",
            vec![r#"--settings={"env":{"ANTHROPIC_CUSTOM_HEADERS":"not-for-output"}}"#],
            "credential",
        ),
        (
            "claude",
            vec![r#"--settings={"env":{"CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST":"0"}}"#],
            "credential",
        ),
        (
            "claude",
            vec!["--settings", r#"{"apiKeyHelper":"not-for-output"}"#],
            "credential",
        ),
    ] {
        let out = isolated_cli(root)
            .env("CRABFORGE_AGY", env::current_exe()?)
            .env("CRABFORGE_CODEX", env::current_exe()?)
            .env("CRABFORGE_CLAUDE", env::current_exe()?)
            .args(["agent", client, "local/m", "--"])
            .args(args)
            .output()
            .await?;
        let stderr = String::from_utf8_lossy(&out.stderr);
        ensure!(
            !out.status.success()
                && stderr.contains(expected)
                && !stderr.contains("not-for-output"),
            "{client}: {stderr}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn antigravity_account_prompts_cannot_follow_a_desktop_gateway() -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let user = root.join(".gemini/config/config.json");
    fs::create_dir_all(user.parent().unwrap())?;
    let settings = r#"{"gateway":{"url":"http://127.0.0.1:1/desktop","apiKey":"private-fixture"}}"#;
    fs::write(&user, settings)?;
    for args in [
        &[][..],
        &["--print", "usage"],
        &["--model", "gemini-flash", "-p", "hello"],
        &["acp"],
    ] {
        let out = isolated_cli(root)
            .env("ProgramData", root)
            .env("CRABFORGE_AGY", root.join("must-not-start.exe"))
            .args(["agent", "agy", "--"])
            .args(args)
            .output()
            .await?;
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && error.contains("shared desktop gateway"),
            "{args:?} {error}"
        );
        assert!(!error.contains("private-fixture") && !error.contains("127.0.0.1"));
    }
    assert_eq!(fs::read_to_string(&user)?, settings);
    assert!(!root.join("settings.json").exists());
    Ok(())
}

#[tokio::test]
#[ignore = "requires Google's Antigravity CLI (agy) on PATH"]
async fn antigravity_native_account_launch_needs_no_gateway_or_key() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let run = |args: &[&str]| {
        let mut command = isolated_cli(root);
        command
            .env("AGY_ADC_AUTH", "true")
            .env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")
            .env("GEMINI_API_KEY", "unrelated")
            .env("GOOGLE_GEMINI_BASE_URL", "http://127.0.0.1:1")
            .args(["agent", "agy", "--"])
            .args(args);
        command
    };
    let version = timeout(Duration::from_secs(15), run(&["--version"]).output()).await??;
    ensure!(
        version.status.success(),
        "{}",
        String::from_utf8_lossy(&version.stderr)
    );
    let usage = timeout(Duration::from_secs(15), run(&["usage", "--json"]).output()).await??;
    ensure!(
        !usage.status.success() && String::from_utf8_lossy(&usage.stderr).contains("sign in"),
        "unexpected usage response"
    );
    assert!(!root.join("settings.json").exists());
    Ok(())
}

#[tokio::test]
async fn web_register_creates_the_default_route_and_preserves_existing_providers() -> Result<()> {
    let root = tempfile::tempdir()?;
    let cli = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_crabforge-cli"));
        command
            .arg("--data-dir")
            .arg(root.path())
            .kill_on_drop(true);
        command
    };
    for _ in 0..2 {
        let result = cli()
            .args(["web", "deepseek", "--register"])
            .output()
            .await?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            std::str::from_utf8(&result.stdout)?.trim(),
            "deepseek-web/deepseek-web"
        );
    }
    let config = config::load(root.path())?;
    assert_eq!(config.providers.len(), 1);
    assert_eq!(
        config.providers[0].web_site,
        Some(crabforge_core::webchat::Site::DeepSeek)
    );

    let previous = config::snapshot(root.path())?;
    let conflicting = json!({"providers":[{"id":"deepseek-web","models":["custom"],"endpoints":{"chat":"https://example.com/v1"}}]});
    config::save(root.path(), &previous, &conflicting.to_string())?;
    let before = config::snapshot(root.path())?;
    let result = cli()
        .args(["web", "deepseek", "--register"])
        .output()
        .await?;
    assert!(!result.status.success());
    assert_eq!(before, config::snapshot(root.path())?);
    Ok(())
}

#[tokio::test]
async fn synced_relay_catalog_preserves_native_protocols_across_gateways() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let refreshed_catalog = format!("http://{}/catalog-v2", listener.local_addr()?);
    let upstream = Router::new().route(
        "/v1/responses",
        post(|Incoming { body: payload, .. }| async move {
            let body: Value = nextjson::from_slice(&payload).unwrap();
            assert_eq!(body["model"], json!("r"));
            assert_eq!(body["previous_response_id"], json!("earlier"));
            Json(json!({"id":"native-response","object":"response"}))
        }),
    );
    let upstream = upstream.route(
        "/catalog-v2",
        crabforge_test_support::server::get(|_| async {
            Json(json!({"data":[{"id":"one/r"},{"id":"new"}]}))
        }),
    );
    let mock =
        tokio::spawn(
            async move { crabforge_test_support::server::serve(listener, upstream).await },
        );
    let remote = tempfile::tempdir()?;
    let local = tempfile::tempdir()?;
    let settings = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"one","models":["r"],"endpoints":{"responses":base}},
        {"id":"two","models":["c"],"endpoints":{"chat":base}}],
        "groups":{"preferred":["one/r"],"mixed":["one/r","two/c"]}});
    config::save(
        remote.path(),
        &config::snapshot(remote.path())?,
        &settings.to_string(),
    )?;
    let remote_gateway = Service::start(remote.path()).await?;
    let remote_base = format!("http://{}/v1", remote_gateway.addr);
    let remote_key = config::token(remote.path())?;
    let var = "CRABFORGE_TEST_REMOTE_CATALOG_TOKEN";
    let settings = json!({"listen":"127.0.0.1:0","providers":[{"id":"relay","models":["placeholder"],"key_env":var,"endpoints":{"chat":remote_base,"responses":remote_base}}]});
    config::save(
        local.path(),
        &config::snapshot(local.path())?,
        &settings.to_string(),
    )?;
    let cli = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_carbforge-cli"));
        c.arg("--data-dir")
            .arg(local.path())
            .env(var, &remote_key)
            .kill_on_drop(true);
        c
    };
    let out = cli().args(["models", "relay", "--sync"]).output().await?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let settings = config::load(local.path())?;
    let protocols =
        crabforge_core::gateway::native_protocols(&settings, &settings.resolved_groups())?;
    for id in ["relay/one/r", "relay/group/preferred"] {
        assert_eq!(protocols[id].pi_api(), "openai-responses");
    }
    assert_eq!(protocols["relay/two/c"].pi_api(), "openai-completions");
    assert_eq!(
        protocols["relay/group/mixed"].pi_api(),
        "openai-completions"
    );
    let mut local_gateway = cli().arg("serve").stderr(Stdio::piped()).spawn()?;
    use tokio::io::{AsyncBufReadExt, BufReader};
    let mut lines = BufReader::new(local_gateway.stderr.take().unwrap()).lines();
    let addr = timeout(Duration::from_secs(15), async {
        while let Some(s) = lines.next_line().await? {
            if let Some(url) = s.strip_prefix("HTTP ") {
                return Ok(url.to_owned());
            }
        }
        anyhow::bail!("local gateway exited before startup")
    })
    .await??;
    let client = crabforge_test_support::Client::default();
    let key = config::token(local.path())?;
    let base = addr.trim_end_matches("/v1");
    let response = client
        .get(format!("{base}/v1/models/relay/group/preferred"))
        .bearer_auth(&key)
        .send()
        .await?
        .error_for_status()?;
    let info: Value = nextjson::from_slice(&response.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(info["preferred_endpoint"], json!("/v1/responses"));
    assert_eq!(info["native_endpoints"], json!(["/v1/responses"]));
    let mixed: Value = nextjson::from_slice(
        &client
            .get(format!("{base}/v1/models/relay/group/mixed"))
            .bearer_auth(&key)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?,
    )
    .map_err(anyhow::Error::msg)?;
    assert_eq!(mixed["native_endpoints"], json!([]));
    assert!(mixed.get("preferred_endpoint").is_none());
    let request =
        json!({"model":"relay/group/preferred","input":"next","previous_response_id":"earlier"});
    let response = client
        .post(format!("{base}/v1/responses"))
        .bearer_auth(key)
        .header("content-type", "application/json")
        .body(request.to_string())
        .send()
        .await?
        .error_for_status()?;
    let body: Value = nextjson::from_slice(&response.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(body["id"], json!("native-response"));
    local_gateway.kill().await?;
    let mut changed = config::load(local.path())?;
    changed.providers[0].endpoints.models_url = refreshed_catalog;
    config::save(
        local.path(),
        &config::snapshot(local.path())?,
        &changed.to_json()?,
    )?;
    let sync = cli().args(["models", "relay", "--sync"]).output().await?;
    assert!(
        sync.status.success(),
        "{}",
        String::from_utf8_lossy(&sync.stderr)
    );
    let synced = config::load(local.path())?;
    assert_eq!(synced.providers[0].models.len(), 2);
    assert!(synced.providers[0].models.iter().any(|id| id == "one/r"));
    assert!(synced.providers[0].models.iter().any(|id| id == "new"));
    assert!(synced.providers[0].model_protocols.is_empty());
    remote_gateway.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn every_advertised_agent_root_forwards_and_records_its_own_name() -> Result<()> {
    let root = tempfile::tempdir()?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let app = Router::new().route("/v1/embeddings", post(|_| async { "fixture" }));
    let upstream =
        tokio::spawn(async move { crabforge_test_support::server::serve(listener, app).await });
    let mut cfg = json!({"listen":"127.0.0.1:0", "providers":[{"id":"local","endpoints":{"chat":base},"models":["m"]}]});
    fs::write(root.path().join("settings.json"), cfg.to_string())?;
    let service = Service::start(root.path()).await?;
    cfg.as_object_mut()
        .unwrap()
        .insert("listen".into(), json!(service.addr.to_string()));
    fs::write(root.path().join("settings.json"), cfg.to_string())?;
    let out = Command::new(env!("CARGO_BIN_EXE_carbforge-cli"))
        .arg("--data-dir")
        .arg(root.path())
        .arg("agents")
        .output()
        .await?;
    assert!(out.status.success());
    let advertised = String::from_utf8(out.stdout)?;
    let client = crabforge_test_support::Client::default();
    let key = config::token(root.path())?;
    let mut ids = std::collections::HashSet::new();
    for row in advertised.lines() {
        let (name, url) = row.split_once('\t').context("invalid agent listing")?;
        assert!(ids.insert(url));
        let response = client
            .post(format!("{url}/v1/embeddings"))
            .header("user-agent", "curl/8.0")
            .bearer_auth(&key)
            .body(r#"{"model":"local/m","input":"fixture"}"#)
            .send()
            .await?
            .error_for_status()?;
        assert_eq!(response.text().await?, "fixture");
        assert_eq!(
            service
                .history
                .lock()
                .unwrap()
                .back()
                .unwrap()
                .agent
                .as_deref(),
            Some(name)
        );
    }
    assert_eq!(ids.len(), crabforge_core::agents::CLIENTS.len());
    for (ua, expected) in [
        ("Cursor-Local/1.0", "Cursor Private Inference"),
        ("Pi-Desktop/1.2", "PI-Desktop"),
        ("codex_cli_rs/0.160.0 (Windows)", "Codex"),
        ("DimAgent/0.5.29", "DimCode"),
        ("dimcode-alpha/0.1.0", "Dim"),
        ("githubcopilotchat/1", "VS Code"),
        ("KIMI-CODE-CLI/2.8.0", "Kimi Code"),
        ("GeminiCLI/0.73.0/local/m (win32)", "Gemini CLI"),
        ("Python-urllib/3.12", "Python-urllib"),
    ] {
        client
            .post(format!("http://{}/v1/embeddings", service.addr))
            .header("user-agent", ua)
            .bearer_auth(&key)
            .body(r#"{"model":"local/m","input":"fixture"}"#)
            .send()
            .await?
            .error_for_status()?;
        assert_eq!(
            service
                .history
                .lock()
                .unwrap()
                .back()
                .unwrap()
                .agent
                .as_deref(),
            Some(expected)
        );
    }
    let native = "n".repeat(140);
    for (name, value, session, original) in [
        (
            "x-conversation-id",
            "thread",
            Some("thread"),
            Some("thread"),
        ),
        (
            "x-deepseek-harness-session-id",
            native.as_str(),
            Some(&native[..128]),
            Some(&native[..128]),
        ),
        ("x-crabforge-session", "local", Some("local"), None),
        ("x-conversation-request-id", "only-a-turn", None, None),
    ] {
        let response = client
            .post(format!("http://{}/v1/embeddings", service.addr))
            .bearer_auth(&key)
            .header(name, value)
            .body(r#"{"model":"m","input":"fixture"}"#)
            .send()
            .await?
            .error_for_status()?;
        assert_eq!(
            response
                .headers()
                .get("x-crabforge-session")
                .and_then(|v| v.to_str().ok()),
            session
        );
        let history = service.history.lock().unwrap();
        let attempt = history.back().unwrap();
        assert_eq!(attempt.session.as_deref(), session);
        assert_eq!(attempt.native_session.as_deref(), original);
    }
    service.stop().await;
    upstream.abort();
    Ok(())
}

#[tokio::test]
#[ignore = "requires the Codex CLI on PATH"]
async fn codex_exec_receives_assistant_text_through_the_gateway() -> Result<()> {
    client_round(
        "codex",
        "Codex",
        "responses",
        "v1",
        responses_stream(),
        &[
            "exec",
            "--skip-git-repo-check",
            "--sandbox",
            "read-only",
            "Please say hello.",
        ],
    )
    .await
}

fn responses_stream() -> Router {
    Router::new().route("/v1/responses",post(|Incoming {headers, body: bytes, ..}|async move {
        assert!(!headers.contains_key("authorization"));
        let request:Value=nextjson::from_slice(&bytes).unwrap();
        assert_eq!(request["model"],json!("m"));assert_eq!(request["stream"],json!(true));
        let item=json!({"type":"message","id":"msg_fixture","role":"assistant","status":"completed","content":[{"type":"output_text","text":"CRABFORGE_FIXTURE_REPLY","annotations":[]}]});
        let response=json!({"id":"resp_fixture","object":"response","model":"m","created_at":1700000000,"status":"completed","output":[item],"usage":{"input_tokens":12,"output_tokens":2,"total_tokens":14}});
        let mut frames=String::new();
        for event in [json!({"type":"response.created","response":{"id":"resp_fixture","object":"response","status":"in_progress","output":[]}}),json!({"type":"response.output_item.added","output_index":0,"item":{"type":"message","id":"msg_fixture","role":"assistant","content":[]}}),json!({"type":"response.output_text.delta","item_id":"msg_fixture","output_index":0,"content_index":0,"delta":"CRABFORGE_FIXTURE_REPLY"}),json!({"type":"response.output_item.done","output_index":0,"item":item}),json!({"type":"response.completed","response":response})] {
            frames.push_str(&format!("event: {}\ndata: {event}\n\n",event["type"].as_str().unwrap()));
        }
        ([("content-type","text/event-stream")],frames)
    }))
}

fn gemini_stream() -> Router {
    Router::new().route("/v1beta/models/m:streamGenerateContent",post(|_|async {
        let reply=json!({"candidates":[{"content":{"role":"model","parts":[{"text":"CRABFORGE_FIXTURE_REPLY"}]},"index":0,"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":3,"candidatesTokenCount":2,"totalTokenCount":5},"modelVersion":"m"});
        ([("content-type","text/event-stream")],format!("data: {reply}\r\n\r\n"))
    }))
}

#[tokio::test]
async fn gemini_saved_launch_checks_the_current_route_and_preserves_foreign_settings() -> Result<()>
{
    use crabforge_core::client_setup::{Client, saved_launch};
    let guard = tempfile::tempdir()?;
    let root = guard.path();
    let settings = json!({"listen":"127.0.0.1:3330","providers":[{"id":"local","models":["m","bad?name"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]});
    config::save(root, &config::snapshot(root)?, &settings.to_string())?;
    let setup = |model: &str| {
        let mut command = isolated_cli(root);
        command.args(["client-setup", "gemini", "--model", model]);
        command
    };
    let file = root.join("gemini-gateway.json");
    assert!(!setup("local/bad?name").output().await?.status.success());
    assert!(!file.exists());
    assert!(setup("local/m").output().await?.status.success());
    let original = fs::read(&file)?;
    let cfg = config::load(root)?.renamed_model_id("local/m", Some("renamed"))?;
    let launch = |cfg: &config::Config| saved_launch(root, cfg, Client::Gemini, None);
    assert_eq!(launch(&cfg)?.1, "local/renamed");
    let mut changed = cfg.clone();
    changed.listen = "192.0.2.1:3330".parse()?;
    assert!(launch(&changed).is_err());
    changed.listen = cfg.listen;
    changed.disabled_providers.insert("local".into());
    assert!(launch(&changed).is_err());
    assert_eq!(fs::read(&file)?, original);
    for invalid in [
        r#"{"model":"local/m","model":"not-for-output","effort":""}"#,
        r#"{"model":"local/m","effort":"high"}"#,
        r#"{"model":"local/m","effort":"","models":["local/other"]}"#,
        r#"{"model":"local/m","effort":"","key":"not-for-output"}"#,
    ] {
        fs::write(&file, invalid)?;
        assert!(launch(&cfg).is_err());
        let result = setup("local/m").output().await?;
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("not-for-output"));
        assert_eq!(fs::read_to_string(&file)?, invalid);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires Google's Gemini CLI on PATH"]
async fn gemini_cli_streams_with_an_isolated_gateway_profile() -> Result<()> {
    client_round(
        "gemini",
        "Gemini CLI",
        "gemini",
        "v1beta",
        gemini_stream(),
        &["--approval-mode", "plan", "-p", "Please say hello."],
    )
    .await
}

#[tokio::test]
#[ignore = "requires Google's Antigravity CLI (agy) on PATH"]
async fn antigravity_translates_tools_and_reasoning_across_gateway_protocols() -> Result<()> {
    let schema = |body: &Value, path: &str| {
        let tools = body["tools"].as_array().unwrap();
        assert!(!tools.is_empty());
        assert!(
            tools
                .iter()
                .all(|tool| !tool.to_string().contains("parametersJsonSchema"))
        );
        assert!(
            tools
                .iter()
                .any(|tool| tool.pointer(path).is_some_and(Value::is_object))
        );
    };
    for (protocol, upstream) in [
        (
            "chat",
            observed_chat(move |body| {
                schema(body, "/function/parameters/properties");
                assert!(body.get("reasoning_effort").is_none());
            }),
        ),
        ("responses", responses_stream()),
        (
            "anthropic",
            observed_messages(move |body| {
                schema(body, "/input_schema/properties");
                assert_eq!(body.pointer("/thinking/budget_tokens"), Some(&json!(32000)));
            }),
        ),
    ] {
        client_round(
            "agy",
            "Antigravity CLI",
            protocol,
            "v1",
            upstream,
            &["--print", "Please say hello.", "--print-timeout", "30s"],
        )
        .await
        .with_context(|| format!("agy {protocol}"))?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires Google's Antigravity CLI (agy) on PATH"]
async fn antigravity_streams_gemini_and_loads_project_http_mcp() -> Result<()> {
    use crabforge_test_support::server::{IntoResponse, StatusCode};
    use std::sync::atomic::{AtomicBool, Ordering};

    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let upstream = listener.local_addr()?;
    let initialized = AtomicBool::new(false);
    let tools_listed = AtomicBool::new(false);
    let marker_seen = AtomicBool::new(false);
    let high = std::sync::Arc::new(AtomicBool::new(false));
    let observed = high.clone();
    let app = Router::new()
        .route("/v1beta/models/m:streamGenerateContent", post(move |Incoming { body, .. }| {
            let observed=observed.clone();
            async move {
            let prompt = String::from_utf8_lossy(&body);
            assert!(prompt.contains("CRABFORGE_PROJECT_INSTRUCTIONS"));
            assert!(prompt.contains("CRABFORGE_USER_INSTRUCTIONS"));
            let request:Value=nextjson::from_slice(&body).unwrap();
            if request.pointer("/generationConfig/thinkingConfig/thinkingLevel").and_then(Value::as_str).is_some_and(|s|s.eq_ignore_ascii_case("high")) {
                observed.store(true,Ordering::Relaxed);
            }
            if prompt.contains("CRABFORGE_TRIGGER_UPSTREAM_ERROR") {
                return (StatusCode::BAD_REQUEST, Json(json!({"error":{"code":400,"status":"INVALID_ARGUMENT","message":"CRABFORGE_FIXTURE_REJECTION"}}))).into_response();
            }
            let first = json!({"candidates":[{"index":0,"content":{"role":"model","parts":[{"text":"CRABFORGE_"}]}}]});
            let last = json!({"candidates":[{"index":0,"content":{"role":"model","parts":[{"text":"FIXTURE_REPLY"}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":3,"candidatesTokenCount":2,"totalTokenCount":5}});
            ([ ("content-type", "text/event-stream") ], format!("data: {first}\n\ndata: {last}\n\n")).into_response()
        }}));
    let flags = std::sync::Arc::new((initialized, tools_listed, marker_seen));
    let app = app.route("/mcp", post({
        let flags = flags.clone();
        move |Incoming { headers, body, .. }| {
            let flags = flags.clone();
            async move {
                assert_eq!(headers.get("x-crabforge-fixture").unwrap().to_str().unwrap(), "project-mcp");
                let req: Value = nextjson::from_slice(&body).unwrap();
                let id = req.get("id").cloned();
                let result = match req["method"].as_str() {
                    Some("initialize") => {
                        flags.0.store(true, Ordering::Relaxed);
                        json!({"protocolVersion": req["params"]["protocolVersion"], "capabilities":{"tools":{}}, "serverInfo":{"name":"crabforge-fixture","version":"1"}})
                    }
                    Some("tools/list") => {
                        flags.1.store(true, Ordering::Relaxed);
                        json!({"tools":[{"name":"fixture_status","description":"Read fixture status","inputSchema":{"type":"object","properties":{}}}]})
                    }
                    Some("notifications/initialized") => {
                        flags.2.store(true, Ordering::Relaxed);
                        return StatusCode::ACCEPTED.into_response();
                    }
                    _ => json!({}),
                };
                if let Some(id) = id {
                    Json(json!({"jsonrpc":"2.0", "id":id, "result":result})).into_response()
                } else {
                    StatusCode::ACCEPTED.into_response()
                }
            }
        }
    }));
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let native_settings = root.join(".gemini/antigravity-cli/settings.json");
    fs::create_dir_all(native_settings.parent().unwrap())?;
    let original = "{\n  \"model\": \"gemini-3.8-flash\"\n}\n";
    fs::write(&native_settings, original)?;
    let desktop = root.join(".gemini/config/config.json");
    fs::create_dir_all(desktop.parent().unwrap())?;
    let desktop_settings = r#"{"gateway":{"enabled":true,"url":"http://127.0.0.1:1/desktop","wireProtocol":"openai"},"models":{"list":[{"modelId":"desktop","displayName":"Other"}]}}"#;
    fs::write(&desktop, desktop_settings)?;
    let user_instructions = root.join(".gemini/config/GEMINI.md");
    let source = root.join("user.md");
    fs::write(&source, "CRABFORGE_USER_INSTRUCTIONS\n")?;
    let result = isolated_cli(root)
        .args(["user-instructions", "agy", "--from"])
        .arg(&source)
        .output()
        .await?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let saved_instructions = fs::read(&user_instructions)?;
    fs::write(root.join("AGENTS.md"), "CRABFORGE_PROJECT_INSTRUCTIONS\n")?;
    fs::create_dir(root.join(".agents"))?;
    let mcp = root.join(".agents/mcp_config.json");
    let mcp_body = json!({"mcpServers":{"fixture":{"serverUrl": format!("http://{upstream}/mcp"), "headers":{"x-crabforge-fixture":"project-mcp"}}}}).to_string();
    fs::write(&mcp, &mcp_body)?;

    let endpoint = format!("http://{upstream}/v1beta");
    let mut cfg = config::Config::parse(&json!({"listen":"127.0.0.1:0", "providers":[
        {"id":"local", "models":["m","m:low"],"model_reasoning_levels":{"m":["low","high"]}, "endpoints":{"gemini":endpoint}},
        {"id":"models", "models":["team's model"], "model_ids":{"team's model":"m"}, "endpoints":{"gemini":endpoint}}
    ]}).to_string())?;
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    let gateway = Service::start(root).await?;
    cfg.listen = gateway.addr;
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;

    let setup = isolated_cli(root)
        .args(["client-setup", "agy", "--model", "local/m:high"])
        .output()
        .await?;
    ensure!(
        setup.status.success(),
        "{}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let (settings, selected) = crabforge_core::client_setup::agy::launch(root, &cfg, None)?;
    let menu: Value = nextjson::from_slice(&fs::read(settings.path())?).unwrap();
    let choices = &menu["customModelsConfig"]["customModels"];
    assert_eq!(
        choices["crabforge/local/m:low"]["modelName"],
        json!("gemini-api://local/m:low")
    );
    assert_eq!(selected, "crabforge/local/m:high");
    drop(settings);
    for (model, flag, reason) in [
        ("local/m:high", "--effort=low", "conflicts"),
        ("local/m", "--effort=medium", "unavailable"),
    ] {
        let out = isolated_cli(root)
            .args(["agent", "agy", model, "--", flag, "--version"])
            .output()
            .await?;
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains(reason));
    }
    assert!(gateway.attempts().1.is_empty());
    for (selection, prompt, expected, success) in [
        (
            "local/m",
            "Please say hello.",
            "CRABFORGE_FIXTURE_REPLY",
            true,
        ),
        (
            "local/m",
            "CRABFORGE_TRIGGER_UPSTREAM_ERROR",
            "CRABFORGE_FIXTURE_REJECTION",
            false,
        ),
        (
            "local/m:high",
            "Please say hello.",
            "CRABFORGE_FIXTURE_REPLY",
            true,
        ),
        (
            "local/m",
            "explicit effort",
            "CRABFORGE_FIXTURE_REPLY",
            true,
        ),
        ("--saved", "usage", "CRABFORGE_FIXTURE_REPLY", true),
        (
            "models/team's model",
            "name with a space",
            "CRABFORGE_FIXTURE_REPLY",
            true,
        ),
    ] {
        high.store(false, Ordering::Relaxed);
        let out = timeout(
            Duration::from_secs(45),
            isolated_cli(root)
                .env("AGY_ADC_AUTH", "true")
                .env("AGY_LLM_GATEWAY_API_KEY", "unrelated")
                .env("GOOGLE_GENAI_USE_VERTEXAI", "true")
                .env("GOOGLE_API_KEY", "unrelated")
                .env("GOOGLE_GEMINI_BASE_URL", "http://127.0.0.1:1")
                .args(["agent", "antigravity", selection, "--"])
                .args((prompt == "explicit effort").then_some("--effort=high"))
                .args(["--print", prompt, "--print-timeout", "30s"])
                .output(),
        )
        .await??;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success() == success
                && (stdout.contains(expected) || stderr.contains(expected)),
            "{stdout}\n{stderr}"
        );
        if matches!(selection, "--saved" | "local/m:high") || prompt == "explicit effort" {
            assert!(
                high.load(Ordering::Relaxed),
                "agy omitted the selected effort for {selection}"
            );
        }
    }
    assert!(flags.0.load(Ordering::Relaxed));
    assert!(flags.1.load(Ordering::Relaxed));
    assert!(flags.2.load(Ordering::Relaxed));
    assert_eq!(fs::read_to_string(native_settings)?, original);
    assert_eq!(fs::read_to_string(desktop)?, desktop_settings);
    assert_eq!(fs::read(&user_instructions)?, saved_instructions);
    let restored = isolated_cli(root)
        .args(["user-instructions", "antigravity", "--restore"])
        .output()
        .await?;
    ensure!(
        restored.status.success(),
        "{}",
        String::from_utf8_lossy(&restored.stderr)
    );
    assert!(!user_instructions.exists());
    assert_eq!(fs::read_to_string(mcp)?, mcp_body);
    assert_eq!(
        fs::read_to_string(root.join("AGENTS.md"))?,
        "CRABFORGE_PROJECT_INSTRUCTIONS\n"
    );
    let (_, attempts) = gateway.attempts();
    let recorded = nextjson::to_string(&attempts).map_err(anyhow::Error::msg)?;
    assert!(
        attempts
            .iter()
            .any(|a| a.model == "models/team's model" && a.status == 200),
        "{recorded}"
    );
    assert!(
        attempts
            .iter()
            .filter(
                |attempt| attempt.agent.as_deref() == Some("Antigravity CLI")
                    && attempt.model == "local/m"
                    && attempt.status == 200
            )
            .count()
            >= 2,
        "Unexpected gateway attempts: {recorded}"
    );
    assert!(
        attempts.iter().any(|attempt| {
            attempt.agent.as_deref() == Some("Antigravity CLI")
                && attempt.model == "local/m"
                && attempt.status == 400
        }),
        "Unexpected gateway attempts: {recorded}"
    );
    gateway.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
#[ignore = "requires the Claude Code CLI on PATH"]
async fn claude_receives_text_through_the_gateway() -> Result<()> {
    client_round(
        "claude",
        "Claude Code",
        "anthropic",
        "v1",
        messages_stream(),
        &["-p", "Please say hello.", "--tools", "", "--settings", r#"{"env":{"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC":"1"},"includeCoAuthoredBy":false}"#],
    )
    .await
}

#[tokio::test]
#[ignore = "requires the Claude Code CLI on PATH"]
async fn claude_saved_profile_sends_the_selected_effort() -> Result<()> {
    use tokio::io::AsyncWriteExt;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let upstream = listener.local_addr()?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app = observed_messages(move |req| {
        let _ = tx.send(req.clone());
    });
    let server = tokio::spawn(crabforge_test_support::server::serve(listener, app));
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let mut cfg = json!({"listen":"127.0.0.1:0","providers":[{
        "id":"local", "models":["claude-opus-4-6","m"],
        "model_reasoning_levels":{"claude-opus-4-6":["low","medium","high","max"],"m":["low","high"]},
        "endpoints":{"anthropic":format!("http://{upstream}/v1")}
    }]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let service = Service::start(root).await?;
    cfg.as_object_mut()
        .unwrap()
        .insert("listen".into(), json!(service.addr.to_string()));
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    fs::create_dir_all(root.join("project/.claude"))?;
    fs::write(
        root.join("project/.claude/settings.json"),
        r#"{"env":{"ANTHROPIC_BASE_URL":"http://127.0.0.1:1","ANTHROPIC_API_KEY":"project-fixture"}}"#,
    )?;
    let setup = isolated_cli(root)
        .args(["client-setup", "claude", "--model", "local/claude-opus-4-6"])
        .output()
        .await?;
    ensure!(
        setup.status.success(),
        "{}",
        String::from_utf8_lossy(&setup.stderr)
    );
    for (model, effort) in [
        ("claude-opus-4-6", "low"),
        ("claude-opus-4-6", "max"),
        ("m", "high"),
        ("m", "low"),
    ] {
        for (field, value) in [
            ("model", format!("local/{model}")),
            ("effort", effort.to_owned()),
        ] {
            let mut picker = isolated_cli(root)
                .args(["mcp", "settings"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;
            let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"set_agent_model","arguments":{"agent":"claude","field":field,"value":value}}});
            picker
                .stdin
                .take()
                .unwrap()
                .write_all(format!("{request}\n").as_bytes())
                .await?;
            let reply = timeout(Duration::from_secs(10), picker.wait_with_output()).await??;
            let reply: Value = nextjson::from_slice(&reply.stdout).map_err(anyhow::Error::msg)?;
            assert_eq!(
                reply.pointer("/result/isError"),
                Some(&json!(false)),
                "{field} {value}: {reply}"
            );
        }
        let mut profile = root.join(".claude/crabforge.settings.json");
        let inherited = model == "m" && effort == "low";
        if inherited {
            // A changed catalog may no longer offer the saved global level.
            let mut doc = nextjson::from_slice::<Value>(&fs::read(&profile)?).unwrap();
            *doc.get_mut("effortLevel").unwrap() = json!("medium");
            fs::write(&profile, doc.to_string())?;
        }
        let mut launch = isolated_cli(root);
        launch
            .current_dir(root.join("project"))
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .env("CLAUDE_CODE_OAUTH_TOKEN", "unrelated")
            .args(["agent", "claude", "--saved"]);
        if inherited {
            let custom = root.join("custom profile.json");
            fs::rename(&profile, &custom)?;
            launch.arg("--profile").arg(&custom);
            profile = custom;
        }
        let before = fs::read(&profile)?;
        let out = timeout(
            Duration::from_secs(60),
            launch
                .args(["--", "-p", "Please say hello.", "--tools", ""])
                .output(),
        )
        .await??;
        ensure!(
            out.status.success()
                && String::from_utf8_lossy(&out.stdout).contains("CRABFORGE_FIXTURE_REPLY"),
            "{} {}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        assert_eq!(before, fs::read(profile)?);
        let mut requests = Vec::new();
        while let Ok(req) = rx.try_recv() {
            requests.push((
                req.get("model").cloned(),
                req.pointer("/output_config/effort").cloned(),
            ));
        }
        assert!(
            requests.contains(&(Some(json!(model)), Some(json!(effort)))),
            "{model} {effort} got {requests:?}"
        );
    }
    server.abort();
    Ok(())
}

fn messages_stream() -> Router {
    observed_messages(|_| {})
}

fn observed_messages(observe: impl Fn(&Value) + Send + Sync + Clone + 'static) -> Router {
    let handler = move |Incoming { body, .. }| {
        let req: Value = nextjson::from_slice(&body).unwrap();
        observe(&req);
        async move {
            let mut message = json!({
                "id":"msg_fixture", "type":"message", "role":"assistant", "model":"m",
                "content":[{"type":"text","text":"CRABFORGE_FIXTURE_REPLY"}],
                "stop_reason":"end_turn", "stop_sequence":null, "usage":{"input_tokens":3,"output_tokens":2}
            });
            if req["stream"] != json!(true) {
                return ([("content-type", "application/json")], message.to_string());
            }
            *message.get_mut("content").unwrap() = json!([]);
            *message.get_mut("stop_reason").unwrap() = Value::Null;
            *message
                .get_mut("usage")
                .unwrap()
                .get_mut("output_tokens")
                .unwrap() = json!(0);
            let mut frames = String::new();
            for event in [
                json!({"type":"message_start","message":message}),
                json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"CRABFORGE_FIXTURE_REPLY"}}),
                json!({"type":"content_block_stop","index":0}),
                json!({"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":2}}),
                json!({"type":"message_stop"}),
            ] {
                let name = event["type"].as_str().unwrap();
                frames.push_str(&format!("event: {name}\ndata: {event}\n\n"));
            }
            ([("content-type", "text/event-stream")], frames)
        }
    };
    Router::new().route("/v1/messages", post(handler))
}

#[tokio::test]
#[ignore = "requires the Goose CLI on PATH"]
async fn goose_receives_text_through_the_gateway() -> Result<()> {
    let app = Router::new().route("/v1/chat/completions", post(|Incoming {body: bytes, ..}| async move {
        let req: Value = nextjson::from_slice(&bytes).unwrap();
        assert_eq!(req["model"], json!("m"));
        if req.get("stream").and_then(Value::as_bool) == Some(true) {
            let chunk = json!({"id":"chat-goose","object":"chat.completion.chunk","created":1,"model":"m","choices":[{"index":0,"delta":{"role":"assistant","content":"CRABFORGE_FIXTURE_REPLY"},"finish_reason":"stop"}]});
            ([("content-type","text/event-stream")],format!("data: {chunk}\n\ndata: [DONE]\n\n"))
        } else {
            let reply = json!({"id":"chat-goose","object":"chat.completion","created":1,"model":"m","choices":[{"index":0,"message":{"role":"assistant","content":"CRABFORGE_FIXTURE_REPLY"},"finish_reason":"stop"}],"usage":{"prompt_tokens":2,"completion_tokens":1,"total_tokens":3}});
            ([("content-type","application/json")],reply.to_string())
        }
    }));
    client_round(
        "goose",
        "Goose",
        "chat",
        "v1",
        app,
        &[
            "run",
            "--no-profile",
            "--no-session",
            "--max-turns",
            "1",
            "-t",
            "Please say hello.",
        ],
    )
    .await
}

#[tokio::test]
#[ignore = "requires the OpenCode V2 CLI on PATH"]
async fn opencode_receives_text_through_the_gateway() -> Result<()> {
    client_round(
        "opencode",
        "OpenCode",
        "chat",
        "v1",
        chat_stream(),
        &["run", "Please say hello."],
    )
    .await
}

#[tokio::test]
#[ignore = "requires the GitHub Copilot CLI on PATH"]
async fn copilot_uses_the_gateway_in_offline_mode() -> Result<()> {
    client_round(
        "copilot",
        "Copilot CLI",
        "chat",
        "v1",
        chat_stream(),
        &["-p", "Please say hello."],
    )
    .await
}

#[tokio::test]
#[ignore = "requires the MiMo Code CLI on PATH"]
async fn mimocode_receives_text_through_the_gateway() -> Result<()> {
    client_round(
        "mimocode",
        "MiMo Code",
        "chat",
        "v1",
        chat_stream(),
        &["run", "Please say hello."],
    )
    .await
}

#[tokio::test]
#[ignore = "requires the omp CLI and its Bun runtime on PATH"]
async fn omp_receives_text_through_the_gateway() -> Result<()> {
    for (protocol, prefix, app) in [
        ("chat", "v1", chat_stream()),
        ("responses", "v1", responses_stream()),
        ("anthropic", "v1", messages_stream()),
        ("gemini", "v1beta", gemini_stream()),
    ] {
        client_round(
            "omp",
            "omp",
            protocol,
            prefix,
            app,
            &["--offline", "--no-session", "-p", "Please say hello."],
        )
        .await
        .with_context(|| format!("omp on {protocol}"))?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires the omp CLI and its Bun runtime on PATH"]
async fn omp_discovers_profiles_and_writes_the_directory_selected_by_native_flags() -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let profiles = root.join("custom-omp/profiles");
    for name in ["existing", "Bad", "default"] {
        fs::create_dir_all(profiles.join(name))?;
    }
    fs::write(profiles.join("notes"), "personal")?;
    let cfg = json!({"providers":[{"id":"local", "endpoints":{"chat":"http://127.0.0.1:1/v1"}, "models":["m"]}]});
    fs::write(root.join("settings.json"), cfg.to_string())?;
    let cli = || {
        let mut c = isolated_cli(root);
        c.env("PI_CONFIG_DIR", "custom-omp")
            .env("OMP_PROFILE", "active")
            .env("PI_PROFILE", "ignored")
            .env("PI_CODING_AGENT_DIR", root.join("personal-pi"));
        c
    };
    let listing = cli().arg("omp-profiles").output().await?;
    assert!(
        listing.status.success(),
        "{}",
        String::from_utf8_lossy(&listing.stderr)
    );
    let rows = String::from_utf8(listing.stdout)?;
    assert_eq!(
        rows.lines()
            .map(|r| r.split('\t').take(2).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        [
            ["default", "available"],
            ["active", "active"],
            ["existing", "available"]
        ]
    );
    for (args, path) in [
        (
            vec![
                "--profile=wrapper",
                "--",
                "--offline",
                "--profile",
                "existing",
                "--version",
            ],
            profiles.join("existing/agent/models.yml"),
        ),
        (
            vec!["--profile=default", "--", "--version"],
            root.join("agents/omp/models.yml"),
        ),
        (
            vec!["--profile=", "--", "--version"],
            root.join("agents/omp/models.yml"),
        ),
    ] {
        let out = cli()
            .args(["agent", "omp", "local/m"])
            .args(args)
            .output()
            .await?;
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(fs::read_to_string(path)?.contains("local/m"));
    }
    let invalid = cli()
        .args([
            "agent",
            "omp",
            "local/m",
            "--profile=../bad",
            "--",
            "--version",
        ])
        .output()
        .await?;
    assert!(!invalid.status.success());
    assert!(
        !profiles.join("wrapper").exists()
            && !profiles.join("active/agent/models.yml").exists()
            && !root.join("personal-pi/models.yml").exists()
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires the omp CLI and its Bun runtime on PATH"]
async fn omp_reads_advisor_choices_and_resets_from_the_named_profile() -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let settings = |args: &[&str]| {
        let mut c = isolated_cli(root);
        c.env("PI_CONFIG_DIR", "advisor-test")
            .args(["omp-advisor", "--profile", "work"])
            .args(args);
        c
    };
    let layer = || async {
        let native = crabforge_core::agents::omp_profiles::installed()?;
        let mut c = isolated_command(Command::from(native), root);
        let output = timeout(
            Duration::from_secs(45),
            c.env("PI_CONFIG_DIR", "advisor-test")
                .args([
                    "--profile",
                    "work",
                    "config",
                    "list",
                    "--scope",
                    "global",
                    "--json",
                ])
                .output(),
        )
        .await??;
        anyhow::ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        anyhow::Ok(nextjson::from_slice::<Value>(&output.stdout).map_err(anyhow::Error::msg)?)
    };
    for (args, expected) in [
        (
            vec!["--review=agent-end", "--wait=1", "--wake=concern"],
            Some(true),
        ),
        (vec!["--review=off"], Some(false)),
        (
            vec!["--review=inherit", "--wait=inherit", "--wake=inherit"],
            None,
        ),
    ] {
        let output = timeout(Duration::from_secs(45), settings(&args).output()).await??;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let values = layer().await?;
        assert_eq!(
            values
                .pointer("/advisor.enabled/value")
                .and_then(Value::as_bool),
            expected
        );
        assert_eq!(values["advisor.reviewMode"]["value"], json!("agent-end"));
        assert_eq!(
            values
                .pointer("/advisor.syncBacklog/value")
                .and_then(Value::as_str),
            expected.map(|_| "1")
        );
        assert_eq!(
            values
                .pointer("/advisor.continueSeverity/value")
                .and_then(Value::as_str),
            expected.map(|_| "concern")
        );
    }
    assert!(!root.join("agents/omp/config.yml").exists());
    Ok(())
}

#[tokio::test]
#[ignore = "requires the omp CLI and its Bun runtime on PATH"]
async fn omp_reads_thinking_levels_without_changing_fallback_roles() -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let profile = root.join("thinking-test/profiles/work/agent");
    fs::create_dir_all(&profile)?;
    fs::write(
        profile.join("config.yml"),
        "modelRoles:\n  slow: local/qwen3:8b\n  tiny: [a, b:low]\n",
    )?;
    for (session, level, expected_role) in [
        ("auto", "off", "local/qwen3:8b:off"),
        ("inherit", "inherit", "local/qwen3:8b"),
    ] {
        let output = timeout(
            Duration::from_secs(45),
            isolated_cli(root)
                .env("PI_CONFIG_DIR", "thinking-test")
                .args([
                    "omp-thinking",
                    "--profile",
                    "work",
                    "--session",
                    session,
                    "--role",
                    "slow",
                    "--level",
                    level,
                ])
                .output(),
        )
        .await??;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let native = crabforge_core::agents::omp_profiles::installed()?;
        let output = timeout(
            Duration::from_secs(45),
            isolated_command(Command::from(native), root)
                .env("PI_CONFIG_DIR", "thinking-test")
                .args([
                    "--profile",
                    "work",
                    "config",
                    "list",
                    "--scope",
                    "global",
                    "--json",
                ])
                .output(),
        )
        .await??;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let values: Value = nextjson::from_slice(&output.stdout).map_err(anyhow::Error::msg)?;
        assert_eq!(
            values["modelRoles"]["value"],
            json!({"slow":expected_role,"tiny":["a","b:low"]})
        );
        assert_eq!(
            values
                .pointer("/defaultThinkingLevel/value")
                .and_then(Value::as_str),
            (session != "inherit").then_some(session)
        );
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires the omp CLI and its Bun runtime on PATH"]
async fn omp_sync_restores_available_models_to_the_effective_scope() -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let profile = root.join("sync-test/profiles/work/agent");
    fs::create_dir_all(&profile)?;
    fs::write(
        profile.join("config.yml"),
        "enabledModels: [other/m, crabforge/local/b:high]\n",
    )?;
    for (models, expected) in [
        (vec!["a"], json!(["other/m"])),
        (vec!["a", "b"], json!(["other/m", "crabforge/local/b:high"])),
    ] {
        fs::write(root.join("settings.json"), json!({"providers":[{"id":"local","models":models,"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}).to_string())?;
        let output = timeout(
            Duration::from_secs(45),
            isolated_cli(root)
                .env("PI_CONFIG_DIR", "sync-test")
                .args(["omp-sync", "--profile", "work"])
                .output(),
        )
        .await??;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let native = crabforge_core::agents::omp_profiles::installed()?;
        let output = timeout(
            Duration::from_secs(45),
            isolated_command(Command::from(native), root)
                .env("PI_CONFIG_DIR", "sync-test")
                .args([
                    "--profile",
                    "work",
                    "config",
                    "list",
                    "--scope",
                    "global",
                    "--json",
                ])
                .output(),
        )
        .await??;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let values: Value = nextjson::from_slice(&output.stdout).map_err(anyhow::Error::msg)?;
        assert_eq!(values["enabledModels"]["value"], expected);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires the omp CLI and its Bun runtime on PATH"]
async fn omp_protocol_picker_changes_the_native_wire_request() -> Result<()> {
    let (requests, mut received) = tokio::sync::mpsc::unbounded_channel();
    let app = chat_stream()
        .merge(responses_stream())
        .merge(messages_stream())
        .merge(gemini_stream())
        .observe(requests);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}", listener.local_addr()?);
    let server =
        tokio::spawn(async move { crabforge_test_support::server::serve(listener, app).await });
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let mut cfg = json!({"listen":"127.0.0.1:0", "providers":[{"id":"local","models":["m"],"endpoints":{"chat":format!("{base}/v1"),"responses":format!("{base}/v1"),"anthropic":format!("{base}/v1"),"gemini":format!("{base}/v1beta")}}]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let service = Service::start(root).await?;
    cfg.as_object_mut()
        .unwrap()
        .insert("listen".into(), json!(service.addr.to_string()));
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    for (choice, endpoint) in [
        ("openai-responses", "/v1/responses"),
        ("anthropic-messages", "/v1/messages"),
        (
            "google-generative-ai",
            "/v1beta/models/m:streamGenerateContent",
        ),
        ("openai-completions", "/v1/chat/completions"),
        ("auto", "/v1/chat/completions"),
    ] {
        let cli = || {
            let mut cmd = isolated_cli(root);
            cmd.env("PI_CONFIG_DIR", "protocol-test");
            cmd
        };
        let set = cli()
            .args(["omp-protocol", "--profile", "work", choice])
            .output()
            .await?;
        ensure!(
            set.status.success(),
            "{}",
            String::from_utf8_lossy(&set.stderr)
        );
        assert_eq!(String::from_utf8(set.stdout)?.trim(), choice);
        let reply = timeout(
            Duration::from_secs(75),
            cli()
                .args([
                    "agent",
                    "omp",
                    "local/m",
                    "--profile",
                    "work",
                    "--",
                    "--offline",
                    "--no-session",
                    "-p",
                    "Please say hello.",
                ])
                .output(),
        )
        .await??;
        ensure!(
            reply.status.success()
                && String::from_utf8_lossy(&reply.stdout).contains("CRABFORGE_FIXTURE_REPLY"),
            "{choice}: {} {}",
            String::from_utf8_lossy(&reply.stderr),
            String::from_utf8_lossy(&reply.stdout)
        );
        let mut observed = vec![received.try_recv()?];
        while let Ok(path) = received.try_recv() {
            observed.push(path);
        }
        assert!(
            observed.iter().all(|path| path == endpoint),
            "{choice} expected {endpoint}, observed {observed:?}"
        );
    }
    assert!(!root.join("agents/omp/models.yml").exists());
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
#[ignore = "requires the omp CLI and its Bun runtime on PATH"]
async fn omp_provider_rename_updates_profiles_and_keeps_old_gateway_addresses() -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let profile = root.join("rename-test/profiles/work/agent");
    fs::create_dir_all(&profile)?;
    let default = root.join("agents/omp");
    fs::create_dir_all(&default)?;
    let settings = "# personal\nmodelRoles:\n  default: crabforge/local/m\n  tiny: [other/x, crabforge/local/m:low]\nretry:\n  fallbackChains:\n    crabforge/local/m: [crabforge/local/n]\ntask:\n  agentModelOverrides: {review: 'other/y, crabforge/local/m:high'}\nenabledModels:\n  - {path: crabforge/local/folder, models: [crabforge/local/m]}\n";
    fs::write(profile.join("config.yaml"), settings)?;
    fs::write(
        default.join("config.yml"),
        "modelRoles: {slow: crabforge/local/m}\n",
    )?;
    fs::write(
        profile.join("crabforge-role-tiny.yml"),
        "previous: [other/z, crabforge/local/n:high]\n",
    )?;
    fs::write(
        profile.join("crabforge-scope-history.json"),
        r#"{"saved":{"entries":["crabforge/local/gone:high"],"emptied":false},"pending":null}"#,
    )?;
    let models = profile.join("models.yml");
    let personal = "personal: {api: openai-completions, baseUrl: 'http://127.0.0.1:1/v1', apiKey: TEST_PERSONAL_KEY, models: [{id: local/m}]} # untouched";
    fs::write(
        &models,
        format!(
            "providers:\n  {personal}\n  crabforge: {{models: [{{id: local/m}}, {{id: local/n}}]}}\n"
        ),
    )?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let server = tokio::spawn(async move {
        crabforge_test_support::server::serve(listener, chat_stream()).await
    });
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"local","models":["m","n"],"free_models":["n"],"endpoints":{"chat":base}}],
        "groups":{"weighted":["local/m"],"manual":["local/n"]},"group_match":{"weighted":["free:LOCAL/*"]},
        "group_placed":{"weighted":["local/n","local/m"]},"group_weights":{"weighted":{"local/n":4}},"group_off":{"weighted":["local/m"]},
        "group_picks":{"manual":"local/n"},"auto_group_skip":["local"],"model_same_as":{"local/n":"other"}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let rename = || {
        let mut cmd = isolated_cli(root);
        cmd.env("PI_CONFIG_DIR", "rename-test")
            .args(["provider", "rename", "local", "lab"]);
        cmd
    };
    // A broken catalog can be repaired and the same operation resumed.
    let initial = fs::read_to_string(&models)?;
    fs::write(&models, "providers: [\n")?;
    let failed = rename().output().await?;
    assert!(!failed.status.success());
    let error = String::from_utf8_lossy(&failed.stderr);
    ensure!(
        error.contains("crabforge-cli provider rename local lab"),
        "{error}"
    );
    assert_eq!(config::load(root)?.former_providers["local"], "lab");
    assert_eq!(fs::read_to_string(&models)?, "providers: [\n");
    fs::write(&models, initial)?;
    let result = rename().output().await?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let renamed = config::load(root)?;
    assert_eq!(renamed.former_providers["local"], "lab");
    assert_eq!(renamed.group_picks["manual"], "lab/n");
    assert_eq!(renamed.group_weights["weighted"]["lab/n"], 4);
    assert_eq!(renamed.group_placed["weighted"], ["lab/n", "lab/m"]);
    assert!(renamed.group_off["weighted"].contains("lab/m"));
    assert!(renamed.auto_group_skip.contains("lab"));
    assert_eq!(renamed.model_same_as["lab/n"], "other");
    let text = fs::read_to_string(profile.join("config.yaml"))?;
    let parsed: Value = nextjson::formats::decode_with(text.as_bytes(), nextjson::formats::Yaml)
        .map_err(anyhow::Error::msg)?;
    assert!(text.contains("# personal"));
    assert_eq!(
        parsed["retry"]["fallbackChains"]["crabforge/lab/m"],
        json!(["crabforge/lab/n"])
    );
    assert_eq!(
        parsed["task"]["agentModelOverrides"]["review"].as_str(),
        Some("other/y, crabforge/lab/m:high")
    );
    assert_eq!(
        parsed["enabledModels"][0],
        json!({"path": "crabforge/local/folder", "models": ["crabforge/lab/m"]})
    );
    assert!(fs::read_to_string(default.join("config.yml"))?.contains("crabforge/lab/m"));
    assert!(
        fs::read_to_string(profile.join("crabforge-role-tiny.yml"))?
            .contains("crabforge/lab/n:high")
    );
    assert!(
        fs::read_to_string(profile.join("crabforge-scope-history.json"))?
            .contains("crabforge/lab/gone:high")
    );
    assert!(fs::read_to_string(&models)?.contains(personal));
    let service = Service::start(root).await?;
    let mut cfg = renamed;
    cfg.listen = service.addr;
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    let token = config::token(root)?;
    let http = crabforge_test_support::Client::default();
    for id in ["local/m", "lab/m", "group/weighted"] {
        let response = http
            .get(format!("http://{}/v1/models/{id}", service.addr))
            .bearer_auth(&token)
            .send()
            .await?;
        ensure!(
            response.status().is_success(),
            "{id}: {}",
            response.status()
        );
    }
    let reply = http
        .post(format!("http://{}/v1/chat/completions", service.addr))
        .bearer_auth(&token)
        .header("Content-Type", "application/json")
        .body(json!({"model":"local/m", "stream":true,"messages":[{"role":"user","content":"hello"}]}).to_string())
        .send().await?.error_for_status()?.text().await?;
    assert!(reply.contains("CRABFORGE_FIXTURE_REPLY_m"));
    let sync = isolated_cli(root)
        .env("PI_CONFIG_DIR", "rename-test")
        .args(["omp-sync", "--profile", "work"])
        .output()
        .await?;
    ensure!(
        sync.status.success(),
        "{}",
        String::from_utf8_lossy(&sync.stderr)
    );
    let cmd = crabforge_core::agents::omp_profiles::installed()?;
    let out = timeout(
        Duration::from_secs(75),
        isolated_command(Command::from(cmd), root)
            .env("PI_CONFIG_DIR", "rename-test")
            .env("CRABFORGE_GATEWAY_KEY", token)
            .args([
                "--profile",
                "work",
                "--offline",
                "--no-session",
                "-p",
                "Please say hello.",
            ])
            .output(),
    )
    .await??;
    ensure!(
        out.status.success()
            && String::from_utf8_lossy(&out.stdout).contains("CRABFORGE_FIXTURE_REPLY_m"),
        "{} {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
#[ignore = "requires the omp CLI and its Bun runtime on PATH"]
async fn omp_starts_on_the_saved_role_and_restores_the_original_fallback() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let upstream = listener.local_addr()?;
    let server = tokio::spawn(async move {
        crabforge_test_support::server::serve(listener, chat_stream()).await
    });
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let profile = root.join("role-test/profiles/work/agent");
    fs::create_dir_all(&profile)?;
    fs::write(
        profile.join("config.yml"),
        "modelRoles:\n  default: [other/x, other/y:low]\n  slow: openai-codex/example\nenabledModels: [other/x]\n",
    )?;
    let mut cfg = json!({"listen":"127.0.0.1:0", "providers":[{"id":"local","models":["m","n"],"endpoints":{"chat":format!("http://{upstream}/v1")}}]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let service = Service::start(root).await?;
    cfg.as_object_mut()
        .unwrap()
        .insert("listen".into(), json!(service.addr.to_string()));
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    for (args, pick) in [
        (&["--model", "crabforge/local/n"][..], true),
        (&["--reset"][..], false),
    ] {
        let out = timeout(
            Duration::from_secs(45),
            isolated_cli(root)
                .env("PI_CONFIG_DIR", "role-test")
                .args(["omp-roles", "--profile", "work", "--role", "default"])
                .args(args)
                .output(),
        )
        .await??;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let role_state: Value = nextjson::from_slice(&out.stdout).map_err(anyhow::Error::msg)?;
        assert!(role_state["models"].as_array().unwrap().iter().any(|m| {
            m.as_str()
                .is_some_and(|id| id.starts_with("openai-codex/") && id != "openai-codex/example")
        }));
        let native = crabforge_core::agents::omp_profiles::installed()?;
        let mut command = isolated_command(Command::from(native), root);
        command
            .env("PI_CONFIG_DIR", "role-test")
            .env("CRABFORGE_GATEWAY_KEY", config::token(root)?)
            .args(["--profile", "work"]);
        if pick {
            command.args(["--offline", "--no-session", "-p", "Please say hello."]);
        } else {
            command.args(["config", "list", "--scope", "global", "--json"]);
        }
        let out = timeout(Duration::from_secs(75), command.output()).await??;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        if pick {
            assert!(
                String::from_utf8_lossy(&out.stdout).contains("CRABFORGE_FIXTURE_REPLY_n"),
                "{}",
                String::from_utf8_lossy(&out.stdout)
            );
        } else {
            let settings: Value = nextjson::from_slice(&out.stdout).map_err(anyhow::Error::msg)?;
            assert_eq!(
                settings["modelRoles"]["value"]["default"],
                json!(["other/x", "other/y:low"])
            );
            assert_eq!(settings["enabledModels"]["value"], json!(["other/x"]));
        }
    }
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
#[ignore = "requires the DevEco Code CLI on PATH"]
async fn deveco_loads_the_selected_model_and_authenticated_agent_endpoint() -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let cfg = json!({"listen":"127.0.0.1:3425", "providers":[{"id":"local","models":["m"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]});
    fs::write(root.join("settings.json"), cfg.to_string())?;
    let output = timeout(
        Duration::from_secs(60),
        isolated_cli(root)
            .args(["agent", "deveco", "local/m", "--", "debug", "config"])
            .output(),
    )
    .await??;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let actual: Value = nextjson::from_slice(&output.stdout).map_err(anyhow::Error::msg)?;
    assert_eq!(actual["model"], json!("crabforge/local/m"));
    assert_eq!(actual["small_model"], json!("crabforge/local/m"));
    let provider = &actual["provider"]["crabforge"];
    assert_eq!(
        provider["options"]["baseURL"],
        json!("http://127.0.0.1:3425/agent/deveco/v1")
    );
    assert!(provider["options"]["apiKey"].as_str() == Some(config::token(root)?.as_str()));
    assert!(provider["models"]["local/m"].is_object());
    assert!(fs::read_dir(root.join("agents/deveco"))?.next().is_none());
    Ok(())
}

#[tokio::test]
#[ignore = "requires the Pi CLI on PATH"]
async fn pi_receives_text_through_the_gateway() -> Result<()> {
    pi_rounds(
        "pi",
        "Pi",
        &["--no-session", "--no-tools", "-p", "Please say hello."],
    )
    .await
}

#[tokio::test]
#[ignore = "requires Grok Build on PATH"]
async fn grok_build_streams_explicit_and_saved_gateway_models() -> Result<()> {
    use std::sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    };
    let levels = Arc::new(AtomicU8::new(0));
    let seen = levels.clone();
    let chat = observed_chat(move |body| {
        // Grok also posts a two-message title request containing the prompt.
        // Only the conversation includes the project context as a user turn.
        let Some(messages) = body.get("messages").and_then(Value::as_array) else {
            return;
        };
        if messages
            .iter()
            .filter(|m| m.get("role").and_then(Value::as_str) == Some("user"))
            .count()
            < 2
        {
            return;
        }
        let bit = match body.get("reasoning_effort").and_then(Value::as_str) {
            Some("low") => 1,
            Some("high") => 2,
            _ => 0,
        };
        seen.fetch_or(bit, Ordering::Relaxed);
    });
    for (protocol, upstream) in [
        ("chat", chat),
        ("responses", responses_stream()),
        ("anthropic", messages_stream()),
    ] {
        client_round(
            "grok",
            "Grok Build",
            protocol,
            "v1",
            upstream,
            &[
                "--no-memory",
                "--no-subagents",
                "--disable-web-search",
                "--max-turns",
                "1",
                "-p",
                "Please say hello.",
            ],
        )
        .await
        .with_context(|| format!("Grok Build {protocol}"))?;
    }
    assert_eq!(
        levels.load(Ordering::Relaxed),
        3,
        "expected both explicit and saved Grok reasoning levels"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires Qwen Code on PATH"]
async fn qwen_receives_text_through_the_gateway() -> Result<()> {
    client_round(
        "qwen",
        "Qwen Code",
        "chat",
        "v1",
        chat_stream(),
        &["--approval-mode", "plan", "Please say hello."],
    )
    .await
}

#[tokio::test]
#[ignore = "requires Mistral Vibe on PATH"]
async fn vibe_receives_text_through_the_gateway() -> Result<()> {
    client_round(
        "vibe",
        "Mistral Vibe",
        "chat",
        "v1",
        chat_stream(),
        &["--max-turns", "1", "-p", "Please say hello."],
    )
    .await
}

fn chat_stream() -> Router {
    observed_chat(|_| {})
}

fn observed_chat(observe: impl Fn(&Value) + Clone + Send + Sync + 'static) -> Router {
    let handler = move |Incoming { body: bytes, .. }| {
        let req: Value = nextjson::from_slice(&bytes).unwrap();
        observe(&req);
        async move {
            let model = req["model"].as_str().unwrap();
            assert!(matches!(model, "m" | "n"));
            assert_eq!(req["stream"], json!(true));
            let delta = json!({"id":"chatcmpl-fixture","object":"chat.completion.chunk","model":model,"choices":[{"index":0,"delta":{"role":"assistant","content":format!("CRABFORGE_FIXTURE_REPLY_{model}")},"finish_reason":null}]});
            let stop = json!({"id":"chatcmpl-fixture","object":"chat.completion.chunk","model":model,"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]});
            let mut frames = format!("data: {delta}\n\ndata: {stop}\n\n");
            if req
                .pointer("/stream_options/include_usage")
                .and_then(Value::as_bool)
                == Some(true)
            {
                let usage = json!({"id":"chatcmpl-fixture","object":"chat.completion.chunk","model":model,"choices":[],"usage":{"prompt_tokens":10,"completion_tokens":2,"total_tokens":12}});
                frames.push_str(&format!("data: {usage}\n\n"));
            }
            frames.push_str("data: [DONE]\n\n");
            ([("content-type", "text/event-stream")], frames)
        }
    };
    Router::new().route("/v1/chat/completions", post(handler))
}

#[tokio::test]
#[ignore = "requires omo-ai on PATH"]
async fn omo_receives_text_through_the_gateway() -> Result<()> {
    pi_rounds(
        "omo",
        "OmO",
        &["--offline", "--no-session", "-p", "Please say hello."],
    )
    .await
}

#[tokio::test]
#[ignore = "requires mu-agent on PATH"]
async fn mu_receives_text_through_the_gateway() -> Result<()> {
    pi_rounds("mu", "mu", &["--no-session", "-p", "Please say hello."]).await
}

#[tokio::test]
#[ignore = "requires prime-agent on PATH"]
async fn prime_agent_receives_text_through_the_gateway() -> Result<()> {
    pi_rounds(
        "prime-agent",
        "Prime Agent",
        &["--offline", "--no-session", "-p", "Please say hello."],
    )
    .await
}

async fn pi_rounds(client: &str, name: &str, args: &[&str]) -> Result<()> {
    for (protocol, prefix, upstream) in [
        ("chat", "v1", chat_stream()),
        ("responses", "v1", responses_stream()),
        ("anthropic", "v1", messages_stream()),
        ("gemini", "v1beta", gemini_stream()),
    ] {
        client_round(client, name, protocol, prefix, upstream, args)
            .await
            .with_context(|| format!("{name} on {protocol}"))?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires Kimi Code on PATH"]
async fn kimi_receives_text_through_the_gateway() -> Result<()> {
    client_round(
        "kimi",
        "Kimi Code",
        "chat",
        "v1",
        chat_stream(),
        &["-p", "Please say hello."],
    )
    .await
}

#[tokio::test]
#[ignore = "requires Crush on PATH"]
async fn crush_receives_text_through_the_gateway() -> Result<()> {
    client_round(
        "crush",
        "Crush",
        "chat",
        "v1",
        chat_stream(),
        &["run", "--quiet", "Please say hello."],
    )
    .await
}

#[tokio::test]
#[ignore = "requires nanobot-ai on PATH"]
async fn nanobot_receives_text_through_the_gateway() -> Result<()> {
    client_round(
        "nanobot",
        "nanobot",
        "chat",
        "v1",
        chat_stream(),
        &["--no-markdown", "-m", "Please say hello."],
    )
    .await
}

#[tokio::test]
#[ignore = "requires the Pi CLI on PATH"]
async fn pi_returns_the_result_of_a_streamed_read_call() -> Result<()> {
    use crabforge_test_support::server::StatusCode;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let app = Router::new().route("/v1/chat/completions", post(move |Incoming {body: bytes, ..}| {
        let count = count.clone();
        async move {
            let req: Value = nextjson::from_slice(&bytes).map_err(|_| StatusCode::BAD_REQUEST)?;
            let round = count.fetch_add(1, Ordering::Relaxed);
            let (deltas, finish) = match round {
                0 if req["tools"].as_array().is_some_and(|ts| ts.iter().any(|t| t["function"]["name"] == json!("read"))) => (vec![
                    json!({"role":"assistant","tool_calls":[{"index":0,"id":"call_fixture","type":"function","function":{"name":"read","arguments":"{\"path\":"}}]}),
                    json!({"tool_calls":[{"index":0,"function":{"arguments":"\"settings.json\"}"}}]}),
                ], "tool_calls"),
                1 => {
                    let result = req["messages"].as_array().and_then(|ms| ms.last()).ok_or(StatusCode::BAD_REQUEST)?;
                    if result["role"] != json!("tool") || result["tool_call_id"] != json!("call_fixture") || !result["content"].to_string().contains("providers") {
                        return Err(StatusCode::BAD_REQUEST);
                    }
                    (vec![json!({"role":"assistant","content":"CRABFORGE_FIXTURE_REPLY"})], "stop")
                }
                _ => return Err(StatusCode::BAD_REQUEST),
            };
            let mut frames = String::new();
            let chunks = deltas.into_iter().map(|d| (d, Value::Null)).chain([(json!({}), json!(finish))]);
            for (delta, reason) in chunks {
                let chunk = json!({"id":"chatcmpl-fixture","object":"chat.completion.chunk","model":"m","choices":[{"index":0,"delta":delta,"finish_reason":reason}]});
                frames.push_str(&format!("data: {chunk}\n\n"));
            }
            frames.push_str("data: [DONE]\n\n");
            Ok(([("content-type", "text/event-stream")], frames))
        }
    }));
    client_round(
        "pi",
        "Pi",
        "chat",
        "v1",
        app,
        &[
            "--no-session",
            "--tools",
            "read",
            "-p",
            "Read settings.json.",
        ],
    )
    .await?;
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    Ok(())
}

async fn client_round(
    client: &str,
    name: &str,
    protocol: &str,
    prefix: &str,
    app: Router,
    args: &[&str],
) -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let upstream = listener.local_addr()?;
    let server =
        tokio::spawn(async move { crabforge_test_support::server::serve(listener, app).await });
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let pi_format = matches!(client, "pi" | "mu" | "omo" | "prime-agent");
    let google_settings =
        r#"{"security":{"auth":{"selectedType":"oauth-personal"}},"model":{"name":"personal"}}"#;
    let google_env = "GEMINI_API_KEY=personal-fixture\nGOOGLE_GEMINI_BASE_URL=http://127.0.0.1:1\n";
    if client == "gemini" {
        fs::create_dir_all(root.join(".gemini"))?;
        fs::write(root.join(".gemini/settings.json"), google_settings)?;
        fs::write(root.join(".gemini/.env"), google_env)?;
        fs::create_dir_all(root.join("project/.gemini"))?;
        fs::write(root.join("project/.gemini/.env"), google_env)?;
    }
    let omp_profile = match protocol {
        "responses" => "work",
        "anthropic" => "messages",
        "gemini" => "google",
        _ => "",
    };
    let omp_file = if omp_profile.is_empty() {
        root.join("agents/omp/models.yml")
    } else {
        root.join("omp-test/profiles")
            .join(omp_profile)
            .join("agent/models.yml")
    };
    if client == "omp" {
        fs::create_dir_all(omp_file.parent().unwrap())?;
        fs::write(
            &omp_file,
            "providers:\n  personal:\n    api: openai-completions\n    apiKey: TEST_PERSONAL_KEY\n    baseUrl: http://127.0.0.1:1/v1\n    models:\n      - id: personal\n",
        )?;
    }
    let model_path = root.join("agents").join(client).join("models.json");
    if pi_format {
        fs::create_dir_all(model_path.parent().unwrap())?;
        fs::write(
            &model_path,
            r#"{"providers":{"personal":{"baseUrl":"http://127.0.0.1:1/v1","api":"openai-completions","apiKey":"personal-fixture","models":[{"id":"personal"}]},"crabforge":{"headers":{"X-Profile":"fixture"}}}}"#,
        )?;
    }
    let nanobot_home = root.join("agents/nanobot");
    let copilot_file = root.join("agents/copilot/providers.json");
    let copilot_personal = r#"{"providers":[{"name":"personal","type":"openai","baseUrl":"http://127.0.0.1:1/v1"}],"models":[{"id":"p","provider":"personal"}]}"#;
    if client == "copilot" {
        fs::create_dir_all(copilot_file.parent().unwrap())?;
        fs::write(&copilot_file, copilot_personal)?;
    }
    let personal = r#"{"agents":{"defaults":{"modelPreset":"personal"}},"modelPresets":{"personal":{"provider":"openai","model":"personal"}}}"#;
    if client == "nanobot" {
        fs::create_dir_all(&nanobot_home)?;
        fs::write(nanobot_home.join("config.json"), personal)?;
    }
    if client == "kimi" {
        fs::create_dir_all(root.join("agents/kimi"))?;
        fs::write(
            root.join("agents/kimi/config.toml"),
            r#"# my Kimi settings
default_model = 'personal'
[providers.personal]
type = 'openai'
base_url = 'http://127.0.0.1:1/v1'
api_key = 'test-only'
[models.personal]
provider = 'personal'
model = 'personal'
max_context_size = 65536
[models.'crabforge/gone']
provider = 'crabforge'
model = 'gone'
max_context_size = 4096
[models.'crabforge/local/m']
provider = 'crabforge'
model = 'local/m'
max_context_size = 32768
"#,
        )?;
    }
    if client == "vibe" {
        fs::create_dir_all(root.join("agents/vibe"))?;
        fs::write(
            root.join("agents/vibe/config.toml"),
            "# personal settings\nactive_model = 'personal'\nmodels = [{ name = 'personal', alias = 'personal', provider = 'other' }, {name = 'gone', alias = 'crabforge/gone', provider = 'crabforge'}]\n[[providers]]\nname = 'other'\napi_base = 'http://127.0.0.1:1/v1'\n",
        )?;
    }
    if client == "crush" {
        fs::create_dir_all(root.join("agents/crush/config"))?;
        fs::write(
            root.join("agents/crush/config/crush.json"),
            r#"{"options":{"disable_metrics":true},"providers":{"personal":{"name":"Personal","type":"completions","base_url":"http://127.0.0.1:1/v1","models":[{"id":"personal","name":"Personal"}]}}}"#,
        )?;
    }
    let home = root.join("codex");
    fs::create_dir(&home)?;
    if client == "claude" {
        let profile = root.join(".claude");
        fs::create_dir_all(&profile)?;
        fs::write(
            profile.join("settings.json"),
            r#"{"env":{"ANTHROPIC_BASE_URL":"http://127.0.0.1:1"}}"#,
        )?;
        let project = root.join("project/.claude");
        fs::create_dir_all(&project)?;
        fs::write(
            project.join("settings.json"),
            r#"{"env":{"ANTHROPIC_BASE_URL":"http://127.0.0.1:2","ANTHROPIC_API_KEY":"project-fixture"}}"#,
        )?;
        fs::write(
            project.join("settings.local.json"),
            r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"local-fixture","ANTHROPIC_CUSTOM_HEADERS":"Authorization: Bearer unrelated"}}"#,
        )?;
    }
    let parallel = matches!(client, "crush" | "vibe");
    let models = if parallel {
        vec!["m", "n", "unlisted"]
    } else {
        vec!["m", "unlisted"]
    };
    let mut cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"local","models":models,"endpoints":{(protocol):format!("http://{upstream}/{prefix}")}}],"groups":{"first":["local/unlisted"],"last":["local/m"],"paused":["local/m"]},"disabled_groups":["paused"],"group_unlists":["first"],"group_display_order":["paused","last","first"]});
    if client == "grok" {
        cfg.as_object_mut()
            .unwrap()
            .insert("model_efforts".into(), json!({"local/m":["low","high"]}));
    } else if client == "agy" && protocol != "chat" {
        cfg.as_object_mut()
            .unwrap()
            .insert("model_efforts".into(), json!({"local/m":["low","max"]}));
    }
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let service = Service::start(root).await?;
    cfg.as_object_mut()
        .unwrap()
        .insert("listen".into(), json!(service.addr.to_string()));
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let history = &service.history;
    let custom = client == "grok" && protocol == "responses";
    let custom_file = &root.join("team's profile.toml");
    let run = |selection: &'static str| async move {
        let mut command = isolated_cli(root);
        if client == "grok" {
            command
                .env("GROK_CONFIG", "invalid-overlay")
                .env("GROK_DEFAULT_MODEL", "other")
                .env("GROK_AUTH_PROVIDER_COMMAND", "unrelated")
                .env("GROK_CLI_CHAT_PROXY_BASE_URL", "http://127.0.0.1:1");
        }
        if client == "gemini" {
            command
                .current_dir(root.join("project"))
                .env("GEMINI_CLI_HOME", root)
                .env("GEMINI_CLI_TRUST_WORKSPACE", "true")
                .env(
                    "GEMINI_CLI_CUSTOM_HEADERS",
                    "Authorization: Bearer unrelated",
                )
                .env("GOOGLE_GENAI_USE_GCA", "true")
                .env("GOOGLE_GENAI_USE_VERTEXAI", "true")
                .env("GOOGLE_API_KEY", "unrelated")
                .env("GEMINI_API_KEY", "unrelated")
                .env("GOOGLE_GEMINI_BASE_URL", "http://127.0.0.1:1");
        }
        if client == "claude" {
            command
                .current_dir(root.join("project"))
                .env(
                    "ANTHROPIC_CUSTOM_HEADERS",
                    "Authorization: Bearer unrelated",
                )
                .env("ANTHROPIC_API_KEY", "unrelated")
                .env("CLAUDE_CODE_OAUTH_TOKEN", "unrelated")
                .env("CLAUDE_CODE_USE_VERTEX", "1")
                .env("CLAUDE_CODE_USE_BEDROCK", "1");
        }
        command
            .env("CODEX_HOME", root.join("codex"))
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .env("CRUSH_DISABLE_PROVIDER_AUTO_UPDATE", "1")
            .env("COPILOT_OFFLINE", "true")
            .env(
                "COPILOT_PROVIDERS_CONFIG",
                root.join("agents/copilot/providers.json"),
            )
            .env("COPILOT_PROVIDER_BEARER_TOKEN", "personal-test-token")
            .env("COPILOT_PROVIDER_WIRE_MODEL", "unused-test-model")
            .env("MIMOCODE_DISABLE_AUTOUPDATE", "1")
            .env("MIMOCODE_DISABLE_MODELS_FETCH", "1")
            .env("NO_BROWSER", "true")
            .args(["agent", client, selection]);
        if custom && selection == "--saved" {
            command.arg("--profile").arg(custom_file);
        }
        if client == "omp" {
            command
                .env("PI_CONFIG_DIR", "omp-test")
                .env("PI_PROFILE", "fallback");
            match protocol {
                "responses" => {
                    command
                        .env("OMP_PROFILE", "unused")
                        .args(["--profile", omp_profile]);
                }
                "anthropic" => {
                    command.env("OMP_PROFILE", omp_profile);
                }
                "gemini" => {
                    command.env("PI_PROFILE", omp_profile);
                }
                _ => {
                    command.env("OMP_PROFILE", "");
                }
            }
        }
        command.arg("--");
        if client == "grok" && selection != "--saved" {
            command.args(["--effort", "low"]);
        } else if client == "agy" && protocol != "chat" {
            command.args(["--effort", "max"]);
        }
        command.args(args);
        // A cold OmO 5.1.83 process on Windows can spend over 90 s before its first request.
        let deadline = Duration::from_secs(if client == "omo" { 150 } else { 90 });
        let out = timeout(deadline, command.output())
            .await
            .with_context(|| {
                let attempts = history.lock().unwrap().iter().filter(|a| a.agent.as_deref() == Some(name)).map(|a| (a.model.clone(), a.status)).collect::<Vec<_>>();
                format!("{name} exceeded {deadline:?} on {protocol} for {selection}, completed gateway attempts {attempts:?}")
            })??;
        assert!(
            out.status.success(),
            "{} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("CRABFORGE_FIXTURE_REPLY"),
            "missing response from {name} for {selection}, stdout {:?}, stderr {:?}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        if parallel {
            assert!(String::from_utf8_lossy(&out.stdout).contains(&format!(
                "CRABFORGE_FIXTURE_REPLY_{}",
                selection.strip_prefix("local/").unwrap()
            )));
        }
        Ok::<(), anyhow::Error>(())
    };
    if parallel {
        tokio::try_join!(run("local/m"), run("local/n"))?;
        for id in ["local/m", "local/n"] {
            assert!(
                service
                    .history
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|a| a.agent.as_deref() == Some(name) && a.model == id && a.status == 200),
                "missing {name} request for {id}"
            );
        }
    } else {
        run("local/m").await?;
    }
    assert!(
        service
            .history
            .lock()
            .unwrap()
            .iter()
            .any(|a| a.agent.as_deref() == Some(name) && a.status == 200)
    );
    if matches!(client, "gemini" | "qwen" | "grok") {
        let mut setup = isolated_cli(root);
        setup.args(["client-setup", client, "--model", "group/last"]);
        if client == "grok" {
            setup.args(["--effort", "high"]);
        }
        if custom {
            setup.arg("--file").arg(custom_file);
        }
        let configured = setup.output().await?;
        ensure!(
            configured.status.success(),
            "{}",
            String::from_utf8_lossy(&configured.stderr)
        );
        let file = root.join(match client {
            "gemini" => "gemini-gateway.json",
            "grok" => ".grok/config.toml",
            _ => ".qwen/settings.json",
        });
        let file = if custom { custom_file } else { &file };
        let saved = fs::read_to_string(file)?;
        assert!(!saved.contains(&config::token(root)?));
        run("--saved").await?;
        assert!(
            history
                .lock()
                .unwrap()
                .iter()
                .any(|a| a.agent.as_deref() == Some(name)
                    && a.model == "group/last"
                    && a.status == 200)
        );
        assert_eq!(fs::read_to_string(file)?, saved);
    }
    if client == "gemini" {
        assert!(root.join("agents/gemini/.gemini").is_dir());
        assert_eq!(
            fs::read_to_string(root.join(".gemini/settings.json"))?,
            google_settings
        );
        assert_eq!(fs::read_to_string(root.join(".gemini/.env"))?, google_env);
        assert_eq!(
            fs::read_to_string(root.join("project/.gemini/.env"))?,
            google_env
        );
        assert!(!root.join("agents/gemini/.gemini/.env").exists());
    }
    if client == "kimi" {
        let text = fs::read_to_string(root.join("agents/kimi/config.toml"))?;
        let config = crabforge_core::toml_config::parse(&text)?;
        assert_eq!(config["default_model"].as_str(), Some("personal"));
        assert_eq!(
            config["models"]["crabforge/local/m"]["max_context_size"],
            json!(32768)
        );
        assert!(text.contains("# my Kimi settings") && !text.contains("crabforge/gone"));
        assert!(!text.contains(&config::token(root)?));
    }
    if matches!(client, "mimocode" | "opencode") {
        assert!(
            fs::read_dir(root.join("agents").join(client))?
                .next()
                .is_none()
        );
    }
    if client == "copilot" {
        assert_eq!(fs::read_to_string(copilot_file)?, copilot_personal);
    }
    if client == "omp" {
        assert!(
            !root
                .join("omp-test/profiles/fallback/agent/models.yml")
                .exists()
        );
        assert!(
            !root
                .join("omp-test/profiles/unused/agent/models.yml")
                .exists()
        );
        let text = fs::read_to_string(omp_file)?;
        let doc: Value = nextjson::formats::decode_with(text.as_bytes(), nextjson::formats::Yaml)
            .map_err(anyhow::Error::msg)?;
        assert_eq!(
            doc["providers"]["personal"]["models"][0]["id"].as_str(),
            Some("personal")
        );
        let models = doc["providers"]["crabforge"]["models"].as_array().unwrap();
        let direct = models
            .iter()
            .find(|m| m["id"].as_str() == Some("local/m"))
            .unwrap();
        let expected = match protocol {
            "responses" => "openai-responses",
            "anthropic" => "anthropic-messages",
            "gemini" => "google-generative-ai",
            _ => "openai-completions",
        };
        assert_eq!(
            direct
                .get("api")
                .and_then(Value::as_str)
                .unwrap_or("openai-completions"),
            expected
        );
        assert_eq!(
            models[0].get("api").and_then(Value::as_str),
            (protocol == "responses").then_some("openai-responses")
        );
        assert_eq!(
            doc["providers"]["crabforge"]["models"][0]["id"].as_str(),
            Some("group/last")
        );
        assert!(!text.contains("group/paused") && !text.contains(&config::token(root)?));
        assert_eq!(
            doc["providers"]["crabforge"]["compat"]["promptCacheSessionHeader"].as_str(),
            Some("x-session-affinity")
        );
    }
    if client == "pi" || (client == "omp" && protocol == "chat") {
        assert!(
            service
                .history
                .lock()
                .unwrap()
                .iter()
                .any(|a| a.agent.as_deref() == Some(name)
                    && a.status == 200
                    && a.native_session.is_some()
                    && a.session == a.native_session),
            "{client} did not name its session"
        );
    }
    if client == "qwen" {
        assert!(
            fs::read_dir(root.join("agents/qwen"))?.next().is_some(),
            "Qwen profile is empty"
        );
    }
    if pi_format {
        let text = fs::read_to_string(model_path)?;
        let catalog: Value = nextjson::from_str(&text).map_err(anyhow::Error::msg)?;
        let ours = &catalog["providers"]["crabforge"]["models"];
        let direct = ours
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == json!("local/m"))
            .unwrap();
        let expected = match protocol {
            "responses" => Some("openai-responses"),
            "anthropic" => Some("anthropic-messages"),
            "gemini" if matches!(client, "omo" | "prime-agent") => Some("google-generative-ai"),
            _ => None,
        };
        assert_eq!(direct.get("api").and_then(Value::as_str), expected);
        if protocol == "responses" {
            assert_eq!(direct["compat"]["supportsStrictMode"], json!(true));
            assert_eq!(ours[0]["api"], json!("openai-responses"));
        }
        assert_eq!(
            catalog["providers"]["crabforge"]["headers"]["X-Profile"],
            json!("fixture")
        );
        assert_eq!(ours[0]["id"], json!("group/last"));
        assert_eq!(ours[1]["id"], json!("group/first"));
        assert!(!ours.as_array().unwrap().iter().any(|m| matches!(
            m["id"].as_str(),
            Some("unlisted" | "local/unlisted" | "group/paused")
        )));
        assert_eq!(
            catalog["providers"]["personal"]["models"][0]["id"],
            json!("personal")
        );
        assert!(!text.contains(&config::token(root)?));
    }
    if client == "nanobot" {
        assert_eq!(
            fs::read_to_string(nanobot_home.join("config.json"))?,
            personal
        );
        assert!(
            fs::read_dir(nanobot_home.join("sessions"))?
                .next()
                .is_some()
        );
        for entry in fs::read_dir(nanobot_home)? {
            assert!(!entry?.file_name().to_string_lossy().starts_with("launch-"));
        }
    }
    if client == "vibe" {
        let text = fs::read_to_string(root.join("agents/vibe/config.toml"))?;
        let doc = crabforge_core::toml_config::parse(&text)?;
        assert_eq!(doc["active_model"].as_str(), Some("personal"));
        let providers = doc["providers"].as_array().unwrap();
        assert_eq!(providers.len(), 2);
        assert!(providers.iter().all(Value::is_object));
        assert!(text.contains("# personal settings") && text.contains("crabforge/local/m"));
        assert!(!text.contains("crabforge/gone"));
        assert!(!text.contains(&config::token(root)?));
    }
    if client == "crush" {
        let text = fs::read_to_string(root.join("agents/crush/config/crush.json"))?;
        let saved: Value = nextjson::from_str(&text).map_err(anyhow::Error::msg)?;
        assert_eq!(saved["providers"]["personal"]["name"], json!("Personal"));
        assert_eq!(saved["options"]["disable_metrics"], json!(true));
        assert!(!text.contains(&config::token(root)?));
    }
    service.stop().await;
    server.abort();
    let _ = server.await;
    Ok(())
}

fn isolated_cli(root: &std::path::Path) -> Command {
    isolated_command(Command::new(env!("CARGO_BIN_EXE_carbforge-cli")), root)
}

fn isolated_command(mut command: Command, root: &std::path::Path) -> Command {
    command.env_clear();
    for k in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "ComSpec",
        "PATHEXT",
        "SystemDrive",
    ] {
        if let Some(v) = env::var_os(k) {
            command.env(k, v);
        }
    }
    for k in [
        "HOME",
        "USERPROFILE",
        "TEMP",
        "TMP",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
    ] {
        command.env(k, root);
    }
    command
        .current_dir(root)
        .env("CRABFORGE_HOME", root)
        .env("HTTPS_PROXY", "http://127.0.0.1:1")
        .env("HTTP_PROXY", "http://127.0.0.1:1")
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("DEVECO_DISABLE_AUTOUPDATE", "1")
        .env("DEVECO_DISABLE_MODELS_FETCH", "1")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    command
}
