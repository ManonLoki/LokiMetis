//! 通知宿主只有一个发送通道。额度预约和重试策略仍由业务服务持有。

use crate::controls::{self, Action};
use crate::{
    format_tokens,
    preferences::Preferences,
    locale::Locale,
    ui::{self, Card},
};
use futures::{
    FutureExt as _,
    future::{Either, select},
};
use loki_metris_core::{
    HookNotification,
    usage_milestones::{MilestoneIssue, MilestoneOutcome, NotificationPermission},
};
use loki_metris_service::{
    notification_events::Activity,
    usage_service::{NotificationProgress, UsageService},
};
use nsh_core::{
    element::{
        Owner, next_notification_press, notification_permission, request_notification_permission,
        show_notification,
    },
    notifications::{Notification, NotificationPermission as SystemPermission},
    prelude::*,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone)]
/// 通知状态由应用级 owner 持有，平台接收结果与业务预约分离。
pub(super) struct Notifications {
    service: Option<Arc<UsageService>>,
    owner: Owner,
    permission: Signal<NotificationPermission>,
    checking: Signal<bool>,
    progress: Signal<NotificationProgress>,
    last_checked: Stored<Option<Instant>>,
}

impl Notifications {
    /// 启动权限轮询、账本更新、串行派发和通知点击恢复。
    pub(super) fn new(
        service: Option<Arc<UsageService>>,
        preferences: Signal<Preferences>,
        locale: Locale,
        reopen: impl Fn() + 'static,
    ) -> Self {
        let state = Self {
            service,
            owner: Owner::current(),
            permission: signal(NotificationPermission::Unavailable),
            checking: signal(false),
            progress: signal(NotificationProgress::default()),
            last_checked: stored(None),
        };
        let Some(usage) = state.service.clone() else {
            return state;
        };
        let permission = state.permission;
        let control = usage.clone();
        effect(move || {
            control.configure_notifications(
                preferences.with(Preferences::notifications_enabled),
                permission.get(),
            )
        });
        let poll = state.clone();
        spawn(async move {
            let activity = usage.activity_notifications();
            loop {
                if poll.last_checked.with(|since| {
                    since.is_none_or(|since| since.elapsed() >= Duration::from_secs(30))
                }) {
                    poll.refresh(false);
                }
                let progress = usage.notification_progress();
                if poll
                    .progress
                    .with_untracked(|known| known.revision != progress.revision)
                {
                    poll.progress.set(progress);
                }
                if !poll.checking.get_untracked()
                    && permission.get_untracked() == NotificationPermission::Allowed
                    && preferences.with_untracked(Preferences::notifications_enabled)
                {
                    if let Some(request) = usage.take_notification() {
                        let title = locale.text("notification.title");
                        let body = nsh_core::t!(
                            "notification.milestone",
                            locale = locale.code(),
                            total = format_tokens::exact(request.total_tokens)
                        );
                        let result = send(&request.id, title, body).await;
                        usage.notification_receipt(request.id, result);
                    } else if let Some(request) = activity.take() {
                        let (title, body) = activity_message(locale, request.activity);
                        let result = send(&request.id, title, body).await;
                        tracing::info!(event = "activity_notification_finished", outcome = ?result);
                    }
                }
                timer(Duration::from_millis(200)).await;
            }
        });
        spawn(async move {
            loop {
                let id = next_notification_press().await;
                if !id.is_empty() {
                    reopen();
                } else {
                    timer(Duration::from_secs(1)).await;
                }
            }
        });
        state
    }

    /// 启动和后台只查询权限，用户显式开启时才申请。
    pub(super) fn refresh(&self, ask: bool) {
        if self.checking.get_untracked() {
            return;
        }
        self.checking.set(true);
        self.last_checked.replace(Some(Instant::now()));
        let permission = self.permission;
        let checking = self.checking;
        self.owner.run(|| {
            spawn(async move {
                let inquiry = if ask {
                    request_notification_permission()
                } else {
                    notification_permission()
                };
                let result = match select(
                    inquiry.boxed_local(),
                    timer(Duration::from_secs(10)).boxed_local(),
                )
                .await
                {
                    Either::Left((value, _)) => match value {
                        SystemPermission::Default => NotificationPermission::NotDetermined,
                        SystemPermission::Granted => NotificationPermission::Allowed,
                        SystemPermission::Denied => NotificationPermission::Denied,
                        SystemPermission::Unavailable => NotificationPermission::Unavailable,
                    },
                    Either::Right(_) => NotificationPermission::Unavailable,
                };
                permission.set(result);
                checking.set(false);
            })
        });
    }

    /// 托盘显示已确认的权限和账本状态，勾选由本地偏好控制。
    pub(super) fn menu_label(&self, locale: Locale, enabled: bool) -> String {
        if !enabled {
            return locale.text("notification.menu_disabled");
        }
        if self.permission.get() != NotificationPermission::Allowed {
            return locale.text("notification.menu_unavailable");
        }
        self.progress.with(|progress| {
            if progress.unknown > 0 {
                return locale.text("notification.menu_unknown");
            }
            if progress.pending > 0 {
                return nsh_core::t!(
                    "notification.menu_queue",
                    locale = locale.code(),
                    count = progress.pending
                );
            }
            locale.text("settings.system_notification")
        })
    }

    /// 显示实际权限与账本状态，手动重试前确认不明回执。
    pub(super) fn settings(
        &self,
        locale: Locale,
        enabled: impl Fn() -> bool + Copy + 'static,
    ) -> View {
        let details = signal(false);
        let progress = self.progress;
        let permission = self.permission;
        let checking = self.checking;
        let retry = self.clone();
        let ask = self.clone();
        view()
            .gap_2()
            .child(when(enabled, move || {
                ui::caption(move || {
                    nsh_core::t!(
                        "notification.permission_label",
                        locale = locale.code(),
                        status = locale.text(permission_label(permission.get())),
                    )
                })
            }))
            .child(when(
                move || enabled() && permission.get() != NotificationPermission::Allowed,
                move || {
                    let ask = ask.clone();
                    view()
                        .gap_2()
                        .child(ui::caption(move || {
                            locale.text(if permission.get() == NotificationPermission::Denied {
                                "notification.denied_intent_saved"
                            } else {
                                "notification.permission_intent_saved"
                            })
                        }))
                        .child(
                            controls::action(
                                locale.label("notification.retry"),
                                Action::Standard,
                                move || ask.refresh(true),
                            )
                            .disabled(checking)
                            .self_start(),
                        )
                },
            ))
            .child(
                controls::action(
                    move || {
                        locale.text(if details.get() {
                            "notification.hide_details"
                        } else {
                            "notification.show_details"
                        })
                    },
                    Action::Standard,
                    move || details.update(|open| *open = !*open),
                )
                .self_start(),
            )
            .child(when(details, move || {
                let retry = retry.clone();
                ui::card(Card::Detail)
                    .child(ui::caption(locale.label("notification.rules")))
                    .child(dynamic(move || details_view(locale, &progress.get())))
                    .child(when(
                        move || {
                            progress.with(|value| {
                                matches!(
                                    value.issue,
                                    Some(
                                        MilestoneIssue::Rejected
                                            | MilestoneIssue::RetryExhausted
                                            | MilestoneIssue::Unknown
                                    )
                                )
                            })
                        },
                        move || {
                            let retry = retry.clone();
                            controls::action(
                                move || {
                                    locale.text(
                                        if progress.with(|value| {
                                            value.issue == Some(MilestoneIssue::Unknown)
                                        }) {
                                            "notification.retry_unknown"
                                        } else {
                                            "notification.retry"
                                        },
                                    )
                                },
                                Action::Standard,
                                move || {
                                    let retry = retry.clone();
                                    spawn(async move {
                                        if progress.with_untracked(|value| {
                                            value.issue == Some(MilestoneIssue::Unknown)
                                        }) && !ui::confirm(
                                            locale.text("notification.retry_unknown"),
                                            locale.text("notification.unknown"),
                                            locale.text("about.close"),
                                            locale.text("ui.retry"),
                                        )
                                        .await
                                        {
                                            return;
                                        }
                                        retry.refresh(false);
                                        if let Some(service) = &retry.service {
                                            service.retry_notifications();
                                        }
                                    });
                                },
                            )
                            .disabled(checking)
                            .self_start()
                        },
                    ))
            }))
    }
}

/// 所有系统权限状态使用已有双语文案。
fn permission_label(permission: NotificationPermission) -> &'static str {
    match permission {
        NotificationPermission::Allowed => "notification.permission_allowed",
        NotificationPermission::Denied => "notification.permission_denied",
        NotificationPermission::NotDetermined => "notification.permission_ask",
        NotificationPermission::Unavailable => "notification.permission_unavailable",
    }
}

/// 从账本读取队列和历史计数，必要时显示暂停原因。
fn details_view(locale: Locale, progress: &NotificationProgress) -> View {
    let mut details = view()
        .gap_1()
        .child(ui::caption(
            nsh_core::t!(
                "notification.summary",
                locale = locale.code(),
                pending = progress.pending,
                submitted = progress.submitted
            )
            .replace("%{unknown}", &progress.unknown.to_string()),
        ))
        .child(ui::caption(
            nsh_core::t!(
                "notification.history",
                locale = locale.code(),
                baseline = progress.baseline,
                suppressed = progress.suppressed
            )
            .replace("%{expired}", &progress.expired.to_string()),
        ));
    let notice = match progress.issue {
        Some(MilestoneIssue::Baseline) => Some("notification.baseline"),
        Some(MilestoneIssue::SourceChanged) => Some("notification.source_rebuilt"),
        Some(MilestoneIssue::Unknown) => Some("notification.unknown"),
        Some(MilestoneIssue::Rejected | MilestoneIssue::RetryExhausted) => {
            Some("notification.rejected")
        }
        Some(MilestoneIssue::Storage) => Some("notification.storage"),
        _ if progress.error.is_some() => Some("notification.storage"),
        _ => None,
    };
    if let Some(label) = notice {
        details = details.child(ui::caption(locale.text(label)));
    }
    details
}

/// NSH 的返回值代表平台接受，发送超时保留 Unknown，避免自动重播。
async fn send(id: &str, title: String, body: String) -> MilestoneOutcome {
    match select(
        show_notification(Notification::new(id, title, body)).boxed_local(),
        timer(Duration::from_secs(10)).boxed_local(),
    )
    .await
    {
        Either::Left((true, _)) => MilestoneOutcome::Accepted,
        Either::Left((false, _)) => MilestoneOutcome::Rejected,
        Either::Right(_) => MilestoneOutcome::Unknown,
    }
}

/// 只在通知中显示公开名称及终态类别。
fn activity_message(locale: Locale, activity: Activity) -> (String, String) {
    let (key, name) = match activity {
        Activity::Hook { tool, state } => (
            match state {
                HookNotification::Asking => "notification.hook_asking",
                HookNotification::Ended => "notification.hook_ended",
                HookNotification::Error => "notification.hook_error",
            },
            super::monitor::tool_name(tool),
        ),
        Activity::Skin { host, success } => (
            if success {
                "notification.skin_success"
            } else {
                "notification.skin_failure"
            },
            host.display_name(),
        ),
    };
    (
        locale.text("notification.title"),
        nsh_core::t!(key, locale = locale.code(), name = name),
    )
}
