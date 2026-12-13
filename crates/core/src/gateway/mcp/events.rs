//! Stream library changes without exposing server names or configuration.
use super::{Access, Config, Gateway, Route, failure, session::session_key};
use axum_core::{
    body::Body,
    response::{IntoResponse, Response},
};
use bytes::Bytes;
use http::{HeaderMap, StatusCode, header};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, convert::Infallible, sync::Arc, time::Duration};
use tokio::time::Instant;

const HEARTBEAT: Duration = Duration::from_secs(25);
const CHANGED: Bytes = Bytes::from_static(
    b"data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/tools/list_changed\"}\n\n",
);
const COMMENT: Bytes = Bytes::from_static(b": crabforge\n\n");

pub(super) fn accepts(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|s| s.split(','))
        .any(|item| {
            let mut parts = item.split(';');
            parts
                .next()
                .is_some_and(|s| s.trim().eq_ignore_ascii_case("text/event-stream"))
                && parts.all(|s| {
                    !s.trim().split_once('=').is_some_and(|(key, value)| {
                        key.trim().eq_ignore_ascii_case("q")
                            && value
                                .trim()
                                .parse::<f32>()
                                .map_or(true, |q| !(q > 0. && q <= 1.))
                    })
                })
        })
}

fn add(hash: &mut Sha256, name: &str, version: &[u8; 32]) {
    hash.update((name.len() as u64).to_le_bytes());
    hash.update(name);
    hash.update(version);
}

pub(super) fn subscribe(
    gw: &Gateway,
    route: Route<'_>,
    access: &Arc<Access>,
    servers: &BTreeMap<String, Config>,
    all_tools: bool,
    network: bool,
    owner: bool,
) -> Response {
    let Ok(permit) = gw.mcp.capacity.subscriptions.clone().try_acquire_owned() else {
        return failure(StatusCode::TOO_MANY_REQUESTS, "MCP event streams busy");
    };
    let (scope, single) = match route {
        Route::Hub(scope) => (scope.map(str::to_owned), None),
        Route::Server(name) => (None, Some(name.to_owned())),
        Route::Directory
        | Route::Builtins(_)
        | Route::Memory(_)
        | Route::Sessions(_)
        | Route::Settings(_)
        | Route::ImageFile(_)
        | Route::Generation(_)
        | Route::Web(_)
        | Route::Vision(_) => {
            unreachable!()
        }
    };
    let mut hasher = Sha256::new();
    hasher.update([u8::from(all_tools && single.is_none())]);
    for (name, config) in servers {
        let Ok(version) = config.fingerprint() else {
            return failure(StatusCode::SERVICE_UNAVAILABLE, "MCP library unavailable");
        };
        add(&mut hasher, name, &version);
    }
    let mut previous = hasher.finalize();
    let mut revision = gw.mcp.log.latest();
    let (subscriber, mut changes) = gw.mcp.subscribe(&gw.root, access);
    let access = access.clone();
    let stream = async_stream::stream! {
        let _permit = permit;
        let mut next_beat = Instant::now() + HEARTBEAT;
        yield Ok::<_, Infallible>(COMMENT);
        loop {
            tokio::select! {
                biased;
                _ = subscriber.stopped.cancelled() => break,
                change = changes.changed() => if change.is_err() {break;},
            }
            // Never hold the watch borrow across a network write.
            let (current,latest) = {
                let Some(snapshot) = changes.borrow_and_update().clone() else { continue };
                // A client that connected during the monitor's registry read
                // must wait for a tick that checked its credentials.
                if !snapshot.checked(&subscriber) { continue; }
                if subscriber.stopped.is_cancelled() || network && !snapshot.share_lan { break; }
                let mut latest=revision;
                let mut digest = Sha256::new();
                digest.update([u8::from(snapshot.all_tools && single.is_none())]);
                for (name, version) in snapshot.live.visible(scope.as_deref(),owner) {
                    if access.server(name) && single.as_deref().is_none_or(|id| id == name) {
                        add(&mut digest, name, version);
                        if !snapshot.revisions.is_empty() {
                            let key=session_key(&access,name,scope.as_deref(),version);
                            if let Some(&changed)=snapshot.revisions.get(&key) {latest=latest.max(changed);}
                        }
                    }
                }
                (digest.finalize(),latest)
            };
            if current != previous || latest > revision {
                previous = current;
                revision = latest;
                yield Ok(CHANGED);
            } else if Instant::now() >= next_beat {
                yield Ok(COMMENT);
            } else {
                continue;
            }
            next_beat = Instant::now() + HEARTBEAT;
        }
    };
    (
        [(header::CONTENT_TYPE, "text/event-stream")],
        Body::from_stream(stream),
    )
        .into_response()
}
