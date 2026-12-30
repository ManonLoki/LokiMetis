# 数据库迁移证据检查

从 Harness 检出目录运行，把 `--root` 指向包含规则文件的仓库根。Monorepo 先确认成员，规则文件路径一律相对于 `--root`。

```sh
node scripts/harness.mjs migration check --root <规则所在仓库根> [--project <ID>] --request <证据JSON文件>
```

规则在 Workspace 根时，指定 `--project <ID>` 使用该成员锁定的 QA 版本。

请求须填写 `"schemaVersion": 2`。引用目标项目、运行记录或脱敏的证据编号及摘要。

| 字段 | 内容 |
| --- | --- |
| `target` | `instance`、`dialect`、实际 `version` 和待执行的 `migration`。实例标识须能唯一识别具体数据库。`target` 只接受这四个字段和可选的 `historyRequired`，把发布提交和迁移标识或摘要一起写进 `migration` 字符串，例如 `"a1b2c3d:V20261208_001__add_order_note"`，后续各处的 `migration` 须逐字相同。适用历史迁移记录时填写 `historyRequired: true`。 |
| `rules` | 写入已核实且适用于本次生产迁移的条款。出处用 `{file, line, text}`，其中 `file` 是仓库内相对路径，`line` 从 1 起，`text` 为该行完整原文。可用 `backup`、`rehearsal`、`dialect`、`isolation`、`authorization` 记录各自条款，每个键的值是单个出处对象，不是数组。同一条款可写进多个键。只写项目实际存在的条款，写了的条件未满足时 `blocking` 引用该条款。未写 `rules.backup` 时，备份缺失只在 `backup` 中报告，不阻断。授权总会检查，只读核对、演练和切换也总会检查，未写条款时 `blocking` 引用 Harness 的 SOP。 |
| `rules.version` | 有版本条款时填写 `{mode, source}`。条款明确要求与目标库版本一致时用 `exact`，条款要求按 SQL 核对兼容性时用 `compatible`。 |
| `rules.location` | 条款明确限定执行地点时填写 `{value, source}`，`value` 对应 `local` 或 `remote`。助手选定的演练地点写在候选项，作为可替换方案。 |
| `rules.rehearsalCases` | 可为明确要求执行的演练场景逐项记录规则出处，例如 `{repeat: {file, line, text}}`。有出处的场景须实测通过。 |
| `backup` | `{instance, pointInTime, recoverability}`。填写与生产目标匹配的实例、带时区的 ISO 8601 时间点，以及已核实的可恢复性证据引用。按引用的项目条款核对备份时效和恢复要求。 |
| `authorization` | `{instance, migration, reference, scope}`。填写有效生产执行授权及其出处。`scope` 是字符串数组，逐项列出服务、实例和网关配置的稳定标识，须包含 `cutover.scope` 的每一项。 |
| `candidates` | 按已知资源的核查顺序记录候选项。每项填写 `id`、`location`（`local` 或 `remote`）、`authorized`、`available`。后两项为布尔值。可用且获准使用的数据库副本还填写 `instance`、`dialect`、实际 `version` 和隔离证据 `isolation`。 |
| `candidates[].compatibility` | 版本不同时，记录 `{status, detail, migration, targetVersion, environmentVersion}`。用 `compatible`、`incompatible` 或 `unknown` 表示判断。`detail` 写明影响本次执行的实际 SQL、语法、扩展或配置及证据。已发现相关的兼容性问题时，即使版本相同也要记录。 |
| `candidates[].rehearsal` | 演练完成后填写 `{migration, reference, assertions, history?}`。`reference` 指向本次运行结果，`assertions` 列出通过的结构或数据断言，`history` 用字符串记录历史迁移核对结果或证据编号。`target.historyRequired` 为 `true`，或 `inspection.ledger.status` 为 `matched`、`known-difference` 时，`history` 必填。 |
| `inventoryComplete` | 已查完授权范围内的候选和替代路径才填写 `true`。已核实的备份可用于准备实际隔离副本，准备好后再登记该副本。 |

还需填写以下字段。

| 字段 | 内容 |
| --- | --- |
| `inspection` | 填写与 `target` 一致的 `instance`、`dialect`、`version`、`migration`。填写只读核查的 `reference`、关键配置证据 `configuration`、真实结构 `schema`、实际运行的 `migrator` 和 `mode`，以及空库与历史库是否走不同路径的证据 `paths`。给 `migrator` 填写可在部署和演练中比对的入口与制品身份。 |
| `inspection.ledger` | `reference` 指向核实的迁移台账或等效证据，含实际编号、名称及摘要。使用 `status` 区分 `matched`、`known-difference`、`empty`、`not-applicable`、`unknown-difference`、`partially-applied`。已知差异或无台账时在 `detail` 填写依据。没有台账（如只用 AutoMigrate）但库里已有数据时，用 `not-applicable` 并保持 `historyRequired: true`，由 `historical` 演练覆盖；`empty` 只用于确实没有历史数据的库。已知差异的 `differences` 逐项给出 `instance`、`recorded`、`expected` 和来源证据 `reference`，两个条目均写明字符串 `id`、`name`、`digest`。使用项目实际的摘要格式。未知差异与部分执行需要确认状态并恢复或补迁后重新取证。 |
| `candidates[].rehearsal` | 再填写与目标已核对的 `migrator`、`mode` 一致的实际演练入口和模式。用 `cases` 分别记录 `empty`、`historical`、`repeat`、`interruptedRetry`。每项为 `{status, reference, detail?}`，状态用 `pass`、`fail`、`pending`、`not-applicable`、`authorized-skip`。已知结果提供证据编号，不适用、已获授权跳过还需注明理由。已授权跳过的证据引用要覆盖本场景，规则要求执行时仍按该条款办理。合格副本的场景记录可合用，检查结果顶层的 `rehearsal.cases` 由各合格候选的 `cases` 汇总而来。 |
| `cutover` | `{instance, migration, scope, order, applicationRollback, recovery, restoreWrites}`。`scope` 是本次变更的服务、实例和网关配置标识组成的字符串数组，`order` 是迁移与切换步骤按实际顺序排列的字符串数组。两者写成对象或空数组都按缺失处理。用 `compatible` 或 `incompatible` 记录旧二进制与目标结构的兼容性，填写回退或恢复路径的 `recovery` 证据，以及 `restoreWrites` 如何处理备份时间点之后的写入或不适用原因。 |
| `postCutover` | 上线后填写 `{instance, migration, scope, migrator, mode, status, reference, before, after, assertions}`。状态为 `pass`、`fail` 或 `pending`。绑定实际执行范围、入口和模式，引用实际变更前后的结构及运行状态，被切换制品身份和关键数据、新旧应用读写的断言。 |

`target` 和 `rules` 必填，`rules` 可为空对象 `{}`。尚缺的证据字段可省略。检查器核对规则出处、身份绑定和证据状态。实际条款的适用性、SQL 行为、备份时效和证据真实性由操作者核验：检查器不会查证证据编号是否真实存在，`ready` 只表示记录齐全。禁止用 `TBD` 等占位编号凑出 `ready`，缺真实证据时保留缺口并如实报告。参考时保留实际命令、制品和可定位的运行记录，报告只放证据引用和摘要。

- `backup`、`rehearsal` 与 `authorization` 分别报告。没有合格候选时，盘点未完成为 `pending`，盘点已完成为 `blocked`。另列每种适用场景的证据和来源。存在经核实的失败场景时报告 `failed`。
- `production.status` 是执行前检查。命令退出码 0 只表示检查报告已生成，`hold` 时同样为 0，能否执行以 `production.status` 为准。若为 `hold`，按 `blocking` 的规则出处、适用阶段与最小补齐条件核查替代路径。项目入口负责生产操作，用独立的 `postCutover.status` 复核执行及上线结果。

证据齐全、`production.status` 为 `ready` 的最小示例如下。规则文件第 3 行为 `- 生产迁移前必须有 24 小时内的备份`。证据编号换成项目实际的运行记录。

```json
{
  "schemaVersion": 2,
  "target": { "instance": "prod-pg16-orders", "dialect": "postgres", "version": "16", "migration": "a1b2c3d:V20261208_001__add_order_note", "historyRequired": true },
  "rules": { "backup": { "file": "docs/db-rules.md", "line": 3, "text": "- 生产迁移前必须有 24 小时内的备份" } },
  "inspection": {
    "instance": "prod-pg16-orders", "dialect": "postgres", "version": "16", "migration": "a1b2c3d:V20261208_001__add_order_note",
    "reference": "INS-01", "configuration": "CFG-01", "schema": "SCH-01", "paths": "PATH-01",
    "migrator": "orders-server migrate@sha256:<制品摘要>", "mode": "up",
    "ledger": { "status": "matched", "reference": "LED-01" }
  },
  "backup": { "instance": "prod-pg16-orders", "pointInTime": "2026-12-08T01:00:00+08:00", "recoverability": "BK-01" },
  "candidates": [{
    "id": "replica-01", "location": "remote", "authorized": true, "available": true,
    "instance": "rehearsal-pg16-01", "dialect": "postgres", "version": "16.4", "isolation": "ISO-01",
    "compatibility": { "status": "compatible", "detail": "仅 ALTER TABLE ADD COLUMN NULL，无扩展依赖", "migration": "a1b2c3d:V20261208_001__add_order_note", "targetVersion": "16", "environmentVersion": "16.4" },
    "rehearsal": {
      "migration": "a1b2c3d:V20261208_001__add_order_note", "reference": "REH-01", "assertions": ["列 order_note 存在", "行数不变"], "history": "HIS-01",
      "migrator": "orders-server migrate@sha256:<制品摘要>", "mode": "up",
      "cases": { "empty": { "status": "pass", "reference": "REH-E" }, "historical": { "status": "pass", "reference": "REH-H" },
        "repeat": { "status": "pass", "reference": "REH-R" }, "interruptedRetry": { "status": "not-applicable", "reference": "REH-I", "detail": "单条 DDL，无回填" } }
    }
  }],
  "inventoryComplete": true,
  "cutover": { "instance": "prod-pg16-orders", "migration": "a1b2c3d:V20261208_001__add_order_note", "scope": ["svc-orders", "prod-pg16-orders", "gateway-orders"],
    "order": ["migrate", "switch-app"], "applicationRollback": "compatible", "recovery": "REC-01", "restoreWrites": "回退只切换应用版本，不恢复数据" },
  "authorization": { "instance": "prod-pg16-orders", "migration": "a1b2c3d:V20261208_001__add_order_note", "reference": "AUTH-01", "scope": ["svc-orders", "prod-pg16-orders", "gateway-orders"] }
}
```
