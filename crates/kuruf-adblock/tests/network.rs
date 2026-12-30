// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de filtros de red: sintaxis, anclas, opciones, terceros con PSL,
//! dominios, excepciones, prioridad e invalidación con `$badfilter`.

use kuruf_adblock::{FilterEngine, MatchKind, Request, RequestType};

fn engine_with(text: &str) -> FilterEngine {
    let mut e = FilterEngine::new();
    e.add_filter_list("test", text);
    e.finalize();
    e
}

fn check(e: &FilterEngine, url: &str, doc: Option<&str>, ty: RequestType) -> bool {
    e.check_network(&Request::new(url, doc, ty)).blocked
}

#[test]
fn basic_domain_anchor_and_subdomains() {
    let e = engine_with("||ads.example.com^\n");
    assert!(check(
        &e,
        "https://ads.example.com/banner.js",
        None,
        RequestType::Script
    ));
    assert!(check(
        &e,
        "https://sub.ads.example.com/banner.js",
        None,
        RequestType::Image
    ));
    assert!(check(
        &e,
        "http://ads.example.com:8080/x",
        None,
        RequestType::Other
    ));
    assert!(check(
        &e,
        "https://ads.example.com",
        None,
        RequestType::Other
    ));
    assert!(!check(
        &e,
        "https://example.com/ads.example.com.js",
        None,
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://notads.example.com/x",
        None,
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://ads.example.com.evil.org/x",
        None,
        RequestType::Script
    ));
}

#[test]
fn separator_class_and_percent() {
    let e = engine_with("||example.com^");
    assert!(check(&e, "https://example.com/x", None, RequestType::Other));
    assert!(check(
        &e,
        "https://example.com?x=1",
        None,
        RequestType::Other
    ));
    assert!(check(
        &e,
        "https://example.com#frag",
        None,
        RequestType::Other
    ));
    // '_' '-' '.' '%' y alfanuméricos NO son separadores.
    assert!(!check(
        &e,
        "https://example.com.evil.com/x",
        None,
        RequestType::Other
    ));
    assert!(!check(
        &e,
        "https://example.com_x/y",
        None,
        RequestType::Other
    ));
    assert!(!check(
        &e,
        "https://example.com-y/z",
        None,
        RequestType::Other
    ));
    assert!(!check(
        &e,
        "https://example.com%20/z",
        None,
        RequestType::Other
    ));
}

#[test]
fn wildcards_and_anchors() {
    let e = engine_with(
        "/ads/*.js\n\
         |https://exact.example.com/only|\n\
         ||example.org/path/*/end|\n\
         */tracking/pixel\n",
    );
    assert!(check(
        &e,
        "https://site.test/ads/banner.js",
        None,
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://site.test/ads/banner.css",
        None,
        RequestType::Script
    ));
    assert!(check(
        &e,
        "https://exact.example.com/only",
        None,
        RequestType::Other
    ));
    assert!(!check(
        &e,
        "https://exact.example.com/only/more",
        None,
        RequestType::Other
    ));
    assert!(check(
        &e,
        "https://example.org/path/a/end",
        None,
        RequestType::Other
    ));
    assert!(!check(
        &e,
        "https://example.org/path/a/end?x=1",
        None,
        RequestType::Other
    ));
    assert!(check(
        &e,
        "https://x.test/tracking/pixel?u=1",
        None,
        RequestType::Image
    ));
    // Ancla izquierda simple: prefijo.
    let prefix = engine_with("|https://exact.example.com/only");
    assert!(check(
        &prefix,
        "https://exact.example.com/only/more",
        None,
        RequestType::Other
    ));
    assert!(!check(
        &prefix,
        "https://x.test/?u=https://exact.example.com/only",
        None,
        RequestType::Other
    ));
    // "*" coincide con todo (y sólo si está presente).
    let star = engine_with("*\n");
    assert!(check(
        &star,
        "https://cualquier.cosa/x",
        None,
        RequestType::Other
    ));
    assert!(check(
        &star,
        "https://otra.cosa/y",
        None,
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://cualquier.cosa/x",
        None,
        RequestType::Other
    ));
}

#[test]
fn no_wildcard_filter_still_matches_substring_case_insensitive() {
    let e = engine_with("doubleclick.net");
    assert!(check(
        &e,
        "https://ad.DoubleClick.NET/pixel",
        None,
        RequestType::Image
    ));
    assert!(!check(&e, "https://example.com/", None, RequestType::Image));
    let e2 = engine_with("DoubleClick$match-case");
    assert!(check(
        &e2,
        "https://x.test/DoubleClick/a",
        None,
        RequestType::Script
    ));
    assert!(!check(
        &e2,
        "https://x.test/doubleclick/a",
        None,
        RequestType::Script
    ));
}

#[test]
fn regex_filters() {
    let e = engine_with(
        "/banner\\d+\\.js$/\n/badge\\d+/$script\n/MATCHCASE\\d/$match-case\n/[invalid/\n/a(?=b)/\n",
    );
    assert!(check(
        &e,
        "https://x.test/BANNER123.js",
        None,
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://x.test/banner.js",
        None,
        RequestType::Script
    ));
    // regex con opciones tras el '/' de cierre
    assert!(check(
        &e,
        "https://x.test/badge42",
        None,
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://x.test/badge42",
        None,
        RequestType::Image
    ));
    // $match-case en regex
    assert!(check(
        &e,
        "https://x.test/MATCHCASE9",
        None,
        RequestType::Other
    ));
    assert!(!check(
        &e,
        "https://x.test/matchcase9",
        None,
        RequestType::Other
    ));
    // regex inválida: error, sin pánico ni coincidencia
    let stats = e.stats();
    assert!(stats.lists[0].errors >= 1);
    assert!(!check(
        &e,
        "https://x.test/[invalid/",
        None,
        RequestType::Other
    ));
}

#[test]
fn regex_pattern_with_dollar_is_not_split() {
    // `/a$b/` no debe partirse en patrón `/a` + opción `b/`: es una regex.
    let e = engine_with("/a$b/\n");
    let s = e.stats();
    assert_eq!(s.lists[0].errors, 0);
    assert_eq!(s.lists[0].unsupported, 0);
    assert_eq!(s.lists[0].network, 1);
    assert!(!check(&e, "https://x.test/a$b/c", None, RequestType::Other));
    // Regex con `\$` literal y opciones tras el '/' de cierre.
    let e2 = engine_with("/x\\.test\\/a\\$b/$script\n");
    assert!(check(
        &e2,
        "https://x.test/a$b/c",
        None,
        RequestType::Script
    ));
    assert!(!check(
        &e2,
        "https://x.test/a$b/c",
        None,
        RequestType::Image
    ));
    // Un '$' dentro de una regex con opciones no confunde al separador.
    let e3 = engine_with("/^https?:\\/\\/[^\\/]+\\/a$/$script\n");
    assert!(check(&e3, "https://x.test/a", None, RequestType::Script));
    assert!(!check(&e3, "https://x.test/ab", None, RequestType::Script));
}

#[test]
fn request_type_options() {
    let e = engine_with(
        "||cdn.test^$script,image\n\
         ||css.test^$stylesheet\n\
         ||xhr.test^$xmlhttprequest\n\
         ||ping.test^$beacon\n\
         ||frame.test^$frame\n\
         ||media.test^$media\n\
         ||font.test^$font\n\
         ||ws.test^$websocket\n\
         ||obj.test^$object\n\
         ||all.test^$all\n",
    );
    assert!(check(&e, "https://cdn.test/a", None, RequestType::Script));
    assert!(check(&e, "https://cdn.test/a", None, RequestType::Image));
    assert!(!check(&e, "https://cdn.test/a", None, RequestType::Xhr));
    assert!(check(
        &e,
        "https://css.test/a",
        None,
        RequestType::Stylesheet
    ));
    assert!(!check(&e, "https://css.test/a", None, RequestType::Script));
    assert!(check(&e, "https://xhr.test/a", None, RequestType::Xhr));
    assert!(check(&e, "https://ping.test/a", None, RequestType::Ping));
    assert!(check(
        &e,
        "https://frame.test/a",
        None,
        RequestType::Subdocument
    ));
    assert!(!check(
        &e,
        "https://frame.test/a",
        None,
        RequestType::Document
    ));
    assert!(check(&e, "https://media.test/a", None, RequestType::Media));
    assert!(check(&e, "https://font.test/a", None, RequestType::Font));
    assert!(check(&e, "https://ws.test/a", None, RequestType::Websocket));
    assert!(check(&e, "https://obj.test/a", None, RequestType::Other));
    for t in [
        RequestType::Document,
        RequestType::Subdocument,
        RequestType::Stylesheet,
        RequestType::Script,
        RequestType::Image,
        RequestType::Font,
        RequestType::Media,
        RequestType::Xhr,
        RequestType::Websocket,
        RequestType::Ping,
        RequestType::Other,
    ] {
        assert!(
            check(&e, "https://all.test/a", None, t),
            "all no cubre {t:?}"
        );
    }
}

#[test]
fn request_type_helpers() {
    assert_eq!(RequestType::from_name("Document"), RequestType::Document);
    assert_eq!(RequestType::from_name("frame"), RequestType::Subdocument);
    assert_eq!(RequestType::from_name("css"), RequestType::Stylesheet);
    assert_eq!(RequestType::from_name("xmlhttprequest"), RequestType::Xhr);
    assert_eq!(RequestType::from_name("beacon"), RequestType::Ping);
    assert_eq!(RequestType::from_name("desconocido"), RequestType::Other);
    assert_eq!(
        RequestType::from_mime("text/html; charset=utf-8"),
        RequestType::Document
    );
    assert_eq!(RequestType::from_mime("text/css"), RequestType::Stylesheet);
    assert_eq!(
        RequestType::from_mime("application/javascript"),
        RequestType::Script
    );
    assert_eq!(RequestType::from_mime("image/png"), RequestType::Image);
    assert_eq!(RequestType::from_mime("font/woff2"), RequestType::Font);
    assert_eq!(RequestType::from_mime("video/mp4"), RequestType::Media);
    assert_eq!(RequestType::from_mime("audio/ogg"), RequestType::Media);
    assert_eq!(RequestType::from_mime("application/json"), RequestType::Xhr);
    assert_eq!(RequestType::from_mime("application/xml"), RequestType::Xhr);
    assert_eq!(RequestType::from_mime("text/plain"), RequestType::Xhr);
    assert_eq!(
        RequestType::from_mime("application/octet-stream"),
        RequestType::Other
    );
    assert_eq!(RequestType::Script.as_str(), "script");
    let r = Request::new("https://a.test/", None, RequestType::Script);
    assert_eq!(r.method, "GET");
}

#[test]
fn third_party_and_first_party_with_psl() {
    let e = engine_with(
        "||ads.test^$third-party\n\
         ||tracker.test^$first-party\n\
         ||cdn.test^$3p\n",
    );
    // Subdominios del mismo dominio registrable => first-party.
    assert!(!check(
        &e,
        "https://ads.test/a",
        Some("https://www.ads.test/"),
        RequestType::Script
    ));
    assert!(check(
        &e,
        "https://ads.test/a",
        Some("https://example.com/"),
        RequestType::Script
    ));
    // Sin document_url => first-party.
    assert!(!check(&e, "https://ads.test/a", None, RequestType::Script));
    // first-party: mismo eTLD+1 con subdominios distintos.
    assert!(check(
        &e,
        "https://tracker.test/a",
        Some("https://sub.tracker.test/"),
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://tracker.test/a",
        Some("https://other.org/"),
        RequestType::Script
    ));
    assert!(check(
        &e,
        "https://cdn.test/a",
        Some("https://site.org/"),
        RequestType::Script
    ));
    // PSL multinivel: dos hosts bajo co.uk distintos son third-party entre sí.
    let e2 = engine_with("||ads.co.uk^$third-party");
    assert!(check(
        &e2,
        "https://ads.co.uk/a",
        Some("https://shop.co.uk/"),
        RequestType::Script
    ));
    assert!(!check(
        &e2,
        "https://ads.co.uk/a",
        Some("https://www.ads.co.uk/"),
        RequestType::Script
    ));
    // PSL: github.io es un sufijo público; foo.github.io y bar.github.io son terceros.
    let e3 = engine_with("||foo.github.io^$third-party");
    assert!(check(
        &e3,
        "https://foo.github.io/a",
        Some("https://bar.github.io/"),
        RequestType::Script
    ));
    assert!(!check(
        &e3,
        "https://foo.github.io/a",
        Some("https://sub.foo.github.io/"),
        RequestType::Script
    ));
    // IPs y localhost: mismo host => first-party, distinto => third-party.
    let e4 = engine_with("||127.0.0.1^$third-party");
    assert!(!check(
        &e4,
        "http://127.0.0.1/a",
        Some("http://127.0.0.1:8080/"),
        RequestType::Script
    ));
    assert!(check(
        &e4,
        "http://127.0.0.1/a",
        Some("http://localhost:8080/"),
        RequestType::Script
    ));
    let e5 = engine_with("||localhost^$third-party");
    assert!(!check(
        &e5,
        "http://localhost/a",
        Some("http://localhost:3000/"),
        RequestType::Script
    ));
    assert!(check(
        &e5,
        "http://localhost/a",
        Some("https://example.com/"),
        RequestType::Script
    ));
}

#[test]
fn domain_option_matches_document_and_subdomains() {
    let e = engine_with(
        "||ads.test^$domain=example.com|~news.example.com\n\
         ||onlyneg.test^$domain=~example.com\n\
         ||wild.test^$domain=*\n",
    );
    assert!(check(
        &e,
        "https://ads.test/x",
        Some("https://example.com/page"),
        RequestType::Script
    ));
    assert!(check(
        &e,
        "https://ads.test/x",
        Some("https://shop.example.com/"),
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://ads.test/x",
        Some("https://news.example.com/"),
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://ads.test/x",
        Some("https://other.com/"),
        RequestType::Script
    ));
    // $domain= no coincide si no hay document_url.
    assert!(!check(&e, "https://ads.test/x", None, RequestType::Script));
    // Sólo negativos: todos menos esos.
    assert!(check(
        &e,
        "https://onlyneg.test/x",
        Some("https://other.com/"),
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://onlyneg.test/x",
        Some("https://example.com/"),
        RequestType::Script
    ));
    // ~example.com excluye también sus subdominios.
    assert!(!check(
        &e,
        "https://onlyneg.test/x",
        Some("https://sub.example.com/"),
        RequestType::Script
    ));
    // * = cualquiera (con document_url).
    assert!(check(
        &e,
        "https://wild.test/x",
        Some("https://loquesea.org/"),
        RequestType::Script
    ));
}

#[test]
fn domain_option_with_from_alias_and_tld_boundary() {
    let e = engine_with("||ads.test^$from=notexample.com|example.com");
    assert!(check(
        &e,
        "https://ads.test/x",
        Some("https://example.com/"),
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://ads.test/x",
        Some("https://notexample.com.evil.org/"),
        RequestType::Script
    ));
    let e2 = engine_with("||ads.test^$domain=badexample.com");
    assert!(!check(
        &e2,
        "https://ads.test/x",
        Some("https://example.com/"),
        RequestType::Script
    ));
    assert!(check(
        &e2,
        "https://ads.test/x",
        Some("https://badexample.com/"),
        RequestType::Script
    ));
}

#[test]
fn denyallow_blocks_filter_for_matching_request_hosts() {
    let e = engine_with("||ads.test^$domain=example.com,denyallow=good.ads.test|otro.org\n");
    assert!(!check(
        &e,
        "https://good.ads.test/x",
        Some("https://example.com/"),
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://sub.good.ads.test/x",
        Some("https://example.com/"),
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://otro.org/x",
        Some("https://example.com/"),
        RequestType::Script
    ));
    assert!(check(
        &e,
        "https://ads.test/x",
        Some("https://example.com/"),
        RequestType::Script
    ));
    // denyallow no anula la restricción de $domain=.
    assert!(!check(
        &e,
        "https://ads.test/x",
        Some("https://otro.org/"),
        RequestType::Script
    ));
}

#[test]
fn exceptions_allow_and_matched_contents() {
    let e = engine_with(
        "||ads.test^\n\
         @@||ads.test/ok.js$script\n",
    );
    let blocked = e.check_network(&Request::new(
        "https://ads.test/bad.js",
        Some("https://site.test/"),
        RequestType::Script,
    ));
    assert!(blocked.blocked && !blocked.allowed);
    assert!(blocked
        .matched
        .iter()
        .any(|m| m.kind == MatchKind::Block && m.text == "||ads.test^"));

    let allowed = e.check_network(&Request::new(
        "https://ads.test/ok.js",
        Some("https://site.test/"),
        RequestType::Script,
    ));
    assert!(!allowed.blocked && allowed.allowed && allowed.redirect.is_none());
    assert!(allowed
        .matched
        .iter()
        .any(|m| m.kind == MatchKind::Allow && m.text.starts_with("@@")));
    assert!(allowed.matched.iter().any(|m| m.kind == MatchKind::Block));
    // La excepción es sólo para script: como imagen sigue bloqueada.
    assert!(check(
        &e,
        "https://ads.test/ok.js",
        Some("https://site.test/"),
        RequestType::Image
    ));
}

#[test]
fn important_precedence() {
    let e = engine_with(
        "||imp.test^$important\n\
         @@||imp.test^\n\
         ||normal.test^\n\
         @@||normal.test^\n\
         ||allowimp.test^\n\
         @@||allowimp.test^$important\n\
         ||both.test^$important\n\
         @@||both.test^$important\n\
         ||redir.test^$redirect=noopjs\n\
         @@||redir.test^\n",
    );
    // Bloqueo important gana a excepción normal.
    let d = e.check_network(&Request::new(
        "https://imp.test/a",
        None,
        RequestType::Script,
    ));
    assert!(d.blocked && !d.allowed);
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::Allow));
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::Block));
    // Excepción normal anula bloqueo normal.
    let d = e.check_network(&Request::new(
        "https://normal.test/a",
        None,
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed);
    // Excepción important gana a bloqueo normal.
    let d = e.check_network(&Request::new(
        "https://allowimp.test/a",
        None,
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed);
    // Excepción important gana a bloqueo important.
    let d = e.check_network(&Request::new(
        "https://both.test/a",
        None,
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed);
    // Una excepción que anula el bloqueo también anula la redirección.
    let d = e.check_network(&Request::new(
        "https://redir.test/a",
        None,
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed && d.redirect.is_none());
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::Redirect));
}

#[test]
fn badfilter_disables_identical_filter_across_lists() {
    let mut e = FilterEngine::new();
    e.add_filter_list(
        "a",
        "||ads.test^$script\n||keep.test^\n||opt.test^$script,image\n",
    );
    assert!(check(
        &e,
        "https://ads.test/a.js",
        None,
        RequestType::Script
    ));
    // El badfilter puede estar en otra lista y con las opciones en otro orden.
    let stats = e.add_filter_list(
        "b",
        "||ads.test^$badfilter,script\n||opt.test^$image,script,badfilter\n",
    );
    assert_eq!(stats.unsupported, 0);
    assert_eq!(stats.badfilters, 0);
    assert!(!check(
        &e,
        "https://ads.test/a.js",
        None,
        RequestType::Script
    ));
    assert!(check(
        &e,
        "https://keep.test/a.js",
        None,
        RequestType::Script
    ));
    assert!(!check(
        &e,
        "https://opt.test/a.js",
        None,
        RequestType::Script
    ));
    // Un badfilter no desactiva filtros con opciones distintas.
    let mut e2 = FilterEngine::new();
    e2.add_filter_list("a", "||ads.test^\n||ads.test^$script\n");
    e2.add_filter_list("b", "||ads.test^$badfilter\n");
    assert!(check(&e2, "https://ads.test/a", None, RequestType::Script));
    assert!(!check(&e2, "https://ads.test/a", None, RequestType::Image));
    // Al quitar la lista del badfilter, el filtro vuelve.
    assert!(e2.remove_filter_list("b"));
    assert!(check(&e2, "https://ads.test/a", None, RequestType::Script));
}

#[test]
fn badfilter_for_exceptions() {
    let mut e = FilterEngine::new();
    e.add_filter_list("a", "||ads.test^\n@@||ads.test/ok^\n");
    assert!(!check(
        &e,
        "https://ads.test/ok/x",
        None,
        RequestType::Script
    ));
    e.add_filter_list("b", "@@||ads.test/ok^$badfilter");
    assert!(check(
        &e,
        "https://ads.test/ok/x",
        None,
        RequestType::Script
    ));
}

#[test]
fn unsupported_and_malformed_lines_are_counted_not_fatal() {
    let list = "\
! comentario
# otro comentario
[Adblock Plus 2.0]
||ok.test^
||ads.test^$cookie
||ads.test^$csp
||ads.test^$header=x
||ads.test^$permissions=foo
||ads.test^$popup
||ads.test^$method=get
||ads.test^$to=foo
||ads.test^$inline-script
||ads.test^$uritransform
||ads.test^$replace=foo
||ads.test^$removeheader=x
||ads.test^$removeparam=~foo
||ads.test^$unknownoption
||ads.test^$domain=
/bad[regex/
$script
||
||empty.test^$
";
    let mut e = FilterEngine::new();
    let stats = e.add_filter_list("t", list);
    assert_eq!(stats.unsupported, 13, "unsupported: {stats:?}");
    assert_eq!(stats.badfilters, 3, "badfilters: {stats:?}");
    assert_eq!(stats.errors, 1, "errors: {stats:?}");
    assert_eq!(stats.network, 2, "network: {stats:?}");
    assert!(check(&e, "https://ok.test/x", None, RequestType::Other));
    assert!(!check(&e, "https://ads.test/x", None, RequestType::Other));
}

#[test]
fn stats_and_list_management() {
    let mut e = FilterEngine::new();
    let stats = e.add_filter_list(
        "list1",
        "! cabecera\n\
         ||ads.test^\n\
         @@||ok.test^\n\
         example.com##.ad\n\
         example.com#@#.ad\n\
         ##+js(nowebrtc)\n\
         example.com##^script:has-text(x)\n",
    );
    assert_eq!(stats.list_id, "list1");
    assert_eq!(stats.lines, 7);
    assert_eq!(stats.network, 1);
    assert_eq!(stats.exceptions, 1);
    assert_eq!(stats.cosmetic, 1);
    assert_eq!(stats.cosmetic_exceptions, 1);
    assert_eq!(stats.scriptlets, 1);
    assert_eq!(stats.html_filters, 1);
    assert_eq!(stats.badfilters, 0);
    assert_eq!(stats.unsupported, 0);
    assert_eq!(stats.errors, 0);

    e.add_filter_list("list2", "||two.test^");
    assert_eq!(e.list_ids(), vec!["list1".to_string(), "list2".to_string()]);
    let es = e.stats();
    assert_eq!(es.lists.len(), 2);
    assert_eq!(es.network_filters, 3);
    assert_eq!(es.cosmetic_filters, 1);
    assert_eq!(es.scriptlet_filters, 1);
    assert_eq!(es.html_filters, 1);

    // Reemplazo de lista existente (mantiene posición y no duplica).
    let st = e.add_filter_list("list1", "||only.test^");
    assert_eq!(st.network, 1);
    assert_eq!(e.list_ids(), vec!["list1".to_string(), "list2".to_string()]);
    assert!(!check(&e, "https://ads.test/x", None, RequestType::Script));
    assert!(check(&e, "https://only.test/x", None, RequestType::Script));
    assert_eq!(e.stats().network_filters, 2);

    assert!(!e.remove_filter_list("no-existe"));
    assert!(e.remove_filter_list("list2"));
    assert_eq!(e.list_ids(), vec!["list1".to_string()]);
    assert!(!check(&e, "https://two.test/x", None, RequestType::Script));
    // finalize es idempotente.
    e.finalize();
    e.finalize();
    assert!(check(&e, "https://only.test/x", None, RequestType::Script));
}

#[test]
fn add_filter_list_is_queryable_without_finalize() {
    let mut e = FilterEngine::new();
    e.add_filter_list("x", "||a.test^");
    assert!(check(&e, "https://a.test/x", None, RequestType::Script));
    e.add_filter_list("y", "||b.test^");
    assert!(check(&e, "https://b.test/x", None, RequestType::Script));
    e.remove_filter_list("x");
    assert!(!check(&e, "https://a.test/x", None, RequestType::Script));
    assert!(check(&e, "https://b.test/x", None, RequestType::Script));
}

#[test]
fn empty_list_and_empty_url_do_not_panic() {
    let mut e = FilterEngine::new();
    let st = e.add_filter_list("empty", "");
    assert_eq!(st.lines, 0);
    assert_eq!(st.network, 0);
    assert!(
        !e.check_network(&Request::new("", None, RequestType::Other))
            .blocked
    );
    let e2 = engine_with("||a.test^\n@@||a.test^");
    // URL inválida: no explota; patrones triviales pueden casar.
    let d = e2.check_network(&Request::new("no es una url", None, RequestType::Other));
    assert!(!d.blocked);
    let d = e2.check_network(&Request::new(
        "https://[malformed",
        Some(":::"),
        RequestType::Script,
    ));
    assert!(!d.blocked);
}
