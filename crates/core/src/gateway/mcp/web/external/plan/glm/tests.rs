use super::*;
use crate::{
    config,
    exchange::Body,
    gateway::{
        self, keys,
        mcp::web::{self, Backend, Operation, Policy, Purpose},
    },
    usage::history,
};
use crabforge_test_support::server::{
    Incoming, IntoResponse, Json, Response, Router, StatusCode, any, serve,
};

const MODEL: &str = "team/local";
const SECRET: &str = "synthetic-search-plan-key";
const SESSION: &str = "synthetic-session-123";

fn fixture(root: &std::path::Path, rpm: u16) -> Result<Arc<Gateway>> {
    let cfg = json!({"mcp_router":true,"web_search":MODEL,"usage_history":true,
    "redact_requests":true,"restore_redactions":true,
    "providers":[{"id":"team","models":["local"],"model_ids":{"local":"glm-5"},
        "max_concurrency":1,"max_rpm":rpm,"queue_wait":1,
        "endpoints":{"chat":"https://api.z.ai/api/coding/paas/v4/","responses":"https://api.z.ai/api/v1"}},
        {"id":"cn","models":["m"],"key_env":"GLM_CN","endpoints":{"chat":"https://open.bigmodel.cn/api/coding/paas/v4","anthropic":"https://open.bigmodel.cn/api/anthropic"}},
        {"id":"payg","models":["m"],"key_env":"GLM_PAID","endpoints":{"chat":"https://api.z.ai/api/paas/v4","anthropic":"https://api.z.ai/api/anthropic"}},
        {"id":"other","models":["m"],"key_env":"GLM_RELAY","endpoints":{"chat":"https://api.z.ai/api/coding/paas/v4","responses":"https://relay.example/api/v1"}},
        {"id":"zai-coding","models":["m"],"key_env":"GLM_RELAY","endpoints":{"chat":"https://relay.example/api/coding/paas/v4"}},
        {"id":"port","models":["m"],"key_env":"GLM_PORT","endpoints":{"chat":"https://api.z.ai:8443/api/coding/paas/v4"}}
    ]});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &cfg.to_string(),
        "team",
        SECRET,
    )?;
    gateway::router(
        config::load(root)?,
        "owner".into(),
        Default::default(),
        root,
    )
}

async fn invoke(gw: &Gateway, addr: std::net::SocketAddr, text: &str) -> Result<String> {
    let headers = courierust::courierust_http::HeaderMap::new();
    let mut caller = Caller::new(None, &headers, Arc::default());
    caller.tool_policy = Some(Policy {
        configured: MODEL,
        network: false,
        native: false,
        purpose: Purpose::Web(Wire::External),
        scope: None,
    });
    let Some(Backend::External(Search::Plan(mut plan))) = web::backend(gw, &caller.access, MODEL)
    else {
        anyhow::bail!("missing GLM plan")
    };
    assert_eq!(plan.url.as_str(), format!("https://api.z.ai{PATH}"));
    plan.url = Url::parse(&format!("http://{addr}{PATH}"))?;
    let q = Query::parse(
        &json!({"query":text,"count":2,"allowed_domains":["example.org"]}),
        6,
    )?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    tokio::time::timeout_at(
        deadline,
        web::standalone(
            gw,
            &caller,
            &headers,
            Operation::Search(Arc::new(q), Search::Plan(plan)),
            deadline,
        ),
    )
    .await?
    .map(|answer| answer.text)
}

fn init() -> Response {
    ([("mcp-session-id",SESSION)],Json(json!({"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}}}}))).into_response()
}

#[tokio::test]
async fn glm_search_uses_one_turn_and_matches_the_streamed_tool_reply() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let gw = fixture(dir.path(), 4)?;
    let access = keys::Access::default();
    assert!(web::backend(&gw, &access, "auto").is_none());
    for name in ["payg/m", "port/m"] {
        assert!(web::backend(&gw, &access, name).is_none(), "{name}");
    }
    for name in ["zai-coding/m", "other/m"] {
        assert!(
            matches!(web::backend(&gw, &access, name), Some(Backend::Model(..))),
            "{name}"
        );
    }
    let Some(Backend::External(Search::Plan(plan))) = web::backend(&gw, &access, "cn/m") else {
        anyhow::bail!("missing mainland plan")
    };
    assert_eq!(plan.url.as_str(), format!("https://open.bigmodel.cn{PATH}"));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app=Router::new().route(PATH,any(move |req:Incoming| {
        let value = nextjson::from_slice::<Value>(&req.body).unwrap_or(Value::Null);
        tx.send(req).unwrap();
        async move {
            match field(&value,"method") {
                "initialize" => init(),
                "notifications/initialized" => StatusCode::ACCEPTED.into_response(),
                "tools/call" => {
                    let q = value.pointer("/params/arguments/search_query").unwrap();
                    let first=json!({"search_result":[
                        {"link":"https://other.example/"},
                        {"link":"https://docs.example.org/a","title":"<b>Manual</b>","publish_date":"2026-05-11","content":q},
                        {"link":"https://docs.example.org/a/#dup"}
                    ]});
                    let second=json!([{"href":"https://example.org/b","site_name":"Second","description":"正文"},{"url":"https://example.org/extra"}]);
                    let message=json!({"jsonrpc":"2.0","id":2,"result":{"content":[
                        {"type":"text","text":json!(first.to_string()).to_string()},
                        {"type":"text","text":second.to_string()}
                    ]}});
                    let other = json!({"jsonrpc":"2.0","id":3,"error":{"code":"insufficient_quota"}});
                    let data=format!("event: message\r\ndata: {other}\r\n\r\ndata: {{\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}}\n\ndata: {message}\n\n");
                    let chunks = stream::iter([Ok::<_,std::io::Error>(Bytes::from(data))]).chain(stream::pending());
                    ([("content-type","text/event-stream; charset=utf-8")], Body::from_stream(chunks)).into_response()
                }
                _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
            }
        }
    }));
    let server = tokio::spawn(serve(listener, app));
    let answer = invoke(&gw, addr, "reader@example.org").await?;
    for term in [
        "Manual",
        "2026-05-11",
        "reader@example.org",
        "Second",
        "正文",
    ] {
        assert!(answer.contains(term), "{answer}");
    }
    for hidden in ["other.example", "extra", "#dup", "<b>", SECRET, SESSION] {
        assert!(!answer.contains(hidden));
    }
    for step in [Step::Initialize, Step::Notify, Step::Search, Step::Close] {
        let req = rx.try_recv()?;
        assert_eq!(
            req.headers.get("authorization").unwrap().to_str().unwrap(),
            format!("Bearer {SECRET}")
        );
        assert_eq!(
            req.headers
                .get("accept-encoding")
                .unwrap()
                .to_str()
                .unwrap(),
            "identity"
        );
        if step == Step::Initialize {
            assert!(!req.headers.contains_key("mcp-session-id"));
            assert!(!req.headers.contains_key("mcp-protocol-version"));
        } else {
            assert_eq!(
                req.headers.get("mcp-session-id").unwrap().to_str().unwrap(),
                SESSION
            );
            assert_eq!(
                req.headers
                    .get("mcp-protocol-version")
                    .unwrap()
                    .to_str()
                    .unwrap(),
                "2025-06-18"
            );
        }
        if step == Step::Close {
            assert!(req.body.is_empty() && !req.headers.contains_key("transfer-encoding"));
            continue;
        }
        let value: Value = nextjson::from_slice(&req.body).unwrap();
        match step {
            Step::Initialize => assert_eq!(value["params"]["protocolVersion"], json!(VERSION)),
            Step::Notify => assert!(value.get("id").is_none()),
            Step::Search => {
                assert_eq!(value["params"]["name"], json!("web_search_prime"));
                let text = value
                    .pointer("/params/arguments/search_query")
                    .unwrap()
                    .as_str()
                    .unwrap();
                assert!(text.contains("site:example.org") && !text.contains('@'));
            }
            Step::Close => unreachable!(),
        }
    }
    let blocked = invoke(&gw, addr, "over limit").await.unwrap_err();
    assert!(matches!(
        blocked.downcast_ref::<lanes::Refusal>(),
        Some(lanes::Refusal::Rate(_))
    ));
    assert!(rx.try_recv().is_err());
    let (live, done) = gw.active.snapshot(&gw.history);
    assert!(live.is_empty());
    assert_eq!(done.len(), 4);
    assert!(done.iter().all(|a| a.request_id == done[0].request_id));
    assert_eq!(done[0].status, 405);
    assert_eq!(done[1].status, 200);
    assert_eq!(gw.mcp.searches.permits.available_permits(), 8);
    server.abort();
    drop(gw);
    let report = history::report(dir.path(), 1, "model")?;
    assert_eq!(report.groups["team/web_search_prime"].requests, 1);
    let t = report.total;
    assert_eq!(
        (t.attempts, t.requests, t.failed, t.retried, t.measured),
        (4, 1, 0, 0, 0)
    );
    Ok(())
}

#[tokio::test]
async fn glm_search_rechecks_policy_before_disclosing_the_query() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let gw = fixture(dir.path(), 0)?;
    let root = dir.path().to_owned();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route(
        PATH,
        any(move |req: Incoming| {
            let root = root.clone();
            let value = nextjson::from_slice::<Value>(&req.body).unwrap_or(Value::Null);
            tx.send(field(&value, "method").to_owned()).unwrap();
            async move {
                if field(&value, "method") == "initialize" {
                    return init();
                }
                if field(&value, "method") == "notifications/initialized" {
                    let mut cfg = config::load(&root).unwrap();
                    cfg.web_search = "off".into();
                    config::write_settings(&root, &cfg).unwrap();
                }
                StatusCode::ACCEPTED.into_response()
            }
        }),
    );
    let server = tokio::spawn(serve(listener, app));
    let err = invoke(&gw, addr, "private query").await.unwrap_err();
    assert!(
        matches!(
            err.downcast_ref::<lanes::Refusal>(),
            Some(lanes::Refusal::Revoked)
        ),
        "{err}"
    );
    assert_eq!(rx.try_recv()?, "initialize");
    assert_eq!(rx.try_recv()?, "notifications/initialized");
    assert!(rx.try_recv().is_err());
    assert!(gw.lanes.view(&keys::Access::default()).data.is_empty());
    assert_eq!(gw.mcp.searches.permits.available_permits(), 8);
    server.abort();
    drop(gw);
    let t = history::report(dir.path(), 1, "model")?.total;
    assert_eq!((t.attempts, t.requests, t.failed), (2, 1, 1));
    Ok(())
}

#[tokio::test]
async fn stalled_close_and_cancelled_query_settle_separately() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let gw = fixture(dir.path(), 0)?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let app = Router::new().route(
        PATH,
        any(move |req: Incoming| {
            let tx = tx.clone();
            async move {
                let value = nextjson::from_slice::<Value>(&req.body).unwrap_or(Value::Null);
                match field(&value, "method") {
                    "initialize" => return init(),
                    "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
                    "tools/call" => {
                        let text = value
                            .pointer("/params/arguments/search_query")
                            .unwrap()
                            .as_str()
                            .unwrap();
                        if text.starts_with("complete") {
                            let result = json!({"content":[{"type":"text","text":"[]"}]});
                            return Json(json!({"jsonrpc":"2.0","id":2,"result":result}))
                                .into_response();
                        }
                        tx.send(Step::Search).unwrap();
                    }
                    _ => tx.send(Step::Close).unwrap(),
                }
                std::future::pending::<Response>().await
            }
        }),
    );
    let server = tokio::spawn(serve(listener, app));
    let start = |text: &'static str| {
        let gw = gw.clone();
        tokio::spawn(async move { invoke(&gw, addr, text).await })
    };
    let search = start("complete");
    assert!(tokio::time::timeout(Duration::from_secs(5), rx.recv()).await? == Some(Step::Close));
    tokio::time::pause();
    tokio::time::advance(CLOSE_WAIT + Duration::from_millis(1)).await;
    assert_eq!(search.await??, "No matching sources found.");
    tokio::time::resume();
    let (active, done) = gw.active.snapshot(&gw.history);
    assert!(active.is_empty());
    assert_eq!((done[0].status, done[1].status), (504, 200));
    let search = start("cancel");
    assert!(tokio::time::timeout(Duration::from_secs(5), rx.recv()).await? == Some(Step::Search));
    search.abort();
    assert!(search.await.unwrap_err().is_cancelled());
    let (active, done) = gw.active.snapshot(&gw.history);
    assert!(active.is_empty());
    assert_eq!(done.len(), 7);
    assert_eq!(done[0].status, 0);
    assert!(gw.lanes.view(&keys::Access::default()).data.is_empty());
    assert_eq!(gw.mcp.searches.permits.available_permits(), 8);
    server.abort();
    drop(gw);
    let report = history::report(dir.path(), 1, "model")?;
    let t = report.total;
    assert_eq!(
        (t.attempts, t.requests, t.cancelled, t.failed, t.retried),
        (7, 2, 1, 0, 0)
    );
    assert_eq!(report.groups["team/web_search_prime"].requests, 2);
    Ok(())
}

#[tokio::test]
async fn successful_session_close_cannot_hide_glm_errors_or_echoes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let gw = fixture(dir.path(), 0)?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let app=Router::new().route(PATH,any(|req:Incoming|async move {
        let value=nextjson::from_slice::<Value>(&req.body).unwrap_or(Value::Null);
        match field(&value,"method") {
            "initialize" => return init(),
            "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
            "tools/call" => (),
            _ => return StatusCode::NO_CONTENT.into_response(),
        }
        let q=value.pointer("/params/arguments/search_query").unwrap().as_str().unwrap();
        let text = match q.split_whitespace().next().unwrap() {
            "rpc" => return Json(json!({"jsonrpc":"2.0","id":2,"error":{"message":SECRET}})).into_response(),
            "rpc-limit" => return Json(json!({"jsonrpc":"2.0","id":2,"error":{"code":-32000,"data":{"type":"rate_limit_error"},"message":SECRET}})).into_response(),
            "wrong-limit" => return Json(json!({"jsonrpc":"2.0","id":3,"error":{"code":"insufficient_quota"}})).into_response(),
            "ambiguous" => return r#"{"jsonrpc":"2.0","id":3,"i\u0064":2,"error":{"code":"quota_exceeded"}}"#.into_response(),
            "ambiguous-result" => return r#"{"jsonrpc":"2.0","id":2,"result":{"isError":true,"is\u0045rror":false,"content":[{"type":"text","text":"[]"}]}}"#.into_response(),
            "http-rpc" => return (StatusCode::FORBIDDEN, Json(json!({"jsonrpc":"2.0","id":2,"error":{"code":-32000,"data":{"status":"RESOURCE_EXHAUSTED"}}}))).into_response(),
            "http-wrong" => return (StatusCode::FORBIDDEN, Json(json!({"jsonrpc":"2.0","id":1,"error":{"code":"quota_exceeded"}}))).into_response(),
            "http-notify" => return (StatusCode::FORBIDDEN, Json(json!({"jsonrpc":"2.0","method":"notifications/progress","error":{"code":"quota_exceeded"}}))).into_response(),
            "stream-limit" => {
                let message = json!({"jsonrpc":"2.0","id":2,"error":{"status":"RESOURCE_EXHAUSTED"}});
                return ([("content-type","text/event-stream")],format!("data: {message}\n\n")).into_response();
            }
            "wrong" => return Json(json!({"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"[]"}]}})).into_response(),
            "refused" => return StatusCode::TOO_MANY_REQUESTS.into_response(),
            "quota" => return (StatusCode::FORBIDDEN, Json(json!({"error":{"code":"insufficient_quota","message":SECRET}}))).into_response(),
            "permission" => return (StatusCode::FORBIDDEN, Json(json!({"error":{"code":"permission_denied","message":"insufficient_quota"}}))).into_response(),
            "plaintext" => SECRET.to_owned(),
            "key" => json!([{"url":"https://example.org/?a=synthetic%252Dsearch%252Dplan%252Dkey"}]).to_string(),
            "session" => json!({"items":[{"url":"https://example.org/","title":SESSION}]}).to_string(),
            "dense" => format!("[{}0]", "0,".repeat(33000)),
            _ => "[]".into(),
        };
        Json(json!({"jsonrpc":"2.0","id":2,"result":{"isError":q.starts_with("tool"),"content":[{"type":"text","text":text}]}})).into_response()
    }));
    let server = tokio::spawn(serve(listener, app));
    let errors = [
        "rpc",
        "rpc-limit",
        "wrong-limit",
        "ambiguous",
        "ambiguous-result",
        "http-rpc",
        "http-wrong",
        "http-notify",
        "stream-limit",
        "wrong",
        "refused",
        "quota",
        "permission",
        "plaintext",
        "key",
        "session",
        "dense",
        "tool",
    ];
    for q in errors {
        let error = invoke(&gw, addr, q).await.unwrap_err();
        assert_eq!(
            error.is::<refusal::ProviderLimit>(),
            matches!(
                q,
                "refused" | "quota" | "rpc-limit" | "stream-limit" | "http-rpc"
            ),
            "{q}: {error}"
        );
        let err = error.to_string();
        assert!(!err.contains(SECRET) && !err.contains(SESSION) && !err.contains("%252D"));
        let done = gw.active.snapshot(&gw.history).1;
        assert_eq!(done[0].status, 204);
        assert_eq!(
            done[1].status,
            match q {
                "refused" => 429,
                "quota" | "permission" | "http-rpc" | "http-wrong" | "http-notify" => 403,
                _ => 502,
            },
            "{q}"
        );
    }
    assert_eq!(
        invoke(&gw, addr, "empty").await?,
        "No matching sources found."
    );
    server.abort();
    drop(gw);
    let report = history::report(dir.path(), 1, "model")?;
    let total = report.total;
    let n = errors.len() as u64;
    assert_eq!(
        (
            total.attempts,
            total.requests,
            total.failed,
            total.cancelled
        ),
        (4 * (n + 1), n + 1, n, 0)
    );
    assert_eq!(report.groups["team/web_search_prime"].failed, n);
    Ok(())
}
