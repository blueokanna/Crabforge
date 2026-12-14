use anyhow::{Context, Result, ensure};
use crabforge_core::{config, gateway::local_directory};
use crabforge_test_support::server::{Incoming, IntoResponse, Router, StatusCode, any, serve};
use nextjson::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};

const PASSPHRASE: &str = "fixture-encryption-passphrase";
const SECRET: &str = "fixture-storage-secret";
const UPSTREAM: &str = "fixture-provider-token";

async fn prepare(root: &Path) -> Result<String> {
    let provider = json!({"id":"office","models":["chat","reason"],"model_reasoning_levels":{"reason":["low","medium","high"]},"endpoints":{"chat":"http://127.0.0.1:1/v1","anthropic":"http://127.0.0.1:1"}});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &json!({"providers":[provider]}).to_string(),
        "office",
        UPSTREAM,
    )?;
    let accounts: Value =
        nextjson::from_str(&local_directory(root, false, None, None).await?).unwrap();
    Ok(accounts[0]["pin"].as_str().unwrap().to_owned())
}

fn run(root: &Path, args: &[&str]) -> Result<Value> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_crabforge-cli"));
    command
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("CODEX_HOME", root.join("codex"))
        .env("CLAUDE_CONFIG_DIR", root.join("claude"))
        .env("PI_CODING_AGENT_DIR", root.join("pi"))
        .env("OPENCODE_CONFIG", root.join("opencode.jsonc"))
        .env("GROK_HOME", root.join("grok"))
        .env("CRABFORGE_QWEN", root.join("uninstalled-qwen"))
        .env("QWEN_HOME", root.join("qwen"));
    let sync = args.contains(&"sync")
        || args.contains(&"sync-definitions")
        || args.contains(&"sync-settings");
    if sync {
        command.env("BACKUP_STORAGE_SECRET", SECRET);
    } else {
        command.env_remove("BACKUP_STORAGE_SECRET");
    }
    let mut child = command
        .arg("--data-dir")
        .arg(root)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if sync {
        writeln!(child.stdin.take().unwrap(), "{PASSPHRASE}")?;
    }
    let output = child.wait_with_output()?;
    let out = String::from_utf8(output.stdout)?;
    let err = String::from_utf8(output.stderr)?;
    for value in [PASSPHRASE, SECRET, UPSTREAM] {
        assert!(!out.contains(value) && !err.contains(value));
    }
    ensure!(output.status.success(), "{err}");
    if args.starts_with(&["agents", "undo-settings"]) {
        ensure!(out.is_empty(), "unexpected recovery output");
        return Ok(Value::Null);
    }
    if args.starts_with(&["client-setup"]) || args.starts_with(&["profile", "use"]) {
        ensure!(!out.trim().is_empty(), "missing client destination");
        for path in out.lines() {
            ensure!(
                fs::canonicalize(path)?.starts_with(fs::canonicalize(root)?),
                "unexpected client destination"
            );
        }
        return Ok(Value::Null);
    }
    if args.starts_with(&["profile", "save"]) || args.starts_with(&["profile", "remove"]) {
        ensure!(out.is_empty(), "unexpected profile output");
        return Ok(Value::Null);
    }
    nextjson::from_str(&out).map_err(anyhow::Error::msg)
}

#[test]
fn storage_specific_flags_are_checked_before_using_credentials_or_opening_a_connection()
-> Result<()> {
    let root = tempfile::tempdir()?;
    for url in ["github://owner/repo", "azure://store/vault"] {
        let error = run(
            root.path(),
            &["usage-sync", url, "--password-env", "BACKUP_STORAGE_SECRET"],
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("requires WebDAV or S3"),
            "{error:#}"
        );
    }
    for prefix in [
        &["memory", "sync"][..],
        &["gateway-key", "groups", "sync"],
        &["profile", "sync"],
        &["settings", "sync"],
        &["agents", "sync"],
        &["agents", "sync-settings"],
        &["project-mcp", "library", "sync-definitions"],
        &["provider", "sync"],
        &["commands", "sync-definitions"],
        &["subagents", "sync-definitions"],
        &["rules", "sync-definitions"],
        &["skills", "sync-definitions"],
        &["plugin-bundles", "sync-definitions"],
        &["hooks", "sync-definitions"],
        &["environment", "sync-definitions"],
        &["instruction-sets", "sync-definitions"],
    ] {
        for (options, reason) in [
            (
                &["azure://store/vault?sv=2023-11-03&sig=fixture-storage-secret"][..],
                "without a query",
            ),
            (
                &["azure://store/vault", "--sas-env", "BACKUP_STORAGE_SECRET"],
                "expected an Azure SAS",
            ),
            (
                &["azure://store/vault", "--region", "auto"],
                "require s3://",
            ),
            (
                &["s3://vault", "--account-key-env", "BACKUP_STORAGE_SECRET"],
                "require azure://",
            ),
            (
                &["https://example.org/", "--sas-env", "BACKUP_STORAGE_SECRET"],
                "require azure://",
            ),
            (
                &["github://owner/repo", "--region", "auto"][..],
                "require s3://",
            ),
            (&["github://owner/repo", "--user", "unused"], "omit --user"),
            (
                &[
                    "github://owner/repo",
                    "--secret-key-env",
                    "BACKUP_STORAGE_SECRET",
                ],
                "require s3://",
            ),
            (
                &[
                    "github://owner/repo",
                    "--token-env",
                    "BACKUP_STORAGE_SECRET",
                    "--branch",
                    "broken..ref",
                ],
                "invalid GitHub branch",
            ),
            (
                &[
                    "https://example.org/",
                    "--user",
                    "team",
                    "--token-env",
                    "BACKUP_STORAGE_SECRET",
                ],
                "requires github://",
            ),
            (&["s3://vault", "--branch", "main"], "requires github://"),
            (
                &[
                    "s3://vault",
                    "--access-key-id",
                    "client",
                    "--token-env",
                    "BACKUP_STORAGE_SECRET",
                ],
                "requires github://",
            ),
        ] {
            let error = run(root.path(), &[prefix, options].concat()).unwrap_err();
            assert!(
                format!("{error:#}").contains(reason),
                "{options:?}: {error:#}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn desktop_sync_resolves_an_implicit_effort_against_the_installed_menu() -> Result<()> {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let remote = bytes.clone();
    let app = Router::new().fallback(any(move |Incoming { headers, body, .. }| {
        let remote = remote.clone();
        async move {
            let mut data = remote.lock().unwrap();
            if body.is_empty() {
                return if data.is_empty() {
                    StatusCode::NOT_FOUND.into_response()
                } else {
                    ([("etag", r#""initial""#)], data.clone()).into_response()
                };
            }
            assert!(data.is_empty(), "a local implicit effort was uploaded");
            assert_eq!(headers.get("if-none-match").unwrap().to_str().unwrap(), "*");
            *data = body.to_vec();
            StatusCode::CREATED.into_response()
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/backup/", listener.local_addr()?);
    let server = tokio::spawn(serve(listener, app));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut models= (0..31).map(|n|format!("base{n}")).collect::<Vec<_>>();
        models.push("reason".into());
        let mut args=vec!["profile".to_owned(),"save".into(),"full".into()];
        for model in &models {args.extend(["--client".into(),format!("antigravity=p/{model}")]);}
        let args=args.iter().map(String::as_str).collect::<Vec<_>>();
        let sync=|root:&Path,revision:Option<&str>| {
            let mut args=vec!["agents","sync",&url];
            if let Some(revision)=revision {args.extend(["--apply",revision]);}
            run(root,&args)
        };
        for (first,pinned,expected) in [(true,false,"p/reason"),(false,true,"p/reason"),(false,false,"p/reason:medium")] {
            let dir=tempfile::tempdir()?;
            let root=dir.path();
            let levels=if first {vec!["medium"]}else{vec!["low","medium","high"]};
            fs::write(root.join("settings.json"),json!({"listen":"127.0.0.1:3330","providers":[{"id":"p","models":models,"model_reasoning_levels":{"reason":levels},"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}).to_string())?;
            if pinned {
                run(root,&args)?;
                run(root,&["profile","use","full"])?;
            } else {
                run(root,&["client-setup","antigravity","--model",if first {"p/reason"}else{"p/base0"}])?;
            }
            let preview=sync(root,None)?;
            assert_eq!(preview[if first {"upload"}else{"download"}],json!(["antigravity"]),"{preview}");
            sync(root,preview["revision"].as_str())?;
            for path in [".gemini/config/config.json",".antigravity/settings.json"] {
                let settings:Value=nextjson::from_slice(&fs::read(root.join(path))?).unwrap();
                assert_eq!(settings["models"]["defaultModelId"],json!(expected));
                if pinned {assert_eq!(settings["models"]["list"].as_array().unwrap().len(),32);}
            }
            let repeat=sync(root,None)?;
            for key in ["upload","download","skipped"] {assert_eq!(repeat[key],json!([]),"{repeat}");}
        }
        Ok(())
    }).await??;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn two_clients_merge_setup_sections_in_one_encrypted_s3_object() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let pin = prepare(a.path()).await?;
    let imported = prepare(b.path()).await?;
    let object = Arc::new(Mutex::new((Vec::<u8>::new(), 0)));
    let remote = object.clone();
    let app = Router::new().route(
        "/api/vault/notes/crabforge.crabforge-backup",
        any(move |Incoming { headers, body, .. }| {
            let object = remote.clone();
            async move {
                let auth = headers.get("authorization").unwrap().to_str().unwrap();
                assert!(
                    auth.contains("Credential=client/") && auth.contains("/auto/s3/aws4_request")
                );
                assert!(!auth.contains(SECRET));
                let mut state = object.lock().unwrap();
                let etag = format!("\"v{}\"", state.1);
                if body.is_empty() {
                    return if state.0.is_empty() {
                        StatusCode::NOT_FOUND.into_response()
                    } else {
                        ([("etag", etag)], state.0.clone()).into_response()
                    };
                }
                if state.0.is_empty() {
                    assert_eq!(headers.get("if-none-match").unwrap().to_str().unwrap(), "*");
                } else if headers.get("if-match").unwrap().to_str().unwrap() != etag {
                    return StatusCode::PRECONDITION_FAILED.into_response();
                }
                let text = std::str::from_utf8(&body).unwrap();
                assert!(text.contains("crabforge-backup"));
                for value in [
                    "Fixture private note",
                    "TeamFixture",
                    "PortableFixture",
                    "office/chat",
                    "office/reason",
                    "agy.model",
                    "agy.subagent",
                    "FixtureMcpServer",
                    "review-commands",
                    "review-subagents",
                    "review-skills",
                    "review-rules",
                    "review-hooks",
                    "review-instructions",
                    "FIXTURE_MODE",
                    "Inspect the fixture",
                    "api.example.org",
                    "groupPatience",
                    "searcherThen",
                    SECRET,
                    UPSTREAM,
                    PASSPHRASE,
                ] {
                    assert!(!text.contains(value));
                }
                state.0 = body.to_vec();
                state.1 += 1;
                StatusCode::CREATED.into_response()
            }
        }),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/api", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, app));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let a = a.path();
        let b = b.path();
        let memory = &["memory", "sync"][..];
        let groups = &["gateway-key", "groups", "sync"][..];
        let profiles = &["profile", "sync"][..];
        let preferences = &["settings", "sync"][..];
        let sync = |root: &Path, command: &[&str], preview: Option<&Value>| -> Result<Value> {
            let mut args = command.to_vec();
            args.extend([
                "s3://vault/notes",
                "--endpoint",
                &endpoint,
                "--access-key-id",
                "client",
                "--secret-key-env",
                "BACKUP_STORAGE_SECRET",
                "--path-style",
                "--region",
                "auto",
            ]);
            if let Some(preview) = preview {
                args.extend([
                    "--apply",
                    preview["revision"].as_str().context("missing revision")?,
                ]);
                if root == a {
                    args.extend(["--every", if command == memory { "0" } else { "15" }]);
                }
            }
            run(root, &args)
        };
        fs::create_dir_all(a.join("memory"))?;
        fs::write(a.join("memory/one.md"), "# Fixture private note\n")?;
        run(a, &["gateway-key", "groups", "add", "TeamFixture", &pin])?;
        let stale = sync(a, groups, None)?;
        let first = sync(a, memory, None)?;
        assert_eq!(first["uploaded"], json!(1));
        assert_eq!(object.lock().unwrap().1, 0);
        let saved = sync(a, memory, Some(&first))?;
        let schedule = |section: &str, action: &str| run(a, &["sync-schedule", section, action]);
        assert_eq!(saved["schedule"], schedule("memory", "status")?);
        assert_eq!(saved["schedule"]["minutes"], json!(0));
        assert_eq!(saved["schedule"]["destination"], json!("s3://vault/notes"));
        let error = sync(a, groups, Some(&stale)).unwrap_err();
        assert!(error.to_string().contains("preview"), "{error}");
        assert_eq!(schedule("groups", "status")?["configured"], json!(false));
        assert_eq!(object.lock().unwrap().1, 1);
        let team = sync(a, groups, None)?;
        assert_eq!(team["upload"], json!(["TeamFixture"]));
        sync(a, groups, Some(&team))?;
        assert_eq!(schedule("groups", "status")?["minutes"], json!(15));
        let notes = sync(b, memory, None)?;
        assert_eq!(notes["downloaded"], json!(1));
        sync(b, memory, Some(&notes))?;
        assert!(fs::read_to_string(b.join("memory/one.md"))?.contains("Fixture private note"));
        fs::write(b.join("memory/two.md"), "# A second note\n")?;
        sync(b, memory, Some(&sync(b, memory, None)?))?;
        let restore = sync(b, groups, None)?;
        assert_eq!(restore["download"], json!(["TeamFixture"]));
        sync(b, groups, Some(&restore))?;
        assert_eq!(
            run(b, &["gateway-key", "groups", "list"])?[0]["accounts"],
            json!([imported])
        );
        assert_eq!(object.lock().unwrap().1, 3);
        assert_eq!(schedule("memory", "now")?["report"]["downloaded"], json!(1));
        assert!(fs::read_to_string(a.join("memory/two.md"))?.contains("A second note"));
        run(
            b,
            &["gateway-key", "groups", "add", "SecondFixture", &imported],
        )?;
        sync(b, groups, Some(&sync(b, groups, None)?))?;
        assert_eq!(
            schedule("groups", "now")?["report"]["download"],
            json!(["SecondFixture"])
        );
        assert_eq!(schedule("groups", "manual")?["minutes"], json!(0));
        assert_eq!(schedule("memory", "60")?["minutes"], json!(60));
        run(
            a,
            &[
                "profile",
                "save",
                "PortableFixture",
                "--client",
                "codex=office/chat",
                "--client",
                "claude=office/chat",
            ],
        )?;
        let saved = sync(a, profiles, Some(&sync(a, profiles, None)?))?;
        assert_eq!(saved["upload"], json!(["PortableFixture"]));
        assert_eq!(saved["schedule"], schedule("profiles", "status")?);
        let stale = sync(b, profiles, None)?;
        assert_eq!(stale["download"], json!(["PortableFixture"]));
        assert_eq!(run(b, &["profile", "list"])?, json!({}));
        run(
            b,
            &[
                "profile",
                "save",
                "Other",
                "--client",
                "antigravity=office/chat",
            ],
        )?;
        assert!(sync(b, profiles, Some(&stale)).is_err());
        let mixed = sync(b, profiles, Some(&sync(b, profiles, None)?))?;
        assert_eq!(mixed["upload"], json!(["Other"]));
        assert_eq!(mixed["download"], json!(["PortableFixture"]));
        assert_eq!(
            schedule("profiles", "now")?["report"]["download"],
            json!(["Other"])
        );
        assert_eq!(run(a, &["profile", "list"])?, run(b, &["profile", "list"])?);
        run(b, &["profile", "remove", "Other"])?;
        sync(b, profiles, Some(&sync(b, profiles, None)?))?;
        assert_eq!(
            schedule("profiles", "now")?["report"]["localChanges"][0]["after"],
            Value::Null
        );
        run(
            a,
            &[
                "profile",
                "save",
                "PortableFixture",
                "--client",
                "codex=office/chat",
            ],
        )?;
        run(
            b,
            &[
                "profile",
                "save",
                "PortableFixture",
                "--client",
                "claude=office/chat",
            ],
        )?;
        sync(b, profiles, Some(&sync(b, profiles, None)?))?;
        let error = schedule("profiles", "now").unwrap_err();
        assert!(
            format!("{error:#}").contains("both copies changed client profile"),
            "{error:#}"
        );
        assert_eq!(schedule("profiles", "status")?["failed"], json!(true));
        assert_eq!(
            run(a, &["profile", "list"])?,
            json!({"PortableFixture":{"codex":["office/chat"]}})
        );
        let edit = |root: &Path, change: fn(&mut config::Config)| -> Result<()> {
            let before = config::snapshot(root)?;
            let mut cfg = config::Config::parse(&before)?;
            change(&mut cfg);
            config::save(root, &before, &cfg.to_json()?)
        };
        edit(a, |cfg| {
            cfg.default_group_patience = 18;
            cfg.searcher_then = vec!["office/chat".into()];
            cfg.search_count = Some(5);
            cfg.image_gen = "off".into();
            cfg.share_lan = true;
            cfg.mcp_router = true;
            cfg.usage_history = true;
            cfg.search_all = true;
        })?;
        let draft = sync(a, preferences, None)?;
        assert_eq!(
            draft["upload"],
            json!(["groupPatience", "imageGen", "searchCount", "searcherThen"])
        );
        let saved = sync(a, preferences, Some(&draft))?;
        assert_eq!(saved["schedule"], schedule("settings", "status")?);
        let stale = sync(b, preferences, None)?;
        assert_eq!(stale["download"], draft["upload"]);
        edit(b, |cfg| {
            cfg.classify_timeout = 17;
            cfg.redact_requests = true;
            cfg.listen = "127.0.0.1:4567".parse().unwrap();
        })?;
        assert!(sync(b, preferences, Some(&stale)).is_err());
        let mixed = sync(b, preferences, Some(&sync(b, preferences, None)?))?;
        assert_eq!(mixed["upload"], json!(["classifyTimeout"]));
        assert_eq!(mixed["download"], draft["upload"]);
        let cfg = config::load(b)?;
        assert_eq!(cfg.listen.port(), 4567);
        assert!(
            cfg.redact_requests
                && !cfg.share_lan
                && !cfg.mcp_router
                && !cfg.usage_history
                && !cfg.search_all
        );
        assert_eq!(cfg.default_group_patience, 18);
        assert_eq!(cfg.image_gen, "off");
        assert_eq!(cfg.searcher_then, ["office/chat"]);
        edit(a, |cfg| cfg.search_count = None)?;
        let mixed = schedule("settings", "now")?;
        assert_eq!(mixed["report"]["upload"], json!(["searchCount"]));
        assert_eq!(mixed["report"]["download"], json!(["classifyTimeout"]));
        assert_eq!(config::load(a)?.classify_timeout, 17);
        edit(b, |cfg| cfg.default_group_patience = 9)?;
        sync(b, preferences, Some(&sync(b, preferences, None)?))?;
        assert_eq!(config::load(b)?.search_count, None);
        edit(a, |cfg| cfg.default_group_patience = 22)?;
        let conflict = schedule("settings", "now").unwrap_err();
        assert!(format!("{conflict:#}").contains("both copies changed setting groupPatience"));
        assert_eq!(config::load(a)?.default_group_patience, 22);
        assert_eq!(schedule("settings", "off")?["configured"], json!(false));
        let definitions = &["project-mcp", "library", "sync-definitions"][..];
        let library = &["project-mcp", "library"][..];
        let server = a.join("server.json");
        fs::write(
            &server,
            r#"{"transport":"stdio","command":"fixture","env":{"TOKEN":"${MCP_TOKEN}"}}"#,
        )?;
        run(
            a,
            &[
                library,
                &[
                    "save",
                    "FixtureMcpServer",
                    "--from",
                    server.to_str().unwrap(),
                ],
            ]
            .concat(),
        )?;
        let preview = sync(a, definitions, None)?;
        assert_eq!(preview["upload"], json!(["FixtureMcpServer"]));
        let saved = sync(a, definitions, Some(&preview))?;
        assert_eq!(saved["schedule"], schedule("mcp", "status")?);
        let preview = sync(b, definitions, None)?;
        assert_eq!(preview["download"], json!(["FixtureMcpServer"]));
        sync(b, definitions, Some(&preview))?;
        let copy = run(b, &[library, &["list"]].concat())?;
        assert_eq!(
            copy["servers"][0]["server"]["config"]["hidden"],
            json!(true)
        );
        assert_eq!(copy["placements"], json!([]));
        let agents = &["agents", "sync"][..];
        let install =
            |root: &Path, id: &str, model: &str| run(root, &["client-setup", id, "--model", model]);
        for client in [
            "agy",
            "antigravity",
            "codex",
            "claude",
            "gemini",
            "opencode",
            "grok",
            "qwen",
        ] {
            install(
                a,
                client,
                if matches!(client, "agy" | "antigravity") {
                    "office/reason:high"
                } else {
                    "office/reason"
                },
            )?;
            install(b, client, "office/chat")?;
        }
        let codex = a.join("codex/crabforge.config.toml");
        let profile = fs::read_to_string(&codex)?.replacen(
            "model = ",
            "model_reasoning_effort = \"low\"\nmodel = ",
            1,
        );
        fs::write(&codex, profile)?;
        let grok = a.join("grok/config.toml");
        let receiving_grok = b.join("grok/config.toml");
        let original = fs::read_to_string(&receiving_grok)?;
        let mut receiving = crabforge_core::toml_config::parse(&original)?;
        crabforge_core::toml_config::table(&mut receiving, "features")?
            .insert("campaigns".into(), true.into());
        fs::write(&receiving_grok, crabforge_core::toml_config::render(&original, &receiving)?)?;
        let text = fs::read_to_string(&grok)?;
        let mut profile = crabforge_core::toml_config::parse(&text)?;
        crabforge_core::toml_config::table(&mut profile, "models")?
            .insert("default_reasoning_effort".into(), "medium".into());
        fs::write(&grok, crabforge_core::toml_config::render(&text, &profile)?)?;
        let file = a.join("claude/crabforge.settings.json");
        let mut profile = nextjson::from_slice::<Value>(&fs::read(&file)?).unwrap();
        profile
            .as_object_mut()
            .unwrap()
            .insert("effortLevel".into(), json!("high"));
        fs::write(&file, profile.to_string())?;
        let draft = sync(a, agents, None)?;
        assert_eq!(
            draft["upload"],
            json!([
                "agy",
                "antigravity",
                "claude",
                "codex",
                "gemini",
                "grok",
                "opencode",
                "qwen"
            ])
        );
        let applied = sync(a, agents, Some(&draft))?;
        assert_eq!(applied["schedule"], schedule("agents", "status")?);
        let draft = sync(b, agents, None)?;
        assert_eq!(draft["download"], applied["upload"]);
        let cli = b.join("agy-gateway.json");
        let original = fs::read(&cli)?;
        fs::remove_file(&cli)?;
        assert_eq!(sync(b, agents, None)?["skipped"], json!(["agy"]));
        fs::write(
            &cli,
            json!({"model":"office/chat","effort":"","models":["office/chat"]}).to_string(),
        )?;
        assert_eq!(sync(b, agents, None)?["skipped"], json!(["agy"]));
        fs::write(&cli, original)?;
        let read =
            |file: &Path| -> Result<Value> { Ok(nextjson::from_slice(&fs::read(file)?).unwrap()) };
        assert_eq!(read(&cli)?["model"], json!("office/chat"));
        let claude = b.join("claude/crabforge.settings.json");
        let source = fs::read_to_string(&claude)?;
        fs::write(&claude, format!("// keep user preference\n{source}"))?;
        assert!(sync(b, agents, Some(&draft)).is_err());
        assert_eq!(read(&cli)?["model"], json!("office/chat"));
        sync(b, agents, Some(&sync(b, agents, None)?))?;
        assert_eq!(read(&cli)?["model"], json!("office/reason"));
        assert_eq!(read(&cli)?["effort"], json!("high"));
        assert_eq!(read(&b.join("gemini-gateway.json"))?, json!({"model":"office/reason","effort":""}));
        assert!(!b.join(".gemini/.env").exists());
        let claude = fs::read_to_string(&claude)?;
        assert!(
            claude.contains("// keep user preference")
                && claude.contains("office/reason")
                && claude.contains("\"high\""),
            "{claude}"
        );
        let grok = crabforge_core::toml_config::parse(&fs::read_to_string(receiving_grok)?)?;
        assert_eq!(grok["features"]["campaigns"], json!(false));
        assert_eq!(
            grok["models"]["default_reasoning_effort"].as_str(),
            Some("medium")
        );
        assert_eq!(
            grok["models"]["default"].as_str(),
            Some("crabforge/office/reason")
        );
        assert_eq!(
            read(&b.join("opencode.jsonc"))?["model"],
            json!("crabforge/office/reason")
        );
        assert_eq!(
            read(&b.join("qwen/settings.json"))?["model"]["name"],
            json!("office/reason")
        );
        let codex = crabforge_core::toml_config::parse(&fs::read_to_string(b.join("codex/crabforge.config.toml"))?)?;
        assert_eq!(codex["model"].as_str(), Some("office/reason"));
        assert_eq!(codex["model_reasoning_effort"].as_str(), Some("low"));
        for path in [".gemini/config/config.json", ".antigravity/settings.json"] {
            assert_eq!(
                read(&b.join(path))?["models"]["defaultModelId"],
                json!("office/reason:high")
            );
        }
        assert!(!b.join(".gemini/antigravity-cli/settings.json").exists());
        assert!(run(a, &["agents", "agy-subagent", "gemini-flash"]).is_err());
        let writes = object.lock().unwrap().1;
        run(a, &["agents", "agy-subagent", "office/chat"])?;
        let route = sync(a, agents, None)?;
        assert_eq!(route["upload"], json!(["agy.subagent"]));
        sync(a, agents, Some(&route))?;
        let route = sync(b, agents, None)?;
        assert_eq!(route["download"], json!(["agy.subagent"]));
        assert_eq!(run(b, &["agents", "agy-subagent"])?["agy.subagent"], json!(""));
        sync(b, agents, Some(&route))?;
        assert_eq!(run(b, &["agents", "agy-subagent"])?["agy.subagent"], json!("office/chat"));
        assert_eq!(object.lock().unwrap().1, writes + 1);
        run(b, &["agents", "agy-subagent", "--clear"])?;
        install(b, "agy", "office/reason:low")?;
        install(a, "claude", "office/chat")?;
        let mut profile = nextjson::from_slice::<Value>(&fs::read(&file)?).unwrap();
        profile.as_object_mut().unwrap().remove("effortLevel");
        fs::write(&file, profile.to_string())?;
        sync(b, agents, Some(&sync(b, agents, None)?))?;
        let mixed = schedule("agents", "now")?;
        assert_eq!(mixed["report"]["upload"], json!(["claude"]));
        assert_eq!(mixed["report"]["download"], json!(["agy", "agy.subagent"]));
        assert_eq!(run(a, &["agents", "agy-subagent"])?["agy.subagent"], json!(""));
        assert_eq!(read(&a.join("agy-gateway.json"))?["effort"], json!("low"));
        install(b, "agy", "office/chat")?;
        sync(b, agents, Some(&sync(b, agents, None)?))?;
        install(a, "agy", "office/reason:medium")?;
        assert!(
            format!("{:#}", schedule("agents", "now").unwrap_err())
                .contains("both copies changed client selection agy")
        );
        assert_eq!(
            read(&a.join("agy-gateway.json"))?["effort"],
            json!("medium")
        );
        assert_eq!(schedule("agents", "off")?["configured"], json!(false));
        let providers = &["provider", "sync"][..];
        edit(a, |cfg| {
            cfg.providers.push(
                nextjson::from_value(json!({
                    "id":"relay", "models":["r1"], "key_env":"LOCAL_RELAY_KEY",
                    "endpoints":{"responses":"https://api.example.org/v1"},
                    "contexts":{"r1":64000}, "outputs":{"r1":4096},
                    "model_reasoning_levels":{"r1":["low","high"]}, "max_rpm":23
                }))
                .unwrap(),
            );
        })?;
        let first = sync(a, providers, None)?;
        assert_eq!(first["skipped"], json!(["office"]));
        assert_eq!(first["upload"], json!(["relay"]));
        assert!(!first.to_string().contains("LOCAL_RELAY_KEY"));
        let saved = sync(a, providers, Some(&first))?;
        assert_eq!(saved["schedule"], schedule("providers", "status")?);
        let preview = sync(b, providers, None)?;
        assert_eq!(preview["download"], json!(["relay"]));
        assert_eq!(config::load(b)?.providers.len(), 1);
        sync(b, providers, Some(&preview))?;
        let cfg = config::load(b)?;
        assert!(cfg.disabled_providers.contains("relay"));
        let relay = &cfg.providers[1];
        assert!(relay.key_env.is_empty());
        assert_eq!(relay.max_rpm, 0);
        assert_eq!(relay.model_reasoning_levels["r1"], ["low", "high"]);
        assert_eq!(relay.outputs["r1"], 4096);
        assert_eq!(relay.contexts["r1"], 64000);
        edit(b, |cfg| cfg.providers[1].models.push("r2".into()))?;
        sync(b, providers, Some(&sync(b, providers, None)?))?;
        assert_eq!(
            schedule("providers", "now")?["report"]["download"],
            json!(["relay"])
        );
        let cfg = config::load(a)?;
        assert!(!cfg.disabled_providers.contains("relay"));
        assert_eq!(cfg.providers[1].models, ["r1", "r2"]);
        assert_eq!(cfg.providers[1].max_rpm, 23);
        assert_eq!(cfg.providers[1].key_env, "LOCAL_RELAY_KEY");
        edit(b, |cfg| {
            cfg.providers[1].endpoints.responses = "https://different.example.org/v1".into()
        })?;
        let report = sync(b, providers, None)?;
        assert_eq!(report["skipped"], json!(["office", "relay"]));
        assert_eq!(report["upload"], json!([]));
        edit(b, |cfg| cfg.providers.truncate(1))?;
        let report = sync(b, providers, None)?;
        assert_eq!(report["skipped"], json!(["office", "relay"]));
        assert_eq!(report["download"], json!([]));
        assert_eq!(schedule("providers", "off")?["configured"], json!(false));
        for section in ["commands", "subagents"] {
            let definitions = &[section, "sync-definitions"];
            let name = format!("review-{section}");
            let file = |root: &Path| root.join(section).join("library.json");
            let mut entry = json!({"name":name,"description":"Review","prompt":"Inspect the fixture","agents":["claude"]});
            if section == "subagents" {
                let fields = entry.as_object_mut().unwrap();
                fields.insert("model".into(), json!("office/reason"));
                fields.insert("effort".into(), json!("high"));
                fields.insert("mcp".into(), json!(["FixtureMcpServer"]));
            }
            let mut data = json!({"entries":{},"applied":{},"pending":null});
            data.get_mut("entries").unwrap().as_object_mut().unwrap().insert(name.clone(), entry);
            fs::create_dir_all(a.join(section))?;
            fs::write(file(a), data.to_string())?;
            let preview = sync(a, definitions, None)?;
            assert_eq!(preview["upload"], json!([name]));
            assert!(!preview.to_string().contains("Inspect the fixture"));
            sync(a, definitions, Some(&preview))?;
            let preview = sync(b, definitions, None)?;
            assert_eq!(preview["download"], json!([name]));
            assert!(!file(b).exists());
            sync(b, definitions, Some(&preview))?;
            let mut copy = read(&file(b))?;
            assert_eq!(copy["entries"][name.as_str()]["agents"], json!([]));
            assert_eq!(copy["applied"], json!({}));
            if section == "subagents" {
                assert_eq!(copy["entries"][name.as_str()]["effort"], json!("high"));
                assert_eq!(copy["entries"][name.as_str()]["mcp"], json!(["FixtureMcpServer"]));
            }
            let edited = copy.get_mut("entries").unwrap().get_mut(&name).unwrap();
            *edited.get_mut("prompt").unwrap() = json!("Review updated fixture");
            fs::write(file(b), copy.to_string())?;
            sync(b, definitions, Some(&sync(b, definitions, None)?))?;
            let plan = schedule(section, "now")?;
            assert_eq!(plan["report"]["skipped"], json!([name]));
            assert_eq!(read(&file(a))?["entries"][name.as_str()]["prompt"], json!("Inspect the fixture"));
            assert_eq!(schedule(section, "off")?["configured"], json!(false));
        }
        let input = a.join("sources");
        fs::create_dir_all(input.join("templates"))?;
        fs::write(input.join("SKILL.md"), "---\nname: review-skills\ndescription: Review\n---\nInspect the fixture\n")?;
        fs::write(input.join("templates/table.bin"), [0, 255, 33])?;
        let source = input.to_str().context("fixture path")?;
        run(a, &["skills", "import", source])?;
        let grouped = run(a, &["skills", "group", "Inspect", "review-skills"])?;
        let revision = grouped["group_revision"].as_str().unwrap();
        run(a, &["skills", "group", "Quality checks", "--rename-from", "Inspect", "--revision", revision])?;
        let rule = a.join("review.md");
        fs::write(&rule, "Inspect the fixture\n")?;
        run(a, &["rules", "save", "review-rules", "--from", rule.to_str().unwrap(), "--path", "src/**"])?;
        fs::create_dir_all(a.join("hooks"))?;
        fs::write(a.join("hooks/library.json"), json!({"hooks":{"review-hooks":{
            "name":"review-hooks", "event":"after-tool", "matcher":"edit", "command":"echo Inspect the fixture", "timeout":5, "agents":["claude"]
        }},"publications":[],"pending":null}).to_string())?;
        for section in ["rules", "skills", "hooks"] {
            let command = &[section, "sync-definitions"];
            let name = format!("review-{section}");
            let preview = sync(a, command, None)?;
            assert_eq!(preview["upload"], json!([name]));
            sync(a, command, Some(&preview))?;
            let download = sync(b, command, None)?;
            assert_eq!(download["download"], json!([name]));
            assert!(!download.to_string().contains("Inspect the fixture"));
            sync(b, command, Some(&download))?;
            let library = read(&b.join(section).join("library.json"))?;
            let entry = &library[section][name.as_str()];
            assert_eq!(entry["agents"], json!([]));
            if section == "skills" {
                let list = run(b, &["skills", "list"])?;
                assert_eq!(list["groups"],json!([{"name":"Quality checks","skills":["review-skills"]}]));
                let snapshot = Path::new(list["skills"][0]["snapshot"].as_str().unwrap());
                assert!(snapshot.starts_with(b));
                assert_eq!(fs::read(snapshot.join("templates/table.bin"))?, [0, 255, 33]);
                assert_eq!(entry["source"], json!(""));
                run(b, &["skills", "assign", &name, "--agent", "codex"])?;
                let ungrouped = run(b, &["skills", "ungroup", "Quality checks"])?;
                assert_eq!(ungrouped["groups"],json!([]));
                assert_eq!(fs::read(b.join("codex/skills/review-skills/templates/table.bin"))?, [0, 255, 33]);
            } else if section == "hooks" {
                assert_eq!(entry["command"], json!("echo Inspect the fixture"));
                assert_eq!(entry["matcher"], json!("edit"));
                assert_eq!(entry["timeout"], json!(5));
                assert_eq!(library["publications"], json!([]));
            } else {
                assert_eq!(entry["paths"], json!(["src/**"]));
            }
            assert_eq!(schedule(section, "now")?["report"]["upload"], json!([]));
            assert_eq!(schedule(section, "off")?["configured"], json!(false));
        }
        fs::create_dir_all(a.join("environment"))?;
        fs::write(a.join("environment/library.json"), json!({"variables":{"FIXTURE_MODE":{
            "name":"FIXTURE_MODE", "value":UPSTREAM, "agents":["codex"]
        }},"applied":[],"pending":null}).to_string())?;
        let names = &["environment", "sync-definitions"];
        let preview = sync(a, names, None)?;
        assert_eq!(preview["upload"], json!(["FIXTURE_MODE"]));
        sync(a, names, Some(&preview))?;
        sync(b, names, Some(&sync(b, names, None)?))?;
        let variables = read(&b.join("environment/library.json"))?;
        assert_eq!(variables["variables"]["FIXTURE_MODE"]["value"], json!(""));
        assert_eq!(variables["variables"]["FIXTURE_MODE"]["agents"], json!([]));
        assert_eq!(variables["applied"], json!([]));
        assert_eq!(schedule("env", "now")?["report"]["upload"], json!([]));
        assert_eq!(schedule("environment", "off")?["configured"], json!(false));
        let library = run(a, &["instruction-sets", "list"])?;
        let saved=run(a, &["instruction-sets", "save", "review-instructions", "--name", "Review", "--from", rule.to_str().unwrap(), "--agent", "agy", "--enable", "--revision", library["revision"].as_str().unwrap()])?;
        let source = a.join("local-source.md");
        fs::write(&source, "Local-only text")?;
        run(a, &["instruction-sets", "save", "machine", "--name", "Local", "--link", source.to_str().unwrap(), "--agent", "agy", "--enable", "--revision", saved["revision"].as_str().unwrap()])?;
        fs::remove_file(&source)?;
        let sets = &["instruction-sets", "sync-definitions"];
        let preview = sync(a, sets, None)?;
        assert_eq!(preview["upload"], json!(["review-instructions"]));
        assert_eq!(preview["skipped"], json!(["machine"]));
        assert!(!preview.to_string().contains("local-source.md"));
        sync(a, sets, Some(&preview))?;
        let incoming = sync(b, sets, None)?;
        assert_eq!(incoming["download"], json!(["review-instructions"]));
        assert!(!incoming.to_string().contains("Inspect the fixture"));
        sync(b, sets, Some(&incoming))?;
        let copied = run(b, &["instruction-sets", "list"])?;
        assert_eq!(copied["sets"][0]["text"],json!("Inspect the fixture"));
        assert_eq!(copied["sets"][0]["agents"],json!([]));
        assert_eq!(copied["sets"][0]["on"],json!(false));
        assert!(!b.join(".gemini/config/GEMINI.md").exists());
        assert_eq!(schedule("instructions", "now")?["report"]["upload"], json!([]));
        assert_eq!(schedule("instructions", "off")?["configured"], json!(false));
        assert_eq!(schedule("mcp", "now")?["report"]["upload"], json!([]));
        assert_eq!(schedule("mcp", "off")?["configured"], json!(false));
        assert_eq!(schedule("groups", "now")?["report"]["download"], json!([]));
        assert_eq!(schedule("memory", "now")?["report"]["uploaded"], json!(0));
        assert_eq!(schedule("profiles", "off")?["configured"], json!(false));
        assert_eq!(schedule("groups", "off")?["configured"], json!(false));
        assert_eq!(schedule("memory", "off")?["configured"], json!(false));
        assert_eq!(object.lock().unwrap().1, 29);
        let command = &["agents", "sync-settings"];
        for root in [a,b] { fs::create_dir_all(root.join("pi"))?; }
        fs::write(a.join("pi/settings.json"),json!({"theme":"light","defaultModel":"private","env":{"PI_KEY":UPSTREAM}}).to_string())?;
        let file = b.join("pi/settings.json");
        let original = json!({"theme":"dark", "packages":["npm:keep"], "env":{"PI_KEY":UPSTREAM}}).to_string();
        fs::write(&file,&original)?;
        let preview = sync(a, command, None)?;
        assert!(preview["upload"].as_array().unwrap().contains(&json!("pi.theme")));
        sync(a,command,Some(&preview))?;
        let stale=sync(b,command,None)?;
        fs::write(&file,format!("{original}\n"))?;
        assert!(sync(b,command,Some(&stale)).is_err());
        let incoming=sync(b,command,None)?;
        assert!(incoming["download"].as_array().unwrap().contains(&json!("pi.theme")));
        sync(b,command,Some(&incoming))?;
        let applied=fs::read_to_string(&file)?;
        assert_eq!(read(&file)?["theme"],json!("light"));
        assert!(applied.contains(UPSTREAM) && applied.contains("npm:keep"));
        let recovery=fs::read(b.join("client-settings/pi.bin"))?;
        assert!(!String::from_utf8_lossy(&recovery).contains(UPSTREAM));
        let undo=&["agents","undo-settings","pi"];
        fs::write(&file,format!("{applied}\n"))?;
        assert!(run(b,undo).is_err());
        fs::write(&file,applied)?;
        run(b,undo)?;
        assert_eq!(fs::read_to_string(&file)?,format!("{original}\n"));
        assert!(run(b,undo).is_err());
        assert_eq!(schedule("agent-files", "off")?["configured"], json!(false));
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}
