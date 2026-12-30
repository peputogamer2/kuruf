// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de `$csp`, `$redirect`, `$redirect-rule` y `$empty`.

use kuruf_adblock::{
    DynamicAction, DynamicRule, DynamicType, FilterEngine, MatchKind, Request, RequestType,
};

fn engine_with(text: &str) -> FilterEngine {
    let mut e = FilterEngine::new();
    e.add_filter_list("test", text);
    e.finalize();
    e
}

fn req<'a>(url: &'a str, doc: Option<&'a str>, ty: RequestType) -> Request<'a> {
    Request::new(url, doc, ty)
}

#[test]
fn csp_filters_accumulate_and_do_not_block() {
    let e = engine_with(
        "||example.com^$csp=default-src 'none'\n\
         ||example.com^$csp=script-src 'self'\n\
         ||other.com^$csp=img-src 'none'\n",
    );
    let d = e.check_network(&req(
        "https://example.com/page",
        None,
        RequestType::Document,
    ));
    assert!(!d.blocked);
    assert!(!d.allowed);
    assert_eq!(
        d.csp,
        vec![
            "default-src 'none'".to_string(),
            "script-src 'self'".to_string()
        ]
    );
    assert_eq!(
        d.matched
            .iter()
            .filter(|m| m.kind == MatchKind::Csp)
            .count(),
        2
    );
    // Subdocumento: también aplica.
    let sub = e.check_network(&req(
        "https://example.com/frame",
        Some("https://site.org/"),
        RequestType::Subdocument,
    ));
    assert_eq!(sub.csp.len(), 2);
    // Script: $csp no aplica a peticiones que no son documento/subdocumento.
    let script = e.check_network(&req(
        "https://example.com/a.js",
        Some("https://site.org/"),
        RequestType::Script,
    ));
    assert!(script.csp.is_empty());
    assert!(!script.blocked);
    // $domain= en filtro csp usa el documento origen.
    let e2 = engine_with("||cdn.com^$csp=script-src 'none',domain=example.com");
    assert_eq!(
        e2.check_network(&req(
            "https://cdn.com/frame",
            Some("https://example.com/"),
            RequestType::Subdocument
        ))
        .csp,
        vec!["script-src 'none'".to_string()]
    );
    assert!(e2
        .check_network(&req(
            "https://cdn.com/frame",
            Some("https://other.com/"),
            RequestType::Subdocument
        ))
        .csp
        .is_empty());
}

#[test]
fn csp_exceptions_remove_values_or_all() {
    let e = engine_with(
        "||example.com^$csp=default-src 'none'\n\
         ||example.com^$csp=script-src 'self'\n\
         @@||example.com/ok^$csp=default-src 'none'\n",
    );
    // La excepción concreta (patrón más específico) elimina sólo ese valor.
    let d = e.check_network(&req(
        "https://example.com/ok/page",
        None,
        RequestType::Document,
    ));
    assert_eq!(d.csp, vec!["script-src 'self'".to_string()]);
    assert!(!d.blocked);
    // En otra ruta no aplica la excepción.
    let d2 = e.check_network(&req(
        "https://example.com/other",
        None,
        RequestType::Document,
    ));
    assert_eq!(d2.csp.len(), 2);

    // Excepción $csp sin valor: elimina todos los valores.
    let e2 = engine_with(
        "||example.com^$csp=default-src 'none'\n\
         ||example.com^$csp=style-src 'none'\n\
         @@||example.com^$csp\n",
    );
    let d = e2.check_network(&req(
        "https://example.com/page",
        None,
        RequestType::Document,
    ));
    assert!(d.csp.is_empty());
    assert!(!d.blocked);
    assert!(d
        .matched
        .iter()
        .any(|m| m.kind == MatchKind::Allow && m.text.contains("$csp")));

    // Excepción $csp sin valor sólo para un subdominio concreto.
    let e3 = engine_with(
        "||example.com^$csp=script-src 'none'\n\
         @@||safe.example.com^$csp\n",
    );
    assert!(e3
        .check_network(&req(
            "https://safe.example.com/x",
            None,
            RequestType::Document
        ))
        .csp
        .is_empty());
    assert_eq!(
        e3.check_network(&req(
            "https://www.example.com/x",
            None,
            RequestType::Document
        ))
        .csp
        .len(),
        1
    );
}

#[test]
fn csp_without_value_on_normal_filter_is_unsupported() {
    let mut e = FilterEngine::new();
    let stats = e.add_filter_list("t", "||example.com^$csp\n@@||ok.com^$csp\n");
    assert_eq!(stats.unsupported, 1);
    assert_eq!(stats.exceptions, 1);
    let d = e.check_network(&req("https://example.com/x", None, RequestType::Document));
    assert!(!d.blocked);
    assert!(d.csp.is_empty());
}

#[test]
fn redirect_blocks_and_sets_token() {
    let e = engine_with(
        "||ads.example.com/ad.js$script,redirect=noopjs\n\
         ||empty.example.com^$empty\n\
         ||unknown.example.com^$redirect=mi-recurso-desconocido\n",
    );
    let d = e.check_network(&req(
        "https://ads.example.com/ad.js",
        None,
        RequestType::Script,
    ));
    assert!(d.blocked);
    assert_eq!(d.redirect.as_deref(), Some("noopjs"));
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::Redirect));
    // Sólo script: como imagen no aplica.
    let img = e.check_network(&req(
        "https://ads.example.com/ad.js",
        None,
        RequestType::Image,
    ));
    assert!(!img.blocked);
    assert!(img.redirect.is_none());

    // $empty equivale a redirect=noop.txt.
    let d = e.check_network(&req(
        "https://empty.example.com/x",
        None,
        RequestType::Other,
    ));
    assert!(d.blocked);
    assert_eq!(d.redirect.as_deref(), Some("noop.txt"));

    // El token no se resuelve en el motor.
    let d = e.check_network(&req(
        "https://unknown.example.com/x",
        None,
        RequestType::Other,
    ));
    assert!(d.blocked);
    assert_eq!(d.redirect.as_deref(), Some("mi-recurso-desconocido"));
}

#[test]
fn redirect_rule_alone_does_not_block_nor_redirect() {
    let e = engine_with("||ads.example.com/ad.js$script,redirect-rule=noopjs\n");
    let d = e.check_network(&req(
        "https://ads.example.com/ad.js",
        None,
        RequestType::Script,
    ));
    assert!(!d.blocked);
    assert!(!d.allowed);
    assert!(d.redirect.is_none());
    assert!(d.matched.is_empty());
}

#[test]
fn redirect_rule_applies_only_when_blocked_by_another_filter() {
    let e = engine_with(
        "||ads.example.com^$script\n\
         ||ads.example.com/ad.js$redirect-rule=noopjs\n",
    );
    let d = e.check_network(&req(
        "https://ads.example.com/ad.js",
        None,
        RequestType::Script,
    ));
    assert!(d.blocked);
    assert_eq!(d.redirect.as_deref(), Some("noopjs"));
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::Block));
    assert!(d
        .matched
        .iter()
        .any(|m| m.kind == MatchKind::Redirect && m.text.contains("redirect-rule")));
    // La URL que no casa con el redirect-rule se bloquea sin token.
    let d2 = e.check_network(&req(
        "https://ads.example.com/other.js",
        None,
        RequestType::Script,
    ));
    assert!(d2.blocked);
    assert!(d2.redirect.is_none());
    // Un tipo distinto no se bloquea.
    let d3 = e.check_network(&req(
        "https://ads.example.com/ad.js",
        None,
        RequestType::Image,
    ));
    assert!(!d3.blocked);
    assert!(d3.redirect.is_none());
}

#[test]
fn redirect_filter_token_wins_over_redirect_rule() {
    let e = engine_with(
        "||ads.example.com/ad.js$redirect=noop.txt\n\
         ||ads.example.com/ad.js$redirect-rule=noopjs\n",
    );
    let d = e.check_network(&req(
        "https://ads.example.com/ad.js",
        None,
        RequestType::Script,
    ));
    assert!(d.blocked);
    assert_eq!(d.redirect.as_deref(), Some("noop.txt"));

    // Si el filtro $redirect no casa (por $domain=) pero sí el redirect-rule,
    // y otro filtro bloquea, gana el token del redirect-rule.
    let e2 = engine_with(
        "||ads.example.com/ad.js$redirect=noop.txt,script,domain=example.com\n\
         ||ads.example.com/ad.js$redirect-rule=noopjs,script,domain=other.org\n\
         ||ads.example.com^$script\n",
    );
    let d = e2.check_network(&req(
        "https://ads.example.com/ad.js",
        Some("https://other.org/"),
        RequestType::Script,
    ));
    assert!(d.blocked);
    assert_eq!(d.redirect.as_deref(), Some("noopjs"));
    // En example.com el $redirect sí casa y su token tiene prioridad.
    let d2 = e2.check_network(&req(
        "https://ads.example.com/ad.js",
        Some("https://example.com/"),
        RequestType::Script,
    ));
    assert!(d2.blocked);
    assert_eq!(d2.redirect.as_deref(), Some("noop.txt"));
}

#[test]
fn exception_cancels_block_and_redirect() {
    let e = engine_with(
        "||ads.example.com/ad.js$redirect=noopjs\n\
         @@||ads.example.com/ad.js$script\n",
    );
    let d = e.check_network(&req(
        "https://ads.example.com/ad.js",
        None,
        RequestType::Script,
    ));
    assert!(!d.blocked);
    assert!(d.allowed);
    assert!(d.redirect.is_none());
    // La entrada del filtro de redirección sigue documentada en matched.
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::Redirect));

    // Lo mismo con redirect-rule + bloqueo anulados por excepción.
    let e2 = engine_with(
        "||ads.example.com^$script\n\
         ||ads.example.com/ad.js$redirect-rule=noopjs\n\
         @@||ads.example.com^$script\n",
    );
    let d = e2.check_network(&req(
        "https://ads.example.com/ad.js",
        None,
        RequestType::Script,
    ));
    assert!(!d.blocked);
    assert!(d.allowed);
    assert!(d.redirect.is_none());
}

#[test]
fn important_block_with_redirect_beats_exception() {
    let e = engine_with(
        "||ads.example.com^$important,redirect=noopjs\n\
         @@||ads.example.com^\n",
    );
    let d = e.check_network(&req(
        "https://ads.example.com/a.js",
        None,
        RequestType::Script,
    ));
    assert!(d.blocked);
    assert_eq!(d.redirect.as_deref(), Some("noopjs"));
}

#[test]
fn dynamic_block_enables_redirect_rule_and_dynamic_allow_cancels_redirect() {
    let e = engine_with("||ads.example.com/ad.js$redirect-rule=noopjs\n");
    e.set_dynamic_rule(DynamicRule {
        from: None,
        to: Some("ads.example.com".into()),
        kind: DynamicType::Script,
        action: DynamicAction::Block,
    });
    let d = e.check_network(&req(
        "https://ads.example.com/ad.js",
        Some("https://site.org/"),
        RequestType::Script,
    ));
    assert!(d.blocked);
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::DynamicBlock));
    assert_eq!(d.redirect.as_deref(), Some("noopjs"));

    e.set_dynamic_rule(DynamicRule {
        from: None,
        to: Some("ads.example.com".into()),
        kind: DynamicType::Script,
        action: DynamicAction::Allow,
    });
    let d = e.check_network(&req(
        "https://ads.example.com/ad.js",
        Some("https://site.org/"),
        RequestType::Script,
    ));
    assert!(!d.blocked);
    assert!(d.allowed);
    assert!(d.redirect.is_none());
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::DynamicAllow));
}

#[test]
fn redirect_on_exception_is_unsupported() {
    let mut e = FilterEngine::new();
    let stats = e.add_filter_list(
        "t",
        "@@||example.com^$redirect=noopjs\n@@||example.com^$redirect-rule=noopjs\n@@||example.com^$empty\n",
    );
    assert_eq!(stats.unsupported, 3);
    assert_eq!(stats.exceptions, 0);
}
