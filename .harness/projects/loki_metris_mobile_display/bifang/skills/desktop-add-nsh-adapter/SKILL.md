---
name: desktop-add-nsh-adapter
description: 维护当前 NSH Mixed 项目、运行时 pin、目标和应用接线。
---

# NSH Mixed 适配器

数据量增加或内存上涨时查[宿主负载与预取](./references/host-performance.md)。

异步读取、事件风暴或可见性变化时查[读取调度与释放](./references/async-consistency.md)。

从 Cargo 和应用的 `nsh.json` 确认运行时及目标。按 [TSX 与 NSHM 开发标准](./references/tsx-and-nshm.md) 划分职责。端内请求编排与视图计算留在 TSX，Rust 负责核心规则、高负载计算与系统资源。按需用 NSHM 暴露原生能力。桌面 profile 约束可选的窗口生命周期、单实例、托盘和恢复 URL。

Rust 工作区与核心的实现、Cargo 输出及测试遵循 [共用 Rust 标准](../bifang-rust-core/SKILL.md)。界面使用项目能力地图所载的 NSH 开发与设计指南。

在 NSH 成员目录用 `npm run nsh:add -- --path ext/<模块名> --init` 新建本地 Rust NSHM，用 `nsh:update` 和 `nsh:remove` 更新或解除接入，工具同步 Cargo 工作区登记。参数与检查见 [模块接入](./references/tsx-and-nshm.md#模块接入)。

在项目根用 `npm run nsh:check` 和 `npm run nsh:build` 检查类型及打包诊断，并按目标运行项目声明的开发及定向测试脚本。这些入口先校验全局 Cargo 输出目录，再将有效路径传给 NSH。直接调用 NSH CLI 时，如果环境未导出 `CARGO_TARGET_DIR`，即使 Cargo 用户配置已设置 `build.target-dir`，生成的 runner 也可能写入应用的 `target/`。项目能力地图提供对应官方资料和宿主 Skill。

接入官方扩展、自启、系统通知或全局快捷键时，查看[平台权限和目标验收](./references/platform-capabilities.md)。

官方 NSH 依赖从 crates.io 精确锁定。用 `npm run nsh:check -- -v` 检查补丁包未选用警告，复核 CLI 修订号和唯一的 `nsh-core` 来源。 [NSH 开发标准](./references/runtime-and-capabilities.md#nsh-011-开发标准)

涉及联机应用更新、整包或 OTA 时，从项目能力地图加载 `nsh.app-update`，按首发整包的安装态验证更新能力。

创建时选了后端，应用目录的 `backend.ts` 向开发地址发送相对 API 请求，`nsh.json` 的 `capabilities.network.http` 限定协议、主机、端口和路径。暂未接入的项目可在确定 API 合同后添加客户端及对应权限。变更地址时同时调整客户端和权限，Web 目标还要在服务端放行该 Web 来源。用实际设备或目标发出请求核对联通。

需要应用 Logo 或图标资源时，从项目能力地图打开 `ui.identity`。NSH 桌面使用已选方形 PNG，在 `nsh.json` 和应用中核对资源引用。
