# 共用 Rust 技术标准

新功能按场景采用下列默认选型。已有项目沿用已确认的运行时、数据格式与锁策略。依赖版本以项目锁和[共用候选记录](./registry-candidates.json)为准，只为已使用的能力启用所需特性。

服务端、客户端和共享核心执行同一份[数据库与 TLS 规则](../../bifang-rust-best-practices/references/agents-database-tls.md)。修改既有路径时保留历史迁移、事务语义和对外合同，按目标平台验证兼容性。

| 场景 | 默认选型与用法 |
| --- | --- |
| 异步运行时 | 需要异步执行器、网络 I/O 或任务协调时用 Tokio。由宿主创建或提供运行时，共享库沿用调用方的运行时。按实际用途启用 `net`、`time`、`sync` 或 `fs` 等特性。 [Tokio](https://tokio.rs/) |
| 业务日期和时间 | 用 Jiff `Timestamp` 表示确定的时点，`ZonedDateTime` 表示带时区的业务日期时间，`civil::Date` 表示仅包含年月日的业务日期。跨 API、存储或消息边界时，保留合同中的时区、格式和精度。时区换算或账期涉及夏令时切换时，验证缺失和重复的本地时间。 [Jiff](https://docs.rs/jiff/1.1.1/jiff/) |
| 耗时、超时和期限 | 同步路径用 `std::time::Instant` 与 `Duration`，Tokio 异步路径用 `tokio::time`。业务生效与过期时点按 Jiff 类型处理。 [Tokio Instant](https://docs.rs/tokio/latest/tokio/time/struct.Instant.html) |
| 序列化 | 用 Serde 定义数据结构，JSON 边界使用 `serde_json`。在接口与存储边界依照合同处理键名和时间戳，复用已有序列化格式。 [Serde](https://serde.rs/) |
| 结构化日志 | 用 `tracing` 记录事件、关联字段和操作跨度。日志订阅器由宿主统一初始化。 [tracing](https://docs.rs/tracing/latest/tracing/) |
| 错误处理 | 库、领域层和调用方需要按类型分支的错误用 `thiserror` 定义枚举，在变体中保留来源错误。应用入口、启动装配和只需上报的错误用 `anyhow` 携带上下文。库的公开 API 不返回 `anyhow::Error`。需要汇总多个 SDK 或回调错误且调用方不分支时，可用 `Box<dyn Error + Send + Sync>`。 [thiserror](https://docs.rs/thiserror/latest/thiserror/) · [anyhow](https://docs.rs/anyhow/latest/anyhow/) |
| 配置 | 用 `config` 在启动时一次性读取环境变量、配置文件等来源，反序列化为带类型的设置结构，再显式传给各组件。凭据只从部署注入，设置结构不派生会打印凭据的 `Debug`。 [config](https://docs.rs/config/latest/config/) |
| 关系型数据库 | SQLite、PostgreSQL、MySQL 统一使用 SeaORM + Entity。表和列由 `Entity`、`Column` 映射，写入用 `ActiveModel` 或带条件的实体更新。迁移用匹配版本的 `sea-orm-migration`。客户端本地库同样适用。 |
| 查询 | 统一用 SeaQuery。实体查询通过 `Entity::find()` 等构造 SeaQuery 语句，联表、聚合、子查询等用 `sea_orm::sea_query::{Query, Expr}` 配合实体和列标识。由同一 SeaORM 连接或事务执行，保留绑定值。 |
| 直接使用 SQLx | 仅在复杂查询难以用 SeaQuery 表达，或执行计划与对照测量确认存在性能瓶颈时考虑。按语句写明表达限制或测量结果，绑定参数，复用原连接池并保持事务边界。验证结果等价和失败回滚。已有 SQLx 依赖不自动构成例外。 |
| TLS | 入站和出站 TLS 统一使用 Rustls，覆盖 HTTPS、WSS、gRPC、数据库和中间件连接。关闭其他 TLS 后端的默认特性，保留证书链与主机名校验。通过 `cargo tree -e features` 按实际目标和特性检查依赖合并结果，验证有效证书可连接、错误证书被拒绝。 |
| 出站 HTTP | 用 `reqwest` 异步客户端，关闭默认特性并启用 `rustls`。在宿主内复用同一个 `Client`，为每次请求设置超时。 [reqwest](https://docs.rs/reqwest/latest/reqwest/) |
| 标识符 | 用 `uuid`。新建数据库主键和需要按时间排序的 ID 用 v7，与时间无关的随机标识用 v4。 [uuid](https://docs.rs/uuid/latest/uuid/) |
| 测试 | 单元与集成测试用内置 `#[test]`，异步测试用 `#[tokio::test]`。结构化输出的快照用 `insta`，外部 HTTP 依赖用 `wiremock` 模拟，需要真实数据库或中间件时用 `testcontainers`。命令行程序用 `assert_cmd`。 [insta](https://insta.rs/) · [wiremock](https://docs.rs/wiremock/latest/wiremock/) · [testcontainers](https://docs.rs/testcontainers/latest/testcontainers/) |

SeaORM 开启 `macros`，通过 `sea_orm::sea_query` 复用对应版本的 SeaQuery。ORM 和迁移库按方言启用 `sqlx-sqlite`、`sqlx-postgres` 或 `sqlx-mysql`。这些特性选择底层驱动，业务代码无需另加 SQLx。仅本地 SQLite 用 `runtime-tokio`，PostgreSQL 和 MySQL 用 `runtime-tokio-rustls`，部署时另核对连接配置是否要求加密及验证服务端身份。 [SeaORM 驱动与运行时](https://www.sea-ql.org/SeaORM/docs/install-and-config/database-and-async-runtime/) · [参数与事务](./compatibility-feedback.md)
