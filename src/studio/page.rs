use cpui::IconName;
use cpui::Sizing;
use cpui::Ui;

use crate::app::state::Workbench;
use crate::app::window_spec::preview_window_id;
use crate::studio::ratio::size_display_text;
use crate::studio::widgets::StudioCardSpec;
use crate::studio::widgets::draw_studio_card;
use crate::studio::widgets::studio_flow_image_size;
use crate::theme::ACCENT;
use crate::theme::ACCENT_DARK;
use crate::theme::BORDER;
use crate::theme::GREEN;
use crate::theme::PANEL;
use crate::theme::SETTINGS_DIVIDER;
use crate::theme::SUBTEXT;
use crate::theme::SURFACE;
use crate::theme::TEXT;
use crate::theme::WARNING_COLOR;
use crate::theme::page_button_theme;
use crate::util::fit_image_size;
use crate::util::short_label;

impl Workbench {
    pub(crate) fn draw_studio(&mut self, ui: &mut Ui<'_>) {
        let btn_theme = page_button_theme(ui.theme());
        let mut compare_theme = btn_theme;
        compare_theme.secondary = ACCENT_DARK;
        compare_theme.secondary_foreground = ACCENT;

        let paths = self.studio_paths.clone();
        let bitmaps = self.studio_bitmaps.clone();
        let has_results = !bitmaps.is_empty() && !paths.is_empty();
        let count = bitmaps.len().min(paths.len());
        let selected_idx = self.selected.min(count.saturating_sub(1));
        let mode_label = if self.generation_mode == 0 {
            "文生图"
        } else {
            "图生图"
        };
        let batch_title = if has_results {
            let title_base = short_label(self.prompt.trim(), 26);
            if title_base.is_empty() {
                "未命名批次".to_string()
            } else {
                title_base
            }
        } else {
            "还没有生成结果".to_string()
        };
        let subtitle = if has_results {
            format!(
                "{} · {} · {} · 共 {} 张",
                self.model,
                mode_label,
                size_display_text(&self.size),
                count
            )
        } else {
            "在左侧输入提示词并点击生成，结果会自动保存在这里".to_string()
        };
        let busy = self.generation_busy;
        let compare_mode = self.studio_compare;
        let status_note = self.generation_status.clone();
        let model_name = self.model.clone();
        let size_label = size_display_text(&self.size);

        let mut choose_idx: Option<usize> = None;
        let mut preview_idx: Option<usize> = None;
        let mut ref_idx: Option<usize> = None;
        let mut compare_toggled = false;
        let mut add_selected_to_canvas = false;
        let mut add_all_to_canvas = false;

        ui.row().w_fill().h_fill().gap(0).children(|ui| {
            self.draw_parameter_panel(ui);
            ui.column().w_fill().h_fill().gap(0).children(|ui| {
                ui.column()
                    .w_fill()
                    .px(24)
                    .pt(20)
                    .pb(14)
                    .gap(12)
                    .children(|ui| {
                        ui.row().w_fill().items_center().gap(12).children(|ui| {
                            ui.column().w_fill().gap(4).children(|ui| {
                                ui.text(&batch_title)
                                    .font_semibold()
                                    .text_size(21)
                                    .text_color(TEXT)
                                    .line_clamp(1)
                                    .w_fill();
                                ui.text(&subtitle)
                                    .text_size(12)
                                    .text_color(SUBTEXT)
                                    .line_clamp(1)
                                    .w_fill();
                            });
                            if has_results {
                                if ui.with_theme(btn_theme, |ui| {
                                    ui.button("查看原图")
                                        .icon(IconName::Eye)
                                        .variant(cpui::ButtonVariant::Secondary)
                                        .small()
                                        .clicked()
                                }) {
                                    preview_idx = Some(selected_idx);
                                }
                                let label = if compare_mode {
                                    "返回网格"
                                } else {
                                    "四图对比"
                                };
                                let clicked = ui.with_theme(
                                    if compare_mode {
                                        compare_theme
                                    } else {
                                        btn_theme
                                    },
                                    |ui| {
                                        ui.button(label)
                                            .icon(IconName::Table)
                                            .variant(cpui::ButtonVariant::Secondary)
                                            .small()
                                            .clicked()
                                    },
                                );
                                if clicked {
                                    compare_toggled = true;
                                }
                            }
                        });

                        if busy || status_note.is_some() {
                            let (text, color) = match status_note {
                                Some(note) => {
                                    let c = if busy {
                                        ACCENT
                                    } else if note.contains("失败") || note.contains("没有返回")
                                    {
                                        WARNING_COLOR
                                    } else {
                                        GREEN
                                    };
                                    (note, c)
                                }
                                None => ("正在生成中…".to_string(), ACCENT),
                            };
                            ui.row()
                                .w_fill()
                                .px(12)
                                .py(8)
                                .rounded(8)
                                .bg(PANEL)
                                .border(1, color.alpha(0.35))
                                .items_center()
                                .children(|ui| {
                                    ui.text(text).text_size(12).text_color(color).line_clamp(1);
                                });
                        }
                    });

                let max_cols = count.clamp(1, 4);
                let win_w = ui.window_size().0;
                let flow_content_w = (win_w - 360.0 - 48.0 - 20.0).max(240.0);
                let flow_img_max_w = (flow_content_w - 28.0).max(160.0);
                let col_w =
                    (flow_content_w - (max_cols.saturating_sub(1)) as f32 * 14.0) / max_cols as f32;
                let img_box_w = (col_w - 22.0).max(120.0);

                if has_results {
                    if compare_mode {
                        let img_h: f32 = 210.0;
                        ui.scroll().w_fill().h_fill().px(24).pb(16).children(|ui| {
                            ui.grid_cols(max_cols as u32)
                                .w_fill()
                                .gap(14)
                                .children(|ui| {
                                    for (idx, image) in bitmaps.iter().take(count).enumerate() {
                                        let tag = if idx < 10 {
                                            ((b'A' + idx as u8) as char).to_string()
                                        } else {
                                            (idx + 1).to_string()
                                        };
                                        let (dw, dh) = fit_image_size(image, img_box_w, img_h);
                                        let action = draw_studio_card(
                                            ui,
                                            image,
                                            StudioCardSpec {
                                                tag,
                                                selected: idx == selected_idx,
                                                image_w: dw,
                                                image_h: dh,
                                                card_width: Sizing::FILL,
                                                btn_theme,
                                            },
                                        );
                                        if action.preview {
                                            preview_idx = Some(idx);
                                        }
                                        if action.reference {
                                            ref_idx = Some(idx);
                                        }
                                        if action.clicked {
                                            choose_idx = Some(idx);
                                        }
                                    }
                                });
                        });
                    } else {
                        ui.scroll().w_fill().h_fill().px(24).pb(16).children(|ui| {
                            ui.flow()
                                .w_fill()
                                .items_start()
                                .gap_x(14)
                                .gap_y(16)
                                .children(|ui| {
                                    for (idx, image) in bitmaps.iter().take(count).enumerate() {
                                        let tag = if idx < 10 {
                                            ((b'A' + idx as u8) as char).to_string()
                                        } else {
                                            (idx + 1).to_string()
                                        };
                                        let (dw, dh) =
                                            studio_flow_image_size(image, 260.0, flow_img_max_w);
                                        let action = draw_studio_card(
                                            ui,
                                            image,
                                            StudioCardSpec {
                                                tag,
                                                selected: idx == selected_idx,
                                                image_w: dw,
                                                image_h: dh,
                                                card_width: Sizing::Fixed(dw + 28.0),
                                                btn_theme,
                                            },
                                        );
                                        if action.preview {
                                            preview_idx = Some(idx);
                                        }
                                        if action.reference {
                                            ref_idx = Some(idx);
                                        }
                                        if action.clicked {
                                            choose_idx = Some(idx);
                                        }
                                    }
                                });
                        });
                    }
                } else {
                    ui.column().w_fill().h_fill().px(24).pb(16).children(|ui| {
                        ui.column()
                            .w_fill()
                            .h_fill()
                            .gap(10)
                            .rounded(12)
                            .bg(SURFACE)
                            .border(1, BORDER)
                            .items_center()
                            .justify_center()
                            .children(|ui| {
                                ui.icon(IconName::Image).size(36).text_color(SUBTEXT);
                                ui.text("还没有生成结果")
                                    .font_semibold()
                                    .text_size(16)
                                    .text_color(TEXT);
                                ui.text("在左侧输入提示词并点击生成，结果会自动保存在这里")
                                    .text_size(13)
                                    .text_color(SUBTEXT);
                            });
                    });
                }

                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                if has_results {
                    ui.column().w_fill().px(24).py(14).children(|ui| {
                        ui.row().w_fill().items_center().gap(12).children(|ui| {
                            let tag = if selected_idx < 10 {
                                ((b'A' + selected_idx as u8) as char).to_string()
                            } else {
                                (selected_idx + 1).to_string()
                            };
                            ui.text(format!("已选 {tag} · {model_name} · {size_label}"))
                                .text_size(13)
                                .text_color(SUBTEXT)
                                .line_clamp(1)
                                .w_fill();
                            if count > 1
                                && ui.with_theme(btn_theme, |ui| {
                                    ui.button("全部入画布")
                                        .variant(cpui::ButtonVariant::Secondary)
                                        .clicked()
                                })
                            {
                                add_all_to_canvas = true;
                            }
                            if ui.with_theme(btn_theme, |ui| {
                                ui.button("作参考图")
                                    .icon(IconName::Image)
                                    .variant(cpui::ButtonVariant::Secondary)
                                    .clicked()
                            }) {
                                ref_idx = Some(selected_idx);
                            }
                            if ui.with_theme(btn_theme, |ui| {
                                ui.button("放入画布")
                                    .icon(IconName::PanelRight)
                                    .primary()
                                    .clicked()
                            }) {
                                add_selected_to_canvas = true;
                            }
                        });
                    });
                }
            });
        });

        if let Some(idx) = choose_idx {
            self.selected = idx.min(count.saturating_sub(1));
        }
        if compare_toggled {
            self.studio_compare = !self.studio_compare;
        }
        if let Some((idx, image)) = preview_idx.and_then(|i| bitmaps.get(i).map(|img| (i, img))) {
            let tag = if idx < 10 {
                ((b'A' + idx as u8) as char).to_string()
            } else {
                (idx + 1).to_string()
            };
            self.preview_item = Some((image.clone(), format!("{batch_title} · 变体 {tag}")));
            self.raise_windows.push(preview_window_id());
        }
        if let Some(idx) = ref_idx {
            self.selected = idx;
            if let Some(path) = paths.get(idx) {
                self.use_image_as_reference(path);
            }
        }
        if add_selected_to_canvas {
            let idx = self.selected.min(count.saturating_sub(1));
            if let Some(path) = paths.get(idx) {
                self.put_paths_on_canvas(std::slice::from_ref(path), &batch_title);
            }
        }
        if add_all_to_canvas {
            let end = count.min(paths.len());
            self.put_paths_on_canvas(&paths[..end], &batch_title);
        }
    }
}
