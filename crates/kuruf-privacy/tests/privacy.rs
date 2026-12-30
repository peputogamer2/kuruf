// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de integración de `kuruf-privacy`.

use kuruf_privacy::{
    ClientHintsMode, PrivacyChange, PrivacyChangeKind, PrivacyConfig, PrivacyEngine,
    ReferrerPolicy, SanitizedRequest,
};

fn engine() -> PrivacyEngine {
    PrivacyEngine::new(PrivacyConfig::default())
}

fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn get<'a>(hdrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    hdrs.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn kinds(changes: &[PrivacyChange]) -> Vec<&'static str> {
    changes.iter().map(|c| c.kind.as_str()).collect()
}

fn removed(url: &str, engine: &PrivacyEngine) -> (String, Vec<String>) {
    engine.clean_url(url)
}

// ---------------------------------------------------------------------------
// Configuración por defecto
// ---------------------------------------------------------------------------

#[test]
fn default_config_values() {
    let cfg = PrivacyConfig::default();
    assert!(cfg.enabled);
    assert!(cfg.strip_tracking_params);
    assert!(cfg.extra_params.is_empty());
    assert!(cfg.allow_params.is_empty());
    assert_eq!(cfg.referrer_policy, ReferrerPolicy::CrossOriginStrict);
    assert!(cfg.send_gpc);
    assert!(!cfg.send_dnt);
    assert_eq!(cfg.client_hints, ClientHintsMode::Minimize);
    assert!(!cfg.https_upgrade);
    assert!(cfg.strip_tracking_headers);
    assert!(cfg.hardening_js);
    assert!(!cfg.disable_webrtc);
}

#[test]
fn engine_config_accessors_and_set_config() {
    let mut e = engine();
    assert_eq!(*e.config(), PrivacyConfig::default());

    let mut cfg = PrivacyConfig::default();
    cfg.send_gpc = false;
    cfg.send_dnt = true;
    e.set_config(cfg.clone());
    assert_eq!(*e.config(), cfg);

    let res = e.sanitize_request("https://example.com/", None, &[]);
    assert_eq!(get(&res.headers, "DNT"), Some("1"));
    assert_eq!(get(&res.headers, "Sec-GPC"), None);
}

#[test]
fn change_kind_strings() {
    assert_eq!(PrivacyChangeKind::RemovedParam.as_str(), "removed-param");
    assert_eq!(
        PrivacyChangeKind::RewroteReferrer.as_str(),
        "rewrote-referrer"
    );
    assert_eq!(
        PrivacyChangeKind::RemovedReferrer.as_str(),
        "removed-referrer"
    );
    assert_eq!(PrivacyChangeKind::AddedGpc.as_str(), "added-gpc");
    assert_eq!(PrivacyChangeKind::AddedDnt.as_str(), "added-dnt");
    assert_eq!(
        PrivacyChangeKind::StrippedHeader.as_str(),
        "stripped-header"
    );
    assert_eq!(PrivacyChangeKind::UpgradedHttps.as_str(), "upgraded-https");
}

// ---------------------------------------------------------------------------
// Lista de parámetros
// ---------------------------------------------------------------------------

#[test]
fn tracking_params_cover_contract_list() {
    let required = [
        "utm_source",
        "utm_medium",
        "utm_campaign",
        "utm_term",
        "utm_content",
        "utm_id",
        "utm_name",
        "utm_cid",
        "utm_reader",
        "utm_referrer",
        "utm_social",
        "utm_social-type",
        "utm_brand",
        "utm_pubreferrer",
        "utm_swu",
        "fbclid",
        "gclid",
        "gbraid",
        "wbraid",
        "dclid",
        "gclsrc",
        "msclkid",
        "twclid",
        "ttclid",
        "li_fat_id",
        "mc_cid",
        "mc_eid",
        "yclid",
        "_openstat",
        "igshid",
        "mkt_tok",
        "vero_id",
        "vero_conv",
        "oly_enc_id",
        "oly_anon_id",
        "rb_clickid",
        "s_cid",
        "wickedid",
        "epic_mid",
        "epic_rid",
        "epic_ses",
        "irclickid",
        "mtm_source",
        "mtm_medium",
        "mtm_campaign",
        "mtm_content",
        "mtm_cid",
        "mtm_group",
        "mtm_placement",
        "pk_source",
        "pk_medium",
        "pk_campaign",
        "pk_content",
        "pk_kwd",
        "pk_cid",
        "hsa_acc",
        "hsa_cam",
        "hsa_grp",
        "hsa_ad",
        "hsa_src",
        "hsa_tgt",
        "hsa_kw",
        "hsa_mt",
        "hsa_net",
        "hsa_ver",
    ];
    let list = PrivacyEngine::tracking_params();
    assert!(list.len() >= required.len());
    for name in required {
        assert!(list.contains(&name), "falta {name} en tracking_params()");
    }
    // Sin duplicados y todo en minúsculas.
    let mut sorted: Vec<&str> = list.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(
        sorted.len(),
        list.len(),
        "tracking_params() tiene duplicados"
    );
    for name in list {
        assert_eq!(*name, name.to_lowercase(), "{name} no está en minúsculas");
    }
}

// ---------------------------------------------------------------------------
// clean_url
// ---------------------------------------------------------------------------

#[test]
fn clean_url_removes_common_trackers_and_keeps_order() {
    let e = engine();
    let input =
        "https://shop.example.com/path?a=1&utm_source=news&utm_medium=email&utm_campaign=spring\
&utm_term=t&utm_content=c&utm_id=i&utm_name=n&utm_cid=x&utm_reader=r&utm_referrer=ref&utm_social=s\
&utm_social-type=st&utm_brand=b&utm_pubreferrer=pr&utm_swu=sw&b=two&fbclid=FB&gclid=G&gbraid=GB\
&wbraid=WB&dclid=D&gclsrc=GS&msclkid=M&twclid=TW&ttclid=TT&li_fat_id=LI&mc_cid=MC1&mc_eid=MC2\
&yclid=Y&_openstat=O&igshid=IG&mkt_tok=MT&vero_id=V1&vero_conv=V2&oly_enc_id=OE&oly_anon_id=OA\
&rb_clickid=RB&s_cid=SC&wickedid=W&epic_mid=EM&epic_rid=ER&epic_ses=ES&irclickid=IR&mtm_source=1\
&mtm_medium=2&mtm_campaign=3&mtm_content=4&mtm_cid=5&mtm_group=6&mtm_placement=7&pk_source=1\
&pk_medium=2&pk_campaign=3&pk_content=4&pk_kwd=5&pk_cid=6&hsa_acc=1&hsa_cam=2&hsa_grp=3&hsa_ad=4\
&hsa_src=5&hsa_tgt=6&hsa_kw=7&hsa_mt=8&hsa_net=9&hsa_ver=10&utm_anything=custom&hsa_custom=x\
&pk_custom=y&mtm_custom=z&keep=ok#frag";

    let (clean, removed_name) = removed(input, &e);
    assert_eq!(
        clean,
        "https://shop.example.com/path?a=1&b=two&keep=ok#frag"
    );
    assert_eq!(removed_name.len(), 69);
    assert_eq!(removed_name[0], "utm_source");
    assert_eq!(removed_name[14], "utm_swu");
    assert_eq!(removed_name[15], "fbclid");
    for expected in [
        "utm_source",
        "utm_social-type",
        "fbclid",
        "hsa_ver",
        "utm_anything",
        "hsa_custom",
        "pk_custom",
        "mtm_custom",
        "mtm_placement",
        "pk_kwd",
    ] {
        assert!(
            removed_name.iter().any(|n| n == expected),
            "no se eliminó {expected}"
        );
    }
    assert!(!removed_name
        .iter()
        .any(|n| n == "a" || n == "b" || n == "keep"));
}

#[test]
fn clean_url_preserves_values_encoding_duplicates_and_fragment() {
    let e = engine();
    let input = "https://example.com/p?a=1&utm_source=x&b=%20hello%2Bworld&a=2&fbclid=abc&c=a+b#section?utm_source=keep&x=1";
    let (clean, rem) = removed(input, &e);
    assert_eq!(
        clean,
        "https://example.com/p?a=1&b=%20hello%2Bworld&a=2&c=a+b#section?utm_source=keep&x=1"
    );
    assert_eq!(rem, vec!["utm_source".to_string(), "fbclid".to_string()]);
}

#[test]
fn clean_url_no_changes_returns_exact_original() {
    let e = engine();
    for input in [
        "HTTPS://Example.COM:443/a/../b?x=1&y=%7e&z=a+b#Frag",
        "https://example.com/?x=1&y=2",
        "https://example.com/?",
        "https://example.com/",
        "https://example.com/#utm_source=frag",
        "https://example.com/path;utm_source=1",
    ] {
        let (clean, rem) = e.clean_url(input);
        assert_eq!(clean, input, "se modificó {input}");
        assert!(rem.is_empty());
    }
}

#[test]
fn clean_url_only_trackers_drops_query_keeps_fragment() {
    let e = engine();
    assert_eq!(
        e.clean_url("https://example.com/p?utm_source=a&fbclid=b"),
        (
            "https://example.com/p".to_string(),
            vec!["utm_source".to_string(), "fbclid".to_string()]
        )
    );
    assert_eq!(
        e.clean_url("https://example.com/p?utm_source=a#top"),
        (
            "https://example.com/p#top".to_string(),
            vec!["utm_source".to_string()]
        )
    );
    assert_eq!(
        e.clean_url("https://example.com/p?utm_source=a#utm_source=b"),
        (
            "https://example.com/p#utm_source=b".to_string(),
            vec!["utm_source".to_string()]
        )
    );
}

#[test]
fn clean_url_handles_empty_segments_and_unusual_shapes() {
    let e = engine();
    // Segmentos vacíos se limpian al reconstruir (solo si hay algo que quitar).
    assert_eq!(
        e.clean_url("https://example.com/?a=1&&utm_source=2&"),
        (
            "https://example.com/?a=1".to_string(),
            vec!["utm_source".to_string()]
        )
    );
    // Parámetro sin '='.
    assert_eq!(
        e.clean_url("https://example.com/?utm_source&a=1"),
        (
            "https://example.com/?a=1".to_string(),
            vec!["utm_source".to_string()]
        )
    );
    // Nombre vacío se conserva.
    assert_eq!(
        e.clean_url("https://example.com/?=x&utm_source=1"),
        (
            "https://example.com/?=x".to_string(),
            vec!["utm_source".to_string()]
        )
    );
    // El signo '?' sin query no se toca.
    assert_eq!(
        e.clean_url("https://example.com/?"),
        ("https://example.com/?".to_string(), vec![])
    );
    // Un parámetro con nombre de tracker como valor de otro no se toca.
    assert_eq!(
        e.clean_url("https://example.com/?next=utm_source&utm_source=1"),
        (
            "https://example.com/?next=utm_source".to_string(),
            vec!["utm_source".to_string()]
        )
    );
    // Codificación rara no provoca pánico.
    let (u, r) = e.clean_url("https://example.com/?%ZZ=%FF&utm%5Fsource=%E2%9C%93&ok=%");
    assert_eq!(u, "https://example.com/?%ZZ=%FF&ok=%");
    assert_eq!(r, vec!["utm_source".to_string()]);
}

#[test]
fn clean_url_case_insensitive_and_percent_decoded_names() {
    let e = engine();
    let (clean, rem) = e.clean_url(
        "https://example.com/?UTM_Source=1&FbClId=2&%75tm_campaign=3&utm%5Fmedium=4&HSA_CAM=5&Mtm_Source=6&Keep=1",
    );
    assert_eq!(clean, "https://example.com/?Keep=1");
    assert_eq!(
        rem,
        vec![
            "UTM_Source".to_string(),
            "FbClId".to_string(),
            "utm_campaign".to_string(),
            "utm_medium".to_string(),
            "HSA_CAM".to_string(),
            "Mtm_Source".to_string(),
        ]
    );
    // '+' se decodifica como espacio: "utm+source" no es "utm_source".
    assert_eq!(
        e.clean_url("https://example.com/?utm+source=1&a=1"),
        ("https://example.com/?utm+source=1&a=1".to_string(), vec![])
    );
}

#[test]
fn clean_url_allow_params_wins() {
    let mut cfg = PrivacyConfig::default();
    cfg.allow_params = vec!["utm_source".into(), "FBCLID".into(), "my_extra".into()];
    cfg.extra_params = vec!["my_extra".into()];
    let e = PrivacyEngine::new(cfg);

    let (clean, rem) = e.clean_url(
        "https://example.com/?UTM_SOURCE=keep&fbclid=keep&my_extra=keep&gclid=drop&utm_medium=drop",
    );
    assert_eq!(
        clean,
        "https://example.com/?UTM_SOURCE=keep&fbclid=keep&my_extra=keep"
    );
    assert_eq!(rem, vec!["gclid".to_string(), "utm_medium".to_string()]);
}

#[test]
fn clean_url_extra_params_case_insensitive() {
    let mut cfg = PrivacyConfig::default();
    cfg.extra_params = vec!["MyTracker".into(), "ref_code".into()];
    let e = PrivacyEngine::new(cfg);

    let (clean, rem) =
        e.clean_url("https://example.com/?MYTRACKER=1&ref_code=abc&REF_CODE=def&other=1&fbclid=z");
    assert_eq!(clean, "https://example.com/?other=1");
    assert_eq!(
        rem,
        vec![
            "MYTRACKER".to_string(),
            "ref_code".to_string(),
            "REF_CODE".to_string(),
            "fbclid".to_string(),
        ]
    );
}

#[test]
fn clean_url_ignores_relative_and_non_http_urls() {
    let e = engine();
    for input in [
        "/relative/path?utm_source=1",
        "relative?utm_source=1",
        "//example.com/?utm_source=1",
        "not a url at all",
        "",
        "ftp://example.com/?utm_source=1",
        "file:///tmp/x?utm_source=1",
        "data:text/plain,utm_source=1",
        "mailto:user@example.com?utm_source=1",
        "javascript:alert(1)?utm_source=1",
    ] {
        let (clean, rem) = e.clean_url(input);
        assert_eq!(clean, input);
        assert!(rem.is_empty());
    }
}

#[test]
fn clean_url_respects_flags() {
    let mut cfg = PrivacyConfig::default();
    cfg.strip_tracking_params = false;
    let e = PrivacyEngine::new(cfg);
    assert_eq!(
        e.clean_url("https://example.com/?utm_source=1"),
        ("https://example.com/?utm_source=1".to_string(), vec![])
    );

    let mut cfg = PrivacyConfig::default();
    cfg.enabled = false;
    let e = PrivacyEngine::new(cfg);
    assert_eq!(
        e.clean_url("https://example.com/?utm_source=1"),
        ("https://example.com/?utm_source=1".to_string(), vec![])
    );
}

#[test]
fn clean_url_keeps_userinfo_and_ports() {
    let e = engine();
    assert_eq!(
        e.clean_url("https://user:pass@example.com:8443/p?utm_source=1&x=2#h"),
        (
            "https://user:pass@example.com:8443/p?x=2#h".to_string(),
            vec!["utm_source".to_string()]
        )
    );
}

// ---------------------------------------------------------------------------
// sanitize_request: deshabilitado
// ---------------------------------------------------------------------------

#[test]
fn disabled_returns_everything_untouched() {
    let mut cfg = PrivacyConfig::default();
    cfg.enabled = false;
    cfg.https_upgrade = true;
    cfg.send_dnt = true;
    cfg.disable_webrtc = true;
    cfg.referrer_policy = ReferrerPolicy::StripAll;
    let e = PrivacyEngine::new(cfg);

    let incoming = headers(&[
        ("Referer", "https://a.example/secret"),
        ("X-Client-Data", "abc"),
        ("Sec-CH-UA-Model", "Pixel"),
        ("DNT", "0"),
        ("User-Agent", "KurufTest"),
    ]);
    let res = e.sanitize_request(
        "http://example.com/?utm_source=1",
        Some("https://a.example/page"),
        &incoming,
    );
    assert_eq!(res.url, "http://example.com/?utm_source=1");
    assert_eq!(res.headers, incoming);
    assert!(res.changes.is_empty());
    assert!(!res.url_changed);
    assert!(!res.upgraded);
    assert_eq!(e.hardening_js(), "");
}

#[test]
fn hardening_disabled_flag_returns_empty() {
    let mut cfg = PrivacyConfig::default();
    cfg.hardening_js = false;
    let e = PrivacyEngine::new(cfg);
    assert_eq!(e.hardening_js(), "");
}

// ---------------------------------------------------------------------------
// sanitize_request: HTTPS upgrade
// ---------------------------------------------------------------------------

#[test]
fn upgrade_http_to_https() {
    let mut cfg = PrivacyConfig::default();
    cfg.https_upgrade = true;
    cfg.send_gpc = false;
    let e = PrivacyEngine::new(cfg);

    let res = e.sanitize_request("http://example.com/a/b?utm_source=x&ok=1#frag", None, &[]);
    assert_eq!(res.url, "https://example.com/a/b?ok=1#frag");
    assert!(res.upgraded);
    assert!(res.url_changed);
    assert_eq!(kinds(&res.changes), vec!["upgraded-https", "removed-param"]);
    assert_eq!(
        res.changes[0].detail,
        "http://example.com/a/b?utm_source=x&ok=1#frag -> https://example.com/a/b?utm_source=x&ok=1#frag"
    );
    assert_eq!(res.changes[1].detail, "utm_source");
}

#[test]
fn upgrade_preserves_original_casing_of_non_scheme_parts() {
    let mut cfg = PrivacyConfig::default();
    cfg.https_upgrade = true;
    let e = PrivacyEngine::new(cfg);
    let res = e.sanitize_request("HTTP://Example.COM:8080/Path?x=1", None, &[]);
    assert_eq!(res.url, "https://Example.COM:8080/Path?x=1");
    assert!(res.upgraded);
}

#[test]
fn upgrade_skips_loopback_and_non_http() {
    let mut cfg = PrivacyConfig::default();
    cfg.https_upgrade = true;
    let e = PrivacyEngine::new(cfg);

    for input in [
        "http://localhost:8787/x",
        "http://localhost/x",
        "http://app.localhost/x",
        "http://127.0.0.1:3000/x",
        "http://127.0.0.1/x",
        "http://[::1]:8787/x",
        "http://[::1]/x",
        "https://example.com/x",
        "ws://example.com/socket",
        "ftp://example.com/file",
        "not a url",
    ] {
        let res = e.sanitize_request(input, None, &[]);
        assert_eq!(res.url, input, "no debía cambiar {input}");
        assert!(!res.upgraded, "no debía marcar upgraded {input}");
        assert!(!res.url_changed);
    }
}

#[test]
fn no_upgrade_by_default() {
    let e = engine();
    let res = e.sanitize_request("http://example.com/x", None, &[]);
    assert_eq!(res.url, "http://example.com/x");
    assert!(!res.upgraded);
    assert!(!res.url_changed);
}

// ---------------------------------------------------------------------------
// sanitize_request: Referer
// ---------------------------------------------------------------------------

fn referer_result(
    policy: ReferrerPolicy,
    document_url: Option<&str>,
    target_url: &str,
    incoming: Option<&str>,
) -> (Option<String>, Vec<String>, Vec<String>) {
    let mut cfg = PrivacyConfig::default();
    cfg.referrer_policy = policy;
    cfg.send_gpc = false;
    let e = PrivacyEngine::new(cfg);
    let mut hdrs: Vec<(String, String)> = Vec::new();
    if let Some(r) = incoming {
        hdrs.push(("Referer".to_string(), r.to_string()));
    }
    let res = e.sanitize_request(target_url, document_url, &hdrs);
    (
        get(&res.headers, "Referer").map(|s| s.to_string()),
        kinds(&res.changes)
            .into_iter()
            .map(|s| s.to_string())
            .collect(),
        res.changes.into_iter().map(|c| c.detail).collect(),
    )
}

#[test]
fn referer_cross_origin_strict_same_site_keeps() {
    let incoming = "https://www.example.com/some/deep/page?q=1";
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some("https://www.example.com/start"),
        "https://static.example.com/app.js",
        Some(incoming),
    );
    assert_eq!(ref_out.as_deref(), Some(incoming));
    assert!(ch.is_empty());
}

#[test]
fn referer_cross_origin_strict_cross_site_rewrites_to_origin() {
    let incoming = "https://news.example.com/article?id=7";
    let (ref_out, ch, details) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some(incoming),
        "https://tracker.other.org/pixel.gif",
        Some(incoming),
    );
    assert_eq!(ref_out.as_deref(), Some("https://news.example.com/"));
    assert_eq!(ch, vec!["rewrote-referrer"]);
    assert_eq!(details, vec!["https://news.example.com/"]);
}

#[test]
fn referer_cross_origin_strict_cross_site_keeps_port() {
    let (ref_out, _, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some("https://news.example.com:8443/a/b"),
        "https://other.example/",
        Some("https://news.example.com:8443/a/b"),
    );
    assert_eq!(ref_out.as_deref(), Some("https://news.example.com:8443/"));
}

#[test]
fn referer_cross_origin_strict_already_origin_no_change() {
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some("https://news.example.com/a/b"),
        "https://other.example/",
        Some("https://news.example.com/"),
    );
    assert_eq!(ref_out.as_deref(), Some("https://news.example.com/"));
    assert!(ch.is_empty());
}

#[test]
fn referer_cross_origin_strict_downgrade_removes() {
    // Mismo site pero https -> http: se quita.
    let (ref_out, ch, details) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some("https://example.com/secure"),
        "http://example.com/insecure",
        Some("https://example.com/secure"),
    );
    assert_eq!(ref_out, None);
    assert_eq!(ch, vec!["removed-referrer"]);
    assert_eq!(details, vec!["https://example.com/secure"]);

    // Cross-site y además downgrade: se quita (no se reescribe).
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some("https://example.com/secure"),
        "http://other.example/x",
        Some("https://example.com/secure"),
    );
    assert_eq!(ref_out, None);
    assert_eq!(ch, vec!["removed-referrer"]);

    // http -> https no es downgrade.
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some("http://example.com/page"),
        "https://example.com/page",
        Some("http://example.com/page"),
    );
    assert_eq!(ref_out.as_deref(), Some("http://example.com/page"));
    assert!(ch.is_empty());
}

#[test]
fn referer_cross_origin_strict_uses_public_suffix_list() {
    // Mismo eTLD+1 (example.co.uk) aunque distinto subdominio.
    let incoming = "https://a.example.co.uk/x";
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some(incoming),
        "https://b.example.co.uk/y",
        Some(incoming),
    );
    assert_eq!(ref_out.as_deref(), Some(incoming));
    assert!(ch.is_empty());

    // Distinto eTLD+1: se reescribe.
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some(incoming),
        "https://other.co.uk/y",
        Some(incoming),
    );
    assert_eq!(ref_out.as_deref(), Some("https://a.example.co.uk/"));
    assert_eq!(ch, vec!["rewrote-referrer"]);
}

#[test]
fn referer_cross_origin_strict_localhost_and_ips_fallback() {
    // localhost: mismo host (aunque distinto puerto) => same-site.
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some("http://localhost:3000/page"),
        "http://localhost:4000/api",
        Some("http://localhost:3000/page"),
    );
    assert_eq!(ref_out.as_deref(), Some("http://localhost:3000/page"));
    assert!(ch.is_empty());

    // Misma IP => same-site; distinto puerto no importa.
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some("http://127.0.0.1:3000/page"),
        "http://127.0.0.1:4000/api",
        Some("http://127.0.0.1:3000/page"),
    );
    assert_eq!(ref_out.as_deref(), Some("http://127.0.0.1:3000/page"));
    assert!(ch.is_empty());

    // localhost vs 127.0.0.1 => distinto site => rewrite al origen.
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some("http://127.0.0.1:3000/page"),
        "http://localhost:4000/api",
        Some("http://127.0.0.1:3000/page"),
    );
    assert_eq!(ref_out.as_deref(), Some("http://127.0.0.1:3000/"));
    assert_eq!(ch, vec!["rewrote-referrer"]);

    // IPv6 loopback: mismo host.
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some("http://[::1]:3000/page"),
        "http://[::1]:4000/api",
        Some("http://[::1]:3000/page"),
    );
    assert_eq!(ref_out.as_deref(), Some("http://[::1]:3000/page"));
    assert!(ch.is_empty());
}

#[test]
fn referer_without_document_url_keeps_incoming_for_strict_and_same_origin() {
    for policy in [
        ReferrerPolicy::CrossOriginStrict,
        ReferrerPolicy::SameOrigin,
    ] {
        let incoming = "https://news.example.com/a/b";
        let (ref_out, ch, _) =
            referer_result(policy, None, "https://other.example/", Some(incoming));
        assert_eq!(ref_out.as_deref(), Some(incoming), "{policy:?}");
        assert!(ch.is_empty(), "{policy:?}");
    }
}

#[test]
fn referer_without_incoming_header_is_not_invented() {
    for policy in [
        ReferrerPolicy::Off,
        ReferrerPolicy::CrossOriginStrict,
        ReferrerPolicy::SameOrigin,
        ReferrerPolicy::StripAll,
    ] {
        let (ref_out, ch, _) = referer_result(
            policy,
            Some("https://news.example.com/a/b"),
            "https://other.example/",
            None,
        );
        assert_eq!(ref_out, None, "{policy:?}");
        assert!(ch.is_empty(), "{policy:?}");
    }
}

#[test]
fn referer_same_origin_policy() {
    // Mismo origen exacto => conserva.
    let incoming = "https://example.com:8443/a/b?c=1";
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::SameOrigin,
        Some("https://example.com:8443/start"),
        "https://example.com:8443/other",
        Some(incoming),
    );
    assert_eq!(ref_out.as_deref(), Some(incoming));
    assert!(ch.is_empty());

    // Mismo origen con puerto por defecto explícito/omitido.
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::SameOrigin,
        Some("https://example.com:443/start"),
        "https://example.com/other",
        Some("https://example.com/a"),
    );
    assert_eq!(ref_out.as_deref(), Some("https://example.com/a"));
    assert!(ch.is_empty());

    // Distinto subdominio => quita.
    let (ref_out, ch, details) = referer_result(
        ReferrerPolicy::SameOrigin,
        Some("https://www.example.com/start"),
        "https://api.example.com/other",
        Some("https://www.example.com/start"),
    );
    assert_eq!(ref_out, None);
    assert_eq!(ch, vec!["removed-referrer"]);
    assert_eq!(details, vec!["https://www.example.com/start"]);

    // Distinto esquema => quita.
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::SameOrigin,
        Some("http://example.com/start"),
        "https://example.com/other",
        Some("http://example.com/start"),
    );
    assert_eq!(ref_out, None);
    assert_eq!(ch, vec!["removed-referrer"]);

    // Distinto puerto => quita.
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::SameOrigin,
        Some("https://example.com:8443/start"),
        "https://example.com/other",
        Some("https://example.com:8443/start"),
    );
    assert_eq!(ref_out, None);
    assert_eq!(ch, vec!["removed-referrer"]);
}

#[test]
fn referer_strip_all_always_removes() {
    // Con document_url.
    let (ref_out, ch, details) = referer_result(
        ReferrerPolicy::StripAll,
        Some("https://example.com/page"),
        "https://example.com/other",
        Some("https://example.com/page"),
    );
    assert_eq!(ref_out, None);
    assert_eq!(ch, vec!["removed-referrer"]);
    assert_eq!(details, vec!["https://example.com/page"]);

    // Sin document_url también (quitar siempre).
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::StripAll,
        None,
        "https://example.com/other",
        Some("https://example.com/page"),
    );
    assert_eq!(ref_out, None);
    assert_eq!(ch, vec!["removed-referrer"]);
}

#[test]
fn referer_off_keeps_everything() {
    let incoming = "https://a.example/very/secret?x=1";
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::Off,
        Some("https://a.example/page"),
        "http://b.example/plain",
        Some(incoming),
    );
    assert_eq!(ref_out.as_deref(), Some(incoming));
    assert!(ch.is_empty());
}

#[test]
fn referer_header_name_is_case_insensitive() {
    let mut cfg = PrivacyConfig::default();
    cfg.send_gpc = false;
    let e = PrivacyEngine::new(cfg);
    let res = e.sanitize_request(
        "https://other.example/",
        Some("https://news.example.com/a/b"),
        &headers(&[("referer", "https://news.example.com/a/b")]),
    );
    assert_eq!(
        get(&res.headers, "referer"),
        Some("https://news.example.com/")
    );
    assert_eq!(res.headers[0].0, "referer");
    assert_eq!(kinds(&res.changes), vec!["rewrote-referrer"]);
}

#[test]
fn referer_invalid_document_url_keeps_incoming() {
    let incoming = "https://news.example.com/a/b";
    let (ref_out, ch, _) = referer_result(
        ReferrerPolicy::CrossOriginStrict,
        Some("not a url"),
        "https://other.example/",
        Some(incoming),
    );
    assert_eq!(ref_out.as_deref(), Some(incoming));
    assert!(ch.is_empty());
}

// ---------------------------------------------------------------------------
// GPC / DNT
// ---------------------------------------------------------------------------

#[test]
fn gpc_added_by_default_at_end() {
    let e = engine();
    let res = e.sanitize_request(
        "https://example.com/",
        None,
        &headers(&[("User-Agent", "X"), ("Accept", "*/*")]),
    );
    assert_eq!(
        res.headers,
        headers(&[("User-Agent", "X"), ("Accept", "*/*"), ("Sec-GPC", "1")])
    );
    assert_eq!(kinds(&res.changes), vec!["added-gpc"]);
    assert_eq!(res.changes[0].detail, "1");
    assert!(!res.url_changed);
}

#[test]
fn gpc_replaces_in_place_and_is_idempotent() {
    let e = engine();
    let res = e.sanitize_request(
        "https://example.com/",
        None,
        &headers(&[("A", "1"), ("sec-gpc", "0"), ("B", "2")]),
    );
    assert_eq!(
        res.headers,
        headers(&[("A", "1"), ("sec-gpc", "1"), ("B", "2")])
    );
    assert_eq!(kinds(&res.changes), vec!["added-gpc"]);

    // Ya presente con "1": no cambia nada ni duplica.
    let res = e.sanitize_request(
        "https://example.com/",
        None,
        &headers(&[("A", "1"), ("Sec-GPC", "1"), ("B", "2")]),
    );
    assert_eq!(
        res.headers,
        headers(&[("A", "1"), ("Sec-GPC", "1"), ("B", "2")])
    );
    assert!(res.changes.is_empty());
}

#[test]
fn gpc_disabled_leaves_existing_untouched_and_adds_nothing() {
    let mut cfg = PrivacyConfig::default();
    cfg.send_gpc = false;
    let e = PrivacyEngine::new(cfg);

    let res = e.sanitize_request("https://example.com/", None, &headers(&[("Sec-GPC", "0")]));
    assert_eq!(res.headers, headers(&[("Sec-GPC", "0")]));
    assert!(res.changes.is_empty());

    let res = e.sanitize_request("https://example.com/", None, &headers(&[("A", "1")]));
    assert_eq!(res.headers, headers(&[("A", "1")]));
    assert!(res.changes.is_empty());
}

#[test]
fn dnt_added_when_enabled() {
    let mut cfg = PrivacyConfig::default();
    cfg.send_dnt = true;
    let e = PrivacyEngine::new(cfg);

    let res = e.sanitize_request("https://example.com/", None, &headers(&[("A", "1")]));
    assert_eq!(
        res.headers,
        headers(&[("A", "1"), ("Sec-GPC", "1"), ("DNT", "1")])
    );
    assert_eq!(kinds(&res.changes), vec!["added-gpc", "added-dnt"]);
}

#[test]
fn dnt_replaced_in_place_when_enabled() {
    let mut cfg = PrivacyConfig::default();
    cfg.send_dnt = true;
    let e = PrivacyEngine::new(cfg);

    let res = e.sanitize_request(
        "https://example.com/",
        None,
        &headers(&[("DNT", "0"), ("A", "1"), ("Sec-GPC", "1")]),
    );
    assert_eq!(
        res.headers,
        headers(&[("DNT", "1"), ("A", "1"), ("Sec-GPC", "1")])
    );
    assert_eq!(kinds(&res.changes), vec!["added-dnt"]);

    // Ya "1": sin cambios.
    let res = e.sanitize_request(
        "https://example.com/",
        None,
        &headers(&[("dnt", "1"), ("Sec-GPC", "1")]),
    );
    assert_eq!(res.headers, headers(&[("dnt", "1"), ("Sec-GPC", "1")]));
    assert!(res.changes.is_empty());
}

#[test]
fn dnt_removed_when_disabled() {
    let e = engine(); // send_dnt = false, send_gpc = true
    let res = e.sanitize_request(
        "https://example.com/",
        None,
        &headers(&[("A", "1"), ("DNT", "1"), ("Sec-GPC", "1"), ("B", "2")]),
    );
    assert_eq!(
        res.headers,
        headers(&[("A", "1"), ("Sec-GPC", "1"), ("B", "2")])
    );
    assert_eq!(kinds(&res.changes), vec!["stripped-header"]);
    assert_eq!(res.changes[0].detail, "DNT");
}

// ---------------------------------------------------------------------------
// Cabeceras de rastreo
// ---------------------------------------------------------------------------

#[test]
fn is_tracking_header_case_insensitive() {
    for name in [
        "X-Client-Data",
        "x-client-data",
        "X-CHROME-CONNECTED",
        "x-chrome-variations",
    ] {
        assert!(PrivacyEngine::is_tracking_header(name), "{name}");
    }
    for name in [
        "X-Client-Data-Extra",
        "X-Chrome",
        "Client-Data",
        "User-Agent",
        "Sec-CH-UA",
        "",
    ] {
        assert!(!PrivacyEngine::is_tracking_header(name), "{name}");
    }
}

#[test]
fn strips_tracking_headers_preserving_order() {
    let e = engine();
    let res = e.sanitize_request(
        "https://example.com/",
        None,
        &headers(&[
            ("User-Agent", "UA"),
            ("X-Client-Data", "CgII"),
            ("Accept", "*/*"),
            ("x-chrome-connected", "source_id=123"),
            ("X-Chrome-Variations", "abc"),
            ("X-Client-Data-Extra", "keep"),
            ("Sec-GPC", "1"),
        ]),
    );
    assert_eq!(
        res.headers,
        headers(&[
            ("User-Agent", "UA"),
            ("Accept", "*/*"),
            ("X-Client-Data-Extra", "keep"),
            ("Sec-GPC", "1"),
        ])
    );
    assert_eq!(
        kinds(&res.changes),
        vec!["stripped-header", "stripped-header", "stripped-header"]
    );
    let details: Vec<&str> = res.changes.iter().map(|c| c.detail.as_str()).collect();
    assert_eq!(
        details,
        vec!["X-Client-Data", "x-chrome-connected", "X-Chrome-Variations"]
    );
}

#[test]
fn tracking_headers_kept_when_flag_disabled() {
    let mut cfg = PrivacyConfig::default();
    cfg.strip_tracking_headers = false;
    cfg.send_gpc = false;
    let e = PrivacyEngine::new(cfg);
    let incoming = headers(&[("X-Client-Data", "CgII"), ("X-Chrome-Connected", "x")]);
    let res = e.sanitize_request("https://example.com/", None, &incoming);
    assert_eq!(res.headers, incoming);
    assert!(res.changes.is_empty());
}

// ---------------------------------------------------------------------------
// Client hints
// ---------------------------------------------------------------------------

const HIGH_ENTROPY: [&str; 8] = [
    "Sec-CH-UA-Full-Version",
    "Sec-CH-UA-Full-Version-List",
    "Sec-CH-UA-Arch",
    "Sec-CH-UA-Bitness",
    "Sec-CH-UA-Model",
    "Sec-CH-UA-Platform-Version",
    "Sec-CH-UA-Wow64",
    "Sec-CH-UA-Form-Factors",
];

fn hint_headers() -> Vec<(String, String)> {
    let mut v = vec![
        (
            "Sec-CH-UA".to_string(),
            "\"Chromium\";v=\"130\"".to_string(),
        ),
        ("Sec-CH-UA-Mobile".to_string(), "?0".to_string()),
        ("Sec-CH-UA-Platform".to_string(), "\"Windows\"".to_string()),
        (
            "Sec-CH-Prefers-Color-Scheme".to_string(),
            "dark".to_string(),
        ),
    ];
    for (i, name) in HIGH_ENTROPY.iter().enumerate() {
        v.push((name.to_string(), format!("v{i}")));
    }
    v.push(("User-Agent".to_string(), "UA".to_string()));
    v
}

#[test]
fn client_hints_minimize_removes_only_high_entropy() {
    let mut cfg = PrivacyConfig::default();
    cfg.send_gpc = false;
    cfg.client_hints = ClientHintsMode::Minimize;
    let e = PrivacyEngine::new(cfg);

    let res = e.sanitize_request("https://example.com/", None, &hint_headers());
    let names: Vec<&str> = res.headers.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "Sec-CH-UA",
            "Sec-CH-UA-Mobile",
            "Sec-CH-UA-Platform",
            "Sec-CH-Prefers-Color-Scheme",
            "User-Agent",
        ]
    );
    assert_eq!(res.changes.len(), HIGH_ENTROPY.len());
    assert!(res
        .changes
        .iter()
        .all(|c| c.kind == PrivacyChangeKind::StrippedHeader));
    for name in HIGH_ENTROPY {
        assert!(
            res.changes.iter().any(|c| c.detail == name),
            "no se registró {name}"
        );
    }
    // Minúsculas también se reconocen.
    let res = e.sanitize_request(
        "https://example.com/",
        None,
        &headers(&[
            ("sec-ch-ua-model", "X"),
            ("SEC-CH-UA-ARCH", "arm"),
            ("sec-ch-ua", "y"),
        ]),
    );
    assert_eq!(res.headers, headers(&[("sec-ch-ua", "y")]));
    assert_eq!(res.changes.len(), 2);
}

#[test]
fn client_hints_allow_touches_nothing() {
    let mut cfg = PrivacyConfig::default();
    cfg.send_gpc = false;
    cfg.client_hints = ClientHintsMode::Allow;
    let e = PrivacyEngine::new(cfg);

    let incoming = hint_headers();
    let res = e.sanitize_request("https://example.com/", None, &incoming);
    assert_eq!(res.headers, incoming);
    assert!(res.changes.is_empty());
}

#[test]
fn client_hints_disable_removes_all_sec_ch_ua() {
    let mut cfg = PrivacyConfig::default();
    cfg.send_gpc = false;
    cfg.client_hints = ClientHintsMode::Disable;
    let e = PrivacyEngine::new(cfg);

    let res = e.sanitize_request("https://example.com/", None, &hint_headers());
    let names: Vec<&str> = res.headers.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(names, vec!["Sec-CH-Prefers-Color-Scheme", "User-Agent"]);
    // 3 client hints de baja entropía (Sec-CH-UA, -Mobile, -Platform) + 8 de alta.
    assert_eq!(res.changes.len(), 3 + 8);
    assert!(res
        .changes
        .iter()
        .all(|c| c.kind == PrivacyChangeKind::StrippedHeader));

    // Otras cabeceras sec-ch-* que no son sec-ch-ua se conservan.
    let res = e.sanitize_request(
        "https://example.com/",
        None,
        &headers(&[
            ("Sec-CH-Width", "100"),
            ("Sec-CH-Prefers-Reduced-Motion", "no-preference"),
            ("sec-ch-ua-mobile", "?1"),
            ("sec-ch-ua-platform", "\"Linux\""),
            ("Sec-CH-UA", "x"),
        ]),
    );
    assert_eq!(
        res.headers,
        headers(&[
            ("Sec-CH-Width", "100"),
            ("Sec-CH-Prefers-Reduced-Motion", "no-preference"),
        ])
    );
}

// ---------------------------------------------------------------------------
// Pipeline completo
// ---------------------------------------------------------------------------

#[test]
fn full_pipeline_combined() {
    let mut cfg = PrivacyConfig::default();
    cfg.https_upgrade = true;
    cfg.send_dnt = true;
    cfg.disable_webrtc = true;
    cfg.allow_params = vec!["utm_source".into()];
    let e = PrivacyEngine::new(cfg);

    let incoming = headers(&[
        ("Host", "example.com"),
        ("Referer", "https://news.other.org/article?utm_source=keep"),
        ("X-Client-Data", "abc"),
        ("Sec-CH-UA-Model", "Pixel 9"),
        ("Sec-CH-UA-Platform", "\"Android\""),
        ("Accept-Language", "es-ES"),
    ]);
    let res: SanitizedRequest = e.sanitize_request(
        "http://example.com/page?utm_source=keep&utm_medium=email&fbclid=1&q=rust#top",
        Some("https://news.other.org/article?utm_source=keep"),
        &incoming,
    );

    assert_eq!(
        res.url,
        "https://example.com/page?utm_source=keep&q=rust#top"
    );
    assert!(res.upgraded);
    assert!(res.url_changed);
    assert_eq!(
        res.headers,
        headers(&[
            ("Host", "example.com"),
            ("Referer", "https://news.other.org/"),
            ("Sec-CH-UA-Platform", "\"Android\""),
            ("Accept-Language", "es-ES"),
            ("Sec-GPC", "1"),
            ("DNT", "1"),
        ])
    );
    assert_eq!(
        kinds(&res.changes),
        vec![
            "upgraded-https",
            "removed-param",
            "removed-param",
            "rewrote-referrer",
            "stripped-header",
            "stripped-header",
            "added-gpc",
            "added-dnt",
        ]
    );
    let details: Vec<&str> = res.changes.iter().map(|c| c.detail.as_str()).collect();
    assert_eq!(
        details,
        vec![
            "http://example.com/page?utm_source=keep&utm_medium=email&fbclid=1&q=rust#top -> https://example.com/page?utm_source=keep&utm_medium=email&fbclid=1&q=rust#top",
            "utm_medium",
            "fbclid",
            "https://news.other.org/",
            "X-Client-Data",
            "Sec-CH-UA-Model",
            "1",
            "1",
        ]
    );
}

#[test]
fn invalid_url_in_sanitize_is_untouched_but_headers_processed() {
    let e = engine();
    let res = e.sanitize_request("not a url?utm_source=1", None, &headers(&[("A", "1")]));
    assert_eq!(res.url, "not a url?utm_source=1");
    assert!(!res.url_changed);
    assert_eq!(res.headers, headers(&[("A", "1"), ("Sec-GPC", "1")]));
}

#[test]
fn sanitize_is_idempotent() {
    let mut cfg = PrivacyConfig::default();
    cfg.https_upgrade = true;
    cfg.send_dnt = true;
    cfg.client_hints = ClientHintsMode::Minimize;
    let e = PrivacyEngine::new(cfg);

    let first = e.sanitize_request(
        "http://sub.example.com/p?utm_source=1&x=2",
        Some("https://www.example.com/page"),
        &headers(&[("Referer", "https://www.example.com/page"), ("DNT", "0")]),
    );
    let second = e.sanitize_request(
        &first.url,
        Some("https://www.example.com/page"),
        &first.headers,
    );
    assert_eq!(second.url, first.url);
    assert_eq!(second.headers, first.headers);
    assert!(second.changes.is_empty());
    assert!(!second.url_changed);
    assert!(!second.upgraded);
}

// ---------------------------------------------------------------------------
// hardening_js
// ---------------------------------------------------------------------------

#[test]
fn hardening_js_default_contains_gpc_only() {
    let js = engine().hardening_js();
    assert!(js.starts_with("(function () {"), "{js}");
    assert!(js.trim_end().ends_with("})();"));
    assert!(js.contains("'use strict';"));
    assert!(js.contains("try {"));
    assert!(js.contains("catch"));
    assert!(js.contains("globalPrivacyControl"));
    assert!(js.contains("Navigator.prototype"));
    assert!(js.contains("return true;"));
    assert!(!js.contains("doNotTrack"));
    assert!(!js.contains("RTCPeerConnection"));
    assert!(!js.contains("webkitRTCPeerConnection"));
    assert!(!js.contains("mozRTCPeerConnection"));
    // Seguro para incrustar en HTML.
    assert!(!js.contains("</"));
    assert!(!js.contains("<script"));
    // ES5-ish: sin flechas, plantillas ni let/const.
    assert!(!js.contains("=>"));
    assert!(!js.contains('`'));
    assert!(!js.contains("let "));
    assert!(!js.contains("const "));
}

#[test]
fn hardening_js_respects_flags() {
    let mut cfg = PrivacyConfig::default();
    cfg.send_gpc = false;
    cfg.send_dnt = true;
    let js = PrivacyEngine::new(cfg).hardening_js();
    assert!(!js.contains("globalPrivacyControl"));
    assert!(js.contains("doNotTrack"));
    assert!(js.contains("return '1';"));
    assert!(!js.contains("RTCPeerConnection"));

    let mut cfg = PrivacyConfig::default();
    cfg.disable_webrtc = true;
    let js = PrivacyEngine::new(cfg).hardening_js();
    assert!(js.contains("globalPrivacyControl"));
    assert!(js.contains("'RTCPeerConnection'"));
    assert!(js.contains("'webkitRTCPeerConnection'"));
    assert!(js.contains("'mozRTCPeerConnection'"));
    assert!(js.contains("undefined"));
    assert!(!js.contains("doNotTrack"));

    let mut cfg = PrivacyConfig::default();
    cfg.send_dnt = true;
    cfg.disable_webrtc = true;
    let js = PrivacyEngine::new(cfg).hardening_js();
    assert!(js.contains("globalPrivacyControl"));
    assert!(js.contains("doNotTrack"));
    assert!(js.contains("webkitRTCPeerConnection"));
    assert!(!js.contains("</"));

    // Todo desactivado salvo hardening: IIFE vacía pero válida.
    let mut cfg = PrivacyConfig::default();
    cfg.send_gpc = false;
    cfg.send_dnt = false;
    cfg.disable_webrtc = false;
    let js = PrivacyEngine::new(cfg).hardening_js();
    assert!(js.starts_with("(function () {"));
    assert!(js.trim_end().ends_with("})();"));
    assert!(!js.contains("globalPrivacyControl"));
}
