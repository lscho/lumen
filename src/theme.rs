use cpui::Color;
use cpui::Theme;

pub(crate) const LOGO_PNG: &[u8] = include_bytes!("../assets/lumen-logo.png");

pub(crate) const ACCENT: Color = Color::hex(0xA99BFF);

pub(crate) const ACCENT_DARK: Color = Color::hex(0x2D2754);

pub(crate) const BG: Color = Color::hex(0x111216);

pub(crate) const SURFACE: Color = Color::hex(0x1B1C22);

pub(crate) const PANEL: Color = Color::hex(0x22232A);

pub(crate) const MUTED: Color = Color::hex(0x2C2D35);

pub(crate) const BORDER: Color = Color::hex(0x363842);

pub(crate) const TEXT: Color = Color::hex(0xF2F2F5);

pub(crate) const SUBTEXT: Color = Color::hex(0xA4A5B0);

pub(crate) const GREEN: Color = Color::hex(0x64D5A2);

pub(crate) const GREEN_BG: Color = Color::hex(0x18342B);

pub(crate) const WARNING_COLOR: Color = Color::hex(0xF7B267);

pub(crate) const SETTINGS_DIVIDER: Color = Color::hex(0x2B2C36);

/// 设置弹窗输入控件局部主题（参考 Winc 设置浮层）：圆角 6、未聚焦边框融入底色、聚焦显示紫色细边与焦点环。
pub(crate) fn settings_control_theme(mut t: Theme) -> Theme {
    t.surface = PANEL;
    t.border = PANEL;
    t.border_strong = BORDER;
    t.radius = 6.0;
    t.font_size = 14.0;
    t.font_size_sm = 13.0;
    t.control_height = 34.0;
    t.control_height_sm = 30.0;
    t
}

/// 设置行右侧普通按钮局部主题（参考 Winc）：高 32 / 30、圆角 6 的无框灰底按钮，区别于亮描边按钮。
pub(crate) fn settings_button_theme(base: Theme) -> Theme {
    let mut t = settings_control_theme(base);
    t.secondary = MUTED;
    t.secondary_foreground = TEXT;
    t.surface = MUTED;
    t.muted = Color::hex(0x353641);
    t.control_height = 32.0;
    t.spacing = 8.0;
    t
}

pub(crate) fn dialog_button_theme(base: Theme) -> Theme {
    let mut theme = settings_button_theme(base);
    theme.radius = 8.0;
    theme.control_height = 36.0;
    theme.control_height_sm = 32.0;
    theme.font_size = 13.0;
    theme.surface = PANEL;
    theme.muted = MUTED;
    theme.border_strong = BORDER;
    theme.foreground = TEXT;
    theme
}

pub(crate) fn dialog_input_theme(base: Theme) -> Theme {
    let mut theme = settings_control_theme(base);
    theme.radius = 8.0;
    theme.surface = PANEL;
    theme.border = BORDER;
    theme.font_size = 14.0;
    theme
}

pub(crate) fn page_button_theme(base: Theme) -> Theme {
    let mut t = settings_button_theme(base);
    t.radius = 8.0;
    t.control_height = 34.0;
    t.control_height_sm = 32.0;
    t
}

pub(crate) fn page_input_theme(base: Theme) -> Theme {
    let mut t = settings_control_theme(base);
    t.radius = 8.0;
    t
}

pub(crate) fn canvas_bar_theme(mut theme: Theme) -> Theme {
    theme.font_size = 13.0;
    theme.font_size_sm = 12.0;
    theme.control_height = 34.0;
    theme.row_height = 34.0;
    theme.radius = 7.0;
    theme.spacing = 5.0;
    theme.foreground = Color::hex(0xD4D4DF);
    theme.secondary = ACCENT_DARK;
    theme.secondary_foreground = ACCENT;
    theme
}
