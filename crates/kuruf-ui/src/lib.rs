// SPDX-License-Identifier: GPL-3.0-or-later
//! # kuruf-ui — la interfaz de Kürüf
//!
//! Interfaz de navegador escrita en Rust con `egui`/`eframe`, con un diseño moderno
//! al estilo Brave pero con identidad propia Kürüf (nada de cripto, tokens, VPN ni
//! promociones): paleta noche `#0b121a` / pizarra `#111c28` / superficie `#16273a`,
//! acento celeste viento `#5cc8ff` y texto `#e6f1f7`.
//!
//! Incluye: tira de pestañas compacta con favicon local (sin red) y cierre al hover;
//! barra de herramientas con omnibox en forma de píldora, halo de foco celeste y
//! badge del escudo dentro de la píldora (contador real de bloqueos, clicable);
//! página de nueva pestaña con aurora procedural, buscador central, accesos locales,
//! tarjeta de estadísticas reales del escudo (bloqueos + estimaciones honestas de
//! ancho de banda y tiempo, etiquetadas como «estimado») y tarjeta «Acerca de Kürüf»;
//! vista previa con los datos reales de [`Shield::page_injection`]; panel del escudo
//! (sitio de confianza, contadores en tarjetas, listas, reglas dinámicas editables y
//! estadísticas); ajustes completos con navegación lateral (Privacidad, Filtros,
//! Listas, Proxy, General, Acerca de); historial local persistente; marcadores
//! estáticos locales; y temas `kuruf-dark` / `kuruf-light` con animaciones suaves.
//!
//! ## Privacidad por diseño
//!
//! - [`KurufApp::new`] y [`KurufApp::from_config`] **no acceden a la red**: solo leen
//!   la configuración y las listas ya cacheadas en `config.lists_dir()`.
//! - [`KurufApp::ui`] tampoco accede a la red: no hay favicons remotos, fuentes
//!   descargadas ni telemetría.
//! - La única operación de red posible es la que el usuario dispara explícitamente al
//!   pulsar «Actualizar listas ahora» en Ajustes → Listas, que descarga en un hilo
//!   aparte con [`kuruf_lists::update_lists`].
//!
//! ## Uso sin ventana (tests y host del fork)
//!
//! ```
//! use kuruf_ui::{egui, Config, KurufApp};
//! use std::path::PathBuf;
//!
//! let dir = std::env::temp_dir().join(format!("kuruf-ui-doc-{}", std::process::id()));
//! let mut config = Config::default();
//! config.storage.data_dir = Some(dir.to_string_lossy().into_owned());
//! let mut app = KurufApp::from_config(config, dir.join("config.toml")).unwrap();
//! app.navigate_active("example.com");
//! let ctx = egui::Context::default();
//! let input = egui::RawInput {
//!     screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0))),
//!     ..Default::default()
//! };
//! // En egui 0.38 `Context::run` se sustituyó por `run_pass` / `run_ui`; `app.ui(&ctx)`
//! // obtiene la raíz con `ctx.root_ui`, así que se llama desde `run_pass`.
//! let mut output = ctx.run_pass(input, |ctx| app.ui(ctx));
//! // Sin backend gráfico hay que descartar el delta de texturas antes de soltarlo.
//! output.textures_delta.clear();
//! assert_eq!(app.active_tab().and_then(|t| t.url.as_deref()), Some("https://example.com/"));
//! let _ = std::fs::remove_dir_all(&dir);
//! ```
//!
//! ## Integración en el fork de Chromium
//!
//! Esta UI es el «chrome» del navegador. La zona central que en modo standalone dibuja
//! [`TabContent::Preview`] alojará en la fase 2 el `WebContents` de Chromium (ver la
//! documentación de [`TabContent`] y de [`KurufApp::render`]); el resto del estado (pestañas,
//! omnibox, escudo, ajustes, historial) ya está separado de la vista.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use kuruf_config::Config;
pub use kuruf_engine::Shield;
use kuruf_engine::{DynamicMatrix, ShieldRequest};
use kuruf_lists::{Catalog, Fetcher, ListStore, UpdateReport};
use tabs::build_preview;

pub use eframe::egui;

mod history;
mod omnibox;
mod settings;
mod tabs;
mod theme;
mod ui;
mod update;
mod widgets;

pub use history::{
    format_age_compact, format_date, format_relative, now_unix, HistoryEntry, HistoryStore,
    MAX_HISTORY_ENTRIES,
};
pub use kuruf_engine::VERSION;
pub use omnibox::{
    host_in_sites, host_matches_site, host_of, is_domain_like, is_http_url, is_https_url,
    normalize_input, normalize_site_entry, search_url, short_url_label, title_for_url,
    truncate_chars, SEARCH_ENGINE_NAME, SEARCH_URL_BASE,
};
pub use settings::{CachedListInfo, Feedback, SettingsSection, SettingsState};
pub use tabs::{
    shield_overview, BlockTestResult, InjectionSummary, Location, PreviewState, ShieldOverview,
    Tab, TabContent, NEW_TAB_TITLE, TRACKER_TESTS,
};
pub use theme::{Palette, THEME_DARK, THEME_LIGHT, THEME_SYSTEM};
pub use update::ListsUpdateState;

/// Nombre visible de la aplicación.
pub const APP_NAME: &str = "Kürüf";
/// Lema de Kürüf («viento» en mapudungun).
pub const TAGLINE: &str = "El viento no deja rastro";
/// Versión de la interfaz (la del workspace).
pub const UI_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Tono de un aviso mostrado en la interfaz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    /// Información neutra.
    Info,
    /// Operación completada con éxito.
    Success,
    /// Aviso (algo se corrigió o solo parte funcionó).
    Warning,
    /// Error.
    Error,
}

/// Aviso efímero que se muestra como banner sobre el contenido.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// Texto del aviso.
    pub text: String,
    /// Tono del aviso.
    pub kind: NoticeKind,
}

impl Notice {
    fn new(kind: NoticeKind, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            kind,
        }
    }
}

/// Estado de protección del sitio de la pestaña activa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteStatus {
    /// Página de nueva pestaña (sin sitio).
    NewTab,
    /// Sitio protegido por el escudo.
    Protected,
    /// Sitio de confianza: el filtrado está desactivado para él.
    Trusted,
    /// Filtrado en pausa (desactivado globalmente).
    Paused,
}

impl SiteStatus {
    /// Etiqueta corta en español.
    pub fn label(self) -> &'static str {
        match self {
            SiteStatus::NewTab => "Nueva pestaña",
            SiteStatus::Protected => "Protegido",
            SiteStatus::Trusted => "De confianza",
            SiteStatus::Paused => "Filtrado en pausa",
        }
    }
}

/// Resultado de aplicar texto de reglas dinámicas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DynamicRulesOutcome {
    /// Número de celdas activas en la matriz tras aplicar el texto.
    pub applied: usize,
    /// Errores de sintaxis por línea (con el número de línea).
    pub errors: Vec<String>,
}

/// Aplicación Kürüf: estado completo de la interfaz, testeable sin ventana.
pub struct KurufApp {
    config: Config,
    config_path: PathBuf,
    catalog: Catalog,
    shield: Arc<Shield>,
    history: HistoryStore,
    tabs: Vec<Tab>,
    active: usize,
    next_tab_id: u64,
    scroll_to_tab: Option<u64>,
    shield_panel_open: bool,
    menu_open: bool,
    menu_button_rect: Option<egui::Rect>,
    focus_omnibox: bool,
    notice: Option<Notice>,
    dynamic_rules_text: String,
    newtab_query: String,
    settings: Option<SettingsState>,
    history_open: bool,
    about_open: bool,
    bookmarks_open: bool,
    lists_update: ListsUpdateState,
}

impl std::fmt::Debug for KurufApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KurufApp")
            .field("config_path", &self.config_path)
            .field("tabs", &self.tabs.len())
            .field("active", &self.active)
            .field("shield_panel_open", &self.shield_panel_open)
            .field("settings_open", &self.settings.is_some())
            .field("history_open", &self.history_open)
            .field("about_open", &self.about_open)
            .finish()
    }
}

impl KurufApp {
    /// Carga la configuración de `config_path` (o [`Config::default_config_path`] si es
    /// `None`), construye el catálogo y el [`Shield`] con las listas ya cacheadas en
    /// `config.lists_dir()` y deja una pestaña «Nueva pestaña» abierta.
    ///
    /// No accede a la red. Devuelve `Err` si el archivo de configuración existe pero
    /// no se puede leer o analizar.
    pub fn new(config_path: Option<PathBuf>) -> Result<Self, String> {
        let path = config_path.unwrap_or_else(Config::default_config_path);
        let config = Config::load(&path).map_err(|err| {
            format!(
                "No se pudo cargar la configuración «{}»: {err}",
                path.display()
            )
        })?;
        Self::from_config(config, path)
    }

    /// Constructor para tests y para el host del fork: recibe la configuración ya
    /// cargada y la ruta donde se guardará.
    ///
    /// Valida y corrige la configuración en memoria (los avisos se muestran como
    /// banner); no escribe en disco salvo que el usuario cambie algo.
    pub fn from_config(mut config: Config, config_path: PathBuf) -> Result<Self, String> {
        if config_path.as_os_str().is_empty() {
            return Err("La ruta del archivo de configuración está vacía.".to_string());
        }
        let warnings = config.validate().err().unwrap_or_default();
        let catalog = build_catalog(&config);
        let shield = Arc::new(build_shield(&config));
        let history = HistoryStore::load(config.data_dir().join("history.json"));
        let dynamic_rules_text = config.filters.dynamic_rules.join("\n");
        let notice = if warnings.is_empty() {
            None
        } else {
            Some(Notice::new(
                NoticeKind::Warning,
                format!(
                    "Se corrigieron valores inválidos de la configuración: {}.",
                    warnings.join(" · ")
                ),
            ))
        };
        Ok(Self {
            config,
            config_path,
            catalog,
            shield,
            history,
            tabs: vec![Tab::new(1)],
            active: 0,
            next_tab_id: 2,
            scroll_to_tab: None,
            shield_panel_open: false,
            menu_open: false,
            menu_button_rect: None,
            focus_omnibox: false,
            notice,
            dynamic_rules_text,
            newtab_query: String::new(),
            settings: None,
            history_open: false,
            about_open: false,
            bookmarks_open: false,
            lists_update: ListsUpdateState::new(),
        })
    }

    // ---------------------------------------------------------------------
    // Accesores
    // ---------------------------------------------------------------------

    /// Configuración activa (solo lectura).
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Ruta del archivo de configuración.
    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    /// Escudo activo, compartido tras `Arc` (para el proxy, el fork o los tests).
    pub fn shield(&self) -> &Arc<Shield> {
        &self.shield
    }

    /// Catálogo de listas (base + suscripciones adicionales de la config activa).
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Pestañas abiertas.
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// Índice de la pestaña activa.
    pub fn active_tab_index(&self) -> usize {
        self.active
    }

    /// Pestaña activa, si la hay (siempre hay al menos una).
    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    /// Entradas del historial, de la más reciente a la más antigua.
    pub fn history(&self) -> &[HistoryEntry] {
        self.history.entries()
    }

    /// Ruta del archivo `history.json`.
    pub fn history_path(&self) -> &Path {
        self.history.path()
    }

    /// `true` si el panel del escudo está abierto.
    pub fn shield_panel_open(&self) -> bool {
        self.shield_panel_open
    }

    /// `true` si la ventana de ajustes está abierta.
    pub fn settings_open(&self) -> bool {
        self.settings.is_some()
    }

    /// Estado de la ventana de ajustes (borrador incluido).
    pub fn settings(&self) -> Option<&SettingsState> {
        self.settings.as_ref()
    }

    /// Estado mutable de la ventana de ajustes (para tests o automatización).
    pub fn settings_mut(&mut self) -> Option<&mut SettingsState> {
        self.settings.as_mut()
    }

    /// `true` si la ventana de historial está abierta.
    pub fn history_open(&self) -> bool {
        self.history_open
    }

    /// `true` si la ventana «Acerca de» está abierta.
    pub fn about_open(&self) -> bool {
        self.about_open
    }

    /// `true` si la ventana de marcadores está abierta.
    pub fn bookmarks_open(&self) -> bool {
        self.bookmarks_open
    }

    /// Texto actual del buscador central de la página de nueva pestaña.
    pub fn newtab_query(&self) -> &str {
        &self.newtab_query
    }

    /// Acceso mutable al buscador central de la página de nueva pestaña (tests).
    pub fn newtab_query_mut(&mut self) -> &mut String {
        &mut self.newtab_query
    }

    /// Aviso visible, si lo hay.
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// Texto actual del editor de reglas dinámicas del panel del escudo.
    pub fn dynamic_rules_text(&self) -> &str {
        &self.dynamic_rules_text
    }

    /// `true` si hay una actualización de listas en segundo plano.
    pub fn is_updating_lists(&self) -> bool {
        self.lists_update.is_updating()
    }

    /// Último informe de actualización de listas recibido.
    pub fn last_update_report(&self) -> Option<&UpdateReport> {
        self.lists_update.report()
    }

    /// `true` si el último informe actualizó listas y aún no se recargó el escudo.
    pub fn lists_reload_offered(&self) -> bool {
        self.lists_update.reload_offered()
    }

    /// Estado de protección del sitio de la pestaña activa.
    pub fn active_site_status(&self) -> SiteStatus {
        match self.active_tab() {
            Some(tab) => self.site_status_for(tab),
            None => SiteStatus::NewTab,
        }
    }

    fn site_status_for(&self, tab: &Tab) -> SiteStatus {
        let Some(url) = tab.url.as_deref() else {
            return SiteStatus::NewTab;
        };
        if !self.shield.filters_enabled() {
            return SiteStatus::Paused;
        }
        let trusted_config = self.shield.is_trusted(url);
        let trusted_filter = tab.preview().map(|p| p.summary.trusted).unwrap_or(false);
        if trusted_config || trusted_filter {
            SiteStatus::Trusted
        } else {
            SiteStatus::Protected
        }
    }

    // ---------------------------------------------------------------------
    // Pestañas
    // ---------------------------------------------------------------------

    /// Abre una pestaña nueva y la activa. Si `url` no es `None`, navega a ella con
    /// las mismas reglas que la omnibox.
    pub fn new_tab(&mut self, url: Option<&str>) {
        let id = self.next_tab_id;
        self.next_tab_id = self.next_tab_id.saturating_add(1);
        self.tabs.push(Tab::new(id));
        self.active = self.tabs.len().saturating_sub(1);
        self.scroll_to_tab = Some(id);
        if let Some(input) = url {
            self.navigate_active(input);
        }
    }

    /// Cierra la pestaña `index`. Si se cierra la última, se crea una nueva
    /// «Nueva pestaña» y se activa. Los índices fuera de rango se ignoran.
    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            let id = self.next_tab_id;
            self.next_tab_id = self.next_tab_id.saturating_add(1);
            self.tabs.push(Tab::new(id));
            self.active = 0;
        } else if index < self.active {
            self.active -= 1;
        } else if index == self.active {
            self.active = self.active.min(self.tabs.len() - 1);
        }
        self.scroll_to_tab = self.tabs.get(self.active).map(|t| t.id);
    }

    /// Activa la pestaña `index` (si existe).
    pub fn set_active_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = index;
            self.scroll_to_tab = self.tabs.get(index).map(|t| t.id);
        }
    }

    /// Navega la pestaña activa según el texto de la omnibox (URL o búsqueda en
    /// DuckDuckGo). Un texto vacío no hace nada.
    pub fn navigate_active(&mut self, input: &str) {
        let Some(url) = normalize_input(input) else {
            return;
        };
        self.navigate_active_to_url(&url);
    }

    /// Navega la pestaña activa a `url` tal cual (sin normalizar ni buscar). Está
    /// pensado para URLs absolutas ya construidas.
    pub fn navigate_active_to_url(&mut self, url: &str) {
        let url = url.trim().to_string();
        if url.is_empty() {
            return;
        }
        let idx = self.active;
        if idx >= self.tabs.len() {
            return;
        }
        let title = title_for_url(&url);
        let preview = build_preview(&self.shield, &url, &title);
        {
            let tab = &mut self.tabs[idx];
            let same_url = tab.url.as_deref() == Some(url.as_str());
            if !same_url {
                tab.back.push(tab.location());
            }
            tab.forward.clear();
            tab.url = Some(url.clone());
            tab.input = url.clone();
            tab.title = title.clone();
            tab.content = TabContent::Preview(preview);
        }
        self.history.record(&url, &title, history::now_unix());
        self.menu_open = false;
    }

    /// Recarga la pestaña activa: vuelve a pedir el plan de inyección al escudo (sin
    /// red). En la página de nueva pestaña no hace nada.
    pub fn reload_active(&mut self) {
        let idx = self.active;
        let Some(tab) = self.tabs.get(idx) else {
            return;
        };
        let Some(url) = tab.url.clone() else {
            return;
        };
        let title = tab.title.clone();
        let preview = build_preview(&self.shield, &url, &title);
        if let Some(tab) = self.tabs.get_mut(idx) {
            tab.content = TabContent::Preview(preview);
        }
    }

    /// Retrocede en el historial de la pestaña activa. Devuelve `true` si cambió.
    pub fn go_back(&mut self) -> bool {
        let idx = self.active;
        let Some(tab) = self.tabs.get_mut(idx) else {
            return false;
        };
        let Some(previous) = tab.back.pop() else {
            return false;
        };
        let current = tab.location();
        tab.forward.push(current);
        self.restore_location(idx, previous);
        self.menu_open = false;
        true
    }

    /// Avanza en el historial de la pestaña activa. Devuelve `true` si cambió.
    pub fn go_forward(&mut self) -> bool {
        let idx = self.active;
        let Some(tab) = self.tabs.get_mut(idx) else {
            return false;
        };
        let Some(next) = tab.forward.pop() else {
            return false;
        };
        let current = tab.location();
        tab.back.push(current);
        self.restore_location(idx, next);
        self.menu_open = false;
        true
    }

    /// Vuelve a la página de nueva pestaña en la pestaña activa (botón Inicio).
    pub fn go_home(&mut self) {
        let idx = self.active;
        let Some(tab) = self.tabs.get_mut(idx) else {
            return;
        };
        if tab.url.is_none() {
            return;
        }
        let current = tab.location();
        tab.back.push(current);
        tab.forward.clear();
        tab.url = None;
        tab.title = NEW_TAB_TITLE.to_string();
        tab.input.clear();
        tab.content = TabContent::NewTab;
        self.menu_open = false;
    }

    fn restore_location(&mut self, idx: usize, location: Location) {
        let restored = match &location.url {
            Some(url) => Some(build_preview(&self.shield, url, &location.title)),
            None => None,
        };
        let Some(tab) = self.tabs.get_mut(idx) else {
            return;
        };
        match (location.url, restored) {
            (Some(url), Some(preview)) => {
                tab.url = Some(url);
                tab.title = if location.title.is_empty() {
                    NEW_TAB_TITLE.to_string()
                } else {
                    location.title
                };
                tab.input = location.input;
                tab.content = TabContent::Preview(preview);
            }
            _ => {
                tab.url = None;
                tab.title = NEW_TAB_TITLE.to_string();
                tab.input.clear();
                tab.content = TabContent::NewTab;
            }
        }
    }

    /// Ejecuta «Probar bloqueo» en la pestaña activa: evalúa los tres rastreadores
    /// conocidos de [`TRACKER_TESTS`] contra `Shield::check` usando la URL actual como
    /// documento de origen. No accede a la red.
    pub fn run_block_tests_active(&mut self) {
        let idx = self.active;
        let Some(tab) = self.tabs.get(idx) else {
            return;
        };
        let Some(preview) = tab.preview() else {
            return;
        };
        let document = preview.url.clone();
        let results: Vec<BlockTestResult> = TRACKER_TESTS
            .iter()
            .map(|(label, url, request_type)| {
                let verdict = self.shield.check(&ShieldRequest::get(
                    *url,
                    Some(document.clone()),
                    *request_type,
                ));
                let filter = verdict
                    .matched
                    .first()
                    .map(|m| m.text.clone())
                    .or_else(|| verdict.blocked_by.clone());
                BlockTestResult {
                    label: (*label).to_string(),
                    url: (*url).to_string(),
                    action: verdict.action,
                    blocked_by: verdict.blocked_by,
                    redirect: verdict.redirect,
                    filter,
                }
            })
            .collect();
        if let Some(tab) = self.tabs.get_mut(idx) {
            if let TabContent::Preview(preview) = &mut tab.content {
                preview.block_tests = Some(results);
            }
        }
    }

    // ---------------------------------------------------------------------
    // Escudo, confianza y reglas dinámicas
    // ---------------------------------------------------------------------

    /// Marca o desmarca `site` como sitio de confianza en `config.filters.trusted_sites`,
    /// guarda la configuración en disco, reconstruye el [`Shield`] con las listas
    /// cacheadas y refresca las vistas previas.
    ///
    /// `site` puede ser un host (`example.com`), una URL o `*.example.com`. Al quitar
    /// la confianza se eliminan todas las entradas que cubrían ese host.
    pub fn set_trusted_site(&mut self, site: &str, trusted: bool) -> Result<(), String> {
        let host = host_of(site)
            .or_else(|| normalize_site_entry(site))
            .ok_or_else(|| format!("Sitio no válido: «{site}»"))?;
        let mut new_config = self.config.clone();
        if trusted {
            if !host_in_sites(&host, &new_config.filters.trusted_sites) {
                new_config.filters.trusted_sites.push(host.clone());
            }
        } else {
            new_config
                .filters
                .trusted_sites
                .retain(|entry| !host_matches_site(&host, entry));
        }
        new_config
            .save(&self.config_path)
            .map_err(|err| format!("No se pudo guardar la configuración: {err}"))?;
        self.config = new_config;
        self.rebuild_shield_from_disk();
        Ok(())
    }

    /// Aplica un texto de reglas dinámicas («My rules», una por línea):
    /// actualiza la matriz del escudo, guarda las líneas válidas en
    /// `config.filters.dynamic_rules`, persiste la configuración y refresca las vistas
    /// previas.
    ///
    /// Las líneas vacías y los comentarios (`!`, `#`) se ignoran; las líneas inválidas
    /// se devuelven en [`DynamicRulesOutcome::errors`] y no se guardan.
    pub fn apply_dynamic_rules(&mut self, text: &str) -> Result<DynamicRulesOutcome, String> {
        // Validación previa con una matriz aparte: si falla el guardado, no se toca nada.
        let mut probe = DynamicMatrix::new();
        let results = probe.parse_rules(text);
        let mut valid_lines: Vec<String> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        let mut idx = 0usize;
        for (line_idx, raw) in text.lines().enumerate() {
            let line = raw.strip_suffix('\r').unwrap_or(raw).trim();
            if line.is_empty() || line.starts_with('!') || line.starts_with('#') {
                continue;
            }
            match results.get(idx) {
                Some(Ok(_)) => valid_lines.push(line.to_string()),
                Some(Err(err)) => errors.push(format!("Línea {}: {err}", line_idx + 1)),
                None => {}
            }
            idx += 1;
        }
        let mut new_config = self.config.clone();
        new_config.filters.dynamic_rules = valid_lines;
        new_config
            .save(&self.config_path)
            .map_err(|err| format!("No se pudo guardar la configuración: {err}"))?;
        self.config = new_config;
        let _ = self.shield.set_dynamic_rules_text(text);
        self.dynamic_rules_text = text.to_string();
        self.refresh_all_previews();
        Ok(DynamicRulesOutcome {
            applied: self.shield.dynamic_rules().len(),
            errors,
        })
    }

    /// Relee las listas cacheadas en `config.lists_dir()`, reconstruye el [`Shield`]
    /// y refresca las vistas previas y el editor de reglas dinámicas (desde la
    /// configuración). No accede a la red.
    pub fn reload_shield(&mut self) -> Result<(), String> {
        let lists = load_cached_list_texts(&self.config);
        self.shield = Arc::new(Shield::from_config_with_internal(&self.config, &lists));
        self.catalog = build_catalog(&self.config);
        self.dynamic_rules_text = self.config.filters.dynamic_rules.join("\n");
        self.lists_update.clear_reload_offer();
        self.refresh_all_previews();
        Ok(())
    }

    /// Reconstruye el escudo tras un cambio de configuración ya aplicado a
    /// `self.config` (sin tocar `dynamic_rules_text`, que ya está sincronizado).
    fn rebuild_shield_from_disk(&mut self) {
        let lists = load_cached_list_texts(&self.config);
        self.shield = Arc::new(Shield::from_config_with_internal(&self.config, &lists));
        self.catalog = build_catalog(&self.config);
        self.refresh_all_previews();
    }

    /// Recalcula el plan de inyección de todas las pestañas en vista previa.
    fn refresh_all_previews(&mut self) {
        let shield = Arc::clone(&self.shield);
        for tab in &mut self.tabs {
            if let TabContent::Preview(preview) = &tab.content {
                let fresh = build_preview(&shield, &preview.url, &tab.title);
                tab.content = TabContent::Preview(fresh);
            }
        }
    }

    // ---------------------------------------------------------------------
    // Ajustes
    // ---------------------------------------------------------------------

    /// Abre la ventana de ajustes en la sección de privacidad.
    pub fn open_settings(&mut self) {
        self.open_settings_at(SettingsSection::Privacidad);
    }

    /// Abre la ventana de ajustes en una sección concreta.
    pub fn open_settings_at(&mut self, section: SettingsSection) {
        self.settings = Some(SettingsState::new(&self.config, section));
        self.menu_open = false;
    }

    /// Guarda el borrador de ajustes: limpia y valida la configuración, la escribe en
    /// disco, reconstruye el escudo, refresca las vistas previas y cierra la ventana.
    /// Si el guardado falla, la ventana sigue abierta con el error visible.
    pub fn save_settings(&mut self) {
        let Some(state) = self.settings.as_mut() else {
            return;
        };
        let mut draft = state.draft.clone();
        // Las reglas dinámicas se editan y guardan desde el panel del escudo: se
        // conserva la versión activa para no pisar cambios hechos con Ajustes abierto.
        draft.filters.dynamic_rules = self.config.filters.dynamic_rules.clone();
        settings::clean_config_lists(&mut draft);
        let warnings = draft.validate().err().unwrap_or_default();
        if let Err(err) = draft.save(&self.config_path) {
            state.save_error = Some(format!("No se pudo guardar la configuración: {err}"));
            return;
        }
        self.config = draft;
        self.settings = None;
        let lists = load_cached_list_texts(&self.config);
        self.shield = Arc::new(Shield::from_config_with_internal(&self.config, &lists));
        self.catalog = build_catalog(&self.config);
        self.dynamic_rules_text = self.config.filters.dynamic_rules.join("\n");
        self.lists_update.clear_reload_offer();
        self.refresh_all_previews();
        let mut text = "Ajustes guardados. Escudo reconstruido.".to_string();
        let kind = if warnings.is_empty() {
            NoticeKind::Success
        } else {
            text.push_str(" Avisos: ");
            text.push_str(&warnings.join(" · "));
            text.push('.');
            NoticeKind::Warning
        };
        self.notice = Some(Notice::new(kind, text));
    }

    /// Descarta el borrador de ajustes sin guardar ni aplicar nada.
    pub fn discard_settings(&mut self) {
        self.settings = None;
    }

    /// Cambia el tema activo (`"kuruf-dark"`, `"kuruf-light"` o `"system"`).
    ///
    /// Un nombre desconocido se trata como `"kuruf-dark"`. Actualiza la configuración
    /// en memoria; los `Visuals` se aplican en el siguiente [`KurufApp::ui`]. No
    /// escribe en disco (para persistir, usa Ajustes → Guardar cambios).
    pub fn set_theme(&mut self, theme: &str) {
        self.config.general.theme = match theme.trim().to_ascii_lowercase().as_str() {
            THEME_LIGHT => THEME_LIGHT.to_string(),
            THEME_SYSTEM | "sistema" => THEME_SYSTEM.to_string(),
            _ => THEME_DARK.to_string(),
        };
    }

    // ---------------------------------------------------------------------
    // Historial, acerca de, menú
    // ---------------------------------------------------------------------

    /// Abre la ventana de historial.
    pub fn open_history(&mut self) {
        self.history_open = true;
        self.menu_open = false;
    }

    /// Abre la ventana «Acerca de».
    pub fn open_about(&mut self) {
        self.about_open = true;
        self.menu_open = false;
    }

    /// Cierra la ventana de historial.
    pub fn close_history(&mut self) {
        self.history_open = false;
    }

    /// Cierra la ventana «Acerca de».
    pub fn close_about(&mut self) {
        self.about_open = false;
    }

    /// Abre la ventana de marcadores locales (atajos estáticos, sin red).
    pub fn open_bookmarks(&mut self) {
        self.bookmarks_open = true;
        self.menu_open = false;
    }

    /// Cierra la ventana de marcadores.
    pub fn close_bookmarks(&mut self) {
        self.bookmarks_open = false;
    }

    /// Borra todo el historial (memoria y archivo `history.json`).
    pub fn clear_history(&mut self) {
        self.history.clear();
        self.notice = Some(Notice::new(NoticeKind::Info, "Historial borrado."));
    }

    /// Cierra el aviso visible.
    pub fn dismiss_notice(&mut self) {
        self.notice = None;
    }

    // ---------------------------------------------------------------------
    // Actualización de listas (hilo + mpsc)
    // ---------------------------------------------------------------------

    /// Lanza en un hilo la actualización real de las listas activas con
    /// [`kuruf_lists::update_lists`] y un [`Fetcher`] nuevo.
    ///
    /// Las listas activas son las del borrador de Ajustes si la ventana está abierta,
    /// o las de la configuración activa si no. **Esta es la única función de la UI que
    /// puede acceder a la red**, y solo se invoca cuando el usuario pulsa «Actualizar
    /// listas ahora».
    pub fn start_lists_update(&mut self) {
        let source = match self.settings.as_ref() {
            Some(state) => &state.draft,
            None => &self.config,
        };
        let extras: Vec<(String, String, String)> = source
            .lists
            .extra_subscriptions
            .iter()
            .map(|s| (s.id.clone(), s.title.clone(), s.url.clone()))
            .collect();
        let catalog = Catalog::builtin().with_extra(&extras);
        let ids: Vec<String> = source
            .lists
            .enabled
            .iter()
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty())
            .collect();
        if ids.is_empty() {
            self.notice = Some(Notice::new(
                NoticeKind::Info,
                "No hay listas activas que actualizar.",
            ));
            return;
        }
        let store = ListStore::new(self.config.lists_dir());
        self.lists_update.start(move || {
            let fetcher = Fetcher::new();
            kuruf_lists::update_lists(&catalog, &store, &fetcher, &ids)
        });
    }

    /// Como [`KurufApp::start_lists_update`], pero con el trabajo inyectado (para
    /// tests offline y para integrar otros transportes).
    pub fn start_lists_update_with<F>(&mut self, job: F)
    where
        F: FnOnce() -> UpdateReport + Send + 'static,
    {
        self.lists_update.start(job);
    }

    /// Sondea el canal de actualización sin bloquear. Devuelve `true` si acaba de
    /// llegar un informe (que también se refleja en [`KurufApp::last_update_report`]
    /// y en el banner de avisos).
    pub fn poll_lists_update(&mut self) -> bool {
        let Some(report) = self.lists_update.poll() else {
            return false;
        };
        let kind = if !report.failed.is_empty() {
            if report.updated.is_empty() {
                NoticeKind::Error
            } else {
                NoticeKind::Warning
            }
        } else {
            NoticeKind::Success
        };
        self.notice = Some(Notice::new(kind, summarize_update_report(&report)));
        if let Some(state) = self.settings.as_mut() {
            state.refresh_cache(&self.config.lists_dir());
        }
        true
    }

    // ---------------------------------------------------------------------
    // Dibujo
    // ---------------------------------------------------------------------

    /// Dibuja toda la interfaz (pestañas, barra, contenido, panel del escudo,
    /// ventanas). Se puede llamar sin ventana desde `egui::Context::run_pass`.
    ///
    /// Con `egui` 0.38 la raíz de la interfaz se obtiene con `ctx.root_ui`; por eso
    /// este método debe llamarse desde `Context::run_pass` (o directamente desde
    /// [`KurufApp::render`] si ya tienes un `&mut Ui` raíz, como hace `eframe`).
    pub fn ui(&mut self, ctx: &egui::Context) {
        ctx.root_ui(|ui| self.render(ui));
    }

    /// Dibuja toda la interfaz sobre la raíz `ui` (la que entrega `eframe::App::ui`).
    ///
    /// En el fork de Chromium, la zona central de [`KurufApp::render`] es el punto de
    /// integración del `WebContents` real (ver [`TabContent`]).
    pub fn render(&mut self, ui: &mut egui::Ui) {
        ui::render_app(self, ui);
    }

    /// Color de fondo para la ventana nativa (evita destellos al redimensionar).
    pub fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        theme::clear_color(&self.config.general.theme, visuals.dark_mode)
    }

    /// Aplica una acción de la interfaz. Lo usa el módulo de dibujo tras cada panel.
    pub(crate) fn apply_action(&mut self, action: ui::Action) {
        use ui::Action;
        match action {
            Action::SelectTab(index) => self.set_active_tab(index),
            Action::CloseTab(index) => self.close_tab(index),
            Action::NewTab => self.new_tab(None),
            Action::Back => {
                self.go_back();
            }
            Action::Forward => {
                self.go_forward();
            }
            Action::Reload => self.reload_active(),
            Action::Home => self.go_home(),
            Action::Navigate(input) => self.navigate_active(&input),
            Action::ToggleShieldPanel => self.toggle_shield_panel(),
            Action::OpenSettings(section) => self.open_settings_at(section),
            Action::OpenHistory => self.open_history(),
            Action::OpenAbout => self.open_about(),
            Action::CloseMenu => self.menu_open = false,
            Action::CloseHistory => self.history_open = false,
            Action::CloseAbout => self.about_open = false,
            Action::OpenBookmarks => self.open_bookmarks(),
            Action::CloseBookmarks => self.bookmarks_open = false,
            Action::SetTrusted { site, trusted } => {
                let kind = match self.set_trusted_site(&site, trusted) {
                    Ok(()) => {
                        let msg = if trusted {
                            format!(
                                "«{site}» marcado como sitio de confianza: no se filtrará en él."
                            )
                        } else {
                            format!(
                                "«{site}» ya no es sitio de confianza: el escudo vuelve a filtrar."
                            )
                        };
                        Notice::new(NoticeKind::Success, msg)
                    }
                    Err(err) => Notice::new(NoticeKind::Error, err),
                };
                self.notice = Some(kind);
            }
            Action::ReloadShield => {
                let kind = match self.reload_shield() {
                    Ok(()) => {
                        let overview = shield_overview(&self.shield);
                        Notice::new(
                            NoticeKind::Success,
                            format!(
                                "Escudo recargado: {} listas, {} reglas de red, {} filtros cosméticos.",
                                overview.lists_loaded, overview.network_filters, overview.cosmetic_filters
                            ),
                        )
                    }
                    Err(err) => Notice::new(NoticeKind::Error, err),
                };
                self.notice = Some(kind);
            }
            Action::ResetStats => {
                self.shield.reset_stats();
                self.notice = Some(Notice::new(
                    NoticeKind::Info,
                    "Contadores del escudo reiniciados.",
                ));
            }
            Action::ApplyDynamicRules(text) => {
                let kind = match self.apply_dynamic_rules(&text) {
                    Ok(outcome) => {
                        if outcome.errors.is_empty() {
                            Notice::new(
                                NoticeKind::Success,
                                format!("Reglas dinámicas aplicadas: {} activas.", outcome.applied),
                            )
                        } else {
                            Notice::new(
                                NoticeKind::Warning,
                                format!(
                                    "Reglas aplicadas con {} error(es): {}. Quedan {} reglas activas.",
                                    outcome.errors.len(),
                                    outcome.errors.join(" · "),
                                    outcome.applied
                                ),
                            )
                        }
                    }
                    Err(err) => Notice::new(NoticeKind::Error, err),
                };
                self.notice = Some(kind);
            }
            Action::SaveSettings => self.save_settings(),
            Action::DiscardSettings => self.discard_settings(),
            Action::StartListsUpdate => self.start_lists_update(),
            Action::RunBlockTests => self.run_block_tests_active(),
            Action::ClearHistory => self.clear_history(),
            Action::DismissNotice => self.dismiss_notice(),
        }
    }

    /// Abre o cierra el panel lateral del escudo.
    pub fn toggle_shield_panel(&mut self) {
        self.shield_panel_open = !self.shield_panel_open;
    }

    /// Abre o cierra el menú principal (☰).
    pub fn toggle_menu(&mut self) {
        self.menu_open = !self.menu_open;
    }

    /// `true` si el menú principal está abierto.
    pub fn menu_open(&self) -> bool {
        self.menu_open
    }
}

/// Construye el escudo a partir de la configuración y las listas cacheadas en disco
/// (más la lista interna, que `Shield::from_config_with_internal` garantiza).
fn build_shield(config: &Config) -> Shield {
    let lists = load_cached_list_texts(config);
    Shield::from_config_with_internal(config, &lists)
}

/// Catálogo base más las suscripciones adicionales de la configuración.
fn build_catalog(config: &Config) -> Catalog {
    let extras: Vec<(String, String, String)> = config
        .lists
        .extra_subscriptions
        .iter()
        .map(|s| (s.id.clone(), s.title.clone(), s.url.clone()))
        .collect();
    Catalog::builtin().with_extra(&extras)
}

/// Lee de la caché las listas activas según `config.lists.enabled`.
fn load_cached_list_texts(config: &Config) -> Vec<(String, String)> {
    let store = ListStore::new(config.lists_dir());
    let mut out: Vec<(String, String)> = Vec::new();
    for raw in &config.lists.enabled {
        let id = raw.trim();
        if id.is_empty() {
            continue;
        }
        if out.iter().any(|(existing, _)| existing == id) {
            continue;
        }
        if let Some(snapshot) = store.snapshot(id) {
            out.push((id.to_string(), snapshot.text));
        }
    }
    out
}

/// Resume un informe de actualización en una frase legible.
fn summarize_update_report(report: &UpdateReport) -> String {
    let mut parts: Vec<String> = Vec::new();
    if report.updated.is_empty() {
        parts.push("No se actualizó ninguna lista.".to_string());
    } else {
        parts.push(format!(
            "Listas actualizadas ({}): {}.",
            report.updated.len(),
            report.updated.join(", ")
        ));
    }
    if !report.failed.is_empty() {
        let shown: Vec<String> = report
            .failed
            .iter()
            .take(4)
            .map(|(id, err)| format!("{id} ({err})"))
            .collect();
        let extra = report.failed.len().saturating_sub(shown.len());
        let mut text = format!("Fallidas ({}): {}", report.failed.len(), shown.join("; "));
        if extra > 0 {
            text.push_str(&format!("; y {extra} más"));
        }
        text.push('.');
        parts.push(text);
    }
    if !report.skipped.is_empty() {
        parts.push(format!(
            "Omitidas ({}): {}.",
            report.skipped.len(),
            report.skipped.join(", ")
        ));
    }
    if !report.updated.is_empty() {
        parts.push("Recarga el escudo para aplicar los cambios.".to_string());
    }
    parts.join(" ")
}
