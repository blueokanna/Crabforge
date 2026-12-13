use super::*;
use crabforge_test_support::server::{Incoming, IntoResponse, Router, any, serve};
use http::{StatusCode, header};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use tokio::net::TcpListener;

const PASSWORD: &str = "storage-password-fixture";
const PASSPHRASE: &str = "encrypted-backup-fixture";

fn options<'a>(url: &'a str, revision: Option<&'a str>) -> Options<'a> {
    Options {
        url,
        user: "sync-user",
        password: PASSWORD,
        passphrase: PASSPHRASE,
        revision,
    }
}

#[tokio::test]
async fn unreadable_schedule_allows_one_off_sync_and_only_revision_checked_recovery() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let requests = Arc::new(AtomicUsize::new(0));
    let router = Router::new().fallback(any({
        let requests = requests.clone();
        move |req: Incoming| {
            requests.fetch_add(1, Ordering::SeqCst);
            async move {
                assert!(req.body.is_empty());
                StatusCode::NOT_FOUND.into_response()
            }
        }
    }));
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/backup/", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, router));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let root = dir.path();
        let memory = Section::Memory;
        let file = root.join(memory.file());
        fs::write(&file, PASSWORD)?;
        let broken = memory.manage(root, "status", None)?;
        assert_eq!(broken["unavailable"], json!(true));
        assert!(!broken.to_string().contains(PASSWORD));
        let revision = broken["revision"].as_str().unwrap();
        let preview = memory.synchronize(root, options(&url, None), None)?;
        let apply = || options(&url, preview["revision"].as_str());
        assert_eq!(
            memory.synchronize(root, apply(), None)?["applied"],
            json!(true)
        );
        assert!(memory.synchronize(root, apply(), Some(3)).is_err());
        assert!(memory.manage(root, "now", Some(revision)).is_err());
        assert_eq!(fs::read_to_string(&file)?, PASSWORD);
        assert_eq!(requests.load(Ordering::SeqCst), 2);
        memory.manage(root, "off", Some(revision))?;
        assert!(!file.exists());
        assert!(memory.synchronize(root, apply(), Some(3)).is_err());
        let preview = memory.synchronize(root, options(&url, None), None)?;
        let saved =
            memory.synchronize(root, options(&url, preview["revision"].as_str()), Some(3))?;
        assert!(memory.manage(root, "off", Some(revision)).is_err());
        assert_eq!(memory.manage(root, "status", None)?, saved["schedule"]);
        fs::write(&file, b"damaged")?;
        assert!(memory.manage(root, "off", Some(revision)).is_err());
        memory.manage(root, "off", None)?;
        assert!(!file.exists());
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn a_timestamp_edit_during_upload_prevents_the_entire_local_delete_batch() -> Result<()> {
    use std::time::SystemTime;
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    let remote = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new().fallback(any({
        let remote = remote.clone();
        move |Incoming { body, .. }| {
            let root = root.clone();
            let remote = remote.clone();
            async move {
                let mut bytes = remote.lock().unwrap();
                if body.is_empty() {
                    if bytes.is_empty() {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    return ([("etag", r#""current""#)], bytes.clone()).into_response();
                }
                // A concurrent local editor changes the implicit timestamp but
                // leaves the content digest intact while the PUT is in flight.
                let _guard = memory::lock_store(&root).unwrap();
                File::options()
                    .write(true)
                    .open(root.join("memory/b.md"))
                    .unwrap()
                    .set_modified(SystemTime::now())
                    .unwrap();
                *bytes = body.to_vec();
                StatusCode::OK.into_response()
            }
        }
    }));
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/backup/", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, app));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let root = dir.path();
        let memory = Section::Memory;
        let preview = memory.synchronize(root, options(&url, None), None)?;
        let result =
            memory.synchronize(root, options(&url, preview["revision"].as_str()), Some(3))?;
        let due = result["schedule"]["next"].as_i64().unwrap();
        let deleted = (OffsetDateTime::now_utc() - time::Duration::days(1)).format(&Rfc3339)?;
        let bundle = std::collections::BTreeMap::from([
            ("version".into(), json!(2)),
            (
                "memory".into(),
                json!({"removed":{"a":deleted,"b":deleted}}),
            ),
        ]);
        *remote.lock().unwrap() =
            config::encode_backup(&bundle, PASSPHRASE, "crabforge-backup".into())?;
        for id in ["a", "b"] {
            let path = root.join(format!("memory/{id}.md"));
            fs::write(&path, "before edit")?;
            File::options()
                .write(true)
                .open(path)?
                .set_modified(SystemTime::now() - Duration::from_secs(2 * 86400))?;
        }
        fs::write(root.join("memory/new.md"), "upload")?;
        let view = memory
            .run(root, due, false, None, &CancellationToken::new())?
            .unwrap();
        assert_eq!(view["failed"], json!(true));
        assert_eq!(view["succeeded"], result["schedule"]["succeeded"]);
        for id in ["a", "b"] {
            assert_eq!(
                fs::read_to_string(root.join(format!("memory/{id}.md")))?,
                "before edit"
            );
        }
        let next = memory.synchronize(root, options(&url, None), None)?;
        assert_eq!(next["removed"], json!(1));
        assert_eq!(next["uploaded"], json!(1));
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn scheduled_merge_preserves_sections_retries_only_conflicts_and_honors_manual_mode()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let requests = Arc::new(AtomicUsize::new(0));
    let writes = Arc::new(AtomicUsize::new(0));
    let file = Arc::new(Mutex::new(Vec::<u8>::new()));
    let router = Router::new().fallback(any({
        let requests = requests.clone();
        let writes = writes.clone();
        let file = file.clone();
        move |Incoming { body, headers, .. }| {
            requests.fetch_add(1, Ordering::SeqCst);
            let writes = writes.clone();
            let file = file.clone();
            async move {
                assert!(
                    headers[header::AUTHORIZATION]
                        .to_str()
                        .unwrap()
                        .starts_with("Basic ")
                );
                let mut bytes = file.lock().unwrap();
                if body.is_empty() {
                    if bytes.is_empty() {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    return ([("etag", r#""remote""#)], bytes.clone()).into_response();
                }
                if bytes.is_empty() {
                    assert_eq!(headers[header::IF_NONE_MATCH], "*");
                } else {
                    assert_eq!(headers[header::IF_MATCH], r#""remote""#);
                }
                if writes.fetch_add(1, Ordering::SeqCst) == 1 {
                    return StatusCode::PRECONDITION_FAILED.into_response();
                }
                *bytes = body.to_vec();
                StatusCode::CREATED.into_response()
            }
        }
    }));
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/backup/", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, router));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let root = dir.path();
        let memory = Section::Memory;
        let cancel = CancellationToken::new();
        fs::create_dir(root.join("memory"))?;
        fs::write(root.join("memory/a.md"), "first note\n")?;
        assert!(
            memory
                .synchronize(root, options(&url, None), Some(3))
                .is_err()
        );
        let preview = memory.synchronize(root, options(&url, None), None)?;
        let revision = preview["revision"].as_str();
        assert!(
            memory
                .synchronize(root, options(&url, revision), Some(4))
                .is_err()
        );
        assert!(
            memory
                .synchronize(root, options(&url, Some("stale")), Some(3))
                .is_err()
        );
        assert!(!root.join(memory.file()).exists());
        let result = memory.synchronize(root, options(&url, revision), Some(3))?;
        let status = memory.manage(root, "status", None)?;
        assert_eq!(status, result["schedule"]);
        let sealed = memory.bytes(root)?.unwrap();
        for private in ["sync-user", PASSWORD, PASSPHRASE] {
            assert!(!status.to_string().contains(private));
            assert!(memchr::memmem::find(&sealed, private.as_bytes()).is_none());
        }
        let before = requests.load(Ordering::SeqCst);
        let due = status["next"].as_i64().unwrap();
        assert!(memory.run(root, due - 1, false, None, &cancel)?.is_none());
        assert_eq!(before, requests.load(Ordering::SeqCst));
        fs::write(root.join("memory/b.md"), "second note\n")?;
        let status = memory.run(root, due, false, None, &cancel)?.unwrap();
        assert_eq!(status["failed"], json!(false));
        assert_eq!(status["revision"], result["schedule"]["revision"]);
        assert_eq!(writes.load(Ordering::SeqCst), 3);
        let (_, bundle) = config::decode_backup(&file.lock().unwrap(), PASSPHRASE)?;
        assert_eq!(bundle["memory"]["memories"].as_array().unwrap().len(), 2);
        let replacement = memory.synchronize(root, options(&url, None), None)?;
        let paused = memory.manage(root, "manual", status["revision"].as_str())?;
        assert!(paused["next"].is_null());
        assert!(
            memory
                .synchronize(
                    root,
                    options(&url, replacement["revision"].as_str()),
                    Some(3)
                )
                .is_err()
        );
        assert_eq!(memory.manage(root, "status", None)?, paused);
        assert!(
            memory
                .manage(root, "off", status["revision"].as_str())
                .is_err()
        );
        assert!(
            memory
                .run(root, due + 9999, false, None, &cancel)?
                .is_none()
        );
        let groups = Section::Groups;
        let preview = groups.synchronize(root, options(&url, None), None)?;
        groups.synchronize(root, options(&url, preview["revision"].as_str()), Some(15))?;
        let status = groups.manage(root, "now", None)?;
        assert_eq!(status["report"]["applied"], json!(true));
        assert_eq!(writes.load(Ordering::SeqCst), 3);
        assert_eq!(groups.manage(root, "status", None)?["minutes"], json!(15));
        assert_eq!(memory.manage(root, "status", None)?["minutes"], json!(0));
        for minutes in [3, 15, 30, 60] {
            let view = memory.manage(root, &minutes.to_string(), None)?;
            assert_eq!(
                view["next"].as_i64().unwrap() - view["attempted"].as_i64().unwrap(),
                minutes * 60
            );
        }
        memory.manage(root, "off", None)?;
        assert!(!root.join(memory.file()).exists());
        assert!(root.join(groups.file()).is_file());
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn sync_backoff_survives_restarts_and_pause_revokes_an_inflight_read() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    let requests = Arc::new(AtomicUsize::new(0));
    let router = Router::new().fallback(any({
        let requests = requests.clone();
        move |req: Incoming| {
            let step = requests.fetch_add(1, Ordering::SeqCst);
            let root = root.clone();
            async move {
                assert!(req.body.is_empty());
                match step {
                    0 | 1 => StatusCode::NOT_FOUND.into_response(),
                    2 | 3 => (StatusCode::SERVICE_UNAVAILABLE, "temporary").into_response(),
                    4 => (
                        StatusCode::TOO_MANY_REQUESTS,
                        [("retry-after", "9999999")],
                        "limit",
                    )
                        .into_response(),
                    5 => {
                        assert!(run_lock(&root).is_err());
                        let _lock = memory::lock_store(&root).unwrap();
                        Section::Memory.manage(&root, "manual", None).unwrap();
                        StatusCode::NOT_FOUND.into_response()
                    }
                    _ => panic!("unexpected sync request"),
                }
            }
        }
    }));
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/backup/", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, router));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let root = dir.path();
        let section = Section::Memory;
        let cancel = CancellationToken::new();
        let preview = section.synchronize(root, options(&url, None), None)?;
        let result =
            section.synchronize(root, options(&url, preview["revision"].as_str()), Some(3))?;
        let mut at = result["schedule"]["next"].as_i64().unwrap();
        for delay in [360, 720, MAX_WAIT] {
            let view = section.run(root, at, false, None, &cancel)?.unwrap();
            assert_eq!(view["failed"], json!(true));
            let due = view["limited_until"].as_i64().unwrap();
            assert_eq!(due - view["attempted"].as_i64().unwrap(), delay);
            assert!(section.run(root, due - 1, false, None, &cancel)?.is_none());
            assert!(section.run(root, due - 1, true, None, &cancel).is_err());
            at = due;
        }
        fs::write(root.join("memory/not-for-upload.md"), "local edit")?;
        assert!(section.run(root, at, false, None, &cancel).is_err());
        assert_eq!(section.manage(root, "status", None)?["minutes"], json!(0));
        assert_eq!(requests.load(Ordering::SeqCst), 6);
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}
