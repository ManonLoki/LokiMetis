//! NSH 窗口的应用壳层。视图所有者持有路由及已确认展示偏好。

use crate::{
    locale::Locale, manifest, runtime::Runtime, ui,
};
use nsh_core::{
    desktop::WindowAttributes,
    element::desktop::{
        MenuItem, WindowRef, current_window, on_app_quit, on_quit_request, on_reopen, quit,
        set_tray, tray, window as native_window,
    },
    element::ImageSrc,
    prelude::*,
};
use std::sync::Arc;

mod dashboard;
mod devices;
mod login;
mod monitor;
mod notifications;
mod pet;
mod settings;
mod skins;
#[cfg(test)]
mod tests;

/// 所有主窗页面使用同一进程会话，切页不会重建后台服务。
#[derive(Clone)]
struct Session {
    runtime: Option<Arc<Runtime>>,
    page: Signal<Page>,
    locale: Locale,
    visible: Signal<bool>,
    agents: Signal<Option<Vec<loki_metris_core::AiTool>>>,
    pet: pet::Pet,
    editor: settings::Editor,
}

impl Session {
    /// 查询对象由应用服务独占持有，页面不接触数据库。
    fn usage(&self) -> Option<Arc<loki_metris_service::usage_service::UsageService>> {
        Some(self.runtime.as_ref()?.usage.clone())
    }

    /// 只在可见的目标页触发主动刷新。
    fn showing(&self, page: Page) -> bool {
        self.page.get() == page && self.visible.get()
    }
}

/// 界面窗口采用固定最小内容尺寸。
const MINIMUM: (f32, f32) = (960.0, 640.0);
/// 默认窗口内容矩形，恢复旧偏好前先核对显示器。
const INITIAL: (f32, f32) = (1440.0, 900.0);

/// 主窗的五个功能入口。
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Dashboard,
    Monitor,
    Skins,
    Devices,
    Settings,
}

impl Page {
    /// 顶部业务入口，设置独立锚定在底部。
    const WORKSPACE: [Self; 4] = [Self::Dashboard, Self::Monitor, Self::Skins, Self::Devices];

    /// 复用现行双语导航。
    const fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "navigation.dashboard",
            Self::Monitor => "navigation.monitor",
            Self::Skins => "navigation.skins",
            Self::Devices => "navigation.devices",
            Self::Settings => "navigation.settings",
        }
    }

    /// 继承键盘与自动化定位的稳定 ID。
    const fn id(self) -> &'static str {
        match self {
            Self::Dashboard => "nav-dashboard",
            Self::Monitor => "nav-monitor",
            Self::Skins => "nav-skins",
            Self::Devices => "nav-devices",
            Self::Settings => "nav-settings",
        }
    }

    /// 复用项目已有的整套矢量图标。
    const fn icon(self) -> &'static str {
        match self {
            Self::Dashboard => include_str!("../../assets/icons/squares-four.svg"),
            Self::Monitor => include_str!("../../assets/icons/chart-line-up.svg"),
            Self::Skins => include_str!("../../assets/icons/palette.svg"),
            Self::Devices => include_str!("../../assets/icons/devices.svg"),
            Self::Settings => include_str!("../../assets/icons/gear-six.svg"),
        }
    }
}

/// 壳层所有者成对持有原生窗口地址和展示状态。
pub(crate) fn application(runtime: Option<Arc<Runtime>>) -> impl IntoElement {
    let preferences = runtime
        .as_ref()
        .map(|runtime| runtime.preferences.clone())
        .unwrap_or_default();
    let preferences = signal(preferences);
    let locale = Locale::new(&preferences.get_untracked());
    let page = signal(Page::default());
    let window_ref = stored(None::<WindowRef>);
    let tray_ready = signal(false);
    let service = runtime.as_ref().map(|runtime| runtime.usage.clone());
    let pet = pet::Pet::new(service.clone(), locale);
    let leaving = signal(false);

    let reopen = move || {
        window_ref.with(|window| {
            if let Some(window) = window {
                window.show();
                window.focus();
            }
        })
    };
    on_reopen(reopen);
    let notifications = notifications::Notifications::new(service, preferences, locale, reopen);
    let editor = settings::Editor::new(runtime.clone(), preferences, locale, notifications.clone());
    let exit = {
        let runtime = runtime.clone();
        let pet = pet.clone();
        move || {
            if leaving.get_untracked() {
                return;
            }
            let Some(runtime) = runtime.clone() else {
                quit();
                return;
            };
            leaving.set(true);
            let plan = pet.shutdown();
            spawn(async move {
                let _ = blocking(move || runtime.finish(plan)).await;
                quit();
            });
        }
    };
    on_quit_request(exit.clone());
    if let Some(runtime) = runtime.as_ref() {
        runtime.observe_activation(reopen);
        let shutdown = runtime.clone();
        let pet_at_quit = pet.clone();
        on_app_quit(move || {
            let shutdown = shutdown.clone();
            let plan = if leaving.get_untracked() {
                Default::default()
            } else {
                pet_at_quit.shutdown()
            };
            async move {
                let _ = blocking(move || shutdown.finish(plan)).await;
            }
        });
        setup_tray(
            locale,
            reopen,
            exit.clone(),
            tray_ready,
            pet.clone(),
            editor.clone(),
        );
    }

    let main = main_window(runtime.is_some());
    let login_launch = runtime.as_ref().is_some_and(|runtime| runtime.login_launch);
    let auxiliary = pet::windows(&pet, reopen);
    let content = move || {
        let window = current_window();
        window_ref.with(|stored| *stored = Some(window.clone()));
        let visible = signal(true);
        let visibility_window = window.clone();
        effect(move || {
            if let Some(state) = visibility_window.state() {
                visible.set(state.visible && !state.minimized);
            }
        });
        let close_target = window.clone();
        let close_without_tray = exit.clone();
        window.on_close_press(move |_| {
            if tray_ready.get_untracked() {
                close_target.hide();
            } else {
                close_without_tray();
            }
        });
        if login_launch {
            // 只在托盘可用后隐藏登录启动的窗口，保留恢复入口。
            let hidden = stored(false);
            let target = window.clone();
            effect(move || {
                if tray_ready.get() && !hidden.replace(true) {
                    target.hide();
                }
            });
        }
        let agents = signal(None);
        if let Some(runtime) = runtime.as_ref() {
            let service = runtime.usage.clone();
            spawn(async move {
                if let Ok(receiver) = service.monitor_settings()
                    && let Ok(Ok(settings)) = receiver.await
                {
                    agents.set(Some(settings.enabled_ai_tools));
                }
            });
        }
        let authorization = notifications.clone();
        let on_focus = editor.clone();
        let usage = runtime.as_ref().map(|runtime| runtime.usage.clone());
        window.on_focus_change(move |focus| {
            if focus {
                on_focus.refresh_login();
                if let Some(usage) = &usage {
                    usage.refresh_today();
                }
                authorization.refresh(false);
            }
        });
        shell(Session {
            runtime: runtime.clone(),
            page,
            locale,
            visible,
            agents,
            pet: pet.clone(),
            editor: editor.clone(),
        })
    };
    let main = main
        .title(move || format!("{} v{}", locale.name(), manifest::version()))
        .content(content);
    view().child(main).child(auxiliary)
}

/// 真实会话由 NSH 按应用与窗口 ID 恢复主窗。预览不读写用户的位置。
fn main_window(persist: bool) -> nsh_core::element::desktop::Window {
    let mut attributes = WindowAttributes::default();
    attributes.min_size = Some(Some(size(px(MINIMUM.0), px(MINIMUM.1))));
    attributes.close_on_press = Some(false);
    native_window()
        .id("main")
        .restore_bounds(persist)
        .default_size(size(px(INITIAL.0), px(INITIAL.1)))
        .attributes(attributes)
}

/// 托盘与设置页订阅同一个登录项，菜单随 NSH 信号重建。
fn setup_tray(
    locale: Locale,
    reopen: impl Fn() + Copy + 'static,
    exit: impl Fn() + Clone + 'static,
    ready: Signal<bool>,
    pet: pet::Pet,
    editor: settings::Editor,
) {
    effect(move || {
        let toggle = pet.clone();
        let settings = pet.clone();
        let recover = pet.clone();
        let mut entries = vec![
            MenuItem::new(locale.text("tray.show_window")).on_select(reopen),
            MenuItem::new(locale.text(if pet.visible.get() {
                "tray.hide_pet_overlay"
            } else {
                "tray.show_pet_overlay"
            }))
            .on_select(move || toggle.toggle()),
            MenuItem::new(locale.text("monitor.pet.settingsTitle"))
                .on_select(move || settings.show_settings()),
        ];
        entries.extend(editor.tray_items());
        if pet.passthrough() {
            entries.push(
                MenuItem::new(locale.text("monitor.pet.mousePassthroughRecover"))
                    .on_select(move || recover.recover_pointer()),
            );
        }
        entries.push(MenuItem::separator());
        entries.push(MenuItem::new(locale.text("tray.quit")).on_select(exit.clone()));
        static ICON: std::sync::OnceLock<ImageSrc> = std::sync::OnceLock::new();
        let icon = ICON
            .get_or_init(|| ImageSrc::rgba(32, 32, &include_bytes!("../../assets/tray.rgba")[..]));
        set_tray(
            tray()
                .icon(icon.clone())
                .tooltip(locale.name())
                .menu(entries)
                .on_click(move |_| reopen()),
        );
        // Linux 桌面可能没有状态托盘，保留普通的关闭和重新启动行为。
        ready.set(cfg!(any(target_os = "macos", target_os = "windows")));
    });
}

/// 固定侧栏与内容列共享品牌主题，页面的视图容器保持恒定。
fn shell(session: Session) -> View {
    let Session { page, locale, .. } = session;
    let devices = devices::Devices::new(session.clone(), current_window());
    let brand = image(crate::media::encoded_image(
        "image/png",
        include_bytes!("../../assets/logo.png"),
    ))
    .app_class("w-9 h-9")
    .label(manifest::name());
    let mut sidebar = view()
        .app_class("w-20 h-full shrink-0 p-1.5 gap-1 border-r border-border bg-card")
        .child(
            view()
                .app_class("items-center gap-2 py-2")
                .child(brand)
                .child(
                    text(format!("v{}", manifest::version()))
                        .app_class("text-xs text-muted-foreground"),
                ),
        )
        .child(view().app_class("h-px my-2 bg-border"));
    for entry in Page::WORKSPACE {
        sidebar = sidebar.child(navigation(entry, page, locale));
    }
    sidebar = sidebar
        .child(view().flex_1())
        .child(view().app_class("h-px my-2 bg-border"))
        .child(navigation(Page::Settings, page, locale));

    view()
        .app_class("w-full h-full flex-row bg-background text-foreground")
        .child(sidebar)
        .child(
            view()
                .app_class("flex-1 min-w-0 min-h-0")
                .child(page_frame(
                    page,
                    Page::Dashboard,
                    dashboard::page(session.clone()),
                ))
                .child(page_frame(
                    page,
                    Page::Settings,
                    settings::page(session.clone()),
                ))
                .child(page_frame(
                    page,
                    Page::Monitor,
                    monitor::page(session.clone()),
                ))
                .child(page_frame(
                    page,
                    Page::Devices,
                    devices.page(session.clone()),
                ))
                .child(page_frame(page, Page::Skins, skins::page(session))),
        )
        .child(devices.dialog(locale))
}

/// 原位保留每页的草稿和滤镜，切页时不暴露后台页面的辅助控件。
fn page_frame(active: Signal<Page>, page: Page, content: impl IntoElement) -> View {
    ui::conceal(
        view().app_class("flex-1 min-w-0 min-h-0").child(content),
        move || active.get() != page,
    )
}

/// 每个侧栏项都是一个独立语义控件。
fn navigation(entry: Page, page: Signal<Page>, locale: Locale) -> impl IntoElement {
    let label = locale.label(entry.label());
    nsh_base::button()
        .test_id(entry.id())
        .app_class("w-full min-h-14 rounded-xl items-center justify-center gap-1 py-1 hover:bg-muted selected:bg-accent selected:text-accent-foreground focus-visible:ring-2 focus-visible:ring-ring transition duration-[120ms] active:scale-[0.97] motion-reduce:transition-none motion-reduce:active:scale-100")
        .accessibility_label(move || Some(SharedString::from(label())))
        .selected(move || page.get() == entry)
        .on_press(move || page.set(entry))
        .child(svg(ImageSrc::svg_markup(entry.icon())).app_class("w-[22px] h-[22px]"))
        .child(text(label).app_class("w-full text-center text-xs"))
}
