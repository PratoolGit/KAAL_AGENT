#!/usr/bin/env python3
"""Generate KAAL app icons without external image libraries.

Writes PNGs at the sizes Tauri bundles expect plus a Vista-style .ico that
wraps the 256px PNG.
"""

import struct
import zlib
from pathlib import Path

OUT = Path(__file__).resolve().parents[1] / "apps/desktop/src-tauri/icons"


def rounded_alpha(x: float, y: float, size: int, radius: float) -> float:
    r = radius
    cx = min(max(x, r), size - r)
    cy = min(max(y, r), size - r)
    dx, dy = x - cx, y - cy
    dist = (dx * dx + dy * dy) ** 0.5
    if dist <= r:
        return 1.0
    if dist <= r + 1:
        return max(0.0, r + 1 - dist)
    return 0.0


def pixel(x: int, y: int, size: int) -> tuple[int, int, int, int]:
    alpha = rounded_alpha(x + 0.5, y + 0.5, size, size * 0.22)
    if alpha <= 0:
        return (0, 0, 0, 0)
    t = (x + y) / (2 * size)
    # violet -> indigo -> cyan diagonal gradient
    if t < 0.55:
        k = t / 0.55
        r, g, b = 139 + (99 - 139) * k, 92 + (102 - 92) * k, 246 + (241 - 246) * k
    else:
        k = (t - 0.55) / 0.45
        r, g, b = 99 + (34 - 99) * k, 102 + (211 - 102) * k, 241 + (238 - 241) * k
    # draw a stylised K
    nx, ny = x / size, y / size
    stroke = 0.085
    in_vertical = abs(nx - 0.34) < stroke / 2 and 0.2 < ny < 0.8
    arm = abs((ny - 0.5) - (nx - 0.34) * -1.0) < stroke / 1.5 and 0.34 < nx < 0.68 and ny < 0.5
    leg = abs((ny - 0.5) - (nx - 0.34) * 1.0) < stroke / 1.5 and 0.34 < nx < 0.68 and ny > 0.5
    if in_vertical or arm or leg:
        r, g, b = 12, 13, 20
    return (int(r), int(g), int(b), int(alpha * 255))


def png(size: int) -> bytes:
    raw = bytearray()
    for y in range(size):
        raw.append(0)
        for x in range(size):
            raw.extend(pixel(x, y, size))

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )


def ico(images: list[tuple[int, bytes]]) -> bytes:
    header = struct.pack("<HHH", 0, 1, len(images))
    entries = b""
    offset = 6 + 16 * len(images)
    payload = b""
    for size, data in images:
        entries += struct.pack(
            "<BBBBHHII",
            size if size < 256 else 0,
            size if size < 256 else 0,
            0,
            0,
            1,
            32,
            len(data),
            offset + len(payload),
        )
        payload += data
    return header + entries + payload


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    sizes = {32: "32x32.png", 128: "128x128.png", 256: "128x128@2x.png", 512: "icon.png"}
    rendered: dict[int, bytes] = {}
    for size, name in sizes.items():
        data = png(size)
        rendered[size] = data
        (OUT / name).write_bytes(data)
    (OUT / "icon.ico").write_bytes(ico([(32, rendered[32]), (128, rendered[128]), (256, rendered[256])]))
    print(f"wrote {len(sizes) + 1} icon files to {OUT}")


if __name__ == "__main__":
    main()
