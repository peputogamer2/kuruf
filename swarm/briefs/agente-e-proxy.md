# Agente E — `kuruf-proxy` (proxy local HTTP/HTTPS con MITM)

Eres el dueño del proxy que hace que el escudo Kürüf funcione **hoy** con cualquier
Chromium (y con el fork cuando esté compilado): intercepta HTTP y HTTPS (MITM con CA
local), aplica `kuruf_engine::Shield` a cada petición y respuesta, inyecta cosmética y
scriptlets en el HTML. Lee `docs/CONTRACTS.md` (sección 6 y la API de `kuruf-engine`),
`swarm/README.md` y el código real de `crates/kuruf-engine/src/lib.rs`.

## Archivos que posees

- `crates/kuruf-proxy/**` (Cargo.toml, src/lib.rs, src/main.rs, módulos, tests)
- `swarm/reports/agente-e-proxy.md`

No toques otros crates ni archivos del repo. No hagas commits.

## Entorno

Windows + PowerShell 5.1. Antes de cargo: `$env:Path = "$env:USERPROFILE\.cargo\bin;C:\Users\Isban\scoop\apps\mingw-winlibs\current\bin;$env:Path"`.
No uses `&&` (usa `;`). Rust 1.101.0 `x86_64-pc-windows-gnu`. `gcc` (WinLibs) ya
funciona para compilar `ring` (probado). Carpetas `kuruf-engine`, `kuruf-adblock`,
`kuruf-resources`, `kuruf-config`, `kuruf-lists` ya compilan y tienen tests; puedes
leerlas para conocer las APIs exactas.

## Dependencias sugeridas (edita `crates/kuruf-proxy/Cargo.toml`)

`kuruf-engine`, `kuruf-resources` (path), `tokio = { version = "1", features = ["rt-multi-thread","net","io-util","sync","macros","time","signal"] }`,
`hyper = { version = "1", features = ["http1","server","client"] }`,
`hyper-util = { version = "0.1", features = ["tokio","http1"] }`,
`http-body-util = "0.1"`, `bytes = "1"`,
`rustls = { version = "0.23", default-features = false, features = ["ring","std","tls12"] }`,
`tokio-rustls = { version = "0.26", default-features = false, features = ["ring","tls12"] }`,
`rcgen = "0.13"` (o la versión que funcione; revisa su API real con `cargo doc`/fuente),
`rustls-pemfile = "2"`, `webpki-roots = "0.26"` (o la vigente; raíces Mozilla para el
cliente TLS hacia los orígenes), `sha2 = "0.10"`, `hex = "0.4"`, `base64 = "0.22"`,
`clap = { version = "4", features = ["derive"] }` para el bin si lo haces con clap.
Instala el proveedor criptográfico `ring` de rustls explícitamente al inicio de `run`
(`rustls::crypto::ring::default_provider().install_default()`), por si acaso.

## API a implementar (contrato, sección 6)

```rust
pub struct ProxyOptions { pub listen: SocketAddr, pub inject_cosmetics: bool, pub inject_scriptlets: bool, pub ca_dir: PathBuf }
pub struct CaInfo { pub cert_path: PathBuf, pub key_path: PathBuf, pub cert_pem: String, pub fingerprint_sha256: String, pub spki_sha256_base64: String }
pub enum ProxyError { Io(std::io::Error), Tls(String), Cert(String), Bind(String), Other(String) } // Display + Error

pub fn ensure_ca(ca_dir: &Path) -> Result<CaInfo, ProxyError>;
pub fn run(shield: Arc<Shield>, options: ProxyOptions) -> Result<(), ProxyError>; // bloqueante; crea runtime tokio dentro
```
Además, un binario `kuruf-proxy` (`src/main.rs`) con flags `--config PATH`,
`--listen ADDR`, `--no-cosmetics`, `--no-scriptlets`, `--ca-dir PATH`, `--print-ca`
(imprime la ruta del CA y el SPKI hash y sale). El bin carga `Config` (ruta o
`Config::default_config_path()`), arma las listas igual que la CLI (ver
`crates/kuruf-cli/src/main.rs`: listas activas desde `ListStore` en `config.lists_dir()`
+ lista interna vía `Shield::from_config_with_internal`), e invoca `run()`.

## Comportamiento del proxy

### 1. CA local y certificados hoja

- `ensure_ca(ca_dir)`: crea `ca.pem` (certificado PEM) y `ca.key` (clave privada PKCS#8
  PEM) si no existen; si existen, los carga y valida. CA ECDSA P-256 autofirmada
  (`IsCa::Ca(BasicConstraints::Unconstrained)`, KeyUsage keyCertSign/cRLSign/
  digitalSignature, CN "Kuruf Local CA", validez ~10 años). `cert_pem` = PEM del cert.
  `fingerprint_sha256` = SHA-256 hex del DER del certificado. `spki_sha256_base64` =
  SHA-256 en base64 del SubjectPublicKeyInfo (los bytes DER del SPKI, no el BIT STRING
  interno; es lo que espera `--ignore-certificate-errors-spki-list` de Chromium; si
  tienes dudas, calcula el SPKI con `x509-parser` o extrae la parte pública del DER;
  documenta cómo lo calculaste y verifícalo en un test con un cert conocido si puedes).
- Certificados hoja por host: generados on-demand con rcgen, firmados por la CA,
  SAN con el hostname (o IP SAN si es IP), CN = host, validez corta (~30 días),
  ECDSA P-256, reutilizados en memoria (`Mutex<HashMap<String, ...>>`). Deben incluir
  `ExtendedKeyUsage::ServerAuth` y `KeyUsage digitalSignature/keyEncipherment`.
- Al arrancar, imprime en stderr (stdout no, para no ensuciar) instrucciones claras:
  ruta del CA, cómo confiar en él (instalar en el almacén del sistema o usar
  `--ignore-certificate-errors-spki-list=<spki>`), y cómo lanzar Chromium:
  `chrome --proxy-server=http://<listen> --user-data-dir=...`.

### 2. Aceptación de conexiones y CONNECT

- `TcpListener::bind(options.listen)` → acepta conexiones; por cada una lanza tarea.
- Sirve HTTP/1.1 con `hyper::server::conn::http1` + `hyper_util::rt::TokioIo`.
- **HTTP normal** (el cliente envía `GET http://host/path HTTP/1.1`): el URI de la
  petición es absoluto. Reenvía y filtra.
- **CONNECT host:port**: responde `200 Connection Established` y usa
  `hyper::upgrade::on(req)` para quedarse con el socket. Luego:
  - Hace `TlsAcceptor` (rustls ServerConfig con certificado hoja para `host`, ALPN
    `http/1.1`) sobre el socket.
  - Sirve HTTP/1.1 dentro del túnel TLS; las peticiones llegan en forma origen
    (`/path`) y se reconstruye la URL `https://host[:port]/path`.
  - **WebSockets** (Upgrade: websocket): si puedes, haz *peek* del primer bloque de la
    conexión TLS (lee hasta `\r\n\r\n`), detecta `Upgrade: websocket`, abre túnel TLS
    al origen y empalma bytes en ambos sentidos con `tokio::io::copy_bidirectional`
    (reinyectando los bytes ya leídos). Si no te da el tiempo, documenta la limitación
    en el reporte y devuelve un error claro; no dejes que rompa el resto.
- Mantén HTTP/1.1 keep-alive entre peticiones del mismo cliente (hyper lo hace si
  devuelves respuestas con Content-Length correcto).
- No hagas ninguna conexión de red salvo a los orígenes que el cliente pidió.

### 3. Manejo de una petición (HTTP y dentro del túnel HTTPS)

1. **URL completa**: `http://host:port/path?query` o `https://...`; conserva el puerto
   por defecto implícito. Host de la URL (no confíes en `Host` para el destino en HTTP
   absoluto; normaliza).
2. **Tipo de recurso** (`kuruf_engine::RequestType`): por `Sec-Fetch-Dest` si viene
   (`document`→Document, `iframe`/`frame`→Subdocument, `script`/`worker`→Script,
   `image`→Image, `style`→Stylesheet, `font`→Font, `video`/`audio`/`track`→Media,
   `empty`→Xhr/Other, `embed`/`object`→Other); si no, por `Accept`:
   `text/html`→Document, `text/css`→Stylesheet, `image/`→Image, `javascript`→Script,
   si no `Other`. `Sec-Fetch-Mode: navigate` + Accept html → Document.
3. **document_url**: usa el `Referer` entrante si existe (URL de la página origen);
   para navegaciones de documento, `None`. No pasa nada si es inválido.
4. Construye `ShieldRequest` con URL, document_url, tipo, método y cabeceras entrantes
   (como pares `(nombre, valor)`).
5. `let verdict = shield.check(&req);` → `VerdictAction`:
   - **Block**:
     - Si es navegación de documento (`request_type == Document`): responde `403` con
       una página HTML mínima de marca Kürüf ("Bloqueado por Kürüf", URL, filtro
       causante escapado, estilo inline oscuro; sin recursos externos).
     - Otros: responde `204 No Content` sin cuerpo (con `Content-Length: 0`? 204 no
       debe llevar cuerpo; hyper lo maneja).
   - **Redirect(token)**: `kuruf_resources::redirect(token)` → si existe, responde
     `200` con su `mime` y cuerpo, `Cache-Control: no-store`, `Access-Control-Allow-Origin: *`
     (para que scripts/imágenes sustituidos no rompan CORS). Si no existe, trata como Block.
   - **Allow**: reenvía a `verdict.url` (¡URL ya saneada por privacidad y
     `$removeparam`!) con las cabeceras `verdict.headers`, añadiendo:
     - `Host` correcto del destino;
     - `Accept-Encoding: identity` (quita la del cliente) para recibir HTML sin
       comprimir y poder inyectar (documenta el trade-off; no añadas descompresores);
     - elimina cabeceras hop-by-hop (`connection`, `keep-alive`, `proxy-connection`,
       `proxy-authenticate`, `proxy-authorization`, `te`, `trailer`, `transfer-encoding`,
       `upgrade` y las listadas en `Connection`), `Proxy-*` y `Accept-Encoding` original.
     - Quita `Referer` si el veredicto lo eliminó (ya viene en `verdict.headers`).
   - Si `verdict.url` cambia de esquema http→https (upgrade de privacidad), conecta por
     TLS al puerto correspondiente.
6. **Reenvío al origen**:
   - Cliente HTTP/1.1 con hyper (`hyper::client::conn::http1::handshake`) sobre
     `TokioIo<TcpStream>` (http) o `TokioIo<TlsStream<TcpStream>>` (https, con
     `ClientConfig` + `webpki-roots`, SNI = host; valida certificados y nombre).
   - Cuerpo de la petición: recolecta el `Incoming` con límite razonable (p. ej. 32 MiB;
     si se excede → 413). Para `GET`/`HEAD` sin cuerpo, vacío.
   - **Respuesta**: si es HTML inyectable → bufferiza con límite (p. ej. 32 MiB) y
     procesa; si no (binarios, descargas, streaming grande), intenta hacer pass-through
     del cuerpo sin bufferizarlo (con `BoxBody`/`StreamBody` sobre los frames de
     `Incoming`); si te resulta demasiado complejo, bufferiza con un límite generoso
     (64 MiB) y documenta la limitación (descargas grandes fallarán o consumirán
     memoria). Prioriza que la navegación normal funcione.
7. **Respuesta al cliente**:
   - Copia estado y cabeceras del origen eliminando hop-by-hop y `Content-Length`
     (recalcúlalo con el cuerpo final; si hubs reprogramado quita `Content-Encoding`).
   - **CSP**: si `!verdict.csp.is_empty()` añade cada valor como cabecera
     `Content-Security-Policy` (append; no sustituyas las del sitio).
   - **Inyección HTML**: si el cuerpo es HTML (`Content-Type` empieza por `text/html` o
     `application/xhtml+xml`), y `options.inject_cosmetics || options.inject_scriptlets`:
     - `let inj = shield.page_injection(&final_url);` (URL final de la petición; para
       navegaciones suele ser `verdict.url`; tras redirecciones HTTP del origen, el
       navegador pedirá la nueva URL y se inyectará allí).
     - CSS si `inject_cosmetics && !inj.css.is_empty()`:
       `<style id="kuruf-cosmetic">…</style>`.
     - JS si `inject_scriptlets && !inj.js.is_empty()`:
       `<script id="kuruf-shield" data-kuruf="page">…</script>` (sustituye `</script`
       por `<\/script` dentro del JS por seguridad).
     - Inserta ambos antes de `</head>` (case-insensitive, primer `</head>`), si no
       antes de `</body>`, si no al principio del documento (para HTML completo; si no
       hay `<html`/`<!doctype`, inserta al inicio). Recalcula `Content-Length`.
     - No inyectes en `Content-Type` que no sea HTML ni en respuestas a `HEAD` ni en
       estados 1xx/204/304. No inyectes si `inj.trusted` (no habrá css/js de filtros,
       pero sí puede haber hardening de privacidad en js: si `!inj.js.is_empty()`,
       inyéctalo igualmente).
     - Para iframes (Subdocument) también se puede inyectar (misma lógica); si
       `request_type` es Document o Subdocument o el Content-Type es HTML, inyecta.
8. **Errores**: origen inalcanzable / TLS fallido / timeout (p. ej. 20 s conectar+leer
   cabeceras; usa timeouts de tokio) → `502 Bad Gateway` (HTML si era documento, texto
   si no) con mensaje breve, sin filtrar detalles internos sensibles. Nunca pánico por
   petición.

### 4. Detalles de implementación

- `run(shield, options)` es bloqueante: `tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(async move { ... })`.
  Acepta conexiones en bucle; `ctrl_c` opcional para salir limpiamente.
- Para los tests de integración HTTPS sin red: crea una función interna
  `run_with(shield, options, extra_upstream_roots: Vec<CertificateDer<'static>>, ready: Option<oneshot::Sender<SocketAddr>>)`
  (privada o `#[doc(hidden)] pub`) que use `run` con raíces extra y notifique la
  dirección real (si `listen.port() == 0`, el puerto asignado por el SO). Los tests
  dentro del crate pueden usarla con un origen TLS local firmado por una CA de prueba.
- Código claro, modular: `ca.rs`, `tls.rs`, `proxy.rs` (servidor y handler), `inject.rs`
  (inyección/headers), `lib.rs`, `main.rs`. `unsafe` innecesario: no.

## Tests obligatorios (offline, `cargo test -p kuruf-proxy`)

- Unitarios: `ensure_ca` crea archivos y es idempotente (mismo cert al recargar);
  fingerprint/spki con longitudes correctas; generación de hoja para dominio e IP;
  helpers de tipo de recurso; detección HTML; inyección antes de `</head>`/`</body>`/
  al inicio; escape de `</script`; eliminación de hop-by-hop; construcción de URL.
- Integración HTTP de extremo a extremo:
  - Origen HTTP local (tokio/hyper) que sirve `/page` (HTML), `/app.js` (JS),
    `/image.png`, `/echo` (devuelve método+headers recibidos en JSON) y cuenta hits.
  - Proxy en `127.0.0.1:0` (con `run_with` + oneshot de dirección), en `spawn_blocking`
    o hilo con runtime propio; cliente: petición HTTP/1.1 cruda por TcpStream (o hyper
    client) con URL absoluta `http://127.0.0.1:ORIGIN/page`.
  - Casos:
    1. Lista de prueba con `||ads.test^$third-party` (o un filtro que coincida con una
       URL local `http://ads.test/...` sin resolver DNS: la petición debe bloquearse
       ANTES de conectar; verifica 204 y que no hay conexión). Para un bloqueo de
       documento, 403 HTML con "Kürüf".
    2. HTML de `/page` llega con `<style id="kuruf-cosmetic">` y `<script id="kuruf-shield"`
       inyectados (lista de prueba con `##.ad-box` y `##+js(set-constant, foo, true)`),
       Content-Length correcto, y el HTML original intacto.
    3. Privacidad: petición a `/echo?...utm_source=x&keep=1` con cabeceras
       `X-Client-Data`, `Sec-CH-UA-Full-Version-List`, `Referer` desde otra web →
       el origen recibe URL sin `utm_source`, sin esas cabeceras, `Sec-GPC: 1`, y
       `Referer` recortado a origen (o ausente según política). `verdict` de `$removeparam`
       también probado.
    4. `$redirect=noopjs` → responde 200 con JS vacío y `Access-Control-Allow-Origin: *`.
    5. `$csp=...` → la respuesta lleva la cabecera CSP añadida.
    6. Sitio de confianza (`filters.trusted_sites` o `@@||...^$document`) → sin CSS/JS
       cosmético; tráfico pasa.
    7. Origen caído → 502 sin pánico.
  - Integración HTTPS MITM de extremo a extremo:
    - Genera CA de prueba + certificado del origen local (`localhost`) con rcgen; levanta
      un origen HTTPS local (tokio-rustls con ALPN http/1.1).
    - Cliente: `TcpStream` → petición `CONNECT localhost:PORT` → `200` → TLS con
      `rustls::ClientConfig` que confía en el CA de Kürüf (`ensure_ca` en dir temporal)
      + SNI localhost → enviar `GET /page` → recibir HTML inyectado.
    - Este test valida de verdad el MITM; si algo de rustls/rcgen te bloquea, dedica
      tiempo a resolverlo (es el núcleo del proxy). Si es inviable en este entorno,
      explica exactamente por qué en el reporte y deja el resto probado.
- `cargo test -p kuruf-proxy` en verde, sin `#[ignore]` en los tests anteriores, sin
  red externa. Compila también el bin `cargo build -p kuruf-proxy --bin kuruf-proxy`.

## Flujo de trabajo

1. Lee la API real de `kuruf-engine`/`kuruf-resources` y planes del proxy.
2. Implementa `ca.rs` + tests → servidor HTTP sin MITM + tests → reenvío/inyección →
   CONNECT + MITM + test TLS e2e → bin → limpieza.
3. Prueba manual opcional con `curl.exe -x http://127.0.0.1:PORTPROXY http://example.com/`
   (si hay red) para humo real; no es obligatorio.
4. Escribe `swarm/reports/agente-e-proxy.md` (arquitectura, tests, limitaciones reales:
   WebSockets, HTTP/2, compresión, streaming, etc.) y responde con un resumen breve.

Sé honesto con las limitaciones; es preferible un proxy sólido en HTTP/1.1 + MITM +
inyección bien probado que uno ambicioso a medias.
