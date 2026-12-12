use anyhow::{Context, Result, ensure};
use crabforge_core::{config, gateway::local_directory};
use crabforge_test_support::server::{Incoming, IntoResponse, Router, StatusCode, any, serve};
use nextjson::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};

const PASSPHRASE: &str = "fixture-encryption-passphrase";
const SECRET: &str = "fixture-storage-secret";
const UPSTREAM: &str = "fixture-provider-token";

async fn prepare(root: &Path) -> Result<String> {
    let provider =
        json!({"id":"office","models":["chat"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}});
    config::save_with_provider_key(
        root,
        &config::snapshot(root)?,
        &json!({"providers":[provider]}).to_string(),
        "office",
        UPSTREAM,
    )?;
    let accounts: Value =
        nextjson::from_str(&local_directory(root, false, None, None).await?).unwrap();
    Ok(accounts[0]["pin"].as_str().unwrap().to_owned())
}

fn run(root: &Path, args: &[&str]) -> Result<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_crabforge-cli"))
        .arg("--data-dir")
        .arg(root)
        .args(args)
        .env("BACKUP_STORAGE_SECRET", SECRET)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if args.contains(&"sync") {
        writeln!(child.stdin.take().unwrap(), "{PASSPHRASE}")?;
    }
    let output = child.wait_with_output()?;
    let out = String::from_utf8(output.stdout)?;
    let err = String::from_utf8(output.stderr)?;
    for value in [PASSPHRASE, SECRET, UPSTREAM] {
        assert!(!out.contains(value) && !err.contains(value));
    }
    ensure!(output.status.success(), "{err}");
    nextjson::from_str(&out).map_err(anyhow::Error::msg)
}

#[test]
fn storage_specific_flags_are_checked_before_using_credentials_or_opening_a_connection()
-> Result<()> {
    let root = tempfile::tempdir()?;
    for prefix in [&["memory", "sync"][..], &["gateway-key", "groups", "sync"]] {
        for (options, reason) in [
            (
                &["azure://store/vault?sv=2023-11-03&sig=fixture-storage-secret"][..],
                "without a query",
            ),
            (
                &["azure://store/vault", "--sas-env", "BACKUP_STORAGE_SECRET"],
                "expected an Azure SAS",
            ),
            (
                &["azure://store/vault", "--region", "auto"],
                "require s3://",
            ),
            (
                &["s3://vault", "--account-key-env", "BACKUP_STORAGE_SECRET"],
                "require azure://",
            ),
            (
                &["https://example.org/", "--sas-env", "BACKUP_STORAGE_SECRET"],
                "require azure://",
            ),
            (
                &["github://owner/repo", "--region", "auto"][..],
                "require s3://",
            ),
            (&["github://owner/repo", "--user", "unused"], "omit --user"),
            (
                &[
                    "github://owner/repo",
                    "--secret-key-env",
                    "BACKUP_STORAGE_SECRET",
                ],
                "require s3://",
            ),
            (
                &[
                    "github://owner/repo",
                    "--token-env",
                    "BACKUP_STORAGE_SECRET",
                    "--branch",
                    "broken..ref",
                ],
                "invalid GitHub branch",
            ),
            (
                &[
                    "https://example.org/",
                    "--user",
                    "team",
                    "--token-env",
                    "BACKUP_STORAGE_SECRET",
                ],
                "requires github://",
            ),
            (&["s3://vault", "--branch", "main"], "requires github://"),
            (
                &[
                    "s3://vault",
                    "--access-key-id",
                    "client",
                    "--token-env",
                    "BACKUP_STORAGE_SECRET",
                ],
                "requires github://",
            ),
        ] {
            let error = run(root.path(), &[prefix, options].concat()).unwrap_err();
            assert!(
                format!("{error:#}").contains(reason),
                "{options:?}: {error:#}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn two_clients_share_one_encrypted_s3_object_across_memory_and_group_edits() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let pin = prepare(a.path()).await?;
    let imported = prepare(b.path()).await?;
    let object = Arc::new(Mutex::new((Vec::<u8>::new(), 0)));
    let remote = object.clone();
    let app = Router::new().route(
        "/api/vault/notes/crabforge.crabforge-backup",
        any(move |Incoming { headers, body, .. }| {
            let object = remote.clone();
            async move {
                let auth = headers["authorization"].to_str().unwrap();
                assert!(
                    auth.contains("Credential=client/") && auth.contains("/auto/s3/aws4_request")
                );
                assert!(!auth.contains(SECRET));
                let mut state = object.lock().unwrap();
                let etag = format!("\"v{}\"", state.1);
                if body.is_empty() {
                    return if state.0.is_empty() {
                        StatusCode::NOT_FOUND.into_response()
                    } else {
                        ([("etag", etag)], state.0.clone()).into_response()
                    };
                }
                if state.0.is_empty() {
                    assert_eq!(headers["if-none-match"], "*");
                } else if headers["if-match"] != etag {
                    return StatusCode::PRECONDITION_FAILED.into_response();
                }
                let text = std::str::from_utf8(&body).unwrap();
                assert!(text.contains("crabforge-backup"));
                for value in [
                    "Fixture private note",
                    "TeamFixture",
                    SECRET,
                    UPSTREAM,
                    PASSPHRASE,
                ] {
                    assert!(!text.contains(value));
                }
                state.0 = body.to_vec();
                state.1 += 1;
                StatusCode::CREATED.into_response()
            }
        }),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/api", socket.local_addr()?);
    let server = tokio::spawn(serve(socket, app));
    tokio::task::spawn_blocking(move || -> Result<()> {
        let a = a.path();
        let b = b.path();
        let memory = &["memory", "sync"][..];
        let groups = &["gateway-key", "groups", "sync"][..];
        let sync = |root: &Path, command: &[&str], preview: Option<&Value>| -> Result<Value> {
            let mut args = command.to_vec();
            args.extend([
                "s3://vault/notes",
                "--endpoint",
                &endpoint,
                "--access-key-id",
                "client",
                "--secret-key-env",
                "BACKUP_STORAGE_SECRET",
                "--path-style",
                "--region",
                "auto",
            ]);
            if let Some(preview) = preview {
                args.extend([
                    "--apply",
                    preview["revision"].as_str().context("missing revision")?,
                ]);
            }
            run(root, &args)
        };
        fs::create_dir_all(a.join("memory"))?;
        fs::write(a.join("memory/one.md"), "# Fixture private note\n")?;
        run(a, &["gateway-key", "groups", "add", "TeamFixture", &pin])?;
        let stale = sync(a, groups, None)?;
        let first = sync(a, memory, None)?;
        assert_eq!(first["uploaded"], json!(1));
        assert_eq!(object.lock().unwrap().1, 0);
        sync(a, memory, Some(&first))?;
        let error = sync(a, groups, Some(&stale)).unwrap_err();
        assert!(error.to_string().contains("preview"), "{error}");
        assert_eq!(object.lock().unwrap().1, 1);
        let team = sync(a, groups, None)?;
        assert_eq!(team["upload"], json!(["TeamFixture"]));
        sync(a, groups, Some(&team))?;
        let notes = sync(b, memory, None)?;
        assert_eq!(notes["downloaded"], json!(1));
        sync(b, memory, Some(&notes))?;
        assert!(fs::read_to_string(b.join("memory/one.md"))?.contains("Fixture private note"));
        fs::write(b.join("memory/two.md"), "# A second note\n")?;
        sync(b, memory, Some(&sync(b, memory, None)?))?;
        let restore = sync(b, groups, None)?;
        assert_eq!(restore["download"], json!(["TeamFixture"]));
        sync(b, groups, Some(&restore))?;
        assert_eq!(
            run(b, &["gateway-key", "groups", "list"])?[0]["accounts"],
            json!([imported])
        );
        assert_eq!(object.lock().unwrap().1, 3);
        Ok(())
    })
    .await??;
    server.abort();
    Ok(())
}
