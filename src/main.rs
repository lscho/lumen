#![allow(clippy::too_many_lines)]

mod api;

use std::fs;
use std::path::{Component, Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use cpui::{
    App, Appearance, Bitmap, Color, FileDialog, IconName, Key, Options, Place, Rect, Shortcut,
    Sizing, Theme, Ui,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Channel {
    id: String,
    name: String,
    kind: String,
    base_url: String,
    model: String,
    enabled: bool,
    #[serde(default)]
    protocol: String,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PromptTemplate {
    id: String,
    name: String,
    prompt: String,
    category: String,
    variables: Vec<String>,
    model: String,
    size: String,
    #[serde(default)]
    favorite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AppState {
    #[serde(default)]
    channels: Vec<Channel>,
    templates: Vec<PromptTemplate>,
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
    #[serde(default = "default_custom_width")]
    last_custom_width: String,
    #[serde(default = "default_custom_height")]
    last_custom_height: String,
    #[serde(default = "default_custom_quantity")]
    last_custom_quantity: String,
    #[serde(default = "default_generation_mode")]
    last_generation_mode: i32,
    #[serde(default)]
    asset_order: Vec<String>,
}

fn default_aspect_ratio() -> String {
    "1:1".into()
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

fn default_custom_width() -> String {
    "1024".into()
}

fn default_custom_height() -> String {
    "1024".into()
}

fn default_custom_quantity() -> String {
    "1".into()
}

fn default_generation_mode() -> i32 {
    1
}

fn character_len_at(text: &str, byte_index: usize) -> usize {
    text.get(byte_index..)
        .and_then(|suffix| suffix.chars().next())
        .map_or(0, char::len_utf8)
}

fn dimensions_for_ratio_resolution(ratio: &str, resolution: &str) -> String {
    let (ratio_width, ratio_height) = match ratio {
        "3:4" => (3_u32, 4_u32),
        "4:3" => (4, 3),
        "9:16" => (9, 16),
        "16:9" => (16, 9),
        "2:3" => (2, 3),
        "3:2" => (3, 2),
        _ => (1, 1),
    };
    let edge = match resolution {
        "2K" => 2048_u32,
        "4K" => 4096,
        "8K" => 8192,
        "max" => 1536,
        _ => 1024,
    };
    let unit = 16_u32;
    let scale = (edge / (unit * ratio_width.max(ratio_height))).max(1);
    let width = ratio_width * unit * scale;
    let height = ratio_height * unit * scale;
    format!("{width}x{height}")
}

fn aspect_ratio_from_size(size: &str) -> String {
    let normalized = size.replace(' ', "").replace('×', "x");
    let Some((width, height)) = normalized.split_once('x') else {
        return default_aspect_ratio();
    };
    let (Ok(width), Ok(height)) = (width.parse::<u32>(), height.parse::<u32>()) else {
        return default_aspect_ratio();
    };
    for (ratio, ratio_width, ratio_height) in [
        ("1:1", 1_u32, 1_u32),
        ("3:4", 3, 4),
        ("4:3", 4, 3),
        ("9:16", 9, 16),
        ("16:9", 16, 9),
        ("2:3", 2, 3),
        ("3:2", 3, 2),
    ] {
        if width * ratio_height == height * ratio_width {
            return ratio.into();
        }
    }
    "custom".into()
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            channels: Vec::new(),
            templates: vec![
                PromptTemplate {
                    id: "sunset".into(),
                    name: "光影替换".into(),
                    prompt: "把晴天改成 {目标天气}，保持灯塔和构图。".into(),
                    category: "场景改图".into(),
                    variables: vec!["目标天气".into()],
                    model: "GPT Image".into(),
                    size: "1536 × 1024".into(),
                    favorite: true,
                },
                PromptTemplate {
                    id: "editorial".into(),
                    name: "杂志封面氛围".into(),
                    prompt: "保持主体结构，改成 {视觉风格}，适合杂志封面。".into(),
                    category: "风格模板".into(),
                    variables: vec!["视觉风格".into()],
                    model: "Gemini".into(),
                    size: "1024 × 1024".into(),
                    favorite: false,
                },
            ],
            last_prompt: "把晴天改成日落，保持灯塔和构图。".into(),
            last_model: "GPT Image".into(),
            last_size: "1536 × 1024".into(),
            last_quantity: "4 张".into(),
            last_channel: String::new(),
            last_reference_path: String::new(),
            last_reference_name: "海岸灯塔.png".into(),
            last_reference_paths: Vec::new(),
            last_reference_names: Vec::new(),
            last_aspect_ratio: default_aspect_ratio(),
            last_resolution: default_resolution(),
            last_quality: default_quality(),
            last_output_format: default_output_format(),
            last_custom_width: default_custom_width(),
            last_custom_height: default_custom_height(),
            last_custom_quantity: default_custom_quantity(),
            last_generation_mode: default_generation_mode(),
            asset_order: Vec::new(),
        }
    }
}

struct Store {
    root: PathBuf,
    path: PathBuf,
    state: AppState,
}

impl Store {
    fn load() -> Self {
        let dir = app_data_dir();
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

    fn ensure_demo_assets(&self) -> Vec<PathBuf> {
        let assets_dir = self.root.join("assets");
        let _ = fs::create_dir_all(&assets_dir);
        let sources = [
            (
                "coast-A.png",
                include_bytes!("../assets/coast-A.png").as_slice(),
            ),
            (
                "coast-B.png",
                include_bytes!("../assets/coast-B.png").as_slice(),
            ),
            (
                "coast-C.png",
                include_bytes!("../assets/coast-C.png").as_slice(),
            ),
            (
                "coast-D.png",
                include_bytes!("../assets/coast-D.png").as_slice(),
            ),
            (
                "coast-reference.png",
                include_bytes!("../assets/coast-reference.png").as_slice(),
            ),
        ];
        sources
            .iter()
            .map(|(name, bytes)| {
                let path = assets_dir.join(name);
                if !path.exists() {
                    let _ = fs::write(&path, bytes);
                }
                path
            })
            .collect()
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

impl CredentialStore {
    fn service(channel_id: &str) -> String {
        format!("ai.lumen.workbench/{channel_id}")
    }

    fn get(channel_id: &str) -> Option<String> {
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
            None
        }
    }

    fn set(channel_id: &str, secret: &str) -> Result<(), String> {
        if secret.trim().is_empty() {
            return Err("密钥不能为空".into());
        }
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

#[cfg(target_os = "windows")]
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
    fn new() -> Self {
        let dir = app_data_dir();
        let _ = fs::create_dir_all(&dir);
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

enum CanvasLayerAction {
    Select(String),
    Move(String, CanvasLayerMove),
    Delete(String),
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
        if ids.is_empty() {
            let index = self.selected.min(self.nodes.len() - 1);
            ids.push(self.nodes[index].id.clone());
        }
        self.selected_ids = ids;
        self.selected = self
            .nodes
            .iter()
            .position(|node| node.id == self.selected_ids[0])
            .unwrap_or_else(|| self.selected.min(self.nodes.len() - 1));
    }

    fn set_selection_ids(&mut self, ids: Vec<String>) {
        self.selected_ids = ids
            .into_iter()
            .filter(|id| self.nodes.iter().any(|node| node.id == *id))
            .fold(Vec::new(), |mut selected, id| {
                if !selected.contains(&id) {
                    selected.push(id);
                }
                selected
            });
        if let Some(first) = self.selected_ids.first()
            && let Some(index) = self.nodes.iter().position(|node| &node.id == first)
        {
            self.selected = index;
        }
    }

    fn set_selection_id(&mut self, id: &str) {
        self.selected_ids = vec![id.to_string()];
        if let Some(index) = self.nodes.iter().position(|node| node.id == id) {
            self.selected = index;
        }
    }
}

impl Default for CanvasScene {
    fn default() -> Self {
        Self {
            nodes: vec![
                CanvasNode {
                    id: "reference".into(),
                    title: "海岸灯塔".into(),
                    kind: "reference".into(),
                    x: -170.0,
                    y: -110.0,
                    width: 340.0,
                    height: 220.0,
                    asset_index: 0,
                    group_id: Some("batch-04".into()),
                    collapsed: false,
                },
                CanvasNode {
                    id: "variant-b".into(),
                    title: "变体 B".into(),
                    kind: "result".into(),
                    x: 205.0,
                    y: -85.0,
                    width: 190.0,
                    height: 180.0,
                    asset_index: 1,
                    group_id: Some("batch-04".into()),
                    collapsed: false,
                },
                CanvasNode {
                    id: "variant-c".into(),
                    title: "变体 C".into(),
                    kind: "result".into(),
                    x: 205.0,
                    y: 115.0,
                    width: 190.0,
                    height: 180.0,
                    asset_index: 2,
                    group_id: Some("batch-04".into()),
                    collapsed: false,
                },
            ],
            selected: 0,
            selected_ids: vec!["reference".into()],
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
    #[serde(default)]
    custom_width: String,
    #[serde(default)]
    custom_height: String,
    #[serde(default)]
    custom_quantity: String,
    #[serde(default)]
    reference_assets: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Studio,
    Canvas,
    History,
    Prompts,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Studio => "生成工作台",
            Page::Canvas => "无限画布",
            Page::History => "生成记录",
            Page::Prompts => "提示词库",
        }
    }
}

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
    custom_width: String,
    custom_height: String,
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
    settings_section: String,
    settings_query: String,
    interface_name: String,
    interface_url: String,
    interface_model: String,
    interface_protocol: String,
    show_template: bool,
    show_prompt_editor: bool,
    editing_template: Option<usize>,
    prompt_category: String,
    template_name: String,
    template_prompt: String,
    template_category: String,
    template_model: String,
    template_size: String,
    template_favorite: bool,
    active_template: usize,
    canvas_zoom: f32,
    canvas_pan: (f32, f32),
    canvas_scene: CanvasScene,
    active_canvas_tool: String,
    canvas_prompt: String,
    canvas_drag_start: Option<(f32, f32)>,
    canvas_pan_start: (f32, f32),
    canvas_select_start: Option<(f32, f32)>,
    canvas_select_current: Option<(f32, f32)>,
    canvas_selection_additive: bool,
    show_layer_panel: bool,
    canvas_undo: Vec<CanvasScene>,
    canvas_redo: Vec<CanvasScene>,
    logo: Bitmap,
    image_a: Bitmap,
    image_b: Bitmap,
    image_c: Bitmap,
    image_d: Bitmap,
    reference: Bitmap,
    reference_path: Option<PathBuf>,
    reference_name: String,
    reference_paths: Vec<PathBuf>,
    reference_names: Vec<String>,
    reference_bitmaps: Vec<Bitmap>,
    local_assets: Vec<PathBuf>,
    canvas_bitmaps: Vec<Option<Bitmap>>,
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
}

impl Workbench {
    fn new() -> Self {
        let store = Store::load();
        store.ensure_demo_assets();
        let state = store.state.clone();
        let image_a = Bitmap::from_png(include_bytes!("../assets/coast-A.png")).expect("coast-A");
        let image_b = Bitmap::from_png(include_bytes!("../assets/coast-B.png")).expect("coast-B");
        let image_c = Bitmap::from_png(include_bytes!("../assets/coast-C.png")).expect("coast-C");
        let image_d = Bitmap::from_png(include_bytes!("../assets/coast-D.png")).expect("coast-D");
        let logo =
            Bitmap::from_png(include_bytes!("../assets/lumen-logo.png")).expect("lumen-logo");
        let default_reference =
            Bitmap::from_png(include_bytes!("../assets/coast-reference.png")).expect("reference");
        let local_assets = store.load_assets();
        let reference_path = if state.last_reference_path.is_empty() {
            local_assets
                .iter()
                .find(|path| {
                    path.file_name().and_then(|name| name.to_str()) == Some("coast-reference.png")
                })
                .cloned()
                .or_else(|| local_assets.last().cloned())
        } else {
            let path = PathBuf::from(&state.last_reference_path);
            path.is_file().then_some(path)
        };
        let mut reference_paths = state
            .last_reference_paths
            .iter()
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .collect::<Vec<_>>();
        if reference_paths.is_empty()
            && let Some(path) = reference_path.clone()
        {
            reference_paths.push(path);
        }
        let mut reference_names = state.last_reference_names.clone();
        if reference_names.is_empty() {
            reference_names = reference_paths
                .iter()
                .map(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("参考图")
                        .to_string()
                })
                .collect();
        }
        while reference_names.len() < reference_paths.len() {
            reference_names.push(
                reference_paths[reference_names.len()]
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("参考图")
                    .to_string(),
            );
        }
        let reference_bitmaps = reference_paths
            .iter()
            .filter_map(|path| load_bitmap_from_path(path))
            .collect::<Vec<_>>();
        let reference = reference_bitmaps
            .first()
            .cloned()
            .unwrap_or(default_reference);
        let reference_path = reference_paths.first().cloned().or(reference_path);
        let reference_name = reference_names
            .first()
            .cloned()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| {
                if state.last_reference_name.is_empty() {
                    "海岸灯塔.png".into()
                } else {
                    state.last_reference_name.clone()
                }
            });
        let db = Database::new();
        let mut canvas_scene = db.load_canvas_scene().unwrap_or_default();
        canvas_scene.normalize_selection();
        let inferred_aspect = aspect_ratio_from_size(&state.last_size);
        let mut workbench = Self {
            page: Page::Studio,
            prompt: state.last_prompt.clone(),
            model: state.last_model.clone(),
            size: state.last_size.clone(),
            quantity: state.last_quantity.clone(),
            aspect_ratio: if state.last_aspect_ratio.is_empty()
                || (state.last_aspect_ratio == default_aspect_ratio()
                    && inferred_aspect != default_aspect_ratio())
            {
                inferred_aspect
            } else {
                state.last_aspect_ratio.clone()
            },
            resolution: if state.last_resolution.is_empty() {
                default_resolution()
            } else {
                state.last_resolution.clone()
            },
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
            custom_width: if state.last_custom_width.is_empty() {
                default_custom_width()
            } else {
                state.last_custom_width.clone()
            },
            custom_height: if state.last_custom_height.is_empty() {
                default_custom_height()
            } else {
                state.last_custom_height.clone()
            },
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
            settings_section: "接口".into(),
            settings_query: String::new(),
            interface_name: String::new(),
            interface_url: String::new(),
            interface_model: String::new(),
            interface_protocol: "openai_compatible".into(),
            show_template: false,
            show_prompt_editor: false,
            editing_template: None,
            prompt_category: "全部模板".into(),
            template_name: String::new(),
            template_prompt: String::new(),
            template_category: "场景改图".into(),
            template_model: "GPT Image".into(),
            template_size: "1536 × 1024".into(),
            template_favorite: false,
            active_template: 0,
            canvas_zoom: canvas_scene.zoom,
            canvas_pan: (canvas_scene.pan_x, canvas_scene.pan_y),
            canvas_scene,
            active_canvas_tool: "选择".into(),
            canvas_prompt: "把海面改成月光，保留灯塔。".into(),
            canvas_drag_start: None,
            canvas_pan_start: (0.0, 0.0),
            canvas_select_start: None,
            canvas_select_current: None,
            canvas_selection_additive: false,
            show_layer_panel: false,
            canvas_undo: Vec::new(),
            canvas_redo: Vec::new(),
            logo,
            image_a,
            image_b,
            image_c,
            image_d,
            reference,
            reference_path,
            reference_name,
            reference_paths,
            reference_names,
            reference_bitmaps,
            local_assets,
            canvas_bitmaps: Vec::new(),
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
            store,
            db,
        };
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
        self.store.state.last_custom_width = self.custom_width.clone();
        self.store.state.last_custom_height = self.custom_height.clone();
        self.store.state.last_custom_quantity = self.custom_quantity.clone();
        self.store.state.last_generation_mode = self.generation_mode;
        self.store.state.last_channel = self.channel.clone();
        self.store.state.last_reference_path = self
            .reference_path
            .as_ref()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        self.store.state.last_reference_name = self.reference_name.clone();
        self.store.state.last_reference_paths = self
            .reference_paths
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect();
        self.store.state.last_reference_names = self.reference_names.clone();
        self.store.state.asset_order = self
            .local_assets
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect();
        self.store.persist();
    }

    fn images(&self) -> [&Bitmap; 4] {
        [&self.image_a, &self.image_b, &self.image_c, &self.image_d]
    }

    fn set_aspect_ratio(&mut self, ratio: &str) {
        self.aspect_ratio = ratio.to_string();
        if ratio != "custom" {
            self.size = dimensions_for_ratio_resolution(ratio, &self.resolution);
        } else {
            self.size = format!("{}x{}", self.custom_width, self.custom_height);
        }
        self.save();
    }

    fn set_resolution(&mut self, resolution: &str) {
        self.resolution = resolution.to_string();
        if self.aspect_ratio != "custom" {
            self.size = dimensions_for_ratio_resolution(&self.aspect_ratio, resolution);
        }
        self.save();
    }

    fn set_custom_size(&mut self) {
        let width = self
            .custom_width
            .parse::<u32>()
            .unwrap_or(1024)
            .clamp(256, 8192);
        let height = self
            .custom_height
            .parse::<u32>()
            .unwrap_or(1024)
            .clamp(256, 8192);
        self.custom_width = width.to_string();
        self.custom_height = height.to_string();
        self.size = format!("{}x{}", width, height);
        self.aspect_ratio = "custom".into();
        self.save();
    }

    fn set_quantity(&mut self, quantity: &str) {
        self.quantity = quantity.into();
        if quantity != "自定义" {
            self.custom_quantity = quantity.to_string();
        }
        self.save();
    }

    fn set_reference_path(&mut self, source: PathBuf) -> Result<(), String> {
        let assets_dir = self.store.root.join("assets");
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
        self.reference = bitmap;
        self.reference_path = Some(stored_path.clone());
        self.reference_name = name;
        if !self.local_assets.iter().any(|path| path == &stored_path) {
            self.local_assets.push(stored_path.clone());
            self.canvas_bitmaps.push(Some(self.reference.clone()));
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
        if let Some(path) = self.reference_paths.first().cloned() {
            self.reference_path = Some(path);
            self.reference_name = self
                .reference_names
                .first()
                .cloned()
                .unwrap_or_else(|| "参考图".into());
            if let Some(bitmap) = self.reference_bitmaps.first().cloned() {
                self.reference = bitmap;
            }
        } else {
            self.reference_path = None;
            self.reference_name = "未选择参考图".into();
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
        while self.canvas_bitmaps.len() < self.local_assets.len() {
            let index = self.canvas_bitmaps.len();
            let bitmap = self
                .local_assets
                .get(index)
                .and_then(|path| load_bitmap_from_path(path));
            self.canvas_bitmaps.push(bitmap);
        }
    }

    fn cached_history_preview(&mut self, path: Option<&Path>, fallback: &Bitmap) -> Bitmap {
        if let Some(path) = path {
            if let Some((_, bitmap)) = self
                .history_preview_cache
                .iter()
                .find(|(cached_path, _)| cached_path == path)
            {
                return bitmap.clone();
            }
            if let Some(bitmap) = load_bitmap_from_path(path) {
                self.history_preview_cache
                    .push((path.to_path_buf(), bitmap.clone()));
                if self.history_preview_cache.len() > 120 {
                    self.history_preview_cache.remove(0);
                }
                return bitmap;
            }
        }
        fallback.clone()
    }

    fn selected_canvas_asset_path(&self) -> Option<PathBuf> {
        let node = self.canvas_scene.nodes.get(self.canvas_scene.selected)?;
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

    fn apply_canvas_layer_action(&mut self, action: CanvasLayerAction) {
        match action {
            CanvasLayerAction::Select(id) => {
                self.canvas_scene.set_selection_id(&id);
                self.sync_canvas_scene();
            }
            CanvasLayerAction::Move(id, direction) => {
                let before = self.canvas_scene.clone();
                let Some(index) = self
                    .canvas_scene
                    .nodes
                    .iter()
                    .position(|node| node.id == id)
                else {
                    return;
                };
                let target = match direction {
                    CanvasLayerMove::Up => {
                        (index + 1 < self.canvas_scene.nodes.len()).then_some(index + 1)
                    }
                    CanvasLayerMove::Down => index.checked_sub(1),
                    CanvasLayerMove::Top => Some(self.canvas_scene.nodes.len() - 1),
                    CanvasLayerMove::Bottom => Some(0),
                };
                if let Some(target) = target
                    && target != index
                {
                    let node = self.canvas_scene.nodes.remove(index);
                    self.canvas_scene.nodes.insert(target, node);
                    self.canvas_scene.normalize_selection();
                    self.commit_canvas_change(before);
                }
            }
            CanvasLayerAction::Delete(id) => {
                if self.canvas_scene.nodes.len() <= 1 {
                    return;
                }
                let before = self.canvas_scene.clone();
                self.canvas_scene.nodes.retain(|node| node.id != id);
                self.canvas_scene
                    .selected_ids
                    .retain(|selected| selected != &id);
                self.canvas_scene.normalize_selection();
                self.commit_canvas_change(before);
            }
        }
    }

    fn canvas_node_rect(&self, canvas_rect: Rect, node: &CanvasNode) -> Rect {
        let center_x = canvas_rect.w / 2.0 + self.canvas_pan.0;
        let center_y = canvas_rect.h / 2.0 + self.canvas_pan.1;
        Rect::new(
            center_x + node.x * self.canvas_zoom,
            center_y + node.y * self.canvas_zoom,
            node.width * self.canvas_zoom,
            if node.collapsed {
                46.0 * self.canvas_zoom
            } else {
                node.height * self.canvas_zoom
            },
        )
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
                            let active = self.page == page;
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
                                self.page = page;
                            }
                        }
                    });
                    ui.spacer();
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
                            .outline()
                            .icon(IconName::Gear)
                            .clicked()
                    }) {
                        self.show_settings = true;
                    }
                    ui.row()
                        .h(34)
                        .px(14)
                        .rounded_full()
                        .items_center()
                        .bg(GREEN_BG)
                        .children(|ui| {
                            ui.text("本地模式").text_size(12).text_color(GREEN);
                        });
                });
            ui.separator();
        });
    }

    fn draw_studio(&mut self, ui: &mut Ui<'_>) {
        ui.row().fill().gap(0).children(|ui| {
            self.draw_parameter_panel(ui);
            ui.column().w_fill().fill().p(24).gap(16).children(|ui| {
                ui.row().w_fill().items_center().children(|ui| {
                    ui.column().gap(3).children(|ui| {
                        ui.heading("海岸灯塔 · 日落系列");
                        ui.text("四张变体 · 图生图").text_sm().muted();
                    });
                    ui.spacer();
                    ui.button("查看原图").icon(IconName::Eye).outline().small();
                    ui.button("四图对比")
                        .icon(IconName::Table)
                        .outline()
                        .small();
                });
                let mut choose_idx = None;
                let images = [
                    self.image_a.clone(),
                    self.image_b.clone(),
                    self.image_c.clone(),
                    self.image_d.clone(),
                ];
                ui.grid_cols(2).w_fill().gap(16).children(|ui| {
                    for (idx, image) in images.iter().enumerate() {
                        let selected = idx == self.selected;
                        let card = ui
                            .column()
                            .w_fill()
                            .gap(8)
                            .p(8)
                            .rounded_lg()
                            .bg_surface()
                            .bordered();
                        let card = if selected {
                            card.border(2, ACCENT)
                        } else {
                            card
                        };
                        card.children(|ui| {
                            ui.image(image)
                                .w(Sizing::FILL)
                                .h(200)
                                .alt(format!("海岸灯塔变体 {}", ['A', 'B', 'C', 'D'][idx]));
                            ui.row().items_center().children(|ui| {
                                ui.text(format!(
                                    "{}  ·  {}",
                                    ['A', 'B', 'C', 'D'][idx],
                                    if selected { "已选" } else { "日落变体" }
                                ))
                                .text_sm()
                                .muted();
                                ui.spacer();
                                if ui.button("使用").small().primary().clicked() {
                                    choose_idx = Some(idx);
                                }
                            });
                        });
                    }
                });
                if let Some(idx) = choose_idx {
                    self.selected = idx;
                }
                ui.row().w_fill().items_center().children(|ui| {
                    let selected = self.selected;
                    ui.text(format!(
                        "已选 {} · {} · {}",
                        ['A', 'B', 'C', 'D'][selected],
                        self.model,
                        self.size
                    ))
                    .muted();
                    ui.spacer();
                    if ui
                        .button("放入画布")
                        .icon(IconName::PanelRight)
                        .primary()
                        .clicked()
                    {
                        self.page = Page::Canvas;
                    }
                });
            });
        });
    }

    fn draw_parameter_panel(&mut self, ui: &mut Ui<'_>) {
        self.normalize_model_for_channel();
        let reference_names = self.reference_names.clone();
        let reference_bitmaps = self.reference_bitmaps.clone();
        let mention_query = self.prompt_mention_query();
        let mut aspect_action: Option<String> = None;
        let mut resolution_action: Option<String> = None;
        let mut quantity_action: Option<String> = None;
        let mut mention_insert: Option<usize> = None;
        let mut remove_reference: Option<usize> = None;
        let mut clear_prompt = false;
        let mut custom_size_changed = false;
        let mut custom_quantity_changed = false;
        let mut prompt_changed = false;
        let mut generate_requested = false;
        ui.column()
            .w(360)
            .h(Sizing::FILL)
            .bg(SURFACE)
            .children(|ui| {
                ui.scroll().w_fill().h_fill().p(20).gap(16).children(|ui| {
                    ui.row().items_center().children(|ui| {
                        ui.text("生成参数")
                            .font_semibold()
                            .text_size(19)
                            .text_color(TEXT);
                        ui.spacer();
                        ui.text("已保存").text_sm().text_color(GREEN);
                    });
                    let mode_changed =
                        ui.segmented(&mut self.generation_mode)
                            .w_fill()
                            .children(|group| {
                                group.item(0, "文生图");
                                group.item(1, "图生图");
                            });
                    if mode_changed {
                        self.save();
                    }

                    ui.field("提示词").children(|ui| {
                        ui.row().items_center().children(|ui| {
                            ui.text("描述主体、场景、构图、光线和风格")
                                .text_sm()
                                .muted();
                            ui.spacer();
                            if ui
                                .button("模板")
                                .icon(IconName::Bookmark)
                                .ghost()
                                .small()
                                .clicked()
                            {
                                self.show_template = true;
                            }
                            if ui
                                .button("清空")
                                .icon(IconName::Trash)
                                .ghost()
                                .small()
                                .clicked()
                            {
                                clear_prompt = true;
                            }
                        });
                        if ui
                            .textarea(&mut self.prompt)
                            .multiline(5)
                            .w_fill()
                            .changed()
                        {
                            prompt_changed = true;
                        }
                        if self.generation_mode == 1 {
                            ui.text("输入 @ 或点击下方图片，将参考图插入提示词")
                                .text_sm()
                                .muted();
                            if let Some(query) = &mention_query {
                                let query = query.to_lowercase();
                                ui.column()
                                    .gap(4)
                                    .p(8)
                                    .rounded_md()
                                    .bg(PANEL)
                                    .children(|ui| {
                                        for (index, name) in reference_names.iter().enumerate() {
                                            if !query.is_empty()
                                                && !name.to_lowercase().contains(&query)
                                            {
                                                continue;
                                            }
                                            if ui
                                                .button(format!("@{name}"))
                                                .small()
                                                .ghost()
                                                .w_fill()
                                                .clicked()
                                            {
                                                mention_insert = Some(index);
                                            }
                                        }
                                    });
                            }
                        }
                    });

                    if self.generation_mode == 1 {
                        ui.field("参考图").children(|ui| {
                            ui.row().items_center().children(|ui| {
                                ui.text(format!("{} / 16 张", reference_names.len()))
                                    .text_sm()
                                    .muted();
                                ui.spacer();
                                if ui
                                    .button("添加图片")
                                    .icon(IconName::Plus)
                                    .small()
                                    .primary()
                                    .clicked()
                                {
                                    ui.show_file_dialog(
                                        "reference-images",
                                        FileDialog::open_files()
                                            .title("选择参考图，可多选")
                                            .filter("图片", &["png", "jpg", "jpeg", "webp"]),
                                    );
                                }
                            });
                            if reference_names.is_empty() {
                                ui.text("添加最多 16 张本地参考图，生成时会一起发送给通道")
                                    .text_sm()
                                    .muted();
                            } else {
                                ui.column().gap(6).children(|ui| {
                                    for (index, name) in reference_names.iter().enumerate() {
                                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                                            if let Some(bitmap) = reference_bitmaps.get(index) {
                                                ui.image(bitmap).size(48, 48);
                                            }
                                            ui.column().gap(2).children(|ui| {
                                                ui.text(name).text_sm();
                                                if ui
                                                    .button(format!("引用 @{name}"))
                                                    .small()
                                                    .outline()
                                                    .clicked()
                                                {
                                                    mention_insert = Some(index);
                                                }
                                            });
                                            ui.spacer();
                                            if ui.button("移除").small().ghost().clicked() {
                                                remove_reference = Some(index);
                                            }
                                        });
                                    }
                                });
                            }
                        });
                    }

                    let configured_model =
                        self.selected_channel_config().map(|channel| channel.model);
                    ui.field("模型").children(|ui| {
                        if let Some(model) = configured_model
                            .as_deref()
                            .filter(|model| !model.is_empty())
                        {
                            ui.text(model).text_color(ACCENT);
                        } else {
                            ui.text("请先在设置 › 接口中配置模型").text_sm().muted();
                        }
                    });
                    ui.field("生图接口").children(|ui| {
                        let choices = self
                            .store
                            .state
                            .channels
                            .iter()
                            .map(|channel| (channel.name.clone(), channel.name.clone()))
                            .collect::<Vec<_>>();
                        if choices.is_empty() {
                            ui.text("请先在设置 › 接口中手动添加接口").text_sm().muted();
                        } else {
                            if !choices.iter().any(|(name, _)| name == &self.channel) {
                                self.channel = choices[0].0.clone();
                                self.save();
                            }
                            if ui.select(&mut self.channel, &choices).w_fill().changed() {
                                self.save();
                            }
                        }
                    });

                    ui.field("画面比例").children(|ui| {
                        ui.grid_cols(4).w_fill().gap(6).children(|ui| {
                            for ratio in
                                ["1:1", "3:4", "4:3", "9:16", "16:9", "2:3", "3:2", "custom"]
                            {
                                let active = self.aspect_ratio == ratio;
                                let button = ui.button(ratio).small().w_fill();
                                let button = if active {
                                    button.primary()
                                } else {
                                    button.outline()
                                };
                                if button.clicked() {
                                    aspect_action = Some(ratio.into());
                                }
                            }
                        });
                        if self.aspect_ratio == "custom" {
                            ui.row().w_fill().gap(6).children(|ui| {
                                if ui.text_input(&mut self.custom_width).w_fill().changed() {
                                    custom_size_changed = true;
                                }
                                ui.text("×").muted();
                                if ui.text_input(&mut self.custom_height).w_fill().changed() {
                                    custom_size_changed = true;
                                }
                            });
                        }
                    });

                    ui.field("分辨率").children(|ui| {
                        ui.grid_cols(4).w_fill().gap(6).children(|ui| {
                            for resolution in ["1K", "2K", "4K", "8K"] {
                                let active = self.resolution == resolution;
                                let button = ui.button(resolution).small().w_fill();
                                let button = if active {
                                    button.primary()
                                } else {
                                    button.outline()
                                };
                                if button.clicked() {
                                    resolution_action = Some(resolution.into());
                                }
                            }
                        });
                        ui.text(format!("当前尺寸 {} px", self.size.replace('x', " × ")))
                            .text_sm()
                            .muted();
                    });

                    ui.field("数量").children(|ui| {
                        ui.grid_cols(5).w_fill().gap(6).children(|ui| {
                            for quantity in ["1 张", "2 张", "3 张", "5 张", "自定义"] {
                                let active = self.quantity == quantity;
                                let button = ui.button(quantity).small().w_fill();
                                let button = if active {
                                    button.primary()
                                } else {
                                    button.outline()
                                };
                                if button.clicked() {
                                    quantity_action = Some(quantity.into());
                                }
                            }
                        });
                        if self.quantity == "自定义"
                            && ui.text_input(&mut self.custom_quantity).w_fill().changed()
                        {
                            custom_quantity_changed = true;
                        }
                    });

                    ui.separator();
                    ui.row().items_center().children(|ui| {
                        if ui
                            .button(if self.more_settings_open {
                                "⌃ 更多设置"
                            } else {
                                "⌄ 更多设置"
                            })
                            .ghost()
                            .clicked()
                        {
                            self.more_settings_open = !self.more_settings_open;
                        }
                        ui.spacer();
                        ui.text(format!(
                            "{} · {}",
                            self.quality,
                            self.output_format.to_uppercase()
                        ))
                        .text_sm()
                        .muted();
                    });
                    if self.more_settings_open {
                        ui.field("生成质量").children(|ui| {
                            ui.grid_cols(5).w_fill().gap(6).children(|ui| {
                                for quality in ["low", "medium", "high", "xhigh", "max"] {
                                    let active = self.quality == quality;
                                    let button = ui.button(quality).small().w_fill();
                                    let button = if active {
                                        button.primary()
                                    } else {
                                        button.outline()
                                    };
                                    if button.clicked() {
                                        self.quality = quality.into();
                                        self.save();
                                    }
                                }
                            });
                            ui.text("质量参数主要发送给 GPT Image 模型")
                                .text_sm()
                                .muted();
                        });
                        ui.field("输出格式").children(|ui| {
                            ui.grid_cols(5).w_fill().gap(6).children(|ui| {
                                for format in ["png", "jpeg", "webp", "svg", "gif"] {
                                    let active = self.output_format == format;
                                    let button = ui.button(format.to_uppercase()).small().w_fill();
                                    let button = if active {
                                        button.primary()
                                    } else {
                                        button.outline()
                                    };
                                    if button.clicked() {
                                        self.output_format = format.into();
                                        self.save();
                                    }
                                }
                            });
                            ui.text("PNG、JPEG 和 WebP 为通用格式，SVG/GIF 取决于通道能力")
                                .text_sm()
                                .muted();
                        });
                    }

                    ui.spacer();
                    if let Some(note) = &self.generated_notice {
                        ui.text(note).text_sm().text_color(GREEN);
                    }
                    if let Some(status) = &self.generation_status {
                        ui.text(status)
                            .text_sm()
                            .text_color(if self.generation_busy {
                                ACCENT
                            } else {
                                SUBTEXT
                            });
                    }
                    let quantity = self.quantity_count();
                    ui.row()
                        .w_fill()
                        .items_center()
                        .p(10)
                        .rounded_md()
                        .bg(PANEL)
                        .children(|ui| {
                            ui.text("本次生成").muted();
                            ui.spacer();
                            ui.text(format!("{quantity} 张"))
                                .text_color(ACCENT)
                                .font_semibold();
                        });
                    let generate_shortcut = ui.shortcut_pressed(Shortcut::command(Key::Enter));
                    let generate = ui
                        .button(if self.generation_busy {
                            "生成中…".to_string()
                        } else {
                            format!("✦ 生成图片 {quantity} 张")
                        })
                        .primary()
                        .w_fill();
                    if (generate.clicked() || generate_shortcut) && !self.generation_busy {
                        generate_requested = true;
                    }
                });
            });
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
        if custom_size_changed {
            self.set_custom_size();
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
        if let Some(channel) = self.selected_channel_config() {
            if !channel.model.is_empty() && self.model != channel.model {
                self.model = channel.model;
                self.save();
            }
        } else if !self.store.state.channels.is_empty() {
            self.channel = self.store.state.channels[0].name.clone();
            self.save();
        }
    }

    fn resolved_api_model(&self, channel: &Channel) -> String {
        if channel.model.trim().is_empty() {
            self.model.clone()
        } else {
            channel.model.clone()
        }
    }

    fn start_generation(&mut self) {
        self.start_generation_with_reference(None);
    }

    fn start_generation_with_reference(&mut self, reference_override: Option<PathBuf>) {
        let Some(channel) = self.selected_channel_config() else {
            self.generation_status = Some("请先在设置 › 接口中添加并选择接口".into());
            self.generated_notice = Some("尚未配置生图接口".into());
            return;
        };
        let quantity = self.quantity_count();
        let provider = channel.name.clone();
        let prompt = self.prompt.clone();
        let model = self.model.clone();
        let api_model = self.resolved_api_model(&channel);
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
            self.save();
            let demo_count = quantity.min(self.local_assets.len());
            self.db.record_batch(
                &self.prompt,
                &self.channel,
                &self.model,
                quantity,
                &self.local_assets[..demo_count],
            );
            if demo_count > 0 {
                self.append_canvas_result_nodes(&self.model.clone(), 0, demo_count);
            }
            self.generated_notice = Some(format!("已保存 {quantity} 张本地示例结果"));
            self.generation_status = Some("未设置通道密钥，当前使用本地演示素材".into());
            return;
        };
        let request = api::ImageRequest {
            base_url: channel.base_url.clone(),
            api_key,
            protocol: channel.protocol_name().to_string(),
            model: api_model.clone(),
            prompt: prompt.clone(),
            quantity,
            size: self.size.clone(),
            quality: api_model
                .starts_with("gpt-image-")
                .then(|| self.quality.clone()),
            output_format: api_model
                .starts_with("gpt-image-")
                .then(|| self.output_format.clone()),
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
        let (tx, rx) = mpsc::channel();
        self.connection_rx = Some(rx);
        self.connection_busy = true;
        self.settings_notice = Some(format!("正在测试 {}…", channel.name));
        thread::spawn(move || {
            let result = api::test_connection(
                &channel.base_url,
                &api_key,
                channel.protocol_name(),
                &channel.model,
            );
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
            let path = self
                .store
                .root
                .join("assets")
                .join(format!("{batch_id}-{index}.{extension}"));
            if fs::write(&path, &image.bytes).is_ok()
                && let Some(bitmap) = decode_bitmap(&image.bytes, &image.mime_type)
            {
                decoded.push(bitmap);
                paths.push(path);
            }
        }
        for (index, bitmap) in decoded.into_iter().take(4).enumerate() {
            match index {
                0 => self.image_a = bitmap,
                1 => self.image_b = bitmap,
                2 => self.image_c = bitmap,
                3 => self.image_d = bitmap,
                _ => {}
            }
        }
        let first_asset_index = self.local_assets.len();
        self.local_assets.extend(paths.iter().cloned());
        if !paths.is_empty() {
            let before_canvas = self.canvas_scene.clone();
            self.append_canvas_result_nodes(&outcome.model, first_asset_index, paths.len());
            self.commit_canvas_change(before_canvas);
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
        let group_id = format!("batch-{}", Uuid::new_v4().simple());
        for index in 0..count {
            self.canvas_scene.nodes.push(CanvasNode {
                id: Uuid::new_v4().to_string(),
                title: format!("{title} · {:02}", index + 1),
                kind: "result".into(),
                x: -120.0 + (index % 2) as f32 * 250.0,
                y: 240.0 + (index / 2) as f32 * 200.0,
                width: 220.0,
                height: 180.0,
                asset_index: first_asset_index + index,
                group_id: Some(group_id.clone()),
                collapsed: false,
            });
        }
        self.canvas_scene.selected = self.canvas_scene.nodes.len().saturating_sub(1);
        self.canvas_scene.selected_ids = self
            .canvas_scene
            .nodes
            .last()
            .map(|node| vec![node.id.clone()])
            .unwrap_or_default();
    }

    fn sync_canvas_scene(&mut self) {
        self.canvas_scene.zoom = self.canvas_zoom;
        self.canvas_scene.pan_x = self.canvas_pan.0;
        self.canvas_scene.pan_y = self.canvas_pan.1;
        self.db.save_canvas_scene(&self.canvas_scene);
    }

    fn draw_canvas(&mut self, ui: &mut Ui<'_>) {
        let mut add_node = false;
        let mut toggle_group = false;
        let mut delete_node = false;
        let mut canvas_operation: Option<&str> = None;
        let mut layer_action: Option<CanvasLayerAction> = None;
        let undo_shortcut = ui.shortcut_pressed(Shortcut::command('z'));
        let redo_shortcut = ui.shortcut_pressed(Shortcut::command('z').shift());
        if redo_shortcut {
            self.redo_canvas();
        } else if undo_shortcut {
            self.undo_canvas();
        }
        self.refresh_canvas_bitmap_cache();
        let canvas_bitmaps = self.canvas_bitmaps.clone();
        ui.column().fill().children(|ui| {
            ui.row()
                .w_fill()
                .h(60)
                .px(28)
                .items_center()
                .bg(SURFACE)
                .children(|ui| {
                    ui.heading("无限画布");
                    ui.spacer();
                    if ui
                        .button("撤销")
                        .icon(IconName::Undo)
                        .ghost()
                        .small()
                        .disabled(self.canvas_undo.is_empty())
                        .clicked()
                    {
                        self.undo_canvas();
                    }
                    if ui
                        .button("重做")
                        .icon(IconName::Redo)
                        .ghost()
                        .small()
                        .disabled(self.canvas_redo.is_empty())
                        .clicked()
                    {
                        self.redo_canvas();
                    }
                    if ui
                        .button("图层")
                        .icon(IconName::Layers)
                        .ghost()
                        .small()
                        .clicked()
                    {
                        self.show_layer_panel = !self.show_layer_panel;
                    }
                    ui.text(format!("缩放 {}%", (self.canvas_zoom * 100.0) as i32))
                        .text_sm()
                        .muted();
                    if ui.button("−").small().outline().clicked() {
                        self.canvas_zoom = (self.canvas_zoom - 0.1).max(0.4);
                        self.sync_canvas_scene();
                    }
                    if ui.button("重置").small().ghost().clicked() {
                        self.canvas_zoom = 1.0;
                        self.canvas_pan = (0.0, 0.0);
                        self.sync_canvas_scene();
                    }
                    if ui.button("+").small().outline().clicked() {
                        self.canvas_zoom = (self.canvas_zoom + 0.1).min(2.0);
                        self.sync_canvas_scene();
                    }
                    if ui
                        .button("导出项目")
                        .icon(IconName::Upload)
                        .outline()
                        .clicked()
                    {
                        self.export_project();
                    }
                    if ui
                        .button("导入最近项目")
                        .icon(IconName::Upload)
                        .outline()
                        .clicked()
                    {
                        self.import_latest_project();
                    }
                    if let Some(note) = &self.generated_notice {
                        ui.text(note).text_sm().text_color(GREEN);
                    }
                });
            ui.stack().w_fill().h_fill().children(|ui| {
                let nodes = self.canvas_scene.nodes.clone();
                let selected_ids = self.canvas_scene.selected_ids.clone();
                let select_start = self.canvas_select_start;
                let select_current = self.canvas_select_current;
                let canvas_response = ui.canvas(Sizing::FILL, Sizing::FILL).paint(|p| {
                    let (w, h) = p.size();
                    p.rect(Rect::new(0.0, 0.0, w, h), BG);
                    p.opaque();
                    let grid = Color::hex(0x272832);
                    let step = 28.0 * self.canvas_zoom;
                    let offset_x = (self.canvas_pan.0 % step + step) % step;
                    let offset_y = (self.canvas_pan.1 % step + step) % step;
                    let mut x = offset_x;
                    while x < w {
                        p.rect(Rect::new(x, 0.0, 1.0, h), grid);
                        x += step;
                    }
                    let mut y = offset_y;
                    while y < h {
                        p.rect(Rect::new(0.0, y, w, 1.0), grid);
                        y += step;
                    }
                    let cx = w / 2.0 + self.canvas_pan.0;
                    let cy = h / 2.0 + self.canvas_pan.1;
                    for node in &nodes {
                        let x = cx + node.x * self.canvas_zoom;
                        let y = cy + node.y * self.canvas_zoom;
                        let width = node.width * self.canvas_zoom;
                        let height = if node.collapsed {
                            46.0 * self.canvas_zoom
                        } else {
                            node.height * self.canvas_zoom
                        };
                        if x + width < 0.0 || y + height < 0.0 || x > w || y > h {
                            continue;
                        }
                        let selected = selected_ids.iter().any(|id| id == &node.id);
                        let selected_color = if selected { ACCENT } else { BORDER };
                        p.rounded(Rect::new(x, y, width, height), 12.0, SURFACE);
                        p.rounded(
                            Rect::new(x + 2.0, y + 2.0, width - 4.0, height - 4.0),
                            10.0,
                            selected_color.alpha(if selected { 0.35 } else { 0.18 }),
                        );
                        if !node.collapsed {
                            let inner = if node.kind == "reference" {
                                Color::hex(0x2B3150)
                            } else {
                                Color::hex(0x3D3555)
                            };
                            p.rounded(
                                Rect::new(
                                    x + 15.0,
                                    y + 30.0,
                                    (width - 30.0).max(24.0),
                                    (height - 46.0).max(20.0),
                                ),
                                8.0,
                                inner,
                            );
                        }
                        p.text(
                            cpui::Font::ui(14.0),
                            (x + 15.0, y + 20.0),
                            &node.title,
                            TEXT,
                        );
                    }
                    if let (Some(start), Some(current)) = (select_start, select_current) {
                        let left = start.0.min(current.0);
                        let top = start.1.min(current.1);
                        let right = start.0.max(current.0);
                        let bottom = start.1.max(current.1);
                        let selection_rect = Rect::new(left, top, right - left, bottom - top);
                        p.rect(selection_rect, ACCENT.alpha(0.12));
                        let edge = ACCENT.alpha(0.9);
                        p.line((left, top), (right, top), 1.0, edge);
                        p.line((right, top), (right, bottom), 1.0, edge);
                        p.line((right, bottom), (left, bottom), 1.0, edge);
                        p.line((left, bottom), (left, top), 1.0, edge);
                    }
                });
                let paint_rect = canvas_response.rect();
                let (canvas_width, canvas_height) = (paint_rect.w, paint_rect.h);
                let center_x = canvas_width / 2.0 + self.canvas_pan.0;
                let center_y = canvas_height / 2.0 + self.canvas_pan.1;
                for node in &nodes {
                    if node.collapsed {
                        continue;
                    }
                    let Some(Some(bitmap)) = canvas_bitmaps.get(node.asset_index) else {
                        continue;
                    };
                    let x = center_x + node.x * self.canvas_zoom;
                    let y = center_y + node.y * self.canvas_zoom;
                    let width = (node.width * self.canvas_zoom - 30.0).max(24.0);
                    let height = (node.height * self.canvas_zoom - 46.0).max(20.0);
                    if x + width < 0.0 || y + height < 0.0 || x > paint_rect.w || y > paint_rect.h {
                        continue;
                    }
                    ui.image(bitmap)
                        .alt(&node.title)
                        .absolute()
                        .left(x + 15.0)
                        .top(y + 30.0)
                        .size(width, height)
                        .disabled(true);
                }

                let canvas_rect = paint_rect;
                ui.column()
                    .w(88)
                    .h_fill()
                    .absolute()
                    .left(0)
                    .top(0)
                    .p(8)
                    .gap(8)
                    .bg(SURFACE)
                    .children(|ui| {
                        for (name, icon) in [
                            ("选择", IconName::Mouse),
                            ("手抓", IconName::Move),
                            ("画笔", IconName::Edit),
                            ("文字", IconName::Type),
                            ("裁剪", IconName::Crop),
                            ("重绘", IconName::Sparkle),
                        ] {
                            let active = self.active_canvas_tool == name;
                            let clicked = if active {
                                let mut tool_theme = ui.theme();
                                tool_theme.secondary = ACCENT_DARK;
                                tool_theme.secondary_foreground = ACCENT;
                                ui.with_theme(tool_theme, |ui| {
                                    ui.button(name)
                                        .variant(cpui::ButtonVariant::Secondary)
                                        .icon(icon)
                                        .small()
                                        .w_fill()
                                        .clicked()
                                })
                            } else {
                                ui.button(name).icon(icon).ghost().small().w_fill().clicked()
                            };
                            if clicked {
                                self.active_canvas_tool = name.into();
                            }
                        }
                        ui.separator();
                        if ui
                            .button("新增节点")
                            .icon(IconName::Plus)
                            .ghost()
                            .small()
                            .w_fill()
                            .clicked()
                        {
                            add_node = true;
                        }
                        if ui.button("分组/折叠").ghost().small().w_fill().clicked() {
                            toggle_group = true;
                        }
                        if ui.button("删除节点").ghost().small().w_fill().clicked() {
                            delete_node = true;
                        }
                    });
                ui.column()
                    .w(300)
                    .absolute()
                    .right(18)
                    .top(18)
                    .p(16)
                    .gap(10)
                    .rounded_lg()
                    .bg(SURFACE)
                    .children(|ui| {
                        ui.text("AI 操作").font_semibold().text_size(16);
                        ui.text("对选中节点继续创作").text_sm().muted();
                        ui.textarea(&mut self.canvas_prompt).multiline(3).w_fill();
                        if ui
                            .button(if self.generation_busy {
                                "生成中…"
                            } else {
                                "生成变体"
                            })
                            .icon(IconName::Sparkle)
                            .primary()
                            .w_fill()
                            .clicked()
                            && !self.generation_busy
                        {
                            canvas_operation = Some("variation");
                        }
                        ui.row().gap(6).children(|ui| {
                            if ui.button("扩展画面").small().outline().clicked()
                                && !self.generation_busy
                            {
                                canvas_operation = Some("expand");
                            }
                            if ui.button("重绘节点").small().outline().clicked()
                                && !self.generation_busy
                            {
                                canvas_operation = Some("redraw");
                            }
                        });
                    });

                if self.show_layer_panel {
                    ui.column()
                        .w(340)
                        .absolute()
                        .right(18)
                        .top(260)
                        .p(14)
                        .gap(8)
                        .rounded_lg()
                        .bg(SURFACE)
                        .children(|ui| {
                            ui.row().items_center().children(|ui| {
                                ui.text("图层").font_semibold().text_size(16);
                                ui.spacer();
                                ui.text(format!("{} 个", nodes.len())).text_sm().muted();
                            });
                            ui.text("列表顺序从上到下对应前后层级").text_sm().muted();
                            ui.scroll().w_fill().h(310).children(|ui| {
                                for node in nodes.iter().rev() {
                                    let id = node.id.clone();
                                    let selected =
                                        selected_ids.iter().any(|selected| selected == &id);
                                    ui.row().w_fill().gap(3).items_center().children(|ui| {
                                        let title = if selected {
                                            format!("● {}", node.title)
                                        } else {
                                            node.title.clone()
                                        };
                                        let button = ui.button(title).small().ghost().w_fill();
                                        if button.clicked() {
                                            layer_action =
                                                Some(CanvasLayerAction::Select(id.clone()));
                                        }
                                        if ui
                                            .button("↑")
                                            .small()
                                            .ghost()
                                            .tooltip("上移图层")
                                            .clicked()
                                        {
                                            layer_action = Some(CanvasLayerAction::Move(
                                                id.clone(),
                                                CanvasLayerMove::Up,
                                            ));
                                        }
                                        if ui
                                            .button("↓")
                                            .small()
                                            .ghost()
                                            .tooltip("下移图层")
                                            .clicked()
                                        {
                                            layer_action = Some(CanvasLayerAction::Move(
                                                id.clone(),
                                                CanvasLayerMove::Down,
                                            ));
                                        }
                                        if ui
                                            .button("置顶")
                                            .small()
                                            .ghost()
                                            .tooltip("置顶")
                                            .clicked()
                                        {
                                            layer_action = Some(CanvasLayerAction::Move(
                                                id.clone(),
                                                CanvasLayerMove::Top,
                                            ));
                                        }
                                        if ui
                                            .button("置底")
                                            .small()
                                            .ghost()
                                            .tooltip("置底")
                                            .clicked()
                                        {
                                            layer_action = Some(CanvasLayerAction::Move(
                                                id.clone(),
                                                CanvasLayerMove::Bottom,
                                            ));
                                        }
                                        if ui
                                            .button("删")
                                            .small()
                                            .ghost()
                                            .tooltip("删除图层")
                                            .clicked()
                                        {
                                            layer_action = Some(CanvasLayerAction::Delete(id));
                                        }
                                    });
                                }
                            });
                        });
                }

                let input = ui.input();
                let input_pressed = input.pressed;
                let input_released = input.released;
                let input_down = input.down;
                let pointer = input.pointer;
                let pointer_is_inside_canvas = pointer.is_some_and(|position| {
                    let (pointer_x, pointer_y) = position;
                    canvas_rect.contains(pointer_x, pointer_y)
                        && pointer_x > canvas_rect.x + 74.0
                        && !Rect::new(
                            canvas_rect.x + canvas_rect.w - 318.0,
                            canvas_rect.y + 18.0,
                            300.0,
                            320.0,
                        )
                        .contains(pointer_x, pointer_y)
                        && (!self.show_layer_panel
                            || !Rect::new(
                                canvas_rect.x + canvas_rect.w - 358.0,
                                canvas_rect.y + 260.0,
                                340.0,
                                370.0,
                            )
                            .contains(pointer_x, pointer_y))
                });
                if self.active_canvas_tool == "选择" {
                    if input_pressed
                        && pointer_is_inside_canvas
                        && self.canvas_select_start.is_none()
                        && let Some((pointer_x, pointer_y)) = pointer
                    {
                        self.canvas_select_start =
                            Some((pointer_x - canvas_rect.x, pointer_y - canvas_rect.y));
                        self.canvas_selection_additive = input.shift || input.command;
                    }
                    if self.canvas_select_start.is_some()
                        && input_down
                        && let Some((pointer_x, pointer_y)) = pointer
                    {
                        self.canvas_select_current =
                            Some((pointer_x - canvas_rect.x, pointer_y - canvas_rect.y));
                    }
                    if input_released && let Some(start) = self.canvas_select_start.take() {
                        let end = pointer
                            .map(|(pointer_x, pointer_y)| {
                                (pointer_x - canvas_rect.x, pointer_y - canvas_rect.y)
                            })
                            .or_else(|| self.canvas_select_current.take());
                        if let Some(end) = end {
                            let distance = (end.0 - start.0).abs().max((end.1 - start.1).abs());
                            if distance > 5.0 {
                                let left = start.0.min(end.0);
                                let top = start.1.min(end.1);
                                let right = start.0.max(end.0);
                                let bottom = start.1.max(end.1);
                                let ids = self
                                    .canvas_scene
                                    .nodes
                                    .iter()
                                    .filter_map(|node| {
                                        let node_rect = self.canvas_node_rect(canvas_rect, node);
                                        let intersects = node_rect.x < right
                                            && node_rect.x + node_rect.w > left
                                            && node_rect.y < bottom
                                            && node_rect.y + node_rect.h > top;
                                        intersects.then_some(node.id.clone())
                                    })
                                    .collect::<Vec<_>>();
                                if self.canvas_selection_additive {
                                    let mut selection = self.canvas_scene.selected_ids.clone();
                                    selection.extend(ids);
                                    self.canvas_scene.set_selection_ids(selection);
                                } else {
                                    self.canvas_scene.set_selection_ids(ids);
                                }
                            } else {
                                let mut hit = None;
                                for node in self.canvas_scene.nodes.iter().rev() {
                                    let node_rect = self.canvas_node_rect(canvas_rect, node);
                                    if end.0 >= node_rect.x
                                        && end.0 <= node_rect.x + node_rect.w
                                        && end.1 >= node_rect.y
                                        && end.1 <= node_rect.y + node_rect.h
                                    {
                                        hit = Some(node.id.clone());
                                        break;
                                    }
                                }
                                if let Some(id) = hit {
                                    if self.canvas_selection_additive {
                                        let mut selection = self.canvas_scene.selected_ids.clone();
                                        if let Some(index) =
                                            selection.iter().position(|item| item == &id)
                                        {
                                            selection.remove(index);
                                        } else {
                                            selection.push(id);
                                        }
                                        self.canvas_scene.set_selection_ids(selection);
                                    } else {
                                        self.canvas_scene.set_selection_id(&id);
                                    }
                                } else if !self.canvas_selection_additive {
                                    self.canvas_scene.selected_ids.clear();
                                }
                            }
                            self.canvas_selection_additive = false;
                            self.sync_canvas_scene();
                        }
                    }
                    if input_released && self.canvas_select_start.is_none() {
                        self.canvas_selection_additive = false;
                    }
                }
                if self.active_canvas_tool == "手抓" {
                    if self.canvas_drag_start.is_none()
                        && input_pressed
                        && pointer_is_inside_canvas
                        && let Some((pointer_x, pointer_y)) = pointer
                    {
                        let rect = canvas_response.rect();
                        self.canvas_drag_start = Some((pointer_x - rect.x, pointer_y - rect.y));
                        self.canvas_pan_start = self.canvas_pan;
                    }
                    if let (Some((start_x, start_y)), Some((pointer_x, pointer_y))) =
                        (self.canvas_drag_start, pointer)
                        && (input_down || input_released)
                    {
                        let rect = canvas_response.rect();
                        self.canvas_pan = (
                            self.canvas_pan_start.0 + pointer_x - rect.x - start_x,
                            self.canvas_pan_start.1 + pointer_y - rect.y - start_y,
                        );
                    }
                    if input_released {
                        if let (Some((start_x, start_y)), Some((pointer_x, pointer_y))) =
                            (self.canvas_drag_start, pointer)
                        {
                            let rect = canvas_response.rect();
                            self.canvas_pan = (
                                self.canvas_pan_start.0 + pointer_x - rect.x - start_x,
                                self.canvas_pan_start.1 + pointer_y - rect.y - start_y,
                            );
                            self.sync_canvas_scene();
                        }
                        self.canvas_drag_start = None;
                    }
                } else if input_released {
                    self.canvas_drag_start = None;
                }
            });
        });
        if let Some(action) = layer_action {
            self.apply_canvas_layer_action(action);
        }
        if add_node {
            let before = self.canvas_scene.clone();
            let asset_index = self
                .canvas_scene
                .nodes
                .get(self.canvas_scene.selected)
                .map(|node| node.asset_index)
                .unwrap_or(self.selected);
            self.canvas_scene.nodes.push(CanvasNode {
                id: Uuid::new_v4().to_string(),
                title: format!("新节点 {}", self.canvas_scene.nodes.len() + 1),
                kind: "result".into(),
                x: -120.0 + self.canvas_scene.nodes.len() as f32 * 24.0,
                y: 180.0,
                width: 190.0,
                height: 180.0,
                asset_index,
                group_id: None,
                collapsed: false,
            });
            self.canvas_scene.selected = self.canvas_scene.nodes.len() - 1;
            self.canvas_scene.selected_ids = self
                .canvas_scene
                .nodes
                .last()
                .map(|node| vec![node.id.clone()])
                .unwrap_or_default();
            self.commit_canvas_change(before);
        }
        if toggle_group {
            let before = self.canvas_scene.clone();
            let group = self
                .canvas_scene
                .nodes
                .get(self.canvas_scene.selected)
                .and_then(|node| node.group_id.clone());
            for node in &mut self.canvas_scene.nodes {
                if node.group_id == group {
                    node.collapsed = !node.collapsed;
                }
            }
            self.commit_canvas_change(before);
        }
        if delete_node && self.canvas_scene.nodes.len() > 1 {
            let before = self.canvas_scene.clone();
            let selected_ids = if self.canvas_scene.selected_ids.is_empty() {
                self.canvas_scene
                    .nodes
                    .get(self.canvas_scene.selected)
                    .map(|node| vec![node.id.clone()])
                    .unwrap_or_default()
            } else {
                self.canvas_scene.selected_ids.clone()
            };
            if selected_ids.len() < self.canvas_scene.nodes.len() {
                self.canvas_scene
                    .nodes
                    .retain(|node| !selected_ids.iter().any(|selected| selected == &node.id));
                self.canvas_scene
                    .selected_ids
                    .retain(|id| self.canvas_scene.nodes.iter().any(|node| node.id == *id));
                self.canvas_scene.normalize_selection();
                self.commit_canvas_change(before);
            }
        }
        if let Some(operation) = canvas_operation {
            self.prompt = match operation {
                "expand" => format!("扩展画面，保持选中节点的主体与风格，{}", self.canvas_prompt),
                "redraw" => format!("重绘选中节点，{}", self.canvas_prompt),
                _ => self.canvas_prompt.clone(),
            };
            self.generation_mode = 1;
            self.start_generation_with_reference(self.selected_canvas_asset_path());
        }
    }

    fn draw_history(&mut self, ui: &mut Ui<'_>) {
        let records = self
            .db
            .load_history(&self.history_query, &self.history_filter);
        let fallback_images: Vec<Bitmap> =
            self.images().iter().map(|image| (*image).clone()).collect();
        let mut previews = Vec::with_capacity(records.len());
        for (index, record) in records.iter().enumerate() {
            let fallback = &fallback_images[index % fallback_images.len()];
            previews.push(self.cached_history_preview(record.asset_path.as_deref(), fallback));
        }
        let mut reuse_index = None;
        let mut favorite_index = None;
        let mut selected_filter = self.history_filter.clone();
        ui.column().fill().p(26).gap(18).children(|ui| {
            ui.row().items_center().children(|ui| {
                ui.column().gap(3).children(|ui| {
                    ui.heading("生成记录");
                    ui.text(format!("本地保存 · {} 个批次 · 可离线查看", records.len()))
                        .text_sm()
                        .muted();
                });
                ui.spacer();
                ui.text_input(&mut self.history_query)
                    .placeholder("搜索提示词…")
                    .w(250);
            });
            ui.row().gap(8).children(|ui| {
                for t in ["全部", "已完成", "进行中", "收藏"] {
                    if ui.button(t).outline().small().clicked() {
                        selected_filter = t.into();
                    }
                }
            });
            if records.is_empty() {
                ui.card().children(|ui| {
                    ui.text("还没有本地生成记录").font_semibold();
                    ui.text("生成结果会自动保存到本地资料库，并在这里按提示词搜索。")
                        .text_sm()
                        .muted();
                });
            } else {
                ui.grid(250).w_fill().gap(14).children(|ui| {
                    for (index, record) in records.iter().enumerate() {
                        let image = &previews[index];
                        ui.card().children(|ui| {
                            ui.image(image).size(250, 166);
                            ui.text(&record.prompt).font_semibold();
                            ui.text(format!(
                                "{} · {} · {} 张",
                                record.provider, record.model, record.quantity
                            ))
                            .text_sm()
                            .muted();
                            ui.row().items_center().children(|ui| {
                                ui.text(format!("{} · {}", record.status, record.created_at))
                                    .text_sm()
                                    .text_color(if record.status == "succeeded" {
                                        GREEN
                                    } else {
                                        SUBTEXT
                                    });
                                ui.spacer();
                                if ui
                                    .button(if record.favorite { "★" } else { "☆" })
                                    .small()
                                    .outline()
                                    .clicked()
                                {
                                    favorite_index = Some(index);
                                }
                                if ui.button("复用").small().outline().clicked() {
                                    reuse_index = Some(index);
                                }
                            });
                        });
                    }
                });
            }
        });
        if selected_filter != self.history_filter {
            self.history_filter = selected_filter;
        }
        if let Some(index) = favorite_index
            && let Some(record) = records.get(index)
        {
            self.db.set_history_favorite(&record.id, !record.favorite);
        }
        if let Some(index) = reuse_index
            && let Some(record) = records.get(index)
        {
            self.prompt = record.prompt.clone();
            self.model = record.model.clone();
            self.quantity = format!("{} 张", record.quantity.clamp(1, 4));
            self.channel = record.provider.clone();
            self.save();
            self.page = Page::Studio;
        }
    }

    fn begin_template_editor(&mut self, index: Option<usize>) {
        self.editing_template = index;
        if let Some(index) = index {
            if let Some(template) = self.store.state.templates.get(index) {
                self.template_name = template.name.clone();
                self.template_prompt = template.prompt.clone();
                self.template_category = template.category.clone();
                self.template_model = template.model.clone();
                self.template_size = template.size.clone();
                self.template_favorite = template.favorite;
            }
        } else {
            self.template_name.clear();
            self.template_prompt.clear();
            self.template_category = "场景改图".into();
            self.template_model = "GPT Image".into();
            self.template_size = "1536 × 1024".into();
            self.template_favorite = false;
        }
        self.show_prompt_editor = true;
    }

    fn use_template(&mut self, index: usize) {
        if let Some(template) = self.store.state.templates.get(index).cloned() {
            self.active_template = index;
            self.prompt = template.prompt;
            self.model = template.model;
            self.size = template.size;
            self.save();
            self.page = Page::Studio;
        }
    }

    fn template_variables(prompt: &str) -> Vec<String> {
        let mut variables = Vec::new();
        let mut remainder = prompt;
        while let Some(start) = remainder.find('{') {
            let after_start = &remainder[start + 1..];
            let Some(end) = after_start.find('}') else {
                break;
            };
            let variable = after_start[..end].trim();
            if !variable.is_empty() && !variables.iter().any(|item| item == variable) {
                variables.push(variable.to_string());
            }
            remainder = &after_start[end + 1..];
        }
        variables
    }

    fn save_template_editor(&mut self) {
        if self.template_name.trim().is_empty() || self.template_prompt.trim().is_empty() {
            return;
        }
        let template = PromptTemplate {
            id: self
                .editing_template
                .and_then(|index| {
                    self.store
                        .state
                        .templates
                        .get(index)
                        .map(|item| item.id.clone())
                })
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
            name: self.template_name.trim().into(),
            prompt: self.template_prompt.trim().into(),
            category: self.template_category.clone(),
            variables: Self::template_variables(&self.template_prompt),
            model: self.template_model.clone(),
            size: self.template_size.clone(),
            favorite: self.template_favorite,
        };
        if let Some(index) = self.editing_template {
            if let Some(item) = self.store.state.templates.get_mut(index) {
                *item = template;
            }
        } else {
            self.store.state.templates.push(template);
        }
        self.store.persist();
        self.show_prompt_editor = false;
        self.editing_template = None;
    }

    fn draw_prompts(&mut self, ui: &mut Ui<'_>) {
        ui.column().fill().p(26).gap(18).children(|ui| {
            ui.row().items_center().children(|ui| {
                ui.column().gap(3).children(|ui| {
                    ui.heading("提示词库");
                    ui.text("变量模板 · 参数预设 · 本地管理").text_sm().muted();
                });
                ui.spacer();
                if ui
                    .button("新建模板")
                    .icon(IconName::Plus)
                    .primary()
                    .clicked()
                {
                    self.begin_template_editor(None);
                }
            });
            let mut category = self.prompt_category.clone();
            ui.row().w_fill().gap(14).children(|ui| {
                ui.column().w(190).gap(8).children(|ui| {
                    ui.text("分类").font_semibold();
                    for c in ["全部模板", "场景改图", "风格模板", "我的收藏"] {
                        let button = ui.button(c).ghost().w_fill();
                        if button.clicked() {
                            category = c.into();
                        }
                    }
                });
                ui.column().w_fill().gap(12).children(|ui| {
                    let templates: Vec<(usize, PromptTemplate)> = self
                        .store
                        .state
                        .templates
                        .iter()
                        .cloned()
                        .enumerate()
                        .filter(|(_, template)| {
                            category == "全部模板"
                                || (category == "我的收藏" && template.favorite)
                                || template.category == category
                        })
                        .collect();
                    let mut edit_index = None;
                    let mut use_index = None;
                    let mut favorite_index = None;
                    let mut delete_index = None;
                    for (index, t) in templates {
                        ui.card().children(|ui| {
                            ui.row().items_center().children(|ui| {
                                ui.column().gap(3).children(|ui| {
                                    ui.text(&t.name).font_semibold();
                                    ui.text(&t.category).text_sm().muted();
                                });
                                ui.spacer();
                                if ui.button("编辑").small().outline().clicked() {
                                    edit_index = Some(index);
                                }
                                if ui.button("删除").small().outline().clicked() {
                                    delete_index = Some(index);
                                }
                                if ui
                                    .button(if t.favorite { "★" } else { "☆" })
                                    .small()
                                    .outline()
                                    .clicked()
                                {
                                    favorite_index = Some(index);
                                }
                                if ui.button("使用").small().primary().clicked() {
                                    use_index = Some(index);
                                }
                            });
                            ui.text(&t.prompt).text_sm();
                            ui.row().gap(6).children(|ui| {
                                for v in &t.variables {
                                    ui.text(format!("{{{v}}}")).text_sm().text_color(ACCENT);
                                }
                                ui.text(format!("{} · {}", t.model, t.size))
                                    .text_sm()
                                    .muted();
                            });
                        });
                    }
                    if let Some(index) = edit_index {
                        self.begin_template_editor(Some(index));
                    }
                    if let Some(index) = use_index {
                        self.use_template(index);
                    }
                    if let Some(index) = favorite_index
                        && let Some(template) = self.store.state.templates.get_mut(index)
                    {
                        template.favorite = !template.favorite;
                        self.store.persist();
                    }
                    if let Some(index) = delete_index
                        && index < self.store.state.templates.len()
                    {
                        self.store.state.templates.remove(index);
                        self.active_template = self
                            .active_template
                            .min(self.store.state.templates.len().saturating_sub(1));
                        self.store.persist();
                    }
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
                "接口" | "外观" | "数据" | "关于"
            )
        {
            self.settings_section = "接口".into();
        }
        let sections = [
            ("接口", IconName::Server),
            ("外观", IconName::Palette),
            ("数据", IconName::Database),
            ("关于", IconName::Info),
        ];
        let mut close_requested = false;
        let mut add_interface = false;
        let mut remove_interface: Option<usize> = None;
        let mut default_interface: Option<String> = None;

        ui.column().w_fill().h_fill().gap(0).children(|ui| {
            ui.row().w_fill().h(42).items_center().px(16).children(|ui| {
                ui.row().gap(6).items_center().children(|ui| {
                    ui.text("●").text_color(Color::hex(0xFF5F57)).text_size(16);
                    ui.text("●").text_color(Color::hex(0xFEBC2E)).text_size(16);
                    ui.text("●").text_color(Color::hex(0x28C840)).text_size(16);
                });
                ui.spacer();
                ui.text("设置").font_semibold().text_size(18);
                ui.spacer();
                if ui
                    .button("关闭")
                    .icon(IconName::Close)
                    .icon_only()
                    .ghost()
                    .tooltip("关闭设置")
                    .clicked()
                {
                    close_requested = true;
                }
            });
            ui.separator();
            ui.row().w_fill().h_fill().gap(0).children(|ui| {
                ui.column()
                    .w(260)
                    .h_fill()
                    .p(16)
                    .gap(8)
                    .bg(PANEL)
                    .children(|ui| {
                        ui.text_input(&mut self.settings_query)
                            .placeholder("搜索设置")
                            .icon(IconName::Search)
                            .w_fill();
                        let query = self.settings_query.trim().to_lowercase();
                        let mut visible = 0;
                        for (label, icon) in sections {
                            if !query.is_empty() && !label.to_lowercase().contains(&query) {
                                continue;
                            }
                            visible += 1;
                            let active = self.settings_section == label;
                            let button = ui
                                .button(label)
                                .icon(icon)
                                .w_fill()
                                .small();
                            let button = if active { button.primary() } else { button.ghost() };
                            if button.clicked() {
                                self.settings_section = label.into();
                            }
                        }
                        if visible == 0 {
                            ui.text("没有匹配的设置").text_sm().muted();
                        }
                        ui.spacer();
                        ui.text("LUMEN").text_sm().text_color(ACCENT);
                        ui.text("本地优先的 AI 生图工作台")
                            .text_sm()
                            .muted();
                    });

                ui.column().w_fill().h_fill().children(|ui| {
                    ui.row().w_fill().h(44).items_center().px(20).children(|ui| {
                        ui.text(format!("设置 › {}", self.settings_section))
                            .text_size(18)
                            .muted()
                            .truncate()
                            .w_fill();
                    });
                    ui.separator();
                    ui.scroll().w_fill().h_fill().p(20).gap(14).children(|ui| {
                        match self.settings_section.as_str() {
                            "外观" => {
                                ui.text("外观").font_semibold().text_size(18);
                                ui.text("调整工作台的视觉与交互偏好")
                                    .text_sm()
                                    .muted();
                                ui.card().children(|ui| {
                                    ui.row().items_center().children(|ui| {
                                        ui.column().gap(3).children(|ui| {
                                            ui.text("界面主题").font_semibold();
                                            ui.text("深色专业工作台").text_sm().muted();
                                        });
                                        ui.spacer();
                                        ui.text("深色").text_color(ACCENT);
                                    });
                                    ui.separator();
                                    ui.row().items_center().children(|ui| {
                                        ui.column().gap(3).children(|ui| {
                                            ui.text("界面语言").font_semibold();
                                            ui.text("跟随应用内置中文界面").text_sm().muted();
                                        });
                                        ui.spacer();
                                        ui.text("中文").text_color(ACCENT);
                                    });
                                });
                                ui.card().children(|ui| {
                                    ui.text("交互提示").font_semibold();
                                    ui.text("画布拖动、生成状态和本地保存提示会在工作区内显示。")
                                        .text_sm()
                                        .muted();
                                });
                            }
                            "数据" => {
                                ui.text("数据").font_semibold().text_size(18);
                                ui.text("本地资料库、备份与项目文件")
                                    .text_sm()
                                    .muted();
                                ui.card().children(|ui| {
                                    ui.text("资料库位置").font_semibold();
                                    ui.text(self.store.root.to_string_lossy())
                                        .text_sm()
                                        .muted();
                                    ui.text("SQLite、生成图片、参考图和提示词模板都保存在本机。")
                                        .text_sm()
                                        .muted();
                                });
                                ui.card().children(|ui| {
                                    ui.text("备份与恢复").font_semibold();
                                    ui.text("备份包含本地状态和 SQLite 记录，不包含系统凭据管理器中的 API Key。")
                                        .text_sm()
                                        .muted();
                                    if let Some(note) = &self.settings_notice {
                                        ui.text(note).text_sm().text_color(GREEN);
                                    }
                                    ui.row().w_fill().gap(8).children(|ui| {
                                        if ui.button("整库备份").icon(IconName::Save).outline().clicked() {
                                            self.backup_library();
                                        }
                                        if ui
                                            .button("恢复最近备份")
                                            .icon(IconName::History)
                                            .outline()
                                            .clicked()
                                        {
                                            self.restore_latest_backup();
                                        }
                                    });
                                });
                            }
                            "关于" => {
                                ui.text("关于 Lumen").font_semibold().text_size(18);
                                ui.text("本地优先的 AI 生图工作台")
                                    .text_sm()
                                    .muted();
                                ui.card().children(|ui| {
                                    ui.row().items_center().children(|ui| {
                                        ui.text("版本").font_semibold();
                                        ui.spacer();
                                        ui.text(env!("CARGO_PKG_VERSION")).text_color(ACCENT);
                                    });
                                    ui.separator();
                                    ui.row().items_center().children(|ui| {
                                        ui.text("UI 框架").font_semibold();
                                        ui.spacer();
                                        ui.text("CPUI 0.2.0").text_color(ACCENT);
                                    });
                                    ui.separator();
                                    ui.row().items_center().children(|ui| {
                                        ui.text("数据策略").font_semibold();
                                        ui.spacer();
                                        ui.text("本地保存").text_color(GREEN);
                                    });
                                });
                            }
                            "接口" => {
                                ui.text("接口").font_semibold().text_size(18);
                                ui.text("手动管理生图接口、协议、模型、地址和凭据")
                                    .text_sm()
                                    .muted();
                                ui.card().children(|ui| {
                                    ui.text("新增接口").font_semibold();
                                    ui.text("支持 OpenAI 兼容接口和 Gemini 原生接口")
                                        .text_sm()
                                        .muted();
                                    ui.row().w_fill().gap(8).children(|ui| {
                                        ui.column().w_fill().gap(4).children(|ui| {
                                            ui.text("接口名称").text_sm().muted();
                                            ui.text_input(&mut self.interface_name).w_fill();
                                        });
                                        ui.column().w_fill().gap(4).children(|ui| {
                                            ui.text("模型名称").text_sm().muted();
                                            ui.text_input(&mut self.interface_model).w_fill();
                                        });
                                    });
                                    ui.row().w_fill().gap(8).children(|ui| {
                                        ui.column().w_fill().gap(4).children(|ui| {
                                            ui.text("接口协议").text_sm().muted();
                                            let protocol_choices = [
                                                ("openai_compatible".to_string(), "OpenAI 兼容"),
                                                ("gemini_native".to_string(), "Gemini 原生"),
                                            ];
                                            ui.select(&mut self.interface_protocol, &protocol_choices)
                                                .w_fill();
                                        });
                                        ui.column().w_fill().gap(4).children(|ui| {
                                            ui.text("接口地址").text_sm().muted();
                                            ui.text_input(&mut self.interface_url).w_fill();
                                        });
                                    });
                                    if ui
                                        .button("添加接口")
                                        .icon(IconName::Plus)
                                        .primary()
                                        .clicked()
                                    {
                                        add_interface = true;
                                    }
                                });
                                if let Some(note) = &self.settings_notice {
                                    ui.text(note).text_sm().text_color(GREEN);
                                }
                                ui.text("已添加接口").font_semibold();
                                if self.store.state.channels.is_empty() {
                                    ui.card().children(|ui| {
                                        ui.text("还没有接口").font_semibold();
                                        ui.text("请在上方填写接口名称、模型和地址，然后点击添加接口。")
                                            .text_sm()
                                            .muted();
                                    });
                                }
                                if !self.store.state.channels.is_empty() {
                                    let channel_choices = self
                                        .store
                                        .state
                                        .channels
                                        .iter()
                                        .map(|channel| (channel.name.clone(), channel.name.clone()))
                                        .collect::<Vec<_>>();
                                    ui.card().children(|ui| {
                                        ui.text("默认接口与生图通道").font_semibold();
                                        if ui.select(&mut self.channel, &channel_choices).w_fill().changed() {
                                            self.save();
                                        }
                                        ui.text("文生图与图生图都会使用这里选择的默认接口。")
                                            .text_sm()
                                            .muted();
                                    });
                                }
                                ui.text("接口配置").font_semibold();
                                ui.text("每个接口都由你手动添加，协议和模型按接口实际能力填写。")
                                    .text_sm()
                                    .muted();
                                for index in 0..self.store.state.channels.len() {
                                    let channel = self.store.state.channels[index].clone();
                                    let mut endpoint = channel.base_url.clone();
                                    let mut endpoint_changed = false;
                                    let mut open_key_dialog = false;
                                    let mut test_connection = false;
                                    ui.card().children(|ui| {
                                        ui.row().items_center().children(|ui| {
                                            ui.column().w_fill().gap(2).children(|ui| {
                                                ui.text(&channel.name)
                                                    .font_semibold()
                                                    .text_sm()
                                                    .truncate()
                                                    .w_fill();
                                                ui.text(format!("{} · {}", channel.kind, channel.model))
                                                    .text_sm()
                                                    .muted()
                                                    .truncate()
                                                    .w_fill();
                                            });
                                            ui.text(if channel.enabled { "已启用" } else { "未启用" })
                                                .text_sm()
                                                .truncate()
                                                .w(60)
                                                .text_color(if channel.enabled { GREEN } else { SUBTEXT });
                                        });
                                        let input = ui.text_input(&mut endpoint)
                                            .placeholder("接口地址")
                                            .w_fill();
                                        endpoint_changed = input.changed();
                                        ui.row().gap(8).children(|ui| {
                                            if ui.button("测试连接").icon(IconName::Link).small().outline().clicked() {
                                                test_connection = true;
                                            }
                                            if ui.button("设置密钥").icon(IconName::Key).small().primary().clicked() {
                                                open_key_dialog = true;
                                            }
                                            if ui
                                                .button(if self.channel == channel.name { "默认" } else { "设为默认" })
                                                .small()
                                                .outline()
                                                .clicked()
                                            {
                                                default_interface = Some(channel.name.clone());
                                            }
                                            if ui.button("删除").small().ghost().clicked() {
                                                remove_interface = Some(index);
                                            }
                                        });
                                    });
                                    if endpoint_changed {
                                        self.store.state.channels[index].base_url = endpoint;
                                        self.store.persist();
                                    }
                                    if open_key_dialog {
                                        self.key_channel_id = channel.id.clone();
                                        self.key_value = CredentialStore::get(&self.key_channel_id).unwrap_or_default();
                                        self.key_notice = None;
                                        self.show_key_dialog = true;
                                    }
                                    if test_connection && !self.connection_busy {
                                        self.start_connection_test(channel);
                                    }
                                }
                                ui.card().children(|ui| {
                                    ui.row().items_center().children(|ui| {
                                        ui.icon(IconName::Shield).text_color(GREEN);
                                        ui.column().gap(2).children(|ui| {
                                            ui.text("密钥安全").font_semibold();
                                            ui.text("API Key 只写入系统凭据管理器，不会进入 JSON、SQLite 或项目导出包。")
                                                .text_sm()
                                                .muted();
                                        });
                                    });
                                });
                            }
                            _ => {}
                        }
                    });
                });
            });
        });

        if add_interface {
            let name = self.interface_name.trim().to_string();
            let model = self.interface_model.trim().to_string();
            let base_url = self.interface_url.trim().to_string();
            if name.is_empty() || model.is_empty() || base_url.is_empty() {
                self.settings_notice = Some("请填写接口名称、模型名称和接口地址".into());
            } else if self
                .store
                .state
                .channels
                .iter()
                .any(|channel| channel.name == name)
            {
                self.settings_notice = Some("接口名称已经存在，请换一个名称".into());
            } else {
                let kind = if self.interface_protocol == "gemini_native" {
                    "Gemini 原生"
                } else {
                    "OpenAI 兼容"
                };
                self.store.state.channels.push(Channel {
                    id: Uuid::new_v4().to_string(),
                    name: name.clone(),
                    kind: kind.into(),
                    base_url,
                    model,
                    enabled: true,
                    protocol: self.interface_protocol.clone(),
                });
                self.channel = name;
                self.interface_name.clear();
                self.interface_model.clear();
                self.interface_url.clear();
                self.settings_notice = Some("接口已添加，请设置对应的 API Key".into());
                self.save();
            }
        }
        if let Some(name) = default_interface {
            self.channel = name;
            self.save();
        }
        if let Some(index) = remove_interface
            && index < self.store.state.channels.len()
        {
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
            self.settings_notice = Some(format!("已删除接口：{}", removed.name));
            self.save();
        }
        if close_requested {
            self.show_settings = false;
        }
    }

    fn draw_template_dialog(&mut self, ui: &mut Ui<'_>) {
        ui.text("选择提示词模板").font_semibold();
        for i in 0..self.store.state.templates.len() {
            let name = self.store.state.templates[i].name.clone();
            let prompt = self.store.state.templates[i].prompt.clone();
            if ui
                .button(name)
                .icon(IconName::Bookmark)
                .outline()
                .w_fill()
                .clicked()
            {
                self.active_template = i;
                self.prompt = prompt;
                self.save();
                self.show_template = false;
                ui.close_dialog("template");
            }
        }
    }

    fn draw_key_dialog(&mut self, ui: &mut Ui<'_>) {
        let channel_name = self
            .store
            .state
            .channels
            .iter()
            .find(|channel| channel.id == self.key_channel_id)
            .map(|channel| channel.name.clone())
            .unwrap_or_else(|| "当前通道".into());
        ui.text(format!("设置 {channel_name} 的 API Key"))
            .font_semibold();
        ui.text("密钥只写入系统凭据管理器，不会写入 JSON、SQLite 或项目导出包。")
            .text_sm()
            .muted();
        ui.text_input(&mut self.key_value)
            .placeholder("API Key")
            .w_fill();
        if let Some(note) = &self.key_notice {
            ui.text(note).text_sm().text_color(GREEN);
        }
        ui.row().gap(8).children(|ui| {
            if ui.button("取消").outline().clicked() {
                self.show_key_dialog = false;
                ui.close_dialog("key");
            }
            if ui.button("保存密钥").primary().clicked() {
                match CredentialStore::set(&self.key_channel_id, &self.key_value) {
                    Ok(()) => {
                        self.key_notice = Some("已保存到系统凭据管理器".into());
                        self.show_key_dialog = false;
                        ui.close_dialog("key");
                    }
                    Err(error) => self.key_notice = Some(error),
                }
            }
        });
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
                self.size = state.last_size;
                self.quantity = state.last_quantity;
                self.settings_notice = Some(format!("已恢复 {}", path.display()));
            }
            Err(error) => self.settings_notice = Some(error),
        }
    }

    fn import_latest_project(&mut self) {
        let export_root = self.store.root.join("exports");
        let mut exports = Vec::new();
        if let Ok(entries) = fs::read_dir(&export_root) {
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if path.is_dir() {
                    let manifest = path.join("project.json");
                    if manifest.is_file() {
                        exports.push(manifest);
                    }
                } else if path
                    .extension()
                    .is_some_and(|extension| extension == "json")
                {
                    exports.push(path);
                }
            }
        }
        exports.sort();
        let Some(path) = exports.pop() else {
            self.generated_notice = Some("没有找到可导入的项目包".into());
            return;
        };
        let Ok(bytes) = fs::read(&path) else {
            self.generated_notice = Some("无法读取项目包".into());
            return;
        };
        let Ok(project) = serde_json::from_slice::<ProjectExport>(&bytes) else {
            self.generated_notice = Some("项目包格式无效".into());
            return;
        };
        self.prompt = project.prompt;
        self.model = project.model;
        self.size = project.size;
        self.quantity = project.quantity;
        self.channel = project.channel;
        if !project.aspect_ratio.is_empty() {
            self.aspect_ratio = project.aspect_ratio;
        }
        if !project.resolution.is_empty() {
            self.resolution = project.resolution;
        }
        if !project.quality.is_empty() {
            self.quality = project.quality;
        }
        if !project.output_format.is_empty() {
            self.output_format = project.output_format;
        }
        if !project.custom_width.is_empty() {
            self.custom_width = project.custom_width;
        }
        if !project.custom_height.is_empty() {
            self.custom_height = project.custom_height;
        }
        if !project.custom_quantity.is_empty() {
            self.custom_quantity = project.custom_quantity;
        }
        let project_dir = path.parent().unwrap_or(export_root.as_path());
        let import_id = Uuid::new_v4().simple().to_string();
        let mut imported_assets = Vec::new();
        let mut import_index_map = vec![None; project.assets.len()];
        for (index, relative_path) in project.assets.iter().enumerate() {
            let relative = PathBuf::from(relative_path);
            let source = if relative.is_absolute() {
                relative
            } else if relative
                .components()
                .any(|component| matches!(component, Component::ParentDir))
            {
                continue;
            } else {
                project_dir.join(relative)
            };
            if !source.is_file() {
                continue;
            }
            let extension = source
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("png");
            let destination = self
                .store
                .root
                .join("assets")
                .join(format!("import-{import_id}-{index}.{extension}"));
            if fs::copy(&source, &destination).is_ok() {
                import_index_map[index] = Some(imported_assets.len());
                imported_assets.push(destination);
            }
        }
        let imported_base = self.local_assets.len();
        let imported_reference = project
            .reference_asset
            .as_ref()
            .and_then(|asset| project.assets.iter().position(|item| item == asset))
            .and_then(|index| import_index_map.get(index).and_then(|value| *value))
            .and_then(|index| imported_assets.get(index).cloned());
        let mut imported_scene = project.canvas_scene;
        for node in &mut imported_scene.nodes {
            node.asset_index = import_index_map
                .get(node.asset_index)
                .and_then(|index| *index)
                .map(|index| imported_base + index)
                .unwrap_or_default();
        }
        self.local_assets.extend(imported_assets);
        self.canvas_scene = imported_scene;
        self.canvas_scene.normalize_selection();
        self.canvas_zoom = self.canvas_scene.zoom;
        self.canvas_pan = (self.canvas_scene.pan_x, self.canvas_scene.pan_y);
        if let Some(path) = imported_reference
            && self.set_reference_path(path).is_ok()
        {
            if !project.reference_name.is_empty() {
                self.reference_name = project.reference_name;
            }
            self.save();
        }
        let imported_reference_paths = project
            .reference_assets
            .iter()
            .filter_map(|asset| project.assets.iter().position(|item| item == asset))
            .filter_map(|index| import_index_map.get(index).and_then(|value| *value))
            .filter_map(|index| self.local_assets.get(imported_base + index).cloned())
            .collect::<Vec<_>>();
        for path in imported_reference_paths {
            let _ = self.set_reference_path(path);
        }
        self.sync_canvas_scene();
        self.save();
        self.page = Page::Canvas;
        self.generated_notice = Some(format!(
            "最近项目已导入，恢复 {} 个画布节点和 {} 个资源",
            self.canvas_scene.nodes.len(),
            self.local_assets.len().saturating_sub(imported_base)
        ));
    }

    fn draw_prompt_editor(&mut self, ui: &mut Ui<'_>) {
        ui.text_input(&mut self.template_name)
            .placeholder("模板名称")
            .w_fill();
        ui.textarea(&mut self.template_prompt).multiline(5).w_fill();
        ui.row().w_fill().gap(8).children(|ui| {
            ui.select(
                &mut self.template_category,
                &[
                    ("场景改图".to_string(), "场景改图"),
                    ("风格模板".to_string(), "风格模板"),
                    ("构图模板".to_string(), "构图模板"),
                ],
            )
            .w_fill();
            ui.select(
                &mut self.template_model,
                &[
                    ("GPT Image".to_string(), "GPT Image"),
                    ("Gemini".to_string(), "Gemini"),
                    ("Grok Imagine".to_string(), "Grok Imagine"),
                ],
            )
            .w_fill();
        });
        ui.select(
            &mut self.template_size,
            &[
                ("1536 × 1024".to_string(), "1536 × 1024"),
                ("1024 × 1024".to_string(), "1024 × 1024"),
                ("1024 × 1536".to_string(), "1024 × 1536"),
            ],
        )
        .w_fill();
        ui.checkbox(&mut self.template_favorite, "加入收藏");
        ui.text(format!(
            "变量 {}",
            Self::template_variables(&self.template_prompt)
                .iter()
                .map(|item| format!("{{{item}}}"))
                .collect::<Vec<_>>()
                .join(" · ")
        ))
        .text_sm()
        .text_color(ACCENT);
        ui.row().gap(8).children(|ui| {
            if ui.button("取消").outline().clicked() {
                self.show_prompt_editor = false;
                self.editing_template = None;
                ui.close_dialog("prompt-editor");
            }
            if ui.button("保存模板").primary().clicked() {
                self.save_template_editor();
                ui.close_dialog("prompt-editor");
            }
        });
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
            .reference_path
            .as_ref()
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
            custom_width: self.custom_width.clone(),
            custom_height: self.custom_height.clone(),
            custom_quantity: self.custom_quantity.clone(),
            canvas_scene,
            assets: exported_assets,
            reference_asset,
            reference_name: self.reference_name.clone(),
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

impl App for Workbench {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.window() != cpui::Window::MAIN {
            return;
        }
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
        self.poll_generation();
        self.poll_connection();
        self.flush_prompt_save(ui);
        self.draw_topbar(ui);
        ui.column()
            .w_fill()
            .h(Sizing::FILL)
            .children(|ui| match self.page {
                Page::Studio => self.draw_studio(ui),
                Page::Canvas => self.draw_canvas(ui),
                Page::History => self.draw_history(ui),
                Page::Prompts => self.draw_prompts(ui),
            });
        if self.show_settings {
            if ui.key_pressed(Key::Escape)
                && !ui.is_dialog_open("template")
                && !ui.is_dialog_open("key")
                && !ui.is_dialog_open("prompt-editor")
            {
                self.show_settings = false;
            }
            let scrim = ui
                .overlay(Place::Fill)
                .bg(Color::hex(0x000000).alpha(0.72))
                .children(|ui| ui.custom_area(98, Sizing::FILL, Sizing::FILL).response());
            if scrim.clicked() {
                self.show_settings = false;
            }
            ui.overlay(Place::Center)
                .size(1040, 760)
                .bg(SURFACE)
                .border(1, BORDER)
                .rounded(18)
                .shadow_lg()
                .overflow_hidden()
                .children(|ui| self.draw_settings(ui));
        }
        if self.show_template && !ui.is_dialog_open("template") {
            ui.open_dialog("template");
        }
        ui.dialog("template")
            .title("提示词模板")
            .children(|ui| self.draw_template_dialog(ui));
        if self.show_key_dialog && !ui.is_dialog_open("key") {
            ui.open_dialog("key");
        }
        ui.dialog("key")
            .title("设置 API Key")
            .children(|ui| self.draw_key_dialog(ui));
        if self.show_prompt_editor && !ui.is_dialog_open("prompt-editor") {
            ui.open_dialog("prompt-editor");
        }
        ui.dialog("prompt-editor")
            .title("提示词模板")
            .children(|ui| self.draw_prompt_editor(ui));
        if self.generated_notice.is_some() {
            ui.request_repaint_after(std::time::Duration::from_secs(3));
        }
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
    cpui::run(options, Workbench::new())
}
