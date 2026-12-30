use cpui::Bitmap;
use cpui::Rect;
use std::fs;

use crate::app::config::Channel;
use crate::app::state::Workbench;
use crate::app::window_spec::redraw_window_id;
use crate::redraw::LocalRedrawColor;
use crate::redraw::LocalRedrawMode;
use crate::redraw::LocalRedrawTool;
use crate::storage::credentials::CredentialStore;

impl Workbench {
    pub(crate) fn begin_local_redraw(&mut self, mode: LocalRedrawMode) {
        let Some(node) = self.canvas_scene.primary().cloned() else {
            return;
        };
        let Some(bitmap) = self.canvas_bitmap(&node).cloned() else {
            return;
        };
        let (width, height) = bitmap.size();
        let pixel_count = width as usize * height as usize;
        self.local_redraw_bitmap = Some(bitmap);
        self.local_redraw_size = (width, height);
        self.local_redraw_overlay_rgba = vec![0; pixel_count * 4];
        self.local_redraw_mask_rgba = vec![255; pixel_count * 4];
        self.local_redraw_overlay = None;
        self.local_redraw_mode = mode;
        self.local_redraw_model = self
            .selected_channel_config()
            .map(|channel| self.resolved_api_model(&channel))
            .filter(|model| !model.trim().is_empty())
            .unwrap_or_else(|| self.model.clone());
        self.local_redraw_tool = LocalRedrawTool::Brush;
        self.local_redraw_color = LocalRedrawColor::Red;
        self.local_redraw_brush_size = 90.0;
        self.local_redraw_prompt.clear();
        self.local_redraw_drawing = false;
        self.local_redraw_last_point = None;
        self.local_redraw_undo.clear();
        self.local_redraw_redo.clear();
        self.show_local_redraw = true;
        self.raise_windows.push(redraw_window_id());
        self.rebuild_local_redraw_overlay();
    }

    pub(crate) fn local_redraw_model_choices(&self) -> Vec<(String, String)> {
        let mut models: Vec<String> = Vec::new();
        let push_model = |models: &mut Vec<String>, model: String| {
            let model = model.trim().to_string();
            if !model.is_empty() && !models.contains(&model) {
                models.push(model);
            }
        };
        for channel in self
            .store
            .state
            .channels
            .iter()
            .filter(|channel| channel.enabled)
            .chain(self.store.state.channels.iter())
        {
            for model in channel.available_models() {
                push_model(&mut models, model);
            }
        }
        push_model(&mut models, self.local_redraw_model.clone());
        if models.is_empty() {
            push_model(&mut models, self.model.clone());
        }
        models.into_iter().map(|m| (m.clone(), m)).collect()
    }

    pub(crate) fn local_redraw_target_channel(&self) -> Option<Channel> {
        let current = self.selected_channel_config();
        if let Some(channel) = &current
            && channel.contains_model(&self.local_redraw_model)
        {
            return Some(channel.clone());
        }
        self.store
            .state
            .channels
            .iter()
            .filter(|channel| channel.contains_model(&self.local_redraw_model))
            .max_by_key(|channel| channel.enabled)
            .cloned()
            .or(current)
    }

    pub(crate) fn local_redraw_protocol_lacks_mask(&self) -> bool {
        self.local_redraw_target_channel().is_some_and(|channel| {
            channel
                .protocol_name()
                .to_ascii_lowercase()
                .contains("gemini")
        })
    }

    pub(crate) fn local_redraw_has_selection(&self) -> bool {
        self.local_redraw_mask_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] == 0)
    }

    pub(crate) fn rebuild_local_redraw_overlay(&mut self) {
        let (width, height) = self.local_redraw_size;
        self.local_redraw_overlay = (width > 0 && height > 0)
            .then(|| Bitmap::from_rgba(width, height, self.local_redraw_overlay_rgba.clone()))
            .flatten();
    }

    pub(crate) fn save_local_redraw_snapshot(&mut self) {
        self.local_redraw_undo.push((
            self.local_redraw_overlay_rgba.clone(),
            self.local_redraw_mask_rgba.clone(),
        ));
        if self.local_redraw_undo.len() > 32 {
            self.local_redraw_undo.remove(0);
        }
        self.local_redraw_redo.clear();
    }

    pub(crate) fn undo_local_redraw(&mut self) {
        let Some(previous) = self.local_redraw_undo.pop() else {
            return;
        };
        self.local_redraw_redo.push((
            self.local_redraw_overlay_rgba.clone(),
            self.local_redraw_mask_rgba.clone(),
        ));
        (self.local_redraw_overlay_rgba, self.local_redraw_mask_rgba) = previous;
        self.rebuild_local_redraw_overlay();
    }

    pub(crate) fn redo_local_redraw(&mut self) {
        let Some(next) = self.local_redraw_redo.pop() else {
            return;
        };
        self.local_redraw_undo.push((
            self.local_redraw_overlay_rgba.clone(),
            self.local_redraw_mask_rgba.clone(),
        ));
        (self.local_redraw_overlay_rgba, self.local_redraw_mask_rgba) = next;
        self.rebuild_local_redraw_overlay();
    }

    pub(crate) fn clear_local_redraw(&mut self) {
        if !self.local_redraw_has_selection() {
            return;
        }
        self.save_local_redraw_snapshot();
        self.local_redraw_overlay_rgba.fill(0);
        self.local_redraw_mask_rgba.fill(255);
        self.rebuild_local_redraw_overlay();
    }

    pub(crate) fn apply_local_redraw_line(
        &mut self,
        from: (f32, f32),
        to: (f32, f32),
        image_rect: Rect,
    ) {
        let (width, height) = self.local_redraw_size;
        if width == 0 || height == 0 || image_rect.w <= 0.0 || image_rect.h <= 0.0 {
            return;
        }
        let scale_x = width as f32 / image_rect.w;
        let scale_y = height as f32 / image_rect.h;
        let start = (
            (from.0 - image_rect.x) * scale_x,
            (from.1 - image_rect.y) * scale_y,
        );
        let end = (
            (to.0 - image_rect.x) * scale_x,
            (to.1 - image_rect.y) * scale_y,
        );
        let distance = ((end.0 - start.0).powi(2) + (end.1 - start.1).powi(2)).sqrt();
        let step = (self.local_redraw_brush_size * 0.25).max(1.0);
        let count = (distance / step).ceil().max(1.0) as usize;
        let radius = self.local_redraw_brush_size * 0.5;
        let radius_sq = radius * radius;
        let [red, green, blue] = self.local_redraw_color.rgb();
        for sample in 0..=count {
            let t = sample as f32 / count as f32;
            let center_x = start.0 + (end.0 - start.0) * t;
            let center_y = start.1 + (end.1 - start.1) * t;
            let left = (center_x - radius).floor().max(0.0) as u32;
            let right = (center_x + radius).ceil().min(width as f32 - 1.0) as u32;
            let top = (center_y - radius).floor().max(0.0) as u32;
            let bottom = (center_y + radius).ceil().min(height as f32 - 1.0) as u32;
            for y in top..=bottom {
                for x in left..=right {
                    let dx = x as f32 + 0.5 - center_x;
                    let dy = y as f32 + 0.5 - center_y;
                    if dx * dx + dy * dy > radius_sq {
                        continue;
                    }
                    let offset = ((y * width + x) * 4) as usize;
                    match self.local_redraw_tool {
                        LocalRedrawTool::Brush => {
                            self.local_redraw_overlay_rgba[offset..offset + 4]
                                .copy_from_slice(&[red, green, blue, 150]);
                            self.local_redraw_mask_rgba[offset..offset + 4]
                                .copy_from_slice(&[255, 255, 255, 0]);
                        }
                        LocalRedrawTool::Eraser => {
                            self.local_redraw_overlay_rgba[offset..offset + 4].fill(0);
                            self.local_redraw_mask_rgba[offset..offset + 4]
                                .copy_from_slice(&[255, 255, 255, 255]);
                        }
                    }
                }
            }
        }
        self.rebuild_local_redraw_overlay();
    }

    pub(crate) fn local_redraw_mask_png(&self) -> Option<Vec<u8>> {
        let (width, height) = self.local_redraw_size;
        let bitmap = Bitmap::from_rgba(width, height, self.local_redraw_mask_rgba.clone())?;
        cpui::ClipboardImage::from_bitmap(&bitmap).map(|image| image.into_png())
    }

    pub(crate) fn prepare_local_redraw_submission(
        &mut self,
    ) -> Result<(std::path::PathBuf, Option<Vec<u8>>, Channel), String> {
        let is_local = self.local_redraw_mode == LocalRedrawMode::Local;
        let Some(reference) = self.selected_canvas_asset_path() else {
            return Err("找不到当前图片".into());
        };
        if fs::read(&reference).is_err() {
            return Err("无法读取当前图片，请重新导入".into());
        }
        let instruction = self.local_redraw_prompt.trim();
        if instruction.is_empty() {
            return Err(if is_local {
                "请描述局部区域需要如何修改"
            } else {
                "请描述整图需要如何修改"
            }
            .into());
        }
        let mask = if is_local {
            if !self.local_redraw_has_selection() {
                return Err("请先涂抹需要重绘的区域".into());
            }
            let Some(mask) = self.local_redraw_mask_png() else {
                return Err("无法生成局部蒙版".into());
            };
            Some(mask)
        } else {
            None
        };
        let Some(channel) = self.local_redraw_target_channel() else {
            return Err("请先在设置 › 接口中添加并选择接口".into());
        };
        if is_local
            && CredentialStore::get(&channel.id).is_some()
            && channel
                .protocol_name()
                .to_ascii_lowercase()
                .contains("gemini")
        {
            return Err("当前 Gemini 接口不支持局部蒙版重绘，请切换到 OpenAI 兼容接口".into());
        }
        self.prompt = if is_local {
            format!("局部重绘选区：{instruction}")
        } else {
            format!("在保持构图的前提下重绘图片。{instruction}")
        };
        self.generation_mode = 1;
        self.show_local_redraw = false;
        self.local_redraw_drawing = false;
        Ok((reference, mask, channel))
    }
}
