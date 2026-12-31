use cpui::Bitmap;
use cpui::IconName;
use cpui::Rect;
use cpui::Sizing;
use cpui::Ui;

use crate::app::config::default_channel_granularities;
use crate::app::state::Workbench;
use crate::history::format_history_time;
use crate::layer_split::LAYER_PANE_MAX_ZOOM;
use crate::layer_split::LAYER_PANE_MIN_ZOOM;
use crate::layer_split::LAYER_SPLIT_HANDLE_W;
use crate::layer_split::LAYER_SPLIT_PANE_HEADER_H;
use crate::layer_split::LayerPaneView;
use crate::layer_split::LayerPreviewMode;
use crate::layer_split::LayerRowView;
use crate::layer_split::LayerSplitRightTab;
use crate::layer_split::LayerUiAction;
use crate::layer_split::layer_split_clamp_ratio;
use crate::layer_split::layer_split_ratio_for_pointer;
use crate::layer_split::preferred_banana_model;
use crate::studio::widgets::param_chip_theme;
use crate::theme::c;
use crate::theme::page_button_theme;
use crate::theme::page_input_theme;
use crate::util::fit_image_size;

impl Workbench {
    pub(crate) fn draw_layer_split(&mut self, ui: &mut Ui<'_>) {
        self.handle_layer_split_dialogs(ui);
        self.ensure_layer_split_defaults();
        self.refresh_layer_split_tasks_if_needed();

        let base_theme = ui.theme();
        let input_theme = {
            let mut t = page_input_theme(base_theme);
            t.surface = c().panel;
            t.border = c().border;
            t.control_height = 34.0;
            t.font_size = 13.0;
            t
        };
        let select_theme = {
            let mut t = page_input_theme(base_theme);
            t.surface = c().panel;
            t.border = c().border;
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
        let model_options: Vec<(String, String)> = target_channel
            .as_ref()
            .map(|channel| {
                channel
                    .available_models()
                    .into_iter()
                    .map(|model| (model.clone(), model))
                    .collect()
            })
            .unwrap_or_default();
        let supported_sizes = target_channel
            .as_ref()
            .map(|channel| channel.supported_granularities())
            .unwrap_or_else(default_channel_granularities);
        let has_canvas_source = self.selected_canvas_asset_path().is_some();
        let has_studio_source = self.current_studio_result_path().is_some();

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
        let selected_layer_name = self
            .layer_split
            .selected_layer()
            .map(|layer| layer.name.clone());
        let visible_layer_count = self
            .layer_split
            .layers
            .iter()
            .filter(|layer| layer.visible)
            .count();
        let has_layers = !self.layer_split.layers.is_empty();
        let layer_count = self.layer_split.layers.len();
        let has_backups = !self.layer_split.backups.is_empty();
        let selected_id = self.layer_split.selected_layer_id.clone();
        let busy = self.layer_split.busy;
        let export_busy = self.layer_split.export_busy;
        let status_text = self.layer_split.status.clone();
        let error_text = self.layer_split.error.clone();
        let mut split_ratio = self.layer_split.split_ratio;
        let mut splitter_dragging = self.layer_split.splitter_dragging;
        let mut source_view = self.layer_split.source_view;
        let mut result_view = self.layer_split.result_view;
        let mut right_tab = self.layer_split.right_tab;
        let current_task_id = self
            .layer_split
            .current_task
            .as_ref()
            .map(|task| task.id.clone());
        let task_save_busy = self.layer_split.task_save_busy || self.layer_split.task_save_pending;
        let tasks_dir_display = self
            .layer_split
            .tasks_dir
            .as_ref()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_default();
        let task_rows: Vec<LayerSplitTaskRow> = self
            .layer_split
            .tasks
            .iter()
            .map(|task| LayerSplitTaskRow {
                id: task.id.clone(),
                created_at: task.created_at.clone(),
                source_name: task.source_name.clone(),
                width: task.width,
                height: task.height,
                layer_count: task.layer_count,
                model: task.model.clone(),
                thumb: task.thumb.clone(),
                is_current: current_task_id.as_deref() == Some(task.id.as_str()),
            })
            .collect();
        let drag_snapshot = self
            .layer_split
            .layer_drag
            .as_ref()
            .map(|drag| LayerDragSnapshot {
                layer_name: drag.layer_name.clone(),
                offset: drag.offset,
                base_bitmap: drag.base_bitmap.clone(),
                layer_bitmap: drag.layer_bitmap.clone(),
            });

        let mut actions: Vec<LayerUiAction> = Vec::new();
        let mut channel_changed = false;

        let status_footer_h = if error_text.is_some() { 78.0 } else { 58.0 };
        let (win_w, win_h) = ui.window_size();
        const STAGE_PAD_X: f32 = 16.0;
        const STAGE_PT: f32 = 4.0;
        const STAGE_PB: f32 = 12.0;
        // 主窗口顶栏（约 71）+ 本页页头（68 + 1 分隔线）= 140；下方为预览区和状态脚注。
        let body_h = (win_h - 140.0 - status_footer_h).max(160.0);
        let area_w = (win_w - 401.0).max(240.0);
        let inner_w = (area_w - STAGE_PAD_X * 2.0).max(200.0);
        let inner_h = (body_h - STAGE_PT - STAGE_PB).max(140.0);
        let pane_content_h = (inner_h - LAYER_SPLIT_PANE_HEADER_H).max(90.0);
        let handle_w = LAYER_SPLIT_HANDLE_W;
        let usable_w = (inner_w - handle_w).max(1.0);
        let clamped_ratio = layer_split_clamp_ratio(split_ratio, inner_w, handle_w);
        let left_pane_w = usable_w * clamped_ratio;
        let right_pane_w = usable_w - left_pane_w;

        ui.column().w_fill().h_fill().gap(0).bg(c().bg).children(|ui| {
                ui.row()
                    .w_fill()
                    .h(68)
                    .px(28)
                    .gap(16)
                    .items_center()
                    .bg(c().surface)
                    .children(|ui| {
                        ui.column().gap(3).children(|ui| {
                            ui.text("智能分层")
                                .text_size(20)
                                .font_semibold()
                                .text_color(c().text);
                            ui.text("自动拆出独立素材与文字层 · AI 补全被遮挡背景 · 本地合成分层 PSD")
                                .text_size(12)
                                .text_color(c().subtext);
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
                ui.column().w_fill().h(1).bg(c().divider);

                ui.row().w_fill().h_fill().gap(0).children(|ui| {
                    ui.column().w_fill().h_fill().gap(0).bg(c().bg).children(|ui| {
                        // 预览区：无图时上传引导；有图未分层时单栏原图；分层成功后左原图右结果、可拖分栏。
                        ui.column()
                            .w_fill()
                            .h_fill()
                            .px(STAGE_PAD_X)
                            .pt(STAGE_PT)
                            .pb(STAGE_PB)
                            .gap(0)
                            .children(|ui| {
                                if let Some(source) = &source_bitmap
                                    && has_layers
                                {
                                    ui.row().w_fill().h_fill().gap(0).children(|ui| {
                                        let (source_w, source_h) = source.size();
                                        self.draw_layer_pane(
                                            ui,
                                            LayerPaneSpec {
                                                title: "原图",
                                                caption: format!(
                                                    "{source_label} · {source_w} × {source_h}"
                                                ),
                                                alt: "原图预览",
                                                aria_label: "原图预览",
                                                bitmap: source,
                                                width: left_pane_w,
                                                content_h: pane_content_h,
                                                checker: false,
                                                show_composite_button: false,
                                                btn_theme,
                                                pixel_offset: (0, 0),
                                                overlay: None,
                                            },
                                            &mut source_view,
                                            false,
                                        );

                                        // 中间分割线：按住拖动调整左右分栏宽度。
                                        ui.stack().w(handle_w).h_fill().children(|ui| {
                                            let active = splitter_dragging;
                                            let response = ui
                                                .canvas(Sizing::FILL, Sizing::FILL)
                                                .aria_label("拖动调整分栏宽度")
                                                .paint(move |p| {
                                                    let (w, h) = p.size();
                                                    let line_color = if active {
                                                        c().accent
                                                    } else {
                                                        c().border
                                                    };
                                                    p.rect(
                                                        Rect::new(
                                                            w * 0.5 - 0.5,
                                                            8.0,
                                                            1.0,
                                                            (h - 16.0).max(0.0),
                                                        ),
                                                        line_color,
                                                    );
                                                    let pill_color = if active {
                                                        c().accent
                                                    } else {
                                                        c().border_strong
                                                    };
                                                    p.rounded(
                                                        Rect::new(
                                                            w * 0.5 - 2.0,
                                                            h * 0.5 - 22.0,
                                                            4.0,
                                                            44.0,
                                                        ),
                                                        2.0,
                                                        pill_color,
                                                    );
                                                });
                                            let (pointer, pressed, down, released, cancel) = {
                                                let input = ui.input();
                                                (
                                                    input.pointer,
                                                    input.pressed,
                                                    input.down,
                                                    input.released,
                                                    input.cancel,
                                                )
                                            };
                                            let rect = response.rect();
                                            if splitter_dragging {
                                                if released || cancel || !down {
                                                    splitter_dragging = false;
                                                } else if let Some((px, _)) = pointer {
                                                    let area_left = rect.x - left_pane_w;
                                                    split_ratio = layer_split_ratio_for_pointer(
                                                        px, area_left, inner_w, handle_w,
                                                    );
                                                }
                                                ui.set_cursor(cpui::CursorIcon::ResizeColumn);
                                            } else if response.hovered() || response.pressed() {
                                                ui.set_cursor(cpui::CursorIcon::ResizeColumn);
                                                if pressed && pointer.is_some() {
                                                    splitter_dragging = true;
                                                }
                                            }
                                        });

                                        let single = preview_mode == LayerPreviewMode::Single;
                                        let right_pane = if let Some(drag) = &drag_snapshot {
                                            let moving_caption = format!(
                                                "移动中：{}（{:+}, {:+} px）",
                                                drag.layer_name, drag.offset.0, drag.offset.1
                                            );
                                            if let Some(base) = &drag.base_bitmap {
                                                Some((
                                                    base,
                                                    Some(LayerPaneOverlay {
                                                        bitmap: &drag.layer_bitmap,
                                                        pixel_offset: drag.offset,
                                                        alt: "正在移动的图层",
                                                    }),
                                                    (0, 0),
                                                    moving_caption,
                                                    false,
                                                ))
                                            } else {
                                                Some((
                                                    &drag.layer_bitmap,
                                                    None,
                                                    drag.offset,
                                                    moving_caption,
                                                    false,
                                                ))
                                            }
                                        } else if let Some(result) = &preview_bitmap {
                                            let (result_w, result_h) = result.size();
                                            let caption = if single {
                                                match &selected_layer_name {
                                                    Some(name) => format!("单层：{name}"),
                                                    None => "单层预览".to_string(),
                                                }
                                            } else {
                                                format!(
                                                    "{layer_count} 个图层 · 可见 {visible_layer_count} · {result_w} × {result_h}"
                                                )
                                            };
                                            Some((result, None, (0, 0), caption, single))
                                        } else {
                                            None
                                        };
                                        if let Some((
                                            base,
                                            overlay,
                                            pixel_offset,
                                            caption,
                                            show_composite_button,
                                        )) = right_pane
                                        {
                                            if self.draw_layer_pane(
                                                ui,
                                                LayerPaneSpec {
                                                    title: "分层结果",
                                                    caption,
                                                    alt: "分层结果预览",
                                                    aria_label: "分层结果预览",
                                                    bitmap: base,
                                                    width: right_pane_w,
                                                    content_h: pane_content_h,
                                                    checker: true,
                                                    show_composite_button,
                                                    btn_theme,
                                                    pixel_offset,
                                                    overlay,
                                                },
                                                &mut result_view,
                                                true,
                                            ) {
                                                actions.push(LayerUiAction::SetPreviewMode(
                                                    LayerPreviewMode::Composite,
                                                ));
                                            }
                                        } else {
                                            ui.column()
                                                .w(right_pane_w)
                                                .h_fill()
                                                .items_center()
                                                .justify_center()
                                                .gap(8)
                                                .children(|ui| {
                                                    ui.spinner().size(18);
                                                    ui.text("正在准备分层结果预览…")
                                                        .text_size(12)
                                                        .text_color(c().subtext);
                                                });
                                        }
                                    });
                                } else if let Some(source) = &source_bitmap {
                                    let (source_w, source_h) = source.size();
                                    self.draw_layer_pane(
                                        ui,
                                        LayerPaneSpec {
                                            title: "原图",
                                            caption: format!(
                                                "{source_label} · {source_w} × {source_h}"
                                            ),
                                            alt: "原图预览",
                                            aria_label: "原图预览",
                                            bitmap: source,
                                            width: inner_w,
                                            content_h: pane_content_h,
                                            checker: false,
                                            show_composite_button: false,
                                            btn_theme,
                                            pixel_offset: (0, 0),
                                            overlay: None,
                                        },
                                        &mut source_view,
                                        false,
                                    );
                                } else {
                                    // 空状态：整块区域可点击上传，也支持直接把图片拖入本页。
                                    let (upload_clicked, zone) = ui
                                        .column()
                                        .w_fill()
                                        .h_fill()
                                        .rounded(14)
                                        .bg(c().surface)
                                        .border(1, c().border)
                                        .items_center()
                                        .justify_center()
                                        .gap(12)
                                        .children_with_response(|ui| {
                                            ui.row()
                                                .size(64, 64)
                                                .rounded(16)
                                                .bg(c().accent_dark)
                                                .items_center()
                                                .justify_center()
                                                .children(|ui| {
                                                    ui.icon(IconName::Upload)
                                                        .size(28)
                                                        .text_color(c().accent);
                                                });
                                            ui.text("上传一张图片开始智能分层")
                                                .font_semibold()
                                                .text_size(18)
                                                .text_color(c().text);
                                            ui.text("拖入图片到这里，或点击此处选择本地图片")
                                                .text_size(13)
                                                .text_color(c().subtext);
                                            ui.text(
                                                "支持 PNG / JPG / WebP · 自动拆出独立素材并补全被遮挡背景",
                                            )
                                            .text_size(12)
                                            .text_color(c().subtext.alpha(0.75));
                                            ui.with_theme(btn_theme, |ui| {
                                                ui.button("上传图片")
                                                    .icon(IconName::Upload)
                                                    .primary()
                                                    .clicked()
                                            })
                                        });
                                    if zone.hovered() {
                                        ui.set_cursor(cpui::CursorIcon::Pointer);
                                    }
                                    if zone.clicked() || upload_clicked {
                                        actions.push(LayerUiAction::PickSource);
                                    }
                                }
                            });

                        // 左下角状态提示：单行圆角提示条（按状态着色），不再显示固定说明文字。
                        ui.column()
                            .w_fill()
                            .h(status_footer_h)
                            .px(16)
                            .pt(8)
                            .pb(10)
                            .justify_center()
                            .children(|ui| {
                                let status_busy = busy || export_busy;
                                let (message, tone, tone_icon) = match error_text.as_deref() {
                                    Some(error) => (error, StatusTone::Warning, IconName::Warning),
                                    None if status_busy => {
                                        (status_text.as_str(), StatusTone::Busy, IconName::Loader)
                                    }
                                    None => {
                                        let tone = layer_split_status_tone(&status_text);
                                        let icon = match tone {
                                            StatusTone::Success => IconName::Success,
                                            StatusTone::Warning => IconName::Warning,
                                            StatusTone::Busy => IconName::Loader,
                                            StatusTone::Neutral => IconName::Info,
                                        };
                                        (status_text.as_str(), tone, icon)
                                    }
                                };
                                let color = match tone {
                                    StatusTone::Success => c().green,
                                    StatusTone::Warning => c().warning,
                                    StatusTone::Busy => c().accent,
                                    StatusTone::Neutral => c().subtext,
                                };
                                ui.row()
                                    .w_fill()
                                    .px(12)
                                    .py(8)
                                    .rounded(8)
                                    .bg(c().panel)
                                    .border(1, color.alpha(0.35))
                                    .gap(8)
                                    .items_center()
                                    .children(|ui| {
                                        if matches!(tone, StatusTone::Busy) {
                                            ui.spinner().size(14);
                                        } else {
                                            ui.icon(tone_icon).size(14).text_color(color);
                                        }
                                        let lines = if error_text.is_some() { 2 } else { 1 };
                                        ui.text(message)
                                            .text_size(12)
                                            .text_color(color)
                                            .line_clamp(lines)
                                            .tooltip(message)
                                            .w_fill();
                                    });
                            });
                    });

                    ui.column().w(1).h_fill().bg(c().divider);

                    ui.column().w(400).h_fill().bg(c().surface).gap(0).children(|ui| {
                        let settings_h = ((win_h - 138.0) - 372.0).clamp(270.0, 420.0);
                        ui.scroll().w_fill().h(settings_h).px(16).pt(14).pb(10).children(|ui| {
                            ui.column().w_fill().gap(10).children(|ui| {
                                ui.column()
                                    .w_fill()
                                    .gap(8)
                                    .p(10)
                                    .rounded(8)
                                    .bg(c().panel)
                                    .border(1, c().border)
                                    .children(|ui| {
                                        ui.row().w_fill().gap(10).items_center().children(|ui| {
                                            ui.row()
                                                .w(48)
                                                .h(38)
                                                .justify_center()
                                                .items_center()
                                                .rounded(5)
                                                .bg(c().bg)
                                                .children(|ui| {
                                                    if let Some(bitmap) = &source_bitmap {
                                                        let (tw, th) = fit_image_size(bitmap, 44.0, 34.0);
                                                        ui.image(bitmap).size(tw, th);
                                                    } else {
                                                        ui.icon(IconName::Image).text_color(c().subtext);
                                                    }
                                                });
                                            ui.column().w_fill().gap(3).children(|ui| {
                                                ui.text(&source_label)
                                                    .text_size(12)
                                                    .text_color(c().text)
                                                    .line_clamp(1);
                                                ui.text(format!(
                                                    "{} × {} px · 拖入图片可直接换图",
                                                    source_dims.0, source_dims.1
                                                ))
                                                .text_size(11)
                                                .text_color(c().subtext)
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
                                            if ui.with_theme(btn_theme, |ui| {
                                                ui.button("工作台结果")
                                                    .small()
                                                    .outline()
                                                    .w_fill()
                                                    .disabled(!has_studio_source || busy)
                                                    .tooltip("使用工作台当前选中的文生图 / 图生图结果作为原图")
                                                    .clicked()
                                            }) {
                                                actions.push(LayerUiAction::UseStudioResult);
                                            }
                                        });
                                    });

                                ui.column()
                                    .w_fill()
                                    .gap(8)
                                    .p(10)
                                    .rounded(8)
                                    .bg(c().panel)
                                    .border(1, c().border)
                                    .children(|ui| {
                                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                                            ui.text("接口渠道").text_size(12).text_color(c().subtext).w(58);
                                            if !channel_options.is_empty() {
                                                channel_changed = ui.with_theme(select_theme, |ui| {
                                                    ui.select(&mut channel_id_val, &channel_options)
                                                        .aria_label("拆层接口渠道选择")
                                                        .w_fill()
                                                        .changed()
                                                });
                                            } else {
                                                ui.text("请先到设置添加接口")
                                                    .text_size(12)
                                                    .text_color(c().warning)
                                                    .w_fill();
                                            }
                                        });
                                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                                            ui.text("模型 ID").text_size(12).text_color(c().subtext).w(58);
                                            if !model_options.is_empty() {
                                                ui.with_theme(select_theme, |ui| {
                                                    ui.select(&mut model_val, &model_options)
                                                        .aria_label("选择拆层模型")
                                                        .w_fill();
                                                });
                                            } else {
                                                ui.text("该接口未配置模型")
                                                    .text_size(12)
                                                    .text_color(c().warning)
                                                    .w_fill();
                                            }
                                        });

                                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                                            ui.text("分辨率").text_size(12).text_color(c().subtext).w(58);
                                            ui.row().w_fill().gap(6).items_center().children(|ui| {
                                                for size in &supported_sizes {
                                                    if layer_split_chip(
                                                        ui,
                                                        size.as_str(),
                                                        image_size_val == *size,
                                                        48.0,
                                                    ) {
                                                        image_size_val = size.clone();
                                                    }
                                                }
                                            });
                                        });
                                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                                            ui.text("目标层数").text_size(12).text_color(c().subtext).w(58);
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

                                        ui.text("重点素材（可选，逗号分隔）").text_size(11).text_color(c().subtext);
                                        ui.with_theme(input_theme, |ui| {
                                            ui.textarea(&mut focus_val)
                                                .placeholder("例如：人物、手提包、海报标题文字")
                                                .multiline(2)
                                                .w_fill();
                                        });
                                    });
                            });
                        });

                        // 模型协议提示与主操作按钮固定在参数区下方，提示位于按钮正上方，不随滚动隐藏
                        ui.column()
                            .w_fill()
                            .h(78)
                            .px(16)
                            .pt(8)
                            .pb(8)
                            .gap(6)
                            .justify_center()
                            .bg(c().surface)
                            .children(|ui| {
                                let model_lower = model_val.to_ascii_lowercase();
                                let model_looks_banana = model_lower.contains("banana");
                                let model_ok = is_gemini_proto && model_looks_banana;
                                let (hint, hint_color) = if model_ok {
                                    (
                                        "Gemini 原生协议 · 支持多图层透明通道返回".to_string(),
                                        c().green,
                                    )
                                } else if !is_gemini_proto {
                                    (
                                        "OpenAI 兼容入口不支持多层拆层，请改用 Gemini 原生协议"
                                            .to_string(),
                                        c().warning,
                                    )
                                } else {
                                    (
                                        "当前模型名不像 Nano Banana 3，拆层请用 gemini-nano-banana-3"
                                            .to_string(),
                                        c().warning,
                                    )
                                };
                                ui.row().w_fill().gap(6).items_center().children(|ui| {
                                    ui.icon(if model_ok {
                                        IconName::Success
                                    } else {
                                        IconName::Warning
                                    })
                                    .size(13)
                                    .text_color(hint_color);
                                    ui.text(hint.as_str())
                                        .text_size(11)
                                        .text_color(hint_color)
                                        .line_clamp(1)
                                        .tooltip(hint.as_str())
                                        .w_fill();
                                });
                                if ui.with_theme(btn_theme, |ui| {
                                    ui.button(if has_layers {
                                        "重新智能分层（基于原图）"
                                    } else {
                                        "开始智能分层"
                                    })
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

                        ui.column().w_fill().h(1).bg(c().divider);

                        ui.column().w_fill().h_fill().gap(0).children(|ui| {
                            ui.row().w_fill().px(16).pt(8).pb(4).children(|ui| {
                                ui.segmented(&mut right_tab)
                                    .small()
                                    .w_fill()
                                    .aria_label("右侧面板切换")
                                    .children(|group| {
                                        group.item(LayerSplitRightTab::Layers, "图层栈");
                                        group.item(LayerSplitRightTab::Tasks, "任务记录");
                                    });
                            });
                            match right_tab {
                                LayerSplitRightTab::Layers => {
                        ui.column().w_fill().h_fill().gap(7).px(16).pt(10).pb(10).children(|ui| {
                            ui.row().w_fill().items_center().children(|ui| {
                                ui.text(format!("图层栈（{layer_count}）"))
                                    .text_size(13)
                                    .font_semibold()
                                    .text_color(c().text);
                                ui.text(" · 从顶到底").text_size(11).text_color(c().subtext);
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
                                                    .bg(if is_selected { c().picker_selected_bg } else { c().panel })
                                                    .border(1, if is_selected { c().accent } else { c().border })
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
                                                            .bg(c().bg)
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
                                                            ui.text("背景").text_size(10).text_color(c().green);
                                                        } else if row.depth > 0 {
                                                            ui.text(format!("L{}", row.depth)).text_size(10).text_color(c().accent);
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
                                    .bg(c().panel)
                                    .border(1, c().border)
                                    .children(|ui| {
                                        ui.text("尚未拆出图层")
                                            .text_size(12)
                                            .text_color(c().subtext);
                                        ui.text("点击上方「开始智能分层」后，背景底图和各独立素材层会排列在这里，可直接改名、预览单层或细拆。")
                                            .text_size(11)
                                            .text_color(c().subtext)
                                            .line_clamp(3);
                                    });
                            }
                        });
                                }
                                LayerSplitRightTab::Tasks => {
                                    ui.column().w_fill().h_fill().gap(7).px(16).pt(6).pb(10).children(|ui| {
                                        ui.row().w_fill().items_center().gap(6).children(|ui| {
                                            ui.text(format!("历史任务（{}）", task_rows.len()))
                                                .text_size(13)
                                                .font_semibold()
                                                .text_color(c().text);
                                            ui.text(" · 点击查看上次的原图与分层结果")
                                                .text_size(11)
                                                .text_color(c().subtext);
                                            ui.spacer();
                                            if task_save_busy {
                                                ui.spinner().size(12);
                                                ui.text("保存中").text_size(10).text_color(c().subtext);
                                            }
                                        });
                                        if task_rows.is_empty() {
                                            ui.column()
                                                .w_fill()
                                                .p(12)
                                                .gap(6)
                                                .rounded(8)
                                                .bg(c().panel)
                                                .border(1, c().border)
                                                .children(|ui| {
                                                    ui.text("尚无保存的历史任务")
                                                        .text_size(12)
                                                        .text_color(c().subtext);
                                                    ui.text(
                                                        "完成一次智能分层后会自动保存原图与各图层；之后在这里点击任务即可查看上次的原图和分层结果。",
                                                    )
                                                    .text_size(11)
                                                    .text_color(c().subtext)
                                                    .line_clamp(3);
                                                    if !tasks_dir_display.is_empty() {
                                                        ui.text(format!(
                                                            "保存目录：{tasks_dir_display}"
                                                        ))
                                                        .text_size(10)
                                                        .text_color(c().subtext.alpha(0.75))
                                                        .line_clamp(2)
                                                        .tooltip(tasks_dir_display.as_str());
                                                    }
                                                });
                                        } else {
                                            ui.scroll().w_fill().h_fill().gap(6).children(|ui| {
                                                ui.column().w_fill().gap(6).children(|ui| {
                                                    for task in &task_rows {
                                                        let (_, zone) = ui
                                                            .column()
                                                            .w_fill()
                                                            .gap(8)
                                                            .p(8)
                                                            .rounded(8)
                                                            .bg(if task.is_current {
                                                                c().picker_selected_bg
                                                            } else {
                                                                c().panel
                                                            })
                                                            .border(
                                                                1,
                                                                if task.is_current {
                                                                    c().accent
                                                                } else {
                                                                    c().border
                                                                },
                                                            )
                                                            .children_with_response(|ui| {
                                                                ui.row().w_fill().gap(10).items_center().children(|ui| {
                                                                    ui.row()
                                                                        .w(48)
                                                                        .h(38)
                                                                        .justify_center()
                                                                        .items_center()
                                                                        .rounded(5)
                                                                        .bg(c().bg)
                                                                        .children(|ui| {
                                                                            if let Some(bitmap) = &task.thumb {
                                                                                let (tw, th) = fit_image_size(bitmap, 44.0, 34.0);
                                                                                ui.image(bitmap).size(tw, th);
                                                                            } else {
                                                                                ui.icon(IconName::Image)
                                                                                    .text_color(c().subtext);
                                                                            }
                                                                        });
                                                                    ui.column().w_fill().gap(2).children(|ui| {
                                                                        ui.text(&task.source_name)
                                                                            .text_size(12)
                                                                            .text_color(c().text)
                                                                            .line_clamp(1)
                                                                            .tooltip(task.source_name.as_str());
                                                                        ui.text(format!(
                                                                            "{} · {}×{} · {} 个图层",
                                                                            format_history_time(&task.created_at),
                                                                            task.width,
                                                                            task.height,
                                                                            task.layer_count
                                                                        ))
                                                                        .text_size(11)
                                                                        .text_color(c().subtext)
                                                                        .line_clamp(1);
                                                                        if !task.model.is_empty() {
                                                                            ui.text(format!("模型：{}", task.model))
                                                                                .text_size(10)
                                                                                .text_color(c().subtext.alpha(0.75))
                                                                                .line_clamp(1);
                                                                        }
                                                                    });
                                                                });
                                                            });
                                                        if zone.hovered() {
                                                            ui.set_cursor(cpui::CursorIcon::Pointer);
                                                        }
                                                        if zone.clicked() {
                                                            actions.push(LayerUiAction::OpenHistoryTask(
                                                                task.id.clone(),
                                                            ));
                                                        }
                                                    }
                                                });
                                            });
                                        }
                                    });
                                }
                            }
                        });
                    });
                });
            });

        // 在闭包外写回输入状态，避免闭包内多层嵌套可变借用。
        self.layer_split.split_ratio = layer_split_clamp_ratio(split_ratio, inner_w, handle_w);
        self.layer_split.splitter_dragging = splitter_dragging;
        self.layer_split.source_view = source_view;
        self.layer_split.result_view = result_view;
        self.layer_split.right_tab = right_tab;
        self.layer_split.channel_id = channel_id_val;
        self.layer_split.model = model_val;
        self.layer_split.focus_items = focus_val;
        self.layer_split.sub_hint = sub_hint_val;
        self.layer_split.image_size = image_size_val;
        self.layer_split.target_layers = target_val;
        let mut layer_renamed = false;
        for (i, stack_index) in name_stack_indices.into_iter().enumerate() {
            if let (Some(layer), Some(name)) = (
                self.layer_split.layers.get_mut(stack_index),
                name_inputs.get(i),
            ) && layer.name != *name
            {
                layer.name = name.clone();
                layer_renamed = true;
            }
        }
        if layer_renamed {
            self.mark_layer_split_task_dirty();
        }
        if channel_changed && let Some(channel) = self.layer_split_target_channel() {
            self.layer_split.model = preferred_banana_model(&channel);
        }
        self.ensure_layer_split_defaults();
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

struct LayerSplitTaskRow {
    id: String,
    created_at: String,
    source_name: String,
    width: u32,
    height: u32,
    layer_count: usize,
    model: String,
    thumb: Option<Bitmap>,
    is_current: bool,
}

struct LayerDragSnapshot {
    layer_name: String,
    offset: (i32, i32),
    base_bitmap: Option<Bitmap>,
    layer_bitmap: Bitmap,
}

struct LayerPaneOverlay<'a> {
    bitmap: &'a Bitmap,
    pixel_offset: (i32, i32),
    alt: &'a str,
}

struct LayerPaneSpec<'a> {
    title: &'a str,
    caption: String,
    alt: &'a str,
    aria_label: &'a str,
    bitmap: &'a Bitmap,
    width: f32,
    content_h: f32,
    /// 结果栏在透明区域显示棋盘格，原图栏使用纯色衬底。
    checker: bool,
    /// 单层预览时在标题栏提供「查看合成」返回按钮。
    show_composite_button: bool,
    btn_theme: cpui::Theme,
    /// 主图在画布像素空间的偏移（拖动单层预览时整体平移显示）。
    pixel_offset: (i32, i32),
    /// 拖动图层叠加层（合成预览拖动时：其他可见层底图 + 被拖层按偏移叠加）。
    overlay: Option<LayerPaneOverlay<'a>>,
}

impl Workbench {
    /// 单侧可滚轮缩放、按住拖拽平移的图片预览面板；返回是否点击了「查看合成」。
    /// `editable_layers = true`（右侧分层结果栏）：按住不透明图层像素拖动可移动该图层，
    /// 按住空白 / 透明区域拖动则平移视图。
    fn draw_layer_pane(
        &mut self,
        ui: &mut Ui<'_>,
        spec: LayerPaneSpec<'_>,
        view: &mut LayerPaneView,
        editable_layers: bool,
    ) -> bool {
        const PANE_PAD: f32 = 24.0;
        let mut back_to_composite = false;
        let (bitmap_w, bitmap_h) = spec.bitmap.size();
        let avail_w = (spec.width - PANE_PAD).max(80.0);
        let avail_h = (spec.content_h - PANE_PAD).max(80.0);
        let (fit_w, fit_h) = fit_image_size(spec.bitmap, avail_w, avail_h);
        let zoom = if view.zoom.is_finite() {
            view.zoom.clamp(LAYER_PANE_MIN_ZOOM, LAYER_PANE_MAX_ZOOM)
        } else {
            1.0
        };
        let draw_w = fit_w * zoom;
        let draw_h = fit_h * zoom;
        let scale_x = draw_w / bitmap_w.max(1) as f32;
        let scale_y = draw_h / bitmap_h.max(1) as f32;
        let center = (spec.width * 0.5, spec.content_h * 0.5);
        let left = center.0 - draw_w * 0.5 + view.pan_x;
        let top = center.1 - draw_h * 0.5 + view.pan_y;
        let main_left = left + spec.pixel_offset.0 as f32 * scale_x;
        let main_top = top + spec.pixel_offset.1 as f32 * scale_y;

        ui.column().w(spec.width).h_fill().gap(0).children(|ui| {
            ui.row()
                .w_fill()
                .h(LAYER_SPLIT_PANE_HEADER_H)
                .px(4)
                .items_center()
                .gap(8)
                .children(|ui| {
                    ui.text(spec.title)
                        .font_semibold()
                        .text_size(13)
                        .text_color(c().text);
                    if spec.caption.is_empty() {
                        ui.spacer();
                    } else {
                        ui.text(spec.caption.as_str())
                            .text_size(11)
                            .text_color(c().subtext)
                            .line_clamp(1)
                            .w_fill();
                    }
                    if spec.show_composite_button
                        && ui.with_theme(spec.btn_theme, |ui| {
                            ui.button("查看合成")
                                .small()
                                .ghost()
                                .tooltip("返回所有可见图层的合成结果预览")
                                .clicked()
                        })
                    {
                        back_to_composite = true;
                    }
                    ui.text(format!("{}%", (zoom * 100.0).round() as i32))
                        .text_size(11)
                        .text_color(c().subtext);
                    if ui.with_theme(spec.btn_theme, |ui| {
                        ui.button("重置视图")
                            .small()
                            .ghost()
                            .tooltip("恢复适配窗口的 100% 视图并清除平移")
                            .clicked()
                    }) {
                        view.reset();
                    }
                });

            let stack_width = spec.width.max(1.0);
            let stack_height = spec.content_h.max(1.0);
            let checker = spec.checker;
            ui.stack()
                .w(stack_width)
                .h(stack_height)
                .rounded(10)
                .bg(c().surface)
                .border(1, c().border)
                .overflow_hidden()
                .children(|ui| {
                    ui.canvas(Sizing::FILL, Sizing::FILL)
                        .pointer_events_none()
                        .paint(move |p| {
                            let (w, h) = p.size();
                            if checker {
                                let dark = c().checker_a;
                                let light = c().checker_b;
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
                            } else {
                                p.rect(Rect::new(0.0, 0.0, w, h), c().image_well);
                                p.opaque();
                            }
                        });
                    ui.image(spec.bitmap)
                        .absolute()
                        .left(main_left)
                        .top(main_top)
                        .size(draw_w, draw_h)
                        .alt(spec.alt);
                    if let Some(overlay) = &spec.overlay {
                        let overlay_left = left + overlay.pixel_offset.0 as f32 * scale_x;
                        let overlay_top = top + overlay.pixel_offset.1 as f32 * scale_y;
                        ui.image(overlay.bitmap)
                            .absolute()
                            .left(overlay_left)
                            .top(overlay_top)
                            .size(draw_w, draw_h)
                            .alt(overlay.alt);
                    }
                    let response = ui
                        .canvas(Sizing::FILL, Sizing::FILL)
                        .aria_label(spec.aria_label)
                        .paint(|_| {});
                    let pinch = ui.pinch_on(&response);
                    let (pointer, scroll, pressed, down, released, cancel) = {
                        let input = ui.input();
                        (
                            input.pointer,
                            input.scroll,
                            input.pressed,
                            input.down,
                            input.released,
                            input.cancel,
                        )
                    };
                    let rect = response.rect();
                    let hovered = response.hovered();
                    let local_pointer = pointer.map(|(x, y)| (x - rect.x, y - rect.y));
                    let layer_drag_active =
                        editable_layers && self.layer_split.layer_drag.is_some();
                    if layer_drag_active {
                        if released || cancel || !down {
                            self.finish_layer_split_drag();
                        } else if let Some(pointer) = pointer {
                            self.update_layer_split_drag(pointer, scale_x, scale_y);
                            ui.set_cursor(cpui::CursorIcon::Grabbing);
                        }
                    } else {
                        if hovered && let Some(local) = local_pointer {
                            if let Some(pinch) =
                                pinch.filter(|p| p.factor.is_finite() && p.factor > 0.0)
                            {
                                view.zoom_about(pinch.center, center, pinch.factor);
                            } else if scroll.abs() > 0.01 {
                                let factor = (-scroll * 0.0012_f32).exp().clamp(0.85, 1.18);
                                view.zoom_about(local, center, factor);
                            }
                        }
                        let pixel_at = |local: (f32, f32)| {
                            ((local.0 - left) / scale_x, (local.1 - top) / scale_y)
                        };
                        let in_bitmap = |pixel: (f32, f32)| {
                            pixel.0 >= 0.0
                                && pixel.1 >= 0.0
                                && pixel.0 < bitmap_w as f32
                                && pixel.1 < bitmap_h as f32
                        };
                        let hovering_layer = editable_layers
                            && hovered
                            && local_pointer.is_some_and(|local| {
                                let pixel = pixel_at(local);
                                in_bitmap(pixel) && self.layer_split_hit_layer_id(pixel).is_some()
                            });
                        let mut started_layer_drag = false;
                        if editable_layers
                            && pressed
                            && hovered
                            && let Some(pointer) = pointer
                            && let Some(local) = local_pointer
                        {
                            let pixel = pixel_at(local);
                            if in_bitmap(pixel) && self.begin_layer_split_drag(pointer, pixel) {
                                started_layer_drag = true;
                                ui.set_cursor(cpui::CursorIcon::Grabbing);
                            }
                        }
                        if !started_layer_drag {
                            if view.dragging {
                                if released || cancel || !down {
                                    view.dragging = false;
                                } else if let Some(pointer) = pointer {
                                    view.pan_x =
                                        view.pan_origin.0 + (pointer.0 - view.drag_origin.0);
                                    view.pan_y =
                                        view.pan_origin.1 + (pointer.1 - view.drag_origin.1);
                                }
                            } else if pressed
                                && hovered
                                && let Some(pointer) = pointer
                            {
                                view.dragging = true;
                                view.drag_origin = pointer;
                                view.pan_origin = (view.pan_x, view.pan_y);
                            }
                            if view.dragging {
                                ui.set_cursor(cpui::CursorIcon::Grabbing);
                            } else if hovered {
                                ui.set_cursor(if hovering_layer {
                                    cpui::CursorIcon::Move
                                } else {
                                    cpui::CursorIcon::Grab
                                });
                            }
                        }
                    }
                });
        });
        back_to_composite
    }
}

/// 左下角状态提示条的语义色调。
#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusTone {
    Neutral,
    Busy,
    Success,
    Warning,
}

/// 按状态文案归类色调：失败类为警告、完成/导出/移动类为成功，其余保持中性说明。
fn layer_split_status_tone(text: &str) -> StatusTone {
    if text.contains("失败")
        || text.contains("错误")
        || text.contains("中断")
        || text.contains("超时")
        || text.contains("无效")
    {
        StatusTone::Warning
    } else if text.contains("完成")
        || text.contains("已导出")
        || text.contains("已移动")
        || text.contains("已撤销")
        || text.contains("已把")
        || text.contains("已载入")
        || text.contains("已恢复")
    {
        StatusTone::Success
    } else {
        StatusTone::Neutral
    }
}
