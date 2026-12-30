use cpui::Bitmap;

/// 等比缩放图片以放入 `max_w × max_h` 的框内（不拉伸、不裁剪）。
pub(crate) fn fit_image_size(bitmap: &Bitmap, max_w: f32, max_h: f32) -> (f32, f32) {
    let (bw, bh) = bitmap.size();
    if bw == 0 || bh == 0 || max_w <= 0.0 || max_h <= 0.0 {
        return (max_w.max(1.0), max_h.max(1.0));
    }
    let scale = (max_w / bw as f32).min(max_h / bh as f32);
    ((bw as f32 * scale).max(1.0), (bh as f32 * scale).max(1.0))
}

/// 按字符数截断标题，避免过长标题挤占节点或列表宽度。
pub(crate) fn short_label(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}
