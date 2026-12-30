# Reporte — Agente D (capa fork de Chromium)

Fecha: 2026-12-30. Ámbito: `chromium/**`, `scripts/**`, `docs/CHROMIUM_FORK.md`,
`swarm/reports/agente-d-chromium.md`. No se tocaron crates Rust, `Cargo.toml`,
`.gitignore`, `README.md` ni `NOTICE`. No se hizo ningún commit (el directorio
`C:\Users\Isban\Downloads\kuruf` no es un repositorio git en este momento).

## 1. Hecho (por entregable)

1. **Vendor de ungoogled-chromium `159.0.8154.112-1`** en
   `chromium/upstream/ungoogled-chromium/` (copia verbatim del tarball del tag,
   196 archivos incluyendo `SHA256SUMS`):
   - `patches/` (107 `.patch` + `series`), `utils/` completo (20 archivos, incluye
     tests y `third_party/`), `docs/`, `devutils/`, `.github/`, `flags.gn`,
     `pruning.list`, `domain_substitution.list`, `domain_regex.list`,
     `downloads.ini`, `chromium_version.txt`, `revision.txt`, `LICENSE`,
     `README.md`, metadatos.
   - `SHA256SUMS` generado por Kürüf (sha256sum de los 195 archivos upstream,
     rutas relativas POSIX, orden alfabético).
   - Procedencia documentada en `chromium/upstream/VENDORING.md`.
2. **`chromium/args.gn`** (44 flags activos) + **`chromium/args.linux.gn`** (2
   flags: `use_qt5`, `use_qt6`), comentados en español, con la procedencia de
   cada flag (`[U]` ungoogled, `[U*]` ungoogled con valor cambiado, `[K]` Kürüf,
   `[K?]` opción documentada no activa). Todos los flags activos verificados
   contra Chromium 159.0.8154.112; los sugeridos que no existen en 159 están
   documentados como tales (sección 4.2 de `docs/CHROMIUM_FORK.md`).
3. **Overlay de marca y ligereza** en `chromium/overlay/` (17 archivos):
   `README.md`, `BRANDING` (plantilla ASCII no conectada al build),
   `THIRD_PARTY_NOTICES.md`, `kuruf.desktop`, `icons/` (`kuruf.svg`,
   `kuruf-symbolic.svg`, PNG 16/32/48/128/256 y README),
   `tools/generate-icons.py` (generador stdlib determinista),
   `policies/policies.json`, `policies/policies-legacy-proxy.json`,
   `policies/policies-windows.reg.template`, `policies/README.md`.
   Sin parches C++ propios.
4. **Orquestadores**:
   - `scripts/build-chromium.ps1` (Windows, PowerShell 5.1): `-WorkDir`,
     `-Fetch`, `-Apply`, `-Build`, `-All`, `-Check`, `-Target`,
     `-FailOnUnusedArgs`.
   - `scripts/build-chromium.sh` (Linux, bash): `--work-dir`, `--fetch`,
     `--apply`, `--build`, `--all`, `--check`, `--target`,
     `--fail-on-unused-args`; rechaza macOS y Windows con mensaje claro.
   - Ambos siguen el flujo de `ungoogled-chromium/docs/building.md`: depot_tools
     + `fetch --nohooks chromium` + checkout del tag `159.0.8154.112` +
     `gclient sync -D --with_branch_heads --with_tags` + `prune_binaries.py` +
     `patches.py apply` + `domain_substitution.py apply` + `args.gn`/overlay +
     `gn gen out/kuruf` + `autoninja -C out/kuruf <targets>`.
5. **Verificadores offline**:
   - `scripts/check-chromium-vendor.py` (checksums, archivos sin listar, `series`,
     patches ausentes/huérfanos, versión/revisión fijadas, `flags.gn` sin
     duplicados).
   - `scripts/verify-fork.py` + envoltorio `scripts/verify-fork.ps1` (vendor +
     args.gn/args.linux.gn contra lista blanca de flags verificados y valores
     críticos + overlay/iconos/JSON de políticas + scripts + docs; opcional
     `--gn RUTA` para validar sintaxis con `gn format --stdin`).
6. **`docs/CHROMIUM_FORK.md`** (33,7 KB): arquitectura, qué se elimina/poda,
   tabla de flags verificados y descartados, extensiones, UI y fases, requisitos
   y pasos de compilación, tiempos estimados (no medidos), procedimiento de
   verificación de llamadas de fondo (no ejecutado), estado honesto, roadmap,
   créditos/licencias.

## 2. Fuentes verificadas

| Fuente | Dato verificado |
|---|---|
| GitHub API `repos/ungoogled-software/ungoogled-chromium/git/ref/tags/159.0.8154.112-1` | tag existe; objeto tag `fd9b1e4db7b85cf181bd5d36986cdea6d53a409c` → commit `f14b2da7fafc8546ae2b303fcbb5df360ecb04a3`, fecha `2026-12-17T23:35:22Z`, mensaje `Update to Chromium 159.0.8154.112` |
| `https://codeload.github.com/ungoogled-software/ungoogled-chromium/tar.gz/refs/tags/159.0.8154.112-1` | 663 091 bytes; SHA-256 `4dceeef97226a866d3c797f723a35c9b681fa1d40812c17f7d826950d7121ff4` (descargado 2026-12-30; el tarball de codeload se regenera, la referencia estable es `SHA256SUMS` + commit) |
| `chromium.googlesource.com/chromium/src/+/refs/tags/159.0.8154.112/chrome/VERSION?format=TEXT` | `MAJOR=159 MINOR=0 BUILD=8154 PATCH=112` |
| `.../chromium/src/+archive/refs/tags/159.0.8154.112/<dir>.tar.gz` y `raw.githubusercontent.com/chromium/chromium/159.0.8154.112/...` | descargados `build`, `base`, `net`, `pdf`, `ui`, `components`, `extensions`, `media`, `printing`, `remoting`, `google_apis`, `third_party/widevine`, `third_party/blink/public`, `chrome/common`, `chrome/browser`, `chrome/updater`, `chrome/installer`, `components/policy/...`; muestra cruzada de 4 archivos entre raw y googlesource: SHA-256 idéntico (`compiler.gni`, `google_apis/BUILD.gn`, `chrome/browser/BUILD.gn`, `components/lens/features.gni`) |
| `DEPS` de Chromium 159.0.8154.112 | V8 `ac27cdef9f6b34eb0df0842974001cc4fcca4dbc`; FFmpeg `69fcec9338cdd9f1c48ee80851c2edbb337328b7` |
| `chromium.googlesource.com/v8/v8/+/ac27cdef.../gni/v8.gni` y `BUILD.gn` | `v8_symbol_level` (línea 108), `v8_drumbrake_bounds_checks` (línea 153), uso en `BUILD.gn:1674-1675` |
| `chromium.googlesource.com/chromium/third_party/ffmpeg/+/69fcec93.../ffmpeg_options.gni` y `BUILD.gn` | `ffmpeg_branding` (`declare_args`, default `"Chromium"`/`"Chrome"` según marca) |
| `raw.githubusercontent.com/chromium/chromium/159.0.8154.112/third_party/blink/renderer/config.gni` | `blink_symbol_level = -1` (línea 40), `enable_jxl_decoder` (línea 20) |
| Índice propio de `declare_args()` | 4 275 archivos `.gn/.gni` escaneados en los directorios relevantes, 710 nombres distintos; todos los flags activos localizados |
| `components/policy/resources/templates/policy_definitions/*.yaml` (tag 159.0.8154.112) | nombres, tipos y valores de las 24 políticas usadas; `ProxyMode`/`ProxyServer`/`ProxyBypassList` marcados `deprecated: true` → se usa `ProxySettings` (dict) como forma recomendada y se deja una variante legacy |
| `components/policy/core/common/policy_paths.cc` | `/etc/chromium/policies` para build Chromium sin marca Google (Linux) |
| `policy_definitions/Extensions/ExtensionInstallForcelist.yaml` | esquema `id;url`; restricción Windows/macOS para forzar extensiones fuera de Chrome Web Store (dominio/AAD/Chrome Enterprise Core o MDM) |
| Binario `gn` prebuilt (CIPD `gn/gn/windows-amd64`, versión `2677 (03c15cfc6da5)`) | `gn format --stdin` devuelve 0 con `args.gn` y `args.linux.gn`; devuelve 1 con GN inválido |

## 3. Tamaños y checksums

| Elemento | Archivos | Bytes | SHA-256 (primeros 16) |
|---|---:|---:|---|
| `chromium/upstream/ungoogled-chromium/` (incl. `SHA256SUMS`) | 196 | 3 524 793 (3 442,2 KiB) | — |
| … archivos vendorizados sin `SHA256SUMS` | 195 | 3 502 407 (3 420,3 KiB) | — |
| `ungoogled-chromium/SHA256SUMS` | 1 (195 líneas) | 22 386 | `007b51dbd348dbaf…` |
| `ungoogled-chromium/patches/` (107 `.patch` + `series`) | 108 | 1 066 210 | — |
| … solo `.patch` | 107 | 1 059 784 (1 034,9 KiB) | — |
| `ungoogled-chromium/utils/` | 20 | 128 272 | — |
| `chromium/overlay/` | 17 | 42 902 | — |
| `chromium/args.gn` | 1 | 16 604 | `be3043960877e2b1…` |
| `chromium/args.linux.gn` | 1 | 785 | `0798fc1f5f2690e5…` |
| `chromium/upstream/VENDORING.md` | 1 | 4 332 | `ac78ac38c1e4d449…` |
| `scripts/build-chromium.ps1` | 1 | 22 625 | `687441f49ab82480…` |
| `scripts/build-chromium.sh` | 1 | 16 744 | `950d16170b90f280…` |
| `scripts/check-chromium-vendor.py` | 1 | 9 222 | `d92206d8693cfcfe…` |
| `scripts/verify-fork.py` | 1 | 28 944 | `1d56567ff2150c8d…` |
| `scripts/verify-fork.ps1` | 1 | 2 626 | `122eafda8fb185e8…` |
| `docs/CHROMIUM_FORK.md` | 1 | 33 700 | `bb914d43c3c6dff0…` |
| **Total `chromium/`** | **216** | **3 589 416** | — |
| **Total `scripts/`** | **5** | **80 161** | — |

Overlay en detalle: `BRANDING` 1 669 B; iconos PNG 330/664/997/2373/4266 B
(16/32/48/128/256), `kuruf.svg` 903 B, `kuruf-symbolic.svg` 546 B,
`kuruf.desktop` 758 B, `policies.json` 1 291 B, `policies-legacy-proxy.json`
307 B, `policies-windows.reg.template` 2 043 B, `policies/README.md` 8 224 B,
`README.md` 5 898 B, `THIRD_PARTY_NOTICES.md` 3 676 B,
`tools/generate-icons.py` 7 795 B, `icons/README.md` 1 162 B.

Tarball de ungoogled descargado: 663 091 bytes, SHA-256
`4dceeef97226a866d3c797f723a35c9b681fa1d40812c17f7d826950d7121ff4`.

## 4. Flags GN: verificados y descartados

**Activos: 46** (44 en `args.gn` + 2 en `args.linux.gn`). Reparto: 17
conservados literalmente de `flags.gn` de ungoogled, 1 cambiado
(`enable_widevine`: ungoogled `true` → Kürüf `false`), 28 añadidos por Kürüf
(26 multiplataforma + `use_qt5`/`use_qt6` en Linux).

- **Build/ligereza**: `is_official_build=true`, `is_debug=false`,
  `dcheck_always_on=false`, `is_component_build=false`, `symbol_level=0`,
  `blink_symbol_level=0`, `v8_symbol_level=0`, `exclude_unwind_tables=true`,
  `use_thin_lto=true`, `chrome_pgo_phase=0`, `clang_use_chrome_plugins=false`,
  `treat_warnings_as_errors=false`, `use_unofficial_version_number=false`,
  `v8_drumbrake_bounds_checks=true`.
- **Des-Googlificación**: `use_official_google_api_keys=false`,
  `google_api_key=""`, `google_default_client_id=""`,
  `google_default_client_secret=""`, `disable_fieldtrial_testing_config=true`,
  `safe_browsing_mode=0`, `enable_reporting=false`, `enable_mdns=false`,
  `enable_service_discovery=false`, `enable_hangout_services_extension=false`,
  `enable_lens_desktop=false`, `enable_compose=false`,
  `enable_on_device_translation=false`, `enable_pdf_save_to_drive=false`,
  `enable_captive_portal_detection=false`.
- **Escritorio/medios/impresión**: `enable_updater=false`,
  `enable_update_notifications=false`, `enable_platform_experience=false`,
  `enable_background_mode=false`, `enable_remoting=false`,
  `enable_media_remoting=false`, `enable_widevine=false`,
  `enable_swiftshader=false`, `enable_extensions=true`, `enable_pdf=true`,
  `enable_printing=true`, `enable_print_preview=false`,
  `enable_basic_print_dialog=true`, `proprietary_codecs=true`,
  `ffmpeg_branding="Chrome"`, `use_qt5=false`, `use_qt6=false` (Linux).

Cada nombre y su archivo/línea de declaración están en `args.gn`, en
`scripts/verify-fork.py` (`VERIFIED_GN_ARGS`) y en la tabla 4.1 de
`docs/CHROMIUM_FORK.md`.

**Sugeridos en el brief que NO existen en Chromium 159 (no se ponen):**
`enable_nacl` (NaCl retirado; `native_client/` no existe en el tag),
`enable_google_now`, `enable_mus` (`components/mus/` no existe),
`enable_basic_printing` (los reales son `enable_printing`,
`enable_print_preview`, `enable_basic_print_dialog`),
`enable_component_updater`, `enable_crashpad`, `enable_breakpad`,
`enable_crash_reporter`, `use_crashpad`, `enable_webui` (solo flags granulares),
`enable_extra_locales`, y `use_qt` como argumento (es variable calculada
`use_qt = use_qt5 || use_qt6`; se usan `use_qt5`/`use_qt6`).

**Opcionales verificados pero NO activados** (comentados en `args.gn`):
`optimize_for_size`, `use_dawn`, `enable_av1_decoder`, `enable_oop_printing`,
`use_cups`. Activar `optimize_for_size`/`use_dawn=false` reduciría tamaño a
costa de velocidad/WebGPU; no medido.

## 5. Verificaciones ejecutadas (evidencia)

| Comprobación | Resultado |
|---|---|
| `python scripts/check-chromium-vendor.py` | exit 0: 195 archivos SHA-256 OK (3420.3 KiB), 107 patches existen, versión `159.0.8154.112`, revisión 1, `flags.gn` sin duplicados |
| `python scripts/verify-fork.py` | exit 0 (sin `gn` en PATH: aviso de que se omite sintaxis GN) |
| `python scripts/verify-fork.py --gn <gn.exe 2677>` | exit 0: 46 flags activos verificados, sintaxis GN OK, overlay completo, 5 PNG válidos, 14 valores de política comprobados, 5 scripts, docs presente |
| `powershell -NoProfile -File scripts/verify-fork.ps1 -Gn <gn.exe>` | exit 0, misma salida |
| Parser PowerShell 5.1 sobre `scripts/build-chromium.ps1` (`[scriptblock]::Create(...)`) | sintaxis OK; 0 caracteres no ASCII |
| `scripts\build-chromium.ps1 -Check` | exit 0; detecta git, Python 3.14.11, GNU patch 2.8.1 (`C:\Program Files\Git\usr\bin\patch.exe`), LongPathsEnabled=1, 129.5 GB libres; avisa (correctamente) de que no hay `vswhere.exe`/VS Build Tools y de 7.7 GB de RAM |
| Prueba en seco `-Build` (árbol falso con `chrome/VERSION` real, marcador `.kuruf-patched`, `gn.bat`/`autoninja.bat` falsos) | exit 0: copia `args.gn`, prepara `kuruf-overlay/`, ejecuta `gn gen out/kuruf --fail-on-unused-args` y `autoninja -C out/kuruf chrome chromedriver` (tras corregir el troceado de `-Target` con comas/espacios) |
| `build-chromium.ps1 -WorkDir <vacío> -Apply` | exit 1 con mensaje claro "no existe el arbol de Chromium… ejecuta antes -Fetch" |
| `bash -n scripts/build-chromium.sh` (GNU bash 5.3.20, Git for Windows) | exit 0; sin CRLF |
| `build-chromium.sh --help` / sin argumentos / `--bogus` | help exit 0; sin argumentos exit 2 con uso; opción desconocida exit 1 |
| `build-chromium.sh --check` en Git Bash (Windows) | exit 1 con "este script es para Linux; en Windows usa scripts/build-chromium.ps1" (comportamiento esperado) |
| Prueba en seco `--build` de bash (con `uname` simulado Linux, árbol y `gn`/`autoninja` falsos) | exit 0: `out/kuruf/args.gn` = `args.gn` + `args.linux.gn` (`use_qt5=false`, `use_qt6=false`), overlay copiado, `gn gen out/kuruf --fail-on-unused-args`, `autoninja -C out/kuruf chrome chromedriver` |
| `generate-icons.py` ejecutado dos veces en directorios distintos | 7 archivos (2 SVG + 5 PNG) idénticos byte a byte (0 diferencias); PNG RGBA 8 bits con dimensiones correctas |
| `gn format --stdin` con entrada inválida | exit 1 (la validación detecta errores) |
| Negativo vendor: copia con `flags.gn` alterado y un patch borrado | exit 1 con 3 errores (SHA-256, archivo faltante en `SHA256SUMS`, patch ausente en `series`) |
| Negativo `verify-fork.py`: copia con `use_qt=false`, `enable_nacl=false`, `flag_inventado=true`, política inventada y `MetricsReportingEnabled=true` | exit 1 con 5 errores esperados |

No se dejó `__pycache__` en `scripts/` (`sys.dont_write_bytecode = True` en
`verify-fork.py`). Todos los archivos temporales de verificación están en
`C:\Users\Isban\AppData\Local\Temp\opencode\agent-d\`, fuera del repo.

## 6. Limitaciones y lo NO verificado

- **No se compiló Chromium** (no hay Visual Studio Build Tools ni ~100 GB; en
  este entorno solo hay 7.7 GB de RAM). No está verificado que la combinación
  de flags y los 107 parches compilen, ni el tamaño/rendimiento/consumo final.
- **No se aplicaron los parches** a un árbol real de Chromium (no descargado):
  `patches.py apply`/`domain_substitution.py` solo se validaron por sintaxis y
  lógica del orquestador. El tag de ungoogled es para Linux; los parches
  específicos de Windows/Linux de los repos de empaquetado de ungoogled no
  están vendorizados.
- **`gn gen --fail-on-unused-args`** no se ha ejecutado contra el grafo real;
  por eso el orquestador no lo activa por defecto (opción `-FailOnUnusedArgs` /
  `--fail-on-unused-args`).
- **Sintaxis GN** validada con un `gn` prebuilt actual (revisión 2677), no con
  el `gn` exacto del tag; la semántica de cada flag sí se verificó contra las
  fuentes del tag.
- **Ausencia de flags**: se comprobó sobre 4 275 `.gn/.gni` de los directorios
  relevantes (no el árbol completo: faltan Android/ChromeOS/terceros).
- **Políticas**: los nombres/valores están cotejados con `policy_definitions`
  del tag, pero no se han probado en un Chromium real (`chrome://policy`) ni
  contra el validador oficial de esquemas. `ProxyMode`/`ProxyServer`/
  `ProxyBypassList` están deprecados en 159; por eso `policies.json` usa
  `ProxySettings` y se añade `policies-legacy-proxy.json` con la terna clásica.
  Las rutas de políticas son las del build Chromium sin marca Google; si se
  rebrandea el binario habrá que reverificarlas.
- **Marca**: `BRANDING` e iconos no están conectados al build. Los args GN
  `branding_path_component`/`branding_path_product`/`branding_file_path`
  existen (verificados en `chrome_build.gni:94-111`), pero activarlos exige
  aportar todos los recursos que Chromium espera en `chrome/app/theme/kuruf/` y
  compilar; queda como roadmap (fase 1 de UI).
- **Escudo/UI**: no se añadió ningún parche C++ propio. La integración
  `kuruf-ffi` (sin proxy MITM) y la UI egui (`kuruf-ui`) en el proceso del
  navegador son roadmap; hoy el escudo va por el proxy local
  `127.0.0.1:8787` (fase 1).
- **Llamadas de fondo**: no se ejecutó el navegador; `docs/CHROMIUM_FORK.md`
  §7.4 describe el procedimiento (NetLog, `chrome://policy`, etc.) pero no hay
  evidencia runtime.
- **macOS**: no soportado; `build-chromium.sh` lo rechaza.
- **`NOTICE` raíz**: no se tocó (propiedad del integrador). El texto propuesto
  está en `chromium/overlay/THIRD_PARTY_NOTICES.md`.

## 7. Archivos creados/modificados

- `chromium/upstream/ungoogled-chromium/**` (196 archivos, vendor + `SHA256SUMS`)
- `chromium/upstream/VENDORING.md`
- `chromium/args.gn`, `chromium/args.linux.gn`
- `chromium/overlay/**` (17 archivos)
- `scripts/check-chromium-vendor.py`, `scripts/verify-fork.py`,
  `scripts/verify-fork.ps1`, `scripts/build-chromium.ps1`,
  `scripts/build-chromium.sh`
- `docs/CHROMIUM_FORK.md`
- `swarm/reports/agente-d-chromium.md` (este archivo)

Nada fuera de las rutas permitidas fue editado.
