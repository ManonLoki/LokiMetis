//! 概览直接投影已验证的自然日、Token 分项及来源质量。

use super::Dashboard;
use crate::{
    format_tokens,
    ui::{self, Action, Card},
};
use loki_metris_core::{Completeness, Confidence, Freshness, LocalIndexState, ScanStartOrigin};
use loki_metris_service::usage_service::UsageData;
use nsh_core::prelude::*;

/// 指标卡展示格式化值，复制动作仍使用精确的原始整数。
pub(super) fn metric(
    label: String,
    value: String,
    exact: Option<u64>,
    locale: ui::locale::Locale,
) -> View {
    let mut item = ui::card(Card::Primary)
        .flex_1()
        .child(ui::caption(label))
        .child(text(value).app_class("font-semibold text-4xl tabular-nums"));
    if let Some(exact) = exact {
        item = item.child(
            ui::action(
                locale.label("dashboard.copy"),
                Action::Standard,
                move || {
                    drop(nsh_core::element::set_clipboard(exact.to_string()));
                },
            )
            .self_start(),
        );
    }
    item
}

/// 六个窗口由同一次读取提供，切换不会伪造零值。
pub(super) fn view(data: &Dashboard, snapshot: &UsageData) -> View {
    let locale = data.session.locale;
    let mut layout = nsh_core::element::view().app_class("gap-4");
    if snapshot.workbuddy_unavailable {
        layout = layout.child(
            ui::card(Card::Panel)
                .child(ui::heading(locale.text("dashboard.partial_title")))
                .child(ui::caption(locale.text("dashboard.workbuddy_unavailable"))),
        );
    }
    if let Some(workbuddy) = snapshot.workbuddy.as_ref()
        && data.provider.get()
            == super::Provider::Local(Some(loki_metris_core::SourceClientKind::WorkBuddy))
        && let Some(window) = workbuddy
            .windows
            .get(data.window_index.get()[data.provider.get().slot()])
    {
        return layout.child(super::details::workbuddy_overview(locale, window));
    }
    if matches!(
        snapshot.records.index_state,
        LocalIndexState::NotScanned | LocalIndexState::NeedsRescan
    ) {
        let dashboard = data.clone();
        let scanning = data.scan;
        return layout.child(
            ui::card(Card::Panel)
                .child(ui::caption(locale.text("dashboard.not_scanned")))
                .child(
                    ui::action(locale.label("dashboard.scan"), Action::Primary, move || {
                        dashboard.scan(ScanStartOrigin::ExplicitUser);
                    })
                    .self_start()
                    .disabled(move || scanning.get().running),
                ),
        );
    }
    let slot = data.provider.get().slot();
    let selected = data.window_index.get()[slot];
    let Some(window) = snapshot.records.windows.get(selected) else {
        return layout.child(ui::caption(locale.text("dashboard.not_provided")));
    };
    let value = &window.fact.value;
    let tokens = &value.tokens;
    let fields = [
        ("input", Some(tokens.input_tokens)),
        ("cache_read", tokens.cached_input_tokens),
        ("cache_write", tokens.cache_write_input_tokens),
        ("uncached", tokens.uncached_input_tokens()),
        ("output", Some(tokens.output_tokens)),
        ("reasoning", tokens.reasoning_output_tokens),
    ];
    let mut composition = nsh_core::element::view().app_class("flex-row flex-wrap gap-3");
    for (label, value) in fields {
        let (short, full) = value.map_or_else(
            || (locale.text("dashboard.not_provided"), String::new()),
            |number| (format_tokens::compact(number), format_tokens::exact(number)),
        );
        composition = composition.child(
            ui::card(Card::Detail)
                .flex_1()
                .min_w(px(118.0))
                .child(ui::caption(locale.text(&format!("dashboard.{label}"))))
                .child(text(short).app_class("font-semibold tabular-nums"))
                .child(ui::caption(full)),
        );
    }
    let fresh = match window.fact.freshness {
        Freshness::Fresh => "dashboard.fresh",
        Freshness::Stale => "dashboard.stale",
        Freshness::Expired => "dashboard.expired",
        Freshness::Unknown => "dashboard.unknown",
    };
    let complete = match window.fact.completeness {
        Completeness::Complete => "dashboard.complete",
        Completeness::Partial => "dashboard.partial",
        Completeness::Unknown => "dashboard.unknown",
    };
    let confidence = match window.fact.confidence {
        Confidence::Exact => "dashboard.local_fact",
        Confidence::Derived => "dashboard.derived",
        Confidence::Suspected => "dashboard.suspected",
    };
    let headers = nsh_core::element::view()
        .app_class("flex-row flex-wrap items-center gap-2")
        .child(ui::heading(locale.text("dashboard.token_composition")))
        .child(ui::badge(
            locale.text(&format!("dashboard.provider_{slot}")),
        ))
        .child(ui::badge(locale.text(fresh)))
        .child(ui::badge(locale.text(complete)))
        .child(ui::badge(locale.text(confidence)));
    let coverage = [
        (
            "cache_ratio",
            value
                .cache_read_basis_points
                .map(|n| format!("{:.1}%", f64::from(n) / 100.0)),
        ),
        (
            "cache_calls",
            value.cached_read_call_count.map(format_tokens::exact),
        ),
        ("threads", Some(format_tokens::exact(value.thread_count))),
        ("roots", Some(format_tokens::exact(value.root_count))),
        ("files", Some(format_tokens::exact(value.source_count))),
        (
            "duplicates",
            Some(format_tokens::exact(
                value.cross_root_duplicate_source_count,
            )),
        ),
    ];
    let mut coverage_row = nsh_core::element::view().app_class("flex-row flex-wrap gap-3");
    for (label, value) in coverage {
        coverage_row = coverage_row.child(
            ui::card(Card::Detail)
                .flex_1()
                .min_w(px(118.0))
                .child(ui::caption(locale.text(&format!("dashboard.{label}"))))
                .child(
                    text(value.unwrap_or_else(|| locale.text("dashboard.not_provided")))
                        .app_class("font-semibold"),
                ),
        );
    }
    layout
        .child(
            nsh_core::element::view()
                .app_class("flex-row gap-4")
                .child(metric(
                    locale.text("dashboard.calls"),
                    format_tokens::exact(value.call_count),
                    None,
                    locale,
                ))
                .child(metric(
                    locale.text("dashboard.tokens"),
                    format_tokens::compact(tokens.total_tokens),
                    Some(tokens.total_tokens),
                    locale,
                )),
        )
        .child(ui::card(Card::Panel).child(headers).child(composition))
        .child(
            ui::card(Card::Panel)
                .child(ui::heading(locale.text("dashboard.coverage")))
                .child(coverage_row),
        )
}
