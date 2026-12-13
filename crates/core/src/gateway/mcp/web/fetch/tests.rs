use super::*;
use crabforge_test_support::server::{Incoming, Router, get, serve};
use nextjson::json;
use std::{
    net::SocketAddr,
    sync::atomic::{AtomicUsize, Ordering},
};
use ureq::{
    Agent,
    config::Config,
    unversioned::{
        resolver::{ResolvedSocketAddrs, Resolver},
        transport::NextTimeout,
    },
};

#[derive(Debug)]
struct Fixture(SocketAddr);

impl Resolver for Fixture {
    fn resolve(
        &self,
        uri: &http::Uri,
        _: &Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        assert_eq!(uri.host(), Some("page.example.org"));
        let mut out = self.empty();
        out.push(self.0);
        Ok(out)
    }
}

#[tokio::test]
async fn redirects_are_checked_before_each_request_and_links_use_the_final_address() -> Result<()> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let routes = Router::new()
        .route("/start",get(|_: Incoming| async { (http::StatusCode::FOUND,[("location","/guide/index")],"") }))
        .route("/private",get(|_: Incoming| async { (http::StatusCode::TEMPORARY_REDIRECT,[("location","http://127.0.0.1/")],"") }))
        .route("/guide/index",get(|Incoming{headers,..}| async move {
            assert!(!headers.contains_key("authorization") && !headers.contains_key("cookie"));
            ([("content-type","text/html; charset=UTF-8")],"<title> Example &amp; docs </title><script>secret()</script><h1>Guide</h1><p>visit <a href='next?a=1&amp;b=2'> next </a>.</p><ol><li>One</li><li><code>two</code></li></ol><pre> a\n  b</pre>")
        }));
    let server = tokio::spawn(serve(listener, routes));
    let config = Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .build();
    let client = ForwardClient::with_resolver(None, config, move || Fixture(addr));
    let page = |path: &str| {
        Page::parse(
            &json!({"url":format!("http://page.example.org/{path}")}),
            false,
        )
    };
    let start = page("start")?;
    let hits = AtomicUsize::new(0);
    let downloaded = start
        .download(&client, || async {
            hits.fetch_add(1, Ordering::Relaxed);
            true
        })
        .await?;
    let rendered = start.render(downloaded, &CancellationToken::new())?;
    assert_eq!(hits.load(Ordering::Relaxed), 2);
    for expected in [
        "URL: http://page.example.org/guide/index",
        "Title: Example & docs",
        "# Guide",
        "visit [next](http://page.example.org/guide/next?a=1&b=2).",
        "1. One\n2. `two`",
        "```\n a\n  b\n```",
    ] {
        assert!(rendered.contains(expected), "{rendered}");
    }
    assert!(!rendered.contains("secret"));
    let invalid = page("private")?.download(&client, || async { true }).await;
    assert!(invalid.err().unwrap().to_string().contains("public"));
    let withdrawn = start
        .download(&client, || async {
            hits.fetch_add(1, Ordering::Relaxed) == 2
        })
        .await;
    assert!(withdrawn.err().unwrap().to_string().contains("unavailable"));
    server.abort();
    Ok(())
}

#[test]
fn pages_apply_unicode_offsets_and_decode_declared_charsets() -> Result<()> {
    let url = "https://example.org/guide";
    let page = Page::parse(&json!({"url":url,"offset":1,"max_chars":2}), false)?;
    let render = |mime: &str, bytes: Bytes| {
        page.render(
            Download {
                url: page.url.clone(),
                mime: mime.into(),
                bytes,
            },
            &CancellationToken::new(),
        )
    };
    let part = render("text/plain", Bytes::from_static("一🍊三四".as_bytes()))?;
    assert!(
        part.contains("\n\n🍊三\n\n[1 more characters: call web_fetch with offset=3"),
        "{part}"
    );
    assert!(
        render(
            "text/html",
            Bytes::from_static(b"<meta charset=windows-1252><p>a\xe9b</p>")
        )?
        .ends_with("éb")
    );
    assert!(
        render(
            "text/plain; charset=windows-1252",
            Bytes::from_static(b"x\xe9z")
        )?
        .ends_with("éz")
    );
    assert!(render("image/png", Bytes::from_static(b"png")).is_err());
    assert!(Page::parse(&json!({"url":url,"offset":-1}), false).is_err());
    for target in [
        "file:///C:/secret",
        "http://127.1/",
        "http://[::ffff:127.0.0.1]/",
        "http://localhost/",
        "https://user:pass@example.org",
        "http://foo.local/",
        "https://example.org/me%40example.org",
    ] {
        assert!(
            Page::parse(&json!({"url":target}), true).is_err(),
            "{target}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn page_download_rejects_truncation_oversize_and_unrequested_encodings() -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let (tx, mut rx) = tokio::sync::mpsc::channel(1);
    let server = tokio::spawn(async move {
        for (header, body) in [
            ("Content-Length: 5242881", ""),
            ("Content-Length: 50", "partial"),
            (
                "Content-Encoding: identity\r\nContent-Encoding: gzip\r\nContent-Length: 0",
                "",
            ),
            ("Transfer-Encoding: chunked", "500001\r\n"),
            ("Content-Length: 50", "waiting"),
        ] {
            let (mut stream, _) = listener.accept().await?;
            let mut bytes = [0; 2048];
            let mut len = 0;
            while !bytes[..len].windows(4).any(|v| v == b"\r\n\r\n") {
                let n = stream.read(&mut bytes[len..]).await?;
                assert_ne!(n, 0);
                len += n;
            }
            assert!(
                !String::from_utf8_lossy(&bytes[..len])
                    .to_ascii_lowercase()
                    .contains("transfer-encoding")
            );
            stream
                .write_all(
                    format!("HTTP/1.1 200 OK\r\n{header}\r\nConnection: close\r\n\r\n{body}")
                        .as_bytes(),
                )
                .await?;
            if header.starts_with("Transfer") {
                stream.write_all(&vec![b'x'; MAX_BYTES + 1]).await?;
                let _ = stream.write_all(b"\r\n0\r\n\r\n").await;
            } else if body == "waiting" {
                // The dropped download must interrupt the in-flight read.
                tx.send(()).await.unwrap();
                assert!(matches!(stream.read(&mut bytes).await, Ok(0) | Err(_)));
            }
        }
        Ok::<_, std::io::Error>(())
    });
    let client = ForwardClient::with_resolver(
        None,
        Agent::config_builder().proxy(None).build(),
        move || Fixture(addr),
    );
    let page = Page::parse(&json!({"url":"http://page.example.org/"}), false)?;
    for expected in ["5 MiB", "incomplete", "encoding", "5 MiB"] {
        let err = page
            .download(&client, || async { true })
            .await
            .err()
            .unwrap();
        assert!(
            err.to_string().contains(expected),
            "expected {expected}, got {err:#}"
        );
    }
    tokio::select! {
        biased;
        _=page.download(&client,||async {true})=>panic!("download finished before cancellation"),
        ready=tokio::time::timeout(std::time::Duration::from_secs(3),rx.recv())=>assert_eq!(ready?,Some(())),
    }
    tokio::time::timeout(std::time::Duration::from_secs(3), server).await???;
    Ok(())
}
