//! Serialize calls on each initialized server. Dropping an interrupted
//! exchange discards its transport so late replies cannot reach another call.
use super::{
    Access, Config, Dispatch, VERSIONS,
    about::Card,
    library, search,
    transport::{ChangeLog, Changes, Connections, Transport},
};
use anyhow::{Context, Result, ensure};
use nextjson::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::ControlFlow,
    path::Path,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{Mutex as AsyncMutex, Semaphore, watch},
    time::{Instant, sleep, timeout},
};
use tokio_util::sync::CancellationToken;

const CAPACITY: usize = 32;

struct Session {
    generation: u64,
    listed_at: Option<u64>,
    card: Arc<Card>,
    server: String,
    scope: Option<String>,
    fingerprint: [u8; 32],
    transport: Transport,
    sequence: u64,
    touched: Instant,
    idle: Option<Duration>,
}

impl Session {
    fn expired(&self) -> bool {
        self.idle.is_some_and(|max| self.touched.elapsed() >= max)
    }
}

type Caller = (String, [u8; 32]);

// A watch receiver can skip intermediate values under backpressure. Revocation
// belongs to the subscription and must outlive any individual catalog snapshot.
pub(super) struct Subscriber {
    caller: Caller,
    pub stopped: CancellationToken,
}

struct Slot {
    caller: Caller,
    changes: Changes,
    saved: AsyncMutex<Option<Session>>,
}

pub(super) fn session_key(
    access: &Access,
    server: &str,
    scope: Option<&str>,
    fingerprint: &[u8; 32],
) -> [u8; 32] {
    // Server names and scope paths cannot contain NUL. Fingerprints and
    // policy digests are fixed width. Avoid serializing credentials here.
    Sha256::new()
        .chain_update(access.policy_id())
        .chain_update(&access.id)
        .chain_update([0])
        .chain_update(server)
        .chain_update([0])
        .chain_update(scope.unwrap_or_default())
        .chain_update(fingerprint)
        .finalize()
        .into()
}

// Share capacity across catalog reloads of one gateway. Independent gateways
// have separate session pools and must not consume each other's slots.
pub(super) struct Capacity {
    pub inputs: Semaphore,
    pub dispatches: Arc<Semaphore>,
    pub session_scans: Arc<Semaphore>,
    pub images: Arc<Semaphore>,
    pub pages: Arc<Semaphore>,
    pub subscriptions: Arc<Semaphore>,
}

impl Default for Capacity {
    fn default() -> Self {
        Self {
            inputs: Semaphore::new(8),
            dispatches: Arc::new(Semaphore::new(8)),
            session_scans: Arc::new(Semaphore::new(2)),
            images: Arc::new(Semaphore::new(2)),
            pages: Arc::new(Semaphore::new(2)),
            subscriptions: Arc::new(Semaphore::new(16)),
        }
    }
}

#[derive(Default)]
pub(in crate::gateway) struct Sessions {
    pub(super) capacity: Capacity,
    pub(super) memory_clients: super::memory::Clients,
    pub(super) questions: super::elicitation::Registry,
    pub(super) media_jobs: super::generation::Store,
    connections: std::sync::OnceLock<Arc<Connections>>,
    pub(super) public_web: std::sync::OnceLock<crate::upstream::ForwardClient>,
    pub(super) searches: super::web::SearchPool,
    pub(super) log: Arc<ChangeLog>,
    catalogs: Mutex<search::Cache>,
    generation: AtomicU64,
    pool: Mutex<BTreeMap<[u8; 32], Arc<Slot>>>,
    subscribers: Mutex<Vec<Weak<Subscriber>>>,
    pub(super) shutdown: CancellationToken,
    active: Mutex<Vec<Arc<Invocation>>>,
    cleanup: std::sync::OnceLock<watch::Sender<Option<Arc<Snapshot>>>>,
}

pub(super) struct Snapshot {
    pub live: library::LiveServers,
    pub all_tools: bool,
    pub share_lan: bool,
    checked: Vec<Weak<Subscriber>>,
    pub revisions: BTreeMap<[u8; 32], u64>,
}

impl Snapshot {
    pub(super) fn checked(&self, subscriber: &Arc<Subscriber>) -> bool {
        self.checked
            .iter()
            .any(|s| s.as_ptr() == Arc::as_ptr(subscriber))
    }
}

struct Invocation {
    key: [u8; 32],
    cancel: CancellationToken,
}

pub(super) struct Pending<'a> {
    sessions: &'a Sessions,
    invocation: Arc<Invocation>,
}

impl Pending<'_> {
    pub(super) fn cancellation(&self) -> CancellationToken {
        self.invocation.cancel.clone()
    }

    pub(super) async fn cancelled(&self) {
        self.invocation.cancel.cancelled().await;
    }
}

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        self.invocation.cancel.cancel();
        self.sessions
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|v| !Arc::ptr_eq(v, &self.invocation));
    }
}

impl Sessions {
    pub(super) fn begin(&self, key: [u8; 32]) -> Pending<'_> {
        let invocation = Arc::new(Invocation {
            key,
            cancel: CancellationToken::new(),
        });
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(invocation.clone());
        Pending {
            sessions: self,
            invocation,
        }
    }

    pub(super) fn cancel(&self, key: [u8; 32]) {
        // Stateless clients can share a key and reuse IDs. Never guess which
        // invocation a notification meant when more than one matches.
        let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let mut matches = active.iter().filter(|v| v.key == key);
        if let Some(only) = matches.next()
            && matches.next().is_none()
        {
            only.cancel.cancel();
        }
    }

    pub(in crate::gateway) fn shutdown(&self) {
        self.shutdown.cancel();
        self.stop_all();
    }

    pub(super) fn stop_all(&self) {
        self.memory_clients.clear();
        self.questions.clear();
        self.media_jobs.clear();
        for subscriber in self
            .subscribers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .filter_map(|s| s.upgrade())
        {
            subscriber.stopped.cancel();
        }
        if let Some(changes) = self.cleanup.get() {
            changes.send_replace(None);
        }
        for invocation in self.active.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            invocation.cancel.cancel();
        }
        self.pool.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *self.catalogs.lock().unwrap_or_else(|e| e.into_inner()) = search::Cache::default();
    }

    pub(super) fn subscribe(
        self: &Arc<Self>,
        root: &Path,
        access: &Access,
    ) -> (Arc<Subscriber>, watch::Receiver<Option<Arc<Snapshot>>>) {
        let subscriber = Arc::new(Subscriber {
            caller: (access.id.clone(), access.policy_id()),
            stopped: self.shutdown.child_token(),
        });
        let mut subscribers = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
        subscribers.retain(|s| s.strong_count() > 0);
        subscribers.push(Arc::downgrade(&subscriber));
        (subscriber, self.monitor(root).subscribe())
    }

    pub(super) fn monitor(self: &Arc<Self>, root: &Path) -> &watch::Sender<Option<Arc<Snapshot>>> {
        self.cleanup.get_or_init(|| {
            let (tx, _) = watch::channel(None);
            let changes = tx.clone();
            let weak = Arc::downgrade(self);
            let shutdown = self.shutdown.clone();
            let root = root.to_owned();
            tokio::spawn(async move {
                loop {
                    let watching = changes.receiver_count() > 0;
                    tokio::select! {
                        _ = shutdown.cancelled() => break,
                        _ = sleep(Duration::from_secs(if watching { 2 } else { 5 })) => (),
                    }
                    let Some(sessions) = weak.upgrade() else {
                        break;
                    };
                    sessions.media_jobs.prune();
                    sessions
                        .catalogs
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .prune();
                    if changes.receiver_count() == 0
                        && sessions
                            .pool
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .is_empty()
                    {
                        changes.send_if_modified(|snapshot| snapshot.take().is_some());
                        continue;
                    }
                    let subscribers: Vec<_> = sessions
                        .subscribers
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .iter()
                        .filter_map(Weak::upgrade)
                        .filter(|s| !s.stopped.is_cancelled())
                        .collect();
                    let mut callers: BTreeSet<_> =
                        subscribers.iter().map(|s| s.caller.clone()).collect();
                    callers.extend(
                        sessions
                            .pool
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .values()
                            .map(|s| s.caller.clone()),
                    );
                    let dir = root.clone();
                    let Ok(Some(Ok((live, all_tools, share_lan, revoked)))) =
                        tokio::task::spawn_blocking(move || {
                            super::settings(&dir).map(|s| {
                                library::LiveServers::read(&dir).map(|v| {
                                    (
                                        v,
                                        s.mcp_all_tools,
                                        s.share_lan,
                                        super::keys::revoked_mcp_callers(&dir, callers),
                                    )
                                })
                            })
                        })
                        .await
                    else {
                        sessions.stop_all();
                        continue;
                    };
                    if shutdown.is_cancelled() {
                        break;
                    }
                    let mut checked = Vec::with_capacity(subscribers.len());
                    for subscriber in subscribers {
                        if revoked.contains(&subscriber.caller) {
                            subscriber.stopped.cancel();
                        } else {
                            checked.push(Arc::downgrade(&subscriber));
                        }
                    }
                    let mut pool = sessions.pool.lock().unwrap_or_else(|e| e.into_inner());
                    pool.retain(|_, slot| {
                        Arc::strong_count(slot) > 1
                            || !revoked.contains(&slot.caller)
                                && slot.saved.try_lock().is_ok_and(|mut session| {
                                    session.as_mut().is_some_and(|s| {
                                        !s.expired()
                                            && !s.transport.closed()
                                            && live.permits(
                                                &s.server,
                                                s.scope.as_deref(),
                                                &s.fingerprint,
                                            )
                                    })
                                })
                    });
                    drop(pool);
                    if changes.receiver_count() == 0 {
                        changes.send_if_modified(|snapshot| snapshot.take().is_some());
                        continue;
                    }
                    let _ = changes.send(Some(Arc::new(Snapshot {
                        live,
                        all_tools,
                        share_lan,
                        checked,
                        revisions: sessions.log.snapshot(),
                    })));
                }
            });
            tx
        })
    }

    fn slot(self: &Arc<Self>, root: &Path, key: [u8; 32], access: &Access) -> Result<Arc<Slot>> {
        self.monitor(root);
        let mut pool = self.pool.lock().unwrap_or_else(|e| e.into_inner());
        ensure!(!self.shutdown.is_cancelled(), "MCP gateway stopped");
        if let Some(slot) = pool.get(&key) {
            return Ok(slot.clone());
        }
        if pool.len() >= CAPACITY {
            let oldest = pool
                .iter()
                .filter(|(_, slot)| Arc::strong_count(slot) == 1)
                .filter_map(|(k, slot)| {
                    Some((*k, slot.saved.try_lock().ok()?.as_ref().map(|s| s.touched)))
                })
                .min_by_key(|(_, time)| *time)
                .context("MCP sessions busy")?
                .0;
            pool.remove(&oldest);
        }
        let slot = Arc::new(Slot {
            caller: (access.id.clone(), access.policy_id()),
            changes: self.log.track(key),
            saved: AsyncMutex::default(),
        });
        pool.insert(key, slot.clone());
        Ok(slot)
    }
}

impl Dispatch {
    pub(super) fn card(&self, name: &str, cfg: &Config) -> Option<Arc<Card>> {
        let key = session_key(
            &self.access,
            name,
            self.agent.as_deref(),
            &cfg.fingerprint().ok()?,
        );
        let pool = self.gw.mcp.pool.lock().unwrap_or_else(|e| e.into_inner());
        let slot = pool.get(&key)?;
        let mut guard = slot.saved.try_lock().ok()?;
        let session = guard.as_mut()?;
        (session.listed_at == Some(slot.changes.revision())
            && !session.expired()
            && !session.transport.closed())
        .then(|| session.card.clone())
    }

    // A hit requires the same authorized set, initialized transports and
    // notification generations. A busy or expired transport is a cache miss.
    fn generations(&self) -> Option<search::Generations> {
        if self.servers.is_empty() || self.servers.len() > CAPACITY {
            return None;
        }
        let keys = self
            .servers
            .iter()
            .map(|(server, cfg)| {
                Some(session_key(
                    &self.access,
                    server,
                    self.agent.as_deref(),
                    &cfg.fingerprint().ok()?,
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        let pool = self.gw.mcp.pool.lock().unwrap_or_else(|e| e.into_inner());
        keys.into_iter()
            .map(|key| {
                let slot = pool.get(&key)?;
                let mut guard = slot.saved.try_lock().ok()?;
                let session = guard.as_mut()?;
                (!session.expired() && !session.transport.closed())
                    .then(|| (key, session.generation, slot.changes.revision()))
            })
            .collect()
    }

    pub(super) fn index(
        &self,
        definitions: &[search::Definition],
        generations: search::Generations,
    ) -> search::Index {
        let index = search::index(definitions);
        if !generations.is_empty() && generations.len() <= CAPACITY {
            self.gw
                .mcp
                .catalogs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .store(generations, index.clone());
        }
        index
    }

    pub(super) fn cached_index(&self) -> Option<search::Index> {
        let generations = self.generations()?;
        self.gw
            .mcp
            .catalogs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&generations)
    }

    pub(super) async fn search_index(&self) -> Result<(search::Index, bool)> {
        if let Some(index) = self.cached_index() {
            return Ok((index, true));
        }
        let (tools, generations) = self.discover().await?;
        let complete = generations.len() == self.servers.len();
        Ok((self.index(&tools, generations), complete))
    }

    pub(super) async fn exchange<T>(
        &self,
        server: &str,
        config: &Config,
        method: &str,
        params: Value,
        mut accept: impl FnMut(Value, &mut Arc<Card>) -> Result<ControlFlow<T, Value>>,
    ) -> Result<(T, search::Generation)> {
        let key = session_key(
            &self.access,
            server,
            self.agent.as_deref(),
            &config.fingerprint()?,
        );
        let slot = self.gw.mcp.slot(&self.gw.root, key, &self.access)?;
        let mut saved = slot.saved.lock().await;
        if saved
            .as_mut()
            .is_some_and(|s| s.expired() || s.transport.closed())
        {
            saved.take();
        }
        let mut params = params;
        let mut restartable = saved.is_some() && method == "tools/list";
        let mut session = match saved.take() {
            Some(active) => active,
            None => self.open(server, config, &slot.changes).await?,
        };
        // Capture before page one. A notification during pagination makes
        // the completed index stale, even if the last page succeeds.
        let revision = slot.changes.revision();
        loop {
            // Another request can hold this slot for an entire tool invocation.
            // Recheck both the library entry and the key just before submission.
            self.validate(server, config).await?;
            session.sequence += 1;
            match session
                .transport
                .request(
                    session.sequence,
                    method,
                    params,
                    (method == "tools/call" && self.client.is_some()).then_some((self, server)),
                )
                .await
            {
                Err(e) if restartable && e.is::<super::transport::Expired>() => {
                    drop(session);
                    session = self.open(server, config, &slot.changes).await?;
                    params = json!({});
                }
                Err(e) => return Err(e),
                // Keep the same transport and lock until the full catalog
                // passes validation. Cursors cannot follow a reconnect.
                Ok(reply) => match accept(reply, &mut session.card)? {
                    ControlFlow::Continue(page) => params = page,
                    ControlFlow::Break(result) => {
                        if method == "tools/call" {
                            self.validate(server, config).await?;
                        }
                        if method == "tools/list" {
                            session.listed_at = Some(revision);
                            session.generation =
                                self.gw.mcp.generation.fetch_add(1, Ordering::Relaxed) + 1;
                        }
                        let generation = (key, session.generation, revision);
                        session.touched = Instant::now();
                        *saved = Some(session);
                        return Ok((result, generation));
                    }
                },
            }
            restartable = false;
        }
    }

    async fn open(&self, server: &str, config: &Config, changes: &Changes) -> Result<Session> {
        self.validate(server, config).await?;
        let mut transport = timeout(
            Duration::from_secs(20),
            Transport::open(
                self.gw
                    .mcp
                    .connections
                    .get_or_init(|| Arc::new(Connections::new(self.gw.client.clone(), CAPACITY)))
                    .clone(),
                config,
                changes.clone(),
            ),
        )
        .await??;
        let initialized = timeout(
            Duration::from_secs(30),
            transport.request(
                1,
                "initialize",
                json!({
                    "protocolVersion":VERSIONS[0],"capabilities":{"elicitation":{"form":{},"url":{}}},
                    "clientInfo":{"name":"crabforge","version":env!("CARGO_PKG_VERSION")}
                }),
                None,
            ),
        )
        .await??;
        let version = initialized
            .get("protocolVersion")
            .and_then(Value::as_str)
            .filter(|v| VERSIONS.contains(v))
            .context("unsupported MCP protocol")?;
        let watch = initialized
            .pointer("/capabilities/tools/listChanged")
            .and_then(Value::as_bool)
            == Some(true);
        self.validate(server, config).await?;
        transport.initialized(version, watch).await?;
        Ok(Session {
            generation: 0,
            listed_at: None,
            // A server's free-form summary can name its other tools. Only
            // publish it when the caller can see the entire server.
            card: Arc::new(
                if config.disabled_tools.is_empty()
                    && (self.access.mcp.is_empty() || self.access.mcp.contains(server))
                {
                    Card::new(&initialized)
                } else {
                    Card::default()
                },
            ),
            server: server.to_owned(),
            scope: self.agent.clone(),
            fingerprint: config.fingerprint()?,
            transport,
            sequence: 1,
            touched: Instant::now(),
            idle: config.idle(),
        })
    }

    pub(super) async fn validate(&self, server: &str, config: &Config) -> Result<()> {
        let root = self.gw.root.clone();
        let access = self.access.clone();
        let agent = self.agent.clone();
        let network = self.network;
        let server = server.to_owned();
        let current = tokio::task::spawn_blocking(move || -> Result<_> {
            ensure!(
                super::settings(&root).is_some_and(|s| !network || s.share_lan),
                "MCP router disabled"
            );
            ensure!(access.current(&root)?, "MCP authorization changed");
            library::gateway_servers(&root, agent.as_deref())?
                .remove(&server)
                .context("MCP server removed")
        })
        .await??;
        ensure!(&current == config, "MCP server changed");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn skipped_watch_updates_cannot_restore_a_revoked_subscription() -> Result<()> {
        let home = tempfile::tempdir()?;
        std::fs::write(home.path().join("settings.json"), r#"{"mcp_router":true}"#)?;
        let sessions = Arc::new(Sessions::default());
        let (owner, mut watch) = sessions.subscribe(home.path(), &Access::default());
        watch.changed().await?;
        let mut removed = Access::default();
        removed.id = "removed".into();
        let (slow, mut skipped) = sessions.subscribe(home.path(), &removed);
        let (late, _events) = sessions.subscribe(home.path(), &Access::default());
        {
            let first = watch.borrow();
            let first = first.as_ref().unwrap();
            assert!(first.checked(&owner));
            assert!(!first.checked(&late));
        }
        watch.changed().await?;
        watch.changed().await?;
        assert!(watch.borrow().as_ref().unwrap().checked(&late));
        assert!(!skipped.borrow_and_update().as_ref().unwrap().checked(&slow));
        assert!(slow.stopped.is_cancelled());
        assert!(!owner.stopped.is_cancelled());
        sessions.stop_all();
        assert!(owner.stopped.is_cancelled() && late.stopped.is_cancelled());
        let (again, _) = sessions.subscribe(home.path(), &Access::default());
        assert!(!again.stopped.is_cancelled());
        sessions.shutdown();
        assert!(again.stopped.is_cancelled());
        Ok(())
    }
}
