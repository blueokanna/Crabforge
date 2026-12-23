//! Local ES and WebAssembly modules can reorder eligible routes. Only a strategy name
//! travels with a key, subscription policy or portable group.
use crate::{config, quota::Allowance};
use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use nextjson::{NsonDeserialize, NsonSerialize, Value};
use std::{
    collections::BTreeMap,
    path::Path,
    str::FromStr,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

mod runtime;
mod wasm;

const FILE: &str = "routing-plugins.json";
const LIMIT: Duration = Duration::from_secs(5);
const MAX_MODULES: usize = 8;

fn valid_part(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn valid_name(value: &str) -> bool {
    valid_part(value) && value.as_bytes()[0].is_ascii_alphanumeric()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Strategy<T> {
    Builtin(T),
    Plugin(String),
}

impl<T: Default> Default for Strategy<T> {
    fn default() -> Self {
        Self::Builtin(T::default())
    }
}

impl<T: Copy> Strategy<T> {
    pub(crate) fn builtin(&self) -> Option<T> {
        match self {
            Self::Builtin(t) => Some(*t),
            _ => None,
        }
    }
    pub(crate) fn plugin(&self) -> Option<&str> {
        match self {
            Self::Plugin(id) => Some(id),
            _ => None,
        }
    }
}

impl<T: FromStr<Err = String>> FromStr for Strategy<T> {
    type Err = String;
    fn from_str(value: &str) -> Result<Self, String> {
        if let Some((plugin, name)) = value.split_once('/') {
            if valid_part(plugin) && valid_name(name) {
                return Ok(Self::Plugin(value.into()));
            }
            return Err("invalid routing plugin or strategy name".into());
        }
        value
            .parse()
            .map(Self::Builtin)
            .map_err(|e| format!("{e} or plugin/name"))
    }
}

impl<T> nextjson::NsonSchema for Strategy<T> {
    const SCHEMA: nextjson::TypeSchema = nextjson::TypeSchema::Str;
}
impl<T: NsonSerialize> NsonSerialize for Strategy<T> {
    fn nextencode<E: nextjson::FormatEncoder>(&self, encoder: &mut E) -> Result<(), E::Error> {
        match self {
            Self::Builtin(mode) => mode.nextencode(encoder),
            Self::Plugin(id) => encoder.write_str(id),
        }
    }
}
impl<'de, T: FromStr<Err = String>> NsonDeserialize<'de> for Strategy<T> {
    fn nextdecode_into<D: nextjson::FormatDecoder<'de>>(
        decoder: &mut D,
        slot: &mut nextjson::DecodeSlot<Self>,
    ) -> Result<(), D::Error> {
        slot.write(decoder.string()?.parse().map_err(nextjson::Error::custom)?);
        Ok(())
    }
}

#[derive(NsonSerialize, NsonDeserialize, PartialEq)]
#[njson(deny_unknown_fields)]
struct Plugin {
    source: String,
    #[njson(default, skip_serializing_if = "std::ops::Not::not")]
    wasm: bool,
    options: Value,
    strategies: Vec<String>,
    #[njson(default)]
    on_usage: bool,
    enabled: bool,
}

type Registry = BTreeMap<String, Plugin>;

impl Plugin {
    fn summary(&self, id: &str) -> Value {
        let strategies = self
            .strategies
            .iter()
            .map(|name| format!("{id}/{name}"))
            .collect::<Vec<_>>();
        nextjson::json!({"id":id,"enabled":self.enabled,"strategies":strategies,"onUsage":self.on_usage,
            "runtime":if self.wasm { "wasm" } else { "javascript" }})
    }
}

/// Include observers that export no strategies. Never publish source or options.
pub fn inventory(root: &Path) -> Result<Value> {
    Ok(Value::Array(
        read(root)?.iter().map(|(id, p)| p.summary(id)).collect(),
    ))
}

fn read(root: &Path) -> Result<Registry> {
    let bytes = match config::read_limited(&root.join(FILE), config::MAX_CONFIG) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Registry::new()),
        Err(e) => return Err(e.into()),
    };
    let registry: Registry = nextjson::from_slice(&bytes).map_err(anyhow::Error::msg)?;
    ensure!(
        registry.len() <= MAX_MODULES
            && registry.iter().all(|(id, p)| valid_part(id)
                && (!p.wasm || !p.on_usage)
                && p.options.is_object()
                && p.strategies.len() <= 128
                && p.strategies.iter().all(|n| valid_name(n))),
        "invalid routing plugin registry"
    );
    Ok(registry)
}

fn update(root: &Path, edit: impl FnOnce(&mut Registry) -> Result<()>) -> Result<()> {
    let _lock = config::settings_lock(root)?;
    let mut registry = read(root)?;
    edit(&mut registry)?;
    ensure!(
        registry.len() <= MAX_MODULES,
        "at most {MAX_MODULES} routing modules are supported"
    );
    let bytes = nextjson::to_vec(&registry).map_err(anyhow::Error::msg)?;
    ensure!(
        bytes.len() <= config::MAX_CONFIG,
        "routing plugin registry exceeds 1 MiB"
    );
    config::replace_contents(&root.join(FILE), &bytes, None)
}

pub fn install(root: &Path, id: &str, file: &Path, options: Option<&Path>) -> Result<()> {
    ensure!(valid_part(id), "invalid routing plugin ID");
    let bytes = config::read_limited(file, config::MAX_CONFIG)?;
    let wasm = bytes.starts_with(b"\0asm")
        || file
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|extension| extension.eq_ignore_ascii_case("wasm"));
    let options: Value = match options {
        Some(path) => nextjson::from_slice(&config::read_limited(path, 64 * 1024)?)
            .map_err(anyhow::Error::msg)?,
        None => nextjson::json!({}),
    };
    ensure!(options.is_object(), "expected a JSON options object");
    let (source, strategies, on_usage) = if wasm {
        let strategies = wasm::Program::load(&bytes)?.inspect()?;
        (STANDARD.encode(bytes), strategies, false)
    } else {
        let source = String::from_utf8(bytes)?;
        let (strategies, on_usage) = runtime::inspect(&source)?;
        (source, strategies, on_usage)
    };
    update(root, |plugins| {
        plugins.insert(
            id.into(),
            Plugin {
                source,
                wasm,
                options,
                strategies,
                on_usage,
                enabled: true,
            },
        );
        Ok(())
    })
}

pub fn change(root: &Path, id: &str, enabled: Option<bool>) -> Result<()> {
    update(root, |plugins| {
        let entry = plugins.get_mut(id).context("unknown routing plugin")?;
        if let Some(enabled) = enabled {
            entry.enabled = enabled;
        } else {
            plugins.remove(id);
        }
        Ok(())
    })
}

/// Return only qualified strategy names and their enabled state.
pub fn list(root: &Path) -> Result<BTreeMap<String, bool>> {
    let mut names = BTreeMap::new();
    for (id, plugin) in read(root)? {
        for name in plugin.strategies {
            names.insert(format!("{id}/{name}"), plugin.enabled);
        }
    }
    Ok(names)
}

#[derive(Clone, NsonSerialize)]
pub(crate) struct Seat {
    key: String,
    #[njson(skip_serializing)]
    pub(crate) revision: crate::subscription_plugins::AuthStamp,
    account: bool,
    pub(crate) known: bool,
    pub(crate) learns: bool,
    used: f64,
    soon: Vec<u64>,
    pace: f64,
    pub(crate) weight: u32,
    pub(crate) resting: bool,
    pub(crate) tokens: f64,
}

impl Seat {
    pub fn new(key: String, account: bool, value: Allowance) -> Self {
        Self {
            key,
            revision: None,
            account,
            known: value.remaining.is_some(),
            learns: false,
            used: value.remaining.map_or(0., |left| 100. - left),
            soon: Vec::new(),
            pace: if account || value.remaining.is_some() {
                value.pace()
            } else {
                0.
            },
            weight: 1,
            resting: false,
            tokens: value.recent,
        }
    }

    pub(crate) fn windows<'a>(
        &mut self,
        windows: impl Iterator<Item = crate::quota::Window<'a>>,
        now: u64,
    ) {
        // Keep all applicable windows, longest first. A dated credit loss
        // can precede the reset. An expired reading never changes `known`.
        let mut renewals = windows
            .filter_map(|w| Some((w.span.unwrap_or_default(), w.renewal(now)?)))
            .collect::<Vec<_>>();
        renewals.sort_unstable_by(|a, b| b.cmp(a));
        self.soon = renewals
            .into_iter()
            .map(|(_, t)| t.saturating_mul(1000))
            .collect();
    }
}

struct Job {
    name: String,
    pool: String,
    seats: Vec<Seat>,
    deadline: Instant,
    cancelled: CancellationToken,
    reply: oneshot::Sender<Option<Vec<usize>>>,
}

#[derive(Default)]
pub(crate) struct Engine {
    cache: Mutex<Cache>,
    // Completion never waits for a registry read. A retired module must not
    // receive late observations or keep a worker alive through a long stream.
    observers: Mutex<Option<Observers>>,
}

#[derive(Clone)]
pub(crate) struct Observers(Arc<[Weak<Module>]>);

impl Observers {
    pub(crate) fn publish(&self, row: &Value) {
        let Ok(bytes) = nextjson::to_vec(row) else {
            return;
        };
        let bytes: Arc<[u8]> = bytes.into();
        for module in self.0.iter().filter_map(Weak::upgrade) {
            if !module.retired.is_cancelled()
                && let Some(Some(worker)) = module.worker.get()
                && worker.observe(bytes.clone())
            {
                continue;
            }
            module.counts.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

type OrderKey = (
    String,
    String,
    String,
    Vec<(String, crate::subscription_plugins::AuthStamp, bool)>,
);
struct SavedOrder {
    module: Weak<Module>,
    order: Option<Vec<usize>>,
}

/// A stateful strategy must advance once when a group reads the head of a
/// provider and then dispatches the very same account pool.
pub(crate) struct Orders<'a> {
    engine: &'a Arc<Engine>,
    root: &'a Path,
    accounts: Mutex<BTreeMap<OrderKey, SavedOrder>>,
}

impl<'a> Orders<'a> {
    pub fn new(engine: &'a Arc<Engine>, root: &'a Path) -> Self {
        Self {
            engine,
            root,
            accounts: Mutex::default(),
        }
    }

    pub async fn accounts(
        &self,
        strategy: &str,
        provider: &str,
        model: &str,
        seats: Vec<Seat>,
    ) -> Option<Vec<usize>> {
        if seats.len() < 2 || seats.iter().all(|s| s.resting) {
            return None;
        }
        let hook = self.engine.find(self.root, strategy).await?;
        let key = (
            strategy.to_owned(),
            provider.to_owned(),
            model.to_owned(),
            seats
                .iter()
                .map(|s| (s.key.clone(), s.revision, s.resting))
                .collect(),
        );
        if let Some(order) = self
            .accounts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .filter(|saved| saved.module.ptr_eq(&Arc::downgrade(&hook.module)))
        {
            return order.order.clone();
        }
        let mut order = hook.order(provider, seats).await;
        // The callback sees the full authorized pool. Project the validated
        // permutation onto dispatchable accounts, preserving their order.
        if let Some(order) = &mut order
            && key.3.iter().any(|s| s.2)
        {
            let mut next = 0;
            let ready: Vec<_> = key
                .3
                .iter()
                .map(|(_, _, resting)| {
                    (!resting).then(|| {
                        let index = next;
                        next += 1;
                        index
                    })
                })
                .collect();
            order.retain_mut(|i| match ready[*i] {
                Some(index) => {
                    *i = index;
                    true
                }
                None => false,
            });
        }
        let mut saved = self.accounts.lock().unwrap_or_else(|e| e.into_inner());
        if saved.len() < 64 {
            saved.insert(
                key,
                SavedOrder {
                    module: Arc::downgrade(&hook.module),
                    order: order.clone(),
                },
            );
        }
        order
    }
}

#[derive(Default)]
struct Cache {
    stamp: Option<(SystemTime, u64)>,
    modules: BTreeMap<String, Arc<Module>>,
}

struct Module {
    plugin: Arc<Plugin>,
    worker: std::sync::OnceLock<Option<runtime::Worker>>,
    retired: CancellationToken,
    counts: Arc<Counts>,
}

#[derive(Default)]
struct Counts {
    orders: AtomicU64,
    failures: AtomicU64,
    rows: AtomicU64,
    dropped: AtomicU64,
}

impl Module {
    fn retire(&self) {
        self.retired.cancel();
        if let Some(Some(worker)) = self.worker.get() {
            worker.stop();
        }
    }

    fn worker(&self) -> Option<&runtime::Worker> {
        if self.retired.is_cancelled() {
            return None;
        }
        let worker = self
            .worker
            .get_or_init(|| runtime::Worker::start(self.plugin.clone(), self.counts.clone()).ok())
            .as_ref()?;
        // Retirement may have raced with the first thread spawn. Don't leave
        // a parked worker behind while an old hook is still referenced.
        if self.retired.is_cancelled() {
            worker.stop();
            return None;
        }
        Some(worker)
    }
}

pub(crate) struct Hook {
    module: Arc<Module>,
    name: String,
}

impl Engine {
    pub(crate) fn observers(&self) -> Option<Observers> {
        self.observers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub(crate) fn reload(&self, root: &Path) {
        // Periodically compare the contents too, including edits that
        // preserved both the source length and the filesystem timestamp.
        drop(self.refresh(root, true));
    }

    fn refresh(&self, root: &Path, force: bool) -> Result<std::sync::MutexGuard<'_, Cache>> {
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let stamp = std::fs::metadata(root.join(FILE))
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        if force || stamp != cache.stamp || stamp.is_none() {
            let registry = read(root).inspect_err(|_| {
                for m in cache.modules.values() {
                    m.retire();
                }
                *cache = Cache::default();
                *self.observers.lock().unwrap_or_else(|e| e.into_inner()) = None;
            })?;
            let mut previous = std::mem::take(&mut cache.modules);
            cache.modules = registry
                .into_iter()
                .map(|(id, plugin)| {
                    let entry = if previous.get(&id).is_some_and(|old| {
                        *old.plugin == plugin && !matches!(old.worker.get(), Some(None))
                    }) {
                        previous.remove(&id).unwrap()
                    } else {
                        Arc::new(Module {
                            plugin: Arc::new(plugin),
                            worker: Default::default(),
                            counts: Arc::default(),
                            retired: CancellationToken::new(),
                        })
                    };
                    (id, entry)
                })
                .collect();
            for m in previous.values() {
                m.retire();
            }
            cache.stamp = stamp;
            let observers: Vec<_> = cache
                .modules
                .values()
                .filter(|m| m.plugin.enabled && m.plugin.on_usage)
                .map(|m| {
                    m.worker();
                    Arc::downgrade(m)
                })
                .collect();
            *self.observers.lock().unwrap_or_else(|e| e.into_inner()) =
                (!observers.is_empty()).then(|| Observers(observers.into()));
        }
        Ok(cache)
    }

    pub(crate) fn status(&self, root: &Path) -> Result<Value> {
        let cache = self.refresh(root, true)?;
        Ok(Value::Array(
            cache
                .modules
                .iter()
                .map(|(id, m)| {
                    let mut summary = m.plugin.summary(id);
                    let fields = summary.as_object_mut().unwrap();
                    for (name, count) in [
                        ("orders", &m.counts.orders),
                        ("failures", &m.counts.failures),
                        ("rows", &m.counts.rows),
                        ("dropped", &m.counts.dropped),
                    ] {
                        fields.insert(name.into(), count.load(Ordering::Relaxed).into());
                    }
                    summary
                })
                .collect(),
        ))
    }

    pub(crate) async fn find(self: &Arc<Self>, root: &Path, strategy: &str) -> Option<Hook> {
        let engine = self.clone();
        let root = root.to_owned();
        let strategy = strategy.to_owned();
        tokio::task::spawn_blocking(move || {
            let (id, name) = strategy.split_once('/')?;
            let cache = engine.refresh(&root, false).ok()?;
            let module = cache.modules.get(id)?;
            (module.plugin.enabled && module.plugin.strategies.iter().any(|n| n == name)).then(
                || Hook {
                    module: module.clone(),
                    name: name.to_owned(),
                },
            )
        })
        .await
        .ok()?
    }
}

impl Hook {
    pub async fn order(&self, pool: &str, seats: Vec<Seat>) -> Option<Vec<usize>> {
        if seats.len() < 2 {
            return None;
        }
        self.module.counts.orders.fetch_add(1, Ordering::Relaxed);
        let order = tokio::select! {
            biased;
            _ = self.module.retired.cancelled() => None,
            result = self.call(pool, seats, Instant::now() + LIMIT) => result,
        };
        if order.is_none() {
            self.module.counts.failures.fetch_add(1, Ordering::Relaxed);
        }
        order
    }

    async fn call(&self, pool: &str, seats: Vec<Seat>, deadline: Instant) -> Option<Vec<usize>> {
        let worker = self.module.worker()?;
        let (reply, result) = oneshot::channel();
        let cancelled = self.module.retired.child_token();
        let _cancel_on_drop = cancelled.clone().drop_guard();
        worker.submit(Job {
            name: self.name.clone(),
            pool: pool.into(),
            seats,
            deadline,
            cancelled,
            reply,
        })?;
        tokio::time::timeout_at(deadline.into(), result)
            .await
            .ok()?
            .ok()?
    }
}

/// `order[dst]` is the original position. Swapping through the inverse
/// permutation moves plans in place without copying their request state.
pub(crate) fn apply<T>(items: &mut [T], order: &[usize]) {
    let mut destination = vec![0; items.len()];
    for (dst, &src) in order.iter().enumerate() {
        destination[src] = dst;
    }
    for i in 0..items.len() {
        while destination[i] != i {
            let other = destination[i];
            items.swap(i, other);
            destination.swap(i, other);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seats() -> Vec<Seat> {
        ["one", "two"]
            .map(|s| Seat::new(s.to_owned(), true, Allowance::default()))
            .into()
    }

    async fn fixture(source: &str) -> Result<Hook> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("test.mjs");
        std::fs::write(&file, source)?;
        install(dir.path(), "mod", &file, None)?;
        Arc::new(Engine::default())
            .find(dir.path(), "mod/pick")
            .await
            .context("missing strategy")
    }

    #[tokio::test]
    async fn wasm_routes_only_eligible_candidates_and_survives_a_trap() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("router.wasm");
        let bytes = wat::parse_str(
            r#"(module
            (memory (export "memory") 1)
            (data (i32.const 0) "[1,0][0,0]")
            (func (export "crabforge_abi_version") (result i32) i32.const 1)
            (func (export "crabforge_alloc") (param i32) (result i32) i32.const 32)
            (func (export "crabforge_order_reverse") (param i32 i32 i32 i32) (result i32)
                local.get 2 i32.const 0 i32.const 5 memory.copy i32.const 5)
            (func (export "crabforge_order_duplicate") (param i32 i32 i32 i32) (result i32)
                local.get 2 i32.const 5 i32.const 5 memory.copy i32.const 5)
            (func (export "crabforge_order_bad_length") (param i32 i32 i32 i32) (result i32) i32.const 2147483647)
            (func (export "crabforge_order_spin") (param i32 i32 i32 i32) (result i32)
                (loop $forever br $forever) unreachable))"#,
        )?;
        std::fs::write(&path, bytes)?;
        install(dir.path(), "w", &path, None)?;
        assert_eq!(inventory(dir.path())?[0]["runtime"].as_str(), Some("wasm"));
        let engine = Arc::new(Engine::default());
        let hook = engine
            .find(dir.path(), "w/reverse")
            .await
            .context("missing Wasm strategy")?;
        for invalid in ["duplicate", "bad_length", "spin"] {
            let invalid = engine
                .find(dir.path(), &format!("w/{invalid}"))
                .await
                .context("missing fixture strategy")?;
            assert_eq!(invalid.order("pool", seats()).await, None);
            assert_eq!(hook.order("pool", seats()).await, Some(vec![1, 0]));
        }
        std::fs::write(
            &path,
            wat::parse_str(r#"(module (import "wasi_snapshot_preview1" "fd_write" (func)))"#)?,
        )?;
        assert!(install(dir.path(), "w", &path, None).is_err());
        assert_eq!(hook.order("pool", seats()).await, Some(vec![1, 0]));
        change(dir.path(), "w", Some(false))?;
        assert!(engine.find(dir.path(), "w/reverse").await.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn invalid_exports_and_results_never_reorder_a_pool() -> Result<()> {
        for source in [
            "export const strategies = []",
            "export default {strategies: {'-a': () => []}}",
            "export const strategies={bad:{order:false}}",
            "export const onUsage = 1",
            "import fs from 'fs'; export const strategies={pick:fs}",
            "throw Error('failed')",
            "await new Promise(()=>{}); export const strategies={pick(){}}",
        ] {
            assert!(runtime::inspect(source).is_err(), "{source}");
        }
        let hook = fixture(
            r#"export default {strategies: {pick: async (pool, seats, options) => {
              if (options.dirty || seats[0].key !== 'one') throw Error('reused input');
              options.dirty = true; seats.splice(0,1);
              if (pool === 'throw') throw Error('no');
              if (pool === 'pending') return new Promise(()=>{});
              if (pool === 'nonfinite') return [NaN,Infinity];
              if (pool === 'oom') return new ArrayBuffer(16*1024*1024);
              return JSON.parse(pool);
        }}}"#,
        )
        .await?;
        for input in [
            "throw",
            "pending",
            "nonfinite",
            "oom",
            "[0,0]",
            "[0]",
            "[0,1,2]",
            "[1,2]",
            "[-1,0]",
            "[0.5,1]",
            "[null,1]",
            r#"["0",1]"#,
            "{}",
        ] {
            assert_eq!(hook.order(input, seats()).await, None, "{input}");
            assert_eq!(
                hook.order("[1,0]", seats()).await,
                Some(vec![1, 0]),
                "after {input}"
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn deadlines_and_cancellation_release_a_busy_runtime() -> Result<()> {
        let hook = fixture(
            r#"export const strategies = {pick: (pool) => {
            if (pool==='spin') for(;;) {}
            if (pool==='async') return (async () => {while(true) await 0})()
            if (pool==='detached') Promise.resolve().then(() => {while(true){}});
            if (pool==='getter') return Object.defineProperty([0,1],0,{get(){while(true){}}});
            return [1,0];
        }}"#,
        )
        .await?;
        for pool in ["spin", "async", "detached", "getter", "cancel"] {
            let short = Duration::from_millis(80);
            if pool == "cancel" {
                assert!(
                    tokio::time::timeout(short, hook.order("spin", seats()))
                        .await
                        .is_err()
                );
            } else {
                assert_eq!(hook.call(pool, seats(), Instant::now() + short).await, None);
            }
            assert_eq!(
                tokio::time::timeout(Duration::from_secs(2), hook.order("good", seats())).await?,
                Some(vec![1, 0]),
                "after {pool}"
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn replacement_invalidates_saved_orders_and_observers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let file = root.join("plugin.mjs");
        let engine = Arc::new(Engine::default());
        let orders = Orders::new(&engine, root);
        let pick = || orders.accounts("test/pick", "provider", "model", seats());
        let mut stamp = None;
        for order in [[1, 0], [0, 1]] {
            std::fs::write(
                &file,
                format!("export default {{onUsage(){{}},strategies:{{pick:()=>{order:?}}}}}"),
            )?;
            install(root, "test", &file, None)?;
            let registry = std::fs::File::options().write(true).open(root.join(FILE))?;
            let modified = *stamp.get_or_insert(registry.metadata()?.modified()?);
            registry.set_modified(modified)?;
            drop(registry);
            engine.reload(root);
            assert_eq!(pick().await, Some(order.to_vec()));
            assert_eq!(pick().await, Some(order.to_vec()));
            assert_eq!(engine.status(root)?[0]["orders"], nextjson::json!(1));
            let mut rebound = seats();
            rebound[0].revision = Some(([1; 16], SystemTime::UNIX_EPOCH));
            assert!(!nextjson::to_string(&rebound).unwrap().contains("revision"));
            assert_eq!(
                orders
                    .accounts("test/pick", "provider", "model", rebound)
                    .await,
                Some(order.to_vec())
            );
            assert_eq!(engine.status(root)?[0]["orders"], nextjson::json!(2));
            let mut paused = seats();
            paused[0].resting = true;
            assert_eq!(
                orders
                    .accounts("test/pick", "provider", "model", paused)
                    .await,
                Some(vec![0])
            );
            assert_eq!(pick().await, Some(order.to_vec()));
            assert_eq!(engine.status(root)?[0]["orders"], nextjson::json!(3));
        }
        let old = engine.observers().unwrap();
        change(root, "test", Some(false))?;
        engine.reload(root);
        assert!(old.0[0].upgrade().is_none());
        assert!(engine.observers().is_none());
        assert_eq!(pick().await, None);
        Ok(())
    }

    #[tokio::test]
    async fn slow_observers_drop_excess_rows_and_leave_room_for_orders() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let file = root.join("plugin.mjs");
        std::fs::write(
            &file,
            "export function onUsage() {for(;;){}} export const strategies={pick:()=>[1,0]}",
        )?;
        install(root, "test", &file, None)?;
        let engine = Arc::new(Engine::default());
        let hook = engine.find(root, "test/pick").await.unwrap();
        let observer = engine.observers().unwrap();
        let row = nextjson::json!({"model":"small"});
        for _ in 0..1100 {
            observer.publish(&row);
        }
        assert!(hook.module.counts.dropped.load(Ordering::Relaxed) > 0);
        tokio::time::timeout(Duration::from_secs(4), async {
            while hook.module.counts.failures.load(Ordering::Relaxed) == 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert_eq!(hook.order("pool", seats()).await, Some(vec![1, 0]));
        })
        .await?;
        change(root, "test", None)?;
        engine.reload(root);
        assert_eq!(hook.order("pool", seats()).await, None);
        let worker = hook.module.worker.get().unwrap().as_ref().unwrap();
        tokio::time::timeout(Duration::from_secs(2), worker.closed()).await?;
        assert!(hook.module.worker().is_none());
        Ok(())
    }

    #[test]
    fn windows_are_ranked_by_span_before_reset_or_earlier_credit_expiry() {
        use crate::quota::Window;
        let mut seat = seats().remove(0);
        seat.windows(
            [
                Window {
                    span: Some(10),
                    reset: Some(150),
                    ..Default::default()
                },
                Window {
                    span: Some(500),
                    reset: Some(600),
                    expires_at: Some(450),
                    ..Default::default()
                },
                Window {
                    span: Some(100),
                    reset: Some(110),
                    ..Default::default()
                },
                Window {
                    span: Some(100),
                    reset: Some(99),
                    ..Default::default()
                },
                Window {
                    span: Some(200),
                    reset: Some(150),
                    left: Some(30.),
                    limit: Some(100.),
                    expires_at: Some(800),
                    expiring: Some(30.),
                    ..Default::default()
                },
                Window {
                    span: Some(200),
                    reset: Some(180),
                    left: Some(40.),
                    limit: Some(100.),
                    expires_at: Some(800),
                    expiring: Some(30.),
                    ..Default::default()
                },
            ]
            .into_iter(),
            100,
        );
        assert_eq!(seat.soon, [450000, 800000, 180000, 200000, 110000, 150000]);
        assert!(!seat.known);
    }
}
