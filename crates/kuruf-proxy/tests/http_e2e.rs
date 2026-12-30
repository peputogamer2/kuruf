// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de integración HTTP de extremo a extremo: origen local + proxy real +
//! cliente HTTP/1.1 crudo. Todo offline (solo loopback).

mod common;

use std::time::Duration;

use common::*;
use kuruf_engine::ReferrerPolicy;
use kuruf_proxy::{ProxyError, ProxyOptions};
use tokio::io::AsyncReadExt;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn blocks_before_connecting_and_serves_brand_page_for_documents() {
    let origin = spawn_http_origin().await;
    let list = "\
||ads.test^$third-party
||blocked.test^
||wsblocked.test^$websocket
||redirbad.test^$redirect=noop-1s.mp4
";
    let shield = make_shield(list, |_| {});
    let proxy = TestProxy::start(shield.clone(), true, true).await;
    let mut conn = ClientConn::connect(proxy.addr).await;

    // 1) Subrecurso de terceros bloqueado. `ads.test` no existe en DNS: si el proxy
    // intentara conectar obtendríamos 502 (o tardaría); esperamos 204 inmediato.
    let referer = format!("http://{}/page", origin.addr);
    let raw = build_request(
        "GET",
        "http://ads.test/banner.js",
        &[
            ("Host", "ads.test"),
            ("Referer", &referer),
            ("Sec-Fetch-Dest", "script"),
            ("Accept", "*/*"),
        ],
        &[],
    );
    let started = std::time::Instant::now();
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 204, "cuerpo: {}", resp.body_text());
    assert!(resp.body.is_empty());
    assert_eq!(
        resp.header("content-length"),
        None,
        "204 no debe llevar Content-Length"
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "el bloqueo debe ocurrir antes de conectar"
    );

    // 2) Documento bloqueado → 403 HTML de marca, con URL y filtro escapados.
    let raw = build_request(
        "GET",
        "http://blocked.test/",
        &[("Host", "blocked.test"), ("Accept", "text/html")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 403);
    assert!(resp
        .header("content-type")
        .unwrap_or("")
        .starts_with("text/html"));
    assert_eq!(resp.header("cache-control"), Some("no-store"));
    assert_eq!(
        resp.header("content-length")
            .and_then(|v| v.parse::<usize>().ok()),
        Some(resp.body.len())
    );
    let body = resp.body_text();
    assert!(body.contains("Kürüf"), "página de marca");
    assert!(body.contains("Bloqueado por Kürüf"));
    assert!(body.contains("http://blocked.test/"));
    assert!(body.contains("||blocked.test^"), "filtro causante visible");
    assert!(!body.contains("<script"), "sin scripts externos ni JS");
    assert!(!body.to_ascii_lowercase().contains("src=\"http"));
    assert!(!body.to_ascii_lowercase().contains("href=\"http"));

    // 2b) Documento por Sec-Fetch-Dest: document (sin Accept) → también 403.
    let raw = build_request(
        "GET",
        "http://blocked.test/otra",
        &[("Host", "blocked.test"), ("Sec-Fetch-Dest", "document")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 403);
    assert!(resp.body_text().contains("Bloqueado por Kürüf"));

    // 3) WebSocket bloqueado (sin DNS) → 204.
    let raw = build_request(
        "GET",
        "http://wsblocked.test/ws",
        &[
            ("Host", "wsblocked.test"),
            ("Upgrade", "websocket"),
            ("Connection", "Upgrade"),
            ("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ=="),
            ("Sec-WebSocket-Version", "13"),
        ],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 204);

    // 4) `$redirect=` con token desconocido (noop-1s.mp4 no existe) → se trata como bloqueo.
    let raw = build_request(
        "GET",
        "http://redirbad.test/x.mp4",
        &[("Host", "redirbad.test"), ("Sec-Fetch-Dest", "video")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 204);

    // Nada de esto tocó el origen.
    assert_eq!(
        origin.state.hits(),
        0,
        "ninguna petición bloqueada debe llegar al origen"
    );

    let stats = shield.stats();
    assert_eq!(stats.blocked_total, 5);
    assert!(stats.requests_total >= 5);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn injects_cosmetics_and_scriptlets_into_html_and_keeps_other_bodies_intact() {
    let origin = spawn_http_origin().await;
    let origin_addr = origin.addr;
    let host = format!("127.0.0.1:{}", origin_addr.port());
    let list = "##.ad-box\n##+js(set-constant, foo, true)\n";
    let shield = make_shield(list, |_| {});
    let proxy = TestProxy::start(shield, true, true).await;
    // Una sola conexión (keep-alive) para todas las peticiones.
    let mut conn = ClientConn::connect(proxy.addr).await;

    // --- /page: HTML con <head> → inyección antes de </head> ---
    let raw = build_request(
        "GET",
        &format!("http://{origin_addr}/page"),
        &[("Host", &host), ("Accept", "text/html")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    assert!(resp
        .header("content-type")
        .unwrap_or("")
        .starts_with("text/html"));
    assert_eq!(
        resp.header("content-length")
            .and_then(|v| v.parse::<usize>().ok()),
        Some(resp.body.len()),
        "Content-Length recalculado tras inyectar"
    );
    let body = resp.body_text();
    let extracted = extract_injection(&body);
    assert_eq!(
        extracted.original, PAGE_HTML,
        "el HTML original queda intacto"
    );
    let injected_css = extracted.css.expect("CSS cosmético inyectado");
    assert!(
        injected_css.contains(".ad-box"),
        "CSS cosmético: {injected_css:?}"
    );
    assert!(injected_css.contains("display: none"));
    let js = extracted.js.expect("JS de página inyectado");
    assert!(
        js.contains("set-constant"),
        "scriptlet set-constant inyectado"
    );
    assert!(js.contains("foo"), "argumentos del scriptlet inyectados");
    assert!(
        js.contains("globalPrivacyControl"),
        "hardening de privacidad incluido en el JS de página"
    );
    assert!(
        !js.to_ascii_lowercase().contains("</script"),
        "el JS inyectado no puede contener un cierre real de script"
    );
    let head_end = body.find("</head>").expect("</head>");
    assert!(
        body.find("<style id=\"kuruf-cosmetic\">").unwrap() < head_end
            && body.find("<script id=\"kuruf-shield\"").unwrap() < head_end,
        "ambos bloques deben insertarse antes de </head>"
    );
    // El origen recibió Host correcto, identidad y GPC.
    let rec = origin.state.last_request().expect("petición registrada");
    assert_eq!(rec.target, "/page");
    assert_eq!(rec.header("host"), Some(host.as_str()));
    assert_eq!(rec.header("accept-encoding"), Some("identity"));
    assert_eq!(rec.header("sec-gpc"), Some("1"));
    assert_eq!(count_headers(&rec.headers, "host"), 1);
    assert_eq!(count_headers(&rec.headers, "accept-encoding"), 1);

    // --- /body-only: sin </head> → antes de </body> ---
    let raw = build_request(
        "GET",
        &format!("http://{origin_addr}/body-only"),
        &[("Host", &host)],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    let body = resp.body_text();
    assert!(body.starts_with(
        "<!doctype html><html><body><p>sin head</p><div class=\"ad-box\">x</div><style id=\"kuruf-cosmetic\">"
    ), "inyección antes de </body>: {body}"
    );
    assert!(body.ends_with("</script>\n</body></html>"));
    assert_eq!(
        resp.header("content-length")
            .and_then(|v| v.parse::<usize>().ok()),
        Some(resp.body.len())
    );

    // --- /fragment: sin </head> ni </body> → al principio ---
    let raw = build_request(
        "GET",
        &format!("http://{origin_addr}/fragment"),
        &[("Host", &host)],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    let body = resp.body_text();
    assert!(body.starts_with("<style id=\"kuruf-cosmetic\">"));
    assert!(body.ends_with(FRAGMENT_HTML));
    assert_eq!(extract_injection(&body).original, FRAGMENT_HTML);

    // --- /app.js: no HTML → sin inyección, bytes exactos ---
    let raw = build_request(
        "GET",
        &format!("http://{origin_addr}/app.js"),
        &[("Host", &host), ("Sec-Fetch-Dest", "script")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body, APP_JS.as_bytes());
    assert_eq!(
        resp.header("content-type"),
        Some("application/javascript; charset=utf-8")
    );
    assert_eq!(
        resp.header("content-length")
            .and_then(|v| v.parse::<usize>().ok()),
        Some(APP_JS.len())
    );
    assert!(!resp.body_text().contains("kuruf-"));

    // --- /image.png: binario → bytes exactos, sin tocar ---
    let raw = build_request(
        "GET",
        &format!("http://{origin_addr}/image.png"),
        &[("Host", &host), ("Sec-Fetch-Dest", "image")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    assert_eq!(resp.header("content-type"), Some("image/png"));
    assert_eq!(resp.body, PNG_BYTES);
    assert_eq!(
        resp.header("content-length")
            .and_then(|v| v.parse::<usize>().ok()),
        Some(PNG_BYTES.len())
    );

    // --- /stream: cuerpo chunked del origen (sin Content-Length) → streaming chunked ---
    let raw = build_request(
        "GET",
        &format!("http://{origin_addr}/stream"),
        &[("Host", &host)],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    assert_eq!(
        resp.header("content-type"),
        Some("application/octet-stream")
    );
    assert_eq!(
        resp.header("transfer-encoding")
            .map(|v| v.to_ascii_lowercase()),
        Some("chunked".to_string()),
        "el pass-through de un cuerpo sin longitud usa chunked"
    );
    assert_eq!(resp.header("content-length"), None);
    assert_eq!(resp.body, b"parte-1-parte-2-parte-3");

    // --- /stream-html: HTML chunked del origen → se bufferiza, inyecta y recalcula CL ---
    let raw = build_request(
        "GET",
        &format!("http://{origin_addr}/stream-html"),
        &[("Host", &host), ("Accept", "text/html")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    assert_eq!(
        resp.header("transfer-encoding"),
        None,
        "al bufferizar e inyectar se envía Content-Length en vez de chunked"
    );
    assert_eq!(
        resp.header("content-length")
            .and_then(|v| v.parse::<usize>().ok()),
        Some(resp.body.len())
    );
    let body = resp.body_text();
    let extracted = extract_injection(&body);
    assert_eq!(extracted.original, PAGE_HTML);
    assert!(extracted.css.expect("CSS inyectado").contains(".ad-box"));
    assert!(extracted.js.expect("JS inyectado").contains("set-constant"));

    // --- HEAD /page: sin cuerpo y sin inyectar; conserva el Content-Length del origen ---
    let raw = build_request(
        "HEAD",
        &format!("http://{origin_addr}/page"),
        &[("Host", &host), ("Accept", "text/html")],
        &[],
    );
    conn.send_raw(&raw).await;
    let resp = conn.read_response(true).await;
    assert_eq!(resp.status, 200);
    assert!(resp.body.is_empty());
    assert_eq!(
        resp.header("content-length")
            .and_then(|v| v.parse::<usize>().ok()),
        Some(PAGE_HTML.len()),
        "HEAD no debe inyectar ni cambiar el tamaño"
    );

    // --- La conexión sigue viva y sincronizada tras todas las respuestas ---
    let raw = build_request(
        "GET",
        &format!("http://{origin_addr}/page"),
        &[("Host", &host), ("Accept", "text/html")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    assert!(resp.body_text().contains("<style id=\"kuruf-cosmetic\">"));
    assert_eq!(
        origin.state.hits(),
        9,
        "page, body-only, fragment, app.js, image.png, stream, stream-html, HEAD /page y page final"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn injection_flags_control_css_and_js_independently() {
    let origin = spawn_http_origin().await;
    let origin_addr = origin.addr;
    let host = format!("127.0.0.1:{}", origin_addr.port());
    let list = "##.ad-box\n##+js(set-constant, foo, true)\n";
    let raw = build_request(
        "GET",
        &format!("http://{origin_addr}/page"),
        &[("Host", &host), ("Accept", "text/html")],
        &[],
    );

    // Solo CSS (sin scriptlets, tampoco hardening).
    {
        let proxy = TestProxy::start(make_shield(list, |_| {}), true, false).await;
        let mut conn = ClientConn::connect(proxy.addr).await;
        let resp = conn.request(&raw).await;
        assert_eq!(resp.status, 200);
        let body = resp.body_text();
        assert!(body.contains("<style id=\"kuruf-cosmetic\">"));
        assert!(body.contains(".ad-box"));
        assert!(!body.contains("kuruf-shield"));
        assert!(!body.contains("globalPrivacyControl"));
        assert_eq!(
            resp.header("content-length")
                .and_then(|v| v.parse::<usize>().ok()),
            Some(resp.body.len())
        );
    }

    // Solo JS (sin CSS cosmético).
    {
        let proxy = TestProxy::start(make_shield(list, |_| {}), false, true).await;
        let mut conn = ClientConn::connect(proxy.addr).await;
        let resp = conn.request(&raw).await;
        assert_eq!(resp.status, 200);
        let body = resp.body_text();
        assert!(!body.contains("kuruf-cosmetic"));
        let extracted = extract_injection(&body);
        assert!(extracted.css.is_none());
        assert!(extracted
            .js
            .as_deref()
            .unwrap_or("")
            .contains("set-constant"));
        assert_eq!(extracted.original, PAGE_HTML);
    }

    // Ninguno de los dos: HTML intacto byte a byte.
    {
        let proxy = TestProxy::start(make_shield(list, |_| {}), false, false).await;
        let mut conn = ClientConn::connect(proxy.addr).await;
        let resp = conn.request(&raw).await;
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body_text(), PAGE_HTML);
        assert_eq!(
            resp.header("content-length")
                .and_then(|v| v.parse::<usize>().ok()),
            Some(PAGE_HTML.len())
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn privacy_and_removeparam_headers_are_applied_before_reaching_origin() {
    let origin = spawn_http_origin().await;
    let host = format!("127.0.0.1:{}", origin.addr.port());
    let list = "||127.0.0.1^$removeparam=extra\n";
    let shield = make_shield(list, |_| {});
    let proxy = TestProxy::start(shield, true, true).await;
    let mut conn = ClientConn::connect(proxy.addr).await;

    let url = format!(
        "http://{}/echo?utm_source=x&extra=1&keep=1&fbclid=abc",
        origin.addr
    );
    let raw = build_request(
        "GET",
        &url,
        &[
            ("Host", &host),
            ("Referer", "https://news.example/article?utm_source=news"),
            ("X-Client-Data", "CIy2..."),
            (
                "Sec-CH-UA-Full-Version-List",
                "\"Chromium\";v=\"131.0.0.0\", \"Not_A Brand\";v=\"24.0.0.0\"",
            ),
            ("Sec-CH-UA", "\"Chromium\";v=\"131\""),
            ("Accept", "*/*"),
            ("Accept-Encoding", "gzip, deflate, br"),
            ("Connection", "keep-alive, X-Hop-Test"),
            ("X-Hop-Test", "secret"),
            ("Proxy-Connection", "keep-alive"),
            ("Proxy-Authorization", "Basic eDp5"),
            ("Upgrade-Insecure-Requests", "1"),
        ],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200, "cuerpo: {}", resp.body_text());
    let json = resp.json();
    assert_eq!(json["method"], "GET");
    assert_eq!(
        json["target"], "/echo?keep=1",
        "utm_source/fbclid (privacidad) y extra ($removeparam) deben desaparecer"
    );
    let headers: Vec<(String, String)> =
        serde_json::from_value(json["headers"].clone()).expect("cabeceras JSON");

    // Privacidad aplicada por el escudo.
    assert_eq!(get_header(&headers, "sec-gpc"), Some("1"));
    // CrossOriginStrict: documento https → destino http es un downgrade → sin Referer.
    assert_eq!(
        get_header(&headers, "referer"),
        None,
        "Referer https→http eliminado"
    );
    assert_eq!(count_headers(&headers, "referer"), 0);
    assert_eq!(get_header(&headers, "x-client-data"), None);
    assert_eq!(get_header(&headers, "sec-ch-ua-full-version-list"), None);
    assert_eq!(
        get_header(&headers, "sec-ch-ua"),
        Some("\"Chromium\";v=\"131\""),
        "client hint de baja entropía conservado"
    );
    // Reescritura de cabeceras del proxy.
    assert_eq!(get_header(&headers, "host"), Some(host.as_str()));
    assert_eq!(get_header(&headers, "accept-encoding"), Some("identity"));
    assert_eq!(get_header(&headers, "connection"), Some("close"));
    assert_eq!(get_header(&headers, "x-hop-test"), None);
    assert_eq!(get_header(&headers, "proxy-connection"), None);
    assert_eq!(get_header(&headers, "proxy-authorization"), None);
    assert_eq!(get_header(&headers, "upgrade-insecure-requests"), Some("1"));
    assert_eq!(count_headers(&headers, "host"), 1);
    assert_eq!(count_headers(&headers, "accept-encoding"), 1);
    assert_eq!(count_headers(&headers, "sec-gpc"), 1);

    let recorded = origin.state.last_request().expect("petición en el origen");
    assert_eq!(recorded.target, "/echo?keep=1");
    assert_eq!(origin.state.hits(), 1);

    // CrossOriginStrict http→http cross-site: el Referer se recorta a su origen.
    let raw = build_request(
        "GET",
        &format!("http://{}/echo?keep=1", origin.addr),
        &[
            ("Host", &host),
            ("Referer", "http://news.example/article?utm_source=news"),
            ("Accept", "*/*"),
        ],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    let json = resp.json();
    let headers: Vec<(String, String)> = serde_json::from_value(json["headers"].clone()).unwrap();
    assert_eq!(
        get_header(&headers, "referer"),
        Some("http://news.example/"),
        "Referer cross-site recortado a origen"
    );
    assert_eq!(count_headers(&headers, "referer"), 1);
    assert_eq!(origin.state.hits(), 2);
    drop(conn);
    drop(proxy);

    // ReferrerPolicy::StripAll: el Referer desaparece por completo antes del origen.
    let strip_shield = make_shield("", |cfg| {
        cfg.privacy.referrer_policy = ReferrerPolicy::StripAll;
    });
    let proxy = TestProxy::start(strip_shield, true, true).await;
    let mut conn = ClientConn::connect(proxy.addr).await;
    let raw = build_request(
        "GET",
        &format!("http://{}/echo?keep=1", origin.addr),
        &[
            ("Host", &host),
            ("Referer", "https://news.example/article"),
            ("Accept", "*/*"),
        ],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    let json = resp.json();
    let headers: Vec<(String, String)> = serde_json::from_value(json["headers"].clone()).unwrap();
    assert_eq!(
        get_header(&headers, "referer"),
        None,
        "StripAll elimina el Referer"
    );
    assert_eq!(get_header(&headers, "sec-gpc"), Some("1"));
    assert_eq!(count_headers(&headers, "referer"), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn redirect_resources_replace_blocked_requests_with_cors() {
    let list = "\
||redir.test^$redirect=noopjs
||redirrule.test^$script
||redirrule.test^$redirect-rule=noopjs
||redirimg.test^$redirect=noop.png
||redirframe.test^$redirect=noopframe
";
    let shield = make_shield(list, |_| {});
    let proxy = TestProxy::start(shield, true, true).await;
    let mut conn = ClientConn::connect(proxy.addr).await;

    // $redirect=noopjs
    let raw = build_request(
        "GET",
        "http://redir.test/ad.js",
        &[("Host", "redir.test"), ("Sec-Fetch-Dest", "script")],
        &[],
    );
    let resp = conn.request(&raw).await;
    let noopjs = kuruf_resources::redirect("noopjs").expect("noopjs");
    assert_eq!(resp.status, 200);
    assert_eq!(resp.header("content-type"), Some(noopjs.mime));
    assert_eq!(resp.header("cache-control"), Some("no-store"));
    assert_eq!(resp.header("access-control-allow-origin"), Some("*"));
    assert_eq!(resp.body.as_slice(), noopjs.body);
    assert_eq!(
        resp.header("content-length")
            .and_then(|v| v.parse::<usize>().ok()),
        Some(noopjs.body.len())
    );

    // $script (bloqueo) + $redirect-rule=noopjs → recurso JS.
    let raw = build_request(
        "GET",
        "http://redirrule.test/app.js",
        &[("Host", "redirrule.test"), ("Sec-Fetch-Dest", "script")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    assert_eq!(resp.header("content-type"), Some(noopjs.mime));
    assert_eq!(resp.header("access-control-allow-origin"), Some("*"));
    assert_eq!(resp.body.as_slice(), noopjs.body);

    // $redirect=noop.png → PNG 1x1 válido con CORS.
    let raw = build_request(
        "GET",
        "http://redirimg.test/pixel.png",
        &[("Host", "redirimg.test"), ("Sec-Fetch-Dest", "image")],
        &[],
    );
    let resp = conn.request(&raw).await;
    let noop_png = kuruf_resources::redirect("noop.png").expect("noop.png");
    assert_eq!(resp.status, 200);
    assert_eq!(resp.header("content-type"), Some("image/png"));
    assert_eq!(resp.header("access-control-allow-origin"), Some("*"));
    assert_eq!(resp.body.as_slice(), noop_png.body);
    assert_eq!(&resp.body[..4], &[0x89, b'P', b'N', b'G']);

    // Alias por extensión: noopframe → noop.html.
    let raw = build_request(
        "GET",
        "http://redirframe.test/frame.html",
        &[("Host", "redirframe.test"), ("Sec-Fetch-Dest", "iframe")],
        &[],
    );
    let resp = conn.request(&raw).await;
    let noop_html = kuruf_resources::redirect("noopframe").expect("noopframe");
    assert_eq!(resp.status, 200);
    assert_eq!(resp.header("content-type"), Some("text/html"));
    assert_eq!(resp.header("cache-control"), Some("no-store"));
    assert_eq!(resp.header("access-control-allow-origin"), Some("*"));
    assert_eq!(resp.body.as_slice(), noop_html.body);

    // Un recurso sustituido no debe pasar por la inyección cosmética.
    assert!(!resp.body_text().contains("kuruf-cosmetic"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn csp_headers_are_appended_without_replacing_site_policy() {
    let origin = spawn_http_origin().await;
    let host = format!("127.0.0.1:{}", origin.addr.port());
    let list = "||127.0.0.1^$csp=default-src 'none'\n";
    let shield = make_shield(list, |_| {});
    let proxy = TestProxy::start(shield, false, false).await;
    let mut conn = ClientConn::connect(proxy.addr).await;

    // Documento: CSP del sitio + CSP del filtro, ambas presentes.
    let raw = build_request(
        "GET",
        &format!("http://{}/csp", origin.addr),
        &[("Host", &host), ("Accept", "text/html")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    let csp = resp.headers_all("content-security-policy");
    assert!(
        csp.contains(&"default-src 'self'"),
        "CSP original del sitio conservada: {csp:?}"
    );
    assert!(
        csp.contains(&"default-src 'none'"),
        "CSP del filtro añadida: {csp:?}"
    );
    assert_eq!(csp.len(), 2, "no se sustituye la del sitio: {csp:?}");
    assert_eq!(resp.body_text(), PAGE_HTML);

    // Subrecurso (no Document): el filtro $csp no aplica y no se añade nada.
    let raw = build_request(
        "GET",
        &format!("http://{}/app.js", origin.addr),
        &[("Host", &host), ("Sec-Fetch-Dest", "script")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    assert!(resp.headers_all("content-security-policy").is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn trusted_sites_skip_filtering_and_injection() {
    let origin = spawn_http_origin().await;
    let host = format!("127.0.0.1:{}", origin.addr.port());
    let rules = "||127.0.0.1^$script\n##.ad-box\n##+js(set-constant, foo, true)\n";
    let page_req = build_request(
        "GET",
        &format!("http://{}/page", origin.addr),
        &[("Host", &host), ("Accept", "text/html")],
        &[],
    );
    let js_req = build_request(
        "GET",
        &format!("http://{}/app.js", origin.addr),
        &[("Host", &host), ("Sec-Fetch-Dest", "script")],
        &[],
    );

    // (a) Sitio de confianza por configuración (`filters.trusted_sites`).
    {
        let shield = make_shield(rules, |cfg| {
            cfg.filters.trusted_sites = vec!["127.0.0.1".to_string()];
            cfg.privacy.hardening_js = false;
        });
        let proxy = TestProxy::start(shield, true, true).await;
        let mut conn = ClientConn::connect(proxy.addr).await;
        let resp = conn.request(&page_req).await;
        assert_eq!(resp.status, 200);
        assert_eq!(
            resp.body_text(),
            PAGE_HTML,
            "sitio de confianza: sin CSS ni JS inyectado"
        );
        let resp = conn.request(&js_req).await;
        assert_eq!(resp.status, 200, "el tráfico pasa sin bloquearse");
        assert_eq!(resp.body, APP_JS.as_bytes());
    }

    // (b) Sitio de confianza por filtro `@@||host^$document`.
    {
        let list = format!("@@||127.0.0.1^$document\n{rules}");
        let shield = make_shield(&list, |cfg| {
            cfg.privacy.hardening_js = false;
        });
        let proxy = TestProxy::start(shield, true, true).await;
        let mut conn = ClientConn::connect(proxy.addr).await;
        let resp = conn.request(&page_req).await;
        assert_eq!(resp.status, 200);
        assert_eq!(
            resp.body_text(),
            PAGE_HTML,
            "@@...$document: sin CSS ni JS inyectado"
        );
        let resp = conn.request(&js_req).await;
        assert_eq!(resp.status, 200, "@@...$document: el script no se bloquea");
        assert_eq!(resp.body, APP_JS.as_bytes());
    }

    // (b2) Sitio de confianza con hardening de privacidad activo: no hay CSS cosmético
    //      ni scriptlets de filtros, pero SÍ se inyecta el JS de hardening (privacidad).
    {
        let list = format!("@@||127.0.0.1^$document\n{rules}");
        let shield = make_shield(&list, |_| {});
        let proxy = TestProxy::start(shield, true, true).await;
        let mut conn = ClientConn::connect(proxy.addr).await;
        let resp = conn.request(&page_req).await;
        assert_eq!(resp.status, 200);
        let body = resp.body_text();
        let extracted = extract_injection(&body);
        assert_eq!(extracted.original, PAGE_HTML);
        assert!(
            extracted.css.is_none(),
            "sitio de confianza: sin CSS cosmético"
        );
        let js = extracted
            .js
            .expect("el hardening de privacidad sí se inyecta");
        assert!(js.contains("globalPrivacyControl"));
        assert!(
            !js.contains("set-constant"),
            "sin scriptlets cosméticos de filtros"
        );
        assert_eq!(
            resp.header("content-length")
                .and_then(|v| v.parse::<usize>().ok()),
            Some(resp.body.len())
        );
        let resp = conn.request(&js_req).await;
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, APP_JS.as_bytes());
    }

    // (c) Control: sin confianza, el mismo escudo sí inyecta y bloquea el script.
    {
        let shield = make_shield(rules, |cfg| {
            cfg.privacy.hardening_js = false;
        });
        let proxy = TestProxy::start(shield, true, true).await;
        let mut conn = ClientConn::connect(proxy.addr).await;
        let resp = conn.request(&page_req).await;
        assert_eq!(resp.status, 200);
        let body = resp.body_text();
        assert!(body.contains("<style id=\"kuruf-cosmetic\">"));
        assert!(body.contains("set-constant"));
        let resp = conn.request(&js_req).await;
        assert_eq!(
            resp.status, 204,
            "sin confianza, ||127.0.0.1^$script bloquea"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unreachable_origin_returns_502_without_leaking_details() {
    let origin = spawn_http_origin().await;
    // Puerto local sin nadie escuchando (bind y soltar).
    let dead_addr = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind temporal");
        listener.local_addr().expect("addr temporal")
    };
    let shield = make_shield("", |_| {});
    let proxy = TestProxy::start(shield, true, true).await;
    let mut conn = ClientConn::connect(proxy.addr).await;

    // Documento → 502 con página HTML de marca, sin detalles internos.
    let raw = build_request(
        "GET",
        &format!("http://{dead_addr}/page"),
        &[("Accept", "text/html")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 502);
    assert!(resp
        .header("content-type")
        .unwrap_or("")
        .starts_with("text/html"));
    let body = resp.body_text();
    assert!(body.contains("Kürüf"));
    assert!(body.contains("no ha podido contactar"));
    assert!(
        !body.contains(&dead_addr.to_string()),
        "no filtra la dirección interna"
    );
    let lower = body.to_ascii_lowercase();
    for leak in ["refused", "os error", "rechaz", "timed out", "dns", "panic"] {
        assert!(!lower.contains(leak), "no debe filtrar '{leak}': {body}");
    }

    // Subrecurso → 502 en texto plano.
    let raw = build_request(
        "GET",
        &format!("http://{dead_addr}/x.js"),
        &[("Sec-Fetch-Dest", "script")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 502);
    assert!(resp
        .header("content-type")
        .unwrap_or("")
        .starts_with("text/plain"));
    assert!(resp.body_text().contains("502"));

    // El proxy sigue vivo y sirve peticiones normales después de los errores.
    let raw = build_request(
        "GET",
        &format!("http://{}/app.js", origin.addr),
        &[("Sec-Fetch-Dest", "script")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body, APP_JS.as_bytes());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rejects_origin_form_without_tunnel_and_forwards_post_bodies() {
    let origin = spawn_http_origin().await;
    let proxy = TestProxy::start(make_shield("", |_| {}), false, false).await;
    let mut conn = ClientConn::connect(proxy.addr).await;

    // Origin-form directo al proxy (sin CONNECT) → 400 claro.
    let raw = build_request("GET", "/page", &[("Host", "127.0.0.1")], &[]);
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 400);
    assert!(resp
        .header("content-type")
        .unwrap_or("")
        .starts_with("text/plain"));

    // Esquema no soportado → 400.
    let raw = build_request(
        "GET",
        "ftp://example.test/archivo",
        &[("Host", "example.test")],
        &[],
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 400);

    // POST con cuerpo: llega íntegro al origen y vuelve el eco en JSON.
    let body = b"campo=valor&x=1";
    let raw = build_request(
        "POST",
        &format!("http://{}/echo", origin.addr),
        &[
            ("Host", &format!("127.0.0.1:{}", origin.addr.port())),
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Accept", "*/*"),
        ],
        body,
    );
    let resp = conn.request(&raw).await;
    assert_eq!(resp.status, 200, "cuerpo: {}", resp.body_text());
    let json = resp.json();
    assert_eq!(json["method"], "POST");
    assert_eq!(json["target"], "/echo");
    assert_eq!(json["body_text"], "campo=valor&x=1");
    assert_eq!(json["body_len"], body.len());
    let recorded = origin.state.last_request().expect("POST en el origen");
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.body, body);
    assert_eq!(
        recorded
            .header("content-length")
            .and_then(|v| v.parse::<usize>().ok()),
        Some(body.len())
    );
    assert_eq!(
        recorded.header("content-type"),
        Some("application/x-www-form-urlencoded")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn websocket_upgrade_is_tunneled_over_http_proxy() {
    let origin = spawn_http_origin().await;
    let proxy = TestProxy::start(make_shield("", |_| {}), true, true).await;
    let mut conn = ClientConn::connect(proxy.addr).await;
    let key = "dGhlIHNhbXBsZSBub25jZQ==";
    let raw = build_request(
        "GET",
        &format!("http://{}/ws", origin.addr),
        &[
            ("Host", &format!("127.0.0.1:{}", origin.addr.port())),
            ("Upgrade", "websocket"),
            ("Connection", "Upgrade"),
            ("Sec-WebSocket-Key", key),
            ("Sec-WebSocket-Version", "13"),
        ],
        &[],
    );
    conn.send_raw(&raw).await;
    let resp = conn.read_response(false).await;
    assert_eq!(resp.status, 101, "cuerpo: {}", resp.body_text());
    assert_eq!(
        resp.header("upgrade").map(|v| v.to_ascii_lowercase()),
        Some("websocket".to_string())
    );
    assert_eq!(
        resp.header("sec-websocket-accept"),
        Some(ws_accept_key(key).as_str())
    );

    // Tras el 101 el stream es un túnel bidireccional en bruto.
    for payload in [&b"hola-ws-1"[..], &b"segundo-mensaje"[..]] {
        conn.send_raw(payload).await;
        let mut got = vec![0u8; payload.len()];
        tokio::time::timeout(Duration::from_secs(10), conn.stream.read_exact(&mut got))
            .await
            .expect("timeout esperando eco WebSocket")
            .expect("eco WebSocket");
        assert_eq!(&got, payload);
    }

    let recorded = origin
        .state
        .last_request()
        .expect("handshake WS en el origen");
    assert_eq!(recorded.target, "/ws");
    assert_eq!(
        recorded.header("upgrade").map(|v| v.to_ascii_lowercase()),
        Some("websocket".to_string())
    );
    assert_eq!(recorded.header("sec-websocket-key"), Some(key));
    assert_eq!(
        recorded
            .header("connection")
            .map(|v| v.to_ascii_lowercase()),
        Some("upgrade".to_string())
    );
}

#[test]
fn run_reports_bind_errors_and_refuses_to_start_inside_a_tokio_runtime() {
    // Llamar a run() desde dentro de un runtime tokio devuelve ProxyError::Other
    // (sin pánico por anidar runtimes).
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime de prueba");
    rt.block_on(async {
        let dir = unique_temp_dir("nested");
        let options = ProxyOptions {
            listen: "127.0.0.1:0".parse().expect("addr"),
            inject_cosmetics: true,
            inject_scriptlets: true,
            ca_dir: dir.clone(),
        };
        let err = kuruf_proxy::run(make_shield("", |_| {}), options)
            .expect_err("dentro de tokio debe fallar");
        assert!(
            matches!(err, ProxyError::Other(_)),
            "error inesperado: {err:?}"
        );
        assert!(err.to_string().contains("tokio"));
        let _ = std::fs::remove_dir_all(&dir);
    });
    drop(rt);

    // Puerto ya ocupado → ProxyError::Bind.
    let occupied = std::net::TcpListener::bind("127.0.0.1:0").expect("ocupar puerto");
    let addr = occupied.local_addr().expect("addr ocupada");
    let dir = unique_temp_dir("bind");
    let options = ProxyOptions {
        listen: addr,
        inject_cosmetics: true,
        inject_scriptlets: true,
        ca_dir: dir.clone(),
    };
    let err =
        kuruf_proxy::run(make_shield("", |_| {}), options).expect_err("puerto ocupado debe fallar");
    assert!(
        matches!(err, ProxyError::Bind(_)),
        "error inesperado: {err:?}"
    );
    assert!(err.to_string().contains(&addr.to_string()));
    drop(occupied);
    let _ = std::fs::remove_dir_all(&dir);
}
