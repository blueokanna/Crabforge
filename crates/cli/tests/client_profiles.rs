use anyhow::{Result, ensure};
use nextjson::{Value, json};
use std::{fs, process::Command};

#[test]
fn linked_instructions_refresh_only_the_reviewed_target_and_preserve_manual_edits() -> Result<()> {
    use std::time::{Duration, Instant};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cli = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_crabforge-cli"));
        cmd.current_dir(root)
            .arg("--data-dir")
            .arg(root)
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("CODEX_HOME", root.join("codex"))
            .env("CLAUDE_CONFIG_DIR", root.join("claude"));
        cmd
    };
    let run = |args: &[&str]| -> Result<Value> {
        let output = cli().arg("instruction-sets").args(args).output()?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        nextjson::from_slice(&output.stdout).map_err(anyhow::Error::msg)
    };
    let start = |done: &dyn Fn() -> bool| -> Result<()> {
        struct Gateway(std::process::Child);
        impl Drop for Gateway {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut gateway = Gateway(cli().arg("serve").spawn()?);
        let deadline = Instant::now() + Duration::from_secs(15);
        while !done() && Instant::now() < deadline {
            ensure!(
                gateway.0.try_wait()?.is_none(),
                "gateway exited before linked publication"
            );
            std::thread::sleep(Duration::from_millis(40));
        }
        ensure!(done(), "gateway did not complete linked publication");
        Ok(())
    };
    fs::write(root.join("settings.json"), r#"{"listen":"127.0.0.1:0"}"#)?;
    let source = root.join("团队文档.md");
    let file = root.join(".gemini/config/GEMINI.md");
    fs::create_dir_all(file.parent().unwrap())?;
    let original = "\u{feff}# Native\r\n";
    fs::write(&file, original)?;
    fs::write(&source, "First version.")?;
    let save = |id: &str, path: &std::path::Path| -> Result<Value> {
        let view = run(&["list"])?;
        run(&[
            "save",
            id,
            "--name",
            "Team",
            "--link",
            path.to_str().unwrap(),
            "--agent",
            "agy",
            "--enable",
            "--revision",
            view["revision"].as_str().unwrap(),
        ])
    };
    let saved = save("team", &source)?;
    assert!(!saved.to_string().contains("First version"));
    assert!(save("second", &source).is_err());
    assert!(save("recursive", &file).is_err());
    assert!(save("internal", &root.join("project-instructions/sets.json")).is_err());
    assert!(save("relative", std::path::Path::new("团队文档.md")).is_err());
    let second = root.join("second.md");
    fs::hard_link(&source, &second)?;
    assert!(save("alias", &second).is_err());
    assert!(run(&["publish", "agy"]).is_err());
    fs::remove_file(&second)?;
    let padded = format!("{}.", " ".repeat(132 * 1024));
    fs::write(&source, &padded)?;
    fs::write(&second, &padded)?;
    let view = save("padded", &second)?;
    assert!(run(&["publish", "agy"]).is_err());
    run(&[
        "remove",
        "padded",
        "--revision",
        view["revision"].as_str().unwrap(),
    ])?;
    fs::write(&source, "First version.")?;
    let publish = |review: &Value| {
        run(&[
            "publish",
            "antigravity",
            "--apply",
            "--follow",
            "--revision",
            review["revision"].as_str().unwrap(),
        ])
    };
    let review = run(&["publish", "agy"])?;
    fs::write(&source, "Second version.")?;
    assert!(publish(&review).is_err());
    assert_eq!(fs::read_to_string(&file)?, original);
    publish(&run(&["publish", "agy"])?)?;
    let state = root.join("project-instructions/linked-agy.json");
    assert!(state.is_file());
    assert_eq!(run(&["list"])?["following"], json!(["agy"]));
    let before = fs::read_to_string(&file)?;
    fs::write(
        &file,
        format!("{before}Notes outside the managed block.\r\n"),
    )?;
    fs::write(&source, "Third version.")?;
    start(&|| {
        fs::read_to_string(&file).is_ok_and(|text| text.contains("Third version."))
            && fs::read_to_string(&state).is_ok_and(|s| s.contains("\"pending\":null"))
    })?;
    let third = fs::read_to_string(&file)?;
    assert!(third.starts_with(original));
    assert!(third.ends_with("Notes outside the managed block.\r\n"));
    assert_eq!(fs::read_to_string(&source)?, "Third version.");
    let manual = third.replace("Third version.", "Edited by hand.");
    fs::write(&file, &manual)?;
    fs::write(&source, "Fourth version.")?;
    start(&|| !state.exists())?;
    assert_eq!(fs::read_to_string(&file)?, manual);
    fs::remove_file(&source)?;
    assert!(run(&["publish", "agy"]).is_err());
    assert!(
        run(&["publish", "codex"])?["text"]
            .as_str()
            .unwrap()
            .is_empty()
    );
    let view = run(&["list"])?;
    run(&[
        "remove",
        "team",
        "--revision",
        view["revision"].as_str().unwrap(),
    ])?;
    assert_eq!(fs::read_to_string(&file)?, manual);
    Ok(())
}

#[test]
fn user_instructions_bind_previews_to_native_precedence_and_settings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let run = |args: &[&str]| -> Result<Value> {
        let output = Command::new(env!("CARGO_BIN_EXE_crabforge-cli"))
            .current_dir(root)
            .arg("--data-dir")
            .arg(root)
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env_remove("OPENCODE_CONFIG_DIR")
            .env("XDG_CONFIG_HOME", root.join("xdg"))
            .env("PI_CODING_AGENT_DIR", root.join("pi"))
            .env("QWEN_HOME", root.join("qwen"))
            .env("QODER_CONFIG_DIR", root.join("qoder"))
            .args(args)
            .output()?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        nextjson::from_slice(&output.stdout).map_err(anyhow::Error::msg)
    };
    let pi = root.join("pi");
    let qwen = root.join("qwen");
    let qoder = root.join("qoder");
    for profile in [&pi, &qwen, &qoder] {
        fs::create_dir(profile)?;
    }
    let lower = pi.join("CLAUDE.MD");
    fs::write(&lower, "Original\r\n")?;
    fs::write(
        qwen.join("settings.json"),
        r#"{ // local profile
        "context": {"fileName": [" ", " guides/评审.md ", "ignored.md"]},
    }"#,
    )?;
    fs::write(
        qoder.join("settings.json"),
        r#"{"context":{"fileName":"CLIENT.md"}}"#,
    )?;
    fs::write(root.join("rules.md"), "Run checks.")?;
    let initial = run(&["instruction-sets", "list"])?;
    let saved = run(&[
        "instruction-sets",
        "save",
        "review",
        "--name",
        "Review",
        "--from",
        "rules.md",
        "--agent",
        "pi",
        "--agent",
        "qwen",
        "--agent",
        "qoder",
        "--enable",
        "--revision",
        initial["revision"].as_str().unwrap(),
    ])?;
    let preview = |agent: &str| run(&["instruction-sets", "publish", agent]);
    let apply = |agent: &str, view: &Value| {
        run(&[
            "instruction-sets",
            "publish",
            agent,
            "--apply",
            "--revision",
            view["revision"].as_str().unwrap(),
        ])
    };
    let pi_preview = preview("pi")?;
    let higher = pi.join("AGENTS.override.md");
    fs::write(&higher, "Preferred\n")?;
    assert!(apply("pi", &pi_preview).is_err());
    apply("pi", &preview("pi")?)?;
    assert_eq!(fs::read_to_string(&lower)?, "Original\r\n");
    assert!(fs::read_to_string(higher)?.contains("Run checks."));
    assert!(
        run(&[
            "instruction-sets",
            "save",
            "loop",
            "--name",
            "Loop",
            "--link",
            lower.to_str().unwrap(),
            "--revision",
            saved["revision"].as_str().unwrap(),
        ])
        .is_err()
    );
    apply("qoder", &preview("qoder")?)?;
    assert!(fs::read_to_string(qoder.join("CLIENT.md"))?.contains("Run checks."));
    let qwen_preview = preview("qwen")?;
    apply("qwen", &qwen_preview)?;
    let guide = qwen.join("guides/评审.md");
    assert!(fs::read_to_string(&guide)?.contains("Run checks."));
    assert!(!qwen.join("ignored.md").exists());
    let before = preview("qwen")?;
    for name in [
        "../rules.md",
        "settings.json",
        "C:/outside.md",
        "../qoder/CLIENT.md",
        "CON.md",
    ] {
        fs::write(
            qwen.join("settings.json"),
            format!(r#"{{"context":{{"fileName":"{name}"}}}}"#),
        )?;
        assert!(run(&["user-instructions", "qwen"]).is_err(), "{name}");
    }
    fs::write(qwen.join("settings.json"), "{}")?;
    assert!(apply("qwen", &before).is_err());
    assert!(!qwen.join("QWEN.md").exists());
    assert_eq!(fs::read_to_string(root.join("rules.md"))?, "Run checks.");
    assert_eq!(preview("opencode")?["text"], json!(""));
    run(&["user-instructions", "opencode", "--from", "rules.md"])?;
    assert!(root.join("xdg/opencode/AGENTS.md").is_file());
    assert!(!root.join(".claude/CLAUDE.md").exists());
    // A broken, unrelated profile cannot block a reviewed link. If it
    // becomes a native target later, publication must recheck the source.
    fs::write(root.join(".gemini"), "not a directory")?;
    let source = qwen.join("other.md");
    fs::write(&source, "Keep links local.")?;
    run(&[
        "instruction-sets",
        "save",
        "linked",
        "--name",
        "Linked",
        "--link",
        source.to_str().unwrap(),
        "--enable",
        "--agent",
        "pi",
        "--revision",
        saved["revision"].as_str().unwrap(),
    ])?;
    let reviewed = preview("pi")?;
    fs::write(
        qwen.join("settings.json"),
        r#"{"context":{"fileName":"other.md"}}"#,
    )?;
    assert!(apply("pi", &reviewed).is_err());
    assert!(preview("pi").is_err());
    Ok(())
}

#[test]
fn user_instructions_keep_shared_revisions_and_publication_in_one_profile() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let run = |args: &[&str]| -> Result<Value> {
        let result = Command::new(env!("CARGO_BIN_EXE_crabforge-cli"))
            .current_dir(root)
            .arg("--data-dir")
            .arg(root)
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("CODEX_HOME", root.join("codex"))
            .env("CLAUDE_CONFIG_DIR", root.join("claude"))
            .env("PI_CODING_AGENT_DIR", root.join("pi"))
            .env("PI_CONFIG_DIR", ".omp-personal")
            .env("GROK_HOME", root.join("grok"))
            .env("DSH_HOME", root.join("deepseek"))
            .env("QWEN_HOME", root.join("qwen"))
            .env("QODER_CONFIG_DIR", root.join("qoder"))
            .env("QODERCN_CONFIG_DIR", root.join("qoder-cn"))
            .env("XDG_CONFIG_HOME", root.join("xdg"))
            .env("OPENCODE_CONFIG_DIR", root.join("oc"))
            .env("OPENCODE_CONFIG", root.join("elsewhere/config.json"))
            .args(args)
            .output()?;
        ensure!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        nextjson::from_slice(&result.stdout).map_err(anyhow::Error::msg)
    };
    fs::write(root.join("instructions.md"), "\u{feff}Shared text\n")?;
    for (agent, file) in [
        ("claude", "claude/CLAUDE.md"),
        ("codex", "codex/AGENTS.md"),
        ("agy", ".gemini/config/GEMINI.md"),
        ("pi", "pi/AGENTS.md"),
        ("omp", ".omp-personal/agent/AGENTS.md"),
        ("grok", "grok/AGENTS.md"),
        ("dsh", "deepseek/AGENTS.md"),
        ("opencode", "oc/AGENTS.md"),
        ("qwen", "qwen/QWEN.md"),
        ("qoder", "qoder/AGENTS.md"),
        ("qoder-cn", "qoder-cn/AGENTS.md"),
    ] {
        let path = root.join(file);
        let view = run(&["user-instructions", agent])?;
        let old = view["revision"].as_str().unwrap();
        assert!(!path.parent().unwrap().exists());
        let saved = run(&[
            "user-instructions",
            agent,
            "--from",
            "instructions.md",
            "--revision",
            old,
        ])?;
        assert_eq!(saved["text"], json!("Shared text"));
        assert!(run(&["user-instructions", agent, "--clear", "--revision", old]).is_err());
        assert!(fs::read_to_string(&path)?.contains("Shared text"));
        if agent == "agy" {
            assert_eq!(run(&["user-instructions", "antigravity"])?, saved);
            run(&[
                "memory",
                "agent-instructions",
                "antigravity",
                "--auto-publish",
            ])?;
            assert_eq!(
                run(&["user-instructions", "agy"])?["auto_publish"],
                json!(true)
            );
            run(&["memory", "agent-instructions", "agy", "--stop-auto-publish"])?;
            assert_eq!(run(&["user-instructions", "antigravity"])?, saved);
        }
        run(&["user-instructions", agent, "--restore"])?;
        assert!(!path.exists());
    }
    let shared = root.join(".gemini/config/GEMINI.md");
    let original = "\u{feff}# Existing\r\n";
    fs::write(&shared, original)?;
    let mut revision = run(&["instruction-sets", "list"])?["revision"]
        .as_str()
        .unwrap()
        .to_owned();
    for id in ["review", "default", "tests"] {
        fs::write(root.join("part.md"), format!(" {id}\n"))?;
        let next = run(&[
            "instruction-sets",
            "save",
            id,
            "--name",
            id,
            "--from",
            "part.md",
            "--agent",
            "antigravity",
            "--agent",
            "agy",
            "--enable",
            "--revision",
            &revision,
        ])?;
        assert!(run(&["instruction-sets", "remove", id, "--revision", &revision]).is_err());
        revision = next["revision"].as_str().unwrap().to_owned();
    }
    let moved = run(&[
        "instruction-sets",
        "move",
        "tests",
        "up",
        "--revision",
        &revision,
    ])?;
    let before = run(&["instruction-sets", "publish", "agy"])?;
    assert_eq!(before["text"], json!("default\n\ntests\n\nreview"));
    assert_eq!(
        run(&["instruction-sets", "publish", "claude"])?["text"],
        json!("")
    );
    let state = run(&[
        "instruction-sets",
        "extra",
        "agy",
        "--from",
        "instructions.md",
        "--revision",
        moved["revision"].as_str().unwrap(),
    ])?;
    assert_eq!(state["sets"][0]["agents"], json!(["agy"]));
    let apply = |preview: &Value| {
        run(&[
            "instruction-sets",
            "publish",
            "antigravity",
            "--apply",
            "--revision",
            preview["revision"].as_str().unwrap(),
        ])
    };
    assert!(apply(&before).is_err());
    assert_eq!(fs::read_to_string(&shared)?, original);
    let preview = run(&["instruction-sets", "publish", "agy"])?;
    assert_eq!(
        preview["text"],
        json!("default\n\ntests\n\nreview\n\nShared text")
    );
    fs::write(&shared, "# Concurrent edit\n")?;
    assert!(apply(&preview).is_err());
    assert_eq!(fs::read_to_string(&shared)?, "# Concurrent edit\n");
    fs::write(&shared, original)?;
    assert_eq!(apply(&preview)?["applied"], json!(true));
    assert_eq!(run(&["user-instructions", "agy"])?["text"], preview["text"]);
    run(&["user-instructions", "antigravity", "--restore"])?;
    assert_eq!(fs::read_to_string(&shared)?, original);
    Ok(())
}

#[test]
fn settings_mcp_switches_only_connected_gateway_models_in_managed_menus() -> Result<()> {
    use std::{io::Write, process::Stdio};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(root.join("settings.json"),json!({"listen":"127.0.0.1:39461","providers":[{
        "id":"p","models":["m","n","outside"],"model_reasoning_levels":{"n":["low","medium","high"]},
        "endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}).to_string())?;
    let command = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_crabforge-cli"));
        cmd.arg("--data-dir")
            .arg(root)
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("CODEX_HOME", root)
            .env("CLAUDE_CONFIG_DIR", root)
            .env("OPENCODE_CONFIG", root.join("opencode.jsonc"))
            .env("GROK_HOME", root.join("grok"))
            .env("QWEN_HOME", root.join("qwen"))
            .env("CRABFORGE_QWEN", root.join("uninstalled-qwen"))
            .env("PATH", root);
        cmd
    };
    let rpc = |name: &str, args: Value| -> Result<Value> {
        let mut child = command()
            .args(["mcp", "settings"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let req = json!({"jsonrpc":"2.0","id":42,"method":"tools/call","params":{"name":name,"arguments":args}});
        writeln!(child.stdin.take().unwrap(), "{req}")?;
        let output = child.wait_with_output()?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let reply: Value = nextjson::from_slice(&output.stdout).map_err(anyhow::Error::msg)?;
        ensure!(
            reply.get("id") == Some(&json!(42)) && !reply.to_string().contains("private-fixture"),
            "{reply}"
        );
        let result = &reply["result"];
        if result["isError"].as_bool() == Some(true) {
            return Ok(Value::Null);
        }
        nextjson::from_str(result["content"][0]["text"].as_str().unwrap())
            .map_err(anyhow::Error::msg)
    };
    let pick =
        |agent: &str, model: &str| rpc("set_agent_model", json!({"agent":agent,"value":model}));
    let saved = rpc("set_setting", json!({"key":"groupFirstToken","value":12}))?;
    assert_eq!(saved["restart"], json!(true));
    let repeated = rpc("set_setting", json!({"key":"groupFirstToken","value":12}))?;
    assert_eq!(repeated["restart"], json!(false));
    let clients = [
        "codex",
        "claude",
        "opencode",
        "antigravity",
        "agy",
        "gemini",
        "grok",
        "qwen",
    ];
    let mut save = command();
    save.args(["profile", "save", "office"]);
    for client in clients {
        assert!(pick(client, "p/n")?.is_null());
        for id in ["m", "n"] {
            save.arg("--client").arg(format!("{client}=p/{id}"));
        }
    }
    let claude = root.join("crabforge.settings.json");
    let codex = root.join("crabforge.config.toml");
    let modern = root.join(".gemini/config/config.json");
    let legacy = root.join(".antigravity/settings.json");
    assert!(!claude.exists() && !codex.exists() && !modern.exists());
    fs::write(&claude, "{\n // private-fixture\n \"theme\":\"dark\"\n}\n")?;
    for output in [
        save.output()?,
        command().args(["profile", "use", "office"]).output()?,
    ] {
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let original = fs::read(root.join("client-profiles.json"))?;
    let status = rpc("get_config", json!({}))?;
    for client in clients {
        let row = status["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"].as_str() == Some(client))
            .unwrap();
        assert_eq!(row["connected"], json!(true), "{row}");
        assert_eq!(row["fields"][0]["value"], json!("p/m"), "{row}");
        assert!(pick(client, "p/outside")?.is_null(), "{client}");
        let result = pick(client, "p/n")?;
        assert_eq!(
            result.get("changed"),
            Some(&json!(true)),
            "{client}: {result}"
        );
        assert_eq!(
            pick(client, "p/n")?.get("changed"),
            Some(&json!(false)),
            "{client}"
        );
    }
    let status = rpc("get_config", json!({}))?;
    assert!(
        status["agents"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["fields"][0]["value"] == json!("p/n")),
        "{status}"
    );
    let effort = |level: &str| {
        rpc(
            "set_agent_model",
            json!({"agent":"antigravity","value":level,"field":"effort"}),
        )
    };
    assert!(effort("max")?.is_null());
    assert_eq!(effort("high")?["changed"], json!(true));
    let agy = |level: &str| {
        rpc(
            "set_agent_model",
            json!({"agent":"agy","value":level,"field":"effort"}),
        )
    };
    assert!(agy("max")?.is_null());
    assert_eq!(agy("high")?["changed"], json!(true));
    let subagent = |value: &str| {
        rpc(
            "set_agent_model",
            json!({"agent":"agy","value":value,"field":"subagent"}),
        )
    };
    assert!(subagent("gemini-flash")?.is_null());
    let saved = fs::read(root.join("agy-gateway.json"))?;
    assert_eq!(subagent("p/m")?["restart"], json!(false));
    assert_eq!(subagent("p/m")?["changed"], json!(false));
    assert_eq!(crabforge_core::config::load(root)?.agy_subagent, "p/m");
    assert_eq!(subagent("")?["changed"], json!(true));
    assert!(crabforge_core::config::load(root)?.agy_subagent.is_empty());
    assert_eq!(fs::read(root.join("agy-gateway.json"))?, saved);
    let grok = |level: &str| {
        rpc(
            "set_agent_model",
            json!({"agent":"grok","value":level,"field":"effort"}),
        )
    };
    assert!(grok("max")?.is_null());
    assert_eq!(grok("high")?["changed"], json!(true));
    assert_eq!(grok("high")?["changed"], json!(false));
    assert_eq!(pick("grok", "p/m")?["changed"], json!(true));
    assert!(
        !fs::read_to_string(root.join("grok/config.toml"))?.contains("default_reasoning_effort")
    );
    let (session, selected) = crabforge_core::client_setup::agy::launch(
        root,
        &crabforge_core::config::load(root)?,
        None,
    )?;
    assert_eq!(selected, "crabforge/p/n:high");
    let menu: Value = nextjson::from_slice(&fs::read(session.path())?).unwrap();
    let rows = &menu["customModelsConfig"]["customModels"];
    assert_eq!(rows[&selected[..]]["thinkingLevel"], json!("high"));
    assert_eq!(
        rows["crabforge/p/n:low"]["modelName"],
        json!("gemini-api://p/n")
    );
    assert!(rows.get("crabforge/p/outside").is_none());
    assert_eq!(rows.as_object().unwrap().len(), 5);
    assert!(!root.join(".gemini/antigravity-cli/settings.json").exists());
    assert!(!root.join(".gemini/settings.json").exists());
    assert!(!root.join(".gemini/.env").exists());
    assert!(
        rpc(
            "set_agent_model",
            json!({"agent":"gemini","value":"high","field":"effort"})
        )?
        .is_null()
    );
    let gemini: Value = nextjson::from_slice(&fs::read(root.join("gemini-gateway.json"))?).unwrap();
    assert_eq!(
        gemini,
        json!({"model":"p/n","effort":"","models":["p/m","p/n"]})
    );
    assert_eq!(pick("antigravity", "p/n")?["changed"], json!(false));
    let reasoning = |level: &str| {
        rpc(
            "set_agent_model",
            json!({"agent":"codex","value":level,"field":"effort"}),
        )
    };
    assert!(reasoning("xhigh")?.is_null());
    assert_eq!(reasoning("low")?["changed"], json!(true));
    assert_eq!(reasoning("low")?["changed"], json!(false));
    assert!(fs::read_to_string(&codex)?.contains("model_reasoning_effort = \"low\""));
    assert_eq!(reasoning("")?["changed"], json!(true));
    assert!(!fs::read_to_string(&codex)?.contains("model_reasoning_effort"));
    for path in [&modern, &legacy] {
        let config: Value = nextjson::from_slice(&fs::read(path)?).unwrap();
        assert_eq!(config["models"]["defaultModelId"], json!("p/n:high"));
        assert_eq!(config["models"]["list"].as_array().unwrap().len(), 4);
    }
    assert_eq!(fs::read(root.join("client-profiles.json"))?, original);
    let claude_text = fs::read_to_string(&claude)?;
    assert!(claude_text.contains("private-fixture"));
    let code = fs::read_to_string(&codex)?;
    assert!(code.starts_with("# Crabforge gateway profile\n"));
    assert!(code.contains("model = \"p/n\""));
    let profile = crabforge_core::toml_config::parse(&code)?;
    let catalog = profile["model_catalog_json"].as_str().unwrap();
    let directory = fs::read(catalog)?;
    fs::write(catalog, b"{\"models\":[{\"slug\":\"p/m\"}]}")?;
    assert!(pick("codex", "p/m")?.is_null());
    assert_eq!(fs::read_to_string(&codex)?, code);
    fs::write(catalog, directory)?;
    for conflict in [
        "requires_openai_auth = true",
        "experimental_bearer_token = 'private-fixture'",
        "http_headers = { auTHOrization = 'private-fixture' }",
        "env_http_headers = { X-Api-Key = 'PRIVATE_TOKEN' }",
        "model_catalog_url = 'https://example.org/private-fixture'",
    ] {
        let mut custom = profile.clone();
        let conflict = crabforge_core::toml_config::parse(conflict)?;
        let (field, item) = conflict.iter().next().unwrap();
        custom
            .get_mut("model_providers")
            .and_then(|providers| providers.get_mut("crabforge"))
            .and_then(Value::as_object_mut)
            .unwrap()
            .insert(field.into(), item.clone());
        let custom = crabforge_core::toml_config::render(&code, &custom)?;
        assert_ne!(custom, code);
        fs::write(&codex, &custom)?;
        assert!(pick("codex", "p/m")?.is_null());
        let out = command()
            .args(["client-setup", "codex", "--model", "p/m"])
            .output()?;
        assert!(!out.status.success());
        assert_eq!(fs::read_to_string(&codex)?, custom);
    }
    fs::write(&codex, &code)?;
    assert_eq!(reasoning("high")?["changed"], json!(true));
    assert_eq!(pick("codex", "p/m")?["changed"], json!(true));
    assert!(!fs::read_to_string(&codex)?.contains("model_reasoning_effort"));
    assert_eq!(pick("codex", "p/n")?["changed"], json!(true));
    assert_eq!(fs::read_to_string(&codex)?, code);
    let ambiguous = claude_text.replacen("\"options\"", r#""opt\u0069ons":[],"options""#, 1);
    assert_ne!(ambiguous, claude_text);
    fs::write(&claude, &ambiguous)?;
    assert!(pick("claude", "p/m")?.is_null());
    assert_eq!(fs::read_to_string(&claude)?, ambiguous);
    fs::write(&claude, &claude_text)?;
    let qwen = root.join("qwen/settings.json");
    fs::write(
        &qwen,
        r#"{"providers":{},"ui":{"theme":"private-fixture"}}"#,
    )?;
    let setup = command()
        .args(["client-setup", "qwen", "--model", "p/m"])
        .output()?;
    ensure!(
        setup.status.success(),
        "{}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let receipt = fs::read_dir(root)?
        .filter_map(|v| v.ok())
        .map(|v| v.path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("qwen-limits-")
        })
        .unwrap();
    let old_receipt = fs::read(&receipt)?;
    assert_eq!(pick("qwen", "p/n")?["changed"], json!(true));
    let selected: Value = nextjson::from_slice(&fs::read(&qwen)?).unwrap();
    assert_eq!(selected["model"]["name"], json!("crabforge/p/n"));
    assert_eq!(selected["providers"]["crabforge"]["model"], json!("p/n"));
    assert_eq!(selected["ui"]["theme"], json!("private-fixture"));
    assert_ne!(fs::read(&receipt)?, old_receipt);
    assert_eq!(pick("qwen", "p/m")?["changed"], json!(true));
    assert_eq!(fs::read(&receipt)?, old_receipt);
    let before = fs::read(&modern)?;
    for path in [&legacy, &codex, &claude] {
        let custom = fs::read_to_string(path)?.replace("39461", "39998");
        fs::write(path, &custom)?;
    }
    for client in ["codex", "claude", "antigravity"] {
        assert!(pick(client, "p/m")?.is_null());
    }
    assert_eq!(fs::read(&modern)?, before);
    assert_eq!(fs::read_to_string(&codex)?, code.replace("39461", "39998"));
    assert_eq!(
        fs::read_to_string(&claude)?,
        claude_text.replace("39461", "39998")
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn catalog_sync_preserves_names_and_batch_api_edits_are_atomic() -> Result<()> {
    use crabforge_test_support::server::{Router, get, serve};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("settings.json");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let count = Arc::new(AtomicUsize::new(0));
    let app=Router::new().route("/v1/models",get(move |_| {
        let n=count.fetch_add(1,Ordering::Relaxed);
        async move { match n {
            1 => json!({"data":[{"id":"stable"},{"id":"daily","free":true}]}),
            _ => json!({"data":[{"id":"stable"},{"id":"vendor/a","context_length":64000,"service_tiers":["priority",{"id":"ultrafast"},null,"priority"]},{"id":"daily","context_length":7}]}),
        }.to_string() }
    }));
    let server = tokio::spawn(serve(listener, app));
    fs::write(&path,json!({"providers":[{"id":"p","models":["stable","vendor/a"],"endpoints":{"chat":base,"responses":base,"models_url":format!("{base}/models")},"upstream_names":{"*":"relay/*","vendor/a":"special"}}]}).to_string())?;
    let run = |args: &[&str]| -> Result<String> {
        let out = Command::new(env!("CARGO_BIN_EXE_carbforge-cli"))
            .arg("--data-dir")
            .arg(dir.path())
            .args(args)
            .output()?;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(String::from_utf8(out.stdout)?)
    };
    let before = fs::read(&path)?;
    for bad in ["missing", "other"] {
        assert!(run(&["model", "api", "p/stable", &format!("p/{bad}"), "responses"]).is_err());
    }
    assert!(run(&["model", "api", "p/stable", "gemini"]).is_err());
    assert_eq!(fs::read(&path)?, before);
    run(&["model", "api", "p/stable", "p/vendor/a", "responses"])?;
    run(&["model", "id", "p/vendor/a", "daily"])?;
    assert_eq!(
        run(&["models", "p"])?.lines().collect::<Vec<_>>(),
        ["stable", "daily"]
    );
    assert_eq!(run(&["models", "p", "--sync"])?.trim(), "stable");
    let cfg = crabforge_core::config::load(dir.path())?;
    assert_eq!(cfg.providers[0].upstream_names.len(), 1);
    assert!(cfg.providers[0].free_models.is_empty());
    assert_eq!(
        nextjson::from_str::<Value>(&run(&["model", "apis"])?).unwrap(),
        json!({"p/daily":"responses","p/stable":"responses"})
    );
    run(&["model", "api", "p/daily", "--reset"])?;
    run(&["model", "id", "p/vendor/a", "temporary"])?;
    assert_eq!(
        crabforge_core::config::load(dir.path())?.providers[0].models,
        ["stable"]
    );
    run(&["model", "id", "p/temporary", "daily"])?;
    run(&["models", "p", "--sync"])?;
    let cfg = crabforge_core::config::load(dir.path())?;
    let p = &cfg.providers[0];
    assert_eq!(p.models, ["stable", "daily"]);
    assert_eq!(p.wire_name("daily"), "relay/vendor/a");
    assert_eq!(p.token_limits("daily").0, Some(64000));
    let choices = nextjson::from_str::<Value>(&run(&["model", "apis", "p"])?).unwrap();
    assert_eq!(choices["p/daily"]["preferred"], json!("chat"));
    assert_eq!(choices["p/stable"]["preferred"], json!("responses"));
    assert!(run(&["model", "tier", "p/stable", "fast"]).is_err());
    run(&["model", "fast-offered", "p/stable", "on"])?;
    assert_eq!(
        run(&["model", "tier", "p/stable"])?.trim(),
        "p/stable: usual"
    );
    run(&["model", "tier", "p/stable", "fast"])?;
    run(&["model", "fast-offered", "p/stable", "off"])?;
    let saved = crabforge_core::config::load(dir.path())?;
    assert_eq!(saved.providers[0].max_tier("stable"), None);
    assert_eq!(saved.model_tiers["p/stable"].id(), "priority");
    run(&["model", "tier", "p/stable", "--reset"])?;
    run(&["model", "tier", "p/daily", "ultra-fast"])?;
    run(&["model", "tier", "p/daily", "fast", "--agent", "Codex"])?;
    run(&["model", "id", "p/vendor/a", "--reset"])?;
    assert_eq!(
        run(&["model", "tier", "p/vendor/a"])?.trim(),
        "p/vendor/a: ultrafast"
    );
    assert_eq!(
        run(&["model", "tier", "p/vendor/a", "--agent", "codex"])?.trim(),
        "p/vendor/a: fast"
    );
    run(&["model", "tier", "p/vendor/a", "usual"])?;
    run(&["model", "tier", "p/vendor/a", "--reset", "--agent", "codex"])?;
    let cfg = crabforge_core::config::load(dir.path())?;
    assert!(cfg.agent_tiers.is_empty() && cfg.model_tiers.is_empty());
    server.abort();
    Ok(())
}

#[test]
fn antigravity_setup_stages_both_app_versions_and_respects_unmanaged_gateways() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let modern = root.join(".gemini/config/config.json");
    let legacy = root.join(".antigravity/settings.json");
    fs::create_dir_all(modern.parent().unwrap())?;
    fs::create_dir_all(legacy.parent().unwrap())?;
    fs::write(root.join("settings.json"),json!({"listen":"127.0.0.1:39465","providers":[{
        "id":"r","models":["flash","other","flash:high","retired","retired:high"],"endpoints":{"chat":"http://127.0.0.1:1/v1"},
        "model_directory":{"fetched_at":1,"available":["flash","other","flash:high","retired"],"delisted":["retired:high"]},
        "model_reasoning_levels":{"flash":["low","medium","high"],"other":["medium","high"],"retired":["low","high"]},
        "contexts":{"flash":92000,"other":80000}}],"groups":{"team":["r/flash","r/other"]},
        "group_labels":{"team":"Review"},"agent_windows":{"antigravity":{"group/team":64000}}}).to_string())?;
    let run = |args: &[&str]| -> Result<()> {
        let out = Command::new(env!("CARGO_BIN_EXE_crabforge-cli"))
            .arg("--data-dir")
            .arg(root)
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("AGY_LLM_GATEWAY_API_KEY", "not-for-settings")
            .args(args)
            .output()?;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(())
    };
    let setup = ["client-setup", "antigravity", "--model", "group/team"];
    let user = r#"{"userSettings":{"theme":"dark"},"models":{"favorite":true}}"#;
    fs::write(&modern, user)?;
    fs::write(&legacy, r#"{"gateway":{"url":"https://custom.example"}}"#)?;
    assert!(run(&setup).is_err());
    assert_eq!(fs::read_to_string(&modern)?, user);
    fs::write(
        &legacy,
        "{\n // preserve this comment\n \"plugins\":[]\n}\n",
    )?;
    run(&setup)?;
    run(&setup)?;
    let saved = fs::read_to_string(&modern)?;
    assert!(!saved.contains("not-for-settings") && !saved.contains("apiKey"));
    let app: Value = nextjson::from_str(&saved).unwrap();
    assert_eq!(app["userSettings"]["theme"], json!("dark"));
    assert_eq!(app["models"]["favorite"], json!(true));
    assert_eq!(app["gateway"]["wireProtocol"], json!("openai"));
    assert_eq!(app["models"]["defaultModelId"], json!("group/team:medium"));
    assert_eq!(
        app["models"]["listSource"],
        json!(
            "http://127.0.0.1:39465/agent/antigravity/v1/models?format=antigravity&start=group%2Fteam"
        )
    );
    assert!(fs::read_to_string(&legacy)?.contains("preserve this comment"));
    assert!(run(&["client-setup", "antigravity", "--model", "r/retired:high"]).is_err());
    for (id, expected) in [
        ("r/retired", "r/retired"),
        ("group/team:max", "group/team:high"),
        ("r/flash:high", "r/flash:high"),
    ] {
        run(&["client-setup", "antigravity", "--model", id])?;
        let saved: Value = nextjson::from_slice(&fs::read(&modern)?).unwrap();
        assert_eq!(saved["models"]["defaultModelId"], json!(expected));
    }
    run(&[
        "profile",
        "save",
        "project",
        "--client",
        "antigravity=group/team",
        "--client",
        "antigravity=r/flash",
    ])?;
    run(&["profile", "use", "project"])?;
    let app: Value = nextjson::from_slice(&fs::read(&modern)?).unwrap();
    assert!(app["models"].get("listSource").is_none());
    let list = app["models"]["list"].as_array().unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0]["displayName"], json!("Review (Medium)"));
    assert_eq!(list[1]["maxTokens"], json!(64000));
    assert_eq!(list[2]["modelId"], json!("r/flash"));
    let custom = fs::read_to_string(&legacy)?.replace("39465", "39466");
    fs::write(&legacy, &custom)?;
    assert!(run(&setup).is_err());
    assert_eq!(fs::read_to_string(&legacy)?, custom);
    run(&[
        "client-setup",
        "antigravity",
        "--model",
        "r/flash",
        "--file",
        modern.to_str().unwrap(),
    ])?;
    assert_eq!(fs::read_to_string(&legacy)?, custom);
    Ok(())
}

#[test]
fn codex_web_run_preserves_profile_edits_and_rejects_conflicting_headers() -> Result<()> {
    use crabforge_core::toml_config;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(root.join("settings.json"), json!({"providers":[{"id":"p","models":["m","n"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}).to_string())?;
    let path = root.join("crabforge.config.toml");
    let setup = |args: &[&str]| -> Result<String> {
        let out = Command::new(env!("CARGO_BIN_EXE_crabforge-cli"))
            .arg("--data-dir")
            .arg(root)
            .env("CODEX_HOME", root)
            .args(["client-setup", "codex"])
            .args(args)
            .output()?;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(fs::read_to_string(&path)?)
    };
    let default = setup(&[])?;
    assert!(default.contains("web_search = \"disabled\""));
    assert!(!default.contains("actor-authorization"));
    let live = setup(&["--web-run", "live"])?;
    let mut custom = toml_config::parse(&live)?;
    let provider = &custom["model_providers"]["crabforge"];
    assert_eq!(provider["request_max_retries"], json!(0));
    assert_eq!(provider["stream_max_retries"], json!(0));
    assert_eq!(custom["web_search"].as_str(), Some("live"));
    assert_eq!(
        custom["features"]["standalone_web_search"].as_bool(),
        Some(true)
    );
    assert_eq!(
        custom["features"]["image_generation"].as_bool(),
        Some(false)
    );
    let headers = custom
        .get_mut("model_providers")
        .and_then(|providers| providers.get_mut("crabforge"))
        .and_then(|profile| profile.get_mut("http_headers"))
        .and_then(Value::as_object_mut)
        .unwrap();
    assert_eq!(
        headers["x-openai-actor-authorization"].as_str(),
        Some("crabforge-web-run")
    );
    headers.insert("x-local".into(), "custom".into());
    let custom = toml_config::render(&live, &custom)?;
    fs::write(&path, format!("{custom}\n# user comment\n"))?;
    let refreshed = setup(&["--model", "p/n"])?;
    assert!(refreshed.contains("web_search = \"live\"") && refreshed.contains("crabforge-web-run"));
    let cached = setup(&["--web-run", "cached"])?;
    assert!(cached.contains("web_search = \"cached\"") && cached.contains("crabforge-web-run"));
    let off = setup(&["--web-run", "off"])?;
    assert!(off.contains("# user comment") && off.contains("x-local") && off.contains("custom"));
    assert!(!off.contains("actor-authorization") && off.contains("web_search = \"disabled\""));
    assert!(setup(&["--web-run", "enabled"]).is_err());
    assert_eq!(fs::read_to_string(&path)?, off);
    for conflict in [
        cached.replace("crabforge-web-run", "custom"),
        cached.replace("http_headers", "env_http_headers"),
        cached.replace("x-openai-actor", "X-OpenAI-Actor"),
    ] {
        fs::write(&path, &conflict)?;
        for mode in ["off", "live"] {
            assert!(
                setup(&["--web-run", mode])
                    .unwrap_err()
                    .to_string()
                    .contains("custom actor header")
            );
            assert_eq!(fs::read_to_string(&path)?, conflict);
        }
    }
    Ok(())
}

#[test]
fn profile_switch_checks_all_clients_before_publishing_and_preserves_user_settings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(root.join("settings.json"), json!({"providers":[{"id":"p","models":["m","n"],"catalog_specs":{"n":{"prices":{"input":1,"output":4}}},"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}).to_string())?;
    let opencode = root.join("opencode.jsonc");
    let claude = root.join("crabforge.settings.json");
    let codex = root.join("crabforge.config.toml");
    let run = |args: &[&str]| -> Result<String> {
        let out = Command::new(env!("CARGO_BIN_EXE_carbforge-cli"))
            .arg("--data-dir")
            .arg(root)
            .env("OPENCODE_CONFIG", &opencode)
            .env("CLAUDE_CONFIG_DIR", root)
            .env("CODEX_HOME", root)
            .env("QWEN_HOME", root.join("qwen"))
            .env("GROK_HOME", root.join("grok"))
            .env("CRABFORGE_QWEN", root.join("uninstalled-qwen"))
            .env("PATH", root)
            .args(args)
            .output()?;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(String::from_utf8(out.stdout)?)
    };
    run(&[
        "profile",
        "save",
        "work",
        "--client",
        "codex=p/n",
        "--client",
        "claude=p/m",
        "--client",
        "opencode=p/m",
        "--client",
        "opencode=p/n",
    ])?;
    assert!(run(&["profile", "save", "work", "--client", "codex=p/missing"]).is_err());
    fs::write(
        &opencode,
        "{\"providers\":{\"crabforge\":{\"package\":\"other\"}}}",
    )?;
    assert!(run(&["profile", "use", "work"]).is_err());
    assert!(!claude.exists() && !codex.exists());
    assert!(!fs::read_dir(root)?.flatten().any(|f| {
        f.file_name()
            .to_string_lossy()
            .starts_with("crabforge-models-")
    }));
    fs::write(
        &opencode,
        "{\n // keep custom settings\n \"theme\": \"system\"\n}\n",
    )?;
    run(&["profile", "use", "work"])?;
    let settings: Value = nextjson::from_slice(&fs::read(&claude)?).unwrap();
    assert_eq!(settings["model"], json!("p/m"));
    assert_eq!(
        settings["modelPicker"]["options"].as_array().unwrap().len(),
        1
    );
    assert!(fs::read_to_string(&codex)?.contains("model = \"p/n\""));
    assert!(fs::read_to_string(&opencode)?.contains("crabforge/p/m"));
    run(&[
        "profile",
        "save",
        "second",
        "--client",
        "opencode=p/n",
        "--client",
        "codex=p/m",
    ])?;
    run(&["profile", "use", "second"])?;
    let text = fs::read_to_string(&opencode)?;
    assert!(
        text.contains("keep custom settings")
            && text.contains("crabforge/p/n")
            && !text.contains("p/m")
    );
    assert!(fs::read_to_string(&codex)?.contains("model = \"p/m\""));
    run(&["profile", "remove", "work"])?;
    assert!(!run(&["profile", "list"])?.contains("work"));
    run(&["model", "price", "p/m", "--input", "2", "--output", "5"])?;
    run(&["model", "wire", "p/*", "relay/*-preview"])?;
    assert_eq!(run(&["model", "id", "p/m", "daily"])?.trim(), "p/daily (m)");
    assert_eq!(run(&["model", "id", "p/m"])?.trim(), "p/daily (m)");
    run(&["profile", "use", "second"])?;
    assert!(fs::read_to_string(&codex)?.contains("model = \"p/daily\""));
    assert!(run(&["model", "id", "p/daily", "n"]).is_err());
    assert_eq!(
        run(&["model", "wire", "p/daily"])?.trim(),
        "relay/m-preview (p/*)"
    );
    assert_eq!(
        nextjson::from_str::<Value>(&run(&["model", "ids"])?).unwrap(),
        json!({"p/daily":"m"})
    );
    run(&["model", "id", "p/daily", "--reset"])?;
    run(&["model", "upstream", "p/m", "vendor/production"])?;
    assert_eq!(
        run(&["model", "wire", "p/m"])?.trim(),
        "vendor/production (p/m)"
    );
    assert!(run(&["model", "wire", "p/*"])?.contains("p/m -> vendor/production"));
    assert!(run(&["model", "wire", "p/absent", "bad"]).is_err());
    assert!(run(&["model", "wire", "p/n", "bad name"]).is_err());
    assert_eq!(
        run(&["model", "wire", "p/m", "--reset"])?.trim(),
        "relay/m-preview (p/*)"
    );
    assert_eq!(
        nextjson::from_str::<Value>(&run(&["model", "wires"])?).unwrap(),
        json!({"p/*":"relay/*-preview"})
    );
    run(&["model", "wire", "p/*", "--reset"])?;
    run(&["model", "alias", "m", "family_a"])?;
    run(&["model", "alias", "family-A", "n"])?;
    assert_eq!(run(&["model", "alias", "M-2026-10-01"])?.trim(), "n");
    assert!(run(&["model", "alias", "n", "m"]).is_err());
    assert!(run(&["model", "alias", "n", "N_20260312"]).is_err());
    assert!(run(&["model", "alias", "p/n", "m"]).is_err());
    assert!(run(&["model", "aliases"])?.contains("family-A"));
    run(&["model", "alias", "family_a", "--reset"])?;
    assert_eq!(run(&["model", "alias", "m"])?.trim(), "family_a");
    assert_eq!(run(&["model", "context", "p/*", "1m"])?.trim(), "1000000");
    assert_eq!(run(&["model", "context", "p/m", "8192"])?.trim(), "8192");
    assert_eq!(run(&["model", "output", "p/m", "32k"])?.trim(), "8192");
    assert_eq!(
        run(&["model", "context", "p/m", "--reset"])?.trim(),
        "1000000"
    );
    assert_eq!(run(&["model", "output", "p/m"])?.trim(), "32000");
    assert!(run(&["model", "output", "p/m", "0"]).is_err());
    assert!(run(&["model", "output", "p/m", "4294967296"]).is_err());
    assert_eq!(run(&["model", "output", "p/m", "--reset"])?.trim(), "null");
    assert!(run(&["model", "price", "p/m", "--input", "NaN", "--output", "3"]).is_err());
    assert!(run(&["model", "price", "p/m"])?.contains("\"output\":5"));
    run(&["model", "price", "p/m", "--clear"])?;
    assert_eq!(run(&["model", "price", "p/m"])?.trim(), "null");
    assert!(run(&["model", "price", "p/n", "1,2,3"]).is_err());
    assert!(run(&["model", "price", "p/n", "0,0,0,0"])?.contains("override"));
    assert!(run(&["model", "prices"])?.contains("p/n"));
    assert!(run(&["model", "price", "p/n", "--reset"])?.contains("catalog"));
    assert_eq!(run(&["model", "prices"])?.trim(), "{}");
    run(&[
        "model",
        "price",
        "p/*",
        "3,4,1,5,7",
        "--tier",
        "1m",
        "9,10,2,8,11",
        "--tier",
        "272k",
        "5,6,1,6,9",
    ])?;
    run(&["provider", "rates", "p", "--rate", "0.5"])?;
    let effective = || -> Result<Value> {
        nextjson::from_str(&run(&["model", "price", "p/n"])?).map_err(anyhow::Error::msg)
    };
    let inherited = effective()?;
    assert_eq!(inherited["source"], json!("provider"));
    assert_eq!(inherited["cache_write_1h"].as_f64(), Some(3.5));
    assert_eq!(inherited["tiers"][0]["above"], json!(272000));
    assert_eq!(inherited["tiers"][1]["prices"]["output"].as_f64(), Some(5.));
    assert!(
        run(&[
            "model", "price", "p/*", "--tier", "1k", "3,4,1,5", "--tier", "1000", "3,4,1,5"
        ])
        .is_err()
    );
    assert_eq!(inherited, effective()?);
    run(&["model", "price", "p/n", "0,0,0,0"])?;
    assert_eq!(effective()?["source"], json!("override"));
    run(&["model", "price", "p/n", "--reset"])?;
    assert_eq!(inherited, effective()?);
    run(&["provider", "rates", "p", "--reset"])?;
    run(&["model", "price", "p/*", "--reset"])?;
    assert_eq!(effective()?["source"], json!("catalog"));
    run(&["model", "window", "opencode", "p/n=350k", "*=500k"])?;
    run(&["model", "window", "codex", "512k"])?;
    run(&["model", "compact", "codex", "300k"])?;
    run(&["model", "compact", "400k"])?;
    run(&["model", "compact-pct", "codex", "75%"])?;
    run(&["model", "compact-pct", "claude", "60"])?;
    for bad in [
        &["model", "compact-pct", "opencode", "50"][..],
        &["model", "compact-pct", "codex", "101"],
        &["model", "compact-pct", "codex", "0"],
        &["model", "window", "foo", "8000"],
        &["model", "window", "codex", "*=0"],
        &["model", "window", "codex", "1m", "*=5k"],
    ] {
        assert!(run(bad).is_err());
    }
    run(&["profile", "use", "second"])?;
    assert!(fs::read_to_string(&opencode)?.contains("350000"));
    let catalog = || -> Result<Value> {
        let text = fs::read_to_string(&codex)?;
        let path = text
            .lines()
            .find_map(|s| s.strip_prefix("model_catalog_json = "))
            .unwrap();
        let path: String = if path.starts_with('\'') {
            path.trim_matches('\'').into()
        } else {
            nextjson::from_str(path).unwrap()
        };
        let catalog: Value = nextjson::from_slice(&fs::read(path)?).unwrap();
        Ok(catalog["models"][0].clone())
    };
    assert_eq!(catalog()?["context_window"], json!(512000));
    assert_eq!(catalog()?["auto_compact_token_limit"], json!(225000));
    run(&["model", "compact", "codex", "off"])?;
    run(&["model", "compact-pct", "codex", "100"])?;
    run(&["profile", "use", "second"])?;
    assert!(catalog()?.get("auto_compact_token_limit").is_none());
    run(&["model", "compact", "codex", "every"])?;
    run(&["model", "compact-pct", "codex", "default"])?;
    run(&["model", "window", "codex", "off"])?;
    run(&["profile", "use", "second"])?;
    assert_eq!(catalog()?["context_window"], json!(1000000));
    assert_eq!(catalog()?["auto_compact_token_limit"], json!(400000));
    run(&["model", "compact-at", "p/*", "500k"])?;
    run(&["model", "compact-at", "p/m", "260k"])?;
    run(&[
        "profile",
        "save",
        "both",
        "--client",
        "claude=p/m",
        "--client",
        "codex=p/m",
    ])?;
    run(&["profile", "use", "both"])?;
    let settings: Value = nextjson::from_slice(&fs::read(&claude)?).unwrap();
    assert_eq!(
        settings["modelSettings"]["p/m"]["autoCompactWindow"],
        json!(260000)
    );
    assert_eq!(
        settings["env"]["CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"],
        json!("60")
    );
    assert_eq!(catalog()?["auto_compact_token_limit"], json!(260000));
    fs::write(
        &claude,
        fs::read_to_string(&claude)?.replace("260000", "199999"),
    )?;
    run(&["model", "compact-at", "p/m", "--reset"])?;
    run(&["profile", "use", "both"])?;
    assert!(fs::read_to_string(&claude)?.contains("199999"));
    assert_eq!(catalog()?["auto_compact_token_limit"], json!(500000));
    assert!(run(&["model", "compact", "qwen", "on"]).is_err());
    run(&["model", "compact", "grok", "off"])?;
    run(&["model", "compact-pct", "grok", "65"])?;
    run(&["model", "compact-pct", "qwen", "70"])?;
    run(&[
        "profile", "save", "native", "--client", "grok=p/m", "--client", "qwen=p/n",
    ])?;
    run(&["profile", "use", "native"])?;
    let grok = fs::read_to_string(root.join("grok/config.toml"))?;
    assert!(grok.contains("auto_compact_threshold_percent = 32"));
    assert!(grok.contains("/agent/grok/v1"));
    let qwen = || -> Result<Value> {
        nextjson::from_slice(&fs::read(root.join("qwen/settings.json"))?)
            .map_err(anyhow::Error::msg)
    };
    assert_eq!(
        qwen()?["context"]["autoCompactThreshold"].as_f64(),
        Some(0.70)
    );
    assert_eq!(qwen()?["model"]["name"], json!("p/n"));
    run(&["model", "compact-pct", "qwen", "default"])?;
    run(&["client-setup", "qwen", "--model", "p/m"])?;
    assert!(qwen()?.get("context").is_none());
    assert_eq!(
        qwen()?["modelProviders"]["openai"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    Ok(())
}
