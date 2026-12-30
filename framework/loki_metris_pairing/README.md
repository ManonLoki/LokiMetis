# 两端共用的 SPAKE2 核心

此库提供发送端A、接收端B及严格JSON消息类型。协议合同见[设备配对协议](docs/DEVICE_PAIRING_PROTOCOL.md)。精确使用RustCrypto `spake2 =0.4.0` / Ed25519变体；不声称能与任意RFC9382库直接互通。

```text
SenderSession::start → PairingHello
ReceiverSession::start → PairingReply
SenderSession::accept → PairingConfirmation + AwaitingAck
ReceiverSession::confirm_and_commit → PairingAck
AwaitingAck::verify → PairingMaterial
```

接收端的保存回调只在A确认认证成功后调用一次，返回成功才生成B回执。回调必须原子复核当前配对窗口、取消状态并完成持久化。宿主负责四位码和UUID的系统随机生成、60秒期限、跨连接最多5次预算和单在途限制。网络驱动负责帧上限、超时与取消。不要记录配对材料或把确认消息的固定nonce规则用于未来业务数据。

配对后恢复会话位于`session`：终端B主动连接后发送`SessionHello`，桌面A返回`SessionReply`，终端验证后发送`SessionConfirmation`，双方才使用各自独立方向的`SecureChannel`。每次恢复以保存秘密进行全新随机交换，严格序号与AEAD拒绝反射、重放和错序；收到无效包永久关闭双向通道。线协议及上游未经审计/未保证防时序攻击的边界见[终端联动协议](docs/DEVICE_LINK_PROTOCOL.md)。

本库没有GUI、SQLite、网络或异步运行时依赖。在 Workspace 根目录单独运行测试。

```sh
cargo test --manifest-path framework/loki_metris_pairing/Cargo.toml --lib
```

[桌面端](../../loki-metris-desktop/Cargo.toml)与[展示端](../../loki-metris-mobile-display/Cargo.toml)直接引用本库。应用负责发现、传输、平台凭据和业务状态。Watch 通过 iPhone 配套通信。两端必须使用一致的消息类型和协议参数。

许可见[中文](LICENSE.zh-CN.md)和[英文](LICENSE.en.md)全文。
