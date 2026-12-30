// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de `$removeparam` y de `apply_remove_params`.

use kuruf_adblock::{
    apply_remove_params, regex_is_valid, FilterEngine, MatchKind, RemoveParam, Request, RequestType,
};

fn rp(pattern: Option<&str>, is_regex: bool, except: bool) -> RemoveParam {
    RemoveParam {
        pattern: pattern.map(|p| p.to_string()),
        is_regex,
        except,
        raw: pattern.unwrap_or("").to_string(),
    }
}

#[test]
fn removes_single_named_param_case_insensitively() {
    let rules = [rp(Some("utm_source"), false, false)];
    assert_eq!(
        apply_remove_params("https://example.com/page?utm_source=news&id=3", &rules),
        "https://example.com/page?id=3"
    );
    assert_eq!(
        apply_remove_params("https://example.com/page?UTM_SOURCE=news&id=3", &rules),
        "https://example.com/page?id=3"
    );
    // Sin cambios: devuelve la URL original exacta.
    let original = "https://Example.COM/page?id=3&b=2#frag";
    assert_eq!(apply_remove_params(original, &rules), original);
    // Fragmento y orden/duplicados del resto se conservan.
    assert_eq!(
        apply_remove_params(
            "https://example.com/p?b=2&utm_source=x&a=1&a=1&b=2#sec?utm_source=keep",
            &rules
        ),
        "https://example.com/p?b=2&a=1&a=1&b=2#sec?utm_source=keep"
    );
}

#[test]
fn removes_all_with_pattern_none() {
    let rules = [rp(None, false, false)];
    assert_eq!(
        apply_remove_params("https://example.com/page?a=1&b=2#frag", &rules),
        "https://example.com/page#frag"
    );
    assert_eq!(
        apply_remove_params("https://example.com/page?a=1", &rules),
        "https://example.com/page"
    );
    // URL sin query o sin cambios.
    assert_eq!(
        apply_remove_params("https://example.com/page#frag", &rules),
        "https://example.com/page#frag"
    );
    // Excepción total protege todos los parámetros.
    let rules2 = [rp(None, false, false), rp(None, false, true)];
    assert_eq!(
        apply_remove_params("https://example.com/page?a=1&b=2", &rules2),
        "https://example.com/page?a=1&b=2"
    );
}

#[test]
fn except_rules_protect_matching_params() {
    let rules = [
        rp(Some("utm_source"), false, false),
        rp(Some("utm_medium"), false, false),
        rp(Some("referrer"), false, false),
        rp(Some("referrer"), false, true),
    ];
    assert_eq!(
        apply_remove_params(
            "https://example.com/?utm_source=a&referrer=keep&utm_medium=b&x=1",
            &rules
        ),
        "https://example.com/?referrer=keep&x=1"
    );
    // Sin reglas positivas no se elimina nada.
    let only_except = [rp(Some("a"), false, true)];
    assert_eq!(
        apply_remove_params("https://example.com/?a=1", &only_except),
        "https://example.com/?a=1"
    );
    assert_eq!(
        apply_remove_params("https://example.com/?a=1", &[]),
        "https://example.com/?a=1"
    );
}

#[test]
fn regex_rules_match_decoded_param_names() {
    let rules = [rp(Some("^utm_"), true, false)];
    assert_eq!(
        apply_remove_params(
            "https://example.com/?utm_source=a&utm_medium=b&id=1",
            &rules
        ),
        "https://example.com/?id=1"
    );
    // Regex case-sensitive por defecto (como en la regex); (?i) la hace insensible.
    assert_eq!(
        apply_remove_params("https://example.com/?UTM_source=a&id=1", &rules),
        "https://example.com/?UTM_source=a&id=1"
    );
    let ci = [rp(Some("(?i)^utm_"), true, false)];
    assert_eq!(
        apply_remove_params("https://example.com/?UTM_source=a&id=1", &ci),
        "https://example.com/?id=1"
    );
    // Nombres codificados: %75tm_source se decodifica a utm_source.
    let literal = [rp(Some("utm_source"), false, false)];
    assert_eq!(
        apply_remove_params("https://example.com/?%75tm_source=a&ok=1", &literal),
        "https://example.com/?ok=1"
    );
    // '+' en el nombre decodifica a espacio.
    let space = [rp(Some("a b"), false, false)];
    assert_eq!(
        apply_remove_params("https://example.com/?a+b=1&c=2", &space),
        "https://example.com/?c=2"
    );
    // Excepción con regex.
    let rules2 = [
        rp(Some("^utm_"), true, false),
        rp(Some("utm_keep"), true, true),
    ];
    assert_eq!(
        apply_remove_params("https://example.com/?utm_keep=1&utm_x=2&z=3", &rules2),
        "https://example.com/?utm_keep=1&z=3"
    );
}

#[test]
fn multiple_positive_rules_apply_in_order() {
    let rules = [
        rp(Some("a"), false, false),
        rp(Some("b"), false, false),
        rp(Some("b"), false, true),
    ];
    // b está protegido por la excepción aunque haya una regla positiva.
    assert_eq!(
        apply_remove_params("https://example.com/?a=1&b=2&c=3", &rules),
        "https://example.com/?b=2&c=3"
    );
}

#[test]
fn urls_without_query_or_malformed_are_preserved() {
    let rules = [rp(None, false, false)];
    assert_eq!(apply_remove_params("not a url", &rules), "not a url");
    assert_eq!(apply_remove_params("", &rules), "");
    assert_eq!(
        apply_remove_params("https://example.com/path", &rules),
        "https://example.com/path"
    );
    // Query vacía: se conserva tal cual (no se toca).
    assert_eq!(
        apply_remove_params("https://example.com/path?", &rules),
        "https://example.com/path?"
    );
    // Separadores vacíos se descartan al reconstruir.
    assert_eq!(
        apply_remove_params(
            "https://example.com/p?a=1&&b=2&",
            &[rp(Some("a"), false, false)]
        ),
        "https://example.com/p?b=2"
    );
}

#[test]
fn regex_is_valid_helper() {
    assert!(regex_is_valid("^utm_"));
    assert!(regex_is_valid(""));
    assert!(!regex_is_valid("("));
    assert!(!regex_is_valid("[a-"));
}

#[test]
fn removeparam_filters_in_engine_do_not_block() {
    let mut e = FilterEngine::new();
    let stats = e.add_filter_list(
        "t",
        "||example.com^$removeparam=utm_source\n\
         ||example.com^$removeparam=/^utm_/\n\
         ||example.com^$removeparam\n\
         @@||example.com^$removeparam=utm_source\n",
    );
    assert_eq!(stats.network, 3);
    assert_eq!(stats.exceptions, 1);
    assert_eq!(stats.unsupported, 0);
    assert_eq!(stats.errors, 0);
    let d = e.check_network(&Request::new(
        "https://example.com/page?utm_source=1",
        Some("https://site.org/"),
        RequestType::Document,
    ));
    assert!(!d.blocked);
    assert!(d.redirect.is_none());
    assert_eq!(d.remove_params.len(), 4);
    let first = &d.remove_params[0];
    assert_eq!(first.pattern.as_deref(), Some("utm_source"));
    assert!(!first.is_regex && !first.except);
    assert_eq!(first.raw, "utm_source");
    let regex_rule = d.remove_params.iter().find(|r| r.is_regex).unwrap();
    assert_eq!(regex_rule.pattern.as_deref(), Some("^utm_"));
    assert_eq!(regex_rule.raw, "/^utm_/");
    assert!(!regex_rule.except);
    let blanket = d
        .remove_params
        .iter()
        .find(|r| r.pattern.is_none())
        .unwrap();
    assert_eq!(blanket.raw, "");
    let exc = d.remove_params.iter().find(|r| r.except).unwrap();
    assert_eq!(exc.pattern.as_deref(), Some("utm_source"));
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::RemoveParam));
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::Allow));

    // Resultado de aplicar las reglas devueltas por el motor.
    let cleaned = apply_remove_params(
        "https://example.com/page?utm_source=1&utm_medium=2&id=5#top",
        &d.remove_params,
    );
    // La regla blanket quitaría todo salvo que una excepción proteja el parámetro;
    // aquí protege utm_source, y utm_medium/id los cubre el patrón None.
    assert_eq!(cleaned, "https://example.com/page?utm_source=1#top");
}

#[test]
fn removeparam_with_negated_value_is_unsupported_and_bad_regex_errors() {
    let mut e = FilterEngine::new();
    let stats = e.add_filter_list(
        "t",
        "||example.com^$removeparam=~foo\n||example.com^$removeparam=/[bad/\n",
    );
    assert_eq!(stats.unsupported, 1);
    assert_eq!(stats.errors, 1);
    assert_eq!(stats.network, 0);
}

#[test]
fn removeparam_regex_with_dollar_anchor_and_comma() {
    let mut e = FilterEngine::new();
    let stats = e.add_filter_list(
        "t",
        "||example.com^$removeparam=/utm_$/\n||example.com^$removeparam=/^a,b$/\n",
    );
    assert_eq!(stats.network, 2, "{stats:?}");
    assert_eq!(stats.unsupported, 0, "{stats:?}");
    assert_eq!(stats.errors, 0, "{stats:?}");
    let d = e.check_network(&Request::new(
        "https://example.com/p?xutm_=1&a,b=2&keep=3",
        None,
        RequestType::Xhr,
    ));
    assert_eq!(d.remove_params.len(), 2);
    assert_eq!(d.remove_params[0].pattern.as_deref(), Some("utm_$"));
    assert!(d.remove_params[0].is_regex);
    assert_eq!(d.remove_params[1].pattern.as_deref(), Some("^a,b$"));
    assert!(d.remove_params[1].is_regex);
    assert_eq!(
        apply_remove_params(
            "https://example.com/p?xutm_=1&a,b=2&keep=3",
            &d.remove_params
        ),
        "https://example.com/p?keep=3"
    );
}

#[test]
fn removeparam_respects_pattern_and_domain() {
    let mut e = FilterEngine::new();
    e.add_filter_list("t", "||example.com/api^$removeparam=token,domain=app.com");
    let d = e.check_network(&Request::new(
        "https://example.com/api?token=1",
        Some("https://app.com/"),
        RequestType::Xhr,
    ));
    assert_eq!(d.remove_params.len(), 1);
    let d2 = e.check_network(&Request::new(
        "https://example.com/api?token=1",
        Some("https://other.com/"),
        RequestType::Xhr,
    ));
    assert!(d2.remove_params.is_empty());
    let d3 = e.check_network(&Request::new(
        "https://example.com/other?token=1",
        Some("https://app.com/"),
        RequestType::Xhr,
    ));
    assert!(d3.remove_params.is_empty());
}
