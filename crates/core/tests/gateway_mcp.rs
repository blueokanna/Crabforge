use anyhow::Result;
use crabforge_core::{config, gateway::keys, project_mcp::library, service::Service};
use crabforge_test_support::{
    Client,
    server::{Body, Incoming, IntoResponse, Router, StatusCode, any, get, post, serve},
};
use nextjson::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tokio::{
    sync::{Notify, mpsc},
    time::{Duration, timeout},
};

#[path = "gateway_mcp/elicitation.rs"]
mod elicitation;
#[path = "gateway_mcp/generation.rs"]
mod generation;

async fn data(reply: crabforge_test_support::Response) -> Result<Value> {
    nextjson::from_slice(&reply.error_for_status()?.bytes().await?).map_err(anyhow::Error::msg)
}

#[tokio::test]
async fn web_mcp_auto_discovery_checks_each_key_against_original_model_ids() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"providers":[
        {"id":"official","models":["local","gpt-4o-audio-preview","gpt-5-search-api"],"model_ids":{"local":"gpt-4.1"},"endpoints":{"responses":"https://api.openai.com/v1","chat":"https://api.openai.com/v1"}},
        {"id":"relay","models":["gpt-4.1","grok-4"],"endpoints":{"responses":"https://relay.example.org/v1"}},
        {"id":"ark","models":["daily","gpt-5","deepseek-v4-flash"],"model_ids":{"daily":"doubao-seed-2.1-pro"},
          "endpoints":{"responses":"https://ark.cn-beijing.volces.com/api/plan/v3","chat":"https://ark.cn-beijing.volces.com/api/plan/v3"},
          "model_apis":{"deepseek-v4-flash":"chat"}},
        {"id":"ds","models":["deepseek-v4-flash","deepseek-v4-pro"],"endpoints":{"responses":"https://api.deepseek.com/v1","anthropic":"https://api.deepseek.com/anthropic"},"model_apis":{"deepseek-v4-pro":"anthropic"}},
        {"id":"xai","models":["grok-4.1-fast"],"endpoints":{"responses":"https://api.x.ai/v1"}},
        {"id":"glm","models":["glm-5.3"],"endpoints":{"responses":"https://open.bigmodel.cn/api/v1"}},
        {"id":"plan","models":["glm-5.3"],"endpoints":{"chat":"https://api.z.ai/api/coding/paas/v4","responses":"https://api.z.ai/api/v1"}}
    ]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let svc = Service::start(root).await?;
    let client = Client::default();
    let url = format!("http://{}/v1/crabforge/mcp/builtins", svc.addr);
    let mut local = String::new();
    for (i, (model, available)) in [
        ("relay/gpt-4.1", false),
        ("relay/grok-4", false),
        ("ark/daily", true),
        ("ark/gpt-5", false),
        ("ark/deepseek-v4-flash", false),
        ("ds/deepseek-v4-pro", true),
        ("ds/deepseek-v4-flash", true),
        ("xai/grok-4.1-fast", true),
        ("glm/glm-5.3", true),
        ("plan/glm-5.3", false),
        ("official/local", true),
        ("official/gpt-4o-audio-preview", false),
        ("official/gpt-5-search-api", true),
        ("none", false),
    ]
    .into_iter()
    .enumerate()
    {
        let account = keys::manage_scoped(
            root,
            "add",
            "",
            &format!("search {i}"),
            keys::Scope {
                models: vec![model.into()],
                mcp: vec!["crabforge:web-search".into()],
                ..Default::default()
            },
            None,
        )?;
        if model == "official/local" {
            local = account["key"].as_str().unwrap().to_owned();
        }
        let inventory = data(
            client
                .get(&url)
                .bearer_auth(account["key"].as_str().unwrap())
                .send()
                .await?,
        )
        .await?;
        assert_eq!(
            inventory["servers"].to_string().contains("web-search"),
            available,
            "{model}: {inventory}"
        );
    }
    for disabled in [true, false] {
        let prev = config::snapshot(root)?;
        let mut cfg = config::Config::parse(&prev)?;
        if disabled {
            cfg.disabled_providers.insert("official".into());
        } else {
            cfg.disabled_providers.remove("official");
        }
        config::save(root, &prev, &cfg.to_json()?)?;
        svc.reload_model_catalog()?;
        let inventory = data(client.get(&url).bearer_auth(&local).send().await?).await?;
        assert_eq!(
            inventory["servers"].to_string().contains("web-search"),
            !disabled,
            "{inventory}"
        );
    }
    for (provider, available) in [
        ("ark", false),
        ("official", true),
        ("provider:relay", false),
        ("provider:official", true),
    ] {
        let prev = config::snapshot(root)?;
        let mut cfg = config::Config::parse(&prev)?;
        cfg.web_search = provider.into();
        config::save(root, &prev, &cfg.to_json()?)?;
        let inventory = data(client.get(&url).bearer_auth(&local).send().await?).await?;
        assert_eq!(
            inventory["servers"].to_string().contains("web-search"),
            available,
            "{provider}: {inventory}"
        );
    }
    svc.stop().await;
    Ok(())
}

#[tokio::test]
async fn web_mcp_external_search_isolates_credentials_sessions_and_usage() -> Result<()> {
    // Keep all environment overrides in a child of this test process. Only
    // this loopback listener receives the synthetic SearXNG credentials.
    const CHILD: &str = "CRABFORGE_SEARXNG_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let base = format!("http://{}/fixture", listener.local_addr()?);
        let (tx, mut rx) = mpsc::unbounded_channel();
        let started = Arc::new(Notify::new());
        let resume = Arc::new(Notify::new());
        let ready = started.clone();
        let release = resume.clone();
        let routes = Router::new()
            .route("/fixture/started", get(move |_| {
                let ready = ready.clone();
                async move { ready.notified().await; StatusCode::OK }
            }))
            .route("/fixture/resume", get(move |_| {
                release.notify_one();
                async { StatusCode::OK }
            }))
            .route("/fixture/search",get(move |Incoming{headers,uri,..}|{
                let pairs=url::Url::parse(&format!("http://localhost{uri}"))
                    .unwrap().query_pairs().into_owned().collect::<std::collections::BTreeMap<_,_>>();
                let auth=headers.get("authorization").unwrap().to_str().unwrap().to_owned();
                tx.send((auth.clone(),pairs.clone())).unwrap();
                let started = started.clone();
                let resume = resume.clone();
                async move {
                    if auth=="Bearer synthetic-first" {return (StatusCode::TOO_MANY_REQUESTS,"synthetic-first".to_owned());}
                    match pairs["q"].as_str() {
                        "outage" => return (StatusCode::INTERNAL_SERVER_ERROR,"synthetic-second".to_owned()),
                        "cancel-search" => {
                            started.notify_one();
                            std::future::pending::<()>().await;
                        }
                        "pause-search" | "revoke-search" => {
                            started.notify_one();
                            resume.notified().await;
                            return (StatusCode::TOO_MANY_REQUESTS,"synthetic-second".to_owned());
                        }
                        _=>(),
                    }
                    (StatusCode::OK,json!({"results":[{"title":"Hit","content":pairs["q"],"url":"https://example.org/one"}]}).to_string())
                }
            }));
        let task = tokio::spawn(serve(listener, routes));
        let output = tokio::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "web_mcp_external_search_isolates_credentials_sessions_and_usage",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("CRABFORGE_SEARXNG_URL", base)
            .env(
                "CRABFORGE_SEARXNG_API_KEY",
                "synthetic-first,synthetic-second",
            )
            .env("CRABFORGE_BRAVE_API_KEY", "")
            .env("NO_PROXY", "127.0.0.1")
            .env("no_proxy", "127.0.0.1")
            .kill_on_drop(true)
            .output()
            .await?;
        task.abort();
        assert!(
            output.status.success(),
            "{} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        for (expected, query) in [
            ("Bearer synthetic-first", "⟦cf_"),
            ("Bearer synthetic-second", "⟦cf_"),
            ("Bearer synthetic-second", "outage"),
            ("Bearer synthetic-second", "cancel-search"),
            ("Bearer synthetic-second", "pause-search"),
            // Both keys are resting now. The earlier refusal expires first.
            ("Bearer synthetic-first", "revoke-search"),
            ("Bearer synthetic-second", "revoke-search"),
        ] {
            let (key, pairs) = rx.try_recv()?;
            assert_eq!(key, expected);
            assert_eq!(pairs["format"], "json");
            assert!(!pairs["q"].contains('@'));
            assert!(pairs["q"].contains(query));
        }
        assert!(rx.try_recv().is_err());
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"usage_history":true,"web_search":"brave,searxng","search_apis":{"searxng":{"pick":"order"}},"redact_requests":true,"restore_redactions":true});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let issued = keys::manage_scoped(
        root,
        "add",
        "",
        "Search only",
        keys::Scope {
            models: vec!["none".into()],
            mcp: vec!["crabforge:web-search/web_search".into()],
            ..Default::default()
        },
        None,
    )?;
    let id = issued["id"].as_str().unwrap();
    keys::manage(root, "sessions", id, "1", vec![], vec![])?;
    keys::manage(root, "concurrency", id, "1", vec![], vec![])?;
    keys::budget::edit(
        root,
        id,
        "total",
        keys::budget::Options {
            tokens: Some(1000),
            ..Default::default()
        },
    )?;
    let svc = Service::start(root).await?;
    let client = Client::default();
    let request = || {
        client
            .post(format!("http://{}/mcp/crabforge/web-search", svc.addr))
            .bearer_auth(issued["key"].as_str().unwrap())
            .header("mcp-session-id", "fixture")
    };
    let send = |session: &str, query: &str| {
        let body = json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"web_search","arguments":{"query":query}}});
        request()
            .header("x-crabforge-session", session)
            .body(body.to_string())
            .send()
    };
    let answer = data(send("original-session", "contact reader@example.org").await?).await?;
    assert!(
        answer.to_string().contains("reader@example.org"),
        "{answer}"
    );
    let other = data(send("different-session", "new").await?).await?;
    assert!(other.to_string().contains("429"), "{other}");
    let failed = data(send("original-session", "outage").await?).await?;
    assert!(
        failed.to_string().contains("500") && !failed.to_string().contains("synthetic"),
        "{failed}"
    );
    // A tool-only key can still discover and call a separately enabled API
    // plan. The following cancellation and withdrawal cases use this mode.
    let mut mixed = config::load(root)?;
    mixed.search_api_plan = std::mem::take(&mut mixed.web_search);
    mixed.web_search = "auto".into();
    config::save(root, &config::snapshot(root)?, &mixed.to_json()?)?;
    let discover = || {
        client
            .get(format!("http://{}/v1/crabforge/mcp/builtins", svc.addr))
            .bearer_auth(issued["key"].as_str().unwrap())
            .send()
    };
    assert!(
        data(discover().await?).await?["servers"]
            .to_string()
            .contains("web-search")
    );
    let base = std::env::var("CRABFORGE_SEARXNG_URL")?;
    let started = || async {
        timeout(
            Duration::from_secs(5),
            client.get(format!("{base}/started")).send(),
        )
        .await??
        .error_for_status()?;
        Ok::<_, anyhow::Error>(())
    };
    let pending = tokio::spawn(send("original-session", "cancel-search"));
    started().await?;
    let limits = keys::budget::configure(root, id, "list", None, None, false)?;
    assert!(limits["limits"][0]["reservedTokens"].as_u64().unwrap() > 0);
    let cancel =
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":4}});
    assert_eq!(
        request()
            .body(cancel.to_string())
            .send()
            .await?
            .status()
            .as_u16(),
        202
    );
    let cancelled = data(timeout(Duration::from_secs(3), pending).await???).await?;
    assert_eq!(cancelled["error"]["code"], json!(-32800));

    // Pause only the API without reloading the live gateway or changing the
    // plan. Its in-flight refusal must not reach the next credential.
    let pending = tokio::spawn(send("original-session", "pause-search"));
    started().await?;
    let mut changed = config::load(root)?;
    changed.set_search_api("searxng=off")?;
    config::save(root, &config::snapshot(root)?, &changed.to_json()?)?;
    client
        .get(format!("{base}/resume"))
        .send()
        .await?
        .error_for_status()?;
    assert_eq!(
        timeout(Duration::from_secs(3), pending)
            .await???
            .status()
            .as_u16(),
        403
    );
    assert_eq!(
        send("original-session", "paused").await?.status().as_u16(),
        404
    );
    assert!(
        !data(discover().await?).await?["servers"]
            .to_string()
            .contains("web-search")
    );
    assert_eq!(svc.attempts().1.len(), 5, "paused service retried");
    config::save(root, &config::snapshot(root)?, &mixed.to_json()?)?;

    // The next call needs the same concurrency slot. Revoke it during the
    // retry and ensure that the result is withheld from the caller.
    let pending = tokio::spawn(send("original-session", "revoke-search"));
    started().await?;
    keys::manage(root, "off", id, "", vec![], vec![])?;
    client
        .get(format!("{base}/resume"))
        .send()
        .await?
        .error_for_status()?;
    assert_eq!(
        timeout(Duration::from_secs(3), pending)
            .await???
            .status()
            .as_u16(),
        403
    );
    let attempts = svc.attempts().1;
    assert_eq!(attempts.len(), 7);
    assert_eq!(
        attempts.iter().map(|a| a.status).collect::<Vec<_>>(),
        [429, 429, 429, 0, 500, 200, 429]
    );
    assert_eq!(attempts[5].request_id, attempts[6].id);
    assert_eq!(attempts[0].request_id, attempts[1].id);
    assert!(attempts.iter().all(|a| a.upstream_model == "searxng"));
    assert_eq!(attempts[3].reason, "Cancelled");
    assert!(
        attempts
            .iter()
            .all(|a| a.finished && a.model == "web_search" && a.tokens.is_none())
    );
    svc.stop().await;
    let budget = keys::budget::configure(root, id, "list", None, None, false)?;
    assert_eq!(budget["limits"][0]["usedTokens"], json!(0));
    assert_eq!(budget["limits"][0]["reservedTokens"], json!(0));
    let report = crabforge_core::usage::history::report(root, 1, "key")?;
    assert_eq!(report.groups.len(), 2);
    let total = report.total;
    assert_eq!(
        (
            total.requests,
            total.attempts,
            total.retried,
            total.failed,
            total.cancelled,
            total.measured
        ),
        // Only the first request succeeded after a retry. The last failed.
        (5, 7, 1, 3, 1, 0)
    );
    let mut csv = Vec::new();
    crabforge_core::usage::history::csv(root, 1, &mut csv)?;
    let csv = String::from_utf8(csv)?;
    assert!(csv.contains("web_search"), "{csv}");
    for private in [
        "reader@example.org",
        "outage",
        "cancel-search",
        "pause-search",
        "revoke-search",
        "synthetic-",
        "original-session",
        "/fixture",
    ] {
        assert!(!csv.contains(private));
    }
    Ok(())
}

#[tokio::test]
async fn web_search_orders_api_plans_and_providers_for_mcp_and_codex() -> Result<()> {
    const CHILD: &str = "CRABFORGE_MIXED_SEARCH_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let base = format!("http://{}", listener.local_addr()?);
        let (tx, mut rx) = mpsc::unbounded_channel();
        let api = tx.clone();
        let started = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let ready = started.clone();
        let resume = release.clone();
        let response = move |req: Incoming| {
            assert!(!req.headers.contains_key("authorization"));
            let body: Value = nextjson::from_slice(&req.body).unwrap();
            let q = body["input"].as_str().unwrap();
            let model = body["model"].as_str().unwrap();
            let provider = match model {
                "mini" => "provider",
                "first" => "first",
                "second" => "second",
                _ => panic!("unknown model {model}"),
            };
            tx.send((provider, q.to_owned())).unwrap();
            if q == "provider-fails"
                || q == "all-fail"
                || (q == "limit" && provider != "provider")
                || (q == "empty-then-error" && provider == "second")
            {
                return (StatusCode::BAD_REQUEST, "private model error").into_response();
            }
            if q == "limit" {
                return (StatusCode::PAYMENT_REQUIRED, "private billing error").into_response();
            }
            let hits = if matches!(q, "provider-empty" | "empty-then-error") {
                json!([])
            } else {
                json!([{"url":format!("https://example.org/{provider}")}])
            };
            json!({"output":[{"type":"web_search_call","status":"completed","action":{"sources":hits}}],"usage":{"input_tokens":2,"output_tokens":1}}).to_string().into_response()
        };
        let routes = Router::new()
            .route(
                "/started",
                get(move |_| {
                    let ready = ready.clone();
                    async move {
                        ready.notified().await;
                        StatusCode::OK
                    }
                }),
            )
            .route(
                "/resume",
                get(move |_| {
                    resume.notify_one();
                    async { StatusCode::OK }
                }),
            )
            .route(
                "/search",
                get(move |req: Incoming| {
                    assert_eq!(
                        req.headers.get("authorization").unwrap().to_str().unwrap(),
                        "Bearer synthetic-search"
                    );
                    let url = url::Url::parse(&format!("http://localhost{}", req.uri)).unwrap();
                    let q = url
                        .query_pairs()
                        .find(|(key, _)| key == "q")
                        .unwrap()
                        .1
                        .into_owned();
                    api.send(("api", q.clone())).unwrap();
                    let started = started.clone();
                    let release = release.clone();
                    async move {
                        if q == "api-rate-limit" {
                            return (
                                StatusCode::TOO_MANY_REQUESTS,
                                [("retry-after", "90")],
                                "private",
                            )
                                .into_response();
                        }
                        if matches!(q.as_str(), "change-order" | "revoke" | "unrelated") {
                            started.notify_one();
                            release.notified().await;
                        }
                        if matches!(
                            q.as_str(),
                            "api-fails" | "change-order" | "only-api" | "revoke"
                        ) {
                            return (StatusCode::BAD_GATEWAY, "private API error").into_response();
                        }
                        let hits = if q == "api-empty" {
                            json!([])
                        } else {
                            json!([{"url":"https://example.org/api"}])
                        };
                        json!({"results":hits}).to_string().into_response()
                    }
                }),
            )
            .route(
                "/responses",
                post(move |req| std::future::ready(response(req))),
            );
        let task = tokio::spawn(serve(listener, routes));
        let output = tokio::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "web_search_orders_api_plans_and_providers_for_mcp_and_codex",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("CRABFORGE_SEARXNG_URL", base)
            .env("CRABFORGE_SEARXNG_API_KEY", "synthetic-search")
            .env("NO_PROXY", "127.0.0.1")
            .env("no_proxy", "127.0.0.1")
            .kill_on_drop(true)
            .output()
            .await?;
        task.abort();
        assert!(
            output.status.success(),
            "{} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let mut log = Vec::new();
        while let Ok((backend, query)) = rx.try_recv() {
            log.push(format!("{backend}/{query}"));
        }
        assert_eq!(
            log,
            [
                "provider/hit",
                "provider/provider-empty",
                "provider/provider-fails",
                "api/provider-fails",
                "provider/limit",
                "second/limit",
                "api/limit",
                "api/auto-no-relay",
                "api/auto-codex",
                "first/empty-then-error",
                "first/all-fail",
                "second/all-fail",
                "api/all-fail",
                "api/hit",
                "api/api-empty",
                "api/api-fails",
                "provider/api-fails",
                "api/unrelated",
                "api/revoke",
                "api/change-order",
                "provider/paused",
                "api/missing",
                "api/only-api",
                "api/api-rate-limit",
                "provider/api-cooling",
                "provider/no-plan",
            ]
        );
        return Ok(());
    }

    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let base = std::env::var("CRABFORGE_SEARXNG_URL")?;
    let mut cfg = config::Config::parse(
        &json!({"listen":"127.0.0.1:0","mcp_router":true,
        "providers":[{"id":"team","models":["mini"],"endpoints":{"responses":base}},
            {"id":"one","models":["first"],"searches":true,"endpoints":{"responses":base}},
            {"id":"two","models":["second"],"searches":true,"endpoints":{"responses":base}}],
        "web_search":"team/mini","search_api_plan":"searxng"})
        .to_string(),
    )?;
    let save = |cfg: &config::Config| config::save(root, &config::snapshot(root)?, &cfg.to_json()?);
    save(&cfg)?;
    let svc = Service::start(root).await?;
    let token = config::token(root)?;
    let client = Client::default();
    let send = |codex: bool, query: &str, key: &str| {
        let (path, body) = if codex {
            (
                "/v1/alpha/search",
                json!({"model":"team/mini","commands":{"search_query":[{"q":query}]}}),
            )
        } else {
            (
                "/mcp/crabforge/web-search",
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"web_search","arguments":{"query":query}}}),
            )
        };
        client
            .post(format!("http://{}{path}", svc.addr))
            .bearer_auth(key)
            .body(body.to_string())
            .send()
    };
    let check = |codex, query: &'static str, expected: &'static str| {
        let pending = send(codex, query, &token);
        async move {
            let body = data(pending.await?).await?.to_string();
            assert!(
                body.contains(expected) && !body.contains("private"),
                "{query}: {body}"
            );
            Ok::<_, anyhow::Error>(())
        }
    };
    check(true, "hit", "example.org/provider").await?;
    check(false, "provider-empty", "No matching sources").await?;
    check(false, "provider-fails", "example.org/api").await?;
    // Only the named relay may receive this query. A primary refusal does
    // not make the other declared relay eligible for automatic fallback.
    cfg.searcher_then = vec!["provider:two".into()];
    save(&cfg)?;
    check(true, "limit", "example.org/api").await?;
    cfg.web_search = "auto".into();
    save(&cfg)?;
    check(false, "auto-no-relay", "example.org/api").await?;
    check(true, "auto-codex", "example.org/api").await?;
    cfg.web_search = "provider:one".into();
    save(&cfg)?;
    check(false, "empty-then-error", "No matching sources").await?;
    check(true, "all-fail", "example.org/api").await?;
    cfg.web_search = "team/mini".into();
    cfg.searcher_then.clear();
    cfg.search_first = config::SearchFirst::Api;
    save(&cfg)?;
    check(false, "hit", "example.org/api").await?;
    check(true, "api-empty", "No matching sources").await?;
    check(true, "api-fails", "example.org/provider").await?;
    let issued = keys::manage(
        root,
        "add",
        "",
        "Research",
        vec!["team/mini".into()],
        vec![],
    )?;
    let id = issued["id"].as_str().unwrap();
    for query in ["unrelated", "revoke", "change-order"] {
        let key = if query == "change-order" {
            &token
        } else {
            issued["key"].as_str().unwrap()
        };
        let pending = tokio::spawn(send(true, query, key));
        timeout(
            Duration::from_secs(4),
            client.get(format!("{base}/started")).send(),
        )
        .await??
        .error_for_status()?;
        match query {
            "unrelated" => cfg.set_search_api("exa=off")?,
            "revoke" => {
                keys::manage(root, "off", id, "", vec![], vec![])?;
            }
            _ => cfg.search_first = config::SearchFirst::Provider,
        }
        save(&cfg)?;
        client
            .get(format!("{base}/resume"))
            .send()
            .await?
            .error_for_status()?;
        let response = timeout(Duration::from_secs(4), pending).await???;
        if query == "unrelated" {
            assert!(
                data(response)
                    .await?
                    .to_string()
                    .contains("example.org/api")
            );
        } else {
            assert_eq!(response.status().as_u16(), 403);
        }
    }
    cfg.search_first = config::SearchFirst::Api;
    cfg.set_search_api("searxng=off")?;
    save(&cfg)?;
    check(true, "paused", "example.org/provider").await?;
    cfg.set_search_api("searxng=on")?;
    cfg.web_search = "missing/model".into();
    cfg.search_first = config::SearchFirst::Provider;
    save(&cfg)?;
    check(false, "missing", "example.org/api").await?;
    cfg.web_search = "searxng".into();
    save(&cfg)?;
    check(true, "only-api", "Web search unavailable").await?;
    check(false, "api-rate-limit", "429").await?;
    let submitted = svc.attempts().1.len();
    check(true, "skip-cooled-key", "Web search unavailable").await?;
    assert_eq!(svc.attempts().1.len(), submitted);
    cfg.web_search = "team/mini".into();
    cfg.search_first = config::SearchFirst::Api;
    save(&cfg)?;
    check(false, "api-cooling", "example.org/provider").await?;
    cfg.web_search = "off".into();
    save(&cfg)?;
    check(true, "disabled", "disabled").await?;
    cfg.web_search = "team/mini".into();
    cfg.search_first = config::SearchFirst::Api;
    cfg.search_api_plan.clear();
    save(&cfg)?;
    check(true, "no-plan", "example.org/provider").await?;
    svc.stop().await;
    Ok(())
}

#[tokio::test]
async fn web_mcp_dispatches_native_chat_messages_and_gemini() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}", listener.local_addr()?);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut routes = Router::new();
    for (path, reply) in [
        (
            "/chat/completions",
            json!({"model":"chat","choices":[{"message":{"role":"assistant","content":"answer","annotations":[{"type":"url_citation","url_citation":{"url":"https://example.org/chat"}}]},"finish_reason":"stop"}],"usage":{"prompt_tokens":2,"completion_tokens":3}}),
        ),
        (
            "/v1/messages",
            json!({"type":"message","model":"claude","role":"assistant","stop_reason":"end_turn","content":[{"type":"web_search_tool_result","content":[{"type":"web_search_result","url":"https://example.org/claude"}]},{"type":"text","text":"answer"}],"usage":{"input_tokens":2,"output_tokens":3}}),
        ),
        (
            "/v1beta/models/gemini:generateContent",
            json!({"candidates":[{"content":{"role":"model","parts":[{"thought":true,"text":"hidden"},{"text":"answer"}]},"finishReason":"STOP","groundingMetadata":{"groundingChunks":[{"web":{"uri":"https://example.org/gemini"}}]}}],"usageMetadata":{"promptTokenCount":2,"candidatesTokenCount":3,"totalTokenCount":5}}),
        ),
    ] {
        let tx = tx.clone();
        routes = routes.route(
            path,
            post(move |request: Incoming| {
                tx.send(request).unwrap();
                let body = reply.to_string();
                async move { ([("content-type", "application/json")], body) }
            }),
        );
    }
    let server = tokio::spawn(serve(listener, routes));
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"redact_requests":true,"providers":[
        {"id":"r","endpoints":{"chat":base,"anthropic":base,"gemini":base},"models":["chat","claude","renamed"],"model_ids":{"renamed":"gemini"},"model_apis":{"chat":"chat","claude":"anthropic","renamed":"gemini"}}
    ]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let svc = Service::start(root).await?;
    let token = config::token(root)?;
    let client = Client::default();
    for (model, vendor) in [
        ("chat", "chat"),
        ("claude", "claude"),
        ("renamed", "gemini"),
    ] {
        let prev = config::snapshot(root)?;
        let mut cfg = config::Config::parse(&prev)?;
        cfg.web_search = format!("r/{model}");
        if model == "renamed" {
            // Resolve a configured fallback even when the primary entry is
            // absent. The fallback still uses its own native protocol.
            cfg.searcher_then = vec![std::mem::replace(&mut cfg.web_search, "gone/mini".into())];
        }
        config::save(root, &prev, &cfg.to_json()?)?;
        let reply=data(client.post(format!("http://{}/mcp/crabforge/web-search",svc.addr)).bearer_auth(&token)
            .body(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"web_search","arguments":{"query":"ask me@example.org"}}}).to_string()).send().await?).await?;
        let answer = reply.to_string();
        assert!(
            answer.contains(&format!("https://example.org/{vendor}"))
                && answer.contains("answer")
                && !answer.contains("hidden"),
            "{model} returned {reply}"
        );
        let request = rx.try_recv()?;
        let body: Value = nextjson::from_slice(&request.body).map_err(anyhow::Error::msg)?;
        assert!(!body.to_string().contains("me@example.org"));
        match vendor {
            "gemini" => {
                assert!(body.get("model").is_none());
                assert!(body.pointer("/tools/0/googleSearch").is_some());
            }
            "claude" => {
                assert!(request.headers.contains_key("anthropic-version"));
                assert_eq!(body["tools"][0]["type"], json!("web_search_20250305"));
            }
            _ => assert!(body.get("web_search_options").is_some()),
        }
    }
    assert_eq!(svc.attempts().1.len(), 3);
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn web_mcp_requires_a_native_search_route_and_scopes_grants_usage_and_sources() -> Result<()>
{
    use keys::budget;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let gate = Arc::new(Notify::new());
    let release = gate.clone();
    let mock = Router::new().route("/v1/responses",post(move |Incoming{body,..}| {
        let gate = gate.clone();
        let request:Value = nextjson::from_slice(&body).unwrap();
        let input = request["input"].as_str().unwrap().to_owned();
        tx.send(request).unwrap();
        async move {
            if input == "hold" {gate.notified().await;}
            let mut output = vec![json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":format!("Found {input}")}]})];
            if input != "missing" {
                output.push(json!({"type":"web_search_call","status":"completed","action":{"type":"search","sources":[
                    {"url":"https://old.example.org/a"}, {"url":"https://docs.example.org/b"}, {"url":"https://docs.example.org/b#same"}, {"url":"https://example.org/c"}]}}));
            }
            ([("content-type","application/json")],json!({"id":"resp_123","object":"response","model":"wire","status":"completed","output":output,"usage":{"input_tokens":7,"output_tokens":3,"total_tokens":10}}).to_string())
        }
    }));
    let server = tokio::spawn(serve(listener, mock));
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"redact_requests":true,"restore_redactions":true,"search_count":9,
        "providers":[{"id":"r","models":["web","other"],"upstream_names":{"web":"wire"},"endpoints":{"responses":base}}]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let change = |name: &str| -> Result<()> {
        let before = config::snapshot(root)?;
        let mut cfg = config::Config::parse(&before)?;
        cfg.web_search = name.into();
        config::save(root, &before, &cfg.to_json()?)?;
        Ok(())
    };
    let owner = config::token(root)?;
    let issue = |label: &str, model: &str, grant: &str| {
        keys::manage_scoped(
            root,
            "add",
            "",
            label,
            keys::Scope {
                models: vec![model.into()],
                mcp: vec![grant.into()],
                ..Default::default()
            },
            None,
        )
    };
    let issued = issue("Searcher", "r/web", "magpie-web-search/web_search")?;
    let key = issued["key"].as_str().unwrap();
    let id = issued["id"].as_str().unwrap();
    assert_eq!(issued["mcp"], json!(["crabforge:web-search/web_search"]));
    let denied = issue("No access", "r/other", "crabforge:web-search")?;
    let reader = issue("Reader", "r/web", "crabforge:web-search/web_fetch")?;
    assert!(issue("Bad grant", "r/web", "crabforge:web-search/bad").is_err());
    budget::edit(
        root,
        id,
        "total",
        budget::Options {
            tokens: Some(10),
            ..Default::default()
        },
    )?;
    let svc = Service::start(root).await?;
    let client = Client::default();
    let url = format!("http://{}", svc.addr);
    let rpc = |key: &str, method: &str, params: Value| {
        client
            .post(format!("{url}/mcp/magpie/web-search"))
            .bearer_auth(key)
            .body(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string())
    };
    let ask = |key: &str, args: Value| {
        rpc(
            key,
            "tools/call",
            json!({"name":"web_search","arguments":args}),
        )
        .send()
    };
    let fetch = |key: &str| {
        rpc(
            key,
            "tools/call",
            json!({"name":"web_fetch","arguments":{"url":"http://127.0.0.1/"}}),
        )
        .send()
    };
    let inventory = |key: &str| {
        client
            .get(format!("{url}/v1/crabforge/mcp/builtins"))
            .bearer_auth(key)
            .send()
    };
    assert_eq!(data(inventory(key).await?).await?["servers"], json!([]));
    change("r/web")?;
    assert_eq!(
        data(inventory(key).await?).await?["servers"][0]["path"],
        json!("/mcp/crabforge/web-search")
    );
    assert_eq!(
        data(inventory(denied["key"].as_str().unwrap()).await?).await?["servers"],
        json!([])
    );
    assert_eq!(
        rpc(&owner, "initialize", json!({}))
            .header("origin", "https://example.org")
            .send()
            .await?
            .status()
            .as_u16(),
        401
    );
    assert_eq!(
        rpc(&owner, "initialize", json!({}))
            .header("sec-fetch-mode", "cors")
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    let hello = rpc(key, "initialize", json!({})).send().await?;
    assert_eq!(hello.headers().get("mcp-session-id").unwrap().len(), 32);
    let tools = data(rpc(key, "tools/list", json!({})).send().await?).await?;
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 1);
    assert_eq!(
        tools["result"]["tools"][0]["inputSchema"]["properties"]["count"]["default"],
        json!(9)
    );
    assert_eq!(fetch(key).await?.status().as_u16(), 403);
    let read_key = reader["key"].as_str().unwrap();
    assert_eq!(
        ask(read_key, json!({"query":"no"}))
            .await?
            .status()
            .as_u16(),
        403
    );
    assert!(
        data(fetch(read_key).await?)
            .await?
            .to_string()
            .contains("public")
    );
    let q = json!({"query":"manuals","count":"1","allowed_domains":["example.org"],"blocked_domains":["old.example.org"],"search_context_size":"high"});
    let answer = data(ask(key, q.clone()).await?).await?;
    assert_eq!(answer["result"]["isError"], json!(false), "{answer}");
    let text = answer["result"]["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("https://docs.example.org/b")
            && !text.contains("old.example.org")
            && !text.contains("example.org/c"),
        "{text}"
    );
    let wire = rx.try_recv()?;
    assert_eq!(wire["model"], json!("wire"));
    assert_eq!(wire["tools"][0]["type"], json!("web_search"));
    assert_eq!(wire["tools"][0]["search_context_size"], json!("high"));
    assert_eq!(
        wire["tools"][0]["filters"]["allowed_domains"],
        json!(["example.org"])
    );
    assert!(
        wire["input"]
            .as_str()
            .unwrap()
            .contains("-site:old.example.org")
    );
    assert!(data(ask(key, q).await?).await?.to_string().contains("429"));
    assert!(rx.try_recv().is_err());
    let limits = budget::configure(root, id, "list", None, None, false)?;
    assert_eq!(limits["limits"][0]["usedTokens"], json!(10));
    assert_eq!(limits["limits"][0]["reservedTokens"], json!(0));
    let answer = data(ask(&owner, json!({"query":"mail viewer@example.org"})).await?).await?;
    assert!(
        answer.to_string().contains("viewer@example.org"),
        "{answer}"
    );
    let sent = rx.try_recv()?.to_string();
    assert!(sent.contains("⟦cf_") && !sent.contains("viewer@example.org"));
    let missing = data(ask(&owner, json!({"query":"missing"})).await?).await?;
    assert_eq!(missing["result"]["isError"], json!(true));
    rx.try_recv()?;
    let hold = tokio::spawn(ask(&owner, json!({"query":"hold"})));
    timeout(Duration::from_secs(5), rx.recv()).await?.unwrap();
    change("off")?;
    release.notify_one();
    assert_eq!(hold.await??.status().as_u16(), 403);
    assert_eq!(
        rpc(&owner, "tools/list", json!({}))
            .send()
            .await?
            .status()
            .as_u16(),
        404
    );
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn vision_mcp_routes_real_images_and_settles_the_callers_budget() -> Result<()> {
    use keys::budget;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mock = Router::new().route("/v1/chat/completions",post(move |Incoming {body,..}| {
        let request: Value = nextjson::from_slice(&body).unwrap();
        tx.send(request).unwrap();
        async move {
            ([("content-type","application/json")],json!({"model":"vendor/eye","choices":[{"index":0,"message":{"role":"assistant","content":[{"type":"thinking","text":"private"},{"type":"text","text":"reading"},{"type":"text","text":"42"}]},"finish_reason":"stop"}],"usage":{"prompt_tokens":7,"completion_tokens":3}}).to_string())
        }
    }));
    let server = tokio::spawn(serve(listener, mock));
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"providers":[{
        "id":"r","models":["blind","eye"],"upstream_names":{"*":"vendor/*"},"endpoints":{"chat":base},
        "catalog_specs":{"blind":{"modalities":{"input":["text"]}},"eye":{"modalities":{"input":["image","text"],"output":["text"]}}}
    }],"groups":{"analysis":["r/blind","r/eye"]}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let owner = config::token(root)?;
    let create = |label: &str, model: &str, grant: &str| {
        keys::manage_scoped(
            root,
            "add",
            "",
            label,
            keys::Scope {
                models: vec![model.into()],
                mcp: vec![grant.into()],
                ..Default::default()
            },
            None,
        )
    };
    let issued = create("View", "r/eye", "magpie-vision/analyze_image")?;
    let id = issued["id"].as_str().unwrap();
    let key = issued["key"].as_str().unwrap();
    assert_eq!(issued["mcp"], json!(["crabforge:vision/analyze_image"]));
    assert!(create("Invalid", "r/eye", "crabforge:vision/other").is_err());
    let blocked = create("Other", "r/blind", "crabforge:vision")?;
    let no_tool = create("No vision", "r/eye", "crabforge:memory")?;
    budget::edit(
        root,
        id,
        "total",
        budget::Options {
            tokens: Some(10),
            models: vec!["r/eye".into()],
            ..Default::default()
        },
    )?;
    let svc = Service::start(root).await?;
    let client = Client::default();
    let base = format!("http://{}", svc.addr);
    let list = |key: &str| {
        client
            .get(format!("{base}/v1/magpie/mcp"))
            .bearer_auth(key)
            .send()
    };
    let rpc = |key: &str, brand: &str, method: &str, params: Value| {
        client
            .post(format!("{base}/mcp/{brand}/vision"))
            .bearer_auth(key)
            .body(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string())
    };
    let ask = |key: &str, args: Value| {
        rpc(
            key,
            "crabforge",
            "tools/call",
            json!({"name":"analyze_image","arguments":args}),
        )
        .send()
    };
    let catalog = data(list(key).await?).await?;
    assert_eq!(catalog["servers"][0]["path"], json!("/mcp/magpie/vision"));
    assert_eq!(
        data(list(blocked["key"].as_str().unwrap()).await?).await?["servers"],
        json!([])
    );
    assert_eq!(
        ask(no_tool["key"].as_str().unwrap(), json!({}))
            .await?
            .status()
            .as_u16(),
        403
    );
    assert_eq!(
        rpc(&owner, "magpie", "tools/list", json!({}))
            .header("sec-fetch-mode", "cors")
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    let hello = rpc(
        key,
        "magpie",
        "initialize",
        json!({"protocolVersion":"2025-03-26"}),
    )
    .send()
    .await?;
    let session = hello.headers().get("mcp-session-id").unwrap().to_str()?;
    assert_eq!(session.len(), 32);
    assert!(session.bytes().all(|b| b.is_ascii_hexdigit()));
    let hello = data(hello).await?;
    let hello_again = rpc(key, "magpie", "initialize", json!({}))
        .header("mcp-session-id", "client-one")
        .send()
        .await?;
    assert_eq!(
        hello_again
            .headers()
            .get("mcp-session-id")
            .unwrap()
            .to_str()?,
        "client-one"
    );
    let bad = rpc(key, "crabforge", "initialize", json!({}))
        .header("mcp-session-id", "invalid id")
        .send()
        .await?;
    assert!(!bad.headers().contains_key("mcp-session-id"));
    assert_eq!(data(bad).await?["error"]["code"], json!(-32602));
    assert_eq!(
        hello["result"]["serverInfo"]["name"],
        json!("magpie-vision")
    );
    assert_eq!(hello["result"]["protocolVersion"], json!("2025-03-26"));
    let tools = data(
        rpc(key, "crabforge", "tools/list", json!({}))
            .send()
            .await?,
    )
    .await?;
    assert_eq!(tools["result"]["tools"][0]["name"], json!("analyze_image"));
    assert!(!tools.to_string().contains("local image path"));
    let file = root.join("image 1.png");
    std::fs::write(&file, b"\x89PNG\r\n\x1a\nfixture")?;
    let image = "data:image/png;base64,iVBORw0KGgpmaXh0dXJl";
    for bad in [
        file.to_str().unwrap(),
        "file:///tmp/image.png",
        "data:image/png;base64,YmFk",
        "relative.jpg",
        "https://u:p@example.org/",
    ] {
        let reply = data(ask(key, json!({"image":bad})).await?).await?;
        assert_eq!(reply["result"]["isError"], json!(true));
    }
    let first = format!(
        "data:image/png;base64,iVBORw0KGgph{}",
        "A".repeat(4096 - 12)
    );
    for invalid in [
        format!("{first}AA=A"),
        format!("{}==AAAA", &first[..first.len() - 2]),
        format!("{first}AB=="),
    ] {
        let reply = data(ask(key, json!({"image":invalid})).await?).await?;
        assert_eq!(reply["result"]["isError"], json!(true));
    }
    assert!(rx.try_recv().is_err());
    let args = json!({"image":image,"prompt":"What number?"});
    let result = data(ask(key, args.clone()).await?).await?;
    assert_eq!(
        result["result"]["content"][0]["text"],
        json!("reading\n42"),
        "{result}"
    );
    let actual = rx.try_recv()?;
    assert_eq!(actual["model"], json!("vendor/eye"));
    let attempts = svc.attempts().1;
    let attempt = &attempts[0];
    assert_eq!(attempt.gateway_key.as_deref(), Some("View"));
    assert_eq!(attempt.model, "r/eye");
    assert_eq!(attempt.sent_model.as_deref(), Some("vendor/eye"));
    assert_eq!(attempt.tokens.as_ref().unwrap().input, Some(7));
    assert_eq!(
        actual["messages"][1]["content"][0]["text"],
        json!("What number?")
    );
    assert_eq!(
        actual["messages"][1]["content"][1]["image_url"]["url"],
        json!(image)
    );
    let spent = data(ask(key, args).await?).await?;
    assert!(spent.to_string().contains("429"), "{spent}");
    assert!(rx.try_recv().is_err());
    let limits = budget::configure(root, id, "list", None, None, false)?;
    assert_eq!(limits["limits"][0]["usedTokens"], json!(10));
    assert_eq!(limits["limits"][0]["reservedTokens"], json!(0));
    let alias = keys::manage(root, "add", "", "Alias", vec![], vec![])?;
    keys::manage(
        root,
        "aliases",
        alias["id"].as_str().unwrap(),
        r#"{"r/eye":"r/blind"}"#,
        vec![],
        vec![],
    )?;
    let reply = data(ask(alias["key"].as_str().unwrap(), json!({"image":image})).await?).await?;
    assert!(reply.to_string().contains("reading"), "{reply}");
    assert_eq!(rx.try_recv()?["model"], json!("vendor/eye"));
    let change = |id: &str| -> Result<()> {
        let before = config::snapshot(root)?;
        let mut cfg = config::Config::parse(&before)?;
        cfg.vision = id.into();
        config::save(root, &before, &cfg.to_json()?)?;
        Ok(())
    };
    change("group/analysis")?;
    assert_eq!(data(list(key).await?).await?["servers"], json!([]));
    let uri = url::Url::from_file_path(&file).unwrap();
    let answer = data(ask(&owner, json!({"image":uri.as_str()})).await?).await?;
    assert!(answer.to_string().contains("reading"), "{answer}");
    let actual = rx.try_recv()?;
    assert_eq!(actual["model"], json!("vendor/eye"));
    assert_eq!(
        actual["messages"][1]["content"][1]["image_url"]["url"],
        json!(image)
    );
    let remote = "https://example.org/image.png";
    data(ask(&owner, json!({"image":remote})).await?).await?;
    assert_eq!(
        rx.try_recv()?["messages"][1]["content"][1]["image_url"]["url"],
        json!(remote)
    );
    std::fs::OpenOptions::new()
        .write(true)
        .open(&file)?
        .set_len(20 * 1024 * 1024 + 1)?;
    let oversized = data(ask(&owner, json!({"image":uri.as_str()})).await?).await?;
    assert!(oversized.to_string().contains("20 MiB"));
    change("off")?;
    assert_eq!(
        ask(&owner, json!({"image":image})).await?.status().as_u16(),
        404
    );
    assert!(rx.try_recv().is_err());
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn vision_mcp_revalidates_queued_and_submitted_calls_and_releases_cancelled_uploads()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let release = Arc::new(Notify::new());
    let gate = release.clone();
    let mock=Router::new().route("/v1/chat/completions", post(move |Incoming{body,..}| {
        let gate=gate.clone();
        let request:Value=nextjson::from_slice(&body).unwrap();
        let prompt=request["messages"][1]["content"][0]["text"].as_str().unwrap().to_owned();
        tx.send((prompt.clone(),body.len())).unwrap();
        async move {
            if prompt=="hold" {gate.notified().await;}
            ([("content-type","application/json")], json!({"choices":[{"message":{"role":"assistant","content":prompt},"finish_reason":"stop"}]}).to_string())
        }
    }));
    let server = tokio::spawn(serve(listener, mock));
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"redact_requests":true,"restore_redactions":true,
        "providers":[{"id":"p","models":["m"],"endpoints":{"chat":format!("http://{addr}/v1")},"max_concurrency":1,"queue_wait":30,
        "catalog_specs":{"m":{"modalities":{"input":["image","text"]}}}}]});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let owner = config::token(root)?;
    let issued = keys::manage(root, "add", "", "Viewer", vec![], vec![])?;
    let key = issued["key"].as_str().unwrap();
    let svc = Service::start(root).await?;
    let client = Client::default();
    let post_rpc = |token: &str, session: &str, rpc: Value| {
        client
            .post(format!("http://{}/mcp/crabforge/vision", svc.addr))
            .bearer_auth(token)
            .header("mcp-session-id", session)
            .body(rpc.to_string())
            .send()
    };
    let call = |token: &str, id: u64, prompt: &str, image: &str| {
        post_rpc(
            token,
            "viewer",
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"analyze_image","arguments":{"image":image,"prompt":prompt}}}),
        )
    };
    let small = "https://example.org/photo.png";
    let wait = async |n: u64| -> Result<()> {
        timeout(Duration::from_secs(15), async {
            loop {
                let state = data(
                    client
                        .get(format!("http://{}/v1/crabforge/concurrency", svc.addr))
                        .bearer_auth(&owner)
                        .send()
                        .await?,
                )
                .await?;
                if state["data"]["p"]["waiting"].as_u64() == Some(n) {
                    return Ok(());
                }
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
        })
        .await?
    };
    let hold = tokio::spawn(post_rpc(
        &owner,
        "other",
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"analyze_image","arguments":{"image":small,"prompt":"hold"}}}),
    ));
    assert_eq!(
        timeout(Duration::from_secs(5), rx.recv()).await?.unwrap().0,
        "hold"
    );
    let image = format!(
        "data:image/png;base64,iVBORw0KGgph{}",
        "A".repeat(8 * 1024 * 1024)
    );
    let large = tokio::spawn(call(&owner, 2, "mail viewer@example.org", &image));
    wait(1).await?;
    svc.reload_model_catalog()?;
    assert_eq!(call(key, 3, "full", small).await?.status().as_u16(), 429);
    let cancel =
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":2}});
    assert_eq!(
        post_rpc(key, "viewer", cancel.clone())
            .await?
            .status()
            .as_u16(),
        202
    );
    assert_eq!(
        post_rpc(&owner, "unrelated", cancel.clone())
            .await?
            .status()
            .as_u16(),
        202
    );
    assert_eq!(
        post_rpc(&owner, "viewer", cancel).await?.status().as_u16(),
        202
    );
    let cancelled = data(timeout(Duration::from_secs(4), large).await???).await?;
    assert_eq!(cancelled["error"]["code"], json!(-32800));
    wait(0).await?;
    assert!(!hold.is_finished());
    let queued = tokio::spawn(call(&owner, 8, "text only", small));
    wait(1).await?;
    let previous = config::snapshot(root)?;
    let mut changed = config::Config::parse(&previous)?;
    changed.providers[0]
        .catalog_specs
        .get_mut("m")
        .unwrap()
        .modalities
        .as_mut()
        .unwrap()
        .input
        .retain(|s| s != "image");
    config::save(root, &previous, &changed.to_json()?)?;
    svc.reload_model_catalog()?;
    let withdrawn = data(timeout(Duration::from_secs(5), queued).await???).await?;
    assert!(withdrawn.to_string().contains("503"), "{withdrawn}");
    assert!(rx.try_recv().is_err());
    config::save(root, &config::snapshot(root)?, &previous)?;
    svc.reload_model_catalog()?;
    let queued = tokio::spawn(call(key, 4, "revoked", small));
    wait(1).await?;
    keys::manage(
        root,
        "mcp",
        issued["id"].as_str().unwrap(),
        "",
        vec!["none".into()],
        vec![],
    )?;
    assert_eq!(
        timeout(Duration::from_secs(6), queued)
            .await???
            .status()
            .as_u16(),
        403
    );
    let queued = tokio::spawn(call(&owner, 5, "disabled", small));
    wait(1).await?;
    let previous = config::snapshot(root)?;
    let mut changed = config::Config::parse(&previous)?;
    changed.vision = "off".into();
    config::save(root, &previous, &changed.to_json()?)?;
    release.notify_one();
    assert_eq!(
        timeout(Duration::from_secs(5), hold)
            .await???
            .status()
            .as_u16(),
        403
    );
    assert_eq!(
        timeout(Duration::from_secs(5), queued)
            .await???
            .status()
            .as_u16(),
        403
    );
    assert!(rx.try_recv().is_err());
    config::save(root, &config::snapshot(root)?, &previous)?;
    let answer = data(call(&owner, 6, "mail viewer@example.org", &image).await?).await?;
    assert_eq!(
        answer["result"]["content"][0]["text"],
        json!("mail viewer@example.org"),
        "{answer}"
    );
    let (masked, len) = rx.try_recv()?;
    assert!(masked.contains("⟦cf_") && !masked.contains("viewer@example.org"));
    assert!(len > 8 * 1024 * 1024);
    // Masking is a gateway startup setting. Catalog reloads preserve it.
    svc.stop().await;
    let previous = config::snapshot(root)?;
    let mut changed = config::Config::parse(&previous)?;
    changed.restore_redactions = false;
    config::save(root, &previous, &changed.to_json()?)?;
    let svc = Service::start(root).await?;
    let answer = data(client.post(format!("http://{}/mcp/crabforge/vision",svc.addr)).bearer_auth(&owner)
        .body(json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"analyze_image","arguments":{"image":small,"prompt":"mail viewer@example.org"}}}).to_string())
        .send().await?).await?;
    assert_eq!(
        answer["result"]["content"][0]["text"],
        json!("mail [REDACTED]")
    );
    assert_eq!(rx.try_recv()?.0, "mail [REDACTED]");
    svc.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn settings_mcp_protects_the_local_catalog_and_validates_each_edit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let models = (0..512).map(|n| format!("chat-{n}")).collect::<Vec<_>>();
    let cfg = json!({"listen":"127.0.0.1:0","mcp_router":true,"providers":[{
        "id":"office","models":models,"endpoints":{"chat":"http://127.0.0.1:1/never-share/v1"},
        "key_env":"PRIVATE_FIXTURE_KEY","contexts":{"chat-0":12345},
        "model_reasoning_levels":{"chat-0":["low","high"]}}],
        "groups":{"review":["office/chat-0"]},"group_labels":{"review":"Review Daily"},
        "group_notes":{"review":"sensitive note"}});
    config::save(root, &config::snapshot(root)?, &cfg.to_string())?;
    let token = config::token(root)?;
    let guest = keys::manage(root, "add", "", "guest", vec![], vec![])?;
    let guest = guest["key"].as_str().unwrap();
    let gateway = Service::start(root).await?;
    let client = Client::default();
    let request = |key: &str, brand: &str, body: Value| {
        client
            .post(format!("http://{}/mcp/{brand}/settings", gateway.addr))
            .bearer_auth(key)
            .body(body.to_string())
    };
    let call = |name: &str, args: Value| json!({"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":name,"arguments":args}});
    let payload = |v: &Value| -> Value {
        assert_eq!(v.pointer("/result/isError"), Some(&json!(false)), "{v}");
        nextjson::from_str(v["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    for key in [&token[..], guest] {
        let inventory = data(
            client
                .get(format!("http://{}/v1/magpie/mcp", gateway.addr))
                .bearer_auth(key)
                .send()
                .await?,
        )
        .await?;
        assert_eq!(
            inventory["servers"]
                .to_string()
                .contains("/mcp/magpie/settings"),
            key == token
        );
    }
    let edit = call("set_setting", json!({"key":"groupPatience","value":18}));
    for blocked in [
        request(guest, "magpie", edit.clone()),
        request(&token, "crabforge", edit.clone()).header("origin", "app://obsidian.md"),
        request(&token, "magpie", edit.clone()).header("sec-fetch-site", "same-origin"),
    ] {
        assert_eq!(blocked.send().await?.status(), StatusCode::FORBIDDEN);
    }
    let list = data(
        request(
            &token,
            "crabforge",
            json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        )
        .send()
        .await?,
    )
    .await?;
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 5);
    let invoke = |body| request(&token, "magpie", body).send();
    let initial = config::snapshot(root)?;
    let info = payload(&data(invoke(call("get_config", json!({}))).await?).await?);
    assert_eq!(info["providers"][0]["models"], json!(512));
    assert_eq!(info["groups"][0]["members"], json!(["office/chat-0"]));
    for secret in [
        "never-share",
        "PRIVATE_FIXTURE_KEY",
        "sensitive note",
        &token,
    ] {
        assert!(!info.to_string().contains(secret));
    }
    for (args, count, more) in [
        (json!({"query":"Chat OFfice"}), 100, 412),
        (json!({"query":"CHAT office","limit":"900"}), 500, 12),
        (json!({"query":"daily GROUP"}), 1, 0),
    ] {
        let page = payload(&data(invoke(call("list_models", args)).await?).await?);
        assert_eq!(page["models"].as_array().unwrap().len(), count);
        assert_eq!(page["more"], json!(more));
        if count == 100 {
            assert_eq!(page["models"][0]["context"], json!(12345));
            assert_eq!(page["models"][0]["efforts"], json!(["low", "high"]));
        }
    }
    let rows =
        payload(&data(invoke(call("list_settings", json!({"query":"patience"}))).await?).await?);
    assert_eq!(rows[0]["key"], json!("groupPatience"));
    assert_eq!(rows[0]["default"], json!(-1));
    for (key, value) in [
        ("shareLan", json!(true)),
        ("mcpRouter", json!(false)),
        ("providers", json!([])),
        ("vision", json!("office/hidden")),
        ("searcherThen", json!(["office", "provider:office"])),
        ("groupPatience", json!(241)),
        ("classifyTimeout", json!(1.5)),
        ("searchFirst", json!("bad")),
    ] {
        let reply =
            data(invoke(call("set_setting", json!({"key":key,"value":value}))).await?).await?;
        assert_eq!(
            reply.pointer("/result/isError"),
            Some(&json!(true)),
            "{key}: {reply}"
        );
    }
    let duplicate = edit
        .to_string()
        .replace("\"key\":", r#""key":"shareLan","k\u0065y":"#);
    let rejected = data(
        client
            .post(format!("http://{}/mcp/crabforge/settings", gateway.addr))
            .bearer_auth(&token)
            .body(duplicate)
            .send()
            .await?,
    )
    .await?;
    assert_eq!(rejected["error"]["code"], json!(-32700));
    let extra = call(
        "set_setting",
        json!({"key":"searchCount","value":5,"path":"private-fixture"}),
    );
    let rejected = data(invoke(extra).await?).await?;
    assert_eq!(rejected["error"]["code"], json!(-32602));
    assert!(!rejected.to_string().contains("private-fixture"));
    assert_eq!(config::snapshot(root)?, initial);
    let result = payload(&data(invoke(edit.clone()).await?).await?);
    assert_eq!(result["changed"], json!(true));
    assert_eq!(result["restart"], json!(false));
    assert_eq!(config::load(root)?.default_group_patience, 18);
    assert_eq!(
        payload(&data(invoke(edit).await?).await?)["changed"],
        json!(false)
    );
    let reset = call("set_setting", json!({"key":"groupPatience","value":null}));
    assert_eq!(
        payload(&data(invoke(reset).await?).await?)["value"],
        json!(-1)
    );
    assert_eq!(config::snapshot(root)?, initial);
    for (key, value) in [
        ("searchApiPlan", json!("brave+tavily,exa")),
        ("searchCount", json!(7)),
        ("searchFirst", json!("api")),
        ("vision", json!("group/review")),
        ("searcherThen", json!(["office/chat-0", "group/review"])),
    ] {
        let reply =
            data(invoke(call("set_setting", json!({"key":key,"value":value}))).await?).await?;
        assert_eq!(payload(&reply)["value"], value);
    }
    let saved = config::load(root)?;
    assert_eq!(saved.search_api_plan, "brave+tavily,exa");
    assert_eq!(saved.search_count, Some(7));
    assert_eq!(saved.searcher_then, ["office/chat-0", "group/review"]);
    gateway.stop().await;
    Ok(())
}

#[tokio::test]
async fn settings_mcp_cancelled_writes_cannot_resume_after_unlock() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let key = config::token(root)?;
    let service = Service::start(root).await?;
    let lock = std::fs::File::open(root.join("settings.lock"))?;
    lock.lock()?;
    let client = Client::default();
    let send = |body: Value| {
        client
            .post(format!("http://{}/mcp/crabforge/settings", service.addr))
            .header("mcp-session-id", "editor")
            .bearer_auth(&key)
            .body(body.to_string())
            .send()
    };
    let edit = |id| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"set_setting","arguments":{"key":"searchCount","value":10}}});
    let saving = send(edit(4));
    tokio::pin!(saving);
    let cancelled = timeout(Duration::from_secs(5),async {
        loop {
            tokio::select! {
                result=&mut saving => break result,
                _=tokio::time::sleep(Duration::from_millis(30)) => {
                    let cancel = json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":4}});
                    assert_eq!(send(cancel).await?.status().as_u16(),202);
                }
            }
        }
    }).await??;
    assert_eq!(data(cancelled).await?["error"]["code"], json!(-32800));
    drop(lock);
    let applied = data(send(edit(5)).await?).await?;
    let result: Value =
        nextjson::from_str(applied["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(result["previous"].is_null());
    assert_eq!(result["changed"], json!(true));
    service.stop().await;
    Ok(())
}

#[tokio::test]
async fn ambiguous_mcp_messages_cannot_write_memory_over_http_or_stdio() -> Result<()> {
    use crabforge_core::memory;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let gateway = Service::start(root).await?;
    let token = config::token(root)?;
    let client = Client::default();
    let post = |body: &str| {
        client
            .post(format!("http://{}/mcp/crabforge/memory", gateway.addr))
            .bearer_auth(&token)
            .body(body)
    };
    let valid = r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"memory_save","arguments":{"scope":"global","text":"Test note"}}}"#;
    for (wire, code) in [
        (
            valid.replace(r#""name""#, r#""name":"memory_search","n\u0061me""#),
            -32700,
        ),
        (
            valid.replace(r#""text""#, r#""text":"other","text""#),
            -32700,
        ),
        (valid.replace(r#""id":7"#, r#""id":7.5"#), -32600),
        (valid.replace(r#""id":7"#, r#""id":7,"result":{}"#), -32600),
    ] {
        let mut stdout = Vec::new();
        memory::mcp::serve(root, None, None, wire.as_bytes(), &mut stdout)?;
        let local: Value = nextjson::from_slice(&stdout).unwrap();
        let http = data(post(&wire).send().await?).await?;
        for reply in [local, http] {
            assert_eq!(reply.pointer("/error/code"), Some(&json!(code)), "{reply}");
            assert!(reply["id"].is_null());
        }
    }
    let conflict = post(valid)
        .header("mcp-session-id", "client-one")
        .header("mcp-session-id", "client-two")
        .send()
        .await?;
    assert_eq!(data(conflict).await?["error"]["code"], json!(-32602));
    assert_eq!(memory::search(root, Default::default())?.total, 0);
    assert!(
        data(post(valid).send().await?)
            .await?
            .pointer("/result/structuredContent/id")
            .is_some()
    );
    assert_eq!(memory::search(root, Default::default())?.total, 1);
    gateway.stop().await;
    Ok(())
}

#[tokio::test]
async fn builtin_memory_is_scoped_to_the_key_project_and_initialized_client() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let owner = config::token(root)?;
    let create = |label: &str, grant: &str| {
        keys::manage_scoped(
            root,
            "add",
            "",
            label,
            keys::Scope {
                models: vec!["none".into()],
                mcp: vec![grant.into()],
                ..Default::default()
            },
            None,
        )
    };
    let full = create("Laptop", "magpie-memory")?;
    let id = full["id"].as_str().unwrap();
    let key = full["key"].as_str().unwrap();
    let edit = |action: &str, id: &str| keys::manage(root, action, id, "", vec![], vec![]);
    let service = Service::start(root).await?;
    let base = format!("http://{}", service.addr);
    let client = Client::default();
    let directory = |token: &str, path: &str| {
        client
            .get(format!("{base}/v1/{path}"))
            .bearer_auth(token)
            .send()
    };
    let rpc = |token: &str, brand: &str, method: &str, params: Value| {
        client
            .post(format!("{base}/mcp/{brand}/memory"))
            .bearer_auth(token)
            .body(json!({"jsonrpc":"2.0","id":2,"method":method,"params":params}).to_string())
    };
    assert_eq!(
        data(directory(key, "magpie/mcp").await?).await?["servers"],
        json!([])
    );
    assert_eq!(
        rpc(key, "magpie", "tools/list", json!({}))
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    assert_eq!(
        data(directory(&owner, "crabforge/mcp/builtins").await?).await?["servers"][0]["name"],
        json!("crabforge-memory")
    );
    edit("memory-on", id)?;
    let list = data(directory(key, "magpie/mcp").await?).await?;
    assert_eq!(list["servers"][0]["path"], json!("/mcp/magpie/memory"));
    assert_eq!(list["signedIn"], json!([]));
    assert_eq!(
        data(directory(key, "crabforge/mcp").await?).await?,
        json!([])
    );
    assert_eq!(
        rpc(key, "magpie", "tools/list", json!({}))
            .header("sec-fetch-site", "same-origin")
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    let hello = rpc(
        key,
        "magpie",
        "initialize",
        json!({"protocolVersion":"2025-06-18","clientInfo":{"name":"codex-mcp-client"}}),
    )
    .send()
    .await?
    .error_for_status()?;
    let session = hello
        .headers()
        .get("mcp-session-id")
        .unwrap()
        .to_str()?
        .to_owned();
    assert_eq!(
        data(hello).await?["result"]["serverInfo"]["name"],
        list["servers"][0]["name"]
    );
    let call = |token: &str, tool: &str, args: Value| {
        rpc(
            token,
            "crabforge",
            "tools/call",
            json!({"name":tool,"arguments":args}),
        )
        .header("mcp-session-id", &session)
        .header("x-magpie-memory-project-key", "dir:/workspace")
        .header("x-magpie-cwd", root.to_str().unwrap())
        .send()
    };
    let ctx = data(call(key, "memory_context", json!({})).await?).await?;
    let context = &ctx["result"]["structuredContent"];
    assert_eq!(context["agent"]["id"], json!("codex"));
    assert_eq!(
        context["project"]["key"],
        json!(format!("dir:remote:{id}:/workspace"))
    );
    let save = json!({"text":"Use the nightly build.","scope":"project","tags":"Release，Desktop"});
    let saved = data(call(key, "memory_save", save.clone()).await?).await?;
    let note = &saved["result"]["structuredContent"]["id"];
    assert_eq!(
        data(call(key, "memory_save", save).await?).await?["result"]["structuredContent"]["id"],
        *note
    );
    let search = json!({"tags":["release","desktop"],"limit":"1"});
    assert_eq!(
        data(call(key, "memory_search", search.clone()).await?).await?["result"]["structuredContent"]
            ["total"],
        json!(1)
    );
    let other = create("Other", "crabforge:memory/memory_search")?;
    let other_key = other["key"].as_str().unwrap();
    edit("memory-on", other["id"].as_str().unwrap())?;
    let tools = data(
        rpc(other_key, "magpie", "tools/list", json!({}))
            .send()
            .await?,
    )
    .await?;
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 1);
    assert_eq!(tools["result"]["tools"][0]["name"], json!("memory_search"));
    assert_eq!(
        call(other_key, "memory_save", json!({"text":"Forbidden"}))
            .await?
            .status()
            .as_u16(),
        403
    );
    let hidden = data(call(other_key, "memory_search", search.clone()).await?).await?;
    assert_eq!(hidden["result"]["structuredContent"]["total"], json!(0));
    assert!(!hidden.to_string().contains("agent:codex"));
    let hidden = data(
        call(
            other_key,
            "memory_search",
            json!({"project":context["project"]["key"]}),
        )
        .await?,
    )
    .await?;
    assert_eq!(hidden["result"]["structuredContent"]["total"], json!(0));
    let forgotten = data(call(key, "memory_forget", json!({"id":note})).await?).await?;
    assert_eq!(
        forgotten["result"]["structuredContent"]["status"],
        json!("archived")
    );
    assert_eq!(
        data(call(key, "memory_search", search).await?).await?["result"]["structuredContent"]["total"],
        json!(0)
    );
    let uri = url::Url::from_directory_path(root).unwrap();
    let ctx = data(rpc(&owner,"magpie","tools/call",json!({"name":"memory_context","_meta":{"magpie/client":"claude-code","magpie/roots":[uri.as_str()]}})).send().await?).await?;
    assert_eq!(
        ctx["result"]["structuredContent"]["agent"]["id"],
        json!("claude")
    );
    assert_eq!(
        ctx["result"]["structuredContent"]["project"]["key"],
        json!(crabforge_core::memory::project_key(root)?)
    );
    keys::manage(root, "issuer", id, "on", vec![], vec![])?;
    let child = keys::issue(
        root,
        Some(id),
        keys::Issue {
            ttl: "1h".into(),
            ..Default::default()
        },
    )?;
    assert!(edit("memory-on", child["id"].as_str().unwrap()).is_err());
    assert_eq!(
        call(child["key"].as_str().unwrap(), "memory_context", json!({}))
            .await?
            .status()
            .as_u16(),
        403
    );
    library::edit(
        root,
        library::Edit::Save {
            name: "magpie-memory".into(),
            expected: None,
            source: json!({"transport":"http","url":"http://127.0.0.1:1/mcp"}).to_string(),
        },
    )?;
    let collision = create("Library", "magpie-memory")?;
    edit("memory-on", collision["id"].as_str().unwrap())?;
    assert_eq!(
        call(
            collision["key"].as_str().unwrap(),
            "memory_context",
            json!({})
        )
        .await?
        .status()
        .as_u16(),
        403
    );
    assert_eq!(
        data(directory(key, "crabforge/mcp").await?).await?,
        json!([])
    );
    edit("memory-off", id)?;
    assert_eq!(
        call(key, "memory_context", json!({}))
            .await?
            .status()
            .as_u16(),
        403
    );
    service.stop().await;
    Ok(())
}

#[tokio::test]
async fn memory_grant_revocation_prevents_a_waiting_write() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let issued = keys::manage(root, "add", "", "Memory", vec![], vec![])?;
    let id = issued["id"].as_str().unwrap();
    keys::manage(root, "memory-on", id, "", vec![], vec![])?;
    let service = Service::start(root).await?;
    let lock = std::fs::File::create(root.join("memory.lock"))?;
    lock.lock()?;
    assert!(!root.join("memory").exists());
    let saving = tokio::spawn(Client::default().post(format!("http://{}/mcp/magpie/memory",service.addr))
        .bearer_auth(issued["key"].as_str().unwrap())
        .body(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"memory_save","arguments":{"text":"Must not persist"}}}).to_string()).send());
    // lock_store creates the directory only after the first authorization check.
    timeout(Duration::from_secs(5), async {
        while !root.join("memory").exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await?;
    keys::manage(root, "memory-off", id, "", vec![], vec![])?;
    drop(lock);
    assert_eq!(saving.await??.status().as_u16(), 403);
    assert_eq!(std::fs::read_dir(root.join("memory"))?.count(), 0);
    service.stop().await;
    Ok(())
}

#[tokio::test]
async fn cancelled_memory_writes_release_capacity_before_the_store_unlocks() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let owner = config::token(root)?;
    let service = Service::start(root).await?;
    let lock = std::fs::File::create(root.join("memory.lock"))?;
    lock.lock()?;
    let client = Client::default();
    let send = |body: Value| {
        client
            .post(format!("http://{}/mcp/crabforge/memory", service.addr))
            .bearer_auth(&owner)
            .body(body.to_string())
            .send()
    };
    for id in 0..10 {
        let saving = tokio::spawn(send(
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"memory_save","arguments":{"text":"cancel before unlocking"}}}),
        ));
        timeout(Duration::from_secs(5), async {
            while !root.join("memory").exists() {
                assert!(
                    !saving.is_finished(),
                    "cancelled writes retained all dispatch slots"
                );
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await?;
        assert_eq!(send(json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":id}})).await?.status().as_u16(),202);
        let cancelled = data(timeout(Duration::from_secs(2), saving).await???).await?;
        assert_eq!(cancelled["error"]["code"], json!(-32800));
        std::fs::remove_dir(root.join("memory"))?;
    }
    drop(lock);
    let saved = data(send(json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"memory_save","arguments":{"text":"after unlock"}}})).await?).await?;
    assert_eq!(
        saved["result"]["structuredContent"]["text"],
        json!("after unlock")
    );
    assert_eq!(std::fs::read_dir(root.join("memory"))?.count(), 1);
    service.stop().await;
    Ok(())
}

#[tokio::test]
async fn slow_mcp_uploads_exhaust_only_their_own_gateway() -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let homes = [tempfile::tempdir()?, tempfile::tempdir()?];
    for home in &homes {
        config::save(
            home.path(),
            &config::snapshot(home.path())?,
            r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
        )?;
    }
    let first = Service::start(homes[0].path()).await?;
    let second = Service::start(homes[1].path()).await?;
    let key = config::token(homes[0].path())?;
    let head = format!(
        "POST /mcp/crabforge/hub HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {key}\r\nExpect: 100-continue\r\nContent-Length: 2\r\nConnection: close\r\n\r\n",
        first.addr
    );
    let mut uploads = Vec::new();
    for _ in 0..8 {
        let mut stream = tokio::net::TcpStream::connect(first.addr).await?;
        stream.write_all(head.as_bytes()).await?;
        let mut interim = [0; 25];
        timeout(Duration::from_secs(5), stream.read_exact(&mut interim)).await??;
        assert_eq!(&interim, b"HTTP/1.1 100 Continue\r\n\r\n");
        uploads.push(stream);
    }
    let client = Client::default();
    let directory = |service: &Service, key: &str| {
        client
            .get(format!("http://{}/v1/crabforge/mcp", service.addr))
            .bearer_auth(key)
            .send()
    };
    first.reload_model_catalog()?;
    assert_eq!(directory(&first, &key).await?.status().as_u16(), 429);
    directory(&second, &config::token(homes[1].path())?)
        .await?
        .error_for_status()?;
    let mut finishing = uploads.pop().unwrap();
    finishing.write_all(b"{}").await?;
    timeout(
        Duration::from_secs(5),
        finishing.read_to_end(&mut Vec::new()),
    )
    .await??;
    directory(&first, &key).await?.error_for_status()?;
    drop(uploads);
    first.stop().await;
    second.stop().await;
    Ok(())
}

#[tokio::test]
async fn http_mcp_scopes_cover_hub_direct_pagination_and_session_reuse() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let initializations = Arc::new(AtomicUsize::new(0));
    let starts = initializations.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let app = Router::new().route(
        "/rpc",
        post(move |Incoming { headers, body, .. }| {
            let starts = starts.clone();
            let observed = observed.clone();
            async move {
                assert_eq!(headers.get("authorization").unwrap().to_str().unwrap(), "Bearer server-private");
                let request: Value = nextjson::from_slice(&body).unwrap();
                let method = request["method"].as_str().unwrap();
                let session = if method == "initialize" {
                    assert!(!headers.contains_key("mcp-session-id"));
                    starts.fetch_add(1, Ordering::SeqCst) + 1
                } else {
                    assert_eq!(headers.get("mcp-protocol-version").unwrap().to_str().unwrap(), "2025-06-18");
                    headers.get("mcp-session-id").unwrap().to_str().unwrap().parse().unwrap()
                };
                let result = match method {
                    "initialize" => {
                        json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}}})
                    }
                    "notifications/initialized" => json!({}),
                    "tools/list" if request["params"].get("cursor").is_none() => {
                        json!({"tools":[{"name":"private"}],"nextCursor":"more"})
                    }
                    "tools/list" => {
                        json!({"tools":[{"name":"read","inputSchema":{"type":"object"}}]})
                    }
                    "tools/call" => {
                        assert_eq!(request["params"]["name"], json!("read"));
                        observed.fetch_add(1, Ordering::SeqCst);
                        json!({"content":[{"type":"text","text":format!("session-{session}")}]})
                    }
                    _ => panic!("unexpected method"),
                };
                let reply = json!({"jsonrpc":"2.0","id":request.get("id"),"result":result});
                let (media, wire) = if method == "tools/call" {
                    ("text/event-stream", format!("data: {{\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}}\n\ndata: {reply}\n\n"))
                } else {
                    ("application/json", reply.to_string())
                };
                (
                    [
                        ("content-type", media.to_owned()),
                        ("mcp-session-id", session.to_string()),
                    ],
                    wire,
                )
            }
        }),
    );
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    for id in ["files", "hidden"] {
        library::edit(root,library::Edit::Save{name:id.into(),expected:None,source:json!({"transport":"http","url":url,"headers":{"Authorization":"Bearer server-private"}}).to_string()})?;
    }
    let service = Service::start(root).await?;
    let client = Client::default();
    let base = format!("http://{}", service.addr);
    for i in 1..=2 {
        let issued = keys::manage_scoped(
            root,
            "add",
            "",
            "Test",
            keys::Scope {
                mcp: vec!["files/read".into()],
                ..Default::default()
            },
            None,
        )?;
        let parent = issued["id"].as_str().unwrap();
        let child = if i == 2 {
            keys::manage(root, "issuer", parent, "on", vec![], vec![])?;
            Some(keys::issue(
                root,
                Some(parent),
                keys::Issue {
                    ttl: "1h".into(),
                    ..Default::default()
                },
            )?)
        } else {
            None
        };
        let key = child.as_ref().unwrap_or(&issued)["key"].as_str().unwrap();
        let send = |server: &str, method: &str, params: Value| {
            client
                .post(format!("{base}/mcp/{server}"))
                .bearer_auth(key)
                .header("mcp-session-id", "client-secret")
                .body(json!({"id":56,"jsonrpc":"2.0","method":method,"params":params}).to_string())
                .send()
        };
        let directory = client
            .get(format!("{base}/v1/crabforge/mcp"))
            .bearer_auth(key)
            .send()
            .await?
            .text()
            .await?;
        assert_eq!(directory, r#"["files"]"#);
        assert_eq!(
            send("run/hidden", "tools/list", json!({}))
                .await?
                .status()
                .as_u16(),
            403
        );
        let limits = client
            .get(format!("{base}/v1/magpie/limit"))
            .bearer_auth(key)
            .send()
            .await?
            .text()
            .await?;
        assert!(limits.contains("files/read"));
        for (path, prefix) in [
            ("files", ""),
            ("run/files", ""),
            ("crabforge/hub", "files__"),
        ] {
            let list = send(path, "tools/list", json!({}))
                .await?
                .error_for_status()?
                .text()
                .await?;
            assert!(
                list.contains(&format!("{prefix}read")) && !list.contains("private"),
                "{list}"
            );
            assert_eq!(
                send(
                    path,
                    "tools/call",
                    json!({"name":format!("{prefix}private")})
                )
                .await?
                .status()
                .as_u16(),
                403
            );
            let call = send(path, "tools/call", json!({"name":format!("{prefix}read")}))
                .await?
                .error_for_status()?;
            assert!(!call.headers().contains_key("mcp-session-id"));
            let result = call.text().await?;
            assert!(result.contains(&format!("session-{i}")), "{result}");
        }
        assert_eq!(initializations.load(Ordering::SeqCst), i);
        assert_eq!(calls.load(Ordering::SeqCst), 3 * i);
        if i == 2 {
            keys::manage(root, "mcp", parent, "", vec!["none".into()], vec![])?;
            assert_eq!(
                send("files", "tools/call", json!({"name":"read"}))
                    .await?
                    .status()
                    .as_u16(),
                403
            );
            assert_eq!(calls.load(Ordering::SeqCst), 3 * i);
        }
    }
    // An unrestricted caller is still bound by the server's own policy, and
    // changing the saved switch must take effect in the running service.
    let edit_server = |id: &str, options: Value| -> Result<()> {
        let rows: Value = nextjson::from_str(&library::edit(root, library::Edit::Read)?).unwrap();
        let row = rows["servers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"].as_str() == Some(id))
            .unwrap();
        let mut cfg = row["server"]["config"].clone();
        cfg.as_object_mut()
            .unwrap()
            .extend(options.as_object().unwrap().clone());
        library::edit(
            root,
            library::Edit::Save {
                name: id.into(),
                expected: Some(row["revision"].as_str().unwrap().into()),
                source: cfg.to_string(),
            },
        )?;
        Ok(())
    };
    edit_server("hidden", json!({"hidden":true}))?;
    edit_server(
        "files",
        json!({"disabled_tools":["private"],"keep_alive":true}),
    )?;
    let owner = config::token(root)?;
    let send = |server: &str, method: &str, tool: &str| {
        client
            .post(format!("{base}/mcp/{server}"))
            .bearer_auth(&owner)
            .body(
                json!({"id":7,"jsonrpc":"2.0","method":method,"params":{"name":tool}}).to_string(),
            )
            .send()
    };
    assert_eq!(
        send("hidden", "tools/list", "").await?.status().as_u16(),
        404
    );
    for (path, prefix) in [
        ("files", ""),
        ("run/files", ""),
        ("crabforge/hub", "files__"),
    ] {
        let list = send(path, "tools/list", "").await?.text().await?;
        assert!(
            list.contains(&format!("{prefix}read")) && !list.contains("private"),
            "{list}"
        );
        assert_eq!(
            send(path, "tools/call", &format!("{prefix}private"))
                .await?
                .status()
                .as_u16(),
            403
        );
    }
    assert_eq!(calls.load(Ordering::SeqCst), 6);
    assert_eq!(initializations.load(Ordering::SeqCst), 3);
    for on in [false, true] {
        config::save_and_sync_projects(
            root,
            &config::snapshot(root)?,
            &json!({"listen":"127.0.0.1:0","mcp_router":on}).to_string(),
        )?;
        assert_eq!(
            send("files", "tools/list", "").await?.status().as_u16(),
            if on { 200 } else { 404 }
        );
    }
    assert_eq!(initializations.load(Ordering::SeqCst), 4);
    edit_server("files", json!({"hub":"direct"}))?;
    assert_eq!(
        send("files", "tools/call", "read").await?.status().as_u16(),
        404
    );
    assert_eq!(
        send("crabforge/hub", "tools/call", "files__read")
            .await?
            .status()
            .as_u16(),
        403
    );
    assert_eq!(calls.load(Ordering::SeqCst), 6);
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn hub_discovers_in_parallel_and_discards_unfinished_servers_before_resolving_names()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let ready = Arc::new(Notify::new());
    let app = Router::new().route(
        "/rpc",
        post(move |Incoming { headers, body, .. }| {
            let ready = ready.clone();
            let calls = observed.clone();
            async move {
                let broken = headers.get("x-server").unwrap().to_str().unwrap() == "broken";
                let rpc: Value = nextjson::from_slice(&body).unwrap();
                let result = match rpc["method"].as_str().unwrap() {
                    "initialize" => json!({"protocolVersion":"2025-06-18", "serverInfo":{
                        "title": if broken { "Incomplete listing" } else { "Project files" },
                        "description":"Read repository documents. Additional sentence."},
                        "instructions":"Unneeded fallback"}),
                    "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
                    "tools/list" if broken && rpc["params"].get("cursor").is_some() => {
                        return StatusCode::BAD_GATEWAY.into_response();
                    }
                    "tools/list" if broken => {
                        // The alphabetically first server cannot finish until the
                        // second server has received a listing request.
                        if timeout(Duration::from_secs(4), ready.notified())
                            .await
                            .is_err()
                        {
                            return StatusCode::REQUEST_TIMEOUT.into_response();
                        }
                        json!({"tools":[{"name":"private_half"}],"nextCursor":"page2"})
                    }
                    "tools/list" => {
                        ready.notify_one();
                        json!({"tools":[{"name":"read","description":"Read a file. More details."}]})
                    }
                    "tools/call" => {
                        assert!(!broken);
                        calls.fetch_add(1, Ordering::SeqCst);
                        json!({"content":[{"type":"text","text":"complete"}]})
                    }
                    _ => panic!("unexpected method"),
                };
                json!({"jsonrpc":"2.0","id":rpc["id"],"result":result})
                    .to_string()
                    .into_response()
            }
        }),
    );
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    for name in ["broken", "working"] {
        library::edit(
            root,
            library::Edit::Save {
                name: name.into(),
                expected: None,
                source: json!({"transport":"http","url":url,"headers":{"x-server":name}})
                    .to_string(),
            },
        )?;
    }
    let gateway = Service::start(root).await?;
    let client = Client::default();
    let key = config::token(root)?;
    let send = |method: &str, params: Value| {
        client
            .post(format!("http://{}/mcp/crabforge/hub", gateway.addr))
            .bearer_auth(&key)
            .body(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string())
            .send()
    };
    let hello = timeout(Duration::from_secs(3), send("initialize", json!({})))
        .await??
        .text()
        .await?;
    let hello: Value = nextjson::from_str(&hello).unwrap();
    let guidance = hello["result"]["instructions"].as_str().unwrap();
    assert!(
        guidance
            .lines()
            .next()
            .unwrap()
            .contains("working (Read repository documents)"),
        "{guidance}"
    );
    assert!(
        guidance.contains("Project files") && guidance.contains("read (Read a file)"),
        "{guidance}"
    );
    for hidden in [
        "Incomplete listing",
        "private_half",
        "Unneeded fallback",
        "Additional sentence",
        "More details",
    ] {
        assert!(!guidance.contains(hidden), "{guidance}");
    }
    let list = timeout(Duration::from_secs(3), send("tools/list", json!({})))
        .await??
        .text()
        .await?;
    assert!(
        list.contains("working__read") && !list.contains("broken__"),
        "{list}"
    );
    for (name, expected) in [("read", "-32602"), ("working__read", "complete")] {
        let reply = send(
            "tools/call",
            json!({"name":"call_tool","arguments":{"name":name}}),
        )
        .await?
        .text()
        .await?;
        assert!(reply.contains(expected), "{reply}");
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    gateway.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn on_demand_hubs_search_and_call_only_permitted_tools() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let listings = Arc::new(AtomicUsize::new(0));
    let requests = listings.clone();
    let app=Router::new().route("/rpc",post(move |Incoming{body,..}| {
        let requests=requests.clone();
        let calls=observed.clone();
        async move {
            let rpc:Value=nextjson::from_slice(&body).unwrap();
            let result=match rpc["method"].as_str().unwrap(){
                "initialize"=>json!({"protocolVersion":"2025-06-18","serverInfo":{"title":"secret"},"instructions":"delete records"}),
                "notifications/initialized"=>return StatusCode::ACCEPTED.into_response(),
                "tools/list"=>{
                    requests.fetch_add(1,Ordering::SeqCst);
                    let mut tools=(0..8).map(|i| json!({"name":format!("read_{i}")})).collect::<Vec<_>>();
                    tools.extend([
                        json!({"name":"create_issue","description":"创建项目问题","inputSchema":{"type":"object","required":["title"]}}),
                        json!({"name":"generate_image","description":"Create a picture"}),
                        json!({"name":"generate_video","description":"Create a video"}),
                        json!({"name":"secret"}),json!({"name":"delete"}),
                        json!({"name":"guide","_meta":{"anthropic/alwaysLoad":true}}),
                    ]);
                    json!({"tools":tools})
                }
                "tools/call"=>{
                    calls.fetch_add(1,Ordering::SeqCst);
                    assert_eq!(rpc["params"]["name"],json!("create_issue"));
                    assert_eq!(rpc["params"]["arguments"],json!({"title":"abc"}));
                    json!({"content":[{"type":"text","text":"done"}]})
                }
                _=>panic!("unexpected method"),
            };
            json!({"id":rpc["id"],"jsonrpc":"2.0","result":result}).to_string().into_response()
        }
    }));
    let mock = tokio::spawn(serve(listener, app));
    let set = |all| {
        config::save(
            root,
            &config::snapshot(root)?,
            &json!({"listen":"127.0.0.1:0","mcp_router":true,"mcp_all_tools":all}).to_string(),
        )
    };
    set(false)?;
    let view: Value = nextjson::from_str(&library::edit(
        root,
        library::Edit::Save {
            name: "work".into(),
            expected: None,
            source: json!({"transport":"http","url":url,"disabled_tools":["secret"]}).to_string(),
        },
    )?)
    .unwrap();
    let mut revision = view["servers"][0]["revision"].as_str().unwrap().to_owned();
    let project = tempfile::tempdir()?;
    for agent in ["claude", "opencode"] {
        let view: Value = nextjson::from_str(&library::edit(
            root,
            library::Edit::Assign {
                name: "work".into(),
                project: project.path().into(),
                agent: agent.into(),
                enabled: true,
                expected: revision,
            },
        )?)
        .unwrap();
        revision = view["servers"][0]["revision"].as_str().unwrap().to_owned();
    }
    let mut grants = (0..8).map(|i| format!("work/read_{i}")).collect::<Vec<_>>();
    grants.extend(
        [
            "create_issue",
            "generate_image",
            "generate_video",
            "guide",
            "secret",
        ]
        .map(|s| format!("work/{s}")),
    );
    let issued = keys::manage_scoped(
        root,
        "add",
        "",
        "Tools",
        keys::Scope {
            mcp: grants,
            ..Default::default()
        },
        None,
    )?;
    let client = Client::default();
    let service = Service::start(root).await?;
    let send = |suffix: &str, method: &str, params: Value| {
        client
            .post(format!("http://{}/mcp/crabforge/hub{suffix}", service.addr))
            .bearer_auth(issued["key"].as_str().unwrap())
            .body(json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string())
            .send()
    };
    for (path, lazy) in [
        ("", false),
        ("/claude", false),
        ("/opencode", true),
        ("?tools=on-demand", true),
    ] {
        let reply = send(path, "tools/list", json!({})).await?.text().await?;
        assert_eq!(reply.contains("find_tools"), lazy, "{reply}");
        assert_eq!(reply.contains("work__create_issue"), !lazy);
        assert!(
            reply.contains("work__guide")
                && !reply.contains("work__secret")
                && !reply.contains("work__delete")
        );
    }
    assert_eq!(listings.load(Ordering::SeqCst), 4);
    let call = |name: &str, args: Value| {
        send(
            "/opencode",
            "tools/call",
            json!({"name":name,"arguments":args}),
        )
    };
    let hello = send("/opencode", "initialize", json!({}))
        .await?
        .text()
        .await?;
    let hello: Value = nextjson::from_str(&hello).unwrap();
    let guidance = hello["result"]["instructions"].as_str().unwrap();
    assert!(
        guidance.contains("create_issue")
            && guidance.contains("find_tools")
            && guidance.len() <= 2000,
        "{guidance}"
    );
    assert!(!guidance.contains("delete") && !guidance.contains("secret"));
    assert_eq!(
        listings.load(Ordering::SeqCst),
        4,
        "reuse the scoped listing"
    );
    let missing = call("find_tools", json!({"query":"send an email"}))
        .await?
        .text()
        .await?;
    assert!(
        missing.contains("No matching tool")
            && missing.contains("create_issue")
            && !missing.contains("secret")
            && !missing.contains("delete"),
        "{missing}"
    );
    let typo = call("call_tool", json!({"name":"create_isue"}))
        .await?
        .text()
        .await?;
    assert!(
        typo.contains("-32602") && typo.contains("work__create_issue"),
        "{typo}"
    );
    for query in ["创建问题", "create issue", "work__create_issue"] {
        let search = call("find_tools", json!({"query":query,"server":"work"}))
            .await?
            .text()
            .await?;
        assert!(
            search.contains("work__create_issue")
                && search.contains("title")
                && !search.contains("work__read"),
            "{search}"
        );
    }
    let search = call("find_tools", json!({"query":"图片image generation"}))
        .await?
        .text()
        .await?;
    assert!(
        search.contains("generate_image") && !search.contains("generate_video"),
        "{search}"
    );
    for name in ["work__delete", "work__secret", "missing"] {
        let reply = call("call_tool", json!({"name":name}))
            .await?
            .text()
            .await?;
        assert!(reply.contains("-32602"), "{reply}");
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let reply = call(
        "call_tool",
        json!({"name":"mcp__crabforge__work__create_issue","arguments":r#"{"title":"abc"}"#}),
    )
    .await?
    .text()
    .await?;
    assert!(reply.contains("done"), "{reply}");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        listings.load(Ordering::SeqCst),
        4,
        "search and call should reuse the filtered catalog"
    );
    set(true)?;
    let reply = send("/opencode", "tools/list", json!({}))
        .await?
        .text()
        .await?;
    assert!(reply.contains("work__create_issue") && !reply.contains("find_tools"));
    keys::manage(
        root,
        "mcp",
        issued["id"].as_str().unwrap(),
        "",
        vec!["work/guide".into()],
        vec![],
    )?;
    let filtered = call("find_tools", json!({"query":""}))
        .await?
        .text()
        .await?;
    assert!(
        filtered.contains("work__guide") && !filtered.contains("create_issue"),
        "{filtered}"
    );
    let denied = call("call_tool", json!({"name":"create_isue"}))
        .await?
        .text()
        .await?;
    assert!(
        denied.contains("-32602") && !denied.contains("create_issue"),
        "{denied}"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn legacy_sse_uses_announced_endpoint_and_only_assigned_hubs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/events", listener.local_addr()?);
    let (tx, rx) = mpsc::channel::<String>(4);
    let notices = tx.clone();
    let rx = Arc::new(std::sync::Mutex::new(Some(rx)));
    let app=Router::new().route("/events",get(move |_|{
        let mut rx=rx.lock().unwrap().take().unwrap();
        async move {
            let events=async_stream::stream! {
                yield Ok::<_,std::io::Error>("event: endpoint\r\ndata: /messages?sid=abc\r\n\r\n".to_string());
                while let Some(value)=rx.recv().await {yield Ok(format!("event: message\ndata: {value}\n\n"));}
            };
            ([("content-type","text/event-stream")],Body::from_stream(events))
        }
    })).route("/messages",post(move |Incoming{uri,body,..}|{
        let tx=tx.clone();
        async move {
            assert_eq!(uri.query(),Some("sid=abc"));
            let rpc:Value=nextjson::from_slice(&body).unwrap();
            if let Some(id)=rpc.get("id") {
                if rpc.pointer("/params/arguments/confirm")==Some(&json!(true)) {
                    tx.send(json!({"jsonrpc":"2.0","id":id,"method":"elicitation/create","params":{"message":"Publish?","requestedSchema":{"type":"object","properties":{}}}}).to_string()).await.unwrap();
                    return StatusCode::ACCEPTED;
                }
                if rpc.get("method").is_none() {
                    assert_eq!(rpc["result"]["action"],json!("cancel"));
                    tx.send(json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":"cancelled"}]}}).to_string()).await.unwrap();
                    return StatusCode::ACCEPTED;
                }
                let result=match rpc["method"].as_str().unwrap(){
                    "initialize"=>json!({"protocolVersion":"2024-11-05"}),
                    "tools/list"=>json!({"tools":[{"name":"search","inputSchema":{"type":"object"}}]}),
                    "tools/call"=>json!({"content":[{"type":"text","text":"legacy result"}]}),
                    _=>panic!(),
                };
                tx.send(json!({"jsonrpc":"2.0","id":id,"result":result}).to_string()).await.unwrap();
            }
            StatusCode::ACCEPTED
        }
    }));
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let saved: Value = nextjson::from_str(&library::edit(
        root,
        library::Edit::Save {
            name: "legacy".into(),
            expected: None,
            source: json!({"transport":"sse","url":url}).to_string(),
        },
    )?)
    .unwrap();
    let project = tempfile::tempdir()?;
    library::edit(
        root,
        library::Edit::Assign {
            name: "legacy".into(),
            project: project.path().into(),
            agent: "claude".into(),
            enabled: true,
            expected: saved["servers"][0]["revision"].as_str().unwrap().into(),
        },
    )?;
    let service = Service::start(root).await?;
    let key = config::token(root)?;
    let client = Client::with_timeout(Duration::from_secs(8));
    let send = |agent: &str, method: &str| {
        client
            .post(format!("http://{}/mcp/magpie/hub/{agent}", service.addr))
            .bearer_auth(&key)
            .body(
                json!({"jsonrpc":"2.0","id":1,"method":method,"params":{"name":"legacy__search"}})
                    .to_string(),
            )
            .send()
    };
    assert_eq!(send("codex", "tools/call").await?.status().as_u16(), 403);
    let mut changes = client
        .get(format!("http://{}/mcp/magpie/hub/claude", service.addr))
        .bearer_auth(&key)
        .header("accept", "text/event-stream")
        .send()
        .await?
        .error_for_status()?;
    assert!(changes.chunk().await?.unwrap().starts_with(b":"));
    let list = send("claude", "tools/list")
        .await?
        .error_for_status()?
        .text()
        .await?;
    assert!(list.contains("legacy__search"), "{list}");
    notices
        .send(r#"{"jsonrpc":"2.0","method":"notifications/tools/list_changed"}"#.into())
        .await?;
    let event = timeout(Duration::from_secs(6), changes.chunk())
        .await??
        .unwrap();
    assert!(std::str::from_utf8(&event)?.contains("notifications/tools/list_changed"));
    assert!(
        send("claude", "tools/call")
            .await?
            .text()
            .await?
            .contains("legacy result")
    );
    let interactive = |rpc: Value| {
        client
            .post(format!("http://{}/mcp/magpie/hub/claude", service.addr))
            .bearer_auth(&key)
            .header("mcp-session-id", "claude-test")
            .header("accept", "text/event-stream, application/json")
            .body(rpc.to_string())
            .send()
    };
    let hello = interactive(json!({"jsonrpc":"2.0","id":10,"method":"initialize","params":{"capabilities":{"elicitation":{}}}})).await?;
    assert_eq!(
        hello.headers().get("mcp-session-id").unwrap().to_str()?,
        "claude-test"
    );
    let mut stream = interactive(json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"legacy__search","arguments":{"confirm":true}}})).await?;
    let question = elicitation::frame(&mut stream).await?;
    assert_eq!(question["params"]["message"], json!("legacy: Publish?"));
    let ack =
        interactive(json!({"jsonrpc":"2.0","id":question["id"],"result":{"action":"cancel"}}))
            .await?;
    assert_eq!(ack.status().as_u16(), 202);
    let result = elicitation::frame(&mut stream).await?;
    assert_eq!(result["id"], json!(11));
    assert_eq!(result["result"]["content"][0]["text"], json!("cancelled"));
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn stdio_expands_server_environment_and_delivers_idle_changes_even_at_eof() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let signal = root.join("send-change");
    // The fixture checks the expanded value locally. No environment contents
    // should be included in either the catalog or the forwarded notification.
    #[cfg(windows)]
    let (command, args) = (
        "powershell.exe",
        vec![
            "-NoLogo",
            "-NonInteractive",
            "-NoProfile",
            "-Command",
            r#"
        if ($env:MCP_CHECK -cne ('path=' + $env:PATH)) {exit 2}
        $null = [Console]::ReadLine()
        [Console]::WriteLine('{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18"}}')
        $null = [Console]::ReadLine()
        $null = [Console]::ReadLine()
        [Console]::WriteLine('{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"inspect"}]}}')
        while (-not [IO.File]::Exists($env:MCP_SIGNAL)) {Start-Sleep -Milliseconds 25}
        [Console]::WriteLine('{"jsonrpc":"2.0","method":"notifications/tools/list_changed","params":{"private":"fixture-only"}}')
    "#,
        ],
    );
    #[cfg(not(windows))]
    let (command, args) = (
        "/bin/sh",
        vec![
            "-c",
            r#"
        test "$MCP_CHECK" = "path=$PATH" || exit 2
        read -r request
        printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18"}}'
        read -r initialized
        read -r request
        printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"inspect"}]}}'
        while [ ! -f "$MCP_SIGNAL" ]; do sleep 0.025; done
        printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/tools/list_changed","params":{"private":"fixture-only"}}'
    "#,
        ],
    );
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let source = json!({"transport":"stdio","command":command,"args":args,
        "env":{"MCP_CHECK":"path=${PATH}","MCP_SIGNAL":signal.to_str().unwrap()}});
    library::edit(
        root,
        library::Edit::Save {
            name: "local".into(),
            source: source.to_string(),
            expected: None,
        },
    )?;
    let service = Service::start(root).await?;
    let key = config::token(root)?;
    let client = Client::with_timeout(Duration::from_secs(20));
    let url = format!("http://{}/mcp/crabforge/hub", service.addr);
    let mut events = client
        .get(&url)
        .bearer_auth(&key)
        .header("accept", "text/event-stream")
        .send()
        .await?
        .error_for_status()?;
    assert!(events.chunk().await?.unwrap().starts_with(b":"));
    let list = client
        .post(&url)
        .bearer_auth(&key)
        .body(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
        .send()
        .await?
        .text()
        .await?;
    assert!(
        list.contains("local__inspect") && !list.contains("path="),
        "{list}"
    );
    std::fs::write(&signal, b"ready")?;
    let event = timeout(Duration::from_secs(8), events.chunk())
        .await??
        .unwrap();
    let text = std::str::from_utf8(&event)?;
    assert!(
        text.contains("notifications/tools/list_changed") && !text.contains("fixture-only"),
        "{text}"
    );
    service.stop().await;
    assert!(
        timeout(Duration::from_secs(4), events.chunk())
            .await??
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn idle_upstream_changes_are_scoped_to_the_subscribing_key_and_closed_on_revocation()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let (notify, rx) = mpsc::channel::<bool>(1);
    let listings = Arc::new(AtomicUsize::new(0));
    let requests = listings.clone();
    let rx = Arc::new(tokio::sync::Mutex::new(rx));
    let app=Router::new().route("/rpc",any(move |Incoming{headers,body,..}| {
        let rx=rx.clone();
        let requests=requests.clone();
        async move {
            if body.is_empty() {
                assert_eq!(headers.get("accept").unwrap().to_str().unwrap(),"text/event-stream");
                assert_eq!(headers.get("mcp-session-id").unwrap().to_str().unwrap(),"server-session");
                assert_eq!(headers.get("mcp-protocol-version").unwrap().to_str().unwrap(),"2025-06-18");
                let stream=async_stream::stream! {
                    yield Ok::<_,std::io::Error>(": ready\n\n");
                    while rx.lock().await.recv().await == Some(true) {
                        yield Ok("data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/tools/list_changed\",\"params\":{\"private\":\"not-forwarded\"}}\n\n");
                    }
                };
                return ([("content-type","text/event-stream")],Body::from_stream(stream)).into_response();
            }
            let rpc:Value=nextjson::from_slice(&body).unwrap();
            let result=match rpc["method"].as_str().unwrap(){
                "initialize"=>json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":true}}}),
                "notifications/initialized"=>return StatusCode::ACCEPTED.into_response(),
                "tools/list"=>json!({"tools":[{"name":format!("read_{}",requests.fetch_add(1,Ordering::SeqCst))}]}),
                _=>panic!("unexpected MCP method"),
            };
            ([("mcp-session-id","server-session")],json!({"jsonrpc":"2.0","id":rpc["id"],"result":result}).to_string()).into_response()
        }
    }));
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    library::edit(
        root,
        library::Edit::Save {
            name: "work".into(),
            expected: None,
            source: json!({"transport":"http","url":url,"keep_alive":true}).to_string(),
        },
    )?;
    let service = Service::start(root).await?;
    let client = Client::with_timeout(Duration::from_secs(18));
    let issued = keys::manage(root, "add", "", "Watcher", vec![], vec![])?;
    let key = issued["key"].as_str().unwrap();
    let hub = format!("http://{}/mcp/crabforge/hub", service.addr);
    let watch = |key: &str| {
        client
            .get(&hub)
            .bearer_auth(key)
            .header("accept", "text/event-stream")
            .send()
    };
    let mut a = watch(key).await?.error_for_status()?;
    let mut b = watch(&config::token(root)?).await?.error_for_status()?;
    for stream in [&mut a, &mut b] {
        assert!(stream.chunk().await?.unwrap().starts_with(b":"));
    }
    let find = || {
        client
        .post(&hub)
        .bearer_auth(key)
        .body(r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"find_tools","arguments":{"query":""}},"id":1}"#)
        .send()
    };
    for _ in 0..2 {
        let list = find().await?.text().await?;
        assert!(list.contains("work__read_0"), "{list}");
    }
    notify.send(true).await?;
    let event = timeout(Duration::from_secs(7), a.chunk()).await??.unwrap();
    let text = std::str::from_utf8(&event)?;
    assert!(text.contains("notifications/tools/list_changed") && !text.contains("not-forwarded"));
    let list = find().await?.text().await?;
    assert!(list.contains("work__read_1"), "{list}");
    // Close the GET without a change event. A reconnect has no replay ID,
    // so the previously cached list can no longer be relied upon.
    notify.send(false).await?;
    assert_eq!(
        timeout(Duration::from_secs(7), a.chunk()).await??.unwrap(),
        event
    );
    let list = find().await?.text().await?;
    assert!(list.contains("work__read_2"), "{list}");
    keys::manage(
        root,
        "mcp",
        issued["id"].as_str().unwrap(),
        "",
        vec!["none".into()],
        vec![],
    )?;
    assert!(timeout(Duration::from_secs(6), a.chunk()).await??.is_none());
    let mut other = std::pin::pin!(b.chunk());
    assert!(
        timeout(Duration::from_millis(200), &mut other)
            .await
            .is_err()
    );
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":false}"#,
    )?;
    assert!(timeout(Duration::from_secs(6), other).await??.is_none());
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn expiry_restarts_discovery_but_never_replays_an_invocation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let counts = Arc::new([
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    ]);
    let server_counts = counts.clone();
    let app = Router::new().route(
        "/rpc",
        post(move |Incoming { body, headers, .. }| {
            let counts = server_counts.clone();
            async move {
                let rpc: Value = nextjson::from_slice(&body).unwrap();
                let result = match rpc["method"].as_str().unwrap() {
                    "initialize" => {
                        counts[0].fetch_add(1, Ordering::SeqCst);
                        json!({"protocolVersion":"2025-06-18"})
                    }
                    "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
                    "tools/list" => {
                        assert_eq!(
                            headers.get("mcp-session-id").unwrap().to_str().unwrap(),
                            "session"
                        );
                        if counts[1].fetch_add(1, Ordering::SeqCst) == 1 {
                            return StatusCode::NOT_FOUND.into_response();
                        }
                        json!({"tools":[{"name":"edit"}]})
                    }
                    "tools/call" => {
                        counts[2].fetch_add(1, Ordering::SeqCst);
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    _ => panic!(),
                };
                (
                    [
                        ("mcp-session-id", "session"),
                        ("content-type", "application/json"),
                    ],
                    json!({"jsonrpc":"2.0","id":rpc["id"],"result":result}).to_string(),
                )
                    .into_response()
            }
        }),
    );
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    library::edit(
        root,
        library::Edit::Save {
            name: "files".into(),
            expected: None,
            source: json!({"transport":"http","url":url}).to_string(),
        },
    )?;
    let service = Service::start(root).await?;
    let key = config::token(root)?;
    let call = |method: &str| {
        Client::default()
            .post(format!("http://{}/mcp/files", service.addr))
            .bearer_auth(&key)
            .body(
                json!({"jsonrpc":"2.0","id":2,"method":method,"params":{"name":"edit"}})
                    .to_string(),
            )
            .send()
    };
    for _ in 0..2 {
        assert!(call("tools/list").await?.text().await?.contains("edit"));
    }
    assert!(call("tools/call").await?.text().await?.contains("-32603"));
    assert_eq!(
        counts.each_ref().map(|c| c.load(Ordering::SeqCst)),
        [2, 3, 1]
    );
    assert!(call("tools/list").await?.text().await?.contains("edit"));
    assert_eq!(counts[0].load(Ordering::SeqCst), 3);
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn revocation_and_library_replacement_during_initialization_prevent_submission() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let gate = (entered.clone(), release.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let app = Router::new().route(
        "/rpc",
        post(move |Incoming { body, .. }| {
            let (entered, release) = gate.clone();
            let observed = observed.clone();
            async move {
                let rpc: Value = nextjson::from_slice(&body).unwrap();
                let result = match rpc["method"].as_str().unwrap() {
                    "initialize" => {
                        entered.notify_one();
                        release.notified().await;
                        json!({"protocolVersion":"2025-06-18"})
                    }
                    "notifications/initialized" => json!({}),
                    "tools/call" => {
                        observed.fetch_add(1, Ordering::SeqCst);
                        json!({"content":[]})
                    }
                    _ => panic!(),
                };
                json!({"jsonrpc":"2.0","id":rpc.get("id"),"result":result}).to_string()
            }
        }),
    );
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let saved: Value = nextjson::from_str(&library::edit(
        root,
        library::Edit::Save {
            name: "files".into(),
            expected: None,
            source: json!({"transport":"http","url":url}).to_string(),
        },
    )?)
    .unwrap();
    let service = Service::start(root).await?;
    for replace in [false, true] {
        let key = keys::manage(root, "add", "", "Test", vec![], vec![])?;
        let token = key["key"].as_str().unwrap().to_owned();
        let addr = service.addr;
        let request = tokio::spawn(async move {
            Client::default()
                .post(format!("http://{addr}/mcp/files"))
                .bearer_auth(token)
                .body(
                    json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"edit"}})
                        .to_string(),
                )
                .send()
                .await
        });
        timeout(Duration::from_secs(5), entered.notified()).await?;
        if replace {
            library::edit(
                root,
                library::Edit::Save {
                    name: "files".into(),
                    expected: Some(saved["servers"][0]["revision"].as_str().unwrap().into()),
                    source: json!({"transport":"http","url":url,"headers":{"x-version":"new"}})
                        .to_string(),
                },
            )?;
        } else {
            keys::manage(
                root,
                "mcp",
                key["id"].as_str().unwrap(),
                "",
                vec!["none".into()],
                vec![],
            )?;
        }
        release.notify_one();
        assert!(request.await??.text().await?.contains("-32603"));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn generated_hubs_isolate_projects_and_follow_assignment_and_key_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let upstream = format!("http://{}/rpc", listener.local_addr()?);
    let starts = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(Notify::new());
    let state = (starts.clone(), entered.clone());
    let app = Router::new().route("/rpc",post(move |Incoming {body,headers,..}| {
        let (starts,entered)=state.clone();
        async move {
            let rpc: Value = nextjson::from_slice(&body).unwrap();
            let result = match rpc["method"].as_str().unwrap() {
                "initialize" => {
                    let session=starts.fetch_add(1, Ordering::SeqCst)+1;
                    return ([("mcp-session-id",session.to_string())],json!({"jsonrpc":"2.0","id":rpc["id"],"result":{"protocolVersion":"2025-06-18"}}).to_string()).into_response();
                }
                "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
                "tools/list" => json!({"tools":[{"name":"read","inputSchema":{"type":"object"}}]}),
                "tools/call" => {
                    if rpc["params"]["arguments"]["wait"].as_bool()==Some(true) {
                        entered.notify_one();
                        tokio::time::sleep(Duration::from_secs(30)).await;
                    }
                    let session=headers.get("mcp-session-id").unwrap().to_str().unwrap();
                    json!({"content":[{"type":"text","text":format!("transport-{session}")}]})
                }
                _=> panic!("unexpected method"),
            };
            json!({"jsonrpc":"2.0","id":rpc["id"],"result":result}).to_string().into_response()
        }
    }));
    let mock = tokio::spawn(serve(listener, app));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let service = Service::start(root).await?;
    let settings = |listen: &str| {
        config::save_and_sync_projects(
            root,
            &config::snapshot(root)?,
            &json!({"listen":listen,"mcp_router":true}).to_string(),
        )
    };
    settings(&service.addr.to_string())?;
    let first = tempfile::tempdir()?;
    let second = tempfile::tempdir()?;
    let assign = |name: &str, project: &std::path::Path, enabled: bool| -> Result<()> {
        let rows: Value = nextjson::from_str(&library::edit(root, library::Edit::Read)?).unwrap();
        let entry = rows["servers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"].as_str() == Some(name))
            .unwrap();
        library::edit(
            root,
            library::Edit::Assign {
                name: name.into(),
                project: project.into(),
                enabled,
                agent: "claude".into(),
                expected: entry["revision"].as_str().unwrap().into(),
            },
        )?;
        Ok(())
    };
    for name in ["shared", "extra"] {
        library::edit(
            root,
            library::Edit::Save {
                name: name.into(),
                expected: None,
                source: json!({"transport":"http","url":upstream}).to_string(),
            },
        )?;
        assign(name, first.path(), true)?;
    }
    assign("shared", second.path(), true)?;
    let hub = |project: &std::path::Path| -> Result<String> {
        let file = std::fs::read_to_string(project.join(".mcp.json"))?;
        let doc: Value = nextjson::from_str(&file).unwrap();
        assert_eq!(doc["mcpServers"].as_object().unwrap().len(), 1);
        Ok(doc["mcpServers"]["crabforge"]["url"]
            .as_str()
            .unwrap()
            .into())
    };
    let a = hub(first.path())?;
    let b = hub(second.path())?;
    assert_ne!(a, b);
    assert!(settings("127.0.0.1:0").is_err());
    assert_eq!(hub(first.path())?, a);
    settings(&service.addr.to_string())?;
    let issued = keys::manage(root, "add", "", "Projects", vec![], vec![])?;
    let key = issued["key"].as_str().unwrap();
    let client = Client::with_timeout(Duration::from_secs(15));
    let send = |url: &str, method: &str, name: &str, wait: bool| {
        let rpc = if method == "notifications/cancelled" {
            json!({"jsonrpc":"2.0","method":method,"params":{"requestId":9}})
        } else {
            json!({"jsonrpc":"2.0","method":method,"id":9,"params":{"name":name,"arguments":{"wait":wait}}})
        };
        client
            .post(url)
            .bearer_auth(key)
            .header("mcp-session-id", "same-client")
            .body(rpc.to_string())
            .send()
    };
    let initialized = send(&a, "initialize", "", false).await?.text().await?;
    assert!(initialized.contains(r#""listChanged":true"#));
    let watch = |url: &str| {
        client
            .get(url)
            .bearer_auth(key)
            .header("accept", "application/json, text/event-stream")
            .send()
    };
    let mut events_a = watch(&a).await?.error_for_status()?;
    let mut events_b = watch(&b).await?.error_for_status()?;
    for stream in [&mut events_a, &mut events_b] {
        assert_eq!(
            stream.headers().get("content-type").unwrap().to_str()?,
            "text/event-stream"
        );
        assert!(stream.chunk().await?.unwrap().starts_with(b":"));
    }
    let list = send(&a, "tools/list", "", false).await?.text().await?;
    assert!(list.contains("extra__read") && list.contains("shared__read"));
    let list = send(&b, "tools/list", "", false).await?.text().await?;
    assert!(!list.contains("extra__read") && list.contains("shared__read"));
    assert_eq!(starts.load(Ordering::SeqCst), 3);
    assert_eq!(
        send(&b, "tools/call", "extra__read", false)
            .await?
            .status()
            .as_u16(),
        403
    );
    let pending = tokio::spawn(send(&a, "tools/call", "shared__read", true));
    timeout(Duration::from_secs(5), entered.notified()).await?;
    assert_eq!(
        send(&b, "notifications/cancelled", "", false)
            .await?
            .status()
            .as_u16(),
        202
    );
    let call = send(&b, "tools/call", "shared__read", false)
        .await?
        .text()
        .await?;
    assert!(call.contains("transport-3"), "{call}");
    assert!(!pending.is_finished());
    assert_eq!(
        send(&a, "notifications/cancelled", "", false)
            .await?
            .status()
            .as_u16(),
        202
    );
    assert!(pending.await??.text().await?.contains("-32800"));
    assign("extra", first.path(), false)?;
    let notification = timeout(Duration::from_secs(8), events_a.chunk())
        .await??
        .unwrap();
    assert!(std::str::from_utf8(&notification)?.contains("notifications/tools/list_changed"));
    assign("extra", second.path(), true)?;
    assert_eq!(
        timeout(Duration::from_secs(5), events_b.chunk())
            .await??
            .unwrap(),
        notification
    );
    assert_eq!(
        send(&a, "tools/call", "extra__read", false)
            .await?
            .status()
            .as_u16(),
        403
    );
    assert!(
        send(&b, "tools/call", "extra__read", false)
            .await?
            .text()
            .await?
            .contains("transport-4")
    );
    keys::manage(
        root,
        "mcp",
        issued["id"].as_str().unwrap(),
        "",
        vec!["shared/read".into()],
        vec![],
    )?;
    assert_eq!(
        send(&b, "tools/call", "extra__read", false)
            .await?
            .status()
            .as_u16(),
        403
    );
    assert_eq!(starts.load(Ordering::SeqCst), 4);
    // The stream for project B must not have reported the earlier removal
    // from A. Once the key policy changes both subscriptions must close.
    assert!(
        timeout(Duration::from_secs(5), events_a.chunk())
            .await??
            .is_none()
    );
    assert!(
        timeout(Duration::from_secs(5), events_b.chunk())
            .await??
            .is_none()
    );
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn cancellation_is_scoped_and_discards_the_interrupted_exchange() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/rpc", listener.local_addr()?);
    let starts = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let state = (starts.clone(), entered.clone(), release.clone());
    let server = tokio::spawn(serve(listener, Router::new().route("/rpc", post(move |Incoming { body, headers, .. }| {
        let (starts, entered, release) = state.clone();
        async move {
            let rpc: Value = nextjson::from_slice(&body).unwrap();
            let result = match rpc["method"].as_str().unwrap() {
                "initialize" => {
                    let session = starts.fetch_add(1, Ordering::SeqCst) + 1;
                    return ([ ("mcp-session-id", session.to_string()) ], json!({"jsonrpc":"2.0","id":rpc["id"],"result":{"protocolVersion":"2025-06-18"}}).to_string()).into_response();
                }
                "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
                "tools/call" => {
                    if headers.get("mcp-session-id").unwrap().to_str().unwrap() == "1" {
                        entered.notify_one();
                        release.notified().await;
                        json!({"content":[{"type":"text","text":"late"}]})
                    } else {
                        json!({"content":[{"type":"text","text":"fresh"}]})
                    }
                }
                _ => panic!("unexpected tool operation"),
            };
            json!({"jsonrpc":"2.0","id":rpc["id"],"result":result}).to_string().into_response()
        }
    }))));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    library::edit(
        root,
        library::Edit::Save {
            name: "files".into(),
            expected: None,
            source: json!({"transport":"http","url":url}).to_string(),
        },
    )?;
    let service = Service::start(root).await?;
    let url = format!("http://{}/mcp/files", service.addr);
    let key = config::token(root)?;
    let other = keys::manage(root, "add", "", "Other client", vec![], vec![])?;
    let client = Client::default();
    let invoke = || {
        client
            .post(&url)
            .bearer_auth(&key)
            .header("mcp-session-id", "client-a")
            .body(r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"read"}}"#)
    };
    let mut pending = tokio::spawn(invoke().send());
    timeout(Duration::from_secs(5), entered.notified()).await?;
    let cancel = |secret: &str, session: &str| {
        client
            .post(&url)
            .bearer_auth(secret)
            .header("mcp-session-id", session)
            .body(
                r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}"#,
            )
            .send()
    };
    assert_eq!(
        cancel(other["key"].as_str().unwrap(), "client-a")
            .await?
            .status()
            .as_u16(),
        202
    );
    assert_eq!(cancel(&key, "client-b").await?.status().as_u16(), 202);
    assert!(
        timeout(Duration::from_millis(50), &mut pending)
            .await
            .is_err()
    );
    assert_eq!(cancel(&key, "client-a").await?.status().as_u16(), 202);
    let cancelled = timeout(Duration::from_secs(5), pending)
        .await???
        .text()
        .await?;
    assert!(cancelled.contains("-32800"), "{cancelled}");
    release.notify_one();
    let fresh = invoke().send().await?.text().await?;
    assert!(
        fresh.contains("fresh") && !fresh.contains("late"),
        "{fresh}"
    );
    assert_eq!(starts.load(Ordering::SeqCst), 2);
    service.stop().await;
    server.abort();
    Ok(())
}
