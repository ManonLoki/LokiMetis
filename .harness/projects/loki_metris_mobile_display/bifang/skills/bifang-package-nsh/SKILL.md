---
name: bifang-package-nsh
description: 在已确认的 NSH 宿主针对桌面、移动或 Web 构建本地包并复核产物。
---

# NSH 目标打包

含框架补丁时先做[试应用与宿主回归](./references/framework-patches.md)。

构建联机 `test` 和 `release` 包时，NSH 的 Rust 模块在编译时读取 `BIFANG_STAGE`，向 TSX 提供所选的后端阶段。

从 Harness 的 `form package` 确认本轮打包配置，按 [NSH 打包指引表单](./references/package-form.json) 核对目标专属要求。使用匹配 Cargo pin 的 NSH CLI、项目入口及目标 SDK。历史标签按其锁定的能力包和 Cargo pin 准备工具链。接入后端时，各阶段服务地址按 Workspace 共用规则确定，并核对 `backend.config.json` 与 `nsh.json` 网络权限一致。完成直接相关的测试并核对打包参数。 [表单 Skill](../bifang-workflow-forms/SKILL.md) · [NSH 0.11 打包工具指南](https://github.com/longbridge/nsh/blob/v0.11.1/skills/nsh/references/tooling.md#packaging)

## 从发布标签构建

用户明确要求打包时，直接沿用已指定的成员。范围未定时从 Workspace 根用 `form package` 展示已登记成员供多选。逐成员核对目标、工具链和产物。检出已发布标签，用 `build --root <Workspace> --project <成员 ID> --tag <标签> --stage <阶段> --capability nsh.package --target <目标>` 核对构建命令和目标，再加 `--apply <摘要>` 执行。用户选定制品 E2E 时加 `--e2e`。

对发布候选，解析所选成员的标签到完整提交，使用该提交的文件树。先从该版本的 Workspace 登记、Cargo 清单和项目构建脚本确定输入。完整检出或暂存指定路径时，保持成员与外部 Cargo `path` 依赖的相对位置，一并恢复用到的共享资源、资源生成脚本、Workspace Cargo 配置及受管状态。集中布局的状态位于 `.harness/projects/<成员 ID>/`。构建脚本若比较历史标签，还需保留它读取的标签与提交历史。在还原目录运行 `cargo metadata --format-version 1`，核对应用及本地依赖的 `manifest_path`，再从该目录运行项目构建入口。锁文件按项目声明处理。

有本地 NSHM 时，按 [TSX 与 NSHM 开发标准](../desktop-add-nsh-adapter/references/tsx-and-nshm.md) 同时核对 `nsh.json` 和 `nsh.lock`。从构建副本确认路径模块及其传递依赖齐全，用目标产物核对实际注册的模块和运行时组件。

## 从本地提交构建

运行 `build --root <Workspace> --project <成员 ID> --local nsh.package --commit <SHA> --stage release --target <目标>` 预览。构建使用该提交的文件树和 `release` 阶段配置，沿用同样的输入、工具链和制品收集规则。本地提交快照包含已提交文件。自定义 `package:<目标>` 声明了 Node 依赖时，Harness 先按提交中的锁文件执行 `pnpm install --frozen-lockfile`。使用 Git 历史或其他外部输入的自定义脚本须通过自己已登记的入口准备这些输入。

## 构建与收集

Harness 为本次调用分配空输出目录，执行构建，收集符合目标的交付文件或目录，并生成交付清单。`.dmg` 与 `.exe` 安装包由 Harness 统一命名为 `{应用英文名}_v{版本}_{arch} for {操作系统}.{dmg|exe}`，不得在打包脚本中另行改名或绕过，见 [构建产物的位置](https://github.com/BFTools3666/bifang-harness/blob/main/README.md#构建产物的位置)。验收和交付采用 Harness 返回的路径与摘要。已启用的制品 E2E 从 `BIFANG_ARTIFACTS` 读取本次产物的路径数组。

默认命令通过项目已安装的 `check_nsh_toolchain.mjs` 运行 `nsh package --target <目标> --app-version <版本> --out <本次输出目录>`。该入口检查 Cargo pin、CLI 版本并定位扁平或嵌套的 Mixed 应用。Harness 在打包前严格读取并应用宿主全局 Cargo 配置，按脚本指定的清单与构建目录核对同一共享目标路径，再仅将已核对的宿主路径透传给 NSH CLI（因 `nsh` CLI 未读取 `config.toml` 时会回退本地 `target/`）。暂存标签源码时也执行这项检查。

非 Web 端用 `nsh package` 打包 TSX 应用时，源码映射 `<Name>-<target>.map` 位于包旁。按版本、构建号和目标单独保管，避免公开分发源码。用同次构建的映射运行 `nsh symbolicate <映射文件> <日志文件>` 还原错误位置。签名 OTA 使用对应包内的映射或 `nsh publish --source-map file` 生成的映射。[定位打包后的错误](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/dev-server-and-debugging.md#errors-from-a-packaged-app) · [命令参数](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/cli.md#nsh-symbolicate)

桌面辅助程序在 `nsh.json` 的 `assets` 或对应平台的 `assets` 中声明，运行时用 `process.spawn` 或 `process.run` 传入 `asset:/` 路径。macOS 指定 `--sign` 后还会用应用身份重签随包程序与库。Windows 打包会复制文件符号链接指向的内容，检查解包后文件在脱离源码目录时仍可用。在最终制品核对架构、权限、签名和启动，打包应用忽略 `NSH_APP_DIR`。[辅助程序与资源](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/packaging.md#programs-and-other-files)

macOS 默认命令不传 `--sign`，只生成未签名的 `.app`，不生成自更新归档。项目需要本机临时签名时可显式传 `--sign -`。需要整包自更新时，在 `nsh.json` 配置 `updater`，按分发要求用指定身份签名并核对最终归档。后置签名或公证的项目从最终 `.app` 重新归档，重新计算大小与摘要。应用签名、归档校验与更新清单签名分别记录。[官方 macOS 签名规则](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/packaging.md#unsigned-packages)

已有资源准备、签名或公证步骤的成员，在成员根 `package.json` 用 `package:<目标>` 指向项目打包脚本。例如 `package:android` 存在时，Harness 在成员根执行 `pnpm run package:android`。脚本及其子进程须严格沿用 Harness 传入的宿主全局 Cargo 配置，严禁私自修改 `CARGO_TARGET_DIR`、`--target-dir` 或项目 `.cargo/config(.toml)` 中的构建目录。脚本从 `BIFANG_BUILD_OUTPUT` 读取本次输出目录，把最终交付件放在其顶层。可将这个路径传给包装器的 `--out`，也可将已签名的成品从原生工具目录复制过来。项目签名材料和口令使用项目原有凭据入口。

### Workspace 根级构建输入

Monorepo 成员默认声明 `workspace.json`。若共享 crate 的 `include_str!` 或打包脚本还需要根级文件，在成员的 `bifang-harness` Cargo 元数据表中声明 `workspace-inputs = ["assets/build-profile.json"]`。这些路径相对于 Workspace 根目录，文件须来自选定源码。Harness 校验源码并通过 `BIFANG_WORKSPACE_INPUTS` 传入路径 JSON 数组。受管 NSH checker 会在启动 Cargo 或 NSH 前校验输入。独立项目没有 Workspace 清单要求。

若自定义脚本裁剪出第二份 Workspace，在复制常规源码之后、第一次调用 Cargo 或 NSH 之前，从所选源码导入受管的 `nsh_workspace_inputs.mjs`，并将实际暂存根目录传给 `prepareNshWorkspaceInputs`。以下导入路径适用于 ID 为 `example` 且脚本位于 `scripts/` 的成员。

```js
import { prepareNshWorkspaceInputs } from '../../.harness/projects/example/bifang/skills/desktop-add-nsh-adapter/assets/runtime/nsh_workspace_inputs.mjs';

prepareNshWorkspaceInputs({ sourceWorkspace, stagedWorkspace, member: 'example', target });
```

成员单独保存受管层时，从成员 `.harness/bifang/skills/desktop-add-nsh-adapter/assets/runtime/` 导入。直接调用生成器、未使用受管层时，运行脚本位于成员 `.agents/skills/desktop-add-nsh-adapter/scripts/`。辅助函数将遗漏的普通文件补入暂存目录，保持相对位置和原内容，拒绝缺失的源码、非普通文件和内容已改变的暂存副本。已有自定义脚本需更新所用 NSH 能力并接入该入口，才能检查它们自行创建的暂存目录。只使用 Harness 提供的源码时，`stagedWorkspace` 可以省略。

需要 Linux 安装包时，项目脚本可向 NSH 打包入口传 `--format deb` 或 `--format rpm`。Mac App Store 交付用 `--format pkg`，同时提供 `--sign`、`--profile` 和 `--installer-sign`，并在应用配置中声明沙箱、App Store 类别与图标。该商店包会移除应用的 `updater` 配置。[官方打包指南](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/packaging.md)

| 目标 | Harness 收集内容 | 端侧核对 |
| --- | --- | --- |
| macOS | 默认 .app，按实际输出收集 DMG、PKG 和更新归档 | 在 macOS 构建，核对架构、签名和渠道要求的公证。 |
| Windows | ZIP 和安装包 | 在 Windows 构建，核对架构、安装和启动。 |
| Linux | tar.gz、AppImage、Flatpak、DEB 或 RPM | 在 Linux 构建，核对归档布局、架构和运行依赖。 |
| Android | APK 或 AAB | 核对应用 ID、版本码、最低 API、原生库 ABI、解压方式和签名身份。目标 API 低于 33 时，返回手势按返回键处理，验收时不要求预测返回动画。NSH 默认使用调试签名，正式分发或升级包应使用项目匹配的签名入口。 |
| iOS 模拟器 | .app | 在 macOS 使用模拟器 SDK，记录所选模拟器上的安装和运行。 |
| iOS 设备 | .app 和 IPA | 在 macOS 使用设备 SDK。默认产物为未签名 .app，签名 IPA 由项目入口提供相应签名身份和描述文件。 |
| Web | 含 index.html 的完整静态站点目录 | 站点可以是本次输出目录或其中的一级子目录。核对入口、路由和资源加载。 |

Harness 的 TUI 选项用于运行和测试，记录终端交互证据。项目单独交付终端包时按其已登记的入口和验收约定执行，官方打包方式见 [终端 Skill](https://github.com/BFTools3666/bifang-skills-for-nsh/blob/1c4024645f3942d98bb15a7d6f2e23cc087dc9da/.agents/skills/bifang-nsh-tui/SKILL.md)。

将制品摘要、源码提交、目标和实际核验结果记入交付记录。macOS 宿主会对 Harness 最终收集的 `.app` 副本检查签名并记录未签名、已验证的签名类型或待核验状态。可执行文件只有链接器签名且应用未封装签名资源时，校验代码页并记录 `.app` 未签名。存在应用签名时严格校验整个包，签名损坏会阻断交付。仅交付其他格式时，签名状态按未验证记录。按项目和分发平台的实际要求处置签名。在线更新场景加载 `nsh.app-update`。设备 E2E 启用时，把安装、启动及所选场景的实际观察与同一制品摘要和设备关联；尚未执行时记为待验，用户选择跳过时记为跳过并保留已确认的原因与剩余风险。

桌面与移动或 Web 共存时，按项目契约隔离桌面窗口、权限和 URL Scheme，再复核实际包内配置。

构建签名 OTA、生成更新清单及管理签发密钥时，加载 `nsh.app-update` 的 [OTA 打包与密钥管理](../bifang-nsh-app-update/references/ota-packaging-and-keys.md)。
