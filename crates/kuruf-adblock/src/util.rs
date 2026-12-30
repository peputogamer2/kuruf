// SPDX-License-Identifier: GPL-3.0-or-later
//! Utilidades internas: hosts, dominios registrables (PSL), listas de dominios.

use std::net::IpAddr;
use url::Url;

/// Normaliza un host: minúsculas, sin espacios y sin punto final.
pub(crate) fn normalize_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

/// Extrae el host (minúsculas, sin puerto) de una URL.
///
/// Usa `url::Url`; si la URL no es absoluta o es inválida, intenta una
/// extracción manual tolerante (sin esquema, `//host/...` o `host/path`).
/// Devuelve `None` si no se puede determinar un host.
pub(crate) fn host_of(url: &str) -> Option<String> {
    if let Ok(parsed) = Url::parse(url) {
        return parsed
            .host_str()
            .map(normalize_host)
            .filter(|h| !h.is_empty());
    }
    let s = url.trim();
    if s.is_empty() {
        return None;
    }
    let rest = if let Some(i) = s.find("://") {
        &s[i + 3..]
    } else if let Some(r) = s.strip_prefix("//") {
        r
    } else {
        // Sin esquema: si hay ':' antes que '/', '?' o '#', no parece un host.
        let end = s.find(['/', '?', '#']).unwrap_or(s.len());
        if s[..end].contains(':') {
            return None;
        }
        s
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let mut host = &rest[..end];
    if let Some(at) = host.rfind('@') {
        host = &host[at + 1..];
    }
    if !host.starts_with('[') {
        if let Some(colon) = host.rfind(':') {
            host = &host[..colon];
        }
    }
    let h = normalize_host(host);
    if h.is_empty() {
        None
    } else {
        Some(h)
    }
}

/// Dominio registrable (eTLD+1) de un host, usando la Public Suffix List.
///
/// Para IPs devuelve la IP sin corchetes; para `localhost` o hosts sin sufijo
/// conocido aplica un fallback por etiquetas (últimas dos, o el host entero si
/// tiene dos o menos).
pub(crate) fn registrable_domain(host: &str) -> String {
    let h = normalize_host(host);
    let bare = h
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .unwrap_or(&h);
    if bare.parse::<IpAddr>().is_ok() {
        return bare.to_string();
    }
    if let Some(domain) = psl::domain_str(&h) {
        let d = domain.trim_end_matches('.');
        if !d.is_empty() {
            return d.to_ascii_lowercase();
        }
    }
    let labels: Vec<&str> = h.split('.').filter(|l| !l.is_empty()).collect();
    match labels.len() {
        0 => String::new(),
        1 | 2 => labels.join("."),
        n => labels[n - 2..].join("."),
    }
}

/// `true` si `host` es igual a `domain` o un subdominio suyo.
/// Ambos deben venir normalizados en minúsculas (los dominios de filtros se
/// normalizan al parsearlos; los hosts se normalizan antes de consultar).
pub(crate) fn host_matches(host: &str, domain: &str) -> bool {
    if domain.is_empty() || host.is_empty() {
        return false;
    }
    if host == domain {
        return true;
    }
    host.len() > domain.len()
        && host.ends_with(domain)
        && host.as_bytes()[host.len() - domain.len() - 1] == b'.'
}

/// Lista de dominios de un filtro (`$domain=` o dominios cosméticos).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DomainList {
    pub positives: Vec<String>,
    pub negatives: Vec<String>,
    /// Un positivo `*` (cualquier dominio) estaba presente.
    pub wildcard: bool,
}

impl DomainList {
    /// `true` si hay algún positivo (incluido `*`).
    pub fn has_positive(&self) -> bool {
        self.wildcard || !self.positives.is_empty()
    }

    /// `true` si no hay ningún dominio (ni positivo ni negativo).
    pub fn is_empty(&self) -> bool {
        !self.has_positive() && self.negatives.is_empty()
    }

    /// Evalúa la lista contra un host de documento/página:
    /// - si algún negativo coincide → `false`;
    /// - si hay positivos (o `*`) → exige que alguno coincida;
    /// - si solo hay negativos (o nada) → `true` (todos menos los negativos).
    pub fn allows(&self, host: &str) -> bool {
        if self.negatives.iter().any(|d| host_matches(host, d)) {
            return false;
        }
        if self.has_positive() {
            self.wildcard || self.positives.iter().any(|d| host_matches(host, d))
        } else {
            true
        }
    }
}

fn normalize_domain_entry(entry: &str) -> String {
    let e = entry.trim().to_ascii_lowercase();
    let e = e.trim_start_matches('.').trim_end_matches('.');
    e.to_string()
}

/// Parsea una lista de dominios separada por `sep` (`|` en red, `,` en cosmética).
/// Las entradas con prefijo `~` son exclusiones; `*` es comodín positivo.
pub(crate) fn parse_domain_list(spec: &str, sep: char) -> DomainList {
    let mut list = DomainList::default();
    for raw in spec.split(sep) {
        let entry = raw.trim();
        if entry.is_empty() {
            continue;
        }
        if let Some(rest) = entry.strip_prefix('~') {
            let neg = normalize_domain_entry(rest);
            if !neg.is_empty() && !list.negatives.contains(&neg) {
                list.negatives.push(neg);
            }
        } else if entry == "*" {
            list.wildcard = true;
        } else {
            let pos = normalize_domain_entry(entry);
            if !pos.is_empty() && !list.positives.contains(&pos) {
                list.positives.push(pos);
            }
        }
    }
    list
}

/// Parsea la lista de `$denyallow=` (solo dominios positivos, separados por `|`).
/// Devuelve `None` si alguna entrada es inválida (p. ej. `~dominio`).
pub(crate) fn parse_denyallow(spec: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for raw in spec.split('|') {
        let entry = raw.trim();
        if entry.is_empty() {
            continue;
        }
        if entry.starts_with('~') || entry.contains('*') {
            return None;
        }
        let d = normalize_domain_entry(entry);
        if !d.is_empty() && !out.contains(&d) {
            out.push(d);
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// `true` si `host` coincide con alguno de los dominios de `denyallow`.
pub(crate) fn denyallow_blocks(host: &str, denyallow: &[String]) -> bool {
    denyallow.iter().any(|d| host_matches(host, d))
}
