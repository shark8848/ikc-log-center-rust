// SPDX-FileCopyrightText: 2026 shark8848 <admin@sharky-ai.com>
// SPDX-License-Identifier: MIT

//! End-to-end demo — the Rust counterpart of the Java SDK's `E2EDemo`.
//!
//! Delivers two log entries (with trace context) to a local log-center server,
//! then flushes and exits.
//!
//! Usage: `cargo run --example e2e_demo [endpoint]`

use std::time::Duration;

use log_center_sdk::client::LogCenterClient;
use log_center_sdk::config::LogCenterConfig;
use log_center_sdk::entry::LogEntry;
use log_center_sdk::trace::TraceContext;

fn main() {
    let endpoint = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "http://localhost:9315".to_string());

    let client = LogCenterClient::initialize(
        LogCenterConfig::builder()
            .endpoint(endpoint)
            .static_field("app", "rust-e2e")
            .static_field("language", "rust")
            .flush_interval(Duration::from_millis(200))
            .build()
            .expect("invalid config"),
    );

    TraceContext::set_trace_id("rust-e2e-trace-001");
    let ok1 = client.add(
        LogEntry::builder()
            .level("INFO")
            .logger("e2e_demo")
            .message("hello from rust sdk e2e")
            .trace_id(TraceContext::get_trace_id())
            .build(),
    );
    let ok2 = client.add(
        LogEntry::builder()
            .level("ERROR")
            .logger("e2e_demo")
            .message("simulated failure")
            .exc_info("panicked at src/main.rs:1:\nboom")
            .trace_id(TraceContext::get_trace_id())
            .build(),
    );
    println!("enqueued: {ok1}, {ok2}");

    // Allow the worker to flush, then stop gracefully.
    std::thread::sleep(Duration::from_millis(1500));
    TraceContext::clear();
    client.shutdown(Duration::from_secs(3));
    println!("done");
}
