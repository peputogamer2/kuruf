// SPDX-License-Identifier: GPL-3.0-or-later
//! # kuruf-adblock
//!
//! Motor de bloqueo de Kürüf compatible con la sintaxis y la semántica de
//! uBlock Origin: filtros de red indexados por 4-gramas, filtros cosméticos
//! (ocultación CSS, selectores procedurales con runtime JS propio, scriptlets
//! vía [`kuruf_resources`], filtros HTML), excepciones y matriz dinámica.
//!
//! ## Inmutabilidad y concurrencia
//!
//! [`FilterEngine`] es `Send + Sync`: las listas, índices y la cosmética son
//! inmutables tras construirlos (`add_filter_list` / `remove_filter_list` /
//! `finalize` reconstruyen los índices y dejan el motor consultable al
//! instante). La única parte con interior mutable es la matriz dinámica,
//! protegida con `RwLock`, de modo que `check_network(&self, ...)`,
//! `set_dynamic_rule(&self, ...)` y el resto de consultas pueden usarse desde
//! varios hilos a la vez.
//!
//! ## Ejemplo
//!
//! ```
//! use kuruf_adblock::{FilterEngine, Request, RequestType};
//!
//! let mut engine = FilterEngine::new();
//! engine.add_filter_list(
//!     "test",
//!     "||ads.example.com^$third-party\n@@||example.com/ok.js$script\nexample.com##.ad",
//! );
//! let blocked = engine.check_network(&Request::new(
//!     "https://ads.example.com/banner.js",
//!     Some("https://site.org/"),
//!     RequestType::Script,
//! ));
//! assert!(blocked.blocked);
//! let cosmetic = engine.cosmetic_for("https://example.com/");
//! assert_eq!(cosmetic.hide_selectors, vec![".ad".to_string()]);
//! ```

#![forbid(unsafe_code)]

mod cosmetic;
mod dynamic;
mod network;
mod parser;
mod pattern;
mod removeparam;
mod util;

pub use dynamic::{DynamicAction, DynamicMatrix, DynamicRule, DynamicType};
pub use removeparam::{apply_remove_params, regex_is_valid};

use cosmetic::{
    parse_cosmetic_line, CosmeticExceptionRule, CosmeticIndex, CosmeticKind, CosmeticParse,
    CosmeticRule,
};
use network::{check_network_impl, page_special_matches, TokenIndex};
use parser::{parse_network_filter, NetReject, NetworkFilter};
use std::collections::HashSet;
use std::sync::{Arc, RwLock};

/// Tipo de petición de red.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RequestType {
    /// Documento principal.
    Document,
    /// Subdocumento / frame.
    Subdocument,
    /// Hoja de estilo.
    Stylesheet,
    /// Script.
    Script,
    /// Imagen.
    Image,
    /// Fuente.
    Font,
    /// Audio o vídeo.
    Media,
    /// XHR / fetch.
    Xhr,
    /// WebSocket.
    Websocket,
    /// Ping / beacon.
    Ping,
    /// Cualquier otro tipo (object, ...).
    Other,
}

impl RequestType {
    /// Mapea un nombre (sin distinguir mayúsculas) al tipo de petición.
    ///
    /// Acepta `document`, `subdocument`/`frame`, `stylesheet`/`css`, `script`,
    /// `image`, `font`, `media`, `xhr`/`xmlhttprequest`, `websocket`,
    /// `ping`/`beacon`, `other`; lo desconocido se mapea a `Other`.
    pub fn from_name(name: &str) -> RequestType {
        match name.trim().to_ascii_lowercase().as_str() {
            "document" => RequestType::Document,
            "subdocument" | "frame" => RequestType::Subdocument,
            "stylesheet" | "css" => RequestType::Stylesheet,
            "script" => RequestType::Script,
            "image" => RequestType::Image,
            "font" => RequestType::Font,
            "media" => RequestType::Media,
            "xhr" | "xmlhttprequest" => RequestType::Xhr,
            "websocket" => RequestType::Websocket,
            "ping" | "beacon" => RequestType::Ping,
            "other" => RequestType::Other,
            _ => RequestType::Other,
        }
    }

    /// Deduce el tipo de petición a partir de un `Content-Type`.
    ///
    /// `html` → `Document`; `css` → `Stylesheet`; `javascript`/`ecmascript` →
    /// `Script`; `image/*` → `Image`; `font/*` → `Font`; `audio/*`/`video/*` →
    /// `Media`; `json`/`xml`/`text/plain` → `Xhr`; el resto → `Other`.
    pub fn from_mime(mime: &str) -> RequestType {
        let lower = mime.trim().to_ascii_lowercase();
        let base = lower.split(';').next().unwrap_or("").trim();
        if base.contains("html") {
            return RequestType::Document;
        }
        if base.contains("css") {
            return RequestType::Stylesheet;
        }
        if base.contains("javascript") || base.contains("ecmascript") || base == "text/js" {
            return RequestType::Script;
        }
        if base.starts_with("image/") {
            return RequestType::Image;
        }
        if base.starts_with("font/")
            || base == "application/font-woff"
            || base == "application/x-font"
        {
            return RequestType::Font;
        }
        if base.starts_with("audio/") || base.starts_with("video/") {
            return RequestType::Media;
        }
        if base.contains("json") || base.contains("xml") || base == "text/plain" {
            return RequestType::Xhr;
        }
        RequestType::Other
    }

    /// Nombre canónico en minúsculas (`document`, `subdocument`, ...).
    pub fn as_str(&self) -> &'static str {
        match self {
            RequestType::Document => "document",
            RequestType::Subdocument => "subdocument",
            RequestType::Stylesheet => "stylesheet",
            RequestType::Script => "script",
            RequestType::Image => "image",
            RequestType::Font => "font",
            RequestType::Media => "media",
            RequestType::Xhr => "xhr",
            RequestType::Websocket => "websocket",
            RequestType::Ping => "ping",
            RequestType::Other => "other",
        }
    }
}

/// Petición de red a evaluar por [`FilterEngine::check_network`].
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// URL de la petición.
    pub url: &'a str,
    /// URL de la página/origen que inicia la petición.
    pub document_url: Option<&'a str>,
    /// Tipo de recurso solicitado.
    pub request_type: RequestType,
    /// Método HTTP (`"GET"` por defecto).
    pub method: &'a str,
}

impl<'a> Request<'a> {
    /// Crea una petición con método `"GET"`.
    pub fn new(url: &'a str, document_url: Option<&'a str>, request_type: RequestType) -> Self {
        Request {
            url,
            document_url,
            request_type,
            method: "GET",
        }
    }
}

/// Tipo de coincidencia que se documenta en [`MatchedFilter::kind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MatchKind {
    /// Bloqueo normal.
    Block,
    /// Excepción / permiso (incluye excepciones de `$csp`, `$removeparam` y flags).
    Allow,
    /// Bloqueo con redirección (`$redirect`) o `$redirect-rule` aplicado.
    Redirect,
    /// Filtro `$csp=...` aplicado.
    Csp,
    /// Filtro `$removeparam` aplicado.
    RemoveParam,
    /// Regla dinámica `block` aplicada.
    DynamicBlock,
    /// Regla dinámica `allow` aplicada.
    DynamicAllow,
}

/// Filtro o regla que coincidió con una petición.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MatchedFilter {
    /// Id de la lista de origen (o `"dynamic"` para reglas de la matriz).
    pub list_id: String,
    /// Texto original del filtro (o `from to type action` para dinámicos).
    pub text: String,
    /// Tipo de coincidencia.
    pub kind: MatchKind,
}

/// Regla `$removeparam` (positiva o excepción).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RemoveParam {
    /// `None` = todos los parámetros; `Some("utm_source")` o `Some("^utm_")` si es regex.
    pub pattern: Option<String>,
    /// `true` si `pattern` es una expresión regular (sin las barras).
    pub is_regex: bool,
    /// `true` para `@@...$removeparam` (excepción).
    pub except: bool,
    /// Valor tal como se escribió en el filtro (`""` para `removeparam` sin
    /// valor, `utm_source` o `/^utm_/` con barras para regex).
    pub raw: String,
}

/// Resultado de evaluar una petición de red.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NetworkDecision {
    /// La petición queda bloqueada.
    pub blocked: bool,
    /// Token del recurso de redirección (`$redirect`, `$redirect-rule`, `$empty`).
    pub redirect: Option<String>,
    /// Valores CSP a aplicar a la respuesta del documento.
    pub csp: Vec<String>,
    /// Reglas `$removeparam` aplicables (positivas y excepciones).
    pub remove_params: Vec<RemoveParam>,
    /// Filtros y reglas relevantes (bloqueos, excepciones, CSP, removeparam, dinámicos).
    pub matched: Vec<MatchedFilter>,
    /// Alguna excepción o regla dinámica `allow` permitió la petición.
    pub allowed: bool,
    /// `@@...$document` aplicable: sitio de confianza.
    pub trusted_site: bool,
    /// `@@...$generichide` aplicable a la página.
    pub generichide: bool,
    /// `@@...$specifichide` aplicable a la página.
    pub specifichide: bool,
    /// `@@...$elemhide` aplicable a la página.
    pub elemhide: bool,
}

/// Llamada a scriptlet `+js(...)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScriptletCall {
    /// Nombre tal como se escribió, sin `.js` final si venía con él.
    pub name: String,
    /// Argumentos ya desempaquetados/desescapados y recortados.
    pub args: Vec<String>,
    /// Contenido completo dentro de `+js(...)`.
    pub raw: String,
}

/// Filtro HTML (`##^selector`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HtmlFilter {
    /// Selector HTML (texto tras `^`).
    pub selector: String,
    /// Línea original del filtro.
    pub raw: String,
    /// `true` si la regla tenía dominios positivos.
    pub specific: bool,
}

/// Contadores de la cosmética aplicada a una página.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CosmeticCounts {
    /// Selectores CSS planos en `hide_selectors`.
    pub hide: usize,
    /// Selectores procedurales en `procedural_selectors`.
    pub procedural: usize,
    /// Scriptlets resueltos en `scriptlets`.
    pub scriptlets: usize,
    /// Filtros HTML en `html_filters`.
    pub html: usize,
    /// Reglas activas eliminadas por excepciones `#@#`.
    pub exceptions_applied: usize,
}

/// Resultado cosmético para una página.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CosmeticResult {
    /// Selectores CSS planos a ocultar (sin duplicados y sin llaves).
    pub hide_selectors: Vec<String>,
    /// CSS listo: `sel, sel2 { display: none !important; }` (vacío si no hay).
    pub css: String,
    /// Selectores con operadores procedurales.
    pub procedural_selectors: Vec<String>,
    /// Runtime procedural (si hay procedurales) + scriptlets resueltos.
    pub js: String,
    /// Scriptlets con implementación en `kuruf-resources`.
    pub scriptlets: Vec<ScriptletCall>,
    /// Scriptlets desconocidos (sin JS).
    pub unknown_scriptlets: Vec<ScriptletCall>,
    /// Filtros HTML activos.
    pub html_filters: Vec<HtmlFilter>,
    /// Desactivado por `@@...$elemhide`.
    pub elemhide: bool,
    /// Desactivado por `@@...$generichide`.
    pub generichide: bool,
    /// Desactivado por `@@...$specifichide`.
    pub specifichide: bool,
    /// Contadores.
    pub counts: CosmeticCounts,
}

/// Estadísticas de una lista cargada.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ListStats {
    /// Id de la lista.
    pub list_id: String,
    /// Número de líneas del texto (`str::lines`).
    pub lines: usize,
    /// Filtros de red válidos no-excepción.
    pub network: usize,
    /// Filtros de red válidos `@@` (incluye `$document`, `$csp`, `$removeparam`, flags...).
    pub exceptions: usize,
    /// Reglas cosméticas de ocultación (planas y procedurales `#?#`).
    pub cosmetic: usize,
    /// Reglas de excepción cosmética `#@#`.
    pub cosmetic_exceptions: usize,
    /// Reglas `##+js(...)`.
    pub scriptlets: usize,
    /// Reglas `##^...`.
    pub html_filters: usize,
    /// Filtros malformados (patrón/selector vacío, `+js` inválido, `$domain=` vacío, ...).
    pub badfilters: usize,
    /// Líneas con opciones o sintaxis no soportadas (`$cookie`, `#$#`, ...).
    pub unsupported: usize,
    /// Errores de compilación (regex inválida en patrón o en `$removeparam`).
    pub errors: usize,
}

/// Estadísticas globales del motor.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EngineStats {
    /// Estadísticas por lista, en orden de carga.
    pub lists: Vec<ListStats>,
    /// Filtros de red activos (tras aplicar `$badfilter`), incluidas excepciones.
    pub network_filters: usize,
    /// Reglas cosméticas de ocultación activas (planas y procedurales).
    pub cosmetic_filters: usize,
    /// Reglas `+js(...)` activas.
    pub scriptlet_filters: usize,
    /// Reglas HTML activas.
    pub html_filters: usize,
    /// Celdas de la matriz dinámica.
    pub dynamic_rules: usize,
}

/// Lista ya parseada (se conserva para reconstruir índices al añadir/quitar listas).
struct ParsedList {
    stats: ListStats,
    network: Vec<Arc<NetworkFilter>>,
    cosmetic_rules: Vec<Arc<CosmeticRule>>,
    cosmetic_exceptions: Vec<Arc<CosmeticExceptionRule>>,
}

/// Busca el primer marcador cosmético de la línea (`#@#`, `##`, `#?#`, `#$#`, `#%#`).
fn find_cosmetic_marker(line: &str) -> Option<(usize, &'static str)> {
    const MARKERS: [&str; 6] = ["#@?#", "#@#", "##", "#?#", "#$#", "#%#"];
    let mut best: Option<(usize, &'static str)> = None;
    for marker in MARKERS {
        if let Some(idx) = line.find(marker) {
            if best.map_or(true, |(bi, _)| idx < bi) {
                best = Some((idx, marker));
            }
        }
    }
    best
}

fn parse_list(list_id: &str, text: &str) -> ParsedList {
    let mut stats = ListStats {
        list_id: list_id.to_string(),
        lines: text.lines().count(),
        ..ListStats::default()
    };
    let mut network: Vec<Arc<NetworkFilter>> = Vec::new();
    let mut cosmetic_rules: Vec<Arc<CosmeticRule>> = Vec::new();
    let mut cosmetic_exceptions: Vec<Arc<CosmeticExceptionRule>> = Vec::new();

    for (idx, raw) in text.lines().enumerate() {
        let line = raw.strip_suffix('\r').unwrap_or(raw).trim();
        if line.is_empty() || line.starts_with('!') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            // Cabeceras tipo [Adblock Plus 2.0].
            continue;
        }
        let order = idx as u32;
        if let Some((marker_idx, marker)) = find_cosmetic_marker(line) {
            // "# algo" es un comentario; los marcadores cosméticos en posición 0
            // (##.ad, #@#.ad, ...) sí son filtros.
            if line.starts_with('#') && marker_idx > 0 {
                continue;
            }
            match parse_cosmetic_line(line, list_id, order, marker_idx, marker) {
                CosmeticParse::Rule(rule) => {
                    match &rule.kind {
                        CosmeticKind::Hide(_) | CosmeticKind::Procedural(_) => stats.cosmetic += 1,
                        CosmeticKind::Scriptlet(_) => stats.scriptlets += 1,
                        CosmeticKind::Html(_) => stats.html_filters += 1,
                    }
                    cosmetic_rules.push(Arc::new(rule));
                }
                CosmeticParse::Exception(ex) => {
                    stats.cosmetic_exceptions += 1;
                    cosmetic_exceptions.push(Arc::new(ex));
                }
                CosmeticParse::Unsupported => stats.unsupported += 1,
                CosmeticParse::BadFilter => stats.badfilters += 1,
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        match parse_network_filter(line, list_id, order) {
            Ok(filter) => {
                if filter.exception {
                    stats.exceptions += 1;
                } else {
                    stats.network += 1;
                }
                network.push(Arc::new(filter));
            }
            Err(NetReject::Unsupported) => stats.unsupported += 1,
            Err(NetReject::BadFilter) => stats.badfilters += 1,
            Err(NetReject::Error) => stats.errors += 1,
        }
    }

    ParsedList {
        stats,
        network,
        cosmetic_rules,
        cosmetic_exceptions,
    }
}

/// Motor de filtrado de Kürüf. Ver la documentación del crate.
pub struct FilterEngine {
    lists: Vec<ParsedList>,
    main_index: TokenIndex,
    special_index: TokenIndex,
    cosmetic_index: CosmeticIndex,
    network_count: usize,
    cosmetic_count: usize,
    scriptlet_count: usize,
    html_count: usize,
    dynamic: RwLock<DynamicMatrix>,
}

impl Default for FilterEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl FilterEngine {
    /// Crea un motor vacío.
    pub fn new() -> Self {
        FilterEngine {
            lists: Vec::new(),
            main_index: TokenIndex::default(),
            special_index: TokenIndex::default(),
            cosmetic_index: CosmeticIndex::default(),
            network_count: 0,
            cosmetic_count: 0,
            scriptlet_count: 0,
            html_count: 0,
            dynamic: RwLock::new(DynamicMatrix::new()),
        }
    }

    /// Reconstruye todos los índices a partir de las listas cargadas.
    fn rebuild(&mut self) {
        let mut disabled: HashSet<&str> = HashSet::new();
        for list in &self.lists {
            for f in &list.network {
                if f.badfilter {
                    disabled.insert(f.badfilter_key.as_str());
                }
            }
        }
        let mut active_main: Vec<Arc<NetworkFilter>> = Vec::new();
        let mut active_special: Vec<Arc<NetworkFilter>> = Vec::new();
        let mut network_count = 0usize;
        for list in &self.lists {
            for f in &list.network {
                if f.badfilter || disabled.contains(f.badfilter_key.as_str()) {
                    continue;
                }
                network_count += 1;
                if f.page_special {
                    active_special.push(f.clone());
                }
                if !f.page_special || f.csp.is_some() || f.removeparam.is_some() {
                    active_main.push(f.clone());
                }
            }
        }
        self.main_index = TokenIndex::build(active_main);
        self.special_index = TokenIndex::build(active_special);

        let mut cosmetic_count = 0usize;
        let mut scriptlet_count = 0usize;
        let mut html_count = 0usize;
        let mut cosmetic_rules: Vec<Arc<CosmeticRule>> = Vec::new();
        let mut cosmetic_exceptions: Vec<Arc<CosmeticExceptionRule>> = Vec::new();
        for list in &self.lists {
            for rule in &list.cosmetic_rules {
                match &rule.kind {
                    CosmeticKind::Hide(_) | CosmeticKind::Procedural(_) => cosmetic_count += 1,
                    CosmeticKind::Scriptlet(_) => scriptlet_count += 1,
                    CosmeticKind::Html(_) => html_count += 1,
                }
                cosmetic_rules.push(rule.clone());
            }
            for ex in &list.cosmetic_exceptions {
                cosmetic_exceptions.push(ex.clone());
            }
        }
        self.cosmetic_index = CosmeticIndex::build(cosmetic_rules, cosmetic_exceptions);
        self.network_count = network_count;
        self.cosmetic_count = cosmetic_count;
        self.scriptlet_count = scriptlet_count;
        self.html_count = html_count;
    }

    /// Añade (o reemplaza, si ya existía el mismo id) una lista de filtros.
    /// Los índices se reconstruyen al momento, por lo que el motor queda listo
    /// para consultar sin llamar a [`FilterEngine::finalize`].
    pub fn add_filter_list(&mut self, list_id: &str, text: &str) -> ListStats {
        let parsed = parse_list(list_id, text);
        let stats = parsed.stats.clone();
        if let Some(pos) = self.lists.iter().position(|l| l.stats.list_id == list_id) {
            self.lists[pos] = parsed;
        } else {
            self.lists.push(parsed);
        }
        self.rebuild();
        stats
    }

    /// Elimina la lista con `list_id`. Devuelve `true` si existía.
    pub fn remove_filter_list(&mut self, list_id: &str) -> bool {
        if let Some(pos) = self.lists.iter().position(|l| l.stats.list_id == list_id) {
            self.lists.remove(pos);
            self.rebuild();
            true
        } else {
            false
        }
    }

    /// Ids de las listas cargadas, en orden de carga.
    pub fn list_ids(&self) -> Vec<String> {
        self.lists.iter().map(|l| l.stats.list_id.clone()).collect()
    }

    /// Reconstruye índices (idempotente). No es necesario llamarlo tras
    /// `add_filter_list` / `remove_filter_list`.
    pub fn finalize(&mut self) {
        self.rebuild();
    }

    /// Evalúa una petición de red.
    pub fn check_network(&self, req: &Request<'_>) -> NetworkDecision {
        let dynamic = match self.dynamic.read() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        check_network_impl(&self.main_index, &self.special_index, &dynamic, req)
    }

    /// Calcula la cosmética y los scriptlets aplicables a `document_url`.
    ///
    /// Si la URL no es válida para `url::Url` devuelve un resultado vacío.
    /// Las excepciones de página (`$document`, `$elemhide`, `$generichide`,
    /// `$specifichide`) se evalúan como una petición `Document` con
    /// `url = document_url` (y `document_url = Some(document_url)` para que
    /// `$domain=` funcione).
    pub fn cosmetic_for(&self, document_url: &str) -> CosmeticResult {
        let parsed = match url::Url::parse(document_url) {
            Ok(u) => u,
            Err(_) => return CosmeticResult::default(),
        };
        let host = parsed
            .host_str()
            .map(util::normalize_host)
            .unwrap_or_default();
        let (flags, _) = page_special_matches(&self.special_index, document_url);
        self.cosmetic_index.evaluate(
            &host,
            flags.trusted,
            flags.elemhide,
            flags.generichide,
            flags.specifichide,
        )
    }

    /// Estadísticas del motor.
    pub fn stats(&self) -> EngineStats {
        let dynamic_rules = match self.dynamic.read() {
            Ok(g) => g.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        };
        EngineStats {
            lists: self.lists.iter().map(|l| l.stats.clone()).collect(),
            network_filters: self.network_count,
            cosmetic_filters: self.cosmetic_count,
            scriptlet_filters: self.scriptlet_count,
            html_filters: self.html_count,
            dynamic_rules,
        }
    }

    /// Fija una regla dinámica en su celda `(from, to, kind)` y devuelve la
    /// acción previa de esa celda.
    pub fn set_dynamic_rule(&self, rule: DynamicRule) -> Option<DynamicAction> {
        match self.dynamic.write() {
            Ok(mut g) => g.set(rule),
            Err(poisoned) => poisoned.into_inner().set(rule),
        }
    }

    /// Elimina la celda `(from, to, kind)` y devuelve su acción previa.
    pub fn remove_dynamic_rule(&self, rule: &DynamicRule) -> Option<DynamicAction> {
        match self.dynamic.write() {
            Ok(mut g) => g.remove(rule),
            Err(poisoned) => poisoned.into_inner().remove(rule),
        }
    }

    /// Reglas dinámicas actuales.
    pub fn dynamic_rules(&self) -> Vec<DynamicRule> {
        match self.dynamic.read() {
            Ok(g) => g.rules(),
            Err(poisoned) => poisoned.into_inner().rules(),
        }
    }

    /// Copia de la matriz dinámica actual.
    pub fn dynamic_matrix(&self) -> DynamicMatrix {
        match self.dynamic.read() {
            Ok(g) => g.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Reemplaza TODAS las reglas dinámicas por las de `text` (formato "My
    /// rules"). Devuelve un resultado por línea con contenido (no vacía ni
    /// comentario); las líneas inválidas no se insertan.
    pub fn set_dynamic_rules_text(&self, text: &str) -> Vec<Result<DynamicRule, String>> {
        let mut fresh = DynamicMatrix::new();
        let results = fresh.parse_rules(text);
        match self.dynamic.write() {
            Ok(mut g) => *g = fresh,
            Err(poisoned) => *poisoned.into_inner() = fresh,
        }
        results
    }
}
