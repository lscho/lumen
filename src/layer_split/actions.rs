use cpui::FileDialog;
use cpui::Ui;

use crate::app::state::Workbench;
use crate::layer_split::LAYER_SPLIT_DIR_DIALOG;
use crate::layer_split::LAYER_SPLIT_PSD_DIALOG;
use crate::layer_split::LAYER_SPLIT_SOURCE_DIALOG;
use crate::layer_split::LayerPreviewMode;
use crate::layer_split::LayerUiAction;

impl Workbench {
    pub(crate) fn apply_layer_ui_action(&mut self, action: LayerUiAction, ui: &mut Ui<'_>) {
        match action {
            LayerUiAction::PickSource => {
                if !self.layer_split.busy {
                    ui.show_file_dialog(
                        LAYER_SPLIT_SOURCE_DIALOG,
                        FileDialog::open_file()
                            .title("选择要拆层的普通图片")
                            .filter("图片", &["png", "jpg", "jpeg", "webp"]),
                    );
                }
            }
            LayerUiAction::UseCanvasImage => {
                if let Some(path) = self.selected_canvas_asset_path() {
                    self.open_layer_split_with_source_keep_page(path);
                }
            }
            LayerUiAction::UseStudioResult => {
                if let Some(path) = self.current_studio_result_path() {
                    self.open_layer_split_with_source_keep_page(path);
                }
            }
            LayerUiAction::StartScene => self.start_layer_split_scene(ui.waker()),
            LayerUiAction::StartSubdivide(id) => self.start_layer_split_subdivide(&id, ui.waker()),
            LayerUiAction::ToggleVisible(id) => {
                self.layer_split.layer_drag = None;
                if let Some(layer) = self.layer_split.layers.iter_mut().find(|l| l.id == id) {
                    layer.visible = !layer.visible;
                }
                self.refresh_layer_split_preview();
                self.mark_layer_split_task_dirty();
            }
            LayerUiAction::PreviewSingle(id) => {
                self.layer_split.selected_layer_id = Some(id);
                self.layer_split.preview_mode = LayerPreviewMode::Single;
                self.layer_split.result_view.reset();
                self.refresh_layer_split_preview();
            }
            LayerUiAction::SetPreviewMode(mode) => {
                self.layer_split.preview_mode = mode;
                self.layer_split.result_view.reset();
                self.refresh_layer_split_preview();
            }
            LayerUiAction::UndoSubdivide => self.undo_layer_subdivide(),
            LayerUiAction::ExportPsd => {
                if !self.layer_split.layers.is_empty() && !self.layer_split.export_busy {
                    ui.show_file_dialog(
                        LAYER_SPLIT_PSD_DIALOG,
                        FileDialog::save_file()
                            .title("导出分层 PSD")
                            .file_name(format!("{}.psd", self.layer_split.default_file_stem()))
                            .filter("Photoshop PSD", &["psd"]),
                    );
                }
            }
            LayerUiAction::ExportPngFolder => {
                if !self.layer_split.layers.is_empty() && !self.layer_split.export_busy {
                    ui.show_file_dialog(
                        LAYER_SPLIT_DIR_DIALOG,
                        FileDialog::open_folder().title("选择图层 PNG 保存位置"),
                    );
                }
            }
            LayerUiAction::PlaceOnCanvas => self.start_place_layer_split_on_canvas(ui.waker()),
            LayerUiAction::OpenHistoryTask(id) => {
                if let Err(error) = self.open_layer_split_task(&id) {
                    self.layer_split.error = Some(format!("打开历史任务失败：{error}"));
                }
            }
        }
    }

    pub(crate) fn handle_layer_split_dialogs(&mut self, ui: &mut Ui<'_>) {
        use cpui::FileDialogOutcome;

        if let Some(outcome) = ui.file_dialog_outcome(LAYER_SPLIT_SOURCE_DIALOG) {
            match outcome {
                FileDialogOutcome::Chosen(paths) => {
                    if let Some(path) = paths.first().cloned() {
                        self.open_layer_split_with_source_keep_page(path);
                    }
                }
                FileDialogOutcome::Unavailable => {
                    ui.toast("无法打开系统文件选择框").warning();
                }
                _ => {}
            }
        }
        if let Some(outcome) = ui.file_dialog_outcome(LAYER_SPLIT_PSD_DIALOG) {
            match outcome {
                FileDialogOutcome::Chosen(paths) => {
                    if let Some(path) = paths.first().cloned() {
                        self.start_export_layer_split_psd(path, ui.waker());
                    }
                }
                FileDialogOutcome::Unavailable => {
                    ui.toast("无法打开系统保存对话框").warning();
                }
                _ => {}
            }
        }
        if let Some(outcome) = ui.file_dialog_outcome(LAYER_SPLIT_DIR_DIALOG) {
            match outcome {
                FileDialogOutcome::Chosen(paths) => {
                    if let Some(path) = paths.first().cloned() {
                        self.start_export_layer_png_folder(path, ui.waker());
                    }
                }
                FileDialogOutcome::Unavailable => {
                    ui.toast("无法打开系统目录选择框").warning();
                }
                _ => {}
            }
        }

        let dropped = ui.dropped_files();
        if !dropped.is_empty()
            && !self.layer_split.busy
            && let Some(path) = dropped
                .iter()
                .find(|p| {
                    p.extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| {
                            matches!(
                                ext.to_ascii_lowercase().as_str(),
                                "png" | "jpg" | "jpeg" | "webp"
                            )
                        })
                        .unwrap_or(false)
                })
                .cloned()
        {
            self.open_layer_split_with_source_keep_page(path);
        }
    }
}
