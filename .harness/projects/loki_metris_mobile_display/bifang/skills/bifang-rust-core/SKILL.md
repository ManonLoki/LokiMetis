---
name: bifang-rust-core
description: 建立或维护毕方项目的 Cargo workspace 与共享 Rust Core。处理 crate 划分、业务用例、宿主边界、Rust 工具链和定向测试。
---

# Cargo 工作区与共享核心

跨任务读取在 Core 传递可取消的作业和范围标识，调用端管订阅，提交前复核当前代次。批量处理和固定画布分别选读 [有界计算](../bifang-rust-best-practices/references/bounded-processing.md) 和[字形处理](../bifang-rust-best-practices/references/text-rendering.md)。

Harness 入口 `load --select rust.core`。

- 各能力文档中的“根 `Cargo.toml`”指项目所属 Cargo 工作区的根清单：独立项目为项目根，Monorepo Workspace 成员为 Workspace 根。已有项目先从该清单和真实调用路径确认 Core 成员、版本、工具链和用例，复用现有 API、依赖与锁策略。
- 新建项目由所选宿主调用共用初始化工具生成 [中性工作区](https://github.com/BFTools3666/bifang-skills-for-rust/tree/edec69fad3a4f062e558e829343e831918328c91/.agents/skills/bifang-rust-core/assets/core-workspace)，写入已确认的项目 ID 和实际目标。根清单声明 Rust 1.100.0，成员继承 `rust-version`。`interfaces` 由宿主接线登记，中性核心只提供异步 `scaffold_status()`。Workspace 成员创建或接入时，Harness 调用本能力的 [Core 迁移工具](https://github.com/BFTools3666/bifang-skills-for-rust/blob/edec69fad3a4f062e558e829343e831918328c91/.agents/skills/bifang-rust-core/scripts/framework-core.mjs)，把未改动的中性 Core 移入根 `framework/<项目 ID>_domain`，原路径保留转发 API 的门面 crate，共享库登记在工作区依赖表，门面以 `.workspace = true` 引用。
- Monorepo Workspace 只有一个 Cargo 工作区，位于 Workspace 根 `Cargo.toml`。Workspace 初始化时由 Harness 生成；追加 Rust 子项目时，宿主生成的项目工作区并入根清单：成员 crate 登记到根 `members`，第三方 crate 和 `framework/` 库在根 `[workspace.dependencies]` 各登记一次，`edition`、`rust-version` 来自根 `[workspace.package]`，项目事实放在 `[workspace.metadata.bifang-harness.projects.<目录>]`。产品 crate 在自己的 `[package]` 写版本，由版本工具一同改写。同名 crate 的登记不一致时，先统一根清单，再追加。
- 自动移除成员和依赖时，先核对登记的来源和原文，只回收工具创建的条目。用 Cargo 解析整个工作区，保留任何成员仍引用的路径和依赖键，包含别名、可选依赖、平台条件、构建和开发依赖。同步已有的根锁文件，解析失败时还原本次修改。
- 成员清单只写 `<crate>.workspace = true`，可附加 `features` 或 `optional`，不得在成员内声明 `version`、`path`、`git`、`registry` 等来源。需要新 crate 时，先登记到所属工作区的 `[workspace.dependencies]`；Workspace 成员登记在根清单，独立项目登记在自己的根清单。[工作区工具](https://github.com/BFTools3666/bifang-skills-for-rust/blob/edec69fad3a4f062e558e829343e831918328c91/.agents/skills/bifang-rust-core/scripts/workspace.mjs) 的 `workspace()` 在适配器检查时拒绝违规成员。
- 独立编译或由运行器单独链接的 crate 可只登记为工作区成员。仅在有 Rust 消费者时增加根依赖及成员继承声明。区分 Cargo 的未使用依赖和未使用工作区依赖警告，核对实际调用及链接关系，禁止用占位导入、降低 lint 级别或丢弃诊断绕过检查。
- 新增本地路径依赖时，优先用宿主提供的受管接入命令。自动登记和验收共用同一套成员检查。核对根 `members`、`[workspace.dependencies]` 和成员继承声明，再用 `cargo metadata --offline --no-deps --format-version 1` 确认实际包名及路径。同名异源的依赖不得覆盖。
- 业务校验、默认值、状态转换、幂等性和领域错误由 Core 用例负责。宿主解析协议与交互，调用用例并映射结果。具体文件、进程和网络驱动拥有实际资源与生命周期。一般 Rust 写法沿用计划中的 `rust.best-practices`。
- 新增、替换或提高直接依赖下界时，查阅 `rust.dependency-review`。
- 先验证 Core 成功及最高风险失败路径，再验证受影响适配器到用例的映射。可执行 `cargo test -p <crate> --lib <用例> -- --exact`，从输出确认命中了用例。沿用项目格式与 lint 入口。

## Rust 构建门禁

所有 Rust 编译、测试与原生打包前必须通过 [共用 Cargo 工具](./scripts/cargo_device_config.mjs) 执行门禁：

- **严格读取宿主配置**：只读取宿主全局 Cargo、Rustup 与编译器包装器配置（包括 `$CARGO_HOME/config.toml` / `config` 以及宿主环境变量中的 `CARGO_HOME`、`RUSTUP_HOME`、`RUSTC_WRAPPER`、`SCCACHE_*`、`RUSTFLAGS`、`[profile.*]`、`target-dir`、`build-dir` 等），不硬编码或猜测输出目录。
- **按脚本指定位置构建**：严格在构建入口或阶段脚本指定的清单（`--manifest`）与实际执行目录（`--cwd` / `--command-cwd`）下校验并运行构建，完整沿用宿主配置选项。
- **禁止私自修改构建目录**：严禁任何辅助脚本、项目或 Workspace 内的 `.cargo/config(.toml)`、环境变量覆盖（`CARGO_TARGET_DIR`、`CARGO_BUILD_TARGET_DIR`、`CARGO_BUILD_BUILD_DIR`）或命令行参数（`--target-dir`、`--config build.target-dir=...`、`--config build.build-dir=...`）篡改 Rust 构建输出目录。缺少宿主全局共享输出配置或解析结果冲突时立即阻断，先修正冲突再构建。
- **隔离环境继承**：需要隔离源码或制品暂存目录时，隔离目录仅承载被隔离文件；启动任何编译子进程前必须先完整继承宿主的 Cargo、Rustup 与 `sccache` 配置。

Harness 的受管入口自动执行门禁。手动构建时，可从原命令目录运行以下入口，`--cwd` 显式指出 Cargo 实际启动的目录，`--command-cwd` 指出封装命令目录：

```text
node <Cargo 工具路径> --project-root <项目根> --manifest <Cargo.toml> --cwd <Cargo 执行目录> [--command-cwd <命令执行目录>] -- cargo build
```

省略 `-- cargo build` 可只核对配置，并读取 JSON 中的 `targetDirectory`。清单和执行目录可使用相对于项目根的路径。

交回实际用例、稳定输入输出与错误、接入的适配器和测试证据。
