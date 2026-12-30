//! 四态档案编辑器，工具切换时保留独立草稿。

use crate::controls::{self, Action};
use super::super::{behavior_key, tool_name};
use super::{Catalog, Page, Session, Tab, error_text, media, receive};
use crate::{locale::Locale, ui::{self, Card}};
use loki_metris_core::{
    AiProfileDraft, AiTool, HookBehavior, HookContent, HookError, profile_slot_range,
    public_monitor_ai_tools,
};
use loki_metris_service::usage_service::UsageService;
use nsh_base::SelectItem;
use nsh_core::{element::Owner, prelude::*};
use std::sync::Arc;

/// 各行为的文案和图片在更新其他字段时保留原输入焦点。
#[derive(Clone, Copy)]
struct Behavior {
    kind: HookBehavior,
    content: Signal<String>,
    image: Signal<String>,
}

#[derive(Clone, Copy)]
/// 一个编辑器绑定一个工具与四组独立输入。
struct Editor {
    tool: AiTool,
    owner: Owner,
    slot: Signal<u8>,
    states: [Behavior; 4],
    saved: Signal<AiProfileDraft>,
    busy: Signal<bool>,
    result: Signal<Option<Result<(), HookError>>>,
}

impl Editor {
    /// 初始化各工具的默认槽位，实际草稿等待服务回执。
    fn new(tool: AiTool) -> Self {
        Self {
            tool,
            owner: Owner::current(),
            slot: signal(profile_slot_range().default),
            states: HookBehavior::DISPLAY_BEHAVIORS.map(|kind| Behavior {
                kind,
                content: signal(String::new()),
                image: signal(String::new()),
            }),
            saved: signal(AiProfileDraft::default_for(tool)),
            busy: signal(false),
            result: signal(None),
        }
    }

    /// 从已验证的草稿重置槽位和四态输入。
    fn load(self, draft: AiProfileDraft) {
        self.slot.set(draft.slot);
        for state in self.states {
            if let Some(hook) = draft.hooks.iter().find(|hook| hook.behavior == state.kind) {
                state.content.set(hook.content.clone());
                state.image.set(hook.image.clone());
            }
        }
        self.saved.set(draft);
    }

    /// 把各字段合成为 core 可验证的保存意图。
    fn draft(self) -> AiProfileDraft {
        AiProfileDraft {
            tool: self.tool,
            slot: self.slot.get(),
            hooks: self
                .states
                .into_iter()
                .map(|state| HookContent {
                    behavior: state.kind,
                    content: state.content.get(),
                    image: state.image.get(),
                })
                .collect(),
        }
    }

    /// 槽位的可选范围和输入校验都来自 core。
    fn slot_selector(self, locale: Locale) -> impl IntoElement {
        let range = profile_slot_range();
        let options = (range.min..=range.max)
            .map(|slot| {
                SelectItem::new(
                    slot.to_string(),
                    nsh_core::t!("monitor.slot.position", locale = locale.code(), slot = slot),
                )
            })
            .collect();
        controls::select(
            locale.text("monitor.slot.groupAria"),
            options,
            move || Some(self.slot.get().to_string().into()),
            move |value| {
                if let Some(slot) = value.and_then(|value| value.parse::<u8>().ok())
                    && (range.min..=range.max).contains(&slot)
                {
                    self.slot.set(slot);
                }
            },
        )
    }

    /// 点击和可用状态使用相同判断，避免回执未到时或草稿未改动时重复保存。
    fn can_save(self) -> bool {
        !self.busy.get() && self.saved.with(|saved| &self.draft() != saved)
    }

    /// 保存过程中继续编辑时只更新已确认基线，保留后续草稿。
    fn save(self, service: &UsageService) {
        if !untracked(|| self.can_save()) {
            return;
        }
        let submitted = self.draft();
        let receipt = service.save_monitor_profile_draft(submitted.clone());
        self.busy.set(true);
        self.owner.run(|| {
            spawn(async move {
                match receive(receipt).await {
                    Ok(saved) => {
                        if self.draft() == submitted {
                            self.load(saved);
                        } else {
                            self.saved.set(saved);
                        }
                        self.result.set(Some(Ok(())));
                    }
                    Err(error) => self.result.set(Some(Err(error))),
                }
                self.busy.set(false);
            })
        });
    }
}

/// 只编辑全局已启用的 Agent，未启用的历史草稿保存在服务端。
pub(in crate::desktop::monitor) fn profiles(
    session: Session,
    tab: Signal<Tab>,
    catalog: Catalog,
) -> View {
    let locale = session.locale;
    let agents = session.agents;
    let chosen = signal(None::<AiTool>);
    let loaded = signal(false);
    let problem = signal(None::<HookError>);
    let retry = signal(0_u64);
    let editors: Arc<[Editor]> = public_monitor_ai_tools().map(Editor::new).collect();
    let service = session.usage();
    let query_service = service.clone();
    let query_editors = editors.clone();
    effect(move || {
        if !session.showing(Page::Monitor) || tab.get() != Tab::Profiles {
            return;
        }
        retry.get();
        if loaded.get_untracked() {
            return;
        }
        let Some(service) = query_service.clone() else {
            return;
        };
        let editors = query_editors.clone();
        spawn(async move {
            match receive(service.list_monitor_profile_drafts()).await {
                Ok(data) => {
                    for draft in data.drafts {
                        if let Some(editor) =
                            editors.iter().find(|editor| editor.tool == draft.tool)
                        {
                            editor.load(draft);
                        }
                    }
                    loaded.set(true);
                    problem.set(None);
                }
                Err(error) => problem.set(Some(error)),
            }
        });
    });
    ui::card(Card::Panel)
        .child(ui::heading(locale.label("monitor.management.title")))
        .child(ui::caption(locale.label("monitor.management.description")))
        .child(dynamic(move || {
            let mut controls = view().gap_3();
            if let Some(error) = problem.get() {
                return controls.child(ui::error(error_text(locale, &error))).child(
                    controls::action(locale.label("ui.retry"), Action::Standard, move || {
                        retry.update(|value| *value += 1)
                    })
                    .self_start(),
                );
            }
            let Some(enabled) = agents.get().filter(|_| loaded.get()) else {
                return controls.child(ui::caption(locale.label("monitor.picker.loading")));
            };
            let Some(tool) = chosen
                .get()
                .filter(|tool| enabled.contains(tool))
                .or_else(|| enabled.first().copied())
            else {
                return controls.child(ui::caption(locale.label("monitor.management.noClient")));
            };
            let mut tabs = controls::segments().flex_wrap();
            for item in enabled {
                tabs = tabs.child(controls::segment(
                    tool_name(item),
                    move || item == tool,
                    move || chosen.set(Some(item)),
                ));
            }
            controls = controls.child(tabs);
            if let Some(editor) = editors.iter().find(|editor| editor.tool == tool).copied()
                && let Some(service) = service.clone()
            {
                controls = controls.child(editor_view(locale, editor, catalog.clone(), service));
            }
            controls
        }))
}

/// 渲染槽位选择、四态配置和同一编辑会话的保存回执。
fn editor_view(
    locale: Locale,
    editor: Editor,
    catalog: Catalog,
    service: Arc<UsageService>,
) -> View {
    let mut behaviors = view().app_class("flex-row flex-wrap gap-3");
    for state in editor.states {
        behaviors = behaviors.child(behavior(locale, state, catalog.clone()));
    }
    view()
        .gap_4()
        .child(
            view()
                .app_class("flex-row flex-wrap items-center gap-3")
                .child(ui::caption(locale.label("monitor.slot.title")))
                .child(editor.slot_selector(locale)),
        )
        .child(ui::heading(
            locale.label("monitor.management.behaviorDisplay"),
        ))
        .child(behaviors)
        .child(dynamic(move || {
            editor.result.get().map(|result| match result {
                Ok(()) => ui::badge(locale.text("monitor.management.saved")).into_element(),
                Err(error) => ui::error(error_text(locale, &error)).into_element(),
            })
        }))
        .child(
            controls::action(
                locale.label("monitor.management.save"),
                Action::Primary,
                move || editor.save(&service),
            )
            .disabled(move || !editor.can_save())
            .self_end(),
        )
}

/// 预览和直接上传采用当前行为的独立图片选择。
fn behavior(locale: Locale, state: Behavior, catalog: Catalog) -> View {
    let snapshot = catalog.snapshot;
    let selected = state.image;
    let upload = catalog.clone();
    ui::card(Card::Detail)
        .flex_1()
        .min_w(px(320.0))
        .child(ui::heading(locale.label(behavior_key(state.kind))))
        .child(dynamic(move || {
            let current = selected.get();
            let item = snapshot.with(|data| {
                data.as_ref()?
                    .gallery
                    .images
                    .iter()
                    .find(|item| item.id == current)
                    .cloned()
            });
            let source = item.as_ref().and_then(|item| media(snapshot, item));
            match source.zip(item) {
                Some((source, item)) => view().app_class("h-28 items-center justify-center").child(
                    crate::media::gallery_image(item.format, source, item.filename, false),
                ),
                None => view()
                    .app_class("h-28 items-center justify-center bg-card rounded-lg")
                    .child(ui::caption(locale.text(if current.is_empty() {
                        "monitor.management.notConfigured"
                    } else {
                        "monitor.images.unavailable"
                    }))),
            }
        }))
        .child(dynamic(move || {
            let mut options = vec![SelectItem::new("", locale.text("monitor.picker.clear"))];
            snapshot.with(|data| {
                if let Some(data) = data {
                    options.extend(
                        data.gallery
                            .images
                            .iter()
                            .map(|item| SelectItem::new(item.id.clone(), item.filename.clone())),
                    );
                }
            });
            controls::select(
                locale.text("monitor.picker.field"),
                options,
                move || Some(selected.get().into()),
                move |value| selected.set(value.unwrap_or_default().to_string()),
            )
        }))
        .child(
            controls::action(
                locale.label("monitor.picker.uploadSingle"),
                Action::Standard,
                move || upload.upload(locale, Some(selected)),
            )
            .disabled(catalog.busy)
            .self_start(),
        )
        .child(ui::caption(locale.label("monitor.management.content")))
        .child(
            controls::field(
                locale.label("monitor.management.contentPlaceholder"),
                state.content,
            )
            .multiline(true)
            .h(px(96.0)),
        )
}
