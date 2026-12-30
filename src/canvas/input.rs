use cpui::FileDialog;
use cpui::Key;
use cpui::Shortcut;
use cpui::Ui;

use crate::app::state::Workbench;
use crate::canvas::CANVAS_LAYER_MOVES;
use crate::canvas::CanvasAction;
use crate::canvas::CanvasDrag;
use crate::canvas::CanvasPoint;
use crate::canvas::canvas_marquee;

impl Workbench {
    pub(crate) fn canvas_pointer(
        &mut self,
        ui: &mut Ui<'_>,
        surface: cpui::Response,
        view: CanvasPoint,
    ) {
        let pinch = ui.pinch_on(&surface);
        let input = ui.input();
        let point = input
            .pointer
            .map(|(x, y)| (x - surface.rect().x, y - surface.rect().y));
        let resize = self
            .canvas_resize_handle(view)
            .zip(point)
            .is_some_and(|((x, y), (px, py))| (px - x).abs() <= 8.0 && (py - y).abs() <= 8.0);
        if self.canvas_drag.is_none() {
            if surface.secondary_clicked()
                && let Some(point) = point
            {
                let id = self.canvas_hit(view, point).map(|n| n.id.clone());
                if id
                    .as_ref()
                    .is_none_or(|id| !self.canvas_scene.selected_ids.contains(id))
                {
                    self.canvas_scene
                        .set_selection_ids(id.into_iter().collect());
                    self.sync_canvas_scene();
                }
            }
            if surface.hovered()
                && let Some(local) = point
            {
                if let Some(pinch) = pinch.filter(|p| p.factor.is_finite() && p.factor > 0.0) {
                    self.zoom_canvas_about(pinch.center, view, pinch.factor);
                } else if input.scroll.abs() > 0.01 {
                    let factor = (-input.scroll * 0.0012_f32).exp().clamp(0.85, 1.18);
                    self.zoom_canvas_about(local, view, factor);
                }
            }
            let middle = input.middle_pressed && surface.hovered();
            let primary = input.pressed && (surface.pressed() || surface.clicked());
            if (middle || primary)
                && let Some(start) = point
            {
                let additive = input.shift || input.command;
                self.canvas_drag = Some(if middle || self.canvas_pan_tool {
                    CanvasDrag::Pan {
                        start,
                        origin: self.canvas_pan,
                        middle,
                    }
                } else if resize && let Some(node) = self.canvas_scene.primary() {
                    let bounds = self.canvas_node_bounds(node);
                    CanvasDrag::Resize {
                        start,
                        size: (bounds.w, bounds.h),
                        before: self.canvas_scene.clone(),
                    }
                } else if let Some(hit) = self.canvas_hit(view, start) {
                    let id = hit.id.clone();
                    let mut ids = self.canvas_scene.selected_ids.clone();
                    let selected = ids.contains(&id);
                    if !selected {
                        if !additive {
                            ids.clear();
                        }
                        ids.push(id.clone());
                        self.canvas_scene.set_selection_ids(ids.clone());
                    }
                    let click_selection = if additive {
                        if selected {
                            ids.retain(|item| *item != id);
                        }
                        ids
                    } else {
                        vec![id]
                    };
                    CanvasDrag::Move {
                        start,
                        before: self.canvas_scene.clone(),
                        click_selection,
                    }
                } else {
                    CanvasDrag::Marquee {
                        start,
                        end: start,
                        additive,
                    }
                });
            }
        }

        if let Some(drag) = &mut self.canvas_drag {
            let release = match drag {
                CanvasDrag::Pan { middle: true, .. } => input.middle_released || !input.middle_down,
                _ => input.released || input.cancel || !input.down,
            };
            if let Some((x, y)) = point {
                match drag {
                    CanvasDrag::Pan { start, origin, .. } => {
                        self.canvas_pan = (origin.0 + x - start.0, origin.1 + y - start.1);
                    }
                    CanvasDrag::Marquee { end, .. } => *end = (x, y),
                    CanvasDrag::Move { start, before, .. } => {
                        let dx = x - start.0;
                        let dy = y - start.1;
                        if dx.abs().max(dy.abs()) > 2.0 || before.nodes != self.canvas_scene.nodes {
                            for (node, initial) in
                                self.canvas_scene.nodes.iter_mut().zip(&before.nodes)
                            {
                                if before.selected_ids.contains(&node.id) {
                                    node.x = initial.x + dx / self.canvas_zoom;
                                    node.y = initial.y + dy / self.canvas_zoom;
                                }
                            }
                        }
                    }
                    CanvasDrag::Resize {
                        start,
                        size,
                        before,
                    } => {
                        let dx = (x - start.0) / self.canvas_zoom;
                        let dy = (y - start.1) / self.canvas_zoom;
                        if (dx != 0.0 || dy != 0.0)
                            && let Some(node) = self.canvas_scene.nodes.get_mut(before.selected)
                        {
                            let (w, h) = *size;
                            let factor = (1.0 + (dx * w + dy * h) / (w * w + h * h))
                                .clamp(64.0 / w.max(h), 4096.0 / w.max(h));
                            node.width = w * factor;
                            node.height = h * factor;
                        }
                    }
                }
            }
            if release && let Some(drag) = self.canvas_drag.take() {
                self.finish_canvas_drag(drag, view);
                if surface.double_clicked()
                    && point.is_some_and(|p| self.canvas_hit(view, p).is_some())
                {
                    self.perform_canvas_ui_action(ui, CanvasAction::Preview);
                }
            }
        }
        use cpui::CursorIcon;
        if surface.hovered() || self.canvas_drag.is_some() {
            let cursor = match self.canvas_drag {
                Some(CanvasDrag::Pan { .. }) => CursorIcon::Grabbing,
                Some(CanvasDrag::Move { .. }) => CursorIcon::Move,
                Some(CanvasDrag::Resize { .. }) => CursorIcon::ResizeNwse,
                Some(CanvasDrag::Marquee { .. }) => CursorIcon::Crosshair,
                None if self.canvas_pan_tool => CursorIcon::Grab,
                None if resize => CursorIcon::ResizeNwse,
                None if point.is_some_and(|p| self.canvas_hit(view, p).is_some()) => {
                    CursorIcon::Move
                }
                None => CursorIcon::Default,
            };
            ui.set_cursor(cursor);
        }
    }

    pub(crate) fn finish_canvas_drag(&mut self, drag: CanvasDrag, view: CanvasPoint) {
        match drag {
            CanvasDrag::Pan { .. } => self.sync_canvas_scene(),
            CanvasDrag::Marquee {
                start,
                end,
                additive,
            } => {
                let r = canvas_marquee(start, end);
                let mut ids = if additive {
                    self.canvas_scene.selected_ids.clone()
                } else {
                    Vec::new()
                };
                if r.w.max(r.h) > 5.0 {
                    for node in &self.canvas_scene.nodes {
                        let overlap = self.canvas_node_rect(view, node).intersect(r);
                        if overlap.w > 0.0 && overlap.h > 0.0 {
                            ids.push(node.id.clone());
                        }
                    }
                }
                self.canvas_scene.set_selection_ids(ids);
                self.sync_canvas_scene();
            }
            CanvasDrag::Move {
                before,
                click_selection,
                ..
            } if before.nodes == self.canvas_scene.nodes => {
                self.canvas_scene.set_selection_ids(click_selection);
                self.sync_canvas_scene();
            }
            CanvasDrag::Move { before, .. } | CanvasDrag::Resize { before, .. } => {
                self.commit_canvas_change(before);
            }
        }
    }

    pub(crate) fn canvas_shortcuts(&mut self, ui: &Ui<'_>) -> Option<CanvasAction> {
        use CanvasAction::*;
        if ui.key_pressed(Key::Escape) {
            self.canvas_pan_tool = false;
            if self.canvas_scene.primary().is_some() {
                self.canvas_scene.set_selection_ids(Vec::new());
                self.sync_canvas_scene();
            }
        } else if ui.shortcut_pressed(Shortcut::command('z').shift()) || ui.key_pressed(Key::Redo) {
            self.redo_canvas();
        } else if ui.shortcut_pressed(Shortcut::command('z')) || ui.key_pressed(Key::Undo) {
            self.undo_canvas();
        } else if ui.key_pressed(Key::Delete) || ui.key_pressed(Key::Backspace) {
            return Some(Delete);
        } else if ui.shortcut_pressed(Shortcut::command('a')) {
            self.canvas_scene.set_selection_ids(
                self.canvas_scene
                    .nodes
                    .iter()
                    .map(|n| n.id.clone())
                    .collect(),
            );
            self.sync_canvas_scene();
        } else if ui.shortcut_pressed(Shortcut::new('v')) {
            self.canvas_pan_tool = false;
        } else if ui.shortcut_pressed(Shortcut::new('h')) {
            self.canvas_pan_tool = true;
        }
        [Copy, Cut, Paste, Duplicate]
            .into_iter()
            .chain(CANVAS_LAYER_MOVES.map(|(dir, _, _)| Move(dir)))
            .find(|cmd| cmd.shortcut().is_some_and(|s| ui.shortcut_pressed(s)))
    }

    pub(crate) fn open_canvas_images(ui: &mut Ui<'_>) {
        ui.show_file_dialog(
            "canvas-images",
            FileDialog::open_files()
                .title("导入图片到画布")
                .filter("图片", &["png", "jpg", "jpeg", "webp"]),
        );
    }

    pub(crate) fn perform_canvas_ui_action(&mut self, ui: &mut Ui<'_>, action: CanvasAction) {
        if let Some(path) = self.perform_canvas_action(action) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let ext = path.extension().and_then(|t| t.to_str()).unwrap_or("png");
            ui.show_file_dialog(
                "canvas-save",
                FileDialog::save_file()
                    .title("原图另存为")
                    .file_name(name)
                    .filter("原图", &[ext]),
            );
        }
    }

    pub(crate) fn poll_canvas_files(&mut self, ui: &mut Ui<'_>) {
        use cpui::FileDialogOutcome;
        if let Some(outcome) = ui.file_dialog_outcome("canvas-save")
            && let Some(source) = self.canvas_save_source.take()
        {
            match outcome {
                FileDialogOutcome::Chosen([path]) => {
                    match Self::save_canvas_original(&source, path) {
                        Ok(()) => {
                            ui.toast("已保存原图").success();
                        }
                        Err(e) => {
                            ui.toast(format!("保存失败：{e}")).danger();
                        }
                    }
                }
                FileDialogOutcome::Unavailable => {
                    ui.toast("无法打开保存对话框").danger();
                }
                _ => {}
            }
        }
        if matches!(
            ui.file_dialog_outcome("canvas-images"),
            Some(FileDialogOutcome::Unavailable)
        ) {
            ui.toast("无法打开文件对话框，可直接拖入图片").warning();
        }
        let files = ui
            .file_dialog_result("canvas-images")
            .unwrap_or_else(|| ui.dropped_files());
        let failed = self.import_canvas_images(files);
        if failed > 0 {
            ui.toast(format!("{failed} 张图片无法导入，请检查文件和格式"))
                .warning();
        }
    }
}
