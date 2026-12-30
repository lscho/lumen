use cpui::Color;
use cpui::FileDialog;
use cpui::IconName;
use cpui::Key;
use cpui::Rect;
use cpui::Shortcut;
use cpui::Sizing;
use cpui::Ui;
use std::time::Duration;

use crate::app::state::Workbench;
use crate::app::window_spec::template_picker_window_id;
use crate::studio::ratio::RATIO_PRESETS;
use crate::studio::ratio::custom_ratio_label;
use crate::studio::ratio::ratio_icon_dims;
use crate::studio::ratio::size_display_text;
use crate::studio::widgets::RatioTileIcon;
use crate::studio::widgets::param_chip_theme;
use crate::studio::widgets::param_label_row;
use crate::studio::widgets::quality_short_label;
use crate::studio::widgets::ratio_card;
use crate::theme::ACCENT;
use crate::theme::GREEN;
use crate::theme::MUTED;
use crate::theme::SETTINGS_DIVIDER;
use crate::theme::SUBTEXT;
use crate::theme::SURFACE;
use crate::theme::TEXT;
use crate::theme::page_input_theme;

impl Workbench {
    pub(crate) fn draw_parameter_panel(&mut self, ui: &mut Ui<'_>) {
        self.normalize_model_for_channel();
        let supported_res = self.normalize_resolution_for_channel();
        let reference_names = self.reference_names.clone();
        let reference_bitmaps = self.reference_bitmaps.clone();
        let mention_query = self.prompt_mention_query();

        let base_theme = ui.theme();
        let mut control_theme = page_input_theme(base_theme);
        control_theme.surface = Color::hex(0x24252E);
        control_theme.border = Color::hex(0x2C2D38);
        control_theme.font_size = 13.0;
        control_theme.font_size_sm = 13.0;
        control_theme.control_height = 32.0;
        control_theme.control_height_sm = 32.0;
        let mut textarea_theme = control_theme;
        textarea_theme.surface = Color::hex(0x202129);
        textarea_theme.radius = 10.0;

        let mut ghost_theme = base_theme;
        ghost_theme.foreground = SUBTEXT;
        ghost_theme.muted = MUTED;
        ghost_theme.font_size = 12.0;
        ghost_theme.font_size_sm = 12.0;

        let shortcut_text = if cfg!(target_os = "macos") {
            "⌘↵ 生成"
        } else {
            "Ctrl+↵ 生成"
        };
        let quantity = self.quantity_count();
        let busy = self.generation_busy;
        let has_channel = !self.store.state.channels.is_empty();
        let size_px_text = size_display_text(&self.size);
        let model_choices: Vec<(String, String)> = self
            .selected_channel_config()
            .map(|channel| {
                channel
                    .available_models()
                    .into_iter()
                    .map(|model| (model.clone(), model))
                    .collect()
            })
            .unwrap_or_default();
        let model_hint = if model_choices.len() > 1 {
            format!("{} 个可选", model_choices.len())
        } else {
            String::new()
        };
        let channel_choices = self
            .store
            .state
            .channels
            .iter()
            .map(|channel| (channel.name.clone(), channel.name.clone()))
            .collect::<Vec<_>>();
        let mut channel_value = self.channel.clone();
        let mut model_value = self.model.clone();
        let resolution_now = self.resolution.clone();
        let quantity_now = self.quantity.clone();
        let more_summary = format!(
            "{} · {}",
            quality_short_label(&self.quality),
            self.output_format.to_uppercase()
        );
        let more_open = self.more_settings_open;
        let generation_mode = self.generation_mode;
        let quality_now = self.quality.clone();
        let format_now = self.output_format.clone();
        let aspect_now = self.aspect_ratio.clone();
        let ratio_hint_text = match aspect_now.as_str() {
            "custom" => format!(
                "自定义比例 {}",
                custom_ratio_label(&self.custom_ratio_w, &self.custom_ratio_h)
            ),
            "auto" => "跟随提示词或参考图".to_string(),
            other => format!("当前比例 {other}"),
        };
        let custom_qty_visible = self.quantity == "自定义";

        let gen_label = if busy {
            "正在生成…".to_string()
        } else {
            format!("生成 {quantity} 张图片")
        };
        let generate_shortcut = ui.shortcut_pressed(Shortcut::command(Key::Enter))
            && !self.show_template
            && !self.show_prompt_editor
            && !self.show_project_form;

        let mut mode_changed = false;
        let mut aspect_action: Option<String> = None;
        let mut resolution_action: Option<String> = None;
        let mut quantity_action: Option<String> = None;
        let mut quality_action: Option<String> = None;
        let mut format_action: Option<String> = None;
        let mut mention_insert: Option<usize> = None;
        let mut remove_reference: Option<usize> = None;
        let mut channel_changed = false;
        let mut model_changed = false;
        let mut clear_prompt = false;
        let mut open_template_dialog = false;
        let mut open_interface_settings = false;
        let mut open_file_dialog = false;
        let mut more_toggled = false;
        let mut custom_ratio_changed = false;
        let mut custom_ratio_submitted = false;
        let mut custom_quantity_changed = false;
        let mut prompt_changed = false;
        let mut generate_clicked = false;

        ui.column()
            .w(360)
            .h(Sizing::FILL)
            .gap(0)
            .bg(SURFACE)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .h(56)
                    .px(18)
                    .items_center()
                    .children(|ui| {
                        ui.text("生成参数")
                            .font_semibold()
                            .text_size(16)
                            .text_color(TEXT);
                        ui.spacer();
                        ui.text("● 已保存").text_size(11).text_color(GREEN);
                    });
                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);

                ui.scroll()
                    .w_fill()
                    .h_fill()
                    .px(18)
                    .pt(16)
                    .pb(20)
                    .gap(20)
                    .children(|ui| {
                        let seg_changed = ui
                            .segmented(&mut self.generation_mode)
                            .w_fill()
                            .children(|group| {
                                group.item(0, "文生图");
                                group.item(1, "图生图");
                            });
                        if seg_changed {
                            mode_changed = true;
                        }

                        // 参考图（图生图）
                        if generation_mode == 1 {
                            ui.column().w_fill().gap(8).children(|ui| {
                                ui.row().w_fill().items_center().children(|ui| {
                                    ui.text("参考图").text_size(12).text_color(SUBTEXT);
                                    ui.spacer();
                                    if ui.with_theme(ghost_theme, |ui| {
                                        ui.button("添加图片")
                                            .icon(IconName::Plus)
                                            .ghost()
                                            .small()
                                            .clicked()
                                    }) {
                                        open_file_dialog = true;
                                    }
                                    ui.text(format!("{}/16", reference_names.len()))
                                        .text_size(11)
                                        .text_color(SUBTEXT.alpha(0.7))
                                        .ml(6);
                                });
                                if reference_names.is_empty() {
                                    ui.row()
                                        .w_fill()
                                        .px(12)
                                        .py(12)
                                        .rounded(8)
                                        .bg(Color::hex(0x202129))
                                        .items_center()
                                        .children(|ui| {
                                            ui.text("添加参考图后可在提示词中 @ 引用")
                                                .text_size(12)
                                                .text_color(SUBTEXT.alpha(0.85));
                                        });
                                } else {
                                    ui.column().w_fill().gap(6).children(|ui| {
                                        for (index, name) in reference_names.iter().enumerate() {
                                            ui.row()
                                                .w_fill()
                                                .gap(8)
                                                .items_center()
                                                .p(6)
                                                .rounded(8)
                                                .bg(Color::hex(0x202129))
                                                .children(|ui| {
                                                    if let Some(bitmap) =
                                                        reference_bitmaps.get(index)
                                                    {
                                                        ui.image(bitmap).size(38, 38);
                                                    }
                                                    ui.text(name.as_str())
                                                        .text_size(12)
                                                        .text_color(TEXT)
                                                        .line_clamp(1)
                                                        .w_fill();
                                                    if ui.with_theme(ghost_theme, |ui| {
                                                        ui.button("@")
                                                            .ghost()
                                                            .small()
                                                            .tooltip("引用到提示词")
                                                            .clicked()
                                                    }) {
                                                        mention_insert = Some(index);
                                                    }
                                                    if ui.with_theme(ghost_theme, |ui| {
                                                        ui.button("移除")
                                                            .icon(IconName::Close)
                                                            .icon_only()
                                                            .ghost()
                                                            .small()
                                                            .tooltip("移除参考图")
                                                            .clicked()
                                                    }) {
                                                        remove_reference = Some(index);
                                                    }
                                                });
                                        }
                                    });
                                }
                            });
                        }

                        // 提示词
                        ui.column().w_fill().gap(8).children(|ui| {
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text("提示词").text_size(12).text_color(SUBTEXT);
                                ui.spacer();
                                if ui.with_theme(ghost_theme, |ui| {
                                    ui.button("模板")
                                        .icon(IconName::Bookmark)
                                        .ghost()
                                        .small()
                                        .clicked()
                                }) {
                                    open_template_dialog = true;
                                }
                                if ui.with_theme(ghost_theme, |ui| {
                                    ui.button("清空")
                                        .icon(IconName::Trash)
                                        .icon_only()
                                        .ghost()
                                        .small()
                                        .tooltip("清空提示词")
                                        .clicked()
                                }) {
                                    clear_prompt = true;
                                }
                            });
                            if ui.with_theme(textarea_theme, |ui| {
                                ui.textarea(&mut self.prompt)
                                    .multiline(5)
                                    .w_fill()
                                    .changed()
                            }) {
                                prompt_changed = true;
                            }
                            if generation_mode == 1 {
                                ui.row().w_fill().justify_end().children(|ui| {
                                    ui.text("输入 @ 引用参考图")
                                        .text_size(11)
                                        .text_color(SUBTEXT.alpha(0.7));
                                });
                            }
                            if generation_mode == 1
                                && let Some(query) = &mention_query
                            {
                                let query = query.to_lowercase();
                                ui.column()
                                    .w_fill()
                                    .gap(2)
                                    .p(6)
                                    .rounded(8)
                                    .bg(Color::hex(0x24252E))
                                    .border(1, Color::hex(0x343542))
                                    .children(|ui| {
                                        for (index, name) in reference_names.iter().enumerate() {
                                            if !query.is_empty()
                                                && !name.to_lowercase().contains(query.as_str())
                                            {
                                                continue;
                                            }
                                            if ui.with_theme(ghost_theme, |ui| {
                                                ui.button(format!("@{name}"))
                                                    .small()
                                                    .ghost()
                                                    .w_fill()
                                                    .clicked()
                                            }) {
                                                mention_insert = Some(index);
                                            }
                                        }
                                    });
                            }
                        });

                        // 接口与模型（合并为一组，消除重复的黄色告警）
                        ui.column().w_fill().gap(8).children(|ui| {
                            param_label_row(ui, "生图接口", "");
                            if channel_choices.is_empty() {
                                ui.row()
                                    .w_fill()
                                    .px(10)
                                    .py(6)
                                    .rounded(8)
                                    .bg(Color::hex(0x24252E))
                                    .items_center()
                                    .gap(8)
                                    .children(|ui| {
                                        ui.icon(IconName::Server).size(14).text_color(SUBTEXT);
                                        ui.text("尚未添加接口")
                                            .text_size(12)
                                            .text_color(SUBTEXT)
                                            .w_fill();
                                        if ui.with_theme(ghost_theme, |ui| {
                                            ui.button("去添加").ghost().small().clicked()
                                        }) {
                                            open_interface_settings = true;
                                        }
                                    });
                            } else {
                                if !channel_choices
                                    .iter()
                                    .any(|(name, _)| name == &channel_value)
                                {
                                    channel_value = channel_choices[0].0.clone();
                                    channel_changed = true;
                                }
                                if ui.with_theme(control_theme, |ui| {
                                    ui.select(&mut channel_value, &channel_choices)
                                        .aria_label("选择生图接口")
                                        .w_fill()
                                        .changed()
                                }) {
                                    channel_changed = true;
                                }
                                param_label_row(ui, "模型", &model_hint);
                                let mut shown_model_choices = model_choices.clone();
                                if !model_value.is_empty()
                                    && !shown_model_choices
                                        .iter()
                                        .any(|(value, _)| value == &model_value)
                                {
                                    shown_model_choices
                                        .push((model_value.clone(), model_value.clone()));
                                }
                                if shown_model_choices.is_empty() {
                                    ui.text("请先在设置中为该接口添加模型")
                                        .text_size(12)
                                        .text_color(SUBTEXT);
                                } else if ui.with_theme(control_theme, |ui| {
                                    ui.select(&mut model_value, &shown_model_choices)
                                        .aria_label("选择生图模型")
                                        .w_fill()
                                        .changed()
                                }) {
                                    model_changed = true;
                                }
                            }
                        });

                        // 画面比例：按比例绘制的形状图标卡片 + 自定义比例（W : H）/ 自动比例
                        ui.column().w_fill().gap(8).children(|ui| {
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text("画面比例")
                                    .text_size(13)
                                    .font_semibold()
                                    .text_color(TEXT);
                                ui.spacer();
                                ui.text(&ratio_hint_text)
                                    .text_size(12)
                                    .text_color(SUBTEXT)
                                    .line_clamp(1);
                            });
                            ui.grid_cols(4).w_fill().gap(7).children(|ui| {
                                for ratio in RATIO_PRESETS {
                                    if let Some((rw, rh)) = ratio_icon_dims(ratio)
                                        && ratio_card(
                                            ui,
                                            ratio,
                                            ratio,
                                            RatioTileIcon::Shape(rw, rh),
                                            aspect_now == ratio,
                                            38.0,
                                            12.0,
                                        )
                                    {
                                        aspect_action = Some(ratio.into());
                                    }
                                }
                                if ratio_card(
                                    ui,
                                    "自定义",
                                    "自定义",
                                    RatioTileIcon::Dashed,
                                    aspect_now == "custom",
                                    38.0,
                                    12.0,
                                ) {
                                    aspect_action = Some("custom".into());
                                }
                                if aspect_now == "custom" {
                                    // 第 3 列宽比例输入、第 4 列「: + 高比例」输入，下一行自动换行放「自动」
                                    let w_response = ui.with_theme(control_theme, |ui| {
                                        ui.text_input(&mut self.custom_ratio_w)
                                            .aria_label("自定义比例宽")
                                            .placeholder("宽")
                                            .w_fill()
                                            .response()
                                    });
                                    if w_response.changed() {
                                        custom_ratio_changed = true;
                                    }
                                    if w_response.submitted() {
                                        custom_ratio_submitted = true;
                                    }
                                    ui.row().w_fill().gap(4).items_center().children(|ui| {
                                        ui.text(":").text_size(13).text_color(SUBTEXT);
                                        let h_response = ui.with_theme(control_theme, |ui| {
                                            ui.text_input(&mut self.custom_ratio_h)
                                                .aria_label("自定义比例高")
                                                .placeholder("高")
                                                .w_fill()
                                                .response()
                                        });
                                        if h_response.changed() {
                                            custom_ratio_changed = true;
                                        }
                                        if h_response.submitted() {
                                            custom_ratio_submitted = true;
                                        }
                                    });
                                }
                                if ratio_card(
                                    ui,
                                    "自动",
                                    "自动",
                                    RatioTileIcon::Dashed,
                                    aspect_now == "auto",
                                    38.0,
                                    12.0,
                                ) {
                                    aspect_action = Some("auto".into());
                                }
                            });
                        });

                        // 分辨率：仅显示当前接口在设置中勾选的支持粒度，右侧实时显示计算像素
                        ui.column().w_fill().gap(8).children(|ui| {
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text("分辨率")
                                    .text_size(13)
                                    .font_semibold()
                                    .text_color(TEXT);
                                ui.spacer();
                                ui.text(if size_px_text == "自动尺寸" {
                                    "由模型自动决定".to_string()
                                } else {
                                    format!("{size_px_text} px")
                                })
                                .text_size(12)
                                .text_color(SUBTEXT);
                            });
                            ui.grid_cols(4).w_fill().gap(7).children(|ui| {
                                for res in &supported_res {
                                    if ratio_card(
                                        ui,
                                        res.as_str(),
                                        res.as_str(),
                                        RatioTileIcon::None,
                                        resolution_now == res.as_str(),
                                        38.0,
                                        13.0,
                                    ) {
                                        resolution_action = Some(res.clone());
                                    }
                                }
                            });
                            ui.text(format!("当前接口支持 {}", supported_res.join(" / ")))
                                .text_size(11)
                                .text_color(SUBTEXT.alpha(0.65));
                        });

                        // 数量：色块选择 + 自定义输入
                        ui.column().w_fill().gap(8).children(|ui| {
                            ui.text("数量")
                                .text_size(13)
                                .font_semibold()
                                .text_color(TEXT);
                            ui.grid_cols(5).w_fill().gap(6).children(|ui| {
                                for qty in ["1 张", "2 张", "3 张", "5 张", "自定义"] {
                                    if ratio_card(
                                        ui,
                                        qty,
                                        qty,
                                        RatioTileIcon::None,
                                        quantity_now == qty,
                                        34.0,
                                        12.0,
                                    ) {
                                        quantity_action = Some(qty.into());
                                    }
                                }
                            });
                            if custom_qty_visible {
                                ui.row().w_fill().gap(6).items_center().children(|ui| {
                                    if ui.with_theme(control_theme, |ui| {
                                        ui.text_input(&mut self.custom_quantity)
                                            .aria_label("自定义数量")
                                            .w_fill()
                                            .changed()
                                    }) {
                                        custom_quantity_changed = true;
                                    }
                                    ui.text("张").text_size(11).text_color(SUBTEXT);
                                });
                            }
                        });

                        // 更多设置：折叠头与「分辨率」「数量」左边距、字号、右侧摘要样式对齐
                        ui.column().w_fill().gap(8).children(|ui| {
                            let mut more_btn_theme = ghost_theme;
                            more_btn_theme.control_height = 22.0;
                            more_btn_theme.control_height_sm = 22.0;
                            let more_clicked = ui.stack().w_fill().h(22).children(|ui| {
                                let more_response = ui.with_theme(more_btn_theme, |ui| {
                                    ui.button("")
                                        .aria_label("更多设置")
                                        .ghost()
                                        .w_fill()
                                        .response()
                                });
                                let more_hovered = more_response.hovered();
                                let summary_text = more_summary.clone();
                                ui.canvas(Sizing::FILL, 22.0).pointer_events_none().paint(
                                    move |p| {
                                        let (w, h) = p.size();
                                        let accent_or_sub =
                                            if more_hovered { ACCENT } else { SUBTEXT };
                                        let label_font =
                                            cpui::Font::ui(13.0).weight(cpui::FontWeight::SEMIBOLD);
                                        let label_w = p.measure(label_font, "更多设置");
                                        let text_y = h * 0.5 - 13.0 * 0.62;
                                        p.text(label_font, (0.0, text_y), "更多设置", TEXT);
                                        p.icon(
                                            if more_open {
                                                IconName::ChevronUp
                                            } else {
                                                IconName::ChevronDown
                                            },
                                            Rect::new(label_w + 7.0, (h - 13.0) * 0.5, 13.0, 13.0),
                                            accent_or_sub,
                                        );
                                        let summary_font = cpui::Font::ui(12.0);
                                        let summary_w = p.measure(summary_font, &summary_text);
                                        p.text(
                                            summary_font,
                                            ((w - summary_w).max(0.0), text_y + 0.5),
                                            summary_text,
                                            SUBTEXT,
                                        );
                                    },
                                );
                                more_response.clicked()
                            });
                            if more_clicked {
                                more_toggled = true;
                            }
                            if more_open {
                                ui.column().w_fill().gap(14).children(|ui| {
                                    ui.column().w_fill().gap(8).children(|ui| {
                                        param_label_row(ui, "生成质量", "仅 GPT Image 系列");
                                        ui.grid_cols(5).w_fill().gap(6).children(|ui| {
                                            for (value, label) in [
                                                ("low", "低"),
                                                ("medium", "标准"),
                                                ("high", "高"),
                                                ("xhigh", "极高"),
                                                ("max", "最高"),
                                            ] {
                                                let active = quality_now == value;
                                                if ui.with_theme(
                                                    param_chip_theme(base_theme, active),
                                                    |ui| {
                                                        ui.button(label)
                                                            .variant(cpui::ButtonVariant::Secondary)
                                                            .small()
                                                            .w_fill()
                                                            .tooltip(format!("{label}（{value}）"))
                                                            .clicked()
                                                    },
                                                ) {
                                                    quality_action = Some(value.into());
                                                }
                                            }
                                        });
                                    });
                                    ui.column().w_fill().gap(8).children(|ui| {
                                        param_label_row(ui, "输出格式", "推荐 PNG / WebP");
                                        ui.grid_cols(5).w_fill().gap(6).children(|ui| {
                                            for (value, label) in [
                                                ("png", "PNG"),
                                                ("jpeg", "JPEG"),
                                                ("webp", "WebP"),
                                                ("svg", "SVG"),
                                                ("gif", "GIF"),
                                            ] {
                                                let active = format_now == value;
                                                if ui.with_theme(
                                                    param_chip_theme(base_theme, active),
                                                    |ui| {
                                                        ui.button(label)
                                                            .variant(cpui::ButtonVariant::Secondary)
                                                            .small()
                                                            .w_fill()
                                                            .clicked()
                                                    },
                                                ) {
                                                    format_action = Some(value.into());
                                                }
                                            }
                                        });
                                    });
                                });
                            }
                        });
                    });

                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                ui.column().w_fill().px(18).py(14).gap(10).children(|ui| {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.text(format!("本次 {quantity} 张 · {size_px_text}"))
                            .text_size(12)
                            .text_color(SUBTEXT);
                        ui.spacer();
                        ui.text(shortcut_text)
                            .text_size(11)
                            .text_color(SUBTEXT.alpha(0.7));
                    });
                    let mut gen_theme = base_theme;
                    gen_theme.radius = 10.0;
                    gen_theme.control_height = 44.0;
                    gen_theme.font_size = 14.0;
                    gen_theme.secondary = Color::hex(0x2C2D38);
                    gen_theme.secondary_foreground = TEXT;
                    if has_channel {
                        if ui.with_theme(gen_theme, |ui| {
                            ui.button(gen_label)
                                .icon(IconName::Sparkle)
                                .primary()
                                .w_fill()
                                .loading(busy)
                                .clicked()
                        }) {
                            generate_clicked = true;
                        }
                    } else if ui.with_theme(gen_theme, |ui| {
                        ui.button("前往设置添加接口")
                            .icon(IconName::Gear)
                            .variant(cpui::ButtonVariant::Secondary)
                            .w_fill()
                            .clicked()
                    }) {
                        open_interface_settings = true;
                    }
                });
            });

        let generate_requested = generate_clicked || (generate_shortcut && has_channel && !busy);
        if mode_changed || channel_changed || model_changed {
            if channel_changed {
                self.channel = channel_value;
                self.normalize_model_for_channel();
                self.normalize_resolution_for_channel();
            }
            if model_changed && model_choices.iter().any(|(value, _)| value == &model_value) {
                self.model = model_value;
                if let Some(channel) = self
                    .store
                    .state
                    .channels
                    .iter_mut()
                    .find(|channel| channel.name == self.channel)
                {
                    channel.model = self.model.clone();
                }
            }
            self.save();
        }
        if more_toggled {
            self.more_settings_open = !self.more_settings_open;
            self.save();
        }
        if let Some(q) = quality_action {
            self.quality = q;
            self.save();
        }
        if let Some(f) = format_action {
            self.output_format = f;
            self.save();
        }
        if open_file_dialog {
            ui.show_file_dialog(
                "reference-images",
                FileDialog::open_files()
                    .title("选择参考图，可多选")
                    .filter("图片", &["png", "jpg", "jpeg", "webp"]),
            );
        }
        if clear_prompt {
            self.prompt.clear();
            self.save();
        }
        if prompt_changed {
            self.prompt_save_pending = true;
            ui.request_repaint_after(Duration::from_millis(500));
        }
        if let Some(ratio) = aspect_action {
            self.set_aspect_ratio(&ratio);
        }
        if let Some(resolution) = resolution_action {
            self.set_resolution(&resolution);
        }
        if let Some(quantity) = quantity_action {
            self.set_quantity(&quantity);
        }
        if custom_ratio_submitted {
            self.commit_custom_ratio_input();
        } else if custom_ratio_changed {
            self.set_custom_ratio_input();
        }
        if custom_quantity_changed {
            self.custom_quantity = self
                .custom_quantity
                .parse::<usize>()
                .unwrap_or(1)
                .clamp(1, 10)
                .to_string();
            self.save();
        }
        if let Some(index) = remove_reference {
            self.remove_reference(index);
        }
        if let Some(index) = mention_insert {
            self.insert_reference_mention(index);
        }
        if open_template_dialog {
            self.show_template = true;
            self.raise_windows.push(template_picker_window_id());
        }
        if open_interface_settings {
            self.settings_section = "接口".into();
            self.open_settings_window(ui);
        }
        if generate_requested {
            self.start_generation();
        }
    }
}
