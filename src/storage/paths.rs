use cpui::Bitmap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use uuid::Uuid;

use crate::app::state::Workbench;

impl Workbench {
    pub(crate) fn current_assets_dir(&self) -> PathBuf {
        self.active_project
            .as_ref()
            .map(|project| project.dir.join("assets"))
            .unwrap_or_else(|| self.store.root.join("assets"))
    }

    pub(crate) fn text_to_image_storage_dir(&self) -> PathBuf {
        resolve_storage_dir(&self.store.state.text_to_image_dir)
    }

    pub(crate) fn image_to_image_storage_dir(&self) -> PathBuf {
        resolve_storage_dir(&self.store.state.image_to_image_dir)
    }

    pub(crate) fn layer_split_storage_dir(&self) -> PathBuf {
        resolve_layer_split_dir(&self.store.state.layer_split_dir)
    }

    pub(crate) fn sync_storage_dir_inputs(&mut self) {
        self.text_to_image_dir_input = self
            .text_to_image_storage_dir()
            .to_string_lossy()
            .into_owned();
        self.image_to_image_dir_input = self
            .image_to_image_storage_dir()
            .to_string_lossy()
            .into_owned();
        self.layer_split_dir_input = self
            .layer_split_storage_dir()
            .to_string_lossy()
            .into_owned();
    }

    /// 应用文生图（is_img2img=false）或图生图（is_img2img=true）的保存目录输入；空输入恢复默认下载目录。
    pub(crate) fn apply_storage_dir_input(&mut self, is_img2img: bool, raw: &str) {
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

    /// 应用智能分层保存目录输入；空输入恢复默认（系统下载目录下的 Lumen 智能分层）。
    pub(crate) fn apply_layer_split_dir_input(&mut self, raw: &str) {
        match prepare_layer_split_storage_dir(raw) {
            Ok(dir) => {
                let default_dir = default_layer_split_dir();
                let canonical_dir = dir.canonicalize().ok();
                let same_as_default = dir == default_dir
                    || (canonical_dir.is_some()
                        && canonical_dir == default_dir.canonicalize().ok());
                let configured = if same_as_default {
                    String::new()
                } else {
                    dir.to_string_lossy().into_owned()
                };
                self.store.state.layer_split_dir = configured;
                self.sync_storage_dir_inputs();
                self.settings_notice = Some(format!(
                    "已更新智能分层保存位置：{}",
                    self.layer_split_storage_dir().display()
                ));
                self.save();
            }
            Err(error) => {
                self.settings_notice = Some(error);
            }
        }
    }
}

/// 当前用户主目录（优先标准库 `std::env::home_dir`，回退 HOME 环境变量）。
pub(crate) fn user_home_dir() -> PathBuf {
    std::env::home_dir()
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 展开 `$HOME`、`${HOME}` 为指定主目录；仅当变量后是路径分隔符或字符串末尾时才替换，避免误伤 `$HOMEBREW` 之类名称。
pub(crate) fn expand_home_vars(value: &str, home: &Path) -> PathBuf {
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
pub(crate) fn parse_xdg_download_dir(config: &str, home: &Path) -> Option<PathBuf> {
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
pub(crate) fn windows_download_dir() -> Option<PathBuf> {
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
pub(crate) fn windows_download_dir() -> Option<PathBuf> {
    None
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn xdg_download_dir(home: &Path) -> Option<PathBuf> {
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
pub(crate) fn xdg_download_dir(_home: &Path) -> Option<PathBuf> {
    None
}

pub(crate) fn default_download_dir() -> PathBuf {
    default_download_dir_with_home(&user_home_dir())
}

/// 系统下载目录：Windows 走已知文件夹 API，Linux 走 XDG user-dirs，macOS 为 `~/Downloads`。
pub(crate) fn default_download_dir_with_home(home: &Path) -> PathBuf {
    windows_download_dir()
        .or_else(|| xdg_download_dir(home))
        .unwrap_or_else(|| home.join("Downloads"))
}

/// 展开用户输入路径中的首尾引号、`~`/`~/`/`~\` 和 `$HOME`，返回 PathBuf（空输入返回空 PathBuf）。
pub(crate) fn expand_user_path(input: &str) -> PathBuf {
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
pub(crate) fn resolve_storage_dir(configured: &str) -> PathBuf {
    let dir = expand_user_path(configured);
    if dir.as_os_str().is_empty() {
        default_download_dir()
    } else {
        dir
    }
}

/// 智能分层任务的默认保存目录：系统下载目录下独立的「Lumen 智能分层」文件夹。
pub(crate) fn default_layer_split_dir() -> PathBuf {
    default_download_dir().join("Lumen 智能分层")
}

/// 将配置值解析为智能分层任务保存目录；空配置回退到 [`default_layer_split_dir`]。
pub(crate) fn resolve_layer_split_dir(configured: &str) -> PathBuf {
    let dir = expand_user_path(configured);
    if dir.as_os_str().is_empty() {
        default_layer_split_dir()
    } else {
        dir
    }
}

/// 校验并准备存储目录：自动创建缺失目录、确认是文件夹并探测可写性，避免生成完大图才发现写不进去。
pub(crate) fn prepare_storage_dir(raw: &str) -> Result<PathBuf, String> {
    prepare_storage_dir_at(resolve_storage_dir(raw))
}

/// 校验并准备智能分层保存目录（规则同 [`prepare_storage_dir`]）。
pub(crate) fn prepare_layer_split_storage_dir(raw: &str) -> Result<PathBuf, String> {
    prepare_storage_dir_at(resolve_layer_split_dir(raw))
}

fn prepare_storage_dir_at(dir: PathBuf) -> Result<PathBuf, String> {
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

pub(crate) fn decode_bitmap(bytes: &[u8], mime_type: &str) -> Option<Bitmap> {
    if mime_type.contains("jpeg") {
        Bitmap::from_jpeg(bytes).ok()
    } else if mime_type.contains("webp") {
        Bitmap::from_webp(bytes).ok()
    } else {
        Bitmap::from_png(bytes).ok()
    }
}

pub(crate) fn load_bitmap_from_path(path: &Path) -> Option<Bitmap> {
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
