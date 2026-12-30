# Kürüf

> **El viento no deja rastro.**
> *Kürüf* es la palabra mapudungun para «viento». Un navegador privado, rápido y
> ligero: un **fork des-Googlificado de Chromium** con el **escudo
> antiadblock/anti-rastreo, la privacidad, el portero, la CLI y la interfaz
> escritos en Rust**.

Kürüf no es un envoltorio de Chrome ni una extensión: es un proyecto propio que
combina el núcleo web de Chromium (Blink, V8, red, **extensiones MV2/MV3**) con un
escudo nativo en Rust compatible con la sintaxis y las listas de uBlock Origin.

- **Sin Google**: ni Safe Browsing, ni sync, ni telemetría, ni updater de componentes,
  ni field trials, ni dominios de Google en el binario (capa ungoogled-chromium).
- **Sin telemetría de Kürüf**: ni la UI, ni la CLI, ni el proxy llaman a casa.
- **Privacidad por defecto**: GPC (`Sec-GPC: 1`), parámetros de rastreo fuera,
  Referer recortado, client hints minimizados, hardening JS, rastreadores bloqueados
  desde el primer arranque.
- **Más ligero que Chromium original**: sin NaCl, remoting, crashpad,
  símbolos, PGO de Google, idiomas de más, componentes innecesarios; UI en Rust
  (egui) en lugar de capas web pesadas. Se conservan DRM (Widevine), WebGL por
  software, extensiones, PDF, impresión y códecs H.264/AAC/MP4.
- **Extensiones**: el subsistema completo de extensiones de Chromium sigue activo.
  El escudo de Kürüf no es una extensión: vive dentro del navegador.

## Estado (v0.1 — fundación completa)

| Pieza | Estado |
|---|---|
| `kuruf-resources` — 17 scriptlets JS propios + recursos neutered | ✅ compilado y testeado |
| `kuruf-adblock` — motor uBO-like (red indexada, cosmética, procedurales, scriptlets, HTML filters, matriz dinámica, `$removeparam`, `$csp`, `$redirect`, `$badfilter`, `$important`, `$domain`, `psl`) | ✅ compilado y testeado |
| `kuruf-privacy` — GPC/DNT, Referer, parámetros, client hints, HTTPS, hardening JS | ✅ compilado y testeado |
| `kuruf-config` — TOML, defaults privados, validación, rutas | ✅ compilado y testeado |
| `kuruf-lists` — catálogo de 11 listas, lista interna propia, caché SHA-256, descarga | ✅ compilado y testeado |
| `kuruf-engine` — `Shield` (API única, estadísticas, plan de inyección) | ✅ compilado y testeado |
| `kuruf-proxy` — proxy local HTTP/HTTPS MITM (CA propio, hojas por host, WebSockets, inyección CSS/JS, CSP, `$redirect`, endpoint local `/__kuruf/stats`) | ✅ funcional y probado en real |
| `kuruf-ffi` — ABI C/JSON para incrustar el escudo en el fork (`include/kuruf.h`) | ✅ compilado y testeado |
| `kuruf-cli` — `kuruf check / cosmetic / lists / proxy / config / version` | ✅ funcional |
| `kuruf-ui` — interfaz en Rust/egui **0.38** con diseño moderno tipo Brave: pestañas compactas, omnibox en píldora con badge del escudo, nueva pestaña con aurora/tiles/estadísticas/«Acerca de Kürüf», panel del escudo, ajustes en 6 secciones, historial, marcadores, temas | ✅ 48 tests, compilado |
| `chromium/` — vendor de ungoogled-chromium 159.0.8154.112-1 (107 parches), `args.gn` (46 flags verificados), overlay de marca, scripts de build, verificador offline | ✅ capa reproducible verificada; ⏳ compilar en una máquina/nube con Windows o Linux (ver `docs/CLOUD_BUILD.md`) |
| Integración UI Rust dentro del proceso de Chromium (FFI + host C++) | ⏳ fase 2 (diseñada en `docs/CHROMIUM_FORK.md`) |
| **Kürüf Android** (todo Rust + Android System WebView) | ⏳ siguiente fase — diseño en `docs/ANDROID.md` |

> **Honestidad**: compilar Chromium entero no se puede en la máquina de desarrollo
> (sin Visual Studio, ~8 GB de RAM). Lo que ya funciona **hoy** es todo el escudo en
> Rust y el portero local, que aplica bloqueo, privacidad, cosmética y scriptlets a
> **cualquier Chromium** (incluido el fork cuando se compile). El fork queda listo
> para compilar con los scripts incluidos en una VM de la nube (~€2–7 según proveedor).

## Arquitectura en 30 segundos

```
Fork de Chromium (C++): Blink · V8 · Red · Extensiones · Sandbox
        │  (fase 2: network service ──► kuruf-ffi)
        ▼
kuruf-proxy (Rust, tokio, MITM local)  ──►  kuruf-engine (Shield)
                                               ├─ kuruf-privacy
                                               ├─ kuruf-adblock ──► kuruf-resources
                                               ├─ kuruf-config
                                               └─ kuruf-lists
kuruf-ui (Rust, egui, estilo Brave)  ·  kuruf-cli (Rust)  ·  kuruf-ffi (ABI C/JSON)
```

Más detalle en [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) y
[`docs/CHROMIUM_FORK.md`](docs/CHROMIUM_FORK.md).

## Inicio rápido (Windows, PowerShell)

Requisitos: Rust estable (`%USERPROFILE%\.cargo\bin`), y para TLS `gcc` (WinLibs
MINGW64; en esta máquina se instaló con `scoop install mingw-winlibs`).

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\Users\Isban\scoop\apps\mingw-winlibs\current\bin;$env:Path"
cd kuruf

# Compilar y probar todo el workspace
cargo test --workspace

# Descargar las listas de filtros activas (uBO, EasyList, EasyPrivacy, …)
cargo run -p kuruf-cli -- lists update

# Probar el escudo contra URLs
cargo run -p kuruf-cli -- check "https://www.google-analytics.com/analytics.js" --doc "https://example.com/" --type script
cargo run -p kuruf-cli -- cosmetic "https://example.com/"

# Lanzar el portero local (HTTP + HTTPS MITM)
cargo run -p kuruf-cli -- proxy

# Abrir la interfaz Kürüf (egui, estilo Brave)
cargo run -p kuruf-ui --release
```

### Usar el escudo Kürüf con Chromium hoy mismo

```powershell
# 1) Arranca el portero (escucha en 127.0.0.1:8787, carga listas cacheadas y genera su CA local)
cargo run -p kuruf-cli -- proxy

# 2) Lanza Chromium/Chrome/Edge apuntando al portero. Confía en el CA local:
#    opción A (recomendada): instalar el CA en tu almacén de usuario
#      certutil -user -addstore Root "$env:APPDATA\Kuruf\ca\ca.pem"
#    opción B: lanzar Chromium con el SPKI del CA (lo imprime el portero al arrancar)
chrome.exe --proxy-server="http://127.0.0.1:8787" `
  --ignore-certificate-errors-spki-list="<spki_sha256_base64>" `
  --user-data-dir="$env:TEMP\kuruf-profile"
```

Probado de extremo a extremo con `curl` a través del portero:
- `https://example.com/` (MITM): HTML con `<style id="kuruf-cosmetic">` y `<script id="kuruf-shield">` inyectados.
- `https://www.google-analytics.com/analytics.js`: **bloqueado (204)**.
- `https://httpbin.org/get?utm_source=x&keep=1`: llega como `?keep=1`, con `Sec-GPC: 1` añadido.
- `http://127.0.0.1:8787/__kuruf/stats`: JSON con las estadísticas del escudo (para la página de inicio/UI).

### Interfaz Rust (egui) — estilo Brave

```powershell
cargo run -p kuruf-ui --release
```

La shell de Kürüf incluye: tira de pestañas compacta con iconos locales, barra con
omnibox en píldora y badge del escudo (contador de bloqueos), página de nueva pestaña
con fondo aurora, buscador DuckDuckGo, accesos tipo tiles, tarjeta de estadísticas
(bloqueos reales + ancho de banda y tiempo **estimados**) y tarjeta «Acerca de Kürüf»;
panel del escudo (sitio de confianza, listas, reglas dinámicas, actualizar), ajustes
en 6 secciones (Privacidad, Filtros, Listas, Proxy, General, Acerca de), historial y
temas `kuruf-dark` / `kuruf-light`. Todo en español, sin red implícita.

## CLI `kuruf`

| Comando | Qué hace |
|---|---|
| `kuruf check [--list ID=RUTA]… [--doc URL] [--type TIPO] [--header …] [--dynamic REGLAS] [--trust HOST] [--json] URL…` | Evalúa peticiones contra el escudo y explica qué filtro actuó |
| `kuruf cosmetic [--js] [--json] URL` | Muestra el CSS/JS que se inyectaría en la página |
| `kuruf lists list\|update [--only ID]…\|status\|path\|enable ID\|disable ID` | Catálogo, descarga, estado y activación de listas |
| `kuruf proxy [--listen ADDR] [--no-cosmetics] [--no-scriptlets] [--ca-dir DIR]` | Lanza el portero local HTTP/HTTPS con MITM e inyección |
| `kuruf config path\|init\|show\|validate` | Gestión de la configuración TOML |
| `kuruf version` | Versión y licencia |

Listas activas por defecto: `kuruf-internal` (propia), uBO filters/privacy/badware/
quick-fixes/unbreak, EasyList, EasyPrivacy y Peter Lowe. `urlhaus` (~40 MB) está en el
catálogo pero desactivada por defecto por ligereza (`kuruf lists enable urlhaus`).

## Configuración

Archivo TOML en `%APPDATA%\Kuruf\config.toml` (Linux: `~/.local/share/kuruf/`,
macOS: `~/Library/Application Support/Kuruf/`; se puede cambiar con `KURUF_DATA_DIR`
o `--config RUTA`). Todo tiene valores por defecto privados; `kuruf config show`
muestra la configuración efectiva. Secciones: `[general]`, `[privacy]`, `[filters]`,
`[lists]`, `[proxy]`, `[storage]`.

## Compilar el fork de Chromium

- **Linux**: `scripts/build-chromium.sh` — Hetzner CCX43 (~€1,5–1,8) o créditos
  gratuitos. Ver [`docs/CLOUD_BUILD.md`](docs/CLOUD_BUILD.md).
- **Windows**: `scripts/build-chromium.ps1` — en una VM Windows Server 2022
  (16 vCPU / 64 GB). Opciones recomendadas en [`docs/CLOUD_BUILD.md`](docs/CLOUD_BUILD.md):
  - **Vultr** `vc2-16c-64gb` + Windows Server 2022 Standard (imagen **con escritorio**,
    no «Core»): $0,86/h → ~$5–7 el build completo (presupuesto ~$10 de saldo).
  - **Kamatera** Tipo A 16/64 + Windows: ~$0,42/h → ~$2,6–3,2 el build.
  - **Cloudzy** 16/64 con su promo del 50% (licencia trial de 180 días).
  - **AWS Lightsail Windows** 16/64 (~$0,79/h) sin cupos de EC2.
- **Compilación cruzada Linux → Windows** (flujo oficial `docs/win_cross.md` de
  Chromium, con `scripts/package-win-toolchain.ps1` + `scripts/build-chromium-cross-win.sh`):
  empaqueta una vez MSVC + SDK (VS 2026 + Windows SDK 10.0.28000.x) en un PC Windows y
  compila el `mini_installer.exe` en una VM Linux barata (Hetzner CCX53 ~2 €,
  DigitalOcean 16/64, GCP $300…). Limitaciones oficiales: Crashpad sin reportes y NaCl
  deshabilitado. Guía y riesgos en [`docs/CROSS_WIN.md`](docs/CROSS_WIN.md).
- Verificación offline de la capa del fork (se ejecuta aquí y pasa):
  `python scripts/verify-fork.py`.

## Alternativa opcional: motor Gecko (LibreWolf)

En `gecko/`, `scripts/kuruf-gecko.*` y [`docs/GECKO.md`](docs/GECKO.md) queda un Kit
**opcional** que usa LibreWolf precompilado (Firefox sin telemetría) como motor, con
tema Kürüf (estilo Brave) y el portero/escudo de Kürüf. No es la línea principal del
proyecto (que es Chromium), pero funciona sin compilar nada si algún día quieres
probar el sabor Gecko.

## Kürüf Android (siguiente fase)

Diseño en [`docs/ANDROID.md`](docs/ANDROID.md): app **todo Rust** (UI egui reutilizada
de `kuruf-ui` + `android-activity` + JNI a **Android System WebView**, el Chromium ya
compilado del sistema) con el escudo `kuruf-engine` por JNI. Sin compilar Chromium ni
Gecko; APK gratis en F-Droid y GitHub Releases.

## Estructura del repositorio

```
kuruf/
├── crates/            # workspace Rust (10 crates)
├── chromium/          # capa del fork: upstream vendorizado, args.gn, overlay
├── scripts/           # build del fork (Linux/Windows), verificación, kit Gecko opcional
├── gecko/             # alternativa opcional LibreWolf/Firefox (tema y página de inicio)
├── docs/              # arquitectura, fork, nube, privacidad, Android, contratos
├── swarm/             # briefs y reportes de los agentes del swarm
├── Cargo.toml / Cargo.lock
├── LICENSE (GPL-3.0) · NOTICE
└── README.md
```

## Documentación

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — arquitectura y flujo de peticiones.
- [`docs/CHROMIUM_FORK.md`](docs/CHROMIUM_FORK.md) — el fork: qué se quita, cómo se compila.
- [`docs/CLOUD_BUILD.md`](docs/CLOUD_BUILD.md) — dónde y por cuánto compilar (Linux y Windows).
- [`docs/CROSS_WIN.md`](docs/CROSS_WIN.md) — compilar el `.exe` de Windows desde una VM Linux (cruzado).
- [`docs/UBICLOUD.md`](docs/UBICLOUD.md) — compilar Windows desde GitHub Actions con los runners de Ubicloud (crédito gratuito mensual).
- [`docs/PRIVACY.md`](docs/PRIVACY.md) — privacidad y datos locales.
- [`docs/GECKO.md`](docs/GECKO.md) — alternativa opcional LibreWolf/Gecko.
- [`docs/ANDROID.md`](docs/ANDROID.md) — plan de Kürüf Android (todo Rust).
- [`docs/CONTRACTS.md`](docs/CONTRACTS.md) — contratos de API entre crates.
- [`docs/SWARM.md`](docs/SWARM.md) — cómo se organizó el swarm de agentes.
- [`NOTICE`](NOTICE) — créditos y licencias de terceros.

## Hoja de ruta

- **Fase 0 (esta entrega)**: escudo completo en Rust, portero MITM funcional, CLI, FFI,
  UI egui estilo Brave, capa de fork vendorizada y verificada.
- **Fase 1**: compilar el fork en la nube (Linux y Windows) y publicar instaladores.
- **Fase 2**: integrar `kuruf-ffi` en el `network service` del fork (sin portero, con
  HTTP/2/QUIC/WebSockets nativos).
- **Fase 3**: incrustar `kuruf-ui` como chrome del navegador dentro del proceso de
  Chromium; Kürüf Android (todo Rust + WebView); publicación gratuita en GitHub
  Releases, winget, Scoop, Flathub, Snap, AUR y F-Droid.

## Licencia y créditos

GPL-3.0-or-later. Ver [`LICENSE`](LICENSE) y [`NOTICE`](NOTICE). Kürüf no está
afiliado a Google, Microsoft, Brave, Mozilla, LibreWolf, uBlock Origin ni a los
autores de ungoogled-chromium.
