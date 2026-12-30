# NSH 运行时、目标与生态

## NSH 0.11 开发标准

Harness 的模板和运行入口统一使用官方 NSH 0.11.1。根工作区声明 `nsh-core = { version = "=0.11.1" }`，CLI 返回 `nsh 0.11.1 (9b9260c)`。安装时以 `NSH_VERSION=v0.11.1` 固定官方发行版，用 `nsh component list` 核对所选目标运行时。上游声明 Rust 1.97，Harness 新项目声明 Rust 1.100.0 并使用宿主全局 Cargo 配置。 [机器版本策略](../scripts/nsh_runtime_policy.mjs) · [正式发行](https://github.com/longbridge/nsh/releases/tag/v0.11.1) · [安装与组件](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/installation.md)

0.11.1 修复稳定性问题并优化性能，未增删公开 API。从 0.11 首版升级无需改写 API 调用。渲染、输入和更新器的原生修复随重新构建的宿主生效，仅下发 TSX 和资源的 OTA 无法带来这些修复。按项目用到的功能复测下列场景。

- 窗口和输入。多窗口之间切换焦点时，快捷键只作用于所属窗口。菜单关闭后，新建的 `autoFocus` 输入框应保持焦点。验证中文输入法在 `maxLength` 附近的组词与提交。
- 图片。覆盖同一路径的图片后，桌面和 Android 下次挂载应显示新内容。iOS 仍可能使用缓存。复杂 SVG 可能因嵌套、图案或字体资源限制被拒绝或使用替代字体。用实际素材核对显示和失败回退。
- 长文本与表格。流式 Markdown 在代码围栏中间断开时应能继续渲染。用 `DataTable` 分别测试只更换列、等量替换行和追加行，核对显示内容和加载次数。
- 发布与恢复。按构建保留非 Web 端的 TSX 源码映射，用 `nsh symbolicate` 定位错误。验证安装中断或写入失败后已安装的包仍可用。

0.11 的官方 NSH crates 互相依赖精确的同一版本。升级时同时核对所有直接依赖、NSHM 和生成的 runner。官方正式版 CLI 从 crates.io 构建时采用自身版本，版本要求不匹配时会在生成的工作区改写依赖，项目原清单保持不变。直接锁定 Git 提交的应用则沿用 Cargo 解析的源码，修订号不一致时 CLI 会告警。因此启动成功无法证明项目已升级。Harness 另行校验 CLI 修订号、项目清单和 Cargo 来源。crates.io 的 `nsh-core` 包内 `.cargo_vcs_info.json` 中 `git.sha1` 应为 `9b9260cd8ce04e797729e424c6188f79715bce85`。[官方 CLI 的依赖解析](https://github.com/longbridge/nsh/blob/v0.11.1/crates/nsh-cli/src/rust_app/mod.rs#L42-L57)

官方 CLI 在 Git 来源下会给生成的 Cargo 工作区写入整套源码补丁。当前目标只解析部分包时，Cargo 会报告 `patch was not used in the crate graph`。新项目的官方 NSH 依赖统一从 crates.io 精确锁定到 `=0.11.1`。本地 NSHM 仍用路径接入，所需官方包由受管命令自动登记。

在成员目录运行 `npm run nsh:check -- -v`，再用官方 `nsh check <应用目录> -v` 和所选目标测试复核原始日志。对项目根和实际生成的 `.nsh/rust-describe`、`.nsh/rust` 分别运行 `cargo metadata --locked --format-version 1` 与 `cargo tree --locked -d`。确认每张依赖图只有一个来自 crates.io 的 `nsh-core`，锁文件没有未选用的 NSH `[[patch.unused]]`。若仍有警告，核对根清单、Cargo 配置中的来源覆盖和生成器的输入。保留完整日志，不改写生成文件、不屏蔽诊断、不为消除警告添加依赖。

维护 Harness、NSH 或 Rust 源码时，`pre-commit` 按三个仓库的暂存区自动选择检查范围，纯文档只验证检索和加载，其余改动从零回归。结果写入 Harness 源码仓的 `.git/bifang-nsh-check/verification/results.json`，用 `timingsMs.total` 和 `commands[].durationMs` 查看耗时。范围、缓存和报告字段见 [NSH 从零验证](https://github.com/BFTools3666/bifang-harness/blob/main/GUIDE.md#nsh-从零验证)。

开发和设计使用官方 `nsh` 和 `nsh-design-guides`。可用 `npx skills add longbridge/nsh@v0.11.1 --skill nsh --skill nsh-design-guides` 取得固定版。 [官方开发 Skill](https://github.com/longbridge/nsh/blob/v0.11.1/skills/nsh/SKILL.md) · [官方设计指南](https://github.com/longbridge/nsh/blob/v0.11.1/skills/nsh-design-guides/SKILL.md)

根 Cargo 声明 `interfaces = ["nsh"]`、`nsh-targets` 和具体 `target-platforms`。运行受管命令前，对齐项目的直接 NSH 依赖、Cargo 锁文件、nshm 锁和本机 CLI，再用所选目标验证构建与实际运行。 [NSH 兼容性合同](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/compatibility.md)

| 场景 | 0.11 项目核对项 |
| --- | --- |
| CLI 和模块 | `nsh upgrade stable` 跟随最新正式版并更新已安装组件。复现指定版本时用上面的固定标签，核对 `nsh --version`。`nsh update` 更新应用模块，未指定模块名时也可能改写应用的 NSH 依赖和锁文件。受管工程用 `npm run nsh:update -- <包名>` 更新指定模块，复查根声明及 `nsh.lock`、`Cargo.lock`。 |
| 离线构建 | 在应用目录用 `nsh vendor` 准备 `.nsh/vendor`。依赖或版本变化后重新准备。在工具链、目标组件、类型检查器和已安装 NSHM 就绪后用 `nsh build --offline` 验证。 |
| Rust 依赖 | 用 `cargo tree -d` 和 `cargo metadata --format-version 1` 核对解析结果。CLI 会拒绝链接两份 `nsh-core` 的构建。同版本也要检查 Git、路径和 registry 是否混用。 |
| 原生扩展迁移 | 检查 `Prop`、`MountItem`、`Command`、`DataTableEvent`、`ScreenAnimation` 的穷举匹配。`nsh_testing::Failure`、`TestStep` 标为 `#[non_exhaustive]`，外部匹配保留兜底。自定义 `ViewGeometry` 实现接收 `side`，定位字符边界可用 `coords_at_pos(pos, 1)`。GPU 管线和缓冲区在 `prepare` 中为当前设备建立，窗口移除所有 GPU 视图后设备可能释放。 |
| 响应式状态 | 允许用户临时覆盖的派生值用 `linkedSignal`。依赖变化会重置覆盖值。`computed(async …)` 只追踪首次 `await` 前的读取，返回带 `loading` 和 `error` 的资源。普通函数返回 Promise 时仍按同步 `computed` 处理。`<Loading fallback={…}>` 负责子树内创建的资源首载，刷新和错误由页面处理。 |
| 本地化 | `npm run nsh:check` 从 `locales/` 生成 `.nsh/types/nsh/translations.d.ts`，校验翻译键和占位符。使用 `Intl.ListFormat`、`Intl.RelativeTimeFormat` 格式化列表和相对时间。 |
| 测试 | 用 `npm run nsh:check` 和 `npm run nsh:build` 检查类型、导入与目标依赖，用 `npm run nsh:test -- --test <文件>` 运行定向测试。配置 headless TSX 覆盖率时，在经过同一 Cargo 目录校验的项目入口中使用官方 CLI 的 `--coverage`。需要控制动画时可在 headless 或 Windows 测试使用 `app.clock.pause()` 和 `resume()`。按真实目标验证焦点、退出和交互。 |

升级 Mixed 工程的框架时，同步更新 CLI 与根 `[workspace.dependencies]` 的精确发行版本，成员继承根声明并保留所需 features。按项目锁策略更新并复核依赖图，再通过受管命令重新生成 `.nsh/types`、资源和字节码。QuickJS 采用 `quickjs-jit` 0.15.3，内存耗尽和引擎内部错误无法由 JS `catch` 恢复。用当前宿主重新构建和回归。涉及界面时按 [控件与交互](./nsh-gui.md#011-控件与交互) 迁移。打包与更新分别核对 `nsh.package` 和 `nsh.app-update`。

Rust 组件或 effect 的 `cleanup` 执行时仍可读取其创建的信号与计算值。清理时写入这些信号不会再触发 `computed` 或其他订阅者，需执行的释放操作直接在回调内完成。

[响应式与加载边界](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/reactivity.md) · [0.11 CLI](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/cli.md) · [0.11 测试](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/testing-and-trace.md) · [本地化 API](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-i18n.md)

## Mixed 与官方扩展

所有模板目标共用 TSX UI、窄 Rust native module 和共享 Rust core。`<project-id>_nsh/nsh.json` 的 `rust: "."` 指向自身 Cargo 清单，`App.tsx` 为 Mixed 模式入口。桥接 crate 只直接依赖共享 core 和 `nsh-core`。官方 runner 提供 `nsh/base`、其他运行时模块及所需平台宿主。[官方 Mixed 指南](https://github.com/longbridge/nsh/blob/v0.11.1/skills/nsh/references/mixed.md)

新项目按 [TSX 与 NSHM 开发标准](./tsx-and-nshm.md) 确定原生边界，用其中的 `nsh:add`、`nsh:update`、`nsh:remove` 接入和维护本地 NSHM。复核模块锁、注册名与所选目标的链接结果。 [nshm](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/nshm.md)

运行时按需加载的签名扩展包走 `nsh/extensions`。宿主声明 `extensions.api` 和 `extensions.roots`，准备好应用 API 后调用 `Extensions.activate(api)`，逐个处理激活结果。扩展与宿主共享 VM、权限和存储，只加载可信代码，存储键按扩展 ID 区分。扩展自身不能附带新的 Rust 代码。开发时可向 `npm run dev:desktop -- --extension <扩展目录>` 传入扩展。签发与更新见 [NSH 应用更新](../../bifang-nsh-app-update/SKILL.md#签名扩展包)。[官方扩展包指南](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/extensions.md)

官方扩展、系统链接、通知、快捷键等功能的权限和目标验收见 [NSH 官方扩展与平台能力](./platform-capabilities.md)。选择器、诊断输出与原生验证见 [NSH 定向测试](./testing.md)。

## 目标与宿主

在项目根使用已生成的开发及测试脚本。制品通过 Harness 打包表单选择目标并构建。

| `nsh-targets` | `target-platforms` | 开发与交付 |
| --- | --- | --- |
| desktop | Windows、macOS、Linux | `npm run dev:desktop`。在对应系统构建所选桌面制品。 |
| mobile | Android、iOS | `npm run dev:android` 或 `npm run dev:ios`。制品包括 APK/AAB、模拟器或设备 app，IPA 另需明确签名身份和描述文件。 |
| web | Web | `npm run dev:web`。打包生成完整静态站点。 |
| tui | Windows、macOS、Linux 终端 | `npm run dev:tui`。用 `npm run nsh:test:tui -- --test <文件>` 验证精确测试文件，Harness 表单记录运行验证，终端分发包走项目已登记入口。 |

用 `platform.idiom === "terminal"` 区分终端。TUI 使用共享 core、键盘焦点和 Cell 布局，`platform.os` 仍表示宿主系统。[TUI 指南](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/tui.md)

随附的 Linux 运行时要求 glibc 2.39 和 GTK 4.14 或更高版本。Mixed 桌面宿主构建使用 GTK 4 和 Graphene 开发库、Clang 与 libclang。启用 WebView 时还需 WebKitGTK 6.0。Debian 13 的开发包包含 `libgtk-4-dev`、`libclang-dev`，WebView 再加 `libwebkitgtk-6.0-dev`。定位构建失败时用 `pkg-config` 核对对应的 `gtk4`、`graphene-gobject-1.0` 与 `webkitgtk-6.0`。[Linux 前置条件](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/installation.md#platform-tools)

官方 CLI 根据 `Sound`、`AudioPlayer`、`Video` 的实际使用启用媒体支持。Linux 声音后端在运行时动态加载 GStreamer，启用媒体时按组件核对运行库。Windows 由官方 runner 按需启用 Media Foundation。Linux 打包前核对由展示名派生的可执行文件名，避开包内的 `nsh/` 资源目录名。[Linux Cargo features](https://github.com/longbridge/nsh/blob/v0.11.1/crates/nsh-platform-linux/Cargo.toml) · [发布 runner](https://github.com/longbridge/nsh/blob/v0.11.1/skills/nsh/references/tooling.md#packaging)

## 官方能力优先

| 模板职责 | 官方实现与边界 |
| --- | --- |
| 语义控件 | `nsh/base` 的 Button、Radio/RadioGroup、Collapsible；应用 Token 只负责外观，控件拥有焦点、键盘和可访问性。 |
| 语言与格式化 | `locales/zh.json`、`locales/en.json` 提供离线文案和官方翻译类型。`t` 查找与回退，`setLocale` 同步当前 surface 的语言和 Intl。NSH Storage 持久化选择，各窗口订阅共享偏好。 |
| 异步 core 状态 | `resource(() => Scaffold.status())` 管理 loading/value/error、owner 释放与过期结果，不手工维护 Promise 的存活标记。 |
| 主题与偏好 | `colorScheme`、`setColorScheme`、Storage；持久化失败保持可见。页面临时状态由 TSX signal 持有，不移入业务 core。 |
| 桌面窗口、菜单 | `nsh/desktop` 的 Window、WindowRef、Menu、Application；声明 `capabilities.application` 与受限的 windows 权限。 |
| 托盘、单实例、链接 | 选中才使用 Tray、singleInstance、schemes 与 UrlScheme；深链接只接受固定恢复 URL，并恢复聚焦。 |
| 移动导航 | 当前主题底栏基于官方语义 Button 和 safeArea；产品要求系统导航时用 `nsh/mobile` TabBar，验证安全区和选中态。 |
| 在线更新 | 按项目已选协议加载 [NSH 应用更新 Skill](../../bifang-nsh-app-update/SKILL.md)。离线更新日志继续用随包资源。 |

隐式主窗口关闭时会退出应用，各 `<Window>` 场景独立管理。模板无托盘时用 `application.quitMode: "lastWindowClosed"` 明确最后一窗关闭退出的策略。有托盘时用 `"explicit"`，主窗关闭隐藏，由菜单调用 `Application.quit()`。`Application.on("reopen")` 负责再次启动或 Dock 恢复窗口。[桌面生命周期](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-desktop.md#quitting)

自启、通知和 OS 全局快捷键在中性 profile 固定关闭。后续产品按[平台能力](./platform-capabilities.md)接入和验收。移动状态栏使用 `statusBar.foreground: "auto"` 和 `capabilities.statusBar`。组合工程的移动/Web 构建副本移除 `window`、`application`、windows/application 权限、singleInstance 与模板恢复协议，保留产品自有配置。

## 初始化身份与 iOS 头文件

受管 iOS 入口用 `xcrun` 为 QuickJS bindgen 设置目标专属参数。模拟器使用 `iphonesimulator`。带 `--device`、`--sign`、`--profile` 的开发命令同时为设备目标准备 `iphoneos`，由 NSH 解析实际设备。打包时按所选目标使用对应 SDK。官方 Intel 分发只提供模拟器与 Mac Catalyst 运行时。显式设置的 bindgen 参数优先。[官方 iOS 组件](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/installation.md#components)

新建工程将中文名写入 `nsh.json.name`，英文名写入 `localizedNames.en`。iOS、macOS、Android 和 Linux 在系统展示名中使用相应语言，Windows 和 Web 沿用 `name`。包文件名仍按 `name` 派生。NSH 支持 SVG 和方形 PNG 图标，Harness 保留已选 PNG。[应用名称与图标](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/packaging.md#the-apps-name-in-other-languages)

初始化派生的应用 ID 供工程试用。产品明确发布身份后，在 `nsh.json` 登记受控的反向域名 ID、应用图标和渠道 build 编号。项目版本门禁同步 Cargo 和 `nsh.json` 的版本。关于页通过 `appInfo().version` 读取运行时版本。

源码与 headless 回归只证明各自范围。实际窗口、托盘、OS 事件、设备和签名按真实宿主分别取证。
