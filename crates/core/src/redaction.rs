use bytes::Bytes;
use nextjson::Value;
use regex::Regex;
use ring::hmac;
use std::collections::BTreeMap;
use std::sync::LazyLock;
use zeroize::Zeroizing;

pub(crate) mod credentials;
mod restore;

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

fn mask(value: &mut Value, substitute: &mut impl FnMut(&str) -> String) -> bool {
    match value {
        Value::String(text) => {
            let replacement = SENSITIVE_TEXT.replace_all(text, |captures: &regex::Captures<'_>| {
                substitute(&captures[0])
            });
            if let std::borrow::Cow::Owned(replacement) = replacement {
                *text = replacement;
                true
            } else {
                false
            }
        }
        Value::Object(fields) => fields.iter_mut().fold(false, |changed, (key, value)| {
            mask_field(key, value, substitute) | changed
        }),
        Value::Array(items) => items
            .iter_mut()
            .fold(false, |changed, item| mask(item, substitute) | changed),
        _ => false,
    }
}

fn mask_field(key: &str, value: &mut Value, substitute: &mut impl FnMut(&str) -> String) -> bool {
    if matches!(
        key,
        "api_key"
            | "apiKey"
            | "access_token"
            | "refresh_token"
            | "password"
            | "client_secret"
            | "private_key"
    ) && let Some(text) = value
        .as_str()
        .filter(|text| !text.is_empty() && *text != MASK)
    {
        *value = substitute(text).into();
        return true;
    }
    mask(value, substitute)
}

pub fn contains_sensitive_text(text: &str) -> bool {
    SENSITIVE_TEXT.is_match(text)
}

/// Attachments can contain arbitrary binary data. Scan them in place without
/// allocating a lossy UTF-8 copy or missing tokens adjacent to non-UTF-8 bytes.
pub(crate) fn contains_sensitive_bytes(data: &[u8]) -> bool {
    static SENSITIVE_BYTES: LazyLock<regex::bytes::Regex> = LazyLock::new(|| {
        // Include literal assignments in scripts, JSON and configuration
        // files even when the credential has no recognizable vendor prefix.
        let assignments = concat!(
            r#"(?i:(?:\b|[_-])(?:api[_-]?key|(?:access|refresh)[_-]?token|token|client[_-]?secret|password|passwd|secret[_-]?access[_-]?key)"#,
            r#"["']?\s*[:=]\s*["']?[^\s"'$%{}<>;,]{3,})"#,
            r#"|(?i:\b[a-z][a-z0-9+.-]{1,20}://[^\s/:@]+:[^\s/@]+@)"#,
        );
        regex::bytes::RegexBuilder::new(&format!("{}|{assignments}", SENSITIVE_TEXT.as_str()))
            .unicode(false)
            .build()
            .expect("attachment redaction regex")
    });
    SENSITIVE_BYTES.is_match(data)
}

pub(crate) fn masked_text(text: &str) -> std::borrow::Cow<'_, str> {
    // Session logs contain many plain tool results. Each SENSITIVE_TEXT
    // alternative requires a marker: PEM/sk-, GitHub _, email @, Bearer B/b
    // or AIza/AKIA A. Scan for those bytes before running the Unicode regex.
    let bytes = text.as_bytes();
    if memchr::memchr3(b'-', b'_', b'@', bytes).is_none()
        && memchr::memchr3(b'B', b'b', b'A', bytes).is_none()
    {
        return std::borrow::Cow::Borrowed(text);
    }
    SENSITIVE_TEXT.replace_all(text, MASK)
}

pub(crate) fn masked_value(value: &mut Value) {
    mask(value, &mut |_| MASK.to_owned());
}

pub(crate) fn apply(body: &[u8]) -> anyhow::Result<Option<Bytes>> {
    let mut value = request_object(body)?;
    let (changed, _) = RequestMask::default().apply(&mut value)?;
    encode(&value, changed)
}

// Re-encoding a masked request must not collapse two conflicting tool
// declarations or search modes before the destination validates them.
fn request_object(body: &[u8]) -> anyhow::Result<Value> {
    crate::json::unique_object(body).ok_or_else(|| anyhow::anyhow!("invalid or ambiguous request"))
}

#[derive(Default)]
pub(crate) struct Replacements(BTreeMap<String, Zeroizing<String>>);

#[derive(Default)]
pub(crate) struct RequestMask(Option<hmac::Context>);

impl RequestMask {
    pub(crate) fn scoped(key: &[u8], client: Option<&str>, session: Option<&str>) -> Self {
        let key = hmac::Key::new(hmac::HMAC_SHA256, key);
        let mut scope = hmac::Context::with_key(&key);
        scope.update(b"crabforge/masking/v1\0");
        for part in [client, session] {
            scope.update(part.unwrap_or_default().as_bytes());
            scope.update(&[0]);
        }
        Self(Some(scope))
    }

    pub(crate) fn apply(self, value: &mut Value) -> anyhow::Result<(bool, Replacements)> {
        let mut table = Replacements::default();
        let mut overflow = false;
        let mut substitute = |secret: &str| {
            let Some(mut context) = self.0.clone() else {
                return MASK.to_owned();
            };
            context.update(secret.as_bytes());
            let tag = format!("⟦cf_{}⟧", hex::encode(&context.sign().as_ref()[..16]));
            if table.0.len() >= 4096 && !table.0.contains_key(&tag) {
                overflow = true;
                return MASK.to_owned();
            }
            table
                .0
                .entry(tag.clone())
                .or_insert_with(|| Zeroizing::new(secret.to_owned()));
            tag
        };
        let fields = value
            .as_object_mut()
            .ok_or_else(|| anyhow::anyhow!("expected a JSON object"))?;
        let mut changed = false;
        for (key, value) in fields.iter_mut() {
            if key != "model" {
                changed |= mask_field(key, value, &mut substitute);
            }
        }
        anyhow::ensure!(!overflow, "masking limits exceeded");
        Ok((changed, table))
    }
}

/// A stable, scoped tag supports prompt caching. Only this request's values are recoverable.
pub(crate) fn reversible(
    body: &[u8],
    key: &[u8],
    client: Option<&str>,
    session: Option<&str>,
    limit: usize,
) -> anyhow::Result<(Option<Bytes>, Replacements)> {
    let mut value = request_object(body)?;
    let (changed, table) = RequestMask::scoped(key, client, session).apply(&mut value)?;
    let masked = encode(&value, changed)?;
    anyhow::ensure!(
        masked.as_ref().is_none_or(|bytes| bytes.len() <= limit),
        "masking limits exceeded"
    );
    Ok((masked, table))
}

fn encode(value: &Value, changed: bool) -> anyhow::Result<Option<Bytes>> {
    if !changed {
        return Ok(None);
    }
    Ok(Some(Bytes::from(
        nextjson::to_vec(value).map_err(anyhow::Error::msg)?,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchange::{Body, Response};

    use nextjson::json;

    #[test]
    fn session_masking_covers_each_credential_pattern() {
        for secret in [
            "-----BEGIN PRIVATE KEY-----\nvalue\n-----END PRIVATE KEY-----",
            "bearer abcdefgh",
            "BEARER\u{2003}12345678",
            "sk-1234567890123456",
            "AIza12345678901234567890123456789012345",
            "ghp_12345678901234567890",
            "github_pat_12345678901234567890",
            "AKIA1234567890123456",
            "person@example.org",
        ] {
            let text = format!("结果 {secret} 完成");
            assert_eq!(masked_text(&text), "结果 [REDACTED] 完成");
        }
    }

    #[tokio::test]
    async fn reversible_values_are_scoped_and_escaped_inside_tool_arguments() -> anyhow::Result<()>
    {
        let secret = "line one\n\"line two\"\\";
        let request = json!({"model":"m","password":secret,"messages":[{"content":"mail real@mydomain.net"}]}).to_string();
        let redact = |session| {
            reversible(
                request.as_bytes(),
                b"fixture",
                Some("agent"),
                Some(session),
                crate::gateway::BODY_LIMIT,
            )
            .unwrap()
        };
        let (wire, table) = redact("first");
        assert_eq!(wire, redact("first").0);
        assert_ne!(wire, redact("second").0);
        let masked: Value = nextjson::from_slice(&wire.unwrap()).unwrap();
        let tag = masked["password"].as_str().unwrap();
        let arguments = json!({"value":tag}).to_string();
        let reply = json!({"id":tag,"choices":[{"message":{"content":masked["messages"][0]["content"].clone(),"tool_calls":[{"function":{"arguments":arguments}}]}}]});
        let restored = table
            .restore(Response::from_wire(
                courierust::courierust_http::Response::ok()
                    .with_body(Body::from(reply.to_string())),
            ))
            .into_wire()
            .body
            .read(usize::MAX)
            .await?;
        let decoded: Value = nextjson::from_slice(&restored).unwrap();
        assert_eq!(decoded["id"], json!(tag));
        assert_eq!(
            decoded["choices"][0]["message"]["content"],
            json!("mail real@mydomain.net")
        );
        let args: Value = nextjson::from_str(
            decoded
                .pointer("/choices/0/message/tool_calls/0/function/arguments")
                .unwrap()
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(args["value"], json!(secret));
        Ok(())
    }

    #[test]
    fn restored_tool_limits_include_literal_bytes_and_repeated_secrets() -> anyhow::Result<()> {
        let mut data = json!({"password":"x".repeat(64 * 1024)});
        let (_, table) = RequestMask::scoped(b"fixture", None, None).apply(&mut data)?;
        let tag = data["password"].as_str().unwrap();
        let exact = tag.repeat(32);
        assert_eq!(
            table.restore_tool_text(&exact)?.unwrap().len(),
            2 * 1024 * 1024
        );
        assert!(table.restore_tool_text(&format!("{exact}! ")).is_err());
        assert!(table.restore_tool_text(&format!("!{exact}")).is_err());
        assert!(table.restore_tool_text(&tag.repeat(33)).is_err());
        assert!(
            table
                .restore_tool_text("⟦cf_00000000000000000000000000000000⟧")?
                .is_none()
        );
        Ok(())
    }

    #[tokio::test]
    async fn split_tags_do_not_cross_stream_choices_or_lose_the_terminal_event()
    -> anyhow::Result<()> {
        let (_, table) = reversible(
            br#"{"password":"sensitive"}"#,
            b"fixture",
            None,
            None,
            crate::gateway::BODY_LIMIT,
        )?;
        let tag = table.0.keys().next().unwrap().clone();
        let mut wire = String::from(": keepalive\r\n\r\n");
        for (index, text) in [
            (0, &tag[..11]),
            (1, &tag[11..]),
            (0, &tag[11..]),
            (0, "literal ⟦cf"),
        ] {
            let value = json!({"choices":[{"index":index,"delta":{"content":text}}]});
            wire.push_str(&format!("id: {index}\r\ndata: {value}\r\n\r\n"));
        }
        wire.push_str("data: [DONE]\r\n\r\n");
        let chunks = wire
            .as_bytes()
            .chunks(2)
            .map(|s| Ok::<_, std::io::Error>(Bytes::copy_from_slice(s)))
            .collect::<Vec<_>>();
        let response = crate::exchange::reply(
            "text/event-stream",
            Body::from_stream(futures_util::stream::iter(chunks)),
        );
        let restored = table
            .restore(response)
            .into_wire()
            .body
            .read(usize::MAX)
            .await?;
        let output = std::str::from_utf8(&restored)?;
        assert_eq!(output.matches("sensitive").count(), 1);
        assert!(output.contains(&tag[11..]));
        assert!(output.contains("literal ⟦cf"));
        assert_eq!(output.matches("id: ").count(), 4);
        assert!(output.ends_with("data: [DONE]\r\n\r\n"));
        Ok(())
    }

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
