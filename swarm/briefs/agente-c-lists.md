# Agente C — `kuruf-lists`

Eres el dueño del catálogo de listas de filtros, su descarga, caché y actualización.
Lee primero `docs/CONTRACTS.md` (sección 4) y `swarm/README.md`.

## Archivos que posees

- `crates/kuruf-lists/**`
- `swarm/reports/agente-c-lists.md`

No edites nada más (salvo añadir dependencias en tu `Cargo.toml`).

## Entregables

1. **Catálogo base** en `src/catalog.rs` (o similar) con las 11 entradas de la tabla del
   contrato (ids estables, títulos/descripciones en español, `homepage`, `license`,
   `group`, `default_enabled`, `internal`).
   - **Verifica en vivo las URLs** antes de fijarlas (usa `curl.exe`/`Invoke-WebRequest`
     desde PowerShell o `ureq`):
     - uAssets (uBO): mira `https://raw.githubusercontent.com/gorhill/uBlock/master/assets/assets.json`
       o el repo `uBlockOrigin/uAssets` para las URLs vigentes de filters, privacy,
       badware, quick-fixes, unbreak, annoyances. Busca las URLs reales actuales (p. ej.
       `https://ublockorigin.github.io/uAssets/filters/filters.txt`, ...). Comprueba con
       HTTP 200 y que el contenido empiece por `[Adblock Plus` o comentarios `!`.
     - EasyList `https://easylist.to/easylist/easylist.txt`,
       EasyPrivacy `https://easylist.to/easylist/easyprivacy.txt`.
     - Peter Lowe `https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext`.
     - URLhaus online blocklist (formato Adblock/uBO; busca la URL vigente, p. ej.
       `https://urlhaus-filter.pages.dev/urlhaus-filter-online.txt` o similar).
   - Anota en el reporte las URLs verificadas y el resultado (status, tamaño aproximado).
   - `Catalog::builtin()` vía `OnceLock`; `with_extra` añade suscripciones del usuario
     (sin duplicar ids; si el id ya existe, ignora o reemplaza — documenta).
2. **Lista interna** `assets/kuruf-internal.txt` (GPL-3.0-or-later): 60–120 reglas
   propias y seguras. Cabecera `[Adblock Plus 2.0]` + comentarios. Incluye bloqueos de
   telemetría/analítica/anuncios muy conocidos (Google Analytics/GTM/DoubleClick/
   AdServices, ScorecardResearch, Hotjar, Clarity, Taboola/Outbrain, Criteo, Amazon
   Ads, etc. con `$third-party` cuando proceda), algunas reglas `$removeparam` para
   `utm_*`/`fbclid`/`gclid` (opcional; la capa privacy ya lo hace), algunas cosméticas
   genéricas seguras (`.ads`, `.ad-banner`… con moderación) y quizá 1–2 scriptlets
   (`##+js(nowebrtc)` no; evita romper páginas: mejor ninguna genérica agresiva).
   Usa SOLO sintaxis del contrato de `kuruf-adblock` (nada de `$cookie`, `$header`,
   `$popup`, `$redirect` a recursos inexistentes, etc.). Comprueba que cada regla sea
   plausible y esté bien formada.
3. **`ListStore`**, `ListMeta`, `ListSnapshot`, `sha256_hex`, `now_unix`: almacenamiento
   en disco `<dir>/<id>.txt` + `<dir>/<id>.json` (meta). Escritura atómica (tmp+rename;
   en Windows renombrar sobre existente puede fallar: borra destino o usa reemplazo).
   `snapshot(id)`: valida que el sha256 del texto coincide con la meta; si no, None.
   Para `kuruf-internal` devuelve siempre la lista interna con meta sintética (aunque no
   esté en disco). `metas()` y `cached_ids()` ignoran archivos corruptos.
4. **`Fetcher`** con `ureq = { version = "2", default-features = false, features = ["tls"] }`
   (si la compilación de `ring` falla por `gcc`, añade
   `C:\Users\Isban\scoop\shims` al PATH; ya se está instalando WinLibs mingw; si aún así
   falla, informa en el reporte y prueba `tls` con `native-tls` como alternativa,
   documentándolo). `fetch_text(url)`: solo http/https; timeout; límite `max_bytes`
   (leer con límite real, no descargar entero y luego medir); errores HTTP → `Http`;
   cuerpo > max → `TooLarge`; devuelve `String` UTF-8 (lossy si hiciera falta).
   User-Agent por defecto `Kuruf/0.1 (+https://github.com/peputogamer2/kuruf)`.
5. **`update_lists` / `update_lists_with`** según contrato: para cada id: interno o sin
   URL → `skipped`; descarga; si ok guarda snapshot con `fetched_at_unix = now_unix()`,
   `sha256`, `bytes`, `etag`/`last_modified` (puedes dejarlos `None` si ureq no los
   expone fácil; documenta); si falla → `failed` conservando la caché anterior.
   Ids desconocidos → `failed` con mensaje "lista desconocida".
6. **Tests offline** (sin red): catálogo (11 entradas, ids únicos, defaults existen,
   URLs https donde corresponda, interno sin URL), store (save/snapshot/remove,
   corrupción → None, doble save, interno siempre), sha256 (vector conocido), fetcher
   contra un `TcpListener` local en 127.0.0.1 (200 con cuerpo, 404 → Http, cuerpo
   demasiado grande → TooLarge, content-length mentiroso), `update_lists_with` con
   closure inyectado (éxito, fallo conserva caché, desconocido, interno skipped).

## Flujo de trabajo

1. Verifica URLs y escribe catálogo + lista interna.
2. Implementa store, fetcher, update y tests.
3. `cargo test -p kuruf-lists` en verde. Si quieres, haz una prueba manual real de
   descarga con un binario de ejemplo o test `#[ignore]` (no obligatorio; si lo haces,
   márcalo `#[ignore]`).
4. Escribe `swarm/reports/agente-c-lists.md` y responde con resumen (URLs verificadas,
   tests, limitaciones).
