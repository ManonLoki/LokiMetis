//! 进程级服务与 NSH 窗口分开持有，隐藏窗口不结束索引或中继。

use crate::{
    App, autostart, instance, logging,
    preferences::{self, Preferences, ThemeChoice, Writer},
};
use loki_metris_service::usage_service::{PetShutdownPlan, UsageService};
use nsh_core::{element::Root, platform::Appearance};
use std::{
    process::ExitCode,
    sync::{Arc, Mutex, OnceLock, mpsc},
};
use tracing_appender::non_blocking::WorkerGuard;

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

/// 平台身份与历史注册信息使用同一名称。
pub(crate) const APP_ID: &str = "com.loki-metris.app";
/// 只有登录项运行时传入此精确参数。
pub(crate) const AUTOSTART_ARGUMENT: &str = "--autostart";

/// Rust 后端在独立引擎线程构造根，启动服务由一次性进程值交接。
static RUNTIME: OnceLock<Arc<Runtime>> = OnceLock::new();

/// 启动前读取的偏好和有界宿主服务。
pub(crate) struct Runtime {
    /// 创建根时使用同一份已确认偏好。
    pub preferences: Preferences,
    /// 在独立线程合并并持久化窗口及设置变更。
    pub writer: Writer,
    /// 现有后台用量、设备与监控服务。
    pub usage: Arc<UsageService>,
    /// 自启工作线程拥有当前用户的操作系统状态。
    pub autostart: Mutex<Option<autostart::Service>>,
    /// 已验证托盘入口前不会隐藏登录启动的窗口。
    pub login_launch: bool,
    /// 显式隔离数据根不读用户偏好或注册本机自启。
    isolated: bool,
    activation: Mutex<mpsc::Receiver<()>>,
    instance: Mutex<Option<instance::Instance>>,
    log: Mutex<Option<WorkerGuard>>,
}

impl Runtime {
    /// 合并短时间内到达的重复启动唤醒。
    pub fn take_activation(&self) -> bool {
        self.activation
            .lock()
            .is_ok_and(|receiver| receiver.try_recv().is_ok())
    }

    /// 读取 OS 自启快照，渲染线程不执行平台 IO。
    pub fn autostart_state(&self) -> autostart::State {
        self.autostart
            .lock()
            .ok()
            .and_then(|service| service.as_ref().map(autostart::Service::state))
            .unwrap_or_default()
    }

    /// 用现有后台队列串行写入当前用户的登录项。
    pub fn set_autostart(&self, enabled: bool) {
        if let Ok(service) = self.autostart.lock()
            && let Some(service) = service.as_ref()
        {
            service.set(enabled);
        }
    }

    /// 实际窗口获得焦点后可以重新读取外部修改过的登录项。
    pub fn reload_autostart(&self) {
        if let Ok(service) = self.autostart.lock()
            && let Some(service) = service.as_ref()
        {
            service.reload();
        }
    }

    /// 退出先提交最后的屏幕位置和偏好，再释放单实例和日志。
    pub fn finish(&self, plan: PetShutdownPlan) {
        let Some(log) = self.log.lock().ok().and_then(|mut guard| guard.take()) else {
            return;
        };
        self.usage.finish_with_pet(plan);
        self.writer.finish();
        let autostart = self
            .autostart
            .lock()
            .ok()
            .and_then(|mut service| service.take());
        drop(autostart);
        let instance = self
            .instance
            .lock()
            .ok()
            .and_then(|mut instance| instance.take());
        drop(instance);
        tracing::info!(event = "application_stopped");
        drop(log);
    }
}

/// 测试和 NSH 描述进程可以挂载界面，无需连接真实的用户服务。
pub(crate) fn active() -> Option<Arc<Runtime>> {
    RUNTIME.get().cloned()
}

/// 三态设定交由 NSH 原生外观解析。
pub(crate) fn appearance(theme: ThemeChoice) -> Appearance {
    match theme {
        ThemeChoice::System => Appearance::System,
        ThemeChoice::Light => Appearance::Light,
        ThemeChoice::Dark => Appearance::Dark,
    }
}

/// 单实例保留已有管道身份和安装版命令。
fn start() -> Result<Option<Arc<Runtime>>, &'static str> {
    #[cfg(target_os = "macos")]
    let legacy_login = std::env::var_os("XPC_SERVICE_NAME").is_some_and(|name| name == APP_ID);
    #[cfg(not(target_os = "macos"))]
    let legacy_login = false;
    let login_launch = legacy_login
        || std::env::args_os()
            .skip(1)
            .any(|arg| arg == AUTOSTART_ARGUMENT);
    let isolated_data = UsageService::isolated_data_directory();
    let directory = match &isolated_data {
        Some(directory) => directory.join("instance"),
        None => preferences::instance_directory().map_err(|_| "single_instance_unavailable")?,
    };
    let (sender, activation) = mpsc::sync_channel(1);
    let instance = match instance::Instance::acquire(&directory, sender, !login_launch) {
        Ok(instance::Launch::Primary(guard)) => guard,
        Ok(instance::Launch::Activated) => return Ok(None),
        Err(_) => return Err("single_instance_unavailable"),
    };
    let log = logging::init(isolated_data.as_deref())?;
    tracing::info!(event = "application_started");
    let (preferences, writer) = match &isolated_data {
        Some(directory) => preferences::load_from(Some(directory.join("preferences.txt"))),
        None => preferences::load(),
    };
    let usage = UsageService::new()?;
    if let Err(error) = usage.start_monitoring() {
        tracing::warn!(event = "monitor_start_failed", code = error);
    }
    if let Err(error) = usage.start_usage_lifecycle() {
        tracing::warn!(event = "usage_lifecycle_start_failed", code = error);
    }
    Ok(Some(Arc::new(Runtime {
        preferences,
        writer,
        usage,
        autostart: Mutex::new(isolated_data.is_none().then(autostart::Service::new)),
        login_launch,
        isolated: isolated_data.is_some(),
        activation: Mutex::new(activation),
        instance: Mutex::new(Some(instance)),
        log: Mutex::new(Some(log)),
    })))
}

/// 直接运行 Rust 根，生产进程的中继及退出语义由同一个入口拥有。
pub(crate) fn run() -> ExitCode {
    if let Some(code) = loki_metris_service::monitor::relay::run_hook_relay_if_requested() {
        return ExitCode::from(code as u8);
    }
    let runtime = match start() {
        Ok(Some(runtime)) => runtime,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let _ = RUNTIME.set(runtime.clone());
    std::hint::black_box(crate::release_notes::RELEASE_NOTES_JSON);
    let app_id = if runtime.isolated {
        "com.loki-metris.app.isolated"
    } else {
        APP_ID
    };
    let root = crate::desktop::configure_root(Root::of::<App>())
        .app_id(app_id)
        .appearance(appearance(runtime.preferences.theme));
    let result = platform::run_app(
        platform::AppSource::Rust(root),
        platform::AppOptions {
            title: "LokiMetris".to_owned(),
            app_id: app_id.to_owned(),
            appearance: appearance(runtime.preferences.theme),
            size: (1440, 900),
            ..Default::default()
        },
    );
    runtime.finish(PetShutdownPlan::default());
    #[cfg(target_os = "linux")]
    let result = result.into();
    result
}
