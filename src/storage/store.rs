use chrono::Utc;
use std::fs;
use std::path::PathBuf;

use crate::app::config::AppState;
use crate::projects::model::normalize_canvas_projects;
use crate::prompts::normalize_prompt_categories;

pub(crate) struct Store {
    pub(crate) root: PathBuf,
    pub(crate) path: PathBuf,
    pub(crate) state: AppState,
}

impl Store {
    pub(crate) fn load(dir: PathBuf) -> Self {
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

    pub(crate) fn persist(&self) {
        if let Ok(json) = serde_json::to_vec_pretty(&self.state) {
            let tmp = self.path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(tmp, &self.path);
            }
        }
    }

    pub(crate) fn load_assets(&self) -> Vec<PathBuf> {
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

    pub(crate) fn backup_path(&self) -> PathBuf {
        self.root.join("backups")
    }

    pub(crate) fn backup_library(&self, database_path: &PathBuf) -> Result<PathBuf, String> {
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

    pub(crate) fn restore_latest_backup(
        &mut self,
        database_path: &PathBuf,
    ) -> Result<PathBuf, String> {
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

pub(crate) fn app_data_dir() -> PathBuf {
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
