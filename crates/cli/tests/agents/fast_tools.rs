use super::*;
use std::path::Path;
use tokio::io::AsyncWriteExt;

async fn invoke(root: &Path, action: &str, input: &str) -> Result<Vec<Value>> {
    invoke_with_timeout(root, action, input, Duration::from_secs(30)).await
}

async fn invoke_with_timeout(
    root: &Path,
    action: &str,
    input: &str,
    limit: Duration,
) -> Result<Vec<Value>> {
    let mut child = isolated_cli(root)
        .args(["fast-tools", action])
        .env("GEMINI_API_KEY", "private-gateway-fixture")
        .env("UNRELATED_TOKEN", "unrelated-fixture")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut writer = child.stdin.take().unwrap();
    writer.write_all(input.as_bytes()).await?;
    drop(writer);
    let out = timeout(limit, child.wait_with_output())
        .await
        .with_context(|| format!("fast-tools {action} did not finish within {limit:?}"))??;
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut results = std::str::from_utf8(&out.stdout)?
        .lines()
        .map(|line| nextjson::from_str::<Value>(line).map_err(anyhow::Error::msg))
        .collect::<Result<Vec<_>>>()?;
    results.sort_by_key(|v| v.get("id").and_then(Value::as_u64));
    Ok(results)
}

#[tokio::test]
async fn fast_tools_preserve_foreign_plugins_and_bound_session_context() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let folder = root.join(".gemini/config/plugins/fast-tools");
    assert_eq!(
        invoke(root, "status", "").await?[0]["enabled"],
        json!(false)
    );
    assert!(!folder.exists());
    assert_eq!(invoke(root, "on", "").await?[0]["changed"], json!(true));
    assert_eq!(invoke(root, "on", "").await?[0]["changed"], json!(false));
    let server: Value = nextjson::from_slice(&fs::read(folder.join("mcp_config.json"))?).unwrap();
    assert_eq!(
        server["mcpServers"]["fast"]["args"],
        json!(["fast-tools", "mcp"])
    );
    assert_eq!(
        server["mcpServers"]["fast"]["tools"]
            .as_object()
            .unwrap()
            .len(),
        4
    );
    assert!(!server.to_string().contains("private-gateway-fixture"));
    let project = root.join("项目 with spaces");
    fs::create_dir(&project)?;
    fs::write(project.join("Cargo.toml"), "never echo this")?;
    fs::write(project.join(".env"), "never echo this")?;
    fs::write(project.join("go.mod"), "module example.org/hello\n")?;
    fs::write(project.join("pnpm-lock.yaml"), "")?;
    fs::write(
        project.join("package.json"),
        r#"{"name":"@local/tools","scripts":{"test":"never echo this","build":"never echo this"}}"#,
    )?;
    let uri = url::Url::from_directory_path(&project).unwrap();
    let input =
        json!({"workspaces":["missing",{"path":"relative","uri":uri.as_str()}]}).to_string();
    let result = invoke(root, "session-start", &input).await?;
    let message = result[0]["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .unwrap();
    assert!(
        message.contains("Rust") && message.contains("项目 with spaces") && message.len() <= 1500
    );
    assert!(!message.contains(".env") && !message.contains("never echo"));
    assert!(message.contains("Go module example.org/hello"));
    assert!(message.contains("Node package @local/tools, pnpm, scripts build test"));
    assert_eq!(
        invoke(root, "session-start", "{bad json").await?,
        vec![json!({})]
    );
    let extra = folder.join("user.txt");
    fs::write(&extra, "keep")?;
    for action in ["on", "off"] {
        assert!(invoke(root, action, "").await.is_err());
    }
    assert_eq!(fs::read_to_string(&extra)?, "keep");
    fs::remove_file(extra)?;
    let rule = folder.join("rules/AGENTS.md");
    let original = fs::read(&rule)?;
    fs::write(&rule, "handwritten")?;
    assert!(invoke(root, "off", "").await.is_err());
    assert_eq!(fs::read_to_string(&rule)?, "handwritten");
    fs::write(rule, original)?;
    assert_eq!(invoke(root, "off", "").await?[0]["enabled"], json!(false));
    assert!(!folder.exists());
    fs::create_dir(&folder)?;
    fs::write(folder.join("plugin.json"), "{}")?;
    for action in ["on", "off"] {
        assert!(invoke(root, action, "").await.is_err());
    }
    assert_eq!(fs::read_to_string(folder.join("plugin.json"))?, "{}");
    Ok(())
}

fn rpc(id: u64, name: &str, args: Value) -> String {
    format!(
        "{}\n",
        json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}})
    )
}

fn text(result: &Value) -> &str {
    result["result"]["content"][0]["text"].as_str().unwrap()
}

#[tokio::test]
async fn fast_tools_batch_search_and_slices_keep_results_separate() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    fs::create_dir(root.join("src"))?;
    fs::write(
        root.join("src/lib.rs"),
        "// before\r\npub fn Alpha() {}\r\n// after\r\n",
    )?;
    fs::write(root.join("binary"), b"Alpha\0data")?;
    fs::write(root.join("readme.md"), "outside selection")?;
    fs::write(
        root.join("long.txt"),
        format!("{}late-match", "汉字".repeat(500)),
    )?;
    let requests = [
        format!("{}\n",json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})),
        format!("{}\n",json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})),
        rpc(3,"batch_search",json!({"queries":[{"kind":"text","pattern":"alpha","ignoreCase":true,"context":1},{"kind":"regex","pattern":"^pub fn","glob":"*.rs"},{"kind":"glob","pattern":"**/*.{rs,md}"},{"kind":"git","pattern":"diff --output=side-effect"},{"kind":"git","pattern":"branch -D main"}]})),
        rpc(4,"read_slices",json!({"files":[{"path":"src/lib.rs","ranges":[[3,3]],"outline":true},{"path":"../outside"}]})),
        rpc(5,"batch_search",json!({"queries":[{"kind":"text","pattern":"outside","path":"src"},{"kind":"glob","pattern":"*","path":"./src/"},{"kind":"text","pattern":"late-match"}]})),
    ].concat();
    let out = invoke(root, "mcp", &requests).await?;
    assert_eq!(out.len(), 5);
    assert_eq!(out[0]["result"]["protocolVersion"], json!("2025-06-18"));
    assert_eq!(out[1]["result"]["tools"].as_array().unwrap().len(), 4);
    let hits = text(&out[2]);
    assert_eq!(
        hits.matches("src/lib.rs:2: pub fn Alpha").count(),
        2,
        "{hits}"
    );
    assert!(hits.contains("// before") && hits.contains("// after") && !hits.contains("binary"));
    assert_eq!(hits.matches("unsupported read-only Git option").count(), 2);
    assert!(!root.join("side-effect").exists());
    let slices = text(&out[3]);
    assert!(text(&out[4]).contains("字late-match"));
    assert!(
        text(&out[4]).contains("no matches")
            && text(&out[4]).contains("src/lib.rs")
            && !text(&out[4]).contains("readme.md")
    );
    assert!(
        slices.contains("2: pub fn Alpha")
            && slices.contains("3\t// after")
            && slices.contains("relative workspace path"),
        "{slices}"
    );
    Ok(())
}

#[tokio::test]
async fn fast_tools_git_queries_only_list_and_a_broken_index_never_exposes_ignored_files()
-> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let git = async |args: &[&str]| -> Result<String> {
        let out = isolated_command(Command::new("git"), root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
            ])
            .args(args)
            .output()
            .await?;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(String::from_utf8(out.stdout)?)
    };
    git(&["init", "-q", "-b", "main"]).await?;
    fs::write(root.join(".gitignore"), "*.secret\n")?;
    fs::write(root.join("example.secret"), "fixture-private")?;
    fs::write(root.join("example1.txt"), "fixture-public\n")?;
    git(&["add", ".gitignore", "example1.txt"]).await?;
    git(&["commit", "-qm", "fixture-commit"]).await?;
    let refs = git(&["show-ref"]).await?;
    let history = git(&["reflog", "show", "HEAD"]).await?;
    let query = rpc(
        1,
        "batch_search",
        json!({"queries":[
            {"kind":"text","pattern":"fixture-"},
            {"kind":"glob","pattern":"[!a-d]*[0-9].txt"},
            {"kind":"git","pattern":"git log --oneline -n1"},
            {"kind":"git","pattern":"branch --show-current"},
            {"kind":"git","pattern":"shortlog -sn HEAD"},
            {"kind":"git","pattern":"cat-file -t HEAD"},
            {"kind":"git","pattern":"reflog show --oneline -1 HEAD"},
            {"kind":"git","pattern":"grep nonexistent"},
            {"kind":"git","pattern":"tag -a accidental"},
            {"kind":"git","pattern":"branch -D main"},
            {"kind":"git","pattern":"reflog expire --all"},
            {"kind":"git","pattern":"diff --out=written.txt"},
            {"kind":"git","pattern":"cat-file --filters HEAD:example1.txt"}
        ]}),
    );
    let results = invoke(root, "mcp", &query).await?;
    let hits = text(&results[0]);
    assert!(
        hits.contains("fixture-public") && !hits.contains("fixture-private"),
        "{hits}"
    );
    assert!(hits.contains("[!a-d]*[0-9].txt\nexample1.txt"), "{hits}");
    assert_eq!(hits.matches("fixture-commit").count(), 2, "{hits}");
    for expected in ["\nmain", "Fixture", "\ncommit", "no matches"] {
        assert!(hits.contains(expected), "{hits}");
    }
    assert_eq!(hits.matches("\nerror ").count(), 5, "{hits}");
    assert_eq!(git(&["show-ref"]).await?, refs);
    assert_eq!(git(&["reflog", "show", "HEAD"]).await?, history);
    assert!(!root.join("written.txt").exists());
    fs::write(root.join(".git/index"), b"broken")?;
    let query = rpc(
        2,
        "batch_search",
        json!({"queries":[{"kind":"text","pattern":"fixture-"}]}),
    );
    let results = invoke(root, "mcp", &query).await?;
    assert_eq!(results[0]["result"]["isError"], json!(true));
    assert!(text(&results[0]).contains("Git could not enumerate"));
    assert!(!text(&results[0]).contains("fixture-private"));
    Ok(())
}

#[tokio::test]
async fn fast_tools_refuse_linked_paths_and_undo_writes_after_publication_fails() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("project");
    fs::create_dir(&root)?;
    fs::create_dir(tmp.path().join("personal"))?;
    let outside = tmp.path().join("personal/private.txt");
    fs::write(&outside, "personal content")?;
    #[cfg(unix)]
    std::os::unix::fs::symlink("../personal", root.join("link"))?;
    #[cfg(windows)]
    assert!(
        isolated_command(Command::new("cmd.exe"), &root)
            .args(["/d", "/c", "mklink", "/J", "link", "..\\personal"])
            .output()
            .await?
            .status
            .success()
    );
    let read = rpc(
        1,
        "read_slices",
        json!({"files":[{"path":"link/private.txt"}]}),
    );
    let edit = rpc(
        2,
        "apply_edits",
        json!({"edits":[{"path":"link/private.txt","content":"overwrite"}]}),
    );
    let results = invoke(&root, "mcp", &(read + &edit)).await?;
    assert!(
        text(&results[0]).contains("linked") && !text(&results[0]).contains("personal content")
    );
    assert_eq!(results[1]["result"]["isError"], json!(true));
    assert_eq!(fs::read_to_string(&outside)?, "personal content");

    // Both paths are absent at validation. Publishing the file prevents
    // creating the directory, after the existing file has been updated.
    let original = root.join("a.txt");
    fs::write(&original, "initial\r\n")?;
    let edit = rpc(
        3,
        "apply_edits",
        json!({"edits":[
            {"path":"a.txt","content":"update"},
            {"path":"z","content":"new"},
            {"path":"z/child","content":"blocked"}
        ]}),
    );
    let results = invoke(&root, "mcp", &edit).await?;
    assert_eq!(results[0]["result"]["isError"], json!(true));
    assert_eq!(fs::read_to_string(&original)?, "initial\r\n");
    assert!(!root.join("z").exists());
    Ok(())
}

#[tokio::test]
async fn fast_tools_recover_from_malformed_and_oversize_rpc_without_edits() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let edit = rpc(
        4,
        "apply_edits",
        json!({"edits":[{"path":"unexpected","content":"bad"}]}),
    );
    let requests = [
        "{bad json}\n".to_owned(),
        edit.replace("\"path\":", r#""path":"other","path":"#),
        format!("{} []\n", edit.trim()),
        format!("{}\n", "x".repeat(1024 * 1024 + 100)),
        edit.replace("\"id\":4", "\"id\":{}"),
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n".to_owned(),
        "{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"resources/list\"}\n".to_owned(),
        "{\"jsonrpc\":\"2.0\",\"id\":8,\"method\":\"ping\"}\n".to_owned(),
    ]
    .concat();
    let results = invoke(tmp.path(), "mcp", &requests).await?;
    assert_eq!(results.len(), 7, "{results:?}");
    for (reply, code) in results
        .iter()
        .zip([-32700, -32700, -32700, -32700, -32600, -32601])
    {
        assert_eq!(reply["error"]["code"], json!(code));
    }
    assert_eq!(results[6]["result"], json!({}));
    assert!(!tmp.path().join("unexpected").exists() && !tmp.path().join("other").exists());
    Ok(())
}

#[tokio::test]
async fn fast_tools_cancel_running_process_tree_while_serving_other_requests() -> Result<()> {
    use std::{
        io::ErrorKind::{ConnectionAborted, ConnectionReset},
        net::Ipv4Addr,
    };
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

    // The shell's child echoes a liveness check and waits for cancellation.
    const PORT: &str = "CRABFORGE_TEST_CHECK_PORT";
    if let Ok(port) = env::var(PORT) {
        let mut stream =
            tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port.parse::<u16>()?)).await?;
        let (mut rx, mut tx) = stream.split();
        timeout(Duration::from_secs(30), tokio::io::copy(&mut rx, &mut tx)).await??;
        return Ok(());
    }

    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    fs::write(root.join("sample.txt"), "concurrent read")?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let port = listener.local_addr()?.port();
    let mut child = isolated_cli(root)
        .args(["fast-tools", "mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut writer = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let exe = env::current_exe()?;
    let exe = exe.to_str().context("non-UTF-8 test executable path")?;
    let test = "fast_tools::fast_tools_cancel_running_process_tree_while_serving_other_requests";
    let command = if cfg!(windows) {
        let exe = exe.replace('\'', "''");
        format!("$env:{PORT}='{port}'; & '{exe}' --exact {test}")
    } else {
        let exe = exe.replace('\'', "'\\''");
        format!("{PORT}={port} '{exe}' --exact {test} & wait")
    };
    let write = rpc(1, "run_checks", json!({"commands":[{"cmd":command}]}));
    writer.write_all(write.as_bytes()).await?;
    // Cold shell startup has its own budget, independent of RPC and cancellation.
    let mut probe = tokio::select! {
        result = timeout(Duration::from_secs(60), listener.accept()) => {
            result.context("run_checks child did not connect within 60s")??.0
        }
        reply = lines.next_line() => anyhow::bail!("run_checks ended before its child connected: {:?}", reply?),
    };
    let duplicate = rpc(
        1,
        "apply_edits",
        json!({"edits":[{"path":"unexpected","content":"bad"}]}),
    );
    writer.write_all(duplicate.as_bytes()).await?;
    writer
        .write_all(rpc(2, "read_slices", json!({"files":[{"path":"sample.txt"}]})).as_bytes())
        .await?;
    let mut read = async |id: u64| -> Result<Value> {
        let line = timeout(Duration::from_secs(5), lines.next_line())
            .await
            .with_context(|| format!("timed out waiting for RPC {id}"))??
            .context("missing RPC reply")?;
        let reply: Value = nextjson::from_str(&line).map_err(anyhow::Error::msg)?;
        assert_eq!(reply["id"], json!(id));
        Ok(reply)
    };
    assert_eq!(read(1).await?["error"]["code"], json!(-32000));
    assert!(text(&read(2).await?).contains("concurrent read"));
    probe.write_u16(port).await?;
    let echo = timeout(Duration::from_secs(5), probe.read_u16())
        .await
        .context("run_checks descendant did not respond before cancellation")?
        .context("run_checks descendant exited before cancellation")?;
    assert_eq!(echo, port);
    let cancel =
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}});
    writer.write_all(format!("{cancel}\n").as_bytes()).await?;
    // Keep stdin open so server shutdown cannot masquerade as cancellation.
    match timeout(Duration::from_secs(5), probe.read(&mut [0]))
        .await
        .context("run_checks descendant survived cancellation")?
    {
        Ok(0) => (),
        Err(e) if matches!(e.kind(), ConnectionReset | ConnectionAborted) => (),
        other => anyhow::bail!("unexpected check connection state: {other:?}"),
    }
    let ping = json!({"jsonrpc":"2.0","id":3,"method":"ping"});
    writer.write_all(format!("{ping}\n").as_bytes()).await?;
    assert_eq!(read(3).await?["result"], json!({}));
    drop(writer);
    let status = timeout(Duration::from_secs(5), child.wait())
        .await
        .context("MCP did not stop after stdin closed")??;
    assert!(status.success());
    assert!(lines.next_line().await?.is_none());
    assert!(!root.join("unexpected").exists());
    Ok(())
}

const SHELL_TIMEOUT_SECS: u64 = 60;

async fn shell_tool(root: &Path, name: &str, args: Value) -> Result<String> {
    // Allow the tool to report its own timeout before the CLI watchdog fires.
    let limit = Duration::from_secs(SHELL_TIMEOUT_SECS + 10);
    let replies = invoke_with_timeout(root, "mcp", &rpc(1, name, args), limit)
        .await
        .with_context(|| format!("running {name}"))?;
    let [reply] = replies.as_slice() else {
        anyhow::bail!("expected one {name} response, got {replies:?}");
    };
    assert_eq!(reply["result"]["isError"], json!(false), "{name}: {reply}");
    Ok(text(reply).to_owned())
}

#[tokio::test]
async fn fast_tools_edits_are_staged_before_verification() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let file = root.join("demo.txt");
    let original = "start\r\nsame\r\nsame\r\n";
    fs::write(&file, original)?;
    let edit = |args| rpc(1, "apply_edits", args);
    let create = json!({"path":"child/created.txt","content":"created"});
    let bad = json!({"path":"demo.txt","old":"same","new":"only"});
    let good = json!({"path":"demo.txt","old":"start\n","new":"first\nsecond\n"});
    let invalid = invoke(
        root,
        "mcp",
        &edit(json!({"edits":[good],"verifyTimeout":0.5})),
    )
    .await?;
    assert_eq!(invalid[0]["result"]["isError"], json!(true));
    assert_eq!(fs::read_to_string(&file)?, original);
    let failed = invoke(root, "mcp", &edit(json!({"edits":[create,good,bad]}))).await?;
    assert_eq!(failed[0]["result"]["isError"], json!(true));
    assert!(text(&failed[0]).contains("2 matches at lines 3, 4"));
    let verify = if cfg!(windows) {
        "[IO.File]::Copy('demo.txt', 'verified.txt')"
    } else {
        "cp demo.txt verified.txt"
    };
    let preview = invoke(
        root,
        "mcp",
        &edit(json!({"edits":[create,good],"dryRun":true,"verify":verify})),
    )
    .await?;
    assert!(text(&preview[0]).contains("first change at line 1, +1 lines"));
    assert!(!root.join("verified.txt").exists() && !root.join("child").exists());
    assert_eq!(fs::read_to_string(&file)?, original);
    let result = shell_tool(
        root,
        "apply_edits",
        json!({
            "edits": [create, good, bad, {"path":"demo.txt","old":"second","new":"last"}],
            "bestEffort": true,
            "verify": verify,
            "verifyTimeout": SHELL_TIMEOUT_SECS
        }),
    )
    .await?;
    assert!(result.contains("ok  verify"), "{result}");
    let updated = "first\r\nlast\r\nsame\r\nsame\r\n";
    assert_eq!(fs::read_to_string(&file)?, updated);
    assert_eq!(fs::read_to_string(root.join("verified.txt"))?, updated);
    assert_eq!(
        fs::read_to_string(root.join("child/created.txt"))?,
        "created"
    );
    Ok(())
}

#[tokio::test]
async fn fast_tools_checks_have_bounded_output_and_deadlines() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (secret, fail, sleep) = if cfg!(windows) {
        (
            "if ($env:GEMINI_API_KEY -or $env:UNRELATED_TOKEN) { exit 2 }",
            "[Console]::WriteLine(('x' * 80000) + 'failure-end'); exit 7",
            "[Threading.Thread]::Sleep(15000)",
        )
    } else {
        (
            "test -z \"$GEMINI_API_KEY$UNRELATED_TOKEN\"",
            "head -c 80000 /dev/zero; echo failure-end; exit 7",
            "sleep 15",
        )
    };
    let checks = shell_tool(
        tmp.path(),
        "run_checks",
        json!({"commands": [
            {"name":"privacy", "cmd":secret, "timeout":SHELL_TIMEOUT_SECS},
            {"name":"lint", "cmd":fail, "timeout":SHELL_TIMEOUT_SECS},
            {"name":"deadline", "cmd":sleep, "timeout":1}
        ]}),
    )
    .await?;
    assert!(checks.contains("1 of 3 passed"), "{checks}");
    assert!(checks.contains("ok  privacy"), "{checks}");
    assert!(checks.contains("FAIL lint (exit 7,"), "{checks}");
    assert!(checks.contains("failure-end"), "{checks}");
    assert!(checks.len() <= 8000, "{} bytes returned", checks.len());
    assert!(
        checks
            .lines()
            .any(|line| line.starts_with("FAIL deadline (") && line.ends_with("timed out")),
        "{checks}"
    );
    Ok(())
}
