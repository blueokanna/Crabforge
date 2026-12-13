use anyhow::{Result, ensure};
use nextjson::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

#[tokio::test]
async fn sessions_mcp_reads_only_enabled_agents_and_live_branches_over_http_and_stdio() -> Result<()>
{
    use anyhow::Context;
    use crabforge_core::{config, gateway::keys};
    use tokio::{
        io::{AsyncBufReadExt, BufReader},
        time::{Duration, timeout},
    };
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let exe = env!("CARGO_BIN_EXE_carbforge-cli");
    let sessions = root.join("agents/pi/sessions");
    fs::create_dir_all(&sessions)?;
    fs::write(
        root.join("settings.json"),
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let long = format!(
        "{} unambiguous 位置 {}",
        "文".repeat(9200),
        "字".repeat(800)
    );
    let rows = [
        json!({"type":"session","version":3,"id":"history","cwd":"/work"}),
        json!({"type":"message","id":"unused","parentId":null,"message":{"role":"user","content":"unselected prompt"}}),
        json!({"type":"message","id":"start","parentId":null,"message":{"role":"user","content":"Review this change"}}),
        json!({"type":"message","id":"answer","parentId":"start","message":{"role":"assistant","content":[{"type":"thinking","thinking":"invisible"},{"type":"text","text":"The adapter has two branches"},{"type":"toolCall","name":"inspect","arguments":{"path":"lib","password":"hidden-value"}}]}}),
        json!({"type":"message","id":"result","parentId":"answer","message":{"role":"toolResult","content":[{"type":"text","text":"Release WINDOWS build\npassed"}]}}),
        json!({"type":"message","id":"end","parentId":"result","message":{"role":"assistant","content":long}}),
    ];
    fs::write(
        sessions.join("session.jsonl"),
        rows.iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )?;
    let owner = config::token(root)?;
    let named = keys::manage(root, "add", "", "Named", vec![], vec![])?;
    let set_agents = |agents: &str| -> Result<Value> {
        let output = Command::new(exe)
            .arg("--data-dir")
            .arg(root)
            .args(["mcp-router", "--sessions", agents])
            .output()?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        nextjson::from_slice(&output.stdout).map_err(anyhow::Error::msg)
    };
    let mut gateway = tokio::process::Command::new(exe)
        .arg("--data-dir")
        .arg(root)
        .arg("serve")
        .env("PI_CODING_AGENT_DIR", root.join("pi-personal"))
        .env_remove("PI_CODING_AGENT_SESSION_DIR")
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut lines = BufReader::new(gateway.stderr.take().unwrap()).lines();
    let line = timeout(Duration::from_secs(15), lines.next_line())
        .await??
        .context("missing gateway address")?;
    let base = line
        .strip_prefix("HTTP ")
        .context("missing HTTP address")?
        .trim_end_matches("/v1");
    let client = crabforge_test_support::Client::default();
    let request = |brand: &str, key: &str, body: &Value| {
        client
            .post(format!("{base}/mcp/{brand}/sessions"))
            .bearer_auth(key)
            .body(body.to_string())
    };
    let list = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
    assert_eq!(
        request("crabforge", &owner, &list)
            .send()
            .await?
            .status()
            .as_u16(),
        404
    );
    assert_eq!(set_agents("pi")?["mcp_session_agents"], json!(["pi"]));
    let directory = client
        .get(format!("{base}/v1/magpie/mcp"))
        .bearer_auth(&owner)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(directory.contains("/mcp/magpie/sessions"));
    assert_eq!(
        request("magpie", named["key"].as_str().unwrap(), &list)
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    assert_eq!(
        request("magpie", &owner, &list)
            .header("sec-fetch-site", "same-origin")
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    let get = async |input: &Value| -> Result<Value> {
        let response = request("magpie", &owner, input)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        nextjson::from_slice(&response).map_err(anyhow::Error::msg)
    };
    let init = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}});
    let initialized = request("magpie", &owner, &init)
        .send()
        .await?
        .error_for_status()?;
    assert_eq!(
        initialized.headers().get("mcp-session-id").unwrap().len(),
        32
    );
    let hello: Value =
        nextjson::from_slice(&initialized.bytes().await?).map_err(anyhow::Error::msg)?;
    let supplied = request("crabforge", &owner, &init)
        .header("mcp-session-id", "history")
        .send()
        .await?
        .error_for_status()?;
    assert_eq!(
        supplied.headers().get("mcp-session-id").unwrap().to_str()?,
        "history"
    );
    assert_eq!(
        hello["result"]["serverInfo"]["name"],
        json!("magpie-sessions")
    );
    assert_eq!(
        get(&list).await?["result"]["tools"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let call = |name: &str, arguments: Value| json!({"jsonrpc":"2.0","id":"a","method":"tools/call","params":{"name":name,"arguments":arguments}});
    let hits = call(
        "search_sessions",
        json!({"query":"release \"windows build passed\"","limit":"1","days":1}),
    );
    let found = get(&hits).await?;
    assert!(found.to_string().contains("pi:history"), "{found}");
    assert!(found.to_string().contains("[3] result"));
    let own_search = request("crabforge", &owner, &hits)
        .header("x-session-id", "history")
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(own_search.contains("No matching sessions"));
    for q in [
        "unselected",
        "release adapter",
        "\"release build\"",
        "hidden-value",
        "invisible",
    ] {
        let result = get(&call("search_sessions", json!({"query":q}))).await?;
        assert!(
            result.to_string().contains("No matching sessions"),
            "{q} {result}"
        );
    }
    let disabled = get(&call("read_session", json!({"session":"claude:history"}))).await?;
    assert_eq!(disabled["result"]["isError"], json!(true));
    let read = async |options: Value| -> Result<String> {
        let output = get(&call("read_session", options)).await?;
        Ok(output["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned())
    };
    let page =
        read(json!({"session":"pi:history","from":"0","find":"位置","max_chars":1000})).await?;
    assert!(
        page.contains("from=4")
            && page.contains("[REDACTED]")
            && !page.contains("hidden-value")
            && !page.contains("unselected"),
        "{page}"
    );
    let focus = read(json!({"session":"pi:history","find":"位置","max_chars":"1000"})).await?;
    assert!(
        focus.contains("unambiguous 位置") && focus.chars().count() <= 1000,
        "{focus}"
    );
    let full = read(json!({"session":"pi:history","from":4,"full":"yes"})).await?;
    assert!(full.contains(&long));
    let older = sessions.join("archived.jsonl");
    fs::write(
        &older,
        format!(
            "{}\n{}",
            rows[0],
            json!({"type":"message","id":"old","parentId":null,"message":{"role":"user","content":"Outdated copy"}})
        ),
    )?;
    fs::File::options()
        .write(true)
        .open(&older)?
        .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000))?;
    let newest = read(json!({"session":"pi:history","from":4,"full":"yes"})).await?;
    assert_eq!(newest, full);
    let outdated = get(&call("search_sessions", json!({"query":"outdated"}))).await?;
    assert!(outdated.to_string().contains("No matching sessions"));
    let mut process = Command::new(exe)
        .arg("--data-dir")
        .arg(root)
        .args(["mcp", "sessions"])
        .env("PI_CODING_AGENT_DIR", root.join("pi-personal"))
        .env_remove("PI_CODING_AGENT_SESSION_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    writeln!(process.stdin.take().unwrap(), "{hits}")?;
    let output = process.wait_with_output()?;
    assert!(output.status.success());
    assert_eq!(
        nextjson::from_slice::<Value>(&output.stdout).unwrap(),
        found
    );
    let other = root.join("pi-personal/sessions");
    fs::create_dir_all(&other)?;
    fs::write(
        other.join("copy.jsonl"),
        format!(
            "{}\n{}",
            rows[0],
            json!({"type":"message","id":"start","parentId":null,"message":{"role":"user","content":"Personal review notes"}})
        ),
    )?;
    let duplicate = get(&call("search_sessions", json!({"query":"review"}))).await?;
    let body = duplicate["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(body.matches("pi:history").count(), 2, "{body}");
    assert!(!body.contains("pi-personal"));
    let ambiguous = get(&call("read_session", json!({"session":"pi:history"}))).await?;
    assert_eq!(ambiguous["result"]["isError"], json!(true));
    let preview = |profile: Option<&std::path::Path>| {
        let mut cmd = Command::new(exe);
        cmd.arg("--data-dir")
            .arg(root)
            .args(["memory", "distill", "pi", "history"])
            .env("PI_CODING_AGENT_DIR", root.join("pi-personal"))
            .env_remove("PI_CODING_AGENT_SESSION_DIR");
        if let Some(profile) = profile {
            cmd.arg("--profile").arg(profile);
        }
        cmd.output()
    };
    let rejected = preview(None)?;
    assert!(!rejected.status.success() && rejected.stdout.is_empty());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("--profile"));
    for (profile, prompt) in [
        (&sessions, "Review this change"),
        (&other, "Personal review notes"),
    ] {
        let selected = preview(Some(profile))?;
        ensure!(
            selected.status.success(),
            "{}",
            String::from_utf8_lossy(&selected.stderr)
        );
        let content: Value = nextjson::from_slice(&selected.stdout).map_err(anyhow::Error::msg)?;
        assert_eq!(content["messages"], json!([prompt]));
    }
    for line in body.lines().filter(|l| l.starts_with("pi:history")) {
        let profile = line
            .split_once("profile=")
            .unwrap()
            .1
            .split_whitespace()
            .next()
            .unwrap();
        let page = read(json!({"session":"pi:history", "profile":profile})).await?;
        assert_eq!(
            page.contains("Personal review notes"),
            line.contains("Personal review notes")
        );
        assert_ne!(
            page.contains("Personal review notes"),
            page.contains("Review this change")
        );
    }
    let huge = other.join("huge.jsonl");
    fs::write(
        &huge,
        "{\"type\":\"session\",\"version\":3,\"id\":\"huge\",\"cwd\":\"/work\"}\n",
    )?;
    fs::OpenOptions::new()
        .write(true)
        .open(&huge)?
        .set_len(16 * 1024 * 1024 + 1)?;
    assert!(read(json!({"session":"pi:huge"})).await?.contains("16 MiB"));
    let skipped = get(&call("search_sessions", json!({"query":"absent"}))).await?;
    assert!(skipped.to_string().contains("Skipped 1"), "{skipped}");
    assert_eq!(set_agents("none")?["mcp_session_agents"], json!([]));
    assert_eq!(
        request("magpie", &owner, &hits)
            .send()
            .await?
            .status()
            .as_u16(),
        404
    );
    gateway.kill().await?;
    Ok(())
}

#[test]
fn credential_import_rotation_and_scoped_limits_survive_cli_restarts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let name = "CRABFORGE_KEY_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    fs::write(root.join(name), "upstream-secret")?;
    fs::write(root.join("settings.json"),json!({"providers":[{"id":"p","models":["m","n"],"key_env":name,"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}).to_string())?;
    let run = |args: &[&str], secret: &str| -> Result<Value> {
        let mut proc = Command::new(env!("CARGO_BIN_EXE_carbforge-cli"))
            .arg("--data-dir")
            .arg(root)
            .arg("gateway-key")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if !secret.is_empty() {
            writeln!(proc.stdin.take().unwrap(), "{secret}")?;
        }
        let out = proc.wait_with_output()?;
        let stderr = String::from_utf8(out.stderr)?;
        let stdout = String::from_utf8(out.stdout)?;
        assert!(secret.is_empty() || (!stderr.contains(secret) && !stdout.contains(secret)));
        ensure!(out.status.success(), "{stderr}");
        nextjson::from_str(&stdout).map_err(anyhow::Error::msg)
    };
    let add = ["add", "Client", "--key", "-"];
    for invalid in [
        "short",
        "has spaces",
        "upstream-secret",
        "sk-forge-reserved",
    ] {
        assert!(run(&add, invalid).is_err());
    }
    let key = run(&add, "existing-client-key")?;
    assert_eq!(key["suffix"], json!("-key"));
    assert!(run(&add, "existing-client-key").is_err());
    let id = key["id"].as_str().unwrap();
    assert_eq!(run(&["admin", id, "local"], "")?["admin"], json!("local"));
    assert_eq!(run(&["memory", id, "on"], "")?["memory"], json!(true));
    run(&["access", id, "read-only"], "")?;
    assert!(run(&["memory", id, "on"], "").is_err());
    assert_eq!(run(&["access", id], "")?["readOnly"], json!(true));
    let restored = run(&["access", id, "full"], "")?;
    assert_eq!(restored["admin"], json!("off"));
    assert_eq!(restored["memory"], json!(false));
    for mode in ["on", "off", "follow"] {
        run(&["redact", id, mode], "")?;
        assert_eq!(run(&["redact", id], "")?["redact"], json!(mode));
    }
    for (mode, wire) in [
        ("fast", "priority"),
        ("Ultra_Fast", "ultrafast"),
        ("normal", "standard"),
        ("off", "follow"),
    ] {
        run(&["tier", id, mode], "")?;
        assert_eq!(run(&["tier", id], "")?["serviceTier"], json!(wire));
    }
    assert!(run(&["tier", id, "private"], "").is_err());
    for mode in ["drain", "free-cheap", "expiring", "fit", "follow"] {
        run(&["routing", id, mode], "")?;
        assert_eq!(run(&["routing", id], "")?["routing"], json!(mode));
    }
    assert!(run(&["routing", id, "manual"], "").is_err());
    run(&["aliases", id, "Daily=p/m", "Backup=p/n"], "")?;
    for bad in [
        vec!["daily=p/m", "DAILY=p/n"],
        vec!["re:m=p/m"],
        vec!["p/m=p/m"],
        vec!["x=p/*"],
        vec!["x=p/m", "x=p/m"],
    ] {
        let mut args = vec!["aliases", id];
        args.extend(bad);
        assert!(run(&args, "").is_err());
    }
    let names = run(&["aliases", id], "")?;
    assert_eq!(names["aliases"]["Daily"], json!("p/m"));
    assert_eq!(names["aliases"]["Backup"], json!("p/n"));
    assert_eq!(run(&["aliases", id, "none"], "")?["aliases"], json!({}));
    for (action, field) in [
        ("concurrency", "maxConcurrency"),
        ("sessions", "maxSessions"),
    ] {
        run(&[action, id, "1000"], "")?;
        assert!(run(&[action, id, "1001"], "").is_err());
        assert_eq!(run(&[action, id], "")?[field], json!(1000));
        assert_eq!(run(&[action, id, "off"], "")?[field], json!(0));
    }
    let issue = [
        "issue", "--ttl", "1h30m", "--from", id, "--models", "p/m, p/n", "--tokens", "2k", "--json",
    ];
    assert!(run(&issue, "").is_err());
    run(&["issuer", id, "on"], "")?;
    let child = run(&issue, "")?;
    let child_id = child["id"].as_str().unwrap();
    assert_eq!(child["issuer"], json!(id));
    assert_eq!(child["limits"][0]["tokens"], json!(2000));
    assert!(run(&["issuer", child_id, "on"], "").is_err());
    assert!(run(&["admin", child_id, "local"], "").is_err());
    let display = run(&["add", "Screen", "--read-only"], "")?;
    let display_id = display["id"].as_str().unwrap();
    run(&["move", display_id, "1"], "")?;
    assert_eq!(run(&["list"], "")?[0]["id"], display["id"]);
    assert!(run(&["move", display_id, "0"], "").is_err());
    assert!(run(&["move", display_id, "4"], "").is_err());
    assert!(run(&["issuer", display_id, "on"], "").is_err());
    run(&["remove", display_id], "")?;
    let listing = run(&["list"], "")?;
    assert_eq!(listing[1]["expires"], child["expires"]);
    assert!(!listing.to_string().contains(child["key"].as_str().unwrap()));
    assert!(run(&["mcp", id, "unknown/tool"], "").is_err());
    assert_eq!(run(&["mcp", id, "none"], "")?["mcp"], json!(["none"]));
    assert_eq!(run(&["mcp", id, "all"], "")?["mcp"], json!([]));
    assert_eq!(key["kinds"], json!("all"));
    run(&["kinds", id, "chat"], "")?;
    assert_eq!(run(&["list"], "")?[0]["kinds"], json!("chat"));
    assert!(run(&["kinds", id, "unknown"], "").is_err());
    run(&["kinds", id, "all"], "")?;
    run(&["limit", id, "day", "--tokens", "20k"], "")?;
    let changed = run(&["limit", id, "week", "--cost", "20"], "")?;
    assert_eq!(changed["limits"].as_array().unwrap().len(), 1);
    assert_eq!(changed["limits"][0]["window"], json!("week"));
    let scoped = [
        "limit", id, "add", "week", "--tokens", "2m", "--model", "p/m,p/n",
    ];
    let updated = run(&scoped, "")?;
    assert_eq!(updated["limits"][1]["leftTokens"], json!(2000000));
    assert!(run(&scoped, "").is_err());
    assert!(run(&["limit", id, "month", "--tokens", "5m"], "").is_err());
    assert!(run(&["limit", id, "remove", "0"], "").is_err());
    run(&["limit", id, "reset", "2"], "")?;
    run(&["limit", id, "remove", "1"], "")?;
    run(&["off", id], "")?;
    let replacement = run(&["rotate", id, "--key", "-"], "new-client-credential")?;
    assert_eq!(replacement["enabled"], json!(false));
    assert_eq!(replacement["limits"][0]["models"], json!(["p/m", "p/n"]));
    let disk = fs::read_to_string(root.join("gateway-keys.json"))?;
    assert!(!disk.contains("existing-client-key") && !disk.contains("new-client-credential"));
    run(&["remove", id], "")?;
    assert_eq!(run(&["list"], "")?, json!([]));
    Ok(())
}

#[tokio::test]
async fn shared_gateway_and_stdio_scopes_are_independent() -> Result<()> {
    use crabforge_core::{project_mcp::library, service::Service};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let exe = env!("CARGO_BIN_EXE_carbforge-cli");
    fs::write(root.join("settings.json"), r#"{"listen":"127.0.0.1:0"}"#)?;
    let run = |args: &[&str]| -> Result<Value> {
        let reply = Command::new(exe)
            .arg("--data-dir")
            .arg(root)
            .args(args)
            .output()?;
        ensure!(
            reply.status.success(),
            "{}",
            String::from_utf8_lossy(&reply.stderr)
        );
        nextjson::from_slice(&reply.stdout).map_err(anyhow::Error::msg)
    };
    assert_eq!(run(&["sharing"])?["share_lan"], json!(false));
    assert_eq!(run(&["mcp-router"])?["search_all"], json!(false));
    assert!(run(&["mcp-router", "--search-all", "auto"]).is_err());
    let named = run(&[
        "mcp-router",
        "--search-all",
        "on",
        "--web-search",
        "work/mini",
        "--search-then",
        "group/search",
        "--search-then",
        "provider:deepseek",
        "--search-api-plan",
        "brave+exa,tavily",
        "--search-first",
        "api",
    ])?;
    assert_eq!(named["search_first"], json!("api"));
    assert_eq!(named["search_all"], json!(true));
    assert_eq!(named["search_api_plan"], json!("brave+exa,tavily"));
    for invalid in [
        "",
        "provider:x",
        "group/research",
        "brave+exa,brave",
        "brave,",
    ] {
        assert!(
            run(&[
                "mcp-router",
                "--search-first",
                "provider",
                "--search-api-plan",
                invalid
            ])
            .is_err()
        );
    }
    assert_eq!(run(&["mcp-router"])?, named);
    assert_eq!(
        named["searcher_then"],
        json!(["group/search", "provider:deepseek"])
    );
    for invalid in ["auto", "off", "brave", "none", "provider:other"] {
        assert!(
            run(&[
                "mcp-router",
                "--web-search",
                "other/small",
                "--search-then",
                "other",
                "--search-then",
                invalid
            ])
            .is_err()
        );
    }
    assert_eq!(run(&["mcp-router"])?["web_search"], named["web_search"]);
    let paused = run(&[
        "mcp-router",
        "--web-search",
        "brave+exa,tavily",
        "--search-api",
        "exa=order",
        "--search-api",
        "exa=off",
    ])?;
    assert_eq!(paused["search_apis"]["exa"]["disabled"], json!(true));
    assert_eq!(paused["searcher_then"], named["searcher_then"]);
    assert_eq!(paused["search_api_plan"], named["search_api_plan"]);
    assert_eq!(paused["search_all"], json!(true));
    assert_eq!(
        run(&["mcp-router", "--search-all", "off"])?["search_all"],
        json!(false)
    );
    let cleared = run(&[
        "mcp-router",
        "--search-api-plan",
        "none",
        "--search-first",
        "provider",
    ])?;
    assert_eq!(cleared["search_api_plan"], json!(""));
    assert_eq!(cleared["search_first"], json!("provider"));
    assert_eq!(cleared["search_all"], json!(false));
    assert_eq!(
        run(&["mcp-router", "--search-then", "none"])?["searcher_then"],
        json!([])
    );
    assert!(
        run(&[
            "mcp-router",
            "--search-api",
            "exa=on",
            "--search-api",
            "unknown=off"
        ])
        .is_err()
    );
    assert!(run(&["mcp-router", "--search-api", "exa=first"]).is_err());
    assert_eq!(run(&["mcp-router"])?["search_apis"], paused["search_apis"]);
    let resumed = run(&["mcp-router", "--search-api", "exa=on"])?;
    assert_eq!(resumed["web_search"], json!("brave+exa,tavily"));
    assert_eq!(resumed["search_apis"]["exa"], json!({"pick":"order"}));
    assert_eq!(
        run(&[
            "mcp-router",
            "--search-api",
            "exa=rotate",
            "--web-search",
            "off"
        ])?["search_apis"],
        json!({})
    );
    assert!(run(&["sharing", "on", "--allow", "bad"]).is_err());
    let saved = run(&[
        "sharing",
        "on",
        "--allow",
        "192.0.2.0/24",
        "--allow",
        "2001:db8::1",
    ])?;
    assert_eq!(saved["allowed_ips"], json!(["192.0.2.0/24", "2001:db8::1"]));
    assert_eq!(
        run(&["sharing", "off", "--allow", "all"])?["allowed_ips"],
        json!([])
    );
    library::edit(root,library::Edit::Save{name:"notes".into(),expected:None,source:json!({"transport":"stdio","command":exe,"args":["--data-dir",root.to_str().unwrap(),"mcp","memory"]}).to_string()})?;
    let issued = run(&[
        "gateway-key",
        "add",
        "Notes",
        "--model",
        "none",
        "--mcp",
        "notes/memory_context",
    ])?;
    let key = issued["key"].as_str().unwrap();
    let id = issued["id"].as_str().unwrap();
    let client = crabforge_test_support::Client::default();
    let service = Service::start(root).await?;
    assert_eq!(
        client
            .get(format!("http://{}/v1/magpie/mcp", service.addr))
            .bearer_auth(key)
            .send()
            .await?
            .status()
            .as_u16(),
        404
    );
    let enabled = run(&["mcp-router", "on", "--tools", "all"])?;
    assert_eq!(enabled["mcp_all_tools"], json!(true));
    run(&["mcp-router", "--tools", "on-demand"])?;
    let status = run(&["mcp-router"])?;
    assert_eq!(status["mcp_router"], json!(true));
    assert_eq!(status["mcp_all_tools"], json!(false));
    let base = format!("http://{}", service.addr);
    let post = |path: &str, method: &str, params: Value| {
        client
            .post(format!("{base}/mcp/{path}"))
            .bearer_auth(key)
            .body(
                json!({"jsonrpc":"2.0","id":"call-1","method":method,"params":params}).to_string(),
            )
            .send()
    };
    let models = client
        .get(format!("{base}/v1/models"))
        .bearer_auth(key)
        .send()
        .await?;
    assert_eq!(models.status().as_u16(), 403);
    let list = post("magpie/hub", "tools/list", json!({}))
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(
        list.contains("notes__memory_context") && !list.contains("memory_save"),
        "{list}"
    );
    let called = post("run/notes", "tools/call", json!({"name":"memory_context"}))
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(
        called.contains("call-1") && called.contains("content"),
        "{called}"
    );
    assert_eq!(
        post("notes", "tools/call", json!({"name":"memory_save"}))
            .await?
            .status()
            .as_u16(),
        403
    );
    run(&["gateway-key", "mcp", id, "none"])?;
    for path in [
        "v1/magpie/mcp",
        "mcp/crabforge/hub",
        "mcp/notes",
        "mcp/run/notes",
    ] {
        let reply = client
            .get(format!("{base}/{path}"))
            .bearer_auth(key)
            .send()
            .await?;
        assert_eq!(reply.status().as_u16(), 403);
        assert!(reply.text().await?.contains("gateway_key_no_mcp"));
    }
    service.stop().await;
    Ok(())
}
