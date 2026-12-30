//! 主实例的后台服务与 NSH 窗口分开持有，隐藏窗口不结束索引或中继。

use crate::{
    logging,
    preferences::{self, Preferences, Writer},
};
use loki_metris_service::usage_service::{PetShutdownPlan, UsageService};
use nsh_core::prelude::spawn;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tracing_appender::non_blocking::WorkerGuard;

#[cfg(target_os = "macos")]
mod macos_instance;

/// 旧登录项传入此精确参数，新注册由 NSH 管理。
pub(crate) const AUTOSTART_ARGUMENT: &str = "--autostart";

/// 启动参数不持有用户服务。NSH 选出主实例后才启动索引、监听器和写入线程。
pub(crate) struct Startup {
    isolated_data: Option<PathBuf>,
    login_launch: bool,
    #[cfg(target_os = "macos")]
    instance: macos_instance::Instance,
}

impl Startup {
    /// Windows 和 Linux 由 NSH 转发重复启动。macOS 另覆盖绕过 Launch Services 的裸二进制。
    pub(crate) fn prepare() -> Result<Option<Self>, &'static str> {
        let isolated_data = UsageService::isolated_data_directory();
        let login_launch = std::env::args_os()
            .skip(1)
            .any(|arg| arg == AUTOSTART_ARGUMENT)
            || cfg!(target_os = "macos")
                && std::env::var_os("XPC_SERVICE_NAME")
                    .is_some_and(|name| name == crate::manifest::id());
        #[cfg(target_os = "macos")]
        let Some(instance) = macos_instance::acquire(isolated_data.as_deref(), !login_launch)
            .map_err(|_| "single_instance_unavailable")?
        else {
            return Ok(None);
        };
        Ok(Some(Self {
            isolated_data,
            login_launch,
            #[cfg(target_os = "macos")]
            instance,
        }))
    }

    /// 隔离目录各用独立应用标识，禁止注册到用户登录项。
    pub(crate) fn isolated(&self) -> bool {
        self.isolated_data.is_some()
    }

    /// 目录名本身不进入公开的平台标识。
    pub(crate) fn app_id(&self) -> String {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let app_id = crate::manifest::id();
        let Some(path) = &self.isolated_data else {
            return app_id.to_owned();
        };
        let mut hasher = DefaultHasher::new();
        path.canonicalize()
            .unwrap_or_else(|_| path.clone())
            .hash(&mut hasher);
        format!("{app_id}.isolated.x{:016x}", hasher.finish())
    }

    /// 从 NSH 主实例的后台任务加载偏好与服务，重复启动不接触用户数据。
    pub(crate) fn start(&'static self) -> Result<Arc<Runtime>, &'static str> {
        let log = logging::init(self.isolated_data.as_deref())?;
        tracing::info!(event = "application_started");
        let (preferences, writer) = match &self.isolated_data {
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
        Ok(Arc::new(Runtime {
            preferences,
            writer,
            usage,
            isolated: self.isolated(),
            login_launch: self.login_launch,
            #[cfg(target_os = "macos")]
            instance: &self.instance,
            log: Mutex::new(Some(log)),
        }))
    }
}

/// 播放、设备及监控服务共享一份已确认偏好，UI 不持有平台登录项。
pub(crate) struct Runtime {
    pub preferences: Preferences,
    pub writer: Writer,
    pub usage: Arc<UsageService>,
    pub login_launch: bool,
    pub isolated: bool,
    #[cfg(target_os = "macos")]
    instance: &'static macos_instance::Instance,
    log: Mutex<Option<WorkerGuard>>,
}

impl Runtime {
    /// 唤醒事件由 NSH 根持有，应用退出时自动取消。
    pub fn observe_activation(&self, reopen: impl Fn() + 'static) {
        #[cfg(target_os = "macos")]
        {
            let instance = self.instance;
            spawn(async move { instance.listen(reopen).await });
        }
        #[cfg(any(windows, target_os = "linux"))]
        spawn(async move {
            loop {
                let launch = nsh_core::element::next_second_instance().await;
                if !launch.args.iter().any(|arg| arg == AUTOSTART_ARGUMENT) {
                    reopen();
                }
            }
        });
    }

    /// 退出先提交待写入的桌宠设置和应用偏好，再释放日志。
    pub fn finish(&self, plan: PetShutdownPlan) {
        let Some(log) = self.log.lock().ok().and_then(|mut guard| guard.take()) else {
            return;
        };
        self.usage.finish_with_pet(plan);
        self.writer.finish();
        tracing::info!(event = "application_stopped");
        drop(log);
    }
}
