use anyhow::{Result, ensure};
use crabforge_core::{config, service::Service, subscription_plugins};
use nextjson::{Value, json};
use std::{
    env, fs,
    io::{Read, Write},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[path = "subscription_pool/antigravity.rs"]
mod antigravity;
#[path = "subscription_pool/codex.rs"]
mod codex;
#[path = "subscription_pool/zig.rs"]
mod zig;

fn main() -> Result<()> {
    match env::args().nth(1).as_deref() {
        Some("app-server") => return codex::app_server(),
        Some("login") if env::args().nth(2).as_deref() == Some("status") => {
            match fs::read_to_string("fixture-login").as_deref() {
                Ok("oversized") => println!("{}", "x".repeat(64 * 1024)),
                Ok("ambiguous") => {
                    println!("Logged in using ChatGPT");
                    eprintln!("Logged in using an API key");
                    return Ok(());
                }
                Ok("unknown") => return Ok(()),
                _ => (),
            }
            eprintln!("Logged in using ChatGPT");
            return Ok(());
        }
        Some("--codex-check")
            if env::var_os("CRABFORGE_CODEX").as_deref()
                == Some(env::current_exe()?.as_os_str()) =>
        {
            return tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(codex::exercise());
        }
        Some("--adapter") => return adapter(),
        #[cfg(windows)]
        Some("--long-plugin-path") => {
            return tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(long_plugin_path());
        }
        Some("--selectors") => return antigravity::plugin(),
        Some("--zig-subscriptions-check") => {
            let dir = env::args_os()
                .nth(2)
                .expect("provide the staged plugin directory");
            return zig::check(std::path::Path::new(&dir));
        }
        Some("--acp" | "--permission-mode") => return zig::runtime(),
        Some("acp") if env::args().any(|s| s == "--agent-engine=v3") => return zig::runtime(),
        Some("acp") => return antigravity::adapter(),
        Some("usage") if env::args().nth(2).as_deref() == Some("--json") => {
            println!(
                "{}",
                json!({"groups":[{"displayName":"Flash","buckets":[{"id":"hour","remainingFraction":0.75}]}]})
            );
            return Ok(());
        }
        Some("--zig-acp-check") => {
            let exe = env::args_os()
                .nth(2)
                .expect("provide the built Antigravity plugin path");
            return tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(antigravity::bundled(std::path::Path::new(&exe)));
        }
        Some("--acp-check")
            if env::var_os("CRABFORGE_AGY").as_deref() == Some(env::current_exe()?.as_os_str()) =>
        {
            return tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(async {
                    antigravity::exercise().await?;
                    antigravity::plugin_checks().await
                });
        }
        _ => (),
    }
    let exe = env::current_exe()?;
    if env::args().nth(1).as_deref() != Some("--acp-check") {
        let local_codex = tempfile::tempdir()?;
        ensure!(
            std::process::Command::new(&exe)
                .arg("--codex-check")
                .env("CODEX_HOME", local_codex.path())
                .env("CRABFORGE_CODEX", &exe)
                .env("OPENAI_API_KEY", "fixture-key-must-stay-in-parent")
                .env("OPENAI_BASE_URL", "http://127.0.0.1:1/")
                .status()?
                .success(),
            "Codex checks failed"
        );
        if env::args().nth(1).as_deref() == Some("--codex-check") {
            return Ok(());
        }
    }
    ensure!(
        std::process::Command::new(&exe)
            .arg("--acp-check")
            .env("CRABFORGE_AGY", &exe)
            .status()?
            .success(),
        "ACP checks failed"
    );
    if env::args().nth(1).as_deref() == Some("--acp-check") {
        return Ok(());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    // Keep the large independent test futures off the Windows main stack.
    #[cfg(windows)]
    runtime.block_on(Box::pin(long_plugin_path()))?;
    runtime.block_on(Box::pin(hosted_search()))?;
    let pool = tempfile::tempdir()?;
    runtime.block_on(Box::pin(exercise(pool.path())))?;
    runtime.block_on(Box::pin(exercise_limits(pool.path())))?;
    println!("Native subscription pool checks passed");
    Ok(())
}

fn adapter() -> Result<()> {
    let id = env::var("CRABFORGE_SUBSCRIPTION_ACCOUNT")?;
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let request: Value = nextjson::from_str(&input).map_err(anyhow::Error::msg)?;
    let operation = env::args().next_back().unwrap();
    writeln!(
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("operations")?,
        "{operation}"
    )?;
    match operation.as_str() {
        "login" | "logout" => {
            if fs::exists("failed-login")? {
                println!("{}", json!({"version":1,"status":503}));
                return Ok(());
            }
            println!("{}", json!({"version":1,"status":200}));
            println!("{{}}");
        }
        "inspect" => {
            assert_eq!(request, json!({}));
            if fs::exists("inspection-unavailable")? {
                println!("{}", json!({"version":1,"status":503}));
                return Ok(());
            }
            if fs::exists("delay-inspection")? {
                fs::write("inspecting", "")?;
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                while fs::exists("delay-inspection")? && std::time::Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            // All profiles of both plugins share these four cross-process slots.
            let slot = (0..4)
                .map(|n| format!("../../slot-{n}"))
                .find(|path| fs::File::create_new(path).is_ok());
            let Some(slot) = slot else {
                fs::write("../../overflow", &id)?;
                anyhow::bail!("too many inspections");
            };
            std::thread::sleep(Duration::from_millis(60));
            fs::remove_file(slot)?;
            let (remaining, hours) = match id.as_str() {
                "early" => (20, 2),
                // Keep this below the 90% pace tie band even when profile
                // inspections finish on opposite sides of a second boundary.
                "full" => (90, 12),
                "fast" => (70, 4),
                _ => (0, 1),
            };
            let reset = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() + hours * 3600;
            let tiers = if fs::exists("withdraw-tiers")? {
                json!([])
            } else if fs::exists("ultra-only")? {
                json!(["ultrafast"])
            } else if id == "early" {
                json!(["priority", "ultrafast"])
            } else {
                json!(["priority"])
            };
            println!("{}", json!({"version":1,"status":200}));
            println!(
                "{}",
                json!({"connected":true,"models":["m","n"],"serviceTiers":{"n":tiers},"rates":{"m":{"rate":0.03,"rateWas":0.29},"n":{"rate":if id == "full" {0.0} else {1.0}}},"plan":if id == "full" {"Free plan"} else {"Pro"},"quotas":[
                {"id":"weekly","remaining_percent":remaining,"reset_at":reset}]})
            );
        }
        "complete" => {
            if let Some(tier) = request.get("service_tier") {
                ensure!(
                    !fs::exists("withdraw-tiers")?,
                    "account no longer offers Fast"
                );
                ensure!(
                    tier == &json!("priority") && !fs::exists("ultra-only")?
                        || id == "early" && tier == &json!("ultrafast"),
                    "unsupported account tier"
                );
            }
            ensure!(
                matches!(request["model"].as_str(), Some("m" | "n")),
                "unexpected adapter model"
            );
            if let Some((_, tail)) = request
                .pointer("/messages/0/content")
                .and_then(Value::as_str)
                .and_then(|text| text.split_once("CRABFORGE_CALL_"))
            {
                assert!(request.get("service_tier").is_none());
                assert_eq!(request["stream"], json!(false));
                let name = if fs::exists("bad-tool")? {
                    "unknown"
                } else {
                    "lookup"
                };
                let calls = json!({"calls":[{"name":name,"arguments":{"query":"test"}}]});
                let text = format!("CRABFORGE_CALL_{}\n{calls}", &tail[..32]);
                println!(
                    "{}",
                    json!({"version":1,"status":200,"sent_model":"m-variant"})
                );
                println!(
                    "{}",
                    json!({"model":"m-variant","choices":[{"message":{"role":"assistant","content":text},"finish_reason":"stop"}],
                    "usage":{"prompt_tokens":39,"completion_tokens":11,"credit":0.015}})
                );
                return Ok(());
            }
            if fs::exists("hold")? {
                fs::write("started", "")?;
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                while fs::exists("hold")? && std::time::Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            if let Some(options) = request.get("web_search_options") {
                ensure!(matches!(
                    options["search_context_size"].as_str(),
                    Some("low" | "medium")
                ));
                ensure!(request.get("tools").is_none());
                println!("{}", json!({"version":1,"status":200}));
                println!(
                    "{}",
                    json!({"choices":[{"finish_reason":"stop","message":{
                    "role":"assistant","content":"Results","annotations":[
                        {"type":"url_citation","url_citation":{"url":"https://docs.example.org/guide","title":"Guide","start_index":0,"end_index":7}},
                        {"type":"url_citation","url_citation":{"url":"https://other.test/page","title":"Other","start_index":0,"end_index":7}}
                    ]}}],"usage":{"prompt_tokens":10,"completion_tokens":2,"credit":0.03}})
                );
            } else if request
                .pointer("/tools/0/function/name")
                .and_then(Value::as_str)
                == Some("crabforge_web_search")
            {
                let last = request["messages"].as_array().unwrap().last().unwrap();
                let (message, reason) = if last["role"] == json!("tool") {
                    assert_eq!(last["tool_call_id"], json!("guide_lookup"));
                    let text = last["content"].as_str().unwrap();
                    assert!(
                        text.contains("docs.example.org/guide")
                            && !text.contains("other.test")
                            && !text.contains("Results")
                    );
                    (
                        json!({"role":"assistant","content":"Checked the guide"}),
                        "stop",
                    )
                } else {
                    assert_eq!(
                        request.pointer("/tool_choice/function/name"),
                        Some(&json!("crabforge_web_search"))
                    );
                    let args = json!({"query":"guide"}).to_string();
                    (
                        json!({"role":"assistant","tool_calls":[{"id":"guide_lookup","type":"function","function":{"name":"crabforge_web_search","arguments":args}}]}),
                        "tool_calls",
                    )
                };
                println!("{}", json!({"version":1,"status":200}));
                println!(
                    "{}",
                    json!({"choices":[{"message":message,"finish_reason":reason}],"usage":{"prompt_tokens":5,"completion_tokens":3}})
                );
            } else if request.get("stream").and_then(Value::as_bool) == Some(true) {
                println!(
                    "{}",
                    json!({"version":1,"status":200,"sent_model":"n-high"})
                );
                println!("data: {}\n", json!({"choices":[{"delta":{"content":id}}]}));
                std::io::stdout().flush()?;
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                while fs::exists("hold-stream")? && std::time::Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
                std::thread::sleep(Duration::from_millis(if id == "full" { 220 } else { 20 }));
                if fs::exists("stream-error")? {
                    println!("data: {}\n", json!({"error":{"message":"interrupted"}}));
                } else {
                    println!(
                        "data: {}\n",
                        json!({"choices":[{"delta":{},"finish_reason":"stop"}]})
                    );
                    println!(
                        "data: {}\n",
                        json!({"usage":{"completion_tokens":101,"credit":0.03917757782857143}})
                    );
                }
                println!("data: [DONE]\n");
            } else if id == "early" && fs::exists("reject-briefly")? {
                println!(
                    "{}",
                    json!({"version":1,"status":429,"retry_after":1,"retryable":false})
                );
            } else if id == "early" && fs::exists("reject")? {
                println!(
                    "{}",
                    json!({"version":1,"status":429,"retry_after":3600,"retryable":false})
                );
            } else {
                println!(
                    "{}",
                    json!({"version":1,"status":200,"sent_model":request["model"]})
                );
                let input = if fs::exists("cached")? { 2048 } else { 20 };
                println!(
                    "{}",
                    json!({"choices":[{"message":{"role":"assistant","content":id},"finish_reason":"stop"}],
                           "usage":{"prompt_tokens":input,"completion_tokens":4,"credit":0.01}})
                );
            }
        }
        _ => anyhow::bail!("unexpected operation"),
    }
    Ok(())
}

#[cfg(windows)]
async fn long_plugin_path() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut install = root.join("native-plugins");
    while install.as_os_str().len() < 270 {
        install.push("long plugin directory");
    }
    fs::create_dir_all(&install)?;
    let exe = install.join("adapter.exe");
    fs::copy(env::current_exe()?, &exe)?;
    let manifest = root.join("adapter.json");
    fs::write(
        &manifest,
        json!({"version":1,"command":[exe.to_string_lossy(),"--adapter"],"accounts":[{"id":"full"}]}).to_string(),
    )?;
    subscription_plugins::register(root, "nested", &manifest)?;
    let accounts = subscription_plugins::accounts(root, "nested").await?;
    ensure!(
        accounts.pointer("/0/status/connected") == Some(&json!(true)),
        "{accounts}"
    );
    Ok(())
}

async fn hosted_search() -> Result<()> {
    use crabforge_core::gateway::{keys, search_providers};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let manifest = root.join("adapter.json");
    let register = |plugin: &str, enabled: bool, text: bool| -> Result<()> {
        fs::write(
            &manifest,
            json!({"version":1,"command":[env::current_exe()?.to_string_lossy(),"--adapter"],
            "searches":enabled,"text_prompt":text,"accounts":[{"id":"full"}]})
            .to_string(),
        )?;
        subscription_plugins::register(root, plugin, &manifest)
    };
    assert!(register("antigravity-plugin", true, false).is_err());
    assert!(register("research", true, true).is_err());
    register("research", true, false)?;
    crabforge_core::catalog::refresh_provider(root, "research").await?;
    let mut cfg = config::load(root)?;
    assert!(cfg.providers[0].searches);
    cfg.listen = "127.0.0.1:0".parse()?;
    cfg.search_all = true;
    cfg.web_search = "auto".into();
    cfg.groups
        .insert("references".into(), vec!["research/m".into()]);
    let save = |cfg: &config::Config| config::save(root, &config::snapshot(root)?, &cfg.to_json()?);
    save(&cfg)?;
    assert_eq!(search_providers(&cfg), ["research"]);
    let gateway = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let token = config::token(root)?;
    let call = |key: &str, path: &str, body: Value| {
        client
            .post(format!("http://{}/v1/{path}", gateway.addr))
            .bearer_auth(key)
            .body(body.to_string())
            .send()
    };
    let search = |key: &str| {
        call(
            key,
            "alpha/search",
            json!({"model":"research/n","commands":{"search_query":[{"q":"guide","domains":["docs.example.org"]}]}}),
        )
    };
    let profile = root.join("subscription-accounts/research/full");
    let count = || {
        fs::read_to_string(profile.join("operations"))
            .unwrap_or_default()
            .matches("complete")
            .count()
    };
    assert!(
        search(&token)
            .await?
            .text()
            .await?
            .contains("No authorized")
    );
    let limited = keys::manage(
        root,
        "add",
        "",
        "Limited",
        vec!["research/n".into()],
        vec![],
    )?;
    cfg.web_search = "research/m".into();
    save(&cfg)?;
    assert!(
        search(limited["key"].as_str().unwrap())
            .await?
            .text()
            .await?
            .contains("No authorized")
    );
    assert_eq!(count(), 0);
    for (i, choice) in ["research/m", "provider:research", "group/references"]
        .into_iter()
        .enumerate()
    {
        cfg.web_search = choice.into();
        save(&cfg)?;
        let text = search(&token).await?.error_for_status()?.text().await?;
        assert!(
            text.contains("docs.example.org/guide")
                && !text.contains("other.test")
                && !text.contains("Results"),
            "{choice}: {text}"
        );
        assert_eq!(count(), i + 1);
        let attempt = &gateway.attempts().1[0];
        assert_eq!(attempt.account.as_deref(), Some("full"));
        assert_eq!(attempt.credits, Some(0.03));
    }
    // The same plugin acts as the model and as an explicitly selected backend.
    // A managed turn needs three exchanges, including a private continuation.
    let managed = call(&token,"responses",json!({
        "model":"research/m", "input":"guide", "include":["web_search_call.action.sources"],
        "tool_choice":{"type":"web_search"},
        "tools":[{"type":"web_search","search_context_size":"low","filters":{"allowed_domains":["docs.example.org"]}}]
    })).await?.error_for_status()?.text().await?;
    assert!(
        managed.contains("Checked the guide")
            && managed.contains("docs.example.org/guide")
            && !managed.contains("other.test")
            && !managed.contains("crabforge_web_search"),
        "{managed}"
    );
    assert_eq!(count(), 6);
    cfg.search_all = false;
    save(&cfg)?;
    let direct = || {
        call(
            &token,
            "responses",
            json!({"model":"research/m","input":"guide","tools":[{"type":"web_search","search_context_size":"low"}]}),
        )
    };
    let direct_text = direct().await?.error_for_status()?.text().await?;
    assert!(
        direct_text.contains("docs.example.org/guide") && direct_text.contains("other.test/page"),
        "{direct_text}"
    );
    assert_eq!(count(), 7);
    fs::write(profile.join("hold"), "")?;
    let withdraw = async {
        tokio::time::timeout(Duration::from_secs(5), async {
            while !profile.join("started").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await?;
        register("research", false, false)?;
        fs::remove_file(profile.join("hold"))?;
        Ok::<_, anyhow::Error>(())
    };
    let (reply, revoked) = tokio::join!(search(&token), withdraw);
    revoked?;
    assert_eq!(reply?.status().as_u16(), 403);
    assert!(search_providers(&config::load(root)?).is_empty());
    assert_eq!(direct().await?.status().as_u16(), 400);
    assert_eq!(count(), 8);
    gateway.stop().await;
    Ok(())
}

async fn shared_window(
    root: &std::path::Path,
    addr: std::net::SocketAddr,
    client: &crabforge_test_support::Client,
) -> Result<()> {
    use crabforge_core::gateway::keys::{self, budget, manage};
    let issuer = manage(root, "add", "", "Window owner", vec![], vec![])?;
    let parent = issuer["id"].as_str().unwrap();
    manage(root, "issuer", parent, "on", vec![], vec![])?;
    let issued = keys::issue(
        root,
        Some(parent),
        keys::Issue {
            ttl: "10m".into(),
            ..Default::default()
        },
    )?;
    let child = issued["id"].as_str().unwrap();
    let cap = |id: &str, stop_at| {
        budget::edit(
            root,
            id,
            "account",
            budget::Options {
                account: Some("primary/full".into()),
                window: Some("weekly".into()),
                stop_at: Some(stop_at),
                ..Default::default()
            },
        )
    };
    cap(parent, 30.)?;
    cap(child, 20.)?;
    let status = async || -> Result<Value> {
        let response = client
            .get(format!("http://{addr}/v1/crabforge/limit"))
            .bearer_auth(issued["key"].as_str().unwrap())
            .send()
            .await?
            .error_for_status()?;
        let data: Value =
            nextjson::from_slice(&response.bytes().await?).map_err(anyhow::Error::msg)?;
        assert!(!data.to_string().contains("primary/full"));
        Ok(data)
    };
    // Both requests arrive during a cold inspection. Every owner must see the
    // same snapshot even if another request acquired the adapter lock first.
    let (one, two) = tokio::try_join!(status(), status())?;
    for data in [one, two] {
        let limits = data["limits"].as_array().unwrap();
        assert_eq!(limits.len(), 2);
        assert!(
            limits
                .iter()
                .all(|l| l["spent"] == json!(false) && !l["resetsAt"].is_null())
        );
        assert_eq!(limits[0]["resetsAt"], limits[1]["resetsAt"]);
    }
    cap(parent, 10.)?;
    let data = status().await?;
    assert_eq!(data["limits"][0]["spent"], json!(false));
    assert_eq!(data["limits"][1]["spent"], json!(true));
    assert_eq!(data["limit"]["spent"], json!(true));
    for id in [child, parent] {
        manage(root, "remove", id, "", vec![], vec![])?;
    }
    Ok(())
}

async fn revoke_during_directory_read(
    root: &std::path::Path,
    addr: std::net::SocketAddr,
    client: &crabforge_test_support::Client,
) -> Result<()> {
    use crabforge_core::gateway::keys::manage;
    for (account, path, grant, value, revoke) in [
        ("fast", "quotas", "quotas-on", "", "quotas-off"),
        ("empty", "admin/login/usage", "admin", "local", "admin"),
    ] {
        let dir = root.join("subscription-accounts/secondary").join(account);
        let key = manage(
            root,
            "add",
            "",
            "Reader",
            vec![],
            vec![format!("secondary/{account}")],
        )?;
        let id = key["id"].as_str().unwrap();
        manage(root, grant, id, value, vec![], vec![])?;
        fs::write(dir.join("delay-inspection"), "")?;
        let read = tokio::spawn(
            client
                .get(format!(
                    "http://{addr}/v1/crabforge/{path}?provider=secondary"
                ))
                .bearer_auth(key["key"].as_str().unwrap())
                .send(),
        );
        tokio::time::timeout(Duration::from_secs(5), async {
            while !dir.join("inspecting").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await?;
        manage(root, revoke, id, "off", vec![], vec![])?;
        fs::remove_file(dir.join("delay-inspection"))?;
        let response = read.await??;
        assert_eq!(response.status().as_u16(), 403);
        assert!(!response.text().await?.contains("weekly"));
        manage(root, "remove", id, "", vec![], vec![])?;
    }
    Ok(())
}

async fn exercise(root: &std::path::Path) -> Result<()> {
    let register = |plugin: &str, ids: &[&str]| -> Result<()> {
        let manifest = root.join("manifest.json");
        let accounts = ids.iter().map(|id| json!({"id":id})).collect::<Vec<_>>();
        fs::write(
            &manifest,
            json!({"version":1,"command":[env::current_exe()?.to_string_lossy(),"--adapter"],
            "session_affinity":true,"accounts":accounts})
            .to_string(),
        )?;
        subscription_plugins::register(root, plugin, &manifest)
    };
    register("primary", &["full", "early", "empty", "zero"])?;
    register("secondary", &["fast", "off", "none", "empty"])?;
    let overview = crabforge_core::usage::overview(root).await?;
    assert_eq!(overview.as_array().unwrap().len(), 2);
    for (i, plugin) in ["primary", "secondary"].iter().enumerate() {
        assert_eq!(overview[i]["plugin"].as_str(), Some(*plugin));
        let rows = overview[i]["accounts"].as_array().unwrap();
        assert_eq!(rows.len(), 4);
        ensure!(rows.iter().all(|row| row["error"].is_null()), "{rows:?}");
    }
    assert!(!root.join("subscription-accounts/overflow").exists());
    let providers = ["primary", "secondary"].map(|id| {
        json!({"id":id,"subscription_plugin":id,"models":["m","n"],
        "model_directory":{"fetched_at":1,"available":["m","n"],"service_tiers":{"n":[{"id":"priority"},{"id":"ultrafast"}]}}})
    });
    let cfg = json!({"listen":"127.0.0.1:0","providers":providers,"usage_history":true,
        "groups":{"smart":["secondary/m","primary/m"],"usage":["secondary/m","primary/m"],
                  "pace":["primary/m","secondary/m"],"single":["primary/n"],
                  "trial":["secondary/n","primary/n"],"sequential":["primary/n","secondary/n"],
                  "nested":["secondary/n","group/single"],"pinned":["secondary/m","primary/m"],
                  "bound":["primary/n","secondary/n"],"drain":["primary/n","secondary/n"],
                  "ordered-pool":["primary/n","secondary/n"],"outer-drain":["group/ordered-pool"]},
        "group_affinity":{"bound":"strict"},
        "model_prices":{"primary/m":{"input":2,"output":5}},
        "group_picks":{"pinned":"secondary/m"},
        "group_quota":{"smart":"smart","usage":"usage","pace":"pace","single":"smart","nested":"smart","drain":"pace-drain","outer-drain":"pace-drain","trial":"expiring","sequential":"drain"}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let gateway = Service::start(root).await?;
    let client = crabforge_test_support::Client::default();
    let token = config::token(root)?;
    let directory = async |path: &str| -> Result<Value> {
        let result = client
            .get(format!("http://{}/v1/{path}", gateway.addr))
            .bearer_auth(&token)
            .send()
            .await?
            .error_for_status()?;
        assert_eq!(
            result.headers().get("cache-control").unwrap().to_str()?,
            "no-store"
        );
        nextjson::from_slice(&result.bytes().await?).map_err(anyhow::Error::msg)
    };
    let pinned = |model: &str, pin: &str, session: &str| {
        client
            .post(format!("http://{}/v1/chat/completions", gateway.addr))
            .bearer_auth(&token)
            .header("x-crabforge-session", session)
            .header("x-magpie-account", pin)
            .body(
                json!({"model":model,"messages":[{"role":"user","content":"pinned"}]}).to_string(),
            )
            .send()
    };
    let cold = directory("magpie/quotas?provider=primary&kept=1").await?;
    assert_eq!(cold.as_array().unwrap().len(), 4);
    assert!(cold[0].get("windows").is_none());
    shared_window(root, gateway.addr, &client).await?;
    revoke_during_directory_read(root, gateway.addr, &client).await?;
    let entries = directory("crabforge/accounts?models=full&provider=primary").await?;
    assert_eq!(entries[0]["pin"], json!("primary/full"));
    assert_eq!(entries[0]["models"][0]["id"], json!("primary/m"));
    assert_eq!(entries[0]["models"][0]["owned_by"], json!("primary"));
    assert_eq!(
        entries[0]["models"][0]["pricing"]["completion"],
        json!("0.000005")
    );
    assert!(!entries.to_string().contains("subscription-accounts"));
    let cached = directory("magpie/quotas?provider=primary&kept=1").await?;
    assert_eq!(cached[0]["windows"][0]["remaining"].as_f64(), Some(90.0));
    assert_eq!(cached[0]["pin"], entries[0]["pin"]);
    let send = |model: &str, session: &str| {
        client
            .post(format!("http://{}/v1/chat/completions", gateway.addr))
            .bearer_auth(&token)
            .header("x-crabforge-session", session)
            .body(json!({"model":model,"messages":[{"role":"user","content":"hello"}]}).to_string())
            .send()
    };
    for (mode, account) in [("smart", "early"), ("usage", "full"), ("pace", "fast")] {
        let reply = send(&format!("group/{mode}"), mode)
            .await?
            .error_for_status()?
            .text()
            .await?;
        assert!(
            reply.contains(&format!("\"content\":\"{account}\"")),
            "{mode}: {reply}"
        );
    }
    let profile = root.join("subscription-accounts/primary/early");
    let attempts = gateway.attempts().1;
    assert_eq!(
        attempts
            .iter()
            .map(|a| a.account.as_deref())
            .collect::<Vec<_>>(),
        [Some("fast"), Some("full"), Some("early")]
    );
    let usage = attempts.last().unwrap().tokens.unwrap();
    assert!(
        attempts
            .iter()
            .all(|a| a.sent_model.is_none() && a.credits == Some(0.01))
    );
    assert_eq!(
        (usage.input, usage.output, usage.estimated_usd),
        (Some(20), Some(4), Some(0.00006))
    );
    assert!(
        send("group/nested", "nested")
            .await?
            .text()
            .await?
            .contains("early")
    );
    assert!(
        send("group/pinned", "pinned")
            .await?
            .text()
            .await?
            .contains("fast")
    );
    assert_eq!(
        fs::read_to_string(profile.join("operations"))?
            .matches("inspect")
            .count(),
        2
    );
    assert!(
        pinned("group/usage", "primary%2Fearly", "manual")
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("early")
    );
    assert_eq!(
        pinned("group/usage", "primary/unlisted", "unknown")
            .await?
            .status()
            .as_u16(),
        403
    );
    assert_eq!(
        pinned("group/usage", "primary/empty", "depleted")
            .await?
            .status()
            .as_u16(),
        429
    );
    assert_eq!(
        pinned("primary/n", "secondary/fast", "wrong")
            .await?
            .status()
            .as_u16(),
        400
    );
    assert_eq!(
        pinned("group/usage", "empty", "ambiguous")
            .await?
            .status()
            .as_u16(),
        400
    );
    assert_eq!(
        pinned("group/usage", "unlisted", "missing")
            .await?
            .status()
            .as_u16(),
        400
    );
    assert_eq!(
        pinned("group/pinned", "early", "manual-pick")
            .await?
            .status()
            .as_u16(),
        400
    );
    assert!(
        pinned("group/usage", "early", "short-id")
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("early")
    );
    register("primary", &["early", "added", "full"])?;
    assert!(
        send("primary/m", "smart")
            .await?
            .text()
            .await?
            .contains("early")
    );
    fs::write(profile.join("reject"), "")?;
    let before = gateway.attempts().1.len();
    assert_eq!(send("group/smart", "smart").await?.status().as_u16(), 429);
    assert_eq!(gateway.attempts().1.len(), before + 1);
    fs::remove_file(profile.join("reject"))?;
    assert!(
        send("group/smart", "other")
            .await?
            .text()
            .await?
            .contains("fast")
    );
    register("primary", &["full", "early"])?;
    assert!(
        send("primary/m", "smart")
            .await?
            .text()
            .await?
            .contains("full")
    );
    assert!(
        send("group/single", "smart")
            .await?
            .text()
            .await?
            .contains("early")
    );
    let change = |id: &str, edits: Value| {
        subscription_plugins::update_account(
            root,
            "primary",
            id,
            nextjson::from_value(edits).unwrap(),
        )
    };
    change(
        "full",
        json!({"first":true,"session_policy":"off","routing":"usage"}),
    )?;
    assert!(
        send("primary/n", "fresh")
            .await?
            .text()
            .await?
            .contains("full")
    );
    change("full", json!({"session_policy":"strict"}))?;
    for (session, expected) in [("one", "full"), ("two", "early"), ("one", "full")] {
        let answer = send("primary/n", session)
            .await?
            .error_for_status()?
            .text()
            .await?;
        assert!(answer.contains(expected), "{session} received {answer}");
    }
    let file = root.join("subscription-plugins/primary.json");
    assert_eq!(
        pinned("primary/n", "early", "one").await?.status().as_u16(),
        503
    );
    let full = root.join("subscription-accounts/primary/full");
    fs::write(full.join("hold"), "")?;
    let first = send("primary/n", "concurrent");
    let competing = async {
        tokio::time::timeout(Duration::from_secs(5), async {
            while !full.join("started").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await?;
        let status = send("primary/n", "concurrent").await?.status().as_u16();
        fs::remove_file(full.join("hold"))?;
        Ok::<_, anyhow::Error>(status)
    };
    let (first, second) = tokio::join!(first, competing);
    assert_eq!(second?, 503);
    assert!(first?.error_for_status()?.text().await?.contains("full"));
    let before = fs::read(&file)?;
    assert!(change("full", json!({"max_used_percent":0})).is_err());
    assert_eq!(fs::read(&file)?, before);
    change("full", json!({"max_used_percent":10}))?;
    assert_eq!(send("primary/n", "one").await?.status().as_u16(), 429);
    change("full", json!({"window_caps":{"weekly":15,"5h":5}}))?;
    assert!(
        send("primary/n", "one")
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("full")
    );
    change("full", json!({"window_caps":{"weekly":null}}))?;
    assert_eq!(send("primary/n", "one").await?.status().as_u16(), 429);
    let saved: Value = nextjson::from_slice(&fs::read(&file)?).unwrap();
    assert_eq!(saved["accounts"][0]["window_caps"], json!({"5h":5}));
    assert!(
        send("primary/n", "other")
            .await?
            .text()
            .await?
            .contains("early")
    );
    change(
        "full",
        json!({"max_used_percent":100,"excluded_models":["n"]}),
    )?;
    assert_eq!(send("primary/n", "one").await?.status().as_u16(), 503);
    let listed = directory("magpie/accounts?provider=primary&models=1").await?;
    assert_eq!(listed[0]["models"], json!(["m"]));
    assert_eq!(
        pinned("primary/n", "full", "excluded")
            .await?
            .status()
            .as_u16(),
        403
    );
    assert!(
        send("primary/m", "one")
            .await?
            .text()
            .await?
            .contains("full")
    );
    let served = || directory("magpie/quotas?provider=primary&kept=1");
    let limited = crabforge_core::gateway::keys::manage(
        root,
        "add",
        "",
        "Scoped",
        vec!["group/usage".into()],
        vec!["primary/full".into()],
    )?;
    let scoped = || {
        client
            .post(format!("http://{}/v1/chat/completions", gateway.addr))
            .bearer_auth(limited["key"].as_str().unwrap())
            .body(r#"{"model":"group/usage","messages":[{"role":"user","content":"scoped"}]}"#)
            .send()
    };
    assert!(
        scoped()
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("full")
    );
    assert_eq!(served().await?[0]["last"], json!(true));
    use crabforge_core::gateway::keys::budget;
    let scoped_id = limited["id"].as_str().unwrap();
    let policy = |action: &str, pins: &[&str]| {
        crabforge_core::gateway::keys::manage(
            root,
            action,
            scoped_id,
            "Team",
            vec![],
            pins.iter().map(|s| (*s).into()).collect(),
        )
    };
    let quotas = async || -> Result<Value> {
        let data = client
            .get(format!("http://{}/v1/crabforge/quotas", gateway.addr))
            .bearer_auth(limited["key"].as_str().unwrap())
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        nextjson::from_slice(&data).map_err(anyhow::Error::msg)
    };
    assert!(quotas().await.is_err());
    policy("quotas-on", &[])?;
    policy("group-add", &["primary/full"])?;
    policy("accounts", &["@Team"])?;
    assert!(policy("group-remove", &[]).is_err());
    let rows = quotas().await?;
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["pin"], json!("primary/full"));
    policy("group-set", &["primary/early"])?;
    assert_eq!(quotas().await?[0]["pin"], json!("primary/early"));
    // The earlier rejection paused primary/early for model m. Changing a
    // group's membership must neither clear that pause nor use another login.
    assert_eq!(scoped().await?.status().as_u16(), 429);
    policy("group-set", &["secondary/fast"])?;
    assert_eq!(quotas().await?[0]["pin"], json!("secondary/fast"));
    assert!(
        scoped()
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("fast")
    );
    policy("accounts", &["!@Team", "primary/!early"])?;
    let rows = quotas().await?.to_string();
    assert!(
        rows.contains("primary/full")
            && !rows.contains("primary/early")
            && !rows.contains("secondary/fast")
    );
    assert!(policy("accounts", &["primary/early", "primary/!early"]).is_err());
    policy("accounts", &["primary/full"])?;
    policy("group-remove", &[])?;
    policy("quotas-off", &[])?;
    assert!(quotas().await.is_err());
    let cap = |stop_at| {
        budget::edit(
            root,
            scoped_id,
            "account",
            budget::Options {
                account: Some("primary/full".into()),
                window: Some("weekly".into()),
                stop_at: Some(stop_at),
                ..Default::default()
            },
        )
    };
    cap(10.)?;
    let stopped = scoped().await?;
    assert_eq!(stopped.status().as_u16(), 429);
    assert!(stopped.headers().contains_key("retry-after"));
    let status = client
        .get(format!("http://{}/v1/magpie/limit", gateway.addr))
        .bearer_auth(limited["key"].as_str().unwrap())
        .send()
        .await?
        .text()
        .await?;
    assert!(!status.contains("primary/full") && status.contains("\"spent\":true"));
    cap(30.)?;
    assert!(
        scoped()
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("full")
    );
    subscription_plugins::authorize(root, "primary", "full", true).await?;
    assert_eq!(scoped().await?.status().as_u16(), 403);
    assert!(cap(40.).is_err());
    assert!(served().await?[0].get("lastServedAt").is_none());
    // Neither the next turn nor a retry may migrate this binding to a new login.
    for _ in 0..2 {
        assert_eq!(send("primary/m", "one").await?.status().as_u16(), 503);
    }
    assert!(
        send("primary/m", "new-login")
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("full")
    );
    assert_eq!(served().await?[0]["last"], json!(true));
    fs::write(full.join("failed-login"), "")?;
    assert!(
        subscription_plugins::authorize(root, "primary", "full", true)
            .await
            .is_err()
    );
    assert_eq!(send("primary/m", "new-login").await?.status().as_u16(), 503);
    assert!(served().await?[0].get("lastServedAt").is_none());
    fs::remove_file(full.join("failed-login"))?;
    change(
        "full",
        json!({"enabled":false,"excluded_models":[],"session_policy":"auto"}),
    )?;
    assert_eq!(
        pinned("primary/n", "full", "disabled")
            .await?
            .status()
            .as_u16(),
        403
    );
    assert!(
        send("primary/n", "short")
            .await?
            .text()
            .await?
            .contains("early")
    );
    fs::write(profile.join("cached"), "")?;
    assert!(
        send("primary/n", "long")
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("early")
    );
    change("full", json!({"enabled":true}))?;
    assert!(
        send("primary/n", "long")
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("early")
    );
    assert!(
        send("primary/n", "short")
            .await?
            .text()
            .await?
            .contains("full")
    );
    change("full", json!({"session_policy":"off"}))?;
    assert!(
        send("group/bound", "account")
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("full")
    );
    subscription_plugins::authorize(root, "primary", "full", true).await?;
    let count = gateway.attempts().1.len();
    assert_eq!(send("group/bound", "account").await?.status().as_u16(), 503);
    assert_eq!(gateway.attempts().1.len(), count + 1);

    let answer = async |model: &str, expected: &str| -> Result<()> {
        let text = send(model, "routing")
            .await?
            .error_for_status()?
            .text()
            .await?;
        ensure!(
            text.contains(&format!("\"content\":\"{expected}\"")),
            "{model} expected {expected}, returned {text}"
        );
        Ok(())
    };
    let enable_fast = |enabled| {
        subscription_plugins::update_account(
            root,
            "secondary",
            "fast",
            nextjson::from_value(json!({"enabled":enabled,"session_policy":"off"})).unwrap(),
        )
    };
    let module = root.join("account-routing.mjs");
    fs::write(
        &module,
        r#"
        let turns=0, observed=false;
        export const strategies={pick(pool, seats) {
            if (seats.some(s=>s.resting)) {
                observed = seats.length===2 && seats.some(s=>s.resting && s.key==='primary@early') && seats.some(s=>!s.resting && s.key==='primary@full');
                return seats.map((_,i)=>i).sort((a,b)=>Number(seats[b].resting)-Number(seats[a].resting));
            }
            if (!observed) throw Error();
            if (pool !== 'primary' || !seats.every(s=>s.account && !s.resting && !('revision' in s)) || !seats.some(s=>s.known && s.soon[0]>1000000000000)) throw Error();
            const wanted = ++turns % 2 === 1 ? 'primary@early' : 'primary@full';
            return seats.map((_,i)=>i).sort((a,b)=>Number(seats[b].key===wanted)-Number(seats[a].key===wanted));
        }}"#,
    )?;
    crabforge_core::routing_plugins::install(root, "pool", &module, None)?;
    change("full", json!({"routing":"pool/pick"}))?;
    answer("primary/m", "full").await?;
    // The earlier refusal cooled only m. Both n accounts still participate
    // when the outer group weighs the provider and dispatches its choice.
    answer("group/smart", "fast").await?;
    answer("group/nested", "early").await?;
    assert!(
        pinned("primary/n", "early", "pin")
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("early")
    );
    answer("primary/n", "full").await?;
    answer("primary/n", "early").await?;
    change("full", json!({"routing":"default"}))?;
    answer("group/trial", "full").await?;
    answer("group/sequential", "full").await?;
    change("full", json!({"enabled":false}))?;
    answer("group/sequential", "early").await?;
    change("full", json!({"enabled":true}))?;
    answer("group/sequential", "early").await?;
    change("full", json!({"routing":"usage"}))?;
    answer("group/single", "full").await?;
    change("full", json!({"routing":"pace-drain"}))?;
    answer("group/outer-drain", "fast").await?;
    answer("group/drain", "fast").await?;
    enable_fast(false)?;
    answer("group/outer-drain", "early").await?;
    answer("group/drain", "early").await?;
    enable_fast(true)?;
    // Another member becomes eligible again, but cannot take over a healthy pick.
    answer("group/outer-drain", "early").await?;
    answer("group/drain", "early").await?;
    change("early", json!({"enabled":false}))?;
    answer("group/drain", "fast").await?;
    answer("primary/n", "full").await?;
    change("early", json!({"enabled":true}))?;
    answer("primary/n", "full").await?;
    pinned("primary/n", "early", "override")
        .await?
        .error_for_status()?
        .text()
        .await?;
    answer("primary/n", "full").await?;
    subscription_plugins::authorize(root, "primary", "full", true).await?;
    answer("primary/n", "early").await?;

    let stream = |pin: &str, session: &str| {
        client
        .post(format!("http://{}/v1/chat/completions", gateway.addr))
        .bearer_auth(&token)
        .header("x-crabforge-session", session)
        .header("x-magpie-account", pin)
        .body(r#"{"model":"primary/n","stream":true,"messages":[{"role":"user","content":"speed"}]}"#)
        .send()
    };
    change("full", json!({"routing":"fast","session_policy":"strict"}))?;
    fs::write(profile.join("stream-error"), "")?;
    assert!(
        stream("early", "failed-stream")
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("interrupted")
    );
    fs::remove_file(profile.join("stream-error"))?;
    let failed = &gateway.attempts().1[0];
    assert!(failed.finished && failed.body_error.is_some() && failed.tokens_per_second.is_none());
    // A failed stream must release the guard without binding the session.
    let response = stream("full", "failed-stream").await?.error_for_status()?;
    assert_eq!(
        pinned("primary/n", "early", "failed-stream")
            .await?
            .status()
            .as_u16(),
        503
    );
    assert!(response.text().await?.contains("full"));
    // An active strict session and adapter limits follow the vendor identity.
    let before = config::snapshot(root)?;
    let mut cfg = config::load(root)?;
    cfg.set_model_tier("primary/n", None, Some(config::ModelTier::Ultrafast))?;
    let relabeled = cfg
        .renamed_model_id("primary/n", Some("fast-local"))?
        .renamed_model_id("primary/m", Some("daily-local"))?;
    config::save(root, &before, &relabeled.to_json()?)?;
    gateway.reload_model_catalog()?;
    let listed = directory("crabforge/accounts?models=1&provider=primary").await?;
    assert_eq!(listed[0]["models"], json!(["daily-local", "fast-local"]));
    assert_eq!(
        pinned("primary/fast-local", "early", "failed-stream")
            .await?
            .status()
            .as_u16(),
        503
    );
    // Synchronize with the first observed chunk. Otherwise an overloaded
    // runner may read both writes together and have no measurable interval.
    fs::write(profile.join("hold-stream"), "")?;
    let mut measured_stream = stream("early", "measure").await?.error_for_status()?;
    assert!(String::from_utf8_lossy(&measured_stream.chunk().await?.unwrap()).contains("early"));
    fs::remove_file(profile.join("hold-stream"))?;
    assert!(measured_stream.text().await?.contains("[DONE]"));
    let measured = &gateway.attempts().1[0];
    assert_eq!(measured.upstream_model, "fast-local");
    assert_eq!(measured.tier_sent, Some("ultrafast"));
    assert_eq!(measured.sent_model.as_deref(), Some("n-high"));
    assert_eq!(measured.credits, Some(0.03917757782857143));
    assert!(
        measured.finished
            && measured.first_token_ms.is_some()
            && measured.tokens_per_second.is_some()
    );
    change("full", json!({"session_policy":"off"}))?;
    answer("primary/n", "early").await?;
    change("early", json!({"max_used_percent":80}))?;
    answer("primary/n", "full").await?;
    for path in ["messages", "responses"] {
        for stream in [false, true] {
            let data = if path == "messages" {
                json!({"model":"primary/n","messages":[{"role":"user","content":"hi"}],"max_tokens":16,"stream":stream})
            } else {
                json!({"model":"primary/n","input":"hi","stream":stream})
            };
            let response = client
                .post(format!("http://{}/v1/{path}", gateway.addr))
                .bearer_auth(&token)
                .body(data.to_string())
                .send()
                .await?
                .error_for_status()?;
            assert!(!response.headers().contains_key("x-magpie-sent-model"));
            assert!(response.text().await?.contains("full"));
            let attempt = &gateway.attempts().1[0];
            assert_eq!(
                attempt.credits,
                Some(if stream { 0.03917757782857143 } else { 0.01 })
            );
            assert_eq!(attempt.upstream_model, "fast-local");
            assert_eq!(attempt.tier_sent, Some("priority"));
            assert_eq!(
                attempt.sent_model.as_deref(),
                Some(if stream { "n-high" } else { "n" })
            );
        }
    }
    gateway.flush_usage().await;
    let mut csv = vec![];
    crabforge_core::usage::history::csv(root, 1, &mut csv)?;
    assert!(
        String::from_utf8(csv)?
            .lines()
            .any(|line| line.ends_with(r#",0.03917757782857143,"n-high",0,0"#))
    );
    gateway.stop().await;
    crabforge_core::catalog::refresh_provider(root, "primary").await?;
    let config = config::load(root)?;
    let specs = &config.providers[0].catalog_specs;
    assert_eq!(
        specs["daily-local"].credits.as_ref().unwrap().rate_was,
        0.29
    );
    assert!(!specs.contains_key("fast-local"));
    assert_eq!(config.providers[0].models, ["daily-local", "fast-local"]);
    assert_eq!(
        config.providers[0].max_tier("fast-local"),
        Some(config::ModelTier::Ultrafast)
    );
    register("primary", &["full", "early"])?;
    Ok(())
}

async fn exercise_limits(root: &std::path::Path) -> Result<()> {
    let profile = root.join("subscription-accounts/primary/early");
    let full = root.join("subscription-accounts/primary/full");
    let client = crabforge_test_support::Client::default();
    let token = config::token(root)?;
    fs::write(profile.join("inspection-unavailable"), "")?;
    crabforge_core::catalog::refresh_provider(root, "primary").await?;
    let partial = config::load(root)?;
    assert!(partial.providers[0].catalog_specs.is_empty());
    assert_eq!(
        partial.providers[0].max_tier("fast-local"),
        Some(config::ModelTier::Priority)
    );
    assert_eq!(
        partial.model_tiers["primary/fast-local"],
        config::ModelTier::Ultrafast
    );
    assert!(!partial.providers[0].free_models.contains("fast-local"));
    fs::remove_file(profile.join("inspection-unavailable"))?;
    fs::write(profile.join("ultra-only"), "")?;
    let manifest_path = root.join("manifest.json");
    let mut manifest: Value =
        nextjson::from_slice(&fs::read(&manifest_path)?).map_err(anyhow::Error::msg)?;
    manifest
        .as_object_mut()
        .unwrap()
        .insert("maxConcurrency".into(), json!(2));
    manifest
        .as_object_mut()
        .unwrap()
        .insert("maxAccounts".into(), json!(1));
    fs::write(&manifest_path, manifest.to_string())?;
    subscription_plugins::register(root, "primary", &manifest_path)?;
    use crabforge_test_support::server::{Body, Bytes, Incoming, Router, post, serve};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let release = Arc::new(tokio::sync::Notify::new());
    let gate = release.clone();
    let upstream = tokio::spawn(serve(
        listener,
        Router::new().route(
            "/v1/chat/completions",
            post(move |Incoming{body,..}| {
                let gate = gate.clone();
                async move {
                    let request:Value = nextjson::from_slice(&body).unwrap();
                    if request["stream"].as_bool()==Some(true) {
                        let chunks = async_stream::stream! {
                            yield Ok::<_,std::convert::Infallible>(Bytes::from_static(b"data: {\"choices\":[{\"delta\":{\"content\":\"sibling\"}}]}\n\n"));
                            gate.notified().await;
                            yield Ok(Bytes::from_static(b"data: [DONE]\n\n"));
                        };
                        ([("content-type","text/event-stream")],Body::from_stream(chunks))
                    } else {
                        ([("content-type", "application/json")],Body::from(r#"{"choices":[{"message":{"content":"sibling"}}]}"#))
                    }
                }
            }),
        ),
    ));
    let cfg = json!({"listen":"127.0.0.1:0","providers":[{"id":"pool","subscription_plugin":"primary","models":["m","n"],
        "model_directory":{"fetched_at":1,"available":["m","n"]},
        "max_sessions":1,"max_accounts":0,"account_concurrency":{"full":1},"queue_wait":4},
        {"id":"http","models":["m"],"max_concurrency":1,"endpoints":{"chat":format!("http://{addr}/v1")}}],
        "groups":{"mixed":["pool/m","http/m"],"reverse":["http/m","pool/m"],"bound":["pool/m","http/m"]},
        "group_affinity":{"bound":"strict"}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let gateway = Service::start(root).await?;
    let turn = |model: &str, session: &str, stream: bool| {
        client.post(format!("http://{}/v1/chat/completions",gateway.addr)).bearer_auth(&token)
            .header("x-crabforge-session",session)
            .body(json!({"model":model,"messages":[{"role":"user","content":"limits"}],"stream":stream}).to_string()).send()
    };
    fs::write(full.join("hold-stream"), "")?;
    let mut active = turn("pool/m", "one", true).await?.error_for_status()?;
    assert!(String::from_utf8_lossy(&active.chunk().await?.unwrap()).contains("full"));
    let response = client
        .get(format!("http://{}/v1/magpie/concurrency", gateway.addr))
        .bearer_auth(&token)
        .send()
        .await?
        .error_for_status()?;
    let view: Value = nextjson::from_slice(&response.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(view["data"]["pool@full"]["limit"], json!(1));
    assert_eq!(view["data"]["pool@full"]["busy"], json!(1));
    fs::write(profile.join("hold-stream"), "")?;
    let mut sibling = turn("pool/n", "two", true).await?.error_for_status()?;
    assert!(String::from_utf8_lossy(&sibling.chunk().await?.unwrap()).contains("early"));
    let response = client
        .get(format!("http://{}/v1/crabforge/concurrency", gateway.addr))
        .bearer_auth(&token)
        .send()
        .await?
        .error_for_status()?;
    let view: Value = nextjson::from_slice(&response.bytes().await?).map_err(anyhow::Error::msg)?;
    assert_eq!(view["data"]["pool@early"]["limit"], json!(2));
    fs::remove_file(profile.join("hold-stream"))?;
    sibling.text().await?;
    let mixed =
        tokio::time::timeout(Duration::from_secs(3), turn("group/mixed", "one", false)).await??;
    assert!(mixed.error_for_status()?.text().await?.contains("sibling"));
    fs::remove_file(full.join("hold-stream"))?;
    active.text().await?;
    assert_eq!(turn("pool/m", "three", false).await?.status().as_u16(), 429);
    assert!(
        turn("pool/n", "one", false)
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("full")
    );
    let mut http = turn("http/m", "one", true).await?.error_for_status()?;
    assert!(String::from_utf8_lossy(&http.chunk().await?.unwrap()).contains("sibling"));
    let reverse =
        tokio::time::timeout(Duration::from_secs(3), turn("group/reverse", "one", false)).await??;
    assert!(reverse.error_for_status()?.text().await?.contains("full"));
    release.notify_one();
    http.text().await?;
    assert!(
        turn("group/bound", "one", false)
            .await?
            .error_for_status()?
            .text()
            .await?
            .contains("full")
    );
    let priority = client.post(format!("http://{}/v1/chat/completions",gateway.addr))
        .bearer_auth(&token).header("x-magpie-account","pool/early").header("x-crabforge-session","two")
        .body(r#"{"model":"pool/n","service_tier":"priority","messages":[{"role":"user","content":"pinned fast"}]}"#)
        .send().await?.error_for_status()?;
    assert_eq!(
        priority
            .headers()
            .get("x-magpie-tier-sent")
            .unwrap()
            .to_str()?,
        "none"
    );
    assert!(priority.text().await?.contains("early"));
    fs::remove_file(profile.join("ultra-only"))?;
    // An adapter waiting for its first header still occupies the account.
    // A pin and an established strict binding must both wait for that account.
    fs::remove_file(full.join("started"))?;
    fs::write(full.join("hold"), "")?;
    let blocker = tokio::spawn(turn("pool/n", "one", false));
    tokio::time::timeout(Duration::from_secs(3), async {
        while !full.join("started").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await?;
    let strict = tokio::spawn(turn("group/bound", "one", false));
    let pinned = tokio::spawn(
        client
            .post(format!("http://{}/v1/chat/completions", gateway.addr))
            .bearer_auth(&token)
            .header("x-crabforge-session", "one")
            .header("x-magpie-account", "pool/full")
            .body(r#"{"model":"group/mixed","messages":[{"role":"user","content":"pinned"}]}"#)
            .send(),
    );
    let with_tier = tokio::spawn(
        client
            .post(format!("http://{}/v1/chat/completions", gateway.addr))
            .bearer_auth(&token)
            .header("x-crabforge-session", "one")
            .header("x-magpie-account", "pool/full")
            .body(r#"{"model":"pool/n","service_tier":"ultrafast","messages":[{"role":"user","content":"fast"}]}"#)
            .send(),
    );
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let response = client
                .get(format!("http://{}/v1/crabforge/concurrency", gateway.addr))
                .bearer_auth(&token)
                .send()
                .await?
                .error_for_status()?;
            let view: Value =
                nextjson::from_slice(&response.bytes().await?).map_err(anyhow::Error::msg)?;
            if view["data"]["pool@full"]["waiting"] == json!(3) {
                return Ok::<_, anyhow::Error>(());
            }
            anyhow::ensure!(
                !strict.is_finished() && !pinned.is_finished() && !with_tier.is_finished(),
                "a bound request left its queue: {view}"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await??;
    fs::write(full.join("withdraw-tiers"), "")?;
    fs::remove_file(full.join("hold"))?;
    for request in [blocker, strict, pinned, with_tier] {
        assert!(
            request
                .await??
                .error_for_status()?
                .text()
                .await?
                .contains("full")
        );
    }
    let attempts = gateway.attempts().1;
    let downgraded = attempts
        .iter()
        .find(|a| a.tier_asked == Some("ultrafast"))
        .unwrap();
    assert!(downgraded.queued_ms > 0);
    assert_eq!(downgraded.account.as_deref(), Some("full"));
    assert_eq!(downgraded.tier_sent, None);
    fs::remove_file(full.join("withdraw-tiers"))?;
    // A waiting turn can move to a sibling whose model cooldown expires.
    // The rejected turn itself must not be replayed on the other account.
    let mut settings = config::load(root)?;
    settings.providers[0].max_sessions = 0;
    config::save(root, &config::snapshot(root)?, &settings.to_json()?)?;
    gateway.reload_model_catalog()?;
    fs::write(full.join("hold-stream"), "")?;
    let mut active = turn("pool/m", "block", true).await?.error_for_status()?;
    assert!(String::from_utf8_lossy(&active.chunk().await?.unwrap()).contains("full"));
    fs::write(profile.join("reject-briefly"), "")?;
    let rejected = turn("pool/n", "pause", false).await?;
    assert_eq!(rejected.status().as_u16(), 429);
    fs::remove_file(profile.join("reject-briefly"))?;
    let recovered =
        tokio::time::timeout(Duration::from_secs(3), turn("pool/n", "resume", false)).await??;
    assert!(
        recovered
            .error_for_status()?
            .text()
            .await?
            .contains("early")
    );
    let attempts = gateway.attempts().1;
    let resumed = attempts
        .iter()
        .find(|a| a.session.as_deref() == Some("resume"))
        .unwrap();
    assert_eq!(resumed.account.as_deref(), Some("early"));
    assert!(resumed.queued_ms > 0);
    fs::remove_file(full.join("hold-stream"))?;
    active.text().await?;
    gateway.stop().await;
    upstream.abort();
    manifest
        .as_object_mut()
        .unwrap()
        .insert("text_prompt".into(), json!(true));
    fs::write(&manifest_path, manifest.to_string())?;
    subscription_plugins::register(root, "primary", &manifest_path)?;
    let gateway = Service::start(root).await?;
    let key =
        crabforge_core::gateway::keys::manage(root, "add", "", "Text adapter", vec![], vec![])?;
    crabforge_core::gateway::keys::manage(
        root,
        "tier",
        key["id"].as_str().unwrap(),
        "fast",
        vec![],
        vec![],
    )?;
    for (stream, bad) in [(false, false), (true, false), (false, true)] {
        if bad {
            fs::write(full.join("bad-tool"), "")?;
        }
        let response = client.post(format!("http://{}/v1/chat/completions",gateway.addr))
            .bearer_auth(key["key"].as_str().unwrap())
            .header("x-crabforge-session","tools").header("x-magpie-account","pool/full")
            .body(json!({"model":"pool/m","stream":stream,"service_tier":"flex",
                "messages":[{"role":"user","content":"lookup test"}],
                "tools":[{"type":"function","function":{"name":"lookup","parameters":{"type":"object"}}}]}).to_string())
            .send().await?;
        let status = response.status().as_u16();
        assert_eq!(
            response
                .headers()
                .get("x-magpie-tier-sent")
                .unwrap()
                .to_str()?,
            "none"
        );
        let text = response.text().await?;
        assert_eq!(status, if bad { 502 } else { 200 }, "{text}");
        assert_eq!(text.contains("tool_calls"), !bad, "{text}");
        let a = &gateway.attempts().1[0];
        assert_eq!(
            (a.tier_asked, a.tier_sent, a.upstream_stop),
            (Some("flex"), None, Some("stop"))
        );
        assert_eq!(a.credits, Some(0.015));
        assert_eq!(a.tokens.unwrap().input, Some(39));
        assert_eq!(a.tokens.unwrap().output, Some(11));
        assert_eq!(a.sent_model.as_deref(), Some("m-variant"));
        assert_eq!(a.served_model, a.sent_model);
        assert!(!a.swapped);
        assert_eq!(a.body_error.is_some(), bad);
    }
    gateway.stop().await;
    Ok(())
}
