---
name: bifang-workflow-stages
description: 为毕方 Harness 源码或下游项目选择 dev、test、beta、release 阶段，在测试、推送和交付前执行相应门禁并记录发布选择。
---

# 开发、测试与发布门禁

框架补丁登记、升级和退役按[补丁协议](./references/framework-patches.md)核对。

先确认目标是 Harness 源码还是 Workspace 中的实际子项目。修改 Harness 源码时运行能力地图校验和影响范围内的自动化测试。实际子项目使用成员状态目录下的 `stages.json`。集中布局的位置为 Workspace 根的 `.harness/projects/<ID>/stages.json`，独立项目及未声明集中目录的成员在项目内的 `.harness/stages.json` 读取。

Harness 调度阶段命令并传入成员状态目录和宿主环境。测试人员用 `load --role tester --root <Workspace> --project <ID>` 加载 [QA 工作能力](../bifang-qa/SKILL.md)。`qa.verify` 执行单元测试和已选 E2E，复核初始化、语义审查、更新及迁移证据。

编码与本轮变更复查使用随开发人员角色分发的 Ponytail 指引，按项目适用的测试和发布门禁记录实际证据。 [ponytail](../bifang-role-developer/references/ponytail/ponytail/SKILL.md) · [ponytail-review](../bifang-role-developer/references/ponytail/ponytail-review/SKILL.md)

1. 在 `dev` 阶段启动、调试、验证接线和建立本地 Git 基线。用户已提供的测试或运行证据可以附上。需要延后验证时记录待完成项。
2. 在 `test` 阶段通过项目单元测试。用 `harness.mjs test --root <项目根>` 或新 Workspace 的 `pnpm run test <项目 ID>` 运行。用户说「提交」时，开发人员完成本轮本地提交或复用已有提交，再直接使用 `harness.mjs push` 先拉取远端主分支最新代码并合入当前分支，在本机运行单元测试和适用结构检查，PR 的创建与合并不经过 Actions 或 CI/CD。通过后推送工作分支、创建或更新 PR 并尝试自动合并（不具备相应权限时略过合并），完成后切回主分支并清理业务分支（PR 已合并时同时清理远端业务分支，未合并时保留远端业务分支）。明确要求「仅本地提交」时，完成本地提交后结束。下游非空远端的 `main` 与 `master` 通过 PR 合入代码。
3. 发布到 `test`、`beta` 或 `release` 时读取当次发布表单，用一个问题收齐 E2E 与语义审查的选择，复用本次已有答案。每个所选成员的发布请求都使用这组启用值。由 `qa.verify` 按成员核对已选检查及其结果。记录用户给出的跳过原因与风险。
4. 源码发布在更新渠道和标签前完成单元测试和已选源码门禁。需要修改源码时，从最新远端主分支创建 `fixed` 分支（同时对齐本地主分支），修复并验证后提交，直接用 `push` 拉取主分支、推送、创建 PR 并尝试自动合并，完成后切回主分支并清理业务分支。PR 已自动合并时可直接重新运行发布；未自动合并时本次发布至此结束，用户合并 PR 后重新运行发布。
5. 用户明确要求打包时，用已发布的标签构建。`build --apply` 收集本轮制品后，将副本路径通过 `BIFANG_ARTIFACTS` 传给已选制品 E2E。成功后从 `artifacts` 和 `manifest` 取得交付物及清单。分别记录包内容与签名检查结果，以及在宿主、模拟器或真机上实际执行的安装和运行结果。关闭 E2E 或缺少目标设备时，将尚未执行的验收项标为未验证。

启动进程、测试命令、发布与打包共用 `BIFANG_STAGE`。源码检查通过后，所选 `test`、`beta` 或 `release` 分支及本次标签在本地与远端均指向这次检查通过的远端主分支提交。

应用更新使用 `app-update check` 复核证据、强制条件的规则出处与正式发布授权。 [应用更新与整包升级](../../WORKFLOWS.md#应用更新与整包升级) · [更新检查请求格式](../bifang-qa/references/app-update-check.md)

数据库迁移使用 `migration check` 分开记录只读目标核对、备份、隔离演练、生产执行授权和切换证据。 [数据库迁移 SOP](../../WORKFLOWS.md#数据库迁移) · [检查请求格式](../bifang-qa/references/database-migration-check.md)

受管阶段按已选技术栈的构建指南核对工具链、全局配置和输出目录。隔离源码或暂存制品时也须继承宿主配置，缺少必需配置或解析结果冲突时停止。

同一 Workspace 接入同一服务端时，各阶段（`dev`、`test`、`beta`、`release`）服务地址只需配置一次。已接入的各端及后续新增成员默认沿用已有配置。首次配置或更换阶段地址时，在工作分支用 `node scripts/harness.mjs backend --root <Workspace> --stage <阶段> --url <地址> --apply` 统一写入 `workspace.json` 并同步到所有已接入端（仅需单独覆盖某个成员时加 `--project <ID>`），再通过 PR 合入主分支。

[阶段与门禁配置](https://github.com/BFTools3666/bifang-harness/blob/main/README.md#阶段与门禁)
