//! NSH 按窗口 ID 保存浮窗位置。这里负责把原生尺寸换算成业务的单格大小。
use loki_metris_core::{
    PetLayout, PetSizeRange, PetWindowPreferences, pet_size_from_resize, pet_window_dimensions,
};
use nsh_core::{
    desktop::{DisplayId, WindowFrame, WindowPosition},
    element::desktop::{WindowRef, display, displays},
    prelude::*,
};
use std::time::Duration;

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

/// 首次显示在主显示器工作区右下角。已有位置时 NSH 优先使用其保存的窗口状态。
pub(super) fn initial(prefs: PetWindowPreferences) -> (WindowPosition, Size<Points>) {
    let screens = displays();
    let primary = screens
        .iter()
        .find(|screen| screen.primary)
        .or_else(|| screens.first());
    let extent = dimensions(prefs, range(primary.map(|screen| screen.id), prefs.layout));
    let Some(screen) = primary else {
        return (WindowPosition::Center, extent);
    };
    let area = screen.visible_bounds;
    let origin = point(
        area.origin.x + px((area.size.width.0 - extent.width.0 - 24.0).max(0.0)),
        area.origin.y + px((area.size.height.0 - extent.height.0 - 24.0).max(0.0)),
    );
    (WindowPosition::At(origin), extent)
}

/// 只跟踪 NSH 窗口和设置的变化。持续拖动时取消上一次延迟，稳定后再提交一次单格尺寸。
pub(super) fn connect(
    window: WindowRef,
    preferences: Signal<PetWindowPreferences>,
    display_id: Signal<Option<DisplayId>>,
    paused: impl Fn() -> bool + 'static,
    resize: impl Fn(u16) + Clone + 'static,
) {
    let requested = stored(None);
    let submitted = stored(None);
    effect(move || {
        let Some(actual) = window
            .state()
            .filter(|state| state.visible && !state.minimized)
        else {
            return;
        };
        display_id.set(actual.display);
        let prefs = preferences.get();
        let range = range(actual.display, prefs.layout);
        let desired = dimensions(prefs, range);
        let changed = requested.replace(Some(desired)) != Some(desired);
        let size = actual.content_bounds.size;
        let scale = actual
            .display
            .and_then(display)
            .map_or(1.0, |screen| screen.scale_factor.max(1.0));
        if !differs(size, desired, scale) {
            submitted.replace(None);
            return;
        }
        // 初始布局和控件更改由业务偏好决定，不能当作用户的原生拖动写回。
        if changed || prefs.locked {
            submitted.replace(None);
            fit(&window, desired);
            return;
        }
        if paused() {
            return;
        }
        // 保存失败时回退到已确认尺寸，不对同一次拖动重复提交。
        if submitted.get() == Some(size) {
            fit(&window, desired);
            return;
        }
        let window = window.clone();
        let resize = resize.clone();
        let pending = spawn(async move {
            timer(SETTLE).await;
            let cell = pet_size_from_resize(
                prefs.layout,
                f64::from(size.width.0),
                f64::from(size.height.0 - HEADER),
                prefs.pet_size,
                range,
            );
            if cell != range.constrain(prefs.pet_size) {
                submitted.replace(Some(size));
                resize(cell);
            } else {
                fit(&window, desired);
            }
        });
        cleanup(move || pending.cancel());
    });
}

/// 只改变尺寸，保留 NSH 还原或用户拖到的原点。
fn fit(window: &WindowRef, desired: Size<Points>) {
    window.set_bounds(WindowFrame {
        width: Some(desired.width),
        height: Some(desired.height),
        ..WindowFrame::default()
    });
}

/// 按物理像素比较尺寸，容忍缩放量化后的等值。
fn differs(actual: Size<Points>, desired: Size<Points>, scale: f32) -> bool {
    (actual.width.0 * scale).round() != (desired.width.0 * scale).round()
        || (actual.height.0 * scale).round() != (desired.height.0 * scale).round()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        element::{
            Root,
            desktop::{current_window, window},
        },
        platform::Os,
    };
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    /// 测试窗复用实际的尺寸订阅，记录每次提交的单格大小。
    #[component]
    fn ResizeFixture() -> impl IntoElement {
        let prefs = signal(PetWindowPreferences::default());
        let submitted = signal(Vec::<u16>::new());
        let display = signal(None);
        let initial = prefs.get_untracked();
        window()
            .id("pet")
            .default_size(dimensions(initial, range(None, initial.layout)))
            .content(move || {
                let window = current_window();
                connect(
                    window.clone(),
                    prefs,
                    display,
                    || false,
                    move |cell| {
                        submitted.update(|cells| cells.push(cell));
                        prefs.update(|value| value.pet_size = cell);
                    },
                );
                let resize = move |id: &'static str, pet_size| {
                    let window = window.clone();
                    let value = PetWindowPreferences {
                        pet_size,
                        ..initial
                    };
                    view()
                        .test_id(id)
                        .on_press(move || {
                            fit(&window, dimensions(value, range(None, value.layout)));
                        })
                        .child(text(id))
                };
                view()
                    .child(resize("smaller", 71))
                    .child(resize("larger", 78))
                    .child(
                        view()
                            .test_id("lock")
                            .on_press(move || prefs.update(|value| value.locked = true))
                            .child(text("Lock")),
                    )
                    .child(text(move || format!("cells={:?}", submitted.get())))
            })
    }

    /// 拖动停止前不提交，锁定后原生缩放回到已保存尺寸。
    #[test]
    fn resize_events_commit_once_after_settling_and_respect_lock() {
        let mut config =
            EngineConfig::new(crate::manifest::configure_root(Root::of::<ResizeFixture>()));
        config.environment.os = Os::MacOs;
        let mut app = Headless::start(config).unwrap();
        app.settle();
        app.press("id:smaller").unwrap();
        app.wait(Duration::from_millis(155)).unwrap();
        app.press("id:larger").unwrap();
        app.wait(Duration::from_millis(330)).unwrap();
        assert!(app.shows("cells=[]"), "{:?}", app.screen().texts());
        app.wait(Duration::from_millis(200)).unwrap();
        assert!(app.shows("cells=[78]"), "{:?}", app.screen().texts());
        let saved = app
            .window_state("pet")
            .unwrap()
            .unwrap()
            .content_bounds
            .size;
        app.press("id:lock").unwrap();
        app.press("id:smaller").unwrap();
        app.wait(SETTLE + SETTLE).unwrap();
        assert_eq!(
            app.window_state("pet")
                .unwrap()
                .unwrap()
                .content_bounds
                .size,
            saved
        );
        assert!(app.shows("cells=[78]"));
    }
}
