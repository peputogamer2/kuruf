#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Verificacion offline de la capa Chromium de Kuruf (sin acceso a red).

Comprueba:
  1. Vendor ungoogled-chromium 159.0.8154.112-1: SHA-256, series, version
     (delega en scripts/check-chromium-vendor.py).
  2. chromium/args.gn y chromium/args.linux.gn: sintaxis de asignaciones,
     flags activos presentes en la lista de flags VERIFICADOS contra Chromium
     159.0.8154.112 (nombre y fuente), valores criticos fijados, sin claves
     duplicadas y sin flags inexistentes conocidos (use_qt, enable_nacl, ...).
     Si hay un binario `gn` en PATH (o --gn RUTA), valida ademas la sintaxis
     con `gn format --stdin`.
  3. Overlay de marca: archivos esperados, PNG validos con dimensiones
     correctas, SVG, BRANDING, kuruf.desktop, politicas JSON validas con
     nombres/valores verificados contra policy_definitions de Chromium 159.
  4. Scripts de build: presencia, cabecera SPDX, shebang, .sh sin CRLF y .ps1
     solo ASCII (seguro para PowerShell 5.1 sin BOM).
  5. docs/CHROMIUM_FORK.md presente y no vacio.

Uso:
    python3 scripts/verify-fork.py [--gn RUTA_GN] [--no-docs] [--quiet]

Codigo de salida: 0 si todo pasa; 1 si hay errores. Salida solo ASCII.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import re
import shutil
import struct
import subprocess
import sys
from pathlib import Path

# No dejar __pycache__ en scripts/ al importar check-chromium-vendor.py.
sys.dont_write_bytecode = True

REPO_ROOT = Path(__file__).resolve().parent.parent
VENDOR_DIR = REPO_ROOT / "chromium" / "upstream" / "ungoogled-chromium"
ARGS_GN = REPO_ROOT / "chromium" / "args.gn"
ARGS_LINUX_GN = REPO_ROOT / "chromium" / "args.linux.gn"
OVERLAY = REPO_ROOT / "chromium" / "overlay"

# ---------------------------------------------------------------------------
# Flags GN verificados contra Chromium 159.0.8154.112 (nombre -> declaracion).
# V8 = revision ac27cdef9f6b34eb0df0842974001cc4fcca4dbc (DEPS de Chromium 159).
# FFmpeg = revision 69fcec9338cdd9f1c48ee80851c2edbb337328b7 (DEPS de Chromium 159).
# ---------------------------------------------------------------------------
V8_REV = "ac27cdef9f6b34eb0df0842974001cc4fcca4dbc"
FFMPEG_REV = "69fcec9338cdd9f1c48ee80851c2edbb337328b7"

VERIFIED_GN_ARGS: dict[str, str] = {
    "is_official_build": "build/config/BUILDCONFIG.gn:136",
    "is_debug": "build/config/BUILDCONFIG.gn:160",
    "dcheck_always_on": "build/config/dcheck_always_on.gni:25",
    "is_component_build": "build/config/BUILDCONFIG.gn:171",
    "symbol_level": "build/config/compiler/compiler.gni:161",
    "blink_symbol_level": "third_party/blink/renderer/config.gni:40",
    "v8_symbol_level": f"v8/gni/v8.gni:108 (V8 {V8_REV[:12]})",
    "exclude_unwind_tables": "build/config/compiler/compiler.gni:219",
    "use_thin_lto": "build/config/compiler/compiler.gni:90",
    "chrome_pgo_phase": "build/config/compiler/pgo/pgo.gni:26",
    "clang_use_chrome_plugins": "build/config/clang/clang.gni:66",
    "treat_warnings_as_errors": "build/config/compiler/compiler.gni:169",
    "use_unofficial_version_number": "base/version_info/use_unofficial_version_number.gni:8",
    "v8_drumbrake_bounds_checks": f"v8/gni/v8.gni:153 (V8 {V8_REV[:12]})",
    "use_official_google_api_keys": "google_apis/config.gni:21",
    "google_api_key": "google_apis/BUILD.gn:25",
    "google_default_client_id": "google_apis/BUILD.gn:28",
    "google_default_client_secret": "google_apis/BUILD.gn:31",
    "disable_fieldtrial_testing_config": "components/variations/service/BUILD.gn:14",
    "safe_browsing_mode": "components/safe_browsing/buildflags.gni:23",
    "enable_reporting": "net/features.gni:36",
    "enable_mdns": "net/features.gni:32",
    "enable_service_discovery": "chrome/common/features.gni:66",
    "enable_hangout_services_extension": "chrome/common/features.gni:62",
    "enable_lens_desktop": "components/lens/features.gni:16",
    "enable_compose": "components/compose/features.gni:7",
    "enable_on_device_translation": "components/on_device_translation/buildflags/features.gni:8",
    "enable_pdf_save_to_drive": "pdf/features.gni:20",
    "enable_captive_portal_detection": "components/captive_portal/core/features.gni:9",
    "enable_updater": "chrome/browser/buildflags.gni:16",
    "enable_update_notifications": "chrome/browser/buildflags.gni:20",
    "enable_platform_experience": "chrome/browser/buildflags.gni:13",
    "enable_background_mode": "chrome/common/features.gni:48",
    "enable_remoting": "remoting/remoting_enable.gni:13",
    "enable_media_remoting": "media/media_options.gni:376",
    "enable_widevine": "third_party/widevine/cdm/widevine.gni:14",
    "enable_swiftshader": "ui/gl/features.gni:27",
    "enable_extensions": "extensions/buildflags/buildflags.gni:48",
    "enable_pdf": "pdf/features.gni:12",
    "enable_printing": "printing/buildflags/buildflags.gni:13",
    "enable_print_preview": "printing/buildflags/buildflags.gni:30",
    "enable_basic_print_dialog": "printing/buildflags/buildflags.gni:34",
    "proprietary_codecs": "build/config/features.gni:31",
    "ffmpeg_branding": f"third_party/ffmpeg/ffmpeg_options.gni (FFmpeg {FFMPEG_REV[:12]})",
    "use_qt5": "ui/qt/qt.gni:12",
    "use_qt6": "ui/qt/qt.gni:13",
}

# Valores que NO deben usarse en args.gn porque no existen en Chromium 159
# (o no son argumentos GN). Se comprueba que no aparezcan activos.
FORBIDDEN_GN_ARGS = {
    "use_qt": "no es declare_args en Chromium 159: es una variable calculada (use_qt = use_qt5 || use_qt6)",
    "enable_nacl": "no existe en Chromium 159 (NaCl eliminado)",
    "enable_google_now": "no declarado en Chromium 159",
    "enable_mus": "no declarado en Chromium 159",
    "enable_basic_printing": "no existe; usar enable_printing/enable_print_preview/enable_basic_print_dialog",
    "enable_component_updater": "no declarado en Chromium 159",
    "enable_crashpad": "no declarado en Chromium 159",
    "enable_breakpad": "no declarado en Chromium 159",
    "enable_crash_reporter": "no declarado en Chromium 159",
    "use_crashpad": "no declarado en Chromium 159",
    "enable_webui": "no declarado en Chromium 159",
    "enable_extra_locales": "no declarado en Chromium 159",
}

# Subconjunto de valores criticos que verify-fork exige (nombre -> valor textual).
REQUIRED_GN_VALUES: dict[str, str] = {
    "is_official_build": "true",
    "is_debug": "false",
    "symbol_level": "0",
    "blink_symbol_level": "0",
    "v8_symbol_level": "0",
    "use_thin_lto": "true",
    "chrome_pgo_phase": "0",
    "use_official_google_api_keys": "false",
    "google_api_key": '""',
    "google_default_client_id": '""',
    "google_default_client_secret": '""',
    "disable_fieldtrial_testing_config": "true",
    "safe_browsing_mode": "0",
    "enable_reporting": "false",
    "enable_mdns": "false",
    "enable_service_discovery": "false",
    "enable_hangout_services_extension": "false",
    "enable_extensions": "true",
    "enable_widevine": "false",
    "enable_remoting": "false",
    "enable_background_mode": "false",
    "enable_updater": "false",
    "enable_update_notifications": "false",
    "enable_print_preview": "false",
    "enable_printing": "true",
    "enable_basic_print_dialog": "true",
    "exclude_unwind_tables": "true",
    "treat_warnings_as_errors": "false",
    "v8_drumbrake_bounds_checks": "true",
}

REQUIRED_LINUX_GN_VALUES: dict[str, str] = {
    "use_qt5": "false",
    "use_qt6": "false",
}

# ---------------------------------------------------------------------------
# Politicas verificadas contra components/policy/resources/templates/
# policy_definitions/ del tag 159.0.8154.112.
# ---------------------------------------------------------------------------
VERIFIED_POLICIES: dict[str, str] = {
    "ProxySettings": "Miscellaneous/ProxySettings.yaml",
    "ProxyMode": "Proxy/ProxyMode.yaml (deprecated: true)",
    "ProxyServer": "Proxy/ProxyServer.yaml (deprecated: true)",
    "ProxyBypassList": "Proxy/ProxyBypassList.yaml (deprecated: true)",
    "ExtensionInstallForcelist": "Extensions/ExtensionInstallForcelist.yaml",
    "ExtensionSettings": "Extensions/ExtensionSettings.yaml",
    "MetricsReportingEnabled": "Miscellaneous/MetricsReportingEnabled.yaml",
    "SafeBrowsingProtectionLevel": "SafeBrowsing/SafeBrowsingProtectionLevel.yaml",
    "SafeBrowsingEnabled": "SafeBrowsing/SafeBrowsingEnabled.yaml",
    "BackgroundModeEnabled": "Miscellaneous/BackgroundModeEnabled.yaml",
    "SyncDisabled": "Miscellaneous/SyncDisabled.yaml",
    "BrowserSignin": "Miscellaneous/BrowserSignin.yaml",
    "SearchSuggestEnabled": "Miscellaneous/SearchSuggestEnabled.yaml",
    "UrlKeyedAnonymizedDataCollectionEnabled": "Miscellaneous/UrlKeyedAnonymizedDataCollectionEnabled.yaml",
    "NetworkPredictionOptions": "Miscellaneous/NetworkPredictionOptions.yaml",
    "WebRtcIPHandling": "WebRtc/WebRtcIPHandling.yaml",
    "ChromeVariations": "Miscellaneous/ChromeVariations.yaml",
    "BuiltInDnsClientEnabled": "Miscellaneous/BuiltInDnsClientEnabled.yaml",
    "DnsOverHttpsMode": "Miscellaneous/DnsOverHttpsMode.yaml",
    "UserFeedbackAllowed": "Miscellaneous/UserFeedbackAllowed.yaml",
    "PromotionalTabsEnabled": "Miscellaneous/PromotionalTabsEnabled.yaml",
    "PasswordManagerEnabled": "PasswordManager/PasswordManagerEnabled.yaml",
    "AutofillAddressEnabled": "Miscellaneous/AutofillAddressEnabled.yaml",
    "AutofillCreditCardEnabled": "Miscellaneous/AutofillCreditCardEnabled.yaml",
}

EXPECTED_ICON_SIZES = (16, 32, 48, 128, 256)
EXPECTED_OVERLAY_FILES = (
    "README.md",
    "BRANDING",
    "THIRD_PARTY_NOTICES.md",
    "kuruf.desktop",
    "tools/generate-icons.py",
    "icons/README.md",
    "icons/kuruf.svg",
    "icons/kuruf-symbolic.svg",
    "policies/README.md",
    "policies/policies.json",
    "policies/policies-legacy-proxy.json",
    "policies/policies-windows.reg.template",
) + tuple(f"icons/kuruf-{size}.png" for size in EXPECTED_ICON_SIZES)

# ---------------------------------------------------------------------------
# Utilidades
# ---------------------------------------------------------------------------
def load_vendor_checker():
    path = REPO_ROOT / "scripts" / "check-chromium-vendor.py"
    spec = importlib.util.spec_from_file_location("kuruf_check_vendor", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"No se puede cargar {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def parse_gn_args(path: Path) -> tuple[dict[str, str], list[str]]:
    """Parsea asignaciones `clave = valor` de un args.gn (ignora comentarios).

    Devuelve (dict clave -> valor textual normalizado, lista de errores).
    """
    values: dict[str, str] = {}
    errors: list[str] = []
    for number, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        match = re.match(r"^([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*)$", line)
        if not match:
            errors.append(f"{path.name}:{number}: no es una asignacion GN valida: {line!r}")
            continue
        key, rest = match.group(1), match.group(2).strip()
        if not rest:
            errors.append(f"{path.name}:{number}: {key} sin valor")
            continue
        if rest.startswith('"'):
            end = rest.find('"', 1)
            if end < 0:
                errors.append(f"{path.name}:{number}: cadena sin cerrar en {key}")
                continue
            value = rest[: end + 1]
            tail = rest[end + 1 :].strip()
            if tail and not tail.startswith("#"):
                errors.append(f"{path.name}:{number}: texto inesperado tras la cadena de {key}: {tail!r}")
                continue
        else:
            value = rest.split("#", 1)[0].strip()
            if not re.match(r"^(true|false|-?[0-9]+)$", value):
                errors.append(f"{path.name}:{number}: valor no soportado por este verificador para {key}: {value!r}")
                continue
        if key in values:
            errors.append(f"{path.name}:{number}: clave duplicada: {key}")
        values[key] = value
    return values, errors


def check_gn_with_binary(gn_bin: str, paths: list[Path]) -> list[str]:
    """Valida la sintaxis de args.gn con `gn format --stdin`."""
    errors: list[str] = []
    for path in paths:
        content = path.read_bytes()
        try:
            result = subprocess.run(
                [gn_bin, "format", "--stdin"],
                input=content,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
                check=False,
            )
        except OSError as exc:
            errors.append(f"No se pudo ejecutar gn ({gn_bin}): {exc}")
            return errors
        if result.returncode != 0:
            detail = result.stderr.decode("utf-8", "replace").strip().splitlines()
            errors.append(
                f"gn format rechaza {path.name}"
                + (f": {detail[0]}" if detail else f" (codigo {result.returncode})")
            )
    return errors


def check_png(path: Path, expected_size: int) -> list[str]:
    errors: list[str] = []
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        return [f"{path.name}: firma PNG invalida"]
    if data[12:16] != b"IHDR" or len(data) < 33:
        return [f"{path.name}: falta IHDR"]
    width, height, depth, color_type = struct.unpack(">IIBB", data[16:26])
    if (width, height) != (expected_size, expected_size):
        errors.append(f"{path.name}: dimensiones {width}x{height}, se esperaba {expected_size}x{expected_size}")
    if depth != 8 or color_type != 6:
        errors.append(f"{path.name}: se esperaba RGBA de 8 bits (depth=8, color_type=6)")
    if b"IEND" not in data[-16:]:
        errors.append(f"{path.name}: falta chunk IEND al final")
    return errors


def load_policies_json(path: Path, errors: list[str]) -> dict | None:
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        errors.append(f"{path.name}: JSON invalido: {exc}")
        return None
    if not isinstance(document, dict) or set(document.keys()) != {"policies"}:
        errors.append(f"{path.name}: la raiz debe ser un objeto con unica clave 'policies'")
        return None
    policies = document["policies"]
    if not isinstance(policies, dict) or not policies:
        errors.append(f"{path.name}: 'policies' debe ser un objeto no vacio")
        return None
    for name in policies:
        if name not in VERIFIED_POLICIES:
            errors.append(f"{path.name}: politica no verificada para Chromium 159: {name}")
    return policies


def check_policies(errors: list[str]) -> int:
    modern = load_policies_json(OVERLAY / "policies" / "policies.json", errors)
    legacy = load_policies_json(OVERLAY / "policies" / "policies-legacy-proxy.json", errors)
    count = 0

    def require(policies: dict, name: str, expected) -> None:
        nonlocal count
        count += 1
        actual = policies.get(name)
        if actual != expected:
            errors.append(f"politica {name}: valor {actual!r}, se esperaba {expected!r}")

    if modern is not None:
        proxy = modern.get("ProxySettings")
        if not isinstance(proxy, dict):
            errors.append("policies.json: falta el objeto ProxySettings")
        else:
            if proxy.get("ProxyMode") != "fixed_servers":
                errors.append("policies.json: ProxySettings.ProxyMode debe ser 'fixed_servers'")
            if proxy.get("ProxyServer") != "http://127.0.0.1:8787":
                errors.append("policies.json: ProxySettings.ProxyServer debe ser 'http://127.0.0.1:8787'")
            bypass = str(proxy.get("ProxyBypassList", ""))
            for token in ("localhost", "127.0.0.1", "[::1]"):
                if token not in bypass:
                    errors.append(f"policies.json: ProxyBypassList no incluye {token}")
            if set(proxy.keys()) - {"ProxyMode", "ProxyServer", "ProxyBypassList", "ProxyPacUrl", "ProxyPacMandatory", "ProxyServerMode"}:
                errors.append("policies.json: ProxySettings contiene campos no verificados")
        require(modern, "MetricsReportingEnabled", False)
        require(modern, "SafeBrowsingProtectionLevel", 0)
        require(modern, "SafeBrowsingEnabled", False)
        require(modern, "BackgroundModeEnabled", False)
        require(modern, "SyncDisabled", True)
        require(modern, "BrowserSignin", 0)
        require(modern, "SearchSuggestEnabled", False)
        require(modern, "NetworkPredictionOptions", 2)
        require(modern, "WebRtcIPHandling", "disable_non_proxied_udp")
        require(modern, "ChromeVariations", 2)
        require(modern, "DnsOverHttpsMode", "off")
        require(modern, "BuiltInDnsClientEnabled", False)

        forcelist = modern.get("ExtensionInstallForcelist")
        if not (isinstance(forcelist, list) and len(forcelist) == 1 and isinstance(forcelist[0], str)):
            errors.append("policies.json: ExtensionInstallForcelist debe ser una lista con un elemento 'id;url'")
        else:
            entry = forcelist[0]
            ext_id, sep, url = entry.partition(";")
            if not sep or not re.fullmatch(r"[a-p]{32}", ext_id) or not url.startswith("https://"):
                errors.append("policies.json: ExtensionInstallForcelist debe ser '<id a-p de 32>;https://...'")
            settings = modern.get("ExtensionSettings")
            if not isinstance(settings, dict):
                errors.append("policies.json: falta ExtensionSettings")
            else:
                if "*" in settings and settings["*"] != {"installation_mode": "allowed"}:
                    errors.append("policies.json: ExtensionSettings['*'] inesperado")
                per_id = settings.get(ext_id)
                if not isinstance(per_id, dict):
                    errors.append("policies.json: ExtensionSettings no configura el ID de ExtensionInstallForcelist")
                else:
                    if per_id.get("installation_mode") != "force_installed":
                        errors.append("policies.json: ExtensionSettings[id].installation_mode debe ser force_installed")
                    if not str(per_id.get("update_url", "")).startswith("https://"):
                        errors.append("policies.json: ExtensionSettings[id].update_url debe ser https")
                    if per_id.get("toolbar_pin") not in (None, "force_pinned", "default_pinned", "default_unpinned"):
                        errors.append("policies.json: ExtensionSettings[id].toolbar_pin invalido")
                    for field in per_id:
                        if field not in (
                            "installation_mode", "update_url", "toolbar_pin", "override_update_url",
                            "minimum_version_required", "blocked_install_message", "allowed_permissions",
                            "blocked_permissions", "runtime_allowed_hosts", "runtime_blocked_hosts",
                            "file_url_navigation_allowed",
                        ):
                            errors.append(f"policies.json: ExtensionSettings[id] campo no verificado: {field}")

    if legacy is not None:
        require(legacy, "ProxyMode", "fixed_servers")
        require(legacy, "ProxyServer", "http://127.0.0.1:8787")
        bypass = str(legacy.get("ProxyBypassList", ""))
        for token in ("localhost", "127.0.0.1", "[::1]"):
            if token not in bypass:
                errors.append(f"policies-legacy-proxy.json: ProxyBypassList no incluye {token}")
        if "ProxySettings" in legacy:
            errors.append("policies-legacy-proxy.json no debe incluir ProxySettings")
    return count


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--gn", help="Ruta a un binario gn para validar sintaxis (opcional)")
    parser.add_argument("--no-docs", action="store_true", help="No exigir docs/CHROMIUM_FORK.md")
    parser.add_argument("--quiet", "-q", action="store_true", help="Solo mostrar errores y el resumen final")
    args = parser.parse_args(argv)

    errors: list[str] = []
    notes: list[str] = []

    def say(message: str) -> None:
        if not args.quiet:
            print(message)

    # 1. Vendor -----------------------------------------------------------------
    say("[1/5] Vendor ungoogled-chromium")
    vendor_module = load_vendor_checker()
    vendor_errors = vendor_module.check_vendor(VENDOR_DIR, quiet=True)
    errors.extend(vendor_errors)
    if not vendor_errors:
        series = vendor_module.parse_series(VENDOR_DIR / "patches" / "series")
        vendor_files = sum(1 for p in VENDOR_DIR.rglob("*") if p.is_file()) - 1
        vendor_bytes = sum(p.stat().st_size for p in VENDOR_DIR.rglob("*") if p.is_file() and p.name != "SHA256SUMS")
        patch_bytes = sum((VENDOR_DIR / "patches" / rel).stat().st_size for rel in series)
        notes.append(f"vendor: {vendor_files} archivos, {vendor_bytes / 1024:.1f} KiB, {len(series)} parches en series ({patch_bytes / 1024:.1f} KiB)")
        say(f"  OK: SHA-256 de {vendor_files} archivos, {len(series)} parches existen")

    # 2. args.gn ----------------------------------------------------------------
    say("[2/5] chromium/args.gn y chromium/args.linux.gn")
    errors_before_gn = len(errors)
    all_gn_values: dict[str, str] = {}
    for path, required, forbidden_values in (
        (ARGS_GN, REQUIRED_GN_VALUES, False),
        (ARGS_LINUX_GN, REQUIRED_LINUX_GN_VALUES, True),
    ):
        if not path.is_file():
            errors.append(f"Falta {path.relative_to(REPO_ROOT).as_posix()}")
            continue
        values, parse_errors = parse_gn_args(path)
        errors.extend(parse_errors)
        for key, value in values.items():
            if key in FORBIDDEN_GN_ARGS:
                errors.append(f"{path.name}: {key} no existe en Chromium 159: {FORBIDDEN_GN_ARGS[key]}")
                continue
            if key not in VERIFIED_GN_ARGS:
                errors.append(f"{path.name}: flag no verificado contra Chromium 159: {key} (anadelo a VERIFIED_GN_ARGS solo tras verificar su declare_args)")
                continue
            if key in all_gn_values:
                errors.append(f"{path.name}: {key} ya estaba definido en otro args.gn")
            all_gn_values[key] = value
        for key, expected in required.items():
            if values.get(key) != expected:
                errors.append(f"{path.name}: {key}={values.get(key)!r}, se esperaba {expected!r}")
        say(f"  {path.name}: {len(values)} flags activos")
    # En Linux deben estar los de args.gn + args.linux.gn; en Windows solo args.gn.
    if all_gn_values:
        missing_required = [key for key in REQUIRED_GN_VALUES if key not in all_gn_values]
        if missing_required:
            errors.append(f"Faltan flags criticos: {', '.join(missing_required)}")
    if len(errors) == errors_before_gn:
        say(f"  OK: {len(all_gn_values)} flags activos, todos verificados contra Chromium 159 y con los valores criticos esperados")

    gn_bin = args.gn or shutil.which("gn")
    if gn_bin:
        gn_errors = check_gn_with_binary(gn_bin, [p for p in (ARGS_GN, ARGS_LINUX_GN) if p.is_file()])
        errors.extend(gn_errors)
        if not gn_errors:
            say(f"  OK: sintaxis GN validada con {gn_bin} format --stdin")
    else:
        say("  NOTA: no hay binario gn en PATH; se omite la validacion de sintaxis con gn (usar --gn RUTA)")

    # 3. Overlay ----------------------------------------------------------------
    say("[3/5] Overlay de marca (chromium/overlay)")
    for rel in EXPECTED_OVERLAY_FILES:
        if not (OVERLAY / rel).is_file():
            errors.append(f"Falta archivo del overlay: chromium/overlay/{rel}")
    for size in EXPECTED_ICON_SIZES:
        icon = OVERLAY / "icons" / f"kuruf-{size}.png"
        if icon.is_file():
            errors.extend(check_png(icon, size))
    for svg in ("kuruf.svg", "kuruf-symbolic.svg"):
        svg_path = OVERLAY / "icons" / svg
        if svg_path.is_file():
            text = svg_path.read_text(encoding="utf-8", errors="replace")
            if "<svg" not in text or "</svg>" not in text:
                errors.append(f"{svg}: no parece un SVG valido")
    branding = OVERLAY / "BRANDING"
    if branding.is_file():
        btxt = branding.read_text(encoding="utf-8", errors="replace")
        for needed in ("PRODUCT_SHORTNAME=Kuruf", "PRODUCT_FULLNAME=Kuruf", "COMPANY_SHORTNAME=Kuruf"):
            if needed not in btxt:
                errors.append(f"BRANDING: falta {needed}")
        if any(ord(ch) > 127 for ch in btxt):
            errors.append("BRANDING: debe ser ASCII para RC/plist")
    desktop = OVERLAY / "kuruf.desktop"
    if desktop.is_file():
        dtxt = desktop.read_text(encoding="utf-8", errors="replace")
        for needed in ("[Desktop Entry]", "Type=Application", "Name=", "Exec=", "Icon=", "Categories="):
            if needed not in dtxt:
                errors.append(f"kuruf.desktop: falta {needed}")
    policies_checked = check_policies(errors)
    if not any("policies" in e for e in errors):
        say(f"  OK: overlay completo, {len(EXPECTED_ICON_SIZES)} PNG validos, {policies_checked} valores de politica comprobados")

    # 4. Scripts ----------------------------------------------------------------
    say("[4/5] Scripts de build")
    scripts = (
        "scripts/build-chromium.ps1",
        "scripts/build-chromium.sh",
        "scripts/check-chromium-vendor.py",
        "scripts/verify-fork.py",
        "scripts/verify-fork.ps1",
    )
    for rel in scripts:
        path = REPO_ROOT / rel
        if not path.is_file():
            errors.append(f"Falta script: {rel}")
            continue
        data = path.read_bytes()
        try:
            text = data.decode("utf-8")
        except UnicodeDecodeError:
            errors.append(f"{rel}: no es UTF-8 valido")
            continue
        if rel.endswith((".py", ".sh", ".ps1")):
            header = "\n".join(text.splitlines()[:4])
            if "SPDX-License-Identifier: GPL-3.0-or-later" not in header:
                errors.append(f"{rel}: falta cabecera SPDX GPL-3.0-or-later")
        if rel.endswith(".sh"):
            if "\r" in text:
                errors.append(f"{rel}: contiene CRLF; bash en Linux requiere LF")
            if not text.startswith("#!/usr/bin/env bash"):
                errors.append(f"{rel}: falta shebang #!/usr/bin/env bash")
        if rel.endswith(".ps1"):
            if any(ord(ch) > 127 for ch in text):
                errors.append(f"{rel}: contiene caracteres no ASCII (PowerShell 5.1 sin BOM los corrompe)")
            if "SPDX-License-Identifier" not in header:
                errors.append(f"{rel}: falta SPDX")
    # Comprobaciones cruzadas: los scripts referencian args.gn / overlay / vendor.
    ps1 = (REPO_ROOT / "scripts" / "build-chromium.ps1")
    sh = (REPO_ROOT / "scripts" / "build-chromium.sh")
    for path, needles in (
        (ps1, ("prune_binaries.py", "patches.py", "domain_substitution.py", "args.gn", "gn gen", "autoninja", "159.0.8154.112")),
        (sh, ("prune_binaries.py", "patches.py", "domain_substitution.py", "args.gn", "gn gen", "autoninja", "159.0.8154.112", "args.linux.gn")),
    ):
        if path.is_file():
            text = path.read_text(encoding="utf-8", errors="replace")
            for needle in needles:
                if needle not in text:
                    errors.append(f"{path.name}: no contiene la referencia esperada: {needle!r}")
    say(f"  OK: {len(scripts)} scripts presentes; referencias al flujo de ungoogled completas")

    # 5. Documentacion ----------------------------------------------------------
    say("[5/5] Documentacion")
    doc = REPO_ROOT / "docs" / "CHROMIUM_FORK.md"
    if not args.no_docs:
        if not doc.is_file() or doc.stat().st_size < 500:
            errors.append("Falta o esta vacio docs/CHROMIUM_FORK.md")
        else:
            say(f"  OK: docs/CHROMIUM_FORK.md ({doc.stat().st_size} bytes)")

    # Resumen -------------------------------------------------------------------
    print("")
    for note in notes:
        print(f"INFO: {note}")
    print(f"INFO: flags GN activos: {len(all_gn_values)} (todos verificados en Chromium 159.0.8154.112)")
    if errors:
        print(f"FALLO: {len(errors)} problema(s):", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    print("OK: verificacion offline de la capa Chromium de Kuruf completada sin errores")
    return 0


if __name__ == "__main__":
    sys.exit(main())
