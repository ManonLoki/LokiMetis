//! 资源回执和宿主确认。窗口可见性变化作废尚未进入服务事务的宿主操作。

use super::{
    Library,
    host_action::{ApplyStep, apply_host_action, notification_result},
    receive, reference, unavailable,
};
use crate::ui;
use loki_metris_core::{SkinHostKind, SkinPackageType, SkinReference};
use loki_metris_service::{
    notification_events::Activity,
    skins::{
        InstallSkinResult, SkinAppearanceCheck, SkinDescriptor, SkinError, SkinService,
        with_host_authority,
    },
};
use nsh_core::{
    element::pick_save_path,
    file_dialog::{FileFilter, SaveDialog},
    prelude::*,
};
use std::{
    future::Future,
    io::Write,
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
};

/// 重新确认只重试同一皮肤与同一目标，服务按此意图检查实例身份。
#[derive(Clone)]
pub(super) struct PendingApply {
    pub host: SkinHostKind,
    pub skin: SkinReference,
    pub instance: Option<String>,
    pub instance_label: String,
    pub allow_appearance: bool,
    pub allow_workbuddy_recovery: bool,
    pub allow_third_party_code: bool,
}

/// 重启单实例和恢复整个 Windows WorkBuddy 宿主携带不同授权。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RestartMode {
    RestartSelected,
    RecoverWindowsWorkBuddy,
}

/// 区分服务终态与仍需用户确认的动作。
pub(super) enum Outcome {
    Applied(InstallSkinResult, PendingApply),
    NeedsRestart(PendingApply, RestartMode),
}

impl Library {
    /// 单据拥有已接受的事务，即使关闭页面也会接收并刷新资源目录。
    fn work<T, F, Fut>(&self, work: F, finish: impl FnOnce(&Self, T) + 'static)
    where
        T: Send + 'static,
        F: FnOnce(Arc<SkinService>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T, SkinError>> + Send + 'static,
    {
        let Some(service) = &self.service else {
            return;
        };
        if !self.writable() || self.import.active() {
            return;
        }
        self.busy.set(true);
        self.feedback.set(None);
        let work = service.skin_work(work);
        let state = self.clone();
        self.owner.run(|| {
            spawn(async move {
                match receive(work).await {
                    Ok(value) => finish(&state, value),
                    Err(error) => state.report(error),
                }
                state.busy.set(false);
                state.reload();
            })
        });
    }

    /// 保存稳定词典键和回执参数供当前语言渲染。
    pub(super) fn completed(&self, key: &'static str, value: impl Into<String>) {
        self.feedback.set(Some(Ok((key, value.into()))));
    }

    /// 以联合资源身份打开实际皮肤目录。
    pub(super) fn open_folder(&self, skin: SkinReference) {
        self.work(
            move |service| async move { service.open_directory(&skin).await },
            |_, ()| {},
        );
    }

    /// 由服务校验名称、作者及资源目录后创建主题。
    pub(super) fn create_theme(&self, name: String, author: String) {
        if loki_metris_core::normalize_skin_creator_text(&name).is_err()
            || loki_metris_core::normalize_skin_creator_text(&author).is_err()
        {
            return;
        }
        self.work(
            move |service| async move { service.create_user_theme(&name, &author).await },
            |state, theme| {
                state.create.set(false);
                state.completed("skins.notice.created", theme.name);
            },
        );
    }

    /// 从本次运行的资源路径生成提示词。
    pub(super) fn generate_prompt(&self) {
        self.work(
            |service| async move {
                let resources = loki_metris_service::usage_service::skin_resource_root()?;
                service.skin_creation_prompt(&resources.join("codex-skin-generator"))
            },
            |state, prompt| state.prompt.set(Some(prompt.prompt)),
        );
    }

    /// 确认后按联合身份批量删除用户资源。
    pub(super) fn delete_skins(&self, selected: Vec<SkinReference>) {
        if selected.is_empty() || !self.writable() || self.import.active() {
            return;
        }
        let state = self.clone();
        self.owner.run(|| {
            spawn(async move {
                let locale = state.session.locale;
                let message = locale
                    .text("skins.delete.description")
                    .replace("%{count}", &selected.len().to_string());
                if !ui::confirm(
                    locale.text("skins.delete.title"),
                    message,
                    locale.text("skins.dialog.cancel"),
                    locale.text("skins.action.delete"),
                )
                .await
                {
                    return;
                }
                state.work(
                    move |service| async move { service.delete_many(&selected).await },
                    |state, result| {
                        state.selected.update(|selected| {
                            selected.retain(|item| !result.deleted.contains(item))
                        });
                        if let Some(error) = result.failed.first() {
                            state.report(SkinError::new(error.code, error.message.clone()));
                        } else {
                            state.completed(
                                "skins.notice.deleted",
                                result.deleted.len().to_string(),
                            );
                        }
                    },
                );
            })
        });
    }

    /// 向用户说明转换会丢弃的内容，再生成独立主题。
    pub(super) fn convert_skin(&self, skin: SkinDescriptor) {
        if !self.writable() || self.import.active() {
            return;
        }
        let state = self.clone();
        self.owner.run(|| {
            spawn(async move {
                let locale = state.session.locale;
                let message = locale
                    .text("skins.convert.description")
                    .replace("%{name}", &skin.name);
                if !ui::confirm(
                    locale.text("skins.convert.title"),
                    message,
                    locale.text("skins.dialog.cancel"),
                    locale.text("skins.action.convert"),
                )
                .await
                {
                    return;
                }
                state.work(
                    move |service| async move { service.convert_to_theme(&reference(&skin)).await },
                    |state, result| {
                        state.completed("skins.notice.converted", result.theme.name);
                    },
                );
            })
        });
    }

    /// 只在原生保存面板交回路径后启动归档写入。
    pub(super) fn export_skin(&self, skin: SkinReference) {
        if !self.writable() || self.import.active() {
            return;
        }
        self.busy.set(true);
        let title = self.session.locale.text("skins.action.export");
        let answer = pick_save_path(
            SaveDialog::new()
                .file_name(format!("{}.zip", skin.id))
                .filter(FileFilter::new("ZIP", ["zip"]))
                .title(title),
        );
        let state = self.clone();
        let epoch = state.authority.load(Ordering::Acquire);
        self.owner.run(|| {
            spawn(async move {
                let picked = answer.await;
                state.busy.set(false);
                if state.authority.load(Ordering::Acquire) != epoch {
                    return;
                }
                match picked {
                    Ok(Some(path)) => state.work(
                        move |service| async move { export(&service, &skin, path) },
                        |state, ()| state.completed("skins.notice.exported", ""),
                    ),
                    Ok(None) => {}
                    Err(_) => state.report(SkinError::new(
                        "skin.export_failed",
                        "无法打开皮肤保存窗口。",
                    )),
                }
            })
        });
    }

    /// 停用动作绑定当前宿主及可确认的实例。
    pub(super) fn stop_skin(&self) {
        let Some(host) = self.host.get_untracked() else {
            return;
        };
        let instance = self.host_state.with_untracked(|target| {
            target.as_ref().and_then(|target| {
                let [instance] = target.instances.as_slice() else {
                    return None;
                };
                Some(instance.id.clone())
            })
        });
        let Some(service) = &self.service else {
            return;
        };
        if !self.writable() || self.import.active() {
            return;
        }
        let authority = self.authority.clone();
        let epoch = authority.load(Ordering::Acquire);
        self.busy.set(true);
        self.feedback.set(None);
        let work = service.skin_host_work(move |service| async move {
            with_host_authority(
                Arc::new(move || authority.load(Ordering::Acquire) == epoch),
                service.uninstall(host, instance.as_deref()),
            )
            .await
        });
        let state = self.clone();
        self.owner.run(|| {
            spawn(async move {
                match receive(work).await {
                    Ok(status) => {
                        state.host_state.update(|target| {
                            if let Some(target) =
                                target.as_mut().filter(|target| target.host == host)
                            {
                                target.status = status;
                            }
                        });
                        state.completed("skins.notice.stopped", "");
                    }
                    Err(error) => state.report(error),
                }
                state.busy.set(false);
                state.reload();
            })
        });
    }

    /// 以当前宿主和资源身份构造初次应用意图。
    pub(super) fn apply_skin(&self, skin: &SkinDescriptor) {
        let Some(host) = self.host.get_untracked() else {
            return;
        };
        let Some(service) = self.service.clone() else {
            return;
        };
        if !self.writable() || self.import.active() {
            return;
        }
        self.busy.set(true);
        self.feedback.set(None);
        let intent = PendingApply {
            host,
            skin: reference(skin),
            instance: None,
            instance_label: String::new(),
            allow_appearance: false,
            allow_workbuddy_recovery: false,
            allow_third_party_code: skin.package_type == SkinPackageType::LegacySkin,
        };
        let state = self.clone();
        let epoch = self.authority.load(Ordering::Acquire);
        let name = skin.name.clone();
        self.owner.run(|| {
            spawn(async move {
                state
                    .apply_confirmations(service, intent, epoch, name)
                    .await;
                state.busy.set(false);
                state.reload();
            })
        });
    }

    /// 每次等待后核对原授权，按真实宿主回执请求下一次确认。
    async fn apply_confirmations(
        &self,
        service: Arc<loki_metris_service::usage_service::UsageService>,
        mut intent: PendingApply,
        epoch: u64,
        name: String,
    ) {
        let mut step = ApplyStep::Resolve;
        while self.authority.load(Ordering::Acquire) == epoch {
            let host = intent.host;
            let applying = intent.clone();
            let authority = self.authority.clone();
            let events = service.activity_notifications();
            let work = service.skin_host_work_observed(
                move |service| async move {
                    let guard = authority.clone();
                    with_host_authority(
                        Arc::new(move || guard.load(Ordering::Acquire) == epoch),
                        apply_host_action(service.as_ref(), applying, step, cfg!(windows), || {
                            if authority.load(Ordering::Acquire) == epoch {
                                Ok(())
                            } else {
                                Err(unavailable("skin.operation_cancelled"))
                            }
                        }),
                    )
                    .await
                },
                move |result| {
                    if let Some(success) = notification_result(result) {
                        events.push(Activity::Skin { host, success });
                    }
                },
            );
            let locale = self.session.locale;
            match receive(work).await {
                Ok(Outcome::Applied(InstallSkinResult::Installed { .. }, _)) => {
                    self.completed("skins.notice.applied", name);
                    return;
                }
                Ok(Outcome::Applied(InstallSkinResult::NeedsConfirmation { check }, next)) => {
                    if next.allow_appearance || self.authority.load(Ordering::Acquire) != epoch {
                        return;
                    }
                    if !ui::confirm(
                        locale.text("skins.appearance.title"),
                        appearance_details(locale, &check),
                        locale.text("skins.dialog.cancel"),
                        locale.text("skins.appearance.continue"),
                    )
                    .await
                    {
                        return;
                    }
                    intent = next;
                    intent.allow_appearance = true;
                    step = ApplyStep::InstallDirect;
                }
                Ok(Outcome::NeedsRestart(next, mode)) => {
                    if self.authority.load(Ordering::Acquire) != epoch {
                        return;
                    }
                    let recovery = mode == RestartMode::RecoverWindowsWorkBuddy;
                    let title = locale.text(if recovery {
                        "skins.restart.workbuddy_title"
                    } else {
                        "skins.restart.title"
                    });
                    let details = locale
                        .text(if recovery {
                            "skins.restart.workbuddy_description"
                        } else {
                            "skins.restart.description"
                        })
                        .replace("%{name}", &next.instance_label);
                    if !ui::confirm(
                        title,
                        details,
                        locale.text("skins.dialog.cancel"),
                        locale.text("skins.dialog.confirm"),
                    )
                    .await
                    {
                        return;
                    }
                    intent = next;
                    step = if recovery {
                        intent.allow_workbuddy_recovery = true;
                        intent.instance = None;
                        ApplyStep::InstallDirect
                    } else {
                        ApplyStep::RestartSelected
                    };
                }
                Err(error) => {
                    if self.authority.load(Ordering::Acquire) == epoch {
                        self.report(error);
                    }
                    return;
                }
            }
        }
    }
}

/// 逐项展示有效外观、当前值和预期值。
fn appearance_details(locale: ui::locale::Locale, check: &SkinAppearanceCheck) -> String {
    let mode = match check.effective_mode {
        loki_metris_core::ColorMode::Light => "skins.mode.light",
        loki_metris_core::ColorMode::Dark => "skins.mode.dark",
    };
    let mut message = locale
        .text("skins.appearance.description")
        .replace("%{mode}", &locale.text(mode));
    for item in check.differences.iter().chain(&check.unreadable) {
        let current = item
            .current_value
            .clone()
            .unwrap_or_else(|| locale.text("skins.appearance.unreadable"));
        message.push_str(&format!(
            "\n{}  {current} → {}",
            item.label, item.expected_value
        ));
    }
    message
}

/// 完整写出归档后提交同目录临时文件，补后缀路径禁止覆盖。
fn export(service: &SkinService, skin: &SkinReference, mut path: PathBuf) -> Result<(), SkinError> {
    let replace = match path.extension() {
        None => {
            path.set_extension("zip");
            false
        }
        Some(extension) if extension.eq_ignore_ascii_case("zip") => true,
        _ => return Err(SkinError::new("skin.export_invalid", "请选择 ZIP 文件名。")),
    };
    let bytes = service.build_export_archive(skin)?;
    let save = || -> std::io::Result<()> {
        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."));
        let mut temp = tempfile::NamedTempFile::new_in(directory)?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        if replace {
            temp.persist(path)?;
        } else {
            temp.persist_noclobber(path)?;
        }
        Ok(())
    };
    save().map_err(|_| SkinError::new("skin.export_failed", "无法保存皮肤压缩包。"))
}
