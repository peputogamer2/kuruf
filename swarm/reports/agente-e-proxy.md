# Agente E — Informe de cierre (`kuruf-proxy`)

## Estado

- `cargo test -p kuruf-proxy` → **verde** (34 tests, sin `#[ignore]`, solo loopback, sin red externa):
  - 19 tests unitarios en la librería (`ca`, `inject`, `tls`, `lib`).
  - 11 tests de integración HTTP (`tests/http_e2e.rs`).
  - 3 tests de integración HTTPS MITM (`tests/https_mitm.rs`).
  - 1 doctest (el ejemplo de `lib.rs`, compilado con `no_run`).
- `cargo build -p kuruf-proxy --bin kuruf-proxy` → **verde**.
- `cargo clippy -p kuruf-proxy --all-targets` → **sin avisos** en el crate ni en sus tests.
- `cargo doc -p kuruf-proxy --no-deps` → **sin avisos**.
- Humo manual del binario: `--print-ca` imprime rutas, huella y SPKI; arrancado con
  `--listen 127.0.0.1:18787` responde vía `curl.exe -x` con la página 403/502 de marca
  (el `no_proxy=127.0.0.1,localhost,::1` del entorno obliga a `--noproxy ""`).
- Contrato de `docs/CONTRACTS.md` §6 respetado sin cambios de firmas ni nombres. Se
  añadieron solo helpers `#[doc(hidden)]` para tests (`run_with`, `run_with_shutdown`).

## Archivos tocados (solo los propios)

- `crates/kuruf-proxy/Cargo.toml`
- `crates/kuruf-proxy/src/lib.rs` — API pública, `ProxyOptions`, `CaInfo`, `ProxyError`, `run`, `run_with`, `run_with_shutdown`, rustdoc y limitaciones.
- `crates/kuruf-proxy/src/ca.rs` — CA local, validación, extracción SPKI, certificados hoja y caché.
- `crates/kuruf-proxy/src/tls.rs` — `ServerConfig` (MITM) y `ClientConfig` (orígenes) de rustls con `ring`.
- `crates/kuruf-proxy/src/inject.rs` — helpers puros: tipo de recurso, `document_url`, hop-by-hop, cabeceras, inyección HTML, URLs, páginas de marca.
- `crates/kuruf-proxy/src/proxy.rs` — servidor HTTP/1.1, CONNECT+MITM, reenvío, streaming, WebSockets, timeouts, banner.
- `crates/kuruf-proxy/src/main.rs` — bin `kuruf-proxy`.
- `crates/kuruf-proxy/tests/common/mod.rs` — origen HTTP/HTTPS de pruebas, proxy en hilo propio, cliente HTTP/1.1 crudo/TLS, utilidades.
- `crates/kuruf-proxy/tests/http_e2e.rs`, `crates/kuruf-proxy/tests/https_mitm.rs`.
- `swarm/reports/agente-e-proxy.md` (este archivo).

No se tocó nada más. `Cargo.lock` lo actualizó `cargo` al resolver dependencias (no a mano).

## Dependencias (versiones resueltas en `Cargo.lock`)

Directas: `kuruf-engine`, `kuruf-resources`, `kuruf-lists` (path), `tokio 1.55.1`,
`hyper 1.13.1`, `hyper-util 0.1.23`, `http-body-util 0.1.5`, `bytes 1.12.2`,
`rustls 0.23.49` (`ring`,`std`,`tls12`), `tokio-rustls 0.26.6` (`ring`,`tls12`),
`rcgen 0.13.2` (`crypto`,`pem`,`ring`,`x509-parser`), `rustls-pemfile 2.2.0`,
`webpki-roots 0.26.11`, `sha2 0.10.9`, `hex 0.4.3`, `base64 0.22.1`, `clap 4.6.10`, `url 2.5.9`, `time 0.3.55`.
Dev: `serde_json 1.0.157`, `x509-parser 0.16.0`, `sha1 0.10.7`.

Notas:
- `rcgen` se activó con su feature `x509-parser` para poder cargar una CA existente con
  `CertificateParams::from_ca_cert_pem` (validación de `BasicConstraints`, DN, KeyId).
- `webpki-roots 0.26.11` es el "semver trick" que reexporta las raíces de v1
  (`TLS_SERVER_ROOTS: &[TrustAnchor]`); `RootCertStore::extend` las acepta tal cual.
- `rustls::crypto::ring::default_provider()` está marcado `deprecated` desde rustls
  0.23.48 ("no support for post-quantum algorithms"); se usa igualmente (es el proveedor
  pedido en el brief) con `#[allow(deprecated)]`, y además se construyen los builders con
  `builder_with_provider(ring)` explícito para no depender del proveedor global.

## CA local y certificados hoja (`ca.rs`)

- `ensure_ca(ca_dir)` crea `ca.pem` / `ca.key` si no existe ninguno; si existen ambos los
  carga y valida; si solo existe uno, o están corruptos/no emparejados, o el certificado
  no es CA o está caducado → `ProxyError::Cert` **sin sobrescribir** (no se invalida una
  CA que el usuario pudiera tener instalada). Escritura con archivo temporal hermano +
  rename.
- CA: ECDSA P-256 (`PKCS_ECDSA_P256_SHA256`), autofirmada, `CN=Kuruf Local CA, O=Kuruf`,
  `IsCa::Ca(BasicConstraints::Unconstrained)`, KeyUsage `keyCertSign` + `cRLSign` +
  `digitalSignature`, validez 3650 días con 1 día de margen hacia atrás.
- `ensure_ca` es idempotente: al recargar devuelve el mismo `cert_pem`, huella y SPKI, y
  no reescribe archivos (el test lo comprueba byte a byte).
- **Huella SPKI** (`spki_sha256_base64`): SHA-256 en base64 estándar del SubjectPublicKeyInfo
  **completo** (el TLV `SEQUENCE` con su cabecera, no solo el BIT STRING). Se extrae del
  DER del certificado con un recorrido DER mínimo propio (`spki_der_from_cert_der`, sin
  dependencias): `Certificate → tbsCertificate → (saltar [0] version, serialNumber,
  signature, issuer, validity, subject) → subjectPublicKeyInfo`. Verificado en tests de
  dos formas independientes: (1) coincide con `tbs_certificate.subject_pki.raw` de
  `x509-parser`; (2) coincide con el SPKI P-256 montado a mano (`30 59 30 13 06 07
  2a8648ce3d0201 06082a8648ce3d030107 03 42 00 || public_key_raw()` de 65 bytes).
  `fingerprint_sha256` = SHA-256 hex en minúsculas del DER completo del certificado.
- **Hojas**: ECDSA P-256 por host, firmadas por la CA, SAN DNS o IP (vía
  `CertificateParams::new`, que detecta IP), `CN=host`, validez 30 días, KU
  `digitalSignature` + `keyEncipherment`, EKU `serverAuth`, AKI; cacheadas en
  `Mutex<HashMap<String, Arc<LeafCert>>>` con clave normalizada (minúsculas, sin punto
  final ni corchetes) y reemisión si quedan < 2 días de validez. El test unitario valida
  con `x509-parser` CN, SAN DNS/IPv4/IPv6, firma con la clave pública de la CA, EKU, KU,
  AKI y validez; el e2e TLS valida además la cadena real con webpki (DNS `localhost` e IP
  `127.0.0.1`).
- Para firmar hojas se reconstruye en memoria un `Certificate` emisor con los parámetros
  extraídos del PEM y la clave privada (no se guarda ni se sirve; solo aporta DN/AKI/clave).

## Servidor y flujo de una petición (`proxy.rs`)

- `run()` es bloqueante, crea un runtime tokio multi-hilo propio y llama a `serve`.
  Si se invoca desde dentro de otro runtime tokio devuelve `ProxyError::Other` en vez de
  paniquear (comprobado con `Handle::try_current()`).
- `TcpListener::bind(options.listen)`; acepta y lanza una tarea por conexión; sirve
  HTTP/1.1 con `hyper::server::conn::http1` + `TokioIo` y `.with_upgrades()`.
- En modo interactivo (sin `ready`/`shutdown`) imprime el banner en **stderr** (dirección,
  rutas de la CA, huella, SPKI, cómo confiar con `certutil`/`security`/`update-ca-certificates`
  o `--ignore-certificate-errors-spki-list`, y la línea `chrome --proxy-server=... --user-data-dir=...`)
  y atiende `ctrl_c` para salir limpiamente. En modo test no imprime ni toca señales.
- **CONNECT**: parsea la autoridad (`host[:puerto]`, IPv6 entre corchetes; inválido →
  400), toma `hyper::upgrade::on(req)` y responde `200` (hyper no añade cuerpo ni
  Content-Length a un 2xx de CONNECT). Tras el upgrade: hoja on-demand para el host (sin
  resolver DNS), `TlsAcceptor` con ALPN `http/1.1`, handshake con timeout de 15 s, y
  `serve_connection` HTTP/1.1 con `.with_upgrades()` dentro del túnel. Cada petición
  interna reconstruye `https://host[:puerto]/ruta?query` con la autoridad del CONNECT.
- **Petición HTTP normal**: exige URL absoluta `http(s)://…`; si llega origin-form sin
  túnel → 400 en texto plano. Si el esquema no es `http`/`https` → 400.
- **Evaluación**: `request_type` por `Sec-Fetch-Dest` (tabla del brief; `empty` con
  `Upgrade: websocket` → `Websocket`, si no `Xhr`; valor desconocido cae a `Accept`),
  `Upgrade: websocket` → `Websocket`, si no por `Accept` (`text/html`/`application/xhtml+xml`
  → Document, `text/css` → Stylesheet, `image/` → Image, `javascript` → Script, resto →
  Other; `Sec-Fetch-Mode: navigate` sin Accept → Document). `document_url` = `Referer`
  solo si es URL `http(s)` absoluta parseable y el tipo no es Document. Se llama a
  `shield.check(&ShieldRequest { url, document_url, request_type, method, headers })`.
- **Block**: Document → `403` con página HTML de marca (tema oscuro, CSS inline, sin
  recursos externos, URL y filtro causante escapados con `html_escape`, `Cache-Control:
  no-store`); resto → `204` sin cuerpo. **Redirect(token)**: `kuruf_resources::redirect`
  → `200` con `Content-Type` del recurso, cuerpo exacto, `Cache-Control: no-store`,
  `Access-Control-Allow-Origin: *`; token inexistente → se trata como Block.
- **Allow**: se reenvía a `verdict.url` (saneada por privacidad + `$removeparam`).
  Cabeceras al origen: `Host` correcto del destino; se eliminan hop-by-hop (lista
  estándar + tokens de `Connection`/`Proxy-Connection`), `Proxy-*`, `Accept-Encoding`,
  `Content-Length`, `Expect`; se añade `Accept-Encoding: identity` y `Connection: close`
  (una conexión nueva al origen por petición, sin pooling); el `Referer` es el que venga
  en `verdict.headers` (si el escudo lo quitó, no se reañade). Cuerpo de la petición
  recolectado con `Limited` a 32 MiB (exceso → `413`).
- **Conexión al origen**: TCP con timeout global de 20 s para conectar + TLS + handshake
  HTTP/1.1 + cabeceras de respuesta. TLS de cliente con `webpki-roots` + raíces extra,
  SNI = host y validación estricta de certificado/nombre (IP literales usan IP SAN).
  Cualquier fallo (DNS, conexión rechazada, TLS, handshake, timeout) → `502`: HTML de
  marca si era Document, texto plano `502 Bad Gateway` en el resto, sin detalles internos.
- **Respuesta**: se copian estado y cabeceras quitando hop-by-hop (incluidos tokens de
  `Connection` del origen) y `Proxy-*`, conservando multi-valor (`Set-Cookie`, etc.).
  - Si el `Content-Type` es HTML (`text/html` o `application/xhtml+xml`), hay algún
    flag de inyección activo, no es `HEAD`, no es 1xx/204/304, no es `206`/`Content-Range`
    y el `Content-Encoding` es ausente/`identity` → se bufferiza el cuerpo (límite 32 MiB,
    timeout 30 s; exceso/error → 502), se llama a `shield.page_injection(&verdict.url)`, se
    construye el snippet con CSS si `inject_cosmetics && !css.is_empty()` y JS si
    `inject_scriptlets && !js.is_empty()` (también en sitios de confianza si hay hardening
    de privacidad, aunque `css` esté vacío), se inserta antes del primer `</head>` (sin
    distinguir mayúsculas), si no antes de `</body>`, si no al principio, se recalcula
    `Content-Length` exacto y se descarta el `Content-Length` original.
  - `</script` y `</style` (sin distinguir mayúsculas) se neutralizan a `<\/script` /
    `<\/style` dentro del JS/CSS inyectado.
  - CSP: cada valor de `verdict.csp` se añade como cabecera `Content-Security-Policy`
    adicional (append; no sustituye las del sitio).
  - Resto de respuestas (binarios, JS, descargas, `HEAD`, 1xx/204/304, HTML comprimido o
    parcial): pass-through en streaming del `Incoming` (sin bufferizar). Se conserva el
    `Content-Length` del origen si existe; si no, hyper trocea (`chunked`) hacia el cliente.
    `HEAD`/204/304 no llevan cuerpo.
- **WebSockets**: no se hace *peek* del TLS; se detecta `Upgrade: websocket` ya en la
  petición HTTP descifrada (tanto en proxy HTTP como dentro del túnel MITM), se evalúa con
  el escudo como `RequestType::Websocket` y, si se permite, se abre TCP/TLS al origen, se
  reenvía el handshake (cabeceras saneadas + `Upgrade`/`Connection`) y se leen las
  cabeceras de respuesta. Si el origen responde `101`, se devuelve ese `101` con sus
  cabeceras a hyper y, cuando `hyper::upgrade::on(req)` entrega el socket del cliente, se
  escribe cualquier resto ya leído del origen y se empalman ambos sentidos con
  `tokio::io::copy_bidirectional` (funciona igual sobre TLS del MITM). Si el origen
  rechaza el Upgrade, se reenvía su respuesta con cuerpo pequeño best-effort (hasta
  64 KiB). Probado e2e con `ws://` por proxy HTTP y `wss://` dentro del túnel MITM
  (eco de bytes en ambos sentidos).

## Bin `kuruf-proxy` (`main.rs`)

Flags: `--config PATH`, `--listen ADDR`, `--no-cosmetics`, `--no-scriptlets`,
`--ca-dir PATH`, `--print-ca`. Carga `Config` (ruta indicada o
`Config::default_config_path()`), aplica `validate()` en memoria, arma las listas activas
igual que la CLI (`ListStore` en `config.lists_dir()`, ids de `lists.enabled` +
`extra_subscriptions`, saltando `kuruf-internal`, avisando por stderr de las que faltan en
caché) y construye el escudo con `Shield::from_config_with_internal`. `--print-ca` crea
la CA si hace falta e imprime rutas, huella, SPKI y la opción
`--ignore-certificate-errors-spki-list=…` y sale. `--listen`/`--ca-dir` pisan la config;
`--no-cosmetics`/`--no-scriptlets` desactivan cada inyección por separado.

## Tests

Unitarios (19):
- `ca`: creación e idempotencia de `ensure_ca` (contenido, validez, ECDSA P-256, CN,
  BasicConstraints, KeyUsage), huella/SPKI contra `x509-parser` y contra la construcción
  manual P-256, rechazo de CA incompleta/corrupta/no-CA/clave no emparejada (sin
  sobrescribir), hojas para dominio/IPv4/IPv6 (CN, SAN, firma, EKU, KU, AKI, validez,
  caché y normalización de host, clave PKCS#8 aceptada por rustls), constantes.
- `inject`: mapeo `Sec-Fetch-Dest`/`Accept`/Upgrade, `document_url` desde `Referer`,
  detección HTML (incluye `charset` y rechaza `text/htmlx`), `Content-Encoding`,
  hop-by-hop + tokens de `Connection` + `Proxy-*`, cabeceras upstream (Host único,
  identity, sin Accept-Encoding original, Referer solo si sigue en el veredicto),
  cabeceras de cliente (CL recalculado vs conservado, CSP append, multi-valor,
  Content-Encoding), posiciones de inyección (`</head>`, `</body>`, inicio, primer
  `</head>`), escape de `</script`/`</style` en mayúsculas mezcladas, snippet con CSS/JS o
  ambos, `parse_authority`/`host_header_for`/`tunnel_url` (IPv6, puertos, casos inválidos),
  páginas de marca escapadas y sin recursos externos.
- `tls`: `ServerName` DNS/IP/ inválido, `ClientConfig` con raíces Mozilla, raíz extra
  basura rechazada, ALPN `http/1.1`.
- `lib`: `Display`/`source` de `ProxyError`.

Integración HTTP (`tests/http_e2e.rs`, 11 tests):
1. Bloqueo antes de conectar (`||ads.test^$third-party` con `Referer` local → 204 sin DNS),
   documento bloqueado (403 HTML de marca, URL y filtro, sin scripts, `no-store`, CL
   correcto, también con `Sec-Fetch-Dest: document`), WebSocket bloqueado (`$websocket` →
   204), `$redirect` con token inexistente → 204, 0 hits en el origen, stats del escudo.
2. Inyección en `/page` (CSS `.ad-box`, scriptlet `set-constant`, hardening
   `globalPrivacyControl`, antes de `</head>`, HTML original intacto al quitar el snippet,
   CL exacto, cabeceras recibidas por el origen), `/body-only` (antes de `</body>`),
   `/fragment` (al inicio), `/app.js` y `/image.png` byte a byte, streaming chunked
   (`/stream`) y HTML chunked del origen (`/stream-html` → bufferiza, inyecta, CL y sin
   `Transfer-Encoding`), `HEAD /page` (sin cuerpo, CL original), keep-alive en una sola
   conexión durante todo el test.
3. Flags de inyección: solo CSS, solo JS y ninguno (HTML intacto).
4. Privacidad y `$removeparam`: URL sin `utm_source`/`fbclid`/`extra`, sin `X-Client-Data`
   ni `Sec-CH-UA-Full-Version-List`, `Sec-CH-UA` conservada, `Sec-GPC: 1`, Referer
   eliminado en https→http y recortado a origen en http→http cross-site, `Host`,
   `Accept-Encoding: identity`, `Connection: close`, hop-by-hop/`Proxy-*` fuera, Host/CL
   únicos; `ReferrerPolicy::StripAll` quita el Referer.
5. `$redirect=noopjs`, `redirect-rule` con bloqueo `$script`, `noop.png` con bytes PNG,
   alias `noopframe` → `noop.html`: 200, MIME, `Cache-Control: no-store`,
   `Access-Control-Allow-Origin: *`, cuerpo idéntico al recurso.
6. CSP: `$csp` añadido como cabecera extra conservando la del sitio (2 cabeceras);
   no se añade en subrecursos.
7. Sitios de confianza: por `filters.trusted_sites` y por `@@||…^$document` → sin CSS ni
   scriptlets y tráfico sin bloquear; con hardening activo sí se inyecta solo el JS de
   privacidad; control sin confianza que sí inyecta y bloquea.
8. Origen caído → 502 (HTML de marca en documento, texto plano en subrecurso, sin
   filtrar dirección ni detalles) y el proxy sigue sirviendo después.
9. Origin-form sin túnel → 400; esquema no soportado → 400; POST con cuerpo llega íntegro
   (método, cuerpo, `Content-Length`, `Content-Type`).
10. WebSocket por proxy HTTP: 101 con `Sec-WebSocket-Accept`, eco bidireccional, el origen
    recibe `Upgrade`/`Connection`/`Sec-WebSocket-Key`.
11. `run()` dentro de runtime tokio → `ProxyError::Other` sin pánico; puerto ocupado →
    `ProxyError::Bind`.

Integración HTTPS MITM (`tests/https_mitm.rs`, 3 tests):
1. Origen HTTPS local (CA de prueba + hoja `localhost`/`127.0.0.1`, ALPN `http/1.1`).
   Cliente: `CONNECT localhost:PUERTO` → 200 → TLS con rustls confiando **solo** en la CA
   de Kürüf y SNI `localhost` → `GET /page` → HTML inyectado con CL correcto y original
   intacto; `GET /echo` en la misma conexión TLS (keep-alive) con privacidad +
   `$removeparam`; `/app.js` y `/image.png` binarios exactos; `CONNECT ads.test:443`
   (host inexistente, sin DNS) → 204 por `$script` con `Referer`; `CONNECT blocked.test`
   → 403 HTML de marca dentro del túnel; `CONNECT 127.0.0.1` con SNI IP → 200 inyectado
   (valida la hoja con IP SAN y el upstream TLS con IP SAN).
2. Origen HTTPS con CA no confiada por el proxy → 502 HTML de marca sin filtrar detalles
   y sin que el origen reciba la petición (valida la verificación estricta del upstream).
3. `wss://` dentro del túnel MITM: Upgrade WebSocket sobre TLS → 101 → eco de bytes a
   través de TLS cliente ⇄ proxy ⇄ TLS origen.

## Limitaciones reales (honestas)

- **Solo HTTP/1.1**: no hay HTTP/2 ni HTTP/3; dentro del túnel se fuerza ALPN `http/1.1`
  (los navegadores lo aceptan y usan HTTP/1.1 con el proxy). Tampoco se soportan
  peticiones HTTP/2 prior-knowledge al proxy.
- **Sin compresión**: se pide `Accept-Encoding: identity` a todos los orígenes para poder
  inyectar HTML (trade-off: más bytes en red y algo más de latencia). No hay
  descompresores; si un origen responde comprimido de todos modos, la respuesta se
  reenvía tal cual sin inyectar (se conserva `Content-Encoding` y `Content-Length`).
- **Límites de buffer**: peticiones > 32 MiB → `413`; respuestas HTML > 32 MiB → `502`
  (no se hace streaming+inyección). El resto de respuestas (incluidas descargas grandes)
  van en streaming. El caso de límite exacto no está cubierto por tests e2e (sí el
  streaming chunked y el bufferizado).
- **Codificación del HTML**: la búsqueda de `</head>`/`</body>` y la inserción asumen
  codificaciones compatibles con ASCII (UTF-8, Latin-1). En UTF-16 u otras el marcado no
  se detecta con fiabilidad; no se consulta `Content-Type charset` ni BOM.
- **Upgrade http→https de privacidad**: el código usa el esquema de `verdict.url` para
  elegir TLS en el upstream, pero no hay test e2e local del salto porque
  `PrivacyEngine` exime a los hosts loopback (`localhost`, `127.0.0.1`, `[::1]`), que son
  los únicos orígenes offline posibles; la conexión TLS al origen sí está probada en los
  tests MITM.
- **Raíces TLS del upstream**: se usan las raíces Mozilla de `webpki-roots` (más las
  `extra_upstream_roots` de tests); **no** se usa el almacén del sistema operativo. Sitios
  con CA corporativa/privada instalada en el sistema fallarán con 502 salvo que se añada
  su raíz. Sin pinning ni HSTS propio.
- **WebSockets**: se tunelan en bruto (sin inspeccionar frames) tras el handshake; el
  `Origin`/`Cookie` pasan tal cual los haya dejado el escudo. Si el origen rechaza el
  Upgrade, el cuerpo de rechazo se reenvía best-effort (hasta 64 KiB, con timeouts
  cortos); si el rechazo viene con `Transfer-Encoding: chunked`, el cuerpo puede no
  decodificarse correctamente (caso raro). No se prueban extensiones tipo
  `permessage-deflate` (no hace falta: el túnel es opaco).
- **Una conexión al origen por petición** (`Connection: close`): sin pooling ni reutilización
  de conexiones upstream; más coste de handshakes (TCP/TLS) que un proxy con keep-alive.
- **Sin `$removeheader`/filtros HTML**: `PageInjection.html_filters` (`##^…`) se ignoran;
  no se aplican cabeceras `$removeheader` (el motor tampoco las soporta). El CSP del
  filtro se añade pero no se valida semánticamente su sintaxis.
- **Sin caché HTTP ni compartición** entre peticiones: cada petición se evalúa y reenvía;
  la caché del navegador sigue funcionando (ETag/304 pasan sin inyectar).
- **Clave de la CA en disco**: `ca.key` es un archivo normal del usuario; en Windows no se
  refuerza la ACL (no se usan APIs nativas). La CA no caduca a los 10 años sin aviso: si
  caduca, `ensure_ca` devuelve `ProxyError::Cert` pidiendo borrar y regenerar.
- **Caché de hojas** sin cota de tamaño (una entrada por host visto, con reemisión a los
  ~28 días); en sesiones muy largas con miles de hosts crece modestamente.
- **Direcciones IP en `Host`/CONNECT**: se normalizan (IPv6 sin corchetes en interno, con
  corchetes al formatear); `parse_authority` rechaza IPv6 sin corchetes y puertos 0/no
  numéricos. No se soportan nombres IDN sin punycode en CONNECT (los navegadores envían
  punycode).
- **`413`/`400`**: tras un cuerpo excesivo o malformado la conexión del cliente puede
  cerrarse (hiper gestiona el drenado); no es reutilizable en todos los casos.
- **Tests**: el límite de 32 MiB, el `ctrl_c`, el banner en stderr y el caso
  `http→https` no tienen test automático (sí el resto del comportamiento). El humo del
  binario es manual.

## Conclusión

`kuruf-proxy` queda funcional de extremo a extremo en HTTP/1.1 + CONNECT/MITM con CA
propia, bloqueo/redirección/privacidad vía `Shield`, inyección de CSS/JS con escape,
CSP append, streaming de respuestas no HTML, WebSockets (ws y wss) y binario `kuruf-proxy`
con carga de configuración y listas en caché. Los 34 tests pasan offline y el binario
compila sin avisos.
