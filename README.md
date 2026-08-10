# ikc-log-center Rust SDK

[ikc-log-center](https://github.com/shark8848/ikc-log-center) 的 Rust 客户端 SDK：异步批量上报日志到 log-center Server 的 `/ingest` 接口，上报契约与 Python / Java SDK 完全对齐（Java SDK 见 [ikc-log-center-java](https://github.com/shark8848/ikc-log-center-java)）。

## 模块

| 模块 | 说明 |
| --- | --- |
| `client` | `LogCenterClient` 异步批量 HTTP 上报（有界队列 + 后台发送线程） |
| `config` | `LogCenterConfig` 不可变配置，支持 builder 与环境变量 |
| `entry` | `LogEntry` 日志条目 builder |
| `trace` | `TraceContext` 线程局部链路上下文 |
| `logger` | `log` crate 集成（`LogCenterLogger`），对应 Java 的 Logback / Log4j2 Appender |

## 版本兼容

| Rust SDK | log-center Server |
| --- | --- |
| 0.1.x | >= 1.4.x |

## 安装

```bash
cargo add log-center-sdk
```

或手动添加到 `Cargo.toml`：

```toml
[dependencies]
log-center-sdk = "0.1"
```

已发布至 [crates.io](https://crates.io/crates/log-center-sdk)，API 文档见 [docs.rs](https://docs.rs/log-center-sdk)。

## 快速开始

### 直接使用 client

```rust
use std::time::Duration;
use log_center_sdk::client::LogCenterClient;
use log_center_sdk::config::LogCenterConfig;
use log_center_sdk::entry::LogEntry;

fn main() {
    let client = LogCenterClient::initialize(
        LogCenterConfig::builder()
            .endpoint("http://localhost:9315")
            .token("your-api-token")
            .static_field("app", "my-service")
            .build()
            .unwrap(),
    );

    client.add(LogEntry::builder()
        .level("INFO")
        .logger("my_app::service")
        .message("hello from rust")
        .build());

    // 程序退出前冲刷队列
    client.shutdown(Duration::from_secs(3));
}
```

### 通过 `log` crate 集成（对应 Java Appender）

```rust
use log_center_sdk::client::LogCenterClient;
use log_center_sdk::config::LogCenterConfig;
use log_center_sdk::logger::LogCenterLogger;

fn main() {
    let client = LogCenterClient::initialize(
        LogCenterConfig::builder()
            .endpoint("http://localhost:9315")
            .static_field("app", "my-service")
            .build()
            .unwrap(),
    );
    LogCenterLogger::new(client).install(log::LevelFilter::Info).unwrap();

    log::info!("hello from rust");   // 自动携带 level/logger/message
    log::warn!("careful");           // level 归一化为 WARNING
}
```

Record 上的 key-values 会合并为扩展字段（对应 Java 的 MDC / context-data），`trace_id` / `span_id` / `request_id` 键优先取 `TraceContext`。

## 环境变量

与 Python / Java SDK 对齐：

| 变量 | 默认值 | 说明 |
| --- | --- | --- |
| `LOG_CENTER_URL` | 无（必填） | Server 地址，如 `http://localhost:9315` |
| `LOG_CENTER_TOKEN` | 空 | Bearer Token（Server 开启鉴权时必填） |
| `LOG_CENTER_TIMEOUT` | `2` | 请求超时（秒，可为小数） |
| `LOG_CENTER_QUEUE` | `1000` | 内存队列容量 |
| `LOG_CENTER_BATCH` | `50` | 每批上报条数 |

```rust
let config = LogCenterConfig::from_env().unwrap(); // 读取上述环境变量
```

## 链路上下文

```rust
use log_center_sdk::trace::TraceContext;

TraceContext::set_trace_id(trace_id);
// 业务日志自动携带 trace_id
TraceContext::clear(); // 务必在 finally 等价位置清除，避免线程复用泄漏
```

## 上报契约

- 端点：`POST {endpoint}/ingest`，JSON 数组批量上报，`Authorization: Bearer <token>`
- 字段：`ts`（`yyyy-MM-dd'T'HH:mm:ss`，本地时区）、`level`、`logger`、`message`，可选 `exc_info`、`trace_id`、`span_id`、`request_id` 及任意扩展字段
- level 归一化：`WARN` → `WARNING`，与 Python SDK 保持一致
- 投递策略：尽力而为（best-effort），队列满或服务不可达时静默丢弃，绝不影响业务

## 构建与测试

```bash
cargo build          # 构建
cargo test           # 单元测试 + 集成测试（本地 HTTP server）
cargo run --example e2e_demo   # 端到端示例（默认 http://localhost:9315）
```

## 端到端示例

`examples/e2e_demo.rs` 演示向本地 Server 上报带 trace 上下文的日志：

```bash
cargo run --example e2e_demo
curl "http://localhost:9315/search?trace_id=rust-e2e-trace-001"
```

## License

MIT
