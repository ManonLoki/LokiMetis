//! Rust 直接启动和 NSH CLI 使用同一份应用清单。只读取编译时嵌入的内容。

use nsh_core::{JsonValue, desktop::ApplicationOptions, element::Root, platform::AppInfo};
use std::sync::LazyLock;

static MANIFEST: LazyLock<JsonValue> = LazyLock::new(|| {
    include_str!("../../nsh.json")
        .parse()
        .expect("nsh.json 必须是有效 JSON")
});

/// 正式实例的登录项和持久目录使用应用标识。隔离实例可另指定存储标识。
pub(crate) fn id() -> &'static str {
    MANIFEST["id"].as_str().expect("缺少 NSH 应用标识")
}

/// 平台宿主和默认语言显示应用清单中的名称。
pub(crate) fn name() -> &'static str {
    MANIFEST["name"].as_str().expect("缺少 NSH 应用名称")
}

/// 清单和 Cargo 使用同一版本号，前导 v 留给页面。
pub(crate) fn version() -> &'static str {
    MANIFEST["version"].as_str().expect("缺少 NSH 应用版本")
}

/// Windows 和 Linux 使用 NSH 进程间转发，macOS 通过 Launch Services 激活。
#[cfg(any(windows, target_os = "linux", test))]
pub(crate) fn single_instance() -> bool {
    MANIFEST["singleInstance"]
        .as_bool()
        .expect("缺少 NSH 单实例配置")
}

/// 宿主和测试都加载同一主题及字体资源。
pub(crate) fn configure_root(root: Root) -> Root {
    let tokens =
        nsh_base::tokens_of(Some(include_str!("../theme.json"))).expect("内置 NSH 主题必须可解析");
    let options = ApplicationOptions::from_json(&MANIFEST["application"])
        .expect("nsh.json 中的应用生命周期配置无效");
    let mut info = AppInfo::from_json(&MANIFEST);
    info.development = cfg!(debug_assertions);
    let app_id = root.app_id_ref().unwrap_or_else(|| id()).to_owned();
    info.id = Some(app_id.clone());
    root.app_id(app_id)
        .app_info(info)
        .application(options)
        .tokens(tokens)
        .translations(crate::locale::dictionary().clone())
        .font(&include_bytes!("../assets/fonts/Geist-Regular.ttf")[..])
        .font(&include_bytes!("../assets/fonts/Geist-SemiBold.ttf")[..])
        .font(&include_bytes!("../assets/fonts/Geist-Bold.ttf")[..])
        .font(&include_bytes!("../assets/fonts/GeistMono-Regular.ttf")[..])
        .font(&include_bytes!("../assets/fonts/GeistMono-SemiBold.ttf")[..])
}

/// 直接启动与无头测试使用相同的产品身份，隔离目录不能覆盖正式会话。
#[test]
fn native_root_matches_the_manifest_and_preserves_isolation() {
    assert_eq!(version(), env!("CARGO_PKG_VERSION"));
    assert_eq!(MANIFEST["rust"], env!("CARGO_PKG_NAME"));
    assert!(single_instance());
    for identity in [None, Some("org.example.test-instance")] {
        let root = Root::of::<crate::App>();
        let root = configure_root(match identity {
            Some(value) => root.app_id(value),
            None => root,
        });
        let info = root.app_info_ref().unwrap();
        assert_eq!(info.id.as_deref(), Some(identity.unwrap_or_else(|| id())));
        assert_eq!(info.id.as_deref(), root.app_id_ref());
        assert_eq!(info.version.as_deref(), Some(version()));
        assert_eq!(info.name.as_deref(), Some(name()));
        assert_eq!(info.development, cfg!(debug_assertions));
        assert_eq!(
            root.application_ref().unwrap().quit_mode,
            nsh_core::desktop::QuitMode::Explicit
        );
    }
}
