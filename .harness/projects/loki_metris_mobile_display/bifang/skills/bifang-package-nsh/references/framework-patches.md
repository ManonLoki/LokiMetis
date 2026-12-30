# NSH 补丁试应用与回归

沿用[统一协议](../../bifang-workflow-stages/references/framework-patches.md)。版本及来源提交取当前能力包 runtime policy。补丁路径以官方仓库根为基准，组件写实际 crate 名。一个目标依赖多个 crate 时跨组件声明 dependsOn。

从 Harness 根对已选目标执行 `node scripts/harness.mjs patch check --capability nsh.package --target <目标> --request <成员根>/framework-patches.json --source <官方源码检出根>`。已有成员带上项目范围。试应用在临时 Git 索引和对象目录累积，不使用工作树的本地修改，不更改设备缓存。提交失配、已应用、上下文冲突和漏依赖均需先复核。

已登记补丁时，从打包 Skill 的 [try-patches.mjs](../try-patches.mjs) 导入 `withPatchedNsh`。在 `package:<目标>` 入口按 `BIFANG_PATCH_PLAN` 是否存在选择分支，未命中沿用原构建。

```js
await withPatchedNsh(officialCheckout, async (sourceCopy, target, tree) => {
  await buildUsingLocalSource({ sourceCopy, target, tree })
})
```

示意中的 `buildUsingLocalSource` 由项目实现。把编译实际依赖绑定到传入的临时源码，核实 runner 与依赖图，输出到 Harness 本次制品目录。构建失败须抛出错误。回调结束即回收临时源码，成功时助手写出回执。工具只导出 Git 已跟踪的文件，项目须自行确认外部资产或子模块的可用性。

含补丁目标由项目现有 `package:<目标>` 实施实际应用与回执写入。默认官方打包器不会代替项目给依赖打补丁。比较最终 runner 和 Cargo 依赖视图，确认编译的是预期副本。分别复测原始与打补丁的版本，按变更选择横向滚动锁定、多屏菜单定位、第二实例不消耗更新状态等用例。保留实测系统、命令、输入摘要和观察结果。
