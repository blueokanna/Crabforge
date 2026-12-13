use super::wire::{Challenge, receive};
use super::*;

#[test]
fn signatures_pin_the_gateway_client_routes_and_validity_window() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let client = Keypair::generate_ed25519().public().to_peer_id();
    let other = Keypair::generate_ed25519().public().to_peer_id();
    let gateway = identity(root)?.public().to_peer_id();
    let cfg = config::Config {
        peer_listen: "/ip4/127.0.0.1/udp/3427/quic-v1".into(),
        allowed_peers: vec![client.to_string()],
        ..Default::default()
    };
    config::save(root, &config::snapshot(root)?, &cfg.to_json()?)?;
    assert!(issue(root, &other.to_string(), vec![], 600).is_err());
    let address = format!("{}/p2p/{gateway}", cfg.peer_listen);
    for invalid in [
        vec![format!("{}/p2p/{other}", cfg.peer_listen)],
        vec![address.clone(), address.clone()],
        vec![format!("/ip4/0.0.0.0/udp/3427/quic-v1/p2p/{gateway}")],
        vec![format!("/ip6/::1/udp/0/quic-v1/p2p/{gateway}")],
    ] {
        assert!(issue(root, &client.to_string(), invalid, 600).is_err());
    }
    for ttl in [0, 3601] {
        assert!(issue(root, &client.to_string(), vec![], ttl).is_err());
    }
    let token = issue(root, &client.to_string(), vec![], 600)?;
    let now = now_seconds();
    let plan = verify(&token, gateway, client, now)?;
    assert_eq!(plan.direct, vec![listen_address(&cfg.peer_listen)?]);
    assert!(verify(&token, other, client, now).is_err());
    assert!(verify(&token, gateway, other, now).is_err());
    assert!(verify(&token, gateway, client, plan.expires_at).is_err());
    assert!(verify(&token, gateway, client, plan.expires_at - 601).is_err());
    let (signed, signature) = token.rsplit_once('.').unwrap();
    let (header, claims) = signed.rsplit_once('.').unwrap();
    let changed = String::from_utf8(BASE64.decode(claims)?)?.replace("/3427/", "/3428/");
    let forged = format!("{header}.{}.{signature}", BASE64.encode(changed));
    assert!(verify(&forged, gateway, client, now).is_err());
    Ok(())
}

#[tokio::test]
async fn gateway_checks_identity_and_keeps_live_tunnels_after_expiry() -> Result<()> {
    use crate::service::Service;
    let root = tempfile::tempdir()?;
    let client = Keypair::generate_ed25519();
    let other = Keypair::generate_ed25519();
    let client_id = client.public().to_peer_id();
    let cfg = config::Config {
        listen: "127.0.0.1:0".parse()?,
        peer_listen: "/ip4/127.0.0.1/udp/0/quic-v1".into(),
        allowed_peers: vec![
            client_id.to_string(),
            other.public().to_peer_id().to_string(),
        ],
        ..Default::default()
    };
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_json()?,
    )?;
    let server = Service::start(root.path()).await?;
    let gateway = identity(root.path())?.public().to_peer_id();
    let address = server.peer.as_ref().unwrap().address.to_string();
    let sign = |ttl| {
        issue(
            root.path(),
            &client_id.to_string(),
            vec![address.clone()],
            ttl,
        )
    };
    let invite = sign(60)?;
    let plan = verify(&invite, gateway, client_id, now_seconds())?;
    // Bypass the local client check. The gateway must still reject another allowed peer.
    assert!(plan.connect(&other, &invite).await.is_err());
    let short = sign(4)?;
    let verified = connect(client, &gateway.to_string(), &short).await?;
    let remaining = verified.plan.remaining()?;
    let (local, task) = verified.tunnel("127.0.0.1:0".parse()?).await?;
    tokio::time::sleep(remaining + Duration::from_millis(50)).await;
    let http = crabforge_test_support::Client::with_timeout(Duration::from_secs(3));
    let response = http
        .get(format!("http://{local}/v1/models"))
        .bearer_auth(config::token(root.path())?)
        .send()
        .await?;
    assert_eq!(response.status().as_u16(), 200);
    server.stop().await;
    let err = timeout(HANDSHAKE, task).await??.unwrap_err();
    assert!(err.to_string().contains("expired"));
    Ok(())
}

#[tokio::test]
async fn malformed_control_frames_are_rejected_before_processing() {
    for payload in [
        r#"{"invite":"a","invite":"b","nonce":"c"}"#,
        r#"{"invite":"a","nonce":"b","extra":true}"#,
    ] {
        let mut frame = (payload.len() as u16).to_be_bytes().to_vec();
        frame.extend_from_slice(payload.as_bytes());
        assert!(receive::<Challenge>(&mut frame.as_slice()).await.is_err());
    }
    for mut input in [&b"\x00\x00"[..], &b"\x10\x01"[..], &b"\x00\x02{"[..]] {
        assert!(receive::<Challenge>(&mut input).await.is_err());
    }
}
