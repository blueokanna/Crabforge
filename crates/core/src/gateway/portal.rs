//! Static self-service page. Only the authenticated API can see client data.
use super::{Gateway, failure, json_response, keys::Access};
use axum_core::response::{IntoResponse, Response};
use http::{StatusCode, header};
use nextjson::json;
use std::time::Duration;
use tokio::sync::Semaphore;

pub(super) fn asset(path: &str) -> Option<Response> {
    let (mime, body) = match path {
        "me" | "me/" => (
            "text/html; charset=utf-8",
            include_str!("portal/index.html"),
        ),
        "me/app.js" => (
            "text/javascript; charset=utf-8",
            include_str!("portal/app.js"),
        ),
        "me/style.css" => ("text/css; charset=utf-8", include_str!("portal/style.css")),
        _ => return None,
    };
    Some(([
        (header::CONTENT_TYPE,mime),
        (header::CACHE_CONTROL,"no-store"),
        (header::CONTENT_SECURITY_POLICY,"default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"),
        (header::REFERRER_POLICY,"no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS,"nosniff"),
        (header::X_FRAME_OPTIONS,"DENY"),
    ],body).into_response())
}

pub(super) async fn summary(gw: &Gateway, access: &Access) -> Response {
    static READERS: Semaphore = Semaphore::const_new(8);
    let Ok(_slot) = READERS.try_acquire() else {
        return failure(StatusCode::TOO_MANY_REQUESTS, "client usage busy");
    };
    let usage = if let Some(writer) = &gw.journal {
        match tokio::time::timeout(
            Duration::from_secs(30),
            writer.clients.get(&gw.root, &access.id),
        )
        .await
        {
            Ok(Ok(totals)) => Some(totals),
            _ => return failure(StatusCode::SERVICE_UNAVAILABLE, "usage history unavailable"),
        }
    } else {
        None
    };
    let Ok(state) = access.status(gw).await else {
        return failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "gateway key budget unavailable",
        );
    };
    if !access.can_publish(gw).await {
        return super::keys::forbidden();
    }
    let models = if access.read_only {
        Vec::new()
    } else {
        gw.listed_ids()
            .filter(|id| access.lists(gw, gw.routes[*id]))
            .collect()
    };
    let mut limits = state["limits"].clone();
    // A limit may name a provider hidden behind a routing group. Never
    // disclose those targets to the page, even for a model-specific cap.
    if let Some(rows) = limits.as_array_mut() {
        for row in rows {
            if let Some(obj) = row.as_object_mut() {
                let scoped = obj
                    .remove("models")
                    .is_some_and(|m| m.as_array().is_some_and(|a| !a.is_empty()));
                obj.insert("scoped".into(), json!(scoped));
            }
        }
    }
    let mut response = json_response(
        StatusCode::OK,
        &json!({"models":models,"limits":limits,"usage":usage,"readOnly":access.read_only,
            "maxConcurrency":state["maxConcurrency"],"maxSessions":state["maxSessions"],"masking":state["masking"]}),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        http::HeaderValue::from_static("private, no-store"),
    );
    response
}
