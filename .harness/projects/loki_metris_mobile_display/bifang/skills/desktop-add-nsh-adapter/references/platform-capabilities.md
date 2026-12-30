# NSH 官方扩展与平台能力

`nsh-extra` 随 NSH 同版发布。macOS 开发宿主和应用 runner 已移除预置的 `nsh-extra` 与 `nsh-icon`。使用这些模块的应用首次运行需要 Rust 源码构建，离线环境先备齐依赖。按已确认的功能启用对应 feature，用 `nsh.lock` 或 Cargo 锁文件复核版本。应用先探测可用性，再按需请求系统权限。真实目标上核对授权、拒绝、取消与不可用的回退，必要时检查制品清单和系统设置。 [官方扩展与功能开关](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/nshm.md#nsh-extra) · [应用权限](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/sandbox-and-capabilities.md)

| 功能 | 目标与验收 |
| --- | --- |
| `camera` | iOS 与 Android 相机。核对 iOS 用途文案和 Android 相机应用发现，在设备上检查拍摄、取消和拒绝。 |
| `location` | macOS、iOS、Android、Windows 与支持 Geolocation 的浏览器。检查 Apple 位置用途和受沙箱约束的 macOS entitlement，复核浏览器权限和获取失败的回退。 |
| `photos` | iOS 相册读取。复核相册用途文案、受限授权和无权限行为。只需选取图片时，使用系统 Picker。 |
| `push` | iOS 或接入推送服务绑定的 Android。启用 `capabilities.notifications`，核对 iOS 签名带来的 APNs entitlement 和 Android 服务配置，以真机复核注册、前后台送达、展示和点击。 |
| `share` | iOS、Android、AppKit macOS、Windows 与具备 Web Share 的浏览器。显式能力策略须允许 `share`。复核取消、受支持的项目类型及不可用时的提示。 |
| `speech` | macOS、iOS、Android、Windows 与支持 Web Speech 的浏览器。显式策略须允许 `speech`，按目标核对麦克风和语言设置，验证授权、失败及停止。 |
| 系统链接与打开文件 | macOS 打包应用可能在首个链接到达前启动，首次 `UrlScheme.url()` 可能为 `null`。用 `UrlScheme.on("open", …)` 和 `Application.on("openFiles", …)` 接收系统事件，按外部输入校验。验证冷启动、运行中交付和无效值。 [URL Scheme](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh.md#urlscheme) |
| 系统媒体控制 | 用 `nsh` 的 `MediaSession` 发布曲目信息和播放状态，通过 `setActionHandler` 处理系统播放、暂停等动作，随播放器释放处理器。验证系统媒体键、被打断和恢复后的状态。 [媒体会话](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh.md#mediasession) |
| 登录时启动 | macOS、Windows、Linux 安装后的应用通过 `Application.launchAtLogin()` 读取系统状态，用户切换时调用 `setLaunchAtLogin`，按需启用 `capabilities.application`。用实际安装包验证系统登录项、登录启动和关闭设置后的结果。 |
| 系统通知 | 使用 `nsh` 的 `Notifications` 并启用 `capabilities.notifications`。macOS 用签名包，Android 13 起核对 `POST_NOTIFICATIONS`，iOS 核对系统授权，Windows 和 Linux 核对系统通知设置或服务，Web 检查浏览器支持。验证收到、点击恢复与拒绝权限后的表现。 |
| 全局快捷键 | 在 macOS、Windows 和 Linux 使用 `nsh/desktop` 的 `GlobalShortcut`，声明 `capabilities.application`。Windows 验证系统保留键和已占用键，Linux 核对桌面 portal、应用 ID 和 `.desktop` 文件。验证失焦时触发、冲突反馈及撤销注册。 |

[登录时启动](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-desktop.md#opening-at-login) · [系统通知](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh.md#notifications) · [全局快捷键](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-desktop.md#globalshortcut)
