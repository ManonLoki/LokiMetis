# 技术选型与依赖边界

版本和特性以[工作区清单](../Cargo.toml)和各 crate 使用的 `workspace = true` 声明为准。产品版本同步到 [NSH 应用配置](../nsh.json)。

| 层 | 职责 |
| --- | --- |
| [GUI](../loki_metris_nsh/) | NSH Rust 组件、平台宿主、主题、图表、输入、翻译、通知、菜单、登录项及窗口管理 |
| [Service](../loki_metris_service/) | Tokio 后台任务、用量扫描、凭据读取、Hooks、设备连接和换肤 |
| [Host](../loki_metris_host/) | 本地记录格式、文件发现、系统权限和宿主适配 |
| [Core](../loki_metris_core/) | 业务规则、权限、状态机、投影及本地数据库 |
| [共享配对库](../../framework/loki_metris_pairing/) | 两端通用的消息类型、握手、会话、分块与资源校验 |

## 依赖选择

先检查标准库和 NSH 已启用的能力。新增第三方依赖时核对真实调用方、传递特性、许可、支持平台和失败行为。凭据、平台身份与本地数据目录不能因替换实现而改变归属。

关系数据库按 [Workspace 规则](../../AGENTS.md) 使用 SeaORM Entity 和 SeaQuery。TLS 使用 Rustls，保持证书链及主机名校验。使用系统工具时核对实际传输与敏感参数边界。

NSH 直接处理静态图、GIF、WebP 和 SVG。需要 16 位 APNG 帧合成时保留 [PNG 适配](../loki_metris_nsh/src/media/png_animation.rs)。平台差异见[系统能力说明](GUI_SUPPORT_SURFACES.md)。
