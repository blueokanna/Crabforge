//! A session has at most one request in flight. Read continuously so an
//! idle stdio or legacy SSE server can invalidate its tool catalog.
use super::{Events, MAX_FRAME, decode};
use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, stream::BoxStream};
use nextjson::Value;
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::ChildStdout,
    sync::mpsc,
    task::JoinHandle,
};

type Revisions = BTreeMap<[u8; 32], u64>;

// A process may close stdout immediately after announcing a change. Keep a
// bounded record independent of the lifetime of its connection and pool slot.
#[derive(Default)]
pub(in crate::gateway::mcp) struct ChangeLog {
    latest: AtomicU64,
    recent: Mutex<Revisions>,
}

impl ChangeLog {
    pub(in crate::gateway::mcp) fn latest(&self) -> u64 {
        self.latest.load(Ordering::Acquire)
    }

    pub(in crate::gateway::mcp) fn snapshot(&self) -> Revisions {
        self.recent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub(in crate::gateway::mcp) fn track(self: &Arc<Self>, key: [u8; 32]) -> Changes {
        Changes {
            key,
            log: self.clone(),
            revision: Arc::default(),
        }
    }
}

#[derive(Clone)]
pub(in crate::gateway::mcp) struct Changes {
    key: [u8; 32],
    log: Arc<ChangeLog>,
    revision: Arc<AtomicU64>,
}

impl Changes {
    pub(in crate::gateway::mcp) fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    pub(super) fn observe(&self, message: &Value) {
        if message.get("id").is_none()
            && message.get("method").and_then(Value::as_str)
                == Some("notifications/tools/list_changed")
        {
            self.invalidate();
        }
    }

    pub(super) fn invalidate(&self) {
        let mut recent = self.log.recent.lock().unwrap_or_else(|e| e.into_inner());
        let next = self.log.latest() + 1;
        self.revision.store(next, Ordering::Release);
        recent.insert(self.key, next);
        if recent.len() > 64
            && let Some((&oldest, _)) = recent.iter().min_by_key(|(_, v)| *v)
        {
            recent.remove(&oldest);
        }
        self.log.latest.store(next, Ordering::Release);
    }
}

pub(super) struct Reader(pub JoinHandle<()>);

impl Drop for Reader {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(super) struct Inbox {
    expected: Arc<AtomicU64>,
    replies: mpsc::Receiver<Value>,
    _reader: Reader,
}

impl Inbox {
    fn new(mut messages: BoxStream<'static, Result<Value>>, changes: Changes) -> Self {
        let expected = Arc::new(AtomicU64::new(0));
        let current = expected.clone();
        let (tx, replies) = mpsc::channel(1);
        let reader = tokio::spawn(async move {
            while let Some(Ok(message)) = messages.next().await {
                changes.observe(&message);
                // A server request can reuse the in-flight request's number.
                // Only a response consumes the expectation. Bound the queue
                // even if the server sends another frame before the answer.
                let deliver = if message.get("method").is_some() {
                    message.get("id").is_some() && current.load(Ordering::Acquire) != 0
                } else {
                    message
                        .get("id")
                        .and_then(crate::json::unsigned)
                        .is_some_and(|id| {
                            id != 0
                                && current
                                    .compare_exchange(id, 0, Ordering::AcqRel, Ordering::Relaxed)
                                    .is_ok()
                        })
                };
                if deliver && tx.send(message).await.is_err() {
                    break;
                }
                tokio::task::consume_budget().await;
            }
        });
        Self {
            expected,
            replies,
            _reader: Reader(reader),
        }
    }

    pub(super) fn stdio(output: ChildStdout, changes: Changes) -> Self {
        Self::new(
            Box::pin(async_stream::try_stream! {
                let mut output=BufReader::new(output);
                let mut bytes=Vec::new();
                loop {
                    (&mut output).take((MAX_FRAME+1) as u64).read_until(b'\n',&mut bytes).await?;
                    ensure_line(&bytes)?;
                    let message=decode(&bytes)?;
                    bytes.clear();
                    if bytes.capacity()>65536 { bytes.shrink_to(8192); }
                    yield message;
                }
            }),
            changes,
        )
    }

    pub(super) fn sse(mut events: Events, changes: Changes) -> Self {
        Self::new(
            Box::pin(async_stream::try_stream! {
                while let Some(event)=events.next().await {
                    let (name,data)=event?;
                    if matches!(name.as_str(),""|"message") {yield decode(data.as_bytes())?;}
                }
            }),
            changes,
        )
    }

    pub(super) fn closed(&self) -> bool {
        self.replies.is_closed()
    }

    pub(super) fn expect(&self, id: u64) {
        self.expected.store(id, Ordering::Release);
    }

    pub(super) async fn reply(&mut self) -> Result<Value> {
        self.replies
            .recv()
            .await
            .context("MCP response stream ended")
    }
}

fn ensure_line(bytes: &[u8]) -> Result<()> {
    ensure!(
        bytes.last() == Some(&b'\n'),
        "missing or oversized MCP response"
    );
    Ok(())
}
