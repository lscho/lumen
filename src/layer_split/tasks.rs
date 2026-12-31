//! 智能分层任务的本机持久化（纯功能层，只处理状态、文件落盘与后台线程）：
//! 每次拆层成功后把原图、各图层 PNG 与任务元数据保存到独立任务文件夹
//! `<智能分层保存目录>/<任务ID>/`，供历史任务列表重新加载上次的原图与分层结果。
//!
//! 目录结构：
//! - `task.json`：任务元数据（原图信息、模型、图层列表与显隐 / 名称 / 层级）；
//! - `source.<ext>`：原始输入图片字节（PNG / JPG / WebP）；
//! - `layers/<图层ID>.png`：各图层整画布 RGBA PNG；
//! - `thumb.png`：任务列表用的小缩略图。

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

use chrono::Utc;
use cpui::Bitmap;
use serde::Deserialize;
use serde::Serialize;
use uuid::Uuid;

use crate::app::state::ToastLevel;
use crate::app::state::Workbench;
use crate::layer_split::LayerPreviewMode;
use crate::layer_split::LayerSplitCurrentTask;
use crate::layer_split::LayerSplitRightTab;
use crate::layers;
use crate::layers::SplitLayer;
use crate::storage::paths::load_bitmap_from_path;

pub(crate) const TASK_META_FILE: &str = "task.json";
pub(crate) const TASK_THUMB_FILE: &str = "thumb.png";
const TASK_LAYERS_DIR: &str = "layers";
/// 历史任务列表最多加载的条数（按创建时间倒序取最新）。
const MAX_TASK_LIST: usize = 80;
/// 任务缩略图的最大边长。
const THUMB_MAX_W: f32 = 160.0;
const THUMB_MAX_H: f32 = 120.0;

/// 任务元数据里的单个图层条目（图层像素保存在 `file` 指向的 PNG 中）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct LayerSplitTaskLayerMeta {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default = "default_true")]
    pub(crate) visible: bool,
    #[serde(default)]
    pub(crate) is_background: bool,
    #[serde(default)]
    pub(crate) depth: usize,
    pub(crate) file: String,
    #[serde(default)]
    pub(crate) width: u32,
    #[serde(default)]
    pub(crate) height: u32,
}

/// `task.json` 的完整内容。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct LayerSplitTaskMeta {
    pub(crate) id: String,
    pub(crate) created_at: String,
    #[serde(default)]
    pub(crate) updated_at: String,
    pub(crate) source_name: String,
    pub(crate) source_file: String,
    #[serde(default)]
    pub(crate) source_mime: String,
    #[serde(default)]
    pub(crate) width: u32,
    #[serde(default)]
    pub(crate) height: u32,
    #[serde(default)]
    pub(crate) provider: String,
    #[serde(default)]
    pub(crate) model: String,
    #[serde(default)]
    pub(crate) image_size: String,
    #[serde(default)]
    pub(crate) target_layers: String,
    #[serde(default)]
    pub(crate) focus_items: String,
    pub(crate) layers: Vec<LayerSplitTaskLayerMeta>,
}

fn default_true() -> bool {
    true
}

/// 图层像素来源：直接复制已有的缓存 PNG，或由后台线程编码当前 RGBA 数据。
pub(crate) enum LayerSplitLayerSource {
    Cached(PathBuf),
    Rgba(Vec<u8>),
}

/// 一次任务落盘的输入快照（由主线程构造后交给后台线程写文件）。
pub(crate) struct LayerSplitSaveLayer {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) visible: bool,
    pub(crate) is_background: bool,
    pub(crate) depth: usize,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) source: LayerSplitLayerSource,
}

pub(crate) struct LayerSplitSaveSnapshot {
    pub(crate) task_dir: PathBuf,
    pub(crate) task_id: String,
    pub(crate) created_at: String,
    pub(crate) source_name: String,
    pub(crate) source_mime: String,
    pub(crate) source_width: u32,
    pub(crate) source_height: u32,
    /// 仅在原图文件尚未写入或内容变化时需要携带原始字节。
    pub(crate) source_bytes: Option<Vec<u8>>,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) image_size: String,
    pub(crate) target_layers: String,
    pub(crate) focus_items: String,
    pub(crate) layers: Vec<LayerSplitSaveLayer>,
}

/// 后台保存完成后的结果：元数据 + 新编码出的图层 PNG 路径（供主线程回填 `png_path` 缓存）。
pub(crate) struct LayerSplitTaskSaved {
    pub(crate) meta: LayerSplitTaskMeta,
    pub(crate) dir: PathBuf,
    pub(crate) png_updates: Vec<(String, PathBuf)>,
}

/// 历史任务列表项（含缩略图，按需从任务目录加载）。
#[derive(Clone)]
pub(crate) struct LayerSplitTaskSummary {
    pub(crate) id: String,
    pub(crate) dir: PathBuf,
    pub(crate) created_at: String,
    pub(crate) source_name: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) layer_count: usize,
    pub(crate) model: String,
    pub(crate) thumb: Option<Bitmap>,
}

/// 从磁盘加载回来的完整历史任务。
pub(crate) struct LayerSplitLoadedTask {
    pub(crate) meta: LayerSplitTaskMeta,
    pub(crate) source_bytes: Vec<u8>,
    pub(crate) source_name: String,
    pub(crate) source_mime: String,
    pub(crate) layers: Vec<SplitLayer>,
}

/// 按 MIME 类型给出原图文件扩展名。
pub(crate) fn source_extension(mime: &str) -> &'static str {
    let lower = mime.to_ascii_lowercase();
    if lower.contains("jpeg") || lower.contains("jpg") {
        "jpg"
    } else if lower.contains("webp") {
        "webp"
    } else {
        "png"
    }
}

/// 生成按时间排序且带随机后缀的任务 ID（同时用作任务文件夹名）。
pub(crate) fn new_task_id() -> String {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let random = Uuid::new_v4().simple().to_string();
    format!("{stamp}-{}", &random[..6])
}

/// 把任务快照写入磁盘：复制 / 编码图层 PNG、保存原图与缩略图、原子写入 `task.json`，
/// 并清理不再被引用的旧图层文件。
pub(crate) fn save_task(snapshot: LayerSplitSaveSnapshot) -> Result<LayerSplitTaskSaved, String> {
    let dir = snapshot.task_dir;
    let layers_dir = dir.join(TASK_LAYERS_DIR);
    fs::create_dir_all(&layers_dir).map_err(|error| format!("无法创建任务目录：{error}"))?;

    let source_file = format!("source.{}", source_extension(&snapshot.source_mime));
    let source_path = dir.join(&source_file);
    if let Some(bytes) = &snapshot.source_bytes {
        let unchanged = fs::read(&source_path)
            .map(|existing| existing == *bytes)
            .unwrap_or(false);
        if !unchanged {
            fs::write(&source_path, bytes).map_err(|error| format!("写入任务原图失败：{error}"))?;
        }
    } else if !source_path.is_file() {
        return Err("任务原图文件缺失".into());
    }

    let mut layer_metas = Vec::with_capacity(snapshot.layers.len());
    let mut png_updates = Vec::new();
    for layer in snapshot.layers {
        let safe_id = layers::safe_file_component(&layer.id, 48);
        let rel_file = format!("{TASK_LAYERS_DIR}/{safe_id}.png");
        let dest = dir.join(&rel_file);
        match layer.source {
            LayerSplitLayerSource::Cached(path) => {
                if path != dest {
                    let need_copy = match (fs::metadata(&path), fs::metadata(&dest)) {
                        (Ok(src), Ok(dst)) => {
                            src.len() != dst.len() || src.modified().ok() > dst.modified().ok()
                        }
                        (Ok(_), Err(_)) => true,
                        (Err(_), _) => false,
                    };
                    if need_copy {
                        if let Some(parent) = dest.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        fs::copy(&path, &dest)
                            .map_err(|error| format!("复制图层「{}」失败：{error}", layer.name))?;
                    }
                }
            }
            LayerSplitLayerSource::Rgba(rgba) => {
                let bytes = layers::encode_png(layer.width, layer.height, &rgba)?;
                fs::write(&dest, bytes)
                    .map_err(|error| format!("写入图层「{}」失败：{error}", layer.name))?;
                png_updates.push((layer.id.clone(), dest.clone()));
            }
        }
        layer_metas.push(LayerSplitTaskLayerMeta {
            id: layer.id,
            name: layer.name,
            visible: layer.visible,
            is_background: layer.is_background,
            depth: layer.depth,
            file: rel_file,
            width: layer.width,
            height: layer.height,
        });
    }

    // 缩略图：首次保存或缺失时生成，后续编辑不重复编码。
    let thumb_path = dir.join(TASK_THUMB_FILE);
    if !thumb_path.is_file() {
        let owned_bytes;
        let bytes: Option<&[u8]> = match &snapshot.source_bytes {
            Some(bytes) => Some(bytes.as_slice()),
            None => {
                owned_bytes = fs::read(&source_path).ok();
                owned_bytes.as_deref()
            }
        };
        if let Some(bytes) = bytes
            && let Ok((w, h, rgba)) = layers::decode_image(bytes)
        {
            let scale = (THUMB_MAX_W / w.max(1) as f32)
                .min(THUMB_MAX_H / h.max(1) as f32)
                .min(1.0);
            let tw = ((w as f32 * scale).round() as u32).max(1);
            let th = ((h as f32 * scale).round() as u32).max(1);
            let small = if tw == w && th == h {
                rgba
            } else {
                layers::resize_to_canvas(&rgba, w, h, tw, th)
            };
            if let Ok(png) = layers::encode_png(tw, th, &small) {
                let _ = fs::write(&thumb_path, png);
            }
        }
    }

    let now = Utc::now().to_rfc3339();
    let meta = LayerSplitTaskMeta {
        id: snapshot.task_id,
        created_at: snapshot.created_at,
        updated_at: now,
        source_name: snapshot.source_name,
        source_file,
        source_mime: snapshot.source_mime,
        width: snapshot.source_width,
        height: snapshot.source_height,
        provider: snapshot.provider,
        model: snapshot.model,
        image_size: snapshot.image_size,
        target_layers: snapshot.target_layers,
        focus_items: snapshot.focus_items,
        layers: layer_metas,
    };
    let json =
        serde_json::to_vec_pretty(&meta).map_err(|error| format!("序列化任务失败：{error}"))?;
    let meta_path = dir.join(TASK_META_FILE);
    let tmp = dir.join("task.json.tmp");
    fs::write(&tmp, json).map_err(|error| format!("写入任务元数据失败：{error}"))?;
    if fs::rename(&tmp, &meta_path).is_err() {
        let _ = fs::remove_file(&meta_path);
        fs::rename(&tmp, &meta_path).map_err(|error| format!("写入任务元数据失败：{error}"))?;
    }

    // 清理不再被引用的旧图层文件（细拆 / 重排后旧文件不再需要）。
    let referenced: HashSet<&str> = meta
        .layers
        .iter()
        .filter_map(|layer| layer.file.rsplit('/').next())
        .collect();
    if let Ok(entries) = fs::read_dir(&layers_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && let Some(name) = path.file_name().and_then(|name| name.to_str())
                && !referenced.contains(name)
            {
                let _ = fs::remove_file(&path);
            }
        }
    }

    Ok(LayerSplitTaskSaved {
        meta,
        dir,
        png_updates,
    })
}

/// 把任务元数据组装成列表摘要（缩略图不存在或损坏时返回 `None`）。
pub(crate) fn summary_from_meta(dir: &Path, meta: &LayerSplitTaskMeta) -> LayerSplitTaskSummary {
    let thumb = load_bitmap_from_path(&dir.join(TASK_THUMB_FILE));
    LayerSplitTaskSummary {
        id: meta.id.clone(),
        dir: dir.to_path_buf(),
        created_at: meta.created_at.clone(),
        source_name: meta.source_name.clone(),
        width: meta.width,
        height: meta.height,
        layer_count: meta.layers.len(),
        model: meta.model.clone(),
        thumb,
    }
}

/// 读取保存目录下所有有效任务，按创建时间倒序返回（最多 [`MAX_TASK_LIST`] 条）。
pub(crate) fn load_task_summaries(base_dir: &Path) -> Vec<LayerSplitTaskSummary> {
    let Ok(entries) = fs::read_dir(base_dir) else {
        return Vec::new();
    };
    let mut tasks = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Ok(text) = fs::read_to_string(dir.join(TASK_META_FILE)) else {
            continue;
        };
        let Ok(meta) = serde_json::from_str::<LayerSplitTaskMeta>(&text) else {
            continue;
        };
        if meta.layers.is_empty() {
            continue;
        }
        tasks.push(summary_from_meta(&dir, &meta));
    }
    tasks.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    tasks.truncate(MAX_TASK_LIST);
    tasks
}

/// 从任务目录加载完整任务：原图字节与所有图层像素（按主画布尺寸还原）。
pub(crate) fn load_task(dir: &Path) -> Result<LayerSplitLoadedTask, String> {
    let meta_text = fs::read_to_string(dir.join(TASK_META_FILE))
        .map_err(|error| format!("读取任务信息失败：{error}"))?;
    let meta: LayerSplitTaskMeta =
        serde_json::from_str(&meta_text).map_err(|error| format!("解析任务信息失败：{error}"))?;
    let source_bytes = fs::read(dir.join(&meta.source_file))
        .map_err(|error| format!("读取任务原图失败：{error}"))?;
    let source_name = if meta.source_name.trim().is_empty() {
        "原图.png".into()
    } else {
        meta.source_name.clone()
    };
    let source_mime = if meta.source_mime.trim().is_empty() {
        let ext = dir
            .join(&meta.source_file)
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("png")
            .to_ascii_lowercase();
        match ext.as_str() {
            "jpg" | "jpeg" => "image/jpeg".to_string(),
            "webp" => "image/webp".to_string(),
            _ => "image/png".to_string(),
        }
    } else {
        meta.source_mime.clone()
    };
    let master_w = meta.width;
    let master_h = meta.height;
    let mut layers = Vec::with_capacity(meta.layers.len());
    for layer_meta in &meta.layers {
        let layer_path = dir.join(&layer_meta.file);
        let bytes = fs::read(&layer_path)
            .map_err(|error| format!("读取图层「{}」失败：{error}", layer_meta.name))?;
        let (w, h, rgba) = layers::decode_image(&bytes)
            .map_err(|error| format!("图层「{}」解码失败：{error}", layer_meta.name))?;
        let (width, height, rgba) =
            if master_w > 0 && master_h > 0 && (w != master_w || h != master_h) {
                (
                    master_w,
                    master_h,
                    layers::resize_to_canvas(&rgba, w, h, master_w, master_h),
                )
            } else {
                (w, h, rgba)
            };
        layers.push(SplitLayer {
            id: layer_meta.id.clone(),
            name: layer_meta.name.clone(),
            visible: layer_meta.visible,
            is_background: layer_meta.is_background,
            width,
            height,
            rgba,
            png_path: Some(layer_path),
            depth: layer_meta.depth,
        });
    }
    if layers.is_empty() {
        return Err("该任务没有可用的图层文件".into());
    }
    Ok(LayerSplitLoadedTask {
        meta,
        source_bytes,
        source_name,
        source_mime,
        layers,
    })
}

impl Workbench {
    /// 标记当前图层状态需要写入任务目录；连续编辑在后台保存队列中合并为最新一次。
    pub(crate) fn mark_layer_split_task_dirty(&mut self) {
        if self.layer_split.layers.is_empty() || self.layer_split.source_bytes.is_empty() {
            return;
        }
        self.layer_split.task_save_pending = true;
    }

    /// 首次进入智能分层页或保存目录变更时，从目录读取历史任务列表。
    pub(crate) fn refresh_layer_split_tasks_if_needed(&mut self) {
        let base = self.layer_split_storage_dir();
        let same = self.layer_split.tasks_loaded
            && self.layer_split.tasks_dir.as_deref() == Some(base.as_path());
        if same {
            return;
        }
        self.layer_split.tasks = load_task_summaries(&base);
        self.layer_split.tasks_dir = Some(base);
        self.layer_split.tasks_loaded = true;
    }

    /// 取得当前任务标识；如果当前图层来自一次尚未建档的拆层结果，则以当前设置创建新任务。
    fn ensure_layer_split_current_task(&mut self) -> Option<LayerSplitCurrentTask> {
        if let Some(task) = &self.layer_split.current_task {
            return Some(task.clone());
        }
        let base = self.layer_split_storage_dir();
        let id = new_task_id();
        let dir = base.join(&id);
        let provider = self
            .layer_split_target_channel()
            .map(|channel| channel.name)
            .unwrap_or_default();
        let task = LayerSplitCurrentTask {
            id,
            created_at: Utc::now().to_rfc3339(),
            dir,
            provider,
            model: self.layer_split.model.clone(),
            image_size: self.layer_split.image_size.clone(),
            target_layers: self.layer_split.target_layers.clone(),
            focus_items: self.layer_split.focus_items.clone(),
        };
        self.layer_split.current_task = Some(task.clone());
        Some(task)
    }

    /// 在后台线程把当前任务快照写入磁盘；完成后由 [`Self::poll_layer_split_task_save`] 更新列表与缓存。
    fn start_layer_split_task_save(&mut self, waker: cpui::Waker) {
        let Some(task) = self.ensure_layer_split_current_task() else {
            return;
        };
        let source_ext = source_extension(&self.layer_split.source_mime);
        let source_path = task.dir.join(format!("source.{source_ext}"));
        let existing_len = fs::metadata(&source_path).map(|meta| meta.len()).ok();
        let need_source = existing_len != Some(self.layer_split.source_bytes.len() as u64);
        let source_bytes = if need_source {
            Some(self.layer_split.source_bytes.clone())
        } else {
            None
        };
        let mut layers = Vec::with_capacity(self.layer_split.layers.len());
        for layer in &self.layer_split.layers {
            let source = match &layer.png_path {
                Some(path) if path.is_file() => LayerSplitLayerSource::Cached(path.clone()),
                _ => LayerSplitLayerSource::Rgba(layer.rgba.clone()),
            };
            layers.push(LayerSplitSaveLayer {
                id: layer.id.clone(),
                name: layer.name.clone(),
                visible: layer.visible,
                is_background: layer.is_background,
                depth: layer.depth,
                width: layer.width,
                height: layer.height,
                source,
            });
        }
        let snapshot = LayerSplitSaveSnapshot {
            task_dir: task.dir,
            task_id: task.id,
            created_at: task.created_at,
            source_name: self.layer_split.source_name.clone(),
            source_mime: self.layer_split.source_mime.clone(),
            source_width: self.layer_split.source_size.0,
            source_height: self.layer_split.source_size.1,
            source_bytes,
            provider: task.provider,
            model: task.model,
            image_size: task.image_size,
            target_layers: task.target_layers,
            focus_items: task.focus_items,
            layers,
        };
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = save_task(snapshot);
            let _ = tx.send(result);
            waker.wake();
        });
        self.layer_split.task_save_rx = Some(rx);
        self.layer_split.task_save_busy = true;
    }

    /// 推进后台任务保存：收取完成结果、更新历史任务列表与图层缓存，并在有待保存修改时启动下一次写入。
    pub(crate) fn poll_layer_split_task_save(&mut self, waker: cpui::Waker) -> bool {
        let outcome = self
            .layer_split
            .task_save_rx
            .as_ref()
            .map(std::sync::mpsc::Receiver::try_recv);
        match outcome {
            Some(Ok(Ok(saved))) => {
                self.layer_split.task_save_rx = None;
                self.layer_split.task_save_busy = false;
                let same_task = self
                    .layer_split
                    .current_task
                    .as_ref()
                    .is_some_and(|task| task.id == saved.meta.id);
                if same_task && !self.layer_split.task_save_pending {
                    for (layer_id, path) in saved.png_updates {
                        if let Some(layer) = self
                            .layer_split
                            .layers
                            .iter_mut()
                            .find(|layer| layer.id == layer_id)
                            && layer.png_path.is_none()
                        {
                            layer.png_path = Some(path);
                        }
                    }
                }
                if self.layer_split.tasks_loaded
                    && saved.dir.parent() == self.layer_split.tasks_dir.as_deref()
                {
                    let summary = summary_from_meta(&saved.dir, &saved.meta);
                    if let Some(existing) = self
                        .layer_split
                        .tasks
                        .iter_mut()
                        .find(|task| task.id == summary.id)
                    {
                        *existing = summary;
                    } else {
                        self.layer_split.tasks.push(summary);
                    }
                    self.layer_split
                        .tasks
                        .sort_by(|a, b| b.created_at.cmp(&a.created_at));
                }
            }
            Some(Ok(Err(error))) => {
                self.layer_split.task_save_rx = None;
                self.layer_split.task_save_busy = false;
                self.queue_toast(
                    format!("保存分层任务失败：{error}"),
                    ToastLevel::Warning,
                    Some("layer-split-task-save"),
                );
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.layer_split.task_save_rx = None;
                self.layer_split.task_save_busy = false;
                self.queue_toast(
                    "保存分层任务意外中断",
                    ToastLevel::Warning,
                    Some("layer-split-task-save"),
                );
            }
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) | None => {}
        }

        if self.layer_split.task_save_pending && !self.layer_split.task_save_busy {
            self.layer_split.task_save_pending = false;
            if !self.layer_split.layers.is_empty() && !self.layer_split.source_bytes.is_empty() {
                self.start_layer_split_task_save(waker);
            }
        }
        self.layer_split.task_save_busy || self.layer_split.task_save_pending
    }

    /// 点击历史任务：把该次任务的原图与图层重新载入当前预览，可继续拖动 / 细拆并回写同一任务。
    pub(crate) fn open_layer_split_task(&mut self, task_id: &str) -> Result<(), String> {
        if self.layer_split.busy {
            return Err("当前正在拆解图层，请等待本次任务结束再查看历史任务".into());
        }
        let summary = self
            .layer_split
            .tasks
            .iter()
            .find(|task| task.id == task_id)
            .cloned()
            .ok_or_else(|| "找不到该历史任务（可能已被移动或删除）".to_string())?;
        let loaded = load_task(&summary.dir)?;
        self.set_layer_split_source_bytes(loaded.source_bytes, loaded.source_name.clone(), None)?;
        self.layer_split.source_mime = loaded.source_mime;
        let count = loaded.layers.len();
        self.layer_split.layers = loaded.layers;
        self.layer_split.backups.clear();
        self.layer_split.selected_layer_id = self
            .layer_split
            .layers
            .iter()
            .find(|layer| !layer.is_background)
            .or_else(|| self.layer_split.layers.first())
            .map(|layer| layer.id.clone());
        self.layer_split.preview_mode = LayerPreviewMode::Composite;
        self.layer_split.right_tab = LayerSplitRightTab::Layers;
        self.layer_split.task_save_pending = false;
        self.layer_split.current_task = Some(LayerSplitCurrentTask {
            id: loaded.meta.id,
            created_at: loaded.meta.created_at,
            dir: summary.dir,
            provider: loaded.meta.provider,
            model: loaded.meta.model,
            image_size: loaded.meta.image_size,
            target_layers: loaded.meta.target_layers,
            focus_items: loaded.meta.focus_items,
        });
        self.sync_layer_thumbs();
        self.refresh_layer_split_preview();
        self.layer_split.status = format!(
            "已载入历史任务：{}（{count} 个图层），可继续预览、拖动图层、细拆或导出",
            loaded.source_name
        );
        Ok(())
    }
}
