# 桌面端版本与发布

桌面端的 Git 操作和发布入口在 [Workspace 根目录](../../AGENTS.md)。从成员 [Cargo 清单](../Cargo.toml) 读取版本，和 [nsh.json](../nsh.json) 核对。更新说明保留在 [release-notes.json](../release-notes.json)。

Harness 通过 [nsh.rust-core](../../.harness/projects/loki_metris_desktop/bifang/skills/bifang-nsh-rust-core/SKILL.md) 核对共享核心、`loki_metris_nsh` 和 `nsh.json` 的版本。在 Workspace 根使用 `version --root . --project loki_metris_desktop` 查询。桌面端为原生 Rust 应用，尚未登记 Harness 正式打包目标。成员的 `pnpm run nsh:package` 用于本地试包，正式交付前仍需接入打包与候选校验。

## 身份、资源与候选

[候选配置](../packaging/nsh.json)必须与产品的应用标识、版本、NSH Rust 包和组件入口一致。构建仅消费已有的双语更新说明。资源清单包括第三方许可、应用图标与必要平台资源。

只在本次明确要求时打包。按 Workspace 的表单、目标与阶段执行，检查应用身份、资源摘要、签名状态、平台权限和实际安装结果。测试、预览和专项构建不能代替正式候选验收。验收证据写入忽略的 `release/`，私钥与访问令牌留在仓库外。
