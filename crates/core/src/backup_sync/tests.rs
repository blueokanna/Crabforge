use super::*;
use courierust::courierust_http::StatusCode;
use crabforge_test_support::server::{Incoming, IntoResponse, Router, any, serve};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use tokio::net::TcpListener;

mod magpie;

const PASSWORD: &str = "storage-password-fixture";
const PASSPHRASE: &str = "encrypted-backup-fixture";

fn options<'a>(url: &'a str, revision: Option<&'a str>) -> Options<'a> {
    Options {
        url,
        user: "sync-user",
        password: PASSWORD,
        passphrase: PASSPHRASE,
        revision,
    }
}

#[tokio::test]
async fn unreadable_schedule_allows_one_off_sync_and_only_revision_checked_recovery() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let requests = Arc::new(AtomicUsize::new(0));
    let router = Router::new().fallback(any({
        let requests = requests.clone();
        move |req: Incoming| {
            requests.fetch_add(1, Ordering::SeqCst);
            async move {
                assert!(req.body.is_empty());
                StatusCode::NOT_FOUND.into_response()
            }
        }
    }));
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/backup/", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, router));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let root = dir.path();
        let memory = Section::Memory;
        let file = root.join(memory.file());
        fs::write(&file, PASSWORD)?;
        let broken = memory.manage(root, "status", None)?;
        assert_eq!(broken["unavailable"], json!(true));
        assert!(!broken.to_string().contains(PASSWORD));
        let revision = broken["revision"].as_str().unwrap();
        let preview = memory.synchronize(root, options(&url, None), None)?;
        let apply = || options(&url, preview["revision"].as_str());
        assert_eq!(
            memory.synchronize(root, apply(), None)?["applied"],
            json!(true)
        );
        assert!(memory.synchronize(root, apply(), Some(3)).is_err());
        assert!(memory.manage(root, "now", Some(revision)).is_err());
        assert_eq!(fs::read_to_string(&file)?, PASSWORD);
        assert_eq!(requests.load(Ordering::SeqCst), 2);
        memory.manage(root, "off", Some(revision))?;
        assert!(!file.exists());
        assert!(memory.synchronize(root, apply(), Some(3)).is_err());
        let preview = memory.synchronize(root, options(&url, None), None)?;
        let saved =
            memory.synchronize(root, options(&url, preview["revision"].as_str()), Some(3))?;
        assert!(memory.manage(root, "off", Some(revision)).is_err());
        assert_eq!(memory.manage(root, "status", None)?, saved["schedule"]);
        fs::write(&file, b"damaged")?;
        assert!(memory.manage(root, "off", Some(revision)).is_err());
        memory.manage(root, "off", None)?;
        assert!(!file.exists());
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn mcp_definitions_sync_disabled_without_logins_or_placements() -> Result<()> {
    use crate::project_mcp::library::{Edit, edit, gateway_servers};
    let first = tempfile::tempdir()?;
    let second = tempfile::tempdir()?;
    let foreign = json!({"name":"existing","transport":"http","url":"https://example.org/mcp","agents":["claude"],"note":"keep remote note","disabledTools":["write"]});
    let custom = json!({"name":"foreign","transport":"http","url":"https://private.example.org/mcp","auth":{"managed":true}});
    let bundle = BTreeMap::from([
        ("version".into(), json!(2)),
        ("agents".into(), json!({"agy.model":"magpie/lab/m"})),
        (
            "library".into(),
            json!({"skills":[{"name":"keep"}],"mcp":[foreign.clone(),custom.clone()]}),
        ),
    ]);
    let backup = config::encode_backup(&bundle, PASSPHRASE, "magpie-backup".into())?;
    let remote = Arc::new(Mutex::new(backup));
    let writes = Arc::new(AtomicUsize::new(0));
    let router = Router::new().fallback(any({
        let remote = remote.clone();
        let writes = writes.clone();
        let root = first.path().to_owned();
        move |Incoming { body, headers, .. }| {
            let (remote, writes, root) = (remote.clone(), writes.clone(), root.clone());
            async move {
                let mut bytes = remote.lock().unwrap();
                if body.is_empty() {
                    return ([("etag", r#""current""#)], bytes.clone()).into_response();
                }
                assert_eq!(
                    headers.get("if-match").unwrap().to_str().unwrap(),
                    r#""current""#
                );
                *bytes = body.to_vec();
                if writes.fetch_add(1, Ordering::SeqCst) == 0 {
                    edit(
                        &root,
                        Edit::Save {
                            name: "during".into(),
                            source: json!({"transport":"stdio","command":"second","hidden":true})
                                .to_string(),
                            expected: None,
                        },
                    )
                    .unwrap();
                }
                StatusCode::OK.into_response()
            }
        }
    }));
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/shared.magpie-backup", listener.local_addr()?);
    let server = tokio::spawn(serve(listener, router));
    let exercise = move || -> Result<()> {
        let a = first.path();
        let b = second.path();
        let save =
            |root: &Path, id: &str, config: Value, expected: Option<String>| -> Result<Value> {
                let result = edit(
                    root,
                    Edit::Save {
                        name: id.into(),
                        source: config.to_string(),
                        expected,
                    },
                )?;
                nextjson::from_str(&result).map_err(anyhow::Error::msg)
            };
        let read = |root: &Path| -> Result<Value> {
            nextjson::from_str(&edit(root, Edit::Read)?).map_err(anyhow::Error::msg)
        };
        let entry = |report: &Value, id: &str| {
            report["servers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["name"].as_str() == Some(id))
                .cloned()
                .unwrap()
        };
        let definition = |idle: u32| json!({"transport":"stdio","command":"diagnostics","args":["--format","json"],"env":{"TOKEN":"${FIXTURE_TOKEN}"},"disabled_tools":["write"],"idle_timeout":idle});
        config::write_settings(
            a,
            &config::Config::parse(r#"{"listen":"127.0.0.1:3330","mcp_router":true}"#)?,
        )?;
        let initial = save(a, "tools", definition(75), None)?;
        edit(
            a,
            Edit::Assign {
                name: "tools".into(),
                project: a.into(),
                agent: "claude".into(),
                enabled: true,
                expected: entry(&initial, "tools")["revision"]
                    .as_str()
                    .unwrap()
                    .into(),
            },
        )?;
        let project = fs::read(a.join(".mcp.json"))?;
        for (id, definition) in [
            (
                "dotenv",
                json!({"transport":"stdio","command":"worker","env":{"VALUE":"private-fixture"}}),
            ),
            (
                "argument",
                json!({"transport":"stdio","command":"worker","args":["--api-key","private-fixture"],"hub":"direct"}),
            ),
            (
                "url",
                json!({"transport":"http","url":"https://example.org/?sig=private-fixture"}),
            ),
            (
                "header",
                json!({"transport":"http","url":"https://example.org/","headers":{"Authorization":"Bearer private-fixture"}}),
            ),
        ] {
            save(a, id, definition, None)?;
        }
        let path = a.join("project-mcp/library.json");
        let mut data: Value = nextjson::from_slice(&fs::read(&path)?).unwrap();
        let account = json!({"active":"login","epoch":"epoch","entries":[{"id":"login","label":"private-fixture","at":12}]});
        data.get_mut("servers").unwrap().as_object_mut().unwrap().insert("personal".into(),json!({"config":{"transport":"http","url":"https://example.org/mcp"},"assignments":[],"oauth":account.clone()}));
        fs::write(&path, data.to_string())?;
        let mcp = Section::Mcp;
        let preview = |root: &Path| mcp.synchronize(root, options(&url, None), None);
        let apply = |root: &Path, preview: &Value, interval| {
            mcp.synchronize(root, options(&url, preview["revision"].as_str()), interval)
        };
        let plan = preview(a)?;
        assert_eq!(plan["upload"], json!(["tools"]));
        assert_eq!(plan["download"], json!(["existing"]));
        assert_eq!(
            plan["skipped"],
            json!(["argument", "dotenv", "foreign", "header", "personal", "url"])
        );
        assert!(!plan.to_string().contains("private-fixture"));
        assert_eq!(writes.load(Ordering::SeqCst), 0);
        assert!(
            apply(a, &plan, None)
                .unwrap_err()
                .to_string()
                .contains("changed during sync")
        );
        assert!(apply(a, &plan, None).is_err());
        let data: Value = nextjson::from_slice(&fs::read(&path)?).unwrap();
        assert!(data.get("sync_baselines").is_none() && data["servers"].get("existing").is_none());
        assert_eq!(data["servers"]["personal"]["oauth"], account);
        let result = apply(a, &preview(a)?, Some(0))?;
        assert_eq!(result["upload"], json!(["during"]));
        assert_eq!(fs::read(a.join(".mcp.json"))?, project);
        let (format, merged) = config::decode_backup(&remote.lock().unwrap(), PASSPHRASE)?;
        assert_eq!(format, "magpie-backup");
        assert_eq!(merged["agents"], bundle["agents"]);
        assert_eq!(merged["library"]["skills"], bundle["library"]["skills"]);
        let entries = &merged["library"]["mcp"];
        assert_eq!(entries[0], foreign);
        assert_eq!(entries[1], custom);
        assert_eq!(entries[2]["hidden"], json!(true));
        assert_eq!(entries[2]["idleTimeout"], json!(75));
        assert!(
            entries[2].get("agents").is_none() && !entries.to_string().contains("private-fixture")
        );
        let imported = apply(b, &preview(b)?, Some(0))?;
        assert_eq!(imported["download"], json!(["during", "existing", "tools"]));
        assert!(gateway_servers(b, None)?.is_empty());
        assert!(!b.join(".mcp.json").exists());
        let copy = entry(&read(b)?, "tools");
        assert_eq!(copy["server"]["assignments"], json!([]));
        assert_eq!(
            copy["server"]["config"]["env"]["TOKEN"],
            json!("${FIXTURE_TOKEN}")
        );
        assert_eq!(copy["server"]["config"]["disabled_tools"], json!(["write"]));
        let edited = save(
            b,
            "tools",
            definition(80),
            Some(copy["revision"].as_str().unwrap().into()),
        )?;
        assert_eq!(
            entry(&edited, "tools")["server"]["config"]["idle_timeout"],
            json!(80)
        );
        save(
            b,
            "new",
            json!({"transport":"stdio","command":"unreviewed"}),
            None,
        )?;
        let sent = mcp.manage(b, "now", None)?;
        assert_eq!(sent["report"]["upload"], json!(["tools"]));
        assert_eq!(sent["report"]["skipped"], json!(["foreign", "new"]));
        let kept = mcp.manage(a, "now", None)?;
        assert!(
            kept["report"]["skipped"]
                .as_array()
                .unwrap()
                .contains(&json!("tools"))
        );
        assert_eq!(
            entry(&read(a)?, "tools")["server"]["config"]["idle_timeout"],
            json!(75)
        );
        assert_eq!(fs::read(a.join(".mcp.json"))?, project);
        // A conflict on a server in active use must not prevent an
        // independent download or remove an incompatible remote record.
        let tools = entry(&read(a)?, "tools");
        save(
            a,
            "tools",
            definition(95),
            Some(tools["revision"].as_str().unwrap().into()),
        )?;
        let mut bundle = config::decode_backup(&remote.lock().unwrap(), PASSPHRASE)?.1;
        let rows = bundle
            .get_mut("library")
            .unwrap()
            .get_mut("mcp")
            .unwrap()
            .as_array_mut()
            .unwrap();
        rows.push(json!({"name":"fresh","transport":"stdio","command":"fixture","hidden":true}));
        rows.push(json!({"name":"ambiguous","transport":"stdio","command":"fixture","idleTimeout":5,"idle_timeout":10}));
        rows.push(json!({"name":"oversized","transport":"stdio","command":"fixture","note":"n".repeat(65536)}));
        *remote.lock().unwrap() = config::encode_backup(&bundle, PASSPHRASE, format)?;
        let kept = mcp.manage(a, "now", None)?;
        assert_eq!(kept["report"]["download"], json!(["fresh"]));
        let skipped = kept["report"]["skipped"].as_array().unwrap();
        for name in ["tools", "oversized", "ambiguous"] {
            assert!(skipped.contains(&json!(name)));
        }
        assert_eq!(
            entry(&read(a)?, "tools")["server"]["config"]["idle_timeout"],
            json!(95)
        );
        assert_eq!(fs::read(a.join(".mcp.json"))?, project);
        assert_eq!(writes.load(Ordering::SeqCst), 3);
        let before = fs::read(&path)?;
        bundle.insert("library".into(), json!({"mcp":[],"without":["mcp"]}));
        *remote.lock().unwrap() =
            config::encode_backup(&bundle, PASSPHRASE, "magpie-backup".into())?;
        let error = mcp.manage(a, "now", None).unwrap_err();
        assert_eq!(error.root_cause().to_string(), "remote backup excludes mcp");
        assert_eq!(fs::read(&path)?, before);
        assert_eq!(writes.load(Ordering::SeqCst), 3);
        Ok(())
    };
    tokio::task::spawn_blocking(exercise).await??;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn magpie_settings_preserve_foreign_sections_and_detect_edits_during_upload() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    let remote = Arc::new(Mutex::new(Vec::new()));
    let writes = Arc::new(AtomicUsize::new(0));
    let app = Router::new().fallback(any({
        let remote = remote.clone();
        let writes = writes.clone();
        move |Incoming { body, headers, .. }| {
            let (remote, root, writes) = (remote.clone(), root.clone(), writes.clone());
            async move {
                let mut bytes = remote.lock().unwrap();
                if body.is_empty() {
                    return ([("etag", r#""current""#)], bytes.clone()).into_response();
                }
                assert_eq!(
                    headers.get("if-match").unwrap().to_str().unwrap(),
                    r#""current""#
                );
                *bytes = body.to_vec();
                if writes.fetch_add(1, Ordering::SeqCst) == 0 {
                    let _lock = config::settings_lock(&root).unwrap();
                    let mut cfg = config::load(&root).unwrap();
                    cfg.default_group_first_content = 13;
                    config::write_settings(&root, &cfg).unwrap();
                }
                StatusCode::OK.into_response()
            }
        }
    }));
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/shared.magpie-backup", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, app));
    let exercise = move || -> Result<()> {
        let root = dir.path();
        let mut bundle = BTreeMap::from([
            ("version".into(), json!(2)),
            (
                "searches".into(),
                json!({"plan":"other","keys":["remote-key"]}),
            ),
            ("profiles".into(), json!({"personal":{"keep":true}})),
            (
                "settings".into(),
                json!({"vision":"auto","searchFirst":"model","searchCount":0,"lan":true,"proxy":"remote-private","searcherThen":["lab/b","lab/a"],"imageGen":"unknown/image"}),
            ),
        ]);
        let prepare = |bundle: &BTreeMap<String, Value>| -> Result<()> {
            *remote.lock().unwrap() =
                config::encode_backup(bundle, PASSPHRASE, "magpie-backup".into())?;
            Ok(())
        };
        prepare(&bundle)?;
        let cfg = config::Config::parse(
            r#"{"providers":[{"id":"lab","models":["a","b"],"endpoints":{"chat":"https://example.org"}}],"classify_timeout":17,"redact_requests":true,"search_api_plan":"tavily"}"#,
        )?;
        config::write_settings(root, &cfg)?;
        let sync = |revision: Option<&str>| {
            Section::Settings.synchronize(root, options(&url, revision), None)
        };
        assert!(sync(None).is_err());
        bundle
            .get_mut("settings")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove("imageGen");
        prepare(&bundle)?;
        let preview = sync(None)?;
        assert!(!preview.to_string().contains("remote-private"));
        assert_eq!(
            preview["download"],
            json!(["groupPatience", "searcherThen"])
        );
        assert_eq!(preview["upload"], json!(["classifyTimeout"]));
        let error = sync(preview["revision"].as_str()).unwrap_err();
        assert!(
            error.to_string().contains("local settings changed"),
            "{error}"
        );
        let local = config::load(root)?;
        assert!(local.searcher_then.is_empty());
        assert_eq!(local.default_group_patience, -1);
        assert_eq!(local.default_group_first_content, 13);
        assert!(!fs::read_dir(root)?.flatten().any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("settings-sync-")
        }));
        let preview = sync(None)?;
        sync(preview["revision"].as_str())?;
        let local = config::load(root)?;
        assert_eq!(local.default_group_patience, 0);
        assert_eq!(local.searcher_then, ["lab/b", "lab/a"]);
        assert_eq!(local.search_api_plan, "tavily");
        assert!(local.redact_requests && !local.share_lan);
        let (format, merged) = config::decode_backup(&remote.lock().unwrap(), PASSPHRASE)?;
        assert_eq!(format, "magpie-backup");
        for key in ["searches", "profiles"] {
            assert_eq!(merged[key], bundle[key]);
        }
        let settings = &merged["settings"];
        assert_eq!(settings["groupFirstToken"], json!(13));
        assert_eq!(settings["classifyTimeout"], json!(17));
        assert!(settings.get("searchApiPlan").is_none());
        for field in [
            "lan",
            "proxy",
            "searchFirst",
            "searchCount",
            "vision",
            "searcherThen",
        ] {
            assert_eq!(settings.get(field), bundle["settings"].get(field));
        }
        assert_eq!(writes.load(Ordering::SeqCst), 2);
        Ok(())
    };
    tokio::task::spawn_blocking(exercise).await??;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn a_timestamp_edit_during_upload_prevents_the_entire_local_delete_batch() -> Result<()> {
    use std::time::SystemTime;
    use tzcraft::{Days, Ticks};
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    let remote = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new().fallback(any({
        let remote = remote.clone();
        move |Incoming { body, .. }| {
            let root = root.clone();
            let remote = remote.clone();
            async move {
                let mut bytes = remote.lock().unwrap();
                if body.is_empty() {
                    if bytes.is_empty() {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    return ([("etag", r#""current""#)], bytes.clone()).into_response();
                }
                // A concurrent local editor changes the implicit timestamp but
                // leaves the content digest intact while the PUT is in flight.
                let _guard = memory::lock_store(&root).unwrap();
                File::options()
                    .write(true)
                    .open(root.join("memory/b.md"))
                    .unwrap()
                    .set_modified(SystemTime::now())
                    .unwrap();
                *bytes = body.to_vec();
                StatusCode::OK.into_response()
            }
        }
    }));
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/backup/", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, app));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let root = dir.path();
        let memory = Section::Memory;
        let preview = memory.synchronize(root, options(&url, None), None)?;
        let result =
            memory.synchronize(root, options(&url, preview["revision"].as_str()), Some(3))?;
        let due = result["schedule"]["next"].as_i64().unwrap();
        let deleted = Ticks::now()?.checked_sub_days(Days::new(1))?.to_string();
        let bundle = std::collections::BTreeMap::from([
            ("version".into(), json!(2)),
            (
                "memory".into(),
                json!({"removed":{"a":deleted,"b":deleted}}),
            ),
        ]);
        *remote.lock().unwrap() =
            config::encode_backup(&bundle, PASSPHRASE, "crabforge-backup".into())?;
        for id in ["a", "b"] {
            let path = root.join(format!("memory/{id}.md"));
            fs::write(&path, "before edit")?;
            File::options()
                .write(true)
                .open(path)?
                .set_modified(SystemTime::now() - Duration::from_secs(2 * 86400))?;
        }
        fs::write(root.join("memory/new.md"), "upload")?;
        let view = memory
            .run(root, due, false, None, &CancellationToken::new())?
            .unwrap();
        assert_eq!(view["failed"], json!(true));
        assert_eq!(view["succeeded"], result["schedule"]["succeeded"]);
        for id in ["a", "b"] {
            assert_eq!(
                fs::read_to_string(root.join(format!("memory/{id}.md")))?,
                "before edit"
            );
        }
        let next = memory.synchronize(root, options(&url, None), None)?;
        assert_eq!(next["removed"], json!(1));
        assert_eq!(next["uploaded"], json!(1));
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn scheduled_merge_preserves_sections_retries_only_conflicts_and_honors_manual_mode()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let requests = Arc::new(AtomicUsize::new(0));
    let writes = Arc::new(AtomicUsize::new(0));
    let file = Arc::new(Mutex::new(Vec::<u8>::new()));
    let router = Router::new().fallback(any({
        let requests = requests.clone();
        let writes = writes.clone();
        let file = file.clone();
        move |Incoming { body, headers, .. }| {
            requests.fetch_add(1, Ordering::SeqCst);
            let writes = writes.clone();
            let file = file.clone();
            async move {
                assert!(
                    headers
                        .get("authorization")
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .starts_with("Basic ")
                );
                let mut bytes = file.lock().unwrap();
                if body.is_empty() {
                    if bytes.is_empty() {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    return ([("etag", r#""remote""#)], bytes.clone()).into_response();
                }
                if bytes.is_empty() {
                    assert_eq!(headers.get("if-none-match").unwrap().to_str().unwrap(), "*");
                } else {
                    assert_eq!(
                        headers.get("if-match").unwrap().to_str().unwrap(),
                        r#""remote""#
                    );
                }
                if writes.fetch_add(1, Ordering::SeqCst) == 1 {
                    return StatusCode::PRECONDITION_FAILED.into_response();
                }
                *bytes = body.to_vec();
                StatusCode::CREATED.into_response()
            }
        }
    }));
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/backup/", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, router));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let root = dir.path();
        let memory = Section::Memory;
        let cancel = CancellationToken::new();
        fs::create_dir(root.join("memory"))?;
        fs::write(root.join("memory/a.md"), "first note\n")?;
        assert!(
            memory
                .synchronize(root, options(&url, None), Some(3))
                .is_err()
        );
        let preview = memory.synchronize(root, options(&url, None), None)?;
        let revision = preview["revision"].as_str();
        assert!(
            memory
                .synchronize(root, options(&url, revision), Some(4))
                .is_err()
        );
        assert!(
            memory
                .synchronize(root, options(&url, Some("stale")), Some(3))
                .is_err()
        );
        assert!(!root.join(memory.file()).exists());
        let result = memory.synchronize(root, options(&url, revision), Some(3))?;
        let status = memory.manage(root, "status", None)?;
        assert_eq!(status, result["schedule"]);
        let sealed = memory.bytes(root)?.unwrap();
        for private in ["sync-user", PASSWORD, PASSPHRASE] {
            assert!(!status.to_string().contains(private));
            assert!(memchr::memmem::find(&sealed, private.as_bytes()).is_none());
        }
        let before = requests.load(Ordering::SeqCst);
        let due = status["next"].as_i64().unwrap();
        assert!(memory.run(root, due - 1, false, None, &cancel)?.is_none());
        assert_eq!(before, requests.load(Ordering::SeqCst));
        fs::write(root.join("memory/b.md"), "second note\n")?;
        let status = memory.run(root, due, false, None, &cancel)?.unwrap();
        assert_eq!(status["failed"], json!(false));
        assert_eq!(status["revision"], result["schedule"]["revision"]);
        assert_eq!(writes.load(Ordering::SeqCst), 3);
        let (_, bundle) = config::decode_backup(&file.lock().unwrap(), PASSPHRASE)?;
        assert_eq!(bundle["memory"]["memories"].as_array().unwrap().len(), 2);
        let replacement = memory.synchronize(root, options(&url, None), None)?;
        let paused = memory.manage(root, "manual", status["revision"].as_str())?;
        assert!(paused["next"].is_null());
        assert!(
            memory
                .synchronize(
                    root,
                    options(&url, replacement["revision"].as_str()),
                    Some(3)
                )
                .is_err()
        );
        assert_eq!(memory.manage(root, "status", None)?, paused);
        assert!(
            memory
                .manage(root, "off", status["revision"].as_str())
                .is_err()
        );
        assert!(
            memory
                .run(root, due + 9999, false, None, &cancel)?
                .is_none()
        );
        let groups = Section::Groups;
        let preview = groups.synchronize(root, options(&url, None), None)?;
        groups.synchronize(root, options(&url, preview["revision"].as_str()), Some(15))?;
        let status = groups.manage(root, "now", None)?;
        assert_eq!(status["report"]["applied"], json!(true));
        assert_eq!(writes.load(Ordering::SeqCst), 3);
        assert_eq!(groups.manage(root, "status", None)?["minutes"], json!(15));
        assert_eq!(memory.manage(root, "status", None)?["minutes"], json!(0));
        for minutes in [3, 15, 30, 60] {
            let view = memory.manage(root, &minutes.to_string(), None)?;
            assert_eq!(
                view["next"].as_i64().unwrap() - view["attempted"].as_i64().unwrap(),
                minutes * 60
            );
        }
        memory.manage(root, "off", None)?;
        assert!(!root.join(memory.file()).exists());
        assert!(root.join(groups.file()).is_file());
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn sync_backoff_survives_restarts_and_pause_revokes_an_inflight_read() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    let requests = Arc::new(AtomicUsize::new(0));
    let router = Router::new().fallback(any({
        let requests = requests.clone();
        move |req: Incoming| {
            let step = requests.fetch_add(1, Ordering::SeqCst);
            let root = root.clone();
            async move {
                assert!(req.body.is_empty());
                match step {
                    0 | 1 => StatusCode::NOT_FOUND.into_response(),
                    2 | 3 => (StatusCode::SERVICE_UNAVAILABLE, "temporary").into_response(),
                    4 => (
                        StatusCode::TOO_MANY_REQUESTS,
                        [("retry-after", "9999999")],
                        "limit",
                    )
                        .into_response(),
                    5 => {
                        assert!(run_lock(&root).is_err());
                        let _lock = memory::lock_store(&root).unwrap();
                        Section::Memory.manage(&root, "manual", None).unwrap();
                        StatusCode::NOT_FOUND.into_response()
                    }
                    _ => panic!("unexpected sync request"),
                }
            }
        }
    }));
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/backup/", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, router));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let root = dir.path();
        let section = Section::Memory;
        let cancel = CancellationToken::new();
        let preview = section.synchronize(root, options(&url, None), None)?;
        let result =
            section.synchronize(root, options(&url, preview["revision"].as_str()), Some(3))?;
        let mut at = result["schedule"]["next"].as_i64().unwrap();
        for delay in [360, 720, MAX_WAIT] {
            let view = section.run(root, at, false, None, &cancel)?.unwrap();
            assert_eq!(view["failed"], json!(true));
            let due = view["limited_until"].as_i64().unwrap();
            assert_eq!(due - view["attempted"].as_i64().unwrap(), delay);
            assert!(section.run(root, due - 1, false, None, &cancel)?.is_none());
            assert!(section.run(root, due - 1, true, None, &cancel).is_err());
            at = due;
        }
        fs::write(root.join("memory/not-for-upload.md"), "local edit")?;
        assert!(section.run(root, at, false, None, &cancel).is_err());
        assert_eq!(section.manage(root, "status", None)?["minutes"], json!(0));
        assert_eq!(requests.load(Ordering::SeqCst), 6);
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}
