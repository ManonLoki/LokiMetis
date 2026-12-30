---
name: bifang-nsh-desktop
description: 接入或维护 NSH Mixed 桌面宿主、多窗口、菜单和退出行为，适用于 Windows、macOS 与 Linux 桌面。
---

# NSH 桌面与多窗口

以窗口为单位持有订阅。托盘隐藏、最小化、失焦与销毁分别处理，恢复时保留选择和阅读位置，跨窗口只广播失效范围。复测键盘、触控板与跨屏缩放。按[读取调度](../desktop-add-nsh-adapter/references/async-consistency.md)和[预取范围](../desktop-add-nsh-adapter/references/host-performance.md)检查。

读 [NSH 图形标准](../desktop-add-nsh-adapter/references/nsh-gui.md) 的桌面章节。已有项目从 Cargo `nsh-targets` 和 `nsh.json` 确认目标，选用生成器时把 `nsh.desktop` 和已确认的附加能力放进完整计划。

需要限制系统录屏时，在创建窗口时设置 `<Window capture={false}>`，分别核对 macOS 和 Windows 10 2004 及以上版本。同时检查窗口内 `nsh/base` 的弹出层、菜单和提示。系统菜单及系统对话框仍可能被捕获。macOS 27.2 反复切换该属性时可能失效，敏感窗口应从创建起保持关闭捕获。其余平台可能照常捕获，敏感内容仍需应用控制展示。[窗口属性](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-desktop.md)

使用官方 `Window`、`WindowRef`、`Menu` 与 `Application`，给具体窗口声明所需权限。窗口独立关闭，托盘禁用时采用 `lastWindowClosed`。验证再打开、恢复焦点、各窗独立关闭、最后一窗退出、侧栏和语言主题同步。托盘、单实例和 URL Scheme 各由其专项入口接线。

首次命令行启动通过 `Application.launch()` 读取 `args` 与 `cwd`，相对路径按启动目录解析。开发时用 `npm run dev:desktop -- -- <参数>` 把参数传给应用。Windows 和 Linux 启用单实例后通过 `secondInstance` 接收后续启动参数，按外部输入校验路径和选项。macOS 重新打开应用时不发送 `secondInstance`，Finder 打开的文件从 `openFiles` 获取。链接的接收时机见 [平台能力](../desktop-add-nsh-adapter/references/platform-capabilities.md)。窗口恢复与聚焦走 `reopen`。macOS 分别测试隐藏、最小化后点击 Dock。Linux Wayland 在弹层打开时隐藏窗口，再从托盘恢复，确认首次激活、键盘和指针交互正常。应用自绘窗控用 `titleBar.controls: "app"`，在目标系统验收拖动区域、缩放与关闭。[启动参数](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-desktop.md#single-instance)
