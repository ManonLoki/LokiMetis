# Workspace

从 [项目目录清单](workspace.json) 找到子项目、用途和技术栈。各成员共用本文件的通用规则，并按路径读取适用于当前任务的项目专属规则。进入成员后按需查阅其受管 Skill 和项目策略。

编码和复查使用开发人员角色随受管层分发的 Ponytail 指引，按当前任务范围完成改动并记录项目要求的验证。

用 Harness 的 `scope --root <Workspace> --project <ID>` 确认本轮成员，可重复 `--project`。用 `load --role <角色> --root <Workspace> --project <ID> --task <业务描述>` 加载成员能力和任务指南。业务页面由 `designer` 按任务设计原型，`tester` 复用同一组用例，通过 `qa.verify` 交回实测证据和缺口。集中存放成员状态时，从 `.harness/projects/<ID>/bifang/SKILLS.md` 读取能力，阶段配置在同一成员状态目录。

从此目录运行 `pnpm run projects` 列出项目，运行 `pnpm run dev <项目 ID> [开发入口]` 启动，运行 `pnpm run debug <项目 ID> [开发入口]` 启用调试输出。运行 `pnpm run test <项目 ID>` 执行单元测试。

已有两个独立 Cargo 工作区继续使用各自的根清单。共享业务库及其测试放在 [framework/](framework/)。应用从各自的依赖清单用相对路径引用同一 Workspace 的库。

接口数据（请求与响应体、查询参数、事件与消息载荷等跨端或对外数据）中的键名（对象字段名与查询参数名）统一使用 camelCase，禁止使用下划线（snake_case）形式，值保持原样不做转换；错误码统一用 `.` 分隔层级（如 `auth.token.expired`），不使用下划线；数据库列名等内部命名不同时在序列化层映射。

多个子项目共用的资源放在 Workspace 根 `assets/`。允许提交到 Git 的 key 文件可放在根 `keys/`，例如公开的验签公钥。服务端打包时要随二进制交付的公钥，另放在该服务成员的 `update-verification/` 并用 `update-verification.json` 声明。私钥和访问令牌等敏感凭据保存在仓库之外。两个目录按需创建。

Git 从 Workspace 根操作，版本、打包和发布选择对应子项目。

收到新需求、修复或重构任务时，用 Harness `branch start` 从远端主分支创建对应分支，同时将本地主分支与远端对齐。每轮改动源码前，用 `branch sync --root <Workspace>` 获取远端最新 `main` 或 `master` 并合入当前分支，接续已有分支时也须执行。多个成员共用一次同步。用户说「提交」时，提交本轮变更或沿用已有提交，再直接用 `push` 同步主分支、执行检查、推送工作分支、创建或更新 PR 并尝试自动合并。提交仅通过 Harness `push` 创建或更新可供评审的 PR。禁止用 Agent 工具或包装器绕过门禁创建草稿。遇到已有草稿 PR 或无法确认状态时，停止推送，保留原 PR 和工作分支。创建或更新后复核状态，通过后才继续合并与清理。PR 的创建与合并不经过 GitHub Actions 或其他 CI/CD。检查全部由 `push` 在本机执行，通过后立即直接合并。「自动合并」指由 `push` 发起的这次直接合并。不为 PR 新增工作流，不触发或等待远端检查，禁止使用 `gh pr merge --auto`。仓库规则强制要求远端检查时，禁止用 `--admin` 绕过，保留 PR 并报告实际状态，由仓库管理员调整规则后再重跑合并。`push` 无需 `--apply`，发现远端主分支前进时自动重新同步并运行门禁。遇到文件合并冲突时，通过 `git status --short` 和 `git diff --cc` 定位，核对共同版本和双方改动。按明确的业务意图解决后，用 `git add -- <已解决路径>` 和 `git merge --continue` 完成合并，再直接重跑同一个 `push`，沿用原分支和已有 PR。只有无法确定业务取舍时才保留现场并请求确认。`refs-verified` 仅确认推送的引用，交付时核对 `pullRequest`、`merge` 和 `cleanup`。只有 `merge.status` 为 `merged` 才能报告已合并。非空远端跳过创建 PR 时保留本地和远端工作分支。PR 已建且等待合并或受仓库规则限制时保留远端工作分支。提交前遵循所选成员的代码结构检查要求，`push` 会在推送前复查。明确要求「仅本地提交」时，完成本地提交后结束。用户要求清理时用 `branch clean`。

源码发布以最新远端 `main` 或 `master` 为准，检查通过后将其提交同步到用户指定的 `test`、`beta` 或 `release` 分支及标签，复核本地、远端引用。发布时一次确认 E2E 和语义审查，本次所选成员共用启用设置。检查发现需改动源码时，从最新远端主分支建 `fixed` 分支（同时对齐本地主分支），并在改动前同步发布所用主线。修复、验证并提交后直接用 `push` 推送、创建 PR 并尝试自动合并，随后切回主分支并清理业务分支。PR 已自动合并时可直接重新运行发布；未自动合并时交付 PR 后结束本次发布，用户合并后重新运行发布。

Workspace 构建先用 `form package --root <Workspace>` 确定成员，已指定本地提交时带上 `--commit <SHA> --stage release`。沿用用户点名的成员或明确选择的「全部」。范围未定时只展示无默认项的成员多选题，收到答复后按选定顺序逐成员读取表单。仅复用已明确关联到当前成员的目标。适用目标有多个时只展示该成员的 `targets` 多选题，收到答复再处理下一成员。唯一适用目标直接采用，缺少适用目标时报告受阻成员。

仅在用户明确要求打包时，从已发布标签按每个选定目标分别预览 `build --root <Workspace> --project <ID> --tag <标签> --stage <阶段> --capability <能力 ID> --target <目标 ID>`，凭摘要执行 `--apply`。用户指定本地提交时，用 `build --root <Workspace> --project <ID> --commit <SHA> --stage release --local <打包能力 ID> --target <目标 ID>` 预览单次单目标。批量用 `--request <批量 JSON>`，每个成员、能力与目标的组合单独填写一项，共用同一提交和阶段。从成员打包表单的 `localBuilds` 读取已启用的本机开发构建能力，用 `--local <能力 ID>` 从当前工作树构建。Harness 将制品收集至根目录 `release/artifacts/`，路径和清单见返回的 `artifacts` 与 `manifest`。

Plan、ADR 和 ChangeLog 用 Harness `record` 按事项和项目范围新增。单成员记录按成员 ID 归档，跨成员记录位于同类型的 `_shared/`。发布标签保留此前随源码合入的记录。并行补充或修订时，在各自分支创建记录，用 `refs` 引用已有记录，可用 `author` 署名。PR 描述可链接本次记录与验证。

同 Workspace 共用服务端地址（`dev`/`test`/`beta`/`release`）记录在 `workspace.json` 的 `backend.baseUrls`，只需配置一次，新增端默认直接沿用；更新或同步阶段地址用 Harness `backend --root <Workspace> --stage <阶段> --url <地址> --apply`。

用户指定在此 Workspace 创建项目时，读取 Harness 的 `form add --workspace-members --root <Workspace>`，复用已确认的名称和保存位置，继续询问负责人。基础信息收齐后用 `--phase capabilities` 展示开发能力。QA 随成员默认加载，无需询问。收齐所选端的详细表单和 Logo 后，以「创建项目」展示确认信息及实际目录。用户确认后，沿用 `add --workspace-members` 校验返回的 `workspace` 绝对路径及其余参数，再加 `--apply`，将各端直接登记为 Workspace 根下的成员。在外部创建项目用 `form create --workspace-members`。步骤见 [Workspace 创建与追加](https://github.com/BFTools3666/bifang-harness/blob/main/README.md#workspace-创建与追加)。

## Rust 代码结构检查

- 在有根 `Cargo.toml` 的 Workspace 中，把成员 crate 列入 `members`，第三方依赖和共享业务库统一登记在 `[workspace.dependencies]`。成员清单用 `<crate>.workspace = true` 引用，已有独立 Cargo 工作区沿用实际根清单。
- 构建时继承宿主全局 Cargo、Rustup 和 `sccache` 配置。辅助脚本和项目配置不得重定向构建目录。

- 手动复查时，在 Cargo 工作区根目录运行 `deslop-please --lang rust` 检查 Rust 代码结构。Harness `push` 会在推送前自动再查一遍，新增问题会阻断推送。沿用仅检查 Rust 的 0.1.x 版本时运行 `deslop-please`。按本轮范围附加 crate 或模块名可缩小检查范围。工具按需全局安装，命令为 `cargo install deslop-please`。安装后用 `deslop-please --help` 确认是否支持 `--lang`（0.1.x 不支持 `--version` 和 `--lang`），并核对 PATH 中解析到的可执行文件。 [deslop-please 上游说明](https://github.com/deterministic-machines/deslop-please)
- 接入时已有的结构问题可在同一目录运行 `deslop-please --update-allow deslop-allow.txt`（新版加 `--lang rust`）生成基线并提交。之后检查带上 `--allow deslop-allow.txt`，只拦截新增问题。修复存量问题后重新生成基线。
- 从职责和调用关系出发修复诊断成因，保持模块内部实现集中、对外接口精简。
  - `module-cycle` 和 `tangle` 先明确抽象层级和各模块职责，再调整依赖方向。
  - `field-leak` 和 `shallow-module` 先梳理字段或函数的用途和调用模式，再通过窄接口统一封装相关细节。
  - 用结构图向用户说明修改前和拟调整后的模块职责及依赖关系。

## Rust 本地提交检查

- 在下游仓库执行 `git commit` 时，只有暂存区包含 `.rs` 或 `Cargo.toml` 变更才会触发 `pre-commit`。钩子用 `deslop-please` 检查暂存快照中的 Cargo 工作区，包含共享库。未暂存的修改不参与检查。
- 仓库已有 `deslop-allow.txt` 时按暂存的基线过滤存量诊断，新增问题阻断提交。检查不会自动扩充基线。缺少工具或检查失败时，解决后重新提交。
- 新克隆或旧项目用新版 Harness 的 `branch sync` 补装本地钩子。Harness `push` 在单元测试通过后独立复查。

## Rust 数据库与 TLS

- 服务端和客户端（含本地 SQLite）统一用 SeaORM 的 Entity 模式访问关系型数据库，用 `ActiveModel` 写入，用 SeaQuery（`sea_orm::sea_query`）构造查询。仅当复杂查询难以表达，或实测确认需要性能优化时，才考虑直接使用 SQLx。写明原因，绑定参数并保持原有事务边界。
- 服务端和客户端的 TLS 统一使用 Rustls。按实际启用的 Cargo 特性检查依赖树，保留证书链及主机名校验，禁止回退到明文或其他 TLS 后端。

<!-- bifang:workspace-agent-rules -->
## 项目专属 Agent 规则

通用规则适用于整个 Workspace。下列规则各自适用于列出的目录及其子目录，相对路径按原文件所在目录解释，随共享库迁移的路径对应到库的新位置。

<!-- bifang:project-agent-rules:3fdf18cce630b07d7b5096a786c05a2eab3161553b00502f0d5296623de688c1 -->
### 适用目录
- 目录 `loki-metris-mobile-display`，来源 `loki-metris-mobile-display/AGENTS.md`

# Rust 结构检查

修改 Rust 模块边界、跨模块依赖或公开接口后，从展示端 Cargo 工作区根目录运行 `deslop-please` 并检查报告。它按当前 Cargo 目标和特性扫描工作区。需要核对其他平台时，使用 `--target <triple>`。

首次安装时，使用当前 Rust 工具链的 Rust Analyzer，并通过 Cargo 全局安装固定版本的检查器。

```sh
rustup component add rust-analyzer
cargo install --locked --version 0.1.6 deslop-please
```

- 遇到 `module-cycle` 或 `tangle`，先确认模块的职责和依赖方向，再调整边界。
- 遇到 `field-leak` 或 `shallow-module`，检查调用方的需求，用少量面向调用方的操作封装状态和实现。
- 涉及多个模块的结构调整时，用简图说明当前与拟议的依赖关系。

[deslop-please 上游文档](https://github.com/deterministic-machines/deslop-please)
<!-- /bifang:project-agent-rules:3fdf18cce630b07d7b5096a786c05a2eab3161553b00502f0d5296623de688c1 -->

<!-- bifang:project-agent-rules:becea49dcc7b9778df670d51a4cfde7a236db722233c552940743416fc926c7c -->
### 适用目录
- 目录 `loki-metris-desktop`，来源 `loki-metris-desktop/AGENTS.md`

## 诡秘神谕桌面端

LokiMetris 由 ManonLoki 维护，是面向 Windows、macOS 和 Linux 的 NSH 原生桌面应用。仅维护本产品，不从中派生新项目。以下产品路径相对于 `loki-metris-desktop/`。

### 启动与能力地图

- 先读 `docs/AGENT_POLICY.md` 的已确认设置和字段语义。写入前从 Workspace 根核对 Git 顶层、分支和当前改动，保护已有工作。不得在成员内重新初始化 Git、安装第二套 Skills 或创建本地阶段配置。
- 成员 ID 为 `loki_metris_desktop`。从 Workspace 根的 [.harness/projects/loki_metris_desktop/bifang/SKILLS.md](.harness/projects/loki_metris_desktop/bifang/SKILLS.md) 选择角色和能力。按任务读取对应指引和精确引用，使用 `workflow.workspace`、`workflow.stages`、`workflow.records`、`git.commits`、`git.release`、`git.cleanup` 与 `qa.verify`。分支、提交、版本、发布和打包执行 Workspace 共用规则。
- `superpowers`、自动创建用户可见 Task、并行写入工作树均按原策略关闭。未声明的 `task_worktrees` 不推断默认值，不自动创建工作树。内部协作不占用户 Task 编号。仅在明确要求调整持久策略时修改，保留原确认事实并记录决策。

### 约束地图

| 任务 | 依据 |
| --- | --- |
| 产品与需求 | `docs/PRODUCT.md`、`docs/ARCHITECTURE.md`。跨端协议见 Workspace 的 `framework/loki_metris_pairing/docs/`，新记录按 Workspace 规则归档 |
| 开发、测试、依赖与边界 | `docs/ENGINEERING_RULES.md`、`docs/TECHNOLOGY.md`、`rust.core`、`rust.best-practices`、`rust.dependency-review` |
| 原生界面、资源与兼容性 | `docs/GUI_APP_PROFILE.md`、`DESIGN.md`、`docs/GUI_ENGINEERING.md`。保留两份完整许可证和既有设计标准，产品偏离记录到 profile 或 ADR |
| 版本与候选 | 成员 `Cargo.toml`、`nsh.json`、`release-notes.json`、`docs/RELEASE.md`。以本次 Harness 表单和已启用能力为准 |
| 维护记录 | 成员产品文档保留原有事件触发条件。范围外问题记录到 `docs/TECH_DEBT.md`，只在发生独立事件时新建记录 |

### 实施与复核

- 业务规则、权威状态、工作流和值域约束归 core。GUI 负责原生机制、展示、交互与映射。优先使用标准库和已声明依赖，新增依赖或引入文件、进程、开机自启等副作用前核对授权和现有边界。
- 日常只运行相关非空回归。工程脚本从根 `tools/desktop/` 复用，开发与测试通过 Workspace 调度。纯文档改动只检查解析、链接和完整性。不自动执行全仓构建、冒烟、E2E、打包、发布或人工验收。
- 保留隐私、凭据、生产、身份、签名和渠道门禁。不得把脚手架、开发预览、替身测试或未执行项当作候选通过。交付说明真实变更、测试、未执行项与风险，候选证据只写忽略的 `release/`。
<!-- /bifang:project-agent-rules:becea49dcc7b9778df670d51a4cfde7a236db722233c552940743416fc926c7c -->
