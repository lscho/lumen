use cpui::Options;

use crate::app::state::Workbench;
use crate::projects::model::ProjectFormMode;

pub(crate) fn settings_window_id() -> cpui::Window {
    cpui::Window::named("lumen-settings")
}

pub(crate) fn redraw_window_id() -> cpui::Window {
    cpui::Window::named("lumen-redraw")
}

pub(crate) fn project_form_window_id() -> cpui::Window {
    cpui::Window::named("lumen-project-form")
}

pub(crate) fn template_editor_window_id() -> cpui::Window {
    cpui::Window::named("lumen-template-editor")
}

pub(crate) fn template_picker_window_id() -> cpui::Window {
    cpui::Window::named("lumen-template-picker")
}

pub(crate) fn category_form_window_id() -> cpui::Window {
    cpui::Window::named("lumen-category-form")
}

pub(crate) fn key_dialog_window_id() -> cpui::Window {
    cpui::Window::named("lumen-key-dialog")
}

pub(crate) fn interface_form_window_id() -> cpui::Window {
    cpui::Window::named("lumen-interface-form")
}

pub(crate) fn confirm_dialog_window_id() -> cpui::Window {
    cpui::Window::named("lumen-confirm-delete")
}

pub(crate) fn preview_window_id() -> cpui::Window {
    cpui::Window::named("lumen-image-preview")
}

pub(crate) fn canvas_ai_window_id() -> cpui::Window {
    cpui::Window::named("lumen-canvas-ai")
}

pub(crate) fn update_dialog_window_id() -> cpui::Window {
    cpui::Window::named("lumen-update")
}

pub(crate) fn secondary_window_ids() -> [cpui::Window; 12] {
    [
        settings_window_id(),
        redraw_window_id(),
        project_form_window_id(),
        template_editor_window_id(),
        template_picker_window_id(),
        category_form_window_id(),
        key_dialog_window_id(),
        interface_form_window_id(),
        confirm_dialog_window_id(),
        preview_window_id(),
        canvas_ai_window_id(),
        update_dialog_window_id(),
    ]
}

pub(crate) fn settings_window_options() -> Options {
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

impl Workbench {
    /// 弹窗的直接父窗口（唯一事实来源）：决定 .parent 归属、叠放位置、层级可见性与关闭级联。
    /// `None` 表示独立顶层窗口；`Some(Window::MAIN)` 表示主窗口下的从属弹窗；其余为多层叠放的子弹窗。
    pub(crate) fn dialog_parent(&self, id: cpui::Window) -> Option<cpui::Window> {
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
        } else if id == key_dialog_window_id() || id == interface_form_window_id() {
            Some(settings_window_id())
        } else {
            Some(cpui::Window::MAIN)
        }
    }

    pub(crate) fn window_should_be_open(&self, id: cpui::Window) -> bool {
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
        } else if id == interface_form_window_id() {
            self.show_interface_form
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

    pub(crate) fn window_options(&self, id: cpui::Window) -> Options {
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
        } else if id == interface_form_window_id() {
            Options::new(if self.editing_interface_id.is_some() {
                "编辑接口"
            } else {
                "添加接口"
            })
            .size(640, 680)
            .min_size(600, 540)
            .resizable(true)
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
                } else if id == interface_form_window_id() {
                    // 接口表单弹窗居中叠放在设置窗口上方，同时露出父窗口原生标题栏。
                    ((pw - 640.0).max(32.0) * 0.5, 36.0)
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
}
