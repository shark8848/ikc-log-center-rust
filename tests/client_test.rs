// SPDX-FileCopyrightText: 2026 shark8848 <admin@sharky-ai.com>
// SPDX-License-Identifier: MIT

//! Integration tests against a local HTTP server — the Rust counterpart of
//! the Java SDK's `LogCenterClientTest`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use log_center_sdk::client::LogCenterClient;
use log_center_sdk::config::LogCenterConfig;
use log_center_sdk::entry::LogEntry;
use log_center_sdk::trace::TraceContext;

/// Captured HTTP request (body + auth header) for assertions.
struct Captured {
    body: String,
    auth: String,
}

fn capture_server() -> (
    Arc<tiny_http::Server>,
    Arc<Mutex<Vec<Captured>>>,
    std::thread::JoinHandle<()>,
) {
    let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
    let server_clone = server.clone();
    let captured = Arc::new(Mutex::new(Vec::new()));
    let captured_clone = captured.clone();
    let handle = std::thread::spawn(move || {
        for mut request in server_clone.incoming_requests() {
            let mut body = String::new();
            let _ = request.as_reader().read_to_string(&mut body);
            let auth = request
                .headers()
                .iter()
                .find(|h| h.field.equiv("Authorization"))
                .map(|h| h.value.as_str().to_string())
                .unwrap_or_default();
            captured_clone.lock().unwrap().push(Captured { body, auth });
            let _ = request.respond(tiny_http::Response::from_string("{\"status\":\"ok\"}"));
        }
    });
    (server, captured, handle)
}

/// Stops the capture server thread (used at the end of each test).
fn stop_server(server: Arc<tiny_http::Server>, handle: std::thread::JoinHandle<()>) {
    server.unblock();
    drop(server);
    let _ = handle.join();
}

#[test]
fn delivers_batch_with_auth_header() {
    let (server, captured, server_thread) = capture_server();
    let port = server.server_addr().to_ip().unwrap().port();
    let endpoint = format!("http://127.0.0.1:{port}");

    let config = LogCenterConfig::builder()
        .endpoint(endpoint)
        .token("test-token-123")
        .batch_size(10)
        .flush_interval(Duration::from_millis(100))
        .static_field("app", "rust-demo")
        .build()
        .unwrap();
    let client = LogCenterClient::new(config);

    TraceContext::set_trace_id("trace-abc");
    let accepted = client.add(
        LogEntry::builder()
            .level("INFO")
            .logger("rust_demo")
            .message("hello from rust")
            .trace_id(TraceContext::get_trace_id())
            .build(),
    );
    TraceContext::clear();
    assert!(accepted, "entry must be accepted");

    // Shutdown flushes the queue and waits for the sender thread.
    client.shutdown(Duration::from_secs(5));

    let captured = captured.lock().unwrap();
    assert_eq!(captured.len(), 1, "exactly one batch expected");
    let value: serde_json::Value = serde_json::from_str(&captured[0].body).unwrap();
    assert!(value.is_array(), "payload must be a JSON array");
    let entry = &value[0];
    assert_eq!(entry["level"], "INFO");
    assert_eq!(entry["logger"], "rust_demo");
    assert_eq!(entry["message"], "hello from rust");
    assert_eq!(entry["trace_id"], "trace-abc");
    assert_eq!(entry["app"], "rust-demo", "static field must be merged");
    assert_eq!(
        entry["ts"].as_str().unwrap().len(),
        19,
        "ts must be yyyy-MM-ddTHH:mm:ss"
    );
    assert_eq!(captured[0].auth, "Bearer test-token-123");
    drop(captured);
    stop_server(server, server_thread);
}

#[test]
fn entry_fields_override_static_fields() {
    let (server, captured, server_thread) = capture_server();
    let port = server.server_addr().to_ip().unwrap().port();
    let endpoint = format!("http://127.0.0.1:{port}");

    let config = LogCenterConfig::builder()
        .endpoint(endpoint)
        .flush_interval(Duration::from_millis(100))
        .static_field("app", "static-app")
        .build()
        .unwrap();
    let client = LogCenterClient::new(config);

    assert!(client.add(
        LogEntry::builder()
            .level("WARN")
            .message("m")
            .extra("app", "entry-app")
            .build(),
    ));
    client.shutdown(Duration::from_secs(5));

    let captured = captured.lock().unwrap();
    let value: serde_json::Value = serde_json::from_str(&captured[0].body).unwrap();
    assert_eq!(
        value[0]["app"], "entry-app",
        "entry field wins over static field"
    );
    drop(captured);
    stop_server(server, server_thread);
}

#[test]
fn batches_are_delivered_when_queue_has_more_than_batch_size() {
    let (server, captured, server_thread) = capture_server();
    let port = server.server_addr().to_ip().unwrap().port();
    let endpoint = format!("http://127.0.0.1:{port}");

    let config = LogCenterConfig::builder()
        .endpoint(endpoint)
        .batch_size(5)
        .flush_interval(Duration::from_millis(100))
        .build()
        .unwrap();
    let client = LogCenterClient::new(config);

    let total = 12;
    for i in 0..total {
        assert!(client.add(
            LogEntry::builder()
                .level("INFO")
                .logger("bulk")
                .message(format!("msg-{i}"))
                .build(),
        ));
    }
    client.shutdown(Duration::from_secs(5));

    let captured = captured.lock().unwrap();
    let delivered: usize = captured
        .iter()
        .map(|c| {
            let value: serde_json::Value = serde_json::from_str(&c.body).unwrap();
            value.as_array().unwrap().len()
        })
        .sum();
    assert_eq!(delivered, total, "all entries must be delivered");
    drop(captured);
    stop_server(server, server_thread);
}
