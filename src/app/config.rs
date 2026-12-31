use serde::Deserialize;
use serde::Serialize;

use crate::projects::model::CanvasProjectEntry;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Channel {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) base_url: String,
    /// 当前/默认模型 ID；旧版本配置只有该字段，升级后继续作为默认模型使用。
    pub(crate) model: String,
    /// 接口可用模型列表；生图面板从这里选择模型。
    #[serde(default)]
    pub(crate) models: Vec<String>,
    pub(crate) enabled: bool,
    #[serde(default)]
    pub(crate) protocol: String,
    #[serde(default = "default_channel_granularities")]
    pub(crate) granularities: Vec<String>,
    /// 该接口允许同时进行的生图请求数上限（1–10），实际并发还会受全局「生图并发上限」约束。
    #[serde(default = "default_channel_max_concurrency")]
    pub(crate) max_concurrency: usize,
}

impl Channel {
    pub(crate) fn protocol_name(&self) -> &str {
        if self.protocol.is_empty() {
            if self.id == "gemini" {
                "gemini_native"
            } else {
                "openai_compatible"
            }
        } else {
            &self.protocol
        }
    }

    pub(crate) fn available_models(&self) -> Vec<String> {
        let models = sanitize_model_list(&self.models);
        if models.is_empty() {
            sanitize_model_list(std::slice::from_ref(&self.model))
        } else {
            models
        }
    }

    pub(crate) fn default_model(&self) -> String {
        let preferred = self.model.trim();
        let models = self.available_models();
        if !preferred.is_empty() && models.iter().any(|model| model == preferred) {
            preferred.to_string()
        } else {
            models.into_iter().next().unwrap_or_default()
        }
    }

    pub(crate) fn contains_model(&self, model: &str) -> bool {
        let model = model.trim();
        !model.is_empty() && self.available_models().iter().any(|item| item == model)
    }

    /// 该接口支持的清晰度粒度，按 `1K → 2K → 4K → 8K` 顺序去重并保证非空。
    pub(crate) fn supported_granularities(&self) -> Vec<String> {
        sanitize_granularities(&self.granularities)
    }

    /// 该接口生效的最大并发数（历史配置缺失时回退到默认值）。
    pub(crate) fn max_concurrency(&self) -> usize {
        sanitize_concurrency(self.max_concurrency)
    }
}

/// 全局生图并发上限与单接口最大并发的取值范围。
pub(crate) const MIN_CONCURRENCY: usize = 1;
pub(crate) const MAX_CONCURRENCY: usize = 10;

/// 把任意输入收敛到 1–10 的合法并发区间。
pub(crate) fn sanitize_concurrency(value: usize) -> usize {
    value.clamp(MIN_CONCURRENCY, MAX_CONCURRENCY)
}

/// 旧配置未记录接口并发能力时的默认值：允许同一接口最多并行 3 个生图请求。
pub(crate) fn default_channel_max_concurrency() -> usize {
    3
}

/// 旧配置未记录全局并发上限时的默认值。
pub(crate) fn default_generation_concurrency() -> usize {
    3
}

/// 外观配置默认保持历史版本的深色工作台。
pub(crate) fn default_appearance() -> String {
    "dark".into()
}

/// 外观配置项的三种取值：浅色 / 深色 / 跟随系统。
pub(crate) const APPEARANCE_OPTIONS: [(&str, &str); 3] =
    [("light", "浅色"), ("dark", "深色"), ("system", "跟随系统")];

/// 把持久化的外观配置映射为 CPUI 的 `Appearance`。
pub(crate) fn appearance_from_key(key: &str) -> cpui::Appearance {
    match key {
        "light" => cpui::Appearance::Light,
        "system" => cpui::Appearance::System,
        _ => cpui::Appearance::Dark,
    }
}

/// 把配置中的外观归一化为受支持的 key（未知值回退到 `dark`）。
pub(crate) fn sanitize_appearance_key(key: &str) -> String {
    match key.trim() {
        "light" => "light".into(),
        "system" => "system".into(),
        _ => "dark".into(),
    }
}

pub(crate) fn sanitize_model_list(values: &[String]) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for value in values {
        let value = value.trim();
        if !value.is_empty() && !result.iter().any(|item| item == value) {
            result.push(value.to_string());
        }
    }
    result
}

pub(crate) fn merge_model_lists(existing: &[String], additions: &[String]) -> Vec<String> {
    let mut merged = existing.to_vec();
    merged.extend_from_slice(additions);
    sanitize_model_list(&merged)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ModelFetchTarget {
    InterfaceForm,
}

pub(crate) type ModelFetchResult = (ModelFetchTarget, Result<Vec<String>, String>);

pub(crate) const GRANULARITY_OPTIONS: [&str; 4] = ["1K", "2K", "4K", "8K"];

/// 旧配置未记录粒度时默认保留全部四档，避免升级后原有选项消失。
pub(crate) fn default_channel_granularities() -> Vec<String> {
    GRANULARITY_OPTIONS
        .iter()
        .map(|value| (*value).to_string())
        .collect()
}

/// 新增接口表单按协议预选常用粒度，用户可自由勾选/取消。
pub(crate) fn default_interface_granularities(protocol: &str) -> Vec<String> {
    let selected: &[&str] = if protocol == "gemini_native" {
        &["1K", "2K", "4K"]
    } else {
        &["1K", "2K"]
    };
    selected.iter().map(|value| (*value).to_string()).collect()
}

pub(crate) fn sanitize_granularities(values: &[String]) -> Vec<String> {
    let mut result: Vec<String> = GRANULARITY_OPTIONS
        .iter()
        .filter(|option| {
            values
                .iter()
                .any(|value| value.trim().eq_ignore_ascii_case(option))
        })
        .map(|value| (*value).to_string())
        .collect();
    if result.is_empty() {
        result.push("1K".into());
    }
    result
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct PromptTemplate {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) prompt: String,
    pub(crate) category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct AppState {
    #[serde(default)]
    pub(crate) channels: Vec<Channel>,
    #[serde(default)]
    pub(crate) templates: Vec<PromptTemplate>,
    #[serde(default)]
    pub(crate) prompt_categories: Vec<String>,
    pub(crate) last_prompt: String,
    pub(crate) last_model: String,
    pub(crate) last_size: String,
    pub(crate) last_quantity: String,
    #[serde(default)]
    pub(crate) last_channel: String,
    #[serde(default)]
    pub(crate) last_reference_path: String,
    #[serde(default)]
    pub(crate) last_reference_name: String,
    #[serde(default)]
    pub(crate) last_reference_paths: Vec<String>,
    #[serde(default)]
    pub(crate) last_reference_names: Vec<String>,
    #[serde(default = "default_aspect_ratio")]
    pub(crate) last_aspect_ratio: String,
    #[serde(default = "default_resolution")]
    pub(crate) last_resolution: String,
    #[serde(default = "default_quality")]
    pub(crate) last_quality: String,
    #[serde(default = "default_output_format")]
    pub(crate) last_output_format: String,
    #[serde(default = "default_custom_ratio_part", alias = "last_custom_width")]
    pub(crate) last_custom_ratio_w: String,
    #[serde(default = "default_custom_ratio_part", alias = "last_custom_height")]
    pub(crate) last_custom_ratio_h: String,
    #[serde(default = "default_custom_quantity")]
    pub(crate) last_custom_quantity: String,
    #[serde(default = "default_generation_mode")]
    pub(crate) last_generation_mode: i32,
    #[serde(default)]
    pub(crate) asset_order: Vec<String>,
    #[serde(default)]
    pub(crate) canvas_projects: Vec<CanvasProjectEntry>,
    #[serde(default = "default_auto_check_update")]
    pub(crate) auto_check_update: bool,
    /// 文生图默认保存目录；空字符串表示系统下载目录。
    #[serde(default)]
    pub(crate) text_to_image_dir: String,
    /// 图生图（含局部重绘）默认保存目录；空字符串表示系统下载目录。
    #[serde(default)]
    pub(crate) image_to_image_dir: String,
    /// 智能分层任务（原图与图层）保存目录；空字符串表示「系统下载目录/Lumen 智能分层」。
    #[serde(default)]
    pub(crate) layer_split_dir: String,
    /// 用户选择「跳过这个版本」的版本号；顶栏不再为该版本显示提醒，手动检查不受影响。
    #[serde(default)]
    pub(crate) skipped_update_version: String,
    /// 全局生图并发上限（1–10）：同时进行的单张生图请求不超过该值。
    #[serde(default = "default_generation_concurrency")]
    pub(crate) generation_concurrency: usize,
    /// 界面外观：`light`（浅色）/ `dark`（深色）/ `system`（跟随系统）。
    #[serde(default = "default_appearance")]
    pub(crate) appearance: String,
}

pub(crate) fn default_auto_check_update() -> bool {
    true
}

pub(crate) fn default_aspect_ratio() -> String {
    "1:1".into()
}

pub(crate) fn default_resolution() -> String {
    "1K".into()
}

pub(crate) fn default_quality() -> String {
    "low".into()
}

pub(crate) fn default_output_format() -> String {
    "png".into()
}

pub(crate) fn default_custom_ratio_part() -> String {
    "1".into()
}

pub(crate) fn default_custom_quantity() -> String {
    "1".into()
}

pub(crate) fn default_generation_mode() -> i32 {
    0
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            channels: Vec::new(),
            templates: Vec::new(),
            prompt_categories: Vec::new(),
            last_prompt: String::new(),
            last_model: "GPT Image".into(),
            last_size: "1024x1024".into(),
            last_quantity: "1 张".into(),
            last_channel: String::new(),
            last_reference_path: String::new(),
            last_reference_name: String::new(),
            last_reference_paths: Vec::new(),
            last_reference_names: Vec::new(),
            last_aspect_ratio: default_aspect_ratio(),
            last_resolution: default_resolution(),
            last_quality: default_quality(),
            last_output_format: default_output_format(),
            last_custom_ratio_w: default_custom_ratio_part(),
            last_custom_ratio_h: default_custom_ratio_part(),
            last_custom_quantity: default_custom_quantity(),
            last_generation_mode: default_generation_mode(),
            asset_order: Vec::new(),
            canvas_projects: Vec::new(),
            auto_check_update: default_auto_check_update(),
            text_to_image_dir: String::new(),
            image_to_image_dir: String::new(),
            layer_split_dir: String::new(),
            skipped_update_version: String::new(),
            generation_concurrency: default_generation_concurrency(),
            appearance: default_appearance(),
        }
    }
}
