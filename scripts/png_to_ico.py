#!/usr/bin/env python3
"""Wrap a square PNG (up to 256x256) into a Windows .ico container (PNG-compressed entry, Vista+)."""
import struct
import sys


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit("Usage: png_to_ico.py <256x256.png> <output.ico>")
    png_path, ico_path = sys.argv[1], sys.argv[2]
    with open(png_path, "rb") as fh:
        png = fh.read()
    if len(png) < 24 or png[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"Not a valid PNG file: {png_path}")
    width, height = struct.unpack(">II", png[16:24])
    if width != height or width == 0 or width > 256:
        raise SystemExit(f"PNG for ICO must be square and <= 256x256, got {width}x{height}: {png_path}")

    side = 0 if width == 256 else width
    header = struct.pack("<HHH", 0, 1, 1)
    entry = struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(png), 6 + 16)
    with open(ico_path, "wb") as out:
        out.write(header + entry + png)
    print(f"Created {ico_path} ({width}x{height} PNG icon)")


if __name__ == "__main__":
    main()
