use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::app::Page;
use crate::app::delete::DeleteTarget;
use crate::app::state::Workbench;
use crate::app::window_spec::canvas_ai_window_id;
use crate::app::window_spec::preview_window_id;
use crate::canvas::CanvasAction;
use crate::canvas::CanvasAi;
use crate::redraw::LocalRedrawMode;
use crate::storage::paths::load_bitmap_from_path;

impl Workbench {
    pub(crate) fn canvas_action_enabled(&self, action: CanvasAction) -> bool {
        let single = self.canvas_scene.selected_ids.len() == 1
            && self
                .canvas_scene
                .primary()
                .and_then(|node| self.canvas_bitmap(node))
                .is_some();
        match action {
            CanvasAction::Ai(op) => !self.generation_busy && (op == CanvasAi::Generate || single),
            CanvasAction::Preview
            | CanvasAction::SaveOriginal
            | CanvasAction::Reference
            | CanvasAction::SmartLayer => single,
            CanvasAction::Move(direction) => self.canvas_scene.can_move(direction),
            CanvasAction::Paste => !self.canvas_clipboard.is_empty(),
            _ => self.canvas_scene.primary().is_some(),
        }
    }

    pub(crate) fn perform_canvas_action(&mut self, action: CanvasAction) -> Option<PathBuf> {
        use CanvasAction::*;
        if !self.canvas_action_enabled(action) {
            return None;
        }
        let mut save_dialog_for: Option<PathBuf> = None;
        match action {
            Preview => {
                if let Some(node) = self.canvas_scene.primary()
                    && let Some(bitmap) = self.canvas_bitmap(node)
                {
                    self.preview_item = Some((bitmap.clone(), node.title.clone()));
                    self.raise_windows.push(preview_window_id());
                }
            }
            SaveOriginal => {
                if let Some(path) = self.selected_canvas_asset_path() {
                    self.canvas_save_source = Some(path.clone());
                    save_dialog_for = Some(path);
                }
            }
            Reference => {
                if let Some(path) = self.selected_canvas_asset_path() {
                    self.use_image_as_reference(&path);
                    self.page = Page::Studio;
                }
            }
            SmartLayer => {
                if let Some(path) = self.selected_canvas_asset_path() {
                    self.open_layer_split_with_source(path);
                }
            }
            Ai(op) => {
                if op == CanvasAi::LocalRedraw {
                    self.begin_local_redraw(LocalRedrawMode::Local);
                } else if op == CanvasAi::Redraw {
                    self.begin_local_redraw(LocalRedrawMode::Full);
                } else {
                    self.canvas_ai = op;
                    self.show_canvas_ai = true;
                    self.raise_windows.push(canvas_ai_window_id());
                }
            }
            Copy | Cut => {
                self.canvas_clipboard = self.canvas_scene.selection().cloned().collect();
                if action == Cut {
                    let before = self.canvas_scene.clone();
                    self.canvas_scene.remove_selection();
                    self.commit_canvas_change(before);
                }
            }
            Paste | Duplicate => {
                let before = self.canvas_scene.clone();
                let originals = if action == Paste {
                    self.canvas_clipboard.clone()
                } else {
                    self.canvas_scene.selection().cloned().collect()
                };
                let delta = 28.0 / self.canvas_zoom;
                let offset = if action == Paste && self.canvas_scene.primary().is_none() {
                    let first = &originals[0];
                    (
                        -self.canvas_pan.0 / self.canvas_zoom - first.x - first.width * 0.5,
                        -self.canvas_pan.1 / self.canvas_zoom - first.y - first.height * 0.5,
                    )
                } else {
                    (delta, delta)
                };
                self.canvas_scene.insert_copies(&originals, offset);
                if action == Paste {
                    self.canvas_clipboard = self.canvas_scene.selection().cloned().collect();
                }
                self.commit_canvas_change(before);
            }
            Delete => {
                self.request_delete(DeleteTarget::CanvasSelection);
            }
            Move(_) | Fold => {
                let before = self.canvas_scene.clone();
                match action {
                    Move(dir) => self.canvas_scene.move_selection(dir),
                    Fold => self.canvas_scene.toggle_batches(),
                    _ => unreachable!(),
                }
                self.commit_canvas_change(before);
            }
        }
        save_dialog_for
    }

    pub(crate) fn save_canvas_original(source: &Path, dest: &Path) -> Result<(), String> {
        fs::read(source)
            .and_then(|bytes| fs::write(dest, bytes))
            .map_err(|error| error.to_string())
    }

    pub(crate) fn import_canvas_images(&mut self, files: &[PathBuf]) -> usize {
        if files.is_empty() {
            return 0;
        }
        let mut items = Vec::new();
        for source in files {
            let Some(extension) = source.extension().and_then(|v| v.to_str()) else {
                continue;
            };
            if !matches!(
                extension.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp"
            ) {
                continue;
            }
            let Some(bitmap) = load_bitmap_from_path(source) else {
                continue;
            };
            let assets_dir = self.current_assets_dir();
            let _ = fs::create_dir_all(&assets_dir);
            let dest = assets_dir.join(format!("canvas-{}.{extension}", Uuid::new_v4().simple()));
            if fs::copy(source, &dest).is_err() {
                continue;
            }
            let index = self.local_assets.len();
            self.local_assets.push(dest);
            self.canvas_bitmaps.insert(index, Some(bitmap));
            items.push((
                index,
                source
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
        let failed = files.len() - items.len();
        if !items.is_empty() {
            self.save();
            self.add_canvas_batch(items);
        }
        failed
    }
}
