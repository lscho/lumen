use crate::app::state::Workbench;
use crate::app::window_spec::confirm_dialog_window_id;
use crate::app::window_spec::settings_window_id;
use crate::app::window_spec::template_picker_window_id;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DeleteTarget {
    Category(String),
    Template(String),
    Channel(String),
    CanvasSelection,
}

impl Workbench {
    pub(crate) fn request_delete(&mut self, target: DeleteTarget) {
        if target == DeleteTarget::CanvasSelection && self.canvas_scene.selected_ids.is_empty() {
            return;
        }
        self.confirm_parent = match target {
            DeleteTarget::Channel(_) => settings_window_id(),
            DeleteTarget::Category(_) | DeleteTarget::Template(_) => {
                if self.show_template {
                    template_picker_window_id()
                } else {
                    cpui::Window::MAIN
                }
            }
            DeleteTarget::CanvasSelection => cpui::Window::MAIN,
        };
        self.pending_delete = Some(target);
        self.raise_windows.push(confirm_dialog_window_id());
    }

    pub(crate) fn delete_prompt_template_by_id(&mut self, id: &str) {
        if let Some(index) = self
            .store
            .state
            .templates
            .iter()
            .position(|template| template.id == id)
        {
            self.store.state.templates.remove(index);
            self.store.persist();
        }
    }

    pub(crate) fn delete_channel_by_id(&mut self, id: &str) {
        let Some(index) = self
            .store
            .state
            .channels
            .iter()
            .position(|channel| channel.id == id)
        else {
            return;
        };
        let removed = self.store.state.channels.remove(index);
        if self.channel == removed.name {
            self.channel = self
                .store
                .state
                .channels
                .first()
                .map(|channel| channel.name.clone())
                .unwrap_or_default();
        }
        if self.key_channel_id == id {
            self.show_key_dialog = false;
            self.key_value.clear();
        }
        if self.editing_interface_id.as_deref() == Some(id) {
            self.show_interface_form = false;
            self.editing_interface_id = None;
            self.interface_form_notice = None;
            self.interface_key.clear();
        }
        self.normalize_model_for_channel();
        self.normalize_resolution_for_channel();
        self.settings_notice = Some(format!("已删除接口：{}", removed.name));
        self.save();
    }

    pub(crate) fn confirm_delete_details(&self) -> Option<(String, String)> {
        match self.pending_delete.as_ref()? {
            DeleteTarget::Category(name) => {
                let fallback = self
                    .store
                    .state
                    .prompt_categories
                    .iter()
                    .find(|c| *c != name)
                    .cloned()
                    .unwrap_or_else(|| "未分类".into());
                let count = self
                    .store
                    .state
                    .templates
                    .iter()
                    .filter(|t| &t.category == name)
                    .count();
                Some((
                    format!("确定删除分类「{name}」吗？"),
                    format!(
                        "该分类下的 {count} 个提示词模板不会被删除，将自动移入「{fallback}」分类。"
                    ),
                ))
            }
            DeleteTarget::Template(id) => {
                let template = self.store.state.templates.iter().find(|t| &t.id == id)?;
                Some((
                    format!("确定删除模板「{}」吗？", template.name),
                    "该提示词模板将被永久删除，此操作无法撤销。".into(),
                ))
            }
            DeleteTarget::Channel(id) => {
                let channel = self.store.state.channels.iter().find(|c| &c.id == id)?;
                Some((
                        format!("确定删除接口「{}」吗？", channel.name),
                        "该接口的配置将从列表中移除；若它是当前默认接口，将自动切换到剩余的第一个接口。".into(),
                    ))
            }
            DeleteTarget::CanvasSelection => {
                let count = self.canvas_scene.selected_ids.len();
                if count == 0 {
                    return None;
                }
                Some((
                    format!("确定删除画布中选中的 {count} 个节点吗？"),
                    "原图文件会保留在本地，不会从磁盘删除；删除后可通过撤销（⌘Z）恢复。".into(),
                ))
            }
        }
    }

    pub(crate) fn perform_pending_delete(&mut self) {
        match self.pending_delete.take() {
            Some(DeleteTarget::Category(name)) => self.delete_prompt_category(&name),
            Some(DeleteTarget::Template(id)) => self.delete_prompt_template_by_id(&id),
            Some(DeleteTarget::Channel(id)) => self.delete_channel_by_id(&id),
            Some(DeleteTarget::CanvasSelection) if !self.canvas_scene.selected_ids.is_empty() => {
                let before = self.canvas_scene.clone();
                self.canvas_scene.remove_selection();
                self.commit_canvas_change(before);
            }
            Some(DeleteTarget::CanvasSelection) | None => {}
        }
    }
}
