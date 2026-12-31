//! 智能分层模式的纯数据与图像处理逻辑：
//! - 图层条目模型（全画布非预乘 RGBA，栈内按“底 → 顶”排列）；
//! - 整图拆层与单层二次细拆提示词构造、图层默认命名；
//! - 解码、PNG 编码、尺寸对齐，以及二次细拆结果清洗（去掉空层、背景底板、整组合成预览层）。

use std::io::Cursor;
use std::path::PathBuf;

use image::{DynamicImage, ImageFormat, RgbaImage};
use uuid::Uuid;

use crate::psd;

pub const MAX_SUBDIVIDE_DEPTH: usize = 3;

#[derive(Debug, Clone)]
pub struct SplitLayer {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub is_background: bool,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub png_path: Option<PathBuf>,
    pub depth: usize,
}

impl SplitLayer {
    pub fn new(
        name: String,
        visible: bool,
        is_background: bool,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        depth: usize,
    ) -> Self {
        Self {
            id: Uuid::new_v4().simple().to_string(),
            name,
            visible,
            is_background,
            width,
            height,
            rgba,
            png_path: None,
            depth,
        }
    }

    pub fn with_png_path(mut self, png_path: Option<PathBuf>) -> Self {
        self.png_path = png_path;
        self
    }

    pub fn can_subdivide(&self) -> bool {
        !self.is_background && self.depth < MAX_SUBDIVIDE_DEPTH
    }
}

/// 撤销上一次单层细拆用的备份项。
#[derive(Debug)]
pub struct SubdivideBackup {
    pub parent: SplitLayer,
    pub parent_index: usize,
    pub child_ids: Vec<String>,
}

/// 撤销最近一次细拆：把当前栈中属于该细拆组的子层全部移除，并在原位置放回父层。
pub fn undo_last_subdivide(
    layers: &mut Vec<SplitLayer>,
    backups: &mut Vec<SubdivideBackup>,
) -> Option<String> {
    let backup = backups.pop()?;
    let insert_at = layers
        .iter()
        .position(|layer| backup.child_ids.contains(&layer.id))
        .unwrap_or(backup.parent_index);
    layers.retain(|layer| !backup.child_ids.contains(&layer.id));
    let safe_index = insert_at.min(layers.len());
    let restored_id = backup.parent.id.clone();
    layers.insert(safe_index, backup.parent);
    Some(restored_id)
}

pub fn decode_image(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let image = image::load_from_memory(bytes)
        .map_err(|error| format!("图片解码失败（支持 PNG / JPG / WebP）：{error}"))?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 64_000_000 {
        return Err(format!("图片尺寸无效或过大：{width}×{height}"));
    }
    Ok((width, height, rgba.into_raw()))
}

/// 宽高都不超过 16 像素：正常生图 / 拆层结果不会这么小，通常是上游安全拦截或生成失败时
/// 返回的占位图（例如 8×6 半透明灰图）。
pub fn is_placeholder_dimensions(width: u32, height: u32) -> bool {
    width <= 16 && height <= 16
}

/// 若图片字节是上游常见的极小占位图，返回可直接展示给用户的失败原因。
pub fn placeholder_image_error(bytes: &[u8]) -> Option<String> {
    let (width, height, _) = decode_image(bytes).ok()?;
    is_placeholder_dimensions(width, height).then(|| {
        format!(
            "接口返回了无效占位图（{width}×{height} 像素），通常是上游安全拦截或生成服务异常，请调整提示词后重试"
        )
    })
}

pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if rgba.len()
        != (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4)
    {
        return Err("RGBA 像素长度与尺寸不匹配".into());
    }
    let Some(buffer) = RgbaImage::from_raw(width, height, rgba.to_vec()) else {
        return Err("无法构造图像缓冲区".into());
    };
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(buffer)
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|error| format!("PNG 编码失败：{error}"))?;
    Ok(out.into_inner())
}

/// 把一张图层像素缩放到统一主画布尺寸（Lanczos3），确保多层叠加时画布严格一致。
pub fn resize_to_canvas(rgba: &[u8], src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Vec<u8> {
    if src_w == dst_w && src_h == dst_h && rgba.len() == (dst_w * dst_h * 4) as usize {
        return rgba.to_vec();
    }
    let Some(buffer) = RgbaImage::from_raw(src_w, src_h, rgba.to_vec()) else {
        return vec![
            0_u8;
            (dst_w as usize)
                .saturating_mul(dst_h as usize)
                .saturating_mul(4)
        ];
    };
    image::imageops::resize(&buffer, dst_w, dst_h, image::imageops::FilterType::Lanczos3).into_raw()
}

/// 把整画布 RGBA 图层在画布内整体平移 `(dx, dy)` 像素：超出画布的部分裁掉，移出后的空位填透明。
/// 原地尺寸不变，便于 PSD / PNG 导出与合成继续按同一主画布对齐。
pub fn shift_layer_rgba(rgba: &[u8], width: u32, height: u32, dx: i32, dy: i32) -> Vec<u8> {
    let (w, h) = (i64::from(width), i64::from(height));
    let expected = (w.max(0) * h.max(0) * 4) as usize;
    if rgba.len() != expected || w <= 0 || h <= 0 {
        return rgba.to_vec();
    }
    if dx == 0 && dy == 0 {
        return rgba.to_vec();
    }
    let mut out = vec![0_u8; expected];
    let x_start = i64::from(dx).min(0).abs().max(0); // max(0, -dx)
    let x_end = (w - i64::from(dx).max(0)).min(w);
    let y_start = i64::from(dy).min(0).abs().max(0); // max(0, -dy)
    let y_end = (h - i64::from(dy).max(0)).min(h);
    if x_end <= x_start || y_end <= y_start {
        return out;
    }
    let copy_bytes = ((x_end - x_start) * 4) as usize;
    let dx64 = i64::from(dx);
    let dy64 = i64::from(dy);
    for sy in y_start..y_end {
        let dst_y = sy + dy64;
        let src_x = x_start;
        let dst_x = src_x + dx64;
        let src_off = ((sy * w + src_x) * 4) as usize;
        let dst_off = ((dst_y * w + dst_x) * 4) as usize;
        out[dst_off..dst_off + copy_bytes].copy_from_slice(&rgba[src_off..src_off + copy_bytes]);
    }
    out
}

fn split_focus_items(input: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    for part in input.split([',', '，', '、', ';', '；', '\n']) {
        let item = part.trim().trim_matches(['「', '」', '"', '\'']);
        if !item.is_empty() && !items.iter().any(|existing| existing == item) {
            items.push(item.to_string());
        }
    }
    items
}

/// 根据返回图层数量生成默认图层名：Layer 0 固定为「背景（已补全）」，前景优先取短素材名。
pub fn initial_layer_names(layer_count: usize, focus_input: &str) -> Vec<String> {
    if layer_count == 0 {
        return Vec::new();
    }
    let focus = split_focus_items(focus_input);
    let mut names = Vec::with_capacity(layer_count);
    names.push("背景（已补全）".to_string());
    for i in 0..layer_count.saturating_sub(1) {
        let fallback = format!("素材 {}", i + 1);
        let name = focus.get(i).and_then(|item| {
            let len = item.chars().count();
            (len <= 12).then(|| item.clone())
        });
        names.push(name.unwrap_or(fallback));
    }
    names
}

/// 整图拆层提示词：明确要求背景补全、坐标/尺寸锁定、按 z-order 逐层返回且不要合成预览。
pub fn build_scene_prompt(target_layers: &str, focus_input: &str) -> String {
    let focus = split_focus_items(focus_input);
    let explicit_count = target_layers
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|n| (3..=6).contains(n));

    let mut lines = vec![
        "请把这张图片进行图层分解（Layer decomposition），拆分为多张全画布、像素级对齐的独立栅格图层。".to_string(),
        "【严格输出要求】".to_string(),
        "1. 第 1 张（Layer 0，背景层）：一张完全不透明（无透明像素）的完整背景底图。移除所有前景物体、人物、装饰、图标与文字，并把被前景遮挡的区域完整补全（inpaint），补全处的材质纹理、光影、透视要与周围环境自然衔接。".to_string(),
        "2. 后续每张（Layers 1..N，前景层）：各独立素材（或独立文字区域）单独放在一张带真实 Alpha 透明通道的全画布 RGBA PNG 上，保留素材原本的颜色、光影与边缘细节。".to_string(),
        "3. 坐标与尺寸锁定（最重要）：所有图层画布宽高必须与输入图像一致、彼此完全相同；每个元素保持在原图中的精确像素坐标 (x, y)、原始宽高尺寸与朝向（do NOT re-center, enlarge, shrink, crop, rotate, or reposition any layer）。按返回顺序从 Layer 0 在最底层往上依次叠加后，必须完整还原原图构图。".to_string(),
        "4. 返回顺序与数量：按 z-order 从背景到前景依次返回图片（第 1 张一定是背景层）。只返回各个独立图层图片，绝对不要额外返回一张合成好的原图/预览图，也不要把多个图层拼成一张宫格拼图。".to_string(),
    ];

    match (explicit_count, focus.is_empty()) {
        (Some(n), false) => {
            let fg_slots = n - 1;
            lines.push(format!(
                "5. 本次总共返回 {n} 张图层（1 张背景层 + {fg_slots} 张前景层），按以下顺序返回："
            ));
            lines.push("   (1) Layer 0：补全遮挡后的完整不透明背景。".to_string());
            for i in 0..fg_slots {
                if let Some(item) = focus.get(i) {
                    lines.push(format!(
                        "   ({}) 第 {} 张前景层：只包含「{}」的透明背景图层。",
                        i + 2,
                        i + 1,
                        item
                    ));
                } else {
                    lines.push(format!(
                        "   ({}) 第 {} 张前景层：其余尚未拆出的主要前景素材之一（各自独立、不要混入其他层素材）。",
                        i + 2,
                        i + 1
                    ));
                }
            }
        }
        (Some(n), true) => {
            lines.push(format!(
                "5. 本次总共返回 {n} 张图层（1 张补全后的背景层 + {} 张透明前景层），请按画面中前后遮挡关系挑选最主要的前景对象拆分。",
                n - 1
            ));
        }
        (None, false) => {
            lines.push(
                "5. 图层数量优先完整拆出下列指定素材（整体控制在 3 至 6 张：1 张背景层 + 若干独立前景层），请按以下从前到后（z-order 从后往前对应图层次序）要素各自独立成层：".to_string(),
            );
            for (i, item) in focus.iter().enumerate() {
                lines.push(format!(
                    "   ({}) 独立前景层：「{}」，不要与其他素材合并。",
                    i + 1,
                    item
                ));
            }
        }
        (None, true) => {
            lines.push(
                "5. 本次自动识别画面结构，拆为 3 至 6 张图层（1 张补全后的背景层 + 2 至 5 张主要前景素材层），按画面中从后到前的顺序依次输出。".to_string(),
            );
        }
    }

    if !focus_input.trim().is_empty() {
        lines.push(format!("补充拆层要求：{}", focus_input.trim()));
    }
    lines.join("\n")
}

/// 单层二次细拆提示词：输入是单层透明前景，要求只拆出透明子素材，保持全画布原坐标，不出背景。
pub fn build_subdivide_prompt(sub_hint: &str) -> String {
    let mut lines = vec![
        "这是一张已经拆好的透明背景前景图层（PNG，含 Alpha 通道），其中可能合并了多个相邻或重叠的素材。".to_string(),
        "请把这个图层中混合的素材进一步精细拆分为各自独立的图层（Layer decomposition on a foreground layer）。".to_string(),
        "【严格要求】".to_string(),
        "1. 每张输出图层都必须是与输入图片完全相同宽高尺寸的全画布透明背景 RGBA PNG，保持每个素材在输入画布中的精确原始像素坐标、尺寸与角度，禁止居中、缩放、裁切、移动或改色。".to_string(),
        "2. 只输出各个分离出来的独立素材图层，按素材从底到顶的遮挡顺序依次返回。绝对不要输出背景底板（不要填充任何纯色或补画背景），不要输出所有素材叠在一起的合成预览图，不要输出宫格拼图。".to_string(),
        "3. 每个素材之间不要重复包含其他素材的像素；半透明边缘要干净，保留真实 Alpha 通道。".to_string(),
    ];
    if !sub_hint.trim().is_empty() {
        lines.push(format!("本次细拆重点说明：{}", sub_hint.trim()));
    }
    lines.join("\n")
}

fn coverage(rgba: &[u8], alpha_threshold: u8) -> usize {
    rgba.chunks_exact(4)
        .filter(|px| px[3] > alpha_threshold)
        .count()
}

/// 清洗单层二次细拆的返回图层：
/// 1. 统一缩放到主画布尺寸，去掉全透明空层；
/// 2. 去掉几乎全画布不透明的“背景底板”（细拆前景不应混入背景层）；
/// 3. 在候选 >=3 时过滤与整体 alpha 轮廓高度重合的“合成预览层”，避免叠加重影或残留整组层。
pub fn filter_sublayers(
    raw: Vec<(u32, u32, Vec<u8>)>,
    master_w: u32,
    master_h: u32,
) -> Vec<(u32, u32, Vec<u8>)> {
    let total_pixels = (master_w as usize).saturating_mul(master_h as usize);
    if total_pixels == 0 {
        return Vec::new();
    }
    let min_nonzero = (total_pixels / 100_000).max(4);
    let normalized: Vec<(u32, u32, Vec<u8>)> = raw
        .into_iter()
        .map(|(w, h, rgba)| {
            let fitted = resize_to_canvas(&rgba, w, h, master_w, master_h);
            (master_w, master_h, fitted)
        })
        .filter(|(_, _, rgba)| coverage(rgba, 8) >= min_nonzero)
        .collect();

    let non_background: Vec<_> = normalized
        .iter()
        .filter(|(_, _, rgba)| coverage(rgba, 250) < total_pixels * 92 / 100)
        .cloned()
        .collect();
    let candidates = if non_background.len() >= 2 {
        non_background
    } else {
        normalized
    };

    if candidates.len() < 3 {
        return candidates;
    }

    let merged = psd::composite_rgba(
        master_w,
        master_h,
        candidates.iter().map(|(_, _, rgba)| rgba.as_slice()),
    );
    let merged_cov = coverage(&merged, 16);
    let mut scored: Vec<(usize, bool, f32)> = candidates
        .iter()
        .enumerate()
        .map(|(index, (_, _, rgba))| {
            let own_cov = coverage(rgba, 16);
            let mut alpha_diff_sum = 0_u64;
            for (a, b) in rgba.chunks_exact(4).zip(merged.chunks_exact(4)) {
                alpha_diff_sum += u64::from(a[3].abs_diff(b[3]));
            }
            let alpha_mad = alpha_diff_sum as f32 / total_pixels as f32;
            let looks_composite = own_cov as f32 >= merged_cov as f32 * 0.88 && alpha_mad < 20.0;
            (index, looks_composite, alpha_mad)
        })
        .collect();

    // 优先去掉最像合成预览的项，但保证至少保留 2 个图层。
    scored.sort_by(|a, b| a.2.total_cmp(&b.2));
    let mut drop_flags = vec![false; candidates.len()];
    let mut keep_count = candidates.len();
    for (index, looks_composite, _) in scored {
        if looks_composite && keep_count > 2 {
            drop_flags[index] = true;
            keep_count -= 1;
        }
    }

    candidates
        .into_iter()
        .enumerate()
        .filter_map(|(i, item)| (!drop_flags[i]).then_some(item))
        .collect()
}

/// 把当前图层栈（底 → 顶）编码为分层 PSD（包含所有图层，隐藏层写入 hidden 标志与合成预览排除）。
pub fn encode_split_layers_psd(stack: &[SplitLayer]) -> Result<Vec<u8>, String> {
    let Some(first) = stack.first() else {
        return Err("当前还没有图层可导出 PSD".into());
    };
    let (w, h) = (first.width, first.height);
    let inputs: Vec<psd::PsdLayerInput<'_>> = stack
        .iter()
        .map(|layer| psd::PsdLayerInput {
            name: layer.name.as_str(),
            visible: layer.visible,
            width: layer.width,
            height: layer.height,
            rgba: layer.rgba.as_slice(),
        })
        .collect();
    psd::encode_psd(w, h, &inputs)
}

/// 清理文件名中的非法字符并限制长度，用于图层导出 PNG 文件名。
pub fn safe_file_component(name: &str, max_chars: usize) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let shortened: String = trimmed.chars().take(max_chars.max(1)).collect();
    if shortened.is_empty() {
        "layer".into()
    } else {
        shortened
    }
}

fn write_cache_png(cache_dir: &std::path::Path, rgba: &[u8], w: u32, h: u32) -> Option<PathBuf> {
    std::fs::create_dir_all(cache_dir).ok()?;
    let bytes = encode_png(w, h, rgba).ok()?;
    let short: String = Uuid::new_v4()
        .simple()
        .to_string()
        .chars()
        .take(12)
        .collect();
    let path = cache_dir.join(format!("layer-{short}.png"));
    std::fs::write(&path, bytes).ok().map(|()| path)
}

/// 在工作线程中把整图拆层接口结果解码、对齐到 Layer 0 尺寸、落盘缓存并组装为图层栈。
pub fn build_scene_layers(
    results: Vec<crate::api::ImageResult>,
    cache_dir: &std::path::Path,
    focus_input: &str,
) -> Result<Vec<SplitLayer>, String> {
    if results.len() < 2 {
        return Err(
            "模型只返回了 1 张图片，没有拆出独立前景图层。请确认模型为 Nano Banana 3（gemini-nano-banana-3）并使用 Gemini 原生协议渠道（部分中转站只返回单张合成图）。"
                .into(),
        );
    }
    let mut decoded = Vec::with_capacity(results.len());
    for (index, image) in results.iter().enumerate() {
        let (w, h, rgba) = crate::layers::decode_image(&image.bytes)
            .map_err(|error| format!("第 {} 张图层解码失败：{error}", index + 1))?;
        if is_placeholder_dimensions(w, h) {
            return Err(format!(
                "第 {} 张图层是无效占位图（{w}×{h} 像素），通常是上游安全拦截或生成服务异常，请重试或更换提示词",
                index + 1
            ));
        }
        decoded.push((w, h, rgba));
    }
    let (master_w, master_h) = (decoded[0].0, decoded[0].1);
    if master_w > 30_000 || master_h > 30_000 {
        return Err(format!("拆层结果尺寸超出 PSD 上限：{master_w}×{master_h}"));
    }
    let names = initial_layer_names(decoded.len(), focus_input);
    let mut layers = Vec::with_capacity(decoded.len());
    for (i, (w, h, rgba)) in decoded.into_iter().enumerate() {
        let fitted = resize_to_canvas(&rgba, w, h, master_w, master_h);
        let png_path = write_cache_png(cache_dir, &fitted, master_w, master_h);
        layers.push(
            SplitLayer::new(
                names.get(i).cloned().unwrap_or_else(|| format!("素材 {i}")),
                true,
                i == 0,
                master_w,
                master_h,
                fitted,
                0,
            )
            .with_png_path(png_path),
        );
    }
    Ok(layers)
}

/// 在工作线程中把单层二次细拆结果清洗为独立透明子层（全主画布尺寸）。
pub fn build_sub_layers(
    results: Vec<crate::api::ImageResult>,
    master_w: u32,
    master_h: u32,
    parent_depth: usize,
    parent_name: &str,
    cache_dir: &std::path::Path,
) -> Result<Vec<SplitLayer>, String> {
    let mut raw = Vec::with_capacity(results.len());
    for image in &results {
        let (w, h, rgba) = decode_image(&image.bytes)?;
        if is_placeholder_dimensions(w, h) {
            return Err(format!(
                "细拆返回了无效占位图（{w}×{h} 像素），通常是上游安全拦截或生成服务异常，原图层保持不变"
            ));
        }
        raw.push((w, h, rgba));
    }
    let filtered = filter_sublayers(raw, master_w, master_h);
    if filtered.len() < 2 {
        return Err(
            "二次细拆没有分出更多独立素材（模型只返回了单层或合并结果），原图层保持不变。".into(),
        );
    }
    let depth = (parent_depth + 1).min(MAX_SUBDIVIDE_DEPTH);
    let short_parent: String = parent_name.chars().take(12).collect();
    let mut layers = Vec::with_capacity(filtered.len());
    for (i, (w, h, rgba)) in filtered.into_iter().enumerate() {
        let png_path = write_cache_png(cache_dir, &rgba, w, h);
        layers.push(
            SplitLayer::new(
                format!("{short_parent} · {}", i + 1),
                true,
                false,
                w,
                h,
                rgba,
                depth,
            )
            .with_png_path(png_path),
        );
    }
    Ok(layers)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_layer(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        rgba.iter()
            .copied()
            .cycle()
            .take((w * h * 4) as usize)
            .collect()
    }

    #[test]
    fn focus_parsing_and_names_stay_short_and_ordered() {
        let items = split_focus_items("人物、 手提包, 海报标题；手提包\n背景招牌");
        assert_eq!(items, vec!["人物", "手提包", "海报标题", "背景招牌"]);
        let names = initial_layer_names(5, "人物、这个句子特别长超过十二个字数的描述项、盆栽");
        assert_eq!(
            names,
            vec!["背景（已补全）", "人物", "素材 2", "盆栽", "素材 4"]
        );
        assert!(safe_file_component("人物/主:1?", 20).contains('_'));
    }

    #[test]
    fn scene_prompt_locks_coordinates_and_named_order() {
        let prompt = build_scene_prompt("4", "人物、吉他、招牌文字");
        assert!(prompt.contains("总共返回 4 张图层"));
        assert!(prompt.contains("只包含「人物」"));
        assert!(prompt.contains("只包含「吉他」"));
        assert!(prompt.contains("inpaint"));
        assert!(prompt.contains("不要额外返回一张合成好的原图"));
        assert!(build_scene_prompt("auto", "").contains("3 至 6 张"));
    }

    #[test]
    fn undo_last_subdivide_restores_parent_at_original_slot() {
        let base = |name: &str| {
            SplitLayer::new(
                name.into(),
                true,
                false,
                2,
                1,
                solid_layer(2, 1, [10, 20, 30, 255]),
                0,
            )
        };
        let mut layers = vec![base("背景"), base("父层A"), base("顶素材")];
        layers[0].is_background = true;
        let parent = layers.remove(1);
        let child1 = SplitLayer::new(
            "子1".into(),
            true,
            false,
            2,
            1,
            solid_layer(2, 1, [1, 2, 3, 255]),
            1,
        );
        let child2 = SplitLayer::new(
            "子2".into(),
            true,
            false,
            2,
            1,
            solid_layer(2, 1, [4, 5, 6, 255]),
            1,
        );
        let child_ids = vec![child1.id.clone(), child2.id.clone()];
        layers.insert(1, child1);
        layers.insert(2, child2);
        let mut backups = vec![SubdivideBackup {
            parent,
            parent_index: 1,
            child_ids,
        }];
        assert_eq!(
            layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(),
            vec!["背景", "子1", "子2", "顶素材"]
        );

        let restored = undo_last_subdivide(&mut layers, &mut backups);
        assert_eq!(restored.as_deref(), Some(layers[1].id.as_str()));
        assert_eq!(
            layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(),
            vec!["背景", "父层A", "顶素材"]
        );
        assert!(backups.is_empty());
        assert!(undo_last_subdivide(&mut layers, &mut backups).is_none());
    }

    #[test]
    fn filter_sublayers_drops_empty_background_plate_and_composite_preview() {
        let (w, h) = (100_u32, 100_u32);
        let mut a = solid_layer(w, h, [0, 0, 0, 0]);
        let mut b = solid_layer(w, h, [0, 0, 0, 0]);
        for y in 5..25 {
            for x in 5..25 {
                a[((y * w + x) * 4) as usize..((y * w + x) * 4) as usize + 4]
                    .copy_from_slice(&[255, 0, 0, 255]);
            }
        }
        for y in 60..80 {
            for x in 60..80 {
                b[((y * w + x) * 4) as usize..((y * w + x) * 4) as usize + 4]
                    .copy_from_slice(&[0, 0, 255, 255]);
            }
        }
        let empty = solid_layer(w, h, [0, 0, 0, 0]);
        let bg_plate = solid_layer(w, h, [200, 200, 200, 255]);
        let merged_preview = psd::composite_rgba(w, h, [&a[..], &b[..]]);

        let filtered = filter_sublayers(
            vec![
                (w, h, merged_preview),
                (w, h, a.clone()),
                (w, h, bg_plate),
                (w, h, empty),
                (w, h, b.clone()),
            ],
            w,
            h,
        );
        assert_eq!(filtered.len(), 2, "应只剩 A 与 B 两个独立素材层");
        assert!(filtered.contains(&(w, h, a)));
        assert!(filtered.contains(&(w, h, b)));
    }

    #[test]
    fn build_scene_layers_normalizes_to_layer0_and_writes_cache_pngs() {
        let dir =
            std::env::temp_dir().join(format!("lumen-layer-test-{}", Uuid::new_v4().simple()));
        let png_bg = encode_png(40, 30, &solid_layer(40, 30, [10, 20, 30, 255])).unwrap();
        let png_a = encode_png(20, 15, &solid_layer(20, 15, [200, 0, 0, 255])).unwrap();
        let png_b = encode_png(40, 30, &solid_layer(40, 30, [0, 200, 0, 120])).unwrap();
        let results = vec![
            crate::api::ImageResult {
                bytes: png_bg,
                mime_type: "image/png".into(),
            },
            crate::api::ImageResult {
                bytes: png_a,
                mime_type: "image/png".into(),
            },
            crate::api::ImageResult {
                bytes: png_b,
                mime_type: "image/png".into(),
            },
        ];
        let layers = build_scene_layers(results, &dir, "人物、吉他").unwrap();
        assert_eq!(layers.len(), 3);
        assert!(layers[0].is_background);
        assert_eq!(layers[0].name, "背景（已补全）");
        assert_eq!(layers[1].name, "人物");
        assert_eq!(layers[2].name, "吉他");
        for l in &layers {
            assert_eq!((l.width, l.height), (40, 30));
            assert_eq!(l.rgba.len(), 40 * 30 * 4);
            assert!(l.png_path.as_ref().is_some_and(|p| p.is_file()));
        }
        // 单张返回应明确报错，不产生只有一层的假拆层结果。
        let single = vec![crate::api::ImageResult {
            bytes: encode_png(40, 30, &solid_layer(40, 30, [0, 0, 0, 255])).unwrap(),
            mime_type: "image/png".into(),
        }];
        assert!(build_scene_layers(single, &dir, "").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resize_to_canvas_aligns_mismatched_layer_size() {
        let src = solid_layer(10, 10, [10, 20, 30, 255]);
        let resized = resize_to_canvas(&src, 10, 10, 20, 8);
        assert_eq!(resized.len(), (20 * 8 * 4) as usize);
        assert_eq!(&resized[0..4], &[10, 20, 30, 255]);
    }
}
