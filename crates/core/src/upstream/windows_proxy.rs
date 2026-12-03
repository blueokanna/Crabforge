use std::ptr::null_mut;
use url::Url;
use windows_sys::Win32::{
    Foundation::GlobalFree,
    Networking::WinHttp::{
        WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WinHttpGetIEProxyConfigForCurrentUser,
    },
};

pub(super) fn for_url(url: &Url) -> Option<String> {
    let (proxy, bypass) = settings()?;
    manual_proxy(url, &proxy, &bypass)
}

fn settings() -> Option<(String, String)> {
    let mut settings = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG {
        fAutoDetect: 0,
        lpszAutoConfigUrl: null_mut(),
        lpszProxy: null_mut(),
        lpszProxyBypass: null_mut(),
    };
    // WinHTTP allocates each non-null string with GlobalAlloc and passes ownership to us.
    let ok = unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut settings) } != 0;
    let proxy = take(settings.lpszProxy);
    let bypass = take(settings.lpszProxyBypass);
    let _ = take(settings.lpszAutoConfigUrl);
    if !ok {
        return None;
    }
    Some((proxy?, bypass.unwrap_or_default()))
}

pub(crate) fn apply_antigravity_proxy(command: &mut tokio::process::Command) {
    let configured = |key| std::env::var_os(key).filter(|value| !value.is_empty());
    if configured("HTTPS_PROXY").is_some() {
        return;
    }
    if let Some(proxy) = configured("ALL_PROXY") {
        command.env("HTTPS_PROXY", proxy);
        return;
    }
    let Some((proxy, bypass)) = settings() else {
        return;
    };
    let upstream = Url::parse("https://daily-cloudcode-pa.googleapis.com/").expect("valid ACP URL");
    // Let the child apply the exclusions per request, including OAuth hosts.
    if let Some(proxy) = manual_proxy(&upstream, &proxy, "") {
        command.env("HTTPS_PROXY", proxy);
        if std::env::var_os("NO_PROXY").is_none() {
            let exclusions = bypass
                .split([';', ',', ' ', '\t'])
                .filter(|rule| !rule.is_empty() && !rule.eq_ignore_ascii_case("<local>"))
                .chain(["localhost", "127.0.0.1", "::1"])
                .collect::<Vec<_>>()
                .join(",");
            command.env("NO_PROXY", exclusions);
        }
    }
}

fn take(value: *mut u16) -> Option<String> {
    if value.is_null() {
        return None;
    }
    // The WinHTTP configuration strings are nul-terminated UTF-16 buffers.
    unsafe {
        let mut len = 0;
        while *value.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16(std::slice::from_raw_parts(value, len)).ok();
        GlobalFree(value.cast());
        text
    }
}

fn manual_proxy(url: &Url, proxy: &str, bypass: &str) -> Option<String> {
    let host = url.host_str()?;
    if bypass.split([';', ' ', '\t']).any(|rule| {
        if rule.eq_ignore_ascii_case("<local>") {
            return matches!(url.host(), Some(url::Host::Domain(name)) if !name.contains('.'));
        }
        glob::Pattern::new(rule).is_ok_and(|pattern| {
            pattern.matches_with(
                host,
                glob::MatchOptions {
                    case_sensitive: false,
                    ..Default::default()
                },
            )
        })
    }) {
        return None;
    }
    let mut shared = None;
    let entries = proxy
        .split([';', ' ', '\t'])
        .filter(|entry| !entry.is_empty());
    let address = entries
        .filter_map(|entry| match entry.split_once('=') {
            Some((scheme, address)) if scheme.eq_ignore_ascii_case(url.scheme()) => Some(address),
            None => {
                shared.get_or_insert(entry);
                None
            }
            _ => None,
        })
        .find(|address| !address.is_empty())
        .or(shared)?;
    Some(if address.contains("://") {
        address.to_owned()
    } else {
        format!("http://{address}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_protocol_and_applies_windows_exclusions() {
        let https = Url::parse("https://api.example.com/v1/models").unwrap();
        let http = Url::parse("http://intranet/").unwrap();
        let split = "http=proxy:80;HTTPS=proxy:443";
        assert_eq!(
            manual_proxy(&https, split, "<local>").as_deref(),
            Some("http://proxy:443")
        );
        assert_eq!(manual_proxy(&http, split, "<local>"), None);
        assert_eq!(
            manual_proxy(&https, split, "other.example.com;*.EXAMPLE.com"),
            None
        );
        assert_eq!(
            manual_proxy(&https, "proxy:8080", "").as_deref(),
            Some("http://proxy:8080")
        );
        assert_eq!(manual_proxy(&https, "http=proxy:80", ""), None);
    }
}
