#!/usr/bin/env python3
"""Build a full-bleed, fully opaque square icon from a transparent-margin macOS logo PNG.

macOS applies its own squircle mask to the whole icon canvas. When the source PNG has a
transparent margin around an inner rounded card, macOS fills that transparent margin with its
default light squircle backing plate, producing a white/light ring around the icon.

This script keeps all opaque interior pixels untouched and bleeds the surrounding background
colors into the transparent margin (and under anti-aliased edge pixels) so the output is a
1024x1024 (or source-sized) square with alpha=255 everywhere. Pure stdlib, no Pillow required.
"""

import struct
import sys
import zlib
from pathlib import Path


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    if pb <= pc:
        return b
    return c


def read_png_rgba(path: Path) -> tuple[int, int, bytearray]:
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"Not a PNG file: {path}")
    pos = 8
    width = height = 0
    bit_depth = color_type = interlace = 0
    idat = bytearray()
    while pos < len(data):
        length = struct.unpack(">I", data[pos : pos + 4])[0]
        ctype = data[pos + 4 : pos + 8]
        chunk = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if ctype == b"IHDR":
            width, height, bit_depth, color_type, _comp, _filt, interlace = struct.unpack(
                ">IIBBBBB", chunk
            )
        elif ctype == b"IDAT":
            idat.extend(chunk)
        elif ctype == b"IEND":
            break

    if bit_depth != 8 or color_type not in (2, 6) or interlace != 0:
        raise SystemExit(
            f"Unsupported PNG format (bit_depth={bit_depth}, color_type={color_type}, "
            f"interlace={interlace}); expected 8-bit RGB/RGBA non-interlaced: {path}"
        )
    bpp = 4 if color_type == 6 else 3
    stride = width * bpp
    raw = zlib.decompress(bytes(idat))
    if len(raw) != (stride + 1) * height:
        raise SystemExit(f"Unexpected PNG decompressed size in {path}")

    rgba = bytearray(width * height * 4)
    prev = bytearray(stride)
    src_pos = 0
    for y in range(height):
        ftype = raw[src_pos]
        line = bytearray(raw[src_pos + 1 : src_pos + 1 + stride])
        src_pos += stride + 1
        if ftype == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 0xFF
        elif ftype == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 0xFF
        elif ftype == 3:
            for i in range(stride):
                left = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif ftype == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + _paeth(a, b, c)) & 0xFF
        elif ftype != 0:
            raise SystemExit(f"Unknown PNG filter {ftype} in {path}")
        prev = line
        if bpp == 4:
            rgba[y * stride : (y + 1) * stride] = line
        else:
            row_base = y * width * 4
            for x in range(width):
                o = row_base + x * 4
                s = x * 3
                rgba[o] = line[s]
                rgba[o + 1] = line[s + 1]
                rgba[o + 2] = line[s + 2]
                rgba[o + 3] = 255
    return width, height, rgba


def write_png_rgba(path: Path, width: int, height: int, rgba: bytearray) -> None:
    stride = width * 4
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])
    compressed = zlib.compress(bytes(raw), 9)

    def chunk(ctype: bytes, payload: bytes) -> bytes:
        return (
            struct.pack(">I", len(payload))
            + ctype
            + payload
            + struct.pack(">I", zlib.crc32(ctype + payload) & 0xFFFFFFFF)
        )

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", compressed) + chunk(b"IEND", b"")
    )


def _harmonic_background(width: int, height: int, rgba: bytearray, grid_max: int = 256):
    """Solve Laplace's equation outside the opaque card via multigrid relaxation.

    Produces a smooth, low-frequency continuation of the card colors over the whole canvas.
    """
    n = grid_max
    # Box-downsample source to n x n (premultiplied averages).
    small = [(0.0, 0.0, 0.0, 0.0)] * (n * n)
    sx = width / n
    sy = height / n
    for gy in range(n):
        y0, y1 = int(gy * sy), max(int(gy * sy) + 1, int((gy + 1) * sy))
        y1 = min(y1, height)
        for gx in range(n):
            x0, x1 = int(gx * sx), max(int(gx * sx) + 1, int((gx + 1) * sx))
            x1 = min(x1, width)
            sr = sg = sb = sa = 0.0
            count = (y1 - y0) * (x1 - x0)
            for y in range(y0, y1):
                base = y * width
                for x in range(x0, x1):
                    o = (base + x) * 4
                    a = rgba[o + 3] / 255.0
                    sr += rgba[o] * a
                    sg += rgba[o + 1] * a
                    sb += rgba[o + 2] * a
                    sa += a
            small[gy * n + gx] = (sr / count, sg / count, sb / count, sa / count)

    # Coarse-to-fine multigrid relaxation over unknown (non-opaque) pixels.
    sizes = [16, 32, 64, 128, n]
    sizes = [s for s in sizes if s <= n]
    if sizes[-1] != n:
        sizes.append(n)

    prev_w = prev_h = 0
    prev_rgb: list[tuple[float, float, float]] = []
    prev_known: list[bool] = []
    prev_vals: list[tuple[float, float, float]] = []

    for idx_s, s in enumerate(sizes):
        # Sample small grid at s x s resolution by box averaging blocks of n/s.
        step = n // s
        rgb: list[tuple[float, float, float]] = []
        known: list[bool] = []
        cur: list[tuple[float, float, float]] = []
        for gy in range(s):
            for gx in range(s):
                sr = sg = sb = sa = 0.0
                for yy in range(gy * step, (gy + 1) * step):
                    for xx in range(gx * step, (gx + 1) * step):
                        p = small[yy * n + xx]
                        sr += p[0]
                        sg += p[1]
                        sb += p[2]
                        sa += p[3]
                cnt = step * step
                is_known = (sa / cnt) >= 0.97
                known.append(is_known)
                rgb.append((sr / cnt, sg / cnt, sb / cnt))
                if is_known:
                    r, g, b = sr / cnt, sg / cnt, sb / cnt
                elif prev_w == 0 or prev_h == 0:
                    r, g, b = (24.0, 24.0, 38.0)
                else:
                    # Bilinear interpolation from previous coarser solution.
                    import math

                    fx = (gx + 0.5) * prev_w / s - 0.5
                    fy = (gy + 0.5) * prev_h / s - 0.5
                    ix = max(0, min(prev_w - 1, math.floor(fx)))
                    iy = max(0, min(prev_h - 1, math.floor(fy)))
                    ix1 = min(prev_w - 1, ix + 1)
                    iy1 = min(prev_h - 1, iy + 1)
                    tx = max(0.0, min(1.0, fx - math.floor(fx)))
                    ty = max(0.0, min(1.0, fy - math.floor(fy)))
                    c00, c10 = prev_vals[iy * prev_w + ix], prev_vals[iy * prev_w + ix1]
                    c01, c11 = prev_vals[iy1 * prev_w + ix], prev_vals[iy1 * prev_w + ix1]
                    r = (c00[0] * (1 - tx) + c10[0] * tx) * (1 - ty) + (c01[0] * (1 - tx) + c11[0] * tx) * ty
                    g = (c00[1] * (1 - tx) + c10[1] * tx) * (1 - ty) + (c01[1] * (1 - tx) + c11[1] * tx) * ty
                    b = (c00[2] * (1 - tx) + c10[2] * tx) * (1 - ty) + (c01[2] * (1 - tx) + c11[2] * tx) * ty
                cur.append((r, g, b))

        iterations = 200 if idx_s == 0 else 70
        for _ in range(iterations):
            nxt = list(cur)
            for y in range(s):
                ym = (y - 1) if y > 0 else 0
                yp = (y + 1) if y < s - 1 else s - 1
                row = y * s
                for x in range(s):
                    i = row + x
                    if known[i]:
                        continue
                    xm = (x - 1) if x > 0 else 0
                    xp = (x + 1) if x < s - 1 else s - 1
                    l, r = cur[row + xm], cur[row + xp]
                    t, b = cur[ym * s + x], cur[yp * s + x]
                    nxt[i] = ((l[0] + r[0] + t[0] + b[0]) * 0.25,
                              (l[1] + r[1] + t[1] + b[1]) * 0.25,
                              (l[2] + r[2] + t[2] + b[2]) * 0.25)
            cur = nxt

        prev_w = prev_h = s
        prev_rgb = rgb
        prev_known = known
        prev_vals = cur

    # Bilinear upsample n x n harmonic field to full resolution.
    field = [(0.0, 0.0, 0.0)] * (width * height)
    scale = n / width
    for y in range(height):
        fy = (y + 0.5) * scale - 0.5
        iy = max(0, min(n - 1, int(fy)))
        iy1 = min(n - 1, iy + 1)
        ty = fy - int(fy)
        if ty < 0:
            ty = 0.0
        for x in range(width):
            fx = (x + 0.5) * scale - 0.5
            ix = max(0, min(n - 1, int(fx)))
            ix1 = min(n - 1, ix + 1)
            tx = fx - int(fx)
            if tx < 0:
                tx = 0.0
            c00, c10 = prev_vals[iy * n + ix], prev_vals[iy * n + ix1]
            c01, c11 = prev_vals[iy1 * n + ix], prev_vals[iy1 * n + ix1]
            field[y * width + x] = (
                (c00[0] * (1 - tx) + c10[0] * tx) * (1 - ty) + (c01[0] * (1 - tx) + c11[0] * tx) * ty,
                (c00[1] * (1 - tx) + c10[1] * tx) * (1 - ty) + (c01[1] * (1 - tx) + c11[1] * tx) * ty,
                (c00[2] * (1 - tx) + c10[2] * tx) * (1 - ty) + (c01[2] * (1 - tx) + c11[2] * tx) * ty,
            )
    return field


def _find_card_bounds(width: int, height: int, rgba: bytearray) -> tuple[int, int, int, int]:
    left, top, right, bottom = width, height, 0, 0
    for y in range(0, height, 2):
        row = y * width
        for x in range(0, width, 2):
            if rgba[(row + x) * 4 + 3] > 250:
                if x < left:
                    left = x
                if x > right:
                    right = x
                if y < top:
                    top = y
                if y > bottom:
                    bottom = y
    return left, top, right, bottom


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit("Usage: make_macos_icon.py <input.png> <output-fullbleed.png>")
    src, dst = Path(sys.argv[1]), Path(sys.argv[2])
    width, height, rgba = read_png_rgba(src)

    left, top, right, bottom = _find_card_bounds(width, height, rgba)
    card_cx = (left + right) / 2.0
    card_cy = (top + bottom) / 2.0
    # Scale so the source card's rounded rim and border lie outside macOS's squircle mask,
    # leaving one seamless full-bleed dark icon with the L + sparkle glyph centered.
    scale = 1.41

    scaled = bytearray(width * height * 4)
    for y in range(height):
        sy = min(height - 1.001, max(0.0, card_cy + (y - height / 2.0) / scale))
        iy = int(sy)
        ty = sy - iy
        iy1 = min(height - 1, iy + 1)
        for x in range(width):
            sx = min(width - 1.001, max(0.0, card_cx + (x - width / 2.0) / scale))
            ix = int(sx)
            tx = sx - ix
            ix1 = min(width - 1, ix + 1)
            o = (y * width + x) * 4
            for c in range(4):
                p00 = rgba[(iy * width + ix) * 4 + c]
                p10 = rgba[(iy * width + ix1) * 4 + c]
                p01 = rgba[(iy1 * width + ix) * 4 + c]
                p11 = rgba[(iy1 * width + ix1) * 4 + c]
                scaled[o + c] = round(
                    (p00 * (1 - tx) + p10 * tx) * (1 - ty) + (p01 * (1 - tx) + p11 * tx) * ty
                )

    field = _harmonic_background(width, height, scaled, grid_max=128)

    out = bytearray(len(scaled))
    for idx in range(width * height):
        o = idx * 4
        a = scaled[o + 3]
        fr, fg, fb = field[idx]
        if a == 255:
            out[o], out[o + 1], out[o + 2], out[o + 3] = scaled[o], scaled[o + 1], scaled[o + 2], 255
        else:
            inv = 255 - a
            out[o] = max(0, min(255, round((scaled[o] * a + fr * inv) / 255)))
            out[o + 1] = max(0, min(255, round((scaled[o + 1] * a + fg * inv) / 255)))
            out[o + 2] = max(0, min(255, round((scaled[o + 2] * a + fb * inv) / 255)))
            out[o + 3] = 255

    write_png_rgba(dst, width, height, out)
    print(f"Created full-bleed icon {dst} ({width}x{height}, opaque alpha=255, card scale={scale})")


if __name__ == "__main__":
    main()
