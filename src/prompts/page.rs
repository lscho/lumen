use cpui::IconName;
use cpui::Ui;

use crate::app::config::PromptTemplate;
use crate::app::delete::DeleteTarget;
use crate::app::state::Workbench;
use crate::prompts::ALL_TEMPLATES_CATEGORY;
use crate::prompts::widgets::prompt_category_row;
use crate::theme::c;
use crate::theme::settings_button_theme;
use crate::theme::settings_control_theme;

impl Workbench {
    pub(crate) fn draw_prompts(&mut self, ui: &mut Ui<'_>) {
        let mut category = self.prompt_category.clone();
        if category != ALL_TEMPLATES_CATEGORY
            && !self.store.state.prompt_categories.contains(&category)
        {
            category = ALL_TEMPLATES_CATEGORY.into();
        }
        let mut btn_theme = settings_button_theme(ui.theme());
        btn_theme.radius = 8.0;
        btn_theme.control_height = 34.0;
        btn_theme.control_height_sm = 32.0;
        let mut control_theme = settings_control_theme(ui.theme());
        control_theme.radius = 8.0;
        control_theme.border = c().border;
        control_theme.surface = c().panel;

        let total_count = self.store.state.templates.len();
        let sidebar_categories = self.store.state.prompt_categories.clone();

        ui.column()
            .w_fill()
            .h_fill()
            .gap(0)
            .bg(c().bg)
            .children(|ui| {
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
                                .text_color(c().text);
                            ui.text("标题 · 分类 · 内容，一键复用到工作台")
                                .text_size(13)
                                .text_color(c().subtext);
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
                ui.column().w_fill().h(1).bg(c().divider);

                ui.row().w_fill().h_fill().gap(0).children(|ui| {
                    let mut open_add = false;
                    let mut select_category: Option<String> = None;
                    let mut edit_category: Option<String> = None;
                    let mut delete_category: Option<String> = None;

                    ui.column()
                        .w(252)
                        .h_fill()
                        .px(12)
                        .pt(18)
                        .pb(16)
                        .gap(8)
                        .bg(c().surface)
                        .children(|ui| {
                            ui.row()
                                .w_fill()
                                .h(28)
                                .pb(6)
                                .justify_center()
                                .items_center()
                                .children(|ui| {
                                    ui.text("分类")
                                        .text_size(17)
                                        .font_semibold()
                                        .text_color(c().text);
                                });

                            ui.scroll().w_fill().h_fill().gap(0).children(|ui| {
                                if prompt_category_row(
                                    ui,
                                    IconName::Layers,
                                    ALL_TEMPLATES_CATEGORY,
                                    category == ALL_TEMPLATES_CATEGORY,
                                    Some(total_count),
                                    false,
                                )
                                .0
                                {
                                    select_category = Some(ALL_TEMPLATES_CATEGORY.into());
                                }
                                ui.row().w_fill().px(6).py(5).children(|ui| {
                                    ui.column().w_fill().h(1).bg(c().subtext.alpha(0.14));
                                });
                                for cat in &sidebar_categories {
                                    let count = self
                                        .store
                                        .state
                                        .templates
                                        .iter()
                                        .filter(|t| &t.category == cat)
                                        .count();
                                    let (clicked, edit, delete) = prompt_category_row(
                                        ui,
                                        IconName::Folder,
                                        cat,
                                        category == *cat,
                                        Some(count),
                                        true,
                                    );
                                    if clicked {
                                        select_category = Some(cat.clone());
                                    }
                                    if edit {
                                        edit_category = Some(cat.clone());
                                    }
                                    if delete {
                                        delete_category = Some(cat.clone());
                                    }
                                    ui.row().w_fill().px(6).py(5).children(|ui| {
                                        ui.column().w_fill().h(1).bg(c().subtext.alpha(0.14));
                                    });
                                }
                            });

                            let box_border = c().subtext.alpha(0.45);
                            let box_fg = c().subtext;
                            let (_, add_resp) = ui
                                .row()
                                .w_fill()
                                .h(42)
                                .mt(4)
                                .justify_center()
                                .items_center()
                                .gap(6)
                                .rounded(8)
                                .border(1, box_border)
                                .border_dashed()
                                .children_with_response(|ui| {
                                    ui.icon(IconName::Plus).size(15).text_color(box_fg);
                                    ui.text("添加分类").text_size(13).text_color(box_fg);
                                });
                            if add_resp.hovered() {
                                ui.set_cursor(cpui::CursorIcon::Pointer);
                            }
                            if add_resp.clicked() {
                                open_add = true;
                            }
                        });

                    if open_add {
                        self.open_category_form(None);
                    }
                    if let Some(target) = edit_category {
                        self.open_category_form(Some(&target));
                    }
                    if let Some(target) = delete_category {
                        self.request_delete(DeleteTarget::Category(target));
                    }
                    if let Some(selected) = select_category {
                        category = selected;
                    }
                    if category != ALL_TEMPLATES_CATEGORY
                        && !self.store.state.prompt_categories.contains(&category)
                    {
                        category = ALL_TEMPLATES_CATEGORY.into();
                    }
                    if category != self.prompt_category {
                        self.prompt_category = category.clone();
                    }

                    ui.column().w_fill().h_fill().gap(0).children(|ui| {
                        ui.row()
                            .w_fill()
                            .h(62)
                            .px(28)
                            .items_center()
                            .gap(16)
                            .children(|ui| {
                                ui.text(&category)
                                    .font_semibold()
                                    .text_size(16)
                                    .text_color(c().text);
                                ui.spacer();
                                ui.with_theme(control_theme, |ui| {
                                    ui.text_input(&mut self.prompt_search)
                                        .placeholder("搜索标题或内容…")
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
                                        if category != ALL_TEMPLATES_CATEGORY
                                            && t.category != category
                                        {
                                            return false;
                                        }
                                        query.is_empty()
                                            || t.name.to_lowercase().contains(query.as_str())
                                            || t.prompt.to_lowercase().contains(query.as_str())
                                    })
                                    .collect();

                                if templates.is_empty() {
                                    ui.column()
                                        .w_fill()
                                        .py(56)
                                        .gap(10)
                                        .rounded(12)
                                        .bg(c().surface)
                                        .items_center()
                                        .children(|ui| {
                                            ui.icon(if query.is_empty() {
                                                IconName::Bookmark
                                            } else {
                                                IconName::Search
                                            })
                                            .size(28)
                                            .text_color(c().subtext);
                                            ui.text(if query.is_empty() {
                                                "当前分类还没有模板"
                                            } else {
                                                "没有找到匹配的模板"
                                            })
                                            .font_semibold()
                                            .text_size(16)
                                            .text_color(c().text);
                                            ui.text("可以新建一个模板，或换个分类与关键词试试")
                                                .text_size(13)
                                                .text_color(c().subtext);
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
                                let mut delete_template_id: Option<String> = None;
                                for (index, t) in templates {
                                    ui.column()
                                        .w_fill()
                                        .gap(10)
                                        .p(18)
                                        .rounded(12)
                                        .bg(c().surface)
                                        .border(1, c().border)
                                        .children(|ui| {
                                            ui.row().w_fill().items_center().gap(10).children(
                                                |ui| {
                                                    ui.text(&t.name)
                                                        .font_semibold()
                                                        .text_size(16)
                                                        .text_color(c().text);
                                                    ui.row()
                                                        .px(8)
                                                        .py(2)
                                                        .rounded(6)
                                                        .bg(c().accent_dark)
                                                        .children(|ui| {
                                                            ui.text(&t.category)
                                                                .text_size(12)
                                                                .text_color(c().accent);
                                                        });
                                                },
                                            );
                                            ui.text(&t.prompt)
                                                .text_size(14)
                                                .text_color(c().subtext)
                                                .line_clamp(4);
                                            ui.row()
                                                .w_fill()
                                                .justify_end()
                                                .items_center()
                                                .gap(8)
                                                .children(|ui| {
                                                    let mut del_theme = btn_theme;
                                                    del_theme.foreground = c().subtext;
                                                    del_theme.muted = c().muted;
                                                    if ui.with_theme(del_theme, |ui| {
                                                        ui.button("删除模板")
                                                            .icon(IconName::Trash)
                                                            .icon_only()
                                                            .ghost()
                                                            .small()
                                                            .tooltip("删除模板")
                                                            .clicked()
                                                    }) {
                                                        delete_template_id = Some(t.id.clone());
                                                    }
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
                                }

                                if let Some(index) = edit_index {
                                    self.begin_template_editor(Some(index));
                                }
                                if let Some(index) = use_index {
                                    self.use_template(index);
                                }
                                if let Some(id) = delete_template_id {
                                    self.request_delete(DeleteTarget::Template(id));
                                }
                            });
                    });
                });
                if category != self.prompt_category {
                    self.prompt_category = category;
                }
            });
    }
}
