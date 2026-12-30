//! 监控页以现有 Hooks 中继、额度读取和图库服务为数据源。

use crate::controls::{self, Action};
use super::{Page, Session};
use crate::{
    format_tokens,
    locale::Locale,
    ui::{self, Card},
};
use loki_metris_core::{
    AiTool, HookBehavior, HookError, ProviderQuota, QuotaWindowKind, public_ai_capabilities,
};
use loki_metris_service::{
    monitor::listener::HookRelayStatus,
    usage_service::provider_quota::{QuotaBoardSnapshot, QuotaCardPhase},
};
use nsh_core::prelude::*;
use std::time::Duration;
use tokio::sync::oneshot;

mod catalog;
mod hooks;

/// 监控功能保留四个独立入口。
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Workbench,
    Profiles,
    Gallery,
    Hooks,
}

/// 读操作和草稿各由所属子页持有，页头保持可见。
pub(super) fn page(session: Session) -> impl IntoElement {
    let active = signal(Tab::default());
    let locale = session.locale;
    let gallery = catalog::Catalog::new(session.clone(), active);
    let mut tabs = controls::segments();
    for (tab, label) in [
        (Tab::Workbench, "monitor.navigation.workbench.label"),
        (Tab::Profiles, "monitor.navigation.management.label"),
        (Tab::Gallery, "monitor.navigation.images.label"),
        (Tab::Hooks, "monitor.navigation.settings.label"),
    ] {
        tabs = tabs.child(controls::segment(
            locale.label(label),
            move || active.get() == tab,
            move || active.set(tab),
        ));
    }
    view()
        .app_class("flex-1 min-h-0 p-8 gap-4")
        .child(tabs)
        .child(
            scroll().flex_1().min_h_0().child(
                view()
                    .gap_4()
                    .child(ui::conceal(workbench(session.clone(), active), move || {
                        active.get() != Tab::Workbench
                    }))
                    .child(ui::conceal(
                        catalog::profiles(session.clone(), active, gallery.clone()),
                        move || active.get() != Tab::Profiles,
                    ))
                    .child(ui::conceal(
                        catalog::gallery(session.clone(), gallery),
                        move || active.get() != Tab::Gallery,
                    ))
                    .child(ui::conceal(hooks::view(session, active), move || {
                        active.get() != Tab::Hooks
                    })),
            ),
        )
}

/// Host 回执保留已有可本地化错误，不让 UI 接触程序或文件 I/O。
pub(super) async fn receive<T>(
    receipt: Result<oneshot::Receiver<Result<T, HookError>>, &'static str>,
) -> Result<T, HookError> {
    let receiver = receipt.map_err(HookError::new)?;
    receiver
        .await
        .map_err(|_| HookError::new("ui.failureTitle"))?
}

/// 使用现有翻译键和安全插值，动态错误保留具体可操作提示。
pub(super) fn error_text(locale: Locale, error: &HookError) -> String {
    let dictionary = crate::locale::dictionary();
    let code = locale.code();
    if dictionary.lookup(code, error.code).is_none() {
        return locale.text("ui.failureTitle");
    }
    let args = error
        .params
        .iter()
        .map(|(key, value)| (key.as_str(), value.clone()))
        .collect::<Vec<_>>();
    dictionary.translate(code, error.code, &args)
}

/// 共享工具目录确保档案、额度和 Hook 事件使用同一显示名称。
pub(super) fn tool_name(tool: AiTool) -> &'static str {
    public_ai_capabilities()
        .iter()
        .find(|entry| entry.monitor_tool == Some(tool))
        .map_or_else(|| loki_metris_core::ai_tool_name(tool), |entry| entry.name)
}

/// 可见四态采用应用的本地化标签。
pub(super) fn behavior_key(behavior: HookBehavior) -> &'static str {
    match behavior {
        HookBehavior::Idle => "monitor.behavior.idle",
        HookBehavior::Running => "monitor.behavior.running",
        HookBehavior::Asking => "monitor.behavior.asking",
        HookBehavior::Error => "monitor.behavior.error",
    }
}

/// 工作台只在实际可见时推动用量读取，后台服务自身保持独立。
fn workbench(session: Session, tab: Signal<Tab>) -> View {
    let locale = session.locale;
    let relay = signal(None::<HookRelayStatus>);
    let quota = signal(QuotaBoardSnapshot::default());
    let issue = signal(None::<&'static str>);
    let service = session.usage();
    let refresh_service = service.clone();
    effect(move || {
        if !session.showing(Page::Monitor) || tab.get() != Tab::Workbench {
            return;
        }
        let Some(service) = service.clone() else {
            return;
        };
        spawn(async move {
            loop {
                match service.monitor_status() {
                    Ok(state) => {
                        relay.set(Some(state));
                        issue.set(None);
                    }
                    Err(error) => issue.set(Some(error)),
                }
                service.kick_provider_quota(false);
                quota.set(service.provider_quota_snapshot());
                timer(Duration::from_secs(3)).await;
            }
        });
    });
    view()
        .gap_4()
        .child(dynamic(move || {
            let state = relay.get();
            let mut pane =
                ui::card(Card::Primary).child(ui::heading(locale.text("monitor.workbench.title")));
            if let Some(error) = issue.get() {
                let label = locale.text(error);
                pane = pane.child(ui::error(if label == error {
                    locale.text("ui.failureTitle")
                } else {
                    label
                }));
            }
            if let Some(status) = &state {
                let label = if status.listening {
                    nsh_core::t!(
                        "monitor.workbench.listening",
                        locale = locale.code(),
                        address = status.bind_address
                    )
                } else {
                    locale.text("monitor.workbench.offline")
                };
                let last = status.last_event.as_ref().map_or_else(
                    || locale.text("monitor.workbench.noEvent"),
                    |event| {
                        format!(
                            "{} {} / {}",
                            locale.text("monitor.workbench.lastEventLabel"),
                            tool_name(event.tool),
                            event.hook_type
                        )
                    },
                );
                pane = pane
                    .child(ui::badge(label))
                    .child(
                        view()
                            .app_class("flex-row flex-wrap gap-3")
                            .child(counter(
                                locale,
                                "monitor.workbench.receivedLabel",
                                status.received_count,
                            ))
                            .child(counter(
                                locale,
                                "monitor.workbench.failedLabel",
                                status.failed_count,
                            )),
                    )
                    .child(ui::caption(last));
            }
            pane
        }))
        .child(dynamic(move || {
            let current = quota.get();
            let mut cards = view().app_class("flex-row flex-wrap gap-3");
            for item in &current.cards {
                if let QuotaCardPhase::Ready(item) = &item.phase
                    && item.has_usage_window()
                {
                    cards = cards.child(quota_card(locale, item));
                }
            }
            let service = refresh_service.clone();
            ui::card(Card::Panel)
                .child(
                    view()
                        .app_class("flex-row items-center justify-between gap-3")
                        .child(ui::heading(locale.text("monitor.quota.title")))
                        .child(controls::action(
                            locale.label("monitor.quota.retry"),
                            Action::Standard,
                            move || {
                                if let Some(service) = &service {
                                    service.kick_provider_quota(true);
                                }
                            },
                        )),
                )
                .child(cards)
        }))
}

/// 计数来自中继 DTO，保留精确值。
fn counter(locale: Locale, key: &str, count: u64) -> View {
    ui::card(Card::Detail)
        .flex_1()
        .child(ui::caption(locale.text(key)))
        .child(text(format_tokens::exact(count)).app_class("text-2xl font-semibold tabular-nums"))
}

/// 上游只提供的周期独立展示。颜色与可读剩余比例不会互相替代。
fn quota_card(locale: Locale, quota: &ProviderQuota) -> View {
    let mut card = ui::card(Card::Detail)
        .flex_1()
        .min_w(px(280.0))
        .child(ui::heading(tool_name(quota.provider.ai_tool())));
    if let Some(plan) = quota.plan.as_ref() {
        card = card.child(ui::badge(plan.clone()));
    }
    for window in quota.windows() {
        let kind = match window.kind {
            QuotaWindowKind::FiveHour => "monitor.quota.fiveHour",
            QuotaWindowKind::Weekly => "monitor.quota.weekly",
            QuotaWindowKind::Monthly => "monitor.quota.monthly",
        };
        let left = window.remaining_tenths();
        let label = format!("{} {:.1}%", locale.text(kind), f32::from(left) / 10.0);
        let color = if left <= 200 {
            "bg-destructive"
        } else if left <= 500 {
            "bg-warning"
        } else {
            "bg-success"
        };
        let mut bar = view().gap_1().child(ui::caption(label.clone()));
        if let Some(when) = window
            .reset_at_unix
            .and_then(|time| jiff::Timestamp::from_second(time).ok())
        {
            let date = when
                .to_zoned(jiff::tz::TimeZone::system())
                .strftime("%m-%d %H:%M")
                .to_string();
            bar = bar.child(ui::caption(date));
        }
        card = card.child(
            bar.child(
                nsh_base::progress()
                    .w_full()
                    .accessibility_label(label)
                    .value(f32::from(left) / 10.0)
                    .track_class("w-full h-2 rounded-full bg-border overflow-hidden")
                    .indicator_class(format!("h-full {color}")),
            ),
        );
    }
    card
}

#[cfg(test)]
mod quota_tests {
    use super::*;
    use loki_metris_core::{QuotaProvider, QuotaWindow};
    use nsh_core::element::Root;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;

    /// 零余额仍是一条进度，缺失的周期不生成控件。
    #[component]
    fn QuotaFixture() -> impl IntoElement {
        quota_card(
            Locale,
            &ProviderQuota {
                provider: QuotaProvider::Codex,
                plan: None,
                five_hour: Some(QuotaWindow {
                    kind: QuotaWindowKind::FiveHour,
                    used_tenths: 1000,
                    reset_at_unix: None,
                }),
                weekly: Some(QuotaWindow {
                    kind: QuotaWindowKind::Weekly,
                    used_tenths: 246,
                    reset_at_unix: None,
                }),
                monthly: None,
            },
        )
    }

    /// 可见百分比与屏幕阅读器进度数量应当一致。
    #[test]
    fn progress_is_accessible_for_each_present_quota() {
        let root = crate::manifest::configure_root(Root::of::<QuotaFixture>());
        let mut app = Headless::start(EngineConfig::new(root)).unwrap();
        app.settle();
        assert_eq!(app.screen().count("role:progressbar").unwrap(), 2);
        let labels = app.screen().texts().join(" ");
        assert!(labels.contains("0.0%") && labels.contains("75.4%"));
    }
}
