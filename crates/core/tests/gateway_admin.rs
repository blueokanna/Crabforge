use anyhow::Result;
use crabforge_core::{config, gateway::keys::manage, service::Service};
use crabforge_test_support::Client;
use nextjson::{Value, json};

#[tokio::test]
async fn provider_and_group_renames_keep_grants_exclusions_and_budget_scopes() -> Result<()> {
    use crabforge_core::gateway::{keys::budget, local_directory};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"office","models":["a","b"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}},
        {"id":"other","models":["c"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}
    ],"groups":{"team":["office/a","other/c"]}});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &cfg.to_string(),
        "office",
        "local-credential",
    )?;
    let rows: Value =
        nextjson::from_str(&local_directory(root, false, Some("office".into()), None).await?)
            .unwrap();
    let pin = rows[0]["pin"].as_str().unwrap();
    manage(root, "group-add", "", "Office", vec![], vec![pin.into()])?;
    let denied = manage(
        root,
        "add",
        "",
        "Except office",
        vec![],
        vec![pin.replacen('/', "/!", 1)],
    )?;
    let group = manage(
        root,
        "add",
        "",
        "Team",
        vec!["group/team".into()],
        vec!["@Office".into()],
    )?;
    let scoped = manage(
        root,
        "add",
        "",
        "Direct",
        vec!["office/a".into()],
        vec![pin.into()],
    )?;
    let id = scoped["id"].as_str().unwrap();
    budget::edit(
        root,
        id,
        "account",
        budget::Options {
            models: vec!["office/a".into()],
            account: Some(pin.into()),
            window: Some("weekly".into()),
            stop_at: Some(75.),
            ..Default::default()
        },
    )?;
    let admin = manage(root, "add", "", "Admin", vec![], vec![])?;
    manage(
        root,
        "admin",
        admin["id"].as_str().unwrap(),
        "local",
        vec![],
        vec![],
    )?;
    let service = Service::start(root).await?;
    let client = Client::default();
    let base = format!("http://{}/v1", service.addr);
    let edit = |route: &str, data: Value| {
        client
            .post(format!("{base}/crabforge/admin/{route}"))
            .bearer_auth(admin["key"].as_str().unwrap())
            .body(data.to_string())
            .send()
    };
    edit("provider/name", json!({"id":"office","name":"work"}))
        .await?
        .error_for_status()?;
    edit("routing-groups/save", json!({"from":"team","id":"shared"}))
        .await?
        .error_for_status()?;
    let list = |entry: &Value| {
        client
            .get(format!("{base}/models"))
            .bearer_auth(entry["key"].as_str().unwrap())
            .send()
    };
    let contents = list(&denied).await?.error_for_status()?.text().await?;
    assert!(
        contents.contains("other/c")
            && !contents.contains("work/a")
            && !contents.contains("work/b")
    );
    let contents = list(&group).await?.error_for_status()?.text().await?;
    assert!(
        contents.contains("group/shared")
            && !contents.contains("work/a")
            && !contents.contains("other/c")
    );
    let contents = list(&scoped).await?.error_for_status()?.text().await?;
    assert!(
        contents.contains("work/a")
            && !contents.contains("work/b")
            && !contents.contains("other/c")
    );
    for model in ["office/a", "work/a", "a"] {
        let response = client
            .post(format!("{base}/chat/completions"))
            .bearer_auth(scoped["key"].as_str().unwrap())
            .body(json!({"model":model,"messages":[]}).to_string())
            .send()
            .await?;
        assert_eq!(response.status().as_u16(), 429, "{model}");
    }
    manage(root, "aliases", id, r#"{"Job":"work/a"}"#, vec![], vec![])?;
    for (from, name) in [("a", "daily"), ("daily", "Daily V2")] {
        edit(
            "provider/model-id",
            json!({"id":"work","model":from,"name":name}),
        )
        .await?
        .error_for_status()?;
        let cfg = config::load(root)?;
        assert_eq!(cfg.groups["shared"][0], format!("work/{name}"));
        assert_eq!(cfg.providers[0].wire_name(name), "a");
        let list = list(&scoped).await?.error_for_status()?.text().await?;
        assert!(list.contains("Job") && !list.contains("work/b"));
        for model in ["Job", "office/a", "work/a", &format!("work/{name}")] {
            let response = client
                .post(format!("{base}/chat/completions"))
                .bearer_auth(scoped["key"].as_str().unwrap())
                .body(json!({"model":model,"messages":[]}).to_string())
                .send()
                .await?;
            assert_eq!(response.status().as_u16(), 429, "{model}");
        }
    }
    assert_eq!(
        edit(
            "provider/model-id",
            json!({"id":"work","model":"Daily V2","name":"b"})
        )
        .await?
        .status()
        .as_u16(),
        400
    );
    edit("provider/name", json!({"id":"work","name":"branch"}))
        .await?
        .error_for_status()?;
    let renamed = pin.replacen("office/", "branch/", 1);
    let view = budget::configure(root, id, "list", None, None, false)?;
    assert_eq!(view["limits"][0]["models"], json!(["branch/Daily V2"]));
    assert_eq!(view["limits"][0]["account"], json!(renamed));
    assert_eq!(
        manage(root, "groups", "", "", vec![], vec![])?[0]["accounts"],
        json!([renamed])
    );
    edit(
        "provider/model-id",
        json!({"id":"branch","model":"Daily V2","name":null}),
    )
    .await?
    .error_for_status()?;
    assert_eq!(
        budget::configure(root, id, "list", None, None, false)?["limits"][0]["models"],
        json!(["branch/a"])
    );
    manage(root, "aliases", id, "{}", vec![], vec![])?;
    assert!(list(&scoped).await?.text().await?.contains("branch/a"));
    edit("keys/set", json!({"id":"branch","key":"new-credential"}))
        .await?
        .error_for_status()?;
    assert!(!list(&group).await?.text().await?.contains("group/shared"));
    assert!(!list(&scoped).await?.text().await?.contains("branch/a"));
    edit("routing-groups/delete", json!({"id":"shared"}))
        .await?
        .error_for_status()?;
    assert_eq!(
        edit(
            "routing-groups/create",
            json!({"id":"shared","members":["other/c"]})
        )
        .await?
        .status()
        .as_u16(),
        400
    );
    edit("provider/delete", json!({"id":"branch"}))
        .await?
        .error_for_status()?;
    assert_eq!(
        edit(
            "provider/save",
            json!({"id":"branch","models":["a"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}})
        )
        .await?
        .status()
        .as_u16(),
        400
    );
    let manifest = root.join("replacement.json");
    std::fs::write(
        &manifest,
        json!({"version":1,"command":[std::env::current_exe()?.to_string_lossy()],"accounts":[{"id":"main"}]})
            .to_string(),
    )?;
    assert!(crabforge_core::subscription_plugins::register(root, "branch", &manifest).is_err());
    service.stop().await;
    Ok(())
}

#[test]
fn a_stale_model_grant_cannot_be_transferred_by_renaming_another_model() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut cfg = config::Config::parse(
        r#"{"providers":[{"id":"relay","models":["retired","fresh"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}"#,
    )?;
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    manage(
        root,
        "add",
        "",
        "Retired",
        vec!["relay/retired".into()],
        vec![],
    )?;
    cfg.providers[0].models.remove(0);
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    let before = config::snapshot(root)?;
    let replacement = cfg.renamed_model_id("relay/fresh", Some("retired"))?;
    assert!(config::save(root, &before, &replacement.to_json()?).is_err());
    assert_eq!(before, config::snapshot(root)?);
    Ok(())
}

#[tokio::test]
async fn managed_refresh_checks_authorization_before_publishing_a_directory() -> Result<()> {
    use crabforge_test_support::server::{Router, get, serve};
    use std::sync::Arc;
    use tokio::{
        sync::Notify,
        time::{Duration, timeout},
    };

    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/v1", listener.local_addr()?);
    let cfg = json!({"listen":"127.0.0.1:0","providers":[
        {"id":"work","models":["old"],"endpoints":{"chat":endpoint},"auto_include":["new*"]}
    ]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let admin = manage(root, "add", "", "Provisioner", vec![], vec![])?;
    let id = admin["id"].as_str().unwrap();
    manage(root, "admin", id, "local", vec![], vec![])?;
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let gate = (entered.clone(), release.clone());
    let server = tokio::spawn(serve(
        listener,
        Router::new().route(
            "/v1/models",
            get(move |_| {
                let (entered, release) = gate.clone();
                async move {
                    entered.notify_one();
                    release.notified().await;
                    json!({"data":[{"id":"new-model"}]}).to_string()
                }
            }),
        ),
    ));
    let service = Service::start(root).await?;
    let client = Client::default();
    let refresh = || {
        tokio::spawn(
            client
                .post(format!(
                    "http://{}/v1/crabforge/admin/provider/refresh",
                    service.addr
                ))
                .bearer_auth(admin["key"].as_str().unwrap())
                .body(r#"{"id":"work"}"#)
                .send(),
        )
    };
    let before = config::snapshot(root)?;
    let request = refresh();
    timeout(Duration::from_secs(5), entered.notified()).await?;
    manage(root, "admin", id, "off", vec![], vec![])?;
    release.notify_one();
    assert_eq!(request.await??.status().as_u16(), 403);
    assert_eq!(config::snapshot(root)?, before);
    manage(root, "admin", id, "local", vec![], vec![])?;
    let request = refresh();
    timeout(Duration::from_secs(5), entered.notified()).await?;
    release.notify_one();
    let result: Value =
        nextjson::from_slice(&request.await??.error_for_status()?.bytes().await?).unwrap();
    assert_eq!(result["added"], json!(["new-model"]));
    let models = client
        .get(format!("http://{}/v1/models", service.addr))
        .bearer_auth(config::token(root)?)
        .send()
        .await?
        .text()
        .await?;
    assert!(
        models.contains("work/new-model") && models.contains("work/old"),
        "{models}"
    );
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn provisioning_is_explicit_non_browser_and_atomic() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let env = "CRABFORGE_KEY_12345678901234567890123456789012";
    std::fs::write(root.join(env), "private-upstream-value")?;
    let cfg = json!({"listen":"127.0.0.1:0","cors_origins":["https://example.com"],"providers":[{"id":"work","key_env":env,"models":["review","draft"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let svc = Service::start(root).await?;
    let base = format!("http://{}/v1", svc.addr);
    let client = Client::default();
    let admin = manage(root, "add", "", "Provisioner", vec!["none".into()], vec![])?;
    let key = admin["key"].as_str().unwrap();
    let id = admin["id"].as_str().unwrap();
    let get = |route: &str| {
        client
            .get(format!("{base}/magpie/admin/{route}"))
            .bearer_auth(key)
    };
    let change = |route: &str, data: Value| {
        client
            .post(format!("{base}/crabforge/admin/{route}"))
            .bearer_auth(key)
            .body(data.to_string())
            .send()
    };
    assert_eq!(
        client
            .get(format!("{base}/crabforge/admin/providers"))
            .send()
            .await?
            .status()
            .as_u16(),
        401
    );
    assert_eq!(
        client
            .get(format!("{base}/crabforge/admin/providers"))
            .bearer_auth(&config::token(root)?)
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    assert_eq!(get("providers").send().await?.status().as_u16(), 403);
    assert_eq!(
        get("routing-templates").send().await?.status().as_u16(),
        403
    );
    assert_eq!(get("routing-plugins").send().await?.status().as_u16(), 403);
    manage(root, "admin", id, "local", vec![], vec![])?;
    for (header, value) in [
        ("origin", "https://example.com"),
        ("origin", "null"),
        ("sec-fetch-mode", "cors"),
        ("sec-fetch-site", "same-origin"),
        ("x-forwarded-for", "127.0.0.1"),
    ] {
        assert_eq!(
            get("gateway-keys")
                .header(header, value)
                .send()
                .await?
                .status()
                .as_u16(),
            403
        );
    }
    let providers = get("providers").send().await?.error_for_status()?;
    assert_eq!(
        providers.headers().get("cache-control").unwrap().to_str()?,
        "no-store"
    );
    let providers = providers.text().await?;
    assert!(
        providers.contains("review")
            && !providers.contains(env)
            && !providers.contains("private-upstream-value")
    );
    assert_eq!(get("signin").send().await?.status().as_u16(), 404);
    for body in [
        r#"{"id":"work","\u0069d":"other"}"#,
        r#"{"id":"work","contexts":{"review":100,"review":200}}"#,
    ] {
        let response = client
            .post(format!("{base}/crabforge/admin/provider/save"))
            .bearer_auth(key)
            .body(body)
            .send()
            .await?;
        assert_eq!(response.status().as_u16(), 400);
        assert!(response.text().await?.contains("unambiguous"));
    }
    for invalid in [
        json!({"agent":"unknown"}),
        json!({"agent":"codex","password":"not accepted"}),
    ] {
        assert_eq!(change("signin", invalid).await?.status().as_u16(), 400);
    }
    for invalid in [
        json!({"id":"work","endpoints":{"chat":"http://127.0.0.1:2/v1"}}),
        json!({"id":"work","key_env":"SOME_SECRET"}),
        json!({"id":"work","offline_gguf":"file"}),
    ] {
        assert_eq!(
            change("provider/save", invalid).await?.status().as_u16(),
            400
        );
    }
    let new_provider = json!({"id":"added","key":"temporary-key-value","models":["m"],"searches":true,"endpoints":{"chat":"http://127.0.0.1:1/v1","responses":"http://127.0.0.1:1/v1"}});
    let saved = change("provider/save", new_provider)
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(
        saved.contains("added")
            && saved.contains(r#""searches":true"#)
            && !saved.contains("temporary-key-value")
            && !saved.contains("CRABFORGE_KEY_")
    );
    for (action, limit) in [
        ("concurrency", 2),
        ("rpm", 10),
        ("sessions", 3),
        ("at-once", 1),
    ] {
        change(
            &format!("provider/{action}"),
            json!({"id":"added","limit":limit}),
        )
        .await?
        .error_for_status()?;
    }
    change("provider/queue", json!({"id":"added","limit":5,"wait":9}))
        .await?
        .error_for_status()?;
    assert_eq!(
        change(
            "provider/queue",
            json!({"id":"added","limit":2,"wait":3601})
        )
        .await?
        .status()
        .as_u16(),
        400
    );
    let configured = config::load(root)?;
    let p = configured
        .providers
        .iter()
        .find(|p| p.id == "added")
        .unwrap();
    assert_eq!(
        (
            p.max_concurrency,
            p.max_rpm,
            p.max_sessions,
            p.max_accounts,
            p.queue_limit,
            p.queue_wait
        ),
        (Some(2), 10, 3, Some(1), 5, 9)
    );
    let fingerprint = crabforge_core::gateway::provider_accounts(root, p)?
        .pop()
        .unwrap();
    change(
        "provider/account-concurrency",
        json!({"id":"added","account":fingerprint,"limit":0}),
    )
    .await?
    .error_for_status()?;
    change("provider/name", json!({"id":"added","name":"renamed"}))
        .await?
        .error_for_status()?;
    let owner = config::token(root)?;
    for (switch, visible) in [("off", false), ("on", true)] {
        change(&format!("provider/{switch}"), json!({"id":"renamed"}))
            .await?
            .error_for_status()?;
        let catalog = client
            .get(format!("{base}/models"))
            .bearer_auth(&owner)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        assert_eq!(catalog.contains("renamed/m"), visible);
    }
    change("keys/set", json!({"id":"renamed","key":"other-key-value"}))
        .await?
        .error_for_status()?;
    change("keys/remove", json!({"id":"renamed"}))
        .await?
        .error_for_status()?;
    change("provider/delete", json!({"id":"renamed"}))
        .await?
        .error_for_status()?;
    change(
        "routing-groups/defaults",
        json!({"firstToken":7,"patience":12}),
    )
    .await?
    .error_for_status()?;
    assert_eq!(config::load(root)?.default_group_first_content, 7);
    let previews = get("routing-templates")
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let rows: Value = nextjson::from_str(&previews).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 6);
    assert_eq!(rows[5]["members"], json!(["work/review"]));
    assert!(!previews.contains(env) && !previews.contains("private-upstream-value"));
    let before = config::snapshot(root)?;
    for args in [
        json!({"kind":"plan"}),
        json!({"kind":"even","members":["work/draft"]}),
    ] {
        assert_eq!(
            change("routing-groups/template", args)
                .await?
                .status()
                .as_u16(),
            400
        );
        assert_eq!(config::snapshot(root)?, before);
    }
    change(
        "routing-groups/template",
        json!({"kind":"even","name":"Balanced"}),
    )
    .await?
    .error_for_status()?;
    let catalog = client
        .get(format!("{base}/models"))
        .bearer_auth(&owner)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(catalog.contains("group/spread-evenly"));
    change(
        "routing-groups/update",
        json!({"id":"spread-evenly","note":"Follow changes"}),
    )
    .await?
    .error_for_status()?;
    assert_eq!(
        config::load(root)?.group_templates["spread-evenly"].kind,
        "even"
    );
    change("routing-groups/delete", json!({"id":"spread-evenly"}))
        .await?
        .error_for_status()?;
    assert!(config::load(root)?.group_templates.is_empty());
    assert_eq!(
        change("gateway-keys/rotate-key", json!({"id":id}))
            .await?
            .status()
            .as_u16(),
        403
    );
    assert_eq!(
        change(
            "gateway-keys/add-key",
            json!({"name":"Other","admin":"any"})
        )
        .await?
        .status()
        .as_u16(),
        400
    );
    let rows: Value = nextjson::from_slice(
        &get("accounts")
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?,
    )
    .unwrap();
    let pin = rows[0]["pin"].as_str().unwrap();
    change(
        "account-groups/add",
        json!({"name":"Team","accounts":[pin]}),
    )
    .await?
    .error_for_status()?;
    let create = json!({"id":"review","name":"Review","members":["work/review","work/draft"],"routing":"usage","stays":"turn"});
    change("routing-groups/create", create.clone())
        .await?
        .error_for_status()?;
    assert_eq!(
        change("routing-groups/create", create)
            .await?
            .status()
            .as_u16(),
        409
    );
    change(
        "routing-groups/update",
        json!({"id":"review","note":"Updated"}),
    )
    .await?
    .error_for_status()?;
    let saved = config::snapshot(root)?;
    for invalid in [
        json!({"id":"review","members":["not/a-model"]}),
        json!({"id":"review","members":["group/review"]}),
        json!({"id":"review","stays":"unknown"}),
    ] {
        assert_eq!(
            change("routing-groups/update", invalid)
                .await?
                .status()
                .as_u16(),
            400
        );
        assert_eq!(config::snapshot(root)?, saved);
    }
    let group: Value = nextjson::from_slice(
        &get("routing-groups/group%2Freview")
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?,
    )
    .unwrap();
    assert_eq!(group["routing"], json!("usage"));
    assert_eq!(group["stays"], json!("turn"));
    assert_eq!(group["note"], json!("Updated"));
    let response = change(
        "gateway-keys/add-key",
        json!({"name":"Client","models":["group/review"],"accounts":["@Team"]}),
    )
    .await?
    .error_for_status()?;
    let client_info: Value = nextjson::from_slice(&response.bytes().await?).unwrap();
    let cid = client_info["id"].as_str().unwrap();
    let issued = client_info["key"].as_str().unwrap();
    for (action, fields, status) in [
        ("access-key", json!({"key":id,"readOnly":true}), 403),
        ("redact-key", json!({"key":id,"id":cid,"redact":"off"}), 400),
        ("redact-key", json!({"key":cid,"redact":"invalid"}), 400),
        ("tier-key", json!({"key":id,"serviceTier":"priority"}), 403),
        ("tier-key", json!({"key":cid,"serviceTier":"fast"}), 200),
        ("tier-key", json!({"key":cid,"serviceTier":"invalid"}), 400),
        ("routing-key", json!({"key":id,"routing":"usage"}), 403),
        ("routing-key", json!({"key":cid,"routing":"fit"}), 200),
        ("routing-key", json!({"key":cid,"routing":"manual"}), 400),
        (
            "aliases-key",
            json!({"key":cid,"aliases":{"Review":"group/review"}}),
            200,
        ),
        (
            "aliases-key",
            json!({"key":cid,"aliases":{"Review":"work/draft"}}),
            400,
        ),
        ("aliases-key", json!({"key":cid,"aliases":null}), 400),
        ("access-key", json!({"key":cid,"readOnly":"false"}), 400),
        ("add-key", json!({"name":"Screen","readOnly":null}), 400),
        ("move-key", json!({"key":cid,"index":2}), 400),
        ("move-key", json!({"key":cid,"index":0}), 200),
        (
            "concurrency-key",
            json!({"key":cid,"maxConcurrency":2}),
            200,
        ),
        ("sessions-key", json!({"key":cid,"maxSessions":3}), 200),
        ("sessions-key", json!({"key":cid,"maxSessions":1.5}), 400),
        (
            "concurrency-key",
            json!({"key":cid,"maxConcurrency":1001}),
            400,
        ),
        ("redact-key", json!({"key":cid,"redact":"on"}), 200),
        ("access-key", json!({"id":cid,"readOnly":true}), 200),
    ] {
        assert_eq!(
            change(&format!("gateway-keys/{action}"), fields)
                .await?
                .status()
                .as_u16(),
            status,
            "{action}"
        );
    }
    let listed = get("gateway-keys")
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(!listed.contains(issued) && !listed.contains(key));
    let rows: Value = nextjson::from_str(&listed).unwrap();
    assert_eq!(rows[0]["id"], json!(cid));
    assert_eq!(rows[0]["readOnly"], json!(true));
    assert_eq!(rows[0]["redact"], json!("on"));
    assert_eq!(rows[0]["serviceTier"], json!("priority"));
    assert_eq!(rows[0]["routing"], json!("fit"));
    assert_eq!(rows[0]["aliases"], json!({"Review":"group/review"}));
    assert_eq!(
        client
            .get(format!("{base}/models"))
            .bearer_auth(issued)
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    change(
        "gateway-keys/access-key",
        json!({"key":cid,"readOnly":false}),
    )
    .await?
    .error_for_status()?;
    let models = client
        .get(format!("{base}/models"))
        .bearer_auth(issued)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(
        models.contains("\"Review\"")
            && !models.contains("group/review")
            && !models.contains("work/review")
    );
    assert_eq!(
        change("gateway-keys/admin-key", json!({"id":cid,"admin":"any"}))
            .await?
            .status()
            .as_u16(),
        404
    );
    assert_eq!(
        change("account-groups/remove", json!({"name":"Team"}))
            .await?
            .status()
            .as_u16(),
        400
    );
    change(
        "gateway-keys/limit-key",
        json!({"id":cid,"period":"week","tokens":2500}),
    )
    .await?
    .error_for_status()?;
    let info: Value = nextjson::from_slice(
        &client
            .get(format!("{base}/crabforge/limit"))
            .bearer_auth(issued)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?,
    )
    .unwrap();
    assert_eq!(info["limit"]["tokens"], json!(2500));
    assert_eq!(info["masking"], json!(true));
    assert_eq!(info["serviceTier"], json!("priority"));
    assert_eq!(info["routing"], json!("fit"));
    assert_eq!(info["maxConcurrency"], json!(2));
    assert_eq!(info["maxSessions"], json!(3));
    for (index, status) in [(1, 400), (0, 200)] {
        assert_eq!(
            change(
                "gateway-keys/reset-limit-key",
                json!({"key":cid,"index":index})
            )
            .await?
            .status()
            .as_u16(),
            status
        );
    }
    change("gateway-keys/off-key", json!({"id":cid}))
        .await?
        .error_for_status()?;
    assert_eq!(
        client
            .get(format!("{base}/models"))
            .bearer_auth(issued)
            .send()
            .await?
            .status()
            .as_u16(),
        401
    );
    change("gateway-keys/remove-key", json!({"id":cid}))
        .await?
        .error_for_status()?;
    change("account-groups/remove", json!({"name":"Team"}))
        .await?
        .error_for_status()?;
    change("routing-groups/delete", json!({"id":"review"}))
        .await?
        .error_for_status()?;
    assert_eq!(
        get("routing-groups/review").send().await?.status().as_u16(),
        404
    );
    manage(root, "admin", id, "off", vec![], vec![])?;
    assert_eq!(get("providers").send().await?.status().as_u16(), 403);
    svc.stop().await;
    Ok(())
}

#[tokio::test]
async fn sharing_preserves_local_address_and_requires_network_admin_permission() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","share_lan":true}"#,
    )?;
    let service = Service::start(root).await?;
    assert!(service.addr.ip().is_loopback());
    let created = manage(root, "add", "", "network", vec![], vec![])?;
    let id = created["id"].as_str().unwrap();
    let client = Client::default();
    let query = || {
        client
            .get(format!("http://{}/v1/magpie/admin/providers", service.addr))
            .bearer_auth(created["key"].as_str().unwrap())
    };
    for (role, expected) in [("local", 403), ("any", 200), ("off", 403)] {
        manage(root, "admin", id, role, vec![], vec![])?;
        let endpoint = format!("http://{}/v1/crabforge/admin/signin", service.addr);
        for request in [
            client.post(&endpoint).body(r#"{"agent":"codex"}"#),
            client.get(format!("{endpoint}/job")),
            client.post(format!("{endpoint}/job/cancel")).body("{}"),
        ] {
            let response = request
                .bearer_auth(created["key"].as_str().unwrap())
                .header("forwarded", "for=127.0.0.1")
                .send()
                .await?;
            assert_eq!(response.status().as_u16(), 403);
        }
        assert_eq!(
            query()
                .header("forwarded", "for=127.0.0.1")
                .send()
                .await?
                .status()
                .as_u16(),
            expected
        );
        assert_eq!(
            query()
                .header("sec-fetch-dest", "document")
                .send()
                .await?
                .status()
                .as_u16(),
            403
        );
        assert_eq!(
            query()
                .header("host", "remote.example.org")
                .send()
                .await?
                .status()
                .as_u16(),
            403
        );
    }
    service.stop().await;
    Ok(())
}
