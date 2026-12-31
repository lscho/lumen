use crate::theme::c;
use cpui::Bitmap;
use cpui::IconName;
use cpui::Rect;
use cpui::Sizing;
use cpui::Theme;
use cpui::Ui;

/// 参数栏选项色块局部主题（对齐 01-studio 设计稿）：无描边深灰块，选中为柔和暗紫底 + 紫字，避免满屏亮描边。
pub(crate) fn param_chip_theme(base: Theme, selected: bool) -> Theme {
    let mut t = base;
    t.secondary = if selected {
        c().accent_dark
    } else {
        c().chip_idle_bg
    };
    t.secondary_foreground = if selected { c().accent } else { c().subtext };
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
        c().ratio_selected_bg
    } else {
        c().ratio_idle_bg
    };
    theme.secondary_foreground = if selected { c().accent } else { c().text };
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
                    c().accent
                } else if hovered {
                    c().hover_border
                } else {
                    c().idle_border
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
                    c().accent
                } else if hovered {
                    c().text
                } else {
                    c().subtext
                };
                let text_color = if selected {
                    c().accent
                } else if hovered {
                    c().text
                } else {
                    c().ratio_text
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
        ui.text(label).text_size(12).text_color(c().subtext);
        ui.spacer();
        if !hint.is_empty() {
            ui.text(hint)
                .text_size(11)
                .text_color(c().subtext.alpha(0.78))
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

/// 占位卡片状态：等待中 / 生成中 / 已完成（已解码位图）/ 失败。
pub(crate) enum StudioPlaceholderState<'a> {
    Queued,
    Running,
    Ready(&'a Bitmap),
    Failed,
}

/// 并发生图期间的图片占位卡片规格：与结果卡片同宽同圆角，按目标比例预留图片区域。
pub(crate) struct StudioPlaceholderSpec<'a> {
    pub(crate) tag: String,
    pub(crate) state: StudioPlaceholderState<'a>,
    pub(crate) image_w: f32,
    pub(crate) image_h: f32,
    pub(crate) card_width: Sizing,
}

/// 按目标像素尺寸与预览高度推算占位卡片图片宽高（与 [`studio_flow_image_size`] 同一套等比约束）。
pub(crate) fn studio_flow_placeholder_size(
    target_w: f32,
    target_h: f32,
    target_px_h: f32,
    max_w: f32,
) -> (f32, f32) {
    if target_w <= 0.0 || target_h <= 0.0 {
        return (target_px_h.max(1.0), target_px_h.max(1.0));
    }
    let safe_max_w = max_w.max(1.0);
    let min_w = 120.0_f32.min(safe_max_w);
    let ratio = target_w / target_h;
    let width = (target_px_h.max(1.0) * ratio).clamp(min_w, safe_max_w);
    (width, width / ratio)
}

/// 生图占位卡片：未完成时显示「等待中 / 生成中 / 生成失败」与进度图标，完成后直接显示返回的图片。
pub(crate) fn draw_studio_placeholder_card(ui: &mut Ui<'_>, spec: StudioPlaceholderSpec<'_>) {
    let border = match &spec.state {
        StudioPlaceholderState::Running => c().accent.alpha(0.55),
        _ => c().border,
    };
    ui.column()
        .w(spec.card_width)
        .gap(10)
        .p(10)
        .rounded(12)
        .bg(c().surface)
        .border(1, border)
        .children(|ui| {
            ui.column()
                .w_fill()
                .h(spec.image_h)
                .rounded(8)
                .bg(c().image_well)
                .items_center()
                .justify_center()
                .gap(8)
                .children(|ui| match &spec.state {
                    StudioPlaceholderState::Ready(bitmap) => {
                        ui.image(bitmap)
                            .size(spec.image_w, spec.image_h)
                            .alt(format!("生成结果变体 {}", spec.tag));
                    }
                    StudioPlaceholderState::Running => {
                        ui.spinner().size(22);
                        ui.text("生成中")
                            .font_semibold()
                            .text_size(14)
                            .text_color(c().accent);
                    }
                    StudioPlaceholderState::Queued => {
                        ui.icon(IconName::Hourglass)
                            .size(22)
                            .text_color(c().subtext);
                        ui.text("等待中").text_size(14).text_color(c().subtext);
                    }
                    StudioPlaceholderState::Failed => {
                        ui.icon(IconName::Error).size(22).text_color(c().warning);
                        ui.text("生成失败").text_size(14).text_color(c().warning);
                    }
                });
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.row()
                    .size(24, 24)
                    .rounded(6)
                    .justify_center()
                    .items_center()
                    .bg(c().muted)
                    .children(|ui| {
                        ui.text(&spec.tag)
                            .font_semibold()
                            .text_size(12)
                            .text_color(c().text);
                    });
                ui.text("变体").text_size(13).text_color(c().subtext);
            });
        });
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
        .bg(c().surface);
    let card = if spec.selected {
        card.border(2, c().accent)
    } else {
        card.border(1, c().border)
    };
    let (_, response) = card.children_with_response(|ui| {
        ui.column()
            .w_fill()
            .h(spec.image_h)
            .rounded(8)
            .bg(c().image_well)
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
                .bg(if spec.selected { c().accent } else { c().muted })
                .children(|ui| {
                    ui.text(&spec.tag)
                        .font_semibold()
                        .text_size(12)
                        .text_color(if spec.selected {
                            c().accent_foreground
                        } else {
                            c().text
                        });
                });
            ui.text(if spec.selected { "已选" } else { "变体" })
                .text_size(13)
                .text_color(if spec.selected {
                    c().accent
                } else {
                    c().subtext
                });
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
