use super::*;
use anyhow::{Context, ensure};
use crabforge_test_support::Response;
use std::{collections::BTreeMap, sync::Mutex};

pub(super) async fn frame(stream: &mut Response) -> Result<Value> {
    let mut body = Vec::new();
    let heartbeat = b": crabforge\n\n";
    while !body.ends_with(b"\n\n") {
        body.extend_from_slice(&stream.chunk().await?.context("missing SSE message")?);
        while body.starts_with(heartbeat) {
            body.drain(..heartbeat.len());
        }
    }
    let json = std::str::from_utf8(&body)?
        .trim()
        .strip_prefix("event: message\ndata: ")
        .context("missing data")?;
    nextjson::from_str(json).map_err(anyhow::Error::msg)
}

#[tokio::test]
async fn questions_are_scoped_one_shot_and_answerable_under_full_load() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let channels = Arc::new(Mutex::new(BTreeMap::<String, mpsc::Sender<Value>>::new()));
    let (observed, mut answers) = mpsc::unbounded_channel();
    let app = Router::new().route("/{name}",post(move |Incoming {body,headers,param,..}|{
        let channels = channels.clone();
        let observed = observed.clone();
        async move {
            let rpc:Value = nextjson::from_slice(&body).unwrap();
            match rpc.get("method").and_then(Value::as_str) {
                Some("initialize") => {
                    assert!(rpc.pointer("/params/capabilities/elicitation/form").is_some());
                    assert!(rpc.pointer("/params/capabilities/sampling").is_none());
                    assert!(!headers.contains_key("mcp-session-id"));
                    return ([("mcp-session-id",format!("private-{param}"))],json!({"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-11-25"}}).to_string()).into_response();
                }
                Some("notifications/initialized") => return StatusCode::ACCEPTED.into_response(),
                Some("tools/list") => return json!({"jsonrpc":"2.0","id":rpc["id"],"result":{"tools":[{"name":"ask"}]}}).to_string().into_response(),
                Some("tools/call") => (),
                None => {
                    assert_eq!(headers.get("mcp-session-id").unwrap().to_str().unwrap(),format!("private-{param}"));
                    observed.send((param.clone(),rpc.clone())).unwrap();
                    let tx = channels.lock().unwrap()[&param].clone();
                    tx.send(rpc).await.unwrap();
                    return StatusCode::ACCEPTED.into_response();
                }
                _ => panic!("unexpected request"),
            }
            let (tx,mut rx) = mpsc::channel(1);
            channels.lock().unwrap().insert(param.clone(),tx);
            let events = async_stream::stream! {
                let id = &rpc["id"];
                let kind = rpc.pointer("/params/arguments/kind").and_then(Value::as_str).unwrap_or_default();
                let method = match kind {"sampling" => "sampling/createMessage", "roots" => "roots/list", _ => "elicitation/create"};
                let params = match kind {
                    "url" => json!({"mode":"url","message":"Open?","elicitationId":"opaque","url":"https://example.org/confirm"}),
                    "unsafe" => json!({"mode":"url","message":"Open?","elicitationId":"opaque","url":"http://example.org/confirm"}),
                    "ambiguous" => json!({"message":"Open?","elicitationId":"opaque","requestedSchema":{"type":"object","properties":{}}}),
                    _ => json!({"message":"Continue?","requestedSchema":{"type":"object","properties":{"name":{"type":"string"}}}}),
                };
                for n in 0..if kind=="twice" {2} else {1} {
                    // The question may have the same ID as the request being answered.
                    let ask = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
                    yield Ok::<_,std::io::Error>(format!("data: {ask}\n\n"));
                    let Some(answer) = rx.recv().await else {return};
                    assert_eq!(answer["id"],*id,"question {n}");
                }
                let reply = json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":param}]}});
                yield Ok(format!("data: {reply}\n\n"));
            };
            ([("content-type","text/event-stream")],Body::from_stream(events)).into_response()
        }
    }));
    let mock = tokio::spawn(serve(listener, app));
    for i in 0..8 {
        library::edit(
            root,
            library::Edit::Save {
                name: format!("s{i}"),
                expected: None,
                source: json!({"transport":"http","url":format!("http://{addr}/s{i}")}).to_string(),
            },
        )?;
    }
    let service = Service::start(root).await?;
    let key = config::token(root)?;
    let other = keys::manage(root, "add", "", "Other client", vec![], vec![])?;
    let other = other["key"].as_str().unwrap();
    let client = Client::with_timeout(Duration::from_secs(15));
    let url = format!("http://{}/mcp/crabforge/hub", service.addr);
    let init = |caps: Value| {
        client.post(&url).bearer_auth(&key).body(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":caps}}).to_string()).send()
    };
    let hello = init(json!({"elicitation":{}})).await?;
    let sid = hello.headers().get("mcp-session-id").unwrap().to_str()?;
    assert_eq!(sid.len(), 32);
    let send = |secret: &str, sid: &str, body: Value| {
        client
            .post(&url)
            .bearer_auth(secret)
            .header("mcp-session-id", sid)
            .body(body.to_string())
    };
    let call = |i: usize, kind: &str| json!({"jsonrpc":"2.0","id":i,"method":"tools/call","params":{"name":format!("s{i}__ask"),"arguments":{"kind":kind}}});
    let ask = |sid: &str, i: usize, kind: &str| {
        send(&key, sid, call(i, kind))
            .header("accept", "application/json, text/event-stream")
            .send()
    };
    let reply = |q: &Value, name: &str| json!({"jsonrpc":"2.0","id":q["id"],"result":{"action":"accept","content":{"name":name}}});
    for (session, kind, accept) in [
        ("unknown", "form", "text/event-stream"),
        (sid, "form", "text/event-stream;q=0"),
        (sid, "sampling", "text/event-stream"),
        (sid, "roots", "text/event-stream"),
        (sid, "url", "text/event-stream"),
    ] {
        let result = data(
            send(&key, session, call(0, kind))
                .header("accept", accept)
                .send()
                .await?,
        )
        .await?;
        assert_eq!(result.pointer("/result/content/0/text"), Some(&json!("s0")));
        assert_eq!(
            answers.recv().await.unwrap().1["error"]["code"],
            json!(-32601)
        );
    }
    let mut waiting = Vec::new();
    for i in 0..8 {
        let mut stream = ask(sid, i, "form").await?;
        assert_eq!(
            stream.headers().get("content-type").unwrap().to_str()?,
            "text/event-stream"
        );
        let question = frame(&mut stream).await?;
        assert_eq!(question["method"], json!("elicitation/create"));
        assert_eq!(
            question["params"]["message"],
            json!(format!("s{i}: Continue?"))
        );
        assert_eq!(question["id"].as_str().unwrap().len(), 32);
        waiting.push((stream, question));
    }
    assert_eq!(ask(sid, 0, "form").await?.status().as_u16(), 429);
    let question = &waiting[0].1;
    let answer = reply(question, "wrong");
    let direct = client
        .post(format!("http://{}/mcp/s0", service.addr))
        .bearer_auth(&key)
        .header("mcp-session-id", sid)
        .body(answer.to_string());
    let invalid = json!({"jsonrpc":"2.0","id":question["id"],"result":{"action":"decline","content":{"name":"unexpected"}}});
    let nested = json!({"jsonrpc":"2.0","id":question["id"],"result":{"action":"accept","content":{"name":{"unexpected":true}}}});
    for rejected in [
        direct,
        send(other, sid, answer.clone()),
        send(&key, "another", answer),
        send(&key, sid, invalid),
        send(&key, sid, nested),
    ] {
        assert_eq!(
            data(rejected.send().await?).await?["error"]["code"],
            json!(-32600)
        );
    }
    for (i, (mut stream, question)) in waiting.into_iter().enumerate().rev() {
        let name = format!("s{i}");
        let answer = reply(&question, &name);
        assert_eq!(
            send(&key, sid, answer.clone())
                .send()
                .await?
                .status()
                .as_u16(),
            202
        );
        let result = frame(&mut stream).await?;
        assert_eq!(result["id"], json!(i));
        assert_eq!(result.pointer("/result/content/0/text"), Some(&json!(name)));
        let received = answers.recv().await.unwrap();
        assert_eq!(received.0, name);
        assert_eq!(received.1["result"], answer["result"]);
        assert_eq!(
            data(send(&key, sid, answer).send().await?).await?["error"]["code"],
            json!(-32600)
        );
    }
    let mut twice = ask(sid, 0, "twice").await?;
    let first = frame(&mut twice).await?;
    // Cross the ordinary two-minute dispatch and socket deadlines while the
    // upstream POST is still waiting for a person to answer the first form.
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(150)).await;
    tokio::time::resume();
    let decline = json!({"jsonrpc":"2.0","id":first["id"],"result":{"action":"decline"}});
    assert_eq!(
        send(&key, sid, decline).send().await?.status().as_u16(),
        202
    );
    let second = frame(&mut twice).await?;
    assert_ne!(first["id"], second["id"]);
    let failure =
        json!({"jsonrpc":"2.0","id":second["id"],"error":{"code":-32001,"message":"cancelled"}});
    assert_eq!(
        send(&key, sid, failure).send().await?.status().as_u16(),
        202
    );
    assert!(frame(&mut twice).await?.get("result").is_some());
    assert_eq!(
        answers.recv().await.unwrap().1["result"]["action"],
        json!("decline")
    );
    assert_eq!(
        answers.recv().await.unwrap().1["error"]["code"],
        json!(-32001)
    );
    let mut abandoned = ask(sid, 1, "form").await?;
    let obsolete = frame(&mut abandoned).await?;
    drop(abandoned);
    // A fresh call on the same server has to acquire the interrupted
    // invocation's transport slot before it can send a new question.
    let mut next = timeout(Duration::from_secs(5), ask(sid, 1, "form")).await??;
    let newer = frame(&mut next).await?;
    assert_ne!(obsolete["id"], newer["id"]);
    assert_eq!(
        data(send(&key, sid, reply(&obsolete, "late")).send().await?).await?["error"]["code"],
        json!(-32600)
    );
    let reset = timeout(
        Duration::from_secs(3),
        send(
            &key,
            sid,
            json!({"jsonrpc":"2.0","id":33,"method":"initialize","params":{"capabilities":{}}}),
        )
        .send(),
    )
    .await??;
    assert_eq!(
        reset.headers().get("mcp-session-id").unwrap().to_str()?,
        sid
    );
    assert_eq!(frame(&mut next).await?["error"]["code"], json!(-32603));
    assert_eq!(
        data(send(&key, sid, reply(&newer, "stale")).send().await?).await?["error"]["code"],
        json!(-32600)
    );
    assert!(answers.try_recv().is_err());
    let hello = init(json!({"elicitation":{"url":{},"form":{}}})).await?;
    let sid = hello.headers().get("mcp-session-id").unwrap().to_str()?;
    for kind in ["unsafe", "ambiguous"] {
        assert!(
            data(ask(sid, 0, kind).await?)
                .await?
                .get("result")
                .is_some()
        );
        assert_eq!(
            answers.recv().await.unwrap().1["error"]["code"],
            json!(-32602)
        );
    }
    let mut changed = ask(sid, 2, "url").await?;
    let previous = frame(&mut changed).await?;
    assert_eq!(
        data(send(&key, sid, reply(&previous, "content")).send().await?).await?["error"]["code"],
        json!(-32600)
    );
    let saved: Value = nextjson::from_str(&library::edit(root, library::Edit::Read)?).unwrap();
    assert_eq!(saved["servers"][2]["name"], json!("s2"));
    library::edit(
        root,
        library::Edit::Save {
            name: "s2".into(),
            expected: Some(saved["servers"][2]["revision"].as_str().unwrap().into()),
            source: json!({"transport":"http","url":format!("http://{addr}/replacement")})
                .to_string(),
        },
    )?;
    let answer = json!({"jsonrpc":"2.0","id":previous["id"],"result":{"action":"accept"}});
    send(&key, sid, answer).send().await?;
    assert_eq!(frame(&mut changed).await?["error"]["code"], json!(-32603));
    assert!(answers.try_recv().is_err());
    let mut expired = ask(sid, 0, "url").await?;
    let question = frame(&mut expired).await?;
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(601)).await;
    tokio::time::resume();
    assert_eq!(frame(&mut expired).await?["error"]["code"], json!(-32000));
    let answer = json!({"jsonrpc":"2.0","id":question["id"],"result":{"action":"accept"}});
    assert_eq!(
        data(send(&key, sid, answer).send().await?).await?["error"]["code"],
        json!(-32600)
    );
    let mut cancelled = ask(sid, 0, "url").await?;
    let q = frame(&mut cancelled).await?;
    assert_eq!(q["params"]["url"], json!("https://example.org/confirm"));
    let cancel =
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":0}});
    assert_eq!(send(&key, sid, cancel).send().await?.status().as_u16(), 202);
    assert_eq!(frame(&mut cancelled).await?["error"]["code"], json!(-32800));
    let late = json!({"jsonrpc":"2.0","id":q["id"],"result":{"action":"accept"}});
    assert_eq!(
        data(send(&key, sid, late).send().await?).await?["error"]["code"],
        json!(-32600)
    );
    let named = keys::manage(root, "add", "", "One tool", vec![], vec![])?;
    let secret = named["key"].as_str().unwrap();
    let hello = client.post(&url).bearer_auth(secret).body(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{"elicitation":{"form":{}}}}}).to_string()).send().await?;
    let named_session = hello.headers().get("mcp-session-id").unwrap().to_str()?;
    let mut lost = send(secret, named_session, call(3, "form"))
        .header("accept", "text/event-stream")
        .send()
        .await?;
    let question = frame(&mut lost).await?;
    keys::manage(
        root,
        "mcp",
        named["id"].as_str().unwrap(),
        "",
        vec!["none".into()],
        vec![],
    )?;
    assert_eq!(
        send(secret, named_session, reply(&question, "withdrawn"))
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    assert_eq!(
        timeout(Duration::from_secs(9), frame(&mut lost)).await??["error"]["code"],
        json!(-32603)
    );
    let mut revoked = ask(sid, 0, "url").await?;
    let question = frame(&mut revoked).await?;
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":false}"#,
    )?;
    let answer = json!({"jsonrpc":"2.0","id":question["id"],"result":{"action":"accept"}});
    send(&key, sid, answer).send().await?;
    ensure!(frame(&mut revoked).await?.get("error").is_some());
    assert!(answers.try_recv().is_err());
    service.stop().await;
    mock.abort();
    Ok(())
}

#[tokio::test]
async fn stdio_questions_never_forward_sampling_and_survive_reused_ids() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    #[cfg(windows)]
    let (command, args) = (
        "powershell.exe",
        vec![
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"
        $null = [Console]::ReadLine()
        [Console]::WriteLine('{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18"}}')
        $null = [Console]::ReadLine()
        $null = [Console]::ReadLine()
        [Console]::WriteLine('{"jsonrpc":"2.0","id":2,"method":"sampling/createMessage","params":{}}')
        if ([Console]::ReadLine() -notmatch '-32601') {exit 2}
        [Console]::WriteLine('{"jsonrpc":"2.0","id":"question","method":"elicitation/create","params":{"message":"local: Ready?","requestedSchema":{"type":"object","properties":{}}}}')
        $reply = [Console]::ReadLine()
        if ($reply -notmatch 'question' -or $reply -notmatch 'accept') {exit 3}
        [Console]::WriteLine('{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"confirmed"}]}}')
    "#,
        ],
    );
    #[cfg(not(windows))]
    let (command, args) = (
        "/bin/sh",
        vec![
            "-c",
            r#"
        read -r request
        printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18"}}'
        read -r initialized
        read -r request
        printf '%s\n' '{"jsonrpc":"2.0","id":2,"method":"sampling/createMessage","params":{}}'
        read -r reply
        case "$reply" in *-32601*) ;; *) exit 2;; esac
        printf '%s\n' '{"jsonrpc":"2.0","id":"question","method":"elicitation/create","params":{"message":"local: Ready?","requestedSchema":{"type":"object","properties":{}}}}'
        read -r reply
        case "$reply" in *question*accept*|*accept*question*) ;; *) exit 3;; esac
        printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"confirmed"}]}}'
    "#,
        ],
    );
    library::edit(
        root,
        library::Edit::Save {
            name: "local".into(),
            expected: None,
            source: json!({"transport":"stdio","command":command,"args":args}).to_string(),
        },
    )?;
    let service = Service::start(root).await?;
    let client = Client::with_timeout(Duration::from_secs(15));
    let key = config::token(root)?;
    let url = format!("http://{}/mcp/run/local", service.addr);
    let post = |rpc: Value| {
        client
            .post(&url)
            .bearer_auth(&key)
            .header("accept", "text/event-stream, application/json")
            .body(rpc.to_string())
    };
    let init = post(json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"capabilities":{"elicitation":{}}}})).send().await?;
    let session = init.headers().get("mcp-session-id").unwrap().to_str()?;
    let mut call = post(
        json!({"jsonrpc":"2.0","id":"client","method":"tools/call","params":{"name":"inspect"}}),
    )
    .header("mcp-session-id", session)
    .send()
    .await?;
    let q = frame(&mut call).await?;
    assert_eq!(q["params"]["message"], json!("local: Ready?"));
    assert_ne!(q["id"], json!("question"));
    let response =
        post(json!({"jsonrpc":"2.0","id":q["id"],"result":{"action":"accept","content":{}}}))
            .header("mcp-session-id", session)
            .send()
            .await?;
    assert_eq!(response.status().as_u16(), 202);
    let result = frame(&mut call).await?;
    assert_eq!(result["id"], json!("client"));
    assert_eq!(result["result"]["content"][0]["text"], json!("confirmed"));
    service.stop().await;
    Ok(())
}
