//! A search plan holds one traffic ticket. Each submitted exchange has its
//! own duration, service and credential identity, even when calls overlap.
use super::{Attempt, BodyError, Caller, Event, Gateway, NEXT_ATTEMPT};
use crate::gateway::keys::traffic::Ticket;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};

pub(in crate::gateway) struct WebRun<'a> {
    gateway: &'a Gateway,
    ticket: Arc<Ticket>,
    started: Instant,
    deadline: tokio::time::Instant,
    tool: &'static str,
    provider: &'a str,
    caller: &'a Caller<'a>,
    request_id: u64,
    queued_ms: u64,
    count: AtomicU32,
    last: Mutex<Option<Completed>>,
    status: u16,
}

struct Completed {
    event: Box<Event>,
    elapsed: u64,
    priority: (u8, bool, u64),
}

pub(in crate::gateway) struct Exchange<'a> {
    run: &'a WebRun<'a>,
    id: u64,
    event: Option<Box<Event>>,
    retried: bool,
    auxiliary: bool,
    status: u16,
    found: bool,
}

impl Gateway {
    pub(in crate::gateway) fn begin_web_tool<'a>(
        &'a self,
        caller: &'a Caller<'a>,
        ticket: Arc<Ticket>,
        tool: &'static str,
        (provider, backend): (&'a str, &str),
        deadline: tokio::time::Instant,
    ) -> WebRun<'a> {
        let id = NEXT_ATTEMPT.fetch_add(1, Ordering::Relaxed);
        WebRun {
            gateway: self,
            queued_ms: ticket.routed(id, provider, backend),
            provider,
            ticket,
            started: Instant::now(),
            deadline,
            tool,
            caller,
            request_id: id,
            count: AtomicU32::new(0),
            last: Mutex::default(),
            status: 0,
        }
    }
}

impl WebRun<'_> {
    pub(in crate::gateway) fn submitted(&self) -> bool {
        self.count.load(Ordering::Relaxed) != 0
    }

    pub(in crate::gateway) fn exchange(
        &self,
        service: &'static str,
        key: &str,
        retried: bool,
    ) -> Exchange<'_> {
        self.start(service, key, retried, 0)
    }

    pub(in crate::gateway) fn plan_exchange(
        &self,
        operation: &str,
        credential_id: String,
        queued_ms: u64,
    ) -> Exchange<'_> {
        let attempt = self.start(operation, "", false, queued_ms);
        if let Some(event) = &attempt.event
            && !credential_id.is_empty()
        {
            event.key(credential_id);
        }
        attempt
    }

    fn start(&self, service: &str, key: &str, retried: bool, provider_wait: u64) -> Exchange<'_> {
        let number = self.count.fetch_add(1, Ordering::Relaxed) + 1;
        let (id, queued_ms) = if number == 1 {
            (
                self.request_id,
                self.queued_ms.saturating_add(provider_wait),
            )
        } else {
            (NEXT_ATTEMPT.fetch_add(1, Ordering::Relaxed), provider_wait)
        };
        let caller = self.caller;
        let attempt = Attempt {
            id,
            queued_ms,
            request_id: self.request_id,
            model: self.tool.into(),
            provider: self.provider.into(),
            upstream_model: service.into(),
            gateway_key: caller.access.named().then(|| caller.access.name.clone()),
            gateway_key_id: caller.access.named().then(|| caller.access.id.clone()),
            agent: caller.agent.clone(),
            session: caller.session.map(str::to_owned),
            native_session: caller.native_session.map(str::to_owned),
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            ..Default::default()
        };
        let gw = self.gateway;
        let event = Event::new(
            gw.journal.as_ref(),
            gw.routing_plugins.observers(),
            Default::default(),
            self.tool,
            number,
            false,
        );
        if let Some(event) = &event
            && !key.is_empty()
        {
            event.search_key(service, key);
        }
        gw.active.start(Instant::now(), attempt);
        Exchange {
            run: self,
            id,
            event,
            retried,
            auxiliary: false,
            status: 0,
            found: false,
        }
    }

    pub(in crate::gateway) fn finish(mut self, success: bool) {
        self.status = if success { 200 } else { 502 };
    }

    pub(in crate::gateway) fn remaining(&self) -> std::time::Duration {
        self.deadline
            .saturating_duration_since(tokio::time::Instant::now())
    }
}

impl Exchange<'_> {
    // A successful MCP handshake or a best-effort close cannot displace
    // the tool call itself, even if the tool failed or returned no sources.
    pub(in crate::gateway) fn auxiliary(mut self) -> Self {
        self.auxiliary = true;
        self
    }

    pub(in crate::gateway) fn finish(mut self, status: u16, found: bool) {
        self.status = status;
        self.found = found;
    }
}

impl Drop for Exchange<'_> {
    fn drop(&mut self) {
        // The outer MCP deadline drops outstanding exchanges just like an
        // explicit cancellation. Only the former is an upstream timeout.
        let interrupted = self.status == 0;
        if interrupted && tokio::time::Instant::now() >= self.run.deadline {
            self.status = 504;
        }
        let gw = self.run.gateway;
        let mut elapsed = 0;
        gw.active.record(&gw.history, self.id, self.status, |a| {
            a.finished = true;
            a.body_error = (self.status == 0).then_some(BodyError::Cancelled);
            elapsed = a.elapsed_ms;
            if let Some(event) = &self.event {
                event.record(a, self.retried);
            }
        });
        let Some(event) = self.event.take() else {
            return;
        };
        // Keep just one possible final row. A cancelled outstanding call wins
        // over partial results. Otherwise prefer a usable result to an empty
        // one, and a successful empty search to an unrelated service failure.
        let priority = match self.status {
            _ if self.auxiliary => 0,
            _ if interrupted => 4,
            200..=299 if self.found => 3,
            200..=299 => 2,
            _ => 1,
        };
        let done = Completed {
            event,
            elapsed,
            // Concurrent first attempts do not count as retries. Prefer the
            // earliest submitted success when multiple exchanges contribute.
            priority: if priority == 1 {
                (1, false, 0)
            } else {
                (priority, !self.retried, u64::MAX - self.id)
            },
        };
        let other = {
            let mut last = self.run.last.lock().unwrap_or_else(|e| e.into_inner());
            if last
                .as_ref()
                .is_some_and(|old| old.priority > done.priority)
            {
                Some(done)
            } else {
                last.replace(done)
            }
        };
        if let Some(other) = other {
            other.event.handed_on();
            other.event.finish(None, other.elapsed);
        }
    }
}

impl Drop for WebRun<'_> {
    fn drop(&mut self) {
        if self.status == 0 && tokio::time::Instant::now() >= self.deadline {
            self.status = 504;
        }
        let error = match self.status {
            0 => Some(BodyError::Cancelled),
            200 => None,
            _ => Some(BodyError::Failed),
        };
        self.ticket.completed(
            self.request_id,
            self.status,
            error,
            self.started.elapsed().as_millis() as u64,
        );
        if self.status != 0 {
            self.ticket.status(self.status);
        }
        if let Some(last) = self
            .last
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            last.event.finish(error, last.elapsed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, gateway, gateway::mcp::WEB, usage::history};

    #[tokio::test(start_paused = true)]
    async fn parallel_searches_settle_once_and_cancellation_wins_over_partial_replies()
    -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let gw = gateway::router(
            Config::parse(r#"{"usage_history":true}"#)?,
            "test".into(),
            Default::default(),
            dir.path(),
        )?;
        let headers = courierust::courierust_http::HeaderMap::new();
        let caller = Caller::new(None, &headers, Arc::default());
        let start = || {
            let ticket = gw.traffic.start(&caller, "web_search", None).ok().unwrap();
            gw.begin_web_tool(
                &caller,
                ticket,
                "web_search",
                (WEB, "brave+exa,tavily"),
                tokio::time::Instant::now() + std::time::Duration::from_secs(120),
            )
        };
        {
            let run = start();
            let first = run.exchange("brave", "example", false);
            let second = run.exchange("exa", "example", false);
            let active = gw.active.snapshot(&gw.history).0;
            assert_eq!(active.len(), 2);
            assert_eq!(active[0].request_id, active[1].request_id);
            second.finish(200, true);
            first.finish(500, false);
            run.finish(true);
        }
        {
            let run = start();
            run.exchange("brave", "example", false).finish(200, false);
            run.exchange("tavily", "", true).finish(200, true);
            run.finish(true);
        }
        {
            let run = start();
            let _pending = run.exchange("brave", "example", false);
            run.exchange("exa", "example", false).finish(200, true);
        }
        {
            let run = start();
            run.exchange("brave", "example", false).finish(429, false);
            // Dropped while admission of a retry was pending.
        }
        {
            let run = start();
            let _pending = run.exchange("brave", "example", false);
            run.exchange("exa", "example", false).finish(200, true);
            tokio::time::advance(std::time::Duration::from_secs(120)).await;
        }
        assert_eq!(gw.active.snapshot(&gw.history).1[0].status, 504);
        assert!(gw.active.snapshot(&gw.history).0.is_empty());
        drop(gw);
        let report = history::report(dir.path(), 1, "model")?;
        let total = report.total;
        assert_eq!(
            (
                total.attempts,
                total.requests,
                total.retried,
                total.cancelled,
                total.failed
            ),
            (9, 5, 1, 2, 1)
        );
        assert_eq!(report.groups[&format!("{WEB}/exa")].requests, 1);
        assert_eq!(report.groups[&format!("{WEB}/tavily")].retried, 1);
        assert_eq!(history::report(dir.path(), 1, "key")?.groups.len(), 3);
        Ok(())
    }
}
