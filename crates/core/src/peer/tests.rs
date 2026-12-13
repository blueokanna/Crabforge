use super::behaviour::NetworkEvent;
use super::*;
use crate::{config, service::Service};
use futures_util::{AsyncReadExt, AsyncWriteExt};

#[tokio::test]
async fn signed_routes_race_and_recover_on_the_same_loopback_port() -> Result<()> {
    use crabforge_test_support::Client;
    let root = tempfile::tempdir()?;
    let client = Keypair::generate_ed25519();
    let client_id = client.public().to_peer_id().to_string();
    let gateway_id = identity(root.path())?.public().to_peer_id().to_string();
    let mut cfg = config::Config {
        listen: "127.0.0.1:0".parse()?,
        peer_listen: "/ip4/127.0.0.1/udp/0/quic-v1".into(),
        allowed_peers: vec![format!("/p2p/{client_id}")],
        ..Default::default()
    };
    let save = |cfg: &config::Config| {
        config::save(
            root.path(),
            &config::snapshot(root.path())?,
            &cfg.to_json()?,
        )
    };
    save(&cfg)?;
    let first = Service::start(root.path()).await?;
    let active = first.peer.as_ref().unwrap().address.to_string();
    let unused = tokio::net::UdpSocket::bind("[::1]:0").await?;
    let next = format!("/ip6/::1/udp/{}/quic-v1", unused.local_addr()?.port());
    let relay = tokio::net::UdpSocket::bind("127.0.0.1:0").await?;
    let relay_id = Keypair::generate_ed25519().public().to_peer_id();
    let circuit = format!(
        "/ip4/127.0.0.1/udp/{}/quic-v1/p2p/{relay_id}/p2p-circuit/p2p/{gateway_id}",
        relay.local_addr()?.port()
    );
    let code = invite::issue(
        root.path(),
        &client_id,
        vec![circuit, format!("{next}/p2p/{gateway_id}"), active.clone()],
        120,
    )?;
    let verified = timeout(
        Duration::from_secs(5),
        invite::connect(client, &gateway_id, &code),
    )
    .await??;
    let report = verified.report();
    assert_eq!(report["address"].as_str(), Some(active.as_str()));
    assert_eq!(report["client"].as_str(), Some(client_id.as_str()));
    assert!(!report.to_string().contains(&code));
    let (addr, task) = verified.tunnel("127.0.0.1:0".parse()?).await?;
    let url = format!("http://{addr}/v1/models");
    let http = Client::with_timeout(Duration::from_secs(2));
    let token = config::token(root.path())?;
    assert_eq!(http.get(&url).send().await?.status().as_u16(), 401);
    assert_eq!(
        http.get(&url)
            .bearer_auth(&token)
            .send()
            .await?
            .status()
            .as_u16(),
        200
    );
    assert_eq!(
        http.get(format!("http://{addr}/v1/crabforge/accounts"))
            .bearer_auth(&token)
            .send()
            .await?
            .status()
            .as_u16(),
        403
    );
    // A direct connection must keep even the initial QUIC packet off the relay.
    assert!(
        timeout(Duration::from_millis(100), relay.recv_from(&mut [0; 1500]))
            .await
            .is_err()
    );
    first.stop().await;
    let offline = http
        .post(format!("http://{addr}/v1/chat/completions"))
        .bearer_auth(&token)
        .body("{}")
        .send();
    assert!(timeout(Duration::from_secs(1), offline).await?.is_err());
    cfg.peer_listen = next;
    save(&cfg)?;
    drop(unused);
    let restarted = Service::start(root.path()).await?;
    timeout(Duration::from_secs(20), async {
        loop {
            ensure!(
                !task.is_finished(),
                "local tunnel exited after gateway restart"
            );
            if http
                .get(&url)
                .bearer_auth(&token)
                .send()
                .await
                .is_ok_and(|r| r.status().as_u16() == 200)
            {
                return Ok::<_, anyhow::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .context("tunnel did not recover over IPv6")??;
    task.abort();
    let _ = task.await;
    restarted.stop().await;
    Ok(())
}

#[derive(NetworkBehaviour)]
struct TestRelay {
    relay: relay::Behaviour,
    identify: identify::Behaviour,
}

fn new_relay(key: Keypair) -> Result<Swarm<TestRelay>> {
    Ok(SwarmBuilder::with_existing_identity(key)
        .with_tokio()
        .with_quic()
        .with_behaviour(|key| TestRelay {
            relay: relay::Behaviour::new(key.public().to_peer_id(), Default::default()),
            identify: identify::Behaviour::new(identify::Config::new(
                "/fixture".into(),
                key.public(),
            )),
        })?
        .build())
}

#[tokio::test]
async fn dcutr_upgrades_an_ipv6_circuit_to_authenticated_direct_quic() -> Result<()> {
    let relay_key = Keypair::generate_ed25519();
    let mut relay = new_relay(relay_key.clone())?;
    let relay_id = *relay.local_peer_id();
    relay.listen_on("/ip6/::1/udp/0/quic-v1".parse()?)?;
    let relay_addr = timeout(HANDSHAKE, async {
        loop {
            if let SwarmEvent::NewListenAddr { address, .. } = relay.select_next_some().await {
                break address;
            }
        }
    })
    .await?;
    relay.add_external_address(relay_addr.clone());
    let relay_task = tokio::spawn(async move {
        loop {
            relay.select_next_some().await;
        }
    });

    let key = Keypair::generate_ed25519();
    let client_id = key.public().to_peer_id();
    let root = tempfile::tempdir()?;
    let cfg = config::Config {
        listen: "127.0.0.1:0".parse()?,
        peer_listen: format!("{relay_addr}/p2p/{relay_id}/p2p-circuit"),
        allowed_peers: vec![client_id.to_string()],
        ..Default::default()
    };
    config::save(
        root.path(),
        &config::snapshot(root.path())?,
        &cfg.to_json()?,
    )?;
    let server = Service::start(root.path()).await?;
    let gateway_id = identity(root.path())?.public().to_peer_id();
    let mut client = network(key, [relay_id, gateway_id])?;
    listen_for_punch(&mut client, &relay_addr)?;
    client.dial(server.peer.as_ref().unwrap().address.clone())?;
    let circuit = timeout(HANDSHAKE, async {
        let mut connections = HashSet::new();
        let mut upgraded = None;
        let mut circuit = None;
        loop {
            match client.select_next_some().await {
                SwarmEvent::ConnectionEstablished {
                    peer_id,
                    connection_id,
                    endpoint,
                    ..
                } if peer_id == gateway_id => {
                    if endpoint.is_relayed() {
                        circuit = Some(connection_id);
                    } else {
                        connections.insert(connection_id);
                    }
                }
                SwarmEvent::Behaviour(NetworkEvent::Punch(event))
                    if event.remote_peer_id == gateway_id =>
                {
                    upgraded = Some(event.result.context("DCUtR negotiation failed")?);
                }
                _ => (),
            }
            if let (Some(id), Some(circuit_id)) = (upgraded, circuit)
                && connections.contains(&id)
            {
                return Ok::<_, anyhow::Error>(circuit_id);
            }
        }
    })
    .await
    .context("no DCUtR upgrade observed")??;

    // Losing the relay leaves only direct connections for the next gateway request.
    relay_task.abort();
    let _ = relay_task.await;
    timeout(HANDSHAKE, async {
        loop {
            if let SwarmEvent::ConnectionClosed {
                peer_id,
                endpoint,
                connection_id,
                ..
            } = client.select_next_some().await
                && peer_id == gateway_id
                && endpoint.is_relayed()
            {
                assert_eq!(connection_id, circuit);
                break;
            }
        }
    })
    .await
    .context("relay circuit remained open")?;
    let mut control = client.behaviour().streams.new_control();
    let task = tokio::spawn(async move {
        loop {
            client.select_next_some().await;
        }
    });
    let key = config::token(root.path())?;
    timeout(HANDSHAKE, async {
        let mut stream = control.open_stream(gateway_id, PROTOCOL).await?;
        stream.write_all(format!("GET /v1/models HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {key}\r\nConnection: close\r\n\r\n").as_bytes()).await?;
        let mut response = String::new();
        stream.read_to_string(&mut response).await?;
        ensure!(response.starts_with("HTTP/1.1 200"));
        Ok::<_,anyhow::Error>(())
    }).await??;
    let mut restarted = new_relay(relay_key)?;
    // Quinn can retain the old UDP socket briefly while draining its connections.
    let deadline = tokio::time::Instant::now() + HANDSHAKE;
    loop {
        match restarted.listen_on(relay_addr.clone()) {
            Ok(_) => break,
            Err(error) if tokio::time::Instant::now() >= deadline => return Err(error.into()),
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
    restarted.add_external_address(relay_addr);
    timeout(Duration::from_secs(30), async {
        loop {
            if let SwarmEvent::Behaviour(TestRelayEvent::Relay(
                relay::Event::ReservationReqAccepted { src_peer_id, .. },
            )) = restarted.select_next_some().await
                && src_peer_id == gateway_id
            {
                break;
            }
        }
    })
    .await
    .context("gateway did not reserve again after relay restart")?;
    task.abort();
    server.stop().await;
    Ok(())
}
