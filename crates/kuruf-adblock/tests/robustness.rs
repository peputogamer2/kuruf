// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de robustez: entradas basura, URLs raras, líneas enormes y serde.

use kuruf_adblock::{
    apply_remove_params, CosmeticResult, DynamicAction, DynamicRule, DynamicType, FilterEngine,
    ListStats, MatchKind, NetworkDecision, RemoveParam, Request, RequestType,
};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
}

const WEIRD_URLS: &[&str] = &[
    "",
    " ",
    "no es una url",
    "http://",
    "https://",
    "://",
    "https://[::1",
    "https://[::1]/x",
    "http://[fe80::1]:8080/a?b=c",
    "https://user:pass@example.com:99999/x?y=1#z",
    "data:text/html,<script>alert(1)</script>",
    "javascript:alert(1)",
    "about:blank",
    "blob:https://example.com/1234",
    "file:///C:/Users/test/file.html",
    "ftp://example.com/x",
    "https://exa mple.com/espacio",
    "https://example.com/%E2%9C%93?utm_source=%C3%A9",
    "https://example.com/日本語/パス?キー=値",
    "example.com/path",
    "//cdn.example.com/x.js",
    "https://example.com/\"'<>`",
    "https://example.com/a",
];

#[test]
fn weird_urls_never_panic() {
    let mut e = FilterEngine::new();
    e.add_filter_list(
        "t",
        "||example.com^\n@@||example.com/ok^\n$script\n*$third-party\n$csp=default-src 'none'\n\
         $removeparam\n!!+js(set-constant, x, true)\n##.ad\n##+js(noeval)\n##div:has-text(x)\n\
         @@||example.com^$document\n@@||example.com^$elemhide\n",
    );
    for url in WEIRD_URLS {
        for ty in [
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
            for doc in [None, Some("https://example.com/page"), Some(*url)] {
                let req = Request {
                    url,
                    document_url: doc,
                    request_type: ty,
                    method: "get",
                };
                let _ = e.check_network(&req);
            }
        }
        let _ = e.cosmetic_for(url);
        let rules = [RemoveParam {
            pattern: Some("^utm_".into()),
            is_regex: true,
            except: false,
            raw: "/^utm_/".into(),
        }];
        let _ = apply_remove_params(url, &rules);
    }
}

#[test]
fn garbage_lists_never_panic() {
    let fragments = [
        "||",
        "@@",
        "*",
        "^",
        "|",
        "##",
        "#@#",
        "#?#",
        "#$#",
        "#%#",
        "##^",
        "##+js(",
        "+js(",
        ")",
        ",",
        "$",
        "$$",
        "script",
        "domain=",
        "denyallow=",
        "csp=",
        "removeparam=",
        "redirect=",
        "redirect-rule=",
        "badfilter",
        "/",
        "/a",
        "/[",
        "(",
        ")",
        "[",
        "]",
        "..",
        "example.com",
        ".ad",
        ":",
        "\\",
        " ",
        "\t",
        "é",
        "日本",
        "\u{2028}",
        "~",
        "=",
        "!",
        "#",
        "[Adblock Plus 2.0]",
        "\"",
        "'",
        "utm_source",
        "image",
        "third-party",
        "important",
    ];
    let mut rng = Lcg(0x1234_5678_9ABC_DEF0);
    let mut e = FilterEngine::new();
    for round in 0..25 {
        let mut text = String::new();
        for _ in 0..80 {
            let n = (rng.next() % 6) as usize;
            for _ in 0..n {
                let f = fragments[(rng.next() as usize) % fragments.len()];
                text.push_str(f);
            }
            text.push('\n');
        }
        // Algunas líneas con longitudes grandes.
        text.push_str(&"*".repeat(2000));
        text.push('\n');
        text.push_str(&format!(
            "||{}.example^$domain={}\n",
            "a".repeat(300),
            "b".repeat(300)
        ));
        text.push_str("||x.example^$removeparam=/");
        text.push_str(&"(".repeat(50));
        text.push_str("/\n");
        let stats = e.add_filter_list(&format!("g{round}"), &text);
        let _ = stats;
        for url in WEIRD_URLS.iter().take(12) {
            let _ = e.check_network(&Request::new(
                url,
                Some("https://example.com/"),
                RequestType::Script,
            ));
            let _ = e.check_network(&Request::new(
                "https://example.com/a?utm_source=1&b=2",
                Some(url),
                RequestType::Document,
            ));
            let _ = e.cosmetic_for(url);
        }
        let _ = e.check_network(&Request::new(
            "https://example.com/a?utm_source=1&b=2#x",
            None,
            RequestType::Document,
        ));
        let _ = e.cosmetic_for("https://example.com/");
        // Quitar listas alternativamente.
        if round % 3 == 0 {
            let _ = e.remove_filter_list(&format!("g{round}"));
        }
    }
    let _ = e.finalize();
    eprint!("{:?}", e.stats().lists.len());
}

#[test]
fn pathological_filters_do_not_blow_up() {
    let mut e = FilterEngine::new();
    let huge_literal = "a".repeat(50_000);
    let many_stars = format!("{}x{}", "*".repeat(500), "*".repeat(500));
    let many_seps = "^".repeat(1000);
    let long_regex = format!("/{}$/", "a?".repeat(300));
    let text = format!(
        "||{huge_literal}.example^\n{many_stars}\n||{many_seps}\n{long_regex}\n||ex.com^{many_seps}\n"
    );
    let stats = e.add_filter_list("p", &text);
    assert_eq!(stats.badfilters, 0);
    let long_url = format!("https://example.com/{}", "a".repeat(20_000));
    let start = std::time::Instant::now();
    let _ = e.check_network(&Request::new(&long_url, None, RequestType::Script));
    let _ = e.check_network(&Request::new(
        "https://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.example/x",
        None,
        RequestType::Script,
    ));
    let _ = e.check_network(&Request::new(
        "https://ex.com/^^^^^^^^^^^^^^^^^^^^",
        None,
        RequestType::Script,
    ));
    let _ = e.cosmetic_for("https://example.com/");
    assert!(
        start.elapsed().as_millis() < 1000,
        "consulta patológica demasiado lenta: {:?}",
        start.elapsed()
    );
}

#[test]
fn large_list_with_many_comments_and_empty_lines() {
    let mut text = String::new();
    for i in 0..2000 {
        text.push_str("! comentario\n\n");
        if i % 100 == 0 {
            text.push_str("||ads.example.com^\n");
        }
    }
    let mut e = FilterEngine::new();
    let stats = e.add_filter_list("l", &text);
    assert_eq!(stats.network, 20);
    assert_eq!(stats.lines, 4020);
    assert!(
        e.check_network(&Request::new(
            "https://ads.example.com/x",
            None,
            RequestType::Script
        ))
        .blocked
    );
}

#[test]
fn filters_can_be_reloaded_and_removed_repeatedly() {
    let mut e = FilterEngine::new();
    for i in 0..20 {
        let list = format!("||ads{i}.example^\n##.ad-{i}\n@@||ok{i}.example^\n");
        let st = e.add_filter_list("same", &list);
        assert_eq!(st.network, 1);
        assert!(
            e.check_network(&Request::new(
                &format!("https://ads{i}.example/x"),
                None,
                RequestType::Script
            ))
            .blocked
        );
        assert!(
            !e.check_network(&Request::new(
                &format!("https://ads{}.example/x", (i + 19) % 20),
                None,
                RequestType::Script
            ))
            .blocked
        );
        let c = e.cosmetic_for("https://site.test/");
        assert_eq!(c.hide_selectors, vec![format!(".ad-{i}")]);
    }
    assert!(e.remove_filter_list("same"));
    assert!(!e.remove_filter_list("same"));
    assert!(e.stats().network_filters == 0);
    assert!(e
        .cosmetic_for("https://site.test/")
        .hide_selectors
        .is_empty());
}

#[test]
fn serde_shapes_and_roundtrips() {
    assert_eq!(
        serde_json::to_string(&RequestType::Stylesheet).unwrap(),
        "\"stylesheet\""
    );
    assert_eq!(
        serde_json::to_string(&RequestType::Subdocument).unwrap(),
        "\"subdocument\""
    );
    assert_eq!(
        serde_json::to_string(&MatchKind::Block).unwrap(),
        "\"block\""
    );
    assert_eq!(
        serde_json::to_string(&MatchKind::DynamicBlock).unwrap(),
        "\"dynamic-block\""
    );
    assert_eq!(
        serde_json::to_string(&MatchKind::RemoveParam).unwrap(),
        "\"remove-param\""
    );
    assert_eq!(
        serde_json::to_string(&DynamicType::Stylesheet).unwrap(),
        "\"stylesheet\""
    );
    assert_eq!(
        serde_json::to_string(&DynamicAction::Allow).unwrap(),
        "\"allow\""
    );
    let decision = NetworkDecision {
        blocked: true,
        redirect: Some("noopjs".into()),
        csp: vec!["script-src 'none'".into()],
        remove_params: vec![RemoveParam {
            pattern: Some("utm_source".into()),
            is_regex: false,
            except: false,
            raw: "utm_source".into(),
        }],
        matched: vec![kuruf_adblock::MatchedFilter {
            list_id: "l".into(),
            text: "||ads.com^".into(),
            kind: MatchKind::Block,
        }],
        allowed: false,
        trusted_site: false,
        generichide: true,
        specifichide: false,
        elemhide: false,
    };
    let json = serde_json::to_string(&decision).unwrap();
    assert!(json.contains("\"remove_params\""));
    assert!(json.contains("\"trusted_site\""));
    let back: NetworkDecision = serde_json::from_str(&json).unwrap();
    assert_eq!(back, decision);

    let rule = DynamicRule {
        from: Some("example.com".into()),
        to: None,
        kind: DynamicType::Script,
        action: DynamicAction::Block,
    };
    let json = serde_json::to_string(&rule).unwrap();
    let back: DynamicRule = serde_json::from_str(&json).unwrap();
    assert_eq!(back, rule);

    let cosmetic = CosmeticResult::default();
    assert_eq!(
        serde_json::from_str::<CosmeticResult>(&serde_json::to_string(&cosmetic).unwrap()).unwrap(),
        cosmetic
    );
    let stats = ListStats::default();
    assert_eq!(
        serde_json::from_str::<ListStats>(&serde_json::to_string(&stats).unwrap()).unwrap(),
        stats
    );
}

#[test]
fn concurrency_stress_with_rebuilds_and_dynamic_writes() {
    use std::sync::Arc;
    use std::thread;

    let mut e = FilterEngine::new();
    let mut text = String::new();
    for i in 0..1000 {
        text.push_str(&format!("||ads{i}.example^\n##.ad{i}\n"));
    }
    e.add_filter_list("t", &text);
    let engine = Arc::new(e);
    let mut handles = Vec::new();
    for t in 0..3 {
        let eng = Arc::clone(&engine);
        handles.push(thread::spawn(move || {
            for i in 0..100 {
                let idx = (i * 31 + t * 7) % 1000;
                let url = format!("https://ads{idx}.example/x.js");
                let d = eng.check_network(&Request::new(
                    &url,
                    Some("https://page.test/"),
                    RequestType::Script,
                ));
                assert!(d.blocked, "no bloqueado {url}");
                let c = eng.cosmetic_for("https://page.test/");
                assert_eq!(c.hide_selectors.len(), 1000);
            }
        }));
    }
    {
        let eng = Arc::clone(&engine);
        handles.push(thread::spawn(move || {
            for i in 0..50 {
                let rule = DynamicRule {
                    from: None,
                    to: Some("ads5.example".into()),
                    kind: DynamicType::Script,
                    action: if i % 2 == 0 {
                        DynamicAction::Allow
                    } else {
                        DynamicAction::Block
                    },
                };
                eng.set_dynamic_rule(rule.clone());
                let _ = eng.check_network(&Request::new(
                    "https://ads5.example/x.js",
                    Some("https://page.test/"),
                    RequestType::Script,
                ));
                let _ = eng.dynamic_rules();
                let _ = eng.stats();
                if i % 5 == 0 {
                    let _ = eng.remove_dynamic_rule(&rule);
                }
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
}
