#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Compilación cruzada de Kürüf (Chromium 159) para Windows x64 DESDE LINUX.
#
# Sigue el flujo oficial de Chromium documentado en docs/win_cross.md
# ("Cross-compiling Chrome/win"):
#   - .gclient con target_os = ['win']
#   - toolchain de Windows empaquetado en un <hash>.zip (lo genera una vez
#     scripts/package-win-toolchain.ps1 en un PC Windows con VS 2026 + Windows SDK)
#   - variables: DEPOT_TOOLS_WIN_TOOLCHAIN_BASE_URL y GYP_MSVS_HASH_<hash>
#   - GN con target_os = "win", target_cpu = "x64"
#   - objetivo: mini_installer (se copia el .exe a un Windows y se instala)
#
# Además aplica la pila de ungoogled-chromium (vendorizada en
# chromium/upstream/ungoogled-chromium) con las utilidades oficiales
# (prune_binaries.py, patches.py, domain_substitution.py) y, por defecto, el
# subconjunto SEGURO para host Linux de los parches de Windows de
# ungoogled-chromium-windows (chromium/upstream/ungoogled-chromium-windows):
# todos menos los que dependen de un host Windows o del toolchain de
# downloads.ini (ver EXCLUDED_HOST_WINDOWS_PATCHES en el script).
#   --no-win-patches   : no aplica ningún parche de Windows
#   --with-win-patches : aplica los 25 parches de Windows (EXPERIMENTAL: los
#                        excluidos por defecto pueden fallar en host Linux)
# Antes de `gn gen` aplica la marca de Kuruf con scripts/apply-branding.py
# (copia/genera chrome/app/theme/kuruf/ para los args branding_path_*).
#
# Requisitos en la máquina Linux (x86_64, Ubuntu 24.04 recomendado):
#   - 16+ vCPU, 64 GB RAM recomendado (8 vCPU / 32 GB es el mínimo práctico),
#     ~120 GB libres (250-300 GB de disco para ir sobrado)
#   - git, python3, curl, GNU patch, xz-utils, lsb_release
#   - El <hash>.zip del toolchain de Windows (generado con package-win-toolchain.ps1)
#     copiado a la VM, p. ej. en /root/win_toolchain/<hash>.zip
#
# Uso:
#   scripts/build-chromium-cross-win.sh [--work-dir DIR] [--toolchain-dir DIR]
#       (--fetch | --apply | --build | --all) [--toolchain-hash HASH]
#       [--no-win-patches | --with-win-patches] [--target TARGET] [--no-lto]
#       [--fail-on-unused-args] [--check]
#
# Ejemplos:
#   scripts/build-chromium-cross-win.sh --check
#   scripts/build-chromium-cross-win.sh --work-dir "$HOME/kuruf-cross-win" \
#       --toolchain-dir "$HOME/win_toolchain" --all
#
# IMPORTANTE (honestidad): este flujo NO se ha ejecutado de principio a fin en
# el entorno de desarrollo de Kürüf (no hay Linux ni VS 2026 aquí). La sintaxis
# se valida con `bash -n` y la documentación se apoya en docs/win_cross.md y
# build/vs_toolchain.py del tag 159.0.8154.112. Ver docs/CROSS_WIN.md,
# sección "Riesgos y qué hacer si falla".
set -euo pipefail

CHROMIUM_VERSION="159.0.8154.112"
UPSTREAM_TAG="159.0.8154.112-1"
WIN_UPSTREAM_TAG="159.0.8154.112-1.1"
EXPECTED_TOOLCHAIN_HASH="3bfcb536c8" # build/vs_toolchain.py en Chromium 159
WIN_SDK_VERSION="10.0.28000.0"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
VENDOR_DIR="${REPO_ROOT}/chromium/upstream/ungoogled-chromium"
WIN_VENDOR_DIR="${REPO_ROOT}/chromium/upstream/ungoogled-chromium-windows"
ARGS_GN_SRC="${REPO_ROOT}/chromium/args.gn"
CHECK_VENDOR="${REPO_ROOT}/scripts/check-chromium-vendor.py"
APPLY_BRANDING="${REPO_ROOT}/scripts/apply-branding.py"

# ---------------------------------------------------------------------------
# Parches de ungoogled-chromium-windows: seleccion para host Linux
# ---------------------------------------------------------------------------
# Lista EXPLICITA de parches de la serie del vendor Windows que NO se aplican
# por defecto en el build cruzado Linux -> Windows: dependen de un host Windows
# (herramientas de host, winreg/rc.exe/gn.exe, rutas windows-*) o del toolchain
# de downloads.ini, y no funcionan (o no aplican) con host Linux.
# El resto (privacidad/des-Googlificacion y fixes independientes del host) SI se
# aplican por defecto con --apply.
#   --no-win-patches   : no aplica ninguno de los 25
#   --with-win-patches : aplica los 25 de patches/series (EXPERIMENTAL)
declare -A EXCLUDED_HOST_WINDOWS_PATCHES=(
    ["ungoogled-chromium/windows/windows-fix-building-gn.patch"]="bootstrap de GN para host Windows (gn.exe/MSVC); en Linux se usa el gn de depot_tools"
    ["ungoogled-chromium/windows/windows-disable-rcpy.patch"]="tool_wrapper.py invoca rc.exe de MSVC y lanza RuntimeError si sys.platform != win32"
    ["ungoogled-chromium/windows/windows-compile-mini-installer.patch"]="create_installer_archive.py hace 'import winreg' (solo Windows) para localizar 7zFM.exe"
    ["ungoogled-chromium/windows/windows-fix-building-with-rust.patch"]="asume el toolchain de downloads.ini (rust-toolchain, LLVM en third_party/llvm-build, crates windows-* re-vendorizados)"
    ["ungoogled-chromium/windows/windows-fix-python.patch"]="cambia .gn script_executable a python3 del PATH (workaround de host Windows)"
    ["ungoogled-chromium/windows/windows-fix-typescript-lib-dom.patch"]="parchea third_party/typescript/windows-amd64 (herramienta de host Windows; en Linux no se usa esa ruta)"
)

WORK_DIR="${HOME}/kuruf-cross-win"
TOOLCHAIN_DIR=""
TOOLCHAIN_HASH=""
TOOLCHAIN_HASH_FROM_TREE=""
DO_FETCH=0
DO_APPLY=0
DO_BUILD=0
DO_CHECK=0
WIN_PATCHES_MODE="safe" # safe (por defecto) | all (--with-win-patches) | none (--no-win-patches)
NO_LTO=0
FAIL_ON_UNUSED_ARGS=0
TARGETS=()

# ---------------------------------------------------------------------------
# Salida
# ---------------------------------------------------------------------------
step() { printf '\n==> %s\n' "$*"; }
info() { printf '    %s\n' "$*"; }
ok()   { printf '    OK: %s\n' "$*"; }
warn() { printf '    AVISO: %s\n' "$*" >&2; }
die()  { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

run() {
    info "+ $*"
    "$@"
}

usage() {
    sed -n '2,50p' "$0" | sed 's/^# \{0,1\}//'
    exit 0
}

# ---------------------------------------------------------------------------
# Utilidades
# ---------------------------------------------------------------------------
find_python() {
    local c
    for c in python3 python; do
        if command -v "$c" >/dev/null 2>&1 && "$c" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)' 2>/dev/null; then
            command -v "$c"; return 0
        fi
    done
    return 1
}

find_patch() {
    local c
    for c in "${PATCH_BIN:-}" patch gpatch; do
        [ -n "$c" ] || continue
        if command -v "$c" >/dev/null 2>&1; then command -v "$c"; return 0; fi
    done
    return 1
}

chromium_version_in_tree() {
    local vf="$1/chrome/VERSION"
    [ -f "$vf" ] || return 1
    awk -F= '/^MAJOR=/{m=$2} /^MINOR=/{n=$2} /^BUILD=/{b=$2} /^PATCH=/{p=$2} END{if(m!="") printf "%s.%s.%s.%s\n", m, n, b, p}' "$vf"
}

assert_chromium_version() {
    local src="$1" got
    got="$(chromium_version_in_tree "$src" || true)"
    [ "$got" = "$CHROMIUM_VERSION" ] || die "el árbol de Chromium no es ${CHROMIUM_VERSION} (encontrado: ${got:-desconocido}) en ${src}"
}

# Detecta el TOOLCHAIN_HASH real del árbol (p. ej. 3bfcb536c8 en 159.0.8154.112).
read_toolchain_hash_from_tree() {
    local src="$1" vt="${1}/build/vs_toolchain.py" h=""
    [ -f "$vt" ] || return 1
    h="$(sed -n "s/^TOOLCHAIN_HASH = '\([0-9a-f]\{6,\}\)'.*/\1/p" "$vt" | head -n1)"
    [ -n "$h" ] || return 1
    printf '%s' "$h"
}

# Resuelve el zip del toolchain (auto-detecta <hash>.zip si no se pasó --toolchain-hash).
resolve_toolchain() {
    [ -n "$TOOLCHAIN_DIR" ] || die "falta --toolchain-dir DIR (carpeta con el <hash>.zip generado por package-win-toolchain.ps1)"
    [ -d "$TOOLCHAIN_DIR" ] || die "no existe el directorio del toolchain: $TOOLCHAIN_DIR"
    TOOLCHAIN_DIR="$(cd "$TOOLCHAIN_DIR" && pwd)"

    if [ -z "$TOOLCHAIN_HASH" ]; then
        local f base
        local -a zips=()
        for f in "$TOOLCHAIN_DIR"/*.zip; do
            [ -f "$f" ] || continue
            base="$(basename "$f" .zip)"
            if [[ "$base" =~ ^[0-9a-f]{10}$ ]]; then zips+=("$base"); fi
        done
        [ "${#zips[@]}" -ge 1 ] || die "no hay ningún <hash>.zip (10 hex) en $TOOLCHAIN_DIR. Copia ahí el zip de package-win-toolchain.ps1."
        if [ "${#zips[@]}" -gt 1 ]; then
            die "hay varios <hash>.zip en $TOOLCHAIN_DIR (${zips[*]}); indica --toolchain-hash HASH"
        fi
        TOOLCHAIN_HASH="${zips[0]}"
    fi
    [ -f "$TOOLCHAIN_DIR/${TOOLCHAIN_HASH}.zip" ] || die "no existe $TOOLCHAIN_DIR/${TOOLCHAIN_HASH}.zip"

    local key="${TOOLCHAIN_HASH_FROM_TREE:-$EXPECTED_TOOLCHAIN_HASH}"
    export DEPOT_TOOLS_WIN_TOOLCHAIN_BASE_URL="$TOOLCHAIN_DIR"
    export "GYP_MSVS_HASH_${key}=${TOOLCHAIN_HASH}"
    ok "toolchain Windows: ${TOOLCHAIN_HASH}.zip · DEPOT_TOOLS_WIN_TOOLCHAIN_BASE_URL=${TOOLCHAIN_DIR} · GYP_MSVS_HASH_${key}=${TOOLCHAIN_HASH}"
    if [ -n "$TOOLCHAIN_HASH_FROM_TREE" ] && [ "$TOOLCHAIN_HASH_FROM_TREE" != "$EXPECTED_TOOLCHAIN_HASH" ]; then
        warn "el TOOLCHAIN_HASH del árbol (${TOOLCHAIN_HASH_FROM_TREE}) difiere del esperado para 159 (${EXPECTED_TOOLCHAIN_HASH}); se usa el del árbol"
    fi
}

check_requirements() {
    step "Comprobando requisitos del host Linux"
    local os
    os="$(uname -s)"
    [ "$os" = "Linux" ] || die "este script es para hosts Linux (detectado: $os). En macOS usa el flujo de docs/win_cross.md."
    local arch
    arch="$(uname -m)"
    [ "$arch" = "x86_64" ] || warn "arquitectura del host ${arch}: el flujo está pensado para x86_64"

    mkdir -p "$WORK_DIR"
    local py patch_bin
    py="$(find_python || true)"
    [ -n "$py" ] || die "se requiere Python 3.8+ (python3)"
    ok "Python: $py ($($py --version 2>&1))"
    patch_bin="$(find_patch || true)"
    [ -n "$patch_bin" ] || die "no se encuentra GNU patch (apt install patch)"
    ok "GNU patch: $patch_bin"
    command -v git >/dev/null 2>&1 || die "se requiere git"
    command -v curl >/dev/null 2>&1 || die "se requiere curl"
    command -v tar >/dev/null 2>&1 || die "se requiere tar"
    command -v xz >/dev/null 2>&1 || warn "no se encuentra xz (puede hacer falta para dependencias)"
    command -v lsb_release >/dev/null 2>&1 || warn "no se encuentra lsb_release (Chromium lo usa en install-build-deps.sh; en Debian/Ubuntu: apt install lsb-release)"

    # build/ciopfs (lo usa vs_toolchain.py para montar el toolchain) enlaza con FUSE 2.
    if command -v ldconfig >/dev/null 2>&1 && ! ldconfig -p | grep -q 'libfuse\.so\.2'; then
        die "falta libfuse.so.2, necesaria para montar el toolchain de Windows (Ubuntu 24.04: apt install libfuse2t64; 22.04: libfuse2)"
    fi

    local mem_kb mem_gb cpus disk_gb
    mem_kb="$(awk '/^MemTotal:/{print $2}' /proc/meminfo 2>/dev/null || echo 0)"
    mem_gb=$(( mem_kb / 1024 / 1024 ))
    cpus="$(nproc 2>/dev/null || echo 0)"
    disk_gb="$(df -Pk "$WORK_DIR" 2>/dev/null | awk 'NR==2{print int($4/1024/1024)}' || echo 0)"
    info "Host: ${cpus} vCPU · ${mem_gb} GB RAM · ${disk_gb} GB libres en ${WORK_DIR}"
    [ "$mem_gb" -ge 15 ] || warn "menos de 16 GB de RAM: el enlazado puede fallar (se recomienda 32-64 GB)"
    [ "$disk_gb" -ge 100 ] || die "se necesitan al menos ~100 GB libres en ${WORK_DIR} (hay ${disk_gb} GB)"

    # Toolchain de Windows: imprescindible para el flujo cruzado.
    resolve_toolchain
    ok "requisitos básicos correctos"
}

# ---------------------------------------------------------------------------
# Paso 1: fetch
# ---------------------------------------------------------------------------
fetch_step() {
    step "1/3 Obtener Chromium ${CHROMIUM_VERSION} con depot_tools (target_os=['win'])"
    mkdir -p "$WORK_DIR"
    resolve_toolchain

    local depot_tools="${WORK_DIR}/depot_tools"
    if [ ! -d "${depot_tools}/.git" ]; then
        info "clonando depot_tools (unos minutos)"
        run git clone https://chromium.googlesource.com/chromium/tools/depot_tools.git "$depot_tools"
    else
        info "depot_tools ya existe en ${depot_tools} (no se actualiza automáticamente)"
    fi

    export PATH="${depot_tools}:${PATH}"
    export PYTHONDONTWRITEBYTECODE=1

    # IMPORTANTE: 'fetch chromium' NO crea un subdirectorio 'chromium': deja
    # src/ y .gclient/ en el directorio actual. Por eso se ejecuta dentro de
    # ${WORK_DIR}/chromium para que el arbol quede en ${WORK_DIR}/chromium/src,
    # que es la ruta que esperan todos los demas pasos (apply/build).
    local checkout="${WORK_DIR}/chromium"
    local src="${checkout}/src"
    mkdir -p "$checkout"

    # Reintentos con espera creciente para pasos de red: googlesource puede
    # devolver HTTP 429 ("Short term server-time rate limit exceeded") cuando
    # se lanzan muchos git en paralelo desde la IP del runner. Se usa -j 2 y,
    # si un intento falla, se reanuda con gclient sync (que reutiliza lo ya
    # descargado).
    retry_net() {
        local attempts="$1" delay="$2" label="$3"; shift 3
        local attempt=1
        while [ "$attempt" -le "$attempts" ]; do
            info "intento ${attempt}/${attempts}: ${label}"
            if "$@"; then return 0; fi
            if [ "$attempt" -lt "$attempts" ]; then
                warn "${label} fallo (intento ${attempt}/${attempts}); esperando ${delay}s antes de reintentar"
                sleep "$delay"
                delay=$(( delay * 2 ))
            fi
            attempt=$(( attempt + 1 ))
        done
        return 1
    }

    if [ ! -f "${checkout}/.gclient" ]; then
        info "ejecutando 'fetch --nohooks --no-history chromium' en ${checkout} (clon superficial: solo la revision actual, mucho mas rapido y con muchas menos peticiones que el historial completo)"
        if ! ( cd "$checkout" && fetch --nohooks --no-history chromium ); then
            warn "'fetch --nohooks --no-history chromium' fallo a mitad (p. ej. HTTP 429 de googlesource); se reanuda con 'gclient sync --nohooks --no-history --reset --force'"
        fi
    fi
    if [ ! -f "${checkout}/.gclient" ]; then
        retry_net 3 30 "fetch --nohooks --no-history chromium" bash -c 'cd "$1" && fetch --nohooks --no-history chromium' _ "$checkout" \
            || die "no se pudo crear el checkout de Chromium (fetch fallo 3 veces)"
    fi
    # gclient sync --nohooks es reanudable. --no-history mantiene el clon superficial;
    # --reset/--force limpian repos DEPS a medio bajar que dejaron un intento fallido
    # (evita "Your local changes would be overwritten by checkout").
    retry_net 5 30 "gclient sync --nohooks --no-history --reset --force (completar descarga)" bash -c 'cd "$1" && gclient sync --nohooks --no-history --reset --force' _ "$checkout" \
        || die "gclient sync --nohooks fallo tras 5 intentos (posible limite de tasa persistente de googlesource)"

    info "fijando tag ${CHROMIUM_VERSION} (fetch superficial del tag)"
    retry_net 4 20 "git fetch --depth 1 origin tag ${CHROMIUM_VERSION}" git -C "$src" fetch --depth 1 origin tag "$CHROMIUM_VERSION" \
        || die "no se pudo descargar el tag ${CHROMIUM_VERSION}"
    # Rama local apuntando al tag (como docs/working_with_release_branches):
    # gclient sync conserva mejor una rama local que un HEAD separado.
    run git -C "$src" checkout -B "kuruf-${CHROMIUM_VERSION}" "refs/tags/${CHROMIUM_VERSION}"

    # Lee el TOOLCHAIN_HASH real del árbol antes de sincronizar (los hooks de
    # win_toolchain lo necesitan para la variable GYP_MSVS_HASH_<hash>).
    TOOLCHAIN_HASH_FROM_TREE="$(read_toolchain_hash_from_tree "$src" || true)"
    [ -n "$TOOLCHAIN_HASH_FROM_TREE" ] || die "no se pudo leer TOOLCHAIN_HASH de ${src}/build/vs_toolchain.py"
    info "TOOLCHAIN_HASH del árbol: ${TOOLCHAIN_HASH_FROM_TREE} (esperado para 159: ${EXPECTED_TOOLCHAIN_HASH})"
    resolve_toolchain

    # .gclient: añadir target_os = ['win'] si no está.
    local gclient="${checkout}/.gclient"
    if [ ! -f "$gclient" ] && [ -f "${WORK_DIR}/.gclient" ]; then
        gclient="${WORK_DIR}/.gclient"
    fi
    if [ ! -f "$gclient" ] && [ -f "${src}/.gclient" ]; then
        gclient="${src}/.gclient"
    fi
    if [ -f "$gclient" ]; then
        if grep -q "target_os" "$gclient"; then
            if ! grep -Eq "['\"]win['\"]" "$gclient"; then
                die "el archivo $gclient ya tiene target_os pero sin 'win'; añade 'win' a la lista y reintenta"
            fi
            ok ".gclient ya incluye target_os con 'win'"
        else
            printf "\ntarget_os = ['win']\n" >> "$gclient"
            ok "añadido target_os = ['win'] a $gclient"
        fi
    else
        die "no se encontró .gclient tras 'fetch' (buscado en ${checkout}/.gclient, ${WORK_DIR}/.gclient y ${src}/.gclient)"
    fi

    info "gclient sync -D --with_branch_heads --with_tags --no-history (sincroniza DEPS de Windows en superficial y ejecuta hooks, incluido win_toolchain)"
    retry_net 5 30 "gclient sync -D --with_branch_heads --with_tags --no-history" bash -c 'cd "$1" && gclient sync -D --with_branch_heads --with_tags --no-history' _ "$src" \
        || die "gclient sync -D --with_branch_heads --with_tags --no-history fallo tras 5 intentos (posible limite de tasa de googlesource)"

    # Comprobar que gclient sync no movio HEAD fuera del tag fijado.
    local head_commit tag_commit
    head_commit="$(git -C "$src" rev-parse HEAD 2>/dev/null || true)"
    tag_commit="$(git -C "$src" rev-parse "refs/tags/${CHROMIUM_VERSION}^{commit}" 2>/dev/null || true)"
    if [ -n "$tag_commit" ] && [ "$head_commit" != "$tag_commit" ]; then
        die "gclient sync movio HEAD (${head_commit:0:12}) fuera del tag ${CHROMIUM_VERSION} (${tag_commit:0:12}); los DEPS sincronizados no corresponden al tag"
    fi

    assert_chromium_version "$src"
    ok "fuentes de Chromium ${CHROMIUM_VERSION} listas para target Windows (cruzado)"
    info "Siguiendo docs/win_cross.md: si el hook win_toolchain falla, revisa que el zip sea ${TOOLCHAIN_HASH}.zip y que VS/SDK empaquetados sean VS 2026 + SDK ${WIN_SDK_VERSION}"
}

# ---------------------------------------------------------------------------
# Paso 2: apply
# ---------------------------------------------------------------------------
verify_win_vendor() {
    local py="$1"
    run "$py" - "$WIN_VENDOR_DIR" <<'PY'
import hashlib, pathlib, sys
root = pathlib.Path(sys.argv[1])
sums = root / "SHA256SUMS"
if not sums.is_file():
    raise SystemExit(f"falta {sums}")
count = 0
for line in sums.read_text(encoding="utf-8").splitlines():
    if not line.strip():
        continue
    digest, rel = line.split("  ", 1)
    got = hashlib.sha256((root / rel).read_bytes()).hexdigest()
    if got != digest:
        raise SystemExit(f"SHA-256 no coincide: {rel}")
    count += 1
series = root / "patches" / "series"
patches = [l.strip() for l in series.read_text(encoding="utf-8").splitlines() if l.strip() and not l.strip().startswith("#")]
for p in patches:
    if not (root / "patches" / p).is_file():
        raise SystemExit(f"parche de series ausente: {p}")
print(f"OK: vendor Windows {count} archivos verificados, {len(patches)} parches en series")
PY
}

# Aplica los parches de ungoogled-chromium-windows según WIN_PATCHES_MODE:
#   safe -> todos los de patches/series menos EXCLUDED_HOST_WINDOWS_PATCHES
#   all  -> los 25 de patches/series (--with-win-patches, experimental)
#   none -> ninguno (--no-win-patches)
# patches.py apply solo entiende un directorio completo con su series, así que
# se construye un subconjunto temporal (copia de los .patch seleccionados).
apply_win_patches() {
    local py="$1" src="$2"
    local series="${WIN_VENDOR_DIR}/patches/series"
    local subset_dir entry count=0 total=0 skipped=0
    [ -f "$series" ] || die "falta ${series}"

    subset_dir="$(mktemp -d "${TMPDIR:-/tmp}/kuruf-win-patches.XXXXXX")" || die "no se pudo crear el directorio temporal para los parches Windows"
    : > "${subset_dir}/series"
    while IFS= read -r entry || [ -n "$entry" ]; do
        entry="${entry%%#*}"
        entry="$(printf '%s' "$entry" | tr -d '\r' | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')"
        [ -n "$entry" ] || continue
        total=$((total + 1))
        [ -f "${WIN_VENDOR_DIR}/patches/${entry}" ] || { rm -rf "$subset_dir"; die "parche de series ausente en vendor Windows: ${entry}"; }
        if [ "$WIN_PATCHES_MODE" = "safe" ] && [ -n "${EXCLUDED_HOST_WINDOWS_PATCHES[$entry]+set}" ]; then
            skipped=$((skipped + 1))
            continue
        fi
        mkdir -p "${subset_dir}/$(dirname "$entry")"
        cp "${WIN_VENDOR_DIR}/patches/${entry}" "${subset_dir}/${entry}"
        printf '%s\n' "$entry" >> "${subset_dir}/series"
        count=$((count + 1))
    done < "$series"

    if [ "$count" -eq 0 ]; then
        rm -rf "$subset_dir"
        die "la selección de parches Windows quedó vacía (vendor Windows sin parches o series inesperada)"
    fi

    case "$WIN_PATCHES_MODE" in
        safe)
            info "parches Windows (${WIN_UPSTREAM_TAG}): ${count}/${total} seleccionados (subconjunto seguro para host Linux; ${skipped} excluidos por depender de host Windows, ver EXCLUDED_HOST_WINDOWS_PATCHES)"
            ;;
        all)
            warn "aplicando TODOS los parches de Windows (${WIN_UPSTREAM_TAG}: ${count}): modo experimental; los excluidos por defecto pueden fallar en host Linux"
            ;;
    esac
    info "patches.py apply (${WIN_UPSTREAM_TAG}: parches Windows seleccionados, tras la pila principal)"
    if ! run "$py" "${VENDOR_DIR}/utils/patches.py" apply "$src" "$subset_dir"; then
        rm -rf "$subset_dir"
        die "falló patches.py apply sobre los parches Windows (modo ${WIN_PATCHES_MODE}); revisa el error anterior"
    fi
    rm -rf "$subset_dir"
    ok "parches Windows aplicados: ${count}/${total} (modo ${WIN_PATCHES_MODE})"
}

apply_step() {
    step "2/3 Podar binarios, aplicar parches ungoogled y sustituir dominios"
    local src="${WORK_DIR}/chromium/src"
    [ -f "${src}/chrome/VERSION" ] || die "no existe el árbol de Chromium en ${src}; ejecuta antes --fetch"
    assert_chromium_version "$src"

    local py patch_bin
    py="$(find_python || true)"
    [ -n "$py" ] || die "se requiere Python 3.8+"
    patch_bin="$(find_patch || true)"
    [ -n "$patch_bin" ] || die "se requiere GNU patch"
    export PATCH_BIN="$patch_bin"

    info "verificando vendors (SHA-256 + series)"
    run "$py" "$CHECK_VENDOR"
    verify_win_vendor "$py"

    local marker="${src}/.kuruf-cross-patched"
    if [ -f "$marker" ]; then
        ok "el árbol ya tiene .kuruf-cross-patched; se omite --apply (usa un WorkDir limpio para reaplicar)"
        return 0
    fi

    local cache="${WORK_DIR}/domsubcache.tar.gz"
    if [ -e "$cache" ]; then
        die "existe $cache pero no el marcador .kuruf-cross-patched: árbol a medio aplicar. Usa un WorkDir limpio."
    fi

    local utils_dir="${VENDOR_DIR}/utils"

    info "prune_binaries.py (elimina binarios precompilados del árbol)"
    run "$py" "${utils_dir}/prune_binaries.py" --keep-contingent-paths "$src" "${VENDOR_DIR}/pruning.list"

    info "patches.py apply (${UPSTREAM_TAG}: pila principal de ungoogled-chromium)"
    run "$py" "${utils_dir}/patches.py" apply "$src" "${VENDOR_DIR}/patches"

    if [ "$WIN_PATCHES_MODE" = "none" ]; then
        info "parches de ungoogled-chromium-windows omitidos (--no-win-patches)"
    else
        apply_win_patches "$py" "$src"
    fi

    info "domain_substitution.py apply"
    run "$py" "${utils_dir}/domain_substitution.py" apply \
        -r "${VENDOR_DIR}/domain_regex.list" \
        -f "${VENDOR_DIR}/domain_substitution.list" \
        -c "$cache" \
        "$src"

    {
        printf 'ungoogled-chromium %s + kuruf cross-win %s\n' "$UPSTREAM_TAG" "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
        printf 'ungoogled-chromium-windows %s: win-patches=%s\n' "$WIN_UPSTREAM_TAG" "$WIN_PATCHES_MODE"
    } > "$marker"
    ok "parches y sustitución de dominios aplicados"
}

# ---------------------------------------------------------------------------
# Paso 3: build
# ---------------------------------------------------------------------------
build_step() {
    step "3/3 args.gn + gn gen + autoninja (target Windows x64 cruzado: ${TARGETS[*]})"
    local src="${WORK_DIR}/chromium/src"
    [ -f "${src}/chrome/VERSION" ] || die "no existe el árbol de Chromium en ${src}; ejecuta antes --fetch y --apply"
    assert_chromium_version "$src"
    [ -f "${src}/.kuruf-cross-patched" ] || die "el árbol no tiene .kuruf-cross-patched; ejecuta antes --apply"

    local depot_tools="${WORK_DIR}/depot_tools"
    [ -d "${depot_tools}/.git" ] || die "no existe ${depot_tools}; ejecuta antes --fetch"
    export PATH="${depot_tools}:${PATH}"
    export PYTHONDONTWRITEBYTECODE=1

    TOOLCHAIN_HASH_FROM_TREE="$(read_toolchain_hash_from_tree "$src" || true)"
    resolve_toolchain

    local out_dir="${src}/out/cross-win"
    mkdir -p "$out_dir"
    # args.gn = base de Kürüf (chromium/args.gn) + overrides de compilación cruzada.
    # Con --no-lto se filtra `use_thin_lto = true` de la base antes de añadir
    # `use_thin_lto = false`: GN rechaza asignaciones duplicadas en args.gn.
    {
        if [ "$NO_LTO" -eq 1 ]; then
            grep -v '^[[:space:]]*use_thin_lto[[:space:]]*=' "$ARGS_GN_SRC" || true
        else
            cat "$ARGS_GN_SRC"
        fi
        printf '\n# --- Kürüf: overrides de compilación cruzada Linux -> Windows x64 ---\n'
        printf 'target_os = "win"\n'
        printf 'target_cpu = "x64"\n'
        if [ "$NO_LTO" -eq 1 ]; then
            printf '# --no-lto: enlazado más rápido y con menos RAM (binario algo más grande)\n'
            printf 'use_thin_lto = false\n'
        fi
    } > "${out_dir}/args.gn"
    ok "args.gn generado en ${out_dir}/args.gn (args.gn + target_os=\"win\" + target_cpu=\"x64\"$([ "$NO_LTO" -eq 1 ] && printf ' + use_thin_lto=false'))"

    # Marca de Kuruf en el arbol: args.gn usa branding_path_component/product/
    # file, que esperan chrome/app/theme/kuruf/ (BRANDING + recursos). Se aplica
    # tras --apply (parches + dominios) y antes de `gn gen`.
    local branding_py
    branding_py="$(find_python || true)"
    [ -n "$branding_py" ] || die "se requiere Python 3.8+ para ejecutar scripts/apply-branding.py"
    [ -f "$APPLY_BRANDING" ] || die "falta ${APPLY_BRANDING}; es necesario para aplicar la marca antes de gn gen"
    info "aplicando marca de Kuruf en el árbol (apply-branding.py --src ${src})"
    run "$branding_py" "$APPLY_BRANDING" --src "$src"

    local gen_args=(gen out/cross-win)
    if [ "$FAIL_ON_UNUSED_ARGS" -eq 1 ]; then
        gen_args+=(--fail-on-unused-args)
    fi
    info "gn gen out/cross-win"
    ( cd "$src" && run gn "${gen_args[@]}" )

    local ninja_cmd="autoninja"
    if ! command -v autoninja >/dev/null 2>&1; then
        warn "autoninja no está en PATH; se usa ninja"
        ninja_cmd="ninja"
    fi
    info "${ninja_cmd} -C out/cross-win ${TARGETS[*]} (en 16 vCPU suele tardar ~2-4 h; ver docs/CROSS_WIN.md)"
    ( cd "$src" && run "$ninja_cmd" -C out/cross-win "${TARGETS[@]}" )

    ok "build cruzado completado"
    local t
    for t in "${TARGETS[@]}"; do
        case "$t" in
            mini_installer)
                info "resultado de ${t}: ${out_dir}/mini_installer.exe (cópialo a un Windows y ejecútalo para instalar Kürüf)"
                info "otros binarios del paquete: ${out_dir}/chrome.exe y ${out_dir}/chrome.dll (para probar suelto necesitas el paquete completo; usa mini_installer)"
                ;;
            chrome)
                info "resultado de ${t}: ${out_dir}/chrome.exe (necesita chrome.dll y los recursos de ${out_dir} para arrancar; para distribuir usa mini_installer)"
                ;;
            chrome_dll)
                info "resultado de ${t}: ${out_dir}/chrome.dll"
                ;;
            *)
                info "resultado de ${t}: artefacto en ${out_dir}/ (consulta la ruta que imprimió ninja para ${t})"
                ;;
        esac
    done
    info "Recuerda: Crashpad no reporta crashes en builds cruzados (limitación oficial de docs/win_cross.md) y NaCl queda deshabilitado."
    info "Prueba el .exe en un Windows (o Wine) antes de publicarlo."
}

# ---------------------------------------------------------------------------
# Parseo de argumentos
# ---------------------------------------------------------------------------
while [ "$#" -gt 0 ]; do
    case "$1" in
        --work-dir)
            [ "$#" -ge 2 ] || die "--work-dir requiere un valor"
            WORK_DIR="$2"; shift 2 ;;
        --work-dir=*) WORK_DIR="${1#*=}"; shift ;;
        --toolchain-dir)
            [ "$#" -ge 2 ] || die "--toolchain-dir requiere un valor"
            TOOLCHAIN_DIR="$2"; shift 2 ;;
        --toolchain-dir=*) TOOLCHAIN_DIR="${1#*=}"; shift ;;
        --toolchain-hash)
            [ "$#" -ge 2 ] || die "--toolchain-hash requiere un valor"
            TOOLCHAIN_HASH="$2"; shift 2 ;;
        --toolchain-hash=*) TOOLCHAIN_HASH="${1#*=}"; shift ;;
        --with-win-patches)
            if [ "$WIN_PATCHES_MODE" = "none" ]; then
                die "--with-win-patches y --no-win-patches son excluyentes"
            fi
            WIN_PATCHES_MODE="all"; shift ;;
        --no-win-patches)
            if [ "$WIN_PATCHES_MODE" = "all" ]; then
                die "--with-win-patches y --no-win-patches son excluyentes"
            fi
            WIN_PATCHES_MODE="none"; shift ;;
        --no-lto) NO_LTO=1; shift ;;
        --fetch) DO_FETCH=1; shift ;;
        --apply) DO_APPLY=1; shift ;;
        --build) DO_BUILD=1; shift ;;
        --all) DO_FETCH=1; DO_APPLY=1; DO_BUILD=1; shift ;;
        --check) DO_CHECK=1; shift ;;
        --fail-on-unused-args) FAIL_ON_UNUSED_ARGS=1; shift ;;
        --target)
            [ "$#" -ge 2 ] || die "--target requiere un valor"
            IFS=', ' read -r -a _tg <<< "$2"
            TARGETS+=("${_tg[@]}"); shift 2 ;;
        --target=*)
            IFS=', ' read -r -a _tg <<< "${1#*=}"
            TARGETS+=("${_tg[@]}"); shift ;;
        -h|--help) usage ;;
        *) die "opción desconocida: $1 (usa --help)" ;;
    esac
done

[ "${#TARGETS[@]}" -gt 0 ] || TARGETS=(mini_installer)
if [ -z "$TOOLCHAIN_DIR" ]; then TOOLCHAIN_DIR="${WORK_DIR}/win_toolchain"; fi

if [ "$DO_FETCH" -eq 0 ] && [ "$DO_APPLY" -eq 0 ] && [ "$DO_BUILD" -eq 0 ] && [ "$DO_CHECK" -eq 0 ]; then
    usage
fi

if [ "$DO_CHECK" -eq 1 ]; then
    check_requirements
    ok "check completado: listo para --fetch/--apply/--build"
    exit 0
fi

if [ "$DO_FETCH" -eq 1 ]; then fetch_step; fi
if [ "$DO_APPLY" -eq 1 ]; then apply_step; fi
if [ "$DO_BUILD" -eq 1 ]; then build_step; fi

printf '\nHecho. Gracias por construir Kürüf — el viento no deja rastro.\n'
