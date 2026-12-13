use super::*;

type Sections = BTreeMap<String, Value>;

#[tokio::test]
async fn magpie_agent_files_keep_credentials_local_and_recheck_every_profile() -> Result<()> {
    use crate::{agents::NativeAgent, client_setup::preferences};
    let dir = tempfile::tempdir()?;
    let home = dir.path().canonicalize()?;
    let claude = home.join("claude.json");
    let codex = home.join("config.toml");
    let pi = home.join("pi.json");
    let changed = pi.clone();
    let remote = Backup::start(move || {
        fs::write(&changed, r#"{"theme":"blue","packages":["npm:local"]}"#).unwrap();
    })
    .await?;
    tokio::task::spawn_blocking(move || -> Result<()> {
        let root = dir.path();
        let targets = || Ok(vec![
            (NativeAgent::Claude, claude.clone()),
            (NativeAgent::Codex, codex.clone()),
            (NativeAgent::Pi, pi.clone()),
        ]);
        let mut files = json!([
            {"agent":"claude","keys":[
                {"path":["theme"],"value":"dark"},
                {"path":["permissions","allow"],"value":["Bash(ls:*)"],"merge":true},
                {"path":["permissions","ask"],"value":["Bash(curl --token private)"]},
                {"path":["notesDir"],"value":"\0home\0/projects/notes"},
                {"path":["env","KEEP"],"value":"remote-only"},
                {"path":["hooks"],"value":["keep-remote"]}
            ]},
            {"agent":"codex","keys":[
                {"path":["approval_policy"],"value":"on-request"},
                {"path":["tui","theme"],"value":"light"},
                {"path":["sandbox_workspace_write","writable_roots"],"value":["\0home\0/../escape"]}
            ]},
            {"agent":"other","keys":[{"path":["theme"],"value":"keep"}]}
        ]);
        let replace = |files: &Value| remote.replace(&Sections::from([
            ("version".into(),json!(2)),( "agentFiles".into(),files.clone()),("agents".into(),json!({"codex.model":"keep-model"})),
        ]));
        replace(&files)?;
        let source = concat!("\u{feff}{\r\n // original\r\n", r#" "env":{"KEEP":"private-fixture"}, "model":"my-model", "permissions":{"allow":["Bash(git:*)"]}, "spinnerTipsEnabled":false}"#);
        fs::write(&claude,source)?;
        let toml = "# original\r\nmodel = \"local-model\"\r\n[profiles.home]\r\napi_key = \"private-key\"\r\n";
        fs::write(&codex,toml)?;
        fs::write(&pi, "{}")?;
        let sync = |preview: Option<&Value>, automatic: bool| {
            let mut tx = Transfer::new(&options(&remote.url,preview.and_then(|p| p["revision"].as_str())))?;
            if automatic { tx.active = Some(&|| true); }
            preferences::merge(root,&tx,&home,targets)
        };
        let first = sync(None,false)?;
        assert_eq!(first["upload"],json!(["claude.spinnerTipsEnabled","claude.permissions.allow"]));
        assert_eq!(first["skipped"],json!(["claude.permissions.ask","codex.sandbox_workspace_write.writable_roots"]));
        for value in ["private", "remote-only", "my-model", "local-model", "keep-remote", "escape"] {
            assert!(!first.to_string().contains(value));
        }
        assert!(sync(Some(&first),false).unwrap_err().to_string().contains("changed during sync"));
        assert_eq!(fs::read_to_string(&claude)?,source);
        assert_eq!(fs::read_to_string(&codex)?,toml);
        assert!(!root.join("client-settings").exists());
        let second = sync(None,false)?;
        assert_eq!(second["upload"],json!(["pi.theme"]));
        sync(Some(&second),false)?;
        let current = fs::read_to_string(&claude)?;
        assert!(current.starts_with("\u{feff}{\r\n // original\r\n"));
        let doc = crate::project_mcp::jsonc::unique_document(&current)?;
        assert_eq!(doc["env"]["KEEP"],json!("private-fixture"));
        assert_eq!(doc["model"],json!("my-model"));
        assert_eq!(doc["theme"],json!("dark"));
        assert_eq!(doc["notesDir"].as_str(),home.join("projects/notes").to_str());
        assert_eq!(doc["permissions"]["allow"],json!(["Bash(git:*)","Bash(ls:*)"]));
        assert!(doc["permissions"].get("ask").is_none());
        let cfg = fs::read_to_string(&codex)?;
        assert!(cfg.contains("# original\r\n") && cfg.contains("private-key"));
        let parsed = crate::toml_config::parse(&cfg)?;
        assert_eq!(parsed["tui"]["theme"],json!("light"));
        assert_eq!(parsed["approval_policy"],json!("on-request"));
        assert!(!parsed.contains_key("sandbox_workspace_write"));
        let envelope = remote.read()?;
        assert_eq!(envelope["agents"]["codex.model"],json!("keep-model"));
        assert_eq!(envelope["agentFiles"][2],files[2]);
        files = envelope["agentFiles"].clone();
        for value in ["private-fixture", "my-model", "local-model", "private-key", "npm:local"] {
            assert!(!files.to_string().contains(value));
        }
        let repeat = sync(None,false)?;
        assert_eq!(repeat["upload"],json!([]));
        assert_eq!(repeat["download"],json!([]));
        let rows = files.as_array_mut().unwrap();
        let entries = rows[0].get_mut("keys").unwrap().as_array_mut().unwrap();
        *entries[0].get_mut("value").unwrap()=json!("light");
        *entries[1].get_mut("value").unwrap()=json!(["Bash(new:*)"]);
        entries.push(json!({"path":["showTurnDuration"],"value":true}));
        replace(&files)?;
        let scheduled = sync(None,true)?;
        assert_eq!(scheduled["download"],json!(["claude.theme"]));
        let updated = fs::read_to_string(&claude)?;
        assert!(updated.contains("light") && !updated.contains("new:*") && !updated.contains("showTurnDuration"));
        fs::write(&claude,updated.replace("light","auto"))?;
        let rows = files.as_array_mut().unwrap();
        let entries = rows[0].get_mut("keys").unwrap().as_array_mut().unwrap();
        *entries[0].get_mut("value").unwrap()=json!("dark");
        replace(&files)?;
        assert!(sync(None,false).unwrap_err().to_string().contains("conflicting client setting"));
        assert_eq!(remote.writes.load(Ordering::SeqCst),2);
        Ok(())
    }).await?
}

#[tokio::test]
async fn magpie_plugins_exchange_snapshots_and_protect_project_assignments() -> Result<()> {
    use crate::plugin_bundles::{self, Edit};
    use base64::{Engine, engine::general_purpose::STANDARD};
    let dir = tempfile::tempdir()?;
    let ledger = dir
        .path()
        .join("plugin-bundles/pi-projects")
        .join(format!("{}.json", "a".repeat(64)));
    let during = ledger.clone();
    let remote = Backup::start(move || {
        fs::create_dir_all(during.parent().unwrap()).unwrap();
        fs::write(
            &during,
            r#"{"entries":{"orphan":"pinned"},"pending":{"after":"changed","entries":{"local":"pinned"}}}"#,
        )
        .unwrap();
    })
    .await?;
    let second = Backup::start(|| {}).await?;
    let exercise = move || -> Result<()> {
        let root = dir.path();
        let list_plugins = || -> Result<Value> {
            nextjson::from_str(&plugin_bundles::edit(root, Edit::Read)?).map_err(anyhow::Error::msg)
        };
        for name in ["local", "sensitive", "unsupported-"] {
            let path = root.join("private-sources").join(name);
            fs::create_dir_all(path.join(".claude-plugin"))?;
            fs::write(
                path.join(".claude-plugin/plugin.json"),
                json!({"name":name}).to_string(),
            )?;
            fs::write(path.join("data"), [255, 0, 7])?;
            if name == "sensitive" {
                fs::write(path.join(".env.local"), "private fixture")?;
            }
            let source = path.to_str().unwrap();
            let preview: Value =
                nextjson::from_str(&plugin_bundles::edit(root, Edit::Preview { source })?).unwrap();
            plugin_bundles::edit(
                root,
                Edit::Save {
                    source,
                    content: preview["content"].as_str().unwrap(),
                    revision: None,
                },
            )?;
        }
        fs::remove_dir_all(root.join("private-sources"))?;
        let plugin = |name: &str, version: &str| {
            json!({"name":name, "agents":[], "off":true,
            "files":{".claude-plugin/plugin.json":STANDARD.encode(json!({"name":name,"version":version}).to_string()),
                "tools/run.sh":"ZWNobwo="},"exec":["tools/run.sh"]})
        };
        let shared = plugin("shared", "1.0");
        let orphan = plugin("Orphan", "1.0");
        let partial = json!({"name":"partial", "taken":["skill review"],"files":shared["files"]});
        let linked = json!({"name":"fetch", "source":"https://example.invalid/repo", "files":null});
        let invalid = json!({"name":"unsafe", "files":{".claude-plugin/plugin.json":STANDARD.encode(r#"{"name":"unsafe"}"#),"../outside":"YQ=="}});
        let duplicate = json!({"name":"duplicate", "files":{".claude-plugin/plugin.json":STANDARD.encode(r#"{"name":"other","name":"duplicate"}"#)}});
        let original = Sections::from([
            ("version".into(), json!(2)),
            (
                "library".into(),
                json!({
                    "plugins":[shared,partial,linked,invalid,duplicate,orphan],"skills":[{"name":"keep","files":{"a":"YQ=="}}]
                }),
            ),
        ]);
        remote.replace(&original)?;
        let section = Section::parse("plugins")?;
        let preview = || section.synchronize(root, options(&remote.url, None), None);
        let apply = |p: &Value| {
            section.synchronize(root, options(&remote.url, p["revision"].as_str()), Some(0))
        };
        let index = root.join("plugin-bundles/index.json");
        let before = fs::read(&index)?;
        let plan = preview()?;
        assert_eq!(plan["upload"], json!(["local"]));
        assert_eq!(plan["download"], json!(["Orphan", "shared"]));
        assert_eq!(
            plan["skipped"],
            json!([
                "duplicate",
                "fetch",
                "partial",
                "sensitive",
                "unsafe",
                "unsupported-"
            ])
        );
        assert!(!plan.to_string().contains("tools/run.sh"));
        assert!(!plan.to_string().contains("private-sources"));
        assert_eq!(fs::read(&index)?, before);
        assert!(
            apply(&plan)
                .unwrap_err()
                .to_string()
                .contains("assignments changed")
        );
        assert_eq!(fs::read(&index)?, before);
        assert_eq!(
            section.manage(root, "status", None)?["configured"],
            json!(false)
        );
        let mut merged = remote.read()?;
        assert_eq!(merged["library"]["skills"], original["library"]["skills"]);
        let (upload, retained) = merged["library"]["plugins"]
            .as_array()
            .unwrap()
            .split_last()
            .unwrap();
        assert_eq!(retained, original["library"]["plugins"].as_array().unwrap());
        assert_eq!(upload["agents"], json!([]));
        assert_eq!(upload["off"], json!(true));
        assert!(upload.get("source").is_none());
        assert_eq!(upload["files"]["data"], json!("/wAH"));
        let retry = preview()?;
        assert_eq!(retry["download"], json!(["shared"]));
        assert!(
            retry["skipped"]
                .as_array()
                .unwrap()
                .contains(&json!("Orphan"))
        );
        assert_eq!(apply(&retry)?["upload"], json!([]));
        let list = list_plugins()?;
        let row = &list[2];
        assert_eq!(row["bundle"]["source"], json!(""));
        assert_eq!(
            fs::read(Path::new(row["folder"].as_str().unwrap()).join("tools/run.sh"))?,
            b"echo\n"
        );
        assert!(!root.join("outside").exists());
        assert!(!root.join("plugin-bundles/claude-projects").exists());
        let archive = root.join("shared.tar");
        plugin_bundles::edit(
            root,
            Edit::Export {
                name: "shared",
                revision: row["revision"].as_str().unwrap(),
                output: &archive,
            },
        )?;
        let mut tar = tar::Archive::new(File::open(archive)?);
        let script = tar.entries()?.find_map(|entry| {
            let entry = entry.ok()?;
            entry
                .path()
                .ok()?
                .ends_with("tools/run.sh")
                .then_some(entry.header().mode().ok()?)
        });
        assert_eq!(script, Some(0o755));
        second.replace(&Sections::from([
            ("version".into(), json!(2)),
            ("library".into(), json!({"plugins":[]})),
        ]))?;
        let other = section.synchronize(root, options(&second.url, None), None)?;
        section.synchronize(root, options(&second.url, other["revision"].as_str()), None)?;
        assert_eq!(
            second.read()?["library"]["plugins"][1]["exec"],
            json!(["tools/run.sh"])
        );
        let rows = merged
            .get_mut("library")
            .unwrap()
            .get_mut("plugins")
            .unwrap()
            .as_array_mut()
            .unwrap();
        rows[0] = plugin("shared", "2.0");
        *rows.last_mut().unwrap() = plugin("local", "2.0");
        remote.replace(&merged)?;
        let rerun = section.manage(root, "now", None)?;
        assert_eq!(rerun["report"]["download"], json!(["shared"]));
        assert_eq!(list_plugins()?[0], list[0]);
        assert_eq!(list_plugins()?[2]["bundle"]["version"], json!("2.0"));
        fs::remove_file(&ledger)?;
        let fresh = preview()?;
        assert_eq!(fresh["download"], json!(["Orphan", "local"]));
        apply(&fresh)?;
        assert_eq!(
            list_plugins()?[0]["bundle"]["source"],
            list[0]["bundle"]["source"]
        );
        merged
            .get_mut("library")
            .unwrap()
            .get_mut("plugins")
            .unwrap()
            .as_array_mut()
            .unwrap()
            .push(plugin("SHARED", "3.0"));
        remote.replace(&merged)?;
        assert!(
            preview()
                .unwrap_err()
                .to_string()
                .contains("ambiguous plugin name")
        );
        assert_eq!(remote.writes.load(Ordering::SeqCst), 1);
        Ok(())
    };
    tokio::task::spawn_blocking(exercise).await?
}

#[tokio::test]
async fn magpie_instruction_sets_keep_private_text_assignments_and_publication_local() -> Result<()>
{
    let remote = Backup::start(|| {}).await?;
    let exercise = move || -> Result<()> {
        use crate::project_instructions::sets::{self, Edit, Set};
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let read = || -> Result<Value> {
            nextjson::from_str(&sets::library(root, None)?).map_err(anyhow::Error::msg)
        };
        let edit = |change| -> Result<()> {
            let view = read()?;
            sets::library(root, Some((change, view["revision"].as_str().unwrap())))?;
            Ok(())
        };
        let save = |id: &str, text: &str| {
            edit(Edit::Save(Set {
                id: id.into(),
                name: id.into(),
                text: text.into(),
                file: None,
                on: true,
                agents: vec!["agy".into()],
            }))
        };
        save("workspace", "Document all changes.")?;
        save("private", "password=secret-fixture")?;
        edit(Edit::Extra {
            agent: "agy".into(),
            text: "local addition".into(),
        })?;
        let native = root.join("GEMINI.md");
        fs::write(&native, "handwritten")?;
        let foreign = json!({"id":"linked","name":"External","file":native.to_str()});
        let assigned = json!({"id":"z","name":"First","on":true,"agents":["claude"],"picked":true});
        let initial = json!({"instructions":{"agents":["claude"],"each":true,"noMemory":true,"sets":[assigned,foreign,{"id":"a","name":"Second"}]},
             "texts":{"z":"Remote first","a":"Remote second","linked":"Do not follow"},"extra":{"claude":"remote addition"},"env":[]});
        let bundle =
            |library| BTreeMap::from([("version".into(), json!(2)), ("library".into(), library)]);
        remote.replace(&bundle(initial.clone()))?;
        let section = Section::parse("instructions")?;
        let preview = || section.synchronize(root, options(&remote.url, None), None);
        let apply = |plan: &Value| {
            section.synchronize(
                root,
                options(&remote.url, plan["revision"].as_str()),
                Some(0),
            )
        };
        let old = preview()?;
        assert_eq!(old["upload"], json!(["workspace"]));
        assert_eq!(old["download"], json!(["a", "z"]));
        assert_eq!(old["skipped"], json!(["linked", "private"]));
        assert!(!old.to_string().contains("Remote first"));
        assert_eq!(read()?["sets"].as_array().unwrap().len(), 2);
        save("workspace", "Review changes.")?;
        assert!(apply(&old).is_err());
        apply(&preview()?)?;
        let view = read()?;
        assert_eq!(view["sets"][2]["id"], json!("z"));
        assert_eq!(view["sets"][2]["agents"], json!([]));
        assert_eq!(view["sets"][2]["on"], json!(false));
        assert_eq!(view["sets"][3]["id"], json!("a"));
        assert_eq!(view["extra"], json!({"agy":"local addition"}));
        let mut library = remote.read()?.remove("library").unwrap();
        assert_eq!(library["instructions"]["sets"][0], assigned);
        assert_eq!(library["instructions"]["sets"][1], foreign);
        assert_eq!(
            library["instructions"]["sets"][3],
            json!({"id":"workspace","name":"workspace","on":false})
        );
        assert_eq!(library["extra"], initial["extra"]);
        assert!(!library.to_string().contains("secret-fixture"));
        assert!(!library.to_string().contains("local addition"));
        assert_eq!(library["texts"]["workspace"], json!("Review changes."));
        save("z", "Local rewrite")?;
        save("pending", "New definition")?;
        let texts = library.get_mut("texts").unwrap();
        *texts.get_mut("workspace").unwrap() = json!("Remote rewrite");
        *texts.get_mut("a").unwrap() = json!("Second revised");
        remote.replace(&bundle(library))?;
        let now = section.manage(root, "now", None)?;
        assert_eq!(
            now["report"]["skipped"],
            json!(["linked", "pending", "private", "workspace", "z"])
        );
        assert_eq!(now["report"]["download"], json!(["a"]));
        assert_eq!(read()?["sets"][0]["text"], json!("Review changes."));
        assert_eq!(read()?["sets"][3]["text"], json!("Second revised"));
        assert_eq!(fs::read_to_string(&native)?, "handwritten");
        assert_eq!(remote.writes.load(Ordering::SeqCst), 1);
        Ok(())
    };
    tokio::task::spawn_blocking(exercise).await?
}

#[tokio::test]
async fn magpie_environment_shares_only_names_and_protects_local_values_and_receipts() -> Result<()>
{
    let remote = Backup::start(|| {}).await?;
    let exercise = move || -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let path = root.join("environment/library.json");
        fs::create_dir_all(path.parent().unwrap())?;
        let initial = json!({
            "variables":{
                "LOCAL":{"name":"LOCAL","value":"local-secret","agents":[]},
                "LINKED":{"name":"LINKED","value":"","agents":["codex"]},
                "EMPTY":{"name":"EMPTY","value":"","agents":[]}
            },
            "applied":[{"destination":{"agent":"claude","path":"existing"},"values":{"OLD":"old-secret"}}],
            "pending":{"after":"hash","applied":{"destination":{"agent":"pi","path":"another"},"values":{"PENDING":"pending-secret"}}}
        });
        fs::write(&path, initial.to_string())?;
        let read = || -> Result<Value> { Ok(nextjson::from_slice(&fs::read(&path)?).unwrap()) };
        let remote_row = json!({"name":"SHARED","value":"remote-secret","agents":["alma"]});
        let bundle = |rows: Value| {
            BTreeMap::from([
                ("version".into(), json!(2)),
                (
                    "library".into(),
                    json!({"env":rows,"hooks":[{"name":"keep"}]}),
                ),
            ])
        };
        remote.replace(&bundle(json!([
            remote_row.clone(), {"name":"OLD","value":""}, {"name":"PENDING","value":""},
            {"name":"UNSUPPORTED","value":"private","bundle":"plugin"}, {"name":"BAD","value":true}
        ])))?;
        let section = Section::parse("env")?;
        let preview = section.synchronize(root, options(&remote.url, None), None)?;
        assert_eq!(preview["upload"], json!(["EMPTY", "LINKED", "LOCAL"]));
        assert_eq!(preview["download"], json!(["SHARED"]));
        assert_eq!(
            preview["skipped"],
            json!(["BAD", "OLD", "PENDING", "UNSUPPORTED"])
        );
        assert!(!preview.to_string().contains("secret"));
        assert_eq!(read()?, initial);
        section.synchronize(
            root,
            options(&remote.url, preview["revision"].as_str()),
            Some(0),
        )?;
        let local = read()?;
        assert!(!local.to_string().contains("remote-secret"));
        assert_eq!(local["variables"]["SHARED"]["value"], json!(""));
        assert_eq!(local["variables"]["SHARED"]["agents"], json!([]));
        let stored = remote.read()?;
        let rows = stored["library"]["env"].as_array().unwrap();
        assert_eq!(rows[0], remote_row);
        assert_eq!(stored["library"]["hooks"][0]["name"], json!("keep"));
        assert_eq!(rows.len(), 8);
        assert!(
            rows[5..]
                .iter()
                .all(|v| v["value"] == json!("") && v["agents"] == json!([]))
        );
        for secret in ["local-secret", "old-secret", "pending-secret"] {
            assert!(!stored["library"].to_string().contains(secret));
        }
        remote.replace(&bundle(json!([{"name":"local","value":""}])))?;
        assert!(section.manage(root, "now", None).is_err());
        assert_eq!(read()?, local);
        remote.replace(&bundle(json!([])))?;
        let result = section.manage(root, "now", None)?;
        assert_eq!(result["report"]["download"], json!(["EMPTY", "SHARED"]));
        assert_eq!(result["report"]["skipped"], json!(["LINKED", "LOCAL"]));
        let updated = read()?;
        for key in ["pending", "applied"] {
            assert_eq!(updated[key], initial[key]);
        }
        for key in ["LINKED", "LOCAL"] {
            assert_eq!(updated["variables"][key], initial["variables"][key]);
        }
        assert_eq!(remote.writes.load(Ordering::SeqCst), 1);
        Ok(())
    };
    tokio::task::spawn_blocking(exercise).await?
}

#[tokio::test]
async fn magpie_hooks_keep_project_and_client_commands_local_until_assigned() -> Result<()> {
    let remote = Backup::start(|| {}).await?;
    let exercise = move || -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let path = root.join("hooks/library.json");
        fs::create_dir_all(path.parent().unwrap())?;
        let native = root.join("hooks.json");
        fs::write(&native, "untouched")?;
        let initial = json!({"hooks":{
            "local":{"name":"local","event":"session-start","matcher":"startup|resume","command":"echo local","agents":["claude"]},
            "project":{"name":"project","event":"after-tool","matcher":"edit","command":"echo project"},
            "private":{"name":"private","event":"prompt","command":"tool --token local-fixture"}
        },"projects":{"example":{"path":"local-project","next_publication":1,"hooks":{"project":{"publication":"0","agents":["codex"]}}}},
        "publications":[{"target":{"agent":"codex","path":native.to_str().unwrap()},"entries":{"0":{"name":"recorded","event":"Stop","value":{}}}}],
        "pending":{"after":"hash","publication":{"target":{"agent":"codex","path":native.to_str().unwrap()},"entries":{"pending":{"event":"Stop","value":{}}}}}});
        fs::write(&path, initial.to_string())?;
        let assigned = json!({"name":"format","event":"before-tool","matcher":"edit","command":"echo remote","description":"检查格式","timeout":23,"agents":["agy","claude@wsl:dev"]});
        let rows = json!([assigned.clone(),
            {"name":"agents","event":"prompt","command":"echo invalid","agents":[false]},
            {"name":"plugin","event":"prompt","command":"echo plugin","bundle":"keep"},
            {"name":"widen","event":"turn-end","command":"echo invalid","matcher":"edit"},
            {"name":"invalid-agy","event":"agy:SessionStart","matcher":"resume","command":"echo invalid"},
            {"name":"environment","event":"session-start","command":"$env:ACCESS_TOKEN = 'fixture'"},
            {"name":"timeout","event":"prompt","command":"echo invalid","timeout":0.5},
            {"name":"token","event":"prompt","command":"tool https://example.org/?access_token=fixture"},
            {"name":"recorded","event":"prompt","command":"echo unchanged"},
            {"name":"pending","event":"prompt","command":"echo unchanged"},
            {"name":"unsupported","event":"turn-end","command":"echo unchanged","type":"http"},
            {"name":"native","event":"codex:PermissionRequest","command":"echo permission"}
        ]);
        remote.replace(&BTreeMap::from([
            ("version".into(), json!(2)),
            ("library".into(), json!({"hooks":rows.clone(),"rules":[]})),
        ]))?;
        let section = Section::parse("hooks")?;
        let read = || -> Result<Value> { Ok(nextjson::from_slice(&fs::read(&path)?).unwrap()) };
        let preview = section.synchronize(root, options(&remote.url, None), None)?;
        assert_eq!(preview["upload"], json!(["local", "project"]));
        assert_eq!(preview["download"], json!(["format", "native"]));
        assert_eq!(
            preview["skipped"],
            json!([
                "agents",
                "environment",
                "invalid-agy",
                "pending",
                "plugin",
                "private",
                "recorded",
                "timeout",
                "token",
                "unsupported",
                "widen"
            ])
        );
        for text in ["echo", "fixture", "local-project", "检查格式"] {
            assert!(!preview.to_string().contains(text));
        }
        assert_eq!(read()?, initial);
        section.synchronize(
            root,
            options(&remote.url, preview["revision"].as_str()),
            Some(0),
        )?;
        let mut local = read()?;
        let format = &local["hooks"]["format"];
        assert_eq!(format["agents"], json!([]));
        for key in ["matcher", "command", "description", "event", "timeout"] {
            assert_eq!(format[key], assigned[key]);
        }
        let mut backup = remote.read()?;
        let library = backup.get_mut("library").unwrap();
        assert_eq!(library["rules"], json!([]));
        let hooks = library.get_mut("hooks").unwrap().as_array_mut().unwrap();
        let kept = rows.as_array().unwrap();
        assert_eq!(&hooks[..kept.len()], kept);
        assert_eq!(hooks[kept.len()]["matcher"], json!("startup|resume"));
        assert!(
            hooks[kept.len()..]
                .iter()
                .all(|row| row["agents"] == json!([]))
        );
        assert!(
            !hooks
                .iter()
                .any(|row| row.to_string().contains("local-fixture"))
        );
        // Drop both an assigned hook and a project-only hook remotely. Edit
        // the remote assigned definition locally and an independent one remotely.
        hooks.truncate(kept.len());
        *hooks.last_mut().unwrap().get_mut("command").unwrap() = json!("echo updated");
        remote.replace(&backup)?;
        *local
            .get_mut("hooks")
            .unwrap()
            .get_mut("format")
            .unwrap()
            .get_mut("command")
            .unwrap() = json!("echo edited");
        fs::write(&path, local.to_string())?;
        let result = section.manage(root, "now", None)?;
        assert_eq!(result["report"]["download"], json!(["native"]));
        assert_eq!(result["report"]["upload"], json!([]));
        let updated = read()?;
        for key in ["publications", "pending", "projects"] {
            assert_eq!(updated[key], local[key]);
        }
        for name in ["local", "project", "format", "private"] {
            assert_eq!(updated["hooks"][name], local["hooks"][name]);
        }
        assert_eq!(updated["hooks"]["native"]["command"], json!("echo updated"));
        remote.replace(&BTreeMap::from([
            ("version".into(), json!(2)),
            ("library".into(), json!({"hooks":[], "without":["hooks"]})),
        ]))?;
        let error = section.manage(root, "now", None).unwrap_err();
        assert_eq!(
            error.root_cause().to_string(),
            "remote backup excludes hooks"
        );
        assert_eq!(read()?, updated);
        assert_eq!(fs::read_to_string(&native)?, "untouched");
        assert_eq!(remote.writes.load(Ordering::SeqCst), 1);
        Ok(())
    };
    tokio::task::spawn_blocking(exercise).await?
}

#[tokio::test]
async fn hook_assignment_during_upload_preserves_the_reviewed_local_library() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    let file = root.join("hooks/library.json");
    fs::create_dir_all(file.parent().unwrap())?;
    let original = json!({"hooks":{"review":{"name":"review","event":"prompt","command":"echo review","agents":[]}},"publications":[],"pending":null});
    fs::write(&file, original.to_string())?;
    let mut changed = original;
    *changed
        .get_mut("hooks")
        .unwrap()
        .get_mut("review")
        .unwrap()
        .get_mut("agents")
        .unwrap() = json!(["claude"]);
    let assigned = changed.to_string();
    let edited = assigned.clone();
    let remote = Backup::start(move || {
        let _guard = crate::native_settings::lock(&root).unwrap();
        fs::write(root.join("hooks/library.json"), &edited).unwrap();
    })
    .await?;
    tokio::task::spawn_blocking(move || -> Result<()> {
        let root = dir.path();
        remote.replace(&BTreeMap::from([
            ("version".into(), json!(2)),
            (
                "library".into(),
                json!({"hooks":[{"name":"incoming","event":"turn-end","command":"echo remote"}]}),
            ),
        ]))?;
        let section = Section::Hooks;
        let preview = section.synchronize(root, options(&remote.url, None), None)?;
        assert_eq!(preview["download"], json!(["incoming"]));
        let apply = || {
            section.synchronize(
                root,
                options(&remote.url, preview["revision"].as_str()),
                Some(3),
            )
        };
        let error = apply().unwrap_err();
        assert_eq!(
            error.root_cause().to_string(),
            "local hooks changed during sync"
        );
        assert_eq!(fs::read_to_string(&file)?, assigned);
        assert_eq!(
            section.manage(root, "status", None)?["configured"],
            json!(false)
        );
        assert!(apply().is_err());
        assert_eq!(remote.writes.load(Ordering::SeqCst), 1);
        Ok(())
    })
    .await?
}

#[tokio::test]
async fn skill_sync_rechecks_snapshots_before_advancing_the_baseline() -> Result<()> {
    use crate::skills::{self, Edit};
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("skills/snapshots");
    let remote = Backup::start(move || {
        let entry = fs::read_dir(&path).unwrap().next().unwrap().unwrap();
        fs::write(entry.path().join("binary"), b"edited during upload").unwrap();
    })
    .await?;
    tokio::task::spawn_blocking(move || -> Result<()> {
        let root = dir.path();
        let source = root.join("local");
        fs::create_dir(&source)?;
        fs::write(
            source.join("SKILL.md"),
            "---\nname: review\ndescription: Test\n---\nInspect files\n",
        )?;
        fs::write(source.join("binary"), [255, 0, 1])?;
        let imported: Value = nextjson::from_str(&skills::library(
            root,
            Edit::Import {
                source,
                agents: Vec::new(),
                expected: None,
            },
        )?)
        .unwrap();
        let file = Path::new(imported["skills"][0]["snapshot"].as_str().unwrap()).join("binary");
        let index = root.join("skills/library.json");
        let before = fs::read(&index)?;
        let section = Section::Skills;
        remote.replace(&BTreeMap::from([
            ("version".into(), json!(2)),
            ("library".into(), json!({"skills":[]})),
        ]))?;
        let preview = || section.synchronize(root, options(&remote.url, None), None);
        let apply = |plan: &Value| {
            section.synchronize(
                root,
                options(&remote.url, plan["revision"].as_str()),
                Some(0),
            )
        };
        let plan = preview()?;
        fs::write(&file, b"edited before upload")?;
        assert!(
            apply(&plan)
                .unwrap_err()
                .to_string()
                .contains("snapshot changed")
        );
        assert_eq!(remote.writes.load(Ordering::SeqCst), 0);
        fs::write(&file, [255, 0, 1])?;
        assert!(
            apply(&plan)
                .unwrap_err()
                .to_string()
                .contains("snapshot changed during sync")
        );
        assert_eq!(fs::read(&file)?, b"edited during upload");
        assert_eq!(fs::read(&index)?, before);
        assert_eq!(
            section.manage(root, "status", None)?["configured"],
            json!(false)
        );
        fs::write(&file, [255, 0, 1])?;
        assert!(apply(&plan).is_err());
        assert_eq!(apply(&preview()?)?["upload"], json!([]));
        assert_eq!(remote.writes.load(Ordering::SeqCst), 1);
        Ok(())
    })
    .await?
}

#[tokio::test]
async fn magpie_skill_groups_sync_in_order_without_touching_native_copies() -> Result<()> {
    use crate::skills::{self, Edit, GroupEdit};
    use base64::{Engine, engine::general_purpose::STANDARD};
    let remote = Backup::start(|| {}).await?;
    tokio::task::spawn_blocking(move || -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let path = root.join("skills/library.json");
        let load = || -> Result<Value> { Ok(nextjson::from_slice(&fs::read(&path)?).unwrap()) };
        let section = Section::Skills;
        let preview = || section.synchronize(root,options(&remote.url,None),None);
        let apply = |plan: &Value| section.synchronize(root,options(&remote.url,plan["revision"].as_str()),Some(0));
        let edit = |edit,expected| -> Result<Value> {
            let result = skills::library(root,Edit::Group{edit,expected})?;
            nextjson::from_str(&result).map_err(anyhow::Error::msg)
        };
        let rows = ["alpha","beta","gamma"].map(|id| json!({"name":id,"agents":[],"files":{
            "SKILL.md": STANDARD.encode(format!("---\nname: {id}\ndescription: Review\n---\nCheck\n"))
        }}));
        let groups = json!([{"name":"文档","skills":["gamma","alpha"]},{"name":"Checks","skills":["beta"]}]);
        let bundle = |groups: Value| BTreeMap::from([
            ("version".into(),json!(2)), ("library".into(),json!({"skills":rows,"skillGroups":groups,"other":true}))
        ]);
        remote.replace(&bundle(groups.clone()))?;
        let initial = preview()?;
        assert_eq!(initial["skillGroups"]["localChanges"].as_array().unwrap().len(),2);
        assert!(!path.exists());
        apply(&initial)?;
        assert_eq!(load()?["groups"],groups);
        assert_eq!(remote.writes.load(Ordering::SeqCst),0);
        let partial=edit(GroupEdit::Remove{name:"文档".into(),skills:vec!["alpha".into()]},None)?;
        assert_eq!(partial["groups"][0]["skills"],json!(["gamma"]));
        assert_eq!(partial["groups"][1]["skills"],json!(["beta"]));
        assert_eq!(partial["skills"].as_array().unwrap().len(),3);
        edit(GroupEdit::Add{name:"文档".into(),old:None,skills:vec!["alpha".into()]},None)?;
        let move_alpha = GroupEdit::Add {name:"Checks".into(),old:None,skills:vec!["alpha".into()]};
        let moved = edit(move_alpha,None)?;
        assert_eq!(moved["groups"][0]["skills"],json!(["gamma"]));
        assert_eq!(moved["groups"][1]["skills"],json!(["beta","alpha"]));
        let stale = moved["group_revision"].as_str().unwrap().to_owned();
        let before = preview()?;
        let rename = |name: &str| GroupEdit::Add{name:name.into(),old:Some("文档".into()),skills:vec![]};
        assert!(edit(rename("Checks"),None).is_err());
        let renamed = edit(rename("Docs"),Some(stale.clone()))?;
        assert!(edit(GroupEdit::Remove {name:"Checks".into(),skills:vec![]},Some(stale)).is_err());
        assert!(apply(&before).is_err());
        assert_eq!(section.manage(root,"now",None)?["report"]["skillGroups"]["skipped"],json!(true));
        assert_eq!(remote.writes.load(Ordering::SeqCst),0);
        let plan = preview()?;
        assert_eq!(plan["upload"],json!([]));
        assert_eq!(plan["download"],json!([]));
        apply(&plan)?;
        let stored = remote.read()?;
        assert_eq!(stored["library"]["skillGroups"],renamed["groups"]);
        assert_eq!(stored["library"]["skills"],json!(rows));
        assert_eq!(stored["library"]["other"],json!(true));
        assert_eq!(remote.writes.load(Ordering::SeqCst),1);
        let unchanged = load()?;
        for unavailable in [
            json!([{"name":"Mixed","skills":["alpha","plugin-owned"]}]),
            json!([{"name":"A","skills":["beta"]},{"name":"B","skills":["beta"]}]),
            json!([{"name":"Other","skills":["alpha"],"extra":true}]),
            Value::Null,
        ] {
            remote.replace(&bundle(unavailable))?;
            let report = section.manage(root,"now",None)?;
            assert_eq!(report["report"]["skillGroups"]["skipped"],json!(true));
            assert_eq!(load()?,unchanged);
        }
        remote.replace(&bundle(json!([])))?;
        section.manage(root,"now",None)?;
        assert!(load()?.get("groups").is_none());
        assert_eq!(load()?["skills"],unchanged["skills"]);
        assert_eq!(load()?["applied"],json!([]));
        assert_eq!(remote.writes.load(Ordering::SeqCst),1);
        Ok(())
    }).await?
}

#[tokio::test]
async fn magpie_skills_exchange_complete_folders_without_publishing_or_following_sources()
-> Result<()> {
    use crate::skills::{self, Edit};
    use base64::{Engine, engine::general_purpose::STANDARD};
    let remote = Backup::start(|| {}).await?;
    let second = Backup::start(|| {}).await?;
    let exercise = move || -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let doc = |name: &str| {
            format!("---\nname: {name}\ndescription: Shared files\n---\nReview privately.\n")
        };
        for (name, file) in [("exported", "sample.bin"), ("private", ".env.local")] {
            let source = root.join("local-sources").join(name);
            fs::create_dir_all(source.join("nested"))?;
            fs::write(source.join("SKILL.md"), doc(name))?;
            fs::write(source.join("nested").join(file), [0, 255, 11])?;
            skills::library(
                root,
                Edit::Import {
                    source,
                    agents: vec![],
                    expected: None,
                },
            )?;
        }
        let shared = json!({"name":"remote","agents":["codex"],"files":{"SKILL.md":STANDARD.encode(doc("remote")),"tools/run.sh":"ZWNobwo="},"exec":["tools/run.sh"],"note":"remote note"});
        let partial = json!({"name":"partial","left":["missing"],"files":{"SKILL.md":STANDARD.encode(doc("partial"))}});
        let unsafe_path = json!({"name":"unsafe","files":{"SKILL.md":STANDARD.encode(doc("unsafe")),"../outside":"YQ=="}});
        let linked = json!({"name":"linked","fetch":true,"source":{"url":"https://example.invalid/"},"files":{"SKILL.md":STANDARD.encode(doc("linked"))}});
        let secret = json!({"name":"token","files":{"SKILL.md":STANDARD.encode(doc("token")),"config":STANDARD.encode(b"\xffBearer private-fixture-key\x80")}});
        let config_secret = json!({"name":"config","files":{"SKILL.md":STANDARD.encode(doc("config")),"binary":STANDARD.encode(b"\0\xff{\"apiKey\": \"fixture\"}\x80")}});
        let duplicate_exec = json!({"name":"duplicate","files":{"SKILL.md":STANDARD.encode(doc("duplicate"))},"exec":["SKILL.md","SKILL.md"]});
        let bundle = BTreeMap::from([
            ("version".into(), json!(2)),
            (
                "library".into(),
                json!({"skills":[shared,partial,unsafe_path,linked,secret,config_secret,duplicate_exec],"commands":[{"name":"keep"}],
                    "skillGroups":[{"name":"Review","skills":["remote"]}]}),
            ),
        ]);
        remote.replace(&bundle)?;
        let section = Section::parse("skills")?;
        let path = root.join("skills/library.json");
        let read = || -> Result<Value> { Ok(nextjson::from_slice(&fs::read(&path)?).unwrap()) };
        let before = read()?;
        let preview = section.synchronize(root, options(&remote.url, None), None)?;
        assert_eq!(preview["upload"], json!(["exported"]));
        assert_eq!(preview["download"], json!(["remote"]));
        assert_eq!(
            preview["skipped"],
            json!([
                "config",
                "duplicate",
                "linked",
                "partial",
                "private",
                "token",
                "unsafe"
            ])
        );
        assert!(!preview.to_string().contains("Review privately"));
        assert_eq!(read()?, before);
        assert_eq!(fs::read_dir(root.join("skills/snapshots"))?.count(), 2);
        section.synchronize(
            root,
            options(&remote.url, preview["revision"].as_str()),
            Some(0),
        )?;
        let mut local = read()?;
        let row = &local["skills"]["remote"];
        assert_eq!(row["agents"], json!([]));
        assert_eq!(row["source"], json!(""));
        assert_eq!(local["applied"], json!([]));
        let folder = root
            .join("skills/snapshots")
            .join(row["content"].as_str().unwrap());
        assert_eq!(fs::read(folder.join("tools/run.sh"))?, b"echo\n");
        let mut merged = remote.read()?;
        let rows = merged["library"]["skills"].as_array().unwrap();
        let (added, preserved) = rows.split_last().unwrap();
        assert_eq!(preserved, bundle["library"]["skills"].as_array().unwrap());
        assert_eq!(added["files"]["nested/sample.bin"], json!("AP8L"));
        assert_eq!(added["agents"], json!([]));
        assert!(!added.to_string().contains("local-sources"));
        assert_eq!(merged["library"]["commands"], bundle["library"]["commands"]);
        assert_eq!(
            section.manage(root, "now", None)?["report"]["upload"],
            json!([])
        );

        // A second destination receives the executable bit even on Windows.
        let empty = BTreeMap::from([
            ("version".into(), json!(2)),
            ("library".into(), json!({"skills":[]})),
        ]);
        second.replace(&empty)?;
        let preview = section.synchronize(root, options(&second.url, None), None)?;
        section.synchronize(
            root,
            options(&second.url, preview["revision"].as_str()),
            None,
        )?;
        let copied = second.read()?;
        assert_eq!(
            copied["library"]["skillGroups"],
            bundle["library"]["skillGroups"]
        );
        assert_eq!(read()?["group_baselines"].as_object().unwrap().len(), 2);
        assert_eq!(
            copied["library"]["skills"][1]["exec"],
            json!(["tools/run.sh"])
        );
        assert_eq!(copied["library"]["skills"][1]["agents"], json!([]));
        assert!(copied["library"]["skills"][1].get("note").is_none());
        let source = local["skills"]["exported"]["source"].clone();
        let files = merged
            .get_mut("library")
            .unwrap()
            .get_mut("skills")
            .unwrap()
            .as_array_mut()
            .unwrap()
            .last_mut()
            .unwrap()
            .get_mut("files")
            .unwrap();
        *files.get_mut("nested/sample.bin").unwrap() = json!(STANDARD.encode(b"remote revision"));
        remote.replace(&merged)?;
        assert_eq!(
            section.manage(root, "now", None)?["report"]["download"],
            json!(["exported"])
        );
        local = read()?;
        let replacement = &local["skills"]["exported"];
        assert_eq!(replacement["source"], source);
        assert_eq!(
            fs::read(
                root.join("skills/snapshots")
                    .join(replacement["content"].as_str().unwrap())
                    .join("nested/sample.bin")
            )?,
            b"remote revision"
        );
        assert_eq!(
            fs::read(Path::new(source.as_str().unwrap()).join("nested/sample.bin"))?,
            [0, 255, 11]
        );
        assert_eq!(local["sync_baselines"].as_object().unwrap().len(), 2);
        let mut omitted = empty.clone();
        omitted.insert("library".into(), json!({"skills":[], "without":["skills"]}));
        remote.replace(&omitted)?;
        assert!(section.manage(root, "now", None).is_err());
        assert_eq!(read()?, local);
        assert_eq!(remote.read()?, omitted);
        *local
            .get_mut("skills")
            .unwrap()
            .get_mut("remote")
            .unwrap()
            .get_mut("agents")
            .unwrap() = json!(["agy"]);
        fs::write(&path, local.to_string())?;
        remote.replace(&empty)?;
        let report = section.manage(root, "now", None)?;
        assert_eq!(report["report"]["skipped"], json!(["private", "remote"]));
        assert_eq!(report["report"]["skillGroups"]["skipped"], json!(true));
        assert_eq!(read()?["groups"], local["groups"]);
        assert_eq!(read()?["group_baselines"], local["group_baselines"]);
        assert_eq!(report["report"]["download"], json!(["exported"]));
        assert_eq!(read()?["skills"]["remote"], local["skills"]["remote"]);
        assert!(read()?["skills"].get("exported").is_none());
        assert_eq!(remote.writes.load(Ordering::SeqCst), 1);
        Ok(())
    };
    tokio::task::spawn_blocking(exercise).await?
}

#[tokio::test]
async fn magpie_rules_keep_scope_and_protect_published_copies() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let remote = Backup::start(|| {}).await?;
    let exercise = move || -> Result<()> {
        let root = dir.path();
        let file = root.join("rules/library.json");
        fs::create_dir_all(file.parent().unwrap())?;
        let assigned = json!({"name":"scoped","body":"Use tests","paths":["src/*.rs","tests/**"],"agents":["claude@wsl:dev"]});
        let unsupported = json!({"name":"foreign","body":"Keep as is","scope":"workspace"});
        let invalid = json!({"name":"invalid","body":"Never widen","paths":[" "]});
        let bundle = BTreeMap::from([
            ("version".into(), json!(2)),
            (
                "library".into(),
                json!({"rules":[assigned.clone(),unsupported.clone(),invalid.clone(),{"name":"global","body":"Keep comments short"}],"other":true}),
            ),
        ]);
        remote.replace(&bundle)?;
        let initial = json!({"rules":{
            "writing":{"name":"writing","body":"Prefer active voice","paths":["docs/**"],"agents":["claude"]},
            "secret":{"name":"secret","body":"Bearer private-token-fixture","paths":[],"agents":[]}
        },"applied":[],"pending":null});
        fs::write(&file, initial.to_string())?;
        let read = || -> Result<Value> { Ok(nextjson::from_slice(&fs::read(&file)?).unwrap()) };
        let section = Section::Rules;
        let preview = section.synchronize(root, options(&remote.url, None), None)?;
        assert_eq!(preview["skipped"], json!(["foreign", "invalid", "secret"]));
        assert_eq!(preview["download"], json!(["global", "scoped"]));
        assert_eq!(preview["upload"], json!(["writing"]));
        assert!(preview.to_string().contains("src/*.rs"));
        assert!(!preview.to_string().contains("Use tests"));
        assert_eq!(read()?, initial);
        section.synchronize(
            root,
            options(&remote.url, preview["revision"].as_str()),
            Some(0),
        )?;
        let mut local = read()?;
        assert_eq!(local["rules"]["scoped"]["paths"], assigned["paths"]);
        assert_eq!(local["rules"]["scoped"]["agents"], json!([]));
        assert_eq!(local["rules"]["global"]["paths"], json!([]));
        assert_eq!(local["applied"], json!([]));
        let mut merged = remote.read()?;
        let library = merged.get_mut("library").unwrap();
        assert_eq!(library["other"], json!(true));
        let rows = library.get_mut("rules").unwrap().as_array_mut().unwrap();
        assert_eq!(rows[..3], [assigned, unsupported, invalid]);
        assert_eq!(rows[4]["agents"], json!([]));
        assert_eq!(rows[4]["paths"], json!(["docs/**"]));
        *rows[4].get_mut("paths").unwrap() = json!([]);
        *rows[3].get_mut("body").unwrap() = json!("Updated global rule");
        remote.replace(&merged)?;
        *local
            .get_mut("rules")
            .unwrap()
            .get_mut("scoped")
            .unwrap()
            .get_mut("body")
            .unwrap() = json!("User edit");
        fs::write(&file, local.to_string())?;
        let result = section.manage(root, "now", None)?;
        assert_eq!(
            result["report"]["skipped"],
            json!(["foreign", "invalid", "scoped", "secret", "writing"])
        );
        assert_eq!(result["report"]["download"], json!(["global"]));
        let final_store = read()?;
        assert_eq!(final_store["rules"]["writing"], local["rules"]["writing"]);
        assert_eq!(
            final_store["rules"]["global"]["body"],
            json!("Updated global rule")
        );
        assert_eq!(remote.writes.load(Ordering::SeqCst), 1);
        Ok(())
    };
    tokio::task::spawn_blocking(exercise).await?
}

struct Backup {
    bytes: Arc<Mutex<Vec<u8>>>,
    writes: Arc<AtomicUsize>,
    url: String,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Backup {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Backup {
    async fn start(on_first_write: impl Fn() + Send + Sync + 'static) -> Result<Self> {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let writes = Arc::new(AtomicUsize::new(0));
        let app = Router::new().fallback(any({
            let bytes = bytes.clone();
            let writes = writes.clone();
            let callback = Arc::new(on_first_write);
            move |Incoming { body, headers, .. }| {
                let (bytes, writes, callback) = (bytes.clone(), writes.clone(), callback.clone());
                async move {
                    let mut bytes = bytes.lock().unwrap();
                    let tag = format!("\"{}\"", writes.load(Ordering::SeqCst));
                    if body.is_empty() {
                        return ([("etag", tag)], bytes.clone()).into_response();
                    }
                    assert_eq!(headers.get("if-match").unwrap().to_str().unwrap(), tag);
                    *bytes = body.to_vec();
                    if writes.fetch_add(1, Ordering::SeqCst) == 0 {
                        callback();
                    }
                    StatusCode::OK.into_response()
                }
            }
        }));
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/shared.magpie-backup", listener.local_addr()?);
        let task = tokio::spawn(async move {
            serve(listener, app).await.unwrap();
        });
        Ok(Self {
            bytes,
            writes,
            url,
            task,
        })
    }

    fn replace(&self, bundle: &Sections) -> Result<()> {
        *self.bytes.lock().unwrap() =
            config::encode_backup(bundle, PASSPHRASE, "magpie-backup".into())?;
        Ok(())
    }

    fn read(&self) -> Result<Sections> {
        let (format, sections) = config::decode_backup(&self.bytes.lock().unwrap(), PASSPHRASE)?;
        assert_eq!(format, "magpie-backup");
        Ok(sections)
    }
}

#[tokio::test]
async fn magpie_providers_preserve_keys_and_require_review_for_new_uploads() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_owned();
    let remote = Backup::start(move || {
        let _guard = config::settings_lock(&path).unwrap();
        let mut cfg = config::load(&path).unwrap();
        cfg.providers[0].max_rpm = 27;
        config::write_settings(&path, &cfg).unwrap();
    })
    .await?;
    let exercise = move || -> Result<()> {
        let root = dir.path();
        let cfg = config::Config::parse(
            r#"{"providers":[
            {"id":"local","key_env":"LOCAL_ONLY_KEY","models":["a"],"endpoints":{"chat":"https://one.example.org/v1"},"outputs":{"a":500}},
            {"id":"lan","models":["a"],"endpoints":{"chat":"https://lab.internal/v1"}},
            {"id":"metadata","models":["a"],"contexts":{"sk-abcdefghijklmnopqr":100},"endpoints":{"chat":"https://two.example.org/v1"}},
            {"id":"old","models":["a"],"endpoints":{"chat":"https://three.example.org/v1"}}
        ]}"#,
        )?;
        config::write_settings(root, &cfg)?;
        let rows = json!([
            {"id":"external","name":"Original","chat":"https://other.example.org/v1","models":["b"],"key":"private-key","keys":[{"key":"other-private-key"}],"maxRPM":12,"note":"private-note","was":["old"]},
            {"id":"managed","models":["x"],"chat":"https://managed.example.org/v1","syncLocal":true},
            {"id":"future","models":["x"],"responses":"https://other.example.org/v1","specialProtocol":true},
            {"id":"encoded","models":["x"],"chat":"https://other.example.org/%73k-abcdefghijklmnopqr"},
            {"id":"private","models":["x"],"chat":"https://192.168.1.1/v1"},
            {"id":"model","models":["sk-abcdefghijklmnopqr"],"chat":"https://other.example.org/v1"}
        ]);
        let bundle = BTreeMap::from([
            ("version".into(), json!(2)),
            ("providers".into(), rows.clone()),
            ("profiles".into(), json!({"other":{"enabled":true}})),
        ]);
        remote.replace(&bundle)?;
        let section = Section::Providers;
        let preview = || section.synchronize(root, options(&remote.url, None), None);
        let apply = |plan: &Value| {
            section.synchronize(
                root,
                options(&remote.url, plan["revision"].as_str()),
                Some(15),
            )
        };
        let draft = preview()?;
        assert_eq!(draft["upload"], json!(["local"]));
        assert_eq!(draft["download"], json!(["external"]));
        assert_eq!(
            draft["skipped"],
            json!([
                "encoded", "future", "lan", "managed", "metadata", "model", "old", "private"
            ])
        );
        for value in [
            "private-key",
            "private-note",
            "LOCAL_ONLY_KEY",
            "abcdefghijklmnopqr",
        ] {
            assert!(!draft.to_string().contains(value));
        }
        assert!(
            apply(&draft)
                .unwrap_err()
                .to_string()
                .contains("local providers changed")
        );
        assert!(!root.join(section.file()).exists());
        assert_eq!(config::load(root)?.providers.len(), 4);
        assert!(apply(&draft).is_err());
        let result = apply(&preview()?)?;
        assert_eq!(result["upload"], json!([]));
        let mut cfg = config::load(root)?;
        assert_eq!(cfg.providers[0].max_rpm, 27);
        assert_eq!(cfg.providers[0].outputs["a"], 500);
        assert!(cfg.disabled_providers.contains("external"));
        let external = cfg.providers.last_mut().unwrap();
        assert!(external.key_env.is_empty());
        assert_eq!(external.max_rpm, 0);
        external.models.push("c".into());
        external.key_env = "EXTERNAL_PRIVATE_KEY".into();
        let mut new = cfg.providers[0].clone();
        new.id = "unreviewed".into();
        cfg.providers.push(new);
        config::write_settings(root, &cfg)?;
        let scheduled = section.manage(root, "now", None)?;
        assert_eq!(scheduled["report"]["upload"], json!(["external"]));
        assert!(
            scheduled["report"]["skipped"]
                .as_array()
                .unwrap()
                .contains(&json!("unreviewed"))
        );
        let mut merged = remote.read()?;
        assert_eq!(merged["profiles"], bundle["profiles"]);
        let providers = merged.get_mut("providers").unwrap().as_array_mut().unwrap();
        assert_eq!(providers.len(), 7);
        for field in ["key", "keys", "name", "note", "maxRPM", "was"] {
            assert_eq!(providers[0][field], rows[0][field]);
        }
        assert_eq!(providers[0]["models"], json!(["b", "c"]));
        assert_eq!(&providers[1..6], &rows.as_array().unwrap()[1..]);
        assert_eq!(
            providers[6],
            json!({"id":"local","chat":"https://one.example.org/v1","models":["a"],"name":"local","off":true})
        );
        *providers[0].get_mut("models").unwrap() = json!(["new-remote"]);
        remote.replace(&merged)?;
        cfg.providers[4].models.push("new-local".into());
        config::write_settings(root, &cfg)?;
        assert!(
            preview()
                .unwrap_err()
                .to_string()
                .contains("both copies changed provider catalog external")
        );
        assert_eq!(remote.writes.load(Ordering::SeqCst), 2);
        Ok(())
    };
    tokio::task::spawn_blocking(exercise).await?
}

#[tokio::test]
async fn magpie_resources_keep_assigned_prompts_and_sources_on_the_owning_device() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("subagents/library.json");
    let path = file.clone();
    let remote = Backup::start(move || {
        let _lock = crate::native_settings::lock(path.parent().unwrap().parent().unwrap()).unwrap();
        let mut edited: Value = nextjson::from_slice(&fs::read(&path).unwrap()).unwrap();
        let entries = edited.get_mut("entries").unwrap().as_object_mut().unwrap();
        entries.insert(
            "during".into(),
            json!({"name":"during","description":"New","prompt":"Edited during sync","agents":[]}),
        );
        fs::write(&path, edited.to_string()).unwrap();
    })
    .await?;
    let exercise = move || -> Result<()> {
        let root = dir.path();
        config::write_settings(
            root,
            &config::Config::parse(
                r#"{"providers":[{"id":"personal","web_site":"chatgpt","models":["chatgpt-web"]}]}"#,
            )?,
        )?;
        fs::create_dir_all(file.parent().unwrap())?;
        let initial = json!({"entries":{
            "project":{"name":"project","description":"Project","prompt":"Inspect local project","agents":[]},
            "source":{"name":"source","description":"Imported","prompt":"Check the files","agents":[]},
            "secret":{"name":"secret","description":"Private","prompt":"Bearer private-token-fixture","agents":[]},
            "personal":{"name":"personal","description":"Private","prompt":"Personal work","agents":[],"model":"crabforge/personal/chatgpt-web"}
        },"applied":{},"pending":null,
          "imported":{"source":{"key":"fixture","source":"local-source-path","baseline":"fixture"}},
          "projects":{"workspace":{"path":"private-project-path","assignments":{"project":["claude"]}}}});
        fs::write(&file, initial.to_string())?;
        let assigned = json!({"name":"review","description":"Review","prompt":"Review the changes","agents":["claude"],"skills":["style"],"effort":"high"});
        let plugin = json!({"name":"bundled","bundle":"foreign","description":"Bundle","prompt":"Do not import","agents":[]});
        let restricted = json!({"name":"restricted","description":"Restricted","prompt":"Limited tools","disallowedTools":["write"],"agents":[]});
        let bundle = BTreeMap::from([
            ("version".into(), json!(2)),
            (
                "library".into(),
                json!({"commands":[{"name":"keep"}],"subagents":[assigned.clone(),plugin.clone(),restricted.clone()]}),
            ),
        ]);
        remote.replace(&bundle)?;
        let section = Section::Subagents;
        let preview = || section.synchronize(root, options(&remote.url, None), None);
        let apply = |plan: &Value| {
            section.synchronize(
                root,
                options(&remote.url, plan["revision"].as_str()),
                Some(0),
            )
        };
        let local = || -> Result<Value> { Ok(nextjson::from_slice(&fs::read(&file)?).unwrap()) };
        let plan = preview()?;
        assert_eq!(
            plan["skipped"],
            json!(["bundled", "personal", "restricted", "secret"])
        );
        assert_eq!(plan["download"], json!(["review"]));
        assert_eq!(plan["upload"], json!(["project", "source"]));
        assert!(!plan.to_string().contains("Review the changes"));
        assert!(
            apply(&plan)
                .unwrap_err()
                .to_string()
                .contains("local resources changed")
        );
        let after_race = local()?;
        assert!(after_race.get("sync_baselines").is_none());
        assert!(after_race["entries"].get("review").is_none());
        assert_eq!(apply(&preview()?)?["upload"], json!(["during"]));
        let mut saved = local()?;
        let review = &saved["entries"]["review"];
        assert_eq!(review["agents"], json!([]));
        assert_eq!(review["skills"], json!(["style"]));
        assert_eq!(review["effort"], json!("high"));
        let mut synced = remote.read()?;
        for value in [
            "private-project-path",
            "local-source-path",
            "private-token-fixture",
            "personal/chat",
        ] {
            assert!(!synced["library"].to_string().contains(value));
        }
        let library = synced.get_mut("library").unwrap();
        assert_eq!(library["commands"], bundle["library"]["commands"]);
        let rows = library
            .get_mut("subagents")
            .unwrap()
            .as_array_mut()
            .unwrap();
        assert_eq!(rows[..3], [assigned, plugin, restricted]);
        rows.retain(|row| row["name"] != json!("source") && row["name"] != json!("during"));
        let project = rows
            .iter_mut()
            .find(|row| row["name"] == json!("project"))
            .unwrap();
        *project.get_mut("prompt").unwrap() = json!("Incoming project edit");
        remote.replace(&synced)?;
        let entries = saved.get_mut("entries").unwrap().as_object_mut().unwrap();
        *entries
            .get_mut("review")
            .unwrap()
            .get_mut("prompt")
            .unwrap() = json!("Local edit");
        let pending = crate::agent_files::Entry::from_json(
            r#"{"name":"pending","description":"New","prompt":"Pending review","agents":[]}"#,
        )?;
        entries.insert("pending".into(), json!(pending));
        fs::write(&file, saved.to_string())?;
        let result = section.manage(root, "now", None)?;
        let report = &result["report"];
        assert_eq!(report["download"], json!(["during"]));
        assert_eq!(report["upload"], json!([]));
        assert_eq!(
            report["skipped"],
            json!([
                "bundled",
                "pending",
                "personal",
                "project",
                "restricted",
                "review",
                "secret",
                "source"
            ])
        );
        let final_store = local()?;
        assert!(final_store["entries"].get("during").is_none());
        for key in ["projects", "imported", "applied"] {
            assert_eq!(final_store[key], saved[key]);
        }
        for id in [
            "source", "project", "review", "secret", "personal", "pending",
        ] {
            assert_eq!(final_store["entries"][id], saved["entries"][id]);
        }
        assert_eq!(remote.writes.load(Ordering::SeqCst), 2);
        Ok(())
    };
    tokio::task::spawn_blocking(exercise).await?
}
