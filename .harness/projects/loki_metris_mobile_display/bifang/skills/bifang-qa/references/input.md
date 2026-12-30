# 可复核的输入与输出

## 输入批次

每份批次对应一个候选、成员、目标和模式。以 UTF-8 写普通文件。单个文件最多 16 MiB。规划、执行、归档分别保留独立记录。先从发布清单和进程读出真实摘要，再由采集端记录。不要从计划复制摘要冒充现场确认。工具可比较字段和文件摘要，无法证明记录来源可信或计划完整。

- `plan.json` 在测试前冻结。执行期间改动任何一个字节都需要新摘要。追加范围时另建批次，保留原批次和原因。将预期依据和不应发生的变化写进 expected。
- `attempts.jsonl` 每行一条索引。没有尝试时提供空文件，计划中相应实例受阻。
- `receipts/<编号>.json` 每次尝试独立文件，不经链接。文件名仅限 ASCII 字母、数字、点、下划线、连字符，首字符不能是点。所有摘要均为原始文件字节的 SHA-256 小写十六进制。注意编辑器换行、BOM 和格式化。
- 项目、批次、目标、成员、渠道、实例、尝试、业务对象、环境、层级、断言键均使用 1–120 位 ASCII 代号，以字母或数字开头，后续可带点、下划线、连字符。代号会进入报告。禁止使用人名、手机号、真实账号、秘密、绝对路径等。截图与原始日志留在测试机，回传用代号和必要摘要。

### 计划示意

下例中的中文摘要占位必须由采集端替换。先核对完整交付矩阵。只有实际确认适用范围时，才能用现场结果提出发布建议。

```json
{
  "schemaVersion": 1, "project": "demo", "batch": "build42", "member": "web",
  "target": "win-edge", "channel": "test", "source": "live", "mode": "focus",
  "artifactSha256": "替换成候选摘要",
  "cases": [{
    "id": "ADD-T01", "subject": "T01", "environment": "isolated", "layer": "host",
    "steps": "在隔离租户中新增一条，另开会话核对记录和权限。",
    "expected": "按需求 R1 仅生效一次，其他租户数据不变。",
    "kind": "assertions", "rule": {"keys":["readback","isolated"]}, "required": true
  }]
}
```

source 取 live（本轮执行）、fixture（合成）、replay（历史回放）。回放可加 originSha256 标明原回执。每项默认必测，可指定 parent 关联同一计划的父实例。父实例也需要自己的观察，汇总另见 groups。租户、数据库、平台等不同范围独立分配实例 ID，不能以一个总开关覆盖十个对象。

### 索引与回执示意

```json
{"caseId":"ADD-T01","attemptId":"try1","file":"receipts/try1.json","sha256":"替换成回执摘要"}
```

```json
{
  "project":"demo","batch":"build42","member":"web","target":"win-edge","channel":"test",
  "caseId":"ADD-T01","attemptId":"try1","subject":"T01","environment":"isolated","layer":"host",
  "planSha256":"替换成计划摘要","runtimeSha256":"替换成现场读取的候选摘要",
  "observedAt":"2026-12-13T03:41:02Z","proof":"raw","complete":true,"exitCode":0,
  "counts":{"discovered":1,"executed":1,"skipped":0,"failed":0},
  "facts":{"readback":true,"isolated":true}
}
```

- attemptId 在批次内唯一。保留所有尝试。可加 previousAttemptId 关联本实例的前次尝试，前后均须提供严格递增的 UTC observedAt。禁止靠文件排序选择胜者。同候选的有效失败一直保留。已明确受阻的尝试可以用同范围完整复测补齐。
- proof 为 raw 表示含可复核的逐项观察，摘要用 summary。counts 记录当前实例实际发现、执行、跳过和失败数，发现数等于执行加跳过。完整执行中 failed 大于零代表执行器已确认断言失败。只发生进程异常或超时时用原退出码和 complete 记录，不伪造断言。status 可省略，若填则限 passed、blocked、failed。顶层状态本身无法证明业务正确。
- 所有计划规则由适用的业务契约预先确定。观察由采集端产生。布尔值用 JSON true/false。缺关键观察会受阻。仅在测试机完成原件核对并留存可追溯凭证时采信本机结论。

## 可用规则

| kind 与 rule | facts 的必要含义 |
|---|---|
| contrast · state、minRatio | 指定状态的均匀 sRGB 底色与文字。`facts` 示例为 `{"state":"hover","surface":"solid-srgb","background":"#ffffff","overlays":[{"color":"#000000","opacity":0.04}],"foreground":"#737373","textOpacity":1}`。按绘制顺序从底向上合成后计算相对亮度比。遮罩为空时传 `[]`，透明度为 0 到 1，阈值为 1 到 21。非均匀底色、组透明、状态不符或缺数据另取实际渲染证据。 |
| assertions · keys 数组 | 每个键对应一条独立、可复核的布尔观察。可用于已有项目断言 |
| write · mode 为 retry、restartRetry | before 为首次已提交且回执丢失时的选定记录指纹数组，after 为同一意图重试后的指纹数组。uiCount 为独立会话数量。sameIntent、committedBeforeDrop、responseLost、retried 均为真。重启后重试还要 restartedBeforeRetry |
| write · conflict / independent | 同样记录 before、after、uiCount。冲突要求 sameIntent、changedPayload、rejected。独立新建要求 newIntent，rule.count 默认 1，before 取独立操作前的同名记录。指纹包含稳定身份及关键内容 |
| backup · empty | initialCount 为 0，feedback 为 empty 或 success，fileWritten、queued 分别表示落文件和排入恢复。可加 importRejected |
| backup · export / import | 导出对比 source 与 archive 文档指纹数组。可用 requireEnvelope 要求 envelopeMatches。导入比对 archiveHash、requestHash、accepted 和重启前 before、pending 两组内容 |
| backup · restore / snapshot | 对比 exported、changed、restored，验证 restarted、requestCleared，默认核对 snapshot。若快照另测，设 requireSnapshot 为 false 并另列 snapshot 项对比 changed、snapshot。requireVisible 和 requireByteExact 可要求 visibleMatches、byteExact |
| ui | 记录 visible。rule 指定 text 与 locale、enabled 或 expanded，facts 返回对应实测值，验证展开还要 attempted。文案、控件动作与落库分项 |
| fault | rule.stage 指定触发点，可指定 target。观察同名字段与 before、after 指纹数组，限预期故障前后数据一致的场景 |
| capacity | 计划 minInFlight、minSeconds、maxP95Ms、maxErrorRate（0 到 1）。观察 peakInFlight、seconds、requests、errors、p95Ms。峰值不能证明持续并发 |

文档指纹按相同顺序逐项比较。仅在明确接受本机对账时，可在 export、import、snapshot 的 rule 逐项启用 allowDriverReadback。此时分别需要 archiveHash、bytes、archiveMatchesSource，或 unchangedBeforeRestart，或 snapshotCount、snapshotHash、containsChanges。其证据强度和未独立重算的部分须写入人工说明。

现场的 archiveHash、requestHash、snapshotHash 均须提供小写 SHA-256。仅 replay 可用 H1、H2 等脱敏代号保留同份回执内的相等关系。countsOrigin 在现场可省略或填 runner，示范批次用 offline-observation。完整执行中即使退出码非零，也保留已被业务观察证实的失败。身份错绑、原件缺失、摘要不符或执行状态矛盾时需人工核查，不能用另一条通过记录掩盖。

## 输出解读

每个目标分别看 results、groups、warnings 和 open。退出码 1 优先于 2，0 仅代表所列范围通过。release 要求 live、release 渠道和至少一项通过的必测 artifact 或 host 检查。选测遗留需人工判断。未登记的整端、未采集的事实及人为造假不能靠摘要自动发现。

- decision.json 保存机器可读结果及每项尝试、证据号、索引摘要和原因。decision.md 便于人审。
- return.md 只含摘要与定位信息，不能作为下一轮执行证据。发送前检查别名和摘要是否允许披露。
- 若退出码为 3，先修正输入、权限或工具错误。失败输出目录留作诊断，重跑请换新目录。
