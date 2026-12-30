//! 托盘与设置页订阅同一份 NSH 登录项结果，窗口重新获得焦点时复读。

use nsh_core::{
    element::{
        Owner,
        desktop::{launch_at_login, set_launch_at_login},
    },
    prelude::*,
};

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod legacy;
#[cfg(test)]
mod tests;

/// 异步操作由应用根持有，切换页面不取消正在进行的用户请求。
#[derive(Clone)]
pub(super) struct Login {
    owner: Option<Owner>,
    enabled: Signal<Option<bool>>,
    busy: Signal<bool>,
    pub(super) failed: Signal<bool>,
}

impl Login {
    /// 只允许真实、非隔离的应用接触当前用户的登录项。
    pub(super) fn new(available: bool) -> Self {
        let item = Self {
            owner: available.then(Owner::current),
            enabled: signal(None),
            busy: signal(false),
            failed: signal(false),
        };
        item.refresh();
        item
    }

    /// 尚无系统回执时展示为关闭，控件暂不可用。
    pub(super) fn checked(&self) -> bool {
        self.enabled.get() == Some(true)
    }

    /// 托盘事件不携带目标值，按当前系统回执反向切换。
    pub(super) fn toggle(&self) {
        if let Some(enabled) = self.enabled.get_untracked() {
            self.set(!enabled);
        }
    }

    /// 未读回初始状态或正在更改时禁止重复提交。
    pub(super) fn disabled(&self) -> bool {
        self.busy.get() || self.enabled.get().is_none()
    }

    /// 进入设置、窗口激活和显式重试只读取系统状态。
    pub(super) fn refresh(&self) {
        self.request(None);
    }

    /// 只有用户操作可以更改登录项。
    pub(super) fn set(&self, next: bool) {
        if self.enabled.get_untracked() == Some(!next) {
            self.request(Some(next));
        }
    }

    /// NSH 串行执行平台操作。系统可能要求用户另行批准，不能直接回显目标值。
    fn request(&self, desired: Option<bool>) {
        let Some(owner) = &self.owner else { return };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        let state = self.clone();
        owner.run(|| {
            spawn(async move {
                let written = match desired {
                    Some(value) => set_launch_at_login(value).await.is_ok(),
                    None => true,
                };
                let current = launch_at_login().await;
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                let actual = if current {
                    Some(true)
                } else {
                    blocking(move || legacy::registered(written && desired == Some(false)))
                        .await
                        .ok()
                        .and_then(Result::ok)
                };
                #[cfg(windows)]
                let actual = Some(current);
                state.enabled.set(actual);
                state.failed.set(
                    !written
                        || actual.is_none()
                        || desired.is_some_and(|next| Some(next) != actual),
                );
                state.busy.set(false);
            });
        });
    }
}
