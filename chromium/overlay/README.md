# Overlay de marca de Kürüf (`chromium/overlay/`)

Capa de marca, empaquetado y configuración de Kürüf para el fork de
Chromium 159.0.8154.112 + ungoogled-chromium 159.0.8154.112-1. **No contiene
parches C++ propios**: la marca entra con el mecanismo oficial de branding de
Chromium (variables GN `branding_path_component`, `branding_path_product` y
`branding_file_path`) más unos parches de texto mínimos e idempotentes sobre
archivos de build/recursos existentes (ver más abajo), necesarios porque
Chromium 159 deja varias rutas fijas a `chromium` y el instalador Windows no
acepta un branding distinto de `chromium`/`google_chrome`.

**Estado (honesto):** la marca ya está conectada al build mediante
`scripts/apply-branding.py` + los args GN, y el script está probado contra un
árbol falso con archivos reales del tag 159.0.8154.112. **Todavía no se ha
compilado** contra un árbol real de Chromium (en el entorno de desarrollo no
hay Visual Studio, depot_tools ni ~100 GB libres). Lo que queda por validar
con un build real está en [Verificación y pendientes](#verificación-y-pendientes).

## Por qué `theme/` y no `branding/`

Los recursos de marca que se copian al árbol de Chromium viven en
**`chromium/overlay/theme/`** (espejo de rutas de `<src>/`). No se usa un
directorio `chromium/overlay/branding/` porque en Windows/NTFS el archivo
`chromium/overlay/BRANDING` y un directorio `branding/` colisionan por
mayúsculas/minúsculas. El archivo `chromium/overlay/BRANDING` (plantilla
documentada, 100 % ASCII) se mantiene en su sitio; la copia instalable, sin
comentarios, está en `chromium/overlay/theme/chrome/app/theme/kuruf/BRANDING`.

## Contenido

| Ruta | Qué es | ¿Lo consume el build? |
|---|---|---|
| `BRANDING` | Plantilla documentada del `BRANDING` (ASCII: `Kuruf`). | La comprueba `verify-fork.py`; **no** se copia tal cual (tiene comentarios). |
| `theme/chrome/app/theme/kuruf/` | Árbol de marca: `BRANDING` instalable (sin comentarios), logos, `linux/`, `win/` + `win/tiles/`. | **Sí**: `scripts/apply-branding.py` lo copia a `<src>/chrome/app/theme/kuruf/`. |
| `theme/chrome/app/theme/default_100_percent/kuruf/` | Logos/favicons/wordmarks 1x para `theme_resources.grd`. | **Sí**: copiado a `<src>/chrome/app/theme/default_100_percent/kuruf/`. |
| `theme/chrome/app/theme/default_200_percent/kuruf/` | Variantes 2x (HiDPI). | **Sí** (opcional; grit escala desde 1x si faltan). |
| `theme/components/resources/default_100_percent/kuruf/` | `product_logo.png`, `product_logo_white.png`, `favicon_product.png` para `chrome://version`. | **Sí**: copiado a `<src>/components/resources/default_100_percent/kuruf/`. |
| `theme/components/resources/default_200_percent/kuruf/` | Variantes 2x de los logos de `version_ui`. | **Sí** (opcional; hay fallback a 1x). |
| `theme/chrome/installer/setup/kuruf_behaviors.cc` | Stub de marca para el instalador Windows (`${branding_path_product}_behaviors.cc`). | **Sí** en `gn gen`: copiado a `<src>/chrome/installer/setup/`. |
| `theme/components/vector_icons/kuruf/{product,product_refresh}.icon` | Iconos vectoriales de producto. | **Sí**: copiados a `<src>/components/vector_icons/kuruf/`. |
| `icons/kuruf.svg`, `icons/kuruf-symbolic.svg`, `icons/kuruf-{16,32,48,128,256}.png` | Iconos originales (no modificados). | Origen de `generate-branding.py`; no se copian a `src/`. |
| `tools/generate-icons.py` | Generador determinista de los iconos base (Python 3 stdlib). | Se ejecuta a mano. |
| `tools/generate-branding.py` | Generador de los recursos de `theme/` (PNG/ICO/XPM + wordmarks vía System.Drawing si hay PowerShell). | Se ejecuta a mano; no durante el build. |
| `kuruf.desktop` | Lanzador Linux (`Exec=kuruf %U`, `Icon=kuruf`, acciones ventana nueva/incógnito). | No: plantilla para empaquetado `.deb`/`.rpm`/tarball. |
| `policies/policies.json` | Políticas recomendadas (proxy local, extensión forzada, telemetría off, etc.). | No automáticamente: se instala en `/etc/chromium/policies/managed/` o por el instalador. |
| `policies/policies-legacy-proxy.json` | Variante con `ProxyMode`/`ProxyServer`/`ProxyBypassList` (deprecados en 159). | No. |
| `policies/policies-windows.reg.template` | Plantilla de registro para `HKLM\SOFTWARE\Policies\Chromium`. | No: importación manual/administrador. |
| `policies/README.md` | Detalle de cada política, rutas y matices. | — |
| `THIRD_PARTY_NOTICES.md` | Créditos y licencias (ungoogled-chromium BSD-3-Clause, Chromium BSD-3-Clause). | — |

Los flags de compilación están fuera de este directorio: `chromium/args.gn`
(+ `chromium/args.linux.gn`). Los args de marca (`branding_path_component`,
`branding_path_product`, `branding_file_path`) los añade el orquestador a
`chromium/args.gn`; este overlay no los duplica.

## Cómo se integra la marca en el build

1. **Args GN** escritos por el orquestador en `chromium/args.gn`:

   ```gn
   branding_path_component = "kuruf"
   branding_path_product = "kuruf"
   branding_file_path = "//chrome/app/theme/kuruf/BRANDING"
   ```

   Son `declare_args()` reales en `build/config/chrome_build.gni:88-111`.
   `is_chrome_branded` se deja en su valor por defecto (`false`): **no** se
   activa la rama `_google_chrome`/Google (ver [Límites](#decisiones-y-límites)).

2. **`python scripts/apply-branding.py --src <src>`** (antes de `gn gen`):
   - **Copia** `chromium/overlay/theme/**` sobre `<src>/` (88 archivos en rutas
     nuevas de Kuruf; no pisa archivos existentes de Chromium).
   - **Genera** desde el árbol real:
     - `<src>/chrome/app/kuruf_strings.grd` a partir de
       `<src>/chrome/app/chromium_strings.grd` y 81
       `<src>/chrome/app/resources/kuruf_strings_<locale>.xtb` a partir de los
       `chromium_strings_<locale>.xtb`.
     - `<src>/components/components_kuruf_strings.grd` a partir de
       `<src>/components/components_chromium_strings.grd` y 81
       `<src>/components/strings/components_kuruf_strings_<locale>.xtb`.
     - En los `.grd`/`.xtb` solo se sustituye el texto visible `Chromium` por
       `Kürüf` (UTF-8) dentro de `<message>`/`<translation>`; no se tocan IDs,
       atributos, etiquetas, `<ph>`, rutas ni la atribución
       `The Chromium Authors` / el enlace al proyecto open source Chromium.
   - **Parchea archivos existentes de Chromium** (idempotente; si un patrón
     esperado no aparece ni en su forma original ni ya parcheada, aborta con
     error claro y salida 1 sin escribir nada):
     - `tools/gritsettings/resource_ids.spec`: registra
       `chrome/app/kuruf_strings.grd` y `components/components_kuruf_strings.grd`
       como alternativas con el mismo id inicial que
       `chromium_strings`/`google_chrome_strings` y cambia `"join": 2` →
       `"join": 3` en `chrome/app/generated_resources.grd` y
       `components/components_locale_settings.grd`. Obligatorio: Grit
       (`tools/grit/grit/node/misc.py:706-724`, `AssignFirstIds`) aborta con
       «Please update ... resource_ids.spec» si un `.grd` no está listado.
       Validado con `tools/grit/grit.py update_resource_ids` (salida 0, mismos
       IDs de inicio que el spec original).
     - `base/i18n/win/embedded_i18n/create_string_rc.py`: inserta justo después
       de `brand = args.brand` el alias `kuruf` → `chromium` (marcador
       `KURUF_BRAND_ALIAS`). `chrome/installer/util/BUILD.gn:242` pasa
       `branding = branding_path_product` y `generate_embedded_i18n.gni:148-153`
       lo traduce en `-b kuruf`; el script solo acepta `google_chrome` y
       `chromium` (`create_string_rc.py:689-696`, claves de
       `MODE_SPECIFIC_STRINGS` en
       `chrome/installer/util/prebuild/create_installer_string_rc.py:45-94`).
       Con el alias, `//chrome/installer/util:strings` (y por tanto
       `setup.exe`/`mini_installer`) usa el juego genérico no-Google. No hace
       falta tocar `create_installer_string_rc.py`.
     - `chrome/app/chrome_exe.rc` (7 referencias, líneas 59 y 78-83) y
       `chrome/app/chrome_dll.rc` (1 referencia, línea 177):
       `theme\chromium\win\*.ico` → `theme\kuruf\win\*.ico` (se preserva el
       número de barras invertidas de cada archivo). Todos los `.ico`
       referenciados (`chromium.ico`, `app_list.ico`, `incognito.ico`,
       `chromium_doc.ico`, `chromium_pdf.ico`, `isolated.ico`,
       `omnibox_everywhere.ico`) existen en
       `theme/chrome/app/theme/kuruf/win/`; el script comprueba que existen.
       Así `chrome.exe`, `chrome.dll` y los iconos asociados usan el logo Kürüf.
     - `chrome/app/theme/chrome_unscaled_resources.grd:91-94` (rama activa no
       Google): `chromium/product_logo_{16,24,64,128}.png` →
       `kuruf/product_logo_{16,24,64,128}.png` (existen en
       `theme/chrome/app/theme/kuruf/`).
     - `chrome/app/theme/theme_resources.grd:282-284` (rama activa
       `not _google_chrome`): `chromium/webstore_icon{,_16,_32}.png` →
       `kuruf/webstore_icon{,_16,_32}.png` (en `default_100_percent/kuruf/` y
       `default_200_percent/kuruf/`).
     - `components/resources/version_ui_scaled_resources.grdp:17-19` (rama
       activa no Google/no CFT): `chromium/{product_logo,product_logo_white,favicon_product}.png`
       → `kuruf/...` (en `components/resources/default_{100,200}_percent/kuruf/`).
     Las ramas inactivas (`_is_chrome_for_testing_branded`, `is_chromeos`,
     `_google_chrome`, updater) **no** se tocan.
   - **Verifica** la lista embebida de 252 archivos requeridos (con
     `archivo:línea` de Chromium 159), las entradas de `resource_ids.spec`,
     que los parches de texto están aplicados y que los `.ico` que citan los
     `.rc` existen. Si falta algo: error claro y salida 1.
   - `--check` no escribe: comprueba que el overlay está completo (88 archivos),
     que `<src>` ya tiene todos los archivos requeridos, el spec parcheado y
     los parches de texto aplicados. También valida que el `BRANDING` instalado
     sea ASCII y `CLAVE=VALOR` sin comentarios ni líneas vacías
     (`chrome/installer/linux/common/installer.py:491-494`, `parse_simple`, no
     ignora `#` ni líneas en blanco).

3. **`gn gen` + `autoninja`** (orquestador). El resumen de `apply-branding.py`
   es solo ASCII para consolas Windows.

### Flujo `mini_installer` en Windows (tag 159.0.8154.112)

- `//chrome/installer/util:strings` → `generate_strings`
  (`chrome/installer/util/BUILD.gn:222-243`): `grdfile_name =
  "kuruf_strings"`, `branding = "kuruf"`, 81 `.xtb` esperados en
  `chrome/app/resources/kuruf_strings_<locale>.xtb` (generados) y `-b kuruf`
  (resuelto por el alias de `create_string_rc.py`).
- `chrome/installer/setup/BUILD.gn:56`: `kuruf_behaviors.cc` (copiado del
  overlay). `setup.rc`/`setup_exe_version` usan `BRANDING` y su propio
  `setup.ico` (ver límites).
- `chrome/installer/mini_installer/BUILD.gn:177`:
  `--distribution=_${branding_path_product}` → `_kuruf`. En
  `chrome/tools/build/win/create_installer_archive.py:152-160` se quita el
  `_`, se pasa a mayúsculas y se hace `config.has_section("KURUF")` sobre
  `chrome/installer/mini_installer/chrome.release`. Esa sección no existe (igual
  que tampoco existe `[CHROMIUM]`; solo hay `[GENERAL]`, `[HIDPI]`, `[FFMPEG]`,
  `[TOUCH]`, `[GOOGLE_CHROME]`, `[SNAPSHOTBLOB]`, `[DXC]`), así que se omite
  igual que en un build stock de Chromium con `_chromium`. **No hace falta
  parchear `chrome.release` ni el BUILD.gn**; añadir `[KURUF]` con archivos de
  Google sería incorrecto.
- `chrome/app/chrome_exe.rc` y `chrome/app/chrome_dll.rc`: parcheados a
  `theme\kuruf\win\*.ico` (más `chrome_exe_version`/`chrome_dll_version`, que
  usan `branding_file_path`).

## Recursos que espera Chromium 159

Todos los PNG son RGBA 8 bits y pequeños; los `.ico` son multirresolución
(16/24/32/48 en DIB + 64/128/256 en PNG). Los SVG de `product_logo*` y los
wordmarks son estáticos (sin animación).

### `theme/chrome/app/theme/kuruf/` (se copia a `<src>/chrome/app/theme/kuruf/`)

- `BRANDING` — ASCII, sin comentarios ni líneas vacías (10 claves).
- `product_logo_16.png`, `product_logo_22_mono.png`, `product_logo_24.png`,
  `product_logo_32.png`, `product_logo_48.png`, `product_logo_64.png`,
  `product_logo_128.png`, `product_logo_256.png` — escudo Kürüf (los tamaños
  16/32/48/128/256 son los PNG de `icons/`; 22_mono es silueta monocroma).
- `product_logo.svg` y `product_logo_animation.svg` — copia estática de
  `icons/kuruf.svg` (Chromium solo exige que existan como BINDATA).
- `linux/product_logo_24.png`, `linux/product_logo_32.xpm`,
  `linux/product_logo_48.png`, `linux/product_logo_64.png`,
  `linux/product_logo_128.png`, `linux/product_logo_256.png` — XPM 32×32 con
  paleta cuantizada (6 colores).
- `linux/product_logo_{24,48,64,128,256}_{beta,dev,canary}.png` — copias del
  icono base (solo se usan si `is_chrome_branded=true`; no activo).
- `win/chromium.ico`, `win/chromium_doc.ico`, `win/chromium_pdf.ico`,
  `win/app_list.ico`, `win/incognito.ico`, `win/isolated.ico`,
  `win/omnibox_everywhere.ico` — mismo ICO Kürüf multirresolución; consumidos
  por `chrome_exe.rc`/`chrome_dll.rc` tras el parche.
- `win/tiles/Logo.png` (600×600), `SmallLogo.png` (176×176) — icono centrado
  sobre fondo transparente, como en Chromium 159 (no 310×310/44×44: esos no
  son los tamaños reales de `chrome/app/theme/chromium/win/tiles/`).
- `win/tiles/{Logo,SmallLogo}{Beta,Canary,Dev}.png` — copias de los tiles
  base (solo `is_chrome_branded`).

### `theme/chrome/app/theme/default_100_percent/kuruf/`

- `favicon_password_manager.png`, `favicon_chrome_password_manager.png`
  (16×16).
- `product_logo_16.png` (16×16), `product_logo_32.png` (32×32).
- `product_logo_32_{beta,dev,canary}.png` — copias del icono base.
- `product_logo_name_22.png` y `product_logo_name_22_white.png` — wordmark
  75×22: icono 22×22 + texto «Kürüf» (Segoe UI Bold) oscuro / blanco, dibujado
  con System.Drawing; si no hay PowerShell queda solo el icono.
- `product_logo_enterprise.png` y `product_logo_enterprise_white.png` —
  placeholder con el mismo wordmark (solo rama `_google_chrome` inactiva).
- `shared_tab_groups_dark.png` y `shared_tab_groups_light.png` — banners
  placeholder 512×192 (solo rama `_google_chrome` inactiva).
- `webstore_icon.png` (256×256), `webstore_icon_16.png`, `webstore_icon_32.png`
  — consumidos por `theme_resources.grd:282-284` tras el parche a `kuruf/...`.
- `linux/product_logo_16.png`, `linux/product_logo_32.png` — usados por el
  instalador Linux y por `theme_resources.grd` en `is_linux`.
- `linux/product_logo_{16,32}_{beta,dev,canary}.png` — copias del icono base
  (solo `is_chrome_branded`).

### `theme/chrome/app/theme/default_200_percent/kuruf/` (HiDPI opcional)

`favicon_password_manager.png` (32), `product_logo_16.png` (32),
`product_logo_32.png` (64), `product_logo_name_22.png` y
`product_logo_name_22_white.png` (145×44), `webstore_icon.png` (512),
`webstore_icon_16.png` (32), `webstore_icon_32.png` (64). Si faltaran, grit
usaría el 1x (`fallback_to_low_resolution="true"` en `theme_resources.grd:24`).

### `theme/components/resources/default_100_percent/kuruf/` y `default_200_percent/kuruf/`

- `product_logo.png` (1x 107×32, 2x 210×64) — wordmark icono + «Kürüf» oscuro.
- `product_logo_white.png` (1x 107×32, 2x 210×64) — wordmark blanco.
- `favicon_product.png` (1x 16×16, 2x 32×32) — favicon Kürüf.
  En Chromium los originales miden 171×32 / 342×64 (1x/2x) y 16/32; se conserva
  la altura y el wordmark Kürüf es más estrecho. Los consume
  `components/resources/version_ui_scaled_resources.grdp:17-19` (vía
  `components/resources/components_scaled_resources.grd:20`) tras el parche.

### Otros archivos con nombre de producto (generados/copiados por `apply-branding.py`)

- `chrome/app/kuruf_strings.grd` + `chrome/app/resources/kuruf_strings_<81
  locales>.xtb`.
- `components/components_kuruf_strings.grd` +
  `components/strings/components_kuruf_strings_<81 locales>.xtb`.
- `chrome/installer/setup/kuruf_behaviors.cc`.
- `components/vector_icons/kuruf/product.icon` y `product_refresh.icon`.

### Archivos existentes de Chromium que `apply-branding.py` modifica (7)

1. `tools/gritsettings/resource_ids.spec` (2 entradas + `join` 2→3 en dos
   entradas; ver arriba).
2. `base/i18n/win/embedded_i18n/create_string_rc.py` (alias `kuruf` →
   `chromium`).
3. `chrome/app/chrome_exe.rc` (`theme\chromium\win\` → `theme\kuruf\win\`).
4. `chrome/app/chrome_dll.rc` (ídem).
5. `chrome/app/theme/chrome_unscaled_resources.grd` (4 logos de shortcuts).
6. `chrome/app/theme/theme_resources.grd` (3 iconos de Web Store).
7. `components/resources/version_ui_scaled_resources.grdp` (3 logos de
   `chrome://version`).

## Referencias encontradas en Chromium 159.0.8154.112

Búsqueda en el tag `159.0.8154.112` (árbol completo, `git grep` de
`branding_path_component|branding_path_product|branding_file_path`; 100
coincidencias). Las rutas de `chrome/app/theme/...` son relativas a
`chrome/app/theme/` salvo que se indique otra cosa.

- `build/config/chrome_build.gni:91,94,96,98,100-104,110` — declara
  `branding_path_component`, `branding_path_product` y `branding_file_path`
  (por defecto `chromium`).
- `branding_file_path` (solo exige que exista `BRANDING`):
  `base/version_info/BUILD.gn:44`, `build/util/branding.gni:29,34`,
  `chrome/browser/version/BUILD.gn:6,23`, `chrome/common/BUILD.gn:450`,
  `chrome/process_version_rc_template.gni:46`,
  `chrome/installer/linux/BUILD.gn:466`, `remoting/host/BUILD.gn:63`.
- `chrome/BUILD.gn:706,711` — `kuruf/mac/app.icns` y `kuruf/mac/Assets.car`
  (solo `is_mac`; **no aplica**, macOS no soportado).
- `chrome/BUILD.gn:1124` — `default_100_percent/kuruf/product_logo_32.png`
  (mac).
- `chrome/BUILD.gn:1738-1739,1745-1750` — `kuruf/win/tiles/{Logo,SmallLogo}.png`
  y variantes Beta/Canary/Dev (estas solo si `is_chrome_branded`).
- `chrome/BUILD.gn:2060,2064` — `kuruf/linux/product_logo_48.png` (Linux) y
  `kuruf/product_logo_48.png` (resto).
- `chrome/app/BUILD.gn:145` — `source = "${branding_path_product}_strings.grd"`
  → `chrome/app/kuruf_strings.grd`.
- `chrome/app/theme/chrome_unscaled_resources.grd:19-21` —
  `kuruf/linux/product_logo_{64,128,256}.png` (Linux).
- `chrome/app/theme/chrome_unscaled_resources.grd:24-26` —
  `kuruf/product_logo_{64,128,256}.png` (no Linux).
- `chrome/app/theme/chrome_unscaled_resources.grd:35` —
  `kuruf/product_logo_22_mono.png` (macOS).
- `chrome/app/theme/chrome_unscaled_resources.grd:41-57` — rama
  `_google_chrome` (no activa; `chrome_logo*.svg`, `google_password_manager*`,
  `chromeos/...`).
- `chrome/app/theme/chrome_unscaled_resources.grd:87-88` — `kuruf/product_logo.svg`
  y `kuruf/product_logo_animation.svg` (activos en build no Google).
- `chrome/app/theme/chrome_unscaled_resources.grd:101-104` —
  `kuruf/chromeos/...` (solo `is_chromeos`; no aplica).
- `chrome/app/theme/theme_resources.grd:135,143` —
  `default_100_percent/kuruf/favicon_chrome_password_manager.png` (rama
  `_google_chrome`) y `.../favicon_password_manager.png` (activa).
- `chrome/app/theme/theme_resources.grd:151` —
  `default_100_percent/kuruf/product_logo_32.png`.
- `chrome/app/theme/theme_resources.grd:159-161,164-166,169` —
  `default_100_percent/kuruf/linux/product_logo_{16,32_beta,32_dev}.png` y
  `default_100_percent/kuruf/product_logo_{16,32_beta,32_dev,32_canary}.png`.
- `chrome/app/theme/theme_resources.grd:171-172,174-175,230-231` —
  `product_logo_name_22{,_white}.png`, `product_logo_enterprise{,_white}.png`,
  `shared_tab_groups_{dark,light}.png` (las dos últimas solo `_google_chrome`).
- `chrome/app/theme/theme_resources.grd:180,183,192-193` —
  `default_100_percent/kuruf/linux/product_logo_16.png`,
  `.../product_logo_16.png`, `.../product_logo_name_22{,_white}.png`.
- `chrome/installer/linux/BUILD.gn:341,351,353,404-437` — `branding_dir`,
  `branding_dir_100` y `theme_files`: `BRANDING`,
  `kuruf/linux/product_logo_{24,48,64,128,256}.png`,
  `default_100_percent/kuruf/linux/product_logo_{16,32}.png` y variantes
  `*_{beta,dev,canary}` (estas solo si `is_chrome_branded`).
- `chrome/installer/linux/BUILD.gn:466,591,629,663,713` — `-d <branding>` a los
  scripts de empaquetado deb/rpm/flatpak/snap.
- `chrome/installer/mini_installer/BUILD.gn:177` —
  `--distribution=_${branding_path_product}` (`_kuruf`; sin sección `[KURUF]`
  en `chrome.release`, igual que `_chromium`: se omite, no falla).
- `chrome/installer/setup/BUILD.gn:56` —
  `${branding_path_product}_behaviors.cc` → `kuruf_behaviors.cc` (Windows).
- `chrome/installer/util/BUILD.gn:231,242` — `grdfile_name =
  "${branding_path_product}_strings"` y `branding = branding_path_product`
  (`-b kuruf`, resuelto por el alias de `create_string_rc.py`).
- `chrome/installer/util/prebuild/create_installer_string_rc.py:45-94` —
  `MODE_SPECIFIC_STRINGS` solo define `google_chrome` y `chromium` (por eso el
  alias `kuruf` → `chromium`).
- `components/strings/BUILD.gn:116,119` —
  `components_${branding_path_product}_strings.grd` y
  `components_kuruf_strings_<locale>.xtb`.
- `components/vector_icons/BUILD.gn:18-19` —
  `${branding_path_component}/{product,product_refresh}.icon`.
- `tools/grit/grit_args.gni:48` — pasa `branding_path_component=kuruf` como
  variable de entorno a grit.
- `tools/gritsettings/resource_ids.spec:38-43,49,1238-1249` — registro de IDs
  de Grit: entradas de `chromium_strings`/`google_chrome_strings` (mismo id) y
  `"join": 2` en `chrome/app/generated_resources.grd:49` y
  `components/components_locale_settings.grd:1247`. Al añadir los `.grd` de
  Kuruf hay que insertar 2 entradas y subir ambos `join` a 3
  (`tools/grit/grit/node/misc.py:706-724`). Lo hace `apply-branding.py`.
- `ios/chrome/app/strings/BUILD.gn:26,29`,
  `ios/chrome/open_extension/strings/BUILD.gn:9,12`,
  `ios/chrome/share_extension/strings/BUILD.gn:27,30` — `ios_*_kuruf_strings.grd`
  (solo iOS; no aplica).

## Rutas fijas «chromium»: qué se parchea y qué queda

### Activas en Windows/Linux y reescritas por `apply-branding.py`

- `chrome/app/chrome_exe.rc:59,78-83` — `theme\\chromium\\win\\{chromium,app_list,incognito,chromium_doc,chromium_pdf,isolated,omnibox_everywhere}.ico`
  → `theme\\kuruf\\win\\...` (icono de `chrome.exe` y recursos asociados).
- `chrome/app/chrome_dll.rc:177` — `theme\chromium\win\chromium.ico` →
  `theme\kuruf\win\chromium.ico` (icono de `chrome.dll`).
- `chrome/app/theme/chrome_unscaled_resources.grd:91-94` —
  `IDR_PRODUCT_LOGO_{16,24,64,128}_SHORTCUTS` → `kuruf/product_logo_*.png`.
- `chrome/app/theme/theme_resources.grd:282-284` — `IDR_WEBSTORE_ICON{,_16,_32}`
  → `kuruf/webstore_icon*.png` (rama `not _google_chrome`).
- `components/resources/version_ui_scaled_resources.grdp:17-19` (incluido por
  `components/resources/components_scaled_resources.grd:20`) —
  `IDR_PRODUCT_LOGO`, `IDR_PRODUCT_LOGO_WHITE`, `IDR_PRODUCT_FAVICON` →
  `kuruf/{product_logo,product_logo_white,favicon_product}.png`.

### Fijas que quedan (inactivas con nuestros args, o no son rutas de recurso)

- `chrome/app/theme/chrome_unscaled_resources.grd:79-80` — `chromium/product_logo.svg`
  y `product_logo_animation.svg` solo en la rama
  `_is_chrome_for_testing_branded` (inactiva; `is_chrome_for_testing=false`).
- `chrome/app/theme/chrome_unscaled_resources.grd:146` —
  `chromium/chromeos/crosh_app_icon_256.png` (solo `is_chromeos`).
- `chrome/app/theme/theme_resources.grd:140,188-189` —
  `chromium/{favicon_password_manager,product_logo_name_22,product_logo_name_22_white}.png`
  solo en la rama `_is_chrome_for_testing_branded` (inactiva).
- `chrome/app/theme/theme_resources.grd:135,174-175,230-231` y
  `chrome/app/theme/chrome_unscaled_resources.grd:41-57` — ramas
  `_google_chrome` (inactivas; `google_chrome/...`).
- `chrome/updater/branding.gni:22` — `updater_app_icon_path =
  "//chrome/app/theme/chromium/mac/app.icns"` y nombres «Chromium» fijos;
  `chrome/enterprise_companion/branding.gni` — nombres «Chromium» fijos. No
  aplican con `enable_updater=false` / `enable_platform_experience=false`
  (args de Kürüf).
- `chrome/app/chrome_exe.rc:32` — `IDENTITY LIMITEDACCESSFEATURE
  {L"chromium_b06a12530me7r"}`: identidad de la app, no un recurso visual; se
  deja intacta a propósito.
- Iconos locales que **no** son rutas `theme/chromium` y no se tocan:
  `chrome/installer/setup/setup.rc:57` (`setup.ico`),
  `chrome/installer/mini_installer/mini_installer.rc:32` (`mini_installer.ico`)
  y `chrome/browser/web_applications/chrome_pwa_launcher/chrome_pwa_launcher_exe.rc:6`
  (`chrome_pwa_launcher.ico`, rama no Google). Son iconos propios de cada
  binario (genéricos, no el logo de Chromium vía `theme/chromium`); si se
  quieren con logo Kürüf habría que añadir recursos y parchear esos `.rc`.
- `tools/mac/icons/compile_car.py:19` — herramienta macOS, no build Win/Linux.

## Decisiones y límites

- **macOS:** no soportado. No se generan `mac/app.icns` ni `mac/Assets.car`
  (placeholders falsos romperían el build de Mac); `apply-branding.py` los
  lista como «no aplica».
- **ChromeOS / iOS:** no aplican; sus rutas (`chromeos/...`,
  `ios_*_kuruf_strings.grd`) no se generan y se documentan como no aplicables.
- **`is_chrome_branded`:** no se activa. Las ramas `_google_chrome` (iconos
  `chrome_logo*.svg`, `gshield.svg`, `product_logo_enterprise*`,
  `shared_tab_groups_*`, etc.) quedan inactivas; los archivos que el usuario
  pidió para esas ramas se incluyen como placeholders pequeños, pero activar
  `is_chrome_branded=true` con `branding_path_component="kuruf"` exigiría más
  recursos solo-Google y no está soportado.
- **Variantes beta/dev/canary:** copias idénticas del icono base (permitido;
  no hay tinte por canal). Los tiles Beta/Canary/Dev también son copias.
- **Tiles Windows:** 600×600 y 176×176, como los archivos reales de
  `chrome/app/theme/chromium/win/tiles/` en 159 (no 310×310/44×44).
- **Wordmark:** `product_logo_name_22{,_white}.png` (75×22 / 145×44),
  `product_logo_enterprise*` y `components/resources/.../product_logo{,_white}.png`
  (107×32 / 210×64) usan System.Drawing (PowerShell) para dibujar «Kürüf»;
  `generate-branding.py` degrada a solo-icono si no hay System.Drawing.
- **Strings:** `chrome/app/kuruf_strings.grd` y
  `components/components_kuruf_strings.grd` se generan desde los
  `*_chromium_strings.grd` reales sustituyendo solo texto visible; los 81
  `.xtb` por juego se copian de los `*_chromium_strings_<locale>.xtb`
  sustituyendo también solo texto (los `.grd` apuntan a los nuevos `.xtb`).
  Limitación: las traducciones existentes son las de Chromium y la
  sustitución en `.xtb` es mecánica (revisión legal/lingüística pendiente; en
  algunos idiomas la atribución al proyecto Chromium puede quedar sustituida).
  Los `.sha1` de `chromium_strings_grd/` no se copian (no los referencia el
  `.grd`).
- **Instalador Windows:** resuelto por el alias `kuruf` → `chromium` en
  `base/i18n/win/embedded_i18n/create_string_rc.py` (probado ejecutando el
  script real con `-b kuruf` y `-b chromium`: salida idéntica). `chrome.release`
  no necesita `[KURUF]` (ver flujo `mini_installer`). Pendiente de confirmar
  con `gn gen`/`autoninja` reales.
- **Instalador Linux:** `installer.py` solo trata especial `google_chrome`;
  con `kuruf` usa la rama genérica `chromium` y lee `installer/theme/BRANDING`
  con `parse_simple` (por eso el `BRANDING` instalable no lleva comentarios ni
  líneas vacías). deb/rpm/flatpak deberían funcionar; snap no:
  `chrome/installer/linux/snap/build.py:37-39,57-59` hace `assert branding ==
  "google_chrome"` si no es `chromium` (no activo por defecto).
- **mini_installer:** `--distribution=_kuruf` no tiene sección `[KURUF]` en
  `chrome/installer/mini_installer/chrome.release` y no hace falta (igual que
  `_chromium`; `create_installer_archive.py:152-160` omite la sección si no
  existe). No se ha ejecutado un build real.
- **Parches de texto:** `apply-branding.py` modifica 7 archivos existentes de
  Chromium (6 parches de texto + `resource_ids.spec`). No son parches C++:
  son reemplazos de texto exactos, idempotentes, que fallan con error claro si
  el patrón no aparece. `--check` verifica que están aplicados.

## Verificación y pendientes

Hecho y comprobado:

- `python chromium/overlay/tools/generate-branding.py` regenera los 84
  archivos binarios/gráficos de `theme/` de forma determinista (88 archivos en
  total con `BRANDING`, `kuruf_behaviors.cc` y los dos `.icon`; 341 KiB).
  Regenerado en un directorio temporal: 84/84 archivos con bytes idénticos.
- `scripts/apply-branding.py` probado con un árbol falso que usa archivos
  reales del tag 159.0.8154.112 (`chromium_strings.grd`,
  `components_chromium_strings.grd`, `resource_ids.spec`, los 3 `.grd`/`.grdp`
  con rutas fijas, `chrome_exe.rc`, `chrome_dll.rc`, `create_string_rc.py`,
  `create_installer_string_rc.py`) y `.xtb` mínimos:
  - En árbol limpio: copia 88 archivos, genera 164 (2 `.grd` + 162 `.xtb`),
    actualiza `resource_ids.spec` y parchea 6 archivos existentes (13 cambios);
    valida 252 archivos requeridos.
  - `--check` falla en árbol limpio sin escribir; pasa tras aplicar; detecta
    archivos borrados (incluidos los `components/resources/.../product_logo.png`
    nuevos y los `.ico` que citan los `.rc`), parches revertidos y el spec sin
    parchear; reaplicar restaura.
  - Idempotencia: segunda ejecución no cambia ningún byte ni duplica el alias
    o las entradas del spec.
  - Si falta un patrón esperado (ancla ausente en un `.grd`, `.rc` o
    `create_string_rc.py`), sale con error claro y exit 1 **sin escribir nada**.
  - Salida 100 % ASCII, sin `__pycache__`; el script es ASCII.
- `create_string_rc.py` parcheado ejecutado de verdad con `-b kuruf` sobre el
  árbol falso (con `PYTHONPATH` a `tools/grit` de Chromium): rc=0, y el
  header/rc generados son idénticos a los de `-b chromium`.
- `resource_ids.spec` parcheado por `apply-branding.py` pasado por
  `python tools/grit/grit.py update_resource_ids` de Chromium 159 en una copia:
  salida 0 y mismos IDs de inicio que el spec original.
- Barrido completo del tag (todos los `.gn`, `.gni`, `.grd`, `.grdp`, `.rc`,
  `.py`, `.sh`, etc. presentes; 100 coincidencias de las variables de branding
  y búsqueda de `chromium/` y `theme\chromium` en `.grd`/`.grdp`/`.rc`): no
  queda ninguna otra referencia activa a `chromium/` o `theme\chromium\` en
  recursos compilados en Windows/Linux con nuestros args; las inactivas están
  listadas arriba.

Pendiente (requiere build real, no hecho aquí):

- `gn gen out/kuruf` y `autoninja -C out/kuruf mini_installer` (Windows,
  `target_os="win"`, `target_cpu="x64"`) y `chrome` en Linux: confirmar que no
  falta ninguna ruta no detectada, que Grit acepta los `.grd`/`.xtb` y que los
  parches de texto encajan con el árbol real (ya se probaron contra los
  archivos reales del tag en el árbol falso).
- Verificar en ejecución que los textos visibles salen como «Kürüf», que
  `BRANDING` alimenta versión/instalador y que `chrome.exe`/`chrome.dll`/
  `setup.exe`/`mini_installer.exe` se generan y funcionan.
- Confirmar que el icono de `chrome.exe`/`chrome.dll` es el Kürüf (debería, tras
  parchear los `.rc`); `setup.exe`, `mini_installer.exe` y
  `chrome_pwa_launcher.exe` usan iconos locales propios (no parcheados).
- Snap Linux sigue sin soportar `-d kuruf` (no activo por defecto).

## Cómo se conecta con el resto de Kürüf

1. **Escudo (fase 1):** el motor Rust (`kuruf-engine` + `kuruf-proxy`,
   agente E) escucha en `127.0.0.1:8787` como proxy MITM local. El navegador se
   lanza apuntando a él:

   ```sh
   chrome --proxy-server=http://127.0.0.1:8787 \
          --proxy-bypass-list="localhost;127.0.0.1;[::1]" \
          --user-data-dir="$HOME/.local/share/kuruf/profile"
   ```

   La vía persistente es `policies/policies.json` (`ProxySettings`). El proxy
   inyecta cosmética/scriptlets y aplica privacidad/bloqueo. Limitación
   conocida: solo cubre lo que pasa por HTTP/HTTPS vía proxy; WebRTC/UDP y
   conexiones directas de otros procesos no pasan por él (la política
   `WebRtcIPHandling` mitiga la fuga UDP).
2. **Integración FFI (futura, fase 2):** `kuruf-ffi` expondrá el escudo al
   proceso del navegador para bloquear en red sin proxy MITM. Requerirá
   parches C++ propios (p. ej. en `net::URLRequest`/`NetworkService` o en la
   capa de red), que deberán verificarse con `git apply --check` contra el tag
   159.0.8154.112 y compilarse antes de entrar al repo. **Hoy no existe
   ninguno.**
3. **UI propia en Rust (futura, fase 3):** `kuruf-ui` (egui) sustituirá la UI
   de Chromium. Fase 1 de UI: overlay visual sobre la UI de Chromium (marca +
   recursos, ya conectado con `apply-branding.py`); fase 2: integrar la UI Rust
   en el proceso del navegador vía `kuruf-ffi`. Nada de esto está implementado
   todavía.

## Verificación del repo

```powershell
python scripts/verify-fork.py          # o: powershell -NoProfile -File scripts/verify-fork.ps1
```

Comprueba, entre otras cosas: SHA-256 del vendor, `series`, existencia y
sintaxis básica de `args.gn` (incluidos los tres args de branding), presencia
de iconos/`.desktop`/`BRANDING`, validez JSON de las políticas, coherencia de
las claves de política y que el directorio de marca del overlay tiene archivos.
Lo que **no** puede verificar: que `gn gen`/`autoninja` completen, el tamaño
final del binario o el comportamiento en tiempo de ejecución.
