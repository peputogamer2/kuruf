// SPDX-License-Identifier: GPL-3.0-or-later
//! Parser de filtros de red (sintaxis Adblock/uBlock Origin) y modelo interno.

use crate::pattern::{extract_grams, Pattern, WildcardPattern};
use crate::removeparam::regex_is_valid;
use crate::util::{parse_denyallow, parse_domain_list, DomainList};
use crate::RequestType;
use regex::RegexBuilder;
use std::sync::Arc;

pub(crate) const TY_DOCUMENT: u32 = 1 << 0;
pub(crate) const TY_SUBDOCUMENT: u32 = 1 << 1;
pub(crate) const TY_STYLESHEET: u32 = 1 << 2;
pub(crate) const TY_SCRIPT: u32 = 1 << 3;
pub(crate) const TY_IMAGE: u32 = 1 << 4;
pub(crate) const TY_FONT: u32 = 1 << 5;
pub(crate) const TY_MEDIA: u32 = 1 << 6;
pub(crate) const TY_XHR: u32 = 1 << 7;
pub(crate) const TY_WEBSOCKET: u32 = 1 << 8;
pub(crate) const TY_PING: u32 = 1 << 9;
pub(crate) const TY_OTHER: u32 = 1 << 10;
pub(crate) const ALL_TYPES: u32 = (1 << 11) - 1;

/// Bit de máscara de tipos correspondiente a un [`RequestType`].
pub(crate) fn type_bit(t: RequestType) -> u32 {
    match t {
        RequestType::Document => TY_DOCUMENT,
        RequestType::Subdocument => TY_SUBDOCUMENT,
        RequestType::Stylesheet => TY_STYLESHEET,
        RequestType::Script => TY_SCRIPT,
        RequestType::Image => TY_IMAGE,
        RequestType::Font => TY_FONT,
        RequestType::Media => TY_MEDIA,
        RequestType::Xhr => TY_XHR,
        RequestType::Websocket => TY_WEBSOCKET,
        RequestType::Ping => TY_PING,
        RequestType::Other => TY_OTHER,
    }
}

/// Restricción de primera/tercera parte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Party {
    Any,
    First,
    Third,
}

/// Especificación de `$removeparam` tal como se parseó del filtro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemoveParamSpec {
    pub pattern: Option<String>,
    pub is_regex: bool,
}

/// Filtro de red ya compilado.
#[derive(Clone, Debug)]
pub(crate) struct NetworkFilter {
    pub list_id: Arc<str>,
    pub order: u32,
    pub text: String,
    pub exception: bool,
    pub important: bool,
    pub match_case: bool,
    pub pattern: Pattern,
    pub type_mask: u32,
    pub party: Party,
    pub domains: Option<DomainList>,
    pub denyallow: Vec<String>,
    /// Token de `$redirect=` (o `noop.txt` para `$empty`).
    pub redirect: Option<String>,
    /// Token de `$redirect-rule=`.
    pub redirect_rule: Option<String>,
    /// Valor de `$csp=`. `Some("")` solo en excepciones: elimina todos los CSP.
    pub csp: Option<String>,
    /// `$removeparam[=valor]`.
    pub removeparam: Option<RemoveParamSpec>,
    pub generichide: bool,
    pub specifichide: bool,
    pub elemhide: bool,
    pub genericblock: bool,
    /// `$document` en una excepción: sitio de confianza.
    pub document: bool,
    /// Excepción normal `@@` que anula bloqueos.
    pub normal_allow: bool,
    /// Filtro no-excepción que bloquea (normal o `$redirect`).
    pub blocking: bool,
    /// Filtro `$redirect-rule` sin `$redirect`: no bloquea por sí mismo.
    pub redirect_rule_only: bool,
    /// Excepción de página (`$document`, `$elemhide`, `$generichide`,
    /// `$specifichide`, `$genericblock`).
    pub page_special: bool,
    /// Filtro de bloqueo genérico (sin `$domain=`), afectado por `$genericblock`.
    pub is_generic_block: bool,
    pub badfilter: bool,
    pub badfilter_key: String,
    /// 4-gramas (en minúsculas) de las secuencias literales del patrón.
    pub grams: Vec<u32>,
}

impl NetworkFilter {
    /// Comprueba el filtro contra una petición ya contextualizada.
    ///
    /// `doc_host` es el host del documento origen (`$domain=` exige que exista).
    /// `third_party` ya viene calculado con el dominio registrable.
    pub(crate) fn matches_request(
        &self,
        url: &str,
        req_host: Option<&str>,
        doc_host: Option<&str>,
        request_type: RequestType,
        third_party: bool,
    ) -> bool {
        if (self.type_mask & type_bit(request_type)) == 0 {
            return false;
        }
        match self.party {
            Party::Any => {}
            Party::Third => {
                if !third_party {
                    return false;
                }
            }
            Party::First => {
                if third_party {
                    return false;
                }
            }
        }
        if let Some(domains) = &self.domains {
            match doc_host {
                Some(host) if domains.allows(host) => {}
                _ => return false,
            }
        }
        if !self.denyallow.is_empty() {
            if let Some(host) = req_host {
                if crate::util::denyallow_blocks(host, &self.denyallow) {
                    return false;
                }
            }
        }
        self.pattern.is_match(url, self.match_case)
    }
}

/// Motivo de rechazo de una línea de filtro de red.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NetReject {
    /// Opción desconocida o no soportada.
    Unsupported,
    /// Filtro malformado (patrón vacío, `$domain=` vacío, ...).
    BadFilter,
    /// Error de compilación (regex inválida, ...).
    Error,
}

fn find_closing_slash(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 1usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'/' => return Some(i),
            _ => i += 1,
        }
    }
    None
}

/// Trocea la lista de opciones por comas, sin partir las comas que están
/// dentro de un valor regex (`opcion=/a,b/`).
fn split_options_tokens(options: &str) -> Vec<&str> {
    let b = options.as_bytes();
    let mut out: Vec<&str> = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b',' {
            out.push(&options[start..i]);
            start = i + 1;
            i += 1;
            continue;
        }
        if b[i] == b'/' {
            // ¿Es el inicio del valor de una opción (justo tras '=' y espacios)?
            let mut j = i;
            while j > start && (b[j - 1] == b' ' || b[j - 1] == b'\t') {
                j -= 1;
            }
            if j > start && b[j - 1] == b'=' {
                let mut k = i + 1;
                while k < b.len() {
                    if b[k] == b'\\' {
                        k += 2;
                        continue;
                    }
                    if b[k] == b'/' {
                        k += 1;
                        break;
                    }
                    k += 1;
                }
                i = k.min(b.len());
                continue;
            }
        }
        i += 1;
    }
    out.push(&options[start..]);
    out
}

/// `true` si `tail` parece una lista de opciones (cada token no vacío empieza
/// por un nombre de opción válido `[A-Za-z][A-Za-z0-9_-]*`).
fn looks_like_options(tail: &str) -> bool {
    for raw in split_options_tokens(tail) {
        let tok = raw.trim();
        if tok.is_empty() {
            continue;
        }
        let name = tok.split('=').next().unwrap_or("").trim();
        let mut chars = name.chars();
        match chars.next() {
            Some(c) if c.is_ascii_alphabetic() => {}
            _ => return false,
        }
        if !chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return false;
        }
    }
    true
}

/// Separa patrón y opciones.
///
/// Por contrato las opciones empiezan tras el último `$`; no obstante, si ese
/// `$` está dentro de un valor (p. ej. una regex `$removeparam=/utm_$/`), se
/// retrocede al `$` anterior cuyo sufijo sí parece una lista de opciones. Si
/// ninguno parece una lista de opciones se aplica la regla literal del último `$`.
fn split_pattern_options(s: &str) -> (&str, &str) {
    let positions: Vec<usize> = s
        .as_bytes()
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'$')
        .map(|(i, _)| i)
        .collect();
    if positions.is_empty() {
        return (s, "");
    }
    for &p in positions.iter().rev() {
        let tail = &s[p + 1..];
        if tail.is_empty() || looks_like_options(tail) {
            return (&s[..p], tail);
        }
    }
    let last = *positions.last().unwrap_or(&0);
    (&s[..last], &s[last + 1..])
}

/// Parsea una línea de filtro de red (sin `\r`, ya recortada, sin marcadores
/// cosméticos). `@@`, patrón y opciones se interpretan según el contrato.
pub(crate) fn parse_network_filter(
    line: &str,
    list_id: &str,
    order: u32,
) -> Result<NetworkFilter, NetReject> {
    let trimmed = line.trim();
    let (exception, rest0) = match trimmed.strip_prefix("@@") {
        Some(rest) => (true, rest),
        None => (false, trimmed),
    };
    if rest0.is_empty() {
        return Err(NetReject::BadFilter);
    }

    // Separar patrón y opciones (con tratamiento especial de /regex/).
    let mut regex_src: Option<String> = None;
    let (pattern_part, options_part): (String, String) = if rest0.starts_with('/') {
        if let Some(close) = find_closing_slash(rest0) {
            let after = &rest0[close + 1..];
            if after.is_empty() {
                regex_src = Some(rest0[1..close].to_string());
                (rest0.to_string(), String::new())
            } else if let Some(opts) = after.strip_prefix('$') {
                regex_src = Some(rest0[1..close].to_string());
                (rest0[..=close].to_string(), opts.to_string())
            } else {
                let (p, o) = split_pattern_options(rest0);
                (p.to_string(), o.to_string())
            }
        } else {
            let (p, o) = split_pattern_options(rest0);
            (p.to_string(), o.to_string())
        }
    } else {
        let (p, o) = split_pattern_options(rest0);
        (p.to_string(), o.to_string())
    };

    if pattern_part.trim().is_empty() {
        return Err(NetReject::BadFilter);
    }

    // Estado de opciones.
    let mut type_mask: u32 = 0;
    let mut has_type_opt = false;
    let mut party = Party::Any;
    let mut important = false;
    let mut match_case = false;
    let mut badfilter = false;
    let mut domains: Option<DomainList> = None;
    let mut denyallow: Vec<String> = Vec::new();
    let mut redirect: Option<String> = None;
    let mut redirect_rule: Option<String> = None;
    let mut csp: Option<String> = None;
    let mut removeparam: Option<RemoveParamSpec> = None;
    let mut generichide = false;
    let mut specifichide = false;
    let mut elemhide = false;
    let mut genericblock = false;
    let mut document_flag = false;

    for raw_opt in split_options_tokens(&options_part) {
        let tok = raw_opt.trim();
        if tok.is_empty() {
            continue;
        }
        let (name_raw, value_raw) = match tok.find('=') {
            Some(i) => (&tok[..i], Some(&tok[i + 1..])),
            None => (tok, None),
        };
        let name = name_raw.trim().to_ascii_lowercase();
        let value = value_raw.map(|v| v.trim());
        let no_value = |v: Option<&str>| -> Result<(), NetReject> {
            if v.is_some() {
                Err(NetReject::Unsupported)
            } else {
                Ok(())
            }
        };
        match name.as_str() {
            // --- Tipos de petición ---
            "script" => {
                no_value(value)?;
                type_mask |= TY_SCRIPT;
                has_type_opt = true;
            }
            "image" => {
                no_value(value)?;
                type_mask |= TY_IMAGE;
                has_type_opt = true;
            }
            "stylesheet" | "css" => {
                no_value(value)?;
                type_mask |= TY_STYLESHEET;
                has_type_opt = true;
            }
            "object" => {
                no_value(value)?;
                type_mask |= TY_OTHER;
                has_type_opt = true;
            }
            "xmlhttprequest" | "xhr" => {
                no_value(value)?;
                type_mask |= TY_XHR;
                has_type_opt = true;
            }
            "subdocument" | "frame" => {
                no_value(value)?;
                type_mask |= TY_SUBDOCUMENT;
                has_type_opt = true;
            }
            "document" | "doc" => {
                no_value(value)?;
                type_mask |= TY_DOCUMENT;
                has_type_opt = true;
                if exception {
                    document_flag = true;
                }
            }
            "media" => {
                no_value(value)?;
                type_mask |= TY_MEDIA;
                has_type_opt = true;
            }
            "font" => {
                no_value(value)?;
                type_mask |= TY_FONT;
                has_type_opt = true;
            }
            "websocket" => {
                no_value(value)?;
                type_mask |= TY_WEBSOCKET;
                has_type_opt = true;
            }
            "ping" | "beacon" => {
                no_value(value)?;
                type_mask |= TY_PING;
                has_type_opt = true;
            }
            "other" => {
                no_value(value)?;
                type_mask |= TY_OTHER;
                has_type_opt = true;
            }
            "all" => {
                no_value(value)?;
                type_mask = ALL_TYPES;
                has_type_opt = true;
            }
            // --- Fiesta ---
            "third-party" | "3p" => {
                no_value(value)?;
                party = Party::Third;
            }
            "first-party" | "1p" => {
                no_value(value)?;
                party = Party::First;
            }
            // --- Banderas ---
            "important" => {
                no_value(value)?;
                important = true;
            }
            "match-case" => {
                no_value(value)?;
                match_case = true;
            }
            "badfilter" => {
                no_value(value)?;
                badfilter = true;
            }
            // --- Dominios ---
            "domain" | "from" => {
                let v = value.ok_or(NetReject::BadFilter)?;
                let list = parse_domain_list(v, '|');
                if list.is_empty() {
                    return Err(NetReject::BadFilter);
                }
                domains = Some(list);
            }
            "denyallow" => {
                let v = value.ok_or(NetReject::BadFilter)?;
                let list = parse_denyallow(v).ok_or(NetReject::BadFilter)?;
                denyallow = list;
            }
            // --- Redirecciones ---
            "redirect" => {
                let v = value.unwrap_or("");
                if v.is_empty() || v.chars().any(|c| c.is_whitespace()) {
                    return Err(NetReject::Unsupported);
                }
                redirect = Some(v.to_string());
            }
            "redirect-rule" => {
                let v = value.unwrap_or("");
                if v.is_empty() || v.chars().any(|c| c.is_whitespace()) {
                    return Err(NetReject::Unsupported);
                }
                redirect_rule = Some(v.to_string());
            }
            "empty" => {
                no_value(value)?;
                if redirect.is_none() {
                    redirect = Some("noop.txt".to_string());
                }
            }
            // --- CSP ---
            "csp" => match value {
                Some(v) if !v.is_empty() => csp = Some(v.to_string()),
                _ => {
                    if exception {
                        csp = Some(String::new());
                    } else {
                        return Err(NetReject::Unsupported);
                    }
                }
            },
            // --- removeparam ---
            "removeparam" => {
                let mut spec = RemoveParamSpec {
                    pattern: None,
                    is_regex: false,
                };
                if let Some(v) = value {
                    if !v.is_empty() {
                        if v.starts_with('~') {
                            return Err(NetReject::Unsupported);
                        }
                        if v.len() >= 2 && v.starts_with('/') && v.ends_with('/') {
                            let body = &v[1..v.len() - 1];
                            if !regex_is_valid(body) {
                                return Err(NetReject::Error);
                            }
                            spec.pattern = Some(body.to_string());
                            spec.is_regex = true;
                        } else {
                            spec.pattern = Some(v.to_string());
                        }
                    }
                }
                removeparam = Some(spec);
            }
            // --- Excepciones de página / cosmética ---
            "generichide" | "ghide" => {
                no_value(value)?;
                generichide = true;
            }
            "specifichide" | "shide" => {
                no_value(value)?;
                specifichide = true;
            }
            "elemhide" | "ehide" => {
                no_value(value)?;
                elemhide = true;
            }
            "genericblock" => {
                no_value(value)?;
                genericblock = true;
            }
            // --- Todo lo demás: no soportado ---
            _ => return Err(NetReject::Unsupported),
        }
    }

    // Validaciones de combinación.
    if exception && (redirect.is_some() || redirect_rule.is_some()) {
        return Err(NetReject::Unsupported);
    }
    if !exception && (elemhide || generichide || specifichide || genericblock) {
        return Err(NetReject::Unsupported);
    }
    if !has_type_opt {
        type_mask = ALL_TYPES;
    }

    let page_special =
        exception && (document_flag || elemhide || generichide || specifichide || genericblock);
    let normal_allow = exception && !page_special && csp.is_none() && removeparam.is_none();
    let redirect_rule_only = !exception && redirect.is_none() && redirect_rule.is_some();
    let modifier_only = !exception
        && redirect.is_none()
        && redirect_rule.is_none()
        && (csp.is_some() || removeparam.is_some());
    let blocking = !exception && !redirect_rule_only && !modifier_only;
    let is_generic_block = blocking && domains.is_none();

    // Compilar patrón.
    let (pattern, grams) = if let Some(src) = regex_src {
        let re = RegexBuilder::new(&src)
            .case_insensitive(!match_case)
            .size_limit(10 * 1024 * 1024)
            .build()
            .map_err(|_| NetReject::Error)?;
        (Pattern::Regex(re), Vec::new())
    } else {
        let wildcard = WildcardPattern::parse(&pattern_part);
        if wildcard.never {
            return Err(NetReject::BadFilter);
        }
        let grams = extract_grams(&pattern_part);
        (Pattern::Wildcard(wildcard), grams)
    };

    // Clave canónica para $badfilter: filtro idéntico sin la opción badfilter,
    // con las opciones restantes ordenadas.
    let mut key_opts: Vec<String> = split_options_tokens(&options_part)
        .into_iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .filter(|t| {
            let n = t.split('=').next().unwrap_or("").trim();
            !n.eq_ignore_ascii_case("badfilter")
        })
        .map(|t| t.to_string())
        .collect();
    key_opts.sort();
    let badfilter_key = format!(
        "{}{}${}",
        if exception { "@@" } else { "" },
        pattern_part,
        key_opts.join(",")
    );

    Ok(NetworkFilter {
        list_id: Arc::from(list_id),
        order,
        text: trimmed.to_string(),
        exception,
        important,
        match_case,
        pattern,
        type_mask,
        party,
        domains,
        denyallow,
        redirect,
        redirect_rule,
        csp,
        removeparam,
        generichide,
        specifichide,
        elemhide,
        genericblock,
        document: document_flag,
        normal_allow,
        blocking,
        redirect_rule_only,
        page_special,
        is_generic_block,
        badfilter,
        badfilter_key,
        grams,
    })
}
