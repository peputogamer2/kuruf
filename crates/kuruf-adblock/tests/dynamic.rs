// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de la matriz dinámica (`DynamicMatrix`, `DynamicRule`) y de su
//! integración en `FilterEngine` (precedencia, hilos).

use kuruf_adblock::{
    DynamicAction, DynamicMatrix, DynamicRule, DynamicType, FilterEngine, MatchKind, Request,
    RequestType,
};
use std::sync::Arc;
use std::thread;

fn rule(
    from: Option<&str>,
    to: Option<&str>,
    kind: DynamicType,
    action: DynamicAction,
) -> DynamicRule {
    DynamicRule {
        from: from.map(|s| s.to_string()),
        to: to.map(|s| s.to_string()),
        kind,
        action,
    }
}

fn req<'a>(url: &'a str, doc: Option<&'a str>, ty: RequestType) -> Request<'a> {
    Request::new(url, doc, ty)
}

#[test]
fn dynamic_type_mapping() {
    assert_eq!(
        DynamicType::from_request_type(RequestType::Image),
        DynamicType::Image
    );
    assert_eq!(
        DynamicType::from_request_type(RequestType::Media),
        DynamicType::Media
    );
    assert_eq!(
        DynamicType::from_request_type(RequestType::Stylesheet),
        DynamicType::Stylesheet
    );
    assert_eq!(
        DynamicType::from_request_type(RequestType::Script),
        DynamicType::Script
    );
    assert_eq!(
        DynamicType::from_request_type(RequestType::Xhr),
        DynamicType::Xhr
    );
    assert_eq!(
        DynamicType::from_request_type(RequestType::Ping),
        DynamicType::Xhr
    );
    assert_eq!(
        DynamicType::from_request_type(RequestType::Document),
        DynamicType::Frame
    );
    assert_eq!(
        DynamicType::from_request_type(RequestType::Subdocument),
        DynamicType::Frame
    );
    assert_eq!(
        DynamicType::from_request_type(RequestType::Font),
        DynamicType::Other
    );
    assert_eq!(
        DynamicType::from_request_type(RequestType::Websocket),
        DynamicType::Other
    );
    assert_eq!(
        DynamicType::from_request_type(RequestType::Other),
        DynamicType::Other
    );
    assert_eq!(DynamicType::Image.as_str(), "image");
    assert_eq!(DynamicType::All.as_str(), "*");
    assert_eq!(DynamicAction::Allow.as_str(), "allow");
    assert_eq!(DynamicAction::Block.as_str(), "block");
    assert_eq!(DynamicAction::Noop.as_str(), "noop");
}

#[test]
fn display_and_parse_roundtrip() {
    let cases = [
        (
            rule(None, None, DynamicType::All, DynamicAction::Block),
            "* * * block",
        ),
        (
            rule(
                Some("example.com"),
                Some("ads.com"),
                DynamicType::Script,
                DynamicAction::Block,
            ),
            "example.com ads.com script block",
        ),
        (
            rule(
                Some("sub.example.com"),
                None,
                DynamicType::Image,
                DynamicAction::Allow,
            ),
            "sub.example.com * image allow",
        ),
        (
            rule(
                None,
                Some("tracker.org"),
                DynamicType::Xhr,
                DynamicAction::Noop,
            ),
            "* tracker.org xhr noop",
        ),
        (
            rule(None, None, DynamicType::Frame, DynamicAction::Block),
            "* * frame block",
        ),
    ];
    for (r, text) in cases {
        assert_eq!(r.to_string(), text);
        let parsed: DynamicRule = text.parse().unwrap();
        assert_eq!(parsed, r);
    }
    // Prefijos from=/to= y mayúsculas.
    let parsed: DynamicRule = "from=Example.COM to=Ads.Example.NET SCRIPT ALLOW"
        .parse()
        .unwrap();
    assert_eq!(
        parsed,
        rule(
            Some("example.com"),
            Some("ads.example.net"),
            DynamicType::Script,
            DynamicAction::Allow
        )
    );
}

#[test]
fn parse_errors_for_bad_lines() {
    for bad in [
        "",
        "* * *",
        "* * * block extra",
        "* * video block",
        "* * script permit",
        "a/b * script block",
    ] {
        assert!(bad.parse::<DynamicRule>().is_err(), "debió fallar: {bad:?}");
    }
}

#[test]
fn matrix_set_get_remove_and_rules() {
    let mut m = DynamicMatrix::new();
    assert!(m.is_empty());
    assert_eq!(m.len(), 0);
    assert_eq!(
        m.action_for("example.com", "ads.com", DynamicType::Script),
        None
    );

    let r1 = rule(
        Some("example.com"),
        Some("ads.com"),
        DynamicType::Script,
        DynamicAction::Block,
    );
    assert_eq!(m.set(r1.clone()), None);
    assert_eq!(m.len(), 1);
    assert!(!m.is_empty());
    assert_eq!(m.get(&r1), Some(DynamicAction::Block));
    // set en la misma celda reemplaza la acción y devuelve la anterior.
    let r2 = rule(
        Some("example.com"),
        Some("ads.com"),
        DynamicType::Script,
        DynamicAction::Allow,
    );
    assert_eq!(m.set(r2.clone()), Some(DynamicAction::Block));
    assert_eq!(m.len(), 1);
    assert_eq!(m.get(&r2), Some(DynamicAction::Allow));
    // get con la regla antigua devuelve la acción actual de la celda.
    assert_eq!(m.get(&r1), Some(DynamicAction::Allow));

    // Quitar la celda (aunque la acción de la regla consultada difiera).
    assert_eq!(m.remove(&r1), Some(DynamicAction::Allow));
    assert_eq!(m.len(), 0);
    assert_eq!(m.remove(&r2), None);

    // Otra celda distinta (tipo distinto) coexiste.
    let r3 = rule(
        Some("example.com"),
        Some("ads.com"),
        DynamicType::All,
        DynamicAction::Noop,
    );
    let r4 = rule(
        Some("example.com"),
        Some("ads.com"),
        DynamicType::Image,
        DynamicAction::Block,
    );
    m.set(r3.clone());
    m.set(r4.clone());
    assert_eq!(m.len(), 2);
    let rules = m.rules();
    assert_eq!(rules.len(), 2);
    assert!(rules.contains(&r3));
    assert!(rules.contains(&r4));
    m.set(r3.clone());
    assert_eq!(m.len(), 2);
}

#[test]
fn matrix_parse_rules_and_comments() {
    let mut m = DynamicMatrix::new();
    let text = "\
! comentario
# otro comentario

example.com * script block
* ads.com image allow
linea invalida
* * script block
* * video block
";
    let res = m.parse_rules(text);
    assert_eq!(res.len(), 5);
    assert!(res[0].is_ok());
    assert!(res[1].is_ok());
    assert!(res[2].is_err());
    assert!(res[3].is_ok());
    assert!(res[4].is_err());
    assert_eq!(m.len(), 3);
}

#[test]
fn action_for_matches_subdomains_and_wildcards() {
    let mut m = DynamicMatrix::new();
    m.set(rule(
        Some("example.com"),
        Some("ads.com"),
        DynamicType::Script,
        DynamicAction::Block,
    ));
    assert_eq!(
        m.action_for("example.com", "ads.com", DynamicType::Script),
        Some(DynamicAction::Block)
    );
    assert_eq!(
        m.action_for("sub.example.com", "cdn.ads.com", DynamicType::Script),
        Some(DynamicAction::Block)
    );
    assert_eq!(
        m.evaluate("example.com", "ads.com", DynamicType::Script),
        Some(DynamicAction::Block)
    );
    assert_eq!(
        m.action_for("other.com", "ads.com", DynamicType::Script),
        None
    );
    assert_eq!(
        m.action_for("example.com", "other.com", DynamicType::Script),
        None
    );
    assert_eq!(
        m.action_for("notexample.com", "ads.com", DynamicType::Script),
        None
    );
    assert_eq!(
        m.action_for("example.com", "ads.com", DynamicType::Image),
        None
    );
    // Caso: host en mayúsculas y con puerto.
    assert_eq!(
        m.action_for("EXAMPLE.COM", "ADS.COM:443", DynamicType::Script),
        Some(DynamicAction::Block)
    );
    // Comodines *.
    m.set(rule(None, None, DynamicType::All, DynamicAction::Block));
    assert_eq!(
        m.action_for("cualquiera.org", "otro.net", DynamicType::Media),
        Some(DynamicAction::Block)
    );
    assert_eq!(
        m.action_for("", "otro.net", DynamicType::Media),
        Some(DynamicAction::Block)
    );
}

#[test]
fn precedence_by_specificity_and_tiebreaks() {
    // Regla general Block vs específica Allow de from más largo.
    let mut m = DynamicMatrix::new();
    m.set(rule(None, None, DynamicType::All, DynamicAction::Block));
    m.set(rule(
        Some("example.com"),
        None,
        DynamicType::All,
        DynamicAction::Allow,
    ));
    assert_eq!(
        m.action_for("sub.example.com", "x.org", DynamicType::Script),
        Some(DynamicAction::Allow)
    );
    assert_eq!(
        m.action_for("other.com", "x.org", DynamicType::Script),
        Some(DynamicAction::Block)
    );

    // Más etiquetas en from gana.
    m.set(rule(
        Some("sub.example.com"),
        None,
        DynamicType::All,
        DynamicAction::Block,
    ));
    assert_eq!(
        m.action_for("a.sub.example.com", "x.org", DynamicType::Script),
        Some(DynamicAction::Block)
    );

    // Especificidad por to.
    let mut m2 = DynamicMatrix::new();
    m2.set(rule(
        Some("example.com"),
        None,
        DynamicType::Script,
        DynamicAction::Allow,
    ));
    m2.set(rule(
        Some("example.com"),
        Some("ads.com"),
        DynamicType::Script,
        DynamicAction::Block,
    ));
    assert_eq!(
        m2.action_for("example.com", "ads.com", DynamicType::Script),
        Some(DynamicAction::Block)
    );
    assert_eq!(
        m2.action_for("example.com", "other.com", DynamicType::Script),
        Some(DynamicAction::Allow)
    );

    // Tipo específico gana a All con el mismo from/to.
    let mut m3 = DynamicMatrix::new();
    m3.set(rule(None, None, DynamicType::All, DynamicAction::Block));
    m3.set(rule(None, None, DynamicType::Script, DynamicAction::Allow));
    assert_eq!(
        m3.action_for("a.com", "b.com", DynamicType::Script),
        Some(DynamicAction::Allow)
    );
    assert_eq!(
        m3.action_for("a.com", "b.com", DynamicType::Image),
        Some(DynamicAction::Block)
    );
    // Si se pide All, sólo casan reglas All.
    assert_eq!(
        m3.action_for("a.com", "b.com", DynamicType::All),
        Some(DynamicAction::Block)
    );

    // En la misma celda, set reemplaza la acción (Block → Noop).
    let mut m4 = DynamicMatrix::new();
    assert_eq!(
        m4.set(rule(
            Some("example.com"),
            None,
            DynamicType::Script,
            DynamicAction::Block
        )),
        None
    );
    assert_eq!(
        m4.set(rule(
            Some("example.com"),
            None,
            DynamicType::Script,
            DynamicAction::Noop
        )),
        Some(DynamicAction::Block)
    );
    assert_eq!(
        m4.action_for("example.com", "x.com", DynamicType::Script),
        Some(DynamicAction::Noop)
    );
    // Un Noop más específico gana al Block más general.
    m4.set(rule(
        Some("sub.example.com"),
        None,
        DynamicType::Script,
        DynamicAction::Noop,
    ));
    m4.set(rule(
        Some("example.com"),
        None,
        DynamicType::Script,
        DynamicAction::Block,
    ));
    assert_eq!(
        m4.action_for("quiet.sub.example.com", "x.com", DynamicType::Script),
        Some(DynamicAction::Noop)
    );
    assert_eq!(
        m4.action_for("example.com", "x.com", DynamicType::Script),
        Some(DynamicAction::Block)
    );
    assert_eq!(
        m4.action_for("other.example.com", "x.com", DynamicType::Script),
        Some(DynamicAction::Block)
    );

    // Las etiquetas de `from` pesan antes que las de `to`.
    let mut m5 = DynamicMatrix::new();
    m5.set(rule(
        Some("example.com"),
        None,
        DynamicType::Script,
        DynamicAction::Block,
    ));
    m5.set(rule(
        None,
        Some("x.com"),
        DynamicType::All,
        DynamicAction::Allow,
    ));
    // (from=2, to=0, tipo=1, efectivo=1) gana a (from=0, to=2, tipo=0, efectivo=1).
    assert_eq!(
        m5.action_for("example.com", "x.com", DynamicType::Script),
        Some(DynamicAction::Block)
    );
    // Más etiquetas en `to` desempatan cuando `from` empata.
    let mut m6 = DynamicMatrix::new();
    m6.set(rule(
        Some("example.com"),
        Some("x.com"),
        DynamicType::All,
        DynamicAction::Allow,
    ));
    m6.set(rule(
        Some("example.com"),
        Some("sub.x.com"),
        DynamicType::Script,
        DynamicAction::Block,
    ));
    assert_eq!(
        m6.action_for("example.com", "a.sub.x.com", DynamicType::Script),
        Some(DynamicAction::Block)
    );
    assert_eq!(
        m6.action_for("example.com", "x.com", DynamicType::Script),
        Some(DynamicAction::Allow)
    );
}

#[test]
fn engine_dynamic_allow_overrides_static_block() {
    let mut e = FilterEngine::new();
    e.add_filter_list("t", "||ads.com^\n||ads.com^$csp=script-src 'none'\n");
    // Bloqueo estático normal.
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://example.com/"),
        RequestType::Script,
    ));
    assert!(d.blocked);
    // Allow dinámico: permite y anula bloqueos estáticos.
    e.set_dynamic_rule(rule(
        Some("example.com"),
        Some("ads.com"),
        DynamicType::Script,
        DynamicAction::Allow,
    ));
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://example.com/"),
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed);
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::DynamicAllow));
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::Block));
    let dyn_entry = d
        .matched
        .iter()
        .find(|m| m.kind == MatchKind::DynamicAllow)
        .unwrap();
    assert_eq!(dyn_entry.list_id, "dynamic");
    assert_eq!(dyn_entry.text, "example.com ads.com script allow");
    // En otro documento no aplica.
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://other.com/"),
        RequestType::Script,
    ));
    assert!(d.blocked);
    // Otro tipo de recurso no se ve afectado.
    let d = e.check_network(&req(
        "https://ads.com/a.png",
        Some("https://example.com/"),
        RequestType::Image,
    ));
    assert!(d.blocked);
}

#[test]
fn engine_dynamic_allow_clears_csp_and_removeparam() {
    let mut e = FilterEngine::new();
    e.add_filter_list(
        "t",
        "||example.com^$csp=script-src 'none'\n||example.com^$removeparam=utm_source\n",
    );
    e.set_dynamic_rule(rule(
        None,
        Some("example.com"),
        DynamicType::Frame,
        DynamicAction::Allow,
    ));
    let d = e.check_network(&req(
        "https://example.com/page?utm_source=1",
        Some("https://example.com/"),
        RequestType::Document,
    ));
    assert!(!d.blocked && d.allowed);
    assert!(d.csp.is_empty());
    assert!(d.remove_params.is_empty());
}

#[test]
fn engine_dynamic_block_blocks_without_static_filters_and_beats_exceptions() {
    let mut e = FilterEngine::new();
    e.add_filter_list(
        "t",
        "||ads.com^$script\n@@||ads.com^$script\n@@||ads.com^$important,script\n",
    );
    // Con la excepción estática (normal e important), no está bloqueado.
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://example.com/"),
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed);
    // Block dinámico: bloquea pese a excepciones estáticas (es important).
    e.set_dynamic_rule(rule(None, None, DynamicType::All, DynamicAction::Block));
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://example.com/"),
        RequestType::Script,
    ));
    assert!(d.blocked && !d.allowed);
    assert!(d.matched.iter().any(|m| m.kind == MatchKind::DynamicBlock));
    // Incluso sin ningún filtro estático que coincida.
    let d = e.check_network(&req(
        "https://otro.net/x",
        Some("https://example.com/"),
        RequestType::Image,
    ));
    assert!(d.blocked);
    let dyn_entry = d
        .matched
        .iter()
        .find(|m| m.kind == MatchKind::DynamicBlock)
        .unwrap();
    assert_eq!(dyn_entry.text, "* * * block");
    // En una celda más específica Allow gana.
    e.set_dynamic_rule(rule(
        Some("example.com"),
        Some("ads.com"),
        DynamicType::Script,
        DynamicAction::Allow,
    ));
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://example.com/"),
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed);
}

#[test]
fn engine_dynamic_noop_does_nothing() {
    let mut e = FilterEngine::new();
    e.add_filter_list("t", "||ads.com^$script\n");
    e.set_dynamic_rule(rule(None, None, DynamicType::All, DynamicAction::Noop));
    let d = e.check_network(&req(
        "https://ads.com/a.js",
        Some("https://example.com/"),
        RequestType::Script,
    ));
    assert!(d.blocked && !d.allowed);
    assert!(!d
        .matched
        .iter()
        .any(|m| m.kind == MatchKind::DynamicBlock || m.kind == MatchKind::DynamicAllow));
    let d = e.check_network(&req(
        "https://ok.com/a.js",
        Some("https://example.com/"),
        RequestType::Script,
    ));
    assert!(!d.blocked && !d.allowed);
    assert!(d.matched.is_empty());
}

#[test]
fn trusted_site_beats_dynamic_block() {
    let mut e = FilterEngine::new();
    e.add_filter_list("t", "@@||example.com^$document\n");
    e.set_dynamic_rule(rule(None, None, DynamicType::All, DynamicAction::Block));
    let d = e.check_network(&req(
        "https://example.com/page",
        None,
        RequestType::Document,
    ));
    assert!(d.trusted_site && !d.blocked && !d.allowed);
    assert!(d.matched.iter().all(|m| m.kind == MatchKind::Allow));
}

#[test]
fn engine_dynamic_rules_text_replaces_all_and_reports_errors() {
    let e = FilterEngine::new();
    e.set_dynamic_rule(rule(None, None, DynamicType::All, DynamicAction::Block));
    let results = e.set_dynamic_rules_text(
        "! comentario\n\
         example.com * script allow\n\
         \n\
         linea mala\n\
         * ads.com image block\n",
    );
    assert_eq!(results.len(), 3);
    assert!(results[0].is_ok());
    assert!(results[1].is_err());
    assert!(results[2].is_ok());
    assert_eq!(e.stats().dynamic_rules, 2);
    assert_eq!(e.dynamic_rules().len(), 2);
    // La regla anterior ya no existe.
    let m = e.dynamic_matrix();
    assert_eq!(
        m.action_for("cualquiera.com", "otro.com", DynamicType::Script),
        None
    );
    assert_eq!(
        m.action_for("example.com", "x.org", DynamicType::Script),
        Some(DynamicAction::Allow)
    );
    // set/remove desde el motor (sobre las 2 celdas existentes).
    let r = rule(
        Some("example.com"),
        Some("ads.com"),
        DynamicType::Image,
        DynamicAction::Block,
    );
    assert_eq!(e.set_dynamic_rule(r.clone()), None);
    assert_eq!(e.dynamic_rules().len(), 3);
    assert_eq!(
        e.set_dynamic_rule(rule(
            Some("example.com"),
            Some("ads.com"),
            DynamicType::Image,
            DynamicAction::Allow
        )),
        Some(DynamicAction::Block)
    );
    assert_eq!(e.remove_dynamic_rule(&r), Some(DynamicAction::Allow));
    assert_eq!(e.remove_dynamic_rule(&r), None);
    assert_eq!(e.dynamic_rules().len(), 2);
    // Texto vacío limpia todo.
    assert!(e.set_dynamic_rules_text("").is_empty());
    assert!(e.dynamic_rules().is_empty());
    assert_eq!(e.stats().dynamic_rules, 0);
}

#[test]
fn engine_is_send_sync_and_works_across_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<FilterEngine>();

    let mut e = FilterEngine::new();
    let mut text = String::from("||ads.example.com^$script\n##.ad\n");
    for i in 0..500 {
        text.push_str(&format!("||track{i}.example.net^\n"));
    }
    e.add_filter_list("t", &text);
    let engine = Arc::new(e);

    let mut handles = Vec::new();
    // Hilos que consultan red y cosmética.
    for t in 0..4 {
        let eng = Arc::clone(&engine);
        handles.push(thread::spawn(move || {
            for i in 0..200 {
                let url = format!("https://track{}.example.net/x", (i * 7 + t) % 500);
                let d = eng.check_network(&Request::new(
                    &url,
                    Some("https://site.org/"),
                    RequestType::Script,
                ));
                assert!(d.blocked, "no bloqueado {url}");
                let c = eng.cosmetic_for("https://site.org/");
                assert_eq!(c.hide_selectors, vec![".ad".to_string()]);
            }
        }));
    }
    // Hilo que muta la matriz dinámica mientras se consulta (&self).
    let eng = Arc::clone(&engine);
    handles.push(thread::spawn(move || {
        for i in 0..100 {
            let r = rule(
                Some("site.org"),
                Some(&format!("dyn{i}.test")),
                DynamicType::Script,
                DynamicAction::Block,
            );
            eng.set_dynamic_rule(r.clone());
            let d = eng.check_network(&Request::new(
                &format!("https://dyn{i}.test/a.js"),
                Some("https://site.org/"),
                RequestType::Script,
            ));
            assert!(d.blocked);
            eng.remove_dynamic_rule(&r);
        }
    }));
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(engine.dynamic_rules().len(), 0);
}
