//! 生产二进制也负责既有 Hooks 中继命令。

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

/// 将桌面启动与 Hooks 中继交给共用入口。
fn main() -> std::process::ExitCode {
    loki_metris_gui::run()
}
