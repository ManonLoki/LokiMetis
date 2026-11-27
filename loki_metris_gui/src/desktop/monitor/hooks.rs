//! 显式管理各 Agent 的配置文件位置和 Hooks 写入回执。

use super::{Page, Session, Tab, error_text, receive, tool_name};
use crate::ui::{self, Action, Card, locale::Locale};
use loki_metris_core::{
    AiTool, HookConfigLocation, HookConfigWriteResult, HookError, HookWriteOutcome,
    public_monitor_ai_tools,
};
use loki_metris_service::usage_service::UsageService;
use nsh_core::{
    element::{Owner, pick_paths},
    file_dialog::OpenDialog,
    prelude::*,
};
use std::sync::Arc;

/// 编辑器信号属于整页，切换工具时保留各自的路径和已经接收的回执。
#[derive(Clone, Copy)]
struct Editor {
    tool: AiTool,
    owner: Owner,
    saved: Signal<Option<HookConfigLocation>>,
    draft: Signal<String>,
    busy: Signal<bool>,
    receipt: Signal<Option<Result<HookConfigWriteResult, HookError>>>,
}

impl Editor {
    /// 为每个工具建立独立已保存位置和目录草稿。
    fn new(tool: AiTool) -> Self {
        Self {
            tool,
            owner: Owner::current(),
            saved: signal_with(None, SignalEquals::Never),
            draft: signal(String::new()),
            busy: signal(false),
            receipt: signal_with(None, SignalEquals::Never),
        }
    }

    /// 以返回的实际位置更新基线，保留提交之后的用户输入。
    fn accept(self, location: HookConfigLocation, submitted: &str) {
        if self.draft.with_untracked(|draft| draft == submitted) {
            self.draft.set(location.directory.clone());
        }
        self.saved.set(Some(location));
    }

    /// 目录去除首尾空白后与已确认配置比较。
    fn dirty(self) -> bool {
        let saved = self.saved.get();
        self.draft.with(|value| {
            saved
                .as_ref()
                .is_some_and(|saved| value.trim() != saved.directory)
        })
    }
}

/// 每项真实路径只从宿主读取，空路径用于明确恢复默认。
pub(super) fn view(session: Session, tab: Signal<Tab>) -> View {
    let locale = session.locale;
    let agents = session.agents;
    let selected = signal(None::<AiTool>);
    let retry = signal(0_u64);
    let loaded = signal(false);
    let problem = signal(None::<HookError>);
    let editors: Arc<[Editor]> = public_monitor_ai_tools().map(Editor::new).collect();
    let service = session.usage();
    let query_service = service.clone();
    let query_editors = editors.clone();
    effect(move || {
        if !session.showing(Page::Monitor) || tab.get() != Tab::Hooks {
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
            match receive(service.list_monitor_hook_locations()).await {
                Ok(locations) => {
                    for location in locations {
                        if let Some(editor) =
                            editors.iter().find(|editor| editor.tool == location.tool)
                        {
                            editor.accept(location, "");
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
        .child(ui::heading(locale.label("monitor.settings.title")))
        .child(dynamic(move || {
            let mut panel = nsh_core::element::view().gap_3();
            if let Some(error) = problem.get() {
                return panel.child(ui::error(error_text(locale, &error))).child(
                    ui::action(locale.label("ui.retry"), Action::Standard, move || {
                        retry.update(|value| *value += 1)
                    })
                    .self_start(),
                );
            }
            let Some(enabled) = agents.get().filter(|_| loaded.get()) else {
                return panel.child(ui::caption(locale.label("monitor.picker.loading")));
            };
            let Some(tool) = selected
                .get()
                .filter(|tool| enabled.contains(tool))
                .or_else(|| enabled.first().copied())
            else {
                return panel.child(ui::caption(
                    locale.label("monitor.settings.chooseAgentFirst"),
                ));
            };
            let mut tabs = ui::segments().flex_wrap();
            for enabled in enabled {
                tabs = tabs.child(ui::segment(
                    tool_name(enabled),
                    move || enabled == tool,
                    move || selected.set(Some(enabled)),
                ));
            }
            panel = panel.child(tabs);
            if let Some(editor) = editors.iter().find(|editor| editor.tool == tool).copied()
                && let Some(service) = service.clone()
            {
                panel = panel.child(editor_view(locale, editor, service));
            }
            panel
        }))
}

/// 以只读配置路径和显式写入按钮呈现真实文件位置。
fn editor_view(locale: Locale, state: Editor, service: Arc<UsageService>) -> View {
    let save_service = service.clone();
    let reset_service = service.clone();
    nsh_core::element::view()
        .gap_3()
        .child(ui::caption(locale.label("monitor.settings.directory")))
        .child(
            ui::field(
                locale.label("monitor.settings.directoryPlaceholder"),
                state.draft,
            )
            .test_id("monitor-hook-directory"),
        )
        .child(dynamic(move || {
            let mut files = nsh_core::element::view().gap_1();
            if let Some(location) = state.saved.get() {
                files = files
                    .child(ui::caption(locale.text("monitor.settings.configFile")))
                    .child(text(location.config_path).selectable(true));
                if !location.additional_config_paths.is_empty() {
                    files = files.child(ui::caption(
                        locale.text("monitor.settings.additionalConfigFiles"),
                    ));
                }
                for path in location.additional_config_paths {
                    files = files.child(text(path).selectable(true));
                }
            }
            files
        }))
        .child(
            nsh_core::element::view()
                .app_class("flex-row flex-wrap gap-2")
                .child(
                    ui::action(
                        locale.label("monitor.settings.chooseDirectory"),
                        Action::Standard,
                        move || {
                            if state.busy.get_untracked() {
                                return;
                            }
                            state.busy.set(true);
                            let answer = pick_paths(
                                OpenDialog::folders()
                                    .title(locale.text("monitor.settings.directoryDialogTitle")),
                            );
                            state.owner.run(|| {
                                spawn(async move {
                                    match answer.await {
                                        Ok(Some(paths)) => {
                                            if let Some(path) = paths.first() {
                                                state
                                                    .draft
                                                    .set(path.to_string_lossy().into_owned());
                                            }
                                        }
                                        Ok(None) => {}
                                        Err(_) => state
                                            .receipt
                                            .set(Some(Err(HookError::new("ui.failureTitle")))),
                                    }
                                    state.busy.set(false);
                                })
                            });
                        },
                    )
                    .disabled(state.busy),
                )
                .child(
                    ui::action(
                        locale.label("monitor.settings.saveDirectory"),
                        Action::Standard,
                        move || save_directory(state, save_service.clone(), false),
                    )
                    .disabled(move || {
                        state.busy.get()
                            || !state.dirty()
                            || state.draft.with(|value| value.trim().is_empty())
                    }),
                )
                .child(
                    ui::action(
                        locale.label("monitor.settings.restoreDirectory"),
                        Action::Standard,
                        move || save_directory(state, reset_service.clone(), true),
                    )
                    .disabled(move || {
                        state.busy.get()
                            || state.saved.with(|location| {
                                location.as_ref().is_none_or(|location| !location.is_custom)
                            })
                    }),
                )
                .child(
                    ui::action(
                        locale.label("monitor.settings.write"),
                        Action::Primary,
                        move || {
                            if state.busy.get_untracked() {
                                return;
                            }
                            state.busy.set(true);
                            let receipt = service.write_monitor_hook_config(state.tool);
                            state.owner.run(|| {
                                spawn(async move {
                                    state.receipt.set(Some(receive(receipt).await));
                                    state.busy.set(false);
                                })
                            });
                        },
                    )
                    .disabled(move || state.busy.get() || state.dirty()),
                ),
        )
        .child(dynamic(move || {
            state.receipt.get().map(|value| match value {
                Err(error) => {
                    nsh_core::element::view().child(ui::error(error_text(locale, &error)))
                }
                Ok(result) => written(locale, result),
            })
        }))
}

/// 保存或恢复本工具目录，等待宿主完成实际写入。
fn save_directory(state: Editor, service: Arc<UsageService>, restore: bool) {
    if state.busy.get_untracked() {
        return;
    }
    let draft = state.draft.get_untracked();
    let directory = if restore {
        String::new()
    } else {
        draft.trim().to_owned()
    };
    state.busy.set(true);
    let receipt = service.save_hook_config_directory(state.tool, directory);
    state.owner.run(|| {
        spawn(async move {
            match receive(receipt).await {
                Ok(location) => {
                    state.accept(location, &draft);
                    state.receipt.set(None);
                }
                Err(error) => state.receipt.set(Some(Err(error))),
            }
            state.busy.set(false);
        })
    });
}

/// 从稳定回执枚举选择激活说明。
fn written(locale: Locale, result: HookConfigWriteResult) -> View {
    let outcome = match result.outcome {
        HookWriteOutcome::Unchanged => "unchanged",
        HookWriteOutcome::Active => "active",
        HookWriteOutcome::RestartRequired => "restartRequired",
        HookWriteOutcome::CodexReviewRequired => "codexReviewRequired",
        HookWriteOutcome::WorkBuddyReviewRequired => "workBuddyReviewRequired",
        HookWriteOutcome::CodeBuddyReviewRequired => "codeBuddyReviewRequired",
        HookWriteOutcome::HermesEnableRequired => "hermesEnableRequired",
        HookWriteOutcome::OpenClawEnableRequired => "openClawEnableRequired",
    };
    nsh_core::element::view().gap_2().child(ui::badge(
        locale
            .text("monitor.settings.written")
            .replace("%{file}", &result.filename)
            .replace(
                "%{outcome}",
                &locale.text(&format!("monitor.outcome.{outcome}")),
            ),
    ))
}
