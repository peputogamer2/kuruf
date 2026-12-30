// SPDX-License-Identifier: GPL-3.0-or-later
//! # kuruf-resources
//!
//! Biblioteca de recursos propia de Kürüf: scriptlets en JavaScript (compatibles
//! con las llamadas `+js(...)` de uBlock Origin) y recursos neutered para
//! `$redirect=` / `$redirect-rule=` / `$empty`.
//!
//! Todo el JavaScript es propio (no se ha copiado código de uBlock Origin), se
//! genera como un IIFE independiente envuelto en `try/catch` y con los
//! argumentos serializados como JSON (con `<`, `>`, `&`, U+2028 y U+2029
//! escapados) para que sean seguros de incrustar en un `<script>`.
//!
//! ## Ejemplo
//!
//! ```
//! use kuruf_resources::{scriptlet_js, canonical_scriptlet, redirect};
//!
//! assert_eq!(canonical_scriptlet("set.js"), Some("set-constant"));
//! let js = scriptlet_js("set-constant", &["foo.bar".into(), "true".into()]).unwrap();
//! assert!(js.contains("foo.bar"));
//! assert_eq!(redirect("noopframe").unwrap().name, "noop.html");
//! assert_eq!(redirect("anuncio.js").unwrap().name, "noopjs");
//! assert!(redirect("noop-1s.mp4").is_none());
//! ```

#![forbid(unsafe_code)]

/// Tipo de recurso del catálogo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    /// Scriptlet inyectable con `+js(...)`.
    Scriptlet,
    /// Recurso neutered para `$redirect=`.
    Redirect,
}

/// Definición de un scriptlet.
#[derive(Clone, Copy, Debug)]
pub struct ScriptletDef {
    /// Nombre canónico, sin `.js` (p. ej. `"set-constant"`).
    pub name: &'static str,
    /// Alias aceptados (p. ej. `"set.js"`, `"set"`, `"set-constant.js"`, ...).
    pub aliases: &'static [&'static str],
    /// Descripción breve de lo que hace el scriptlet.
    pub description: &'static str,
}

/// Recurso neutered para `$redirect=`.
#[derive(Clone, Copy, Debug)]
pub struct RedirectResource {
    /// Nombre canónico (p. ej. `"noopjs"`, `"noop.gif"`).
    pub name: &'static str,
    /// Tipo MIME del recurso.
    pub mime: &'static str,
    /// Contenido exacto del recurso.
    pub body: &'static [u8],
    /// Alias exactos aceptados por [`redirect`].
    pub aliases: &'static [&'static str],
}

// ---------------------------------------------------------------------------
// Scriptlets
// ---------------------------------------------------------------------------

struct ScriptletImpl {
    def: ScriptletDef,
    body: &'static str,
}

static SCRIPTLET_IMPLS: &[ScriptletImpl] = &[
    ScriptletImpl {
        def: ScriptletDef {
            name: "abort-on-property-read",
            aliases: &["aopr", "aopr.js", "abort-on-property-read.js"],
            description: "Lanza ReferenceError al leer una propiedad de la cadena indicada.",
        },
        body: include_str!("scriptlets/aopr.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "abort-on-property-write",
            aliases: &["aopw", "aopw.js", "abort-on-property-write.js"],
            description: "Lanza ReferenceError al escribir una propiedad de la cadena indicada.",
        },
        body: include_str!("scriptlets/aopw.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "abort-current-script",
            aliases: &["acis", "acis.js", "abort-current-script.js"],
            description: "Aborta la lectura de una propiedad cuando el script en ejecución contiene el patrón.",
        },
        body: include_str!("scriptlets/acis.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "set-constant",
            aliases: &["set", "set.js", "set-constant.js"],
            description: "Fija una propiedad a una constante (true, false, noopFunc, emptyArr, ...).",
        },
        body: include_str!("scriptlets/set-constant.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "prevent-setTimeout",
            aliases: &[
                "no-setTimeout-if",
                "no-setTimeout-if.js",
                "nostif",
                "nostif.js",
                "setTimeout-defuser",
                "setTimeout-defuser.js",
                "prevent-setTimeout.js",
            ],
            description: "Anula setTimeout cuyo callback o delay coincide con el patrón.",
        },
        body: include_str!("scriptlets/prevent-setTimeout.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "prevent-setInterval",
            aliases: &[
                "no-setInterval-if",
                "no-setInterval-if.js",
                "nosiif",
                "nosiif.js",
                "setInterval-defuser",
                "setInterval-defuser.js",
                "prevent-setInterval.js",
            ],
            description: "Anula setInterval cuyo callback o delay coincide con el patrón.",
        },
        body: include_str!("scriptlets/prevent-setInterval.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "prevent-fetch",
            aliases: &["prevent-fetch.js"],
            description: "Sustituye fetch por una Response vacía cuando la URL coincide.",
        },
        body: include_str!("scriptlets/prevent-fetch.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "prevent-xhr",
            aliases: &["prevent-xhr.js"],
            description: "Simula una respuesta 200 vacía en XMLHttpRequest para las URLs que coinciden.",
        },
        body: include_str!("scriptlets/prevent-xhr.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "json-prune",
            aliases: &["json-prune.js"],
            description: "Elimina propiedades de las rutas indicadas en JSON.parse y Response.json.",
        },
        body: include_str!("scriptlets/json-prune.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "remove-cookie",
            aliases: &["cookie-remover", "cookie-remover.js"],
            description: "Caduca las cookies accesibles (todas o las que coinciden con el patrón).",
        },
        body: include_str!("scriptlets/remove-cookie.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "set-cookie",
            aliases: &["set-cookie.js"],
            description: "Escribe document.cookie = valor una vez al ejecutarse.",
        },
        body: include_str!("scriptlets/set-cookie.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "noeval",
            aliases: &["noeval.js", "silent-noeval", "silent-noeval.js"],
            description: "Sustituye window.eval por una función que devuelve undefined.",
        },
        body: include_str!("scriptlets/noeval.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "nowebrtc",
            aliases: &["nowebrtc.js"],
            description: "Anula RTCPeerConnection, webkitRTCPeerConnection y mozRTCPeerConnection.",
        },
        body: include_str!("scriptlets/nowebrtc.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "prevent-addEventListener",
            aliases: &["prevent-addEventListener.js"],
            description: "Impide registrar listeners cuyo tipo y código fuente coinciden con los patrones.",
        },
        body: include_str!("scriptlets/prevent-addEventListener.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "remove-node-text",
            aliases: &["rmnt", "rmnt.js", "remove-node-text.js"],
            description: "Elimina nodos de texto que coinciden con el patrón dentro de los elementos indicados.",
        },
        body: include_str!("scriptlets/remove-node-text.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "disable-newtab-links",
            aliases: &["disable-newtab-links.js"],
            description: "Hace que window.open devuelva null y que los enlaces target=_blank abran en la misma pestaña.",
        },
        body: include_str!("scriptlets/disable-newtab-links.js"),
    },
    ScriptletImpl {
        def: ScriptletDef {
            name: "prevent-window-open",
            aliases: &[
                "nowoif",
                "nowoif.js",
                "window.open-defuser",
                "window.open-defuser.js",
                "prevent-window-open.js",
            ],
            description: "Hace que window.open devuelva null cuando la URL coincide con el patrón.",
        },
        body: include_str!("scriptlets/prevent-window-open.js"),
    },
];

/// Devuelve el catálogo de scriptlets (17 scriptlets canónicos).
pub fn scriptlets() -> &'static [ScriptletDef] {
    static DEFS: std::sync::OnceLock<Vec<ScriptletDef>> = std::sync::OnceLock::new();
    DEFS.get_or_init(|| SCRIPTLET_IMPLS.iter().map(|s| s.def).collect())
        .as_slice()
}

/// Normaliza un nombre de scriptlet: minúsculas, sin espacios y sin `.js` final.
fn normalize_scriptlet_name(name: &str) -> String {
    let trimmed = name.trim();
    let lower = trimmed.to_ascii_lowercase();
    lower.strip_suffix(".js").unwrap_or(&lower).to_string()
}

fn find_scriptlet(name: &str) -> Option<&'static ScriptletImpl> {
    let wanted = normalize_scriptlet_name(name);
    if wanted.is_empty() {
        return None;
    }
    for imp in SCRIPTLET_IMPLS {
        if normalize_scriptlet_name(imp.def.name) == wanted {
            return Some(imp);
        }
        for alias in imp.def.aliases {
            if normalize_scriptlet_name(alias) == wanted {
                return Some(imp);
            }
        }
    }
    None
}

/// Indica si `name` (nombre canónico o alias, con o sin `.js`, sin distinguir
/// mayúsculas) corresponde a un scriptlet implementado.
pub fn has_scriptlet(name: &str) -> bool {
    find_scriptlet(name).is_some()
}

/// Resuelve nombre o alias (con o sin `.js`) al nombre canónico.
pub fn canonical_scriptlet(name: &str) -> Option<&'static str> {
    find_scriptlet(name).map(|s| s.def.name)
}

/// Codifica un argumento como literal de cadena JavaScript seguro para
/// incrustar en HTML: JSON válido con `<`, `>`, `&`, U+2028 y U+2029 escapados.
fn js_string_literal(value: &str) -> String {
    let json = serde_json::to_string(value).unwrap_or_else(|_| String::from("\"\""));
    let mut out = String::with_capacity(json.len() + 8);
    for ch in json.chars() {
        match ch {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            other => out.push(other),
        }
    }
    out
}

/// Devuelve el JavaScript autocontenido (IIFE + `try/catch`) que ejecuta el
/// scriptlet `name` con `args` en el contexto de página. `None` si el scriptlet
/// no existe.
///
/// Los nombres se resuelven sin distinguir mayúsculas y aceptan el sufijo
/// `.js`. Los argumentos que falten quedan como `undefined` en el scriptlet.
pub fn scriptlet_js(name: &str, args: &[String]) -> Option<String> {
    let imp = find_scriptlet(name)?;
    let mut js = String::with_capacity(imp.body.len() + 64 + args.len() * 16);
    js.push_str("(function(){try{\nvar a=[");
    for (i, arg) in args.iter().enumerate() {
        if i > 0 {
            js.push(',');
        }
        js.push_str(&js_string_literal(arg));
    }
    js.push_str("];\n");
    js.push_str(imp.body);
    js.push_str("\n}catch(e){}})();");
    Some(js)
}

// ---------------------------------------------------------------------------
// Recursos neutered para $redirect=
// ---------------------------------------------------------------------------

/// GIF89a de 1x1 transparente (43 bytes, índice 0 transparente vía GCE).
static NOOP_GIF: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xff, 0xff, 0xff, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3b,
];

/// PNG de 1x1 RGBA totalmente transparente (68 bytes, zlib + CRC32 válidos).
static NOOP_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0b, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x60, 0x00, 0x02, 0x00,
    0x00, 0x05, 0x00, 0x01, 0xe9, 0xfa, 0xdc, 0xd8, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44,
    0xae, 0x42, 0x60, 0x82,
];

static NOOP_HTML_BODY: &[u8] =
    b"<!DOCTYPE html><html><head><meta charset=\"utf-8\"></head><body></body></html>";
static NOOP_JSON_BODY: &[u8] = b"{}";
static NOOP_XML_BODY: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<noop/>";
static NOOP_SVG_BODY: &[u8] =
    b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"/>";
static NOOP_VAST2_BODY: &[u8] =
    b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<VAST version=\"2.0\"/>";
static NOOP_VMAP10_BODY: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<vmap:VMAP xmlns:vmap=\"http://www.iab.net/videosuite/vmap\" version=\"1.0\"/>";
static EMPTY_BODY: &[u8] = b"";

static REDIRECTS: &[RedirectResource] = &[
    RedirectResource {
        name: "noopjs",
        mime: "application/javascript",
        body: EMPTY_BODY,
        aliases: &[
            "noop.js",
            "noopjs.js",
            "google-analytics_analytics.js",
            "google-analytics_analytics",
            "google-analytics.com/analytics.js",
            "googletagservices_gpt.js",
            "googletagservices_gpt",
            "googletagservices.com/gpt.js",
            "googletagmanager_gtm.js",
            "googletagmanager_gtm",
            "googletagmanager.com/gtm.js",
            "amazon-adsystem.com/aax2/amzn_ads.js",
            "amazon-adsystem.com/aax2/amzn_ads",
        ],
    },
    RedirectResource {
        name: "noop.txt",
        mime: "text/plain",
        body: EMPTY_BODY,
        aliases: &["nooptext", "nooptext.txt", "noop.txt", "empty", "empty.txt"],
    },
    RedirectResource {
        name: "noop.html",
        mime: "text/html",
        body: NOOP_HTML_BODY,
        aliases: &["noopframe", "noopframe.html", "noop.html"],
    },
    RedirectResource {
        name: "noop.css",
        mime: "text/css",
        body: EMPTY_BODY,
        aliases: &["noopcss", "noop.css"],
    },
    RedirectResource {
        name: "noop.json",
        mime: "application/json",
        body: NOOP_JSON_BODY,
        aliases: &["noopjson", "noop.json"],
    },
    RedirectResource {
        name: "noop.xml",
        mime: "application/xml",
        body: NOOP_XML_BODY,
        aliases: &["noopxml", "noop.xml"],
    },
    RedirectResource {
        name: "noop.gif",
        mime: "image/gif",
        body: NOOP_GIF,
        aliases: &["noopgif", "noop.gif"],
    },
    RedirectResource {
        name: "noop.png",
        mime: "image/png",
        body: NOOP_PNG,
        aliases: &["nooppng", "noop.png"],
    },
    RedirectResource {
        name: "noop.svg",
        mime: "image/svg+xml",
        body: NOOP_SVG_BODY,
        aliases: &["noopsvg", "noop.svg"],
    },
    RedirectResource {
        name: "noop-vast2.xml",
        mime: "application/xml",
        body: NOOP_VAST2_BODY,
        aliases: &["noopvast2", "noop-vast2", "noop-vast2.xml"],
    },
    RedirectResource {
        name: "noop-vmap1.0.xml",
        mime: "application/xml",
        body: NOOP_VMAP10_BODY,
        aliases: &[
            "noopvmap1.0",
            "noop-vmap1.0",
            "noop-vmap1.0.xml",
            "noop-vmap1.xml",
        ],
    },
];

/// Devuelve el catálogo de recursos neutered (11 recursos canónicos).
pub fn redirects() -> &'static [RedirectResource] {
    REDIRECTS
}

fn find_redirect_exact(name: &str) -> Option<&'static RedirectResource> {
    for res in REDIRECTS {
        if res.name == name || res.aliases.contains(&name) {
            return Some(res);
        }
    }
    None
}

/// Resuelve el token de `$redirect=` / `$redirect-rule=` / `$empty`.
///
/// Acepta alias exactos y nombres desconocidos con extensión conocida
/// (`.js`, `.css`, `.gif`, `.png`, `.html`, `.htm`, `.json`, `.xml`, `.txt`,
/// `.svg`) devolviendo el noop del tipo correcto. Desconocido sin extensión
/// conocida (p. ej. `noop-1s.mp4`) devuelve `None`.
pub fn redirect(name: &str) -> Option<&'static RedirectResource> {
    // uBO permite un sufijo de prioridad `:N` en el token (p. ej.
    // `google-analytics_analytics.js:5`); la prioridad la resuelve el motor y aquí
    // solo interesa el nombre del recurso.
    let trimmed = name.trim();
    let trimmed = match trimmed.rsplit_once(':') {
        Some((base, prio))
            if !base.is_empty() && !prio.is_empty() && prio.bytes().all(|b| b.is_ascii_digit()) =>
        {
            base
        }
        _ => trimmed,
    };
    if let Some(res) = find_redirect_exact(trimmed) {
        return Some(res);
    }
    if trimmed.is_empty() {
        return None;
    }
    // Se ignoran query/fragmento para decidir la extensión.
    let path = trimmed
        .split(['?', '#'])
        .next()
        .unwrap_or(trimmed)
        .to_ascii_lowercase();
    let by_ext = if path.ends_with(".js") {
        "noopjs"
    } else if path.ends_with(".css") {
        "noop.css"
    } else if path.ends_with(".gif") {
        "noop.gif"
    } else if path.ends_with(".png") {
        "noop.png"
    } else if path.ends_with(".html") || path.ends_with(".htm") {
        "noop.html"
    } else if path.ends_with(".json") {
        "noop.json"
    } else if path.ends_with(".xml") {
        "noop.xml"
    } else if path.ends_with(".txt") {
        "noop.txt"
    } else if path.ends_with(".svg") {
        "noop.svg"
    } else {
        return None;
    };
    find_redirect_exact(by_ext)
}
