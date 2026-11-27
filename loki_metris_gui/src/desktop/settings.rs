//! 外观、语言、自启、通知和 Agent 选项各自消费已确认的保存结果。

use super::{Page, Session, dashboard::receive};
use crate::{
    preferences::{LanguageChoice, PreferencePatch, Preferences, ThemeChoice},
    runtime,
    ui::{self, Action, Card},
};
use loki_metris_core::{
    AiTool, public_ai_capabilities,
    update_check::{self, UpdateFinding},
};
use nsh_core::{
    element::{Owner, open_url, set_color_scheme},
    prelude::*,
};
use std::{sync::Arc, time::Duration};

/// 公开仓库和更新结果使用固定 HTTPS 地址。
const REPOSITORY: &str = "https://github.com/ManonLoki/LokiMetis";
const RELEASES: &str = "https://github.com/ManonLoki/LokiMetis/releases";

/// 设置页和托盘共享同一个偏好提交入口及已确认状态。
#[derive(Clone)]
pub(super) struct Editor {
    runtime: Option<Arc<runtime::Runtime>>,
    pub preferences: Signal<Preferences>,
    locale: ui::locale::Locale,
    pub notifications: super::notifications::Notifications,
    owner: Owner,
    pub busy: Signal<bool>,
    feedback: Signal<Option<&'static str>>,
}

impl Editor {
    /// 保存成功后才改变外观、语言或系统通知调度。
    pub(super) fn new(
        runtime: Option<Arc<runtime::Runtime>>,
        preferences: Signal<Preferences>,
        locale: ui::locale::Locale,
        notifications: super::notifications::Notifications,
    ) -> Self {
        Self {
            runtime,
            preferences,
            locale,
            notifications,
            owner: Owner::current(),
            busy: signal(false),
            feedback: signal(None),
        }
    }

    /// 托盘与主窗明确显示同一次保存的进度。
    pub(super) fn save(&self, patch: PreferencePatch) {
        if self.busy.get_untracked() {
            return;
        }
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        let receipt = runtime.writer.mutate(patch);
        self.busy.set(true);
        self.feedback.set(None);
        let state = self.clone();
        self.owner.run(|| {
            spawn(async move {
                match receive(receipt).await {
                    Ok(received) => {
                        state.preferences.update(|settings| match received {
                            PreferencePatch::Theme(value) => settings.theme = value,
                            PreferencePatch::Language(value) => settings.language = value,
                            PreferencePatch::SystemNotification(value) => {
                                settings.system_notification = value
                            }
                        });
                        match received {
                            PreferencePatch::Theme(theme) => {
                                set_color_scheme(runtime::appearance(theme))
                            }
                            PreferencePatch::Language(_) => {
                                state.locale.update(&state.preferences.get_untracked())
                            }
                            PreferencePatch::SystemNotification(true) => {
                                state.notifications.refresh(true)
                            }
                            PreferencePatch::SystemNotification(false) => {}
                        }
                    }
                    Err(_) => state.feedback.set(Some(match patch {
                        PreferencePatch::Theme(_) => "settings.theme_error",
                        PreferencePatch::Language(_) => "settings.language_error",
                        PreferencePatch::SystemNotification(_) => {
                            "settings.system_notification_error"
                        }
                    })),
                }
                state.busy.set(false);
            })
        });
    }
}

/// 同一页面保留所有尚未完成的用户意图及其反馈。
pub(super) fn page(session: Session) -> impl IntoElement {
    let locale = session.locale;
    let editor = session.editor.clone();
    let preference_busy = editor.busy;
    let feedback = editor.feedback;
    let preferences = editor.preferences;
    let save = {
        let editor = editor.clone();
        move |patch| editor.save(patch)
    };
    let mut appearance = ui::segments();
    for (choice, label) in [
        (ThemeChoice::System, "settings.system"),
        (ThemeChoice::Light, "settings.light"),
        (ThemeChoice::Dark, "settings.dark"),
    ] {
        let save = save.clone();
        appearance = appearance.child(ui::segment(
            locale.label(label),
            move || preferences.get().theme == choice,
            move || {
                save(PreferencePatch::Theme(choice));
            },
        ));
    }
    let mut languages = ui::segments();
    for (choice, label) in [
        (LanguageChoice::System, "settings.system"),
        (LanguageChoice::Chinese, "settings.chinese"),
        (LanguageChoice::English, "settings.english"),
    ] {
        let save = save.clone();
        languages = languages.child(ui::segment(
            locale.label(label),
            move || preferences.get().language == choice,
            move || {
                save(PreferencePatch::Language(choice));
            },
        ));
    }
    let notification = ui::card(Card::Panel)
        .flex_1()
        .child(ui::heading(locale.label("settings.system_notification")))
        .child(ui::toggle(
            locale.label("settings.system_notification"),
            move || preferences.get().system_notification,
            move || preference_busy.get(),
            move |enabled| save(PreferencePatch::SystemNotification(enabled)),
        ))
        .child(editor.notifications.settings(locale, move || {
            preferences.with(|settings| settings.system_notification)
        }));
    let pet = session.pet.clone();
    scroll().app_class("flex-1 min-h-0").child(
        view()
            .app_class("p-8 gap-4")
            .child(ui::heading(locale.label("navigation.settings")))
            .child(
                ui::card(Card::Panel)
                    .child(ui::heading(locale.label("settings.appearance")))
                    .child(ui::caption(locale.label("settings.appearance_detail")))
                    .child(appearance)
                    .child(ui::heading(locale.label("settings.language")))
                    .child(ui::caption(locale.label("settings.language_detail")))
                    .child(languages)
                    .child(dynamic(move || {
                        feedback.get().map(|key| ui::error(locale.text(key)))
                    })),
            )
            .child(agent_options(&session))
            .child(
                view()
                    .app_class("flex-row gap-4")
                    .child(notification)
                    .child(autostart(&session)),
            )
            .child(
                ui::card(Card::Panel)
                    .child(ui::heading(locale.label("monitor.pet.settingsTitle")))
                    .child(
                        ui::action(
                            locale.label("monitor.pet.settingsTitle"),
                            Action::Standard,
                            move || pet.show_settings(),
                        )
                        .test_id("pet-settings-open")
                        .self_start(),
                    ),
            )
            .child(application(&session))
            .child(sponsor(locale)),
    )
}

/// 所有选项取同一个公开 Agent 能力目录并在回执成功后同步到其它页。
fn agent_options(session: &Session) -> View {
    let locale = session.locale;
    let flags = session.agents;
    let running = signal(false);
    let failed = signal(false);
    let mut controls = view().app_class("flex-row flex-wrap gap-4");
    for entry in public_ai_capabilities() {
        let Some(tool) = entry.monitor_tool else {
            continue;
        };
        let service = session.usage();
        controls = controls.child(ui::toggle(
            entry.name,
            move || {
                flags.with(|enabled| enabled.as_ref().is_some_and(|tools| tools.contains(&tool)))
            },
            move || running.get() || flags.with(Option::is_none),
            move |enabled| mutate_agents(service.clone(), flags, running, failed, tool, enabled),
        ));
    }
    ui::card(Card::Panel)
        .child(ui::heading(locale.label("settings.agent_panel_title")))
        .child(controls)
        .child(when(failed, move || {
            ui::error(locale.label("ui.failureTitle"))
        }))
}

/// 开关只变更一个 Agent，后台接收的是当次已确认的集合。
fn mutate_agents(
    service: Option<std::sync::Arc<loki_metris_service::usage_service::UsageService>>,
    flags: Signal<Option<Vec<AiTool>>>,
    busy: Signal<bool>,
    failed: Signal<bool>,
    tool: AiTool,
    enabled: bool,
) {
    if busy.get_untracked() {
        return;
    }
    let (Some(service), Some(mut tools)) = (service, flags.get_untracked()) else {
        return;
    };
    tools.retain(|current| *current != tool);
    if enabled {
        tools.push(tool);
    }
    busy.set(true);
    failed.set(false);
    spawn(async move {
        if let Ok(receiver) = service.save_enabled_ai_tools(tools)
            && let Ok(Ok(saved)) = receiver.await
        {
            flags.set(Some(saved.enabled_ai_tools));
        } else {
            failed.set(true);
        }
        busy.set(false);
    });
}

/// 自启只读取同一个 OS worker 的快照，未知状态有显式重试。
fn autostart(session: &Session) -> View {
    let locale = session.locale;
    let enabled = signal(None::<bool>);
    let busy = signal(false);
    let failed = signal(false);
    let observer = session.clone();
    effect(move || {
        if !observer.showing(Page::Settings) {
            return;
        }
        let Some(runtime) = observer.runtime.clone() else {
            return;
        };
        runtime.reload_autostart();
        spawn(async move {
            loop {
                let current = runtime.autostart_state();
                enabled.set(current.enabled);
                busy.set(current.busy);
                failed.set(current.error);
                timer(Duration::from_millis(300)).await;
            }
        });
    });
    let runtime = session.runtime.clone();
    let retry = runtime.clone();
    ui::card(Card::Panel)
        .flex_1()
        .child(ui::heading(locale.label("settings.autostart")))
        .child(ui::caption(locale.label("settings.autostart_detail")))
        .child(ui::toggle(
            locale.label("settings.autostart"),
            move || enabled.get().unwrap_or(false),
            move || busy.get() || enabled.get().is_none(),
            move |next| {
                if let Some(runtime) = &runtime {
                    runtime.set_autostart(next);
                }
            },
        ))
        .child(when(failed, move || {
            ui::error(locale.label("settings.autostart_error"))
        }))
        .child(when(
            move || enabled.get().is_none() && !busy.get(),
            move || {
                let runtime = retry.clone();
                ui::action(
                    locale.label("settings.capability_retry"),
                    Action::Standard,
                    move || {
                        if let Some(runtime) = &runtime {
                            runtime.reload_autostart();
                        }
                    },
                )
                .self_start()
            },
        ))
}

/// 版本和日志取当前构建，检查更新按钮只发起一次只读查询。
fn application(session: &Session) -> View {
    let locale = session.locale;
    let result = signal(None::<Result<UpdateFinding, ()>>);
    let checking = signal(false);
    let notes_open = signal(false);
    let link_failed = signal(false);
    let service = session.usage();
    ui::card(Card::Panel)
        .child(ui::heading(locale.label("settings.application")))
        .child(text(move || {
            format!("{} v{}", locale.name(), env!("CARGO_PKG_VERSION"))
        }))
        .child(
            view()
                .app_class("flex-row flex-wrap gap-2")
                .child(ui::action(
                    locale.label("settings.release_notes_action"),
                    Action::Standard,
                    move || notes_open.set(true),
                ))
                .child(ui::action(
                    locale.label("settings.github_repository_action"),
                    Action::Standard,
                    move || {
                        spawn(async move {
                            link_failed.set(!open_url(REPOSITORY).await);
                        });
                    },
                ))
                .child(
                    ui::action(
                        locale.label("settings.update_check_action"),
                        Action::Primary,
                        move || {
                            let Some(service) = service.clone() else {
                                return;
                            };
                            if checking.get_untracked() {
                                return;
                            }
                            checking.set(true);
                            result.set(None);
                            spawn(async move {
                                let outcome = receive(service.check_latest_release())
                                    .await
                                    .ok()
                                    .and_then(|tag| {
                                        update_check::compare(env!("CARGO_PKG_VERSION"), &tag)
                                    })
                                    .ok_or(());
                                result.set(Some(outcome));
                                checking.set(false);
                            });
                        },
                    )
                    .busy(checking)
                    .disabled(checking),
                ),
        )
        .child(when(link_failed, move || {
            ui::error(locale.label("settings.github_repository_error"))
        }))
        .child(dynamic(move || {
            result.get().map(|finding| match finding {
                Ok(UpdateFinding::Available(tag)) => ui::caption(
                    locale
                        .text("settings.update_check_available")
                        .replacen("{}", &tag, 1)
                        .replacen("{}", RELEASES, 1),
                ),
                Ok(UpdateFinding::UpToDate) => ui::caption(
                    locale
                        .text("settings.update_check_up_to_date")
                        .replace("{}", concat!("v", env!("CARGO_PKG_VERSION"))),
                ),
                Err(()) => ui::error(locale.text("settings.update_check_failed")),
            })
        }))
        .child(when(notes_open, move || release_notes(locale, notes_open)))
}

/// 已冻结发布条目由同一嵌入字节提供，普通构建展示真实空态。
fn release_notes(locale: ui::locale::Locale, open: Signal<bool>) -> impl IntoElement {
    let mut list = view().app_class("gap-4");
    if crate::release_notes::RELEASE_NOTES.is_empty() {
        list = list.child(ui::caption(locale.text("about.no_releases")));
    }
    for (version, date, features, fixes) in crate::release_notes::RELEASE_NOTES {
        let mut item = ui::card(Card::Detail).child(ui::heading(format!("{version} · {date}")));
        for (label, changes) in [
            ("about.release_features", *features),
            ("about.release_fixes", *fixes),
        ] {
            item = item.child(text(locale.text(label)).font_weight(FontWeight::SEMIBOLD));
            if changes.is_empty() {
                item = item.child(ui::caption(locale.text("about.no_changes")));
            }
            for (en, zh) in changes {
                item = item.child(text(if locale.code() == "zh-CN" { *zh } else { *en }));
            }
        }
        list = list.child(item);
    }
    nsh_base::dialog().on_cancel(move || open.set(false)).child(
        ui::card(Card::Panel)
            .w(px(580.0))
            .max_h(px(640.0))
            .child(ui::heading(locale.label("about.release_notes")))
            .child(scroll().flex_1().child(list))
            .child(
                ui::action(locale.label("about.close"), Action::Standard, move || {
                    open.set(false)
                })
                .self_end(),
            ),
    )
}

/// 赞助卡复用用户原有本地素材和辅助名称。
fn sponsor(locale: ui::locale::Locale) -> View {
    let mut pictures = view().app_class("flex-row flex-wrap gap-4");
    for (kind, source, name, alt) in [
        (
            "image/png",
            &include_bytes!("../../assets/sponsor/wechat-pay.png")[..],
            "settings.sponsor_wechat_label",
            "settings.sponsor_wechat_alt",
        ),
        (
            "image/jpeg",
            &include_bytes!("../../assets/sponsor/alipay.jpg")[..],
            "settings.sponsor_alipay_label",
            "settings.sponsor_alipay_alt",
        ),
    ] {
        pictures = pictures.child(
            ui::card(Card::Detail)
                .child(text(locale.label(name)))
                .child(
                    image(ui::encoded_image(kind, source))
                        .app_class("w-36 h-36")
                        .label(locale.label(alt)),
                ),
        );
    }
    ui::card(Card::Panel)
        .child(ui::heading(locale.label("settings.sponsor_title")))
        .child(ui::caption(locale.label("settings.sponsor_description")))
        .child(pictures)
}
