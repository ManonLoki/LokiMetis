---
name: bifang-nsh-rust-core
description: 将共用 Rust 工作区标准用于 NSH 的核心 crate、版本与项目接线。
---

# NSH Rust 接线

使用 [共用 Rust 工作区标准](../bifang-rust-core/SKILL.md) 建立或维护项目核心。创建时由本端的初始化入口调用共用模板和脚本。

NSH Mixed 成员登记目标与实际运行时版本。核对根 Cargo 元数据、`nsh.json` 及 Rust native module 的调用映射。
