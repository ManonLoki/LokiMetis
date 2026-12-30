//! 外观、语言、自启、通知和 Agent 选项各自消费已确认的保存结果。

use crate::controls::{self, Action};
use super::{Page, Session, dashboard::receive};
use crate::{
    preferences::{LanguageChoice, PreferencePatch, Preferences},
    runtime,
    ui::{self, Card},
};
use loki_metris_core::{AiTool, public_ai_capabilities};
use nsh_core::{
    element::{Owner, desktop::MenuItem, set_color_scheme},
    platform::Appearance,
    prelude::*,
};
use std::sync::Arc;

/// 设置页和托盘共享同一个偏好提交入口及已确认状态。
#[derive(Clone)]
pub(super) struct Editor {
    runtime: Option<Arc<runtime::Runtime>>,
    preferences: Signal<Preferences>,
    login: super::login::Login,
    locale: crate::locale::Locale,
    notifications: super::notifications::Notifications,
    owner: Owner,
    busy: Signal<bool>,
    feedback: Signal<Option<&'static str>>,
}

impl Editor {
    /// 保存成功后才改变外观、语言或系统通知调度。
    pub(super) fn new(
        runtime: Option<Arc<runtime::Runtime>>,
        preferences: Signal<Preferences>,
        locale: crate::locale::Locale,
        notifications: super::notifications::Notifications,
    ) -> Self {
        Self {
            login: super::login::Login::new(
                runtime.as_ref().is_some_and(|runtime| !runtime.isolated),
            ),
            runtime,
            preferences,
            locale,
            notifications,
            owner: Owner::current(),
            busy: signal(false),
            feedback: signal(None),
        }
    }

    /// 窗口重新获得焦点时同步系统设置，不改动用户偏好。
    pub(super) fn refresh_login(&self) {
        self.login.refresh();
    }

    /// 托盘和设置面板从同一份已确认偏好生成，菜单回调读取最新值。
    pub(super) fn tray_items(&self) -> [MenuItem; 2] {
        let saved = self.preferences.with(Preferences::notifications_enabled);
        let write = self.clone();
        let login = self.login.clone();
        [
            MenuItem::new(self.locale.text("settings.autostart"))
                .checked(login.checked())
                .disabled(login.disabled())
                .on_select(move || login.toggle()),
            MenuItem::new(self.notifications.menu_label(self.locale, saved))
                .checked(saved)
                .disabled(self.busy.get())
                .on_select(move || {
                    let next = !write
                        .preferences
                        .with_untracked(Preferences::notifications_enabled);
                    write.save(PreferencePatch::SystemNotification(next));
                }),
        ]
    }

    /// 通知意图和系统授权分别展示，保存期间防止重复提交。
    fn notification_card(&self) -> View {
        let locale = self.locale;
        let preferences = self.preferences;
        let preference_busy = self.busy;
        let editor = self.clone();
        ui::card(Card::Panel)
            .flex_1()
            .child(ui::heading(locale.label("settings.system_notification")))
            .child(controls::toggle(
                locale.label("settings.system_notification"),
                move || preferences.with(Preferences::notifications_enabled),
                move || preference_busy.get(),
                move |enabled| editor.save(PreferencePatch::SystemNotification(enabled)),
            ))
            .child(self.notifications.settings(locale, move || {
                preferences.with(Preferences::notifications_enabled)
            }))
    }

    /// 托盘与主窗明确显示同一次保存的进度。
    fn save(&self, patch: PreferencePatch) {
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
                        state
                            .preferences
                            .update(|settings| settings.apply(received));
                        match received {
                            PreferencePatch::Theme(theme) => set_color_scheme(theme),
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
    let feedback = editor.feedback;
    let preferences = editor.preferences;
    let save = {
        let editor = editor.clone();
        move |patch| editor.save(patch)
    };
    let mut appearance = controls::segments();
    for (choice, label) in [
        (Appearance::System, "settings.system"),
        (Appearance::Light, "settings.light"),
        (Appearance::Dark, "settings.dark"),
    ] {
        let save = save.clone();
        appearance = appearance.child(controls::segment(
            locale.label(label),
            move || preferences.with(|value| value.selected(PreferencePatch::Theme(choice))),
            move || {
                save(PreferencePatch::Theme(choice));
            },
        ));
    }
    let mut languages = controls::segments();
    for (choice, label) in [
        (LanguageChoice::System, "settings.system"),
        (LanguageChoice::Chinese, "settings.chinese"),
        (LanguageChoice::English, "settings.english"),
    ] {
        let save = save.clone();
        languages = languages.child(controls::segment(
            locale.label(label),
            move || preferences.with(|value| value.selected(PreferencePatch::Language(choice))),
            move || {
                save(PreferencePatch::Language(choice));
            },
        ));
    }
    let notification = editor.notification_card();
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
                        controls::action(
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
        controls = controls.child(controls::toggle(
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

/// 打开设置时立即复读系统状态，停留期间不轮询。
fn autostart(session: &Session) -> View {
    let locale = session.locale;
    let item = session.editor.login.clone();
    let observer = session.clone();
    effect(move || {
        if observer.showing(Page::Settings) {
            observer.editor.refresh_login();
        }
    });
    let checked = item.clone();
    let disabled = item.clone();
    let toggle = item.clone();
    ui::card(Card::Panel)
        .flex_1()
        .child(ui::heading(locale.label("settings.autostart")))
        .child(ui::caption(locale.label("settings.autostart_detail")))
        .child(controls::toggle(
            locale.label("settings.autostart"),
            move || checked.checked(),
            move || disabled.disabled(),
            move |next| toggle.set(next),
        ))
        .child(when(item.failed, move || {
            let retry = item.clone();
            view()
                .child(ui::error(locale.label("settings.autostart_error")))
                .child(
                    controls::action(
                        locale.label("settings.capability_retry"),
                        Action::Standard,
                        move || retry.refresh(),
                    )
                    .self_start(),
                )
        }))
}

/// 使用构建时的版本和本地更新日志，未配置更新源的应用不发起网络请求。
fn application(session: &Session) -> View {
    let locale = session.locale;
    let notes_open = signal(false);
    ui::card(Card::Panel)
        .child(ui::heading(locale.label("settings.application")))
        .child(text(move || {
            format!("{} v{}", locale.name(), crate::manifest::version())
        }))
        .child(
            controls::action(
                locale.label("settings.release_notes_action"),
                Action::Standard,
                move || notes_open.set(true),
            )
            .self_start(),
        )
        .child(when(notes_open, move || release_notes(locale, notes_open)))
}

/// 已冻结发布条目由同一嵌入字节提供，普通构建展示真实空态。
fn release_notes(locale: crate::locale::Locale, open: Signal<bool>) -> impl IntoElement {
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
                controls::action(locale.label("about.close"), Action::Standard, move || {
                    open.set(false)
                })
                .self_end(),
            ),
    )
}

/// 赞助卡复用用户原有本地素材和辅助名称。
fn sponsor(locale: crate::locale::Locale) -> View {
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
                    image(crate::media::encoded_image(kind, source))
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
