# 第三方框架补丁协议

只处理有实际补丁的目标。记录无补丁时的最小复现与影响，按组件判断是否可上游修复。维护者确认采用后，成员根的 `framework-patches.json` 声明同一框架仓库的补丁。每个条目相对该清单定位补丁，版本和来源由已选能力包提供。示意占位需替换。

```json
{
  "schemaVersion": 1,
  "patches": [{
    "id": "surface-01",
    "component": "surface",
    "file": "patches/01-surface.patch",
    "sourceRevision": "<完整提交>",
    "supportedVersions": ["1.2.0"],
    "targets": ["macos"],
    "sha256": "<补丁原始字节 SHA-256 小写十六进制>",
    "dependsOn": [],
    "reason": "跨屏后定位偏移",
    "verification": "跨不同缩放的屏幕打开并比较锚点",
    "retirementCondition": "原版能够通过相同的定位用例"
  }]
}
```

可选 `upstreamReference` 记录跟踪链接。版本精确枚举。依赖覆盖使用方的所有目标，按依赖优先、同级保持清单顺序。禁止重复编号、重复载荷、环、路径越界和符号链接。验证说明按文字处理，禁止作为命令执行。

从主仓运行 `node scripts/harness.mjs patch check --capability <打包能力> --target <目标> --request <清单>`。已有成员加 `--root <Workspace> --project <ID>` 选择锁定版本，并用该成员打包表单校验目标。`metadata-only` 仅确认清单。加 `--source <本地框架源码根>` 试应用，`trial-applied` 返回临时结果树摘要。`not-applicable` 表示该目标无选中项。只使用已支持协议的打包能力。

有相应补丁的构建从 `BIFANG_PATCH_MANIFEST` 读清单。`BIFANG_PATCH_PLAN` 指向本次私有目录中的计划 JSON，含下述回执字段。按 `patches` 顺序使用同目录的 `0.patch`、`1.patch` 等已校验的原始字节，应用时复核其摘要。项目打包脚本在独立源码副本中逐个应用，复核实际参与编译的来源，将实际清单原始摘要 `manifestSha256`、`sourceRevision`、`version`、`target` 和按实际顺序记录的 `patches` 数组（每项 `id`、`component`、`sha256`）写成一个 JSON 对象到 `BIFANG_PATCH_RECEIPT`。不可预填计划冒充执行。缺失或不匹配停止归档。归档 `frameworkPatches.status=reported` 仅代表已核对脚本报告。制品运行结果另取证。

升级时先在新版原始来源重测。问题消失时移除对应补丁及失效依赖，更新清单或在最后一项退役后移除清单。仍存在时重新确认来源、摘要、应用顺序与回归。受影响目标分别验收，不自动扩大平台范围。
