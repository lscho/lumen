pub(crate) mod editor;
pub(crate) mod page;
pub(crate) mod picker;
pub(crate) mod widgets;

use std::time::Duration;
use std::time::Instant;
use uuid::Uuid;

use crate::app::Page;
use crate::app::config::AppState;
use crate::app::config::PromptTemplate;
use crate::app::state::Workbench;
use crate::app::window_spec::category_form_window_id;
use crate::app::window_spec::template_editor_window_id;
use crate::app::window_spec::template_picker_window_id;

pub(crate) const ALL_TEMPLATES_CATEGORY: &str = "全部模板";

pub(crate) fn normalize_prompt_categories(state: &mut AppState) {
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

impl Workbench {
    pub(crate) fn begin_template_editor(&mut self, index: Option<usize>) {
        self.begin_template_editor_from(index, cpui::Window::MAIN);
    }

    /// 从指定父窗口打开模板编辑器：父窗口保持打开并显示在下层，本窗口错层叠放在其父窗口上方。
    pub(crate) fn begin_template_editor_from(
        &mut self,
        index: Option<usize>,
        parent: cpui::Window,
    ) {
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

    pub(crate) fn use_template(&mut self, index: usize) {
        if let Some(template) = self.store.state.templates.get(index) {
            self.prompt = template.prompt.clone();
            self.save();
            self.page = Page::Studio;
        }
    }

    pub(crate) fn open_category_form(&mut self, edit: Option<&str>) {
        self.open_category_form_from(edit, cpui::Window::MAIN);
    }

    pub(crate) fn open_category_form_from(&mut self, edit: Option<&str>, parent: cpui::Window) {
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

    pub(crate) fn submit_category_form(&mut self) {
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

    pub(crate) fn add_prompt_category(&mut self, name: &str) -> Result<(), String> {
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

    pub(crate) fn rename_prompt_category(
        &mut self,
        old_name: &str,
        new_name: &str,
    ) -> Result<(), String> {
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

    pub(crate) fn delete_prompt_category(&mut self, name: &str) {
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

    pub(crate) fn save_template_editor(&mut self) -> bool {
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
}
