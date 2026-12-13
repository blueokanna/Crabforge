use super::*;
use std::collections::BTreeMap;

#[derive(NsonDeserialize)]
struct ModelRow {
    name: String,
    selected: bool,
    element: Value,
}

// Locked plans appear as menuitem links to the upgrade flow. Only the radio
// rows inside the menu controlled by the model button can select a model.
const PICKER: &str = r#"
    const main = input?.closest('main');
    if (!main) return null;
    const menuFor = button => document.getElementById(button.getAttribute('aria-controls'));
    const buttons = [...main.querySelectorAll('button[aria-haspopup=menu]')].filter(visible);
    const identified = buttons.filter(button =>
        menuFor(button)?.querySelector('[role=menuitemradio]') ||
        [...button.querySelectorAll('svg use')].some(icon =>
            (icon.getAttribute('href') ?? icon.getAttribute('xlink:href') ?? '')
                .startsWith('#pplx-icon-custom-brand-')) ||
        /^(?:Best$|最佳$|模型$|(?:select |choose |switch )?(?:ai )?model\b)/i.test(button.getAttribute('aria-label') ?? ''));
    const matching = identified.length ? identified : buttons.filter(button =>
        button.innerText.trim() && button.innerText.trim() === button.getAttribute('aria-label'));
    if (matching.length !== 1) return null;
    const button = matching[0];
    const menu = menuFor(button);
    const rows = menu && [...menu.querySelectorAll('[role=menuitemradio]')]
        .filter(row => visible(row) && !row.matches('[aria-disabled=true], [data-disabled]'))
        .map(row => ({name: row.innerText.split('\n')[0].trim(),
            selected: row.getAttribute('aria-checked') === 'true', element: row}));
    return {button, rows: rows || []};
"#;

fn model_id(name: &str) -> String {
    if matches!(name, "Best" | "最佳") {
        return Site::Perplexity.model().to_owned();
    }
    name.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '.')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase()
}

impl Browser {
    async fn perplexity_picker(&self, expected: &Url) -> Result<Value> {
        self.inspect_page(expected, None, Value::Null, PICKER).await
    }

    async fn click_ref(&self, element: &Value) -> Result<()> {
        let id = element
            .get(ELEMENT)
            .and_then(Value::as_str)
            .context("missing model picker element")?;
        self.command(
            Method::POST,
            &format!("/element/{id}/click"),
            Some(json!({})),
        )
        .await?;
        Ok(())
    }

    async fn perplexity_rows(&self, expected: &Url) -> Result<BTreeMap<String, ModelRow>> {
        let rows = timeout(Duration::from_secs(8), async {
            let mut opened = false;
            loop {
                let state = self.perplexity_picker(expected).await?;
                if let Some(rows) = state
                    .get("rows")
                    .and_then(Value::as_array)
                    .filter(|rows| !rows.is_empty())
                {
                    return Ok::<_, anyhow::Error>(Value::Array(rows.clone()));
                }
                if !opened && let Some(button) = state.get("button") {
                    self.click_ref(button).await?;
                    opened = true;
                }
                sleep(Duration::from_millis(150)).await;
            }
        })
        .await
        .context("Perplexity model menu did not open")??;
        let rows: Vec<ModelRow> = nextjson::from_value(rows).map_err(anyhow::Error::msg)?;
        let mut models = BTreeMap::new();
        for row in rows {
            let id = model_id(&row.name);
            if crate::config::valid_model_id(&id) {
                ensure!(
                    models.insert(id, row).is_none(),
                    "ambiguous Perplexity model name"
                );
            }
        }
        ensure!(
            models.contains_key(Site::Perplexity.model()),
            "Perplexity model menu layout or language is unsupported"
        );
        Ok(models)
    }

    pub(super) async fn select_perplexity_model(&self, expected: &Url, model: &str) -> Result<()> {
        let rows = self.perplexity_rows(expected).await?;
        let row = rows.get(model).with_context(|| {
            format!("{model} is unavailable in this Perplexity account. Refresh models from the provider card.")
        })?;
        if !row.selected {
            self.click_ref(&row.element).await?;
            let rows = self.perplexity_rows(expected).await?;
            ensure!(
                rows.get(model).is_some_and(|row| row.selected),
                "Perplexity did not select {model}"
            );
        }
        self.command(
            Method::POST,
            "/actions",
            Some(json!({"actions":[{
                "type":"key", "id":"keyboard", "actions":[
                    {"type":"keyDown","value":"\u{e00c}"}, {"type":"keyUp","value":"\u{e00c}"}
                ]
            }]})),
        )
        .await?;
        Ok(())
    }

    pub async fn account_models(&self) -> Result<Vec<String>> {
        ensure!(
            self.site == Site::Perplexity,
            "provider has no account model directory"
        );
        self.verify_login().await?;
        self.perplexity_models().await
    }

    async fn perplexity_models(&self) -> Result<Vec<String>> {
        Ok(self
            .perplexity_rows(&Url::parse(self.site.url())?)
            .await?
            .into_keys()
            .collect())
    }

    pub(super) async fn sync_perplexity_catalog(&self, root: &Path) -> Result<()> {
        crate::catalog::sync_perplexity_models(root, self.perplexity_models().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabforge_test_support::server::{Incoming, Json, Router, post, serve};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use tokio::net::TcpListener;

    #[test]
    fn per_account_names_have_stable_client_ids() {
        assert_eq!(model_id("GPT-6.2 Sol"), "gpt-6.2-sol");
        assert_eq!(model_id("Nemotron 3.5 Super VL"), "nemotron-3.5-super-vl");
        assert_eq!(model_id("Best"), model_id("最佳"));
    }

    #[tokio::test]
    async fn verification_during_login_catalog_read_persists_the_pause() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let session = format!("http://{}/session", listener.local_addr()?);
        let challenge = Arc::new(AtomicBool::new(true));
        let active = challenge.clone();
        let app = Router::new()
            .route(
                "/session/url",
                post(|_| async { Json(json!({"value":null})) }),
            )
            .route(
                "/session/execute/sync",
                post(move |Incoming { body, .. }| {
                    let active = active.clone();
                    async move {
                        let request: Value = nextjson::from_slice(&body).unwrap();
                        let script = request["script"].as_str().unwrap();
                        let value = if script.ends_with("return {input};") {
                            json!({"input":{(ELEMENT):"composer"}})
                        } else if script.ends_with("return state;") {
                            json!({})
                        } else {
                            assert!(script.ends_with(PICKER));
                            if active.load(Ordering::Relaxed) {
                                json!({"error":"verification"})
                            } else {
                                json!({"rows":[{"name":"Best","selected":true,"element":null}]})
                            }
                        };
                        Json(json!({"value":value}))
                    }
                }),
            );
        let server = tokio::spawn(serve(listener, app));
        let root = tempfile::tempdir()?;
        let site = Site::Perplexity;
        std::fs::create_dir_all(browser_profile(root.path(), site).join("Default"))?;
        let browser = Browser {
            driver: None,
            session,
            client: Client::with_config(ClientConfig::default()),
            site,
        };
        let error = browser
            .confirm_login(root.path(), site.url())
            .await
            .unwrap_err();
        assert_eq!(
            error_status(&error),
            courierust::courierust_http::StatusCode::FORBIDDEN
        );
        assert!(protection::check(root.path(), site).is_err());
        assert!(!Browsers::default().login_state(root.path(), site).await?);

        challenge.store(false, Ordering::Relaxed);
        assert!(
            browser
                .confirm_login(root.path(), site.url())
                .await?
                .is_none()
        );
        assert!(protection::check(root.path(), site).is_ok());
        assert!(Browsers::default().login_state(root.path(), site).await?);
        server.abort();
        Ok(())
    }
}
