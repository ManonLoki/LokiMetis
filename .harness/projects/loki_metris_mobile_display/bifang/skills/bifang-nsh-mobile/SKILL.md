---
name: bifang-nsh-mobile
description: 接入或维护 NSH Mixed Android 和 iOS 目标，关注触控导航、状态栏、安全区和真实设备运行。
---

# NSH 移动目标

前后台切换合并重读，软键盘、安全区和系统字号变化后重算可用区域。触摸与方向键分开走查。电视按焦点区域定义边界与回退路径，重试消失后返回邻近控件。按[读取调度](../desktop-add-nsh-adapter/references/async-consistency.md)和[预取范围](../desktop-add-nsh-adapter/references/host-performance.md)检查。

读 [NSH 图形标准](../desktop-add-nsh-adapter/references/nsh-gui.md) 的移动合同。在已确认的平台上使用 `npm run dev:android` 或 `npm run dev:ios`。以官方 `safeArea()` 处理安全区，让底部导航消费底部和左右 inset，标题消费顶部 inset。由应用主题控制原生状态栏对比。

iOS 默认运行模拟器。用 `npm run dev:ios -- --device <名称或UDID>` 指定目标。真机须先与 Mac 配对，再由项目提供 `--sign <开发身份> --profile <开发描述文件>`，确认设备与应用 ID 受该描述文件覆盖、设备能访问开发服务。模拟器同名时优先匹配模拟器，真机优先用 UDID。开发宿主按应用身份安装，核对现有安装和数据归属，避免误覆盖。官方 CLI 的 `nsh test --target ios` 也支持配对设备，受管测试脚本只使用实际声明的目标。[iOS 开发宿主](https://github.com/longbridge/nsh/blob/v0.11.1/crates/nsh-cli/src/ios_device.rs)

Android 在 `nsh.json` 的 `android` 下配置 `minSdk`（26 到 `targetSdk`）、`screenOrientation` 和 `extractNativeLibs`。默认 `targetSdk` 为 36。Android 16 在宽度至少 600 dp 的屏幕上可能忽略方向和缩放限制，需实测大屏布局。仅在产品或原生依赖需要时覆盖默认值。核对最终 Manifest、最低版本设备启动、横竖屏切换和原生库加载。接收分享文本时在 `fileTypes` 的 `mimeTypes` 中声明 `text/plain`，用 `nsh/desktop` 的 `Application.on("openText", …)` 接收 `text` 与 `subject`，按外部输入处理。随附文件由 `openFiles` 单独报告。[接收分享文本](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-desktop.md#shared-text) · [Android 打包](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/packaging.md#minimum-api-level)

Android 验证通知点击和深链接在冷启动、后台恢复与 Activity 重建后只处理一次。自定义嵌入宿主在 `onNewIntent` 转交新意图，`onCreate` 仅在 `savedInstanceState == null` 时转交初始意图。[Android 嵌入](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/android.md)

检查窄屏、键盘或旋转后的独立滚动、触控语义、设置双语和主题。保留实际设备或模拟器信息。组合项目对移动产物核对桌面专属权限与恢复协议的隔离。
