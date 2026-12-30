//! 仅识别本程序旧版写出的精确登录项。新注册一律交给 NSH。

use crate::{manifest, runtime::AUTOSTART_ARGUMENT};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

/// NSH 的 macOS 登录项与旧 LaunchAgent 分开管理，旧 Linux 文件没有 TryExec。
/// 仅显式关闭时移除已确认属于当前副本的旧文件。隔离测试不读取用户目录。
pub(super) fn registered(disable: bool) -> io::Result<bool> {
    if cfg!(test) {
        return Ok(false);
    }
    let Some(home) = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    else {
        return Ok(false);
    };
    let app_id = manifest::id();
    #[cfg(target_os = "macos")]
    let path = home
        .join("Library/LaunchAgents")
        .join(format!("{app_id}.plist"));
    #[cfg(target_os = "linux")]
    let path = home
        .join(".config/autostart")
        .join(format!("{app_id}.desktop"));
    inspect(&path, &std::env::current_exe()?, disable)
}

/// 外部编辑、软链接、超长或其他副本的文件都不归此兼容入口处置。
fn inspect(path: &Path, program: &Path, disable: bool) -> io::Result<bool> {
    let Some(program) = program.to_str() else {
        return Ok(false);
    };
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() || metadata.len() > 8192 || path.canonicalize()? != path {
        return Ok(false);
    }
    let mut text = String::new();
    fs::File::open(path)?.take(8193).read_to_string(&mut text)?;
    if text.len() as u64 != metadata.len() || text != expected_entry(program) {
        return Ok(false);
    }
    if disable {
        fs::remove_file(path)?;
    }
    Ok(!disable)
}

/// 旧版应用身份、唯一的启动路径和登录参数都需要匹配。
#[cfg(target_os = "macos")]
fn expected_entry(program: &str) -> String {
    let app_id = manifest::id();
    let program = program
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n  <dict>\n  <key>Label</key>\n  <string>{app_id}</string>\n  \
         <key>AssociatedBundleIdentifiers</key>\n  <array><string>{app_id}</string></array>\n  \
         <key>ProgramArguments</key>\n  <array><string>{program}</string><string>{AUTOSTART_ARGUMENT}</string></array>\n  \
         <key>RunAtLoad</key>\n  <true/>\n  </dict>\n</plist>"
    )
}

/// 仅匹配旧版完整 XDG 条目，保留系统禁用标记与 NSH 写入的条目。
#[cfg(target_os = "linux")]
fn expected_entry(program: &str) -> String {
    let app_id = manifest::id();
    format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName={app_id}\nComment={app_id} startup script\n\
         Exec={program} {AUTOSTART_ARGUMENT}\nStartupNotify=false\nTerminal=false"
    )
}

/// 验证识别和撤销只触及当前副本原样写入的普通文件。
#[test]
fn only_disable_a_matching_unmodified_entry() {
    let temporary = tempfile::tempdir().unwrap();
    let directory = temporary.path().canonicalize().unwrap();
    let entry = directory.join("login");
    let program = Path::new("/Applications/A & B.app/Contents/MacOS/LokiMetris");
    let expected = expected_entry(program.to_str().unwrap());
    #[cfg(target_os = "macos")]
    assert!(expected.contains("A &amp; B.app"));
    for other in [
        format!("custom\n{expected}"),
        format!("{expected}\n"),
        expected.replace(AUTOSTART_ARGUMENT, "--other"),
    ] {
        fs::write(&entry, &other).unwrap();
        assert!(!inspect(&entry, program, true).unwrap());
        assert_eq!(fs::read_to_string(&entry).unwrap(), other);
    }
    fs::write(&entry, &expected).unwrap();
    let link = directory.join("link");
    std::os::unix::fs::symlink(&entry, &link).unwrap();
    assert!(!inspect(&link, program, true).unwrap());
    assert!(link.is_symlink());
    assert!(!inspect(&entry, Path::new("/other"), true).unwrap());
    assert!(inspect(&entry, program, false).unwrap());
    assert!(entry.exists());
    assert!(!inspect(&entry, program, true).unwrap());
    assert!(!entry.exists());
}
