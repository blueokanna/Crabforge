use super::{Report, Window, number, reset};
use crate::config::{AccountSubscription, Provider};
use anyhow::{Context, Result};
use nextjson::Value;

pub(super) fn available(provider: &Provider) -> bool {
    !cfg!(target_os = "android") && provider.subscription() == Some(AccountSubscription::Codex)
}

pub(super) fn report(id: &str, response: &Value) -> Result<Report> {
    let primary = response.get("rateLimits").filter(|entry| entry.is_object());
    let buckets = response
        .get("rateLimitsByLimitId")
        .and_then(Value::as_object);
    let mut buckets: Vec<_> = buckets
        .into_iter()
        .flat_map(|buckets| buckets.iter())
        .collect();
    buckets.retain(|(_, entry)| entry.is_object());
    buckets.sort_by_key(|(key, _)| *key);
    let main_id = primary
        .and_then(|entry| entry.get("limitId").and_then(Value::as_str))
        .unwrap_or("codex");
    let main = buckets
        .iter()
        .find_map(|(key, entry)| (*key == main_id).then_some(*entry))
        .or(primary);
    if let Some(entry) = primary
        && !buckets.iter().any(|(key, _)| *key == main_id)
    {
        buckets.insert(0, (main_id, entry));
    }
    anyhow::ensure!(
        !buckets.is_empty(),
        "Codex did not return account rate limits"
    );
    let plan = main
        .and_then(|entry| entry.get("planType").and_then(Value::as_str))
        .or_else(|| primary.and_then(|entry| entry.get("planType").and_then(Value::as_str)))
        .map(str::to_owned);
    let mut windows = Vec::new();
    for (key, entry) in buckets {
        let label = entry
            .get("limitName")
            .and_then(Value::as_str)
            .unwrap_or(key);
        for name in ["primary", "secondary"] {
            let Some(window) = entry.get(name).and_then(Value::as_object) else {
                continue;
            };
            let percent =
                number(window.get("usedPercent")).context("invalid Codex quota percentage")?;
            let duration = window
                .get("windowDurationMins")
                .and_then(Value::as_u64)
                .and_then(|minutes| minutes.checked_mul(60))
                .unwrap_or(0);
            windows.push(Window::percent(
                format!("{label} · {name}"),
                percent,
                duration,
                reset(window.get("resetsAt")),
            ));
        }
    }
    if let Some(credits) = main
        .and_then(|entry| entry.get("credits"))
        .filter(|value| value.is_object())
        && credits.get("unlimited").and_then(Value::as_bool) == Some(false)
        && let Some(balance) = number(credits.get("balance"))
    {
        windows.push(Window::balance("Purchased credits", balance, "credits"));
    }
    Ok(Report {
        provider: id.to_owned(),
        plan,
        windows,
        api_available: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn reads_account_windows_and_credits_without_counting_the_primary_bucket_twice() -> Result<()> {
        let response = json!({"rateLimits":{"planType":"plus","limitId":"codex"},
        "rateLimitsByLimitId":{
            "codex":{"primary":{"usedPercent":19,"windowDurationMins":300,"resetsAt":1796030000},
                "credits":{"unlimited":false,"hasCredits":true,"balance":"12.5"}},
            "fast":{"limitName":"Fast","secondary":{"usedPercent":4,"windowDurationMins":10080}}
        }});
        let report = report("chatgpt-subscription", &response)?;
        assert_eq!(report.plan.as_deref(), Some("plus"));
        assert_eq!(report.windows.len(), 3);
        assert_eq!(report.windows[0].duration_seconds, Some(18000));
        assert!(report.windows[0].resets_at.is_some());
        assert_eq!(report.windows[1].name, "Fast · secondary");
        assert_eq!(report.windows[1].resets_at, None);
        assert_eq!(report.windows[2].balance, Some(12.5));
        Ok(())
    }
}
