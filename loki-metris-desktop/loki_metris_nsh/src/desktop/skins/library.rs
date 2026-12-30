//! 资源目录的筛选、可见预览和本地创建界面。

use crate::controls::{self, Action};
use super::{Library, error_text, reference};
use crate::ui::{self, Card};
use loki_metris_core::{ColorMode, SkinPackageType, SkinSource};
use loki_metris_service::usage_service::{SkinCatalogEntry, SkinPreviewFormat};
use nsh_core::{
    ListViewport, ResizeMode,
    access::file_url_path,
    element::{ClipboardWrite, FileDropEvent, set_clipboard_text},
    prelude::*,
};

/// 筛选、拖放、导入和创建从资源库工具栏进入。
pub(super) fn toolbar(state: Library) -> View {
    let locale = state.session.locale;
    let import = state.clone();
    let reload = state.clone();
    let drop = state.clone();
    let delete = state.clone();
    let guards = state.clone();
    let writable = move || !guards.can_start();
    let selected = state.selected;
    let create = state.create;
    let prompt = state.prompt;
    let busy = state.busy;
    ui::card(Card::Panel)
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .on_file_drop(move |event: &FileDropEvent| {
            drop.prepare_import(
                event
                    .uris
                    .iter()
                    .filter_map(|uri| file_url_path(uri))
                    .collect(),
            );
        })
        .child(
            controls::field(locale.label("skins.search.placeholder"), state.search)
                .min_w(px(210.0))
                .flex_1()
                .test_id("skins-search"),
        )
        .child(
            controls::action(
                locale.label("skins.action.refresh"),
                Action::Standard,
                move || reload.reload(),
            )
            .disabled(busy),
        )
        .child(
            controls::action(
                locale.label("skins.action.import"),
                Action::Standard,
                move || import.choose_import(),
            )
            .disabled(writable.clone()),
        )
        .child(
            controls::action(
                locale.label("skins.action.create"),
                Action::Primary,
                move || {
                    prompt.set(None);
                    create.set(true);
                },
            )
            .disabled(writable.clone()),
        )
        .child(
            controls::action(
                move || {
                    nsh_core::t!(
                        "skins.action.delete_selected",
                        locale = locale.code(),
                        count = selected.with(Vec::len)
                    )
                },
                Action::Danger,
                move || delete.delete_skins(selected.get_untracked()),
            )
            .disabled(move || writable() || selected.with(Vec::is_empty)),
        )
}

/// 以联合身份索引虚拟列表，近视口才准备预览。
pub(super) fn cards(state: Library) -> View {
    let locale = state.session.locale;
    let snapshot = state.entries;
    let search = state.search;
    let item_indices = computed(move || {
        let search = search.with(|text| text.trim().to_lowercase());
        snapshot.with(|value| {
            value.as_ref().map_or_else(Vec::new, |catalog| {
                catalog
                    .entries
                    .iter()
                    .enumerate()
                    .filter_map(|(index, entry)| {
                        let skin = &entry.skin;
                        [skin.name.as_str(), skin.author.as_str(), skin.id.as_str()]
                            .into_iter()
                            .any(|alias| alias.to_lowercase().contains(&search))
                            .then_some(index)
                    })
                    .collect::<Vec<_>>()
            })
        })
    });
    let on_drop = state.clone();
    view()
        .gap_3()
        .pt(px(12.0))
        .on_file_drop(move |event: &FileDropEvent| {
            on_drop.prepare_import(
                event
                    .uris
                    .iter()
                    .filter_map(|uri| file_url_path(uri))
                    .collect(),
            )
        })
        .child(
            list(
                move || item_indices.with(Vec::len),
                move |index| {
                    let state = state.clone();
                    dynamic(move || {
                        let index =
                            item_indices.with(|indices| indices.get(index.index()).copied())?;
                        let data = snapshot.get()?;
                        Some(card(state.clone(), data.entries.get(index)?))
                    })
                },
            )
            .keys(move || {
                snapshot.with(|catalog| {
                    catalog.as_ref().map_or_else(Vec::new, |catalog| {
                        item_indices.with(|indices| {
                            indices
                                .iter()
                                .map(|&index| {
                                    let skin = &catalog.entries[index].skin;
                                    (matches!(skin.source, SkinSource::Builtin), skin.id.clone())
                                })
                                .collect()
                        })
                    })
                })
            })
            .estimated_item_size(px(168.0))
            .viewport(ListViewport::Parent)
            .empty(ui::caption(move || {
                locale.text(if snapshot.with(Option::is_some) {
                    "skins.catalog.empty"
                } else {
                    "skins.loading"
                })
            })),
        )
}

/// 根据真实活动引用及来源呈现对应操作。
fn card(state: Library, entry: &SkinCatalogEntry) -> View {
    let locale = state.session.locale;
    let skin = &entry.skin;
    let resource = reference(skin);
    let active_resource = resource.clone();
    let active = state.host_state;
    let current = computed(move || {
        active.with(|value| {
            value.as_ref().is_some_and(|value| {
                value.status.installed
                    && value.status.skin_id.as_deref() == Some(active_resource.id.as_str())
                    && value.status.source == Some(active_resource.source)
            })
        })
    });
    let source = locale.text(if skin.source == SkinSource::Builtin {
        "skins.source.builtin"
    } else {
        "skins.source.user"
    });
    let package = locale.text(if skin.package_type == SkinPackageType::Theme {
        "skins.package.theme"
    } else {
        "skins.package.legacySkin"
    });
    let mut modes = view()
        .app_class("flex-row flex-wrap gap-2")
        .child(ui::badge(source))
        .child(ui::badge(package));
    for &mode in &skin.supported_color_modes {
        modes = modes.child(ui::badge(locale.text(match mode {
            ColorMode::Light => "skins.mode.light",
            ColorMode::Dark => "skins.mode.dark",
        })));
    }
    let mut preview = view().app_class(
        "w-44 h-32 shrink-0 rounded-xl overflow-hidden bg-muted items-center justify-center",
    );
    if let Some(asset) = &entry.preview {
        let mime = match asset.format {
            SkinPreviewFormat::Png => "image/png",
            SkinPreviewFormat::Jpeg => "image/jpeg",
        };
        preview = preview.child(
            image(crate::media::encoded_image(mime, &asset.bytes))
                .w_full()
                .h_full()
                .object_fit(ResizeMode::Cover)
                .label(nsh_core::t!(
                    "skins.card.preview_alt",
                    locale = locale.code(),
                    name = skin.name
                )),
        );
    }
    let writable = state.clone();
    let disabled = move || !writable.can_start();
    let apply = state.clone();
    let selected_skin = skin.clone();
    let main_action = controls::action(
        move || {
            locale.text(if current.get() {
                "skins.action.stop"
            } else {
                "skins.action.apply"
            })
        },
        Action::Primary,
        move || {
            if current.get_untracked() {
                apply.stop_skin();
            } else {
                apply.apply_skin(&selected_skin);
            }
        },
    )
    .disabled(disabled.clone());
    let mut controls = view()
        .app_class("flex-row flex-wrap items-center gap-2")
        .child(main_action);
    if skin.source == SkinSource::User {
        let folder = state.clone();
        let export = state.clone();
        let delete = state.clone();
        let open_resource = resource.clone();
        let export_resource = resource.clone();
        let remove_resource = resource.clone();
        controls = controls
            .child(
                controls::action(
                    locale.label("skins.action.open"),
                    Action::Standard,
                    move || folder.open_folder(open_resource.clone()),
                )
                .disabled(disabled.clone()),
            )
            .child(
                controls::action(
                    locale.label("skins.action.export"),
                    Action::Standard,
                    move || export.export_skin(export_resource.clone()),
                )
                .disabled(disabled.clone()),
            )
            .child(
                controls::action(
                    locale.label("skins.action.delete"),
                    Action::Danger,
                    move || delete.delete_skins(vec![remove_resource.clone()]),
                )
                .disabled(disabled.clone()),
            );
        if skin.package_type == SkinPackageType::LegacySkin {
            let convert = state.clone();
            let skin = skin.clone();
            controls = controls.child(
                controls::action(
                    locale.label("skins.action.convert"),
                    Action::Standard,
                    move || convert.convert_skin(skin.clone()),
                )
                .disabled(disabled.clone()),
            );
        }
        let selected = state.selected;
        let checked = resource.clone();
        controls = controls.child(controls::toggle(
            nsh_core::t!(
                "skins.card.select",
                locale = locale.code(),
                name = skin.name
            ),
            move || selected.with(|items| items.contains(&checked)),
            disabled,
            move |checked| {
                selected.update(|items| {
                    if checked && !items.contains(&resource) {
                        items.push(resource.clone());
                    }
                    if !checked {
                        items.retain(|item| item != &resource);
                    }
                });
            },
        ));
    }
    ui::card(Card::Panel)
        .flex_row()
        .gap_4()
        .mt(px(4.0))
        .mb(px(8.0))
        .child(preview)
        .child(
            view()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(ui::heading(skin.name.clone()))
                .child(ui::caption(format!(
                    "{} · {}",
                    nsh_core::t!(
                        "skins.card.by",
                        locale = locale.code(),
                        author = skin.author
                    ),
                    skin.version
                )))
                .child(modes)
                .child(controls),
        )
}

/// 保留名称和作者草稿，提示词仅在明确点击后复制。
pub(super) fn create_dialog(state: Library) -> impl IntoElement {
    let open = state.create;
    let locale = state.session.locale;
    let busy = state.busy;
    let prompt = state.prompt;
    let feedback = state.feedback;
    when(open, move || {
        let name = signal(String::new());
        let author = signal(String::new());
        let create = state.clone();
        let generate = state.clone();
        let copied = signal(false);
        nsh_base::dialog()
            .on_cancel(move || {
                if !busy.get_untracked() {
                    open.set(false);
                    prompt.set(None);
                }
            })
            .child(
                ui::card(Card::Panel)
                    .w(px(580.0))
                    .max_h(px(600.0))
                    .child(ui::heading(locale.label("skins.create.title")))
                    .child(ui::caption(locale.label("skins.create.description")))
                    .child(ui::caption(locale.label("skins.create.name")))
                    .child(controls::field(locale.label("skins.create.name"), name))
                    .child(ui::caption(locale.label("skins.create.author")))
                    .child(controls::field(locale.label("skins.create.author"), author))
                    .child(dynamic(move || {
                        feedback
                            .get()
                            .and_then(Result::err)
                            .map(|error| ui::error(error_text(locale, &error)))
                    }))
                    .child(dynamic(move || {
                        prompt.get().map(|prompt| {
                            let clipboard = prompt.clone();
                            ui::card(Card::Detail)
                                .min_h_0()
                                .child(ui::heading(locale.label("skins.create.prompt_title")))
                                .child(
                                    scroll()
                                        .max_h(px(210.0))
                                        .child(text(prompt).selectable(true)),
                                )
                                .child(
                                    controls::action(
                                        move || {
                                            locale.text(if copied.get() {
                                                "skins.copied"
                                            } else {
                                                "skins.create.copy"
                                            })
                                        },
                                        Action::Standard,
                                        move || {
                                            let answer = set_clipboard_text(clipboard.clone());
                                            spawn(async move {
                                                copied.set(!matches!(
                                                    answer.await,
                                                    ClipboardWrite::Failed
                                                ));
                                            });
                                        },
                                    )
                                    .self_start(),
                                )
                        })
                    }))
                    .child(
                        view()
                            .app_class("flex-row flex-wrap justify-end gap-2")
                            .child(
                                controls::action(
                                    locale.label("skins.dialog.cancel"),
                                    Action::Standard,
                                    move || {
                                        open.set(false);
                                        prompt.set(None);
                                    },
                                )
                                .disabled(busy),
                            )
                            .child(
                                controls::action(
                                    locale.label("skins.create.codex_prompt"),
                                    Action::Standard,
                                    move || {
                                        copied.set(false);
                                        generate.generate_prompt();
                                    },
                                )
                                .disabled(busy),
                            )
                            .child(
                                controls::action(
                                    locale.label("skins.create.scaffold"),
                                    Action::Primary,
                                    move || {
                                        create.create_theme(
                                            name.get_untracked(),
                                            author.get_untracked(),
                                        )
                                    },
                                )
                                .disabled(move || {
                                    busy.get()
                                        || name.with(|name| {
                                            loki_metris_core::normalize_skin_creator_text(name)
                                                .is_err()
                                        })
                                        || author.with(|author| {
                                            loki_metris_core::normalize_skin_creator_text(author)
                                                .is_err()
                                        })
                                }),
                            ),
                    ),
            )
    })
}
