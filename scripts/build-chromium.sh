#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Orquestador de build del fork de Chromium de Kuruf en Linux.
#
# Sigue el flujo documentado de ungoogled-chromium (docs/building.md) para
# Chromium 159.0.8154.112 + ungoogled-chromium 159.0.8154.112-1:
#
#   1. --fetch : clona depot_tools, ejecuta `fetch --nohooks chromium`,
#                hace checkout del tag 159.0.8154.112 y `gclient sync`
#                (con hooks: descarga clang, sysroot, etc.).
#   2. --apply : verifica el vendor (SHA-256 + series), ejecuta
#                utils/prune_binaries.py, utils/patches.py apply y
#                utils/domain_substitution.py apply sobre el arbol.
#   3. --build : aplica la marca de Kuruf al arbol con
#                scripts/apply-branding.py --src <src> (copia/genera
#                chrome/app/theme/kuruf/), copia chromium/args.gn +
#                chromium/args.linux.gn a <src>/out/kuruf/args.gn, prepara el
#                overlay de marca en <workdir>/kuruf-overlay, ejecuta
#                `gn gen out/kuruf` y `autoninja -C out/kuruf <targets>`.
#
# NO se ha ejecutado de principio a fin en el entorno de desarrollo de Kuruf
# (no hay arbol de Chromium ni ~100 GB libres para un build real). La sintaxis
# se ha validado con `bash -n`; ver swarm/reports/agente-d-chromium.md.
#
# Uso:
#   scripts/build-chromium.sh [--work-dir DIR] (--fetch | --apply | --build | --all)
#                             [--target TARGET] [--fail-on-unused-args] [--check]
#
# Ejemplos:
#   scripts/build-chromium.sh --check
#   scripts/build-chromium.sh --work-dir "$HOME/kuruf-build" --all
#   scripts/build-chromium.sh --work-dir "$HOME/kuruf-build" --build --target chrome
#
# Nota: macOS NO esta soportado en esta ola (el script sale con error en Darwin).

set -euo pipefail

CHROMIUM_VERSION="159.0.8154.112"
UPSTREAM_TAG="159.0.8154.112-1"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
VENDOR_DIR="${REPO_ROOT}/chromium/upstream/ungoogled-chromium"
ARGS_GN_SRC="${REPO_ROOT}/chromium/args.gn"
ARGS_LINUX_GN_SRC="${REPO_ROOT}/chromium/args.linux.gn"
OVERLAY_SRC="${REPO_ROOT}/chromium/overlay"
CHECK_VENDOR="${REPO_ROOT}/scripts/check-chromium-vendor.py"
APPLY_BRANDING="${REPO_ROOT}/scripts/apply-branding.py"

WORK_DIR="${HOME}/kuruf-chromium-build"
DO_FETCH=0
DO_APPLY=0
DO_BUILD=0
DO_CHECK=0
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
    # run CMD [ARGS...]  (en el directorio actual)
    info "ejecutando: $*"
    if ! "$@"; then
        die "fallo el comando: $*"
    fi
}

usage() {
    sed -n '2,35p' "$0" | sed 's/^# \{0,1\}//'
}

# ---------------------------------------------------------------------------
# Utilidades
# ---------------------------------------------------------------------------
find_python() {
    local cand
    for cand in python3 python; do
        if command -v "${cand}" >/dev/null 2>&1; then
            if "${cand}" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)' >/dev/null 2>&1; then
                echo "${cand}"
                return 0
            fi
        fi
    done
    return 1
}

find_patch() {
    local cand
    if [ -n "${PATCH_BIN:-}" ] && [ -x "${PATCH_BIN}" ]; then
        echo "${PATCH_BIN}"
        return 0
    fi
    cand="$(command -v patch 2>/dev/null || true)"
    if [ -n "${cand}" ] && [ -x "${cand}" ]; then
        echo "${cand}"
        return 0
    fi
    return 1
}

chromium_version_in_tree() {
    local src="$1" f="${1}/chrome/VERSION"
    [ -f "${f}" ] || return 1
    # shellcheck disable=SC1090
    ( set -a; . "${f}" >/dev/null 2>&1; set +a; echo "${MAJOR}.${MINOR}.${BUILD}.${PATCH}" )
}

assert_chromium_version() {
    local src="$1" actual
    actual="$(chromium_version_in_tree "${src}" || true)"
    if [ -z "${actual}" ]; then
        die "no se encuentra ${src}/chrome/VERSION; ejecuta antes --fetch"
    fi
    if [ "${actual}" != "${CHROMIUM_VERSION}" ]; then
        die "el arbol esta en Chromium ${actual}, se esperaba ${CHROMIUM_VERSION}; vuelve a ejecutar --fetch para fijar el tag"
    fi
    ok "version de Chromium en el arbol: ${actual}"
}

# ---------------------------------------------------------------------------
# Comprobacion de requisitos
# ---------------------------------------------------------------------------
check_requirements() {
    step "Comprobando requisitos (Linux)"
    local uname_s
    uname_s="$(uname -s)"
    if [ "${uname_s}" = "Darwin" ]; then
        die "macOS no esta soportado por Kuruf en esta ola (ver docs/CHROMIUM_FORK.md). Usa Linux o Windows."
    fi
    case "${uname_s}" in
        MINGW*|MSYS*|CYGWIN*) die "este script es para Linux; en Windows usa scripts/build-chromium.ps1" ;;
    esac
    if [ "${uname_s}" != "Linux" ]; then
        warn "sistema '${uname_s}' no probado; el flujo soportado es Linux x64"
    fi

    command -v git >/dev/null 2>&1 || die "falta git"
    ok "git: $(command -v git) ($(git --version))"

    local py
    py="$(find_python || true)"
    if [ -z "${py}" ]; then
        die "falta Python 3.8+ (python3). Las utilidades de ungoogled son Python 3."
    fi
    ok "Python: $(command -v "${py}") ($("${py}" --version 2>&1))"

    local patch_bin
    patch_bin="$(find_patch || true)"
    if [ -n "${patch_bin}" ]; then
        ok "GNU patch: ${patch_bin} ($("${patch_bin}" --version 2>&1 | head -n 1))"
    else
        warn "no se encuentra GNU patch (necesario para --apply). En Debian/Ubuntu: sudo apt install patch"
    fi

    command -v curl >/dev/null 2>&1 || warn "no se encuentra curl (depot_tools lo necesita para descargar herramientas)"
    command -v xz >/dev/null 2>&1 || warn "no se encuentra xz-utils (util para desempaquetar descargas de Chromium)"
    command -v clang >/dev/null 2>&1 || info "clang no esta en PATH: depot_tools/gclient sync descarga el clang de Chromium; no hace falta clang del sistema"

    if [ -d "${WORK_DIR}/depot_tools" ]; then
        ok "depot_tools ya clonado en ${WORK_DIR}/depot_tools"
    else
        info "depot_tools se clonara en ${WORK_DIR}/depot_tools al ejecutar --fetch"
    fi

    # RAM
    if [ -r /proc/meminfo ]; then
        local mem_kb mem_gb
        mem_kb="$(awk '/^MemTotal:/ {print $2}' /proc/meminfo)"
        mem_gb="$(awk -v kb="${mem_kb}" 'BEGIN { printf "%.1f", kb/1048576 }')"
        if awk -v g="${mem_gb}" 'BEGIN { exit !(g < 8) }'; then
            warn "RAM total: ${mem_gb} GB; se recomiendan 8-16 GB o mas para enlazar Chromium con ThinLTO"
        else
            ok "RAM total: ${mem_gb} GB"
        fi
    fi

    # Disco (se comprueba el ancestro existente mas cercano)
    local probe="${WORK_DIR}"
    while [ ! -d "${probe}" ] && [ "${probe}" != "/" ]; do
        probe="$(dirname "${probe}")"
    done
    if [ -d "${probe}" ]; then
        local avail_kb avail_gb
        avail_kb="$(df -Pk "${probe}" | awk 'NR==2 {print $4}')"
        avail_gb="$(awk -v kb="${avail_kb}" 'BEGIN { printf "%.1f", kb/1048576 }')"
        if awk -v g="${avail_gb}" 'BEGIN { exit !(g < 100) }'; then
            warn "espacio libre en ${probe}: ${avail_gb} GB; el checkout + build de Chromium necesita ~100 GB o mas"
        else
            ok "espacio libre en ${probe}: ${avail_gb} GB"
        fi
    fi

    [ -f "${ARGS_GN_SRC}" ] || die "falta ${ARGS_GN_SRC}"
    [ -f "${ARGS_LINUX_GN_SRC}" ] || die "falta ${ARGS_LINUX_GN_SRC}"
    [ -d "${OVERLAY_SRC}" ] || die "falta ${OVERLAY_SRC}"
    [ -d "${VENDOR_DIR}" ] || die "falta ${VENDOR_DIR}"
    ok "chromium/args.gn, chromium/args.linux.gn, chromium/overlay y vendor de ungoogled presentes"

    if [ -d "${WORK_DIR}/chromium/src/.git" ]; then
        local ver
        ver="$(chromium_version_in_tree "${WORK_DIR}/chromium/src" || true)"
        info "arbol Chromium presente en ${WORK_DIR}/chromium/src (version ${ver:-desconocida})"
        if [ -f "${WORK_DIR}/chromium/src/.kuruf-patched" ]; then
            ok "el arbol tiene el marcador .kuruf-patched (parches y domainsub aplicados)"
        else
            info "el arbol aun no tiene .kuruf-patched (ejecuta --apply)"
        fi
    else
        info "aun no hay fuentes en ${WORK_DIR}/chromium/src (ejecuta --fetch)"
    fi

    info "dependencias de compilacion Linux: consulta docs/CHROMIUM_FORK.md (build-essential, pkg-config, libgtk-3-dev, libnss3-dev, libasound2-dev, etc.)"
}

# ---------------------------------------------------------------------------
# Paso 1: fetch
# ---------------------------------------------------------------------------
fetch_step() {
    step "1/3 Obtener Chromium ${CHROMIUM_VERSION} con depot_tools"
    mkdir -p "${WORK_DIR}"

    local depot_tools="${WORK_DIR}/depot_tools"
    if [ ! -d "${depot_tools}/.git" ]; then
        info "clonando depot_tools (puede tardar unos minutos)"
        run git clone https://chromium.googlesource.com/chromium/tools/depot_tools.git "${depot_tools}"
    else
        info "depot_tools ya existe en ${depot_tools} (no se actualiza automaticamente)"
    fi

    export PATH="${depot_tools}:${PATH}"
    export PYTHONDONTWRITEBYTECODE=1

    local src="${WORK_DIR}/chromium/src"
    if [ ! -d "${src}/.git" ]; then
        info "ejecutando fetch --nohooks chromium (descarga grande: decenas de GB)"
        ( cd "${WORK_DIR}" && run fetch --nohooks chromium )
    else
        info "fuente ya presente en ${src}"
    fi

    info "fijando tag ${CHROMIUM_VERSION}"
    run git -C "${src}" fetch origin tag "${CHROMIUM_VERSION}"
    run git -C "${src}" checkout -f "refs/tags/${CHROMIUM_VERSION}"
    info "gclient sync -D --with_branch_heads --with_tags (sincroniza DEPS y ejecuta hooks)"
    ( cd "${src}" && run gclient sync -D --with_branch_heads --with_tags )

    assert_chromium_version "${src}"
    ok "fuentes de Chromium 159.0.8154.112 listas"
}

# ---------------------------------------------------------------------------
# Paso 2: apply
# ---------------------------------------------------------------------------
apply_step() {
    step "2/3 Podar binarios, aplicar parches de ungoogled y sustituir dominios"
    local src="${WORK_DIR}/chromium/src"
    [ -f "${src}/chrome/VERSION" ] || die "no existe el arbol de Chromium en ${src}; ejecuta antes --fetch"
    assert_chromium_version "${src}"

    local py
    py="$(find_python || true)"
    [ -n "${py}" ] || die "se requiere Python 3.8+ para las utilidades de ungoogled"

    info "verificando el vendor (SHA-256 + series) antes de tocar el arbol"
    run "${py}" "${CHECK_VENDOR}"

    local marker="${src}/.kuruf-patched"
    if [ -f "${marker}" ]; then
        ok "el arbol ya tiene .kuruf-patched; se omite --apply (usa un WorkDir limpio para reaplicar)"
        return 0
    fi

    local cache="${WORK_DIR}/domsubcache.tar.gz"
    if [ -e "${cache}" ]; then
        die "existe ${cache} pero no el marcador .kuruf-patched: el arbol puede estar a medio aplicar. Usa un WorkDir limpio (o revierte con utils/domain_substitution.py revert)"
    fi

    local patch_bin
    patch_bin="$(find_patch || true)"
    [ -n "${patch_bin}" ] || die "no se encuentra GNU patch. En Debian/Ubuntu: sudo apt install patch (o define PATCH_BIN)"
    export PATCH_BIN="${patch_bin}"
    ok "GNU patch: ${patch_bin}"

    local vendor_rel="chromium/upstream/ungoogled-chromium"
    local utils_dir="${REPO_ROOT}/${vendor_rel}/utils"

    info "prune_binaries.py (elimina binarios precompilados del arbol)"
    run "${py}" "${utils_dir}/prune_binaries.py" --keep-contingent-paths "${src}" "${REPO_ROOT}/${vendor_rel}/pruning.list"

    info "patches.py apply (107 parches de ungoogled-chromium ${UPSTREAM_TAG})"
    run "${py}" "${utils_dir}/patches.py" apply "${src}" "${REPO_ROOT}/${vendor_rel}/patches"

    info "domain_substitution.py apply"
    run "${py}" "${utils_dir}/domain_substitution.py" apply \
        -r "${REPO_ROOT}/${vendor_rel}/domain_regex.list" \
        -f "${REPO_ROOT}/${vendor_rel}/domain_substitution.list" \
        -c "${cache}" \
        "${src}"

    printf 'ungoogled-chromium %s applied %s\n' "${UPSTREAM_TAG}" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "${marker}"
    ok "parches y sustitucion de dominios aplicados"
}

# ---------------------------------------------------------------------------
# Paso 3: build
# ---------------------------------------------------------------------------
build_step() {
    step "3/3 args.gn + overlay + gn gen + autoninja (${TARGETS[*]})"
    local src="${WORK_DIR}/chromium/src"
    [ -f "${src}/chrome/VERSION" ] || die "no existe el arbol de Chromium en ${src}; ejecuta antes --fetch y --apply"
    assert_chromium_version "${src}"
    [ -f "${src}/.kuruf-patched" ] || die "el arbol no tiene .kuruf-patched; ejecuta antes --apply"

    local depot_tools="${WORK_DIR}/depot_tools"
    [ -d "${depot_tools}/.git" ] || die "no existe ${depot_tools}; ejecuta antes --fetch"
    export PATH="${depot_tools}:${PATH}"

    local out_dir="${src}/out/kuruf"
    mkdir -p "${out_dir}"
    # args.gn = base de Kuruf + argumentos especificos de Linux (use_qt5/use_qt6 = false).
    cat "${ARGS_GN_SRC}" "${ARGS_LINUX_GN_SRC}" > "${out_dir}/args.gn"
    ok "args.gn generado en ${out_dir}/args.gn (args.gn + args.linux.gn)"

    # Overlay de marca para empaquetado (no sobrescribe fuentes de Chromium).
    local stage="${WORK_DIR}/kuruf-overlay"
    rm -rf "${stage}"
    cp -a "${OVERLAY_SRC}" "${stage}"
    cp "${ARGS_GN_SRC}" "${stage}/args.gn"
    cp "${out_dir}/args.gn" "${stage}/args.gn.linux-final"
    ok "overlay de marca copiado a ${stage}"

    # Marca de Kuruf en el arbol: args.gn usa branding_path_component/product/
    # file, que esperan chrome/app/theme/kuruf/ (BRANDING + recursos). Se aplica
    # tras los parches/sustitucion de dominios (--apply) y antes de `gn gen`.
    [ -f "${APPLY_BRANDING}" ] || die "falta ${APPLY_BRANDING}; es necesario para aplicar la marca antes de gn gen"
    local branding_py
    branding_py="$(find_python || true)"
    [ -n "${branding_py}" ] || die "se requiere Python 3.8+ para ejecutar scripts/apply-branding.py"
    info "aplicando marca de Kuruf en el arbol (apply-branding.py --src ${src})"
    run "${branding_py}" "${APPLY_BRANDING}" --src "${src}"

    local gen_args=(gen out/kuruf)
    if [ "${FAIL_ON_UNUSED_ARGS}" -eq 1 ]; then
        gen_args+=(--fail-on-unused-args)
    fi
    info "gn gen out/kuruf"
    ( cd "${src}" && run gn "${gen_args[@]}" )

    local ninja_cmd="autoninja"
    if ! command -v autoninja >/dev/null 2>&1; then
        warn "autoninja no esta en PATH; se usa ninja"
        ninja_cmd="ninja"
    fi
    info "${ninja_cmd} -C out/kuruf ${TARGETS[*]} (puede tardar horas; usa NINJA_JOBS o -j N si falta RAM)"
    ( cd "${src}" && run "${ninja_cmd}" -C out/kuruf "${TARGETS[@]}" )

    ok "build completado"
    info "binario esperado (Linux): ${out_dir}/chrome"
    info "overlay para empaquetar en: ${stage}"
    info "Siguiente: instalar policies/policies.json en /etc/chromium/policies/managed/ y lanzar el binario con el proxy 127.0.0.1:8787."
}

# ---------------------------------------------------------------------------
# Parseo de argumentos
# ---------------------------------------------------------------------------
while [ "$#" -gt 0 ]; do
    case "$1" in
        --work-dir)
            [ "$#" -ge 2 ] || die "--work-dir requiere un valor"
            WORK_DIR="$2"; shift 2 ;;
        --work-dir=*)
            WORK_DIR="${1#*=}"; shift ;;
        --fetch) DO_FETCH=1; shift ;;
        --apply) DO_APPLY=1; shift ;;
        --build) DO_BUILD=1; shift ;;
        --all) DO_FETCH=1; DO_APPLY=1; DO_BUILD=1; shift ;;
        --check) DO_CHECK=1; shift ;;
        --fail-on-unused-args) FAIL_ON_UNUSED_ARGS=1; shift ;;
        --target)
            [ "$#" -ge 2 ] || die "--target requiere un valor"
            # admite varios objetivos separados por espacios o comas: --target "chrome chromedriver"
            IFS=', ' read -r -a _new_targets <<< "$2"
            TARGETS+=("${_new_targets[@]}"); shift 2 ;;
        --target=*)
            IFS=', ' read -r -a _new_targets <<< "${1#*=}"
            TARGETS+=("${_new_targets[@]}"); shift ;;
        -h|--help)
            usage; exit 0 ;;
        *)
            die "opcion desconocida: $1 (usa --help)" ;;
    esac
done

if [ "${#TARGETS[@]}" -eq 0 ]; then
    TARGETS=(chrome)
fi

if [ "${DO_FETCH}" -eq 0 ] && [ "${DO_APPLY}" -eq 0 ] && [ "${DO_BUILD}" -eq 0 ] && [ "${DO_CHECK}" -eq 0 ]; then
    usage
    printf '\nERROR: indica al menos un paso (--fetch, --apply, --build, --all o --check).\n' >&2
    exit 2
fi

# Normaliza rutas relativas de WORK_DIR antes de usarlo.
if [ -z "${WORK_DIR}" ]; then
    die "WorkDir vacio"
fi

if [ "${DO_CHECK}" -eq 1 ] || [ "${DO_FETCH}" -eq 1 ] || [ "${DO_APPLY}" -eq 1 ] || [ "${DO_BUILD}" -eq 1 ]; then
    check_requirements
fi

if [ "${DO_CHECK}" -eq 1 ] && [ "${DO_FETCH}" -eq 0 ] && [ "${DO_APPLY}" -eq 0 ] && [ "${DO_BUILD}" -eq 0 ]; then
    printf '\nComprobacion de requisitos finalizada (no se ha modificado nada).\n'
    exit 0
fi

DONE=()
if [ "${DO_FETCH}" -eq 1 ]; then fetch_step; DONE+=(fetch); fi
if [ "${DO_APPLY}" -eq 1 ]; then apply_step; DONE+=(apply); fi
if [ "${DO_BUILD}" -eq 1 ]; then build_step; DONE+=(build); fi

printf '\nHecho: pasos ejecutados -> %s\n' "${DONE[*]}"
