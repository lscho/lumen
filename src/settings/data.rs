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
}
