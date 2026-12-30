## Rust 代码结构检查

- 在有根 `Cargo.toml` 的 Workspace 中，把成员 crate 列入 `members`，第三方依赖和共享业务库统一登记在 `[workspace.dependencies]`。成员清单用 `<crate>.workspace = true` 引用，已有独立 Cargo 工作区沿用实际根清单。
- 构建时继承宿主全局 Cargo、Rustup 和 `sccache` 配置。辅助脚本和项目配置不得重定向构建目录。

- 手动复查时，在 Cargo 工作区根目录运行 `deslop-please --lang rust` 检查 Rust 代码结构。Harness `push` 会在推送前自动再查一遍，新增问题会阻断推送。沿用仅检查 Rust 的 0.1.x 版本时运行 `deslop-please`。按本轮范围附加 crate 或模块名可缩小检查范围。工具按需全局安装，命令为 `cargo install deslop-please`。安装后用 `deslop-please --help` 确认是否支持 `--lang`（0.1.x 不支持 `--version` 和 `--lang`），并核对 PATH 中解析到的可执行文件。 [deslop-please 上游说明](https://github.com/deterministic-machines/deslop-please)
- 接入时已有的结构问题可在同一目录运行 `deslop-please --update-allow deslop-allow.txt`（新版加 `--lang rust`）生成基线并提交。之后检查带上 `--allow deslop-allow.txt`，只拦截新增问题。修复存量问题后重新生成基线。
- 从职责和调用关系出发修复诊断成因，保持模块内部实现集中、对外接口精简。
  - `module-cycle` 和 `tangle` 先明确抽象层级和各模块职责，再调整依赖方向。
  - `field-leak` 和 `shallow-module` 先梳理字段或函数的用途和调用模式，再通过窄接口统一封装相关细节。
  - 用结构图向用户说明修改前和拟调整后的模块职责及依赖关系。
