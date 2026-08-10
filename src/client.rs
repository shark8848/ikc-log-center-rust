// SPDX-FileCopyrightText: 2026 shark8848 <admin@sharky-ai.com>
// SPDX-License-Identifier: MIT

//! Async batched log-center client.
//!
//! Mirror of the Java SDK's `LogCenterClient`: entries are enqueued into a
//! bounded queue and a background worker thread drains them in batches,
//! POSTing JSON arrays to `{endpoint}/ingest` with an optional
//! `Authorization: Bearer <token>` header.
//!
//! Delivery is best-effort — failures are silently dropped so logging never
//! breaks the application.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::config::LogCenterConfig;
use crate::entry::LogEntry;

/// Small accumulation window so entries logged together form one batch
/// (aligned with the Java SDK).
const ACCUMULATION_WINDOW: Duration = Duration::from_millis(10);

static SHARED: OnceLock<Mutex<Option<Arc<LogCenterClient>>>> = OnceLock::new();

fn shared_slot() -> &'static Mutex<Option<Arc<LogCenterClient>>> {
    SHARED.get_or_init(|| Mutex::new(None))
}

/// Async batched log-center client.
///
/// Create one via [`LogCenterClient::new`], or use [`LogCenterClient::initialize`]
/// / [`LogCenterClient::shared`] for a process-wide instance that log
/// integrations can reuse.
pub struct LogCenterClient {
    config: LogCenterConfig,
    running: Arc<AtomicBool>,
    pending: Arc<AtomicUsize>,
    sender: Mutex<Option<SyncSender<Value>>>,
    done_rx: Mutex<Option<Receiver<()>>>,
}

impl LogCenterClient {
    /// Creates a client with its own background sender thread.
    pub fn new(config: LogCenterConfig) -> Arc<LogCenterClient> {
        let (tx, rx) = mpsc::sync_channel(config.queue_size());
        let (done_tx, done_rx) = mpsc::channel();
        let running = Arc::new(AtomicBool::new(true));
        let pending = Arc::new(AtomicUsize::new(0));
        let client = Arc::new(LogCenterClient {
            config,
            running: running.clone(),
            pending: pending.clone(),
            sender: Mutex::new(Some(tx)),
            done_rx: Mutex::new(Some(done_rx)),
        });
        let worker = Worker {
            config: client.config.clone(),
            running,
            pending,
            rx,
            done_tx,
        };
        thread::Builder::new()
            .name("log-center-sender".to_string())
            .spawn(move || worker.run())
            .expect("failed to spawn log-center sender thread");
        client
    }

    /// Initializes the process-wide shared client. A previous instance is
    /// gracefully shut down before being replaced.
    pub fn initialize(config: LogCenterConfig) -> Arc<LogCenterClient> {
        let client = LogCenterClient::new(config);
        let previous = shared_slot().lock().unwrap().replace(client.clone());
        if let Some(previous) = previous {
            previous.shutdown(Duration::from_millis(1000));
        }
        client
    }

    /// Returns the shared client, or `None` when not initialized.
    pub fn shared() -> Option<Arc<LogCenterClient>> {
        shared_slot().lock().unwrap().clone()
    }

    /// Enqueues an entry for delivery.
    ///
    /// Returns `true` when accepted, `false` when the queue is full or the
    /// client is shut down (entry dropped, never panics).
    pub fn add(&self, entry: LogEntry) -> bool {
        if !self.running.load(Ordering::Acquire) {
            return false;
        }
        let mut payload = entry.into_map();
        // Static fields fill gaps only — entry fields take precedence.
        for (key, value) in self.config.static_fields() {
            payload.entry(key.clone()).or_insert_with(|| value.clone());
        }
        let sender = self.sender.lock().unwrap();
        match sender.as_ref() {
            Some(tx) => match tx.try_send(Value::Object(payload)) {
                Ok(()) => {
                    self.pending.fetch_add(1, Ordering::AcqRel);
                    true
                }
                Err(_) => false,
            },
            None => false,
        }
    }

    /// Stops accepting entries and flushes the remaining queue.
    ///
    /// Waits up to `wait` for the sender thread to finish; the thread is
    /// guaranteed to terminate shortly after (the queue is drained and the
    /// channel is disconnected).
    pub fn shutdown(&self, wait: Duration) {
        if !self.running.swap(false, Ordering::AcqRel) {
            return;
        }
        // Drop the sender to wake the worker (recv returns Disconnected).
        self.sender.lock().unwrap().take();
        let done = self.done_rx.lock().unwrap().take();
        if let Some(done) = done {
            let _ = done.recv_timeout(wait);
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    /// Approximate number of entries waiting for delivery.
    pub fn pending_count(&self) -> usize {
        self.pending.load(Ordering::Acquire)
    }
}

struct Worker {
    config: LogCenterConfig,
    running: Arc<AtomicBool>,
    pending: Arc<AtomicUsize>,
    rx: Receiver<Value>,
    done_tx: mpsc::Sender<()>,
}

impl Worker {
    fn run(self) {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(self.config.timeout())
            .timeout_read(self.config.timeout())
            .timeout_write(self.config.timeout())
            .build();
        loop {
            let batch = self.drain_batch();
            if batch.is_empty() {
                if self.running.load(Ordering::Acquire) {
                    continue;
                }
                break;
            }
            self.pending.fetch_sub(batch.len(), Ordering::AcqRel);
            self.send_batch(&agent, batch);
        }
        let _ = self.done_tx.send(());
    }

    fn drain_batch(&self) -> Vec<Value> {
        let mut batch = Vec::with_capacity(self.config.batch_size());
        match self.rx.recv_timeout(self.config.flush_interval()) {
            Ok(first) => {
                batch.push(first);
                // Small accumulation window so entries logged together form one batch.
                thread::sleep(ACCUMULATION_WINDOW);
                for _ in 1..self.config.batch_size() {
                    match self.rx.try_recv() {
                        Ok(item) => batch.push(item),
                        Err(_) => break,
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => {}
        }
        batch
    }

    fn send_batch(&self, agent: &ureq::Agent, batch: Vec<Value>) {
        // A batch of JSON values always serializes — best-effort otherwise.
        let Ok(body) = serde_json::to_string(&batch) else {
            return;
        };
        let mut request = agent
            .post(&self.config.ingest_url())
            .set("Content-Type", "application/json");
        if !self.config.token().is_empty() {
            request = request.set("Authorization", &format!("Bearer {}", self.config.token()));
        }
        // Non-2xx responses and transport errors are dropped silently
        // (best-effort delivery).
        let _ = request.send_string(&body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::LogEntry;

    #[test]
    fn rejects_after_shutdown() {
        let client = LogCenterClient::new(
            LogCenterConfig::builder()
                .endpoint("http://127.0.0.1:1")
                .build()
                .unwrap(),
        );
        client.shutdown(Duration::from_millis(200));
        assert!(!client.add(LogEntry::builder().level("INFO").message("late").build()));
    }

    #[test]
    fn survives_unreachable_endpoint() {
        let client = LogCenterClient::new(
            LogCenterConfig::builder()
                .endpoint("http://127.0.0.1:1")
                .batch_size(5)
                .flush_interval(Duration::from_millis(50))
                .timeout(Duration::from_millis(200))
                .build()
                .unwrap(),
        );
        // Must never panic — best-effort delivery.
        assert!(client.add(LogEntry::builder().level("WARN").message("x").build()));
        client.shutdown(Duration::from_millis(500));
    }

    #[test]
    fn shared_initialize_replaces_previous() {
        let first = LogCenterClient::initialize(
            LogCenterConfig::builder()
                .endpoint("http://127.0.0.1:1")
                .build()
                .unwrap(),
        );
        assert!(Arc::ptr_eq(&first, &LogCenterClient::shared().unwrap()));
        let second = LogCenterClient::initialize(
            LogCenterConfig::builder()
                .endpoint("http://127.0.0.1:1")
                .build()
                .unwrap(),
        );
        assert!(Arc::ptr_eq(&second, &LogCenterClient::shared().unwrap()));
        assert!(
            !first.is_running(),
            "previous shared client must be shut down"
        );
    }
}
