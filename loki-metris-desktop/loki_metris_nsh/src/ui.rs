//! 统一 NSH 面板、状态文字与原生对话框的展示语义。

use nsh_core::prelude::*;

/// 截止标签显示可读状态，颜色仅辅助说明。
pub(crate) fn badge(label: impl IntoReactive<SharedString>) -> View {
    view()
        .app_class("self-start flex-row items-center min-h-6 px-2 rounded-full bg-accent text-accent-foreground")
        .child(text(label).text_xs())
}

/// 暂藏的页面保留会话信号，视觉布局和辅助技术同时排除它。
pub(crate) fn conceal(view: View, hidden: impl Fn() -> bool + Copy + 'static) -> View {
    view.style_when(hidden, |style| style.hidden())
        .accessibility_elements_hidden(hidden)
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
