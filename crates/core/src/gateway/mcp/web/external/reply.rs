use super::{Query, Service, Source, field, list};
use anyhow::{Context, Result, ensure};
use nextjson::Value;

// Check the rendered fields, after JSON and HTML decoding. Search services
// can echo a previous key in an escaped link, including a nested redirect.
pub(in crate::gateway) fn echoes(text: &str, keys: &[String]) -> bool {
    use std::borrow::Cow;
    if keys.iter().all(String::is_empty) {
        return false;
    }
    let contains = |bytes: &[u8]| {
        keys.iter()
            .any(|key| !key.is_empty() && memchr::memmem::find(bytes, key.as_bytes()).is_some())
    };
    let raw = text.as_bytes();
    if contains(raw) {
        return true;
    }
    let Cow::Owned(decoded) = Cow::from(percent_encoding::percent_decode(raw)) else {
        return false;
    };
    if contains(&decoded) {
        return true;
    }
    let nested: Cow<'_, [u8]> = percent_encoding::percent_decode(&decoded).into();
    matches!(nested, Cow::Owned(ref bytes) if contains(bytes))
}

// Some search APIs report failures inside a successful HTTP response.
// Never pass vendor-supplied messages (which can repeat the key) through.
pub(super) fn refusal(service: Service, value: &Value) -> Result<Option<u16>> {
    ensure!(
        value.get("error").is_none_or(Value::is_null)
            && value.get("success").and_then(Value::as_bool) != Some(false),
        "Search provider returned an error"
    );
    let status = match service {
        Service::Volcengine => {
            let Some(error) = value
                .pointer("/ResponseMetadata/Error")
                .filter(|e| !e.is_null())
            else {
                return Ok(None);
            };
            let code = error
                .get("CodeN")
                .and_then(Value::as_i64)
                .filter(|&n| n != 0)
                .or_else(|| field(error, "Code").parse().ok());
            match code {
                Some(10401 | 10403 | 10409) => 403,
                Some(10406 | 10408 | 10410 | 10412) => 402,
                Some(700429) => 429,
                _ => anyhow::bail!("Doubao Search failed"),
            }
        }
        Service::Wsa => {
            let Some(error) = value.pointer("/Response/Error").filter(|e| !e.is_null()) else {
                return Ok(None);
            };
            match field(error, "Code").split('.').next() {
                Some("AuthFailure" | "UnauthorizedOperation" | "ResourceNotFound") => 403,
                Some("ResourceUnavailable" | "LimitExceeded" | "ResourceInsufficient") => 402,
                Some("RequestLimitExceeded") => 429,
                _ => anyhow::bail!("Yuanbao Search failed"),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(status))
}

fn first<'a>(v: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .map(|k| field(v, k).trim())
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

// Strip search-result emphasis and decode character references. Limit the
// tokenizer input independently of the provider's requested snippet length.
fn plain(text: &str, limit: usize) -> String {
    let text = &text[..text.floor_char_boundary(text.len().min(16384))];
    let mut output = String::new();
    if text.contains(['<', '&']) {
        for token in html5gum::Tokenizer::new(text).flatten() {
            if let html5gum::Token::String(s) = token {
                output.push_str(&String::from_utf8_lossy(&s));
            }
        }
    } else {
        output.push_str(text);
    }
    output
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}

fn source(service: Service, q: &Query, v: &Value) -> Option<Source> {
    let url = match service {
        Service::Brave if q.images => v.pointer("/properties/url").and_then(Value::as_str)?,
        Service::Searxng if q.images => field(v, "img_src"),
        Service::Firecrawl if q.images => field(v, "imageUrl"),
        _ => v
            .as_str()
            .unwrap_or_else(|| first(v, &["url", "Url", "URL"])),
    };
    if url.is_empty() || url.len() > 8192 {
        return None;
    }
    let title = plain(first(v, &["title", "Title"]), 512);
    let mut snippet = if service == Service::You {
        let mut text = String::new();
        for s in list(v, "/snippets").iter().filter_map(Value::as_str) {
            if text.len() >= 16384 {
                break;
            }
            text.extend(s.chars().take(16384 - text.len()));
            text.push(' ');
        }
        plain(&text, 1500)
    } else if service == Service::Wsa {
        let passage = plain(first(v, &["passage", "Passage"]), 1500);
        if passage == title {
            String::new()
        } else {
            passage
        }
    } else {
        String::new()
    };
    if snippet.is_empty() {
        snippet = plain(
            first(
                v,
                &[
                    "content",
                    "Content",
                    "summary",
                    "Summary",
                    "text",
                    "description",
                    "markdown",
                    "snippet",
                    "Snippet",
                ],
            ),
            1500,
        );
    }
    let date = first(
        v,
        &[
            "date",
            "Date",
            "publishedTime",
            "PublishTime",
            "page_age",
            "publishedDate",
        ],
    );
    if !date.is_empty() && !date.starts_with("1970-01-01") {
        snippet = format!("{} {}", plain(date, 64), snippet);
    }
    Source::new(q, url, &title, &snippet)
}

fn plan_pages(q: &Query, pages: &[Value], out: &mut Vec<Source>) {
    for page in pages {
        let url = first(page, &["link", "url", "href"]);
        let title = plain(
            first(page, &["title", "name", "media", "website", "site_name"]),
            512,
        );
        let text = plain(
            first(page, &["content", "summary", "snippet", "description"]),
            1500,
        );
        let date = plain(first(page, &["publish_date", "date"]), 64);
        let snippet = if date.is_empty() {
            text
        } else {
            format!("{date} {text}")
        };
        if let Some(result) = Source::new(
            q,
            url,
            if title.is_empty() { url } else { &title },
            &snippet,
        ) && !out.iter().any(|p| p.same_page(&result))
        {
            out.push(result);
            if out.len() == q.count {
                break;
            }
        }
    }
}

pub(super) fn kimi(q: &Query, value: &Value) -> Result<Vec<Source>> {
    ensure!(
        value.get("error").is_none_or(Value::is_null),
        "Kimi Code search failed"
    );
    let pages = value
        .get("search_results")
        .and_then(Value::as_array)
        .context("Kimi Code returned no results list")?;
    let mut out = Vec::new();
    plan_pages(q, pages.as_slice(), &mut out);
    Ok(out)
}

pub(super) fn glm(q: &Query, result: &Value) -> Result<Vec<Source>> {
    ensure!(
        result
            .get("isError")
            .is_none_or(|v| v.as_bool() == Some(false)),
        "GLM search tool failed"
    );
    let mut out = Vec::new();
    let mut listed = false;
    for block in list(result, "/content") {
        if field(block, "type") != "text" {
            continue;
        }
        // The tool sometimes serializes its list again inside a JSON string.
        let Some(mut value) = crate::json::bounded_value(field(block, "text").as_bytes()) else {
            continue;
        };
        for _ in 0..2 {
            let Some(text) = value.as_str() else { break };
            let Some(decoded) = crate::json::bounded_value(text.as_bytes()) else {
                break;
            };
            value = decoded;
        }
        ensure!(
            value.get("error").is_none_or(Value::is_null),
            "GLM search tool failed"
        );
        let Some(pages) = value.as_array().or_else(|| {
            ["search_result", "results", "items", "data"]
                .iter()
                .find_map(|key| value.get(key)?.as_array())
        }) else {
            continue;
        };
        listed = true;
        plan_pages(q, pages.as_slice(), &mut out);
        if out.len() == q.count {
            break;
        }
    }
    ensure!(listed, "GLM search returned no results list");
    Ok(out)
}

pub(super) fn pages(service: Service, q: &Query, value: &Value) -> Result<Vec<Source>> {
    let path = match service {
        Service::Brave if !q.images => "/web/results",
        Service::Tavily if q.images => "/images",
        Service::Firecrawl if q.images => "/data/images",
        Service::Firecrawl if value.pointer("/data/web").is_some() => "/data/web",
        Service::Firecrawl | Service::Jina => "/data",
        Service::Volcengine => "/Result/WebResults",
        Service::Wsa => "/Response/Pages",
        Service::You if value.pointer("/results/web").is_some() => "/results/web",
        Service::You => "/results/news",
        _ => "/results",
    };
    let pages = value
        .pointer(path)
        .and_then(Value::as_array)
        .context("Search API returned no results list")?;
    let news = if path == "/results/web" {
        list(value, "/results/news")
    } else {
        &[]
    };
    let mut out = Vec::<Source>::new();
    for entry in pages.iter().chain(news) {
        let parsed;
        let page = if service == Service::Wsa {
            let Some(v) = entry
                .as_str()
                .and_then(|s| crate::json::bounded_value(s.as_bytes()))
            else {
                continue;
            };
            parsed = v;
            &parsed
        } else {
            entry
        };
        if let Some(result) = source(service, q, page)
            && !out.iter().any(|p| p.same_page(&result))
        {
            out.push(result);
            if out.len() == q.count {
                break;
            }
        }
    }
    Ok(out)
}
