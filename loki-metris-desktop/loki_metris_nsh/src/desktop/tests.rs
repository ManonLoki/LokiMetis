//! 用真实 NSH 窗口模型检查路由切换及辅助树上的显示范围。

use crate::{App, locale::dictionary};
use nsh_core::{element::Root, platform::Os, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

/// 用真实 Rust 窗口与导航测试 ID 点击，覆盖后台页面不可见及设置窗口打开。
#[test]
fn native_navigation_retains_one_visible_page_and_opens_pet_settings() {
    let mut config = EngineConfig::new(crate::manifest::configure_root(Root::of::<App>()));
    config.environment.os = Os::Windows;
    config.environment.locale = nsh_core::platform::Locale::parse("en-GB").unwrap();
    config.viewport = size(px(1440.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    app.settle();
    let translate = |key| dictionary().translate("en-GB", key, &[]);
    let appearance = translate("settings.appearance_detail");
    let devices = translate("devices.subtitle");
    assert!(app.window_ids().unwrap().contains(&"main".to_owned()));
    assert!(!app.shows(&appearance));
    app.press("id:nav-devices").unwrap();
    assert!(app.shows(&devices));
    assert!(!app.shows(&appearance));
    app.press("id:nav-settings").unwrap();
    assert!(app.shows(&appearance));
    assert!(!app.shows(&devices));
    app.press("id:pet-settings-open").unwrap();
    assert!(
        app.window_ids()
            .unwrap()
            .contains(&"pet-settings".to_owned())
    );
}

/// 使用生产主窗配置，测试平台只调整原生窗口，不创建业务服务。
#[component]
fn PlacementFixture() -> impl IntoElement {
    super::main_window(true).content(|| {
        let window = nsh_core::element::desktop::current_window();
        view()
            .test_id("resize")
            .on_press(move || {
                window.set_bounds(nsh_core::desktop::WindowFrame {
                    x: Some(px(34.0)),
                    y: Some(px(48.0)),
                    width: Some(px(1010.0)),
                    height: Some(px(688.0)),
                    ..Default::default()
                });
            })
            .child(text("Resize"))
    })
}

/// 两次初始化共享 NSH 内存存储，验证原生保存和还原的尺寸、坐标。
#[test]
fn nsh_restores_the_main_window_between_sessions() {
    let storage = nsh_testing::MemoryStorage::new([]);
    let start = || {
        let mut config = EngineConfig::new(crate::manifest::configure_root(Root::of::<PlacementFixture>()));
        config.environment.os = Os::MacOs;
        config.viewport = size(px(1440.0), px(900.0));
        config.storage = Some(storage.clone());
        let mut app = Headless::start(config).unwrap();
        app.settle();
        app
    };
    let mut app = start();
    app.press("id:resize").unwrap();
    let saved = app.window_state("main").unwrap().unwrap().placement;
    assert_eq!(saved.bounds.size, size(px(1010.0), px(688.0)));
    drop(app);
    assert!(!storage.entries().is_empty());
    let mut reopened = start();
    let restored = reopened.window_state("main").unwrap().unwrap().placement;
    assert_eq!(restored, saved);
}
