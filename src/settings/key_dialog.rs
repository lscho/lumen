use cpui::Key;
use cpui::Ui;

use crate::app::state::Workbench;
use crate::app::window_spec::key_dialog_window_id;
use crate::storage::credentials::CredentialStore;
use crate::theme::GREEN;
use crate::theme::SUBTEXT;
use crate::theme::SURFACE;
use crate::theme::TEXT;
use crate::theme::dialog_button_theme;
use crate::theme::dialog_input_theme;

impl Workbench {
    pub(crate) fn draw_key_dialog_window(&mut self, ui: &mut Ui<'_>) {
        if !self.show_key_dialog {
            ui.close_window();
            return;
        }
        ui.set_title("设置 API Key");
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(key_dialog_window_id());
            ui.close_window();
            return;
        }
        let channel_name = self
            .store
            .state
            .channels
            .iter()
            .find(|channel| channel.id == self.key_channel_id)
            .map(|channel| channel.name.clone())
            .unwrap_or_else(|| "当前通道".into());
        let can_save = !self.key_value.trim().is_empty();
        let input_theme = dialog_input_theme(ui.theme());
        let button_theme = dialog_button_theme(ui.theme());
        let mut save_requested = false;
        let mut cancel_requested = false;

        ui.column()
            .w_fill()
            .h_fill()
            .p(20)
            .gap(10)
            .bg(SURFACE)
            .children(|ui| {
                ui.text(format!("设置「{channel_name}」的 API Key"))
                    .font_semibold()
                    .text_size(15)
                    .text_color(TEXT);
                ui.text("密钥只写入系统凭据管理器，不会写入 JSON、SQLite 或项目导出包。")
                    .text_size(12)
                    .text_color(SUBTEXT)
                    .w_fill()
                    .line_clamp(2);
                ui.with_theme(input_theme, |ui| {
                    if ui
                        .text_input(&mut self.key_value)
                        .placeholder("API Key")
                        .password()
                        .revealable()
                        .autofocus()
                        .w_fill()
                        .submitted()
                    {
                        save_requested = true;
                    }
                });
                if let Some(note) = &self.key_notice {
                    ui.text(note).text_size(12).text_color(GREEN);
                }
                ui.spacer();
                ui.row().w_fill().justify_end().gap(10).children(|ui| {
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("取消").outline().w(84).clicked()
                    }) {
                        cancel_requested = true;
                    }
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("保存密钥")
                            .primary()
                            .w(104)
                            .disabled(!can_save)
                            .clicked()
                    }) {
                        save_requested = true;
                    }
                });
            });

        if cancel_requested {
            self.close_dialog_tree(key_dialog_window_id());
            ui.close_window();
            return;
        }
        if save_requested && can_save {
            match CredentialStore::set(&self.key_channel_id, &self.key_value) {
                Ok(()) => {
                    self.key_notice = None;
                    self.settings_notice = Some(format!("已保存 {channel_name} 的 API Key"));
                    self.close_dialog_tree(key_dialog_window_id());
                    ui.close_window();
                }
                Err(error) => self.key_notice = Some(error),
            }
        }
    }
}
