---
name: bifang-rust-best-practices
description: 为编写、重构和修复跨宿主 Rust 代码提供 BeautifulRust 写法指引，覆盖所有权、类型、错误、异步及 deslop-please 结构检查。
---

# Rust 写法与代码质量

服务端和客户端的关系型数据库统一用 SeaORM + Entity，查询用 SeaQuery。只有复杂查询难以表达或实测需要性能优化时才考虑直接使用 SQLx。TLS 统一用 Rustls。见[数据库与 TLS 规则](./references/agents-database-tls.md)。

跨任务读取先约定[取消与提交边界](./references/async-cancellation.md)。

自绘图像、图表或固定画布出现缺字、截断时查[字形测量与绘制](./references/text-rendering.md)。

异步取消、大数据量或内存压力按[有界计算和等价性验证](./references/bounded-processing.md)定位。

适用于 Core、库、工具和宿主中的 Rust 代码。从实际 Cargo 成员确认公开 API、工具链、lint 和测试入口。需要详细写法或规则出处时查阅 [BeautifulRust 写法指南](https://github.com/morganlinton/BeautifulRust/blob/main/skills/rust-best-practices/SKILL.md)。

- 用所有权和借用表达数据生命周期。公开接口按调用方的实际使用方式决定借用或转移所有权。
- 用领域类型表达互斥状态和已校验的值。用 `Result` 传递可预期失败，在适配边界补充操作上下文并映射稳定错误。
- 异步工作明确取消、资源回收与并发归属。涉及 `unsafe` 或 FFI 时，记录调用者必须满足的前提和所有权约定。
- 沿用项目的 lint 策略以及宿主全局 Cargo 配置与输出目录（不得通过脚本或参数私自修改 `target-dir`）。执行覆盖本次变更的格式检查、项目约定的 Clippy 检查及非空测试，记录实际命中的用例。
- 暂存 Rust 源码或 Cargo 清单变更后，按[本地提交检查](./references/agents-rust-commit.md)核对检查范围及诊断。Harness `push` 会在推送前再次检查。工具安装、运行和修复规则见 [下游 AGENTS.md 的 Rust 代码结构检查](./references/agents-deslop-please.md)。
