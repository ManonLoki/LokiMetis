---
name: bifang-qa
description: "毕方 Harness 测试人员的工作能力，也用于独立项目。执行单元测试、所选 E2E、发布前验收、冒烟、专项回归、UI 走查和故障恢复，核验语义审查与现场证据，按成员和交付目标报告结果。"
---

# 毕方 QA

接收验收标准、接口契约、目标成员、源码提交或制品身份、开发证据和本次门禁选择。先确认是现场测试、离线复核还是只做计划。仅复用能证明同一候选、环境和场景的记录，列出缺口。测试人员把结论交回项目经理，发布、打包、部署和对外发送各自按授权执行。

## 1. 盘点目标和测试入口

在 Harness 根目录执行 `node scripts/harness.mjs load --root <Workspace> --project <ID> --role tester --task <业务描述>`。随角色加载的 `qa.verify` 提供以下步骤。专项可加 `--focus <能力 ID>`。独立项目省略 `--project`。尚未接入 Harness 的项目可直接使用本技能的离线工具。

首次试用完整的独立能力包时，可在含 `pack.json` 的包根运行 `node scripts/demo.mjs --out ./qa-demo`。它会生成并核对三份合成报告，分别为通过、失败和受阻。仅安装了本技能目录时跳过演示。

从本技能目录用 Node.js 22 或更新版本运行 [QA 工具](./scripts/qa.mjs)。Workspace 按本轮范围重复传入 `--project`。按 [项目分流与走查](./references/journeys.md) 选择 quick、focus、full、release 或 inspect。源码发布只核对本次选定的源码检查。对正式交付物的放行建议需要相应制品和宿主证据。

```sh
node scripts/qa.mjs discover --root <Workspace> --project <ID> --mode focus
node scripts/qa.mjs preflight --input <动作预算.json>
```

盘点只读元数据，核实推断和遗漏后再执行。预检可选，输入为动作数组，每项有 id，可带 disks（id、freeBytes、requiredBytes、writable）和 processes（ownedByRun）。预检只校验传入预算与归属。保留无关进程，继续不受阻的工作。

## 2. 执行本次适用的验收

在本技能目录执行 `node scripts/qa.mjs cases --topic T01 --topic D01` 获取候选用例。按本轮适用范围选择，替换隔离环境、对象、阈值和步骤后写入已有 `plan.cases`，按 [输入格式](./references/input.md) 绑定计划和实测记录。候选用例没有测试结果。

[T01 异步](./references/async-consistency.md) · [T02 性能](./references/performance-and-resources.md) · [T03 文件](./references/file-recovery.md) · [T04 数据库](./references/database-type-consistency.md) · [T05 字形](./references/text-rendering.md) · [T06 补丁](./references/framework-patches.md) · [D01 至 D05 视觉](./references/visual-quality.md) · [D06 交互](./references/interaction-continuity.md)

静态检查记录依赖与结构，单测记录算法与状态，组件测试记录模拟交互，渲染检查记录真实画面，宿主运行记录生命周期，真机记录设备和实际输入。逐项交回通过、失败、待补证和有依据的不适用项。

- **单元测试**。从 Harness 根运行 `node scripts/harness.mjs test --root <Workspace> --project <ID>`，多成员重复传入 `--project`。也可在 Workspace 运行 `pnpm run test <ID>`。按成员状态目录的 `stages.json` 执行 `test.unit`，每个已选适配器须有入口，每条命令须成功并报告实际通过的用例。空跑、失败或缺项保留证据并阻断对应门禁。
- **E2E**。按本次选择核对 `test.e2e`、`beta.e2e` 或 `release.e2e`。启用后无对应命令须报告缺口。源码发布在更新引用前执行。制品 E2E 由已授权的 `build --apply` 或 `ship --apply` 在归档副本上执行，核对 `BIFANG_ARTIFACTS` 指向的实际文件。分开记录源码、制品与手工补测结果。
- **语义审查**。选中时按 [Ponytail Review](../bifang-role-developer/references/ponytail/ponytail-review/SKILL.md) 对照确认的行为和接口，检查实际调用方、失败路径、错误处理与回归测试。逐成员提供 `file`（绝对路径）、`sha256`、`sourceHead`（被审查的完整提交）和 `summary`。核对文件摘要和本次发布提交，记录跳过原因及风险。
- **真实场景**。按 [业务页面设计与验收](../../WORKFLOWS.md#业务页面设计与验收) 在目标浏览器、应用或设备上复现 Plan 中的角色、初始数据和操作。记录键鼠或触控路径，检查首次使用的理解成本和操作反馈。核对受限操作、最终数据、返回和失败恢复，回归受影响的同模块页面。原型和成品分别记录宿主、视口、实际结果及未覆盖项。
- **应用更新**。按 [应用更新与整包升级](../../WORKFLOWS.md#应用更新与整包升级) 和各端 Skill 在隔离范围实测有权限上传、草稿可见性、发布、查询、下载、完整性、适用验签及撤回或恢复。首次上传验证适用的 [目录自动创建](../../WORKFLOWS.md#上传文件的存储目录)。覆盖适用的无基线、不兼容、重复构建、超限及无效制品，核对文件大小、摘要、清单签名和制品签名。分报服务端下发、客户端暂存与设备激活。按 [更新检查请求格式](./references/app-update-check.md) 用 `app-update check` 复核证据。针对真实入口的误判补定向回归。
- **数据库迁移**。按 [数据库迁移 SOP](../../WORKFLOWS.md#数据库迁移) 核查获准的隔离副本、测试库、备份及远程环境，按待发布 SQL 和目标版本判断适用性。精确版本或地点要求须引用工程条款。候选不合格时继续检查授权范围内的替代资源。分记备份、演练、授权与切换状态，按 [迁移检查请求格式](./references/database-migration-check.md) 用 `migration check` 复核证据。

上述受管命令由 Harness 调用 QA 的 [测试执行](./scripts/acceptance.mjs)、[初始化与审查证据](./scripts/evidence.mjs)、[更新证据](./scripts/app-update.mjs) 和 [迁移证据](./scripts/database-migration.mjs) 模块。命令使用项目已登记的工具。证据复核只检查提交的记录。

## 3. 逐目标报告与复测

需要逐例报告时，现场测试前按 [输入协议](./references/input.md) 冻结目标计划，使用隔离数据，为每个候选保留尝试索引与逐项回执。先快检，再运行适用的自动化、联调、实际操作、探索和恢复场景。保留测试选择器，分别覆盖启用、禁用和高风险失败路径。只做复核时不运行来历不明的附件，逐项核对候选版本、故障触发条件、操作前后的业务数据和回执。找不到执行器或目标设备时，明确列出未执行项。

```sh
node scripts/qa.mjs evaluate --input <批次目录> --out <未存在的新目录>
```

报告逐项标记通过、失败、待补证、不适用或已授权跳过，记录观察时间与环境、源码或制品摘要、规则出处、实测证据和继续所需的最小条件。分开记录报告生成、命令退出、健康检查、自动化测试、隔离演练与设备上的实际行为。构建和静态检查只证明对应步骤的结果。

可重复传入 `--input`。退出码 0 为所测范围通过，1 为必测失败，2 为缺证或待定，3 为输入或工具异常。查看 `decision.md` 和 `decision.json`。逐目标报告版本、覆盖、通过、失败、跳过、阻塞项、证据编号、复现步骤与复测范围。分开说明现场实测、合成样本和历史回放。获准回传时只使用已复核的 `return.md` 摘要。

有阻断缺陷时保留首次失败，由项目经理协调开发人员修复，按相同场景复测新候选。发布过程中需改源码时，遵循 [交付流程](../../WORKFLOWS.md#交付)。
