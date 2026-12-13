use super::{PROTOCOL, VERIFY, decode, now_seconds, verify};
use anyhow::{Result, ensure};
use libp2p::PeerId;
use nextjson::{NsonDeserialize, NsonSerialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::compat::FuturesAsyncReadCompatExt;

const MAX_FRAME: usize = 4096;

#[derive(NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
pub(super) struct Challenge {
    invite: String,
    nonce: String,
}

#[derive(NsonSerialize, NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Receipt {
    nonce: String,
    client: String,
    gateway: String,
    protocol: String,
}

async fn send(
    io: &mut (impl tokio::io::AsyncWrite + Unpin),
    message: &impl NsonSerialize,
) -> Result<()> {
    let bytes = nextjson::to_vec(message).map_err(anyhow::Error::msg)?;
    ensure!(bytes.len() <= MAX_FRAME, "peer message too large");
    io.write_u16(bytes.len() as u16).await?;
    io.write_all(&bytes).await?;
    io.flush().await?;
    Ok(())
}

pub(super) async fn receive<T: for<'de> NsonDeserialize<'de>>(
    io: &mut (impl tokio::io::AsyncRead + Unpin),
) -> Result<T> {
    let len = usize::from(io.read_u16().await?);
    ensure!(
        (1..=MAX_FRAME).contains(&len),
        "invalid peer message length"
    );
    let mut bytes = vec![0; len];
    io.read_exact(&mut bytes).await?;
    decode(&bytes)
}

pub(in crate::peer) async fn answer(
    stream: libp2p::swarm::Stream,
    gateway: PeerId,
    client: PeerId,
) -> Result<()> {
    let mut io = stream.compat();
    let request: Challenge = receive(&mut io).await?;
    ensure!(
        request.nonce.len() == 32 && request.nonce.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid challenge"
    );
    verify(&request.invite, gateway, client, now_seconds())?;
    send(
        &mut io,
        &Receipt {
            nonce: request.nonce,
            client: client.to_string(),
            gateway: gateway.to_string(),
            protocol: PROTOCOL.to_string(),
        },
    )
    .await?;
    io.shutdown().await?;
    Ok(())
}

pub(super) async fn confirm(
    mut control: libp2p_stream::Control,
    gateway: PeerId,
    client: PeerId,
    invite: &str,
) -> Result<()> {
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).map_err(anyhow::Error::msg)?;
    let request = Challenge {
        invite: invite.into(),
        nonce: hex::encode(nonce),
    };
    let mut io = control.open_stream(gateway, VERIFY).await?.compat();
    send(&mut io, &request).await?;
    let receipt: Receipt = receive(&mut io).await?;
    ensure!(
        receipt.nonce == request.nonce
            && receipt.client == client.to_string()
            && receipt.gateway == gateway.to_string()
            && receipt.protocol == PROTOCOL.as_ref(),
        "gateway did not confirm the requested peer and protocol"
    );
    Ok(())
}
