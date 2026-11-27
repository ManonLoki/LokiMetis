# 原生桌面工程索引

当前应用使用根 Cargo 中固定的 NSH 0.7.2，以 Rust 组件启动 Win32、AppKit 或 GTK。业务仍由 `loki_metris_service` 及其共享 crate 提供。界面约定见 [DESIGN.md](../DESIGN.md)，窗口、退出与数据隔离见 [Rust / NSH 工程基线](RUST_CLI_TEMPLATE.md)。

| 目的 | 入口 |
| --- | --- |
| 运行完整开发版 | `pnpm dev` |
| 检查 NSH 组件入口 | `nsh check`，使用 0.7.2 CLI |
| 工作区回归 | `pnpm test` 及 `pnpm validate` |
| Windows x64 NSIS | `pnpm run nsh:package build --root . --mode local --target x86_64-pc-windows-msvc --format nsis` |
| macOS App / DMG | `pnpm run nsh:package build --root . --mode local --format dmg`，原生 macOS 14+ 宿主 |
| Linux deb / tar.gz | `pnpm run nsh:package build --root . --mode local --target x86_64-unknown-linux-gnu --format deb`，ARM64 使用 `aarch64-unknown-linux-gnu` |

Linux 使用 GTK 4.14 或更新版本。已有 Debian 或 Ubuntu 工具链可用 `bash .agents/skills/desktop-check-development-environment/scripts/linux-gpui-dependencies.sh --framework nsh --check-only --target <triple>` 核对。NSH 的 GTK 后端由桌面环境决定浮窗位置、层级和任务栏展示。局域网配对、托盘和通知仍需在目标系统的图形会话中验证。

## GPUI 迁移前工程记录

本文按任务组织 GUI 依赖版本、实现方案、性能和打包知识。根 Cargo 决定实际框架/接口/目标/版本；中性 renderer、已有产品接线与目标运行证据分别判断。普通实现只读命中主题，不自动初始化、升级依赖、跑基准或构建。

| 任务 | 入口与事实 | 完成边界 |
| --- | --- | --- |
| 依赖清单、版本或 features | [$desktop-manage-gpui-dependencies](../.agents/skills/desktop-manage-gpui-dependencies/SKILL.md)；其中依赖矩阵记录中性声明下界和已有采用参考 | 分清声明/resolved/vendor，实际升级才改清单与回归 |
| 后端兼容、字体/AX/窗口/托盘问题 | [兼容补丁合同](../.agents/skills/desktop-manage-gpui-dependencies/references/compatibility.md) | 原样来源 + 严格生成 + 按后端证据，不默认复制补丁 |
| 已有 core 增加 GUI、原生接线 | [$desktop-add-gpui-adapter](../.agents/skills/desktop-add-gpui-adapter/SKILL.md) | 按 profile 装配，禁用能力无残留；不复制业务权威状态 |
| 异步/队列/重绘/缓存/图片性能 | [$desktop-optimize-gpui-performance](../.agents/skills/desktop-optimize-gpui-performance/SKILL.md) | 定场景、测成本、最小修改、行为回归、同条件复测 |
| 本地试包与发布候选 | [$desktop-build-gpui-release](../.agents/skills/desktop-build-gpui-release/SKILL.md) | 公共生命周期 + 按平台引用，产物与运行验收分开 |
| 最终候选验收 | 保留的 desktop-verify-delivery / desktop-test-final-artifact-e2e | 真实最终字节和目标宿主，构建通过不代替验收 |
| Linux宿主问题与已有验证 | [Linux工程知识库](LINUX_GPUI_TOOLCHAIN.md)、[已验证能力索引](LINUX_GPUI_TOOLCHAIN.md#已验证能力与证据索引)；adapter的[Linux原生方案](../.agents/skills/desktop-add-gpui-adapter/references/linux-native.md) | 按版本、架构及图形会话判断，历史通过不覆盖新包状态 |

## 各平台打包与桌面集成

| 平台 | 适用 GPUI 工程入口 | 验证边界 |
| --- | --- | --- |
| macOS | [app.zip/DMG](../.agents/skills/desktop-build-gpui-release/references/macos-packaging.md) | 签名、公证、最终包与真实安装交互分别取证 |
| Windows | [原生 x64 NSIS](../.agents/skills/desktop-build-gpui-release/references/windows-packaging.md) | 解包与资源校验不代表 UAC、登录项或安装交互通过 |
| Linux | [GNU 双架构打包](../.agents/skills/desktop-build-gpui-release/references/linux-packaging.md)、[应用目录及桌面集成](../.agents/skills/desktop-build-gpui-release/references/linux-desktop-integration.md) | 包内身份、AppStream 解析、包管理事务和软件中心呈现分别取证；本项目 DEP-11 实现按产品合同核对 |

## 方案选择

原生 GPUI/Kit 负责视图与图标，rust-i18n/sys-locale 负责语言，端侧日志使用有界后台 sink。宿主依赖按 target/profile 裁剪。业务确需才加 Tokio、图片解码、数据库或网络；Tokio 服务拥有 runtime，GPUI loop 仍在同步主线程。renderer 未接线的 Linux 能力保持限制，产品可以通过独立实现扩展，不能反向宣称模板已支持。

性能优化优先减少无消费者的工作、合并最新意图、限制并发/驻留和完善失效。CPU像素、GPU纹理、Scene及任务分别拥有寿命；API/微基准、整应用短窗、长期及跨平台结论分层，不以固定产品阈值替代测量。

macOS 使用 app.zip/DMG，Windows x64 使用 NSIS；两者核对全局 cargo-packager 0.11.8。Linux GNU x64/ARM64 使用系统 tar/dpkg-deb/readelf，可同系统交叉架构。独立 CLI 全局安装，产品 Rust/Node 依赖仍按项目清单；本索引不授权安装。local 不发布，candidate 只消费已发布源码与当次选择；签名、解包、运行各自取证。

## Skills 维护与传播

adapter 只负责装配，依赖 Skill 管版本/补丁，性能 Skill 管定位/测量，build Skill 管产物。平台是 build 的按需 reference，不另建重复生命周期的 Skill。新增两个 GPUI Skill 仅向 Cargo 已选 gpui 的下游传播；Tauri 与非 GUI 不接收。共享规则通过索引引用，产品参数和历史性能证据留在产品文档。回流 Harness 定点合并中性工程，不覆盖产品源码/身份/策略或其他新工具，也不伪造完整升级来源锁。

## 本项目事实与边界

当前依赖全表见 [TECHNOLOGY](TECHNOLOGY.md)，Linux 产品接线/工具链见 [LINUX_GPUI_TOOLCHAIN](LINUX_GPUI_TOOLCHAIN.md)。性能现状、历史测量与被否定的尝试见 [PERFORMANCE_OPTIMIZATION](PERFORMANCE_OPTIMIZATION.md) 和 [性能知识库](performance/README.md)；历史 macOS 合成短窗 A/B 不代表当前版本或 Windows/Linux 复测。具体候选阻断取 [RELEASE](RELEASE.md)。工程升级按根 Cargo 与受保护产品事实渲染知识，不自动修改产品 Rust 依赖声明或切换能力。

Linux已解决机制按职责沉淀：托盘恢复/窗口/Dock/通知交adapter的Linux引用，声明与features交依赖矩阵，静态首帧及共享设置发布交性能引用，双架构/图标/权限交build的Linux引用。原始候选证据继续留在忽略的`release/`；知识库只维护验证范围与链接。

本地Linux知识扩展与上游来源分开维护，上游身份仅取`.harness/upstream-lock.json`。没有新的独立源审计，不刷新来源锁；现有文件的本地知识扩展保留为下游差异，未来升级按三方比较处理，不把它们登记为上游原文。
