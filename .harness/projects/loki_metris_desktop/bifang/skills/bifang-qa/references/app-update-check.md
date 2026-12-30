# 应用更新证据检查

适用规则及阶段见 [应用更新与整包升级](../../../WORKFLOWS.md#应用更新与整包升级)。用对应宿主、更新服务及管理端 Skill 运行本轮入口，填写实测证据后从 Harness 根目录执行以下命令。

```sh
node scripts/harness.mjs app-update check --root <规则所在仓库根> [--project <ID>] --request <证据JSON文件路径>
```

规则在 Workspace 根时，指定 `--project <ID>` 使用该成员锁定的 QA 版本。规则文件路径仍相对于 `--root`。

按下表填写请求字段。

| 字段 | 内容 |
| --- | --- |
| `target` | `project`、`environment`、`channel`、`release`（版本或发布标识）、`distribution`（分发范围）和可用时的 `artifactSha256`（64 位小写十六进制）。`publish` 必须填摘要，多个制品逐个制品各提交一次请求。 |
| `operation` | 本次请求所处阶段：`review` 复核、`rehearsal` 演练阶段、`publish` 复核正式发布前的条件和授权。它与 `checks[].kind` 的 `isolated-rehearsal`（单项证据类型）是两回事。 |
| `checks[]` | 每项提供唯一 `id`、适用阶段 `phase`（自由文字，建议用 `plan`、`build`、`deploy`、`acceptance`、`publish`）、结果类型 `kind`、`status` 和 `summary`。每项强制条件带 `requirement`，填写项目内规则的 `file`（相对仓库根）、`line` 和单行原文 `text`。 |
| `publicationAuthorization` | 仅 `publish` 需要，其他操作可省略。授权记录的 `project`、`environment`、`channel`、`release`、`distribution`、`artifactSha256` 须与 `target` 逐字段完全相同，再加证据编号 `reference`。任一字段不同都按缺少授权处理。 |

`kind` 可用 `report`（报告）、`command`（命令）、`health`（健康检查）、`automated-test`（自动化测试）、`isolated-rehearsal`（隔离演练）、`service-delivery`（服务端下发）、`client-staging`（客户端暂存）或 `device-activation`（设备激活）。同一制品的各类证据分别填写。用证据编号指向实际环境、时间、运行结果、制品摘要及适用的公开指纹。

按首发整包确定验收范围，用同一制品摘要关联以下证据。只填适用的交付方式，单独记录尚未验证的步骤。

| 证据 | 验证要点 |
| --- | --- |
| `service-delivery` | 从目标客户端发起真实查询，记录应用、渠道、平台、架构、运行时与能力。对照范围内外、同版本不同能力、无更新和配置故障。确认草稿不可见、强更目标可用、撤回后停止投放。 |
| `client-staging` | 记录安装的宿主与正在运行的构建。检查清单与下载内容一致，拒绝错误目标、篡改、非递增构建。验证手动与自动检查并发、网络中断、重试和重复暂存。 |
| `device-activation` | 验证普通升级可稍后处理，强更在授权返回、重试和撤回后行为正确。整包安装后重新启动并确认版本，OTA 完整退出后冷启动核对运行构建，并验证试运行失败恢复。 |

请求模拟、界面测试、后台切换或安装器启动都不能证明设备激活。服务端撤回与设备已暂存或已激活的内容分别检查。

本地存储的首次上传证据包含目录原始状态、实际请求和最终文件。 [上传文件的存储目录](../../../WORKFLOWS.md#上传文件的存储目录)

- `passed` 和 `failed` 均附证据编号 `reference`。
- `failed` 和 `pending` 填写继续所需的最小条件 `minimum`。
- 无适用条件时用 `not-applicable` 并说明范围。已获授权跳过时用 `authorized-skip` 并填写 `skipAuthorization`。检查会保留规则列明的强制条件。

命令返回 `gate`、授权状态和证据明细。退出码表示证据记录能否读入和复核，`gate.scope: "submitted-checks"` 表示检查的范围是提交的条件和授权。执行角色逐项对照 SOP 和本次项目规则补齐适用证据，再用项目的真实入口验证制品和执行发布。将安装包签名、公证、回执及 OTA 信任分别填写，缺少可选签名或回执时附实测处理结果。

**签名默认不是门禁。** 安装包未签名、未公证或缺构建回执时，照常上传、发布和下载，在 `checks` 中如实记录签名状态（例如 `kind: "command"`、`status: "not-applicable"`，并在 `summary` 写明“未签名”）。只有项目规则或分发平台（应用商店、企业策略、所选更新协议的包签名等）确实要求签名时，才给该项加 `requirement`，此时签名未通过会阻断。没有 `requirement` 的检查项无论状态如何都不阻断。
