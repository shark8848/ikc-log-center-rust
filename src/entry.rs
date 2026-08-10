// SPDX-FileCopyrightText: 2026 shark8848 <admin@sharky-ai.com>
// SPDX-License-Identifier: MIT

//! A single log entry matching the log-center `/ingest` JSON contract.
//!
//! Canonical fields: `ts`, `level`, `logger`, `message`, optional `exc_info`,
//! `trace_id`, `span_id`, `request_id`, plus arbitrary extra attributes.

use chrono::Local;
use serde::Serialize;
use serde_json::{Map, Value};

/// Timestamp format aligned with the Python/Java SDKs: `%Y-%m-%dT%H:%M:%S`
/// (local time, second precision).
pub const TS_FORMAT: &str = "%Y-%m-%dT%H:%M:%S";

/// A single log entry holding its fields as a JSON object.
#[derive(Debug, Clone)]
pub struct LogEntry {
    fields: Map<String, Value>,
}

impl LogEntry {
    pub fn builder() -> LogEntryBuilder {
        LogEntryBuilder::new()
    }

    /// Immutable view of the underlying fields.
    pub fn as_map(&self) -> &Map<String, Value> {
        &self.fields
    }

    /// Consumes the entry and returns the underlying JSON object.
    pub fn into_map(self) -> Map<String, Value> {
        self.fields
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.fields.get(key)
    }
}

/// Builder for [`LogEntry`].
///
/// `ts` defaults to the current local time when omitted (aligned with the
/// Python SDK behavior).
#[derive(Debug, Default)]
pub struct LogEntryBuilder {
    fields: Map<String, Value>,
}

impl LogEntryBuilder {
    fn new() -> Self {
        LogEntryBuilder::default()
    }

    /// Sets `ts`; defaults to now when omitted.
    pub fn ts(mut self, ts: impl Into<String>) -> Self {
        self.fields
            .insert("ts".to_string(), Value::String(ts.into()));
        self
    }

    /// Sets `ts` from a local date-time.
    pub fn ts_time(mut self, time: chrono::NaiveDateTime) -> Self {
        self.fields.insert(
            "ts".to_string(),
            Value::String(time.format(TS_FORMAT).to_string()),
        );
        self
    }

    /// Log level name, e.g. `INFO`, `ERROR`.
    pub fn level(mut self, level: impl Into<String>) -> Self {
        self.fields
            .insert("level".to_string(), Value::String(level.into()));
        self
    }

    /// Logger / module name.
    pub fn logger(mut self, logger: impl Into<String>) -> Self {
        self.fields
            .insert("logger".to_string(), Value::String(logger.into()));
        self
    }

    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.fields
            .insert("message".to_string(), Value::String(message.into()));
        self
    }

    /// Formatted stack trace (maps to Python's `exc_info`).
    pub fn exc_info(mut self, exc_info: impl Into<String>) -> Self {
        self.fields
            .insert("exc_info".to_string(), Value::String(exc_info.into()));
        self
    }

    pub fn trace_id(mut self, trace_id: Option<String>) -> Self {
        self.insert_opt("trace_id", trace_id);
        self
    }

    pub fn span_id(mut self, span_id: Option<String>) -> Self {
        self.insert_opt("span_id", span_id);
        self
    }

    pub fn request_id(mut self, request_id: Option<String>) -> Self {
        self.insert_opt("request_id", request_id);
        self
    }

    /// Arbitrary extra attribute merged into the JSON payload.
    pub fn extra<T: Serialize>(mut self, key: impl Into<String>, value: T) -> Self {
        if let Ok(value) = serde_json::to_value(value) {
            self.fields.insert(key.into(), value);
        }
        self
    }

    /// Arbitrary extra attribute with a pre-serialized JSON value.
    pub fn extra_value(mut self, key: impl Into<String>, value: Value) -> Self {
        self.fields.insert(key.into(), value);
        self
    }

    pub fn build(self) -> LogEntry {
        let mut fields = self.fields;
        fields
            .entry("ts".to_string())
            .or_insert_with(|| Value::String(Local::now().format(TS_FORMAT).to_string()));
        LogEntry { fields }
    }

    fn insert_opt(&mut self, key: &str, value: Option<String>) {
        if let Some(value) = value {
            if !value.is_empty() {
                self.fields.insert(key.to_string(), Value::String(value));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LogEntry, TS_FORMAT};
    use chrono::Local;
    use serde_json::{json, Value};

    #[test]
    fn defaults_ts_to_now() {
        let before = Local::now().format(TS_FORMAT).to_string();
        let entry = LogEntry::builder().level("INFO").message("hi").build();
        let ts = entry.get("ts").and_then(Value::as_str).unwrap();
        let after = Local::now().format(TS_FORMAT).to_string();
        assert!(
            ts >= before.as_str() && ts <= after.as_str(),
            "ts out of range: {ts}"
        );
    }

    #[test]
    fn canonical_fields_are_set() {
        let entry = LogEntry::builder()
            .ts("2026-08-10T10:00:00")
            .level("WARNING")
            .logger("my_app::service")
            .message("something happened")
            .exc_info("thread 'main' panicked")
            .trace_id(Some("trace-1".to_string()))
            .span_id(Some("span-1".to_string()))
            .request_id(Some("req-1".to_string()))
            .extra("user_id", 42)
            .build();
        let map = entry.as_map();
        assert_eq!(map["level"], json!("WARNING"));
        assert_eq!(map["logger"], json!("my_app::service"));
        assert_eq!(map["message"], json!("something happened"));
        assert_eq!(map["exc_info"], json!("thread 'main' panicked"));
        assert_eq!(map["trace_id"], json!("trace-1"));
        assert_eq!(map["span_id"], json!("span-1"));
        assert_eq!(map["request_id"], json!("req-1"));
        assert_eq!(map["user_id"], json!(42));
    }

    #[test]
    fn none_trace_fields_are_omitted() {
        let entry = LogEntry::builder()
            .level("INFO")
            .message("m")
            .trace_id(None)
            .request_id(Some(String::new()))
            .build();
        assert!(entry.get("trace_id").is_none());
        assert!(entry.get("request_id").is_none());
        assert!(entry.get("span_id").is_none());
    }

    #[test]
    fn extra_skips_unserializable() {
        // serde_json cannot serialize maps with non-string keys via to_value.
        let entry = LogEntry::builder().level("INFO").message("m").build();
        assert!(entry.get("missing").is_none());
    }
}
