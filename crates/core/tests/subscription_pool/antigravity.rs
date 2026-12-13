use anyhow::{Result, ensure};
use crabforge_core::{antigravity_subscription, catalog, config, gateway::keys, service::Service};
use nextjson::{Value, json};
use std::{
    collections::HashMap,
    env, fs,
    io::{BufRead, Read, Write},
    time::Duration,
};

// Distinct menus and renewal windows ensure ranking and submission use the
// same selector, even when a label disagrees with the vendor ID suffix.
pub(super) fn plugin() -> Result<()> {
    let account = env::var("CRABFORGE_SUBSCRIPTION_ACCOUNT")?;
    let mut body = String::new();
    std::io::stdin().read_to_string(&mut body)?;
    let low = account == "light";
    let selector = if low { "flash-extra-low" } else { "flash-low" };
    match env::args().next_back().as_deref() {
        Some("inspect") => {
            if fs::exists("offline")? {
                println!("{}", json!({"version":1,"status":503}));
                return Ok(());
            }
            let mut status = json!({"connected":true,"models":[selector,"other"],"quotas":[
                {"id":"daily","model":selector,"remaining_percent":if low {20} else {90}},
                {"id":"daily","model":"other","remaining_percent":50}]});
            if env::var("CRABFORGE_SUBSCRIPTION_CATALOG_ONLY").is_ok() {
                ensure!(env::var("CRABFORGE_SUBSCRIPTION_MODEL_LABELS")? == "1");
                status.as_object_mut().unwrap().insert(
                    "model_labels".into(),
                    if low {
                        json!({"flash-extra-low":"Flash (Low)"})
                    } else {
                        json!({"flash-low":"Flash (Medium)"})
                    },
                );
            }
            println!("{}", json!({"version":1,"status":200}));
            println!("{status}");
        }
        Some("complete") => {
            let request: Value = nextjson::from_str(&body).map_err(anyhow::Error::msg)?;
            let model = request["model"].as_str().unwrap();
            ensure!(model == selector || model == "other");
            ensure!(request["messages"].as_array().unwrap().len() == 1);
            writeln!(
                fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open("submitted")?,
                "{model}"
            )?;
            println!("{}", json!({"version":1,"status":200}));
            println!(
                "{}",
                json!({"choices":[{"message":{"role":"assistant","content":format!("{account}/{model}")},"finish_reason":"stop"}]})
            );
        }
        _ => anyhow::bail!("unexpected plugin operation"),
    }
    Ok(())
}

pub(super) async fn plugin_checks() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let manifest = root.join("manifest.json");
    fs::write(
        &manifest,
        json!({"version":1,"command":[env::current_exe()?.to_string_lossy(),"--selectors"],
        "text_prompt":true,"accounts":[{"id":"light"},{"id":"heavy"}]})
        .to_string(),
    )?;
    let plugin = "antigravity-plugin";
    crabforge_core::subscription_plugins::register(root, plugin, &manifest)?;
    catalog::refresh_provider(root, plugin).await?;
    let mut cfg =
        config::load(root)?.renamed_model_id("antigravity-plugin/flash", Some("daily"))?;
    cfg.listen = "127.0.0.1:0".parse()?;
    let daily = "antigravity-plugin/daily";
    cfg.groups.insert(
        "usage".into(),
        vec![daily.into(), "antigravity-plugin/other".into()],
    );
    cfg.group_quota.insert(
        "usage".into(),
        config::GroupStrategy::Builtin(config::QuotaStrategy::Usage),
    );
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    catalog::refresh_provider(root, plugin).await?;
    assert_eq!(
        config::load(root)?.providers[0].model_reasoning_levels["daily"],
        ["low", "medium"]
    );
    let before = config::snapshot(root)?;
    let profile = root.join("subscription-accounts/antigravity-plugin");
    fs::write(profile.join("heavy/offline"), "")?;
    assert!(catalog::refresh_provider(root, plugin).await.is_err());
    assert_eq!(config::snapshot(root)?, before);
    fs::remove_file(profile.join("heavy/offline"))?;
    let svc = Service::start(root).await?;
    let owner = config::token(root)?;
    let client = crabforge_test_support::Client::default();
    let accounts = client
        .get(format!(
            "http://{}/v1/crabforge/accounts?models=1",
            svc.addr
        ))
        .bearer_auth(&owner)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let rows: Value = nextjson::from_slice(&accounts).map_err(anyhow::Error::msg)?;
    assert_eq!(rows.as_array().unwrap().len(), 2);
    for row in rows.as_array().unwrap() {
        assert_eq!(row["models"], json!(["daily", "other"]));
    }
    let send = |model: &str, level: &str| {
        client.post(format!("http://{}/v1/chat/completions",svc.addr)).bearer_auth(&owner)
        .body(json!({"model":model,"reasoning_effort":level,"messages":[{"role":"user","content":"test"}]}).to_string())
    };
    for (model, level, expected) in [
        (daily, "low", "light/flash-extra-low"),
        (daily, "medium", "heavy/flash-low"),
        ("antigravity-plugin/flash-low", "low", "heavy/flash-low"),
        ("group/usage", "low", "/other"),
        ("group/usage", "medium", "heavy/flash-low"),
    ] {
        let response = send(model, level).send().await?;
        let status = response.status();
        let text = response.text().await?;
        ensure!(
            status == 200 && text.contains(expected),
            "{model} {level} {status} {text}"
        );
        if model == daily {
            assert_eq!(
                svc.attempts().1[0].sent_model.as_deref(),
                expected.split_once('/').map(|v| v.1)
            );
        }
    }
    let submitted = || fs::read_to_string(profile.join("heavy/submitted"));
    let previous = submitted()?;
    assert_eq!(
        send(daily, "low")
            .header("x-magpie-account", "antigravity-plugin/heavy")
            .send()
            .await?
            .status(),
        503
    );
    assert_eq!(submitted()?, previous);
    crabforge_core::subscription_plugins::update_account(
        root,
        plugin,
        "heavy",
        crabforge_core::subscription_plugins::AccountChanges {
            excluded_models: Some(vec!["flash-low".into()]),
            ..Default::default()
        },
    )?;
    assert_eq!(send(daily, "medium").send().await?.status(), 503);
    assert_eq!(
        send("antigravity-plugin/flash-low", "low")
            .send()
            .await?
            .status(),
        503
    );
    assert_eq!(submitted()?, previous);
    assert!(
        send(daily, "low")
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("light/flash-extra-low")
    );
    svc.stop().await;
    println!("Antigravity multi-account selector and quota checks passed");
    Ok(())
}

// Exercise the actual Zig binary with this test executable acting as agy.
// No vendor application, credentials or user configuration are involved.
pub(super) async fn bundled(exe: &std::path::Path) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let manifest = root.join("manifest.json");
    ensure!(
        exe.is_absolute() && exe.is_file(),
        "expected an absolute plugin path"
    );
    fs::write(
        &manifest,
        json!({"version":1,"command":[exe.to_string_lossy(),env::current_exe()?.to_string_lossy()],
        "text_prompt":true,"accounts":[{"id":"test"}]})
        .to_string(),
    )?;
    let plugin = "antigravity-plugin";
    crabforge_core::subscription_plugins::register(root, plugin, &manifest)?;
    catalog::refresh_provider(root, plugin).await?;
    let mut cfg =
        config::load(root)?.renamed_model_id("antigravity-plugin/flash", Some("daily"))?;
    assert_eq!(
        cfg.providers[0].model_reasoning_levels["daily"],
        ["low", "medium", "high"]
    );
    cfg.listen = "127.0.0.1:0".parse()?;
    cfg.providers[0]
        .account_concurrency
        .insert("test".into(), 1);
    cfg.providers[0].queue_wait = 20;
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    let svc = Service::start(root).await?;
    let owner = config::token(root)?;
    let client = crabforge_test_support::Client::default();
    let send = |level: &str| {
        client.post(format!("http://{}/v1/chat/completions",svc.addr)).bearer_auth(&owner)
        .body(json!({"model":"antigravity-plugin/daily","reasoning_effort":level,"messages":[{"role":"user","content":"test"}]}).to_string()).send()
    };
    let workspace = root.join("subscription-accounts/antigravity-plugin/test/workspace");
    let response = send("medium").await?;
    let status = response.status();
    let text = response.text().await?;
    ensure!(
        status == 200 && text.contains("s1/flash-low/false"),
        "Zig medium selector: {status} {text}"
    );
    fs::write(workspace.join("hold-selection"), "")?;
    let first = tokio::spawn(send("low"));
    tokio::time::timeout(Duration::from_secs(6), async {
        while !workspace.join("selecting").exists() && !first.is_finished() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await?;
    ensure!(
        !first.is_finished(),
        "first request failed to hold its account"
    );
    let queued = tokio::spawn(send("high"));
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let response = client
                .get(format!("http://{}/v1/crabforge/concurrency", svc.addr))
                .bearer_auth(&owner)
                .send()
                .await?
                .error_for_status()?;
            let view: Value =
                nextjson::from_slice(&response.bytes().await?).map_err(anyhow::Error::msg)?;
            if view.pointer("/data/antigravity-plugin@test/waiting") == Some(&json!(1)) {
                break;
            }
            ensure!(
                !queued.is_finished(),
                "selector request left queue early: {view}"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    fs::write(workspace.join("withdraw-high"), "")?;
    fs::remove_file(workspace.join("hold-selection"))?;
    assert!(
        first
            .await??
            .error_for_status()?
            .text()
            .await?
            .contains("s1/flash-extra-low/false")
    );
    let refused = queued.await??;
    ensure!(
        refused.status() == 503,
        "unexpected withdrawal status {}: {}",
        refused.status(),
        refused.text().await?
    );
    let turns = fs::read_to_string(workspace.join("submitted"))?;
    assert_eq!(
        turns.lines().collect::<Vec<_>>(),
        ["s1/flash-low/false", "s1/flash-extra-low/false"]
    );
    svc.stop().await;
    println!("Bundled Zig ACP labels, submission and queued withdrawal checks passed");
    Ok(())
}

// The gateway launches this executable in its isolated ACP workspace. Keep a
// record only of the model, session and whether the turn was incremental.
pub(super) fn adapter() -> Result<()> {
    let mut sessions = HashMap::new();
    let mut serial = 0;
    let mut stdout = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let req: Value = nextjson::from_str(&line?).map_err(anyhow::Error::msg)?;
        let params = &req["params"];
        let session = || params["sessionId"].as_str().unwrap();
        let options = |current: &str| -> Result<Value> {
            let mut values = vec![
                json!({"value":"flash-extra-low","name":"Flash (Low)"}),
                json!({"value":"flash-low","name":"Flash (Medium)"}),
                json!({"value":"other"}),
            ];
            if !fs::exists("withdraw-high")? {
                values.push(json!({"value":"flash-high","name":"Flash (High)"}));
            }
            Ok(
                json!([{"category":"model","id":"select-model","type":"select","currentValue":current,
                "options":[{"group":"Models","options":values}]}]),
            )
        };
        let result = match req["method"].as_str().unwrap() {
            "initialize" => {
                json!({"protocolVersion":1,"agentInfo":{"version":"1.5.18"},"authMethods":[{"id":"terminal-login"}]})
            }
            "authenticate" => json!({}),
            "session/new" => {
                serial += 1;
                let id = format!("s{serial}");
                sessions.insert(id.clone(), "other".to_owned());
                json!({"sessionId":id,"configOptions":options("other")?})
            }
            "session/set_config_option" => {
                assert_eq!(params["configId"], json!("select-model"));
                let value = params["value"].as_str().unwrap();
                if fs::exists("reject-selector")? {
                    writeln!(
                        stdout,
                        "{}",
                        json!({"jsonrpc":"2.0","id":req["id"],
                        "error":{"code":-32602,"message":"unknown selector value"}})
                    )?;
                    stdout.flush()?;
                    continue;
                }
                let menu = options(value)?;
                if fs::exists("hold-selection")? {
                    fs::write("selecting", "")?;
                    let deadline = std::time::Instant::now() + Duration::from_secs(10);
                    while fs::exists("hold-selection")? && std::time::Instant::now() < deadline {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                *sessions.get_mut(session()).unwrap() = value.to_owned();
                json!({"configOptions":menu})
            }
            "session/close" => {
                sessions.remove(session()).unwrap();
                json!({})
            }
            "session/prompt" => {
                let id = session();
                let model = &sessions[id];
                let incremental = params["prompt"][0]["text"]
                    .as_str()
                    .unwrap()
                    .contains("Continue the conversation");
                let answer = format!("{id}/{model}/{incremental}");
                writeln!(
                    fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open("submitted")?,
                    "{answer}"
                )?;
                if fs::exists("interrupt")? {
                    return Ok(());
                }
                writeln!(
                    stdout,
                    "{}",
                    json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":id,
                    "update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":answer}}}})
                )?;
                json!({"stopReason":"end_turn"})
            }
            other => anyhow::bail!("unexpected ACP method {other}"),
        };
        writeln!(
            stdout,
            "{}",
            json!({"jsonrpc":"2.0","id":req["id"],"result":result})
        )?;
        stdout.flush()?;
    }
    Ok(())
}

pub(super) async fn exercise() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let workspace = root.join("antigravity-subscription/workspace");
    fs::write(root.join("settings.json"), r#"{"listen":"127.0.0.1:0"}"#)?;
    let sync = async || -> Result<()> {
        let catalog = antigravity_subscription::models(root, false).await?;
        catalog::sync_subscription_models(root, config::AccountSubscription::Antigravity, catalog)?;
        Ok(())
    };
    sync().await?;
    let mut cfg =
        config::load(root)?.renamed_model_id("antigravity-subscription/flash", Some("daily"))?;
    let daily = "antigravity-subscription/daily";
    cfg.groups.insert(
        "backup".into(),
        vec![daily.into(), "antigravity-subscription/other".into()],
    );
    config::save(
        root,
        &config::snapshot(root)?,
        &nextjson::to_string(&cfg).map_err(anyhow::Error::msg)?,
    )?;
    let owner = config::token(root)?;
    let named = keys::manage(root, "add", "", "Team", vec![], vec![])?;
    let key = named["key"].as_str().unwrap();
    let svc = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let first = json!([{"role":"user","content":"first"}]);
    let next = json!([{"role":"user","content":"first"},{"role":"assistant","content":"s1/flash-high/false"},{"role":"user","content":"next"}]);
    let send = |key: &str, model: &str, messages: &Value| {
        client
            .post(format!("http://{}/v1/chat/completions", svc.addr))
            .bearer_auth(key)
            .header("x-crabforge-session", "same")
            .body(json!({"model":model,"messages":messages}).to_string())
            .send()
    };
    let answer = async |key: &str, model: &str, messages: &Value| -> Result<String> {
        let response = send(key, model, messages).await?;
        let status = response.status();
        let text = response.text().await?;
        ensure!(status == 200, "{status} {text}");
        let body: Value = nextjson::from_str(&text).map_err(anyhow::Error::msg)?;
        Ok(body["choices"][0]["message"]["content"]
            .as_str()
            .unwrap()
            .into())
    };
    assert_eq!(answer(&owner, daily, &first).await?, "s1/flash-high/false");
    assert_eq!(
        svc.attempts().1[0].sent_model.as_deref(),
        Some("flash-high")
    );
    assert_eq!(
        answer(&owner, "daily:low", &next).await?,
        "s2/flash-extra-low/false"
    );
    assert_eq!(
        answer(key, "daily:high", &next).await?,
        "s3/flash-high/false"
    );
    assert_eq!(
        answer(&owner, "daily:high", &next).await?,
        "s1/flash-high/true"
    );
    assert_eq!(
        answer(&owner, "daily:medium", &first).await?,
        "s4/flash-low/false"
    );
    let submitted = || {
        fs::read_to_string(workspace.join("submitted"))
            .unwrap()
            .lines()
            .count()
    };
    fs::write(workspace.join("withdraw-high"), "")?;
    let continued = json!([{"role":"user","content":"first"},{"role":"assistant","content":"s3/flash-high/false"},{"role":"user","content":"next"}]);
    assert_eq!(send(key, daily, &continued).await?.status(), 503);
    assert_eq!(submitted(), 5);
    assert!(
        answer(&owner, "group/backup", &first)
            .await?
            .contains("/other/")
    );
    assert_eq!(submitted(), 6);
    fs::remove_file(workspace.join("withdraw-high"))?;
    fs::write(workspace.join("reject-selector"), "")?;
    assert!(
        answer(&owner, "group/backup", &first)
            .await?
            .ends_with("/other/false")
    );
    assert_eq!(submitted(), 7, "a rejected selection can fall back once");
    fs::remove_file(workspace.join("reject-selector"))?;
    let medium = json!([{"role":"user","content":"first"},{"role":"assistant","content":"s4/flash-low/false"},{"role":"user","content":"more"}]);
    assert_eq!(
        answer(&owner, "daily:medium", &medium).await?,
        "s4/flash-low/true"
    );
    // Withdrawal after the ACP process selected a model must still prevent
    // the turn. The same holds for revocation of the calling key.
    for revoke in [true, false] {
        let hold = workspace.join("hold-selection");
        let selecting = workspace.join("selecting");
        fs::write(&hold, "")?;
        let change = async {
            while !selecting.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            if revoke {
                keys::manage(
                    root,
                    "off",
                    named["id"].as_str().unwrap(),
                    "",
                    vec![],
                    vec![],
                )?;
            } else {
                fs::write(workspace.join("withdraw-high"), "")?;
                sync().await?;
                svc.reload_model_catalog()?;
            }
            fs::remove_file(&selecting)?;
            fs::remove_file(&hold)?;
            Ok::<_, anyhow::Error>(())
        };
        let (response, changed) = tokio::join!(
            send(if revoke { key } else { &owner }, daily, &first),
            tokio::time::timeout(Duration::from_secs(8), change)
        );
        changed??;
        assert_eq!(response?.status(), if revoke { 403 } else { 503 });
        assert_eq!(submitted(), 8);
    }
    fs::write(workspace.join("interrupt"), "")?;
    assert!(
        send(&owner, "group/backup", &first)
            .await?
            .status()
            .is_server_error()
    );
    assert_eq!(submitted(), 9, "an interrupted prompt must not be replayed");
    svc.stop().await;
    println!("Antigravity ACP selector and submission checks passed");
    Ok(())
}
