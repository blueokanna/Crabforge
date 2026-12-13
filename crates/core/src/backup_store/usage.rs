//! Only construct object URLs from validated device IDs and calendar dates.
//! WebDAV hrefs and S3 keys are untrusted directory entries, never targets.
use super::{Backend, Changed, Document, Store, check_limit};
use anyhow::{Context, Result, bail, ensure};
use courierust::{
    courierust_body::Body,
    courierust_client::{Client, ClientConfig},
    courierust_http::{HeaderValue, Method, Request, Response, StatusCode},
};
use jiff::civil::Date;
use percent_encoding::{percent_decode_str, utf8_percent_encode};
use std::collections::{BTreeMap, BTreeSet};
use url::Url;
use xml::reader::{ParserConfig, XmlEvent};

const LIST_LIMIT: usize = 8 * 1024 * 1024;
const MAX_FILES: usize = 4096;

#[derive(Clone, Ord, PartialOrd, Eq, PartialEq)]
pub(crate) struct Object {
    pub device: String,
    pub date: Option<Date>,
}

impl Object {
    pub fn parse(name: &str) -> Option<Self> {
        let (device, date) = if let Some(device) = name.strip_suffix(".magpie-quotas") {
            (device, None)
        } else {
            let (device, date) = name.strip_suffix(".magpie-usage")?.split_once('-')?;
            let parsed = date.parse::<Date>().ok()?;
            if date.len() != 10 || parsed.to_string() != date {
                return None;
            }
            (device, Some(parsed))
        };
        if !(8..=64).contains(&device.len())
            || !device
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return None;
        }
        Some(Self {
            device: device.to_owned(),
            date,
        })
    }

    pub fn name(&self) -> String {
        match self.date {
            Some(date) => format!("{}-{date}.magpie-usage", self.device),
            None => format!("{}.magpie-quotas", self.device),
        }
    }
}

pub(crate) struct Files<'a> {
    store: &'a Store,
    folder: Url,
    active: Option<&'a dyn Fn() -> bool>,
}

impl<'a> Files<'a> {
    pub fn new(store: &'a Store, active: Option<&'a dyn Fn() -> bool>) -> Result<Self> {
        ensure!(
            matches!(store.backend, Backend::WebDav(_) | Backend::S3(_)),
            "usage sync requires WebDAV or S3"
        );
        let mut folder = store.url.join("./")?;
        let parent = match &store.backend {
            Backend::S3(bucket) => folder
                .path()
                .strip_prefix(bucket.root.path())
                .context("invalid S3 usage prefix")?,
            _ => folder.path(),
        };
        if parent.trim_end_matches('/').rsplit('/').next() != Some("magpie") {
            folder = folder.join("magpie/")?;
        }
        Ok(Self {
            store,
            folder: folder.join("usage/")?,
            active,
        })
    }

    fn check(&self) -> Result<()> {
        ensure!(self.active.is_none_or(|check| check()), "sync cancelled");
        Ok(())
    }

    fn dav(&self, client: &Client, method: &str, url: &Url) -> Result<Response<Body>> {
        self.check()?;
        let mut request = Request::new(Method::from_bytes(method.as_bytes())?, "/")
            .header("accept-encoding", "identity");
        if method == "PROPFIND" {
            request = request.header("depth", "1");
        }
        let response = client
            .execute(url.as_str(), self.store.authenticate(request, url)?)
            .context("usage collection request failed")?;
        check_limit(&response)?;
        Ok(response)
    }

    pub fn create(&self) -> Result<()> {
        if matches!(self.store.backend, Backend::WebDav(_)) {
            for url in [self.folder.join("../")?, self.folder.clone()] {
                let response = self.dav(&self.store.client, "MKCOL", &url)?;
                ensure!(
                    response.status.is_success()
                        || response.status == StatusCode::METHOD_NOT_ALLOWED,
                    "could not create usage folder, HTTP {}",
                    response.status.as_u16()
                );
            }
        }
        Ok(())
    }

    pub fn list(&self) -> Result<Option<BTreeMap<Object, String>>> {
        let mut entries = BTreeMap::new();
        let mut remaining = LIST_LIMIT;
        let mut tokens = BTreeSet::new();
        let mut token = String::new();
        for _ in 0..64 {
            self.check()?;
            // HTTP/1 buffers the whole page before execute returns.
            let client = Client::with_config(ClientConfig {
                max_body: remaining,
                ..self.store.client.config().clone()
            });
            let (response, prefix) = if let Backend::S3(bucket) = &self.store.backend {
                let mut url = bucket.root.clone();
                let prefix = percent_decode_str(
                    self.folder
                        .path()
                        .strip_prefix(url.path())
                        .context("invalid S3 usage path")?,
                )
                .decode_utf8()?;
                let encode = |s: &str| utf8_percent_encode(s, crate::aws::ENCODE).to_string();
                let mut query = String::new();
                if !token.is_empty() {
                    query.push_str(&format!("continuation-token={}&", encode(&token)));
                }
                query.push_str(&format!("list-type=2&prefix={}", encode(&prefix)));
                url.set_query(Some(&query));
                let request = Request::new(Method::GET, "/").header("accept-encoding", "identity");
                let response = client
                    .execute(url.as_str(), bucket.sign(request, &url)?)
                    .context("could not list S3 usage objects")?;
                check_limit(&response)?;
                ensure!(
                    response.status == StatusCode::OK,
                    "listing usage returned HTTP {}",
                    response.status.as_u16()
                );
                (response, Some(prefix))
            } else {
                let response = self.dav(&client, "PROPFIND", &self.folder)?;
                if matches!(
                    response.status,
                    StatusCode::NOT_FOUND | StatusCode::CONFLICT | StatusCode::GONE
                ) {
                    return Ok(None);
                }
                ensure!(
                    response.status.as_u16() == 207,
                    "listing usage returned HTTP {}",
                    response.status.as_u16()
                );
                (response, None)
            };
            let body = response.body.collect_limited(remaining)?;
            remaining = remaining
                .checked_sub(body.len())
                .context("usage listing too large")?;
            let Some(next) = listing(&body, &self.folder, prefix.as_deref(), &mut entries)? else {
                return Ok(Some(entries));
            };
            ensure!(
                !next.is_empty() && tokens.insert(next.clone()),
                "invalid S3 continuation token"
            );
            token = next;
        }
        bail!("incomplete S3 usage listing")
    }

    fn url(&self, day: &Object) -> Result<Url> {
        let name = day.name();
        ensure!(
            Object::parse(&name).as_ref() == Some(day),
            "invalid usage file name"
        );
        Ok(self.folder.join(&name)?)
    }

    pub fn read(&self, day: &Object) -> Result<Document> {
        self.check()?;
        self.store.read_at(&self.url(day)?)?.context(Changed)
    }

    pub fn write(
        &self,
        day: &Object,
        previous: Option<&Document>,
        bytes: &[u8],
    ) -> Result<Option<String>> {
        self.check()?;
        self.store
            .write_at(&self.url(day)?, previous, bytes, self.active)
    }

    pub fn remove(&self, day: &Object, previous: &Document) -> Result<()> {
        self.check()?;
        let url = self.url(day)?;
        let tag = previous
            .version
            .as_deref()
            .context("removing usage requires a strong ETag")?;
        let request = Request::new(Method::DELETE, "/")
            .header("if-match", HeaderValue::from_bytes(tag.as_bytes())?);
        let response = self
            .store
            .client
            .execute(url.as_str(), self.store.authenticate(request, &url)?)
            .context("could not remove expired usage")?;
        check_limit(&response)?;
        ensure!(response.status != StatusCode::PRECONDITION_FAILED, Changed);
        ensure!(
            response.status.is_success() || response.status == StatusCode::NOT_FOUND,
            "removing usage returned HTTP {}",
            response.status.as_u16()
        );
        Ok(())
    }
}

fn listing(
    bytes: &[u8],
    folder: &Url,
    prefix: Option<&str>,
    out: &mut BTreeMap<Object, String>,
) -> Result<Option<String>> {
    let (root, item, key, etag) = if prefix.is_some() {
        ("ListBucketResult", "Contents", "Key", "ETag")
    } else {
        ("multistatus", "response", "href", "getetag")
    };
    let mut config = ParserConfig::new();
    config.max_entity_expansion_depth = 0;
    config.max_entity_expansion_length = 0;
    config.max_attributes = 64;
    config.max_attribute_length = 8192;
    config.max_data_length = 16384;
    config.max_name_length = 256;
    config.allow_multiple_root_elements = false;
    let mut stack = Vec::new();
    let (mut entry, mut version, mut text, mut next) =
        (String::new(), String::new(), String::new(), String::new());
    let mut truncated = None;
    for event in config.create_reader(bytes) {
        match event.context("invalid usage directory XML")? {
            XmlEvent::StartElement { name, .. } => {
                ensure!(
                    stack.len() < 32 && (!stack.is_empty() || name.local_name == root),
                    "invalid usage listing"
                );
                stack.push(name.local_name);
                text.clear();
            }
            XmlEvent::Characters(value) | XmlEvent::CData(value) => {
                ensure!(
                    text.len() + value.len() <= 16384,
                    "usage listing entry too large"
                );
                text.push_str(&value);
            }
            XmlEvent::EndElement { name } => {
                let tag = name.local_name.as_str();
                if stack.get(1).is_some_and(|v| v == item) {
                    if tag == key && stack.len() == 3 {
                        ensure!(entry.is_empty(), "ambiguous usage file");
                        entry = std::mem::take(&mut text);
                    } else if tag == etag && !text.trim().is_empty() {
                        ensure!(
                            version.is_empty() && text.len() <= 512,
                            "invalid usage ETag"
                        );
                        version = text.trim().to_owned();
                    } else if stack.len() == 2 {
                        let file = if let Some(prefix) = prefix {
                            entry.strip_prefix(prefix).and_then(Object::parse)
                        } else {
                            folder
                                .join(&entry)
                                .ok()
                                .filter(|u| u.origin() == folder.origin())
                                .and_then(|u| {
                                    let name = u.path().strip_prefix(folder.path())?;
                                    Object::parse(&percent_decode_str(name).decode_utf8().ok()?)
                                })
                        };
                        if let Some(file) = file {
                            ensure!(
                                out.len() < MAX_FILES
                                    && out.insert(file, std::mem::take(&mut version)).is_none(),
                                "duplicate or excessive usage files"
                            );
                        }
                        entry.clear();
                        version.clear();
                    }
                } else if stack.len() == 2 && prefix.is_some() {
                    match tag {
                        "IsTruncated" => {
                            ensure!(truncated.is_none(), "ambiguous S3 listing");
                            truncated = Some(text.trim().parse::<bool>()?);
                        }
                        "NextContinuationToken" => {
                            ensure!(next.is_empty(), "ambiguous S3 listing");
                            next = std::mem::take(&mut text);
                        }
                        _ => (),
                    }
                }
                stack.pop();
                text.clear();
            }
            _ => (),
        }
    }
    if prefix.is_some() && truncated.context("incomplete S3 listing")? {
        return Ok(Some(next));
    }
    Ok(None)
}
