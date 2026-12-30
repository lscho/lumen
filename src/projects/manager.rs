use chrono::Utc;
use cpui::Bitmap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use uuid::Uuid;

use crate::app::Page;
use crate::app::state::Workbench;
use crate::app::window_spec::project_form_window_id;
use crate::canvas::CanvasScene;
use crate::projects::model::ActiveCanvasProject;
use crate::projects::model::CanvasProjectEntry;
use crate::projects::model::CanvasProjectFile;
use crate::projects::model::PROJECT_FORMAT;
use crate::projects::model::ProjectExport;
use crate::projects::model::ProjectFormMode;
use crate::projects::model::directory_is_empty;
use crate::projects::model::empty_canvas_scene;
use crate::projects::model::is_safe_relative_asset;
use crate::projects::model::read_project_file;
use crate::projects::model::write_project_file;
use crate::storage::paths::load_bitmap_from_path;

impl Workbench {
    pub(crate) fn open_project_form(&mut self, mode: ProjectFormMode) {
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

    pub(crate) fn register_canvas_project(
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

    pub(crate) fn create_canvas_project(&mut self, name: &str, dir: &Path) -> Result<(), String> {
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

    pub(crate) fn import_or_open_canvas_project(&mut self, dir: &Path) -> Result<(), String> {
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

    pub(crate) fn activate_loaded_project(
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

    pub(crate) fn persist_active_project(&mut self) {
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

    pub(crate) fn project_cover_bitmap(&mut self, path: &Path) -> Option<Bitmap> {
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

    pub(crate) fn export_project(&mut self) {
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
}
