//! 用 NSH 测试引擎提供的登录项后端验证回读和隔离策略。

use super::*;
use nsh_core::{
    desktop::{LoginItemBackend, LoginItemStatus},
    element::Root,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

/// 模拟系统拒绝、等待批准和用户在系统设置中变更的情况。
#[derive(Default)]
struct Backend {
    enabled: AtomicBool,
    pending: AtomicBool,
    rejected: AtomicBool,
    writes: AtomicUsize,
}

impl LoginItemBackend for Backend {
    /// 只读测试状态。
    fn status(&self) -> io::Result<LoginItemStatus> {
        Ok(if self.enabled.load(Ordering::Relaxed) {
            LoginItemStatus::Enabled
        } else {
            LoginItemStatus::Disabled
        })
    }

    /// 系统允许应用提交，但批准可能发生在应用外。
    fn set(&self, enabled: bool) -> io::Result<LoginItemStatus> {
        self.writes.fetch_add(1, Ordering::Relaxed);
        if self.rejected.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if self.pending.load(Ordering::Relaxed) {
            return Ok(LoginItemStatus::RequiresApproval);
        }
        self.enabled.store(enabled, Ordering::Relaxed);
        self.status()
    }
}

/// 用两个独立入口共享登录项，同一事件重复请求只允许一次写入。
#[component]
fn LoginFixture() -> impl IntoElement {
    let item = Login::new(true);
    let isolated = Login::new(false);
    let toggle = item.clone();
    let refresh = item.clone();
    view()
        .child(text(move || {
            if item.busy.get() {
                "reading"
            } else if item.failed.get() {
                if item.enabled.get() == Some(true) {
                    "still-on"
                } else {
                    "still-off"
                }
            } else if item.enabled.get() == Some(true) {
                "confirmed-on"
            } else {
                "confirmed-off"
            }
        }))
        .child(
            nsh_base::button()
                .test_id("toggle")
                .on_press(move || {
                    let next = toggle.enabled.get_untracked() != Some(true);
                    toggle.set(next);
                    toggle.set(next);
                })
                .child(text("Toggle")),
        )
        .child(
            nsh_base::button()
                .test_id("refresh")
                .on_press(move || refresh.refresh())
                .child(text("Refresh")),
        )
        .child(
            nsh_base::button()
                .test_id("isolated")
                .on_press(move || {
                    isolated.refresh();
                    isolated.set(true);
                })
                .child(text("Isolated")),
        )
}

/// 写入未批准或失败时回显真实状态，重新聚焦能读到系统中的变更。
#[test]
fn login_item_follows_backend_not_the_requested_value() {
    let backend = Arc::new(Backend::default());
    let mut config = EngineConfig::new(Root::of::<LoginFixture>());
    config.login_item = Some(backend.clone());
    let mut app = Headless::start(config).unwrap();
    app.wait_for("confirmed-off").unwrap();
    app.press("id:isolated").unwrap();
    assert_eq!(backend.writes.load(Ordering::Relaxed), 0);
    backend.pending.store(true, Ordering::Relaxed);
    app.press("id:toggle").unwrap();
    app.wait_for("still-off").unwrap();
    assert_eq!(backend.writes.load(Ordering::Relaxed), 1);
    backend.pending.store(false, Ordering::Relaxed);
    backend.enabled.store(true, Ordering::Relaxed);
    app.press("id:refresh").unwrap();
    app.wait_for("confirmed-on").unwrap();
    backend.rejected.store(true, Ordering::Relaxed);
    app.press("id:toggle").unwrap();
    app.wait_for("still-on").unwrap();
    backend.rejected.store(false, Ordering::Relaxed);
    app.press("id:toggle").unwrap();
    app.wait_for("confirmed-off").unwrap();
    assert_eq!(backend.writes.load(Ordering::Relaxed), 3);
}
