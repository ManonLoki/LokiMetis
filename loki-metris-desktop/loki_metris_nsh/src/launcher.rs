//! 先处理无需窗口的命令，NSH 挂载主实例后再打开应用服务。

use crate::{
    desktop, manifest,
    runtime::{Runtime, Startup},
};
use loki_metris_service::usage_service::PetShutdownPlan;
use nsh_core::{
    element::{Root, desktop::quit, set_color_scheme},
    prelude::*,
};
use std::{
    process::ExitCode,
    sync::{Arc, OnceLock},
};

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(windows)]
use nsh_platform_windows as platform;

static STARTUP: OnceLock<Startup> = OnceLock::new();
static SESSION: OnceLock<Result<Arc<Runtime>, &'static str>> = OnceLock::new();

/// NSH 描述与无窗口测试只挂载页面。真实启动在 NSH 后台线程创建一次服务。
pub(crate) fn mount() -> impl IntoElement {
    let Some(startup) = STARTUP.get() else {
        return desktop::application(None).into_element();
    };
    let ready = signal(false);
    spawn(async move {
        match blocking(move || SESSION.get_or_init(|| startup.start())).await {
            Ok(Ok(runtime)) => {
                set_color_scheme(runtime.preferences.appearance());
                ready.set(true);
            }
            result => {
                let error = match result {
                    Ok(Err(error)) => *error,
                    _ => "application_start_failed",
                };
                eprintln!("{error}");
                quit();
            }
        }
    });
    after_startup(ready).into_element()
}

/// 服务就绪后一次性建立窗口树，启动期间不创建用户会话。
fn after_startup(ready: Signal<bool>) -> impl IntoElement {
    when(ready, || {
        let runtime = SESSION
            .get()
            .and_then(|result| result.as_ref().ok())
            .cloned();
        desktop::application(runtime)
    })
}

/// NSH 平台后端负责单实例、托盘和登录项。Hooks 中继不加入应用事件循环。
pub(crate) fn run(root: impl FnOnce() -> Root) -> ExitCode {
    if let Some(code) = loki_metris_service::monitor::relay::run_hook_relay_if_requested() {
        return ExitCode::from(code as u8);
    }
    let startup = match Startup::prepare() {
        Ok(Some(startup)) => startup,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let app_id = startup.app_id();
    let login_item = !startup.isolated();
    if STARTUP.set(startup).is_err() {
        return ExitCode::FAILURE;
    }
    std::hint::black_box(crate::release_notes::RELEASE_NOTES_JSON);
    let root = manifest::configure_root(root().app_id(app_id.clone()));
    let result = platform::run_app(
        platform::AppSource::Rust(root),
        platform::AppOptions {
            title: manifest::name().to_owned(),
            app_id,
            login_item,
            #[cfg(any(target_os = "linux", windows))]
            single_instance: manifest::single_instance(),
            size: (1440, 900),
            ..Default::default()
        },
    );
    match SESSION.get() {
        Some(Ok(runtime)) => runtime.finish(PetShutdownPlan::default()),
        Some(Err(_)) => return ExitCode::FAILURE,
        None => {}
    }
    #[cfg(target_os = "linux")]
    let result = result.into();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::platform::Os;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;
    use std::time::Duration;

    /// 通过 NSH 测试时钟延迟装配，不开用户服务，不访问登录项。
    #[component]
    fn DelayedApp() -> impl IntoElement {
        let ready = signal(false);
        spawn(async move {
            timer(Duration::from_millis(100)).await;
            ready.set(true);
        });
        after_startup(ready)
    }

    /// 主窗口只挂载一次，延迟装配不会产生多余窗口，装配后导航可用。
    #[test]
    fn deferred_application_opens_one_main_window_with_navigation() {
        let root = manifest::configure_root(Root::of::<DelayedApp>());
        let mut config = EngineConfig::new(root);
        config.environment.os = Os::MacOs;
        config.viewport = size(px(1440.0), px(900.0));
        let mut app = Headless::start(config).unwrap();
        assert!(!app.shows("id:nav-settings"));
        app.wait(Duration::from_millis(160)).unwrap();
        app.wait_for("id:nav-settings").unwrap();
        assert_eq!(app.window_ids().unwrap(), ["main"]);
        app.press("id:nav-settings").unwrap();
        app.wait_for("id:pet-settings-open").unwrap();
    }
}
