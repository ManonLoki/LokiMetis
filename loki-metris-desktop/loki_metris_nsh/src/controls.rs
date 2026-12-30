//! 统一 NSH 交互控件的样式、辅助名称和键盘行为。

use nsh_base::{ButtonElement, TabElement, TabsElement, button, input, switch, tab, tabs, theme};
use nsh_core::prelude::*;

/// 交互反馈统一使用短时过渡，系统减少动态效果时停止位移。
const CONTROL_MOTION: &str = "transition duration-[120ms] ease-out active:scale-[0.97] motion-reduce:transition-none motion-reduce:active:scale-100";

/// 页面操作的颜色语义由控件选择。
#[derive(Clone, Copy)]
pub(crate) enum Action {
    /// 常用操作。
    Standard,
    /// 此区域的主要操作。
    Primary,
    /// 删除、移除等需要确认的操作。
    Danger,
}

/// 操作按钮只由其自身处理鼠标、键盘和辅助功能事件。
pub(crate) fn action(
    label: impl IntoReactive<SharedString>,
    variant: Action,
    activate: impl Fn() + 'static,
) -> ButtonElement {
    let colors = match variant {
        Action::Standard => "bg-secondary text-secondary-foreground hover:bg-accent",
        Action::Primary => "bg-primary text-primary-foreground hover:opacity-90",
        Action::Danger => "bg-destructive text-destructive-foreground hover:opacity-90",
    };
    button()
        .app_class(format!(
            "h-9 px-3 rounded-lg flex-row items-center justify-center disabled:opacity-50 focus-visible:ring-2 focus-visible:ring-ring {colors} {CONTROL_MOTION}"
        ))
        .on_press(activate)
        .child(text(label).text_sm().font_weight(FontWeight::MEDIUM))
}

/// 通用表单输入，提示和辅助名称来自同一表单标签。
pub(crate) fn field(label: impl Fn() -> String + Copy + 'static, value: Signal<String>) -> Input {
    input()
        .app_class("h-9 w-full rounded-lg px-3 bg-card border border-input text-foreground text-sm focus:border-ring focus-visible:ring-2 focus-visible:ring-ring")
        .label(label)
        .placeholder(label)
        .value(value)
        .on_change(move |next: &str| value.set(next.to_owned()))
}

/// 受控开关始终展示上一次成功提交的值。
pub(crate) fn toggle(
    label: impl IntoReactive<SharedString>,
    checked: impl Fn() -> bool + 'static,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(bool) + 'static,
) -> impl IntoElement {
    switch()
        .app_class("flex-row items-center gap-3 min-h-9 rounded-md focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50")
        .track_class("w-10 h-6 rounded-full bg-input checked:bg-primary transition-colors duration-[120ms] motion-reduce:transition-none")
        .thumb_class("absolute left-0.5 top-0.5 w-5 h-5 rounded-full bg-background checked:translate-x-4 transition-transform duration-[180ms] motion-reduce:transition-none")
        .checked(checked)
        .disabled(disabled)
        .on_change(move |next: &bool| change(*next))
        .child(text(label).text_sm())
}

/// 选项条统一使用可用方向键切换焦点的 NSH 标签组。
pub(crate) fn segments() -> TabsElement {
    tabs()
        .app_class("self-start flex-row min-w-0 max-w-full gap-1 p-1 rounded-xl bg-muted border border-border")
        .indicator_style(|style| {
            style.top(px(4.0))
                .bottom(px(4.0))
                .rounded(px(8.0))
                .bg(move || theme().accent)
        })
}

/// 选项由调用方持有选中状态，内部保留原生辅助功能角色。
pub(crate) fn segment(
    label: impl IntoReactive<SharedString>,
    selected: impl Fn() -> bool + 'static,
    activate: impl Fn() + 'static,
) -> TabElement {
    tab()
        .app_class(format!("h-9 px-3 rounded-lg flex-row items-center justify-center hover:bg-secondary focus-visible:ring-2 focus-visible:ring-ring {CONTROL_MOTION}"))
        .selected(selected)
        .on_press(activate)
        .child(text(label).text_sm().font_weight(FontWeight::MEDIUM))
}

/// 下拉选择器与触发器同宽，标签、焦点和方向键由 NSH 管理。
pub(crate) fn select(
    label: String,
    items: Vec<nsh_base::SelectItem>,
    current: impl Fn() -> Option<SharedString> + Copy + 'static,
    change: impl Fn(Option<&str>) + 'static,
) -> impl IntoElement {
    let label: SharedString = label.into();
    let displayed = label.clone();
    let options = items.clone();
    nsh_base::select()
        .items(items)
        .value(current)
        .accessibility_label(label)
        .searchable(options.len() > 8)
        .popup_style(|style| {
            style
                .p_1()
                .rounded_lg()
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().popover)
                .shadow_md()
        })
        .item_class("px-3 py-2 rounded-md focus:bg-accent selected:font-semibold")
        .on_change(move |next: &Option<SharedString>| change(next.as_deref()))
        .trigger(
            view()
                .app_class(
                    "h-9 min-w-28 px-3 rounded-lg border border-input justify-center bg-card",
                )
                .child(
                    text(move || {
                        current()
                            .and_then(|id| {
                                options
                                    .iter()
                                    .find(|item| item.value == id)
                                    .map(|item| item.title.clone())
                            })
                            .unwrap_or_else(|| displayed.clone())
                    })
                    .text_sm(),
                ),
        )
}
