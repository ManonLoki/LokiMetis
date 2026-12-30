# 共享配对库

桌面端和展示端都在各自的 Cargo 工作区里声明 [loki_metris_pairing](../../../framework/loki_metris_pairing/README.md) 的本地路径。两个应用的依赖锁分别保留。修改公共消息、会话或资源校验时，运行两个应用的测试入口。

展示端的 [Rust 连接模块](../../src/native/connection/)管理发现和网络状态。配对材料经由各平台凭据接口保存。小组件使用独立、只读的授权。

- [首次配对](../../../framework/loki_metris_pairing/docs/DEVICE_PAIRING_PROTOCOL.md)
- [终端联动](../../../framework/loki_metris_pairing/docs/DEVICE_LINK_PROTOCOL.md)
- [展示端协议接入](../architecture/protocol.md)
- [中文许可](../../../framework/loki_metris_pairing/LICENSE.zh-CN.md)和[英文许可](../../../framework/loki_metris_pairing/LICENSE.en.md)
