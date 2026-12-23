//! Each enabled module has one lazy worker. JavaScript state stays on that
//! thread across calls. No module loader, host functions or I/O bindings are installed.
use super::{Counts, Job, LIMIT, Plugin, STANDARD, valid_name, wasm};
use anyhow::{Context as _, Result, ensure};
use base64::Engine as _;
use rquickjs::{Context, Ctx, Function, Module, Runtime, Value};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
    sync::{Arc, atomic::Ordering},
    thread,
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

struct Exports<'js> {
    strategies: BTreeMap<String, Function<'js>>,
    usage: Option<Function<'js>>,
}

struct Limit {
    deadline: Instant,
    cancelled: Option<CancellationToken>,
}

impl Limit {
    fn expired(&self) -> bool {
        Instant::now() >= self.deadline
            || self
                .cancelled
                .as_ref()
                .is_some_and(CancellationToken::is_cancelled)
    }
}

fn load<T>(
    source: &str,
    limit: Limit,
    run: impl for<'js> FnOnce(Ctx<'js>, Exports<'js>, Rc<RefCell<Limit>>) -> T,
) -> Result<T> {
    let rt = Runtime::new()?;
    rt.set_memory_limit(8 * 1024 * 1024);
    rt.set_max_stack_size(256 * 1024);
    let until = Rc::new(RefCell::new(limit));
    let limit = until.clone();
    rt.set_interrupt_handler(Some(Box::new(move || limit.borrow().expired())));
    let ctx = Context::full(&rt)?;
    ctx.with(|ctx| {
        ctx.globals().remove("Atomics")?;
        ctx.globals().remove("SharedArrayBuffer")?;
        let (module, ready) = Module::declare(ctx.clone(), "routing.mjs", source)?.eval()?;
        ready.finish::<()>()?;
        let export = |name: &str| -> rquickjs::Result<Value> {
            let named: Value = module.get(name)?;
            if named.is_undefined()
                && let Some(default) = module.get::<_, Value>("default")?.as_object()
            {
                return default.get(name);
            }
            Ok(named)
        };
        let usage = export("onUsage")?;
        let usage = if usage.is_undefined() {
            None
        } else {
            Some(usage.into_function().context("expected onUsage function")?)
        };
        let strategies = export("strategies")?;
        let mut exports = BTreeMap::new();
        if !strategies.is_undefined() {
            ensure!(
                !strategies.is_array() && !strategies.is_function(),
                "expected strategies object"
            );
            let strategies = strategies
                .as_object()
                .context("expected strategies object")?;
            for name in strategies.keys::<String>() {
                let name = name?;
                ensure!(
                    exports.len() < 128 && valid_name(&name),
                    "invalid or excessive routing strategies"
                );
                let member: Value = strategies.get(name.as_str())?;
                let function = if let Some(f) = member.as_function() {
                    f.clone()
                } else {
                    member
                        .as_object()
                        .context("expected a strategy function or object")?
                        .get("order")
                        .context("expected an order function")?
                };
                exports.insert(name, function);
            }
        }
        ensure!(
            !exports.is_empty() || usage.is_some(),
            "module exports no routing strategies or onUsage"
        );
        ensure!(
            ctx.drain_jobs().is_ok(),
            "routing module initialization failed"
        );
        ensure!(!until.borrow().expired(), "routing module timed out");
        Ok(run(
            ctx,
            Exports {
                strategies: exports,
                usage,
            },
            until,
        ))
    })
}

pub(super) fn inspect(source: &str) -> Result<(Vec<String>, bool)> {
    load(
        source,
        Limit {
            deadline: Instant::now() + LIMIT,
            cancelled: None,
        },
        |_, exports, _| {
            (
                exports.strategies.into_keys().collect(),
                exports.usage.is_some(),
            )
        },
    )
    .context("cannot load routing module")
}

fn order<'js>(
    ctx: &Ctx<'js>,
    exports: &Exports<'js>,
    job: &Job,
    options: &[u8],
) -> Option<Vec<usize>> {
    let count = job.seats.len();
    let seats = ctx.json_parse(nextjson::to_vec(&job.seats).ok()?).ok()?;
    let options = ctx.json_parse(options).ok()?;
    let mut result: Value = exports
        .strategies
        .get(&job.name)?
        .call((job.pool.as_str(), seats, options))
        .ok()?;
    if let Some(promise) = result.as_promise() {
        result = promise.finish().ok()?;
    }
    let array = result.as_array()?;
    if array.as_object().get::<_, usize>("length").ok()? != count {
        return None;
    }
    let mut seen = vec![false; count];
    let mut permutation = Vec::with_capacity(count);
    for i in 0..count {
        let n = array.get::<Value>(i).ok()?.as_number()?;
        let index = n as usize;
        if index >= count || n != index as f64 || std::mem::replace(&mut seen[index], true) {
            return None;
        }
        permutation.push(index);
    }
    Some(permutation)
}

fn observe<'js>(ctx: &Ctx<'js>, exports: &Exports<'js>, row: &[u8], options: &[u8]) -> Result<()> {
    let hook = exports.usage.as_ref().context("missing onUsage")?;
    let result: Value = hook.call((ctx.json_parse(row)?, ctx.json_parse(options)?))?;
    if let Some(promise) = result.as_promise() {
        promise.finish::<()>()?;
    }
    Ok(())
}

pub(super) struct Worker {
    jobs: mpsc::Sender<Job>,
    rows: mpsc::Sender<Arc<[u8]>>,
    thread: thread::Thread,
    stop: CancellationToken,
}

impl Worker {
    pub(super) fn stop(&self) {
        self.stop.cancel();
        self.thread.unpark();
    }

    #[cfg(test)]
    pub(super) async fn closed(&self) {
        self.jobs.closed().await;
        self.rows.closed().await;
    }

    pub(super) fn start(plugin: Arc<Plugin>, counts: Arc<Counts>) -> Result<Self> {
        let options = nextjson::to_vec(&plugin.options).map_err(anyhow::Error::msg)?;
        let (jobs, orders) = mpsc::channel(16);
        let (rows, usage) = mpsc::channel(1024);
        let stop = CancellationToken::new();
        let inbox = Inbox {
            orders,
            usage,
            stop: stop.clone(),
        };
        let worker = thread::Builder::new()
            .name("crabforge-routing".into())
            .spawn(move || {
                if plugin.wasm {
                    inbox.serve_wasm(&plugin);
                } else {
                    inbox.serve(&plugin.source, &options, &counts);
                }
            })?;
        Ok(Self {
            jobs,
            rows,
            thread: worker.thread().clone(),
            stop,
        })
    }

    pub(super) fn submit(&self, job: Job) -> Option<()> {
        self.jobs.try_send(job).ok()?;
        self.thread.unpark();
        Some(())
    }

    pub(super) fn observe(&self, row: Arc<[u8]>) -> bool {
        if self.rows.try_send(row).is_err() {
            return false;
        }
        self.thread.unpark();
        true
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Inbox {
    orders: mpsc::Receiver<Job>,
    usage: mpsc::Receiver<Arc<[u8]>>,
    stop: CancellationToken,
}

enum Task {
    Order(Job),
    Usage(Arc<[u8]>),
}

impl Task {
    fn limit(&self, stop: &CancellationToken) -> Limit {
        match self {
            Self::Order(job) => Limit {
                deadline: job.deadline,
                cancelled: Some(job.cancelled.clone()),
            },
            Self::Usage(_) => Limit {
                deadline: Instant::now() + Duration::from_secs(1),
                cancelled: Some(stop.clone()),
            },
        }
    }
}

impl Inbox {
    // The two queues have independent capacities. Saturating onUsage cannot
    // take a strategy slot. An unpark before park leaves a wake token.
    fn next(&mut self) -> Option<Task> {
        while !self.stop.is_cancelled() {
            if let Ok(job) = self.orders.try_recv() {
                if job.reply.is_closed() || Instant::now() >= job.deadline {
                    continue;
                }
                return Some(Task::Order(job));
            }
            if let Ok(row) = self.usage.try_recv() {
                return Some(Task::Usage(row));
            }
            thread::park();
        }
        None
    }

    fn serve_wasm(mut self, plugin: &Plugin) {
        let Ok(bytes) = STANDARD.decode(&plugin.source) else {
            return;
        };
        let Ok(program) = wasm::Program::load(&bytes) else {
            return;
        };
        while let Some(task) = self.next() {
            let limit = task.limit(&self.stop);
            if let Task::Order(job) = task {
                let order = program.order(&job, &plugin.options).ok();
                if !limit.expired() && !self.stop.is_cancelled() {
                    let _ = job.reply.send(order);
                }
            }
        }
    }

    fn serve(mut self, source: &str, options: &[u8], counts: &Counts) {
        while let Some(first) = self.next() {
            let usage = matches!(&first, Task::Usage(_));
            let result = load(source, first.limit(&self.stop), |ctx, exports, until| {
                let mut current = first;
                loop {
                    let expired = match current {
                        Task::Order(job) => {
                            let result = order(&ctx, &exports, &job, options);
                            let expired = !finish_jobs(&ctx, &until);
                            if !expired {
                                let _ = job.reply.send(result);
                            }
                            expired
                        }
                        Task::Usage(row) => {
                            let result = observe(&ctx, &exports, &row, options);
                            let expired = !finish_jobs(&ctx, &until);
                            counts.rows.fetch_add(1, Ordering::Relaxed);
                            if result.is_err() || expired {
                                counts.failures.fetch_add(1, Ordering::Relaxed);
                            }
                            expired
                        }
                    };
                    // An interrupted VM may still have pending JS jobs. Rebuild
                    // it for the next call, keeping other queued requests alive.
                    if expired {
                        break;
                    }
                    ctx.catch();
                    let Some(next) = self.next() else { break };
                    until.replace(next.limit(&self.stop));
                    current = next;
                }
            });
            if result.is_err() && usage {
                counts.failures.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

// Detached promises belong to the invocation that scheduled them. Charge
// them to its deadline before the next invocation can see the runtime.
fn finish_jobs(ctx: &Ctx<'_>, until: &RefCell<Limit>) -> bool {
    !until.borrow().expired() && ctx.drain_jobs().is_ok() && !until.borrow().expired()
}
