use cpui::FileDialog;
use cpui::IconName;
use cpui::Key;
use cpui::Ui;
use std::path::Path;
use std::path::PathBuf;

use crate::app::state::Workbench;
use crate::projects::model::ProjectFormMode;
use crate::projects::model::format_project_date;
use crate::projects::model::is_safe_relative_asset;
use crate::projects::model::read_project_file;
use crate::theme::c;
use crate::theme::dialog_button_theme;
use crate::theme::dialog_input_theme;
use crate::theme::settings_button_theme;
use crate::util::fit_image_size;

impl Workbench {
    pub(crate) fn draw_projects(&mut self, ui: &mut Ui<'_>) {
        let mut btn_theme = settings_button_theme(ui.theme());
        btn_theme.radius = 8.0;
        btn_theme.control_height = 36.0;
        btn_theme.control_height_sm = 34.0;

        let entries = self.store.state.canvas_projects.clone();
        let mut project_cards = Vec::new();
        for entry in entries {
            let dir = PathBuf::from(&entry.dir);
            let manifest = read_project_file(&dir).ok();
            let name = manifest
                .as_ref()
                .map(|file| file.name.clone())
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| entry.name.clone());
            let updated_at = manifest
                .as_ref()
                .map(|file| file.updated_at.as_str())
                .filter(|value| !value.is_empty())
                .unwrap_or(entry.updated_at.as_str())
                .to_string();
            let cover = manifest
                .as_ref()
                .and_then(|file| {
                    file.scene
                        .nodes
                        .iter()
                        .filter(|node| !node.collapsed)
                        .chain(file.scene.nodes.iter())
                        .find_map(|node| {
                            let rel = file.assets.get(node.asset_index)?;
                            let path = if Path::new(rel).is_absolute() {
                                PathBuf::from(rel)
                            } else if is_safe_relative_asset(rel) {
                                dir.join(rel)
                            } else {
                                return None;
                            };
                            path.is_file().then_some(path)
                        })
                })
                .and_then(|path| self.project_cover_bitmap(&path));
            let available = manifest.is_some();
            project_cards.push((dir, name, updated_at, cover, available));
        }

        let mut open_create = false;
        let mut open_import = false;
        let mut open_dir: Option<PathBuf> = None;
        let mut notice_dismiss = false;

        ui.column()
            .w_fill()
            .h_fill()
            .gap(0)
            .bg(c().bg)
            .children(|ui| {
                ui.scroll()
                    .w_fill()
                    .h_fill()
                    .px(44)
                    .pt(32)
                    .pb(40)
                    .children(|ui| {
                        ui.column().w_fill().gap(0).children(|ui| {
                            ui.row().w_fill().items_center().gap(20).children(|ui| {
                                ui.column().w_fill().gap(8).children(|ui| {
                                    ui.text("WORKSPACE")
                                        .text_size(12)
                                        .font_semibold()
                                        .text_color(c().subtext);
                                    ui.text("项目")
                                        .font_semibold()
                                        .text_size(34)
                                        .text_color(c().text);
                                    ui.text(
                                        "管理你的画布项目与创作素材，每个项目独立保存在所选目录",
                                    )
                                    .text_size(14)
                                    .text_color(c().subtext);
                                });
                                ui.row().gap(10).items_center().children(|ui| {
                                    if ui.with_theme(btn_theme, |ui| {
                                        ui.button("导入项目")
                                            .icon(IconName::FolderOpen)
                                            .outline()
                                            .clicked()
                                    }) {
                                        open_import = true;
                                    }
                                    if ui.with_theme(btn_theme, |ui| {
                                        ui.button("新建项目")
                                            .icon(IconName::Plus)
                                            .primary()
                                            .clicked()
                                    }) {
                                        open_create = true;
                                    }
                                });
                            });
                            ui.column().w_fill().pt(24).pb(26).children(|ui| {
                                ui.column().w_fill().h(1).bg(c().divider);
                            });

                            if let Some(notice) = self.project_page_notice.clone() {
                                ui.row()
                                    .w_fill()
                                    .p(12)
                                    .mb(20)
                                    .rounded(10)
                                    .bg(c().panel)
                                    .border(1, c().border)
                                    .items_center()
                                    .gap(12)
                                    .children(|ui| {
                                        ui.icon(IconName::Info).size(16).text_color(c().warning);
                                        ui.text(&notice)
                                            .text_size(13)
                                            .text_color(c().text)
                                            .w_fill()
                                            .line_clamp(2);
                                        if ui.with_theme(btn_theme, |ui| {
                                            ui.button("知道了").ghost().small().clicked()
                                        }) {
                                            notice_dismiss = true;
                                        }
                                    });
                            }

                            ui.flow().w_fill().gap(24).children(|ui| {
                                // 首张卡片：新建项目
                                let (_, new_resp) = ui
                                    .column()
                                    .w(232)
                                    .p(10)
                                    .gap(0)
                                    .rounded(12)
                                    .bg(c().surface)
                                    .border(1, c().border)
                                    .children_with_response(|ui| {
                                        ui.column()
                                            .w_fill()
                                            .h(174)
                                            .rounded(8)
                                            .bg(c().panel)
                                            .border(1, c().subtext.alpha(0.45))
                                            .border_dashed()
                                            .items_center()
                                            .justify_center()
                                            .children(|ui| {
                                                ui.icon(IconName::Plus)
                                                    .size(30)
                                                    .text_color(c().subtext);
                                            });
                                        ui.column().w_fill().px(4).pt(12).pb(8).gap(6).children(
                                            |ui| {
                                                ui.text("新建项目")
                                                    .font_semibold()
                                                    .text_size(14)
                                                    .text_color(c().text);
                                                ui.text("从空白画布开始")
                                                    .text_size(12)
                                                    .text_color(c().subtext);
                                            },
                                        );
                                    });
                                if new_resp.hovered() {
                                    ui.set_cursor(cpui::CursorIcon::Pointer);
                                }
                                if new_resp.clicked() {
                                    open_create = true;
                                }

                                for (dir, name, updated_at, cover, available) in &project_cards {
                                    let subtitle = if *available {
                                        format!("更新于 {}", format_project_date(updated_at))
                                    } else {
                                        "项目目录不可用".to_string()
                                    };
                                    let (_, card_resp) = ui
                                        .column()
                                        .w(232)
                                        .p(10)
                                        .gap(0)
                                        .rounded(12)
                                        .bg(c().surface)
                                        .border(1, c().border)
                                        .children_with_response(|ui| {
                                            ui.column()
                                                .w_fill()
                                                .h(174)
                                                .rounded(8)
                                                .bg(c().image_well)
                                                .border(1, c().border)
                                                .items_center()
                                                .justify_center()
                                                .children(|ui| {
                                                    if let Some(bitmap) = cover {
                                                        let (dw, dh) =
                                                            fit_image_size(bitmap, 210.0, 172.0);
                                                        ui.image(bitmap)
                                                            .size(dw, dh)
                                                            .alt("项目封面");
                                                    } else {
                                                        ui.icon(IconName::Image)
                                                            .size(36)
                                                            .text_color(c().subtext.alpha(
                                                                if *available {
                                                                    0.55
                                                                } else {
                                                                    0.25
                                                                },
                                                            ));
                                                    }
                                                });
                                            ui.column()
                                                .w_fill()
                                                .px(4)
                                                .pt(12)
                                                .pb(8)
                                                .gap(6)
                                                .children(|ui| {
                                                    ui.text(name)
                                                        .font_semibold()
                                                        .text_size(14)
                                                        .text_color(if *available {
                                                            c().text
                                                        } else {
                                                            c().subtext
                                                        })
                                                        .line_clamp(1);
                                                    ui.text(&subtitle)
                                                        .text_size(12)
                                                        .text_color(c().subtext);
                                                });
                                        });
                                    if card_resp.hovered() {
                                        ui.set_cursor(cpui::CursorIcon::Pointer);
                                    }
                                    if card_resp.clicked() {
                                        open_dir = Some(dir.clone());
                                    }
                                }
                            });
                        });
                    });
            });

        if notice_dismiss {
            self.project_page_notice = None;
        }
        if open_create {
            self.open_project_form(ProjectFormMode::Create);
        }
        if open_import {
            self.open_project_form(ProjectFormMode::Import);
        }
        if let Some(dir) = open_dir {
            match self.import_or_open_canvas_project(&dir) {
                Ok(()) => {
                    self.project_page_notice = None;
                }
                Err(error) => {
                    self.project_page_notice = Some(error);
                }
            }
        }
    }

    pub(crate) fn draw_project_form_window(&mut self, ui: &mut Ui<'_>) {
        if !self.show_project_form {
            ui.close_window();
            return;
        }
        use cpui::FileDialogOutcome;
        match ui.file_dialog_outcome("project-form-folder") {
            Some(FileDialogOutcome::Chosen([path])) => {
                self.project_dir_input = path.to_string_lossy().into_owned();
                self.project_form_error = None;
            }
            Some(FileDialogOutcome::Unavailable) => {
                self.project_form_error =
                    Some("当前系统无法打开目录选择框，请直接在输入框中填写目录路径".into());
            }
            _ => {}
        }
        let create = self.project_form_mode == ProjectFormMode::Create;
        ui.set_title(if create {
            "新建项目"
        } else {
            "导入项目"
        });
        let can_submit = !self.project_dir_input.trim().is_empty()
            && (!create || !self.project_name_input.trim().is_empty());

        let input_theme = dialog_input_theme(ui.theme());
        let button_theme = dialog_button_theme(ui.theme());

        if ui.key_pressed(Key::Escape) {
            self.show_project_form = false;
            self.project_form_error = None;
            ui.close_window();
            return;
        }

        let mut close_requested = false;
        let mut pick_folder = false;
        let mut submit_requested = false;

        ui.column()
                .w_fill()
                .h_fill()
                .gap(0)
                .bg(c().surface)
                .children(|ui| {
                    ui.column().w_fill().h_fill().p(22).gap(14).children(|ui| {
                        if create {
                            ui.column().w_fill().gap(8).children(|ui| {
                                ui.text("项目名称").text_size(13).text_color(c().text);
                                ui.with_theme(input_theme, |ui| {
                                    ui.text_input(&mut self.project_name_input)
                                        .placeholder("请输入项目名称")
                                        .autofocus()
                                        .w_fill();
                                });
                            });
                        }
                        ui.column().w_fill().gap(8).children(|ui| {
                            ui.text(if create {
                                "保存目录（必须为空目录）"
                            } else {
                                "项目目录（需包含 project.json）"
                            })
                            .text_size(13)
                            .text_color(c().text);
                            ui.row().w_fill().gap(10).items_center().children(|ui| {
                                if ui.with_theme(input_theme, |ui| {
                                    ui.text_input(&mut self.project_dir_input)
                                        .placeholder(if create {
                                            "选择或输入一个空文件夹路径"
                                        } else {
                                            "选择或输入已有项目所在文件夹路径"
                                        })
                                        .w_fill()
                                        .submitted()
                                }) {
                                    submit_requested = true;
                                }
                                if ui.with_theme(button_theme, |ui| {
                                    ui.button("选择目录…")
                                        .icon(IconName::FolderOpen)
                                        .outline()
                                        .clicked()
                                }) {
                                    pick_folder = true;
                                }
                            });
                        });
                        ui.text(if create {
                            "项目信息保存在该目录的 project.json 中，后续生成的图片保存到 assets/ 子目录。"
                        } else {
                            "导入后无需移动文件，后续生成的图片与画布修改都会直接保存到该项目目录。"
                        })
                        .text_size(12)
                        .text_color(c().subtext)
                        .w_fill()
                        .line_clamp(2);
                        if let Some(error) = self.project_form_error.clone() {
                            ui.row()
                                .w_fill()
                                .p(10)
                                .rounded(8)
                                .bg(c().panel)
                                .border(1, c().warning.alpha(0.4))
                                .children(|ui| {
                                    ui.text(error)
                                        .text_size(12)
                                        .text_color(c().warning)
                                        .w_fill();
                                });
                        }
                    });
                    ui.column().w_fill().h(1).bg(c().divider);
                    ui.row()
                        .w_fill()
                        .h(64)
                        .px(22)
                        .items_center()
                        .justify_end()
                        .gap(10)
                        .bg(c().surface)
                        .children(|ui| {
                            if ui.with_theme(button_theme, |ui| {
                                ui.button("取消").outline().w(84).clicked()
                            }) {
                                close_requested = true;
                            }
                            if ui.with_theme(button_theme, |ui| {
                                ui.button(if create { "创建并打开" } else { "导入并打开" })
                                    .icon(IconName::Check)
                                    .primary()
                                    .w(132)
                                    .disabled(!can_submit)
                                    .clicked()
                            }) {
                                submit_requested = true;
                            }
                        });
                });

        if pick_folder {
            ui.show_file_dialog(
                "project-form-folder",
                FileDialog::open_folder().title(if create {
                    "选择空目录作为项目保存位置"
                } else {
                    "选择要导入的项目目录"
                }),
            );
        }
        if close_requested {
            self.show_project_form = false;
            self.project_form_error = None;
            ui.close_window();
            return;
        }
        if submit_requested && can_submit {
            let dir = PathBuf::from(self.project_dir_input.trim());
            let result = if create {
                let name = self.project_name_input.clone();
                self.create_canvas_project(&name, &dir)
            } else {
                self.import_or_open_canvas_project(&dir)
            };
            match result {
                Ok(()) => {
                    ui.close_window();
                }
                Err(error) => {
                    self.project_form_error = Some(error);
                }
            }
        }
    }
}
