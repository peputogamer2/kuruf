# Arquitectura de Kürüf

> **Kürüf** (del mapudungun *kürüf*, «viento»): un navegador privado, rápido y ligero.
> El viento no deja rastro.

Kürüf tiene dos mitades que se encuentran en una frontera limpia:

1. **El núcleo web**: un fork de Chromium (C++) des-Googlificado, aligerado y sin
   telemetría, que aporta Blink, V8, la red, el sandbox y **todo el sistema de
   extensiones** (MV2/MV3) de Chromium.
2. **El escudo y el escritorio**: todo lo demás en Rust — motor de bloqueo compatible
   con uBlock Origin, capa de privacidad de peticiones, listas, configuración, proxy
   local, CLI, ABI C para incrustarse en el navegador y la interfaz (egui).

```
                         ┌────────────────────────────────────────────────────────────┐
                         │             Fork de Chromium (C++) — «Kürüf Core»          │
                         │  Blink · V8 · Red · Extensiones MV2/MV3 · Sandbox          │
                         │                                                            │
                         │  fases futuras:  network service ──► kuruf-ffi (ABI C/JSON)│
                         │                  UI nativa ────────► kuruf-ui (Rust/egui)  │
                         └────────────────────────────────────────────────────────────┘
                                                   ▲
                  disponible hoy para cualquier Chromium (incluido el fork)
                                                   │
┌──────────────────────────────────────────────────┴─────────────────────────────────┐
│                              kuruf-proxy (Rust, tokio)                             │
│         HTTP + HTTPS MITM local · inyección CSS/JS en HTML · CSP · redirects       │
└──────────────────────────────────────────────────┬─────────────────────────────────┘
                                                   ▼
┌────────────────────────────────────────────────────────────────────────────────────┐
│                                  kuruf-engine (Rust)                               │
│   Shield::check()  =  privacidad  →  adblock + matriz dinámica  →  $removeparam     │
│   Shield::page_injection()  =  hardening JS + cosmética + scriptlets               │
├────────────────────┬──────────────────────┬───────────────────┬────────────────────┤
│ kuruf-privacy      │ kuruf-adblock        │ kuruf-config      │ kuruf-lists        │
│ GPC, referer,      │ red (índice tokens), │ TOML, defaults    │ catálogo, caché,   │
│ params, hints,     │ cosmética, scriptlets│ privados, rutas   │ descarga, update   │
│ hardening JS       │ runtime, dinámico    │                   │ kuruf-internal     │
│                    │        │             │                   │                    │
│                    │        ▼             │                   │                    │
│                    │ kuruf-resources      │                   │                    │
│                    │ scriptlets + noop    │                   │                    │
└────────────────────┴──────────────────────┴───────────────────┴────────────────────┘
        ▲                         ▲                                   ▲
        │                         │                                   │
   kuruf-ffi (C ABI)         kuruf (CLI)                       kuruf-ui (egui)
   para el fork              check/cosmetic/lists/proxy         shell del navegador
```

## 1. Principios

- **Nada de Google por defecto**: sin Safe Browsing, sin sync, sin telemetría, sin
  updater de componentes, sin field trials, sin dominios de Google en el código
  (capa ungoogled + args GN + overlay). Sin búsquedas a Google: la búsqueda por
  defecto de la UI es DuckDuckGo.
- **Privacidad por defecto**: GPC (`Sec-GPC: 1`), parámetros de rastreo fuera, Referer
  recortado, client hints minimizados, hardening JS, bloqueo de rastreadores y
  anuncios desde el primer arranque.
- **El escudo es nativo, no una extensión**: el bloqueo vive en Rust dentro del
  navegador; no depende de WebExtensions (aunque Chromium conserve el soporte de
  extensiones para el usuario).
- **Rápido y ligero**: índice por tokens en el motor, binarios sin símbolos, sin
  componentes innecesarios (widevine, nacl, remoting, print preview, PGO de Google,
  locales de más…), UI en Rust sin capas web.
- **Sin telemetría ni red implícita**: ni la UI ni la CLI ni el proxy llaman a casa.
  Las únicas conexiones salen hacia las URLs que el usuario visita y las listas de
  filtros que el usuario actualiza explícitamente.
- **Abierto y honesto**: GPL-3.0-or-later, créditos claros (NOTICE), documentación
  que separa lo verificado de lo pendiente.

## 2. Flujo de una petición en `kuruf-engine`

```
ShieldRequest { url, document_url, request_type, method, headers }
        │
        ▼
[1] ¿filtrado desactivado o sitio en filters.trusted_sites? ──sí──► Allow (solo privacidad)
        │
        ▼
[2] PrivacyEngine::sanitize_request
      · quita parámetros de rastreo (utm_*, fbclid, gclid, …; respeta allow_params)
      · reescribe/elimina Referer según política (same-site vs cross-site)
      · añade Sec-GPC: 1 / DNT: 1
      · quita X-Client-Data, X-Chrome-* y client hints de alta entropía
      · opcional: http → https (no loopback)
        │
        ▼
[3] FilterEngine::check_network (URL ya saneada)
      · índice por tokens (filtros sin token/regex en cubos aparte)
      · excepciones @@, $important, $badfilter, $domain/~, $denyallow,
        $third-party/first-party (psl), $redirect / $redirect-rule, $csp,
        $removeparam, $generichide/$specifichide/$elemhide/$document
      · matriz dinámica (from, to, tipo) con precedencia por especificidad
        │
        ├── trusted_site ──► Allow, trusted_site = true
        ├── blocked / redirect ──► Block | Redirect(token)
        └── allow ──► [4]
        │
        ▼
[4] apply_remove_params(clean_url, reglas $removeparam)
    devuelve CSP ($csp) para la respuesta del documento y el veredicto final
```

`Shield::page_injection(page_url)` compone:

- el **hardening JS** de privacidad (`kuruf-privacy`),
- el **CSS cosmético** (`kuruf-adblock`, selectores planos),
- el **JS de página**: runtime de operadores procedurales (`:has-text`, `:upward`,
  `:xpath`, `:matches-css`, …) + scriptlets resueltos por `kuruf-resources`.

Si la página es sitio de confianza o coincide `@@...$document`, no se inyecta nada de
filtros (solo hardening de privacidad).

## 3. Crates

| Crate | Rol | Depende de |
|---|---|---|
| `kuruf-resources` | 17 scriptlets JS propios (sintaxis uBO) + recursos neutered (`noopjs`, `noop.gif`, VAST/VMAP mínimos) | — |
| `kuruf-adblock` | Parser y motor uBO-like: red indexada, cosmética, procedurales, scriptlets, HTML filters, matriz dinámica, `$removeparam` | resources, regex, url, psl, serde |
| `kuruf-privacy` | Saneamiento de peticiones + JS de hardening | url, psl, serde |
| `kuruf-config` | Config TOML con defaults privados, validación, rutas de datos | privacy, toml, serde |
| `kuruf-lists` | Catálogo de 11 listas, lista interna, caché atómica con SHA-256, descarga y actualización | ureq (rustls), sha2, serde |
| `kuruf-engine` | `Shield`: une privacidad + adblock + config; estadísticas; plan de inyección | los anteriores |
| `kuruf-proxy` | Proxy HTTP/HTTPS MITM local (tokio, hyper, rustls, rcgen); inyección HTML; CA local | engine, resources |
| `kuruf-ffi` | ABI C/JSON (`include/kuruf.h`) para el fork: `new/check/page_injection/stats/dynamic_rules` | engine |
| `kuruf-ui` | Interfaz de navegador en egui/eframe: pestañas, omnibox, escudo, ajustes, listas, historial | config, engine, lists |
| `kuruf-cli` | Binario `kuruf`: `check`, `cosmetic`, `lists`, `proxy`, `config`, `version` | todos |

## 4. El fork de Chromium

- **Base**: Chromium `159.0.8154.112` + pila de parches de ungoogled-chromium
  `159.0.8154.112-1` vendorizada en `chromium/upstream/ungoogled-chromium/`
  (BSD-3-Clause) con verificación SHA-256 offline.
- **Configuración propia**: `chromium/args.gn` (des-Googlificación + ligereza:
  sin símbolos, sin widevine/nacl/remoting, sin PGO de Google, update/telemetría/
  crash fuera, extensiones activadas…).
- **Overlay**: `chromium/overlay/` (marca, políticas, lanzador `.desktop`).
- **Construcción**: `scripts/build-chromium.ps1` / `.sh` orquestan fetch, checkout del
  tag, poda de binarios, aplicación de parches, sustitución de dominios, overlay,
  `gn gen` y `autoninja`.
- **Integración con Rust** (fases):
  1. **Hoy**: `kuruf-proxy` enruta Chromium (stock o fork) y aplica todo el escudo;
     no requiere recompilar Chromium para funcionar.
  2. **Fase 2**: el `network service` del fork llama a `kuruf-ffi` (`Shield::check`)
     en proceso; se elimina la latencia del proxy y se cubre HTTP/2, WebSockets, QUIC.
  3. **Fase 3**: la UI nativa de Chromium se sustituye por `kuruf-ui` (egui) dentro
     del proceso del navegador, conservando `WebContents`, extensiones y demás
     subsistemas de Chromium.

Detalles en [`CHROMIUM_FORK.md`](CHROMIUM_FORK.md).

## 5. Seguridad y robustez

- El motor nunca entra en pánico con filtros, URLs o cabeceras malformadas: todo se
  parsea con `Result`/`Option`; las regex inválidas se descartan y cuentan.
- `kuruf-ffi` envuelve cada punto de entrada en `catch_unwind`: un fallo interno
  devuelve error JSON/NULL, nunca aborta el navegador.
- La matriz dinámica usa `RwLock`; `Shield` es `Send + Sync` y se comparte con `Arc`.
- El proxy escucha por defecto solo en `127.0.0.1`; el CA local se genera en el
  directorio de datos del usuario y nunca sale de la máquina.
- Las listas se guardan con escritura atómica y se validan con SHA-256 al cargarlas.

## 6. No-objetivos (por ahora)

- Motor de render propio: Kürüf usa Chromium, no reinventa Blink/V8.
- Sincronización en la nube, cuentas, tienda de extensiones propietaria.
- Monetización, «programa de socios», telemetría de producto.
