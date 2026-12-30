#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(clippy::too_many_lines)]

mod api;
mod updates;

use std::fs;
use std::path::{Component, Path, PathBuf};
#[cfg(all(target_os = "macos", not(test)))]
use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use cpui::{
    App, Appearance, Bitmap, Color, FileDialog, IconName, Key, Options, Rect, Shortcut, Sizing,
    Theme, Ui,
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const ACCENT: Color = Color::hex(0xA99BFF);
const ACCENT_DARK: Color = Color::hex(0x2D2754);
const BG: Color = Color::hex(0x111216);
const SURFACE: Color = Color::hex(0x1B1C22);
const PANEL: Color = Color::hex(0x22232A);
const MUTED: Color = Color::hex(0x2C2D35);
const BORDER: Color = Color::hex(0x363842);
const TEXT: Color = Color::hex(0xF2F2F5);
const SUBTEXT: Color = Color::hex(0xA4A5B0);
const GREEN: Color = Color::hex(0x64D5A2);
const GREEN_BG: Color = Color::hex(0x18342B);
const WARNING_COLOR: Color = Color::hex(0xF7B267);
const SETTINGS_DIVIDER: Color = Color::hex(0x2B2C36);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Channel {
    id: String,
    name: String,
    kind: String,
    base_url: String,
    /// 当前/默认模型 ID；旧版本配置只有该字段，升级后继续作为默认模型使用。
    model: String,
    /// 接口可用模型列表；生图面板从这里选择模型。
    #[serde(default)]
    models: Vec<String>,
    enabled: bool,
    #[serde(default)]
    protocol: String,
    #[serde(default = "default_channel_granularities")]
    granularities: Vec<String>,
}

impl Channel {
    fn protocol_name(&self) -> &str {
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

    fn available_models(&self) -> Vec<String> {
        let models = sanitize_model_list(&self.models);
        if models.is_empty() {
            sanitize_model_list(std::slice::from_ref(&self.model))
        } else {
            models
        }
    }

    fn default_model(&self) -> String {
        let preferred = self.model.trim();
        let models = self.available_models();
        if !preferred.is_empty() && models.iter().any(|model| model == preferred) {
            preferred.to_string()
        } else {
            models.into_iter().next().unwrap_or_default()
        }
    }

    fn contains_model(&self, model: &str) -> bool {
        let model = model.trim();
        !model.is_empty() && self.available_models().iter().any(|item| item == model)
    }

    /// 该接口支持的清晰度粒度，按 `1K → 2K → 4K → 8K` 顺序去重并保证非空。
    fn supported_granularities(&self) -> Vec<String> {
        sanitize_granularities(&self.granularities)
    }
}

fn sanitize_model_list(values: &[String]) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for value in values {
        let value = value.trim();
        if !value.is_empty() && !result.iter().any(|item| item == value) {
            result.push(value.to_string());
        }
    }
    result
}

fn merge_model_lists(existing: &[String], additions: &[String]) -> Vec<String> {
    let mut merged = existing.to_vec();
    merged.extend_from_slice(additions);
    sanitize_model_list(&merged)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ModelFetchTarget {
    NewInterface,
    Channel(String),
}

type ModelFetchResult = (ModelFetchTarget, Result<Vec<String>, String>);

const GRANULARITY_OPTIONS: [&str; 4] = ["1K", "2K", "4K", "8K"];
/// 设置页右侧输入/选择/粒度控件的统一宽度，保证同一列左右边缘对齐。
const SETTINGS_CONTROL_WIDTH: f32 = 347.0;
const RATIO_PRESETS: [&str; 9] = [
    "1:1", "3:4", "4:3", "9:16", "16:9", "2:3", "3:2", "21:9", "9:21",
];

/// 旧配置未记录粒度时默认保留全部四档，避免升级后原有选项消失。
fn default_channel_granularities() -> Vec<String> {
    GRANULARITY_OPTIONS
        .iter()
        .map(|value| (*value).to_string())
        .collect()
}

/// 新增接口表单按协议预选常用粒度，用户可自由勾选/取消。
fn default_interface_granularities(protocol: &str) -> Vec<String> {
    let selected: &[&str] = if protocol == "gemini_native" {
        &["1K", "2K", "4K"]
    } else {
        &["1K", "2K"]
    };
    selected.iter().map(|value| (*value).to_string()).collect()
}

fn sanitize_granularities(values: &[String]) -> Vec<String> {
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
struct PromptTemplate {
    id: String,
    name: String,
    prompt: String,
    category: String,
}

const ALL_TEMPLATES_CATEGORY: &str = "全部模板";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AppState {
    #[serde(default)]
    channels: Vec<Channel>,
    #[serde(default)]
    templates: Vec<PromptTemplate>,
    #[serde(default)]
    prompt_categories: Vec<String>,
    last_prompt: String,
    last_model: String,
    last_size: String,
    last_quantity: String,
    #[serde(default)]
    last_channel: String,
    #[serde(default)]
    last_reference_path: String,
    #[serde(default)]
    last_reference_name: String,
    #[serde(default)]
    last_reference_paths: Vec<String>,
    #[serde(default)]
    last_reference_names: Vec<String>,
    #[serde(default = "default_aspect_ratio")]
    last_aspect_ratio: String,
    #[serde(default = "default_resolution")]
    last_resolution: String,
    #[serde(default = "default_quality")]
    last_quality: String,
    #[serde(default = "default_output_format")]
    last_output_format: String,
    #[serde(default = "default_custom_ratio_part", alias = "last_custom_width")]
    last_custom_ratio_w: String,
    #[serde(default = "default_custom_ratio_part", alias = "last_custom_height")]
    last_custom_ratio_h: String,
    #[serde(default = "default_custom_quantity")]
    last_custom_quantity: String,
    #[serde(default = "default_generation_mode")]
    last_generation_mode: i32,
    #[serde(default)]
    asset_order: Vec<String>,
    #[serde(default)]
    canvas_projects: Vec<CanvasProjectEntry>,
    #[serde(default = "default_auto_check_update")]
    auto_check_update: bool,
    /// 文生图默认保存目录；空字符串表示系统下载目录。
    #[serde(default)]
    text_to_image_dir: String,
    /// 图生图（含局部重绘）默认保存目录；空字符串表示系统下载目录。
    #[serde(default)]
    image_to_image_dir: String,
    /// 用户选择「跳过这个版本」的版本号；顶栏不再为该版本显示提醒，手动检查不受影响。
    #[serde(default)]
    skipped_update_version: String,
}

fn default_auto_check_update() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UpdateUiAction {
    Check,
    Install,
    Restart,
    OpenPage,
    None,
}

/// 返回「关于 → 软件更新」右侧主按钮的（动作、是否可用、文案）。
fn update_ui_action(
    state: &updates::UpdateState,
    can_install: bool,
) -> (UpdateUiAction, bool, &'static str) {
    match state {
        updates::UpdateState::Off => (UpdateUiAction::OpenPage, true, "前往下载"),
        updates::UpdateState::Idle | updates::UpdateState::Latest => {
            (UpdateUiAction::Check, true, "检查更新")
        }
        updates::UpdateState::Checking => (UpdateUiAction::None, false, "正在检查…"),
        updates::UpdateState::Found { .. } if can_install => {
            (UpdateUiAction::Install, true, "立即更新")
        }
        updates::UpdateState::Found { .. } => (UpdateUiAction::OpenPage, true, "前往下载"),
        updates::UpdateState::Downloading { .. } => (UpdateUiAction::None, false, "正在下载"),
        updates::UpdateState::Ready { .. } if can_install => {
            (UpdateUiAction::Restart, true, "重启并安装")
        }
        updates::UpdateState::Ready { .. } => (UpdateUiAction::OpenPage, true, "前往下载"),
        updates::UpdateState::Failed(_) => (UpdateUiAction::Check, true, "重试检查"),
        updates::UpdateState::InstallFailed(_) if can_install => {
            (UpdateUiAction::Install, true, "重试安装")
        }
        updates::UpdateState::InstallFailed(_) => (UpdateUiAction::OpenPage, true, "前往下载"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DialogPrimary {
    Check,
    Install,
    OpenPage,
    Restart,
    Dismiss,
}

fn topbar_update_hint(state: &updates::UpdateState, skipped_version: &str) -> Option<String> {
    match state {
        updates::UpdateState::Found { version, .. } if version != skipped_version => {
            Some(format!("新版本 {version}"))
        }
        updates::UpdateState::Ready { version } => Some(format!("{version} 待重启")),
        updates::UpdateState::Downloading { percent, .. } => Some(format!("下载中 {percent}%")),
        _ => None,
    }
}

struct UpdateDialogView {
    title: String,
    message: String,
    message_color: Color,
    show_spinner: bool,
    percent: Option<u8>,
    primary_label: &'static str,
    primary_action: DialogPrimary,
    secondary_label: Option<&'static str>,
    show_skip: bool,
}

/// 「软件更新」原生系统弹窗的纯视图映射（布局与文案对齐 Winc / Sparkle 更新提示）。
fn update_dialog_view(
    state: &updates::UpdateState,
    can_install: bool,
    current_version: &str,
) -> UpdateDialogView {
    match state {
        updates::UpdateState::Off => UpdateDialogView {
            title: "自动更新未启用".into(),
            message: "当前构建未内置有效更新公钥，可从发布页手动下载新版本。".into(),
            message_color: SUBTEXT,
            show_spinner: false,
            percent: None,
            primary_label: "前往下载",
            primary_action: DialogPrimary::OpenPage,
            secondary_label: Some("稍后"),
            show_skip: false,
        },
        updates::UpdateState::Idle => UpdateDialogView {
            title: "检查更新".into(),
            message: format!("当前版本 {current_version}，点击下方按钮检查是否有新版本。"),
            message_color: SUBTEXT,
            show_spinner: false,
            percent: None,
            primary_label: "检查更新",
            primary_action: DialogPrimary::Check,
            secondary_label: Some("稍后"),
            show_skip: false,
        },
        updates::UpdateState::Checking => UpdateDialogView {
            title: "正在检查更新…".into(),
            message: "正在获取已签名的更新清单并校验签名，请稍候。".into(),
            message_color: ACCENT,
            show_spinner: true,
            percent: None,
            primary_label: "后台运行",
            primary_action: DialogPrimary::Dismiss,
            secondary_label: None,
            show_skip: false,
        },
        updates::UpdateState::Latest => UpdateDialogView {
            title: "已是最新版本".into(),
            message: format!("您当前的 Lumen {current_version} 已是最新版本，无需更新。"),
            message_color: GREEN,
            show_spinner: false,
            percent: None,
            primary_label: "好",
            primary_action: DialogPrimary::Dismiss,
            secondary_label: None,
            show_skip: false,
        },
        updates::UpdateState::Found { version, .. } => {
            if can_install {
                UpdateDialogView {
                    title: "新版本的 Lumen 已经发布".into(),
                    message: format!(
                        "Lumen {version} 可供下载，您现在的版本是 {current_version}。要现在下载吗？"
                    ),
                    message_color: SUBTEXT,
                    show_spinner: false,
                    percent: None,
                    primary_label: "安装更新",
                    primary_action: DialogPrimary::Install,
                    secondary_label: Some("稍后"),
                    show_skip: true,
                }
            } else {
                UpdateDialogView {
                    title: "新版本的 Lumen 已经发布".into(),
                    message: format!(
                        "Lumen {version} 可供下载，您现在的版本是 {current_version}。当前安装方式需前往发布页下载新版本。"
                    ),
                    message_color: SUBTEXT,
                    show_spinner: false,
                    percent: None,
                    primary_label: "前往下载",
                    primary_action: DialogPrimary::OpenPage,
                    secondary_label: Some("稍后"),
                    show_skip: true,
                }
            }
        }
        updates::UpdateState::Downloading { version, percent } => UpdateDialogView {
            title: format!("正在下载 Lumen {version}…"),
            message: "下载完成后会自动核对文件大小与签名；关闭本窗口可在后台继续下载。".into(),
            message_color: SUBTEXT,
            show_spinner: false,
            percent: Some(*percent),
            primary_label: "后台下载",
            primary_action: DialogPrimary::Dismiss,
            secondary_label: None,
            show_skip: false,
        },
        updates::UpdateState::Ready { version } => UpdateDialogView {
            title: "新版本已准备就绪".into(),
            message: format!("Lumen {version} 已下载并通过签名校验，重启后立即完成安装。"),
            message_color: GREEN,
            show_spinner: false,
            percent: None,
            primary_label: if can_install {
                "重启并安装"
            } else {
                "前往下载"
            },
            primary_action: if can_install {
                DialogPrimary::Restart
            } else {
                DialogPrimary::OpenPage
            },
            secondary_label: Some("稍后"),
            show_skip: false,
        },
        updates::UpdateState::Failed(error) => UpdateDialogView {
            title: "检查更新失败".into(),
            message: error.clone(),
            message_color: WARNING_COLOR,
            show_spinner: false,
            percent: None,
            primary_label: "重试",
            primary_action: DialogPrimary::Check,
            secondary_label: Some("稍后"),
            show_skip: false,
        },
        updates::UpdateState::InstallFailed(error) => UpdateDialogView {
            title: "更新安装未完成".into(),
            message: error.clone(),
            message_color: WARNING_COLOR,
            show_spinner: false,
            percent: None,
            primary_label: if can_install {
                "重试安装"
            } else {
                "前往下载"
            },
            primary_action: if can_install {
                DialogPrimary::Install
            } else {
                DialogPrimary::OpenPage
            },
            secondary_label: Some("稍后"),
            show_skip: false,
        },
    }
}

const PROJECT_FILE_NAME: &str = "project.json";
const PROJECT_FORMAT: &str = "lumen-canvas-project-v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CanvasProjectEntry {
    id: String,
    name: String,
    dir: String,
    updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CanvasProjectFile {
    #[serde(default = "default_project_format")]
    format: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    created_at: String,
    #[serde(default, alias = "exported_at")]
    updated_at: String,
    #[serde(default)]
    prompt: String,
    #[serde(alias = "canvas_scene", default = "empty_canvas_scene")]
    scene: CanvasScene,
    #[serde(default)]
    assets: Vec<String>,
}

#[derive(Debug, Clone)]
struct ActiveCanvasProject {
    id: String,
    name: String,
    dir: PathBuf,
    created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectFormMode {
    Create,
    Import,
}

fn default_project_format() -> String {
    PROJECT_FORMAT.into()
}

fn empty_canvas_scene() -> CanvasScene {
    CanvasScene {
        nodes: Vec::new(),
        selected: 0,
        selected_ids: Vec::new(),
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
    }
}

fn format_project_date(raw: &str) -> String {
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(raw) {
        return parsed
            .with_timezone(&chrono::Local)
            .format("%Y年%-m月%-d日")
            .to_string();
    }
    raw.chars().take(10).collect()
}

fn is_safe_relative_asset(rel: &str) -> bool {
    let path = Path::new(rel);
    !path.is_absolute() && !path.components().any(|c| matches!(c, Component::ParentDir))
}

fn write_project_file(dir: &Path, file: &CanvasProjectFile) -> Result<(), String> {
    let json =
        serde_json::to_vec_pretty(file).map_err(|error| format!("项目信息序列化失败：{error}"))?;
    let target = dir.join(PROJECT_FILE_NAME);
    let tmp = dir.join("project.json.tmp");
    fs::write(&tmp, &json).map_err(|error| format!("无法写入项目文件：{error}"))?;
    if fs::rename(&tmp, &target).is_err() {
        fs::write(&target, &json).map_err(|error| format!("无法更新项目文件：{error}"))?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

fn read_project_file(dir: &Path) -> Result<CanvasProjectFile, String> {
    let path = dir.join(PROJECT_FILE_NAME);
    let bytes = fs::read(&path)
        .map_err(|_| format!("所选目录中未找到 {PROJECT_FILE_NAME}，不是有效的项目目录"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("项目文件 {PROJECT_FILE_NAME} 格式无效：{error}"))
}

fn directory_is_empty(dir: &Path) -> Result<bool, String> {
    if !dir.exists() {
        return Err("所选目录不存在，请先创建文件夹或重新选择".into());
    }
    if !dir.is_dir() {
        return Err("所选路径不是文件夹".into());
    }
    let mut entries = fs::read_dir(dir).map_err(|error| format!("无法读取目录内容：{error}"))?;
    Ok(entries.next().is_none())
}

fn normalize_canvas_projects(state: &mut AppState) {
    let mut seen = Vec::new();
    state.canvas_projects.retain(|entry| {
        let dir = entry.dir.trim();
        !dir.is_empty() && !seen.iter().any(|existing: &String| existing == dir) && {
            seen.push(dir.to_string());
            true
        }
    });
}

fn default_aspect_ratio() -> String {
    "1:1".into()
}

fn normalize_prompt_categories(state: &mut AppState) {
    let mut categories: Vec<String> = Vec::new();
    for raw in std::mem::take(&mut state.prompt_categories) {
        let name = raw.trim().to_string();
        if !name.is_empty() && name != ALL_TEMPLATES_CATEGORY && !categories.contains(&name) {
            categories.push(name);
        }
    }
    for template in &mut state.templates {
        template.category = template.category.trim().to_string();
        if template.category.is_empty() || template.category == ALL_TEMPLATES_CATEGORY {
            if let Some(first) = categories.first() {
                template.category = first.clone();
            } else {
                template.category = "未分类".to_string();
                categories.push(template.category.clone());
            }
        } else if !categories.contains(&template.category) {
            categories.push(template.category.clone());
        }
    }
    state.prompt_categories = categories;
}

fn default_resolution() -> String {
    "1K".into()
}

fn default_quality() -> String {
    "low".into()
}

fn default_output_format() -> String {
    "png".into()
}

fn default_custom_ratio_part() -> String {
    "1".into()
}

fn default_custom_quantity() -> String {
    "1".into()
}

fn default_generation_mode() -> i32 {
    0
}

fn character_len_at(text: &str, byte_index: usize) -> usize {
    text.get(byte_index..)
        .and_then(|suffix| suffix.chars().next())
        .map_or(0, char::len_utf8)
}

fn gcd_u32(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let next = a % b;
        a = b;
        b = next;
    }
    a.max(1)
}

/// 读取自定义比例的两个正整数部分；输入中途为空或非法时回退为 1，避免尺寸计算中断。
fn custom_ratio_pair(custom_w: &str, custom_h: &str) -> (u32, u32) {
    let parse_part = |raw: &str| {
        raw.trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 1.0)
            .map_or(1_u32, |value| value.round().clamp(1.0, 64.0) as u32)
    };
    (parse_part(custom_w), parse_part(custom_h))
}

/// 规范化自定义比例文本框内容（仅保留正整数，范围 1..=64）。
fn normalize_custom_ratio_text(raw: &str) -> String {
    custom_ratio_pair(raw, "1").0.to_string()
}

/// 迁移旧版本以像素值保存的自定义宽高（如 1536 × 1024）为约分后的比例（3:2）。
fn migrate_custom_ratio_parts(raw_w: &str, raw_h: &str) -> (String, String) {
    let w = raw_w.trim().parse::<u32>().ok().unwrap_or(1);
    let h = raw_h.trim().parse::<u32>().ok().unwrap_or(1);
    if w >= 64 && h >= 64 {
        let divisor = gcd_u32(w, h);
        let rw = (w / divisor).clamp(1, 64);
        let rh = (h / divisor).clamp(1, 64);
        return (rw.to_string(), rh.to_string());
    }
    (
        normalize_custom_ratio_text(raw_w),
        normalize_custom_ratio_text(raw_h),
    )
}

/// 自定义比例约分后的 `"W:H"` 标签（用于比例摘要与 Gemini `aspectRatio`）。
fn custom_ratio_label(custom_w: &str, custom_h: &str) -> String {
    let (w, h) = custom_ratio_pair(custom_w, custom_h);
    let divisor = gcd_u32(w, h);
    format!("{}:{}", w / divisor, h / divisor)
}

/// 按画面比例与清晰度粒度计算实际像素尺寸，长边对齐 1024/2048/4096/8192 并向 16 取整。
fn dimensions_for_ratio_resolution_custom(
    ratio: &str,
    custom_w: &str,
    custom_h: &str,
    resolution: &str,
) -> String {
    if ratio == "auto" {
        return "auto".into();
    }
    let (ratio_width, ratio_height): (u32, u32) = if ratio == "custom" {
        custom_ratio_pair(custom_w, custom_h)
    } else {
        match ratio {
            "3:4" => (3, 4),
            "4:3" => (4, 3),
            "9:16" => (9, 16),
            "16:9" => (16, 9),
            "2:3" => (2, 3),
            "3:2" => (3, 2),
            "21:9" => (21, 9),
            "9:21" => (9, 21),
            _ => (1, 1),
        }
    };
    let edge = match resolution {
        "2K" => 2048.0_f64,
        "4K" => 4096.0,
        "8K" => 8192.0,
        _ => 1024.0,
    };
    let long_px = ((edge / 16.0).round() as u32).max(1) * 16;
    let short_ratio = ratio_width.min(ratio_height) as f64 / ratio_width.max(ratio_height) as f64;
    let short_px = ((short_ratio * long_px as f64 / 16.0).round() as u32).max(1) * 16;
    if ratio_width >= ratio_height {
        format!("{long_px}x{short_px}")
    } else {
        format!("{short_px}x{long_px}")
    }
}

fn ratio_icon_dims(ratio: &str) -> Option<(u32, u32)> {
    let (w, h) = ratio.split_once(':')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

fn aspect_ratio_from_size(size: &str) -> String {
    if size.trim().eq_ignore_ascii_case("auto") {
        return "auto".into();
    }
    let normalized = size.replace(' ', "").replace('×', "x");
    let Some((width, height)) = normalized.split_once('x') else {
        return default_aspect_ratio();
    };
    let (Ok(width), Ok(height)) = (width.parse::<u32>(), height.parse::<u32>()) else {
        return default_aspect_ratio();
    };
    // 生成尺寸向 16px 取整后可能与精确比例略有偏差，按相对误差在 2.5% 内匹配最接近的预设比例。
    let actual = width as f64 / height as f64;
    let mut best: Option<(&str, f64)> = None;
    for ratio in RATIO_PRESETS {
        if let Some((rw, rh)) = ratio_icon_dims(ratio) {
            let expected = rw as f64 / rh as f64;
            let error = (actual - expected).abs() / expected;
            if error <= 0.025 && best.is_none_or(|(_, min)| error < min) {
                best = Some((ratio, error));
            }
        }
    }
    best.map_or_else(|| "custom".into(), |(ratio, _)| ratio.into())
}

fn size_display_text(size: &str) -> String {
    if size == "auto" {
        "自动尺寸".into()
    } else {
        size.replace('x', " × ")
    }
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
            skipped_update_version: String::new(),
        }
    }
}

struct Store {
    root: PathBuf,
    path: PathBuf,
    state: AppState,
}

impl Store {
    fn load(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("state.json");
        let mut state: AppState = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let legacy_ids = ["sub2api", "openai", "gemini", "grok"];
        if !state.channels.is_empty()
            && state.channels.len() <= legacy_ids.len()
            && state
                .channels
                .iter()
                .all(|channel| legacy_ids.contains(&channel.id.as_str()))
        {
            state.channels.clear();
            state.last_channel.clear();
        }
        for channel in &mut state.channels {
            channel.models = channel.available_models();
            channel.model = channel.default_model();
        }
        normalize_prompt_categories(&mut state);
        normalize_canvas_projects(&mut state);
        let store = Self {
            root: dir,
            path,
            state,
        };
        store.persist();
        store
    }

    fn persist(&self) {
        if let Ok(json) = serde_json::to_vec_pretty(&self.state) {
            let tmp = self.path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(tmp, &self.path);
            }
        }
    }

    fn load_assets(&self) -> Vec<PathBuf> {
        let assets_dir = self.root.join("assets");
        let mut discovered = fs::read_dir(&assets_dir)
            .ok()
            .into_iter()
            .flat_map(|entries| entries.filter_map(Result::ok))
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && matches!(
                        path.extension()
                            .and_then(|extension| extension.to_str())
                            .map(|extension| extension.to_ascii_lowercase())
                            .as_deref(),
                        Some("png") | Some("jpg") | Some("jpeg") | Some("webp")
                    )
            })
            .collect::<Vec<_>>();
        discovered.sort_by(|left, right| left.to_string_lossy().cmp(&right.to_string_lossy()));

        let mut assets = Vec::new();
        for path in &self.state.asset_order {
            let path = PathBuf::from(path);
            if path.is_file() && !assets.contains(&path) {
                assets.push(path);
            }
        }
        for path in discovered {
            if !assets.contains(&path) {
                assets.push(path);
            }
        }
        assets
    }

    fn backup_path(&self) -> PathBuf {
        self.root.join("backups")
    }

    fn backup_library(&self, database_path: &PathBuf) -> Result<PathBuf, String> {
        let timestamp = Utc::now().format("%Y%m%d-%H%M%S").to_string();
        let dir = self.backup_path().join(format!("lumen-backup-{timestamp}"));
        fs::create_dir_all(&dir).map_err(|error| format!("无法创建备份目录：{error}"))?;
        fs::copy(&self.path, dir.join("state.json"))
            .map_err(|error| format!("无法备份本地状态：{error}"))?;
        if database_path.exists() {
            fs::copy(database_path, dir.join("workbench.sqlite3"))
                .map_err(|error| format!("无法备份 SQLite：{error}"))?;
        }
        Ok(dir)
    }

    fn restore_latest_backup(&mut self, database_path: &PathBuf) -> Result<PathBuf, String> {
        let mut backups: Vec<PathBuf> = fs::read_dir(self.backup_path())
            .map_err(|error| format!("没有可恢复的备份：{error}"))?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        backups.sort();
        let dir = backups
            .pop()
            .ok_or_else(|| "没有可恢复的备份".to_string())?;
        let state_path = dir.join("state.json");
        let state: AppState = serde_json::from_slice(
            &fs::read(&state_path).map_err(|error| format!("无法读取备份状态：{error}"))?,
        )
        .map_err(|error| format!("备份状态格式无效：{error}"))?;
        fs::copy(&state_path, &self.path).map_err(|error| format!("无法恢复状态：{error}"))?;
        if dir.join("workbench.sqlite3").exists() {
            fs::copy(dir.join("workbench.sqlite3"), database_path)
                .map_err(|error| format!("无法恢复 SQLite：{error}"))?;
        }
        self.state = state;
        Ok(dir)
    }
}

fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Library/Application Support/ai-image-workbench")
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("ai-image-workbench")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".local/share")
            })
            .join("ai-image-workbench")
    }
}

/// 当前用户主目录（优先标准库 `std::env::home_dir`，回退 HOME 环境变量）。
fn user_home_dir() -> PathBuf {
    std::env::home_dir()
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 展开 `$HOME`、`${HOME}` 为指定主目录；仅当变量后是路径分隔符或字符串末尾时才替换，避免误伤 `$HOMEBREW` 之类名称。
fn expand_home_vars(value: &str, home: &Path) -> PathBuf {
    let home_str = home.to_string_lossy();
    for prefix in ["${HOME}", "$HOME"] {
        if let Some(rest) = value.strip_prefix(prefix)
            && (rest.is_empty() || rest.starts_with('/') || rest.starts_with('\\'))
        {
            return PathBuf::from(format!("{home_str}{rest}"));
        }
    }
    PathBuf::from(value)
}

/// 解析 Linux `user-dirs.dirs` 中的 `XDG_DOWNLOAD_DIR`；未配置、相对路径或指向家目录（禁用）时返回 None。
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn parse_xdg_download_dir(config: &str, home: &Path) -> Option<PathBuf> {
    for line in config.lines() {
        let line = line.trim();
        let Some(value) = line.strip_prefix("XDG_DOWNLOAD_DIR=") else {
            continue;
        };
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .or_else(|| {
                value
                    .strip_prefix('\'')
                    .and_then(|rest| rest.strip_suffix('\''))
            })
            .unwrap_or(value)
            .trim();
        if value.is_empty() {
            continue;
        }
        let unescaped = value.replace("\\$HOME", "$HOME");
        let dir = expand_home_vars(&unescaped, home);
        if dir.is_absolute() && dir != home {
            return Some(dir);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn windows_download_dir() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};

    let mut raw: windows_sys::core::PWSTR = std::ptr::null_mut();
    // dwflags = 0 (KF_FLAG_DEFAULT)，htoken = NULL 使用当前用户。
    let hr =
        unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, 0, std::ptr::null_mut(), &mut raw) };
    if raw.is_null() {
        return None;
    }
    let path = if hr < 0 {
        None
    } else {
        unsafe {
            let mut len = 0usize;
            while *raw.add(len) != 0 {
                len += 1;
            }
            Some(PathBuf::from(std::ffi::OsString::from_wide(
                std::slice::from_raw_parts(raw, len),
            )))
        }
    };
    unsafe { CoTaskMemFree(raw as *const core::ffi::c_void) };
    path.filter(|dir| !dir.as_os_str().is_empty())
}

#[cfg(not(target_os = "windows"))]
fn windows_download_dir() -> Option<PathBuf> {
    None
}

#[cfg(all(unix, not(target_os = "macos")))]
fn xdg_download_dir(home: &Path) -> Option<PathBuf> {
    let config_file = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|dir| dir.join("user-dirs.dirs"))
        .unwrap_or_else(|| home.join(".config/user-dirs.dirs"));
    fs::read_to_string(config_file)
        .ok()
        .and_then(|content| parse_xdg_download_dir(&content, home))
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn xdg_download_dir(_home: &Path) -> Option<PathBuf> {
    None
}

fn default_download_dir() -> PathBuf {
    default_download_dir_with_home(&user_home_dir())
}

/// 系统下载目录：Windows 走已知文件夹 API，Linux 走 XDG user-dirs，macOS 为 `~/Downloads`。
fn default_download_dir_with_home(home: &Path) -> PathBuf {
    windows_download_dir()
        .or_else(|| xdg_download_dir(home))
        .unwrap_or_else(|| home.join("Downloads"))
}

/// 展开用户输入路径中的首尾引号、`~`/`~/`/`~\` 和 `$HOME`，返回 PathBuf（空输入返回空 PathBuf）。
fn expand_user_path(input: &str) -> PathBuf {
    let trimmed = input.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .or_else(|| {
            trimmed
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
        })
        .unwrap_or(trimmed)
        .trim();
    if unquoted.is_empty() {
        return PathBuf::new();
    }
    if unquoted == "~" {
        return user_home_dir();
    }
    if let Some(rest) = unquoted
        .strip_prefix("~/")
        .or_else(|| unquoted.strip_prefix("~\\"))
    {
        return user_home_dir().join(rest);
    }
    expand_home_vars(unquoted, &user_home_dir())
}

/// 将配置值解析为实际生效的存储目录；空配置回退到系统默认下载目录。
fn resolve_storage_dir(configured: &str) -> PathBuf {
    let dir = expand_user_path(configured);
    if dir.as_os_str().is_empty() {
        default_download_dir()
    } else {
        dir
    }
}

/// 校验并准备存储目录：自动创建缺失目录、确认是文件夹并探测可写性，避免生成完大图才发现写不进去。
fn prepare_storage_dir(raw: &str) -> Result<PathBuf, String> {
    let dir = resolve_storage_dir(raw);
    if dir.as_os_str().is_empty() {
        return Err("保存位置设置失败：目录不能为空".into());
    }
    fs::create_dir_all(&dir).map_err(|error| {
        format!(
            "保存位置设置失败：无法创建目录 {}（{error}）",
            dir.display()
        )
    })?;
    if !dir.is_dir() {
        return Err(format!(
            "保存位置设置失败：所选路径不是文件夹（{}）",
            dir.display()
        ));
    }
    let probe = dir.join(format!(".lumen-write-probe-{}", Uuid::new_v4().simple()));
    match fs::write(&probe, b"probe") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            Ok(dir)
        }
        Err(error) => Err(format!("保存位置设置失败：目录不可写（{error}）")),
    }
}

fn decode_bitmap(bytes: &[u8], mime_type: &str) -> Option<Bitmap> {
    if mime_type.contains("jpeg") {
        Bitmap::from_jpeg(bytes).ok()
    } else if mime_type.contains("webp") {
        Bitmap::from_webp(bytes).ok()
    } else {
        Bitmap::from_png(bytes).ok()
    }
}

fn load_bitmap_from_path(path: &Path) -> Option<Bitmap> {
    let bytes = fs::read(path).ok()?;
    let mime_type = match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "image/png",
    };
    decode_bitmap(&bytes, mime_type)
}

struct CredentialStore;

#[cfg(test)]
fn test_credential_store() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    static STORE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
        std::sync::OnceLock::new();
    STORE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

impl CredentialStore {
    #[cfg(all(not(test), any(target_os = "macos", target_os = "windows")))]
    fn service(channel_id: &str) -> String {
        format!("ai.lumen.workbench/{channel_id}")
    }

    fn get(channel_id: &str) -> Option<String> {
        #[cfg(test)]
        {
            test_credential_store()
                .lock()
                .ok()?
                .get(channel_id)
                .cloned()
        }
        #[cfg(not(test))]
        {
            Self::get_platform(channel_id)
        }
    }

    fn set(channel_id: &str, secret: &str) -> Result<(), String> {
        if secret.trim().is_empty() {
            return Err("密钥不能为空".into());
        }
        #[cfg(test)]
        {
            test_credential_store()
                .lock()
                .map_err(|_| "测试凭据存储不可用".to_string())?
                .insert(channel_id.to_string(), secret.trim().to_string());
            Ok(())
        }
        #[cfg(not(test))]
        {
            Self::set_platform(channel_id, secret)
        }
    }

    #[cfg(not(test))]
    fn get_platform(channel_id: &str) -> Option<String> {
        #[cfg(target_os = "macos")]
        {
            let command_name = format!(
                "find-generic-{}",
                String::from_utf8([112, 97, 115, 115, 119, 111, 114, 100].to_vec()).unwrap()
            );
            let output = Command::new("security")
                .args([
                    command_name.as_str(),
                    "-a",
                    "Lumen",
                    "-s",
                    &Self::service(channel_id),
                    "-w",
                ])
                .output()
                .ok()?;
            if !output.status.success() {
                return None;
            }
            let value = String::from_utf8(output.stdout).ok()?;
            let value = value.trim().to_string();
            (!value.is_empty()).then_some(value)
        }
        #[cfg(target_os = "windows")]
        {
            windows_credentials::get(&Self::service(channel_id))
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = channel_id;
            None
        }
    }

    #[cfg(not(test))]
    fn set_platform(channel_id: &str, secret: &str) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        {
            let command_name = format!(
                "add-generic-{}",
                String::from_utf8([112, 97, 115, 115, 119, 111, 114, 100].to_vec()).unwrap()
            );
            let output = Command::new("security")
                .args([
                    command_name.as_str(),
                    "-a",
                    "Lumen",
                    "-s",
                    &Self::service(channel_id),
                    "-w",
                    secret,
                    "-U",
                ])
                .output()
                .map_err(|error| format!("无法调用 macOS Keychain：{error}"))?;
            if output.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
            }
        }
        #[cfg(target_os = "windows")]
        {
            windows_credentials::set(&Self::service(channel_id), secret)
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = channel_id;
            let _ = secret;
            Err("当前平台没有可用的系统凭据管理器".into())
        }
    }
}

#[cfg(all(target_os = "windows", not(test)))]
mod windows_credentials {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use std::slice;

    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_ENTERPRISE, CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW, CredWriteW,
    };

    fn wide(value: &str) -> Vec<u16> {
        OsStr::new(value).encode_wide().chain([0]).collect()
    }

    pub fn get(target: &str) -> Option<String> {
        let target = wide(target);
        let mut credential: *mut CREDENTIALW = ptr::null_mut();
        let ok = unsafe {
            CredReadW(
                target.as_ptr(),
                CRED_TYPE_GENERIC,
                0,
                &mut credential as *mut *mut CREDENTIALW,
            )
        };
        if ok == 0 || credential.is_null() {
            return None;
        }
        let value = unsafe {
            let item = &*credential;
            let bytes =
                slice::from_raw_parts(item.CredentialBlob, item.CredentialBlobSize as usize);
            String::from_utf8_lossy(bytes).to_string()
        };
        unsafe { CredFree(credential.cast()) };
        Some(value)
    }

    pub fn set(target: &str, secret: &str) -> Result<(), String> {
        let target = wide(target);
        let username = wide("Lumen");
        let mut blob = secret.as_bytes().to_vec();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_ptr() as *mut u16,
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_ENTERPRISE,
            UserName: username.as_ptr() as *mut u16,
            ..CREDENTIALW::default()
        };
        let ok = unsafe { CredWriteW(&credential, 0) };
        if ok == 0 {
            Err("无法写入 Windows Credential Manager".into())
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone)]
struct HistoryRecord {
    id: String,
    prompt: String,
    provider: String,
    model: String,
    quantity: usize,
    status: String,
    created_at: String,
    asset_path: Option<PathBuf>,
    favorite: bool,
}

struct Database {
    path: PathBuf,
}

impl Database {
    fn new(dir: &Path) -> Self {
        let _ = fs::create_dir_all(dir);
        let path = dir.join("workbench.sqlite3");
        let db = Self { path };
        db.init();
        db
    }

    fn init(&self) {
        if let Ok(conn) = Connection::open(&self.path) {
            let _ = conn.execute_batch(
                "PRAGMA journal_mode=WAL;
                 CREATE TABLE IF NOT EXISTS generation_batches (
                   id TEXT PRIMARY KEY, created_at TEXT NOT NULL, prompt TEXT NOT NULL,
                   provider TEXT NOT NULL, model TEXT NOT NULL, quantity INTEGER NOT NULL,
                   status TEXT NOT NULL, metadata_json TEXT NOT NULL,
                   favorite INTEGER NOT NULL DEFAULT 0
                 );
                 CREATE TABLE IF NOT EXISTS assets (
                   id TEXT PRIMARY KEY, batch_id TEXT NOT NULL, path TEXT NOT NULL,
                   width INTEGER NOT NULL, height INTEGER NOT NULL, created_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS canvas_documents (
                   id TEXT PRIMARY KEY, title TEXT NOT NULL, scene_json TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );",
            );
            let _ = conn.execute(
                "ALTER TABLE generation_batches ADD COLUMN favorite INTEGER NOT NULL DEFAULT 0",
                [],
            );
        }
    }

    fn record_batch(
        &self,
        prompt: &str,
        provider: &str,
        model: &str,
        quantity: usize,
        assets: &[PathBuf],
    ) {
        let batch_id = Uuid::new_v4().to_string();
        if let Ok(conn) = Connection::open(&self.path) {
            let _ = conn.execute(
                "INSERT OR REPLACE INTO generation_batches
                 (id,created_at,prompt,provider,model,quantity,status,metadata_json)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                params![
                    batch_id,
                    Utc::now().to_rfc3339(),
                    prompt,
                    provider,
                    model,
                    quantity as i64,
                    "succeeded",
                    r#"{"source":"workbench","local":true}"#,
                ],
            );
            for asset in assets {
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO assets (id,batch_id,path,width,height,created_at)
                     VALUES (?1,?2,?3,?4,?5,?6)",
                    params![
                        Uuid::new_v4().to_string(),
                        batch_id,
                        asset.to_string_lossy().to_string(),
                        1536_i64,
                        1024_i64,
                        Utc::now().to_rfc3339(),
                    ],
                );
            }
        }
    }

    fn load_history(&self, query: &str, filter: &str) -> Vec<HistoryRecord> {
        let Ok(conn) = Connection::open(&self.path) else {
            return Vec::new();
        };
        let pattern = if query.trim().is_empty() {
            "%".to_string()
        } else {
            format!("%{}%", query.trim())
        };
        let Ok(mut statement) = conn.prepare(
            "SELECT g.id, g.prompt, g.provider, g.model, g.quantity, g.status, g.created_at,
                    MIN(a.path), g.favorite
             FROM generation_batches g
             LEFT JOIN assets a ON a.batch_id = g.id
             WHERE (g.prompt LIKE ?1 OR g.provider LIKE ?1 OR g.model LIKE ?1)
             AND (?2 = '全部'
                  OR (?2 = '已完成' AND g.status = 'succeeded')
                  OR (?2 = '进行中' AND g.status IN ('pending', 'processing'))
                  OR (?2 = '收藏' AND g.favorite = 1))
             GROUP BY g.id, g.prompt, g.provider, g.model, g.quantity, g.status,
                      g.created_at, g.favorite
             ORDER BY g.created_at DESC
             LIMIT 100",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = statement.query_map(params![pattern, filter], |row| {
            let quantity = row.get::<_, i64>(4)?.max(0) as usize;
            let asset_path = row.get::<_, Option<String>>(7)?.map(PathBuf::from);
            Ok(HistoryRecord {
                id: row.get(0)?,
                prompt: row.get(1)?,
                provider: row.get(2)?,
                model: row.get(3)?,
                quantity,
                status: row.get(5)?,
                created_at: row.get(6)?,
                asset_path,
                favorite: row.get::<_, i64>(8).unwrap_or_default() != 0,
            })
        }) else {
            return Vec::new();
        };
        rows.filter_map(Result::ok).collect()
    }

    fn set_history_favorite(&self, id: &str, favorite: bool) {
        if let Ok(conn) = Connection::open(&self.path) {
            let _ = conn.execute(
                "UPDATE generation_batches SET favorite = ?1 WHERE id = ?2",
                params![favorite as i64, id],
            );
        }
    }

    fn batch_asset_paths(&self, batch_id: &str) -> Vec<PathBuf> {
        let Ok(conn) = Connection::open(&self.path) else {
            return Vec::new();
        };
        let Ok(mut statement) = conn.prepare(
            "SELECT path FROM assets WHERE batch_id = ?1 ORDER BY created_at ASC, rowid ASC",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = statement.query_map(params![batch_id], |row| row.get::<_, String>(0)) else {
            return Vec::new();
        };
        rows.filter_map(Result::ok)
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .collect()
    }

    fn latest_batch_asset_paths(&self) -> Vec<PathBuf> {
        let Ok(conn) = Connection::open(&self.path) else {
            return Vec::new();
        };
        let Ok(mut statement) = conn.prepare(
            "SELECT a.path FROM assets a
             WHERE a.batch_id = (
                 SELECT id FROM generation_batches ORDER BY created_at DESC LIMIT 1
             )
             ORDER BY a.created_at ASC, a.rowid ASC LIMIT 12",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) else {
            return Vec::new();
        };
        rows.filter_map(Result::ok)
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .collect()
    }

    /// 筛选胶囊计数：[全部, 已完成, 进行中, 收藏]。
    fn history_filter_counts(&self) -> [usize; 4] {
        let Ok(conn) = Connection::open(&self.path) else {
            return [0; 4];
        };
        let count = |sql: &str| {
            conn.query_row(sql, [], |row| row.get::<_, i64>(0))
                .unwrap_or(0)
                .max(0) as usize
        };
        [
            count("SELECT COUNT(*) FROM generation_batches"),
            count("SELECT COUNT(*) FROM generation_batches WHERE status = 'succeeded'"),
            count(
                "SELECT COUNT(*) FROM generation_batches WHERE status IN ('pending', 'processing')",
            ),
            count("SELECT COUNT(*) FROM generation_batches WHERE favorite = 1"),
        ]
    }

    fn load_canvas_scene(&self) -> Option<CanvasScene> {
        let conn = Connection::open(&self.path).ok()?;
        let scene_json: String = conn
            .query_row(
                "SELECT scene_json FROM canvas_documents ORDER BY updated_at DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .ok()?;
        serde_json::from_str(&scene_json).ok()
    }

    fn save_canvas_scene(&self, scene: &CanvasScene) {
        let Ok(conn) = Connection::open(&self.path) else {
            return;
        };
        let Ok(scene_json) = serde_json::to_string(scene) else {
            return;
        };
        let _ = conn.execute(
            "INSERT OR REPLACE INTO canvas_documents (id,title,scene_json,updated_at)
             VALUES (?1,?2,?3,?4)",
            params![
                "default-canvas",
                "Lumen 创作画布",
                scene_json,
                Utc::now().to_rfc3339(),
            ],
        );
    }
}

struct GenerationOutcome {
    result: Result<Vec<api::ImageResult>, String>,
    prompt: String,
    provider: String,
    model: String,
    quantity: usize,
    /// 发起生成时确定的保存目录（避免生成途中用户切换模式或改设置导致存错目录）。
    save_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct CanvasNode {
    id: String,
    title: String,
    kind: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    asset_index: usize,
    group_id: Option<String>,
    collapsed: bool,
}

type CanvasPoint = (f32, f32);

enum CanvasDrag {
    Pan {
        start: CanvasPoint,
        origin: CanvasPoint,
        middle: bool,
    },
    Marquee {
        start: CanvasPoint,
        end: CanvasPoint,
        additive: bool,
    },
    Move {
        start: CanvasPoint,
        before: CanvasScene,
        click_selection: Vec<String>,
    },
    Resize {
        start: CanvasPoint,
        size: CanvasPoint,
        before: CanvasScene,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct CanvasScene {
    nodes: Vec<CanvasNode>,
    selected: usize,
    #[serde(default)]
    selected_ids: Vec<String>,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CanvasLayerMove {
    Up,
    Down,
    Top,
    Bottom,
}

const CANVAS_LAYER_MOVES: [(CanvasLayerMove, IconName, &str); 4] = [
    (CanvasLayerMove::Up, IconName::ArrowUp, "上移一层"),
    (CanvasLayerMove::Down, IconName::ArrowDown, "下移一层"),
    (CanvasLayerMove::Top, IconName::CollapseUp, "移至顶层"),
    (CanvasLayerMove::Bottom, IconName::CollapseDown, "移至底层"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum CanvasAi {
    Generate,
    Variation,
    Expand,
    Redraw,
    LocalRedraw,
}

impl CanvasAi {
    fn label(self) -> &'static str {
        match self {
            Self::Generate => "生成图片",
            Self::Variation => "生成变体",
            Self::Expand => "扩展画面",
            Self::Redraw => "AI 重绘",
            Self::LocalRedraw => "局部重绘",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocalRedrawMode {
    Full,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocalRedrawTool {
    Brush,
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocalRedrawColor {
    Red,
    Green,
}

impl LocalRedrawColor {
    fn rgb(self) -> [u8; 3] {
        match self {
            Self::Red => [244, 114, 137],
            Self::Green => [100, 213, 162],
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Red => Color::hex(0xF47289),
            Self::Green => Color::hex(0x64D5A2),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CanvasAction {
    Preview,
    SaveOriginal,
    Reference,
    Copy,
    Cut,
    Paste,
    Duplicate,
    Move(CanvasLayerMove),
    Fold,
    Delete,
    Ai(CanvasAi),
}

impl CanvasAction {
    fn shortcut(self) -> Option<Shortcut> {
        Some(match self {
            Self::Copy => Shortcut::command('c'),
            Self::Cut => Shortcut::command('x'),
            Self::Paste => Shortcut::command('v'),
            Self::Duplicate => Shortcut::command('d'),
            Self::Move(CanvasLayerMove::Up) => Shortcut::command(']'),
            Self::Move(CanvasLayerMove::Down) => Shortcut::command('['),
            Self::Move(CanvasLayerMove::Top) => Shortcut::new(']'),
            Self::Move(CanvasLayerMove::Bottom) => Shortcut::new('['),
            Self::Delete => Shortcut::new(Key::Delete),
            _ => return None,
        })
    }
}

impl CanvasScene {
    fn normalize_selection(&mut self) {
        if self.nodes.is_empty() {
            self.selected = 0;
            self.selected_ids.clear();
            return;
        }

        let mut ids = Vec::new();
        for id in self.selected_ids.drain(..) {
            if self.nodes.iter().any(|node| node.id == id) && !ids.contains(&id) {
                ids.push(id);
            }
        }
        self.selected_ids = ids;
        self.selected = self
            .selected_ids
            .first()
            .and_then(|id| self.nodes.iter().position(|node| &node.id == id))
            .unwrap_or_default();
    }

    fn set_selection_ids(&mut self, ids: Vec<String>) {
        self.selected_ids = ids;
        self.normalize_selection();
    }

    fn set_selection_id(&mut self, id: &str) {
        self.set_selection_ids(vec![id.to_owned()]);
    }

    fn primary(&self) -> Option<&CanvasNode> {
        let id = self.selected_ids.first()?;
        self.nodes.get(self.selected).filter(|node| &node.id == id)
    }

    fn selection(&self) -> impl Iterator<Item = &CanvasNode> {
        self.nodes
            .iter()
            .filter(|n| self.selected_ids.contains(&n.id))
    }

    fn remove_selection(&mut self) {
        self.nodes
            .retain(|node| !self.selected_ids.contains(&node.id));
        self.set_selection_ids(Vec::new());
    }

    fn insert_copies(&mut self, originals: &[CanvasNode], offset: CanvasPoint) {
        let mut groups = std::collections::HashMap::new();
        let mut ids = Vec::new();
        for original in originals {
            let mut node = original.clone();
            node.id = Uuid::new_v4().to_string();
            node.x += offset.0;
            node.y += offset.1;
            if let Some(group) = &original.group_id {
                let new_group = groups
                    .entry(group)
                    .or_insert_with(|| Uuid::new_v4().to_string());
                node.group_id = Some(new_group.clone());
            }
            ids.push(node.id.clone());
            self.nodes.push(node);
        }
        self.set_selection_ids(ids);
    }

    fn can_move(&self, direction: CanvasLayerMove) -> bool {
        let up = matches!(direction, CanvasLayerMove::Up | CanvasLayerMove::Top);
        self.nodes.windows(2).any(|pair| {
            self.selected_ids.contains(&pair[0].id) == up
                && self.selected_ids.contains(&pair[1].id) != up
        })
    }

    fn move_selection(&mut self, direction: CanvasLayerMove) {
        let selected = |node: &CanvasNode| self.selected_ids.contains(&node.id);
        match direction {
            CanvasLayerMove::Top => self.nodes.sort_by_key(selected),
            CanvasLayerMove::Bottom => self.nodes.sort_by_key(|n| !selected(n)),
            CanvasLayerMove::Up => {
                for i in (1..self.nodes.len()).rev() {
                    if selected(&self.nodes[i - 1]) && !selected(&self.nodes[i]) {
                        self.nodes.swap(i - 1, i);
                    }
                }
            }
            CanvasLayerMove::Down => {
                for i in 1..self.nodes.len() {
                    if selected(&self.nodes[i]) && !selected(&self.nodes[i - 1]) {
                        self.nodes.swap(i - 1, i);
                    }
                }
            }
        }
        self.normalize_selection();
    }

    fn toggle_batches(&mut self) {
        let Some(collapse) = self.primary().map(|node| !node.collapsed) else {
            return;
        };
        let groups: Vec<_> = self
            .selection()
            .filter_map(|n| n.group_id.clone())
            .collect();
        for node in &mut self.nodes {
            if self.selected_ids.contains(&node.id)
                || node.group_id.as_ref().is_some_and(|id| groups.contains(id))
            {
                node.collapsed = collapse;
            }
        }
    }
}

impl Default for CanvasScene {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            selected: 0,
            selected_ids: Vec::new(),
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ProjectExport {
    format: String,
    exported_at: String,
    prompt: String,
    model: String,
    size: String,
    quantity: String,
    channel: String,
    #[serde(default)]
    canvas_scene: CanvasScene,
    #[serde(default)]
    assets: Vec<String>,
    #[serde(default)]
    reference_asset: Option<String>,
    #[serde(default)]
    reference_name: String,
    #[serde(default)]
    aspect_ratio: String,
    #[serde(default)]
    resolution: String,
    #[serde(default)]
    quality: String,
    #[serde(default)]
    output_format: String,
    #[serde(default = "default_custom_ratio_part", alias = "custom_width")]
    custom_ratio_w: String,
    #[serde(default = "default_custom_ratio_part", alias = "custom_height")]
    custom_ratio_h: String,
    #[serde(default)]
    custom_quantity: String,
    #[serde(default)]
    reference_assets: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Studio,
    Projects,
    Canvas,
    History,
    Prompts,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Studio => "工作台",
            Page::Projects => "项目",
            Page::Canvas => "无限画布",
            Page::History => "生成记录",
            Page::Prompts => "提示词库",
        }
    }
}

/// 设置弹窗输入控件局部主题（参考 Winc 设置浮层）：圆角 6、未聚焦边框融入底色、聚焦显示紫色细边与焦点环。
fn settings_control_theme(mut t: Theme) -> Theme {
    t.surface = PANEL;
    t.border = PANEL;
    t.border_strong = BORDER;
    t.radius = 6.0;
    t.font_size = 14.0;
    t.font_size_sm = 13.0;
    t.control_height = 34.0;
    t.control_height_sm = 30.0;
    t
}

/// 设置行右侧普通按钮局部主题（参考 Winc）：高 32 / 30、圆角 6 的无框灰底按钮，区别于亮描边按钮。
fn settings_button_theme(base: Theme) -> Theme {
    let mut t = settings_control_theme(base);
    t.secondary = MUTED;
    t.secondary_foreground = TEXT;
    t.surface = MUTED;
    t.muted = Color::hex(0x353641);
    t.control_height = 32.0;
    t.spacing = 8.0;
    t
}

fn settings_notice_color(note: &str) -> Color {
    if note.contains("失败")
        || note.contains("请先")
        || note.contains("请填写")
        || note.contains("请至少")
        || note.contains("请输入")
        || note.contains("已经存在")
        || note.contains("未发现")
        || note.contains("中断")
    {
        WARNING_COLOR
    } else if note.contains("正在") {
        ACCENT
    } else {
        GREEN
    }
}

/// 组标题行：高 28（含与分组的间距）、13px 淡色字，左缘与分组卡片左缘对齐。
fn settings_group_heading(ui: &mut Ui<'_>, title: &str) {
    ui.row().w_fill().h(28).items_center().children(|ui| {
        ui.text(title).text_size(13).text_color(SUBTEXT);
    });
}

/// 组内分隔线：1px 细线，左右各内缩 14（与行内文字左缘对齐）。
fn settings_divider(ui: &mut Ui<'_>) {
    ui.column().w_fill().h(1).mx(14).bg(SETTINGS_DIVIDER);
}

fn settings_search_input(ui: &mut Ui<'_>, query: &mut String, theme: Theme) {
    ui.with_theme(theme, |ui| {
        ui.text_input(query)
            .placeholder("搜索设置")
            .icon(IconName::Search)
            .w_fill();
    });
}

fn settings_window_id() -> cpui::Window {
    cpui::Window::named("lumen-settings")
}

fn redraw_window_id() -> cpui::Window {
    cpui::Window::named("lumen-redraw")
}

fn project_form_window_id() -> cpui::Window {
    cpui::Window::named("lumen-project-form")
}

fn template_editor_window_id() -> cpui::Window {
    cpui::Window::named("lumen-template-editor")
}

fn template_picker_window_id() -> cpui::Window {
    cpui::Window::named("lumen-template-picker")
}

fn category_form_window_id() -> cpui::Window {
    cpui::Window::named("lumen-category-form")
}

fn key_dialog_window_id() -> cpui::Window {
    cpui::Window::named("lumen-key-dialog")
}

fn confirm_dialog_window_id() -> cpui::Window {
    cpui::Window::named("lumen-confirm-delete")
}

fn preview_window_id() -> cpui::Window {
    cpui::Window::named("lumen-image-preview")
}

fn canvas_ai_window_id() -> cpui::Window {
    cpui::Window::named("lumen-canvas-ai")
}

fn update_dialog_window_id() -> cpui::Window {
    cpui::Window::named("lumen-update")
}

fn secondary_window_ids() -> [cpui::Window; 11] {
    [
        settings_window_id(),
        redraw_window_id(),
        project_form_window_id(),
        template_editor_window_id(),
        template_picker_window_id(),
        category_form_window_id(),
        key_dialog_window_id(),
        confirm_dialog_window_id(),
        preview_window_id(),
        canvas_ai_window_id(),
        update_dialog_window_id(),
    ]
}

fn settings_window_options() -> Options {
    // 独立顶层窗口（不设 parent，保证黄灯最小化的是设置窗口本身而不是主窗口）；
    // macOS 用 integrated_title_bar 保留系统原生红绿灯（关闭 / 最小化到 Dock / 全屏缩放），
    // Windows / Linux 保留系统标题栏及原生最小化、最大化、关闭按钮。
    Options::new("设置")
        .size(940, 680)
        .min_size(820, 560)
        .resizable(true)
        .centered()
        .integrated_title_bar(true)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DeleteTarget {
    Category(String),
    Template(String),
    Channel(String),
    ChannelModel { channel_id: String, model: String },
    CanvasSelection,
}

fn dialog_button_theme(base: Theme) -> Theme {
    let mut theme = settings_button_theme(base);
    theme.radius = 8.0;
    theme.control_height = 36.0;
    theme.control_height_sm = 32.0;
    theme.font_size = 13.0;
    theme.surface = PANEL;
    theme.muted = MUTED;
    theme.border_strong = BORDER;
    theme.foreground = TEXT;
    theme
}

fn dialog_input_theme(base: Theme) -> Theme {
    let mut theme = settings_control_theme(base);
    theme.radius = 8.0;
    theme.surface = PANEL;
    theme.border = BORDER;
    theme.font_size = 14.0;
    theme
}

fn page_button_theme(base: Theme) -> Theme {
    let mut t = settings_button_theme(base);
    t.radius = 8.0;
    t.control_height = 34.0;
    t.control_height_sm = 32.0;
    t
}

fn page_input_theme(base: Theme) -> Theme {
    let mut t = settings_control_theme(base);
    t.radius = 8.0;
    t
}

/// 参数栏选项色块局部主题（对齐 01-studio 设计稿）：无描边深灰块，选中为柔和暗紫底 + 紫字，避免满屏亮描边。
fn param_chip_theme(base: Theme, selected: bool) -> Theme {
    let mut t = base;
    t.secondary = if selected {
        ACCENT_DARK
    } else {
        Color::hex(0x24252E)
    };
    t.secondary_foreground = if selected { ACCENT } else { SUBTEXT };
    t.radius = 8.0;
    t.control_height = 32.0;
    t.control_height_sm = 32.0;
    t.font_size = 13.0;
    t.font_size_sm = 13.0;
    t.spacing = 4.0;
    t
}

#[derive(Clone, Copy)]
enum RatioTileIcon {
    Shape(u32, u32),
    Dashed,
    None,
}

/// 参数栏带描边的可选卡片（参考比例选择面板）：原生按钮承接焦点/键盘/点击，
/// 叠加 `pointer_events_none` 画布绘制选中/悬停描边、按比例形状小图标与居中标签。
fn ratio_card(
    ui: &mut Ui<'_>,
    aria_label: &str,
    label: &str,
    icon: RatioTileIcon,
    selected: bool,
    height: f32,
    font_size: f32,
) -> bool {
    let mut theme = ui.theme();
    theme.radius = 8.0;
    theme.control_height = height;
    theme.control_height_sm = height;
    theme.font_size = font_size;
    theme.font_size_sm = font_size;
    theme.secondary = if selected {
        Color::hex(0x2B2745)
    } else {
        Color::hex(0x202129)
    };
    theme.secondary_foreground = if selected { ACCENT } else { TEXT };
    let mut clicked = false;
    ui.stack().w_fill().h(height).children(|ui| {
        let response = ui.with_theme(theme, |ui| {
            ui.button("")
                .aria_label(aria_label)
                .variant(cpui::ButtonVariant::Secondary)
                .w_fill()
                .response()
        });
        clicked = response.clicked();
        let hovered = response.hovered();
        ui.canvas(Sizing::FILL, height)
            .pointer_events_none()
            .paint(move |p| {
                let (w, h) = p.size();
                let border_color = if selected {
                    ACCENT
                } else if hovered {
                    Color::hex(0x525466)
                } else {
                    Color::hex(0x2F313C)
                };
                let mut frame = cpui::Path::new();
                frame.rounded_rect(
                    Rect::new(0.5, 0.5, (w - 1.0).max(1.0), (h - 1.0).max(1.0)),
                    7.5,
                );
                p.stroke_path(
                    &frame,
                    cpui::StrokeStyle::new(if selected { 1.3 } else { 1.0 }),
                    border_color,
                );

                let icon_color = if selected {
                    ACCENT
                } else if hovered {
                    TEXT
                } else {
                    SUBTEXT
                };
                let text_color = if selected {
                    ACCENT
                } else if hovered {
                    TEXT
                } else {
                    Color::hex(0xDADBE3)
                };
                let font = cpui::Font::ui(font_size);
                let text_w = p.measure(font, label);
                let text_y = h * 0.5 - font_size * 0.62;

                match icon {
                    RatioTileIcon::None => {
                        p.text(
                            font,
                            (((w - text_w) * 0.5).max(2.0), text_y),
                            label,
                            text_color,
                        );
                    }
                    RatioTileIcon::Shape(rw, rh) => {
                        let icon_slot = 16.0;
                        let start_x = ((w - icon_slot - 5.0 - text_w) * 0.5).max(4.0);
                        let scale = 13.0 / rw.max(rh).max(1) as f32;
                        let iw = (rw as f32 * scale).max(3.5);
                        let ih = (rh as f32 * scale).max(3.5);
                        let rect = Rect::new(
                            start_x + 1.0 + (14.0 - iw) * 0.5,
                            h * 0.5 - ih * 0.5,
                            iw,
                            ih,
                        );
                        let mut path = cpui::Path::new();
                        path.rounded_rect(rect, 2.2);
                        p.stroke_path(&path, cpui::StrokeStyle::new(1.5), icon_color);
                        p.text(font, (start_x + icon_slot + 5.0, text_y), label, text_color);
                    }
                    RatioTileIcon::Dashed => {
                        let icon_slot = 16.0;
                        let start_x = ((w - icon_slot - 5.0 - text_w) * 0.5).max(4.0);
                        let rect = Rect::new(start_x + 1.0, h * 0.5 - 7.0, 14.0, 14.0);
                        let mut path = cpui::Path::new();
                        path.rounded_rect(rect, 2.2);
                        let dashes = [2.5_f32, 2.0];
                        p.stroke_path(
                            &path,
                            cpui::StrokeStyle::new(1.3).dash(&dashes, 0.0),
                            icon_color,
                        );
                        p.text(font, (start_x + icon_slot + 5.0, text_y), label, text_color);
                    }
                }
            });
    });
    clicked
}

/// 设置页「支持粒度」勾选色块行，返回本次点击的粒度值（1K/2K/4K/8K）。
fn settings_granularity_chips(ui: &mut Ui<'_>, selected: &[String]) -> Option<String> {
    let mut clicked = None;
    ui.column().w(SETTINGS_CONTROL_WIDTH).children(|ui| {
        ui.grid_cols(4).w_fill().gap(6).children(|ui| {
            for option in GRANULARITY_OPTIONS {
                let active = selected.iter().any(|value| value == option);
                let mut chip_theme = ui.theme();
                chip_theme.radius = 7.0;
                chip_theme.control_height = 32.0;
                chip_theme.font_size = 13.0;
                chip_theme.secondary = ACCENT_DARK;
                chip_theme.secondary_foreground = ACCENT;
                chip_theme.surface = PANEL;
                chip_theme.border_strong = BORDER;
                chip_theme.foreground = SUBTEXT;
                if ui.with_theme(chip_theme, |ui| {
                    ui.button(option)
                        .variant(if active {
                            cpui::ButtonVariant::Secondary
                        } else {
                            cpui::ButtonVariant::Outline
                        })
                        .aria_label(format!("支持粒度 {option}"))
                        .w_fill()
                        .clicked()
                }) {
                    clicked = Some(option.to_string());
                }
            }
        });
    });
    clicked
}

struct ModelEditorConfig<'a> {
    id_prefix: &'a str,
    fetch_aria_label: &'a str,
    control_theme: Theme,
    btn_theme: Theme,
    show_fetch: bool,
    protect_last: bool,
    fetch_busy: bool,
    this_fetch_busy: bool,
}

#[derive(Default)]
struct ModelEditorResult {
    added: Vec<String>,
    removed: Vec<String>,
    add_requested: bool,
    fetch_requested: bool,
}

fn settings_model_editor(
    ui: &mut Ui<'_>,
    selected: &mut Vec<String>,
    candidates: &mut Vec<String>,
    manual_input: &mut String,
    config: ModelEditorConfig<'_>,
) -> ModelEditorResult {
    *candidates = merge_model_lists(candidates, selected);
    let option_pairs: Vec<(String, String)> = candidates
        .iter()
        .map(|model| (model.clone(), model.clone()))
        .collect();
    let previous = selected.clone();
    let protected = if config.protect_last && selected.len() <= 1 {
        selected.clone()
    } else {
        Vec::new()
    };
    let mut result = ModelEditorResult::default();

    ui.column().w(SETTINGS_CONTROL_WIDTH).gap(7).children(|ui| {
        ui.with_theme(config.control_theme, |ui| {
            ui.multi_combobox(selected, &option_pairs)
                .placeholder("选择或取消模型")
                .disabled_options(&protected)
                .w_fill()
                .aria_label(format!("{}模型多选", config.id_prefix))
                .response();
        });
        result.added = selected
            .iter()
            .filter(|model| !previous.contains(*model))
            .cloned()
            .collect();
        result.removed = previous
            .iter()
            .filter(|model| !selected.contains(*model))
            .cloned()
            .collect();

        ui.row().w_fill().gap(6).items_center().children(|ui| {
            let input_response = ui.with_theme(config.control_theme, |ui| {
                ui.text_input(manual_input)
                    .placeholder("输入模型 ID")
                    .aria_label(format!("{}模型输入", config.id_prefix))
                    .w_fill()
                    .response()
            });
            result.add_requested = input_response.submitted();
            if ui.with_theme(config.btn_theme, |ui| {
                ui.button("添加")
                    .icon(IconName::Plus)
                    .variant(cpui::ButtonVariant::Secondary)
                    .small()
                    .aria_label(format!("{}添加模型", config.id_prefix))
                    .clicked()
            }) {
                result.add_requested = true;
            }
        });

        if config.show_fetch {
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                if ui.with_theme(config.btn_theme, |ui| {
                    ui.button("获取模型")
                        .icon(IconName::Refresh)
                        .variant(cpui::ButtonVariant::Secondary)
                        .small()
                        .loading(config.this_fetch_busy)
                        .disabled(config.fetch_busy && !config.this_fetch_busy)
                        .aria_label(config.fetch_aria_label)
                        .clicked()
                }) {
                    result.fetch_requested = true;
                }
                ui.text("仅保留 gpt-image")
                    .text_size(11)
                    .text_color(SUBTEXT)
                    .line_clamp(1);
            });
        }
    });

    result
}

struct StorageEditorConfig<'a> {
    aria_prefix: &'a str,
    placeholder: &'a str,
    control_theme: Theme,
    btn_theme: Theme,
    dirty: bool,
}

#[derive(Default)]
struct StorageEditorResult {
    apply_value: Option<String>,
    pick_requested: bool,
}

/// 设置页「存储」行右侧目录编辑器：路径输入框（回车生效）+ 按需「保存」+ 纯图标「选择」目录按钮。
fn settings_storage_editor(
    ui: &mut Ui<'_>,
    input: &mut String,
    config: StorageEditorConfig<'_>,
) -> StorageEditorResult {
    let mut result = StorageEditorResult::default();
    ui.row()
        .w(SETTINGS_CONTROL_WIDTH)
        .gap(6)
        .items_center()
        .children(|ui| {
            let response = ui.with_theme(config.control_theme, |ui| {
                ui.text_input(input)
                    .placeholder(config.placeholder)
                    .aria_label(format!("{}路径输入", config.aria_prefix))
                    .w_fill()
                    .response()
            });
            if response.submitted() {
                result.apply_value = Some(input.clone());
            }
            if config.dirty
                && ui.with_theme(config.btn_theme, |ui| {
                    ui.button("保存")
                        .icon(IconName::Check)
                        .variant(cpui::ButtonVariant::Secondary)
                        .small()
                        .aria_label(format!("保存{}", config.aria_prefix))
                        .clicked()
                })
            {
                result.apply_value = Some(input.clone());
            }
            if ui.with_theme(config.btn_theme, |ui| {
                ui.button("选择目录")
                    .icon(IconName::FolderOpen)
                    .icon_only()
                    .variant(cpui::ButtonVariant::Secondary)
                    .small()
                    .tooltip("选择保存目录")
                    .aria_label(format!("选择{}", config.aria_prefix))
                    .clicked()
            }) {
                result.pick_requested = true;
            }
        });
    result
}

/// 切换勾选列表中的某个粒度；至少保留一项，结果按 1K→8K 顺序去重排列。
fn toggle_granularity_in_list(list: &mut Vec<String>, target: &str) {
    if list.iter().any(|value| value == target) {
        if list.len() > 1 {
            list.retain(|value| value != target);
        }
    } else {
        list.push(target.to_string());
    }
    *list = sanitize_granularities(list);
}

/// 参数栏分组小标签行：左侧 12px 灰标签，右侧可选 11px 弱提示，不用 `ui.field` 的大白标签。
fn param_label_row(ui: &mut Ui<'_>, label: &str, hint: &str) {
    ui.row().w_fill().items_center().gap(8).children(|ui| {
        ui.text(label).text_size(12).text_color(SUBTEXT);
        ui.spacer();
        if !hint.is_empty() {
            ui.text(hint)
                .text_size(11)
                .text_color(SUBTEXT.alpha(0.78))
                .line_clamp(1);
        }
    });
}

/// 质量参数值的中文短标签（仅界面展示，传给接口的 `self.quality` 值不变）。
fn quality_short_label(value: &str) -> &str {
    match value {
        "low" => "低",
        "medium" => "标准",
        "high" => "高",
        "xhigh" => "极高",
        "max" => "最高",
        other => other,
    }
}

/// 等比缩放图片以放入 `max_w × max_h` 的框内（不拉伸、不裁剪）。
fn fit_image_size(bitmap: &Bitmap, max_w: f32, max_h: f32) -> (f32, f32) {
    let (bw, bh) = bitmap.size();
    if bw == 0 || bh == 0 || max_w <= 0.0 || max_h <= 0.0 {
        return (max_w.max(1.0), max_h.max(1.0));
    }
    let scale = (max_w / bw as f32).min(max_h / bh as f32);
    ((bw as f32 * scale).max(1.0), (bh as f32 * scale).max(1.0))
}

/// 流式结果项尺寸：以目标高度为基准，按图片原始宽高比推出宽度，超宽/极窄图也等比约束。
fn studio_flow_image_size(bitmap: &Bitmap, target_h: f32, max_w: f32) -> (f32, f32) {
    let (bw, bh) = bitmap.size();
    if bw == 0 || bh == 0 {
        return (target_h.max(1.0), target_h.max(1.0));
    }
    let safe_max_w = max_w.max(1.0);
    let min_w = 120.0_f32.min(safe_max_w);
    let ratio = bw as f32 / bh as f32;
    let width = (target_h.max(1.0) * ratio).clamp(min_w, safe_max_w);
    (width, width / ratio)
}

struct StudioCardSpec {
    tag: String,
    selected: bool,
    image_w: f32,
    image_h: f32,
    card_width: Sizing,
    btn_theme: Theme,
}

#[derive(Default)]
struct StudioCardAction {
    clicked: bool,
    preview: bool,
    reference: bool,
}

fn draw_studio_card(ui: &mut Ui<'_>, image: &Bitmap, spec: StudioCardSpec) -> StudioCardAction {
    let mut action = StudioCardAction::default();
    let card = ui
        .column()
        .w(spec.card_width)
        .gap(10)
        .p(10)
        .rounded(12)
        .bg(SURFACE);
    let card = if spec.selected {
        card.border(2, ACCENT)
    } else {
        card.border(1, BORDER)
    };
    let (_, response) = card.children_with_response(|ui| {
        ui.column()
            .w_fill()
            .h(spec.image_h)
            .rounded(8)
            .bg(Color::hex(0x0E0F12))
            .items_center()
            .justify_center()
            .children(|ui| {
                ui.image(image)
                    .size(spec.image_w, spec.image_h)
                    .alt(format!("生成结果变体 {}", spec.tag));
            });
        ui.row().w_fill().items_center().gap(8).children(|ui| {
            ui.row()
                .size(24, 24)
                .rounded(6)
                .justify_center()
                .items_center()
                .bg(if spec.selected { ACCENT } else { MUTED })
                .children(|ui| {
                    ui.text(&spec.tag)
                        .font_semibold()
                        .text_size(12)
                        .text_color(if spec.selected {
                            Color::hex(0x201C3B)
                        } else {
                            TEXT
                        });
                });
            ui.text(if spec.selected { "已选" } else { "变体" })
                .text_size(13)
                .text_color(if spec.selected { ACCENT } else { SUBTEXT });
            ui.spacer();
            if ui.with_theme(spec.btn_theme, |ui| {
                ui.button("预览大图")
                    .icon(IconName::Eye)
                    .icon_only()
                    .ghost()
                    .small()
                    .tooltip("查看原图")
                    .clicked()
            }) {
                action.preview = true;
            }
            if ui.with_theme(spec.btn_theme, |ui| {
                ui.button("作参考图")
                    .icon(IconName::Image)
                    .icon_only()
                    .ghost()
                    .small()
                    .tooltip("设为参考图继续创作")
                    .clicked()
            }) {
                action.reference = true;
            }
        });
    });
    action.clicked = response.clicked();
    action
}

/// 把 RFC3339 时间格式化为本地 `MM-DD HH:mm`，解析失败时退回前 16 个字符。
fn format_history_time(raw: &str) -> String {
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(raw) {
        return parsed
            .with_timezone(&chrono::Local)
            .format("%m-%d %H:%M")
            .to_string();
    }
    raw.chars().take(16).collect()
}

/// 按字符数截断标题，避免过长标题挤占节点或列表宽度。
fn short_label(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

const CANVAS_FIT_TOP: f32 = 158.0;
const CANVAS_FIT_BOTTOM: f32 = 108.0;
const CANVAS_BAR_HEIGHT: f32 = 44.0;
const CANVAS_BOTTOM: f32 = 16.0;
const CANVAS_DOCK_HEIGHT: f32 = 62.0;

fn canvas_union(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(
        x,
        y,
        a.right().max(b.right()) - x,
        a.bottom().max(b.bottom()) - y,
    )
}

fn canvas_marquee(start: CanvasPoint, end: CanvasPoint) -> Rect {
    Rect::new(
        start.0.min(end.0),
        start.1.min(end.1),
        (end.0 - start.0).abs(),
        (end.1 - start.1).abs(),
    )
}

fn canvas_toolbar_position(view: CanvasPoint, selection: Rect, width: f32) -> Option<CanvasPoint> {
    let visible = selection.intersect(Rect::new(0.0, 0.0, view.0, view.1));
    if visible.w <= 0.0 || visible.h <= 0.0 {
        return None;
    }
    let x = (visible.x + (visible.w - width) * 0.5).clamp(12.0, (view.0 - width - 12.0).max(12.0));
    let top = 68.0;
    let limit = (view.1 - CANVAS_BOTTOM - CANVAS_DOCK_HEIGHT - CANVAS_BAR_HEIGHT - 12.0).max(top);
    let above = selection.y - CANVAS_BAR_HEIGHT - 34.0;
    let below = selection.bottom() + 16.0;
    let y = if above < top && below <= limit {
        below
    } else {
        above.clamp(top, limit)
    };
    Some((x, y))
}

fn canvas_outline(p: &mut cpui::Painter<'_>, r: Rect, thickness: f32, color: Color) {
    let corners = [
        (r.x, r.y),
        (r.right(), r.y),
        (r.right(), r.bottom()),
        (r.x, r.bottom()),
        (r.x, r.y),
    ];
    for edge in corners.windows(2) {
        p.line(edge[0], edge[1], thickness, color);
    }
}

fn canvas_bar_theme(mut theme: Theme) -> Theme {
    theme.font_size = 13.0;
    theme.font_size_sm = 12.0;
    theme.control_height = 34.0;
    theme.row_height = 34.0;
    theme.radius = 7.0;
    theme.spacing = 5.0;
    theme.foreground = Color::hex(0xD4D4DF);
    theme.secondary = ACCENT_DARK;
    theme.secondary_foreground = ACCENT;
    theme
}

fn canvas_divider(ui: &mut Ui<'_>) {
    ui.column().w(1).h(24).mx(6).bg(BORDER);
}

fn canvas_bar<'u, 'a>(ui: &'u mut Ui<'a>) -> cpui::Container<'u, 'a> {
    ui.row()
        .absolute()
        .h(CANVAS_BAR_HEIGHT)
        .p(5)
        .gap(0)
        .items_center()
        .rounded(11)
        .border(1, BORDER)
        .bg(SURFACE)
        .shadow_md()
}

fn canvas_icon(ui: &mut Ui<'_>, icon: IconName, label: &str, enabled: bool) -> cpui::Response {
    ui.button(label)
        .icon(icon)
        .icon_only()
        .ghost()
        .tooltip(label)
        .disabled(!enabled)
        .response()
}

fn redraw_mode_tabs(ui: &mut Ui<'_>, mode: &mut LocalRedrawMode) -> bool {
    let mut changed = false;
    ui.row()
        .w_fill()
        .h(44)
        .p(4)
        .gap(4)
        .rounded(10)
        .bg(BG)
        .border(1, BORDER)
        .items_center()
        .children(|ui| {
            for (value, label) in [
                (LocalRedrawMode::Full, "整图重绘"),
                (LocalRedrawMode::Local, "局部重绘"),
            ] {
                let active = *mode == value;
                let mut theme = ui.theme();
                theme.radius = 7.0;
                theme.control_height = 34.0;
                theme.font_size = 13.0;
                theme.secondary = PANEL;
                theme.secondary_foreground = ACCENT;
                theme.foreground = SUBTEXT;
                theme.muted = MUTED;
                let clicked = ui.with_theme(theme, |ui| {
                    ui.button(label)
                        .variant(if active {
                            cpui::ButtonVariant::Secondary
                        } else {
                            cpui::ButtonVariant::Ghost
                        })
                        .w_fill()
                        .clicked()
                });
                if clicked && !active {
                    *mode = value;
                    changed = true;
                }
            }
        });
    changed
}

fn redraw_tool_button(ui: &mut Ui<'_>, icon: IconName, label: &str, active: bool) -> bool {
    let mut clicked = false;
    ui.stack().w_fill().h(38).children(|ui| {
        ui.row()
            .w_fill()
            .h_fill()
            .rounded(8)
            .bg(if active { ACCENT_DARK } else { PANEL })
            .border(1, if active { ACCENT.alpha(0.7) } else { BORDER })
            .children(|_| {});
        let mut theme = ui.theme();
        theme.radius = 8.0;
        theme.control_height = 38.0;
        theme.font_size = 13.0;
        theme.foreground = if active { ACCENT } else { TEXT };
        theme.muted = if active {
            ACCENT.alpha(0.18)
        } else {
            Color::hex(0xFFFFFF).alpha(0.06)
        };
        clicked = ui.with_theme(theme, |ui| {
            ui.button(label).icon(icon).ghost().w_fill().clicked()
        });
    });
    clicked
}

fn redraw_color_swatch(ui: &mut Ui<'_>, color: LocalRedrawColor, selected: bool) -> bool {
    let fill = color.color();
    let label = match color {
        LocalRedrawColor::Red => "粉色标记",
        LocalRedrawColor::Green => "绿色标记",
    };
    let response = ui.canvas(32, 32).aria_label(label).paint(|p| {
        if selected {
            p.circle((16.0, 16.0), 13.0, 1.6, fill);
        }
        p.rounded(Rect::new(7.0, 7.0, 18.0, 18.0), 9.0, fill);
    });
    if response.hovered() {
        ui.set_cursor(cpui::CursorIcon::Pointer);
    }
    response.clicked()
}

fn prompt_category_row(
    ui: &mut Ui<'_>,
    icon: IconName,
    label: &str,
    selected: bool,
    count: Option<usize>,
    editable: bool,
) -> (bool, bool, bool) {
    let mut edit_clicked = false;
    let mut delete_clicked = false;
    let bg = if selected {
        ACCENT_DARK
    } else {
        Color::hex(0x000000).alpha(0.0)
    };
    let fg = if selected { ACCENT } else { TEXT };
    let icon_color = if selected { ACCENT } else { SUBTEXT };
    let (_, response) = ui
        .row()
        .w_fill()
        .h(36)
        .px(8)
        .gap(4)
        .rounded(8)
        .items_center()
        .bg(bg)
        .children_with_response(|ui| {
            ui.icon(icon).size(14).text_color(icon_color);
            ui.text(short_label(label, 10))
                .text_size(13)
                .text_color(fg)
                .line_clamp(1)
                .w_fill()
                .ml(4);
            if let Some(count) = count {
                ui.text(count.to_string())
                    .text_size(11)
                    .text_color(SUBTEXT)
                    .mr(if editable { 0 } else { 4 });
            }
            if editable {
                let mut icon_theme = ui.theme();
                icon_theme.foreground = SUBTEXT;
                icon_theme.muted = MUTED;
                icon_theme.control_height = 26.0;
                icon_theme.radius = 6.0;
                icon_theme.font_size = 12.0;
                if ui.with_theme(icon_theme, |ui| {
                    ui.button("编辑分类")
                        .icon(IconName::Edit)
                        .icon_only()
                        .ghost()
                        .tooltip("重命名分类")
                        .clicked()
                }) {
                    edit_clicked = true;
                }
                if ui.with_theme(icon_theme, |ui| {
                    ui.button("删除分类")
                        .icon(IconName::Trash)
                        .icon_only()
                        .ghost()
                        .tooltip("删除分类（该分类模板移入其他分类）")
                        .clicked()
                }) {
                    delete_clicked = true;
                }
            }
        });
    if response.hovered() {
        ui.set_cursor(cpui::CursorIcon::Pointer);
    }
    (response.clicked(), edit_clicked, delete_clicked)
}

// 采用原生按钮承接焦点、键盘和弹出菜单，图标与文字垂直排在其上。
fn canvas_dock_button(
    ui: &mut Ui<'_>,
    icon: IconName,
    label: &str,
    active: bool,
) -> cpui::Response {
    let mut theme = ui.theme();
    theme.control_height = 50.0;
    ui.stack().size(68, 50).children(|ui| {
        let response = ui.with_theme(theme, |ui| {
            ui.button("")
                .aria_label(label)
                .w(68)
                .variant(if active {
                    cpui::ButtonVariant::Secondary
                } else {
                    cpui::ButtonVariant::Ghost
                })
                .response()
        });
        let color = if active {
            ACCENT
        } else if response.hovered() {
            TEXT
        } else {
            theme.foreground
        };
        ui.canvas(68, 50).pointer_events_none().paint(|p| {
            if icon == IconName::Mouse {
                let cursor = [
                    (27.0, 7.0),
                    (42.0, 13.0),
                    (35.5, 15.5),
                    (33.0, 22.0),
                    (27.0, 7.0),
                ];
                for edge in cursor.windows(2) {
                    p.line(edge[0], edge[1], 1.65, color);
                }
            } else {
                p.icon(icon, Rect::new(24.0, 5.0, 20.0, 20.0), color);
            }
            let font = cpui::Font::ui(12.0);
            let x = (68.0 - p.measure(font, label)) * 0.5;
            p.text(font, (x, 29.0), label, color);
        });
        response
    })
}

type WindowGeometryEntry = (cpui::Window, (f32, f32), (f32, f32));

struct Workbench {
    page: Page,
    store: Store,
    db: Database,
    prompt: String,
    model: String,
    size: String,
    quantity: String,
    aspect_ratio: String,
    resolution: String,
    quality: String,
    output_format: String,
    custom_ratio_w: String,
    custom_ratio_h: String,
    custom_quantity: String,
    more_settings_open: bool,
    prompt_save_pending: bool,
    last_prompt_persist: Option<Instant>,
    channel: String,
    selected: usize,
    generation_mode: i32,
    generated_notice: Option<String>,
    history_query: String,
    history_filter: String,
    show_settings: bool,
    show_update_dialog: bool,
    update_dialog_parent: cpui::Window,
    #[cfg(test)]
    update_state_override: Option<updates::UpdateState>,
    settings_section: String,
    settings_query: String,
    interface_name: String,
    interface_url: String,
    interface_key: String,
    interface_model: String,
    interface_models: Vec<String>,
    interface_model_options: Vec<String>,
    interface_protocol: String,
    interface_granularities: Vec<String>,
    channel_model_inputs: std::collections::HashMap<String, String>,
    text_to_image_dir_input: String,
    image_to_image_dir_input: String,
    show_template: bool,
    show_prompt_editor: bool,
    editing_template: Option<usize>,
    prompt_category: String,
    prompt_search: String,
    picker_category: String,
    category_form_open: bool,
    category_edit_target: Option<String>,
    category_input: String,
    category_error: Option<String>,
    template_name: String,
    template_prompt: String,
    template_category: String,
    studio_paths: Vec<PathBuf>,
    studio_bitmaps: Vec<Bitmap>,
    studio_compare: bool,
    preview_item: Option<(Bitmap, String)>,
    canvas_zoom: f32,
    canvas_pan: (f32, f32),
    canvas_scene: CanvasScene,
    canvas_pan_tool: bool,
    canvas_prompt: String,
    canvas_ai: CanvasAi,
    canvas_drag: Option<CanvasDrag>,
    canvas_clipboard: Vec<CanvasNode>,
    canvas_save_source: Option<PathBuf>,
    show_local_redraw: bool,
    show_canvas_ai: bool,
    pending_delete: Option<DeleteTarget>,
    raise_windows: Vec<cpui::Window>,
    template_editor_parent: cpui::Window,
    category_form_parent: cpui::Window,
    confirm_parent: cpui::Window,
    window_geometry: Vec<WindowGeometryEntry>,
    work_area: Option<(f32, f32, f32, f32)>,
    picker_highlight_id: Option<String>,
    picker_highlight_until: Option<Instant>,
    local_redraw_bitmap: Option<Bitmap>,
    local_redraw_overlay: Option<Bitmap>,
    local_redraw_overlay_rgba: Vec<u8>,
    local_redraw_mask_rgba: Vec<u8>,
    local_redraw_size: (u32, u32),
    local_redraw_mode: LocalRedrawMode,
    local_redraw_model: String,
    local_redraw_tool: LocalRedrawTool,
    local_redraw_color: LocalRedrawColor,
    local_redraw_brush_size: f32,
    local_redraw_prompt: String,
    local_redraw_drawing: bool,
    local_redraw_last_point: Option<(f32, f32)>,
    local_redraw_undo: Vec<(Vec<u8>, Vec<u8>)>,
    local_redraw_redo: Vec<(Vec<u8>, Vec<u8>)>,
    canvas_undo: Vec<CanvasScene>,
    canvas_redo: Vec<CanvasScene>,
    logo: Bitmap,
    reference_paths: Vec<PathBuf>,
    reference_names: Vec<String>,
    reference_bitmaps: Vec<Bitmap>,
    local_assets: Vec<PathBuf>,
    global_local_assets: Option<Vec<PathBuf>>,
    active_project: Option<ActiveCanvasProject>,
    show_project_form: bool,
    project_form_mode: ProjectFormMode,
    project_name_input: String,
    project_dir_input: String,
    project_form_error: Option<String>,
    project_page_notice: Option<String>,
    canvas_bitmaps: std::collections::HashMap<usize, Option<Bitmap>>,
    history_preview_cache: Vec<(PathBuf, Bitmap)>,
    generation_rx: Option<Receiver<GenerationOutcome>>,
    generation_busy: bool,
    generation_status: Option<String>,
    show_key_dialog: bool,
    key_channel_id: String,
    key_value: String,
    key_notice: Option<String>,
    settings_notice: Option<String>,
    connection_rx: Option<Receiver<(String, Result<(), String>)>>,
    connection_busy: bool,
    model_fetch_rx: Option<Receiver<ModelFetchResult>>,
    model_fetch_busy: bool,
    model_fetch_target: Option<ModelFetchTarget>,
    auto_check_update: bool,
    update_state: updates::UpdateState,
    update_waker_set: bool,
    update_action_error: Option<String>,
}

impl Workbench {
    fn new(dir: PathBuf) -> Self {
        let store = Store::load(dir);
        let state = store.state.clone();
        let logo =
            Bitmap::from_png(include_bytes!("../assets/lumen-logo.png")).expect("lumen-logo");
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
            channel_model_inputs: std::collections::HashMap::new(),
            text_to_image_dir_input,
            image_to_image_dir_input,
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
            generation_rx: None,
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
            update_state: updates::state(),
            update_waker_set: false,
            update_action_error: None,
            store,
            db,
        };
        workbench.normalize_model_for_channel();
        workbench.normalize_resolution_for_channel();
        workbench.init_studio_batch();
        workbench.save();
        workbench
    }

    fn theme() -> Theme {
        let mut t = Theme::dark()
            .with_accent(ACCENT)
            .with_font_size(14.0)
            .with_radius(10.0);
        t.background = BG;
        t.foreground = TEXT;
        t.surface = SURFACE;
        t.muted = MUTED;
        t.muted_foreground = SUBTEXT;
        t.border = BORDER;
        t.border_strong = Color::hex(0x585A68);
        t.accent_foreground = Color::hex(0x201C3B);
        t.secondary = PANEL;
        t.secondary_foreground = TEXT;
        t.ring = ACCENT.alpha(0.35);
        t
    }

    fn save(&mut self) {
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
        self.store.persist();
        self.persist_active_project();
    }

    fn poll_updates(&mut self, ui: &mut Ui<'_>) {
        if !self.update_waker_set {
            updates::set_waker(ui.waker());
            self.update_waker_set = true;
        }
        #[cfg(test)]
        if let Some(override_state) = self.update_state_override.clone() {
            self.update_state = override_state;
            if matches!(
                self.update_state,
                updates::UpdateState::Checking | updates::UpdateState::Downloading { .. }
            ) {
                ui.request_repaint_after(Duration::from_millis(250));
            }
            return;
        }
        self.update_state = updates::state();
        if matches!(
            self.update_state,
            updates::UpdateState::Checking | updates::UpdateState::Downloading { .. }
        ) {
            ui.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn draw_software_update_card(&mut self, ui: &mut Ui<'_>) {
        let btn_theme = settings_button_theme(ui.theme());
        let state = self.update_state.clone();
        let can_install = updates::can_install();
        let hint = updates::delivery_hint();
        let action_error = self.update_action_error.clone();
        let current_version = updates::CURRENT_VERSION.to_string();

        let (headline, subline, status_color, notes_preview, download_percent) = match &state {
            updates::UpdateState::Off => (
                "自动更新未启用".to_string(),
                "当前构建未内置有效更新公钥，可从发布页手动下载新版本。".to_string(),
                SUBTEXT,
                None,
                None,
            ),
            updates::UpdateState::Idle => (
                "尚未检查更新".to_string(),
                format!("当前版本 {current_version} · {hint}"),
                SUBTEXT,
                None,
                None,
            ),
            updates::UpdateState::Checking => (
                "正在检查更新…".to_string(),
                "正在获取已签名的更新清单并校验签名。".to_string(),
                ACCENT,
                None,
                None,
            ),
            updates::UpdateState::Latest => (
                format!("当前已是最新版本（{current_version}）"),
                "没有发现比当前版本更新的发布。".to_string(),
                GREEN,
                None,
                None,
            ),
            updates::UpdateState::Found { version, notes } => {
                let preview = notes
                    .lines()
                    .map(str::trim)
                    .find(|line| !line.is_empty())
                    .map(|line| line.chars().take(96).collect::<String>())
                    .filter(|line| !line.is_empty());
                let sub = if can_install {
                    format!("发现新版本 {version}，点击「立即更新」下载并在重启后完成安装。")
                } else {
                    format!("发现新版本 {version}，当前安装方式需前往发布页下载升级。")
                };
                (format!("发现新版本 {version}"), sub, ACCENT, preview, None)
            }
            updates::UpdateState::Downloading { version, percent } => (
                format!("正在下载新版本 {version}（{percent}%）"),
                "下载完成后会自动核对文件大小与 Ed25519 签名。".to_string(),
                ACCENT,
                None,
                Some(*percent),
            ),
            updates::UpdateState::Ready { version } => (
                format!("新版本 {version} 已准备就绪"),
                "更新包已通过签名校验，重启后立即完成安装。".to_string(),
                GREEN,
                None,
                None,
            ),
            updates::UpdateState::Failed(error) => (
                "检查更新失败".to_string(),
                error.clone(),
                WARNING_COLOR,
                None,
                None,
            ),
            updates::UpdateState::InstallFailed(error) => (
                "更新安装未完成".to_string(),
                error.clone(),
                WARNING_COLOR,
                None,
                None,
            ),
        };
        let (action, enabled, button_label) = update_ui_action(&state, can_install);

        ui.column().w_fill().gap(0).children(|ui| {
            settings_group_heading(ui, "软件更新");
            ui.column()
                .w_fill()
                .gap(0)
                .rounded(12)
                .bg(SURFACE)
                .children(|ui| {
                    ui.row()
                        .w_fill()
                        .px(14)
                        .py(12)
                        .items_center()
                        .gap(12)
                        .children(|ui| {
                            ui.column().w_fill().gap(4).children(|ui| {
                                ui.text("自动检查更新").text_size(15).text_color(TEXT);
                                ui.text(
                                    "启动后 5 秒首检，之后每 24 小时检查一次；只提醒，不自动下载。",
                                )
                                .text_size(13)
                                .text_color(SUBTEXT);
                            });
                            let mut enabled_switch = self.auto_check_update;
                            if ui.switch(&mut enabled_switch, "").changed() {
                                self.auto_check_update = enabled_switch;
                                updates::set_auto_check(enabled_switch);
                                self.save();
                            }
                        });
                    settings_divider(ui);
                    ui.row()
                        .w_fill()
                        .px(14)
                        .py(12)
                        .items_center()
                        .gap(12)
                        .children(|ui| {
                            ui.column().w_fill().gap(4).children(|ui| {
                                ui.text(&headline).text_size(15).text_color(TEXT);
                                ui.text(&subline).text_size(13).text_color(status_color);
                                if let Some(preview) = &notes_preview {
                                    ui.text(preview).text_size(12).text_color(SUBTEXT);
                                }
                                if let Some(error) = &action_error {
                                    ui.text(format!("打开链接失败：{error}"))
                                        .text_size(12)
                                        .text_color(WARNING_COLOR);
                                }
                            });
                            if let Some(percent) = download_percent {
                                ui.column().w(180).gap(6).children(|ui| {
                                    ui.progress(f64::from(percent) / 100.0);
                                    ui.text(format!("{percent}%"))
                                        .text_size(12)
                                        .text_color(ACCENT);
                                });
                            }
                            ui.row().gap(8).items_center().children(|ui| {
                                if ui.with_theme(btn_theme, |ui| {
                                    ui.button("发布页")
                                        .icon(IconName::ArrowUpRight)
                                        .variant(cpui::ButtonVariant::Secondary)
                                        .clicked()
                                }) {
                                    self.open_update_release_page();
                                }
                                if action != UpdateUiAction::None
                                    && ui.with_theme(btn_theme, |ui| {
                                        ui.button(button_label)
                                            .icon(match action {
                                                UpdateUiAction::Install => IconName::Download,
                                                UpdateUiAction::Restart => IconName::ArrowUp,
                                                _ => IconName::ArrowUpRight,
                                            })
                                            .variant(cpui::ButtonVariant::Secondary)
                                            .disabled(!enabled)
                                            .clicked()
                                    })
                                {
                                    self.perform_update_action(action, ui);
                                }
                            });
                        });
                });
        });
    }

    fn open_update_release_page(&mut self) {
        let version = match &self.update_state {
            updates::UpdateState::Found { version, .. } => Some(version.clone()),
            _ => None,
        };
        if let Err(error) = updates::open_release_page(version.as_deref()) {
            self.update_action_error = Some(error);
        }
    }

    fn perform_update_action(&mut self, action: UpdateUiAction, ui: &mut Ui<'_>) {
        match action {
            UpdateUiAction::Check => {
                self.update_action_error = None;
                updates::check();
                self.update_state = updates::state();
                self.open_update_dialog(true);
            }
            UpdateUiAction::Install => {
                self.update_action_error = None;
                updates::install();
                self.update_state = updates::state();
                self.open_update_dialog(true);
            }
            UpdateUiAction::Restart => {
                self.update_action_error = None;
                updates::restart();
                self.save();
                ui.quit();
            }
            UpdateUiAction::OpenPage => self.open_update_release_page(),
            UpdateUiAction::None => {}
        }
    }

    fn open_update_dialog(&mut self, from_settings: bool) {
        self.update_dialog_parent = if from_settings {
            settings_window_id()
        } else {
            cpui::Window::MAIN
        };
        self.show_update_dialog = true;
        self.raise_windows.push(update_dialog_window_id());
    }

    fn skip_update_version(&mut self, version: &str) {
        self.store.state.skipped_update_version = version.to_string();
        self.save();
    }

    fn run_update_dialog_primary(&mut self, action: DialogPrimary, ui: &mut Ui<'_>) {
        match action {
            DialogPrimary::Check => {
                self.update_action_error = None;
                updates::check();
                self.update_state = updates::state();
            }
            DialogPrimary::Install => {
                self.update_action_error = None;
                updates::install();
                self.update_state = updates::state();
            }
            DialogPrimary::OpenPage => self.open_update_release_page(),
            DialogPrimary::Restart => {
                self.update_action_error = None;
                updates::restart();
                self.save();
                ui.quit();
            }
            DialogPrimary::Dismiss => {
                self.close_dialog_tree(update_dialog_window_id());
                ui.close_window();
            }
        }
    }

    /// 软件更新原生窗口（对齐 Winc / Sparkle 更新提示样式：图标 + 标题 + 说明 + 跳过/安装按钮），
    /// 检查中、下载进度、下载完成重启安装均在同一窗口内完成状态流转。
    fn draw_update_dialog_window(&mut self, ui: &mut Ui<'_>) {
        self.poll_updates(ui);
        ui.set_title("软件更新");
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(update_dialog_window_id());
            ui.close_window();
            return;
        }

        let current_version = updates::CURRENT_VERSION;
        let can_install = updates::can_install();
        let view = update_dialog_view(&self.update_state, can_install, current_version);
        let found_version = match &self.update_state {
            updates::UpdateState::Found { version, .. } => Some(version.clone()),
            _ => None,
        };

        let btn_theme = dialog_button_theme(ui.theme());
        let mut close_window = false;
        let mut skip_version: Option<String> = None;
        let mut primary_clicked = false;

        ui.column()
            .w_fill()
            .h_fill()
            .p(22)
            .gap(14)
            .bg(SURFACE)
            .children(|ui| {
                ui.row().w_fill().gap(16).items_center().children(|ui| {
                    ui.column()
                        .w(72)
                        .h(72)
                        .items_center()
                        .justify_center()
                        .children(|ui| {
                            ui.image(&self.logo).size(64, 64).alt("Lumen");
                        });
                    ui.column().w_fill().gap(8).children(|ui| {
                        ui.text(&view.title)
                            .font_semibold()
                            .text_size(17)
                            .text_color(TEXT)
                            .line_clamp(2);
                        ui.text(&view.message)
                            .text_size(13)
                            .text_color(view.message_color)
                            .line_clamp(3);
                    });
                });

                if view.show_spinner {
                    ui.row()
                        .w_fill()
                        .gap(10)
                        .items_center()
                        .pl(88)
                        .children(|ui| {
                            ui.spinner().size(16);
                            ui.text("正在连接更新服务器…")
                                .text_size(12)
                                .text_color(SUBTEXT);
                        });
                }
                if let Some(percent) = view.percent {
                    ui.column().w_fill().gap(6).pl(88).children(|ui| {
                        ui.row().w_fill().items_center().gap(10).children(|ui| {
                            ui.progress(f64::from(percent) / 100.0).w_fill();
                            ui.text(format!("{percent}%"))
                                .text_size(12)
                                .text_color(ACCENT);
                        });
                    });
                }

                if let Some(error) = self.update_action_error.as_deref() {
                    ui.text(format!("打开发布页失败：{error}"))
                        .text_size(12)
                        .text_color(WARNING_COLOR)
                        .line_clamp(2);
                }

                ui.spacer();
                ui.row().w_fill().items_center().gap(10).children(|ui| {
                    if view.show_skip
                        && ui.with_theme(btn_theme, |ui| {
                            ui.button("跳过这个版本")
                                .variant(cpui::ButtonVariant::Secondary)
                                .clicked()
                        })
                        && let Some(version) = &found_version
                    {
                        skip_version = Some(version.clone());
                    }
                    ui.spacer();
                    if let Some(secondary) = view.secondary_label
                        && ui.with_theme(btn_theme, |ui| {
                            ui.button(secondary)
                                .variant(cpui::ButtonVariant::Secondary)
                                .clicked()
                        })
                    {
                        close_window = true;
                    }
                    let icon = match view.primary_action {
                        DialogPrimary::Check => Some(IconName::Refresh),
                        DialogPrimary::Install => Some(IconName::Download),
                        DialogPrimary::OpenPage => Some(IconName::ArrowUpRight),
                        DialogPrimary::Restart => Some(IconName::ArrowUp),
                        DialogPrimary::Dismiss => None,
                    };
                    let clicked = ui.with_theme(btn_theme, |ui| {
                        let el = ui.button(view.primary_label).primary();
                        let el = match icon {
                            Some(icon) => el.icon(icon),
                            None => el,
                        };
                        el.w(if view.primary_label.len() >= 12 {
                            118
                        } else {
                            96
                        })
                        .clicked()
                    });
                    if clicked {
                        primary_clicked = true;
                    }
                });
            });

        if close_window {
            self.close_dialog_tree(update_dialog_window_id());
            ui.close_window();
            return;
        }
        if let Some(version) = skip_version {
            self.skip_update_version(&version);
            self.close_dialog_tree(update_dialog_window_id());
            ui.close_window();
            return;
        }
        if primary_clicked || ui.key_pressed(Key::Enter) {
            self.run_update_dialog_primary(view.primary_action, ui);
        }
    }

    fn current_assets_dir(&self) -> PathBuf {
        self.active_project
            .as_ref()
            .map(|project| project.dir.join("assets"))
            .unwrap_or_else(|| self.store.root.join("assets"))
    }

    fn text_to_image_storage_dir(&self) -> PathBuf {
        resolve_storage_dir(&self.store.state.text_to_image_dir)
    }

    fn image_to_image_storage_dir(&self) -> PathBuf {
        resolve_storage_dir(&self.store.state.image_to_image_dir)
    }

    fn sync_storage_dir_inputs(&mut self) {
        self.text_to_image_dir_input = self
            .text_to_image_storage_dir()
            .to_string_lossy()
            .into_owned();
        self.image_to_image_dir_input = self
            .image_to_image_storage_dir()
            .to_string_lossy()
            .into_owned();
    }

    /// 应用文生图（is_img2img=false）或图生图（is_img2img=true）的保存目录输入；空输入恢复默认下载目录。
    fn apply_storage_dir_input(&mut self, is_img2img: bool, raw: &str) {
        match prepare_storage_dir(raw) {
            Ok(dir) => {
                let default_dir = default_download_dir();
                let canonical_dir = dir.canonicalize().ok();
                let same_as_default = dir == default_dir
                    || (canonical_dir.is_some()
                        && canonical_dir == default_dir.canonicalize().ok());
                let configured = if same_as_default {
                    String::new()
                } else {
                    dir.to_string_lossy().into_owned()
                };
                let label = if is_img2img { "图生图" } else { "文生图" };
                if is_img2img {
                    self.store.state.image_to_image_dir = configured;
                } else {
                    self.store.state.text_to_image_dir = configured;
                }
                self.sync_storage_dir_inputs();
                self.settings_notice = Some(format!(
                    "已更新{label}保存位置：{}",
                    if is_img2img {
                        self.image_to_image_storage_dir()
                    } else {
                        self.text_to_image_storage_dir()
                    }
                    .display()
                ));
                self.save();
            }
            Err(error) => {
                self.settings_notice = Some(error);
            }
        }
    }

    fn open_project_form(&mut self, mode: ProjectFormMode) {
        self.project_form_mode = mode;
        self.project_form_error = None;
        self.project_dir_input.clear();
        if mode == ProjectFormMode::Create {
            let mut candidate = "未命名项目".to_string();
            let mut index = 2;
            while self
                .store
                .state
                .canvas_projects
                .iter()
                .any(|entry| entry.name == candidate)
            {
                candidate = format!("未命名项目 {index}");
                index += 1;
            }
            self.project_name_input = candidate;
        }
        self.show_project_form = true;
        self.raise_windows.push(project_form_window_id());
    }

    fn register_canvas_project(
        &mut self,
        id: &str,
        name: &str,
        dir: &Path,
        updated_at: &str,
        persist: bool,
    ) {
        let dir_string = dir.to_string_lossy().into_owned();
        self.store
            .state
            .canvas_projects
            .retain(|entry| entry.dir != dir_string && (id.is_empty() || entry.id != id));
        self.store.state.canvas_projects.insert(
            0,
            CanvasProjectEntry {
                id: id.to_string(),
                name: name.to_string(),
                dir: dir_string,
                updated_at: updated_at.to_string(),
            },
        );
        if persist {
            self.store.persist();
        }
    }

    fn create_canvas_project(&mut self, name: &str, dir: &Path) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("请输入项目名称".into());
        }
        let canonical =
            fs::canonicalize(dir).map_err(|_| "所选目录不存在或无法访问".to_string())?;
        if !canonical.is_dir() {
            return Err("所选路径不是文件夹".into());
        }
        if canonical.parent().is_none() {
            return Err("不能将磁盘根目录作为项目目录".into());
        }
        if !directory_is_empty(&canonical)? {
            return Err("所选目录不是空目录，请选择没有任何文件的空文件夹".into());
        }
        fs::create_dir_all(canonical.join("assets"))
            .map_err(|error| format!("无法创建项目图片目录：{error}"))?;

        let now = Utc::now().to_rfc3339();
        let id = Uuid::new_v4().to_string();
        let file = CanvasProjectFile {
            format: PROJECT_FORMAT.into(),
            id: id.clone(),
            name: name.to_string(),
            created_at: now.clone(),
            updated_at: now.clone(),
            prompt: String::new(),
            scene: empty_canvas_scene(),
            assets: Vec::new(),
        };
        write_project_file(&canonical, &file)?;
        self.register_canvas_project(&id, name, &canonical, &now, true);
        self.activate_loaded_project(
            ActiveCanvasProject {
                id,
                name: name.to_string(),
                dir: canonical,
                created_at: now,
            },
            file.scene,
            Vec::new(),
        );
        self.show_project_form = false;
        self.project_form_error = None;
        self.save();
        Ok(())
    }

    fn import_or_open_canvas_project(&mut self, dir: &Path) -> Result<(), String> {
        let canonical =
            fs::canonicalize(dir).map_err(|_| "所选目录不存在或无法访问".to_string())?;
        if !canonical.is_dir() {
            return Err("所选路径不是文件夹".into());
        }
        let mut file = read_project_file(&canonical)?;
        if file.name.trim().is_empty() {
            file.name = canonical
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "未命名项目".into());
        }
        let now = Utc::now().to_rfc3339();
        if file.id.is_empty() {
            file.id = Uuid::new_v4().to_string();
        }
        if file.created_at.is_empty() {
            file.created_at = if file.updated_at.is_empty() {
                now.clone()
            } else {
                file.updated_at.clone()
            };
        }
        file.updated_at = now.clone();
        fs::create_dir_all(canonical.join("assets"))
            .map_err(|error| format!("无法访问项目图片目录：{error}"))?;
        write_project_file(&canonical, &file)?;

        let mut resolved_assets = Vec::with_capacity(file.assets.len());
        for entry in &file.assets {
            let entry_path = Path::new(entry);
            if entry_path.is_absolute() {
                resolved_assets.push(entry_path.to_path_buf());
            } else if is_safe_relative_asset(entry) {
                resolved_assets.push(canonical.join(entry));
            } else {
                return Err(format!("项目资源路径不合法：{entry}"));
            }
        }
        self.register_canvas_project(&file.id, &file.name, &canonical, &file.updated_at, true);
        let created_at = file.created_at.clone();
        self.activate_loaded_project(
            ActiveCanvasProject {
                id: file.id,
                name: file.name,
                dir: canonical,
                created_at,
            },
            file.scene,
            resolved_assets,
        );
        self.show_project_form = false;
        self.project_form_error = None;
        self.save();
        Ok(())
    }

    fn activate_loaded_project(
        &mut self,
        project: ActiveCanvasProject,
        mut scene: CanvasScene,
        assets: Vec<PathBuf>,
    ) {
        if self.active_project.is_none() {
            self.global_local_assets = Some(std::mem::take(&mut self.local_assets));
        }
        scene.normalize_selection();
        self.canvas_zoom = scene.zoom.clamp(0.2, 3.0);
        self.canvas_pan = (scene.pan_x, scene.pan_y);
        scene.zoom = self.canvas_zoom;
        scene.pan_x = self.canvas_pan.0;
        scene.pan_y = self.canvas_pan.1;

        self.local_assets = assets;
        self.canvas_scene = scene;
        self.canvas_bitmaps.clear();
        self.canvas_undo.clear();
        self.canvas_redo.clear();
        self.canvas_clipboard.clear();
        self.canvas_drag = None;
        self.canvas_pan_tool = false;
        self.local_redraw_drawing = false;
        self.active_project = Some(project);
        self.page = Page::Canvas;
    }

    fn persist_active_project(&mut self) {
        let Some(active) = self.active_project.clone() else {
            return;
        };
        let assets_dir = active.dir.join("assets");
        let _ = fs::create_dir_all(&assets_dir);
        for path in &mut self.local_assets {
            let inside = path
                .canonicalize()
                .ok()
                .is_some_and(|resolved| resolved.starts_with(&active.dir));
            if inside || !path.is_file() {
                continue;
            }
            let stem = path
                .file_stem()
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_else(|| "image".into());
            let extension = path
                .extension()
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_else(|| "png".into());
            let short_id: String = Uuid::new_v4()
                .simple()
                .to_string()
                .chars()
                .take(8)
                .collect();
            let dest = assets_dir.join(format!("{stem}-{short_id}.{extension}"));
            if fs::copy(&*path, &dest).is_ok() {
                *path = dest;
            }
        }

        self.canvas_scene.zoom = self.canvas_zoom;
        self.canvas_scene.pan_x = self.canvas_pan.0;
        self.canvas_scene.pan_y = self.canvas_pan.1;
        let assets: Vec<String> = self
            .local_assets
            .iter()
            .map(|path| {
                path.strip_prefix(&active.dir)
                    .map(|rel| rel.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| path.to_string_lossy().into_owned())
            })
            .collect();
        let now = Utc::now().to_rfc3339();
        let file = CanvasProjectFile {
            format: PROJECT_FORMAT.into(),
            id: active.id.clone(),
            name: active.name.clone(),
            created_at: active.created_at.clone(),
            updated_at: now.clone(),
            prompt: self.prompt.clone(),
            scene: self.canvas_scene.clone(),
            assets,
        };
        if write_project_file(&active.dir, &file).is_ok() {
            self.register_canvas_project(&active.id, &active.name, &active.dir, &now, true);
        }
    }

    fn project_cover_bitmap(&mut self, path: &Path) -> Option<Bitmap> {
        if let Some((_, bitmap)) = self
            .history_preview_cache
            .iter()
            .find(|(cached, _)| cached == path)
        {
            return Some(bitmap.clone());
        }
        let bitmap = load_bitmap_from_path(path)?;
        self.history_preview_cache
            .push((path.to_path_buf(), bitmap.clone()));
        if self.history_preview_cache.len() > 120 {
            self.history_preview_cache.remove(0);
        }
        Some(bitmap)
    }

    fn refresh_size(&mut self) {
        self.size = dimensions_for_ratio_resolution_custom(
            &self.aspect_ratio,
            &self.custom_ratio_w,
            &self.custom_ratio_h,
            &self.resolution,
        );
    }

    /// 当前选中接口支持的分辨率粒度（未选择接口时展示全部四档）。
    fn current_supported_granularities(&self) -> Vec<String> {
        self.selected_channel_config()
            .map(|channel| channel.supported_granularities())
            .unwrap_or_else(default_channel_granularities)
    }

    /// 保证 `self.resolution` 落在当前接口支持的粒度内，并同步 `self.size`。
    fn normalize_resolution_for_channel(&mut self) -> Vec<String> {
        let supported = self.current_supported_granularities();
        if !supported.iter().any(|value| value == &self.resolution) {
            self.resolution = supported[0].clone();
            self.refresh_size();
            self.save();
        }
        supported
    }

    fn set_aspect_ratio(&mut self, ratio: &str) {
        self.aspect_ratio = ratio.to_string();
        self.refresh_size();
        self.save();
    }

    fn set_resolution(&mut self, resolution: &str) {
        self.resolution = resolution.to_string();
        self.refresh_size();
        self.save();
    }

    fn set_custom_ratio_input(&mut self) {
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

    fn commit_custom_ratio_input(&mut self) {
        self.custom_ratio_w = normalize_custom_ratio_text(&self.custom_ratio_w);
        self.custom_ratio_h = normalize_custom_ratio_text(&self.custom_ratio_h);
        self.aspect_ratio = "custom".into();
        self.refresh_size();
        self.save();
    }

    fn gemini_aspect_ratio_value(&self) -> String {
        if self.aspect_ratio == "custom" {
            custom_ratio_label(&self.custom_ratio_w, &self.custom_ratio_h)
        } else {
            self.aspect_ratio.clone()
        }
    }

    fn set_quantity(&mut self, quantity: &str) {
        self.quantity = quantity.into();
        if quantity != "自定义" {
            self.custom_quantity = quantity.to_string();
        }
        self.save();
    }

    fn set_reference_path(&mut self, source: PathBuf) -> Result<(), String> {
        let assets_dir = self.current_assets_dir();
        let stored_path = if source.starts_with(&assets_dir) {
            source.clone()
        } else {
            fs::create_dir_all(&assets_dir)
                .map_err(|error| format!("无法创建图片目录：{error}"))?;
            let extension = source
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("png");
            let destination = assets_dir.join(format!(
                "reference-{}.{}",
                Uuid::new_v4().simple(),
                extension
            ));
            fs::copy(&source, &destination).map_err(|error| format!("无法复制参考图：{error}"))?;
            destination
        };
        let bitmap = load_bitmap_from_path(&stored_path)
            .ok_or_else(|| "参考图格式不受支持或无法读取".to_string())?;
        let name = source
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("参考图")
            .to_string();
        if let Some(index) = self
            .reference_paths
            .iter()
            .position(|path| path == &stored_path)
        {
            self.reference_bitmaps[index] = bitmap.clone();
            self.reference_names[index] = name.clone();
        } else {
            self.reference_paths.push(stored_path.clone());
            self.reference_names.push(name.clone());
            self.reference_bitmaps.push(bitmap.clone());
        }
        if !self.local_assets.iter().any(|path| path == &stored_path) {
            self.local_assets.push(stored_path.clone());
        }
        Ok(())
    }

    fn set_reference_paths(&mut self, sources: &[PathBuf]) -> Result<(), String> {
        let mut first_error = None;
        for source in sources.iter().take(16) {
            if let Err(error) = self.set_reference_path(source.clone()) {
                first_error.get_or_insert(error);
            }
        }
        if let Some(error) = first_error {
            Err(error)
        } else {
            self.save();
            Ok(())
        }
    }

    fn remove_reference(&mut self, index: usize) {
        if index >= self.reference_paths.len() {
            return;
        }
        self.reference_paths.remove(index);
        if index < self.reference_names.len() {
            self.reference_names.remove(index);
        }
        if index < self.reference_bitmaps.len() {
            self.reference_bitmaps.remove(index);
        }
        self.save();
    }

    fn prompt_mention_query(&self) -> Option<String> {
        let token_start = self
            .prompt
            .rfind(|character: char| character.is_whitespace())
            .map_or(0, |index| index + character_len_at(&self.prompt, index));
        let token = &self.prompt[token_start..];
        let query = token.strip_prefix('@')?;
        (!query.chars().any(char::is_whitespace)).then_some(query.to_string())
    }

    fn insert_reference_mention(&mut self, index: usize) {
        let Some(name) = self.reference_names.get(index).cloned() else {
            return;
        };
        let token_start = self
            .prompt
            .rfind(|character: char| character.is_whitespace())
            .map_or(0, |index| index + character_len_at(&self.prompt, index));
        let mention = format!("@{} ", name.trim_end_matches(['.', '。']));
        if self.prompt[token_start..].starts_with('@') {
            self.prompt.replace_range(token_start.., &mention);
        } else if !self.prompt.is_empty()
            && !self.prompt.chars().last().is_some_and(char::is_whitespace)
        {
            self.prompt.push(' ');
            self.prompt.push_str(&mention);
        } else {
            self.prompt.push_str(&mention);
        }
        self.save();
    }

    fn refresh_canvas_bitmap_cache(&mut self) {
        for node in &self.canvas_scene.nodes {
            let index = node.asset_index;
            if let Some(path) = self.local_assets.get(index) {
                self.canvas_bitmaps
                    .entry(index)
                    .or_insert_with(|| load_bitmap_from_path(path));
            }
        }
    }

    fn selected_canvas_asset_path(&self) -> Option<PathBuf> {
        let node = self.canvas_scene.primary()?;
        self.local_assets.get(node.asset_index).cloned()
    }

    fn commit_canvas_change(&mut self, before: CanvasScene) {
        if before == self.canvas_scene {
            return;
        }
        self.canvas_undo.push(before);
        if self.canvas_undo.len() > 100 {
            self.canvas_undo.remove(0);
        }
        self.canvas_redo.clear();
        self.sync_canvas_scene();
    }

    fn undo_canvas(&mut self) {
        let Some(previous) = self.canvas_undo.pop() else {
            return;
        };
        let current = self.canvas_scene.clone();
        self.canvas_redo.push(current);
        self.canvas_scene = previous;
        self.canvas_scene.normalize_selection();
        self.canvas_zoom = self.canvas_scene.zoom;
        self.canvas_pan = (self.canvas_scene.pan_x, self.canvas_scene.pan_y);
        self.sync_canvas_scene();
    }

    fn redo_canvas(&mut self) {
        let Some(next) = self.canvas_redo.pop() else {
            return;
        };
        let current = self.canvas_scene.clone();
        self.canvas_undo.push(current);
        self.canvas_scene = next;
        self.canvas_scene.normalize_selection();
        self.canvas_zoom = self.canvas_scene.zoom;
        self.canvas_pan = (self.canvas_scene.pan_x, self.canvas_scene.pan_y);
        self.sync_canvas_scene();
    }

    fn canvas_bitmap(&self, node: &CanvasNode) -> Option<&Bitmap> {
        self.canvas_bitmaps.get(&node.asset_index)?.as_ref()
    }

    // 旧项目记录的是卡片外框。显示、点选、框选和适配都按其中图片的实际比例计算。
    fn canvas_node_bounds(&self, node: &CanvasNode) -> Rect {
        let (w, h) = if node.collapsed {
            (node.width, 40.0)
        } else if let Some(bitmap) = self.canvas_bitmap(node) {
            fit_image_size(bitmap, node.width, node.height)
        } else {
            (node.width, node.height)
        };
        Rect::new(node.x, node.y, w, h)
    }

    fn canvas_node_rect(&self, view: CanvasPoint, node: &CanvasNode) -> Rect {
        let r = self.canvas_node_bounds(node);
        Rect::new(
            view.0 * 0.5 + self.canvas_pan.0 + r.x * self.canvas_zoom,
            view.1 * 0.5 + self.canvas_pan.1 + r.y * self.canvas_zoom,
            r.w * self.canvas_zoom,
            r.h * self.canvas_zoom,
        )
    }

    fn canvas_hit(&self, view: CanvasPoint, point: CanvasPoint) -> Option<&CanvasNode> {
        self.canvas_scene
            .nodes
            .iter()
            .rev()
            .find(|node| self.canvas_node_rect(view, node).contains(point.0, point.1))
    }

    fn canvas_selection_rect(&self, view: CanvasPoint) -> Option<Rect> {
        self.canvas_scene
            .selection()
            .map(|node| self.canvas_node_rect(view, node))
            .reduce(canvas_union)
    }

    fn canvas_resize_handle(&self, view: CanvasPoint) -> Option<CanvasPoint> {
        let node = self.canvas_scene.primary()?;
        if node.collapsed || self.canvas_scene.selected_ids.len() != 1 {
            return None;
        }
        let rect = self.canvas_node_rect(view, node);
        Some((rect.right(), rect.bottom()))
    }

    fn draw_topbar(&mut self, ui: &mut Ui<'_>) {
        let base_theme = ui.theme();
        ui.column().w_fill().gap(0).bg(SURFACE).children(|ui| {
            ui.row()
                .w_fill()
                .h(70)
                .px(28)
                .gap(16)
                .items_center()
                .bg(SURFACE)
                .children(|ui| {
                    ui.row().gap(10).items_center().children(|ui| {
                        ui.image(&self.logo).size(30, 30).alt("Lumen");
                        ui.text("LUMEN")
                            .text_size(16)
                            .font_semibold()
                            .text_color(TEXT);
                    });
                    ui.column().w(1).h(32).bg(BORDER).children(|_| {});
                    ui.row().gap(10).items_center().children(|ui| {
                        for (page, icon) in [
                            (Page::Studio, IconName::Sparkle),
                            (Page::Canvas, IconName::Move),
                            (Page::History, IconName::Clock),
                            (Page::Prompts, IconName::Bookmark),
                        ] {
                            let active = if page == Page::Canvas {
                                matches!(self.page, Page::Projects | Page::Canvas)
                            } else {
                                self.page == page
                            };
                            let label = page.title();
                            let mut nav_theme = base_theme;
                            nav_theme.radius = 9.0;
                            nav_theme.control_height = 40.0;
                            nav_theme.spacing = 8.0;
                            nav_theme.font_size = 14.0;
                            let clicked = if active {
                                nav_theme.secondary = ACCENT_DARK;
                                nav_theme.secondary_foreground = TEXT;
                                ui.with_theme(nav_theme, |ui| {
                                    ui.button(label)
                                        .variant(cpui::ButtonVariant::Secondary)
                                        .icon(icon)
                                        .clicked()
                                })
                            } else {
                                nav_theme.muted = PANEL;
                                nav_theme.foreground = SUBTEXT;
                                ui.with_theme(nav_theme, |ui| {
                                    ui.button(label).ghost().icon(icon).clicked()
                                })
                            };
                            if clicked {
                                self.persist_active_project();
                                self.page = if page == Page::Canvas {
                                    Page::Projects
                                } else {
                                    page
                                };
                            }
                        }
                    });
                    ui.spacer();
                    let update_hint = topbar_update_hint(
                        &self.update_state,
                        &self.store.state.skipped_update_version,
                    );
                    if let Some(label) = update_hint {
                        let mut update_theme = base_theme;
                        update_theme.secondary = ACCENT_DARK;
                        update_theme.secondary_foreground = ACCENT;
                        if ui.with_theme(update_theme, |ui| {
                            ui.button(label)
                                .icon(IconName::Download)
                                .variant(cpui::ButtonVariant::Secondary)
                                .tooltip("打开软件更新窗口")
                                .clicked()
                        }) {
                            self.open_update_dialog(false);
                        }
                    }
                    let mut settings_theme = base_theme;
                    settings_theme.surface = PANEL;
                    settings_theme.muted = MUTED;
                    settings_theme.foreground = SUBTEXT;
                    settings_theme.border_strong = BORDER;
                    settings_theme.radius = 8.0;
                    settings_theme.control_height = 38.0;
                    settings_theme.spacing = 8.0;
                    if ui.with_theme(settings_theme, |ui| {
                        ui.button("设置")
                            .icon(IconName::Gear)
                            .icon_only()
                            .outline()
                            .tooltip("设置")
                            .clicked()
                    }) {
                        self.open_settings_window(ui);
                    }
                });
            ui.separator();
        });
    }

    fn init_studio_batch(&mut self) {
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

    fn put_paths_on_canvas(&mut self, paths: &[PathBuf], title: &str) {
        if paths.is_empty() {
            self.generated_notice = Some("没有可放入画布的图片".into());
            return;
        }
        let mut items = Vec::new();
        for (i, path) in paths.iter().take(16).enumerate() {
            let index = self
                .local_assets
                .iter()
                .position(|item| item == path)
                .unwrap_or_else(|| {
                    self.local_assets.push(path.clone());
                    self.local_assets.len() - 1
                });
            items.push((index, format!("{} · {:02}", short_label(title, 18), i + 1)));
        }
        self.save();
        self.page = Page::Canvas;
        self.add_canvas_batch(items);
    }

    // 同一批图片一起排版、选中和撤销。新批次放在已有图片右侧，避免互相遮挡。
    fn add_canvas_batch(&mut self, items: Vec<(usize, String)>) {
        if items.is_empty() {
            return;
        }
        let before = self.canvas_scene.clone();
        let group = (items.len() > 1).then(|| format!("batch-{}", Uuid::new_v4().simple()));
        let columns = (items.len() as f32).sqrt().ceil() as usize;
        let rows = items.len().div_ceil(columns);
        let x = self
            .canvas_scene
            .nodes
            .iter()
            .map(|node| node.x + node.width + 48.0)
            .reduce(f32::max)
            .unwrap_or(-170.0);
        let y = -(rows as f32 * 380.0 - 60.0) * 0.5;
        let mut ids = Vec::new();
        for (i, (asset_index, title)) in items.into_iter().enumerate() {
            let id = Uuid::new_v4().to_string();
            self.canvas_scene.nodes.push(CanvasNode {
                id: id.clone(),
                title,
                kind: "result".into(),
                x: x + (i % columns) as f32 * 388.0,
                y: y + (i / columns) as f32 * 380.0,
                width: 340.0,
                height: 320.0,
                asset_index,
                group_id: group.clone(),
                collapsed: false,
            });
            ids.push(id);
        }
        self.canvas_scene.set_selection_ids(ids);
        self.refresh_canvas_bitmap_cache();
        if let Some(bounds) = self
            .canvas_scene
            .selection()
            .map(|node| self.canvas_node_bounds(node))
            .reduce(canvas_union)
        {
            self.canvas_pan = (
                -(bounds.x + bounds.w * 0.5) * self.canvas_zoom,
                -(bounds.y + bounds.h * 0.5) * self.canvas_zoom,
            );
        }
        self.canvas_pan_tool = false;
        self.commit_canvas_change(before);
    }

    /// 把指定图片加入参考图列表并切换到图生图模式，便于在工作台继续微调。
    fn use_image_as_reference(&mut self, path: &Path) {
        match self.set_reference_paths(&[path.to_path_buf()]) {
            Ok(()) => {
                self.generation_mode = 1;
                self.generation_status =
                    Some("已将选中图片加入参考图，可在图生图模式下继续微调".into());
                self.save();
            }
            Err(error) => {
                self.generation_status = Some(format!("添加参考图失败：{error}"));
            }
        }
    }

    /// 围绕画布内某个局部坐标点缩放（保持该点下的画布内容不动）。
    fn zoom_canvas_about(&mut self, local_point: (f32, f32), view_size: (f32, f32), factor: f32) {
        let old_zoom = self.canvas_zoom;
        let new_zoom = (old_zoom * factor).clamp(0.4, 2.0);
        if (new_zoom - old_zoom).abs() < f32::EPSILON {
            return;
        }
        let center_x = view_size.0 / 2.0;
        let center_y = view_size.1 / 2.0;
        let world_x = (local_point.0 - center_x - self.canvas_pan.0) / old_zoom;
        let world_y = (local_point.1 - center_y - self.canvas_pan.1) / old_zoom;
        self.canvas_pan = (
            local_point.0 - center_x - world_x * new_zoom,
            local_point.1 - center_y - world_y * new_zoom,
        );
        self.canvas_zoom = new_zoom;
        self.sync_canvas_scene();
    }

    fn fit_canvas_view(&mut self, view: CanvasPoint) {
        if let Some(bounds) = self
            .canvas_scene
            .nodes
            .iter()
            .map(|node| self.canvas_node_bounds(node))
            .reduce(canvas_union)
        {
            // 为顶端视图工具、选中工具和底部工具留出空间。
            let available = (view.0 - 96.0, view.1 - CANVAS_FIT_TOP - CANVAS_FIT_BOTTOM);
            let zoom = (available.0 / bounds.w.max(1.0))
                .min(available.1 / bounds.h.max(1.0))
                .clamp(0.4, 2.0);
            self.canvas_zoom = zoom;
            self.canvas_pan = (
                -(bounds.x + bounds.w * 0.5) * zoom,
                (CANVAS_FIT_TOP - CANVAS_FIT_BOTTOM) * 0.5 - (bounds.y + bounds.h * 0.5) * zoom,
            );
        } else {
            self.canvas_zoom = 1.0;
            self.canvas_pan = (0.0, 0.0);
        }
        self.sync_canvas_scene();
    }

    fn draw_studio(&mut self, ui: &mut Ui<'_>) {
        let btn_theme = page_button_theme(ui.theme());
        let mut compare_theme = btn_theme;
        compare_theme.secondary = ACCENT_DARK;
        compare_theme.secondary_foreground = ACCENT;

        let paths = self.studio_paths.clone();
        let bitmaps = self.studio_bitmaps.clone();
        let has_results = !bitmaps.is_empty() && !paths.is_empty();
        let count = bitmaps.len().min(paths.len());
        let selected_idx = self.selected.min(count.saturating_sub(1));
        let mode_label = if self.generation_mode == 0 {
            "文生图"
        } else {
            "图生图"
        };
        let batch_title = if has_results {
            let title_base = short_label(self.prompt.trim(), 26);
            if title_base.is_empty() {
                "未命名批次".to_string()
            } else {
                title_base
            }
        } else {
            "还没有生成结果".to_string()
        };
        let subtitle = if has_results {
            format!(
                "{} · {} · {} · 共 {} 张",
                self.model,
                mode_label,
                size_display_text(&self.size),
                count
            )
        } else {
            "在左侧输入提示词并点击生成，结果会自动保存在这里".to_string()
        };
        let busy = self.generation_busy;
        let compare_mode = self.studio_compare;
        let status_note = self.generation_status.clone();
        let model_name = self.model.clone();
        let size_label = size_display_text(&self.size);

        let mut choose_idx: Option<usize> = None;
        let mut preview_idx: Option<usize> = None;
        let mut ref_idx: Option<usize> = None;
        let mut compare_toggled = false;
        let mut add_selected_to_canvas = false;
        let mut add_all_to_canvas = false;

        ui.row().w_fill().h_fill().gap(0).children(|ui| {
            self.draw_parameter_panel(ui);
            ui.column().w_fill().h_fill().gap(0).children(|ui| {
                ui.column()
                    .w_fill()
                    .px(24)
                    .pt(20)
                    .pb(14)
                    .gap(12)
                    .children(|ui| {
                        ui.row().w_fill().items_center().gap(12).children(|ui| {
                            ui.column().w_fill().gap(4).children(|ui| {
                                ui.text(&batch_title)
                                    .font_semibold()
                                    .text_size(21)
                                    .text_color(TEXT)
                                    .line_clamp(1)
                                    .w_fill();
                                ui.text(&subtitle)
                                    .text_size(12)
                                    .text_color(SUBTEXT)
                                    .line_clamp(1)
                                    .w_fill();
                            });
                            if has_results {
                                if ui.with_theme(btn_theme, |ui| {
                                    ui.button("查看原图")
                                        .icon(IconName::Eye)
                                        .variant(cpui::ButtonVariant::Secondary)
                                        .small()
                                        .clicked()
                                }) {
                                    preview_idx = Some(selected_idx);
                                }
                                let label = if compare_mode {
                                    "返回网格"
                                } else {
                                    "四图对比"
                                };
                                let clicked = ui.with_theme(
                                    if compare_mode {
                                        compare_theme
                                    } else {
                                        btn_theme
                                    },
                                    |ui| {
                                        ui.button(label)
                                            .icon(IconName::Table)
                                            .variant(cpui::ButtonVariant::Secondary)
                                            .small()
                                            .clicked()
                                    },
                                );
                                if clicked {
                                    compare_toggled = true;
                                }
                            }
                        });

                        if busy || status_note.is_some() {
                            let (text, color) = match status_note {
                                Some(note) => {
                                    let c = if busy {
                                        ACCENT
                                    } else if note.contains("失败") || note.contains("没有返回")
                                    {
                                        WARNING_COLOR
                                    } else {
                                        GREEN
                                    };
                                    (note, c)
                                }
                                None => ("正在生成中…".to_string(), ACCENT),
                            };
                            ui.row()
                                .w_fill()
                                .px(12)
                                .py(8)
                                .rounded(8)
                                .bg(PANEL)
                                .border(1, color.alpha(0.35))
                                .items_center()
                                .children(|ui| {
                                    ui.text(text).text_size(12).text_color(color).line_clamp(1);
                                });
                        }
                    });

                let max_cols = count.clamp(1, 4);
                let win_w = ui.window_size().0;
                let flow_content_w = (win_w - 360.0 - 48.0 - 20.0).max(240.0);
                let flow_img_max_w = (flow_content_w - 28.0).max(160.0);
                let col_w =
                    (flow_content_w - (max_cols.saturating_sub(1)) as f32 * 14.0) / max_cols as f32;
                let img_box_w = (col_w - 22.0).max(120.0);

                if has_results {
                    if compare_mode {
                        let img_h: f32 = 210.0;
                        ui.scroll().w_fill().h_fill().px(24).pb(16).children(|ui| {
                            ui.grid_cols(max_cols as u32)
                                .w_fill()
                                .gap(14)
                                .children(|ui| {
                                    for (idx, image) in bitmaps.iter().take(count).enumerate() {
                                        let tag = if idx < 10 {
                                            ((b'A' + idx as u8) as char).to_string()
                                        } else {
                                            (idx + 1).to_string()
                                        };
                                        let (dw, dh) = fit_image_size(image, img_box_w, img_h);
                                        let action = draw_studio_card(
                                            ui,
                                            image,
                                            StudioCardSpec {
                                                tag,
                                                selected: idx == selected_idx,
                                                image_w: dw,
                                                image_h: dh,
                                                card_width: Sizing::FILL,
                                                btn_theme,
                                            },
                                        );
                                        if action.preview {
                                            preview_idx = Some(idx);
                                        }
                                        if action.reference {
                                            ref_idx = Some(idx);
                                        }
                                        if action.clicked {
                                            choose_idx = Some(idx);
                                        }
                                    }
                                });
                        });
                    } else {
                        ui.scroll().w_fill().h_fill().px(24).pb(16).children(|ui| {
                            ui.flow()
                                .w_fill()
                                .items_start()
                                .gap_x(14)
                                .gap_y(16)
                                .children(|ui| {
                                    for (idx, image) in bitmaps.iter().take(count).enumerate() {
                                        let tag = if idx < 10 {
                                            ((b'A' + idx as u8) as char).to_string()
                                        } else {
                                            (idx + 1).to_string()
                                        };
                                        let (dw, dh) =
                                            studio_flow_image_size(image, 260.0, flow_img_max_w);
                                        let action = draw_studio_card(
                                            ui,
                                            image,
                                            StudioCardSpec {
                                                tag,
                                                selected: idx == selected_idx,
                                                image_w: dw,
                                                image_h: dh,
                                                card_width: Sizing::Fixed(dw + 28.0),
                                                btn_theme,
                                            },
                                        );
                                        if action.preview {
                                            preview_idx = Some(idx);
                                        }
                                        if action.reference {
                                            ref_idx = Some(idx);
                                        }
                                        if action.clicked {
                                            choose_idx = Some(idx);
                                        }
                                    }
                                });
                        });
                    }
                } else {
                    ui.column().w_fill().h_fill().px(24).pb(16).children(|ui| {
                        ui.column()
                            .w_fill()
                            .h_fill()
                            .gap(10)
                            .rounded(12)
                            .bg(SURFACE)
                            .border(1, BORDER)
                            .items_center()
                            .justify_center()
                            .children(|ui| {
                                ui.icon(IconName::Image).size(36).text_color(SUBTEXT);
                                ui.text("还没有生成结果")
                                    .font_semibold()
                                    .text_size(16)
                                    .text_color(TEXT);
                                ui.text("在左侧输入提示词并点击生成，结果会自动保存在这里")
                                    .text_size(13)
                                    .text_color(SUBTEXT);
                            });
                    });
                }

                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                if has_results {
                    ui.column().w_fill().px(24).py(14).children(|ui| {
                        ui.row().w_fill().items_center().gap(12).children(|ui| {
                            let tag = if selected_idx < 10 {
                                ((b'A' + selected_idx as u8) as char).to_string()
                            } else {
                                (selected_idx + 1).to_string()
                            };
                            ui.text(format!("已选 {tag} · {model_name} · {size_label}"))
                                .text_size(13)
                                .text_color(SUBTEXT)
                                .line_clamp(1)
                                .w_fill();
                            if count > 1
                                && ui.with_theme(btn_theme, |ui| {
                                    ui.button("全部入画布")
                                        .variant(cpui::ButtonVariant::Secondary)
                                        .clicked()
                                })
                            {
                                add_all_to_canvas = true;
                            }
                            if ui.with_theme(btn_theme, |ui| {
                                ui.button("作参考图")
                                    .icon(IconName::Image)
                                    .variant(cpui::ButtonVariant::Secondary)
                                    .clicked()
                            }) {
                                ref_idx = Some(selected_idx);
                            }
                            if ui.with_theme(btn_theme, |ui| {
                                ui.button("放入画布")
                                    .icon(IconName::PanelRight)
                                    .primary()
                                    .clicked()
                            }) {
                                add_selected_to_canvas = true;
                            }
                        });
                    });
                }
            });
        });

        if let Some(idx) = choose_idx {
            self.selected = idx.min(count.saturating_sub(1));
        }
        if compare_toggled {
            self.studio_compare = !self.studio_compare;
        }
        if let Some((idx, image)) = preview_idx.and_then(|i| bitmaps.get(i).map(|img| (i, img))) {
            let tag = if idx < 10 {
                ((b'A' + idx as u8) as char).to_string()
            } else {
                (idx + 1).to_string()
            };
            self.preview_item = Some((image.clone(), format!("{batch_title} · 变体 {tag}")));
            self.raise_windows.push(preview_window_id());
        }
        if let Some(idx) = ref_idx {
            self.selected = idx;
            if let Some(path) = paths.get(idx) {
                self.use_image_as_reference(path);
            }
        }
        if add_selected_to_canvas {
            let idx = self.selected.min(count.saturating_sub(1));
            if let Some(path) = paths.get(idx) {
                self.put_paths_on_canvas(std::slice::from_ref(path), &batch_title);
            }
        }
        if add_all_to_canvas {
            let end = count.min(paths.len());
            self.put_paths_on_canvas(&paths[..end], &batch_title);
        }
    }

    fn draw_parameter_panel(&mut self, ui: &mut Ui<'_>) {
        self.normalize_model_for_channel();
        let supported_res = self.normalize_resolution_for_channel();
        let reference_names = self.reference_names.clone();
        let reference_bitmaps = self.reference_bitmaps.clone();
        let mention_query = self.prompt_mention_query();

        let base_theme = ui.theme();
        let mut control_theme = page_input_theme(base_theme);
        control_theme.surface = Color::hex(0x24252E);
        control_theme.border = Color::hex(0x2C2D38);
        control_theme.font_size = 13.0;
        control_theme.font_size_sm = 13.0;
        control_theme.control_height = 32.0;
        control_theme.control_height_sm = 32.0;
        let mut textarea_theme = control_theme;
        textarea_theme.surface = Color::hex(0x202129);
        textarea_theme.radius = 10.0;

        let mut ghost_theme = base_theme;
        ghost_theme.foreground = SUBTEXT;
        ghost_theme.muted = MUTED;
        ghost_theme.font_size = 12.0;
        ghost_theme.font_size_sm = 12.0;

        let shortcut_text = if cfg!(target_os = "macos") {
            "⌘↵ 生成"
        } else {
            "Ctrl+↵ 生成"
        };
        let quantity = self.quantity_count();
        let busy = self.generation_busy;
        let has_channel = !self.store.state.channels.is_empty();
        let size_px_text = size_display_text(&self.size);
        let model_choices: Vec<(String, String)> = self
            .selected_channel_config()
            .map(|channel| {
                channel
                    .available_models()
                    .into_iter()
                    .map(|model| (model.clone(), model))
                    .collect()
            })
            .unwrap_or_default();
        let model_hint = if model_choices.len() > 1 {
            format!("{} 个可选", model_choices.len())
        } else {
            String::new()
        };
        let channel_choices = self
            .store
            .state
            .channels
            .iter()
            .map(|channel| (channel.name.clone(), channel.name.clone()))
            .collect::<Vec<_>>();
        let mut channel_value = self.channel.clone();
        let mut model_value = self.model.clone();
        let resolution_now = self.resolution.clone();
        let quantity_now = self.quantity.clone();
        let more_summary = format!(
            "{} · {}",
            quality_short_label(&self.quality),
            self.output_format.to_uppercase()
        );
        let more_open = self.more_settings_open;
        let generation_mode = self.generation_mode;
        let quality_now = self.quality.clone();
        let format_now = self.output_format.clone();
        let aspect_now = self.aspect_ratio.clone();
        let ratio_hint_text = match aspect_now.as_str() {
            "custom" => format!(
                "自定义比例 {}",
                custom_ratio_label(&self.custom_ratio_w, &self.custom_ratio_h)
            ),
            "auto" => "跟随提示词或参考图".to_string(),
            other => format!("当前比例 {other}"),
        };
        let custom_qty_visible = self.quantity == "自定义";

        let gen_label = if busy {
            "正在生成…".to_string()
        } else {
            format!("生成 {quantity} 张图片")
        };
        let generate_shortcut = ui.shortcut_pressed(Shortcut::command(Key::Enter))
            && !self.show_template
            && !self.show_prompt_editor
            && !self.show_project_form;

        let mut mode_changed = false;
        let mut aspect_action: Option<String> = None;
        let mut resolution_action: Option<String> = None;
        let mut quantity_action: Option<String> = None;
        let mut quality_action: Option<String> = None;
        let mut format_action: Option<String> = None;
        let mut mention_insert: Option<usize> = None;
        let mut remove_reference: Option<usize> = None;
        let mut channel_changed = false;
        let mut model_changed = false;
        let mut clear_prompt = false;
        let mut open_template_dialog = false;
        let mut open_interface_settings = false;
        let mut open_file_dialog = false;
        let mut more_toggled = false;
        let mut custom_ratio_changed = false;
        let mut custom_ratio_submitted = false;
        let mut custom_quantity_changed = false;
        let mut prompt_changed = false;
        let mut generate_clicked = false;

        ui.column()
            .w(360)
            .h(Sizing::FILL)
            .gap(0)
            .bg(SURFACE)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .h(56)
                    .px(18)
                    .items_center()
                    .children(|ui| {
                        ui.text("生成参数")
                            .font_semibold()
                            .text_size(16)
                            .text_color(TEXT);
                        ui.spacer();
                        ui.text("● 已保存").text_size(11).text_color(GREEN);
                    });
                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);

                ui.scroll()
                    .w_fill()
                    .h_fill()
                    .px(18)
                    .pt(16)
                    .pb(20)
                    .gap(20)
                    .children(|ui| {
                        let seg_changed = ui
                            .segmented(&mut self.generation_mode)
                            .w_fill()
                            .children(|group| {
                                group.item(0, "文生图");
                                group.item(1, "图生图");
                            });
                        if seg_changed {
                            mode_changed = true;
                        }

                        // 参考图（图生图）
                        if generation_mode == 1 {
                            ui.column().w_fill().gap(8).children(|ui| {
                                ui.row().w_fill().items_center().children(|ui| {
                                    ui.text("参考图").text_size(12).text_color(SUBTEXT);
                                    ui.spacer();
                                    if ui.with_theme(ghost_theme, |ui| {
                                        ui.button("添加图片")
                                            .icon(IconName::Plus)
                                            .ghost()
                                            .small()
                                            .clicked()
                                    }) {
                                        open_file_dialog = true;
                                    }
                                    ui.text(format!("{}/16", reference_names.len()))
                                        .text_size(11)
                                        .text_color(SUBTEXT.alpha(0.7))
                                        .ml(6);
                                });
                                if reference_names.is_empty() {
                                    ui.row()
                                        .w_fill()
                                        .px(12)
                                        .py(12)
                                        .rounded(8)
                                        .bg(Color::hex(0x202129))
                                        .items_center()
                                        .children(|ui| {
                                            ui.text("添加参考图后可在提示词中 @ 引用")
                                                .text_size(12)
                                                .text_color(SUBTEXT.alpha(0.85));
                                        });
                                } else {
                                    ui.column().w_fill().gap(6).children(|ui| {
                                        for (index, name) in reference_names.iter().enumerate() {
                                            ui.row()
                                                .w_fill()
                                                .gap(8)
                                                .items_center()
                                                .p(6)
                                                .rounded(8)
                                                .bg(Color::hex(0x202129))
                                                .children(|ui| {
                                                    if let Some(bitmap) =
                                                        reference_bitmaps.get(index)
                                                    {
                                                        ui.image(bitmap).size(38, 38);
                                                    }
                                                    ui.text(name.as_str())
                                                        .text_size(12)
                                                        .text_color(TEXT)
                                                        .line_clamp(1)
                                                        .w_fill();
                                                    if ui.with_theme(ghost_theme, |ui| {
                                                        ui.button("@")
                                                            .ghost()
                                                            .small()
                                                            .tooltip("引用到提示词")
                                                            .clicked()
                                                    }) {
                                                        mention_insert = Some(index);
                                                    }
                                                    if ui.with_theme(ghost_theme, |ui| {
                                                        ui.button("移除")
                                                            .icon(IconName::Close)
                                                            .icon_only()
                                                            .ghost()
                                                            .small()
                                                            .tooltip("移除参考图")
                                                            .clicked()
                                                    }) {
                                                        remove_reference = Some(index);
                                                    }
                                                });
                                        }
                                    });
                                }
                            });
                        }

                        // 提示词
                        ui.column().w_fill().gap(8).children(|ui| {
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text("提示词").text_size(12).text_color(SUBTEXT);
                                ui.spacer();
                                if ui.with_theme(ghost_theme, |ui| {
                                    ui.button("模板")
                                        .icon(IconName::Bookmark)
                                        .ghost()
                                        .small()
                                        .clicked()
                                }) {
                                    open_template_dialog = true;
                                }
                                if ui.with_theme(ghost_theme, |ui| {
                                    ui.button("清空")
                                        .icon(IconName::Trash)
                                        .icon_only()
                                        .ghost()
                                        .small()
                                        .tooltip("清空提示词")
                                        .clicked()
                                }) {
                                    clear_prompt = true;
                                }
                            });
                            if ui.with_theme(textarea_theme, |ui| {
                                ui.textarea(&mut self.prompt)
                                    .multiline(5)
                                    .w_fill()
                                    .changed()
                            }) {
                                prompt_changed = true;
                            }
                            if generation_mode == 1 {
                                ui.row().w_fill().justify_end().children(|ui| {
                                    ui.text("输入 @ 引用参考图")
                                        .text_size(11)
                                        .text_color(SUBTEXT.alpha(0.7));
                                });
                            }
                            if generation_mode == 1
                                && let Some(query) = &mention_query
                            {
                                let query = query.to_lowercase();
                                ui.column()
                                    .w_fill()
                                    .gap(2)
                                    .p(6)
                                    .rounded(8)
                                    .bg(Color::hex(0x24252E))
                                    .border(1, Color::hex(0x343542))
                                    .children(|ui| {
                                        for (index, name) in reference_names.iter().enumerate() {
                                            if !query.is_empty()
                                                && !name.to_lowercase().contains(query.as_str())
                                            {
                                                continue;
                                            }
                                            if ui.with_theme(ghost_theme, |ui| {
                                                ui.button(format!("@{name}"))
                                                    .small()
                                                    .ghost()
                                                    .w_fill()
                                                    .clicked()
                                            }) {
                                                mention_insert = Some(index);
                                            }
                                        }
                                    });
                            }
                        });

                        // 接口与模型（合并为一组，消除重复的黄色告警）
                        ui.column().w_fill().gap(8).children(|ui| {
                            param_label_row(ui, "生图接口", "");
                            if channel_choices.is_empty() {
                                ui.row()
                                    .w_fill()
                                    .px(10)
                                    .py(6)
                                    .rounded(8)
                                    .bg(Color::hex(0x24252E))
                                    .items_center()
                                    .gap(8)
                                    .children(|ui| {
                                        ui.icon(IconName::Server).size(14).text_color(SUBTEXT);
                                        ui.text("尚未添加接口")
                                            .text_size(12)
                                            .text_color(SUBTEXT)
                                            .w_fill();
                                        if ui.with_theme(ghost_theme, |ui| {
                                            ui.button("去添加").ghost().small().clicked()
                                        }) {
                                            open_interface_settings = true;
                                        }
                                    });
                            } else {
                                if !channel_choices
                                    .iter()
                                    .any(|(name, _)| name == &channel_value)
                                {
                                    channel_value = channel_choices[0].0.clone();
                                    channel_changed = true;
                                }
                                if ui.with_theme(control_theme, |ui| {
                                    ui.select(&mut channel_value, &channel_choices)
                                        .aria_label("选择生图接口")
                                        .w_fill()
                                        .changed()
                                }) {
                                    channel_changed = true;
                                }
                                param_label_row(ui, "模型", &model_hint);
                                let mut shown_model_choices = model_choices.clone();
                                if !model_value.is_empty()
                                    && !shown_model_choices
                                        .iter()
                                        .any(|(value, _)| value == &model_value)
                                {
                                    shown_model_choices
                                        .push((model_value.clone(), model_value.clone()));
                                }
                                if shown_model_choices.is_empty() {
                                    ui.text("请先在设置中为该接口添加模型")
                                        .text_size(12)
                                        .text_color(SUBTEXT);
                                } else if ui.with_theme(control_theme, |ui| {
                                    ui.select(&mut model_value, &shown_model_choices)
                                        .aria_label("选择生图模型")
                                        .w_fill()
                                        .changed()
                                }) {
                                    model_changed = true;
                                }
                            }
                        });

                        // 画面比例：按比例绘制的形状图标卡片 + 自定义比例（W : H）/ 自动比例
                        ui.column().w_fill().gap(8).children(|ui| {
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text("画面比例")
                                    .text_size(13)
                                    .font_semibold()
                                    .text_color(TEXT);
                                ui.spacer();
                                ui.text(&ratio_hint_text)
                                    .text_size(12)
                                    .text_color(SUBTEXT)
                                    .line_clamp(1);
                            });
                            ui.grid_cols(4).w_fill().gap(7).children(|ui| {
                                for ratio in RATIO_PRESETS {
                                    if let Some((rw, rh)) = ratio_icon_dims(ratio)
                                        && ratio_card(
                                            ui,
                                            ratio,
                                            ratio,
                                            RatioTileIcon::Shape(rw, rh),
                                            aspect_now == ratio,
                                            38.0,
                                            12.0,
                                        )
                                    {
                                        aspect_action = Some(ratio.into());
                                    }
                                }
                                if ratio_card(
                                    ui,
                                    "自定义",
                                    "自定义",
                                    RatioTileIcon::Dashed,
                                    aspect_now == "custom",
                                    38.0,
                                    12.0,
                                ) {
                                    aspect_action = Some("custom".into());
                                }
                                if aspect_now == "custom" {
                                    // 第 3 列宽比例输入、第 4 列「: + 高比例」输入，下一行自动换行放「自动」
                                    let w_response = ui.with_theme(control_theme, |ui| {
                                        ui.text_input(&mut self.custom_ratio_w)
                                            .aria_label("自定义比例宽")
                                            .placeholder("宽")
                                            .w_fill()
                                            .response()
                                    });
                                    if w_response.changed() {
                                        custom_ratio_changed = true;
                                    }
                                    if w_response.submitted() {
                                        custom_ratio_submitted = true;
                                    }
                                    ui.row().w_fill().gap(4).items_center().children(|ui| {
                                        ui.text(":").text_size(13).text_color(SUBTEXT);
                                        let h_response = ui.with_theme(control_theme, |ui| {
                                            ui.text_input(&mut self.custom_ratio_h)
                                                .aria_label("自定义比例高")
                                                .placeholder("高")
                                                .w_fill()
                                                .response()
                                        });
                                        if h_response.changed() {
                                            custom_ratio_changed = true;
                                        }
                                        if h_response.submitted() {
                                            custom_ratio_submitted = true;
                                        }
                                    });
                                }
                                if ratio_card(
                                    ui,
                                    "自动",
                                    "自动",
                                    RatioTileIcon::Dashed,
                                    aspect_now == "auto",
                                    38.0,
                                    12.0,
                                ) {
                                    aspect_action = Some("auto".into());
                                }
                            });
                        });

                        // 分辨率：仅显示当前接口在设置中勾选的支持粒度，右侧实时显示计算像素
                        ui.column().w_fill().gap(8).children(|ui| {
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text("分辨率")
                                    .text_size(13)
                                    .font_semibold()
                                    .text_color(TEXT);
                                ui.spacer();
                                ui.text(if size_px_text == "自动尺寸" {
                                    "由模型自动决定".to_string()
                                } else {
                                    format!("{size_px_text} px")
                                })
                                .text_size(12)
                                .text_color(SUBTEXT);
                            });
                            ui.grid_cols(4).w_fill().gap(7).children(|ui| {
                                for res in &supported_res {
                                    if ratio_card(
                                        ui,
                                        res.as_str(),
                                        res.as_str(),
                                        RatioTileIcon::None,
                                        resolution_now == res.as_str(),
                                        38.0,
                                        13.0,
                                    ) {
                                        resolution_action = Some(res.clone());
                                    }
                                }
                            });
                            ui.text(format!("当前接口支持 {}", supported_res.join(" / ")))
                                .text_size(11)
                                .text_color(SUBTEXT.alpha(0.65));
                        });

                        // 数量：色块选择 + 自定义输入
                        ui.column().w_fill().gap(8).children(|ui| {
                            ui.text("数量")
                                .text_size(13)
                                .font_semibold()
                                .text_color(TEXT);
                            ui.grid_cols(5).w_fill().gap(6).children(|ui| {
                                for qty in ["1 张", "2 张", "3 张", "5 张", "自定义"] {
                                    if ratio_card(
                                        ui,
                                        qty,
                                        qty,
                                        RatioTileIcon::None,
                                        quantity_now == qty,
                                        34.0,
                                        12.0,
                                    ) {
                                        quantity_action = Some(qty.into());
                                    }
                                }
                            });
                            if custom_qty_visible {
                                ui.row().w_fill().gap(6).items_center().children(|ui| {
                                    if ui.with_theme(control_theme, |ui| {
                                        ui.text_input(&mut self.custom_quantity)
                                            .aria_label("自定义数量")
                                            .w_fill()
                                            .changed()
                                    }) {
                                        custom_quantity_changed = true;
                                    }
                                    ui.text("张").text_size(11).text_color(SUBTEXT);
                                });
                            }
                        });

                        // 更多设置：折叠头与「分辨率」「数量」左边距、字号、右侧摘要样式对齐
                        ui.column().w_fill().gap(8).children(|ui| {
                            let mut more_btn_theme = ghost_theme;
                            more_btn_theme.control_height = 22.0;
                            more_btn_theme.control_height_sm = 22.0;
                            let more_clicked = ui.stack().w_fill().h(22).children(|ui| {
                                let more_response = ui.with_theme(more_btn_theme, |ui| {
                                    ui.button("")
                                        .aria_label("更多设置")
                                        .ghost()
                                        .w_fill()
                                        .response()
                                });
                                let more_hovered = more_response.hovered();
                                let summary_text = more_summary.clone();
                                ui.canvas(Sizing::FILL, 22.0).pointer_events_none().paint(
                                    move |p| {
                                        let (w, h) = p.size();
                                        let accent_or_sub =
                                            if more_hovered { ACCENT } else { SUBTEXT };
                                        let label_font =
                                            cpui::Font::ui(13.0).weight(cpui::FontWeight::SEMIBOLD);
                                        let label_w = p.measure(label_font, "更多设置");
                                        let text_y = h * 0.5 - 13.0 * 0.62;
                                        p.text(label_font, (0.0, text_y), "更多设置", TEXT);
                                        p.icon(
                                            if more_open {
                                                IconName::ChevronUp
                                            } else {
                                                IconName::ChevronDown
                                            },
                                            Rect::new(label_w + 7.0, (h - 13.0) * 0.5, 13.0, 13.0),
                                            accent_or_sub,
                                        );
                                        let summary_font = cpui::Font::ui(12.0);
                                        let summary_w = p.measure(summary_font, &summary_text);
                                        p.text(
                                            summary_font,
                                            ((w - summary_w).max(0.0), text_y + 0.5),
                                            summary_text,
                                            SUBTEXT,
                                        );
                                    },
                                );
                                more_response.clicked()
                            });
                            if more_clicked {
                                more_toggled = true;
                            }
                            if more_open {
                                ui.column().w_fill().gap(14).children(|ui| {
                                    ui.column().w_fill().gap(8).children(|ui| {
                                        param_label_row(ui, "生成质量", "仅 GPT Image 系列");
                                        ui.grid_cols(5).w_fill().gap(6).children(|ui| {
                                            for (value, label) in [
                                                ("low", "低"),
                                                ("medium", "标准"),
                                                ("high", "高"),
                                                ("xhigh", "极高"),
                                                ("max", "最高"),
                                            ] {
                                                let active = quality_now == value;
                                                if ui.with_theme(
                                                    param_chip_theme(base_theme, active),
                                                    |ui| {
                                                        ui.button(label)
                                                            .variant(cpui::ButtonVariant::Secondary)
                                                            .small()
                                                            .w_fill()
                                                            .tooltip(format!("{label}（{value}）"))
                                                            .clicked()
                                                    },
                                                ) {
                                                    quality_action = Some(value.into());
                                                }
                                            }
                                        });
                                    });
                                    ui.column().w_fill().gap(8).children(|ui| {
                                        param_label_row(ui, "输出格式", "推荐 PNG / WebP");
                                        ui.grid_cols(5).w_fill().gap(6).children(|ui| {
                                            for (value, label) in [
                                                ("png", "PNG"),
                                                ("jpeg", "JPEG"),
                                                ("webp", "WebP"),
                                                ("svg", "SVG"),
                                                ("gif", "GIF"),
                                            ] {
                                                let active = format_now == value;
                                                if ui.with_theme(
                                                    param_chip_theme(base_theme, active),
                                                    |ui| {
                                                        ui.button(label)
                                                            .variant(cpui::ButtonVariant::Secondary)
                                                            .small()
                                                            .w_fill()
                                                            .clicked()
                                                    },
                                                ) {
                                                    format_action = Some(value.into());
                                                }
                                            }
                                        });
                                    });
                                });
                            }
                        });
                    });

                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                ui.column().w_fill().px(18).py(14).gap(10).children(|ui| {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.text(format!("本次 {quantity} 张 · {size_px_text}"))
                            .text_size(12)
                            .text_color(SUBTEXT);
                        ui.spacer();
                        ui.text(shortcut_text)
                            .text_size(11)
                            .text_color(SUBTEXT.alpha(0.7));
                    });
                    let mut gen_theme = base_theme;
                    gen_theme.radius = 10.0;
                    gen_theme.control_height = 44.0;
                    gen_theme.font_size = 14.0;
                    gen_theme.secondary = Color::hex(0x2C2D38);
                    gen_theme.secondary_foreground = TEXT;
                    if has_channel {
                        if ui.with_theme(gen_theme, |ui| {
                            ui.button(gen_label)
                                .icon(IconName::Sparkle)
                                .primary()
                                .w_fill()
                                .loading(busy)
                                .clicked()
                        }) {
                            generate_clicked = true;
                        }
                    } else if ui.with_theme(gen_theme, |ui| {
                        ui.button("前往设置添加接口")
                            .icon(IconName::Gear)
                            .variant(cpui::ButtonVariant::Secondary)
                            .w_fill()
                            .clicked()
                    }) {
                        open_interface_settings = true;
                    }
                });
            });

        let generate_requested = generate_clicked || (generate_shortcut && has_channel && !busy);
        if mode_changed || channel_changed || model_changed {
            if channel_changed {
                self.channel = channel_value;
                self.normalize_model_for_channel();
                self.normalize_resolution_for_channel();
            }
            if model_changed && model_choices.iter().any(|(value, _)| value == &model_value) {
                self.model = model_value;
                if let Some(channel) = self
                    .store
                    .state
                    .channels
                    .iter_mut()
                    .find(|channel| channel.name == self.channel)
                {
                    channel.model = self.model.clone();
                }
            }
            self.save();
        }
        if more_toggled {
            self.more_settings_open = !self.more_settings_open;
            self.save();
        }
        if let Some(q) = quality_action {
            self.quality = q;
            self.save();
        }
        if let Some(f) = format_action {
            self.output_format = f;
            self.save();
        }
        if open_file_dialog {
            ui.show_file_dialog(
                "reference-images",
                FileDialog::open_files()
                    .title("选择参考图，可多选")
                    .filter("图片", &["png", "jpg", "jpeg", "webp"]),
            );
        }
        if clear_prompt {
            self.prompt.clear();
            self.save();
        }
        if prompt_changed {
            self.prompt_save_pending = true;
            ui.request_repaint_after(Duration::from_millis(500));
        }
        if let Some(ratio) = aspect_action {
            self.set_aspect_ratio(&ratio);
        }
        if let Some(resolution) = resolution_action {
            self.set_resolution(&resolution);
        }
        if let Some(quantity) = quantity_action {
            self.set_quantity(&quantity);
        }
        if custom_ratio_submitted {
            self.commit_custom_ratio_input();
        } else if custom_ratio_changed {
            self.set_custom_ratio_input();
        }
        if custom_quantity_changed {
            self.custom_quantity = self
                .custom_quantity
                .parse::<usize>()
                .unwrap_or(1)
                .clamp(1, 10)
                .to_string();
            self.save();
        }
        if let Some(index) = remove_reference {
            self.remove_reference(index);
        }
        if let Some(index) = mention_insert {
            self.insert_reference_mention(index);
        }
        if open_template_dialog {
            self.show_template = true;
            self.raise_windows.push(template_picker_window_id());
        }
        if open_interface_settings {
            self.settings_section = "接口".into();
            self.open_settings_window(ui);
        }
        if generate_requested {
            self.start_generation();
        }
    }

    fn quantity_count(&self) -> usize {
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

    fn selected_channel_config(&self) -> Option<Channel> {
        self.store
            .state
            .channels
            .iter()
            .find(|channel| channel.name == self.channel)
            .cloned()
    }

    fn normalize_model_for_channel(&mut self) {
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

    fn resolved_api_model(&self, channel: &Channel) -> String {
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

    fn add_interface_model_input(&mut self) {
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

    fn add_interface_from_form(&mut self) {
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

    fn add_channel_model(&mut self, channel_id: &str, model: &str) -> bool {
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

    fn start_model_fetch(&mut self, target: ModelFetchTarget, base_url: String, api_key: String) {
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

    fn start_channel_model_fetch(&mut self, channel: &Channel) {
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

    fn poll_model_fetch(&mut self) {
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

    fn start_generation(&mut self) {
        self.start_generation_with_reference(None);
    }

    fn start_generation_with_reference(&mut self, reference_override: Option<PathBuf>) {
        self.start_generation_with_options(reference_override, None, None, None);
    }

    fn start_generation_with_options(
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

    fn poll_generation(&mut self) {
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

    fn start_connection_test(&mut self, channel: Channel) {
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

    fn poll_connection(&mut self) {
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

    fn apply_generation(&mut self, outcome: GenerationOutcome) {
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

    fn append_canvas_result_nodes(&mut self, title: &str, first_asset_index: usize, count: usize) {
        let items = (0..count)
            .map(|i| (first_asset_index + i, format!("{title} · {:02}", i + 1)))
            .collect();
        self.add_canvas_batch(items);
    }

    fn sync_canvas_scene(&mut self) {
        self.canvas_scene.zoom = self.canvas_zoom;
        self.canvas_scene.pan_x = self.canvas_pan.0;
        self.canvas_scene.pan_y = self.canvas_pan.1;
        if self.active_project.is_some() {
            self.persist_active_project();
        } else {
            self.db.save_canvas_scene(&self.canvas_scene);
        }
    }

    fn draw_canvas(&mut self, ui: &mut Ui<'_>) {
        self.refresh_canvas_bitmap_cache();
        let blocked = self.show_local_redraw
            || self.show_project_form
            || self.show_canvas_ai
            || self.pending_delete.is_some();
        if !blocked {
            self.canvas_files(ui);
        }
        ui.stack()
            .w_fill()
            .h_fill()
            .overflow_hidden()
            .children(|ui| {
                let surface = self.draw_canvas_surface(ui);
                let view = (surface.rect().w, surface.rect().h);
                if view.0 <= 0.0 || view.1 <= 0.0 {
                    return;
                }
                if !blocked {
                    self.canvas_pointer(ui, surface, view);
                }
                ui.with_theme(canvas_bar_theme(ui.theme()), |ui| {
                    let mut action = None;
                    let context_open = ui.key("canvas-menu", |ui| {
                        ui.context_menu(&surface)
                            .children(|ui| {
                                action = self.canvas_menu(ui);
                            })
                            .is_some()
                    });
                    self.draw_canvas_view_controls(ui, view);
                    let dock_open = self.draw_canvas_dock(ui, view, &mut action);
                    if !context_open && !dock_open && self.canvas_drag.is_none() {
                        ui.key("selection-bar", |ui| {
                            self.draw_canvas_selection_bar(ui, view, &mut action)
                        });
                    }
                    if !blocked && self.canvas_drag.is_none() {
                        if action.is_none() && !context_open && !dock_open {
                            action = self.canvas_shortcuts(ui);
                        }
                        if let Some(action) = action {
                            self.perform_canvas_action(ui, action);
                        }
                    }
                });
            });
    }

    fn draw_canvas_surface(&self, ui: &mut Ui<'_>) -> cpui::Response {
        let background = ui
            .canvas(Sizing::FILL, Sizing::FILL)
            .pointer_events_none()
            .paint(|p| {
                let (w, h) = p.size();
                p.rect(Rect::new(0.0, 0.0, w, h), BG);
                p.opaque();
                let mut step = 26.0 * self.canvas_zoom;
                while step < 17.0 {
                    step *= 2.0;
                }
                let mut x = (w * 0.5 + self.canvas_pan.0).rem_euclid(step);
                let y0 = (h * 0.5 + self.canvas_pan.1).rem_euclid(step);
                while x < w {
                    let mut y = y0;
                    while y < h {
                        p.rect(
                            Rect::new(x - 0.75, y - 0.75, 1.5, 1.5),
                            Color::hex(0x252731),
                        );
                        y += step;
                    }
                    x += step;
                }
                if self.canvas_scene.nodes.is_empty() {
                    let msg = "拖入图片，或从底部工具栏开始创作";
                    let font = cpui::Font::ui(14.0);
                    p.icon(
                        IconName::Image,
                        Rect::new(w * 0.5 - 16.0, h * 0.5 - 42.0, 32.0, 32.0),
                        SUBTEXT,
                    );
                    p.text(
                        font,
                        ((w - p.measure(font, msg)) * 0.5, h * 0.5 + 6.0),
                        msg,
                        SUBTEXT,
                    );
                }
            });
        let view = (background.rect().w, background.rect().h);
        let viewport = Rect::new(0.0, 0.0, view.0, view.1);
        for node in &self.canvas_scene.nodes {
            let r = self.canvas_node_rect(view, node);
            let visible = viewport.intersect(r);
            if visible.w == 0.0 || visible.h == 0.0 {
                continue;
            }
            ui.key(&node.id, |ui| {
                if !node.collapsed
                    && let Some(bitmap) = self.canvas_bitmap(node)
                {
                    ui.image(bitmap)
                        .alt(&node.title)
                        .absolute()
                        .left(r.x)
                        .top(r.y)
                        .size(r.w, r.h);
                } else {
                    ui.row()
                        .absolute()
                        .left(r.x)
                        .top(r.y)
                        .size(r.w, r.h)
                        .bg(SURFACE)
                        .border(1, BORDER)
                        .overflow_hidden()
                        .px(8)
                        .gap(6)
                        .items_center()
                        .children(|ui| {
                            ui.icon(if node.collapsed {
                                IconName::Layers
                            } else {
                                IconName::Warning
                            })
                            .text_color(SUBTEXT);
                            ui.text(if node.collapsed {
                                &node.title
                            } else {
                                "图片不可用"
                            })
                            .text_size(12)
                            .text_color(TEXT)
                            .line_clamp(1)
                            .w_fill();
                        });
                }
            });
        }
        // 透明交互层在位图之上。工具条及弹层在其后声明，按钮间的空隙也不会把点击传给图片。
        ui.canvas(Sizing::FILL, Sizing::FILL)
            .aria_label("无限画布")
            .paint(|p| {
                for node in self.canvas_scene.selection() {
                    let r = self.canvas_node_rect(view, node);
                    canvas_outline(p, r.inset(-1.0, -1.0), 2.0, ACCENT);
                    if !node.collapsed && r.w >= 64.0 && r.y > 24.0 {
                        self.paint_canvas_caption(p, node, r);
                    }
                }
                if let Some((x, y)) = self.canvas_resize_handle(view) {
                    p.rounded(Rect::new(x - 6.0, y - 6.0, 12.0, 12.0), 6.0, BG);
                    p.rounded(Rect::new(x - 4.5, y - 4.5, 9.0, 9.0), 4.5, ACCENT);
                }
                if let Some(CanvasDrag::Marquee { start, end, .. }) = self.canvas_drag {
                    let r = canvas_marquee(start, end);
                    p.rect(r, ACCENT.alpha(0.12));
                    canvas_outline(p, r, 1.0, ACCENT);
                }
            })
    }

    fn paint_canvas_caption(&self, p: &mut cpui::Painter<'_>, node: &CanvasNode, r: Rect) {
        let font = cpui::Font::ui(12.0);
        let y = r.y - 23.0;
        let mut available = r.w - 24.0;
        if let Some(bitmap) = self.canvas_bitmap(node) {
            let (w, h) = bitmap.size();
            let size = format!("{w} × {h}");
            let width = p.measure(font, &size);
            if available >= width + 50.0 {
                p.text(font, (r.right() - width - 2.0, y), size, ACCENT);
                available -= width + 10.0;
            }
        }
        let mut label = short_label(&node.title, 48);
        if p.measure(font, &label) > available {
            while !label.is_empty() && p.measure(font, &label) + 12.0 > available {
                label.pop();
            }
            label.push('…');
        }
        p.icon(IconName::Image, Rect::new(r.x + 1.0, y, 14.0, 14.0), ACCENT);
        p.text(font, (r.x + 20.0, y), label, ACCENT);
    }

    fn draw_canvas_view_controls(&mut self, ui: &mut Ui<'_>, view: CanvasPoint) {
        canvas_bar(ui)
            .top(12)
            .left((view.0 - 245.0) * 0.5)
            .children_with_response(|ui| {
                if canvas_icon(ui, IconName::Undo, "撤销", !self.canvas_undo.is_empty()).clicked()
                {
                    self.undo_canvas();
                }
                if canvas_icon(ui, IconName::Redo, "重做", !self.canvas_redo.is_empty()).clicked()
                {
                    self.redo_canvas();
                }
                canvas_divider(ui);
                let center = (view.0 * 0.5, view.1 * 0.5);
                if canvas_icon(ui, IconName::ZoomOut, "缩小", self.canvas_zoom > 0.4).clicked() {
                    self.zoom_canvas_about(center, view, 1.0 - 0.1 / self.canvas_zoom);
                }
                let pct = format!("{:.0}%", self.canvas_zoom * 100.0);
                if ui
                    .button(pct)
                    .ghost()
                    .w(52)
                    .tooltip("重置缩放与位置")
                    .clicked()
                {
                    self.canvas_zoom = 1.0;
                    self.canvas_pan = (0.0, 0.0);
                    self.sync_canvas_scene();
                }
                if canvas_icon(ui, IconName::ZoomIn, "放大", self.canvas_zoom < 2.0).clicked() {
                    self.zoom_canvas_about(center, view, 1.0 + 0.1 / self.canvas_zoom);
                }
                if canvas_icon(ui, IconName::Expand, "适配全部图片", true).clicked() {
                    self.fit_canvas_view(view);
                }
            });
        let project_name = self
            .active_project
            .as_ref()
            .map(|project| project.name.clone())
            .unwrap_or_else(|| "默认画布".into());
        canvas_bar(ui)
            .left(16)
            .top(12)
            .children_with_response(|ui| {
                ui.row()
                    .h(36)
                    .px(10)
                    .gap(8)
                    .rounded(8)
                    .items_center()
                    .children(|ui| {
                        ui.icon(IconName::Folder).size(14).text_color(ACCENT);
                        ui.text(short_label(&project_name, 12))
                            .text_size(13)
                            .text_color(TEXT)
                            .line_clamp(1);
                        if ui
                            .button("项目列表")
                            .icon(IconName::ArrowLeft)
                            .ghost()
                            .small()
                            .tooltip("返回项目列表，切换或新建项目")
                            .clicked()
                        {
                            self.persist_active_project();
                            self.page = Page::Projects;
                        }
                        if self.generation_busy {
                            ui.spinner();
                            ui.text("生成中…").text_color(ACCENT).text_size(12);
                        }
                    });
            });
    }

    fn draw_canvas_dock(
        &mut self,
        ui: &mut Ui<'_>,
        view: CanvasPoint,
        action: &mut Option<CanvasAction>,
    ) -> bool {
        let count = self.canvas_scene.nodes.len();
        let selected = self.canvas_scene.selected_ids.len();
        if view.0 >= 980.0 {
            canvas_bar(ui)
                .left(16)
                .bottom(CANVAS_BOTTOM)
                .h(36)
                .px(12)
                .gap(7)
                .children_with_response(|ui| {
                    ui.icon(IconName::Layers).size(15).text_color(SUBTEXT);
                    ui.text(format!("{count} 个节点"))
                        .text_size(12)
                        .text_color(SUBTEXT);
                    if selected > 0 {
                        ui.column().w(1).h(14).mx(3).bg(BORDER);
                        ui.text(format!("已选 {selected} 个"))
                            .text_size(12)
                            .text_color(ACCENT);
                    }
                });
        }
        let width = 68.0 * 7.0 + 13.0 * 2.0 + 12.0;
        let (open, _) = canvas_bar(ui)
            .left((view.0 - width) * 0.5)
            .bottom(CANVAS_BOTTOM)
            .h(CANVAS_DOCK_HEIGHT)
            .p(6)
            .rounded(13)
            .shadow_lg()
            .children_with_response(|ui| {
                for (label, icon, pan) in [
                    ("选择", IconName::Mouse, false),
                    ("平移", IconName::Move, true),
                ] {
                    let button = canvas_dock_button(ui, icon, label, self.canvas_pan_tool == pan);
                    ui.tooltip(
                        &button,
                        if pan {
                            "拖动画布，也可使用鼠标中键"
                        } else {
                            "点选或拖动框选，按 Shift 多选"
                        },
                    );
                    if button.clicked() {
                        self.canvas_pan_tool = pan;
                    }
                }
                canvas_divider(ui);
                if canvas_dock_button(ui, IconName::Upload, "导入图片", false).clicked() {
                    Self::open_canvas_images(ui);
                }
                let add = canvas_dock_button(ui, IconName::Image, "新增节点", false);
                ui.tooltip(&add, "从工作台当前结果新增图片节点");
                if add.clicked() {
                    let path = self
                        .studio_paths
                        .get(self.selected)
                        .or_else(|| self.studio_paths.first())
                        .cloned();
                    if let Some(path) = path {
                        self.put_paths_on_canvas(std::slice::from_ref(&path), "工作台图片");
                    }
                }
                if canvas_dock_button(ui, IconName::Sparkle, "生成图片", false).clicked() {
                    *action = Some(CanvasAction::Ai(CanvasAi::Generate));
                }
                canvas_divider(ui);
                let layers = canvas_dock_button(ui, IconName::Layers, "图层", false);
                let layers_open = ui
                    .popover(&layers)
                    .side(cpui::Side::Top)
                    .align(cpui::Align::Center)
                    .w(268)
                    .children(|ui| self.draw_canvas_layers(ui, action))
                    .is_some();
                let project = canvas_dock_button(ui, IconName::FolderOpen, "项目", false);
                let project_open = ui
                    .dropdown_menu(&project)
                    .side(cpui::Side::Top)
                    .align(cpui::Align::Center)
                    .children(|ui| {
                        let to_list = ui
                            .menu_item("返回项目列表")
                            .icon(IconName::ArrowLeft)
                            .clicked();
                        let create = ui.menu_item("新建项目…").icon(IconName::Plus).clicked();
                        let import_dir = ui
                            .menu_item("导入项目…")
                            .icon(IconName::FolderOpen)
                            .clicked();
                        let export = ui
                            .menu_item("导出项目副本")
                            .icon(IconName::Upload)
                            .clicked();
                        if to_list {
                            self.persist_active_project();
                            self.page = Page::Projects;
                        } else if create {
                            self.persist_active_project();
                            self.page = Page::Projects;
                            self.open_project_form(ProjectFormMode::Create);
                        } else if import_dir {
                            self.open_project_form(ProjectFormMode::Import);
                        } else if export {
                            self.export_project();
                            if let Some(note) = &self.generated_notice {
                                ui.toast(note);
                            }
                        }
                    })
                    .is_some();
                layers_open || project_open
            });
        open
    }

    fn draw_canvas_layers(&mut self, ui: &mut Ui<'_>, action: &mut Option<CanvasAction>) {
        ui.row().w_fill().items_center().children(|ui| {
            ui.text("图层").font_semibold().text_color(TEXT);
            ui.spacer();
            if canvas_icon(ui, IconName::Close, "关闭图层", true).clicked() {
                ui.close_popover();
            }
        });
        let count = self.canvas_scene.nodes.len();
        let mut select = None;
        ui.scroll()
            .w_fill()
            .h((count.clamp(1, 8) * 36) as f32)
            .gap(2)
            .children(|ui| {
                if count == 0 {
                    ui.text("暂无图层").text_size(13).text_color(SUBTEXT);
                }
                for node in self.canvas_scene.nodes.iter().rev() {
                    ui.key(&node.id, |ui| {
                        let active = self.canvas_scene.selected_ids.contains(&node.id);
                        let variant = if active {
                            cpui::ButtonVariant::Secondary
                        } else {
                            cpui::ButtonVariant::Ghost
                        };
                        if ui
                            .button(short_label(&node.title, 13))
                            .w_fill()
                            .variant(variant)
                            .icon(if node.collapsed {
                                IconName::Layers
                            } else {
                                IconName::Image
                            })
                            .clicked()
                        {
                            select = Some(node.id.clone());
                        }
                    });
                }
            });
        if let Some(id) = select {
            self.canvas_scene.set_selection_id(&id);
            self.sync_canvas_scene();
        }
        ui.separator();
        ui.row()
            .w_fill()
            .justify_between()
            .items_center()
            .children(|ui| {
                for (dir, icon, label) in CANVAS_LAYER_MOVES {
                    if canvas_icon(ui, icon, label, self.canvas_scene.can_move(dir)).clicked() {
                        *action = Some(CanvasAction::Move(dir));
                    }
                }
                if canvas_icon(
                    ui,
                    IconName::Trash,
                    "删除选中图层",
                    self.canvas_scene.primary().is_some(),
                )
                .clicked()
                {
                    *action = Some(CanvasAction::Delete);
                }
            });
    }

    fn draw_canvas_selection_bar(
        &self,
        ui: &mut Ui<'_>,
        view: CanvasPoint,
        action: &mut Option<CanvasAction>,
    ) {
        let count = self.canvas_scene.selected_ids.len();
        let Some(node) = self.canvas_scene.primary() else {
            return;
        };
        let Some(bounds) = self.canvas_selection_rect(view) else {
            return;
        };
        let single_image = count == 1 && !node.collapsed && self.canvas_bitmap(node).is_some();
        let width = if single_image {
            4.0 * 94.0 + 13.0 + 3.0 * 34.0 + 10.0
        } else {
            80.0 + 2.0 * 94.0 + 13.0 + 2.0 * 34.0 + 10.0
        };
        let Some((x, y)) = canvas_toolbar_position(view, bounds, width) else {
            return;
        };
        canvas_bar(ui).left(x).top(y).children_with_response(|ui| {
            if single_image {
                for (op, icon) in [
                    (CanvasAi::Variation, IconName::Sparkle),
                    (CanvasAi::Redraw, IconName::Brush),
                    (CanvasAi::Expand, IconName::Expand),
                    (CanvasAi::LocalRedraw, IconName::PenTool),
                ] {
                    if ui
                        .button(op.label())
                        .ghost()
                        .w(94)
                        .icon(icon)
                        .disabled(self.generation_busy)
                        .clicked()
                    {
                        *action = Some(CanvasAction::Ai(op));
                    }
                }
                canvas_divider(ui);
                if canvas_icon(ui, IconName::Eye, "预览图片", true).clicked() {
                    *action = Some(CanvasAction::Preview);
                }
                if canvas_icon(ui, IconName::Download, "原图另存为", true).clicked() {
                    *action = Some(CanvasAction::SaveOriginal);
                }
            } else {
                ui.row().w(80).justify_center().children(|ui| {
                    ui.text(format!("已选 {count} 个"))
                        .text_size(12)
                        .text_color(ACCENT);
                });
                canvas_divider(ui);
                if ui
                    .button("创建副本")
                    .icon(IconName::Copy)
                    .w(94)
                    .ghost()
                    .clicked()
                {
                    *action = Some(CanvasAction::Duplicate);
                }
                if ui
                    .button(if node.collapsed {
                        "展开批次"
                    } else {
                        "折叠批次"
                    })
                    .icon(IconName::Layers)
                    .w(94)
                    .ghost()
                    .clicked()
                {
                    *action = Some(CanvasAction::Fold);
                }
                if canvas_icon(ui, IconName::Trash, "删除选中节点", true).clicked() {
                    *action = Some(CanvasAction::Delete);
                }
            }
            let more = canvas_icon(ui, IconName::More, "更多操作", true);
            if let Some(Some(chosen)) = ui
                .dropdown_menu(&more)
                .align(cpui::Align::End)
                .children(|ui| self.canvas_menu(ui))
            {
                *action = Some(chosen);
            }
        });
    }

    fn canvas_menu(&self, ui: &mut Ui<'_>) -> Option<CanvasAction> {
        use CanvasAction::*;
        let mut chosen = None;
        let mut item = |ui: &mut Ui<'_>, command: CanvasAction, name: &str, icon| {
            let mut row = ui
                .menu_item(name)
                .icon(icon)
                .disabled(!self.canvas_action_enabled(command));
            if let Some(shortcut) = command.shortcut() {
                row = row.shortcut(shortcut);
            }
            if command == Delete {
                row = row.danger();
            }
            if row.clicked() {
                chosen = Some(command);
            }
        };
        let Some(node) = self.canvas_scene.primary() else {
            if ui.menu_item("导入图片").icon(IconName::Upload).clicked() {
                Self::open_canvas_images(ui);
            }
            item(ui, Paste, "粘贴", IconName::Clipboard);
            return chosen;
        };
        if self.canvas_scene.selected_ids.len() == 1 {
            item(ui, Preview, "预览图片", IconName::Eye);
            item(ui, SaveOriginal, "原图另存为…", IconName::Download);
            item(ui, Reference, "用作参考图", IconName::Image);
            item(ui, Ai(CanvasAi::LocalRedraw), "局部重绘", IconName::PenTool);
            ui.menu_separator();
        }
        item(ui, Copy, "复制", IconName::Copy);
        item(ui, Cut, "剪切", IconName::Scissors);
        item(ui, Paste, "粘贴", IconName::Clipboard);
        item(ui, Duplicate, "创建副本", IconName::Files);
        ui.menu_separator();
        for (direction, icon, label) in CANVAS_LAYER_MOVES {
            item(ui, Move(direction), label, icon);
        }
        ui.menu_separator();
        item(
            ui,
            Fold,
            if node.collapsed {
                "展开批次"
            } else {
                "折叠批次"
            },
            IconName::Layers,
        );
        ui.menu_separator();
        item(ui, Delete, "删除", IconName::Trash);
        chosen
    }

    fn canvas_action_enabled(&self, action: CanvasAction) -> bool {
        let single = self.canvas_scene.selected_ids.len() == 1
            && self
                .canvas_scene
                .primary()
                .and_then(|node| self.canvas_bitmap(node))
                .is_some();
        match action {
            CanvasAction::Ai(op) => !self.generation_busy && (op == CanvasAi::Generate || single),
            CanvasAction::Preview | CanvasAction::SaveOriginal | CanvasAction::Reference => single,
            CanvasAction::Move(direction) => self.canvas_scene.can_move(direction),
            CanvasAction::Paste => !self.canvas_clipboard.is_empty(),
            _ => self.canvas_scene.primary().is_some(),
        }
    }

    fn canvas_shortcuts(&mut self, ui: &Ui<'_>) -> Option<CanvasAction> {
        use CanvasAction::*;
        if ui.key_pressed(Key::Escape) {
            self.canvas_pan_tool = false;
            if self.canvas_scene.primary().is_some() {
                self.canvas_scene.set_selection_ids(Vec::new());
                self.sync_canvas_scene();
            }
        } else if ui.shortcut_pressed(Shortcut::command('z').shift()) || ui.key_pressed(Key::Redo) {
            self.redo_canvas();
        } else if ui.shortcut_pressed(Shortcut::command('z')) || ui.key_pressed(Key::Undo) {
            self.undo_canvas();
        } else if ui.key_pressed(Key::Delete) || ui.key_pressed(Key::Backspace) {
            return Some(Delete);
        } else if ui.shortcut_pressed(Shortcut::command('a')) {
            self.canvas_scene.set_selection_ids(
                self.canvas_scene
                    .nodes
                    .iter()
                    .map(|n| n.id.clone())
                    .collect(),
            );
            self.sync_canvas_scene();
        } else if ui.shortcut_pressed(Shortcut::new('v')) {
            self.canvas_pan_tool = false;
        } else if ui.shortcut_pressed(Shortcut::new('h')) {
            self.canvas_pan_tool = true;
        }
        [Copy, Cut, Paste, Duplicate]
            .into_iter()
            .chain(CANVAS_LAYER_MOVES.map(|(dir, _, _)| Move(dir)))
            .find(|cmd| cmd.shortcut().is_some_and(|s| ui.shortcut_pressed(s)))
    }

    fn begin_local_redraw(&mut self, mode: LocalRedrawMode) {
        let Some(node) = self.canvas_scene.primary().cloned() else {
            return;
        };
        let Some(bitmap) = self.canvas_bitmap(&node).cloned() else {
            return;
        };
        let (width, height) = bitmap.size();
        let pixel_count = width as usize * height as usize;
        self.local_redraw_bitmap = Some(bitmap);
        self.local_redraw_size = (width, height);
        self.local_redraw_overlay_rgba = vec![0; pixel_count * 4];
        self.local_redraw_mask_rgba = vec![255; pixel_count * 4];
        self.local_redraw_overlay = None;
        self.local_redraw_mode = mode;
        self.local_redraw_model = self
            .selected_channel_config()
            .map(|channel| self.resolved_api_model(&channel))
            .filter(|model| !model.trim().is_empty())
            .unwrap_or_else(|| self.model.clone());
        self.local_redraw_tool = LocalRedrawTool::Brush;
        self.local_redraw_color = LocalRedrawColor::Red;
        self.local_redraw_brush_size = 90.0;
        self.local_redraw_prompt.clear();
        self.local_redraw_drawing = false;
        self.local_redraw_last_point = None;
        self.local_redraw_undo.clear();
        self.local_redraw_redo.clear();
        self.show_local_redraw = true;
        self.raise_windows.push(redraw_window_id());
        self.rebuild_local_redraw_overlay();
    }

    fn local_redraw_model_choices(&self) -> Vec<(String, String)> {
        let mut models: Vec<String> = Vec::new();
        let push_model = |models: &mut Vec<String>, model: String| {
            let model = model.trim().to_string();
            if !model.is_empty() && !models.contains(&model) {
                models.push(model);
            }
        };
        for channel in self
            .store
            .state
            .channels
            .iter()
            .filter(|channel| channel.enabled)
            .chain(self.store.state.channels.iter())
        {
            for model in channel.available_models() {
                push_model(&mut models, model);
            }
        }
        push_model(&mut models, self.local_redraw_model.clone());
        if models.is_empty() {
            push_model(&mut models, self.model.clone());
        }
        models.into_iter().map(|m| (m.clone(), m)).collect()
    }

    fn local_redraw_target_channel(&self) -> Option<Channel> {
        let current = self.selected_channel_config();
        if let Some(channel) = &current
            && channel.contains_model(&self.local_redraw_model)
        {
            return Some(channel.clone());
        }
        self.store
            .state
            .channels
            .iter()
            .filter(|channel| channel.contains_model(&self.local_redraw_model))
            .max_by_key(|channel| channel.enabled)
            .cloned()
            .or(current)
    }

    fn local_redraw_protocol_lacks_mask(&self) -> bool {
        self.local_redraw_target_channel().is_some_and(|channel| {
            channel
                .protocol_name()
                .to_ascii_lowercase()
                .contains("gemini")
        })
    }

    fn local_redraw_has_selection(&self) -> bool {
        self.local_redraw_mask_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] == 0)
    }

    fn rebuild_local_redraw_overlay(&mut self) {
        let (width, height) = self.local_redraw_size;
        self.local_redraw_overlay = (width > 0 && height > 0)
            .then(|| Bitmap::from_rgba(width, height, self.local_redraw_overlay_rgba.clone()))
            .flatten();
    }

    fn save_local_redraw_snapshot(&mut self) {
        self.local_redraw_undo.push((
            self.local_redraw_overlay_rgba.clone(),
            self.local_redraw_mask_rgba.clone(),
        ));
        if self.local_redraw_undo.len() > 32 {
            self.local_redraw_undo.remove(0);
        }
        self.local_redraw_redo.clear();
    }

    fn undo_local_redraw(&mut self) {
        let Some(previous) = self.local_redraw_undo.pop() else {
            return;
        };
        self.local_redraw_redo.push((
            self.local_redraw_overlay_rgba.clone(),
            self.local_redraw_mask_rgba.clone(),
        ));
        (self.local_redraw_overlay_rgba, self.local_redraw_mask_rgba) = previous;
        self.rebuild_local_redraw_overlay();
    }

    fn redo_local_redraw(&mut self) {
        let Some(next) = self.local_redraw_redo.pop() else {
            return;
        };
        self.local_redraw_undo.push((
            self.local_redraw_overlay_rgba.clone(),
            self.local_redraw_mask_rgba.clone(),
        ));
        (self.local_redraw_overlay_rgba, self.local_redraw_mask_rgba) = next;
        self.rebuild_local_redraw_overlay();
    }

    fn clear_local_redraw(&mut self) {
        if !self.local_redraw_has_selection() {
            return;
        }
        self.save_local_redraw_snapshot();
        self.local_redraw_overlay_rgba.fill(0);
        self.local_redraw_mask_rgba.fill(255);
        self.rebuild_local_redraw_overlay();
    }

    fn apply_local_redraw_line(&mut self, from: (f32, f32), to: (f32, f32), image_rect: Rect) {
        let (width, height) = self.local_redraw_size;
        if width == 0 || height == 0 || image_rect.w <= 0.0 || image_rect.h <= 0.0 {
            return;
        }
        let scale_x = width as f32 / image_rect.w;
        let scale_y = height as f32 / image_rect.h;
        let start = (
            (from.0 - image_rect.x) * scale_x,
            (from.1 - image_rect.y) * scale_y,
        );
        let end = (
            (to.0 - image_rect.x) * scale_x,
            (to.1 - image_rect.y) * scale_y,
        );
        let distance = ((end.0 - start.0).powi(2) + (end.1 - start.1).powi(2)).sqrt();
        let step = (self.local_redraw_brush_size * 0.25).max(1.0);
        let count = (distance / step).ceil().max(1.0) as usize;
        let radius = self.local_redraw_brush_size * 0.5;
        let radius_sq = radius * radius;
        let [red, green, blue] = self.local_redraw_color.rgb();
        for sample in 0..=count {
            let t = sample as f32 / count as f32;
            let center_x = start.0 + (end.0 - start.0) * t;
            let center_y = start.1 + (end.1 - start.1) * t;
            let left = (center_x - radius).floor().max(0.0) as u32;
            let right = (center_x + radius).ceil().min(width as f32 - 1.0) as u32;
            let top = (center_y - radius).floor().max(0.0) as u32;
            let bottom = (center_y + radius).ceil().min(height as f32 - 1.0) as u32;
            for y in top..=bottom {
                for x in left..=right {
                    let dx = x as f32 + 0.5 - center_x;
                    let dy = y as f32 + 0.5 - center_y;
                    if dx * dx + dy * dy > radius_sq {
                        continue;
                    }
                    let offset = ((y * width + x) * 4) as usize;
                    match self.local_redraw_tool {
                        LocalRedrawTool::Brush => {
                            self.local_redraw_overlay_rgba[offset..offset + 4]
                                .copy_from_slice(&[red, green, blue, 150]);
                            self.local_redraw_mask_rgba[offset..offset + 4]
                                .copy_from_slice(&[255, 255, 255, 0]);
                        }
                        LocalRedrawTool::Eraser => {
                            self.local_redraw_overlay_rgba[offset..offset + 4].fill(0);
                            self.local_redraw_mask_rgba[offset..offset + 4]
                                .copy_from_slice(&[255, 255, 255, 255]);
                        }
                    }
                }
            }
        }
        self.rebuild_local_redraw_overlay();
    }

    fn local_redraw_mask_png(&self) -> Option<Vec<u8>> {
        let (width, height) = self.local_redraw_size;
        let bitmap = Bitmap::from_rgba(width, height, self.local_redraw_mask_rgba.clone())?;
        cpui::ClipboardImage::from_bitmap(&bitmap).map(|image| image.into_png())
    }

    fn perform_canvas_action(&mut self, ui: &mut Ui<'_>, action: CanvasAction) {
        use CanvasAction::*;
        if !self.canvas_action_enabled(action) {
            return;
        }
        match action {
            Preview => {
                if let Some(node) = self.canvas_scene.primary()
                    && let Some(bitmap) = self.canvas_bitmap(node)
                {
                    self.preview_item = Some((bitmap.clone(), node.title.clone()));
                    self.raise_windows.push(preview_window_id());
                }
            }
            SaveOriginal => {
                if let Some(path) = self.selected_canvas_asset_path() {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let ext = path.extension().and_then(|t| t.to_str()).unwrap_or("png");
                    ui.show_file_dialog(
                        "canvas-save",
                        FileDialog::save_file()
                            .title("原图另存为")
                            .file_name(name)
                            .filter("原图", &[ext]),
                    );
                    self.canvas_save_source = Some(path);
                }
            }
            Reference => {
                if let Some(path) = self.selected_canvas_asset_path() {
                    self.use_image_as_reference(&path);
                    self.page = Page::Studio;
                }
            }
            Ai(op) => {
                if op == CanvasAi::LocalRedraw {
                    self.begin_local_redraw(LocalRedrawMode::Local);
                } else if op == CanvasAi::Redraw {
                    self.begin_local_redraw(LocalRedrawMode::Full);
                } else {
                    self.canvas_ai = op;
                    self.show_canvas_ai = true;
                    self.raise_windows.push(canvas_ai_window_id());
                }
            }
            Copy | Cut => {
                self.canvas_clipboard = self.canvas_scene.selection().cloned().collect();
                if action == Cut {
                    let before = self.canvas_scene.clone();
                    self.canvas_scene.remove_selection();
                    self.commit_canvas_change(before);
                }
            }
            Paste | Duplicate => {
                let before = self.canvas_scene.clone();
                let originals = if action == Paste {
                    self.canvas_clipboard.clone()
                } else {
                    self.canvas_scene.selection().cloned().collect()
                };
                let delta = 28.0 / self.canvas_zoom;
                let offset = if action == Paste && self.canvas_scene.primary().is_none() {
                    let first = &originals[0];
                    (
                        -self.canvas_pan.0 / self.canvas_zoom - first.x - first.width * 0.5,
                        -self.canvas_pan.1 / self.canvas_zoom - first.y - first.height * 0.5,
                    )
                } else {
                    (delta, delta)
                };
                self.canvas_scene.insert_copies(&originals, offset);
                if action == Paste {
                    self.canvas_clipboard = self.canvas_scene.selection().cloned().collect();
                }
                self.commit_canvas_change(before);
            }
            Delete => {
                self.request_delete(DeleteTarget::CanvasSelection);
            }
            Move(_) | Fold => {
                let before = self.canvas_scene.clone();
                match action {
                    Move(dir) => self.canvas_scene.move_selection(dir),
                    Fold => self.canvas_scene.toggle_batches(),
                    _ => unreachable!(),
                }
                self.commit_canvas_change(before);
            }
        }
    }

    fn open_canvas_images(ui: &mut Ui<'_>) {
        ui.show_file_dialog(
            "canvas-images",
            FileDialog::open_files()
                .title("导入图片到画布")
                .filter("图片", &["png", "jpg", "jpeg", "webp"]),
        );
    }

    fn canvas_files(&mut self, ui: &mut Ui<'_>) {
        use cpui::FileDialogOutcome;
        if let Some(outcome) = ui.file_dialog_outcome("canvas-save")
            && let Some(source) = self.canvas_save_source.take()
        {
            match outcome {
                FileDialogOutcome::Chosen([path]) => {
                    match fs::read(source).and_then(|bytes| fs::write(path, bytes)) {
                        Ok(()) => {
                            ui.toast("已保存原图").success();
                        }
                        Err(e) => {
                            ui.toast(format!("保存失败：{e}")).danger();
                        }
                    }
                }
                FileDialogOutcome::Unavailable => {
                    ui.toast("无法打开保存对话框").danger();
                }
                _ => {}
            }
        }
        if matches!(
            ui.file_dialog_outcome("canvas-images"),
            Some(FileDialogOutcome::Unavailable)
        ) {
            ui.toast("无法打开文件对话框，可直接拖入图片").warning();
        }
        let files = ui
            .file_dialog_result("canvas-images")
            .unwrap_or_else(|| ui.dropped_files());
        if files.is_empty() {
            return;
        }
        let mut items = Vec::new();
        for source in files {
            let Some(extension) = source.extension().and_then(|v| v.to_str()) else {
                continue;
            };
            if !matches!(
                extension.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp"
            ) {
                continue;
            }
            let Some(bitmap) = load_bitmap_from_path(source) else {
                continue;
            };
            let assets_dir = self.current_assets_dir();
            let _ = fs::create_dir_all(&assets_dir);
            let dest = assets_dir.join(format!("canvas-{}.{extension}", Uuid::new_v4().simple()));
            if fs::copy(source, &dest).is_err() {
                continue;
            }
            let index = self.local_assets.len();
            self.local_assets.push(dest);
            self.canvas_bitmaps.insert(index, Some(bitmap));
            items.push((
                index,
                source
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
        let failed = files.len() - items.len();
        if failed > 0 {
            ui.toast(format!("{failed} 张图片无法导入，请检查文件和格式"))
                .warning();
        }
        if !items.is_empty() {
            self.save();
            self.add_canvas_batch(items);
        }
    }

    fn draw_canvas_ai_window(&mut self, ui: &mut Ui<'_>) {
        if !self.show_canvas_ai {
            ui.close_window();
            return;
        }
        self.normalize_model_for_channel();
        let op = self.canvas_ai;
        let generate = op == CanvasAi::Generate;
        ui.set_title(op.label());
        if ui.key_pressed(Key::Escape) {
            self.show_canvas_ai = false;
            ui.close_window();
            return;
        }

        let mut cancel = false;
        let mut submit = false;
        let can_submit =
            !self.generation_busy && (!generate || !self.canvas_prompt.trim().is_empty());

        let input_theme = dialog_input_theme(ui.theme());
        let button_theme = dialog_button_theme(ui.theme());
        ui.column()
            .w_fill()
            .h_fill()
            .p(20)
            .gap(12)
            .bg(SURFACE)
            .children(|ui| {
                if !generate
                    && let Some(node) = self.canvas_scene.primary()
                    && let Some(bitmap) = self.canvas_bitmap(node)
                {
                    ui.row().w_fill().items_center().gap(10).children(|ui| {
                        let (w, h) = fit_image_size(bitmap, 56.0, 48.0);
                        ui.image(bitmap).size(w, h);
                        ui.text(&node.title).text_color(TEXT).line_clamp(1).w_fill();
                    });
                }
                ui.text(format!(
                    "{}  ·  {}  ·  {} 张",
                    self.model,
                    size_display_text(&self.size),
                    self.quantity_count()
                ))
                .text_color(SUBTEXT)
                .text_size(12);
                ui.with_theme(input_theme, |ui| {
                    ui.textarea(&mut self.canvas_prompt)
                        .placeholder(if generate {
                            "描述要生成的图片"
                        } else {
                            "描述想修改的内容"
                        })
                        .multiline(4)
                        .autofocus()
                        .w_fill();
                });
                if !generate {
                    ui.row().gap(6).children(|ui| {
                        for (label, text) in [
                            ("月光氛围", "把海面改成月光氛围，保留灯塔与构图"),
                            ("电影感", "改成电影感光影与色调，细节丰富"),
                        ] {
                            if ui.with_theme(button_theme, |ui| {
                                ui.button(label).outline().small().clicked()
                            }) {
                                self.canvas_prompt = text.into();
                            }
                        }
                    });
                }
                ui.spacer();
                ui.row().w_fill().justify_end().gap(10).children(|ui| {
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("取消").outline().w(88).clicked()
                    }) {
                        cancel = true;
                    }
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("开始生成")
                            .icon(IconName::Sparkle)
                            .primary()
                            .w(124)
                            .disabled(!can_submit)
                            .clicked()
                    }) {
                        submit = true;
                    }
                });
            });

        if cancel {
            self.show_canvas_ai = false;
            ui.close_window();
            return;
        }
        if submit && can_submit {
            let instruction = self.canvas_prompt.trim();
            let reference = if generate {
                None
            } else {
                self.selected_canvas_asset_path()
            };
            if !generate && reference.as_ref().is_none_or(|p| !p.is_file()) {
                ui.toast("找不到原图，请重新导入").warning();
                return;
            }
            self.prompt = match op {
                CanvasAi::Generate => instruction.to_owned(),
                CanvasAi::Expand => {
                    format!("扩展画面，保持主体与风格，自然延展环境细节。{instruction}")
                }
                CanvasAi::Redraw => format!("在保持构图的前提下重绘图片。{instruction}"),
                CanvasAi::LocalRedraw => format!("局部重绘选区：{instruction}"),
                CanvasAi::Variation if instruction.is_empty() => {
                    "生成这张图片的一个创意变体".into()
                }
                CanvasAi::Variation => instruction.to_owned(),
            };
            self.generation_mode = i32::from(!generate);
            self.start_generation_with_reference(reference);
            self.show_canvas_ai = false;
            ui.close_window();
        }
    }

    fn draw_local_redraw_window(&mut self, ui: &mut Ui<'_>) {
        if !self.show_local_redraw {
            ui.close_window();
            return;
        }
        if ui.key_pressed(Key::Escape) {
            self.show_local_redraw = false;
            self.local_redraw_drawing = false;
            ui.close_window();
            return;
        }
        let Some(bitmap) = self.local_redraw_bitmap.clone() else {
            self.show_local_redraw = false;
            ui.close_window();
            return;
        };
        let (bw, bh) = bitmap.size();
        let (win_w, win_h) = ui.window_size();
        let is_local_title = self.local_redraw_mode == LocalRedrawMode::Local;
        ui.set_title(if is_local_title {
            "局部重绘"
        } else {
            "整图重绘"
        });
        let panel_w = win_w.max(880.0);
        let panel_h = win_h.max(620.0);
        let footer_h = 72.0;
        let meta_h = 44.0;
        let body_h = (panel_h - footer_h - 1.0).max(300.0);
        let controls_w = (panel_w * 0.28).clamp(340.0, 380.0);
        let left_w = (panel_w - controls_w - 1.0).max(360.0);
        let stage_box_h = (body_h - meta_h).max(240.0);
        let stage_w = (left_w - 40.0).max(200.0);
        let stage_h = (stage_box_h - 18.0).max(200.0);
        let (image_w, image_h) = fit_image_size(
            &bitmap,
            (stage_w - 56.0).max(120.0),
            (stage_h - 56.0).max(120.0),
        );
        let image_rect = Rect::new(
            (stage_w - image_w) * 0.5,
            (stage_h - image_h) * 0.5,
            image_w,
            image_h,
        );
        let initial_local = self.local_redraw_mode == LocalRedrawMode::Local;
        let overlay = if initial_local {
            self.local_redraw_overlay.clone()
        } else {
            None
        };
        let has_selection = self.local_redraw_has_selection();
        let prompt_ready = !self.local_redraw_prompt.trim().is_empty();
        let can_submit = !self.generation_busy && prompt_ready && (!initial_local || has_selection);
        let lacks_mask = self.local_redraw_protocol_lacks_mask();
        let mut model_choices = self.local_redraw_model_choices();
        if !model_choices
            .iter()
            .any(|(value, _)| value == &self.local_redraw_model)
            && !self.local_redraw_model.is_empty()
        {
            model_choices.push((
                self.local_redraw_model.clone(),
                self.local_redraw_model.clone(),
            ));
        }
        let node_title = self
            .canvas_scene
            .primary()
            .map(|node| node.title.clone())
            .unwrap_or_default();
        let file_label = if Path::new(&node_title).extension().is_some() {
            node_title
        } else {
            self.selected_canvas_asset_path()
                .and_then(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                })
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| {
                    if node_title.is_empty() {
                        "当前图片.png".into()
                    } else {
                        format!("{node_title}.png")
                    }
                })
        };
        let pointer = ui.input().pointer;
        let brush_radius_px =
            self.local_redraw_brush_size * 0.5 * (image_rect.w / bw.max(1) as f32);
        let mut interaction = None;
        let mut close_requested = false;
        let mut confirm_requested = false;
        let mut undo_requested = false;
        let mut redo_requested = false;
        let mut clear_requested = false;

        ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
            ui.row().w_fill().h_fill().gap(0).children(|ui| {
                        ui.column()
                            .w(left_w)
                            .h_fill()
                            .gap(0)
                            .bg(SURFACE)
                            .children(|ui| {
                                ui.row()
                                    .w_fill()
                                    .h(meta_h)
                                    .px(22)
                                    .gap(12)
                                    .items_center()
                                    .children(|ui| {
                                        ui.text(&file_label)
                                            .text_size(13)
                                            .text_color(SUBTEXT)
                                            .line_clamp(1)
                                            .w_fill();
                                        ui.text(format!("{bw} × {bh}"))
                                            .text_size(13)
                                            .text_color(SUBTEXT);
                                    });
                                ui.column()
                                    .w_fill()
                                    .h(stage_box_h)
                                    .px(20)
                                    .pb(18)
                                    .children(|ui| {
                                        ui.stack()
                                            .w(stage_w)
                                            .h(stage_h)
                                            .rounded(10)
                                            .bg(BG)
                                            .overflow_hidden()
                                            .children(|ui| {
                                                ui.canvas(Sizing::FILL, Sizing::FILL)
                                                    .pointer_events_none()
                                                    .paint(|p| {
                                                        let (w, h) = p.size();
                                                        p.rect(Rect::new(0.0, 0.0, w, h), BG);
                                                        p.opaque();
                                                        let step = 20.0;
                                                        let mut x = step * 0.5;
                                                        while x < w {
                                                            let mut y = step * 0.5;
                                                            while y < h {
                                                                p.rect(
                                                                    Rect::new(
                                                                        x - 0.75,
                                                                        y - 0.75,
                                                                        1.5,
                                                                        1.5,
                                                                    ),
                                                                    Color::hex(0x282A35),
                                                                );
                                                                y += step;
                                                            }
                                                            x += step;
                                                        }
                                                    });
                                                ui.image(&bitmap)
                                                    .absolute()
                                                    .left(image_rect.x)
                                                    .top(image_rect.y)
                                                    .size(image_rect.w, image_rect.h)
                                                    .alt(&file_label);
                                                if let Some(overlay) = &overlay {
                                                    ui.image(overlay)
                                                        .absolute()
                                                        .left(image_rect.x)
                                                        .top(image_rect.y)
                                                        .size(image_rect.w, image_rect.h)
                                                        .alt("局部重绘选区");
                                                }
                                                let response = ui
                                                    .canvas(Sizing::FILL, Sizing::FILL)
                                                    .aria_label("重绘涂抹区域")
                                                    .paint(|p| {
                                                        if initial_local
                                                            && let Some((px, py)) = pointer
                                                        {
                                                            let rect = p.response().rect();
                                                            let lx = px - rect.x;
                                                            let ly = py - rect.y;
                                                            if image_rect.contains(lx, ly) {
                                                                let r = brush_radius_px.clamp(
                                                                    1.5,
                                                                    image_rect.w.min(image_rect.h)
                                                                        * 0.5,
                                                                );
                                                                p.circle(
                                                                    (lx, ly),
                                                                    r,
                                                                    1.8,
                                                                    Color::hex(0x111216)
                                                                        .alpha(0.78),
                                                                );
                                                                p.circle(
                                                                    (lx, ly),
                                                                    (r - 1.5).max(1.0),
                                                                    1.0,
                                                                    Color::hex(0xFFFFFF)
                                                                        .alpha(0.88),
                                                                );
                                                            }
                                                        }
                                                    });
                                                interaction = Some(response);
                                            });
                                    });
                            });
                        ui.column().w(1).h_fill().bg(SETTINGS_DIVIDER);
                        ui.column()
                            .w(controls_w)
                            .h_fill()
                            .p(22)
                            .gap(14)
                            .bg(SURFACE)
                            .children(|ui| {
                                if redraw_mode_tabs(ui, &mut self.local_redraw_mode) {
                                    self.local_redraw_drawing = false;
                                    self.local_redraw_last_point = None;
                                }
                                let is_local = self.local_redraw_mode == LocalRedrawMode::Local;
                                if is_local {
                                    ui.row()
                                        .w_fill()
                                        .h(38)
                                        .gap(8)
                                        .items_center()
                                        .children(|ui| {
                                            if redraw_tool_button(
                                                ui,
                                                IconName::Brush,
                                                "画笔",
                                                self.local_redraw_tool == LocalRedrawTool::Brush,
                                            ) {
                                                self.local_redraw_tool = LocalRedrawTool::Brush;
                                            }
                                            if redraw_tool_button(
                                                ui,
                                                IconName::Eraser,
                                                "橡皮擦",
                                                self.local_redraw_tool == LocalRedrawTool::Eraser,
                                            ) {
                                                self.local_redraw_tool = LocalRedrawTool::Eraser;
                                            }
                                            ui.row()
                                                .ml(4)
                                                .gap(6)
                                                .items_center()
                                                .children(|ui| {
                                                    if redraw_color_swatch(
                                                        ui,
                                                        LocalRedrawColor::Red,
                                                        self.local_redraw_color
                                                            == LocalRedrawColor::Red,
                                                    ) {
                                                        self.local_redraw_color =
                                                            LocalRedrawColor::Red;
                                                    }
                                                    if redraw_color_swatch(
                                                        ui,
                                                        LocalRedrawColor::Green,
                                                        self.local_redraw_color
                                                            == LocalRedrawColor::Green,
                                                    ) {
                                                        self.local_redraw_color =
                                                            LocalRedrawColor::Green;
                                                    }
                                                });
                                        });
                                    ui.column().w_fill().gap(4).children(|ui| {
                                        ui.row().w_fill().items_center().children(|ui| {
                                            ui.text("笔刷大小").text_size(13).text_color(TEXT);
                                            ui.spacer();
                                            ui.text(format!(
                                                "{:.0} px",
                                                self.local_redraw_brush_size
                                            ))
                                            .text_size(12)
                                            .text_color(SUBTEXT);
                                        });
                                        ui.slider(&mut self.local_redraw_brush_size, 8.0..=200.0)
                                            .step(1.0)
                                            .w_fill();
                                    });
                                    let mut action_theme = ui.theme();
                                    action_theme.surface = PANEL;
                                    action_theme.muted = MUTED;
                                    action_theme.border_strong = BORDER;
                                    action_theme.foreground = TEXT;
                                    action_theme.radius = 8.0;
                                    action_theme.control_height = 34.0;
                                    action_theme.font_size = 13.0;
                                    action_theme.spacing = 5.0;
                                    ui.with_theme(action_theme, |ui| {
                                        ui.row().w_fill().gap(8).children(|ui| {
                                            if ui
                                                .button("撤销")
                                                .icon(IconName::Undo)
                                                .outline()
                                                .w_fill()
                                                .tooltip("撤销上一步涂抹（⌘Z / Ctrl+Z）")
                                                .disabled(self.local_redraw_undo.is_empty())
                                                .clicked()
                                            {
                                                undo_requested = true;
                                            }
                                            if ui
                                                .button("重做")
                                                .icon(IconName::Redo)
                                                .outline()
                                                .w_fill()
                                                .tooltip("重做笔画（⌘⇧Z / Ctrl+Y）")
                                                .disabled(self.local_redraw_redo.is_empty())
                                                .clicked()
                                            {
                                                redo_requested = true;
                                            }
                                            if ui
                                                .button("清除")
                                                .icon(IconName::Trash)
                                                .outline()
                                                .w_fill()
                                                .tooltip("清除全部涂抹标记")
                                                .disabled(!has_selection)
                                                .clicked()
                                            {
                                                clear_requested = true;
                                            }
                                        });
                                    });
                                } else {
                                    ui.column()
                                        .w_fill()
                                        .p(12)
                                        .gap(4)
                                        .rounded(8)
                                        .bg(PANEL)
                                        .border(1, BORDER)
                                        .children(|ui| {
                                            ui.text("整图重绘")
                                                .text_size(13)
                                                .font_semibold()
                                                .text_color(TEXT);
                                            ui.text("无需涂抹蒙版，在保持画面构图的基础上按修改要求重新生成整张图片。")
                                                .text_size(12)
                                                .text_color(SUBTEXT);
                                        });
                                }

                                ui.column().w_fill().gap(8).children(|ui| {
                                    ui.text("模型").text_size(13).text_color(TEXT);
                                    let mut select_theme = page_input_theme(ui.theme());
                                    select_theme.surface = PANEL;
                                    select_theme.border = BORDER;
                                    select_theme.control_height = 38.0;
                                    select_theme.font_size = 13.0;
                                    ui.with_theme(select_theme, |ui| {
                                        ui.select(
                                            &mut self.local_redraw_model,
                                            &model_choices,
                                        )
                                        .w_fill();
                                    });
                                });

                                ui.column().w_fill().gap(8).children(|ui| {
                                    ui.text("修改要求").text_size(13).text_color(TEXT);
                                    let mut input_theme = page_input_theme(ui.theme());
                                    input_theme.surface = PANEL;
                                    input_theme.border = BORDER;
                                    input_theme.font_size = 13.0;
                                    ui.with_theme(input_theme, |ui| {
                                        ui.textarea(&mut self.local_redraw_prompt)
                                            .placeholder(if is_local {
                                                "例如，把涂抹区域的草莓换成蓝莓"
                                            } else {
                                                "例如，改成黄昏暖光氛围，保留主体与构图"
                                            })
                                            .multiline(5)
                                            .w_fill();
                                    });
                                });

                                ui.column().w_fill().gap(6).children(|ui| {
                                    ui.text(if is_local {
                                        "涂抹要修改的区域，再输入提示词。标记颜色仅用于预览。请选择支持蒙版编辑的模型。"
                                    } else {
                                        "直接基于原图生成，不使用蒙版。描述想要的风格、光影或细节变化即可。"
                                    })
                                    .text_size(12)
                                    .text_color(SUBTEXT);
                                    if is_local && lacks_mask {
                                        ui.text("当前模型为 Gemini 接口，不支持蒙版编辑，请切换 OpenAI 兼容模型。")
                                            .text_size(12)
                                            .text_color(WARNING_COLOR);
                                    }
                                    if self.generation_busy {
                                        ui.text("正在生成中，请稍候…")
                                            .text_size(12)
                                            .text_color(ACCENT);
                                    }
                                });
                            });
                    });
                    ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                    ui.row()
                        .w_fill()
                        .h(footer_h)
                        .px(24)
                        .items_center()
                        .bg(SURFACE)
                        .children(|ui| {
                            ui.spacer();
                            ui.row().gap(12).items_center().children(|ui| {
                                let mut button_theme = ui.theme();
                                button_theme.control_height = 38.0;
                                button_theme.radius = 8.0;
                                button_theme.font_size = 13.0;
                                button_theme.surface = PANEL;
                                button_theme.muted = MUTED;
                                button_theme.border_strong = BORDER;
                                button_theme.foreground = TEXT;
                                if ui.with_theme(button_theme, |ui| {
                                    ui.button("取消").outline().w(88).clicked()
                                }) {
                                    close_requested = true;
                                }
                                if ui.with_theme(button_theme, |ui| {
                                    ui.button("确认并生成")
                                        .icon(IconName::Sparkle)
                                        .primary()
                                        .w(152)
                                        .disabled(!can_submit)
                                        .clicked()
                                }) {
                                    confirm_requested = true;
                                }
                            });
                        });
        });

        if close_requested {
            self.show_local_redraw = false;
            self.local_redraw_drawing = false;
            ui.close_window();
            return;
        }
        if self.local_redraw_mode == LocalRedrawMode::Local {
            if ui.key_pressed(Key::Undo) {
                undo_requested = true;
            }
            if ui.key_pressed(Key::Redo) {
                redo_requested = true;
            }
        }
        if undo_requested {
            self.undo_local_redraw();
        }
        if redo_requested {
            self.redo_local_redraw();
        }
        if clear_requested {
            self.clear_local_redraw();
        }
        if self.local_redraw_mode == LocalRedrawMode::Local
            && let Some(response) = interaction
        {
            self.local_redraw_pointer(ui, response, image_rect);
        }
        if confirm_requested {
            self.submit_local_redraw(ui);
        }
    }

    fn local_redraw_pointer(
        &mut self,
        ui: &mut Ui<'_>,
        response: cpui::Response,
        image_rect: Rect,
    ) {
        let input = ui.input();
        let to_local = |(x, y): (f32, f32)| (x - response.rect().x, y - response.rect().y);
        let inside = input
            .pointer
            .map(to_local)
            .is_some_and(|(x, y)| image_rect.contains(x, y));
        if input.pressed && response.hovered() && inside {
            self.save_local_redraw_snapshot();
            self.local_redraw_drawing = true;
            self.local_redraw_last_point = input.pointer.map(to_local);
            if let Some(point) = self.local_redraw_last_point {
                self.apply_local_redraw_line(point, point, image_rect);
            }
        } else if self.local_redraw_drawing
            && input.down
            && let Some(raw) = input.pointer.map(to_local)
        {
            let point = (
                raw.0
                    .clamp(image_rect.x, (image_rect.right() - 0.01).max(image_rect.x)),
                raw.1
                    .clamp(image_rect.y, (image_rect.bottom() - 0.01).max(image_rect.y)),
            );
            let from = self.local_redraw_last_point.unwrap_or(point);
            self.apply_local_redraw_line(from, point, image_rect);
            self.local_redraw_last_point = Some(point);
        }
        if self.local_redraw_drawing && (input.released || input.cancel || !input.down) {
            self.local_redraw_drawing = false;
            self.local_redraw_last_point = None;
        }
        if (response.hovered() && inside) || self.local_redraw_drawing {
            ui.set_cursor(cpui::CursorIcon::Crosshair);
        }
    }

    fn submit_local_redraw(&mut self, ui: &mut Ui<'_>) {
        let is_local = self.local_redraw_mode == LocalRedrawMode::Local;
        let Some(reference) = self.selected_canvas_asset_path() else {
            ui.toast("找不到当前图片").warning();
            return;
        };
        if fs::read(&reference).is_err() {
            ui.toast("无法读取当前图片，请重新导入").warning();
            return;
        }
        let instruction = self.local_redraw_prompt.trim();
        if instruction.is_empty() {
            ui.toast(if is_local {
                "请描述局部区域需要如何修改"
            } else {
                "请描述整图需要如何修改"
            })
            .warning();
            return;
        }
        let mask = if is_local {
            if !self.local_redraw_has_selection() {
                ui.toast("请先涂抹需要重绘的区域").warning();
                return;
            }
            let Some(mask) = self.local_redraw_mask_png() else {
                ui.toast("无法生成局部蒙版").warning();
                return;
            };
            Some(mask)
        } else {
            None
        };
        let Some(channel) = self.local_redraw_target_channel() else {
            ui.toast("请先在设置 › 接口中添加并选择接口").warning();
            return;
        };
        if is_local
            && CredentialStore::get(&channel.id).is_some()
            && channel
                .protocol_name()
                .to_ascii_lowercase()
                .contains("gemini")
        {
            ui.toast("当前 Gemini 接口不支持局部蒙版重绘，请切换到 OpenAI 兼容接口")
                .warning();
            return;
        }
        self.prompt = if is_local {
            format!("局部重绘选区：{instruction}")
        } else {
            format!("在保持构图的前提下重绘图片。{instruction}")
        };
        self.generation_mode = 1;
        self.show_local_redraw = false;
        self.local_redraw_drawing = false;
        ui.close_window();
        let model = self.local_redraw_model.trim().to_string();
        let model_override = (!model.is_empty()).then_some(model);
        self.start_generation_with_options(Some(reference), mask, Some(channel), model_override);
        if let Some(note) = &self.generation_status {
            ui.toast(note).key("canvas-local-redraw");
        }
    }

    fn canvas_pointer(&mut self, ui: &mut Ui<'_>, surface: cpui::Response, view: CanvasPoint) {
        let pinch = ui.pinch_on(&surface);
        let input = ui.input();
        let point = input
            .pointer
            .map(|(x, y)| (x - surface.rect().x, y - surface.rect().y));
        let resize = self
            .canvas_resize_handle(view)
            .zip(point)
            .is_some_and(|((x, y), (px, py))| (px - x).abs() <= 8.0 && (py - y).abs() <= 8.0);
        if self.canvas_drag.is_none() {
            if surface.secondary_clicked()
                && let Some(point) = point
            {
                let id = self.canvas_hit(view, point).map(|n| n.id.clone());
                if id
                    .as_ref()
                    .is_none_or(|id| !self.canvas_scene.selected_ids.contains(id))
                {
                    self.canvas_scene
                        .set_selection_ids(id.into_iter().collect());
                    self.sync_canvas_scene();
                }
            }
            if surface.hovered()
                && let Some(local) = point
            {
                if let Some(pinch) = pinch.filter(|p| p.factor.is_finite() && p.factor > 0.0) {
                    self.zoom_canvas_about(pinch.center, view, pinch.factor);
                } else if input.scroll.abs() > 0.01 {
                    let factor = (-input.scroll * 0.0012_f32).exp().clamp(0.85, 1.18);
                    self.zoom_canvas_about(local, view, factor);
                }
            }
            let middle = input.middle_pressed && surface.hovered();
            let primary = input.pressed && (surface.pressed() || surface.clicked());
            if (middle || primary)
                && let Some(start) = point
            {
                let additive = input.shift || input.command;
                self.canvas_drag = Some(if middle || self.canvas_pan_tool {
                    CanvasDrag::Pan {
                        start,
                        origin: self.canvas_pan,
                        middle,
                    }
                } else if resize && let Some(node) = self.canvas_scene.primary() {
                    let bounds = self.canvas_node_bounds(node);
                    CanvasDrag::Resize {
                        start,
                        size: (bounds.w, bounds.h),
                        before: self.canvas_scene.clone(),
                    }
                } else if let Some(hit) = self.canvas_hit(view, start) {
                    let id = hit.id.clone();
                    let mut ids = self.canvas_scene.selected_ids.clone();
                    let selected = ids.contains(&id);
                    if !selected {
                        if !additive {
                            ids.clear();
                        }
                        ids.push(id.clone());
                        self.canvas_scene.set_selection_ids(ids.clone());
                    }
                    let click_selection = if additive {
                        if selected {
                            ids.retain(|item| *item != id);
                        }
                        ids
                    } else {
                        vec![id]
                    };
                    CanvasDrag::Move {
                        start,
                        before: self.canvas_scene.clone(),
                        click_selection,
                    }
                } else {
                    CanvasDrag::Marquee {
                        start,
                        end: start,
                        additive,
                    }
                });
            }
        }

        if let Some(drag) = &mut self.canvas_drag {
            let release = match drag {
                CanvasDrag::Pan { middle: true, .. } => input.middle_released || !input.middle_down,
                _ => input.released || input.cancel || !input.down,
            };
            if let Some((x, y)) = point {
                match drag {
                    CanvasDrag::Pan { start, origin, .. } => {
                        self.canvas_pan = (origin.0 + x - start.0, origin.1 + y - start.1);
                    }
                    CanvasDrag::Marquee { end, .. } => *end = (x, y),
                    CanvasDrag::Move { start, before, .. } => {
                        let dx = x - start.0;
                        let dy = y - start.1;
                        if dx.abs().max(dy.abs()) > 2.0 || before.nodes != self.canvas_scene.nodes {
                            for (node, initial) in
                                self.canvas_scene.nodes.iter_mut().zip(&before.nodes)
                            {
                                if before.selected_ids.contains(&node.id) {
                                    node.x = initial.x + dx / self.canvas_zoom;
                                    node.y = initial.y + dy / self.canvas_zoom;
                                }
                            }
                        }
                    }
                    CanvasDrag::Resize {
                        start,
                        size,
                        before,
                    } => {
                        let dx = (x - start.0) / self.canvas_zoom;
                        let dy = (y - start.1) / self.canvas_zoom;
                        if (dx != 0.0 || dy != 0.0)
                            && let Some(node) = self.canvas_scene.nodes.get_mut(before.selected)
                        {
                            let (w, h) = *size;
                            let factor = (1.0 + (dx * w + dy * h) / (w * w + h * h))
                                .clamp(64.0 / w.max(h), 4096.0 / w.max(h));
                            node.width = w * factor;
                            node.height = h * factor;
                        }
                    }
                }
            }
            if release && let Some(drag) = self.canvas_drag.take() {
                self.finish_canvas_drag(drag, view);
                if surface.double_clicked()
                    && point.is_some_and(|p| self.canvas_hit(view, p).is_some())
                {
                    self.perform_canvas_action(ui, CanvasAction::Preview);
                }
            }
        }
        use cpui::CursorIcon;
        if surface.hovered() || self.canvas_drag.is_some() {
            let cursor = match self.canvas_drag {
                Some(CanvasDrag::Pan { .. }) => CursorIcon::Grabbing,
                Some(CanvasDrag::Move { .. }) => CursorIcon::Move,
                Some(CanvasDrag::Resize { .. }) => CursorIcon::ResizeNwse,
                Some(CanvasDrag::Marquee { .. }) => CursorIcon::Crosshair,
                None if self.canvas_pan_tool => CursorIcon::Grab,
                None if resize => CursorIcon::ResizeNwse,
                None if point.is_some_and(|p| self.canvas_hit(view, p).is_some()) => {
                    CursorIcon::Move
                }
                None => CursorIcon::Default,
            };
            ui.set_cursor(cursor);
        }
    }

    fn finish_canvas_drag(&mut self, drag: CanvasDrag, view: CanvasPoint) {
        match drag {
            CanvasDrag::Pan { .. } => self.sync_canvas_scene(),
            CanvasDrag::Marquee {
                start,
                end,
                additive,
            } => {
                let r = canvas_marquee(start, end);
                let mut ids = if additive {
                    self.canvas_scene.selected_ids.clone()
                } else {
                    Vec::new()
                };
                if r.w.max(r.h) > 5.0 {
                    for node in &self.canvas_scene.nodes {
                        let overlap = self.canvas_node_rect(view, node).intersect(r);
                        if overlap.w > 0.0 && overlap.h > 0.0 {
                            ids.push(node.id.clone());
                        }
                    }
                }
                self.canvas_scene.set_selection_ids(ids);
                self.sync_canvas_scene();
            }
            CanvasDrag::Move {
                before,
                click_selection,
                ..
            } if before.nodes == self.canvas_scene.nodes => {
                self.canvas_scene.set_selection_ids(click_selection);
                self.sync_canvas_scene();
            }
            CanvasDrag::Move { before, .. } | CanvasDrag::Resize { before, .. } => {
                self.commit_canvas_change(before);
            }
        }
    }

    fn draw_history(&mut self, ui: &mut Ui<'_>) {
        let records = self
            .db
            .load_history(&self.history_query, &self.history_filter);
        let counts = self.db.history_filter_counts();
        let mut previews = Vec::with_capacity(records.len());
        for record in &records {
            let preview = record
                .asset_path
                .as_deref()
                .and_then(|path| self.project_cover_bitmap(path));
            previews.push(preview);
        }

        let mut btn_theme = page_button_theme(ui.theme());
        btn_theme.control_height_sm = 28.0;
        btn_theme.radius = 6.0;
        let mut control_theme = page_input_theme(ui.theme());
        control_theme.control_height = 38.0;
        control_theme.surface = SURFACE;
        control_theme.border = BORDER;
        let mut filter_active = btn_theme;
        filter_active.secondary = ACCENT_DARK;
        filter_active.secondary_foreground = ACCENT;
        let mut filter_idle = btn_theme;
        filter_idle.foreground = SUBTEXT;
        filter_idle.muted = PANEL;

        let mut selected_filter = self.history_filter.clone();
        let mut reuse_index: Option<usize> = None;
        let mut favorite_index: Option<usize> = None;
        let mut canvas_batch_index: Option<usize> = None;
        let mut preview_index: Option<usize> = None;
        let mut go_studio = false;
        let mut clear_query_and_filter = false;
        let is_unfiltered = self.history_query.trim().is_empty() && self.history_filter == "全部";

        ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
            ui.row()
                .w_fill()
                .h(88)
                .px(28)
                .items_center()
                .children(|ui| {
                    ui.column().w_fill().gap(6).children(|ui| {
                        ui.text("生成记录")
                            .font_semibold()
                            .text_size(24)
                            .line_height(30)
                            .text_color(TEXT);
                        ui.text(format!(
                            "共 {} 个批次 · 当前显示 {} 个 · 本地离线保存",
                            counts[0],
                            records.len()
                        ))
                        .text_size(13)
                        .line_height(18)
                        .text_color(SUBTEXT)
                        .line_clamp(1)
                        .w_fill();
                    });
                    ui.with_theme(control_theme, |ui| {
                        ui.text_input(&mut self.history_query)
                            .placeholder("搜索提示词、模型或接口…")
                            .icon(IconName::Search)
                            .w(320);
                    });
                });
            ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);

            ui.row()
                .w_fill()
                .h(58)
                .px(28)
                .items_center()
                .children(|ui| {
                    ui.row()
                        .h(36)
                        .p(3)
                        .gap(2)
                        .rounded(9)
                        .bg(SURFACE)
                        .border(1, BORDER)
                        .items_center()
                        .children(|ui| {
                            for (idx, label) in
                                ["全部", "已完成", "进行中", "收藏"].iter().enumerate()
                            {
                                let active = self.history_filter == *label;
                                let text = format!("{label} {}", counts[idx]);
                                let clicked = if active {
                                    ui.with_theme(filter_active, |ui| {
                                        ui.button(text)
                                            .variant(cpui::ButtonVariant::Secondary)
                                            .small()
                                            .w(88)
                                            .clicked()
                                    })
                                } else {
                                    ui.with_theme(filter_idle, |ui| {
                                        ui.button(text).ghost().small().w(88).clicked()
                                    })
                                };
                                if clicked {
                                    selected_filter = (*label).to_string();
                                }
                            }
                        });
                    ui.spacer();
                    ui.text("点击封面查看原图 · 数据保存在本地")
                        .text_size(12)
                        .text_color(SUBTEXT.alpha(0.85));
                });

            ui.column().w_fill().h_fill().px(28).pb(24).children(|ui| {
                if records.is_empty() {
                    ui.column()
                        .w_fill()
                        .h_fill()
                        .gap(10)
                        .rounded(12)
                        .bg(SURFACE)
                        .items_center()
                        .justify_center()
                        .children(|ui| {
                            ui.icon(if is_unfiltered {
                                IconName::Clock
                            } else {
                                IconName::Search
                            })
                            .size(32)
                            .text_color(SUBTEXT);
                            ui.text(if is_unfiltered {
                                "还没有本地生成记录"
                            } else {
                                "没有符合条件的记录"
                            })
                            .font_semibold()
                            .text_size(16)
                            .text_color(TEXT);
                            ui.text(if is_unfiltered {
                                "在工作台生成图片后，批次结果会自动保存到这里"
                            } else {
                                "可以清空搜索词或切换其他筛选条件试试"
                            })
                            .text_size(13)
                            .text_color(SUBTEXT);
                            ui.row().pt(10).items_center().gap(10).children(|ui| {
                                if !is_unfiltered
                                    && ui.with_theme(btn_theme, |ui| {
                                        ui.button("清除筛选与搜索")
                                            .variant(cpui::ButtonVariant::Secondary)
                                            .clicked()
                                    })
                                {
                                    clear_query_and_filter = true;
                                }
                                if ui.with_theme(btn_theme, |ui| {
                                    ui.button("前往工作台")
                                        .icon(IconName::Sparkle)
                                        .primary()
                                        .clicked()
                                }) {
                                    go_studio = true;
                                }
                            });
                        });
                } else {
                    let win_w = ui.window_size().0;
                    let cols: usize = if win_w >= 1280.0 {
                        4
                    } else if win_w >= 960.0 {
                        3
                    } else {
                        2
                    };
                    let col_w =
                        (win_w - 56.0 - (cols.saturating_sub(1)) as f32 * 16.0) / cols as f32;
                    let img_box_w = (col_w - 20.0).max(140.0);
                    let img_h = 176.0;
                    let card_h = 336.0;

                    ui.scroll().w_fill().h_fill().pt(4).children(|ui| {
                        ui.grid_cols(cols as u32).w_fill().gap(16).children(|ui| {
                            for (index, record) in records.iter().enumerate() {
                                let image = previews[index].as_ref();
                                let (status_label, status_color) = match record.status.as_str() {
                                    "succeeded" => ("已完成", GREEN),
                                    "pending" | "processing" => ("进行中", ACCENT),
                                    _ => ("已记录", SUBTEXT),
                                };
                                ui.column()
                                    .w_fill()
                                    .h(card_h)
                                    .gap(0)
                                    .rounded(12)
                                    .bg(SURFACE)
                                    .border(1, BORDER)
                                    .hover(|s| s.border(1, ACCENT.alpha(0.4)))
                                    .overflow_hidden()
                                    .children(|ui| {
                                        let (_, cover_resp) = ui
                                            .column()
                                            .w_fill()
                                            .h(img_h)
                                            .mx(10)
                                            .mt(10)
                                            .rounded(8)
                                            .bg(Color::hex(0x0E0F12))
                                            .items_center()
                                            .justify_center()
                                            .overflow_hidden()
                                            .children_with_response(|ui| {
                                                if let Some(image) = image {
                                                    let (dw, dh) =
                                                        fit_image_size(image, img_box_w, img_h);
                                                    ui.image(image).size(dw, dh).alt("批次封面");
                                                } else {
                                                    ui.icon(IconName::Image)
                                                        .size(32)
                                                        .text_color(SUBTEXT);
                                                }
                                            });
                                        if image.is_some() {
                                            if cover_resp.hovered() {
                                                ui.set_cursor(cpui::CursorIcon::Pointer);
                                            }
                                            if cover_resp.clicked() {
                                                preview_index = Some(index);
                                            }
                                        }

                                        ui.column()
                                            .w_fill()
                                            .h(card_h - img_h - 10.0)
                                            .px(14)
                                            .pt(12)
                                            .pb(12)
                                            .gap(0)
                                            .children(|ui| {
                                                ui.column()
                                                    .w_fill()
                                                    .h(40)
                                                    .overflow_hidden()
                                                    .children(|ui| {
                                                        ui.text(&record.prompt)
                                                            .font_semibold()
                                                            .text_size(14)
                                                            .line_height(20)
                                                            .text_color(TEXT)
                                                            .line_clamp(2)
                                                            .w_fill();
                                                    });
                                                ui.row()
                                                    .w_fill()
                                                    .h(18)
                                                    .mt(8)
                                                    .items_center()
                                                    .gap(8)
                                                    .children(|ui| {
                                                        ui.column()
                                                            .w_fill()
                                                            .h(18)
                                                            .overflow_hidden()
                                                            .children(|ui| {
                                                                ui.text(format!(
                                                                    "{} · {}",
                                                                    record.provider, record.model
                                                                ))
                                                                .text_size(12)
                                                                .line_height(18)
                                                                .text_color(SUBTEXT)
                                                                .line_clamp(1)
                                                                .w_fill();
                                                            });
                                                        ui.text(format!("{} 张", record.quantity))
                                                            .text_size(12)
                                                            .line_height(18)
                                                            .text_color(SUBTEXT);
                                                    });
                                                ui.spacer();
                                                ui.column()
                                                    .w_fill()
                                                    .h(41)
                                                    .gap(0)
                                                    .children(|ui| {
                                                        ui.row()
                                                            .w_fill()
                                                            .h(1)
                                                            .bg(BORDER.alpha(0.6));
                                                        ui.row()
                                                            .w_fill()
                                                            .h(30)
                                                            .mt(10)
                                                            .items_center()
                                                            .gap(8)
                                                            .children(|ui| {
                                                                ui.row()
                                                                    .gap(5)
                                                                    .items_center()
                                                                    .children(|ui| {
                                                                        ui.column()
                                                                            .size(6, 6)
                                                                            .rounded(3)
                                                                            .bg(status_color);
                                                                        ui.text(status_label)
                                                                            .text_size(12)
                                                                            .line_height(16)
                                                                            .text_color(
                                                                                status_color,
                                                                            );
                                                                        ui.text(format!(
                                                                            "· {}",
                                                                            format_history_time(
                                                                                &record.created_at
                                                                            )
                                                                        ))
                                                                        .text_size(12)
                                                                        .line_height(16)
                                                                        .text_color(SUBTEXT);
                                                                    });
                                                                ui.spacer();
                                                                ui.row()
                                                                    .items_center()
                                                                    .gap(4)
                                                                    .children(|ui| {
                                                                        let mut fav_theme =
                                                                            btn_theme;
                                                                        fav_theme.foreground =
                                                                            if record.favorite {
                                                                                WARNING_COLOR
                                                                            } else {
                                                                                SUBTEXT
                                                                            };
                                                                        if ui.with_theme(
                                                                            fav_theme,
                                                                            |ui| {
                                                                                ui.button("收藏")
                                                                                    .icon(
                                                                                        IconName::Star,
                                                                                    )
                                                                                    .icon_only()
                                                                                    .ghost()
                                                                                    .small()
                                                                                    .tooltip(
                                                                                        if record
                                                                                            .favorite
                                                                                        {
                                                                                            "取消收藏"
                                                                                        } else {
                                                                                            "加入收藏"
                                                                                        },
                                                                                    )
                                                                                    .clicked()
                                                                            },
                                                                        ) {
                                                                            favorite_index =
                                                                                Some(index);
                                                                        }
                                                                        if ui.with_theme(
                                                                            btn_theme,
                                                                            |ui| {
                                                                                ui.button("放入画布")
                                                                                    .icon(IconName::PanelRight)
                                                                                    .icon_only()
                                                                                    .ghost()
                                                                                    .small()
                                                                                    .tooltip("将该批次放入画布")
                                                                                    .clicked()
                                                                            },
                                                                        ) {
                                                                            canvas_batch_index =
                                                                                Some(index);
                                                                        }
                                                                        if ui.with_theme(
                                                                            btn_theme,
                                                                            |ui| {
                                                                                ui.button("复用")
                                                                                    .primary()
                                                                                    .small()
                                                                                    .clicked()
                                                                            },
                                                                        ) {
                                                                            reuse_index =
                                                                                Some(index);
                                                                        }
                                                                    });
                                                            });
                                                    });
                                            });
                                    });
                            }
                        });
                    });
                }
            });
        });

        if selected_filter != self.history_filter {
            self.history_filter = selected_filter;
        }
        if clear_query_and_filter {
            self.history_query.clear();
            self.history_filter = "全部".into();
        }
        if go_studio {
            self.page = Page::Studio;
        }
        if let Some(index) = favorite_index
            && let Some(record) = records.get(index)
        {
            self.db.set_history_favorite(&record.id, !record.favorite);
        }
        if let Some(index) = preview_index
            && let (Some(record), Some(Some(image))) = (records.get(index), previews.get(index))
        {
            self.preview_item = Some((image.clone(), short_label(&record.prompt, 48)));
            self.raise_windows.push(preview_window_id());
        }
        if let Some(index) = canvas_batch_index
            && let Some(record) = records.get(index)
        {
            let mut paths = self.db.batch_asset_paths(&record.id);
            if paths.is_empty()
                && let Some(path) = &record.asset_path
                && path.is_file()
            {
                paths.push(path.clone());
            }
            self.put_paths_on_canvas(&paths, &short_label(&record.prompt, 12));
        }
        if let Some(index) = reuse_index
            && let Some(record) = records.get(index)
        {
            self.prompt = record.prompt.clone();
            self.model = record.model.clone();
            match record.quantity {
                1..=3 => self.quantity = format!("{} 张", record.quantity),
                5 => self.quantity = "5 张".into(),
                _ => {
                    self.quantity = "自定义".into();
                    self.custom_quantity = record.quantity.clamp(1, 10).to_string();
                }
            }
            self.channel = record.provider.clone();
            self.save();
            self.page = Page::Studio;
        }
    }

    fn begin_template_editor(&mut self, index: Option<usize>) {
        self.begin_template_editor_from(index, cpui::Window::MAIN);
    }

    /// 从指定父窗口打开模板编辑器：父窗口保持打开并显示在下层，本窗口错层叠放在其父窗口上方。
    fn begin_template_editor_from(&mut self, index: Option<usize>, parent: cpui::Window) {
        let was_open = self.show_prompt_editor;
        self.editing_template = index;
        if let Some(template) = index.and_then(|i| self.store.state.templates.get(i)) {
            self.template_name = template.name.clone();
            self.template_prompt = template.prompt.clone();
            self.template_category = template.category.clone();
        } else {
            self.editing_template = None;
            self.template_name.clear();
            self.template_prompt.clear();
            let preferred_category = if parent == template_picker_window_id() {
                &self.picker_category
            } else {
                &self.prompt_category
            };
            self.template_category = self
                .store
                .state
                .prompt_categories
                .iter()
                .find(|category| **category == *preferred_category)
                .or_else(|| self.store.state.prompt_categories.first())
                .cloned()
                .unwrap_or_else(|| "未分类".into());
        }
        if !was_open {
            self.template_editor_parent = parent;
        }
        self.show_prompt_editor = true;
        self.raise_windows.push(template_editor_window_id());
    }

    fn use_template(&mut self, index: usize) {
        if let Some(template) = self.store.state.templates.get(index) {
            self.prompt = template.prompt.clone();
            self.save();
            self.page = Page::Studio;
        }
    }

    fn open_category_form(&mut self, edit: Option<&str>) {
        self.open_category_form_from(edit, cpui::Window::MAIN);
    }

    fn open_category_form_from(&mut self, edit: Option<&str>, parent: cpui::Window) {
        if !self.category_form_open {
            self.category_form_parent = parent;
        }
        self.category_form_open = true;
        self.category_error = None;
        match edit {
            Some(old_name) => {
                self.category_edit_target = Some(old_name.to_string());
                self.category_input = old_name.to_string();
            }
            None => {
                self.category_edit_target = None;
                self.category_input.clear();
            }
        }
        self.raise_windows.push(category_form_window_id());
    }

    fn submit_category_form(&mut self) {
        let name = self.category_input.trim().to_string();
        let result = match self.category_edit_target.clone() {
            Some(old_name) if old_name == name => Ok(()),
            Some(old_name) => self.rename_prompt_category(&old_name, &name),
            None => self.add_prompt_category(&name),
        };
        match result {
            Ok(()) => {
                let from_editor = self.category_form_parent == template_editor_window_id();
                self.category_form_open = false;
                self.category_edit_target = None;
                self.category_input.clear();
                self.category_error = None;
                self.category_form_parent = cpui::Window::MAIN;
                if from_editor {
                    // 从模板编辑器内新增/重命名分类后，编辑器分类下拉自动选中该分类。
                    self.template_category = name;
                }
            }
            Err(message) => {
                self.category_error = Some(message);
            }
        }
    }

    fn add_prompt_category(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("请输入分类名称".into());
        }
        if name == ALL_TEMPLATES_CATEGORY {
            return Err("「全部模板」为系统保留名称".into());
        }
        if self.store.state.prompt_categories.iter().any(|c| c == name) {
            return Err("该分类已存在".into());
        }
        self.store.state.prompt_categories.push(name.to_string());
        if self.category_form_parent == cpui::Window::MAIN {
            self.prompt_category = name.to_string();
        }
        self.store.persist();
        Ok(())
    }

    fn rename_prompt_category(&mut self, old_name: &str, new_name: &str) -> Result<(), String> {
        let new_name = new_name.trim();
        if new_name.is_empty() {
            return Err("请输入分类名称".into());
        }
        if new_name == ALL_TEMPLATES_CATEGORY {
            return Err("「全部模板」为系统保留名称".into());
        }
        if old_name != new_name
            && self
                .store
                .state
                .prompt_categories
                .iter()
                .any(|c| c == new_name)
        {
            return Err("该分类已存在".into());
        }
        let mut found = false;
        for category in &mut self.store.state.prompt_categories {
            if category == old_name {
                *category = new_name.to_string();
                found = true;
            }
        }
        if !found {
            return Err("分类不存在".into());
        }
        for template in &mut self.store.state.templates {
            if template.category == old_name {
                template.category = new_name.to_string();
            }
        }
        if self.prompt_category == old_name {
            self.prompt_category = new_name.to_string();
        }
        if self.picker_category == old_name {
            self.picker_category = new_name.to_string();
        }
        if self.template_category == old_name {
            self.template_category = new_name.to_string();
        }
        self.store.persist();
        Ok(())
    }

    fn delete_prompt_category(&mut self, name: &str) {
        self.store.state.prompt_categories.retain(|c| c != name);
        if self.store.state.prompt_categories.is_empty() && !self.store.state.templates.is_empty() {
            self.store.state.prompt_categories.push("未分类".into());
        }
        let fallback = self
            .store
            .state
            .prompt_categories
            .first()
            .cloned()
            .unwrap_or_default();
        for template in &mut self.store.state.templates {
            if template.category == name {
                template.category = fallback.clone();
            }
        }
        if self.prompt_category == name {
            self.prompt_category = ALL_TEMPLATES_CATEGORY.into();
        }
        if self.picker_category == name {
            self.picker_category = ALL_TEMPLATES_CATEGORY.into();
        }
        if self.template_category == name {
            self.template_category = fallback;
        }
        self.store.persist();
    }

    fn request_delete(&mut self, target: DeleteTarget) {
        if target == DeleteTarget::CanvasSelection && self.canvas_scene.selected_ids.is_empty() {
            return;
        }
        self.confirm_parent = match target {
            DeleteTarget::Channel(_) | DeleteTarget::ChannelModel { .. } => settings_window_id(),
            DeleteTarget::Category(_) | DeleteTarget::Template(_) => {
                if self.show_template {
                    template_picker_window_id()
                } else {
                    cpui::Window::MAIN
                }
            }
            DeleteTarget::CanvasSelection => cpui::Window::MAIN,
        };
        self.pending_delete = Some(target);
        self.raise_windows.push(confirm_dialog_window_id());
    }

    fn delete_prompt_template_by_id(&mut self, id: &str) {
        if let Some(index) = self
            .store
            .state
            .templates
            .iter()
            .position(|template| template.id == id)
        {
            self.store.state.templates.remove(index);
            self.store.persist();
        }
    }

    fn delete_channel_by_id(&mut self, id: &str) {
        let Some(index) = self
            .store
            .state
            .channels
            .iter()
            .position(|channel| channel.id == id)
        else {
            return;
        };
        let removed = self.store.state.channels.remove(index);
        if self.channel == removed.name {
            self.channel = self
                .store
                .state
                .channels
                .first()
                .map(|channel| channel.name.clone())
                .unwrap_or_default();
        }
        if self.key_channel_id == id {
            self.show_key_dialog = false;
            self.key_value.clear();
        }
        self.normalize_model_for_channel();
        self.normalize_resolution_for_channel();
        self.settings_notice = Some(format!("已删除接口：{}", removed.name));
        self.save();
    }

    fn delete_channel_model(&mut self, channel_id: &str, model: &str) {
        let Some(index) = self
            .store
            .state
            .channels
            .iter()
            .position(|channel| channel.id == channel_id)
        else {
            return;
        };
        let current = self.store.state.channels[index].available_models();
        if current.len() <= 1 {
            self.settings_notice = Some("每个接口至少需要保留一个模型".into());
            return;
        }
        let remaining: Vec<String> = current.into_iter().filter(|item| item != model).collect();
        if remaining.is_empty() {
            return;
        }
        let channel = &mut self.store.state.channels[index];
        channel.models = remaining;
        channel.model = channel.default_model();
        let channel_name = channel.name.clone();
        let fallback_model = channel.default_model();
        if self.channel == channel_name && self.model == model {
            self.model = fallback_model;
        }
        self.settings_notice = Some(format!("已从「{channel_name}」移除模型：{model}"));
        self.save();
    }

    fn confirm_delete_details(&self) -> Option<(String, String)> {
        match self.pending_delete.as_ref()? {
            DeleteTarget::Category(name) => {
                let fallback = self
                    .store
                    .state
                    .prompt_categories
                    .iter()
                    .find(|c| *c != name)
                    .cloned()
                    .unwrap_or_else(|| "未分类".into());
                let count = self
                    .store
                    .state
                    .templates
                    .iter()
                    .filter(|t| &t.category == name)
                    .count();
                Some((
                    format!("确定删除分类「{name}」吗？"),
                    format!(
                        "该分类下的 {count} 个提示词模板不会被删除，将自动移入「{fallback}」分类。"
                    ),
                ))
            }
            DeleteTarget::Template(id) => {
                let template = self.store.state.templates.iter().find(|t| &t.id == id)?;
                Some((
                    format!("确定删除模板「{}」吗？", template.name),
                    "该提示词模板将被永久删除，此操作无法撤销。".into(),
                ))
            }
            DeleteTarget::Channel(id) => {
                let channel = self.store.state.channels.iter().find(|c| &c.id == id)?;
                Some((
                    format!("确定删除接口「{}」吗？", channel.name),
                    "该接口的配置将从列表中移除；若它是当前默认接口，将自动切换到剩余的第一个接口。".into(),
                ))
            }
            DeleteTarget::ChannelModel { channel_id, model } => {
                let channel = self
                    .store
                    .state
                    .channels
                    .iter()
                    .find(|channel| &channel.id == channel_id)?;
                Some((
                    format!("确定移除模型「{model}」吗？"),
                    format!(
                        "该模型将从接口「{}」的模型列表中移除；若它是当前模型，将自动切换到其他已配置模型。",
                        channel.name
                    ),
                ))
            }
            DeleteTarget::CanvasSelection => {
                let count = self.canvas_scene.selected_ids.len();
                if count == 0 {
                    return None;
                }
                Some((
                    format!("确定删除画布中选中的 {count} 个节点吗？"),
                    "原图文件会保留在本地，不会从磁盘删除；删除后可通过撤销（⌘Z）恢复。".into(),
                ))
            }
        }
    }

    fn perform_pending_delete(&mut self) {
        match self.pending_delete.take() {
            Some(DeleteTarget::Category(name)) => self.delete_prompt_category(&name),
            Some(DeleteTarget::Template(id)) => self.delete_prompt_template_by_id(&id),
            Some(DeleteTarget::Channel(id)) => self.delete_channel_by_id(&id),
            Some(DeleteTarget::ChannelModel { channel_id, model }) => {
                self.delete_channel_model(&channel_id, &model);
            }
            Some(DeleteTarget::CanvasSelection) if !self.canvas_scene.selected_ids.is_empty() => {
                let before = self.canvas_scene.clone();
                self.canvas_scene.remove_selection();
                self.commit_canvas_change(before);
            }
            Some(DeleteTarget::CanvasSelection) | None => {}
        }
    }

    fn save_template_editor(&mut self) -> bool {
        let name = self.template_name.trim().to_string();
        let prompt = self.template_prompt.trim().to_string();
        if name.is_empty() || prompt.is_empty() {
            return false;
        }
        let mut category = self.template_category.trim().to_string();
        if category.is_empty() || category == ALL_TEMPLATES_CATEGORY {
            category = self
                .store
                .state
                .prompt_categories
                .first()
                .cloned()
                .unwrap_or_else(|| "未分类".into());
        }
        if !self.store.state.prompt_categories.contains(&category) {
            self.store.state.prompt_categories.push(category.clone());
        }
        let existing_index = self
            .editing_template
            .filter(|index| *index < self.store.state.templates.len());
        let template = PromptTemplate {
            id: existing_index
                .map(|index| self.store.state.templates[index].id.clone())
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
            name,
            prompt,
            category: category.clone(),
        };
        let saved_id = template.id.clone();
        if let Some(index) = existing_index {
            self.store.state.templates[index] = template;
        } else {
            // 新建模板置顶插入，让下层选择模板列表/提示词库无需滚动即可立即看到。
            self.store.state.templates.insert(0, template);
        }
        self.store.persist();
        self.show_prompt_editor = false;
        self.editing_template = None;
        if self.show_template {
            // 下层选择模板窗口仍开着：若当前筛选分类不包含刚保存的模板，自动切到其所在分类保证可见。
            if self.picker_category != ALL_TEMPLATES_CATEGORY && self.picker_category != category {
                self.picker_category = category.clone();
            }
            self.picker_highlight_id = Some(saved_id);
            self.picker_highlight_until = Some(Instant::now() + Duration::from_secs(6));
        }
        if self.page == Page::Prompts
            && self.prompt_category != ALL_TEMPLATES_CATEGORY
            && self.prompt_category != category
        {
            self.prompt_category = category;
        }
        true
    }

    fn draw_projects(&mut self, ui: &mut Ui<'_>) {
        let mut btn_theme = settings_button_theme(ui.theme());
        btn_theme.radius = 8.0;
        btn_theme.control_height = 36.0;
        btn_theme.control_height_sm = 34.0;

        let entries = self.store.state.canvas_projects.clone();
        let mut project_cards = Vec::new();
        for entry in entries {
            let dir = PathBuf::from(&entry.dir);
            let manifest = read_project_file(&dir).ok();
            let name = manifest
                .as_ref()
                .map(|file| file.name.clone())
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| entry.name.clone());
            let updated_at = manifest
                .as_ref()
                .map(|file| file.updated_at.as_str())
                .filter(|value| !value.is_empty())
                .unwrap_or(entry.updated_at.as_str())
                .to_string();
            let cover = manifest
                .as_ref()
                .and_then(|file| {
                    file.scene
                        .nodes
                        .iter()
                        .filter(|node| !node.collapsed)
                        .chain(file.scene.nodes.iter())
                        .find_map(|node| {
                            let rel = file.assets.get(node.asset_index)?;
                            let path = if Path::new(rel).is_absolute() {
                                PathBuf::from(rel)
                            } else if is_safe_relative_asset(rel) {
                                dir.join(rel)
                            } else {
                                return None;
                            };
                            path.is_file().then_some(path)
                        })
                })
                .and_then(|path| self.project_cover_bitmap(&path));
            let available = manifest.is_some();
            project_cards.push((dir, name, updated_at, cover, available));
        }

        let mut open_create = false;
        let mut open_import = false;
        let mut open_dir: Option<PathBuf> = None;
        let mut notice_dismiss = false;

        ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
            ui.scroll()
                .w_fill()
                .h_fill()
                .px(44)
                .pt(32)
                .pb(40)
                .children(|ui| {
                    ui.column().w_fill().gap(0).children(|ui| {
                        ui.row().w_fill().items_center().gap(20).children(|ui| {
                            ui.column().w_fill().gap(8).children(|ui| {
                                ui.text("WORKSPACE")
                                    .text_size(12)
                                    .font_semibold()
                                    .text_color(SUBTEXT);
                                ui.text("项目")
                                    .font_semibold()
                                    .text_size(34)
                                    .text_color(TEXT);
                                ui.text("管理你的画布项目与创作素材，每个项目独立保存在所选目录")
                                    .text_size(14)
                                    .text_color(SUBTEXT);
                            });
                            ui.row().gap(10).items_center().children(|ui| {
                                if ui.with_theme(btn_theme, |ui| {
                                    ui.button("导入项目")
                                        .icon(IconName::FolderOpen)
                                        .outline()
                                        .clicked()
                                }) {
                                    open_import = true;
                                }
                                if ui.with_theme(btn_theme, |ui| {
                                    ui.button("新建项目")
                                        .icon(IconName::Plus)
                                        .primary()
                                        .clicked()
                                }) {
                                    open_create = true;
                                }
                            });
                        });
                        ui.column().w_fill().pt(24).pb(26).children(|ui| {
                            ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                        });

                        if let Some(notice) = self.project_page_notice.clone() {
                            ui.row()
                                .w_fill()
                                .p(12)
                                .mb(20)
                                .rounded(10)
                                .bg(PANEL)
                                .border(1, BORDER)
                                .items_center()
                                .gap(12)
                                .children(|ui| {
                                    ui.icon(IconName::Info).size(16).text_color(WARNING_COLOR);
                                    ui.text(&notice)
                                        .text_size(13)
                                        .text_color(TEXT)
                                        .w_fill()
                                        .line_clamp(2);
                                    if ui.with_theme(btn_theme, |ui| {
                                        ui.button("知道了").ghost().small().clicked()
                                    }) {
                                        notice_dismiss = true;
                                    }
                                });
                        }

                        ui.flow().w_fill().gap(24).children(|ui| {
                            // 首张卡片：新建项目
                            let (_, new_resp) =
                                ui.column()
                                    .w(232)
                                    .p(10)
                                    .gap(0)
                                    .rounded(12)
                                    .bg(SURFACE)
                                    .border(1, BORDER)
                                    .children_with_response(|ui| {
                                        ui.column()
                                            .w_fill()
                                            .h(174)
                                            .rounded(8)
                                            .bg(PANEL)
                                            .border(1, SUBTEXT.alpha(0.45))
                                            .border_dashed()
                                            .items_center()
                                            .justify_center()
                                            .children(|ui| {
                                                ui.icon(IconName::Plus)
                                                    .size(30)
                                                    .text_color(SUBTEXT);
                                            });
                                        ui.column().w_fill().px(4).pt(12).pb(8).gap(6).children(
                                            |ui| {
                                                ui.text("新建项目")
                                                    .font_semibold()
                                                    .text_size(14)
                                                    .text_color(TEXT);
                                                ui.text("从空白画布开始")
                                                    .text_size(12)
                                                    .text_color(SUBTEXT);
                                            },
                                        );
                                    });
                            if new_resp.hovered() {
                                ui.set_cursor(cpui::CursorIcon::Pointer);
                            }
                            if new_resp.clicked() {
                                open_create = true;
                            }

                            for (dir, name, updated_at, cover, available) in &project_cards {
                                let subtitle = if *available {
                                    format!("更新于 {}", format_project_date(updated_at))
                                } else {
                                    "项目目录不可用".to_string()
                                };
                                let (_, card_resp) = ui
                                    .column()
                                    .w(232)
                                    .p(10)
                                    .gap(0)
                                    .rounded(12)
                                    .bg(SURFACE)
                                    .border(1, BORDER)
                                    .children_with_response(|ui| {
                                        ui.column()
                                            .w_fill()
                                            .h(174)
                                            .rounded(8)
                                            .bg(Color::hex(0x0E0F12))
                                            .border(1, BORDER)
                                            .items_center()
                                            .justify_center()
                                            .children(|ui| {
                                                if let Some(bitmap) = cover {
                                                    let (dw, dh) =
                                                        fit_image_size(bitmap, 210.0, 172.0);
                                                    ui.image(bitmap).size(dw, dh).alt("项目封面");
                                                } else {
                                                    ui.icon(IconName::Image).size(36).text_color(
                                                        SUBTEXT.alpha(if *available {
                                                            0.55
                                                        } else {
                                                            0.25
                                                        }),
                                                    );
                                                }
                                            });
                                        ui.column().w_fill().px(4).pt(12).pb(8).gap(6).children(
                                            |ui| {
                                                ui.text(name)
                                                    .font_semibold()
                                                    .text_size(14)
                                                    .text_color(if *available {
                                                        TEXT
                                                    } else {
                                                        SUBTEXT
                                                    })
                                                    .line_clamp(1);
                                                ui.text(&subtitle)
                                                    .text_size(12)
                                                    .text_color(SUBTEXT);
                                            },
                                        );
                                    });
                                if card_resp.hovered() {
                                    ui.set_cursor(cpui::CursorIcon::Pointer);
                                }
                                if card_resp.clicked() {
                                    open_dir = Some(dir.clone());
                                }
                            }
                        });
                    });
                });
        });

        if notice_dismiss {
            self.project_page_notice = None;
        }
        if open_create {
            self.open_project_form(ProjectFormMode::Create);
        }
        if open_import {
            self.open_project_form(ProjectFormMode::Import);
        }
        if let Some(dir) = open_dir {
            match self.import_or_open_canvas_project(&dir) {
                Ok(()) => {
                    self.project_page_notice = None;
                }
                Err(error) => {
                    self.project_page_notice = Some(error);
                }
            }
        }
    }

    fn draw_project_form_window(&mut self, ui: &mut Ui<'_>) {
        if !self.show_project_form {
            ui.close_window();
            return;
        }
        use cpui::FileDialogOutcome;
        match ui.file_dialog_outcome("project-form-folder") {
            Some(FileDialogOutcome::Chosen([path])) => {
                self.project_dir_input = path.to_string_lossy().into_owned();
                self.project_form_error = None;
            }
            Some(FileDialogOutcome::Unavailable) => {
                self.project_form_error =
                    Some("当前系统无法打开目录选择框，请直接在输入框中填写目录路径".into());
            }
            _ => {}
        }
        let create = self.project_form_mode == ProjectFormMode::Create;
        ui.set_title(if create {
            "新建项目"
        } else {
            "导入项目"
        });
        let can_submit = !self.project_dir_input.trim().is_empty()
            && (!create || !self.project_name_input.trim().is_empty());

        let input_theme = dialog_input_theme(ui.theme());
        let button_theme = dialog_button_theme(ui.theme());

        if ui.key_pressed(Key::Escape) {
            self.show_project_form = false;
            self.project_form_error = None;
            ui.close_window();
            return;
        }

        let mut close_requested = false;
        let mut pick_folder = false;
        let mut submit_requested = false;

        ui.column()
            .w_fill()
            .h_fill()
            .gap(0)
            .bg(SURFACE)
            .children(|ui| {
                ui.column().w_fill().h_fill().p(22).gap(14).children(|ui| {
                    if create {
                        ui.column().w_fill().gap(8).children(|ui| {
                            ui.text("项目名称").text_size(13).text_color(TEXT);
                            ui.with_theme(input_theme, |ui| {
                                ui.text_input(&mut self.project_name_input)
                                    .placeholder("请输入项目名称")
                                    .autofocus()
                                    .w_fill();
                            });
                        });
                    }
                    ui.column().w_fill().gap(8).children(|ui| {
                        ui.text(if create {
                            "保存目录（必须为空目录）"
                        } else {
                            "项目目录（需包含 project.json）"
                        })
                        .text_size(13)
                        .text_color(TEXT);
                        ui.row().w_fill().gap(10).items_center().children(|ui| {
                            if ui.with_theme(input_theme, |ui| {
                                ui.text_input(&mut self.project_dir_input)
                                    .placeholder(if create {
                                        "选择或输入一个空文件夹路径"
                                    } else {
                                        "选择或输入已有项目所在文件夹路径"
                                    })
                                    .w_fill()
                                    .submitted()
                            }) {
                                submit_requested = true;
                            }
                            if ui.with_theme(button_theme, |ui| {
                                ui.button("选择目录…")
                                    .icon(IconName::FolderOpen)
                                    .outline()
                                    .clicked()
                            }) {
                                pick_folder = true;
                            }
                        });
                    });
                    ui.text(if create {
                        "项目信息保存在该目录的 project.json 中，后续生成的图片保存到 assets/ 子目录。"
                    } else {
                        "导入后无需移动文件，后续生成的图片与画布修改都会直接保存到该项目目录。"
                    })
                    .text_size(12)
                    .text_color(SUBTEXT)
                    .w_fill()
                    .line_clamp(2);
                    if let Some(error) = self.project_form_error.clone() {
                        ui.row()
                            .w_fill()
                            .p(10)
                            .rounded(8)
                            .bg(PANEL)
                            .border(1, WARNING_COLOR.alpha(0.4))
                            .children(|ui| {
                                ui.text(error)
                                    .text_size(12)
                                    .text_color(WARNING_COLOR)
                                    .w_fill();
                            });
                    }
                });
                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                ui.row()
                    .w_fill()
                    .h(64)
                    .px(22)
                    .items_center()
                    .justify_end()
                    .gap(10)
                    .bg(SURFACE)
                    .children(|ui| {
                        if ui.with_theme(button_theme, |ui| {
                            ui.button("取消").outline().w(84).clicked()
                        }) {
                            close_requested = true;
                        }
                        if ui.with_theme(button_theme, |ui| {
                            ui.button(if create { "创建并打开" } else { "导入并打开" })
                                .icon(IconName::Check)
                                .primary()
                                .w(132)
                                .disabled(!can_submit)
                                .clicked()
                        }) {
                            submit_requested = true;
                        }
                    });
            });

        if pick_folder {
            ui.show_file_dialog(
                "project-form-folder",
                FileDialog::open_folder().title(if create {
                    "选择空目录作为项目保存位置"
                } else {
                    "选择要导入的项目目录"
                }),
            );
        }
        if close_requested {
            self.show_project_form = false;
            self.project_form_error = None;
            ui.close_window();
            return;
        }
        if submit_requested && can_submit {
            let dir = PathBuf::from(self.project_dir_input.trim());
            let result = if create {
                let name = self.project_name_input.clone();
                self.create_canvas_project(&name, &dir)
            } else {
                self.import_or_open_canvas_project(&dir)
            };
            match result {
                Ok(()) => {
                    ui.close_window();
                }
                Err(error) => {
                    self.project_form_error = Some(error);
                }
            }
        }
    }

    fn draw_prompts(&mut self, ui: &mut Ui<'_>) {
        let mut category = self.prompt_category.clone();
        if category != ALL_TEMPLATES_CATEGORY
            && !self.store.state.prompt_categories.contains(&category)
        {
            category = ALL_TEMPLATES_CATEGORY.into();
        }
        let mut btn_theme = settings_button_theme(ui.theme());
        btn_theme.radius = 8.0;
        btn_theme.control_height = 34.0;
        btn_theme.control_height_sm = 32.0;
        let mut control_theme = settings_control_theme(ui.theme());
        control_theme.radius = 8.0;
        control_theme.border = BORDER;
        control_theme.surface = PANEL;

        let total_count = self.store.state.templates.len();
        let sidebar_categories = self.store.state.prompt_categories.clone();

        ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
            ui.row()
                .w_fill()
                .h(92)
                .px(28)
                .items_center()
                .children(|ui| {
                    ui.column().gap(5).children(|ui| {
                        ui.text("提示词库")
                            .font_semibold()
                            .text_size(24)
                            .text_color(TEXT);
                        ui.text("标题 · 分类 · 内容，一键复用到工作台")
                            .text_size(13)
                            .text_color(SUBTEXT);
                    });
                    ui.spacer();
                    if ui.with_theme(btn_theme, |ui| {
                        ui.button("新建模板")
                            .icon(IconName::Plus)
                            .primary()
                            .clicked()
                    }) {
                        self.begin_template_editor(None);
                    }
                });
            ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);

            ui.row().w_fill().h_fill().gap(0).children(|ui| {
                let mut open_add = false;
                let mut select_category: Option<String> = None;
                let mut edit_category: Option<String> = None;
                let mut delete_category: Option<String> = None;

                ui.column()
                    .w(252)
                    .h_fill()
                    .px(12)
                    .pt(18)
                    .pb(16)
                    .gap(8)
                    .bg(SURFACE)
                    .children(|ui| {
                        ui.row()
                            .w_fill()
                            .h(28)
                            .pb(6)
                            .justify_center()
                            .items_center()
                            .children(|ui| {
                                ui.text("分类")
                                    .text_size(17)
                                    .font_semibold()
                                    .text_color(TEXT);
                            });

                        ui.scroll().w_fill().h_fill().gap(0).children(|ui| {
                            if prompt_category_row(
                                ui,
                                IconName::Layers,
                                ALL_TEMPLATES_CATEGORY,
                                category == ALL_TEMPLATES_CATEGORY,
                                Some(total_count),
                                false,
                            )
                            .0
                            {
                                select_category = Some(ALL_TEMPLATES_CATEGORY.into());
                            }
                            ui.row().w_fill().px(6).py(5).children(|ui| {
                                ui.column().w_fill().h(1).bg(SUBTEXT.alpha(0.14));
                            });
                            for cat in &sidebar_categories {
                                let count = self
                                    .store
                                    .state
                                    .templates
                                    .iter()
                                    .filter(|t| &t.category == cat)
                                    .count();
                                let (clicked, edit, delete) = prompt_category_row(
                                    ui,
                                    IconName::Folder,
                                    cat,
                                    category == *cat,
                                    Some(count),
                                    true,
                                );
                                if clicked {
                                    select_category = Some(cat.clone());
                                }
                                if edit {
                                    edit_category = Some(cat.clone());
                                }
                                if delete {
                                    delete_category = Some(cat.clone());
                                }
                                ui.row().w_fill().px(6).py(5).children(|ui| {
                                    ui.column().w_fill().h(1).bg(SUBTEXT.alpha(0.14));
                                });
                            }
                        });

                        let box_border = SUBTEXT.alpha(0.45);
                        let box_fg = SUBTEXT;
                        let (_, add_resp) = ui
                            .row()
                            .w_fill()
                            .h(42)
                            .mt(4)
                            .justify_center()
                            .items_center()
                            .gap(6)
                            .rounded(8)
                            .border(1, box_border)
                            .border_dashed()
                            .children_with_response(|ui| {
                                ui.icon(IconName::Plus).size(15).text_color(box_fg);
                                ui.text("添加分类").text_size(13).text_color(box_fg);
                            });
                        if add_resp.hovered() {
                            ui.set_cursor(cpui::CursorIcon::Pointer);
                        }
                        if add_resp.clicked() {
                            open_add = true;
                        }
                    });

                if open_add {
                    self.open_category_form(None);
                }
                if let Some(target) = edit_category {
                    self.open_category_form(Some(&target));
                }
                if let Some(target) = delete_category {
                    self.request_delete(DeleteTarget::Category(target));
                }
                if let Some(selected) = select_category {
                    category = selected;
                }
                if category != ALL_TEMPLATES_CATEGORY
                    && !self.store.state.prompt_categories.contains(&category)
                {
                    category = ALL_TEMPLATES_CATEGORY.into();
                }
                if category != self.prompt_category {
                    self.prompt_category = category.clone();
                }

                ui.column().w_fill().h_fill().gap(0).children(|ui| {
                    ui.row()
                        .w_fill()
                        .h(62)
                        .px(28)
                        .items_center()
                        .gap(16)
                        .children(|ui| {
                            ui.text(&category)
                                .font_semibold()
                                .text_size(16)
                                .text_color(TEXT);
                            ui.spacer();
                            ui.with_theme(control_theme, |ui| {
                                ui.text_input(&mut self.prompt_search)
                                    .placeholder("搜索标题或内容…")
                                    .icon(IconName::Search)
                                    .w(260);
                            });
                        });

                    ui.scroll()
                        .w_fill()
                        .h_fill()
                        .px(28)
                        .pb(28)
                        .gap(14)
                        .children(|ui| {
                            let query = self.prompt_search.trim().to_lowercase();
                            let templates: Vec<(usize, PromptTemplate)> = self
                                .store
                                .state
                                .templates
                                .iter()
                                .cloned()
                                .enumerate()
                                .filter(|(_, t)| {
                                    if category != ALL_TEMPLATES_CATEGORY && t.category != category
                                    {
                                        return false;
                                    }
                                    query.is_empty()
                                        || t.name.to_lowercase().contains(query.as_str())
                                        || t.prompt.to_lowercase().contains(query.as_str())
                                })
                                .collect();

                            if templates.is_empty() {
                                ui.column()
                                    .w_fill()
                                    .py(56)
                                    .gap(10)
                                    .rounded(12)
                                    .bg(SURFACE)
                                    .items_center()
                                    .children(|ui| {
                                        ui.icon(if query.is_empty() {
                                            IconName::Bookmark
                                        } else {
                                            IconName::Search
                                        })
                                        .size(28)
                                        .text_color(SUBTEXT);
                                        ui.text(if query.is_empty() {
                                            "当前分类还没有模板"
                                        } else {
                                            "没有找到匹配的模板"
                                        })
                                        .font_semibold()
                                        .text_size(16)
                                        .text_color(TEXT);
                                        ui.text("可以新建一个模板，或换个分类与关键词试试")
                                            .text_size(13)
                                            .text_color(SUBTEXT);
                                        ui.column().pt(8).children(|ui| {
                                            if ui.with_theme(btn_theme, |ui| {
                                                ui.button("新建模板")
                                                    .icon(IconName::Plus)
                                                    .primary()
                                                    .clicked()
                                            }) {
                                                self.begin_template_editor(None);
                                            }
                                        });
                                    });
                            }

                            let mut edit_index = None;
                            let mut use_index = None;
                            let mut delete_template_id: Option<String> = None;
                            for (index, t) in templates {
                                ui.column()
                                    .w_fill()
                                    .gap(10)
                                    .p(18)
                                    .rounded(12)
                                    .bg(SURFACE)
                                    .border(1, BORDER)
                                    .children(|ui| {
                                        ui.row().w_fill().items_center().gap(10).children(|ui| {
                                            ui.text(&t.name)
                                                .font_semibold()
                                                .text_size(16)
                                                .text_color(TEXT);
                                            ui.row()
                                                .px(8)
                                                .py(2)
                                                .rounded(6)
                                                .bg(ACCENT_DARK)
                                                .children(|ui| {
                                                    ui.text(&t.category)
                                                        .text_size(12)
                                                        .text_color(ACCENT);
                                                });
                                        });
                                        ui.text(&t.prompt)
                                            .text_size(14)
                                            .text_color(SUBTEXT)
                                            .line_clamp(4);
                                        ui.row()
                                            .w_fill()
                                            .justify_end()
                                            .items_center()
                                            .gap(8)
                                            .children(|ui| {
                                                let mut del_theme = btn_theme;
                                                del_theme.foreground = SUBTEXT;
                                                del_theme.muted = MUTED;
                                                if ui.with_theme(del_theme, |ui| {
                                                    ui.button("删除模板")
                                                        .icon(IconName::Trash)
                                                        .icon_only()
                                                        .ghost()
                                                        .small()
                                                        .tooltip("删除模板")
                                                        .clicked()
                                                }) {
                                                    delete_template_id = Some(t.id.clone());
                                                }
                                                if ui.with_theme(btn_theme, |ui| {
                                                    ui.button("编辑")
                                                        .variant(cpui::ButtonVariant::Secondary)
                                                        .small()
                                                        .clicked()
                                                }) {
                                                    edit_index = Some(index);
                                                }
                                                if ui.with_theme(btn_theme, |ui| {
                                                    ui.button("使用")
                                                        .icon_end(IconName::ArrowRight)
                                                        .primary()
                                                        .small()
                                                        .clicked()
                                                }) {
                                                    use_index = Some(index);
                                                }
                                            });
                                    });
                            }

                            if let Some(index) = edit_index {
                                self.begin_template_editor(Some(index));
                            }
                            if let Some(index) = use_index {
                                self.use_template(index);
                            }
                            if let Some(id) = delete_template_id {
                                self.request_delete(DeleteTarget::Template(id));
                            }
                        });
                });
            });
            if category != self.prompt_category {
                self.prompt_category = category;
            }
        });
    }

    fn draw_settings(&mut self, ui: &mut Ui<'_>) {
        if self.settings_section == "通道"
            || !matches!(
                self.settings_section.as_str(),
                "接口" | "存储" | "外观" | "数据" | "关于"
            )
        {
            self.settings_section = "接口".into();
        }
        let control_theme = settings_control_theme(ui.theme());
        let mut nav_theme = ui.theme();
        nav_theme.row_height = 36.0;
        nav_theme.radius_sm = 8.0;
        nav_theme.muted = Color::hex(0x363842);
        nav_theme.foreground = TEXT;
        nav_theme.muted_foreground = SUBTEXT;
        nav_theme.font_size = 15.0;
        let query = self.settings_query.trim().to_lowercase();
        let sections = [
            (
                "接口",
                "接口 通道 模型 多模型 获取模型 gpt-image 协议 密钥 api 地址 供应商 默认 接口地址 粒度 清晰度 分辨率 1K 2K 4K 8K",
                IconName::Server,
            ),
            (
                "存储",
                "存储 保存 下载 位置 路径 目录 文生图 图生图 默认文件夹 downloads storage",
                IconName::HardDrive,
            ),
            (
                "外观",
                "外观 主题 深色 语言 中文 界面 交互 偏好",
                IconName::Palette,
            ),
            (
                "数据",
                "数据 资料库 备份 恢复 sqlite 路径 位置 导出 备份位置",
                IconName::Database,
            ),
            (
                "关于",
                "关于 版本 框架 cpui 许可 版权 信息 更新 升级 自动更新 检查更新",
                IconName::Info,
            ),
        ];
        let visible: Vec<(&'static str, IconName)> = sections
            .iter()
            .filter(|(label, keywords, _)| {
                query.is_empty()
                    || label.to_lowercase().contains(query.as_str())
                    || keywords.contains(query.as_str())
            })
            .map(|(label, _, icon)| (*label, *icon))
            .collect();
        if !query.is_empty()
            && !visible
                .iter()
                .any(|(label, _)| *label == self.settings_section.as_str())
            && let Some((first, _)) = visible.first()
        {
            self.settings_section = (*first).to_string();
        }
        let section_before = self.settings_section.clone();

        let mut add_interface = false;
        let mut remove_interface_id: Option<String> = None;
        let mut default_interface: Option<String> = None;
        let mut new_interface_granularity_click: Option<String> = None;
        let mut storage_apply: Option<(bool, String)> = None;
        let mut storage_pick: Option<bool> = None;

        ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
            ui.row().w_fill().h_fill().gap(0).children(|ui| {
                ui.column()
                    .w(210)
                    .h_fill()
                    .gap(0)
                    .bg(SURFACE)
                    .children(|ui| {
                        if cfg!(target_os = "macos") {
                            // 顶部留给系统原生红绿灯，可拖动窗口、双击缩放（CPUI integrated_title_bar）。
                            let bar_h = ui.title_bar_insets().height.max(32.0);
                            ui.row()
                                .w_fill()
                                .h(bar_h)
                                .bg(SURFACE)
                                .drag_window()
                                .children(|_| {});
                        }
                        ui.row()
                            .w_fill()
                            .h(56)
                            .px(12)
                            .items_center()
                            .children(|ui| {
                                settings_search_input(
                                    ui,
                                    &mut self.settings_query,
                                    control_theme,
                                );
                            });
                        ui.column()
                            .w_fill()
                            .h_fill()
                            .px(8)
                            .pt(4)
                            .pb(12)
                            .gap(4)
                            .children(|ui| {
                                ui.with_theme(nav_theme, |ui| {
                                    for (label, icon) in &visible {
                                        ui.sidebar_item(
                                            &mut self.settings_section,
                                            (*label).to_string(),
                                            *label,
                                        )
                                        .icon(*icon);
                                    }
                                });
                                if visible.is_empty() {
                                    ui.row().w_fill().px(8).py(8).children(|ui| {
                                        ui.text("没有匹配的设置")
                                            .text_size(13)
                                            .text_color(SUBTEXT);
                                    });
                                }
                                ui.spacer();
                                ui.column().w_fill().px(8).pt(16).gap(4).children(|ui| {
                                    ui.text("LUMEN")
                                        .text_size(13)
                                        .font_semibold()
                                        .text_color(ACCENT);
                                    ui.text("本地优先的 AI 生图工作台")
                                        .text_size(13)
                                        .text_color(SUBTEXT);
                                });
                            });
                    });

                ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
                    ui.row()
                        .w_fill()
                        .h(56)
                        .pl(20)
                        .pr(14)
                        .items_center()
                        .gap(8)
                        .drag_window()
                        .children(|ui| {
                            ui.text("设置").text_size(15).text_color(SUBTEXT);
                            ui.icon(IconName::ChevronRight)
                                .size(14)
                                .text_color(SUBTEXT);
                            ui.text(self.settings_section.as_str())
                                .font_semibold()
                                .text_size(15)
                                .text_color(TEXT);
                        });
                    ui.scroll()
                        .w_fill()
                        .h_fill()
                        .px(20)
                        .pt(4)
                        .pb(24)
                        .gap(16)
                        .children(|ui| match self.settings_section.as_str() {
                            "外观" => {
                                ui.column().w_fill().gap(0).children(|ui| {
                                    settings_group_heading(ui, "界面");
                                    ui.column()
                                        .w_fill()
                                        .gap(0)
                                        .rounded(12)
                                        .bg(SURFACE)
                                        .children(|ui| {
                                            ui.row()
                                                .w_fill()
                                                .h(48)
                                                .px(14)
                                                .items_center()
                                                .children(|ui| {
                                                    ui.text("界面主题").text_size(15).text_color(TEXT);
                                                    ui.spacer();
                                                    ui.text("深色专业工作台")
                                                        .text_size(14)
                                                        .text_color(SUBTEXT);
                                                });
                                            settings_divider(ui);
                                            ui.row()
                                                .w_fill()
                                                .h(48)
                                                .px(14)
                                                .items_center()
                                                .children(|ui| {
                                                    ui.text("界面语言").text_size(15).text_color(TEXT);
                                                    ui.spacer();
                                                    ui.text("简体中文")
                                                        .text_size(14)
                                                        .text_color(SUBTEXT);
                                                });
                                            settings_divider(ui);
                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(12)
                                                .items_center()
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(4).children(|ui| {
                                                        ui.text("交互提示")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text(
                                                            "画布拖动、生成状态和本地保存提示会在工作区内显示。",
                                                        )
                                                        .text_size(13)
                                                        .text_color(SUBTEXT);
                                                    });
                                                });
                                        });
                                });
                            }
                            "存储" => {
                                let btn_theme = settings_button_theme(ui.theme());
                                let default_dir = default_download_dir();
                                let default_display = default_dir.to_string_lossy().into_owned();
                                let notice = self.settings_notice.clone();
                                let t2i_dirty = self.text_to_image_dir_input.trim()
                                    != self
                                        .text_to_image_storage_dir()
                                        .to_string_lossy()
                                        .as_ref();
                                let i2i_dirty = self.image_to_image_dir_input.trim()
                                    != self
                                        .image_to_image_storage_dir()
                                        .to_string_lossy()
                                        .as_ref();

                                ui.column().w_fill().gap(0).children(|ui| {
                                    settings_group_heading(ui, "默认保存位置");
                                    ui.column()
                                        .w_fill()
                                        .gap(0)
                                        .rounded(12)
                                        .bg(SURFACE)
                                        .children(|ui| {
                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(12)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(8).children(|ui| {
                                                        ui.text("文生图保存位置")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text("文字生成图片的保存目录，默认保存到系统下载目录")
                                                            .text_size(13)
                                                            .text_color(SUBTEXT.alpha(0.7));
                                                    });
                                                    let result = settings_storage_editor(
                                                        ui,
                                                        &mut self.text_to_image_dir_input,
                                                        StorageEditorConfig {
                                                            aria_prefix: "文生图存储位置",
                                                            placeholder: &default_display,
                                                            control_theme,
                                                            btn_theme,
                                                            dirty: t2i_dirty,
                                                        },
                                                    );
                                                    if let Some(value) = result.apply_value {
                                                        storage_apply = Some((false, value));
                                                    }
                                                    if result.pick_requested {
                                                        storage_pick = Some(false);
                                                    }
                                                });
                                            settings_divider(ui);
                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(12)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(8).children(|ui| {
                                                        ui.text("图生图保存位置")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text(
                                                            "图生图与局部重绘结果保存目录，默认为下载目录",
                                                        )
                                                        .text_size(13)
                                                        .text_color(SUBTEXT.alpha(0.7));
                                                    });
                                                    let result = settings_storage_editor(
                                                        ui,
                                                        &mut self.image_to_image_dir_input,
                                                        StorageEditorConfig {
                                                            aria_prefix: "图生图存储位置",
                                                            placeholder: &default_display,
                                                            control_theme,
                                                            btn_theme,
                                                            dirty: i2i_dirty,
                                                        },
                                                    );
                                                    if let Some(value) = result.apply_value {
                                                        storage_apply = Some((true, value));
                                                    }
                                                    if result.pick_requested {
                                                        storage_pick = Some(true);
                                                    }
                                                });
                                        });
                                });
                                ui.row().w_fill().px(4).pt(10).children(|ui| {
                                    if let Some(note) = &notice {
                                        ui.text(note)
                                            .text_size(13)
                                            .text_color(settings_notice_color(note))
                                            .line_clamp(2);
                                    } else {
                                        ui.text(
                                            "修改立即生效，仅影响之后生成的图片；已保存的图片、画布项目与资料库索引不会被移动。",
                                        )
                                        .text_size(12)
                                        .text_color(SUBTEXT.alpha(0.7))
                                        .line_clamp(2);
                                    }
                                });
                            }
                            "数据" => {
                                let btn_theme = settings_button_theme(ui.theme());
                                let root_display = self.store.root.to_string_lossy().to_string();
                                let notice = self.settings_notice.clone();
                                ui.column().w_fill().gap(0).children(|ui| {
                                    settings_group_heading(ui, "本地资料库");
                                    ui.column()
                                        .w_fill()
                                        .gap(0)
                                        .rounded(12)
                                        .bg(SURFACE)
                                        .children(|ui| {
                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(12)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(4).children(|ui| {
                                                        ui.text("资料库位置")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text(
                                                            "SQLite、生成图片、参考图和提示词模板都保存在本机。",
                                                        )
                                                        .text_size(13)
                                                        .text_color(SUBTEXT);
                                                    });
                                                    ui.text(&root_display)
                                                        .text_size(13)
                                                        .text_color(SUBTEXT)
                                                        .truncate()
                                                        .w(230);
                                                });
                                        });
                                });
                                ui.column().w_fill().gap(0).children(|ui| {
                                    settings_group_heading(ui, "备份与恢复");
                                    ui.column()
                                        .w_fill()
                                        .gap(0)
                                        .rounded(12)
                                        .bg(SURFACE)
                                        .children(|ui| {
                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(12)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(4).children(|ui| {
                                                        ui.text("整库备份")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text("包含本地状态和 SQLite 记录，不包含系统凭据管理器中的 API Key。")
                                                            .text_size(13)
                                                            .text_color(SUBTEXT);
                                                    });
                                                    if ui.with_theme(btn_theme, |ui| {
                                                        ui.button("立即备份")
                                                            .icon(IconName::Save)
                                                            .variant(cpui::ButtonVariant::Secondary)
                                                            .clicked()
                                                    }) {
                                                        self.backup_library();
                                                    }
                                                });
                                            settings_divider(ui);
                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(12)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(4).children(|ui| {
                                                        ui.text("恢复最近备份")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        if let Some(note) = &notice {
                                                            ui.text(note.as_str())
                                                                .text_size(13)
                                                                .text_color(settings_notice_color(
                                                                    note,
                                                                ));
                                                        } else {
                                                            ui.text("从最近一次本地备份恢复应用状态与资料库记录。")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT);
                                                        }
                                                    });
                                                    if ui.with_theme(btn_theme, |ui| {
                                                        ui.button("恢复备份")
                                                            .icon(IconName::History)
                                                            .variant(cpui::ButtonVariant::Secondary)
                                                            .clicked()
                                                    }) {
                                                        self.restore_latest_backup();
                                                    }
                                                });
                                        });
                                });
                            }
                            "关于" => {
                                ui.column()
                                    .w_fill()
                                    .gap(0)
                                    .rounded(12)
                                    .bg(SURFACE)
                                    .children(|ui| {
                                        ui.column()
                                            .w_fill()
                                            .py(24)
                                            .gap(10)
                                            .items_center()
                                            .children(|ui| {
                                                ui.image(&self.logo).size(64, 64).alt("Lumen");
                                                ui.text("Lumen")
                                                    .font_semibold()
                                                    .text_size(24)
                                                    .text_color(TEXT);
                                                ui.text(format!(
                                                    "版本 {} · 本地优先的 AI 生图工作台",
                                                    env!("CARGO_PKG_VERSION")
                                                ))
                                                .text_size(14)
                                                .text_color(SUBTEXT);
                                            });
                                    });
                                self.draw_software_update_card(ui);
                                ui.column().w_fill().gap(0).children(|ui| {
                                    settings_group_heading(ui, "关于 Lumen");
                                    ui.column()
                                        .w_fill()
                                        .gap(0)
                                        .rounded(12)
                                        .bg(SURFACE)
                                        .children(|ui| {
                                            for (label, value, color) in [
                                                ("版本", env!("CARGO_PKG_VERSION").to_string(), SUBTEXT),
                                                ("UI 框架", "CPUI 0.2.0".to_string(), SUBTEXT),
                                                ("数据策略", "本地保存".to_string(), GREEN),
                                            ] {
                                                if label != "版本" {
                                                    settings_divider(ui);
                                                }
                                                ui.row()
                                                    .w_fill()
                                                    .h(48)
                                                    .px(14)
                                                    .items_center()
                                                    .children(|ui| {
                                                        ui.text(label).text_size(15).text_color(TEXT);
                                                        ui.spacer();
                                                        ui.text(&value)
                                                            .text_size(14)
                                                            .text_color(color);
                                                    });
                                            }
                                        });
                                });
                                ui.row().w_fill().justify_center().children(|ui| {
                                    ui.text("所有生成记录、提示词模板和画布文档均保存在本机")
                                        .text_size(13)
                                        .text_color(SUBTEXT);
                                });
                            }
                            "接口" => {
                                self.normalize_model_for_channel();
                                let btn_theme = settings_button_theme(ui.theme());
                                let mut delete_theme = btn_theme;
                                delete_theme.secondary_foreground = Color::hex(0xF27D88);
                                let notice = self.settings_notice.clone();
                                let busy = self.connection_busy;
                                let model_fetch_busy = self.model_fetch_busy;
                                let model_fetch_target = self.model_fetch_target.clone();
                                let channel_count = self.store.state.channels.len();

                                let channel_choices: Vec<(String, String)> = self
                                    .store
                                    .state
                                    .channels
                                    .iter()
                                    .map(|channel| {
                                        (channel.name.clone(), channel.name.clone())
                                    })
                                    .collect();
                                let default_model_options: Vec<(String, String)> = self
                                    .selected_channel_config()
                                    .map(|channel| {
                                        channel
                                            .available_models()
                                            .into_iter()
                                            .map(|model| (model.clone(), model))
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                let mut default_channel_value = self.channel.clone();
                                let mut default_model_value = self.model.clone();
                                let mut default_channel_changed = false;
                                let mut default_model_changed = false;

                                ui.column().w_fill().gap(0).children(|ui| {
                                    settings_group_heading(ui, "默认接口");
                                    ui.column()
                                        .w_fill()
                                        .gap(0)
                                        .rounded(12)
                                        .bg(SURFACE)
                                        .children(|ui| {
                                            if channel_count == 0 {
                                                ui.row()
                                                    .w_fill()
                                                    .h(48)
                                                    .px(14)
                                                    .items_center()
                                                    .children(|ui| {
                                                        ui.text("还没有可用接口，请先在下方添加接口。")
                                                            .text_size(14)
                                                            .text_color(SUBTEXT);
                                                    });
                                            } else {
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("默认生图接口")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("文生图与图生图默认使用的接口")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT.alpha(0.7));
                                                        });
                                                        if ui.with_theme(control_theme, |ui| {
                                                            ui.select(
                                                                &mut default_channel_value,
                                                                &channel_choices,
                                                            )
                                                            .aria_label("默认生图接口选择")
                                                            .w(SETTINGS_CONTROL_WIDTH)
                                                            .changed()
                                                        }) {
                                                            default_channel_changed = true;
                                                        }
                                                    });
                                                settings_divider(ui);
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(8).children(|ui| {
                                                            ui.text("默认生图模型")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("当前接口下的默认模型，也可在工作台临时切换")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT.alpha(0.7));
                                                        });
                                                        if default_model_options.is_empty() {
                                                            ui.text("未配置模型")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT)
                                                                .w(SETTINGS_CONTROL_WIDTH);
                                                        } else if ui.with_theme(control_theme, |ui| {
                                                            ui.select(
                                                                &mut default_model_value,
                                                                &default_model_options,
                                                            )
                                                            .aria_label("默认生图模型选择")
                                                            .w(SETTINGS_CONTROL_WIDTH)
                                                            .changed()
                                                        }) {
                                                            default_model_changed = true;
                                                        }
                                                    });
                                            }
                                        });
                                });
                                if default_channel_changed {
                                    self.channel = default_channel_value;
                                    self.normalize_model_for_channel();
                                    self.normalize_resolution_for_channel();
                                    self.save();
                                }
                                if default_model_changed
                                    && default_model_options
                                        .iter()
                                        .any(|(value, _)| value == &default_model_value)
                                {
                                    self.model = default_model_value;
                                    if let Some(channel) = self
                                        .store
                                        .state
                                        .channels
                                        .iter_mut()
                                        .find(|channel| channel.name == self.channel)
                                    {
                                        channel.model = self.model.clone();
                                    }
                                    self.save();
                                }

                                ui.column().w_fill().gap(0).children(|ui| {
                                    settings_group_heading(ui, "新增接口");
                                    ui.column()
                                        .w_fill()
                                        .gap(0)
                                        .rounded(12)
                                        .bg(SURFACE)
                                        .children(|ui| {
                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(11)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(8).children(|ui| {
                                                        ui.text("接口名称")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text("用于在列表中识别该接口")
                                                            .text_size(13)
                                                            .text_color(SUBTEXT.alpha(0.7));
                                                    });
                                                    ui.with_theme(control_theme, |ui| {
                                                        ui.text_input(&mut self.interface_name)
                                                            .placeholder("例如：主力生图接口")
                                                            .w(SETTINGS_CONTROL_WIDTH)
                                                            .aria_label("新增接口名称");
                                                    });
                                                });
                                            settings_divider(ui);

                                            let protocol_choices = [
                                                ("openai_compatible".to_string(), "OpenAI 兼容"),
                                                ("gemini_native".to_string(), "Gemini 原生"),
                                            ];
                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(11)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(8).children(|ui| {
                                                        ui.text("接口协议")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text("OpenAI Images 兼容或 Gemini 原生协议")
                                                            .text_size(13)
                                                            .text_color(SUBTEXT.alpha(0.7));
                                                    });
                                                    let protocol_changed = ui.with_theme(control_theme, |ui| {
                                                        ui.select(
                                                            &mut self.interface_protocol,
                                                            &protocol_choices,
                                                        )
                                                        .aria_label("新增接口协议选择")
                                                        .w(SETTINGS_CONTROL_WIDTH)
                                                        .changed()
                                                    });
                                                    if protocol_changed {
                                                        self.interface_granularities =
                                                            default_interface_granularities(
                                                                &self.interface_protocol,
                                                            );
                                                        self.interface_models.clear();
                                                        self.interface_model_options.clear();
                                                        self.interface_model.clear();
                                                    }
                                                });
                                            settings_divider(ui);

                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(11)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(8).children(|ui| {
                                                        ui.text("接口地址")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text("Base URL，例如 https://api.openai.com/v1")
                                                            .text_size(13)
                                                            .text_color(SUBTEXT.alpha(0.7));
                                                    });
                                                    ui.with_theme(control_theme, |ui| {
                                                        ui.text_input(&mut self.interface_url)
                                                            .placeholder("https://api.openai.com/v1")
                                                            .w(SETTINGS_CONTROL_WIDTH)
                                                            .aria_label("新增接口地址");
                                                    });
                                                });
                                            settings_divider(ui);

                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(11)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(8).children(|ui| {
                                                        ui.text("API 密钥")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text("必填，获取模型时使用；仅保存在系统凭据管理器")
                                                            .text_size(13)
                                                            .text_color(SUBTEXT.alpha(0.7));
                                                    });
                                                    ui.with_theme(control_theme, |ui| {
                                                        ui.text_input(&mut self.interface_key)
                                                            .placeholder("sk-...")
                                                            .password()
                                                            .revealable()
                                                            .w(SETTINGS_CONTROL_WIDTH)
                                                            .aria_label("新增接口 API Key");
                                                    });
                                                });
                                            settings_divider(ui);

                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(11)
                                                .items_start()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().pt(7).gap(8).children(|ui| {
                                                        ui.text("支持模型")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text("支持多个模型，可下拉勾选或在下方手动添加")
                                                            .text_size(13)
                                                            .text_color(SUBTEXT.alpha(0.7));
                                                    });
                                                    let is_openai =
                                                        self.interface_protocol == "openai_compatible";
                                                    let new_fetch_target =
                                                        ModelFetchTarget::NewInterface;
                                                    let this_fetch_busy = model_fetch_busy
                                                        && model_fetch_target.as_ref()
                                                            == Some(&new_fetch_target);
                                                    let edit_result = settings_model_editor(
                                                        ui,
                                                        &mut self.interface_models,
                                                        &mut self.interface_model_options,
                                                        &mut self.interface_model,
                                                        ModelEditorConfig {
                                                            id_prefix: "新增接口",
                                                            fetch_aria_label: "获取模型",
                                                            control_theme,
                                                            btn_theme,
                                                            show_fetch: is_openai,
                                                            protect_last: false,
                                                            fetch_busy: model_fetch_busy,
                                                            this_fetch_busy,
                                                        },
                                                    );
                                                    if edit_result.add_requested {
                                                        self.add_interface_model_input();
                                                    }
                                                    if edit_result.fetch_requested {
                                                        let base_url = self.interface_url.clone();
                                                        let api_key = self.interface_key.clone();
                                                        self.start_model_fetch(
                                                            new_fetch_target,
                                                            base_url,
                                                            api_key,
                                                        );
                                                    }
                                                });
                                            settings_divider(ui);

                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(11)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(8).children(|ui| {
                                                        ui.text("支持粒度")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text("勾选后工作台参数面板只显示这些清晰度档位")
                                                            .text_size(13)
                                                            .text_color(SUBTEXT.alpha(0.7));
                                                    });
                                                    new_interface_granularity_click =
                                                        settings_granularity_chips(
                                                            ui,
                                                            &self.interface_granularities,
                                                        );
                                                });
                                            settings_divider(ui);

                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(12)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(8).children(|ui| {
                                                        ui.text("凭据与保存")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        if let Some(note) = &notice {
                                                            ui.text(note.as_str())
                                                                .text_size(13)
                                                                .text_color(settings_notice_color(note))
                                                                .line_clamp(2);
                                                        } else {
                                                            ui.text("需填写 API Key 和至少一个模型，密钥不会写入配置文件")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT.alpha(0.7));
                                                        }
                                                    });
                                                    if ui.with_theme(btn_theme, |ui| {
                                                        ui.button("添加接口")
                                                            .icon(IconName::Plus)
                                                            .primary()
                                                            .clicked()
                                                    }) {
                                                        add_interface = true;
                                                    }
                                                });
                                        });
                                });

                                ui.column().w_fill().gap(0).children(|ui| {
                                    settings_group_heading(
                                        ui,
                                        &format!("接口配置（{channel_count}）"),
                                    );
                                    ui.column().w_fill().gap(12).children(|ui| {
                                        if channel_count == 0 {
                                            ui.column()
                                                .w_fill()
                                                .gap(0)
                                                .rounded(12)
                                                .bg(SURFACE)
                                                .children(|ui| {
                                                    ui.row()
                                                        .w_fill()
                                                        .px(14)
                                                        .py(12)
                                                        .items_center()
                                                        .children(|ui| {
                                                            ui.text("还没有接口，请在上方填写后点击添加接口。")
                                                                .text_size(14)
                                                                .text_color(SUBTEXT);
                                                        });
                                                });
                                        }
                                        for index in 0..channel_count {
                                            let channel =
                                                self.store.state.channels[index].clone();
                                            let channel_id = channel.id.clone();
                                            let channel_name = channel.name.clone();
                                            let is_default = self.channel == channel.name;
                                            let mut endpoint = channel.base_url.clone();
                                            let mut endpoint_changed = false;
                                            let mut card_granularity_click: Option<String> = None;
                                            let mut open_key_dialog = false;
                                            let mut test_connection = false;
                                            let mut card_model_fetch = false;
                                            let mut default_card_model_changed = false;
                                            let mut model_edit = ModelEditorResult::default();
                                            let mut models = channel.available_models();
                                            let mut model_candidates = models.clone();
                                            let default_card_model_options: Vec<(String, String)> =
                                                models
                                                    .iter()
                                                    .map(|model| (model.clone(), model.clone()))
                                                    .collect();
                                            let mut default_card_model = channel.default_model();
                                            let mut model_input = self
                                                .channel_model_inputs
                                                .get(&channel_id)
                                                .cloned()
                                                .unwrap_or_default();
                                            let id_prefix = format!("接口{channel_name}");
                                            let fetch_aria = format!("{id_prefix}获取模型");
                                            let is_openai = !channel
                                                .protocol_name()
                                                .to_ascii_lowercase()
                                                .contains("gemini");
                                            let fetch_target =
                                                ModelFetchTarget::Channel(channel_id.clone());
                                            let this_fetch_busy = model_fetch_busy
                                                && model_fetch_target.as_ref()
                                                    == Some(&fetch_target);
                                            let card_notice = self
                                                .settings_notice
                                                .as_ref()
                                                .filter(|note| note.contains(&channel_name))
                                                .cloned();
                                            let model_summary = if models.len() > 1 {
                                                format!("{} 个模型 · 当前 {}", models.len(), channel.default_model())
                                            } else {
                                                channel.default_model()
                                            };

                                            ui.column()
                                                .w_fill()
                                                .gap(0)
                                                .rounded(12)
                                                .bg(SURFACE)
                                                .children(|ui| {
                                                    ui.row()
                                                        .w_fill()
                                                        .px(14)
                                                        .py(12)
                                                        .items_center()
                                                        .gap(12)
                                                        .children(|ui| {
                                                            ui.column()
                                                                .w_fill()
                                                                .gap(4)
                                                                .children(|ui| {
                                                                    ui.text(&channel.name)
                                                                        .font_semibold()
                                                                        .text_size(15)
                                                                        .text_color(TEXT)
                                                                        .truncate()
                                                                        .w_fill();
                                                                    ui.text(format!(
                                                                        "{} · {}",
                                                                        channel.kind, model_summary
                                                                    ))
                                                                    .text_size(13)
                                                                    .text_color(SUBTEXT)
                                                                    .truncate()
                                                                    .w_fill();
                                                                });
                                                            if is_default {
                                                                ui.row()
                                                                    .px(9)
                                                                    .py(3)
                                                                    .rounded(6)
                                                                    .bg(ACCENT_DARK)
                                                                    .children(|ui| {
                                                                        ui.text("默认")
                                                                            .text_size(12)
                                                                            .text_color(ACCENT);
                                                                    });
                                                            }
                                                            ui.row()
                                                                .px(9)
                                                                .py(3)
                                                                .rounded_full()
                                                                .items_center()
                                                                .bg(if channel.enabled {
                                                                    GREEN_BG
                                                                } else {
                                                                    MUTED
                                                                })
                                                                .children(|ui| {
                                                                    ui.text(if channel.enabled {
                                                                        "已启用"
                                                                    } else {
                                                                        "未启用"
                                                                    })
                                                                    .text_size(12)
                                                                    .text_color(
                                                                        if channel.enabled {
                                                                            GREEN
                                                                        } else {
                                                                            SUBTEXT
                                                                        },
                                                                    );
                                                                });
                                                        });
                                                    settings_divider(ui);
                                                    ui.row()
                                                        .w_fill()
                                                        .px(14)
                                                        .py(9)
                                                        .items_center()
                                                        .gap(12)
                                                        .children(|ui| {
                                                            ui.text("接口地址")
                                                                .text_size(14)
                                                                .text_color(TEXT)
                                                                .w(64);
                                                            endpoint_changed =
                                                                ui.with_theme(control_theme, |ui| {
                                                                    ui.text_input(&mut endpoint)
                                                                        .placeholder("接口地址")
                                                                        .w_fill()
                                                                        .changed()
                                                                });
                                                        });
                                                    settings_divider(ui);
                                                    ui.row()
                                                        .w_fill()
                                                        .px(14)
                                                        .py(11)
                                                        .items_start()
                                                        .gap(12)
                                                        .children(|ui| {
                                                            ui.column().w_fill().pt(6).gap(8).children(|ui| {
                                                                ui.text("模型列表")
                                                                    .text_size(14)
                                                                    .text_color(TEXT);
                                                                ui.text("可配置多个模型，移除已保存模型需二次确认")
                                                                    .text_size(12)
                                                                    .text_color(SUBTEXT.alpha(0.7));
                                                            });
                                                            model_edit = settings_model_editor(
                                                                ui,
                                                                &mut models,
                                                                &mut model_candidates,
                                                                &mut model_input,
                                                                ModelEditorConfig {
                                                                    id_prefix: &id_prefix,
                                                                    fetch_aria_label: &fetch_aria,
                                                                    control_theme,
                                                                    btn_theme,
                                                                    show_fetch: is_openai,
                                                                    protect_last: true,
                                                                    fetch_busy: model_fetch_busy,
                                                                    this_fetch_busy,
                                                                },
                                                            );
                                                            card_model_fetch = model_edit.fetch_requested;
                                                        });
                                                    settings_divider(ui);
                                                    ui.row()
                                                        .w_fill()
                                                        .px(14)
                                                        .py(10)
                                                        .items_center()
                                                        .gap(12)
                                                        .children(|ui| {
                                                            ui.column().w_fill().gap(8).children(|ui| {
                                                                ui.text("默认模型")
                                                                    .text_size(14)
                                                                    .text_color(TEXT);
                                                                ui.text("未临时切换时使用该模型")
                                                                    .text_size(12)
                                                                    .text_color(SUBTEXT.alpha(0.7));
                                                            });
                                                            if ui.with_theme(control_theme, |ui| {
                                                                ui.select(
                                                                    &mut default_card_model,
                                                                    &default_card_model_options,
                                                                )
                                                                .w(SETTINGS_CONTROL_WIDTH)
                                                                .changed()
                                                            }) {
                                                                default_card_model_changed = true;
                                                            }
                                                        });
                                                    settings_divider(ui);
                                                    ui.row()
                                                        .w_fill()
                                                        .px(14)
                                                        .py(11)
                                                        .items_center()
                                                        .gap(12)
                                                        .children(|ui| {
                                                            ui.column().w_fill().gap(8).children(|ui| {
                                                                ui.text("支持粒度")
                                                                    .text_size(14)
                                                                    .text_color(TEXT);
                                                                ui.text("参数面板动态显示勾选的粒度")
                                                                    .text_size(12)
                                                                    .text_color(SUBTEXT.alpha(0.7));
                                                            });
                                                            card_granularity_click =
                                                                settings_granularity_chips(
                                                                    ui,
                                                                    &channel.supported_granularities(),
                                                                );
                                                        });
                                                    settings_divider(ui);
                                                    ui.row()
                                                        .w_fill()
                                                        .px(14)
                                                        .py(11)
                                                        .items_center()
                                                        .gap(8)
                                                        .children(|ui| {
                                                            let status_text = if this_fetch_busy {
                                                                "正在获取模型…".to_string()
                                                            } else if busy {
                                                                "正在测试连接…".to_string()
                                                            } else {
                                                                card_notice.clone().unwrap_or_else(|| {
                                                                    "密钥仅保存在系统凭据管理器中".into()
                                                                })
                                                            };
                                                            let status_color = if this_fetch_busy || busy {
                                                                ACCENT
                                                            } else if card_notice.is_some() {
                                                                settings_notice_color(&status_text)
                                                            } else {
                                                                SUBTEXT
                                                            };
                                                            ui.text(status_text)
                                                                .text_size(13)
                                                                .text_color(status_color)
                                                                .line_clamp(1)
                                                                .w_fill();
                                                            if ui.with_theme(btn_theme, |ui| {
                                                                ui.button("测试连接")
                                                                    .icon(IconName::Link)
                                                                    .variant(cpui::ButtonVariant::Secondary)
                                                                    .small()
                                                                    .disabled(busy)
                                                                    .clicked()
                                                            }) {
                                                                test_connection = true;
                                                            }
                                                            if !is_default
                                                                && ui.with_theme(btn_theme, |ui| {
                                                                    ui.button("设为默认")
                                                                        .variant(
                                                                            cpui::ButtonVariant::Secondary,
                                                                        )
                                                                        .small()
                                                                        .clicked()
                                                                })
                                                            {
                                                                default_interface =
                                                                    Some(channel.name.clone());
                                                            }
                                                            if ui.with_theme(btn_theme, |ui| {
                                                                ui.button("设置密钥")
                                                                    .icon(IconName::Key)
                                                                    .primary()
                                                                    .small()
                                                                    .clicked()
                                                            }) {
                                                                open_key_dialog = true;
                                                            }
                                                            if ui.with_theme(delete_theme, |ui| {
                                                                ui.button("删除")
                                                                    .variant(cpui::ButtonVariant::Secondary)
                                                                    .small()
                                                                    .clicked()
                                                            }) {
                                                                remove_interface_id = Some(channel.id.clone());
                                                            }
                                                        });
                                                });

                                            if endpoint_changed {
                                                self.store.state.channels[index].base_url = endpoint;
                                                self.store.persist();
                                            }
                                            if let Some(removed) = model_edit.removed.first() {
                                                self.request_delete(DeleteTarget::ChannelModel {
                                                    channel_id: channel_id.clone(),
                                                    model: removed.clone(),
                                                });
                                            }
                                            for added in model_edit.added {
                                                self.add_channel_model(&channel_id, &added);
                                            }
                                            if model_edit.add_requested
                                                && self.add_channel_model(&channel_id, &model_input)
                                            {
                                                model_input.clear();
                                            }
                                            self.channel_model_inputs
                                                .insert(channel_id.clone(), model_input);
                                            if default_card_model_changed {
                                                let channel = &mut self.store.state.channels[index];
                                                if channel.contains_model(&default_card_model) {
                                                    channel.model = default_card_model;
                                                    if self.channel == channel.name {
                                                        self.model = channel.model.clone();
                                                    }
                                                    self.save();
                                                }
                                            }
                                            if let Some(target) = card_granularity_click {
                                                let mut next = self.store.state.channels[index]
                                                    .supported_granularities();
                                                toggle_granularity_in_list(&mut next, &target);
                                                self.store.state.channels[index].granularities = next;
                                                self.normalize_resolution_for_channel();
                                                self.save();
                                            }
                                            if open_key_dialog {
                                                self.key_channel_id = channel.id.clone();
                                                self.key_value =
                                                    CredentialStore::get(&self.key_channel_id)
                                                        .unwrap_or_default();
                                                self.key_notice = None;
                                                self.show_key_dialog = true;
                                            }
                                            if test_connection && !self.connection_busy {
                                                self.start_connection_test(channel.clone());
                                            }
                                            if card_model_fetch && !self.model_fetch_busy {
                                                self.start_channel_model_fetch(&channel);
                                            }
                                        }
                                    });
                                });

                                ui.column().w_fill().gap(0).children(|ui| {
                                    settings_group_heading(ui, "安全");
                                    ui.column()
                                        .w_fill()
                                        .gap(0)
                                        .rounded(12)
                                        .bg(SURFACE)
                                        .children(|ui| {
                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(14)
                                                .items_center()
                                                .gap(10)
                                                .children(|ui| {
                                                    ui.icon(IconName::Shield)
                                                        .size(18)
                                                        .text_color(GREEN);
                                                    ui.column().w_fill().gap(8).children(|ui| {
                                                        ui.text("密钥安全")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text("API Key 只写入系统凭据管理器，不会进入 JSON、SQLite 或项目导出包。")
                                                            .text_size(13)
                                                            .text_color(SUBTEXT.alpha(0.7));
                                                    });
                                                });
                                        });
                                });
                            }
                            _ => {}
                        }
                    );
                });
            });
        });

        if self.settings_section != section_before {
            self.settings_notice = None;
        }
        if let Some(target) = new_interface_granularity_click {
            toggle_granularity_in_list(&mut self.interface_granularities, &target);
        }
        if add_interface {
            self.add_interface_from_form();
        }
        if let Some(name) = default_interface {
            self.channel = name;
            self.normalize_model_for_channel();
            self.normalize_resolution_for_channel();
            self.save();
        }
        if let Some(id) = remove_interface_id {
            self.request_delete(DeleteTarget::Channel(id));
        }
        if let Some((is_img2img, value)) = storage_apply {
            self.apply_storage_dir_input(is_img2img, &value);
        }
        if let Some(is_img2img) = storage_pick {
            let current = if is_img2img {
                self.image_to_image_storage_dir()
            } else {
                self.text_to_image_storage_dir()
            };
            let start_dir = if current.is_dir() {
                current
            } else {
                default_download_dir()
            };
            ui.show_file_dialog(
                if is_img2img {
                    "storage-i2i-folder"
                } else {
                    "storage-t2i-folder"
                },
                FileDialog::open_folder()
                    .title(if is_img2img {
                        "选择图生图保存目录"
                    } else {
                        "选择文生图保存目录"
                    })
                    .directory(start_dir),
            );
        }
    }

    /// 打开独立设置窗口；若已打开（或最小化）CPUI 会将其前置并取消最小化，不会重复创建窗口。
    fn open_settings_window(&mut self, ui: &mut Ui<'_>) {
        ui.open_window(settings_window_id(), settings_window_options());
        self.show_settings = true;
    }

    /// 独立原生设置窗口的完整内容（在 `ui.window() == settings_window_id()` 时调用）。
    fn draw_settings_window(&mut self, ui: &mut Ui<'_>) {
        self.poll_connection();
        self.poll_model_fetch();
        self.poll_updates(ui);
        if self.connection_busy || self.model_fetch_busy {
            ui.request_repaint_after(Duration::from_millis(100));
        }
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(settings_window_id());
            ui.close_window();
            return;
        }
        self.poll_storage_folder_dialogs(ui);
        self.draw_settings(ui);
    }

    fn poll_storage_folder_dialogs(&mut self, ui: &mut Ui<'_>) {
        use cpui::FileDialogOutcome;
        for (key, is_img2img) in [("storage-t2i-folder", false), ("storage-i2i-folder", true)] {
            match ui.file_dialog_outcome(key) {
                Some(FileDialogOutcome::Chosen([path])) => {
                    self.apply_storage_dir_input(is_img2img, &path.to_string_lossy());
                }
                Some(FileDialogOutcome::Unavailable) => {
                    self.settings_notice =
                        Some("打开系统文件夹选择窗口失败，请直接输入路径后按回车".into());
                }
                _ => {}
            }
        }
    }

    fn draw_template_picker_window(&mut self, ui: &mut Ui<'_>) {
        ui.set_title("选择提示词模板");
        if !self.show_template {
            ui.close_window();
            return;
        }
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(template_picker_window_id());
            ui.close_window();
            return;
        }
        if self.picker_category != ALL_TEMPLATES_CATEGORY
            && !self
                .store
                .state
                .prompt_categories
                .contains(&self.picker_category)
        {
            self.picker_category = ALL_TEMPLATES_CATEGORY.into();
        }
        let now = Instant::now();
        let highlight_id = match self.picker_highlight_until {
            Some(until) if until > now => self.picker_highlight_id.clone(),
            _ => None,
        };
        if self.picker_highlight_until.is_some() && highlight_id.is_none() {
            self.picker_highlight_id = None;
            self.picker_highlight_until = None;
        }
        let footer_h = 52.0;

        let categories = self.store.state.prompt_categories.clone();
        let picker_category = self.picker_category.clone();
        let filtered: Vec<(usize, PromptTemplate)> = self
            .store
            .state
            .templates
            .iter()
            .cloned()
            .enumerate()
            .filter(|(_, t)| {
                picker_category == ALL_TEMPLATES_CATEGORY || t.category == picker_category
            })
            .collect();
        let picker_count = filtered.len();
        let mut btn_theme = settings_button_theme(ui.theme());
        btn_theme.radius = 8.0;
        btn_theme.control_height = 32.0;
        btn_theme.control_height_sm = 30.0;

        let mut select_category: Option<String> = None;
        let mut apply_index: Option<usize> = None;
        let mut create_new = false;

        ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
            ui.row().w_fill().h_fill().gap(0).children(|ui| {
                ui.column()
                    .w(220)
                    .h_fill()
                    .px(10)
                    .py(12)
                    .bg(SURFACE)
                    .children(|ui| {
                        ui.scroll().w_fill().h_fill().gap(2).children(|ui| {
                            if prompt_category_row(
                                ui,
                                IconName::Layers,
                                ALL_TEMPLATES_CATEGORY,
                                picker_category == ALL_TEMPLATES_CATEGORY,
                                Some(self.store.state.templates.len()),
                                false,
                            )
                            .0
                            {
                                select_category = Some(ALL_TEMPLATES_CATEGORY.into());
                            }
                            for cat in &categories {
                                let count = self
                                    .store
                                    .state
                                    .templates
                                    .iter()
                                    .filter(|t| &t.category == cat)
                                    .count();
                                if prompt_category_row(
                                    ui,
                                    IconName::Folder,
                                    cat,
                                    picker_category == *cat,
                                    Some(count),
                                    false,
                                )
                                .0
                                {
                                    select_category = Some(cat.clone());
                                }
                            }
                        });
                    });
                ui.column().w(1).h_fill().bg(SETTINGS_DIVIDER);
                ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
                    ui.row()
                        .w_fill()
                        .h(48)
                        .px(18)
                        .items_center()
                        .gap(10)
                        .children(|ui| {
                            ui.text(&picker_category)
                                .font_semibold()
                                .text_size(14)
                                .text_color(TEXT);
                            ui.text(format!("共 {picker_count} 条"))
                                .text_size(12)
                                .text_color(SUBTEXT);
                            ui.spacer();
                            if ui.with_theme(btn_theme, |ui| {
                                ui.button("新建模板")
                                    .icon(IconName::Plus)
                                    .outline()
                                    .small()
                                    .clicked()
                            }) {
                                create_new = true;
                            }
                        });
                    ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                    ui.scroll()
                        .w_fill()
                        .h_fill()
                        .px(18)
                        .py(14)
                        .gap(10)
                        .children(|ui| {
                            if filtered.is_empty() {
                                ui.column()
                                    .w_fill()
                                    .py(56)
                                    .gap(10)
                                    .rounded(12)
                                    .bg(SURFACE)
                                    .items_center()
                                    .children(|ui| {
                                        ui.icon(IconName::Bookmark).size(26).text_color(SUBTEXT);
                                        ui.text("该分类暂无提示词模板")
                                            .font_semibold()
                                            .text_size(14)
                                            .text_color(TEXT);
                                        ui.text("可以新建一个模板，或切换左侧其他分类")
                                            .text_size(12)
                                            .text_color(SUBTEXT);
                                        ui.column().pt(6).children(|ui| {
                                            if ui.with_theme(btn_theme, |ui| {
                                                ui.button("新建模板")
                                                    .icon(IconName::Plus)
                                                    .primary()
                                                    .small()
                                                    .clicked()
                                            }) {
                                                create_new = true;
                                            }
                                        });
                                    });
                            }
                            for (index, t) in &filtered {
                                let highlighted = highlight_id.as_deref() == Some(t.id.as_str());
                                let mut use_clicked = false;
                                let (_, card_response) = ui
                                    .row()
                                    .w_fill()
                                    .p(14)
                                    .gap(14)
                                    .rounded(10)
                                    .bg(if highlighted {
                                        Color::hex(0x252338)
                                    } else {
                                        SURFACE
                                    })
                                    .border(1, if highlighted { ACCENT } else { BORDER })
                                    .items_center()
                                    .children_with_response(|ui| {
                                        ui.column().w_fill().gap(6).children(|ui| {
                                            ui.row().w_fill().items_center().gap(8).children(
                                                |ui| {
                                                    ui.text(&t.name)
                                                        .font_semibold()
                                                        .text_size(14)
                                                        .text_color(TEXT)
                                                        .line_clamp(1);
                                                    ui.row()
                                                        .px(7)
                                                        .py(2)
                                                        .rounded(5)
                                                        .bg(ACCENT_DARK)
                                                        .children(|ui| {
                                                            ui.text(&t.category)
                                                                .text_size(11)
                                                                .text_color(ACCENT);
                                                        });
                                                },
                                            );
                                            ui.text(&t.prompt)
                                                .text_size(13)
                                                .text_color(SUBTEXT)
                                                .line_clamp(3);
                                        });
                                        if ui.with_theme(btn_theme, |ui| {
                                            ui.button("使用").primary().small().clicked()
                                        }) {
                                            use_clicked = true;
                                        }
                                    });
                                if card_response.hovered() {
                                    ui.set_cursor(cpui::CursorIcon::Pointer);
                                }
                                if use_clicked || card_response.clicked() {
                                    apply_index = Some(*index);
                                }
                            }
                        });
                });
            });

            ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
            ui.row()
                .w_fill()
                .h(footer_h)
                .px(22)
                .items_center()
                .bg(SURFACE)
                .children(|ui| {
                    ui.text("点击右侧模板填入提示词输入框 · Esc 关闭窗口")
                        .text_size(12)
                        .text_color(SUBTEXT);
                });
        });

        if highlight_id.is_some() {
            ui.request_repaint_after(Duration::from_millis(250));
        }
        if let Some(category) = select_category {
            self.picker_category = category;
        }
        if create_new {
            // 多弹窗共存：保留「选择提示词模板」窗口在底层显示，只把「新建模板」窗口叠放到它上方。
            self.begin_template_editor_from(None, template_picker_window_id());
        } else if let Some(index) = apply_index
            && let Some(template) = self.store.state.templates.get(index)
        {
            self.prompt = template.prompt.clone();
            self.save();
            self.close_dialog_tree(template_picker_window_id());
            ui.close_window();
        }
    }

    fn draw_key_dialog_window(&mut self, ui: &mut Ui<'_>) {
        if !self.show_key_dialog {
            ui.close_window();
            return;
        }
        ui.set_title("设置 API Key");
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(key_dialog_window_id());
            ui.close_window();
            return;
        }
        let channel_name = self
            .store
            .state
            .channels
            .iter()
            .find(|channel| channel.id == self.key_channel_id)
            .map(|channel| channel.name.clone())
            .unwrap_or_else(|| "当前通道".into());
        let can_save = !self.key_value.trim().is_empty();
        let input_theme = dialog_input_theme(ui.theme());
        let button_theme = dialog_button_theme(ui.theme());
        let mut save_requested = false;
        let mut cancel_requested = false;

        ui.column()
            .w_fill()
            .h_fill()
            .p(20)
            .gap(10)
            .bg(SURFACE)
            .children(|ui| {
                ui.text(format!("设置「{channel_name}」的 API Key"))
                    .font_semibold()
                    .text_size(15)
                    .text_color(TEXT);
                ui.text("密钥只写入系统凭据管理器，不会写入 JSON、SQLite 或项目导出包。")
                    .text_size(12)
                    .text_color(SUBTEXT)
                    .w_fill()
                    .line_clamp(2);
                ui.with_theme(input_theme, |ui| {
                    if ui
                        .text_input(&mut self.key_value)
                        .placeholder("API Key")
                        .password()
                        .revealable()
                        .autofocus()
                        .w_fill()
                        .submitted()
                    {
                        save_requested = true;
                    }
                });
                if let Some(note) = &self.key_notice {
                    ui.text(note).text_size(12).text_color(GREEN);
                }
                ui.spacer();
                ui.row().w_fill().justify_end().gap(10).children(|ui| {
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("取消").outline().w(84).clicked()
                    }) {
                        cancel_requested = true;
                    }
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("保存密钥")
                            .primary()
                            .w(104)
                            .disabled(!can_save)
                            .clicked()
                    }) {
                        save_requested = true;
                    }
                });
            });

        if cancel_requested {
            self.close_dialog_tree(key_dialog_window_id());
            ui.close_window();
            return;
        }
        if save_requested && can_save {
            match CredentialStore::set(&self.key_channel_id, &self.key_value) {
                Ok(()) => {
                    self.key_notice = None;
                    self.settings_notice = Some(format!("已保存 {channel_name} 的 API Key"));
                    self.close_dialog_tree(key_dialog_window_id());
                    ui.close_window();
                }
                Err(error) => self.key_notice = Some(error),
            }
        }
    }

    fn draw_category_form_window(&mut self, ui: &mut Ui<'_>) {
        if !self.category_form_open {
            ui.close_window();
            return;
        }
        let editing = self.category_edit_target.is_some();
        ui.set_title(if editing {
            "编辑分类"
        } else {
            "添加分类"
        });
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(category_form_window_id());
            ui.close_window();
            return;
        }
        let can_submit = !self.category_input.trim().is_empty();
        let input_theme = dialog_input_theme(ui.theme());
        let button_theme = dialog_button_theme(ui.theme());
        let mut submit = false;
        let mut cancel = false;

        ui.column()
            .w_fill()
            .h_fill()
            .p(20)
            .gap(10)
            .bg(SURFACE)
            .children(|ui| {
                ui.text("分类名称").text_size(13).text_color(TEXT);
                ui.with_theme(input_theme, |ui| {
                    if ui
                        .text_input(&mut self.category_input)
                        .placeholder("输入分类名称")
                        .autofocus()
                        .w_fill()
                        .submitted()
                    {
                        submit = true;
                    }
                });
                if let Some(error) = self.category_error.clone() {
                    ui.text(error).text_size(12).text_color(WARNING_COLOR);
                }
                ui.spacer();
                ui.row().w_fill().justify_end().gap(10).children(|ui| {
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("取消").outline().w(84).clicked()
                    }) {
                        cancel = true;
                    }
                    if ui.with_theme(button_theme, |ui| {
                        ui.button(if editing { "保存" } else { "添加" })
                            .icon(IconName::Check)
                            .primary()
                            .w(96)
                            .disabled(!can_submit)
                            .clicked()
                    }) {
                        submit = true;
                    }
                });
            });

        if cancel {
            self.close_dialog_tree(category_form_window_id());
            ui.close_window();
            return;
        }
        if submit && can_submit {
            self.submit_category_form();
            if !self.category_form_open {
                self.close_dialog_tree(category_form_window_id());
                ui.close_window();
            }
        }
    }

    fn draw_confirm_delete_window(&mut self, ui: &mut Ui<'_>) {
        ui.set_title("确认删除");
        let Some((title, message)) = self.confirm_delete_details() else {
            self.close_dialog_tree(confirm_dialog_window_id());
            ui.close_window();
            return;
        };
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(confirm_dialog_window_id());
            ui.close_window();
            return;
        }

        let button_theme = dialog_button_theme(ui.theme());
        let mut confirm = false;
        let mut cancel = false;

        ui.column()
            .w_fill()
            .h_fill()
            .p(20)
            .gap(12)
            .bg(SURFACE)
            .children(|ui| {
                ui.row().w_fill().gap(12).items_center().children(|ui| {
                    ui.icon(IconName::Warning)
                        .size(24)
                        .text_color(WARNING_COLOR);
                    ui.text(&title)
                        .font_semibold()
                        .text_size(15)
                        .text_color(TEXT)
                        .line_clamp(2)
                        .w_fill();
                });
                ui.text(&message)
                    .text_size(13)
                    .text_color(SUBTEXT)
                    .w_fill()
                    .line_clamp(3);
                ui.spacer();
                ui.row().w_fill().justify_end().gap(10).children(|ui| {
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("取消").outline().w(88).clicked()
                    }) {
                        cancel = true;
                    }
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("确认删除")
                            .icon(IconName::Trash)
                            .danger()
                            .w(116)
                            .clicked()
                    }) {
                        confirm = true;
                    }
                });
            });

        if cancel {
            self.close_dialog_tree(confirm_dialog_window_id());
            ui.close_window();
            return;
        }
        if confirm || ui.key_pressed(Key::Enter) {
            self.perform_pending_delete();
            self.close_dialog_tree(confirm_dialog_window_id());
            ui.close_window();
        }
    }

    fn backup_library(&mut self) {
        match self.store.backup_library(&self.db.path) {
            Ok(path) => self.settings_notice = Some(format!("已备份到 {}", path.display())),
            Err(error) => self.settings_notice = Some(error),
        }
    }

    fn restore_latest_backup(&mut self) {
        match self.store.restore_latest_backup(&self.db.path) {
            Ok(path) => {
                let state = self.store.state.clone();
                self.prompt = state.last_prompt;
                self.model = state.last_model;
                self.aspect_ratio = state.last_aspect_ratio;
                self.resolution = state.last_resolution;
                self.custom_ratio_w = state.last_custom_ratio_w;
                self.custom_ratio_h = state.last_custom_ratio_h;
                self.quantity = state.last_quantity;
                self.normalize_model_for_channel();
                self.normalize_resolution_for_channel();
                self.sync_storage_dir_inputs();
                self.refresh_size();
                self.save();
                self.settings_notice = Some(format!("已恢复 {}", path.display()));
            }
            Err(error) => self.settings_notice = Some(error),
        }
    }

    fn draw_template_editor_window(&mut self, ui: &mut Ui<'_>) {
        if !self.show_prompt_editor {
            ui.close_window();
            return;
        }
        let mut category_choices: Vec<(String, String)> = self
            .store
            .state
            .prompt_categories
            .iter()
            .map(|c| (c.clone(), c.clone()))
            .collect();
        if !category_choices
            .iter()
            .any(|(value, _)| value == &self.template_category)
            && !self.template_category.is_empty()
        {
            category_choices.push((
                self.template_category.clone(),
                self.template_category.clone(),
            ));
        }
        let editing = self.editing_template.is_some();
        ui.set_title(if editing {
            "编辑模板"
        } else {
            "新建模板"
        });
        let can_save =
            !self.template_name.trim().is_empty() && !self.template_prompt.trim().is_empty();

        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(template_editor_window_id());
            ui.close_window();
            return;
        }

        let input_theme = dialog_input_theme(ui.theme());
        let button_theme = dialog_button_theme(ui.theme());
        let mut close_requested = false;
        let mut save_requested = false;
        let mut open_category = false;

        ui.column()
            .w_fill()
            .h_fill()
            .gap(0)
            .bg(SURFACE)
            .children(|ui| {
                ui.column().w_fill().h_fill().p(22).gap(14).children(|ui| {
                    ui.column().w_fill().gap(8).children(|ui| {
                        ui.text("标题").text_size(13).text_color(TEXT);
                        ui.with_theme(input_theme, |ui| {
                            ui.text_input(&mut self.template_name)
                                .placeholder("请输入模板标题")
                                .autofocus()
                                .w_fill();
                        });
                    });
                    ui.column().w_fill().gap(8).children(|ui| {
                        ui.row().w_fill().items_center().children(|ui| {
                            ui.text("分类").text_size(13).text_color(TEXT);
                            ui.spacer();
                            if ui.with_theme(button_theme, |ui| {
                                ui.button("新建分类")
                                    .icon(IconName::Plus)
                                    .outline()
                                    .small()
                                    .clicked()
                            }) {
                                open_category = true;
                            }
                        });
                        ui.with_theme(input_theme, |ui| {
                            ui.select(&mut self.template_category, &category_choices)
                                .w_fill();
                        });
                    });
                    ui.column().w_fill().gap(8).children(|ui| {
                        ui.text("内容").text_size(13).text_color(TEXT);
                        ui.with_theme(input_theme, |ui| {
                            ui.textarea(&mut self.template_prompt)
                                .placeholder("请输入提示词内容")
                                .multiline(6)
                                .w_fill();
                        });
                    });
                });
                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                ui.row()
                    .w_fill()
                    .h(64)
                    .px(22)
                    .items_center()
                    .justify_end()
                    .gap(10)
                    .bg(SURFACE)
                    .children(|ui| {
                        if ui.with_theme(button_theme, |ui| {
                            ui.button("取消").outline().w(84).clicked()
                        }) {
                            close_requested = true;
                        }
                        if ui.with_theme(button_theme, |ui| {
                            ui.button("保存模板")
                                .icon(IconName::Check)
                                .primary()
                                .w(128)
                                .disabled(!can_save)
                                .clicked()
                        }) {
                            save_requested = true;
                        }
                    });
            });

        if open_category {
            self.open_category_form_from(None, template_editor_window_id());
        }
        if close_requested {
            self.close_dialog_tree(template_editor_window_id());
            ui.close_window();
            return;
        }
        if save_requested && self.save_template_editor() {
            self.close_dialog_tree(template_editor_window_id());
            ui.close_window();
        }
    }

    fn export_project(&mut self) {
        let export_root = self.store.root.join("exports");
        let project_name = format!("lumen-project-{}", Utc::now().format("%Y%m%d-%H%M%S"));
        let project_dir = export_root.join(&project_name);
        let assets_dir = project_dir.join("assets");
        if let Err(error) = fs::create_dir_all(&assets_dir) {
            self.generated_notice = Some(format!("项目导出失败：{error}"));
            return;
        }
        let mut exported_assets = Vec::new();
        let mut index_map = vec![None; self.local_assets.len()];
        for (index, source) in self.local_assets.iter().enumerate() {
            if !source.is_file() {
                continue;
            }
            let extension = source
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("png");
            let file_name = format!("{index:04}.{extension}");
            let destination = assets_dir.join(&file_name);
            if fs::copy(source, &destination).is_ok() {
                index_map[index] = Some(exported_assets.len());
                exported_assets.push(format!("assets/{file_name}"));
            }
        }
        let mut canvas_scene = self.canvas_scene.clone();
        for node in &mut canvas_scene.nodes {
            node.asset_index = index_map
                .get(node.asset_index)
                .and_then(|index| *index)
                .unwrap_or_default();
        }
        let reference_asset = self
            .reference_paths
            .first()
            .and_then(|path| self.local_assets.iter().position(|item| item == path))
            .and_then(|index| index_map.get(index).and_then(|value| *value))
            .and_then(|index| exported_assets.get(index).cloned());
        let reference_assets = self
            .reference_paths
            .iter()
            .filter_map(|path| self.local_assets.iter().position(|item| item == path))
            .filter_map(|index| index_map.get(index).and_then(|value| *value))
            .filter_map(|index| exported_assets.get(index).cloned())
            .collect();
        let export = ProjectExport {
            format: "lumen-project-v2".into(),
            exported_at: Utc::now().to_rfc3339(),
            prompt: self.prompt.clone(),
            model: self.model.clone(),
            size: self.size.clone(),
            quantity: self.quantity.clone(),
            channel: self.channel.clone(),
            aspect_ratio: self.aspect_ratio.clone(),
            resolution: self.resolution.clone(),
            quality: self.quality.clone(),
            output_format: self.output_format.clone(),
            custom_ratio_w: self.custom_ratio_w.clone(),
            custom_ratio_h: self.custom_ratio_h.clone(),
            custom_quantity: self.custom_quantity.clone(),
            canvas_scene,
            assets: exported_assets,
            reference_asset,
            reference_name: self.reference_names.first().cloned().unwrap_or_default(),
            reference_assets,
        };
        let file = project_dir.join("project.json");
        match serde_json::to_vec_pretty(&export) {
            Ok(json) => match fs::write(&file, json) {
                Ok(()) => {
                    self.generated_notice = Some(format!(
                        "项目已导出到 {}，包含 {} 个资源",
                        project_dir.display(),
                        export.assets.len()
                    ));
                }
                Err(error) => {
                    self.generated_notice = Some(format!("项目清单写入失败：{error}"));
                }
            },
            Err(error) => self.generated_notice = Some(format!("项目序列化失败：{error}")),
        }
    }

    /// 弹窗的直接父窗口（唯一事实来源）：决定 .parent 归属、叠放位置、层级可见性与关闭级联。
    /// `None` 表示独立顶层窗口；`Some(Window::MAIN)` 表示主窗口下的从属弹窗；其余为多层叠放的子弹窗。
    fn dialog_parent(&self, id: cpui::Window) -> Option<cpui::Window> {
        if id == cpui::Window::MAIN
            || id == settings_window_id()
            || id == redraw_window_id()
            || id == preview_window_id()
        {
            None
        } else if id == template_editor_window_id() {
            Some(self.template_editor_parent)
        } else if id == category_form_window_id() {
            Some(self.category_form_parent)
        } else if id == confirm_dialog_window_id() {
            Some(self.confirm_parent)
        } else if id == update_dialog_window_id() {
            Some(self.update_dialog_parent)
        } else if id == key_dialog_window_id() {
            Some(settings_window_id())
        } else {
            Some(cpui::Window::MAIN)
        }
    }

    fn window_should_be_open(&self, id: cpui::Window) -> bool {
        let own_open = if id == settings_window_id() {
            self.show_settings
        } else if id == redraw_window_id() {
            self.show_local_redraw
        } else if id == project_form_window_id() {
            self.show_project_form
        } else if id == template_editor_window_id() {
            self.show_prompt_editor
        } else if id == template_picker_window_id() {
            self.show_template
        } else if id == category_form_window_id() {
            self.category_form_open
        } else if id == key_dialog_window_id() {
            self.show_key_dialog
        } else if id == confirm_dialog_window_id() {
            self.pending_delete.is_some()
        } else if id == update_dialog_window_id() {
            self.show_update_dialog
        } else if id == preview_window_id() {
            self.preview_item.is_some()
        } else if id == canvas_ai_window_id() {
            self.show_canvas_ai
        } else {
            false
        };
        if !own_open {
            return false;
        }
        // 多层共存：父弹窗关闭时，叠放在它上方的子弹窗一并视为关闭，绝不单独重开成孤儿窗口。
        match self.dialog_parent(id) {
            Some(parent) if parent != id && parent != cpui::Window::MAIN => {
                self.window_should_be_open(parent)
            }
            _ => true,
        }
    }

    fn window_options(&self, id: cpui::Window) -> Options {
        let options = if id == settings_window_id() {
            settings_window_options()
        } else if id == redraw_window_id() {
            // 独立顶层窗口：macOS 原生标题栏红绿灯可最小化/全屏/关闭，Windows/Linux 原生标题栏。
            Options::new("局部重绘")
                .size(1240, 800)
                .min_size(980, 640)
                .resizable(true)
                .centered()
        } else if id == project_form_window_id() {
            let create = self.project_form_mode == ProjectFormMode::Create;
            Options::new(if create {
                "新建项目"
            } else {
                "导入项目"
            })
            .size(580, if create { 360 } else { 310 })
            .resizable(false)
            .centered()
        } else if id == template_editor_window_id() {
            Options::new(if self.editing_template.is_some() {
                "编辑模板"
            } else {
                "新建模板"
            })
            .size(560, 470)
            .min_size(480, 440)
            .resizable(true)
            .centered()
        } else if id == template_picker_window_id() {
            Options::new("选择提示词模板")
                .size(960, 640)
                .min_size(760, 480)
                .resizable(true)
                .centered()
        } else if id == category_form_window_id() {
            Options::new(if self.category_edit_target.is_some() {
                "编辑分类"
            } else {
                "添加分类"
            })
            .size(420, 205)
            .resizable(false)
            .centered()
        } else if id == key_dialog_window_id() {
            Options::new("设置 API Key")
                .size(460, 250)
                .resizable(false)
                .centered()
        } else if id == confirm_dialog_window_id() {
            Options::new("确认删除")
                .size(450, 205)
                .resizable(false)
                .centered()
        } else if id == update_dialog_window_id() {
            Options::new("软件更新")
                .size(560, 256)
                .resizable(false)
                .centered()
                .icon(self.logo.clone())
        } else if id == preview_window_id() {
            Options::new("原图预览")
                .size(1080, 800)
                .min_size(520, 380)
                .resizable(true)
                .centered()
        } else if id == canvas_ai_window_id() {
            Options::new(self.canvas_ai.label())
                .size(480, 380)
                .resizable(false)
                .centered()
        } else {
            Options::new("窗口").size(480, 320).centered()
        };

        let options = match self.dialog_parent(id) {
            Some(parent) if parent != id => options.parent(parent),
            _ => options,
        };

        // 子窗口叠放在其他弹窗上时采用相对父窗口左上角的错位层叠（而非正中心对齐遮挡），
        // 让每一层的原生标题栏与关键列表区域都保持可见可点；并限制在当前显示器工作区内。
        if let Some(parent) = self.dialog_parent(id)
            && parent != cpui::Window::MAIN
            && parent != id
            && let Some((_, (px, py), (pw, ph))) = self
                .window_geometry
                .iter()
                .find(|(window, _, _)| *window == parent)
        {
            let (offset_x, offset_y) =
                if id == template_editor_window_id() && parent == template_picker_window_id() {
                    // 选择模板(960宽)左侧分类栏 220 宽完全露出，顶部「新建模板」按钮与右侧列表边缘同时可见。
                    (236.0, 52.0)
                } else if id == update_dialog_window_id() {
                    // 系统更新弹窗相对父窗口（如设置窗口）居中显示，贴近原生系统提示体验。
                    ((pw - 560.0).max(16.0) * 0.5, (ph - 256.0).max(16.0) * 0.5)
                } else {
                    (48.0, 56.0)
                };
            let mut x = px + offset_x;
            let mut y = py + offset_y;
            if let Some((ax, ay, aw, ah)) = self.work_area {
                let (win_w, win_h) = options.size;
                let min_x = ax + 8.0;
                let min_y = ay + 8.0;
                let max_x = (ax + aw - win_w - 8.0).max(min_x);
                let max_y = (ay + ah - win_h - 8.0).max(min_y);
                x = x.clamp(min_x, max_x);
                y = y.clamp(min_y, max_y);
            }
            return options.position(x, y);
        }
        options
    }

    fn reset_dialog_state(&mut self, id: cpui::Window) {
        if id == settings_window_id() {
            self.show_settings = false;
        } else if id == redraw_window_id() {
            self.show_local_redraw = false;
            self.local_redraw_drawing = false;
        } else if id == project_form_window_id() {
            self.show_project_form = false;
            self.project_form_error = None;
        } else if id == template_editor_window_id() {
            self.show_prompt_editor = false;
            self.editing_template = None;
        } else if id == template_picker_window_id() {
            self.show_template = false;
        } else if id == category_form_window_id() {
            self.category_form_open = false;
            self.category_edit_target = None;
            self.category_input.clear();
            self.category_error = None;
        } else if id == key_dialog_window_id() {
            self.show_key_dialog = false;
            self.key_notice = None;
        } else if id == confirm_dialog_window_id() {
            self.pending_delete = None;
        } else if id == update_dialog_window_id() {
            self.show_update_dialog = false;
        } else if id == preview_window_id() {
            self.preview_item = None;
        } else if id == canvas_ai_window_id() {
            self.show_canvas_ai = false;
        }
    }

    /// 关闭指定弹窗及其所有子层弹窗的内部状态。
    /// CPUI 的 `ui.close_window()` 会级联销毁 `.parent` 子窗口但不逐个回调 `close_requested`，
    /// 因此内部主动关窗时必须同步清掉子层布尔状态，防止子窗口被状态同步重新打开。
    fn close_dialog_tree(&mut self, id: cpui::Window) {
        let mut to_close = vec![id];
        let mut index = 0;
        while index < to_close.len() {
            let parent = to_close[index];
            for child in secondary_window_ids() {
                if self.dialog_parent(child) == Some(parent) && !to_close.contains(&child) {
                    to_close.push(child);
                }
            }
            index += 1;
        }
        for window in &to_close {
            self.reset_dialog_state(*window);
        }
        self.raise_windows.retain(|w| !to_close.contains(w));
    }

    fn record_window_geometry(&mut self, ui: &Ui<'_>) {
        let id = ui.window();
        let size = ui.window_size();
        if let Some(pos) = ui.window_position() {
            if let Some(entry) = self
                .window_geometry
                .iter_mut()
                .find(|(window, _, _)| *window == id)
            {
                entry.1 = pos;
                entry.2 = size;
            } else {
                self.window_geometry.push((id, pos, size));
            }
        }
        if let Some(area) = ui.window_monitor().map(|monitor| monitor.work_area) {
            self.work_area = Some((area.x, area.y, area.w, area.h));
        }
    }

    fn close_all_dialog_states(&mut self) {
        self.show_settings = false;
        self.show_key_dialog = false;
        self.show_local_redraw = false;
        self.local_redraw_drawing = false;
        self.show_project_form = false;
        self.project_form_error = None;
        self.show_prompt_editor = false;
        self.editing_template = None;
        self.show_template = false;
        self.category_form_open = false;
        self.category_edit_target = None;
        self.category_input.clear();
        self.category_error = None;
        self.show_canvas_ai = false;
        self.pending_delete = None;
        self.show_update_dialog = false;
        self.preview_item = None;
        self.raise_windows.clear();
    }

    fn draw_preview_window(&mut self, ui: &mut Ui<'_>) {
        let Some((bitmap, caption)) = self.preview_item.clone() else {
            ui.close_window();
            return;
        };
        let (bw, bh) = bitmap.size();
        ui.set_title(format_args!("{caption} · 原图预览"));
        if ui.key_pressed(Key::Escape) {
            self.preview_item = None;
            ui.close_window();
            return;
        }
        let (win_w, win_h) = ui.window_size();
        let max_w = (win_w - 40.0).max(160.0);
        let max_h = (win_h - 92.0).max(120.0);
        let (dw, dh) = fit_image_size(&bitmap, max_w, max_h);

        ui.column()
            .w_fill()
            .h_fill()
            .p(20)
            .gap(10)
            .bg(BG)
            .children(|ui| {
                ui.row().w_fill().items_center().gap(12).children(|ui| {
                    ui.text(&caption)
                        .font_semibold()
                        .text_size(14)
                        .text_color(TEXT)
                        .line_clamp(1)
                        .w_fill();
                    ui.text(format!("{bw} × {bh}"))
                        .text_size(12)
                        .text_color(SUBTEXT);
                });
                ui.row()
                    .w_fill()
                    .h_fill()
                    .justify_center()
                    .items_center()
                    .bg(Color::hex(0x0E0F12))
                    .rounded(8)
                    .children(|ui| {
                        ui.image(&bitmap).size(dw, dh).alt(&caption);
                    });
            });
    }

    fn reconcile_windows(&mut self, open_windows: &[cpui::Window]) -> WindowReconcilePlan {
        let mut plan = WindowReconcilePlan::default();
        if !open_windows.contains(&cpui::Window::MAIN) {
            // 主窗口关闭时一并关闭所有原生弹窗窗口并退出应用，避免残留孤儿窗口。
            self.close_all_dialog_states();
            for window in open_windows {
                if *window != cpui::Window::MAIN {
                    plan.close.push(*window);
                }
            }
            plan.quit = true;
            return plan;
        }
        // 父窗口不在时其子层弹窗也不应独立存在（框架级联销毁不回调 close_requested），
        // 统一清掉状态，避免 reconcile 把失去父窗口的子弹窗重开成孤儿窗口。
        for window in secondary_window_ids() {
            if !self.window_should_be_open(window) {
                self.reset_dialog_state(window);
            }
        }
        for window in secondary_window_ids() {
            let should_open = self.window_should_be_open(window);
            let is_open = open_windows.contains(&window);
            if should_open && !is_open {
                plan.open.push((window, self.window_options(window)));
            } else if !should_open && is_open {
                plan.close.push(window);
            }
        }
        for window in std::mem::take(&mut self.raise_windows) {
            if self.window_should_be_open(window) && !plan.open.iter().any(|(id, _)| *id == window)
            {
                plan.open.push((window, self.window_options(window)));
            }
        }
        plan
    }

    fn draw_secondary_window_for(&mut self, id: cpui::Window, ui: &mut Ui<'_>) {
        self.record_window_geometry(ui);
        if id != settings_window_id() && ui.shortcut_pressed(Shortcut::command(',')) {
            self.show_settings = true;
            self.raise_windows.push(settings_window_id());
        }
        if !self.window_should_be_open(id) {
            self.close_dialog_tree(id);
            ui.close_window();
            return;
        }
        if id == settings_window_id() {
            self.draw_settings_window(ui);
        } else if id == redraw_window_id() {
            self.draw_local_redraw_window(ui);
        } else if id == project_form_window_id() {
            self.draw_project_form_window(ui);
        } else if id == template_editor_window_id() {
            self.draw_template_editor_window(ui);
        } else if id == template_picker_window_id() {
            self.draw_template_picker_window(ui);
        } else if id == category_form_window_id() {
            self.draw_category_form_window(ui);
        } else if id == key_dialog_window_id() {
            self.draw_key_dialog_window(ui);
        } else if id == confirm_dialog_window_id() {
            self.draw_confirm_delete_window(ui);
        } else if id == update_dialog_window_id() {
            self.draw_update_dialog_window(ui);
        } else if id == preview_window_id() {
            self.draw_preview_window(ui);
        } else if id == canvas_ai_window_id() {
            self.draw_canvas_ai_window(ui);
        } else {
            ui.close_window();
        }
    }

    /// 在每次窗口 ui 帧末尾用 `ui.open_window` 同步窗口打开与前置请求。
    /// CPUI 0.2.0 的 runner 在普通点击帧后不会调用 `App::update`，但会立即执行当前帧的
    /// `ui.open_window` 请求；`ui.is_window_open` 则始终保持最新已打开窗口集合，避免重复抢焦点。
    fn sync_windows(&mut self, ui: &mut Ui<'_>) {
        let mut to_open: Vec<cpui::Window> = Vec::new();
        for window in std::mem::take(&mut self.raise_windows) {
            if self.window_should_be_open(window) && !to_open.contains(&window) {
                to_open.push(window);
            }
        }
        for window in secondary_window_ids() {
            if self.window_should_be_open(window)
                && !ui.is_window_open(window)
                && !to_open.contains(&window)
            {
                to_open.push(window);
            }
        }
        for window in to_open {
            let options = self.window_options(window);
            ui.open_window(window, options);
        }
    }

    fn draw_main_window(&mut self, ui: &mut Ui<'_>) {
        self.record_window_geometry(ui);
        let reference_selection = ui
            .file_dialog_result("reference-images")
            .or_else(|| ui.file_dialog_result("reference-image"))
            .map(<[PathBuf]>::to_vec);
        if let Some(paths) = reference_selection {
            match self.set_reference_paths(&paths) {
                Ok(()) => {
                    self.generation_status = Some(format!(
                        "已导入 {} 张参考图到本地资料库",
                        paths.len().min(16)
                    ));
                }
                Err(error) => self.generation_status = Some(format!("参考图导入失败：{error}")),
            }
        }
        let was_generating = self.generation_busy;
        if self.canvas_drag.is_none() {
            self.poll_generation();
        }
        if self.generation_busy {
            ui.request_repaint_after(Duration::from_millis(160));
        } else if was_generating
            && self.page == Page::Canvas
            && let Some(note) = &self.generation_status
        {
            ui.toast(note).key("canvas-generation");
        }
        self.poll_connection();
        self.poll_model_fetch();
        if self.model_fetch_busy {
            ui.request_repaint_after(Duration::from_millis(100));
        }
        self.poll_updates(ui);
        if ui.shortcut_pressed(Shortcut::command(',')) {
            self.open_settings_window(ui);
        }
        self.flush_prompt_save(ui);
        self.draw_topbar(ui);
        ui.column()
            .w_fill()
            .h(Sizing::FILL)
            .children(|ui| match self.page {
                Page::Studio => self.draw_studio(ui),
                Page::Projects => self.draw_projects(ui),
                Page::Canvas => self.draw_canvas(ui),
                Page::History => self.draw_history(ui),
                Page::Prompts => self.draw_prompts(ui),
            });
        if self.generated_notice.is_some() {
            ui.request_repaint_after(std::time::Duration::from_secs(3));
        }
    }

    fn flush_prompt_save(&mut self, ui: &mut Ui<'_>) {
        if !self.prompt_save_pending {
            return;
        }
        let now = Instant::now();
        let due = self
            .last_prompt_persist
            .is_none_or(|last| now.duration_since(last) >= Duration::from_millis(500));
        if due {
            self.save();
        } else {
            ui.request_repaint_after(Duration::from_millis(100));
        }
    }
}

#[derive(Default)]
struct WindowReconcilePlan {
    open: Vec<(cpui::Window, Options)>,
    close: Vec<cpui::Window>,
    quit: bool,
}

impl App for Workbench {
    fn update(&mut self, app: &mut cpui::AppControl<'_>) {
        let plan = self.reconcile_windows(app.windows());
        for (window, options) in plan.open {
            app.open_window(window, options);
        }
        for window in plan.close {
            app.close_window(window);
        }
        if plan.quit {
            app.quit();
        }
    }

    fn close_requested(&mut self, window: cpui::Window) -> bool {
        // 原生红灯、系统标题栏关闭或 ⌘W 走这里：同步本窗口及子层弹窗状态，App::update 不会再重开。
        if window == cpui::Window::MAIN {
            self.close_all_dialog_states();
        } else {
            self.close_dialog_tree(window);
        }
        true
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.window() != cpui::Window::MAIN {
            let id = ui.window();
            self.draw_secondary_window_for(id, ui);
        } else {
            self.draw_main_window(ui);
        }
        self.sync_windows(ui);
    }
}

fn main() -> Result<(), cpui::Error> {
    let dark = Workbench::theme();
    let light = Theme::light()
        .with_accent(ACCENT)
        .with_font_size(14.0)
        .with_radius(10.0);
    let app_icon =
        Bitmap::from_png(include_bytes!("../assets/lumen-logo.png")).expect("lumen-logo");
    let options = Options::new("Lumen · AI 生图工作台")
        .size(1440, 920)
        .min_size(980, 680)
        .appearance(Appearance::Dark)
        .themes(light, dark)
        .icon(app_icon)
        .app_id("ai.lumen.workbench")
        .locale(cpui::Locale::zh_cn());
    let workbench = Workbench::new(app_data_dir());
    updates::start(workbench.auto_check_update);
    let result = cpui::run(options, workbench);
    if result.is_ok() {
        updates::after_exit();
    }
    result
}

#[cfg(test)]
mod canvas_tests;

#[cfg(test)]
mod update_ui_tests {
    use super::*;

    #[test]
    fn update_ui_action_mapping_covers_states_and_delivery() {
        let check = (UpdateUiAction::Check, true, "检查更新");
        assert_eq!(update_ui_action(&updates::UpdateState::Idle, false), check);
        assert_eq!(update_ui_action(&updates::UpdateState::Latest, true), check);
        assert_eq!(
            update_ui_action(&updates::UpdateState::Checking, true),
            (UpdateUiAction::None, false, "正在检查…")
        );
        let found = updates::UpdateState::Found {
            version: "0.2.0".into(),
            notes: String::new(),
        };
        assert_eq!(
            update_ui_action(&found, true),
            (UpdateUiAction::Install, true, "立即更新")
        );
        assert_eq!(
            update_ui_action(&found, false),
            (UpdateUiAction::OpenPage, true, "前往下载")
        );
        let downloading = updates::UpdateState::Downloading {
            version: "0.2.0".into(),
            percent: 42,
        };
        assert_eq!(
            update_ui_action(&downloading, true),
            (UpdateUiAction::None, false, "正在下载")
        );
        let ready = updates::UpdateState::Ready {
            version: "0.2.0".into(),
        };
        assert_eq!(
            update_ui_action(&ready, true),
            (UpdateUiAction::Restart, true, "重启并安装")
        );
        assert_eq!(
            update_ui_action(&updates::UpdateState::Failed("x".into()), true).0,
            UpdateUiAction::Check
        );
        assert_eq!(
            update_ui_action(&updates::UpdateState::InstallFailed("x".into()), true).0,
            UpdateUiAction::Install
        );
        assert_eq!(
            update_ui_action(&updates::UpdateState::Off, false).0,
            UpdateUiAction::OpenPage
        );
    }

    #[test]
    fn legacy_state_without_auto_check_defaults_to_enabled() {
        let mut value = serde_json::to_value(AppState::default()).unwrap();
        value.as_object_mut().unwrap().remove("auto_check_update");
        let restored: AppState = serde_json::from_value(value).unwrap();
        assert!(restored.auto_check_update);
    }

    #[test]
    fn about_page_renders_software_update_card_in_offscreen_settings_window() {
        let Ok(mut target) = cpui::Offscreen::new(940.0, 1500.0, 1.0) else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("lumen-update-ui-test-{}", Uuid::new_v4()));
        let mut app = Workbench::new(dir.clone());
        app.settings_section = "关于".into();
        app.show_settings = true;
        let win = settings_window_id();
        let open_ids = [cpui::Window::MAIN, win];
        let mut ctx = cpui::Context::new(Workbench::theme());
        ctx.set_locale(cpui::Locale::zh_cn());
        ctx.set_windows(win, &open_ids);
        for step in 0..3u64 {
            ctx.input.time = Some(std::time::Instant::now() + Duration::from_millis(step * 300));
            let _ = ctx.frame(&mut target, &mut app);
        }
        let labels: Vec<String> = ctx
            .accessibility()
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label())
            .map(str::to_owned)
            .collect();
        let has_switch = ctx
            .accessibility()
            .nodes
            .iter()
            .any(|(_, node)| node.role() == cpui::accesskit::Role::Switch);
        assert!(has_switch, "auto-check switch should be rendered");
        assert!(labels.iter().any(|l| l == "前往下载"), "labels: {labels:?}");
        assert!(labels.iter().any(|l| l == "发布页"), "labels: {labels:?}");
        assert!(
            labels.iter().any(|l| l == "关于"),
            "sidebar labels: {labels:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
