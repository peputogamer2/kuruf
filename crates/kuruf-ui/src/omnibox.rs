// SPDX-License-Identifier: GPL-3.0-or-later
//! Lógica pura de la omnibox: normalización de direcciones, búsqueda en DuckDuckGo,
//! extracción de hosts y títulos de pestaña.
//!
//! Reglas de [`normalize_input`]:
//!
//! - Se recortan los espacios exteriores; si no queda nada, devuelve `None`.
//! - Si hay espacios interiores, el texto es una búsqueda.
//! - Si empieza por un esquema (`https://…`, `http://…` u otro `esquema://…`), se
//!   conserva como URL (las `http(s)` se normalizan con `url::Url`).
//! - Si no tiene esquema y parece un dominio (tiene al menos un punto y un TLD
//!   alfabético de dos o más letras), se antepone `https://` y se normaliza.
//! - En cualquier otro caso se busca en **DuckDuckGo** (`https://duckduckgo.com/?q=…`).
//!   Nunca se usa Google.

use url::Url;

/// Base de la URL de búsqueda de DuckDuckGo (nunca Google).
pub const SEARCH_URL_BASE: &str = "https://duckduckgo.com/?q=";

/// Nombre del motor de búsqueda usado por la omnibox.
pub const SEARCH_ENGINE_NAME: &str = "DuckDuckGo";

/// Construye la URL de búsqueda en DuckDuckGo para `query`.
///
/// Los espacios se codifican como `+` y el resto según
/// `application/x-www-form-urlencoded` (igual que un formulario HTML).
pub fn search_url(query: &str) -> String {
    // Se colapsan los espacios interiores (`split_whitespace` + `join(" ")`) para que
    // «hola   mundo» busque igual que «hola mundo».
    let collapsed = query.split_whitespace().collect::<Vec<_>>().join(" ");
    let encoded: String = url::form_urlencoded::byte_serialize(collapsed.as_bytes()).collect();
    format!("{SEARCH_URL_BASE}{encoded}")
}

/// `true` si `s` empieza por un esquema válido seguido de `://`.
fn has_scheme(s: &str) -> bool {
    let Some(pos) = s.find("://") else {
        return false;
    };
    if pos == 0 || pos + 3 >= s.len() {
        return false;
    }
    let mut chars = s[..pos].chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// `true` si el texto (ya recortado, sin espacios) parece un dominio desnudo.
///
/// Acepta `ejemplo.com`, `sub.ejemplo.com/ruta?x=1`, `ejemplo.com:8080`,
/// `ñandú.cl` o `xn-- ejemplo` (punycode), pero rechaza cosas como `3.14`, `foo.`,
/// `.foo`, `a b.com` o `usuario@ejemplo.com`.
pub fn is_domain_like(text: &str) -> bool {
    if text.is_empty() || text.chars().any(|c| c.is_whitespace()) {
        return false;
    }
    if text.starts_with('.') || text.starts_with('-') || text.starts_with(':') {
        return false;
    }
    let host_port = text.split(['/', '?', '#']).next().unwrap_or(text);
    if host_port.is_empty() {
        return false;
    }
    let host = if host_port.starts_with('[') {
        // IPv6 literal: no es un dominio con punto; que lo decida el parser.
        return false;
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let tld = labels[labels.len() - 1];
    let tld_ok = tld.starts_with("xn--")
        || (tld.chars().count() >= 2 && tld.chars().all(|c| c.is_alphabetic()));
    let labels_ok = labels.iter().all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    });
    tld_ok && labels_ok
}

/// Convierte el texto de la omnibox en la URL final a abrir, o `None` si está vacío.
///
/// Ver la documentación del módulo para las reglas exactas.
pub fn normalize_input(input: &str) -> Option<String> {
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    // Cualquier espacio interior hace que el texto sea una búsqueda.
    if text.chars().any(|c| c.is_whitespace()) {
        return Some(search_url(text));
    }
    if has_scheme(text) {
        let lower = text.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            if let Ok(parsed) = Url::parse(text) {
                if parsed.host_str().is_some() {
                    return Some(parsed.to_string());
                }
            }
            return Some(search_url(text));
        }
        // Otros esquemas (ftp://, ssh://, …) se conservan tal cual.
        return Some(text.to_string());
    }
    if is_domain_like(text) {
        if let Ok(parsed) = Url::parse(&format!("https://{text}")) {
            if parsed.host_str().is_some() {
                return Some(parsed.to_string());
            }
        }
    }
    Some(search_url(text))
}

/// Extrae el host en minúsculas de una URL absoluta (`None` si no se puede analizar).
pub fn host_of(url: &str) -> Option<String> {
    Url::parse(url.trim())
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
}

/// `true` si la URL usa `http://` o `https://`.
pub fn is_http_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// `true` si la URL usa `https://`.
pub fn is_https_url(url: &str) -> bool {
    url.trim().to_ascii_lowercase().starts_with("https://")
}

/// Normaliza una entrada de sitio de confianza: acepta host, URL, `*.host`, puerto,
/// barras finales, etc. Devuelve el host en minúsculas, o `None` si queda vacío o
/// contiene caracteres inesperados.
///
/// Un `*` aislado se conserva (equivale a «todos los sitios» en `Shield`).
pub fn normalize_site_entry(raw: &str) -> Option<String> {
    let mut s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if s == "*" {
        return Some(s);
    }
    if let Some(pos) = s.find("://") {
        s = s[pos + 3..].to_string();
    }
    if let Some(pos) = s.find(['/', '?', '#']) {
        s.truncate(pos);
    }
    if let Some(pos) = s.rfind('@') {
        s = s[pos + 1..].to_string();
    }
    if !s.starts_with('[') {
        if let Some(pos) = s.find(':') {
            s.truncate(pos);
        }
    }
    while let Some(rest) = s.strip_prefix("*.") {
        s = rest.to_string();
    }
    while let Some(rest) = s.strip_prefix('.') {
        s = rest.to_string();
    }
    while s.ends_with('.') {
        s.pop();
    }
    if s.is_empty() {
        return None;
    }
    let valid = s
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '[' | ']'));
    if valid {
        Some(s)
    } else {
        None
    }
}

/// `true` si `host` coincide con la entrada `site` de una lista de sitios de confianza
/// (igual o subdominio). Un `*` coincide con cualquier host.
pub fn host_matches_site(host: &str, site: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let Some(site) = normalize_site_entry(site) else {
        return false;
    };
    if site == "*" {
        return !host.is_empty();
    }
    if host.is_empty() {
        return false;
    }
    if host == site {
        return true;
    }
    host.len() > site.len()
        && host.ends_with(&site)
        && host.as_bytes()[host.len() - site.len() - 1] == b'.'
}

/// `true` si `host` está cubierto por alguna entrada de `sites`.
pub fn host_in_sites(host: &str, sites: &[String]) -> bool {
    sites.iter().any(|site| host_matches_site(host, site))
}

/// Recorta una cadena a `max_chars` caracteres añadiendo `…` si hizo falta.
pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut out: String = text.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

/// Título legible para una URL en modo vista previa (sin red).
///
/// - Búsquedas de DuckDuckGo → `Búsqueda: <consulta>`.
/// - Resto de URL con host → `host` (sin `www.`) y, si hay ruta distinta de `/`,
///   `host/ruta`.
/// - Si la URL no se puede analizar → el propio texto.
pub fn title_for_url(url: &str) -> String {
    let Ok(parsed) = Url::parse(url) else {
        return url.to_string();
    };
    let Some(host) = parsed.host_str() else {
        return url.to_string();
    };
    let host = host.to_ascii_lowercase();
    if host == "duckduckgo.com" || host.ends_with(".duckduckgo.com") {
        if let Some((_, query)) = parsed.query_pairs().find(|(key, _)| key == "q") {
            let query = query.trim();
            if !query.is_empty() {
                return format!("Búsqueda: {}", truncate_chars(query, 48));
            }
        }
    }
    let display_host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    let path = parsed.path().trim_end_matches('/');
    if path.is_empty() {
        display_host
    } else {
        format!("{display_host}{path}")
    }
}

/// Etiqueta corta de una URL para tablas y listas: `host/ruta` o la URL original.
pub fn short_url_label(url: &str) -> String {
    let Ok(parsed) = Url::parse(url) else {
        return url.to_string();
    };
    match parsed.host_str() {
        Some(host) => {
            let host = host.to_ascii_lowercase();
            let mut out = host.strip_prefix("www.").unwrap_or(&host).to_string();
            out.push_str(parsed.path().trim_end_matches('/'));
            if let Some(query) = parsed.query() {
                out.push('?');
                out.push_str(query);
            }
            out
        }
        None => url.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_domain_gets_https_and_trailing_slash() {
        assert_eq!(
            normalize_input("example.com").as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(
            normalize_input("  example.com  ").as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(
            normalize_input("example.com/ruta?x=1#frag").as_deref(),
            Some("https://example.com/ruta?x=1#frag")
        );
        assert_eq!(
            normalize_input("sub.example.org:8443/x").as_deref(),
            Some("https://sub.example.org:8443/x")
        );
        let idn = normalize_input("ñandú.cl").unwrap();
        assert!(
            idn.starts_with("https://xn--") && idn.ends_with(".cl/"),
            "{idn}"
        );
    }

    #[test]
    fn url_with_scheme_is_kept() {
        assert_eq!(
            normalize_input("https://a.test/x").as_deref(),
            Some("https://a.test/x")
        );
        assert_eq!(
            normalize_input("  https://a.test/x  ").as_deref(),
            Some("https://a.test/x")
        );
        assert_eq!(
            normalize_input("http://a.test/").as_deref(),
            Some("http://a.test/")
        );
        assert_eq!(
            normalize_input("ftp://files.test/a.bin").as_deref(),
            Some("ftp://files.test/a.bin")
        );
    }

    #[test]
    fn plain_text_searches_duckduckgo() {
        assert_eq!(
            normalize_input("hola mundo").as_deref(),
            Some("https://duckduckgo.com/?q=hola+mundo")
        );
        assert_eq!(
            normalize_input("  privacidad   en   internet ").as_deref(),
            Some("https://duckduckgo.com/?q=privacidad+en+internet")
        );
        let url = normalize_input("qué es kürüf").unwrap();
        assert!(url.starts_with(SEARCH_URL_BASE));
        assert!(!url.contains("google"));
        assert_eq!(normalize_input("palabra"), Some(search_url("palabra")));
        // Sin punto → búsqueda.
        assert_eq!(normalize_input("localhost"), Some(search_url("localhost")));
        // Números con punto → no es dominio.
        assert_eq!(normalize_input("3.14"), Some(search_url("3.14")));
        assert_eq!(
            normalize_input("usuario@ejemplo.com"),
            Some(search_url("usuario@ejemplo.com"))
        );
    }

    #[test]
    fn empty_input_does_nothing() {
        assert_eq!(normalize_input(""), None);
        assert_eq!(normalize_input("   \t "), None);
    }

    #[test]
    fn search_encoding_uses_plus_and_percent() {
        assert_eq!(search_url("a b"), "https://duckduckgo.com/?q=a+b");
        assert_eq!(search_url("a&b=c"), "https://duckduckgo.com/?q=a%26b%3Dc");
        assert_eq!(
            search_url("kürüf"),
            "https://duckduckgo.com/?q=k%C3%BCr%C3%BCf"
        );
    }

    #[test]
    fn hosts_and_sites() {
        assert_eq!(
            host_of("https://Sub.Example.COM:8443/x").as_deref(),
            Some("sub.example.com")
        );
        assert_eq!(host_of("no-es-url"), None);
        assert!(host_matches_site("a.example.com", "example.com"));
        assert!(host_matches_site("example.com", "https://example.com/x"));
        assert!(host_matches_site("example.com", "*.example.com"));
        assert!(!host_matches_site("notexample.com", "example.com"));
        assert!(!host_matches_site("example.com", ""));
        assert!(host_matches_site("cualquiera.test", "*"));
        assert_eq!(
            normalize_site_entry("  https://Ejemplo.COM:8080/ruta "),
            Some("ejemplo.com".into())
        );
        assert_eq!(
            normalize_site_entry("*.example.com"),
            Some("example.com".into())
        );
        assert_eq!(normalize_site_entry(" "), None);
        assert_eq!(normalize_site_entry("mal sitio"), None);
    }

    #[test]
    fn titles() {
        assert_eq!(title_for_url("https://example.com/"), "example.com");
        assert_eq!(title_for_url("https://www.example.com/"), "example.com");
        assert_eq!(title_for_url("https://a.test/x"), "a.test/x");
        assert_eq!(
            title_for_url("https://duckduckgo.com/?q=hola+mundo&ia=web"),
            "Búsqueda: hola mundo"
        );
        assert_eq!(title_for_url("no-es-url"), "no-es-url");
        assert_eq!(
            short_url_label("https://www.example.com/a/b/"),
            "example.com/a/b"
        );
        assert_eq!(truncate_chars("abcdefgh", 5), "abcd…");
        assert_eq!(truncate_chars("abc", 5), "abc");
    }
}
