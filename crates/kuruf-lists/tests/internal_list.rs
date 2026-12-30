// SPDX-License-Identifier: GPL-3.0-or-later
//! Validación offline de `assets/kuruf-internal.txt`: recuento de reglas y sintaxis
//! limitada al subconjunto soportado por `kuruf-adblock` según `docs/CONTRACTS.md`.

use std::collections::HashSet;

use kuruf_lists::{internal_list_text, sha256_hex, Catalog, INTERNAL_ID};

/// Opciones de red admitidas por el contrato de `kuruf-adblock` (§2.3).
const SUPPORTED_OPTIONS: &[&str] = &[
    // tipos
    "script",
    "image",
    "stylesheet",
    "css",
    "object",
    "xmlhttprequest",
    "xhr",
    "subdocument",
    "frame",
    "document",
    "doc",
    "media",
    "font",
    "other",
    "websocket",
    "ping",
    "beacon",
    "all",
    // modificadores
    "third-party",
    "3p",
    "first-party",
    "1p",
    "domain",
    "from",
    "denyallow",
    "important",
    "match-case",
    "badfilter",
    "empty",
    "redirect",
    "redirect-rule",
    "csp",
    "removeparam",
    "generichide",
    "ghide",
    "specifichide",
    "shide",
    "elemhide",
    "ehide",
    "genericblock",
];

/// Opciones que llevan valor (`clave=valor`).
const VALUE_OPTIONS: &[&str] = &[
    "domain",
    "from",
    "denyallow",
    "redirect",
    "redirect-rule",
    "csp",
    "removeparam",
];

fn rule_lines() -> Vec<&'static str> {
    internal_list_text()
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with('!') && !t.starts_with('[')
        })
        .collect()
}

#[test]
fn header_and_line_endings() {
    let text = internal_list_text();
    assert!(text.starts_with("[Adblock Plus 2.0]\n"));
    assert!(!text.contains('\r'), "la lista debe usar saltos LF");
    assert!(text.ends_with('\n'));
    assert!(text.contains("! License: GPL-3.0-or-later"));
    assert!(text.contains("Kürüf"));
    assert!(
        !text.contains("!#include"),
        "el motor no expande inclusiones"
    );
    for line in text.lines() {
        assert_eq!(
            line,
            line.trim_end(),
            "espacios al final de línea: {line:?}"
        );
        assert!(
            line.is_ascii() || line.starts_with('!'),
            "regla no ASCII: {line:?}"
        );
    }
}

#[test]
fn rule_count_is_within_contract_range() {
    let rules = rule_lines();
    assert!(
        (60..=120).contains(&rules.len()),
        "la lista interna debe tener entre 60 y 120 reglas, tiene {}",
        rules.len()
    );
}

#[test]
fn every_rule_is_valid_internal_subset() {
    let mut seen = HashSet::new();
    for rule in rule_lines() {
        assert!(seen.insert(rule), "regla duplicada: {rule}");
        assert!(
            !rule.starts_with('@'),
            "sin excepciones en la lista interna: {rule}"
        );
        assert!(!rule.contains("#@#"), "sin excepciones cosméticas: {rule}");
        assert!(!rule.contains("#?#"), "sin reglas procedurales: {rule}");
        assert!(
            !rule.contains("#$#") && !rule.contains("#%#"),
            "extensión no soportada: {rule}"
        );
        assert!(
            !rule.contains("#$"),
            "opción de entidad no soportada: {rule}"
        );

        if rule.contains("##") {
            validate_cosmetic(rule);
        } else {
            validate_network(rule);
        }
    }
}

fn validate_cosmetic(rule: &str) {
    let (domains, selector) = rule.split_once("##").expect("regla cosmética");
    assert!(
        domains.is_empty(),
        "la lista interna solo usa cosmética genérica: {rule}"
    );
    assert!(!selector.trim().is_empty(), "selector vacío: {rule}");
    assert!(
        !selector.contains('{') && !selector.contains('}'),
        "selector con llaves: {rule}"
    );
    // Nada de +js(...) genéricos: podrían romper páginas.
    assert!(
        !selector.starts_with("+js("),
        "scriptlet genérico no permitido: {rule}"
    );
    // Solo selectores planos: sin operadores procedurales del contrato.
    for proc_op in [
        ":has-text(",
        ":contains(",
        ":matches-css(",
        ":matches-css-before(",
        ":matches-css-after(",
        ":matches-attr(",
        ":matches-path(",
        ":min-text-length(",
        ":upward(",
        ":xpath(",
        ":watch-attr(",
        ":remove(",
        ":style(",
        ":others(",
    ] {
        assert!(
            !selector.contains(proc_op),
            "operador procedural {proc_op} en {rule}"
        );
    }
}

fn validate_network(rule: &str) {
    // Sin regex (no usamos `/.../` como patrón) y como mucho un `$`.
    assert_eq!(
        rule.matches('$').count(),
        1,
        "se esperaba exactamente un '$' en {rule}"
    );
    let (pattern, options) = rule.split_once('$').expect("opciones");
    assert!(!pattern.is_empty(), "patrón vacío en {rule}");
    assert!(!options.is_empty(), "opciones vacías en {rule}");

    for option in options.split(',') {
        assert!(!option.is_empty(), "opción vacía en {rule}");
        let (key, value) = match option.split_once('=') {
            Some((k, v)) => (k, Some(v)),
            None => (option, None),
        };
        assert!(
            SUPPORTED_OPTIONS.contains(&key),
            "opción no soportada o no permitida '{key}' en {rule}"
        );
        match value {
            Some(v) => {
                assert!(
                    VALUE_OPTIONS.contains(&key),
                    "la opción '{key}' no lleva valor en {rule}"
                );
                assert!(!v.is_empty(), "valor vacío para '{key}' en {rule}");
            }
            None => {
                // `removeparam` sin valor es válido según el contrato, aunque aquí no se usa.
                assert!(
                    !VALUE_OPTIONS.contains(&key) || key == "removeparam",
                    "la opción '{key}' requiere valor en {rule}"
                );
            }
        }
    }

    if pattern == "*" {
        // Limpieza de parámetros: solo `$removeparam=nombre` en minúsculas.
        assert!(
            options.starts_with("removeparam=") && !options.contains(','),
            "regla con patrón '*' inesperada: {rule}"
        );
        let name = options.trim_start_matches("removeparam=");
        assert!(
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "nombre de parámetro raro '{name}' en {rule}"
        );
        return;
    }

    // El resto son dominios anclados `||dominio^` (o `||dominio/ruta`) y $third-party.
    let rest = pattern
        .strip_prefix("||")
        .unwrap_or_else(|| panic!("patrón sin anclar: {rule}"));
    let split_at = rest.find(['^', '/']).unwrap_or(rest.len());
    let (domain, tail) = rest.split_at(split_at);
    assert!(!domain.is_empty(), "dominio vacío en {rule}");
    assert!(domain.contains('.'), "dominio sin punto en {rule}");
    assert!(
        domain
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-'),
        "dominio raro '{domain}' en {rule}"
    );
    assert!(
        !domain.starts_with('.') && !domain.ends_with('.') && !domain.contains(".."),
        "dominio raro '{domain}' en {rule}"
    );
    // Se admiten reglas de dominio (`^` o nada) y, como mucho, una ruta concreta para
    // el píxel de Facebook (sin `*` ni comodines amplios).
    let allowed_tail = matches!(tail, "" | "^" | "/en_US/fbevents.js");
    assert!(
        allowed_tail,
        "cola inesperada '{tail}' en {rule} (solo dominio o la ruta exacta de fbevents.js)"
    );
    assert!(
        options.split(',').any(|o| o == "third-party" || o == "3p"),
        "las reglas de dominio de la lista interna deben ser $third-party: {rule}"
    );
    assert!(
        options
            .split(',')
            .all(|o| matches!(o, "third-party" | "3p" | "script")),
        "opciones inesperadas para una regla de dominio: {rule}"
    );
}

#[test]
fn required_known_trackers_are_present() {
    let text = internal_list_text();
    for needle in [
        "||google-analytics.com^$third-party",
        "||googletagmanager.com^$third-party",
        "||doubleclick.net^$third-party",
        "||googlesyndication.com^$third-party",
        "||googleadservices.com^$third-party",
        "||scorecardresearch.com^$third-party",
        "||hotjar.com^$third-party",
        "||clarity.ms^$third-party",
        "||taboola.com^$third-party",
        "||outbrain.com^$third-party",
        "||criteo.com^$third-party",
        "||amazon-adsystem.com^$third-party",
        "||connect.facebook.net/en_US/fbevents.js$third-party,script",
        "*$removeparam=utm_source",
        "*$removeparam=fbclid",
        "*$removeparam=gclid",
        "##.adsbygoogle",
    ] {
        assert!(
            text.lines().any(|l| l == needle),
            "falta la regla: {needle}"
        );
    }
    // google-analytics.com no se bloquea en primera parte (no romper el propio sitio).
    assert!(!text.lines().any(|l| l.trim() == "||google-analytics.com^"));
}

#[test]
fn internal_snapshot_matches_embedded_text() {
    // Comprobación de integración usando solo la API pública.
    let dir = std::env::temp_dir().join(format!(
        "kuruf-lists-internal-it-{}-{}",
        std::process::id(),
        kuruf_lists::now_unix()
    ));
    let store = kuruf_lists::ListStore::new(&dir);
    let snap = store
        .snapshot(INTERNAL_ID)
        .expect("interna siempre disponible");
    assert_eq!(snap.text, internal_list_text());
    assert_eq!(snap.meta.id, INTERNAL_ID);
    assert_eq!(snap.meta.url, None);
    assert_eq!(snap.meta.bytes, snap.text.len());
    assert_eq!(snap.meta.sha256, sha256_hex(snap.text.as_bytes()));
    assert_eq!(Catalog::builtin().entry(INTERNAL_ID).unwrap().url, None);
    let _ = std::fs::remove_dir_all(&dir);
}
