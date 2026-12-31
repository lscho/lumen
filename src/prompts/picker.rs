use cpui::IconName;
use cpui::Key;
use cpui::Ui;
use std::time::Duration;
use std::time::Instant;

use crate::app::config::PromptTemplate;
use crate::app::state::Workbench;
use crate::app::window_spec::template_picker_window_id;
use crate::prompts::ALL_TEMPLATES_CATEGORY;
use crate::prompts::widgets::prompt_category_row;
use crate::theme::c;
use crate::theme::settings_button_theme;

impl Workbench {
    pub(crate) fn draw_template_picker_window(&mut self, ui: &mut Ui<'_>) {
        ui.set_title("选择提示词模板");
        if !self.show_template {
            ui.close_window();
            return;
        }
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(template_picker_window_id());
            ui.close_window();
            return;
        }
        if self.picker_category != ALL_TEMPLATES_CATEGORY
            && !self
                .store
                .state
                .prompt_categories
                .contains(&self.picker_category)
        {
            self.picker_category = ALL_TEMPLATES_CATEGORY.into();
        }
        let now = Instant::now();
        let highlight_id = match self.picker_highlight_until {
            Some(until) if until > now => self.picker_highlight_id.clone(),
            _ => None,
        };
        if self.picker_highlight_until.is_some() && highlight_id.is_none() {
            self.picker_highlight_id = None;
            self.picker_highlight_until = None;
        }
        let footer_h = 52.0;

        let categories = self.store.state.prompt_categories.clone();
        let picker_category = self.picker_category.clone();
        let filtered: Vec<(usize, PromptTemplate)> = self
            .store
            .state
            .templates
            .iter()
            .cloned()
            .enumerate()
            .filter(|(_, t)| {
                picker_category == ALL_TEMPLATES_CATEGORY || t.category == picker_category
            })
            .collect();
        let picker_count = filtered.len();
        let mut btn_theme = settings_button_theme(ui.theme());
        btn_theme.radius = 8.0;
        btn_theme.control_height = 32.0;
        btn_theme.control_height_sm = 30.0;

        let mut select_category: Option<String> = None;
        let mut apply_index: Option<usize> = None;
        let mut create_new = false;

        ui.column()
            .w_fill()
            .h_fill()
            .gap(0)
            .bg(c().bg)
            .children(|ui| {
                ui.row().w_fill().h_fill().gap(0).children(|ui| {
                    ui.column()
                        .w(220)
                        .h_fill()
                        .px(10)
                        .py(12)
                        .bg(c().surface)
                        .children(|ui| {
                            ui.scroll().w_fill().h_fill().gap(2).children(|ui| {
                                if prompt_category_row(
                                    ui,
                                    IconName::Layers,
                                    ALL_TEMPLATES_CATEGORY,
                                    picker_category == ALL_TEMPLATES_CATEGORY,
                                    Some(self.store.state.templates.len()),
                                    false,
                                )
                                .0
                                {
                                    select_category = Some(ALL_TEMPLATES_CATEGORY.into());
                                }
                                for cat in &categories {
                                    let count = self
                                        .store
                                        .state
                                        .templates
                                        .iter()
                                        .filter(|t| &t.category == cat)
                                        .count();
                                    if prompt_category_row(
                                        ui,
                                        IconName::Folder,
                                        cat,
                                        picker_category == *cat,
                                        Some(count),
                                        false,
                                    )
                                    .0
                                    {
                                        select_category = Some(cat.clone());
                                    }
                                }
                            });
                        });
                    ui.column().w(1).h_fill().bg(c().divider);
                    ui.column()
                        .w_fill()
                        .h_fill()
                        .gap(0)
                        .bg(c().bg)
                        .children(|ui| {
                            ui.row()
                                .w_fill()
                                .h(48)
                                .px(18)
                                .items_center()
                                .gap(10)
                                .children(|ui| {
                                    ui.text(&picker_category)
                                        .font_semibold()
                                        .text_size(14)
                                        .text_color(c().text);
                                    ui.text(format!("共 {picker_count} 条"))
                                        .text_size(12)
                                        .text_color(c().subtext);
                                    ui.spacer();
                                    if ui.with_theme(btn_theme, |ui| {
                                        ui.button("新建模板")
                                            .icon(IconName::Plus)
                                            .outline()
                                            .small()
                                            .clicked()
                                    }) {
                                        create_new = true;
                                    }
                                });
                            ui.column().w_fill().h(1).bg(c().divider);
                            ui.scroll()
                                .w_fill()
                                .h_fill()
                                .px(18)
                                .py(14)
                                .gap(10)
                                .children(|ui| {
                                    if filtered.is_empty() {
                                        ui.column()
                                            .w_fill()
                                            .py(56)
                                            .gap(10)
                                            .rounded(12)
                                            .bg(c().surface)
                                            .items_center()
                                            .children(|ui| {
                                                ui.icon(IconName::Bookmark)
                                                    .size(26)
                                                    .text_color(c().subtext);
                                                ui.text("该分类暂无提示词模板")
                                                    .font_semibold()
                                                    .text_size(14)
                                                    .text_color(c().text);
                                                ui.text("可以新建一个模板，或切换左侧其他分类")
                                                    .text_size(12)
                                                    .text_color(c().subtext);
                                                ui.column().pt(6).children(|ui| {
                                                    if ui.with_theme(btn_theme, |ui| {
                                                        ui.button("新建模板")
                                                            .icon(IconName::Plus)
                                                            .primary()
                                                            .small()
                                                            .clicked()
                                                    }) {
                                                        create_new = true;
                                                    }
                                                });
                                            });
                                    }
                                    for (index, t) in &filtered {
                                        let highlighted =
                                            highlight_id.as_deref() == Some(t.id.as_str());
                                        let mut use_clicked = false;
                                        let (_, card_response) = ui
                                            .row()
                                            .w_fill()
                                            .p(14)
                                            .gap(14)
                                            .rounded(10)
                                            .bg(if highlighted {
                                                c().picker_selected_bg
                                            } else {
                                                c().surface
                                            })
                                            .border(
                                                1,
                                                if highlighted { c().accent } else { c().border },
                                            )
                                            .items_center()
                                            .children_with_response(|ui| {
                                                ui.column().w_fill().gap(6).children(|ui| {
                                                    ui.row()
                                                        .w_fill()
                                                        .items_center()
                                                        .gap(8)
                                                        .children(|ui| {
                                                            ui.text(&t.name)
                                                                .font_semibold()
                                                                .text_size(14)
                                                                .text_color(c().text)
                                                                .line_clamp(1);
                                                            ui.row()
                                                                .px(7)
                                                                .py(2)
                                                                .rounded(5)
                                                                .bg(c().accent_dark)
                                                                .children(|ui| {
                                                                    ui.text(&t.category)
                                                                        .text_size(11)
                                                                        .text_color(c().accent);
                                                                });
                                                        });
                                                    ui.text(&t.prompt)
                                                        .text_size(13)
                                                        .text_color(c().subtext)
                                                        .line_clamp(3);
                                                });
                                                if ui.with_theme(btn_theme, |ui| {
                                                    ui.button("使用").primary().small().clicked()
                                                }) {
                                                    use_clicked = true;
                                                }
                                            });
                                        if card_response.hovered() {
                                            ui.set_cursor(cpui::CursorIcon::Pointer);
                                        }
                                        if use_clicked || card_response.clicked() {
                                            apply_index = Some(*index);
                                        }
                                    }
                                });
                        });
                });

                ui.column().w_fill().h(1).bg(c().divider);
                ui.row()
                    .w_fill()
                    .h(footer_h)
                    .px(22)
                    .items_center()
                    .bg(c().surface)
                    .children(|ui| {
                        ui.text("点击右侧模板填入提示词输入框 · Esc 关闭窗口")
                            .text_size(12)
                            .text_color(c().subtext);
                    });
            });

        if highlight_id.is_some() {
            ui.request_repaint_after(Duration::from_millis(250));
        }
        if let Some(category) = select_category {
            self.picker_category = category;
        }
        if create_new {
            // 多弹窗共存：保留「选择提示词模板」窗口在底层显示，只把「新建模板」窗口叠放到它上方。
            self.begin_template_editor_from(None, template_picker_window_id());
        } else if let Some(index) = apply_index
            && let Some(template) = self.store.state.templates.get(index)
        {
            self.prompt = template.prompt.clone();
            self.save();
            self.close_dialog_tree(template_picker_window_id());
            ui.close_window();
        }
    }
}
