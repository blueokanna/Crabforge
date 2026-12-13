use super::{Record, protocol, random};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
use url::form_urlencoded;

fn parse(
    head: &str,
    host: &str,
    state: &str,
    meta: &protocol::Discovery,
) -> Option<Result<String>> {
    let mut lines = head.split("\r\n");
    let query = lines
        .next()?
        .strip_prefix("GET /callback?")?
        .strip_suffix(" HTTP/1.1")?;
    let mut matched = false;
    for line in lines.take_while(|s| !s.is_empty()) {
        let (key, value) = line.split_once(':')?;
        if key.eq_ignore_ascii_case("host") {
            if matched || value.trim() != host {
                return None;
            }
            matched = true;
        }
    }
    if !matched {
        return None;
    }
    let mut fields = BTreeMap::new();
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        if fields.insert(key, value).is_some() {
            return None;
        }
    }
    if fields.get("state")? != state {
        return None;
    }
    if let Some(issuer) = fields.get("iss") {
        if issuer != meta.issuer.as_str() {
            return None;
        }
    } else if meta.require_issuer {
        return None;
    }
    if fields.contains_key("error") {
        if fields.contains_key("code") {
            return None;
        }
        return Some(Err(anyhow::anyhow!("MCP sign-in was declined")));
    }
    let code = fields.remove("code")?;
    (!code.is_empty() && !code.chars().any(char::is_control)).then(|| Ok(code.into_owned()))
}

async fn callback(
    stream: &mut TcpStream,
    host: &str,
    state: &str,
    meta: &protocol::Discovery,
) -> Option<Result<String>> {
    let mut head = Vec::new();
    let mut chunk = [0; 1024];
    while !head.windows(4).any(|v| v == b"\r\n\r\n") {
        if head.len() >= 16 * 1024 {
            return None;
        }
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        head.extend_from_slice(&chunk[..n]);
    }
    let parsed = parse(std::str::from_utf8(&head).ok()?, host, state, meta);
    let (status, text) = if parsed.is_some() {
        (
            "200 OK",
            "Return to Crabforge to check the sign-in result. You can close this tab.",
        )
    } else {
        ("400 Bad Request", "Invalid sign-in callback.")
    };
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
    let _ = stream.write_all(reply.as_bytes()).await;
    parsed
}

pub(super) async fn login(
    raw: &str,
    client: Option<&str>,
    open: impl FnOnce(String) -> Result<()>,
) -> Result<Record> {
    let meta = timeout(Duration::from_secs(60), protocol::discover(raw))
        .await
        .context("MCP authorization discovery timed out")??;
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let host = listener.local_addr()?.to_string();
    let redirect = format!("http://{host}/callback");
    let mut record = meta.register(&redirect, client).await?;
    let state = random()?;
    let verifier = random()?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut url = meta.authorize.clone();
    {
        let google = url.host_str() == Some("accounts.google.com");
        let mut params = url.query_pairs_mut();
        params
            .append_pair("response_type", "code")
            .append_pair("client_id", &record.client_id)
            .append_pair("redirect_uri", &redirect)
            .append_pair("resource", &record.resource)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &state);
        if !meta.scope.is_empty() {
            params.append_pair("scope", &meta.scope);
        }
        if google {
            params
                .append_pair("access_type", "offline")
                .append_pair("prompt", "consent");
        }
    }
    ensure!(
        url.as_str().len() <= 16384,
        "OAuth authorization URL too long"
    );
    open(url.into())?;
    let code = timeout(Duration::from_secs(600), async {
        loop {
            let (mut socket, addr) = listener.accept().await?;
            if !addr.ip().is_loopback() {
                bail!("unexpected OAuth callback peer");
            }
            if let Ok(Some(result)) = timeout(
                Duration::from_secs(3),
                callback(&mut socket, &host, &state, &meta),
            )
            .await
            {
                return result;
            }
        }
    })
    .await
    .context("MCP sign-in timed out")??;
    drop(listener);
    protocol::exchange(&mut record, Some((&code, &redirect, &verifier))).await?;
    Ok(record)
}
