//! 皮肤页保留资源身份、宿主选择和操作回执。实际文件与宿主事务属于服务。

use crate::controls;
use super::{Page, Session};
use crate::{locale::Locale, ui::{self, Card}};
use loki_metris_core::{SkinHostKind, SkinReference, public_ai_capabilities};
use loki_metris_service::{
    skins::{SkinDescriptor, SkinError, SkinHostInstance, SkinStatus},
    usage_service::{SkinCatalog, UsageService},
};
use nsh_core::{element::Owner, prelude::*};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::sync::oneshot;

mod actions;
mod host_action;
mod imports;
mod library;

#[derive(Clone)]
/// 目录、宿主状态和资源事务由同一个皮肤页面会话持有。
struct Library {
    service: Option<Arc<UsageService>>,
    owner: Owner,
    session: Session,
    chosen: Signal<Option<SkinHostKind>>,
    host: Memo<Option<SkinHostKind>>,
    hosts: Memo<Vec<SkinHostKind>>,
    entries: Signal<Option<Arc<SkinCatalog>>>,
    host_state: Signal<Option<HostState>>,
    error: Signal<Option<SkinError>>,
    busy: Signal<bool>,
    refresh: Signal<u64>,
    authority: Arc<AtomicU64>,
    feedback: Signal<Option<Result<(&'static str, String), SkinError>>>,
    selected: Signal<Vec<SkinReference>>,
    search: Signal<String>,
    create: Signal<bool>,
    prompt: Signal<Option<String>>,
    import: imports::Import,
}

#[derive(Clone, PartialEq, Eq)]
/// 当前选择宿主的验证实例和活动皮肤状态。
struct HostState {
    host: SkinHostKind,
    instances: Vec<SkinHostInstance>,
    status: SkinStatus,
}

impl Library {
    /// 可见时按当前宿主读取，离页作废未开始的宿主副作用。
    fn new(session: Session) -> Self {
        let chosen = signal(None::<SkinHostKind>);
        let agents = session.agents;
        let hosts = computed(move || {
            agents.with(|agents| {
                public_ai_capabilities()
                    .iter()
                    .filter(|entry| {
                        entry.monitor_tool.is_some_and(|tool| {
                            agents.as_ref().is_some_and(|agents| agents.contains(&tool))
                        })
                    })
                    .filter_map(|entry| entry.skin_host)
                    .collect::<Vec<_>>()
            })
        });
        let host = computed(move || {
            hosts.with(|hosts| {
                chosen
                    .get()
                    .filter(|host| hosts.contains(host))
                    .or_else(|| hosts.first().copied())
            })
        });
        let state = Self {
            service: session.usage(),
            session,
            owner: Owner::current(),
            chosen,
            host,
            hosts,
            entries: signal(None),
            host_state: signal(None),
            error: signal_with(None, SignalEquals::Never),
            busy: signal(false),
            refresh: signal(0),
            authority: Arc::default(),
            feedback: signal_with(None, SignalEquals::Never),
            selected: signal(Vec::new()),
            search: signal(String::new()),
            create: signal(false),
            prompt: signal(None),
            import: imports::Import::new(),
        };

        let scope = state.clone();
        effect(move || {
            let showing = scope.session.showing(Page::Skins);
            let _host = host.get();
            scope.authority.fetch_add(1, Ordering::AcqRel);
            scope.host_state.set(None);
            if !showing {
                scope.create.set(false);
                scope.prompt.set(None);
                scope.import.abandon();
                scope.selected.set(Vec::new());
            }
        });

        let query = state.clone();
        effect(move || {
            if !query.session.showing(Page::Skins) {
                return;
            }
            query.refresh.get();
            let (Some(host), Some(service)) = (host.get(), query.service.clone()) else {
                return;
            };
            let query = query.clone();
            spawn(async move {
                loop {
                    if !query.busy.get_untracked() && !query.import.active() {
                        let catalog = service.skin_catalog();
                        let target = service.skin_host_work(move |service| async move {
                            let instances = service.scanned_host_instances(host).await?;
                            let status = service.status(host).await;
                            Ok(HostState {
                                host,
                                instances,
                                status,
                            })
                        });
                        let (catalog, target) = tokio::join!(receive(catalog), receive(target));
                        if !query.busy.get_untracked() && !query.import.active() {
                            let catalog_error = match catalog {
                                Ok(catalog) => {
                                    query.entries.set(Some(Arc::new(catalog)));
                                    None
                                }
                                Err(error) => Some(error),
                            };
                            let host_error = match target {
                                Ok(target) => {
                                    query.host_state.set(Some(target));
                                    None
                                }
                                Err(error) => Some(error),
                            };
                            query.error.set(catalog_error.or(host_error));
                        }
                    }
                    timer(Duration::from_secs(5)).await;
                }
            });
        });
        state
    }

    /// 只在当前宿主与目录两份真实快照可用时接受写入。
    fn writable(&self) -> bool {
        !self.busy.get()
            && self.entries.with(Option::is_some)
            && self.error.with(Option::is_none)
            && self.host_state.with(|state| {
                state
                    .as_ref()
                    .is_some_and(|state| Some(state.host) == self.host.get())
            })
    }

    /// 预检和确认持有导入租约，期间只允许提交或取消这一批导入。
    fn can_start(&self) -> bool {
        self.writable() && !self.import.active()
    }

    /// 保存稳定词典键和回执参数供当前语言渲染。
    fn completed(&self, key: &'static str, value: impl Into<String>) {
        self.feedback.set(Some(Ok((key, value.into()))));
    }

    /// 重新读取当前选择的目录和宿主。
    fn reload(&self) {
        self.refresh.update(|revision| *revision += 1);
    }

    /// 保留真实失败类别供当前语言映射。
    fn report(&self, error: SkinError) {
        self.feedback.set(Some(Err(error)));
    }
}

/// 组合宿主选择、资源列表和事务反馈。
pub(super) fn page(session: Session) -> View {
    let locale = session.locale;
    let state = Library::new(session);
    let host = state.host;
    let hosts = state.hosts;
    let chosen = state.chosen;
    let error = state.error;
    let status = state.host_state;
    let feedback = state.feedback;
    let agents = state.session.agents;
    let empty = move || agents.get().is_some() && hosts.with(Vec::is_empty);
    view()
        .flex_1()
        .min_h_0()
        .child(
            scroll().flex_1().child(
                view()
                    .app_class("p-8 gap-4")
                    .child(ui::heading(locale.label("navigation.skins")))
                    .child(dynamic(move || {
                        let Some(current) = host.get() else {
                            return if empty() {
                                ui::card(Card::Panel)
                                    .child(ui::heading(locale.text("skins.host.empty_title")))
                                    .child(ui::caption(locale.text("skins.host.empty_description")))
                            } else {
                                view().child(ui::caption(locale.label("skins.loading")))
                            };
                        };
                        let mut tabs = controls::segments();
                        for host in hosts.get() {
                            tabs = tabs.child(controls::segment(
                                host_name(host),
                                move || current == host,
                                move || chosen.set(Some(host)),
                            ));
                        }
                        view().child(tabs)
                    }))
                    .child(dynamic(move || {
                        error
                            .get()
                            .map(|error| ui::error(error_text(locale, &error)))
                    }))
                    .child(dynamic(move || {
                        let target = status.get()?;
                        let mut badges = view().app_class("flex-row flex-wrap gap-2");
                        for item in &target.instances {
                            let name = instance_caption(locale, target.host, item);
                            let label = match &item.active_skin_name {
                                Some(active) => format!("{name} · {active}"),
                                None => name,
                            };
                            badges = badges.child(ui::badge(label));
                        }
                        Some(badges)
                    }))
                    .child(dynamic(move || {
                        feedback.get().map(|result| match result {
                            Ok((key, value)) => ui::badge(nsh_core::t!(
                                key,
                                locale = locale.code(),
                                name = value,
                                count = value
                            ))
                            .into_element(),
                            Err(error) => ui::error(error_text(locale, &error)).into_element(),
                        })
                    }))
                    .child(
                        view()
                            .style_when(move || host.get().is_none(), |style| style.hidden())
                            .child(library::toolbar(state.clone()))
                            .child(library::cards(state.clone())),
                    ),
            ),
        )
        .child(library::create_dialog(state.clone()))
        .child(imports::progress(state.clone()))
        .child(imports::dialog(state))
}

/// 使用支持宿主的固定产品名称。
fn host_name(host: SkinHostKind) -> &'static str {
    match host {
        SkinHostKind::Codex => "Codex",
        SkinHostKind::WorkBuddy => "WorkBuddy",
    }
}

/// 保留真实账户和配置档名称，按当前语言显示进程编号。
fn instance_caption(locale: Locale, host: SkinHostKind, item: &SkinHostInstance) -> String {
    if let Some(account) = &item.account_label {
        return account.clone();
    }
    if host == SkinHostKind::Codex && item.profile.is_some() {
        return item.label.clone();
    }
    nsh_core::t!(
        "skins.host.process",
        locale = locale.code(),
        host = host_name(host),
        pid = item.pid
    )
}

/// 保留来源与稳定 ID，避免同 ID 的内置包与用户包混淆。
fn reference(skin: &SkinDescriptor) -> SkinReference {
    SkinReference {
        source: skin.source,
        id: skin.id.clone(),
    }
}

/// 优先解析稳定错误码，未知错误使用当前语言的可读提示。
fn error_text(locale: Locale, error: &SkinError) -> String {
    let key = match error.code {
        "skin.host_instance_selection_required" => "skins.error.choose_instance",
        "skin.injection_failed" => "skins.error.injection_failed",
        _ => error.code,
    };
    if let Some(label) = crate::locale::dictionary().lookup(locale.code(), key) {
        label.into_owned()
    } else if locale.code() == "zh-CN" {
        error.message.clone()
    } else {
        locale.text("skins.error.unknown")
    }
}

/// 等待注册后台事务的真实回执，并合并关闭异常。
async fn receive<T>(
    work: Result<oneshot::Receiver<Result<T, SkinError>>, &'static str>,
) -> Result<T, SkinError> {
    work.map_err(unavailable)?
        .await
        .map_err(|_| unavailable("skin.operation_unavailable"))?
}

/// 生成不包含系统或宿主内部信息的稳定错误。
fn unavailable(code: &'static str) -> SkinError {
    SkinError::new(code, "无法提交或读取皮肤操作。")
}
