//! LokiMetris 的原生界面只消费应用服务和共享 core 的类型。

mod controls;
mod desktop;
mod format_tokens;
mod launcher;
mod locale;
mod logging;
mod manifest;
mod media;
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
    launcher::mount()
}

/// 启动实际桌面程序或按既有命令合同处理 Hooks 中继。
pub fn run() -> std::process::ExitCode {
    launcher::run(nsh_core::element::Root::of::<App>)
}
