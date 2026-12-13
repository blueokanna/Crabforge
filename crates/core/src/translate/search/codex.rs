//! Map explicit hosted tools to the official App Server's per-thread settings.
//! Construct a fresh config from a closed set of options. Client JSON must
//! never be merged into the App Server's general configuration.
use super::*;
use crate::client_setup::CodexWebRun;
use bytes::Bytes;
use sha2::{Digest, Sha256};

#[derive(Default)]
pub(crate) struct CodexSearch(Option<Value>);

fn domain(value: &Value) -> bool {
    let Some(host) = value.as_str() else {
        return false;
    };
    host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

impl CodexSearch {
    pub(crate) fn split(format: Format, bytes: Bytes) -> Result<(Self, Bytes)> {
        if !may_search(format, &bytes) {
            return Ok((Self::default(), bytes));
        }
        let mut request = crate::json::unique_object(&bytes).context("invalid Codex request")?;
        let declared = format == Format::Chat && !field(&request, "web_search_options").is_null()
            || field(&request, "tools")
                .as_array()
                .is_some_and(|tools| tools.iter().any(|tool| search_tool(format, tool)));
        if !declared {
            return Ok((Self::default(), bytes));
        }
        let choice = field(&request, "tool_choice");
        let mode = choice.as_str().or_else(|| field(choice, "type").as_str());
        ensure!(
            choice.is_null() || matches!(mode, Some("auto" | "none" | "function" | "tool")),
            "Codex cannot force a hosted search"
        );
        let tool = Search::Chat.take(format, &mut request)?;
        let search = match tool {
            Some((options, false)) => Self(Some(Self::settings(format, options)?)),
            Some((_, true)) => bail!("Codex cannot force a hosted search"),
            None => Self::default(),
        };
        let body = nextjson::to_vec(&request).map_err(anyhow::Error::msg)?;
        Ok((search, body.into()))
    }

    fn settings(format: Format, mut options: Map) -> Result<Value> {
        let mode = match options.remove("external_web_access") {
            None | Some(Value::Bool(true)) => CodexWebRun::Live,
            Some(Value::Bool(false)) => CodexWebRun::Cached,
            _ => bail!("invalid external_web_access"),
        };
        domain_filter(&mut options)?;
        let domains = options.remove("allowed_domains");
        Search::Responses.adapt_options(format, &mut options)?;
        if let Some(domains) = domains {
            ensure!(
                domains
                    .as_array()
                    .is_some_and(|list| (1..=100).contains(&list.len()) && list.iter().all(domain)),
                "invalid Codex search domain"
            );
            let hosts = domains
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_ascii_lowercase())
                .collect::<std::collections::BTreeSet<_>>();
            options.insert("allowed_domains".into(), json!(hosts));
        }
        if let Some(size) = options.remove("search_context_size") {
            options.insert("context_size".into(), size);
        }
        if let Some(location) = options.remove("user_location") {
            // Use stable key order for the per-thread identity, independent
            // of the client's serializer and the source protocol.
            let mut fields = Map::new();
            for name in ["city", "country", "region", "timezone"] {
                if let Some(value) = location.get(name) {
                    let text = value.as_str().context("invalid Codex search location")?;
                    ensure!(
                        text.len() <= 256 && !text.chars().any(char::is_control),
                        "invalid Codex search location"
                    );
                    fields.insert(name.into(), value.clone());
                }
            }
            options.insert("location".into(), Value::Object(fields));
        }
        Ok(json!({"web_search":mode.mode(),"tools":{"web_search":Value::Object(options)}}))
    }

    pub(crate) fn identity(&self) -> Option<[u8; 32]> {
        self.0
            .as_ref()
            .map(|settings| Sha256::digest(settings.to_string()).into())
    }

    pub(crate) fn config(self) -> Value {
        self.0
            .unwrap_or_else(|| json!({"web_search":CodexWebRun::Off.mode()}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_search_is_opt_in_and_binds_each_threads_settings() -> Result<()> {
        let mut identities = std::collections::HashSet::new();
        for (format, input, mode) in [
            (Format::Responses, json!({"input":"web_search"}), "disabled"),
            (
                Format::Chat,
                json!({"web_search_options":{"user_location":{"type":"approximate","approximate":{"city":"Tokyo"}}}}),
                "live",
            ),
            (
                Format::Responses,
                json!({"tools":[{"type":"web_search","external_web_access":false}]}),
                "cached",
            ),
            (
                Format::Messages,
                json!({"tools":[{"type":"web_search_20250305","name":"web_search","allowed_domains":["example.org"]}]}),
                "live",
            ),
            (
                Format::Gemini,
                json!({"tools":[{"googleSearch":{}}]}),
                "live",
            ),
        ] {
            let (search, body) = CodexSearch::split(format, input.to_string().into())?;
            assert!(identities.insert(search.identity()));
            let config = search.config();
            assert_eq!(config["web_search"], json!(mode));
            let remaining = crate::json::unique_object(&body).unwrap();
            assert!(
                remaining.get("web_search_options").is_none() && remaining.get("tools").is_none()
            );
            if format == Format::Chat {
                assert_eq!(
                    config.pointer("/tools/web_search/location/city"),
                    Some(&json!("Tokyo"))
                );
            }
        }
        for choice in [json!("none"), json!({"type":"function","name":"lookup"})] {
            let request = json!({"tools":[{"type":"web_search"},{"type":"function","name":"lookup"}],"tool_choice":choice});
            let (search, body) = CodexSearch::split(Format::Responses, request.to_string().into())?;
            assert!(search.identity().is_none());
            assert_eq!(
                crate::json::unique_object(&body).unwrap()["tools"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
        }
        Ok(())
    }

    #[test]
    fn codex_thread_identity_tracks_effective_filters_across_protocols() -> Result<()> {
        let identity = |format, body: Value| -> Result<_> {
            Ok(CodexSearch::split(format, body.to_string().into())?
                .0
                .identity())
        };
        let a = identity(
            Format::Responses,
            json!({"tools":[{"type":"web_search","filters":{"allowed_domains":["B.org","a.org","b.org"]},"user_location":{"type":"approximate","region":"London","country":"GB"}}]}),
        )?;
        let b = identity(
            Format::Messages,
            json!({"tools":[{"type":"web_search_20250305","name":"web_search","allowed_domains":["a.org","b.org"],"user_location":{"type":"approximate","country":"GB","region":"London"}}]}),
        )?;
        assert!(a.is_some());
        assert_eq!(a, b);
        let c = identity(
            Format::Responses,
            json!({"tools":[{"type":"web_search","filters":{"allowed_domains":["a.org"]},"user_location":{"type":"approximate","region":"London","country":"GB"}}]}),
        )?;
        assert_ne!(a, c);
        Ok(())
    }

    #[test]
    fn codex_rejects_unrepresentable_or_ambiguous_hosted_options() {
        for raw in [
            r#"{"tools":[{"type":"web_search","external_web_access":false,"external_web_\u0061ccess":true}]}"#,
            r#"{"tools":[{"type":"web_search","external_web_access":"false"}]}"#,
            r#"{"tools":[{"type":"web_search","external_web_access":false},{"type":"web_search_preview"}]}"#,
            r#"{"tools":[{"type":"web_search","external_web_access":null}]}"#,
            r#"{"tools":[{"type":"web_search","user_location":{"type":"approximate","city":null}}]}"#,
            r#"{"tools":[{"type":"web_search","search_context_size":null}]}"#,
            r#"{"tools":[{"type":"web_search","filters":{"allowed_domains":null}}]}"#,
            r#"{"tools":[{"type":"web_search","allowed_domains":["example.org"],"filters":{"allowed_domains":["example.net"]}}]}"#,
            r#"{"tools":[{"type":"web_search","filters":{"allowed_domains":["https://example.org/a"]}}]}"#,
            r#"{"tools":[{"type":"web_search","blocked_domains":["example.org"]}]}"#,
            r#"{"tools":[{"type":"web_search","features":{"view_image":true}}]}"#,
            r#"{"tools":[{"type":"web_search","max_uses":2}]}"#,
            r#"{"tools":[{"type":"web_search"}],"tool_choice":{"type":"web_search"}}"#,
        ] {
            assert!(
                CodexSearch::split(Format::Responses, Bytes::from_static(raw.as_bytes())).is_err(),
                "{raw}"
            );
        }
    }
}
