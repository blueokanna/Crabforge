use super::*;
use crate::{
    gateway::keys,
    project_mcp::library::{self, Edit},
    service::Service,
};
use crabforge_test_support::{
    Client,
    server::{Incoming, IntoResponse, Json, Router, StatusCode, any, serve},
};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use tokio::{net::TcpListener, sync::Notify, time::timeout};
use url::{Url, form_urlencoded};

fn current(root: &Path) -> Result<String> {
    let view = library::edit(root, Edit::Read)?;
    assert!(!view.contains("fixture-token") && !view.contains("fixture-secret"));
    Ok(
        crate::json::unique_object(view.as_bytes()).unwrap()["servers"][0]["revision"]
            .as_str()
            .unwrap()
            .into(),
    )
}

fn add(root: &Path, url: &str) -> Result<String> {
    library::edit(
        root,
        Edit::Save {
            name: "files".into(),
            expected: None,
            source: json!({"transport":"http","url":url}).to_string(),
        },
    )?;
    current(root)
}

fn handle(root: &Path) -> Result<Grant> {
    Ok(library::gateway_servers(root, None)?
        .remove("files")
        .unwrap()
        .grant
        .unwrap())
}

#[tokio::test]
async fn browser_code_is_bound_to_the_issuer_resource_and_local_owner() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let origin = format!("http://{}", listener.local_addr()?);
    let url = format!("{origin}/files");
    let verifier = Arc::new(Mutex::new(String::new()));
    let calls = Arc::new(AtomicUsize::new(0));
    let arrived = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let router=Router::new().fallback(any({
        let (origin,verifier,calls,arrived,release)=(origin.clone(),verifier.clone(),calls.clone(),arrived.clone(),release.clone());
        move |Incoming{uri,headers,body,..}|{
            let (origin,verifier,calls,arrived,release)=(origin.clone(),verifier.clone(),calls.clone(),arrived.clone(),release.clone());
            async move {
                match uri.path() {
                    "/files" if !headers.contains_key("authorization")=>(StatusCode::UNAUTHORIZED,[("www-authenticate",format!("Bearer realm=\"tools, files\", resource_metadata=\"{origin}/metadata\", scope=\"files.read\""))]).into_response(),
                    "/metadata"=>Json(json!({"resource":format!("{origin}/files"),"authorization_servers":[format!("{origin}/tenant")]})).into_response(),
                    "/.well-known/oauth-authorization-server/tenant"=>Json(json!({"issuer":format!("{origin}/tenant"),"authorization_endpoint":format!("{origin}/authorize"),"registration_endpoint":format!("{origin}/register"),"token_endpoint":format!("{origin}/token"),"code_challenge_methods_supported":["S256"],"token_endpoint_auth_methods_supported":["client_secret_post"],"scopes_supported":["offline_access"],"authorization_response_iss_parameter_supported":true})).into_response(),
                    "/register"=>{
                        let obj=crate::json::unique_object(&body).unwrap();
                        assert!(obj["redirect_uris"][0].as_str().unwrap().starts_with("http://127.0.0.1:"));
                        assert_eq!(obj["token_endpoint_auth_method"],json!("client_secret_post"));
                        Json(json!({"client_id":"public-app","client_secret":"fixture-secret"})).into_response()
                    }
                    "/token"=>{
                        let form=form_urlencoded::parse(&body).collect::<BTreeMap<_,_>>();
                        assert_eq!(form["client_id"],"public-app");
                        assert_eq!(form["client_secret"],"fixture-secret");
                        assert_eq!(form["resource"],format!("{origin}/files"));
                        if form["grant_type"]=="authorization_code" {
                            assert_eq!(form["code"],"right-code");
                            assert_eq!(URL_SAFE_NO_PAD.encode(Sha256::digest(form["code_verifier"].as_bytes())),*verifier.lock().unwrap());
                            Json(json!({"access_token":"fixture-token-1","refresh_token":"refresh-1","token_type":"Bearer","expires_in":3600})).into_response()
                        } else {
                            assert_eq!(form["refresh_token"],"refresh-1");
                            Json(json!({"access_token":"fixture-token-2","refresh_token":"refresh-2","token_type":"Bearer","expires_in":3600})).into_response()
                        }
                    }
                    "/files"=>{
                        let rpc=crate::json::unique_object(&body).unwrap();
                        let attempt=calls.load(Ordering::SeqCst);
                        assert_eq!(headers.get("authorization").unwrap().to_str().unwrap(),if attempt==0 {"Bearer fixture-token-1"} else {"Bearer fixture-token-2"});
                        let result=match rpc["method"].as_str().unwrap() {
                            "initialize"=>json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}}}),
                            "notifications/initialized"=>return StatusCode::ACCEPTED.into_response(),
                            "tools/list"=>json!({"tools":[{"name":"open"}]}),
                            "tools/call"=>{
                                if calls.fetch_add(1,Ordering::SeqCst)==0 {return StatusCode::UNAUTHORIZED.into_response();}
                                arrived.notify_one();
                                release.notified().await;
                                json!({"content":[{"type":"text","text":"private result"}]})
                            }
                            _=>panic!(),
                        };
                        Json(json!({"jsonrpc":"2.0","id":rpc["id"],"result":result})).into_response()
                    }
                    _=>panic!("unexpected path {uri}"),
                }
            }
        }
    }));
    let server = tokio::spawn(serve(listener, router));
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"listen":"127.0.0.1:0","mcp_router":true}"#,
    )?;
    let initial = add(root, &url)?;
    let login = browser::login(&url, None, |browser| {
        let page = Url::parse(&browser)?;
        let query = page.query_pairs().into_owned().collect::<BTreeMap<_, _>>();
        assert_eq!(query["code_challenge_method"], "S256");
        assert_eq!(query["scope"], "files.read offline_access");
        assert_eq!(query["resource"], url);
        *verifier.lock().unwrap() = query["code_challenge"].clone();
        tokio::spawn(async move {
            let endpoint = &query["redirect_uri"];
            let state = &query["state"];
            let client = Client::default();
            for suffix in [
                format!("state=wrong&iss={origin}/tenant"),
                format!("state={state}&iss={origin}/other"),
                format!("state={state}"),
                format!("state={state}&%73tate={state}&iss={origin}/tenant"),
            ] {
                let response = client
                    .get(format!("{endpoint}?code=wrong&{suffix}"))
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.status().as_u16(), 400);
            }
            let response = client
                .get(format!(
                    "{endpoint}?code=right-code&state={state}&iss={origin}/tenant"
                ))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), 200);
            assert_eq!(
                response
                    .headers()
                    .get("cache-control")
                    .unwrap()
                    .to_str()
                    .unwrap(),
                "no-store"
            );
        });
        Ok(())
    });
    let record = timeout(Duration::from_secs(10), Box::pin(login)).await??;
    commit(root, "files", &initial, record, None)?;
    let signed = current(root)?;
    assert_ne!(initial, signed);
    assert!(sign_out(root, "files", &initial).is_err());
    let grant = handle(root)?;
    let sealed = fs::read(record_path(root, &grant.id)?)?;
    assert!(!String::from_utf8_lossy(&sealed).contains("fixture-token"));
    let mut copied = grant.clone();
    copied.name = "other".into();
    assert!(copied.load().is_err());
    let owner = config::token(root)?;
    let named = keys::manage(root, "add", "", "reader", vec![], vec![])?;
    let service = Service::start(root).await?;
    let endpoint = format!("http://{}/mcp/files", service.addr);
    let client = Client::default();
    let request = |key: &str, method: &str| {
        client.post(&endpoint).bearer_auth(key).body(
            json!({"jsonrpc":"2.0","id":1,"method":method,"params":{"name":"open"}}).to_string(),
        )
    };
    assert_eq!(
        request(named["key"].as_str().unwrap(), "tools/list")
            .send()
            .await?
            .status()
            .as_u16(),
        404
    );
    assert_eq!(
        request(&owner, "tools/list")
            .header("sec-fetch-site", "same-origin")
            .send()
            .await?
            .status()
            .as_u16(),
        404
    );
    assert!(
        request(&owner, "tools/list")
            .send()
            .await?
            .text()
            .await?
            .contains("open")
    );
    let failure = request(&owner, "tools/call").send().await?.text().await?;
    assert!(failure.contains("-32603") && !failure.contains("fixture-token"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let during = tokio::spawn(request(&owner, "tools/call").send());
    timeout(Duration::from_secs(5), arrived.notified()).await?;
    assert_eq!(grant.load()?.refresh, "refresh-2");
    sign_out(root, "files", &signed)?;
    release.notify_one();
    let reply = during.await??.text().await?;
    assert!(!reply.contains("private result"));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(grant.bearer().await.is_err());
    assert!(!record_path(root, &grant.id)?.exists());
    service.stop().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn refresh_is_serialized_backed_off_and_cannot_restore_a_removed_login() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let origin = format!("http://{}", listener.local_addr()?);
    let arrived = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let calls = Arc::new(AtomicUsize::new(0));
    let router = Router::new().fallback(any({
        let (calls, arrived, release) = (calls.clone(), arrived.clone(), release.clone());
        move |_| {
            let (calls, arrived, release) = (calls.clone(), arrived.clone(), release.clone());
            async move {
                match calls.fetch_add(1, Ordering::SeqCst) {
                    0 => {
                        return (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "999999")])
                            .into_response();
                    }
                    1 => (),
                    2 | 3 => {
                        arrived.notify_one();
                        release.notified().await;
                        return Json(json!({"access_token":"after-switch","refresh_token":"rotated-secret","token_type":"Bearer","expires_in":3600})).into_response();
                    }
                    _ => panic!("duplicate renewal"),
                }
                Json(json!({"access_token":"rotated","token_type":"Bearer","expires_in":3600}))
                    .into_response()
            }
        }
    }));
    let server = tokio::spawn(serve(listener, router));
    let revision = add(root, &origin)?;
    commit(
        root,
        "files",
        &revision,
        Record {
            token_url: origin.clone(),
            resource: origin,
            client_id: "fixture".into(),
            secret: String::new(),
            method: "none".into(),
            access: "active".into(),
            refresh: "refresh".into(),
            expires: now() + 90,
            renew: 0,
            retry: 0,
            failures: 0,
            renewed_at: 0,
        },
        None,
    )?;
    let grant = handle(root)?;
    let (a, b) = tokio::join!(grant.bearer(), grant.bearer());
    let queued = a?;
    assert_eq!(queued.to_str()?, "Bearer active");
    grant.validate_submission(&queued)?;
    assert_eq!(b?.to_str()?, "Bearer active");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let mut stored = grant.load()?;
    assert!((86395..=86400).contains(&(stored.retry - now())));
    stored.retry = 0;
    grant.save(&stored)?;
    let (a, b) = tokio::join!(grant.bearer(), grant.bearer());
    assert_eq!(a?.to_str()?, "Bearer rotated");
    assert_eq!(b?.to_str()?, "Bearer rotated");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(grant.validate_submission(&queued).is_err());
    grant
        .refused(&HeaderValue::from_static("Bearer active"))
        .await?;
    assert_eq!(grant.load()?.refresh, "refresh");
    assert_eq!(grant.load()?.access, "rotated");
    let mut aged = grant.load()?;
    aged.renewed_at = now() - 60;
    grant.save(&aged)?;
    grant
        .refused(&HeaderValue::from_static("Bearer rotated"))
        .await?;
    let other = grant.clone();
    let pending = tokio::spawn(async move { other.bearer().await });
    timeout(Duration::from_secs(5), arrived.notified()).await?;
    let mut second = grant.load()?;
    second.access = "second-account".into();
    second.renew = now() + 3000;
    commit(
        root,
        "files",
        &current(root)?,
        second,
        Some("Second".into()),
    )?;
    let selected = handle(root)?;
    release.notify_one();
    assert!(pending.await?.is_err());
    assert_eq!(grant.load()?.refresh, "rotated-secret");
    assert_eq!(selected.bearer().await?.to_str()?, "Bearer second-account");
    select_account(root, "files", &current(root)?, &grant.id)?;
    let retained = handle(root)?;
    let bearer = retained.bearer().await?;
    assert_eq!(bearer.to_str()?, "Bearer after-switch");
    assert!(grant.validate_submission(&bearer).is_err());
    retained.validate_submission(&bearer)?;
    let mut expired = retained.load()?;
    expired.renew = 0;
    retained.save(&expired)?;
    let pending = tokio::spawn(async move { retained.bearer().await });
    timeout(Duration::from_secs(5), arrived.notified()).await?;
    sign_out(root, "files", &current(root)?)?;
    release.notify_one();
    assert!(pending.await?.is_err());
    assert!(!record_path(root, &grant.id)?.exists());
    server.abort();
    Ok(())
}

#[test]
fn rejects_private_authorities_and_conflicting_credentials() -> Result<()> {
    for url in [
        "http://example.org/mcp",
        "https://127.0.0.1/mcp",
        "https://[::1]/mcp",
        "https://localhost/mcp",
        "https://user:secret@example.org/mcp",
        "https://example.org/mcp#fragment",
    ] {
        assert!(protocol::endpoint(url).is_err());
    }
    let input: Value = json!({"transport":"http","url":"https://example.org/mcp","headers":{"AUTHORIZATION":"Bearer token"}});
    let config: Config = nextjson::from_value(input).map_err(anyhow::Error::msg)?;
    assert!(!compatible(&config));
    Ok(())
}

#[tokio::test]
async fn account_switch_rekeys_sessions_and_forgetting_an_entry_erases_all_tokens() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let url = "https://example.org/mcp";
    let first = add(root, url)?;
    let record = |token: &str| Record {
        token_url: "https://example.org/token".into(),
        resource: url.into(),
        client_id: "fixture".into(),
        method: "none".into(),
        secret: String::new(),
        access: token.into(),
        refresh: "fixture-secret".into(),
        expires: now() + 3600,
        renew: now() + 3480,
        retry: 0,
        failures: 0,
        renewed_at: now(),
    };
    commit(
        root,
        "files",
        &first,
        record("fixture-token-a"),
        Some("Work".into()),
    )?;
    let work = handle(root)?;
    let before = current(root)?;
    assert!(target(root, "files", &before, Some("WORK")).is_err());
    commit(
        root,
        "files",
        &before,
        record("fixture-token-b"),
        Some("Home".into()),
    )?;
    let home = handle(root)?;
    assert!(work.bearer().await.is_err());
    let status = accounts(root, "files")?;
    assert!(!status.contains("fixture-token") && !status.contains("fixture-secret"));
    let view = crate::json::unique_object(status.as_bytes()).unwrap();
    assert_eq!(view["accounts"][0]["label"], json!("Work"));
    assert_eq!(view["accounts"][1]["active"], json!(true));
    assert!(select_account(root, "files", &before, &work.id).is_err());
    select_account(root, "files", &current(root)?, &work.id)?;
    assert!(work.bearer().await.is_err() && home.bearer().await.is_err());
    let selected = handle(root)?;
    assert_eq!(selected.bearer().await?.to_str()?, "Bearer fixture-token-a");
    selected
        .refused(&HeaderValue::from_static("Bearer fixture-token-a"))
        .await?;
    assert!(selected.bearer().await.is_err());
    assert!(accounts(root, "files")?.contains("expired"));
    remove_account(root, "files", &current(root)?, &work.id)?;
    assert!(!record_path(root, &work.id)?.exists());
    assert_eq!(
        handle(root)?.bearer().await?.to_str()?,
        "Bearer fixture-token-b"
    );
    commit(
        root,
        "files",
        &current(root)?,
        record("fixture-token-c"),
        Some("Shared".into()),
    )?;
    let other = handle(root)?;
    library::edit(
        root,
        Edit::Save {
            name: "files".into(),
            expected: Some(current(root)?),
            source: json!({"transport":"http","url":"https://example.org/changed"}).to_string(),
        },
    )?;
    assert!(other.bearer().await.is_err());
    assert!(!record_path(root, &other.id)?.exists() && !record_path(root, &home.id)?.exists());
    assert!(commit(root, "files", &first, record("fixture-token-d"), None).is_err());
    Ok(())
}
