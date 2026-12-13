use crate::exchange::{IntoResponse, Response};
use courierust::courierust_http::{HeaderMap, HeaderName, HeaderValue, StatusCode};

pub(super) fn preflight(headers: &HeaderMap) -> Response {
    let method = headers
        .get("access-control-request-method")
        .and_then(|v| v.to_str().ok());
    if !matches!(method, Some("GET" | "POST" | "OPTIONS")) {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    let out = &mut response.headers;
    let mut requested = Vec::new();
    for value in headers.get_all("access-control-request-headers") {
        let Ok(value) = value.to_str() else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        for name in value.split(',').map(str::trim) {
            let Ok(name) = HeaderName::from_bytes(name.as_bytes()) else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            requested.push(name);
        }
    }
    if !requested.is_empty() {
        let names = requested
            .iter()
            .map(HeaderName::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        out.insert(
            "access-control-allow-headers".into(),
            HeaderValue::from_bytes(names.as_bytes()).expect("valid header names"),
        );
    }
    out.insert(
        "access-control-allow-methods".into(),
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    out.insert(
        "access-control-max-age".into(),
        HeaderValue::from_static("600"),
    );
    if headers
        .get("access-control-request-private-network")
        .is_some_and(|v| v.as_bytes() == b"true")
    {
        out.insert(
            "access-control-allow-private-network".into(),
            HeaderValue::from_static("true"),
        );
    }
    out.append("vary".into(), HeaderValue::from_static("Access-Control-Request-Method, Access-Control-Request-Headers, Access-Control-Request-Private-Network"));
    response
}
