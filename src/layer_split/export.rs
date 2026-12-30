use cpui::Bitmap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use uuid::Uuid;

use crate::app::Page;
use crate::app::state::ToastLevel;
use crate::app::state::Workbench;
use crate::canvas::CanvasNode;
use crate::layer_split::LayerCanvasItem;
use crate::layer_split::LayerPngSnapshot;
use crate::layer_split::LayerSplitExportOutcome;
use crate::layers;

impl Workbench {
    pub(crate) fn insert_layer_assets_into_canvas(&mut self, items: Vec<LayerCanvasItem>) -> usize {
        if items.is_empty() {
            return 0;
        }
        let count = items.len();
        let before = self.canvas_scene.clone();
        let (mw, mh) = (items[0].2.max(1), items[0].3.max(1));
        let scale = (360.0 / mw as f32).min(320.0 / mh as f32);
        let node_w = (mw as f32 * scale).max(32.0);
        let node_h = (mh as f32 * scale).max(32.0);
        let base_x = self
            .canvas_scene
            .nodes
            .iter()
            .map(|node| node.x + node.width + 48.0)
            .reduce(f32::max)
            .unwrap_or(-170.0);
        let base_y = -(node_h * 0.5);

        let mut new_ids = Vec::with_capacity(count);
        for (idx, (path, title, w, h, rgba)) in items.into_iter().enumerate() {
            let asset_index = self.local_assets.len();
            self.local_assets.push(path);
            if let Some(bitmap) = Bitmap::from_rgba(w, h, rgba) {
                self.canvas_bitmaps.insert(asset_index, Some(bitmap));
            }
            let id = Uuid::new_v4().to_string();
            new_ids.push(id.clone());
            self.canvas_scene.nodes.push(CanvasNode {
                id,
                title: format!("{} · {:02}", title, idx + 1),
                kind: "result".into(),
                x: base_x,
                y: base_y,
                width: node_w,
                height: node_h,
                asset_index,
                group_id: None,
                collapsed: false,
            });
        }
        if let Some(first_id) = new_ids.first().cloned() {
            self.canvas_scene.set_selection_ids(vec![first_id]);
        }
        self.canvas_pan = (
            -(base_x + node_w * 0.5) * self.canvas_zoom,
            -(base_y + node_h * 0.5) * self.canvas_zoom,
        );
        self.commit_canvas_change(before);
        self.save();
        self.page = Page::Canvas;
        count
    }

    pub(crate) fn start_export_layer_split_psd(&mut self, mut path: PathBuf, waker: cpui::Waker) {
        if self.layer_split.export_busy || self.layer_split.layers.is_empty() {
            return;
        }
        if path
            .extension()
            .map(|ext| !ext.to_string_lossy().eq_ignore_ascii_case("psd"))
            .unwrap_or(true)
        {
            path.set_extension("psd");
        }
        let snapshot = self.layer_split.layers.clone();
        let count = snapshot.len();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = (|| -> Result<(PathBuf, usize), String> {
                let bytes = layers::encode_split_layers_psd(&snapshot)?;
                fs::write(&path, bytes).map_err(|error| format!("写入文件失败：{error}"))?;
                Ok((path, count))
            })();
            let _ = tx.send(LayerSplitExportOutcome::Psd(result));
            waker.wake();
        });
        self.layer_split.export_rx = Some(rx);
        self.layer_split.export_busy = true;
        self.layer_split.status = "正在后台编码分层 PSD（含合并预览图）…".into();
    }

    pub(crate) fn start_export_layer_png_folder(&mut self, dir: PathBuf, waker: cpui::Waker) {
        if self.layer_split.export_busy {
            return;
        }
        let snapshot: Vec<LayerPngSnapshot> = self
            .layer_split
            .layers
            .iter()
            .filter(|layer| layer.visible)
            .map(|layer| {
                (
                    layer.name.clone(),
                    layer.width,
                    layer.height,
                    layer.rgba.clone(),
                    layer.png_path.clone(),
                )
            })
            .collect();
        if snapshot.is_empty() {
            self.queue_toast("当前没有可见图层可导出 PNG", ToastLevel::Warning, None);
            return;
        }
        let base_name = format!("{}-layers", self.layer_split.default_file_stem());
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = (|| -> Result<(PathBuf, usize), String> {
                let mut target = dir.join(&base_name);
                let mut suffix = 2;
                while target.exists() {
                    target = dir.join(format!("{base_name}-{suffix}"));
                    suffix += 1;
                }
                fs::create_dir_all(&target).map_err(|error| format!("创建目录失败：{error}"))?;
                let total = snapshot.len();
                for (i, (name, w, h, rgba, cached)) in snapshot.iter().enumerate() {
                    let bytes = cached
                        .as_ref()
                        .filter(|p| p.is_file())
                        .and_then(|p| fs::read(p).ok())
                        .map_or_else(|| layers::encode_png(*w, *h, rgba), Ok)?;
                    let file_name =
                        format!("{:02}_{}.png", i + 1, layers::safe_file_component(name, 40));
                    fs::write(target.join(file_name), bytes)
                        .map_err(|error| format!("写入 PNG 失败：{error}"))?;
                }
                Ok((target, total))
            })();
            let _ = tx.send(LayerSplitExportOutcome::PngFolder(result));
            waker.wake();
        });
        self.layer_split.export_rx = Some(rx);
        self.layer_split.export_busy = true;
        self.layer_split.status = "正在导出可见图层 PNG…".into();
    }

    pub(crate) fn start_place_layer_split_on_canvas(&mut self, waker: cpui::Waker) {
        if self.layer_split.export_busy {
            return;
        }
        let snapshot: Vec<LayerPngSnapshot> = self
            .layer_split
            .layers
            .iter()
            .filter(|layer| layer.visible)
            .map(|layer| {
                (
                    layer.name.clone(),
                    layer.width,
                    layer.height,
                    layer.rgba.clone(),
                    layer.png_path.clone(),
                )
            })
            .collect();
        if snapshot.is_empty() {
            self.queue_toast("当前没有可见图层可放入画布", ToastLevel::Warning, None);
            return;
        }
        let assets_dir = self.current_assets_dir();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = (|| -> Result<Vec<LayerCanvasItem>, String> {
                fs::create_dir_all(&assets_dir)
                    .map_err(|error| format!("无法创建画布资源目录：{error}"))?;
                let mut out = Vec::with_capacity(snapshot.len());
                for (name, w, h, rgba, cached) in snapshot {
                    let png_bytes = cached
                        .as_ref()
                        .filter(|p| p.is_file())
                        .and_then(|p| fs::read(p).ok())
                        .map_or_else(|| layers::encode_png(w, h, &rgba), Ok)?;
                    let short: String = Uuid::new_v4()
                        .simple()
                        .to_string()
                        .chars()
                        .take(12)
                        .collect();
                    let dest = assets_dir.join(format!("layer-canvas-{short}.png"));
                    fs::write(&dest, png_bytes)
                        .map_err(|error| format!("写入图层 PNG 失败：{error}"))?;
                    out.push((dest, name, w, h, rgba));
                }
                Ok(out)
            })();
            let _ = tx.send(LayerSplitExportOutcome::CanvasAssets(result));
            waker.wake();
        });
        self.layer_split.export_rx = Some(rx);
        self.layer_split.export_busy = true;
        self.layer_split.status = "正在把可见图层写入项目图片目录并对齐放到画布…".into();
    }
}
