use super::{Backend, Document, Store, client, options, secret};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use courierust::{
    courierust_body::Body,
    courierust_client::{Client, ClientConfig},
    courierust_http::{HeaderValue, Method, Request, Response, StatusCode},
};
use nextjson::{Value, json};
use percent_encoding::percent_decode_str;
use ring::digest;
use std::{sync::mpsc, thread};
use url::Url;

const METADATA_LIMIT: usize = 256 * 1024;

pub(super) struct Repository {
    api: Url,
    client: Client,
    auth: HeaderValue,
    pub(super) id: u64,
    pub(super) branch: String,
    default_branch: String,
}

// GitHub's Contents API uses the Git blob ID, not the HTTP representation's
// ETag. Hashing the exact raw response also works for files larger than 1 MiB.
pub(super) fn blob_id(bytes: &[u8]) -> String {
    let mut hash = digest::Context::new(&digest::SHA1_FOR_LEGACY_USE_ONLY);
    hash.update(format!("blob {}\0", bytes.len()).as_bytes());
    hash.update(bytes);
    hex::encode(hash.finish())
}

fn metadata(client: &Client, api: &Url, auth: &HeaderValue) -> Result<(u64, String)> {
    let response = client
        .request(api.as_str(), Method::GET)
        .header("authorization", auth.clone())
        .header("accept", "application/vnd.github+json")
        .header("cache-control", "no-cache")
        .send()
        .context("could not check GitHub repository visibility")?;
    super::check_limit(&response)?;
    ensure!(
        response.status == StatusCode::OK,
        "checking the private repository returned HTTP {}",
        response.status.as_u16()
    );
    let bytes = response.body.collect_limited(METADATA_LIMIT)?;
    let repo = crate::json::unique_object(&bytes).context("invalid GitHub repository metadata")?;
    ensure!(
        repo.get("private").and_then(Value::as_bool) == Some(true)
            && repo.get("visibility").and_then(Value::as_str) == Some("private"),
        "GitHub sync requires a private repository"
    );
    let id = repo
        .get("id")
        .and_then(crate::json::unsigned)
        .context("missing GitHub repository ID")?;
    let branch = repo
        .get("default_branch")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .context("missing GitHub default branch")?;
    Ok((id, branch.into()))
}

impl Repository {
    pub(super) fn open(source: Url, token: &str, mut api: Url) -> Result<Store> {
        ensure!(
            source.port().is_none()
                && !token.is_empty()
                && token.bytes().all(|c| c.is_ascii_graphic()),
            "enter a GitHub repository token"
        );
        let owner = source.host_str().context("missing repository owner")?;
        let mut path = source.path_segments().context("invalid repository path")?;
        let name = path.next().context("missing repository name")?;
        ensure!(
            [owner, name].into_iter().all(|s| !s.is_empty()
                && s.len() <= 100
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))
                && path.clone().next().is_some(),
            "use github://owner/repository with an optional folder"
        );
        let mut options = options(&source)?;
        let selected = options.remove("branch");
        if let Some(branch) = &selected {
            ensure!(
                branch.len() <= 1024
                    && branch != "@"
                    && !branch.starts_with('-')
                    && !branch.ends_with('.')
                    && !branch.contains("..")
                    && !branch.contains("@{")
                    && !branch.contains([' ', '~', '^', ':', '?', '*', '[', '\\'])
                    && !branch.chars().any(char::is_control)
                    && branch
                        .split('/')
                        .all(|s| !s.is_empty() && !s.starts_with('.') && !s.ends_with(".lock")),
                "invalid GitHub branch"
            );
        }
        ensure!(options.is_empty(), "unsupported GitHub backup option");
        let downloads = client(&api, true)?;
        let client = Client::with_config(ClientConfig {
            max_body: METADATA_LIMIT,
            ..downloads.config().clone()
        });
        api.set_path(&format!("/repos/{owner}/{name}"));
        let mut url = api.clone();
        {
            let mut segments = url
                .path_segments_mut()
                .map_err(|_| anyhow::anyhow!("invalid GitHub path"))?;
            segments.push("contents");
            for part in path {
                let part = percent_decode_str(part).decode_utf8()?;
                ensure!(
                    !part.is_empty()
                        && !part.contains(['/', '\\'])
                        && !part.chars().any(char::is_control),
                    "invalid GitHub backup path"
                );
                segments.push(&part);
            }
        }
        let auth = secret(format!("Bearer {token}").into())?;
        let (id, default_branch) = metadata(&client, &api, &auth)?;
        let branch = selected.unwrap_or_else(|| default_branch.clone());
        if branch != default_branch {
            let mut check = api.clone();
            check
                .path_segments_mut()
                .map_err(|_| anyhow::anyhow!("invalid repository"))?
                .push("branches")
                .push(&branch);
            let response = client
                .request(check.as_str(), Method::GET)
                .header("authorization", auth.clone())
                .send()?;
            super::check_limit(&response)?;
            ensure!(
                response.status == StatusCode::OK,
                "the selected GitHub branch must already exist and be readable"
            );
        }
        Ok(Store {
            url,
            client: downloads,
            backend: Backend::Github(Self {
                api,
                client,
                auth,
                id,
                branch,
                default_branch,
            }),
        })
    }

    pub(super) fn authenticate(&self, request: Request<Body>) -> Request<Body> {
        request.header("authorization", self.auth.clone())
    }

    pub(super) fn write(
        &self,
        url: &Url,
        previous: Option<&Document>,
        bytes: &[u8],
        active: Option<&dyn Fn() -> bool>,
    ) -> Result<Response<Body>> {
        let (id, default_branch) = metadata(&self.client, &self.api, &self.auth)?;
        ensure!(
            id == self.id && default_branch == self.default_branch,
            "the repository changed, preview the sync again"
        );
        let mut fields = nextjson::Map::new();
        fields.insert("message".into(), json!("Update encrypted Crabforge backup"));
        if self.branch != self.default_branch || previous.is_some() {
            fields.insert("branch".into(), json!(self.branch));
        }
        if let Some(doc) = previous {
            fields.insert(
                "sha".into(),
                json!(doc.version.as_deref().context("missing GitHub blob ID")?),
            );
        }
        // Stream the Base64 field to avoid retaining another full copy of the backup.
        let mut prefix = Value::Object(fields).to_string();
        prefix.pop();
        prefix.push_str(",\"content\":\"");
        let length = prefix.len() + bytes.len().div_ceil(3) * 4 + 2;
        let request = self
            .client
            .request(url.as_str(), Method::PUT)
            .header("authorization", self.auth.clone())
            .header("content-type", "application/json")
            .header("content-length", length.to_string());
        ensure!(active.is_none_or(|check| check()), "sync cancelled");
        if self.client.config().http2 {
            thread::scope(|scope| {
                let (tx, rx) = mpsc::sync_channel(4);
                scope.spawn(move || {
                    if tx.send(Ok(prefix.into())).is_err() {
                        return;
                    }
                    for chunk in bytes.chunks(3 * 4096) {
                        if tx.send(Ok(STANDARD.encode(chunk).into())).is_err() {
                            return;
                        }
                    }
                    let _ = tx.send(Ok("\"}".into()));
                });
                request.body(Body::Channel(rx)).send()
            })
        } else {
            // The loopback HTTP/1 transport requires a materialized body.
            prefix.reserve(length - prefix.len());
            STANDARD.encode_string(bytes, &mut prefix);
            prefix.push_str("\"}");
            request.body(prefix).send()
        }
        .context("could not commit the encrypted GitHub backup")
    }
}
