//! Exercise account discovery and logout without exposing a personal session
//! as a model endpoint. All children in this suite use disposable profiles.
use anyhow::{Result, ensure};
use crabforge_core::{
    antigravity_subscription, catalog, config,
    gateway::{AgentCatalog, keys},
    service::Service,
    subscription_plugins,
};
use nextjson::{Value, json};
use std::{
    env, fs,
    io::{BufRead, Read, Write},
    path::Path,
};

pub(super) fn plugin() -> Result<()> {
    let account = env::var("CRABFORGE_SUBSCRIPTION_ACCOUNT")?;
    std::io::stdin().read_to_end(&mut Vec::new())?;
    match env::args().next_back().as_deref() {
        Some("inspect") => {
            if fs::exists("offline")? {
                println!("{}", json!({"version":1,"status":503}));
                return Ok(());
            }
            let (id, label) = if account == "light" {
                ("flash-extra-low", "Flash (Low)")
            } else {
                ("flash-low", "Flash (Medium)")
            };
            let mut status = json!({"connected":true,"models":[id,"other"]});
            if env::var_os("CRABFORGE_SUBSCRIPTION_CATALOG_ONLY").is_some() {
                ensure!(env::var("CRABFORGE_SUBSCRIPTION_MODEL_LABELS")? == "1");
                let mut labels = json!({});
                labels
                    .as_object_mut()
                    .unwrap()
                    .insert(id.into(), json!(label));
                status
                    .as_object_mut()
                    .unwrap()
                    .insert("model_labels".into(), labels);
            }
            println!("{}\n{status}", json!({"version":1,"status":200}));
        }
        Some("logout") => {
            fs::write("signed-out", "")?;
            println!("{}\n{{}}", json!({"version":1,"status":200}));
        }
        _ => fs::write("unexpected", "")?,
    }
    Ok(())
}

const PLUGIN: &str = "antigravity-plugin";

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
    subscription_plugins::register(root, PLUGIN, &manifest)?;
    catalog::refresh_provider(root, PLUGIN).await?;
    let profile = root.join("subscription-accounts/antigravity-plugin");
    let before = config::snapshot(root)?;
    fs::write(profile.join("heavy/offline"), "")?;
    assert!(catalog::refresh_provider(root, PLUGIN).await.is_err());
    assert_eq!(config::snapshot(root)?, before);
    fs::remove_file(profile.join("heavy/offline"))?;
    check_routes(root, PLUGIN).await?;
    subscription_plugins::authorize(root, PLUGIN, "heavy", false).await?;
    assert!(profile.join("heavy/signed-out").exists());
    for id in ["light", "heavy"] {
        assert!(!profile.join(id).join("unexpected").exists());
    }
    Ok(())
}

pub(super) async fn bundled(exe: &Path) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let manifest = root.join("manifest.json");
    let runtime = env::current_exe()?;
    fs::write(
        &manifest,
        json!({"version":1,"command":[exe.to_string_lossy(),runtime.to_string_lossy()],
        "text_prompt":true,"accounts":[{"id":"test"}]})
        .to_string(),
    )?;
    subscription_plugins::register(root, PLUGIN, &manifest)?;
    catalog::refresh_provider(root, PLUGIN).await?;
    let rows = subscription_plugins::accounts(root, PLUGIN).await?;
    ensure!(
        rows.pointer("/0/status/quotas/0/remaining_percent")
            .and_then(Value::as_f64)
            == Some(75.0),
        "{rows}"
    );
    check_routes(root, PLUGIN).await?;
    subscription_plugins::authorize(root, PLUGIN, "test", false).await?;
    let work = root.join("subscription-accounts/antigravity-plugin/test/workspace");
    assert!(work.join("signed-out").exists());
    let rows = subscription_plugins::accounts(root, PLUGIN).await?;
    assert_eq!(rows.pointer("/0/status/connected"), Some(&json!(false)));
    let output = std::process::Command::new(exe)
        .arg(runtime)
        .arg("complete")
        .env("CRABFORGE_SUBSCRIPTION_DIRECTORY", root.join("unused"))
        .output()?;
    let head: Value = nextjson::from_str(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .next()
            .unwrap_or_default(),
    )
    .map_err(anyhow::Error::msg)?;
    assert_eq!(head["status"], json!(403));
    assert!(!root.join("unused").exists());
    Ok(())
}

pub(super) fn adapter() -> Result<()> {
    let mut stdout = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let req: Value = nextjson::from_str(&line?).map_err(anyhow::Error::msg)?;
        let result = match req["method"].as_str().unwrap() {
            "initialize" => {
                assert_eq!(req.pointer("/params/clientCapabilities"), Some(&json!({})));
                let version = if fs::exists("legacy-acp")? {
                    "v1.5.30+win64"
                } else {
                    "1.5.30"
                };
                json!({"protocolVersion":1,"agentInfo":{"version":version},"agentCapabilities":{"auth":{"logout":{}}},"authMethods":[{"id":"oauth-personal"}]})
            }
            "session/new" if fs::exists("signed-out")? => {
                writeln!(
                    stdout,
                    "{}",
                    json!({"jsonrpc":"2.0","id":req["id"],"error":{"code":-32000,"message":"Sign in required"}})
                )?;
                stdout.flush()?;
                continue;
            }
            "session/new" => {
                json!({"sessionId":"s1","configOptions":[{"category":"model","id":"selector","type":"select","options":[{"group":"Models","options":[
                {"value":"flash-extra-low","name":"Flash (Low)"},{"value":"flash-low","name":"Flash (Medium)"},{"value":"other"}]}]}]})
            }
            "session/close" if !fs::exists("legacy-acp")? => json!({}),
            "logout" => {
                assert_eq!(req.get("params"), Some(&json!({})));
                fs::write("signed-out", "")?;
                json!({})
            }
            other => {
                fs::write("unexpected", other)?;
                anyhow::bail!("unexpected ACP call {other}")
            }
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
    fs::create_dir_all(&workspace)?;
    fs::write(workspace.join("legacy-acp"), "")?;
    let models = antigravity_subscription::models(root, false).await?;
    catalog::sync_subscription_models(root, config::AccountSubscription::Antigravity, models)?;
    check_routes(root, "antigravity-subscription").await?;
    antigravity_subscription::logout(root).await?;
    let error = antigravity_subscription::models(root, false)
        .await
        .err()
        .unwrap();
    assert!(error.to_string().contains("signed out"));
    assert!(
        !root
            .join("antigravity-subscription/workspace/unexpected")
            .exists()
    );
    Ok(())
}

async fn check_routes(root: &Path, provider: &str) -> Result<()> {
    let mut codex = catalog::ModelCatalog::default();
    codex.models.push("owner-model".into());
    catalog::sync_subscription_models(root, config::AccountSubscription::Codex, codex)?;
    let mut cfg =
        config::load(root)?.renamed_model_id(&format!("{provider}/flash"), Some("daily"))?;
    let daily = format!("{provider}/daily");
    let old = format!("{provider}/flash-low");
    let owner_model = format!(
        "{}/owner-model",
        cfg.providers
            .iter()
            .find(|p| p.codex_subscription)
            .unwrap()
            .id
    );
    cfg.listen = "127.0.0.1:0".parse()?;
    cfg.groups.insert(
        "archive".into(),
        vec![daily.clone(), format!("{provider}/other")],
    );
    cfg.groups
        .insert("nested".into(), vec!["group/archive".into()]);
    cfg.groups
        .insert("personal".into(), vec![owner_model.clone(), daily.clone()]);
    cfg.groups
        .insert("inherited".into(), vec!["group/personal".into()]);
    cfg.providers.push(
        nextjson::from_value(
            json!({"id":"shared","models":["public"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}),
        )
        .map_err(anyhow::Error::msg)?,
    );
    cfg.groups.insert(
        "both".into(),
        vec!["group/inherited".into(), "shared/public".into()],
    );
    cfg.providers.last_mut().unwrap().fallback = vec![
        owner_model.clone(),
        "group/both".into(),
        "owner-model".into(),
        "auto/owner-model".into(),
        "old-account/owner-model".into(),
        "group/former-mixed".into(),
    ];
    let owner_id = owner_model.split_once('/').unwrap().0;
    cfg.former_providers
        .insert("old-account".into(), owner_id.into());
    cfg.former_groups
        .insert("former-mixed".into(), "both".into());
    cfg.groups
        .insert("discovered".into(), vec!["shared/public".into()]);
    cfg.set_member_patterns("discovered", vec!["re:.*/owner-model".into()])?;
    cfg.groups
        .insert("uses-discovered".into(), vec!["group/discovered".into()]);
    cfg.providers.insert(
        0,
        nextjson::from_value(
            json!({"id":"second","models":["public"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}),
        )
        .map_err(anyhow::Error::msg)?,
    );
    for name in ["first-shared", "second-shared", "judged", "backup-judged"] {
        cfg.groups.insert(name.into(), vec!["shared/public".into()]);
    }
    cfg.group_classifiers.insert(
        "backup-judged".into(),
        config::Classifiers {
            classifier: "shared/public".into(),
            classifier_more: vec!["old-account/owner-model".into()],
            ..Default::default()
        },
    );
    cfg.group_classifiers.insert(
        "judged".into(),
        config::Classifiers {
            classifier: "group/inherited".into(),
            ..Default::default()
        },
    );
    cfg.group_display_order = ["first-shared", "both", "second-shared"]
        .map(str::to_owned)
        .to_vec();
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    let menu = AgentCatalog::new(&cfg, &cfg.resolved_groups(), "agy")?;
    assert!(menu.protocols.contains_key(&owner_model));
    let owner = config::token(root)?;
    let named = keys::manage(root, "add", "", "Team", vec![], vec![])?;
    let team = named["key"].as_str().unwrap();
    let issuer = named["id"].as_str().unwrap();
    keys::manage(root, "issuer", issuer, "on", vec![], vec![])?;
    keys::manage(root, "admin", issuer, "local", vec![], vec![])?;
    for grant in [
        &*owner_model,
        "chatgpt-subscription/*",
        &*daily,
        "group/inherited",
        "group/archive",
    ] {
        assert!(keys::manage(root, "add", "", "private", vec![grant.into()], vec![]).is_err());
        assert!(
            keys::issue(
                root,
                Some(issuer),
                keys::Issue {
                    ttl: "1h".into(),
                    models: vec![grant.into()],
                    ..Default::default()
                }
            )
            .is_err()
        );
    }
    keys::manage(root, "add", "", "Shared", vec!["group/both".into()], vec![])?;
    let temporary = keys::issue(
        root,
        Some(issuer),
        keys::Issue {
            ttl: "1h".into(),
            ..Default::default()
        },
    )?;
    for id in [issuer, temporary["id"].as_str().unwrap()] {
        for target in [&*owner_model, "group/inherited", &*daily] {
            assert!(
                keys::manage(
                    root,
                    "aliases",
                    id,
                    &json!({"borrowed":target}).to_string(),
                    vec![],
                    vec![]
                )
                .is_err()
            );
        }
    }
    let svc = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    for endpoint in [
        "providers",
        "accounts",
        "login/usage?kept=1",
        "gateway-keys/models",
        "routing-groups",
        "routing-templates",
    ] {
        let response = client
            .get(format!("http://{}/v1/crabforge/admin/{endpoint}", svc.addr))
            .bearer_auth(team)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        assert!(
            !response.contains(provider)
                && !response.contains("owner-model")
                && !response.contains("chatgpt-subscription"),
            "{response}"
        );
        if endpoint == "gateway-keys/models" {
            assert!(
                response.contains("group/both")
                    && !response.contains("group/inherited")
                    && !response.contains("group/nested"),
                "{response}"
            );
        }
        if endpoint == "routing-groups" {
            assert!(
                response.contains("first-shared")
                    && !response.contains("both")
                    && !response.contains("discovered")
                    && !response.contains("judged")
                    && !response.contains("inherited"),
                "{response}"
            );
        }
        if endpoint == "providers" {
            assert!(
                !response.contains("former-mixed") && !response.contains("old-account"),
                "{response}"
            );
        }
    }
    let admin = format!("http://{}/v1/crabforge/admin", svc.addr);
    let change = |route: &str, data: Value| {
        client
            .post(format!("{admin}/{route}"))
            .bearer_auth(team)
            .body(data.to_string())
            .send()
    };
    let saved = config::snapshot(root)?;
    for id in [
        "archive",
        "group%2Finherited",
        "both",
        "judged",
        "backup-judged",
        "group%2Fformer-mixed",
        "discovered",
        "uses-discovered",
    ] {
        assert_eq!(
            client
                .get(format!("{admin}/routing-groups/{id}"))
                .bearer_auth(team)
                .send()
                .await?
                .status()
                .as_u16(),
            404
        );
    }
    for (route, body) in [
        ("provider/arrange", json!({"ids":[provider]})),
        ("provider/route", json!({"id":"shared","fallback":[]})),
        (
            "provider/route",
            json!({"id":"second","fallback":["auto/owner-model"]}),
        ),
        (
            "provider/route",
            json!({"id":"second","fallback":["old-account/owner-model"]}),
        ),
        (
            "provider/route",
            json!({"id":"second","fallback":["group/former-mixed"]}),
        ),
        (
            "provider/route",
            json!({"id":"second","fallback":["owner-model"]}),
        ),
        (
            "provider/save",
            json!({"id":"second","fallback":["group/both"]}),
        ),
        ("routing-groups/share", json!({"id":"group/both"})),
        ("routing-groups/share", json!({"id":"group/former-mixed"})),
        (
            "routing-groups/copy",
            json!({"id":"uses-discovered","name":"also-private"}),
        ),
        (
            "routing-groups/create",
            json!({"id":"derived","members":["shared/public"],"match":["*/owner-model"]}),
        ),
        (
            "routing-groups/update",
            json!({"id":"second-shared","classifier":"shared/public","classifierMore":["old-account/owner-model"]}),
        ),
        (
            "routing-groups/delete",
            json!({"ids":["first-shared","personal"]}),
        ),
        ("routing-groups/arrange", json!({"ids":["both"]})),
        (
            "routing-groups/switch",
            json!({"id":"inherited","on":false}),
        ),
        (
            "routing-groups/save",
            json!({"from":"both","id":"public-copy"}),
        ),
        (
            "routing-groups/create",
            json!({"id":"borrow","members":["shared/public",owner_model]}),
        ),
        (
            "routing-groups/update",
            json!({"id":"first-shared","classifier":"group/both"}),
        ),
        (
            "routing-groups/import",
            json!({"text":cfg.share_group("both")?}),
        ),
    ] {
        assert_eq!(change(route, body).await?.status().as_u16(), 400, "{route}");
        assert_eq!(config::snapshot(root)?, saved, "{route}");
    }
    let order = change("routing-groups/arrange", json!({"ids":["second-shared"]}))
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(
        !order.contains("both") && !order.contains("inherited"),
        "{order}"
    );
    assert_eq!(
        &config::load(root)?.group_display_order[..3],
        ["second-shared", "both", "first-shared"]
    );
    change("provider/arrange", json!({"ids":["shared"]}))
        .await?
        .error_for_status()?;
    let updated = config::load(root)?;
    assert_eq!(updated.providers[0].id, "shared");
    for (original, current) in cfg.providers.iter().zip(&updated.providers) {
        if original.id != "second" && original.id != "shared" {
            assert_eq!(original.id, current.id);
        }
    }
    let template = change("routing-groups/template", json!({"kind":"even"}))
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(
        !template.contains("owner-model") && template.contains("shared/public"),
        "{template}"
    );
    assert!(
        config::load(root)?.groups["spread-evenly"]
            .iter()
            .all(|m| m.ends_with("/public"))
    );
    for key in [&*owner, team, temporary["key"].as_str().unwrap()] {
        let listing = client
            .get(format!("http://{}/v1/models", svc.addr))
            .bearer_auth(key)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        assert_eq!(listing.contains("owner-model"), key == owner, "{listing}");
        assert!(
            listing.contains("shared/public") && listing.contains("group/both"),
            "{listing}"
        );
        assert_eq!(
            listing.contains("group/inherited"),
            key == owner,
            "{listing}"
        );
        if key != owner {
            let status = client
                .get(format!("http://{}/v1/crabforge/limit", svc.addr))
                .bearer_auth(key)
                .send()
                .await?
                .error_for_status()?
                .text()
                .await?;
            assert!(
                status.contains("shared/public")
                    && !status.contains("owner-model")
                    && !status.contains("group/personal"),
                "{status}"
            );
            for id in [
                &*owner_model,
                "owner-model",
                "group/personal",
                "group/inherited",
            ] {
                let response = client
                    .post(format!("http://{}/v1/chat/completions", svc.addr))
                    .bearer_auth(key)
                    .body(
                        json!({"model":id,"messages":[{"role":"user","content":"test"}]})
                            .to_string(),
                    )
                    .send()
                    .await?;
                assert!(
                    response.status().is_client_error(),
                    "{id} {}",
                    response.status()
                );
            }
        }
        assert_eq!(
            listing.contains("group/personal"),
            key == owner,
            "{listing}"
        );
        for id in [
            &*daily,
            &*old,
            "daily",
            "daily:low",
            "group/archive",
            "group/nested",
        ] {
            assert!(!menu.protocols.contains_key(id), "{id}");
            assert!(!listing.contains(id), "{listing}");
            let response = client
                .post(format!("http://{}/v1/chat/completions", svc.addr))
                .bearer_auth(key)
                .body(json!({"model":id,"messages":[{"role":"user","content":"test"}]}).to_string())
                .send()
                .await?;
            ensure!(
                response.status().is_client_error(),
                "{id} {}",
                response.status()
            );
        }
    }
    assert!(svc.attempts().1.is_empty());
    svc.stop().await;
    Ok(())
}
