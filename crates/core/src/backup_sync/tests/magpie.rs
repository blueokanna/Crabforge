use super::*;

type Sections = BTreeMap<String, Value>;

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
                    assert_eq!(headers[header::IF_MATCH], tag);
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
