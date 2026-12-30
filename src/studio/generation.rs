use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::mpsc::TryRecvError;
use std::thread;
use uuid::Uuid;

use crate::api;
use crate::app::config::Channel;
use crate::app::state::Workbench;
use crate::storage::credentials::CredentialStore;
use crate::storage::paths::decode_bitmap;
use crate::storage::paths::load_bitmap_from_path;
use crate::studio::ratio::dimensions_for_ratio_resolution_custom;

pub(crate) struct GenerationOutcome {
    pub(crate) result: Result<Vec<api::ImageResult>, String>,
    pub(crate) prompt: String,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) quantity: usize,
    /// 发起生成时确定的保存目录（避免生成途中用户切换模式或改设置导致存错目录）。
    pub(crate) save_dir: PathBuf,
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
            size: request_size,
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
        let (tx, rx) = mpsc::channel();
        self.generation_rx = Some(rx);
        self.generation_busy = true;
        self.generation_status = Some(format!("正在通过 {provider} 生成…"));
        self.generated_notice = None;
        thread::spawn(move || {
            let result = api::generate(request);
            let _ = tx.send(GenerationOutcome {
                result,
                prompt,
                provider,
                model,
                quantity,
                save_dir,
            });
        });
    }

    pub(crate) fn poll_generation(&mut self) {
        let Some(receiver) = self.generation_rx.as_ref() else {
            return;
        };
        match receiver.try_recv() {
            Ok(outcome) => {
                self.generation_rx = None;
                self.generation_busy = false;
                self.apply_generation(outcome);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.generation_rx = None;
                self.generation_busy = false;
                self.generation_status = Some("生成任务意外中断".into());
            }
        }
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

    pub(crate) fn apply_generation(&mut self, outcome: GenerationOutcome) {
        let results = match outcome.result {
            Ok(results) => results,
            Err(error) => {
                self.generation_status = Some(format!("生成失败：{error}"));
                return;
            }
        };
        if results.is_empty() {
            self.generation_status = Some("通道没有返回图片".into());
            return;
        }
        let batch_id = Uuid::new_v4().simple().to_string();
        let fallback_dir = self.current_assets_dir();
        let mut write_dir = outcome.save_dir.clone();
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
        self.studio_paths = paths.clone();
        self.studio_bitmaps = decoded;
        self.selected = 0;
        let first_asset_index = self.local_assets.len();
        self.local_assets.extend(paths.iter().cloned());
        if !paths.is_empty() {
            for (i, bitmap) in self.studio_bitmaps.iter().enumerate() {
                self.canvas_bitmaps
                    .insert(first_asset_index + i, Some(bitmap.clone()));
            }
            self.append_canvas_result_nodes(&outcome.model, first_asset_index, paths.len());
        }
        self.db.record_batch(
            &outcome.prompt,
            &outcome.provider,
            &outcome.model,
            outcome.quantity,
            &paths,
        );
        self.generation_status = Some(format!(
            "已通过 {} 生成并保存 {} 张",
            outcome.provider,
            paths.len()
        ));
        self.generated_notice = Some("结果已保存到本地资料库".into());
        self.save();
    }
}
