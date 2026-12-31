use cpui::App;
use cpui::Options;
use cpui::Shortcut;
use cpui::Ui;

use crate::app::state::Workbench;
use crate::app::window_spec::canvas_ai_window_id;
use crate::app::window_spec::category_form_window_id;
use crate::app::window_spec::confirm_dialog_window_id;
use crate::app::window_spec::interface_form_window_id;
use crate::app::window_spec::key_dialog_window_id;
use crate::app::window_spec::preview_window_id;
use crate::app::window_spec::project_form_window_id;
use crate::app::window_spec::redraw_window_id;
use crate::app::window_spec::secondary_window_ids;
use crate::app::window_spec::settings_window_id;
use crate::app::window_spec::template_editor_window_id;
use crate::app::window_spec::template_picker_window_id;
use crate::app::window_spec::update_dialog_window_id;

pub(crate) type WindowGeometryEntry = (cpui::Window, (f32, f32), (f32, f32));

impl Workbench {
    pub(crate) fn reset_dialog_state(&mut self, id: cpui::Window) {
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
        } else if id == interface_form_window_id() {
            self.show_interface_form = false;
            self.editing_interface_id = None;
            self.interface_form_notice = None;
            self.interface_key.clear();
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
    pub(crate) fn close_dialog_tree(&mut self, id: cpui::Window) {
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

    pub(crate) fn record_window_geometry(&mut self, ui: &Ui<'_>) {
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

    pub(crate) fn close_all_dialog_states(&mut self) {
        self.show_settings = false;
        self.show_key_dialog = false;
        self.show_interface_form = false;
        self.editing_interface_id = None;
        self.interface_form_notice = None;
        self.interface_key.clear();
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

    pub(crate) fn reconcile_windows(
        &mut self,
        open_windows: &[cpui::Window],
    ) -> WindowReconcilePlan {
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

    pub(crate) fn draw_secondary_window_for(&mut self, id: cpui::Window, ui: &mut Ui<'_>) {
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
        } else if id == interface_form_window_id() {
            self.draw_interface_form_window(ui);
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
    pub(crate) fn sync_windows(&mut self, ui: &mut Ui<'_>) {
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
}

#[derive(Default)]
pub(crate) struct WindowReconcilePlan {
    pub(crate) open: Vec<(cpui::Window, Options)>,
    pub(crate) close: Vec<cpui::Window>,
    pub(crate) quit: bool,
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
        // 每帧同步外观（同值时 CPUI 内部早退，不会重启过渡）并让视图调色板跟随当前主题深浅。
        ui.set_appearance(self.appearance_option());
        crate::theme::set_dark(ui.theme().is_dark());
        if ui.window() != cpui::Window::MAIN {
            let id = ui.window();
            self.draw_secondary_window_for(id, ui);
        } else {
            self.draw_main_window(ui);
        }
        self.sync_windows(ui);
    }
}
