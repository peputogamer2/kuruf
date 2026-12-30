// SPDX-License-Identifier: GPL-3.0-or-later
//! Modelo de pestañas y del contenido de cada una.
//!
//! # Integración con el fork de Chromium (fase 2)
//!
//! En modo standalone cada pestaña con URL muestra [`TabContent::Preview`]: una
//! tarjeta con los datos reales de [`kuruf_engine::Shield::page_injection`], sin
//! descargar ni renderizar contenido remoto. En el fork, el motor real alojará el
//! `WebContents` de Chromium en la zona central (la misma que ocupa
//! [`KurufApp::render`](crate::KurufApp::render)): basta con añadir aquí una variante
//! `TabContent::WebContents(…handle…)` junto a `NewTab` y `Preview`, mantener los
//! mismos `back`/`forward` en [`Tab`] y dejar que la capa de UI del fork sustituya el
//! render de la vista previa por la superficie nativa de Chromium. El resto de la
//! interfaz (pestañas, omnibox, panel del escudo, ajustes, historial) no cambia.

use kuruf_engine::{PageInjection, RequestType, VerdictAction};

use crate::omnibox::host_of;

/// Título de una pestaña recién creada.
pub const NEW_TAB_TITLE: &str = "Nueva pestaña";

/// Posición en el historial de una pestaña (para atrás/adelante).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    /// URL de la página; `None` representa la página de nueva pestaña.
    pub url: Option<String>,
    /// Título que tenía la pestaña en esa posición.
    pub title: String,
    /// Texto que mostraba la omnibox en esa posición.
    pub input: String,
}

impl Location {
    /// Posición de la página de nueva pestaña.
    pub fn new_tab() -> Self {
        Self {
            url: None,
            title: NEW_TAB_TITLE.to_string(),
            input: String::new(),
        }
    }
}

/// Resumen ligero (y `Copy`) del plan de inyección del escudo para una página.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InjectionSummary {
    /// La página está exceptuada de filtrado (sitio de confianza o `@@…$document`).
    pub trusted: bool,
    /// Selectores CSS planos a ocultar.
    pub hide: usize,
    /// Selectores procedurales.
    pub procedural: usize,
    /// Scriptlets resueltos.
    pub scriptlets: usize,
    /// Filtros HTML (`##^…`).
    pub html: usize,
    /// Excepciones cosméticas aplicadas.
    pub exceptions: usize,
    /// Bytes de CSS que se inyectarían.
    pub css_bytes: usize,
    /// Bytes de JS que se inyectarían (hardening + procedurales + scriptlets).
    pub js_bytes: usize,
}

impl From<&PageInjection> for InjectionSummary {
    fn from(inj: &PageInjection) -> Self {
        Self {
            trusted: inj.trusted,
            hide: inj.counts.hide,
            procedural: inj.counts.procedural,
            scriptlets: inj.counts.scriptlets,
            html: inj.counts.html.max(inj.html_filters.len()),
            exceptions: inj.counts.exceptions_applied,
            css_bytes: inj.css.len(),
            js_bytes: inj.js.len(),
        }
    }
}

/// Resultado de evaluar una URL de rastreador con «Probar bloqueo».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockTestResult {
    /// Nombre legible del rastreador.
    pub label: String,
    /// URL evaluada.
    pub url: String,
    /// Acción dictaminada por el escudo.
    pub action: VerdictAction,
    /// Filtro o regla que causó el bloqueo, si lo hubo.
    pub blocked_by: Option<String>,
    /// Token de recurso si la acción fue `Redirect`.
    pub redirect: Option<String>,
    /// Primer filtro/regla coincidente (informativo).
    pub filter: Option<String>,
}

impl BlockTestResult {
    /// `true` si la petición se permite.
    pub fn allowed(&self) -> bool {
        self.action == VerdictAction::Allow
    }
}

/// Tres rastreadores conocidos que cubre la lista interna de Kürüf.
///
/// `(etiqueta, url, tipo)` — todos son `Script` de terceros.
pub const TRACKER_TESTS: &[(&str, &str, RequestType)] = &[
    (
        "Google Analytics",
        "https://www.google-analytics.com/analytics.js",
        RequestType::Script,
    ),
    (
        "DoubleClick",
        "https://doubleclick.net/ads.js",
        RequestType::Script,
    ),
    (
        "Google Tag Manager",
        "https://www.googletagmanager.com/gtm.js",
        RequestType::Script,
    ),
];

/// Datos de la vista previa de una página (modo standalone).
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewState {
    /// URL de la página.
    pub url: String,
    /// Host de la URL (si se pudo analizar).
    pub host: Option<String>,
    /// Título de la pestaña.
    pub title: String,
    /// Plan de inyección completo devuelto por el escudo.
    pub injection: PageInjection,
    /// Resumen ligero del plan.
    pub summary: InjectionSummary,
    /// Resultado de la última pulsación de «Probar bloqueo».
    pub block_tests: Option<Vec<BlockTestResult>>,
}

/// Contenido de una pestaña.
#[derive(Clone, Debug)]
pub enum TabContent {
    /// Página de nueva pestaña con la marca Kürüf.
    NewTab,
    /// Vista previa standalone (sin red) con el plan de inyección del escudo.
    Preview(PreviewState),
    // Fase 2 (fork): `WebContents(/* handle de Chromium */)`.
}

/// Estado de una pestaña del navegador.
#[derive(Clone, Debug)]
pub struct Tab {
    /// Identificador estable y creciente.
    pub id: u64,
    /// Título visible en la tira de pestañas.
    pub title: String,
    /// URL actual; `None` en la página de nueva pestaña.
    pub url: Option<String>,
    /// Texto del campo omnibox de esta pestaña.
    pub input: String,
    /// Contenido que se dibuja en la zona central.
    pub content: TabContent,
    /// Pila de posiciones anteriores (la última es la más reciente).
    pub back: Vec<Location>,
    /// Pila de posiciones siguientes.
    pub forward: Vec<Location>,
}

impl Tab {
    /// Crea una pestaña nueva en blanco con el identificador indicado.
    pub fn new(id: u64) -> Self {
        Self {
            id,
            title: NEW_TAB_TITLE.to_string(),
            url: None,
            input: String::new(),
            content: TabContent::NewTab,
            back: Vec::new(),
            forward: Vec::new(),
        }
    }

    /// `true` si la pestaña está en la página de nueva pestaña.
    pub fn is_new_tab(&self) -> bool {
        matches!(self.content, TabContent::NewTab)
    }

    /// Host de la URL actual, si lo hay.
    pub fn host(&self) -> Option<&str> {
        match &self.content {
            TabContent::Preview(preview) => preview.host.as_deref(),
            TabContent::NewTab => None,
        }
    }

    /// Vista previa actual, si la pestaña no es de nueva pestaña.
    pub fn preview(&self) -> Option<&PreviewState> {
        match &self.content {
            TabContent::Preview(preview) => Some(preview),
            TabContent::NewTab => None,
        }
    }

    /// Posición actual de la pestaña (para apilarla en atrás/adelante).
    pub fn location(&self) -> Location {
        Location {
            url: self.url.clone(),
            title: self.title.clone(),
            input: self.input.clone(),
        }
    }

    /// `true` si se puede retroceder.
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// `true` si se puede avanzar.
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }
}

/// Construye una [`PreviewState`] consultando el escudo real (sin red).
pub fn build_preview(shield: &kuruf_engine::Shield, url: &str, title: &str) -> PreviewState {
    let injection = shield.page_injection(url);
    let summary = InjectionSummary::from(&injection);
    PreviewState {
        url: url.to_string(),
        host: host_of(url),
        title: title.to_string(),
        injection,
        summary,
        block_tests: None,
    }
}

/// Resumen del estado del escudo para la página de nueva pestaña, la barra de estado
/// y el panel del escudo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShieldOverview {
    /// Filtrado de red/cosmética activo.
    pub filters_enabled: bool,
    /// Listas cargadas en el motor.
    pub lists_loaded: usize,
    /// Filtros de red cargados.
    pub network_filters: usize,
    /// Filtros cosméticos (selectores) cargados.
    pub cosmetic_filters: usize,
    /// Filtros de scriptlets cargados.
    pub scriptlet_filters: usize,
    /// Filtros HTML cargados.
    pub html_filters: usize,
    /// Reglas de la matriz dinámica activas.
    pub dynamic_rules: usize,
}

/// Lee las estadísticas del motor del escudo y las resume.
pub fn shield_overview(shield: &kuruf_engine::Shield) -> ShieldOverview {
    let stats = shield.engine_stats();
    ShieldOverview {
        filters_enabled: shield.filters_enabled(),
        lists_loaded: stats.lists.len(),
        network_filters: stats.network_filters,
        cosmetic_filters: stats.cosmetic_filters,
        scriptlet_filters: stats.scriptlet_filters,
        html_filters: stats.html_filters,
        dynamic_rules: stats.dynamic_rules,
    }
}
