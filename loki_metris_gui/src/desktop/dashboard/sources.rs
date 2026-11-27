//! 数据源动作绑定所选客户端及稳定根 ID，交给现有串行 writer。

use super::{Dashboard, Provider, receive};
use crate::ui::{self, Action, Card};
use loki_metris_core::{
    RootDiscoveryLifecycle, RootDiscoveryScope, SourceClientKind, SourceRootSummary,
};
use loki_metris_service::usage_service::{SourceOperation, UsageResponse};
use nsh_core::{element::pick_paths, file_dialog::OpenDialog, prelude::*};

/// 来源列表、发现进度和单根操作在同一页显示。
pub(super) fn view(data: &Dashboard) -> View {
    let locale = data.session.locale;
    let Provider::Local(Some(client)) = data.provider.get() else {
        return ui::card(Card::Panel).child(ui::caption(locale.text("sources.page.description")));
    };
    let busy = data.source_busy;
    let feedback = data.source_notice;
    let mut layout = nsh_core::element::view().gap_4();
    let mut scan = ui::card(Card::Panel)
        .child(ui::heading(locale.text("sources.page.title")))
        .child(ui::caption(locale.text("sources.page.description")));
    if client != SourceClientKind::WorkBuddy {
        scan = scan.child(scan_controls(data, client, busy, feedback));
    }
    layout = layout.child(scan).child(dynamic(move || {
        feedback
            .get()
            .filter(|(owner, _)| *owner == client)
            .map(|(_, completed)| {
                if completed {
                    ui::caption(locale.text("sources.page.updatedTitle"))
                } else {
                    ui::error(locale.text("sources.page.updateErrorTitle"))
                }
            })
    }));
    let data = data.clone();
    layout.child(dynamic(move || {
        let observed = data.observed.get();
        let mut rows = nsh_core::element::view().gap_3();
        match observed.as_ref().map(Result::as_deref) {
            Some(Ok(UsageResponse::Sources(roots))) => {
                if roots.is_empty() {
                    rows = rows.child(ui::caption(locale.text("sources.table.empty")));
                }
                for root in roots {
                    rows = rows.child(source_row(&data, client, root, busy, feedback));
                }
            }
            Some(Err(_)) => rows = rows.child(ui::error(locale.text("sources.page.refreshError"))),
            _ => rows = rows.child(ui::caption(locale.text("sources.page.loading"))),
        }
        rows
    }))
}

/// 发现中支持取消，手动根只消费本次文件选择器预约。
fn scan_controls(
    data: &Dashboard,
    client: SourceClientKind,
    busy: Signal<bool>,
    feedback: Signal<Option<(SourceClientKind, bool)>>,
) -> View {
    let locale = data.session.locale;
    let manually = data.clone();
    let quick = data.clone();
    let full = data.clone();
    let cancel = data.session.usage();
    let watch = data.discovery;
    let scan = data.scan;
    let active =
        move || watch.with(|state| state.status.lifecycle == RootDiscoveryLifecycle::Running);
    let disabled = move || busy.get() || active() || scan.get().running;
    let controls = nsh_core::element::view()
        .app_class("flex-row flex-wrap gap-2")
        .child(
            ui::action(
                locale.label("sources.page.addRoot"),
                Action::Primary,
                move || {
                    manual(manually.clone(), client, busy, feedback);
                },
            )
            .disabled(disabled),
        )
        .child(
            ui::action(
                locale.label("sources.scan.quick"),
                Action::Standard,
                move || {
                    feedback.set(None);
                    if let Some(service) = quick.session.usage() {
                        let result =
                            service.start_discovery(client, RootDiscoveryScope::UserPriority);
                        if result.is_err() {
                            feedback.set(Some((client, false)));
                        }
                    }
                },
            )
            .disabled(disabled),
        )
        .child(
            ui::action(
                locale.label("sources.scan.fullDevice"),
                Action::Standard,
                move || {
                    if let Some(service) = full.session.usage()
                        && service
                            .start_discovery(client, RootDiscoveryScope::FullLocalVolumes)
                            .is_err()
                    {
                        feedback.set(Some((client, false)));
                    }
                },
            )
            .disabled(disabled),
        )
        .child(
            ui::action(
                locale.label("sources.scan.cancel"),
                Action::Standard,
                move || {
                    if let Some(service) = &cancel {
                        let _ = service.cancel_discovery();
                    }
                },
            )
            .disabled(move || !active()),
        );
    let retry = data.session.usage();
    let owner = data.owner;
    let refresh = data.clone();
    nsh_core::element::view()
        .gap_3()
        .child(controls)
        .child(dynamic(move || {
            let snapshot = watch.get();
            let mut candidates = nsh_core::element::view().gap_2();
            let status = snapshot.status.lifecycle;
            if status != RootDiscoveryLifecycle::Idle {
                let state = match status {
                    RootDiscoveryLifecycle::Running => "running",
                    RootDiscoveryLifecycle::Complete => "completed",
                    RootDiscoveryLifecycle::Cancelled => "cancelled",
                    RootDiscoveryLifecycle::Failed => "failed",
                    _ => "idle",
                };
                candidates = candidates.child(ui::badge(
                    locale.text(&format!("sources.scan.state.{state}")),
                ));
            }
            for candidate in snapshot.candidates {
                if !snapshot.failed_ids.contains(&candidate.id) {
                    continue;
                }
                let id = candidate.id;
                let service = retry.clone();
                let refresh = refresh.clone();
                candidates = candidates.child(
                    nsh_core::element::view()
                        .app_class("flex-row items-center justify-between gap-2")
                        .child(text(candidate.absolute_path).selectable(true))
                        .child(ui::action(
                            locale.label("dashboard.retry"),
                            Action::Standard,
                            move || {
                                let (Some(service), id) = (service.clone(), id.clone()) else {
                                    return;
                                };
                                let refresh = refresh.clone();
                                owner.run(|| {
                                    spawn(async move {
                                        feedback.set(Some((
                                            client,
                                            receive(service.retry_candidate(id)).await.is_ok(),
                                        )));
                                        refresh.refresh();
                                    })
                                });
                            },
                        )),
                );
            }
            candidates
        }))
}

/// 选择取消仅释放预约，接受路径后由服务检查持久性和目录内容。
fn manual(
    data: Dashboard,
    client: SourceClientKind,
    busy: Signal<bool>,
    feedback: Signal<Option<(SourceClientKind, bool)>>,
) {
    if busy.get_untracked() {
        return;
    }
    let Some(service) = data.session.usage() else {
        return;
    };
    let Ok(lease) = service.begin_manual_add(client) else {
        feedback.set(Some((client, false)));
        return;
    };
    busy.set(true);
    let owner = data.owner;
    owner.run(|| {
        spawn(async move {
            match pick_paths(
                OpenDialog::folders().title(data.session.locale.text("sources.page.addRoot")),
            )
            .await
            {
                Ok(Some(paths)) => {
                    let result = receive(service.accept_manual_directory(
                        client,
                        lease,
                        paths.into_iter().next(),
                    ))
                    .await;
                    feedback.set(Some((client, result.is_ok())));
                    data.refresh();
                }
                Ok(None) => {}
                Err(_) => feedback.set(Some((client, false))),
            }
            busy.set(false);
        })
    });
}

/// 所有操作绑定本行数据根。删除只移除索引登记。
fn source_row(
    data: &Dashboard,
    client: SourceClientKind,
    root: &SourceRootSummary,
    busy: Signal<bool>,
    feedback: Signal<Option<(SourceClientKind, bool)>>,
) -> View {
    let locale = data.session.locale;
    let root_id = root.id.clone();
    let alias = signal(root.alias.clone());
    let renaming = signal(false);
    let toggling = data.clone();
    let toggled = root_id.clone();
    let row = ui::card(Card::Detail)
        .child(ui::heading(root.alias.clone()))
        .child(ui::caption(format!(
            "{} · {} {}",
            root.discovery_label,
            root.file_count,
            locale.text("dashboard.files")
        )));
    if client == SourceClientKind::WorkBuddy {
        return row;
    }
    let current_name = root.alias.clone();
    let saving = data.clone();
    let renamed = root_id.clone();
    let removing = data.clone();
    let removed = root_id.clone();
    let rebuilding = data.clone();
    let rebuilt = root_id.clone();
    let primary = data.clone();
    let is_primary = root.is_primary;
    let primary_control = loki_metris_core::ensure_primary_source_root_supported(client).is_ok();
    let enabled = root.enabled;
    let controls = nsh_core::element::view()
        .app_class("flex-row flex-wrap items-center gap-2")
        .child(ui::toggle(
            locale.label("sources.table.enabled"),
            move || enabled,
            move || busy.get(),
            move |enabled| {
                mutate(
                    toggling.clone(),
                    client,
                    SourceOperation::SetEnabled {
                        root_id: toggled.clone(),
                        enabled,
                    },
                    busy,
                    feedback,
                );
            },
        ))
        .child(when(
            move || primary_control,
            move || {
                let (client_data, id) = (primary.clone(), root_id.clone());
                let key = if is_primary {
                    "sources.primary.clear"
                } else {
                    "sources.primary.label"
                };
                ui::action(locale.label(key), Action::Standard, move || {
                    mutate(
                        client_data.clone(),
                        client,
                        SourceOperation::SetPrimary {
                            root_id: (!is_primary).then(|| id.clone()),
                        },
                        busy,
                        feedback,
                    );
                })
                .disabled(busy)
            },
        ))
        .child(
            ui::action(
                locale.label("sources.table.rename"),
                Action::Standard,
                move || renaming.update(|value| *value = !*value),
            )
            .disabled(busy),
        )
        .child(
            ui::action(
                locale.label("sources.table.reindex"),
                Action::Standard,
                move || {
                    mutate(
                        rebuilding.clone(),
                        client,
                        SourceOperation::Reindex {
                            root_id: rebuilt.clone(),
                        },
                        busy,
                        feedback,
                    );
                },
            )
            .disabled(busy),
        )
        .child(
            ui::action(
                locale.label("sources.table.remove"),
                Action::Danger,
                move || {
                    let (data, root_id, name) =
                        (removing.clone(), removed.clone(), current_name.clone());
                    let owner = data.owner;
                    owner.run(|| {
                        spawn(async move {
                            let message = locale
                                .text("sources.dialog.removeBody")
                                .replace("{{alias}}", &name);
                            if ui::confirm(
                                locale.text("sources.dialog.removeTitle"),
                                message,
                                locale.text("sources.dialog.cancel"),
                                locale.text("sources.dialog.removeConfirm"),
                            )
                            .await
                            {
                                mutate(
                                    data,
                                    client,
                                    SourceOperation::Remove { root_id },
                                    busy,
                                    feedback,
                                );
                            }
                        })
                    });
                },
            )
            .disabled(busy),
        );
    row.child(controls).child(when(renaming, move || {
        let (data, id) = (saving.clone(), renamed.clone());
        nsh_core::element::view()
            .app_class("flex-row gap-2")
            .child(ui::field(locale.label("sources.dialog.renameLabel"), alias))
            .child(
                ui::action(
                    locale.label("sources.dialog.save"),
                    Action::Primary,
                    move || {
                        mutate(
                            data.clone(),
                            client,
                            SourceOperation::Rename {
                                root_id: id.clone(),
                                alias: alias.get_untracked(),
                            },
                            busy,
                            feedback,
                        );
                        renaming.set(false);
                    },
                )
                .disabled(busy),
            )
    }))
}

/// 忙碌状态防止同一视图重复提交，读回失败不会伪造保存成功。
fn mutate(
    data: Dashboard,
    client: SourceClientKind,
    operation: SourceOperation,
    busy: Signal<bool>,
    feedback: Signal<Option<(SourceClientKind, bool)>>,
) {
    if busy.get_untracked() {
        return;
    }
    let Some(service) = data.session.usage() else {
        return;
    };
    busy.set(true);
    let owner = data.owner;
    owner.run(|| {
        spawn(async move {
            feedback.set(Some((
                client,
                receive(service.mutate_source(client, operation))
                    .await
                    .is_ok(),
            )));
            busy.set(false);
            data.refresh();
        })
    });
}
