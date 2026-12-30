use cpui::Color;
use cpui::IconName;
use cpui::Key;
use cpui::Shortcut;
use cpui::Sizing;
use cpui::Ui;
use std::path::PathBuf;
use std::time::Duration;

use crate::app::Page;
use crate::app::state::ToastLevel;
use crate::app::state::Workbench;
use crate::theme::ACCENT;
use crate::theme::ACCENT_DARK;
use crate::theme::BG;
use crate::theme::BORDER;
use crate::theme::MUTED;
use crate::theme::PANEL;
use crate::theme::SUBTEXT;
use crate::theme::SURFACE;
use crate::theme::TEXT;
use crate::update_ui::topbar_update_hint;
use crate::util::fit_image_size;

impl Workbench {
    pub(crate) fn draw_topbar(&mut self, ui: &mut Ui<'_>) {
        let base_theme = ui.theme();
        ui.column().w_fill().gap(0).bg(SURFACE).children(|ui| {
            ui.row()
                .w_fill()
                .h(70)
                .px(28)
                .gap(16)
                .items_center()
                .bg(SURFACE)
                .children(|ui| {
                    ui.row().gap(10).items_center().children(|ui| {
                        ui.image(&self.logo).size(30, 30).alt("Lumen");
                        ui.text("LUMEN")
                            .text_size(16)
                            .font_semibold()
                            .text_color(TEXT);
                    });
                    ui.column().w(1).h(32).bg(BORDER).children(|_| {});
                    ui.row().gap(10).items_center().children(|ui| {
                        for (page, icon) in [
                            (Page::Studio, IconName::Sparkle),
                            (Page::Canvas, IconName::Move),
                            (Page::LayerSplit, IconName::Layers),
                            (Page::History, IconName::Clock),
                            (Page::Prompts, IconName::Bookmark),
                        ] {
                            let active = if page == Page::Canvas {
                                matches!(self.page, Page::Projects | Page::Canvas)
                            } else {
                                self.page == page
                            };
                            let label = page.title();
                            let mut nav_theme = base_theme;
                            nav_theme.radius = 9.0;
                            nav_theme.control_height = 40.0;
                            nav_theme.spacing = 8.0;
                            nav_theme.font_size = 14.0;
                            let clicked = if active {
                                nav_theme.secondary = ACCENT_DARK;
                                nav_theme.secondary_foreground = TEXT;
                                ui.with_theme(nav_theme, |ui| {
                                    ui.button(label)
                                        .variant(cpui::ButtonVariant::Secondary)
                                        .icon(icon)
                                        .clicked()
                                })
                            } else {
                                nav_theme.muted = PANEL;
                                nav_theme.foreground = SUBTEXT;
                                ui.with_theme(nav_theme, |ui| {
                                    ui.button(label).ghost().icon(icon).clicked()
                                })
                            };
                            if clicked {
                                self.persist_active_project();
                                self.page = if page == Page::Canvas {
                                    Page::Projects
                                } else {
                                    page
                                };
                            }
                        }
                    });
                    ui.spacer();
                    let update_hint = topbar_update_hint(
                        &self.update_state,
                        &self.store.state.skipped_update_version,
                    );
                    if let Some(label) = update_hint {
                        let mut update_theme = base_theme;
                        update_theme.secondary = ACCENT_DARK;
                        update_theme.secondary_foreground = ACCENT;
                        if ui.with_theme(update_theme, |ui| {
                            ui.button(label)
                                .icon(IconName::Download)
                                .variant(cpui::ButtonVariant::Secondary)
                                .tooltip("打开软件更新窗口")
                                .clicked()
                        }) {
                            self.open_update_dialog(false);
                        }
                    }
                    let mut settings_theme = base_theme;
                    settings_theme.surface = PANEL;
                    settings_theme.muted = MUTED;
                    settings_theme.foreground = SUBTEXT;
                    settings_theme.border_strong = BORDER;
                    settings_theme.radius = 8.0;
                    settings_theme.control_height = 38.0;
                    settings_theme.spacing = 8.0;
                    if ui.with_theme(settings_theme, |ui| {
                        ui.button("设置")
                            .icon(IconName::Gear)
                            .icon_only()
                            .outline()
                            .tooltip("设置")
                            .clicked()
                    }) {
                        self.open_settings_window(ui);
                    }
                });
            ui.separator();
        });
    }

    pub(crate) fn draw_preview_window(&mut self, ui: &mut Ui<'_>) {
        let Some((bitmap, caption)) = self.preview_item.clone() else {
            ui.close_window();
            return;
        };
        let (bw, bh) = bitmap.size();
        ui.set_title(format_args!("{caption} · 原图预览"));
        if ui.key_pressed(Key::Escape) {
            self.preview_item = None;
            ui.close_window();
            return;
        }
        let (win_w, win_h) = ui.window_size();
        let max_w = (win_w - 40.0).max(160.0);
        let max_h = (win_h - 92.0).max(120.0);
        let (dw, dh) = fit_image_size(&bitmap, max_w, max_h);

        ui.column()
            .w_fill()
            .h_fill()
            .p(20)
            .gap(10)
            .bg(BG)
            .children(|ui| {
                ui.row().w_fill().items_center().gap(12).children(|ui| {
                    ui.text(&caption)
                        .font_semibold()
                        .text_size(14)
                        .text_color(TEXT)
                        .line_clamp(1)
                        .w_fill();
                    ui.text(format!("{bw} × {bh}"))
                        .text_size(12)
                        .text_color(SUBTEXT);
                });
                ui.row()
                    .w_fill()
                    .h_fill()
                    .justify_center()
                    .items_center()
                    .bg(Color::hex(0x0E0F12))
                    .rounded(8)
                    .children(|ui| {
                        ui.image(&bitmap).size(dw, dh).alt(&caption);
                    });
            });
    }

    pub(crate) fn draw_main_window(&mut self, ui: &mut Ui<'_>) {
        self.record_window_geometry(ui);
        let reference_selection = ui
            .file_dialog_result("reference-images")
            .or_else(|| ui.file_dialog_result("reference-image"))
            .map(<[PathBuf]>::to_vec);
        if let Some(paths) = reference_selection {
            match self.set_reference_paths(&paths) {
                Ok(()) => {
                    self.generation_status = Some(format!(
                        "已导入 {} 张参考图到本地资料库",
                        paths.len().min(16)
                    ));
                }
                Err(error) => self.generation_status = Some(format!("参考图导入失败：{error}")),
            }
        }
        let was_generating = self.generation_busy;
        if self.canvas_drag.is_none() {
            self.poll_generation();
        }
        if self.generation_busy {
            ui.request_repaint_after(Duration::from_millis(160));
        } else if was_generating
            && self.page == Page::Canvas
            && let Some(note) = &self.generation_status
        {
            ui.toast(note).key("canvas-generation");
        }
        if self.poll_layer_split() {
            ui.request_repaint_after(Duration::from_millis(200));
        }
        self.poll_connection();
        self.poll_model_fetch();
        if self.model_fetch_busy {
            ui.request_repaint_after(Duration::from_millis(100));
        }
        if self.poll_updates(ui.waker()) {
            ui.request_repaint_after(Duration::from_millis(250));
        }
        if ui.shortcut_pressed(Shortcut::command(',')) {
            self.open_settings_window(ui);
        }
        if self.flush_prompt_save() {
            ui.request_repaint_after(Duration::from_millis(100));
        }
        self.draw_topbar(ui);
        ui.column()
            .w_fill()
            .h(Sizing::FILL)
            .children(|ui| match self.page {
                Page::Studio => self.draw_studio(ui),
                Page::Projects => self.draw_projects(ui),
                Page::LayerSplit => self.draw_layer_split(ui),
                Page::Canvas => self.draw_canvas(ui),
                Page::History => self.draw_history(ui),
                Page::Prompts => self.draw_prompts(ui),
            });
        if self.generated_notice.is_some() {
            ui.request_repaint_after(std::time::Duration::from_secs(3));
        }
        self.flush_ui_toasts(ui);
    }

    pub(crate) fn flush_ui_toasts(&mut self, ui: &mut Ui<'_>) {
        if self.ui_toasts.is_empty() {
            return;
        }
        for toast in self.ui_toasts.drain(..) {
            let mut item = ui.toast(&toast.message);
            if let Some(key) = toast.key {
                item = item.key(key);
            }
            match toast.level {
                ToastLevel::Success => {
                    item.success();
                }
                ToastLevel::Warning => {
                    item.warning();
                }
                ToastLevel::Danger => {
                    item.danger();
                }
            }
        }
    }
}
