//! Launch Services 以外直接执行二进制时，补足 macOS 的互斥和唤醒。
//! 私有套接字只接收固定的窗口恢复请求。NSH 持有异步任务，退出时一并取消。

use crate::preferences;
use futures::{StreamExt, stream::FuturesUnordered};
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Component, Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net,
    time::timeout,
};

#[cfg(test)]
mod tests;

const TIMEOUT: Duration = Duration::from_millis(800);
const MAX_CLIENTS: usize = 8;

/// 锁文件不随套接字删除，避免并发启动取得不同的文件锁。
pub(super) struct Instance {
    _lock: File,
    listener: UnixListener,
}

/// 保护同一个数据根。使用应用标识之外的隔离数据根时仍可并行运行。
pub(super) fn acquire(data: Option<&Path>, activate: bool) -> io::Result<Option<Instance>> {
    let directory = match data {
        Some(directory) => directory.join("instance"),
        None => preferences::instance_directory()?,
    };
    let directory = private_directory(&directory)?;
    let path = directory.join("instance.lock");
    if fs::symlink_metadata(&path).is_ok_and(|metadata| !metadata.is_file()) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&path)?;
    let opened = lock.metadata()?;
    let named = fs::symlink_metadata(&path)?;
    if !named.is_file() || opened.dev() != named.dev() || opened.ino() != named.ino() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let socket = directory.join("instance.sock");
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) => {
                if !activate || notify(&socket).is_ok() {
                    return Ok(None);
                }
                if Instant::now() >= deadline {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
    match fs::symlink_metadata(&socket) {
        Ok(metadata) if metadata.file_type().is_socket() => fs::remove_file(&socket)?,
        Ok(_) => return Err(io::ErrorKind::InvalidInput.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;
    Ok(Some(Instance {
        _lock: lock,
        listener,
    }))
}

impl Instance {
    /// 多个慢连接共享 NSH 的异步运行时，不保留轮询线程。
    pub(super) async fn listen(&self, reopen: impl Fn()) {
        let listener = self
            .listener
            .try_clone()
            .and_then(net::UnixListener::from_std);
        let Ok(listener) = listener else {
            tracing::warn!(event = "instance_listener_unavailable");
            return;
        };
        let mut clients = FuturesUnordered::new();
        loop {
            tokio::select! {
                result = listener.accept(), if clients.len() < MAX_CLIENTS => {
                    let Ok((socket, _)) = result else { return };
                    clients.push(timeout(TIMEOUT, respond(socket)));
                }
                result = clients.next(), if !clients.is_empty() => {
                    if matches!(result, Some(Ok(Ok(())))) {
                        reopen();
                    }
                }
            }
        }
    }
}

/// 只有完整、固定的请求触发显示窗口。
async fn respond(mut socket: net::UnixStream) -> io::Result<()> {
    let mut bytes = [0; 6];
    let mut offset = 0;
    while offset < 5 {
        let read = socket.read(&mut bytes[offset..]).await?;
        offset += read;
        if read == 0 || !b"show\n".starts_with(&bytes[..offset]) {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    socket.write_all(b"ok\n").await
}

/// 第二个进程必须收到主实例的回执才退出。
fn notify(path: &Path) -> io::Result<()> {
    let mut socket = UnixStream::connect(path)?;
    socket.set_read_timeout(Some(TIMEOUT))?;
    socket.set_write_timeout(Some(TIMEOUT))?;
    socket.write_all(b"show\n")?;
    let mut ack = [0; 3];
    socket.read_exact(&mut ack)?;
    if ack != *b"ok\n" {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

/// 检查每一级目录，拒绝链接、父目录跳转和对其他用户开放的套接字目录。
fn private_directory(directory: &Path) -> io::Result<PathBuf> {
    if !directory.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut current = PathBuf::new();
    for part in directory.components() {
        if part == Component::ParentDir {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        current.push(part);
        if !matches!(part, Component::Normal(_)) {
            continue;
        }
        let metadata = match fs::symlink_metadata(&current) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if let Err(error) = fs::DirBuilder::new().mode(0o700).create(&current)
                    && error.kind() != io::ErrorKind::AlreadyExists
                {
                    return Err(error);
                }
                fs::symlink_metadata(&current)?
            }
            Err(error) => return Err(error),
        };
        if !metadata.is_dir() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
    }
    if fs::metadata(directory)?.permissions().mode() & 0o077 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    directory.canonicalize()
}
