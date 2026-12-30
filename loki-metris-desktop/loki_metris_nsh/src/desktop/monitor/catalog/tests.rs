//! 覆盖图库筛选在界面语言切换后的重绘。

use super::*;
use crate::preferences::{LanguageChoice, PreferencePatch, Preferences};
use nsh_core::element::{Root, desktop::window as native_window};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

/// 测试窗口复用生产图库选择器，并通过按钮提交新的界面语言。
#[component]
fn FilterLocaleFixture() -> impl IntoElement {
    let mut initial = Preferences::default();
    initial.apply(PreferencePatch::Language(LanguageChoice::Chinese));
    let locale = Locale::new(&initial);
    native_window().id("main").content(move || {
        let selected = signal(None::<ImageFormat>);
        view()
            .child(format_filter(locale, selected))
            .child(controls::action("English", Action::Standard, move || {
                let mut english = Preferences::default();
                english.apply(PreferencePatch::Language(LanguageChoice::English));
                locale.update(&english);
            }))
            .child(controls::action("System", Action::Standard, move || {
                locale.update(&Preferences::default());
            }))
    })
}

/// 已挂载的筛选控件随语言变化更新占位文案。
#[test]
fn gallery_filter_updates_the_visible_label() {
    let root = crate::manifest::configure_root(Root::of::<FilterLocaleFixture>());
    let mut config = EngineConfig::new(root);
    config.environment.locale = nsh_core::platform::Locale::parse("zh-Hant-TW").unwrap();
    let mut app = Headless::start(config).unwrap();
    app.settle();
    assert!(app.shows("按图片格式筛选"));
    app.press("English").unwrap();
    assert!(app.shows("Filter images by format"));
    assert!(!app.shows("按图片格式筛选"));
    app.press("System").unwrap();
    assert!(app.shows("按图片格式筛选"));
}
