// SPDX-License-Identifier: GPL-3.0-or-later
//! `$removeparam`: eliminación de parámetros de query de una URL.

use crate::RemoveParam;
use regex::Regex;

/// Devuelve `true` si `pattern` compila como expresión regular válida.
pub fn regex_is_valid(pattern: &str) -> bool {
    Regex::new(pattern).is_ok()
}

enum CompiledMatcher {
    Any,
    Literal(String),
    Regex(Option<Regex>),
}

fn compile_rule(rule: &RemoveParam) -> CompiledMatcher {
    match &rule.pattern {
        None => CompiledMatcher::Any,
        Some(p) if rule.is_regex => {
            // Una regex inválida no coincide con nada (el parser ya la rechaza,
            // pero ApplyRemoveParams es público y puede recibir reglas a mano).
            CompiledMatcher::Regex(Regex::new(p).ok())
        }
        Some(p) => CompiledMatcher::Literal(p.to_lowercase()),
    }
}

fn matcher_matches(matcher: &CompiledMatcher, decoded_name: &str, lower_name: &str) -> bool {
    match matcher {
        CompiledMatcher::Any => true,
        CompiledMatcher::Literal(lit) => lit == lower_name,
        CompiledMatcher::Regex(Some(re)) => re.is_match(decoded_name),
        CompiledMatcher::Regex(None) => false,
    }
}

/// Nombre de parámetro decodificado (form-urlencoded, `+` como espacio).
fn decoded_param_name(segment: &str) -> String {
    url::form_urlencoded::parse(segment.as_bytes())
        .next()
        .map(|(k, _)| k.into_owned())
        .unwrap_or_default()
}

/// Aplica reglas `$removeparam` a una URL.
///
/// - Aplica las reglas `except = false` en orden; un parámetro se elimina si
///   alguna regla positiva coincide con su nombre (decodificado) y ninguna
///   regla `except = true` coincide también con ese parámetro.
/// - Los literales se comparan sin distinguir mayúsculas/minúsculas; las regex
///   se evalúan tal cual sobre el nombre decodificado.
/// - `pattern = None` coincide con todos los parámetros.
/// - Se conservan el orden y los duplicados del resto de parámetros y el
///   fragmento. Si no se elimina nada, se devuelve la URL original exacta.
/// - Si se eliminan todos los parámetros, se quita también el `?`.
pub fn apply_remove_params(url: &str, rules: &[RemoveParam]) -> String {
    if rules.is_empty() {
        return url.to_string();
    }
    let positives: Vec<CompiledMatcher> = rules
        .iter()
        .filter(|r| !r.except)
        .map(compile_rule)
        .collect();
    if positives.is_empty() {
        return url.to_string();
    }
    let negatives: Vec<CompiledMatcher> = rules
        .iter()
        .filter(|r| r.except)
        .map(compile_rule)
        .collect();

    // Separar fragmento.
    let (before_fragment, fragment) = match url.find('#') {
        Some(i) => (&url[..i], &url[i..]),
        None => (url, ""),
    };
    // Separar query.
    let (prefix, query) = match before_fragment.find('?') {
        Some(i) => (&before_fragment[..i], &before_fragment[i + 1..]),
        None => return url.to_string(),
    };
    if query.is_empty() {
        return url.to_string();
    }

    let mut kept: Vec<&str> = Vec::new();
    let mut removed_any = false;
    for segment in query.split('&') {
        if segment.is_empty() {
            // Separadores vacíos (`a=1&&b=2`) no son parámetros: se descartan.
            continue;
        }
        let decoded = decoded_param_name(segment);
        let lower = decoded.to_lowercase();
        let positive_hit = positives
            .iter()
            .any(|m| matcher_matches(m, &decoded, &lower));
        let negative_hit = negatives
            .iter()
            .any(|m| matcher_matches(m, &decoded, &lower));
        if positive_hit && !negative_hit {
            removed_any = true;
        } else {
            kept.push(segment);
        }
    }
    if !removed_any {
        return url.to_string();
    }
    let mut out = String::with_capacity(url.len());
    out.push_str(prefix);
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    out.push_str(fragment);
    out
}
