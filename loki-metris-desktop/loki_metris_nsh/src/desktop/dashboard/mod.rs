//! 看板维护进程会话和查询代次，所有使用量由现有应用服务提供。

use crate::controls::{self, Action};
use super::{Page, Session};
use crate::{locale::Locale, ui};
use loki_metris_core::{
    AiTool, LocalUsageWindow, ScanStartOrigin, SourceClientKind, UsageCallsPage, UsageCallsQuery,
    UsageChartDimension, UsageDimension, public_ai_capabilities,
};
use loki_metris_service::usage_service::{DiscoveryView, ScanStatus, UsageQuery, UsageResponse};
use nsh_core::{element::Owner, prelude::*};
use std::{sync::Arc, time::Duration};
use tokio::sync::oneshot;

mod calls;
mod details;
mod overview;
mod sources;
mod usage_settings;

/// 数据读写由服务的有界任务返回收尾结论。
type Receipt<T> = Result<oneshot::Receiver<Result<T, &'static str>>, &'static str>;

/// 接收服务回复，区分输入立即失败与接受后进程关闭。
pub(super) async fn receive<T>(receipt: Receipt<T>) -> Result<T, &'static str> {
    receipt?.await.unwrap_or(Err("usage_service_closed"))
}

/// Cursor 独立口径与本机数据根保持明确的类型边界。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Provider {
    Local(Option<SourceClientKind>),
    Cursor,
}

impl Provider {
    /// 复用产品控制板的固定展示顺序。
    const ALL: [Self; 6] = [
        Self::Local(None),
        Self::Local(Some(SourceClientKind::Codex)),
        Self::Local(Some(SourceClientKind::ClaudeCode)),
        Self::Local(Some(SourceClientKind::Grok)),
        Self::Local(Some(SourceClientKind::WorkBuddy)),
        Self::Cursor,
    ];

    /// 语言选项不改变 Agent 的正式名称。
    fn label(self, locale: Locale) -> String {
        match self {
            Self::Local(None) => locale.text("dashboard.all"),
            Self::Local(Some(SourceClientKind::Codex)) => "Codex".to_owned(),
            Self::Local(Some(SourceClientKind::ClaudeCode)) => "Claude Code".to_owned(),
            Self::Local(Some(SourceClientKind::Grok)) => "Grok".to_owned(),
            Self::Local(Some(SourceClientKind::WorkBuddy)) => "WorkBuddy".to_owned(),
            Self::Cursor => locale.text("cursor_account.title"),
        }
    }

    /// 存储筛选的数组索引与用户可见顺序一致。
    fn slot(self) -> usize {
        Self::ALL
            .iter()
            .position(|entry| *entry == self)
            .unwrap_or_default()
    }

    /// 固定入口由公开能力与已确认的 Agent 选择共同决定。
    fn allowed(self, enabled: Option<&[AiTool]>) -> bool {
        let Some(enabled) = enabled else {
            return matches!(
                self,
                Self::Local(None | Some(SourceClientKind::Codex | SourceClientKind::ClaudeCode))
                    | Self::Cursor
            );
        };
        match self {
            Self::Local(None) => true,
            Self::Cursor => enabled.contains(&AiTool::Cursor),
            Self::Local(Some(client)) => public_ai_capabilities().iter().any(|entry| {
                entry.dashboard_client == Some(client)
                    && entry
                        .monitor_tool
                        .is_some_and(|tool| enabled.contains(&tool))
            }),
        }
    }
}

/// 分组查询仅在支持的客户端及视图入口出现。
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Route {
    #[default]
    Overview,
    Usage,
    Charts,
    Sources,
    Settings,
}

impl Route {
    /// 看板二级导航使用现行五个入口。
    const ALL: [(Self, &'static str); 5] = [
        (Self::Overview, "dashboard.overview"),
        (Self::Usage, "dashboard.usage"),
        (Self::Charts, "dashboard.charts"),
        (Self::Sources, "dashboard.sources"),
        (Self::Settings, "dashboard.settings"),
    ];
}

/// 页面筛选按客户端在同一进程内保留。
#[derive(Clone)]
struct Dashboard {
    session: Session,
    owner: Owner,
    route: Signal<Route>,
    provider: Signal<Provider>,
    window_index: Signal<[usize; 6]>,
    group: Signal<UsageDimension>,
    chart_group: Signal<UsageChartDimension>,
    calls: Signal<UsageCallsQuery>,
    call_pages: Signal<Option<Arc<UsageCallsPage>>>,
    observed: Signal<Option<Result<Arc<UsageResponse>, &'static str>>>,
    scan: Signal<ScanStatus>,
    reload: Signal<u64>,
    scan_error: Signal<Option<&'static str>>,
    discovery: Signal<DiscoveryView>,
    source_busy: Signal<bool>,
    source_notice: Signal<Option<(SourceClientKind, bool)>>,
}

impl Dashboard {
    /// 切换筛选只调度对应的服务读模型。
    fn query(&self) -> Option<UsageQuery> {
        let provider = self.provider.get();
        let window = LocalUsageWindow::OVERVIEW_WINDOWS[self.window_index.get()[provider.slot()]];
        if self.route.get() == Route::Settings {
            return None;
        }
        match provider {
            Provider::Cursor => Some(UsageQuery::CursorAccount(window)),
            Provider::Local(client) => match self.route.get() {
                Route::Overview => Some(UsageQuery::Overview(client)),
                Route::Usage => match client {
                    Some(client) => Some(UsageQuery::Statistics(client, window, self.group.get())),
                    None => Some(UsageQuery::Calls(None, self.calls.get())),
                },
                Route::Charts => Some(UsageQuery::Chart(client, window, self.chart_group.get())),
                Route::Sources => client.map(UsageQuery::Sources),
                Route::Settings => None,
            },
        }
    }

    /// 刷新读模型，已在服务中接受的写操作由服务自行收尾。
    fn refresh(&self) {
        self.reload.update(|epoch| *epoch = epoch.wrapping_add(1));
    }

    /// 显式扫描沿用同一个 writer 和业务退避规则。
    fn scan(&self, origin: ScanStartOrigin) {
        let Provider::Local(client) = self.provider.get_untracked() else {
            return;
        };
        if let Some(service) = self.session.usage() {
            self.scan_error
                .set(service.request_scan(client, origin).err());
        }
    }
}

/// 看板的所有信号在壳层下初始化一次，然后在各页绑定使用。
pub(super) fn page(session: Session) -> View {
    let dashboard = Dashboard {
        session,
        owner: Owner::current(),
        route: signal(Route::Overview),
        provider: signal(Provider::Local(Some(SourceClientKind::Codex))),
        window_index: signal([0; 6]),
        group: signal(UsageDimension::Model),
        chart_group: signal(UsageChartDimension::Model),
        calls: signal(UsageCallsQuery::default()),
        call_pages: signal(None),
        observed: signal_with(None, SignalEquals::Never),
        scan: signal_with(ScanStatus::default(), SignalEquals::Never),
        reload: signal(0),
        scan_error: signal(None),
        discovery: signal(DiscoveryView::default()),
        source_busy: signal(false),
        source_notice: signal(None),
    };
    watch(&dashboard);
    let data = dashboard.clone();
    let status = dashboard.clone();
    let settings = dashboard.session.clone();
    let route = dashboard.route;
    view()
        .app_class("flex-1 min-h-0 min-w-0 p-8 gap-4")
        .child(toolbar(&dashboard))
        .child(dynamic(move || scan_status(&status)))
        .child(
            scroll().app_class("flex-1 min-h-0").child(
                view()
                    .app_class("gap-4 pb-6")
                    .child(date_controls(&dashboard))
                    .child(
                        when(
                            move || route.get() == Route::Settings,
                            move || usage_settings::view(settings.clone()),
                        )
                        .otherwise(move || {
                            let data = data.clone();
                            dynamic(move || body(&data))
                        }),
                    ),
            ),
        )
}

/// 服务回执属于当次查询，切页立即撤销旧订阅。
fn watch(dashboard: &Dashboard) {
    let Some(service) = dashboard.session.usage() else {
        return;
    };
    let data = dashboard.clone();
    let query_service = service.clone();
    let enabled = data.session.agents;
    let selected = data.provider;
    effect(move || {
        if !enabled.with(|agents| selected.get_untracked().allowed(agents.as_deref())) {
            selected.set(Provider::Local(None));
        }
    });
    effect(move || {
        if !data.session.showing(Page::Dashboard) {
            return;
        }
        let route = data.route.get();
        let _ = data.reload.get();
        let observed = data.observed;
        let Some(query) = data.query() else {
            observed.set(None);
            return;
        };
        let service = query_service.clone();
        let call_pages = data.call_pages;
        if matches!(&query, UsageQuery::Calls(_, parameters) if parameters.cursor.is_none()) {
            call_pages.set(None);
        }
        observed.set(None);
        spawn(async move {
            loop {
                let received = receive(service.query(query.clone())).await;
                match received {
                    Ok(UsageResponse::Calls(mut page)) => {
                        if let UsageQuery::Calls(_, parameters) = &query
                            && let Some(previous) = call_pages.get_untracked()
                            && parameters.cursor.is_some()
                            && parameters.cursor == previous.next_cursor
                        {
                            let mut items = previous.items.clone();
                            items.append(&mut page.items);
                            page.items = items;
                        }
                        call_pages.set(Some(Arc::new(page)));
                        break;
                    }
                    result => observed.set(Some(result.map(Arc::new))),
                }
                if !matches!(route, Route::Overview | Route::Usage | Route::Charts) {
                    break;
                }
                if matches!(query, UsageQuery::Calls(..)) {
                    break;
                }
                timer(Duration::from_secs(10)).await;
            }
        });
    });
    let data = dashboard.clone();
    effect(move || {
        if !data.session.showing(Page::Dashboard) {
            return;
        }
        let service = service.clone();
        let data = data.clone();
        spawn(async move {
            let mut last = None;
            let mut revision = service.scan_status().revision;
            loop {
                let snapshot = service.scan_status();
                if snapshot.revision != revision {
                    revision = snapshot.revision;
                    data.refresh();
                }
                let key = (
                    snapshot.revision,
                    snapshot.running,
                    snapshot.error,
                    snapshot.progress.clone(),
                );
                if last.as_ref() != Some(&key) {
                    last = Some(key);
                    data.scan.set(snapshot);
                }
                data.discovery.set(service.discovery_view());
                timer(Duration::from_millis(500)).await;
            }
        });
    });
}

/// 工具栏选择只影响关联的查询，并将不适用的 Cursor 标签切回概览。
fn toolbar(data: &Dashboard) -> View {
    let Dashboard {
        route,
        provider,
        session,
        chart_group,
        calls,
        ..
    } = data;
    let (route, provider, chart_group, calls, locale) =
        (*route, *provider, *chart_group, *calls, session.locale);
    let mut routes = controls::segments();
    for (entry, label) in Route::ALL {
        let choice = controls::segment(
            locale.label(label),
            move || route.get() == entry,
            move || {
                if provider.get_untracked() != Provider::Cursor || entry == Route::Settings {
                    route.set(entry);
                }
            },
        );
        routes = routes.child(ui::conceal(view().child(choice), move || {
            provider.get() == Provider::Cursor
                && !matches!(entry, Route::Overview | Route::Settings)
        }));
    }
    let mut providers = controls::segments();
    let enabled = session.agents;
    for entry in Provider::ALL {
        providers = providers.child(ui::conceal(
            view().child(controls::segment(
                move || entry.label(locale),
                move || provider.get() == entry,
                move || {
                    batch(|| {
                        provider.set(entry);
                        calls.set(UsageCallsQuery::default());
                        chart_group.set(if entry == Provider::Local(None) {
                            UsageChartDimension::Agent
                        } else {
                            UsageChartDimension::Model
                        });
                        if entry == Provider::Cursor
                            || (entry == Provider::Local(None)
                                && route.get_untracked() == Route::Sources)
                        {
                            route.set(Route::Overview);
                        }
                    })
                },
            )),
            move || !enabled.with(|tools| entry.allowed(tools.as_deref())),
        ));
    }
    view()
        .app_class("flex-row flex-wrap items-center justify-between gap-2")
        .child(routes)
        .child(providers)
}

/// 日期选择按客户端记忆，并使用 core 固定六窗口顺序。
fn date_controls(data: &Dashboard) -> View {
    let keys = [
        "today",
        "yesterday",
        "this_week",
        "last_week",
        "this_month",
        "last_month",
    ];
    let locale = data.session.locale;
    let windows = data.window_index;
    let provider = data.provider;
    let route = data.route;
    let mut tabs = controls::segments().w_full().justify_between();
    for (index, name) in keys.into_iter().enumerate() {
        let key = format!("dashboard.{name}");
        tabs = tabs.child(
            controls::segment(
                move || locale.text(&key),
                move || windows.get()[provider.get().slot()] == index,
                move || {
                    windows.update(|selected| selected[provider.get_untracked().slot()] = index)
                },
            )
            .flex_1(),
        );
    }
    ui::conceal(view().child(tabs), move || {
        matches!(route.get(), Route::Sources | Route::Settings)
            || (route.get() == Route::Usage && provider.get() == Provider::Local(None))
    })
}

/// 展示后台扫描真实进度及稳定失败提示。
fn scan_status(data: &Dashboard) -> AnyElement {
    let state = data.scan.get();
    let locale = data.session.locale;
    if state.error.is_some() || data.scan_error.get().is_some() {
        return ui::error(locale.text("dashboard.error")).into_element();
    }
    if !state.running {
        return view().into_element();
    }
    let summary = state.progress.map_or_else(
        || locale.text("dashboard.loading"),
        |state| {
            format!(
                "{} {}/{}",
                locale.text("dashboard.loading"),
                state.roots_completed,
                state.roots_total
            )
        },
    );
    ui::badge(summary)
        .role(AccessibilityRole::Summary)
        .into_element()
}

/// 在服务成功前不给缺失数据填零，重试重新提交对应查询。
fn body(data: &Dashboard) -> AnyElement {
    let locale = data.session.locale;
    if data.route.get() == Route::Usage && data.provider.get() == Provider::Local(None) {
        return calls::view(data).into_element();
    }
    if data.route.get() == Route::Sources {
        return sources::view(data).into_element();
    }
    let current = data.observed.get();
    match current.as_ref().map(|result| result.as_deref()) {
        Some(Ok(UsageResponse::Overview(snapshot))) => {
            overview::view(data, snapshot).into_element()
        }
        Some(Ok(UsageResponse::CursorAccount(snapshot))) => {
            details::cursor(locale, snapshot).into_element()
        }
        Some(Ok(UsageResponse::Statistics(snapshot))) => {
            details::statistics(data, snapshot, None).into_element()
        }
        Some(Ok(UsageResponse::WorkBuddyDetails(snapshot, models))) => {
            details::statistics(data, snapshot, Some(models)).into_element()
        }
        Some(Ok(UsageResponse::Chart(snapshot))) => details::chart(data, snapshot).into_element(),
        Some(Ok(UsageResponse::WorkBuddy(snapshot))) => {
            details::workbuddy_chart(data, snapshot).into_element()
        }
        Some(Err(_)) => {
            let data = data.clone();
            ui::card(ui::Card::Panel)
                .child(ui::error(locale.text("dashboard.error")))
                .child(controls::action(
                    locale.label("dashboard.retry"),
                    Action::Standard,
                    move || data.refresh(),
                ))
                .into_element()
        }
        Some(Ok(_)) | None => ui::caption(locale.text(if data.session.usage().is_none() {
            "dashboard.not_scanned"
        } else {
            "dashboard.loading"
        }))
        .into_element(),
    }
}
