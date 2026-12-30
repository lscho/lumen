use cpui::Color;
use cpui::IconName;
use cpui::Rect;
use cpui::Sizing;
use cpui::Ui;

use crate::app::state::Workbench;
use crate::canvas::CANVAS_LAYER_MOVES;
use crate::canvas::CanvasAction;
use crate::canvas::CanvasDrag;
use crate::canvas::CanvasNode;
use crate::canvas::canvas_marquee;
use crate::canvas::toolbar::canvas_icon;
use crate::theme::ACCENT;
use crate::theme::BG;
use crate::theme::BORDER;
use crate::theme::SUBTEXT;
use crate::theme::SURFACE;
use crate::theme::TEXT;
use crate::theme::canvas_bar_theme;
use crate::util::short_label;

pub(crate) fn canvas_outline(p: &mut cpui::Painter<'_>, r: Rect, thickness: f32, color: Color) {
    let corners = [
        (r.x, r.y),
        (r.right(), r.y),
        (r.right(), r.bottom()),
        (r.x, r.bottom()),
        (r.x, r.y),
    ];
    for edge in corners.windows(2) {
        p.line(edge[0], edge[1], thickness, color);
    }
}

impl Workbench {
    pub(crate) fn draw_canvas(&mut self, ui: &mut Ui<'_>) {
        self.refresh_canvas_bitmap_cache();
        let blocked = self.show_local_redraw
            || self.show_project_form
            || self.show_canvas_ai
            || self.pending_delete.is_some();
        if !blocked {
            self.poll_canvas_files(ui);
        }
        ui.stack()
            .w_fill()
            .h_fill()
            .overflow_hidden()
            .children(|ui| {
                let surface = self.draw_canvas_surface(ui);
                let view = (surface.rect().w, surface.rect().h);
                if view.0 <= 0.0 || view.1 <= 0.0 {
                    return;
                }
                if !blocked {
                    self.canvas_pointer(ui, surface, view);
                }
                ui.with_theme(canvas_bar_theme(ui.theme()), |ui| {
                    let mut action = None;
                    let context_open = ui.key("canvas-menu", |ui| {
                        ui.context_menu(&surface)
                            .children(|ui| {
                                action = self.canvas_menu(ui);
                            })
                            .is_some()
                    });
                    self.draw_canvas_view_controls(ui, view);
                    let dock_open = self.draw_canvas_dock(ui, view, &mut action);
                    if !context_open && !dock_open && self.canvas_drag.is_none() {
                        ui.key("selection-bar", |ui| {
                            self.draw_canvas_selection_bar(ui, view, &mut action)
                        });
                    }
                    if !blocked && self.canvas_drag.is_none() {
                        if action.is_none() && !context_open && !dock_open {
                            action = self.canvas_shortcuts(ui);
                        }
                        if let Some(action) = action {
                            self.perform_canvas_ui_action(ui, action);
                        }
                    }
                });
            });
    }

    pub(crate) fn draw_canvas_surface(&self, ui: &mut Ui<'_>) -> cpui::Response {
        let background = ui
            .canvas(Sizing::FILL, Sizing::FILL)
            .pointer_events_none()
            .paint(|p| {
                let (w, h) = p.size();
                p.rect(Rect::new(0.0, 0.0, w, h), BG);
                p.opaque();
                let mut step = 26.0 * self.canvas_zoom;
                while step < 17.0 {
                    step *= 2.0;
                }
                let mut x = (w * 0.5 + self.canvas_pan.0).rem_euclid(step);
                let y0 = (h * 0.5 + self.canvas_pan.1).rem_euclid(step);
                while x < w {
                    let mut y = y0;
                    while y < h {
                        p.rect(
                            Rect::new(x - 0.75, y - 0.75, 1.5, 1.5),
                            Color::hex(0x252731),
                        );
                        y += step;
                    }
                    x += step;
                }
                if self.canvas_scene.nodes.is_empty() {
                    let msg = "拖入图片，或从底部工具栏开始创作";
                    let font = cpui::Font::ui(14.0);
                    p.icon(
                        IconName::Image,
                        Rect::new(w * 0.5 - 16.0, h * 0.5 - 42.0, 32.0, 32.0),
                        SUBTEXT,
                    );
                    p.text(
                        font,
                        ((w - p.measure(font, msg)) * 0.5, h * 0.5 + 6.0),
                        msg,
                        SUBTEXT,
                    );
                }
            });
        let view = (background.rect().w, background.rect().h);
        let viewport = Rect::new(0.0, 0.0, view.0, view.1);
        for node in &self.canvas_scene.nodes {
            let r = self.canvas_node_rect(view, node);
            let visible = viewport.intersect(r);
            if visible.w == 0.0 || visible.h == 0.0 {
                continue;
            }
            ui.key(&node.id, |ui| {
                if !node.collapsed
                    && let Some(bitmap) = self.canvas_bitmap(node)
                {
                    ui.image(bitmap)
                        .alt(&node.title)
                        .absolute()
                        .left(r.x)
                        .top(r.y)
                        .size(r.w, r.h);
                } else {
                    ui.row()
                        .absolute()
                        .left(r.x)
                        .top(r.y)
                        .size(r.w, r.h)
                        .bg(SURFACE)
                        .border(1, BORDER)
                        .overflow_hidden()
                        .px(8)
                        .gap(6)
                        .items_center()
                        .children(|ui| {
                            ui.icon(if node.collapsed {
                                IconName::Layers
                            } else {
                                IconName::Warning
                            })
                            .text_color(SUBTEXT);
                            ui.text(if node.collapsed {
                                &node.title
                            } else {
                                "图片不可用"
                            })
                            .text_size(12)
                            .text_color(TEXT)
                            .line_clamp(1)
                            .w_fill();
                        });
                }
            });
        }
        // 透明交互层在位图之上。工具条及弹层在其后声明，按钮间的空隙也不会把点击传给图片。
        ui.canvas(Sizing::FILL, Sizing::FILL)
            .aria_label("无限画布")
            .paint(|p| {
                for node in self.canvas_scene.selection() {
                    let r = self.canvas_node_rect(view, node);
                    canvas_outline(p, r.inset(-1.0, -1.0), 2.0, ACCENT);
                    if !node.collapsed && r.w >= 64.0 && r.y > 24.0 {
                        self.paint_canvas_caption(p, node, r);
                    }
                }
                if let Some((x, y)) = self.canvas_resize_handle(view) {
                    p.rounded(Rect::new(x - 6.0, y - 6.0, 12.0, 12.0), 6.0, BG);
                    p.rounded(Rect::new(x - 4.5, y - 4.5, 9.0, 9.0), 4.5, ACCENT);
                }
                if let Some(CanvasDrag::Marquee { start, end, .. }) = self.canvas_drag {
                    let r = canvas_marquee(start, end);
                    p.rect(r, ACCENT.alpha(0.12));
                    canvas_outline(p, r, 1.0, ACCENT);
                }
            })
    }

    pub(crate) fn paint_canvas_caption(
        &self,
        p: &mut cpui::Painter<'_>,
        node: &CanvasNode,
        r: Rect,
    ) {
        let font = cpui::Font::ui(12.0);
        let y = r.y - 23.0;
        let mut available = r.w - 24.0;
        if let Some(bitmap) = self.canvas_bitmap(node) {
            let (w, h) = bitmap.size();
            let size = format!("{w} × {h}");
            let width = p.measure(font, &size);
            if available >= width + 50.0 {
                p.text(font, (r.right() - width - 2.0, y), size, ACCENT);
                available -= width + 10.0;
            }
        }
        let mut label = short_label(&node.title, 48);
        if p.measure(font, &label) > available {
            while !label.is_empty() && p.measure(font, &label) + 12.0 > available {
                label.pop();
            }
            label.push('…');
        }
        p.icon(IconName::Image, Rect::new(r.x + 1.0, y, 14.0, 14.0), ACCENT);
        p.text(font, (r.x + 20.0, y), label, ACCENT);
    }

    pub(crate) fn draw_canvas_layers(
        &mut self,
        ui: &mut Ui<'_>,
        action: &mut Option<CanvasAction>,
    ) {
        ui.row().w_fill().items_center().children(|ui| {
            ui.text("图层").font_semibold().text_color(TEXT);
            ui.spacer();
            if canvas_icon(ui, IconName::Close, "关闭图层", true).clicked() {
                ui.close_popover();
            }
        });
        let count = self.canvas_scene.nodes.len();
        let mut select = None;
        ui.scroll()
            .w_fill()
            .h((count.clamp(1, 8) * 36) as f32)
            .gap(2)
            .children(|ui| {
                if count == 0 {
                    ui.text("暂无图层").text_size(13).text_color(SUBTEXT);
                }
                for node in self.canvas_scene.nodes.iter().rev() {
                    ui.key(&node.id, |ui| {
                        let active = self.canvas_scene.selected_ids.contains(&node.id);
                        let variant = if active {
                            cpui::ButtonVariant::Secondary
                        } else {
                            cpui::ButtonVariant::Ghost
                        };
                        if ui
                            .button(short_label(&node.title, 13))
                            .w_fill()
                            .variant(variant)
                            .icon(if node.collapsed {
                                IconName::Layers
                            } else {
                                IconName::Image
                            })
                            .clicked()
                        {
                            select = Some(node.id.clone());
                        }
                    });
                }
            });
        if let Some(id) = select {
            self.canvas_scene.set_selection_id(&id);
            self.sync_canvas_scene();
        }
        ui.separator();
        ui.row()
            .w_fill()
            .justify_between()
            .items_center()
            .children(|ui| {
                for (dir, icon, label) in CANVAS_LAYER_MOVES {
                    if canvas_icon(ui, icon, label, self.canvas_scene.can_move(dir)).clicked() {
                        *action = Some(CanvasAction::Move(dir));
                    }
                }
                if canvas_icon(
                    ui,
                    IconName::Trash,
                    "删除选中图层",
                    self.canvas_scene.primary().is_some(),
                )
                .clicked()
                {
                    *action = Some(CanvasAction::Delete);
                }
            });
    }
}
