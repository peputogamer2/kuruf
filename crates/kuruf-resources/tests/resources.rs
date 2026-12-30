// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests del catálogo de `kuruf-resources`: scriptlets, alias, generación de JS
//! (validada con `node --check` si Node está disponible) y recursos neutered.

use kuruf_resources::{
    canonical_scriptlet, has_scriptlet, redirect, redirects, scriptlet_js, scriptlets, ResourceKind,
};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

fn node_available() -> bool {
    Command::new("node")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

static TMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Ejecuta `node --check` sobre un fragmento JS si Node está disponible.
/// Devuelve `Ok(true)` si es válido, `Ok(false)` si falla, `Err` si no hay Node.
fn node_check(js: &str) -> Result<bool, ()> {
    if !node_available() {
        return Err(());
    }
    let n = TMP_COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "kuruf-resources-check-{}-{}.js",
        std::process::id(),
        n
    ));
    if std::fs::write(&path, js).is_err() {
        return Err(());
    }
    let status = Command::new("node").arg("--check").arg(&path).output();
    let _ = std::fs::remove_file(&path);
    match status {
        Ok(out) => Ok(out.status.success()),
        Err(_) => Err(()),
    }
}

const CANONICAL: &[&str] = &[
    "abort-on-property-read",
    "abort-on-property-write",
    "abort-current-script",
    "set-constant",
    "prevent-setTimeout",
    "prevent-setInterval",
    "prevent-fetch",
    "prevent-xhr",
    "json-prune",
    "remove-cookie",
    "set-cookie",
    "noeval",
    "nowebrtc",
    "prevent-addEventListener",
    "remove-node-text",
    "disable-newtab-links",
    "prevent-window-open",
];

#[test]
fn catalog_has_all_contract_scriptlets() {
    let all = scriptlets();
    assert_eq!(all.len(), 17);
    for name in CANONICAL {
        let def = all
            .iter()
            .find(|d| d.name == *name)
            .unwrap_or_else(|| panic!("falta scriptlet {name}"));
        assert!(!def.description.is_empty());
        assert!(!def.name.ends_with(".js"));
        assert!(has_scriptlet(name));
        assert_eq!(canonical_scriptlet(name), Some(*name));
    }
}

#[test]
fn every_catalog_name_and_alias_resolves_including_js_suffix() {
    for def in scriptlets() {
        assert_eq!(canonical_scriptlet(def.name), Some(def.name));
        let with_js = format!("{}.js", def.name);
        assert_eq!(canonical_scriptlet(&with_js), Some(def.name));
        assert_eq!(
            canonical_scriptlet(&def.name.to_uppercase()),
            Some(def.name),
            "case-insensitive"
        );
        for alias in def.aliases {
            assert_eq!(
                canonical_scriptlet(alias),
                Some(def.name),
                "alias {alias} de {}",
                def.name
            );
            let base = alias.strip_suffix(".js").unwrap_or(alias);
            assert_eq!(
                canonical_scriptlet(base),
                Some(def.name),
                "alias sin .js {base}"
            );
            assert_eq!(canonical_scriptlet(&format!("{base}.js")), Some(def.name));
        }
    }
}

#[test]
fn contract_aliases_map_to_expected_canonical_names() {
    let cases: &[(&str, &str)] = &[
        ("aopr", "abort-on-property-read"),
        ("aopr.js", "abort-on-property-read"),
        ("aopw", "abort-on-property-write"),
        ("acis", "abort-current-script"),
        ("set", "set-constant"),
        ("set.js", "set-constant"),
        ("no-setTimeout-if", "prevent-setTimeout"),
        ("nostif", "prevent-setTimeout"),
        ("setTimeout-defuser.js", "prevent-setTimeout"),
        ("no-setInterval-if", "prevent-setInterval"),
        ("nosiif", "prevent-setInterval"),
        ("setInterval-defuser.js", "prevent-setInterval"),
        ("prevent-fetch.js", "prevent-fetch"),
        ("prevent-xhr.js", "prevent-xhr"),
        ("json-prune.js", "json-prune"),
        ("cookie-remover.js", "remove-cookie"),
        ("set-cookie.js", "set-cookie"),
        ("noeval.js", "noeval"),
        ("silent-noeval.js", "noeval"),
        ("nowebrtc.js", "nowebrtc"),
        ("prevent-addEventListener.js", "prevent-addEventListener"),
        ("rmnt", "remove-node-text"),
        ("rmnt.js", "remove-node-text"),
        ("remove-node-text.js", "remove-node-text"),
        ("nowoif.js", "prevent-window-open"),
        ("window.open-defuser.js", "prevent-window-open"),
    ];
    for (alias, canonical) in cases {
        assert_eq!(
            canonical_scriptlet(alias),
            Some(*canonical),
            "alias {alias}"
        );
    }
}

#[test]
fn unknown_scriptlets_are_rejected() {
    assert!(!has_scriptlet("no-existe"));
    assert_eq!(canonical_scriptlet("no-existe"), None);
    assert!(scriptlet_js("no-existe", &[]).is_none());
    assert!(scriptlet_js("", &[]).is_none());
    assert!(scriptlet_js("..", &[]).is_none());
}

#[test]
fn scriptlet_js_is_wrapped_iife_with_try_catch() {
    let js = scriptlet_js("set-constant", &["foo".into(), "true".into()]).unwrap();
    assert!(js.starts_with("(function(){try{"));
    assert!(js.ends_with("}catch(e){}})();"));
    assert!(js.contains("var a=[\"foo\",\"true\"];"));
    assert!(scriptlet_js("set", &[]).is_some());
    assert!(scriptlet_js("set.js", &[]).is_some());
}

#[test]
fn scriptlet_js_escapes_dangerous_arguments() {
    let nasty = "</script><script>alert(1)</script>\u{2028}\u{2029}\"quote'back\\slash\nline";
    let js = scriptlet_js("set-constant", &[nasty.to_string(), "true".into()]).unwrap();
    assert!(!js.contains("</script>"));
    assert!(!js.contains("<script>"));
    assert!(!js.contains('\u{2028}'));
    assert!(!js.contains('\u{2029}'));
    assert!(js.contains("\\u003c/script\\u003e"));
    // El literal JSON debe decodificar exactamente al argumento original.
    let start = js.find("var a=[").unwrap() + "var a=[".len();
    let end = js[start..].find("];").unwrap() + start;
    let arr: Vec<String> = serde_json::from_str(&format!("[{}]", &js[start..end])).unwrap();
    assert_eq!(arr[0], nasty);
}

#[test]
fn every_scriptlet_generates_valid_js_for_node() {
    if !node_available() {
        eprintln!("node no está disponible; se omiten las comprobaciones de sintaxis");
        return;
    }
    let arg_sets: &[&[&str]] = &[
        &[],
        &["foo.bar", "true"],
        &["document.currentScript", "/ads|sponsor/i", "asFunction"],
        &["div.ad", "has-text(\"x\") \\, y", "</script>\u{2028}\"'\\"],
        &["*", "1000"],
    ];
    // Se concatenan todos los IIFE generados (son expresiones independientes)
    // y se validan de una sola pasada con `node --check` para no lanzar Node
    // una vez por scriptlet.
    let mut bundle = String::new();
    for def in scriptlets() {
        for args in arg_sets {
            let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            let js = scriptlet_js(def.name, &owned).unwrap();
            bundle.push_str(&js);
            bundle.push('\n');
        }
    }
    match node_check(&bundle) {
        Ok(true) => {}
        Ok(false) => panic!("JS inválido en el lote de scriptlets generados"),
        Err(()) => return,
    }
}

#[test]
fn redirects_catalog_is_complete() {
    let all = redirects();
    assert!(all.len() >= 11);
    let expected = [
        ("noopjs", "application/javascript"),
        ("noop.txt", "text/plain"),
        ("noop.html", "text/html"),
        ("noop.css", "text/css"),
        ("noop.json", "application/json"),
        ("noop.xml", "application/xml"),
        ("noop.gif", "image/gif"),
        ("noop.png", "image/png"),
        ("noop.svg", "image/svg+xml"),
        ("noop-vast2.xml", "application/xml"),
        ("noop-vmap1.0.xml", "application/xml"),
    ];
    for (name, mime) in expected {
        let res = all
            .iter()
            .find(|r| r.name == name)
            .unwrap_or_else(|| panic!("falta {name}"));
        assert_eq!(res.mime, mime, "mime de {name}");
        assert_eq!(redirect(name).map(|r| r.name), Some(name));
        for alias in res.aliases {
            assert_eq!(redirect(alias).map(|r| r.name), Some(name), "alias {alias}");
        }
    }
    // `noopjs` debe ser JavaScript vacío según contrato.
    let noopjs = redirect("noopjs").unwrap();
    assert!(noopjs.body.is_empty());
    assert!(noopjs.mime.contains("javascript"));
    let _ = ResourceKind::Scriptlet;
    let _ = ResourceKind::Redirect;
}

#[test]
fn redirect_resolves_ubo_aliases() {
    assert_eq!(
        redirect("google-analytics_analytics.js").unwrap().name,
        "noopjs"
    );
    assert_eq!(redirect("googletagservices_gpt.js").unwrap().name, "noopjs");
    assert_eq!(redirect("googletagmanager_gtm.js").unwrap().name, "noopjs");
    assert_eq!(
        redirect("amazon-adsystem.com/aax2/amzn_ads.js")
            .unwrap()
            .name,
        "noopjs"
    );
    assert_eq!(redirect("noopframe").unwrap().name, "noop.html");
    assert_eq!(redirect("nooptext").unwrap().name, "noop.txt");
    assert_eq!(redirect("empty").unwrap().name, "noop.txt");
    assert!(redirect("noop-1s.mp4").is_none());
    assert!(redirect("desconocido").is_none());
    assert!(redirect("").is_none());
}

#[test]
fn redirect_unknown_names_fall_back_by_extension() {
    let cases = [
        ("foo.js", "noopjs"),
        ("ads/banner.JS", "noopjs"),
        ("tracker.css", "noop.css"),
        ("pixel.gif", "noop.gif"),
        ("pixel.png", "noop.png"),
        ("frame.html", "noop.html"),
        ("frame.htm", "noop.html"),
        ("data.json", "noop.json"),
        ("vast.xml", "noop.xml"),
        ("hola.txt", "noop.txt"),
        ("icon.svg", "noop.svg"),
        ("foo.js?v=1", "noopjs"),
        ("https://cdn.example.com/lib/ads.js#frag", "noopjs"),
    ];
    for (token, expected) in cases {
        assert_eq!(
            redirect(token).map(|r| r.name),
            Some(expected),
            "token {token}"
        );
    }
    assert!(redirect("video.mp4").is_none());
    assert!(redirect("sin-extension").is_none());
}

#[test]
fn gif_resource_is_valid_gif89a() {
    let gif = redirect("noop.gif").unwrap().body;
    assert_eq!(gif.len(), 43);
    assert_eq!(&gif[..6], b"GIF89a");
    // Logical screen descriptor: 1x1.
    assert_eq!(&gif[6..10], &[1, 0, 1, 0]);
    // GCE con transparencia activada.
    assert_eq!(&gif[19..22], &[0x21, 0xF9, 0x04]);
    assert_eq!(gif[22] & 0x01, 0x01);
    // Image descriptor y trailer.
    assert!(gif.contains(&0x2C));
    assert_eq!(*gif.last().unwrap(), 0x3B);
}

#[test]
fn png_resource_is_valid_png_1x1() {
    let png = redirect("noop.png").unwrap().body;
    assert_eq!(&png[..8], &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);
    // IHDR: longitud 13, tipo "IHDR", ancho 1, alto 1, bit depth 8, color type 6 (RGBA).
    assert_eq!(&png[8..12], &[0, 0, 0, 13]);
    assert_eq!(&png[12..16], b"IHDR");
    assert_eq!(&png[16..24], &[0, 0, 0, 1, 0, 0, 0, 1]);
    assert_eq!(&png[24..29], &[8, 6, 0, 0, 0]);
    // IEND final con CRC correcto.
    assert_eq!(&png[png.len() - 12..png.len() - 8], &[0, 0, 0, 0]);
    assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    assert_eq!(&png[png.len() - 4..], &[0xAE, 0x42, 0x60, 0x82]);
    // CRC32 del IHDR (verificado con zlib): 0x1f15c489.
    assert_eq!(&png[29..33], &[0x1f, 0x15, 0xc4, 0x89]);
}

#[test]
fn xml_and_svg_resources_are_well_formed() {
    let svg = std::str::from_utf8(redirect("noop.svg").unwrap().body).unwrap();
    assert!(svg.starts_with("<svg"));
    assert!(svg.contains("xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(svg.ends_with("/>"));

    let vast = std::str::from_utf8(redirect("noop-vast2.xml").unwrap().body).unwrap();
    assert!(vast.contains("<VAST version=\"2.0\""));
    assert!(vast.contains("</VAST>") || vast.contains("/>"));

    let vmap = std::str::from_utf8(redirect("noop-vmap1.0.xml").unwrap().body).unwrap();
    assert!(vmap.contains("vmap:VMAP"));
    assert!(vmap.contains("version=\"1.0\""));

    let json: serde_json::Value =
        serde_json::from_slice(redirect("noop.json").unwrap().body).unwrap();
    assert!(json.is_object());

    let html = std::str::from_utf8(redirect("noop.html").unwrap().body).unwrap();
    assert!(html.to_ascii_lowercase().contains("<!doctype html>"));
}
