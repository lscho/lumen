use cpui::Bitmap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;
use std::thread;

use crate::api;
use crate::app::Page;
use crate::app::config::Channel;
use crate::app::state::ToastLevel;
use crate::app::state::Workbench;
use crate::layer_split::LayerDragSession;
use crate::layer_split::LayerPreviewMode;
use crate::layer_split::LayerSplitExportOutcome;
use crate::layer_split::LayerSplitJob;
use crate::layer_split::LayerSplitOutcome;
use crate::layer_split::preferred_banana_model;
use crate::layers;
use crate::psd;
use crate::storage::credentials::CredentialStore;

impl Workbench {
    pub(crate) fn layer_split_target_channel(&self) -> Option<Channel> {
        self.store
            .state
            .channels
            .iter()
            .find(|channel| channel.id == self.layer_split.channel_id)
            .cloned()
            .or_else(|| self.default_layer_split_channel())
    }

    pub(crate) fn default_layer_split_channel(&self) -> Option<Channel> {
        let channels = &self.store.state.channels;
        let is_gemini = |channel: &Channel| {
            channel
                .protocol_name()
                .to_ascii_lowercase()
                .contains("gemini")
        };
        let has_banana = |channel: &Channel, needle: &str| {
            channel
                .available_models()
                .iter()
                .any(|m| m.to_ascii_lowercase().contains(needle))
        };
        channels
            .iter()
            .find(|c| c.enabled && is_gemini(c) && has_banana(c, "banana"))
            .or_else(|| {
                channels.iter().find(|c| {
                    c.enabled && is_gemini(c) && c.base_url.contains("generativelanguage")
                })
            })
            .or_else(|| channels.iter().find(|c| c.enabled && is_gemini(c)))
            .or_else(|| {
                channels
                    .iter()
                    .find(|c| c.enabled && has_banana(c, "banana"))
            })
            .cloned()
            .or_else(|| self.selected_channel_config())
            .or_else(|| channels.first().cloned())
    }

    pub(crate) fn layer_split_channel_options(&self) -> Vec<(String, String)> {
        let enabled: Vec<&Channel> = self
            .store
            .state
            .channels
            .iter()
            .filter(|channel| channel.enabled)
            .collect();
        let source: Vec<&Channel> = if enabled.is_empty() {
            self.store.state.channels.iter().collect()
        } else {
            enabled
        };
        source
            .into_iter()
            .map(|channel| {
                let proto = if channel
                    .protocol_name()
                    .to_ascii_lowercase()
                    .contains("gemini")
                {
                    "Gemini 原生"
                } else {
                    "OpenAI 兼容"
                };
                (channel.id.clone(), format!("{}（{proto}）", channel.name))
            })
            .collect()
    }

    /// 保证拆层所选模型属于当前接口的模型列表、分辨率落在当前接口支持粒度内；
    /// 切换接口或用户在设置中修改接口配置后自动回退到有效值。
    pub(crate) fn ensure_layer_split_defaults(&mut self) {
        let valid_channel = self
            .store
            .state
            .channels
            .iter()
            .any(|channel| channel.id == self.layer_split.channel_id);
        if !valid_channel && let Some(channel) = self.default_layer_split_channel() {
            self.layer_split.channel_id = channel.id.clone();
        }
        let Some(channel) = self.layer_split_target_channel() else {
            return;
        };
        let models = channel.available_models();
        let current_model = self.layer_split.model.trim().to_string();
        if !current_model.is_empty() && models.iter().any(|model| model == &current_model) {
            self.layer_split.model = current_model;
        } else {
            self.layer_split.model = preferred_banana_model(&channel);
        }

        let supported = channel.supported_granularities();
        if !supported
            .iter()
            .any(|size| size == &self.layer_split.image_size)
        {
            self.layer_split.image_size = supported
                .iter()
                .find(|size| size.as_str() == "2K")
                .or_else(|| supported.first())
                .cloned()
                .unwrap_or_else(|| "1K".into());
        }
    }

    pub(crate) fn open_layer_split_with_source(&mut self, path: PathBuf) {
        let name = path
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| "画布图片.png".into());
        match fs::read(&path) {
            Ok(bytes) => {
                if let Err(error) = self.set_layer_split_source_bytes(bytes, name, Some(path)) {
                    self.layer_split.error = Some(error);
                }
            }
            Err(error) => self.layer_split.error = Some(format!("读取图片失败：{error}")),
        }
        self.page = Page::LayerSplit;
    }

    pub(crate) fn set_layer_split_source_bytes(
        &mut self,
        bytes: Vec<u8>,
        name: String,
        path: Option<PathBuf>,
    ) -> Result<(), String> {
        if self.layer_split.busy {
            return Err("当前正在拆解图层，请等待本次任务完成后再更换原图".into());
        }
        let (width, height, rgba) = layers::decode_image(&bytes)?;
        let bitmap = Bitmap::from_rgba(width, height, rgba)
            .ok_or_else(|| "无法创建原图预览位图".to_string())?;
        let mime = match image::guess_format(&bytes).ok() {
            Some(image::ImageFormat::Jpeg) => "image/jpeg",
            Some(image::ImageFormat::WebP) => "image/webp",
            _ => "image/png",
        }
        .to_string();

        self.layer_split.source_path = path;
        self.layer_split.source_name = name;
        self.layer_split.source_mime = mime;
        self.layer_split.source_bytes = bytes;
        self.layer_split.source_bitmap = Some(bitmap.clone());
        self.layer_split.source_size = (width, height);
        self.layer_split.layers.clear();
        self.layer_split.backups.clear();
        self.layer_split.thumbs.clear();
        self.layer_split.selected_layer_id = None;
        self.layer_split.preview_mode = LayerPreviewMode::Original;
        self.layer_split.preview_bitmap = Some(bitmap);
        self.layer_split.source_view.reset();
        self.layer_split.result_view.reset();
        self.layer_split.splitter_dragging = false;
        self.layer_split.layer_drag = None;
        self.layer_split.current_task = None;
        self.layer_split.task_save_pending = false;
        self.layer_split.session_id = self.layer_split.session_id.wrapping_add(1);
        self.layer_split.error = None;
        self.layer_split.sub_hint.clear();
        self.layer_split.status =
                "已载入原图。可指定层数或重点素材后点击「开始智能分层」，模型会自动补全背景并拆出独立素材。"
                    .into();
        self.ensure_layer_split_defaults();
        Ok(())
    }

    pub(crate) fn layer_split_api_context(&self) -> Result<(Channel, String, String), String> {
        let Some(channel) = self.layer_split_target_channel() else {
            return Err("尚未配置可用接口，请到「设置 › 接口」添加接口".into());
        };
        let Some(api_key) = CredentialStore::get(&channel.id).filter(|key| !key.trim().is_empty())
        else {
            return Err(format!(
                "{} 尚未设置 API Key，请到「设置 › 接口」填写密钥后再试",
                channel.name
            ));
        };
        let model = self.layer_split.model.trim().to_string();
        if model.is_empty() {
            return Err(
                "当前接口模型列表为空，请到「设置 › 接口」的编辑弹窗中为该接口添加模型".into(),
            );
        }
        Ok((channel, api_key, model))
    }

    pub(crate) fn layer_split_image_request(
        channel: &Channel,
        api_key: String,
        model: String,
        prompt: String,
        image_size: String,
        task: api::ImageTask,
    ) -> api::ImageRequest {
        api::ImageRequest {
            base_url: channel.base_url.clone(),
            api_key,
            protocol: channel.protocol_name().to_string(),
            model,
            prompt,
            quantity: 1,
            task,
            size: "auto".into(),
            aspect_ratio: "auto".into(),
            image_size,
            quality: None,
            output_format: None,
            reference_png: None,
            reference_mime_type: None,
            reference_filename: None,
            reference_images: Vec::new(),
            mask_png: None,
        }
    }

    pub(crate) fn start_layer_split_scene(&mut self, waker: cpui::Waker) {
        if self.layer_split.busy {
            return;
        }
        self.layer_split.layer_drag = None;
        if self.layer_split.source_bytes.is_empty() {
            self.layer_split.error = Some("请先选择一张普通图片作为拆层原图".into());
            return;
        }
        let (channel, api_key, model) = match self.layer_split_api_context() {
            Ok(ctx) => ctx,
            Err(error) => {
                self.layer_split.error = Some(error);
                return;
            }
        };
        let prompt = layers::build_scene_prompt(
            &self.layer_split.target_layers,
            &self.layer_split.focus_items,
        );
        let mut request = Self::layer_split_image_request(
            &channel,
            api_key,
            model,
            prompt,
            self.layer_split.image_size.clone(),
            api::ImageTask::DecomposeScene,
        );
        request.reference_png = Some(self.layer_split.source_bytes.clone());
        request.reference_mime_type = Some(self.layer_split.source_mime.clone());
        request.reference_filename = Some(self.layer_split.source_name.clone());

        let cache_dir = self.current_assets_dir().join("layers");
        let focus_input = self.layer_split.focus_items.clone();
        let session_id = self.layer_split.session_id;
        let job = LayerSplitJob::Scene { session_id };
        let provider = channel.name.clone();
        let status_text = format!(
            "正在通过 {provider} 拆解图层并补全被遮挡背景（通常 30–180 秒，切到其他页面不会中断）…"
        );

        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = api::generate(request)
                .and_then(|images| layers::build_scene_layers(images, &cache_dir, &focus_input));
            let _ = tx.send(LayerSplitOutcome { job, result });
            waker.wake();
        });
        self.layer_split.rx = Some(rx);
        self.layer_split.busy = true;
        self.layer_split.error = None;
        self.layer_split.status = status_text;
    }

    pub(crate) fn start_layer_split_subdivide(&mut self, layer_id: &str, waker: cpui::Waker) {
        if self.layer_split.busy {
            return;
        }
        self.layer_split.layer_drag = None;
        let Some(parent_info) = self
            .layer_split
            .layers
            .iter()
            .find(|layer| layer.id == layer_id)
            .map(|layer| {
                (
                    layer.width,
                    layer.height,
                    layer.depth,
                    layer.name.clone(),
                    layer.rgba.clone(),
                    layer.can_subdivide(),
                )
            })
        else {
            return;
        };
        let (w, h, depth, parent_name, parent_rgba, can_subdivide) = parent_info;
        if !can_subdivide {
            self.layer_split.status =
                "背景底图或已达到最大细拆层级（3 级）的图层不支持继续细拆".into();
            return;
        }
        let (channel, api_key, model) = match self.layer_split_api_context() {
            Ok(ctx) => ctx,
            Err(error) => {
                self.layer_split.error = Some(error);
                return;
            }
        };
        let prompt = layers::build_subdivide_prompt(&self.layer_split.sub_hint);
        let mut request = Self::layer_split_image_request(
            &channel,
            api_key,
            model,
            prompt,
            self.layer_split.image_size.clone(),
            api::ImageTask::DecomposeForeground,
        );
        let cache_dir = self.current_assets_dir().join("layers");
        let session_id = self.layer_split.session_id;
        let job = LayerSplitJob::SubLayer {
            session_id,
            parent_id: layer_id.to_string(),
        };
        let provider = channel.name.clone();
        let job_for_outcome = job.clone();
        let status_parent_name = parent_name.clone();

        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            // PNG 编码也在工作线程执行，不阻塞 UI 帧。
            let result = layers::encode_png(w, h, &parent_rgba).and_then(|png_bytes| {
                request.reference_png = Some(png_bytes);
                request.reference_mime_type = Some("image/png".into());
                request.reference_filename = Some("foreground-layer.png".into());
                api::generate(request).and_then(|images| {
                    layers::build_sub_layers(images, w, h, depth, &parent_name, &cache_dir)
                })
            });
            let _ = tx.send(LayerSplitOutcome {
                job: job_for_outcome,
                result,
            });
            waker.wake();
        });
        self.layer_split.rx = Some(rx);
        self.layer_split.busy = true;
        self.layer_split.error = None;
        self.layer_split.selected_layer_id = Some(layer_id.to_string());
        self.layer_split.status = format!(
            "正在通过 {provider} 细拆「{status_parent_name}」（仅输出透明子素材并原位合回图层栈）…"
        );
        self.layer_split.sub_hint.clear();
    }

    pub(crate) fn sync_layer_thumbs(&mut self) {
        self.layer_split
            .thumbs
            .retain(|id, _| self.layer_split.layers.iter().any(|layer| &layer.id == id));
        for layer in &self.layer_split.layers {
            if self.layer_split.thumbs.contains_key(&layer.id) {
                continue;
            }
            let scale = (72.0 / layer.width.max(1) as f32)
                .min(56.0 / layer.height.max(1) as f32)
                .min(1.0);
            let tw = ((layer.width as f32 * scale).round() as u32).max(1);
            let th = ((layer.height as f32 * scale).round() as u32).max(1);
            let small = layers::resize_to_canvas(&layer.rgba, layer.width, layer.height, tw, th);
            if let Some(bitmap) = Bitmap::from_rgba(tw, th, small) {
                self.layer_split.thumbs.insert(layer.id.clone(), bitmap);
            }
        }
    }

    /// 右侧分层结果预览：命中指针位置最上层的可见图层（单层预览只命中当前选中层）。
    /// `pixel` 为主画布像素坐标（浮点，越界或透明像素返回 None）。
    pub(crate) fn layer_split_hit_layer_id(&self, pixel: (f32, f32)) -> Option<String> {
        let (master_w, master_h) = self
            .layer_split
            .layers
            .first()
            .map(|layer| (layer.width, layer.height))?;
        if pixel.0 < 0.0 || pixel.1 < 0.0 {
            return None;
        }
        let x = pixel.0.floor() as u32;
        let y = pixel.1.floor() as u32;
        if x >= master_w || y >= master_h {
            return None;
        }
        let alpha_at = |layer: &layers::SplitLayer| -> bool {
            if layer.width != master_w || layer.height != master_h {
                return false;
            }
            let index = ((y as usize * master_w as usize) + x as usize) * 4 + 3;
            layer.rgba.get(index).copied().unwrap_or(0) > 8
        };
        if self.layer_split.preview_mode == LayerPreviewMode::Single {
            return self
                .layer_split
                .selected_layer()
                .filter(|layer| alpha_at(layer))
                .map(|layer| layer.id.clone());
        }
        self.layer_split
            .layers
            .iter()
            .rev()
            .find(|layer| layer.visible && alpha_at(layer))
            .map(|layer| layer.id.clone())
    }

    /// 在右侧预览中按下：命中可见图层时开始拖动该图层并选中它；未命中返回 false（交给视图平移）。
    /// `pointer` 为窗口指针坐标，`pixel` 为按下位置对应的主画布像素坐标。
    pub(crate) fn begin_layer_split_drag(
        &mut self,
        pointer: (f32, f32),
        pixel: (f32, f32),
    ) -> bool {
        if self.layer_split.busy || self.layer_split.layer_drag.is_some() {
            return false;
        }
        let Some(layer_id) = self.layer_split_hit_layer_id(pixel) else {
            return false;
        };
        let Some(index) = self
            .layer_split
            .layers
            .iter()
            .position(|layer| layer.id == layer_id)
        else {
            return false;
        };
        let (master_w, master_h) = {
            let master = &self.layer_split.layers[0];
            (master.width, master.height)
        };
        let single_mode = self.layer_split.preview_mode == LayerPreviewMode::Single;
        let (layer_name, layer_bitmap, base_bitmap) = {
            let layer = &self.layer_split.layers[index];
            let Some(layer_bitmap) =
                Bitmap::from_rgba(layer.width, layer.height, layer.rgba.clone())
            else {
                return false;
            };
            let base_bitmap = if single_mode {
                None
            } else {
                let rgba = psd::composite_rgba(
                    master_w,
                    master_h,
                    self.layer_split
                        .layers
                        .iter()
                        .filter(|other| other.visible && other.id != layer_id)
                        .map(|other| other.rgba.as_slice()),
                );
                Bitmap::from_rgba(master_w, master_h, rgba)
            };
            (layer.name.clone(), layer_bitmap, base_bitmap)
        };
        self.layer_split.selected_layer_id = Some(layer_id.clone());
        self.layer_split.layer_drag = Some(LayerDragSession {
            layer_id,
            layer_name,
            start_pointer: pointer,
            offset: (0, 0),
            base_bitmap,
            layer_bitmap,
        });
        true
    }

    /// 拖动中：按指针位移与当前显示缩放（每画布像素对应的屏幕像素）更新图层整数偏移。
    pub(crate) fn update_layer_split_drag(
        &mut self,
        pointer: (f32, f32),
        scale_x: f32,
        scale_y: f32,
    ) {
        let Some(drag) = self.layer_split.layer_drag.as_mut() else {
            return;
        };
        let scale_x = if scale_x.is_finite() && scale_x > 0.0 {
            scale_x
        } else {
            1.0
        };
        let scale_y = if scale_y.is_finite() && scale_y > 0.0 {
            scale_y
        } else {
            1.0
        };
        drag.offset = (
            ((pointer.0 - drag.start_pointer.0) / scale_x).round() as i32,
            ((pointer.1 - drag.start_pointer.1) / scale_y).round() as i32,
        );
    }

    /// 松开：把偏移烘焙进图层像素（裁掉越界部分、移出位置填透明），刷新缩略图与合成预览。
    pub(crate) fn finish_layer_split_drag(&mut self) {
        let Some(drag) = self.layer_split.layer_drag.take() else {
            return;
        };
        let (dx, dy) = drag.offset;
        if dx == 0 && dy == 0 {
            return;
        }
        let Some(index) = self
            .layer_split
            .layers
            .iter()
            .position(|layer| layer.id == drag.layer_id)
        else {
            return;
        };
        {
            let layer = &mut self.layer_split.layers[index];
            layer.rgba = layers::shift_layer_rgba(&layer.rgba, layer.width, layer.height, dx, dy);
            // 旧缓存 PNG 已与新位置不符：清掉后导出/置入画布会从最新像素重新编码。
            layer.png_path = None;
        }
        self.layer_split.thumbs.remove(&drag.layer_id);
        self.sync_layer_thumbs();
        self.refresh_layer_split_preview();
        self.layer_split.status = format!(
            "已移动图层「{}」（{:+} px, {:+} px），导出 PSD / PNG 与放入画布将使用调整后的位置",
            drag.layer_name, dx, dy
        );
        self.mark_layer_split_task_dirty();
    }

    pub(crate) fn refresh_layer_split_preview(&mut self) {
        self.layer_split.preview_bitmap = match self.layer_split.preview_mode {
            LayerPreviewMode::Original => self.layer_split.source_bitmap.clone(),
            LayerPreviewMode::Single => self
                .layer_split
                .selected_layer()
                .and_then(|layer| Bitmap::from_rgba(layer.width, layer.height, layer.rgba.clone()))
                .or_else(|| self.layer_split.source_bitmap.clone()),
            LayerPreviewMode::Composite => {
                if self.layer_split.layers.is_empty() {
                    self.layer_split.source_bitmap.clone()
                } else {
                    let (w, h) = (
                        self.layer_split.layers[0].width,
                        self.layer_split.layers[0].height,
                    );
                    let rgba = psd::composite_rgba(
                        w,
                        h,
                        self.layer_split
                            .layers
                            .iter()
                            .filter(|layer| layer.visible)
                            .map(|layer| layer.rgba.as_slice()),
                    );
                    Bitmap::from_rgba(w, h, rgba)
                }
            }
        };
    }

    pub(crate) fn undo_layer_subdivide(&mut self) {
        if self.layer_split.busy {
            return;
        }
        self.layer_split.layer_drag = None;
        if let Some(restored_id) =
            layers::undo_last_subdivide(&mut self.layer_split.layers, &mut self.layer_split.backups)
        {
            self.layer_split.selected_layer_id = Some(restored_id);
            self.layer_split.preview_mode = LayerPreviewMode::Composite;
            self.sync_layer_thumbs();
            self.refresh_layer_split_preview();
            self.layer_split.status = "已撤销最近一次细拆，原父图层已回到图层栈原位".into();
            self.mark_layer_split_task_dirty();
        }
    }

    pub(crate) fn poll_layer_split(&mut self, waker: cpui::Waker) -> bool {
        let job_outcome = self.layer_split.rx.as_ref().map(Receiver::try_recv);
        match job_outcome {
            Some(Ok(outcome)) => {
                self.layer_split.rx = None;
                self.layer_split.busy = false;
                if outcome.job.session_id() != self.layer_split.session_id {
                    self.layer_split.status = "已忽略过期图片会话的拆层返回结果".into();
                } else {
                    let (message, is_warning) = self.apply_layer_split_outcome(outcome);
                    let level = if is_warning {
                        ToastLevel::Warning
                    } else {
                        ToastLevel::Success
                    };
                    self.queue_toast(message, level, Some("layer-split-task"));
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.layer_split.rx = None;
                self.layer_split.busy = false;
                self.layer_split.error = Some("拆层任务线程意外中断".into());
                self.queue_toast(
                    "智能分层任务意外中断",
                    ToastLevel::Danger,
                    Some("layer-split-task"),
                );
            }
            Some(Err(TryRecvError::Empty)) | None => {}
        }

        let export_outcome = self.layer_split.export_rx.as_ref().map(Receiver::try_recv);
        match export_outcome {
            Some(Ok(export)) => {
                self.layer_split.export_rx = None;
                self.layer_split.export_busy = false;
                match export {
                    LayerSplitExportOutcome::Psd(Ok((path, count))) => {
                        let message =
                            format!("已导出分层 PSD（{count} 个图层）：{}", path.display());
                        self.layer_split.status = message.clone();
                        self.queue_toast(message, ToastLevel::Success, Some("layer-split-export"));
                    }
                    LayerSplitExportOutcome::Psd(Err(error)) => {
                        self.layer_split.error = Some(format!("导出 PSD 失败：{error}"));
                        self.queue_toast(
                            format!("导出 PSD 失败：{error}"),
                            ToastLevel::Danger,
                            Some("layer-split-export"),
                        );
                    }
                    LayerSplitExportOutcome::PngFolder(Ok((dir, count))) => {
                        let message =
                            format!("已导出 {count} 张对齐图层 PNG 到文件夹：{}", dir.display());
                        self.layer_split.status = message.clone();
                        self.queue_toast(message, ToastLevel::Success, Some("layer-split-export"));
                    }
                    LayerSplitExportOutcome::PngFolder(Err(error)) => {
                        self.layer_split.error = Some(format!("导出图层 PNG 失败：{error}"));
                        self.queue_toast(
                            format!("导出图层 PNG 失败：{error}"),
                            ToastLevel::Danger,
                            Some("layer-split-export"),
                        );
                    }
                    LayerSplitExportOutcome::CanvasAssets(Ok(items)) => {
                        let count = self.insert_layer_assets_into_canvas(items);
                        if count > 0 {
                            let message = format!(
                                "已把 {count} 个可见图层按原坐标叠放到无限画布，可在画布「图层」面板调整上下顺序"
                            );
                            self.layer_split.status = message.clone();
                            self.queue_toast(
                                message,
                                ToastLevel::Success,
                                Some("layer-split-export"),
                            );
                        } else {
                            self.layer_split.error =
                                Some("放入画布失败：图层写入图片目录失败".into());
                            self.queue_toast(
                                "放入画布失败，请检查存储目录权限",
                                ToastLevel::Warning,
                                Some("layer-split-export"),
                            );
                        }
                    }
                    LayerSplitExportOutcome::CanvasAssets(Err(error)) => {
                        self.layer_split.error = Some(format!("放入画布失败：{error}"));
                        self.queue_toast(
                            format!("放入画布失败：{error}"),
                            ToastLevel::Danger,
                            Some("layer-split-export"),
                        );
                    }
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.layer_split.export_rx = None;
                self.layer_split.export_busy = false;
                self.queue_toast(
                    "导出任务意外中断",
                    ToastLevel::Danger,
                    Some("layer-split-export"),
                );
            }
            Some(Err(TryRecvError::Empty)) | None => {}
        }

        let task_save_busy = self.poll_layer_split_task_save(waker);
        self.layer_split.busy || self.layer_split.export_busy || task_save_busy
    }

    /// 纯状态迁移：返回 (toast 文案, 是否为警告)，方便在后台轮询与测试中复用。
    pub(crate) fn apply_layer_split_outcome(
        &mut self,
        outcome: LayerSplitOutcome,
    ) -> (String, bool) {
        self.layer_split.layer_drag = None;
        let is_sub = outcome.job.is_subdivide();
        let fail_prefix = if is_sub {
            "细拆失败"
        } else {
            "智能分层失败"
        };
        match outcome.result {
            Err(error) => {
                let message = layer_split_error_with_hint(format!("{fail_prefix}：{error}"));
                self.layer_split.error = Some(message.clone());
                (message, true)
            }
            Ok(new_layers) => {
                self.layer_split.error = None;
                if !is_sub {
                    let count = new_layers.len();
                    self.layer_split.layers = new_layers;
                    self.layer_split.backups.clear();
                    self.layer_split.selected_layer_id = self
                        .layer_split
                        .layers
                        .iter()
                        .find(|layer| !layer.is_background)
                        .or_else(|| self.layer_split.layers.first())
                        .map(|layer| layer.id.clone());
                    self.layer_split.preview_mode = LayerPreviewMode::Composite;
                    self.layer_split.result_view.reset();
                    self.layer_split.status = format!(
                        "拆解完成：{count} 个图层（背景已自动补全遮挡）。可导出 PSD，或对某个前景层点「细拆」继续拆分。"
                    );
                    self.sync_layer_thumbs();
                    self.refresh_layer_split_preview();
                    // 新一次拆层结果作为独立任务保存（旧任务保留在历史列表）。
                    self.layer_split.current_task = None;
                    self.mark_layer_split_task_dirty();
                    return (format!("智能分层完成：拆出 {count} 个图层"), false);
                }

                let LayerSplitJob::SubLayer { parent_id, .. } = outcome.job else {
                    return ("拆层结果已处理".into(), false);
                };
                let count = new_layers.len();
                let first_child_id = new_layers.first().map(|layer| layer.id.clone());
                if let Some(pos) = self
                    .layer_split
                    .layers
                    .iter()
                    .position(|layer| layer.id == parent_id)
                {
                    let parent = self.layer_split.layers.remove(pos);
                    let parent_name = parent.name.clone();
                    let child_ids: Vec<String> =
                        new_layers.iter().map(|layer| layer.id.clone()).collect();
                    self.layer_split.backups.push(layers::SubdivideBackup {
                        parent,
                        parent_index: pos,
                        child_ids,
                    });
                    self.layer_split.layers.splice(pos..pos, new_layers);
                    self.layer_split.status = format!(
                        "已把「{parent_name}」细拆为 {count} 个子图层并原位合回图层栈（导出的 PSD 将包含这些子层）。"
                    );
                    self.layer_split.selected_layer_id = first_child_id;
                    self.layer_split.preview_mode = LayerPreviewMode::Composite;
                    self.layer_split.result_view.reset();
                    self.sync_layer_thumbs();
                    self.refresh_layer_split_preview();
                    self.mark_layer_split_task_dirty();
                    return (format!("细拆完成：原位合入 {count} 个子图层"), false);
                }

                self.layer_split.layers.extend(new_layers);
                self.layer_split.selected_layer_id = first_child_id;
                self.layer_split.preview_mode = LayerPreviewMode::Composite;
                self.layer_split.result_view.reset();
                self.sync_layer_thumbs();
                self.refresh_layer_split_preview();
                self.layer_split.status =
                    format!("细拆完成（{count} 层），但原父层不在栈中，子层已追加到末尾");
                self.mark_layer_split_task_dirty();
                (self.layer_split.status.clone(), true)
            }
        }
    }

    pub(crate) fn open_layer_split_with_source_keep_page(&mut self, path: PathBuf) {
        let name = path
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| "画布图片.png".into());
        if let Ok(bytes) = fs::read(&path)
            && let Err(error) = self.set_layer_split_source_bytes(bytes, name, Some(path))
        {
            self.layer_split.error = Some(error);
        }
    }
}

/// 给 sub2api / Gemini 常见网关错误附上可操作的排查指引，拼在原始错误后面一并展示。
fn layer_split_error_with_hint(raw: String) -> String {
    let hint = if raw.contains("API key group platform is not gemini") {
        "（当前 Key 所属分组不是 Gemini 平台（多为 Antigravity 分组）：请把接口地址改为带 /antigravity 前缀的地址，例如 https://域名/antigravity）"
    } else if raw.contains("Images API is not supported for this platform") {
        "（当前分组平台不支持 /v1/images/* 接口：请改用 Gemini 原生协议，Antigravity 分组地址需带 /antigravity 前缀）"
    } else if raw.contains("is not available for this group") {
        "（模型被分组白名单拦截：请到 sub2api 后台为该分组放行此模型，或改选已放行的模型）"
    } else if raw.contains("Image generation is not enabled for this group") {
        "（分组未开启生图权限：请到 sub2api 后台为该分组开启「允许生图」）"
    } else if raw.contains("No available Gemini accounts") {
        "（分组内无可调度的 Gemini 账号：请检查 sub2api 分组是否绑定了正常账号、模型映射或渠道限制是否挡住了该模型）"
    } else if raw.contains("Invalid API key") || raw.contains("API key is required") {
        "（密钥未通过鉴权：请检查该接口保存的 API Key 是否正确且未停用）"
    } else if raw.contains("NOT_FOUND") || raw.contains("404") {
        "（端点或模型未找到：请确认分组平台对应的前缀——Gemini 分组用根域名/v1beta，Antigravity 分组用 /antigravity/v1beta）"
    } else {
        ""
    };
    format!("{raw}{hint}")
}
