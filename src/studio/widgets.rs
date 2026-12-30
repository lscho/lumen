use cpui::Bitmap;
use cpui::Color;
use cpui::IconName;
use cpui::Rect;
use cpui::Sizing;
use cpui::Theme;
use cpui::Ui;

use crate::theme::ACCENT;
use crate::theme::ACCENT_DARK;
use crate::theme::BORDER;
use crate::theme::MUTED;
use crate::theme::SUBTEXT;
use crate::theme::SURFACE;
use crate::theme::TEXT;

/// 参数栏选项色块局部主题（对齐 01-studio 设计稿）：无描边深灰块，选中为柔和暗紫底 + 紫字，避免满屏亮描边。
pub(crate) fn param_chip_theme(base: Theme, selected: bool) -> Theme {
    let mut t = base;
    t.secondary = if selected {
        ACCENT_DARK
    } else {
        Color::hex(0x24252E)
    };
    t.secondary_foreground = if selected { ACCENT } else { SUBTEXT };
    t.radius = 8.0;
    t.control_height = 32.0;
    t.control_height_sm = 32.0;
    t.font_size = 13.0;
    t.font_size_sm = 13.0;
    t.spacing = 4.0;
    t
}

#[derive(Clone, Copy)]
pub(crate) enum RatioTileIcon {
    Shape(u32, u32),
    Dashed,
    None,
}

/// 参数栏带描边的可选卡片（参考比例选择面板）：原生按钮承接焦点/键盘/点击，
/// 叠加 `pointer_events_none` 画布绘制选中/悬停描边、按比例形状小图标与居中标签。
pub(crate) fn ratio_card(
    ui: &mut Ui<'_>,
    aria_label: &str,
    label: &str,
    icon: RatioTileIcon,
    selected: bool,
    height: f32,
    font_size: f32,
) -> bool {
    let mut theme = ui.theme();
    theme.radius = 8.0;
    theme.control_height = height;
    theme.control_height_sm = height;
    theme.font_size = font_size;
    theme.font_size_sm = font_size;
    theme.secondary = if selected {
        Color::hex(0x2B2745)
    } else {
        Color::hex(0x202129)
    };
    theme.secondary_foreground = if selected { ACCENT } else { TEXT };
    let mut clicked = false;
    ui.stack().w_fill().h(height).children(|ui| {
        let response = ui.with_theme(theme, |ui| {
            ui.button("")
                .aria_label(aria_label)
                .variant(cpui::ButtonVariant::Secondary)
                .w_fill()
                .response()
        });
        clicked = response.clicked();
        let hovered = response.hovered();
        ui.canvas(Sizing::FILL, height)
            .pointer_events_none()
            .paint(move |p| {
                let (w, h) = p.size();
                let border_color = if selected {
                    ACCENT
                } else if hovered {
                    Color::hex(0x525466)
                } else {
                    Color::hex(0x2F313C)
                };
                let mut frame = cpui::Path::new();
                frame.rounded_rect(
                    Rect::new(0.5, 0.5, (w - 1.0).max(1.0), (h - 1.0).max(1.0)),
                    7.5,
                );
                p.stroke_path(
                    &frame,
                    cpui::StrokeStyle::new(if selected { 1.3 } else { 1.0 }),
                    border_color,
                );

                let icon_color = if selected {
                    ACCENT
                } else if hovered {
                    TEXT
                } else {
                    SUBTEXT
                };
                let text_color = if selected {
                    ACCENT
                } else if hovered {
                    TEXT
                } else {
                    Color::hex(0xDADBE3)
                };
                let font = cpui::Font::ui(font_size);
                let text_w = p.measure(font, label);
                let text_y = h * 0.5 - font_size * 0.62;

                match icon {
                    RatioTileIcon::None => {
                        p.text(
                            font,
                            (((w - text_w) * 0.5).max(2.0), text_y),
                            label,
                            text_color,
                        );
                    }
                    RatioTileIcon::Shape(rw, rh) => {
                        let icon_slot = 16.0;
                        let start_x = ((w - icon_slot - 5.0 - text_w) * 0.5).max(4.0);
                        let scale = 13.0 / rw.max(rh).max(1) as f32;
                        let iw = (rw as f32 * scale).max(3.5);
                        let ih = (rh as f32 * scale).max(3.5);
                        let rect = Rect::new(
                            start_x + 1.0 + (14.0 - iw) * 0.5,
                            h * 0.5 - ih * 0.5,
                            iw,
                            ih,
                        );
                        let mut path = cpui::Path::new();
                        path.rounded_rect(rect, 2.2);
                        p.stroke_path(&path, cpui::StrokeStyle::new(1.5), icon_color);
                        p.text(font, (start_x + icon_slot + 5.0, text_y), label, text_color);
                    }
                    RatioTileIcon::Dashed => {
                        let icon_slot = 16.0;
                        let start_x = ((w - icon_slot - 5.0 - text_w) * 0.5).max(4.0);
                        let rect = Rect::new(start_x + 1.0, h * 0.5 - 7.0, 14.0, 14.0);
                        let mut path = cpui::Path::new();
                        path.rounded_rect(rect, 2.2);
                        let dashes = [2.5_f32, 2.0];
                        p.stroke_path(
                            &path,
                            cpui::StrokeStyle::new(1.3).dash(&dashes, 0.0),
                            icon_color,
                        );
                        p.text(font, (start_x + icon_slot + 5.0, text_y), label, text_color);
                    }
                }
            });
    });
    clicked
}

/// 参数栏分组小标签行：左侧 12px 灰标签，右侧可选 11px 弱提示，不用 `ui.field` 的大白标签。
pub(crate) fn param_label_row(ui: &mut Ui<'_>, label: &str, hint: &str) {
    ui.row().w_fill().items_center().gap(8).children(|ui| {
        ui.text(label).text_size(12).text_color(SUBTEXT);
        ui.spacer();
        if !hint.is_empty() {
            ui.text(hint)
                .text_size(11)
                .text_color(SUBTEXT.alpha(0.78))
                .line_clamp(1);
        }
    });
}

/// 质量参数值的中文短标签（仅界面展示，传给接口的 `self.quality` 值不变）。
pub(crate) fn quality_short_label(value: &str) -> &str {
    match value {
        "low" => "低",
        "medium" => "标准",
        "high" => "高",
        "xhigh" => "极高",
        "max" => "最高",
        other => other,
    }
}

/// 流式结果项尺寸：以目标高度为基准，按图片原始宽高比推出宽度，超宽/极窄图也等比约束。
pub(crate) fn studio_flow_image_size(bitmap: &Bitmap, target_h: f32, max_w: f32) -> (f32, f32) {
    let (bw, bh) = bitmap.size();
    if bw == 0 || bh == 0 {
        return (target_h.max(1.0), target_h.max(1.0));
    }
    let safe_max_w = max_w.max(1.0);
    let min_w = 120.0_f32.min(safe_max_w);
    let ratio = bw as f32 / bh as f32;
    let width = (target_h.max(1.0) * ratio).clamp(min_w, safe_max_w);
    (width, width / ratio)
}

pub(crate) struct StudioCardSpec {
    pub(crate) tag: String,
    pub(crate) selected: bool,
    pub(crate) image_w: f32,
    pub(crate) image_h: f32,
    pub(crate) card_width: Sizing,
    pub(crate) btn_theme: Theme,
}

#[derive(Default)]
pub(crate) struct StudioCardAction {
    pub(crate) clicked: bool,
    pub(crate) preview: bool,
    pub(crate) reference: bool,
}

pub(crate) fn draw_studio_card(
    ui: &mut Ui<'_>,
    image: &Bitmap,
    spec: StudioCardSpec,
) -> StudioCardAction {
    let mut action = StudioCardAction::default();
    let card = ui
        .column()
        .w(spec.card_width)
        .gap(10)
        .p(10)
        .rounded(12)
        .bg(SURFACE);
    let card = if spec.selected {
        card.border(2, ACCENT)
    } else {
        card.border(1, BORDER)
    };
    let (_, response) = card.children_with_response(|ui| {
        ui.column()
            .w_fill()
            .h(spec.image_h)
            .rounded(8)
            .bg(Color::hex(0x0E0F12))
            .items_center()
            .justify_center()
            .children(|ui| {
                ui.image(image)
                    .size(spec.image_w, spec.image_h)
                    .alt(format!("生成结果变体 {}", spec.tag));
            });
        ui.row().w_fill().items_center().gap(8).children(|ui| {
            ui.row()
                .size(24, 24)
                .rounded(6)
                .justify_center()
                .items_center()
                .bg(if spec.selected { ACCENT } else { MUTED })
                .children(|ui| {
                    ui.text(&spec.tag)
                        .font_semibold()
                        .text_size(12)
                        .text_color(if spec.selected {
                            Color::hex(0x201C3B)
                        } else {
                            TEXT
                        });
                });
            ui.text(if spec.selected { "已选" } else { "变体" })
                .text_size(13)
                .text_color(if spec.selected { ACCENT } else { SUBTEXT });
            ui.spacer();
            if ui.with_theme(spec.btn_theme, |ui| {
                ui.button("预览大图")
                    .icon(IconName::Eye)
                    .icon_only()
                    .ghost()
                    .small()
                    .tooltip("查看原图")
                    .clicked()
            }) {
                action.preview = true;
            }
            if ui.with_theme(spec.btn_theme, |ui| {
                ui.button("作参考图")
                    .icon(IconName::Image)
                    .icon_only()
                    .ghost()
                    .small()
                    .tooltip("设为参考图继续创作")
                    .clicked()
            }) {
                action.reference = true;
            }
        });
    });
    action.clicked = response.clicked();
    action
}
