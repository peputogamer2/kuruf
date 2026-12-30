# Agente B — `kuruf-privacy` + `kuruf-config`

Eres el dueño de la capa de privacidad de peticiones y de la configuración TOML de
Kürüf. Lee primero `docs/CONTRACTS.md` (sección 3) y `swarm/README.md`.

## Archivos que posees

- `crates/kuruf-privacy/**`
- `crates/kuruf-config/**`
- `swarm/reports/agente-b-privacy-config.md`

No edites nada más (salvo añadir dependencias en los `Cargo.toml` de esos dos crates).

## Entregables

### 1. `kuruf-privacy`

Implementa exactamente la API y semántica de la sección 3.1 del contrato:
`PrivacyConfig`, `PrivacyEngine::{new, config, set_config, tracking_params,
is_tracking_header, clean_url, sanitize_request, hardening_js}`, `SanitizedRequest`,
`PrivacyChange`, `PrivacyChangeKind`, `ReferrerPolicy`, `ClientHintsMode`.

Puntos críticos:

- **clean_url**: lista base amplia de parámetros (los del contrato y algunos más
  conocidos si quieres), prefijos `utm_`, `hsa_`, `pk_`, `mtm_`; comparación
  case-insensitive sobre el nombre decodificado; `allow_params` gana siempre;
  `extra_params` añade; conserva orden, duplicados, codificación y fragmento del resto;
  si no quita nada devuelve la URL original byte a byte. Solo http/https.
- **Referer**: recalcula desde `document_url` según política (same-site = mismo dominio
  registrable con `psl`; fallback por etiquetas para IP/localhost). `Off` deja el
  `Referer` entrante tal cual; si no hay `document_url`, no toca el `Referer` entrante.
  Quita el `Referer` en downgrade https→http.
- **Cabeceras**: GPC (`Sec-GPC: 1`), DNT (`DNT: 1`; si `send_dnt=false` y venía, se
  elimina), cabeceras de rastreo (`x-client-data`, `x-chrome-connected`,
  `x-chrome-variations`), client hints (`Minimize` quita las de alta entropía; `Disable`
  quita todas las `sec-ch-ua*`). Conserva el orden de las cabeceras no tocadas; si la
  cabecera existe y se reemplaza, reemplaza en el sitio (o quita y añade al final: elige
  y documenta).
- **https_upgrade**: solo http→https, no loopback.
- **Deshabilitado** (`config.enabled=false`): `sanitize_request` devuelve url y
  cabeceras idénticas, sin cambios, `hardening_js()` = "".
- **hardening_js**: IIFE ES5-ish (compatible), try/catch, `globalPrivacyControl`,
  `doNotTrack`, WebRTC opcional. Sin caracteres `</script>` literales.
- Dependencias: `url`, `psl`, `serde`, `regex` opcional. (No necesitas `thiserror`.)
- **Tests** (en `tests/` + unitarios): utm/gclid/fbclid/hsa_*/pk_*/mtm_*, allow_params,
  extra_params, duplicados, fragmento, URL inválida/relativa, mayúsculas/percent-encoding,
  sin cambios = URL original; referer same-site/cross-site/downgrade/Off/SameOrigin/
  StripAll/sin document_url; GPC/DNT; client hints en 3 modos; strip headers; upgrade y
  loopback; deshabilitado; `hardening_js` contiene las piezas esperadas.

### 2. `kuruf-config`

Implementa la API y el esquema de la sección 3.2: `Config`, `GeneralConfig`,
`FiltersConfig`, `ListsConfig`, `Subscription`, `ProxyConfig`, `StorageConfig`,
`ConfigError`, `Config::{load, from_toml_str, to_toml_string, save, validate,
default_data_dir, data_dir, lists_dir, profile_dir, ca_dir, default_config_path}` y
`Default`.

Puntos críticos:

- Depende de `kuruf-privacy` (campo `privacy: PrivacyConfig`). Añade
  `kuruf-privacy = { path = "../kuruf-privacy" }` a tu `Cargo.toml` de config.
- `#[serde(default)]` en todos los structs; campos desconocidos ignorados; TOML parcial
  válido.
- `Config::load`: si el archivo no existe → `Config::default()` (sin error). Otros
  errores de IO → `ConfigError::Io`.
- `save`: crea directorios padre, escribe en archivo temporal en el mismo directorio y
  renombra (en Windows, `std::fs::rename` sobre archivo existente puede fallar: borra el
  destino antes o usa `replace`; hazlo robusto y pruébalo guardando dos veces).
- `validate`: corrige `lists.update_interval_hours` fuera de 1..=720 (a 24 o clamp),
  `generate` avisos; `proxy.listen` no parseable como `SocketAddr` → restablece
  `127.0.0.1:8787`; `general.theme` inválido → `kuruf-dark`; `locale` vacío → `es`;
  elimina ids vacíos/duplicados de `lists.enabled`; devuelve `Err(avisos)` solo si hubo
  correcciones (o `Ok(())` si todo estaba bien); documenta.
- `default_data_dir`: `KURUF_DATA_DIR` (si no está vacío) > Windows `%APPDATA%\Kuruf` >
  Linux `~/.local/share/kuruf` > macOS `~/Library/Application Support/Kuruf`.
- Tests: ida y vuelta TOML, defaults completos, archivo inexistente, parcial, TOML
  inválido → error, validate, save doble, `data_dir` con `storage.data_dir` explícito,
  `lists_dir/profile_dir/ca_dir`.

## Flujo de trabajo

1. Implementa `kuruf-privacy` + tests; `cargo test -p kuruf-privacy`.
2. Implementa `kuruf-config` + tests; `cargo test -p kuruf-config`.
3. Escribe `swarm/reports/agente-b-privacy-config.md` y responde con resumen.

Mantén el código claro y sin dependencias innecesarias (compilación rápida).
