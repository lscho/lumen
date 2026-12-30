use cpui::Color;
use cpui::IconName;
use cpui::Ui;

use crate::app::Page;
use crate::app::state::Workbench;
use crate::app::window_spec::preview_window_id;
use crate::theme::ACCENT;
use crate::theme::ACCENT_DARK;
use crate::theme::BG;
use crate::theme::BORDER;
use crate::theme::GREEN;
use crate::theme::PANEL;
use crate::theme::SETTINGS_DIVIDER;
use crate::theme::SUBTEXT;
use crate::theme::SURFACE;
use crate::theme::TEXT;
use crate::theme::WARNING_COLOR;
use crate::theme::page_button_theme;
use crate::theme::page_input_theme;
use crate::util::fit_image_size;
use crate::util::short_label;

/// 把 RFC3339 时间格式化为本地 `MM-DD HH:mm`，解析失败时退回前 16 个字符。
pub(crate) fn format_history_time(raw: &str) -> String {
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(raw) {
        return parsed
            .with_timezone(&chrono::Local)
            .format("%m-%d %H:%M")
            .to_string();
    }
    raw.chars().take(16).collect()
}

impl Workbench {
    pub(crate) fn draw_history(&mut self, ui: &mut Ui<'_>) {
        let records = self
            .db
            .load_history(&self.history_query, &self.history_filter);
        let counts = self.db.history_filter_counts();
        let mut previews = Vec::with_capacity(records.len());
        for record in &records {
            let preview = record
                .asset_path
                .as_deref()
                .and_then(|path| self.project_cover_bitmap(path));
            previews.push(preview);
        }

        let mut btn_theme = page_button_theme(ui.theme());
        btn_theme.control_height_sm = 28.0;
        btn_theme.radius = 6.0;
        let mut control_theme = page_input_theme(ui.theme());
        control_theme.control_height = 38.0;
        control_theme.surface = SURFACE;
        control_theme.border = BORDER;
        let mut filter_active = btn_theme;
        filter_active.secondary = ACCENT_DARK;
        filter_active.secondary_foreground = ACCENT;
        let mut filter_idle = btn_theme;
        filter_idle.foreground = SUBTEXT;
        filter_idle.muted = PANEL;

        let mut selected_filter = self.history_filter.clone();
        let mut reuse_index: Option<usize> = None;
        let mut favorite_index: Option<usize> = None;
        let mut canvas_batch_index: Option<usize> = None;
        let mut preview_index: Option<usize> = None;
        let mut go_studio = false;
        let mut clear_query_and_filter = false;
        let is_unfiltered = self.history_query.trim().is_empty() && self.history_filter == "全部";

        ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
                ui.row()
                    .w_fill()
                    .h(88)
                    .px(28)
                    .items_center()
                    .children(|ui| {
                        ui.column().w_fill().gap(6).children(|ui| {
                            ui.text("生成记录")
                                .font_semibold()
                                .text_size(24)
                                .line_height(30)
                                .text_color(TEXT);
                            ui.text(format!(
                                "共 {} 个批次 · 当前显示 {} 个 · 本地离线保存",
                                counts[0],
                                records.len()
                            ))
                            .text_size(13)
                            .line_height(18)
                            .text_color(SUBTEXT)
                            .line_clamp(1)
                            .w_fill();
                        });
                        ui.with_theme(control_theme, |ui| {
                            ui.text_input(&mut self.history_query)
                                .placeholder("搜索提示词、模型或接口…")
                                .icon(IconName::Search)
                                .w(320);
                        });
                    });
                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);

                ui.row()
                    .w_fill()
                    .h(58)
                    .px(28)
                    .items_center()
                    .children(|ui| {
                        ui.row()
                            .h(36)
                            .p(3)
                            .gap(2)
                            .rounded(9)
                            .bg(SURFACE)
                            .border(1, BORDER)
                            .items_center()
                            .children(|ui| {
                                for (idx, label) in
                                    ["全部", "已完成", "进行中", "收藏"].iter().enumerate()
                                {
                                    let active = self.history_filter == *label;
                                    let text = format!("{label} {}", counts[idx]);
                                    let clicked = if active {
                                        ui.with_theme(filter_active, |ui| {
                                            ui.button(text)
                                                .variant(cpui::ButtonVariant::Secondary)
                                                .small()
                                                .w(88)
                                                .clicked()
                                        })
                                    } else {
                                        ui.with_theme(filter_idle, |ui| {
                                            ui.button(text).ghost().small().w(88).clicked()
                                        })
                                    };
                                    if clicked {
                                        selected_filter = (*label).to_string();
                                    }
                                }
                            });
                        ui.spacer();
                        ui.text("点击封面查看原图 · 数据保存在本地")
                            .text_size(12)
                            .text_color(SUBTEXT.alpha(0.85));
                    });

                ui.column().w_fill().h_fill().px(28).pb(24).children(|ui| {
                    if records.is_empty() {
                        ui.column()
                            .w_fill()
                            .h_fill()
                            .gap(10)
                            .rounded(12)
                            .bg(SURFACE)
                            .items_center()
                            .justify_center()
                            .children(|ui| {
                                ui.icon(if is_unfiltered {
                                    IconName::Clock
                                } else {
                                    IconName::Search
                                })
                                .size(32)
                                .text_color(SUBTEXT);
                                ui.text(if is_unfiltered {
                                    "还没有本地生成记录"
                                } else {
                                    "没有符合条件的记录"
                                })
                                .font_semibold()
                                .text_size(16)
                                .text_color(TEXT);
                                ui.text(if is_unfiltered {
                                    "在工作台生成图片后，批次结果会自动保存到这里"
                                } else {
                                    "可以清空搜索词或切换其他筛选条件试试"
                                })
                                .text_size(13)
                                .text_color(SUBTEXT);
                                ui.row().pt(10).items_center().gap(10).children(|ui| {
                                    if !is_unfiltered
                                        && ui.with_theme(btn_theme, |ui| {
                                            ui.button("清除筛选与搜索")
                                                .variant(cpui::ButtonVariant::Secondary)
                                                .clicked()
                                        })
                                    {
                                        clear_query_and_filter = true;
                                    }
                                    if ui.with_theme(btn_theme, |ui| {
                                        ui.button("前往工作台")
                                            .icon(IconName::Sparkle)
                                            .primary()
                                            .clicked()
                                    }) {
                                        go_studio = true;
                                    }
                                });
                            });
                    } else {
                        let win_w = ui.window_size().0;
                        let cols: usize = if win_w >= 1280.0 {
                            4
                        } else if win_w >= 960.0 {
                            3
                        } else {
                            2
                        };
                        let col_w =
                            (win_w - 56.0 - (cols.saturating_sub(1)) as f32 * 16.0) / cols as f32;
                        let img_box_w = (col_w - 20.0).max(140.0);
                        let img_h = 176.0;
                        let card_h = 336.0;

                        ui.scroll().w_fill().h_fill().pt(4).children(|ui| {
                            ui.grid_cols(cols as u32).w_fill().gap(16).children(|ui| {
                                for (index, record) in records.iter().enumerate() {
                                    let image = previews[index].as_ref();
                                    let (status_label, status_color) = match record.status.as_str() {
                                        "succeeded" => ("已完成", GREEN),
                                        "pending" | "processing" => ("进行中", ACCENT),
                                        _ => ("已记录", SUBTEXT),
                                    };
                                    ui.column()
                                        .w_fill()
                                        .h(card_h)
                                        .gap(0)
                                        .rounded(12)
                                        .bg(SURFACE)
                                        .border(1, BORDER)
                                        .hover(|s| s.border(1, ACCENT.alpha(0.4)))
                                        .overflow_hidden()
                                        .children(|ui| {
                                            let (_, cover_resp) = ui
                                                .column()
                                                .w_fill()
                                                .h(img_h)
                                                .mx(10)
                                                .mt(10)
                                                .rounded(8)
                                                .bg(Color::hex(0x0E0F12))
                                                .items_center()
                                                .justify_center()
                                                .overflow_hidden()
                                                .children_with_response(|ui| {
                                                    if let Some(image) = image {
                                                        let (dw, dh) =
                                                            fit_image_size(image, img_box_w, img_h);
                                                        ui.image(image).size(dw, dh).alt("批次封面");
                                                    } else {
                                                        ui.icon(IconName::Image)
                                                            .size(32)
                                                            .text_color(SUBTEXT);
                                                    }
                                                });
                                            if image.is_some() {
                                                if cover_resp.hovered() {
                                                    ui.set_cursor(cpui::CursorIcon::Pointer);
                                                }
                                                if cover_resp.clicked() {
                                                    preview_index = Some(index);
                                                }
                                            }

                                            ui.column()
                                                .w_fill()
                                                .h(card_h - img_h - 10.0)
                                                .px(14)
                                                .pt(12)
                                                .pb(12)
                                                .gap(0)
                                                .children(|ui| {
                                                    ui.column()
                                                        .w_fill()
                                                        .h(40)
                                                        .overflow_hidden()
                                                        .children(|ui| {
                                                            ui.text(&record.prompt)
                                                                .font_semibold()
                                                                .text_size(14)
                                                                .line_height(20)
                                                                .text_color(TEXT)
                                                                .line_clamp(2)
                                                                .w_fill();
                                                        });
                                                    ui.row()
                                                        .w_fill()
                                                        .h(18)
                                                        .mt(8)
                                                        .items_center()
                                                        .gap(8)
                                                        .children(|ui| {
                                                            ui.column()
                                                                .w_fill()
                                                                .h(18)
                                                                .overflow_hidden()
                                                                .children(|ui| {
                                                                    ui.text(format!(
                                                                        "{} · {}",
                                                                        record.provider, record.model
                                                                    ))
                                                                    .text_size(12)
                                                                    .line_height(18)
                                                                    .text_color(SUBTEXT)
                                                                    .line_clamp(1)
                                                                    .w_fill();
                                                                });
                                                            ui.text(format!("{} 张", record.quantity))
                                                                .text_size(12)
                                                                .line_height(18)
                                                                .text_color(SUBTEXT);
                                                        });
                                                    ui.spacer();
                                                    ui.column()
                                                        .w_fill()
                                                        .h(41)
                                                        .gap(0)
                                                        .children(|ui| {
                                                            ui.row()
                                                                .w_fill()
                                                                .h(1)
                                                                .bg(BORDER.alpha(0.6));
                                                            ui.row()
                                                                .w_fill()
                                                                .h(30)
                                                                .mt(10)
                                                                .items_center()
                                                                .gap(8)
                                                                .children(|ui| {
                                                                    ui.row()
                                                                        .gap(5)
                                                                        .items_center()
                                                                        .children(|ui| {
                                                                            ui.column()
                                                                                .size(6, 6)
                                                                                .rounded(3)
                                                                                .bg(status_color);
                                                                            ui.text(status_label)
                                                                                .text_size(12)
                                                                                .line_height(16)
                                                                                .text_color(
                                                                                    status_color,
                                                                                );
                                                                            ui.text(format!(
                                                                                "· {}",
                                                                                format_history_time(
                                                                                    &record.created_at
                                                                                )
                                                                            ))
                                                                            .text_size(12)
                                                                            .line_height(16)
                                                                            .text_color(SUBTEXT);
                                                                        });
                                                                    ui.spacer();
                                                                    ui.row()
                                                                        .items_center()
                                                                        .gap(4)
                                                                        .children(|ui| {
                                                                            let mut fav_theme =
                                                                                btn_theme;
                                                                            fav_theme.foreground =
                                                                                if record.favorite {
                                                                                    WARNING_COLOR
                                                                                } else {
                                                                                    SUBTEXT
                                                                                };
                                                                            if ui.with_theme(
                                                                                fav_theme,
                                                                                |ui| {
                                                                                    ui.button("收藏")
                                                                                        .icon(
                                                                                            IconName::Star,
                                                                                        )
                                                                                        .icon_only()
                                                                                        .ghost()
                                                                                        .small()
                                                                                        .tooltip(
                                                                                            if record
                                                                                                .favorite
                                                                                            {
                                                                                                "取消收藏"
                                                                                            } else {
                                                                                                "加入收藏"
                                                                                            },
                                                                                        )
                                                                                        .clicked()
                                                                                },
                                                                            ) {
                                                                                favorite_index =
                                                                                    Some(index);
                                                                            }
                                                                            if ui.with_theme(
                                                                                btn_theme,
                                                                                |ui| {
                                                                                    ui.button("放入画布")
                                                                                        .icon(IconName::PanelRight)
                                                                                        .icon_only()
                                                                                        .ghost()
                                                                                        .small()
                                                                                        .tooltip("将该批次放入画布")
                                                                                        .clicked()
                                                                                },
                                                                            ) {
                                                                                canvas_batch_index =
                                                                                    Some(index);
                                                                            }
                                                                            if ui.with_theme(
                                                                                btn_theme,
                                                                                |ui| {
                                                                                    ui.button("复用")
                                                                                        .primary()
                                                                                        .small()
                                                                                        .clicked()
                                                                                },
                                                                            ) {
                                                                                reuse_index =
                                                                                    Some(index);
                                                                            }
                                                                        });
                                                                });
                                                        });
                                                });
                                        });
                                }
                            });
                        });
                    }
                });
            });

        if selected_filter != self.history_filter {
            self.history_filter = selected_filter;
        }
        if clear_query_and_filter {
            self.history_query.clear();
            self.history_filter = "全部".into();
        }
        if go_studio {
            self.page = Page::Studio;
        }
        if let Some(index) = favorite_index
            && let Some(record) = records.get(index)
        {
            self.db.set_history_favorite(&record.id, !record.favorite);
        }
        if let Some(index) = preview_index
            && let (Some(record), Some(Some(image))) = (records.get(index), previews.get(index))
        {
            self.preview_item = Some((image.clone(), short_label(&record.prompt, 48)));
            self.raise_windows.push(preview_window_id());
        }
        if let Some(index) = canvas_batch_index
            && let Some(record) = records.get(index)
        {
            let mut paths = self.db.batch_asset_paths(&record.id);
            if paths.is_empty()
                && let Some(path) = &record.asset_path
                && path.is_file()
            {
                paths.push(path.clone());
            }
            self.put_paths_on_canvas(&paths, &short_label(&record.prompt, 12));
        }
        if let Some(index) = reuse_index
            && let Some(record) = records.get(index)
        {
            self.prompt = record.prompt.clone();
            self.model = record.model.clone();
            match record.quantity {
                1..=3 => self.quantity = format!("{} 张", record.quantity),
                5 => self.quantity = "5 张".into(),
                _ => {
                    self.quantity = "自定义".into();
                    self.custom_quantity = record.quantity.clamp(1, 10).to_string();
                }
            }
            self.channel = record.provider.clone();
            self.save();
            self.page = Page::Studio;
        }
    }
}
