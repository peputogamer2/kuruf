# Kürüf

> **El viento no deja rastro.**
> *Kürüf* es la palabra mapudungun para «viento». Un navegador privado, rápido y
> ligero: un **fork des-Googlificado de Chromium** con el **escudo antiadblock/
> anti-rastreo, la privacidad, el proxy, la CLI y la interfaz escritos en Rust**.

Kürüf no es un envoltorio de Chrome ni una extensión: es un proyecto propio que
combina el núcleo web de Chromium (Blink, V8, red, **extensiones MV2/MV3**) con un
escudo nativo en Rust compatible con la sintaxis y las listas de uBlock Origin.

- **Sin Google**: ni Safe Browsing, ni sync, ni telemetría, ni updater de componentes,
  ni field trials, ni dominios de Google en el binario (capa ungoogled-chromium).
- **Sin telemetría de Kürüf**: ni la UI, ni la CLI, ni el proxy llaman a casa.
- **Privacidad por defecto**: GPC (`Sec-GPC: 1`), parámetros de rastreo fuera,
  Referer recortado, client hints minimizados, hardening JS, rastreadores bloqueados
  desde el primer arranque.
- **Más ligero que Chromium original**: sin Widevine, NaCl, remoting, crashpad,
  símbolos, PGO de Google, idiomas de más, componentes innecesarios; UI en Rust
  (egui) en lugar de capas web pesadas.
- **Extensiones**: el subsistema completo de extensiones de Chromium sigue activo.
  El escudo de Kürüf no es una extensión: vive dentro del navegador.

## Estado (v0.1 — fundación)

| Pieza | Estado |
|---|---|
| `kuruf-resources` — 17 scriptlets JS propios + recursos neutered | ✅ compilado y testeado |
| `kuruf-adblock` — motor uBO-like (red, cosmética, procedurales, scriptlets, matriz dinámica, `$removeparam`, `$csp`, `$redirect`, `$badfilter`, `$important`, `$domain`, `psl`) | ✅ compilado y testeado |
| `kuruf-privacy` — GPC/DNT, Referer, parámetros, client hints, HTTPS, hardening JS | ✅ compilado y testeado |
| `kuruf-config` — TOML, defaults privados, validación, rutas | ✅ compilado y testeado |
| `kuruf-lists` — catálogo de 11 listas, lista interna propia, caché SHA-256, descarga | ✅ compilado y testeado |
| `kuruf-engine` — `Shield` (API única, estadísticas, plan de inyección) | ✅ compilado y testeado |
| `kuruf-proxy` — proxy local HTTP/HTTPS MITM con inyección y CSP | ✅ funcional (ver limitaciones en `docs/`) |
| `kuruf-ffi` — ABI C/JSON para el fork (`include/kuruf.h`) | ✅ compilado y testeado |
| `kuruf-cli` — `kuruf check / cosmetic / lists / proxy / config` | ✅ funcional |
| `kuruf-ui` — shell de navegador en Rust (egui): pestañas, omnibox, escudo, ajustes, listas, historial | ✅ compilado y testeado (modo standalone/preview) |
| `chromium/` — vendor de ungoogled-chromium 159.0.8154.112-1 + `args.gn` + overlay + scripts de build | ✅ capa reproducible verificada offline; ⏳ compilación completa requiere máquina con depot_tools + Visual Studio (no disponible aquí) |
| Integración UI Rust dentro del proceso de Chromium | ⏳ fase 2/3 (diseñada en `docs/CHROMIUM_FORK.md`) |

> **Honestidad**: en esta máquina no hay Visual Studio ni depot_tools para compilar
> Chromium (lleva horas y >100 GB). Lo que ya funciona **hoy** es el escudo completo
> en Rust y el proxy local, que aplica bloqueo, privacidad, cosmética y scriptlets a
> **cualquier Chromium** (incluido el fork cuando se compile). El fork en sí queda
> listo para compilar con los scripts incluidos.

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
kuruf-ui (Rust, egui)  ·  kuruf-cli (Rust)  ·  kuruf-ffi (ABI C/JSON)
```

Más detalle en [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) y
[`docs/CHROMIUM_FORK.md`](docs/CHROMIUM_FORK.md).

## Inicio rápido (Windows, PowerShell)

Requisitos: Rust estable (`%USERPROFILE%\.cargo\bin`), y para TLS `gcc` (WinLibs
MINGW64; en esta máquina se instaló con `scoop install mingw-winlibs`).

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\Users\Isban\scoop\apps\mingw-winlibs\current\bin;$env:Path"
cd kuruf

# Compilar y probar todo
cargo test --workspace

# Descargar las listas de filtros activas (uBO, EasyList, EasyPrivacy, …)
cargo run -p kuruf-cli -- lists update

# Probar el escudo contra URLs
cargo run -p kuruf-cli -- check "https://www.google-analytics.com/analytics.js" --doc "https://example.com/" --type script
cargo run -p kuruf-cli -- cosmetic "https://example.com/"

# Lanzar el proxy local (HTTP + HTTPS MITM)
cargo run -p kuruf-cli -- proxy
```

### Usar Kürüf con Chromium hoy mismo

```powershell
# 1) Arranca el proxy (queda escuchando en 127.0.0.1:8787 y genera su CA local)
cargo run -p kuruf-cli -- proxy

# 2) Lanza Chromium/Chrome/Edge apuntando al proxy. La primera vez, confía en el CA:
#    opción A (recomendada): instalar el CA en tu almacén de usuario
#      certutil -user -addstore Root "$env:APPDATA\Kuruf\ca\ca.pem"
#    opción B: lanzar Chromium con el SPKI del CA (lo imprime el proxy al arrancar)
chrome.exe --proxy-server="http://127.0.0.1:8787" `
  --ignore-certificate-errors-spki-list="<spki_sha256_base64>" `
  --user-data-dir="$env:TEMP\kuruf-profile"
```

Con eso, Chromium usa el escudo Kürüf: bloqueo de anuncios y rastreadores con listas
uBO/EasyList, matriz dinámica, `$removeparam`, CSP, privacidad de cabeceras, CSS
cosmético y scriptlets inyectados en el HTML.

### Interfaz Rust (egui)

```powershell
cargo run -p kuruf-ui --release
```

Abre la shell de Kürüf: pestañas, omnibox (búsqueda DuckDuckGo por defecto), panel
del escudo con reglas y sitio de confianza, ajustes de privacidad/filtros/listas/
proxy, actualización de listas e historial local. En modo standalone es una vista
previa del shell (el render de páginas web lo aporta el núcleo Chromium en el fork).

## CLI `kuruf`

| Comando | Qué hace |
|---|---|
| `kuruf check [--list ID=RUTA]… [--doc URL] [--type TIPO] [--header …] [--dynamic REGLAS] [--trust HOST] [--json] URL…` | Evalúa peticiones contra el escudo y explica qué filtro actuó |
| `kuruf cosmetic [--js] [--json] URL` | Muestra el CSS/JS que se inyectaría en la página |
| `kuruf lists list\|update [--only ID]…\|status\|path\|enable ID\|disable ID` | Catálogo, descarga, estado y activación de listas |
| `kuruf proxy` | Lanza el proxy local HTTP/HTTPS con MITM e inyección |
| `kuruf config path\|init\|show\|validate` | Gestión de la configuración TOML |
| `kuruf version` | Versión y licencia |

## Configuración

Archivo TOML en `%APPDATA%\Kuruf\config.toml` (Linux: `~/.local/share/kuruf/`,
macOS: `~/Library/Application Support/Kuruf/`; se puede cambiar con `KURUF_DATA_DIR`
o `--config RUTA`). Todo tiene valores por defecto privados; `kuruf config show`
muestra la configuración efectiva. Secciones: `[general]`, `[privacy]`, `[filters]`,
`[lists]`, `[proxy]`, `[storage]`.

## El fork de Chromium

- Upstream fijado: **Chromium 159.0.8154.112** + parches de **ungoogled-chromium
  159.0.8154.112-1** (vendorizados con SHA-256 en `chromium/upstream/`).
- `chromium/args.gn`: des-Googlificación + ligereza (sin símbolos, sin Widevine, sin
  NaCl, sin remoting, sin PGO de Google, sin telemetría/updater/crashpad, con
  extensiones activadas).
- `chromium/overlay/`: marca Kürüf, políticas, lanzador.
- `scripts/build-chromium.ps1` / `.sh`: fetch, checkout, poda, parches, sustitución de
  dominios, overlay, `gn gen`, `autoninja`.
- `scripts/verify-fork.*`: verificación offline de integridad (se ejecuta aquí y pasa).

Ver [`docs/CHROMIUM_FORK.md`](docs/CHROMIUM_FORK.md) para el detalle, requisitos y la
hoja de ruta de integración (FFI en el network service + UI Rust dentro del proceso).

## Estructura del repositorio

```
kuruf/
├── crates/            # workspace Rust (10 crates)
├── chromium/          # capa del fork: upstream vendorizado, args.gn, overlay
├── scripts/           # orquestación de build y verificación del fork
├── docs/              # arquitectura, contratos, fork de Chromium
├── swarm/             # briefs y reportes de los agentes del swarm
├── Cargo.toml / Cargo.lock
├── LICENSE (GPL-3.0) · NOTICE
└── README.md
```

## Documentación

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — arquitectura y flujo de peticiones.
- [`docs/CHROMIUM_FORK.md`](docs/CHROMIUM_FORK.md) — el fork: qué se quita, cómo se
  compila, cómo se integra Rust y las extensiones.
- [`docs/CONTRACTS.md`](docs/CONTRACTS.md) — contratos de API entre crates.
- [`docs/SWARM.md`](docs/SWARM.md) — cómo se organizó el swarm de agentes.
- [`NOTICE`](NOTICE) — créditos y licencias de terceros.

## Hoja de ruta

- **Fase 0 (esta entrega)**: escudo completo en Rust, proxy MITM funcional, CLI, FFI,
  UI egui, capa de fork vendorizada y verificada.
- **Fase 1**: compilar el fork en una máquina con depot_tools + Visual Studio;
  publicar instaladores/portables; branding e iconos definitivos.
- **Fase 2**: integrar `kuruf-ffi` en el `network service` del fork (sin proxy, con
  HTTP/2/QUIC/WebSockets nativos) y la matriz dinámica interactiva en la UI.
- **Fase 3**: incrustar `kuruf-ui` como chrome del navegador dentro del proceso de
  Chromium; actualización de listas automática programada; releases firmadas.

## Licencia y créditos

GPL-3.0-or-later. Ver [`LICENSE`](LICENSE) y [`NOTICE`](NOTICE). Kürüf no está
afiliado a Google, Microsoft, Brave, uBlock Origin ni a los autores de
ungoogled-chromium.
