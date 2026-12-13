use anyhow::{Context, Result, ensure};
use nextjson::Value;
use url::{Host, Url};

#[derive(Clone)]
pub(super) struct Query {
    pub text: String,
    pub count: usize,
    pub allowed: Vec<String>,
    pub blocked: Vec<String>,
    pub days: Option<usize>,
    pub images: bool,
    pub size: &'static str,
    pub response_length: Option<&'static str>,
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.trim().parse().ok())
        .filter(|n| n.is_finite())
}

fn sites(value: Option<&Value>) -> Result<Vec<String>> {
    let Some(value) = value else {
        return Ok(vec![]);
    };
    let entries = value.as_array().context("Expected an array of domains")?;
    ensure!(entries.len() <= 20, "At most 20 domains per filter");
    let mut sites = Vec::new();
    for item in entries {
        let raw = item.as_str().context("Expected a domain name")?.trim();
        ensure!(raw.len() <= 2048, "Invalid domain name");
        let url = if raw.contains("://") {
            Url::parse(raw)
        } else {
            Url::parse(&format!("https://{raw}"))
        };
        let url = url.ok().context("Invalid domain name")?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.username().is_empty()
                && url.password().is_none(),
            "Invalid domain name"
        );
        let Some(Host::Domain(host)) = url.host() else {
            anyhow::bail!("Expected a domain name")
        };
        let host = host.trim_end_matches('.');
        ensure!(
            host.len() <= 253
                && host.split('.').all(|s| !s.is_empty()
                    && s.len() <= 63
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')),
            "Invalid domain name"
        );
        if !sites.iter().any(|s| s == host) {
            sites.push(host.to_owned());
        }
    }
    Ok(sites)
}

impl Query {
    pub(super) fn codex(entry: &Value, images: bool, count: u8) -> Result<Option<Self>> {
        let text = entry
            .get("q")
            .and_then(Value::as_str)
            .context("Expected a search query")?;
        ensure!(text.len() <= 65536, "Expected a query up to 64 KiB");
        let text = text.trim();
        let days = match entry.get("recency").filter(|v| !v.is_null()) {
            None => None,
            Some(value) => {
                let n = crate::json::unsigned(value)
                    .context("Expected a non-negative recency in days")?;
                (n > 0).then_some(n.min(3650) as usize)
            }
        };
        if text.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            text: text.to_owned(),
            count: count.into(),
            images,
            allowed: sites(entry.get("domains").filter(|v| !v.is_null()))?,
            blocked: Vec::new(),
            days,
            size: "medium",
            response_length: None,
        }))
    }

    pub fn parse(args: &Value, default: u8) -> Result<Self> {
        let text = args
            .get("query")
            .and_then(Value::as_str)
            .filter(|s| s.len() <= 65536)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .context("Expected a query up to 64 KiB")?;
        let mut query = Self::scope(args, default)?;
        query.text = text.to_owned();
        Ok(query)
    }

    // Hosted functions supply only the query text. The caller controls the
    // source filters and result settings for the entire conversation.
    pub(super) fn scope(args: &Value, default: u8) -> Result<Self> {
        let count = args
            .get("count")
            .and_then(number)
            .unwrap_or(default as f64)
            .clamp(1., 20.) as usize;
        let days = args
            .get("recency_days")
            .and_then(number)
            .filter(|n| *n >= 1.)
            .map(|n| n.min(3650.) as usize);
        let images = match args.get("images") {
            None => false,
            Some(v) => v.as_bool().context("Expected a boolean for images")?,
        };
        let size = match args
            .get("search_context_size")
            .and_then(Value::as_str)
            .map(str::trim)
        {
            Some(s) if s.eq_ignore_ascii_case("low") => "low",
            Some(s) if s.eq_ignore_ascii_case("high") => "high",
            _ => "medium",
        };
        Ok(Self {
            text: String::new(),
            count,
            allowed: sites(args.get("allowed_domains"))?,
            blocked: sites(args.get("blocked_domains"))?,
            days,
            images,
            size,
            response_length: None,
        })
    }

    pub fn scoped(&self) -> String {
        let mut text = self.text.clone();
        if !self.allowed.is_empty() {
            text.push_str(" (site:");
            text.push_str(&self.allowed.join(" OR site:"));
            text.push(')');
        }
        for site in &self.blocked {
            text.push_str(" -site:");
            text.push_str(site);
        }
        text
    }

    pub fn accepts(&self, url: &Url) -> bool {
        let Some(host) = url.host_str() else {
            return false;
        };
        let host = host.trim_end_matches('.');
        let matches = |site: &String| {
            host == site || host.strip_suffix(site).is_some_and(|p| p.ends_with('.'))
        };
        (self.allowed.is_empty() || self.allowed.iter().any(matches))
            && !self.blocked.iter().any(matches)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;
    #[test]
    fn query_limits_include_padding_and_count_utf8_bytes() {
        let exact = "界".repeat(21845) + " ";
        for (text, accepted) in [(&exact, true), (&format!(" {exact}"), false)] {
            let entry = json!({"q":text, "query":text});
            assert_eq!(Query::codex(&entry, false, 6).is_ok(), accepted);
            assert_eq!(Query::parse(&entry, 6).is_ok(), accepted);
        }
    }
    #[test]
    fn query_scope_matches_domains_at_label_boundaries() -> Result<()> {
        let q = Query::parse(
            &json!({"query":" manuals ","count":"2.9","allowed_domains":["https://Example.org/docs","example.net"],"blocked_domains":["old.example.org"],"recency_days":"9000"}),
            6,
        )?;
        assert_eq!(
            q.scoped(),
            "manuals (site:example.org OR site:example.net) -site:old.example.org"
        );
        assert_eq!((q.count, q.days), (2, Some(3650)));
        assert!(q.accepts(&Url::parse("https://docs.example.org/")?));
        for host in [
            "badexample.org",
            "old.example.org",
            "www.old.example.org",
            "example.org.evil.test",
        ] {
            assert!(!q.accepts(&Url::parse(&format!("https://{host}/"))?));
        }
        for (count, expected) in [("-1", 1), ("22", 20), ("nan", 6), ("1e2", 20)] {
            assert_eq!(
                Query::parse(&json!({"query":"q","count":count}), 6)?.count,
                expected
            );
        }
        Ok(())
    }
}
