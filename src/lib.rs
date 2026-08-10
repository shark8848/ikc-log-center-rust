// SPDX-FileCopyrightText: 2026 shark8848 <admin@sharky-ai.com>
// SPDX-License-Identifier: MIT

//! # ikc-log-center Rust SDK
//!
//! 异步批量上报日志到 [ikc-log-center](https://github.com/shark8848/ikc-log-center)
//! Server 的 `/ingest` 接口，上报契约与 Python / Java SDK 完全对齐：
//!
//! - 端点：`POST {endpoint}/ingest`，JSON 数组批量上报，`Authorization: Bearer <token>`
//! - 字段：`ts`（`yyyy-MM-dd'T'HH:mm:ss`）、`level`、`logger`、`message`，
//!   可选 `exc_info`、`trace_id`、`span_id`、`request_id` 及任意扩展字段
//! - level 归一化：`WARN` → `WARNING`，与 Python SDK 保持一致
//! - 投递策略：尽力而为（best-effort），队列满或服务不可达时静默丢弃，绝不影响业务
//!
//! ## 快速开始
//!
//! ```no_run
//! use std::time::Duration;
//! use log_center_sdk::client::LogCenterClient;
//! use log_center_sdk::config::LogCenterConfig;
//! use log_center_sdk::entry::LogEntry;
//!
//! let client = LogCenterClient::initialize(
//!     LogCenterConfig::builder()
//!         .endpoint("http://localhost:9315")
//!         .token("your-api-token")
//!         .static_field("app", "my-service")
//!         .build()
//!         .unwrap(),
//! );
//!
//! client.add(LogEntry::builder()
//!     .level("INFO")
//!     .logger("my_app::service")
//!     .message("hello from rust")
//!     .build());
//!
//! // 程序退出前冲刷队列
//! client.shutdown(Duration::from_secs(3));
//! ```

pub mod client;
pub mod config;
pub mod entry;
pub mod levels;
#[cfg(feature = "log-integration")]
pub mod logger;
pub mod trace;
