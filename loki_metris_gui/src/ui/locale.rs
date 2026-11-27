//! 界面的固定文案继续使用已有双语词典，选择变化由信号传播。

use crate::preferences::Preferences;
use nsh_core::prelude::*;

/// 保留当前有效语言并为控件提供绑定。
#[derive(Clone, Copy)]
pub(crate) struct Locale(Signal<&'static str>);

impl Locale {
    /// 初始化有效语言，跟随系统时采用系统语言回退规则。
    pub(crate) fn new(settings: &Preferences) -> Self {
        Self(signal(settings.locale()))
    }

    /// 只在偏好写入成功后发布新语言。
    pub(crate) fn update(self, settings: &Preferences) {
        self.0.set(settings.locale());
    }

    /// 返回本次可见的词典标识。
    pub(crate) fn code(self) -> &'static str {
        self.0.get()
    }

    /// 渲染绑定中读取翻译和有效语言。
    pub(crate) fn text(self, key: &str) -> String {
        let code = self.code();
        rust_i18n::t!(key, locale = code).into_owned()
    }

    /// 构造会随界面语言变化的标签。
    pub(crate) fn label(self, key: &'static str) -> impl Fn() -> String + Copy {
        move || self.text(key)
    }

    /// 固定品牌名称随语言切换。
    pub(crate) fn name(self) -> &'static str {
        if self.code() == "zh-CN" {
            "诡秘神谕"
        } else {
            "LokiMetris"
        }
    }
}
