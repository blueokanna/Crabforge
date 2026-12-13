use super::provider::fetchable;
use crate::{
    gateway::{Gateway, session::Caller},
    upstream::ForwardClient,
};
use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use encoding_rs::{Encoding, UTF_8};
use http::{Request, header};
use http_body_util::{BodyExt, Limited};
use nextjson::Value;
use std::fmt::Write;
use tokio::sync::OwnedSemaphorePermit;
use tokio_util::sync::CancellationToken;
use url::{Host, Url};

mod markdown;
#[cfg(test)]
mod tests;

const MAX_BYTES: usize = 5 * 1024 * 1024;
const MAX_URL: usize = 8192;

pub(in crate::gateway) struct Page {
    pub url: Url,
    offset: usize,
    limit: usize,
    mask: bool,
}

fn public(mut url: Url, mask: bool) -> Result<Url> {
    url.set_fragment(None);
    ensure!(
        fetchable(&url) && url.as_str().len() <= MAX_URL,
        "Expected a public HTTP(S) URL without credentials"
    );
    let valid = match url.host() {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.');
            name.contains('.')
                && ![".localhost", ".local", ".internal", ".home.arpa", ".onion"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
        }
        Some(Host::Ipv4(ip)) => ForwardClient::public_ip(ip.into()),
        Some(Host::Ipv6(ip)) => ForwardClient::public_ip(ip.into()),
        None => false,
    };
    ensure!(valid, "Only public HTTP(S) addresses can be read");
    if mask {
        let decoded = percent_encoding::percent_decode_str(url.as_str()).decode_utf8_lossy();
        ensure!(
            !crate::redaction::contains_sensitive_text(&decoded),
            "A sensitive URL cannot be fetched with request redaction enabled"
        );
    }
    Ok(url)
}

struct Download {
    url: Url,
    mime: String,
    bytes: Bytes,
}

impl Page {
    pub(in crate::gateway) async fn check_addresses(&self) -> Result<()> {
        if let Some(Host::Domain(host)) = self.url.host() {
            let port = self
                .url
                .port_or_known_default()
                .context("Missing page port")?;
            let mut addrs = tokio::net::lookup_host((host, port)).await?.peekable();
            ensure!(
                addrs.peek().is_some() && addrs.all(|a| ForwardClient::public_ip(a.ip())),
                "Only public HTTP(S) addresses can be read"
            );
        }
        Ok(())
    }

    pub(in crate::gateway) fn provider_text(&self, title: &str, content: &str) -> Result<String> {
        ensure!(
            !content.trim().is_empty() && !content.contains('\0') && title.len() <= 8192,
            "Invalid page content"
        );
        let mut window = Window {
            offset: self.offset,
            limit: self.limit,
            ..Window::default()
        };
        window.push(content)?;
        window.finish(&self.url, title.trim())
    }

    pub fn parse(args: &Value, mask: bool) -> Result<Self> {
        let raw = args
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| s.len() <= MAX_URL)
            .context("Expected a URL up to 8192 bytes")?;
        let url = public(Url::parse(raw).ok().context("Invalid URL")?, mask)?;
        let integer = |name| {
            args.get(name)
                .map(|v| {
                    v.as_i64()
                        .context("Page offsets and sizes must be integers")
                })
                .transpose()
        };
        let offset = usize::try_from(integer("offset")?.unwrap_or_default())
            .ok()
            .context("Invalid page offset")?;
        let limit = integer("max_chars")?
            .filter(|n| *n > 0)
            .unwrap_or(20000)
            .min(100000) as usize;
        Ok(Self {
            url,
            offset,
            limit,
            mask,
        })
    }

    pub async fn read(
        self,
        gw: &Gateway,
        caller: &Caller<'_>,
        slot: OwnedSemaphorePermit,
        cancel: CancellationToken,
    ) -> Result<String> {
        let permit = gw
            .mcp
            .capacity
            .pages
            .clone()
            .try_acquire_owned()
            .context("Page reader busy")?;
        let client = gw.mcp.public_web.get_or_init(ForwardClient::public_web);
        let policy = caller.tool_policy.context("Missing web policy")?;
        let page = self
            .download(client, || policy.current(gw, &caller.access))
            .await?;
        tokio::task::spawn_blocking(move || {
            let _permits = (slot, permit);
            self.render(page, &cancel)
        })
        .await
        .context("Page processing interrupted")?
    }

    async fn download<F: Future<Output = bool>>(
        &self,
        client: &ForwardClient,
        current: impl Fn() -> F,
    ) -> Result<Download> {
        let mut url = self.url.clone();
        for _ in 0..10 {
            ensure!(current().await, "Web search unavailable");
            let request = Request::get(url.as_str())
                .header(
                    header::ACCEPT,
                    "text/html,application/xhtml+xml,text/plain;q=0.9,*/*;q=0.5",
                )
                .header(
                    header::USER_AGENT,
                    "Mozilla/5.0 (compatible; Crabforge web-fetch)",
                )
                .header(header::ACCEPT_ENCODING, "identity")
                .body(vec![])?;
            let response = client
                .send(request)
                .await
                .context("Cannot read public page")?;
            let status = response.status();
            let headers = response.headers();
            let get = |name| headers.get(name).and_then(|v| v.to_str().ok());
            if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
                let location = get(header::LOCATION)
                    .filter(|s| s.len() <= MAX_URL)
                    .context("Invalid page redirect")?;
                url = public(
                    url.join(location).ok().context("Invalid page redirect")?,
                    self.mask,
                )?;
                continue;
            }
            ensure!(
                status.is_success(),
                "Page request failed (HTTP {})",
                status.as_u16()
            );
            ensure!(
                headers
                    .get_all(header::CONTENT_ENCODING)
                    .iter()
                    .all(|v| v.as_bytes().eq_ignore_ascii_case(b"identity")),
                "Unsupported page encoding"
            );
            ensure!(
                get(header::CONTENT_LENGTH)
                    .is_none_or(|s| s.parse::<usize>().is_ok_and(|n| n <= MAX_BYTES)),
                "Page exceeds 5 MiB"
            );
            let mime = get(header::CONTENT_TYPE)
                .unwrap_or_default()
                .to_ascii_lowercase();
            let bytes = Limited::new(response.into_body(), MAX_BYTES)
                .collect()
                .await
                .map_err(|_| anyhow::anyhow!("Page incomplete or exceeds 5 MiB"))?
                .to_bytes();
            return Ok(Download { url, mime, bytes });
        }
        anyhow::bail!("Too many page redirects")
    }

    fn render(&self, page: Download, cancel: &CancellationToken) -> Result<String> {
        let Download { url, mime, bytes } = page;
        ensure!(!cancel.is_cancelled(), "Request cancelled");
        let mut parts = mime.split(';').map(str::trim);
        let kind = parts.next().unwrap_or_default();
        let html = matches!(kind, "text/html" | "application/xhtml+xml")
            || kind.is_empty() && {
                let head = bytes.trim_ascii_start();
                [
                    "<!doctype html",
                    "<html",
                    "<head",
                    "<body",
                    "<title",
                    "<p>",
                    "<div",
                ]
                .iter()
                .any(|s| {
                    head.get(..s.len())
                        .is_some_and(|b| b.eq_ignore_ascii_case(s.as_bytes()))
                })
            };
        ensure!(
            html || kind.is_empty()
                || kind.starts_with("text/")
                || matches!(
                    kind,
                    "application/json"
                        | "application/xml"
                        | "application/javascript"
                        | "application/x-ndjson"
                )
                || kind.ends_with("+json")
                || kind.ends_with("+xml"),
            "Web fetch accepts only text pages"
        );
        let charset = Encoding::for_bom(&bytes)
            .map(|(e, _)| e)
            .or_else(|| {
                parts.find_map(|p| {
                    let (name, v) = p.split_once('=')?;
                    if name.trim() != "charset" {
                        return None;
                    }
                    Encoding::for_label(v.trim().trim_matches(['\'', '"']).as_bytes())
                })
            })
            .or_else(|| html.then(|| markdown::charset(&bytes)).flatten())
            .unwrap_or(UTF_8);
        let (decoded, _, _) = charset.decode(&bytes);
        ensure!(!decoded.contains('\0'), "Page contains binary data");
        let mut window = Window {
            offset: self.offset,
            limit: self.limit,
            ..Window::default()
        };
        let title = if html {
            markdown::render(&decoded, &url, &mut window, cancel)?
        } else {
            window.push(&decoded)?;
            String::new()
        };
        window.finish(&url, &title)
    }
}

// Retain just the requested character window, including when short relative
// links expand to long absolute URLs. Bound work independently of the offset.
#[derive(Default)]
struct Window {
    text: String,
    total: usize,
    offset: usize,
    limit: usize,
}

impl Window {
    fn push(&mut self, s: &str) -> Result<()> {
        let n = s.chars().count();
        let start = self.offset.saturating_sub(self.total);
        let end = self
            .offset
            .saturating_add(self.limit)
            .saturating_sub(self.total);
        self.total += n;
        ensure!(
            self.total <= 4 * MAX_BYTES,
            "Page expands beyond the text limit"
        );
        if start < n && end > 0 {
            if start == 0 && end >= n {
                self.text.push_str(s);
            } else {
                self.text.extend(s.chars().skip(start).take(end - start));
            }
        }
        Ok(())
    }

    fn finish(self, url: &Url, title: &str) -> Result<String> {
        let mut result = format!("URL: {url}\n");
        if !title.is_empty() {
            writeln!(result, "Title: {title}")?;
        }
        result.push('\n');
        if self.total == 0 {
            result.push_str("(the page has no text)");
        } else if self.offset >= self.total {
            write!(
                result,
                "(the page has {} characters, none from offset {})",
                self.total, self.offset
            )?;
        } else {
            result.push_str(&self.text);
            let end = self.offset + self.limit;
            if end < self.total {
                write!(
                    result,
                    "\n\n[{} more characters: call web_fetch with offset={end} to read on]",
                    self.total - end
                )?;
            }
        }
        Ok(result)
    }
}
