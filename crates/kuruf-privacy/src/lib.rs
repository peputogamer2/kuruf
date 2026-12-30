// SPDX-License-Identifier: GPL-3.0-or-later
//! Capa de privacidad de Kürüf.
//!
//! [`PrivacyEngine`] aplica sobre cada petición HTTP(S) las políticas descritas en
//! [`PrivacyConfig`]:
//!
//! - limpieza de parámetros de rastreo (`utm_*`, `fbclid`, `gclid`, `hsa_*`, ...),
//! - upgrade opcional de `http://` a `https://` (salvo hosts loopback),
//! - política de `Referer` calculada a partir de `document_url`,
//! - `Sec-GPC: 1` y `DNT: 1` (o eliminación de `DNT`),
//! - eliminación de cabeceras de rastreo de Chrome y de client hints de alta entropía,
//! - generación de un script JS de *hardening* (`navigator.globalPrivacyControl`,
//!   `navigator.doNotTrack`, anulación opcional de WebRTC).
//!
//! El motor es inmutable una vez construido (salvo [`PrivacyEngine::set_config`]) y
//! no entra en pánico con URLs o cabeceras malformadas: cualquier URL no parseable o
//! relativa se devuelve sin cambios.
//!
//! # Decisiones de semántica
//!
//! - [`PrivacyEngine::clean_url`] respeta `enabled` y `strip_tracking_params`: si
//!   cualquiera de los dos es `false`, devuelve la URL original sin cambios.
//! - `extra_params` y `allow_params` se comparan sin distinguir mayúsculas/minúsculas
//!   (sobre el nombre ya decodificado); `allow_params` tiene prioridad sobre todo lo
//!   demás.
//! - Solo se tocan cabeceras `Referer` que ya venían en la petición: si la petición no
//!   traía `Referer`, no se inventa uno. Con `ReferrerPolicy::StripAll` el `Referer` se
//!   elimina siempre (aunque no haya `document_url`); con `CrossOriginStrict` y
//!   `SameOrigin`, si no hay `document_url` válido, el `Referer` entrante se deja tal cual.
//! - GPC y DNT se reemplazan en su sitio si ya existían; si no existían, se añaden al
//!   final. Si `send_dnt` es `false`, cualquier `DNT` entrante se elimina
//!   (`StrippedHeader`). Si `send_gpc` es `false`, `Sec-GPC` entrante no se toca.
//! - `PrivacyChange.detail` contiene el dato concreto del cambio (nombre del parámetro,
//!   valor del `Referer`, nombre de la cabecera, `"1"` o `"url_vieja -> url_nueva"`).

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};
use url::{form_urlencoded, Host, Url};

/// Política de `Referer` aplicada a las peticiones salientes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReferrerPolicy {
    /// No modifica el `Referer` entrante.
    Off,
    /// Mismo *site* (mismo dominio registrable): conserva el `Referer` entrante.
    /// Distinto *site*: lo reduce al origen (`esquema://host[:puerto]/`).
    /// Si el documento es `https://` y el destino `http://`: lo elimina.
    CrossOriginStrict,
    /// Mismo origen: conserva. Distinto origen: elimina.
    SameOrigin,
    /// Elimina siempre el `Referer`.
    StripAll,
}

/// Modo de tratamiento de las cabeceras *Client Hints* (`Sec-CH-UA*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClientHintsMode {
    /// No toca ninguna cabecera `Sec-CH-UA*`.
    Allow,
    /// Elimina las de alta entropía (`Sec-CH-UA-Full-Version`, `-Arch`, `-Model`, ...).
    Minimize,
    /// Elimina todas las cabeceras que empiecen por `Sec-CH-UA`.
    Disable,
}

/// Configuración de la capa de privacidad (sección `[privacy]` del TOML).
///
/// Todos los campos tienen valor por defecto; los campos ausentes en TOML usan
/// [`PrivacyConfig::default`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacyConfig {
    /// Interruptor general. Si es `false`, [`PrivacyEngine::sanitize_request`] devuelve
    /// la petición intacta y [`PrivacyEngine::hardening_js`] devuelve `""`.
    pub enabled: bool,
    /// Elimina parámetros de rastreo de la URL (ver [`PrivacyEngine::clean_url`]).
    pub strip_tracking_params: bool,
    /// Nombres exactos adicionales de parámetros a eliminar (sin distinguir mayúsculas).
    pub extra_params: Vec<String>,
    /// Nombres de parámetros que nunca se eliminan (tienen prioridad sobre todo).
    pub allow_params: Vec<String>,
    /// Política de `Referer`.
    pub referrer_policy: ReferrerPolicy,
    /// Envía `Sec-GPC: 1`.
    pub send_gpc: bool,
    /// Envía `DNT: 1`; si es `false`, elimina cualquier `DNT` entrante.
    pub send_dnt: bool,
    /// Tratamiento de cabeceras `Sec-CH-UA*`.
    pub client_hints: ClientHintsMode,
    /// Si es `true`, reescribe `http://` como `https://` salvo en hosts loopback.
    pub https_upgrade: bool,
    /// Elimina cabeceras de rastreo de Chrome (`X-Client-Data`, `X-Chrome-Connected`,
    /// `X-Chrome-Variations`).
    pub strip_tracking_headers: bool,
    /// Genera el JS de hardening en [`PrivacyEngine::hardening_js`].
    pub hardening_js: bool,
    /// Si es `true`, el JS de hardening anula `RTCPeerConnection` y sus variantes.
    pub disable_webrtc: bool,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            strip_tracking_params: true,
            extra_params: Vec::new(),
            allow_params: Vec::new(),
            referrer_policy: ReferrerPolicy::CrossOriginStrict,
            send_gpc: true,
            send_dnt: false,
            client_hints: ClientHintsMode::Minimize,
            https_upgrade: false,
            strip_tracking_headers: true,
            hardening_js: true,
            disable_webrtc: false,
        }
    }
}

/// Tipo de cambio aplicado por el motor de privacidad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrivacyChangeKind {
    /// Se eliminó un parámetro de la URL.
    RemovedParam,
    /// Se reescribió el valor del `Referer`.
    RewroteReferrer,
    /// Se eliminó la cabecera `Referer`.
    RemovedReferrer,
    /// Se fijó `Sec-GPC: 1`.
    AddedGpc,
    /// Se fijó `DNT: 1`.
    AddedDnt,
    /// Se eliminó una cabecera (rastreo, client hints o `DNT`).
    StrippedHeader,
    /// Se cambió el esquema de la URL de `http` a `https`.
    UpgradedHttps,
}

impl PrivacyChangeKind {
    /// Identificador estable en *kebab-case* del tipo de cambio.
    pub fn as_str(&self) -> &'static str {
        match self {
            PrivacyChangeKind::RemovedParam => "removed-param",
            PrivacyChangeKind::RewroteReferrer => "rewrote-referrer",
            PrivacyChangeKind::RemovedReferrer => "removed-referrer",
            PrivacyChangeKind::AddedGpc => "added-gpc",
            PrivacyChangeKind::AddedDnt => "added-dnt",
            PrivacyChangeKind::StrippedHeader => "stripped-header",
            PrivacyChangeKind::UpgradedHttps => "upgraded-https",
        }
    }
}

/// Cambio concreto aplicado a una petición.
///
/// `detail` contiene el dato concreto: nombre del parámetro eliminado, valor del
/// `Referer` (nuevo o eliminado), nombre de la cabecera eliminada, `"1"` para GPC/DNT o
/// `"url_vieja -> url_nueva"` para el upgrade a HTTPS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivacyChange {
    /// Tipo de cambio.
    pub kind: PrivacyChangeKind,
    /// Detalle legible del cambio.
    pub detail: String,
}

/// Resultado de [`PrivacyEngine::sanitize_request`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SanitizedRequest {
    /// URL final (parámetros limpiados, `https` si hubo upgrade).
    pub url: String,
    /// Cabeceras finales completas a enviar, en orden.
    pub headers: Vec<(String, String)>,
    /// Cambios aplicados, en orden.
    pub changes: Vec<PrivacyChange>,
    /// `true` si la URL cambió (parámetros o esquema).
    pub url_changed: bool,
    /// `true` si se aplicó upgrade `http://` → `https://`.
    pub upgraded: bool,
}

/// Lista base de parámetros de rastreo (en minúsculas) que se eliminan siempre que no
/// estén en `allow_params`.
const TRACKING_PARAMS: &[&str] = &[
    "_hsenc",
    "_hsmi",
    "_openstat",
    "dclid",
    "elqtrack",
    "elqtrackid",
    "epic_mid",
    "epic_rid",
    "epic_ses",
    "fbclid",
    "gad_source",
    "gbraid",
    "gclid",
    "gclsrc",
    "hsa_acc",
    "hsa_ad",
    "hsa_cam",
    "hsa_grp",
    "hsa_kw",
    "hsa_mt",
    "hsa_net",
    "hsa_src",
    "hsa_tgt",
    "hsa_ver",
    "igshid",
    "irclickid",
    "li_fat_id",
    "mc_cid",
    "mc_eid",
    "mkt_tok",
    "msclkid",
    "mtm_campaign",
    "mtm_cid",
    "mtm_content",
    "mtm_group",
    "mtm_medium",
    "mtm_placement",
    "mtm_source",
    "ncid",
    "oly_anon_id",
    "oly_enc_id",
    "pk_campaign",
    "pk_cid",
    "pk_content",
    "pk_kwd",
    "pk_medium",
    "pk_source",
    "rb_clickid",
    "s_cid",
    "srsltid",
    "ttclid",
    "twclid",
    "utm_brand",
    "utm_campaign",
    "utm_cid",
    "utm_content",
    "utm_id",
    "utm_medium",
    "utm_name",
    "utm_pubreferrer",
    "utm_reader",
    "utm_referrer",
    "utm_social",
    "utm_social-type",
    "utm_source",
    "utm_swu",
    "utm_term",
    "vero_conv",
    "vero_id",
    "wbraid",
    "wickedid",
    "yclid",
];

/// Prefijos de parámetros de rastreo (en minúsculas).
const TRACKING_PREFIXES: &[&str] = &["utm_", "hsa_", "pk_", "mtm_"];

/// Cabeceras de rastreo de Chrome (en minúsculas).
const TRACKING_HEADERS: &[&str] = &["x-client-data", "x-chrome-connected", "x-chrome-variations"];

/// Client hints de alta entropía (en minúsculas) que se eliminan en
/// [`ClientHintsMode::Minimize`].
const HIGH_ENTROPY_HINTS: &[&str] = &[
    "sec-ch-ua-full-version",
    "sec-ch-ua-full-version-list",
    "sec-ch-ua-arch",
    "sec-ch-ua-bitness",
    "sec-ch-ua-model",
    "sec-ch-ua-platform-version",
    "sec-ch-ua-wow64",
    "sec-ch-ua-form-factors",
];

/// Motor de privacidad. Ver el [módulo](crate) para la semántica completa.
#[derive(Clone, Debug)]
pub struct PrivacyEngine {
    config: PrivacyConfig,
}

impl PrivacyEngine {
    /// Crea un motor con la configuración indicada.
    pub fn new(config: PrivacyConfig) -> Self {
        Self { config }
    }

    /// Configuración actual.
    pub fn config(&self) -> &PrivacyConfig {
        &self.config
    }

    /// Reemplaza la configuración.
    pub fn set_config(&mut self, config: PrivacyConfig) {
        self.config = config;
    }

    /// Lista base de parámetros de rastreo (en minúsculas, sin incluir los prefijos
    /// `utm_`, `hsa_`, `pk_`, `mtm_` que se aplican adicionalmente).
    pub fn tracking_params() -> &'static [&'static str] {
        TRACKING_PARAMS
    }

    /// `true` si `name` es una cabecera de rastreo de Chrome (`X-Client-Data`,
    /// `X-Chrome-Connected`, `X-Chrome-Variations`), sin distinguir mayúsculas.
    pub fn is_tracking_header(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        TRACKING_HEADERS.contains(&lower.as_str())
    }

    /// Limpia parámetros de rastreo de una URL `http(s)`, sin aplicar `https_upgrade`.
    ///
    /// - Solo actúa sobre URLs absolutas `http://` o `https://`; URLs relativas o
    ///   malformadas se devuelven sin cambios.
    /// - Respeta `enabled` y `strip_tracking_params`: si alguno es `false`, no hace nada.
    /// - Compara el nombre decodificado (`application/x-www-form-urlencoded`, `+` como
    ///   espacio) sin distinguir mayúsculas.
    /// - Nunca elimina un parámetro cuyo nombre esté en `allow_params`.
    /// - Conserva orden, duplicados, codificación original, resto de la URL y fragmento.
    ///   Si no elimina nada, devuelve la URL original byte a byte.
    ///
    /// Devuelve `(url_limpia, nombres_eliminados)`; los nombres eliminados son los
    /// nombres decodificados tal como aparecían (incluye duplicados).
    ///
    /// ```
    /// use kuruf_privacy::{PrivacyConfig, PrivacyEngine};
    /// let engine = PrivacyEngine::new(PrivacyConfig::default());
    /// let (url, removed) = engine.clean_url("https://example.com/?utm_source=x&a=1#frag");
    /// assert_eq!(url, "https://example.com/?a=1#frag");
    /// assert_eq!(removed, vec!["utm_source".to_string()]);
    /// ```
    pub fn clean_url(&self, url: &str) -> (String, Vec<String>) {
        if !self.config.enabled || !self.config.strip_tracking_params {
            return (url.to_string(), Vec::new());
        }
        self.strip_query_params(url)
    }

    /// Aplica el pipeline completo de privacidad a una petición.
    ///
    /// `document_url` es la URL de la página origen (para `Referer` y *site*);
    /// `incoming_headers` son las cabeceras originales. Si `!config.enabled`,
    /// devuelve la URL y las cabeceras tal cual, sin cambios.
    ///
    /// Orden: upgrade HTTPS → limpieza de parámetros → cabeceras (rastreo, client hints,
    /// `Referer`, `DNT`/`Sec-GPC`) → añadido final de `Sec-GPC` y `DNT` si faltan.
    pub fn sanitize_request(
        &self,
        url: &str,
        document_url: Option<&str>,
        incoming_headers: &[(String, String)],
    ) -> SanitizedRequest {
        let cfg = &self.config;
        if !cfg.enabled {
            return SanitizedRequest {
                url: url.to_string(),
                headers: incoming_headers.to_vec(),
                changes: Vec::new(),
                url_changed: false,
                upgraded: false,
            };
        }

        let mut changes: Vec<PrivacyChange> = Vec::new();
        let mut current = url.to_string();
        let mut url_changed = false;
        let mut upgraded = false;

        if cfg.https_upgrade {
            if let Some(up) = try_upgrade_https(&current) {
                changes.push(PrivacyChange {
                    kind: PrivacyChangeKind::UpgradedHttps,
                    detail: format!("{} -> {}", current, up),
                });
                current = up;
                upgraded = true;
                url_changed = true;
            }
        }

        if cfg.strip_tracking_params {
            let (cleaned, removed) = self.strip_query_params(&current);
            if !removed.is_empty() {
                for name in removed {
                    changes.push(PrivacyChange {
                        kind: PrivacyChangeKind::RemovedParam,
                        detail: name,
                    });
                }
                current = cleaned;
                url_changed = true;
            }
        }

        let final_parsed = Url::parse(&current).ok();
        let doc_parsed = document_url.and_then(|d| Url::parse(d).ok());

        let mut headers: Vec<(String, String)> = Vec::with_capacity(incoming_headers.len() + 2);
        let mut has_gpc = false;
        let mut has_dnt = false;

        for (name, value) in incoming_headers {
            let lower = name.to_ascii_lowercase();

            if cfg.strip_tracking_headers && Self::is_tracking_header(&lower) {
                changes.push(PrivacyChange {
                    kind: PrivacyChangeKind::StrippedHeader,
                    detail: name.clone(),
                });
                continue;
            }

            if hint_is_stripped(&lower, cfg.client_hints) {
                changes.push(PrivacyChange {
                    kind: PrivacyChangeKind::StrippedHeader,
                    detail: name.clone(),
                });
                continue;
            }

            if lower == "dnt" {
                if cfg.send_dnt {
                    has_dnt = true;
                    if value != "1" {
                        headers.push((name.clone(), "1".to_string()));
                        changes.push(PrivacyChange {
                            kind: PrivacyChangeKind::AddedDnt,
                            detail: "1".to_string(),
                        });
                    } else {
                        headers.push((name.clone(), value.clone()));
                    }
                } else {
                    changes.push(PrivacyChange {
                        kind: PrivacyChangeKind::StrippedHeader,
                        detail: name.clone(),
                    });
                }
                continue;
            }

            if lower == "sec-gpc" {
                if cfg.send_gpc {
                    has_gpc = true;
                    if value != "1" {
                        headers.push((name.clone(), "1".to_string()));
                        changes.push(PrivacyChange {
                            kind: PrivacyChangeKind::AddedGpc,
                            detail: "1".to_string(),
                        });
                    } else {
                        headers.push((name.clone(), value.clone()));
                    }
                } else {
                    headers.push((name.clone(), value.clone()));
                }
                continue;
            }

            if lower == "referer" {
                match referer_action(
                    cfg.referrer_policy,
                    doc_parsed.as_ref(),
                    final_parsed.as_ref(),
                ) {
                    RefererAction::Keep => headers.push((name.clone(), value.clone())),
                    RefererAction::Remove => {
                        changes.push(PrivacyChange {
                            kind: PrivacyChangeKind::RemovedReferrer,
                            detail: value.clone(),
                        });
                    }
                    RefererAction::Rewrite(new_value) => {
                        if new_value == *value {
                            headers.push((name.clone(), value.clone()));
                        } else {
                            changes.push(PrivacyChange {
                                kind: PrivacyChangeKind::RewroteReferrer,
                                detail: new_value.clone(),
                            });
                            headers.push((name.clone(), new_value));
                        }
                    }
                }
                continue;
            }

            headers.push((name.clone(), value.clone()));
        }

        if cfg.send_gpc && !has_gpc {
            headers.push(("Sec-GPC".to_string(), "1".to_string()));
            changes.push(PrivacyChange {
                kind: PrivacyChangeKind::AddedGpc,
                detail: "1".to_string(),
            });
        }

        if cfg.send_dnt && !has_dnt {
            headers.push(("DNT".to_string(), "1".to_string()));
            changes.push(PrivacyChange {
                kind: PrivacyChangeKind::AddedDnt,
                detail: "1".to_string(),
            });
        }

        SanitizedRequest {
            url: current,
            headers,
            changes,
            url_changed,
            upgraded,
        }
    }

    /// JavaScript de *hardening* para inyectar al inicio del documento.
    ///
    /// Devuelve `""` si `enabled` o `hardening_js` son `false`. En caso contrario
    /// devuelve una IIFE ES5-ish (sin `let`/`const`/flechas, sin `</script>` literales)
    /// con bloques `try/catch` independientes:
    ///
    /// - `navigator.globalPrivacyControl === true` (si `send_gpc`), definido en
    ///   `Navigator.prototype` con *fallback* a la instancia;
    /// - `navigator.doNotTrack === "1"` (si `send_dnt`), igual;
    /// - `RTCPeerConnection`, `webkitRTCPeerConnection` y `mozRTCPeerConnection`
    ///   anulados a `undefined` (si `disable_webrtc`).
    pub fn hardening_js(&self) -> String {
        let cfg = &self.config;
        if !cfg.enabled || !cfg.hardening_js {
            return String::new();
        }

        let mut out = String::new();
        out.push_str("(function () {\n");
        out.push_str("  'use strict';\n");

        if cfg.send_gpc {
            out.push_str(GPC_JS);
        }
        if cfg.send_dnt {
            out.push_str(DNT_JS);
        }
        if cfg.disable_webrtc {
            out.push_str(WEBRTC_JS);
        }

        out.push_str("})();\n");
        out
    }

    /// Decide si un nombre de parámetro ya decodificado debe eliminarse.
    fn is_tracking_param(&self, decoded_name: &str) -> bool {
        let lower = decoded_name.to_lowercase();
        if self
            .config
            .allow_params
            .iter()
            .any(|p| p.to_lowercase() == lower)
        {
            return false;
        }
        if TRACKING_PARAMS.contains(&lower.as_str()) {
            return true;
        }
        if TRACKING_PREFIXES.iter().any(|p| lower.starts_with(p)) {
            return true;
        }
        self.config
            .extra_params
            .iter()
            .any(|p| p.to_lowercase() == lower)
    }

    /// Filtra la query de una URL `http(s)` absoluta conservando el resto byte a byte.
    fn strip_query_params(&self, url: &str) -> (String, Vec<String>) {
        let Ok(parsed) = Url::parse(url) else {
            return (url.to_string(), Vec::new());
        };
        if !matches!(parsed.scheme(), "http" | "https") {
            return (url.to_string(), Vec::new());
        }

        let (before_frag, fragment) = match url.find('#') {
            Some(i) => (&url[..i], &url[i..]),
            None => (url, ""),
        };
        let Some(qpos) = before_frag.find('?') else {
            return (url.to_string(), Vec::new());
        };
        let base = &before_frag[..qpos];
        let query = &before_frag[qpos + 1..];
        if query.is_empty() {
            return (url.to_string(), Vec::new());
        }

        let mut kept: Vec<&str> = Vec::new();
        let mut removed: Vec<String> = Vec::new();

        for segment in query.split('&') {
            if segment.is_empty() {
                continue;
            }
            let name = form_urlencoded::parse(segment.as_bytes())
                .next()
                .map(|(k, _)| k.into_owned())
                .unwrap_or_default();
            if !name.is_empty() && self.is_tracking_param(&name) {
                removed.push(name);
            } else {
                kept.push(segment);
            }
        }

        if removed.is_empty() {
            return (url.to_string(), Vec::new());
        }

        let mut out = String::with_capacity(url.len());
        out.push_str(base);
        if !kept.is_empty() {
            out.push('?');
            out.push_str(&kept.join("&"));
        }
        out.push_str(fragment);
        (out, removed)
    }
}

/// Bloque JS para `navigator.globalPrivacyControl`.
const GPC_JS: &str = "\
  try {
    if (typeof Navigator !== 'undefined' && Navigator.prototype) {
      try {
        Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', { get: function () { return true; }, configurable: true });
      } catch (e) {}
    }
    if (typeof navigator !== 'undefined' && navigator.globalPrivacyControl !== true) {
      try {
        Object.defineProperty(navigator, 'globalPrivacyControl', { get: function () { return true; }, configurable: true });
      } catch (e) {}
    }
  } catch (e) {}
";

/// Bloque JS para `navigator.doNotTrack`.
const DNT_JS: &str = "\
  try {
    if (typeof Navigator !== 'undefined' && Navigator.prototype) {
      try {
        Object.defineProperty(Navigator.prototype, 'doNotTrack', { get: function () { return '1'; }, configurable: true });
      } catch (e) {}
    }
    if (typeof navigator !== 'undefined' && navigator.doNotTrack !== '1') {
      try {
        Object.defineProperty(navigator, 'doNotTrack', { get: function () { return '1'; }, configurable: true });
      } catch (e) {}
    }
  } catch (e) {}
";

/// Bloque JS para anular WebRTC.
const WEBRTC_JS: &str = "\
  try {
    if (typeof window !== 'undefined') {
      try {
        Object.defineProperty(window, 'RTCPeerConnection', { value: undefined, writable: false, configurable: false });
      } catch (e) {
        try { window.RTCPeerConnection = undefined; } catch (e2) {}
      }
      try {
        Object.defineProperty(window, 'webkitRTCPeerConnection', { value: undefined, writable: false, configurable: false });
      } catch (e) {
        try { window.webkitRTCPeerConnection = undefined; } catch (e2) {}
      }
      try {
        Object.defineProperty(window, 'mozRTCPeerConnection', { value: undefined, writable: false, configurable: false });
      } catch (e) {
        try { window.mozRTCPeerConnection = undefined; } catch (e2) {}
      }
    }
  } catch (e) {}
";

/// Acción a aplicar sobre la cabecera `Referer`.
enum RefererAction {
    Keep,
    Remove,
    Rewrite(String),
}

/// Calcula qué hacer con el `Referer` según la política, el documento y la URL final.
fn referer_action(
    policy: ReferrerPolicy,
    document: Option<&Url>,
    target: Option<&Url>,
) -> RefererAction {
    match policy {
        ReferrerPolicy::Off => RefererAction::Keep,
        ReferrerPolicy::StripAll => RefererAction::Remove,
        ReferrerPolicy::SameOrigin => {
            let (Some(doc), Some(target)) = (document, target) else {
                return RefererAction::Keep;
            };
            if same_origin(doc, target) {
                RefererAction::Keep
            } else {
                RefererAction::Remove
            }
        }
        ReferrerPolicy::CrossOriginStrict => {
            let (Some(doc), Some(target)) = (document, target) else {
                return RefererAction::Keep;
            };
            if doc.scheme() == "https" && target.scheme() == "http" {
                return RefererAction::Remove;
            }
            if same_site(doc, target) {
                return RefererAction::Keep;
            }
            match origin_string(doc) {
                Some(origin) => RefererAction::Rewrite(origin),
                None => RefererAction::Remove,
            }
        }
    }
}

/// `true` si ambas URLs tienen el mismo esquema, host y puerto efectivo.
fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host() == b.host()
        && a.port_or_known_default() == b.port_or_known_default()
}

/// `true` si ambas URLs comparten dominio registrable (o host, para IP/fallback).
fn same_site(a: &Url, b: &Url) -> bool {
    match (site_key(a), site_key(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// Clave de *site*: dominio registrable (`eTLD+1` vía `psl`); para IP, la IP; si `psl`
/// no reconoce el host (p. ej. `localhost`), las dos últimas etiquetas.
fn site_key(url: &Url) -> Option<String> {
    match url.host()? {
        Host::Domain(domain) => {
            let lower = domain.trim_end_matches('.').to_ascii_lowercase();
            if lower.is_empty() {
                return None;
            }
            if let Some(reg) = psl::domain_str(&lower) {
                return Some(reg.to_ascii_lowercase());
            }
            Some(fallback_site(&lower))
        }
        Host::Ipv4(ip) => Some(ip.to_string()),
        Host::Ipv6(ip) => Some(ip.to_string()),
    }
}

/// Fallback por etiquetas cuando `psl` no devuelve dominio registrable.
fn fallback_site(domain: &str) -> String {
    let labels: Vec<&str> = domain.split('.').filter(|l| !l.is_empty()).collect();
    match labels.len() {
        0 => domain.to_string(),
        1 => labels[0].to_string(),
        n => format!("{}.{}", labels[n - 2], labels[n - 1]),
    }
}

/// Origen serializado con barra final (`esquema://host[:puerto]/`), o `None` si el
/// origen es opaco (p. ej. `file://`).
fn origin_string(url: &Url) -> Option<String> {
    let origin = url.origin();
    if origin.is_tuple() {
        Some(format!("{}/", origin.ascii_serialization()))
    } else {
        None
    }
}

/// `true` si el host de la URL es loopback (`localhost`, `*.localhost`, `127.0.0.1`,
/// `[::1]`).
fn is_loopback_host(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(domain)) => {
            let lower = domain.trim_end_matches('.').to_ascii_lowercase();
            lower == "localhost" || lower.ends_with(".localhost")
        }
        Some(Host::Ipv4(ip)) => ip == Ipv4Addr::LOCALHOST,
        Some(Host::Ipv6(ip)) => ip == Ipv6Addr::LOCALHOST,
        None => false,
    }
}

/// Devuelve la URL con `http://` cambiado a `https://` si procede (esquema `http` y
/// host no loopback), conservando el resto del texto original.
fn try_upgrade_https(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    if parsed.scheme() != "http" {
        return None;
    }
    if is_loopback_host(&parsed) {
        return None;
    }
    let sep = url.find("://")?;
    if !url[..sep].eq_ignore_ascii_case("http") {
        return None;
    }
    let mut out = String::with_capacity(url.len() + 1);
    out.push_str("https");
    out.push_str(&url[sep..]);
    Some(out)
}

/// `true` si la cabecera (nombre en minúsculas) debe eliminarse según el modo de
/// client hints.
fn hint_is_stripped(lower_name: &str, mode: ClientHintsMode) -> bool {
    match mode {
        ClientHintsMode::Allow => false,
        ClientHintsMode::Minimize => HIGH_ENTROPY_HINTS.contains(&lower_name),
        ClientHintsMode::Disable => lower_name.starts_with("sec-ch-ua"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_site_takes_last_two_labels() {
        assert_eq!(fallback_site("localhost"), "localhost");
        assert_eq!(fallback_site("a.localhost"), "a.localhost");
        assert_eq!(fallback_site("x.y.z.localhost"), "z.localhost");
        assert_eq!(fallback_site("example.invalid"), "example.invalid");
        assert_eq!(fallback_site("a.b.example.invalid"), "example.invalid");
    }

    #[test]
    fn site_key_uses_psl_and_fallback() {
        let url = |s: &str| Url::parse(s).expect("url de prueba válida");
        assert_eq!(
            site_key(&url("https://a.b.example.co.uk/x")).as_deref(),
            Some("example.co.uk")
        );
        assert_eq!(
            site_key(&url("https://example.com/x")).as_deref(),
            Some("example.com")
        );
        assert_eq!(
            site_key(&url("http://localhost:3000/x")).as_deref(),
            Some("localhost")
        );
        assert_eq!(
            site_key(&url("http://127.0.0.1:3000/x")).as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(
            site_key(&url("http://[::1]:3000/x")).as_deref(),
            Some("::1")
        );
    }

    #[test]
    fn origin_string_has_trailing_slash_and_handles_default_ports() {
        let url = |s: &str| Url::parse(s).expect("url de prueba válida");
        assert_eq!(
            origin_string(&url("https://example.com:443/a/b")).as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(
            origin_string(&url("http://example.com:8080/a")).as_deref(),
            Some("http://example.com:8080/")
        );
        assert_eq!(
            origin_string(&url("https://[::1]:8443/a")).as_deref(),
            Some("https://[::1]:8443/")
        );
        assert_eq!(origin_string(&url("file:///tmp/x")), None);
    }

    #[test]
    fn try_upgrade_only_for_plain_http_non_loopback() {
        assert_eq!(
            try_upgrade_https("http://example.com/a?b=1#c").as_deref(),
            Some("https://example.com/a?b=1#c")
        );
        assert_eq!(
            try_upgrade_https("HTTP://Example.com/Path").as_deref(),
            Some("https://Example.com/Path")
        );
        assert_eq!(try_upgrade_https("https://example.com/"), None);
        assert_eq!(try_upgrade_https("http://localhost/"), None);
        assert_eq!(try_upgrade_https("http://foo.localhost:8080/"), None);
        assert_eq!(try_upgrade_https("http://127.0.0.1/"), None);
        assert_eq!(try_upgrade_https("http://[::1]:99/"), None);
        assert_eq!(try_upgrade_https("http://[0:0:0:0:0:0:0:1]/"), None);
        assert_eq!(try_upgrade_https("relative"), None);
        assert_eq!(try_upgrade_https("ftp://example.com/"), None);
    }

    #[test]
    fn hint_modes() {
        assert!(!hint_is_stripped("sec-ch-ua-model", ClientHintsMode::Allow));
        assert!(hint_is_stripped(
            "sec-ch-ua-model",
            ClientHintsMode::Minimize
        ));
        assert!(!hint_is_stripped("sec-ch-ua", ClientHintsMode::Minimize));
        assert!(!hint_is_stripped(
            "sec-ch-prefers-color-scheme",
            ClientHintsMode::Minimize
        ));
        assert!(hint_is_stripped("sec-ch-ua", ClientHintsMode::Disable));
        assert!(hint_is_stripped(
            "sec-ch-ua-platform",
            ClientHintsMode::Disable
        ));
        assert!(!hint_is_stripped(
            "sec-ch-prefers-color-scheme",
            ClientHintsMode::Disable
        ));
    }

    #[test]
    fn same_origin_compares_effective_port() {
        let url = |s: &str| Url::parse(s).expect("url de prueba válida");
        assert!(same_origin(
            &url("https://example.com:443/a"),
            &url("https://example.com/b")
        ));
        assert!(!same_origin(
            &url("http://example.com/a"),
            &url("https://example.com/a")
        ));
        assert!(!same_origin(
            &url("https://example.com:8443/a"),
            &url("https://example.com/a")
        ));
    }
}
