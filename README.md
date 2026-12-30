# 诡秘神谕 Workspace

两个应用都使用 NSH 0.11.1。桌面端在电脑上采集并分享数据，展示端可以在同一台电脑或其他设备上查看数据。

| 成员 | 用途 | Workspace ID |
| --- | --- | --- |
| [LokiMetris 桌面端](loki-metris-desktop/README.md#从源码运行) | 本机用量与额度、Hooks、桌宠、换肤、配对与数据同步 | `loki_metris_desktop` |
| [多端展示应用](loki-metris-mobile-display/README.md#从源码运行) | 桌面、Android、iOS、小组件、实时活动与 Apple Watch 配套工程 | `loki_metris_mobile_display` |

## 从 Workspace 根目录运行

用 `pnpm run projects` 查看已登记的成员和开发入口。在两个终端分别运行以下命令即可同时启动两个应用。

```sh
pnpm run dev loki_metris_desktop
pnpm run dev loki_metris_mobile_display
```

展示端默认启动本机桌面应用。运行 iOS 或 Android 时，在展示端 ID 后追加 `nsh-ios` 或 `nsh-android`。平台要求见[展示端构建说明](loki-metris-mobile-display/docs/development/build.md)。

## 运行回归

```sh
pnpm run test loki_metris_desktop
pnpm run test loki_metris_mobile_display
```

更多专项检查见[桌面端工程索引](loki-metris-desktop/docs/GUI_ENGINEERING.md)和[展示端测试说明](loki-metris-mobile-display/docs/development/test.md)。

## 目录与依赖

在含 [workspace.json](workspace.json) 的根目录运行 Git 和 Workspace 命令。两端保留各自的 Cargo 工作区、锁文件、版本和 NSH 入口。

| 目录 | 职责 |
| --- | --- |
| [loki-metris-desktop](loki-metris-desktop/) | NSH Rust 桌面端，含采集、服务和系统接入 |
| [loki-metris-mobile-display](loki-metris-mobile-display/) | NSH TSX 展示端、Rust 扩展和各平台配套工程 |
| [framework/loki_metris_pairing](framework/loki_metris_pairing/README.md) | 两端通过相对路径引用的配对、会话、资源校验和协议测试 |
| [tools/desktop](tools/desktop/) | 桌面端检查、候选制品校验和平台组装工具 |
| [.harness/projects](.harness/projects/) | 成员能力和阶段配置 |

两个成员的测试入口都会运行共享库单元测试。单独检查共享库时可在此目录运行以下命令。

~~~sh
cargo test --manifest-path framework/loki_metris_pairing/Cargo.toml --lib
~~~

开发约定见 [Workspace 规则](AGENTS.md)。
