//! NSH 持有窗口状态。应用只持久化主题、语言与通知偏好。

use nsh_core::platform::Appearance;

mod storage;
#[cfg(test)]
mod tests;

#[cfg(target_os = "macos")]
pub(crate) use storage::instance_directory;
pub(crate) use storage::{Writer, load, load_from};

/// 语言缺省跟随操作系统；未知系统语言回退到英文。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LanguageChoice {
    /// 跟随系统语言，未知时回退英文。
    #[default]
    System,
    /// 固定中文。
    Chinese,
    /// 固定英文。
    English,
}

/// 展示偏好只接受已确认的选择。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preferences {
    /// 主题选择。
    theme: Appearance,
    /// 语言选择。
    language: LanguageChoice,
    /// 系统通知开关。
    system_notification: bool,
}

impl Preferences {
    /// NSH 启动时直接使用上次确认的系统、浅色或深色外观。
    pub(crate) fn appearance(&self) -> Appearance {
        self.theme
    }

    /// 托盘和设置页都以落盘值为准。
    pub(crate) fn notifications_enabled(&self) -> bool {
        self.system_notification
    }

    /// 设置控件的选中状态与后台写入使用同一组字段。
    pub(crate) fn selected(&self, patch: PreferencePatch) -> bool {
        match patch {
            PreferencePatch::Theme(theme) => self.theme == theme,
            PreferencePatch::Language(language) => self.language == language,
            PreferencePatch::SystemNotification(enabled) => self.system_notification == enabled,
        }
    }

    /// 存储事务和界面成功回执都只替换指定字段。
    pub(crate) fn apply(&mut self, patch: PreferencePatch) {
        match patch {
            PreferencePatch::Theme(theme) => self.theme = theme,
            PreferencePatch::Language(language) => self.language = language,
            PreferencePatch::SystemNotification(enabled) => self.system_notification = enabled,
        }
    }

    /// 显式语言映射为 NSH 的覆盖值，空值恢复跟随系统。
    pub fn locale_override(&self) -> Option<&'static str> {
        match self.language {
            LanguageChoice::Chinese => Some("zh-CN"),
            LanguageChoice::English => Some("en-US"),
            LanguageChoice::System => None,
        }
    }

    /// 白名单格式不反序列化可执行内容，未知或损坏字段使用默认值。
    fn decode(text: &str) -> Self {
        let mut value = Self::default();
        for line in text.lines() {
            let Some((key, field)) = line.split_once('=') else {
                continue;
            };
            match key {
                "theme" => {
                    value.theme = match field {
                        "light" => Appearance::Light,
                        "dark" => Appearance::Dark,
                        _ => Appearance::System,
                    }
                }
                "language" => {
                    value.language = match field {
                        "zh-CN" => LanguageChoice::Chinese,
                        "en-US" => LanguageChoice::English,
                        _ => LanguageChoice::System,
                    }
                }
                "system_notification" => value.system_notification = field == "true",
                _ => {}
            }
        }
        value
    }

    /// 只写当前界面支持的字段。
    fn encode(&self) -> String {
        let theme = match self.theme {
            Appearance::System => "system",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        };
        let language = match self.language {
            LanguageChoice::System => "system",
            LanguageChoice::Chinese => "zh-CN",
            LanguageChoice::English => "en-US",
        };
        format!(
            "theme={theme}\nlanguage={language}\nsystem_notification={}\n",
            self.system_notification
        )
    }
}

/// 每次只提交一个选择，保留并发更新的其他偏好。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreferencePatch {
    /// 修改主题。
    Theme(Appearance),
    /// 修改语言。
    Language(LanguageChoice),
    /// 修改系统通知开关。
    SystemNotification(bool),
}
