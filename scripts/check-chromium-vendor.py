#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Verificacion offline del arbol vendorizado de ungoogled-chromium de Kuruf.

Comprueba, sin acceso a red:
  1. Que todos los archivos listados en SHA256SUMS existen y su SHA-256 coincide.
  2. Que no hay archivos sin listar en el arbol vendorizado (salvo SHA256SUMS).
  3. Que patches/series referencia patches existentes (sin duplicados ni rutas
     que escapen de patches/) y que no hay .patch huerfanos fuera de series.
  4. Que chromium_version.txt, revision.txt y los archivos de configuracion
     principales existen y tienen los valores fijados por Kuruf.
  5. Lo mismo para el vendor de ungoogled-chromium-windows
     (chromium/upstream/ungoogled-chromium-windows): SHA256SUMS (permitiendo
     archivos extra no listados, como VENDORING.md), patches/series sin
     huerfanos y tag 159.0.8154.112-1.1 documentado en VENDORING.md, series o
     README.md.

Uso:
    python3 scripts/check-chromium-vendor.py [--vendor-dir RUTA]
                                             [--windows-vendor-dir RUTA] [--quiet]

Por defecto se verifican los dos vendors del repositorio. Si se pasa
--vendor-dir, solo se verifica ese arbol principal (y el de Windows si se pasa
--windows-vendor-dir).

Codigo de salida: 0 si todo es correcto; 1 si hay algun error.
Las salidas son solo ASCII para verse bien en consolas Windows (cp850/cp1252).
"""

from __future__ import annotations

import argparse
import hashlib
import re
import sys
from pathlib import Path

# Version fijada por Kuruf (ver docs/CHROMIUM_FORK.md).
EXPECTED_CHROMIUM_VERSION = "159.0.8154.112"
EXPECTED_UPSTREAM_TAG = "159.0.8154.112-1"
EXPECTED_REVISION = "1"
# Vendor de parches especificos de Windows (ungoogled-chromium-windows).
EXPECTED_WIN_UPSTREAM_TAG = "159.0.8154.112-1.1"

# Archivos que deben existir si o si ademas de los cubiertos por SHA256SUMS.
REQUIRED_FILES = (
    "chromium_version.txt",
    "revision.txt",
    "flags.gn",
    "pruning.list",
    "domain_substitution.list",
    "domain_regex.list",
    "downloads.ini",
    "LICENSE",
    "README.md",
    "patches/series",
    "utils/patches.py",
    "utils/domain_substitution.py",
    "utils/prune_binaries.py",
    "utils/downloads.py",
    "utils/_common.py",
)

# Vendor de ungoogled-chromium-windows: solo se exige lo esencial; VENDORING.md
# y cualquier otro archivo extra (no listado en SHA256SUMS) estan permitidos.
WINDOWS_REQUIRED_FILES = (
    "SHA256SUMS",
    "LICENSE",
    "README.md",
    "downloads.ini",
    "flags.windows.gn",
    "patches/series",
)

# Fuentes donde puede/documenta aparecer el tag de ungoogled-chromium-windows.
WINDOWS_TAG_FILES = ("VENDORING.md", "patches/series", "README.md")
# Tag de version Windows: 159.0.8154.112-1.1 (no confundir con el tag base -1).
WINDOWS_TAG_RE = re.compile(r"\b159\.0\.8154\.112-\d+\.\d+(?:\.\d+)*\b")

HASH_LINE_RE = re.compile(r"^([0-9a-f]{64})  (.+)$")


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def safe_relpath(rel: str) -> bool:
    """True si ``rel`` es una ruta relativa POSIX sin escapes ni absolutos."""
    if not rel or rel.startswith("/") or "\\" in rel or ":" in rel:
        return False
    parts = rel.split("/")
    return all(part not in ("", ".", "..") for part in parts)


def parse_series(series_path: Path) -> list[str]:
    """Parsea ``patches/series`` igual que ``utils/_common.py:parse_series``."""
    entries: list[str] = []
    for raw in series_path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        entry = line.split(" #", 1)[0].strip()
        if entry:
            entries.append(entry)
    return entries


def verify_sums(
    vendor_dir: Path,
    errors: list[str],
    *,
    prefix: str = "",
    allow_extra: bool = False,
) -> tuple[list[str], list[str]]:
    """Verifica SHA256SUMS contra los archivos en disco.

    Devuelve (rutas listadas, archivos extra presentes en disco y no listados).
    Con ``allow_extra=True`` los extras se devuelven pero no son error.
    """
    listed: list[str] = []
    extras: list[str] = []
    sums_path = vendor_dir / "SHA256SUMS"
    if not sums_path.is_file():
        errors.append(f"{prefix}Falta SHA256SUMS")
        return listed, extras

    lines = sums_path.read_text(encoding="utf-8").splitlines()
    if not lines:
        errors.append(f"{prefix}SHA256SUMS esta vacio")
    seen: set[str] = set()
    for number, line in enumerate(lines, start=1):
        if not line.strip():
            continue
        match = HASH_LINE_RE.match(line)
        if not match:
            errors.append(f"{prefix}SHA256SUMS:{number}: formato invalido")
            continue
        expected_hash, rel = match.group(1), match.group(2)
        if not safe_relpath(rel):
            errors.append(f"{prefix}SHA256SUMS:{number}: ruta insegura: {rel!r}")
            continue
        if rel in seen:
            errors.append(f"{prefix}SHA256SUMS:{number}: entrada duplicada: {rel}")
            continue
        seen.add(rel)
        listed.append(rel)
        target = vendor_dir / rel
        if not target.is_file():
            errors.append(f"{prefix}SHA256SUMS:{number}: falta el archivo {rel}")
            continue
        actual_hash = sha256_file(target)
        if actual_hash != expected_hash:
            errors.append(
                f"{prefix}SHA-256 no coincide para {rel} "
                f"(esperado {expected_hash[:12]}..., real {actual_hash[:12]}...)"
            )

    on_disk: set[str] = set()
    for path in vendor_dir.rglob("*"):
        if path.is_file():
            rel = path.relative_to(vendor_dir).as_posix()
            if rel != "SHA256SUMS":
                on_disk.add(rel)
    extras = sorted(on_disk - seen)
    if not allow_extra:
        for rel in extras:
            errors.append(f"{prefix}Archivo presente pero no listado en SHA256SUMS: {rel}")
    return listed, extras


def verify_series(
    patches_dir: Path,
    errors: list[str],
    *,
    prefix: str = "",
) -> list[str]:
    """Verifica ``patches/series``: patches existentes y sin .patch huerfanos."""
    series_path = patches_dir / "series"
    if not series_path.is_file():
        return []
    series = parse_series(series_path)
    if not series:
        errors.append(f"{prefix}patches/series no contiene ningun patch")
    seen: set[str] = set()
    for entry in series:
        if not safe_relpath(entry):
            errors.append(f"{prefix}patches/series: ruta insegura: {entry!r}")
            continue
        if entry in seen:
            errors.append(f"{prefix}patches/series: entrada duplicada: {entry}")
            continue
        seen.add(entry)
        patch_path = patches_dir / entry
        if not patch_path.is_file():
            errors.append(f"{prefix}patches/series: no existe patches/{entry}")
        elif patch_path.stat().st_size == 0:
            errors.append(f"{prefix}patches/series: patch vacio: patches/{entry}")
        elif not entry.endswith(".patch"):
            errors.append(f"{prefix}patches/series: el patch no termina en .patch: {entry}")

    disk_patches = {
        path.relative_to(patches_dir).as_posix()
        for path in patches_dir.rglob("*.patch")
        if path.is_file()
    }
    for entry in sorted(disk_patches - seen):
        errors.append(f"{prefix}Patch en disco no incluido en patches/series: {entry}")
    return series


def check_vendor(vendor_dir: Path, quiet: bool = False) -> list[str]:
    errors: list[str] = []

    def info(message: str) -> None:
        if not quiet:
            print(message)

    if not vendor_dir.is_dir():
        return [f"No existe el directorio vendorizado: {vendor_dir}"]

    # 1. Archivos obligatorios.
    for rel in REQUIRED_FILES:
        if not (vendor_dir / rel).is_file():
            errors.append(f"Falta archivo obligatorio: {rel}")

    # 2. Version y revision fijadas.
    version_file = vendor_dir / "chromium_version.txt"
    if version_file.is_file():
        version = version_file.read_text(encoding="utf-8").strip()
        if version != EXPECTED_CHROMIUM_VERSION:
            errors.append(
                f"chromium_version.txt={version!r}; se esperaba {EXPECTED_CHROMIUM_VERSION!r}"
            )
    revision_file = vendor_dir / "revision.txt"
    if revision_file.is_file():
        revision = revision_file.read_text(encoding="utf-8").strip()
        if revision != EXPECTED_REVISION:
            errors.append(
                f"revision.txt={revision!r}; se esperaba {EXPECTED_REVISION!r} "
                f"(tag {EXPECTED_UPSTREAM_TAG})"
            )

    # 3. SHA256SUMS: formato, integridad y archivos sin listar.
    listed, _extras = verify_sums(vendor_dir, errors, allow_extra=False)

    # 4. patches/series y patches en disco.
    series = verify_series(vendor_dir / "patches", errors)

    # 5. flags.gn sin claves duplicadas (esencial de devutils/check_gn_flags.py).
    flags_path = vendor_dir / "flags.gn"
    if flags_path.is_file():
        keys: set[str] = set()
        for number, raw in enumerate(flags_path.read_text(encoding="utf-8").splitlines(), start=1):
            line = raw.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            key = line.split("=", 1)[0].strip()
            if key in keys:
                errors.append(f"flags.gn:{number}: clave duplicada: {key}")
            keys.add(key)

    # Resumen solo si la estructura basica esta bien.
    if not errors:
        total_bytes = sum(
            (vendor_dir / rel).stat().st_size for rel in listed if (vendor_dir / rel).is_file()
        )
        info(f"Vendor ungoogled-chromium: {vendor_dir}")
        info(f"  Version Chromium: {EXPECTED_CHROMIUM_VERSION} (tag {EXPECTED_UPSTREAM_TAG})")
        info(f"  Archivos verificados (SHA-256): {len(listed)} ({total_bytes / 1024:.1f} KiB)")
        info(f"  Patches en patches/series: {len(series)} (todos existen)")
        info("  OK: checksums, series, version y flags.gn consistentes")
    return errors


def check_windows_vendor(vendor_dir: Path, quiet: bool = False) -> list[str]:
    """Verifica el vendor de parches especificos de Windows.

    - SHA256SUMS: cada archivo listado existe y su hash coincide; los archivos
      extra presentes en disco (p. ej. VENDORING.md) estan PERMITIDOS.
    - patches/series: cada parche existe, sin duplicados y sin .patch huerfanos.
    - Tag 159.0.8154.112-1.1 documentado en VENDORING.md, patches/series o
      README.md (y VENDORING.md, si existe, no debe declarar otro tag Windows).
    """
    errors: list[str] = []

    def info(message: str) -> None:
        if not quiet:
            print(message)

    if not vendor_dir.is_dir():
        return [f"No existe el directorio vendorizado de Windows: {vendor_dir}"]

    prefix = "ungoogled-chromium-windows: "

    # 1. Archivos obligatorios.
    for rel in WINDOWS_REQUIRED_FILES:
        if not (vendor_dir / rel).is_file():
            errors.append(f"{prefix}Falta archivo obligatorio: {rel}")

    # 2. SHA256SUMS (extras permitidos: VENDORING.md, etc.).
    listed, extras = verify_sums(vendor_dir, errors, prefix=prefix, allow_extra=True)

    # 3. patches/series y patches en disco.
    series = verify_series(vendor_dir / "patches", errors, prefix=prefix)

    # 4. Version/tag de ungoogled-chromium-windows.
    tag_texts: list[tuple[str, str]] = []
    for rel in WINDOWS_TAG_FILES:
        path = vendor_dir / rel
        if path.is_file():
            tag_texts.append((rel, path.read_text(encoding="utf-8", errors="replace")))
    tag_found_in = [rel for rel, text in tag_texts if EXPECTED_WIN_UPSTREAM_TAG in text]
    if not tag_found_in:
        found = sorted(
            {match.group(0) for _, text in tag_texts for match in WINDOWS_TAG_RE.finditer(text)}
        )
        detail = f" (tags encontrados: {', '.join(found)})" if found else ""
        errors.append(
            f"{prefix}no se encuentra el tag {EXPECTED_WIN_UPSTREAM_TAG} en "
            + " / ".join(WINDOWS_TAG_FILES)
            + detail
        )
    vendoring_path = vendor_dir / "VENDORING.md"
    if vendoring_path.is_file():
        vendoring_text = vendoring_path.read_text(encoding="utf-8", errors="replace")
        wrong = sorted(
            {
                match.group(0)
                for match in WINDOWS_TAG_RE.finditer(vendoring_text)
                if match.group(0) != EXPECTED_WIN_UPSTREAM_TAG
            }
        )
        if wrong:
            errors.append(
                f"{prefix}VENDORING.md menciona tags Windows distintos de "
                f"{EXPECTED_WIN_UPSTREAM_TAG}: {', '.join(wrong)}"
            )

    # Resumen solo si la estructura basica esta bien.
    if not errors:
        total_bytes = sum(
            (vendor_dir / rel).stat().st_size for rel in listed if (vendor_dir / rel).is_file()
        )
        info(f"Vendor ungoogled-chromium-windows: {vendor_dir}")
        info(f"  Tag: {EXPECTED_WIN_UPSTREAM_TAG}")
        info(f"  Archivos verificados (SHA-256): {len(listed)} ({total_bytes / 1024:.1f} KiB)")
        if extras:
            info(f"  Archivos extra permitidos (no listados): {', '.join(extras)}")
        info(f"  Patches en patches/series: {len(series)} (todos existen)")
        info(f"  Tag {EXPECTED_WIN_UPSTREAM_TAG} documentado en: {', '.join(tag_found_in)}")
        info("  OK: checksums, series y tag consistentes")
    return errors


def main(argv: list[str] | None = None) -> int:
    default_upstream = Path(__file__).resolve().parent.parent / "chromium" / "upstream"
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--vendor-dir",
        type=Path,
        default=None,
        help=(
            "Directorio del vendor principal (por defecto "
            "chromium/upstream/ungoogled-chromium). Si se indica, no se anade "
            "el vendor de Windows salvo que se pase --windows-vendor-dir."
        ),
    )
    parser.add_argument(
        "--windows-vendor-dir",
        type=Path,
        default=None,
        help=(
            "Directorio del vendor de Windows (por defecto, si no se pasa "
            "--vendor-dir: chromium/upstream/ungoogled-chromium-windows)"
        ),
    )
    parser.add_argument("--quiet", "-q", action="store_true", help="Solo mostrar errores")
    args = parser.parse_args(argv)

    errors: list[str] = []
    if args.vendor_dir is not None:
        errors.extend(check_vendor(args.vendor_dir, quiet=args.quiet))
        if args.windows_vendor_dir is not None:
            errors.extend(check_windows_vendor(args.windows_vendor_dir, quiet=args.quiet))
    else:
        errors.extend(
            check_vendor(default_upstream / "ungoogled-chromium", quiet=args.quiet)
        )
        win_dir = args.windows_vendor_dir or (default_upstream / "ungoogled-chromium-windows")
        errors.extend(check_windows_vendor(win_dir, quiet=args.quiet))

    if errors:
        print(
            f"ERROR: {len(errors)} problema(s) en los vendors de ungoogled-chromium:",
            file=sys.stderr,
        )
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
