use anyhow::{Context, Result, ensure};
use nextjson::Map;

// Pi and Oh My Pi merge provider-wide headers and per-model overrides into
// their generated catalogs. Do this check before touching either catalog.
pub fn check_pi_provider(provider: &Map) -> Result<()> {
    ensure!(
        ["apiKey", "auth"]
            .iter()
            .all(|&name| provider.get(name).is_none_or(|key| matches!(
                key.as_str(),
                Some(
                    "CRABFORGE_GATEWAY_KEY" | "${CRABFORGE_GATEWAY_KEY}" | "$CRABFORGE_GATEWAY_KEY"
                )
            )))
            && !provider.contains_key("oauth"),
        "Pi provider credentials conflict with the gateway key"
    );
    check_headers(provider)?;
    if let Some(models) = provider.get("models").and_then(|v| v.as_array()) {
        for model in models.iter().filter_map(|v| v.as_object()) {
            check_model(model)?;
        }
    }
    if let Some(overrides) = provider.get("modelOverrides") {
        for row in overrides
            .as_object()
            .context("invalid Pi model overrides")?
            .values()
        {
            let row = row.as_object().context("invalid Pi model override")?;
            ensure!(
                !row.contains_key("baseUrl"),
                "Pi model override conflicts with the gateway connection"
            );
            check_model(row)?;
        }
    }
    Ok(())
}

fn check_model(model: &Map) -> Result<()> {
    ensure!(
        !["apiKey", "auth", "oauth"]
            .iter()
            .any(|&key| model.contains_key(key)),
        "Pi model credentials conflict with the gateway key"
    );
    check_headers(model)
}

fn check_headers(row: &Map) -> Result<()> {
    if let Some(headers) = row.get("headers") {
        let headers = headers.as_object().context("invalid Pi request headers")?;
        ensure!(
            headers.keys().all(|name| !matches!(
                name.trim().to_ascii_lowercase().as_str(),
                "authorization"
                    | "proxy-authorization"
                    | "x-api-key"
                    | "x-goog-api-key"
                    | "host"
                    | "cookie"
            )),
            "Pi request headers conflict with gateway authentication"
        );
    }
    Ok(())
}
