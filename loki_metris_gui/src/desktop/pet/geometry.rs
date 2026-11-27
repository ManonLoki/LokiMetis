//! NSH 使用屏幕逻辑点，旧桌宠文件保存物理画布坐标。此处只做宿主换算。

use super::{Pet, receive};
use loki_metris_core::{
    PetLayout, PetOverlayPosition, PetSizeRange, PetWindowPreferences, pet_size_from_resize,
    pet_window_dimensions,
};
use nsh_core::{
    desktop::{Display, DisplayId, WindowFrame},
    element::desktop::{WindowRef, display, displays},
    prelude::*,
};
use std::time::{Duration, Instant};

pub(super) const HEADER: f32 = 32.0;
const SETTLE: Duration = Duration::from_millis(450);

/// 把当前工作区短边交给 core 计算单格尺寸范围。
pub(super) fn range(id: Option<DisplayId>, layout: PetLayout) -> PetSizeRange {
    let screen = id
        .and_then(display)
        .or_else(|| displays().into_iter().find(|screen| screen.primary));
    PetSizeRange::for_work_area(
        screen.map_or(f64::NAN, |screen| {
            f64::from(
                screen
                    .visible_bounds
                    .size
                    .width
                    .0
                    .min(screen.visible_bounds.size.height.0),
            )
        }),
        layout,
    )
}

/// 标题空间固定增加在 core 画布上方。
pub(super) fn dimensions(value: PetWindowPreferences, range: PetSizeRange) -> Size<Points> {
    let (width, height) = pet_window_dimensions(value.layout, range.constrain(value.pet_size));
    size(px(width as f32), px(height as f32 + HEADER))
}

/// 拖动、设置窗口和退出使用同一观察值。程序设置尺寸后等待原生状态稳定再识别用户拖拽。
pub(super) fn connect(state: Pet, window: WindowRef) {
    let Some(service) = state.service.clone() else {
        return;
    };
    spawn(async move {
        let mut requested = None;
        let mut current = None;
        let mut recorded = None;
        let mut stable_at = Instant::now();
        let mut native_resize = None;
        while !state.closing.get_untracked() {
            timer(Duration::from_millis(90)).await;
            let Some(actual) = window
                .state()
                .filter(|state| state.visible && !state.minimized)
            else {
                continue;
            };
            state.display.set(actual.display);
            let prefs = state.preferences.get_untracked();
            let range = range(actual.display, prefs.layout);
            let desired = dimensions(prefs, range);
            let bounds = actual.content_bounds;
            let scale = actual
                .display
                .and_then(display)
                .map_or(1.0, |screen| screen.scale_factor.max(1.0));
            if requested != Some(desired) {
                let initial = requested.is_none();
                let placement = initial
                    .then(|| {
                        restore(
                            state.position.get_untracked().or_else(|| {
                                state.initial.get_untracked().and_then(|(position, _)| position)
                            }),
                            actual.display,
                            prefs,
                        )
                    })
                    .flatten();
                let (origin, size) =
                    placement.map_or((None, desired), |(origin, size)| (Some(origin), size));
                window.set_bounds(frame(origin, size));
                requested = Some(size);
                stable_at = Instant::now();
                recorded = None;
                native_resize = None;
                continue;
            }
            if current != Some(bounds) {
                current = Some(bounds);
                stable_at = Instant::now();
                if recorded.is_some_and(|origin| origin != bounds.origin) {
                    state.position.set(position(bounds.origin, actual.display));
                }
            }
            if stable_at.elapsed() < SETTLE {
                continue;
            }
            if recorded != Some(bounds.origin) {
                let moved = recorded.replace(bounds.origin).is_some();
                if moved && let Some(point) = state.position.get_untracked() {
                    match receive(service.save_pet_position(point)).await {
                        Ok(_) => {
                            state.initial.set(Some((Some(point), 2)));
                            if state.position.get_untracked() == Some(point) {
                                state.position.set(None);
                            }
                        }
                        Err(error) => {
                            state.issue.set(Some(error));
                        }
                    }
                }
            }
            if differs(bounds.size, desired, scale)
                && native_resize != Some(bounds.size)
                && !state.busy.get_untracked()
            {
                native_resize = Some(bounds.size);
                let cell = pet_size_from_resize(
                    prefs.layout,
                    f64::from(bounds.size.width.0),
                    f64::from(bounds.size.height.0 - HEADER),
                    prefs.pet_size,
                    range,
                );
                if !prefs.locked && cell != range.constrain(prefs.pet_size) {
                    state.change(loki_metris_core::PetPreferenceChange::NativeSize(cell));
                } else {
                    window.set_bounds(frame(None, desired));
                    stable_at = Instant::now();
                }
            }
        }
    });
}

/// 按物理像素比较尺寸，容忍缩放量化后的等值。
fn differs(actual: Size<Points>, desired: Size<Points>, scale: f32) -> bool {
    (actual.width.0 * scale).round() != (desired.width.0 * scale).round()
        || (actual.height.0 * scale).round() != (desired.height.0 * scale).round()
}

/// 只构造本次需要写入的原生位置和尺寸字段。
fn frame(origin: Option<Point<Points>>, dimensions: Size<Points>) -> WindowFrame {
    WindowFrame {
        x: origin.map(|origin| origin.x),
        y: origin.map(|origin| origin.y),
        width: Some(dimensions.width),
        height: Some(dimensions.height),
        ..WindowFrame::default()
    }
}

/// 旧文件无屏幕 ID，只恢复映射到唯一可见工作区的位置。
fn restore(
    stored: Option<PetOverlayPosition>,
    current: Option<DisplayId>,
    prefs: PetWindowPreferences,
) -> Option<(Point<Points>, Size<Points>)> {
    let screens = displays();
    let native = native_origins();
    if let Some(position) = stored {
        let candidates: Vec<_> = screens
            .iter()
            .filter_map(|screen| {
                let (x, y) = screen_origin(screen, &native)?;
                let scale = screen.scale_factor.max(1.0);
                let origin = point(
                    px(screen.bounds.origin.x.0 + (position.x as f32 - x) / scale),
                    px(screen.bounds.origin.y.0 + (position.y as f32 - y) / scale - HEADER),
                );
                let extent = dimensions(prefs, range(Some(screen.id), prefs.layout));
                let area = screen.visible_bounds;
                (origin.x >= area.origin.x
                    && origin.y >= area.origin.y
                    && origin.x + extent.width <= area.origin.x + area.size.width
                    && origin.y + extent.height <= area.origin.y + area.size.height)
                    .then_some((origin, extent))
            })
            .collect();
        if let [only] = candidates.as_slice() {
            return Some(*only);
        }
    }
    let screen = screens
        .iter()
        .find(|screen| Some(screen.id) == current)
        .or_else(|| screens.iter().find(|screen| screen.primary))?;
    let extent = dimensions(prefs, range(Some(screen.id), prefs.layout));
    let area = screen.visible_bounds;
    Some((
        point(
            px((area.origin.x.0 + area.size.width.0 - extent.width.0 - 24.0).max(area.origin.x.0)),
            px(
                (area.origin.y.0 + area.size.height.0 - extent.height.0 - 24.0)
                    .max(area.origin.y.0),
            ),
        ),
        extent,
    ))
}

/// 从客户区逻辑坐标换算为旧文件的画布物理原点。
fn position(origin: Point<Points>, id: Option<DisplayId>) -> Option<PetOverlayPosition> {
    let screen = display(id?)?;
    let (x, y) = screen_origin(&screen, &native_origins())?;
    let scale = screen.scale_factor.max(1.0);
    Some(PetOverlayPosition {
        x: (x + (origin.x.0 - screen.bounds.origin.x.0) * scale).round() as i32,
        y: (y + (origin.y.0 + HEADER - screen.bounds.origin.y.0) * scale).round() as i32,
    })
}

/// 稳定屏幕标识与实际物理原点的对应表。
type NativeOrigins = Vec<(DisplayId, f32, f32)>;

/// 以平台使用的全局坐标约定读取每块屏幕的物理原点。
fn screen_origin(screen: &Display, native: &NativeOrigins) -> Option<(f32, f32)> {
    if cfg!(windows) {
        native
            .iter()
            .find(|(id, _, _)| *id == screen.id)
            .map(|(_, x, y)| (*x, *y))
    } else {
        let factor = screen.scale_factor.max(1.0);
        Some((
            screen.bounds.origin.x.0 * factor,
            screen.bounds.origin.y.0 * factor,
        ))
    }
}

#[cfg(not(windows))]
/// 提供当前平台恢复历史坐标所需的原生原点。
fn native_origins() -> NativeOrigins {
    Vec::new()
}

#[cfg(windows)]
/// 提供当前平台恢复历史坐标所需的原生原点。
fn native_origins() -> NativeOrigins {
    use windows::{
        Win32::{
            Foundation::{LPARAM, RECT},
            Graphics::Gdi::{
                DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC,
                HMONITOR, MONITORINFOEXW,
            },
            UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME,
        },
        core::{BOOL, PCWSTR},
    };

    /// 同步收集 NSH 同一设备键对应的 Win32 原生显示器位置。
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        buffer: LPARAM,
    ) -> BOOL {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: 系统同步回调传回有效的显示器句柄。结构头按 Win32 约定包含完整大小。
        if !unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) }.as_bool() {
            return true.into();
        }
        let mut device = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: szDevice 是 GetMonitorInfoW 写入的终止字符串，device 是可写的完整输出。
        let named = unsafe {
            EnumDisplayDevicesW(
                PCWSTR(info.szDevice.as_ptr()),
                0,
                &mut device,
                EDD_GET_DEVICE_INTERFACE_NAME,
            )
        }
        .as_bool();
        let name = if named && device.DeviceID[0] != 0 {
            &device.DeviceID[..]
        } else {
            &info.szDevice[..]
        };
        let name = String::from_utf16_lossy(
            &name[..name
                .iter()
                .position(|&value| value == 0)
                .unwrap_or(name.len())],
        );
        let rect = info.monitorInfo.rcMonitor;
        // SAFETY: 枚举调用期间独占此向量，指针由调用方原样通过 LPARAM 传入。
        unsafe { &mut *(buffer.0 as *mut NativeOrigins) }.push((
            DisplayId::from_name(name.as_bytes()),
            rect.left as f32,
            rect.top as f32,
        ));
        true.into()
    }

    let mut result = Vec::new();
    // SAFETY: EnumDisplayMonitors 同步调用 collect，result 在调用期间有效。
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut result as *mut NativeOrigins as isize),
        )
    };
    result
}
