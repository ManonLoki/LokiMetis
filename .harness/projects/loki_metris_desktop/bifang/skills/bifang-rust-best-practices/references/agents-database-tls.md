## Rust 数据库与 TLS

- 服务端和客户端（含本地 SQLite）统一用 SeaORM 的 Entity 模式访问关系型数据库，用 `ActiveModel` 写入，用 SeaQuery（`sea_orm::sea_query`）构造查询。仅当复杂查询难以表达，或实测确认需要性能优化时，才考虑直接使用 SQLx。写明原因，绑定参数并保持原有事务边界。
- 服务端和客户端的 TLS 统一使用 Rustls。按实际启用的 Cargo 特性检查依赖树，保留证书链及主机名校验，禁止回退到明文或其他 TLS 后端。
