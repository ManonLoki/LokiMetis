# NSH 桌面工程

开发时在 Workspace 根目录运行 `pnpm run dev loki_metris_desktop`，测试使用 `pnpm run test loki_metris_desktop`。成员目录可运行 `nsh check` 验证组件描述，运行 `pnpm run validate` 检查文件规模、Rust 中文注释与 core 边界。

[Cargo 工作区](../Cargo.toml) 用 `bifang-harness` 元数据声明 `nsh` 桌面接口。界面包为 `loki_metris_nsh`，已安装的 Hooks 和登录项继续使用可执行文件 `loki_metris_gui`。工作区检查、开发预览和打包读取[相同的成员约束](../../tools/desktop/nsh_workspace.mjs)。

| 入口 | 负责内容 |
| --- | --- |
| [nsh.json](../nsh.json) · [清单接入](../loki_metris_nsh/src/manifest.rs) · [开发入口](../scripts/dev.mjs) | 产品身份、Rust 根组件、启动与退出 |
| [launcher](../loki_metris_nsh/src/launcher.rs) · [runtime](../loki_metris_nsh/src/runtime/mod.rs) | 分流命令、装配平台、在主实例启动服务 |
| [desktop](../loki_metris_nsh/src/desktop/mod.rs) | 主窗口、托盘、桌宠、配置窗与各业务页面 |
| [面板与文字](../loki_metris_nsh/src/ui.rs) · [交互控件](../loki_metris_nsh/src/controls.rs) · [图片](../loki_metris_nsh/src/media/mod.rs) | 复用 NSH 的键盘操作、辅助名称、动效和[主题令牌](../loki_metris_nsh/theme.json) |
| [locales](../locales/) · [build.rs](../loki_metris_nsh/build.rs) · [语言选择](../loki_metris_nsh/src/locale.rs) | NSH 构建期字典和运行时语言切换 |
| [应用资料](GUI_APP_PROFILE.md) · [设计](../DESIGN.md) · [系统能力](GUI_SUPPORT_SURFACES.md) | 品牌、许可、交互与平台边界 |
| [发布](RELEASE.md) · [配置](../packaging/nsh.json) · [工具](../../tools/desktop/packaging/) | 身份、资源、更新说明与候选制品校验 |

Linux 使用 GTK 4.14 或更新版本。依赖检测见 [Linux 脚本](../../tools/desktop/linux-nsh-dependencies.sh)。平台行为需要分别验收，无头测试只覆盖可模拟的状态和交互。

## 启动与隔离

Workspace 调用 [dev.mjs](../scripts/dev.mjs) 启动真实应用。进程入口先处理无窗口的 `--loki-metris-hook-relay`，再装配单实例、偏好、UsageService、系统通知、主窗和桌宠。NSH 组件描述与无头测试从 `App` 挂载，不启动用户服务。

将 `LOKI_METRIS_DATA_DIR` 指向单独的绝对目录可以隔离测试偏好、日志、实例锁、Hooks 中继和数据账本。隔离实例使用独立的 NSH 应用 ID。系统自启和正式 Hooks 配置由正常实例管理。macOS 的 `pnpm run nsh:preview` 可以准备本地预览应用。

桌面端保留四个应用 crate，通过相对路径和展示端共用[配对库](../../framework/loki_metris_pairing/README.md)。构建继承全局 Cargo 配置。
