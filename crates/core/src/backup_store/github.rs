use super::{Backend, Document, Store, client, options, secret};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use http::{HeaderValue, Response, StatusCode, header};
use nextjson::{Value, json};
use percent_encoding::percent_decode_str;
use ring::digest;
use std::io::{self, Read};
use ureq::{Agent, Body, RequestBuilder, SendBody, typestate::WithBody};
use url::Url;

pub(super) struct Repository {
    api: Url,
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

fn metadata(client: &Agent, api: &Url, auth: &HeaderValue) -> Result<(u64, String)> {
    let mut response = client
        .get(api.as_str())
        .header(header::AUTHORIZATION, auth.clone())
        .header(header::ACCEPT, "application/vnd.github+json")
        .header(header::CACHE_CONTROL, "no-cache")
        .call()
        .context("could not check GitHub repository visibility")?;
    super::check_limit(&response)?;
    ensure!(
        response.status() == StatusCode::OK,
        "checking the private repository returned HTTP {}",
        response.status().as_u16()
    );
    let bytes = response
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_vec()?;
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
        let client = client(&api)?;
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
                .get(check.as_str())
                .header(header::AUTHORIZATION, auth.clone())
                .call()?;
            super::check_limit(&response)?;
            ensure!(
                response.status() == StatusCode::OK,
                "the selected GitHub branch must already exist and be readable"
            );
        }
        Ok(Store {
            url,
            client,
            backend: Backend::Github(Self {
                api,
                auth,
                id,
                branch,
                default_branch,
            }),
        })
    }

    pub(super) fn authenticate<T>(&self, request: RequestBuilder<T>) -> RequestBuilder<T> {
        request.header(header::AUTHORIZATION, self.auth.clone())
    }

    pub(super) fn write(
        &self,
        client: &Agent,
        request: RequestBuilder<WithBody>,
        previous: Option<&Document>,
        bytes: &[u8],
        active: Option<&dyn Fn() -> bool>,
    ) -> Result<Response<Body>> {
        let (id, default_branch) = metadata(client, &self.api, &self.auth)?;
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
        let mut body = prefix
            .as_bytes()
            .chain(Encoded {
                remaining: bytes,
                buffer: String::new(),
                offset: 0,
            })
            .chain(&b"\"}"[..]);
        ensure!(active.is_none_or(|check| check()), "sync cancelled");
        request
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::CONTENT_LENGTH, length)
            .send(SendBody::from_reader(&mut body))
            .context("could not commit the encrypted GitHub backup")
    }
}

struct Encoded<'a> {
    remaining: &'a [u8],
    buffer: String,
    offset: usize,
}

impl Read for Encoded<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.offset == self.buffer.len() && !self.remaining.is_empty() {
            let (chunk, tail) = self.remaining.split_at(self.remaining.len().min(3 * 4096));
            self.buffer.clear();
            STANDARD.encode_string(chunk, &mut self.buffer);
            self.offset = 0;
            self.remaining = tail;
        }
        let n = (&self.buffer.as_bytes()[self.offset..]).read(out)?;
        self.offset += n;
        Ok(n)
    }
}
