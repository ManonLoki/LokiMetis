//! NSH 处理文件地址、内嵌静态图和应用资源。这里只控制来源、大小和 GIF 播放边界。
use super::MAX_SOURCE;
use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::{
    access::file_url_path,
    platform::clipboard::{file_url, image_mime},
};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// 只接收应用生成的本地 URL。按 NSH 加载器的规则解码，再拒绝会被规范化的歧义地址。
fn file_path(source: &str) -> Result<PathBuf, String> {
    if !source.starts_with("file:///") || source.len() > 32 * 1024 {
        return Err("图片来源必须是有界的本地文件 URL".into());
    }
    let path = file_url_path(source).ok_or("图片文件路径无效")?;
    let text = path.to_str().ok_or("图片 URL 不是 UTF-8")?;
    if !path.is_absolute() || text.contains('\0') || file_url(text) != source {
        return Err("图片 URL 不规范".into());
    }
    Ok(platform_path(path))
}

/// Apple 的沙盒和临时目录可能通过这两个固定别名访问。其余链接一律拒绝。
fn platform_path(path: PathBuf) -> PathBuf {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    for (alias, expected) in [("/var", "/private/var"), ("/tmp", "/private/tmp")] {
        if let Ok(rest) = path.strip_prefix(alias)
            && let Ok(target) = fs::read_link(alias)
        {
            let target = if target.is_absolute() {
                target
            } else {
                Path::new("/").join(target)
            };
            if target == Path::new(expected) {
                return Path::new(expected).join(rest);
            }
        }
    }
    path
}

fn regular_path(path: &Path) -> Result<fs::Metadata, String> {
    let mut checked = PathBuf::new();
    for component in path.components() {
        checked.push(component.as_os_str());
        let metadata = fs::symlink_metadata(&checked).map_err(|_| "图片文件不可读取")?;
        if metadata.file_type().is_symlink() {
            return Err(format!("图片路径不能使用符号链接: {}", checked.display()));
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err("图片路径不能使用重解析链接".into());
            }
        }
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| "图片文件不可读取")?;
    if !metadata.is_file() || metadata.len() > MAX_SOURCE as u64 {
        return Err("图片文件不是普通文件或超过限额".into());
    }
    Ok(metadata)
}

/// 对内嵌静态图只检查头部，后续解码交给 NSH。GIF 必须进入独立的播放控制。
pub(super) fn native(source: &str) -> Result<bool, String> {
    if source.starts_with("asset:/") {
        return Ok(true);
    }
    let Some(data) = source.strip_prefix("data:") else {
        return Ok(false);
    };
    let (mime, encoded) = data.split_once(";base64,").ok_or("图片内联格式无效")?;
    let len = encoded.len();
    let padding = usize::from(encoded.ends_with('=')) + usize::from(encoded.ends_with("=="));
    if len > MAX_SOURCE.div_ceil(3) * 4 || len / 4 * 3 > MAX_SOURCE + padding {
        return Err("图片来源超过长度限额".into());
    }
    if mime == "image/gif" {
        return Ok(false);
    }
    if !matches!(
        mime,
        "image/png" | "image/jpeg" | "image/bmp" | "image/webp"
    ) {
        return Err("不支持的内联图片类型".into());
    }
    let prefix = encoded.get(..16).ok_or("图片内联来源不完整")?;
    let header = STANDARD
        .decode(prefix)
        .map_err(|_| "图片 Base64 编码无效")?;
    if image_mime(&header) != Some(mime) {
        return Err("图片内联类型与文件头不符".into());
    }
    Ok(true)
}

/// 静态文件只读文件头，避免为 NSH 即将读取的文件再分配整份缓冲。
pub(super) fn load(source: &str) -> Result<Option<Vec<u8>>, String> {
    if let Some(encoded) = source.strip_prefix("data:image/gif;base64,") {
        if encoded.len() > MAX_SOURCE.div_ceil(3) * 4 {
            return Err("GIF 来源超过长度限额".into());
        }
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|_| "GIF Base64 编码无效")?;
        if bytes.len() > MAX_SOURCE || !bytes.starts_with(b"GIF") {
            return Err("GIF 内联来源无效".into());
        }
        return Ok(Some(bytes));
    }
    let path = file_path(source)?;
    let before = regular_path(&path)?;
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0x20000); // O_NOFOLLOW
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0x100); // O_NOFOLLOW
    }
    let mut file = options.open(&path).map_err(|_| "图片文件不能安全打开")?;
    let opened = file.metadata().map_err(|_| "图片文件信息不可读取")?;
    if !opened.is_file() || opened.len() > MAX_SOURCE as u64 {
        return Err("图片文件不是普通文件或超过限额".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if before.dev() != opened.dev() || before.ino() != opened.ino() {
            return Err("图片文件在读取时发生变化".into());
        }
    }
    #[cfg(not(unix))]
    if before.len() != opened.len() || before.modified().ok() != opened.modified().ok() {
        return Err("图片文件在读取时发生变化".into());
    }

    let mut prefix = [0; 6];
    file.read_exact(&mut prefix)
        .map_err(|_| "图片文件头不完整")?;
    if !prefix.starts_with(b"GIF") {
        return Ok(None);
    }
    let mut bytes = Vec::with_capacity(opened.len() as usize);
    bytes.extend_from_slice(&prefix);
    file.take((MAX_SOURCE + 1 - prefix.len()) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "图片读取失败")?;
    regular_path(&path)?;
    if bytes.len() > MAX_SOURCE {
        return Err("图片来源超过长度限额".into());
    }
    Ok(Some(bytes))
}

#[cfg(test)]
#[path = "source_test.rs"]
mod source_test;
