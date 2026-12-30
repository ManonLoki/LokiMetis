---
name: desktop-test-nsh-initialization-e2e
description: 按已选平台验证 NSH Mixed 工程，执行非空 Rust 和 NSH 回归并在目标宿主观察真实行为。
---

# NSH 目标验证

从 Cargo、实际应用和 [运行时合同](../desktop-add-nsh-adapter/references/runtime-and-capabilities.md) 确认项目版本、目标和可执行入口。先确认 Rust 用例所在的包。新建 Workspace 的示例用例在 `framework/<id>_domain`，从 Workspace 根运行 `cargo test -p <id>_domain --lib tests::reports_that_product_definition_is_required -- --exact`，核对命中一条。独立工程若用例在 `<id>_core`，从项目根运行 `npm test -- --rust-package <id>_core --rust-test tests::reports_that_product_definition_is_required`。

从 NSH 成员或独立项目根执行以下检查。

```text
npm run nsh:check
npm run nsh:build
npm run nsh:test -- --test <id>_nsh/App.test.tsx
npm run nsh:test -- --test <id>_nsh/App.platform.test.tsx
```

NSH 0.11 的调试构建会报告组件体或 effect 中的信号写入。先检查应用代码中的派生状态和事件写入，再用最小控件用例区分来源。记录复现条件，继续验证选中状态、键盘焦点与语言持久化。[响应式诊断](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/reactivity.md)

测试文件以实际生成或维护的文件为准。JSON 诊断、选择器和官方测试参数见 [NSH 定向测试](../desktop-add-nsh-adapter/references/testing.md)。`nsh:build` 另查打包器对文本、资源与权限的诊断。测试输入法与键盘焦点时，`app.type`、`app.clear` 和 `app.submit` 保持原输入方式。需要键盘模式时发送真实按键步骤，如 `app.keyboard.press("enter")`。可用 `app.layoutTree()` 排查层级和尺寸。macOS 滚动区的 `app.layout()` 返回视觉变换前的布局坐标。桌面用当前宿主核对多窗口、打开和关闭、再次启动及已选托盘/深链。TUI 用专属测试和 `dev:tui` 在真实终端核对键盘与退出。移动在真实运行的模拟器或设备验导航和安全区，Web 在浏览器验实际页面。需要验安装或 URL 系统关联时，使用对应 `nsh.package` 产物。结束时还原验证改动的偏好或注册，记录真实运行环境、命令和观察结果。
