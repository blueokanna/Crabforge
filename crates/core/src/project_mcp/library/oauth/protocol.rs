use super::{Record, now};
use crate::upstream::ForwardClient;
use anyhow::{Context, Result, bail, ensure};
use axum_core::response::Response;
use base64::{Engine, engine::general_purpose::STANDARD};
use bytes::Bytes;
use http::{Request, StatusCode, header};
use http_body_util::{BodyExt, Limited};
use nextjson::{Value, json};
use std::{fmt, time::Duration};
use url::{Url, form_urlencoded};
use zeroize::Zeroize;

#[derive(Debug)]
pub(super) struct Retry(pub i64);
impl fmt::Display for Retry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MCP authorization temporarily unavailable")
    }
}
impl std::error::Error for Retry {}

#[derive(Debug)]
pub(super) struct InvalidGrant;
impl fmt::Display for InvalidGrant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MCP authorization expired. Sign in again")
    }
}
impl std::error::Error for InvalidGrant {}

pub(super) fn endpoint(text: &str) -> Result<Url> {
    ensure!(
        text.len() <= 8192 && !text.chars().any(char::is_whitespace),
        "invalid OAuth URL"
    );
    let url = Url::parse(text)?;
    let secure = url.scheme() == "https"
        && match url.host() {
            Some(url::Host::Ipv4(ip)) => ForwardClient::public_ip(ip.into()),
            Some(url::Host::Ipv6(ip)) => ForwardClient::public_ip(ip.into()),
            Some(url::Host::Domain(host)) => {
                !host.trim_end_matches('.').eq_ignore_ascii_case("localhost")
            }
            None => false,
        };
    #[cfg(test)]
    let secure = secure || url.scheme() == "http" && url.host_str() == Some("127.0.0.1");
    ensure!(
        secure && url.username().is_empty() && url.password().is_none() && url.fragment().is_none(),
        "OAuth requires a public HTTPS endpoint without credentials or fragments"
    );
    Ok(url)
}

async fn send(req: Request<Vec<Bytes>>) -> Result<Response> {
    let client = ForwardClient::public_web();
    #[cfg(test)]
    let client = if req.uri().host() == Some("127.0.0.1") {
        ForwardClient::directory(Duration::from_secs(5))
    } else {
        client
    };
    let response = tokio::time::timeout(Duration::from_secs(25), client.send(req))
        .await?
        .map_err(|_| anyhow::anyhow!("could not reach MCP authorization service"))?;
    if response.status().is_server_error() || response.status() == StatusCode::TOO_MANY_REQUESTS {
        return Err(Retry(
            crate::gateway::retry_after(response.headers())
                .as_secs()
                .min(86400) as i64,
        )
        .into());
    }
    ensure!(
        !response.status().is_redirection(),
        "MCP authorization redirect refused"
    );
    Ok(response)
}

async fn object(response: Response) -> Result<Value> {
    let bytes = Limited::new(response.into_body(), 256 * 1024)
        .collect()
        .await
        .map_err(|_| anyhow::anyhow!("could not read OAuth response"))?
        .to_bytes();
    crate::json::unique_object(&bytes).context("invalid OAuth response")
}

async fn metadata(candidates: Vec<Url>) -> Result<Option<Value>> {
    for url in candidates {
        let res = send(
            Request::get(url.as_str())
                .header(header::ACCEPT, "application/json")
                .body(vec![])?,
        )
        .await?;
        if matches!(res.status().as_u16(), 404 | 405) {
            continue;
        }
        ensure!(
            res.status().is_success(),
            "OAuth metadata request failed ({})",
            res.status()
        );
        return object(res).await.map(Some);
    }
    Ok(None)
}

fn string<'a>(obj: &'a Value, key: &str) -> Result<&'a str> {
    obj.get(key)
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty() && v.len() <= 32768 && !v.chars().any(char::is_control))
        .with_context(|| format!("missing or invalid OAuth field {key}"))
}

fn list<'a>(obj: &'a Value, key: &str) -> Result<Vec<&'a str>> {
    let Some(items) = obj.get(key) else {
        return Ok(Vec::new());
    };
    items
        .as_array()
        .filter(|v| v.len() <= 512)
        .context("invalid OAuth list")?
        .iter()
        .map(|v| {
            v.as_str()
                .filter(|s| !s.is_empty() && s.len() <= 8192)
                .context("invalid OAuth entry")
        })
        .collect()
}

// Each quoted parameter is a single field, including commas within a realm.
fn challenge(headers: &http::HeaderMap) -> Result<(Option<Url>, String)> {
    let mut metadata = None;
    let mut scope = None;
    for header in headers.get_all(header::WWW_AUTHENTICATE) {
        let mut bearer = false;
        let mut quoted = false;
        let mut escaped = false;
        for field in header.to_str()?.split(|c| {
            if escaped {
                escaped = false;
                return false;
            }
            if quoted && c == '\\' {
                escaped = true;
                return false;
            }
            if c == '"' {
                quoted = !quoted;
            }
            c == ',' && !quoted
        }) {
            let mut field = field.trim();
            if let Some((scheme, rest)) = field.split_once(char::is_whitespace)
                && !scheme.contains('=')
                && !rest.trim_start().starts_with('=')
            {
                bearer = scheme.eq_ignore_ascii_case("bearer");
                field = rest.trim();
            }
            if !bearer {
                continue;
            }
            let Some((key, raw)) = field.split_once('=') else {
                continue;
            };
            let raw = raw.trim();
            let text = raw
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(raw);
            if key.trim().eq_ignore_ascii_case("resource_metadata") {
                ensure!(
                    metadata.replace(endpoint(text)?).is_none(),
                    "ambiguous OAuth metadata"
                );
            } else if key.trim().eq_ignore_ascii_case("scope") {
                ensure!(
                    scope.replace(text.to_owned()).is_none(),
                    "ambiguous OAuth scope"
                );
            }
        }
        ensure!(!quoted, "invalid OAuth challenge");
    }
    Ok((metadata, scope.unwrap_or_default()))
}

pub(super) struct Discovery {
    pub issuer: String,
    pub authorize: Url,
    pub scope: String,
    pub require_issuer: bool,
    register: Option<Url>,
    method: &'static str,
    token: Url,
    resource: String,
}

pub(super) async fn discover(raw: &str) -> Result<Discovery> {
    let mut server = endpoint(raw)?;
    let probe=json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"crabforge","version":env!("CARGO_PKG_VERSION")}}}).to_string();
    let response = send(
        Request::post(server.as_str())
            .header(header::ACCEPT, "application/json, text/event-stream")
            .header(header::CONTENT_TYPE, "application/json")
            .header("mcp-protocol-version", "2025-06-18")
            .header(header::CONTENT_LENGTH, probe.len())
            .body(vec![probe.into()])?,
    )
    .await?;
    let status = response.status();
    ensure!(
        status.is_success() || matches!(status.as_u16(), 401 | 403 | 405),
        "MCP server refused authorization discovery ({status})"
    );
    let (hint, mut scope) = challenge(response.headers())?;
    drop(response);
    server.set_query(None);
    let mut candidates = Vec::new();
    if let Some(hint) = hint {
        ensure!(
            hint.origin() == server.origin(),
            "unexpected OAuth metadata origin"
        );
        candidates.push(hint);
    }
    let path = server.path().trim_end_matches('/');
    for suffix in [path, ""] {
        let candidate = server.join(&format!("/.well-known/oauth-protected-resource{suffix}"))?;
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    let resource_meta = metadata(candidates).await?;
    let (resource, issuer) = if let Some(meta) = &resource_meta {
        let resource = endpoint(string(meta, "resource")?)?;
        let base = resource.path().trim_end_matches('/');
        ensure!(
            resource.origin() == server.origin()
                && resource.query().is_none()
                && (path == base
                    || path
                        .strip_prefix(base)
                        .is_some_and(|rest| rest.starts_with('/'))),
            "MCP resource does not match the selected server"
        );
        let issuers = list(meta, "authorization_servers")?;
        if scope.is_empty() {
            scope = list(meta, "scopes_supported")?.join(" ");
        }
        (
            string(meta, "resource")?.to_owned(),
            issuers
                .first()
                .context("missing MCP authorization server")?
                .to_string(),
        )
    } else {
        ensure!(
            !status.is_success(),
            "this MCP server does not advertise sign-in"
        );
        (server.to_string(), server.origin().ascii_serialization())
    };
    let base = endpoint(&issuer)?;
    ensure!(base.query().is_none(), "invalid OAuth issuer");
    let suffix = base.path().trim_end_matches('/');
    let mut candidates = vec![
        base.join(&format!("/.well-known/oauth-authorization-server{suffix}"))?,
        base.join(&format!("/.well-known/openid-configuration{suffix}"))?,
    ];
    if !suffix.is_empty() {
        for name in ["openid-configuration", "oauth-authorization-server"] {
            candidates.push(endpoint(&format!(
                "{}/.well-known/{name}",
                issuer.trim_end_matches('/')
            ))?);
        }
    }
    let meta = match metadata(candidates).await? {
        Some(meta) => meta,
        None if resource_meta.is_none() && status == StatusCode::UNAUTHORIZED => {
            json!({"issuer":issuer,"authorization_endpoint":format!("{issuer}/authorize"),"token_endpoint":format!("{issuer}/token"),"registration_endpoint":format!("{issuer}/register")})
        }
        None => bail!("MCP authorization metadata unavailable"),
    };
    ensure!(string(&meta, "issuer")? == issuer, "OAuth issuer mismatch");
    if meta.get("code_challenge_methods_supported").is_some() {
        ensure!(
            list(&meta, "code_challenge_methods_supported")?.contains(&"S256"),
            "MCP authorization requires PKCE S256"
        );
    }
    if !scope.is_empty()
        && list(&meta, "scopes_supported")?.contains(&"offline_access")
        && !scope.split_whitespace().any(|s| s == "offline_access")
    {
        scope.push_str(" offline_access");
    }
    ensure!(
        scope.len() <= 8192
            && scope
                .bytes()
                .all(|c| (32..=126).contains(&c) && !matches!(c, b'"' | b'\\')),
        "invalid OAuth scopes"
    );
    let methods = list(&meta, "token_endpoint_auth_methods_supported")?;
    let method = ["none", "client_secret_post", "client_secret_basic"]
        .into_iter()
        .find(|m| methods.is_empty() || methods.contains(m))
        .context("unsupported OAuth client authentication")?;
    let authorize = endpoint(string(&meta, "authorization_endpoint")?)?;
    ensure!(
        authorize.query_pairs().all(|(key, _)| !matches!(
            key.as_ref(),
            "response_type"
                | "client_id"
                | "redirect_uri"
                | "scope"
                | "state"
                | "resource"
                | "code_challenge"
                | "code_challenge_method"
        )),
        "ambiguous OAuth authorization URL"
    );
    Ok(Discovery {
        issuer,
        authorize,
        scope,
        method,
        resource,
        token: endpoint(string(&meta, "token_endpoint")?)?,
        require_issuer: meta
            .get("authorization_response_iss_parameter_supported")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        register: meta
            .get("registration_endpoint")
            .map(|_| endpoint(string(&meta, "registration_endpoint")?))
            .transpose()?,
    })
}

impl Discovery {
    pub(super) async fn register(&self, redirect: &str, client: Option<&str>) -> Result<Record> {
        let (id, secret, method) = if let Some(id) = client {
            ensure!(
                !id.trim().is_empty() && id.len() <= 1024 && !id.chars().any(char::is_control),
                "invalid OAuth client ID"
            );
            (id.to_owned(), String::new(), "none")
        } else {
            let endpoint = self
                .register
                .as_ref()
                .context("this service needs a registered public OAuth client ID")?;
            let mut data = json!({"client_name":"Crabforge","redirect_uris":[redirect],"grant_types":["authorization_code","refresh_token"],"response_types":["code"],"token_endpoint_auth_method":self.method});
            if !self.scope.is_empty() {
                data.as_object_mut()
                    .unwrap()
                    .insert("scope".into(), json!(self.scope));
            }
            let body = data.to_string();
            let response = send(
                Request::post(endpoint.as_str())
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ACCEPT, "application/json")
                    .header(header::CONTENT_LENGTH, body.len())
                    .body(vec![body.into()])?,
            )
            .await?;
            ensure!(
                response.status().is_success(),
                "OAuth client registration refused ({})",
                response.status()
            );
            let value = object(response).await?;
            ensure!(
                value
                    .get("token_endpoint_auth_method")
                    .is_none_or(|m| m.as_str() == Some(self.method)),
                "OAuth registration changed authentication method"
            );
            let secret = if self.method == "none" {
                String::new()
            } else {
                string(&value, "client_secret")?.to_owned()
            };
            (string(&value, "client_id")?.to_owned(), secret, self.method)
        };
        Ok(Record {
            token_url: self.token.to_string(),
            resource: self.resource.clone(),
            client_id: id,
            secret,
            method: method.into(),
            access: String::new(),
            refresh: String::new(),
            expires: 0,
            renew: 0,
            retry: 0,
            failures: 0,
            renewed_at: 0,
        })
    }
}

pub(super) async fn exchange(record: &mut Record, code: Option<(&str, &str, &str)>) -> Result<()> {
    let mut request = Request::post(endpoint(&record.token_url)?.as_str())
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "application/json");
    let body = {
        let mut form = form_urlencoded::Serializer::new(String::new());
        if let Some((code, redirect, verifier)) = code {
            form.append_pair("grant_type", "authorization_code")
                .append_pair("code", code)
                .append_pair("redirect_uri", redirect)
                .append_pair("code_verifier", verifier);
        } else {
            form.append_pair("grant_type", "refresh_token")
                .append_pair("refresh_token", &record.refresh);
        }
        form.append_pair("resource", &record.resource);
        if record.method == "client_secret_basic" {
            let encoded =
                |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
            let auth = STANDARD.encode(format!(
                "{}:{}",
                encoded(&record.client_id),
                encoded(&record.secret)
            ));
            request = request.header(header::AUTHORIZATION, format!("Basic {auth}"));
        } else {
            form.append_pair("client_id", &record.client_id);
            if record.method == "client_secret_post" {
                form.append_pair("client_secret", &record.secret);
            }
        }
        form.finish()
    };
    let started = now();
    let response = send(
        request
            .header(header::CONTENT_LENGTH, body.len())
            .body(vec![body.into()])?,
    )
    .await?;
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        return Err(InvalidGrant.into());
    }
    let value = object(response).await?;
    if matches!(
        value.get("error").and_then(Value::as_str),
        Some(
            "invalid_grant"
                | "invalid_client"
                | "bad_refresh_token"
                | "incorrect_client_credentials"
        )
    ) {
        return Err(InvalidGrant.into());
    }
    ensure!(
        status.is_success() && value.get("error").is_none(),
        "MCP token request refused ({status})"
    );
    ensure!(
        string(&value, "token_type")?.eq_ignore_ascii_case("bearer"),
        "expected a bearer token"
    );
    let token = string(&value, "access_token")?;
    ensure!(
        token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b)),
        "invalid bearer token"
    );
    let (expires, renew) = if let Some(v) = value.get("expires_in") {
        let ttl = v
            .as_i64()
            .filter(|s| *s > 0)
            .context("invalid OAuth expiry")?;
        let expires = started.checked_add(ttl).context("invalid OAuth expiry")?;
        ensure!(expires > now(), "OAuth token already expired");
        (expires, expires - (ttl / 2).min(120))
    } else {
        (i64::MAX, i64::MAX)
    };
    if value.get("refresh_token").is_some() {
        let refresh = string(&value, "refresh_token")?;
        record.refresh.zeroize();
        record.refresh = refresh.into();
    }
    record.access.zeroize();
    record.access = token.into();
    record.expires = expires;
    record.renew = renew;
    record.retry = 0;
    record.failures = 0;
    record.renewed_at = if code.is_none() { now() } else { 0 };
    Ok(())
}
