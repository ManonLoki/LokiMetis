# TSX 与 NSHM 开发标准

新建 NSH Mixed 项目时，从一次用户操作入手，确认谁写入状态、谁使用结果、何时释放资源，再决定是否需要原生接口。单端逻辑能用现有数据和权限完成时，优先留在 TypeScript，便于随 TSX 一起交付。

## 职责与依赖方向

| 需要解决的问题 | 归属与约束 |
| --- | --- |
| 如何展示、何时请求、如何组合结果 | TSX 负责交互与导航。把查询编排、筛选、排序、格式化和临时缓存放在端内的 TS 模块。用已有快照派生显示结果，避免按行跨桥调用或把整份数据传回原生层。 |
| 多个调用方必须得到一致结果 | 先列出实际调用方。跨页面的视图计算先复用端内函数。跨成员复用的纯规则放在 Workspace 的 `framework/`，按消费者选择语言。权威校验、精确计算和高负载处理由 Rust Core 承担，核心不依赖 NSH、窗口或存储驱动。 |
| 谁持有系统资源和长期状态 | 宿主装配运行时，集中管理凭据、持久化、后台任务、进程生命周期和系统操作。每项状态只有一个写入方，向界面提供受限命令、只读快照或事件。 |
| 如何让 TSX 使用原生能力 | 单个宿主专用的绑定可放在现有入口。需要独立封装的原生能力按职责拆成 Rust NSHM。注册层负责类型、参数、错误和事件映射，复用核心或运行时，避免重复创建连接池、调度器和会话。 |

## 模块接入

- **先选交付方式。** TSX NSHM 随代码打包。Rust NSHM 由宿主编译链接。运行时签名扩展 `nsh/extensions` 另有激活协议，不能引入新的原生代码。只有使用现有宿主能力的 TSX 和资源改动才可走应用 OTA。[官方 NSHM 指南](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/nshm.md)
- **自动接入。** 在 NSH 成员目录运行 `npm run nsh:add -- --path ext/<模块名> --init` 新建本地 Rust NSHM。接入现有模块时省略 `--init`。受管入口调用官方 `nsh add`，将模块登记到根 `members`。空模块只依赖 `nsh-core`。NSH 根据 `nsh.json` 和 `nsh.lock` 单独链接模块。仅在应用 Rust 代码直接使用模块时给 `nsh:add` 加 `--host-dependency`。出现 Rust 消费者时，工具自动登记根 `[workspace.dependencies]` 和相应的 `workspace = true` 引用。无需手改 Cargo 清单。
- **控制依赖。** 路径相对于含 `nsh.json` 的 Mixed 应用目录，使用 `ext/` 的直接子目录。模块实现确实要调用项目 Core 时，执行 `npm run nsh:update -- <包名> --dependency <项目ID>_core`。测试专用依赖用 `--dev-dependency <crate>`。新建时也可在 `--init` 后指定这些依赖，按需重复传入。可选已登记的工作区依赖、已接入的本地模块或当前发行版中的官方运行时包。官方包沿用根清单中 `nsh-core` 的精确版本。独立发布 Rust NSHM 时，在模块目录用 `nsh compat record` 生成随 crate 提交的 `nsh-api/`，用 `nsh compat check` 对照同一兼容版本线的已发布 API。[模块兼容性](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/cli.md#nsh-compat-check)
- **排查未使用依赖。** 用 `npm run nsh:check -- -v` 查看模块与应用的原始诊断，并在根目录运行 `cargo check --workspace`。出现 `cargo::unused_dependencies` 或 `cargo::unused_workspace_dependencies` 时，核对 `members`、实际调用方、锁文件、生成的类型与链接结果。仅由 NSH 链接的模块无需应用 crate 直接依赖，根依赖表只保留有继承者的自动登记项。禁止用占位导入、虚假调用、降低 lint 级别或过滤输出消除警告。
- **更新模块。** 在成员目录用 `npm run nsh:update -- <包名>` 重新解析本地 Rust NSHM。支持多个包名，省略包名时只更新应用直接接入的本地 Rust 模块。单个模块可追加 `--version x.y.z`。移除普通依赖用 `--remove-dependency <crate>`，移除测试依赖用 `--remove-dev-dependency <crate>`。仅移除标准继承声明，保留自定义选项。核对模块版本、注册名和 `nsh.lock`。
- **移除模块。** 先清理调用方，再用 `npm run nsh:remove -- <包名>` 解除接入，可列出多个包名。保留 `ext/` 下的源码。重接时运行 `nsh:add` 并省略 `--init`。
- **共享依赖。** 随接入变更一并提交工作区根的 `.harness/nsh-modules.json` 记录及其删除。成员和依赖分开回收。最后一个 Rust 消费者解除引用后回收自动登记的路径，仍在应用模块锁里的库保留在 `members`。检查包括其他模块、共享库、平台条件、可选依赖、构建及开发依赖。项目原有声明保留，最后一个使用者退出后再清理。由 Cargo 刷新根目录已有的 `Cargo.lock`。受管操作遇到来源冲突、登记被改动、锁不匹配或解析失败时停止并还原本次写入。
- **检查结果。** 已经从应用目录运行官方 `nsh add`、`nsh update` 或 `nsh remove` 时，回到成员目录运行 `npm run nsh:check` 自动完成登记和清理。最后一个模块移除后也要运行。核对 `nsh.json`、`nsh.lock`、实际包名和注册名，确认依赖图中只有一份 `nsh-core`。自定义名称可带 `nsh-` 前缀，不能占用官方包名或冒用别名。重复登记同一路径不会添加第二份依赖。
- **从声明到调用。** Rust 库根用 `#[native_module]` 注册唯一导入名和最小导出集。用 `JsObject`、`PropEnum` 等描述稳定数据。运行受管的 `npm run nsh:check` 后，TSX 按注册名导入并复用 `.nsh/types/` 生成的类型。修改 Rust 签名后重新生成，禁止手改声明。外部输入仍校验结构、值域和错误。超出 JS 安全整数范围或要求十进制精度的值跨桥使用无损表示。
- **核对构建输入。** 从 TSX 的实际导入追到注册项和目标产物。仅查宿主 Cargo 依赖树会遗漏并列链接的模块。分别确认模块版本和应用构建号。原生接口变化时更新模块版本并刷新 `nsh.lock`。版本检查、变更范围、测试与打包暂存要包含本地模块、锁文件、传递依赖和共享资源，保持相对路径。在干净的构建输入中验证解析和调用。

## TSX 状态与请求

- 组件体只运行一次。在 JSX 绑定或闭包里读取响应式值，避免提前解构出快照。用 `signal` 保存局部状态，`computed` 派生展示值，`resource` 管理异步读取。区分首次加载、空结果、刷新和失败。副作用依附明确的生命周期，通过 `cleanup` 释放。`Menu`、`Popover` 或 Provider 只有一个子表达式时，直接在表达式中读取信号，验证打开期间内容能随值刷新。[编码指南](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/coding-guides.md)
- 按会话代次、查询范围和影响结果的参数隔离缓存。同一范围合并在途读取，切换范围时清理过期数据，迟到的成功和失败都不能写入当前视图。共享订阅由最小公共上层持有，子组件读取同一份状态。退订先使当前代次失效，再取消原生任务，已排队的回调也要核对代次。退订操作应能安全重复执行。分别记录订阅状态和数据源状态。[读取调度与释放](./async-consistency.md)
- 公开读取可在已授予的网络范围内直连，限定超时、响应大小和重定向，不附带私有凭据。需凭据或特权的操作由受信任层校验并执行，TSX 只传操作意图与必要参数。按协议、主机、端口、路径和方法收紧 `capabilities.network.http`。同一路径的不同操作仍由服务端逐项授权。Web 另验实际来源和预检。[网络权限](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/networking.md)

## 验收

1. 对纯计算和原生接口做定向测试，覆盖边界值、无损传递、错误映射和取消。通过真实 TSX 导入调用导出项。使用 `--target` 时，原生模块在宿主应用内运行。测试文件用 `open()` 启动应用，在页面中调用模块并断言界面结果。检查 OTA 模块要求时，确保打包入口确实使用该模块，只有测试文件导入无法覆盖这项检查。
2. 用受控回调验证重复挂载、快速退订再订阅、切换会话、请求乱序和卸载后回调。核对视图结果、有效订阅数与资源释放。
3. 运行 `npm run nsh:build` 和受影响的定向测试。在所选目标确认实际链接、授权与运行行为。涉及交付时按 [NSH 应用更新标准](../../bifang-nsh-app-update/SKILL.md) 核对整包和 OTA 边界。
