// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de precedencia y excepciones de página: `$document`, `$genericblock`,
//! `$elemhide`/`$generichide`/`$specifichide` en `NetworkDecision`, `@@` con
//! `$domain=` y combinaciones de `$important`.

use kuruf_adblock::{FilterEngine, MatchKind, Request, RequestType};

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
fn document_exception_sets_trusted_site_and_blocks_nothing() {
    let e = engine_with(
        "||ads.com^\n\
         ||example.com^$csp=script-src 'none'\n\
         ||example.com^$removeparam=utm_source\n\
         ||example.com^$redirect=noopjs\n\
         @@||example.com^$document\n",
    );
    // Documento principal (sin document_url).
    let d = e.check_network(&req(
        "https://example.com/page?utm_source=1",
        None,
        RequestType::Document,
    ));
    assert!(d.trusted_site);
    assert!(!d.blocked && !d.allowed);
    assert!(d.redirect.is_none());
    assert!(d.csp.is_empty());
    assert!(d.remove_params.is_empty());
    assert!(d
        .matched
        .iter()
        .any(|m| m.kind == MatchKind::Allow && m.text == "@@||example.com^$document"));
    assert!(d.matched.iter().all(|m| m.kind == MatchKind::Allow));

    // Subrecurso en una página de example.com: también es sitio de confianza.
    let d = e.check_network(&req(
        "https://ads.com/banner.js",
        Some("https://example.com/page"),
        RequestType::Script,
    ));
    assert!(d.trusted_site && !d.blocked && d.redirect.is_none());

    // Si la petición no trae document_url, la excepción se evalúa contra url:
    // no es de confianza y ads.com se bloquea.
    let d = e.check_network(&req("https://ads.com/banner.js", None, RequestType::Script));
    assert!(!d.trusted_site && d.blocked);

    // Otra página no es de confianza.
    let d = e.check_network(&req(
        "https://ads.com/banner.js",
        Some("https://other.org/"),
        RequestType::Script,
    ));
    assert!(!d.trusted_site && d.blocked);
}

#[test]
fn document_exception_with_domain_and_pattern() {
    // La excepción de página se evalúa como Document con url = página y
    // document_url = página, así que su $domain= mira al host de la página.
    let e = engine_with(
        "||ads.com^\n\
         @@||site.com^$document,domain=site.com|~bad.site.com\n",
    );
    assert!(
        e.check_network(&req("https://site.com/x", None, RequestType::Document))
            .trusted_site
    );
    assert!(
        e.check_network(&req("https://www.site.com/x", None, RequestType::Document))
            .trusted_site
    );
    // ~bad.site.com excluye la página bad.site.com.
    assert!(
        !e.check_network(&req("https://bad.site.com/x", None, RequestType::Document))
            .trusted_site
    );
    // El patrón no casa con otra página.
    assert!(
        !e.check_network(&req("https://other.com/x", None, RequestType::Document))
            .trusted_site
    );
    // Subrecurso en una página de site.com: sí es de confianza.
    assert!(
        e.check_network(&req(
            "https://ads.com/a.js",
            Some("https://site.com/"),
            RequestType::Script
        ))
        .trusted_site
    );
    // Subrecurso sin document_url: se evalúa contra su propia URL (ads.com).
    assert!(
        !e.check_network(&req("https://ads.com/a.js", None, RequestType::Script))
            .trusted_site
    );
}

#[test]
fn genericblock_disables_generic_blocking_filters_only() {
    let e = engine_with(
        "||ads.com^\n\
         ||ads.com^$script,image\n\
         ||ads.com^$redirect=noopjs,domain=other.com\n\
         ||ads.com^$domain=example.com\n\
         ||cdn.com^$domain=other.com\n\
         @@||example.com^$genericblock\n",
    );
    // En example.com los filtros genéricos se desactivan; el específico bloquea
    // y el filtro de redirect (de other.com) no aplica.
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://example.com/"),
        RequestType::Script,
    ));
    assert!(d.blocked);
    assert_eq!(
        d.redirect.as_deref(),
        None,
        "el bloqueo viene del filtro específico sin redirect"
    );
    assert!(d
        .matched
        .iter()
        .filter(|m| matches!(m.kind, MatchKind::Block | MatchKind::Redirect))
        .all(|m| m.text.contains("domain=example.com")));
    // La excepción de página aplicada también se documenta.
    assert!(d
        .matched
        .iter()
        .any(|m| m.text == "@@||example.com^$genericblock"));
    // Subdominio de example.com también.
    let d = e.check_network(&req(
        "https://ads.com/a.png",
        Some("https://www.example.com/"),
        RequestType::Image,
    ));
    assert!(d.blocked);
    // En other.com los genéricos siguen activos (bloqueo con redirect).
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://other.com/"),
        RequestType::Script,
    ));
    assert!(d.blocked);
    assert_eq!(d.redirect.as_deref(), Some("noopjs"));
    // Y en other.com, cdn.com se bloquea por su filtro específico.
    assert!(
        e.check_network(&req(
            "https://cdn.com/x",
            Some("https://other.com/"),
            RequestType::Script
        ))
        .blocked
    );
    // En example.com, cdn.com no se bloquea (su filtro es de other.com).
    assert!(
        !e.check_network(&req(
            "https://cdn.com/x",
            Some("https://example.com/"),
            RequestType::Script
        ))
        .blocked
    );
}

#[test]
fn genericblock_does_not_affect_important_specific_or_exceptions() {
    let e = engine_with(
        "||ads.com^$domain=example.com\n\
         ||imp.com^$important\n\
         @@||example.com^$genericblock\n\
         @@||ads.com^$script\n",
    );
    // El filtro important sin $domain= es genérico: genericblock lo desactiva.
    assert!(
        !e.check_network(&req(
            "https://imp.com/x",
            Some("https://example.com/"),
            RequestType::Script
        ))
        .blocked
    );
    // Pero fuera de example.com bloquea.
    assert!(
        e.check_network(&req(
            "https://imp.com/x",
            Some("https://other.org/"),
            RequestType::Script
        ))
        .blocked
    );
    // La excepción normal sigue anulando el bloqueo específico.
    let d = e.check_network(&req(
        "https://ads.com/x.js",
        Some("https://example.com/"),
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed);
}

#[test]
fn network_decision_reports_cosmetic_flags_for_page() {
    let e = engine_with(
        "@@||example.com^$elemhide\n\
         @@||sub.example.com^$generichide\n\
         @@||www.example.com^$specifichide\n",
    );
    let d = e.check_network(&req(
        "https://cdn.org/x.js",
        Some("https://example.com/"),
        RequestType::Script,
    ));
    assert!(d.elemhide && !d.generichide && !d.specifichide);
    let d = e.check_network(&req(
        "https://cdn.org/x.js",
        Some("https://sub.example.com/"),
        RequestType::Script,
    ));
    assert!(d.elemhide && d.generichide && !d.specifichide);
    let d = e.check_network(&req(
        "https://cdn.org/x.js",
        Some("https://www.example.com/"),
        RequestType::Script,
    ));
    // www.example.com también es subdominio de example.com (y de sub.example.com? no).
    assert!(d.elemhide && !d.generichide && d.specifichide);
    let d = e.check_network(&req(
        "https://cdn.org/x.js",
        Some("https://other.org/"),
        RequestType::Script,
    ));
    assert!(!d.elemhide && !d.generichide && !d.specifichide);
    // El filtro de flags no bloquea ni permite por sí solo.
    assert!(!d.blocked && !d.allowed);
}

#[test]
fn cosmetic_flags_filters_are_not_normal_allow_exceptions() {
    let e = engine_with(
        "||ads.com^\n\
         @@||ads.com^$elemhide\n\
         @@||ads.com^$generichide\n",
    );
    let d = e.check_network(&req("https://ads.com/x.js", None, RequestType::Script));
    assert!(d.blocked && !d.allowed);
    assert!(d.elemhide && d.generichide);
}

#[test]
fn exception_with_domain_option_limits_where_it_applies() {
    let e = engine_with(
        "||ads.com^\n\
         @@||ads.com^$script,domain=good.com|~bad.good.com\n",
    );
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://good.com/"),
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed);
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://sub.good.com/"),
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed);
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://bad.good.com/"),
        RequestType::Script,
    ));
    assert!(d.blocked && !d.allowed);
    // Sin document_url, $domain= no coincide: la excepción no aplica.
    let d = e.check_network(&req("https://ads.com/a.js", None, RequestType::Script));
    assert!(d.blocked && !d.allowed);
    // Tipo distinto: la excepción es sólo script.
    let d = e.check_network(&req(
        "https://ads.com/a.png",
        Some("https://good.com/"),
        RequestType::Image,
    ));
    assert!(d.blocked);
}

#[test]
fn important_exception_beats_important_block_and_normal_exception_does_not() {
    let e = engine_with(
        "||a.com^$important\n\
         ||b.com^$important\n\
         @@||a.com^\n\
         @@||b.com^$important\n\
         ||c.com^\n\
         @@||c.com^$important\n",
    );
    assert!(
        e.check_network(&req("https://a.com/x", None, RequestType::Script))
            .blocked
    );
    let d = e.check_network(&req("https://b.com/x", None, RequestType::Script));
    assert!(!d.blocked && d.allowed);
    // Excepción important sin bloqueo: allowed=true.
    let d = e.check_network(&req("https://c.com/x", None, RequestType::Script));
    assert!(!d.blocked && d.allowed);
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::Allow));
}

#[test]
fn exception_alone_marks_allowed_and_zero_blocks_means_not_allowed() {
    let e = engine_with("@@||ok.com^\n");
    let d = e.check_network(&req("https://ok.com/x", None, RequestType::Script));
    assert!(!d.blocked && d.allowed);
    let d = e.check_network(&req("https://other.com/x", None, RequestType::Script));
    assert!(!d.blocked && !d.allowed);
    assert!(d.matched.is_empty());
    assert_eq!(d, Default::default());
}

#[test]
fn third_party_exception_and_domain_combination() {
    let e = engine_with(
        "||ads.com^$third-party\n\
         @@||ads.com^$third-party,script,domain=trusted.com\n",
    );
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://trusted.com/"),
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed);
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://other.com/"),
        RequestType::Script,
    ));
    assert!(d.blocked);
    // Página en ads.com: no es third-party, el filtro de bloqueo no aplica.
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://www.ads.com/"),
        RequestType::Script,
    ));
    assert!(!d.blocked && !d.allowed);
}
