//! 调用列表保存稳定筛选、排序游标及增量分页。

use crate::controls::{self, Action};
use super::{Dashboard, Provider};
use crate::{
    format_tokens as number,
    locale::Locale,
    ui::{self, Card},
};
use loki_metris_core::{
    UsageCallFilters, UsageCallItem, UsageCallSortDirection, UsageCallSortField, UsageFilterOption,
};
use nsh_base::SelectItem;
use nsh_core::{ListViewport, prelude::*};

/// 每种筛选只向 core 提交服务已给出的稳定 ID。
#[derive(Clone, Copy)]
enum Filter {
    Model,
    Reasoning,
    Project,
    Thread,
    Root,
}

impl Filter {
    /// 映射根、项目、线程等字段的可见名称。
    fn label(self) -> &'static str {
        match self {
            Self::Model => "statistics.model",
            Self::Reasoning => "statistics.reasoning",
            Self::Project => "statistics.project",
            Self::Thread => "statistics.thread",
            Self::Root => "statistics.root",
        }
    }

    /// 读写字段使用同一枚举，避免检索筛选和显示筛选错位。
    fn field(self, filters: &mut UsageCallFilters) -> &mut Option<String> {
        match self {
            Self::Model => &mut filters.model,
            Self::Reasoning => &mut filters.reasoning_effort,
            Self::Project => &mut filters.project,
            Self::Thread => &mut filters.thread,
            Self::Root => &mut filters.root,
        }
    }
}

/// 严格按已知选项和分页游标操作，不在渲染层重新过滤数据。
pub(super) fn view(data: &Dashboard) -> View {
    let locale = data.session.locale;
    let pages = data.call_pages;
    let query = data.calls;
    let mut layout = nsh_core::element::view().gap_4();
    let Some(page) = pages.get() else {
        let state = data.observed.get();
        if state.as_ref().is_some_and(Result::is_err) {
            let dashboard = data.clone();
            return layout
                .child(ui::error(locale.text("calls.first_failed")))
                .child(
                    controls::action(
                        locale.label("dashboard.retry"),
                        Action::Standard,
                        move || dashboard.refresh(),
                    )
                    .self_start(),
                );
        }
        return layout.child(ui::caption(locale.text("calls.reading_first")));
    };
    let available = &page.available_filters;
    let mut filters = nsh_core::element::view().app_class("flex-row flex-wrap items-center gap-2");
    for (field, entries) in [
        (Filter::Model, &available.models),
        (Filter::Reasoning, &available.reasoning_efforts),
        (Filter::Project, &available.projects),
        (Filter::Thread, &available.threads),
        (Filter::Root, &available.roots),
    ] {
        filters = filters.child(filter(data, field, entries));
    }
    if data.observed.get().as_ref().is_some_and(Result::is_err) {
        let dashboard = data.clone();
        layout = layout
            .child(ui::error(locale.text("calls.next_retained")))
            .child(
                controls::action(
                    locale.label("calls.retry_next"),
                    Action::Standard,
                    move || dashboard.refresh(),
                )
                .self_start(),
            );
    }
    layout
        .child(
            ui::card(Card::Panel)
                .child(ui::heading(locale.text("calls.filters")))
                .child(filters.child(controls::action(
                    locale.label("calls.clear"),
                    Action::Standard,
                    move || {
                        query.update(|state| {
                            state.filters = UsageCallFilters::default();
                            state.cursor = None;
                        });
                    },
                ))),
        )
        .child(
            ui::card(Card::Panel)
                .child(ui::heading(locale.text("calls.table")))
                .child(columns(data))
                .child(
                    list(
                        move || pages.with(|page| page.as_ref().map_or(0, |page| page.items.len())),
                        move |at| {
                            let row = computed(move || {
                                pages.with(|page| {
                                    page.as_ref()
                                        .and_then(|page| page.items.get(at.index()).cloned())
                                })
                            });
                            dynamic(move || row.get().map(|row| line(locale, &row)))
                        },
                    )
                    .keys(move || {
                        pages.with(|page| {
                            page.as_ref().map_or_else(Vec::new, |page| {
                                page.items.iter().map(|row| row.id.clone()).collect()
                            })
                        })
                    })
                    .estimated_item_size(px(42.0))
                    .viewport(ListViewport::Parent)
                    .empty(ui::caption(locale.text("calls.empty_filtered"))),
                )
                .child(ui::caption(format!(
                    "{} / {}",
                    number::exact(page.items.len() as u64),
                    number::exact(page.total_count)
                )))
                .child(
                    controls::action(
                        locale.label("calls.load_more"),
                        Action::Standard,
                        move || {
                            if let Some(next_cursor) = pages.with_untracked(|page| {
                                page.as_ref().and_then(|page| page.next_cursor.clone())
                            }) {
                                query.update(|current| current.cursor = Some(next_cursor));
                            }
                        },
                    )
                    .disabled(move || {
                        pages.with(|page| {
                            page.as_ref().is_none_or(|page| page.next_cursor.is_none())
                        })
                    })
                    .self_start(),
                ),
        )
}

/// 保留同名选项消歧，清空时采用显式的全部选项。
fn filter(data: &Dashboard, field: Filter, entries: &[UsageFilterOption]) -> impl IntoElement {
    let locale = data.session.locale;
    let query = data.calls;
    let mut options = vec![SelectItem::new("", locale.text("dashboard.all"))];
    options.extend(entries.iter().map(|entry| {
        let label = entry.disambiguation_index.map_or_else(
            || entry.label.clone(),
            |index| format!("{} ({index})", entry.label),
        );
        SelectItem::new(entry.id.clone(), label)
    }));
    controls::select(
        locale.text(field.label()),
        options,
        move || {
            query
                .with(|state| field.field(&mut state.filters.clone()).clone())
                .map(SharedString::from)
        },
        move |value| {
            query.update(|state| {
                *field.field(&mut state.filters) =
                    value.filter(|value| !value.is_empty()).map(str::to_owned);
                state.cursor = None;
            })
        },
    )
}

/// 垂直排序被渲染为自己的可访问按钮。
fn columns(data: &Dashboard) -> View {
    let locale = data.session.locale;
    let query = data.calls;
    let mut row =
        nsh_core::element::view().app_class("flex-row items-center gap-2 border-b border-border");
    for (label, field) in [
        ("calls.time", Some(UsageCallSortField::OccurredAt)),
        ("statistics.agent", None),
        ("statistics.model", Some(UsageCallSortField::Model)),
        ("statistics.project", None),
        ("statistics.thread", None),
        (
            "statistics.reasoning",
            Some(UsageCallSortField::ReasoningEffort),
        ),
        ("statistics.input", Some(UsageCallSortField::InputTokens)),
        (
            "statistics.cached",
            Some(UsageCallSortField::CachedInputTokens),
        ),
        ("statistics.output", Some(UsageCallSortField::OutputTokens)),
        ("statistics.total", Some(UsageCallSortField::TotalTokens)),
    ] {
        row = row.child(match field {
            Some(field) => controls::action(locale.label(label), Action::Standard, move || {
                query.update(|state| {
                    state.sort_direction = if state.sort_field == field
                        && state.sort_direction == UsageCallSortDirection::Desc
                    {
                        UsageCallSortDirection::Asc
                    } else {
                        UsageCallSortDirection::Desc
                    };
                    state.sort_field = field;
                    state.cursor = None;
                });
            })
            .flex_1()
            .into_element(),
            None => ui::caption(locale.label(label))
                .flex_1()
                .p_2()
                .into_element(),
        });
    }
    row
}

/// 单元格保留精确数值、数据所属 Agent 与本地时间。
fn line(locale: Locale, item: &UsageCallItem) -> View {
    let seen = jiff::Timestamp::from_millisecond(item.occurred_at_epoch_ms)
        .ok()
        .map(|time| {
            time.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| locale.text("dashboard.unknown"));
    let provider = Provider::Local(Some(item.client)).label(locale);
    let mut row = nsh_core::element::view()
        .app_class("min-h-10 flex-row items-center gap-2 border-b border-border")
        .role(AccessibilityRole::Row);
    for value in [
        seen,
        provider,
        item.model_label.clone(),
        item.project_label.clone(),
        item.thread_label.clone(),
        item.reasoning_effort_label.clone(),
        number::exact(item.usage.input_tokens),
        item.usage
            .cached_input_tokens
            .map_or_else(|| locale.text("dashboard.not_provided"), number::exact),
        number::exact(item.usage.output_tokens),
        number::exact(item.usage.total_tokens),
    ] {
        row = row.child(
            text(value)
                .app_class("p-2 flex-1 text-xs tabular-nums")
                .role(AccessibilityRole::Cell)
                .selectable(true),
        );
    }
    row
}
