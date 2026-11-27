# 技术选型与依赖清单

本清单按仓库已采用的配置和源码维护，不表示软件包仓库最新版本或本轮兼容性测试结果。版本、features、平台条件的事实源仍是[根 Cargo.toml](../Cargo.toml)、[配对库清单](../loki_metris_pairing/Cargo.toml)、[core 清单](../loki_metris_core/Cargo.toml)、[GUI 清单](../loki_metris_gui/Cargo.toml)、[移动桥清单](../loki_metris_mobile_bridge/Cargo.toml)及[根 package.json](../package.json)；变更这些配置时同步本清单。

## 工程与运行时

| 层次 | 当前选择 | 事实与边界 |
| --- | --- | --- |
| 产品接口 | NSH 0.7.2 原生 Rust GUI | 根 Cargo 声明 `interfaces = ["gui"]` 和 `gui-framework = "nsh"`。`nsh.json` 镜像产品版本与应用身份 |
| Rust 工程 | edition `2024`、resolver `3`、MSRV `1.98.1` | 六个成员继承 workspace 的版本、edition 和 rust-version |
| 共享配对层 | `loki_metris_pairing` | 桌面与移动桥直接调用；共享配对/恢复会话、窗口与图片校验；不依赖GUI、SQLite、网络或异步运行时 |
| 移动协议桥 | `loki_metris_mobile_bridge` | 独立 C ABI 句柄/缓冲适配器，复用 pairing；本 crate 不含 JNI 导出。JNI/Swift 调用封装、手机网络及系统存储驱动由外部移动项目维护，Watch 经 iPhone 系统配套通道同步；平台接入与运行证据分别核对 |
| 领域层 | `loki_metris_core` | 解析、核算、查询、SQLite 索引、工作流和稳定领域错误 |
| 桌面层 | `loki_metris_gui` | NSH Rust 组件、Win32 / AppKit / GTK 后端、进程装配与窗口状态 |
| 异步执行 | Tokio 和 NSH 所有者 | `UsageService` 使用独立 Tokio 运行时承载扫描、查询和数据事务。NSH 负责界面事件、取消和平台回执 |
| 本地数据 | SeaORM + SQLite | core 定义索引与迁移，适配器驱动具体读写；原始 Agent 会话与本产品派生库分离 |
| 图像与字体 | NSH、`image` / `png`、内嵌 Geist / Geist Mono | NSH 处理静态图和 GIF / WebP，APNG 使用现有合成器和有界帧工作集 |
| 换肤 | `chromiumoxide`、ZIP 与本地皮肤资源 | 已批准的宿主 CDP/文件编排；不是应用自身的 WebView 运行时 |
| 工程脚本 | Node.js `>=24.21.0`、pnpm `>=12.4.1` | Node 标准库工具，无 npm 第三方依赖，无需先执行 `pnpm install` |
| Git 工具门槛 | `>=2.36.0` | 取[环境门禁](../.agents/skills/desktop-check-development-environment/references/development-environment-gates.md)；只在真实环境失败或明确配置工具链时进入恢复流程 |

架构与退出所有权见 [Rust / NSH 基线](RUST_CLI_TEMPLATE.md)，产品范围与未完成项分别见 [产品规格](product_spec/README.md) 和 [持续计划](work_plan/README.md)。

## 局域网配对技术路线

已确认采用共享Rust配对核心与移动端薄封装；BoringSSL各端SDK路线本次不采用。各平台接入、Watch配套路线、备选方案和实际证据边界统一见[设备配对技术选型](DEVICE_PAIRING_TECHNOLOGY.md)，精确套件及四帧合同见[设备配对协议](DEVICE_PAIRING_PROTOCOL.md)。移动端原生驱动与业务通信职责见[终端联动协议](DEVICE_LINK_PROTOCOL.md)；本选型不改变桌面目标平台，各宿主运行证据分别核对。

## 版本口径

下表的“声明”对应根 `[workspace.dependencies]`。没有 `=` 的版本遵循 Cargo 兼容范围，具体解析以本次 Cargo 输出为准。

根 `Cargo.lock` 与 pnpm 锁文件遵循项目当前 `ignored` 策略。NSH 直接依赖锁定为 `=0.7.2`。

### 领域、数据与异步

| 库 | 声明 | 当前用途 / 特征 |
| --- | --- | --- |
| `base64` | `0.23.1` | 协议与资源编码，core / GUI 继承 |
| `encoding_rs` | `0.8.42` | 本地输入文本编码 |
| `jiff` | `0.2.38` | 日期、时间与时区 |
| `sea-orm` | `2.0.4` | 关闭默认特征，`runtime-tokio-rustls,sqlx-sqlite`；host复用SQLite驱动只读Cursor固定状态键，系统无sqlite3时仍可读取 |
| `sea-orm-migration` | `2.0.4` | 同上，SQLite 迁移 |
| `serde` | `1` | `derive`，结构化类型序列化 |
| `serde_json` | `1` | JSON / JSONL 协议与持久化 |
| `mdns-sd` | `0.21.6` | GUI局域网发现；关闭默认特征，仅启用`async` |
| `spake2` | `=0.4.0` | 共享配对库密码交换；关闭默认特征，仅启用`getrandom` |
| `hkdf` | `0.13.0` | 共享配对库方向确认密钥与持久密钥派生；关闭默认特征 |
| `sha2` | `0.11.1` | 共享配对库transcript与内容寻址图片摘要；关闭默认特征 |
| `chacha20poly1305` | `0.11.0` | 共享配对库双向认证确认；关闭默认特征，仅启用`alloc` |
| `thiserror` | `2.0.21` | 稳定错误类型 |
| `toml` | `1.1.8` | TOML 配置 |
| `tokio` | `1.53.3` | 关闭默认特征，`fs,io-util,macros,net,process,rt,rt-multi-thread,sync,time` |
| `tracing` | `0.1.44` | 关闭默认特征，`std`；core 只发事件 |
| `loki_metris_pairing` | 本地路径 `loki_metris_pairing` | core继承同一轻量A/B协议库；精确SPAKE2变体，不宣称任意RFC9382实现兼容 |
| `loki_metris_core` | 本地路径 `loki_metris_core` | GUI 继承同一领域库；`test-support` 仅开发测试启用 |

### GUI、资源与诊断

| 库 | 声明 | 当前用途 / 特征 |
| --- | --- | --- |
| `nsh-core` / `nsh-base` | `=0.7.2` | Rust 组件、信号、窗口声明、原生控件语义与 `plot` |
| `nsh-platform-*` | `=0.7.2` | 按目标使用 `windows`、`macos` 或 `linux` 后端，启用 `svg,plot` |
| `nsh-engine` / `nsh-testing` | `=0.7.2` | GUI crate 的无头窗口和交互回归测试 |
| `rust-i18n` | `4.2.4` | 编译期中英词典 |
| `sys-locale` | `0.3.2` | 真实系统语言探测 |
| `tracing-subscriber` | `0.3.23` | 关闭默认特征，`fmt,registry,std`；端侧唯一订阅器 |
| `tracing-appender` | `0.2.5` | 关闭默认特征；有界后台日志与滚动文件 |
| `chromiumoxide` | `0.9.1` | 已批准的换肤宿主 CDP 连接 |
| `futures` | `0.3.34` | 异步流与 future 组合 |
| `zip` | `9.0.3` | 关闭默认特征，`deflate`；主题 ZIP 导入导出 |
| `anyhow` | `1.0.104` | 宿主调用错误上下文 |
| `uuid` | `1.28.0` | `v4,v7`；资源与事务标识 |
| `image` | `0.25.10` | 关闭默认特征，声明 `jpeg,png,gif,bmp,webp` |
| `png` | `0.18.1` | PNG/APNG 资源处理 |
| `tempfile` | `3.27.0` | GUI 临时资源与 core 测试夹具；core 仅 dev-dependency |
| `same-file` | `1.0.6` | 文件身份核对 |
| `whichdisk` | `0.7.0` | 关闭默认特征，`list`；卷能力识别 |

### 原生宿主

| 库 | 声明 | 当前平台条件 / 用途 |
| --- | --- | --- |
| `auto-launch` | `0.6.0` | 自启状态与注册；启动不自动注册 |
| `dirs` | `6.0.0` | 仅 Linux GUI；XDG 登录项读取与 auto-launch 写入共用 home 解析 |
| `interprocess` | `2.4.5` | 单实例本地 IPC |
| `windows` | `0.62.2` | 仅 Windows，关闭默认特征；Win32 / WinRT 窗口、文件、通知、注册表等 API，精确 feature 列表取根清单 |
| `objc2-foundation` | `0.3.2` | 仅 macOS，关闭默认特征，Foundation 类型与 block 桥接 |
| `objc2-app-kit` | `0.3.2` | 仅 macOS，关闭默认特征，AppKit 窗口/屏幕/应用 API |
| `objc2` | `0.6.5` | 仅 macOS，Objective-C 绑定 |
| `libc` | `0.2.190` | Unix 宿主 I/O 与权限 |

NSH 调用三平台的原生托盘与通知 API。Linux 构建和运行需要 GTK 4.14，托盘使用 StatusNotifierItem，合成器决定窗口定位和层级。Windows 和 macOS 可由原生接口恢复窗口几何。

## Harness 工程层

本仓库是已实例化的终端下游，保留 Harness 工程规则与 Skills 用于自身维护，不是可继续派生产品的 Harness 源根。没有本项目的 Harness 时间版本；产品版本仍由根 Cargo 与版本门禁管理。工程所有权与升级保护见 [desktop-upgrade-harness](../.agents/skills/desktop-upgrade-harness/SKILL.md)。

- `AGENTS.md` 负责启动与路由；[AGENT_POLICY](AGENT_POLICY.md)保存已确认能力开关、Task 与发布生命周期；[ENGINEERING_RULES](ENGINEERING_RULES.md)保存架构、测试和文档事件规则。
- NSH 实现与打包命令见 [GUI 工程索引](GUI_ENGINEERING.md)。旧 GPUI 工程资料对应迁移前版本。
- Node 仅运行 `.agents/skills/`、`scripts/` 中的工程工具；`validate` 是显式治理检查，`test` 是全 workspace 测试，日常文档维护只做必要解析/完整性检查。
- macOS/Windows 打包核对全局 PATH 的 `cargo-packager 0.11.8`；其内部辅助工具使用 OS 用户缓存，不能声称全部缓存均项目隔离。Linux 直接使用 GNU `tar`、`dpkg-deb`、`readelf`，不安装 cargo-packager。
- 打包选择与产物边界见 [RELEASE](RELEASE.md)和[构建 Skill](../.agents/skills/desktop-build-gpui-release/SKILL.md)；普通试包写 `target/`，正式候选写忽略的 `release/`，不据文档更新自动构建、发布或升级依赖。

当前设计令牌和页面合同见 [DESIGN.md](../DESIGN.md) 与 [GUI profile](GUI_APP_PROFILE.md)。
