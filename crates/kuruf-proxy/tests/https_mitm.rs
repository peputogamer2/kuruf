// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de integración HTTPS de extremo a extremo: el cliente habla con el proxy de
//! Kürüf por `CONNECT` + TLS confiando en la CA local de Kürüf, el proxy hace MITM y
//! habla con un origen HTTPS local firmado por una CA de prueba (pasada como raíz extra).
//! Todo offline (solo loopback).

mod common;

use std::time::Duration;

use common::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn https_mitm_injects_filters_privacy_and_streams_end_to_end() {
    let origin = spawn_https_origin().await;
    let origin_port = origin.addr.port();
    let list = "\
##.ad-box
##+js(set-constant, foo, true)
||127.0.0.1^$removeparam=extra
||localhost^$removeparam=extra
||ads.test^$script
||blocked.test^
";
    let shield = make_shield(list, |_| {});
    let proxy = TestProxy::start_with_roots(shield, true, true, origin.extra_roots.clone()).await;
    let ca_info = proxy.ca();
    assert!(ca_info.cert_path.is_file() && ca_info.key_path.is_file());
    assert_eq!(ca_info.fingerprint_sha256.len(), 64);
    let tls_config = client_tls_config(proxy.ca_der());

    // 1) CONNECT localhost:PUERTO + handshake TLS contra el MITM confiando en la CA de
    //    Kürüf: valida certificado hoja, SAN DNS localhost, cadena y ALPN http/1.1.
    let mut tls = open_tunnel(proxy.addr, "localhost", origin_port, tls_config.clone()).await;
    let mut buf = Vec::new();

    // 1a) GET /page → HTML inyectado con Content-Length correcto y original intacto.
    let raw = build_request(
        "GET",
        "/page",
        &[
            ("Host", &format!("localhost:{origin_port}")),
            ("Accept", "text/html"),
        ],
        &[],
    );
    tls.write_all(&raw).await.expect("escribir GET /page");
    let resp = read_response(&mut tls, &mut buf, false).await;
    assert_eq!(resp.status, 200, "cuerpo: {}", resp.body_text());
    assert!(resp
        .header("content-type")
        .unwrap_or("")
        .starts_with("text/html"));
    assert_eq!(
        resp.header("content-length")
            .and_then(|v| v.parse::<usize>().ok()),
        Some(resp.body.len()),
        "Content-Length recalculado tras inyectar en el túnel"
    );
    let body = resp.body_text();
    let extracted = extract_injection(&body);
    assert_eq!(
        extracted.original, PAGE_HTML,
        "HTML original intacto tras el MITM"
    );
    let css = extracted.css.expect("CSS cosmético inyectado vía MITM");
    assert!(css.contains(".ad-box"));
    let js = extracted.js.expect("JS de página inyectado vía MITM");
    assert!(js.contains("set-constant"), "scriptlet inyectado vía MITM");
    assert!(js.contains("foo"));
    assert!(
        js.contains("globalPrivacyControl"),
        "hardening de privacidad"
    );
    assert!(!js.to_ascii_lowercase().contains("</script"));
    let style_at = body.find("<style id=\"kuruf-cosmetic\">").unwrap();
    let script_at = body.find("<script id=\"kuruf-shield\"").unwrap();
    let head_end = body.find("</head>").unwrap();
    assert!(style_at < script_at && script_at < head_end);
    // El origen HTTPS recibió la petición con Host correcto, sin compresión y con GPC.
    let rec = origin
        .state
        .last_request()
        .expect("petición HTTPS en el origen");
    assert_eq!(rec.target, "/page");
    assert_eq!(
        rec.header("host"),
        Some(format!("localhost:{origin_port}").as_str())
    );
    assert_eq!(rec.header("accept-encoding"), Some("identity"));
    assert_eq!(rec.header("sec-gpc"), Some("1"));

    // 1b) En la MISMA conexión TLS (keep-alive): privacidad + $removeparam.
    let raw = build_request(
        "GET",
        "/echo?utm_source=x&extra=1&keep=1&fbclid=z",
        &[
            ("Host", &format!("localhost:{origin_port}")),
            ("Referer", "https://news.example/page"),
            ("X-Client-Data", "abc"),
            ("Sec-Fetch-Dest", "empty"),
            ("Accept", "*/*"),
        ],
        &[],
    );
    tls.write_all(&raw).await.expect("escribir GET /echo");
    let resp = read_response(&mut tls, &mut buf, false).await;
    assert_eq!(resp.status, 200, "cuerpo: {}", resp.body_text());
    let json = resp.json();
    assert_eq!(json["target"], "/echo?keep=1");
    let headers: Vec<(String, String)> =
        serde_json::from_value(json["headers"].clone()).expect("cabeceras JSON");
    assert_eq!(get_header(&headers, "sec-gpc"), Some("1"));
    assert_eq!(
        get_header(&headers, "referer"),
        Some("https://news.example/")
    );
    assert_eq!(get_header(&headers, "x-client-data"), None);
    assert_eq!(get_header(&headers, "accept-encoding"), Some("identity"));
    assert_eq!(
        get_header(&headers, "host"),
        Some(format!("localhost:{origin_port}").as_str())
    );

    // 1c) JS y PNG no HTML: pass-through binario exacto (streaming) dentro del túnel.
    let raw = build_request(
        "GET",
        "/app.js",
        &[
            ("Host", &format!("localhost:{origin_port}")),
            ("Sec-Fetch-Dest", "script"),
        ],
        &[],
    );
    tls.write_all(&raw).await.expect("escribir GET /app.js");
    let resp = read_response(&mut tls, &mut buf, false).await;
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

    let raw = build_request(
        "GET",
        "/image.png",
        &[
            ("Host", &format!("localhost:{origin_port}")),
            ("Sec-Fetch-Dest", "image"),
        ],
        &[],
    );
    tls.write_all(&raw).await.expect("escribir GET /image.png");
    let resp = read_response(&mut tls, &mut buf, false).await;
    assert_eq!(resp.status, 200);
    assert_eq!(resp.header("content-type"), Some("image/png"));
    assert_eq!(resp.body, PNG_BYTES);
    // Cerrar la conexión TLS del cliente.
    drop(tls);

    // 2) Bloqueo dentro del túnel hacia un host que no existe en DNS (no debe resolver).
    //    El handshake TLS con el MITM funciona porque el proxy emite hoja on-demand.
    let mut tls_ads = open_tunnel(proxy.addr, "ads.test", 443, tls_config.clone()).await;
    let raw = build_request(
        "GET",
        "/x.js",
        &[
            ("Host", "ads.test"),
            ("Referer", &format!("https://localhost:{origin_port}/page")),
            ("Sec-Fetch-Dest", "script"),
            ("Accept", "*/*"),
        ],
        &[],
    );
    tls_ads
        .write_all(&raw)
        .await
        .expect("escribir GET ads.test");
    let mut ads_buf = Vec::new();
    let started = std::time::Instant::now();
    let resp = read_response(&mut tls_ads, &mut ads_buf, false).await;
    assert_eq!(resp.status, 204, "cuerpo: {}", resp.body_text());
    assert!(resp.body.is_empty());
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "se intentó conectar con ads.test"
    );
    drop(tls_ads);

    // 3) Documento bloqueado dentro del túnel → 403 HTML de marca.
    let mut tls_blocked = open_tunnel(proxy.addr, "blocked.test", 443, tls_config.clone()).await;
    let raw = build_request(
        "GET",
        "/",
        &[("Host", "blocked.test"), ("Accept", "text/html")],
        &[],
    );
    tls_blocked
        .write_all(&raw)
        .await
        .expect("escribir GET blocked.test");
    let mut blocked_buf = Vec::new();
    let resp = read_response(&mut tls_blocked, &mut blocked_buf, false).await;
    assert_eq!(resp.status, 403);
    assert!(resp
        .header("content-type")
        .unwrap_or("")
        .starts_with("text/html"));
    let body = resp.body_text();
    assert!(body.contains("Bloqueado por Kürüf"));
    assert!(body.contains("http://blocked.test/") || body.contains("https://blocked.test/"));
    assert!(body.contains("||blocked.test^"));
    assert!(!body.contains("<script"));
    drop(tls_blocked);

    // 4) IP literal: CONNECT 127.0.0.1 + TLS con SNI IP (el certificado hoja debe llevar
    //    IP SAN; si no, rustls/webpki rechazaría el handshake). El origen de prueba
    //    también tiene IP SAN 127.0.0.1, así que el upstream TLS valida igualmente.
    let mut tls_ip = open_tunnel(proxy.addr, "127.0.0.1", origin_port, tls_config.clone()).await;
    let raw = build_request(
        "GET",
        "/page",
        &[
            ("Host", &format!("127.0.0.1:{origin_port}")),
            ("Accept", "text/html"),
        ],
        &[],
    );
    tls_ip.write_all(&raw).await.expect("escribir GET IP");
    let mut ip_buf = Vec::new();
    let resp = read_response(&mut tls_ip, &mut ip_buf, false).await;
    assert_eq!(resp.status, 200, "cuerpo: {}", resp.body_text());
    assert!(resp.body_text().contains("<style id=\"kuruf-cosmetic\">"));
    let rec = origin.state.last_request().expect("petición HTTPS por IP");
    assert_eq!(
        rec.header("host"),
        Some(format!("127.0.0.1:{origin_port}").as_str())
    );
    assert_eq!(rec.target, "/page");
    drop(tls_ip);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn https_mitm_returns_502_when_origin_certificate_is_not_trusted() {
    // Origen HTTPS cuya CA de prueba NO se pasa al proxy: la validación estricta de
    // certificado/nombre del cliente TLS del proxy debe rechazarlo → 502.
    let origin = spawn_https_origin().await;
    let origin_port = origin.addr.port();
    let shield = make_shield("", |_| {});
    let proxy = TestProxy::start_with_roots(shield, true, true, Vec::new()).await;
    let tls_config = client_tls_config(proxy.ca_der());

    let mut tls = open_tunnel(proxy.addr, "localhost", origin_port, tls_config).await;
    let mut buf = Vec::new();
    let raw = build_request(
        "GET",
        "/page",
        &[
            ("Host", &format!("localhost:{origin_port}")),
            ("Accept", "text/html"),
        ],
        &[],
    );
    tls.write_all(&raw).await.expect("escribir GET /page");
    let resp = read_response(&mut tls, &mut buf, false).await;
    assert_eq!(resp.status, 502, "cuerpo: {}", resp.body_text());
    assert!(resp
        .header("content-type")
        .unwrap_or("")
        .starts_with("text/html"));
    let body = resp.body_text();
    assert!(body.contains("Kürüf"));
    let lower = body.to_ascii_lowercase();
    for leak in [
        "certificate",
        "certificado",
        "unknown issuer",
        "invalid peer",
        "handshake",
        "os error",
        "refused",
        "127.0.0.1",
    ] {
        assert!(!lower.contains(leak), "no debe filtrar '{leak}': {body}");
    }
    // El fallo fue en el TLS del proxy hacia el origen: el origen no recibió la petición.
    assert_eq!(origin.state.hits(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wss_websocket_upgrade_works_inside_the_mitm_tunnel() {
    let origin = spawn_https_origin().await;
    let origin_port = origin.addr.port();
    let proxy = TestProxy::start_with_roots(
        make_shield("", |_| {}),
        true,
        true,
        origin.extra_roots.clone(),
    )
    .await;
    let tls_config = client_tls_config(proxy.ca_der());
    let mut tls = open_tunnel(proxy.addr, "localhost", origin_port, tls_config).await;
    let mut buf = Vec::new();
    let key = "dGhlIHNhbXBsZSBub25jZQ==";
    let raw = build_request(
        "GET",
        "/ws",
        &[
            ("Host", &format!("localhost:{origin_port}")),
            ("Upgrade", "websocket"),
            ("Connection", "Upgrade"),
            ("Sec-WebSocket-Key", key),
            ("Sec-WebSocket-Version", "13"),
        ],
        &[],
    );
    tls.write_all(&raw).await.expect("escribir upgrade WS");
    let resp = read_response(&mut tls, &mut buf, false).await;
    assert_eq!(resp.status, 101, "cuerpo: {}", resp.body_text());
    assert_eq!(
        resp.header("upgrade").map(|v| v.to_ascii_lowercase()),
        Some("websocket".to_string())
    );
    assert_eq!(
        resp.header("sec-websocket-accept"),
        Some(ws_accept_key(key).as_str())
    );
    assert!(buf.is_empty());
    // Eco de bytes a través de WSS: cliente ⇄ TLS ⇄ proxy ⇄ TLS ⇄ origen.
    tls.write_all(b"hola-wss").await.expect("enviar bytes WS");
    let mut got = vec![0u8; 8];
    tokio::time::timeout(Duration::from_secs(10), tls.read_exact(&mut got))
        .await
        .expect("timeout esperando eco WSS")
        .expect("eco WSS");
    assert_eq!(&got, b"hola-wss");
    // El origen registró la petición WS.
    let rec = origin.state.last_request().expect("WS en el origen HTTPS");
    assert_eq!(rec.target, "/ws");
    assert_eq!(rec.header("sec-websocket-key"), Some(key));
}
