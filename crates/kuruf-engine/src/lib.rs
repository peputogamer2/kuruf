// SPDX-License-Identifier: GPL-3.0-or-later
//! # kuruf-engine — el escudo integral de Kürüf
//!
//! Reúne en una sola API el motor de bloqueo compatible con uBlock Origin
//! ([`kuruf_adblock`]), la capa de privacidad de peticiones ([`kuruf_privacy`]) y la
//! configuración ([`kuruf_config`]). `Shield` es `Send + Sync` y barato de compartir
//! vía `Arc` entre el proxy, la UI, la CLI y el fork de Chromium (FFI).
//!
//! ## Orden de evaluación de [`Shield::check`]
//!
//! 1. Sitio de confianza (`filters.trusted_sites`, `@@...$document`) o filtrado
//!    desactivado → no se bloquea; la privacidad sí se aplica.
//! 2. Privacidad: parámetros de rastreo, Referer, GPC/DNT, client hints, HTTPS.
//! 3. Adblock sobre la URL ya saneada: red + matriz dinámica.
//! 4. Si se permite, se aplican los `$removeparam` de los filtros que coincidieron y se
//!    devuelven los `$csp` que correspondan a la respuesta.
//!
//! Las estadísticas son atómicas y se actualizan en cada llamada a [`Shield::check`] y
//! [`Shield::page_injection`].

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

pub use kuruf_adblock::{
    apply_remove_params, CosmeticCounts, CosmeticResult, DynamicAction, DynamicMatrix, DynamicRule,
    DynamicType, EngineStats, FilterEngine, HtmlFilter, ListStats, MatchKind, MatchedFilter,
    NetworkDecision, RemoveParam, RequestType, ScriptletCall,
};
pub use kuruf_config::{
    Config, ConfigError, FiltersConfig, GeneralConfig, ListsConfig, ProxyConfig, StorageConfig,
    Subscription,
};
pub use kuruf_lists::INTERNAL_ID;
pub use kuruf_privacy::{
    ClientHintsMode, PrivacyChange, PrivacyChangeKind, PrivacyConfig, PrivacyEngine,
    ReferrerPolicy, SanitizedRequest,
};

use kuruf_adblock::{Request, RequestType as Rt};

/// Versión de Kürüf.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Petición que se quiere evaluar con el escudo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShieldRequest {
    /// URL de la petición (recurso solicitado).
    pub url: String,
    /// URL de la página/documento que origina la petición, si existe.
    pub document_url: Option<String>,
    /// Tipo de recurso (`RequestType`).
    pub request_type: RequestType,
    /// Método HTTP ("GET" por defecto).
    pub method: String,
    /// Cabeceras HTTP entrantes.
    pub headers: Vec<(String, String)>,
}

impl ShieldRequest {
    /// Construye una petición GET sin cabeceras.
    pub fn get(
        url: impl Into<String>,
        document_url: Option<String>,
        request_type: RequestType,
    ) -> Self {
        Self {
            url: url.into(),
            document_url,
            request_type,
            method: "GET".to_string(),
            headers: Vec::new(),
        }
    }

    /// Añade cabeceras a la petición.
    pub fn with_headers(mut self, headers: Vec<(String, String)>) -> Self {
        self.headers = headers;
        self
    }
}

/// Acción final del escudo sobre una petición.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VerdictAction {
    /// La petición sigue adelante (con la URL y cabeceras saneadas).
    Allow,
    /// La petición se bloquea.
    Block,
    /// La petición se sustituye por un recurso neutered (`verdict.redirect`).
    Redirect,
}

/// Resultado completo de evaluar una petición.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShieldVerdict {
    /// Acción a tomar.
    pub action: VerdictAction,
    /// URL final (saneada por privacidad y, si aplica, `$removeparam`).
    pub url: String,
    /// Cabeceras finales a enviar al servidor.
    pub headers: Vec<(String, String)>,
    /// Valores `$csp` que añadir a la respuesta del documento.
    pub csp: Vec<String>,
    /// Token de recurso cuando `action == Redirect`.
    pub redirect: Option<String>,
    /// Filtros y reglas que coincidieron (para el panel del escudo / depuración).
    pub matched: Vec<MatchedFilter>,
    /// Texto del filtro o regla que causó el bloqueo/redirección.
    pub blocked_by: Option<String>,
    /// La página está en sitio de confianza o exceptuada con `$document`.
    pub trusted_site: bool,
    /// Cambios aplicados (privacidad y `$removeparam`), legibles para depuración.
    pub changes: Vec<String>,
}

impl ShieldVerdict {
    /// `true` si la petición no debe salir a la red tal cual.
    pub fn is_blocked(&self) -> bool {
        matches!(self.action, VerdictAction::Block | VerdictAction::Redirect)
    }
}

/// Plan de inyección para una página (CSS cosmético + JS de hardening/scriptlets).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageInjection {
    /// CSS listo para inyectar (ocultación cosmética).
    pub css: String,
    /// JS listo para inyectar al inicio del documento (hardening + procedurales + scriptlets).
    pub js: String,
    /// La página está exceptuada de filtrado (sitio de confianza o `$document`).
    pub trusted: bool,
    /// Contadores de lo inyectado.
    pub counts: CosmeticCounts,
    /// Filtros HTML (`##^...`) activos; el proxy puede ignorarlos o aplicarlos.
    pub html_filters: Vec<HtmlFilter>,
}

/// Estadísticas acumuladas del escudo.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShieldStats {
    /// Peticiones evaluadas con [`Shield::check`].
    pub requests_total: u64,
    /// Peticiones bloqueadas o redirigidas.
    pub blocked_total: u64,
    /// Peticiones redirigidas a un recurso neutered.
    pub redirected_total: u64,
    /// Peticiones permitidas cuyo URL o cabeceras se modificaron.
    pub modified_total: u64,
    /// Páginas con [`Shield::page_injection`] evaluada.
    pub pages_total: u64,
    /// Bloqueos por lista (id de lista o "dynamic"), orden descendente.
    pub blocks_by_list: Vec<(String, u64)>,
}

#[derive(Default)]
struct Counters {
    requests_total: AtomicU64,
    blocked_total: AtomicU64,
    redirected_total: AtomicU64,
    modified_total: AtomicU64,
    pages_total: AtomicU64,
}

/// Escudo Kürüf: motor de filtros + privacidad + estadísticas, listo para compartir.
pub struct Shield {
    adblock: Arc<FilterEngine>,
    privacy: PrivacyEngine,
    filters_enabled: bool,
    trusted_sites: Vec<String>,
    counters: Counters,
    blocks_by_list: Mutex<Vec<(String, u64)>>,
}

impl fmt::Debug for Shield {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Shield")
            .field("filters_enabled", &self.filters_enabled)
            .field("trusted_sites", &self.trusted_sites)
            .field("stats", &self.stats())
            .finish()
    }
}

impl Shield {
    /// Construye el escudo con la configuración dada y los textos de listas `(id, texto)`.
    /// No añade la lista interna automáticamente; usa
    /// [`Shield::from_config_with_internal`] si la quieres incluir.
    pub fn from_config(config: &Config, lists: &[(String, String)]) -> Shield {
        Self::build(config, lists, false)
    }

    /// Como [`Shield::from_config`], pero garantiza que la lista interna de Kürüf esté
    /// cargada (si no venía en `lists`).
    pub fn from_config_with_internal(config: &Config, lists: &[(String, String)]) -> Shield {
        Self::build(config, lists, true)
    }

    fn build(config: &Config, lists: &[(String, String)], add_internal: bool) -> Shield {
        let mut engine = FilterEngine::new();
        if config.filters.enabled {
            let mut has_internal = false;
            for (id, text) in lists {
                if id == INTERNAL_ID {
                    has_internal = true;
                }
                if id.is_empty() || text.is_empty() {
                    continue;
                }
                engine.add_filter_list(id, text);
            }
            if add_internal && !has_internal {
                engine.add_filter_list(INTERNAL_ID, kuruf_lists::internal_list_text());
            }
            if !config.filters.dynamic_rules.is_empty() {
                let text = config.filters.dynamic_rules.join("\n");
                let _ = engine.set_dynamic_rules_text(&text);
            }
            engine.finalize();
        }
        let trusted_sites = config
            .filters
            .trusted_sites
            .iter()
            .map(|s| normalize_site(s))
            .filter(|s| !s.is_empty())
            .collect();
        Shield {
            adblock: Arc::new(engine),
            privacy: PrivacyEngine::new(config.privacy.clone()),
            filters_enabled: config.filters.enabled,
            trusted_sites,
            counters: Counters::default(),
            blocks_by_list: Mutex::new(Vec::new()),
        }
    }

    /// Evalúa una petición: privacidad + bloqueo + matriz dinámica + `$removeparam`.
    pub fn check(&self, req: &ShieldRequest) -> ShieldVerdict {
        self.counters.requests_total.fetch_add(1, Ordering::Relaxed);

        let method = if req.method.is_empty() {
            "GET"
        } else {
            req.method.as_str()
        };

        // 1. Privacidad siempre (salvo que esté desactivada en su config).
        let privacy_res =
            self.privacy
                .sanitize_request(&req.url, req.document_url.as_deref(), &req.headers);
        let privacy_changed = privacy_res.url_changed || !privacy_res.changes.is_empty();

        let mut verdict = ShieldVerdict {
            action: VerdictAction::Allow,
            url: privacy_res.url.clone(),
            headers: privacy_res.headers.clone(),
            csp: Vec::new(),
            redirect: None,
            matched: Vec::new(),
            blocked_by: None,
            trusted_site: false,
            changes: privacy_res
                .changes
                .iter()
                .map(|c| format!("{}: {}", c.kind.as_str(), c.detail))
                .collect(),
        };

        let page_for_trust = req.document_url.as_deref().unwrap_or(req.url.as_str());
        let trusted_by_config = !self.trusted_sites.is_empty()
            && (self.is_trusted(&req.url) || self.is_trusted(page_for_trust));

        // 2. Filtrado desactivado o sitio de confianza por configuración.
        if !self.filters_enabled || trusted_by_config {
            verdict.trusted_site = trusted_by_config;
            if privacy_changed {
                self.counters.modified_total.fetch_add(1, Ordering::Relaxed);
            }
            return verdict;
        }

        // 3. Adblock sobre la URL saneada.
        let doc_for_adblock: Option<&str> = match req.document_url.as_deref() {
            Some(d) => Some(d),
            None if req.request_type == Rt::Document => Some(verdict.url.as_str()),
            None => None,
        };
        let ad_req = Request {
            url: verdict.url.as_str(),
            document_url: doc_for_adblock,
            request_type: req.request_type,
            method,
        };
        let decision = self.adblock.check_network(&ad_req);
        verdict.matched = decision.matched.clone();

        if decision.trusted_site {
            verdict.trusted_site = true;
            if privacy_changed {
                self.counters.modified_total.fetch_add(1, Ordering::Relaxed);
            }
            return verdict;
        }

        if decision.blocked {
            self.counters.blocked_total.fetch_add(1, Ordering::Relaxed);
            if let Some(token) = decision.redirect.clone() {
                verdict.action = VerdictAction::Redirect;
                verdict.redirect = Some(token);
                self.counters
                    .redirected_total
                    .fetch_add(1, Ordering::Relaxed);
            } else {
                verdict.action = VerdictAction::Block;
            }
            if let Some(cause) = decision
                .matched
                .iter()
                .find(|m| {
                    matches!(
                        m.kind,
                        MatchKind::Block | MatchKind::Redirect | MatchKind::DynamicBlock
                    )
                })
                .or_else(|| {
                    decision
                        .matched
                        .iter()
                        .find(|m| m.kind == MatchKind::DynamicBlock)
                })
            {
                verdict.blocked_by = Some(cause.text.clone());
                self.bump_block_list(&cause.list_id);
            }
            verdict.changes.push(format!(
                "blocked: {}",
                verdict.blocked_by.as_deref().unwrap_or("filter")
            ));
            return verdict;
        }

        // 4. Permitida: CSP para respuestas de documento y $removeparam.
        verdict.csp = decision.csp.clone();
        let mut removeparam_changed = false;
        if !decision.remove_params.is_empty() {
            let before = verdict.url.clone();
            let after = apply_remove_params(&before, &decision.remove_params);
            if after != before {
                removeparam_changed = true;
                let rules = decision
                    .remove_params
                    .iter()
                    .filter(|r| !r.except)
                    .map(|r| r.raw.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                verdict.changes.push(format!("removed-param: {}", rules));
                verdict.url = after;
            }
        }

        if privacy_changed || removeparam_changed {
            self.counters.modified_total.fetch_add(1, Ordering::Relaxed);
        }
        verdict
    }

    /// Plan de inyección (CSS cosmético + JS) para una página.
    pub fn page_injection(&self, page_url: &str) -> PageInjection {
        self.counters.pages_total.fetch_add(1, Ordering::Relaxed);
        let hardening = self.privacy.hardening_js();
        let mut js_parts: Vec<String> = Vec::new();
        if !hardening.is_empty() {
            js_parts.push(hardening);
        }

        let trusted_by_config = self.is_trusted(page_url);
        let mut page_trusted_by_filters = false;
        if self.filters_enabled && !trusted_by_config {
            let doc_req = Request {
                url: page_url,
                document_url: Some(page_url),
                request_type: Rt::Document,
                method: "GET",
            };
            page_trusted_by_filters = self.adblock.check_network(&doc_req).trusted_site;
        }
        let trusted = trusted_by_config || page_trusted_by_filters;

        if trusted || !self.filters_enabled {
            return PageInjection {
                css: String::new(),
                js: js_parts.join("\n"),
                trusted,
                counts: CosmeticCounts::default(),
                html_filters: Vec::new(),
            };
        }

        let cosmetic = self.adblock.cosmetic_for(page_url);
        if !cosmetic.js.is_empty() {
            js_parts.push(cosmetic.js);
        }
        PageInjection {
            css: cosmetic.css,
            js: js_parts.join("\n"),
            trusted: false,
            counts: cosmetic.counts,
            html_filters: cosmetic.html_filters,
        }
    }

    /// Estadísticas acumuladas.
    pub fn stats(&self) -> ShieldStats {
        let mut blocks = self
            .blocks_by_list
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        blocks.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ShieldStats {
            requests_total: self.counters.requests_total.load(Ordering::Relaxed),
            blocked_total: self.counters.blocked_total.load(Ordering::Relaxed),
            redirected_total: self.counters.redirected_total.load(Ordering::Relaxed),
            modified_total: self.counters.modified_total.load(Ordering::Relaxed),
            pages_total: self.counters.pages_total.load(Ordering::Relaxed),
            blocks_by_list: blocks,
        }
    }

    /// Reinicia los contadores.
    pub fn reset_stats(&self) {
        self.counters.requests_total.store(0, Ordering::Relaxed);
        self.counters.blocked_total.store(0, Ordering::Relaxed);
        self.counters.redirected_total.store(0, Ordering::Relaxed);
        self.counters.modified_total.store(0, Ordering::Relaxed);
        self.counters.pages_total.store(0, Ordering::Relaxed);
        if let Ok(mut g) = self.blocks_by_list.lock() {
            g.clear();
        }
    }

    /// `true` si el host de `url` está en `filters.trusted_sites`.
    pub fn is_trusted(&self, url: &str) -> bool {
        if self.trusted_sites.is_empty() {
            return false;
        }
        let Some(host) = host_of(url) else {
            return false;
        };
        self.trusted_sites
            .iter()
            .any(|site| site == "*" || host_matches(&host, site))
    }

    /// Acceso al motor de filtros subyacente (pruebas, CLI, panel del escudo).
    pub fn adblock(&self) -> &FilterEngine {
        &self.adblock
    }

    /// Estadísticas internas del motor de filtros.
    pub fn engine_stats(&self) -> EngineStats {
        self.adblock.stats()
    }

    /// `true` si el filtrado de red/cosmético está activo.
    pub fn filters_enabled(&self) -> bool {
        self.filters_enabled
    }

    /// Reemplaza la matriz dinámica por el texto dado (formato "My rules" de uBO).
    pub fn set_dynamic_rules_text(&self, text: &str) -> Vec<Result<DynamicRule, String>> {
        self.adblock.set_dynamic_rules_text(text)
    }

    /// Reglas dinámicas activas.
    pub fn dynamic_rules(&self) -> Vec<DynamicRule> {
        self.adblock.dynamic_rules()
    }

    fn bump_block_list(&self, list_id: &str) {
        if let Ok(mut g) = self.blocks_by_list.lock() {
            if let Some(entry) = g.iter_mut().find(|(id, _)| id == list_id) {
                entry.1 += 1;
            } else {
                g.push((list_id.to_string(), 1));
            }
        }
    }
}

/// Extrae el host en minúsculas de una URL absoluta.
fn host_of(url: &str) -> Option<String> {
    url::Url::parse(url.trim())
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
}

/// `host` coincide con `site` (igual o subdominio).
fn host_matches(host: &str, site: &str) -> bool {
    if host == site {
        return true;
    }
    host.len() > site.len()
        && host.ends_with(site)
        && host.as_bytes()[host.len() - site.len() - 1] == b'.'
}

/// Normaliza una entrada de `trusted_sites`: admite host, URL o `*.host`.
fn normalize_site(raw: &str) -> String {
    let mut s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return s;
    }
    if s == "*" {
        return s;
    }
    if let Some(pos) = s.find("://") {
        s = s[pos + 3..].to_string();
    }
    if let Some(pos) = s.find(['/', '?', '#']) {
        s.truncate(pos);
    }
    if let Some(pos) = s.rfind('@') {
        s = s[pos + 1..].to_string();
    }
    // Quitar puerto (respetando IPv6 entre corchetes).
    if !s.starts_with('[') {
        if let Some(pos) = s.find(':') {
            s.truncate(pos);
        }
    }
    while let Some(rest) = s.strip_prefix("*.") {
        s = rest.to_string();
    }
    while let Some(rest) = s.strip_prefix('.') {
        s = rest.to_string();
    }
    while s.ends_with('.') {
        s.pop();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo_config() -> Config {
        let mut cfg = Config::default();
        cfg.storage.data_dir = Some(std::env::temp_dir().to_string_lossy().into_owned());
        cfg.filters.dynamic_rules = vec!["* blocked.test * block".to_string()];
        cfg.filters.trusted_sites = vec!["trusted.test".to_string()];
        cfg
    }

    fn demo_lists() -> Vec<(String, String)> {
        vec![(
            "demo".to_string(),
            "||ads.example^$third-party\n||tracker.example^$script\n@@||ads.example/ok.js$script\nexample.com##.ad-box\n||redir.example^$redirect=noopjs\n||redirrule.example^$redirect-rule=noopjs\n||redirrule.example^$script\n||csp.example^$csp=default-src 'self'\n||utm.example^$removeparam=utm_extra\n".to_string(),
        )]
    }

    #[test]
    fn blocks_and_allows() {
        let cfg = demo_config();
        let lists = demo_lists();
        let shield = Shield::from_config(&cfg, &lists);
        let doc = Some("https://news.example/article".to_string());

        let blocked = shield.check(&ShieldRequest::get(
            "https://ads.example/banner.js",
            doc.clone(),
            RequestType::Script,
        ));
        assert_eq!(blocked.action, VerdictAction::Block);
        assert!(blocked.blocked_by.is_some());

        let allowed = shield.check(&ShieldRequest::get(
            "https://ads.example/ok.js",
            doc.clone(),
            RequestType::Script,
        ));
        assert_eq!(allowed.action, VerdictAction::Allow);

        // First-party: $third-party no aplica.
        let first_party = shield.check(&ShieldRequest::get(
            "https://ads.example/banner.js",
            Some("https://ads.example/".to_string()),
            RequestType::Script,
        ));
        assert_eq!(first_party.action, VerdictAction::Allow);
    }

    #[test]
    fn privacy_and_removeparam_are_applied() {
        let cfg = demo_config();
        let lists = demo_lists();
        let shield = Shield::from_config(&cfg, &lists);
        let req = ShieldRequest::get(
            "https://utm.example/page?utm_source=x&utm_extra=1&keep=2",
            Some("https://news.example/article".to_string()),
            RequestType::Document,
        );
        let v = shield.check(&req);
        assert_eq!(v.action, VerdictAction::Allow);
        assert_eq!(v.url, "https://utm.example/page?keep=2");
        assert!(v
            .headers
            .iter()
            .any(|(k, val)| k.eq_ignore_ascii_case("sec-gpc") && val == "1"));
        assert!(v.changes.iter().any(|c| c.starts_with("removed-param")));
    }

    #[test]
    fn redirect_and_dynamic_rules() {
        let cfg = demo_config();
        let lists = demo_lists();
        let shield = Shield::from_config(&cfg, &lists);
        let doc = Some("https://news.example/".to_string());

        let redir = shield.check(&ShieldRequest::get(
            "https://redir.example/ad.js",
            doc.clone(),
            RequestType::Script,
        ));
        assert_eq!(redir.action, VerdictAction::Redirect);
        assert_eq!(redir.redirect.as_deref(), Some("noopjs"));

        // redirect-rule no bloquea por sí solo.
        let rule_alone = shield.check(&ShieldRequest::get(
            "https://redirrule.example/data.json",
            doc.clone(),
            RequestType::Xhr,
        ));
        assert_eq!(rule_alone.action, VerdictAction::Allow);

        // ...pero cuando otro filtro bloquea, redirige.
        let rule_blocked = shield.check(&ShieldRequest::get(
            "https://redirrule.example/app.js",
            doc.clone(),
            RequestType::Script,
        ));
        assert_eq!(rule_blocked.action, VerdictAction::Redirect);
        assert_eq!(rule_blocked.redirect.as_deref(), Some("noopjs"));

        // Regla dinámica bloquea aunque no haya filtro estático.
        let dyn_block = shield.check(&ShieldRequest::get(
            "https://cdn.blocked.test/x.css",
            doc.clone(),
            RequestType::Stylesheet,
        ));
        assert_eq!(dyn_block.action, VerdictAction::Block);
        assert_eq!(
            dyn_block.blocked_by.as_deref(),
            Some("* blocked.test * block")
        );
    }

    #[test]
    fn trusted_site_disables_filtering_and_csp_is_returned() {
        let cfg = demo_config();
        let lists = demo_lists();
        let shield = Shield::from_config(&cfg, &lists);

        let trusted = shield.check(&ShieldRequest::get(
            "https://ads.example/banner.js",
            Some("https://trusted.test/page".to_string()),
            RequestType::Script,
        ));
        assert_eq!(trusted.action, VerdictAction::Allow);
        assert!(trusted.trusted_site);

        let csp = shield.check(&ShieldRequest::get(
            "https://csp.example/",
            None,
            RequestType::Document,
        ));
        assert_eq!(csp.action, VerdictAction::Allow);
        assert_eq!(csp.csp, vec!["default-src 'self'".to_string()]);

        let inj = shield.page_injection("https://trusted.test/");
        assert!(inj.trusted);
        assert!(inj.css.is_empty());
    }

    #[test]
    fn page_injection_has_css_and_js() {
        let cfg = demo_config();
        let lists = demo_lists();
        let shield = Shield::from_config(&cfg, &lists);
        let inj = shield.page_injection("https://example.com/story");
        assert!(!inj.trusted);
        assert!(inj.css.contains(".ad-box"));
        assert!(!inj.js.is_empty()); // hardening JS de privacidad
        assert!(inj.counts.hide >= 1);

        let stats = shield.stats();
        assert_eq!(stats.pages_total, 1);
    }

    #[test]
    fn internal_list_can_be_added() {
        let cfg = demo_config();
        let shield = Shield::from_config_with_internal(&cfg, &[]);
        let ids: Vec<String> = shield.adblock().list_ids();
        assert!(ids.iter().any(|id| id == INTERNAL_ID));
    }

    #[test]
    fn site_helpers() {
        assert_eq!(
            normalize_site("https://Sub.Example.com:8443/path?q=1"),
            "sub.example.com"
        );
        assert_eq!(normalize_site("*.example.com"), "example.com");
        assert!(host_matches("a.b.example.com", "example.com"));
        assert!(!host_matches("notexample.com", "example.com"));
        assert!(!host_matches("example.com.evil.org", "example.com"));
    }
}
