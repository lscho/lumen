use std::sync::mpsc;
use std::sync::mpsc::TryRecvError;
use std::thread;
use uuid::Uuid;

use crate::api;
use crate::app::config::Channel;
use crate::app::config::ModelFetchTarget;
use crate::app::config::default_channel_granularities;
use crate::app::config::default_channel_max_concurrency;
use crate::app::config::default_interface_granularities;
use crate::app::config::merge_model_lists;
use crate::app::config::sanitize_granularities;
use crate::app::config::sanitize_model_list;
use crate::app::state::Workbench;
use crate::app::window_spec::interface_form_window_id;
use crate::storage::credentials::CredentialStore;
use crate::studio::ratio::custom_ratio_label;
use crate::studio::ratio::dimensions_for_ratio_resolution_custom;
use crate::studio::ratio::normalize_custom_ratio_text;

impl Workbench {
    pub(crate) fn refresh_size(&mut self) {
        self.size = dimensions_for_ratio_resolution_custom(
            &self.aspect_ratio,
            &self.custom_ratio_w,
            &self.custom_ratio_h,
            &self.resolution,
        );
    }

    /// 当前选中接口支持的分辨率粒度（未选择接口时展示全部四档）。
    pub(crate) fn current_supported_granularities(&self) -> Vec<String> {
        self.selected_channel_config()
            .map(|channel| channel.supported_granularities())
            .unwrap_or_else(default_channel_granularities)
    }

    /// 保证 `self.resolution` 落在当前接口支持的粒度内，并同步 `self.size`。
    pub(crate) fn normalize_resolution_for_channel(&mut self) -> Vec<String> {
        let supported = self.current_supported_granularities();
        if !supported.iter().any(|value| value == &self.resolution) {
            self.resolution = supported[0].clone();
            self.refresh_size();
            self.save();
        }
        supported
    }

    pub(crate) fn set_aspect_ratio(&mut self, ratio: &str) {
        self.aspect_ratio = ratio.to_string();
        self.refresh_size();
        self.save();
    }

    pub(crate) fn set_resolution(&mut self, resolution: &str) {
        self.resolution = resolution.to_string();
        self.refresh_size();
        self.save();
    }

    pub(crate) fn set_custom_ratio_input(&mut self) {
        self.custom_ratio_w = self
            .custom_ratio_w
            .chars()
            .filter(|ch| ch.is_ascii_digit())
            .take(2)
            .collect();
        self.custom_ratio_h = self
            .custom_ratio_h
            .chars()
            .filter(|ch| ch.is_ascii_digit())
            .take(2)
            .collect();
        self.aspect_ratio = "custom".into();
        self.refresh_size();
        self.save();
    }

    pub(crate) fn commit_custom_ratio_input(&mut self) {
        self.custom_ratio_w = normalize_custom_ratio_text(&self.custom_ratio_w);
        self.custom_ratio_h = normalize_custom_ratio_text(&self.custom_ratio_h);
        self.aspect_ratio = "custom".into();
        self.refresh_size();
        self.save();
    }

    pub(crate) fn gemini_aspect_ratio_value(&self) -> String {
        if self.aspect_ratio == "custom" {
            custom_ratio_label(&self.custom_ratio_w, &self.custom_ratio_h)
        } else {
            self.aspect_ratio.clone()
        }
    }

    pub(crate) fn set_quantity(&mut self, quantity: &str) {
        self.quantity = quantity.into();
        if quantity != "自定义" {
            self.custom_quantity = quantity.to_string();
        }
        self.save();
    }

    pub(crate) fn quantity_count(&self) -> usize {
        match self.quantity.as_str() {
            "1 张" => 1,
            "2 张" => 2,
            "3 张" => 3,
            "5 张" => 5,
            "自定义" => self
                .custom_quantity
                .parse::<usize>()
                .unwrap_or(1)
                .clamp(1, 10),
            _ => 1,
        }
    }

    pub(crate) fn selected_channel_config(&self) -> Option<Channel> {
        self.store
            .state
            .channels
            .iter()
            .find(|channel| channel.name == self.channel)
            .cloned()
    }

    pub(crate) fn normalize_model_for_channel(&mut self) {
        if self.store.state.channels.is_empty() {
            return;
        }
        let mut changed = false;
        if !self
            .store
            .state
            .channels
            .iter()
            .any(|channel| channel.name == self.channel)
        {
            self.channel = self.store.state.channels[0].name.clone();
            changed = true;
        }
        if let Some(channel) = self.selected_channel_config() {
            let preferred = self.model.trim();
            let resolved = if channel.contains_model(preferred) {
                preferred.to_string()
            } else {
                channel.default_model()
            };
            if !resolved.is_empty() && self.model != resolved {
                self.model = resolved;
                changed = true;
            }
        }
        if changed {
            self.save();
        }
    }

    pub(crate) fn resolved_api_model(&self, channel: &Channel) -> String {
        let preferred = if self.channel == channel.name {
            self.model.trim().to_string()
        } else {
            channel.default_model()
        };
        if channel.contains_model(&preferred) {
            preferred
        } else {
            let default = channel.default_model();
            if default.is_empty() {
                self.model.trim().to_string()
            } else {
                default
            }
        }
    }

    /// 打开「添加接口 / 编辑接口」原生弹窗并填充表单草稿；`None` 表示新增，`Some(id)` 表示编辑已有接口。
    pub(crate) fn open_interface_form(&mut self, channel_id: Option<&str>) {
        let existing = channel_id
            .and_then(|id| {
                self.store
                    .state
                    .channels
                    .iter()
                    .find(|channel| channel.id == id)
            })
            .cloned();
        self.interface_model.clear();
        self.interface_model_options.clear();
        self.interface_form_notice = None;
        match existing {
            Some(channel) => {
                self.editing_interface_id = Some(channel.id.clone());
                self.interface_name = channel.name.clone();
                self.interface_url = channel.base_url.clone();
                self.interface_protocol = channel.protocol_name().to_string();
                self.interface_models = channel.available_models();
                self.interface_model_options = self.interface_models.clone();
                self.interface_default_model = channel.default_model();
                self.interface_granularities = channel.supported_granularities();
                self.interface_max_concurrency = channel.max_concurrency().to_string();
                self.interface_key = CredentialStore::get(&channel.id).unwrap_or_default();
            }
            None => {
                self.editing_interface_id = None;
                self.interface_name.clear();
                self.interface_url.clear();
                self.interface_protocol = "openai_compatible".into();
                self.interface_models.clear();
                self.interface_default_model.clear();
                self.interface_granularities = default_interface_granularities("openai_compatible");
                self.interface_max_concurrency = default_channel_max_concurrency().to_string();
                self.interface_key.clear();
            }
        }
        self.show_interface_form = true;
        self.raise_windows.push(interface_form_window_id());
    }

    /// 接口表单内切换协议：重置为该协议推荐的默认粒度；新增模式下同时清空旧协议模型草稿。
    pub(crate) fn on_interface_form_protocol_changed(&mut self) {
        self.interface_granularities = default_interface_granularities(&self.interface_protocol);
        if self.editing_interface_id.is_none() {
            self.interface_models.clear();
            self.interface_model_options.clear();
            self.interface_model.clear();
            self.interface_default_model.clear();
        } else if !self
            .interface_models
            .contains(&self.interface_default_model)
        {
            self.interface_default_model =
                self.interface_models.first().cloned().unwrap_or_default();
        }
        self.interface_form_notice = None;
    }

    pub(crate) fn add_interface_model_input(&mut self) {
        let model = self.interface_model.trim().to_string();
        if model.is_empty() {
            return;
        }
        self.interface_models =
            merge_model_lists(&self.interface_models, std::slice::from_ref(&model));
        self.interface_model_options =
            merge_model_lists(&self.interface_model_options, &self.interface_models);
        if !self
            .interface_models
            .contains(&self.interface_default_model)
        {
            self.interface_default_model = model;
        }
        self.interface_model.clear();
    }

    /// 提交接口表单（新增或编辑）：先完成全部校验与凭据写入，再一次性落盘并关闭弹窗；失败返回 false。
    pub(crate) fn submit_interface_form(&mut self) -> bool {
        let name = self.interface_name.trim().to_string();
        let base_url = self.interface_url.trim().to_string();
        let api_key = self.interface_key.trim().to_string();
        let mut selected_models = self.interface_models.clone();
        let pending_model = self.interface_model.trim().to_string();
        if !pending_model.is_empty() {
            selected_models = merge_model_lists(&selected_models, &[pending_model]);
        }
        let models = sanitize_model_list(&selected_models);

        if name.is_empty() || base_url.is_empty() {
            self.interface_form_notice = Some("请填写接口名称和接口地址".into());
            return false;
        }
        if models.is_empty() {
            self.interface_form_notice = Some("请至少添加或获取一个模型".into());
            return false;
        }
        if self.store.state.channels.iter().any(|channel| {
            channel.name == name && Some(&channel.id) != self.editing_interface_id.as_ref()
        }) {
            self.interface_form_notice = Some("接口名称已经存在，请换一个名称".into());
            return false;
        }
        let max_concurrency = match self.interface_max_concurrency.trim() {
            "" => default_channel_max_concurrency(),
            text => match text.parse::<usize>() {
                Ok(value)
                    if (crate::app::config::MIN_CONCURRENCY
                        ..=crate::app::config::MAX_CONCURRENCY)
                        .contains(&value) =>
                {
                    value
                }
                _ => {
                    self.interface_form_notice = Some("最大并发请填写 1–10 的整数".into());
                    return false;
                }
            },
        };

        let editing_index = match self.editing_interface_id.as_ref() {
            Some(id) => {
                let Some(index) = self
                    .store
                    .state
                    .channels
                    .iter()
                    .position(|channel| &channel.id == id)
                else {
                    self.interface_form_notice = Some("接口不存在或已被删除".into());
                    return false;
                };
                if !api_key.is_empty()
                    && let Err(error) = CredentialStore::set(id, &api_key)
                {
                    self.interface_form_notice = Some(format!("API Key 保存失败：{error}"));
                    return false;
                }
                Some(index)
            }
            None => {
                if api_key.is_empty() {
                    self.interface_form_notice = Some("请先填写 API Key，再添加接口".into());
                    return false;
                }
                None
            }
        };

        let id = self
            .editing_interface_id
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        if editing_index.is_none()
            && let Err(error) = CredentialStore::set(&id, &api_key)
        {
            self.interface_form_notice = Some(format!("API Key 保存失败：{error}"));
            return false;
        }

        let kind = if self.interface_protocol == "gemini_native" {
            "Gemini 原生"
        } else {
            "OpenAI 兼容"
        };
        let default_model = if models.contains(&self.interface_default_model) {
            self.interface_default_model.clone()
        } else {
            models[0].clone()
        };
        let granularities = sanitize_granularities(&self.interface_granularities);
        let model_count = models.len();

        if let Some(index) = editing_index {
            let was_selected = self.channel == self.store.state.channels[index].name;
            let channel = &mut self.store.state.channels[index];
            channel.name = name.clone();
            channel.kind = kind.into();
            channel.base_url = base_url;
            channel.model = default_model;
            channel.models = models;
            channel.protocol = self.interface_protocol.clone();
            channel.granularities = granularities;
            channel.max_concurrency = max_concurrency;
            if was_selected {
                self.channel = name.clone();
            }
            self.settings_notice = Some(format!("已保存接口「{name}」的配置"));
        } else {
            self.store.state.channels.push(Channel {
                id,
                name: name.clone(),
                kind: kind.into(),
                base_url,
                model: default_model,
                models,
                enabled: true,
                protocol: self.interface_protocol.clone(),
                granularities,
                max_concurrency,
            });
            self.channel = name;
            self.normalize_model_for_channel();
            self.settings_notice = Some(format!(
                "接口已添加（{model_count} 个模型），API Key 已保存到系统凭据管理器"
            ));
        }
        self.normalize_model_for_channel();
        self.normalize_resolution_for_channel();
        self.save();

        self.interface_name.clear();
        self.interface_url.clear();
        self.interface_key.clear();
        self.interface_model.clear();
        self.interface_models.clear();
        self.interface_model_options.clear();
        self.interface_default_model.clear();
        self.interface_max_concurrency = default_channel_max_concurrency().to_string();
        self.editing_interface_id = None;
        self.interface_form_notice = None;
        self.show_interface_form = false;
        true
    }

    /// 从接口表单当前填写的地址与密钥获取模型列表，结果写入表单草稿并显示在弹窗内。
    pub(crate) fn start_interface_model_fetch(&mut self) {
        if self.model_fetch_busy {
            return;
        }
        let base_url = self.interface_url.trim().to_string();
        let api_key = self.interface_key.trim().to_string();
        if api_key.is_empty() {
            self.interface_form_notice = Some("请先填写 API Key 再获取模型".into());
            return;
        }
        if base_url.is_empty() {
            self.interface_form_notice = Some("请填写接口地址后再获取模型".into());
            return;
        }
        let target = ModelFetchTarget::InterfaceForm;
        let (tx, rx) = mpsc::channel();
        self.model_fetch_rx = Some(rx);
        self.model_fetch_busy = true;
        self.model_fetch_target = Some(target.clone());
        self.interface_form_notice = Some("正在获取模型并筛选 gpt-image…".into());
        thread::spawn(move || {
            let result = api::fetch_openai_image_models(&base_url, &api_key);
            let _ = tx.send((target, result));
        });
    }

    pub(crate) fn poll_model_fetch(&mut self) {
        let Some(receiver) = self.model_fetch_rx.as_ref() else {
            return;
        };
        match receiver.try_recv() {
            Ok((_target, result)) => {
                self.model_fetch_rx = None;
                self.model_fetch_busy = false;
                self.model_fetch_target = None;
                if !self.show_interface_form {
                    // 弹窗在请求期间已关闭：丢弃迟到的结果，避免污染下次打开的表单草稿。
                    return;
                }
                match result {
                    Ok(models) if models.is_empty() => {
                        self.interface_form_notice = Some(
                            "未发现 gpt-image 模型（已过滤文本模型），可手动输入模型 ID".into(),
                        );
                    }
                    Ok(models) => {
                        if self.interface_protocol == "openai_compatible" {
                            self.interface_model_options =
                                merge_model_lists(&self.interface_model_options, &models);
                            self.interface_models =
                                merge_model_lists(&self.interface_models, &models);
                            if !self
                                .interface_models
                                .contains(&self.interface_default_model)
                            {
                                self.interface_default_model =
                                    self.interface_models.first().cloned().unwrap_or_default();
                            }
                            self.interface_form_notice = Some(format!(
                                "已获取 {} 个 gpt-image 模型（文本模型已自动过滤）",
                                models.len()
                            ));
                        } else {
                            self.interface_form_notice =
                                Some("接口协议已切换，未写入先前获取的模型".into());
                        }
                    }
                    Err(error) => {
                        self.interface_form_notice = Some(format!("获取模型失败：{error}"));
                    }
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.model_fetch_rx = None;
                self.model_fetch_busy = false;
                self.model_fetch_target = None;
                if self.show_interface_form {
                    self.interface_form_notice = Some("获取模型任务意外中断".into());
                }
            }
        }
    }
}
