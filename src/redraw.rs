pub(crate) mod ai_window;
pub(crate) mod session;
pub(crate) mod window;

use cpui::Color;
use cpui::IconName;
use cpui::Rect;
use cpui::Ui;

use crate::theme::ACCENT;
use crate::theme::ACCENT_DARK;
use crate::theme::BG;
use crate::theme::BORDER;
use crate::theme::MUTED;
use crate::theme::PANEL;
use crate::theme::SUBTEXT;
use crate::theme::TEXT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalRedrawMode {
    Full,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalRedrawTool {
    Brush,
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalRedrawColor {
    Red,
    Green,
}

impl LocalRedrawColor {
    pub(crate) fn rgb(self) -> [u8; 3] {
        match self {
            Self::Red => [244, 114, 137],
            Self::Green => [100, 213, 162],
        }
    }

    pub(crate) fn color(self) -> Color {
        match self {
            Self::Red => Color::hex(0xF47289),
            Self::Green => Color::hex(0x64D5A2),
        }
    }
}

pub(crate) fn redraw_mode_tabs(ui: &mut Ui<'_>, mode: &mut LocalRedrawMode) -> bool {
    let mut changed = false;
    ui.row()
        .w_fill()
        .h(44)
        .p(4)
        .gap(4)
        .rounded(10)
        .bg(BG)
        .border(1, BORDER)
        .items_center()
        .children(|ui| {
            for (value, label) in [
                (LocalRedrawMode::Full, "整图重绘"),
                (LocalRedrawMode::Local, "局部重绘"),
            ] {
                let active = *mode == value;
                let mut theme = ui.theme();
                theme.radius = 7.0;
                theme.control_height = 34.0;
                theme.font_size = 13.0;
                theme.secondary = PANEL;
                theme.secondary_foreground = ACCENT;
                theme.foreground = SUBTEXT;
                theme.muted = MUTED;
                let clicked = ui.with_theme(theme, |ui| {
                    ui.button(label)
                        .variant(if active {
                            cpui::ButtonVariant::Secondary
                        } else {
                            cpui::ButtonVariant::Ghost
                        })
                        .w_fill()
                        .clicked()
                });
                if clicked && !active {
                    *mode = value;
                    changed = true;
                }
            }
        });
    changed
}

pub(crate) fn redraw_tool_button(
    ui: &mut Ui<'_>,
    icon: IconName,
    label: &str,
    active: bool,
) -> bool {
    let mut clicked = false;
    ui.stack().w_fill().h(38).children(|ui| {
        ui.row()
            .w_fill()
            .h_fill()
            .rounded(8)
            .bg(if active { ACCENT_DARK } else { PANEL })
            .border(1, if active { ACCENT.alpha(0.7) } else { BORDER })
            .children(|_| {});
        let mut theme = ui.theme();
        theme.radius = 8.0;
        theme.control_height = 38.0;
        theme.font_size = 13.0;
        theme.foreground = if active { ACCENT } else { TEXT };
        theme.muted = if active {
            ACCENT.alpha(0.18)
        } else {
            Color::hex(0xFFFFFF).alpha(0.06)
        };
        clicked = ui.with_theme(theme, |ui| {
            ui.button(label).icon(icon).ghost().w_fill().clicked()
        });
    });
    clicked
}

pub(crate) fn redraw_color_swatch(
    ui: &mut Ui<'_>,
    color: LocalRedrawColor,
    selected: bool,
) -> bool {
    let fill = color.color();
    let label = match color {
        LocalRedrawColor::Red => "粉色标记",
        LocalRedrawColor::Green => "绿色标记",
    };
    let response = ui.canvas(32, 32).aria_label(label).paint(|p| {
        if selected {
            p.circle((16.0, 16.0), 13.0, 1.6, fill);
        }
        p.rounded(Rect::new(7.0, 7.0, 18.0, 18.0), 9.0, fill);
    });
    if response.hovered() {
        ui.set_cursor(cpui::CursorIcon::Pointer);
    }
    response.clicked()
}
