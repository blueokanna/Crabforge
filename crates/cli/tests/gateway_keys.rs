use anyhow::{Result, ensure};
use nextjson::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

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
    run(&["access", id, "read-only"], "")?;
    assert_eq!(run(&["access", id], "")?["readOnly"], json!(true));
    assert_eq!(run(&["access", id, "full"], "")?["admin"], json!("off"));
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
            .status(),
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
    assert_eq!(models.status(), 403);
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
            .status(),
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
        assert_eq!(reply.status(), 403);
        assert!(reply.text().await?.contains("gateway_key_no_mcp"));
    }
    service.stop().await;
    Ok(())
}
