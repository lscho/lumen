use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::sync::mpsc::TryRecvError;
use std::thread;
use uuid::Uuid;

use cpui::Bitmap;

use crate::api;
use crate::app::config::Channel;
use crate::app::config::sanitize_concurrency;
use crate::app::state::Workbench;
use crate::storage::credentials::CredentialStore;
use crate::storage::paths::decode_bitmap;
use crate::storage::paths::load_bitmap_from_path;
use crate::studio::ratio::dimensions_for_ratio_resolution_custom;

/// 一次生图批次的元信息（发起时确定，与生成结果一起用于落盘、入库与提示）。
#[cfg(test)]
pub(crate) struct GenerationOutcome {
    pub(crate) result: Result<Vec<api::ImageResult>, String>,
    pub(crate) prompt: String,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) quantity: usize,
    /// 发起生成时确定的保存目录（避免生成途中用户切换模式或改设置导致存错目录）。
    pub(crate) save_dir: PathBuf,
}

/// 单张生图请求在批次中的状态：等待调度 → 生成中 → 完成（已解码位图可即时预览）/ 失败。
pub(crate) enum GenerationSlotState {
    Queued,
    Running,
    Ready {
        bitmap: Bitmap,
        image: api::ImageResult,
    },
    Failed(String),
}

impl GenerationSlotState {
    pub(crate) fn is_settled(&self) -> bool {
        matches!(self, Self::Ready { .. } | Self::Failed(_))
    }
}

pub(crate) struct GenerationSlot {
    pub(crate) state: GenerationSlotState,
}

/// 并发生图批次：把「生成 N 张」拆成 N 个单张请求，同时最多运行
/// `min(全局并发上限, 接口最大并发, N)` 个，其余保持等待中，由 [`Workbench::poll_generation`] 推进调度。
pub(crate) struct GenerationBatch {
    pub(crate) prompt: String,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) quantity: usize,
    pub(crate) save_dir: PathBuf,
    /// 请求尺寸（像素宽高），用于占位卡片按目标比例预留空间。
    pub(crate) preview_size: (f32, f32),
    pub(crate) slots: Vec<GenerationSlot>,
    /// 本批次实际并发上限。
    pub(crate) limit: usize,
    /// 请求模板：每启动一张任务时克隆一份并把 `quantity` 固定为 1。
    request: api::ImageRequest,
    next_to_launch: usize,
    running: usize,
    tx: Sender<(usize, Result<Vec<api::ImageResult>, String>)>,
    rx: Receiver<(usize, Result<Vec<api::ImageResult>, String>)>,
}

impl GenerationBatch {
    /// 在并发上限内启动尽可能多的等待任务。
    fn launch_ready(&mut self) {
        while self.running < self.limit && self.next_to_launch < self.slots.len() {
            let index = self.next_to_launch;
            self.next_to_launch += 1;
            self.running += 1;
            self.slots[index].state = GenerationSlotState::Running;
            let mut request = self.request.clone();
            // 每张图片独立请求：避免依赖服务端批量返回，同时可分别显示进度与并发执行。
            request.quantity = 1;
            let tx = self.tx.clone();
            thread::spawn(move || {
                let result = api::generate(request);
                let _ = tx.send((index, result));
            });
        }
    }
}

/// 从请求尺寸字符串（如 `1024x1024`）解析像素宽高；无法解析时回退正方形。
fn preview_size_from_request(size: &str) -> (f32, f32) {
    let mut parts = size.split(['x', 'X', '*']);
    let width = parts.next().and_then(|v| v.trim().parse::<f32>().ok());
    let height = parts.next().and_then(|v| v.trim().parse::<f32>().ok());
    match (width, height) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => (w, h),
        _ => (1024.0, 1024.0),
    }
}

impl Workbench {
    pub(crate) fn init_studio_batch(&mut self) {
        let paths = self.db.latest_batch_asset_paths();
        let mut valid_paths = Vec::new();
        let mut bitmaps = Vec::new();
        for path in paths.into_iter().take(10) {
            if let Some(bitmap) = load_bitmap_from_path(&path) {
                valid_paths.push(path);
                bitmaps.push(bitmap);
            }
        }
        if !bitmaps.is_empty() {
            self.studio_paths = valid_paths;
            self.studio_bitmaps = bitmaps;
            self.selected = 0;
        }
    }

    /// 当前工作台选中的生成结果路径（文生图与图生图共用同一批结果）。
    pub(crate) fn current_studio_result_path(&self) -> Option<PathBuf> {
        let count = self.studio_paths.len().min(self.studio_bitmaps.len());
        if count == 0 {
            return None;
        }
        self.studio_paths.get(self.selected.min(count - 1)).cloned()
    }

    pub(crate) fn start_generation(&mut self) {
        self.start_generation_with_reference(None);
    }

    pub(crate) fn start_generation_with_reference(&mut self, reference_override: Option<PathBuf>) {
        self.start_generation_with_options(reference_override, None, None, None);
    }

    pub(crate) fn start_generation_with_options(
        &mut self,
        reference_override: Option<PathBuf>,
        mask_override: Option<Vec<u8>>,
        channel_override: Option<Channel>,
        model_override: Option<String>,
    ) {
        // 同一时间只保留一个生图批次：忙碌期间重复触发直接忽略，避免覆盖在途任务。
        if self.generation_busy {
            return;
        }
        let Some(channel) = channel_override.or_else(|| self.selected_channel_config()) else {
            self.generation_status = Some("请先在设置 › 接口中添加并选择接口".into());
            self.generated_notice = Some("尚未配置生图接口".into());
            return;
        };
        let quantity = self.quantity_count();
        let provider = channel.name.clone();
        let prompt = self.prompt.clone();
        let model_override = model_override
            .map(|m| m.trim().to_owned())
            .filter(|m| !m.is_empty());
        let api_model = model_override.unwrap_or_else(|| self.resolved_api_model(&channel));
        let model = api_model.clone();
        let reference_paths = if self.generation_mode == 1 {
            reference_override
                .map(|path| vec![path])
                .unwrap_or_else(|| self.reference_paths.clone())
        } else {
            Vec::new()
        };
        if self.generation_mode == 1 && reference_paths.is_empty() {
            self.generation_status = Some("图生图至少需要一张参考图".into());
            return;
        }
        let key = CredentialStore::get(&channel.id);
        let Some(api_key) = key else {
            self.generation_status = Some(format!(
                "{} 尚未设置 API Key，请到「设置 › 接口」填写密钥后再生成",
                channel.name
            ));
            self.generated_notice = None;
            return;
        };
        if mask_override.is_some()
            && channel
                .protocol_name()
                .to_ascii_lowercase()
                .contains("gemini")
        {
            self.generation_status =
                Some("当前 Gemini 接口不支持局部蒙版重绘，请切换到 OpenAI 兼容接口".into());
            return;
        }
        let supported_granularities = channel.supported_granularities();
        let request_resolution = if supported_granularities
            .iter()
            .any(|value| value == &self.resolution)
        {
            self.resolution.clone()
        } else {
            supported_granularities[0].clone()
        };
        let request_size = dimensions_for_ratio_resolution_custom(
            &self.aspect_ratio,
            &self.custom_ratio_w,
            &self.custom_ratio_h,
            &request_resolution,
        );
        let request_aspect_ratio = self.gemini_aspect_ratio_value();
        let is_gpt_image = api_model.to_ascii_lowercase().contains("gpt-image");
        let request = api::ImageRequest {
            base_url: channel.base_url.clone(),
            api_key,
            protocol: channel.protocol_name().to_string(),
            model: api_model.clone(),
            prompt: prompt.clone(),
            quantity,
            task: api::ImageTask::Generate,
            size: request_size.clone(),
            aspect_ratio: request_aspect_ratio,
            image_size: request_resolution,
            quality: is_gpt_image.then(|| self.quality.clone()),
            output_format: is_gpt_image.then(|| self.output_format.clone()),
            reference_png: reference_paths.first().and_then(|path| fs::read(path).ok()),
            reference_mime_type: reference_paths.first().map(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .map(api::image_mime_type)
                    .unwrap_or("image/png")
                    .to_string()
            }),
            reference_filename: reference_paths.first().map(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .filter(|name| !name.is_empty())
                    .unwrap_or("reference.png")
                    .to_string()
            }),
            reference_images: reference_paths
                .iter()
                .filter_map(|path| {
                    let bytes = fs::read(path).ok()?;
                    let filename = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("reference.png")
                        .to_string();
                    Some(api::ReferenceImage {
                        mime_type: api::image_mime_type(&filename).to_string(),
                        filename,
                        bytes,
                    })
                })
                .collect(),
            mask_png: mask_override,
        };
        let save_dir = if self.generation_mode == 1 || request.mask_png.is_some() {
            self.image_to_image_storage_dir()
        } else {
            self.text_to_image_storage_dir()
        };
        let total = quantity.max(1);
        let limit = sanitize_concurrency(self.generation_concurrency)
            .min(channel.max_concurrency())
            .min(total)
            .max(1);
        let (tx, rx) = mpsc::channel();
        let slots = (0..total)
            .map(|_| GenerationSlot {
                state: GenerationSlotState::Queued,
            })
            .collect();
        let preview_size = preview_size_from_request(&request.size);
        let mut batch = GenerationBatch {
            prompt,
            provider: provider.clone(),
            model,
            quantity: total,
            save_dir,
            preview_size,
            slots,
            limit,
            request,
            next_to_launch: 0,
            running: 0,
            tx,
            rx,
        };
        batch.launch_ready();
        self.generation_batch = Some(batch);
        self.generation_busy = true;
        self.generation_status = Some(format!("正在通过 {provider} 生成…"));
        self.generated_notice = None;
    }

    pub(crate) fn poll_generation(&mut self) {
        let Some(batch) = self.generation_batch.as_mut() else {
            return;
        };
        let mut completed: Vec<(usize, Result<Vec<api::ImageResult>, String>)> = Vec::new();
        let mut disconnected = false;
        loop {
            match batch.rx.try_recv() {
                Ok(item) => completed.push(item),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        for (index, result) in completed {
            let Some(slot) = batch.slots.get_mut(index) else {
                continue;
            };
            batch.running = batch.running.saturating_sub(1);
            slot.state = match result {
                Ok(images) => match images.into_iter().next() {
                    Some(image) => match decode_bitmap(&image.bytes, &image.mime_type) {
                        Some(bitmap) => {
                            let (width, height) = bitmap.size();
                            if crate::layers::is_placeholder_dimensions(width, height) {
                                GenerationSlotState::Failed(format!(
                                    "接口返回了无效占位图（{width}×{height} 像素），通常是上游安全拦截或生成服务异常，请重试"
                                ))
                            } else {
                                GenerationSlotState::Ready { bitmap, image }
                            }
                        }
                        None => GenerationSlotState::Failed("无法解码返回的图片".into()),
                    },
                    None => GenerationSlotState::Failed("通道没有返回图片".into()),
                },
                Err(error) => GenerationSlotState::Failed(error),
            };
        }
        if disconnected {
            // 发送端全部丢失（工作线程异常退出）：把未完成的槽位标记失败并结束本批次。
            for slot in &mut batch.slots {
                if !slot.state.is_settled() {
                    slot.state = GenerationSlotState::Failed("生成任务意外中断".into());
                }
            }
        }
        batch.launch_ready();
        let all_settled = batch.slots.iter().all(|slot| slot.state.is_settled());
        if all_settled || disconnected {
            self.finalize_generation_batch();
        }
    }

    /// 批次全部结束后汇总成功结果落盘、入库；失败项记录原因用于状态提示。
    fn finalize_generation_batch(&mut self) {
        let Some(batch) = self.generation_batch.take() else {
            return;
        };
        self.generation_busy = false;
        let mut results = Vec::new();
        let mut errors = Vec::new();
        for slot in batch.slots {
            match slot.state {
                GenerationSlotState::Ready { image, .. } => results.push(image),
                GenerationSlotState::Failed(error) => errors.push(error),
                GenerationSlotState::Queued | GenerationSlotState::Running => {
                    errors.push("生成任务意外中断".into());
                }
            }
        }
        self.commit_generation_results(
            batch.prompt,
            batch.provider,
            batch.model,
            batch.quantity,
            batch.save_dir,
            results,
            errors,
        );
    }

    pub(crate) fn start_connection_test(&mut self, channel: Channel) {
        let Some(api_key) = CredentialStore::get(&channel.id) else {
            self.settings_notice = Some(format!("{} 尚未设置 API Key", channel.name));
            return;
        };
        let model = self.resolved_api_model(&channel);
        let (tx, rx) = mpsc::channel();
        self.connection_rx = Some(rx);
        self.connection_busy = true;
        self.settings_notice = Some(format!("正在测试 {}…", channel.name));
        thread::spawn(move || {
            let result =
                api::test_connection(&channel.base_url, &api_key, channel.protocol_name(), &model);
            let _ = tx.send((channel.name, result));
        });
    }

    pub(crate) fn poll_connection(&mut self) {
        let Some(receiver) = self.connection_rx.as_ref() else {
            return;
        };
        match receiver.try_recv() {
            Ok((channel, result)) => {
                self.connection_rx = None;
                self.connection_busy = false;
                self.settings_notice = Some(match result {
                    Ok(()) => format!("{channel} 连接成功"),
                    Err(error) => format!("{channel} 连接失败：{error}"),
                });
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.connection_rx = None;
                self.connection_busy = false;
                self.settings_notice = Some("连接测试意外中断".into());
            }
        }
    }

    /// 兼容单结果路径：把一次完整的生成结果按原有语义落入资料库（测试与旧调用方使用）。
    #[cfg(test)]
    pub(crate) fn apply_generation(&mut self, outcome: GenerationOutcome) {
        match outcome.result {
            Ok(results) => self.commit_generation_results(
                outcome.prompt,
                outcome.provider,
                outcome.model,
                outcome.quantity,
                outcome.save_dir,
                results,
                Vec::new(),
            ),
            Err(error) => {
                self.generation_busy = false;
                self.generation_status = Some(format!("生成失败：{error}"));
            }
        }
    }

    /// 统一落盘与入库：写入生成目录（失败回退资料库目录）、更新工作台结果与画布节点、写入历史。
    #[allow(clippy::too_many_arguments)]
    fn commit_generation_results(
        &mut self,
        prompt: String,
        provider: String,
        model: String,
        quantity: usize,
        save_dir: PathBuf,
        results: Vec<api::ImageResult>,
        mut errors: Vec<String>,
    ) {
        // 上游失败时可能返回 8×6 之类的灰色占位图：直接视为失败，不落盘、不入库。
        let results: Vec<api::ImageResult> = results
            .into_iter()
            .filter_map(
                |image| match crate::layers::placeholder_image_error(&image.bytes) {
                    Some(error) => {
                        errors.push(error);
                        None
                    }
                    None => Some(image),
                },
            )
            .collect();
        if results.is_empty() {
            let status = match errors.first() {
                Some(error) => format!("生成失败：{error}"),
                None => "通道没有返回图片".into(),
            };
            self.generation_status = Some(status);
            return;
        }
        let batch_id = Uuid::new_v4().simple().to_string();
        let fallback_dir = self.current_assets_dir();
        let mut write_dir = save_dir;
        if fs::create_dir_all(&write_dir).is_err() {
            write_dir = fallback_dir.clone();
        }
        let _ = fs::create_dir_all(&write_dir);
        let mut paths = Vec::new();
        let mut decoded = Vec::new();
        for (index, image) in results.iter().enumerate() {
            let extension = if image.mime_type.contains("jpeg") {
                "jpg"
            } else if image.mime_type.contains("webp") {
                "webp"
            } else {
                "png"
            };
            let file_name = format!("{batch_id}-{index}.{extension}");
            let mut path = write_dir.join(&file_name);
            if fs::write(&path, &image.bytes).is_err() {
                // 自定义目录被删除、拔盘或无权限时回退到原资料库目录，避免已生成的图丢失。
                if write_dir != fallback_dir {
                    let _ = fs::create_dir_all(&fallback_dir);
                    let alt = fallback_dir.join(&file_name);
                    if fs::write(&alt, &image.bytes).is_ok() {
                        path = alt;
                    } else {
                        continue;
                    }
                } else {
                    continue;
                }
            }
            if let Some(bitmap) = decode_bitmap(&image.bytes, &image.mime_type) {
                decoded.push(bitmap);
                paths.push(path);
            }
        }
        if paths.is_empty() {
            let status = match errors.first() {
                Some(error) => format!("生成失败：{error}"),
                None => "生成结果保存失败，请检查保存目录".into(),
            };
            self.generation_status = Some(status);
            return;
        }
        self.studio_paths = paths.clone();
        self.studio_bitmaps = decoded;
        self.selected = 0;
        let first_asset_index = self.local_assets.len();
        self.local_assets.extend(paths.iter().cloned());
        for (i, bitmap) in self.studio_bitmaps.iter().enumerate() {
            self.canvas_bitmaps
                .insert(first_asset_index + i, Some(bitmap.clone()));
        }
        self.append_canvas_result_nodes(&model, first_asset_index, paths.len());
        self.db
            .record_batch(&prompt, &provider, &model, quantity, &paths);
        let saved = paths.len();
        let status = if let Some(first_error) = errors.first() {
            if errors.len() > 1 {
                format!(
                    "已通过 {provider} 生成并保存 {saved} 张（{} 张失败：{first_error} 等）",
                    errors.len()
                )
            } else {
                format!("已通过 {provider} 生成并保存 {saved} 张（1 张失败：{first_error}）")
            }
        } else {
            format!("已通过 {provider} 生成并保存 {saved} 张")
        };
        self.generation_status = Some(status);
        self.generated_notice = Some("结果已保存到本地资料库".into());
        self.save();
    }
}
