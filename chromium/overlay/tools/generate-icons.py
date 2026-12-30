#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Genera los iconos de Kuruf (SVG + PNG) sin dependencias externas.

Uso:
    python3 chromium/overlay/tools/generate-icons.py [--out DIR]

Escribe en DIR (por defecto chromium/overlay/icons/):
    kuruf.svg             icono vectorial principal (256x256)
    kuruf-symbolic.svg    version monocroma para bandejas/temas oscuros
    kuruf-16.png ... kuruf-256.png  iconos raster con antialiasing (supersampling)

El diseno es geometrico y deterministico: escudo teal sobre cuadrado oscuro
redondeado con una "K" ambar. Sin timestamps ni aleatoriedad: ejecutar dos veces
produce exactamente los mismos bytes.
"""

from __future__ import annotations

import argparse
import struct
import zlib
from pathlib import Path

SIZE = 256
BG = (0x0F, 0x17, 0x2A)
SHIELD = (0x2D, 0xD4, 0xBF)
SHIELD_DARK = (0x0D, 0x94, 0x88)
INNER = (0x0B, 0x12, 0x20)
GLYPH = (0xF5, 0x9E, 0x0B)

# Coordenadas en el lienzo 256x256.
OUTER_SHIELD = [(64, 48), (192, 48), (192, 128), (128, 212), (64, 128)]
INNER_SHIELD = [(84, 66), (172, 66), (172, 122), (128, 184), (84, 122)]
GLYPH_POLYGONS = [
    [(106, 88), (122, 88), (122, 164), (106, 164)],              # asta vertical
    [(122, 120), (148, 88), (165, 88), (130, 132), (122, 132)],  # brazo superior
    [(122, 124), (131, 124), (165, 164), (148, 164)],            # brazo inferior
]

SVG_MAIN = """<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256" role="img" aria-label="Kuruf">
  <title>Kuruf</title>
  <defs>
    <linearGradient id="shield" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#2DD4BF"/>
      <stop offset="1" stop-color="#0D9488"/>
    </linearGradient>
  </defs>
  <rect x="8" y="8" width="240" height="240" rx="52" fill="#0F172A"/>
  <rect x="9" y="9" width="238" height="238" rx="51" fill="none" stroke="#1E293B" stroke-width="2"/>
  <polygon points="64,48 192,48 192,128 128,212 64,128" fill="url(#shield)"/>
  <polygon points="84,66 172,66 172,122 128,184 84,122" fill="#0B1220"/>
  <g fill="#F59E0B">
    <polygon points="106,88 122,88 122,164 106,164"/>
    <polygon points="122,120 148,88 165,88 130,132 122,132"/>
    <polygon points="122,124 131,124 165,164 148,164"/>
  </g>
</svg>
"""

SVG_SYMBOLIC = """<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256" role="img" aria-label="Kuruf symbolic">
  <title>Kuruf (symbolic)</title>
  <g fill="currentColor">
    <polygon points="106,88 122,88 122,164 106,164"/>
    <polygon points="122,120 148,88 165,88 130,132 122,132"/>
    <polygon points="122,124 131,124 165,164 148,164"/>
  </g>
  <polygon points="64,48 192,48 192,128 128,212 64,128" fill="none" stroke="currentColor" stroke-width="12" stroke-linejoin="round"/>
</svg>
"""


def _inside_poly(x: float, y: float, poly: list[tuple[int, int]]) -> bool:
    inside = False
    n = len(poly)
    j = n - 1
    for i in range(n):
        xi, yi = poly[i]
        xj, yj = poly[j]
        if (yi > y) != (yj > y):
            x_cross = (xj - xi) * (y - yi) / (yj - yi) + xi
            if x < x_cross:
                inside = not inside
        j = i
    return inside


def _inside_background(x: float, y: float) -> bool:
    """Cuadrado [8,248]^2 con esquinas redondeadas de radio 52."""
    if not (8.0 <= x <= 248.0 and 8.0 <= y <= 248.0):
        return False
    if 60.0 <= x <= 196.0 or 60.0 <= y <= 196.0:
        return True
    cx = 60.0 if x < 60.0 else 196.0
    cy = 60.0 if y < 60.0 else 196.0
    return (x - cx) ** 2 + (y - cy) ** 2 <= 52.0 ** 2


def _lerp(a: tuple[int, int, int], b: tuple[int, int, int], t: float) -> tuple[int, int, int]:
    t = min(1.0, max(0.0, t))
    return (
        round(a[0] + (b[0] - a[0]) * t),
        round(a[1] + (b[1] - a[1]) * t),
        round(a[2] + (b[2] - a[2]) * t),
    )


def _write_png(path: Path, width: int, height: int, rows: list[bytes]) -> None:
    """Escribe PNG RGBA (8 bits) deterministico (sin chunks auxiliares)."""

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    raw = b"".join(b"\x00" + row for row in rows)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", ihdr)
    png += chunk(b"IDAT", zlib.compress(raw, 9))
    png += chunk(b"IEND", b"")
    path.write_bytes(png)


def _bbox(poly: list[tuple[int, int]]) -> tuple[int, int, int, int]:
    xs = [p[0] for p in poly]
    ys = [p[1] for p in poly]
    return min(xs), min(ys), max(xs), max(ys)


def render_png(size: int, supersample: int) -> list[bytes]:
    scale = SIZE / size
    outer_box = _bbox(OUTER_SHIELD)
    inner_box = _bbox(INNER_SHIELD)
    glyph_boxes = [_bbox(p) for p in GLYPH_POLYGONS]
    samples = supersample * supersample
    rows: list[bytes] = []
    for py in range(size):
        row = bytearray()
        for px in range(size):
            r = g = b = a = 0
            for sy in range(supersample):
                y = (py + (sy + 0.5) / supersample) * scale
                for sx in range(supersample):
                    x = (px + (sx + 0.5) / supersample) * scale
                    if not _inside_background(x, y):
                        continue
                    cr, cg, cb, ca = BG[0], BG[1], BG[2], 255
                    if (
                        outer_box[0] <= x <= outer_box[2]
                        and outer_box[1] <= y <= outer_box[3]
                        and _inside_poly(x, y, OUTER_SHIELD)
                    ):
                        t = (y - 48.0) / (212.0 - 48.0)
                        cr, cg, cb = _lerp(SHIELD, SHIELD_DARK, t)
                    if (
                        inner_box[0] <= x <= inner_box[2]
                        and inner_box[1] <= y <= inner_box[3]
                        and _inside_poly(x, y, INNER_SHIELD)
                    ):
                        cr, cg, cb = INNER
                    for poly, (x0, y0, x1, y1) in zip(GLYPH_POLYGONS, glyph_boxes):
                        if x0 <= x <= x1 and y0 <= y <= y1 and _inside_poly(x, y, poly):
                            cr, cg, cb = GLYPH
                            break
                    r += cr
                    g += cg
                    b += cb
                    a += ca
            row += bytes(
                (
                    round(r / samples),
                    round(g / samples),
                    round(b / samples),
                    round(a / samples),
                )
            )
        rows.append(bytes(row))
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--out",
        type=Path,
        default=Path(__file__).resolve().parent.parent / "icons",
        help="Directorio de salida (por defecto chromium/overlay/icons)",
    )
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "kuruf.svg").write_text(SVG_MAIN, encoding="utf-8", newline="\n")
    (args.out / "kuruf-symbolic.svg").write_text(SVG_SYMBOLIC, encoding="utf-8", newline="\n")
    for size in (16, 32, 48, 128, 256):
        supersample = 4 if size <= 128 else 3
        rows = render_png(size, supersample=supersample)
        _write_png(args.out / f"kuruf-{size}.png", size, size, rows)
        print(f"escrito kuruf-{size}.png ({size}x{size}, supersampling {supersample}x)")
    print("escrito kuruf.svg")
    print("escrito kuruf-symbolic.svg")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
