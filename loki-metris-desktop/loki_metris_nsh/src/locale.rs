//! NSH 统一响应系统语言变化与已保存的应用语言。

use crate::preferences::Preferences;
use nsh_core::{
    element,
    i18n::{self, Translations},
    platform,
};
use std::sync::OnceLock;

/// 原生根和无窗口摘要共享构建时的 NSH 词典。
pub(crate) fn dictionary() -> &'static Translations {
    static DICTIONARY: OnceLock<Translations> = OnceLock::new();
    DICTIONARY.get_or_init(|| {
        Translations::from_json(include_str!(concat!(env!("OUT_DIR"), "/translations.json")))
            .expect("内置 NSH 词典必须可解析")
    })
}

/// 页面与原生菜单都读取 NSH 的实际语言。
#[derive(Clone, Copy)]
pub(crate) struct Locale;

impl Locale {
    /// 首次挂载时恢复已确认的语言设置。
    pub(crate) fn new(settings: &Preferences) -> Self {
        Self.update(settings);
        Self
    }

    /// 只在偏好写入成功后发布新语言。
    pub(crate) fn update(self, settings: &Preferences) {
        i18n::set_locale(settings.locale_override().and_then(platform::Locale::parse));
    }

    /// 中文地区共用简体文案，未覆盖语言使用英文。
    pub(crate) fn code(self) -> &'static str {
        if element::locale().language() == "zh" {
            "zh-CN"
        } else {
            "en-US"
        }
    }

    /// 渲染绑定中读取翻译和有效语言。
    pub(crate) fn text(self, key: &str) -> String {
        nsh_core::t!(key, locale = self.code())
    }

    /// 构造会随界面语言变化的标签。
    pub(crate) fn label(self, key: &'static str) -> impl Fn() -> String + Copy {
        move || self.text(key)
    }

    /// 窗口、托盘和设置页共用词典中的应用名称。
    pub(crate) fn name(self) -> String {
        self.text("application.name")
    }
}
