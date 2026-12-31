use crate::app::config::sanitize_appearance_key;
use crate::app::config::sanitize_concurrency;
use crate::app::state::Workbench;

impl Workbench {
    pub(crate) fn backup_library(&mut self) {
        match self.store.backup_library(&self.db.path) {
            Ok(path) => self.settings_notice = Some(format!("已备份到 {}", path.display())),
            Err(error) => self.settings_notice = Some(error),
        }
    }

    pub(crate) fn restore_latest_backup(&mut self) {
        match self.store.restore_latest_backup(&self.db.path) {
            Ok(path) => {
                let state = self.store.state.clone();
                self.prompt = state.last_prompt;
                self.model = state.last_model;
                self.aspect_ratio = state.last_aspect_ratio;
                self.resolution = state.last_resolution;
                self.custom_ratio_w = state.last_custom_ratio_w;
                self.custom_ratio_h = state.last_custom_ratio_h;
                self.quantity = state.last_quantity;
                self.appearance = sanitize_appearance_key(&state.appearance);
                self.generation_concurrency = sanitize_concurrency(state.generation_concurrency);
                self.normalize_model_for_channel();
                self.normalize_resolution_for_channel();
                self.sync_storage_dir_inputs();
                self.refresh_size();
                self.save();
                self.settings_notice = Some(format!("已恢复 {}", path.display()));
            }
            Err(error) => self.settings_notice = Some(error),
        }
    }

    /// 切换界面外观（浅色 / 深色 / 跟随系统）并立即持久化；实际生效由帧首统一同步。
    pub(crate) fn set_appearance_key(&mut self, key: &str) {
        let key = sanitize_appearance_key(key);
        if self.appearance == key {
            return;
        }
        self.appearance = key;
        self.save();
    }

    /// 设置全局生图并发上限（1–10）并立即持久化。
    pub(crate) fn set_generation_concurrency(&mut self, value: usize) {
        let value = sanitize_concurrency(value);
        if self.generation_concurrency == value {
            return;
        }
        self.generation_concurrency = value;
        self.save();
    }

    /// 当前全局生图并发上限（防御异常值）。
    pub(crate) fn generation_concurrency_limit(&self) -> usize {
        sanitize_concurrency(self.generation_concurrency)
    }
}
