pub(crate) mod actions;
pub(crate) mod export;
pub(crate) mod page;
pub(crate) mod session;
pub(crate) mod tasks;

use cpui::Bitmap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use crate::app::config::Channel;
use crate::layers;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayerPreviewMode {
    Composite,
    Original,
    Single,
}

/// 右侧固定面板的当前页：图层栈 / 历史任务记录。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayerSplitRightTab {
    Layers,
    Tasks,
}

/// 当前正在查看 / 编辑的已保存任务标识（新建任务在首次保存时生成，加载历史任务时沿用原任务）。
#[derive(Debug, Clone)]
pub(crate) struct LayerSplitCurrentTask {
    pub(crate) id: String,
    pub(crate) created_at: String,
    /// 该任务自己的文件夹（`<保存目录>/<任务ID>`）；切换保存目录后仍回写到原任务目录。
    pub(crate) dir: PathBuf,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) image_size: String,
    pub(crate) target_layers: String,
    pub(crate) focus_items: String,
}

#[derive(Debug, Clone)]
pub(crate) enum LayerSplitJob {
    Scene { session_id: u64 },
    SubLayer { session_id: u64, parent_id: String },
}

impl LayerSplitJob {
    pub(crate) fn session_id(&self) -> u64 {
        match self {
            Self::Scene { session_id } | Self::SubLayer { session_id, .. } => *session_id,
        }
    }

    pub(crate) fn is_subdivide(&self) -> bool {
        matches!(self, Self::SubLayer { .. })
    }
}

pub(crate) struct LayerSplitOutcome {
    pub(crate) job: LayerSplitJob,
    pub(crate) result: Result<Vec<layers::SplitLayer>, String>,
}

pub(crate) type LayerCanvasItem = (PathBuf, String, u32, u32, Vec<u8>);

pub(crate) type LayerPngSnapshot = (String, u32, u32, Vec<u8>, Option<PathBuf>);

/// 分栏分割线宽度（可拖动区域）与单侧最小宽度、面板标题栏高度。
pub(crate) const LAYER_SPLIT_HANDLE_W: f32 = 12.0;
pub(crate) const LAYER_SPLIT_MIN_PANE_W: f32 = 180.0;
pub(crate) const LAYER_SPLIT_PANE_HEADER_H: f32 = 40.0;
pub(crate) const LAYER_PANE_MIN_ZOOM: f32 = 0.25;
pub(crate) const LAYER_PANE_MAX_ZOOM: f32 = 8.0;

/// 单侧图片预览的缩放 / 平移视图状态（原图栏与分层结果栏各自独立）。
#[derive(Debug, Clone, Copy)]
pub(crate) struct LayerPaneView {
    pub(crate) zoom: f32,
    pub(crate) pan_x: f32,
    pub(crate) pan_y: f32,
    /// 是否正在按住鼠标左键拖拽平移。
    pub(crate) dragging: bool,
    /// 开始拖拽时的窗口指针位置与当时平移量。
    pub(crate) drag_origin: (f32, f32),
    pub(crate) pan_origin: (f32, f32),
}

impl Default for LayerPaneView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            dragging: false,
            drag_origin: (0.0, 0.0),
            pan_origin: (0.0, 0.0),
        }
    }
}

impl LayerPaneView {
    /// 回到适配窗口的 100% 视图并清除平移。
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    /// 以 `local`（预览区域左上角为原点的坐标）为锚点缩放，锚点下的画面保持不动。
    pub(crate) fn zoom_about(&mut self, local: (f32, f32), center: (f32, f32), factor: f32) {
        let old = if self.zoom.is_finite() {
            self.zoom.clamp(LAYER_PANE_MIN_ZOOM, LAYER_PANE_MAX_ZOOM)
        } else {
            1.0
        };
        let factor = if factor.is_finite() && factor > 0.0 {
            factor
        } else {
            1.0
        };
        let new = (old * factor).clamp(LAYER_PANE_MIN_ZOOM, LAYER_PANE_MAX_ZOOM);
        if (new - old).abs() < f32::EPSILON {
            return;
        }
        let world_x = (local.0 - center.0 - self.pan_x) / old;
        let world_y = (local.1 - center.1 - self.pan_y) / old;
        self.pan_x = local.0 - center.0 - world_x * new;
        self.pan_y = local.1 - center.1 - world_y * new;
        self.zoom = new;
    }
}

/// 把分栏比例收敛到合法范围：两侧都至少保留 [`LAYER_SPLIT_MIN_PANE_W`] 像素。
pub(crate) fn layer_split_clamp_ratio(ratio: f32, inner_w: f32, handle_w: f32) -> f32 {
    let usable = (inner_w - handle_w).max(1.0);
    let min_ratio = (LAYER_SPLIT_MIN_PANE_W / usable).min(0.5);
    let ratio = if ratio.is_finite() { ratio } else { 0.5 };
    ratio.clamp(min_ratio, 1.0 - min_ratio)
}

/// 根据分割线指针的横坐标换算被夹紧后的左侧占比。
pub(crate) fn layer_split_ratio_for_pointer(
    pointer_x: f32,
    area_left: f32,
    inner_w: f32,
    handle_w: f32,
) -> f32 {
    let usable = (inner_w - handle_w).max(1.0);
    let raw = (pointer_x - area_left - handle_w * 0.5) / usable;
    layer_split_clamp_ratio(raw, inner_w, handle_w)
}

/// 右侧分层结果预览里正在拖动的图层会话：
/// - `layer_bitmap` 是当前拖动图层的位图（按 `offset` 平移绘制）；
/// - `base_bitmap` 是合成预览模式下「除被拖图层外的其他可见层」预合成底图（单层预览时为 None）。
pub(crate) struct LayerDragSession {
    pub(crate) layer_id: String,
    pub(crate) layer_name: String,
    /// 按下时的窗口指针位置，用于把鼠标位移换算成画面像素偏移。
    pub(crate) start_pointer: (f32, f32),
    /// 当前拖动偏移（主画布像素，正右 / 正下）。
    pub(crate) offset: (i32, i32),
    pub(crate) base_bitmap: Option<Bitmap>,
    pub(crate) layer_bitmap: Bitmap,
}

#[derive(Debug)]
pub(crate) enum LayerSplitExportOutcome {
    Psd(Result<(PathBuf, usize), String>),
    PngFolder(Result<(PathBuf, usize), String>),
    CanvasAssets(Result<Vec<LayerCanvasItem>, String>),
}

pub(crate) struct LayerSplitState {
    pub(crate) source_path: Option<PathBuf>,
    pub(crate) source_name: String,
    pub(crate) source_mime: String,
    pub(crate) source_bytes: Vec<u8>,
    pub(crate) source_bitmap: Option<Bitmap>,
    pub(crate) source_size: (u32, u32),
    pub(crate) channel_id: String,
    pub(crate) model: String,
    pub(crate) image_size: String,
    pub(crate) target_layers: String,
    pub(crate) focus_items: String,
    pub(crate) sub_hint: String,
    pub(crate) layers: Vec<layers::SplitLayer>,
    pub(crate) backups: Vec<layers::SubdivideBackup>,
    pub(crate) selected_layer_id: Option<String>,
    pub(crate) preview_mode: LayerPreviewMode,
    pub(crate) preview_bitmap: Option<Bitmap>,
    /// 左右分栏比例（左侧原图占比，0.2–0.8 之间由最小宽度进一步约束）。
    pub(crate) split_ratio: f32,
    /// 是否正在拖动中间分割线。
    pub(crate) splitter_dragging: bool,
    /// 左侧原图预览的缩放 / 平移状态。
    pub(crate) source_view: LayerPaneView,
    /// 右侧分层结果预览的缩放 / 平移状态。
    pub(crate) result_view: LayerPaneView,
    /// 右侧预览中正在拖动的图层（松手后把位移烘焙进图层像素）。
    pub(crate) layer_drag: Option<LayerDragSession>,
    pub(crate) thumbs: std::collections::HashMap<String, Bitmap>,
    pub(crate) busy: bool,
    pub(crate) status: String,
    pub(crate) error: Option<String>,
    pub(crate) session_id: u64,
    pub(crate) rx: Option<Receiver<LayerSplitOutcome>>,
    pub(crate) export_busy: bool,
    pub(crate) export_rx: Option<Receiver<LayerSplitExportOutcome>>,
    /// 右侧面板当前页（图层栈 / 任务记录）。
    pub(crate) right_tab: LayerSplitRightTab,
    /// 当前原图与图层对应的已保存任务。
    pub(crate) current_task: Option<LayerSplitCurrentTask>,
    /// 保存目录中读取到的历史任务列表（按创建时间倒序）。
    pub(crate) tasks: Vec<tasks::LayerSplitTaskSummary>,
    pub(crate) tasks_loaded: bool,
    /// 列表对应的保存目录，设置里修改目录后下次进入页面自动重新加载。
    pub(crate) tasks_dir: Option<PathBuf>,
    /// 是否有待写入磁盘的修改（合并连续编辑，后台单线程落盘）。
    pub(crate) task_save_pending: bool,
    pub(crate) task_save_busy: bool,
    pub(crate) task_save_rx: Option<Receiver<Result<tasks::LayerSplitTaskSaved, String>>>,
}

impl Default for LayerSplitState {
    fn default() -> Self {
        Self {
            source_path: None,
            source_name: String::new(),
            source_mime: "image/png".into(),
            source_bytes: Vec::new(),
            source_bitmap: None,
            source_size: (0, 0),
            channel_id: String::new(),
            model: String::new(),
            image_size: "2K".into(),
            target_layers: "auto".into(),
            focus_items: String::new(),
            sub_hint: String::new(),
            layers: Vec::new(),
            backups: Vec::new(),
            selected_layer_id: None,
            preview_mode: LayerPreviewMode::Composite,
            preview_bitmap: None,
            split_ratio: 0.5,
            splitter_dragging: false,
            source_view: LayerPaneView::default(),
            result_view: LayerPaneView::default(),
            layer_drag: None,
            thumbs: std::collections::HashMap::new(),
            busy: false,
            status:
                "请选择一张普通图片开始智能分层（支持画布图片、工作台生成结果、本地选择或直接拖入）"
                    .into(),
            error: None,
            session_id: 0,
            rx: None,
            export_busy: false,
            export_rx: None,
            right_tab: LayerSplitRightTab::Layers,
            current_task: None,
            tasks: Vec::new(),
            tasks_loaded: false,
            tasks_dir: None,
            task_save_pending: false,
            task_save_busy: false,
            task_save_rx: None,
        }
    }
}

impl LayerSplitState {
    pub(crate) fn selected_layer(&self) -> Option<&layers::SplitLayer> {
        let id = self.selected_layer_id.as_deref()?;
        self.layers.iter().find(|layer| layer.id == id)
    }

    pub(crate) fn default_file_stem(&self) -> String {
        let stem = self
            .source_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .or_else(|| {
                let p = Path::new(&self.source_name);
                p.file_stem().map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "layer-split".into());
        layers::safe_file_component(&stem, 60)
    }
}

pub(crate) const LAYER_SPLIT_SOURCE_DIALOG: &str = "layer-split-source";

pub(crate) const LAYER_SPLIT_PSD_DIALOG: &str = "layer-split-psd";

pub(crate) const LAYER_SPLIT_DIR_DIALOG: &str = "layer-split-png-dir";

#[derive(Debug)]
pub(crate) enum LayerUiAction {
    PickSource,
    UseCanvasImage,
    UseStudioResult,
    StartScene,
    StartSubdivide(String),
    ToggleVisible(String),
    PreviewSingle(String),
    SetPreviewMode(LayerPreviewMode),
    UndoSubdivide,
    ExportPsd,
    ExportPngFolder,
    PlaceOnCanvas,
    OpenHistoryTask(String),
}

pub(crate) struct LayerRowView {
    pub(crate) stack_index: usize,
    pub(crate) id: String,
    pub(crate) visible: bool,
    pub(crate) is_background: bool,
    pub(crate) depth: usize,
    pub(crate) can_subdivide: bool,
    pub(crate) thumb: Option<Bitmap>,
}

/// 从接口自身的模型列表中优先挑选 Nano Banana 模型；列表内没有 banana 时回退到该接口默认模型，
/// 绝不返回接口模型列表之外的硬编码模型 ID。
pub(crate) fn preferred_banana_model(channel: &Channel) -> String {
    let models = channel.available_models();
    for needle in ["nano-banana-3", "banana-3", "banana3", "banana"] {
        if let Some(found) = models
            .iter()
            .find(|m| m.to_ascii_lowercase().contains(needle))
        {
            return found.clone();
        }
    }
    channel.default_model()
}
