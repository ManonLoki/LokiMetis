//! 桌宠两扇窗口共用已确认偏好，Hook 位置与今日摘要仍由 core 投影。

use super::monitor::receive;
use crate::ui::locale::Locale;
use loki_metris_core::{
    AiProfileDraft, HookError, PetOverlayPage, PetOverlayPosition, PetOverlayToolState,
    PetPreferenceChange, PetSizeRange, PetWindowPreferences, TodayUsageDisplay,
    first_populated_pet_slot, pet_overlay_page_index, project_available_pet_overlay_page,
};
use loki_metris_service::{
    monitor::{images::MonitorGallerySnapshot, settings::MonitorSettings},
    usage_service::{PetShutdownPlan, UsageService},
};
use nsh_core::{desktop::DisplayId, element::Owner, prelude::*};
use std::{collections::VecDeque, sync::Arc, time::Duration};

mod geometry;
mod window;

#[path = "today.rs"]
mod today;

/// 桌宠会话不绑定主窗口可见性。退出前读取最后一个已观察的原生位置。
#[derive(Clone)]
pub(super) struct Pet {
    service: Option<Arc<UsageService>>,
    owner: Owner,
    locale: Locale,
    pub visible: Signal<bool>,
    pub settings: Signal<bool>,
    preferences: Signal<PetWindowPreferences>,
    initial: Signal<Option<(Option<PetOverlayPosition>, u8)>>,
    page: Memo<PetOverlayPage>,
    gallery: Signal<Option<Arc<MonitorGallerySnapshot>>>,
    today: Signal<TodayUsageDisplay>,
    display: Signal<Option<DisplayId>>,
    position: Signal<Option<PetOverlayPosition>>,
    issue: Signal<Option<HookError>>,
    queue: Stored<VecDeque<(PetPreferenceChange, PetSizeRange)>>,
    busy: Signal<bool>,
    closing: Signal<bool>,
}

impl Pet {
    /// 启动桌宠的设置、事件与图库快照订阅。
    pub(super) fn new(service: Option<Arc<UsageService>>, locale: Locale) -> Self {
        let drafts = signal(Vec::<AiProfileDraft>::new());
        let events = signal(Vec::<PetOverlayToolState>::new());
        let gallery = signal_with(None::<Arc<MonitorGallerySnapshot>>, SignalEquals::Never);
        let preferences = signal(PetWindowPreferences::default());
        let page = computed(move || {
            let prefs = preferences.get();
            gallery.with(|gallery| {
                drafts.with(|drafts| {
                    events.with(|events| {
                        project_available_pet_overlay_page(
                            drafts,
                            events,
                            prefs.layout,
                            pet_overlay_page_index(prefs.layout, prefs.focused_slot),
                            |id| {
                                gallery
                                    .as_ref()
                                    .is_some_and(|gallery| gallery.bytes.contains_key(id))
                            },
                        )
                    })
                })
            })
        });
        let state = Self {
            service,
            owner: Owner::current(),
            locale,
            visible: signal(false),
            settings: signal(false),
            preferences,
            initial: signal(None),
            page,
            gallery,
            today: signal(TodayUsageDisplay::Pending),
            display: signal(None),
            position: signal(None),
            issue: signal(None),
            queue: stored(VecDeque::new()),
            busy: signal(false),
            closing: signal(false),
        };
        let Some(service) = state.service.clone() else {
            return state;
        };
        let control = service.clone();
        let visible = state.visible;
        effect(move || control.today_visible(visible.get()));
        let poll = state.clone();
        spawn(async move {
            let mut observed = None;
            let mut event_revision = None;
            let mut found_first = false;
            let mut read_error_at = None;
            while !poll.closing.get_untracked() {
                poll.today.set(service.today_display());
                if let Ok(status) = service.monitor_status()
                    && event_revision != Some(status.revision)
                {
                    event_revision = Some(status.revision);
                    events.set(status.pet_states);
                }
                let revision = service.monitor_catalog_revision();
                let needs_content =
                    visible.get_untracked() || poll.initial.get_untracked().is_none();
                if needs_content
                    && observed != Some(revision)
                    && read_error_at
                        .is_none_or(|at: std::time::Instant| at.elapsed() >= Duration::from_secs(2))
                {
                    let mut settings = None;
                    if poll.initial.get_untracked().is_none() {
                        match receive(service.monitor_settings()).await {
                            Ok(value) => settings = Some(value),
                            Err(error) => {
                                poll.issue.set(Some(error));
                            }
                        }
                    }
                    let (profile_data, image_data) = tokio::join!(
                        receive(service.list_monitor_profile_drafts()),
                        receive(service.list_monitor_images())
                    );
                    if poll.closing.get_untracked() {
                        break;
                    }
                    let mut retry_read = false;
                    match (profile_data, image_data) {
                        (Ok(profile_data), Ok(image_data))
                            if revision == service.monitor_catalog_revision() =>
                        {
                            drafts.set(profile_data.drafts);
                            gallery.set(Some(Arc::new(image_data)));
                        }
                        (Ok(_), Ok(_)) => retry_read = true,
                        (Err(error), _) | (_, Err(error)) => {
                            poll.issue.set(Some(error));
                            retry_read = true;
                        }
                    }
                    if let Some(settings) = settings {
                        poll.accept(settings);
                        poll.visible.set(true);
                    }
                    if retry_read || poll.initial.get_untracked().is_none() {
                        read_error_at = Some(std::time::Instant::now());
                    } else {
                        observed = Some(revision);
                        read_error_at = None;
                    }
                }
                if visible.get_untracked()
                    && !found_first
                    && !poll.busy.get_untracked()
                    && observed == Some(service.monitor_catalog_revision())
                {
                    let first = gallery.with(|gallery| {
                        drafts.with(|drafts| {
                            events.with(|events| {
                                first_populated_pet_slot(drafts, events, |id| {
                                    gallery
                                        .as_ref()
                                        .is_some_and(|gallery| gallery.bytes.contains_key(id))
                                })
                            })
                        })
                    });
                    if let Some(first) = first {
                        found_first = true;
                        if !page.get_untracked().page_has_image {
                            poll.change(PetPreferenceChange::FocusedSlot(first));
                        }
                    }
                }
                if !visible.get_untracked() && observed.is_some() {
                    gallery.set(None);
                    observed = None;
                }
                timer(Duration::from_millis(150)).await;
            }
        });
        state
    }

    /// 更新已确认设置，初次加载时另外记录恢复坐标。
    fn accept(&self, settings: MonitorSettings) {
        self.preferences.set(settings.pet_window);
        if self.initial.get_untracked().is_none() {
            self.initial.set(Some((
                settings.pet_overlay_position,
                settings.pet_overlay_position_version,
            )));
        }
        self.issue.set(None);
    }

    /// 以字段意图串行提交布局、尺寸或窗口行为。
    fn change(&self, change: PetPreferenceChange) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.closing.get_untracked() || self.initial.get_untracked().is_none() {
            return;
        }
        let layout = if let PetPreferenceChange::Layout(layout) = change {
            layout
        } else {
            self.preferences.get_untracked().layout
        };
        let range = geometry::range(self.display.get_untracked(), layout);
        if !self.queue.with(|queue| {
            if queue.len() >= 16 {
                return false;
            }
            queue.push_back((change, range));
            true
        }) || self.busy.get_untracked()
        {
            return;
        }
        self.busy.set(true);
        let state = self.clone();
        self.owner.run(|| {
            spawn(async move {
                while !state.closing.get_untracked() {
                    let Some((change, range)) = state.queue.with(VecDeque::pop_front) else {
                        break;
                    };
                    match receive(service.change_pet_preferences(change, range)).await {
                        Ok(settings) if !state.closing.get_untracked() => state.accept(settings),
                        Ok(_) => {}
                        Err(error) => state.issue.set(Some(error)),
                    }
                }
                state.busy.set(false);
            })
        });
    }

    /// 打开独立配置窗，让穿透期间仍可恢复鼠标交互。
    pub(super) fn show_settings(&self) {
        self.settings.set(true);
    }

    /// 创建共用状态的浮窗与配置窗。
    pub(super) fn windows(&self, reopen: impl Fn() + Copy + 'static) -> View {
        view()
            .child(window::overlay(self.clone()))
            .child(window::settings(self.clone(), reopen))
    }

    /// 切换进程内显隐，待设置确认后才接受窗口动作。
    pub(super) fn toggle(&self) {
        if self.initial.get_untracked().is_some() && !self.closing.get_untracked() {
            self.visible.update(|visible| *visible = !*visible);
        }
    }

    /// 通过设置事务恢复桌宠的鼠标输入。
    pub(super) fn recover_pointer(&self) {
        self.change(PetPreferenceChange::MousePassthrough(false));
    }

    /// 菜单只读取已确认的穿透偏好。
    pub(super) fn passthrough(&self) -> bool {
        self.preferences.with(|p| p.mouse_passthrough)
    }

    /// 冻结新动作并收集尚未提交的字段和最终位置。
    pub(super) fn shutdown(&self) -> PetShutdownPlan {
        self.closing.set(true);
        let mut layout = self.preferences.get_untracked().layout;
        let display = self.display.get_untracked();
        let changes = self.queue.with(|queue| {
            queue
                .drain(..)
                .map(|(change, _)| {
                    if let PetPreferenceChange::Layout(next) = change {
                        layout = next;
                    }
                    (change, geometry::range(display, layout))
                })
                .collect()
        });
        PetShutdownPlan {
            changes,
            position: self.position.get_untracked(),
        }
    }
}
