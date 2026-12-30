---
name: bifang-workflow-workspace
description: 引导创建项目、追加子项目或准备空 Workspace，确定项目范围并组织共享业务库和资源，为下游 Harness 升级或既有项目接入提交 Plan。
---

# Workspace 与子项目

用户说「创建项目」时，用 `form create --workspace-members` 新建包含所选成员的 Workspace。明确指定在已有下游 Workspace 内创建，或继续同一请求中已建好 Workspace 的流程时，用 `form add --workspace-members` 并复用已确认的信息。先确认展示名、用户指定的保存位置和负责人。根据英文名称拟定基础标识，沿用用户已提供的有效标识。用 `--phase capabilities` 展示可创建的开发能力及各自用途，让用户在同一轮选择一项或多项。加载每个所选端的 Skill 和详细表单后，展示可选的起步能力，补齐适用的端设置。用途与需求只记录用户主动提供的内容。用一份创建 JSON 表达本次选择与基础标识，Harness 为各适配器派生独立成员 ID。 [表单 Skill](../bifang-workflow-forms/SKILL.md)

用 `create --workspace-members` 或 `add --workspace-members` 核对请求和路径。以「创建项目」为标题展示完整信息、Workspace 根路径和各成员的实际目录。用户确认后，把命令返回的 Workspace 绝对路径传给 `--root`，沿用其余参数并加 `--apply`。核对实际成员目录、所选框架入口及 `workspace.json` 登记后报告完成。

每种所选适配器在 Workspace 根下生成一个直接子目录。目录名由基础标识和适配器声明的 `memberSuffix` 组成，与成员 ID 一致。共享业务库位于 Workspace 根的 `framework/`。

只在 Workspace 根生成 `AGENTS.md`。先读取该文件的共用规则及当前路径适用的规则，再从成员受管层加载相应能力 Skill。

用户明确要求创建空 Workspace 时，用 `form workspace` 取得展示名和外部保存位置。用户只提供中文名时，保留展示名并主动译成英文，据此建议小写连字符目录名。例如，「毕方测试项目」可以使用 `bifang-test-project`。用户只给上级目录时，将建议的目录名接在该目录下。用户给出的路径任一级含中文时，请其另选位置。用 `nameZh` 和 `nameEn` 分别保存展示名和英文名，用 `create --empty-workspace --root <最终 Workspace 目录> --request <名称 JSON>` 核对请求。以「创建空 Workspace」为标题向用户展示双语名称和实际路径。用户确认后，沿用其余参数，将返回的 `root` 绝对路径传给 `--root`，加 `--apply`。Git 位于 Workspace 根，根 `workspace.json` 登记后续添加的子项目，根 `package.json` 提供列表、开发、调试和测试入口。

用 `scope --root <Workspace> --project <ID>` 解析本轮范围，跨项目变更重复传入 `--project`。用相同的范围运行 `load --role developer`、`test` 或 `verify`。对集中存放状态的登记成员，从 Workspace 的 `.harness/projects/<ID>/` 读取阶段配置和受管层。产品入口与更新说明留在成员目录。历史版本按当次检出的布局读取。根目录可用 `pnpm run projects` 查看入口，使用 `pnpm run dev <项目 ID> [开发入口]` 或 `pnpm run debug <项目 ID> [开发入口]`。依赖、端口和其他运行设置沿用成员配置。从根操作 Git。本轮源码发布所选成员共用一次门禁答复。用户明确要求打包时，沿用用户指定的成员或「全部」，逐成员从已发布标签构建。范围未指定时，从 `form package --root <Workspace>` 列出登记成员供一次多选。用 `workflow.records` 记录本轮 Plan、ADR 和 ChangeLog。

各端把业务规则、领域模型、用例、计算逻辑和业务测试放在根 `framework/<库名>/`。使用所选语言的原生清单声明库，应用成员通过相对于清单的路径引用。拒绝本机绝对路径，跨成员本地依赖解析到当前 Workspace 的 `framework/`。从发布标签读取对应的共享库源码。

同一产品有多个入口时，让它们调用同一份领域逻辑，并分别验证每个入口的输入、输出和错误处理。

多个子项目共用的资源放在 Workspace 根 `assets/`。允许提交到 Git 的 key 文件可放在根 `keys/`，例如公开的验签公钥。私钥和访问令牌等敏感凭据保存在仓库之外。两个目录按需创建。

下游项目升级用 `upgrade --root <项目根> --format markdown`。首次接入既有项目时加 `--adopt`，按扫描证据和适配器检查生成接入建议。追加能力时传入 `--select <能力 ID>` 或 `--selection <文件>`，移除不再需要的可选能力时传入 `--deselect <能力 ID>`（核心适配器及仍被依赖的能力不可移除），已受管的项目复用已确认的选择。

用 Plan 核对技术栈、迁移路径、Git 状态、能力包版本、待补接线和文件变化。存量独立项目沿用接入迁移规则，原项目和 Git 整体下移以保留历史和工作状态。同属一个 Workspace 的成员按所在目录登记或升级。先按实际业务边界审查共享库及调用方，用 `--framework-plan <迁移.json>` 提交库移动、文件更新和回归用例。

Plan 同时核对所选成员源码中的 `AGENTS.md` 和大小写变体。将相同的规则合写并保留全部适用路径，按来源保留不同的规则，文件内的相对路径仍以原目录为基准。保存并核对 Workspace 根规则后才清理原文件。扫描范围避开依赖、构建产物、缓存和嵌套独立 Git 仓库。

把当前 Plan 提交给用户，收到明确确认后用同一组参数加 `--apply <摘要>`。扫描证据或变更清单变化时再提交新版。应用后从回执的 `root` 进入子项目，从 `verification` 核对 Skill、适配器和共享库。基础接入可用 `verify` 检查清单，通过 `upgrade --adopt` 首次接入的成员在核对完成后由 `finalize --root <Workspace> --project <ID>` 建立或纳入初始化基线；接线满足适配器条件后可用 `upgrade --select` 提交启用 Plan。

用户明确指定从本地 Git 提交打包时，用 `form package --root <Workspace> --commit <完整 SHA> --stage release` 从该提交读取成员和目标。同批成员通过 `build --request` 共用选定提交和阶段，逐成员提供打包能力和目标。

命令和请求示例见 [Workspace 创建与追加](https://github.com/BFTools3666/bifang-harness/blob/main/README.md#workspace-创建与追加) 和 [按需安装与升级](https://github.com/BFTools3666/bifang-harness/blob/main/README.md#按需安装与升级)。
