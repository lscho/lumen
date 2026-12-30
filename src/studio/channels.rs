use std::sync::mpsc;
use std::sync::mpsc::TryRecvError;
use std::thread;
use uuid::Uuid;

use crate::api;
use crate::app::config::Channel;
use crate::app::config::ModelFetchTarget;
use crate::app::config::default_channel_granularities;
use crate::app::config::default_interface_granularities;
use crate::app::config::merge_model_lists;
use crate::app::config::sanitize_granularities;
use crate::app::config::sanitize_model_list;
use crate::app::state::Workbench;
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

    pub(crate) fn add_interface_model_input(&mut self) {
        let model = self.interface_model.trim().to_string();
        if model.is_empty() {
            return;
        }
        self.interface_models =
            merge_model_lists(&self.interface_models, std::slice::from_ref(&model));
        self.interface_model_options =
            merge_model_lists(&self.interface_model_options, &self.interface_models);
        self.interface_model.clear();
    }

    pub(crate) fn add_interface_from_form(&mut self) {
        let name = self.interface_name.trim().to_string();
        let base_url = self.interface_url.trim().to_string();
        let api_key = self.interface_key.trim().to_string();
        let mut selected_models = self.interface_models.clone();
        let pending_model = self.interface_model.trim().to_string();
        if !pending_model.is_empty() {
            selected_models = merge_model_lists(&selected_models, &[pending_model]);
        }
        let models = sanitize_model_list(&selected_models);
        if api_key.is_empty() {
            self.settings_notice = Some("请先填写 API Key，再添加接口".into());
            return;
        }
        if name.is_empty() || base_url.is_empty() {
            self.settings_notice = Some("请填写接口名称和接口地址".into());
            return;
        }
        if models.is_empty() {
            self.settings_notice = Some("请至少添加或获取一个模型".into());
            return;
        }
        if self
            .store
            .state
            .channels
            .iter()
            .any(|channel| channel.name == name)
        {
            self.settings_notice = Some("接口名称已经存在，请换一个名称".into());
            return;
        }

        let id = Uuid::new_v4().to_string();
        if let Err(error) = CredentialStore::set(&id, &api_key) {
            self.settings_notice = Some(format!("API Key 保存失败：{error}"));
            return;
        }

        let kind = if self.interface_protocol == "gemini_native" {
            "Gemini 原生"
        } else {
            "OpenAI 兼容"
        };
        let default_model = models[0].clone();
        let model_count = models.len();
        self.store.state.channels.push(Channel {
            id,
            name: name.clone(),
            kind: kind.into(),
            base_url,
            model: default_model.clone(),
            models,
            enabled: true,
            protocol: self.interface_protocol.clone(),
            granularities: sanitize_granularities(&self.interface_granularities),
        });
        self.channel = name;
        self.model = default_model;
        self.normalize_resolution_for_channel();
        self.interface_name.clear();
        self.interface_url.clear();
        self.interface_key.clear();
        self.interface_model.clear();
        self.interface_models.clear();
        self.interface_model_options.clear();
        self.interface_granularities = default_interface_granularities(&self.interface_protocol);
        self.settings_notice = Some(format!(
            "接口已添加（{model_count} 个模型），API Key 已保存到系统凭据管理器"
        ));
        self.save();
    }

    pub(crate) fn add_channel_model(&mut self, channel_id: &str, model: &str) -> bool {
        let model = model.trim();
        if model.is_empty() {
            self.settings_notice = Some("请输入模型 ID".into());
            return false;
        }
        let Some(channel) = self
            .store
            .state
            .channels
            .iter_mut()
            .find(|channel| channel.id == channel_id)
        else {
            return false;
        };
        let added = !channel.contains_model(model);
        channel.models = merge_model_lists(&channel.available_models(), &[model.to_string()]);
        channel.model = channel.default_model();
        let channel_name = channel.name.clone();
        self.settings_notice = Some(if added {
            format!("已为「{channel_name}」添加模型 {model}")
        } else {
            format!("模型 {model} 已存在于「{channel_name}」")
        });
        self.save();
        true
    }

    pub(crate) fn start_model_fetch(
        &mut self,
        target: ModelFetchTarget,
        base_url: String,
        api_key: String,
    ) {
        if self.model_fetch_busy {
            return;
        }
        if api_key.trim().is_empty() {
            self.settings_notice = Some("请先填写 API Key 再获取模型".into());
            return;
        }
        if base_url.trim().is_empty() {
            self.settings_notice = Some("请填写接口地址后再获取模型".into());
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.model_fetch_rx = Some(rx);
        self.model_fetch_busy = true;
        self.model_fetch_target = Some(target.clone());
        self.settings_notice = Some("正在获取模型并筛选 gpt-image…".into());
        thread::spawn(move || {
            let result = api::fetch_openai_image_models(&base_url, &api_key);
            let _ = tx.send((target, result));
        });
    }

    pub(crate) fn start_channel_model_fetch(&mut self, channel: &Channel) {
        let Some(api_key) = CredentialStore::get(&channel.id) else {
            self.settings_notice = Some(format!(
                "{} 尚未设置 API Key，请先点击「设置密钥」",
                channel.name
            ));
            return;
        };
        self.start_model_fetch(
            ModelFetchTarget::Channel(channel.id.clone()),
            channel.base_url.clone(),
            api_key,
        );
    }

    pub(crate) fn poll_model_fetch(&mut self) {
        let Some(receiver) = self.model_fetch_rx.as_ref() else {
            return;
        };
        match receiver.try_recv() {
            Ok((target, result)) => {
                self.model_fetch_rx = None;
                self.model_fetch_busy = false;
                self.model_fetch_target = None;
                match result {
                    Ok(models) if models.is_empty() => {
                        self.settings_notice = Some(
                            "未发现 gpt-image 模型（已过滤文本模型），可手动输入模型 ID".into(),
                        );
                    }
                    Ok(models) => match target {
                        ModelFetchTarget::NewInterface => {
                            if self.interface_protocol == "openai_compatible" {
                                self.interface_model_options =
                                    merge_model_lists(&self.interface_model_options, &models);
                                self.interface_models =
                                    merge_model_lists(&self.interface_models, &models);
                                self.settings_notice = Some(format!(
                                    "已获取 {} 个 gpt-image 模型（文本模型已自动过滤）",
                                    models.len()
                                ));
                            } else {
                                self.settings_notice =
                                    Some("接口协议已切换，未写入先前获取的模型".into());
                            }
                        }
                        ModelFetchTarget::Channel(channel_id) => {
                            let mut channel_name = None;
                            if let Some(channel) = self
                                .store
                                .state
                                .channels
                                .iter_mut()
                                .find(|channel| channel.id == channel_id)
                            {
                                channel.models =
                                    merge_model_lists(&channel.available_models(), &models);
                                channel.model = channel.default_model();
                                channel_name = Some(channel.name.clone());
                            }
                            if let Some(channel_name) = channel_name {
                                self.normalize_model_for_channel();
                                self.save();
                                self.settings_notice = Some(format!(
                                    "已同步 {} 个 gpt-image 模型到「{channel_name}」",
                                    models.len()
                                ));
                            }
                        }
                    },
                    Err(error) => {
                        self.settings_notice = Some(format!("获取模型失败：{error}"));
                    }
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.model_fetch_rx = None;
                self.model_fetch_busy = false;
                self.model_fetch_target = None;
                self.settings_notice = Some("获取模型任务意外中断".into());
            }
        }
    }
}
