---
name: bifang-nsh-dependency-review
description: 核对 NSH 项目新增或调整依赖时的宿主候选与兼容范围。
---

# NSH 依赖准入

涉及框架补丁时按[补丁试应用](../bifang-package-nsh/references/framework-patches.md)检查源码提交与应用顺序，升级后用无补丁构建复现原问题再决定退役。

按 [Cargo 依赖与锁策略](../bifang-rust-dependency-review/SKILL.md) 核对新增、替换或提高下界的直接依赖。

通用 Cargo 候选采用 `rust.dependency-review` 的共用记录。NSH 0.11 的官方 crate 相互精确锁定版本，升级时一并更新。在成员及实际生成的 runner 中分别检查 `cargo tree --locked -d` 和 `cargo metadata --locked --format-version 1`，确认每个最终程序只解析到一个来源。核对包含 Rust nshm 的依赖路径和已启用的 feature。实际变更结合当前清单、宿主和目标复核，同时按 [NSH 运行策略](../desktop-add-nsh-adapter/references/runtime-and-capabilities.md) 核对 CLI 修订号、crates.io 精确版本和已选择的目标。遇到补丁包未选用警告时检查生成器采用的依赖来源和 `[[patch.unused]]`，保留官方 CLI 详细日志。

NSH 0.11.1 的原生 WebSocket 在进程未设置加密提供程序时回退到 `rustls::crypto::ring::default_provider()`。Rustls 从 0.23.48 起将该函数标记为弃用。若构建日志出现相关警告，核对实际解析的版本以及 [nsh-core](https://github.com/longbridge/nsh/blob/v0.11.1/crates/nsh-core/src/runtime/websocket/native.rs#L348) 和 [nsh-js](https://github.com/longbridge/nsh/blob/v0.11.1/crates/nsh-js/src/standard/websocket_native.rs#L63) 的调用位置。确认来自上游时保留诊断，升级后复核。
