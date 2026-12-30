# Agente B — Informe de cierre (`kuruf-privacy` + `kuruf-config`)

## Estado

- `cargo test -p kuruf-privacy -p kuruf-config` → **verde** (exit 0).
  - `kuruf-privacy`: 6 tests unitarios + 52 de integración + 1 doctest.
  - `kuruf-config`: 3 tests unitarios + 28 de integración + 1 test aislado de `KURUF_DATA_DIR`.
- `cargo doc --no-deps -p kuruf-privacy -p kuruf-config` → sin avisos.
- `cargo clippy -p kuruf-privacy -p kuruf-config` → sin avisos en las librerías (los únicos
  avisos de compilación son los 3 del `Cargo.toml` raíz del workspace, que no es mío).
- JS de hardening validado con `node --check` en las 8 combinaciones de
  `send_gpc`/`send_dnt`/`disable_webrtc` y probado funcionalmente en Node con un
  `navigator`/`window` simulados (`gpc=true`, `dnt=1`, WebRTC `undefined`).
- Se respetaron las firmas del contrato (sección 3 de `docs/CONTRACTS.md`); solo se
  añadieron `From`/`Display`/`Error` para `ConfigError`, `Hash`/`Clone, Debug` en algunos
  tipos y constantes públicas en `kuruf-config`. No se renombró ni cambió nada.

## Archivos tocados (solo los propios)

- `crates/kuruf-privacy/Cargo.toml`, `crates/kuruf-privacy/src/lib.rs`,
  `crates/kuruf-privacy/tests/privacy.rs`
- `crates/kuruf-config/Cargo.toml`, `crates/kuruf-config/src/lib.rs`,
  `crates/kuruf-config/tests/config.rs`, `crates/kuruf-config/tests/env_data_dir.rs`
- `swarm/reports/agente-b-privacy-config.md` (este archivo)

No se tocó nada más. `Cargo.lock` lo regeneró `cargo` al resolver dependencias (no se
editó a mano); versiones resueltas: `url 2.5.9`, `psl 2.1.284`, `serde 1.0.230`,
`toml 0.8.23`. No se añadió `regex` ni `thiserror`.

## `kuruf-privacy`

Implementado completo en `src/lib.rs` (código e identificadores en inglés, rustdoc en
español, cabecera SPDX en todos los fuentes):

- `ReferrerPolicy { Off, CrossOriginStrict, SameOrigin, StripAll }` y
  `ClientHintsMode { Allow, Minimize, Disable }` (serde `kebab-case`).
- `PrivacyConfig` con `#[serde(default)]` y `Default` con los valores del contrato.
- `PrivacyChange`, `PrivacyChangeKind::as_str()` con los 7 strings del contrato,
  `SanitizedRequest`.
- `PrivacyEngine`: `new`, `config`, `set_config`, `tracking_params`,
  `is_tracking_header`, `clean_url`, `sanitize_request`, `hardening_js`.

### Decisiones de semántica (documentadas en rustdoc)

1. **`clean_url`**: respeta `enabled` y `strip_tracking_params` (si alguno es `false`, no
   hace nada). Solo actúa sobre URLs absolutas `http`/`https` parseables por `url`;
   relativas, malformadas u otros esquemas se devuelven tal cual. Trabaja a nivel de
   texto sobre la URL original (no re-serializa con `url::Url`), así que conserva byte a
   byte esquema/host/formato, orden, duplicados, codificación y fragmento; si no elimina
   nada devuelve la cadena original exacta. Los nombres se comparan decodificados con
   `url::form_urlencoded` (`+` → espacio) y en minúsculas. `allow_params` gana siempre;
   `extra_params` añade nombres exactos (comparados sin distinguir mayúsculas).
   Al reconstruir la query solo cuando hay eliminaciones, se descartan los segmentos
   vacíos (`a=1&&utm_source=2&` → `?a=1`); si no queda query se elimina el `?`.
2. **Lista de parámetros**: todos los del contrato (sin el `dclid` duplicado) más
   `gad_source`, `srsltid`, `ncid`, `_hsenc`, `_hsmi`, `elqtrack`, `elqtrackid`;
   prefijos `utm_`, `hsa_`, `pk_`, `mtm_`. `tracking_params()` está ordenada, sin
   duplicados y en minúsculas.
3. **Upgrade HTTPS**: solo con `https_upgrade && enabled`, esquema `http` y host no
   loopback (`localhost`, `*.localhost`, `127.0.0.1`, `[::1]` comparando por `url::Host`,
   lo que cubre también `127.1` y `[0:0:0:0:0:0:0:1]` normalizados). Sustituye solo el
   prefijo del esquema (`HTTP://` → `https://`), conservando el resto del texto.
4. **Referer**: solo se modifica si la petición trae cabecera `Referer` (no se inventa
   una si no venía). Con `document_url` inválida o ausente: `Off`,
   `CrossOriginStrict` y `SameOrigin` dejan el `Referer` entrante tal cual.
   **`StripAll` elimina siempre el `Referer`, aunque no haya `document_url`** (el
   contrato dice «quitar siempre»; el brief decía «si no hay `document_url`, no toca el
   `Referer` entrante», que se aplica a las políticas que necesitan recalcular).
   - `CrossOriginStrict`: primero downgrade (`document_url` https y URL final http →
     quitar); luego same-site (mismo dominio registrable `psl`, o IP, o fallback por dos
     últimas etiquetas para `localhost`/desconocidos) → conserva el valor entrante;
     cross-site → reescribe a `esquema://host[:puerto]/` del `document_url`. Si el valor
     calculado coincide con el entrante no se emite cambio. Origen opaco → quitar.
   - `SameOrigin`: mismo esquema+host+puerto efectivo → conserva; si no → quita.
   - Cambios: `RewroteReferrer` (detail = nuevo valor) y `RemovedReferrer` (detail =
     valor eliminado).
5. **GPC/DNT**: `send_gpc` fija `Sec-GPC: 1` (si ya existía se reemplaza en su sitio;
   si ya valía `1` no hay cambio ni duplicado; si no existía se añade al final).
   `send_dnt` hace lo análogo con `DNT: 1`. Con `send_dnt=false`, cualquier `DNT`
   entrante se elimina (`StrippedHeader`). Con `send_gpc=false`, `Sec-GPC` entrante no
   se toca y no se añade nada. Todo case-insensitive.
6. **Cabeceras**: las no tocadas conservan orden, nombre y valor originales. Se
   eliminan `X-Client-Data`, `X-Chrome-Connected`, `X-Chrome-Variations` (si
   `strip_tracking_headers`) y client hints según modo (`Minimize`: las 8 de alta
   entropía del contrato; `Disable`: toda cabecera que empiece por `sec-ch-ua`),
   registrando `StrippedHeader` con el nombre original.
7. **`PrivacyChange.detail`**: dato concreto del cambio — nombre del parámetro
   eliminado (tal como aparecía decodificado), nuevo/antiguo `Referer`, nombre de la
   cabecera eliminada, `"1"` para GPC/DNT y `"url_vieja -> url_nueva"` para el upgrade.
8. **`hardening_js`**: `""` si `!enabled || !hardening_js`. Si no, IIFE ES5-ish
   (`var`, `function`, sin flechas/plantillas/`let`/`const`), con `'use strict'` y
   bloques `try/catch` independientes; define `globalPrivacyControl` (getter `true`) y
   `doNotTrack` (getter `'1'`) en `Navigator.prototype` con fallback a la instancia, y
   con `disable_webrtc` anula `RTCPeerConnection`, `webkitRTCPeerConnection` y
   `mozRTCPeerConnection` (`defineProperty` a `undefined` no configurable, con fallback
   a asignación). No contiene `</` ni `<script`, por lo que es seguro incrustarlo en
   HTML.
9. **Deshabilitado**: con `enabled=false`, `sanitize_request` devuelve URL y cabeceras
   idénticas (mismo orden y contenido), `changes` vacío, `url_changed=false`,
   `upgraded=false`; `hardening_js()` devuelve `""`. Sin pánicos con URLs inválidas ni
   cabeceras raras.

## `kuruf-config`

Implementado completo en `src/lib.rs`:

- `Config`, `GeneralConfig`, `FiltersConfig`, `ListsConfig`, `Subscription`,
  `ProxyConfig`, `StorageConfig` con `#[serde(default)]`, `Default` y los valores del
  contrato; `ConfigError { Io, Parse, Serialize, Invalid }` con `Display`/`Error`/
  `From` (no usa `thiserror`).
- `Config::{load, from_toml_str, to_toml_string, save, validate, default_data_dir,
  data_dir, lists_dir, profile_dir, ca_dir, default_config_path}`.
- Constantes públicas añadidas: `DEFAULT_LOCALE`, `DEFAULT_THEME`, `VALID_THEMES`,
  `DEFAULT_LISTEN`, `DEFAULT_UPDATE_INTERVAL_HOURS`, `MIN_UPDATE_INTERVAL_HOURS`,
  `MAX_UPDATE_INTERVAL_HOURS`, `DEFAULT_ENABLED_LISTS`.

### Decisiones de semántica (documentadas en rustdoc)

1. **`load`** devuelve `Config::default()` solo si el archivo no existe (`NotFound`);
   otro error de E/S → `ConfigError::Io`; TOML inválido → `ConfigError::Parse`.
   **No** llama a `validate` (el llamante decide y recibe los avisos).
2. **`validate`** corrige y devuelve `Err(avisos)` solo si corrigió algo, `Ok(())` si
   todo era válido:
   - `general.locale` vacío o solo espacios → `"es"`;
   - `general.theme` fuera de `kuruf-dark`/`kuruf-light`/`system` → `"kuruf-dark"`
     (comparación exacta, sin recortar);
   - `proxy.listen` que no parsea como `SocketAddr` → `"127.0.0.1:8787"` (IPv6
     `[::1]:puerto` válido; `localhost:puerto` no);
   - `lists.update_interval_hours` fuera de `1..=720` → **clamp** al límite más cercano
     (0 → 1, >720 → 720);
   - `lists.enabled`: recorta espacios, elimina ids vacíos y duplicados conservando la
     primera aparición; avisos separados para recortes, vacíos y duplicados.
3. **`save`**: serializa con `to_string_pretty`, crea directorios padre, escribe en un
   temporal oculto hermano (`.config.toml.tmp-<pid>-<nanos>-<seq>`), hace `sync_all` y
   renombra. Si el renombrado falla (en Windows al existir el destino), borra el destino
   y reintenta; si algo falla limpia el temporal y devuelve `ConfigError::Io`. Probado
   guardando dos y tres veces seguidas sobre el mismo archivo.
4. **Rutas**: `default_data_dir` = `KURUF_DATA_DIR` no vacío > `%APPDATA%\Kuruf`
   (fallback `%USERPROFILE%\AppData\Roaming\Kuruf`) > macOS
   `~/Library/Application Support/Kuruf` > Linux `~/.local/share/kuruf` > `.kuruf`.
   `storage.data_dir` y `proxy.ca_dir` vacíos o con solo espacios se tratan como `None`.
   `data_dir()` usa `storage.data_dir` si es no vacío; `lists_dir` = `<data_dir>/lists`;
   `profile_dir` = `<data_dir>/profile`; `ca_dir` = `proxy.ca_dir` o `<data_dir>/ca`;
   `default_config_path` = `<default_data_dir>/config.toml`.
5. Campos desconocidos (en cualquier nivel, incluidos tablas nuevas) se ignoran;
   tipos incorrectos, claves duplicadas y sintaxis rota son `ConfigError::Parse`.
   `Option<String>` en `None` se omite al serializar y vuelve como `None` (ida y vuelta
   exacta).

## Tests destacados

- **Privacidad**: defaults; lista completa de `tracking_params` (sin duplicados, en
  minúsculas); utm/fbclid/gclid/hsa_*/pk_*/mtm_*; `allow_params` y `extra_params`
  (case-insensitive y percent-encoded); orden/duplicados/codificación/fragmento; URL
  sin cambios byte a byte; relativas/malformadas/no-http; parámetros sin `=` y
  segmentos vacíos; upgrade https y exclusión de loopback (`localhost`, `*.localhost`,
  `127.0.0.1`, `[::1]`); referer same-site/cross-site/puerto/`psl`/localhost/IPs/
  downgrade/`Off`/`SameOrigin`/`StripAll`/sin `document_url`/sin `Referer`; GPC/DNT
  (añadir, reemplazar en sitio, idempotencia, quitar `DNT`); cabeceras de rastreo;
  client hints en los 3 modos; pipeline completo; deshabilitado; idempotencia;
  `hardening_js` con todas las piezas y sin `</`.
- **Config**: defaults completos; ida y vuelta TOML (custom y default); TOML vacío;
  parcial; campos desconocidos; TOML inválido y tipos incorrectos; enums kebab-case;
  `load` inexistente/ existente/ inválido/ directorio; `save` con creación de
  directorios, doble/triple guardado y sin temporales residuales; `validate` (limpio,
  intervalo con clamp, tema, locale, listen, `lists.enabled`, acumulación de avisos);
  rutas con `storage.data_dir`/`proxy.ca_dir` explícitos y vacíos; `KURUF_DATA_DIR` en
  un binario de test propio (sin carreras con otros tests).

## Limitaciones conocidas

- `save` en Windows sobre un archivo existente borra y renombra (pequeña ventana sin
  archivo); no usa `ReplaceFileW` para no añadir dependencias ni `unsafe`.
- `utf8`/Unicode: la comparación case-insensitive de nombres de parámetros usa
  `str::to_lowercase()` completo; para nombres ASCII (el caso normal) es exacta.
- `hardening_js` es una capa disuasoria (JS de página), no una garantía: una página
  puede redefinir propiedades antes o usar APIs no cubiertas.
- Los cambios de `PrivacyChange`/`SanitizedRequest` no derivan `Serialize`/`Deserialize`
  (el contrato no los pedía); el integrador puede formatearlos con `kind.as_str()` y
  `detail`.
- `rustfmt` no está instalado en el toolchain (`cargo fmt` falla); el código se escribió
  con formato manual consistente.
