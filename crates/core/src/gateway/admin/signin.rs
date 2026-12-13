//! Device authorization runs in the gateway's managed Codex profile. Only the
//! initiating key can poll or cancel it. Never return app-server messages.
use super::{Gateway, Response, StatusCode, failure, forbidden, keys::Access, ok, unknown};
use crate::{
    catalog::{self, ModelCatalog},
    codex_subscription::{self, Connection},
    config::{self, AccountSubscription},
};
use anyhow::Result;
use nextjson::{Value, json};
use std::{
    sync::{Arc, Weak},
    time::Duration,
};
use tokio::{
    sync::{Mutex, oneshot, watch},
    time::{Instant, sleep, timeout},
};

#[derive(Default)]
pub(in crate::gateway) struct Signins(Mutex<Option<Job>>);

struct Job {
    id: String,
    owner: String,
    policy: [u8; 32],
    started: Instant,
    status: watch::Receiver<&'static str>,
    cancel: Option<oneshot::Sender<()>>,
}

impl Job {
    fn belongs_to(&self, access: &Access) -> bool {
        self.owner == access.id && self.policy == access.policy_id()
    }

    fn view(&self) -> Response {
        let state = *self.status.borrow();
        let state = if state == "pending" && self.status.has_changed().is_err() {
            "failed"
        } else {
            state
        };
        ok(json!({"agent":"codex","id":self.id,"status":state}))
    }
}

// No settings lock is held while waiting for the user's approval. Recheck
// under that lock before publishing models from a completed authorization.
async fn authorized(
    gw: &Weak<Gateway>,
    access: &Arc<Access>,
    models: Option<ModelCatalog>,
) -> Result<bool> {
    let Some(gw) = gw.upgrade() else {
        return Ok(false);
    };
    let access = access.clone();
    tokio::task::spawn_blocking(move || {
        let guard = config::settings_lock(&gw.root)?;
        if !access.check_admin_locked(&gw.root, "")? {
            return Ok(false);
        }
        if let Some(models) = models {
            catalog::sync_subscription_models_locked(&gw.root, AccountSubscription::Codex, models)?;
            drop(guard);
            catalog::publish_catalog(&gw.root, &gw)?;
        }
        Ok(true)
    })
    .await?
}

fn track<F: Future<Output = Result<Option<ModelCatalog>>> + Send + 'static>(
    gw: Weak<Gateway>,
    access: Arc<Access>,
    id: String,
    finish: impl FnOnce(oneshot::Receiver<()>) -> F,
) -> Job {
    let (cancel, cancelled) = oneshot::channel();
    let (tx, status) = watch::channel("pending");
    let job = Job {
        id,
        owner: access.id.clone(),
        policy: access.policy_id(),
        started: Instant::now(),
        status,
        cancel: Some(cancel),
    };
    let pending = finish(cancelled);
    tokio::spawn(async move {
        tokio::pin!(pending);
        let state = loop {
            tokio::select! {
                result = &mut pending => break match result {
                    Ok(Some(models)) => match authorized(&gw, &access, Some(models)).await {
                        Ok(true) => "complete",
                        Ok(false) => "cancelled",
                        Err(_) => "failed",
                    },
                    Ok(None) => "cancelled",
                    Err(_) => "failed",
                },
                _ = tx.closed() => return,
                _ = sleep(Duration::from_secs(2)) => {
                    if !matches!(authorized(&gw, &access, None).await,Ok(true)) { break "cancelled"; }
                }
            }
        };
        tx.send_replace(state);
    });
    job
}

pub(super) async fn serve(
    gw: &Arc<Gateway>,
    access: Arc<Access>,
    route: &str,
    body: Option<Value>,
) -> Response {
    let unavailable = || {
        failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "Codex device authorization unavailable",
        )
    };
    let busy = || failure(StatusCode::CONFLICT, "sign-in already in progress");
    let Ok(mut slot) = gw.signins.0.try_lock() else {
        return busy();
    };
    let weak = Arc::downgrade(gw);
    if !matches!(authorized(&weak, &access, None).await, Ok(true)) {
        return forbidden();
    }
    if slot
        .as_ref()
        .is_some_and(|job| job.started.elapsed() > Duration::from_secs(1200))
    {
        *slot = None;
    }
    if route != "signin" {
        let Some(job) = slot.as_mut().filter(|j| j.belongs_to(&access)) else {
            return unknown();
        };
        if route == format!("signin/{}", job.id) && body.is_none() {
            return job.view();
        }
        if route != format!("signin/{}/cancel", job.id) || body.is_none() {
            return unknown();
        }
        if !body
            .as_ref()
            .is_some_and(|b| b.as_object().is_some_and(|m| m.is_empty()))
        {
            return failure(StatusCode::BAD_REQUEST, "expected empty object");
        }
        if let Some(cancel) = job.cancel.take() {
            let _ = cancel.send(());
        }
        if *job.status.borrow() == "pending" {
            let _ = timeout(Duration::from_secs(2), job.status.changed()).await;
        }
        return job.view();
    }
    let Some(body) = body else { return unknown() };
    if !body.as_object().is_some_and(|m| m.len() == 1)
        || !matches!(
            body.get("agent").and_then(Value::as_str),
            Some("codex" | "chatgpt")
        )
    {
        return failure(
            StatusCode::BAD_REQUEST,
            "expected a Codex device sign-in request",
        );
    }
    if slot
        .as_ref()
        .is_some_and(|j| j.status.has_changed().is_ok() && *j.status.borrow() == "pending")
    {
        return busy();
    }
    let mut random = [0u8; 16];
    if getrandom::fill(&mut random).is_err() {
        return unavailable();
    }
    let id = hex::encode(random);
    let Ok(Ok(connection)) = timeout(
        Duration::from_secs(60),
        codex_subscription::connect(&gw.root, true),
    )
    .await
    else {
        return unavailable();
    };
    match connection {
        Connection::Ready(models) => match authorized(&weak, &access, Some(models)).await {
            Ok(true) => {
                let (_, status) = watch::channel("complete");
                *slot = Some(Job {
                    id: id.clone(),
                    owner: access.id.clone(),
                    policy: access.policy_id(),
                    started: Instant::now(),
                    status,
                    cancel: None,
                });
                ok(json!({"agent":"codex","id":id,"status":"complete"}))
            }
            Ok(false) => forbidden(),
            Err(_) => unavailable(),
        },
        Connection::Authorize(auth, login) => {
            if !matches!(authorized(&weak, &access, None).await, Ok(true)) {
                return forbidden();
            }
            *slot = Some(track(weak, access, id.clone(), |cancel| {
                login.finish(cancel)
            }));
            ok(json!({"agent":"codex","id":id,"status":"pending","url":auth.url,"code":auth.code}))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::{self, keys};

    #[tokio::test]
    async fn pending_signin_checks_issuer_cancellation_and_revocation_before_publish() -> Result<()>
    {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let gw = gateway::router(
            config::load(root)?,
            config::token(root)?,
            Default::default(),
            root,
        )?;
        let administrator = |name: &str| -> Result<_> {
            let created = keys::manage(root, "add", "", name, vec![], vec![])?;
            keys::manage(
                root,
                "admin",
                created["id"].as_str().unwrap(),
                "local",
                vec![],
                vec![],
            )?;
            Ok(created["key"].as_str().unwrap().to_owned())
        };
        let first = keys::authenticate(&gw, administrator("one")?.as_bytes())
            .await
            .unwrap();
        let second = keys::authenticate(&gw, administrator("two")?.as_bytes())
            .await
            .unwrap();
        let start = || {
            let (send, done) = oneshot::channel();
            let job = track(
                Arc::downgrade(&gw),
                first.clone(),
                "job".into(),
                |cancel| async move {
                    tokio::select! {
                        _ = cancel => Ok(None),
                        _ = done => Ok(Some(ModelCatalog{models:vec!["test-model".into()],..Default::default()})),
                    }
                },
            );
            (job, send)
        };
        let (job, _pending) = start();
        let status = job.status.clone();
        *gw.signins.0.lock().await = Some(job);
        assert_eq!(
            serve(&gw, second, "signin/job", None).await.status.as_u16(),
            404
        );
        assert_eq!(
            serve(&gw, first.clone(), "signin/job", None)
                .await
                .status
                .as_u16(),
            200
        );
        assert_eq!(
            serve(&gw, first.clone(), "signin/job/cancel", Some(json!({})))
                .await
                .status
                .as_u16(),
            200
        );
        assert_eq!(*status.borrow(), "cancelled");
        let (mut job, done) = start();
        keys::manage(root, "admin", &first.id, "off", vec![], vec![])?;
        done.send(()).unwrap();
        timeout(Duration::from_secs(5), job.status.changed()).await??;
        assert_eq!(*job.status.borrow(), "cancelled");
        assert!(config::load(root)?.providers.is_empty());
        keys::manage(root, "admin", &first.id, "local", vec![], vec![])?;
        let (mut job, done) = start();
        done.send(()).unwrap();
        timeout(Duration::from_secs(5), job.status.changed()).await??;
        assert_eq!(*job.status.borrow(), "complete");
        assert_eq!(
            gw.source_configuration().providers[0].models,
            ["test-model"]
        );
        Ok(())
    }
}
