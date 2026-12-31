use std::cell::Cell;

use cpui::Color;
use cpui::Theme;

pub(crate) const LOGO_PNG: &[u8] = include_bytes!("../assets/lumen-logo.png");

/// 深色调色板：Lumen 默认的深色专业工作台配色。
static DARK: Palette = Palette {
    bg: Color::hex(0x111216),
    surface: Color::hex(0x1B1C22),
    panel: Color::hex(0x22232A),
    muted: Color::hex(0x2C2D35),
    border: Color::hex(0x363842),
    border_strong: Color::hex(0x585A68),
    text: Color::hex(0xF2F2F5),
    subtext: Color::hex(0xA4A5B0),
    accent: Color::hex(0xA99BFF),
    accent_dark: Color::hex(0x2D2754),
    accent_foreground: Color::hex(0x201C3B),
    green: Color::hex(0x64D5A2),
    green_bg: Color::hex(0x18342B),
    warning: Color::hex(0xF7B267),
    danger: Color::hex(0xF27D88),
    divider: Color::hex(0x2B2C36),
    input_bg: Color::hex(0x24252E),
    input_border: Color::hex(0x2C2D38),
    inset_bg: Color::hex(0x202129),
    chip_border: Color::hex(0x343542),
    image_well: Color::hex(0x0E0F12),
    hover_border: Color::hex(0x525466),
    idle_border: Color::hex(0x2F313C),
    ratio_selected_bg: Color::hex(0x2B2745),
    ratio_idle_bg: Color::hex(0x202129),
    chip_idle_bg: Color::hex(0x24252E),
    ratio_text: Color::hex(0xDADBE3),
    muted_button: Color::hex(0x353641),
    picker_selected_bg: Color::hex(0x252338),
    checker_a: Color::hex(0x1E1F27),
    checker_b: Color::hex(0x292A34),
    grid_dot: Color::hex(0x282A35),
    canvas_dot: Color::hex(0x252731),
    ghost_tint: Color::hex(0xFFFFFF).alpha(0.06),
};

/// 浅色调色板：与深色版一一对应的浅色专业工作台配色（同一套语义令牌）。
static LIGHT: Palette = Palette {
    bg: Color::hex(0xF4F4F8),
    surface: Color::hex(0xFFFFFF),
    panel: Color::hex(0xEFEFF5),
    muted: Color::hex(0xE7E7EF),
    border: Color::hex(0xD9DAE3),
    border_strong: Color::hex(0xA9AAB9),
    text: Color::hex(0x1B1C24),
    subtext: Color::hex(0x676879),
    accent: Color::hex(0x6C5BE6),
    accent_dark: Color::hex(0xE9E4FF),
    accent_foreground: Color::hex(0xFFFFFF),
    green: Color::hex(0x12855A),
    green_bg: Color::hex(0xDDF4E9),
    warning: Color::hex(0xB25C00),
    danger: Color::hex(0xC7374B),
    divider: Color::hex(0xE4E4EC),
    input_bg: Color::hex(0xF2F2F7),
    input_border: Color::hex(0xDCDDE6),
    inset_bg: Color::hex(0xF1F1F6),
    chip_border: Color::hex(0xD4D5DF),
    image_well: Color::hex(0xEBEBF1),
    hover_border: Color::hex(0x8A8B9E),
    idle_border: Color::hex(0xC7C8D4),
    ratio_selected_bg: Color::hex(0xE7E2FF),
    ratio_idle_bg: Color::hex(0xF0F0F5),
    chip_idle_bg: Color::hex(0xECECF3),
    ratio_text: Color::hex(0x3A3B47),
    muted_button: Color::hex(0xE4E4EC),
    picker_selected_bg: Color::hex(0xECE8FF),
    checker_a: Color::hex(0xD8D9E1),
    checker_b: Color::hex(0xEFEFF4),
    grid_dot: Color::hex(0xCFD0DA),
    canvas_dot: Color::hex(0xDCDCE5),
    ghost_tint: Color::hex(0x000000).alpha(0.06),
};

/// 语义化调色板：视图层只通过 [`c`] 取色，随当前外观（深色 / 浅色）自动切换。
/// 字段命名与含义同 `DARK` / `LIGHT` 两份静态实例，禁止在界面里写死色值。
pub(crate) struct Palette {
    /// 窗口背景。
    pub(crate) bg: Color,
    /// 卡片、侧栏、弹窗等浮在背景之上的底色。
    pub(crate) surface: Color,
    /// 面板 / 次级容器底色。
    pub(crate) panel: Color,
    /// 悬停、分组、弱底色。
    pub(crate) muted: Color,
    /// 常规分隔线与边框。
    pub(crate) border: Color,
    /// 强调边框（悬停态）。
    pub(crate) border_strong: Color,
    /// 正文文字。
    pub(crate) text: Color,
    /// 次要文字与说明。
    pub(crate) subtext: Color,
    /// 强调色（选中、主按钮、链接）。
    pub(crate) accent: Color,
    /// 强调色的淡底（选中芯片、默认标签）。
    pub(crate) accent_dark: Color,
    /// 强调色之上的文字颜色。
    pub(crate) accent_foreground: Color,
    /// 成功 / 已启用状态色。
    pub(crate) green: Color,
    /// 成功状态的淡底色。
    pub(crate) green_bg: Color,
    /// 警告 / 失败状态色。
    pub(crate) warning: Color,
    /// 危险操作文字色。
    pub(crate) danger: Color,
    /// 面板内的细分隔线。
    pub(crate) divider: Color,
    /// 输入框、选择器等表单控件底色。
    pub(crate) input_bg: Color,
    /// 表单控件边框。
    pub(crate) input_border: Color,
    /// 内嵌列表行、文本域等更深一层的底色。
    pub(crate) inset_bg: Color,
    /// 输入类浮层边框。
    pub(crate) chip_border: Color,
    /// 图片预览的衬底。
    pub(crate) image_well: Color,
    /// 可选卡片悬停描边。
    pub(crate) hover_border: Color,
    /// 可选卡片默认描边。
    pub(crate) idle_border: Color,
    /// 比例 / 选项卡片选中底色。
    pub(crate) ratio_selected_bg: Color,
    /// 比例 / 选项卡片未选中底色。
    pub(crate) ratio_idle_bg: Color,
    /// 参数 chip 未选中底色。
    pub(crate) chip_idle_bg: Color,
    /// 比例卡片未选中文字色。
    pub(crate) ratio_text: Color,
    /// 设置页无框按钮的悬停底色。
    pub(crate) muted_button: Color,
    /// 提示词选择器中高亮卡片底色。
    pub(crate) picker_selected_bg: Color,
    /// 透明图预览棋盘格深格。
    pub(crate) checker_a: Color,
    /// 透明图预览棋盘格浅格。
    pub(crate) checker_b: Color,
    /// 重绘窗口点阵背景点。
    pub(crate) grid_dot: Color,
    /// 画布点阵背景点。
    pub(crate) canvas_dot: Color,
    /// 幽灵按钮悬停底色。
    pub(crate) ghost_tint: Color,
}

thread_local! {
    /// 当前帧使用的调色板是否为深色；由 `App::ui` 每帧按 `ui.theme().is_dark()` 同步。
    static DARK_MODE: Cell<bool> = const { Cell::new(true) };
}

/// 设置当前线程（即当前界面帧）是否使用深色调色板。
pub(crate) fn set_dark(dark: bool) {
    DARK_MODE.with(|mode| mode.set(dark));
}

/// 当前界面帧是否处于深色外观。
pub(crate) fn is_dark() -> bool {
    DARK_MODE.with(Cell::get)
}

/// 当前界面帧生效的调色板（浅色 / 深色由外观决定）。
pub(crate) fn c() -> &'static Palette {
    if is_dark() { &DARK } else { &LIGHT }
}

/// 构建深色主题（与 `DARK` 调色板一致）。
pub(crate) fn dark_theme() -> Theme {
    let palette = &DARK;
    let mut t = Theme::dark()
        .with_accent(palette.accent)
        .with_font_size(14.0)
        .with_radius(10.0);
    t.background = palette.bg;
    t.foreground = palette.text;
    t.surface = palette.surface;
    t.muted = palette.muted;
    t.muted_foreground = palette.subtext;
    t.border = palette.border;
    t.border_strong = palette.border_strong;
    t.accent_foreground = palette.accent_foreground;
    t.secondary = palette.panel;
    t.secondary_foreground = palette.text;
    t.ring = palette.accent.alpha(0.35);
    t
}

/// 构建浅色主题（与 `LIGHT` 调色板一致）。
pub(crate) fn light_theme() -> Theme {
    let palette = &LIGHT;
    let mut t = Theme::light()
        .with_accent(palette.accent)
        .with_font_size(14.0)
        .with_radius(10.0);
    t.background = palette.bg;
    t.foreground = palette.text;
    t.surface = palette.surface;
    t.muted = palette.muted;
    t.muted_foreground = palette.subtext;
    t.border = palette.border;
    t.border_strong = palette.border_strong;
    t.accent_foreground = palette.accent_foreground;
    t.secondary = palette.panel;
    t.secondary_foreground = palette.text;
    t.ring = palette.accent.alpha(0.35);
    t
}

/// 设置弹窗输入控件局部主题（参考 Winc 设置浮层）：圆角 6、未聚焦边框融入底色、聚焦显示紫色细边与焦点环。
pub(crate) fn settings_control_theme(mut t: Theme) -> Theme {
    t.surface = c().panel;
    t.border = c().panel;
    t.border_strong = c().border;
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
    t.secondary = c().muted;
    t.secondary_foreground = c().text;
    t.surface = c().muted;
    t.muted = c().muted_button;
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
    theme.surface = c().panel;
    theme.muted = c().muted;
    theme.border_strong = c().border;
    theme.foreground = c().text;
    theme
}

pub(crate) fn dialog_input_theme(base: Theme) -> Theme {
    let mut theme = settings_control_theme(base);
    theme.radius = 8.0;
    theme.surface = c().panel;
    theme.border = c().border;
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
    theme.foreground = if is_dark() {
        Color::hex(0xD4D4DF)
    } else {
        c().text
    };
    theme.secondary = c().accent_dark;
    theme.secondary_foreground = c().accent;
    theme
}
