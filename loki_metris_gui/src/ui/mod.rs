//! 品牌控件在此接入 NSH 的键盘、焦点与辅助功能语义。

pub(crate) mod locale;
pub(crate) mod media;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nsh_base::{ButtonElement, TabElement, TabsElement, button, input, switch, tab, tabs, theme};
use nsh_core::{element::ImageSrc, prelude::*};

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

/// 截止标签显示可读状态，颜色仅辅助说明。
pub(crate) fn badge(label: impl IntoReactive<SharedString>) -> View {
    view()
        .app_class("self-start flex-row items-center min-h-6 px-2 rounded-full bg-accent text-accent-foreground")
        .child(text(label).text_xs())
}

/// 通用表单输入，提示和辅助名称来自同一表单标签。
pub(crate) fn field(label: impl IntoReactive<String>, value: Signal<String>) -> Input {
    input()
        .app_class("h-9 w-full rounded-lg px-3 bg-card border border-input text-foreground text-sm focus:border-ring focus-visible:ring-2 focus-visible:ring-ring")
        .placeholder(label)
        .value(value)
        .on_change(move |next: &str| value.set(next.to_owned()))
}

/// 暂藏的页面保留会话信号，视觉布局和辅助技术同时排除它。
pub(crate) fn conceal(view: View, hidden: impl Fn() -> bool + Copy + 'static) -> View {
    view.style_when(hidden, |style| style.hidden())
        .accessibility_elements_hidden(hidden)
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

/// 一级卡片用于关键指标，二级卡片作为工作面板，三级用于明细。
#[derive(Clone, Copy)]
pub(crate) enum Card {
    /// 当前对象或核心指标。
    Primary,
    /// 工作面板。
    Panel,
    /// 面板内部的明细项。
    Detail,
}

/// 卡片只提供视觉层级，按钮、选择器及链接拥有各自的交互。
pub(crate) fn card(kind: Card) -> View {
    let style = match kind {
        Card::Primary => "bg-card border-primary border-t-2 rounded-2xl p-5 gap-3 shadow-sm",
        Card::Panel => "bg-card border-border rounded-2xl p-4 gap-3",
        Card::Detail => "bg-muted border-border rounded-xl p-3 gap-2",
    };
    view().app_class(format!("min-w-0 border {style}"))
}

/// 面板标题具有可被辅助技术识别的标题角色。
pub(crate) fn heading(label: impl IntoReactive<SharedString>) -> Text {
    text(label)
        .app_class("text-xl font-semibold leading-snug")
        .role(AccessibilityRole::Header)
}

/// 辅助文案保留正文对比度和行高。
pub(crate) fn caption(label: impl IntoReactive<SharedString>) -> Text {
    text(label).app_class("text-sm text-muted-foreground leading-snug")
}

/// 错误放在发起操作的同一区域，辅助技术通过状态角色读取。
pub(crate) fn error(label: impl IntoReactive<SharedString>) -> Text {
    text(label)
        .app_class("text-sm text-destructive")
        .role(AccessibilityRole::Alert)
}

/// 原生确认面板中只有明确选择确认才返回 true。
pub(crate) async fn confirm(
    title: String,
    message: String,
    cancel: String,
    accept: String,
) -> bool {
    nsh_base::alert_dialog()
        .title(title)
        .description(message)
        .cancel("cancel", cancel)
        .destructive("confirm", accept)
        .show()
        .await
        .is_ok_and(|response| response.action.as_deref() == Some("confirm"))
}

/// 图片内容来自内嵌资源或服务验证过的文件，MIME 类型由调用点固定。
pub(crate) fn encoded_image(kind: &'static str, bytes: &[u8]) -> ImageSrc {
    ImageSrc::from(format!("data:{kind};base64,{}", STANDARD.encode(bytes)))
}
