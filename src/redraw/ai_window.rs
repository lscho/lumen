use cpui::IconName;
use cpui::Key;
use cpui::Ui;

use crate::app::state::Workbench;
use crate::canvas::CanvasAi;
use crate::studio::ratio::size_display_text;
use crate::theme::c;
use crate::theme::dialog_button_theme;
use crate::theme::dialog_input_theme;
use crate::util::fit_image_size;

impl Workbench {
    pub(crate) fn draw_canvas_ai_window(&mut self, ui: &mut Ui<'_>) {
        if !self.show_canvas_ai {
            ui.close_window();
            return;
        }
        self.normalize_model_for_channel();
        let op = self.canvas_ai;
        let generate = op == CanvasAi::Generate;
        ui.set_title(op.label());
        if ui.key_pressed(Key::Escape) {
            self.show_canvas_ai = false;
            ui.close_window();
            return;
        }

        let mut cancel = false;
        let mut submit = false;
        let can_submit =
            !self.generation_busy && (!generate || !self.canvas_prompt.trim().is_empty());

        let input_theme = dialog_input_theme(ui.theme());
        let button_theme = dialog_button_theme(ui.theme());
        ui.column()
            .w_fill()
            .h_fill()
            .p(20)
            .gap(12)
            .bg(c().surface)
            .children(|ui| {
                if !generate
                    && let Some(node) = self.canvas_scene.primary()
                    && let Some(bitmap) = self.canvas_bitmap(node)
                {
                    ui.row().w_fill().items_center().gap(10).children(|ui| {
                        let (w, h) = fit_image_size(bitmap, 56.0, 48.0);
                        ui.image(bitmap).size(w, h);
                        ui.text(&node.title)
                            .text_color(c().text)
                            .line_clamp(1)
                            .w_fill();
                    });
                }
                ui.text(format!(
                    "{}  ·  {}  ·  {} 张",
                    self.model,
                    size_display_text(&self.size),
                    self.quantity_count()
                ))
                .text_color(c().subtext)
                .text_size(12);
                ui.with_theme(input_theme, |ui| {
                    ui.textarea(&mut self.canvas_prompt)
                        .placeholder(if generate {
                            "描述要生成的图片"
                        } else {
                            "描述想修改的内容"
                        })
                        .multiline(4)
                        .autofocus()
                        .w_fill();
                });
                if !generate {
                    ui.row().gap(6).children(|ui| {
                        for (label, text) in [
                            ("月光氛围", "把海面改成月光氛围，保留灯塔与构图"),
                            ("电影感", "改成电影感光影与色调，细节丰富"),
                        ] {
                            if ui.with_theme(button_theme, |ui| {
                                ui.button(label).outline().small().clicked()
                            }) {
                                self.canvas_prompt = text.into();
                            }
                        }
                    });
                }
                ui.spacer();
                ui.row().w_fill().justify_end().gap(10).children(|ui| {
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("取消").outline().w(88).clicked()
                    }) {
                        cancel = true;
                    }
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("开始生成")
                            .icon(IconName::Sparkle)
                            .primary()
                            .w(124)
                            .disabled(!can_submit)
                            .clicked()
                    }) {
                        submit = true;
                    }
                });
            });

        if cancel {
            self.show_canvas_ai = false;
            ui.close_window();
            return;
        }
        if submit && can_submit {
            let instruction = self.canvas_prompt.trim();
            let reference = if generate {
                None
            } else {
                self.selected_canvas_asset_path()
            };
            if !generate && reference.as_ref().is_none_or(|p| !p.is_file()) {
                ui.toast("找不到原图，请重新导入").warning();
                return;
            }
            self.prompt = match op {
                CanvasAi::Generate => instruction.to_owned(),
                CanvasAi::Expand => {
                    format!("扩展画面，保持主体与风格，自然延展环境细节。{instruction}")
                }
                CanvasAi::Redraw => format!("在保持构图的前提下重绘图片。{instruction}"),
                CanvasAi::LocalRedraw => format!("局部重绘选区：{instruction}"),
                CanvasAi::Variation if instruction.is_empty() => {
                    "生成这张图片的一个创意变体".into()
                }
                CanvasAi::Variation => instruction.to_owned(),
            };
            self.generation_mode = i32::from(!generate);
            self.start_generation_with_reference(reference);
            self.show_canvas_ai = false;
            ui.close_window();
        }
    }
}
