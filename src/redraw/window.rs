use cpui::Color;
use cpui::IconName;
use cpui::Key;
use cpui::Rect;
use cpui::Sizing;
use cpui::Ui;
use std::path::Path;

use crate::app::state::Workbench;
use crate::redraw::LocalRedrawColor;
use crate::redraw::LocalRedrawMode;
use crate::redraw::LocalRedrawTool;
use crate::redraw::redraw_color_swatch;
use crate::redraw::redraw_mode_tabs;
use crate::redraw::redraw_tool_button;
use crate::theme::ACCENT;
use crate::theme::BG;
use crate::theme::BORDER;
use crate::theme::MUTED;
use crate::theme::PANEL;
use crate::theme::SETTINGS_DIVIDER;
use crate::theme::SUBTEXT;
use crate::theme::SURFACE;
use crate::theme::TEXT;
use crate::theme::WARNING_COLOR;
use crate::theme::page_input_theme;
use crate::util::fit_image_size;

impl Workbench {
    pub(crate) fn draw_local_redraw_window(&mut self, ui: &mut Ui<'_>) {
        if !self.show_local_redraw {
            ui.close_window();
            return;
        }
        if ui.key_pressed(Key::Escape) {
            self.show_local_redraw = false;
            self.local_redraw_drawing = false;
            ui.close_window();
            return;
        }
        let Some(bitmap) = self.local_redraw_bitmap.clone() else {
            self.show_local_redraw = false;
            ui.close_window();
            return;
        };
        let (bw, bh) = bitmap.size();
        let (win_w, win_h) = ui.window_size();
        let is_local_title = self.local_redraw_mode == LocalRedrawMode::Local;
        ui.set_title(if is_local_title {
            "局部重绘"
        } else {
            "整图重绘"
        });
        let panel_w = win_w.max(880.0);
        let panel_h = win_h.max(620.0);
        let footer_h = 72.0;
        let meta_h = 44.0;
        let body_h = (panel_h - footer_h - 1.0).max(300.0);
        let controls_w = (panel_w * 0.28).clamp(340.0, 380.0);
        let left_w = (panel_w - controls_w - 1.0).max(360.0);
        let stage_box_h = (body_h - meta_h).max(240.0);
        let stage_w = (left_w - 40.0).max(200.0);
        let stage_h = (stage_box_h - 18.0).max(200.0);
        let (image_w, image_h) = fit_image_size(
            &bitmap,
            (stage_w - 56.0).max(120.0),
            (stage_h - 56.0).max(120.0),
        );
        let image_rect = Rect::new(
            (stage_w - image_w) * 0.5,
            (stage_h - image_h) * 0.5,
            image_w,
            image_h,
        );
        let initial_local = self.local_redraw_mode == LocalRedrawMode::Local;
        let overlay = if initial_local {
            self.local_redraw_overlay.clone()
        } else {
            None
        };
        let has_selection = self.local_redraw_has_selection();
        let prompt_ready = !self.local_redraw_prompt.trim().is_empty();
        let can_submit = !self.generation_busy && prompt_ready && (!initial_local || has_selection);
        let lacks_mask = self.local_redraw_protocol_lacks_mask();
        let mut model_choices = self.local_redraw_model_choices();
        if !model_choices
            .iter()
            .any(|(value, _)| value == &self.local_redraw_model)
            && !self.local_redraw_model.is_empty()
        {
            model_choices.push((
                self.local_redraw_model.clone(),
                self.local_redraw_model.clone(),
            ));
        }
        let node_title = self
            .canvas_scene
            .primary()
            .map(|node| node.title.clone())
            .unwrap_or_default();
        let file_label = if Path::new(&node_title).extension().is_some() {
            node_title
        } else {
            self.selected_canvas_asset_path()
                .and_then(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                })
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| {
                    if node_title.is_empty() {
                        "当前图片.png".into()
                    } else {
                        format!("{node_title}.png")
                    }
                })
        };
        let pointer = ui.input().pointer;
        let brush_radius_px =
            self.local_redraw_brush_size * 0.5 * (image_rect.w / bw.max(1) as f32);
        let mut interaction = None;
        let mut close_requested = false;
        let mut confirm_requested = false;
        let mut undo_requested = false;
        let mut redo_requested = false;
        let mut clear_requested = false;

        ui.column().w_fill().h_fill().gap(0).bg(BG).children(|ui| {
                ui.row().w_fill().h_fill().gap(0).children(|ui| {
                            ui.column()
                                .w(left_w)
                                .h_fill()
                                .gap(0)
                                .bg(SURFACE)
                                .children(|ui| {
                                    ui.row()
                                        .w_fill()
                                        .h(meta_h)
                                        .px(22)
                                        .gap(12)
                                        .items_center()
                                        .children(|ui| {
                                            ui.text(&file_label)
                                                .text_size(13)
                                                .text_color(SUBTEXT)
                                                .line_clamp(1)
                                                .w_fill();
                                            ui.text(format!("{bw} × {bh}"))
                                                .text_size(13)
                                                .text_color(SUBTEXT);
                                        });
                                    ui.column()
                                        .w_fill()
                                        .h(stage_box_h)
                                        .px(20)
                                        .pb(18)
                                        .children(|ui| {
                                            ui.stack()
                                                .w(stage_w)
                                                .h(stage_h)
                                                .rounded(10)
                                                .bg(BG)
                                                .overflow_hidden()
                                                .children(|ui| {
                                                    ui.canvas(Sizing::FILL, Sizing::FILL)
                                                        .pointer_events_none()
                                                        .paint(|p| {
                                                            let (w, h) = p.size();
                                                            p.rect(Rect::new(0.0, 0.0, w, h), BG);
                                                            p.opaque();
                                                            let step = 20.0;
                                                            let mut x = step * 0.5;
                                                            while x < w {
                                                                let mut y = step * 0.5;
                                                                while y < h {
                                                                    p.rect(
                                                                        Rect::new(
                                                                            x - 0.75,
                                                                            y - 0.75,
                                                                            1.5,
                                                                            1.5,
                                                                        ),
                                                                        Color::hex(0x282A35),
                                                                    );
                                                                    y += step;
                                                                }
                                                                x += step;
                                                            }
                                                        });
                                                    ui.image(&bitmap)
                                                        .absolute()
                                                        .left(image_rect.x)
                                                        .top(image_rect.y)
                                                        .size(image_rect.w, image_rect.h)
                                                        .alt(&file_label);
                                                    if let Some(overlay) = &overlay {
                                                        ui.image(overlay)
                                                            .absolute()
                                                            .left(image_rect.x)
                                                            .top(image_rect.y)
                                                            .size(image_rect.w, image_rect.h)
                                                            .alt("局部重绘选区");
                                                    }
                                                    let response = ui
                                                        .canvas(Sizing::FILL, Sizing::FILL)
                                                        .aria_label("重绘涂抹区域")
                                                        .paint(|p| {
                                                            if initial_local
                                                                && let Some((px, py)) = pointer
                                                            {
                                                                let rect = p.response().rect();
                                                                let lx = px - rect.x;
                                                                let ly = py - rect.y;
                                                                if image_rect.contains(lx, ly) {
                                                                    let r = brush_radius_px.clamp(
                                                                        1.5,
                                                                        image_rect.w.min(image_rect.h)
                                                                            * 0.5,
                                                                    );
                                                                    p.circle(
                                                                        (lx, ly),
                                                                        r,
                                                                        1.8,
                                                                        Color::hex(0x111216)
                                                                            .alpha(0.78),
                                                                    );
                                                                    p.circle(
                                                                        (lx, ly),
                                                                        (r - 1.5).max(1.0),
                                                                        1.0,
                                                                        Color::hex(0xFFFFFF)
                                                                            .alpha(0.88),
                                                                    );
                                                                }
                                                            }
                                                        });
                                                    interaction = Some(response);
                                                });
                                        });
                                });
                            ui.column().w(1).h_fill().bg(SETTINGS_DIVIDER);
                            ui.column()
                                .w(controls_w)
                                .h_fill()
                                .p(22)
                                .gap(14)
                                .bg(SURFACE)
                                .children(|ui| {
                                    if redraw_mode_tabs(ui, &mut self.local_redraw_mode) {
                                        self.local_redraw_drawing = false;
                                        self.local_redraw_last_point = None;
                                    }
                                    let is_local = self.local_redraw_mode == LocalRedrawMode::Local;
                                    if is_local {
                                        ui.row()
                                            .w_fill()
                                            .h(38)
                                            .gap(8)
                                            .items_center()
                                            .children(|ui| {
                                                if redraw_tool_button(
                                                    ui,
                                                    IconName::Brush,
                                                    "画笔",
                                                    self.local_redraw_tool == LocalRedrawTool::Brush,
                                                ) {
                                                    self.local_redraw_tool = LocalRedrawTool::Brush;
                                                }
                                                if redraw_tool_button(
                                                    ui,
                                                    IconName::Eraser,
                                                    "橡皮擦",
                                                    self.local_redraw_tool == LocalRedrawTool::Eraser,
                                                ) {
                                                    self.local_redraw_tool = LocalRedrawTool::Eraser;
                                                }
                                                ui.row()
                                                    .ml(4)
                                                    .gap(6)
                                                    .items_center()
                                                    .children(|ui| {
                                                        if redraw_color_swatch(
                                                            ui,
                                                            LocalRedrawColor::Red,
                                                            self.local_redraw_color
                                                                == LocalRedrawColor::Red,
                                                        ) {
                                                            self.local_redraw_color =
                                                                LocalRedrawColor::Red;
                                                        }
                                                        if redraw_color_swatch(
                                                            ui,
                                                            LocalRedrawColor::Green,
                                                            self.local_redraw_color
                                                                == LocalRedrawColor::Green,
                                                        ) {
                                                            self.local_redraw_color =
                                                                LocalRedrawColor::Green;
                                                        }
                                                    });
                                            });
                                        ui.column().w_fill().gap(4).children(|ui| {
                                            ui.row().w_fill().items_center().children(|ui| {
                                                ui.text("笔刷大小").text_size(13).text_color(TEXT);
                                                ui.spacer();
                                                ui.text(format!(
                                                    "{:.0} px",
                                                    self.local_redraw_brush_size
                                                ))
                                                .text_size(12)
                                                .text_color(SUBTEXT);
                                            });
                                            ui.slider(&mut self.local_redraw_brush_size, 8.0..=200.0)
                                                .step(1.0)
                                                .w_fill();
                                        });
                                        let mut action_theme = ui.theme();
                                        action_theme.surface = PANEL;
                                        action_theme.muted = MUTED;
                                        action_theme.border_strong = BORDER;
                                        action_theme.foreground = TEXT;
                                        action_theme.radius = 8.0;
                                        action_theme.control_height = 34.0;
                                        action_theme.font_size = 13.0;
                                        action_theme.spacing = 5.0;
                                        ui.with_theme(action_theme, |ui| {
                                            ui.row().w_fill().gap(8).children(|ui| {
                                                if ui
                                                    .button("撤销")
                                                    .icon(IconName::Undo)
                                                    .outline()
                                                    .w_fill()
                                                    .tooltip("撤销上一步涂抹（⌘Z / Ctrl+Z）")
                                                    .disabled(self.local_redraw_undo.is_empty())
                                                    .clicked()
                                                {
                                                    undo_requested = true;
                                                }
                                                if ui
                                                    .button("重做")
                                                    .icon(IconName::Redo)
                                                    .outline()
                                                    .w_fill()
                                                    .tooltip("重做笔画（⌘⇧Z / Ctrl+Y）")
                                                    .disabled(self.local_redraw_redo.is_empty())
                                                    .clicked()
                                                {
                                                    redo_requested = true;
                                                }
                                                if ui
                                                    .button("清除")
                                                    .icon(IconName::Trash)
                                                    .outline()
                                                    .w_fill()
                                                    .tooltip("清除全部涂抹标记")
                                                    .disabled(!has_selection)
                                                    .clicked()
                                                {
                                                    clear_requested = true;
                                                }
                                            });
                                        });
                                    } else {
                                        ui.column()
                                            .w_fill()
                                            .p(12)
                                            .gap(4)
                                            .rounded(8)
                                            .bg(PANEL)
                                            .border(1, BORDER)
                                            .children(|ui| {
                                                ui.text("整图重绘")
                                                    .text_size(13)
                                                    .font_semibold()
                                                    .text_color(TEXT);
                                                ui.text("无需涂抹蒙版，在保持画面构图的基础上按修改要求重新生成整张图片。")
                                                    .text_size(12)
                                                    .text_color(SUBTEXT);
                                            });
                                    }

                                    ui.column().w_fill().gap(8).children(|ui| {
                                        ui.text("模型").text_size(13).text_color(TEXT);
                                        let mut select_theme = page_input_theme(ui.theme());
                                        select_theme.surface = PANEL;
                                        select_theme.border = BORDER;
                                        select_theme.control_height = 38.0;
                                        select_theme.font_size = 13.0;
                                        ui.with_theme(select_theme, |ui| {
                                            ui.select(
                                                &mut self.local_redraw_model,
                                                &model_choices,
                                            )
                                            .w_fill();
                                        });
                                    });

                                    ui.column().w_fill().gap(8).children(|ui| {
                                        ui.text("修改要求").text_size(13).text_color(TEXT);
                                        let mut input_theme = page_input_theme(ui.theme());
                                        input_theme.surface = PANEL;
                                        input_theme.border = BORDER;
                                        input_theme.font_size = 13.0;
                                        ui.with_theme(input_theme, |ui| {
                                            ui.textarea(&mut self.local_redraw_prompt)
                                                .placeholder(if is_local {
                                                    "例如，把涂抹区域的草莓换成蓝莓"
                                                } else {
                                                    "例如，改成黄昏暖光氛围，保留主体与构图"
                                                })
                                                .multiline(5)
                                                .w_fill();
                                        });
                                    });

                                    ui.column().w_fill().gap(6).children(|ui| {
                                        ui.text(if is_local {
                                            "涂抹要修改的区域，再输入提示词。标记颜色仅用于预览。请选择支持蒙版编辑的模型。"
                                        } else {
                                            "直接基于原图生成，不使用蒙版。描述想要的风格、光影或细节变化即可。"
                                        })
                                        .text_size(12)
                                        .text_color(SUBTEXT);
                                        if is_local && lacks_mask {
                                            ui.text("当前模型为 Gemini 接口，不支持蒙版编辑，请切换 OpenAI 兼容模型。")
                                                .text_size(12)
                                                .text_color(WARNING_COLOR);
                                        }
                                        if self.generation_busy {
                                            ui.text("正在生成中，请稍候…")
                                                .text_size(12)
                                                .text_color(ACCENT);
                                        }
                                    });
                                });
                        });
                        ui.column().w_fill().h(1).bg(SETTINGS_DIVIDER);
                        ui.row()
                            .w_fill()
                            .h(footer_h)
                            .px(24)
                            .items_center()
                            .bg(SURFACE)
                            .children(|ui| {
                                ui.spacer();
                                ui.row().gap(12).items_center().children(|ui| {
                                    let mut button_theme = ui.theme();
                                    button_theme.control_height = 38.0;
                                    button_theme.radius = 8.0;
                                    button_theme.font_size = 13.0;
                                    button_theme.surface = PANEL;
                                    button_theme.muted = MUTED;
                                    button_theme.border_strong = BORDER;
                                    button_theme.foreground = TEXT;
                                    if ui.with_theme(button_theme, |ui| {
                                        ui.button("取消").outline().w(88).clicked()
                                    }) {
                                        close_requested = true;
                                    }
                                    if ui.with_theme(button_theme, |ui| {
                                        ui.button("确认并生成")
                                            .icon(IconName::Sparkle)
                                            .primary()
                                            .w(152)
                                            .disabled(!can_submit)
                                            .clicked()
                                    }) {
                                        confirm_requested = true;
                                    }
                                });
                            });
            });

        if close_requested {
            self.show_local_redraw = false;
            self.local_redraw_drawing = false;
            ui.close_window();
            return;
        }
        if self.local_redraw_mode == LocalRedrawMode::Local {
            if ui.key_pressed(Key::Undo) {
                undo_requested = true;
            }
            if ui.key_pressed(Key::Redo) {
                redo_requested = true;
            }
        }
        if undo_requested {
            self.undo_local_redraw();
        }
        if redo_requested {
            self.redo_local_redraw();
        }
        if clear_requested {
            self.clear_local_redraw();
        }
        if self.local_redraw_mode == LocalRedrawMode::Local
            && let Some(response) = interaction
        {
            self.local_redraw_pointer(ui, response, image_rect);
        }
        if confirm_requested {
            self.submit_local_redraw(ui);
        }
    }

    pub(crate) fn local_redraw_pointer(
        &mut self,
        ui: &mut Ui<'_>,
        response: cpui::Response,
        image_rect: Rect,
    ) {
        let input = ui.input();
        let to_local = |(x, y): (f32, f32)| (x - response.rect().x, y - response.rect().y);
        let inside = input
            .pointer
            .map(to_local)
            .is_some_and(|(x, y)| image_rect.contains(x, y));
        if input.pressed && response.hovered() && inside {
            self.save_local_redraw_snapshot();
            self.local_redraw_drawing = true;
            self.local_redraw_last_point = input.pointer.map(to_local);
            if let Some(point) = self.local_redraw_last_point {
                self.apply_local_redraw_line(point, point, image_rect);
            }
        } else if self.local_redraw_drawing
            && input.down
            && let Some(raw) = input.pointer.map(to_local)
        {
            let point = (
                raw.0
                    .clamp(image_rect.x, (image_rect.right() - 0.01).max(image_rect.x)),
                raw.1
                    .clamp(image_rect.y, (image_rect.bottom() - 0.01).max(image_rect.y)),
            );
            let from = self.local_redraw_last_point.unwrap_or(point);
            self.apply_local_redraw_line(from, point, image_rect);
            self.local_redraw_last_point = Some(point);
        }
        if self.local_redraw_drawing && (input.released || input.cancel || !input.down) {
            self.local_redraw_drawing = false;
            self.local_redraw_last_point = None;
        }
        if (response.hovered() && inside) || self.local_redraw_drawing {
            ui.set_cursor(cpui::CursorIcon::Crosshair);
        }
    }

    pub(crate) fn submit_local_redraw(&mut self, ui: &mut Ui<'_>) {
        let (reference, mask, channel) = match self.prepare_local_redraw_submission() {
            Ok(parts) => parts,
            Err(message) => {
                ui.toast(message).warning();
                return;
            }
        };
        ui.close_window();
        let model = self.local_redraw_model.trim().to_string();
        let model_override = (!model.is_empty()).then_some(model);
        self.start_generation_with_options(Some(reference), mask, Some(channel), model_override);
        if let Some(note) = &self.generation_status {
            ui.toast(note).key("canvas-local-redraw");
        }
    }
}
