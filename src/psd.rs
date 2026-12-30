//! 纯 Rust 分层 PSD（8-bit RGB，PackBits RLE）编码与 RGBA 图层合成工具。
//!
//! 输入图层统一为全画布非预乘 RGBA 像素（按从底到顶的 z-order 传入）：
//! - 写入 PSD 时每个图层自动裁到非透明像素包围盒，并在图层记录里写入精确偏移，
//!   方便在 Photoshop 中直接移动单个素材而不受全画布隐形边界影响。
//! - 中文等 Unicode 图层名同时写入标准 `luni` 附加信息块（UTF-16BE），避免 Photoshop 乱码。
//! - 文件末尾写入合成预览（merged composite）的平面 RGB 数据，保证系统预览与第三方软件正常显示。

#[derive(Debug, Clone, Copy)]
pub struct PsdLayerInput<'a> {
    pub name: &'a str,
    pub visible: bool,
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
}

/// 按从底到顶的 z-order 叠加一组全画布非预乘 RGBA 像素，返回非预乘 RGBA。
/// 基于标准 Porter-Duff Over 公式，正确处理半透明前景，避免预乘黑边。
pub fn composite_rgba<'a, I>(width: u32, height: u32, layers_bottom_to_top: I) -> Vec<u8>
where
    I: IntoIterator<Item = &'a [u8]>,
{
    let pixels = (width as usize).saturating_mul(height as usize);
    let mut out = vec![0_u8; pixels.saturating_mul(4)];
    for src in layers_bottom_to_top {
        if src.len() != out.len() {
            continue;
        }
        for (dst_px, src_px) in out.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            let sa = f32::from(src_px[3]) / 255.0;
            if sa <= 0.0 {
                continue;
            }
            if sa >= 1.0 {
                dst_px.copy_from_slice(src_px);
                continue;
            }
            let da = f32::from(dst_px[3]) / 255.0;
            let out_a = sa + da * (1.0 - sa);
            if out_a <= f32::EPSILON {
                dst_px.fill(0);
                continue;
            }
            for channel in 0..3 {
                let blended = (f32::from(src_px[channel]) * sa
                    + f32::from(dst_px[channel]) * da * (1.0 - sa))
                    / out_a;
                dst_px[channel] = blended.round().clamp(0.0, 255.0) as u8;
            }
            dst_px[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_i16(out: &mut Vec<u8>, value: i16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn pad_to_multiple(out: &mut Vec<u8>, multiple: usize) {
    while !out.len().is_multiple_of(multiple) {
        out.push(0);
    }
}

/// 将单行字节编码为 PackBits 数据包（不含长度头）。
/// - 连续 3..=128 个相同字节使用重复包（标志字节 257 - n）。
/// - 其余字节使用字面量包（标志字节 len - 1），最长 128 字节一段。
fn packbits_row(row: &[u8], out: &mut Vec<u8>) {
    let mut index = 0;
    while index < row.len() {
        let mut run_end = index + 1;
        while run_end < row.len() && row[run_end] == row[index] && run_end - index < 128 {
            run_end += 1;
        }
        let run_len = run_end - index;
        if run_len >= 3 {
            out.push((257 - run_len) as u8);
            out.push(row[index]);
            index = run_end;
            continue;
        }

        let literal_start = index;
        index += 1;
        while index < row.len() && index - literal_start < 128 {
            if index + 1 < row.len() && row[index] == row[index + 1] {
                break;
            }
            index += 1;
        }
        let literal_len = index - literal_start;
        out.push((literal_len - 1) as u8);
        out.extend_from_slice(&row[literal_start..index]);
    }
}

/// 编码一个平面通道：返回（各行字节数, 所有行压缩字节），压缩格式为 PackBits RLE。
fn packbits_plane(plane: &[u8], width: usize, height: usize) -> (Vec<u16>, Vec<u8>) {
    let mut row_lengths = Vec::with_capacity(height);
    let mut packed = Vec::new();
    for y in 0..height {
        let start = packed.len();
        let row_start = y * width;
        packbits_row(&plane[row_start..row_start + width], &mut packed);
        row_lengths.push((packed.len() - start) as u16);
    }
    (row_lengths, packed)
}

/// PSD 单通道图像数据块：2 字节压缩类型(1=RLE) + 逐行 u16 字节数表 + 压缩数据 + 偶数字节对齐。
fn encode_channel_block(plane: &[u8], width: usize, height: usize) -> Vec<u8> {
    let (row_lengths, packed) = packbits_plane(plane, width, height);
    let mut block = Vec::with_capacity(2 + row_lengths.len() * 2 + packed.len() + 1);
    push_u16(&mut block, 1);
    for len in row_lengths {
        push_u16(&mut block, len);
    }
    block.extend_from_slice(&packed);
    if !block.len().is_multiple_of(2) {
        block.push(0);
    }
    block
}

/// 计算非透明像素包围盒（top, left, bottom, right，右下开区间）。
/// 完全透明的图层返回 1×1 透明占位矩形，兼容部分读取器不接受 0 宽高图层的行为。
fn non_transparent_bounds(rgba: &[u8], width: u32, height: u32) -> (i32, i32, i32, i32) {
    let w = width as usize;
    let mut min_x = w;
    let mut min_y = height as usize;
    let mut max_x = 0_usize;
    let mut max_y = 0_usize;
    for (index, pixel) in rgba.chunks_exact(4).enumerate() {
        if pixel[3] == 0 {
            continue;
        }
        let x = index % w;
        let y = index / w;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    if min_x >= w || min_y >= height as usize || max_x < min_x || max_y < min_y {
        return (0, 0, 1, 1);
    }
    (
        min_y as i32,
        min_x as i32,
        (max_y + 1) as i32,
        (max_x + 1) as i32,
    )
}

fn pascal_name_bytes(name: &str) -> Vec<u8> {
    let ascii: Vec<u8> = name
        .chars()
        .map(|c| {
            if c.is_ascii() && c != '\0' {
                c as u8
            } else {
                b'?'
            }
        })
        .take(250)
        .collect();
    let mut out = Vec::with_capacity(4 + ascii.len());
    out.push(ascii.len() as u8);
    out.extend_from_slice(&ascii);
    pad_to_multiple(&mut out, 4);
    out
}

/// 生成 `luni` Unicode 图层名附加块：'8BIM' + 'luni' + u32 数据长度 + (u32 UTF-16 码元数 + UTF-16BE)。
fn luni_info_block(name: &str) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut data = Vec::with_capacity(4 + units.len() * 2);
    push_u32(&mut data, units.len() as u32);
    for unit in &units {
        push_u16(&mut data, *unit);
    }
    let mut block = Vec::with_capacity(12 + data.len() + 2);
    block.extend_from_slice(b"8BIMluni");
    push_u32(&mut block, data.len() as u32);
    block.extend_from_slice(&data);
    if !block.len().is_multiple_of(2) {
        block.push(0);
    }
    block
}

/// 编码分层 PSD。所有图层必须是 `width × height` 的全画布非预乘 RGBA，按从底到顶顺序排列。
pub fn encode_psd(
    width: u32,
    height: u32,
    layers_bottom_to_top: &[PsdLayerInput<'_>],
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 || width > 30_000 || height > 30_000 {
        return Err(format!("PSD 画布尺寸无效或超出上限：{width}×{height}"));
    }
    if layers_bottom_to_top.is_empty() {
        return Err("PSD 至少需要一个图层".into());
    }
    if layers_bottom_to_top.len() > 8000 {
        return Err("图层数量超出 PSD 上限".into());
    }

    let canvas_pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "PSD 画布像素数溢出".to_string())?;
    let rgba_len = canvas_pixels
        .checked_mul(4)
        .ok_or_else(|| "PSD RGBA 长度溢出".to_string())?;
    for layer in layers_bottom_to_top {
        if layer.width != width || layer.height != height || layer.rgba.len() != rgba_len {
            return Err(format!("图层「{}」的尺寸与画布不一致", layer.name));
        }
    }

    let mut records = Vec::new();
    let mut pixels_section = Vec::new();
    for layer in layers_bottom_to_top {
        let (top, left, bottom, right) = non_transparent_bounds(layer.rgba, width, height);
        let cw = (right - left) as usize;
        let ch = (bottom - top) as usize;
        let mut planes = [
            vec![0_u8; cw * ch],
            vec![0_u8; cw * ch],
            vec![0_u8; cw * ch],
            vec![0_u8; cw * ch],
        ];
        for y in 0..ch {
            let src_row = (top as usize + y) * width as usize + left as usize;
            for x in 0..cw {
                let src = (src_row + x) * 4;
                let dst = y * cw + x;
                planes[0][dst] = layer.rgba[src];
                planes[1][dst] = layer.rgba[src + 1];
                planes[2][dst] = layer.rgba[src + 2];
                planes[3][dst] = layer.rgba[src + 3];
            }
        }

        // 通道顺序固定为 R(0)、G(1)、B(2)、Alpha(-1)，与 Photoshop 和第三方解析器一致。
        let channel_blocks: Vec<Vec<u8>> = planes
            .iter()
            .map(|plane| encode_channel_block(plane, cw, ch))
            .collect();

        push_i32(&mut records, top);
        push_i32(&mut records, left);
        push_i32(&mut records, bottom);
        push_i32(&mut records, right);
        push_u16(&mut records, 4);
        for (cid, block) in [0_i16, 1, 2, -1].into_iter().zip(&channel_blocks) {
            push_i16(&mut records, cid);
            push_u32(&mut records, block.len() as u32);
        }
        records.extend_from_slice(b"8BIMnorm");
        records.push(255); // opacity
        records.push(0); // clipping
        records.push(if layer.visible { 0 } else { 2 }); // flags: bit 1 = hidden
        records.push(0); // filler

        let mut extra = Vec::new();
        push_u32(&mut extra, 0); // layer mask data length = 0
        push_u32(&mut extra, 0); // layer blending ranges length = 0
        extra.extend_from_slice(&pascal_name_bytes(layer.name));
        extra.extend_from_slice(&luni_info_block(layer.name));
        pad_to_multiple(&mut extra, 4);
        push_u32(&mut records, extra.len() as u32);
        records.extend_from_slice(&extra);

        for block in channel_blocks {
            pixels_section.extend_from_slice(&block);
        }
    }

    let mut layer_info = Vec::new();
    push_i16(&mut layer_info, layers_bottom_to_top.len() as i16);
    layer_info.extend_from_slice(&records);
    layer_info.extend_from_slice(&pixels_section);
    if !layer_info.len().is_multiple_of(2) {
        layer_info.push(0);
    }

    let mut layer_mask_section = Vec::new();
    push_u32(&mut layer_mask_section, (4 + layer_info.len() + 4) as u32);
    push_u32(&mut layer_mask_section, layer_info.len() as u32);
    layer_mask_section.extend_from_slice(&layer_info);
    push_u32(&mut layer_mask_section, 0); // global layer mask info length = 0

    // 合成预览：可见图层叠加后合成到白色底（RGB 无 Alpha 通道）。
    let visible_rgba: Vec<&[u8]> = layers_bottom_to_top
        .iter()
        .filter(|layer| layer.visible)
        .map(|layer| layer.rgba)
        .collect();
    let composited = composite_rgba(width, height, visible_rgba);
    let mut r_plane = vec![0_u8; canvas_pixels];
    let mut g_plane = vec![0_u8; canvas_pixels];
    let mut b_plane = vec![0_u8; canvas_pixels];
    for (i, px) in composited.chunks_exact(4).enumerate() {
        let a = f32::from(px[3]) / 255.0;
        r_plane[i] = (f32::from(px[0]) * a + 255.0 * (1.0 - a)).round() as u8;
        g_plane[i] = (f32::from(px[1]) * a + 255.0 * (1.0 - a)).round() as u8;
        b_plane[i] = (f32::from(px[2]) * a + 255.0 * (1.0 - a)).round() as u8;
    }
    let mut merged = Vec::new();
    push_u16(&mut merged, 1);
    let mut planes_packed = Vec::with_capacity(3);
    for plane in [&r_plane, &g_plane, &b_plane] {
        let (lengths, packed) = packbits_plane(plane, width as usize, height as usize);
        for len in lengths {
            push_u16(&mut merged, len);
        }
        planes_packed.push(packed);
    }
    for packed in planes_packed {
        merged.extend_from_slice(&packed);
    }

    let mut file = Vec::with_capacity(26 + 8 + layer_mask_section.len() + merged.len());
    file.extend_from_slice(b"8BPS");
    push_u16(&mut file, 1); // PSD version 1
    file.extend_from_slice(&[0; 6]);
    push_u16(&mut file, 3); // RGB channels
    push_u32(&mut file, height);
    push_u32(&mut file, width);
    push_u16(&mut file, 8); // bit depth
    push_u16(&mut file, 3); // color mode = RGB
    push_u32(&mut file, 0); // color mode data length
    push_u32(&mut file, 0); // image resources length
    file.extend_from_slice(&layer_mask_section);
    file.extend_from_slice(&merged);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Cursor<'a> {
        data: &'a [u8],
        pos: usize,
    }

    impl<'a> Cursor<'a> {
        fn new(data: &'a [u8]) -> Self {
            Self { data, pos: 0 }
        }
        fn take(&mut self, n: usize) -> &'a [u8] {
            let out = &self.data[self.pos..self.pos + n];
            self.pos += n;
            out
        }
        fn u16(&mut self) -> u16 {
            u16::from_be_bytes(self.take(2).try_into().unwrap())
        }
        fn i16(&mut self) -> i16 {
            i16::from_be_bytes(self.take(2).try_into().unwrap())
        }
        fn u32(&mut self) -> u32 {
            u32::from_be_bytes(self.take(4).try_into().unwrap())
        }
        fn i32(&mut self) -> i32 {
            i32::from_be_bytes(self.take(4).try_into().unwrap())
        }
    }

    fn unpack_row(packed: &[u8], expected_len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(expected_len);
        let mut i = 0;
        while i < packed.len() {
            let code = packed[i] as i8;
            i += 1;
            if code >= 0 {
                let n = (code as usize) + 1;
                out.extend_from_slice(&packed[i..i + n]);
                i += n;
            } else if code != -128 {
                let n = (1 - i16::from(code)) as usize;
                let byte = packed[i];
                i += 1;
                out.extend(std::iter::repeat_n(byte, n));
            }
        }
        assert_eq!(out.len(), expected_len, "RLE row length mismatch");
        out
    }

    fn read_channel_block<'a>(cur: &mut Cursor<'a>, w: usize, h: usize) -> Vec<u8> {
        let compression = cur.u16();
        assert_eq!(compression, 1);
        let lengths: Vec<usize> = (0..h).map(|_| cur.u16() as usize).collect();
        let total: usize = lengths.iter().sum();
        let packed = cur.take(total);
        if !cur.pos.is_multiple_of(2) {
            cur.take(1);
        }
        let mut out = Vec::with_capacity(w * h);
        let mut offset = 0;
        for len in lengths {
            out.extend_from_slice(&unpack_row(&packed[offset..offset + len], w));
            offset += len;
        }
        out
    }

    #[test]
    fn composite_rgba_handles_straight_alpha_without_dark_edges() {
        let bottom = [255, 0, 0, 255, 10, 20, 30, 0];
        let top = [0, 0, 255, 128, 200, 100, 50, 128];
        let out = composite_rgba(2, 1, [bottom.as_slice(), top.as_slice()]);
        assert_eq!(out[0], 127);
        assert_eq!(out[1], 0);
        assert_eq!(out[2], 128);
        assert_eq!(out[3], 255);
        // 全透明底下叠加半透明像素，应保留原始前景颜色而非预乘暗色。
        assert_eq!(out[4..8], [200, 100, 50, 128]);
    }

    #[test]
    fn encode_psd_preserves_bounds_pixels_visibility_and_unicode_names() {
        let (w, h) = (7_u32, 5_u32);
        let mut bg = vec![0_u8; (w * h * 4) as usize];
        for (i, px) in bg.chunks_exact_mut(4).enumerate() {
            px.copy_from_slice([20 + i as u8, 40, 60, 255].as_slice());
        }
        let mut fg = vec![0_u8; (w * h * 4) as usize];
        // 在 (x=2..4, y=1..3) 画半透明块
        for y in 1..3 {
            for x in 2..4 {
                let idx = ((y * w + x) * 4) as usize;
                fg[idx..idx + 4].copy_from_slice(&[200, 50, 100, 120]);
            }
        }
        let mut hidden = vec![0_u8; (w * h * 4) as usize];
        hidden[0..4].copy_from_slice(&[1, 2, 3, 255]);
        let empty = vec![0_u8; (w * h * 4) as usize];

        let inputs = [
            PsdLayerInput {
                name: "背景（已补全）",
                visible: true,
                width: w,
                height: h,
                rgba: &bg,
            },
            PsdLayerInput {
                name: "前景 🚀素材",
                visible: true,
                width: w,
                height: h,
                rgba: &fg,
            },
            PsdLayerInput {
                name: "隐藏层",
                visible: false,
                width: w,
                height: h,
                rgba: &hidden,
            },
            PsdLayerInput {
                name: "空层",
                visible: true,
                width: w,
                height: h,
                rgba: &empty,
            },
        ];
        let bytes = encode_psd(w, h, &inputs).unwrap();

        let mut cur = Cursor::new(&bytes);
        assert_eq!(cur.take(4), b"8BPS");
        assert_eq!(cur.u16(), 1);
        cur.take(6);
        assert_eq!(cur.u16(), 3);
        assert_eq!(cur.u32(), h);
        assert_eq!(cur.u32(), w);
        assert_eq!(cur.u16(), 8);
        assert_eq!(cur.u16(), 3);
        assert_eq!(cur.u32(), 0);
        assert_eq!(cur.u32(), 0);

        let section_len = cur.u32() as usize;
        let section_start = cur.pos;
        let section_end = section_start + section_len;
        let layer_info_len = cur.u32() as usize;
        let layer_info_start = cur.pos;
        let layer_info_end = layer_info_start + layer_info_len;
        let count = cur.i16();
        assert_eq!(count, 4);

        let mut expected_rects = [(0, 0, h as i32, w as i32); 4];
        expected_rects[1] = (1, 2, 3, 4);
        expected_rects[2] = (0, 0, 1, 1);
        expected_rects[3] = (0, 0, 1, 1);

        let mut rects = Vec::new();
        for (idx, expected) in expected_rects.into_iter().enumerate() {
            let top = cur.i32();
            let left = cur.i32();
            let bottom = cur.i32();
            let right = cur.i32();
            assert_eq!((top, left, bottom, right), expected);
            rects.push((top, left, bottom, right));
            assert_eq!(cur.u16(), 4);
            let chans: Vec<(i16, u32)> = (0..4).map(|_| (cur.i16(), cur.u32())).collect();
            assert_eq!(
                chans.iter().map(|c| c.0).collect::<Vec<_>>(),
                vec![0, 1, 2, -1]
            );
            assert_eq!(cur.take(8), b"8BIMnorm");
            assert_eq!(cur.take(2), [255, 0]);
            assert_eq!(cur.take(2), [if idx == 2 { 2 } else { 0 }, 0]);

            let extra_len = cur.u32() as usize;
            let mut extra = Cursor::new(cur.take(extra_len));
            assert_eq!(extra.u32(), 0); // mask data length
            assert_eq!(extra.u32(), 0); // blending ranges length
            let pascal_len = extra.take(1)[0] as usize;
            assert!(pascal_len > 0);
            extra.take(pascal_len);
            while !extra.pos.is_multiple_of(4) {
                extra.take(1);
            }
            assert_eq!(extra.take(4), b"8BIM");
            assert_eq!(extra.take(4), b"luni");
            let block_size = extra.u32() as usize;
            let unicode_data = extra.take(block_size);
            if !block_size.is_multiple_of(2) {
                extra.take(1);
            }
            assert!(
                extra_len - extra.pos < 4,
                "extra 尾部对齐填充不应超过 3 字节"
            );
            while extra.pos < extra_len {
                assert_eq!(extra.take(1)[0], 0);
            }
            let mut unicode_cursor = Cursor::new(unicode_data);
            let unit_count = unicode_cursor.u32() as usize;
            assert_eq!(unicode_data.len(), 4 + unit_count * 2);
            let units: Vec<u16> = (0..unit_count).map(|_| unicode_cursor.u16()).collect();
            let decoded = String::from_utf16(&units).unwrap();
            assert_eq!(decoded, inputs[idx].name);
        }
        assert!(cur.pos <= layer_info_end);

        let originals = [&bg, &fg, &hidden, &empty];
        for (idx, &(top, left, bottom, right)) in rects.iter().enumerate() {
            let cw = (right - left) as usize;
            let ch = (bottom - top) as usize;
            let mut planes = Vec::new();
            for _ in 0..4 {
                planes.push(read_channel_block(&mut cur, cw, ch));
            }
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let dst = ((y * w as i32 + x) * 4) as usize;
                    if x >= left && x < right && y >= top && y < bottom {
                        let src = ((y - top) as usize) * cw + (x - left) as usize;
                        for c in 0..4 {
                            assert_eq!(planes[c][src], originals[idx][dst + c]);
                        }
                    } else {
                        assert_eq!(originals[idx][dst + 3], 0, "包围盒外原像素应为全透明");
                    }
                }
            }
        }
        assert_eq!(
            cur.pos, layer_info_end,
            "图层像素区应恰好结束于 layer_info 末尾"
        );
        assert_eq!(cur.u32(), 0, "global layer mask length 应为 0");
        assert_eq!(cur.pos, section_end);

        // 校验末尾合成预览（RLE 平面 RGB）。
        assert_eq!(cur.u16(), 1);
        let merged_lengths: Vec<usize> = (0..3 * h).map(|_| cur.u16() as usize).collect();
        let total_merged: usize = merged_lengths.iter().sum();
        let merged_packed = cur.take(total_merged);
        assert_eq!(cur.pos, bytes.len(), "合成预览后不应有多余字节");

        let mut merged_planes = [Vec::new(), Vec::new(), Vec::new()];
        let mut offset = 0;
        for (plane_idx, plane) in merged_planes.iter_mut().enumerate() {
            for row in 0..h as usize {
                let len = merged_lengths[plane_idx * h as usize + row];
                plane.extend_from_slice(&unpack_row(
                    &merged_packed[offset..offset + len],
                    w as usize,
                ));
                offset += len;
            }
        }
        assert_eq!(offset, total_merged);

        let visible_refs = [&bg[..], &fg[..]];
        let expected_composite = composite_rgba(w, h, visible_refs);
        for i in 0..(w * h) as usize {
            let px = &expected_composite[i * 4..i * 4 + 4];
            let a = f32::from(px[3]) / 255.0;
            for (c, plane) in merged_planes.iter().enumerate() {
                let expected = (f32::from(px[c]) * a + 255.0 * (1.0 - a)).round() as u8;
                assert_eq!(plane[i], expected);
            }
        }
    }

    #[test]
    fn encode_psd_rejects_mismatched_layer_size() {
        let data = vec![0_u8; 16];
        let layers = [PsdLayerInput {
            name: "a",
            visible: true,
            width: 2,
            height: 2,
            rgba: &data,
        }];
        assert!(encode_psd(4, 4, &layers).is_err());
        assert!(encode_psd(0, 4, &layers).is_err());
    }
}
