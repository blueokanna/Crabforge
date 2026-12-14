//! Exercise the installed App Server against a loopback Responses provider.
//! The process uses a disposable home and receives only the fixture key.
use super::*;
use crate::translate::Format;
use crabforge_test_support::server::{Incoming, IntoResponse, Router, post, serve};

#[tokio::test]
#[ignore = "requires a local Codex ChatGPT login and online usage access"]
async fn official_codex_links_and_unlinks_without_signing_out() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let status = local_status(root).await?;
    assert!(status.available && !status.linked);
    assert!(crate::config::load(root)?.providers.is_empty());
    link_local(root).await?;
    let provider = crate::config::load(root)?.providers.remove(0);
    assert!(provider.codex_subscription && !provider.models.is_empty());
    let usage = crate::usage::provider(root, &provider.id).await?;
    assert!(!usage.windows.is_empty());
    println!(
        "Verified {} models and a quota response",
        provider.models.len()
    );
    logout(root).await?;
    let status = local_status(root).await?;
    assert!(status.available && !status.linked && status.disconnected);
    assert!(models(root).await.is_err());
    Ok(())
}

#[tokio::test]
#[ignore = "requires the official Codex App Server on PATH or CRABFORGE_CODEX"]
async fn official_codex_scopes_search_to_the_requested_thread() -> Result<()> {
    let root = tempfile::tempdir()?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let (send, mut requests) = mpsc::unbounded_channel();
    let router = Router::new().route("/v1/responses",post(move |req: Incoming| {
        let send = send.clone();
        async move {
            send.send(req).unwrap();
            let item=json!({"type":"message","id":"msg_fixture","role":"assistant","status":"completed","content":[{"type":"output_text","text":"Done","annotations":[]}]});
            let frames = [
                json!({"type":"response.created","response":{"id":"resp_fixture","status":"in_progress","output":[]}}),
                json!({"type":"response.output_item.done","output_index":0,"item":item}),
                json!({"type":"response.completed","response":{"id":"resp_fixture","status":"completed","output":[item]}}),
            ];
            let data = frames.iter().map(|v| format!("event: {}\ndata: {v}\n\n",v["type"].as_str().unwrap())).collect::<String>();
            ([("content-type","text/event-stream")],data).into_response()
        }
    }));
    let fixture = tokio::spawn(serve(listener, router));
    let mut command = Command::from(DesktopClient::Codex.command()?);
    command.env_clear();
    for key in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "PATHEXT",
        "COMSPEC",
        "TMP",
        "TEMP",
        "TMPDIR",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    for key in ["CODEX_HOME", "HOME", "USERPROFILE"] {
        command.env(key, root.path());
    }
    Server::configure(&mut command);
    command.current_dir(root.path())
        .env("CF_FIXTURE_KEY","local-fixture")
        .env("NO_PROXY","127.0.0.1,localhost")
        .env("HTTPS_PROXY","http://127.0.0.1:1")
        .env("HTTP_PROXY","http://127.0.0.1:1")
        .args(["--config","model_provider=\"fixture\"","--config"])
        .arg(format!(r#"model_providers.fixture={{name="Loopback",base_url="http://{address}/v1",wire_api="responses",env_key="CF_FIXTURE_KEY"}}"#));
    let mut runtime = Runtime {
        identity: Revision::default(),
        server: Server::initialize(&mut command).await?,
        threads: VecDeque::new(),
    };
    let prompt = WebPrompt::parse_codex(
        br#"{"model":"gpt-5.4","messages":[{"role":"user","content":"hello"}]}"#,
    )?;
    for live in [None, Some(false), Some(true), None] {
        let tool=live.map(|live|json!({"type":"web_search","external_web_access":live,"filters":{"allowed_domains":["example.org"]},"user_location":{"type":"approximate","city":"Paris","country":"FR"},"search_context_size":"low"}));
        let body = json!({"tools":tool.as_slice(),"input":"hello"});
        let (search, _) = CodexSearch::split(Format::Responses, body.to_string().into())?;
        let (thread, _) = runtime.open_thread("gpt-5.4", search).await?;
        let answer = timeout(
            Duration::from_secs(30),
            runtime.turn(&thread, "hello", None, &prompt, None),
        )
        .await??;
        assert_eq!(answer, "Done");
        let request = requests.try_recv()?;
        assert_eq!(
            request
                .headers
                .get("authorization")
                .unwrap()
                .to_str()
                .unwrap(),
            "Bearer local-fixture"
        );
        let wire =
            crate::json::unique_object(&request.body).context("invalid Responses request")?;
        let tools = wire["tools"].as_array().unwrap();
        assert!(
            tools
                .iter()
                .all(
                    |tool| tool.get("name").and_then(Value::as_str) == Some("message_user")
                        || tool["type"] == json!("web_search")
                ),
            "{tools:?}"
        );
        let search = tools
            .iter()
            .filter(|v| v["type"] == json!("web_search"))
            .collect::<Vec<_>>();
        assert_eq!(search.len(), usize::from(live.is_some()));
        if let Some(expected) = tool {
            for path in [
                "/external_web_access",
                "/filters/allowed_domains",
                "/search_context_size",
                "/user_location/city",
                "/user_location/country",
            ] {
                assert_eq!(search[0].pointer(path), expected.pointer(path), "{path}");
            }
        }
        runtime.close_thread(&thread).await?;
    }
    fixture.abort();
    Ok(())
}
