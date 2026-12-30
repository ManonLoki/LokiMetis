---
name: bifang-workflow-forms
description: 读取毕方 Harness 的创建、发布或打包表单，复用已确认值，每轮只询问一个适用字段，收齐后核对并执行对应流程。
---

# Harness 表单

`form` 返回供 Agent 和集成读取的完整 JSON 定义。`interaction.mode` 为 `one-question-per-turn`，适用于 `workspace`、`add`、`create`、`release` 和 `package`。

1. 先复用用户已明确提供的答案和项目配置中已确定的事实。按表单顺序及前置条件找出下一项，略过不适用的字段。每轮只问一个字段，仅呈现该字段的适用选项。使用问询工具时，一次调用只提交一个问题。
2. 等用户回答并记录有效值，再按最新答案和项目状态判断下一项。回答有歧义时，继续澄清当前字段。默认值可以作为建议，用户未回复或选项仅被预选时继续等待明确答复。
3. 一个多选字段可在同一轮呈现该字段的选项，用户可一次选择多项。工具仅支持单选时，在对话中列出当前可选项，接受编号或名称的组合。字段包含空选项默认值时，说明空选项会生成什么。
4. 收齐本轮适用输入后，按对应生命周期预览并核对请求。创建与追加按下文取得用户确认。只有用户明确要求打包时才读取打包表单。发布请求输入齐全后按预览摘要直接执行。

## 创建表单

1. 用户说「创建项目」时用 `form create --workspace-members`，新建一个包含所选成员的 Workspace。用户指定已有下游 Workspace，或继续之前已为同一请求创建 Workspace 的流程时，用 `form add --workspace-members`，沿用已确认的名称、位置和其他信息。各创建阶段沿用 `--workspace-members`。仅在用户明确要求创建空 Workspace 时，用 `form workspace` 和 `create --empty-workspace`。名称尚未确认时，先问「您要创建的项目名称叫什么？」。保留用户提供的展示名，沿用已有英文名，只有中文名时由助手译成英文。
2. 下一项单独确认用户提供的保存位置。根据英文名建议小写连字符的 Workspace 目录名，并拟定衍生各成员 ID 的 `snake_case` 基础标识。沿用用户已提供的有效标识。新 Workspace 的最终目录须位于已有项目之外。若用户只提供上级目录，把建议的目录名接在其下，用 `--root` 传完整路径。追加子项目填写 Harness 源码工程之外的已有下游 Workspace。路径的各级目录均不得含中文。若用户提供的目录含中文，请其另选保存位置。创建项目在位置确认后继续按 `--phase base` 询问尚未确认的负责人，补译缺失的展示名，在最终汇总中核对双语名和基础标识。空 Workspace 在 `--request` JSON 中用 `nameZh` 保存展示名、用 `nameEn` 保存英文名，以「创建空 Workspace」为标题向用户核对两个名称和实际路径。
3. 身份、位置和负责人确认后，读取 `--phase capabilities`。用同一个问题展示当前所有可创建的开发能力及每项能创建什么，让用户选择一项或多项。工具仅支持单选时，在对话中列出全部选项，接受编号或名称的组合，例如「1、3、5」。用户询问能提供哪些功能时，按该表单直接展示能力清单。复用用户已经明确选择的能力。`base` 和 `capabilities` 阶段不传 `--select`。从 `details` 起，用所选项的 `value` 作为适配器能力 ID。每项对应一个独立的 Workspace 成员，互斥约束在同步能力包后按成员检查。不同宿主可在同一 Workspace 分别创建。
4. 将所选项的 `pack` 和 `value` 分别去重。本地联调从 `--phase capabilities` 开始传 `--packs-dir <共同父目录>`，只展示该目录中的适配器，后续命令沿用同一目录，跳过 `packs sync`。使用远端包时，运行 `packs sync` 并对每个能力包传一个 `--pack <包 ID>`，后续调用使用返回的 `cache` 路径作为 `--cache-dir`。Git、QA、版本和发布能力随适配器自动同步。新建和追加成员默认加载 `qa.verify`，不询问是否启用，不添加 QA 选项或请求字段。对每个选中的 `value` 传一个 `--select <能力 ID>`。先分别用 `load` 读取每个成员所需的 Skill，再用完整选择及 `--workspace-members --phase details` 读取所有选中适配器的 `forms`。展示实际可选的起步能力，收集适用的平台和适配参数。项目用途和需求只复用用户主动提供的内容。若适配器要求目标，先选至少一个适用目标。把已选的能力 ID 加入 `--select`，加载对应 Skill 后再读取详情。各端的默认值和选项以当前表单为准。

   Harness 将共用的后端来源、API 地址、主色和桌面侧栏问题合成到适用成员的表单。每次问询明确当前成员，答案写入 `adapterOptions[包 ID]`。`when.capabilities` 满足数组中**任一**已选能力即适用。`when.answers` 及单个 `requiredWhen` 对象内多个键须**同时**满足，每个键的值数组内任一匹配即可。多个 `requiredWhen` 对象之间满足**任一**即必填。`base` 阶段标有 `derived: true` 的 `projectId` 与 `nameEn` 由助手自动推导，无需单独提问。成员需要品牌资料时默认直接使用内置毕方预设（`"bifang"`），仅在用户主动提供含 `brand-support-profile.json` 的本地已确认目录时覆盖 `brandSupportRoot`。同一 Workspace 的各阶段服务端地址在接入该服务的成员间只需配置一次。接入本次或当前 Workspace 已有的后端成员时，开发地址默认使用已有配置或 `http://127.0.0.1:8080`。接入已有后端且 Workspace 尚未配置开发地址时，仅询问一次 `devBaseUrl`。同批其他端与后续新增端默认沿用已配置的地址。创建时跳过未配置的 `test`、`beta`、`release` 地址。后续按实际需要在工作分支统一配置，通过 PR 合入后发布。各端提供的 `notes` 用来说明限制和后续接入。

   `form add --workspace-members --root <Workspace> --phase details` 会识别已登记的 Workspace 后端和阶段地址（`workspaceBackend`）。同批新建后端时，加入用户选定的服务端适配器，沿用其他已确认信息。使用远端缓存时，向原来的 `packs sync` 命令追加后端对应的 `--pack`，后续使用新返回的 `cache`。客户端按已选适配器的指南连接服务。

   逐成员确认适用字段，仅将所选端的非敏感值写入 `adapterOptions[包 ID]`。部署凭据留在仓库之外。
5. 详细表单给出 `requirePlatformsFor` 时，为其中每个已选目标填写至少一个适用平台。仅有一个适用平台时直接填入。收齐后用 `--phase logo` 和 `load --select ui.identity` 进入 Logo 阶段。按已确认的双语项目身份和设计规划，结合用户主动提供的用途、需求和品牌视觉偏好，用图像生成能力分别生成三张正方形 PNG 候选。把图片保存在目标目录之外，在同一轮按原编号展示三张完整预览，请用户选一张或重新生成。仅创建一个无图形界面的成员时也经过这一阶段。同批成员共用选中的母版。图像生成不可用时，说明阻塞并等待。
6. 收到用户的 Logo 选择后，沿用同一能力选择和缓存路径读取 `--phase review`，汇总双语名称、身份、框架、平台、能力、适配设置、Logo 及用户已主动提供的用途或需求。按 `request.fields` 在 Workspace 目标目录之外写入一份供 `--request` 使用的创建 JSON。`projectId` 填基础标识。所选适配器由 `--select` 决定，请求中不再重复填写；用 `adapterPlatforms` 以各所选适配器的包 ID 为键填写对应的平台数组。按包 ID 把适配参数写入 `adapterOptions`。能力选择通过 `--select` 或 `--selection` 传入。`purpose` 和 `requirements` 均可省略，省略用途时 Harness 以各端所选开发能力名称登记。用 `logoCandidates` 按 `candidate-1`、`candidate-2`、`candidate-3` 记录三张图片的路径，把选中的同一路径填入 `logoMaster`。Workspace 目录通过 `--root` 传入。
7. 运行 `create --workspace-members` 或 `add --workspace-members` 核对请求，以「创建项目」为标题向用户展示完整汇总、Workspace 路径和各成员的实际路径。用户确认后，把命令返回的 Workspace 绝对路径用作 `--root`，沿用其余参数并加 `--apply`。执行后核对根层成员目录、各端实际入口及 `workspace.json` 的登记，并在 `dev` 阶段交由开发人员执行 `verify` 与 `finalize` 建立初始化基线。

追加预览含 `workspaceFiles` 时，在创建确认汇总中展示 Workspace 根规则文件的新增、更新或清理项。

## 发布与打包表单

- 从 `release.workflow` 读取发布专用流程。在 Workspace 根运行 `form release --root <Workspace>` 或 `form package --root <Workspace>`。构建已指定本地提交时，表单加 `--commit <完整 SHA> --stage release`。用户已指定成员时，每个成员传一个 `--project <ID>`。用户明确选择「全部」时采用全部登记成员。范围未定时，只展示 `projects` 成员多选题，保持无默认选择，收到答复后再读所选成员的表单。仅支持单选的界面在对话中接受一条包含多个编号、名称或 ID 的回复。
- 发布时，把 E2E 和语义审查合成一个问题，请用户一次选定启用的检查（也可明确均跳过）。本次已回答其中一项时，只询问剩余选择。将两个独立的启用值分别写入每个所选成员的发布请求。每个成员按 `workflow.stages` 执行已选检查，语义审查证据绑定该成员的实际发布源码提交。
- 独立项目用 `form release --root <项目根>` 读取源码发布字段。选用用户指定的 `test`、`beta` 或 `release` 作为 `channel`，同名分支作为发布目标。默认从远端识别 `main` 或 `master`，以该分支的最新提交为准读取版本和运行检查。若表单返回 `workspaceBackend`，复用已提交的阶段服务地址。若发布检查发现必须修改项目配置或源码，按 `fixed` 分支修复、验证并提 PR，用户合并后重新运行发布。
- 只有用户明确要求打包时，用 `form package --root <Workspace 或项目根>` 读取表单。范围确定后，按确认顺序逐成员处理，独立项目直接读取该项目表单。当前成员有多个适用目标时，只展示其 `fields` 中 `id` 为 `targets` 的多选题，标明成员名称或 ID，等答复后再进入下一成员。沿用已明确关联到该成员的目标选择。唯一适用目标直接采用，零个时报告对应成员及阻塞原因。成员范围的「全部」覆盖所有登记成员，各成员目标分别确定。按表单核对实际可打包目标的宿主和架构限制，交互验证专用目标按其指南验收。
- 复用已确认的发布标签、阶段、版本以及已配置的阶段服务地址。确定目标后，核对宿主、适用架构、输出位置和交付用途，再按该端检查实际格式、签名、配置与制品。标签打包按每个成员和目标分别用 `build --tag <已发布标签> --stage <阶段> --capability <能力 ID> --target <目标 ID>` 预览并凭摘要执行。用户选定制品 E2E 时加 `--e2e`。从 `artifacts` 和 `manifest` 读取最终交付位置。
- 用户要求当前工作树的开发制品时，确认成员后从打包表单的 `localBuilds` 使用已启用的能力，通过 `build --local <能力 ID>` 预览并凭摘要应用。
- 按指定 Git 提交在本机打包 Release 时，用 `form package --root <目录> --commit <完整 SHA> --stage release` 读取该提交中的成员、目标和配置。本批共用已确认的 SHA、阶段和制品 E2E 选择。单次单目标传 `--project <ID> --local <打包能力 ID> --target <目标>`，独立项目省略 `--project`。Workspace 批量构建用 `--request <批量 JSON>`，每个 `(project, capability, target)` 组合各占一项，同一成员的不同目标可分别列入。用 `build --root <目录> --commit <SHA> --stage release` 预览并按摘要执行，从各目标的结果读取制品及清单。
- 需要发布制品，但表单为空（`forms: []`）或缺少适用构建目标时，报告对应成员及缺少的目标。

Harness 维护问询顺序、共用字段和请求结构。各端声明适用约束、配置、原生构建命令及制品识别规则。Harness 统一执行构建和归档。 [生命周期入口](https://github.com/BFTools3666/bifang-harness/blob/main/README.md#下游生命周期)
