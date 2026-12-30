#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Aplica la marca Kuruf a un arbol de fuentes de Chromium 159 sin parches C++.

Uso:
    python scripts/apply-branding.py --src <chromium_src>
                                     [--overlay <chromium/overlay>] [--check]

Que hace (por defecto):
  (a) Copia el arbol de marca de <overlay>/theme/ sobre <chromium_src>:
        chrome/app/theme/kuruf/**
        chrome/app/theme/default_100_percent/kuruf/**
        chrome/app/theme/default_200_percent/kuruf/**
        chrome/installer/setup/kuruf_behaviors.cc
        components/vector_icons/kuruf/{product,product_refresh}.icon
  (b) Genera, leyendo el arbol real de Chromium 159:
        chrome/app/kuruf_strings.grd              <- chrome/app/chromium_strings.grd
        chrome/app/resources/kuruf_strings_*.xtb  <- chrome/app/resources/chromium_strings_*.xtb
        components/components_kuruf_strings.grd   <- components/components_chromium_strings.grd
        components/strings/components_kuruf_strings_*.xtb
      Solo se sustituye el nombre de producto "Chromium" por "Kuruf" (con
      dieresis, UTF-8) en nodos de texto de <message>/<translation>; no se
      tocan IDs, atributos, etiquetas, rutas de traduccion ni la atribucion
      "The Chromium Authors" / enlace al proyecto Chromium.
      Ademas registra ambos .grd en tools/gritsettings/resource_ids.spec
      (entradas de kuruf como alternativa de chromium/google_chrome_strings y
      "join" 2 -> 3 en las entradas que unen el grupo), porque Grit exige una
      entrada por .grd (tools/grit/grit/node/misc.py:706-724). Es idempotente.
      Tambien parchea, de forma idempotente y con error claro si el patron
      esperado no aparece, estas referencias fijas a "chromium" que el
      mecanismo oficial de branding no reescribe:
        base/i18n/win/embedded_i18n/create_string_rc.py   alias kuruf -> chromium
            (chrome/installer/util/BUILD.gn:242 pasa -b kuruf y el script solo
            acepta google_chrome/chromium: lineas 689-696)
        chrome/app/chrome_exe.rc, chrome/app/chrome_dll.rc
            theme\\chromium\\win\\*.ico -> theme\\kuruf\\win\\*.ico
            (icono de chrome.exe/chrome.dll y recursos asociados)
        chrome/app/theme/chrome_unscaled_resources.grd:91-94
            chromium/product_logo_{16,24,64,128}.png -> kuruf/...
        chrome/app/theme/theme_resources.grd:282-284
            chromium/webstore_icon{,_16,_32}.png -> kuruf/...
        components/resources/version_ui_scaled_resources.grdp:17-19
            chromium/{product_logo,product_logo_white,favicon_product}.png
            -> kuruf/... (logos de version UI; recursos en
            components/resources/default_{100,200}_percent/kuruf/)
      Las ramas inactivas (_is_chrome_for_testing_branded, is_chromeos,
      _google_chrome, updater) no se tocan.
  (c) Verifica que existen TODOS los archivos referenciados por
      ${branding_path_component} / ${branding_path_product} / branding_file_path
      en Chromium 159 (lista embebida mas abajo, con archivo:linea) y que
      resource_ids.spec tiene las entradas de kuruf. Si falta algo: error
      claro y salida 1.
  (d) Imprime un resumen ASCII.

Con --check no escribe nada: comprueba que el overlay esta completo y que el
arbol de Chromium ya tiene todos los archivos requeridos.

Salida solo ASCII (consolas Windows cp850/cp1252). Sin dependencias externas.
No usa __pycache__.
"""

from __future__ import annotations

import argparse
import re
import shutil
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

sys.dont_write_bytecode = True

BRAND = "K\u00fcr\u00fcf"

# Locales de los .xtb de Chromium 159 (81): los 81 <file> de
# chrome/app/chromium_strings.grd y components/components_chromium_strings.grd,
# que coinciden con xtb_locales / default_embedded_i18_locales en escritorio
# (build/config/locales.gni:256-264).
XTB_LOCALES = (
    "af", "am", "ar", "as", "az", "be", "bg", "bn", "bs", "ca", "cs", "cy",
    "da", "de", "el", "en-GB", "es", "es-419", "et", "eu", "fa", "fi", "fil",
    "fr", "fr-CA", "gl", "gu", "hi", "hr", "hu", "hy", "id", "is", "it", "iw",
    "ja", "ka", "kk", "km", "kn", "ko", "ky", "lo", "lt", "lv", "mk", "ml",
    "mn", "mr", "ms", "my", "ne", "nl", "no", "or", "pa", "pl", "pt-BR",
    "pt-PT", "ro", "ru", "si", "sk", "sl", "sq", "sr", "sr-Latn", "sv", "sw",
    "ta", "te", "th", "tr", "uk", "ur", "uz", "vi", "zh-CN", "zh-HK", "zh-TW",
    "zu",
)

RESOURCE_IDS_SPEC = "tools/gritsettings/resource_ids.spec"

CHROME_STRINGS_GRD = "chrome/app/kuruf_strings.grd"
CHROME_STRINGS_XTB_DIR = "chrome/app/resources"
CHROME_STRINGS_XTB_PREFIX = "kuruf_strings_"
COMPONENTS_STRINGS_GRD = "components/components_kuruf_strings.grd"
COMPONENTS_STRINGS_XTB_DIR = "components/strings"
COMPONENTS_STRINGS_XTB_PREFIX = "components_kuruf_strings_"

# ---------------------------------------------------------------------------
# Lista embebida de archivos requeridos (relativos a la raiz de Chromium).
# Verificada contra el tag 159.0.8154.112. Cada entrada: (ruta, referencia).
# ---------------------------------------------------------------------------

def _required_entries() -> list[tuple[str, str]]:
    entries: list[tuple[str, str]] = []
    add = lambda rel, ref: entries.append((rel, ref))  # noqa: E731

    theme = "chrome/app/theme/kuruf"
    d100 = "chrome/app/theme/default_100_percent/kuruf"
    d200 = "chrome/app/theme/default_200_percent/kuruf"

    # --- BRANDING ---------------------------------------------------------
    add(
        theme + "/BRANDING",
        "build/config/chrome_build.gni:110 (branding_file_path); consumido por "
        "build/util/branding.gni:29, base/version_info/BUILD.gn:44, "
        "chrome/browser/version/BUILD.gn:23, chrome/common/BUILD.gn:450, "
        "chrome/process_version_rc_template.gni:46, "
        "chrome/installer/linux/BUILD.gn:404,466, remoting/host/BUILD.gn:63",
    )

    # --- theme/kuruf (logos sin escalar / BINDATA) -------------------------
    add(theme + "/product_logo_16.png", "chrome/app/theme/theme_resources.grd:164,183")
    add(
        theme + "/product_logo_22_mono.png",
        "chrome/app/theme/chrome_unscaled_resources.grd:35 (solo macOS; incluido igual)",
    )
    add(
        theme + "/product_logo_24.png",
        "paridad con chrome/app/theme/chromium/ (no referenciado por variable activa)",
    )
    add(
        theme + "/product_logo_32.png",
        "paridad con el arbol de marca (theme_resources.grd:151 usa default_100_percent/kuruf/product_logo_32.png)",
    )
    add(
        theme + "/product_logo_48.png",
        "chrome/BUILD.gn:2064 (no-Linux; en Linux se usa linux/product_logo_48.png)",
    )
    add(theme + "/product_logo_64.png", "chrome/app/theme/chrome_unscaled_resources.grd:24")
    add(theme + "/product_logo_128.png", "chrome/app/theme/chrome_unscaled_resources.grd:25")
    add(theme + "/product_logo_256.png", "chrome/app/theme/chrome_unscaled_resources.grd:26")
    add(theme + "/product_logo.svg", "chrome/app/theme/chrome_unscaled_resources.grd:87")
    add(
        theme + "/product_logo_animation.svg",
        "chrome/app/theme/chrome_unscaled_resources.grd:88",
    )

    # --- theme/kuruf/linux -------------------------------------------------
    add(theme + "/linux/product_logo_24.png", "chrome/installer/linux/BUILD.gn:406")
    add(
        theme + "/linux/product_logo_32.xpm",
        "paridad con chrome/app/theme/chromium/linux/ (no referenciado por variable activa)",
    )
    add(
        theme + "/linux/product_logo_48.png",
        "chrome/BUILD.gn:2060; chrome/installer/linux/BUILD.gn:408",
    )
    add(
        theme + "/linux/product_logo_64.png",
        "chrome/app/theme/chrome_unscaled_resources.grd:19; chrome/installer/linux/BUILD.gn:409",
    )
    add(
        theme + "/linux/product_logo_128.png",
        "chrome/app/theme/chrome_unscaled_resources.grd:20; chrome/installer/linux/BUILD.gn:405",
    )
    add(
        theme + "/linux/product_logo_256.png",
        "chrome/app/theme/chrome_unscaled_resources.grd:21; chrome/installer/linux/BUILD.gn:407",
    )
    for variant in ("beta", "dev", "canary"):
        for size in (24, 48, 64, 128, 256):
            add(
                theme + "/linux/product_logo_%d_%s.png" % (size, variant),
                "solo si is_chrome_branded (chrome/installer/linux/BUILD.gn:413-437); copia del icono base",
            )

    # --- theme/kuruf/win (iconos y tiles) ----------------------------------
    for ico in (
        "chromium.ico",
        "chromium_doc.ico",
        "chromium_pdf.ico",
        "app_list.ico",
        "incognito.ico",
        "isolated.ico",
        "omnibox_everywhere.ico",
    ):
        add(
            theme + "/win/" + ico,
            "referenciado por chrome/app/chrome_exe.rc:59,78-83 y "
            "chrome/app/chrome_dll.rc:177 tras el parche de apply-branding.py "
            "(theme\\chromium\\win\\ -> theme\\kuruf\\win\\)",
        )
    add(
        theme + "/win/tiles/Logo.png",
        "chrome/BUILD.gn:1738 (600x600, como chrome/app/theme/chromium/win/tiles/Logo.png)",
    )
    add(
        theme + "/win/tiles/SmallLogo.png",
        "chrome/BUILD.gn:1739 (176x176, como chrome/app/theme/chromium/win/tiles/SmallLogo.png)",
    )
    for name in (
        "LogoBeta.png",
        "LogoCanary.png",
        "LogoDev.png",
        "SmallLogoBeta.png",
        "SmallLogoCanary.png",
        "SmallLogoDev.png",
    ):
        add(
            theme + "/win/tiles/" + name,
            "solo si is_chrome_branded (chrome/BUILD.gn:1743-1751); copia del tile base",
        )

    # --- default_100_percent/kuruf ----------------------------------------
    add(
        d100 + "/favicon_password_manager.png",
        "chrome/app/theme/theme_resources.grd:143 (rama no _google_chrome)",
    )
    add(
        d100 + "/favicon_chrome_password_manager.png",
        "chrome/app/theme/theme_resources.grd:135 (solo _google_chrome; incluido por paridad)",
    )
    add(d100 + "/product_logo_16.png", "chrome/app/theme/theme_resources.grd:164,183")
    add(
        d100 + "/product_logo_32.png",
        "chrome/app/theme/theme_resources.grd:151; chrome/BUILD.gn:1124 (mac)",
    )
    add(
        d100 + "/product_logo_32_beta.png",
        "chrome/app/theme/theme_resources.grd:160,165 (ramas _google_chrome; incluido)",
    )
    add(
        d100 + "/product_logo_32_dev.png",
        "chrome/app/theme/theme_resources.grd:161,166 (ramas _google_chrome; incluido)",
    )
    add(
        d100 + "/product_logo_32_canary.png",
        "chrome/app/theme/theme_resources.grd:169 (rama _google_chrome; incluido)",
    )
    add(
        d100 + "/product_logo_name_22.png",
        "chrome/app/theme/theme_resources.grd:192 (y 171)",
    )
    add(
        d100 + "/product_logo_name_22_white.png",
        "chrome/app/theme/theme_resources.grd:193 (y 172)",
    )
    add(
        d100 + "/product_logo_enterprise.png",
        "chrome/app/theme/theme_resources.grd:174 (solo _google_chrome; incluido)",
    )
    add(
        d100 + "/product_logo_enterprise_white.png",
        "chrome/app/theme/theme_resources.grd:175 (solo _google_chrome; incluido)",
    )
    add(
        d100 + "/shared_tab_groups_dark.png",
        "chrome/app/theme/theme_resources.grd:230 (solo _google_chrome; incluido)",
    )
    add(
        d100 + "/shared_tab_groups_light.png",
        "chrome/app/theme/theme_resources.grd:231 (solo _google_chrome; incluido)",
    )
    add(
        d100 + "/webstore_icon.png",
        "chrome/app/theme/theme_resources.grd:282-284 reescrito por apply-branding.py "
        "de chromium/webstore_icon.png a kuruf/webstore_icon.png (activo en no-Google)",
    )
    add(
        d100 + "/webstore_icon_16.png",
        "chrome/app/theme/theme_resources.grd:282-284 reescrito por apply-branding.py "
        "de chromium/webstore_icon_16.png a kuruf/webstore_icon_16.png",
    )
    add(
        d100 + "/webstore_icon_32.png",
        "chrome/app/theme/theme_resources.grd:282-284 reescrito por apply-branding.py "
        "de chromium/webstore_icon_32.png a kuruf/webstore_icon_32.png",
    )
    add(
        d100 + "/linux/product_logo_16.png",
        "chrome/installer/linux/BUILD.gn:410; chrome/app/theme/theme_resources.grd:159,180",
    )
    add(
        d100 + "/linux/product_logo_32.png",
        "chrome/installer/linux/BUILD.gn:411",
    )
    for variant in ("beta", "dev", "canary"):
        add(
            d100 + "/linux/product_logo_16_%s.png" % variant,
            "solo si is_chrome_branded (chrome/installer/linux/BUILD.gn:430-435); copia del icono base",
        )
        add(
            d100 + "/linux/product_logo_32_%s.png" % variant,
            "solo si is_chrome_branded (chrome/installer/linux/BUILD.gn:430-435; "
            "theme_resources.grd:160-161); copia del icono base",
        )

    # --- default_200_percent/kuruf (HiDPI; grit escala desde 1x si falta) --
    for name in (
        "favicon_password_manager.png",
        "product_logo_16.png",
        "product_logo_32.png",
        "product_logo_name_22.png",
        "product_logo_name_22_white.png",
        "webstore_icon.png",
        "webstore_icon_16.png",
        "webstore_icon_32.png",
    ):
        add(
            d200 + "/" + name,
            "2x opcional: theme_resources.grd:24 usa fallback_to_low_resolution=true; "
            "paridad con default_200_percent/chromium/",
        )

    # --- components/resources (chrome://version; logos fijos reescritos) ---
    comp100 = "components/resources/default_100_percent/kuruf"
    comp200 = "components/resources/default_200_percent/kuruf"
    add(
        comp100 + "/product_logo.png",
        "components/resources/version_ui_scaled_resources.grdp:17 (incluido por "
        "components/resources/components_scaled_resources.grd:20); apply-branding.py "
        "reescribe chromium/product_logo.png -> kuruf/product_logo.png",
    )
    add(
        comp100 + "/product_logo_white.png",
        "components/resources/version_ui_scaled_resources.grdp:18; apply-branding.py "
        "reescribe chromium/product_logo_white.png -> kuruf/product_logo_white.png",
    )
    add(
        comp100 + "/favicon_product.png",
        "components/resources/version_ui_scaled_resources.grdp:19; apply-branding.py "
        "reescribe chromium/favicon_product.png -> kuruf/favicon_product.png",
    )
    for name in ("product_logo.png", "product_logo_white.png", "favicon_product.png"):
        add(
            comp200 + "/" + name,
            "2x opcional: components_scaled_resources.grd:14 usa "
            "fallback_to_low_resolution=true; paridad con default_200_percent/chromium/",
        )

    # --- cadenas generadas -------------------------------------------------
    add(
        CHROME_STRINGS_GRD,
        "chrome/app/BUILD.gn:145 (source = ${branding_path_product}_strings.grd); "
        "chrome/installer/util/BUILD.gn:231",
    )
    add(
        COMPONENTS_STRINGS_GRD,
        "components/strings/BUILD.gn:116 (components_${branding_path_product}_strings.grd)",
    )
    for locale in XTB_LOCALES:
        add(
            CHROME_STRINGS_XTB_DIR + "/" + CHROME_STRINGS_XTB_PREFIX + locale + ".xtb",
            "chrome/installer/util/BUILD.gn:231-238 + "
            "base/i18n/win/embedded_i18n/generate_embedded_i18n.gni:130-135 (inputs de generate_strings)",
        )
        add(
            COMPONENTS_STRINGS_XTB_DIR + "/" + COMPONENTS_STRINGS_XTB_PREFIX + locale + ".xtb",
            "components/strings/BUILD.gn:117-119 (inputs de components_branded_strings)",
        )

    # --- otros archivos con nombre de producto ----------------------------
    add(
        "chrome/installer/setup/kuruf_behaviors.cc",
        "chrome/installer/setup/BUILD.gn:56 (${branding_path_product}_behaviors.cc, Windows)",
    )
    add(
        "components/vector_icons/kuruf/product.icon",
        "components/vector_icons/BUILD.gn:18 (${branding_path_component}/product.icon)",
    )
    add(
        "components/vector_icons/kuruf/product_refresh.icon",
        "components/vector_icons/BUILD.gn:19 (${branding_path_component}/product_refresh.icon)",
    )
    return entries


REQUIRED = _required_entries()

# Referencias que existen en Chromium 159 pero NO aplican a Windows/Linux (o no
# se pueden satisfacer sin recursos de Apple/ChromeOS). Se documentan y no se
# exigen; el script las lista como "no aplica".
NOT_APPLICABLE = (
    (
        "chrome/app/theme/kuruf/mac/app.icns",
        "chrome/BUILD.gn:706 (solo is_mac; macOS no soportado por Kuruf)",
    ),
    (
        "chrome/app/theme/kuruf/mac/Assets.car",
        "chrome/BUILD.gn:711 (solo is_mac; macOS no soportado por Kuruf)",
    ),
    (
        "chrome/app/theme/kuruf/chromeos/chrome_app_icon_32.png",
        "chrome/app/theme/chrome_unscaled_resources.grd:101 (solo is_chromeos)",
    ),
    (
        "chrome/app/theme/kuruf/chromeos/chrome_app_icon_192.png",
        "chrome/app/theme/chrome_unscaled_resources.grd:102 (solo is_chromeos)",
    ),
    (
        "chrome/app/theme/kuruf/chromeos/webstore_app_icon_16.png",
        "chrome/app/theme/chrome_unscaled_resources.grd:103 (solo is_chromeos)",
    ),
    (
        "chrome/app/theme/kuruf/chromeos/webstore_app_icon_128.png",
        "chrome/app/theme/chrome_unscaled_resources.grd:104 (solo is_chromeos)",
    ),
    (
        "chrome/app/theme/kuruf/chromeos/crosh_app_icon_256.png",
        "chrome/app/theme/chrome_unscaled_resources.grd:146 (solo is_chromeos)",
    ),
    (
        "ios/chrome/app/strings/ios_kuruf_strings.grd",
        "ios/chrome/app/strings/BUILD.gn:26 (solo is_ios)",
    ),
)

GENERATED_RELS = {
    CHROME_STRINGS_GRD,
    COMPONENTS_STRINGS_GRD,
} | {
    CHROME_STRINGS_XTB_DIR + "/" + CHROME_STRINGS_XTB_PREFIX + loc + ".xtb"
    for loc in XTB_LOCALES
} | {
    COMPONENTS_STRINGS_XTB_DIR + "/" + COMPONENTS_STRINGS_XTB_PREFIX + loc + ".xtb"
    for loc in XTB_LOCALES
}

OVERLAY_REQUIRED = [(rel, ref) for rel, ref in REQUIRED if rel not in GENERATED_RELS]

BRANDING_REQUIRED_KEYS = (
    "COMPANY_FULLNAME",
    "COMPANY_SHORTNAME",
    "PRODUCT_FULLNAME",
    "PRODUCT_SHORTNAME",
    "PRODUCT_INSTALLER_FULLNAME",
    "PRODUCT_INSTALLER_SHORTNAME",
    "COPYRIGHT",
    "MAC_BUNDLE_ID",
    "MAC_CREATOR_CODE",
    "MAC_TEAM_ID",
)


# ---------------------------------------------------------------------------
# Rebranding de texto XML (grd / xtb)
# ---------------------------------------------------------------------------

KEEP_AUTHORS = "The Chromium Authors"
TOKEN_AUTHORS = "@@KURUF_KEEP_AUTHORS@@"
TOKEN_PROJECT = "@@KURUF_KEEP_PROJECT@@"

MESSAGE_BLOCK_RE = re.compile(r"(<message\b[^>]*>)(.*?)(</message>)", re.S)
TRANSLATION_BLOCK_RE = re.compile(
    r"(<translation\b[^>]*>)(.*?)(</translation>)", re.S
)
LINK_PROJECT_RE = re.compile(
    r'(<ph name="BEGIN_LINK_CHROMIUM">.*?</ph>)Chromium'
    r'(<ph name="END_LINK_CHROMIUM">.*?</ph>)',
    re.S,
)
URL_WITH_BRAND_RE = re.compile(r'https?://[^\s<>"]*Chromium[^\s<>"]*')
XML_TAG_RE = re.compile(r"(<[^>]+>)")


def rebrand_markup(fragment: str) -> tuple[str, int]:
    """Sustituye 'Chromium' por Kuruf solo en texto (no en etiquetas XML).

    Protege la atribucion 'The Chromium Authors', el texto de enlace al
    proyecto open source Chromium y cualquier URL que contenga 'Chromium'.
    """
    if "Chromium" not in fragment:
        return fragment, 0
    work = fragment.replace(KEEP_AUTHORS, TOKEN_AUTHORS)
    work = LINK_PROJECT_RE.sub(
        lambda m: m.group(1) + TOKEN_PROJECT + m.group(2), work
    )
    work = URL_WITH_BRAND_RE.sub(
        lambda m: m.group(0).replace("Chromium", TOKEN_PROJECT), work
    )
    parts = XML_TAG_RE.split(work)
    replaced = 0
    out: list[str] = []
    for part in parts:
        if part.startswith("<") and part.endswith(">"):
            out.append(part)
            continue
        n = part.count("Chromium")
        if n:
            replaced += n
            part = part.replace("Chromium", BRAND)
        out.append(part)
    text = "".join(out)
    text = text.replace(TOKEN_PROJECT, "Chromium")
    text = text.replace(TOKEN_AUTHORS, KEEP_AUTHORS)
    return text, replaced


def rebrand_grd(text: str) -> tuple[str, int]:
    """Procesa un .grd de strings: mensajes + rutas <file path=...>."""
    replacements = 0

    def repl_message(match: re.Match[str]) -> str:
        nonlocal replacements
        inner, n = rebrand_markup(match.group(2))
        replacements += n
        return match.group(1) + inner + match.group(3)

    out = MESSAGE_BLOCK_RE.sub(repl_message, text)

    # Las traducciones pasan de chromium_strings_*.xtb a kuruf_strings_*.xtb
    # (chrome/app) o de components_chromium_strings_*.xtb a
    # components_kuruf_strings_*.xtb (components/).
    def repl_file(match: re.Match[str]) -> str:
        path = match.group(1).replace("chromium_strings_", "kuruf_strings_")
        return '<file path="%s"' % path

    out = re.sub(r'<file path="([^"]*chromium_strings_[^"]*)"', repl_file, out)
    return out, replacements


def rebrand_xtb(text: str) -> tuple[str, int]:
    """Procesa un .xtb: solo texto interior de <translation>."""
    replacements = 0

    def repl_translation(match: re.Match[str]) -> str:
        nonlocal replacements
        inner, n = rebrand_markup(match.group(2))
        replacements += n
        return match.group(1) + inner + match.group(3)

    out = TRANSLATION_BLOCK_RE.sub(repl_translation, text)
    return out, replacements


def read_utf8(path: Path) -> str:
    with path.open("r", encoding="utf-8", newline="") as handle:
        return handle.read()


def write_utf8(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="") as handle:
        handle.write(text)


def xml_ok(text: str) -> bool:
    try:
        ET.fromstring(text.encode("utf-8"))
        return True
    except ET.ParseError:
        return False


# ---------------------------------------------------------------------------
# tools/gritsettings/resource_ids.spec
#
# Grit exige una entrada por cada .grd en resource_ids.spec
# (tools/grit/grit/node/misc.py:706-724: AssignFirstIds lanza
# "Please update ... resource_ids.spec and add a first id for ..." si falta).
# Los grds de marca son alternativas de chromium_strings/google_chrome_strings:
# se insertan con el mismo fake start id y se incrementa el "join" (2 -> 3) de
# la entrada siguiente que une el grupo (docs: tools/gritsettings/README.md,
# "Add new alternative to existing split").
# ---------------------------------------------------------------------------

# (entrada tras la que insertar, nueva entrada, campo, entrada con "join")
SPEC_JOIN_RULES = (
    (
        "chrome/app/google_chrome_strings.grd",
        "chrome/app/kuruf_strings.grd",
        '"messages": [800],',
        "chrome/app/generated_resources.grd",
    ),
    (
        "components/components_google_chrome_strings.grd",
        "components/components_kuruf_strings.grd",
        '"messages": [7020],',
        "components/components_locale_settings.grd",
    ),
)


def _spec_find_key(lines: list[str], key: str) -> int | None:
    needle = '"%s"' % key
    for i, line in enumerate(lines):
        if needle in line:
            return i
    return None


def _spec_block_end(lines: list[str], start: int) -> int | None:
    for j in range(start, len(lines)):
        if lines[j].lstrip().startswith("},"):
            return j
    return None


def _spec_join(lines: list[str], key: str) -> tuple[int | None, int | None]:
    i = _spec_find_key(lines, key)
    if i is None:
        return None, None
    for k in range(i, min(i + 8, len(lines))):
        match = re.search(r'"join"\s*:\s*(\d+)', lines[k])
        if match:
            return int(match.group(1)), k
    return None, i


def plan_resource_ids_spec(src: Path) -> tuple[str | None, list[str], str | None]:
    """Devuelve (texto_nuevo_o_None, cambios, error)."""
    path = src / RESOURCE_IDS_SPEC
    if not path.is_file():
        return (
            None,
            [],
            "Falta %s (Grit exige una entrada por .grd; ver "
            "tools/grit/grit/node/misc.py:717-724)" % RESOURCE_IDS_SPEC,
        )
    text = read_utf8(path)
    lines = text.splitlines(keepends=True)
    newline = "\r\n" if "\r\n" in text else "\n"
    changes: list[str] = []
    for anchor, new_key, field, join_key in SPEC_JOIN_RULES:
        if _spec_find_key(lines, new_key) is None:
            i = _spec_find_key(lines, anchor)
            if i is None:
                return (
                    None,
                    [],
                    "No se encontro el ancla \"%s\" en %s; revisar la version "
                    "de Chromium" % (anchor, RESOURCE_IDS_SPEC),
                )
            j = _spec_block_end(lines, i)
            if j is None:
                return (
                    None,
                    [],
                    "No se encontro el cierre del bloque \"%s\" en %s"
                    % (anchor, RESOURCE_IDS_SPEC),
                )
            raw = lines[i].rstrip("\r\n")
            indent = raw[: len(raw) - len(raw.lstrip())]
            if not lines[j].endswith(("\n", "\r")):
                lines[j] += newline
            block = [
                '%s"%s": {%s' % (indent, new_key, newline),
                "%s  %s%s" % (indent, field, newline),
                "%s},%s" % (indent, newline),
            ]
            lines[j + 1 : j + 1] = block
            changes.append("+%s" % new_key)
        value, idx = _spec_join(lines, join_key)
        if value is None or idx is None:
            return (
                None,
                [],
                "No se encontro \"META\": {\"join\": N} en \"%s\" de %s"
                % (join_key, RESOURCE_IDS_SPEC),
            )
        if value == 2:
            lines[idx] = re.sub(
                r'("join"\s*:\s*)2', r"\g<1>3", lines[idx], count=1
            )
            changes.append("join 2->3 en %s" % join_key)
        elif value != 3:
            return (
                None,
                [],
                "\"join\" inesperado (%d) en \"%s\" de %s (se esperaba 2 o 3)"
                % (value, join_key, RESOURCE_IDS_SPEC),
            )
    if not changes:
        return None, [], None
    return "".join(lines), changes, None


def check_resource_ids_spec(src: Path) -> list[str]:
    problems: list[str] = []
    path = src / RESOURCE_IDS_SPEC
    if not path.is_file():
        problems.append(
            "Falta %s (Grit exige una entrada por .grd; ver "
            "tools/grit/grit/node/misc.py:717-724)" % RESOURCE_IDS_SPEC
        )
        return problems
    lines = read_utf8(path).splitlines(keepends=True)
    for _anchor, new_key, _field, join_key in SPEC_JOIN_RULES:
        if _spec_find_key(lines, new_key) is None:
            problems.append(
                "%s: falta la entrada \"%s\" (Grit: "
                "tools/grit/grit/node/misc.py:717-724)" % (RESOURCE_IDS_SPEC, new_key)
            )
        value, _idx = _spec_join(lines, join_key)
        if value != 3:
            problems.append(
                "%s: \"%s\" deberia tener \"join\": 3 (tiene %s) para unir las "
                "3 alternativas de cadenas" % (RESOURCE_IDS_SPEC, join_key, value)
            )
    return problems


# ---------------------------------------------------------------------------
# Parches de texto en archivos existentes de Chromium 159
#
# Corrigen las referencias fijas a "chromium" que el mecanismo oficial de
# branding (branding_path_component/product) no reescribe y que afectan al
# build Windows/Linux o a la marca visible:
#   - base/i18n/win/embedded_i18n/create_string_rc.py: alias kuruf -> chromium
#     (chrome/installer/util/BUILD.gn:242 pasa -b kuruf y el script solo
#     acepta google_chrome/chromium, lineas 689-696).
#   - chrome/app/chrome_exe.rc y chrome/app/chrome_dll.rc:
#     theme\chromium\win\*.ico -> theme\kuruf\win\*.ico (icono de chrome.exe,
#     chrome.dll y recursos asociados).
#   - chrome/app/theme/chrome_unscaled_resources.grd:91-94 (activo):
#     chromium/product_logo_{16,24,64,128}.png -> kuruf/...
#   - chrome/app/theme/theme_resources.grd:282-284 (activo):
#     chromium/webstore_icon{,_16,_32}.png -> kuruf/...
#   - components/resources/version_ui_scaled_resources.grdp:17-19 (activo):
#     chromium/{product_logo,product_logo_white,favicon_product}.png -> kuruf/...
# Las ramas inactivas (_is_chrome_for_testing_branded, is_chromeos,
# _google_chrome, updater) no se tocan. Todo es idempotente; si un patron
# esperado no aparece (ni el original ni el ya parcheado) se aborta con error
# claro en vez de parchear a ciegas.
# ---------------------------------------------------------------------------

STRING_RC_SCRIPT = "base/i18n/win/embedded_i18n/create_string_rc.py"
STRING_RC_MARKER = "KURUF_BRAND_ALIAS"
STRING_RC_BRAND_RE = re.compile(r"if\s+brand\s*==\s*['\"]kuruf['\"]")

RC_FILES = ("chrome/app/chrome_exe.rc", "chrome/app/chrome_dll.rc")
RC_THEME_FIXED_RE = re.compile(r"theme(\\+)chromium(\\+)win(\\+)")
RC_THEME_KURUF_RE = re.compile(r"theme(\\+)kuruf(\\+)win(\\+)")
RC_KURUF_ICON_RE = re.compile(
    r"theme(?:\\+)kuruf(?:\\+)win(?:\\+)([A-Za-z0-9_.-]+\.ico)"
)

# (archivo, ((texto_original, texto_kuruf), ...))
EXACT_PATCHES = (
    (
        "chrome/app/theme/chrome_unscaled_resources.grd",
        (
            (
                'file="chromium/product_logo_16.png"',
                'file="kuruf/product_logo_16.png"',
            ),
            (
                'file="chromium/product_logo_24.png"',
                'file="kuruf/product_logo_24.png"',
            ),
            (
                'file="chromium/product_logo_64.png"',
                'file="kuruf/product_logo_64.png"',
            ),
            (
                'file="chromium/product_logo_128.png"',
                'file="kuruf/product_logo_128.png"',
            ),
        ),
    ),
    (
        "chrome/app/theme/theme_resources.grd",
        (
            (
                'file="chromium/webstore_icon.png"',
                'file="kuruf/webstore_icon.png"',
            ),
            (
                'file="chromium/webstore_icon_16.png"',
                'file="kuruf/webstore_icon_16.png"',
            ),
            (
                'file="chromium/webstore_icon_32.png"',
                'file="kuruf/webstore_icon_32.png"',
            ),
        ),
    ),
    (
        "components/resources/version_ui_scaled_resources.grdp",
        (
            (
                'file="chromium/product_logo.png"',
                'file="kuruf/product_logo.png"',
            ),
            (
                'file="chromium/product_logo_white.png"',
                'file="kuruf/product_logo_white.png"',
            ),
            (
                'file="chromium/favicon_product.png"',
                'file="kuruf/favicon_product.png"',
            ),
        ),
    ),
)


def plan_exact_patches(src: Path) -> tuple[dict[str, str], list[str], list[str]]:
    outputs: dict[str, str] = {}
    changes: list[str] = []
    errors: list[str] = []
    for rel, pairs in EXACT_PATCHES:
        path = src / rel
        if not path.is_file():
            errors.append("Falta el archivo a parchear %s" % rel)
            continue
        text = read_utf8(path)
        new_text = text
        changed = False
        for old, new in pairs:
            count_old = new_text.count(old)
            count_new = new_text.count(new)
            if count_old == 1:
                new_text = new_text.replace(old, new)
                changed = True
                changes.append("%s: %s -> %s" % (rel, old, new))
            elif count_old == 0 and count_new >= 1:
                pass  # ya aplicado
            elif count_old == 0 and count_new == 0:
                errors.append(
                    "No se encontro el patron esperado en %s: %s (ni el "
                    "original ni el ya parcheado); revisar la version de "
                    "Chromium" % (rel, old)
                )
            else:
                errors.append(
                    "Patron ambiguo en %s: %s aparece %d veces"
                    % (rel, old, count_old)
                )
        if changed:
            outputs[rel] = new_text
    return outputs, changes, errors


def _rc_sub(match: re.Match[str]) -> str:
    return (
        "theme"
        + match.group(1)
        + "kuruf"
        + match.group(2)
        + "win"
        + match.group(3)
    )


def plan_rc_patches(
    src: Path, branding_root: Path
) -> tuple[dict[str, str], list[str], list[str]]:
    outputs: dict[str, str] = {}
    changes: list[str] = []
    errors: list[str] = []
    win_dir = branding_root / "chrome/app/theme/kuruf/win"
    for rel in RC_FILES:
        path = src / rel
        if not path.is_file():
            errors.append("Falta el archivo .rc a parchear %s" % rel)
            continue
        text = read_utf8(path)
        matches = list(RC_THEME_FIXED_RE.finditer(text))
        if matches:
            new_text = RC_THEME_FIXED_RE.sub(_rc_sub, text)
            outputs[rel] = new_text
            changes.append(
                "%s: %d referencias theme\\chromium\\win -> theme\\kuruf\\win"
                % (rel, len(matches))
            )
        else:
            new_text = text
            if not RC_THEME_KURUF_RE.search(text):
                errors.append(
                    "No se encontraron referencias theme\\chromium\\win ni "
                    "theme\\kuruf\\win en %s; revisar la plantilla" % rel
                )
                continue
        for icon in sorted(set(RC_KURUF_ICON_RE.findall(new_text))):
            if not (win_dir / icon).is_file():
                errors.append(
                    "%s referencia theme\\kuruf\\win\\%s y no existe en el "
                    "overlay (%s)"
                    % (rel, icon, "chrome/app/theme/kuruf/win/" + icon)
                )
    return outputs, changes, errors


def plan_string_rc_patch(
    src: Path,
) -> tuple[dict[str, str], list[str], list[str]]:
    path = src / STRING_RC_SCRIPT
    if not path.is_file():
        return (
            {},
            [],
            [
                "Falta %s (necesario para generate_embedded_i18n con -b kuruf)"
                % STRING_RC_SCRIPT
            ],
        )
    text = read_utf8(path)
    if STRING_RC_MARKER in text or STRING_RC_BRAND_RE.search(text):
        return {}, [], []  # ya aplicado
    nl = "\r\n" if "\r\n" in text else "\n"
    anchor = "  brand = args.brand" + nl + "  if brand:" + nl
    block = (
        "  brand = args.brand"
        + nl
        + "  # KURUF_BRAND_ALIAS: chrome/installer/util/BUILD.gn passes -b kuruf"
        + nl
        + "  # (branding = branding_path_product). Installer strings only define"
        + nl
        + "  # the 'chromium' and 'google_chrome' brands in MODE_SPECIFIC_STRINGS;"
        + nl
        + "  # map kuruf to the non-Google 'chromium' set before validation."
        + nl
        + "  if brand == 'kuruf':"
        + nl
        + "    brand = 'chromium'"
        + nl
        + "  if brand:"
        + nl
    )
    count = text.count(anchor)
    if count != 1:
        return (
            {},
            [],
            [
                "No se encontro el ancla 'brand = args.brand' en %s "
                "(%d coincidencias); revisar la version de Chromium"
                % (STRING_RC_SCRIPT, count)
            ],
        )
    return (
        {STRING_RC_SCRIPT: text.replace(anchor, block, 1)},
        ["%s: alias de marca kuruf -> chromium (-b kuruf)" % STRING_RC_SCRIPT],
        [],
    )


def plan_text_patches(
    src: Path, branding_root: Path
) -> tuple[dict[str, str], list[str], list[str]]:
    outputs: dict[str, str] = {}
    changes: list[str] = []
    errors: list[str] = []
    for part in (
        plan_exact_patches(src),
        plan_rc_patches(src, branding_root),
        plan_string_rc_patch(src),
    ):
        out, chg, err = part
        outputs.update(out)
        changes.extend(chg)
        errors.extend(err)
    return outputs, changes, errors


def check_text_patches(src: Path) -> list[str]:
    problems: list[str] = []
    for rel, pairs in EXACT_PATCHES:
        path = src / rel
        if not path.is_file():
            problems.append("Falta %s (deberia estar parcheado por apply-branding.py)" % rel)
            continue
        text = read_utf8(path)
        for old, new in pairs:
            if old in text:
                problems.append(
                    "%s: queda la referencia fija %s (deberia ser %s)"
                    % (rel, old, new)
                )
            elif new not in text:
                problems.append(
                    "%s: no contiene %s (parche de marca no aplicado)"
                    % (rel, new)
                )
    for rel in RC_FILES:
        path = src / rel
        if not path.is_file():
            problems.append("Falta %s" % rel)
            continue
        text = read_utf8(path)
        if RC_THEME_FIXED_RE.search(text):
            problems.append(
                "%s: quedan referencias fijas theme\\chromium\\win (deberian "
                "ser theme\\kuruf\\win)" % rel
            )
        if not RC_THEME_KURUF_RE.search(text):
            problems.append("%s: no contiene referencias theme\\kuruf\\win" % rel)
        for icon in sorted(set(RC_KURUF_ICON_RE.findall(text))):
            if not (src / "chrome/app/theme/kuruf/win" / icon).is_file():
                problems.append(
                    "%s: referencia theme\\kuruf\\win\\%s y falta en "
                    "chrome/app/theme/kuruf/win/" % (rel, icon)
                )
    path = src / STRING_RC_SCRIPT
    if not path.is_file():
        problems.append("Falta %s" % STRING_RC_SCRIPT)
    else:
        text = read_utf8(path)
        if STRING_RC_MARKER not in text and not STRING_RC_BRAND_RE.search(text):
            problems.append(
                "%s: falta el alias kuruf -> chromium para "
                "generate_embedded_i18n (-b kuruf)" % STRING_RC_SCRIPT
            )
    return problems


# ---------------------------------------------------------------------------
# Planificacion de archivos generados
# ---------------------------------------------------------------------------


def plan_generated(src: Path) -> tuple[dict[str, str], dict[str, int], list[str]]:
    """Lee el arbol real y devuelve {ruta_relativa: contenido} sin escribir."""
    outputs: dict[str, str] = {}
    stats: dict[str, int] = {}
    errors: list[str] = []

    jobs = [
        (
            "chrome",
            "chrome/app/chromium_strings.grd",
            CHROME_STRINGS_GRD,
            "chrome/app/resources",
            "chromium_strings_",
            CHROME_STRINGS_XTB_PREFIX,
            rebrand_grd,
        ),
        (
            "components",
            "components/components_chromium_strings.grd",
            COMPONENTS_STRINGS_GRD,
            "components/strings",
            "components_chromium_strings_",
            COMPONENTS_STRINGS_XTB_PREFIX,
            rebrand_grd,
        ),
    ]
    for label, src_rel, dst_rel, xtb_dir, src_prefix, dst_prefix, grd_fn in jobs:
        src_grd = src / src_rel
        if not src_grd.is_file():
            errors.append(
                "Falta el .grd fuente %s (se esperaba un arbol de Chromium 159)" % src_rel
            )
            continue
        src_text = read_utf8(src_grd)
        src_parses = xml_ok(src_text)
        new_text, n_grd = grd_fn(src_text)
        if src_parses and not xml_ok(new_text):
            errors.append(
                "El .grd generado %s no es XML valido; abortando sin escribir" % dst_rel
            )
            continue
        outputs[dst_rel] = new_text
        stats[label + "_grd"] = n_grd

        n_xtb = 0
        for locale in XTB_LOCALES:
            src_xtb = src / xtb_dir / (src_prefix + locale + ".xtb")
            if not src_xtb.is_file():
                errors.append(
                    "Falta el .xtb fuente %s (necesario para %s%s.xtb)"
                    % (src_xtb.relative_to(src).as_posix(), dst_prefix, locale)
                )
                continue
            xtb_text = read_utf8(src_xtb)
            if not xml_ok(xtb_text):
                errors.append(
                    "El .xtb fuente %s no es XML valido"
                    % src_xtb.relative_to(src).as_posix()
                )
                continue
            new_xtb, n = rebrand_xtb(xtb_text)
            if not xml_ok(new_xtb):
                errors.append(
                    "El .xtb generado para %s no es XML valido" % locale
                )
                continue
            dst_xtb = xtb_dir + "/" + dst_prefix + locale + ".xtb"
            outputs[dst_xtb] = new_xtb
            n_xtb += n
        stats[label + "_xtb"] = n_xtb
    return outputs, stats, errors


# ---------------------------------------------------------------------------
# Verificacion
# ---------------------------------------------------------------------------


def verify_tree(src: Path) -> tuple[list[tuple[str, str]], list[str]]:
    missing: list[tuple[str, str]] = []
    for rel, ref in REQUIRED:
        if not (src / rel).is_file():
            missing.append((rel, ref))
    problems: list[str] = []
    branding = src / "chrome/app/theme/kuruf/BRANDING"
    if branding.is_file():
        raw = branding.read_bytes()
        seen: dict[str, str] = {}
        text: str | None = None
        try:
            text = raw.decode("ascii")
        except UnicodeDecodeError:
            problems.append(
                "chrome/app/theme/kuruf/BRANDING no es ASCII (requisito RC/plist)"
            )
        if text is not None:
            lines = text.split("\n")
            for lineno, line in enumerate(lines, 1):
                if line == "" and lineno == len(lines):
                    continue
                if line.strip() == "":
                    problems.append(
                        "BRANDING linea %d vacia: chrome/installer/linux/common/installer.py:491-494 "
                        "(parse_simple) rompe con lineas vacias" % lineno
                    )
                    continue
                if line.lstrip().startswith("#") or "=" not in line:
                    problems.append(
                        "BRANDING linea %d no es CLAVE=VALOR: parse_simple "
                        "(installer.py:491-494) no admite comentarios" % lineno
                    )
                    continue
                key, value = line.split("=", 1)
                seen[key.strip()] = value
            for key in BRANDING_REQUIRED_KEYS:
                if key not in seen:
                    problems.append("BRANDING: falta la clave %s" % key)
    problems.extend(check_resource_ids_spec(src))
    problems.extend(check_text_patches(src))
    return missing, problems


def verify_overlay(branding_root: Path) -> list[tuple[str, str]]:
    missing: list[tuple[str, str]] = []
    for rel, ref in OVERLAY_REQUIRED:
        if not (branding_root / rel).is_file():
            missing.append((rel, ref))
    return missing


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------


def default_overlay() -> Path:
    return Path(__file__).resolve().parent.parent / "chromium" / "overlay"


def resolve_branding_root(overlay: Path) -> Path | None:
    # Formato normal: <overlay>/theme/chrome/... (evita la colision NTFS entre
    # el archivo BRANDING y un directorio llamado branding/ en Windows).
    if (overlay / "theme").is_dir():
        return overlay / "theme"
    # Se acepta tambien pasar directamente el directorio de marca.
    if (overlay / "chrome").is_dir():
        return overlay
    return None


def print_missing(title: str, missing: list[tuple[str, str]]) -> None:
    print("ERROR: %s (%d):" % (title, len(missing)))
    for rel, ref in missing:
        print("  - %s" % rel)
        print("      referencia: %s" % ref)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Aplica/verifica la marca Kuruf en un arbol de Chromium 159."
    )
    parser.add_argument(
        "--src", required=True, type=Path, help="Raiz del arbol de Chromium (src/)"
    )
    parser.add_argument(
        "--overlay",
        type=Path,
        default=None,
        help="Raiz del overlay de Kuruf (por defecto chromium/overlay del repo; se usa <overlay>/theme/)",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Solo verifica (overlay completo y arbol ya con marca); no escribe nada",
    )
    args = parser.parse_args(argv)
    src = args.src.resolve()
    overlay = (args.overlay or default_overlay()).resolve()
    branding_root = resolve_branding_root(overlay)
    if branding_root is None or not branding_root.is_dir():
        print("ERROR: no se encuentra el arbol de marca en %s (se esperaba <overlay>/theme/)" % overlay)
        return 1

    mode = "CHECK (sin escritura)" if args.check else "APLICAR"
    print("== apply-branding.py (Kuruf / Chromium 159.0.8154.112) ==")
    print("src:      %s" % src)
    print("overlay:  %s" % overlay)
    print("marca:    %s" % branding_root)
    print("modo:     %s" % mode)

    if not src.is_dir():
        print("ERROR: --src no existe o no es un directorio: %s" % src)
        return 1
    if not (src / "chrome/app").is_dir() or not (src / "components").is_dir():
        print(
            "ERROR: %s no parece un arbol de Chromium 159 (faltan chrome/app o components)"
            % src
        )
        return 1

    # 1. Overlay completo (fuentes que deben copiarse).
    overlay_missing = verify_overlay(branding_root)
    if overlay_missing:
        print_missing("faltan archivos en el overlay de marca", overlay_missing)
        return 1
    overlay_files = sorted(p for p in branding_root.rglob("*") if p.is_file())
    overlay_rel = [p.relative_to(branding_root).as_posix() for p in overlay_files]
    print("overlay:  %d archivos de marca completos" % len(overlay_rel))

    # 2. Planificar archivos generados desde el arbol real (sin escribir aun).
    generated, stats, gen_errors = plan_generated(src)
    if gen_errors:
        print("ERROR: no se pueden generar las cadenas de marca (%d problemas):" % len(gen_errors))
        for item in gen_errors:
            print("  - %s" % item)
        return 1

    # 2b. Planificar el registro de IDs de Grit (resource_ids.spec).
    spec_text, spec_changes, spec_error = plan_resource_ids_spec(src)
    if spec_error:
        print("ERROR: %s" % spec_error)
        return 1

    # 2c. Planificar los parches de texto en archivos existentes (RC de
    # Windows, logos fijos de los .grd y alias de marca del instalador).
    patch_outputs, patch_changes, patch_errors = plan_text_patches(src, branding_root)
    if patch_errors:
        print(
            "ERROR: no se pueden aplicar los parches de marca (%d problemas):"
            % len(patch_errors)
        )
        for item in patch_errors:
            print("  - %s" % item)
        return 1

    copied = 0
    written = 0
    patched = 0
    spec_written = False
    if not args.check:
        # 3. Copiar el arbol de marca (solo rutas nuevas de Kuruf; no pisa
        # archivos existentes de Chromium).
        for path in overlay_files:
            rel = path.relative_to(branding_root)
            dest = src / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, dest)
            copied += 1
        # 4. Escribir .grd y .xtb generados.
        for rel, text in sorted(generated.items()):
            write_utf8(src / rel, text)
            written += 1
        # 4b. Registrar los .grd nuevos en tools/gritsettings/resource_ids.spec.
        if spec_text is not None:
            write_utf8(src / RESOURCE_IDS_SPEC, spec_text)
            spec_written = True
        # 4c. Aplicar parches de texto en archivos existentes de Chromium.
        for rel, text in sorted(patch_outputs.items()):
            write_utf8(src / rel, text)
            patched += 1

    # 5. Verificacion final.
    missing, problems = verify_tree(src)
    print("copiados: %d archivos (overlay -> src)" % copied)
    if args.check:
        print(
            "generados: 0 escritos (check); se esperan %d (%s, %s, %d xtb en "
            "chrome/app/resources, %d xtb en components/strings)"
            % (
                len(generated),
                CHROME_STRINGS_GRD,
                COMPONENTS_STRINGS_GRD,
                len(XTB_LOCALES),
                len(XTB_LOCALES),
            )
        )
    else:
        print(
            "generados: %d archivos (%s, %s, %d xtb en chrome/app/resources, %d xtb en components/strings)"
            % (
                written,
                CHROME_STRINGS_GRD,
                COMPONENTS_STRINGS_GRD,
                len(XTB_LOCALES),
                len(XTB_LOCALES),
            )
        )
    if args.check:
        if spec_changes:
            print(
                "resource_ids.spec: pendiente (%d cambios necesarios: entradas "
                "de kuruf y join 3)" % len(spec_changes)
            )
        else:
            print("resource_ids.spec: ya contiene las entradas de kuruf (join 3)")
    elif spec_written:
        print("resource_ids.spec: actualizado (%s)" % "; ".join(spec_changes))
    else:
        print("resource_ids.spec: ya contenia las entradas de kuruf (join 3)")
    if args.check:
        if patch_changes:
            print(
                "parches: pendientes (%d cambios en %d archivos existentes)"
                % (len(patch_changes), len(patch_outputs))
            )
        else:
            print("parches: ya aplicados (RC, logos fijos y alias del instalador)")
    elif patch_outputs:
        print(
            "parches: %d archivos existentes actualizados (%d cambios)"
            % (patched, len(patch_changes))
        )
    else:
        print("parches: ya aplicados (RC, logos fijos y alias del instalador)")
    print(
        "sustituciones de marca: chrome grd=%d xtb=%d | components grd=%d xtb=%d"
        % (
            stats.get("chrome_grd", 0),
            stats.get("chrome_xtb", 0),
            stats.get("components_grd", 0),
            stats.get("components_xtb", 0),
        )
    )
    print(
        "verificacion: %d archivos requeridos; %d referencias no aplican (macOS/ChromeOS/iOS)"
        % (len(REQUIRED), len(NOT_APPLICABLE))
    )
    if missing or problems:
        if missing:
            print_missing("faltan archivos requeridos en el arbol", missing)
        for problem in problems:
            print("ERROR: %s" % problem)
        if args.check:
            print(
                "SUGERENCIA: ejecuta sin --check para copiar/generar la marca; "
                "si ya la aplicaste, revisa los avisos anteriores."
            )
        return 1

    if args.check:
        print("RESULTADO: OK (check). La marca Kuruf esta completa en el arbol.")
    else:
        print("RESULTADO: OK. Marca Kuruf aplicada en el arbol.")
    print(
        "args GN esperados: branding_path_component=\"kuruf\" "
        "branding_path_product=\"kuruf\" "
        "branding_file_path=\"//chrome/app/theme/kuruf/BRANDING\""
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
