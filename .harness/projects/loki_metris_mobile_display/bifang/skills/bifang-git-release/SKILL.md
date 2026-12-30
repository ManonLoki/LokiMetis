---
name: bifang-git-release
description: 为 Harness 下游创建分类分支，推送工作分支并创建或更新 PR，从远端主分支发布标签和渠道分支。
---

# 下游项目 Git 开发与发布

Monorepo 的 Git 操作从 Workspace 根执行。用 `finalize --root <Workspace> --project <ID>` 预览成员初始化提交，尚未提交登记的成员可同批选择。

## 开始开发

先判断用户要解决的问题。新增或扩展功能使用 `feature`，纠正现有行为使用 `fixed`，保持行为的内部结构调整使用 `reconstructor`。咨询问题直接答复。在实施已确认的变更前，执行：

```text
node scripts/harness.mjs branch start --root <根目录> --project <成员> --type <类别> --summary <需求简述> --remote <远端>
```

日期默认取本地当天，也可用 `--date YYYY-MM-DD`。核对结果后凭 `--apply <sha256>` 创建分支。功能和修复分支分别为 `feature-YYYYMMDD-需求简述`、`fixed-YYYYMMDD-需求简述`，重构分支为 `reconstructor-YYYYMMDD`，可省略简述。已有同名任务先核对是否继续原分支。命令从所选远端主分支创建分支并在新分支上拉取该远端的 `main` 或 `master`，同时将本地主分支与远端对齐（若本地主分支包含尚未合入远端的提交则拒绝并提示处理）。新项目须先有远端初始主分支。

每轮改代码前，运行 `branch sync --root <根目录> [--project <成员>] [--remote <远端>] [--base <main|master>]`，获取最新远端主线并合入当前本地分支。工作分支可以合并主线，当前 `main` 或 `master` 只允许快进更新。需要合并且有未提交改动时先保留和处理已有改动。发生拉取失败或合并冲突时先处理后再改代码。无远端或远端为空时，命令会报告没有可同步的主线。

新分支上的提交由仓库级 prepare-commit-msg hook 写入当前分支的 `Bifang-Change-Type` 尾注，使快进或 rebase 合并后也能判断类别。复制消息中已有一条分类尾注时自动纠正，存在多条时提示保留一条再提交。正文中的示例原样保留。支持配置式 hook 的 Git 与现有 hook 并存；旧版使用默认 hooks 目录中的空闲槽位。

受管 Rust 仓库的 `pre-commit` 在暂存了 `.rs` 或 `Cargo.toml` 变更时检查暂存快照。新克隆和旧仓库通过 `branch sync` 补装。该钩子与提交分类钩子独立，既有第三方钩子会保留。

## 提交、推送与 PR

用户说「提交」时，先核对本轮差异和工作分支，按 `git.commits` 规范提交本轮改动，保留无关改动。本轮变更已有本地提交时，核对待推送的提交后从推送继续。用户说「仅本地提交」时，完成本地提交即结束。

本地提交完成后，直接运行 `push --root <根目录> --project <成员> --remote <远端名> [--base <目标分支>] [--pr-title <标题>] [--pr-body <正文>]`，无需 `--apply`。命令同步远端主分支，通过门禁后推送工作分支、创建或更新同一源分支和目标分支的 PR 并尝试自动合并。默认执行时若发现远端主分支前进，自动重新同步并运行门禁，最多三次尝试。按 `--apply` 摘要执行时遇到主分支移动，需重新预览。非空远端的 `main` 和 `master` 通过 PR 合入。

GitHub 由已登录的 `gh` 查询、创建和更新 PR，并核验合并结果。GitHub 的合并命令支持 `BIFANG_PR_CLI` 覆盖。HTTPS Gitea 由原生 API 查询、创建、更新和合并，使用 Git 已保存的 HTTPS 凭据。其他远端由用户在托管平台创建可评审的 PR，再用兼容 `gh` 的 `BIFANG_PR_CLI` 复用和合并。建 PR 和合并均受远端权限及仓库规则约束。

PR 的创建与合并不经过 GitHub Actions 或其他 CI/CD。检查全部由 `push` 在本机执行，通过后立即直接合并。「自动合并」指由 `push` 发起的这次直接合并。不为 PR 新增工作流，不触发或等待远端检查，禁止使用 `gh pr merge --auto`。仓库规则强制要求远端检查时，禁止用 `--admin` 绕过，保留 PR 并报告实际状态，由仓库管理员调整规则后再重跑合并。

提交仅创建或更新可供评审的 PR，标题禁止使用 `WIP:`、`[WIP]` 等草稿标记。推送前检查同仓工作分支发出的所有开放 PR，发现草稿或无法核实状态时停止并保留原 PR 和工作分支。GitHub 创建时使用 `gh pr create --draft=false`。兼容 CLI 须在按源分支列出的 PR 中提供 `baseRefName` 和 `isDraft`，并通过 `pr view` 提供 `isDraft`、`state`、`headRefOid` 和 `mergeCommit`。Gitea API 须提供 `draft` 状态。创建或更新后及合并前复核草稿状态，服务端确认合并后才能清理远端工作分支。

文件合并冲突保留在当前工作分支。在原分支用 `git status --short` 及 `git diff --cc` 定位，再按需用 `git show :1:<路径>`、`git show :2:<路径>` 和 `git show :3:<路径>` 检查共同版本和双方改动。按明确的业务意图解决后，运行 `git add -- <已解决路径>` 和 `git merge --continue`，直接重跑同一个 `push`，沿用原分支和已有 PR。无交互终端可用 `git -c core.editor=true merge --continue` 沿用合并说明。只有无法确定业务取舍时才请用户确认，并保留合并现场。

交付时核对 `pullRequest`、`merge` 和 `cleanup`。`refs-verified` 仅确认推送的引用。只有 `merge.status` 为 `merged` 才能报告已合并。非空远端跳过创建 PR 时保留本地和远端工作分支。PR 就绪后自动切回并同步本地主分支，合并后可清理两端工作分支。进入合并队列或受权限和分支规则限制时，保留远端工作分支并报告实际状态。

让标题和说明反映本次实际行为变化，必要时通过上述选项补充。正文超出 GitHub 长度限制时，先摘要变更文件和提交清单，必要时再缩短自定义说明并标明省略。预览保留完整文件和提交清单。使用 squash 合并时保留 PR 的分类标题或尾注。初始空仓推送没有可合并的目标分支。

## 发布与清理

开发人员调用 `release.workflow`，同步选定远端的 `main` 或 `master`，对同一个源码提交执行检查。通过后，将该提交的标签和用户选定的 `test`、`beta` 或 `release` 渠道一起推送，复读本地和远端引用。Monorepo 默认按成员打标签，例如 `portal/v1.0.0-20261130`，渠道分支由所有成员共用。旧版生成的发布提交在原标签下保留。现有渠道包含其他独立提交时，先核对其历史。

检查发现需要改动源码时，从本次发布检查的远端主分支提交建立 `fixed` 分支。完成修复和验证后提交并直接运行 `push`，推送分支、创建 PR 并尝试自动合并，随后切回主分支并清理业务分支。若 PR 已自动合并，可直接从最新远端主分支重新运行发布；若因无权限等未自动合并，则交付 PR 链接并结束本次发布，待合并后从最新远端主分支重新运行发布。收到单独的打包要求时，按对应制品流程执行。

用户提出清理分支时调用 `git.cleanup`。Harness 从已选计划加载本 Skill 的 [Git 仓库驱动](./scripts/repository.mjs)。
