use anyhow::{Context, Result, ensure};
use crabforge_core::{config, service::Service};
use crabforge_test_support::Client;
use nextjson::Value;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    time::timeout,
};

fn cli(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_crabforge-cli"));
    command.kill_on_drop(true).arg("--data-dir").arg(root);
    command
}

async fn run(root: &Path, args: &[&str]) -> Result<String> {
    let output = timeout(Duration::from_secs(15), cli(root).args(args).output()).await??;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

#[tokio::test]
async fn peer_invitation_checks_the_live_peer_before_opening_http() -> Result<()> {
    let server = tempfile::tempdir()?;
    let client = tempfile::tempdir()?;
    let client_id = run(client.path(), &["peer-id"]).await?;
    let gateway_id = run(server.path(), &["peer-id"]).await?;
    let cfg = config::Config {
        listen: "127.0.0.1:0".parse()?,
        peer_listen: "/ip4/127.0.0.1/udp/0/quic-v1".into(),
        allowed_peers: vec![client_id.clone()],
        ..Default::default()
    };
    config::save(
        server.path(),
        &config::snapshot(server.path())?,
        &cfg.to_json()?,
    )?;
    let gateway = Service::start(server.path()).await?;
    let remote = gateway
        .peer
        .as_ref()
        .context("missing peer listener")?
        .address
        .to_string();
    let invite = run(
        server.path(),
        &[
            "peer-invite",
            &client_id,
            "--address",
            &remote,
            "--ttl",
            "120",
        ],
    )
    .await?;
    let checked = run(
        client.path(),
        &["peer-check", &gateway_id, "--invite", &invite],
    )
    .await?;
    let token = config::token(server.path())?;
    assert!(!checked.contains(&invite) && !checked.contains(&token));
    let report = nextjson::from_str::<Value>(&checked).map_err(anyhow::Error::msg)?;
    assert_eq!(report["client"].as_str(), Some(client_id.as_str()));
    assert_eq!(report["gateway"].as_str(), Some(gateway_id.as_str()));
    assert_eq!(report["address"].as_str(), Some(remote.as_str()));
    let wrong = cli(client.path())
        .args(["peer-check", &client_id, "--invite", &invite])
        .output()
        .await?;
    assert!(!wrong.status.success());
    assert!(!String::from_utf8_lossy(&wrong.stderr).contains(&invite));
    let conflict = cli(client.path())
        .args([
            "tunnel",
            &gateway_id,
            "--invite",
            &invite,
            "--relay-fallback",
            &remote,
        ])
        .output()
        .await?;
    assert_eq!(conflict.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&conflict.stderr).contains(&invite));
    let mut tunnel = cli(client.path())
        .args([
            "tunnel",
            &gateway_id,
            "--invite",
            "-",
            "--listen",
            "127.0.0.1:0",
        ])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    tunnel
        .stdin
        .take()
        .unwrap()
        .write_all(format!("{invite}\r\n").as_bytes())
        .await?;
    let mut lines = BufReader::new(tunnel.stderr.take().unwrap()).lines();
    let local = timeout(Duration::from_secs(15), async {
        while let Some(line) = lines.next_line().await? {
            if let Some(url) = line.strip_prefix("Tunnel ") {
                return Ok::<_, anyhow::Error>(url.to_owned());
            }
        }
        anyhow::bail!("tunnel exited before binding")
    })
    .await??;
    let http = Client::with_timeout(Duration::from_secs(5));
    let models = format!("{local}/models");
    assert_eq!(http.get(&models).send().await?.status().as_u16(), 401);
    assert_eq!(
        http.get(&models)
            .bearer_auth(&token)
            .send()
            .await?
            .status()
            .as_u16(),
        200
    );
    tunnel.kill().await?;
    gateway.stop().await;
    Ok(())
}
