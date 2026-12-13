//! Expand library references only in the gateway process. Project files
//! receive references in the client's own syntax, never expanded values.
use super::Config;
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;
use toml_edit::{Array, DocumentMut, InlineTable, value};
use zeroize::Zeroizing;

fn variable(s: &str) -> bool {
    !s.is_empty()
        && !s.as_bytes()[0].is_ascii_digit()
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn reference(s: &str) -> Option<&str> {
    s.strip_prefix("${")?
        .strip_suffix('}')
        .filter(|name| variable(name))
}

fn substitute(
    text: &str,
    mut resolve: impl FnMut(&str) -> Result<String>,
) -> Result<Zeroizing<String>> {
    let mut output = Zeroizing::new(String::with_capacity(text.len()));
    let mut rest = text;
    while let Some((prefix, tail)) = rest.split_once("${") {
        let (name, suffix) = tail
            .split_once('}')
            .context("incomplete MCP environment reference")?;
        ensure!(variable(name), "invalid MCP environment reference");
        let replacement = Zeroizing::new(resolve(name)?);
        ensure!(
            output.len() + prefix.len() + replacement.len() <= super::super::MAX_SERVER,
            "expanded MCP value is too large"
        );
        output.push_str(prefix);
        output.push_str(&replacement);
        rest = suffix;
    }
    output.push_str(rest);
    ensure!(
        output.len() <= super::super::MAX_SERVER,
        "expanded MCP value is too large"
    );
    Ok(output)
}

pub(crate) fn expand(
    fields: Option<&BTreeMap<String, String>>,
    mut apply: impl FnMut(&str, &str) -> Result<()>,
) -> Result<()> {
    let mut remaining = super::super::MAX_SERVER;
    for (key, text) in fields.into_iter().flatten() {
        let expanded = substitute(text, |name| {
            std::env::var(name)
                .ok()
                .filter(|v| !v.is_empty())
                .context("missing MCP environment variable")
        })?;
        remaining = remaining
            .checked_sub(key.len() + expanded.len())
            .context("expanded MCP fields exceed the size limit")?;
        apply(key, &expanded)?;
    }
    Ok(())
}

fn credential(key: &str) -> bool {
    let name = key.trim().to_ascii_lowercase();
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| {
            matches!(
                part,
                "key"
                    | "token"
                    | "auth"
                    | "authorization"
                    | "password"
                    | "passwd"
                    | "pwd"
                    | "secret"
                    | "credential"
                    | "credentials"
                    | "cookie"
                    | "signature"
                    | "sig"
                    | "bearer"
                    | "passphrase"
                    | "apikey"
                    | "accesskey"
                    | "clientsecret"
                    | "accesstoken"
                    | "refreshtoken"
            )
        })
        || [
            "key",
            "token",
            "password",
            "secret",
            "credential",
            "signature",
            "cookie",
        ]
        .iter()
        .any(|suffix| name.ends_with(suffix))
}

fn inline_value(value: &str) -> bool {
    if crate::redaction::contains_sensitive_text(value) {
        return true;
    }
    let value = value.trim();
    if value.contains("://")
        && let Ok(url) = url::Url::parse(value)
    {
        return url.password().is_some()
            || !url.username().is_empty()
            || [url.query(), url.fragment()]
                .into_iter()
                .flatten()
                .any(|pairs| {
                    url::form_urlencoded::parse(pairs.as_bytes()).any(|(key, v)| {
                        !v.is_empty()
                            && (credential(&key) || crate::redaction::contains_sensitive_text(&v))
                    })
                });
    }
    value.split(';').any(|field| {
        field
            .split_once(['=', ':'])
            .is_some_and(|(k, v)| !v.trim().is_empty() && credential(k))
    }) || value
        .split_whitespace()
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("basic") || s.eq_ignore_ascii_case("bearer"))
}

fn inline_argument(arg: &str) -> bool {
    let arg = arg.trim();
    if inline_value(arg) {
        return true;
    }
    if !arg.starts_with('-') {
        return false;
    }
    let (flag, value) = arg.split_once(['=', ':', ' ']).unwrap_or((arg, ""));
    credential(flag)
        || matches!(
            flag,
            "-H" | "--header" | "--headers" | "--http-header" | "--http-headers"
        )
        || inline_value(value)
}

impl Config {
    pub(super) fn portable(&self) -> bool {
        self.opencode_protocol.is_none()
            && !self.inline_credentials()
            && self
                .env
                .iter()
                .flatten()
                .all(|(_, value)| value.is_empty() || reference(value).is_some())
            && self
                .command
                .as_deref()
                .is_none_or(|command| !inline_value(command))
            && self
                .url
                .as_deref()
                .is_none_or(|url| !url.contains(['?', '#']))
    }

    // A shared server may have been configured exclusively for the router.
    // Disabling it must not silently copy embedded credentials to a project.
    pub(super) fn check_direct(&self) -> Result<()> {
        if self.hub == "direct" {
            return Ok(());
        }
        ensure!(
            !self.inline_credentials(),
            "shared MCP server has literal headers or credentials. Use environment references or explicitly select direct placement"
        );
        Ok(())
    }

    fn inline_credentials(&self) -> bool {
        let safe = |v: &str| {
            v.is_empty()
                || reference(v).is_some()
                || v.split_once(' ').is_some_and(|(scheme, v)| {
                    (scheme.eq_ignore_ascii_case("Bearer") || scheme.eq_ignore_ascii_case("Basic"))
                        && reference(v).is_some()
                })
        };
        self.headers.iter().flatten().any(|(_, v)| !safe(v))
            || self
                .env
                .iter()
                .flatten()
                .any(|(k, v)| !safe(v) && (credential(k) || inline_value(v)))
            || self.url.as_deref().is_some_and(inline_value)
            || self.args.iter().flatten().any(|arg| inline_argument(arg))
    }

    pub(super) fn opencode_fields(
        fields: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<&str, String>> {
        fields
            .iter()
            .map(|(key, val)| {
                let text = substitute(val, |name| Ok(format!("{{env:{name}}}")))?;
                Ok((key.as_str(), text.to_string()))
            })
            .collect()
    }

    pub(super) fn codex_fields(
        &self,
        doc: &mut DocumentMut,
        key: &str,
        fields: &BTreeMap<String, String>,
    ) -> Result<()> {
        let mut literals = InlineTable::new();
        let mut headers = InlineTable::new();
        let mut env = Array::new();
        for (k, v) in fields {
            if !v.contains("${") {
                literals.insert(k, v.as_str().into());
            } else if self.transport == "stdio" {
                ensure!(
                    reference(v) == Some(k.as_str()),
                    "Codex stdio requires matching environment variable names"
                );
                env.push(k.as_str());
            } else if let Some(name) = reference(v) {
                headers.insert(k, name.into());
            } else if k.eq_ignore_ascii_case("authorization")
                && let Some((scheme, token)) = v.split_once(' ')
                && scheme.eq_ignore_ascii_case("bearer")
                && let Some(name) = reference(token)
            {
                doc["bearer_token_env_var"] = value(name);
            } else {
                anyhow::bail!("Codex requires a single header variable or Bearer token reference");
            }
        }
        if !literals.is_empty() {
            doc[key] = value(literals);
        }
        if !headers.is_empty() {
            doc["env_http_headers"] = value(headers);
        }
        if !env.is_empty() {
            doc["env_vars"] = value(env);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_values_share_one_transport_budget() {
        let size = super::super::super::MAX_SERVER / 2;
        let fields = BTreeMap::from([
            ("first".into(), "a".repeat(size)),
            ("second".into(), "b".repeat(size)),
        ]);
        let mut seen = Vec::new();
        assert!(
            expand(Some(&fields), |key, _| {
                seen.push(key.to_owned());
                Ok(())
            })
            .is_err()
        );
        assert_eq!(seen, ["first"]);
    }

    #[test]
    fn shared_restoration_checks_credentials_inside_arguments_urls_and_environments() -> Result<()>
    {
        for source in [
            r#"{"transport":"stdio","command":"tool","args":["--header","X-Custom: private"]}"#,
            r#"{"transport":"stdio","command":"tool","args":["--endpoint=https://example.org/?%74oken=private"]}"#,
            r#"{"transport":"stdio","command":"tool","args":["Authorization: Basic private"]}"#,
            r#"{"transport":"stdio","command":"tool","env":{"DATABASE_URL":"postgres://user:private@example.org/db"}}"#,
            r#"{"transport":"stdio","command":"tool","env":{"SERVICE_TOKEN_VALUE":"private"}}"#,
            r#"{"transport":"http","url":"https://example.org/mcp?sig=private"}"#,
            r#"{"transport":"http","url":"https://example.org/mcp#access_token=private"}"#,
        ] {
            let mut config: Config = nextjson::from_str(source).unwrap();
            config.validate()?;
            let error = config.native("claude").unwrap_err();
            assert!(!error.to_string().contains("private"));
            config.hub = "direct".into();
            assert!(config.native("claude")?.contains("private"));
        }
        Ok(())
    }

    #[test]
    fn references_are_single_pass_and_do_not_enter_native_files_as_values() -> Result<()> {
        let text = substitute("Bearer ${ONE}.${TWO}", |name| {
            Ok(if name == "ONE" { "${NESTED}" } else { "end" }.into())
        })?;
        assert_eq!(&*text, "Bearer ${NESTED}.end");
        for bad in ["${CRABFORGE_MCP_MISSING_TEST_VAR_20121}", "${BAD-NAME}"] {
            let vars = BTreeMap::from([("test".into(), bad.into())]);
            assert!(expand(Some(&vars), |_, _| panic!("invalid variable was forwarded")).is_err());
        }
        let config:Config=nextjson::from_str(r#"{"transport":"http","url":"https://example.org/mcp","headers":{"Authorization":"Bearer ${AUTH_TOKEN}","X-Api-Key":"${API_KEY}"}}"#).unwrap();
        let doc = config.native("codex")?.parse::<DocumentMut>()?;
        assert_eq!(doc["bearer_token_env_var"].as_str(), Some("AUTH_TOKEN"));
        assert_eq!(
            doc["env_http_headers"]["X-Api-Key"].as_str(),
            Some("API_KEY")
        );
        assert!(
            config
                .native("opencode")?
                .contains("Bearer {env:AUTH_TOKEN}")
        );
        assert!(config.native("claude")?.contains("Bearer ${AUTH_TOKEN}"));
        let config: Config = nextjson::from_str(
            r#"{"transport":"stdio","command":"worker","env":{"TOKEN":"${TOKEN}","UNIT":"ms"}}"#,
        )
        .unwrap();
        let doc = config.native("codex")?.parse::<DocumentMut>()?;
        assert_eq!(doc["env_vars"][0].as_str(), Some("TOKEN"));
        assert_eq!(doc["env"]["UNIT"].as_str(), Some("ms"));
        Ok(())
    }
}
