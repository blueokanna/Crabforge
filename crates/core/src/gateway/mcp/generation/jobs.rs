use super::{
    Access, Availability, Choice, Gateway, IMAGE, Kind, Route, Settings, Target, WAIT,
    files::Image, result, tool_error, tool_settings,
};
use crate::exchange::Response;
use nextjson::json;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use tokio::{
    sync::watch,
    time::{Instant, timeout},
};
use tokio_util::sync::CancellationToken;

const KEEP: Duration = Duration::from_secs(3600);
const MAX_BYTES: usize = 256 * 1024 * 1024;
const MAX_JOBS: usize = 128;

#[derive(Default)]
pub(in crate::gateway::mcp) struct Store(Mutex<VecDeque<Arc<Job>>>);

pub(super) enum Output {
    Failed(&'static str),
    Rejected(courierust::courierust_http::StatusCode),
    Images(Vec<Arc<Image>>),
    Video(String),
}

pub(super) struct Job {
    id: String,
    owner: (String, [u8; 32]),
    pub(super) kind: Kind,
    pub(super) route: String,
    served: OnceLock<(String, String)>,
    configured: String,
    pub(super) cancel: CancellationToken,
    done: watch::Sender<Option<(Instant, Arc<Output>)>>,
}

impl Store {
    pub(in crate::gateway::mcp) fn clear(&self) {
        for job in self.0.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            job.cancel.cancel();
        }
    }

    pub(super) fn insert(&self, job: Arc<Job>) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(job);
        self.prune();
    }

    pub(in crate::gateway::mcp) fn prune(&self) {
        let mut jobs = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if jobs.is_empty() {
            return;
        }
        let mut bytes = 0;
        jobs.retain(|job| {
            if job.expired() {
                return false;
            }
            bytes += job.bytes();
            true
        });
        while jobs.len() > MAX_JOBS || bytes > MAX_BYTES {
            // An outstanding job cannot be evicted to make room for a
            // completed file. Its generation permit already bounds it.
            let Some(i) = jobs.iter().position(|job| job.done.borrow().is_some()) else {
                break;
            };
            let old = jobs.remove(i).unwrap();
            bytes = bytes.saturating_sub(old.bytes());
            old.cancel.cancel();
        }
    }

    pub(super) fn find(&self, id: &str, access: &Access) -> Option<Arc<Job>> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|j| j.id == id && j.owned(access) && !j.expired())
            .cloned()
    }

    pub(super) fn video(&self, id: &str, access: &Access) -> Option<Arc<Job>> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|j| {
                j.kind == Kind::Video
                    && j.owned(access)
                    && !j.expired()
                    && matches!(j.output().as_deref(),Some(Output::Video(video)) if video == id)
            })
            .cloned()
    }
}

impl Job {
    pub(super) fn new(
        kind: Kind,
        access: &Access,
        choice: Choice<'_>,
        cfg: &Settings,
    ) -> Option<Arc<Self>> {
        let mut id = [0; 16];
        getrandom::fill(&mut id).ok()?;
        Some(Arc::new(Self {
            id: format!("gen_{}", hex::encode(id)),
            owner: (access.id.clone(), access.policy_id()),
            kind,
            route: choice.id.to_owned(),
            served: OnceLock::new(),
            configured: kind.setting(cfg).into(),
            cancel: CancellationToken::new(),
            done: watch::channel(None).0,
        }))
    }

    fn owned(&self, access: &Access) -> bool {
        self.owner.0 == access.id && self.owner.1 == access.policy_id()
    }

    pub(super) fn served(&self, gw: &Gateway, target: Target) {
        let provider = &gw.config.providers[target.provider];
        let model = &provider.models[target.model];
        let _ = self.served.set((
            format!("{}/{model}", provider.id),
            provider.original_id(model).to_owned(),
        ));
    }

    fn available(&self, gw: &Gateway, access: &Access, cfg: &Settings) -> bool {
        if cfg.image_gen == "off"
            || self.kind.setting(cfg) != self.configured
            || !access.tool(IMAGE, self.kind.tool())
        {
            return false;
        }
        // The grant digest includes aliases. A retained job needs only its
        // original route and served leaf, even on a very large catalog.
        let Some(&route) = gw.routes.get(&self.route) else {
            return false;
        };
        if !access.lists(gw, route)
            || gw.skip_in_sorted_catalog.contains(&self.route)
                && !gw.ordered_group_refs.contains(&self.route)
        {
            return false;
        }
        let policy = self.kind.policy(cfg, false);
        let Some((id, vendor)) = self.served.get() else {
            return !matches!(
                policy.availability(gw, access, route, &cfg.group_picks),
                Availability::Unavailable
            );
        };
        let Some(&Route::Model(target)) = gw.routes.get(id) else {
            return false;
        };
        let p = &gw.config.providers[target.provider];
        if !access.allowed_provider(target.provider)
            || p.original_id(&p.models[target.model]) != vendor
            || !policy.accepts(gw, target)
            || !gw.lanes.tool_current(&gw.config, target)
        {
            return false;
        }
        match route {
            Route::Group { index, .. } => gw.group_has(index, Some(&cfg.group_picks), |t| {
                t.provider == target.provider && t.model == target.model
            }),
            Route::Model(_) => access.allows(gw, Route::Model(target)),
            Route::Disabled => false,
        }
    }

    fn expired(&self) -> bool {
        self.cancel.is_cancelled()
            || self
                .done
                .borrow()
                .as_ref()
                .is_some_and(|(made, _)| made.elapsed() >= KEEP)
    }

    fn bytes(&self) -> usize {
        match self.output().as_deref() {
            Some(Output::Images(images)) => images.iter().map(|i| i.len).sum(),
            _ => 0,
        }
    }

    pub(super) fn complete(&self, output: Output) {
        self.done
            .send_replace(Some((Instant::now(), Arc::new(output))));
    }

    pub(super) async fn wait(&self) {
        let mut rx = self.done.subscribe();
        tokio::select! {
            _ = self.cancel.cancelled() => (),
            _ = timeout(WAIT,rx.wait_for(Option::is_some)) => (),
        }
    }

    fn output(&self) -> Option<Arc<Output>> {
        self.done.borrow().as_ref().map(|(_, v)| v.clone())
    }

    pub(super) fn has_files(&self) -> bool {
        matches!(
            self.output().as_deref(),
            Some(Output::Images(_) | Output::Video(_))
        )
    }

    pub(super) fn image(&self, index: usize) -> Option<Arc<Image>> {
        if let Output::Images(files) = self.output()?.as_ref() {
            files.get(index).cloned()
        } else {
            None
        }
    }

    pub(super) async fn current(&self, gw: &Gateway, access: &Access, network: bool) -> bool {
        if !self.owned(access) || self.expired() || gw.mcp.shutdown.is_cancelled() {
            return false;
        }
        let Some(cfg) = tool_settings(gw, false).await else {
            return false;
        };
        (!network || cfg.share_lan)
            && self.available(gw, access, &cfg)
            && access.can_publish(gw).await
            && !self.expired()
    }

    pub(super) async fn reply(&self, id: &nextjson::Value, base: String, brand: &str) -> Response {
        let Some(output) = self.output() else {
            let text = format!(
                "Generation is pending. Call generation_result with id {}.",
                self.id
            );
            return result(
                id,
                json!({"isError":false,"content":[{"type":"text","text":text}],"_meta":{"usemagpie.ai/pending":self.id}}),
            );
        };
        match output.as_ref() {
            Output::Failed(message) => tool_error(id, message),
            Output::Rejected(status) => tool_error(
                id,
                &format!("Generation request failed (HTTP {})", status.as_u16()),
            ),
            Output::Video(video) => {
                let url = format!("{base}/v1/videos/{video}/content");
                let text =
                    format!("Video ready. Download with the same gateway credential.\n{url}");
                result(
                    id,
                    json!({"isError":false,"content":[{"type":"text","text":text}],"_meta":{"usemagpie.ai/files":[{"url":url}]}}),
                )
            }
            Output::Images(images) => {
                let images = images.clone();
                let prefix = format!("{base}/mcp/{brand}/image/files/{}", self.id);
                let rpc_id = id.clone();
                tokio::task::spawn_blocking(move || super::files::reply(&rpc_id, images, &prefix))
                    .await
                    .unwrap_or_else(|_| tool_error(id, "Cannot read generated images"))
            }
        }
    }
}
