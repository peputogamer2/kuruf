#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Kit Kürüf para LibreWolf (motor Firefox/Gecko) en Linux (AppImage).
#
# Deja un Kürüf funcionando sin compilar ningún motor:
#   1. Descarga la AppImage oficial de LibreWolf (versión fijada) y la extrae.
#   2. Arranca el portero de Kürüf (kuruf proxy) si no está activo, confía en
#      su CA local (NSS certutil del perfil) y fija el proxy por política.
#   3. Crea el perfil Kürüf: tema userChrome/userContent, página de inicio
#      local con accesos y estadísticas, DuckDuckGo, privacidad, sin cuentas.
#   4. Abre LibreWolf con ese perfil.
#
# Uso:
#   scripts/kuruf-gecko.sh [--version 162.0.1-1] [--listen 127.0.0.1:8787]
#     [--data-dir DIR] [--url URL] [--no-proxy] [--skip-ca] [--no-launch]
#
# Nota honesta: esta variante Linux está escrita siguiendo el mismo diseño que
# la de Windows (scripts/kuruf-gecko.ps1) pero no se ha podido ejecutar en
# Linux en el entorno de desarrollo. Si algo falla, abre un issue.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="162.0.1-1"
LISTEN="127.0.0.1:8787"
DATA_DIR="${KURUF_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/kuruf}"
URL=""
NO_PROXY=0
SKIP_CA=0
NO_LAUNCH=0

usage() {
  sed -n '2,22p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
}

while [ $# -gt 0 ]; do
  case "$1" in
    --version) VERSION="$2"; shift 2 ;;
    --listen) LISTEN="$2"; shift 2 ;;
    --data-dir) DATA_DIR="$2"; shift 2 ;;
    --url) URL="$2"; shift 2 ;;
    --no-proxy) NO_PROXY=1; shift ;;
    --skip-ca) SKIP_CA=1; shift ;;
    --no-launch) NO_LAUNCH=1; shift ;;
    -h|--help) usage ;;
    *) echo "opción desconocida: $1 (usa --help)" >&2; exit 2 ;;
  esac
done

log() { printf '==> %s\n' "$*"; }
warn() { printf 'aviso: %s\n' "$*" >&2; }

mkdir -p "$DATA_DIR"
DATA_DIR="$(cd "$DATA_DIR" && pwd)"
ENGINE="$DATA_DIR/engine"
APP_ROOT="$ENGINE/librewolf-$VERSION"
APP_DIR="$APP_ROOT/squashfs-root"
APPIMAGE="$ENGINE/librewolf-$VERSION-x86_64.AppImage"
mkdir -p "$ENGINE"

# ---------------------------------------------------------------------------
# 1. Motor: LibreWolf AppImage extraída
# ---------------------------------------------------------------------------
if [ ! -x "$APP_DIR/AppRun" ]; then
  if [ ! -f "$APPIMAGE" ]; then
    log "Descargando LibreWolf $VERSION (AppImage x86_64, ~212 MB)…"
    curl -fL --retry 3 --max-time 900 -o "$APPIMAGE" \
      "https://dl.librewolf.net/librewolf/$VERSION/librewolf-$VERSION-linux-x86_64-appimage.AppImage"
    chmod +x "$APPIMAGE"
  fi
  log "Extrayendo la AppImage (--appimage-extract)…"
  mkdir -p "$APP_ROOT"
  ( cd "$APP_ROOT" && "$APPIMAGE" --appimage-extract >/dev/null )
fi
if [ ! -x "$APP_DIR/AppRun" ]; then
  echo "No se encontró $APP_DIR/AppRun tras extraer la AppImage." >&2
  exit 1
fi
echo "Motor LibreWolf: $APP_DIR/AppRun"

# ---------------------------------------------------------------------------
# 2. Portero de Kürüf y CA local
# ---------------------------------------------------------------------------
LISTEN_HOST="${LISTEN%%:*}"
LISTEN_PORT="${LISTEN##*:}"
CA_DIR="$DATA_DIR/ca"
CA_PEM="$CA_DIR/ca.pem"

port_open() {
  (exec 3<>"/dev/tcp/$LISTEN_HOST/$LISTEN_PORT") 2>/dev/null
}

if [ "$NO_PROXY" -eq 0 ]; then
  if ! port_open; then
    KURUF=""
    for c in "$REPO_ROOT/target/release/kuruf" "$REPO_ROOT/target/debug/kuruf"; do
      if [ -x "$c" ]; then KURUF="$c"; break; fi
    done
    if [ -z "$KURUF" ] && command -v kuruf >/dev/null 2>&1; then KURUF="$(command -v kuruf)"; fi
    if [ -z "$KURUF" ]; then
      echo "No hay portero en $LISTEN y no encontré kuruf. Compila: cargo build --release -p kuruf-cli (o usa --no-proxy)." >&2
      exit 1
    fi
    log "Arrancando el portero de Kürüf (kuruf proxy --listen $LISTEN)…"
    mkdir -p "$DATA_DIR/logs"
    nohup "$KURUF" proxy --listen "$LISTEN" >"$DATA_DIR/logs/proxy.out.log" 2>"$DATA_DIR/logs/proxy.err.log" &
    opened=0
    for _ in $(seq 1 60); do
      if port_open; then opened=1; break; fi
      sleep 0.5
    done
    if [ "$opened" -ne 1 ]; then
      echo "El portero no abrió $LISTEN en 30 s. Revisa $DATA_DIR/logs/proxy.err.log" >&2
      exit 1
    fi
  else
    echo "Portero de Kürüf ya activo en $LISTEN."
  fi
fi

# ---------------------------------------------------------------------------
# 3. Perfil Kürüf
# ---------------------------------------------------------------------------
GECKO_DIR="$REPO_ROOT/gecko"
PROFILE_DIR="$DATA_DIR/profile-gecko"
mkdir -p "$PROFILE_DIR/chrome"
cp -f "$GECKO_DIR/chrome/userChrome.css" "$PROFILE_DIR/chrome/userChrome.css"
cp -f "$GECKO_DIR/chrome/userContent.css" "$PROFILE_DIR/chrome/userContent.css"
cp -f "$GECKO_DIR/user.js" "$PROFILE_DIR/user.js"

HOME_DIR="$DATA_DIR/gecko-home"
mkdir -p "$HOME_DIR"
cp -f "$GECKO_DIR/home/index.html" "$HOME_DIR/index.html"
HOME_URI="file://$(python3 -c 'import sys,urllib.parse; print(urllib.parse.quote(sys.argv[1]))' "$HOME_DIR/index.html")"

if [ "$NO_PROXY" -eq 0 ] && [ "$SKIP_CA" -eq 0 ]; then
  if [ -f "$CA_PEM" ]; then
    if command -v certutil >/dev/null 2>&1; then
      log "Importando el CA local de Kürüf en la base NSS del perfil…"
      [ -f "$PROFILE_DIR/cert9.db" ] || certutil -N --empty-password -d "sql:$PROFILE_DIR" >/dev/null
      certutil -A -n "Kuruf Local CA" -t "C,," -i "$CA_PEM" -d "sql:$PROFILE_DIR" >/dev/null \
        || warn "No se pudo importar el CA con certutil; HTTPS podría fallar."
    else
      warn "No hay 'certutil' (NSS). Instala libnss3-tools para confiar en el CA automáticamente."
      warn "Alternativa: copia $CA_PEM a /usr/local/share/ca-certificates/kuruf-ca.crt y ejecuta 'sudo update-ca-certificates'."
    fi
  else
    warn "Todavía no existe $CA_PEM; ejecuta el portero una vez y repite."
  fi
fi

log "Aplicando políticas de Kürüf (proxy, búsqueda, privacidad, UI)…"
python3 - "$APP_DIR" "$DATA_DIR" "$LISTEN" "$HOME_URI" "$NO_PROXY" <<'PY'
import json, os, shutil, sys

app_dir, data_dir, listen, home_uri, no_proxy = sys.argv[1:6]
no_proxy = no_proxy == "1"

candidates = []
for root, dirs, files in os.walk(app_dir):
    depth = root[len(app_dir):].count(os.sep)
    if depth > 3:
        dirs[:] = []
        continue
    if "policies.json" in files and os.path.basename(root) == "distribution":
        candidates.append(os.path.join(root, "policies.json"))
policies_path = candidates[0] if candidates else os.path.join(app_dir, "distribution", "policies.json")
os.makedirs(os.path.dirname(policies_path), exist_ok=True)
backup_path = os.path.join(os.path.dirname(policies_path), "policies.librewolf.json")
if os.path.exists(policies_path) and not os.path.exists(backup_path):
    shutil.copyfile(policies_path, backup_path)
try:
    with open(backup_path if os.path.exists(backup_path) else policies_path, "r", encoding="utf-8") as fh:
        data = json.load(fh)
except FileNotFoundError:
    data = {}
pol = data.setdefault("policies", {})

if not no_proxy:
    pol["Proxy"] = {"Mode": "fixed_servers", "Server": "http://" + listen, "Locked": True}

prefs = pol.setdefault("Preferences", {})
prefs.update({
    "toolkit.legacyUserProfileCustomizations.stylesheets": True,
    "security.enterprise_roots.enabled": True,
    "browser.startup.homepage": home_uri,
    "browser.startup.page": 1,
    "browser.newtabpage.enabled": True,
    "browser.search.suggest.enabled": False,
    "browser.urlbar.suggest.searches": False,
    "browser.urlbar.suggest.topsites": False,
    "browser.newtabpage.activity-stream.showSponsored": False,
    "browser.newtabpage.activity-stream.showSponsoredTopSites": False,
    "browser.newtabpage.activity-stream.feeds.section.topstories": False,
    "browser.newtabpage.activity-stream.showWeather": False,
    "identity.fxaccounts.enabled": False,
    "browser.accounts.enabled": False,
    "privacy.globalprivacycontrol.enabled": True,
    "privacy.globalprivacycontrol.functionality.enabled": True,
    "browser.aboutwelcome.enabled": False,
    "browser.shell.checkDefaultBrowser": False,
})

pol["Homepage"] = {"URL": home_uri, "StartPage": "homepage"}
pol["SearchEngines"] = {"Default": "DuckDuckGo", "Remove": ["Google", "Bing"]}
pol["DisablePocket"] = True
pol["DisableFirefoxAccounts"] = True
fh = pol.setdefault("FirefoxHome", {})
fh.update({"TopSites": True, "SponsoredTopSites": False, "Stories": False, "SponsoredStories": False})

with open(policies_path, "w", encoding="utf-8") as fh_out:
    json.dump(data, fh_out, ensure_ascii=False, indent=2)
print("    Políticas aplicadas en", policies_path)
PY

echo "    Perfil Kürüf: $PROFILE_DIR"
echo "    Página de inicio: $HOME_URI"

# ---------------------------------------------------------------------------
# 4. Lanzar
# ---------------------------------------------------------------------------
if [ "$NO_LAUNCH" -eq 1 ]; then
  log "Configuración lista (--no-launch). No se abre el navegador."
  exit 0
fi

log "Abriendo Kürüf (LibreWolf)…"
if [ -n "$URL" ]; then
  nohup "$APP_DIR/AppRun" -profile "$PROFILE_DIR" -no-remote "$URL" >/dev/null 2>&1 &
else
  nohup "$APP_DIR/AppRun" -profile "$PROFILE_DIR" -no-remote >/dev/null 2>&1 &
fi

UI_EXE=""
for c in "$REPO_ROOT/target/release/kuruf-ui" "$REPO_ROOT/target/debug/kuruf-ui"; do
  if [ -x "$c" ]; then UI_EXE="$c"; break; fi
done
if [ -n "$UI_EXE" ]; then
  nohup "$UI_EXE" >/dev/null 2>&1 &
  echo "    Panel de Kürüf (kuruf-ui) abierto."
fi
echo "Kürüf Gecko listo. Motor: LibreWolf $VERSION · Portero: http://$LISTEN"
