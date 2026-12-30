use cpui::IconName;
use cpui::Key;
use cpui::Ui;

use crate::app::state::Workbench;
use crate::app::window_spec::category_form_window_id;
use crate::app::window_spec::template_editor_window_id;
use crate::theme::SETTINGS_DIVIDER;
use crate::theme::SURFACE;
use crate::theme::TEXT;
use crate::theme::WARNING_COLOR;
use crate::theme::dialog_button_theme;
use crate::theme::dialog_input_theme;

impl Workbench {
    pub(crate) fn draw_category_form_window(&mut self, ui: &mut Ui<'_>) {
        if !self.category_form_open {
            ui.close_window();
            return;
        }
        let editing = self.category_edit_target.is_some();
        ui.set_title(if editing {
            "编辑分类"
        } else {
            "添加分类"
        });
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(category_form_window_id());
            ui.close_window();
            return;
        }
        let can_submit = !self.category_input.trim().is_empty();
        let input_theme = dialog_input_theme(ui.theme());
        let button_theme = dialog_button_theme(ui.theme());
        let mut submit = false;
        let mut cancel = false;

        ui.column()
            .w_fill()
            .h_fill()
            .p(20)
            .gap(10)
            .bg(SURFACE)
            .children(|ui| {
                ui.text("分类名称").text_size(13).text_color(TEXT);
                ui.with_theme(input_theme, |ui| {
                    if ui
                        .text_input(&mut self.category_input)
                        .placeholder("输入分类名称")
                        .autofocus()
                        .w_fill()
                        .submitted()
                    {
                        submit = true;
                    }
                });
                if let Some(error) = self.category_error.clone() {
                    ui.text(error).text_size(12).text_color(WARNING_COLOR);
                }
                ui.spacer();
                ui.row().w_fill().justify_end().gap(10).children(|ui| {
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("取消").outline().w(84).clicked()
                    }) {
                        cancel = true;
                    }
                    if ui.with_theme(button_theme, |ui| {
                        ui.button(if editing { "保存" } else { "添加" })
                            .icon(IconName::Check)
                            .primary()
                            .w(96)
                            .disabled(!can_submit)
                            .clicked()
                    }) {
                        submit = true;
                    }
                });
            });

        if cancel {
            self.close_dialog_tree(category_form_window_id());
            ui.close_window();
            return;
        }
        if submit && can_submit {
            self.submit_category_form();
            if !self.category_form_open {
                self.close_dialog_tree(category_form_window_id());
                ui.close_window();
            }
        }
    }

    pub(crate) fn draw_template_editor_window(&mut self, ui: &mut Ui<'_>) {
        if !self.show_prompt_editor {
            ui.close_window();
            return;
        }
        let mut category_choices: Vec<(String, String)> = self
            .store
            .state
            .prompt_categories
            .iter()
            .map(|c| (c.clone(), c.clone()))
            .collect();
        if !category_choices
            .iter()
            .any(|(value, _)| value == &self.template_category)
            && !self.template_category.is_empty()
        {
            category_choices.push((
                self.template_category.clone(),
                self.template_category.clone(),
            ));
        }
        let editing = self.editing_template.is_some();
        ui.set_title(if editing {
            "编辑模板"
        } else {
            "新建模板"
        });
        let can_save =
            !self.template_name.trim().is_empty() && !self.template_prompt.trim().is_empty();

        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(template_editor_window_id());
            ui.close_window();
            return;
        }

        let input_theme = dialog_input_theme(ui.theme());
        let button_theme = dialog_button_theme(ui.theme());
        let mut close_requested = false;
        let mut save_requested = false;
        let mut open_category = false;

        ui.column()
            .w_fill()
            .h_fill()
            .gap(0)
            .bg(SURFACE)
            .children(|ui| {
                ui.column().w_fill().h_fill().p(22).gap(14).children(|ui| {
                    ui.column().w_fill().gap(8).children(|ui| {
                        ui.text("标题").text_size(13).text_color(TEXT);
                        ui.with_theme(input_theme, |ui| {
                            ui.text_input(&mut self.template_name)
                                .placeholder("请输入模板标题")
                                .autofocus()
                                .w_fill();
                        });
                    });
                    ui.column().w_fill().gap(8).children(|ui| {
                        ui.row().w_fill().items_center().children(|ui| {
                            ui.text("分类").text_size(13).text_color(TEXT);
                            ui.spacer();
                            if ui.with_theme(button_theme, |ui| {
                                ui.button("新建分类")
                                    .icon(IconName::Plus)
                                    .outline()
                                    .small()
                                    .clicked()
                            }) {
                                open_category = true;
                            }
                        });
                        ui.with_theme(input_theme, |ui| {
                            ui.select(&mut self.template_category, &category_choices)
                                .w_fill();
                        });
                    });
                    ui.column().w_fill().gap(8).children(|ui| {
                        ui.text("内容").text_size(13).text_color(TEXT);
                        ui.with_theme(input_theme, |ui| {
                            ui.textarea(&mut self.template_prompt)
                                .placeholder("请输入提示词内容")
                                .multiline(6)
                                .w_fill();
                        });
                    });
                });
                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                ui.row()
                    .w_fill()
                    .h(64)
                    .px(22)
                    .items_center()
                    .justify_end()
                    .gap(10)
                    .bg(SURFACE)
                    .children(|ui| {
                        if ui.with_theme(button_theme, |ui| {
                            ui.button("取消").outline().w(84).clicked()
                        }) {
                            close_requested = true;
                        }
                        if ui.with_theme(button_theme, |ui| {
                            ui.button("保存模板")
                                .icon(IconName::Check)
                                .primary()
                                .w(128)
                                .disabled(!can_save)
                                .clicked()
                        }) {
                            save_requested = true;
                        }
                    });
            });

        if open_category {
            self.open_category_form_from(None, template_editor_window_id());
        }
        if close_requested {
            self.close_dialog_tree(template_editor_window_id());
            ui.close_window();
            return;
        }
        if save_requested && self.save_template_editor() {
            self.close_dialog_tree(template_editor_window_id());
            ui.close_window();
        }
    }
}
