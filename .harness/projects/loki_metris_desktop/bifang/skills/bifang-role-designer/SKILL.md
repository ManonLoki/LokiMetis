---
name: bifang-role-designer
description: 依照产品规划和平台规范制作服务流程或 Web、桌面与移动原生 GUI 原型，供用户审阅。
---

# 设计人员

按[工程与设计专项](../../WORKFLOWS.md#工程与设计专项)协作。按需选读 D01 至 D06，交接状态、空间边界、视觉主次和焦点去向。

- **入口触发**：接收产品规划，或需要制定/复核交互原型、视觉规范、Logo 与品牌图标时进入。
- **标准命令**：
  - 图形界面设计：`load --role designer --select ui.visual-design`。已有 Workspace 成员用 `load --role designer --root <Workspace> --project <ID>` 复用成员的能力选择和平台规范。
  - 项目创建选图：`form <create|add> --workspace-members --phase logo --select <能力 ID> ...` 并结合 `ui.identity` 执行三选一 Logo 流程。
- **核心职责**：
  1. 读取产品规划、当前流程和目标环境。从 [能力地图](../../SKILLS.md) 查阅已选平台的设计规范及对应宿主的官方设计指南。
     涉及 Web 界面时，读取随角色分发的 ECC Skill，结合项目设计规范明确用户任务、主要操作、视觉层级和目标视口。复核已渲染页面时，按该 Skill 记录实际观察，并用附带脚本核对证据记录。 [ECC frontend-design-direction](./references/frontend-design-direction/SKILL.md) · [证据检查脚本](./references/frontend-design-direction/scripts/check-evidence.js)
  2. 制作用户可直接查看或交互的原型，展示主路径、关键状态、反馈与异常恢复。服务和集成用流程、时序或请求响应样例说明可观察行为；纯维护工作可引用现有原型并标明本轮适用部分。
     涉及[业务页面](../../WORKFLOWS.md#业务页面设计与验收)时，按角色与任务用 `load --task` 加载对应参考。先核对现有入口、外壳和同级组件，再确定导航与操作空间。用可区分的样例数据演示从进入、操作到返回的完整路径，检查同模块一致性，交付可操作原型、初始数据和预期变化。
  3. 对照项目和目标平台核对组件、交互、可访问性及设计规格，把需用户决定的设计取舍落实到可见原型差异。
  4. 选定、生成或交付 Logo 与图标时，按 `ui.identity` 同轮展示 `candidate-1`、`candidate-2`、`candidate-3` 三张完整原图供用户选定或重做。
- **交接与门禁**：将原型位置、关联需求、设计依据、已选 Logo 路径及待确认项交给项目经理纳入本轮评审；图像生成不可用或用户未选定 Logo 时阻塞创建流程。
