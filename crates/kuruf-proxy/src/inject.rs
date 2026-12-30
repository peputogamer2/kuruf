// SPDX-License-Identifier: GPL-3.0-or-later
//! Utilidades puras del proxy: clasificación de peticiones, cabeceras hop-by-hop,
//! inyección de CSS/JS en HTML, páginas de marca y construcción de URLs.
//!
//! Todo aquí es síncrono y sin estado para poder probarlo unitariamente sin red.

use hyper::header::{HeaderMap, HeaderName, HeaderValue, CONNECTION, CONTENT_LENGTH};
use kuruf_engine::RequestType;

/// Devuelve el valor de la primera cabecera con ese nombre (sin distinguir mayúsculas).
pub fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Extrae los tokens listados en las cabeceras `Connection` / `Proxy-Connection`.
pub fn connection_tokens(headers: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("connection") || k.eq_ignore_ascii_case("proxy-connection") {
            for token in v.split(',') {
                let t = token.trim().to_ascii_lowercase();
                if !t.is_empty() && !out.contains(&t) {
                    out.push(t);
                }
            }
        }
    }
    out
}

const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// `true` si la cabecera es hop-by-hop (lista estándar o token listado en `Connection`).
pub fn is_hop_by_hop(name: &str, extra_tokens: &[String]) -> bool {
    let lower = name.to_ascii_lowercase();
    HOP_BY_HOP.contains(&lower.as_str()) || extra_tokens.iter().any(|t| t == &lower)
}

/// `true` si la cabecera empieza por `Proxy-` (sin distinguir mayúsculas).
pub fn is_proxy_header(name: &str) -> bool {
    name.as_bytes()
        .get(..6)
        .map(|p| p.eq_ignore_ascii_case(b"proxy-"))
        .unwrap_or(false)
}

/// `true` si la petición pide un Upgrade a WebSocket.
pub fn is_websocket_upgrade(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("upgrade"))
        .any(|(_, v)| {
            v.split(',')
                .any(|t| t.trim().eq_ignore_ascii_case("websocket"))
        })
}

/// Deduce el [`RequestType`] de Kürüf a partir de `Sec-Fetch-Dest`, `Upgrade` y `Accept`.
///
/// - `Sec-Fetch-Dest` manda si trae un valor conocido: `document`→Document,
///   `iframe`/`frame`→Subdocument, `script`/`worker`→Script, `image`→Image,
///   `style`→Stylesheet, `font`→Font, `video`/`audio`/`track`→Media,
///   `empty`→Websocket si hay `Upgrade: websocket` y si no Xhr, `embed`/`object`→Other,
///   `websocket`→Websocket. Un valor desconocido cae al heurístico por `Accept`.
/// - Si no hay `Sec-Fetch-Dest` (o no se reconoce), se mira `Accept`:
///   `text/html`→Document, `text/css`→Stylesheet, `image/`→Image, `javascript`→Script,
///   y si no `Other`. Con `Sec-Fetch-Mode: navigate` y `Accept` HTML (o ausente) → Document.
pub fn request_type_from_headers(headers: &[(String, String)]) -> RequestType {
    let ws_upgrade = is_websocket_upgrade(headers);
    if let Some(dest) = header_value(headers, "sec-fetch-dest") {
        match dest.trim().to_ascii_lowercase().as_str() {
            "document" => return RequestType::Document,
            "iframe" | "frame" => return RequestType::Subdocument,
            "script" | "worker" | "sharedworker" | "serviceworker" => return RequestType::Script,
            "image" => return RequestType::Image,
            "style" => return RequestType::Stylesheet,
            "font" => return RequestType::Font,
            "video" | "audio" | "track" => return RequestType::Media,
            "empty" => {
                return if ws_upgrade {
                    RequestType::Websocket
                } else {
                    RequestType::Xhr
                }
            }
            "websocket" => return RequestType::Websocket,
            "embed" | "object" => return RequestType::Other,
            _ => {}
        }
    }
    if ws_upgrade {
        return RequestType::Websocket;
    }
    let accept = header_value(headers, "accept")
        .unwrap_or("")
        .to_ascii_lowercase();
    let mode = header_value(headers, "sec-fetch-mode")
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if accept.contains("text/html") || accept.contains("application/xhtml+xml") {
        return RequestType::Document;
    }
    if mode == "navigate" && accept.trim().is_empty() {
        return RequestType::Document;
    }
    if accept.contains("text/css") {
        return RequestType::Stylesheet;
    }
    if accept.contains("image/") {
        return RequestType::Image;
    }
    if accept.contains("javascript") {
        return RequestType::Script;
    }
    RequestType::Other
}

/// Calcula `document_url` a partir del `Referer` entrante.
///
/// Para navegaciones de documento devuelve `None`; para el resto acepta el `Referer`
/// solo si es una URL `http(s)` absoluta parseable (si no, `None`).
pub fn document_url_from_headers(
    headers: &[(String, String)],
    request_type: RequestType,
) -> Option<String> {
    if request_type == RequestType::Document {
        return None;
    }
    let referer = header_value(headers, "referer")?.trim();
    if referer.is_empty() || referer.len() > 8192 {
        return None;
    }
    let parsed = url::Url::parse(referer).ok()?;
    if matches!(parsed.scheme(), "http" | "https") {
        Some(parsed.to_string())
    } else {
        None
    }
}

/// `true` si el `Content-Type` es HTML (`text/html` o `application/xhtml+xml`).
pub fn is_html_content_type(content_type: &str) -> bool {
    fn matches_mime(ct: &str, mime: &str) -> bool {
        match ct.strip_prefix(mime) {
            Some(rest) => {
                rest.is_empty()
                    || rest.starts_with(';')
                    || rest.starts_with(|c: char| c.is_ascii_whitespace())
            }
            None => false,
        }
    }
    let ct = content_type.trim_start().to_ascii_lowercase();
    matches_mime(&ct, "text/html") || matches_mime(&ct, "application/xhtml+xml")
}

/// `true` si no hay `Content-Encoding` o es `identity` (cuerpo sin comprimir).
pub fn is_identity_or_absent_encoding(value: Option<&str>) -> bool {
    match value {
        None => true,
        Some(v) => {
            let v = v.trim().to_ascii_lowercase();
            v.is_empty() || v == "identity"
        }
    }
}

/// Búsqueda de subcadena ASCII sin distinguir mayúsculas. Devuelve el índice inicial.
pub fn find_ci(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    let first = needle[0].to_ascii_lowercase();
    let mut i = 0;
    while i + needle.len() <= haystack.len() {
        if haystack[i].to_ascii_lowercase() == first
            && haystack[i..i + needle.len()].eq_ignore_ascii_case(needle)
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Inserta `\` tras `<` en cada aparición (sin distinguir mayúsculas) de `tag`.
fn escape_close_tag(input: &str, tag: &[u8]) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 8);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<'
            && i + tag.len() <= bytes.len()
            && bytes[i..i + tag.len()].eq_ignore_ascii_case(tag)
        {
            out.push(b'<');
            out.push(b'\\');
            out.extend_from_slice(&bytes[i + 1..i + tag.len()]);
            i += tag.len();
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

/// Neutraliza `</script` (sin distinguir mayúsculas) dentro de JS incrustado en HTML.
pub fn escape_script_close(js: &str) -> String {
    escape_close_tag(js, b"</script")
}

/// Neutraliza `</style` (sin distinguir mayúsculas) dentro de CSS incrustado en HTML.
pub fn escape_style_close(css: &str) -> String {
    escape_close_tag(css, b"</style")
}

/// Construye el bloque `<style id="kuruf-cosmetic">` + `<script id="kuruf-shield">`
/// que se inyectará en el HTML. Devuelve `None` si no hay nada que inyectar.
pub fn build_injection_snippet(css: Option<&str>, js: Option<&str>) -> Option<String> {
    let css = css.filter(|c| !c.is_empty());
    let js = js.filter(|j| !j.is_empty());
    if css.is_none() && js.is_none() {
        return None;
    }
    let mut out = String::new();
    if let Some(css) = css {
        out.push_str("<style id=\"kuruf-cosmetic\">\n");
        out.push_str(&escape_style_close(css));
        out.push_str("\n</style>\n");
    }
    if let Some(js) = js {
        out.push_str("<script id=\"kuruf-shield\" data-kuruf=\"page\">\n");
        out.push_str(&escape_script_close(js));
        out.push_str("\n</script>\n");
    }
    Some(out)
}

/// Inserta `snippet` en el HTML: antes del primer `</head>` (sin distinguir mayúsculas);
/// si no hay, antes del primer `</body>`; si tampoco, al principio del documento.
pub fn inject_html(html: &[u8], snippet: &str) -> Vec<u8> {
    let pos = find_ci(html, b"</head>")
        .or_else(|| find_ci(html, b"</body>"))
        .unwrap_or(0);
    let mut out = Vec::with_capacity(html.len() + snippet.len());
    out.extend_from_slice(&html[..pos]);
    out.extend_from_slice(snippet.as_bytes());
    out.extend_from_slice(&html[pos..]);
    out
}

/// Construye las cabeceras que se envían al origen a partir de `verdict.headers`.
///
/// - Fija `Host` al destino real.
/// - Elimina hop-by-hop (incluidos los tokens de `Connection`), `Proxy-*`,
///   `Content-Length`, `Expect` y el `Accept-Encoding` original.
/// - Añade `Accept-Encoding: identity` (HTML sin comprimir para poder inyectar; es un
///   compromiso consciente: se pierde compresión en las respuestas) y
///   `Connection: close` (una conexión al origen por petición).
/// - Conserva el resto (incluido el `Referer` ya saneado por el escudo, o su ausencia).
pub fn build_upstream_headers(
    verdict_headers: &[(String, String)],
    host_header: &str,
) -> Vec<(String, String)> {
    let tokens = connection_tokens(verdict_headers);
    let mut out = Vec::with_capacity(verdict_headers.len() + 3);
    out.push(("Host".to_string(), host_header.to_string()));
    for (name, value) in verdict_headers {
        let lower = name.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "host" | "accept-encoding" | "content-length" | "expect"
        ) {
            continue;
        }
        if is_hop_by_hop(&lower, &tokens) || is_proxy_header(&lower) {
            continue;
        }
        out.push((name.clone(), value.clone()));
    }
    out.push(("Accept-Encoding".to_string(), "identity".to_string()));
    out.push(("Connection".to_string(), "close".to_string()));
    out
}

/// Construye las cabeceras de la respuesta que se envía al cliente.
///
/// - Copia las del origen eliminando hop-by-hop (incluidos los tokens de su
///   `Connection`) y `Proxy-*`.
/// - `Content-Length`: si `keep_origin_content_length` se conserva el del origen; si no,
///   se descarta y se fija `content_length` (si viene) con el tamaño real del cuerpo.
/// - `drop_content_encoding`: quita `Content-Encoding` (solo si se ha reprogramado el
///   cuerpo; el proxy nunca descomprime, así que en la práctica es `false`).
/// - Añade cada valor de `csp` como cabecera `Content-Security-Policy` adicional
///   (append; no sustituye las del sitio).
pub fn build_client_headers(
    origin: &HeaderMap,
    csp: &[String],
    content_length: Option<usize>,
    keep_origin_content_length: bool,
    drop_content_encoding: bool,
) -> HeaderMap {
    let mut tokens: Vec<String> = Vec::new();
    for value in origin.get_all(CONNECTION).iter() {
        if let Ok(s) = value.to_str() {
            for token in s.split(',') {
                let t = token.trim().to_ascii_lowercase();
                if !t.is_empty() && !tokens.contains(&t) {
                    tokens.push(t);
                }
            }
        }
    }
    let mut out = HeaderMap::new();
    for (name, value) in origin.iter() {
        let n = name.as_str();
        if is_hop_by_hop(n, &tokens) || is_proxy_header(n) {
            continue;
        }
        if n == "content-length" && !keep_origin_content_length {
            continue;
        }
        if n == "content-encoding" && drop_content_encoding {
            continue;
        }
        out.append(name.clone(), value.clone());
    }
    if let Some(len) = content_length {
        if !keep_origin_content_length {
            if let Ok(v) = HeaderValue::from_str(&len.to_string()) {
                out.insert(CONTENT_LENGTH, v);
            }
        }
    }
    for value in csp {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(v) = HeaderValue::from_str(trimmed) {
            out.append(HeaderName::from_static("content-security-policy"), v);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// URLs
// ---------------------------------------------------------------------------

/// Normaliza un host: quita corchetes IPv6, punto final y pasa a minúsculas.
pub fn normalize_host(host: &str) -> String {
    let mut h = host.trim();
    if let Some(inner) = h.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        h = inner;
    }
    h.trim_end_matches('.').to_ascii_lowercase()
}

fn parse_port(p: &str) -> Option<u16> {
    if p.is_empty() || p.len() > 5 || !p.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let port: u16 = p.parse().ok()?;
    if port == 0 {
        None
    } else {
        Some(port)
    }
}

fn valid_hostname(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('.')
        && !host.contains("..")
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
}

/// Parsea una autoridad `host[:puerto]` o `[ipv6][:puerto]`.
///
/// Devuelve `(host normalizado sin corchetes, puerto)`; usa `default_port` si no hay
/// puerto. Rechaza hosts vacíos, caracteres raros, puertos 0/no numéricos e IPv6 sin
/// corchetes.
pub fn parse_authority(authority: &str, default_port: u16) -> Option<(String, u16)> {
    let s = authority.trim();
    if s.is_empty() || s.len() > 300 {
        return None;
    }
    if let Some(rest) = s.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        if host.is_empty()
            || !host
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        {
            return None;
        }
        let port = if after.is_empty() {
            default_port
        } else {
            let p = after.strip_prefix(':')?;
            parse_port(p)?
        };
        return Some((host.to_ascii_lowercase(), port));
    }
    let (host, port) = match s.rsplit_once(':') {
        Some((h, p)) => {
            if h.contains(':') {
                return None; // IPv6 sin corchetes
            }
            (h, parse_port(p)?)
        }
        None => (s, default_port),
    };
    if !valid_hostname(host) {
        return None;
    }
    let host = normalize_host(host);
    if !valid_hostname(&host) {
        return None;
    }
    Some((host, port))
}

/// Puerto por defecto de un esquema (`https` → 443; resto → 80).
pub fn default_port_for_scheme(scheme: &str) -> u16 {
    if scheme.eq_ignore_ascii_case("https") {
        443
    } else {
        80
    }
}

/// Formatea una autoridad para la cabecera `Host` (sin puerto si es el del esquema).
pub fn host_header_for(host: &str, port: u16, scheme: &str) -> String {
    format_authority(host, port, default_port_for_scheme(scheme))
}

/// Formatea `host[:puerto]` (con corchetes si es IPv6); omite el puerto si es el defecto.
pub fn format_authority(host: &str, port: u16, default_port: u16) -> String {
    let host = normalize_host(host);
    let h = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    if port == default_port {
        h
    } else {
        format!("{h}:{port}")
    }
}

/// Reconstruye la URL completa de una petición origin-form recibida dentro de un túnel.
pub fn tunnel_url(scheme: &str, host: &str, port: u16, path_and_query: &str) -> String {
    let default = default_port_for_scheme(scheme);
    let pq = if path_and_query.starts_with('/') {
        path_and_query.to_string()
    } else {
        format!("/{path_and_query}")
    };
    format!(
        "{}://{}{}",
        scheme.to_ascii_lowercase(),
        format_authority(host, port, default),
        pq
    )
}

// ---------------------------------------------------------------------------
// Páginas de marca
// ---------------------------------------------------------------------------

/// Escapa texto para incrustarlo en HTML (`& < > " '`).
pub fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

const BRAND_STYLE: &str = ":root{color-scheme:dark}*{box-sizing:border-box}html,body{margin:0}body{min-height:100vh;display:flex;align-items:center;justify-content:center;background:#0d1117;color:#e6edf3;font:16px/1.6 system-ui,-apple-system,\"Segoe UI\",Roboto,Helvetica,Arial,sans-serif;padding:24px}main{width:100%;max-width:640px;background:#161b22;border:1px solid #30363d;border-radius:14px;padding:32px;box-shadow:0 12px 40px rgba(0,0,0,.45)}.brand{display:inline-block;margin-bottom:10px;font-size:12px;letter-spacing:.18em;text-transform:uppercase;color:#56d4b0;font-weight:600}h1{margin:0 0 12px;font-size:1.55rem;line-height:1.25;color:#fff}p{margin:0 0 10px;color:#c9d1d9}code{display:inline-block;max-width:100%;overflow-wrap:anywhere;background:#0d1117;border:1px solid #30363d;border-radius:6px;padding:1px 6px;color:#f2cc60;font:13px/1.5 ui-monospace,SFMono-Regular,Consolas,\"Liberation Mono\",monospace}.muted{margin:18px 0 0;font-size:13px;color:#8b949e}";

fn brand_document(title: &str, body_html: &str) -> String {
    let title = html_escape(title);
    format!(
        "<!doctype html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"robots\" content=\"noindex\">\n<title>{title}</title>\n<style>{BRAND_STYLE}</style>\n</head>\n<body>\n<main>\n<div class=\"brand\">Kürüf</div>\n<h1>{title}</h1>\n{body_html}\n</main>\n</body>\n</html>\n"
    )
}

/// Página HTML de bloqueo (403) para navegaciones de documento, sin recursos externos.
pub fn blocked_page(url: &str, filter: Option<&str>) -> String {
    let mut body = format!(
        "<p>El escudo de Kürüf ha bloqueado esta página antes de conectarse al servidor.</p>\n<p>URL: <code>{}</code></p>\n",
        html_escape(url)
    );
    if let Some(filter) = filter {
        body.push_str(&format!(
            "<p>Filtro: <code>{}</code></p>\n",
            html_escape(filter)
        ));
    }
    body.push_str("<p class=\"muted\">Si crees que es un error, añade el sitio a tus sitios de confianza o desactiva el filtro correspondiente.</p>");
    brand_document("Bloqueado por Kürüf", &body)
}

/// Página HTML de error de pasarela (502) para navegaciones de documento.
pub fn gateway_error_page() -> String {
    let body = "<p>Kürüf no ha podido contactar con el sitio solicitado. Comprueba tu conexión o inténtalo de nuevo en unos instantes.</p>\n<p class=\"muted\">El proxy no pudo establecer una conexión o un intercambio TLS válido con el servidor de origen.</p>";
    brand_document("Kürüf · Sin conexión con el sitio", body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn request_type_from_sec_fetch_dest() {
        let cases = [
            ("document", RequestType::Document),
            ("iframe", RequestType::Subdocument),
            ("frame", RequestType::Subdocument),
            ("script", RequestType::Script),
            ("worker", RequestType::Script),
            ("image", RequestType::Image),
            ("style", RequestType::Stylesheet),
            ("font", RequestType::Font),
            ("video", RequestType::Media),
            ("audio", RequestType::Media),
            ("track", RequestType::Media),
            ("empty", RequestType::Xhr),
            ("embed", RequestType::Other),
            ("object", RequestType::Other),
        ];
        for (dest, expected) in cases {
            let headers = h(&[("Sec-Fetch-Dest", dest), ("Accept", "text/html")]);
            assert_eq!(
                request_type_from_headers(&headers),
                expected,
                "Sec-Fetch-Dest: {dest}"
            );
        }
        // `empty` + Upgrade websocket → Websocket.
        let ws = h(&[("sec-fetch-dest", "empty"), ("upgrade", "websocket")]);
        assert_eq!(request_type_from_headers(&ws), RequestType::Websocket);
        let ws2 = h(&[("upgrade", "WebSocket")]);
        assert_eq!(request_type_from_headers(&ws2), RequestType::Websocket);
    }

    #[test]
    fn request_type_from_accept() {
        assert_eq!(
            request_type_from_headers(&h(&[(
                "Accept",
                "text/html,application/xhtml+xml,*/*;q=0.8"
            )])),
            RequestType::Document
        );
        assert_eq!(
            request_type_from_headers(&h(&[("accept", "text/css,*/*;q=0.1")])),
            RequestType::Stylesheet
        );
        assert_eq!(
            request_type_from_headers(&h(&[("Accept", "image/avif,image/webp,*/*")])),
            RequestType::Image
        );
        assert_eq!(
            request_type_from_headers(&h(&[("Accept", "application/javascript, */*")])),
            RequestType::Script
        );
        assert_eq!(
            request_type_from_headers(&h(&[("Accept", "*/*")])),
            RequestType::Other
        );
        assert_eq!(request_type_from_headers(&[]), RequestType::Other);
        // navigate sin Accept → Document.
        assert_eq!(
            request_type_from_headers(&h(&[("Sec-Fetch-Mode", "navigate")])),
            RequestType::Document
        );
        // Dest desconocido → cae a Accept.
        assert_eq!(
            request_type_from_headers(&h(&[("Sec-Fetch-Dest", "weird"), ("Accept", "image/png")])),
            RequestType::Image
        );
    }

    #[test]
    fn document_url_uses_referer_except_for_documents() {
        let headers = h(&[("Referer", "https://news.example/article?x=1")]);
        assert_eq!(
            document_url_from_headers(&headers, RequestType::Script).as_deref(),
            Some("https://news.example/article?x=1")
        );
        assert_eq!(
            document_url_from_headers(&headers, RequestType::Document),
            None
        );
        // Referer inválido o no http(s) → None.
        assert_eq!(
            document_url_from_headers(&h(&[("Referer", "no es una url")]), RequestType::Image),
            None
        );
        assert_eq!(
            document_url_from_headers(&h(&[("Referer", "ftp://x/y")]), RequestType::Image),
            None
        );
        assert_eq!(
            document_url_from_headers(
                &h(&[("Referer", "data:text/html,hola")]),
                RequestType::Image
            ),
            None
        );
        assert_eq!(document_url_from_headers(&[], RequestType::Xhr), None);
    }

    #[test]
    fn html_content_type_detection() {
        assert!(is_html_content_type("text/html"));
        assert!(is_html_content_type("text/html; charset=utf-8"));
        assert!(is_html_content_type("  TEXT/HTML;charset=UTF-8"));
        assert!(is_html_content_type("application/xhtml+xml"));
        assert!(!is_html_content_type("text/plain"));
        assert!(!is_html_content_type("application/json"));
        assert!(!is_html_content_type("text/htmlx"));
        assert!(!is_html_content_type(""));
    }

    #[test]
    fn encoding_and_hop_by_hop_helpers() {
        assert!(is_identity_or_absent_encoding(None));
        assert!(is_identity_or_absent_encoding(Some("identity")));
        assert!(is_identity_or_absent_encoding(Some(" Identity ")));
        assert!(!is_identity_or_absent_encoding(Some("gzip")));

        let tokens = connection_tokens(&h(&[("Connection", "keep-alive, X-Custom, close")]));
        assert!(is_hop_by_hop("Connection", &tokens));
        assert!(is_hop_by_hop("keep-alive", &tokens));
        assert!(is_hop_by_hop("Proxy-Connection", &tokens));
        assert!(is_hop_by_hop("TE", &tokens));
        assert!(is_hop_by_hop("transfer-encoding", &tokens));
        assert!(is_hop_by_hop("upgrade", &tokens));
        assert!(is_hop_by_hop("trailer", &tokens));
        assert!(is_hop_by_hop("x-custom", &tokens));
        assert!(is_proxy_header("Proxy-Authorization"));
        assert!(is_proxy_header("proxy-foo"));
        assert!(!is_proxy_header("X-Proxy"));
        assert!(!is_hop_by_hop("cookie", &tokens));
        assert!(!is_hop_by_hop("accept", &tokens));
    }

    #[test]
    fn upstream_headers_are_filtered_and_augmented() {
        let verdict_headers = h(&[
            ("Host", "old.example"),
            ("Connection", "keep-alive, X-Secret-Hop"),
            ("Keep-Alive", "timeout=5"),
            ("Proxy-Connection", "keep-alive"),
            ("Proxy-Authorization", "Basic abc"),
            ("X-Secret-Hop", "1"),
            ("Accept", "text/html"),
            ("Accept-Encoding", "gzip, deflate, br"),
            ("Referer", "https://news.example/"),
            ("Sec-GPC", "1"),
            ("Content-Length", "999"),
            ("Content-Type", "text/plain"),
            ("Transfer-Encoding", "chunked"),
            ("Upgrade", "h2c"),
            ("TE", "trailers"),
            ("Trailer", "Expires"),
            ("Cookie", "a=b"),
        ]);
        let out = build_upstream_headers(&verdict_headers, "dest.example:8080");
        let get = |name: &str| header_value(&out, name).map(|s| s.to_string());
        assert_eq!(get("Host").as_deref(), Some("dest.example:8080"));
        assert_eq!(get("Accept-Encoding").as_deref(), Some("identity"));
        assert_eq!(get("Connection").as_deref(), Some("close"));
        assert_eq!(get("Accept").as_deref(), Some("text/html"));
        assert_eq!(get("Referer").as_deref(), Some("https://news.example/"));
        assert_eq!(get("Sec-GPC").as_deref(), Some("1"));
        assert_eq!(get("Content-Type").as_deref(), Some("text/plain"));
        assert_eq!(get("Cookie").as_deref(), Some("a=b"));
        for gone in [
            "Keep-Alive",
            "Proxy-Connection",
            "Proxy-Authorization",
            "X-Secret-Hop",
            "Transfer-Encoding",
            "Upgrade",
            "TE",
            "Trailer",
            "Content-Length",
        ] {
            assert_eq!(get(gone), None, "{gone} debería haberse eliminado");
        }
        // Solo una cabecera Host y un solo Accept-Encoding.
        assert_eq!(
            out.iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("host"))
                .count(),
            1
        );
        assert_eq!(
            out.iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("accept-encoding"))
                .count(),
            1
        );
        // Si el veredicto quitó el Referer, no se reañade.
        let no_ref = build_upstream_headers(&h(&[("Accept", "*/*")]), "h");
        assert_eq!(header_value(&no_ref, "Referer"), None);
    }

    #[test]
    fn client_headers_filter_and_set_csp_and_length() {
        let mut origin = HeaderMap::new();
        origin.insert(
            "content-type",
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
        origin.insert("content-length", HeaderValue::from_static("123"));
        origin.insert("content-encoding", HeaderValue::from_static("gzip"));
        origin.insert("connection", HeaderValue::from_static("keep-alive, X-Hop"));
        origin.append("x-hop", HeaderValue::from_static("drop me"));
        origin.append("set-cookie", HeaderValue::from_static("a=1"));
        origin.append("set-cookie", HeaderValue::from_static("b=2"));
        origin.append(
            "content-security-policy",
            HeaderValue::from_static("default-src 'self'"),
        );
        origin.insert("transfer-encoding", HeaderValue::from_static("chunked"));
        origin.insert("proxy-authenticate", HeaderValue::from_static("Basic"));
        origin.insert("x-keep", HeaderValue::from_static("yes"));

        let csp = vec![
            "script-src 'none'".to_string(),
            "  ".to_string(),
            "img-src *".to_string(),
        ];
        let out = build_client_headers(&origin, &csp, Some(456), false, true);

        assert_eq!(
            out.get("content-length").and_then(|v| v.to_str().ok()),
            Some("456")
        );
        assert!(out.get("content-encoding").is_none());
        assert!(out.get("connection").is_none());
        assert!(out.get("transfer-encoding").is_none());
        assert!(out.get("proxy-authenticate").is_none());
        assert!(out.get("x-hop").is_none());
        assert_eq!(out.get("x-keep").and_then(|v| v.to_str().ok()), Some("yes"));
        assert_eq!(
            out.get("content-type").and_then(|v| v.to_str().ok()),
            Some("text/html; charset=utf-8")
        );
        let csp_values: Vec<&str> = out
            .get_all("content-security-policy")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .collect();
        assert_eq!(
            csp_values,
            vec!["default-src 'self'", "script-src 'none'", "img-src *"]
        );
        let cookies: Vec<&str> = out
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .collect();
        assert_eq!(cookies, vec!["a=1", "b=2"]);

        // Passthrough: conserva Content-Length y Content-Encoding del origen.
        let pass = build_client_headers(&origin, &[], None, true, false);
        assert_eq!(
            pass.get("content-length").and_then(|v| v.to_str().ok()),
            Some("123")
        );
        assert_eq!(
            pass.get("content-encoding").and_then(|v| v.to_str().ok()),
            Some("gzip")
        );
        assert!(pass.get("transfer-encoding").is_none());
        assert_eq!(pass.get_all("content-security-policy").iter().count(), 1);
    }

    #[test]
    fn injection_positions() {
        let snippet = "<style id=\"kuruf-cosmetic\">x</style>";
        // Antes de </head> (sin distinguir mayúsculas), incluso con </body> antes.
        let html = b"<!doctype html><html><HEAD><title>t</title></head><body>hola</body></html>";
        let out = inject_html(html, snippet);
        let pos = find_ci(&out, b"kuruf-cosmetic").unwrap();
        let head_end = find_ci(&out, b"</head>").unwrap();
        assert!(pos < head_end);
        assert!(out.ends_with(b"<body>hola</body></html>"));
        // Antes de </body> si no hay </head>.
        let html = b"<html><body><p>hola</p></BODY></html>";
        let out = inject_html(html, snippet);
        let s = String::from_utf8(out).unwrap();
        assert!(s.starts_with(
            "<html><body><p>hola</p><style id=\"kuruf-cosmetic\">x</style></BODY></html>"
        ));
        // Al principio si no hay ni </head> ni </body>.
        let out = inject_html(b"<div>fragmento</div>", snippet);
        let s = String::from_utf8(out).unwrap();
        assert!(s.starts_with("<style id=\"kuruf-cosmetic\">x</style><div>fragmento</div>"));
        // Solo el primer </head>.
        let out = inject_html(b"<head></head><head></head>", "X");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "<head>X</head><head></head>"
        );
        // Vacío → solo snippet.
        assert_eq!(inject_html(b"", "X"), b"X");
    }

    #[test]
    fn snippet_building_and_script_and_style_escaping() {
        assert_eq!(build_injection_snippet(None, None), None);
        assert_eq!(build_injection_snippet(Some(""), None), None);

        let css = ".ad{display:none}/* </STYLE><script>alert(1)</script> */";
        let js = "var x = '</ScRiPt><img src=x>';\n";
        let snippet = build_injection_snippet(Some(css), Some(js)).unwrap();
        assert!(snippet.starts_with("<style id=\"kuruf-cosmetic\">\n"));
        assert!(snippet.contains("<script id=\"kuruf-shield\" data-kuruf=\"page\">\n"));
        // Ningún cierre real de etiqueta dentro del contenido inyectado.
        let style_content = snippet
            .split("<style id=\"kuruf-cosmetic\">\n")
            .nth(1)
            .unwrap()
            .split("\n</style>")
            .next()
            .unwrap();
        assert!(!style_content.to_ascii_lowercase().contains("</style"));
        assert!(style_content.contains("<\\/STYLE>"));
        let script_content = snippet
            .split("<script id=\"kuruf-shield\" data-kuruf=\"page\">\n")
            .nth(1)
            .unwrap()
            .split("\n</script>")
            .next()
            .unwrap();
        assert!(!script_content.to_ascii_lowercase().contains("</script"));
        assert!(script_content.contains("<\\/ScRiPt>"));
        // El resto del JS/CSS no se toca.
        assert!(!script_content.contains("alert"));
        assert!(script_content.contains("<img src=x>"));

        // Solo CSS o solo JS.
        let only_css = build_injection_snippet(Some("a{}"), None).unwrap();
        assert!(only_css.contains("kuruf-cosmetic") && !only_css.contains("kuruf-shield"));
        let only_js = build_injection_snippet(None, Some("x()")).unwrap();
        assert!(!only_js.contains("kuruf-cosmetic") && only_js.contains("kuruf-shield"));
        // Múltiples apariciones y mayúsculas mezcladas.
        assert_eq!(
            escape_script_close("</script></SCRIPT >x</script"),
            "<\\/script><\\/SCRIPT >x<\\/script"
        );
        assert_eq!(escape_style_close("a</style>b"), "a<\\/style>b");
        // Texto normal intacto (incluidos UTF-8 y otros cierres).
        assert_eq!(
            escape_script_close("const s = '</div> ñ';"),
            "const s = '</div> ñ';"
        );
    }

    #[test]
    fn authority_parsing_and_url_building() {
        assert_eq!(
            parse_authority("example.com:8443", 443),
            Some(("example.com".to_string(), 8443))
        );
        assert_eq!(
            parse_authority("Example.COM.", 443),
            Some(("example.com".to_string(), 443))
        );
        assert_eq!(
            parse_authority("[::1]:8443", 443),
            Some(("::1".to_string(), 8443))
        );
        assert_eq!(
            parse_authority("[2001:DB8::1]", 443),
            Some(("2001:db8::1".to_string(), 443))
        );
        assert_eq!(
            parse_authority("127.0.0.1:8080", 80),
            Some(("127.0.0.1".to_string(), 8080))
        );
        for bad in [
            "",
            ":443",
            "example.com:",
            "example.com:0",
            "example.com:65536",
            "example.com:abc",
            "::1",
            "exa mple.com",
            "a/b:80",
            "[::1",
            "[zz::1]:443",
            ".example.com",
            "a..b",
        ] {
            assert_eq!(parse_authority(bad, 443), None, "debería rechazar {bad:?}");
        }

        assert_eq!(host_header_for("example.com", 80, "http"), "example.com");
        assert_eq!(
            host_header_for("example.com", 8080, "http"),
            "example.com:8080"
        );
        assert_eq!(host_header_for("example.com", 443, "https"), "example.com");
        assert_eq!(
            host_header_for("example.com", 8443, "https"),
            "example.com:8443"
        );
        assert_eq!(host_header_for("::1", 8080, "http"), "[::1]:8080");
        assert_eq!(host_header_for("[::1]", 443, "https"), "[::1]");

        assert_eq!(
            tunnel_url("https", "example.com", 443, "/a?b=1"),
            "https://example.com/a?b=1"
        );
        assert_eq!(
            tunnel_url("https", "example.com", 8443, "/a"),
            "https://example.com:8443/a"
        );
        assert_eq!(tunnel_url("https", "::1", 8443, ""), "https://[::1]:8443/");
        assert_eq!(
            tunnel_url("https", "localhost", 443, "x"),
            "https://localhost/x"
        );
        assert!(is_websocket_upgrade(&h(&[("Upgrade", "websocket")])));
        assert!(is_websocket_upgrade(&h(&[("upgrade", "h2c, WebSocket")])));
        assert!(!is_websocket_upgrade(&h(&[("Upgrade", "h2c")])));
        assert!(!is_websocket_upgrade(&[]));
    }

    #[test]
    fn brand_pages_escape_and_avoid_external_resources() {
        let page = blocked_page(
            "http://evil.test/<script>alert(1)</script>?a=1&b=\"2\"",
            Some("||evil.test^$<img src=x onerror=alert(1)>"),
        );
        assert!(page.contains("Kürüf"));
        assert!(page.contains("Bloqueado por Kürüf"));
        assert!(!page.contains("<script>alert(1)</script>"));
        assert!(!page.contains("<img src=x"));
        assert!(page.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(page.contains("&lt;img src=x onerror=alert(1)&gt;"));
        assert!(page.contains("http://evil.test/"));
        assert!(!page.to_ascii_lowercase().contains("src=\"http"));
        assert!(!page.to_ascii_lowercase().contains("href=\"http"));
        assert!(!page.contains("<link"));
        // Sin filtro no aparece la línea de filtro.
        let page2 = blocked_page("http://x.test/", None);
        assert!(!page2.contains("Filtro:"));
        assert!(page2.contains("Kürüf"));

        let err = gateway_error_page();
        assert!(err.contains("Kürüf"));
        assert!(!err.contains("<script"));
        assert_eq!(
            html_escape("<a href=\"x\">'&'</a>"),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;"
        );
    }
}
