# 构建与打包

主应用使用 NSH 0.11.1、共享 TSX 与 Rust，支持 macOS、Windows、Linux、Android 和 iOS/iPadOS。iOS 默认包含独立 WidgetKit 扩展，Apple Watch 通过选项配套打包。小组件的纯 Rust 核心只复用项目已锁定的依赖，无需 KMP。

准备 NSH CLI 0.11.1（`9b9260c`）、Rust/Cargo 1.98.1 或更高版本、Python 3.11+、Node.js 和 pnpm。最低 Rust 版本由[共享配对库](../../../framework/loki_metris_pairing/Cargo.toml)决定。应用的 Rust 依赖由成员的 `Cargo.toml` 和 `Cargo.lock` 管理。沿用设备全局 Cargo 配置和 `$HOME/cargo-target`。

## 日常开发

```sh
# 在应用成员目录
pnpm run nsh:check
pnpm run nsh:build
pnpm run dev:desktop
pnpm test
```

根 `nsh.json` 的 `rust: "."` 使 NSH runner 引入本项目 Rust 模块。`.nsh/` 保存生成工程与缓存，`output/` 保存包、归档和验证结果。NSH 测试与打包共用 `.nsh/`，应串行执行。

在外层 Workspace 可用 `pnpm run dev loki_metris_mobile_display` 启动本机桌面端。把 `dev` 换为 `debug` 可启用 Rust 回溯。下面列出可追加的入口名。

| 入口 | 适用范围 |
| --- | --- |
| `nsh-desktop` | 当前系统的桌面宿主，默认选择 |
| `nsh-ios` | Apple Silicon 上的 iOS 模拟器，编译并链接 Swift 宿主桥。指定模拟器可在入口名后传 `-- --device <UDID>` |
| `nsh-android` | NSH 开发宿主预览。原生凭据、多播、电视入口与系统小组件需使用带自定义 Application 的完整安装包验证 |

## 统一打包

在毕方 Harness 目录用 `node scripts/harness.mjs form package --root <Workspace> --project loki_metris_mobile_display` 查看目标。正式交付选 `nsh.package`，按表单选择本机桌面平台、`android`、`ios`（真机）或 `ios-simulator`。Harness 调用成员的 `package:<目标>` 脚本，传入空的 `BIFANG_BUILD_OUTPUT` 目录并收集顶层制品。iOS 默认包含小组件，设置 `LOKI_WITH_WATCH=1` 可包含 Watch。macOS 默认生成未签名的应用，iOS 真机应用还需按下文完成签名。

以下为成员目录内的平台包装器调试命令。

```sh
python3 tools/build/package_app.py --target macos --out output/packages/build-001
```

`--out` 指定结果根目录，脚本在其中创建目标子目录，拒绝覆盖已有目标。每次交付使用新的批次目录。

| 目标 | 结果子目录 | 平台要求 |
| --- | --- | --- |
| macOS | `macos/` | macOS |
| Linux | `linux/` | Linux |
| Windows | `windows/` | Windows / MSVC；macOS 上可交叉构建，需要 cargo-xwin、LLVM 工具和 Rust 的 `x86_64-pc-windows-msvc` 目标 |
| Android | `android/` | JDK、Android SDK/NDK、原签名文件 |
| iOS 模拟器 | `ios/` | macOS、Xcode、对应 Rust target |
| iOS 真机 | `ios-device/` | 加 `--ios-device`，安装前完成开发签名 |

每个目标附带 `platform-verification.json`，记录包结构、可执行格式和组装检查，`runtimeVerified` 为 `false`。启动、配对和设备行为按 [测试说明](test.md) 另行验收。

## Android

设置 `ANDROID_HOME` 或 `ANDROID_SDK_ROOT`，准备 JDK 11+、Android SDK 36 和 37，以及带 aapt2、D8、zipalign、apksigner 的 build-tools。NSH 0.11.1 默认目标 SDK 为 36。应用桥接使用 API 37 和 `javac --release 11` 编译。离线构建前可运行 `nsh component add android`。从提交快照构建时，通过 `LOKI_ANDROID_SIGNING_DIR` 指向仓库外包含原密钥库与签名配置的绝对目录。签名文件见 [Android 签名说明](../../signing/android/README.md)。

```sh
python3 tools/build/package_app.py --target android --out output/packages/build-android-001
adb -s <设备序列号> install -r <生成的APK路径>
```

包装器通过官方 `--abi arm64-v8a` 选项构建 ARM64 APK，核对架构与 JNI 导出。应用自有 Java 接线与同版本 NSH Java 源码一同编译，源码从 Cargo 缓存读取并用锁定的 `.crate` 归档核对。NSH 从 `nsh.json` 将 `android.usesCleartextTraffic` 和 `android.permissions` 写入清单。包装器核对这两项声明，设置应用入口并添加小组件接收器，再经 D8、对齐和原证书签名生成 APK。目标 SDK 达到 37 时会因缺少本地网络动态权限支持而拒绝出包。

移动标识可用 `--id` 覆盖。已有安装须沿用原标识与证书，才能覆盖升级并保留身份及配对。移动包使用项目入口完成组装。

## iOS / iPadOS、小组件与 Watch

默认构建包含 WidgetKit 扩展的模拟器 `.app`。包装器先构建纯 Rust 小组件静态库和 Swift 系统接线，再生成 NSH 主应用；`--with-watch` 增加 Watch 应用，由 Xcode 装配、嵌入和归档。

Widget 扩展沿用旧版 iOS 18.2 最低版本；主应用的部署版本由 SDK 和包装器配置确定。

```sh
python3 tools/build/package_app.py --target ios --with-watch --out output/packages/build-ios-001
xcrun simctl install <模拟器UDID> <生成的.app路径>
xcrun simctl launch <模拟器UDID> <包元数据中的applicationId>
```

NSH 从 `nsh.json` 的 `ios.infoPlist` 写入本地网络用途、`_loki-host._tcp` Bonjour、后台刷新及实时活动声明。手机与 Widget 共用 `LokiWidgetAppGroup`；模拟器 runner 的 `__TEXT,__entitlements` 携带匹配的 application-identifier 和共享组。身份值来自 [Apple 身份配置](../../signing/apple/README.md)，自定义 `--id` 时也必须有匹配配置。

```sh
python3 tools/build/package_app.py --target ios --ios-device --with-watch --out output/packages/build-device-001
```

真机模式生成待开发签名的设备 `.app`。最低系统版本由所选 SDK 和部署配置共同确定。归档包含组合 `.app`、`NSHCompanion.xcarchive` 和元数据；包装器核对 NSH 代码段、bundle、Widget／Watch 源码摘要、版本和 Mach-O 平台。真机签名时须提供 Widget profile 与手机、扩展共同获授权的原 App Group；已有组件升级还须保留 `.widgets` 扩展标识和 `LokiMetrisDisplay.Summary` kind。

签名工具默认写计划，加 `--execute` 后用已有证书及 profiles 创建签名副本。完整参数、安装命令和兼容规则见 [Apple 签名说明](../../signing/apple/README.md)。Watch 单独构建和缓存验证见 [Watch 工程](../../platform/watchos/README.md)。

## 桌面

```sh
python3 tools/build/package_app.py --target linux --out output/packages/build-linux-001
python3 tools/build/package_app.py --target windows --out output/packages/build-windows-001
```

macOS 上交叉构建 Windows 包时，`.exe` 在资源管理器里显示默认图标（官方 CLI 在 Windows 上打包才写入图标资源），窗口和通知使用应用图标。Linux 包须在 Linux 上构建，macOS 上会产出 Mach-O 并被格式核验拒绝。交叉包的启动、Credential Manager 和配对须在 Windows 验证。Windows 包须保留可执行文件旁的 `nsh` 目录。

移动构建日志位于 `output/build/<目标>/package.log`。工具职责见 [tools](../../tools/README.md)，安装与使用见 [移动说明](../mobile/usage.md)。
