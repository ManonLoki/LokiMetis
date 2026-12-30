//! 原生桌宠窗口负责展示、鼠标穿透、拖动和键盘操作。

use crate::controls::{self, Action};
use super::{Pet, geometry, today};
use crate::{
    desktop::monitor::error_text,
    ui::{self, Card},
};
use loki_metris_core::{PetLayout, PetPreferenceChange, PetSizeRange, PetWindowPreferences};
use nsh_base::SliderValue;
use nsh_core::{
    ContextMenuEvent, KeyEvent, MouseEvent, ResizeMode, WheelEvent,
    desktop::{WindowAttributes, WindowFrameStyle, WindowKind, WindowLevel, WindowPointerEvents},
    element::desktop::{current_window, window as native_window},
    prelude::*,
};
use std::time::{Duration, Instant};

/// 用 NSH 原生属性应用浮窗几何、置顶和输入方式。
pub(super) fn overlay(state: Pet) -> impl IntoElement {
    let preferences = state.preferences;
    let display = state.display;
    let visible = state.visible;
    let locale = state.locale;
    let (position, size) = geometry::initial(preferences.get_untracked());
    native_window()
        .id("pet")
        .restore_bounds(true)
        .default_position(position)
        .kind(WindowKind::Panel)
        .open(visible)
        .title(locale.label("monitor.pet.settingsTitle"))
        .default_size(size)
        .attributes(move || {
            let value = preferences.get();
            let range = geometry::range(display.get(), value.layout);
            let mut attributes = WindowAttributes::for_kind(WindowKind::Panel);
            attributes.title = None;
            attributes.frame = Some(WindowFrameStyle::None);
            attributes.transparent = Some(true);
            attributes.shadow = Some(false);
            attributes.resizable = Some(!value.locked);
            attributes.movable = Some(!value.locked);
            attributes.close_on_press = Some(false);
            attributes.level = Some(if value.always_on_top {
                WindowLevel::Floating
            } else {
                WindowLevel::Normal
            });
            attributes.pointer_events = Some(if value.mouse_passthrough {
                WindowPointerEvents::None
            } else {
                WindowPointerEvents::Auto
            });
            attributes.min_size = Some(Some(geometry::dimensions(
                value,
                PetSizeRange {
                    min: range.min,
                    max: range.min,
                },
            )));
            attributes.max_size = Some(Some(geometry::dimensions(
                PetWindowPreferences {
                    pet_size: range.max,
                    ..value
                },
                range,
            )));
            attributes
        })
        .on_close_press(move |_| visible.set(false))
        .on_open_change(move |change| {
            if !change.open {
                visible.set(false);
            }
        })
        .content(move || {
            let resize = state.clone();
            let busy = state.busy;
            let closing = state.closing;
            geometry::connect(
                current_window(),
                preferences,
                display,
                move || closing.get() || busy.get(),
                move |cell| resize.change(PetPreferenceChange::NativeSize(cell)),
            );

            surface(state.clone())
        })
}

/// 把摘要、当前位置图片和分页控件映射到固定画布。
fn surface(state: Pet) -> View {
    let date = state.today;
    let prefs = state.preferences;
    let page = state.page;
    let gallery = state.gallery;
    let locale = state.locale;
    let settings = state.clone();
    let keys = state.clone();
    let wheel = state.clone();
    let previous = state.clone();
    let next = state.clone();
    let options = state.clone();
    let display = state.display;
    let last_wheel = stored(None::<Instant>);
    let hover = signal(false);
    let focused = signal(false);
    let window = current_window();
    window.on_focus_change(move |focus| focused.set(focus));
    let narrow = move || {
        geometry::dimensions(
            prefs.get(),
            geometry::range(display.get(), prefs.get().layout),
        )
        .width
        .0 < 200.0
    };
    let drag = move || prefs.with(|value| !value.locked && !value.mouse_passthrough);
    view().app_class("w-full h-full relative")
        .label(move || {
            let current = page.get();
            nsh_core::t!("monitor.pet.shellAria", locale = locale.code(), page = (current.page_index + 1), pages = current.page_count)
        })
        .on_mouse_enter(move |_: &MouseEvent| hover.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hover.set(false))
        .on_context_menu(move |_: &ContextMenuEvent| settings.show_settings())
        .on_key_down(move |event: &KeyEvent| match event.key.as_ref() {
            "ArrowLeft" => keys.change(PetPreferenceChange::TurnPage(-1)),
            "ArrowRight" => keys.change(PetPreferenceChange::TurnPage(1)),
            "ContextMenu" => keys.show_settings(),
            "F10" if event.modifiers.shift => keys.show_settings(),
            _ => {},
        })
        .on_wheel(move |event: &WheelEvent| {
            let (_, vertical) = event.delta.xy();
            if vertical == 0.0 || last_wheel.with(|last| last.is_some_and(|last| last.elapsed() < Duration::from_millis(220))) { return; }
            last_wheel.replace(Some(Instant::now()));
            wheel.change(if event.modifiers.ctrl || event.modifiers.cmd { PetPreferenceChange::ResizeStep(vertical < 0.0) }
                else { PetPreferenceChange::TurnPage(if vertical < 0.0 { -1 } else { 1 }) });
        })
        .child(view().app_class("w-full items-center justify-center rounded-lg bg-card px-1")
            .h(px(geometry::HEADER)).flex_shrink_0().window_drag(drag)
            .child(text(move || today::labels(date.get(), locale.code(), narrow()).0).app_class("text-xs font-semibold tabular-nums truncate")
                .label(move || today::labels(date.get(), locale.code(), narrow()).1)))
        .child(view().flex_1().min_h_0().window_drag(drag).child(dynamic(move || {
            let page = page.get();
            let (rows, columns) = page.layout.dimensions();
            let current = gallery.get();
            let mut matrix = view().app_class("w-full h-full");
            for row in 0..rows {
                let mut line = view().w_full().flex_row().flex_1().min_h_0();
                for column in 0..columns {
                    let tile = page.slots.get(row * columns + column).and_then(|slot| slot.tile.as_ref());
                    let asset = tile.and_then(|tile| tile.image_key.as_ref()).and_then(|key| current.as_ref().and_then(|gallery| {
                        let item = gallery.gallery.images.iter().find(|item| &item.id == key)?;
                        Some((item, gallery.bytes.get(key)?))
                    }));
                    let mut cell = view().app_class("relative flex-1 min-w-0 h-full items-center justify-center overflow-hidden");
                    if let Some((item, bytes)) = asset {
                        cell = cell.child(crate::media::gallery_image(item.format, bytes.clone(),
                            tile.map_or_else(|| item.filename.clone(), |tile| format!("{} {}", tile.name, tile.content)), true));
                    } else if !page.page_has_image {
                        let alt = tile.map_or_else(|| "LokiMetris".to_owned(), |tile| tile.name.clone());
                        cell = cell.child(logo(alt));
                    }
                    if let Some(tile) = tile.filter(|tile| !tile.content.is_empty()) {
                        cell = cell.child(text(tile.content.clone()).app_class("absolute bottom-0 inset-x-0 text-center text-xs py-1 px-1 bg-card truncate"));
                    }
                    line = line.child(cell);
                }
                matrix = matrix.child(line);
            }
            matrix
        })))
        .child(view().app_class("absolute inset-x-0 bottom-0 flex-row items-center justify-center gap-1 bg-card rounded-lg h-7")
            .style_when(move || prefs.with(|value| value.mouse_passthrough) || !(hover.get() || focused.get()), |style| style.hidden())
            .child(control("‹", locale.label("monitor.pet.previousPage"), move || previous.change(PetPreferenceChange::TurnPage(-1))))
            .child(control("⋯", locale.label("monitor.pet.settingsTitle"), move || options.show_settings()))
            .child(control("›", locale.label("monitor.pet.nextPage"), move || next.change(PetPreferenceChange::TurnPage(1)))))
}

/// 在无图片页中复用品牌素材。
fn logo(label: String) -> impl IntoElement {
    use std::sync::OnceLock;
    static LOGO: OnceLock<nsh_core::element::ImageSrc> = OnceLock::new();
    image(
        LOGO.get_or_init(|| {
            crate::media::encoded_image("image/png", include_bytes!("../../../assets/logo.png"))
        })
        .clone(),
    )
    .app_class("w-10 h-10 opacity-60")
    .object_fit(ResizeMode::Contain)
    .label(label)
}

/// 小面积的分页与设置按钮提供完整辅助名称。
fn control(
    symbol: &'static str,
    label: impl Fn() -> String + 'static,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    nsh_base::button().app_class("w-4 h-6 items-center justify-center rounded-md hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring")
        .accessibility_label(move || Some(SharedString::from(label()))).on_press(action)
        .child(text(symbol).app_class("text-sm font-semibold"))
}

/// 独立配置窗与浮窗共用已确认的设置。
pub(super) fn settings(state: Pet, reopen: impl Fn() + Copy + 'static) -> impl IntoElement {
    let open = state.settings;
    let locale = state.locale;
    native_window()
        .id("pet-settings")
        .kind(WindowKind::Dialog)
        .open(open)
        .title(locale.label("monitor.pet.settingsTitle"))
        .default_size(size(px(490.0), px(480.0)))
        .on_open_change(move |change| {
            if !change.open {
                open.set(false);
            }
        })
        .content(move || settings_view(state.clone(), reopen))
}

/// 尺寸拖动在结束时提交，其他选择按字段保存。
fn settings_view(state: Pet, reopen: impl Fn() + Copy + 'static) -> impl IntoElement {
    let prefs = state.preferences;
    let locale = state.locale;
    let display = state.display;
    let issue = state.issue;
    let visible = state.visible;
    let open = state.settings;
    let busy = state.busy;
    let ready = state.ready;
    let disabled = move || busy.get() || !ready.get();
    let mut layouts = controls::segments().flex_wrap();
    for layout in [
        PetLayout::Single,
        PetLayout::Row,
        PetLayout::Column,
        PetLayout::Row3,
        PetLayout::Column3,
        PetLayout::Grid,
    ] {
        let (rows, columns) = layout.dimensions();
        let state = state.clone();
        layouts = layouts.child(controls::segment(
            format!("{rows} × {columns}"),
            move || prefs.get().layout == layout,
            move || state.change(PetPreferenceChange::Layout(layout)),
        ));
    }
    let size_edit = signal(None::<u16>);
    let range = move || geometry::range(display.get(), prefs.get().layout);
    let value = move || {
        size_edit
            .get()
            .unwrap_or_else(|| range().constrain(prefs.get().pet_size))
    };
    let resize = state.clone();
    let top = state.clone();
    let lock = state.clone();
    let mouse = state.clone();
    let visibility = state.clone();
    scroll().flex_1().child(view().app_class("p-5 gap-4 bg-background text-foreground")
        .child(ui::heading(locale.label("monitor.pet.settingsTitle")))
        .child(ui::card(Card::Panel)
            .child(ui::caption(locale.label("monitor.pet.layout"))).child(layouts)
            .child(ui::caption(move || format!("{} · {}", locale.text("monitor.pet.size"),
                nsh_core::t!("monitor.pet.pixels", locale = locale.code(), size = value()))))
            .child(nsh_base::slider().value(move || Some(SliderValue::Single(f64::from(value()))))
                .min(move || f64::from(range().min)).max(move || f64::from(range().max)).disabled(disabled)
                .track_class("w-full h-6 justify-center").indicator_class("h-1.5 rounded-full bg-muted")
                .range_class("rounded-full bg-primary").thumb_class("size-4 rounded-full border border-input bg-card focus:ring-2 focus:ring-ring")
                .accessibility_label(locale.text("monitor.pet.size"))
                .on_change(move |value: &SliderValue| size_edit.set(Some(value.start() as u16)))
                .on_change_end(move |value: &SliderValue| { size_edit.set(None); resize.change(PetPreferenceChange::Size(value.start() as u16)); }))
            .child(ui::caption(locale.label("monitor.pet.settingsHint"))))
        .child(ui::card(Card::Panel)
            .child(controls::toggle(locale.label("monitor.pet.alwaysOnTop"), move || prefs.get().always_on_top, disabled, move |value| top.change(PetPreferenceChange::AlwaysOnTop(value))))
            .child(controls::toggle(locale.label("monitor.pet.lockPositionSize"), move || prefs.get().locked, disabled, move |value| lock.change(PetPreferenceChange::Locked(value))))
            .child(controls::toggle(locale.label("monitor.pet.mousePassthrough"), move || prefs.get().mouse_passthrough, disabled, move |value| mouse.change(PetPreferenceChange::MousePassthrough(value))))
            .child(when(move || prefs.get().mouse_passthrough, move || ui::caption(locale.label("monitor.pet.mousePassthroughHint")))))
        .child(dynamic(move || issue.get().map(|error| ui::error(error_text(locale, &error)))))
        .child(view().app_class("flex-row flex-wrap gap-2 justify-end")
            .child(controls::action(locale.label("monitor.pet.returnMain"), Action::Standard, move || { reopen(); open.set(false); }))
            .child(controls::action(move || locale.text(if visible.get() { "tray.hide_pet_overlay" } else { "tray.show_pet_overlay" }), Action::Standard,
                move || visibility.toggle()).disabled(move || !ready.get()))
            .child(controls::action(locale.label("about.close"), Action::Primary, move || open.set(false))))
    )
}
