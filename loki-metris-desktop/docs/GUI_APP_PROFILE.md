# GUI 应用资料

- 中文名称：诡秘神谕
- English name: LokiMetris
- GUI framework: nsh
- owner: ManonLoki
- Logo: candidate-1 金色神谕之眼；用户在本次 Codex 表单明确选择
- unavailable fixed capabilities: automatic updater / deep_link

当前技术选型为 NSH 0.11.1。主应用、桌宠和配置窗分别声明，继续使用同一产品身份、品牌图标和双语字典。界面色彩和布局见 [DESIGN.md](../DESIGN.md)，工程入口见 [GUI 工程索引](GUI_ENGINEERING.md)。

Linux GNU x64 / ARM64 使用 GTK。桌面环境负责浮窗位置和层级，StatusNotifierItem 支持决定托盘呈现。下列九字段继续表达产品选择，快捷键合同仍为空。

```gui-initialization-config
system_tray: enabled
system_notification: enabled
autostart: enabled
about_page: disabled
sponsor_page: enabled
single_instance: enabled
deep_link: disabled
global_shortcut: enabled
sidebar_mode: compact
```

```gui-global-shortcut-contract
{"schemaVersion":1,"actions":[]}
```

## Logo 与图标证据

产品图标为已确认的金色神谕之眼。

原图为 1254×1254、8-bit RGB PNG，可安全解码、有可见像素；保持构图/颜色后缩放为 1024×1024、8-bit RGBA 非交错无损 PNG。原始字节永久保存在 packaging/identity/candidate-1-original.png，仅最终母版进入应用，ICNS/ICO/托盘从同一母版确定性衍生。

| 文件 | 字节数 | SHA-256 |
|---|---|---|
| packaging/identity/candidate-1-original.png | 1722011 | 591717236d2f609cc3104278479f8625936c61dbb5891b450d4d40a4e3821f2f |
| loki_metris_nsh/assets/logo.png | 1206313 | 073e1aee636c19b43e1da2e2661514e8834b94dc72b59fb1391723fbfcb25cb8 |
| loki_metris_nsh/assets/tray.rgba | 4096 | 404660dd4f5b112a4a224168fbab614d3ca8bfbefcfe2dc2dbd96f83de1eaeae |
| packaging/icons/app.icns | 1635688 | 937c808d0d0dc4c9196f9d740038f805102fd1d58ebb55b70434318cce3e9719 |
| packaging/icons/app.ico | 116871 | ab2dd3433903435f883d5d4c6848f2a622412576a3a4ce2b61a4ff0fcf881286 |
| packaging/macos/background.png | 2303 | 8e98ead127864a4af8422dde938ca6eaa091d25245808bba37ce8db110b1217e |
