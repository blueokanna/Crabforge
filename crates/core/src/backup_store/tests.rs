use super::*;
use crabforge_test_support::server::{Incoming, IntoResponse, Json, Router, any, get, serve};
use nextjson::{Value, json};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tokio::net::TcpListener;

#[test]
fn azure_binds_sas_urls_to_the_container_and_keeps_the_same_baseline_on_rotation() -> Result<()> {
    let address = "azure://teamstore/vault/双%20重/a+b";
    let sas = "sv=2023-11-03&sr=c&sp=rcw&sig=secret%2Bvalue%3D";
    let signed = format!("https://teamstore.blob.core.windows.net/vault?{sas}");
    let store = Store::new(address, "", &signed)?;
    assert_eq!(
        store.url.as_str(),
        "https://teamstore.blob.core.windows.net/vault/%E5%8F%8C%20%E9%87%8D/a%2Bb/crabforge.crabforge-backup"
    );
    let account_key = STANDARD.encode([42; 64]);
    assert_eq!(
        store.identity(""),
        Store::new(address, "", &account_key)?.identity("")
    );
    assert_ne!(
        store.identity(""),
        Store::new("azure://teamstore/other", "", sas)?.identity("")
    );
    for invalid in [
        "azure://teamstore/other",
        "azure://elsewhere/vault",
        "azure://teamstore/vault?endpoint=https://teamstore.blob.core.chinacloudapi.cn",
        "azure://teamstore/vault?endpoint=http://teamstore.blob.core.windows.net",
        "azure://teamstore/vault?sig=secret",
        "azure://teamstore/vault/%2Ftest",
        "azure://teamstore/non--standard",
        "azure://teamstore",
    ] {
        assert!(Store::new(invalid, "", &signed).is_err());
    }
    for invalid in [
        format!("{sas}&sig=more"),
        format!("{sas}&comp=blocklist"),
        format!("{sas}&snapshot=x"),
        sas.replace("sr=c", "sr=b"),
        sas.replace("sr=c&", ""),
        sas.replace("%2B", "%2Z"),
        format!("{sas}%"),
        format!("{sas}&ss=b&srt=o"),
        format!("??{sas}"),
        "secret".into(),
        STANDARD.encode([42; 32]),
    ] {
        let Err(error) = Store::new(address, "", &invalid) else {
            panic!("unexpected Azure credential")
        };
        assert!(!format!("{error:#}").contains("secret"));
    }
    Ok(())
}

#[tokio::test]
async fn azure_preserves_sas_escapes_and_rejects_stale_replacements() -> Result<()> {
    const SAS: &str = "sv=2023-11-03&sr=c&sp=rcw&sig=secret%2B%2F%3D";
    let state = Arc::new(Mutex::new(Vec::<u8>::new()));
    let app = Router::new().route(
        "/teamstore/vault/root%2Bfolder/crabforge.crabforge-backup",
        any(
            move |Incoming {
                      uri, headers, body, ..
                  }| {
                let state = state.clone();
                async move {
                    assert!(
                        headers.contains_key("x-ms-date") && headers.contains_key("x-ms-version")
                    );
                    if let Some(query) = uri.query() {
                        assert_eq!(query, SAS);
                        assert!(!headers.contains_key("authorization"));
                    } else {
                        let auth = headers.get("authorization").unwrap().to_str().unwrap();
                        assert!(auth.starts_with("SharedKey teamstore:"));
                        assert!(!auth.contains(&STANDARD.encode([42; 64])));
                    }
                    let mut current = state.lock().unwrap();
                    let etag = format!("\"v{}\"", current.len());
                    if body.is_empty() {
                        assert!(!headers.contains_key("x-ms-blob-type"));
                        return if current.is_empty() {
                            StatusCode::NOT_FOUND.into_response()
                        } else {
                            ([("etag", etag)], current.clone()).into_response()
                        };
                    }
                    assert_eq!(
                        headers.get("x-ms-blob-type").unwrap().to_str().unwrap(),
                        "BlockBlob"
                    );
                    if current.is_empty() {
                        assert_eq!(headers.get("if-none-match").unwrap().to_str().unwrap(), "*");
                    } else if headers
                        .get("if-match")
                        .is_none_or(|v| v.as_bytes() != etag.as_bytes())
                    {
                        return StatusCode::PRECONDITION_FAILED.into_response();
                    }
                    *current = body.to_vec();
                    StatusCode::CREATED.into_response()
                }
            },
        ),
    );
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/teamstore", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, app));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let url = format!("azure://teamstore/vault/root+folder?endpoint={endpoint}");
        let key = Store::new(&url, "", &STANDARD.encode([42; 64]))?;
        let sas = Store::new(&url, "", &format!("{endpoint}/vault?{SAS}"))?;
        assert!(key.read()?.is_none());
        sas.write(None, b"first")?;
        let first = sas.read()?.unwrap();
        key.write(Some(&first), b"second")?;
        assert!(sas.write(Some(&first), b"stale").is_err());
        assert!(key.write(None, b"create").is_err());
        assert_eq!(sas.read()?.unwrap().content, b"second");
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}

#[test]
fn s3_signs_the_wire_path_and_keeps_credentials_out_of_the_destination() -> Result<()> {
    let store = Store::new(
        "s3://examplebucket/a+b/双%20重//p%25?region=cn-north-1",
        "key",
        "secret",
    )?;
    assert_eq!(
        store.url.as_str(),
        "https://examplebucket.s3.cn-north-1.amazonaws.com.cn/a%2Bb/%E5%8F%8C%20%E9%87%8D//p%25/crabforge.crabforge-backup"
    );
    let store = Store::new(
        "s3://shared?endpoint=https://team.r2.cloudflarestorage.com",
        "key",
        "secret",
    )?;
    let Backend::S3(bucket) = store.backend else {
        panic!()
    };
    assert_eq!(bucket.region, "auto");
    for address in [
        "s3://test?endpoint=http://files.example",
        "s3://test?endpoint=https://user:secret@example.org",
        "s3://test?region=a&region=b",
        "s3://test?path-style=bad",
        "s3://test?token=value",
        "github://owner/repo?endpoint=https://example.org",
        "github://owner",
        "https://test:secret@example.org",
    ] {
        let user = if address.starts_with("s3:") {
            "key"
        } else {
            ""
        };
        assert!(Store::new(address, user, "secret").is_err());
    }
    let url = Url::parse("https://examplebucket.s3.amazonaws.com/test%20file%2B.txt")?;
    let key = crate::aws::Credentials {
        access: "AKIAIOSFODNN7EXAMPLE".into(),
        secret: String::from("wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY").into(),
        token: None,
    };
    let headers = key.sign(
        ("us-east-1", "s3"),
        "GET",
        &url,
        (url.path(), ""),
        &hex::encode(Sha256::digest([])),
        std::time::UNIX_EPOCH + Duration::from_secs(1369353600),
    )?;
    assert!(
        headers.get("authorization").unwrap().to_str()?.ends_with(
            "Signature=95feaa7f78321a410686a8c019ef045829ab554ce658fbb2f6dc98c776fdd219"
        )
    );
    Ok(())
}

#[tokio::test]
async fn s3_checks_the_object_before_and_after_conditional_writes() -> Result<()> {
    let content = Arc::new(Mutex::new(Vec::<u8>::new()));
    let app = Router::new().route(
        "/base/backups/p%2Bq/crabforge.crabforge-backup",
        any(move |Incoming { headers, body, .. }| {
            let content = content.clone();
            async move {
                let auth = headers.get("authorization").unwrap().to_str().unwrap();
                assert!(
                    auth.contains("Credential=client/")
                        && auth.contains("/us-east-1/s3/aws4_request")
                );
                assert_eq!(
                    headers
                        .get("x-amz-content-sha256")
                        .unwrap()
                        .to_str()
                        .unwrap(),
                    hex::encode(Sha256::digest(&body))
                );
                let mut data = content.lock().unwrap();
                if body.is_empty() {
                    if data.is_empty() {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    return ([("etag", format!("\"{}\"", data.len()))], data.clone())
                        .into_response();
                }
                if data.is_empty() {
                    assert_eq!(headers.get("if-none-match").unwrap().to_str().unwrap(), "*");
                } else if headers.get("if-match").unwrap().to_str().unwrap()
                    != format!("\"{}\"", data.len())
                {
                    return StatusCode::PRECONDITION_FAILED.into_response();
                }
                if body != "ignored" {
                    *data = body.to_vec();
                }
                StatusCode::OK.into_response()
            }
        }),
    );
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!(
        "s3://backups/p+q?endpoint=http://{}/base&path-style=yes",
        socket.local_addr()?
    );
    let server = tokio::spawn(serve(socket, app));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let store = Store::new(&url, "client", "secret")?;
        assert!(store.read()?.is_none());
        store.write(None, b"first")?;
        let first = store.read()?.unwrap();
        store.write(Some(&first), b"second")?;
        assert!(store.write(Some(&first), b"stale").is_err());
        let second = store.read()?.unwrap();
        assert!(store.write(Some(&second), b"ignored").is_err());
        assert_eq!(store.read()?.unwrap().content, b"second");
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn github_uses_the_blob_revision_and_rechecks_repository_visibility() -> Result<()> {
    let private = Arc::new(AtomicBool::new(true));
    let visibility = private.clone();
    let data = Arc::new(Mutex::new(Vec::<u8>::new()));
    let file = data.clone();
    let app=Router::new().route("/repos/team/vault",get(move |req| {
        let private=visibility.load(Ordering::SeqCst);
        async move {
            assert_eq!(req.headers.get("authorization").unwrap().to_str().unwrap(),"Bearer secret");
            Json(json!({"id":123,"default_branch":"main","private":private,"visibility":if private {"private"} else {"public"}}))
        }
    })).route("/repos/team/vault/branches/archive", get(|_|async{StatusCode::OK}))
    .route("/repos/team/vault/contents/folder/file.crabforge-backup",any(move |Incoming{uri,headers,body,..}| {
        let file=file.clone();
        async move {
            assert_eq!(headers.get("authorization").unwrap().to_str().unwrap(),"Bearer secret");
            let mut bytes=file.lock().unwrap();
            if body.is_empty() {
                assert_eq!(headers.get("accept").unwrap().to_str().unwrap(),"application/vnd.github.raw+json");
                assert_eq!(uri.query(),Some("ref=archive"));
                return if bytes.is_empty(){StatusCode::NOT_FOUND.into_response()} else { ([("etag","W/\"http-only\"")],bytes.clone()).into_response() };
            }
            assert!(uri.query().is_none());
            let value:Value=nextjson::from_slice(&body).unwrap();
            assert_eq!(value["branch"].as_str(),Some("archive"));
            if bytes.is_empty(){assert!(value.get("sha").is_none())}
            else if value["sha"].as_str()!=Some(&github::blob_id(&bytes)){return StatusCode::CONFLICT.into_response()}
            *bytes=STANDARD.decode(value["content"].as_str().unwrap()).unwrap();
            StatusCode::CREATED.into_response()
        }
    }));
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let api = Url::parse(&format!("http://{}/", socket.local_addr()?))?;
    let server = tokio::spawn(serve(socket, app));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let open = |branch: &str| {
            github::Repository::open(
                Url::parse(&format!(
                    "github://team/vault/folder/file.crabforge-backup?branch={branch}"
                ))?,
                "secret",
                api.clone(),
            )
        };
        assert!(open("missing").is_err());
        let store = open("archive")?;
        assert!(store.read()?.is_none());
        store.write(None, b"hello\n")?;
        let initial = store.read()?.unwrap();
        assert_eq!(
            initial.version.as_deref(),
            Some("ce013625030ba8dba906f756967f9e9ca394464a")
        );
        let body = vec![0x98; 128 * 1024 + 2];
        store.write(Some(&initial), &body)?;
        assert!(store.write(Some(&initial), b"stale").is_err());
        let current = store.read()?.unwrap();
        private.store(false, Ordering::SeqCst);
        assert!(store.write(Some(&current), b"forbidden").is_err());
        assert!(open("archive").is_err());
        assert_eq!(*data.lock().unwrap(), body);
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}
