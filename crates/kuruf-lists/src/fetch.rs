// SPDX-License-Identifier: GPL-3.0-or-later
//! Descarga HTTP(S) de listas de filtros con límite de tamaño y tiempo de espera.

use std::fmt;
use std::io::{self, Read};
use std::time::Duration;

/// Tiempo máximo de espera por defecto, en segundos.
pub const DEFAULT_TIMEOUT_SECS: u64 = 30;
/// Tamaño máximo de descarga por defecto, en bytes (16 MiB).
pub const DEFAULT_MAX_BYTES: usize = 16 * 1024 * 1024;
/// `User-Agent` por defecto.
pub const DEFAULT_USER_AGENT: &str = "Kuruf/0.1 (+https://github.com/peputogamer2/kuruf)";

/// Error producido al descargar una lista.
#[derive(Debug)]
pub enum FetchError {
    /// Error de transporte (DNS, conexión, TLS, tiempo de espera agotado, etc.).
    Network(String),
    /// El servidor respondió con un código HTTP distinto de 2xx.
    Http {
        /// Código de estado HTTP (p. ej. `404`).
        status: u16,
        /// Frase de estado HTTP (p. ej. `"Not Found"`); puede estar vacía.
        reason: String,
    },
    /// La respuesta supera el límite `max_bytes` del [`Fetcher`] (el valor es ese límite).
    TooLarge(usize),
    /// La URL no es `http://` ni `https://`, o está mal formada.
    InvalidUrl(String),
    /// Error de E/S al leer el cuerpo de la respuesta.
    Io(io::Error),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::Network(msg) => write!(f, "error de red: {msg}"),
            FetchError::Http { status, reason } => {
                if reason.is_empty() {
                    write!(f, "HTTP {status}")
                } else {
                    write!(f, "HTTP {status} {reason}")
                }
            }
            FetchError::TooLarge(max) => {
                write!(f, "la respuesta supera el límite de {max} bytes")
            }
            FetchError::InvalidUrl(url) => {
                write!(f, "URL no válida (solo se admite http o https): {url}")
            }
            FetchError::Io(err) => write!(f, "error de E/S al leer la respuesta: {err}"),
        }
    }
}

impl std::error::Error for FetchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FetchError::Io(err) => Some(err),
            _ => None,
        }
    }
}

/// Cliente de descarga de listas.
///
/// `fetch_text` solo admite `http://` y `https://`, aplica `timeout_secs` como tiempo
/// máximo de la petición completa (mínimo efectivo 1 s), sigue hasta 5 redirecciones y
/// lee el cuerpo de forma incremental, cortando en cuanto se superan `max_bytes` bytes
/// (nunca mide primero y descarga después, y no confía en `Content-Length`).
///
/// Si el cuerpo empieza con el BOM UTF-8 (`EF BB BF`) se elimina; si no es UTF-8 válido
/// se convierte con reemplazo (`U+FFFD`). No se envían ni almacenan cookies.
#[derive(Clone, Debug)]
pub struct Fetcher {
    /// Tiempo máximo de la petición completa, en segundos.
    pub timeout_secs: u64,
    /// Tamaño máximo del cuerpo descargado, en bytes.
    pub max_bytes: usize,
    /// Cabecera `User-Agent` a enviar.
    pub user_agent: String,
}

impl Default for Fetcher {
    fn default() -> Self {
        Self {
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            max_bytes: DEFAULT_MAX_BYTES,
            user_agent: DEFAULT_USER_AGENT.to_owned(),
        }
    }
}

impl Fetcher {
    /// Crea un cliente con los valores por defecto (30 s, 16 MiB, `Kuruf/0.1 …`).
    pub fn new() -> Self {
        Self::default()
    }

    /// Descarga `url` y devuelve su cuerpo como texto.
    ///
    /// Errores:
    /// - [`FetchError::InvalidUrl`]: esquema distinto de `http`/`https` o URL vacía/mal formada.
    /// - [`FetchError::Http`]: respuesta con código distinto de 2xx.
    /// - [`FetchError::TooLarge`]: el cuerpo supera `self.max_bytes`.
    /// - [`FetchError::Network`]: fallo de transporte (DNS, TLS, timeout, redirecciones).
    /// - [`FetchError::Io`]: fallo de E/S leyendo el cuerpo.
    pub fn fetch_text(&self, url: &str) -> Result<String, FetchError> {
        if !is_http_url(url) {
            return Err(FetchError::InvalidUrl(url.to_owned()));
        }

        let timeout = Duration::from_secs(self.timeout_secs.max(1));
        let agent = ureq::AgentBuilder::new()
            .timeout(timeout)
            .timeout_connect(timeout)
            .timeout_read(timeout)
            .timeout_write(timeout)
            .redirects(5)
            .build();

        let response = agent
            .get(url)
            .set("User-Agent", &self.user_agent)
            .set("Accept", "*/*")
            .call()
            .map_err(|err| match err {
                ureq::Error::Status(status, resp) => FetchError::Http {
                    status,
                    reason: resp.status_text().to_owned(),
                },
                ureq::Error::Transport(transport) => {
                    if transport.kind() == ureq::ErrorKind::InvalidUrl {
                        FetchError::InvalidUrl(url.to_owned())
                    } else {
                        FetchError::Network(transport.to_string())
                    }
                }
            })?;

        let mut reader = response.into_reader();
        let mut body: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 16 * 1024];
        loop {
            let n = match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => n,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(FetchError::Io(err)),
            };
            if body.len().saturating_add(n) > self.max_bytes {
                return Err(FetchError::TooLarge(self.max_bytes));
            }
            body.extend_from_slice(&chunk[..n]);
        }

        if body.starts_with(&[0xEF, 0xBB, 0xBF]) {
            body.drain(..3);
        }
        Ok(match String::from_utf8(body) {
            Ok(text) => text,
            Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
        })
    }
}

/// Comprueba de forma conservadora que `url` sea `http://` o `https://` con host no vacío
/// y sin espacios ni caracteres de control.
fn is_http_url(url: &str) -> bool {
    if url.is_empty() || url.len() > 8192 {
        return false;
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let bytes = url.as_bytes();
    let rest = if bytes.len() >= 7 && bytes[..7].eq_ignore_ascii_case(b"http://") {
        &url[7..]
    } else if bytes.len() >= 8 && bytes[..8].eq_ignore_ascii_case(b"https://") {
        &url[8..]
    } else {
        return false;
    };
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    !rest[..host_end].is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::{SocketAddr, TcpListener};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};

    /// Servidor HTTP mínimo: responde con `responses[i]` a la i-ésima conexión.
    struct TestServer {
        addr: SocketAddr,
        handle: Option<JoinHandle<()>>,
        requests: Arc<Mutex<Vec<Vec<u8>>>>,
    }

    impl TestServer {
        fn start(responses: Vec<Vec<u8>>) -> TestServer {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
            let addr = listener.local_addr().expect("addr");
            let requests = Arc::new(Mutex::new(Vec::new()));
            let captured = Arc::clone(&requests);
            let handle = thread::spawn(move || {
                for response in responses {
                    let Ok((mut stream, _)) = listener.accept() else {
                        break;
                    };
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 1024];
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    loop {
                        match stream.read(&mut tmp) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                buf.extend_from_slice(&tmp[..n]);
                                if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                    break;
                                }
                            }
                        }
                    }
                    captured.lock().unwrap().push(buf);
                    let _ = stream.write_all(&response);
                    let _ = stream.flush();
                    // Al salir del bucle el socket se cierra: el cliente ve EOF.
                }
            });
            TestServer {
                addr,
                handle: Some(handle),
                requests,
            }
        }

        fn url(&self, path: &str) -> String {
            format!("http://{}{}", self.addr, path)
        }

        fn requests(&self) -> Vec<Vec<u8>> {
            self.requests.lock().unwrap().clone()
        }

        fn join(mut self) {
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn response(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
        let mut out = format!("HTTP/1.1 {status}\r\n").into_bytes();
        for (name, value) in headers {
            out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
        }
        out.extend_from_slice(b"Connection: close\r\n\r\n");
        out.extend_from_slice(body);
        out
    }

    fn small_fetcher(max_bytes: usize) -> Fetcher {
        Fetcher {
            timeout_secs: 5,
            max_bytes,
            user_agent: DEFAULT_USER_AGENT.to_owned(),
        }
    }

    #[test]
    fn defaults_match_contract() {
        let f = Fetcher::new();
        assert_eq!(f.timeout_secs, 30);
        assert_eq!(f.max_bytes, 16 * 1024 * 1024);
        assert_eq!(
            f.user_agent,
            "Kuruf/0.1 (+https://github.com/peputogamer2/kuruf)"
        );
        let d = Fetcher::default();
        assert_eq!(d.timeout_secs, f.timeout_secs);
        assert_eq!(d.max_bytes, f.max_bytes);
        assert_eq!(d.user_agent, f.user_agent);
    }

    #[test]
    fn invalid_urls_are_rejected_without_network() {
        for url in [
            "",
            "   ",
            "example.com/list.txt",
            "ftp://example.org/list.txt",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "http://",
            "https://",
            "http:///solo-ruta",
            "https://?query",
            "http://exa mple.org/x",
            "http://example.org/\nlinea",
            "ühttp://example.org/",
        ] {
            let err = Fetcher::new().fetch_text(url).expect_err("debe fallar");
            assert!(
                matches!(err, FetchError::InvalidUrl(_)),
                "url {url:?} dio {err:?} en lugar de InvalidUrl"
            );
        }
    }

    #[test]
    fn fetch_200_returns_body_and_sends_user_agent() {
        let body = "[Adblock Plus 2.0]\n||ads.example^\n";
        let server = TestServer::start(vec![response(
            "200 OK",
            &[
                ("Content-Type", "text/plain; charset=utf-8"),
                ("Content-Length", &body.len().to_string()),
            ],
            body.as_bytes(),
        )]);
        let text = Fetcher::new()
            .fetch_text(&server.url("/filtros.txt"))
            .expect("200");
        assert_eq!(text, body);
        let requests = server.requests();
        server.join();
        assert_eq!(requests.len(), 1);
        let head = String::from_utf8_lossy(&requests[0]);
        assert!(
            head.starts_with("GET /filtros.txt HTTP/1.1\r\n"),
            "petición: {head}"
        );
        assert!(
            head.contains("user-agent: Kuruf/0.1 (+https://github.com/peputogamer2/kuruf)\r\n")
                || head
                    .contains("User-Agent: Kuruf/0.1 (+https://github.com/peputogamer2/kuruf)\r\n"),
            "cabeceras: {head}"
        );
    }

    #[test]
    fn custom_user_agent_is_used() {
        let server = TestServer::start(vec![response("200 OK", &[("Content-Length", "2")], b"ok")]);
        let fetcher = Fetcher {
            user_agent: "AgentePrueba/9.9".to_owned(),
            ..Fetcher::new()
        };
        assert_eq!(fetcher.fetch_text(&server.url("/x")).unwrap(), "ok");
        let requests = server.requests();
        server.join();
        let head = String::from_utf8_lossy(&requests[0]).to_ascii_lowercase();
        assert!(
            head.contains("user-agent: agenteprueba/9.9\r\n"),
            "cabeceras: {head}"
        );
    }

    #[test]
    fn http_errors_map_to_http_variant() {
        let server = TestServer::start(vec![
            response("404 Not Found", &[("Content-Length", "9")], b"no existe"),
            response("500 Internal Server Error", &[("Content-Length", "0")], b""),
            response("403 Forbidden", &[], b""),
        ]);
        let fetcher = Fetcher::new();
        match fetcher.fetch_text(&server.url("/a")) {
            Err(FetchError::Http { status, reason }) => {
                assert_eq!(status, 404);
                assert_eq!(reason, "Not Found");
            }
            other => panic!("se esperaba Http 404, llegó {other:?}"),
        }
        match fetcher.fetch_text(&server.url("/b")) {
            Err(FetchError::Http { status, reason }) => {
                assert_eq!(status, 500);
                assert_eq!(reason, "Internal Server Error");
            }
            other => panic!("se esperaba Http 500, llegó {other:?}"),
        }
        match fetcher.fetch_text(&server.url("/c")) {
            Err(FetchError::Http { status, .. }) => assert_eq!(status, 403),
            other => panic!("se esperaba Http 403, llegó {other:?}"),
        }
        server.join();
    }

    #[test]
    fn body_over_limit_is_too_large() {
        let body = vec![b'a'; 100];
        let server = TestServer::start(vec![response(
            "200 OK",
            &[("Content-Length", "100")],
            &body,
        )]);
        let err = small_fetcher(50)
            .fetch_text(&server.url("/grande"))
            .expect_err("debe fallar");
        assert!(matches!(err, FetchError::TooLarge(50)), "llegó {err:?}");
        server.join();
    }

    #[test]
    fn body_exactly_at_limit_is_accepted() {
        let body = vec![b'b'; 64];
        let server = TestServer::start(vec![
            response("200 OK", &[("Content-Length", "64")], &body),
            response("200 OK", &[("Content-Length", "64")], &body),
        ]);
        let ok = small_fetcher(64)
            .fetch_text(&server.url("/justo"))
            .expect("cabe justo");
        assert_eq!(ok.len(), 64);
        let err = small_fetcher(63)
            .fetch_text(&server.url("/uno-mas"))
            .expect_err("no cabe");
        assert!(matches!(err, FetchError::TooLarge(63)), "llegó {err:?}");
        server.join();
    }

    #[test]
    fn lying_content_length_huge_is_never_trusted_for_too_large() {
        // Content-Length anuncia 1 GB: no se rechaza por la cabecera ni se reserva
        // memoria por ella. Si el servidor cierra antes (cuerpo truncado) -> Io,
        // nunca TooLarge; si el cuerpo real supera max_bytes, se corta al superarlo.
        let short = b"0123456789";
        let long = vec![b'7'; 100];
        let server = TestServer::start(vec![
            response("200 OK", &[("Content-Length", "1000000000")], short),
            response("200 OK", &[("Content-Length", "1000000000")], &long),
        ]);
        let err = small_fetcher(100)
            .fetch_text(&server.url("/miente-truncado"))
            .expect_err("cuerpo truncado");
        assert!(
            matches!(err, FetchError::Io(_)),
            "se esperaba Io, llegó {err:?}"
        );
        let err = small_fetcher(50)
            .fetch_text(&server.url("/miente-demasiado"))
            .expect_err("supera el límite");
        assert!(matches!(err, FetchError::TooLarge(50)), "llegó {err:?}");
        server.join();
    }

    #[test]
    fn lying_content_length_large_body_never_reads_past_declared_length() {
        // Content-Length: 5 con 100 bytes en el socket: para HTTP el cuerpo son 5 bytes;
        // el cliente no debe consumir ni acumular los 95 restantes.
        let mut raw = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\n".to_vec();
        raw.extend_from_slice(&[b'x'; 100]);
        let server = TestServer::start(vec![raw]);
        let text = small_fetcher(50)
            .fetch_text(&server.url("/miente-pequeno"))
            .expect("solo 5 bytes");
        assert_eq!(text, "xxxxx");
        server.join();
    }

    #[test]
    fn no_content_length_reads_until_eof_and_limits() {
        let body = b"0123456789";
        let big = vec![b'z'; 200];
        let server = TestServer::start(vec![
            response("200 OK", &[], body),
            response("200 OK", &[], &big),
        ]);
        assert_eq!(
            small_fetcher(10)
                .fetch_text(&server.url("/cabe"))
                .expect("cabe justo"),
            "0123456789"
        );
        let err = small_fetcher(100)
            .fetch_text(&server.url("/sin-longitud"))
            .expect_err("supera");
        assert!(matches!(err, FetchError::TooLarge(100)), "llegó {err:?}");
        server.join();
    }

    #[test]
    fn chunked_body_is_read_and_limited() {
        let body = b"hola mundo";
        let first = response(
            "200 OK",
            &[("Transfer-Encoding", "chunked")],
            b"5\r\nhola \r\n5\r\nmundo\r\n0\r\n\r\n",
        );
        let second = response(
            "200 OK",
            &[("Transfer-Encoding", "chunked")],
            b"5\r\nhola \r\n5\r\nmundo\r\n0\r\n\r\n",
        );
        let server = TestServer::start(vec![first, second]);
        let fetcher = small_fetcher(body.len());
        assert_eq!(
            fetcher.fetch_text(&server.url("/chunked")).unwrap(),
            "hola mundo"
        );
        let err = small_fetcher(body.len() - 1)
            .fetch_text(&server.url("/chunked"))
            .expect_err("debe superar el límite");
        assert!(matches!(err, FetchError::TooLarge(9)), "llegó {err:?}");
        server.join();
    }

    #[test]
    fn utf8_bom_is_stripped_and_invalid_utf8_is_lossy() {
        let mut with_bom = vec![0xEF, 0xBB, 0xBF];
        with_bom.extend_from_slice("[Adblock Plus 2.0]\n".as_bytes());
        let mut invalid = b"hola".to_vec();
        invalid.extend_from_slice(&[0xFF, 0xFE]);
        let server = TestServer::start(vec![
            response(
                "200 OK",
                &[("Content-Length", &with_bom.len().to_string())],
                &with_bom,
            ),
            response(
                "200 OK",
                &[("Content-Length", &invalid.len().to_string())],
                &invalid,
            ),
        ]);
        let fetcher = Fetcher::new();
        assert_eq!(
            fetcher.fetch_text(&server.url("/bom")).unwrap(),
            "[Adblock Plus 2.0]\n"
        );
        let lossy = fetcher.fetch_text(&server.url("/binario")).unwrap();
        assert_eq!(lossy, "hola\u{FFFD}\u{FFFD}");
        server.join();
    }

    #[test]
    fn empty_body_is_ok() {
        let server = TestServer::start(vec![
            response("200 OK", &[("Content-Length", "0")], b""),
            response("200 OK", &[("Content-Length", "0")], b""),
        ]);
        assert_eq!(
            Fetcher::new().fetch_text(&server.url("/vacio")).unwrap(),
            ""
        );
        assert_eq!(
            small_fetcher(0)
                .fetch_text(&server.url("/vacio-cero"))
                .unwrap(),
            ""
        );
        server.join();
    }

    #[test]
    fn connection_refused_is_network_error() {
        // Puerto reservado y cerrado inmediatamente: la conexión debe fallar rápido.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let fetcher = Fetcher {
            timeout_secs: 2,
            ..Fetcher::new()
        };
        match fetcher.fetch_text(&format!("http://{addr}/lista.txt")) {
            Err(FetchError::Network(msg)) => assert!(!msg.is_empty()),
            other => panic!("se esperaba Network, llegó {other:?}"),
        }
    }

    #[test]
    fn timeout_is_enforced() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let _slow = thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                // Aceptamos y no respondemos hasta pasados 3 s (el cliente expira antes).
                thread::sleep(Duration::from_secs(3));
                drop(stream);
            }
        });
        let fetcher = Fetcher {
            timeout_secs: 1,
            ..Fetcher::new()
        };
        let start = std::time::Instant::now();
        let result = fetcher.fetch_text(&format!("http://{addr}/lenta.txt"));
        let elapsed = start.elapsed();
        assert!(
            matches!(result, Err(FetchError::Network(_)) | Err(FetchError::Io(_))),
            "se esperaba error de timeout, llegó {result:?}"
        );
        assert!(
            elapsed < Duration::from_millis(2900),
            "tardó demasiado: {elapsed:?}"
        );
    }

    #[test]
    fn error_display_and_source_are_implemented() {
        let e = FetchError::TooLarge(1234);
        assert!(e.to_string().contains("1234"));
        let e = FetchError::Http {
            status: 404,
            reason: "Not Found".to_owned(),
        };
        assert!(e.to_string().contains("404"));
        let e = FetchError::Http {
            status: 418,
            reason: String::new(),
        };
        assert_eq!(e.to_string(), "HTTP 418");
        let e = FetchError::InvalidUrl("ftp://x".to_owned());
        assert!(e.to_string().contains("ftp://x"));
        let e = FetchError::Network("boom".to_owned());
        assert!(e.to_string().contains("boom"));
        let io_err = FetchError::Io(io::Error::new(io::ErrorKind::UnexpectedEof, "corte"));
        assert!(std::error::Error::source(&io_err).is_some());
        assert!(std::error::Error::source(&FetchError::TooLarge(1)).is_none());
        let _: &dyn std::error::Error = &FetchError::TooLarge(1);
    }

    #[test]
    fn url_validation_helper() {
        assert!(is_http_url("http://example.org"));
        assert!(is_http_url("https://example.org/a?b=c#d"));
        assert!(is_http_url("HTTPS://EXAMPLE.ORG/x"));
        assert!(is_http_url("http://127.0.0.1:8080/x"));
        assert!(!is_http_url("http://"));
        assert!(!is_http_url("http:///x"));
        assert!(!is_http_url("https://#frag"));
        assert!(!is_http_url("ftp://example.org"));
        assert!(!is_http_url("ühttp://example.org/"));
        let long = format!("https://example.org/{}", "a".repeat(9000));
        assert!(!is_http_url(&long));
    }
}
