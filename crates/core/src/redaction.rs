use bytes::Bytes;
use nextjson::Value;
use regex::Regex;
use std::sync::LazyLock;

const MASK: &str = "[REDACTED]";

static SENSITIVE_TEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?s:-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----.*?-----END (?:[A-Z0-9]+ )*PRIVATE KEY-----)",
        r"|(?i:\bBearer\s+[a-z0-9_.~+/=-]{8,})",
        r"|\b(?:sk-[A-Za-z0-9_-]{16,}|AIza[A-Za-z0-9_-]{35}|gh[pousr]_[A-Za-z0-9_]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[A-Z0-9]{16})\b",
        r"|\b[A-Za-z0-9_.%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,63}\b",
    ))
    .expect("request redaction regex")
});

fn mask(value: &mut Value) -> bool {
    match value {
        Value::String(text) => {
            let replacement = SENSITIVE_TEXT.replace_all(text, MASK);
            if let std::borrow::Cow::Owned(replacement) = replacement {
                *text = replacement;
                true
            } else {
                false
            }
        }
        Value::Object(fields) => fields.iter_mut().fold(false, |changed, (key, value)| {
            mask_field(key, value) | changed
        }),
        Value::Array(items) => items
            .iter_mut()
            .fold(false, |changed, item| mask(item) | changed),
        _ => false,
    }
}

fn mask_field(key: &str, value: &mut Value) -> bool {
    if matches!(
        key,
        "api_key"
            | "apiKey"
            | "access_token"
            | "refresh_token"
            | "password"
            | "client_secret"
            | "private_key"
    ) && value
        .as_str()
        .is_some_and(|text| !text.is_empty() && text != MASK)
    {
        *value = MASK.into();
        return true;
    }
    mask(value)
}

pub fn contains_sensitive_text(text: &str) -> bool {
    SENSITIVE_TEXT.is_match(text)
}

pub(crate) fn apply(body: &[u8]) -> anyhow::Result<Option<Bytes>> {
    let mut value: Value = nextjson::from_slice(body).map_err(anyhow::Error::msg)?;
    let fields = value
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("expected a JSON object"))?;
    let mut changed = false;
    for (key, value) in fields.iter_mut() {
        if key != "model" {
            changed |= mask_field(key, value);
        }
    }
    if !changed {
        return Ok(None);
    }
    Ok(Some(Bytes::from(
        nextjson::to_vec(&value).map_err(anyhow::Error::msg)?,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nextjson::json;

    #[test]
    fn redaction_preserves_model_and_unchanged_requests() -> anyhow::Result<()> {
        let body = br#"{ "model": "test@example.net", "data": [true, 4, "normal text"] }"#;
        assert!(apply(body)?.is_none());
        let body = br#"{"model":"test@example.net","data":[true,4,"test@example.net"]}"#;
        let redacted = apply(body)?.expect("redacted content");
        let value: Value = nextjson::from_slice(&redacted).map_err(anyhow::Error::msg)?;
        assert_eq!(
            value,
            json!({"model":"test@example.net", "data":[true, 4, MASK]})
        );
        Ok(())
    }
}
