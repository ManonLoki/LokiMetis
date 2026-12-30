---
name: bifang-git-cleanup
description: 当用户要求清理分支时，检查开发分支是否已完整合入所选远端的 main/master，并按预览删除符合条件的本地及远端分支。
---

# 清理已合并分支

从项目或 Workspace 根运行 `node scripts/harness.mjs branch clean --root <根目录> [--project <成员>] --remote <远端>`。Monorepo 的分支由整个 Workspace 共用。

核对 `base`、`baseHead`、`candidates` 中的本地及远端提交，以及 `skipped` 中的保留原因。用户提出清理后，使用本次预览的 `--apply <sha256>` 执行并报告实际删除的分支。远端为每个分支核对预期提交，本地删除也比较提交，状态变化时重新预览。

主分支、发布渠道、任一工作树已检出的分支、本地与远端同名但提交不同的分支均保留。Git 提交历史可直接证明合入。对于 squash 或 rebase 合并，GitHub 或已配置的 PR CLI 还可提供同仓库、同源与目标分支、源提交完全相同的已合并 PR，且合并结果必须可从远端主分支到达。缺少证据时保留分支。
