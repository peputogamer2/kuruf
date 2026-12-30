// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de filtros cosméticos: ocultación, procedurales, HTML y flags de página.

use kuruf_adblock::{CosmeticResult, FilterEngine};
use std::process::Command;

fn engine_with(text: &str) -> FilterEngine {
    let mut e = FilterEngine::new();
    e.add_filter_list("test", text);
    e.finalize();
    e
}

fn keys(res: &CosmeticResult) -> Vec<&str> {
    res.hide_selectors.iter().map(|s| s.as_str()).collect()
}

fn node_check(js: &str) -> Option<bool> {
    let out = Command::new("node").arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let path = std::env::temp_dir().join(format!(
        "kuruf-cosmetic-check-{}-{}.js",
        std::process::id(),
        js.len()
    ));
    std::fs::write(&path, js).ok()?;
    let res = Command::new("node")
        .arg("--check")
        .arg(&path)
        .output()
        .ok()?;
    let _ = std::fs::remove_file(&path);
    Some(res.status.success())
}

#[test]
fn basic_domain_matching_and_negatives() {
    let e = engine_with(
        "##.generic\n\
         example.com##.specific\n\
         sub.example.com##.only-sub\n\
         example.com,~news.example.com##.conditional\n\
         ~excluded.com##.negated-only\n",
    );
    let r = e.cosmetic_for("https://example.com/page");
    assert_eq!(
        keys(&r),
        vec![".generic", ".specific", ".conditional", ".negated-only"]
    );
    assert_eq!(
        r.css,
        ".generic, .specific, .conditional, .negated-only { display: none !important; }"
    );
    assert_eq!(r.counts.hide, 4);
    assert!(!r.elemhide && !r.generichide && !r.specifichide);

    // Subdominios heredan las reglas del dominio padre.
    let r = e.cosmetic_for("https://www.example.com/page");
    assert_eq!(
        keys(&r),
        vec![".generic", ".specific", ".conditional", ".negated-only"]
    );
    // Y también las suyas propias.
    let r = e.cosmetic_for("https://sub.example.com/page");
    assert_eq!(
        keys(&r),
        vec![
            ".generic",
            ".specific",
            ".only-sub",
            ".conditional",
            ".negated-only"
        ]
    );
    // Exclusión con ~.
    let r = e.cosmetic_for("https://news.example.com/page");
    assert_eq!(keys(&r), vec![".generic", ".specific", ".negated-only"]);
    // Dominio excluido en regla genérica con sólo negativos.
    let r = e.cosmetic_for("https://excluded.com/page");
    assert_eq!(keys(&r), vec![".generic"]);
    assert!(!r.hide_selectors.contains(&".negated-only".to_string()));
    // Dominio distinto que sólo comparte sufijo textual no casa.
    let r = e.cosmetic_for("https://notexample.com/page");
    assert_eq!(keys(&r), vec![".generic", ".negated-only"]);
}

#[test]
fn only_negatives_rule_is_generic_and_domain_subdomains() {
    let e = engine_with("~example.com##.not-on-example\n");
    // example.com y subdominios quedan excluidos.
    assert!(e
        .cosmetic_for("https://example.com/")
        .hide_selectors
        .is_empty());
    assert!(e
        .cosmetic_for("https://www.example.com/")
        .hide_selectors
        .is_empty());
    assert_eq!(
        e.cosmetic_for("https://other.com/").hide_selectors,
        vec![".not-on-example".to_string()]
    );
}

#[test]
fn procedural_detection_and_not_has_native() {
    let e = engine_with(
        "##div:has(> img)\n\
         ##div:has-text(Sponsored)\n\
         #?#.item:contains(ad)\n\
         example.com##.banner:upward(2)\n\
         ##.x:matches-css(display: block)\n\
         ##.y:matches-attr(data-ad=/1/)\n\
         ##.z:min-text-length(20)\n\
         ##:xpath(//div[@id='ad'])\n",
    );
    let r = e.cosmetic_for("https://example.com/");
    // :has( nativo NO es procedural.
    assert_eq!(keys(&r), vec!["div:has(> img)"]);
    assert_eq!(r.hide_selectors, vec!["div:has(> img)".to_string()]);
    for expected in [
        "div:has-text(Sponsored)",
        ".item:contains(ad)",
        ".banner:upward(2)",
        ".x:matches-css(display: block)",
        ".y:matches-attr(data-ad=/1/)",
        ".z:min-text-length(20)",
        ":xpath(//div[@id='ad'])",
    ] {
        assert!(
            r.procedural_selectors.iter().any(|s| s == expected),
            "falta procedural {expected}: {:?}",
            r.procedural_selectors
        );
    }
    assert_eq!(r.procedural_selectors.len(), 7);
    assert_eq!(r.counts.procedural, 7);
    assert!(!r.js.is_empty());
    assert!(r.js.contains("div:has-text(Sponsored)"));
    // El runtime debe ser JS válido.
    if let Some(ok) = node_check(&r.js) {
        assert!(ok, "runtime procedural con JS inválido");
    }
}

#[test]
fn css_skips_unsafe_selectors_and_dedupes() {
    let mut e = FilterEngine::new();
    e.add_filter_list("a", "##.ad\n##.ad\n##.bad{color:red}\n##.bad2}\n");
    e.add_filter_list("b", "##.ad\n##.other\n");
    let r = e.cosmetic_for("https://site.test/");
    assert_eq!(
        r.hide_selectors,
        vec![".ad".to_string(), ".other".to_string()]
    );
    assert_eq!(r.css, ".ad, .other { display: none !important; }");
    assert_eq!(r.counts.hide, 2);
}

#[test]
fn selector_exceptions_remove_specific_and_generic_rules() {
    let e = engine_with(
        "##.ad\n\
         example.com##.banner\n\
         example.com#@#.ad\n\
         www.example.com#@#.banner\n",
    );
    // En example.com se elimina .ad (excepción específica de dominio sobre regla genérica).
    let r = e.cosmetic_for("https://example.com/");
    assert_eq!(r.hide_selectors, vec![".banner".to_string()]);
    assert_eq!(r.counts.exceptions_applied, 1);
    // En www.example.com además se elimina .banner por la excepción del subdominio.
    let r = e.cosmetic_for("https://www.example.com/");
    assert!(r.hide_selectors.is_empty());
    assert_eq!(r.counts.exceptions_applied, 2);
    // En otro dominio no hay excepciones.
    let r = e.cosmetic_for("https://other.com/");
    assert_eq!(r.hide_selectors, vec![".ad".to_string()]);
    assert_eq!(r.counts.exceptions_applied, 0);
    // Excepción genérica (#@# sin dominio) afecta a todos.
    let e2 = engine_with("##.ad\nexample.com##.ad\n#@#.ad\n");
    assert!(e2
        .cosmetic_for("https://example.com/")
        .hide_selectors
        .is_empty());
    assert!(e2
        .cosmetic_for("https://other.com/")
        .hide_selectors
        .is_empty());
}

#[test]
fn procedural_selector_exception_removes_procedural() {
    let e = engine_with(
        "##div:has-text(ads)\n\
         example.com#@#div:has-text(ads)\n",
    );
    let r = e.cosmetic_for("https://example.com/");
    assert!(r.procedural_selectors.is_empty());
    assert!(r.js.is_empty());
    assert_eq!(r.counts.exceptions_applied, 1);
    let r = e.cosmetic_for("https://other.com/");
    assert_eq!(r.procedural_selectors.len(), 1);
    assert!(!r.js.is_empty());
}

#[test]
fn generichide_disables_generic_rules_only() {
    let e = engine_with(
        "##.generic\n\
         ##div:has-text(gen)\n\
         ##+js(nowebrtc)\n\
         ##^div.gen-html\n\
         example.com##.specific\n\
         example.com##div:has-text(spec)\n\
         example.com##+js(set-constant, foo, true)\n\
         example.com##^script.spec-html\n\
         @@||example.com^$generichide\n",
    );
    let r = e.cosmetic_for("https://example.com/");
    assert!(r.generichide);
    assert!(!r.elemhide);
    assert_eq!(r.hide_selectors, vec![".specific".to_string()]);
    assert_eq!(
        r.procedural_selectors,
        vec!["div:has-text(spec)".to_string()]
    );
    assert_eq!(r.scriptlets.len(), 1);
    assert_eq!(r.scriptlets[0].name, "set-constant");
    assert_eq!(r.html_filters.len(), 1);
    assert_eq!(r.html_filters[0].selector, "script.spec-html");
    assert!(r.html_filters[0].specific);
    // En un subdominio también aplica la excepción de página.
    let r = e.cosmetic_for("https://www.example.com/");
    assert!(r.generichide);
    assert_eq!(r.hide_selectors, vec![".specific".to_string()]);
    // En otro dominio nada se desactiva.
    let r = e.cosmetic_for("https://other.com/");
    assert!(!r.generichide);
    assert!(r.hide_selectors.contains(&".generic".to_string()));
    assert!(r.scriptlets.iter().any(|s| s.name == "nowebrtc"));
    assert!(r
        .html_filters
        .iter()
        .any(|h| !h.specific && h.selector == "div.gen-html"));
}

#[test]
fn specifichide_disables_specific_rules_only() {
    let e = engine_with(
        "##.generic\n\
         example.com##.specific\n\
         example.com##+js(nowebrtc)\n\
         ##+js(set-cookie, x=1)\n\
         example.com##^script.spec\n\
         ##^div.gen\n\
         @@||example.com^$specifichide\n",
    );
    let r = e.cosmetic_for("https://example.com/");
    assert!(r.specifichide && !r.generichide);
    assert_eq!(r.hide_selectors, vec![".generic".to_string()]);
    assert_eq!(r.scriptlets.len(), 1);
    assert_eq!(r.scriptlets[0].name, "set-cookie");
    assert_eq!(r.html_filters.len(), 1);
    assert!(!r.html_filters[0].specific);
    assert_eq!(r.html_filters[0].selector, "div.gen");
}

#[test]
fn elemhide_empties_everything_including_html() {
    let e = engine_with(
        "##.generic\n\
         example.com##.specific\n\
         example.com##div:has-text(x)\n\
         example.com##+js(nowebrtc)\n\
         example.com##^script\n\
         @@||example.com^$elemhide\n",
    );
    let r = e.cosmetic_for("https://example.com/");
    assert!(r.elemhide);
    assert!(r.hide_selectors.is_empty());
    assert!(r.css.is_empty());
    assert!(r.procedural_selectors.is_empty());
    assert!(r.scriptlets.is_empty());
    assert!(r.unknown_scriptlets.is_empty());
    assert!(r.html_filters.is_empty());
    assert!(r.js.is_empty());
    assert_eq!(r.counts, Default::default());
    // En otro dominio sí se aplica todo.
    let r = e.cosmetic_for("https://other.com/");
    assert!(!r.elemhide);
    assert!(r.hide_selectors.contains(&".generic".to_string()));
}

#[test]
fn page_flags_use_document_request_with_domain_option() {
    // La excepción con $domain= se evalúa con la página como documento.
    let e = engine_with(
        "##.generic\n\
         @@||example.com^$generichide,domain=example.com\n",
    );
    assert!(e.cosmetic_for("https://example.com/path").generichide);
    assert!(e.cosmetic_for("https://sub.example.com/path").generichide);
    assert!(!e.cosmetic_for("https://example.org/path").generichide);
    assert!(!e.cosmetic_for("https://other.com/path").generichide);
    // El patrón de la excepción debe casar con la URL de la página.
    let e2 = engine_with("##.generic\n@@||other.com^$generichide\n");
    assert!(!e2.cosmetic_for("https://example.com/").generichide);
    // Compruébalo también en check_network (flags en la decisión).
    let mut e3 = FilterEngine::new();
    e3.add_filter_list(
        "t",
        "@@||example.com^$generichide,domain=example.com\n@@||example.com^$specifichide\n@@||example.com^$elemhide\n",
    );
    let d = e3.check_network(&kuruf_adblock::Request::new(
        "https://cdn.test/a.js",
        Some("https://example.com/page"),
        kuruf_adblock::RequestType::Script,
    ));
    assert!(d.generichide && d.specifichide && d.elemhide);
    assert!(!d.trusted_site);
}

#[test]
fn document_exception_disables_cosmetics() {
    let e = engine_with(
        "##.generic\n\
         example.com##.specific\n\
         example.com##+js(nowebrtc)\n\
         @@||example.com^$document\n",
    );
    let r = e.cosmetic_for("https://example.com/page");
    assert!(r.hide_selectors.is_empty());
    assert!(r.scriptlets.is_empty());
    assert!(r.html_filters.is_empty());
    assert!(r.js.is_empty());
    assert_eq!(r.counts, Default::default());
    // En otro dominio la cosmética sigue activa.
    let r = e.cosmetic_for("https://other.com/");
    assert!(r.hide_selectors.contains(&".generic".to_string()));
}

#[test]
fn html_filters_active_with_specific_flag() {
    let e = engine_with(
        "example.com##^script:has-text(ads)\n\
         ##^div.ad-slot\n\
         ~excluded.com##^aside.promo\n",
    );
    let r = e.cosmetic_for("https://example.com/");
    assert_eq!(r.html_filters.len(), 3);
    let spec = r.html_filters.iter().find(|h| h.specific).unwrap();
    assert_eq!(spec.selector, "script:has-text(ads)");
    assert_eq!(spec.raw, "example.com##^script:has-text(ads)");
    let generic = r
        .html_filters
        .iter()
        .find(|h| h.selector == "div.ad-slot")
        .unwrap();
    assert!(!generic.specific);
    assert_eq!(generic.raw, "##^div.ad-slot");
    assert_eq!(r.counts.html, 3);
    let r = e.cosmetic_for("https://excluded.com/");
    assert!(r.html_filters.iter().all(|h| h.selector != "aside.promo"));
}

#[test]
fn runtime_js_escapes_script_end_tags() {
    let e = engine_with("##div:has-text(</script><script>alert(1)</script>)\n");
    let r = e.cosmetic_for("https://example.com/");
    assert_eq!(r.procedural_selectors.len(), 1);
    assert!(!r.js.contains("</script>"));
    assert!(!r.js.contains("<script>"));
    assert!(r.js.contains("\\u003c/script"));
    if let Some(ok) = node_check(&r.js) {
        assert!(ok, "el runtime con el selector escapado debe ser JS válido");
    }
}

#[test]
fn invalid_url_returns_empty_default() {
    let e = engine_with("##.ad\n@@*$elemhide\n");
    assert_eq!(
        e.cosmetic_for("esto no es una url"),
        CosmeticResult::default()
    );
    assert_eq!(e.cosmetic_for(""), CosmeticResult::default());
    // Una excepción de página con patrón * también aplica a about:blank.
    assert!(e.cosmetic_for("about:blank").elemhide);
    // URL válida sin host: sólo reglas genéricas (sin excepciones de página).
    let e2 = engine_with("##.ad\nexample.com##.specific\n");
    let r = e2.cosmetic_for("about:blank");
    assert_eq!(r.hide_selectors, vec![".ad".to_string()]);
}
