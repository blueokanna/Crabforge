//! Signed, client-specific routes. An invitation conveys no gateway credentials.
use super::{
    HANDSHAKE, Network, PROTOCOL, allowed_peer_id, destination, dial, identity, listen_address,
    relay_peer,
};
use crate::{config, timestamps::now_seconds};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as BASE64};
use futures_util::{StreamExt, stream::FuturesUnordered};
use libp2p::{
    Multiaddr, PeerId, StreamProtocol, Swarm,
    identity::{Keypair, PublicKey},
    multiaddr::Protocol,
};
use nextjson::{NsonDeserialize, NsonSerialize, Value, json};
use std::{
    net::SocketAddr,
    path::Path,
    time::{Duration, Instant},
};
use tokio::{net::TcpListener, task::JoinHandle, time::timeout};

pub(super) const VERIFY: StreamProtocol = StreamProtocol::new("/crabforge/gateway/verify/1.0.0");
const PREFIX: &str = "crabforge-peer-v1";
/// Maximum encoded length, excluding the line ending when read from a pipe.
pub const MAX_INVITE: usize = 3072;
const MAX_SECONDS: i64 = 3600;

#[cfg(test)]
mod tests;
mod wire;
pub(super) use wire::answer;

#[derive(NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Routes {
    client: String,
    issued_at: i64,
    expires_at: i64,
    addresses: Vec<String>,
}

struct Plan {
    gateway: PeerId,
    direct: Vec<Multiaddr>,
    relay: Option<Multiaddr>,
    expires_at: i64,
}

impl Routes {
    fn validate(&self, gateway: PeerId, client: PeerId, now: i64) -> Result<Plan> {
        ensure!(
            gateway != client && self.client == client.to_string(),
            "invitation is for a different client"
        );
        ensure!(
            self.issued_at <= now && now < self.expires_at,
            "invitation expired or not yet valid"
        );
        ensure!(
            self.expires_at
                .checked_sub(self.issued_at)
                .is_some_and(|n| n <= MAX_SECONDS),
            "invalid invitation lifetime"
        );
        ensure!(
            (1..=3).contains(&self.addresses.len()),
            "expected one to three gateway addresses"
        );
        let mut direct = Vec::new();
        let mut relay = None;
        for address in &self.addresses {
            ensure!(address.len() <= MAX_INVITE, "gateway address too long");
            let (addr, target) = destination(address)?;
            ensure!(
                target == gateway,
                "every route must target the signing gateway Peer ID"
            );
            let mut parts = addr.iter();
            let usable = match parts.next() {
                Some(Protocol::Ip4(ip)) => {
                    !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast()
                }
                Some(Protocol::Ip6(ip)) => {
                    !ip.is_unspecified() && !ip.is_multicast() && ip.to_ipv4_mapped().is_none()
                }
                _ => false,
            };
            ensure!(
                usable && matches!(parts.next(), Some(Protocol::Udp(1..))),
                "supply a reachable unicast address and a nonzero UDP port"
            );
            if let Some(id) = relay_peer(&addr) {
                ensure!(
                    id != gateway && id != client && relay.is_none(),
                    "expected one independent relay at most"
                );
                relay = Some(addr);
            } else {
                ensure!(
                    direct.len() < 2 && !direct.contains(&addr),
                    "expected at most two distinct direct routes"
                );
                direct.push(addr);
            }
        }
        Ok(Plan {
            gateway,
            direct,
            relay,
            expires_at: self.expires_at,
        })
    }
}

/// Sign addresses from the gateway's `serve` output or its fixed listener.
/// This reads the saved allowlist and never changes it.
pub fn issue(dir: &Path, client: &str, mut addresses: Vec<String>, ttl: u32) -> Result<String> {
    let cfg = config::load(dir)?;
    let client = allowed_peer_id(client)?;
    ensure!(!cfg.peer_listen.is_empty(), "P2P listener is disabled");
    ensure!(
        cfg.allowed_peers
            .iter()
            .any(|s| allowed_peer_id(s).ok() == Some(client)),
        "client Peer ID is not on the gateway allowlist"
    );
    let key = identity(dir)?;
    let gateway = key.public().to_peer_id();
    if addresses.is_empty() {
        addresses.push(
            listen_address(&cfg.peer_listen)?
                .with(Protocol::P2p(gateway))
                .to_string(),
        );
    }
    let issued_at = now_seconds();
    let routes = Routes {
        client: client.to_string(),
        issued_at,
        expires_at: issued_at
            .checked_add(i64::from(ttl))
            .context("invalid expiry")?,
        addresses,
    };
    routes.validate(gateway, client, issued_at)?;
    let payload = nextjson::to_vec(&routes).map_err(anyhow::Error::msg)?;
    let signed = format!(
        "{PREFIX}.{}.{}",
        BASE64.encode(key.public().encode_protobuf()),
        BASE64.encode(payload)
    );
    let invite = format!("{signed}.{}", BASE64.encode(key.sign(signed.as_bytes())?));
    ensure!(invite.len() <= MAX_INVITE, "invitation too large");
    Ok(invite)
}

fn decode<T: for<'de> NsonDeserialize<'de>>(bytes: &[u8]) -> Result<T> {
    let value = crate::json::unique_object_with_limit(bytes, 64)
        .context("invalid or ambiguous peer message")?;
    nextjson::from_value(value).map_err(|_| anyhow::anyhow!("invalid peer message fields"))
}

fn verify(invite: &str, gateway: PeerId, client: PeerId, now: i64) -> Result<Plan> {
    ensure!(invite.len() <= MAX_INVITE, "invitation too large");
    let (signed, signature) = invite
        .rsplit_once('.')
        .context("missing invitation signature")?;
    let (prefix, rest) = signed.split_once('.').context("invalid invitation")?;
    ensure!(prefix == PREFIX, "unknown invitation version");
    let (public, payload) = rest.split_once('.').context("missing invitation payload")?;
    let signer = PublicKey::try_decode_protobuf(&BASE64.decode(public)?)?;
    ensure!(
        signer.to_peer_id() == gateway,
        "invitation signer does not match the trusted gateway Peer ID"
    );
    ensure!(
        signer.verify(signed.as_bytes(), &BASE64.decode(signature)?),
        "invalid invitation signature"
    );
    decode::<Routes>(&BASE64.decode(payload)?)?.validate(gateway, client, now)
}

struct Connected {
    net: Swarm<Network>,
    address: Multiaddr,
}

impl Plan {
    async fn attempt(&self, key: &Keypair, address: &Multiaddr, invite: &str) -> Result<Connected> {
        ensure!(now_seconds() < self.expires_at, "invitation expired");
        let mut net = dial(key.clone(), address.clone(), self.gateway).await?;
        let proof = wire::confirm(
            net.behaviour().streams.new_control(),
            self.gateway,
            *net.local_peer_id(),
            invite,
        );
        tokio::pin!(proof);
        timeout(HANDSHAKE, async {
            loop {
                tokio::select! {
                    result = &mut proof => return result,
                    event = net.select_next_some() => if super::disconnected(&event, self.gateway) {
                        bail!("gateway disconnected during verification");
                    },
                }
            }
        })
        .await
        .context("gateway verification timed out")??;
        ensure!(
            now_seconds() < self.expires_at,
            "invitation expired during connection"
        );
        Ok(Connected {
            net,
            address: address.clone(),
        })
    }

    fn remaining(&self) -> Result<Duration> {
        let nanos = self
            .expires_at
            .checked_mul(1_000_000_000)
            .and_then(|end| end.checked_sub(crate::timestamps::now_nanos()))
            .filter(|n| *n > 0)
            .context("invitation expired")?;
        Ok(Duration::from_nanos(nanos as u64))
    }

    async fn connect(&self, key: &Keypair, invite: &str) -> Result<Connected> {
        timeout(self.remaining()?, self.select_route(key, invite))
            .await
            .context("invitation expired during connection")?
    }

    async fn select_route(&self, key: &Keypair, invite: &str) -> Result<Connected> {
        // Dropping the other futures also drops their swarms. A relay only
        // learns about the client if all signed direct routes failed.
        let mut attempts: FuturesUnordered<_> = self
            .direct
            .iter()
            .map(|addr| self.attempt(key, addr, invite))
            .collect();
        let mut errors = Vec::new();
        while let Some(result) = attempts.next().await {
            match result {
                Ok(connected) => return Ok(connected),
                Err(error) => errors.push(format!("{error:#}")),
            }
        }
        if let Some(addr) = &self.relay {
            match self.attempt(key, addr, invite).await {
                Ok(connected) => return Ok(connected),
                Err(error) => errors.push(format!("relay: {error:#}")),
            }
        }
        bail!("no verified gateway route: {}", errors.join("; "))
    }

    async fn reconnect(&self, key: &Keypair, invite: &str) -> Result<Swarm<Network>> {
        let mut delay = Duration::from_millis(250);
        while let Ok(remaining) = self.remaining() {
            tokio::time::sleep(delay.min(remaining)).await;
            if let Ok(next) = self.connect(key, invite).await {
                return Ok(next.net);
            }
            delay = (delay * 2).min(Duration::from_secs(5));
        }
        bail!("gateway disconnected and invitation expired")
    }
}

/// An authenticated, live connection. Checking it neither sends an HTTP
/// credential nor opens a local listener.
pub struct VerifiedPeer {
    key: Keypair,
    invite: String,
    plan: Plan,
    connected: Connected,
    elapsed: Duration,
}

/// Verify the signed routes against an independently trusted gateway ID, then
/// confirm the selected path with the live peer before exposing a local port.
pub async fn connect(key: Keypair, gateway: &str, invite: &str) -> Result<VerifiedPeer> {
    let gateway = allowed_peer_id(gateway).context("expected the trusted gateway Peer ID")?;
    let plan = verify(invite, gateway, key.public().to_peer_id(), now_seconds())?;
    let start = Instant::now();
    let connected = plan.connect(&key, invite).await?;
    Ok(VerifiedPeer {
        key,
        invite: invite.to_owned(),
        plan,
        connected,
        elapsed: start.elapsed(),
    })
}

impl VerifiedPeer {
    /// Describe the verified entry route. DCUtR may upgrade a circuit later.
    pub fn report(&self) -> Value {
        let gateway = self.plan.gateway;
        let address = &self.connected.address;
        json!({
            "gateway": gateway.to_string(), "client": self.key.public().to_peer_id().to_string(),
            "protocol": PROTOCOL.as_ref(), "address": format!("{address}/p2p/{gateway}"),
            "route": if relay_peer(address).is_some() { "relay" } else { "direct" },
            "elapsed_ms": self.elapsed.as_millis() as u64, "expires_at": self.plan.expires_at,
        })
    }

    /// Hold one loopback listener across reconnects. Expiry limits new
    /// handshakes and leaves a working connection intact.
    pub async fn tunnel(self, bind: SocketAddr) -> Result<(SocketAddr, JoinHandle<Result<()>>)> {
        ensure!(bind.ip().is_loopback(), "tunnel must bind to loopback");
        ensure!(now_seconds() < self.plan.expires_at, "invitation expired");
        let listener = TcpListener::bind(bind).await?;
        let local = listener.local_addr()?;
        let task = tokio::spawn(async move {
            let mut net = self.connected.net;
            loop {
                super::forward(net, self.plan.gateway, &listener).await?;
                let reconnect = self.plan.reconnect(&self.key, &self.invite);
                tokio::pin!(reconnect);
                // Never queue or replay HTTP calls while the peer is offline.
                net = loop {
                    tokio::select! {
                        result = &mut reconnect => break result?,
                        socket = listener.accept() => drop(socket?),
                    }
                };
            }
        });
        Ok((local, task))
    }
}
