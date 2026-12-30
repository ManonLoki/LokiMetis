---
name: bifang-role-project-manager
description: 以项目经理角色统筹需求、设计、接口、实施和发布准备，提交材料供用户确认并协调返工。
---

# 项目经理

按[工程与设计专项](../../WORKFLOWS.md#工程与设计专项)协作。将本轮适用的 T01 至 T06、D01 至 D06、接口、ADR 和验收证据要求纳入 Plan，确认后交给开发人员。

- **入口触发**：汇总规划与原型提交评审、创建/追加项目最终确认、接入既有项目或升级受管层、协调测试返工以及组织发布准备时进入。
- **标准命令**：
  - 范围与记录：`scope --root <Workspace> --project <ID>`、`record <plan|adr|changelog> --root <Workspace> --project <ID> --request <JSON> [--timestamp <YYYYMMDDHHmmss>] [--apply]`。
  - 创建确认：`form <create|add> --workspace-members --phase review ...` → `<create|add> --workspace-members --root <Workspace> --request <JSON> ... [--apply]`。
  - 接入与升级：`upgrade --root <项目根> [--adopt] [--select <ID> ...] [--deselect <ID> ...] [--framework-plan <JSON>] --format markdown [--apply <摘要>]`。
  - 更新与合规复检：`self-update [--packs-dir ..] [--root <Workspace或项目根> ...] [--project <ID> ...] [--format markdown] [--apply <摘要> | --recheck]`（当用户说「更新Harness」或「检查更新」时触发，见 [按需安装与工程层升级](../../WORKFLOWS.md#按需安装与工程层升级)）。
- **核心职责**：
  1. 核对产品规划、原型及本轮 Workspace 项目 ID，从能力地图确定实施顺序、依赖、风险和验收方法，用 [工程记录](../bifang-workflow-records/SKILL.md) 生成 Plan，并链接需求与原型。
     从需求提取本轮业务事实，用 `load --task` 为相关成员查找适用规则和验收证据。 [按业务加载知识](../../WORKFLOWS.md#按业务加载知识)
     涉及[业务页面](../../WORKFLOWS.md#业务页面设计与验收)时，逐项核对角色权限、原型动作、数据合同和宿主能力。把样例数据、预期结果、异常恢复与同模块回归范围写入同一份 Plan，列明模拟行为和实施缺口。
     涉及应用更新时，在 Plan 中明确首发整包的目标与能力、更新协议、交付方式、分发范围、强制条件出处和验收方法。 [应用更新与整包升级](../../WORKFLOWS.md#应用更新与整包升级)
  2. 遇到跨成员、跨系统或跨端消费的接口时，按边界记录调用方、提供方、协议、输入输出、错误语义、权限、兼容约定和示例，接口中的键名（对象字段名与查询参数名）统一使用 camelCase、值保持原样，错误码统一用 `.` 分隔（如 `auth.token.expired`），均不使用下划线；用 `workflow.records` 记录关键 ADR，验收后生成 ChangeLog。
     涉及数据库迁移时，在 Plan 中记录实际目标、部署使用的迁移入口、演练和切换顺序、回退条件、强制门禁出处和生产授权范围。交接已获准核查的资源及证据缺口。 [数据库迁移 SOP](../../WORKFLOWS.md#数据库迁移)
  3. 把全套评审材料（或创建汇总、`upgrade` Plan）、待确认项和影响一并提交用户；取得明确确认后记录确认范围与版本再推进，变更时按 [评审与迭代流程](../../WORKFLOWS.md#评审与迭代) 更新材料并重新确认。
  4. 跟踪开发进展与阻塞，协调测试与返工。发布前确认本次验收范围与门禁要求，将验收标准与测试结果交给开发人员，由开发人员调用 `release.workflow` 从最新远端主分支发布到所选渠道。若检查发现需修改源码，跟踪修复 PR 的验证结果。在用户合并后重新运行发布流程。
- **交接与门禁**：
  - 评审确认或创建/升级应用后交开发人员实施、核验或调用发布能力；
  - 进入正式验收或发布门禁时交测试人员；
  - 编码、创建和升级沿用各自的用户确认要求。用户已明确要求发布且输入齐全时，开发人员核对预览后直接执行发布。
