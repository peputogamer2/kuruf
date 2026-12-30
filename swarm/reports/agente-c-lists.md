# Agente C — `kuruf-lists` (informe de cierre)

Fecha: 2026-12-30. Estado: **completo, compila y tests en verde**.

## Archivos tocados (solo ámbito propio)

- `crates/kuruf-lists/Cargo.toml` — dependencias: `serde 1` (derive), `serde_json 1`, `sha2 0.10`, `hex 0.4`, `ureq 2` (`default-features = false, features = ["tls"]`; resolvió `ureq 2.12.1`, `rustls 0.23.49`, `ring 0.17.14`). Sin `thiserror` (Display/Error implementados a mano).
- `crates/kuruf-lists/assets/kuruf-internal.txt` — lista interna, 105 reglas.
- `crates/kuruf-lists/src/lib.rs` — docs del crate, reexportes públicos y pruebas de firmas/`Send + Sync`.
- `crates/kuruf-lists/src/catalog.rs` — `INTERNAL_ID`, `internal_list_text`, `ListEntry`, `Catalog`.
- `crates/kuruf-lists/src/store.rs` — `ListMeta`, `ListSnapshot`, `ListStore`, `now_unix`, `sha256_hex`, `is_valid_list_id`.
- `crates/kuruf-lists/src/fetch.rs` — `FetchError`, `Fetcher` (+ constantes `DEFAULT_*`).
- `crates/kuruf-lists/src/update.rs` — `UpdateReport`, `update_lists`, `update_lists_with`.
- `crates/kuruf-lists/tests/internal_list.rs` — validación offline de la lista interna.
- `crates/kuruf-lists/tests/live_download.rs` — prueba real de descarga, `#[ignore]`.
- `swarm/reports/agente-c-lists.md` — este informe.

No se tocó ningún otro archivo del repo ni se ejecutaron comandos git de escritura. `Cargo.lock` se actualizó automáticamente al compilar (el integrador decide qué hacer con él).

## URL verificadas en vivo (30/12/2026)

Comprobadas con `curl.exe -sS -L` (status, tamaño real descargado, content-type) y además descargadas de extremo a extremo con el propio `Fetcher` + `update_lists` + `ListStore` (test `live_download`, ver abajo).

| id | URL en el catálogo | HTTP | Tamaño (bytes) | Primeras líneas / notas |
|---|---|---|---|---|
| `ublock-filters` | `https://ublockorigin.github.io/uAssets/filters/filters.txt` | 200 | 454 924 | `! Title: uBlock filters` |
| `ublock-privacy` | `https://ublockorigin.github.io/uAssets/filters/privacy.txt` | 200 | 186 756 | `! Title: uBlock filters – Privacy` |
| `ublock-badware` | `https://ublockorigin.github.io/uAssets/filters/badware.txt` | 200 | 270 792 | `! Title: uBlock₀ filters – Badware risks` |
| `ublock-quick-fixes` | `https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt` | 200 | 91 664 | `! Title: uBlock₀ filters – Quick fixes` |
| `ublock-unbreak` | `https://ublockorigin.github.io/uAssets/filters/unbreak.txt` | 200 | 282 757 | `! Title: uBlock filters – Unbreak` |
| `ublock-annoyances` | `https://ublockorigin.github.io/uAssets/filters/annoyances-others.txt` | 200 | 408 446 | `! Title: uBlock filters – Other Annoyances` (ver decisión abajo) |
| `easylist` | `https://easylist.to/easylist/easylist.txt` | 200 | 2 273 955 | `[Adblock Plus 2.0]` |
| `easyprivacy` | `https://easylist.to/easylist/easyprivacy.txt` | 200 | 1 537 297 | `[Adblock Plus 1.1]` |
| `pgl` | `https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext` | 200 | 70 789 | `[Adblock Plus 1.1]` |
| `urlhaus` | `https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-online.txt` | 200 | 39 222 675 | `! Title: Online Malicious URL Blocklist`, `! Updated: 2026-12-30T00:10:38Z` |
| `kuruf-internal` | (sin URL, `include_str!`) | — | 5 046 | `[Adblock Plus 2.0]`, 148 líneas, 105 reglas |

Todas las URLs devuelven 200 directamente (0 redirecciones) y `text/plain; charset=utf-8`.

Verificación de las fuentes:
- `https://raw.githubusercontent.com/gorhill/uBlock/master/assets/assets.json` → `contentURL[0]` de `ublock-filters/privacy/badware/quick-fixes/unbreak/annoyances` coincide con las URLs de arriba (los `.min.txt` se descartaron porque el motor no necesita minificar).
- **`ublock-annoyances`**: `annoyances.txt` (437 bytes) solo contiene la directiva `!#include annoyances-others.txt`; el motor de Kürüf no expande `!#include`, así que se apunta directamente a `annoyances-others.txt` (408 446 bytes, reglas reales). Verificado en vivo.
- **`urlhaus`**: el espejo histórico `https://urlhaus-filter.pages.dev/urlhaus-filter-online.txt` responde 200 pero está **congelado** (`! Updated: 2026-10-14`, 2 532 287 bytes). El espejo vigente es `https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-online.txt` (39 222 675 bytes, actualizado el mismo día, ~382 000 reglas `||…^$all`). Se eligió el vigente. `urlhaus-filter-domains.txt` (340 KB) se descartó porque es una lista de dominios plana, no formato Adblock/uBO.
- Licencias anotadas en el catálogo: uAssets `GPL-3.0` (LICENSE GPLv3), EasyList/EasyPrivacy `GPL-3.0 / CC-BY-SA-3.0`, URLhaus/malware-filter `MIT` (LICENSE MIT), interno `GPL-3.0-or-later`, pgl `Free to use (pgl.yoyo.org)` (la web no declara una licencia formal concreta). `homepage` de uBO/uAssets: `https://github.com/uBlockOrigin/uAssets`.

## Implementado

### Catálogo (`catalog.rs`)
- 11 entradas base con ids estables, títulos/descripciones en español, `homepage`, `group` (`kuruf`, `ads`, `privacy`, `security`, `fixes`, `annoyances`), `license`, `default_enabled` (todas menos `ublock-annoyances`) e `internal` (solo `kuruf-internal`).
- `Catalog::builtin()` con `OnceLock` (`&'static Catalog`). `entry`, `entries`, `default_enabled_ids()` (orden que coincide exactamente con `ListsConfig::enabled` por defecto del contrato: 10 ids sin `ublock-annoyances`), `with_extra`, más `Catalog::new(Vec<ListEntry>)` añadido.
- `with_extra(&[(id, title, url)])`: recorta espacios; **ignora** (no reemplaza; gana la primera aparición) si el `id` ya existe en el catálogo base o en extras previos, si es `kuruf-internal`, si el `id` no es válido como nombre de archivo o si la URL queda vacía. Las extras quedan `default_enabled = true`, `group = "custom"`, `homepage = None`, `license = "No especificada"`, `description = "Suscripción personalizada del usuario."`; título vacío → se usa el `id`. El catálogo original no se muta.

### Almacén (`store.rs`)
- `<dir>/<id>.txt` + `<dir>/<id>.json`; `save` crea el directorio, escribe temporales `.<id>.<pid>.<n>.<ext>.tmp` con `sync_all`, y hace `rename` (si el `rename` falla, borra el destino y reintenta; comportamiento seguro en Windows). Los temporales se limpian si algo falla.
- `save` valida antes de escribir: `id` seguro, no interno, y `meta.bytes`/`meta.sha256` coherentes con el texto (si no → `InvalidInput`). Rechaza guardar `kuruf-internal` (`InvalidInput`).
- `snapshot`: para `kuruf-internal` devuelve **siempre** la lista interna empaquetada con meta sintética (`url: None`, `fetched_at_unix: 0`, `sha256`/`bytes` reales, `etag`/`last_modified: None`), aunque no exista el directorio. Para el resto exige `meta.id == id`, archivo de texto presente y UTF-8, `meta.bytes == len` y `meta.sha256 == sha256(texto)`; cualquier fallo → `None`.
- `metas()` / `cached_ids()`: leen el directorio, ignoran JSON inválidos, archivos huérfanos/temporales, ids incoherentes o corruptos, y ordenan por `id`. **No incluyen `kuruf-internal`** (es siempre disponible vía `snapshot`, no es caché de disco).
- `remove`: idempotente (inexistente → `Ok(())`), `kuruf-internal` → no-op `Ok(())`, id inválido → `InvalidInput`.
- `is_valid_list_id` (público): ASCII 1–128, empieza por alfanumérico, solo `[A-Za-z0-9._-]`; evita path traversal (`../`, `/`, `\`, `:`, espacios, no ASCII).
- `now_unix` (0 si el reloj es anterior a 1970) y `sha256_hex` (hex minúscula).

### Descarga (`fetch.rs`)
- `Fetcher` con `Default`/`new`: 30 s, 16 MiB, `Kuruf/0.1 (+https://github.com/peputogamer2/kuruf)`.
- `fetch_text`: solo `http://`/`https://` (validación previa → `InvalidUrl`); `ureq::Agent` con timeout total + connect/read/write (mínimo efectivo 1 s) y hasta 5 redirecciones; 2xx → lee, no 2xx → `FetchError::Http { status, reason }`; errores de transporte → `Network` (o `InvalidUrl` si ureq lo indica); lectura **incremental** en trozos de 16 KiB comprobando `max_bytes` antes de acumular → `TooLarge(max_bytes)` sin descargar entero (no confía en `Content-Length`: un `Content-Length` de 1 GB con cuerpo pequeño no se rechaza por la cabecera, y un cuerpo truncado da `Io`); cuerpo UTF-8 con BOM inicial eliminado y `from_utf8_lossy` si hiciera falta.
- `#[forbid(unsafe_code)]` en el crate. Sin `unwrap()`/`expect()` sobre datos externos ni indexación que pueda entrar en pánico con entrada externa.

### Actualización (`update.rs`)
- `update_lists_with(catalog, store, ids, &mut fetch)` y `update_lists(catalog, store, fetcher, ids)`; **`update_lists` llama a `update_lists_with`** con un closure que envuelve a `fetcher.clone().fetch_text(url)`.
- Por cada `id` (los duplicados en `ids` se procesan una sola vez, ignorando repeticiones): desconocido → `failed` con mensaje exacto `"lista desconocida"`; interno o sin URL → `skipped`; descarga OK → snapshot con `fetched_at_unix = now_unix()`, `sha256`, `bytes`, `etag`/`last_modified = None` y `store.save`; guardado OK → `updated`; fallo de descarga o de guardado → `failed` (con mensaje) **conservando la caché anterior** (no se toca nada hasta tener el texto completo y válido).
- `UpdateReport` con `Serialize`/`Deserialize`/`Default`.

## Ampliaciones / decisiones respecto al contrato (avisar al integrador)

1. **Campo nuevo `ListEntry::min_fetch_bytes: Option<usize>`** con `#[serde(default)]` (compatible con JSON antiguo). Motivo: `urlhaus` pesa ~39 MB y supera el `max_bytes` por defecto de 16 MiB del `Fetcher`; sin esto, la descarga fallaría con `TooLarge` usando `Fetcher::new()`. `urlhaus` declara `Some(64 MiB)` y `update_lists` eleva el límite de la copia del fetcher **solo para las listas que lo declaran** (busca el mínimo por URL en el catálogo). `update_lists_with` no lo aplica (el límite lo decide el closure). El resto de entradas tiene `None` y respeta `fetcher.max_bytes` tal cual.
2. **`ublock-annoyances` → `annoyances-others.txt`** (ver arriba).
3. **`urlhaus` → espejo `malware-filter.gitlab.io`** (ver arriba).
4. `ListMeta.etag` y `ListMeta.last_modified` llevan `#[serde(default)]` (leer metas antiguas sin esos campos) y **siempre se guardan como `None`**: `fetch_text` solo devuelve el cuerpo, no cabeceras; no hay descarga condicional (`If-None-Match`/`If-Modified-Since`). Queda documentado en rustdoc.
5. `ListStore::save` es estricto con la coherencia `sha256`/`bytes`↔texto y no permite guardar `kuruf-internal`; `metas()`/`cached_ids()` excluyen la lista interna; `remove(kuruf-internal)` es no-op. Documentado en rustdoc.
6. `with_extra`: duplicados → se ignoran (no se reemplazan).
7. `update_lists_with`: ids repetidos → se procesan una sola vez; `min_fetch_bytes` no aplica.
8. Extras públicos añadidos: `Catalog::new`, `is_valid_list_id`, `DEFAULT_TIMEOUT_SECS`, `DEFAULT_MAX_BYTES`, `DEFAULT_USER_AGENT`. Ningún nombre/firma del contrato cambió.

## Lista interna (`assets/kuruf-internal.txt`)

- Cabecera `[Adblock Plus 2.0]` + comentarios (título, descripción, versión, caducidad, homepage, licencia GPL-3.0-or-later); UTF-8 sin BOM, saltos LF.
- **105 reglas** (dentro del rango 60–120):
  - 88 bloqueos de dominio `||dominio^$third-party` (el de Facebook es `||connect.facebook.net/en_US/fbevents.js$third-party,script` para no romper el SDK de inicio de sesión): 8 de Google (analytics/GTM/doubleclick/googlesyndication/adservices…), 16 de analítica y medición (scorecardresearch, quantserve, hotjar, clarity.ms, mixpanel, amplitude, fullstory, matomo.cloud, statcounter…), 48 de redes publicitarias/RTB/patrocinado (taboola, outbrain, criteo, adnxs, adsrvr, pubmatic, rubiconproject, openx, casalemedia, amazon-adsystem, adroll, teads, adform, media.net…), 16 de píxeles sociales y otros (bat.bing, ads-twitter, snap.licdn, px.ads.linkedin, ct.pinterest, tr.snapchat, analytics.tiktok, mc.yandex.ru, hm.baidu.com, cloudflareinsights, hs-scripts/hubspot…).
  - 8 `*$removeparam=…` (`utm_source`, `utm_medium`, `utm_campaign`, `utm_term`, `utm_content`, `fbclid`, `gclid`, `msclkid`).
  - 9 cosméticas genéricas conservadoras: `##.adsbygoogle`, `##.ad-banner`, `##.ad-container`, `##.ad-wrapper`, `##.ad-slot`, `##.adsbox`, `##div[id^="div-gpt-ad"]`, `##iframe[src*="doubleclick.net"]`, `##iframe[src*="googlesyndication.com"]`. Sin scriptlets genéricos (se descartó `##+js(nowebrtc)` por prudencia), sin excepciones, sin `$cookie/$header/$popup/$redirect/$csp/$domain`.
- Validación offline en `tests/internal_list.rs`: recuento, cabecera, LF, ASCII en reglas, opciones dentro de la lista blanca del contrato (§2.3), dominios bien formados, `$third-party` obligatorio en bloqueos de dominio, cosmética plana sin operadores procedurales.
- **Validación de integración con `kuruf-adblock` (agente A)**: en una prueba externa de solo lectura (crate temporal fuera del repo, ya borrado) se cargó la lista en el `FilterEngine` real de A tal como estaba en ese momento: `ListStats { lines: 148, network: 96, exceptions: 0, cosmetic: 9, scriptlets: 0, badfilters: 0, unsupported: 0, errors: 0 }`; `google-analytics.com` de terceros → `blocked=true`, en primera parte → `blocked=false`; `fbevents.js` de terceros → bloqueado; `removeparam` → `https://example.com/page?utm_source=x&fbclid=y&keep=1` queda en `https://example.com/page?keep=1`; `cosmetic_for("https://example.com/")` devuelve los 9 selectores y el CSS. (No forma parte de los tests del crate para no acoplar `kuruf-lists` a `kuruf-adblock`.)

## Compilación y entorno

- Rust 1.101.0, host `x86_64-pc-windows-gnu`, PowerShell 5.1.
- **`ureq` con `ring` compiló sin problemas** usando WinLibs: `C:\Users\Isban\scoop\apps\mingw-winlibs\current\bin` (gcc 16.2.0). El shim `C:\Users\Isban\scoop\shims\gcc.exe` aún no existía cuando trabajé, así que añadí el `bin` de mingw directamente al PATH en mis shells. No hizo falta `native-tls` ni ninguna alternativa.
- Avisos de `cargo`: solo los 3 warnings del workspace por `rust-version`/`repository`/`homepage` sin usar en `[workspace.package]` (no son míos; no toqué el `Cargo.toml` raíz). Cero warnings de `kuruf-lists`.

## Tests y comprobaciones

```
cargo test -p kuruf-lists
  unittests src\lib.rs      49 passed; 0 failed
  tests\internal_list.rs     5 passed; 0 failed
  tests\live_download.rs     0 passed; 0 failed; 1 ignored   (requiere red)
  Doc-tests kuruf_lists      1 passed; 0 failed
cargo clippy -p kuruf-lists --all-targets   → sin warnings
RUSTDOCFLAGS="-D warnings" cargo doc -p kuruf-lists --no-deps → OK
```

Cobertura offline:
- **Catálogo** (10 tests): 11 entradas, ids únicos, `OnceLock` estable, defaults = contrato, URLs esperadas, https, metadatos no vacíos, `min_fetch_bytes` solo en `urlhaus`, `with_extra` (añade, recorta, ignora duplicados base/extra/interno/ids inválidos/URL vacía, título vacío → id, original inmutable), serde ida y vuelta y compatibilidad con JSON sin `min_fetch_bytes`.
- **Store** (12 tests): vectores SHA-256 conocidos, `now_unix`, ids válidos/inválidos, interno siempre disponible (incluso sin directorio), save/snapshot/remove, doble save sin temporales, detección de corrupción (texto cambiado, JSON roto, meta con otro id, texto ausente, no UTF-8), rechazo de `save` incoherente/interno, `metas`/`cached_ids` ignoran basura y ordenan, directorio inexistente, meta antigua sin `etag`/`last_modified`.
- **Fetcher** (17 tests, todo contra `TcpListener` en `127.0.0.1`): defaults, URLs inválidas sin red, 200 + User-Agent (por defecto y personalizado), 404/500/403 → `Http{status, reason}`, cuerpo > límite → `TooLarge`, cuerpo justo en el límite, `Content-Length` mentiroso (1 GB con cuerpo corto → `Io` por truncado, nunca `TooLarge`; 1 GB con cuerpo real > límite → `TooLarge`; `Content-Length: 5` con 100 bytes en el socket → solo 5), sin `Content-Length` (límite por EOF), `chunked` con límite, BOM + UTF-8 lossy, cuerpo vacío (también con `max_bytes = 0`), conexión rechazada → `Network`, timeout real (1 s), Display/`Error::source`.
- **Update** (8 tests): éxito/fallo desconocido/skipped/duplicado, fallo conserva la caché intacta y el reintento la reemplaza (mismo contenido → `updated`), entrada sin URL → `skipped`, lista vacía, fallo de guardado → `failed`, `update_lists` real contra servidor local, `min_fetch_bytes` eleva el límite solo para la entrada que lo declara, serde del report.
- **Raíz** (2 tests): tipos públicos `Send + Sync`, firma estática de `Catalog::builtin()` y `update_lists`.
- **Integración**: `tests/internal_list.rs` (5 tests, arriba).

Prueba real de red (`#[ignore]`, ejecutada a mano):

```
cargo test -p kuruf-lists --test live_download -- --ignored --nocapture
  descarga de 11 listas en 17.8 s  → 10 OK (las 10 listas públicas con URL) + kuruf-internal omitida
  ok  urlhaus  39222675 bytes  sha256=93a86910658d3bfc…  "! Title: Online Malicious URL Blocklist"
  ok  ublock-annoyances 408446 bytes  "! Title: uBlock filters – Other Annoyances"
  … (resto en la tabla de arriba)
  test result: ok. 1 passed
```

Confirma que TLS (rustls/ring) funciona en este Windows, que `update_lists` con `Fetcher::new()` descarga también URLhaus (39 MB > 16 MiB) gracias a `min_fetch_bytes`, y que lo guardado se relee y lista desde disco.

## Limitaciones y notas para el integrador

- **URLhaus pesa ~39 MB** (~382 000 reglas `||url^$all`): con `Fetcher::new()` la descarga funciona pero tarda (~15 s de red aquí) y el binario en debug consume memoria/tiempo al parsearla; conviene probar el rendimiento de `add_filter_list` con esa lista y valorar si mantenerla activada por defecto (el contrato dice que sí). `max_bytes` de 64 MiB deja margen de crecimiento.
- Sin descarga condicional (`etag`/`last_modified` siempre `None`; se re-descarga entera cada vez) y sin compresión HTTP (no se activó `gzip` en ureq; los servidores verificados sirven `identity`).
- `update_lists` usa una copia del `Fetcher` por lista; si en el futuro se quiere un `Fetcher` con `max_bytes` menor que `min_fetch_bytes` para bloquear URLhaus deliberadamente, hoy `update_lists` lo elevaría igualmente (solo afecta a entradas con ese campo).
- Si `replace_file` falla al renombrar el `.json` después de haber renombrado el `.txt`, la instantánea anterior deja de validar (`snapshot` → `None`) hasta la siguiente descarga; no se sirve contenido incoherente.
- `metas()`/`cached_ids()` calculan el SHA-256 de cada lista en cada llamada (con URLhaus de 39 MB puede notarse; ~0.1 s). No incluyen `kuruf-internal`.
- `with_extra` no valida el esquema de la URL (solo que no esté vacía): una URL `ftp://` se acepta en el catálogo y fallará en `update_lists` como `InvalidUrl` dentro de `failed`, que es el comportamiento transparente deseado.
- `Cargo.lock` fue actualizado automáticamente por cargo al añadir las dependencias de este crate.
