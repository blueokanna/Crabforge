use anyhow::{Result, ensure};
use crabforge_test_support::server::{Incoming, Json, Router, post, serve};
use nextjson::{Value, json};
use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};
use tokio::{net::TcpListener, process::Command, time::timeout};

async fn memory(dir: &Path, args: &[&str]) -> Result<Value> {
    let output = timeout(
        Duration::from_secs(30),
        Command::new(env!("CARGO_BIN_EXE_crabforge-cli"))
            .arg("--data-dir")
            .arg(dir)
            .arg("memory")
            .args(args)
            .env("HOME", dir)
            .env("USERPROFILE", dir)
            .env("XDG_DATA_HOME", dir.join("data"))
            .env("CLAUDE_CONFIG_DIR", dir.join("claude"))
            .env("CODEX_HOME", dir.join("codex"))
            .env("GROK_HOME", dir.join("grok"))
            .env("PI_CODING_AGENT_DIR", dir.join("pi"))
            .env("PI_CONFIG_DIR", dir.join("omp"))
            .env_remove("PI_CODING_AGENT_SESSION_DIR")
            .env("NO_PROXY", "localhost,127.0.0.1")
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    ensure!(
        output.status.success(),
        "memory {args:?} exited with {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    nextjson::from_slice(&output.stdout).map_err(anyhow::Error::msg)
}

#[tokio::test]
async fn lookback_skips_expired_archives_and_preserves_completions_across_restarts() -> Result<()> {
    let home = tempfile::tempdir()?;
    let dir = home.path();
    let folder = dir.join("codex/archived_sessions");
    fs::create_dir_all(&folder)?;
    let now = SystemTime::now();
    let write = |name: &str, days: u64| -> Result<()> {
        let path = folder.join(format!("rollout-{name}.jsonl"));
        fs::write(
            &path,
            format!(
                "{}\n{}\n",
                json!({"type":"session_meta","payload":{"id":name,"cwd":"/work"}}),
                json!({"type":"event_msg","payload":{"type":"user_message","message":"Just one."}}),
            ),
        )?;
        fs::File::options()
            .write(true)
            .open(path)?
            .set_modified(now - Duration::from_secs(days * 86400))?;
        Ok(())
    };
    write("old", 45)?;
    let enable = |days| async move {
        memory(dir, &["distillation", "enable", "local/m", "--days", days]).await
    };
    let run = || memory(dir, &["distillation", "run"]);
    let status = || memory(dir, &["distillation", "status"]);
    enable("-1").await?;
    assert_eq!(run().await?["unreadable"], json!(0));
    let previous = status().await?;
    let previous = previous["done"].as_object().unwrap();
    assert_eq!(previous.len(), 1);

    // This corrupt archive is newer than the completion we must retain. An
    // old completion must not widen the file scan for the new schedule.
    fs::File::create(folder.join("rollout-broken.jsonl.zst"))?
        .set_modified(now - Duration::from_secs(15 * 86400))?;
    write("new", 1)?;
    enable("7").await?;
    let report = run().await?;
    assert_eq!(report["unreadable"], json!(0));
    assert_eq!(report["attempted"], json!(0));
    let current = status().await?;
    let done = current["done"].as_object().unwrap();
    assert_eq!(done.len(), 2);
    for (key, value) in previous.iter() {
        assert_eq!(done.get(key), Some(value));
    }
    enable("-1").await?;
    assert_eq!(run().await?["unreadable"], json!(1));
    assert_eq!(status().await?["done"], current["done"]);
    Ok(())
}

// Run the actual binary. On Windows its main thread has a smaller stack than
// the test runner, and a full gateway request used to overflow it.
#[tokio::test]
async fn tidy_reviews_multiple_batches_and_undo_survives_cli_restart() -> Result<()> {
    let home = tempfile::tempdir()?;
    let dir = home.path();
    let folder = dir.join("memory");
    fs::create_dir(&folder)?;
    let note = |id| {
        format!(
            "---\norigin: inferred\nupdated: 2026-10-01T10:25:45Z\n---\n\nNote {id:03} {}\n",
            "正文".repeat(600)
        )
    };
    for id in 0..122 {
        fs::write(folder.join(format!("note{id:03}.md")), note(id))?;
    }
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let settings = json!({"providers":[{"id":"local","models":["m"],"endpoints":{"chat":base}}]});
    fs::write(dir.join("settings.json"), settings.to_string())?;
    let router = Router::new().route(
        "/v1/chat/completions",
        post(|request: Incoming| async move {
            let request: Value = nextjson::from_slice(&request.body).unwrap();
            let input: Value =
                nextjson::from_str(request["messages"][1]["content"].as_str().unwrap()).unwrap();
            let notes = input["notes"].as_array().unwrap();
            assert!(matches!(notes.len(), 120 | 2));
            assert_eq!(notes[0]["id"], json!(1));
            let plan = json!({"stale":[{"id":1,"why":"Outdated"}]});
            Json(json!({"choices":[{"message":{"content":plan.to_string()}}]}))
        }),
    );
    let server = tokio::spawn(serve(listener, router));
    let report = memory(dir, &["tidy", "run", "local/m"]).await?;
    server.abort();
    assert_eq!(report["changed"], json!(2));
    for id in [0, 120] {
        assert_eq!(
            crabforge_core::memory::read(dir, &format!("note{id:03}"))?.status,
            "archived"
        );
    }
    assert_eq!(memory(dir, &["tidy", "undo"]).await?["restored"], json!(2));
    for id in 0..122 {
        assert_eq!(
            fs::read_to_string(folder.join(format!("note{id:03}.md")))?,
            note(id)
        );
    }
    Ok(())
}
