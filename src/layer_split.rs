pub(crate) mod actions;
pub(crate) mod export;
pub(crate) mod page;
pub(crate) mod session;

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
    pub(crate) thumbs: std::collections::HashMap<String, Bitmap>,
    pub(crate) busy: bool,
    pub(crate) status: String,
    pub(crate) error: Option<String>,
    pub(crate) session_id: u64,
    pub(crate) rx: Option<Receiver<LayerSplitOutcome>>,
    pub(crate) export_busy: bool,
    pub(crate) export_rx: Option<Receiver<LayerSplitExportOutcome>>,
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
            thumbs: std::collections::HashMap::new(),
            busy: false,
            status: "请选择一张普通图片开始智能分层（支持画布图片、本地选择或直接拖入）".into(),
            error: None,
            session_id: 0,
            rx: None,
            export_busy: false,
            export_rx: None,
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
    StartScene,
    StartSubdivide(String),
    ToggleVisible(String),
    PreviewSingle(String),
    SetPreviewMode(LayerPreviewMode),
    UndoSubdivide,
    ExportPsd,
    ExportPngFolder,
    PlaceOnCanvas,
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
    "gemini-nano-banana-3".into()
}
