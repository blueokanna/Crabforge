//! Storage for reviewed, encrypted backup merges and per-device usage files.
mod azure;
mod github;
mod s3;
#[cfg(test)]
mod tests;
pub(crate) mod usage;

use crate::config::MAX_BACKUP;
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use courierust::{
    courierust_body::Body,
    courierust_client::Client,
    courierust_http::{HeaderValue, Method, Request, Response, StatusCode, form},
};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, time::Duration};
use url::{Host, Url};
use zeroize::Zeroizing;

pub(crate) struct Store {
    url: Url,
    backend: Backend,
    client: Client,
}

enum Backend {
    WebDav(Option<HeaderValue>),
    S3(s3::Bucket),
    Azure(azure::Container),
    Github(github::Repository),
}

pub(crate) struct Document {
    pub(crate) version: Option<String>,
    pub(crate) content: Vec<u8>,
}

#[derive(Debug)]
pub(crate) struct Limited(pub Duration);

impl std::fmt::Display for Limited {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("backup storage temporarily limited requests")
    }
}
impl std::error::Error for Limited {}

#[derive(Debug)]
pub(crate) struct Changed;

impl std::fmt::Display for Changed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the remote backup changed, preview the sync again")
    }
}
impl std::error::Error for Changed {}

fn check_limit(response: &Response<Body>) -> Result<()> {
    if matches!(
        response.status,
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE
    ) {
        let delay = response
            .headers
            .get("retry-after")
            .and_then(|value| value.to_str().ok())
            .map(crate::timestamps::retry_after_value)
            .unwrap_or_default();
        return Err(Limited(delay).into());
    }
    Ok(())
}

fn client(url: &Url, stream_uploads: bool) -> Result<Client> {
    let loopback = match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    };
    ensure!(
        url.has_host() && (url.scheme() == "https" || (url.scheme() == "http" && loopback)),
        "backup storage requires HTTPS or a numeric loopback HTTP address"
    );
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "enter credentials separately and use an endpoint without a query or fragment"
    );
    let mut config = crate::upstream::client(url, MAX_BACKUP, Duration::from_secs(45))?
        .config()
        .clone();
    // Courierust 1.1.3 requires h2 for streaming uploads and does not fall back to h1.
    config.http2 = stream_uploads && url.scheme() == "https";
    if let Some(tls) = &mut config.tls {
        tls.alpn = vec![if config.http2 {
            b"h2".to_vec()
        } else {
            b"http/1.1".to_vec()
        }];
    }
    config
        .default_headers
        .insert("user-agent".into(), "crabforge".into());
    Ok(Client::with_config(config))
}

fn options(url: &Url) -> Result<BTreeMap<String, String>> {
    let mut options = BTreeMap::new();
    for (key, value) in url.query_pairs() {
        ensure!(
            options
                .insert(key.into_owned(), value.into_owned())
                .is_none(),
            "duplicate backup option"
        );
    }
    Ok(options)
}

fn secret(value: Zeroizing<String>) -> Result<HeaderValue> {
    HeaderValue::from_bytes(value.as_bytes()).context("invalid backup credentials")
}

impl Store {
    pub(crate) fn new(address: &str, user: &str, password: &str) -> Result<Self> {
        let mut url = Url::parse(address.trim()).context("invalid backup URL")?;
        ensure!(
            url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
                && url.fragment().is_none(),
            "use a backup URL without credentials or a fragment"
        );
        if !url.path().ends_with(".crabforge-backup") && !url.path().ends_with(".magpie-backup") {
            url.path_segments_mut()
                .map_err(|_| anyhow::anyhow!("invalid backup folder"))?
                .pop_if_empty()
                .push("crabforge.crabforge-backup");
        }
        match url.scheme() {
            "s3" => s3::Bucket::open(url, user, password),
            "azure" => {
                ensure!(user.is_empty(), "omit the username for Azure Blob sync");
                azure::Container::open(url, password)
            }
            "github" => {
                ensure!(user.is_empty(), "GitHub sync takes only a repository token");
                github::Repository::open(url, password, Url::parse("https://api.github.com/")?)
            }
            _ => {
                let client = client(&url, false)?;
                ensure!(
                    !user.contains(':')
                        && !user.chars().any(char::is_control)
                        && (password.is_empty() || !user.is_empty()),
                    "invalid WebDAV user name"
                );
                let auth = if user.is_empty() {
                    None
                } else {
                    let credentials = Zeroizing::new(format!("{user}:{password}"));
                    Some(secret(Zeroizing::new(format!(
                        "Basic {}",
                        STANDARD.encode(credentials.as_bytes())
                    )))?)
                };
                Ok(Self {
                    url,
                    client,
                    backend: Backend::WebDav(auth),
                })
            }
        }
    }

    pub(crate) fn legacy(&self) -> bool {
        self.url.path().ends_with(".magpie-backup")
    }

    // Preserve existing WebDAV baselines. Never include a rotating secret.
    pub(crate) fn identity(&self, user: &str) -> String {
        let mut digest = Sha256::new()
            .chain_update(self.url.as_str())
            .chain_update([0])
            .chain_update(user);
        match &self.backend {
            Backend::WebDav(_) => (),
            Backend::S3(bucket) => {
                digest.update(b"\0s3\0");
                digest.update(&bucket.region);
            }
            Backend::Azure(container) => {
                digest.update(b"\0azure\0");
                digest.update(&container.account);
            }
            Backend::Github(repo) => {
                digest.update(b"\0github\0");
                digest.update(repo.id.to_le_bytes());
                digest.update(&repo.branch);
            }
        }
        hex::encode(digest.finalize())
    }

    fn authenticate(&self, request: Request<Body>, url: &Url) -> Result<Request<Body>> {
        Ok(match &self.backend {
            Backend::WebDav(Some(value)) => request.header("authorization", value.clone()),
            Backend::WebDav(None) => request,
            Backend::S3(bucket) => bucket.sign(request, url)?,
            Backend::Azure(container) => container.sign(request, url)?,
            Backend::Github(repo) => repo.authenticate(request),
        })
    }

    pub(crate) fn read(&self) -> Result<Option<Document>> {
        self.read_at(&self.url)
    }

    fn read_at(&self, url: &Url) -> Result<Option<Document>> {
        let mut request = Request::new(Method::GET, "/")
            .header("accept-encoding", "identity")
            .header("cache-control", "no-cache");
        if let Backend::Github(repo) = &self.backend {
            let query = form::serialize([("ref", repo.branch.as_str())]);
            request.uri = format!("{}?{query}", url.path()).parse()?;
            request = request.header("accept", "application/vnd.github.raw+json");
        }
        let response = self
            .client
            .execute(url.as_str(), self.authenticate(request, url)?)
            .context("could not read the remote backup")?;
        check_limit(&response)?;
        match response.status {
            StatusCode::NOT_FOUND => Ok(None),
            StatusCode::OK => self.document(response).map(Some),
            status => anyhow::bail!("reading the backup returned HTTP {}", status.as_u16()),
        }
    }

    fn document(&self, response: Response<Body>) -> Result<Document> {
        let mut etags = response.headers.get_all("etag");
        let etag = etags
            .next()
            .filter(|_| etags.next().is_none())
            .and_then(|value| value.to_str().ok())
            .filter(|tag| {
                tag.strip_prefix('"')
                    .and_then(|tag| tag.strip_suffix('"'))
                    .is_some_and(|tag| {
                        tag.bytes()
                            .all(|byte| byte == b'!' || (b'#'..=b'~').contains(&byte))
                    })
            })
            .map(str::to_owned);
        let content = response
            .body
            .collect_limited(MAX_BACKUP)
            .context("could not download the backup within its size limit")?
            .into_vec();
        let version = if matches!(self.backend, Backend::Github(_)) {
            Some(github::blob_id(&content))
        } else {
            etag
        };
        Ok(Document { version, content })
    }

    pub(crate) fn write(&self, previous: Option<&Document>, bytes: &[u8]) -> Result<()> {
        self.write_while(previous, bytes, None)
    }

    pub(crate) fn write_while(
        &self,
        previous: Option<&Document>,
        bytes: &[u8],
        active: Option<&dyn Fn() -> bool>,
    ) -> Result<()> {
        self.write_at(&self.url, previous, bytes, active).map(drop)
    }

    fn write_at(
        &self,
        url: &Url,
        previous: Option<&Document>,
        bytes: &[u8],
        active: Option<&dyn Fn() -> bool>,
    ) -> Result<Option<String>> {
        ensure!(
            bytes.len() <= MAX_BACKUP,
            "encrypted backup exceeds its size limit"
        );
        let response = if let Backend::Github(repo) = &self.backend {
            repo.write(url, previous, bytes, active)?
        } else {
            let request = Request::<Body>::new(Method::PUT, "/");
            let request = match previous {
                Some(previous) => {
                    let tag = previous
                        .version
                        .as_deref()
                        .context("updating a backup requires a strong ETag")?;
                    request.header("if-match", HeaderValue::from_bytes(tag.as_bytes())?)
                }
                None => request.header("if-none-match", "*"),
            };
            // Azure Shared Key covers both the content type and the condition.
            let request = request
                .header("content-type", "application/octet-stream")
                .header("content-length", bytes.len().to_string())
                .with_body(Body::from(bytes.to_vec()));
            let request = self.authenticate(request, url)?;
            ensure!(active.is_none_or(|check| check()), "sync cancelled");
            self.client
                .execute(url.as_str(), request)
                .context("could not write the remote backup")?
        };
        check_limit(&response)?;
        let status = response.status;
        drop(response);
        ensure!(
            !matches!(
                status,
                StatusCode::PRECONDITION_FAILED | StatusCode::CONFLICT
            ),
            Changed
        );
        ensure!(
            status.is_success(),
            "writing the backup returned HTTP {}",
            status.as_u16()
        );
        let stored = self
            .read_at(url)?
            .context("the server did not return the backup after writing it")?;
        ensure!(
            stored.content == bytes,
            "the server returned different bytes after writing, preview the sync again"
        );
        Ok(stored.version)
    }
}
