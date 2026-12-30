# NSH 运行时来源与应用适配

项目使用 crates.io 发布的官方 NSH 0.11.1，版本和来源由 `Cargo.toml`、`Cargo.lock` 固定。NSH CLI 与 Cargo 运行时使用同一版本，CLI 生成的 `.nsh/` 不进入版本控制。Apache-2.0 许可证保留在 [nsh-LICENSE-APACHE](nsh-LICENSE-APACHE)。

`App.tsx` 通过 `loki-metris-mobile-display/native` 导入 Rust 扩展。宿主 `loki_metris_mobile_display_nsh` 与小组件核心 `loki_metris_mobile_display_core` 继承同一产品版本。应用标识和版本以 `nsh.json`、Cargo 清单及 `signing/apple/identity.json` 为准。

## 官方运行时与应用源码

NSH 提供 TSX 组件、布局、渐变、动效、原生模块注册与生成 runner。应用负责平台接线、连接、设置规则和图片播放条件。

| 位置 | 应用职责 |
| --- | --- |
| `src/lib.rs`、`src/native/link.rs` | 注册本项目模块，连接 TSX 与 Rust |
| `src/native/lifecycle/` | iOS 启动通知（Watch 会话启动） |
| `src/native/companion/` | Watch 公开缓存与 WatchConnectivity 投递 |
| `src/native/bootstrap/android/context.rs` | 接收应用自己的 JavaVM/application context |
| `src/native/android/java/` | 自有 Application/Activity、电视确认键与官方 NshView 接线 |
| `src/native/image/` | 校验本地来源和上限，使用 NSH 的图片组件和动画解码器 |
| `src/shared/ui/image.tsx` | 把当前页、前后台和减少动效条件交给 `LocalImage` |

UI 通过 NSH 的 `lifecycle()` 和 `platform.idiom` 获取前后台与设备形态，移动端把前后台经 `active` 命令交给连接 owner，只有进入后台才暂停，短暂失焦仍视为可见。Android 的连接也使用 `platform.idiom`，按现有协议只上报手机和平板。iOS 同样用 `platform.idiom`（即 UIKit 的设备类型），遇到手机和平板之外的类型时省略该消息。Hooks 面板由 `nsh/base` 的 Carousel 管理吸附和翻页。Android 在 NSH 视图首次布局后加载 TSX bundle，让设备形态在模块加载前可用。

iOS 在 Rust registry 入口注册观察者，收到应用启动通知后再访问 UIApplication 并启动 Watch 会话；回到前台时由 `active` 命令唤醒 Watch 缓存重试。Android 从 Application.onCreate 初始化应用上下文，不保存 Activity；界面可见期间持有多播锁，随 `active` 命令获取与释放。

## Android SDK 输入

打包流程将生成的 `R.java` 传给桥接构建器。构建器从应用 `Cargo.lock` 读取 NSH 版本，依据生成 runner 的锁文件校验缓存中的官方 `.crate`，核对 Java 文件清单和内容后编译。通过 `--aar` 提供相同版本的官方嵌入 SDK 时，构建器在合并 Java 类时检查同名冲突。

Android 打包器负责替换启动 Activity、接入进程级 Application 并生成小组件资源。iOS 的 WidgetKit 与 Watch 继续由 Xcode 组合并检查共享授权。构建参数及平台要求见 [构建说明](../development/build.md)。

## 图片与播放

`LocalImage` 用 NSH 资源任务读取本地文件或内联图片。静态图由原生图片视图显示。GIF 先核对画布尺寸、帧数和总像素预算，再用 `nsh_core::image::animation` 解码和合成。帧直接交给 `ImageSrc::rgba`，清除背景时恢复为透明色。较大的动画由 NSH 按需流式读取。

| 项目 | 边界 |
| --- | --- |
| GIF 来源 | 32 MiB |
| 画布 | 最长边 4096 像素 |
| 动画 | 512 帧，累计 128 Mi 像素 |
| 同时排队 | 33 个请求，来源字符串合计 48 MiB |
| 活跃动图 | 按驻留帧及保留的输入估算，合计 192 MiB |

仅共享正在显示的不可变帧。每个位置独立计时，隐藏、退到后台或启用减少动态效果时暂停，恢复后继续，有限循环停在末帧。源文件约束见[输入检查](../../src/native/image/source.rs)，测试边界见[测试说明](../development/test.md)。

连接使用 mDNS 或 Bonjour 发现局域网设备。普通偏好由 NSH Storage 保存，配对材料使用系统凭据存储。详见[连接协议](../architecture/protocol.md)。
