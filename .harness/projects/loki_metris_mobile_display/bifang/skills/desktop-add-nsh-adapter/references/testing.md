# NSH 定向测试

模板的开发、构建和测试脚本继承宿主全局 Cargo 配置，按实际构建工作目录核对有效的共享输出目录，并将核验后的 `CARGO_TARGET_DIR` 传给 NSH CLI 和生成的 Rust runner。NSH 0.11.1 的 runner 构建在缺少该环境变量时回退到应用的 `target/`，即使 Cargo 用户配置已有 `build.target-dir`。`npm run dev` 使用当前系统已选的 desktop 或 TUI。只有移动或 Web 时显式选择 `dev:ios`、`dev:android` 或 `dev:web`。iOS 模拟器可传 `npm run dev:ios -- --device <名称或UDID>`。`npm run nsh:check` 检查 Rust/TSX 类型，`npm run nsh:build` 编译资源与字节码。自动化诊断使用 `npm run --silent nsh:check -- --format json`，按 `code`、`file`、`line`、`column` 定位诊断。除 `nsh-warning` 外也要处理 `nsh-unknown-key` 和 `nsh-invalid-value`，保留原始代码。

受管测试入口在启动前拒绝无选择器、无效或零命中选择器。Rust 传成员范围内的包和精确用例，NSH 传具体文件及必要 filter。共享业务库的测试在 Workspace 根用 `cargo test -p <id>_domain --lib <精确用例名> -- --exact` 运行，核对命中数。

```text
npm test -- --rust-package <包含用例的成员包名> --rust-test <实际查询到的精确用例名>
npm run nsh:test -- --test <project-id>_nsh/App.test.tsx
npm run nsh:test -- --test <project-id>_nsh/App.platform.test.tsx
npm run nsh:test:macos -- --test <project-id>_nsh/App.platform.test.tsx --nsh-filter "official desktop window opens and closes through WindowRef"
npm run nsh:test:tui -- --test <project-id>_nsh/App.test.tsx
```

生成的 `App.platform.test.tsx` 含模拟移动平台、读取应用退出状态和注入 URL Scheme 的 headless 用例。应用有这个文件时，使用不带宿主目标的 `nsh:test` 执行全文件。原生桌面测试通过 `--nsh-filter` 选取实际支持宿主运行的用例。

在应用目录运行官方 `nsh test --changed[=<基准提交>]`，只跑受 Git 变化影响的测试文件，含已暂存、未暂存和未跟踪文件。省略基准时对比 `HEAD`，工作区干净时改为对比与 `origin/main` 的共同祖先。共用配置、清单、Rust 源码变更或删除非测试文件会触发全量。`--reporter json` 输出结构化结果，与 `--trace` 互斥。这些是官方 CLI 参数，受管 `nsh:test` 仍按上述精确选择器运行。

官方 `nsh test <目录>` 会发现 TSX 测试并可能先运行 Rust 测试，不能把目录当精确文件。开发只运行本次受影响测试；全量仍须当次人类明确授权，显式传 `--scope full --human-authorization <来源>`。平台模拟只证明模拟交互，原生运行、安装、签名与候选 E2E 各自取证。

在生成项目中，测试脚本与工具链入口随适配器写入。既有应用沿用其项目脚本，按实际测试文件和目标执行。

既有项目直接编译生成的 runner 时，将 TSX 入口实际导入的原生模块与各目标的 Cargo feature 对照，尤其检查使用 `--no-default-features` 的路径。例如导入 `nsh/base/plot` 时确认实际 runner 含 `plot`。给编译参数加入回归，并依照 [目标验证](../../desktop-test-nsh-initialization-e2e/SKILL.md) 在适用的运行变更中正常启动最终制品，观察页面挂载及已启用的窗口或托盘行为。缺少注册模块时优先查看启动日志。若命令行诊断开关在引擎启动前退出，它只证明开关自身的执行。

已有项目启用后台登录启动和单实例时，按实际安装包验证后台重复启动保持隐藏，正常前台再次启动恢复并聚焦窗口。更换可执行文件名时固定原安装标识和数据归属，只迁移本安装拥有的快捷方式和登录项并保留原参数，在真实宿主验证新装、原位升级和卸载。项目保留原生补丁时，见 `nsh.package` 的 [NSH 补丁试应用与回归](../../bifang-package-nsh/references/framework-patches.md)。
