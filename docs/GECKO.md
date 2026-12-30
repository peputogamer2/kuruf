# Kürüf Gecko — alternativa opcional (LibreWolf/Firefox + escudo y UI en Rust)

> **Nota de estado**: la línea principal de Kürüf es **Chromium** (ver `README.md` y
> `docs/CHROMIUM_FORK.md`). Este documento describe una **alternativa opcional** que
> usa LibreWolf (Gecko) precompilado como motor y el mismo escudo/portero/UI en Rust;
> se conserva porque funciona sin compilar motores y permite personalizar la interfaz
> de Firefox con CSS.

Kürüf Gecko usa como **motor** a **LibreWolf** (Firefox/Gecko ya compilado, sin
telemetría, sin DRM, con privacidad fuerte) y pone encima todo lo demás escrito en
Rust: el portero que aplica el escudo, las listas, la privacidad, la CLI y la UI
(`kuruf-ui`, egui). **No hay que compilar Gecko ni Chromium.**

## Arquitectura

```
┌──────────────────────────── LibreWolf 162 (Gecko, precompilado) ───────────────────────────┐
│  UI nativa (pestañas/barra) tematizada con gecko/chrome/userChrome.css (paleta Kürüf)      │
│  Nueva pestaña Kürüf (userContent.css) · Inicio local (gecko/home/index.html)              │
│  policies.json: proxy 127.0.0.1:8787, DuckDuckGo, sin cuentas/telemetría/Pocket, CA del SO  │
└───────────────────────────────────────────┬────────────────────────────────────────────────┘
                                            │ HTTP/HTTPS (MITM local)
                                            ▼
┌──────────────────────────── kuruf-proxy (Rust, tokio + hyper + rustls) ───────────────────┐
│  Shield::check()  →  privacidad + adblock/lista + matriz dinámica + $removeparam + CSP     │
│  Inyección HTML: <style id="kuruf-cosmetic"> + <script id="kuruf-shield">                  │
│  WebSockets · streaming · 403/204 de marca · endpoint local GET /__kuruf/stats             │
└───────────────────────────────────────────┬────────────────────────────────────────────────┘
                                            ▼
   kuruf-engine  ←  kuruf-adblock + kuruf-resources + kuruf-privacy + kuruf-config + kuruf-lists

   kuruf-ui (Rust, egui): panel del escudo, ajustes, listas, historial, «Acerca de Kürüf»
   kuruf (CLI): check · cosmetic · lists · proxy · config
```

## Qué hace el Kit (`scripts/kuruf-gecko.ps1` / `.sh`)

1. **Descarga LibreWolf portable** (versión fijada: `162.0.1-1`; en Windows verifica su
   SHA-256) y lo extrae en `<data_dir>/engine/`. No compila nada.
2. **Arranca el portero** (`kuruf proxy --listen 127.0.0.1:8787`) si no está activo y
   espera a que escuche. Genera su CA local en `<data_dir>/ca/`.
3. **Confía en el CA local** para HTTPS:
   - Windows: `certutil -user -addstore -f Root ca.pem` (almacén del usuario; acepta el
     aviso de Windows si aparece) y `security.enterprise_roots.enabled=true`.
   - Linux: importa el CA en la base NSS del perfil con `certutil` (paquete
     `libnss3-tools`); si no está, indica cómo confiar manualmente.
4. **Crea el perfil** `<data_dir>/profile-gecko` con:
   - `chrome/userChrome.css` — tema Kürüf (estilo moderno tipo Brave: pestañas compactas,
     omnibox en píldora, paleta noche + celeste viento).
   - `chrome/userContent.css` — nueva pestaña con la marca Kürüf, buscador en píldora y
     accesos grandes y redondeados.
   - `user.js` — preferencias de privacidad/búsqueda/UI.
   - Página de inicio local `gecko/home/index.html` (sin recursos externos) con buscador
     DuckDuckGo, accesos, **tarjeta de estadísticas** (bloqueos, ancho de banda y tiempo
     ahorrados *estimados*) y **«Acerca de Kürüf»** con la marca.
5. **Fusiona las políticas** en `LibreWolf/distribution/policies.json` (respalda el
   original en `policies.librewolf.json`): añade `Proxy`, `Preferences`, `Homepage`,
   `SearchEngines` (DuckDuckGo por defecto, quita Google/Bing), `DisablePocket`,
   `DisableFirefoxAccounts` y activa los accesos (top sites) sin patrocinados; conserva
   todas las políticas de privacidad de LibreWolf (telemetría, IA, EME, etc.).
6. **Abre LibreWolf** con ese perfil (`-profile … -no-remote`) y, si está compilado,
   `kuruf-ui` como panel de control.

### Uso

```powershell
# Windows (PowerShell)
cargo build --release -p kuruf-cli -p kuruf-proxy   # compila el portero y la CLI (minutos)
cargo run --release -p kuruf-cli -- lists update    # descarga las listas (una vez)
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\kuruf-gecko.ps1
```

```bash
# Linux (AppImage; variante no probada en el entorno de desarrollo)
cargo build --release -p kuruf-cli -p kuruf-proxy
cargo run --release -p kuruf-cli -- lists update
./scripts/kuruf-gecko.sh
```

Opciones útiles: `-DataDir DIR`, `-Listen 127.0.0.1:8787`, `-Url https://…`,
`-SkipDownload`, `-SkipCaInstall`, `-NoLaunch`, `-NoProxy` (Windows);
`--data-dir`, `--listen`, `--url`, `--no-proxy`, `--skip-ca`, `--no-launch` (Linux).

## Personalización de la UI (sin compilar el motor)

| Qué quieres cambiar | Archivo | ¿Recompilar? |
|---|---|---|
| Colores, pestañas, omnibox, menús | `gecko/chrome/userChrome.css` | No (reinicia LibreWolf) |
| Nueva pestaña (marca, buscador, tiles) | `gecko/chrome/userContent.css` | No |
| Página de inicio / «Acerca de» / accesos | `gecko/home/index.html` | No |
| Preferencias del perfil | `gecko/user.js` | No |
| Proxy, buscador, búsqueda, cuentas, top sites | `scripts` (fusiona en `policies.json`) | No |
| Panel del escudo, ajustes, historial, «Acerca de» de Kürüf | `crates/kuruf-ui` (Rust/egui) | Sí, solo Rust (segundos/minutos) |

Vuelve a ejecutar el Kit para reaplicar el tema tras editar `gecko/` (o copia los
archivos al perfil a mano).

## Estadísticas en la página de inicio

La página de inicio consulta `http://127.0.0.1:8787/__kuruf/stats` (solo loopback,
CORS abierto, solo lectura). El portero responde con `ShieldStats` en JSON:
`requests_total`, `blocked_total`, `redirected_total`, `modified_total`, `pages_total`,
`blocks_by_list`. La página calcula:
- **Rastreadores y anuncios bloqueados** = `blocked_total`.
- **Ancho de banda ahorrado (estimado)** ≈ `blocked_total × 60 KB`.
- **Tiempo ahorrado (estimado)** ≈ `blocked_total × 0,3 s`.

Son estimaciones honestas y etiquetadas como tales (no medimos el tamaño real de cada
respuesta bloqueada). Si el portero no está activo, la tarjeta muestra «—».

## Qué se gana y qué se pierde con LibreWolf/Gecko

**A favor**
- Cero compilación de motores: LibreWolf ya viene sin telemetría, sin Pocket, sin
  estudios, sin DRM (EME) y con privacidad fuerte.
- Extensiones de Firefox: **uBlock Origin completo** y el ecosistema de addons de
  addons.mozilla.org; LibreWolf instala uBlock Origin por política.
- UI muy personalizable sin tocar C++ (`userChrome.css`, `userContent.css`, HTML de
  inicio, `policies.json`).
- El escudo Kürüf (Rust) se aplica a todo el tráfico del navegador vía portero, y la
  cosmética/scriptlets se inyectan en el HTML.

**En contra / límites**
- No se pueden instalar extensiones de **Chrome Web Store** (son de Firefox).
- Algunos sitios/webapps «solo Chrome» pueden fallar.
- La ventana del navegador (pestañas/barra) la dibuja Gecko, no egui: se **tematiza**
  con CSS. La UI 100 % Rust (`kuruf-ui`) es el panel de control/escudo, no el marco
  de las páginas (incrustar Gecko en una ventana egui no es práctico).
- El portero habla HTTP/1.1 con MITM local (ver límites en `swarm/reports/agente-e-proxy.md`).
- La página de inicio muestra estimaciones, no mediciones exactas de ancho de banda.

## ¿Y compilar Gecko nosotros mismos?

No es necesario para este proyecto. Si algún día se quisiera un fork propio de
LibreWolf/Gecko (marca en el binario, cambios C++), el build es mucho más liviano que
Chromium: Visual Studio Build Tools + **MozillaBuild** + Rust (Windows) o
`./mach bootstrap` (Linux), ~16 GB RAM, ~30–40 GB de disco, 30–60 min
(`./mach build` → `./mach package`). Lo más sensato sería partir de los parches de
LibreWolf.

## Android (misma marca, todo Rust)

Véase [`docs/ANDROID.md`](ANDROID.md): app Android con **Android System WebView**
(Chromium precompilado del sistema) + UI **egui** reutilizada de `kuruf-ui` +
escudo Rust por JNI. Sin compilar Chromium ni Gecko.
