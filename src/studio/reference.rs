use std::fs;
use std::path::Path;
use std::path::PathBuf;
use uuid::Uuid;

use crate::app::state::Workbench;
use crate::storage::paths::load_bitmap_from_path;

pub(crate) fn character_len_at(text: &str, byte_index: usize) -> usize {
    text.get(byte_index..)
        .and_then(|suffix| suffix.chars().next())
        .map_or(0, char::len_utf8)
}

impl Workbench {
    pub(crate) fn set_reference_path(&mut self, source: PathBuf) -> Result<(), String> {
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

    pub(crate) fn set_reference_paths(&mut self, sources: &[PathBuf]) -> Result<(), String> {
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

    pub(crate) fn remove_reference(&mut self, index: usize) {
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

    pub(crate) fn prompt_mention_query(&self) -> Option<String> {
        let token_start = self
            .prompt
            .rfind(|character: char| character.is_whitespace())
            .map_or(0, |index| index + character_len_at(&self.prompt, index));
        let token = &self.prompt[token_start..];
        let query = token.strip_prefix('@')?;
        (!query.chars().any(char::is_whitespace)).then_some(query.to_string())
    }

    pub(crate) fn insert_reference_mention(&mut self, index: usize) {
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

    /// 把指定图片加入参考图列表并切换到图生图模式，便于在工作台继续微调。
    pub(crate) fn use_image_as_reference(&mut self, path: &Path) {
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
}
