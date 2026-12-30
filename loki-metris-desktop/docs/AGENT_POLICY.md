---
schema_version: 4
confirmed_by: ManonLoki (explicit confirmation in Codex chat)
confirmed_at: 2026-10-09
decision_mode: reuse_then_infer_then_ask
superpowers: disabled
user_owned_tasks: disabled
parallel_worktree_subagents: disabled
acceptance_smoke: enabled
e2e_hint: disabled
post_release_action: push_release_branch
---

# Agent 运行策略

Workspace 沿用本文件记录的能力开关、任务限制与授权边界。Git、成员版本和发布命令按 [Workspace 规则](../../AGENTS.md) 及[当前成员能力](../../.harness/projects/loki_metris_desktop/bifang/SKILLS.md) 执行。

本文件是本项目 Agent 能力、用户可见 Task 自动拆分、候选冒烟偏好、E2E 建议默认值和发布后动作的唯一持久事实来源。五项能力仅 enabled/disabled，post_release_action 仅 local_package/push_release_branch，确认元数据来自本次用户表单，不允许 pending。Git 发布在本地默认主分支与 tag 完成，之后执行并检测本次冻结的发布后动作。

GUI 框架取根 Cargo metadata，目前使用 NSH。已确认九字段与空热键 action contract 取 GUI_APP_PROFILE。开发与测试从 Workspace 根目录调度，打包仅在用户明确要求时执行。

## 字段语义

- `superpowers`：`enabled` 允许按任务触发名称以 `superpowers:` 开头的 Skills；`disabled` 禁止后续规划、实现、验证和发布调用或遵循这些 Skills。
- `user_owned_tasks`：控制是否由 Agent 自动把新结果拆到 Codex 左侧菜单中用户可独立进入的 user-owned Task/thread。`disabled` 是默认值：不得自动创建或按阶段拆 Task，但用户明确要求创建时仍可执行；`enabled` 表示用户已经长期授权按本文件的结果边界自动创建，不得再次要求用户提醒。它不控制当前 Task 内部的 plan、Subagent 或单元 Worktree，也不替代 `parallel_worktree_subagents`。
- `parallel_worktree_subagents`：`enabled` 只表示用户明确要求并行时允许使用 Worktree + 写入型 Subagent；`disabled` 使用单 Agent 当前工作树。持久启用本身不能触发并行步骤；启用时仍须给每个写入单元分配不重叠的文件所有权，并把创建出的 Worktree 和分支登记到当前 Git 生命周期。
- `acceptance_smoke`：只在完整真实候选验收中，允许 Agent 对候选执行适用的冒烟测试。
- `e2e_hint`：仅作为每次显式发布候选构建询问 E2E 时展示的建议默认值；无论是 `enabled` 还是 `disabled`，都不能替代当前候选的明确选择，也不授权凭据、支付、生产数据、发布或不可逆副作用。
- `post_release_action`：`local_package` 表示 Git 发布后进入现有适用的本地打包流程；`push_release_branch` 表示把已发布的同一提交放到本地小写 `release` 分支，非强制推送远端默认主分支、同名 release 分支与发布 tag。实际发布与构建按 Workspace 当前规则和本次明确授权执行。
- `decision_mode: reuse_then_infer_then_ask`：复用能力偏好；对 E2E 则先读取建议默认值，再复用当前候选构建请求中已经明确的选择，否则在构建前询问一次。发布后动作直接读取 `post_release_action`，缺失、非法或 `pending` 都阻断后续流程完成。

`enabled` 表示“允许且适用时执行”，`disabled` 表示默认不启用可选能力。`user_owned_tasks: enabled` 是自动建 Task 的明确长期授权；`post_release_action` 是用户对未来 Git 发布后所选动作的长期授权，不授权配置远端、凭据、签名、渠道分发或绕过候选构建的当次 E2E 选择。安全、产品和渠道硬要求优先于项目偏好，不能用 `disabled` 绕过必需门禁；当前候选构建的 E2E 明确选择优先于 `e2e_hint` 建议值。需要远端源码或远程构建的渠道必须先走 `push_release_branch` 并复核远端 `release` 分支与 tag；该要求不改变 Git 发布完成条件。

除非用户明确说“当前 Task 内部步骤、plan 或 Subagent”，本文的 Task 一律指 Codex 左侧菜单中用户可独立进入的 user-owned Task/thread。plan、Todo、Subagent、agent thread、Worktree、brief、report、review、checkpoint 和内部单元都不是新的左侧 Task；不得用这些内部结构冒充 `create_thread` 创建的用户可见 Task。

Task 标题、编号、四种进度及真实绑定的操作合同统一见 `$desktop-task-workflow`；原确认选择继续取本文件，不以 Skill 默认值补写缺失字段。

仅在用户明确要求调整持久策略时修改本文件，保留原确认事实并记录本次决策。未声明的字段不推断默认授权。
