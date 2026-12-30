#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Genera los recursos de marca Kuruf para el mecanismo oficial de Chromium.

Uso:
    python chromium/overlay/tools/generate-branding.py [--out DIR]

Escribe en DIR (por defecto chromium/overlay/theme/) el arbol que
scripts/apply-branding.py copia sobre el arbol de Chromium 159:

    chrome/app/theme/kuruf/...                    (BRANDING, logos, win, linux)
    chrome/app/theme/default_100_percent/kuruf/...
    chrome/app/theme/default_200_percent/kuruf/...
    components/resources/default_100_percent/kuruf/...  (version UI)
    components/resources/default_200_percent/kuruf/...

Los PNG/ICO/XPM se generan con Python puro (stdlib, determinista) a partir de
chromium/overlay/icons/kuruf-*.png y de la geometria de generate-icons.py.
Los logotipos con texto ("Kuruf" con dieresis) y los dos banners de
shared_tab_groups usan System.Drawing via PowerShell si esta disponible; si no,
se genera solo el icono y se avisa por stdout. Los archivos de texto
(BRANDING, kuruf_behaviors.cc, components/vector_icons/kuruf/*.icon) son
estaticos y no los toca este generador.

Nada de lo generado aqui se ha compilado contra Chromium: la validacion real
requiere gn gen + autoninja (ver chromium/overlay/README.md).
"""

from __future__ import annotations

import argparse
import importlib.util
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

sys.dont_write_bytecode = True

HERE = Path(__file__).resolve().parent
OVERLAY = HERE.parent
ICONS = OVERLAY / "icons"

SIZES_EXISTING = (16, 32, 48, 128, 256)
ICO_SIZES = (16, 24, 32, 48, 64, 128, 256)
DIB_MAX = 48
VARIANTS = ("beta", "dev", "canary")

# Paleta del icono (coincide con generate-icons.py).
BG = (0x0F, 0x17, 0x2A)
SHIELD = (0x2D, 0xD4, 0xBF)
SHIELD_DARK = (0x0D, 0x94, 0x88)
INNER = (0x0B, 0x12, 0x20)
GLYPH = (0xF5, 0x9E, 0x0B)
XPM_PALETTE = (
    (BG, "a", "#0F172A"),
    (SHIELD, "b", "#2DD4BF"),
    (SHIELD_DARK, "c", "#0D9488"),
    (INNER, "d", "#0B1220"),
    (GLYPH, "e", "#F59E0B"),
)


def _load_generate_icons():
    spec = importlib.util.spec_from_file_location(
        "kuruf_generate_icons", HERE / "generate-icons.py"
    )
    if spec is None or spec.loader is None:
        raise RuntimeError("no se pudo cargar generate-icons.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


GI = _load_generate_icons()


# ---------------------------------------------------------------------------
# PNG (RGBA 8 bits, sin dependencias)
# ---------------------------------------------------------------------------


def encode_png(width: int, height: int, rows: list[bytes]) -> bytes:
    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    raw = b"".join(b"\x00" + bytes(row) for row in rows)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def decode_png(data: bytes) -> tuple[int, int, list[bytes]]:
    """Decodifica PNG no entrelazado de 8 bits (RGBA o RGB). Devuelve filas RGBA."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("no es un PNG")
    pos = 8
    idat = bytearray()
    width = height = bit_depth = color_type = interlace = None
    while pos < len(data):
        length = struct.unpack(">I", data[pos : pos + 4])[0]
        tag = data[pos + 4 : pos + 8]
        body = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if tag == b"IHDR":
            width, height, bit_depth, color_type, _, _, interlace = struct.unpack(
                ">IIBBBBB", body
            )
        elif tag == b"IDAT":
            idat += body
        elif tag == b"IEND":
            break
    if bit_depth != 8 or interlace != 0 or color_type not in (2, 6):
        raise ValueError(
            "PNG no soportado (bit_depth=%s color_type=%s interlace=%s)"
            % (bit_depth, color_type, interlace)
        )
    bpp = 4 if color_type == 6 else 3
    stride = width * bpp
    raw = zlib.decompress(bytes(idat))
    rows: list[bytes] = []
    prev = bytearray(stride)
    p = 0
    for _ in range(height):
        filter_type = raw[p]
        p += 1
        line = bytearray(raw[p : p + stride])
        p += stride
        if filter_type == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 0xFF
        elif filter_type == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 0xFF
        elif filter_type == 3:
            for i in range(stride):
                left = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif filter_type == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                pa = abs(b - c)
                pb = abs(a - c)
                pc = abs(a + b - 2 * c)
                if pa <= pb and pa <= pc:
                    pred = a
                elif pb <= pc:
                    pred = b
                else:
                    pred = c
                line[i] = (line[i] + pred) & 0xFF
        elif filter_type != 0:
            raise ValueError("filtro PNG no soportado: %s" % filter_type)
        prev = line
        if bpp == 3:
            rgba = bytearray(width * 4)
            for x in range(width):
                rgba[x * 4 : x * 4 + 3] = line[x * 3 : x * 3 + 3]
                rgba[x * 4 + 3] = 255
            rows.append(bytes(rgba))
        else:
            rows.append(bytes(line))
    return width, height, rows


def write_png(path: Path, rows: list[bytes], width: int, height: int) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(encode_png(width, height, rows))


def copy_file(src: Path, dst: Path) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dst)


def resize_rgba(
    rows: list[bytes], sw: int, sh: int, dw: int, dh: int
) -> list[bytes]:
    """Redimensionado bilineal RGBA (suficiente para placeholders y 2x)."""
    xs: list[tuple[int, int, int]] = []
    for dx in range(dw):
        fx = (dx + 0.5) * sw / dw - 0.5
        if fx < 0.0:
            fx = 0.0
        if fx > sw - 1:
            fx = float(sw - 1)
        x0 = int(fx)
        x1 = min(x0 + 1, sw - 1)
        xs.append((x0, x1, int(round((fx - x0) * 256))))
    out: list[bytes] = []
    for dy in range(dh):
        fy = (dy + 0.5) * sh / dh - 0.5
        if fy < 0.0:
            fy = 0.0
        if fy > sh - 1:
            fy = float(sh - 1)
        y0 = int(fy)
        y1 = min(y0 + 1, sh - 1)
        wy = (fy - y0) * 256.0
        r0 = rows[y0]
        r1 = rows[y1]
        line = bytearray(dw * 4)
        for dx, (x0, x1, wx) in enumerate(xs):
            wxf = wx
            i0 = x0 * 4
            i1 = x1 * 4
            o = dx * 4
            for c in range(4):
                top = r0[i0 + c] * (256 - wxf) + r0[i1 + c] * wxf
                bot = r1[i0 + c] * (256 - wxf) + r1[i1 + c] * wxf
                val = top * (256 - wy) + bot * wy
                line[o + c] = int(val / 65536.0 + 0.5)
        out.append(bytes(line))
    return out


# ---------------------------------------------------------------------------
# Iconos base
# ---------------------------------------------------------------------------


def icon_path(size: int) -> Path:
    return ICONS / ("kuruf-%d.png" % size)


def icon_png_bytes(size: int) -> bytes:
    if size in SIZES_EXISTING:
        return icon_path(size).read_bytes()
    ss = 4 if size <= 128 else 3
    rows = GI.render_png(size, supersample=ss)
    return encode_png(size, size, rows)


def icon_rows(size: int) -> list[bytes]:
    if size in SIZES_EXISTING:
        return decode_png(icon_path(size).read_bytes())[2]
    ss = 4 if size <= 128 else 3
    return GI.render_png(size, supersample=ss)


def mono_rows(size: int = 22, ss: int = 4) -> list[bytes]:
    """Silueta monocroma (escudo con hueco interior y K) para product_logo_22_mono."""
    scale = GI.SIZE / size
    outer = GI.OUTER_SHIELD
    inner = GI.INNER_SHIELD
    glyph = GI.GLYPH_POLYGONS
    samples = ss * ss
    rows: list[bytes] = []
    for py in range(size):
        row = bytearray()
        for px in range(size):
            ink = 0
            for sy in range(ss):
                y = (py + (sy + 0.5) / ss) * scale
                for sx in range(ss):
                    x = (px + (sx + 0.5) / ss) * scale
                    if not GI._inside_poly(x, y, outer):
                        continue
                    if GI._inside_poly(x, y, inner):
                        continue
                    if any(GI._inside_poly(x, y, g) for g in glyph):
                        continue
                    ink += 1
            alpha = int(round(ink * 255.0 / samples))
            row += bytes((0x0F, 0x17, 0x2A, alpha))
        rows.append(bytes(row))
    return rows


# ---------------------------------------------------------------------------
# ICO multirresolucion y XPM
# ---------------------------------------------------------------------------


def dib_frame(rows: list[bytes], size: int) -> bytes:
    xor = bytearray()
    for y in range(size - 1, -1, -1):
        row = rows[y]
        for x in range(size):
            r, g, b, a = row[x * 4 : x * 4 + 4]
            xor += bytes((b, g, r, a))
    and_stride = ((size + 31) // 32) * 4
    mask = bytearray(and_stride * size)
    for y in range(size):
        row = rows[size - 1 - y]
        base = y * and_stride
        for x in range(size):
            if row[x * 4 + 3] < 128:
                mask[base + x // 8] |= 0x80 >> (x % 8)
    header = struct.pack(
        "<IiiHHIIiiII",
        40,
        size,
        size * 2,
        1,
        32,
        0,
        len(xor) + len(mask),
        0,
        0,
        0,
        0,
    )
    return header + bytes(xor) + bytes(mask)


def build_ico() -> bytes:
    frames: list[tuple[int, bytes]] = []
    for size in ICO_SIZES:
        if size <= DIB_MAX:
            frames.append((size, dib_frame(icon_rows(size), size)))
        else:
            frames.append((size, icon_png_bytes(size)))
    header = struct.pack("<HHH", 0, 1, len(frames))
    offset = 6 + 16 * len(frames)
    entries = bytearray()
    blob = bytearray()
    for size, data in frames:
        entries += struct.pack(
            "<BBBBHHII",
            size if size < 256 else 0,
            size if size < 256 else 0,
            0,
            0,
            1,
            32,
            len(data),
            offset + len(blob),
        )
        blob += data
    return header + bytes(entries) + bytes(blob)


def quantize_pixel(r: int, g: int, b: int, a: int) -> str:
    if a < 128:
        return " "
    best = " "
    best_d = None
    for (pr, pg, pb), sym, _hexv in XPM_PALETTE:
        d = (r - pr) ** 2 + (g - pg) ** 2 + (b - pb) ** 2
        if best_d is None or d < best_d:
            best_d = d
            best = sym
    return best


def build_xpm(size: int = 32) -> str:
    _w, _h, rows = decode_png(icon_png_bytes(size))
    lines = [
        "/* XPM */",
        "/* Kuruf product_logo_%d.xpm - generado por generate-branding.py */" % size,
        "static char *kuruf_xpm[] = {",
        '"%d %d %d 1",' % (size, size, len(XPM_PALETTE) + 1),
        '"  c None",',
    ]
    for _rgb, sym, hexv in XPM_PALETTE:
        lines.append('"%s c %s",' % (sym, hexv))
    for y in range(size):
        row = rows[y]
        s = "".join(
            quantize_pixel(
                row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]
            )
            for x in range(size)
        )
        suffix = "," if y < size - 1 else ""
        lines.append('"%s"%s' % (s, suffix))
    lines.append("};")
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------------------
# System.Drawing (opcional): logotipo con texto y banners
# ---------------------------------------------------------------------------

PS_HELPER = r"""
param(
  [Parameter(Mandatory=$true)][string]$Out,
  [int]$Height = 22,
  [string]$Color = "202124",
  [string]$Icon = "",
  [string]$Mode = "wordmark",
  [string]$Bg = "0F172A",
  [switch]$WhiteText
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

function Get-Color([string]$hex) {
  $r = [Convert]::ToInt32($hex.Substring(0, 2), 16)
  $g = [Convert]::ToInt32($hex.Substring(2, 2), 16)
  $b = [Convert]::ToInt32($hex.Substring(4, 2), 16)
  return [System.Drawing.Color]::FromArgb(255, $r, $g, $b)
}

$text = "K" + [char]0x00FC + "r" + [char]0x00FC + "f"
$family = "Segoe UI"
$fmt = [System.Drawing.StringFormat]::GenericTypographic

if ($Mode -eq "banner") {
  $w = 512
  $h = 192
  $bmp = New-Object System.Drawing.Bitmap($w, $h, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
  $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
  $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
  $g.Clear((Get-Color $Bg))
  if ($Icon -ne "") {
    $img = [System.Drawing.Image]::FromFile($Icon)
    $g.DrawImage($img, 36, 36, 120, 120)
    $img.Dispose()
  }
  if ($WhiteText) { $tc = [System.Drawing.Color]::White } else { $tc = Get-Color "0F172A" }
  $font = New-Object System.Drawing.Font($family, [single]60, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
  $brush = New-Object System.Drawing.SolidBrush($tc)
  $g.DrawString($text, $font, $brush, [single]184, [single]58, $fmt)
  $bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
  $brush.Dispose(); $font.Dispose(); $g.Dispose(); $bmp.Dispose()
  exit 0
}

$fontPx = [single]([Math]::Round($Height * 0.80))
$font = New-Object System.Drawing.Font($family, $fontPx, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
$tmp = New-Object System.Drawing.Bitmap(4, 4, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$tg = [System.Drawing.Graphics]::FromImage($tmp)
$sz = $tg.MeasureString($text, $font, 2000, $fmt)
$tg.Dispose(); $tmp.Dispose()
$gap = [int][Math]::Round($Height * 0.16)
$w = $Height + $gap + [int][Math]::Ceiling($sz.Width) + 1
$bmp = New-Object System.Drawing.Bitmap($w, $Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::Transparent)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
$g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
if ($Icon -ne "") {
  $img = [System.Drawing.Image]::FromFile($Icon)
  $g.DrawImage($img, 0, 0, $Height, $Height)
  $img.Dispose()
}
$brush = New-Object System.Drawing.SolidBrush((Get-Color $Color))
$ty = [single](($Height - $sz.Height) / 2.0 + $Height * 0.02)
$g.DrawString($text, $font, $brush, [single]($Height + $gap), $ty, $fmt)
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$brush.Dispose(); $font.Dispose(); $g.Dispose(); $bmp.Dispose()
"""

_PS_FILE: Path | None = None
_PS_OK: bool | None = None


def _ps_helper() -> Path | None:
    global _PS_FILE
    if _PS_FILE is not None:
        return _PS_FILE
    fd, name = tempfile.mkstemp(prefix="kuruf-branding-", suffix=".ps1")
    import os

    os.close(fd)
    path = Path(name)
    path.write_text(PS_HELPER, encoding="ascii", newline="\n")
    _PS_FILE = path
    return path


def run_ps(args: list[str]) -> bool:
    global _PS_OK
    if sys.platform != "win32":
        _PS_OK = False
        return False
    helper = _ps_helper()
    if helper is None:
        return False
    cmd = [
        "powershell",
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        str(helper),
    ] + args
    try:
        proc = subprocess.run(
            cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=120
        )
    except Exception:
        _PS_OK = False
        return False
    if proc.returncode != 0:
        _PS_OK = False
        return False
    _PS_OK = True
    return True


def wordmark(out: Path, height: int, white: bool, icon256: Path) -> bool:
    out.parent.mkdir(parents=True, exist_ok=True)
    args = [
        "-Out",
        str(out),
        "-Height",
        str(height),
        "-Color",
        "FFFFFF" if white else "0F172A",
        "-Icon",
        str(icon256),
        "-Mode",
        "wordmark",
    ]
    if white:
        args.append("-WhiteText")
    if run_ps(args) and out.is_file():
        return True
    # Fallback: solo el icono a la altura pedida.
    rows = icon_rows(height)
    write_png(out, rows, height, height)
    return False


def banner(out: Path, dark: bool, icon256: Path) -> bool:
    out.parent.mkdir(parents=True, exist_ok=True)
    args = [
        "-Out",
        str(out),
        "-Icon",
        str(icon256),
        "-Mode",
        "banner",
        "-Bg",
        "0F172A" if dark else "F1F5F9",
    ]
    if dark:
        args.append("-WhiteText")
    if run_ps(args) and out.is_file():
        return True
    rows = icon_rows(256)
    write_png(out, rows, 256, 256)
    return False


def cleanup_ps() -> None:
    global _PS_FILE
    if _PS_FILE is not None:
        try:
            _PS_FILE.unlink()
        except OSError:
            pass
        _PS_FILE = None


# ---------------------------------------------------------------------------
# Construccion del arbol de marca
# ---------------------------------------------------------------------------


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--out",
        type=Path,
        default=None,
        help="Raiz de salida (por defecto chromium/overlay/theme)",
    )
    args = parser.parse_args()
    out_root = (args.out or (OVERLAY / "theme")).resolve()
    theme_root = out_root / "chrome" / "app" / "theme"
    k = theme_root / "kuruf"
    d100 = theme_root / "default_100_percent" / "kuruf"
    d200 = theme_root / "default_200_percent" / "kuruf"
    comp100 = out_root / "components" / "resources" / "default_100_percent" / "kuruf"
    comp200 = out_root / "components" / "resources" / "default_200_percent" / "kuruf"
    written: list[Path] = []

    def emit_png(path: Path, rows: list[bytes], w: int, h: int) -> None:
        write_png(path, rows, w, h)
        written.append(path)

    def emit_copy(src: Path, dst: Path) -> None:
        copy_file(src, dst)
        written.append(dst)

    def emit_icon(size: int, dst: Path) -> None:
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_bytes(icon_png_bytes(size))
        written.append(dst)

    icon256 = ICONS / "kuruf-256.png"

    # --- theme/kuruf: logos raiz ---
    for size in (16, 24, 32, 48, 64, 128, 256):
        if size in SIZES_EXISTING:
            emit_copy(icon_path(size), k / ("product_logo_%d.png" % size))
        else:
            emit_icon(size, k / ("product_logo_%d.png" % size))
    emit_png(k / "product_logo_22_mono.png", mono_rows(22), 22, 22)
    emit_copy(ICONS / "kuruf.svg", k / "product_logo.svg")
    # SVG estatico (sin animacion): Chromium solo exige que exista y sea SVG.
    emit_copy(ICONS / "kuruf.svg", k / "product_logo_animation.svg")

    # --- theme/kuruf/linux ---
    for size in (24, 48, 64, 128, 256):
        if size in SIZES_EXISTING:
            emit_copy(icon_path(size), k / "linux" / ("product_logo_%d.png" % size))
        else:
            emit_icon(size, k / "linux" / ("product_logo_%d.png" % size))
    (k / "linux").mkdir(parents=True, exist_ok=True)
    (k / "linux" / "product_logo_32.xpm").write_text(
        build_xpm(32), encoding="ascii", newline="\n"
    )
    written.append(k / "linux" / "product_logo_32.xpm")
    for variant in VARIANTS:
        for size in (24, 48, 64, 128, 256):
            dst = k / "linux" / ("product_logo_%d_%s.png" % (size, variant))
            if size in SIZES_EXISTING:
                emit_copy(icon_path(size), dst)
            else:
                emit_icon(size, dst)

    # --- theme/kuruf/win: .ico + tiles ---
    ico = build_ico()
    (k / "win").mkdir(parents=True, exist_ok=True)
    for name in (
        "chromium.ico",
        "chromium_doc.ico",
        "chromium_pdf.ico",
        "app_list.ico",
        "incognito.ico",
        "isolated.ico",
        "omnibox_everywhere.ico",
    ):
        path = k / "win" / name
        path.write_bytes(ico)
        written.append(path)

    # Tiles: Chromium 159 usa 600x600 (Logo) y 176x176 (SmallLogo), con el
    # icono centrado al ~36.7% (220 px y 118 px respectivamente).
    tile_dir = k / "win" / "tiles"
    logo_rows = icon_rows(220)
    small_rows = icon_rows(118)
    blank600 = [bytes(600 * 4) for _ in range(600)]
    blank176 = [bytes(176 * 4) for _ in range(176)]

    def paste(blank: list[bytes], src: list[bytes], src_size: int) -> list[bytes]:
        canvas_size = len(blank)
        off = (canvas_size - src_size) // 2
        out_rows = [bytearray(r) for r in blank]
        for y in range(src_size):
            out_rows[off + y][off * 4 : (off + src_size) * 4] = src[y]
        return [bytes(r) for r in out_rows]

    logo_tile = paste(blank600, logo_rows, 220)
    small_tile = paste(blank176, small_rows, 118)
    for name in ("Logo.png", "LogoBeta.png", "LogoCanary.png", "LogoDev.png"):
        emit_png(tile_dir / name, logo_tile, 600, 600)
    for name in (
        "SmallLogo.png",
        "SmallLogoBeta.png",
        "SmallLogoCanary.png",
        "SmallLogoDev.png",
    ):
        emit_png(tile_dir / name, small_tile, 176, 176)

    # --- default_100_percent/kuruf ---
    emit_copy(icon_path(16), d100 / "favicon_password_manager.png")
    emit_copy(icon_path(16), d100 / "favicon_chrome_password_manager.png")
    emit_copy(icon_path(16), d100 / "product_logo_16.png")
    emit_copy(icon_path(32), d100 / "product_logo_32.png")
    for variant in VARIANTS:
        emit_copy(
            icon_path(32), d100 / ("product_logo_32_%s.png" % variant)
        )
    emit_copy(icon_path(16), d100 / "webstore_icon_16.png")
    emit_copy(icon_path(32), d100 / "webstore_icon_32.png")
    emit_copy(icon_path(256), d100 / "webstore_icon.png")
    emit_copy(icon_path(16), d100 / "linux" / "product_logo_16.png")
    emit_copy(icon_path(32), d100 / "linux" / "product_logo_32.png")
    for variant in VARIANTS:
        emit_copy(
            icon_path(16),
            d100 / "linux" / ("product_logo_16_%s.png" % variant),
        )
        emit_copy(
            icon_path(32),
            d100 / "linux" / ("product_logo_32_%s.png" % variant),
        )

    # --- default_200_percent/kuruf (HiDPI; grit tambien sabe escalar desde 1x) ---
    emit_png(d200 / "favicon_password_manager.png", icon_rows(32), 32, 32)
    emit_png(d200 / "product_logo_16.png", icon_rows(32), 32, 32)
    emit_png(d200 / "product_logo_32.png", icon_rows(64), 64, 64)
    w256, h256, rows256 = decode_png(icon_path(256).read_bytes())
    rows512 = resize_rgba(rows256, w256, h256, 512, 512)
    emit_png(d200 / "webstore_icon.png", rows512, 512, 512)
    emit_png(d200 / "webstore_icon_16.png", icon_rows(32), 32, 32)
    emit_png(d200 / "webstore_icon_32.png", icon_rows(64), 64, 64)

    # --- Logotipos con texto (System.Drawing) y banners ---
    ps_failures: list[str] = []
    for height, base in ((22, d100), (44, d200)):
        for white in (False, True):
            name = "product_logo_name_22_white.png" if white else "product_logo_name_22.png"
            ok = wordmark(base / name, height, white, icon256)
            written.append(base / name)
            if not ok:
                ps_failures.append(str(base / name))
    for white in (False, True):
        name = "product_logo_enterprise_white.png" if white else "product_logo_enterprise.png"
        ok = wordmark(d100 / name, 22, white, icon256)
        written.append(d100 / name)
        if not ok:
            ps_failures.append(str(d100 / name))
    for dark in (True, False):
        name = "shared_tab_groups_dark.png" if dark else "shared_tab_groups_light.png"
        ok = banner(d100 / name, dark, icon256)
        written.append(d100 / name)
        if not ok:
            ps_failures.append(str(d100 / name))

    # --- components/resources: logos de version_ui_scaled_resources.grdp ---
    # En Chromium son 171x32 (1x) y 342x64 (2x) para product_logo[_white].png,
    # y 16x16 / 32x32 para favicon_product.png. El wordmark Kueruf es mas
    # corto; se mantiene la altura (32 / 64).
    for height, base in ((32, comp100), (64, comp200)):
        for white in (False, True):
            name = "product_logo_white.png" if white else "product_logo.png"
            ok = wordmark(base / name, height, white, icon256)
            written.append(base / name)
            if not ok:
                ps_failures.append(str(base / name))
    emit_png(comp100 / "favicon_product.png", icon_rows(16), 16, 16)
    emit_png(comp200 / "favicon_product.png", icon_rows(32), 32, 32)
    cleanup_ps()

    print("Generados %d archivos en %s" % (len(written), out_root))
    for path in written:
        rel = path.relative_to(out_root).as_posix()
        print("  %s (%d bytes)" % (rel, path.stat().st_size))
    if ps_failures:
        print(
            "AVISO: System.Drawing no disponible; estos archivos usan solo el icono:"
        )
        for item in ps_failures:
            print("  - %s" % item)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
