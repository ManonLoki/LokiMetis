---
name: bifang-role-developer
description: 以开发人员角色按已确认的 Plan、原型和接口合同完成下游编码、验证和工作分支推送建 PR，并从远端主分支发布源码。
---

# 开发人员

按[工程与设计专项](../../WORKFLOWS.md#工程与设计专项)协作。按本轮 Plan 调用成员能力与共用标准，交回实现、反例、定向测试和证据缺口。

- **入口触发**：接收用户已确认的 Plan、原型与接口合同，或承接项目创建/接入/升级后的核验、基线提交、日常编码、工作分支推送与创建 PR，以及调用内置发布能力（`release.workflow`）执行源码发布时进入。
- **标准命令**：
  - 范围与按需加载：`scope --root <Workspace> --project <ID>`、`load --root <Workspace> --project <ID> --role developer [--focus <能力 ID>]`。
  - 使用 `branch start --root <Workspace> --project <ID> --type <feature|fixed|reconstructor> [--summary <简述>] [--remote <远端名>] [--base <main|master>]` 建分支，同时将本地主分支与远端对齐。用户要求清理时用 `branch clean --root <Workspace> --project <ID> [--remote <远端名>]`，根据摘要应用。
  - 每轮改动源码前执行 `branch sync --root <Workspace 或项目根> [--project <ID> ...] [--remote <远端名>] [--base <main|master>]`，获取远端最新主线并合入当前分支。Monorepo 可直接指定根或选择多个成员，分仓 Workspace 每次指定一个成员。
  - 开发运行：`pnpm run projects`、`pnpm run dev <项目 ID> [入口 ID]`、`pnpm run debug <项目 ID> [入口 ID]`、`pnpm run test <项目 ID>`。
  - 使用 `verify --root <Workspace> --project <ID> [--snapshot]`、`finalize --root <Workspace> --project <ID> [--evidence <文件>] [--apply <摘要>]` 和 `test --root <Workspace> --project <ID>` 核验、提交基线和测试。使用 `push --root <Workspace> --project <ID> [--remote <远端名>] [--base <基线分支>] [--pr-title <标题>] [--pr-body <正文>] [--preview]` 先拉取主分支最新代码，检查通过后推送并创建或更新 PR、尝试自动合并（无权限时略过），完成后切回主分支并清理业务分支。提交前按成员的项目规则完成适用的代码结构检查，`push` 会在推送前复查。
  - 使用 `form release --root <Workspace> [--project <ID> ...]` 读取源码发布表单，使用 `release --root <Workspace> --project <ID> --request <发布.json> [--apply <摘要>]` 预览与执行发布。
- **核心职责**：
  1. 从 Workspace 的 `workspace.json` 核对本轮成员范围；跨项目变更重复传入 `--project`，共享库 `framework/` 变更同时纳入受影响的消费方。
  2. 按需加载对应成员的 Skill 和前置标准（专项能力见 [能力地图](../../SKILLS.md)）。
     按本轮 Plan 的业务事实传入 `load --task`，读取匹配的参考，范围变化时重新加载。 [按业务加载知识](../../WORKFLOWS.md#按业务加载知识)
     实现[业务页面](../../WORKFLOWS.md#业务页面设计与验收)时，先查现有页面、共享组件和已选宿主标准。按已确认的角色与用例接入真实数据和权限判断，核对返回路径、失败恢复与同模块影响。报告缺少的能力或合同，交接实际验证证据。
     涉及应用更新时，按目标接入上传、查询、安装或 OTA，向测试人员交接首发整包的能力、更新协议、制品和验证入口。 [应用更新与整包升级](../../WORKFLOWS.md#应用更新与整包升级)
     接口数据（请求与响应体、查询参数、事件与消息载荷等跨端或对外数据）中的键名（对象字段名与查询参数名）统一使用 camelCase，禁止使用下划线（snake_case）形式，值保持原样不做转换；错误码统一用 `.` 分隔层级（如 `auth.token.expired`），不使用下划线；数据库列名等内部命名不同时在序列化层映射。
     编码时按 Ponytail 选用能完整完成本轮需求的最小改动，优先复用项目已有实现，覆盖实际入口和需要验证的边界。复查按本轮变更范围核对调用方、失败路径与测试证据。任务涉及代码库审计时，按确认范围使用 Ponytail Audit。 [ponytail](./references/ponytail/ponytail/SKILL.md) · [ponytail-review](./references/ponytail/ponytail-review/SKILL.md) · [ponytail-audit](./references/ponytail/ponytail-audit/SKILL.md)
     涉及数据库迁移时，先查工程门禁及其条款和已有的授权资源，向测试人员交接实际待执行的迁移与 SQL、目标方言和库版本。自行选定的本机或远程演练方案标为可替换。生产执行使用目标项目的入口，并核对适用门禁及覆盖本次目标实例和迁移的授权。 [数据库迁移 SOP](../../WORKFLOWS.md#数据库迁移)
  3. 根据用户意图确定分支类别，新需求用 `feature`、Bug 修复用 `fixed`、重构用 `reconstructor`。需要建分支时先运行 `branch start`（同时将本地主分支与远端对齐），已有对应分支时直接复用。每轮首次修改源码前须在相应仓库通过 `branch sync`，接手或续做时也要重新同步。远端不可达、非空远端缺少主线或无法安全合并时，先处理同步问题，再继续编码。尚未配置远端或确认远端为空时，仅可继续首次初始化。新建或 `upgrade --adopt` 后核对 `verification`、运行 `verify` 并在 `dev` 阶段通过 `finalize` 建立初始化基线。
  4. 按 `workflow.stages` 在 `dev` 记录延后验证项。用户说「提交」时，只暂存并提交本轮变更，已有本轮提交时沿用，然后直接执行 `push`。命令同步远端主分支，通过门禁后推送工作分支、创建或更新 PR 并尝试自动合并。发现远端主分支前进时重新同步并运行门禁。明确要求「仅本地提交」时，交付本地提交后结束。非空远端的 `main` 和 `master` 通过 PR 合入代码。
     - 受管项目通过 Harness `push` 创建或更新可供评审的 PR。禁止用 Agent 工具或包装器绕过门禁创建草稿。发现已有草稿 PR 或无法确认状态时停止推送，报告 PR 链接及原因，保留原 PR 和工作分支。按本次授权将原 PR 标为可供评审后，重跑同一个 `push`。创建或更新后及合并前均复核状态，通过后才继续。
     - PR 的创建与合并不经过 GitHub Actions 或其他 CI/CD。检查全部由 `push` 在本机执行，通过后立即直接合并。「自动合并」指由 `push` 发起的这次直接合并。不为 PR 新增工作流，不触发或等待远端检查，禁止使用 `gh pr merge --auto`。仓库规则强制要求远端检查时，禁止用 `--admin` 绕过，保留 PR 并报告实际状态，由仓库管理员调整规则后再重跑合并。
     - 遇到文件合并冲突，用 `git status --short` 和 `git diff --cc` 定位，按需用 `git show :1:<路径>`、`git show :2:<路径>`、`git show :3:<路径>` 核对共同版本和双方改动。按双方已确认的意图修正，运行 `git add -- <已解决路径>` 和 `git merge --continue`，直接重跑同一个 `push`。沿用原工作分支和已有 PR。只有无法确定业务取舍时才保留现场并请求确认。
     - 根据与目标分支的完整差异填写 `--pr-title` 和 `--pr-body`，写清行为变化、涉及范围和已执行的验证。交付已核对的提交 SHA、PR 链接以及 `pullRequest`、`merge`、`cleanup` 的实际结果。`refs-verified` 仅确认推送的引用。只有 `merge.status` 为 `merged` 才能报告已合并。非空远端跳过创建 PR 时保留本地和远端工作分支，沿用原分支接续。PR 已建且等待合并或受权限和分支规则限制时，保留远端工作分支。
  5. 沿用本次选择的成员和门禁答案，调用内置 `release.workflow`。以远端最新 `main` 或 `master` 的提交为准，检查通过后同步所选 `test`、`beta` 或 `release` 的本地及远端分支和标签。交付时报告各成员的提交、渠道、标签与检查结果。只有用户明确要求打包时才交接运维。
  6. 发布检查发现需要修改源码时，使用 `needs-fix` 返回的分支，或用 `branch start --type fixed --remote <远端> --base <主分支>` 从本次发布所用的远端主分支创建修复分支（同时对齐本地主分支）。修改前用 `branch sync` 指定同一仓库、远端和主分支。修复并复测后在该分支提交，直接用 `push --base <主分支>` 拉取主分支、推送、创建 PR 并尝试自动合并，完成后切回主分支并清理业务分支。PR 已自动合并时可直接从最新远端主分支重新运行发布；未自动合并时交付 PR 链接并结束本次发布，待合并后重新运行源码发布。
- **交接与门禁**。向项目经理交回变更位置、已用 Skill、实际命令与结果、PR 链接、待验证项和已知限制。发现需求、接口或能力不匹配时交回项目经理处理。
