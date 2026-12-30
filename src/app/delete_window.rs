use cpui::IconName;
use cpui::Key;
use cpui::Ui;

use crate::app::state::Workbench;
use crate::app::window_spec::confirm_dialog_window_id;
use crate::theme::SUBTEXT;
use crate::theme::SURFACE;
use crate::theme::TEXT;
use crate::theme::WARNING_COLOR;
use crate::theme::dialog_button_theme;

impl Workbench {
    pub(crate) fn draw_confirm_delete_window(&mut self, ui: &mut Ui<'_>) {
        ui.set_title("确认删除");
        let Some((title, message)) = self.confirm_delete_details() else {
            self.close_dialog_tree(confirm_dialog_window_id());
            ui.close_window();
            return;
        };
        if ui.key_pressed(Key::Escape) {
            self.close_dialog_tree(confirm_dialog_window_id());
            ui.close_window();
            return;
        }

        let button_theme = dialog_button_theme(ui.theme());
        let mut confirm = false;
        let mut cancel = false;

        ui.column()
            .w_fill()
            .h_fill()
            .p(20)
            .gap(12)
            .bg(SURFACE)
            .children(|ui| {
                ui.row().w_fill().gap(12).items_center().children(|ui| {
                    ui.icon(IconName::Warning)
                        .size(24)
                        .text_color(WARNING_COLOR);
                    ui.text(&title)
                        .font_semibold()
                        .text_size(15)
                        .text_color(TEXT)
                        .line_clamp(2)
                        .w_fill();
                });
                ui.text(&message)
                    .text_size(13)
                    .text_color(SUBTEXT)
                    .w_fill()
                    .line_clamp(3);
                ui.spacer();
                ui.row().w_fill().justify_end().gap(10).children(|ui| {
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("取消").outline().w(88).clicked()
                    }) {
                        cancel = true;
                    }
                    if ui.with_theme(button_theme, |ui| {
                        ui.button("确认删除")
                            .icon(IconName::Trash)
                            .danger()
                            .w(116)
                            .clicked()
                    }) {
                        confirm = true;
                    }
                });
            });

        if cancel {
            self.close_dialog_tree(confirm_dialog_window_id());
            ui.close_window();
            return;
        }
        if confirm || ui.key_pressed(Key::Enter) {
            self.perform_pending_delete();
            self.close_dialog_tree(confirm_dialog_window_id());
            ui.close_window();
        }
    }
}
