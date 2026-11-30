use super::Caller;
use nextjson::NsonSerialize;
use std::{
    borrow::Cow,
    collections::{BTreeMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, NsonSerialize)]
pub struct Attempt {
    pub id: u64,
    pub agent: Option<Cow<'static, str>>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[njson(skip_serializing_if = "Option::is_none")]
    pub native_session: Option<String>,
    pub at: u64,
    pub model: String,
    pub provider: String,
    pub upstream_model: String,
    #[njson(skip_serializing_if = "Vec::is_empty")]
    pub via: Vec<String>,
    pub status: u16,
    pub reason: &'static str,
    pub elapsed_ms: u64,
}

pub type History = Arc<Mutex<VecDeque<Attempt>>>;

#[derive(Default)]
pub(super) struct ActiveAttempts(Mutex<BTreeMap<u64, (Instant, Attempt)>>);

impl ActiveAttempts {
    pub(super) fn begin(
        self: &Arc<Self>,
        history: &History,
        caller: &Caller<'_>,
        model: &str,
        provider: &str,
        upstream_model: &str,
        via: &[&str],
    ) -> PendingAttempt {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let attempt = Attempt {
            id,
            agent: caller.agent.clone(),
            session: caller.session.map(str::to_owned),
            native_session: caller.native_session.map(str::to_owned),
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            model: model.into(),
            provider: provider.into(),
            upstream_model: upstream_model.into(),
            via: via.iter().map(|name| (*name).into()).collect(),
            status: 0,
            reason: "",
            elapsed_ms: 0,
        };
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id, (Instant::now(), attempt));
        PendingAttempt {
            active: self.clone(),
            history: history.clone(),
            id,
        }
    }

    pub(super) fn snapshot(&self, history: &History) -> (Vec<Attempt>, Vec<Attempt>) {
        let active = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let history = history.lock().unwrap_or_else(|p| p.into_inner());
        let pending = active
            .values()
            .rev()
            .map(|(started, attempt)| {
                let mut attempt = attempt.clone();
                attempt.elapsed_ms = started.elapsed().as_millis() as u64;
                attempt
            })
            .collect();
        (pending, history.iter().rev().cloned().collect())
    }
}

pub(super) struct PendingAttempt {
    active: Arc<ActiveAttempts>,
    history: History,
    id: u64,
}

impl PendingAttempt {
    pub(super) fn record(&self, status: u16) {
        let mut active = self.active.0.lock().unwrap_or_else(|p| p.into_inner());
        let Some((started, mut attempt)) = active.remove(&self.id) else {
            return;
        };
        attempt.status = status;
        attempt.reason = if status == 0 {
            "Cancelled"
        } else {
            super::status_text(status)
        };
        attempt.elapsed_ms = started.elapsed().as_millis() as u64;
        let mut log = self.history.lock().unwrap_or_else(|p| p.into_inner());
        if log.len() == 128 {
            log.pop_front();
        }
        log.push_back(attempt);
    }
}

impl Drop for PendingAttempt {
    fn drop(&mut self) {
        self.record(0);
    }
}
