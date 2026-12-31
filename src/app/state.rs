use cpui::Bitmap;
use cpui::Theme;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use std::time::Instant;

use crate::app::Page;
use crate::app::config::ModelFetchResult;
use crate::app::config::ModelFetchTarget;
use crate::app::config::default_aspect_ratio;
use crate::app::config::default_channel_max_concurrency;
use crate::app::config::default_custom_quantity;
use crate::app::config::default_interface_granularities;
use crate::app::config::default_output_format;
use crate::app::config::default_quality;
use crate::app::config::default_resolution;
use crate::app::config::sanitize_appearance_key;
use crate::app::config::sanitize_concurrency;
use crate::app::delete::DeleteTarget;
use crate::app::windows::WindowGeometryEntry;
use crate::canvas::CanvasAi;
use crate::canvas::CanvasDrag;
use crate::canvas::CanvasNode;
use crate::canvas::CanvasScene;
use crate::layer_split::LayerSplitState;
use crate::projects::model::ActiveCanvasProject;
use crate::projects::model::ProjectFormMode;
use crate::redraw::LocalRedrawColor;
use crate::redraw::LocalRedrawMode;
use crate::redraw::LocalRedrawTool;
use crate::storage::db::Database;
use crate::storage::paths::load_bitmap_from_path;
use crate::storage::paths::resolve_layer_split_dir;
use crate::storage::paths::resolve_storage_dir;
use crate::storage::store::Store;
use crate::studio::generation::GenerationBatch;
use crate::studio::ratio::aspect_ratio_from_size;
use crate::studio::ratio::dimensions_for_ratio_resolution_custom;
use crate::studio::ratio::migrate_custom_ratio_parts;
use crate::theme::LOGO_PNG;
use crate::updates;

impl Workbench {
    pub(crate) fn new(dir: PathBuf) -> Self {
        let store = Store::load(dir);
        let state = store.state.clone();
        let logo = Bitmap::from_png(LOGO_PNG).expect("lumen-logo");
        let local_assets = store.load_assets();
        let reference_paths = state
            .last_reference_paths
            .iter()
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .collect::<Vec<_>>();
        let mut reference_names = state.last_reference_names.clone();
        reference_names.truncate(reference_paths.len());
        for path in &reference_paths[reference_names.len()..] {
            reference_names.push(
                path.file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("参考图")
                    .to_string(),
            );
        }
        let reference_bitmaps = reference_paths
            .iter()
            .filter_map(|path| load_bitmap_from_path(path))
            .collect::<Vec<_>>();
        let db = Database::new(&store.root);
        let mut canvas_scene = db.load_canvas_scene().unwrap_or_default();
        canvas_scene.normalize_selection();
        let inferred_aspect = aspect_ratio_from_size(&state.last_size);
        let (custom_ratio_w, custom_ratio_h) =
            migrate_custom_ratio_parts(&state.last_custom_ratio_w, &state.last_custom_ratio_h);
        let initial_resolution = if state.last_resolution.is_empty() {
            default_resolution()
        } else {
            state.last_resolution.clone()
        };
        let initial_aspect = if state.last_aspect_ratio.is_empty()
            || (state.last_aspect_ratio == default_aspect_ratio()
                && inferred_aspect != default_aspect_ratio())
        {
            inferred_aspect
        } else {
            state.last_aspect_ratio.clone()
        };
        let text_to_image_dir_input = resolve_storage_dir(&state.text_to_image_dir)
            .to_string_lossy()
            .into_owned();
        let image_to_image_dir_input = resolve_storage_dir(&state.image_to_image_dir)
            .to_string_lossy()
            .into_owned();
        let layer_split_dir_input = resolve_layer_split_dir(&state.layer_split_dir)
            .to_string_lossy()
            .into_owned();
        let mut workbench = Self {
            page: Page::Studio,
            prompt: state.last_prompt.clone(),
            model: state.last_model.clone(),
            size: dimensions_for_ratio_resolution_custom(
                &initial_aspect,
                &custom_ratio_w,
                &custom_ratio_h,
                &initial_resolution,
            ),
            quantity: state.last_quantity.clone(),
            aspect_ratio: initial_aspect,
            resolution: initial_resolution,
            quality: if state.last_quality.is_empty() {
                default_quality()
            } else {
                state.last_quality.clone()
            },
            output_format: if state.last_output_format.is_empty() {
                default_output_format()
            } else {
                state.last_output_format.clone()
            },
            custom_ratio_w,
            custom_ratio_h,
            custom_quantity: if state.last_custom_quantity.is_empty() {
                default_custom_quantity()
            } else {
                state.last_custom_quantity.clone()
            },
            more_settings_open: false,
            prompt_save_pending: false,
            last_prompt_persist: None,
            channel: if state
                .channels
                .iter()
                .any(|channel| channel.name == state.last_channel)
            {
                state.last_channel.clone()
            } else {
                state
                    .channels
                    .first()
                    .map(|channel| channel.name.clone())
                    .unwrap_or_default()
            },
            selected: 0,
            generation_mode: state.last_generation_mode.clamp(0, 1),
            generated_notice: None,
            history_query: String::new(),
            history_filter: "全部".into(),
            show_settings: false,
            show_update_dialog: false,
            update_dialog_parent: cpui::Window::MAIN,
            #[cfg(test)]
            update_state_override: None,
            settings_section: "接口".into(),
            settings_query: String::new(),
            interface_name: String::new(),
            interface_url: String::new(),
            interface_key: String::new(),
            interface_model: String::new(),
            interface_models: Vec::new(),
            interface_model_options: Vec::new(),
            interface_protocol: "openai_compatible".into(),
            interface_granularities: default_interface_granularities("openai_compatible"),
            interface_default_model: String::new(),
            interface_max_concurrency: default_channel_max_concurrency().to_string(),
            show_interface_form: false,
            editing_interface_id: None,
            interface_form_notice: None,
            text_to_image_dir_input,
            image_to_image_dir_input,
            layer_split_dir_input,
            show_template: false,
            show_prompt_editor: false,
            editing_template: None,
            prompt_category: "全部模板".into(),
            prompt_search: String::new(),
            picker_category: "全部模板".into(),
            category_form_open: false,
            category_edit_target: None,
            category_input: String::new(),
            category_error: None,
            template_name: String::new(),
            template_prompt: String::new(),
            template_category: String::new(),
            studio_paths: Vec::new(),
            studio_bitmaps: Vec::new(),
            studio_compare: false,
            preview_item: None,
            canvas_zoom: canvas_scene.zoom,
            canvas_pan: (canvas_scene.pan_x, canvas_scene.pan_y),
            canvas_scene,
            canvas_pan_tool: false,
            canvas_prompt: String::new(),
            canvas_ai: CanvasAi::Variation,
            canvas_drag: None,
            canvas_clipboard: Vec::new(),
            canvas_save_source: None,
            show_local_redraw: false,
            show_canvas_ai: false,
            pending_delete: None,
            raise_windows: Vec::new(),
            template_editor_parent: cpui::Window::MAIN,
            category_form_parent: cpui::Window::MAIN,
            confirm_parent: cpui::Window::MAIN,
            window_geometry: Vec::new(),
            work_area: None,
            picker_highlight_id: None,
            picker_highlight_until: None,
            local_redraw_bitmap: None,
            local_redraw_overlay: None,
            local_redraw_overlay_rgba: Vec::new(),
            local_redraw_mask_rgba: Vec::new(),
            local_redraw_size: (0, 0),
            local_redraw_mode: LocalRedrawMode::Local,
            layer_split: LayerSplitState::default(),
            local_redraw_model: state.last_model.clone(),
            local_redraw_tool: LocalRedrawTool::Brush,
            local_redraw_color: LocalRedrawColor::Red,
            local_redraw_brush_size: 90.0,
            local_redraw_prompt: String::new(),
            local_redraw_drawing: false,
            local_redraw_last_point: None,
            local_redraw_undo: Vec::new(),
            local_redraw_redo: Vec::new(),
            canvas_undo: Vec::new(),
            canvas_redo: Vec::new(),
            logo,
            reference_paths,
            reference_names,
            reference_bitmaps,
            local_assets,
            global_local_assets: None,
            active_project: None,
            show_project_form: false,
            project_form_mode: ProjectFormMode::Create,
            project_name_input: "未命名项目".into(),
            project_dir_input: String::new(),
            project_form_error: None,
            project_page_notice: None,
            canvas_bitmaps: std::collections::HashMap::new(),
            history_preview_cache: Vec::new(),
            generation_batch: None,
            generation_busy: false,
            generation_status: None,
            show_key_dialog: false,
            key_channel_id: String::new(),
            key_value: String::new(),
            key_notice: None,
            settings_notice: None,
            connection_rx: None,
            connection_busy: false,
            model_fetch_rx: None,
            model_fetch_busy: false,
            model_fetch_target: None,
            auto_check_update: state.auto_check_update,
            appearance: sanitize_appearance_key(&state.appearance),
            generation_concurrency: sanitize_concurrency(state.generation_concurrency),
            update_state: updates::state(),
            update_waker_set: false,
            update_action_error: None,
            ui_toasts: Vec::new(),
            store,
            db,
        };
        workbench.normalize_model_for_channel();
        workbench.normalize_resolution_for_channel();
        workbench.init_studio_batch();
        workbench.save();
        workbench
    }

    /// 深色主题（历史入口，等价于 [`crate::theme::dark_theme`]）。
    pub(crate) fn theme() -> Theme {
        crate::theme::dark_theme()
    }

    /// 浅色主题（与深色主题共用同一套语义令牌与字号圆角）。
    pub(crate) fn light_theme() -> Theme {
        crate::theme::light_theme()
    }

    /// 配置中的外观取值对应的 CPUI 外观。
    pub(crate) fn appearance_option(&self) -> cpui::Appearance {
        crate::app::config::appearance_from_key(&self.appearance)
    }

    pub(crate) fn save(&mut self) {
        self.prompt_save_pending = false;
        self.last_prompt_persist = Some(Instant::now());
        self.store.state.last_prompt = self.prompt.clone();
        self.store.state.last_model = self.model.clone();
        self.store.state.last_size = self.size.clone();
        self.store.state.last_quantity = self.quantity.clone();
        self.store.state.last_aspect_ratio = self.aspect_ratio.clone();
        self.store.state.last_resolution = self.resolution.clone();
        self.store.state.last_quality = self.quality.clone();
        self.store.state.last_output_format = self.output_format.clone();
        self.store.state.last_custom_ratio_w = self.custom_ratio_w.clone();
        self.store.state.last_custom_ratio_h = self.custom_ratio_h.clone();
        self.store.state.last_custom_quantity = self.custom_quantity.clone();
        self.store.state.last_generation_mode = self.generation_mode;
        self.store.state.last_channel = self.channel.clone();
        self.store.state.last_reference_path = self
            .reference_paths
            .first()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        self.store.state.last_reference_name =
            self.reference_names.first().cloned().unwrap_or_default();
        self.store.state.last_reference_paths = self
            .reference_paths
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect();
        self.store.state.last_reference_names = self.reference_names.clone();
        if self.active_project.is_none() {
            self.store.state.asset_order = self
                .local_assets
                .iter()
                .map(|path| path.to_string_lossy().to_string())
                .collect();
        }
        self.store.state.auto_check_update = self.auto_check_update;
        self.store.state.appearance = self.appearance.clone();
        self.store.state.generation_concurrency = self.generation_concurrency;
        self.store.persist();
        self.persist_active_project();
    }

    pub(crate) fn flush_prompt_save(&mut self) -> bool {
        if !self.prompt_save_pending {
            return false;
        }
        let now = Instant::now();
        let due = self
            .last_prompt_persist
            .is_none_or(|last| now.duration_since(last) >= Duration::from_millis(500));
        if due {
            self.save();
            false
        } else {
            true
        }
    }

    pub(crate) fn queue_toast(
        &mut self,
        message: impl Into<String>,
        level: ToastLevel,
        key: Option<&'static str>,
    ) {
        self.ui_toasts.push(UiToast {
            message: message.into(),
            key,
            level,
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToastLevel {
    Success,
    Warning,
    Danger,
}

#[derive(Debug)]
pub(crate) struct UiToast {
    pub(crate) message: String,
    pub(crate) key: Option<&'static str>,
    pub(crate) level: ToastLevel,
}

pub(crate) struct Workbench {
    pub(crate) page: Page,
    pub(crate) store: Store,
    pub(crate) db: Database,
    pub(crate) prompt: String,
    pub(crate) model: String,
    pub(crate) size: String,
    pub(crate) quantity: String,
    pub(crate) aspect_ratio: String,
    pub(crate) resolution: String,
    pub(crate) quality: String,
    pub(crate) output_format: String,
    pub(crate) custom_ratio_w: String,
    pub(crate) custom_ratio_h: String,
    pub(crate) custom_quantity: String,
    pub(crate) more_settings_open: bool,
    pub(crate) prompt_save_pending: bool,
    pub(crate) last_prompt_persist: Option<Instant>,
    pub(crate) channel: String,
    pub(crate) selected: usize,
    pub(crate) generation_mode: i32,
    pub(crate) generated_notice: Option<String>,
    pub(crate) history_query: String,
    pub(crate) history_filter: String,
    pub(crate) show_settings: bool,
    pub(crate) show_update_dialog: bool,
    pub(crate) update_dialog_parent: cpui::Window,
    #[cfg(test)]
    pub(crate) update_state_override: Option<updates::UpdateState>,
    pub(crate) settings_section: String,
    pub(crate) settings_query: String,
    pub(crate) interface_name: String,
    pub(crate) interface_url: String,
    pub(crate) interface_key: String,
    pub(crate) interface_model: String,
    pub(crate) interface_models: Vec<String>,
    pub(crate) interface_model_options: Vec<String>,
    pub(crate) interface_protocol: String,
    pub(crate) interface_granularities: Vec<String>,
    pub(crate) interface_default_model: String,
    pub(crate) interface_max_concurrency: String,
    pub(crate) show_interface_form: bool,
    pub(crate) editing_interface_id: Option<String>,
    pub(crate) interface_form_notice: Option<String>,
    pub(crate) text_to_image_dir_input: String,
    pub(crate) image_to_image_dir_input: String,
    pub(crate) layer_split_dir_input: String,
    pub(crate) show_template: bool,
    pub(crate) show_prompt_editor: bool,
    pub(crate) editing_template: Option<usize>,
    pub(crate) prompt_category: String,
    pub(crate) prompt_search: String,
    pub(crate) picker_category: String,
    pub(crate) category_form_open: bool,
    pub(crate) category_edit_target: Option<String>,
    pub(crate) category_input: String,
    pub(crate) category_error: Option<String>,
    pub(crate) template_name: String,
    pub(crate) template_prompt: String,
    pub(crate) template_category: String,
    pub(crate) studio_paths: Vec<PathBuf>,
    pub(crate) studio_bitmaps: Vec<Bitmap>,
    pub(crate) studio_compare: bool,
    pub(crate) preview_item: Option<(Bitmap, String)>,
    pub(crate) canvas_zoom: f32,
    pub(crate) canvas_pan: (f32, f32),
    pub(crate) canvas_scene: CanvasScene,
    pub(crate) canvas_pan_tool: bool,
    pub(crate) canvas_prompt: String,
    pub(crate) canvas_ai: CanvasAi,
    pub(crate) canvas_drag: Option<CanvasDrag>,
    pub(crate) canvas_clipboard: Vec<CanvasNode>,
    pub(crate) canvas_save_source: Option<PathBuf>,
    pub(crate) show_local_redraw: bool,
    pub(crate) show_canvas_ai: bool,
    pub(crate) pending_delete: Option<DeleteTarget>,
    pub(crate) raise_windows: Vec<cpui::Window>,
    pub(crate) template_editor_parent: cpui::Window,
    pub(crate) category_form_parent: cpui::Window,
    pub(crate) confirm_parent: cpui::Window,
    pub(crate) window_geometry: Vec<WindowGeometryEntry>,
    pub(crate) work_area: Option<(f32, f32, f32, f32)>,
    pub(crate) picker_highlight_id: Option<String>,
    pub(crate) picker_highlight_until: Option<Instant>,
    pub(crate) local_redraw_bitmap: Option<Bitmap>,
    pub(crate) local_redraw_overlay: Option<Bitmap>,
    pub(crate) local_redraw_overlay_rgba: Vec<u8>,
    pub(crate) local_redraw_mask_rgba: Vec<u8>,
    pub(crate) local_redraw_size: (u32, u32),
    pub(crate) local_redraw_mode: LocalRedrawMode,
    pub(crate) layer_split: LayerSplitState,
    pub(crate) local_redraw_model: String,
    pub(crate) local_redraw_tool: LocalRedrawTool,
    pub(crate) local_redraw_color: LocalRedrawColor,
    pub(crate) local_redraw_brush_size: f32,
    pub(crate) local_redraw_prompt: String,
    pub(crate) local_redraw_drawing: bool,
    pub(crate) local_redraw_last_point: Option<(f32, f32)>,
    pub(crate) local_redraw_undo: Vec<(Vec<u8>, Vec<u8>)>,
    pub(crate) local_redraw_redo: Vec<(Vec<u8>, Vec<u8>)>,
    pub(crate) canvas_undo: Vec<CanvasScene>,
    pub(crate) canvas_redo: Vec<CanvasScene>,
    pub(crate) logo: Bitmap,
    pub(crate) reference_paths: Vec<PathBuf>,
    pub(crate) reference_names: Vec<String>,
    pub(crate) reference_bitmaps: Vec<Bitmap>,
    pub(crate) local_assets: Vec<PathBuf>,
    pub(crate) global_local_assets: Option<Vec<PathBuf>>,
    pub(crate) active_project: Option<ActiveCanvasProject>,
    pub(crate) show_project_form: bool,
    pub(crate) project_form_mode: ProjectFormMode,
    pub(crate) project_name_input: String,
    pub(crate) project_dir_input: String,
    pub(crate) project_form_error: Option<String>,
    pub(crate) project_page_notice: Option<String>,
    pub(crate) canvas_bitmaps: std::collections::HashMap<usize, Option<Bitmap>>,
    pub(crate) history_preview_cache: Vec<(PathBuf, Bitmap)>,
    pub(crate) generation_batch: Option<GenerationBatch>,
    pub(crate) generation_busy: bool,
    pub(crate) generation_status: Option<String>,
    pub(crate) show_key_dialog: bool,
    pub(crate) key_channel_id: String,
    pub(crate) key_value: String,
    pub(crate) key_notice: Option<String>,
    pub(crate) settings_notice: Option<String>,
    pub(crate) connection_rx: Option<Receiver<(String, Result<(), String>)>>,
    pub(crate) connection_busy: bool,
    pub(crate) model_fetch_rx: Option<Receiver<ModelFetchResult>>,
    pub(crate) model_fetch_busy: bool,
    pub(crate) model_fetch_target: Option<ModelFetchTarget>,
    pub(crate) auto_check_update: bool,
    /// 界面外观配置：`light` / `dark` / `system`。
    pub(crate) appearance: String,
    /// 全局生图并发上限（1–10），与接口最大并发取较小值决定单批实际并发数。
    pub(crate) generation_concurrency: usize,
    pub(crate) update_state: updates::UpdateState,
    pub(crate) update_waker_set: bool,
    pub(crate) update_action_error: Option<String>,
    pub(crate) ui_toasts: Vec<UiToast>,
}
