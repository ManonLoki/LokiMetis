//! 应用偏好使用同目录原子替换，窗口线程在收到持久化结果后更新控件。

use super::{PreferencePatch, Preferences};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
};

/// 停止信号排在已接受的写入之后。
enum Command {
    /// 修改偏好字段，并回传实际写入结果。
    Mutate(
        PreferencePatch,
        tokio::sync::oneshot::Sender<Result<PreferencePatch, &'static str>>,
    ),
    /// 停止 worker。
    Stop,
}

/// 只有测试可使用显式内存存储，生产缺路径不能报告落盘成功。
enum Storage {
    /// 写入应用数据目录内的偏好文件。
    File(PathBuf),
    /// 没有可用的数据目录；写入一律失败，保留旧值。
    Unavailable,
    /// 测试中只保存在内存。
    #[cfg(test)]
    Memory,
}

/// 工作线程拥有唯一已提交快照，写入成功后才更新基线并通知 UI。
#[derive(Clone)]
pub struct Writer {
    /// 向 worker 投递命令的有界通道。
    sender: mpsc::SyncSender<Command>,
    /// 已开始退出，不再接受新命令。
    closing: Arc<Mutex<bool>>,
    /// 写入线程句柄，退出时 join。
    thread: Arc<Mutex<Option<thread::JoinHandle<()>>>>,
}

impl Writer {
    /// 明确提交要么获得独立回执，要么同步报告队列不可用，绝不静默丢弃。
    pub fn mutate(
        &self,
        patch: PreferencePatch,
    ) -> Result<tokio::sync::oneshot::Receiver<Result<PreferencePatch, &'static str>>, &'static str>
    {
        let closing = self
            .closing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *closing {
            return Err("preference_writer_unavailable");
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.sender
            .try_send(Command::Mutate(patch, tx))
            .map_err(|_| "preference_writer_unavailable")?;
        Ok(rx)
    }

    /// 原生应用进入不可取消退出阶段后，发送结束信号并等待最后快照完成写入。
    pub fn finish(&self) {
        if let Some(thread) = self.thread.lock().expect("偏好线程锁损坏").take() {
            {
                let mut closing = self
                    .closing
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                *closing = true;
                let _ = self.sender.send(Command::Stop);
            }
            let _ = thread.join();
        }
    }

    /// 测试明确注入初始偏好，与 Shell 的已确认基线保持一致。
    #[cfg(test)]
    pub(crate) fn in_memory(preferences: Preferences) -> Self {
        start_writer(Storage::Memory, preferences)
    }
}

/// 路径采用各平台常见用户目录，没有可用用户根时只保留进程内偏好。
fn path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let root = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let root = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
    root.filter(|root| root.is_absolute())
        .map(|root| root.join("app-loki-metris").join("preferences.txt"))
}

/// 单实例使用独立私有子目录；不改变已有偏好目录的权限。
#[cfg(target_os = "macos")]
pub(crate) fn instance_directory() -> std::io::Result<PathBuf> {
    path()
        .and_then(|path| path.parent().map(|parent| parent.join("instance")))
        .ok_or(std::io::ErrorKind::NotFound.into())
}

/// 有界读取在应用启动的后台任务中完成；后台线程在全部信号处理完毕后释放。
pub fn load() -> (Preferences, Writer) {
    load_from(path())
}

/// 可测试的受限加载器只接受已有应用拥有的偏好路径。
pub(crate) fn load_from(path: Option<PathBuf>) -> (Preferences, Writer) {
    let preferences = path
        .as_ref()
        .and_then(|path| {
            safe_parent(path).ok()?;
            let metadata = fs::symlink_metadata(path).ok()?;
            if !metadata.is_file() || metadata.len() > 4096 {
                return None;
            }
            let mut text = String::new();
            fs::File::open(path)
                .ok()?
                .take(4097)
                .read_to_string(&mut text)
                .ok()?;
            (text.len() <= 4096).then(|| Preferences::decode(&text))
        })
        .unwrap_or_default();
    let writer = start_writer(
        path.map(Storage::File).unwrap_or(Storage::Unavailable),
        preferences.clone(),
    );
    (preferences, writer)
}

/// 单线程读改写字段，失败不修改已提交偏好，不会让后续命令继承失败值。
fn start_writer(storage: Storage, mut committed: Preferences) -> Writer {
    let (sender, receiver) = mpsc::sync_channel::<Command>(16);
    let thread = thread::spawn(move || {
        while let Ok(Command::Mutate(patch, reply)) = receiver.recv() {
            let mut next = committed.clone();
            next.apply(patch);
            let result = match &storage {
                Storage::File(path) => write(path, &next.encode()),
                Storage::Unavailable => Err(std::io::ErrorKind::NotFound.into()),
                #[cfg(test)]
                Storage::Memory => Ok(()),
            };
            if result.is_ok() {
                committed = next;
            }
            let _ = reply.send(result.map(|_| patch).map_err(|_| "preference_save_failed"));
        }
    });
    Writer {
        sender,
        closing: Arc::new(Mutex::new(false)),
        thread: Arc::new(Mutex::new(Some(thread))),
    }
}

/// 同目录临时文件原子替换，拒绝目标符号链接并清理失败临时文件。
fn write(path: &PathBuf, text: &str) -> std::io::Result<()> {
    let parent = path.parent().expect("偏好文件具有父目录");
    safe_parent(path)?;
    fs::create_dir_all(parent)?;
    safe_parent(path)?;
    if fs::symlink_metadata(path).is_ok_and(|metadata| !metadata.is_file()) {
        return Err(std::io::Error::other(
            "preference target must be a regular file",
        ));
    }
    static NEXT_FILE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = NEXT_FILE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temporary = parent.join(format!(
        ".preferences-{}-{sequence}.tmp",
        std::process::id()
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let result = (|| {
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// 父路径必须解析为目录，允许 macOS /var 系统别名；目标文件仍单独拒绝链接。
fn safe_parent(path: &std::path::Path) -> std::io::Result<()> {
    let mut current = PathBuf::new();
    for component in path.parent().expect("偏好文件具有父目录").components() {
        if component == std::path::Component::ParentDir {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        current.push(component.as_os_str());
        // Windows verbatim 前缀单独的 \\?\C: 不是可查询目录，必须等完整根拼好。
        if matches!(component, std::path::Component::Prefix(_)) {
            continue;
        }
        match fs::metadata(&current) {
            Ok(metadata) if !metadata.is_dir() => {
                return Err(std::io::Error::other(
                    "preference ancestors must be real directories",
                ));
            }
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}
