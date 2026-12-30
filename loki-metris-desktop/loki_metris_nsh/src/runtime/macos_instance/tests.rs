//! 使用临时目录测试直接执行二进制时的互斥和恢复，不接触已安装应用。

use super::*;
use std::sync::Arc;

/// macOS 的临时根经常是链接，测试从真实路径进入。
fn fixture() -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().canonicalize().unwrap();
    (directory, path)
}

/// 手动重开唤醒主实例，登录启动不打扰，退出能重新取得锁。
#[tokio::test]
async fn second_launch_restores_and_shutdown_releases_lock() {
    let (_directory, path) = fixture();
    let instance = acquire(Some(&path), true).unwrap().unwrap();
    assert!(acquire(Some(&path), false).unwrap().is_none());
    let other = path.clone();
    let woke = std::cell::Cell::new(false);
    tokio::select! {
        _ = instance.listen(|| woke.set(true)) => panic!("主实例意外退出"),
        result = tokio::task::spawn_blocking(move || acquire(Some(&other), true)) => {
            assert!(result.unwrap().unwrap().is_none());
        }
    }
    assert!(woke.get());
    drop(instance);
    assert!(acquire(Some(&path), true).unwrap().is_some());
}

/// 拖慢一个客户端或发送错误载荷都不能阻塞新请求。
#[tokio::test]
async fn malformed_and_slow_clients_do_not_wake_or_block() {
    let (_directory, path) = fixture();
    let instance = acquire(Some(&path), true).unwrap().unwrap();
    let socket = path.join("instance/instance.sock");
    let mut slow = UnixStream::connect(&socket).unwrap();
    slow.write_all(b"s").unwrap();
    UnixStream::connect(&socket)
        .unwrap()
        .write_all(b"nope\n")
        .unwrap();
    let count = std::cell::Cell::new(0);
    tokio::select! {
        _ = instance.listen(|| count.set(count.get()+1)) => panic!("主实例意外退出"),
        result = tokio::task::spawn_blocking(move || notify(&socket)) => result.unwrap().unwrap(),
    }
    assert_eq!(count.get(), 1);
}

/// 两个进程同时首次启动时只创建一个实例。
#[test]
fn concurrent_first_launch_has_one_primary() {
    let (_directory, path) = fixture();
    let barrier = Arc::new(std::sync::Barrier::new(2));
    let tasks = [0, 1].map(|_| {
        let barrier = barrier.clone();
        let path = path.clone();
        thread::spawn(move || {
            barrier.wait();
            acquire(Some(&path), false).unwrap()
        })
    });
    let results = tasks.map(|task| task.join().unwrap());
    assert_eq!(results.iter().flatten().count(), 1);
}

/// 私有目录以外的文件和链接原样保留。
#[test]
fn rejects_relative_symlink_and_non_socket_paths() {
    let (_directory, path) = fixture();
    assert!(acquire(Some(Path::new("relative")), true).is_err());
    let directory = private_directory(&path.join("instance")).unwrap();
    let lock = directory.join("instance.lock");
    let other = path.join("unrelated");
    fs::write(&other, b"keep").unwrap();
    std::os::unix::fs::symlink(&other, &lock).unwrap();
    assert!(acquire(Some(&path), true).is_err());
    fs::remove_file(lock).unwrap();
    let socket = directory.join("instance.sock");
    fs::write(&socket, b"keep").unwrap();
    assert!(acquire(Some(&path), true).is_err());
    assert_eq!(fs::read(socket).unwrap(), b"keep");
    assert_eq!(fs::read(other).unwrap(), b"keep");
    let link = path.join("link");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert!(acquire(Some(&link), true).is_err());
}
