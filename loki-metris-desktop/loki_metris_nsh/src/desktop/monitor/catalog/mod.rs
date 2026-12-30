//! 图库快照与写入回执由档案和图库共用，不跨页面复制原图。

use crate::controls::{self, Action};
use super::{Page, Session, Tab, error_text, receive};
use crate::{locale::Locale, ui::{self, Card}};
use loki_metris_core::{HookError, ImageFormat, MonitorImageMetadata};
use loki_metris_service::{monitor::images::MonitorGallerySnapshot, usage_service::UsageService};
use nsh_base::SelectItem;
use nsh_core::{ListViewport, element::Owner, prelude::*};
use std::{sync::Arc, time::Duration};

mod profiles;

pub(super) use profiles::profiles;

#[derive(Clone)]
/// 图库模型持有一份版本化原图快照和在途变更状态。
pub(super) struct Catalog {
    service: Option<Arc<UsageService>>,
    snapshot: Signal<Option<Arc<MonitorGallerySnapshot>>>,
    problem: Signal<Option<HookError>>,
    uploaded: Signal<usize>,
    busy: Signal<bool>,
    revision: Stored<Option<u64>>,
    refresh: Signal<u64>,
    owner: Owner,
}

impl Catalog {
    /// 只在需要读图的页请求当前版本，旧回执不能回写新快照。
    pub(super) fn new(session: Session, tab: Signal<Tab>) -> Self {
        let catalog = Self {
            service: session.usage(),
            snapshot: signal_with(None, SignalEquals::Never),
            problem: signal(None),
            uploaded: signal(0),
            busy: signal(false),
            revision: stored(None),
            refresh: signal(0),
            owner: Owner::current(),
        };
        let query = catalog.clone();
        effect(move || {
            if !session.showing(Page::Monitor) || !matches!(tab.get(), Tab::Gallery | Tab::Profiles)
            {
                return;
            }
            query.refresh.get();
            let Some(service) = query.service.clone() else {
                return;
            };
            let query = query.clone();
            spawn(async move {
                loop {
                    let current = service.monitor_catalog_revision();
                    if !query.busy.get_untracked()
                        && query.revision.with(|last| *last != Some(current))
                    {
                        match receive(service.list_monitor_images()).await {
                            Ok(snapshot)
                                if !query.busy.get_untracked()
                                    && service.monitor_catalog_revision() == current =>
                            {
                                query.snapshot.set(Some(Arc::new(snapshot)));
                                query.revision.replace(Some(current));
                            }
                            Ok(_) => {}
                            Err(error) => query.problem.set(Some(error)),
                        }
                    }
                    timer(Duration::from_secs(2)).await;
                }
            });
        });
        catalog
    }

    /// 强制核对图库的实际文件快照。
    fn refresh(&self) {
        self.problem.set(None);
        self.revision.replace(None);
        self.refresh.update(|revision| *revision += 1);
    }

    /// 选择确认后逐项导入，单项失败与成功数量独立显示。
    fn upload(&self, locale: Locale, selected: Option<Signal<String>>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.problem.set(None);
        self.uploaded.set(0);
        let dialog = FileDialog::new()
            .title(locale.text(if selected.is_some() {
                "monitor.picker.uploadSingle"
            } else {
                "monitor.images.chooseMultiple"
            }))
            .filter(FileFilter::new(
                locale.text("monitor.images.title"),
                ["jpg", "jpeg", "png", "gif", "bmp", "webp"],
            ));
        let catalog = self.clone();
        self.owner.run(|| {
            spawn(async move {
                let answer = if selected.is_some() {
                    dialog
                        .open_file()
                        .await
                        .map(|path| path.into_iter().collect())
                } else {
                    dialog.open_files().await
                };
                match answer {
                    Ok(paths) if !paths.is_empty() => {
                        for path in paths {
                            match receive(service.import_monitor_image(path)).await {
                                Ok(import) => {
                                    catalog.snapshot.set(Some(Arc::new(import.snapshot)));
                                    catalog.uploaded.update(|count| *count += 1);
                                    if let Some(selected) = selected {
                                        selected.set(import.id);
                                    }
                                }
                                Err(error) => catalog.problem.set(Some(error)),
                            }
                        }
                        catalog.revision.replace(None);
                    }
                    Ok(_) => {}
                    Err(_) => catalog.problem.set(Some(HookError::new("ui.failureTitle"))),
                }
                catalog.busy.set(false);
            })
        });
    }

    /// 确认稳定图片身份后交服务检查引用并删除应用副本。
    fn delete(&self, locale: Locale, id: String, filename: String) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        let catalog = self.clone();
        self.owner.run(|| {
            spawn(async move {
                let label = locale.text("monitor.images.delete");
                if ui::confirm(label.clone(), filename, locale.text("about.close"), label).await {
                    catalog.uploaded.set(0);
                    match receive(service.delete_monitor_image(id)).await {
                        Ok(snapshot) => {
                            catalog.snapshot.set(Some(Arc::new(snapshot)));
                            catalog.revision.replace(None);
                            catalog.problem.set(None);
                        }
                        Err(error) => catalog.problem.set(Some(error)),
                    }
                }
                catalog.busy.set(false);
            })
        });
    }
}

/// 只在虚拟行进入视口时生成预览，存储校验和删除仍由服务持有。
pub(super) fn gallery(session: Session, catalog: Catalog) -> View {
    let locale = session.locale;
    let format = signal(None::<ImageFormat>);
    let snapshot = catalog.snapshot;
    let visible = computed(move || {
        let selected = format.get();
        snapshot.with(|snapshot| {
            snapshot.as_ref().map_or_else(Vec::new, |snapshot| {
                snapshot
                    .gallery
                    .images
                    .iter()
                    .filter(|item| selected.is_none_or(|format| item.format == format))
                    .cloned()
                    .collect::<Vec<_>>()
            })
        })
    });
    let preview = signal(None::<MonitorImageMetadata>);
    let uploads = catalog.clone();
    let refresh = catalog.clone();
    let row_actions = catalog.clone();
    let unavailable_actions = catalog.clone();
    ui::card(Card::Panel)
        .child(ui::heading(locale.label("monitor.images.title")))
        .child(ui::caption(locale.label("monitor.images.description")))
        .child(
            nsh_core::element::view()
                .app_class("flex-row flex-wrap items-center gap-2")
                .child(format_filter(locale, format))
                .child(
                    controls::action(
                        locale.label("monitor.images.upload"),
                        Action::Primary,
                        move || uploads.upload(locale, None),
                    )
                    .disabled(catalog.busy),
                )
                .child(
                    controls::action(
                        locale.label("monitor.images.refresh"),
                        Action::Standard,
                        move || refresh.refresh(),
                    )
                    .disabled(catalog.busy),
                ),
        )
        .child(dynamic(move || {
            catalog
                .problem
                .get()
                .map(|error| ui::error(error_text(locale, &error)))
        }))
        .child(dynamic(move || {
            let count = catalog.uploaded.get();
            (count > 0).then(|| {
                ui::badge(
                    nsh_core::t!("monitor.images.uploaded", locale = locale.code(), count = count),
                )
            })
        }))
        .child(dynamic(move || {
            snapshot
                .with(|value| value.is_none())
                .then(|| ui::caption(locale.label("monitor.images.reading")))
        }))
        .child(dynamic(move || {
            snapshot.with(|snapshot| {
                snapshot.as_ref().map(|snapshot| {
                    let mut counts =
                        nsh_core::element::view().app_class("flex-row flex-wrap gap-2");
                    for (format, count) in ImageFormat::ALL.into_iter().zip([
                        snapshot.gallery.counts.jpeg,
                        snapshot.gallery.counts.png,
                        snapshot.gallery.counts.gif,
                        snapshot.gallery.counts.bmp,
                        snapshot.gallery.counts.webp,
                    ]) {
                        counts = counts.child(ui::badge(format!("{} · {count}", format.label())));
                    }
                    counts
                })
            })
        }))
        .child(
            list(
                move || visible.with(Vec::len),
                move |position| {
                    let catalog = row_actions.clone();
                    dynamic(move || {
                        let item = visible.with(|items| items.get(position.index()).cloned())?;
                        let catalog = catalog.clone();
                        let busy = catalog.busy;
                        let selected = item.clone();
                        let id = item.id.clone();
                        let filename = item.filename.clone();
                        Some(
                            ui::card(Card::Detail)
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .child(nsh_core::element::view().w(px(84.0)).h(px(56.0)).child(
                                    crate::media::gallery_image(
                                        item.format,
                                        media(snapshot, &item)?,
                                        item.filename.clone(),
                                        false,
                                    ),
                                ))
                                .child(ui::caption(item.format.label()))
                                .child(
                                    controls::action(item.filename, Action::Standard, move || {
                                        preview.set(Some(selected.clone()))
                                    })
                                    .flex_1(),
                                )
                                .child(
                                    controls::action(
                                        locale.label("monitor.images.delete"),
                                        Action::Danger,
                                        move || {
                                            catalog.delete(locale, id.clone(), filename.clone())
                                        },
                                    )
                                    .disabled(busy),
                                ),
                        )
                    })
                },
            )
            .keys(move || {
                visible.with(|items| items.iter().map(|item| item.id.clone()).collect::<Vec<_>>())
            })
            .estimated_item_size(px(84.0))
            .viewport(ListViewport::Parent)
            .empty(ui::caption(move || {
                if snapshot.with(|snapshot| {
                    snapshot
                        .as_ref()
                        .is_some_and(|snapshot| snapshot.gallery.images.is_empty())
                }) {
                    locale.text("monitor.images.emptyTitle")
                } else {
                    locale.text("monitor.images.emptyCategory")
                }
            })),
        )
        .child(dynamic(move || {
            let mut rows = nsh_core::element::view().gap_2();
            if let Some(snapshot) = snapshot.get() {
                let selected = format.get();
                for item in snapshot
                    .unavailable
                    .iter()
                    .filter(|item| selected.is_none_or(|format| item.format == format))
                {
                    let catalog = unavailable_actions.clone();
                    let busy = catalog.busy;
                    let id = item.id.clone();
                    let filename = item.filename.clone();
                    rows = rows.child(
                        ui::card(Card::Detail)
                            .child(ui::caption(item.filename.clone()))
                            .child(ui::error(error_text(locale, &item.error)))
                            .child(
                                controls::action(
                                    locale.label("monitor.images.delete"),
                                    Action::Danger,
                                    move || catalog.delete(locale, id.clone(), filename.clone()),
                                )
                                .disabled(busy)
                                .self_start(),
                            ),
                    );
                }
            }
            rows
        }))
        .child(dynamic(move || {
            let item = preview.get()?;
            let source = crate::media::gallery_image(
                item.format,
                media(snapshot, &item)?,
                item.filename.clone(),
                true,
            );
            Some(
                nsh_base::dialog()
                    .on_cancel(move || preview.set(None))
                    .child(
                        ui::card(Card::Panel)
                            .w(px(540.0))
                            .child(ui::heading(item.filename))
                            .child(
                                nsh_core::element::view()
                                    .w_full()
                                    .h(px(320.0))
                                    .child(source),
                            )
                            .child(
                                controls::action(
                                    locale.label("about.close"),
                                    Action::Standard,
                                    move || preview.set(None),
                                )
                                .self_end(),
                            ),
                    ),
            )
        }))
}

/// 切换语言重建筛选标签，选中的图片格式继续由图库持有。
fn format_filter(locale: Locale, selected: Signal<Option<ImageFormat>>) -> impl IntoElement {
    dynamic(move || {
        let mut types = vec![SelectItem::new("", locale.text("dashboard.all"))];
        types.extend(
            ImageFormat::ALL
                .into_iter()
                .map(|format| SelectItem::new(format.extension(), format.label())),
        );
        controls::select(
            locale.text("monitor.images.filterAria"),
            types,
            move || selected.get().map(|format| format.extension().into()),
            move |value| selected.set(value.and_then(ImageFormat::from_extension)),
        )
    })
}

/// 按稳定图像 ID 共享快照中的字节，不再次访问文件。
fn media(
    snapshot: Signal<Option<Arc<MonitorGallerySnapshot>>>,
    item: &MonitorImageMetadata,
) -> Option<Arc<[u8]>> {
    snapshot.with(|snapshot| snapshot.as_ref()?.bytes.get(&item.id).cloned())
}

#[cfg(test)]
mod tests;
