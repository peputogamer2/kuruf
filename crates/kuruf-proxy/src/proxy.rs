// SPDX-License-Identifier: GPL-3.0-or-later
//! Servidor del proxy local HTTP/HTTPS con MITM.
//!
//! - Acepta HTTP/1.1 en claro con URL absoluta (`GET http://host/ruta`) y `CONNECT`.
//! - Para `CONNECT` responde `200 Connection Established`, hace de servidor TLS con un
//!   certificado hoja firmado por la CA local de Kürüf y sirve HTTP/1.1 dentro del túnel
//!   reconstruyendo la URL `https://host[:puerto]/ruta`.
//! - Cada petición se evalúa con [`kuruf_engine::Shield`]; las permitidas se reenvían a
//!   `verdict.url` (HTTP o HTTPS con validación estricta), las bloqueadas/redirigidas se
//!   responden localmente y las respuestas HTML reciben CSS/JS inyectados y CSP.
//! - Los `Upgrade: websocket` permitidos se tunelan en bruto tras reenviar el handshake.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::header::{
    HeaderMap, HeaderName, HeaderValue, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE,
};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use kuruf_engine::{RequestType, Shield, ShieldRequest, ShieldVerdict, VerdictAction};
use rustls::pki_types::CertificateDer;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio_rustls::client::TlsStream;
use tokio_rustls::{TlsAcceptor, TlsConnector};

use crate::ca::CertAuthority;
use crate::inject;
use crate::tls;
use crate::{ensure_ca, CaInfo, ProxyError, ProxyOptions};

/// Límite del cuerpo de petición que se bufferiza hacia el origen (32 MiB).
const MAX_REQUEST_BODY: usize = 32 * 1024 * 1024;
/// Límite del cuerpo HTML que se bufferiza para inyectar (32 MiB).
const MAX_INJECT_BODY: usize = 32 * 1024 * 1024;
/// Tiempo máximo para conectar al origen, completar TLS y recibir cabeceras (20 s).
const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(20);
/// Tiempo máximo para el handshake TLS del MITM con el cliente.
const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
/// Tiempo máximo para leer el cuerpo HTML a inyectar una vez recibidas las cabeceras.
const INJECT_BODY_TIMEOUT: Duration = Duration::from_secs(30);
/// Tamaño máximo de las cabeceras de respuesta en el handshake WebSocket.
const MAX_WS_HEADER_BYTES: usize = 64 * 1024;
/// Tamaño máximo del cuerpo de una respuesta de rechazo a un Upgrade WebSocket.
const MAX_WS_REJECT_BODY: usize = 64 * 1024;

/// Cuerpo de respuesta del proxy (streaming o bufferizado).
type ProxyBody = UnsyncBoxBody<Bytes, std::io::Error>;

/// Estado compartido entre todas las conexiones del proxy.
struct ProxyState {
    shield: Arc<Shield>,
    options: ProxyOptions,
    ca: Arc<CertAuthority>,
    client_config: Arc<rustls::ClientConfig>,
}

/// Origen fijado por un túnel CONNECT.
#[derive(Clone, Debug)]
struct TunnelOrigin {
    host: String,
    port: u16,
}

/// Contexto de la conexión que atiende cada petición.
#[derive(Clone, Debug, Default)]
struct ConnCtx {
    tunnel: Option<TunnelOrigin>,
}

/// Futura opcional que, al completarse, detiene el bucle de aceptación (tests).
type ShutdownFuture = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;

/// Punto de entrada bloqueante de [`crate::run`] / [`crate::run_with`].
pub(crate) fn run_blocking(
    shield: Arc<Shield>,
    options: ProxyOptions,
    extra_upstream_roots: Vec<CertificateDer<'static>>,
    ready: Option<oneshot::Sender<SocketAddr>>,
    shutdown: Option<ShutdownFuture>,
) -> Result<(), ProxyError> {
    if tokio::runtime::Handle::try_current().is_ok() {
        return Err(ProxyError::Other(
            "run() no puede llamarse desde dentro de un runtime tokio; invócalo desde un hilo síncrono"
                .to_string(),
        ));
    }
    tls::install_crypto_provider();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(ProxyError::Io)?;
    runtime.block_on(serve(
        shield,
        options,
        extra_upstream_roots,
        ready,
        shutdown,
    ))
}

async fn serve(
    shield: Arc<Shield>,
    options: ProxyOptions,
    extra_upstream_roots: Vec<CertificateDer<'static>>,
    ready: Option<oneshot::Sender<SocketAddr>>,
    mut shutdown: Option<ShutdownFuture>,
) -> Result<(), ProxyError> {
    tls::install_crypto_provider();
    let ca_info = ensure_ca(&options.ca_dir)?;
    let ca = Arc::new(CertAuthority::load(&ca_info)?);
    let client_config = tls::client_config(&extra_upstream_roots)?;
    let state = Arc::new(ProxyState {
        shield,
        options: options.clone(),
        ca,
        client_config,
    });

    let listener = TcpListener::bind(options.listen)
        .await
        .map_err(|e| ProxyError::Bind(format!("no se pudo escuchar en {}: {e}", options.listen)))?;
    let local_addr = listener.local_addr().map_err(ProxyError::Io)?;
    // En modo interactivo (sin `ready` ni `shutdown`) se imprime el banner y se atiende
    // Ctrl+C. En modo test (con `ready`/`shutdown`) no se toca la señal del proceso.
    let interactive = ready.is_none() && shutdown.is_none();
    if let Some(tx) = ready {
        let _ = tx.send(local_addr);
    }
    if interactive {
        print_banner(local_addr, &ca_info);
    }

    loop {
        let accepted = if interactive {
            tokio::select! {
                res = listener.accept() => Some(res),
                _ = tokio::signal::ctrl_c() => None,
            }
        } else if let Some(stop) = shutdown.as_mut() {
            tokio::select! {
                res = listener.accept() => Some(res),
                _ = stop => None,
            }
        } else {
            Some(listener.accept().await)
        };
        let Some(res) = accepted else { break };
        match res {
            Ok((stream, _peer)) => {
                let state = state.clone();
                tokio::spawn(async move {
                    let _ = stream.set_nodelay(true);
                    handle_client(stream, state).await;
                });
            }
            Err(_) => {
                // Evita un bucle caliente si accept falla repetidamente.
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        }
    }
    Ok(())
}

fn print_banner(addr: SocketAddr, ca: &CaInfo) {
    let host = if addr.ip().is_unspecified() {
        if addr.is_ipv4() {
            "127.0.0.1".to_string()
        } else {
            "[::1]".to_string()
        }
    } else if addr.is_ipv6() {
        format!("[{}]", addr.ip())
    } else {
        addr.ip().to_string()
    };
    let proxy = format!("http://{host}:{}", addr.port());
    let spki = &ca.spki_sha256_base64;
    let cert = ca.cert_path.display();
    eprintln!("Kürüf proxy escuchando en {proxy}");
    eprintln!("CA local: {cert}");
    eprintln!("  clave: {}", ca.key_path.display());
    eprintln!(
        "  huella SHA-256 del certificado: {}",
        ca.fingerprint_sha256
    );
    eprintln!("  SPKI SHA-256 (base64): {spki}");
    eprintln!();
    eprintln!("Confía en la CA (elige una opción):");
    eprintln!("  1) Instálala en el almacén del sistema:");
    eprintln!("     Windows:  certutil -user -addstore Root \"{cert}\"");
    eprintln!("     macOS:    security add-trusted-cert -d -r trustRoot -k ~/Library/Keychains/login.keychain-db \"{cert}\"");
    eprintln!("     Linux:    copia \"{cert}\" a /usr/local/share/ca-certificates/kuruf-ca.crt y ejecuta update-ca-certificates");
    eprintln!("  2) O lanza Chromium ignorando solo esta CA por su SPKI:");
    eprintln!("     --ignore-certificate-errors-spki-list={spki}");
    eprintln!();
    eprintln!("Lanza Chromium con el proxy:");
    eprintln!(
        "  chrome --proxy-server={proxy} --user-data-dir=\"<perfil-temporal>\" --ignore-certificate-errors-spki-list={spki}"
    );
    eprintln!("  (si instalaste la CA en el sistema, omite --ignore-certificate-errors-spki-list)");
    eprintln!("Pulsa Ctrl+C para detener el proxy.");
}

// ---------------------------------------------------------------------------
// Respuestas locales
// ---------------------------------------------------------------------------

fn full_body(data: impl Into<Bytes>) -> ProxyBody {
    Full::new(data.into())
        .map_err(|never: Infallible| -> std::io::Error { match never {} })
        .boxed_unsync()
}

fn stream_body(incoming: Incoming) -> ProxyBody {
    incoming.map_err(std::io::Error::other).boxed_unsync()
}

fn response_with_bytes(
    status: StatusCode,
    content_type: &'static str,
    body: impl Into<Bytes>,
    cache_control: Option<&'static str>,
) -> Response<ProxyBody> {
    let body: Bytes = body.into();
    let len = body.len();
    let mut builder = Response::builder()
        .status(status)
        .header(CONTENT_TYPE, content_type);
    if let Some(cc) = cache_control {
        builder = builder.header("cache-control", cc);
    }
    if let Ok(v) = HeaderValue::from_str(&len.to_string()) {
        builder = builder.header(CONTENT_LENGTH, v);
    }
    match builder.body(full_body(body)) {
        Ok(resp) => resp,
        Err(_) => {
            let mut resp = Response::new(full_body(Bytes::new()));
            *resp.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
            resp
        }
    }
}

fn text_plain(status: StatusCode, message: &str) -> Response<ProxyBody> {
    response_with_bytes(
        status,
        "text/plain; charset=utf-8",
        Bytes::from(format!("{message}\n")),
        Some("no-store"),
    )
}

/// Respuesta JSON de solo lectura con CORS abierto (endpoint interno `__kuruf`).
fn json_cors(body: String) -> Response<ProxyBody> {
    let body: Bytes = Bytes::from(body);
    let len = body.len();
    let mut resp = Response::new(full_body(body));
    resp.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    resp.headers_mut()
        .insert("access-control-allow-origin", HeaderValue::from_static("*"));
    resp.headers_mut()
        .insert("cache-control", HeaderValue::from_static("no-store"));
    if let Ok(v) = HeaderValue::from_str(&len.to_string()) {
        resp.headers_mut().insert(CONTENT_LENGTH, v);
    }
    resp
}

fn html_page(status: StatusCode, html: String) -> Response<ProxyBody> {
    response_with_bytes(
        status,
        "text/html; charset=utf-8",
        Bytes::from(html),
        Some("no-store"),
    )
}

/// `204 No Content` sin cuerpo (para bloqueos de recursos que no son documento).
fn no_content() -> Response<ProxyBody> {
    let mut resp = Response::new(full_body(Bytes::new()));
    *resp.status_mut() = StatusCode::NO_CONTENT;
    resp
}

fn blocked_response(url: &str, filter: Option<&str>) -> Response<ProxyBody> {
    html_page(StatusCode::FORBIDDEN, inject::blocked_page(url, filter))
}

/// `502 Bad Gateway`: HTML de marca si la petición era una navegación de documento,
/// texto plano en el resto. Nunca incluye detalles internos del fallo.
fn gateway_error(is_document: bool) -> Response<ProxyBody> {
    if is_document {
        html_page(StatusCode::BAD_GATEWAY, inject::gateway_error_page())
    } else {
        text_plain(
            StatusCode::BAD_GATEWAY,
            "502 Bad Gateway - Kürüf no pudo contactar con el sitio solicitado",
        )
    }
}

fn redirect_resource_response(
    res: &'static kuruf_resources::RedirectResource,
) -> Response<ProxyBody> {
    let body = Bytes::from_static(res.body);
    let len = body.len();
    let built = Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, res.mime)
        .header("cache-control", "no-store")
        .header("access-control-allow-origin", "*")
        .header(CONTENT_LENGTH, len.to_string())
        .body(full_body(body));
    match built {
        Ok(resp) => resp,
        Err(_) => gateway_error(false),
    }
}

// ---------------------------------------------------------------------------
// Conexiones de cliente y enrutado CONNECT
// ---------------------------------------------------------------------------

async fn handle_client(stream: TcpStream, state: Arc<ProxyState>) {
    let io = TokioIo::new(stream);
    let service = service_fn(move |req: Request<Incoming>| {
        let state = state.clone();
        async move { Ok::<_, Infallible>(handle_request(req, state, ConnCtx::default()).await) }
    });
    // `with_upgrades` es necesario para CONNECT y para WebSockets.
    let _ = http1::Builder::new()
        .serve_connection(io, service)
        .with_upgrades()
        .await;
}

fn header_lossy(value: &HeaderValue) -> String {
    match value.to_str() {
        Ok(s) => s.to_string(),
        Err(_) => String::from_utf8_lossy(value.as_bytes()).into_owned(),
    }
}

async fn start_connect_tunnel(
    req: Request<Incoming>,
    state: Arc<ProxyState>,
) -> Response<ProxyBody> {
    let authority = req
        .uri()
        .authority()
        .map(|a| a.as_str().to_string())
        .unwrap_or_else(|| req.uri().to_string());
    let Some((host, port)) = inject::parse_authority(&authority, 443) else {
        return text_plain(
            StatusCode::BAD_REQUEST,
            "400 Bad Request - Kürüf: CONNECT inválido",
        );
    };
    let on_upgrade = hyper::upgrade::on(req);
    tokio::spawn(handle_tunnel(on_upgrade, host, port, state));
    // hyper no añade Content-Length ni cuerpo a una respuesta 2xx a CONNECT.
    let mut resp = Response::new(full_body(Bytes::new()));
    *resp.status_mut() = StatusCode::OK;
    resp
}

/// Rompe el ciclo de auto-trazas `Send` entre `handle_request` → `start_connect_tunnel`
/// → `handle_tunnel` → servicio de hyper → `handle_request` devolviendo una futura
/// boxeada con `Send` explícito.
fn handle_tunnel(
    on_upgrade: hyper::upgrade::OnUpgrade,
    host: String,
    port: u16,
    state: Arc<ProxyState>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
    Box::pin(tunnel_loop(on_upgrade, host, port, state))
}

async fn tunnel_loop(
    on_upgrade: hyper::upgrade::OnUpgrade,
    host: String,
    port: u16,
    state: Arc<ProxyState>,
) {
    let Ok(upgraded) = on_upgrade.await else {
        return;
    };
    let io = TokioIo::new(upgraded);
    let leaf = match state.ca.leaf_for(&host) {
        Ok(leaf) => leaf,
        Err(_) => return,
    };
    let config = match tls::server_config(&leaf) {
        Ok(config) => config,
        Err(_) => return,
    };
    let acceptor = TlsAcceptor::from(config);
    let tls_stream = match tokio::time::timeout(TLS_HANDSHAKE_TIMEOUT, acceptor.accept(io)).await {
        Ok(Ok(stream)) => stream,
        _ => return,
    };
    let ctx = ConnCtx {
        tunnel: Some(TunnelOrigin { host, port }),
    };
    let service = service_fn(move |req: Request<Incoming>| {
        let state = state.clone();
        let ctx = ctx.clone();
        async move { Ok::<_, Infallible>(handle_request(req, state, ctx).await) }
    });
    let _ = http1::Builder::new()
        .serve_connection(TokioIo::new(tls_stream), service)
        .with_upgrades()
        .await;
}

// ---------------------------------------------------------------------------
// Manejo de una petición
// ---------------------------------------------------------------------------

async fn handle_request(
    req: Request<Incoming>,
    state: Arc<ProxyState>,
    ctx: ConnCtx,
) -> Response<ProxyBody> {
    let method = req.method().clone();
    if method == Method::CONNECT && ctx.tunnel.is_none() {
        return start_connect_tunnel(req, state).await;
    }

    // Endpoint interno de solo lectura para la página de inicio y la UI:
    //   GET http://127.0.0.1:<puerto>/__kuruf/stats -> JSON de ShieldStats
    // CORS abierto porque la página de inicio es file:// y solo consulta loopback.
    if ctx.tunnel.is_none() && method == Method::GET && req.uri().path() == "/__kuruf/stats" {
        let host_ok = match req.uri().authority() {
            Some(authority) => {
                authority.host().eq_ignore_ascii_case("127.0.0.1")
                    || authority.host().eq_ignore_ascii_case("localhost")
            }
            // Petición directa en forma origen (curl http://127.0.0.1:8787/__kuruf/stats).
            None => req
                .headers()
                .get("host")
                .and_then(|v| v.to_str().ok())
                .map(|h| {
                    let h = h.trim().to_ascii_lowercase();
                    h == "127.0.0.1"
                        || h.starts_with("127.0.0.1:")
                        || h == "localhost"
                        || h.starts_with("localhost:")
                })
                .unwrap_or(false),
        };
        if host_ok {
            let body = serde_json::to_string(&state.shield.stats())
                .unwrap_or_else(|_| "{\"error\":\"stats\"}".to_string());
            return json_cors(body);
        }
    }

    let raw_headers: Vec<(String, String)> = req
        .headers()
        .iter()
        .map(|(k, v)| (k.as_str().to_string(), header_lossy(v)))
        .collect();
    let ws_upgrade = inject::is_websocket_upgrade(&raw_headers);
    let mut request_type = inject::request_type_from_headers(&raw_headers);
    if ws_upgrade {
        request_type = RequestType::Websocket;
    }

    let full_url = match &ctx.tunnel {
        Some(tunnel) => {
            let pq = req
                .uri()
                .path_and_query()
                .map(|p| p.as_str())
                .unwrap_or("/");
            inject::tunnel_url("https", &tunnel.host, tunnel.port, pq)
        }
        None => {
            let uri = req.uri();
            if uri.scheme().is_none() || uri.authority().is_none() {
                return text_plain(
                    StatusCode::BAD_REQUEST,
                    "400 Bad Request - Kürüf proxy: se requiere una URL absoluta (http://host/ruta) o CONNECT",
                );
            }
            uri.to_string()
        }
    };
    let parsed_url = match url::Url::parse(&full_url) {
        Ok(u) if matches!(u.scheme(), "http" | "https") && u.host_str().is_some() => u,
        _ => {
            return text_plain(
                StatusCode::BAD_REQUEST,
                "400 Bad Request - Kürüf proxy: URL inválida",
            )
        }
    };
    let request_url = parsed_url.as_str().to_string();
    let document_url = inject::document_url_from_headers(&raw_headers, request_type);
    let shield_req = ShieldRequest {
        url: request_url,
        document_url,
        request_type,
        method: method.as_str().to_string(),
        headers: raw_headers,
    };

    let verdict = state.shield.check(&shield_req);
    match verdict.action {
        VerdictAction::Block => block_response(&parsed_url, &verdict, request_type),
        VerdictAction::Redirect => {
            if let Some(token) = verdict.redirect.as_deref() {
                if let Some(resource) = kuruf_resources::redirect(token) {
                    return redirect_resource_response(resource);
                }
            }
            // Token de recurso desconocido: se trata como bloqueo.
            block_response(&parsed_url, &verdict, request_type)
        }
        VerdictAction::Allow => {
            if ws_upgrade && method == Method::GET {
                handle_websocket(req, state, verdict).await
            } else {
                handle_forward(req, state, verdict, request_type, method).await
            }
        }
    }
}

fn block_response(
    url: &url::Url,
    verdict: &ShieldVerdict,
    request_type: RequestType,
) -> Response<ProxyBody> {
    if request_type == RequestType::Document {
        blocked_response(url.as_str(), verdict.blocked_by.as_deref())
    } else {
        no_content()
    }
}

// ---------------------------------------------------------------------------
// Reenvío HTTP(S) al origen
// ---------------------------------------------------------------------------

async fn connect_tcp(host: &str, port: u16) -> std::io::Result<TcpStream> {
    let stream = match host.parse::<std::net::IpAddr>() {
        Ok(ip) => TcpStream::connect(SocketAddr::new(ip, port)).await?,
        Err(_) => TcpStream::connect((host, port)).await?,
    };
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

async fn send_upstream<S>(
    io: S,
    req: Request<Full<Bytes>>,
) -> Result<
    (
        hyper::client::conn::http1::SendRequest<Full<Bytes>>,
        Response<Incoming>,
    ),
    String,
>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(io))
        .await
        .map_err(|e| format!("handshake HTTP/1.1: {e}"))?;
    tokio::spawn(async move {
        let _ = conn.await;
    });
    let response = sender
        .send_request(req)
        .await
        .map_err(|e| format!("envío de la petición: {e}"))?;
    Ok((sender, response))
}

async fn handle_forward(
    req: Request<Incoming>,
    state: Arc<ProxyState>,
    verdict: ShieldVerdict,
    request_type: RequestType,
    method: Method,
) -> Response<ProxyBody> {
    let is_document = request_type == RequestType::Document;
    let target = match url::Url::parse(&verdict.url) {
        Ok(u) if matches!(u.scheme(), "http" | "https") => u,
        _ => return gateway_error(is_document),
    };
    let Some(host) = target.host_str().map(inject::normalize_host) else {
        return gateway_error(is_document);
    };
    let Some(port) = target.port_or_known_default() else {
        return gateway_error(is_document);
    };
    if host.is_empty() || port == 0 {
        return gateway_error(is_document);
    }
    let is_https = target.scheme() == "https";

    let mut path_q = target.path().to_string();
    if path_q.is_empty() {
        path_q.push('/');
    }
    if let Some(query) = target.query() {
        path_q.push('?');
        path_q.push_str(query);
    }
    let host_header = inject::host_header_for(&host, port, target.scheme());
    let upstream_headers = inject::build_upstream_headers(&verdict.headers, &host_header);

    // Recolecta el cuerpo de la petición con límite (32 MiB).
    let (_parts, incoming_body) = req.into_parts();
    let body_bytes = match Limited::new(incoming_body, MAX_REQUEST_BODY)
        .collect()
        .await
    {
        Ok(collected) => collected.to_bytes(),
        Err(err) => {
            if err
                .downcast_ref::<http_body_util::LengthLimitError>()
                .is_some()
            {
                return text_plain(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "413 Payload Too Large - Kürüf: el cuerpo de la petición supera el límite del proxy",
                );
            }
            return text_plain(
                StatusCode::BAD_REQUEST,
                "400 Bad Request - Kürüf: no se pudo leer el cuerpo de la petición",
            );
        }
    };

    let mut builder = Request::builder()
        .method(method.clone())
        .uri(path_q.as_str());
    for (name, value) in &upstream_headers {
        match (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_bytes(value.as_bytes()),
        ) {
            (Ok(n), Ok(v)) => {
                builder = builder.header(n, v);
            }
            _ => continue,
        }
    }
    let upstream_request = match builder.body(Full::new(body_bytes)) {
        Ok(r) => r,
        Err(_) => {
            return text_plain(
                StatusCode::BAD_REQUEST,
                "400 Bad Request - Kürüf: petición inválida",
            )
        }
    };

    let exchange = async {
        if is_https {
            let tcp = connect_tcp(&host, port)
                .await
                .map_err(|e| format!("conexión: {e}"))?;
            let sni = tls::server_name(&host).map_err(|e| e.to_string())?;
            let connector = TlsConnector::from(state.client_config.clone());
            let tls_stream = connector
                .connect(sni, tcp)
                .await
                .map_err(|e| format!("TLS: {e}"))?;
            send_upstream(tls_stream, upstream_request).await
        } else {
            let tcp = connect_tcp(&host, port)
                .await
                .map_err(|e| format!("conexión: {e}"))?;
            send_upstream(tcp, upstream_request).await
        }
    };

    let (_sender, response) = match tokio::time::timeout(UPSTREAM_TIMEOUT, exchange).await {
        Ok(Ok(pair)) => pair,
        // Incluye timeout, DNS, conexión rechazada, TLS fallido o handshake HTTP fallido.
        _ => return gateway_error(is_document),
    };

    let (resp_parts, incoming) = response.into_parts();
    let status = resp_parts.status;
    // Un 101 no solicitado (o para una petición que no era WebSocket) no se puede
    // reenviar como respuesta normal; se trata como error de pasarela.
    if status == StatusCode::SWITCHING_PROTOCOLS {
        return gateway_error(is_document);
    }
    let origin_headers = resp_parts.headers;
    let content_type = origin_headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let content_encoding = origin_headers
        .get(CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok());
    let no_body_status = status.is_informational()
        || status == StatusCode::NO_CONTENT
        || status == StatusCode::NOT_MODIFIED;
    let inject_enabled = state.options.inject_cosmetics || state.options.inject_scriptlets;
    // No se inyecta en respuestas parciales (206/Content-Range): romperían el rango.
    let can_inject = inject_enabled
        && method != Method::HEAD
        && !no_body_status
        && status != StatusCode::PARTIAL_CONTENT
        && !origin_headers.contains_key(hyper::header::CONTENT_RANGE)
        && inject::is_html_content_type(content_type)
        && inject::is_identity_or_absent_encoding(content_encoding);

    if can_inject {
        let collected = match tokio::time::timeout(
            INJECT_BODY_TIMEOUT,
            Limited::new(incoming, MAX_INJECT_BODY).collect(),
        )
        .await
        {
            Ok(Ok(collected)) => collected.to_bytes(),
            _ => return gateway_error(is_document),
        };
        let injection = state.shield.page_injection(&verdict.url);
        let css = if state.options.inject_cosmetics {
            Some(injection.css.as_str())
        } else {
            None
        };
        let js = if state.options.inject_scriptlets {
            Some(injection.js.as_str())
        } else {
            None
        };
        let final_body: Bytes = match inject::build_injection_snippet(css, js) {
            Some(snippet) => Bytes::from(inject::inject_html(&collected, &snippet)),
            None => collected,
        };
        let headers = inject::build_client_headers(
            &origin_headers,
            &verdict.csp,
            Some(final_body.len()),
            false,
            false,
        );
        let mut resp = Response::new(full_body(final_body));
        *resp.status_mut() = status;
        *resp.headers_mut() = headers;
        resp
    } else {
        // Sin inyección: se hace pass-through del cuerpo. Se conserva el Content-Length
        // del origen si existe; si no, hyper trocea (chunked) la respuesta al cliente.
        let headers =
            inject::build_client_headers(&origin_headers, &verdict.csp, None, true, false);
        let body = if method == Method::HEAD || no_body_status {
            drop(incoming);
            full_body(Bytes::new())
        } else {
            stream_body(incoming)
        };
        let mut resp = Response::new(body);
        *resp.status_mut() = status;
        *resp.headers_mut() = headers;
        resp
    }
}

// ---------------------------------------------------------------------------
// WebSockets (Upgrade: websocket)
// ---------------------------------------------------------------------------

fn build_ws_request_head(path_q: &str, host_header: &str, headers: &[(String, String)]) -> String {
    let mut head = String::new();
    head.push_str("GET ");
    head.push_str(path_q);
    head.push_str(" HTTP/1.1\r\n");
    head.push_str("Host: ");
    head.push_str(host_header);
    head.push_str("\r\n");
    let mut saw_upgrade = false;
    let mut saw_connection_upgrade = false;
    for (name, value) in headers {
        if name.contains('\r')
            || name.contains('\n')
            || value.contains('\r')
            || value.contains('\n')
        {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        match lower.as_str() {
            "host" | "content-length" | "transfer-encoding" | "accept-encoding" | "keep-alive"
            | "te" | "trailer" | "expect" => continue,
            "upgrade" => {
                if value
                    .split(',')
                    .any(|t| t.trim().eq_ignore_ascii_case("websocket"))
                {
                    saw_upgrade = true;
                } else {
                    continue;
                }
            }
            "connection" => {
                if !value.to_ascii_lowercase().contains("upgrade") {
                    continue;
                }
                saw_connection_upgrade = true;
            }
            _ if inject::is_proxy_header(&lower) => continue,
            _ => {}
        }
        head.push_str(name);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    }
    if !saw_upgrade {
        head.push_str("Upgrade: websocket\r\n");
    }
    if !saw_connection_upgrade {
        head.push_str("Connection: Upgrade\r\n");
    }
    head.push_str("\r\n");
    head
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

async fn read_head_bounded<S: AsyncRead + Unpin>(
    io: &mut S,
    max: usize,
) -> std::io::Result<(Vec<u8>, Vec<u8>)> {
    let mut buf: Vec<u8> = Vec::with_capacity(2048);
    let mut tmp = [0u8; 4096];
    loop {
        let n = io.read(&mut tmp).await?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "conexión cerrada antes de completar las cabeceras",
            ));
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            let rest = buf.split_off(pos + 4);
            return Ok((buf, rest));
        }
        if buf.len() > max {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "cabeceras demasiado grandes",
            ));
        }
    }
}

async fn ws_exchange<S>(mut io: S, request_head: &[u8]) -> std::io::Result<(S, Vec<u8>, Vec<u8>)>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    io.write_all(request_head).await?;
    io.flush().await?;
    let (head, rest) = read_head_bounded(&mut io, MAX_WS_HEADER_BYTES).await?;
    Ok((io, head, rest))
}

fn parse_response_head(head: &[u8]) -> Option<(StatusCode, HeaderMap)> {
    let text = std::str::from_utf8(head).ok()?;
    let mut lines = text.split("\r\n");
    let status_line = lines.next()?;
    let mut parts = status_line.split_whitespace();
    let version = parts.next()?;
    if !version.starts_with("HTTP/") {
        return None;
    }
    let code: u16 = parts.next()?.parse().ok()?;
    let status = StatusCode::from_u16(code).ok()?;
    let mut headers = HeaderMap::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        if let (Ok(n), Ok(v)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            headers.append(n, v);
        }
    }
    Some((status, headers))
}

enum WsConn {
    Plain(TcpStream, Vec<u8>, Vec<u8>),
    Tls(Box<TlsStream<TcpStream>>, Vec<u8>, Vec<u8>),
}

async fn handle_websocket(
    req: Request<Incoming>,
    state: Arc<ProxyState>,
    verdict: ShieldVerdict,
) -> Response<ProxyBody> {
    let target = match url::Url::parse(&verdict.url) {
        Ok(u) if matches!(u.scheme(), "http" | "https") => u,
        _ => {
            return text_plain(
                StatusCode::BAD_GATEWAY,
                "502 Bad Gateway - Kürüf: URL de WebSocket inválida",
            )
        }
    };
    let Some(host) = target.host_str().map(inject::normalize_host) else {
        return text_plain(
            StatusCode::BAD_GATEWAY,
            "502 Bad Gateway - Kürüf: URL de WebSocket inválida",
        );
    };
    let Some(port) = target.port_or_known_default() else {
        return text_plain(
            StatusCode::BAD_GATEWAY,
            "502 Bad Gateway - Kürüf: URL de WebSocket inválida",
        );
    };
    let is_https = target.scheme() == "https";
    let mut path_q = target.path().to_string();
    if path_q.is_empty() {
        path_q.push('/');
    }
    if let Some(query) = target.query() {
        path_q.push('?');
        path_q.push_str(query);
    }
    let host_header = inject::host_header_for(&host, port, target.scheme());
    let request_head = build_ws_request_head(&path_q, &host_header, &verdict.headers);

    let connect_and_exchange = async {
        if is_https {
            let tcp = connect_tcp(&host, port)
                .await
                .map_err(|e| format!("conexión: {e}"))?;
            let sni = tls::server_name(&host).map_err(|e| e.to_string())?;
            let connector = TlsConnector::from(state.client_config.clone());
            let tls_stream = connector
                .connect(sni, tcp)
                .await
                .map_err(|e| format!("TLS: {e}"))?;
            let (io, head, rest) = ws_exchange(tls_stream, request_head.as_bytes())
                .await
                .map_err(|e| format!("handshake WS: {e}"))?;
            Ok::<WsConn, String>(WsConn::Tls(Box::new(io), head, rest))
        } else {
            let tcp = connect_tcp(&host, port)
                .await
                .map_err(|e| format!("conexión: {e}"))?;
            let (io, head, rest) = ws_exchange(tcp, request_head.as_bytes())
                .await
                .map_err(|e| format!("handshake WS: {e}"))?;
            Ok::<WsConn, String>(WsConn::Plain(io, head, rest))
        }
    };
    let conn = match tokio::time::timeout(UPSTREAM_TIMEOUT, connect_and_exchange).await {
        Ok(Ok(conn)) => conn,
        _ => {
            return text_plain(
                StatusCode::BAD_GATEWAY,
                "502 Bad Gateway - Kürüf: no se pudo abrir el WebSocket con el origen",
            )
        }
    };
    match conn {
        WsConn::Plain(io, head, rest) => finish_ws(io, head, rest, req).await,
        WsConn::Tls(io, head, rest) => finish_ws(*io, head, rest, req).await,
    }
}

async fn finish_ws<S>(
    mut upstream: S,
    head: Vec<u8>,
    mut rest: Vec<u8>,
    req: Request<Incoming>,
) -> Response<ProxyBody>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let Some((status, headers)) = parse_response_head(&head) else {
        return text_plain(
            StatusCode::BAD_GATEWAY,
            "502 Bad Gateway - Kürüf: respuesta inválida del origen al abrir el WebSocket",
        );
    };
    if status == StatusCode::SWITCHING_PROTOCOLS {
        let on_upgrade = hyper::upgrade::on(req);
        tokio::spawn(async move {
            let Ok(upgraded) = on_upgrade.await else {
                return;
            };
            let mut client_io = TokioIo::new(upgraded);
            // Bytes que el origen ya hubiera enviado tras el 101.
            if !rest.is_empty() && client_io.write_all(&rest).await.is_err() {
                return;
            }
            let _ = tokio::io::copy_bidirectional(&mut client_io, &mut upstream).await;
        });
        let mut resp = Response::new(full_body(Bytes::new()));
        *resp.status_mut() = status;
        // En un 101 se reenvían todas las cabeceras del origen (Connection, Upgrade,
        // Sec-WebSocket-Accept, Sec-WebSocket-Protocol, ...), sin tocar.
        let mut out = HeaderMap::new();
        for (name, value) in headers.iter() {
            out.append(name.clone(), value.clone());
        }
        *resp.headers_mut() = out;
        return resp;
    }

    // El origen rechazó el Upgrade: se reenvía su respuesta (cuerpo pequeño, best-effort).
    let declared = headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<usize>().ok());
    match declared {
        Some(len) if len <= MAX_WS_REJECT_BODY => {
            if rest.len() > len {
                rest.truncate(len);
            }
            if rest.len() < len {
                let need = len - rest.len();
                let mut extra = vec![0u8; need];
                let mut filled = 0;
                while filled < need {
                    match tokio::time::timeout(
                        Duration::from_secs(2),
                        upstream.read(&mut extra[filled..]),
                    )
                    .await
                    {
                        Ok(Ok(0)) | Ok(Err(_)) | Err(_) => break,
                        Ok(Ok(n)) => filled += n,
                    }
                }
                extra.truncate(filled);
                rest.extend_from_slice(&extra);
            }
        }
        _ => {
            let mut tmp = [0u8; 2048];
            while rest.len() < MAX_WS_REJECT_BODY {
                match tokio::time::timeout(Duration::from_millis(500), upstream.read(&mut tmp))
                    .await
                {
                    Ok(Ok(0)) | Ok(Err(_)) | Err(_) => break,
                    Ok(Ok(n)) => {
                        let take = n.min(MAX_WS_REJECT_BODY - rest.len());
                        rest.extend_from_slice(&tmp[..take]);
                    }
                }
            }
        }
    }
    let client_headers =
        inject::build_client_headers(&headers, &[], Some(rest.len()), false, false);
    let mut resp = Response::new(full_body(Bytes::from(rest)));
    *resp.status_mut() = status;
    *resp.headers_mut() = client_headers;
    resp
}
