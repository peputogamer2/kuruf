# Kürüf — Fork de Chromium (capa de des-Googlificación, ligereza y build)

Estado: **capa de fork reproducible y verificada offline**.
No se ha compilado Chromium en este entorno (no hay Visual Studio 2026,
depot_tools ni ~100 GB libres); todo lo que depende de compilar o ejecutar el
navegador está marcado explícitamente como **no verificado**.

## 1. Arquitectura

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ Chromium 159.0.8154.112 (upstream, tag chromium/src)                         │
│   + 107 parches ungoogled-chromium 159.0.8154.112-1 (+ prune + domainsub)    │
│   + 25 parches ungoogled-chromium-windows 159.0.8154.112-1.1 (nativo: todos; │
│     cruzado: subconjunto seguro para host Linux, 19/25)                      │
│   + scripts/apply-branding.py → chrome/app/theme/kuruf/ (marca Kuruf)        │
│   + chromium/args.gn (+ chromium/args.linux.gn)  → out/kuruf/args.gn         │
│   = binario "chrome" des-Googlificado, ligero y con marca Kuruf              │
└──────────────────────────────────────────────────────────────────────────────┘
             ▲ compilado por scripts/build-chromium.{ps1,sh}
             │
┌────────────┴───────────────┐     ┌───────────────────────────────────────────┐
│ chromium/overlay/          │     │ Núcleo Rust de Kürüf (crates kuruf-*)     │
│  BRANDING, iconos,         │     │  kuruf-engine, kuruf-privacy, kuruf-adblock│
│  kuruf.desktop, políticas  │     │  kuruf-lists, kuruf-config, kuruf-proxy   │
│  (proxy local, extensión,  │     │  (MITM local 127.0.0.1:8787), kuruf-cli,  │
│   telemetría off)          │     │  kuruf-ffi y kuruf-ui (egui)              │
└────────────────────────────┘     └───────────────────────────────────────────┘
```

- **Chromium 159.0.8154.112** aporta el motor (Blink, V8, red, **extensiones
  completas**, PDF, impresión, DevTools…). Es la versión fijada; `chrome/VERSION`
  del tag se ha comprobado: `MAJOR=159 MINOR=0 BUILD=8154 PATCH=112`.
- **ungoogled-chromium `159.0.8154.112-1`** (tag anotado
  `fd9b1e4db7b85cf181bd5d36986cdea6d53a409c` → commit
  `f14b2da7fafc8546ae2b303fcbb5df360ecb04a3`, publicado 2026-12-17) aporta los
  parches de des-Googlificación, las utilidades Python de poda/sustitución de
  dominios y `flags.gn`. Está vendorizado en
  `chromium/upstream/ungoogled-chromium/` (ver `chromium/upstream/VENDORING.md`).
- **ungoogled-chromium-windows `159.0.8154.112-1.1`** aporta 25 parches
  específicos de Windows (RLZ, registro de eventos, machine-id, cifrado,
  fixes de compilación…). Está vendorizado en
  `chromium/upstream/ungoogled-chromium-windows/` (`SHA256SUMS` + `patches/series`).
  El build nativo (`scripts/build-chromium.ps1`) aplica los 25 por defecto
  (`-WithoutWinPatches` los omite); el cruzado Linux → Windows aplica por
  defecto el subconjunto seguro para host Linux (19/25; ver `docs/CROSS_WIN.md`).
- **`chromium/args.gn` + `chromium/args.linux.gn`** son la configuración GN de
  Kürüf: 49 flags activos (46 + 3 de marca), todos verificados contra el código
  de Chromium 159 (declaración real `declare_args()`), y documentados uno a uno
  en el propio archivo y en la tabla de la sección 4.
- **`chromium/overlay/`** es la capa de marca/empaquetado/políticas: iconos,
  `BRANDING` (plantilla), `.desktop`, `policies.json`, `.reg` de Windows y
  créditos. **No** contiene parches C++ propios ni sobrescribe fuentes de
  Chromium (ver `chromium/overlay/README.md`). La marca se integra en el árbol
  de Chromium con `scripts/apply-branding.py --src <src>`, que copia los
  recursos a `chrome/app/theme/kuruf/` y genera los archivos que Chromium 159
  necesita para el branding; los tres orquestadores lo ejecutan tras los
  parches/sustitución de dominios y antes de `gn gen`.
- **El escudo de Kürüf es nativo en Rust**, no una extensión. Hoy (fase 1) el
  navegador se lanza apuntando al proxy MITM local de `kuruf-proxy`
  (`http://127.0.0.1:8787`), que aplica privacidad, bloqueo, cosmética y
  scriptlets; la vía persistente es la política `ProxySettings`. En el futuro
  (fase 2), `kuruf-ffi` conectará el escudo directamente al proceso del
  navegador (sin proxy intermedio) y `kuruf-ui` (egui) sustituirá la interfaz
  de Chromium.

### 1.1 Flujo de datos de un build

1. `scripts/build-chromium.{ps1,sh} --fetch`: clona depot_tools,
   `fetch --nohooks chromium`, fija el tag `159.0.8154.112`
   (`git fetch origin tag …` + `git checkout -f refs/tags/159.0.8154.112`) y
   ejecuta `gclient sync -D --with_branch_heads --with_tags` (sincroniza DEPS y
   ejecuta hooks).
2. `--apply`: verifica los vendors (`scripts/check-chromium-vendor.py` y
   SHA-256 + `series` de `chromium/upstream/ungoogled-chromium-windows`), y
   sobre `<workdir>/chromium/src` ejecuta, en este orden y con las utilidades
   de ungoogled:
   - `utils/prune_binaries.py <src> pruning.list`
   - `utils/patches.py apply <src> patches` (GNU patch, 107 parches en `series`)
   - `utils/patches.py apply <src> <ungoogled-chromium-windows>/patches`
     (25 parches de Windows; en el build nativo se aplican por defecto y se
     omiten con `-WithoutWinPatches`; en el cruzado se aplica por defecto el
     subconjunto seguro para host Linux, ver `docs/CROSS_WIN.md`)
   - `utils/domain_substitution.py apply -r domain_regex.list -f domain_substitution.list -c <workdir>/domsubcache.tar.gz <src>`
   y deja el marcador `<src>/.kuruf-patched` (en cruzado `.kuruf-cross-patched`).
3. `--build`: aplica la marca con `python scripts/apply-branding.py --src <src>`
   (copia/genera `chrome/app/theme/kuruf/`: `BRANDING` y recursos que esperan
   los args `branding_path_*`), copia `chromium/args.gn` (y anexa
   `chromium/args.linux.gn` en Linux) a `<src>/out/kuruf/args.gn`, copia el
   overlay a `<workdir>/kuruf-overlay/`, ejecuta `gn gen out/kuruf` y
   `autoninja -C out/kuruf chrome` (objetivo configurable con `--target`). El
   build cruzado Linux → Windows tiene su propio orquestador
   (`scripts/build-chromium-cross-win.sh`, ver `docs/CROSS_WIN.md`).

## 2. Fuentes verificadas y fijado de versión

| Elemento | Valor verificado |
|---|---|
| `chrome/VERSION` en `chromium/src` tag `159.0.8154.112` | `159.0.8154.112` (vía googlesource, `?format=TEXT`) |
| Tag de ungoogled-chromium | `159.0.8154.112-1`, tag anotado, commit `f14b2da7fafc8546ae2b303fcbb5df360ecb04a3` |
| Tarball descargado (2026-12-30) desde codeload | 663 091 bytes, SHA-256 `4dceeef97226a866d3c797f723a35c9b681fa1d40812c17f7d826950d7121ff4` |
| Vendor en `chromium/upstream/ungoogled-chromium/` | 195 archivos, 3 502 407 bytes (3 420,3 KiB); `SHA256SUMS` con 195 hashes |
| Parches | 107 en `patches/series`, 107 `.patch` en disco (sin huérfanos): 1 059 784 bytes en `.patch` + 6 426 de `series` = 1 066 210 bytes |
| Vendor `chromium/upstream/ungoogled-chromium-windows/` | tag `159.0.8154.112-1.1`; `SHA256SUMS` con 30 archivos; 25 parches en `patches/series` (19 seguros para host Linux por defecto en cruzado; 25 en nativo) |
| Revisión de V8 fijada por `DEPS` de Chromium 159.0.8154.112 | `ac27cdef9f6b34eb0df0842974001cc4fcca4dbc` |
| Revisión de FFmpeg fijada por `DEPS` | `69fcec9338cdd9f1c48ee80851c2edbb337328b7` |

La integridad offline se comprueba con `python scripts/check-chromium-vendor.py`
(checksums + `series` + versión + `flags.gn`) y globalmente con
`scripts/verify-fork.py` / `scripts/verify-fork.ps1`.

## 3. Qué se elimina, desactiva o poda (y cómo)

### 3.1 Des-Googlificación

| Elemento | Mecanismo | ¿Verificado aquí? |
|---|---|---|
| Peticiones y servicios de Google (Safe Browsing, Google Host Detector, GAIA/sign-in, GCM, Domain Reliability, Network Time Tracker, crash uploader, Web Store URLs, traducción, One Google Bar, promos del NTP, etc.) | Parches de ungoogled-chromium (`patches/series`: `disable-google-host-detection`, `disable-gaia`, `disable-gcm`, `disable-domain-reliability`, `disable-network-time-tracker`, `disable-crash-reporter`, `disable-webstore-urls`, `disable-ai`, `block-requests`, `safe_browsing-*`, etc.) | Parches vendorizados con SHA-256; **no aplicados/compilados aquí** |
| Dominios de Google en el código fuente | `domain_substitution.py` los sustituye por dominios inexistentes `.qjz9zk`; el parche `block-trk-and-subdomains.patch` bloquea `trk:` y `*.qjz9zk` en tiempo de ejecución | Vendorizado; no ejecutado contra Chromium aquí |
| Safe Browsing | `safe_browsing_mode = 0` (GN) + parches `fix-building-without-safebrowsing`, `safe_browsing-disable-*` + política `SafeBrowsingProtectionLevel: 0` / `SafeBrowsingEnabled: false` | Flag verificado en `components/safe_browsing/buildflags.gni:23-27` |
| Claves API / OAuth de Google | `use_official_google_api_keys = false`, `google_api_key = ""`, `google_default_client_id = ""`, `google_default_client_secret = ""` | Verificados en `google_apis/config.gni:21`, `google_apis/BUILD.gn:25,28,31` |
| Field trials de testing | `disable_fieldtrial_testing_config = true` + parche `core/bromite/disable-fetching-field-trials.patch` + política `ChromeVariations: 2` | Flag verificado en `components/variations/service/BUILD.gn:14` |
| Telemetría / informes de red | `enable_reporting = false` (Reporting API/NEL) + `MetricsReportingEnabled: false` + parches de crash/telemetría | Flag verificado en `net/features.gni:36` |
| Crash reporter / Breakpad / Crashpad | Parche `core/ungoogled-chromium/disable-crash-reporter.patch` (3 archivos) + `exclude_unwind_tables = true`. **No se encontró** ningún GN arg `enable_crashpad`/`enable_breakpad`/`use_crashpad` en Chromium 159 | Flag verificado en `compiler.gni:219`; ausencia comprobada en los 4 275 `.gn/.gni` indexados de los directorios relevantes (no se indexó el árbol completo, p. ej. Android/ChromeOS/terceros) |
| Updater / notificaciones de actualización / platform experience | `enable_updater = false`, `enable_update_notifications = false`, `enable_platform_experience = false` (en Chromium sin marca Google ya valen `false`; se fijan explícitamente) | Verificados en `chrome/browser/buildflags.gni:13,16,20` |
| IA / Lens / traducción en dispositivo / Guardar en Drive | `enable_compose = false`, `enable_on_device_translation = false`, `enable_lens_desktop = false`, `enable_pdf_save_to_drive = false` + parches `disable-ai`, `disable-ai-search-shortcuts` | Verificados en `components/compose/features.gni:7`, `components/on_device_translation/buildflags/features.gni:8`, `components/lens/features.gni:16`, `pdf/features.gni:20` |
| Extensiones de Hangouts | `enable_hangout_services_extension = false` | Verificado en `chrome/common/features.gni:62` |
| mDNS / descubrimiento de servicios | `enable_mdns = false`, `enable_service_discovery = false` | Verificados en `net/features.gni:32` y `chrome/common/features.gni:66` |
| Detección de portal cautivo (sondas HTTP de fondo) | `enable_captive_portal_detection = false` (decisión Kürüf; los portales siguen siendo usables a mano) | Verificado en `components/captive_portal/core/features.gni:9` |
| DNS del sistema / sin DoH | Políticas `BuiltInDnsClientEnabled: false`, `DnsOverHttpsMode: "off"` (ejemplo) | Nombres/valores verificados en `policy_definitions/` |
| Sign-in / Sync / sugerencias / predicción de red / autofill | Políticas `BrowserSignin: 0`, `SyncDisabled: true`, `SearchSuggestEnabled: false`, `NetworkPredictionOptions: 2`, `UrlKeyedAnonymizedDataCollectionEnabled: false`, `PasswordManagerEnabled: false`, `Autofill*Enabled: false` (ejemplo) | Verificados en `policy_definitions/` |

Además, en Windows se aplican los parches de `ungoogled-chromium-windows`
(vendorizados en `chromium/upstream/ungoogled-chromium-windows/`):
`windows-disable-rlz.patch` (sin RLZ), `windows-disable-event-log.patch` (sin
registro de eventos), `windows-disable-machine-id.patch` (sin machine-id),
`windows-disable-encryption.patch` (flag `--disable-encryption` para datos de
usuario portables), `windows-disable-download-warning-prompt.patch` (sin aviso
de descarga peligrosa), entre otros. En el build nativo se aplican los 25 por
defecto (`-WithoutWinPatches` los omite); en el cruzado Linux → Windows quedan
fuera por defecto los 6 que dependen de un host Windows (ver
`docs/CROSS_WIN.md`).

### 3.2 Ligereza (objetivo: binario y consumo por debajo de Chromium original)

| Decisión | Flag / mecanismo | Efecto y contrapartida |
|---|---|---|
| Build oficial sin símbolos | `is_official_build = true`, `is_debug = false`, `dcheck_always_on = false`, `is_component_build = false`, `symbol_level = 0`, `blink_symbol_level = 0`, `v8_symbol_level = 0`, `exclude_unwind_tables = true` | Sin DCHECKs ni tablas de unwind; menos tamaño y enlazado más rápido. Sin símbolos no hay stack traces con nombres (Kürüf no envía crash reports). |
| ThinLTO | `use_thin_lto = true` | Enlazado más rápido y binario más pequeño que sin LTO. Requiere clang + lld (depot_tools). |
| Sin PGO de Google | `chrome_pgo_phase = 0` | Sin descargar perfiles PGO de servidores de Google; build reproducible y sin dependencia externa. Contrapartida: menor rendimiento/tamaño óptimo que un build con PGO. |
| DRM con Widevine | `enable_widevine = true` (valor de ungoogled; no se toca) | Netflix, Spotify web y demás contenido protegido siguen funcionando; el CDM solo se usa cuando una web lo pide. |
| Sin Chrome Remote Desktop | `enable_remoting = false` | En Windows el default sería `true`; se elimina el host/cliente de remoting. |
| Sin remoting de medios Cast | `enable_media_remoting = false` | Quita el código de Media Remoting y su RPC (~70 KB según el comentario de Chromium). |
| WebGL por software | `enable_swiftshader = true` (valor por defecto de Chromium) | Se conserva: WebGL/WebGPU funcionan también en VMs o equipos sin GPU. Solo se usa como respaldo. |
| Sin vista previa de impresión | `enable_print_preview = false` (se conservan `enable_printing = true` y `enable_basic_print_dialog = true`) | Quita la WebUI de print preview; queda el diálogo básico del sistema. |
| Sin apps en segundo plano | `enable_background_mode = false` | No queda proceso residente al cerrar la última ventana. |
| Sin updater | `enable_updater = false` (+ `enable_update_notifications`, `enable_platform_experience`) | No se compila/empaqueta el updater. |
| Sin extensiones de Hangouts, mDNS, service discovery, captive portal, Lens/Compose/traducción on-device/Drive | flags de la sección 3.1 | Menos código y menos peticiones de fondo. |
| Códecs propietarios **activados** (decisión Kürüf) | `proprietary_codecs = true`, `ffmpeg_branding = "Chrome"` | H.264/AAC/MP4 funcionan; coste pequeño de tamaño. Para el mínimo tamaño posible: `false` / `"Chromium"`. |

Pendiente/opcional (existe en Chromium 159, **no activado**, comentado en
`args.gn`): `optimize_for_size = true` (-Os parcial, menos tamaño y menos
velocidad; no medido), `use_dawn = false` (quita WebGPU/Dawn), `enable_av1_decoder
= false`. Tampoco se han tocado las locales (no existe `enable_extra_locales`
como arg; ungoogled añade locales extra con un parche) ni `use_dawn`.

**Honestidad sobre "más ligero":** no se ha podido medir el tamaño del binario
resultante aquí. Las podas son reales a nivel de flags y parches verificados,
pero la magnitud del ahorro (MB) es **no verificada**; `is_official_build=true`
sin PGO puede rendir algo menos que un build oficial con PGO.

## 4. Flags GN de Kürüf: qué está verificado y qué no

`chromium/args.gn` tiene **47 flags activos** (18 conservados de
`flags.gn` de ungoogled, 0 cambiados y 29 añadidos por
Kürüf, 3 de ellos de marca) y `chromium/args.linux.gn` añade 2 (`use_qt5`,
`use_qt6`). Total: **49**.

Verificación realizada el 2026-12-30:

1. Se descargaron del tag `159.0.8154.112` (vía
   `chromium.googlesource.com/chromium/src/+archive/...` y
   `raw.githubusercontent.com/chromium/chromium/159.0.8154.112`) los
   directorios relevantes (`build`, `base`, `net`, `pdf`, `ui`, `components`,
   `extensions`, `media`, `printing`, `remoting`, `google_apis`,
   `third_party/widevine`, `third_party/blink/public`, `chrome/common`,
   `chrome/browser`, `chrome/updater`, `components/policy`, etc.), y del repo
   V8 en la revisión fijada por `DEPS`, y FFmpeg en su revisión de `DEPS`.
2. Se indexaron las declaraciones `declare_args()` de 4 275 archivos `.gn/.gni`
   (710 nombres distintos) y se comprobó cada flag activo: existe una
   declaración `declare_args()` real en el tag. Para V8/FFmpeg/Blink se leyó el
   archivo exacto de su revisión.
3. `scripts/verify-fork.py` lleva la lista blanca de flags verificados con su
   ubicación y falla si `args.gn` usa un flag fuera de la lista o uno de los
   inexistentes conocidos.
4. La sintaxis de `args.gn` y `args.linux.gn` se validó con un binario `gn`
   prebuilt (paquete CIPD `gn/gn/windows-amd64`, versión `2677 (03c15cfc6da5)`,
   `gn format --stdin` → código 0). No se ejecutó `gn gen` contra el árbol
   completo (no está descargado).
5. Se revisaron los `assert()` de GN relevantes que usan estos flags (p. ej.
   `printing/BUILD.gn:19 assert(enable_printing)`,
   `third_party/widevine/cdm/BUILD.gn:15`, y aserciones dentro de targets
   condicionados a `enable_compose`, `enable_on_device_translation`,
   `enable_pdf_save_to_drive`, `enable_background_mode`,
   `enable_service_discovery`) y los archivos que importan cada `.gni` de
   features. No es una auditoría exhaustiva de todos los consumidores.

### 4.1 Flags verificados (todos los activos)

| Flag | Valor Kürüf | Declaración verificada (tag 159.0.8154.112 salvo nota) |
|---|---|---|
| `is_official_build` | `true` | `build/config/BUILDCONFIG.gn:136` |
| `is_debug` | `false` | `build/config/BUILDCONFIG.gn:160` |
| `dcheck_always_on` | `false` | `build/config/dcheck_always_on.gni:25` |
| `is_component_build` | `false` | `build/config/BUILDCONFIG.gn:171` |
| `symbol_level` | `0` | `build/config/compiler/compiler.gni:161` |
| `blink_symbol_level` | `0` | `third_party/blink/renderer/config.gni:40` |
| `v8_symbol_level` | `0` | `v8/gni/v8.gni:108` (V8 `ac27cdef…`) |
| `exclude_unwind_tables` | `true` | `build/config/compiler/compiler.gni:219` |
| `use_thin_lto` | `true` | `build/config/compiler/compiler.gni:90` |
| `chrome_pgo_phase` | `0` | `build/config/compiler/pgo/pgo.gni:26` |
| `clang_use_chrome_plugins` | `false` | `build/config/clang/clang.gni:66` |
| `treat_warnings_as_errors` | `false` | `build/config/compiler/compiler.gni:169` |
| `use_unofficial_version_number` | `false` | `base/version_info/use_unofficial_version_number.gni:8` |
| `v8_drumbrake_bounds_checks` | `true` | `v8/gni/v8.gni:153` (V8 `ac27cdef…`) |
| `use_official_google_api_keys` | `false` | `google_apis/config.gni:21` |
| `google_api_key` | `""` | `google_apis/BUILD.gn:25` |
| `google_default_client_id` | `""` | `google_apis/BUILD.gn:28` |
| `google_default_client_secret` | `""` | `google_apis/BUILD.gn:31` |
| `disable_fieldtrial_testing_config` | `true` | `components/variations/service/BUILD.gn:14` |
| `safe_browsing_mode` | `0` | `components/safe_browsing/buildflags.gni:23-27` |
| `enable_reporting` | `false` | `net/features.gni:36` |
| `enable_mdns` | `false` | `net/features.gni:32` |
| `enable_service_discovery` | `false` | `chrome/common/features.gni:66` |
| `enable_hangout_services_extension` | `false` | `chrome/common/features.gni:62` |
| `enable_lens_desktop` | `false` | `components/lens/features.gni:16` |
| `enable_compose` | `false` | `components/compose/features.gni:7` |
| `enable_on_device_translation` | `false` | `components/on_device_translation/buildflags/features.gni:8` |
| `enable_pdf_save_to_drive` | `false` | `pdf/features.gni:20` |
| `enable_captive_portal_detection` | `false` | `components/captive_portal/core/features.gni:9` |
| `enable_updater` | `false` | `chrome/browser/buildflags.gni:16` |
| `enable_update_notifications` | `false` | `chrome/browser/buildflags.gni:20` |
| `enable_platform_experience` | `false` | `chrome/browser/buildflags.gni:13` |
| `enable_background_mode` | `false` | `chrome/common/features.gni:48` |
| `enable_remoting` | `false` | `remoting/remoting_enable.gni:13` |
| `enable_media_remoting` | `false` | `media/media_options.gni:376` |
| `enable_widevine` | `true` | `third_party/widevine/cdm/widevine.gni:14` |
| `enable_swiftshader` | `true` | `ui/gl/features.gni:27` |
| `enable_extensions` | `true` | `extensions/buildflags/buildflags.gni:48` |
| `enable_pdf` | `true` | `pdf/features.gni:12` |
| `enable_printing` | `true` | `printing/buildflags/buildflags.gni:13` |
| `enable_print_preview` | `false` | `printing/buildflags/buildflags.gni:30` |
| `enable_basic_print_dialog` | `true` | `printing/buildflags/buildflags.gni:34` |
| `proprietary_codecs` | `true` | `build/config/features.gni:31` |
| `ffmpeg_branding` | `"Chrome"` | `third_party/ffmpeg/ffmpeg_options.gni` (FFmpeg `69fcec93…`) |
| `branding_path_component` | `"kuruf"` | `build/config/chrome_build.gni:94-111` |
| `branding_path_product` | `"kuruf"` | `build/config/chrome_build.gni:94-111` |
| `branding_file_path` | `"//chrome/app/theme/kuruf/BRANDING"` | `build/config/chrome_build.gni:94-111` |
| `use_qt5`, `use_qt6` (Linux) | `false` | `ui/qt/qt.gni:12-13` |

### 4.2 Flags sugeridos que **no** existen en Chromium 159 (no se ponen)

| Sugerencia del brief | Realidad verificada |
|---|---|
| `enable_nacl` | No existe declaración en Chromium 159; `native_client/` ya no está en el árbol (404 en el mirror de GitHub para el tag). NaCl fue retirado. |
| `enable_google_now` | No aparece en las 710 declaraciones indexadas ni en el árbol inspeccionado. |
| `enable_mus` | No existe; `components/mus/` no existe en el tag. |
| `enable_basic_printing` | No existe; los args reales son `enable_printing`, `enable_print_preview`, `enable_basic_print_dialog` (`printing/buildflags/buildflags.gni:13,30,34`). |
| `enable_component_updater` | No existe; `components/component_updater/` y `chrome/updater/` no declaran ningún arg con ese nombre. El updater se controla con `enable_updater`; los componentes de Google se neutralizan con parches de ungoogled (domain substitution, `block-requests`) y políticas. |
| `enable_crashpad`, `enable_breakpad`, `enable_crash_reporter`, `use_crashpad` | No existen como args GN; el crash reporter se elimina con `disable-crash-reporter.patch`. |
| `enable_webui` | No existe un arg global; sólo flags granulares (`enable_webui_ntp`, `enable_webui_history`, …) que no se tocan. |
| `use_qt = false` | `use_qt` **no** es un `declare_args`: es `use_qt = use_qt5 || use_qt6` calculado en `ui/qt/qt.gni:25`. Se usan `use_qt5 = false` y `use_qt6 = false` (en `chromium/args.linux.gn`). |
| `enable_extra_locales` | No existe; ungoogled añade locales extra con `extra/ungoogled-chromium/enable-extra-locales.patch`. |

## 5. Extensiones

- **El subsistema completo de extensiones se mantiene**: `enable_extensions =
  true` (verificado en `extensions/buildflags/buildflags.gni:48`;
  `enable_extensions_core`, `enable_platform_apps` y `enable_hosted_apps`
  derivan a `true`). Además, ungoogled incluye
  `extensions-manifestv2.patch` (mantiene Manifest V2) y
  `add-flag-to-configure-extension-downloading.patch`.
- **La Chrome Web Store de Google no se usa por defecto**: ungoogled sustituye
  las URLs de la tienda por dominios `.qjz9zk` (`disable-webstore-urls.patch`,
  domain substitution) y bloquea esas peticiones. Las extensiones del usuario
  se instalan desde archivo/zip/CRX o carpeta desempaquetada (modo
  desarrollador), o desde una fuente/tienda propia en el futuro.
- **Kürüf no depende de WebExtensions para bloquear**: el escudo es nativo en
  Rust (hoy vía proxy MITM; mañana vía FFI). Las extensiones del usuario siguen
  funcionando en paralelo.
- **Extensión de compañía futura**: las plantillas de políticas incluyen
  `ExtensionInstallForcelist` y `ExtensionSettings` con un ID y una URL de
  actualización *placeholder* (`abcdefghijklmnopabcdefghijklmnop`,
  `https://updates.kuruf.example/companion/update.xml`). En Windows/macOS,
  Chromium solo permite forzar extensiones fuera de la Web Store en equipos
  gestionados (dominio/Azure AD/Chrome Enterprise Core o MDM); en Linux no
  aplica esa restricción. No probado en dominio real.

## 6. UI: estado y fases

- **Ahora (ola 2):** recursos de marca (iconos SVG/PNG, `BRANDING` plantilla,
  `kuruf.desktop`), UI estándar de Chromium y marca conectada al build:
  `chromium/args.gn` fija los args GN reales de Chromium 159
  `branding_path_component = "kuruf"`, `branding_path_product = "kuruf"` y
  `branding_file_path = "//chrome/app/theme/kuruf/BRANDING"`
  (`build/config/chrome_build.gni:94-111`, verificados), y los tres
  orquestadores ejecutan `scripts/apply-branding.py --src <src>` antes de
  `gn gen`. Ese script copia a `chrome/app/theme/kuruf/` el `BRANDING` y
  **todos** los recursos que Chromium 159 espera (logos `product_logo_*.png`,
  iconos `.ico`/`.icns`, recursos de instalador, etc.). **No compilado aquí**:
  falta comprobar con un build real que no falta ningún recurso y si las rutas
  de políticas cambian al cambiar la marca.
- **Fase 2 de UI (UI propia en Rust):** `kuruf-ui` (egui) dentro del proceso
  del navegador vía `kuruf-ffi` (ventana propia con web contents embebidos,
  barra de direcciones/pestañas/panel del escudo en Rust). No implementado en
  esta ola; requiere parches C++ propios sobre Chromium 159 que deberán
  verificarse con `git apply --check` contra el tag y compilarse antes de
  entrar al repositorio.

## 7. Compilación

### 7.1 Requisitos

**Comunes**
- Git, Python 3.8+ (recomendado 3.10+, `.python-version` de ungoogled).
- ~100 GB de disco libre (fuente + `out/` + toolchains; más si se guardan
  varios builds) y 8–16 GB de RAM o más (con menos, reducir `-j` y añadir swap).
- GNU patch (lo usa `utils/patches.py apply`): en Linux el paquete `patch`; en
  Windows viene con Git for Windows (`usr\bin\patch.exe`), el orquestador lo
  localiza automáticamente o se define `PATCH_BIN`.

**Windows**
- **Visual Studio 2026 (>= 18.0)** con la carga de trabajo *Desktop development
  with C++* (MSVC x64): `scripts/build-chromium.ps1` lo comprueba con
  `vswhere.exe -products * -version "[18.0,19.0)"` y falla si no lo encuentra.
- **Windows SDK 10.0.28000.0** (10.0.28000.2270, el que exige Chromium 159):
  el orquestador comprueba que existen `Include\10.0.28000.0` y
  `Lib\10.0.28000.0` bajo la raíz del SDK (`KitsRoot10`) y falla si faltan.
- depot_tools (el script lo clona) con `DEPOT_TOOLS_WIN_TOOLCHAIN=0` (usa el
  Visual Studio local, no el toolchain interno de Google).
- Rutas largas de Windows activadas (`LongPathsEnabled=1`).
- El clang/lld de Chromium lo descarga `gclient sync` (hooks).

**Linux**
- Dependencias típicas de Chromium (orientativo; consultar las instrucciones
  oficiales de Chromium para tu distro): `build-essential git python3
  pkg-config xz-utils` y librerías de desarrollo como `libgtk-3-dev
  libnss3-dev libasound2-dev libx11-xcb-dev libxcb-dri3-dev libxcomposite-dev
  libxdamage-dev libxrandr-dev libxss-dev libxtst-dev libgbm-dev
  libpango1.0-dev libcups2-dev libdbus-1-dev libatk1.0-dev
  libatk-bridge2.0-dev libcairo2-dev`. El clang/lld/sysroot lo aporta
  `gclient sync`.
- `scripts/build-chromium.sh` rechaza macOS en esta ola (no soportado).

### 7.2 Pasos con los orquestadores

Windows (PowerShell 5.1):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-chromium.ps1 -Check
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-chromium.ps1 -WorkDir D:\kuruf-build -All
# o por pasos: -Fetch ; -Apply ; -Build [-Target chrome,chromedriver] [-FailOnUnusedArgs] [-WithoutWinPatches]
```

`-Check` exige Visual Studio 2026 (>= 18.0) y Windows SDK 10.0.28000.0. En
`-Apply` se aplican por defecto los 107 parches de ungoogled-chromium y los 25
de ungoogled-chromium-windows (`-WithoutWinPatches` omite estos últimos); en
`-Build` se ejecuta `scripts/apply-branding.py --src <src>` antes de `gn gen`.

Linux:

```sh
scripts/build-chromium.sh --check
scripts/build-chromium.sh --work-dir "$HOME/kuruf-build" --all
# o por pasos: --fetch ; --apply ; --build [--target "chrome chromedriver"] [--fail-on-unused-args]
```

Compilación cruzada Linux → Windows: `scripts/build-chromium-cross-win.sh`
(ver `docs/CROSS_WIN.md`; el toolchain se empaqueta una vez en un PC Windows
con `scripts/package-win-toolchain.ps1`, VS 2026 + SDK 10.0.28000.0).

Resultado esperado: `out/kuruf/chrome.exe` (Windows) o `out/kuruf/chrome`
(Linux) y el overlay copiado en `<workdir>/kuruf-overlay/`.

Equivalente manual (flujo de `ungoogled-chromium/docs/building.md`):

```sh
# 1. fuentes
git clone https://chromium.googlesource.com/chromium/tools/depot_tools.git
export PATH="$PWD/depot_tools:$PATH"
fetch --nohooks chromium
cd chromium/src
git fetch origin tag 159.0.8154.112 && git checkout -f refs/tags/159.0.8154.112
gclient sync -D --with_branch_heads --with_tags
# 2. vendor (con PATCH_BIN apuntando a GNU patch)
python3 ../../chromium/upstream/ungoogled-chromium/utils/prune_binaries.py . ../../chromium/upstream/ungoogled-chromium/pruning.list
python3 ../../chromium/upstream/ungoogled-chromium/utils/patches.py apply . ../../chromium/upstream/ungoogled-chromium/patches
python3 ../../chromium/upstream/ungoogled-chromium/utils/patches.py apply . ../../chromium/upstream/ungoogled-chromium-windows/patches
python3 ../../chromium/upstream/ungoogled-chromium/utils/domain_substitution.py apply \
  -r ../../chromium/upstream/ungoogled-chromium/domain_regex.list \
  -f ../../chromium/upstream/ungoogled-chromium/domain_substitution.list \
  -c ../../domsubcache.tar.gz .
# 3. marca, args y build
python3 ../../scripts/apply-branding.py --src .
mkdir -p out/kuruf && cat ../../chromium/args.gn ../../chromium/args.linux.gn > out/kuruf/args.gn
gn gen out/kuruf
autoninja -C out/kuruf chrome
```

(Las rutas relativas del ejemplo manual son ilustrativas; los scripts usan
rutas absolutas y verifican la versión y el vendor antes de tocar el árbol.)

### 7.3 Tiempos estimados (no medidos aquí)

Orientativos, no verificados en este entorno: descarga con `fetch` + `gclient
sync` 30–90 min según red y disco; compilación con 16 hilos y 32 GB de RAM:
~1–3 h; con 8 hilos y 16 GB: ~3–6 h; con 8 GB o menos, el enlazado ThinLTO
puede necesitar swap y muchas horas. El entorno donde se preparó esta capa
tiene 7.7 GB de RAM y no tiene Visual Studio 2026, por lo que no se intentó
compilar.

### 7.4 Comprobar que no hay llamadas de fondo (procedimiento, no ejecutado)

No se ha podido ejecutar el navegador aquí, así que **no se afirma** que el
binario resultante no haga ninguna petición de fondo: se enumera cómo
comprobarlo tras compilar.

1. Lanzar el binario con un `--user-data-dir` limpio, sin interacción, y
   exportar el NetLog: `--log-net-log=netlog.json --net-log-capture-mode=Everything`
   (o `chrome://net-export`, o `--log-net-log` durante 60 s en reposo).
2. Analizar `netlog.json` (pestaña Network del NetLog Viewer) buscando hosts
   ajenos a la página abierta; en particular cualquier intento a dominios
   `.qjz9zk` (debería estar bloqueado por `block-trk-and-subdomains.patch`) o a
   `*.google.com`, `*.googleapis.com`, `*.gstatic.com`, `clients2.google.com`,
   `update.googleapis.com`, `optimizationguide-pa.googleapis.com`.
3. `chrome://policy` debe mostrar las políticas aplicadas (si se instalaron);
   `chrome://version` debe mostrar la línea de comandos y la versión 159.0.8154.112.
4. `chrome://net-internals/#dns` / `chrome://histograms` y `--enable-logging=stderr --v=1`
   para revisar resoluciones DNS y mensajes de field trials/variations.
5. Con `--proxy-server=http://127.0.0.1:8787` (o la política `ProxySettings`),
   el tráfico HTTP/HTTPS debe pasar por `kuruf-proxy`; WebRTC/UDP no pasa por el
   proxy (la política `WebRtcIPHandling` mitiga la fuga UDP).

## 8. Estado honesto de verificación

**Verificado en este entorno**
- Tag `159.0.8154.112-1` de ungoogled-chromium (GitHub API) y su tarball
  (SHA-256), copiado verbatim; 195 archivos con SHA-256 en `SHA256SUMS`;
  107 parches en `series` sin huérfanos.
- Vendor `ungoogled-chromium-windows` `159.0.8154.112-1.1`: `SHA256SUMS`
  (30 archivos) y 25 parches de `patches/series` verificados. La selección
  del build cruzado (mini test sin red sobre la serie real) da 19/25 parches
  seguros por defecto (quedan fuera los 6 de `EXCLUDED_HOST_WINDOWS_PATCHES`)
  y 25/25 con `--with-win-patches`.
- `chromium_version.txt == 159.0.8154.112`, `revision.txt == 1`; `chrome/VERSION`
  del tag de Chromium coincide.
- Existencia y declaración `declare_args()` de los 49 flags activos (incluidos
  los 3 `branding_path_*`, verificados en `build/config/chrome_build.gni:94-111`)
  contra el código del tag `159.0.8154.112` (incluyendo V8 y FFmpeg en las
  revisiones de `DEPS`) y ausencia de los flags descartados en los 4 275
  `.gn/.gni` indexados de los directorios relevantes (no es el árbol completo
  de Chromium).
- Sintaxis de `args.gn` / `args.linux.gn` con `gn 2677 format --stdin`.
- Iconos generados y validados (PNG RGBA, dimensiones, SVG); JSON de políticas
  válido; nombres y valores de política cotejados con
  `policy_definitions/*.yaml` del tag (incluido que `ProxyMode`, `ProxyServer`
  y `ProxyBypassList` están `deprecated: true` en favor de `ProxySettings`).
- Sintaxis de `scripts/build-chromium.ps1` (parser de PowerShell 5.1, 100 %
  ASCII) y de `scripts/build-chromium.sh` / `scripts/build-chromium-cross-win.sh`
  (`bash -n`); los tres invocan `scripts/apply-branding.py` antes de `gn gen`.
  El chequeo de requisitos de Windows exige ahora Visual Studio 2026 (>= 18.0)
  y Windows SDK 10.0.28000.0, que no existen en el entorno de desarrollo.
- `scripts/check-chromium-vendor.py` y `scripts/verify-fork.py` / `.ps1`
  ejecutados en verde; casos negativos probados (fichero alterado, patch
  ausente, flag no verificado).

**No verificado aquí (no se afirma)**
- Que Chromium 159.0.8154.112 compile con estos flags, estos 107 parches y
  los parches de Windows (requiere Visual Studio 2026 / toolchain Linux +
  ~100 GB y horas). En particular: `is_official_build=true` +
  `use_thin_lto=true` + `chrome_pgo_phase=0` + `enable_print_preview=false` +
  `enable_swiftshader=true` + flags de IA desactivados +
  `proprietary_codecs=true` + marca `kuruf` es una combinación verificada flag
  a flag, no compilada.
- Que `apply-branding.py` genere todos los recursos que Chromium 159 espera
  en `chrome/app/theme/kuruf/` y que la marca no rompa el build ni cambie las
  rutas de políticas (no se ha ejecutado `gn gen` ni compilado).
- Que `gn gen --fail-on-unused-args` acepte todos los flags en ambas
  plataformas (por eso el orquestador no lo pasa por defecto).
- Que los parches de ungoogled-chromium y los de ungoogled-chromium-windows
  apliquen sin conflicto al tag `159.0.8154.112` en este entorno (no se
  descargó el árbol completo). Los parches de Windows están vendorizados
  (nativo: 25 por defecto; cruzado: subconjunto seguro de 19/25), pero no se
  han aplicado contra el árbol real. Otros repos de empaquetado de ungoogled
  (`ungoogled-chromium-portablelinux`, etc.) **no** están vendorizados aquí.
- Tamaño final del binario/consumo de memoria y rendimiento; tiempos de build.
- Que no haya llamadas de fondo en ejecución (sólo procedimiento en 7.4).
- Cualquier funcionalidad de la UI Rust/FFI (no existe aún en el fork).

## 9. Roadmap (fases siguientes)

1. **Validación de build real** en Windows y Linux (CI o máquina con >100 GB):
   `scripts/build-chromium.* -All`; corregir flags si `gn gen` se queja;
   medir tamaño/tiempo; decidir `optimize_for_size`, `use_dawn` y un PGO
   propio (entrenado localmente, sin perfiles de Google) si el rendimiento
   lo justifica.
2. **Parches de plataforma**: los de Windows ya están vendorizados
   (`ungoogled-chromium-windows` 159.0.8154.112-1.1: 25 en nativo por defecto,
   subconjunto seguro de 19/25 en cruzado). Falta evaluar en build real los 6
   excluidos en cruzado, vendorizar los de Linux (`portablelinux`) y revisar
   policies path/sandbox por plataforma.
3. **Integración de marca** (fase 1 UI): hecha la parte offline (overlay +
   `scripts/apply-branding.py` + `branding_path_component/product/file` en
   `args.gn`); falta compilar con la marca activa, comprobar que
   `apply-branding.py` cubre todos los recursos de Chromium 159 y revisar si
   cambian las rutas de políticas.
4. **Escudo sin proxy MITM** (kuruf-ffi): parches C++ propios en Chromium
   (p. ej. en `NetworkService`/`URLRequest` o `URLLoader`) para consultar
   `kuruf_ffi` directamente; cada parche deberá aplicar con
   `git apply --check` contra `159.0.8154.112` y compilarse. Hoy **no existe
   ninguno** en el repo.
5. **UI Rust (`kuruf-ui`, egui)**: integrar la UI propia en el proceso del
   navegador (fase 2 de UI) manteniendo extensiones y web contents.
6. **Empaquetado**: instaladores Windows (sin updater), `.deb`/`.rpm`/Flatpak
   en Linux (¡ojo con las políticas y el proxy en Flatpak!), `.desktop` e
   iconos, firma de código, build reproducible (fijar toolchain y fechas).

## 10. Créditos y licencias

- **ungoogled-chromium**: Copyright (c) 2015-2026 The ungoogled-chromium
  Authors, **BSD 3-Clause**. Texto completo en
  `chromium/upstream/ungoogled-chromium/LICENSE`; parches con orígenes en
  inox-patchset, Iridium Browser, Bromite, Debian, etc. (ver
  `chromium/upstream/ungoogled-chromium/docs/design.md`).
- **ungoogled-chromium-windows**: Copyright The ungoogled-chromium Authors,
  **BSD 3-Clause**. Texto completo en
  `chromium/upstream/ungoogled-chromium-windows/LICENSE` (parches de Windows
  en `chromium/upstream/ungoogled-chromium-windows/patches/`).
- **Chromium**: Copyright The Chromium Authors, BSD 3-Clause (y sus
  dependencias: V8, Blink, FFmpeg, ICU…; créditos en `chrome://credits`).
- **Kürüf**: GPL-3.0-or-later.
- La atribución preparada para Kürüf está en
  `chromium/overlay/THIRD_PARTY_NOTICES.md`, con un texto propuesto para el
  `NOTICE` raíz (el integrador debe añadirlo al `NOTICE` del repositorio).
