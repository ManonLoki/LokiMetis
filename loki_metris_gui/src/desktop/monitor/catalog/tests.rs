//! 覆盖图库筛选在界面语言切换后的重绘。

use super::*;
use crate::preferences::{LanguageChoice, Preferences};
use nsh_core::element::{Root, desktop::window as native_window};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

/// 测试窗口复用生产图库选择器，并通过按钮提交新的界面语言。
#[component]
fn FilterLocaleFixture() -> impl IntoElement {
    let initial = Preferences {
        language: LanguageChoice::Chinese,
        ..Preferences::default()
    };
    let locale = Locale::new(&initial);
    native_window().id("main").content(move || {
        let selected = signal(None::<ImageFormat>);
        view()
            .child(format_filter(locale, selected))
            .child(ui::action("English", Action::Standard, move || {
                locale.update(&Preferences {
                    language: LanguageChoice::English,
                    ..Preferences::default()
                });
            }))
    })
}

/// 已挂载的筛选控件随语言变化更新占位文案。
#[test]
fn gallery_filter_updates_the_visible_label() {
    let config = EngineConfig::new(Root::of::<FilterLocaleFixture>());
    let mut app = Headless::start(config).unwrap();
    app.settle();
    assert!(app.shows("按图片格式筛选"));
    app.press("English").unwrap();
    assert!(app.shows("Filter images by format"));
    assert!(!app.shows("按图片格式筛选"));
}
