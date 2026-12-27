#!/usr/bin/env python3
"""Create a minimal PNG-backed ICNS file when iconutil is unavailable."""

from pathlib import Path
import struct
import sys


def write_icns(iconset: Path, output: Path) -> None:
    representations = [
        ("ic07", iconset / "icon_128x128.png"),
        ("ic08", iconset / "icon_256x256@2x.png"),
        ("ic09", iconset / "icon_512x512.png"),
        ("ic10", iconset / "icon_512x512@2x.png"),
    ]
    chunks = []
    for kind, source in representations:
        data = source.read_bytes()
        chunks.append(kind.encode("ascii") + struct.pack(">I", len(data) + 8) + data)
    body = b"".join(chunks)
    output.write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + body)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: png_to_icns.py ICONSET OUTPUT")
    write_icns(Path(sys.argv[1]), Path(sys.argv[2]))
