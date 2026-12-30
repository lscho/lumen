use cpui::IconName;
use cpui::Rect;
use cpui::Ui;

use crate::app::Page;
use crate::app::state::Workbench;
use crate::canvas::CANVAS_BAR_HEIGHT;
use crate::canvas::CANVAS_BOTTOM;
use crate::canvas::CANVAS_DOCK_HEIGHT;
use crate::canvas::CANVAS_LAYER_MOVES;
use crate::canvas::CanvasAction;
use crate::canvas::CanvasAi;
use crate::canvas::CanvasPoint;
use crate::canvas::canvas_toolbar_position;
use crate::projects::model::ProjectFormMode;
use crate::theme::ACCENT;
use crate::theme::BORDER;
use crate::theme::SUBTEXT;
use crate::theme::SURFACE;
use crate::theme::TEXT;
use crate::util::short_label;

pub(crate) fn canvas_divider(ui: &mut Ui<'_>) {
    ui.column().w(1).h(24).mx(6).bg(BORDER);
}

pub(crate) fn canvas_bar<'u, 'a>(ui: &'u mut Ui<'a>) -> cpui::Container<'u, 'a> {
    ui.row()
        .absolute()
        .h(CANVAS_BAR_HEIGHT)
        .p(5)
        .gap(0)
        .items_center()
        .rounded(11)
        .border(1, BORDER)
        .bg(SURFACE)
        .shadow_md()
}

pub(crate) fn canvas_icon(
    ui: &mut Ui<'_>,
    icon: IconName,
    label: &str,
    enabled: bool,
) -> cpui::Response {
    ui.button(label)
        .icon(icon)
        .icon_only()
        .ghost()
        .tooltip(label)
        .disabled(!enabled)
        .response()
}

pub(crate) fn canvas_dock_button(
    ui: &mut Ui<'_>,
    icon: IconName,
    label: &str,
    active: bool,
) -> cpui::Response {
    let mut theme = ui.theme();
    theme.control_height = 50.0;
    ui.stack().size(68, 50).children(|ui| {
        let response = ui.with_theme(theme, |ui| {
            ui.button("")
                .aria_label(label)
                .w(68)
                .variant(if active {
                    cpui::ButtonVariant::Secondary
                } else {
                    cpui::ButtonVariant::Ghost
                })
                .response()
        });
        let color = if active {
            ACCENT
        } else if response.hovered() {
            TEXT
        } else {
            theme.foreground
        };
        ui.canvas(68, 50).pointer_events_none().paint(|p| {
            if icon == IconName::Mouse {
                let cursor = [
                    (27.0, 7.0),
                    (42.0, 13.0),
                    (35.5, 15.5),
                    (33.0, 22.0),
                    (27.0, 7.0),
                ];
                for edge in cursor.windows(2) {
                    p.line(edge[0], edge[1], 1.65, color);
                }
            } else {
                p.icon(icon, Rect::new(24.0, 5.0, 20.0, 20.0), color);
            }
            let font = cpui::Font::ui(12.0);
            let x = (68.0 - p.measure(font, label)) * 0.5;
            p.text(font, (x, 29.0), label, color);
        });
        response
    })
}

impl Workbench {
    pub(crate) fn draw_canvas_view_controls(&mut self, ui: &mut Ui<'_>, view: CanvasPoint) {
        canvas_bar(ui)
            .top(12)
            .left((view.0 - 245.0) * 0.5)
            .children_with_response(|ui| {
                if canvas_icon(ui, IconName::Undo, "撤销", !self.canvas_undo.is_empty()).clicked()
                {
                    self.undo_canvas();
                }
                if canvas_icon(ui, IconName::Redo, "重做", !self.canvas_redo.is_empty()).clicked()
                {
                    self.redo_canvas();
                }
                canvas_divider(ui);
                let center = (view.0 * 0.5, view.1 * 0.5);
                if canvas_icon(ui, IconName::ZoomOut, "缩小", self.canvas_zoom > 0.4).clicked() {
                    self.zoom_canvas_about(center, view, 1.0 - 0.1 / self.canvas_zoom);
                }
                let pct = format!("{:.0}%", self.canvas_zoom * 100.0);
                if ui
                    .button(pct)
                    .ghost()
                    .w(52)
                    .tooltip("重置缩放与位置")
                    .clicked()
                {
                    self.canvas_zoom = 1.0;
                    self.canvas_pan = (0.0, 0.0);
                    self.sync_canvas_scene();
                }
                if canvas_icon(ui, IconName::ZoomIn, "放大", self.canvas_zoom < 2.0).clicked() {
                    self.zoom_canvas_about(center, view, 1.0 + 0.1 / self.canvas_zoom);
                }
                if canvas_icon(ui, IconName::Expand, "适配全部图片", true).clicked() {
                    self.fit_canvas_view(view);
                }
            });
        let project_name = self
            .active_project
            .as_ref()
            .map(|project| project.name.clone())
            .unwrap_or_else(|| "默认画布".into());
        canvas_bar(ui)
            .left(16)
            .top(12)
            .children_with_response(|ui| {
                ui.row()
                    .h(36)
                    .px(10)
                    .gap(8)
                    .rounded(8)
                    .items_center()
                    .children(|ui| {
                        ui.icon(IconName::Folder).size(14).text_color(ACCENT);
                        ui.text(short_label(&project_name, 12))
                            .text_size(13)
                            .text_color(TEXT)
                            .line_clamp(1);
                        if ui
                            .button("项目列表")
                            .icon(IconName::ArrowLeft)
                            .ghost()
                            .small()
                            .tooltip("返回项目列表，切换或新建项目")
                            .clicked()
                        {
                            self.persist_active_project();
                            self.page = Page::Projects;
                        }
                        if self.generation_busy {
                            ui.spinner();
                            ui.text("生成中…").text_color(ACCENT).text_size(12);
                        }
                    });
            });
    }

    pub(crate) fn draw_canvas_dock(
        &mut self,
        ui: &mut Ui<'_>,
        view: CanvasPoint,
        action: &mut Option<CanvasAction>,
    ) -> bool {
        let count = self.canvas_scene.nodes.len();
        let selected = self.canvas_scene.selected_ids.len();
        if view.0 >= 980.0 {
            canvas_bar(ui)
                .left(16)
                .bottom(CANVAS_BOTTOM)
                .h(36)
                .px(12)
                .gap(7)
                .children_with_response(|ui| {
                    ui.icon(IconName::Layers).size(15).text_color(SUBTEXT);
                    ui.text(format!("{count} 个节点"))
                        .text_size(12)
                        .text_color(SUBTEXT);
                    if selected > 0 {
                        ui.column().w(1).h(14).mx(3).bg(BORDER);
                        ui.text(format!("已选 {selected} 个"))
                            .text_size(12)
                            .text_color(ACCENT);
                    }
                });
        }
        let width = 68.0 * 7.0 + 13.0 * 2.0 + 12.0;
        let (open, _) = canvas_bar(ui)
            .left((view.0 - width) * 0.5)
            .bottom(CANVAS_BOTTOM)
            .h(CANVAS_DOCK_HEIGHT)
            .p(6)
            .rounded(13)
            .shadow_lg()
            .children_with_response(|ui| {
                for (label, icon, pan) in [
                    ("选择", IconName::Mouse, false),
                    ("平移", IconName::Move, true),
                ] {
                    let button = canvas_dock_button(ui, icon, label, self.canvas_pan_tool == pan);
                    ui.tooltip(
                        &button,
                        if pan {
                            "拖动画布，也可使用鼠标中键"
                        } else {
                            "点选或拖动框选，按 Shift 多选"
                        },
                    );
                    if button.clicked() {
                        self.canvas_pan_tool = pan;
                    }
                }
                canvas_divider(ui);
                if canvas_dock_button(ui, IconName::Upload, "导入图片", false).clicked() {
                    Self::open_canvas_images(ui);
                }
                let add = canvas_dock_button(ui, IconName::Image, "新增节点", false);
                ui.tooltip(&add, "从工作台当前结果新增图片节点");
                if add.clicked() {
                    let path = self
                        .studio_paths
                        .get(self.selected)
                        .or_else(|| self.studio_paths.first())
                        .cloned();
                    if let Some(path) = path {
                        self.put_paths_on_canvas(std::slice::from_ref(&path), "工作台图片");
                    }
                }
                if canvas_dock_button(ui, IconName::Sparkle, "生成图片", false).clicked() {
                    *action = Some(CanvasAction::Ai(CanvasAi::Generate));
                }
                canvas_divider(ui);
                let layers = canvas_dock_button(ui, IconName::Layers, "图层", false);
                let layers_open = ui
                    .popover(&layers)
                    .side(cpui::Side::Top)
                    .align(cpui::Align::Center)
                    .w(268)
                    .children(|ui| self.draw_canvas_layers(ui, action))
                    .is_some();
                let project = canvas_dock_button(ui, IconName::FolderOpen, "项目", false);
                let project_open = ui
                    .dropdown_menu(&project)
                    .side(cpui::Side::Top)
                    .align(cpui::Align::Center)
                    .children(|ui| {
                        let to_list = ui
                            .menu_item("返回项目列表")
                            .icon(IconName::ArrowLeft)
                            .clicked();
                        let create = ui.menu_item("新建项目…").icon(IconName::Plus).clicked();
                        let import_dir = ui
                            .menu_item("导入项目…")
                            .icon(IconName::FolderOpen)
                            .clicked();
                        let export = ui
                            .menu_item("导出项目副本")
                            .icon(IconName::Upload)
                            .clicked();
                        if to_list {
                            self.persist_active_project();
                            self.page = Page::Projects;
                        } else if create {
                            self.persist_active_project();
                            self.page = Page::Projects;
                            self.open_project_form(ProjectFormMode::Create);
                        } else if import_dir {
                            self.open_project_form(ProjectFormMode::Import);
                        } else if export {
                            self.export_project();
                            if let Some(note) = &self.generated_notice {
                                ui.toast(note);
                            }
                        }
                    })
                    .is_some();
                layers_open || project_open
            });
        open
    }

    pub(crate) fn draw_canvas_selection_bar(
        &self,
        ui: &mut Ui<'_>,
        view: CanvasPoint,
        action: &mut Option<CanvasAction>,
    ) {
        let count = self.canvas_scene.selected_ids.len();
        let Some(node) = self.canvas_scene.primary() else {
            return;
        };
        let Some(bounds) = self.canvas_selection_rect(view) else {
            return;
        };
        let single_image = count == 1 && !node.collapsed && self.canvas_bitmap(node).is_some();
        let width = if single_image {
            4.0 * 94.0 + 13.0 + 3.0 * 34.0 + 10.0
        } else {
            80.0 + 2.0 * 94.0 + 13.0 + 2.0 * 34.0 + 10.0
        };
        let Some((x, y)) = canvas_toolbar_position(view, bounds, width) else {
            return;
        };
        canvas_bar(ui).left(x).top(y).children_with_response(|ui| {
            if single_image {
                for (op, icon) in [
                    (CanvasAi::Variation, IconName::Sparkle),
                    (CanvasAi::Redraw, IconName::Brush),
                    (CanvasAi::Expand, IconName::Expand),
                    (CanvasAi::LocalRedraw, IconName::PenTool),
                ] {
                    if ui
                        .button(op.label())
                        .ghost()
                        .w(94)
                        .icon(icon)
                        .disabled(self.generation_busy)
                        .clicked()
                    {
                        *action = Some(CanvasAction::Ai(op));
                    }
                }
                canvas_divider(ui);
                if canvas_icon(ui, IconName::Eye, "预览图片", true).clicked() {
                    *action = Some(CanvasAction::Preview);
                }
                if canvas_icon(ui, IconName::Download, "原图另存为", true).clicked() {
                    *action = Some(CanvasAction::SaveOriginal);
                }
            } else {
                ui.row().w(80).justify_center().children(|ui| {
                    ui.text(format!("已选 {count} 个"))
                        .text_size(12)
                        .text_color(ACCENT);
                });
                canvas_divider(ui);
                if ui
                    .button("创建副本")
                    .icon(IconName::Copy)
                    .w(94)
                    .ghost()
                    .clicked()
                {
                    *action = Some(CanvasAction::Duplicate);
                }
                if ui
                    .button(if node.collapsed {
                        "展开批次"
                    } else {
                        "折叠批次"
                    })
                    .icon(IconName::Layers)
                    .w(94)
                    .ghost()
                    .clicked()
                {
                    *action = Some(CanvasAction::Fold);
                }
                if canvas_icon(ui, IconName::Trash, "删除选中节点", true).clicked() {
                    *action = Some(CanvasAction::Delete);
                }
            }
            let more = canvas_icon(ui, IconName::More, "更多操作", true);
            if let Some(Some(chosen)) = ui
                .dropdown_menu(&more)
                .align(cpui::Align::End)
                .children(|ui| self.canvas_menu(ui))
            {
                *action = Some(chosen);
            }
        });
    }

    pub(crate) fn canvas_menu(&self, ui: &mut Ui<'_>) -> Option<CanvasAction> {
        use CanvasAction::*;
        let mut chosen = None;
        let mut item = |ui: &mut Ui<'_>, command: CanvasAction, name: &str, icon| {
            let mut row = ui
                .menu_item(name)
                .icon(icon)
                .disabled(!self.canvas_action_enabled(command));
            if let Some(shortcut) = command.shortcut() {
                row = row.shortcut(shortcut);
            }
            if command == Delete {
                row = row.danger();
            }
            if row.clicked() {
                chosen = Some(command);
            }
        };
        let Some(node) = self.canvas_scene.primary() else {
            if ui.menu_item("导入图片").icon(IconName::Upload).clicked() {
                Self::open_canvas_images(ui);
            }
            item(ui, Paste, "粘贴", IconName::Clipboard);
            return chosen;
        };
        if self.canvas_scene.selected_ids.len() == 1 {
            item(ui, Preview, "预览图片", IconName::Eye);
            item(ui, SaveOriginal, "原图另存为…", IconName::Download);
            item(ui, Reference, "用作参考图", IconName::Image);
            item(ui, Ai(CanvasAi::LocalRedraw), "局部重绘", IconName::PenTool);
            item(ui, SmartLayer, "智能分层…", IconName::Layers);
            ui.menu_separator();
        }
        item(ui, Copy, "复制", IconName::Copy);
        item(ui, Cut, "剪切", IconName::Scissors);
        item(ui, Paste, "粘贴", IconName::Clipboard);
        item(ui, Duplicate, "创建副本", IconName::Files);
        ui.menu_separator();
        for (direction, icon, label) in CANVAS_LAYER_MOVES {
            item(ui, Move(direction), label, icon);
        }
        ui.menu_separator();
        item(
            ui,
            Fold,
            if node.collapsed {
                "展开批次"
            } else {
                "折叠批次"
            },
            IconName::Layers,
        );
        ui.menu_separator();
        item(ui, Delete, "删除", IconName::Trash);
        chosen
    }
}
