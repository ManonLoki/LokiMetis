# NSH GUI 标准

按已启用的 `ui.foundation` 核对视觉规范。主题前景与状态叠层分别定义，聚焦与选中同时可见。数字和单位共基线，图片固定槽位，长标题按有效内容宽度和 fontScale 回流。图层装饰不消费输入。布局测试比较文字、操作和可视区域的边界。颜色、缺字、动效和焦点仍在宿主观察。

`standard_id = nsh-gui-common-v1`，适用于根 Cargo `interfaces = ["nsh"]`。目标从 `nsh-targets` 读取。[受管运行时与目标](./runtime-and-capabilities.md)

desktop、mobile、Web 图形目标先应用 `ui.foundation` 共用基座。三类目标均使用 Mixed 模式：TSX 组件、NSH `nsh/base` 语义控件、reactive signal 和 Rust native module；共享业务规则留在 Rust core。颜色、字号、间距和断点集中在 TSX Token。TSX 是 NSH 自有运行时，不套用 Tauri CSS、Mantine、React hooks 合同。

项目的可复用 UI 控件应包装对应的 `nsh/base` 元素，以其公开部件和状态应用项目 Token，保留原生焦点、键盘和可访问语义。自定义按钮内的可见文案用 `<Text>` 包裹，有 `label` 属性的控件用其公开属性。[官方设计指南](https://github.com/longbridge/nsh/blob/v0.11.1/skills/nsh-design-guides/references/design-guides.md) · [TSX 文本规则](https://github.com/longbridge/nsh/blob/v0.11.1/skills/nsh/references/tsx.md#text)

TSX 根组件拥有页面会话，切页保留，退出重置；语言与三态主题使用独立 NSH Storage 偏好，desktop 详细侧栏折叠另存偏好，失败须可见。系统语言来自 `locale()`，用户选择优先，中文/英文和未知语言回退完整。界面及条件支持页文字进入 `locales/`，直接使用 `nsh/i18n` 的 `t`。在项目根运行 `npm run nsh:check` 生成翻译类型并校验各语言文案。每个窗口启动时读取已保存的语言。当前窗口保存成功后直接调用 `setLocale` 同步文案与 Intl，其他窗口通过 `Storage.on("change", …)` 接收变更。清空偏好时用 `setLocale(null)` 跟随系统。[跨窗口存储事件](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh.md#storageon) 异步 core 状态使用官方 `resource` 的 loading/value/error 和生命周期。控件自身拥有动作，周围容器不代理点击。

desktop 子目标使用左侧栏和固定多窗口，并处理九字段桌面 profile：系统托盘、系统通知、自启、关于页、赞助页、单实例、深链接、全局快捷键、侧栏模式。NSH 声明托盘、单实例、有条件的深链接、关于页和赞助页。Harness 收集已选桌面目标的适用能力和侧栏模式。托盘、单实例、深链接按选择接线，深链接依赖单实例。自启、系统通知和 OS 全局快捷键在中性模板固定关闭，由能力限制派生关闭。已选关于、赞助和侧栏模式只作用于 desktop。mobile/Web/TUI 不询问桌面 profile。mobile 无论屏幕宽度都采用竖向壳层：顶部只保留品牌标题，内容独立滚动，首页与设置用位于滚动区之后的固定底部导航切换，不在顶部重复菜单；两个等宽语义按钮使用至少 48 点触控高度、可访问名称及明显选中态。底栏消费 `safeArea().bottom/left/right`，内容不重复消费底部安全区；顶部标题消费 `safeArea().top`，横向内容也避开安全区。`nsh.json` 的 `statusBar.foreground = auto` 配合 `capabilities.statusBar = true` 让状态栏图标随应用主题切换。Web 继续按窗口宽度回流导航，不申请移动状态栏能力。中央 Token 管理宽窄变化。桌面侧栏分为品牌标题、主导航和底部辅助导航，功能项向下增长，底部按已选赞助、固定设置、已选关于排列；选中项同时使用形状标记和底色，并由语义按钮暴露选中与键盘焦点状态。compact 保留可访问名称；detailed 允许独立持久折叠，窄窗口回流时恢复完整产品名。固定设置显示语言与三态主题。禁用页面没有组件/菜单/资源。条件赞助页复用项目本地品牌媒体与声明，不能用标题占位冒充完整支持页。

desktop/mobile/Web 的设置页共用一致的页面宽度、节奏与语义控件：语言和主题分成有标题、说明的卡片区域，用 `nsh/base` 单选组呈现当前选择、键盘焦点及切换状态。桌面关于页按联系信息、更新日志和免责声明分区，保留多段声明与双语内容；更新日志通过 `Collapsible` 展开，按钮对辅助技术公开展开状态。桌面赞助页按项目已有品牌资料、档位与支付媒体生成，档位突出插图、名称、价格和权益；内容宽度扣除侧栏及滚动容器内边距，随窗口在一至三列回流，二维码在窄窗口不被裁切。三页的字号、间距、圆角和断点由共用 Token 控制，不在页面里散布独立常数；生成的文案、作者、金额与媒体只取当前项目已确认资料，不把示例项目内容写入模板。

桌面多窗口与菜单使用官方 `nsh/desktop`。应用菜单声明项目动作，标准菜单项和退出项由 NSH 按平台补齐。托盘关闭隐藏由 `WindowRef` 与 `Tray` 接线，单实例和 URL Scheme 由官方应用配置注册。各窗口独立关闭，无托盘时 `application.quitMode = lastWindowClosed`，有托盘时 `explicit` 并通过 `Application.quit()` 退出；再次启动用官方 `reopen` 事件恢复窗口。深链接只消费固定恢复 URL 并聚焦。多窗口事件若读取标题栏或窗口状态，在渲染时取得目标窗口引用，再在回调中读取。初始化用真实 Rust/NSH 测试及对应目标宿主验证。终端以 `platform.idiom === "terminal"` 进入紧凑布局，按项目官方 `nsh-design-guides` 检查键盘操作和 Cell 布局。[多窗口 API](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-desktop.md#window) · [菜单补齐](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-desktop.md#standard-menus)

## 0.11 控件与交互

| 升级场景 | 改动和验证 |
| --- | --- |
| 文件对话框 | 桌面按需授予 `capabilities.picker`，从 `nsh/desktop` 导入 `FileDialog`。用 `openFile()` 选文件，用 `FileDialog.openFolder()` 选目录再通过 `fs/promises` 的 `readdir` 枚举。`FileDialog.saveFile()` 返回的目标可直接写，写同级临时文件另需 `capabilities.fs.write`。单选取消返回 `null`，`openFiles()` 和 `openFolders()` 多选取消返回 `[]`。Web 用 `Picker.pickFiles({ multiple: true })` 或拖放。 [原生文件对话框](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-desktop.md#filedialog) |
| 快捷键与输入 | 用 `nsh/base` 的 `ShortcutInput` 录入键位，检查冲突后再绑定。录入不会注册系统全局快捷键。Windows 的代码、账号和标识符输入框显式设 `autoCorrect={false}`。桌面 `Select`、`Combobox` 弹层默认按最长项扩展，需跟随触发器宽度时设 `popupClass="w-0"`。 |
| 表单与焦点 | `Combobox` 和 `Slider` 的 `ref` 分别用 `ComboboxRef`、`SliderRef`。调用 `ref.focus()` 聚焦，用 `ref.node.measure()` 量取宿主。焦点移动先报告离开再报告进入。输入法组词时检查 `isComposing`，避免把候选词确认当成表单提交。 |
| 输入弹窗 | `AlertDialog.show({ input, actions })` 在 Windows、macOS、iOS、Android 和 Web 显示输入框。先检查返回的 `action` 是否为确认操作，再读取 `value`。Linux 和终端没有输入框，`value` 为 `null`，需要输入时用自定义 `Dialog`。 [弹窗输入](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/navigation.md) |
| 长行编辑 | `Editor` 关闭 `softWrap` 时只显示超长行的前 10,000 个字符和省略号，复制、查找和保存仍使用整行。开启换行可显示全文。超过 20,000 个字符的行停用内置高亮。[长行显示](https://github.com/longbridge/nsh/blob/v0.11.1/website/elements/editor.md) |
| 富文本编辑 | `RichEditor` 未处理的快捷键可交给应用绑定。对话框内编辑时按 Escape 仍不会关闭对话框。检查粘贴合并单元格、嵌套列表撤销及超长文档滚动。 |
| 状态与事件 | 同一事件处理器内能立即读到每次写入，关联的 effect 在处理器返回后合并执行。用 `computed` 派生只读值，允许临时编辑的派生值用 `linkedSignal`。在事件和异步结果回调中写入，组件退出时用 `cleanup` 取消未完成的工作。 |
| 页面转场 | 桌面 `NavStack` 默认即时切页，需滑动时显式设 `<NavPage animation="slide">`。共享转场使用 `animation="shared"`，默认在两端布局间过渡，可用 `sharedResize="clip"` 或 `"scale"` 改变方式，用 `sharedScope` 区分重复标识。两端内容一致时用同一稳定的 `sharedElement` 标识，卡片展开为不同内容的详情时用 `sharedBounds`。用 `onTransitionStart`、`onTransitionEnd` 和 `onGestureCancel` 分别验证开始、完成和手势取消。根页的 `nav.pop()` 不触发 `onChange`。 |
| 数据表 | `DataTable` 按 `columns` 的键顺序展示。用 `onColumnMove` 返回的完整 `order` 回写列顺序，含隐藏列时用 `key` 识别移动列。按列使用 `renderCell`，其余列保留原生文本。只改列配置时核对单元格是否更新。启用 `hasMore` 后，`onLoadMore` 在接近末尾时触发一次，`loading` 期间等待，行数改变后才会再次触发。等量替换和失败重试需显式处理。加载时行仍可滚动和点击，需要拦截时让 `loadingView` 覆盖表体。 |
| 自绘与文字 | 渐变文字用 `backgroundClip: "text"`，可变字体用 `fontVariationSettings`。自绘输入同时验证 `onTextInput` 和 `onCompositionChange`。用 `Shader.frameRate` 限制持续重绘，遵守减少动态效果偏好。 |
| 拖放与鼠标 | 源视图设 `dragValue` 和可选的 `dragPreview`。目标用 `canDrop` 过滤，在 `onDrop` 校验载荷并提交变更。覆盖拒绝、取消、键盘替代操作和 `onAuxClick` 非主键行为。 |
| 主题与字号 | 主题中的 `radius-<step>`、`text-<step>` 和 `text-<step>--line-height` 会覆盖同档 Tailwind 圆角、字号与行高。检查深浅色、文本选择色、长词和大字回流。应用内缩放结束后用 `setFontScale("system")` 恢复系统字号。 |

验证 `ShortcutInput` 时先聚焦，用 `app.keyboard.press("ctrl+shift+k")` 录入，再用 `app.keyboard.press("backspace")` 清空。0.11.1 的无界面测试只在模拟 Linux 且非终端时向视图派发原始按键。可用 `open("./App.tsx", { platform: "linux" })` 验证录入逻辑。模拟 macOS 或 Windows 时可能只聚焦而不触发 `onChange`，应在实际桌面宿主复核。[按键派发条件](https://github.com/longbridge/nsh/blob/v0.11.1/crates/nsh-testing/src/headless/keyboard.rs#L610-L613)

[快捷键录入](https://github.com/longbridge/nsh/blob/v0.11.1/website/elements/shortcut-input.md) · [数据表](https://github.com/longbridge/nsh/blob/v0.11.1/website/elements/data-table.md) · [0.11.1 控件修复](https://github.com/longbridge/nsh/releases/tag/v0.11.1) · [共享元素与边界](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/animation.md#shared-elements) · [字号](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh.md#setfontscale)

## 桌面持续动态效果

装饰性循环动画由当前组件和窗口拥有。按减少动态效果偏好及窗口可见性、焦点暂停与恢复，组件卸载时停止循环，等待中的异步准备也随生命周期取消或失效。控制动画与控件间键盘焦点分开，维持静态内容和必要反馈。原生验证观察一整个动画周期、窗口失焦、隐藏或最小化、恢复及减少动态效果，避免仅凭单帧判断运动是否持续。

## 官方能力与依赖选择

用 `@container` 按最近容器的内容盒宽度调整布局。大数据列表可用 `ReadonlyListSource` 按索引提供行，按 `onPrefetch` 报告的区间预取并合并重复请求。流式内容用 `MarkdownStream`，按实际分块测试代码围栏和结束状态。桌面可用 `keymap` 将快捷键绑定到命名动作及焦点上下文，逐项验证覆盖、解绑和弹层内操作。 [容器查询](https://github.com/longbridge/nsh/blob/v0.11.1/website/docs/tailwind.md#container-queries) · [Keymap](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh.md#keymap)

| 场景 | NSH 官方入口 | 适用边界 |
| --- | --- | --- |
| UI、轻量状态、导航与界面测试 | `nsh` 的原语、signal/computed、`nsh/base` 的控件与导航、`nsh/test` | 新 NSH 界面优先使用这些能力。复杂查询缓存、业务状态与协议需要按原语义评估。 |
| 语言和用户偏好 | `nsh/i18n`、`locale()`、`Storage` | `locales/` 随包离线提供界面及支持页文案；`t` 管查找和回退，`setLocale` 同步当前 surface。NSH Storage 持久保存选择，各窗口跟随共享偏好。 |
| 系统交互 | 桌面 `Window`、`Menu`、`Tray`，以及 `Picker`、`Clipboard`、`Notifications` | 核对对应系统的权限、支持的数据格式和真实签名要求。中性模板的未选能力保持关闭。 |
| 原生移动导航 | `nsh/mobile` 的 `TabBar` | 适用于请求系统样式的 iOS/Android 界面。迁移前验证安全区、图标、选中态和辅助技术。现有带品牌的底栏继续使用语义按钮。 |

在线更新加载 `nsh.app-update`。离线更新日志继续读随包发布的资源。 [NSH 模块索引](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/index.md) · [NSH 语言](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-i18n.md) · [NSH 移动模块](https://github.com/longbridge/nsh/blob/v0.11.1/website/modules/nsh-mobile.md)
