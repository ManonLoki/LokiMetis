//! 真实后台owner、store与退出次序回归；测试屏障只在测试或 test-support 构建中存在，GUI 测试经 test-support 复用。

use super::*;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

/// 真实store mutation锁的测试持有者；panic也释放并join自己的线程。
pub struct MutationBlocker {
    /// 放行持锁线程的信号。
    release: Option<mpsc::Sender<()>>,
    /// 持有 mutation 锁的线程。
    worker: Option<JoinHandle<()>>,
}
impl MutationBlocker {
    /// 解除实际值锁，使已经接受的正式store写入继续。
    pub fn release(mut self) {
        self.unblock();
    }
    /// 放行被卡住的保存并等持锁线程退出，保证后续断言看到的是确定状态。
    fn unblock(&mut self) {
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
        if let Some(worker) = self.worker.take() {
            worker.join().expect("test mutation lock holder joins");
        }
    }
}
impl Drop for MutationBlocker {
    /// 测试结束时无论成败都放行并回收线程，避免锁一直被占住。
    fn drop(&mut self) {
        self.unblock();
    }
}
/// 不改变生产调用点，只以测试线程持有与正式保存完全相同的mutex。
pub fn block_pet_mutations(service: &Arc<UsageService>) -> MutationBlocker {
    let store = service.context.agents.clone();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _guard = store
            .value
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = entered_tx.send(());
        let _ = release_rx.recv();
    });
    let blocker = MutationBlocker {
        release: Some(release_tx),
        worker: Some(worker),
    };
    entered_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("actual mutation lock acquired");
    blocker
}
/// 阻塞实际设置锁时，已接受的后台任务仍应出现在登记中。
pub fn pet_background_task_count(service: &UsageService) -> usize {
    service.background.owned_task_count()
}

/// 已接受的事务和界面队列依序完成，重复退出不重复应用增量调整。
#[test]
fn shutdown_flushes_pending_preferences_once_and_rejects_late_writes() {
    use loki_metris_core::{PetLayout, PetPreferenceChange, PetSizeRange};
    let root = tempfile::tempdir().unwrap();
    let service = UsageService::in_test_directory(root.path().to_owned()).unwrap();
    let range = PetSizeRange::for_work_area(1080., PetLayout::Grid);
    let save = service
        .change_pet_preferences(PetPreferenceChange::Locked(true), range)
        .unwrap();
    let plan = || super::super::PetShutdownPlan {
        changes: vec![
            (PetPreferenceChange::Locked(false), range),
            (PetPreferenceChange::ResizeStep(true), range),
        ],
    };
    service.finish_with_pet(plan());
    let accepted = save.blocking_recv().unwrap().unwrap();
    assert!(accepted.pet_window.locked);
    let read =
        || crate::monitor::settings::load_monitor_settings(&root.path().join("monitor")).unwrap();
    let final_state = read();
    assert!(!final_state.pet_window.locked);
    assert!(final_state.pet_window.pet_size > accepted.pet_window.pet_size);
    assert_eq!(final_state.enabled_ai_tools, accepted.enabled_ai_tools);
    assert!(
        service
            .change_pet_preferences(PetPreferenceChange::Locked(true), range)
            .is_err()
    );
    service.finish_with_pet(plan());
    assert_eq!(read().pet_window, final_state.pet_window);
}

/// 退出时写入遇到损坏的配置不能用默认值覆盖现有文件或发布成功修订号。
#[test]
fn shutdown_never_replaces_unreadable_settings() {
    use loki_metris_core::{PetLayout, PetPreferenceChange, PetSizeRange};
    let root = tempfile::tempdir().unwrap();
    let service = UsageService::in_test_directory(root.path().to_owned()).unwrap();
    let config = root.path().join("monitor");
    std::fs::create_dir_all(&config).unwrap();
    let path = crate::monitor::settings::settings_path(&config);
    std::fs::write(&path, b"{").unwrap();
    service.finish_with_pet(super::super::PetShutdownPlan {
        changes: vec![(
            PetPreferenceChange::Locked(true),
            PetSizeRange::for_work_area(1080., PetLayout::Grid),
        )],
    });
    assert_eq!(std::fs::read(path).unwrap(), b"{");
    assert_eq!(service.pet_settings_revision(), 0);
}
