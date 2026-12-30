// SPDX-License-Identifier: GPL-3.0-or-later
//! Utilidades compartidas por los tests de integración de `kuruf-proxy`:
//! origen HTTP/HTTPS local, proxy en un hilo con su propio runtime, cliente HTTP/1.1
//! crudo (con y sin TLS) y configuración de TLS de cliente que confía en la CA de Kürüf.

#![allow(dead_code)]

use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::header::HeaderValue;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use kuruf_engine::{Config, Shield};
use kuruf_proxy::{ensure_ca, run_with_shutdown, CaInfo, ProxyError, ProxyOptions};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair,
    KeyUsagePurpose, PKCS_ECDSA_P256_SHA256,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::ServerConfig;
use sha1::{Digest, Sha1};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio_rustls::client::TlsStream;
use tokio_rustls::{TlsAcceptor, TlsConnector};

pub const PAGE_HTML: &str = r#"<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>Página de prueba</title>
<link rel="stylesheet" href="/style.css">
</head>
<body>
<h1>Hola Kürüf</h1>
<div class="ad-box">anuncio</div>
<p id="keep">Contenido original intacto &amp; con ñ y acentos</p>
<script src="/app.js"></script>
</body>
</html>
"#;

pub const BODY_ONLY_HTML: &str =
    r#"<!doctype html><html><body><p>sin head</p><div class="ad-box">x</div></body></html>"#;
pub const FRAGMENT_HTML: &str = r#"<div class="ad-box">fragmento</div>"#;
pub const APP_JS: &str = "console.log(\"app original\");\n";
/// Bytes binarios con NUL y bytes no UTF-8 (no debe tocarlos el proxy).
pub const PNG_BYTES: &[u8] =
    b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\xff\xfe\x00binario\r\n";

// ---------------------------------------------------------------------------
// Origen de pruebas (HTTP y HTTPS)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct RecordedRequest {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl RecordedRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    pub fn header_count(&self, name: &str) -> usize {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .count()
    }
}

#[derive(Default)]
pub struct OriginState {
    pub hits: AtomicUsize,
    pub requests: Mutex<Vec<RecordedRequest>>,
}

impl OriginState {
    pub fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().unwrap().clone()
    }
    pub fn last_request(&self) -> Option<RecordedRequest> {
        self.requests.lock().unwrap().last().cloned()
    }
}

/// Cuerpo del origen de pruebas: bufferizado (`Full`) o en trozos (`ChunkedBody`).
pub type OriginBody = http_body_util::combinators::UnsyncBoxBody<Bytes, Infallible>;

fn full_origin_body(bytes: impl Into<Bytes>) -> OriginBody {
    Full::new(bytes.into())
        .map_err(|never: Infallible| match never {})
        .boxed_unsync()
}

/// Cuerpo con tamaño desconocido (`SizeHint` sin cota superior): hyper lo envía con
/// `Transfer-Encoding: chunked` y sin `Content-Length`.
pub struct ChunkedBody {
    chunks: std::collections::VecDeque<Bytes>,
}

impl ChunkedBody {
    pub fn new(chunks: Vec<Bytes>) -> Self {
        Self {
            chunks: chunks.into(),
        }
    }
}

impl hyper::body::Body for ChunkedBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<hyper::body::Frame<Bytes>, Infallible>>> {
        std::task::Poll::Ready(
            self.chunks
                .pop_front()
                .map(|chunk| Ok(hyper::body::Frame::data(chunk))),
        )
    }

    fn is_end_stream(&self) -> bool {
        self.chunks.is_empty()
    }

    fn size_hint(&self) -> hyper::body::SizeHint {
        hyper::body::SizeHint::default()
    }
}

fn text_response(
    status: StatusCode,
    content_type: &'static str,
    body: impl Into<Bytes>,
) -> Response<OriginBody> {
    let mut resp = Response::new(full_origin_body(body));
    *resp.status_mut() = status;
    resp.headers_mut()
        .insert("content-type", HeaderValue::from_static(content_type));
    resp
}

/// Calcula `Sec-WebSocket-Accept` a partir de `Sec-WebSocket-Key` (RFC 6455).
pub fn ws_accept_key(key: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(key.as_bytes());
    hasher.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64::engine::general_purpose::STANDARD.encode(hasher.finalize())
}

async fn origin_service(
    mut req: Request<Incoming>,
    state: Arc<OriginState>,
) -> Result<Response<OriginBody>, Infallible> {
    let method = req.method().as_str().to_string();
    let target = req.uri().to_string();
    let path = req.uri().path().to_string();
    let headers: Vec<(String, String)> = req
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_string(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect();

    // Endpoint WebSocket de eco: responde 101 y devuelve tal cual todo byte que reciba.
    let is_ws = req
        .headers()
        .get("upgrade")
        .map(|v| v.as_bytes().eq_ignore_ascii_case(b"websocket"))
        .unwrap_or(false);
    if path == "/ws" && is_ws {
        let key = req
            .headers()
            .get("sec-websocket-key")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let accept = ws_accept_key(&key);
        let on_upgrade = hyper::upgrade::on(&mut req);
        state.hits.fetch_add(1, Ordering::SeqCst);
        state.requests.lock().unwrap().push(RecordedRequest {
            method,
            target,
            headers,
            body: Vec::new(),
        });
        tokio::spawn(async move {
            if let Ok(upgraded) = on_upgrade.await {
                let mut io = TokioIo::new(upgraded);
                let mut buf = [0u8; 4096];
                loop {
                    match io.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if io.write_all(&buf[..n]).await.is_err() {
                                break;
                            }
                        }
                    }
                }
            }
        });
        let resp = Response::builder()
            .status(StatusCode::SWITCHING_PROTOCOLS)
            .header("upgrade", "websocket")
            .header("connection", "Upgrade")
            .header("sec-websocket-accept", accept)
            .body(full_origin_body(Bytes::new()))
            .expect("respuesta 101");
        return Ok(resp);
    }

    let (_parts, body) = req.into_parts();
    let body = body
        .collect()
        .await
        .map(|c| c.to_bytes().to_vec())
        .unwrap_or_default();
    state.hits.fetch_add(1, Ordering::SeqCst);
    state.requests.lock().unwrap().push(RecordedRequest {
        method: method.clone(),
        target: target.clone(),
        headers: headers.clone(),
        body: body.clone(),
    });

    let response = match (method.as_str(), path.as_str()) {
        ("GET" | "HEAD", "/page") => {
            text_response(StatusCode::OK, "text/html; charset=utf-8", PAGE_HTML)
        }
        ("GET", "/body-only") => {
            text_response(StatusCode::OK, "text/html; charset=utf-8", BODY_ONLY_HTML)
        }
        ("GET", "/fragment") => {
            text_response(StatusCode::OK, "text/html; charset=utf-8", FRAGMENT_HTML)
        }
        ("GET", "/csp") => {
            let mut r = text_response(StatusCode::OK, "text/html; charset=utf-8", PAGE_HTML);
            r.headers_mut().insert(
                "content-security-policy",
                HeaderValue::from_static("default-src 'self'"),
            );
            r
        }
        ("GET" | "HEAD", "/app.js") => text_response(
            StatusCode::OK,
            "application/javascript; charset=utf-8",
            Bytes::from_static(APP_JS.as_bytes()),
        ),
        ("GET", "/image.png") => {
            text_response(StatusCode::OK, "image/png", Bytes::from_static(PNG_BYTES))
        }
        ("GET", "/stream") => {
            // Sin Content-Length: el origen responde con Transfer-Encoding: chunked.
            let chunks = vec![
                Bytes::from_static(b"parte-1-"),
                Bytes::from_static(b"parte-2-"),
                Bytes::from_static(b"parte-3"),
            ];
            let mut r = Response::new(ChunkedBody::new(chunks).boxed_unsync());
            *r.status_mut() = StatusCode::OK;
            r.headers_mut().insert(
                "content-type",
                HeaderValue::from_static("application/octet-stream"),
            );
            r
        }
        ("GET", "/stream-html") => {
            // HTML troceado y sin Content-Length: el proxy debe bufferizar, inyectar y
            // recalcular Content-Length (sin Transfer-Encoding hacia el cliente).
            let chunks: Vec<Bytes> = PAGE_HTML
                .as_bytes()
                .chunks(37)
                .map(Bytes::copy_from_slice)
                .collect();
            let mut r = Response::new(ChunkedBody::new(chunks).boxed_unsync());
            *r.status_mut() = StatusCode::OK;
            r.headers_mut().insert(
                "content-type",
                HeaderValue::from_static("text/html; charset=utf-8"),
            );
            r
        }
        ("GET" | "POST", "/echo") => {
            let value = serde_json::json!({
                "method": method,
                "target": target,
                "headers": headers,
                "body_len": body.len(),
                "body_text": String::from_utf8_lossy(&body),
            });
            text_response(StatusCode::OK, "application/json", value.to_string())
        }
        _ => text_response(
            StatusCode::NOT_FOUND,
            "text/plain; charset=utf-8",
            "not found",
        ),
    };
    Ok(response)
}

pub struct Origin {
    pub addr: SocketAddr,
    pub state: Arc<OriginState>,
    /// Raíces extra que hay que pasar al proxy para que confíe en este origen TLS.
    pub extra_roots: Vec<CertificateDer<'static>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Origin {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Levanta un origen HTTP/1.1 local en `127.0.0.1:0`.
pub async fn spawn_http_origin() -> Origin {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind origen");
    let addr = listener.local_addr().expect("addr origen");
    let state = Arc::new(OriginState::default());
    let st = state.clone();
    let task = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let state = st.clone();
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let service = service_fn(move |req| {
                    let state = state.clone();
                    async move { origin_service(req, state).await }
                });
                let _ = http1::Builder::new()
                    .serve_connection(io, service)
                    .with_upgrades()
                    .await;
            });
        }
    });
    Origin {
        addr,
        state,
        extra_roots: Vec::new(),
        task,
    }
}

/// Genera una CA de prueba y un certificado de servidor para `localhost` y `127.0.0.1`.
/// Devuelve `(raíz de la CA de prueba en DER, ServerConfig con ALPN http/1.1)`.
#[allow(deprecated)]
pub fn make_test_origin_tls() -> (Vec<CertificateDer<'static>>, ServerConfig) {
    use time::OffsetDateTime;

    let ca_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("clave CA de prueba");
    let mut ca_params = CertificateParams::new(Vec::<String>::new()).expect("params CA de prueba");
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params
        .distinguished_name
        .push(DnType::CommonName, "Kuruf Test Origin CA");
    ca_params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    ca_params.not_before = OffsetDateTime::now_utc() - time::Duration::days(1);
    ca_params.not_after = OffsetDateTime::now_utc() + time::Duration::days(30);
    let ca_cert = ca_params
        .self_signed(&ca_key)
        .expect("CA de prueba autofirmada");

    let leaf_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("clave hoja de prueba");
    let mut leaf_params =
        CertificateParams::new(vec!["localhost".to_string(), "127.0.0.1".to_string()])
            .expect("params hoja de prueba");
    leaf_params
        .distinguished_name
        .push(DnType::CommonName, "localhost");
    leaf_params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    leaf_params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    leaf_params.not_before = OffsetDateTime::now_utc() - time::Duration::days(1);
    leaf_params.not_after = OffsetDateTime::now_utc() + time::Duration::days(30);
    let leaf_cert = leaf_params
        .signed_by(&leaf_key, &ca_cert, &ca_key)
        .expect("hoja de prueba firmada");
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));
    let mut config =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("versiones TLS")
            .with_no_client_auth()
            .with_single_cert(vec![leaf_cert.der().clone()], key_der)
            .expect("ServerConfig de prueba");
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    (vec![ca_cert.der().clone()], config)
}

/// Levanta un origen HTTPS/1.1 local con una CA de prueba propia. Para que el proxy
/// confíe en él hay que pasar `origin.extra_roots` a `TestProxy::start_with_roots`.
pub async fn spawn_https_origin() -> Origin {
    let (roots, config) = make_test_origin_tls();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind origen TLS");
    let addr = listener.local_addr().expect("addr origen TLS");
    let state = Arc::new(OriginState::default());
    let st = state.clone();
    let task = tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                break;
            };
            let acceptor = acceptor.clone();
            let state = st.clone();
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let io = TokioIo::new(tls);
                let service = service_fn(move |req| {
                    let state = state.clone();
                    async move { origin_service(req, state).await }
                });
                let _ = http1::Builder::new()
                    .serve_connection(io, service)
                    .with_upgrades()
                    .await;
            });
        }
    });
    Origin {
        addr,
        state,
        extra_roots: roots,
        task,
    }
}

// ---------------------------------------------------------------------------
// Proxy de pruebas
// ---------------------------------------------------------------------------

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn unique_temp_dir(tag: &str) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("kuruf-proxy-it-{}-{tag}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("crear dir temporal");
    dir
}

pub struct TestProxy {
    pub addr: SocketAddr,
    pub ca_dir: PathBuf,
    stop: Option<oneshot::Sender<()>>,
    join: Option<std::thread::JoinHandle<Result<(), ProxyError>>>,
}

impl TestProxy {
    pub async fn start(
        shield: Arc<Shield>,
        inject_cosmetics: bool,
        inject_scriptlets: bool,
    ) -> TestProxy {
        Self::start_with_roots(shield, inject_cosmetics, inject_scriptlets, Vec::new()).await
    }

    pub async fn start_with_roots(
        shield: Arc<Shield>,
        inject_cosmetics: bool,
        inject_scriptlets: bool,
        extra_roots: Vec<CertificateDer<'static>>,
    ) -> TestProxy {
        let ca_dir = unique_temp_dir("ca");
        let options = ProxyOptions {
            listen: "127.0.0.1:0".parse().expect("addr"),
            inject_cosmetics,
            inject_scriptlets,
            ca_dir: ca_dir.clone(),
        };
        let (ready_tx, ready_rx) = oneshot::channel::<SocketAddr>();
        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        let join = std::thread::spawn(move || {
            run_with_shutdown(shield, options, extra_roots, Some(ready_tx), async move {
                let _ = stop_rx.await;
            })
        });
        let addr = tokio::time::timeout(Duration::from_secs(30), ready_rx)
            .await
            .expect("timeout esperando a que arranque el proxy")
            .expect("el proxy no arrancó");
        TestProxy {
            addr,
            ca_dir,
            stop: Some(stop_tx),
            join: Some(join),
        }
    }

    pub fn ca(&self) -> CaInfo {
        ensure_ca(&self.ca_dir).expect("CA del proxy")
    }

    /// Certificado DER de la CA de Kürüf del proxy (para que el cliente TLS confíe en él).
    pub fn ca_der(&self) -> CertificateDer<'static> {
        let info = self.ca();
        let mut cursor = info.cert_pem.as_bytes();
        let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut cursor)
            .map(|r| r.expect("PEM de CA válido"))
            .collect();
        certs.into_iter().next().expect("certificado de CA")
    }
}

impl Drop for TestProxy {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        let _ = std::fs::remove_dir_all(&self.ca_dir);
    }
}

/// Configuración TLS de cliente que confía únicamente en la CA indicada.
#[allow(deprecated)]
pub fn client_tls_config(ca_der: CertificateDer<'static>) -> Arc<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(ca_der).expect("raíz de prueba");
    let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("versiones TLS")
    .with_root_certificates(roots)
    .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Arc::new(config)
}

/// Abre un túnel CONNECT a través del proxy y hace el handshake TLS contra el MITM.
pub async fn open_tunnel(
    proxy: SocketAddr,
    host: &str,
    port: u16,
    tls_config: Arc<rustls::ClientConfig>,
) -> TlsStream<TcpStream> {
    let mut tcp = TcpStream::connect(proxy).await.expect("TCP al proxy");
    let authority = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let req = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n\r\n");
    tcp.write_all(req.as_bytes()).await.expect("enviar CONNECT");
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    let end = loop {
        if let Some(pos) = find_bytes(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        let n = tokio::time::timeout(Duration::from_secs(10), tcp.read(&mut tmp))
            .await
            .expect("timeout leyendo CONNECT")
            .expect("leer CONNECT");
        assert!(
            n > 0,
            "EOF antes de la respuesta CONNECT: {:?}",
            String::from_utf8_lossy(&buf)
        );
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..end]).into_owned();
    assert!(head.starts_with("HTTP/1.1 200"), "CONNECT falló: {head}");
    assert_eq!(
        end,
        buf.len(),
        "el proxy envió bytes de más tras el 200 de CONNECT: {:?}",
        &buf[end..]
    );
    let sni = ServerName::try_from(host.to_string()).expect("SNI");
    let connector = TlsConnector::from(tls_config);
    connector
        .connect(sni, tcp)
        .await
        .expect("handshake TLS contra el proxy (MITM)")
}

// ---------------------------------------------------------------------------
// Escudo de pruebas
// ---------------------------------------------------------------------------

/// Crea un `Shield` con una única lista de filtros `test` y la configuración indicada.
pub fn make_shield(list: &str, tweak: impl FnOnce(&mut Config)) -> Arc<Shield> {
    let mut config = Config::default();
    tweak(&mut config);
    let lists = vec![("test".to_string(), list.to_string())];
    Arc::new(Shield::from_config(&config, &lists))
}

// ---------------------------------------------------------------------------
// Cliente HTTP/1.1 crudo (texto plano o sobre TLS)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct TestResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl TestResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    pub fn headers_all(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    }
    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("cuerpo JSON")
    }
}

/// Resultado de separar la inyección de Kürüf de un cuerpo HTML.
pub struct ExtractedInjection {
    /// HTML sin los bloques inyectados (debe ser idéntico al original del origen).
    pub original: String,
    /// Contenido interno del `<style id="kuruf-cosmetic">`, si está.
    pub css: Option<String>,
    /// Contenido interno del `<script id="kuruf-shield" data-kuruf="page">`, si está.
    pub js: Option<String>,
}

/// Localiza y extrae los bloques inyectados por el proxy (`<style id="kuruf-cosmetic">`
/// y/o `<script id="kuruf-shield" data-kuruf="page">`) asumiendo que van contiguos y
/// con el formato exacto que genera `inject::build_injection_snippet`.
pub fn extract_injection(body: &str) -> ExtractedInjection {
    const STYLE_OPEN: &str = "<style id=\"kuruf-cosmetic\">\n";
    const STYLE_CLOSE: &str = "\n</style>\n";
    const SCRIPT_OPEN: &str = "<script id=\"kuruf-shield\" data-kuruf=\"page\">\n";
    const SCRIPT_CLOSE: &str = "\n</script>\n";
    let style_at = body.find(STYLE_OPEN);
    let script_at = body.find(SCRIPT_OPEN);
    match (style_at, script_at) {
        (Some(s), Some(j)) => {
            assert!(s < j, "el CSS inyectado debe ir antes del JS");
            let css_start = s + STYLE_OPEN.len();
            let css_end = body[css_start..]
                .find(STYLE_CLOSE)
                .map(|p| p + css_start)
                .unwrap_or_else(|| panic!("falta el cierre de </style>:\n{body}"));
            assert_eq!(css_end + STYLE_CLOSE.len(), j, "bloques CSS y JS contiguos");
            let js_start = j + SCRIPT_OPEN.len();
            let js_end = body[js_start..]
                .find(SCRIPT_CLOSE)
                .map(|p| p + js_start)
                .unwrap_or_else(|| panic!("falta el cierre de </script>:\n{body}"));
            let end = js_end + SCRIPT_CLOSE.len();
            ExtractedInjection {
                original: format!("{}{}", &body[..s], &body[end..]),
                css: Some(body[css_start..css_end].to_string()),
                js: Some(body[js_start..js_end].to_string()),
            }
        }
        (None, Some(j)) => {
            let js_start = j + SCRIPT_OPEN.len();
            let js_end = body[js_start..]
                .find(SCRIPT_CLOSE)
                .map(|p| p + js_start)
                .unwrap_or_else(|| panic!("falta el cierre de </script>:\n{body}"));
            let end = js_end + SCRIPT_CLOSE.len();
            ExtractedInjection {
                original: format!("{}{}", &body[..j], &body[end..]),
                css: None,
                js: Some(body[js_start..js_end].to_string()),
            }
        }
        (Some(s), None) => {
            let css_start = s + STYLE_OPEN.len();
            let css_end = body[css_start..]
                .find(STYLE_CLOSE)
                .map(|p| p + css_start)
                .unwrap_or_else(|| panic!("falta el cierre de </style>:\n{body}"));
            let end = css_end + STYLE_CLOSE.len();
            ExtractedInjection {
                original: format!("{}{}", &body[..s], &body[end..]),
                css: Some(body[css_start..css_end].to_string()),
                js: None,
            }
        }
        (None, None) => ExtractedInjection {
            original: body.to_string(),
            css: None,
            js: None,
        },
    }
}

/// Primer valor de una cabecera (lista `(nombre, valor)`) sin distinguir mayúsculas.
pub fn get_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Número de cabeceras con ese nombre.
pub fn count_headers(headers: &[(String, String)], name: &str) -> usize {
    headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case(name))
        .count()
}

pub fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

const IO_TIMEOUT: Duration = Duration::from_secs(15);

async fn timeout_read<S: AsyncRead + Unpin>(io: &mut S, buf: &mut Vec<u8>) -> usize {
    let mut tmp = [0u8; 8192];
    let n = tokio::time::timeout(IO_TIMEOUT, io.read(&mut tmp))
        .await
        .expect("timeout leyendo del proxy")
        .expect("error de lectura");
    buf.extend_from_slice(&tmp[..n]);
    n
}

async fn read_exact_n<S: AsyncRead + Unpin>(io: &mut S, buf: &mut Vec<u8>, n: usize) -> Vec<u8> {
    while buf.len() < n {
        let got = timeout_read(io, buf).await;
        assert!(
            got > 0,
            "EOF antes de recibir {n} bytes (faltan {}); recibido: {:?}",
            n - buf.len(),
            String::from_utf8_lossy(buf)
        );
    }
    buf.drain(..n).collect()
}

async fn read_crlf_line<S: AsyncRead + Unpin>(io: &mut S, buf: &mut Vec<u8>) -> String {
    loop {
        if let Some(pos) = find_bytes(buf, b"\r\n") {
            let line: Vec<u8> = buf.drain(..pos + 2).collect();
            return String::from_utf8_lossy(&line[..pos]).into_owned();
        }
        let got = timeout_read(io, buf).await;
        assert!(got > 0, "EOF leyendo línea de chunked");
    }
}

async fn read_chunked<S: AsyncRead + Unpin>(io: &mut S, buf: &mut Vec<u8>) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let line = read_crlf_line(io, buf).await;
        let size_str = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_str, 16)
            .unwrap_or_else(|_| panic!("tamaño chunked inválido: {line:?}"));
        if size == 0 {
            loop {
                let trailer = read_crlf_line(io, buf).await;
                if trailer.is_empty() {
                    break;
                }
            }
            break;
        }
        let data = read_exact_n(io, buf, size).await;
        out.extend_from_slice(&data);
        let crlf = read_exact_n(io, buf, 2).await;
        assert_eq!(crlf, b"\r\n");
    }
    out
}

/// Lee una respuesta HTTP/1.1 completa de `io` (soporta Content-Length, chunked, sin
/// cuerpo y lectura hasta EOF). `buf` conserva los bytes sobrantes entre respuestas.
pub async fn read_response<S: AsyncRead + Unpin>(
    io: &mut S,
    buf: &mut Vec<u8>,
    is_head: bool,
) -> TestResponse {
    let head_end = loop {
        if let Some(pos) = find_bytes(buf, b"\r\n\r\n") {
            break pos + 4;
        }
        let got = timeout_read(io, buf).await;
        assert!(
            got > 0,
            "EOF antes de completar cabeceras; recibido: {:?}",
            String::from_utf8_lossy(buf)
        );
    };
    let head_bytes: Vec<u8> = buf.drain(..head_end).collect();
    let head_text = String::from_utf8_lossy(&head_bytes[..head_end - 4]).into_owned();
    let mut lines = head_text.split("\r\n");
    let status_line = lines.next().expect("línea de estado");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .unwrap_or_else(|| panic!("línea de estado inválida: {status_line:?}"))
        .parse()
        .expect("código de estado");
    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let no_body = is_head || status == 204 || status == 304 || (100..200).contains(&status);
    if no_body {
        return TestResponse {
            status,
            headers,
            body: Vec::new(),
        };
    }
    let chunked = headers.iter().any(|(k, v)| {
        k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked")
    });
    let content_length = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok());
    let body = if chunked {
        read_chunked(io, buf).await
    } else if let Some(len) = content_length {
        read_exact_n(io, buf, len).await
    } else {
        loop {
            let got = timeout_read(io, buf).await;
            if got == 0 {
                break;
            }
        }
        std::mem::take(buf)
    };
    TestResponse {
        status,
        headers,
        body,
    }
}

/// Conexión TCP cruda al proxy (para peticiones HTTP/1.1 en claro, keep-alive, etc.).
pub struct ClientConn {
    pub stream: TcpStream,
    pub buf: Vec<u8>,
}

impl ClientConn {
    pub async fn connect(addr: SocketAddr) -> Self {
        let stream = TcpStream::connect(addr).await.expect("TCP al proxy");
        ClientConn {
            stream,
            buf: Vec::new(),
        }
    }

    pub async fn send_raw(&mut self, raw: &[u8]) {
        tokio::time::timeout(IO_TIMEOUT, self.stream.write_all(raw))
            .await
            .expect("timeout escribiendo al proxy")
            .expect("escribir al proxy");
    }

    pub async fn read_response(&mut self, is_head: bool) -> TestResponse {
        read_response(&mut self.stream, &mut self.buf, is_head).await
    }

    pub async fn request(&mut self, raw: &[u8]) -> TestResponse {
        self.send_raw(raw).await;
        self.read_response(false).await
    }
}

/// Construye una petición HTTP/1.1 cruda con `Content-Length` si hay cuerpo.
pub fn build_request(method: &str, target: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut head = format!("{method} {target} HTTP/1.1\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if !body.is_empty() || matches!(method, "POST" | "PUT" | "PATCH") {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    let mut out = head.into_bytes();
    out.extend_from_slice(body);
    out
}
