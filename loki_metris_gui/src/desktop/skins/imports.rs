//! 原生选择、拖放与批量预检共享同一租约，第三方脚本需要本次明确选择。

use super::{Library, error_text, receive, unavailable};
use crate::ui::{self, Action, Card};
use loki_metris_core::SkinPackageType;
use loki_metris_service::{
    skins::{PreparedSkinImportBatch, SkinError},
    usage_service::SkinImportLease,
};
use nsh_core::{
    element::pick_paths,
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};
use tokio::sync::oneshot::error::TryRecvError;

#[derive(Clone, Copy)]
/// 模型持有单个预检租约及与本批次绑定的选择和信任。
pub(super) struct Import {
    lease: Stored<Option<SkinImportLease>>,
    prepared: Signal<Option<Arc<PreparedSkinImportBatch>>>,
    progress: Signal<Option<(usize, usize)>>,
    selected: Signal<Vec<String>>,
    trusted: Signal<bool>,
    open: Signal<bool>,
}

impl Import {
    /// 初始化空导入会话，等待由明确的选择或拖放动作建立。
    pub(super) fn new() -> Self {
        Self {
            lease: stored(None),
            prepared: signal_with(None, SignalEquals::Never),
            progress: signal(None),
            selected: signal(Vec::new()),
            trusted: signal(false),
            open: signal(false),
        }
    }

    /// 以当前预检或确认会话决定是否接收其他操作。
    pub(super) fn active(self) -> bool {
        self.open.get()
    }

    /// 释放离页会话，让后台 owner 回收预检资源。
    pub(super) fn abandon(self) {
        self.lease.replace(None);
        self.prepared.set(None);
        self.progress.set(None);
        self.trusted.set(false);
        self.open.set(false);
    }
}

impl Library {
    /// 用原生 ZIP 选择框收集本次预检路径。
    pub(super) fn choose_import(&self) {
        if !self.writable() || self.import.active() {
            return;
        }
        self.busy.set(true);
        let answer = pick_paths(
            OpenDialog::files()
                .title(self.session.locale.text("skins.action.import"))
                .multiple(true)
                .filter(FileFilter::new("ZIP", ["zip"])),
        );
        let state = self.clone();
        let epoch = self.authority.load(Ordering::Acquire);
        self.owner.run(|| {
            spawn(async move {
                let picked = answer.await;
                state.busy.set(false);
                if state.authority.load(Ordering::Acquire) != epoch {
                    return;
                }
                match picked {
                    Ok(Some(paths)) => state.prepare_import(paths),
                    Ok(None) => {}
                    Err(_) => state.report(SkinError::new(
                        "skin.import_failed",
                        "无法打开皮肤文件选择器。",
                    )),
                }
            })
        });
    }

    /// 服务负责后台预检并报告实际逐项进度。
    pub(super) fn prepare_import(&self, paths: Vec<PathBuf>) {
        if paths.is_empty()
            || !self.writable()
            || self.import.active()
            || self.create.get_untracked()
        {
            return;
        }
        let Some(service) = &self.service else {
            return;
        };
        let (lease, mut work) = match service.prepare_skin_import(paths) {
            Ok(result) => result,
            Err(code) => {
                self.report(unavailable(code));
                return;
            }
        };
        let session = lease.session.clone();
        let model = self.import;
        model.lease.replace(Some(lease));
        model.open.set(true);
        model.progress.set(Some(session.progress()));
        self.feedback.set(None);
        self.busy.set(true);
        let state = self.clone();
        self.owner.run(|| {
            spawn(async move {
                let result = loop {
                    if !model.lease.with(|lease| {
                        lease
                            .as_ref()
                            .is_some_and(|lease| Arc::ptr_eq(&lease.session, &session))
                    }) {
                        break None;
                    }
                    match work.try_recv() {
                        Ok(result) => break Some(result),
                        Err(TryRecvError::Closed) => {
                            break Some(Err(unavailable("skin.operation_unavailable")));
                        }
                        Err(TryRecvError::Empty) => {
                            model.progress.set(Some(session.progress()));
                            timer(Duration::from_millis(75)).await;
                        }
                    }
                };
                model.progress.set(None);
                match result {
                    Some(Ok(batch)) => {
                        model.selected.set(
                            batch
                                .items
                                .iter()
                                .map(|item| item.item_id.clone())
                                .collect(),
                        );
                        model.trusted.set(false);
                        model.prepared.set(Some(Arc::new(batch)));
                    }
                    Some(Err(error)) => {
                        model.abandon();
                        state.report(error);
                    }
                    None => {}
                }
                state.busy.set(false);
            })
        });
    }

    /// 在异步取消成功后关闭确认窗，失败保留重试入口。
    fn cancel_import(&self) {
        if self.busy.get_untracked() {
            return;
        }
        let Some(service) = &self.service else {
            return;
        };
        let model = self.import;
        let Some(session) = model
            .lease
            .with(|lease| lease.as_ref().map(|lease| lease.session.clone()))
        else {
            return;
        };
        self.busy.set(true);
        let work = service.skin_work(move |service| async move { session.cancel(&service) });
        let state = self.clone();
        self.owner.run(|| {
            spawn(async move {
                match receive(work).await {
                    Ok(()) => model.abandon(),
                    Err(error) => state.report(error),
                }
                state.busy.set(false);
                state.reload();
            })
        });
    }

    /// 用精确租约和当次信任选择提交安装。
    fn commit_import(&self) {
        if !self.writable() {
            return;
        }
        let model = self.import;
        let selected = model.selected.get_untracked();
        let Some(batch) = model.prepared.get_untracked() else {
            return;
        };
        let required = legacy_count(&batch, &selected) > 0;
        let trusted = model.trusted.get_untracked();
        if selected.is_empty() || (required && !trusted) {
            return;
        }
        let Some(service) = &self.service else {
            return;
        };
        let Some(session) = model
            .lease
            .with(|lease| lease.as_ref().map(|lease| lease.session.clone()))
        else {
            return;
        };
        let token = match session.reserve_commit() {
            Ok(token) => token,
            Err(error) => {
                self.report(error);
                return;
            }
        };
        self.busy.set(true);
        self.feedback.set(None);
        let work = service.commit_skin_import(session, token, selected, required && trusted);
        let state = self.clone();
        self.owner.run(|| {
            spawn(async move {
                match receive(work).await {
                    Ok(result) => {
                        model.abandon();
                        if let Some(error) = result.failed.first() {
                            state.report(SkinError::new(error.code, error.message.clone()));
                        } else {
                            state.completed(
                                "skins.notice.imported",
                                result.installed.len().to_string(),
                            );
                        }
                    }
                    Err(error) => state.report(error),
                }
                state.busy.set(false);
                state.reload();
            })
        });
    }
}

/// 按服务事件显示已预检与总文件数。
pub(super) fn progress(state: Library) -> impl IntoElement {
    let locale = state.session.locale;
    dynamic(move || {
        state.import.progress.get().map(|(processed, total)| {
            ui::badge(
                locale
                    .text("skins.progress.preparing")
                    .replace("%{processed}", &processed.to_string())
                    .replace("%{total}", &total.to_string()),
            )
            .mx(px(32.0))
            .mb(px(16.0))
        })
    })
}

/// 显示预检跳过原因及所选兼容脚本的信任控件。
pub(super) fn dialog(state: Library) -> impl IntoElement {
    let model = state.import;
    let locale = state.session.locale;
    let busy = state.busy;
    dynamic(move || {
        let batch = model.prepared.get()?;
        let confirm = state.clone();
        let cancel = state.clone();
        let close = state.clone();
        let count_source = batch.clone();
        let trust = computed(move || {
            model
                .selected
                .with(|selected| legacy_count(&count_source, selected))
        });
        let mut entries = view().gap_2();
        for item in &batch.items {
            let id = item.item_id.clone();
            let selection = id.clone();
            let legacy = item.skin.package_type == SkinPackageType::LegacySkin;
            let kind = locale.text(if legacy {
                "skins.package.legacySkin"
            } else {
                "skins.package.theme"
            });
            entries = entries.child(
                ui::card(Card::Detail)
                    .child(ui::caption(item.archive_name.clone()))
                    .child(ui::toggle(
                        format!("{} · {kind}", item.skin.name),
                        move || model.selected.with(|items| items.contains(&selection)),
                        move || busy.get(),
                        move |checked| {
                            if legacy {
                                model.trusted.set(false);
                            }
                            model.selected.update(|items| {
                                if checked && !items.contains(&id) {
                                    items.push(id.clone());
                                }
                                if !checked {
                                    items.retain(|item| item != &id);
                                }
                            });
                        },
                    )),
            );
        }
        for item in &batch.skipped {
            let issue = SkinError::new(item.code, item.message.clone());
            let mut detail = ui::card(Card::Detail).child(ui::error(format!(
                "{} · {}",
                item.archive_name,
                error_text(locale, &issue)
            )));
            for reason in &item.details {
                detail = detail.child(ui::caption(reason.clone()));
            }
            entries = entries.child(detail);
        }
        let feedback = state.feedback;
        let writable = state.clone();
        let summary = locale
            .text("skins.import.summary")
            .replace("%{ready}", &batch.items.len().to_string())
            .replace("%{total}", &batch.total_files.to_string());
        Some(
            nsh_base::dialog()
                .on_cancel(move || close.cancel_import())
                .child(
                    ui::card(Card::Panel)
                        .w(px(600.0))
                        .max_h(px(600.0))
                        .child(ui::heading(locale.label("skins.import.title")))
                        .child(ui::caption(summary))
                        .child(scroll().flex_1().min_h_0().child(entries))
                        .child(when(
                            move || trust.get() > 0,
                            move || {
                                ui::card(Card::Detail)
                                    .child(ui::heading(
                                        locale.label("skins.code_trust.import_title"),
                                    ))
                                    .child(ui::caption(move || {
                                        locale
                                            .text("skins.code_trust.import_description")
                                            .replace("%{count}", &trust.get().to_string())
                                    }))
                                    .child(ui::caption(
                                        locale.label("skins.code_trust.not_safety_proof"),
                                    ))
                                    .child(ui::toggle(
                                        locale.label("skins.code_trust.import_acknowledgement"),
                                        move || model.trusted.get(),
                                        move || busy.get(),
                                        move |value| model.trusted.set(value),
                                    ))
                            },
                        ))
                        .child(dynamic(move || {
                            feedback
                                .get()
                                .and_then(Result::err)
                                .map(|error| ui::error(error_text(locale, &error)))
                        }))
                        .child(
                            view()
                                .app_class("flex-row gap-2 justify-end")
                                .child(
                                    ui::action(
                                        locale.label("skins.dialog.cancel"),
                                        Action::Standard,
                                        move || cancel.cancel_import(),
                                    )
                                    .disabled(busy),
                                )
                                .child(
                                    ui::action(
                                        move || {
                                            locale.text("skins.import.commit").replace(
                                                "%{count}",
                                                &model.selected.with(Vec::len).to_string(),
                                            )
                                        },
                                        Action::Primary,
                                        move || confirm.commit_import(),
                                    )
                                    .disabled(move || {
                                        !writable.writable()
                                            || model.selected.with(Vec::is_empty)
                                            || (trust.get() > 0 && !model.trusted.get())
                                    }),
                                ),
                        ),
                ),
        )
    })
}

/// 只统计当前选择中需要信任的兼容包。
fn legacy_count(batch: &PreparedSkinImportBatch, selected: &[String]) -> usize {
    batch
        .items
        .iter()
        .filter(|item| {
            item.skin.package_type == SkinPackageType::LegacySkin
                && selected.contains(&item.item_id)
        })
        .count()
}
