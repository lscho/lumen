use serde::Deserialize;
use serde::Serialize;
use std::fs;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

use crate::app::config::AppState;
use crate::app::config::default_custom_ratio_part;
use crate::canvas::CanvasScene;

pub(crate) const PROJECT_FILE_NAME: &str = "project.json";

pub(crate) const PROJECT_FORMAT: &str = "lumen-canvas-project-v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CanvasProjectEntry {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) dir: String,
    pub(crate) updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CanvasProjectFile {
    #[serde(default = "default_project_format")]
    pub(crate) format: String,
    #[serde(default)]
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) created_at: String,
    #[serde(default, alias = "exported_at")]
    pub(crate) updated_at: String,
    #[serde(default)]
    pub(crate) prompt: String,
    #[serde(alias = "canvas_scene", default = "empty_canvas_scene")]
    pub(crate) scene: CanvasScene,
    #[serde(default)]
    pub(crate) assets: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ActiveCanvasProject {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) dir: PathBuf,
    pub(crate) created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectFormMode {
    Create,
    Import,
}

pub(crate) fn default_project_format() -> String {
    PROJECT_FORMAT.into()
}

pub(crate) fn empty_canvas_scene() -> CanvasScene {
    CanvasScene {
        nodes: Vec::new(),
        selected: 0,
        selected_ids: Vec::new(),
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
    }
}

pub(crate) fn format_project_date(raw: &str) -> String {
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(raw) {
        return parsed
            .with_timezone(&chrono::Local)
            .format("%Y年%-m月%-d日")
            .to_string();
    }
    raw.chars().take(10).collect()
}

pub(crate) fn is_safe_relative_asset(rel: &str) -> bool {
    let path = Path::new(rel);
    !path.is_absolute() && !path.components().any(|c| matches!(c, Component::ParentDir))
}

pub(crate) fn write_project_file(dir: &Path, file: &CanvasProjectFile) -> Result<(), String> {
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

pub(crate) fn read_project_file(dir: &Path) -> Result<CanvasProjectFile, String> {
    let path = dir.join(PROJECT_FILE_NAME);
    let bytes = fs::read(&path)
        .map_err(|_| format!("所选目录中未找到 {PROJECT_FILE_NAME}，不是有效的项目目录"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("项目文件 {PROJECT_FILE_NAME} 格式无效：{error}"))
}

pub(crate) fn directory_is_empty(dir: &Path) -> Result<bool, String> {
    if !dir.exists() {
        return Err("所选目录不存在，请先创建文件夹或重新选择".into());
    }
    if !dir.is_dir() {
        return Err("所选路径不是文件夹".into());
    }
    let mut entries = fs::read_dir(dir).map_err(|error| format!("无法读取目录内容：{error}"))?;
    Ok(entries.next().is_none())
}

pub(crate) fn normalize_canvas_projects(state: &mut AppState) {
    let mut seen = Vec::new();
    state.canvas_projects.retain(|entry| {
        let dir = entry.dir.trim();
        !dir.is_empty() && !seen.iter().any(|existing: &String| existing == dir) && {
            seen.push(dir.to_string());
            true
        }
    });
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ProjectExport {
    pub(crate) format: String,
    pub(crate) exported_at: String,
    pub(crate) prompt: String,
    pub(crate) model: String,
    pub(crate) size: String,
    pub(crate) quantity: String,
    pub(crate) channel: String,
    #[serde(default)]
    pub(crate) canvas_scene: CanvasScene,
    #[serde(default)]
    pub(crate) assets: Vec<String>,
    #[serde(default)]
    pub(crate) reference_asset: Option<String>,
    #[serde(default)]
    pub(crate) reference_name: String,
    #[serde(default)]
    pub(crate) aspect_ratio: String,
    #[serde(default)]
    pub(crate) resolution: String,
    #[serde(default)]
    pub(crate) quality: String,
    #[serde(default)]
    pub(crate) output_format: String,
    #[serde(default = "default_custom_ratio_part", alias = "custom_width")]
    pub(crate) custom_ratio_w: String,
    #[serde(default = "default_custom_ratio_part", alias = "custom_height")]
    pub(crate) custom_ratio_h: String,
    #[serde(default)]
    pub(crate) custom_quantity: String,
    #[serde(default)]
    pub(crate) reference_assets: Vec<String>,
}
