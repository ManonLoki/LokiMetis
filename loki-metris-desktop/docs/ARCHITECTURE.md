# 桌面架构

`launcher` 区分无窗口的 Hooks 中继和交互启动。主实例取得运行资格后，NSH 后台任务才创建服务。隐藏主窗口保留索引、Hooks、设备服务和托盘。退出时由应用收尾。

~~~text
main → launcher → NSH App → desktop（窗口、路由、菜单、设置）
           └─→ runtime → UsageService → host（文件与系统接入）
                              ├───────→ core（规则、状态和 SQLite）
                              └───────→ framework/loki_metris_pairing ← 展示端 Rust 扩展
~~~

## 窗口与偏好

主窗和桌宠的坐标由 NSH 按窗口 ID 管理。桌宠的布局、缩放和锁定仍由 core 校验，桌面适配层订阅[窗口尺寸](../loki_metris_nsh/src/desktop/pet/geometry.rs)变化。设置页与托盘共用[偏好模型](../loki_metris_nsh/src/preferences/mod.rs)。主题、语言和通知开关只在[原子写入](../loki_metris_nsh/src/preferences/storage.rs)成功后更新，避免把排队当成保存成功。

## 主要链路

NSH 看板经 UsageService 邮箱发起查询或扫描。后台适配器发现并读取会话文件，core 持久层负责 SQLite 连接、事务和查询，再由纯业务函数生成六种时间窗口的页面模型。

WorkBuddy 直接读取固定项目 JSONL / Trace，不进入三类会话索引。Cursor 账户用量单独查询官方接口并保存在内存，不并入本机 Token 总量。

Agent 的 Hook 经本程序 relay 发到环回 HTTP listener；core 推进状态机，监控页、桌宠、通知和设备发布器各自消费结果。桌宠与设备发布器共用当前页投影，保留槽位编号。

皮肤服务在后台选择并验证 Codex / WorkBuddy 宿主实例，借助 CDP 注入和监视运行中的页面；此路径支持 macOS / Windows。

设备服务随应用启动，mDNS 只提供发现信息；四位码配对保存信任后，每次 Resume 再认证。TCP 负责图文与资源块；独立只读 HTTP 只返回 Token、额度和状态摘要。

## 模块与源码

| 子系统 | 直接证据 |
| --- | --- |
| NSH 界面与原生宿主 | [服务装配](../loki_metris_nsh/src/runtime/mod.rs) · [桌宠](../loki_metris_nsh/src/desktop/pet/mod.rs) · [通知](../loki_metris_nsh/src/desktop/notifications.rs) |
| UsageService | [后台 owner 与任务](../loki_metris_service/src/usage_service/mod.rs) · [串行 writer 扫描](../loki_metris_service/src/usage_service/scan.rs) · [看板查询](../loki_metris_nsh/src/desktop/dashboard/mod.rs) |
| 本机来源适配器 | [索引与来源发现](../loki_metris_host/src/scan_orchestration/run.rs) · [解析与批次写入](../loki_metris_host/src/local_index/rollout_ingest.rs) · [独立读取与核算](../loki_metris_host/src/workbuddy/mod.rs) |
| AI 工具本机记录 | [实际打开会话文件](../loki_metris_host/src/local_index/file_source.rs) · [项目 JSONL 文件](../loki_metris_host/src/workbuddy/jsonl/mod.rs) |
| core SQLite 持久层 | [数据库连接及迁移](../loki_metris_core/src/local_index/mod.rs) · [批次事务提交](../loki_metris_core/src/local_index/call_store/mod.rs) · [查询与标准化](../loki_metris_core/src/local_index/snapshot_usage_reads.rs) |
| 应用私有 SQLite | [真实文件与连接 I/O](../loki_metris_core/src/private_sqlite.rs) · [三类数据库槽位](../loki_metris_core/src/client_ports.rs) |
| core 业务规则 | [逻辑调用归并](../loki_metris_core/src/aggregate/canonicalization.rs) · [时间窗口与核算](../loki_metris_core/src/views/local.rs) · [Hook 状态机](../loki_metris_core/src/agent_hooks/state_machine/mod.rs) |
| 账户用量与额度驱动 | [Cursor 分页与缓存](../loki_metris_service/src/usage_service/cursor_usage/mod.rs) · [本地优先与纯解析](../loki_metris_service/src/usage_service/provider_quota/fetch.rs) · [受限 HTTPS 与只读 sqlite3](../loki_metris_service/src/usage_service/provider_quota/transport.rs) |
| 提供商官方接口 | [固定官方端点](../loki_metris_service/src/usage_service/provider_quota/fetch.rs) · [curl 调用与超时取消](../loki_metris_service/src/usage_service/provider_quota/transport.rs) |
| Hooks 与换肤服务 | [状态推进与活动通知](../loki_metris_service/src/monitor/listener/lifecycle.rs) · [配置 writer owner](../loki_metris_service/src/usage_service/hooks.rs) · [宿主页注入](../loki_metris_service/src/skins/injection.rs) |
| Agent 与宿主应用 | [环回 HTTP 中继](../loki_metris_service/src/monitor/relay.rs) · [CDP 连接与宿主](../loki_metris_service/src/skins/cdp_connect.rs) · [换肤平台边界](../loki_metris_service/src/skins/platform/mod.rs) |
| 局域网设备服务 | [启动、发现与连接分流](../loki_metris_service/src/usage_service/devices/server.rs) · [用量、额度与可见槽位](../loki_metris_service/src/usage_service/devices/publication.rs) · [配对账本落盘](../loki_metris_service/src/usage_service/devices/store.rs) |
| 移动展示与只读组件 | [TCP 图文与只读授权](../loki_metris_service/src/usage_service/devices/server.rs) · [认证只读 HTTP 摘要](../loki_metris_service/src/usage_service/devices/widget_http.rs) · [调用共享配对协议](../loki_metris_core/src/devices/pairing.rs) |
| 共享协议 | [首次配对](../../framework/loki_metris_pairing/docs/DEVICE_PAIRING_PROTOCOL.md) · [终端联动](../../framework/loki_metris_pairing/docs/DEVICE_LINK_PROTOCOL.md) |
