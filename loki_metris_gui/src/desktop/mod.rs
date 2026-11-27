//! NSH 窗口的应用壳层。视图所有者持有路由及已确认展示偏好。

use crate::{
    preferences::PreferencePatch,
    runtime::{self, Runtime},
    ui::{self, locale::Locale},
};
use nsh_core::{
    desktop::{QuitMode, WindowAttributes},
    element::desktop::{
        MenuItem, WindowRef, current_window, on_app_quit, on_quit_request, on_reopen, quit,
        set_quit_mode, set_tray, tray, window as native_window,
    },
    element::{ImageSrc, Root},
    prelude::*,
};
use std::{sync::Arc, time::Duration};

mod dashboard;
mod devices;
mod monitor;
mod notifications;
mod pet;
mod placement;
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

/// 宿主和测试都加载同一主题及字体资源。
pub(crate) fn configure_root(root: Root) -> Root {
    let tokens = nsh_base::tokens_of(Some(include_str!("../../theme.json")))
        .expect("内置 NSH 主题必须可解析");
    root.app_id(runtime::APP_ID)
        .tokens(tokens)
        .font(&include_bytes!("../../assets/fonts/Geist-Regular.ttf")[..])
        .font(&include_bytes!("../../assets/fonts/Geist-SemiBold.ttf")[..])
        .font(&include_bytes!("../../assets/fonts/Geist-Bold.ttf")[..])
        .font(&include_bytes!("../../assets/fonts/GeistMono-Regular.ttf")[..])
        .font(&include_bytes!("../../assets/fonts/GeistMono-SemiBold.ttf")[..])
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
    set_quit_mode(QuitMode::Explicit);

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
            runtime.clone(),
            reopen,
            exit.clone(),
            tray_ready,
            pet.clone(),
            editor.clone(),
        );
    }

    let initial_preferences = preferences.get_untracked();
    let auxiliary = pet.windows(reopen);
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
        if let Some(runtime) = runtime.as_ref() {
            placement::connect(
                &window,
                runtime.clone(),
                initial_preferences.clone(),
                tray_ready,
            );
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
        window.on_focus_change(move |focus| {
            if focus {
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
    let mut attributes = WindowAttributes::default();
    attributes.min_size = Some(Some(size(px(MINIMUM.0), px(MINIMUM.1))));
    attributes.close_on_press = Some(false);
    let main = native_window()
        .id("main")
        .title(move || format!("{} v{}", locale.name(), env!("CARGO_PKG_VERSION")))
        .default_size(size(px(INITIAL.0), px(INITIAL.1)))
        .attributes(attributes)
        .content(content);
    view().child(main).child(auxiliary)
}

/// 托盘使用 NSH 原生菜单并监视同一实例的唤醒与系统自启状态。
fn setup_tray(
    locale: Locale,
    runtime: Arc<Runtime>,
    reopen: impl Fn() + Copy + 'static,
    exit: impl Fn() + Clone + 'static,
    ready: Signal<bool>,
    pet: pet::Pet,
    editor: settings::Editor,
) {
    let enabled = signal(None::<bool>);
    let autostart_runtime = runtime.clone();
    effect(move || {
        let value = enabled.get();
        let runtime = autostart_runtime.clone();
        let toggle = pet.clone();
        let settings = pet.clone();
        let recover = pet.clone();
        let saved = editor.preferences.with(|prefs| prefs.system_notification);
        let write = editor.clone();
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
            MenuItem::new(locale.text("settings.autostart"))
                .checked(value.unwrap_or(false))
                .on_select(move || match runtime.autostart_state().enabled {
                    Some(current) => runtime.set_autostart(!current),
                    None => runtime.reload_autostart(),
                }),
            MenuItem::new(editor.notifications.menu_label(locale, saved))
                .checked(saved)
                .disabled(editor.busy.get())
                .on_select(move || {
                    write.save(PreferencePatch::SystemNotification(
                        !write
                            .preferences
                            .with_untracked(|prefs| prefs.system_notification),
                    ))
                }),
        ];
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
    });
    spawn(async move {
        loop {
            let state = runtime.autostart_state();
            enabled.set(state.enabled);
            if runtime.take_activation() {
                reopen();
            }
            // Linux 桌面可能没有状态托盘，主窗保留普通关闭和恢复入口。
            ready.set(cfg!(any(target_os = "macos", target_os = "windows")));
            timer(Duration::from_millis(400)).await;
        }
    });
}

/// 固定侧栏与内容列共享品牌主题，页面的视图容器保持恒定。
fn shell(session: Session) -> View {
    let Session { page, locale, .. } = session;
    let devices = devices::Devices::new(session.clone(), current_window());
    let brand = image(ui::encoded_image(
        "image/png",
        include_bytes!("../../assets/logo.png"),
    ))
    .app_class("w-9 h-9")
    .label("LokiMetris");
    let mut sidebar = view()
        .app_class("w-20 h-full shrink-0 p-1.5 gap-1 border-r border-border bg-card")
        .child(
            view()
                .app_class("items-center gap-2 py-2")
                .child(brand)
                .child(
                    text(concat!("v", env!("CARGO_PKG_VERSION")))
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
        .child(image(ImageSrc::svg_markup(entry.icon())).app_class("w-[22px] h-[22px]"))
        .child(text(label).app_class("w-full text-center text-xs"))
}
