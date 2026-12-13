//! Read-only local reports. Several keys can belong to the same Tavily
//! account, so account allowances must never be summed across credentials.
use super::{ForwardClient, Report, TIMEOUT, Url, Value, Window, fetch};
use crate::config::{self, Config, SearchService};
use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, stream};
use tokio::sync::Semaphore;

pub(super) const ID: &str = "search:tavily";

fn selected(cfg: &Config) -> bool {
    if cfg.web_search == "off"
        || cfg
            .search_apis
            .get("tavily")
            .is_some_and(|api| api.disabled)
    {
        return false;
    }
    let plan = if matches!(cfg.web_search.as_str(), "" | "auto")
        || config::named_searcher(&cfg.web_search)
    {
        &cfg.search_api_plan
    } else {
        &cfg.web_search
    };
    plan.split(['+', ',']).any(|name| name.trim() == "tavily")
}

pub(super) fn available(cfg: &Config) -> bool {
    selected(cfg) && SearchService::Tavily.keys().is_some()
}

pub(super) async fn report(cfg: &Config, client: &ForwardClient) -> Result<Report> {
    ensure!(
        selected(cfg),
        "Tavily search is not enabled in the active search plan"
    );
    let keys = SearchService::Tavily
        .keys()
        .context("Tavily search credentials unavailable")?;
    read(client, &Url::parse("https://api.tavily.com/usage")?, &keys).await
}

async fn read(client: &ForwardClient, url: &Url, keys: &[String]) -> Result<Report> {
    static SLOTS: Semaphore = Semaphore::const_new(4);
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    let mut reports = stream::iter(0..keys.len())
        .map(|index| async move {
            let _permit = SLOTS.acquire().await.ok()?;
            let value = fetch(client, url, &keys[index], true).await.ok()?;
            Some((index, windows(&value, index)))
        })
        .buffer_unordered(4);
    let mut by_key = (0..keys.len()).map(|_| Vec::new()).collect::<Vec<_>>();
    while let Ok(Some(result)) = tokio::time::timeout_at(deadline, reports.next()).await {
        if let Some((index, values)) = result {
            by_key[index] = values;
        }
    }
    ensure!(
        by_key.iter().any(|windows| !windows.is_empty()),
        "Tavily usage unavailable"
    );
    for (index, values) in by_key.iter_mut().enumerate() {
        if values.is_empty() {
            values.push(Window {
                used_percent: None,
                ..Window::percent(format!("API #{} · Unavailable", index + 1), 0.0, 0, None)
            });
        }
    }
    Ok(Report {
        provider: ID.into(),
        plan: None,
        windows: by_key.into_iter().flatten().collect(),
        api_available: None,
    })
}

fn windows(value: &Value, index: usize) -> Vec<Window> {
    if value.get("error").is_some_and(|e| !e.is_null()) {
        return Vec::new();
    }
    // Read only integer counters. A null key limit means unlimited. A zero
    // cap is distinct from an absent cap, and neither gives a percentage.
    let count = |path: &str| {
        value
            .pointer(path)
            .and_then(crate::json::unsigned)
            .filter(|n| *n < (1 << 53))
            .map(|n| n as f64)
    };
    [
        ("Allowance", "/key/usage", "/key/limit"),
        (
            "Monthly credits",
            "/account/plan_usage",
            "/account/plan_limit",
        ),
        (
            "Extra usage",
            "/account/paygo_usage",
            "/account/paygo_limit",
        ),
    ]
    .into_iter()
    .filter_map(|(label, used, limit)| {
        let used = count(used)?;
        let limit = count(limit);
        Some(Window {
            used_percent: limit
                .filter(|&n| n > 0.0)
                .map(|n| (100.0 * used / n).min(100.0)),
            used: Some(used),
            limit,
            unit: Some("credits".into()),
            ..Window::percent(format!("API #{} · {label}", index + 1), 0.0, 0, None)
        })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabforge_test_support::server::{Incoming, Router, any, serve};

    #[test]
    fn only_the_active_search_plan_enables_usage() -> Result<()> {
        let mut cfg = Config {
            web_search: "provider:tavily".into(),
            ..Config::default()
        };
        assert!(!selected(&cfg));
        cfg.search_api_plan = "brave+exa, tavily".into();
        assert!(selected(&cfg));
        cfg.web_search = "brave".into();
        assert!(!selected(&cfg));
        cfg.web_search = "off".into();
        assert!(!selected(&cfg));
        cfg.web_search = "tavily+exa".into();
        assert!(selected(&cfg));
        cfg.set_search_api("tavily=off")?;
        assert!(!selected(&cfg));
        Ok(())
    }

    #[tokio::test]
    async fn key_reports_preserve_order_and_partial_failures_without_echoing_credentials()
    -> Result<()> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let url = Url::parse(&format!("http://{}/usage", listener.local_addr()?))?;
        let router = Router::new().route("/usage", any(|req: Incoming| async move {
            assert!(req.uri.query().is_none() && req.body.is_empty());
            match req.headers.get("authorization").unwrap().to_str().unwrap() {
                "Bearer first-secret" => r#"{"key":{"usage":9,"limit":null},"account":{"current_plan":"first-secret","plan_usage":4,"plan_limit":20,"paygo_usage":0,"paygo_limit":0}}"#,
                "Bearer second-secret" => r#"{"key":{"usage":5,"usage":6},"error":"second-secret"}"#,
                "Bearer third-secret" => r#"{"key":{"usage":12,"limit":10},"account":{"plan_usage":-2,"paygo_usage":0.5}}"#,
                _ => panic!("unexpected credential"),
            }
        }));
        let server = tokio::spawn(serve(listener, router));
        let keys = ["first-secret", "second-secret", "third-secret"].map(str::to_owned);
        let report = read(&ForwardClient::new(), &url, &keys).await?;
        server.abort();
        let rows = &report.windows;
        assert_eq!(rows.len(), 5);
        assert_eq!(
            (rows[0].used, rows[0].limit, rows[0].used_percent),
            (Some(9.0), None, None)
        );
        assert_eq!(rows[1].used_percent, Some(20.0));
        assert_eq!((rows[2].limit, rows[2].used_percent), (Some(0.0), None));
        assert_eq!(rows[3].name, "API #2 · Unavailable");
        assert_eq!(
            (rows[4].used, rows[4].used_percent),
            (Some(12.0), Some(100.0))
        );
        assert!(
            !nextjson::to_string(&report)
                .map_err(anyhow::Error::msg)?
                .contains("secret")
        );
        Ok(())
    }
}
