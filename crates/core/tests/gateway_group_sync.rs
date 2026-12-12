use anyhow::Result;
use crabforge_core::{
    config,
    gateway::{
        keys::{account_groups, manage},
        local_directory,
    },
};
use crabforge_test_support::server::{Incoming, Router, any, serve};
use http::{HeaderMap, StatusCode, header};
use nextjson::{Value, json};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

async fn prepare(root: &Path, value: &str) -> Result<String> {
    let cfg = json!({"providers":[{"id":"office","models":["chat"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &cfg.to_string(),
        "office",
        value,
    )?;
    let rows: Value = nextjson::from_str(&local_directory(root, false, None, None).await?).unwrap();
    Ok(rows[0]["pin"].as_str().unwrap().to_owned())
}

#[tokio::test]
async fn backup_maps_the_same_credential_across_owners_but_refuses_rotation() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let pin = prepare(a.path(), "same-credential").await?;
    let other = prepare(b.path(), "same-credential").await?;
    assert_ne!(pin, other);
    manage(a.path(), "group-add", "", "Review", vec![], vec![pin])?;
    let file = a.path().join("groups.crabforge-backup");
    let pass = "integration-test";
    account_groups::export(a.path(), &file, pass)?;
    let text = std::fs::read_to_string(&file)?;
    assert!(!text.contains("same-credential") && !text.contains("Review"));
    assert!(account_groups::import(b.path(), &file, "wrong", true).is_err());
    let preview = account_groups::import_reviewed(b.path(), &file, pass, None)?;
    assert_eq!(preview["added"], json!(["Review"]));
    assert_eq!(preview["localChanges"][0]["after"], json!([other]));
    assert_eq!(
        manage(b.path(), "groups", "", "", vec![], vec![])?,
        json!([])
    );
    manage(
        b.path(),
        "group-add",
        "",
        "Other",
        vec![],
        vec![other.clone()],
    )?;
    assert!(
        account_groups::import_reviewed(b.path(), &file, pass, preview["revision"].as_str())
            .is_err()
    );
    manage(b.path(), "group-remove", "", "Other", vec![], vec![])?;
    account_groups::import_reviewed(b.path(), &file, pass, preview["revision"].as_str())?;
    let groups = manage(b.path(), "groups", "", "", vec![], vec![])?;
    assert_eq!(groups[0]["accounts"], json!([other]));
    prepare(b.path(), "rotated").await?;
    assert!(account_groups::import(b.path(), &file, pass, true).is_err());
    assert_eq!(manage(b.path(), "groups", "", "", vec![], vec![])?, groups);
    Ok(())
}

#[tokio::test]
async fn webdav_merges_disjoint_changes_and_checks_previews_and_references() -> Result<()> {
    let remote = Arc::new(Mutex::new(Vec::<u8>::new()));
    let app = Router::new().route(
        "/dav/crabforge.crabforge-backup",
        any(move |Incoming { body, headers, .. }| {
            let remote = remote.clone();
            async move {
                let mut contents = remote.lock().unwrap();
                if body.is_empty() {
                    let mut out = HeaderMap::new();
                    out.insert(header::ETAG, r#""abc""#.parse().unwrap());
                    (
                        if contents.is_empty() {
                            StatusCode::NOT_FOUND
                        } else {
                            StatusCode::OK
                        },
                        out,
                        contents.clone(),
                    )
                } else {
                    if contents.is_empty() {
                        assert_eq!(headers[header::IF_NONE_MATCH], "*");
                    } else {
                        assert_eq!(headers[header::IF_MATCH], r#""abc""#);
                    }
                    *contents = body.to_vec();
                    (StatusCode::NO_CONTENT, HeaderMap::new(), vec![])
                }
            }
        }),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/dav", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, app));
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let one = prepare(a.path(), "same").await?;
    let two = prepare(b.path(), "same").await?;
    tokio::task::spawn_blocking(move || -> Result<()> {
        let sync = |path: &Path, apply: Option<&str>| {
            account_groups::synchronize(path, &url, "", "", "backup-pass", apply)
        };
        let apply = |path: &Path| -> Result<Value> {
            let preview = sync(path, None)?;
            sync(path, preview["revision"].as_str())
        };
        let a = a.path();
        let b = b.path();
        let stale = sync(a, None)?;
        manage(a, "group-add", "", "A", vec![], vec![one])?;
        assert!(sync(a, stale["revision"].as_str()).is_err());
        assert_eq!(apply(a)?["upload"], json!(["A"]));
        manage(b, "group-add", "", "B", vec![], vec![two])?;
        let both = apply(b)?;
        assert_eq!(both["upload"], json!(["B"]));
        assert_eq!(both["download"], json!(["A"]));
        assert_eq!(apply(a)?["download"], json!(["B"]));
        manage(b, "add", "", "client", vec![], vec!["@A".into()])?;
        manage(a, "group-remove", "", "A", vec![], vec![])?;
        apply(a)?;
        assert!(sync(b, None).is_err());
        assert_eq!(
            manage(b, "groups", "", "", vec![], vec![])?
                .as_array()
                .unwrap()
                .len(),
            2
        );
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}
