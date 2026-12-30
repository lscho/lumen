use cpui::Bitmap;
use cpui::Color;
use cpui::IconName;
use cpui::Rect;
use cpui::Sizing;
use cpui::Ui;

use crate::app::state::Workbench;
use crate::layer_split::LayerPreviewMode;
use crate::layer_split::LayerRowView;
use crate::layer_split::LayerUiAction;
use crate::layer_split::preferred_banana_model;
use crate::studio::widgets::param_chip_theme;
use crate::theme::ACCENT;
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

impl Workbench {
    pub(crate) fn draw_layer_split(&mut self, ui: &mut Ui<'_>) {
        self.handle_layer_split_dialogs(ui);
        self.ensure_layer_split_defaults();

        let base_theme = ui.theme();
        let input_theme = {
            let mut t = page_input_theme(base_theme);
            t.surface = PANEL;
            t.border = BORDER;
            t.control_height = 34.0;
            t.font_size = 13.0;
            t
        };
        let select_theme = {
            let mut t = page_input_theme(base_theme);
            t.surface = PANEL;
            t.border = BORDER;
            t.control_height = 34.0;
            t.font_size = 13.0;
            t
        };
        let btn_theme = page_button_theme(base_theme);

        let channel_options = self.layer_split_channel_options();
        let target_channel = self.layer_split_target_channel();
        let is_gemini_proto = target_channel
            .as_ref()
            .map(|channel| {
                channel
                    .protocol_name()
                    .to_ascii_lowercase()
                    .contains("gemini")
            })
            .unwrap_or(false);
        let provider_name = target_channel
            .as_ref()
            .map(|channel| channel.name.clone())
            .unwrap_or_else(|| "未配置接口".into());
        let has_canvas_source = self.selected_canvas_asset_path().is_some();

        let mut channel_id_val = self.layer_split.channel_id.clone();
        let mut model_val = self.layer_split.model.clone();
        let mut focus_val = self.layer_split.focus_items.clone();
        let mut sub_hint_val = self.layer_split.sub_hint.clone();
        let mut image_size_val = self.layer_split.image_size.clone();
        let mut target_val = self.layer_split.target_layers.clone();
        let mut name_inputs: Vec<String> = Vec::with_capacity(self.layer_split.layers.len());
        let mut rows: Vec<LayerRowView> = Vec::with_capacity(self.layer_split.layers.len());
        for (stack_index, layer) in self.layer_split.layers.iter().enumerate().rev() {
            name_inputs.push(layer.name.clone());
            rows.push(LayerRowView {
                stack_index,
                id: layer.id.clone(),
                visible: layer.visible,
                is_background: layer.is_background,
                depth: layer.depth,
                can_subdivide: layer.can_subdivide(),
                thumb: self.layer_split.thumbs.get(&layer.id).cloned(),
            });
        }
        let name_stack_indices: Vec<usize> = rows.iter().map(|row| row.stack_index).collect();

        let source_bitmap = self.layer_split.source_bitmap.clone();
        let source_dims = self.layer_split.source_size;
        let source_label = if self.layer_split.source_name.is_empty() {
            "尚未选择原图".to_string()
        } else {
            self.layer_split.source_name.clone()
        };
        let preview_bitmap = self.layer_split.preview_bitmap.clone();
        let preview_mode = self.layer_split.preview_mode;
        let has_layers = !self.layer_split.layers.is_empty();
        let layer_count = self.layer_split.layers.len();
        let has_backups = !self.layer_split.backups.is_empty();
        let selected_id = self.layer_split.selected_layer_id.clone();
        let busy = self.layer_split.busy;
        let export_busy = self.layer_split.export_busy;
        let status_text = self.layer_split.status.clone();
        let error_text = self.layer_split.error.clone();

        let mut actions: Vec<LayerUiAction> = Vec::new();
        let mut channel_changed = false;

        let (win_w, win_h) = ui.window_size();
        let preview_max_w = (win_w - 400.0 - 96.0).max(220.0);
        let preview_max_h = (win_h - 70.0 - 68.0 - 48.0 - 120.0).max(160.0);
        let fitted_preview: Option<(Bitmap, f32, f32)> = preview_bitmap.as_ref().map(|bitmap| {
            let (dw, dh) = fit_image_size(bitmap, preview_max_w, preview_max_h);
            (bitmap.clone(), dw, dh)
        });
        let preview_size_label = preview_bitmap
            .as_ref()
            .map(|bitmap| {
                let (w, h) = bitmap.size();
                format!("{w} × {h}")
            })
            .unwrap_or_default();

        ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
                ui.row()
                    .w_fill()
                    .h(68)
                    .px(28)
                    .gap(16)
                    .items_center()
                    .bg(SURFACE)
                    .children(|ui| {
                        ui.column().gap(3).children(|ui| {
                            ui.text("智能分层")
                                .text_size(20)
                                .font_semibold()
                                .text_color(TEXT);
                            ui.text("自动拆出独立素材与文字层 · AI 补全被遮挡背景 · 本地合成分层 PSD")
                                .text_size(12)
                                .text_color(SUBTEXT);
                        });
                        ui.spacer();
                        ui.with_theme(btn_theme, |ui| {
                            if ui
                                .button("放入画布")
                                .icon(IconName::Image)
                                .outline()
                                .disabled(!has_layers || export_busy)
                                .tooltip("把当前可见图层按原始坐标叠放到无限画布同一位置，可在图层面板调整顺序")
                                .clicked()
                            {
                                actions.push(LayerUiAction::PlaceOnCanvas);
                            }
                            if ui
                                .button("导出图层 PNG")
                                .icon(IconName::FolderOpen)
                                .outline()
                                .disabled(!has_layers || export_busy)
                                .tooltip("导出当前可见图层为全画布对齐 PNG（隐藏层不导出），01 为底层背景")
                                .clicked()
                            {
                                actions.push(LayerUiAction::ExportPngFolder);
                            }
                            if ui
                                .button("导出分层 PSD")
                                .icon(IconName::Download)
                                .primary()
                                .loading(export_busy)
                                .disabled(!has_layers)
                                .tooltip("把所有图层合并为一个分层 .psd（隐藏层保留为 PSD 隐藏图层，含合成预览图）")
                                .clicked()
                            {
                                actions.push(LayerUiAction::ExportPsd);
                            }
                        });
                    });
                ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);

                ui.row().w_fill().h_fill().gap(0).children(|ui| {
                    ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
                        ui.row()
                            .w_fill()
                            .h(48)
                            .px(20)
                            .gap(8)
                            .items_center()
                            .children(|ui| {
                                if layer_split_chip(ui, "合成预览", preview_mode == LayerPreviewMode::Composite, 76.0) {
                                    actions.push(LayerUiAction::SetPreviewMode(LayerPreviewMode::Composite));
                                }
                                if layer_split_chip(ui, "原图", preview_mode == LayerPreviewMode::Original, 56.0) {
                                    actions.push(LayerUiAction::SetPreviewMode(LayerPreviewMode::Original));
                                }
                                if layer_split_chip(ui, "单层预览", preview_mode == LayerPreviewMode::Single, 76.0)
                                    && selected_id.is_some()
                                {
                                    actions.push(LayerUiAction::SetPreviewMode(LayerPreviewMode::Single));
                                }
                                ui.spacer();
                                ui.text(&preview_size_label).text_size(12).text_color(SUBTEXT);
                            });

                        ui.row()
                            .w_fill()
                            .h_fill()
                            .justify_center()
                            .items_center()
                            .px(20)
                            .pb(8)
                            .children(|ui| {
                                if let Some((bitmap, dw, dh)) = &fitted_preview {
                                    ui.stack()
                                        .w(*dw)
                                        .h(*dh)
                                        .rounded(6)
                                        .overflow_hidden()
                                        .children(|ui| {
                                            ui.canvas(Sizing::FILL, Sizing::FILL)
                                                .pointer_events_none()
                                                .paint(|p| {
                                                    let (w, h) = p.size();
                                                    let dark = Color::hex(0x1E1F27);
                                                    let light = Color::hex(0x292A34);
                                                    p.rect(Rect::new(0.0, 0.0, w, h), dark);
                                                    p.opaque();
                                                    let step: f32 = 16.0;
                                                    let mut row_idx = 0;
                                                    let mut y = 0.0;
                                                    while y < h {
                                                        let mut col_idx = 0;
                                                        let mut x = 0.0;
                                                        while x < w {
                                                            if (row_idx + col_idx) % 2 == 0 {
                                                                let rw = step.min(w - x);
                                                                let rh = step.min(h - y);
                                                                p.rect(Rect::new(x, y, rw, rh), light);
                                                            }
                                                            x += step;
                                                            col_idx += 1;
                                                        }
                                                        y += step;
                                                        row_idx += 1;
                                                    }
                                                });
                                            ui.image(bitmap)
                                                .alt("图层预览")
                                                .absolute()
                                                .left(0.0)
                                                .top(0.0)
                                                .size(*dw, *dh);
                                        });
                                } else {
                                    ui.column()
                                        .w(360)
                                        .gap(10)
                                        .items_center()
                                        .children(|ui| {
                                            ui.icon(IconName::Layers).text_color(ACCENT);
                                            ui.text("先选择一张普通图片")
                                                .text_size(15)
                                                .font_semibold()
                                                .text_color(TEXT);
                                            ui.text("拆层完成后，这里可以切换合成效果、原图对比或单层查看透明素材边缘")
                                                .text_size(12)
                                                .text_color(SUBTEXT);
                                        });
                                }
                            });

                        ui.column()
                            .w_fill()
                            .h(68)
                            .px(24)
                            .gap(4)
                            .justify_center()
                            .children(|ui| {
                                ui.row().w_fill().gap(8).items_center().children(|ui| {
                                    if busy || export_busy {
                                        ui.spinner().size(14);
                                    }
                                    let message = error_text.as_deref().unwrap_or(&status_text);
                                    ui.text(message)
                                        .text_size(12)
                                        .text_color(if error_text.is_some() { WARNING_COLOR } else { SUBTEXT })
                                        .line_clamp(1)
                                        .w_fill();
                                });
                                ui.text(format!(
                                    "模型按图层张数分别计输出费用 · 当前使用：{provider_name} · 支持直接拖入 PNG/JPG/WebP 到本页"
                                ))
                                .text_size(11)
                                .text_color(SUBTEXT);
                            });
                    });

                    ui.column().w(1).h_fill().bg(SETTINGS_DIVIDER);

                    ui.column().w(400).h_fill().bg(SURFACE).gap(0).children(|ui| {
                        let settings_h = ((win_h - 138.0) - 340.0).clamp(270.0, 440.0);
                        ui.scroll().w_fill().h(settings_h).px(16).pt(14).pb(10).children(|ui| {
                            ui.column().w_fill().gap(10).children(|ui| {
                                ui.column()
                                    .w_fill()
                                    .gap(8)
                                    .p(10)
                                    .rounded(8)
                                    .bg(PANEL)
                                    .border(1, BORDER)
                                    .children(|ui| {
                                        ui.row().w_fill().gap(10).items_center().children(|ui| {
                                            ui.row()
                                                .w(48)
                                                .h(38)
                                                .justify_center()
                                                .items_center()
                                                .rounded(5)
                                                .bg(BG)
                                                .children(|ui| {
                                                    if let Some(bitmap) = &source_bitmap {
                                                        let (tw, th) = fit_image_size(bitmap, 44.0, 34.0);
                                                        ui.image(bitmap).size(tw, th);
                                                    } else {
                                                        ui.icon(IconName::Image).text_color(SUBTEXT);
                                                    }
                                                });
                                            ui.column().w_fill().gap(3).children(|ui| {
                                                ui.text(&source_label)
                                                    .text_size(12)
                                                    .text_color(TEXT)
                                                    .line_clamp(1);
                                                ui.text(format!(
                                                    "{} × {} px · 拖入图片可直接换图",
                                                    source_dims.0, source_dims.1
                                                ))
                                                .text_size(11)
                                                .text_color(SUBTEXT)
                                                .line_clamp(1);
                                            });
                                        });
                                        ui.row().w_fill().gap(8).children(|ui| {
                                            if ui.with_theme(btn_theme, |ui| {
                                                ui.button("本地选图")
                                                    .icon(IconName::Upload)
                                                    .small()
                                                    .outline()
                                                    .w_fill()
                                                    .disabled(busy)
                                                    .clicked()
                                            }) {
                                                actions.push(LayerUiAction::PickSource);
                                            }
                                            if ui.with_theme(btn_theme, |ui| {
                                                ui.button("画布当前图")
                                                    .small()
                                                    .outline()
                                                    .w_fill()
                                                    .disabled(!has_canvas_source || busy)
                                                    .clicked()
                                            }) {
                                                actions.push(LayerUiAction::UseCanvasImage);
                                            }
                                        });
                                    });

                                ui.column()
                                    .w_fill()
                                    .gap(8)
                                    .p(10)
                                    .rounded(8)
                                    .bg(PANEL)
                                    .border(1, BORDER)
                                    .children(|ui| {
                                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                                            ui.text("接口渠道").text_size(12).text_color(SUBTEXT).w(58);
                                            if !channel_options.is_empty() {
                                                channel_changed = ui.with_theme(select_theme, |ui| {
                                                    ui.select(&mut channel_id_val, &channel_options)
                                                        .w_fill()
                                                        .changed()
                                                });
                                            } else {
                                                ui.text("请先到设置添加接口")
                                                    .text_size(12)
                                                    .text_color(WARNING_COLOR)
                                                    .w_fill();
                                            }
                                        });
                                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                                            ui.text("模型 ID").text_size(12).text_color(SUBTEXT).w(58);
                                            ui.with_theme(input_theme, |ui| {
                                                ui.text_input(&mut model_val)
                                                    .placeholder("gemini-nano-banana-3")
                                                    .small()
                                                    .w_fill();
                                            });
                                        });

                                        let model_lower = model_val.to_ascii_lowercase();
                                        let model_looks_banana = model_lower.contains("banana");
                                        let (hint, hint_color) = if is_gemini_proto && model_looks_banana {
                                            ("Gemini 原生协议 · 支持多图层透明通道返回".to_string(), GREEN)
                                        } else if !is_gemini_proto {
                                            ("OpenAI 兼容中转：若只返回 1 张图请改用 Gemini 原生协议渠道".to_string(), WARNING_COLOR)
                                        } else {
                                            ("当前模型名不像 Nano Banana 3，拆层请用 gemini-nano-banana-3".to_string(), WARNING_COLOR)
                                        };
                                        ui.text(hint).text_size(11).text_color(hint_color).line_clamp(1);

                                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                                            ui.text("分辨率").text_size(12).text_color(SUBTEXT).w(58);
                                            for size in ["1K", "2K"] {
                                                if layer_split_chip(ui, size, image_size_val == size, 46.0) {
                                                    image_size_val = size.to_string();
                                                }
                                            }
                                            ui.spacer();
                                        });
                                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                                            ui.text("目标层数").text_size(12).text_color(SUBTEXT).w(58);
                                            for (value, label, width) in [
                                                ("auto", "自动", 58.0),
                                                ("3", "3", 36.0),
                                                ("4", "4", 36.0),
                                                ("5", "5", 36.0),
                                                ("6", "6", 36.0),
                                            ] {
                                                if layer_split_chip(ui, label, target_val == value, width) {
                                                    target_val = value.to_string();
                                                }
                                            }
                                        });

                                        ui.text("重点素材（可选，逗号分隔）").text_size(11).text_color(SUBTEXT);
                                        ui.with_theme(input_theme, |ui| {
                                            ui.textarea(&mut focus_val)
                                                .placeholder("例如：人物、手提包、海报标题文字")
                                                .multiline(2)
                                                .w_fill();
                                        });
                                    });
                            });
                        });

                        // 主操作按钮固定在参数区下方，不随滚动隐藏
                        ui.column().w_fill().h(50).px(16).py(7).bg(SURFACE).children(|ui| {
                            if ui.with_theme(btn_theme, |ui| {
                                ui.button(if has_layers { "重新智能分层（基于原图）" } else { "开始智能分层" })
                                    .primary()
                                    .icon(IconName::Layers)
                                    .loading(busy)
                                    .disabled(source_bitmap.is_none())
                                    .w_fill()
                                    .clicked()
                            }) {
                                actions.push(LayerUiAction::StartScene);
                            }
                        });

                        ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);

                        ui.column().w_fill().h_fill().gap(7).px(16).pt(10).pb(10).children(|ui| {
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text(format!("图层栈（{layer_count}）"))
                                    .text_size(13)
                                    .font_semibold()
                                    .text_color(TEXT);
                                ui.text(" · 从顶到底").text_size(11).text_color(SUBTEXT);
                                ui.spacer();
                                if ui.with_theme(btn_theme, |ui| {
                                    ui.button("撤销细拆")
                                        .small()
                                        .ghost()
                                        .icon(IconName::Undo)
                                        .disabled(!has_backups || busy)
                                        .tooltip("撤销最近一次单层细拆，还原父图层")
                                        .clicked()
                                }) {
                                    actions.push(LayerUiAction::UndoSubdivide);
                                }
                            });

                            if has_layers {
                                ui.with_theme(input_theme, |ui| {
                                    ui.text_input(&mut sub_hint_val)
                                        .placeholder("细拆提示（可选）：如 分开帽子和披风")
                                        .small()
                                        .w_fill();
                                });

                                ui.scroll().w_fill().h_fill().gap(5).children(|ui| {
                                    ui.column().w_fill().gap(5).children(|ui| {
                                        for (r_idx, row) in rows.iter().enumerate() {
                                            let is_selected = selected_id.as_deref() == Some(row.id.as_str());
                                            ui.key(&row.id, |ui| {
                                                ui.row()
                                                    .w_fill()
                                                    .gap(5)
                                                    .p(5)
                                                    .rounded(7)
                                                    .items_center()
                                                    .bg(if is_selected { Color::hex(0x27243D) } else { PANEL })
                                                    .border(1, if is_selected { ACCENT } else { BORDER })
                                                    .children(|ui| {
                                                        let eye_icon = if row.visible {
                                                            IconName::Eye
                                                        } else {
                                                            IconName::EyeOff
                                                        };
                                                        if ui.with_theme(btn_theme, |ui| {
                                                            ui.button("")
                                                                .icon(eye_icon)
                                                                .ghost()
                                                                .icon_only()
                                                                .w(22)
                                                                .tooltip(if row.visible {
                                                                    "隐藏此图层（PSD 中保留为隐藏图层）"
                                                                } else {
                                                                    "显示此图层"
                                                                })
                                                                .clicked()
                                                        }) {
                                                            actions.push(LayerUiAction::ToggleVisible(row.id.clone()));
                                                        }

                                                        ui.row()
                                                            .w(30)
                                                            .h(26)
                                                            .justify_center()
                                                            .items_center()
                                                            .rounded(3)
                                                            .bg(BG)
                                                            .children(|ui| {
                                                                if let Some(thumb) = &row.thumb {
                                                                    let (bw, bh) = thumb.size();
                                                                    let scale = (28.0 / bw.max(1) as f32)
                                                                        .min(24.0 / bh.max(1) as f32);
                                                                    ui.image(thumb)
                                                                        .size(bw as f32 * scale, bh as f32 * scale);
                                                                }
                                                            });

                                                        ui.with_theme(input_theme, |ui| {
                                                            ui.text_input(&mut name_inputs[r_idx])
                                                                .small()
                                                                .w_fill()
                                                                .placeholder("图层名称");
                                                        });

                                                        if row.is_background {
                                                            ui.text("背景").text_size(10).text_color(GREEN);
                                                        } else if row.depth > 0 {
                                                            ui.text(format!("L{}", row.depth)).text_size(10).text_color(ACCENT);
                                                        }

                                                        if ui.with_theme(btn_theme, |ui| {
                                                            ui.button("单层").small().ghost().w(44).clicked()
                                                        }) {
                                                            actions.push(LayerUiAction::PreviewSingle(row.id.clone()));
                                                        }
                                                        if !row.is_background
                                                            && ui.with_theme(btn_theme, |ui| {
                                                                ui.button("细拆")
                                                                    .small()
                                                                    .outline()
                                                                    .w(48)
                                                                    .disabled(!row.can_subdivide || busy)
                                                                    .tooltip("把这一层里混在一起的素材继续拆开，并原位替换到图层栈与 PSD 中")
                                                                    .clicked()
                                                            })
                                                        {
                                                            actions.push(LayerUiAction::StartSubdivide(row.id.clone()));
                                                        }
                                                    });
                                            });
                                        }
                                    });
                                });
                            } else {
                                ui.column()
                                    .w_fill()
                                    .p(12)
                                    .gap(6)
                                    .rounded(8)
                                    .bg(PANEL)
                                    .border(1, BORDER)
                                    .children(|ui| {
                                        ui.text("尚未拆出图层")
                                            .text_size(12)
                                            .text_color(SUBTEXT);
                                        ui.text("点击上方「开始智能分层」后，背景底图和各独立素材层会排列在这里，可直接改名、预览单层或细拆。")
                                            .text_size(11)
                                            .text_color(SUBTEXT)
                                            .line_clamp(3);
                                    });
                            }
                        });
                    });
                });
            });

        // 在闭包外写回输入状态，避免闭包内多层嵌套可变借用。
        self.layer_split.channel_id = channel_id_val;
        self.layer_split.model = model_val;
        self.layer_split.focus_items = focus_val;
        self.layer_split.sub_hint = sub_hint_val;
        self.layer_split.image_size = image_size_val;
        self.layer_split.target_layers = target_val;
        for (i, stack_index) in name_stack_indices.into_iter().enumerate() {
            if let (Some(layer), Some(name)) = (
                self.layer_split.layers.get_mut(stack_index),
                name_inputs.get(i),
            ) {
                layer.name = name.clone();
            }
        }
        if channel_changed && let Some(channel) = self.layer_split_target_channel() {
            self.layer_split.model = preferred_banana_model(&channel);
        }
        for action in actions {
            self.apply_layer_ui_action(action, ui);
        }
    }
}

fn layer_split_chip(ui: &mut Ui<'_>, label: &str, selected: bool, min_w: f32) -> bool {
    let mut theme = param_chip_theme(ui.theme(), selected);
    theme.control_height = 30.0;
    theme.control_height_sm = 30.0;
    ui.with_theme(theme, |ui| {
        let button = ui.button(label).variant(if selected {
            cpui::ButtonVariant::Secondary
        } else {
            cpui::ButtonVariant::Ghost
        });
        let button = if min_w > 0.0 { button.w(min_w) } else { button };
        button.clicked()
    })
}
