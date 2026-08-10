// SPDX-FileCopyrightText: 2026 shark8848 <admin@sharky-ai.com>
// SPDX-License-Identifier: MIT

//! `log` crate integration — the Rust counterpart of the Java SDK's Logback /
//! Log4j2 appenders.
//!
//! Implements [`log::Log`] so every record emitted through the standard
//! `log` facade is delivered to log-center:
//!
//! ```
//! use log_center_sdk::config::LogCenterConfig;
//! use log_center_sdk::client::LogCenterClient;
//! use log_center_sdk::logger::LogCenterLogger;
//!
//! let client = LogCenterClient::initialize(
//!     LogCenterConfig::builder()
//!         .endpoint("http://localhost:9315")
//!         .static_field("app", "my-service")
//!         .build()
//!         .unwrap(),
//! );
//! LogCenterLogger::new(client).install(log::LevelFilter::Info).unwrap();
//! log::info!("hello from rust");
//! ```

use std::sync::Arc;

use serde_json::Value;

use crate::client::LogCenterClient;
use crate::entry::LogEntry;
use crate::levels;
use crate::trace::TraceContext;

/// `log` crate logger delivering records to log-center.
///
/// Field mapping (aligned with the Java appenders):
/// - `level` — canonicalized ([`levels::canonical`], `WARN` → `WARNING`)
/// - `logger` — the record target
/// - `message` — the formatted arguments
/// - `trace_id` / `span_id` / `request_id` — from [`TraceContext`]
/// - key-values on the record are merged as extra fields (when `include_kv`,
///   the counterpart of the Java MDC / context-data merging)
pub struct LogCenterLogger {
    client: Arc<LogCenterClient>,
    include_kv: bool,
}

impl LogCenterLogger {
    pub fn new(client: Arc<LogCenterClient>) -> Self {
        LogCenterLogger {
            client,
            include_kv: true,
        }
    }

    /// Whether record key-values are merged into the entry as extra fields.
    /// Defaults to `true`.
    pub fn include_kv(mut self, include_kv: bool) -> Self {
        self.include_kv = include_kv;
        self
    }

    /// Registers this logger as the process-wide `log` logger.
    pub fn install(self, max_level: log::LevelFilter) -> Result<(), log::SetLoggerError> {
        log::set_boxed_logger(Box::new(self))?;
        log::set_max_level(max_level);
        Ok(())
    }
}

impl log::Log for LogCenterLogger {
    fn enabled(&self, _metadata: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        let mut builder = LogEntry::builder()
            .level(levels::canonical(record.level().as_str()))
            .logger(record.target())
            .message(record.args().to_string())
            .trace_id(TraceContext::get_trace_id())
            .span_id(TraceContext::get_span_id())
            .request_id(TraceContext::get_request_id());

        if self.include_kv {
            let mut collector = KvCollector::default();
            // Best-effort: kv sources that cannot be visited are skipped.
            let _ = record.key_values().visit(&mut collector);
            for (key, value) in collector.fields {
                builder = builder.extra_value(key, value);
            }
        }

        let _ = self.client.add(builder.build());
    }

    fn flush(&self) {
        // Delivery is asynchronous; shutdown(&self) drains the queue.
    }
}

#[derive(Default)]
struct KvCollector {
    fields: Vec<(String, Value)>,
}

impl log::kv::VisitSource<'_> for KvCollector {
    fn visit_pair(
        &mut self,
        key: log::kv::Key<'_>,
        value: log::kv::Value<'_>,
    ) -> Result<(), log::kv::Error> {
        // Trace keys already resolved from TraceContext above take precedence.
        if matches!(key.as_str(), "trace_id" | "span_id" | "request_id") {
            return Ok(());
        }
        self.fields
            .push((key.as_str().to_string(), Value::String(value.to_string())));
        Ok(())
    }
}
