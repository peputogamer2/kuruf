# Compilación cruzada Linux → Windows (Kürüf / Chromium 159)

Esta guía explica cómo compilar Kürüf para **Windows x64** en una **VM Linux** usando
el flujo oficial de Chromium (`docs/win_cross.md`, «Cross-compiling Chrome/win»), sin
necesidad de una máquina Windows para compilar. Solo se usa un PC Windows **una vez**
para empaquetar el toolchain (MSVC + Windows SDK).

> **Estado**: scripts preparados y verificados offline (sintaxis + vendors). **No se ha
> ejecutado un build cruzado completo** en el entorno de desarrollo (no hay Linux ni
> VS 2026 allí). Ver «Riesgos» al final.

## 1. ¿Sigue siendo experimental en 2026?

No en el sentido de «a ver si funciona». La documentación oficial de Chromium
(`docs/win_cross.md`, rama `main`) describe la compilación cruzada como un flujo
soportado:

- «Es posible compilar la mayor parte del código en un host Linux o Mac apuntando a
  Windows (…) **Todos los demás targets compilan bien (incluidos `chrome`,
  `browser_tests`, …)**».
- El propio CI de Chromium tiene el builder **`linux-win-cross-rel`** (release x64
  cruzado + tests).
- **Limitaciones oficiales** (las únicas):
  - Los tests `js2gtest` se omiten (los WebUI tests nuevos sí se incluyen).
  - Los `.asm` están stubbeados: **Crashpad no puede reportar crashes** y **NaCl queda
    deshabilitado** (no se puede activar en builds cruzados).
  - En hosts Mac no hay builds de 32 bits.
- Para desarrolladores **fuera de Google**, el único paso que requiere Windows es
  **empaquetar el SDK/MSVC** (`depot_tools/win_toolchain/package_from_installed.py`,
  porque Google no puede redistribuir el SDK). Después, el build es Linux puro.

## 2. Datos actualizados para Chromium 159.0.8154.112

Verificados en el código del tag `refs/tags/159.0.8154.112`:

| Dato | Valor (Chromium 159) | Dónde |
|---|---|---|
| Visual Studio | **Visual Studio 2026 (>= 18.0)** obligatorio | `docs/windows_build_instructions.md` |
| Windows SDK | **10.0.28000.2270** (carpeta `10.0.28000.0`) | `docs/windows_build_instructions.md` / `build/vs_toolchain.py` (`SDK_VERSION`) |
| SDK Debugging Tools | 10.0.26100.3323 o superior (recomendado) | `docs/windows_build_instructions.md` |
| `TOOLCHAIN_HASH` | **`3bfcb536c8`** | `build/vs_toolchain.py` |
| Variable de entorno | `GYP_MSVS_HASH_3bfcb536c8=<hash del zip>` | `vs_toolchain.py` |
| `DEPOT_TOOLS_WIN_TOOLCHAIN_BASE_URL` | carpeta que contiene `<hash>.zip` | `docs/win_cross.md` |
| `package_from_installed.py` | `python package_from_installed.py 2026 -w 10.0.28000.0 [--noarm]` | `depot_tools/win_toolchain/` |
| GN cruzado | `target_os = "win"` + `target_cpu = "x64"` | `docs/win_cross.md` |
| Target recomendado | `mini_installer` (`mini_installer.exe`) | `docs/win_cross.md` |

Componentes de Visual Studio 2026 que espera el empaquetador oficial:
«Desarrollo para escritorio con C++» (`Microsoft.VisualStudio.Workload.NativeDesktop`),
MFC/ATL (`Microsoft.VisualStudio.Component.VC.ATLMFC`), y opcionalmente los componentes
ARM64 (`Microsoft.VisualStudio.Component.VC.Tools.ARM64` + MFC ARM64). Si no se
instalan los de ARM64, el script oficial se ejecuta con `--noarm` (lo que hace Kürüf
por defecto).

## 3. Procedimiento

### Paso A — Una vez, en el PC Windows

1. Instala **Visual Studio 2026** (Community/Professional/Enterprise o Build Tools)
   con la carga **«Desarrollo para escritorio con C++»** + **Windows 11 SDK
   10.0.28000.2270**. Reinicia si hace falta.
2. Desde el repo de Kürüf:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package-win-toolchain.ps1 -CheckOnly
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package-win-toolchain.ps1
   ```
   El script clona `depot_tools` si hace falta, ejecuta
   `package_from_installed.py 2026 -w 10.0.28000.0 --noarm` y deja
   `<hash>.zip` (≈1–1,5 GB) en `%USERPROFILE%\kuruf-win-toolchain\`. **No renombres el
   zip**: su nombre `<hash>.zip` es el valor que espera gclient.

### Paso B — Subir el toolchain a la VM Linux

```bash
scp <hash>.zip root@IP_DE_LA_VM:/root/win_toolchain/
```

La VM Linux debe tener **Ubuntu 24.04 x86_64**, 16+ vCPU (recomendado 32), 64 GB RAM
(32 GB puede servir con `--no-lto`), y **200–300 GB** de disco libre.

### Paso C — Compilar en la VM Linux

```bash
sudo apt-get update
sudo apt-get install -y git python3 python3-pip curl patch xz-utils lsb-release file libfuse2t64
git clone https://github.com/peputogamer2/kuruf.git
cd kuruf
./scripts/build-chromium-cross-win.sh --check \
  --work-dir "$HOME/kuruf-cross-win" --toolchain-dir "$HOME/win_toolchain"
./scripts/build-chromium-cross-win.sh --work-dir "$HOME/kuruf-cross-win" \
  --toolchain-dir "$HOME/win_toolchain" --all
```

(Se puede ejecutar por fases: `--fetch`, `--apply`, `--build`. Opciones útiles:
`--no-lto` para enlazar más rápido y con menos RAM (filtra `use_thin_lto = true`
de la base antes de añadir `use_thin_lto = false`, sin asignación duplicada);
por defecto `--apply` aplica la pila principal y el subconjunto seguro de parches
de Windows (19/25); `--no-win-patches` omite todos los parches de Windows;
`--with-win-patches` aplica los 25 parches de Windows —experimental en cruzado—;
`--target chrome` u otros objetivos de ninja.)

Qué hace el script:

1. **`--fetch`**: clona `depot_tools`, `fetch --nohooks chromium`, fija el tag
   `159.0.8154.112`, lee `TOOLCHAIN_HASH` real de `build/vs_toolchain.py`, exporta
   `DEPOT_TOOLS_WIN_TOOLCHAIN_BASE_URL` y `GYP_MSVS_HASH_<hash>=<hash del zip>`, añade
   `target_os = ['win']` a `.gclient` y ejecuta
   `gclient sync -D --with_branch_heads --with_tags` (hooks incluidos: descarga
   dependencias de Windows y el toolchain desde el zip).
2. **`--apply`**: verifica los vendors (SHA-256 + series de ungoogled-chromium y
   ungoogled-chromium-windows), ejecuta `prune_binaries.py --keep-contingent-paths`, aplica la pila
   principal de ungoogled-chromium (`159.0.8154.112-1`, 107 parches) con
   `patches.py`, aplica después los parches de `ungoogled-chromium-windows`
   (`159.0.8154.112-1.1`) según el modo (por defecto el subconjunto seguro para
   host Linux, 19/25; `--no-win-patches` ninguno; `--with-win-patches` los 25,
   experimental) y termina con `domain_substitution.py apply`.
3. **`--build`**: copia `chromium/args.gn` + `target_os = "win"` + `target_cpu = "x64"`
   a `out/cross-win/args.gn` (con `--no-lto`, sin duplicar `use_thin_lto`),
   ejecuta `scripts/apply-branding.py --src <src>` (copia/genera
   `chrome/app/theme/kuruf/` para los args `branding_path_*`), `gn gen
   out/cross-win` y `autoninja -C out/cross-win mini_installer` (u objetivo de
   `--target`).

### Paso D — Probar el resultado

```bash
scp root@IP_DE_LA_VM:~/kuruf-cross-win/chromium/src/out/cross-win/mini_installer.exe .
```

Copia `mini_installer.exe` a un Windows y ejecútalo (instala el Kürüf compilado).
Prueba que arranca, que carga páginas y que no hay procesos/llamadas de fondo
(ver `docs/CHROMIUM_FORK.md`, sección de verificación). Después **destruye la VM**.

## 4. Parches de Windows: qué se aplica y qué no

| Pila | Vendor | ¿Se aplica por defecto? |
|---|---|---|
| ungoogled-chromium `159.0.8154.112-1` (107 parches: sin Safe Browsing, sin servicios Google, sin telemetría, `block-requests`, etc.) | `chromium/upstream/ungoogled-chromium/` | ✅ Sí |
| ungoogled-chromium-windows `159.0.8154.112-1.1` (25 parches: RLZ, registro de eventos, machine-id, cifrado, fixes de compilación con Rust/GN/RC/TypeScript/clang…) | `chromium/upstream/ungoogled-chromium-windows/` | ✅ Por defecto el subconjunto seguro para host Linux (19/25). `--no-win-patches`: ninguno. `--with-win-patches`: los 25 (experimental) |

Por qué hay parches de Windows excluidos por defecto en cruzado: la serie de
ungoogled-chromium-windows está pensada para su `build.py` nativo en Windows, que
descarga herramientas de **host Windows** (`downloads.ini`: LLVM 23.1.0 win64, Rust
nightly win64, Node, Go, bison, gperf, ninja, git…). En un host Linux esas herramientas
no corren; Chromium ya trae su propio flujo de herramientas para `target_os="win"`
desde Linux (clang, Rust, etc. vía hooks/DEPS). La lista explícita
`EXCLUDED_HOST_WINDOWS_PATCHES` del script deja fuera 6 parches que dependen del host
Windows o de `downloads.ini`:

- `windows-fix-building-gn.patch`: bootstrap de GN en host Windows (`gn.exe`, MSVC);
  en Linux se usa el `gn` de depot_tools.
- `windows-disable-rcpy.patch`: `tool_wrapper.py` invoca `rc.exe` de MSVC y lanza
  `RuntimeError` si `sys.platform != "win32"`.
- `windows-compile-mini-installer.patch`: `create_installer_archive.py` hace
  `import winreg` (solo Windows) para localizar `7zFM.exe`.
- `windows-fix-building-with-rust.patch`: asume el toolchain de `downloads.ini`
  (`rust-toolchain`, LLVM en `third_party/llvm-build`, crates `windows-*`
  re-vendorizados).
- `windows-fix-python.patch`: cambia `.gn` `script_executable` a `python3` del PATH
  (workaround de host Windows).
- `windows-fix-typescript-lib-dom.patch`: parchea
  `third_party/typescript/windows-amd64` (herramienta de host Windows).

Los otros 19 parches (por ejemplo `windows-disable-rlz.patch`,
`windows-disable-event-log.patch`, `windows-disable-machine-id.patch`,
`windows-disable-encryption.patch`, `windows-fix-command-ids.patch`,
`windows-fix-building-without-safebrowsing.patch`, `windows-disable-clang-version-check.patch`…)
se aplican siempre por defecto, tras la pila principal y antes de la sustitución de
dominios. `--no-win-patches` los salta todos; `--with-win-patches` aplica los 25
(experimental: los 6 excluidos pueden fallar en host Linux). En el build nativo
(`scripts/build-chromium.ps1`) se aplican los 25 por defecto (`-WithoutWinPatches`
los omite).

**Flujo nativo de Kürüf (en Windows)**: `scripts/build-chromium.ps1` aplica la pila
principal + los 25 parches de Windows + `scripts/apply-branding.py` y compila con
`chromium/args.gn` (sin PGO de Google), por lo que no es idéntico a
`flags.windows.gn` de ungoogled-chromium-windows (que usa `chrome_pgo_phase=2` con
LLVM 23.1.0). El `build.py` del repo `ungoogled-software/ungoogled-chromium-windows`
(tag `159.0.8154.112-1.1`) queda como referencia.

## 5. Coste y máquinas recomendadas (Linux, para el build cruzado)

| Proveedor | Máquina | Precio | Build cruzado | Notas |
|---|---|---|---|---|
| **Hetzner CCX53** | 32 vCPU / 128 GB / 600 GB NVMe | ~€0,86/h | ~2–2,5 h → **~€2** | La mejor opción pagando |
| Hetzner CCX43 | 16 vCPU / 64 GB / 360 GB | ~€0,44/h | ~3–4 h → ~€1,5–1,8 | Punto dulce |
| **DigitalOcean** (crédito de referido o $5) | General Purpose 16 vCPU / 64 GB / 200 GB | $0,75/h | ~3 h → ~$2,3 | Con crédito: $0; con $5: alcanza |
| DigitalOcean CPU-Optimized | 16 vCPU / 32 GB / 200 GB | $0,50/h | ~3–4 h → ~$1,5–2 | 32 GB: usar `--no-lto` |
| **Google Cloud** ($300 / 90 días) | `c3d-standard-8` u `n2-standard-8` (8 vCPU / 32 GB) + 300 GB SSD | crédito | ~6–9 h → $4–6 del crédito | **$0 real**; 8 vCPU es el tope de la prueba |
| Vultr `FLY300VULTR` ($300 / 30 días) | VX1 16 vCPU / 64 GB (Linux) | crédito | ~3 h | Si la tarjeta pasa; si no, pide $5 |

## 6. Riesgos y qué hacer si falla

Este flujo **no se ha ejecutado de principio a fin** en el entorno de desarrollo. Es
posible encontrarse con alguno de estos puntos; todos tienen solución conocida o
alternativa:

1. **`gclient sync` no encuentra el toolchain o el hash no coincide.**
   - Comprueba que el zip se llama exactamente `<hash>.zip` (10 hex) y que está en
     `--toolchain-dir`.
   - El script exporta `GYP_MSVS_HASH_<TOOLCHAIN_HASH del árbol>` automáticamente; si
     ves `desired_hash: 3bfcb536c8` en el error, es que el zip no está en la carpeta o
     el hash no coincide con el nombre.
   - El SDK empaquetado debe ser el `10.0.28000.0` (Chromium 159). Otra versión puede
     fallar al compilar (`base/win/windows_version.cc` exige el mínimo).
2. **`gn gen` se queja de un arg no usado o no soportado en cruzado.**
   - Prueba `--no-lto` (quita `use_thin_lto=true`), y si persiste, ejecuta `gn gen`
     manualmente y revisa qué arg señala; avísame/abre issue con el error.
3. **Errores de compilación por herramientas de host (Rust/Node/Go/TypeScript).**
   - En builds cruzados, Chromium descarga las herramientas de host para Linux y las
     de target Windows vía hooks. Si un hook falló por red, repite
     `gclient sync` (los hooks son reanudables).
4. **Fallos con `--with-win-patches` o con algún parche seguro de Windows**:
   `--with-win-patches` aplica también los 6 parches que esperan host Windows
   (`downloads.ini`, `winreg`, `rc.exe`...) y es la parte más experimental; si falla,
   usa el flujo por defecto (subconjunto seguro de 19) o `--no-win-patches` (solo
   pila principal). Si falla un parche del subconjunto seguro, aplica los parches a
   mano, adapta y repórtalo.
5. **El `mini_installer.exe` no arranca en Windows.**
   - Prueba a ejecutarlo con la consola visible y revisa el log de instalación; copia
     también `chrome.exe` + `chrome.dll` + recursos para probar `chrome.exe`
     directamente.
   - Verifica en Windows que no falta ninguna DLL (VC runtime static ya va en el
     binario; el instalador incluye lo necesario).
6. **Plan B (seguro)**: compilar **en Windows nativo** con `scripts/build-chromium.ps1`
   en una VM Windows Server 2022 Standard (Vultr `vc2-16c-64gb` ~$5–7/4–5 h, Kamatera
   Tipo A ~$2,6–3,2, Lightsail 16/64 ~$3–4,5) o en un PC con Windows, VS 2026 + SDK y
   32 GB+ de RAM. Ver `docs/CLOUD_BUILD.md`, sección 5.
7. **Plan C**: usar el flujo nativo de ungoogled-chromium-windows (`build.py` en
   Windows, con sus `downloads.ini` y `flags.windows.gn`) y sustituir `flags.windows.gn`
   por `chromium/args.gn` de Kürüf.

## 7. Archivos relacionados

- `scripts/package-win-toolchain.ps1` — empaqueta MSVC + SDK en un PC Windows.
- `scripts/build-chromium.ps1` — build nativo en Windows (VS 2026 + SDK
  10.0.28000.0; aplica también los 25 parches de Windows por defecto y la marca con
  `scripts/apply-branding.py`).
- `scripts/build-chromium-cross-win.sh` — build cruzado en Linux (parches Windows
  seguros por defecto; `--with-win-patches` / `--no-win-patches`).
- `scripts/apply-branding.py` — copia/genera `chrome/app/theme/kuruf/` para la marca.
- `chromium/upstream/ungoogled-chromium/` — pila principal (107 parches + utils).
- `chromium/upstream/ungoogled-chromium-windows/` — 25 parches de Windows + licencia
  BSD-3-Clause (`VENDORING.md`, `SHA256SUMS`).
- `chromium/args.gn` — args GN de Kürüf (43 flags verificados para Chromium 159,
  incluidos los 3 `branding_path_*`).
- `docs/win_cross.md` oficial: https://chromium.googlesource.com/chromium/src/+/main/docs/win_cross.md
- `build/vs_toolchain.py` (tag 159.0.8154.112): https://chromium.googlesource.com/chromium/src/+/refs/tags/159.0.8154.112/build/vs_toolchain.py
