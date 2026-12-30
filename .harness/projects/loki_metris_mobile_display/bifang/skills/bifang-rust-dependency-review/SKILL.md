---
name: bifang-rust-dependency-review
description: 选择毕方 Rust 项目的共用技术栈，核对新增、替换或提高直接依赖下界时的稳定候选、最小特性、Cargo 锁策略和兼容验证。
---

# Cargo 依赖与锁策略

服务端和客户端共用[数据库与 TLS 规则](../bifang-rust-best-practices/references/agents-database-tls.md)。按[共用 Rust 技术标准](./references/technology-standards.md)核对 SeaORM Entity、SeaQuery、直接使用 SQLx 的理由，以及 Rustls 的实际启用路径。

存在第三方补丁时记录精确来源、目标、补丁依赖和退役条件，按[阶段与门禁](../bifang-workflow-stages/SKILL.md)中的补丁协议核对。用实际 lock 和依赖树确认使用了预期来源，升级时分别跑原版与试应用版。

宿主工具另行生成 Cargo 工作区时，分别检查项目和生成目录中的清单、锁文件与详细构建日志。遇到 `Patch ... was not used in the crate graph`，用 `cargo metadata --locked --format-version 1` 和 `cargo tree --locked -d` 核对实际版本、来源、特性与 `[[patch.unused]]`。检查生成器为何写入补丁，在输入端纠正来源或补丁范围。若采用同一发行的 registry 包，可通过包内 `.cargo_vcs_info.json` 对照源码提交。保留真实依赖和完整诊断，避免用占位依赖、日志过滤或手改生成文件消除警告。

在上游能力包回归中，复用 [Cargo 诊断与锁文件检查](https://github.com/BFTools3666/bifang-skills-for-rust/blob/edec69fad3a4f062e558e829343e831918328c91/test/cargo-regression.mjs) 对照标准输出、标准错误和锁文件。即使命令退出成功，未选用的补丁和未使用的依赖也要让对应测试失败。用包含已知诊断的对照样例检查日志是否仍可见。

先读 [Rust 工作区标准](../bifang-rust-core/SKILL.md)、目标清单和锁策略。需要选用异步运行时、日期时间、序列化、日志、错误处理、配置、出站 HTTP、标识符或测试组件时，读 [共用 Rust 技术标准](./references/technology-standards.md)。[共用候选记录](./references/registry-candidates.json) 保存按 Rust 1.100.0 筛选的稳定版本。已知兼容问题及适用范围见 [兼容反馈](./references/compatibility-feedback.md)。宿主专用候选、运行时约束和接线要求取自所选端的依赖审查。

1. 确认实际依赖变更、能力与目标平台。优先标准库和项目已声明依赖；确需新增第三方运行时依赖时沿用当前授权规则。已确认接口的固定依赖沿用同一实施上下文。
2. 查官方 registry 中的稳定候选与实际 API，核对最小 features、项目 `rust-version`、兼容约束、目标平台与产物影响。候选范围的全部可解析版本须落在已知支持区间内；有官方上界时保留完整上下界。候选快照记录当次证据，实际更新重新确认 registry 与项目使用。
3. 根 workspace 集中声明第三方与内部路径依赖，成员用 `workspace = true` 复用。缺失、初始化和运行失败映射为稳定错误，由宿主调用边界转换。
4. 复用 [锁策略模块](./scripts/project_lock_policy.mjs) 的 `readDependencyLockPolicy` 和 `assertDependencyLocks`。采用项目已声明的 `ignored` 或 `tracked`；未知策略失败。只有跟踪锁策略冻结解析，普通构建使用只读检查。
5. 用已安装且满足项目下限的 stable 正常解析依赖并执行受影响的非空测试。保留实际项目工具链，避免为验证下界下载历史工具链或切换 nightly。记录验证过的工具链、候选、特性、清单和锁，把未实测的 MSRV 或平台列为未验证。
