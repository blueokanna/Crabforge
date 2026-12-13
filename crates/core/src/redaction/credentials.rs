//! Recognize literal credentials in portable process settings without expanding them.
use super::contains_sensitive_text;

pub(crate) fn credential(key: &str) -> bool {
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

pub(crate) fn inline_value(value: &str) -> bool {
    if contains_sensitive_text(value) {
        return true;
    }
    let value = value.trim().trim_matches(['\'', '"', '`']);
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
                        !v.is_empty() && (credential(&key) || contains_sensitive_text(&v))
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

pub(crate) fn inline_argument(arg: &str) -> bool {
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

/// Inspect common shell quoting and line continuations without evaluating
/// substitutions. Scan the original bytes first so normalization cannot hide
/// an existing marker or turn a literal into an environment reference.
pub(crate) fn command(text: &str) -> bool {
    if contains_sensitive_text(text)
        || text.contains(|c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
    {
        return true;
    }
    let normalized = text
        .replace("\\\r\n", "")
        .replace("\\\n", "")
        .replace(['\'', '"', '`', '^'], "");
    let mut user = false;
    for word in normalized
        .split(|c: char| c.is_whitespace() || matches!(c, ';' | '(' | ')' | '|'))
        .filter(|s| !s.is_empty())
    {
        if inline_argument(word)
            || word.strip_suffix([':', '=']).is_some_and(credential)
            || word
                .split_once('=')
                .is_some_and(|(_, value)| value.contains("://") && inline_value(value))
            || (user && word.contains(':'))
            || word.strip_prefix("-u").is_some_and(|v| v.contains(':'))
            || word.starts_with("--user=") && word.contains(':')
        {
            return true;
        }
        user = matches!(word, "-u" | "--user" | "--proxy-user");
    }
    // Include whitespace around an assignment and PowerShell's $env: prefix.
    normalized
        .split_inclusive('=')
        .filter_map(|part| part.strip_suffix('='))
        .any(|left| {
            let key = left
                .trim_end()
                .rsplit([' ', '\t', '\n', ';', ':'])
                .next()
                .unwrap_or_default();
            credential(key)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_quoted_assignments_and_user_info_without_running_commands() {
        for text in [
            r#"tool --to"ke"n='literal'"#,
            r#"tool --url="https://example.org/?%74oken=literal""#,
            r#"DB="postgres://user:pw@localhost/db" tool"#,
            r#"$env:API_TOKEN = 'literal'"#,
            "curl -u 'name:literal' https://example.org/",
            "curl --user=name:literal https://example.org/",
            "echo ready;tool --pass\\\nword literal",
            "echo \u{202e}cmd",
        ] {
            assert!(command(text), "{text:?}");
        }
        for text in [
            "git status -u",
            "echo 'hello world'",
            "cargo fmt --all",
            "tool --url=https://example.org/?region=eu",
        ] {
            assert!(!command(text), "{text:?}");
        }
    }
}
