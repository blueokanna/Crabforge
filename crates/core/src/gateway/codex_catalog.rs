//! Serve the same model records as a local Codex profile. Older clients
//! reject an oversized document, so truncate at a complete entry boundary.
use super::{Gateway, keys::Access};
use crate::exchange::{IntoResponse, Response};

const LEGACY_LIMIT: usize = 1 << 20;

fn modern(query: Option<&str>) -> bool {
    let Some(query) = query else {
        return false;
    };
    let mut versions =
        url::form_urlencoded::parse(query.as_bytes()).filter(|(k, _)| k == "client_version");
    let Some((_, value)) = versions.next() else {
        return false;
    };
    if versions.next().is_some() {
        return false;
    }
    semver::Version::parse(&value).is_ok_and(|v| v >= semver::Version::new(0, 166, 0))
}

fn encode<'a>(
    ids: impl Iterator<Item = &'a str>,
    limit: usize,
    metadata: impl Fn(&str) -> super::NativeProtocols,
) -> Response {
    let mut body = br#"{"models":["#.to_vec();
    let mut omitted = 0usize;
    for (index, id) in ids.enumerate() {
        if omitted != 0 {
            omitted += 1;
            continue;
        }
        let model = crate::client_setup::codex_catalog_entry(id, index + 1, metadata(id));
        let Ok(bytes) = nextjson::to_vec(&model) else {
            return super::failure(
                courierust::courierust_http::StatusCode::INTERNAL_SERVER_ERROR,
                "failed to encode Codex catalog",
            );
        };
        if body.len() + usize::from(index > 0) + bytes.len() + 2 > limit {
            omitted = 1;
            continue;
        }
        if index > 0 {
            body.push(b',');
        }
        body.extend_from_slice(&bytes);
    }
    body.extend_from_slice(b"]}");
    let mut response = (
        [
            ("content-type", "application/json"),
            ("cache-control", "private, no-store"),
        ],
        body,
    )
        .into_response();
    if omitted != 0 {
        for name in ["x-magpie-left-out", "x-crabforge-left-out"] {
            response
                .headers
                .insert(name.into(), omitted.to_string().into());
        }
    }
    response
}

pub(super) fn response(gw: &Gateway, access: &Access, query: Option<&str>) -> Response {
    let limit = if modern(query) {
        usize::MAX
    } else {
        LEGACY_LIMIT
    };
    encode(
        access.agent_catalog(gw).map(|(name, _)| name),
        limit,
        |name| {
            let id = access.original(name);
            gw.routes[id]
                .protocols()
                .expect("listed route")
                .for_agent(&gw.config, "codex", id)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn legacy_catalog_keeps_the_longest_complete_prefix() {
        assert!(modern(Some("client_version=0.166.0")));
        assert!(!modern(Some("client_version=0.165.99")));
        assert!(!modern(Some("client_version=1.0&client_version=0.160.0")));
        let ids = ["model/中文", "model/\"quoted\"", "model/c"];
        let info = super::super::NativeProtocols::group(
            crate::config::GroupContext::Fixed(8192.try_into().unwrap()),
            std::iter::empty(),
        );
        let expected = encode(ids[..2].iter().copied(), usize::MAX, |_| info)
            .into_wire()
            .body
            .read(usize::MAX)
            .await
            .unwrap();
        let capped = encode(ids.into_iter(), expected.len(), |_| info);
        assert_eq!(
            capped
                .headers
                .get("x-magpie-left-out")
                .unwrap()
                .to_str()
                .unwrap(),
            "1"
        );
        assert_eq!(
            capped.into_wire().body.read(usize::MAX).await.unwrap(),
            expected
        );
        let smaller = encode(ids.into_iter(), expected.len() - 1, |_| info);
        assert_eq!(
            smaller
                .headers
                .get("x-crabforge-left-out")
                .unwrap()
                .to_str()
                .unwrap(),
            "2"
        );
        let data: nextjson::Value =
            nextjson::from_slice(&smaller.into_wire().body.read(usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(data["models"][0]["slug"].as_str(), Some(ids[0]));
        assert_eq!(data["models"][0]["context_window"].as_u64(), Some(8192));
    }
}
