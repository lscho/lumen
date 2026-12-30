use crate::app::config::default_aspect_ratio;

pub(crate) const RATIO_PRESETS: [&str; 9] = [
    "1:1", "3:4", "4:3", "9:16", "16:9", "2:3", "3:2", "21:9", "9:21",
];

pub(crate) fn gcd_u32(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let next = a % b;
        a = b;
        b = next;
    }
    a.max(1)
}

/// 读取自定义比例的两个正整数部分；输入中途为空或非法时回退为 1，避免尺寸计算中断。
pub(crate) fn custom_ratio_pair(custom_w: &str, custom_h: &str) -> (u32, u32) {
    let parse_part = |raw: &str| {
        raw.trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 1.0)
            .map_or(1_u32, |value| value.round().clamp(1.0, 64.0) as u32)
    };
    (parse_part(custom_w), parse_part(custom_h))
}

/// 规范化自定义比例文本框内容（仅保留正整数，范围 1..=64）。
pub(crate) fn normalize_custom_ratio_text(raw: &str) -> String {
    custom_ratio_pair(raw, "1").0.to_string()
}

/// 迁移旧版本以像素值保存的自定义宽高（如 1536 × 1024）为约分后的比例（3:2）。
pub(crate) fn migrate_custom_ratio_parts(raw_w: &str, raw_h: &str) -> (String, String) {
    let w = raw_w.trim().parse::<u32>().ok().unwrap_or(1);
    let h = raw_h.trim().parse::<u32>().ok().unwrap_or(1);
    if w >= 64 && h >= 64 {
        let divisor = gcd_u32(w, h);
        let rw = (w / divisor).clamp(1, 64);
        let rh = (h / divisor).clamp(1, 64);
        return (rw.to_string(), rh.to_string());
    }
    (
        normalize_custom_ratio_text(raw_w),
        normalize_custom_ratio_text(raw_h),
    )
}

/// 自定义比例约分后的 `"W:H"` 标签（用于比例摘要与 Gemini `aspectRatio`）。
pub(crate) fn custom_ratio_label(custom_w: &str, custom_h: &str) -> String {
    let (w, h) = custom_ratio_pair(custom_w, custom_h);
    let divisor = gcd_u32(w, h);
    format!("{}:{}", w / divisor, h / divisor)
}

/// 按画面比例与清晰度粒度计算实际像素尺寸，长边对齐 1024/2048/4096/8192 并向 16 取整。
pub(crate) fn dimensions_for_ratio_resolution_custom(
    ratio: &str,
    custom_w: &str,
    custom_h: &str,
    resolution: &str,
) -> String {
    if ratio == "auto" {
        return "auto".into();
    }
    let (ratio_width, ratio_height): (u32, u32) = if ratio == "custom" {
        custom_ratio_pair(custom_w, custom_h)
    } else {
        match ratio {
            "3:4" => (3, 4),
            "4:3" => (4, 3),
            "9:16" => (9, 16),
            "16:9" => (16, 9),
            "2:3" => (2, 3),
            "3:2" => (3, 2),
            "21:9" => (21, 9),
            "9:21" => (9, 21),
            _ => (1, 1),
        }
    };
    let edge = match resolution {
        "2K" => 2048.0_f64,
        "4K" => 4096.0,
        "8K" => 8192.0,
        _ => 1024.0,
    };
    let long_px = ((edge / 16.0).round() as u32).max(1) * 16;
    let short_ratio = ratio_width.min(ratio_height) as f64 / ratio_width.max(ratio_height) as f64;
    let short_px = ((short_ratio * long_px as f64 / 16.0).round() as u32).max(1) * 16;
    if ratio_width >= ratio_height {
        format!("{long_px}x{short_px}")
    } else {
        format!("{short_px}x{long_px}")
    }
}

pub(crate) fn ratio_icon_dims(ratio: &str) -> Option<(u32, u32)> {
    let (w, h) = ratio.split_once(':')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

pub(crate) fn aspect_ratio_from_size(size: &str) -> String {
    if size.trim().eq_ignore_ascii_case("auto") {
        return "auto".into();
    }
    let normalized = size.replace(' ', "").replace('×', "x");
    let Some((width, height)) = normalized.split_once('x') else {
        return default_aspect_ratio();
    };
    let (Ok(width), Ok(height)) = (width.parse::<u32>(), height.parse::<u32>()) else {
        return default_aspect_ratio();
    };
    // 生成尺寸向 16px 取整后可能与精确比例略有偏差，按相对误差在 2.5% 内匹配最接近的预设比例。
    let actual = width as f64 / height as f64;
    let mut best: Option<(&str, f64)> = None;
    for ratio in RATIO_PRESETS {
        if let Some((rw, rh)) = ratio_icon_dims(ratio) {
            let expected = rw as f64 / rh as f64;
            let error = (actual - expected).abs() / expected;
            if error <= 0.025 && best.is_none_or(|(_, min)| error < min) {
                best = Some((ratio, error));
            }
        }
    }
    best.map_or_else(|| "custom".into(), |(ratio, _)| ratio.into())
}

pub(crate) fn size_display_text(size: &str) -> String {
    if size == "auto" {
        "自动尺寸".into()
    } else {
        size.replace('x', " × ")
    }
}
