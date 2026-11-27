//! LokiMetris 的原生界面只消费应用服务和共享 core 的类型。

rust_i18n::i18n!("locales", fallback = "en-US");

#[path = "native/autostart.rs"]
mod autostart;
mod desktop;
mod format_tokens;
#[path = "native/instance.rs"]
mod instance;
mod logging;
mod preferences;
mod release_notes;
mod runtime;
mod ui;

use nsh_core::prelude::*;

/// 保留 NSH CLI 描述及 Rust 组件注册入口。
#[native_module("lokimetris/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// NSH 根拥有窗口、路由与界面会话。
#[component]
pub fn App() -> impl IntoElement {
    desktop::application(runtime::active())
}

/// 启动实际桌面程序或按既有命令合同处理 Hooks 中继。
pub fn run() -> std::process::ExitCode {
    runtime::run()
}
