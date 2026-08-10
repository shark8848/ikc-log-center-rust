// SPDX-FileCopyrightText: 2026 shark8848 <admin@sharky-ai.com>
// SPDX-License-Identifier: MIT

//! Thread-local trace context — the Rust counterpart of the Java SDK's
//! `TraceContext` (itself a mirror of the Python SDK's `contextvars`-based
//! `set_trace_context()`).
//!
//! Bind identifiers at the start of a request and always clear them at the end
//! to avoid leaking into pooled threads:
//!
//! ```
//! use log_center_sdk::trace::TraceContext;
//!
//! TraceContext::set_trace_id("trace-abc");
//! // ... business logic logging ...
//! TraceContext::clear();
//! ```

use std::cell::RefCell;

thread_local! {
    static TRACE_ID: RefCell<Option<String>> = const { RefCell::new(None) };
    static SPAN_ID: RefCell<Option<String>> = const { RefCell::new(None) };
    static REQUEST_ID: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Thread-local trace identifiers attached to every log entry emitted on the
/// current thread.
pub struct TraceContext;

impl TraceContext {
    pub fn set_trace_id(value: &str) {
        set(&TRACE_ID, value);
    }

    pub fn set_span_id(value: &str) {
        set(&SPAN_ID, value);
    }

    pub fn set_request_id(value: &str) {
        set(&REQUEST_ID, value);
    }

    pub fn get_trace_id() -> Option<String> {
        TRACE_ID.with(|cell| cell.borrow().clone())
    }

    pub fn get_span_id() -> Option<String> {
        SPAN_ID.with(|cell| cell.borrow().clone())
    }

    pub fn get_request_id() -> Option<String> {
        REQUEST_ID.with(|cell| cell.borrow().clone())
    }

    /// Removes all trace identifiers from the current thread.
    pub fn clear() {
        TRACE_ID.with(|cell| *cell.borrow_mut() = None);
        SPAN_ID.with(|cell| *cell.borrow_mut() = None);
        REQUEST_ID.with(|cell| *cell.borrow_mut() = None);
    }
}

fn set(slot: &'static std::thread::LocalKey<RefCell<Option<String>>>, value: &str) {
    if value.is_empty() {
        slot.with(|cell| *cell.borrow_mut() = None);
    } else {
        slot.with(|cell| *cell.borrow_mut() = Some(value.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::TraceContext;

    #[test]
    fn set_get_clear_roundtrip() {
        TraceContext::set_trace_id("trace-1");
        TraceContext::set_span_id("span-1");
        TraceContext::set_request_id("req-1");
        assert_eq!(TraceContext::get_trace_id().as_deref(), Some("trace-1"));
        assert_eq!(TraceContext::get_span_id().as_deref(), Some("span-1"));
        assert_eq!(TraceContext::get_request_id().as_deref(), Some("req-1"));
        TraceContext::clear();
        assert_eq!(TraceContext::get_trace_id(), None);
        assert_eq!(TraceContext::get_span_id(), None);
        assert_eq!(TraceContext::get_request_id(), None);
    }

    #[test]
    fn empty_value_clears() {
        TraceContext::set_trace_id("x");
        TraceContext::set_trace_id("");
        assert_eq!(TraceContext::get_trace_id(), None);
    }

    #[test]
    fn isolated_per_thread() {
        TraceContext::set_trace_id("main-thread");
        std::thread::spawn(|| {
            assert_eq!(TraceContext::get_trace_id(), None);
            TraceContext::set_trace_id("worker-thread");
            assert_eq!(
                TraceContext::get_trace_id().as_deref(),
                Some("worker-thread")
            );
        })
        .join()
        .unwrap();
        assert_eq!(TraceContext::get_trace_id().as_deref(), Some("main-thread"));
        TraceContext::clear();
    }
}
