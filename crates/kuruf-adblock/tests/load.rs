// SPDX-License-Identifier: GPL-3.0-or-later
//! Prueba de carga con 10.000 filtros sintéticos (sin `#[ignore]`).

use kuruf_adblock::{FilterEngine, Request, RequestType};
use std::fmt::Write as _;
use std::time::Instant;

#[test]
fn load_ten_thousand_filters_and_query_fast() {
    let mut text = String::with_capacity(700_000);
    for i in 0..8000 {
        writeln!(text, "||ads{i}.tracker{i}.example^$third-party").unwrap();
    }
    for i in 0..500 {
        writeln!(text, "@@||safe{i}.example^$script").unwrap();
    }
    for i in 0..300 {
        writeln!(text, "||cdn{i}.example^$domain=site{i}.org,script").unwrap();
    }
    for i in 0..1000 {
        writeln!(text, "##.ad-{i}").unwrap();
    }
    for i in 0..200 {
        writeln!(text, "site{i}.org##.banner-{i}").unwrap();
    }

    let start = Instant::now();
    let mut engine = FilterEngine::new();
    let stats = engine.add_filter_list("load", &text);
    let load_elapsed = start.elapsed();

    assert_eq!(stats.lines, 10_000);
    assert_eq!(stats.network, 8300, "8000 third-party + 300 con $domain=");
    assert_eq!(stats.exceptions, 500);
    assert_eq!(stats.cosmetic, 1200);
    assert_eq!(stats.badfilters, 0);
    assert_eq!(stats.unsupported, 0);
    assert_eq!(stats.errors, 0);

    let query_start = Instant::now();
    // 50 peticiones que deben bloquearse por third-party.
    for i in 0..50u32 {
        let idx = i * 157 % 8000;
        let url = format!("https://ads{idx}.tracker{idx}.example/pixel.js");
        let d = engine.check_network(&Request::new(
            &url,
            Some("https://site.org/"),
            RequestType::Script,
        ));
        assert!(d.blocked, "debió bloquear {url}");
        assert_eq!(d.matched.len(), 1);
        assert_eq!(
            d.matched[0].text,
            format!("||ads{idx}.tracker{idx}.example^$third-party")
        );
        // Mismo sitio (subdominio) como first-party: no bloquea.
        let own = format!("https://www.ads{idx}.tracker{idx}.example/");
        let d = engine.check_network(&Request::new(&url, Some(&own), RequestType::Script));
        assert!(!d.blocked, "first-party no debería bloquear {url}");
    }
    // 30 peticiones que no deben coincidir con nada.
    for i in 0..30u32 {
        let url = format!("https://no-match-{i}.invalid/asset-{i}.png");
        let d = engine.check_network(&Request::new(
            &url,
            Some("https://site.org/"),
            RequestType::Image,
        ));
        assert!(!d.blocked, "no debió bloquear {url}");
        assert!(d.matched.is_empty());
    }
    // Excepciones: safe42 no se bloquea como script pero sí como imagen.
    let safe = "https://safe42.example/app.js";
    let d = engine.check_network(&Request::new(
        safe,
        Some("https://site.org/"),
        RequestType::Script,
    ));
    assert!(!d.blocked && d.allowed);
    let d = engine.check_network(&Request::new(
        safe,
        Some("https://site.org/"),
        RequestType::Image,
    ));
    assert!(!d.blocked && !d.allowed);
    // 20 peticiones con $domain= correcto y otras 20 con dominio incorrecto.
    for i in 0..20u32 {
        let idx = i * 13 % 300;
        let url = format!("https://cdn{idx}.example/x.js");
        let good = format!("https://site{idx}.org/");
        let bad = format!("https://site{}.org/", (idx + 1) % 300);
        assert!(
            engine
                .check_network(&Request::new(&url, Some(&good), RequestType::Script))
                .blocked
        );
        assert!(
            !engine
                .check_network(&Request::new(&url, Some(&bad), RequestType::Script))
                .blocked
        );
    }
    // Cosmética: 1000 genéricos + 1 específico del dominio.
    let c = engine.cosmetic_for("https://site5.org/page");
    assert_eq!(c.hide_selectors.len(), 1001);
    assert!(c.hide_selectors.contains(&".banner-5".to_string()));
    assert!(c.hide_selectors.contains(&".ad-999".to_string()));
    assert!(!c.hide_selectors.contains(&".banner-4".to_string()));
    assert!(c.css.starts_with(".ad-0, .ad-1"));
    assert!(c.css.ends_with("{ display: none !important; }"));
    let c2 = engine.cosmetic_for("https://site999.org/page");
    assert_eq!(c2.hide_selectors.len(), 1000);
    assert!(!c2.hide_selectors.iter().any(|s| s.starts_with(".banner-")));
    let query_elapsed = query_start.elapsed();

    let es = engine.stats();
    assert_eq!(es.lists.len(), 1);
    assert_eq!(es.network_filters, 8800);
    assert_eq!(es.cosmetic_filters, 1200);

    let total = load_elapsed + query_elapsed;
    eprintln!(
        "load: {:?}, consultas: {:?}, total: {:?}",
        load_elapsed, query_elapsed, total
    );
    assert!(
        total.as_millis() < 2000,
        "carga + consultas demasiado lentas en debug: {:?}",
        total
    );
}
