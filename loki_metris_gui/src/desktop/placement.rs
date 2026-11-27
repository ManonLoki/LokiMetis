//! 将 NSH 的屏幕点转换为 core 的屏内窗口位置。

use crate::{preferences::Preferences, runtime::Runtime};
use loki_metris_core::window_placement::{
    WindowDipPoint, WindowDipRect, WindowDipSize, WindowDisplayArea, WindowDisplaySelection,
    WindowFrameInsets, WindowPlacementRequest, WindowPlacementRole, capture_window_state,
    restore_window_placement,
};
use nsh_core::{
    desktop::{Display, WindowMode, WindowPlacement, WindowState},
    element::desktop::{WindowRef, displays},
    prelude::*,
};
use std::sync::Arc;

/// 对每个获得真实尺寸的主窗只执行一次初始位置恢复。
pub(super) fn connect(
    window: &WindowRef,
    runtime: Arc<Runtime>,
    preferences: Preferences,
    tray_ready: Signal<bool>,
) {
    let start_hidden = runtime.login_launch;
    let initialized = stored(false);
    let handle = window.clone();
    let previous = stored(None::<WindowState>);
    let activation = runtime.clone();
    window.on_focus_change(move |focused| {
        if focused {
            activation.reload_autostart();
            activation.usage.refresh_today();
        }
    });
    effect(move || {
        let Some(state) = handle.state() else { return };
        if !state.visible || state.minimized {
            return;
        }
        if !initialized.replace(true) {
            if let Some(placement) = restore(&preferences, &state) {
                handle.set_placement(placement);
            }
            return;
        }
        if previous.replace(Some(state)) == Some(state) || state.mode == WindowMode::FullScreen {
            return;
        }
        remember(&runtime, &state);
    });
    let handle = window.clone();
    if start_hidden {
        // 仅已可恢复的托盘入口才隐藏正常窗口。
        let hidden = stored(false);
        effect(move || {
            if tray_ready.get() && !hidden.replace(true) {
                handle.hide();
            }
        });
    }
}

/// 将 NSH 的稳定屏幕标识和安全工作区交给 core。
fn model(display: &Display) -> WindowDisplayArea {
    WindowDisplayArea {
        key: key(display),
        work_area: WindowDipRect {
            origin: within(display.visible_bounds.origin, display),
            size: dip_size(display.visible_bounds.size),
        },
        scale: f64::from(display.scale_factor),
        primary: display.primary,
    }
}

/// OpenWindow 报告的 ID 跨启动稳定，并需与历史 V2 兼容存储。
fn key(display: &Display) -> String {
    format!("nsh:{}", display.id.0)
}

/// Windows 旧文件保存的是显示器接口路径，NSH 使用同一路径的稳定哈希。
#[cfg(windows)]
fn migrate_saved_display(state: &mut loki_metris_core::window_placement::WindowStateV2, displays: &[Display]) {
    if state.display_key.starts_with("nsh:") { return; }
    let legacy = nsh_core::desktop::DisplayId::from_name(state.display_key.as_bytes());
    if let Some(display) = displays.iter().find(|display| display.id == legacy) {
        state.display_key = key(display);
    }
}

/// 不使用设备倍率缩放已经处于逻辑点坐标空间的原点。
fn within(point: Point<Points>, display: &Display) -> WindowDipPoint {
    WindowDipPoint {
        x: f64::from(point.x.0 - display.bounds.origin.x.0),
        y: f64::from(point.y.0 - display.bounds.origin.y.0),
    }
}

/// 统一转成 core 使用的内容尺寸。
fn dip_size(size: Size<Points>) -> WindowDipSize {
    WindowDipSize {
        width: f64::from(size.width.0),
        height: f64::from(size.height.0),
    }
}

/// 当前窗口报告外框与内容区，两者间距进入 core 的夹紧计算。
fn insets(state: &WindowState) -> WindowFrameInsets {
    let outer = state.bounds;
    let content = state.content_bounds;
    let left = (content.origin.x.0 - outer.origin.x.0).max(0.0);
    let top = (content.origin.y.0 - outer.origin.y.0).max(0.0);
    WindowFrameInsets {
        left: f64::from(left),
        top: f64::from(top),
        right: f64::from((outer.size.width.0 - content.size.width.0 - left).max(0.0)),
        bottom: f64::from((outer.size.height.0 - content.size.height.0 - top).max(0.0)),
    }
}

/// 同时读取旧尺寸与新保存格式，实际放置由 NSH 执行原生读回。
fn restore(saved: &Preferences, state: &WindowState) -> Option<WindowPlacement> {
    let screens = displays();
    let screens_model = screens.iter().map(model).collect::<Vec<_>>();
    let current = screens
        .iter()
        .find(|display| Some(display.id) == state.display)
        .map(key);
    #[cfg(windows)]
    let migrated = saved.window_state_v2.clone().map(|mut state| {
        migrate_saved_display(&mut state, &screens);
        state
    });
    #[cfg(windows)]
    let saved_window = migrated.as_ref();
    #[cfg(not(windows))]
    let saved_window = saved.window_state_v2.as_ref();
    let frame_insets = insets(state);
    let mut legacy_content_size = saved.bounds.map(|[_, _, width, height]| WindowDipSize {
        width: f64::from(width),
        height: f64::from(height),
    });
    if legacy_content_size.is_none() {
        legacy_content_size = Some(dip_size(state.content_bounds.size));
    }
    let placement = restore_window_placement(
        &screens_model,
        WindowDisplaySelection {
            pointer: None,
            current: current.as_deref(),
        },
        WindowPlacementRequest {
            role: WindowPlacementRole::Main,
            saved: saved_window,
            legacy_content_size,
            legacy_maximized: saved.maximized,
            frame_insets,
        },
    )?;
    let screen = screens
        .iter()
        .find(|display| key(display) == placement.display_key)?;
    let origin = point(
        px(screen.bounds.origin.x.0 + placement.origin.x as f32),
        px(screen.bounds.origin.y.0 + placement.origin.y as f32),
    );
    let outer_size = size(
        px((placement.content_size.width + frame_insets.left + frame_insets.right) as f32),
        px((placement.content_size.height + frame_insets.top + frame_insets.bottom) as f32),
    );
    let mode = if placement.maximized {
        WindowMode::Maximized
    } else {
        WindowMode::Normal
    };
    Some(WindowPlacement::new(mode, Bounds::new(origin, outer_size)))
}

/// 最大化只保存标志，普通几何采用 NSH 记录的可还原位置。
fn remember(runtime: &Runtime, state: &WindowState) {
    let Some(screen) = displays()
        .into_iter()
        .find(|display| Some(display.id) == state.display)
    else {
        return;
    };
    let normal = state.placement.bounds;
    let edge = insets(state);
    let normal_size = WindowDipSize {
        width: f64::from(normal.size.width.0) - edge.left - edge.right,
        height: f64::from(normal.size.height.0) - edge.top - edge.bottom,
    };
    let maximized = state.mode == WindowMode::Maximized;
    if let Some(record) = capture_window_state(
        &model(&screen),
        within(normal.origin, &screen),
        normal_size,
        edge,
        maximized,
    ) {
        runtime.writer.save_window_v2(
            Some([
                normal.origin.x.0,
                normal.origin.y.0,
                normal_size.width as f32,
                normal_size.height as f32,
            ]),
            maximized,
            record,
        );
    }
}
