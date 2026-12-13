use super::*;
use crate::config::search_plan;
use crabforge_test_support::server::{Incoming, Router, any, serve};

#[test]
fn search_plans_preserve_order_and_do_not_repeat_services() -> Result<()> {
    use Service::*;
    assert_eq!(
        search_plan("brave+exa, tavily"),
        Some(vec![vec![Brave, Exa], vec![Tavily]])
    );
    for invalid in [
        "brave,brave",
        "exa+",
        "+you",
        "p/alias+exa",
        "unavailable",
        "tavily,,exa",
    ] {
        assert!(search_plan(invalid).is_none());
    }
    let keys = split_keys("first,second; first\nthird").unwrap();
    assert_eq!(&*keys, &["first", "second", "third"]);
    let pool = SearchPool::default();
    let now = Instant::now();
    use SearchKeyPick::{Order, Rotate};
    let original = pool.order(Brave, &keys, Rotate, now);
    pool.update(Brave, original[1].1, Some(now + Duration::from_secs(5)));
    assert_eq!(
        pool.order(Brave, &keys, Rotate, now),
        vec![original[2], original[0], original[1]]
    );
    let exa = pool.order(Exa, &keys, Rotate, now);
    assert_eq!(exa.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 1, 2]);
    assert_ne!(exa[0].1, original[0].1);
    assert_eq!(
        pool.order(Brave, &keys, Order, now),
        vec![original[0], original[2], original[1]]
    );
    assert_eq!(
        pool.order(Brave, &keys, Order, now + Duration::from_secs(6)),
        original
    );
    assert_eq!(
        pool.order(Brave, &keys, Rotate, now + Duration::from_secs(6)),
        vec![original[2], original[0], original[1]]
    );
    let q = Query::parse(&json!({"query":"q"}), 2)?;
    let result = |url: &str| Source::new(&q, url, "", "").unwrap();
    let mixed = merge(
        vec![
            vec![
                result("http://EXAMPLE.org/a/"),
                result("https://example.org/c"),
            ],
            vec![
                result("https://example.org/b"),
                result("https://example.org/a#copy"),
            ],
        ],
        2,
    )
    .finish(&q)?;
    assert_eq!(mixed.matches("example.org").count(), 3);
    assert!(mixed.find("/a/") < mixed.find("/b") && mixed.find("/b") < mixed.find("/c"));
    Ok(())
}

#[test]
fn api_payloads_match_provider_limits_and_envelopes() -> Result<()> {
    use Service::*;
    let q = Query::parse(
        &json!({"query":"测".repeat(510),"count":17,"recency_days":2}),
        6,
    )?;
    let page = "https://example.org/";
    for (vendor, path, key, limit) in [
        (DeepSeek, "/v1/tools/search", "query", 128),
        (Volcengine, "/search_api/web_search", "Query", 100),
        (ContextDev, "/v1/web/search", "query", 500),
        (Wsa, "/SearchPro", "Query", 510),
        (Ollama, "/api/web_search", "query", 510),
        (Firecrawl, "/v2/search", "query", 510),
        (Jina, "/", "q", 510),
    ] {
        let req = vendor.request(&q, "local-test", None)?;
        assert_eq!(req.url.path(), path);
        let value: Value =
            nextjson::from_slice(&req.request.body[0]).map_err(anyhow::Error::msg)?;
        assert_eq!(field(&value, key).chars().count(), limit);
        if vendor == Ollama {
            assert_eq!(value["max_results"], json!(10));
        }
        if vendor == Wsa {
            assert_eq!(value["Cnt"], json!(20));
        }
        if vendor == Jina {
            assert_eq!(
                req.request
                    .headers
                    .get("x-respond-with")
                    .unwrap()
                    .to_str()
                    .unwrap(),
                "no-content"
            );
        }
    }
    assert_eq!(
        You.request(&q, "", None)?.url.host_str(),
        Some("api.you.com")
    );
    assert_eq!(
        You.request(&q, "key", None)?.url.host_str(),
        Some("ydc-index.io")
    );
    assert_eq!(
        TinyFish.request(&q, "key", None)?.url.host_str(),
        Some("api.search.tinyfish.ai")
    );
    assert_eq!(
        endpoint("https://example.org/api/search").unwrap().path(),
        "/api/search"
    );
    assert!(endpoint("http://user@localhost/").is_none());
    assert!(endpoint("http://localhost/?url=test").is_none());
    let hit = json!({"url":page,"title":"A &amp; B","description":"<b>found</b>"});
    for (vendor, reply) in [
        (
            Volcengine,
            json!({"Result":{"WebResults":[{"Url":page,"Title":"A &amp; B","Summary":"found"}]}}),
        ),
        (
            Wsa,
            json!({"Response":{"Pages":["malformed",json!({"url":page,"title":"A &amp; B","passage":"A &amp; B","content":"found"}).to_string()]}}),
        ),
        (
            You,
            json!({"results":{"web":[],"news":[{"url":page,"title":"A &amp; B","snippets":["found"]}]}}),
        ),
        (Firecrawl, json!({"data":{"web":[hit]}})),
        (Firecrawl, json!({"data":[hit]})),
        (Jina, json!({"data":[hit]})),
        (ContextDev, json!({"results":[hit]})),
        (DeepSeek, json!({"results":[hit]})),
        (Searxng, json!({"results":[hit]})),
        (TinyFish, json!({"results":[hit]})),
        (Ollama, json!({"results":[hit]})),
    ] {
        let pages = reply::pages(vendor, &q, &reply)?;
        assert_eq!(pages.len(), 1, "{vendor:?}");
        assert!(pages[0].fields()[1..] == ["A & B", "found"], "{vendor:?}");
    }
    assert_eq!(
        reply::refusal(
            Wsa,
            &json!({"Response":{"Error":{"Code":"RequestLimitExceeded.Qps"}}})
        )?,
        Some(429)
    );
    assert_eq!(
        reply::refusal(
            Volcengine,
            &json!({"ResponseMetadata":{"Error":{"CodeN":10408}}})
        )?,
        Some(402)
    );
    Ok(())
}

#[test]
fn image_filters_use_the_image_host_and_skip_missing_originals() -> Result<()> {
    use Service::*;
    let q = Query::parse(
        &json!({"query":"maps", "images":true,"allowed_domains":["cdn.example.org"]}),
        6,
    )?;
    let img = "https://cdn.example.org/map.png";
    let page = "https://example.org/page";
    let blocked = "https://elsewhere.example.org/other.png";
    for (service, response) in [
        (
            Brave,
            json!({"results":[{"url":img},{"url":img,"properties":{"url":blocked}},{"url":page,"properties":{"url":img},"title":"Map"}]}),
        ),
        (
            Tavily,
            json!({"images":[blocked, img, {"url":img}], "results":[{"url":page}]}),
        ),
        (
            Searxng,
            json!({"results":[{"url":img,"img_src":blocked},{"url":page,"img_src":img,"title":"Map"}]}),
        ),
        (
            Firecrawl,
            json!({"data":{"web":[{"url":page}],"images":[{"url":img,"imageUrl":blocked},{"url":page,"imageUrl":img,"title":"Map"}]}}),
        ),
    ] {
        let request = service.request(&q, "", endpoint("http://localhost"))?;
        match service {
            Brave => assert!(request.url.path().ends_with("/images/search")),
            Searxng => assert!(request.url.query().unwrap().contains("categories=images")),
            _ => {
                let body = crate::json::bounded_value(&request.request.body[0]).unwrap();
                if service == Tavily {
                    assert_eq!(body["include_images"], json!(true));
                } else {
                    assert_eq!(body["sources"], json!(["images"]));
                }
            }
        }
        let pages = reply::pages(service, &q, &response)?;
        assert_eq!(pages.len(), 1, "{service:?}");
        assert_eq!(pages[0].fields()[0], img);
        if service != Tavily {
            assert_eq!(pages[0].fields()[1], "Map");
        }
    }
    Ok(())
}

#[tokio::test]
async fn search_reply_limits_apply_before_decoding_and_release_the_slot() -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server = tokio::spawn(async move {
        for headers in [
            "Content-Length: 2097153",
            "Content-Encoding: identity\r\nContent-Encoding: gzip\r\nContent-Length: 14",
            "Content-Length: 24",
            "Transfer-Encoding: chunked",
            "Content-Length: 14",
        ] {
            let (mut socket, _) = listener.accept().await?;
            let mut buf = [0; 2048];
            let mut read = 0;
            while !buf[..read].windows(4).any(|v| v == b"\r\n\r\n") {
                let n = socket.read(&mut buf[read..]).await?;
                assert_ne!(n, 0);
                read += n;
            }
            assert!(
                String::from_utf8_lossy(&buf[..read])
                    .to_ascii_lowercase()
                    .contains("accept-encoding: identity")
            );
            socket
                .write_all(
                    format!("HTTP/1.1 200 OK\r\n{headers}\r\nConnection: close\r\n\r\n").as_bytes(),
                )
                .await?;
            if headers.starts_with("Transfer") {
                socket.write_all(b"200001\r\n").await?;
                let mut body = vec![b' '; MAX_REPLY + 1];
                body[..14].copy_from_slice(br#"{"results":[]}"#);
                socket.write_all(&body).await?;
                let _ = socket.write_all(b"\r\n0\r\n\r\n").await;
            } else {
                let _ = socket.write_all(br#"{"results":[]}"#).await;
            }
        }
        Ok::<_, std::io::Error>(())
    });
    let client = ForwardClient::new();
    let query = Arc::new(Query::parse(&json!({"query":"docs"}), 6)?);
    let slots = Arc::new(Semaphore::new(1));
    let limits = Cooldowns::default();
    for expected in ["2 MiB", "encoding", "incomplete", "2 MiB", ""] {
        let req = Service::Searxng.request(&query, "", endpoint(&format!("http://{addr}")))?;
        let result = tokio::time::timeout(
            Duration::from_secs(5),
            exchange(
                &client,
                req,
                Format::Service(Service::Searxng),
                query.clone(),
                Arc::default(),
                slots.clone().try_acquire_owned()?,
                (&limits, [0; 32]),
            ),
        )
        .await?;
        if expected.is_empty() {
            assert!(matches!(result,Ok(Outcome::Pages(200, hits)) if hits.is_empty()));
        } else {
            let err = result.err().context("unexpected search result")?;
            assert!(
                err.to_string().contains(expected),
                "expected {expected}, got {err:#}"
            );
        }
        assert_eq!(slots.available_permits(), 1);
    }
    server.await??;
    Ok(())
}

#[tokio::test]
async fn search_exchanges_scope_credentials_and_reject_bad_replies() -> Result<()> {
    use Service::*;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut routes = Router::new();
    for (path, status, body) in [
        (
            "/brave",
            200,
            r#"{"web":{"results":[{"url":"https://example.org/","description":"found"}]}}"#,
        ),
        (
            "/tavily",
            200,
            r#"{"results":[{"url":"https://example.org/","content":"found"}]}"#,
        ),
        (
            "/exa",
            200,
            r#"{"results":[{"url":"https://example.org/","text":"found"}]}"#,
        ),
        (
            "/leak",
            200,
            r#"{"results":[{"url":"https://example.org/","text":"fixture-secret"}]}"#,
        ),
        (
            "/escaped",
            200,
            r#"{"results":[{"url":"https://example.org/?k=fixture%252d%2573ecret"}]}"#,
        ),
        (
            "/previous",
            200,
            r#"{"results":[{"url":"https://example.org/","title":"previous&#45;%6bey"}]}"#,
        ),
        ("/error", 200, r#"{"error":"fixture-secret"}"#),
        ("/quota", 400, r#"{"error":{"code":"quota_exceeded"}}"#),
        (
            "/credit",
            200,
            r#"{"error":{"type":"insufficient_balance"}}"#,
        ),
        (
            "/permission",
            403,
            r#"{"error":{"message":"quota_exceeded"}}"#,
        ),
        ("/missing", 200, "{}"),
        ("/invalid", 200, "{"),
        ("/redirect", 302, "fixture-secret"),
        ("/limit", 429, "fixture-secret"),
        ("/failure", 500, "fixture-secret"),
    ] {
        let tx = tx.clone();
        routes = routes.route(
            path,
            any(move |request: Incoming| {
                tx.send(request).unwrap();
                async move {
                    (
                        courierust::courierust_http::StatusCode::from_u16(status),
                        [("location", "/brave"), ("retry-after", "7")],
                        body,
                    )
                }
            }),
        );
    }
    let task = tokio::spawn(serve(listener, routes));
    let client = ForwardClient::new();
    let q = Arc::new(Query::parse(
        &json!({"query":"manuals","recency_days":7,"count":2}),
        6,
    )?);
    let slots = Arc::new(Semaphore::new(1));
    let secret = "fixture-secret";
    let limits = Cooldowns::default();
    let keys = Arc::new(split_keys("fixture-secret,previous-key").unwrap());
    for (vendor, path, header) in [
        (Brave, "brave", "x-subscription-token"),
        (Tavily, "tavily", "authorization"),
        (Exa, "exa", "x-api-key"),
    ] {
        let mut req = vendor.request(&q, secret, None)?;
        assert!(req.request.headers.contains_key(header));
        assert!(!format!("{req:?}").contains(secret));
        let query = req.url.query().unwrap_or_default();
        if vendor == Brave {
            assert!(query.contains("count=2") && query.contains("freshness="));
        }
        req.url = format!("http://{addr}/{path}?{query}").parse()?;
        req.request.uri = req.url[url::Position::BeforePath..].parse()?;
        let Outcome::Pages(200, pages) = exchange(
            &client,
            req,
            Format::Service(vendor),
            q.clone(),
            keys.clone(),
            slots.clone().try_acquire_owned()?,
            (&limits, [1; 32]),
        )
        .await?
        else {
            anyhow::bail!("rejected")
        };
        let wire = rx.try_recv()?;
        assert!(
            wire.headers
                .get(header)
                .unwrap()
                .to_str()?
                .ends_with(secret)
        );
        if vendor != Brave {
            let body: Value = nextjson::from_slice(&wire.body).map_err(anyhow::Error::msg)?;
            assert_eq!(
                body[if vendor == Exa {
                    "numResults"
                } else {
                    "max_results"
                }],
                json!(2)
            );
            assert!(
                body.get(if vendor == Exa {
                    "startPublishedDate"
                } else {
                    "start_date"
                })
                .is_some()
            );
        }
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].fields()[2], "found");
    }
    for path in [
        "leak", "escaped", "previous", "error", "missing", "invalid", "redirect", "limit",
        "failure",
    ] {
        let mut req = Exa.request(&q, secret, None)?;
        req.url = format!("http://{addr}/{path}").parse()?;
        req.request.uri = req.url.path().parse()?;
        let out = exchange(
            &client,
            req,
            Format::Service(Exa),
            q.clone(),
            keys.clone(),
            slots.clone().try_acquire_owned()?,
            (&limits, [2; 32]),
        )
        .await;
        if path == "limit" {
            assert!(matches!(out,Ok(Outcome::Refused(429,d)) if d==Duration::from_secs(7)));
            assert!(limits.remaining(&[2; 32]).is_some());
        } else if matches!(path, "redirect" | "failure") {
            assert!(matches!(out, Ok(Outcome::Failed(302 | 500))));
        } else {
            assert!(
                !out.err()
                    .context("unexpected success")?
                    .to_string()
                    .contains(secret)
            );
        }
        rx.try_recv()?;
        assert!(rx.try_recv().is_err());
    }
    for (path, expected) in [
        ("quota", Some(400)),
        ("credit", Some(200)),
        ("permission", None),
    ] {
        let request = crate::exchange::Submission::post(format!("http://{addr}/{path}"))
            .segments(Vec::new())?;
        let result = exchange(
            &client,
            request,
            Format::Kimi,
            q.clone(),
            keys.clone(),
            slots.clone().try_acquire_owned()?,
            (&limits, [3; 32]),
        )
        .await;
        if let Some(status) = expected {
            let error = result.err().context("missing quota refusal")?;
            assert_eq!(
                error.downcast_ref::<refusal::ProviderLimit>().map(|e| e.0),
                Some(status)
            );
        } else {
            assert!(matches!(result, Ok(Outcome::Failed(403))));
        }
    }
    task.abort();
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn explicit_retry_after_survives_key_reordering_and_late_success() {
    let pool = SearchPool::default();
    let order = |service, keys| pool.order(service, keys, SearchKeyPick::Order, Instant::now());
    let keys = split_keys("first, second").unwrap();
    let first = order(Service::Brave, &keys)[0].1;
    let limits = &pool.api_limits;
    let held = pool.permits.clone().try_acquire_many_owned(8).unwrap();
    let pending = pool.api_permit(&first, std::future::ready(true));
    tokio::pin!(pending);
    assert!(futures_util::poll!(&mut pending).is_pending());
    limits.pause(first, Duration::MAX);
    drop(held);
    assert!(pending.await.unwrap().is_none());
    assert_eq!(pool.permits.available_permits(), 8);
    tokio::time::advance(Duration::from_secs(10)).await;
    limits.pause(first, Duration::from_secs(1));
    pool.update(Service::Brave, first, None);
    let reordered = split_keys("second,first").unwrap();
    let ids = order(Service::Brave, &reordered);
    assert_eq!(
        limits.remaining(&ids[1].1),
        Some(Duration::from_secs(86400 - 10))
    );
    assert_eq!(limits.remaining(&ids[0].1), None);
    assert_eq!(limits.remaining(&order(Service::Exa, &keys)[0].1), None);
    assert_eq!(pool.plan_limits.remaining(&first), None);
    tokio::time::advance(Duration::from_secs(86400 - 10)).await;
    assert!(
        pool.api_permit(&first, std::future::ready(true))
            .await
            .unwrap()
            .is_some()
    );
}
