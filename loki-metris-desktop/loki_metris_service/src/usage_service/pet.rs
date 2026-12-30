//! 桌宠字段级提交与其它监控设置共享串行缓存，操作独立于窗口生存期。

use super::UsageService;
use crate::monitor::settings::MonitorSettings;
use loki_metris_core::{HookError, PetPreferenceChange, PetSizeRange};
use std::sync::atomic::Ordering;
use tokio::sync::oneshot;

/// 原生退出前从仍存活的窗口取出的最终意图，收尾只消费自身字段。
#[derive(Default)]
pub struct PetShutdownPlan {
    /// 尚未交给后台owner的串行字段意图。
    pub changes: Vec<(PetPreferenceChange, PetSizeRange)>,
}

impl UsageService {
    /// 只在实际修改桌宠偏好时增加版本，不触发 Agent 选择或用量重查。
    pub fn pet_settings_revision(&self) -> u64 {
        self.context.agents.pet_revision.load(Ordering::Acquire)
    }
    /// 接受字段意图后由现有后台owner保证落盘及退出收尾。
    pub fn change_pet_preferences(
        &self,
        change: PetPreferenceChange,
        range: PetSizeRange,
    ) -> Result<oneshot::Receiver<Result<MonitorSettings, HookError>>, &'static str> {
        let runtime = self
            .runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if runtime.is_none() {
            return Err("usage_service_closed");
        }
        let store = self.context.agents.clone();
        let (tx, rx) = oneshot::channel();
        self.background
            .spawn_blocking("pet-settings-mutation", move |_| {
                let _ = tx.send(store.save_pet_blocking(change, range));
            })?;
        drop(runtime);
        Ok(rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loki_metris_core::{AiTool, PetLayout};
    /// 桌宠修改保留目录和空启用集合，随后Agent修改读取同一完整缓存。
    #[test]
    fn pet_mutations_merge_latest_fields_and_do_not_reenable_agents() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("monitor");
        crate::monitor::settings::update_monitor_settings(&config, |settings| {
            settings.enabled_ai_tools.clear();
            settings.hook_directories.codex = "/fixture/codex".into();
        })
        .unwrap();
        let service = UsageService::in_test_directory(root.path().to_owned()).unwrap();
        let range = PetSizeRange::for_work_area(1080., PetLayout::Grid);
        let changed = service
            .change_pet_preferences(PetPreferenceChange::Locked(true), range)
            .unwrap()
            .blocking_recv()
            .unwrap()
            .unwrap();
        assert!(changed.pet_window.locked);
        assert!(changed.enabled_ai_tools.is_empty());
        assert_eq!(changed.hook_directories.codex, "/fixture/codex");
        service
            .change_pet_preferences(PetPreferenceChange::AlwaysOnTop(false), range)
            .unwrap()
            .blocking_recv()
            .unwrap()
            .unwrap();
        let current = service
            .save_enabled_ai_tools(vec![AiTool::Cursor])
            .unwrap()
            .blocking_recv()
            .unwrap()
            .unwrap();
        assert!(current.pet_window.locked);
        assert!(!current.pet_window.always_on_top);
        assert_eq!(service.pet_settings_revision(), 2);
        service.finish();
    }
    /// 损坏配置只能用于展示回退，提交失败不把默认配置写回磁盘。
    #[test]
    fn invalid_pet_settings_are_not_repaired_with_default_agents() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("monitor");
        std::fs::create_dir_all(&config).unwrap();
        let path = crate::monitor::settings::settings_path(&config);
        std::fs::write(&path, b"{broken").unwrap();
        let service = UsageService::in_test_directory(root.path().to_owned()).unwrap();
        let work = service
            .change_pet_preferences(
                PetPreferenceChange::Locked(true),
                PetSizeRange::for_work_area(1080., PetLayout::Grid),
            )
            .unwrap();
        assert!(work.blocking_recv().unwrap().is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"{broken");
        assert_eq!(service.pet_settings_revision(), 0);
        service.finish();
    }
}

#[cfg(test)]
mod idempotent_preference_tests {
    use super::*;
    /// 相同偏好不替换文件或发布版本。切换后再恢复应各提交一次。
    #[test]
    fn only_changed_preferences_replace_the_file_and_publish_revisions() {
        let root = tempfile::tempdir().unwrap();
        let service = UsageService::in_test_directory(root.path().to_owned()).unwrap();
        let range = PetSizeRange::for_work_area(1080., loki_metris_core::PetLayout::Grid);
        let (a, b) = (true, false);
        let save = |locked| {
            service
                .change_pet_preferences(PetPreferenceChange::Locked(locked), range)
                .unwrap()
                .blocking_recv()
                .unwrap()
                .unwrap()
        };
        save(a);
        let path = crate::monitor::settings::settings_path(&root.path().join("monitor"));
        let mut payload: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        payload["futureFixtureField"] = serde_json::json!("preserve unchanged file bytes");
        let original = serde_json::to_vec(&payload).unwrap();
        std::fs::write(&path, &original).unwrap();
        for _ in 0..4 {
            assert_eq!(save(a).pet_window.locked, a);
        }
        assert_eq!(
            service.pet_settings_revision(),
            1,
            "an unchanged setting must not publish new revisions"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            original,
            "noop must not replace file bytes"
        );
        save(b);
        save(a);
        assert_eq!(service.pet_settings_revision(), 3);
        assert_eq!(
            crate::monitor::settings::load_monitor_settings(&root.path().join("monitor"))
                .unwrap()
                .pet_window
                .locked,
            a
        );
        service.finish();
    }

    /// 实际保存从最新磁盘合并，不能把缓存中的旧Pet窗口或Agent/目录字段带回。
    #[test]
    fn preference_commit_and_noop_refresh_cache_from_latest_disk_fields() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("monitor");
        let service = UsageService::in_test_directory(root.path().to_owned()).unwrap();
        let read = || {
            service
                .monitor_settings()
                .unwrap()
                .blocking_recv()
                .unwrap()
                .unwrap()
        };
        let before = read();
        assert!(
            !before.enabled_ai_tools.is_empty(),
            "precondition: cache starts with old agent fields"
        );
        crate::monitor::settings::update_monitor_settings(&config, |settings| {
            settings.enabled_ai_tools.clear();
            settings.hook_directories.codex = "/fixture/fresh".into();
            settings.pet_window.locked = true;
        })
        .unwrap();
        let range = PetSizeRange::for_work_area(1080., loki_metris_core::PetLayout::Grid);
        let saved = service
            .change_pet_preferences(PetPreferenceChange::AlwaysOnTop(false), range)
            .unwrap()
            .blocking_recv()
            .unwrap()
            .unwrap();
        assert!(saved.enabled_ai_tools.is_empty());
        assert_eq!(saved.hook_directories.codex, "/fixture/fresh");
        let cached = read();
        assert!(
            cached.enabled_ai_tools.is_empty(),
            "successful commit must update the actual cache"
        );
        assert_eq!(cached.hook_directories.codex, "/fixture/fresh");
        assert!(cached.pet_window.locked);
        assert!(!cached.pet_window.always_on_top);
        // 只改变工具和目录，再次提交相同偏好。
        crate::monitor::settings::update_monitor_settings(&config, |settings| {
            settings.enabled_ai_tools = vec![loki_metris_core::AiTool::Cursor];
            settings.hook_directories.codex = "/fixture/noop-fresh".into();
        })
        .unwrap();
        let saved = service
            .change_pet_preferences(PetPreferenceChange::AlwaysOnTop(false), range)
            .unwrap()
            .blocking_recv()
            .unwrap()
            .unwrap();
        assert_eq!(saved.hook_directories.codex, "/fixture/noop-fresh");
        let cached = read();
        assert_eq!(
            cached.enabled_ai_tools,
            vec![loki_metris_core::AiTool::Cursor],
            "noop must refresh the actual cache too"
        );
        assert_eq!(cached.hook_directories.codex, "/fixture/noop-fresh");
        assert!(cached.pet_window.locked);
        assert!(!cached.pet_window.always_on_top);
        assert_eq!(
            service.pet_settings_revision(),
            1,
            "unrelated fields do not change the preference revision"
        );
        service.finish();
    }
}
