// SPDX-License-Identifier: GPL-3.0-or-later
//! # kuruf-proxy — proxy local HTTP/HTTPS con MITM para Kürüf
//!
//! Proxy HTTP/1.1 que hace que el escudo de Kürüf ([`kuruf_engine::Shield`]) funcione
//! con cualquier Chromium (y con el fork cuando esté compilado), sin acoplar el escudo
//! al navegador:
//!
//! - **HTTP en claro**: acepta peticiones con URL absoluta (`GET http://host/ruta`) y
//!   las reenvía aplicando el escudo.
//! - **HTTPS (MITM)**: acepta `CONNECT host:puerto`, responde `200 Connection
//!   Established` y termina TLS con un certificado hoja firmado por la CA local de
//!   Kürüf ([`ensure_ca`]); dentro del túnel sirve HTTP/1.1 y aplica el escudo.
//! - **Bloqueo y redirecciones**: `Block` → `403` con página de marca para navegaciones
//!   de documento o `204` para el resto; `Redirect(token)` → recurso neutered de
//!   [`kuruf_resources::redirect`] con CORS abierto (o bloqueo si el token no existe).
//! - **Privacidad y red**: se reenvía a `verdict.url` con las cabeceras
//!   `verdict.headers` (sin parámetros de rastreo, `Referer` saneado, `Sec-GPC`,
//!   client hints minimizados, `Accept-Encoding: identity`, sin hop-by-hop).
//! - **Inyección**: en respuestas HTML sin comprimir añade `<style id="kuruf-cosmetic">`
//!   y `<script id="kuruf-shield" data-kuruf="page">` antes de `</head>` (o `</body>` o
//!   al inicio) y añade los `$csp` como cabeceras `Content-Security-Policy` extra.
//! - **WebSockets**: los `Upgrade: websocket` permitidos se tunelan en bruto tras
//!   reenviar el handshake al origen.
//!
//! ## Uso
//!
//! ```no_run
//! use std::net::SocketAddr;
//! use std::sync::Arc;
//! use kuruf_engine::{Config, Shield};
//! use kuruf_proxy::{ensure_ca, run, ProxyOptions};
//!
//! let cfg = Config::default();
//! let shield = Arc::new(Shield::from_config_with_internal(&cfg, &[]));
//! let info = ensure_ca(&cfg.ca_dir()).expect("CA local");
//! println!("SPKI: {}", info.spki_sha256_base64);
//! let options = ProxyOptions {
//!     listen: "127.0.0.1:8787".parse::<SocketAddr>().unwrap(),
//!     inject_cosmetics: true,
//!     inject_scriptlets: true,
//!     ca_dir: cfg.ca_dir(),
//! };
//! run(shield, options).expect("proxy");
//! ```
//!
//! ## Limitaciones conocidas
//!
//! - Solo HTTP/1.1 (no HTTP/2 ni HTTP/3 dentro del túnel; ALPN fuerza `http/1.1`).
//! - El proxy pide `Accept-Encoding: identity` a los orígenes para poder inspeccionar e
//!   inyectar HTML sin comprimir; no implementa descompresión. Si un origen responde
//!   comprimido de todos modos, la respuesta pasa sin inyectar.
//! - Los cuerpos de petición se bufferizan hasta 32 MiB (más → `413`); los cuerpos HTML
//!   a inyectar se bufferizan hasta 32 MiB (más → `502`). El resto de respuestas se
//!   transmiten en streaming.
//! - La inyección HTML asume codificaciones compatibles con ASCII (UTF-8, Latin-1);
//!   en UTF-16 u otras no se detecta el marcado y el resultado no es fiable.
//! - Cada petición normal abre una conexión nueva al origen (`Connection: close`).
//! - La clave privada de la CA se guarda como archivo normal del usuario (sin ACL
//!   reforzada en Windows).
//! - `run` es bloqueante y crea su propio runtime tokio: debe llamarse desde un hilo
//!   síncrono, no desde dentro de otro runtime tokio.

#![forbid(unsafe_code)]

mod ca;
mod inject;
mod proxy;
mod tls;

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use kuruf_engine::Shield;
use rustls::pki_types::CertificateDer;
use tokio::sync::oneshot;

pub use ca::ensure_ca;

/// Opciones del proxy local.
#[derive(Clone, Debug)]
pub struct ProxyOptions {
    /// Dirección local donde escucha el proxy (p. ej. `127.0.0.1:8787`; puerto `0` pide
    /// uno libre al sistema, útil en tests).
    pub listen: SocketAddr,
    /// Inyectar el CSS cosmético (`<style id="kuruf-cosmetic">`) en las páginas HTML.
    pub inject_cosmetics: bool,
    /// Inyectar el JS de página (`<script id="kuruf-shield" data-kuruf="page">`):
    /// hardening de privacidad + runtime procedural + scriptlets.
    pub inject_scriptlets: bool,
    /// Directorio donde viven (o se crean) `ca.pem` y `ca.key`.
    pub ca_dir: PathBuf,
}

/// Información de la CA local de Kürüf.
#[derive(Clone, Debug)]
pub struct CaInfo {
    /// Ruta del certificado PEM de la CA (`<ca_dir>/ca.pem`).
    pub cert_path: PathBuf,
    /// Ruta de la clave privada PKCS#8 PEM de la CA (`<ca_dir>/ca.key`).
    pub key_path: PathBuf,
    /// Contenido PEM del certificado de la CA.
    pub cert_pem: String,
    /// SHA-256 en hexadecimal (minúsculas, 64 caracteres) del DER del certificado.
    pub fingerprint_sha256: String,
    /// SHA-256 en base64 estándar del SubjectPublicKeyInfo DER completo del certificado
    /// (lo que espera `--ignore-certificate-errors-spki-list` de Chromium).
    pub spki_sha256_base64: String,
}

/// Errores del proxy.
#[derive(Debug)]
pub enum ProxyError {
    /// Error de entrada/salida (archivos de la CA, runtime, sockets).
    Io(std::io::Error),
    /// Error de TLS (configuración, handshake, certificados de origen).
    Tls(String),
    /// Error relacionado con la CA local o los certificados hoja.
    Cert(String),
    /// No se pudo abrir el socket de escucha.
    Bind(String),
    /// Otros errores (p. ej. llamar a [`run`] desde un runtime tokio).
    Other(String),
}

impl fmt::Display for ProxyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProxyError::Io(e) => write!(f, "error de E/S del proxy: {e}"),
            ProxyError::Tls(msg) => write!(f, "error TLS del proxy: {msg}"),
            ProxyError::Cert(msg) => write!(f, "error de la CA local: {msg}"),
            ProxyError::Bind(msg) => write!(f, "no se pudo abrir el puerto del proxy: {msg}"),
            ProxyError::Other(msg) => write!(f, "error del proxy: {msg}"),
        }
    }
}

impl std::error::Error for ProxyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ProxyError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for ProxyError {
    fn from(e: std::io::Error) -> Self {
        ProxyError::Io(e)
    }
}

/// Arranca el proxy y bloquea el hilo actual hasta que se detiene (Ctrl+C en modo
/// normal, o un error fatal de escucha).
///
/// Crea su propio runtime tokio multi-hilo, así que debe invocarse desde un hilo
/// síncrono (no desde dentro de otro runtime tokio; en ese caso devuelve
/// [`ProxyError::Other`]). Al arrancar imprime en **stderr** la dirección de escucha,
/// la ruta de la CA, su SPKI y cómo lanzar Chromium con el proxy.
///
/// Devuelve `Ok(())` cuando se pulsa Ctrl+C, o [`ProxyError::Cert`] / [`ProxyError::Bind`]
/// / [`ProxyError::Io`] si la CA o el socket fallan.
pub fn run(shield: Arc<Shield>, options: ProxyOptions) -> Result<(), ProxyError> {
    run_with(shield, options, Vec::new(), None)
}

/// Variante de [`run`] para tests de integración offline.
///
/// - `extra_upstream_roots`: raíces TLS adicionales (además de las de `webpki-roots`)
///   para confiar en orígenes HTTPS locales firmados por una CA de prueba.
/// - `ready`: si viene, al escuchar se envía la dirección real (resuelve el puerto `0`),
///   no se imprime el banner ni se instala el manejador de Ctrl+C.
///
/// No forma parte de la API estable.
#[doc(hidden)]
pub fn run_with(
    shield: Arc<Shield>,
    options: ProxyOptions,
    extra_upstream_roots: Vec<CertificateDer<'static>>,
    ready: Option<oneshot::Sender<SocketAddr>>,
) -> Result<(), ProxyError> {
    proxy::run_blocking(shield, options, extra_upstream_roots, ready, None)
}

/// Como [`run_with`], pero además acepta una futura `shutdown` que detiene el bucle de
/// aceptación cuando se completa (para que los tests puedan cerrar el proxy y unir su
/// hilo limpiamente). Si `shutdown` es `Some`, no se instala el manejador de Ctrl+C.
///
/// No forma parte de la API estable.
#[doc(hidden)]
pub fn run_with_shutdown<F>(
    shield: Arc<Shield>,
    options: ProxyOptions,
    extra_upstream_roots: Vec<CertificateDer<'static>>,
    ready: Option<oneshot::Sender<SocketAddr>>,
    shutdown: F,
) -> Result<(), ProxyError>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    proxy::run_blocking(
        shield,
        options,
        extra_upstream_roots,
        ready,
        Some(Box::pin(shutdown)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_error_display_and_source() {
        let io = ProxyError::from(std::io::Error::new(std::io::ErrorKind::NotFound, "x"));
        assert!(matches!(io, ProxyError::Io(_)));
        assert!(io.to_string().contains("E/S"));
        assert!(std::error::Error::source(&io).is_some());

        let cert = ProxyError::Cert("ca mala".into());
        assert!(cert.to_string().contains("ca mala"));
        assert!(std::error::Error::source(&cert).is_none());

        let tls = ProxyError::Tls("tls mal".into());
        assert!(tls.to_string().contains("tls mal"));

        let bind = ProxyError::Bind("ocupado".into());
        assert!(bind.to_string().contains("ocupado"));

        let other = ProxyError::Other("otro".into());
        assert!(other.to_string().contains("otro"));
        // `Debug` disponible para logs.
        assert!(format!("{tls:?}").contains("tls mal"));
    }
}
