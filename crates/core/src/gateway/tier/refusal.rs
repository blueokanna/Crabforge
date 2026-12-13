//! Retry an explicitly rejected top-level service_tier once on the same HTTP
//! lane. Learn only from successful retries, independently for each protocol.
use super::{Api, Edit};
use crate::gateway::{lanes, patience, selection};
use axum_core::response::Response;
use bytes::Bytes;
use http::{Request, header};
use nextjson::Value;
use std::sync::{
    LazyLock,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(in crate::gateway) struct Negotiation {
    chat: AtomicBool,
    responses: AtomicBool,
}

impl Negotiation {
    fn refused(&self, api: Api<'_>) -> Option<&AtomicBool> {
        match api {
            Api::Chat("chat/completions") => Some(&self.chat),
            Api::Responses("responses") => Some(&self.responses),
            _ => None,
        }
    }

    pub(in crate::gateway) fn omit(&self, api: Api<'_>) -> bool {
        self.refused(api)
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    }

    pub(in crate::gateway) async fn send(
        &self,
        client: &lanes::Client<'_>,
        api: Api<'_>,
        mut request: Request<Vec<Bytes>>,
    ) -> anyhow::Result<Response> {
        let Some(flag) = self
            .refused(api)
            .filter(|_| matches!(client.scope.tier(), Some("priority" | "ultrafast")))
        else {
            return client.send(request).await;
        };
        let response = client.send(request.clone()).await?;
        if !matches!(response.status().as_u16(), 400 | 422)
            || response.headers().contains_key(header::CONTENT_ENCODING)
        {
            return Ok(response);
        }
        let (response, rejected) =
            patience::inspect_error(response, |bytes, complete| complete && rejects_tier(bytes))
                .await;
        if !rejected {
            return Ok(response);
        }
        // A native rename can split the original bytes around the model ID.
        // Only join these slices after the upstream has refused the field.
        let body = match request.body().as_slice() {
            [body] => body.clone(),
            parts => Bytes::from(parts.concat()),
        };
        let Ok(selected) = selection(&body, api) else {
            return Ok(response);
        };
        let Some(field) = selected.field else {
            return Ok(response);
        };
        let (body, _, _) = Edit::Remove.apply(&body, &selected.range, Some(&field), selected.tier);
        request
            .headers_mut()
            .insert(header::CONTENT_LENGTH, body.len().into());
        *request.body_mut() = vec![body];
        drop(response);
        client.scope.revalidate().await?;
        let retry = lanes::Client {
            scope: client.scope.with_tier(None),
            ..*client
        };
        let response = retry.send(request).await?;
        if response.status().is_success() {
            flag.store(true, Ordering::Relaxed);
        }
        Ok(response)
    }
}

fn rejects_tier(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let text = text.trim();
    if text.starts_with(['{', '[', '"']) {
        nextjson::from_str::<Value>(text).is_ok_and(|v| fault(&v, 0))
    } else {
        message(text)
    }
}

fn fault(value: &Value, depth: usize) -> bool {
    if depth > 8 {
        return false;
    }
    if let Some(text) = value.as_str() {
        return message(text.trim());
    }
    if let Some(errors) = value.as_array() {
        return errors.iter().any(|e| fault(e, depth + 1));
    }
    let field = |name| value.get(name).and_then(Value::as_str);
    if let Some(loc) = value.get("loc") {
        return field("type") == Some("extra_forbidden")
            && loc.as_array().is_some_and(|path| match path.as_slice() {
                [name] => name.as_str() == Some("service_tier"),
                [body, name] => {
                    body.as_str() == Some("body") && name.as_str() == Some("service_tier")
                }
                _ => false,
            });
    }
    if field("code") == Some("unsupported_value")
        || field("type") == Some("unsupported_value")
        || field("param").is_some_and(|p| !p.is_empty() && p != "service_tier")
    {
        return false;
    }
    if field("code") == Some("unsupported_parameter") && field("param") == Some("service_tier") {
        return true;
    }
    [
        "error",
        "message",
        "detail",
        "details",
        "errors",
        "description",
    ]
    .into_iter()
    .any(|k| value.get(k).is_some_and(|v| fault(v, depth + 1)))
}

fn message(text: &str) -> bool {
    // Anchor refusals so a prompt echoed in the error cannot request a retry.
    static REFUSAL: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(concat!(
        r#"(?i)^(?:(?:unknown (?:name|parameter|field)|unsupported (?:parameter|argument|field|property)|unrecognized (?:request )?(?:parameter|argument)(?: supplied)?|(?:未知|未识别|不支持|不允许|无效)的?(?:请求)?(?:字段|参数|属性))\s*[:：]?\s*['"`「“]?service_tier['"`」”]?"#,
        r#"|(?:(?:parameter|argument|field|property)\s+)?['"`]?service_tier['"`]?\s+(?:is\s+)?(?:unsupported|not supported)"#,
        r#"|['"`](?:priority|ultrafast)['"`]\s+is (?:unsupported|not supported) for ['"`]service_tier['"`])(?:$|[.,:;。](?:\s|$)|\s+)"#
    )).expect("tier refusal expression")
    });
    REFUSAL.find(text).is_some_and(|m| {
        !text[m.end()..]
            .trim_start()
            .get(..3)
            .is_some_and(|s| s.eq_ignore_ascii_case("at "))
    })
}

#[cfg(test)]
mod tests {
    use super::rejects_tier;

    #[test]
    fn only_explicit_top_level_field_refusals_trigger_negotiation() {
        for text in [
            r#"{"error":{"param":"service_tier","code":"unsupported_parameter"}}"#,
            r#"{"detail":[{"loc":["body","service_tier"],"type":"extra_forbidden"}]}"#,
            r#"{"error":{"message":"'priority' is not supported for 'service_tier' on this model"}}"#,
            "未知请求字段：service_tier",
            "Unsupported parameter: 'service_tier'.",
            "service_tier is not supported on this model",
        ] {
            assert!(rejects_tier(text.as_bytes()), "{text}");
        }
        for text in [
            r#"{"error":{"param":"temperature","message":"Unsupported parameter: service_tier"}}"#,
            r#"{"detail":[{"loc":["body","metadata","service_tier"],"type":"extra_forbidden"}]}"#,
            r#"{"code":"unsupported_value","message":"Unsupported parameter: service_tier"}"#,
            r#"{"input":"service_tier is unsupported"}"#,
            "Invalid service_tier argument",
            "Unknown field 'service_tier' at 'metadata'",
            "Unsupported parameter: service_tier_hint",
            "invalid input: unsupported parameter: service_tier",
        ] {
            assert!(!rejects_tier(text.as_bytes()), "{text}");
        }
    }
}
