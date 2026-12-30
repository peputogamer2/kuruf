// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de `+js(...)`: parseo de argumentos, escapes, resolución con
//! `kuruf-resources`, scriptlets desconocidos y excepciones `#@#+js(...)`.

use kuruf_adblock::{FilterEngine, ScriptletCall};

fn engine_with(text: &str) -> FilterEngine {
    let mut e = FilterEngine::new();
    e.add_filter_list("test", text);
    e.finalize();
    e
}

fn call(name: &str, args: &[&str], raw: &str) -> ScriptletCall {
    ScriptletCall {
        name: name.to_string(),
        args: args.iter().map(|s| s.to_string()).collect(),
        raw: raw.to_string(),
    }
}

#[test]
fn parses_name_args_and_raw() {
    let e = engine_with("##+js(set-constant, foo.bar, true)\n");
    let r = e.cosmetic_for("https://example.com/");
    assert_eq!(r.scriptlets.len(), 1);
    assert_eq!(
        r.scriptlets[0],
        call(
            "set-constant",
            &["foo.bar", "true"],
            "set-constant, foo.bar, true"
        )
    );
    assert!(r.unknown_scriptlets.is_empty());
    assert_eq!(r.counts.scriptlets, 1);
    // El JS es un IIFE generado por kuruf-resources con los args serializados.
    assert!(r.js.starts_with("(function(){try{"));
    assert!(r.js.contains("[\"foo.bar\",\"true\"]"));
    assert!(r.js.ends_with("}catch(e){}})();"));
}

#[test]
fn strips_js_suffix_from_name_and_keeps_raw() {
    let e = engine_with("##+js(noeval.js)\n##+js(prevent-fetch.js, /ads/)\n");
    let r = e.cosmetic_for("https://example.com/");
    assert_eq!(r.scriptlets.len(), 2);
    assert_eq!(r.scriptlets[0].name, "noeval");
    assert!(r.scriptlets[0].args.is_empty());
    assert_eq!(r.scriptlets[0].raw, "noeval.js");
    assert_eq!(r.scriptlets[1].name, "prevent-fetch");
    assert_eq!(r.scriptlets[1].args, vec!["/ads/".to_string()]);
}

#[test]
fn escape_sequences_in_args() {
    // En el texto de la lista: `foo\,bar` es un argumento con coma literal y
    // `a\\b` es un argumento con backslash literal.
    let e = engine_with(
        "##+js(set-constant, foo\\,bar, true)\n\
         ##+js(prevent-fetch, a\\\\b)\n",
    );
    let r = e.cosmetic_for("https://example.com/");
    assert_eq!(r.scriptlets.len(), 2);
    assert_eq!(r.scriptlets[0].name, "set-constant");
    assert_eq!(
        r.scriptlets[0].args,
        vec!["foo,bar".to_string(), "true".to_string()]
    );
    assert_eq!(r.scriptlets[0].raw, "set-constant, foo\\,bar, true");
    assert_eq!(r.scriptlets[1].args, vec!["a\\b".to_string()]);
}

#[test]
fn unknown_scriptlets_go_to_unknown_without_js() {
    let e = engine_with("##+js(scriptlet-inexistente, a, b)\n##+js(nowebrtc)\n");
    let r = e.cosmetic_for("https://example.com/");
    assert_eq!(r.scriptlets.len(), 1);
    assert_eq!(r.scriptlets[0].name, "nowebrtc");
    assert_eq!(r.unknown_scriptlets.len(), 1);
    let unknown = &r.unknown_scriptlets[0];
    assert_eq!(unknown.name, "scriptlet-inexistente");
    assert_eq!(unknown.args, vec!["a".to_string(), "b".to_string()]);
    assert_eq!(unknown.raw, "scriptlet-inexistente, a, b");
    assert!(!r.js.contains("scriptlet-inexistente"));
    assert_eq!(r.counts.scriptlets, 1);
}

#[test]
fn aliases_resolve_through_kuruf_resources() {
    let e = engine_with(
        "##+js(set.js, foo, 1)\n\
         ##+js(nostif, ads)\n\
         ##+js(cookie-remover, /^_ga/)\n\
         ##+js(rmnt.js, div, /ads/)\n\
         ##+js(nowoif, /pop/)\n",
    );
    let r = e.cosmetic_for("https://example.com/");
    assert_eq!(r.scriptlets.len(), 5);
    assert!(r.unknown_scriptlets.is_empty());
    let names: Vec<&str> = r.scriptlets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["set", "nostif", "cookie-remover", "rmnt", "nowoif"]
    );
    // Cada scriptlet implementado genera su IIFE.
    assert_eq!(r.js.matches("(function(){try{").count(), 5);
}

#[test]
fn domain_specific_and_generic_scriptlets() {
    let e = engine_with(
        "##+js(nowebrtc)\n\
         example.com##+js(noeval)\n\
         sub.example.com,~bad.example.com##+js(prevent-fetch, foo)\n",
    );
    let r = e.cosmetic_for("https://example.com/");
    let names: Vec<&str> = r.scriptlets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["nowebrtc", "noeval"]);
    let r = e.cosmetic_for("https://sub.example.com/");
    let names: Vec<&str> = r.scriptlets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["nowebrtc", "noeval", "prevent-fetch"]);
    let r = e.cosmetic_for("https://bad.example.com/");
    let names: Vec<&str> = r.scriptlets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["nowebrtc", "noeval"]);
    let r = e.cosmetic_for("https://other.org/");
    let names: Vec<&str> = r.scriptlets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["nowebrtc"]);
}

#[test]
fn scriptlet_exceptions_match_canonical_name_and_args() {
    let e = engine_with(
        "##+js(set-constant, foo.bar, true)\n\
         ##+js(set-constant, other, false)\n\
         example.com#@#+js(set, foo.bar, true)\n\
         example.com#@#+js(set-constant.js, other, true)\n",
    );
    // En example.com: la primera se elimina (alias set == set-constant y mismos args);
    // la segunda NO porque los args difieren.
    let r = e.cosmetic_for("https://example.com/");
    assert_eq!(r.scriptlets.len(), 1);
    assert_eq!(
        r.scriptlets[0].args,
        vec!["other".to_string(), "false".to_string()]
    );
    assert_eq!(r.counts.exceptions_applied, 1);
    // En otro dominio no hay excepciones.
    let r = e.cosmetic_for("https://other.com/");
    assert_eq!(r.scriptlets.len(), 2);
    // Subdominio de example.com hereda la excepción.
    let r = e.cosmetic_for("https://www.example.com/");
    assert_eq!(r.scriptlets.len(), 1);
}

#[test]
fn unknown_scriptlet_exceptions_use_literal_comparison() {
    let e = engine_with(
        "##+js(mi-scriptlet, x)\n\
         ##+js(mi-scriptlet, y)\n\
         example.com#@#+js(mi-scriptlet, x)\n",
    );
    let r = e.cosmetic_for("https://example.com/");
    assert_eq!(r.unknown_scriptlets.len(), 1);
    assert_eq!(r.unknown_scriptlets[0].args, vec!["y".to_string()]);
    assert_eq!(r.counts.exceptions_applied, 1);
}

#[test]
fn duplicate_scriptlets_are_deduplicated() {
    let mut e = FilterEngine::new();
    e.add_filter_list("a", "##+js(set-constant, foo, true)\n");
    e.add_filter_list("b", "##+js(set.js, foo, true)\n");
    let r = e.cosmetic_for("https://example.com/");
    // Misma llamada canónica (set.js == set-constant) con mismos args.
    assert_eq!(r.scriptlets.len(), 1);
}

#[test]
fn malformed_js_is_counted_as_badfilter() {
    let mut e = FilterEngine::new();
    let stats = e.add_filter_list("t", "##+js()\n##+js(   )\n##+js(nowebrtc\n#@#+js()\n");
    assert_eq!(stats.badfilters, 4, "{stats:?}");
    assert_eq!(stats.scriptlets, 0);
    assert_eq!(stats.cosmetic_exceptions, 0);
}

#[test]
fn js_output_never_breaks_out_of_script_tag() {
    let e = engine_with("##+js(set-constant, </script><script>alert(1)</script>, true)\n");
    let r = e.cosmetic_for("https://example.com/");
    assert_eq!(r.scriptlets.len(), 1);
    assert!(!r.js.contains("</script>"));
    assert!(r.js.contains("\\u003c/script\\u003e"));
}

#[test]
fn scriptlets_flags_respect_generichide_and_specifichide() {
    let e = engine_with(
        "##+js(nowebrtc)\n\
         example.com##+js(noeval)\n\
         @@||example.com^$generichide\n",
    );
    let r = e.cosmetic_for("https://example.com/");
    assert!(r.generichide);
    let names: Vec<&str> = r.scriptlets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["noeval"]);
    let e2 = engine_with(
        "##+js(nowebrtc)\n\
         example.com##+js(noeval)\n\
         @@||example.com^$specifichide\n",
    );
    let r = e2.cosmetic_for("https://example.com/");
    assert!(r.specifichide);
    let names: Vec<&str> = r.scriptlets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["nowebrtc"]);
}
