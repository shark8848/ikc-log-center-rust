// SPDX-FileCopyrightText: 2026 shark8848 <admin@sharky-ai.com>
// SPDX-License-Identifier: MIT

//! Immutable client configuration.
//!
//! Environment variables are aligned with the Python/Java SDKs:
//! `LOG_CENTER_URL`, `LOG_CENTER_TOKEN`, `LOG_CENTER_TIMEOUT` (seconds),
//! `LOG_CENTER_QUEUE`, `LOG_CENTER_BATCH`.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use serde_json::Value;

/// Default batch size (entries per HTTP request).
pub const DEFAULT_BATCH_SIZE: usize = 50;
/// Default queue capacity (entries buffered in memory).
pub const DEFAULT_QUEUE_SIZE: usize = 1000;
/// Default per-request timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_millis(2000);
/// Default max wait before flushing a partial batch.
pub const DEFAULT_FLUSH_INTERVAL: Duration = Duration::from_millis(1000);

/// Error returned when building a [`LogCenterConfig`] from invalid input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for ConfigError {}

/// Immutable client configuration.
#[derive(Debug, Clone)]
pub struct LogCenterConfig {
    endpoint: String,
    token: String,
    batch_size: usize,
    queue_size: usize,
    timeout: Duration,
    flush_interval: Duration,
    static_fields: BTreeMap<String, Value>,
}

impl LogCenterConfig {
    /// Builds configuration from environment variables (Python SDK aligned).
    ///
    /// Returns an error when `LOG_CENTER_URL` is missing or empty.
    pub fn from_env() -> Result<LogCenterConfig, ConfigError> {
        let mut b = LogCenterConfig::builder();
        if let Ok(url) = std::env::var("LOG_CENTER_URL") {
            if !url.is_empty() {
                b = b.endpoint(url);
            }
        }
        if let Ok(token) = std::env::var("LOG_CENTER_TOKEN") {
            if !token.is_empty() {
                b = b.token(token);
            }
        }
        if let Ok(raw) = std::env::var("LOG_CENTER_TIMEOUT") {
            if let Ok(secs) = raw.trim().parse::<f64>() {
                b = b.timeout(Duration::from_millis((secs * 1000.0) as u64));
            }
        }
        b = b
            .queue_size(int_env("LOG_CENTER_QUEUE", DEFAULT_QUEUE_SIZE))
            .batch_size(int_env("LOG_CENTER_BATCH", DEFAULT_BATCH_SIZE));
        b.build()
    }

    pub fn builder() -> LogCenterConfigBuilder {
        LogCenterConfigBuilder::default()
    }

    /// The base endpoint, without a trailing slash.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Ingest URL: `{endpoint}/ingest`.
    pub fn ingest_url(&self) -> String {
        format!("{}/ingest", self.endpoint)
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn batch_size(&self) -> usize {
        self.batch_size
    }

    pub fn queue_size(&self) -> usize {
        self.queue_size
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    pub fn flush_interval(&self) -> Duration {
        self.flush_interval
    }

    /// Fields merged into every entry (e.g. `app`, `language`).
    pub fn static_fields(&self) -> &BTreeMap<String, Value> {
        &self.static_fields
    }
}

fn int_env(key: &str, default: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|raw| raw.trim().parse::<usize>().ok())
        .unwrap_or(default)
}

/// Builder for [`LogCenterConfig`].
#[derive(Debug, Clone)]
pub struct LogCenterConfigBuilder {
    endpoint: Option<String>,
    token: String,
    batch_size: usize,
    queue_size: usize,
    timeout: Duration,
    flush_interval: Duration,
    static_fields: BTreeMap<String, Value>,
}

impl Default for LogCenterConfigBuilder {
    fn default() -> Self {
        LogCenterConfigBuilder {
            endpoint: None,
            token: String::new(),
            batch_size: DEFAULT_BATCH_SIZE,
            queue_size: DEFAULT_QUEUE_SIZE,
            timeout: DEFAULT_TIMEOUT,
            flush_interval: DEFAULT_FLUSH_INTERVAL,
            static_fields: BTreeMap::new(),
        }
    }
}

impl LogCenterConfigBuilder {
    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    pub fn token(mut self, token: impl Into<String>) -> Self {
        self.token = token.into();
        self
    }

    pub fn batch_size(mut self, batch_size: usize) -> Self {
        self.batch_size = batch_size;
        self
    }

    pub fn queue_size(mut self, queue_size: usize) -> Self {
        self.queue_size = queue_size;
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Max wait before flushing a partial batch (background worker poll cycle).
    pub fn flush_interval(mut self, flush_interval: Duration) -> Self {
        self.flush_interval = flush_interval;
        self
    }

    /// Field attached to every log entry.
    pub fn static_field(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.static_fields.insert(key.into(), value.into());
        self
    }

    pub fn build(self) -> Result<LogCenterConfig, ConfigError> {
        let endpoint = match self.endpoint {
            Some(endpoint) if !endpoint.is_empty() => endpoint,
            _ => return Err(ConfigError("endpoint is required".to_string())),
        };
        let endpoint = endpoint.strip_suffix('/').unwrap_or(&endpoint).to_string();
        let batch_size = self.batch_size.max(1);
        let queue_size = self.queue_size.max(batch_size);
        let timeout = self.timeout.max(Duration::from_millis(100));
        let flush_interval = self.flush_interval.max(Duration::from_millis(50));
        Ok(LogCenterConfig {
            endpoint,
            token: self.token,
            batch_size,
            queue_size,
            timeout,
            flush_interval,
            static_fields: self.static_fields,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serializes env-var tests — Rust runs tests in parallel by default and
    /// `std::env` is process-global.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn defaults_match_java_sdk() {
        let config = LogCenterConfig::builder()
            .endpoint("http://localhost:9315")
            .build()
            .unwrap();
        assert_eq!(config.endpoint(), "http://localhost:9315");
        assert_eq!(config.ingest_url(), "http://localhost:9315/ingest");
        assert_eq!(config.token(), "");
        assert_eq!(config.batch_size(), DEFAULT_BATCH_SIZE);
        assert_eq!(config.queue_size(), DEFAULT_QUEUE_SIZE);
        assert_eq!(config.timeout(), DEFAULT_TIMEOUT);
        assert_eq!(config.flush_interval(), DEFAULT_FLUSH_INTERVAL);
    }

    #[test]
    fn endpoint_required() {
        assert_eq!(
            LogCenterConfig::builder().build().unwrap_err(),
            ConfigError("endpoint is required".to_string())
        );
    }

    #[test]
    fn trailing_slash_is_stripped() {
        let config = LogCenterConfig::builder()
            .endpoint("http://localhost:9315/")
            .build()
            .unwrap();
        assert_eq!(config.endpoint(), "http://localhost:9315");
    }

    #[test]
    fn values_are_clamped() {
        let config = LogCenterConfig::builder()
            .endpoint("http://x")
            .batch_size(0)
            .queue_size(1)
            .timeout(Duration::from_millis(1))
            .flush_interval(Duration::ZERO)
            .build()
            .unwrap();
        assert_eq!(config.batch_size(), 1);
        assert_eq!(config.queue_size(), 1);
        assert_eq!(config.timeout(), Duration::from_millis(100));
        assert_eq!(config.flush_interval(), Duration::from_millis(50));
    }

    #[test]
    fn static_fields_are_kept() {
        let config = LogCenterConfig::builder()
            .endpoint("http://x")
            .static_field("app", "my-app")
            .static_field("language", "rust")
            .build()
            .unwrap();
        assert_eq!(
            config.static_fields()["app"],
            Value::String("my-app".into())
        );
        assert_eq!(
            config.static_fields()["language"],
            Value::String("rust".into())
        );
    }

    #[test]
    fn from_env_reads_variables() {
        let _guard = ENV_LOCK.lock().unwrap();
        std::env::set_var("LOG_CENTER_URL", "http://env-host:9315");
        std::env::set_var("LOG_CENTER_TOKEN", "env-token");
        std::env::set_var("LOG_CENTER_TIMEOUT", "0.5");
        std::env::set_var("LOG_CENTER_QUEUE", "200");
        std::env::set_var("LOG_CENTER_BATCH", "10");
        let config = LogCenterConfig::from_env().unwrap();
        assert_eq!(config.endpoint(), "http://env-host:9315");
        assert_eq!(config.token(), "env-token");
        assert_eq!(config.timeout(), Duration::from_millis(500));
        assert_eq!(config.queue_size(), 200);
        assert_eq!(config.batch_size(), 10);
        std::env::remove_var("LOG_CENTER_URL");
        std::env::remove_var("LOG_CENTER_TOKEN");
        std::env::remove_var("LOG_CENTER_TIMEOUT");
        std::env::remove_var("LOG_CENTER_QUEUE");
        std::env::remove_var("LOG_CENTER_BATCH");
    }

    #[test]
    fn from_env_missing_url_errors() {
        let _guard = ENV_LOCK.lock().unwrap();
        std::env::remove_var("LOG_CENTER_URL");
        assert!(LogCenterConfig::from_env().is_err());
    }

    #[test]
    fn from_env_ignores_bad_values() {
        let _guard = ENV_LOCK.lock().unwrap();
        std::env::set_var("LOG_CENTER_URL", "http://x");
        std::env::set_var("LOG_CENTER_TIMEOUT", "abc");
        std::env::set_var("LOG_CENTER_QUEUE", "xyz");
        let config = LogCenterConfig::from_env().unwrap();
        assert_eq!(config.timeout(), DEFAULT_TIMEOUT);
        assert_eq!(config.queue_size(), DEFAULT_QUEUE_SIZE);
        std::env::remove_var("LOG_CENTER_URL");
        std::env::remove_var("LOG_CENTER_TIMEOUT");
        std::env::remove_var("LOG_CENTER_QUEUE");
    }
}
