//! 分组表格、账户读取和原生趋势图共享已聚合的数据快照。

use crate::controls::{self, Action};
use super::{Dashboard, Provider};
use crate::{
    format_tokens as tokens,
    locale::Locale,
    ui::{self, Card},
};
use loki_metris_core::{
    LocalUsageWindow, SourceClientKind, UsageChartDimension, UsageChartPage, UsageDimension,
    UsageGroupDisplay, UsageStatisticsPage, WorkBuddyModelUsageWindow, WorkBuddyStatisticsSnapshot,
    WorkBuddyWindowAggregate,
    cursor_usage::{CursorUsageSummary, ReportedTokens},
};
use nsh_base::plot::{Curve, grid, line, plot};
use nsh_core::{
    element::{RowAccessor, Rows},
    prelude::*,
};

/// 指标卡展示格式化值，复制动作仍使用精确的原始整数。
pub(super) fn metric(
    label: String,
    value: String,
    exact: Option<u64>,
    locale: crate::locale::Locale,
) -> View {
    let mut item = ui::card(Card::Primary)
        .flex_1()
        .child(ui::caption(label))
        .child(text(value).app_class("font-semibold text-4xl tabular-nums"));
    if let Some(exact) = exact {
        item = item.child(
            controls::action(
                locale.label("dashboard.copy"),
                Action::Standard,
                move || {
                    drop(nsh_core::element::set_clipboard_text(exact.to_string()));
                },
            )
            .self_start(),
        );
    }
    item
}

/// 分组筛选与表头随本地使用窗口轮换，模型及缺失项用 core 事实。
pub(super) fn statistics(
    data: &Dashboard,
    page: &UsageStatisticsPage,
    models: Option<&WorkBuddyModelUsageWindow>,
) -> View {
    let locale = data.session.locale;
    let total = &page.fact.value;
    let group = data.group;
    let mut options = controls::segments();
    for (dimension, label) in dimensions() {
        if dimension == UsageDimension::ReasoningEffort && !supports_reasoning(data.provider.get())
        {
            continue;
        }
        options = options.child(controls::segment(
            locale.label(label),
            move || group.get() == dimension,
            move || group.set(dimension),
        ));
    }
    let daily = page.daily_buckets.iter().map(|day| {
        vec![
            day.local_date.clone(),
            tokens::exact(day.measure.call_count),
            tokens::exact(day.measure.tokens.total_tokens),
            tokens::exact(day.measure.tokens.input_tokens),
            tokens::exact(day.measure.tokens.output_tokens),
        ]
    });
    let mut section = view()
        .gap_4()
        .child(options)
        .child(
            view()
                .app_class("flex-row gap-4")
                .child(metric(
                    locale.text("statistics.unique_calls"),
                    tokens::exact(total.call_count),
                    None,
                    locale,
                ))
                .child(metric(
                    locale.text("statistics.unique_threads"),
                    tokens::exact(total.thread_count),
                    None,
                    locale,
                ))
                .child(metric(
                    locale.text("dashboard.tokens"),
                    tokens::compact(total.tokens.total_tokens),
                    Some(total.tokens.total_tokens),
                    locale,
                )),
        )
        .child(table(
            locale,
            "statistics.daily",
            &[
                "statistics.date",
                "statistics.calls",
                "statistics.total",
                "statistics.input",
                "statistics.output",
            ],
            daily,
        ))
        .child(groups(
            locale,
            page.groups.iter().chain(page.remainder.iter()),
        ));
    if let Some(models) = models {
        section = section.child(table(
            locale,
            "statistics.actual_models",
            &[
                "statistics.model",
                "statistics.requests",
                "statistics.total",
                "statistics.credits",
            ],
            models.groups.iter().map(|model| {
                vec![
                    model
                        .model
                        .clone()
                        .unwrap_or_else(|| locale.text("statistics.unknown_model")),
                    tokens::exact(model.call_count),
                    tokens::exact(model.total_tokens),
                    decimal(locale, model.credits),
                ]
            }),
        ));
    }
    section
}

/// 原生图表提供同精度文字读数，数轴缩放与滑动提示由 NSH 计算。
pub(super) fn chart(data: &Dashboard, page: &UsageChartPage) -> View {
    let locale = data.session.locale;
    let choice = data.chart_group;
    let provider = data.provider.get();
    let mut selectors = controls::segments();
    for (dimension, key) in [
        (UsageChartDimension::Agent, "statistics.agent"),
        (UsageChartDimension::Model, "statistics.model"),
        (UsageChartDimension::Project, "statistics.project"),
        (UsageChartDimension::Thread, "statistics.thread"),
        (UsageChartDimension::Root, "statistics.root"),
        (UsageChartDimension::ReasoningEffort, "statistics.reasoning"),
    ] {
        if (dimension == UsageChartDimension::Agent && provider != Provider::Local(None))
            || (dimension == UsageChartDimension::ReasoningEffort && !supports_reasoning(provider))
        {
            continue;
        }
        selectors = selectors.child(controls::segment(
            locale.label(key),
            move || choice.get() == dimension,
            move || choice.set(dimension),
        ));
    }
    let totals = page
        .buckets
        .iter()
        .map(|bucket| (bucket.label.clone(), bucket.measure.tokens.total_tokens))
        .collect();
    let calls = page
        .buckets
        .iter()
        .map(|bucket| (bucket.label.clone(), bucket.measure.call_count))
        .collect();
    view()
        .gap_4()
        .child(selectors)
        .child(trend(locale, "charts.tokens", totals))
        .child(trend(locale, "charts.calls", calls))
        .child(groups(
            locale,
            page.groups.iter().chain(page.remainder.iter()),
        ))
}

/// 核心业务没有提供某个字段时明确呈现未提供。
pub(super) fn cursor(locale: Locale, page: &CursorUsageSummary) -> View {
    let mut top = view().app_class("flex-row flex-wrap gap-3");
    for (name, count) in [
        ("cursor_account.input", &page.counts.input),
        ("cursor_account.output", &page.counts.output),
        ("cursor_account.cache_read", &page.counts.cache_read),
        ("cursor_account.cache_write", &page.counts.cache_write),
    ] {
        top = top.child(
            ui::card(Card::Panel)
                .flex_1()
                .min_w(px(160.0))
                .child(ui::caption(locale.text(name)))
                .child(ui::heading(reported(locale, count)))
                .child(ui::caption(format!(
                    "{} {} / {}",
                    locale.text("cursor_account.reported"),
                    count.reported,
                    count.reported + count.missing
                ))),
        );
    }
    let mut content = view().gap_4().child(top);
    for (key, name, rows) in [
        ("cursor_account.daily", "statistics.date", &page.daily),
        ("cursor_account.models", "statistics.model", &page.models),
    ] {
        content = content.child(table(
            locale,
            key,
            &[
                name,
                "cursor_account.input",
                "cursor_account.output",
                "cursor_account.cache_read",
                "cursor_account.cache_write",
                "cursor_account.events",
            ],
            rows.iter().map(|row| {
                let mut cells = vec![
                    row.label
                        .clone()
                        .unwrap_or_else(|| locale.text("statistics.unknown_model")),
                ];
                for count in [
                    &row.counts.input,
                    &row.counts.output,
                    &row.counts.cache_read,
                    &row.counts.cache_write,
                ] {
                    cells.push(if count.missing == 0 {
                        reported(locale, count)
                    } else {
                        format!(
                            "{} · {} / {}",
                            reported(locale, count),
                            count.reported,
                            count.reported + count.missing
                        )
                    });
                }
                cells.push(tokens::exact(row.counts.events));
                cells
            }),
        ));
    }
    content
}

/// WorkBuddy 保留独立会话、积分和 Trace 指标，画图不混入其它提供商。
pub(super) fn workbuddy_overview(locale: Locale, stats: &WorkBuddyWindowAggregate) -> View {
    let top = view()
        .app_class("flex-row flex-wrap gap-4")
        .child(metric(
            locale.text("workbuddy.sessions"),
            tokens::compact(stats.session_count),
            None,
            locale,
        ))
        .child(metric(
            locale.text("workbuddy.requests"),
            tokens::compact(stats.request_count),
            None,
            locale,
        ))
        .child(metric(
            locale.text("dashboard.tokens"),
            tokens::compact(stats.tokens),
            Some(stats.tokens),
            locale,
        ))
        .child(metric(
            locale.text("workbuddy.credits"),
            decimal(locale, stats.credits),
            None,
            locale,
        ));
    let error_rate = if stats.trace_total_count == 0 {
        locale.text("workbuddy.not_applicable")
    } else {
        format!(
            "{:.1}%",
            stats.trace_error_count as f64 / stats.trace_total_count as f64 * 100.0
        )
    };
    let mut detail = view().app_class("flex-row flex-wrap gap-3");
    for (label, value) in [
        ("dashboard.input", tokens::compact(stats.input_tokens)),
        (
            "dashboard.cache_read",
            tokens::compact(stats.cached_input_tokens),
        ),
        (
            "dashboard.uncached",
            tokens::compact(stats.uncached_input_tokens),
        ),
        ("dashboard.output", tokens::compact(stats.output_tokens)),
        (
            "workbuddy.top_level",
            tokens::compact(stats.top_level_request_count),
        ),
        (
            "workbuddy.subagent",
            tokens::compact(stats.subagent_request_count),
        ),
        (
            "workbuddy.average_session",
            format!(
                "{:.1} {}",
                stats.average_session_duration_seconds / 60.0,
                locale.text("workbuddy.minutes")
            ),
        ),
        ("workbuddy.traces", tokens::compact(stats.trace_total_count)),
        ("workbuddy.trace_error_rate", error_rate),
        (
            "workbuddy.trace_cancelled",
            tokens::compact(stats.trace_cancelled_count),
        ),
        (
            "workbuddy.trace_duration",
            format!(
                "{:.0} {}",
                stats.trace_average_duration_ms,
                locale.text("workbuddy.milliseconds")
            ),
        ),
    ] {
        detail = detail.child(
            ui::card(Card::Detail)
                .flex_1()
                .min_w(px(144.0))
                .child(ui::caption(locale.text(label)))
                .child(text(value).font_weight(FontWeight::SEMIBOLD)),
        );
    }
    view().gap_4().child(top).child(
        ui::card(Card::Panel)
            .child(ui::heading(locale.text("workbuddy.breakdown")))
            .child(detail),
    )
}

/// 日窗用逐时数据，多日从同一自然日边界选择逐日桶。
pub(super) fn workbuddy_chart(data: &Dashboard, snapshot: &WorkBuddyStatisticsSnapshot) -> View {
    let locale = data.session.locale;
    let window =
        LocalUsageWindow::OVERVIEW_WINDOWS[data.window_index.get()[data.provider.get().slot()]];
    let points: Vec<(String, u64, u64, u64, Option<f64>)> = if let Some(hours) = snapshot
        .hourly_trends
        .iter()
        .find(|trend| trend.window == window)
    {
        hours
            .buckets
            .iter()
            .map(|bucket| {
                (
                    bucket.label.clone(),
                    bucket.tokens,
                    bucket.request_count,
                    bucket.session_count,
                    bucket.credits,
                )
            })
            .collect()
    } else {
        let dates = snapshot
            .windows
            .iter()
            .find(|value| value.window == window)
            .map(|value| &value.dates);
        snapshot
            .daily_buckets
            .iter()
            .filter(|bucket| dates.is_some_and(|dates| dates.contains(&bucket.date)))
            .map(|bucket| {
                (
                    bucket.date.clone(),
                    bucket.tokens,
                    bucket.request_count,
                    bucket.session_count,
                    bucket.credits,
                )
            })
            .collect()
    };
    view()
        .gap_4()
        .child(trend(
            locale,
            "charts.tokens",
            points
                .iter()
                .map(|(label, tokens, ..)| (label.clone(), *tokens))
                .collect(),
        ))
        .child(trend(
            locale,
            "charts.requests",
            points
                .iter()
                .map(|(label, _, requests, ..)| (label.clone(), *requests))
                .collect(),
        ))
        .child(trend(
            locale,
            "charts.sessions",
            points
                .iter()
                .map(|(label, _, _, sessions, _)| (label.clone(), *sessions))
                .collect(),
        ))
        .child(table(
            locale,
            "charts.credits",
            &["statistics.date", "statistics.credits"],
            points
                .iter()
                .map(|(label, _, _, _, credits)| vec![label.clone(), decimal(locale, *credits)]),
        ))
}

/// 两端的时间标签及悬浮值交给辅助树，浮点坐标不参与展示精确整数。
fn trend(locale: Locale, title: &'static str, values: Vec<(String, u64)>) -> View {
    let mut layout = ui::card(Card::Panel).child(ui::heading(locale.text(title)));
    if values.is_empty() {
        return layout.child(ui::caption(locale.text("charts.no_daily")));
    }
    let points = Rows::from_columns(
        values.len(),
        [(
            "value".into(),
            values.iter().map(|row| row.1 as f64).collect(),
        )],
    );
    let highlight = signal(None::<u32>);
    let endpoints = format!(
        "{} — {}",
        values.first().map_or("", |p| &p.0),
        values.last().map_or("", |p| &p.0)
    );
    layout = layout.child(
        plot()
            .data(points)
            .y(RowAccessor::key("value"))
            .accessibility_label(locale.text(title))
            .w_full()
            .h(px(160.0))
            .stroke_width(px(2.0))
            .on_hover_change(move |index: &Option<u32>| highlight.set(*index))
            .child(grid().stroke_color(move || nsh_base::theme().border))
            .child(
                line()
                    .curve(Curve::Linear)
                    .stroke_color(move || nsh_base::theme().primary),
            ),
    );
    layout.child(ui::caption(move || {
        highlight
            .get()
            .and_then(|index| values.get(index as usize))
            .map_or_else(
                || endpoints.clone(),
                |row| format!("{} · {}", row.0, tokens::exact(row.1)),
            )
    }))
}

/// 同一列定义供所有小型统计和账户表复用。
pub(super) fn table(
    locale: Locale,
    title: &str,
    headers: &[&str],
    rows: impl IntoIterator<Item = Vec<String>>,
) -> View {
    let mut table = view().role(AccessibilityRole::Table);
    let mut header = view()
        .app_class("flex-row border-b border-border")
        .role(AccessibilityRole::Row);
    for label in headers {
        header = header.child(
            ui::caption(locale.text(label))
                .role(AccessibilityRole::ColumnHeader)
                .p_2()
                .flex_1(),
        );
    }
    table = table.child(header);
    for values in rows {
        let mut row = view()
            .app_class("flex-row border-b border-border")
            .role(AccessibilityRole::Row);
        for (column, value) in values.into_iter().enumerate() {
            row = row.child(
                text(value)
                    .app_class(if column == 0 {
                        "p-2 flex-1 text-sm"
                    } else {
                        "p-2 flex-1 text-sm tabular-nums"
                    })
                    .role(AccessibilityRole::Cell)
                    .selectable(true),
            );
        }
        table = table.child(row);
    }
    ui::card(Card::Panel)
        .child(ui::heading(locale.text(title)))
        .child(table)
}

/// 现有 core 聚合已经处理前十和其余项。
fn groups<'a>(locale: Locale, rows: impl Iterator<Item = &'a UsageGroupDisplay>) -> View {
    table(
        locale,
        "statistics.groups",
        &[
            "statistics.dimension",
            "statistics.calls",
            "statistics.total",
            "statistics.share",
        ],
        rows.map(|row| {
            vec![
                if row.remainder {
                    locale.text("statistics.remainder")
                } else {
                    row.label.clone()
                },
                tokens::exact(row.measure.call_count),
                tokens::exact(row.measure.tokens.total_tokens),
                row.total_token_share_basis_points.map_or_else(
                    || locale.text("dashboard.not_provided"),
                    |points| format!("{:.1}%", f64::from(points) / 100.0),
                ),
            ]
        }),
    )
}

/// 用量统计的固定分组映射。
const fn dimensions() -> [(UsageDimension, &'static str); 5] {
    [
        (UsageDimension::Model, "statistics.model"),
        (UsageDimension::ReasoningEffort, "statistics.reasoning"),
        (UsageDimension::Project, "statistics.project"),
        (UsageDimension::Thread, "statistics.thread"),
        (UsageDimension::Root, "statistics.root"),
    ]
}

/// 仅有真实推理强度来源的两个物理提供方出现相应维度。
fn supports_reasoning(provider: Provider) -> bool {
    matches!(
        provider,
        Provider::Local(Some(SourceClientKind::Codex | SourceClientKind::ClaudeCode))
    )
}

/// 区分未提供与合法零。
fn reported(locale: Locale, value: &ReportedTokens) -> String {
    if value.reported == 0 && value.missing > 0 {
        locale.text("dashboard.not_provided")
    } else {
        tokens::exact(value.tokens)
    }
}

/// 比例积分等小数由业务保证有限，保持旧版两位显示。
fn decimal(locale: Locale, value: Option<f64>) -> String {
    value.map_or_else(
        || locale.text("dashboard.not_provided"),
        |number| format!("{number:.2}"),
    )
}
