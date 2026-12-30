use cpui::Bitmap;
use cpui::Rect;
use std::path::PathBuf;
use uuid::Uuid;

use crate::app::Page;
use crate::app::state::Workbench;
use crate::canvas::CANVAS_FIT_BOTTOM;
use crate::canvas::CANVAS_FIT_TOP;
use crate::canvas::CanvasNode;
use crate::canvas::CanvasPoint;
use crate::canvas::CanvasScene;
use crate::canvas::canvas_union;
use crate::storage::paths::load_bitmap_from_path;
use crate::util::fit_image_size;
use crate::util::short_label;

impl Workbench {
    pub(crate) fn refresh_canvas_bitmap_cache(&mut self) {
        for node in &self.canvas_scene.nodes {
            let index = node.asset_index;
            if let Some(path) = self.local_assets.get(index) {
                self.canvas_bitmaps
                    .entry(index)
                    .or_insert_with(|| load_bitmap_from_path(path));
            }
        }
    }

    pub(crate) fn selected_canvas_asset_path(&self) -> Option<PathBuf> {
        let node = self.canvas_scene.primary()?;
        self.local_assets.get(node.asset_index).cloned()
    }

    pub(crate) fn commit_canvas_change(&mut self, before: CanvasScene) {
        if before == self.canvas_scene {
            return;
        }
        self.canvas_undo.push(before);
        if self.canvas_undo.len() > 100 {
            self.canvas_undo.remove(0);
        }
        self.canvas_redo.clear();
        self.sync_canvas_scene();
    }

    pub(crate) fn undo_canvas(&mut self) {
        let Some(previous) = self.canvas_undo.pop() else {
            return;
        };
        let current = self.canvas_scene.clone();
        self.canvas_redo.push(current);
        self.canvas_scene = previous;
        self.canvas_scene.normalize_selection();
        self.canvas_zoom = self.canvas_scene.zoom;
        self.canvas_pan = (self.canvas_scene.pan_x, self.canvas_scene.pan_y);
        self.sync_canvas_scene();
    }

    pub(crate) fn redo_canvas(&mut self) {
        let Some(next) = self.canvas_redo.pop() else {
            return;
        };
        let current = self.canvas_scene.clone();
        self.canvas_undo.push(current);
        self.canvas_scene = next;
        self.canvas_scene.normalize_selection();
        self.canvas_zoom = self.canvas_scene.zoom;
        self.canvas_pan = (self.canvas_scene.pan_x, self.canvas_scene.pan_y);
        self.sync_canvas_scene();
    }

    pub(crate) fn canvas_bitmap(&self, node: &CanvasNode) -> Option<&Bitmap> {
        self.canvas_bitmaps.get(&node.asset_index)?.as_ref()
    }

    pub(crate) fn canvas_node_bounds(&self, node: &CanvasNode) -> Rect {
        let (w, h) = if node.collapsed {
            (node.width, 40.0)
        } else if let Some(bitmap) = self.canvas_bitmap(node) {
            fit_image_size(bitmap, node.width, node.height)
        } else {
            (node.width, node.height)
        };
        Rect::new(node.x, node.y, w, h)
    }

    pub(crate) fn canvas_node_rect(&self, view: CanvasPoint, node: &CanvasNode) -> Rect {
        let r = self.canvas_node_bounds(node);
        Rect::new(
            view.0 * 0.5 + self.canvas_pan.0 + r.x * self.canvas_zoom,
            view.1 * 0.5 + self.canvas_pan.1 + r.y * self.canvas_zoom,
            r.w * self.canvas_zoom,
            r.h * self.canvas_zoom,
        )
    }

    pub(crate) fn canvas_hit(&self, view: CanvasPoint, point: CanvasPoint) -> Option<&CanvasNode> {
        self.canvas_scene
            .nodes
            .iter()
            .rev()
            .find(|node| self.canvas_node_rect(view, node).contains(point.0, point.1))
    }

    pub(crate) fn canvas_selection_rect(&self, view: CanvasPoint) -> Option<Rect> {
        self.canvas_scene
            .selection()
            .map(|node| self.canvas_node_rect(view, node))
            .reduce(canvas_union)
    }

    pub(crate) fn canvas_resize_handle(&self, view: CanvasPoint) -> Option<CanvasPoint> {
        let node = self.canvas_scene.primary()?;
        if node.collapsed || self.canvas_scene.selected_ids.len() != 1 {
            return None;
        }
        let rect = self.canvas_node_rect(view, node);
        Some((rect.right(), rect.bottom()))
    }

    pub(crate) fn put_paths_on_canvas(&mut self, paths: &[PathBuf], title: &str) {
        if paths.is_empty() {
            self.generated_notice = Some("没有可放入画布的图片".into());
            return;
        }
        let mut items = Vec::new();
        for (i, path) in paths.iter().take(16).enumerate() {
            let index = self
                .local_assets
                .iter()
                .position(|item| item == path)
                .unwrap_or_else(|| {
                    self.local_assets.push(path.clone());
                    self.local_assets.len() - 1
                });
            items.push((index, format!("{} · {:02}", short_label(title, 18), i + 1)));
        }
        self.save();
        self.page = Page::Canvas;
        self.add_canvas_batch(items);
    }

    pub(crate) fn add_canvas_batch(&mut self, items: Vec<(usize, String)>) {
        if items.is_empty() {
            return;
        }
        let before = self.canvas_scene.clone();
        let group = (items.len() > 1).then(|| format!("batch-{}", Uuid::new_v4().simple()));
        let columns = (items.len() as f32).sqrt().ceil() as usize;
        let rows = items.len().div_ceil(columns);
        let x = self
            .canvas_scene
            .nodes
            .iter()
            .map(|node| node.x + node.width + 48.0)
            .reduce(f32::max)
            .unwrap_or(-170.0);
        let y = -(rows as f32 * 380.0 - 60.0) * 0.5;
        let mut ids = Vec::new();
        for (i, (asset_index, title)) in items.into_iter().enumerate() {
            let id = Uuid::new_v4().to_string();
            self.canvas_scene.nodes.push(CanvasNode {
                id: id.clone(),
                title,
                kind: "result".into(),
                x: x + (i % columns) as f32 * 388.0,
                y: y + (i / columns) as f32 * 380.0,
                width: 340.0,
                height: 320.0,
                asset_index,
                group_id: group.clone(),
                collapsed: false,
            });
            ids.push(id);
        }
        self.canvas_scene.set_selection_ids(ids);
        self.refresh_canvas_bitmap_cache();
        if let Some(bounds) = self
            .canvas_scene
            .selection()
            .map(|node| self.canvas_node_bounds(node))
            .reduce(canvas_union)
        {
            self.canvas_pan = (
                -(bounds.x + bounds.w * 0.5) * self.canvas_zoom,
                -(bounds.y + bounds.h * 0.5) * self.canvas_zoom,
            );
        }
        self.canvas_pan_tool = false;
        self.commit_canvas_change(before);
    }

    /// 围绕画布内某个局部坐标点缩放（保持该点下的画布内容不动）。
    pub(crate) fn zoom_canvas_about(
        &mut self,
        local_point: (f32, f32),
        view_size: (f32, f32),
        factor: f32,
    ) {
        let old_zoom = self.canvas_zoom;
        let new_zoom = (old_zoom * factor).clamp(0.4, 2.0);
        if (new_zoom - old_zoom).abs() < f32::EPSILON {
            return;
        }
        let center_x = view_size.0 / 2.0;
        let center_y = view_size.1 / 2.0;
        let world_x = (local_point.0 - center_x - self.canvas_pan.0) / old_zoom;
        let world_y = (local_point.1 - center_y - self.canvas_pan.1) / old_zoom;
        self.canvas_pan = (
            local_point.0 - center_x - world_x * new_zoom,
            local_point.1 - center_y - world_y * new_zoom,
        );
        self.canvas_zoom = new_zoom;
        self.sync_canvas_scene();
    }

    pub(crate) fn fit_canvas_view(&mut self, view: CanvasPoint) {
        if let Some(bounds) = self
            .canvas_scene
            .nodes
            .iter()
            .map(|node| self.canvas_node_bounds(node))
            .reduce(canvas_union)
        {
            // 为顶端视图工具、选中工具和底部工具留出空间。
            let available = (view.0 - 96.0, view.1 - CANVAS_FIT_TOP - CANVAS_FIT_BOTTOM);
            let zoom = (available.0 / bounds.w.max(1.0))
                .min(available.1 / bounds.h.max(1.0))
                .clamp(0.4, 2.0);
            self.canvas_zoom = zoom;
            self.canvas_pan = (
                -(bounds.x + bounds.w * 0.5) * zoom,
                (CANVAS_FIT_TOP - CANVAS_FIT_BOTTOM) * 0.5 - (bounds.y + bounds.h * 0.5) * zoom,
            );
        } else {
            self.canvas_zoom = 1.0;
            self.canvas_pan = (0.0, 0.0);
        }
        self.sync_canvas_scene();
    }

    pub(crate) fn append_canvas_result_nodes(
        &mut self,
        title: &str,
        first_asset_index: usize,
        count: usize,
    ) {
        let items = (0..count)
            .map(|i| (first_asset_index + i, format!("{title} · {:02}", i + 1)))
            .collect();
        self.add_canvas_batch(items);
    }

    pub(crate) fn sync_canvas_scene(&mut self) {
        self.canvas_scene.zoom = self.canvas_zoom;
        self.canvas_scene.pan_x = self.canvas_pan.0;
        self.canvas_scene.pan_y = self.canvas_pan.1;
        if self.active_project.is_some() {
            self.persist_active_project();
        } else {
            self.db.save_canvas_scene(&self.canvas_scene);
        }
    }
}
