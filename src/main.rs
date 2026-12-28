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
    App, Appearance, Bitmap, Color, ColorStop, FileDialog, GradientShape, IconName, Key, Options,
    Place, Rect, Shortcut, Sizing, Theme, Ui,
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum LocalRedrawTool {
    Brush,
    Eraser,
}

#[derive(Clone, Copy, PartialEq, Eq)]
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
            nodes: vec![
                CanvasNode {
                    id: "reference".into(),
                    title: "海岸灯塔".into(),
                    kind: "reference".into(),
                    x: -354.0,
                    y: -153.0,
                    width: 464.0,
                    height: 306.0,
                    asset_index: 0,
                    group_id: Some("batch-04".into()),
                    collapsed: false,
                },
                CanvasNode {
                    id: "variant-b".into(),
                    title: "变体 B".into(),
                    kind: "result".into(),
                    x: 144.0,
                    y: -153.0,
                    width: 210.0,
                    height: 139.0,
                    asset_index: 1,
                    group_id: Some("batch-04".into()),
                    collapsed: false,
                },
                CanvasNode {
                    id: "variant-c".into(),
                    title: "变体 C".into(),
                    kind: "result".into(),
                    x: 144.0,
                    y: 15.0,
                    width: 210.0,
                    height: 139.0,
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
            Page::Studio => "工作台",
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
        || note.contains("请填写")
        || note.contains("已经存在")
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

/// macOS 27（Golden Gate）Liquid Glass 交通灯球体：
/// 外圈亮边渐变（底部折射反光更亮）+ 纵向渐变玻璃体 + 内圈折射暗环 + 顶部渐隐镜面高光。
fn paint_traffic_glass(p: &mut cpui::Painter<'_>, rim: [Color; 2], ring: Color, body: [Color; 2]) {
    let rim_stops = [ColorStop::new(rim[0], 0.0), ColorStop::new(rim[1], 1.0)];
    p.fill_gradient(
        Rect::new(0.0, 0.0, 14.0, 14.0),
        7.0,
        GradientShape::Linear(180.0),
        &rim_stops,
    );
    let body_stops = [ColorStop::new(body[0], 0.0), ColorStop::new(body[1], 1.0)];
    p.fill_gradient(
        Rect::new(1.35, 1.35, 11.3, 11.3),
        5.65,
        GradientShape::Linear(180.0),
        &body_stops,
    );
    p.circle((7.0, 7.0), 5.75, 0.85, ring.alpha(0.65));
    let gloss_stops = [
        ColorStop::new(Color::hex(0xFFFFFF).alpha(0.42), 0.0),
        ColorStop::new(Color::hex(0xFFFFFF).alpha(0.0), 1.0),
    ];
    p.fill_gradient(
        Rect::new(3.0, 2.2, 8.0, 3.2),
        1.6,
        GradientShape::Linear(180.0),
        &gloss_stops,
    );
}

fn draw_window_controls(ui: &mut Ui<'_>, close_requested: &mut bool, tooltip: &str) {
    if cfg!(target_os = "macos") {
        ui.row().gap(9.0).items_center().children(|ui| {
            if ui
                .canvas(14.0, 14.0)
                .paint(|p| {
                    let hovered = p.response().hovered();
                    if hovered {
                        paint_traffic_glass(
                            p,
                            [Color::hex(0xFF968A), Color::hex(0xFFB8AC)],
                            Color::hex(0xC4382D),
                            [Color::hex(0xFF8476), Color::hex(0xE84C3F)],
                        );
                        let mark = Color::hex(0x5E1711);
                        p.line((4.6, 4.6), (9.4, 9.4), 1.35, mark);
                        p.line((4.6, 9.4), (9.4, 4.6), 1.35, mark);
                    } else {
                        paint_traffic_glass(
                            p,
                            [Color::hex(0xFF8B7D), Color::hex(0xFFB0A3)],
                            Color::hex(0xC4382D),
                            [Color::hex(0xFF7364), Color::hex(0xE34235)],
                        );
                    }
                })
                .clicked()
            {
                *close_requested = true;
            }
            ui.canvas(14.0, 14.0).paint(|p| {
                paint_traffic_glass(
                    p,
                    [Color::hex(0xFFE36E), Color::hex(0xFFF2A6)],
                    Color::hex(0xC58F12),
                    [Color::hex(0xFFD640), Color::hex(0xECAD0F)],
                );
            });
            ui.canvas(14.0, 14.0).paint(|p| {
                paint_traffic_glass(
                    p,
                    [Color::hex(0x90EA6A), Color::hex(0xB0F796)],
                    Color::hex(0x2FA91C),
                    [Color::hex(0x6BDF47), Color::hex(0x3BBD23)],
                );
            });
        });
    } else {
        let mut close_theme = ui.theme();
        close_theme.foreground = SUBTEXT;
        close_theme.muted = PANEL;
        close_theme.radius = 6.0;
        close_theme.control_height = 30.0;
        close_theme.font_size = 13.0;
        if ui.with_theme(close_theme, |ui| {
            ui.button("关闭")
                .icon(IconName::Close)
                .icon_only()
                .ghost()
                .tooltip(tooltip)
                .clicked()
        }) {
            *close_requested = true;
        }
    }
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
    prompt_search: String,
    template_name: String,
    template_prompt: String,
    template_category: String,
    template_model: String,
    template_size: String,
    template_favorite: bool,
    active_template: usize,
    studio_paths: Vec<PathBuf>,
    studio_bitmaps: Vec<Bitmap>,
    studio_is_demo: bool,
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
    local_redraw_bitmap: Option<Bitmap>,
    local_redraw_overlay: Option<Bitmap>,
    local_redraw_overlay_rgba: Vec<u8>,
    local_redraw_mask_rgba: Vec<u8>,
    local_redraw_size: (u32, u32),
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
}

impl Workbench {
    fn new(dir: PathBuf) -> Self {
        let store = Store::load(dir);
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
        let db = Database::new(&store.root);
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
            prompt_search: String::new(),
            template_name: String::new(),
            template_prompt: String::new(),
            template_category: "场景改图".into(),
            template_model: "GPT Image".into(),
            template_size: "1536 × 1024".into(),
            template_favorite: false,
            active_template: 0,
            studio_paths: Vec::new(),
            studio_bitmaps: Vec::new(),
            studio_is_demo: true,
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
            local_redraw_bitmap: None,
            local_redraw_overlay: None,
            local_redraw_overlay_rgba: Vec::new(),
            local_redraw_mask_rgba: Vec::new(),
            local_redraw_size: (0, 0),
            local_redraw_tool: LocalRedrawTool::Brush,
            local_redraw_color: LocalRedrawColor::Red,
            local_redraw_brush_size: 65.0,
            local_redraw_prompt: String::new(),
            local_redraw_drawing: false,
            local_redraw_last_point: None,
            local_redraw_undo: Vec::new(),
            local_redraw_redo: Vec::new(),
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
            store,
            db,
        };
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
        for node in &self.canvas_scene.nodes {
            let index = node.asset_index;
            if let Some(path) = self.local_assets.get(index) {
                self.canvas_bitmaps
                    .entry(index)
                    .or_insert_with(|| load_bitmap_from_path(path));
            }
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
                        ui.button("设置").outline().icon(IconName::Gear).clicked()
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
            self.studio_is_demo = false;
            self.selected = 0;
        }
    }

    /// 当前工作台展示的批次：(图片路径, 位图, 是否为示例批次)。
    fn current_studio_batch(&self) -> (Vec<PathBuf>, Vec<Bitmap>, bool) {
        if !self.studio_is_demo && !self.studio_bitmaps.is_empty() {
            let count = self.studio_bitmaps.len().min(self.studio_paths.len());
            return (
                self.studio_paths[..count].to_vec(),
                self.studio_bitmaps[..count].to_vec(),
                false,
            );
        }
        let demo_dir = self.store.root.join("assets");
        let paths = ["coast-A.png", "coast-B.png", "coast-C.png", "coast-D.png"]
            .iter()
            .map(|name| demo_dir.join(name))
            .collect();
        let bitmaps = vec![
            self.image_a.clone(),
            self.image_b.clone(),
            self.image_c.clone(),
            self.image_d.clone(),
        ];
        (paths, bitmaps, true)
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

        let (paths, bitmaps, is_demo) = self.current_studio_batch();
        let count = bitmaps.len().min(paths.len()).max(1);
        let selected_idx = self.selected.min(count.saturating_sub(1));
        let mode_label = if self.generation_mode == 0 {
            "文生图"
        } else {
            "图生图"
        };
        let title_base = if is_demo {
            "海岸灯塔 · 示例批次".to_string()
        } else {
            short_label(self.prompt.trim(), 26)
        };
        let batch_title = if title_base.is_empty() {
            "未命名批次".to_string()
        } else {
            title_base
        };
        let subtitle = if is_demo {
            "内置示例预览 · 生成新图片后展示真实结果".to_string()
        } else {
            format!(
                "{} · {} · {} · 共 {} 张",
                self.model,
                mode_label,
                self.size.replace('x', " × "),
                count
            )
        };
        let busy = self.generation_busy;
        let compare_mode = self.studio_compare;
        let status_note = self.generation_status.clone();
        let notice = self.generated_notice.clone();
        let model_name = self.model.clone();
        let size_label = self.size.replace('x', " × ");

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
                            if is_demo {
                                ui.row()
                                    .px(10)
                                    .py(4)
                                    .rounded(6)
                                    .bg(ACCENT_DARK)
                                    .children(|ui| {
                                        ui.text("示例预览").text_size(12).text_color(ACCENT);
                                    });
                            }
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

                let max_cols = count.clamp(1, if compare_mode { 4 } else { 2 });
                let win_w = ui.window_size().0;
                let col_w = (win_w - 360.0 - 48.0 - (max_cols.saturating_sub(1)) as f32 * 14.0)
                    / max_cols as f32;
                let img_box_w = (col_w - 24.0).max(120.0);
                let img_h: f32 = if max_cols >= 4 { 200.0 } else { 210.0 };

                ui.scroll().w_fill().h_fill().px(24).pb(16).children(|ui| {
                    ui.grid_cols(max_cols as u32)
                        .w_fill()
                        .gap(14)
                        .children(|ui| {
                            for (idx, image) in bitmaps.iter().take(count).enumerate() {
                                let selected = idx == selected_idx;
                                let tag = if idx < 10 {
                                    ((b'A' + idx as u8) as char).to_string()
                                } else {
                                    (idx + 1).to_string()
                                };
                                let (dw, dh) = fit_image_size(image, img_box_w, img_h);
                                let card =
                                    ui.column().w_fill().gap(10).p(12).rounded(12).bg(SURFACE);
                                let card = if selected {
                                    card.border(2, ACCENT)
                                } else {
                                    card.border(1, BORDER)
                                };
                                let (_, response) = card.children_with_response(|ui| {
                                    ui.column()
                                        .w_fill()
                                        .h(img_h)
                                        .rounded(8)
                                        .bg(Color::hex(0x0E0F12))
                                        .items_center()
                                        .justify_center()
                                        .children(|ui| {
                                            ui.image(image)
                                                .size(dw, dh)
                                                .alt(format!("生成结果变体 {tag}"));
                                        });
                                    ui.row().w_fill().items_center().gap(8).children(|ui| {
                                        ui.row()
                                            .size(24, 24)
                                            .rounded(6)
                                            .justify_center()
                                            .items_center()
                                            .bg(if selected { ACCENT } else { MUTED })
                                            .children(|ui| {
                                                ui.text(&tag)
                                                    .font_semibold()
                                                    .text_size(12)
                                                    .text_color(if selected {
                                                        Color::hex(0x201C3B)
                                                    } else {
                                                        TEXT
                                                    });
                                            });
                                        ui.text(if selected { "已选" } else { "变体" })
                                            .text_size(13)
                                            .text_color(if selected { ACCENT } else { SUBTEXT });
                                        ui.spacer();
                                        if ui.with_theme(btn_theme, |ui| {
                                            ui.button("预览大图")
                                                .icon(IconName::Eye)
                                                .icon_only()
                                                .ghost()
                                                .small()
                                                .tooltip("查看原图")
                                                .clicked()
                                        }) {
                                            preview_idx = Some(idx);
                                        }
                                        if ui.with_theme(btn_theme, |ui| {
                                            ui.button("作参考图")
                                                .icon(IconName::Image)
                                                .icon_only()
                                                .ghost()
                                                .small()
                                                .tooltip("设为参考图继续创作")
                                                .clicked()
                                        }) {
                                            ref_idx = Some(idx);
                                        }
                                    });
                                });
                                if response.clicked() {
                                    choose_idx = Some(idx);
                                }
                            }
                        });
                });

                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                ui.column().w_fill().px(24).py(14).children(|ui| {
                    ui.row().w_fill().items_center().gap(12).children(|ui| {
                        ui.column().w_fill().gap(3).children(|ui| {
                            let tag = if selected_idx < 10 {
                                ((b'A' + selected_idx as u8) as char).to_string()
                            } else {
                                (selected_idx + 1).to_string()
                            };
                            ui.text(format!("已选 {tag} · {model_name} · {size_label}"))
                                .text_size(13)
                                .text_color(SUBTEXT)
                                .line_clamp(1);
                            if let Some(note) = &notice {
                                ui.text(note).text_size(12).text_color(GREEN).line_clamp(1);
                            }
                        });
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
        let size_px_text = self.size.replace('x', " × ");
        let model_label = self
            .selected_channel_config()
            .map(|channel| channel.model)
            .filter(|model| !model.is_empty())
            .unwrap_or_else(|| "未设置".to_string());
        let channel_choices = self
            .store
            .state
            .channels
            .iter()
            .map(|channel| (channel.name.clone(), channel.name.clone()))
            .collect::<Vec<_>>();
        let res_choices = [
            ("1K".to_string(), "1K"),
            ("2K".to_string(), "2K"),
            ("4K".to_string(), "4K"),
            ("8K".to_string(), "8K"),
        ];
        let qty_choices = [
            ("1 张".to_string(), "1 张"),
            ("2 张".to_string(), "2 张"),
            ("3 张".to_string(), "3 张"),
            ("5 张".to_string(), "5 张"),
            ("自定义".to_string(), "自定义"),
        ];
        let mut channel_value = self.channel.clone();
        let mut selected_res = self.resolution.clone();
        let mut selected_qty = self.quantity.clone();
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
        let custom_qty_visible = self.quantity == "自定义";

        let gen_label = if busy {
            "正在生成…".to_string()
        } else {
            format!("生成 {quantity} 张图片")
        };
        let status_info: Option<(String, Color)> =
            if let Some(status) = self.generation_status.clone() {
                let color = if busy {
                    ACCENT
                } else if status.contains("失败")
                    || status.contains("请")
                    || status.contains("没有返回")
                {
                    WARNING_COLOR
                } else {
                    GREEN
                };
                Some((status, color))
            } else {
                self.generated_notice.clone().map(|note| (note, GREEN))
            };
        let generate_shortcut = ui.shortcut_pressed(Shortcut::command(Key::Enter));

        let mut mode_changed = false;
        let mut aspect_action: Option<String> = None;
        let mut resolution_action: Option<String> = None;
        let mut quantity_action: Option<String> = None;
        let mut quality_action: Option<String> = None;
        let mut format_action: Option<String> = None;
        let mut mention_insert: Option<usize> = None;
        let mut remove_reference: Option<usize> = None;
        let mut channel_changed = false;
        let mut clear_prompt = false;
        let mut open_template_dialog = false;
        let mut open_interface_settings = false;
        let mut open_file_dialog = false;
        let mut more_toggled = false;
        let mut custom_size_changed = false;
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
                                        .w_fill()
                                        .changed()
                                }) {
                                    channel_changed = true;
                                }
                                ui.row()
                                    .w_fill()
                                    .items_center()
                                    .gap(8)
                                    .px(2)
                                    .children(|ui| {
                                        ui.text("模型")
                                            .text_size(11)
                                            .text_color(SUBTEXT.alpha(0.8));
                                        ui.spacer();
                                        ui.text(&model_label)
                                            .text_size(12)
                                            .text_color(SUBTEXT)
                                            .line_clamp(1);
                                    });
                            }
                        });

                        // 画面比例：无描边柔和色块 + 像素尺寸挂在标签右侧
                        ui.column().w_fill().gap(8).children(|ui| {
                            param_label_row(ui, "画面比例", &format!("{size_px_text} px"));
                            ui.grid_cols(4).w_fill().gap(6).children(|ui| {
                                for ratio in
                                    ["1:1", "3:4", "4:3", "9:16", "16:9", "2:3", "3:2", "custom"]
                                {
                                    let active = aspect_now == ratio;
                                    let text = if ratio == "custom" {
                                        "自定义"
                                    } else {
                                        ratio
                                    };
                                    if ui.with_theme(param_chip_theme(base_theme, active), |ui| {
                                        ui.button(text)
                                            .variant(cpui::ButtonVariant::Secondary)
                                            .small()
                                            .w_fill()
                                            .clicked()
                                    }) {
                                        aspect_action = Some(ratio.into());
                                    }
                                }
                            });
                            if aspect_now == "custom" {
                                ui.row().w_fill().gap(8).items_center().children(|ui| {
                                    if ui.with_theme(control_theme, |ui| {
                                        ui.text_input(&mut self.custom_width).w_fill().changed()
                                    }) {
                                        custom_size_changed = true;
                                    }
                                    ui.text("×").text_size(12).text_color(SUBTEXT);
                                    if ui.with_theme(control_theme, |ui| {
                                        ui.text_input(&mut self.custom_height).w_fill().changed()
                                    }) {
                                        custom_size_changed = true;
                                    }
                                });
                            }
                        });

                        // 分辨率与数量：并排两列下拉（对齐设计稿「画幅 | 数量」紧凑双列）
                        ui.row().w_fill().gap(12).items_start().children(|ui| {
                            ui.column().w_fill().gap(8).children(|ui| {
                                param_label_row(ui, "分辨率", "");
                                if ui.with_theme(control_theme, |ui| {
                                    ui.select(&mut selected_res, &res_choices)
                                        .w_fill()
                                        .changed()
                                }) {
                                    resolution_action = Some(selected_res.clone());
                                }
                            });
                            ui.column().w_fill().gap(8).children(|ui| {
                                param_label_row(ui, "数量", "");
                                if ui.with_theme(control_theme, |ui| {
                                    ui.select(&mut selected_qty, &qty_choices)
                                        .w_fill()
                                        .changed()
                                }) {
                                    quantity_action = Some(selected_qty.clone());
                                }
                                if custom_qty_visible {
                                    ui.row().w_fill().gap(6).items_center().children(|ui| {
                                        if ui.with_theme(control_theme, |ui| {
                                            ui.text_input(&mut self.custom_quantity)
                                                .w_fill()
                                                .changed()
                                        }) {
                                            custom_quantity_changed = true;
                                        }
                                        ui.text("张").text_size(11).text_color(SUBTEXT);
                                    });
                                }
                            });
                        });

                        // 更多设置：折叠头 + 同款柔和色块
                        ui.column().w_fill().gap(12).children(|ui| {
                            ui.row()
                                .w_fill()
                                .items_center()
                                .rounded(8)
                                .px(4)
                                .py(4)
                                .children(|ui| {
                                    if ui.with_theme(ghost_theme, |ui| {
                                        ui.button("更多设置")
                                            .icon(if more_open {
                                                IconName::ChevronUp
                                            } else {
                                                IconName::ChevronDown
                                            })
                                            .ghost()
                                            .small()
                                            .clicked()
                                    }) {
                                        more_toggled = true;
                                    }
                                    ui.spacer();
                                    ui.text(&more_summary)
                                        .text_size(11)
                                        .text_color(SUBTEXT.alpha(0.78));
                                });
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
                    if let Some((status, color)) = &status_info {
                        ui.text(status)
                            .text_size(12)
                            .text_color(*color)
                            .line_clamp(2);
                    }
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
        if mode_changed || channel_changed {
            if channel_changed {
                self.channel = channel_value;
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
        if open_template_dialog {
            self.show_template = true;
        }
        if open_interface_settings {
            self.settings_section = "接口".into();
            self.show_settings = true;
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
        self.start_generation_with_reference_and_mask(reference_override, None);
    }

    fn start_generation_with_reference_and_mask(
        &mut self,
        reference_override: Option<PathBuf>,
        mask_override: Option<Vec<u8>>,
    ) {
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
            mask_png: mask_override,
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
        for (index, bitmap) in decoded.iter().take(4).cloned().enumerate() {
            match index {
                0 => self.image_a = bitmap,
                1 => self.image_b = bitmap,
                2 => self.image_c = bitmap,
                3 => self.image_d = bitmap,
                _ => {}
            }
        }
        self.studio_paths = paths.clone();
        self.studio_bitmaps = decoded;
        self.studio_is_demo = false;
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
        self.db.save_canvas_scene(&self.canvas_scene);
    }

    fn draw_canvas(&mut self, ui: &mut Ui<'_>) {
        self.refresh_canvas_bitmap_cache();
        let blocked = self.show_settings
            || self.preview_item.is_some()
            || self.show_local_redraw
            || ui.is_dialog_open("canvas-ai");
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
                    let nav_open = self.draw_canvas_navigation(ui, view);
                    let dock_open = self.draw_canvas_dock(ui, view, &mut action);
                    if !context_open && !dock_open && !nav_open && self.canvas_drag.is_none() {
                        ui.key("selection-bar", |ui| {
                            self.draw_canvas_selection_bar(ui, view, &mut action)
                        });
                    }
                    if !blocked && self.canvas_drag.is_none() {
                        if action.is_none() && !context_open && !dock_open && !nav_open {
                            action = self.canvas_shortcuts(ui);
                        }
                        if let Some(action) = action {
                            self.perform_canvas_action(ui, action);
                        }
                    }
                });
            });
        self.draw_canvas_ai_dialog(ui);
        self.draw_local_redraw_editor(ui);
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

    fn draw_canvas_navigation(&mut self, ui: &mut Ui<'_>, view: CanvasPoint) -> bool {
        let (navigation_open, _) = canvas_bar(ui)
            .left(16)
            .top(12)
            .children_with_response(|ui| {
                let nav = ui
                    .button("无限画布")
                    .icon(&self.logo)
                    .icon_end(IconName::ChevronDown)
                    .ghost()
                    .response();
                ui.dropdown_menu(&nav)
                    .children(|ui| {
                        for (page, icon) in [
                            (Page::Studio, IconName::Sparkle),
                            (Page::History, IconName::Clock),
                            (Page::Prompts, IconName::Bookmark),
                        ] {
                            if ui.menu_item(page.title()).icon(icon).clicked() {
                                self.page = page;
                            }
                        }
                    })
                    .is_some()
            });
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
        canvas_bar(ui)
            .right(16)
            .top(12)
            .children_with_response(|ui| {
                ui.row().items_center().gap(6).px(8).children(|ui| {
                    if self.generation_busy {
                        ui.spinner();
                        ui.text("生成中…").text_color(ACCENT).text_size(12);
                    } else {
                        ui.icon(IconName::Database).size(15).text_color(GREEN);
                        ui.text("本地模式").text_color(GREEN).text_size(12);
                    }
                });
                canvas_divider(ui);
                if canvas_icon(ui, IconName::Gear, "设置", true).clicked() {
                    self.show_settings = true;
                }
            });
        navigation_open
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
                    let (images, _, _) = self.current_studio_batch();
                    if let Some(path) = images.get(self.selected).or(images.first()) {
                        self.put_paths_on_canvas(std::slice::from_ref(path), "工作台图片");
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
                        let export = ui.menu_item("导出项目").icon(IconName::Upload).clicked();
                        let import = ui
                            .menu_item("导入最近的项目")
                            .icon(IconName::FolderOpen)
                            .clicked();
                        if export || import {
                            if export {
                                self.export_project();
                            } else {
                                self.import_latest_project();
                            }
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

    fn begin_local_redraw(&mut self) {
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
        self.local_redraw_tool = LocalRedrawTool::Brush;
        self.local_redraw_color = LocalRedrawColor::Red;
        self.local_redraw_brush_size = 65.0;
        self.local_redraw_prompt.clear();
        self.local_redraw_drawing = false;
        self.local_redraw_last_point = None;
        self.local_redraw_undo.clear();
        self.local_redraw_redo.clear();
        self.show_local_redraw = true;
        self.rebuild_local_redraw_overlay();
    }

    fn local_redraw_has_selection(&self) -> bool {
        self.local_redraw_mask_rgba
            .chunks_exact(4)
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
        let left = ((start.0.min(end.0) - radius).floor().max(0.0)) as u32;
        let right = ((start.0.max(end.0) + radius).ceil().min(width as f32 - 1.0)) as u32;
        let top = ((start.1.min(end.1) - radius).floor().max(0.0)) as u32;
        let bottom = ((start.1.max(end.1) + radius)
            .ceil()
            .min(height as f32 - 1.0)) as u32;
        let [red, green, blue] = self.local_redraw_color.rgb();
        for sample in 0..=count {
            let t = sample as f32 / count as f32;
            let center_x = start.0 + (end.0 - start.0) * t;
            let center_y = start.1 + (end.1 - start.1) * t;
            for y in top..=bottom {
                for x in left..=right {
                    let dx = x as f32 + 0.5 - center_x;
                    let dy = y as f32 + 0.5 - center_y;
                    if dx * dx + dy * dy > radius * radius {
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
                    self.begin_local_redraw();
                } else {
                    self.canvas_ai = op;
                    ui.open_dialog("canvas-ai");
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
            Delete | Move(_) | Fold => {
                let before = self.canvas_scene.clone();
                match action {
                    Delete => self.canvas_scene.remove_selection(),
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
            let dest = self
                .store
                .root
                .join("assets")
                .join(format!("canvas-{}.{extension}", Uuid::new_v4().simple()));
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

    fn draw_canvas_ai_dialog(&mut self, ui: &mut Ui<'_>) {
        let op = self.canvas_ai;
        let generate = op == CanvasAi::Generate;
        let submit = ui.dialog("canvas-ai").title(op.label()).children(|ui| {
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
                self.size,
                self.quantity_count()
            ))
            .text_color(SUBTEXT)
            .text_size(12);
            let mut theme = page_input_theme(ui.theme());
            theme.surface = PANEL;
            ui.with_theme(theme, |ui| {
                ui.textarea(&mut self.canvas_prompt)
                    .placeholder(if generate {
                        "描述要生成的图片"
                    } else {
                        "描述想修改的内容"
                    })
                    .multiline(4)
                    .w_fill();
            });
            if !generate {
                ui.row().gap(6).children(|ui| {
                    for (label, text) in [
                        ("月光氛围", "把海面改成月光氛围，保留灯塔与构图"),
                        ("电影感", "改成电影感光影与色调，细节丰富"),
                    ] {
                        if ui.button(label).small().clicked() {
                            self.canvas_prompt = text.into();
                        }
                    }
                });
            }
            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                if ui.button("取消").ghost().clicked() {
                    ui.close_dialog("canvas-ai");
                }
                ui.button("开始生成")
                    .icon(IconName::Sparkle)
                    .primary()
                    .disabled(
                        self.generation_busy || (generate && self.canvas_prompt.trim().is_empty()),
                    )
                    .clicked()
            })
        });
        if submit != Some(true) {
            return;
        }
        ui.close_dialog("canvas-ai");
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
            CanvasAi::Variation if instruction.is_empty() => "生成这张图片的一个创意变体".into(),
            CanvasAi::Variation => instruction.to_owned(),
        };
        self.generation_mode = i32::from(!generate);
        self.start_generation_with_reference(reference);
        if let Some(note) = &self.generation_status {
            ui.toast(note).key("canvas-generation");
        }
    }

    fn draw_local_redraw_editor(&mut self, ui: &mut Ui<'_>) {
        if !self.show_local_redraw {
            return;
        }
        if ui.key_pressed(Key::Escape) {
            self.show_local_redraw = false;
            self.local_redraw_drawing = false;
            return;
        }
        let Some(bitmap) = self.local_redraw_bitmap.clone() else {
            self.show_local_redraw = false;
            return;
        };
        let (win_w, win_h) = ui.window_size();
        let panel_w = (win_w - 48.0).clamp(760.0, 1240.0);
        let panel_h = (win_h - 60.0).clamp(520.0, 820.0);
        let header_h = 62.0;
        let footer_h = 64.0;
        let controls_w = 330.0;
        let image_area_w = (panel_w - controls_w).max(360.0);
        let image_area_h = (panel_h - header_h - footer_h).max(300.0);
        let (image_w, image_h) = fit_image_size(
            &bitmap,
            (image_area_w - 34.0).max(200.0),
            (image_area_h - 34.0).max(200.0),
        );
        let image_rect = Rect::new(
            (image_area_w - image_w) * 0.5,
            (image_area_h - image_h) * 0.5,
            image_w,
            image_h,
        );
        let overlay = self.local_redraw_overlay.clone();
        let has_selection = self.local_redraw_has_selection();
        let node_title = self
            .canvas_scene
            .primary()
            .map(|node| node.title.clone())
            .unwrap_or_else(|| "当前图片".into());
        let mut interaction = None;
        let mut close_requested = false;
        let mut confirm_requested = false;
        let mut undo_requested = false;
        let mut redo_requested = false;
        let mut clear_requested = false;

        let scrim = ui
            .overlay(Place::Fill)
            .bg(Color::hex(0x000000).alpha(0.72))
            .children(|ui| ui.custom_area(112, Sizing::FILL, Sizing::FILL).response());
        if scrim.clicked() {
            close_requested = true;
        }
        ui.overlay(Place::Center)
            .w(panel_w)
            .h(panel_h)
            .bg(SURFACE)
            .border(1, BORDER)
            .rounded(14)
            .shadow_lg()
            .overflow_hidden()
            .children(|ui| {
                ui.column().w_fill().h_fill().gap(0).children(|ui| {
                    ui.row()
                        .w_fill()
                        .h(header_h)
                        .px(24)
                        .gap(12)
                        .items_center()
                        .bg(PANEL)
                        .children(|ui| {
                            if cfg!(target_os = "macos") {
                                draw_window_controls(
                                    ui,
                                    &mut close_requested,
                                    "关闭局部重绘（Esc）",
                                );
                            }
                            ui.text("局部重绘")
                                .font_semibold()
                                .text_size(17)
                                .text_color(TEXT);
                            ui.text(format!(
                                "  {node_title} · {} × {}",
                                bitmap.size().0,
                                bitmap.size().1
                            ))
                            .text_size(13)
                            .text_color(SUBTEXT)
                            .line_clamp(1)
                            .w_fill();
                            if !cfg!(target_os = "macos") {
                                draw_window_controls(
                                    ui,
                                    &mut close_requested,
                                    "关闭局部重绘（Esc）",
                                );
                            }
                        });
                    ui.row().w_fill().h(image_area_h).gap(0).children(|ui| {
                        let (canvas_response, _) = ui
                            .stack()
                            .w(image_area_w)
                            .h(image_area_h)
                            .bg(Color::hex(0x111216))
                            .children_with_response(|ui| {
                                ui.image(&bitmap)
                                    .absolute()
                                    .left(image_rect.x)
                                    .top(image_rect.y)
                                    .size(image_rect.w, image_rect.h)
                                    .alt("局部重绘原图");
                                if let Some(overlay) = &overlay {
                                    ui.image(overlay)
                                        .absolute()
                                        .left(image_rect.x)
                                        .top(image_rect.y)
                                        .size(image_rect.w, image_rect.h)
                                        .alt("局部重绘选区");
                                }
                                ui.canvas(Sizing::FILL, Sizing::FILL)
                                    .aria_label("局部重绘选区")
                                    .paint(|p| {
                                        let (w, h) = p.size();
                                        p.rect(
                                            Rect::new(0.0, 0.0, w, h),
                                            Color::hex(0x000000).alpha(0.0),
                                        );
                                    })
                            });
                        interaction = Some(canvas_response);
                        ui.column()
                            .w(controls_w)
                            .h(image_area_h)
                            .p(20)
                            .gap(12)
                            .bg(PANEL)
                            .children(|ui| {
                                ui.row().w_fill().gap(8).children(|ui| {
                                    if ui
                                        .button("画笔")
                                        .icon(IconName::PenTool)
                                        .w_fill()
                                        .variant(
                                            if self.local_redraw_tool == LocalRedrawTool::Brush {
                                                cpui::ButtonVariant::Secondary
                                            } else {
                                                cpui::ButtonVariant::Ghost
                                            },
                                        )
                                        .clicked()
                                    {
                                        self.local_redraw_tool = LocalRedrawTool::Brush;
                                    }
                                    if ui
                                        .button("橡皮擦")
                                        .icon(IconName::Eraser)
                                        .w_fill()
                                        .variant(
                                            if self.local_redraw_tool == LocalRedrawTool::Eraser {
                                                cpui::ButtonVariant::Secondary
                                            } else {
                                                cpui::ButtonVariant::Ghost
                                            },
                                        )
                                        .clicked()
                                    {
                                        self.local_redraw_tool = LocalRedrawTool::Eraser;
                                    }
                                });
                                ui.text("标记颜色").text_size(12).text_color(SUBTEXT);
                                ui.row().w_fill().gap(8).children(|ui| {
                                    if ui
                                        .button("● 红色")
                                        .w_fill()
                                        .variant(
                                            if self.local_redraw_color == LocalRedrawColor::Red {
                                                cpui::ButtonVariant::Secondary
                                            } else {
                                                cpui::ButtonVariant::Ghost
                                            },
                                        )
                                        .clicked()
                                    {
                                        self.local_redraw_color = LocalRedrawColor::Red;
                                    }
                                    if ui
                                        .button("● 绿色")
                                        .w_fill()
                                        .variant(
                                            if self.local_redraw_color == LocalRedrawColor::Green {
                                                cpui::ButtonVariant::Secondary
                                            } else {
                                                cpui::ButtonVariant::Ghost
                                            },
                                        )
                                        .clicked()
                                    {
                                        self.local_redraw_color = LocalRedrawColor::Green;
                                    }
                                });
                                ui.row().w_fill().items_center().children(|ui| {
                                    ui.text("笔刷大小").text_size(12).text_color(SUBTEXT);
                                    ui.spacer();
                                    ui.text(format!("{:.0} px", self.local_redraw_brush_size))
                                        .text_size(12)
                                        .text_color(TEXT);
                                });
                                ui.slider(&mut self.local_redraw_brush_size, 8.0..=180.0)
                                    .step(1.0)
                                    .w_fill();
                                ui.row().w_fill().gap(8).children(|ui| {
                                    if canvas_icon(
                                        ui,
                                        IconName::Undo,
                                        "撤销笔画",
                                        !self.local_redraw_undo.is_empty(),
                                    )
                                    .clicked()
                                    {
                                        undo_requested = true;
                                    }
                                    if canvas_icon(
                                        ui,
                                        IconName::Redo,
                                        "重做笔画",
                                        !self.local_redraw_redo.is_empty(),
                                    )
                                    .clicked()
                                    {
                                        redo_requested = true;
                                    }
                                    if canvas_icon(ui, IconName::Trash, "清除选区", has_selection)
                                        .clicked()
                                    {
                                        clear_requested = true;
                                    }
                                });
                                ui.column().w_fill().h(1).bg(BORDER);
                                ui.text("重绘要求").text_size(12).text_color(SUBTEXT);
                                ui.textarea(&mut self.local_redraw_prompt)
                                    .placeholder("描述选中区域需要如何修改")
                                    .multiline(5)
                                    .w_fill();
                                ui.text(if has_selection {
                                    "已标记区域，可继续涂抹调整"
                                } else {
                                    "请先绘制需要重绘的区域"
                                })
                                .text_size(12)
                                .text_color(if has_selection { GREEN } else { SUBTEXT });
                            });
                    });
                    ui.row()
                        .w_fill()
                        .h(footer_h)
                        .px(20)
                        .items_center()
                        .bg(Color::hex(0x1A1B20))
                        .children(|ui| {
                            ui.text("画笔标记的区域会发送为透明蒙版，仅重绘该区域")
                                .text_size(12)
                                .text_color(SUBTEXT)
                                .w_fill();
                            if ui.button("取消").ghost().clicked() {
                                close_requested = true;
                            }
                            if ui
                                .button("确认并生成")
                                .icon(IconName::Check)
                                .primary()
                                .disabled(!has_selection || self.generation_busy)
                                .clicked()
                            {
                                confirm_requested = true;
                            }
                        });
                });
            });

        if close_requested {
            self.show_local_redraw = false;
            self.local_redraw_drawing = false;
            return;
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
        if let Some(response) = interaction {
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
        let pointer = input.pointer;
        let inside = pointer.is_some_and(|(x, y)| {
            image_rect.contains(x - response.rect().x, y - response.rect().y)
        });
        if input.pressed && response.hovered() && inside {
            self.save_local_redraw_snapshot();
            self.local_redraw_drawing = true;
            self.local_redraw_last_point =
                pointer.map(|(x, y)| (x - response.rect().x, y - response.rect().y));
            if let Some(point) = self.local_redraw_last_point {
                self.apply_local_redraw_line(point, point, image_rect);
            }
        } else if self.local_redraw_drawing
            && input.down
            && inside
            && let Some((x, y)) =
                pointer.map(|(x, y)| (x - response.rect().x, y - response.rect().y))
        {
            let point = (x, y);
            let from = self.local_redraw_last_point.unwrap_or(point);
            self.apply_local_redraw_line(from, point, image_rect);
            self.local_redraw_last_point = Some(point);
        }
        if self.local_redraw_drawing && (input.released || input.cancel || !input.down) {
            self.local_redraw_drawing = false;
            self.local_redraw_last_point = None;
        }
        if response.hovered() || self.local_redraw_drawing {
            ui.set_cursor(cpui::CursorIcon::Crosshair);
        }
    }

    fn submit_local_redraw(&mut self, ui: &mut Ui<'_>) {
        let Some(reference) = self.selected_canvas_asset_path() else {
            ui.toast("找不到当前图片").warning();
            return;
        };
        if fs::read(&reference).is_err() {
            ui.toast("无法读取当前图片，请重新导入").warning();
            return;
        }
        let Some(mask) = self.local_redraw_mask_png() else {
            ui.toast("无法生成局部蒙版").warning();
            return;
        };
        let instruction = self.local_redraw_prompt.trim();
        if instruction.is_empty() {
            ui.toast("请描述局部区域需要如何修改").warning();
            return;
        }
        let Some(channel) = self.selected_channel_config() else {
            ui.toast("请先在设置 › 接口中添加并选择接口").warning();
            return;
        };
        if CredentialStore::get(&channel.id).is_some()
            && channel
                .protocol_name()
                .to_ascii_lowercase()
                .contains("gemini")
        {
            ui.toast("当前 Gemini 接口不支持局部蒙版重绘，请切换到 OpenAI 兼容接口")
                .warning();
            return;
        }
        self.prompt = format!("局部重绘选区：{instruction}");
        self.generation_mode = 1;
        self.show_local_redraw = false;
        self.start_generation_with_reference_and_mask(Some(reference), Some(mask));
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
        let fallback_images: Vec<Bitmap> =
            self.images().iter().map(|image| (*image).clone()).collect();
        let mut previews = Vec::with_capacity(records.len());
        for (index, record) in records.iter().enumerate() {
            let fallback = &fallback_images[index % fallback_images.len()];
            previews.push(self.cached_history_preview(record.asset_path.as_deref(), fallback));
        }

        let btn_theme = page_button_theme(ui.theme());
        let control_theme = page_input_theme(ui.theme());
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
                .h(92)
                .px(28)
                .items_center()
                .children(|ui| {
                    ui.column().w_fill().gap(5).children(|ui| {
                        ui.text("生成记录")
                            .font_semibold()
                            .text_size(24)
                            .text_color(TEXT);
                        ui.text(format!(
                            "本地保存 · 共 {} 个批次 · 当前显示 {} 个 · 可离线查看",
                            counts[0],
                            records.len()
                        ))
                        .text_size(13)
                        .text_color(SUBTEXT)
                        .line_clamp(1)
                        .w_fill();
                    });
                    ui.with_theme(control_theme, |ui| {
                        ui.text_input(&mut self.history_query)
                            .placeholder("搜索提示词、模型或接口…")
                            .icon(IconName::Search)
                            .w(300);
                    });
                });
            ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);

            ui.row()
                .w_fill()
                .h(56)
                .px(28)
                .items_center()
                .gap(8)
                .children(|ui| {
                    for (idx, label) in ["全部", "已完成", "进行中", "收藏"].iter().enumerate()
                    {
                        let active = self.history_filter == *label;
                        let text = format!("{label} {}", counts[idx]);
                        let clicked = if active {
                            ui.with_theme(filter_active, |ui| {
                                ui.button(text)
                                    .variant(cpui::ButtonVariant::Secondary)
                                    .small()
                                    .clicked()
                            })
                        } else {
                            ui.with_theme(filter_idle, |ui| {
                                ui.button(text).ghost().small().clicked()
                            })
                        };
                        if clicked {
                            selected_filter = (*label).to_string();
                        }
                    }
                    ui.spacer();
                    ui.text("点击封面查看原图 · 数据保存在本地 SQLite")
                        .text_size(12)
                        .text_color(SUBTEXT);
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
                    let img_box_w = (col_w - 24.0).max(140.0);
                    let img_h = 172.0;

                    ui.scroll().w_fill().h_fill().children(|ui| {
                        ui.grid_cols(cols as u32).w_fill().gap(16).children(|ui| {
                            for (index, record) in records.iter().enumerate() {
                                let image = &previews[index];
                                let (dw, dh) = fit_image_size(image, img_box_w, img_h);
                                let (status_text, status_color) = match record.status.as_str() {
                                    "succeeded" => ("● 已完成", GREEN),
                                    "pending" | "processing" => ("● 进行中", ACCENT),
                                    _ => ("● 已记录", SUBTEXT),
                                };
                                ui.column()
                                    .w_fill()
                                    .gap(0)
                                    .rounded(12)
                                    .bg(SURFACE)
                                    .border(1, BORDER)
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
                                            .children_with_response(|ui| {
                                                ui.image(image).size(dw, dh).alt("批次封面");
                                            });
                                        if cover_resp.clicked() {
                                            preview_index = Some(index);
                                        }

                                        ui.column().w_fill().p(12).gap(8).children(|ui| {
                                            ui.text(&record.prompt)
                                                .font_semibold()
                                                .text_size(14)
                                                .text_color(TEXT)
                                                .line_clamp(2)
                                                .w_fill();
                                            ui.text(format!(
                                                "{} · {} · {} 张",
                                                record.provider, record.model, record.quantity
                                            ))
                                            .text_size(12)
                                            .text_color(SUBTEXT)
                                            .line_clamp(1)
                                            .w_fill();
                                            ui.row().w_fill().items_center().gap(8).children(
                                                |ui| {
                                                    ui.column().w_fill().gap(3).children(|ui| {
                                                        ui.text(status_text)
                                                            .text_size(12)
                                                            .text_color(status_color);
                                                        ui.text(format_history_time(
                                                            &record.created_at,
                                                        ))
                                                        .text_size(12)
                                                        .text_color(SUBTEXT);
                                                    });
                                                    ui.row().items_center().gap(4).children(|ui| {
                                                        let mut fav_theme = btn_theme;
                                                        fav_theme.foreground = if record.favorite {
                                                            WARNING_COLOR
                                                        } else {
                                                            SUBTEXT
                                                        };
                                                        if ui.with_theme(fav_theme, |ui| {
                                                            ui.button("收藏")
                                                                .icon(IconName::Star)
                                                                .icon_only()
                                                                .ghost()
                                                                .small()
                                                                .tooltip(if record.favorite {
                                                                    "取消收藏"
                                                                } else {
                                                                    "加入收藏"
                                                                })
                                                                .clicked()
                                                        }) {
                                                            favorite_index = Some(index);
                                                        }
                                                        if ui.with_theme(btn_theme, |ui| {
                                                            ui.button("放入画布")
                                                                .icon(IconName::PanelRight)
                                                                .icon_only()
                                                                .ghost()
                                                                .small()
                                                                .tooltip("将该批次放入画布")
                                                                .clicked()
                                                        }) {
                                                            canvas_batch_index = Some(index);
                                                        }
                                                        if ui.with_theme(btn_theme, |ui| {
                                                            ui.button("复用")
                                                                .primary()
                                                                .small()
                                                                .clicked()
                                                        }) {
                                                            reuse_index = Some(index);
                                                        }
                                                    });
                                                },
                                            );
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
            && let (Some(record), Some(image)) = (records.get(index), previews.get(index))
        {
            self.preview_item = Some((image.clone(), short_label(&record.prompt, 48)));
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
        let mut category = self.prompt_category.clone();
        let mut btn_theme = settings_button_theme(ui.theme());
        btn_theme.radius = 8.0;
        btn_theme.control_height = 34.0;
        btn_theme.control_height_sm = 32.0;
        let mut control_theme = settings_control_theme(ui.theme());
        control_theme.radius = 8.0;
        let mut nav_theme = ui.theme();
        nav_theme.row_height = 38.0;
        nav_theme.radius_sm = 8.0;
        nav_theme.muted = ACCENT_DARK;
        nav_theme.foreground = TEXT;
        nav_theme.muted_foreground = SUBTEXT;
        nav_theme.font_size = 14.0;

        let scene_count = self
            .store
            .state
            .templates
            .iter()
            .filter(|t| t.category == "场景改图")
            .count();
        let style_count = self
            .store
            .state
            .templates
            .iter()
            .filter(|t| t.category == "风格模板")
            .count();
        let compose_count = self
            .store
            .state
            .templates
            .iter()
            .filter(|t| t.category == "构图模板")
            .count();
        let fav_count = self
            .store
            .state
            .templates
            .iter()
            .filter(|t| t.favorite)
            .count();
        let total_count = self.store.state.templates.len();
        let categories = [
            ("全部模板", IconName::Layers, total_count),
            ("场景改图", IconName::Image, scene_count),
            ("风格模板", IconName::Palette, style_count),
            ("构图模板", IconName::Crop, compose_count),
            ("我的收藏", IconName::Star, fav_count),
        ];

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
                        ui.text("变量模板 · 参数预设 · 本地管理")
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
                ui.column()
                    .w(232)
                    .h_fill()
                    .px(10)
                    .pt(20)
                    .pb(20)
                    .gap(4)
                    .bg(SURFACE)
                    .children(|ui| {
                        ui.row()
                            .w_fill()
                            .px(10)
                            .pb(8)
                            .items_center()
                            .children(|ui| {
                                ui.text("分类")
                                    .text_size(13)
                                    .font_semibold()
                                    .text_color(SUBTEXT);
                            });
                        ui.with_theme(nav_theme, |ui| {
                            for (label, icon, count) in categories {
                                ui.sidebar_item(&mut category, label.to_string(), label)
                                    .icon(icon)
                                    .badge(count.to_string());
                            }
                        });
                        ui.spacer();
                        ui.column().w_fill().px(10).pt(12).gap(4).children(|ui| {
                            ui.text("点击「使用」可将模板与参数")
                                .text_size(12)
                                .text_color(SUBTEXT);
                            ui.text("直接带入工作台").text_size(12).text_color(SUBTEXT);
                        });
                    });

                ui.column().w_fill().h_fill().gap(0).children(|ui| {
                    ui.row()
                        .w_fill()
                        .h(62)
                        .px(28)
                        .items_center()
                        .gap(16)
                        .children(|ui| {
                            let heading = if category == "全部模板" {
                                "最近使用".to_string()
                            } else {
                                category.clone()
                            };
                            ui.text(&heading)
                                .font_semibold()
                                .text_size(16)
                                .text_color(TEXT);
                            ui.spacer();
                            ui.with_theme(control_theme, |ui| {
                                ui.text_input(&mut self.prompt_search)
                                    .placeholder("搜索模板、变量或模型…")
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
                                    let in_category = category == "全部模板"
                                        || (category == "我的收藏" && t.favorite)
                                        || t.category == category;
                                    if !in_category {
                                        return false;
                                    }
                                    if query.is_empty() {
                                        return true;
                                    }
                                    t.name.to_lowercase().contains(query.as_str())
                                        || t.prompt.to_lowercase().contains(query.as_str())
                                        || t.model.to_lowercase().contains(query.as_str())
                                        || t.variables
                                            .iter()
                                            .any(|v| v.to_lowercase().contains(query.as_str()))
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
                                        ui.text("可以新建一个提示词模板，或换个分类与关键词试试")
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
                            let mut favorite_index = None;
                            let mut delete_index = None;
                            for (index, t) in templates {
                                let is_active = index == self.active_template;
                                let border_color = if is_active {
                                    ACCENT.alpha(0.45)
                                } else {
                                    BORDER
                                };
                                ui.column()
                                    .w_fill()
                                    .gap(12)
                                    .p(18)
                                    .rounded(12)
                                    .bg(SURFACE)
                                    .border(1, border_color)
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
                                            if t.favorite {
                                                ui.icon(IconName::Star)
                                                    .size(14)
                                                    .text_color(WARNING_COLOR);
                                            }
                                            ui.spacer();
                                            ui.text(format!("{} · {}", t.model, t.size))
                                                .text_size(13)
                                                .text_color(SUBTEXT);
                                        });
                                        ui.text(&t.prompt).text_size(14).text_color(TEXT);
                                        ui.row().w_fill().items_center().gap(8).children(|ui| {
                                            ui.row().items_center().gap(6).children(|ui| {
                                                if t.variables.is_empty() {
                                                    ui.text("无变量 · 直接复用")
                                                        .text_size(12)
                                                        .text_color(SUBTEXT);
                                                } else {
                                                    for v in &t.variables {
                                                        ui.row()
                                                            .px(8)
                                                            .py(3)
                                                            .rounded(6)
                                                            .bg(Color::hex(0x282044))
                                                            .children(|ui| {
                                                                ui.text(format!("{{{v}}}"))
                                                                    .text_size(12)
                                                                    .text_color(ACCENT);
                                                            });
                                                    }
                                                }
                                            });
                                            ui.spacer();
                                            ui.row().items_center().gap(6).children(|ui| {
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
                                                    delete_index = Some(index);
                                                }
                                                let mut fav_theme = btn_theme;
                                                fav_theme.foreground = if t.favorite {
                                                    WARNING_COLOR
                                                } else {
                                                    SUBTEXT
                                                };
                                                if ui.with_theme(fav_theme, |ui| {
                                                    ui.button(if t.favorite {
                                                        "取消收藏"
                                                    } else {
                                                        "收藏模板"
                                                    })
                                                    .icon(IconName::Star)
                                                    .icon_only()
                                                    .ghost()
                                                    .small()
                                                    .tooltip(if t.favorite {
                                                        "取消收藏"
                                                    } else {
                                                        "加入收藏"
                                                    })
                                                    .clicked()
                                                }) {
                                                    favorite_index = Some(index);
                                                }
                                            });
                                            ui.column().w(10);
                                            ui.row().items_center().gap(8).children(|ui| {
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
                "接口 通道 模型 协议 密钥 api 地址 供应商 默认 接口地址",
                IconName::Server,
            ),
            (
                "外观",
                "外观 主题 深色 语言 中文 界面 交互 偏好",
                IconName::Palette,
            ),
            (
                "数据",
                "数据 资料库 备份 恢复 sqlite 存储 路径 位置 导出",
                IconName::Database,
            ),
            ("关于", "关于 版本 框架 cpui 许可 版权 信息", IconName::Info),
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

        let mut close_requested = false;
        let mut add_interface = false;
        let mut remove_interface: Option<usize> = None;
        let mut default_interface: Option<String> = None;

        ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
            ui.row().w_fill().h_fill().gap(0).children(|ui| {
                ui.column()
                    .w(210)
                    .h_fill()
                    .gap(0)
                    .bg(SURFACE)
                    .children(|ui| {
                        if cfg!(target_os = "macos") {
                            ui.row()
                                .w_fill()
                                .h(44)
                                .pl(18)
                                .items_center()
                                .children(|ui| {
                                    draw_window_controls(
                                        ui,
                                        &mut close_requested,
                                        "关闭设置（Esc）",
                                    );
                                });
                            ui.row()
                                .w_fill()
                                .h(46)
                                .px(18)
                                .items_center()
                                .children(|ui| {
                                    settings_search_input(
                                        ui,
                                        &mut self.settings_query,
                                        control_theme,
                                    );
                                });
                        } else {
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
                        }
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
                        .children(|ui| {
                            ui.text("设置").text_size(15).text_color(SUBTEXT);
                            ui.icon(IconName::ChevronRight)
                                .size(14)
                                .text_color(SUBTEXT);
                            ui.text(self.settings_section.as_str())
                                .font_semibold()
                                .text_size(15)
                                .text_color(TEXT);
                            ui.spacer();
                            if !cfg!(target_os = "macos") {
                                draw_window_controls(
                                    ui,
                                    &mut close_requested,
                                    "关闭设置（Esc）",
                                );
                            }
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
                                let btn_theme = settings_button_theme(ui.theme());
                                let mut delete_theme = btn_theme;
                                delete_theme.secondary_foreground = Color::hex(0xF27D88);
                                let notice = self.settings_notice.clone();
                                let busy = self.connection_busy;
                                let channel_count = self.store.state.channels.len();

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
                                                let channel_choices = self
                                                    .store
                                                    .state
                                                    .channels
                                                    .iter()
                                                    .map(|channel| {
                                                        (channel.name.clone(), channel.name.clone())
                                                    })
                                                    .collect::<Vec<_>>();
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(12)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(4).children(|ui| {
                                                            ui.text("默认生图接口")
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text("文生图与图生图都会使用这里选择的接口")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT);
                                                        });
                                                        if ui.with_theme(control_theme, |ui| {
                                                            ui.select(
                                                                &mut self.channel,
                                                                &channel_choices,
                                                            )
                                                            .w(210)
                                                            .changed()
                                                        }) {
                                                            self.save();
                                                        }
                                                    });
                                            }
                                        });
                                });

                                ui.column().w_fill().gap(0).children(|ui| {
                                    settings_group_heading(ui, "新增接口");
                                    ui.column()
                                        .w_fill()
                                        .gap(0)
                                        .rounded(12)
                                        .bg(SURFACE)
                                        .children(|ui| {
                                            let protocol_choices = [
                                                ("openai_compatible".to_string(), "OpenAI 兼容"),
                                                ("gemini_native".to_string(), "Gemini 原生"),
                                            ];
                                            for (label, desc, field) in [
                                                ("接口名称", "用于在列表中识别该接口", 0u8),
                                                ("模型名称", "模型 ID，例如 gpt-image-1", 1),
                                                ("接口地址", "Base URL，例如 https://api.openai.com/v1", 2),
                                            ] {
                                                ui.row()
                                                    .w_fill()
                                                    .px(14)
                                                    .py(11)
                                                    .items_center()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        ui.column().w_fill().gap(4).children(|ui| {
                                                            ui.text(label)
                                                                .text_size(15)
                                                                .text_color(TEXT);
                                                            ui.text(desc)
                                                                .text_size(13)
                                                                .text_color(SUBTEXT);
                                                        });
                                                        ui.with_theme(control_theme, |ui| {
                                                            let input = match field {
                                                                0 => ui.text_input(&mut self.interface_name),
                                                                1 => ui.text_input(&mut self.interface_model),
                                                                _ => ui.text_input(&mut self.interface_url),
                                                            };
                                                            input.w(290);
                                                        });
                                                    });
                                                settings_divider(ui);
                                            }
                                            ui.row()
                                                .w_fill()
                                                .px(14)
                                                .py(11)
                                                .items_center()
                                                .gap(12)
                                                .children(|ui| {
                                                    ui.column().w_fill().gap(4).children(|ui| {
                                                        ui.text("接口协议")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text("OpenAI Images 兼容或 Gemini 原生协议")
                                                            .text_size(13)
                                                            .text_color(SUBTEXT);
                                                    });
                                                    ui.with_theme(control_theme, |ui| {
                                                        ui.select(
                                                            &mut self.interface_protocol,
                                                            &protocol_choices,
                                                        )
                                                        .w(210);
                                                    });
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
                                                        ui.text("凭据与保存")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        if let Some(note) = &notice {
                                                            ui.text(note.as_str())
                                                                .text_size(13)
                                                                .text_color(settings_notice_color(note));
                                                        } else {
                                                            ui.text("添加后请在对应接口卡片上设置 API Key")
                                                                .text_size(13)
                                                                .text_color(SUBTEXT);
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
                                            let is_default = self.channel == channel.name;
                                            let mut endpoint = channel.base_url.clone();
                                            let mut endpoint_changed = false;
                                            let mut open_key_dialog = false;
                                            let mut test_connection = false;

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
                                                                        channel.kind, channel.model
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
                                                        .items_center()
                                                        .gap(8)
                                                        .children(|ui| {
                                                            ui.text(if busy {
                                                                "正在测试连接…"
                                                            } else {
                                                                "密钥仅保存在系统凭据管理器中"
                                                            })
                                                            .text_size(13)
                                                            .text_color(if busy {
                                                                ACCENT
                                                            } else {
                                                                SUBTEXT
                                                            });
                                                            ui.spacer();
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
                                                self.key_value =
                                                    CredentialStore::get(&self.key_channel_id)
                                                        .unwrap_or_default();
                                                self.key_notice = None;
                                                self.show_key_dialog = true;
                                            }
                                            if test_connection && !self.connection_busy {
                                                self.start_connection_test(channel);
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
                                                    ui.column().w_fill().gap(4).children(|ui| {
                                                        ui.text("密钥安全")
                                                            .text_size(15)
                                                            .text_color(TEXT);
                                                        ui.text("API Key 只写入系统凭据管理器，不会进入 JSON、SQLite 或项目导出包。")
                                                            .text_size(13)
                                                            .text_color(SUBTEXT);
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
        self.flush_prompt_save(ui);
        if self.page != Page::Canvas {
            self.draw_topbar(ui);
        }
        ui.column()
            .w_fill()
            .h(Sizing::FILL)
            .children(|ui| match self.page {
                Page::Studio => self.draw_studio(ui),
                Page::Canvas => self.draw_canvas(ui),
                Page::History => self.draw_history(ui),
                Page::Prompts => self.draw_prompts(ui),
            });
        if self.show_settings
            && ui.key_pressed(Key::Escape)
            && !ui.is_dialog_open("template")
            && !ui.is_dialog_open("key")
            && !ui.is_dialog_open("prompt-editor")
        {
            self.show_settings = false;
        }
        if self.show_settings {
            let scrim = ui
                .overlay(Place::Fill)
                .bg(Color::hex(0x000000).alpha(0.5))
                .children(|ui| ui.custom_area(98, Sizing::FILL, Sizing::FILL).response());
            if scrim.clicked() {
                self.show_settings = false;
            }
            ui.overlay(Place::Center)
                .size(880, 620)
                .bg(BG)
                .border(1, Color::hex(0xFFFFFF).alpha(0.08))
                .rounded(12)
                .shadow_lg()
                .overflow_hidden()
                .children(|ui| self.draw_settings(ui));
        }
        if self.preview_item.is_some()
            && ui.key_pressed(Key::Escape)
            && !ui.is_dialog_open("template")
            && !ui.is_dialog_open("key")
            && !ui.is_dialog_open("prompt-editor")
        {
            self.preview_item = None;
        }
        if let Some((bitmap, caption)) = self.preview_item.clone() {
            let scrim = ui
                .overlay(Place::Fill)
                .bg(Color::hex(0x000000).alpha(0.78))
                .children(|ui| ui.custom_area(96, Sizing::FILL, Sizing::FILL).response());
            if scrim.clicked() {
                self.preview_item = None;
            }
            let (win_w, win_h) = ui.window_size();
            let max_w = (win_w - 180.0).max(360.0);
            let max_h = (win_h - 220.0).max(240.0);
            let (dw, dh) = fit_image_size(&bitmap, max_w, max_h);
            ui.overlay(Place::Center)
                .w(dw + 40.0)
                .h(dh + 104.0)
                .bg(SURFACE)
                .border(1, BORDER)
                .rounded(14)
                .shadow_lg()
                .children(|ui| {
                    ui.column().w_fill().h_fill().p(20).gap(12).children(|ui| {
                        ui.row().w_fill().items_center().gap(12).children(|ui| {
                            ui.column().w_fill().children(|ui| {
                                ui.text(&caption)
                                    .font_semibold()
                                    .text_size(14)
                                    .text_color(TEXT)
                                    .line_clamp(1)
                                    .w_fill();
                            });
                            let mut close_theme = ui.theme();
                            close_theme.foreground = SUBTEXT;
                            close_theme.muted = PANEL;
                            close_theme.radius = 6.0;
                            if ui.with_theme(close_theme, |ui| {
                                ui.button("关闭预览")
                                    .icon(IconName::Close)
                                    .icon_only()
                                    .ghost()
                                    .tooltip("关闭预览（Esc）")
                                    .clicked()
                            }) {
                                self.preview_item = None;
                            }
                        });
                        ui.row()
                            .w_fill()
                            .h(dh)
                            .justify_center()
                            .items_center()
                            .bg(Color::hex(0x0E0F12))
                            .rounded(8)
                            .children(|ui| {
                                ui.image(&bitmap).size(dw, dh);
                            });
                        ui.row().w_fill().justify_end().children(|ui| {
                            ui.text("Esc 或点击外部关闭 · 本地原图")
                                .text_size(12)
                                .text_color(SUBTEXT);
                        });
                    });
                });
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
    cpui::run(options, Workbench::new(app_data_dir()))
}

#[cfg(test)]
mod canvas_tests;
