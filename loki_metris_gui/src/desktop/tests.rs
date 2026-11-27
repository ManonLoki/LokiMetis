//! 用真实 NSH 窗口模型检查路由切换及辅助树上的显示范围。

use crate::{App, preferences::Preferences};
use nsh_core::{element::Root, platform::Os, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

/// 用真实 Rust 窗口与导航测试 ID 点击，覆盖后台页面不可见及设置窗口打开。
#[test]
fn native_navigation_retains_one_visible_page_and_opens_pet_settings() {
    let mut config = EngineConfig::new(super::configure_root(Root::of::<App>()));
    config.environment.os = Os::Windows;
    config.viewport = size(px(1440.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    app.settle();
    let locale = Preferences::default().locale();
    let translate = |key| rust_i18n::t!(key, locale = locale).into_owned();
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
