use cpui::Color;
use cpui::IconName;
use cpui::Ui;

use crate::theme::ACCENT;
use crate::theme::ACCENT_DARK;
use crate::theme::MUTED;
use crate::theme::SUBTEXT;
use crate::theme::TEXT;
use crate::util::short_label;

pub(crate) fn prompt_category_row(
    ui: &mut Ui<'_>,
    icon: IconName,
    label: &str,
    selected: bool,
    count: Option<usize>,
    editable: bool,
) -> (bool, bool, bool) {
    let mut edit_clicked = false;
    let mut delete_clicked = false;
    let bg = if selected {
        ACCENT_DARK
    } else {
        Color::hex(0x000000).alpha(0.0)
    };
    let fg = if selected { ACCENT } else { TEXT };
    let icon_color = if selected { ACCENT } else { SUBTEXT };
    let (_, response) = ui
        .row()
        .w_fill()
        .h(36)
        .px(8)
        .gap(4)
        .rounded(8)
        .items_center()
        .bg(bg)
        .children_with_response(|ui| {
            ui.icon(icon).size(14).text_color(icon_color);
            ui.text(short_label(label, 10))
                .text_size(13)
                .text_color(fg)
                .line_clamp(1)
                .w_fill()
                .ml(4);
            if let Some(count) = count {
                ui.text(count.to_string())
                    .text_size(11)
                    .text_color(SUBTEXT)
                    .mr(if editable { 0 } else { 4 });
            }
            if editable {
                let mut icon_theme = ui.theme();
                icon_theme.foreground = SUBTEXT;
                icon_theme.muted = MUTED;
                icon_theme.control_height = 26.0;
                icon_theme.radius = 6.0;
                icon_theme.font_size = 12.0;
                if ui.with_theme(icon_theme, |ui| {
                    ui.button("编辑分类")
                        .icon(IconName::Edit)
                        .icon_only()
                        .ghost()
                        .tooltip("重命名分类")
                        .clicked()
                }) {
                    edit_clicked = true;
                }
                if ui.with_theme(icon_theme, |ui| {
                    ui.button("删除分类")
                        .icon(IconName::Trash)
                        .icon_only()
                        .ghost()
                        .tooltip("删除分类（该分类模板移入其他分类）")
                        .clicked()
                }) {
                    delete_clicked = true;
                }
            }
        });
    if response.hovered() {
        ui.set_cursor(cpui::CursorIcon::Pointer);
    }
    (response.clicked(), edit_clicked, delete_clicked)
}
