// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests de integración sin ventana de `kuruf-ui`.
//!
//! Todo se ejecuta con `egui::Context::default().run_pass(...)` (el equivalente en
//! egui 0.38 de `Context::run`), sin abrir ninguna ventana y sin tocar la red.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use kuruf_engine::{Config, RequestType, ShieldRequest, VerdictAction};
use kuruf_lists::UpdateReport;
use kuruf_ui::egui::{self, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use kuruf_ui::{normalize_input, KurufApp, NoticeKind, SettingsSection, SiteStatus, TabContent};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Directorio temporal propio por test (se borra al soltar).
struct TestEnv {
    dir: PathBuf,
    config_path: PathBuf,
}

impl TestEnv {
    fn new(tag: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "kuruf-ui-test-{}-{}-{tag}-{n}",
            std::process::id(),
            kuruf_ui::now_unix()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("crear directorio temporal");
        let config_path = dir.join("config.toml");
        Self { dir, config_path }
    }

    fn config(&self) -> Config {
        let mut cfg = Config::default();
        cfg.storage.data_dir = Some(self.dir.to_string_lossy().into_owned());
        cfg
    }

    fn app(&self) -> KurufApp {
        KurufApp::from_config(self.config(), self.config_path.clone()).expect("crear KurufApp")
    }

    fn lists_dir(&self) -> PathBuf {
        self.dir.join("lists")
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn raw_input(width: f32, height: f32) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height))),
        ..Default::default()
    }
}

fn frame(app: &mut KurufApp, ctx: &egui::Context, input: RawInput) -> egui::FullOutput {
    let mut output = ctx.run_pass(input, |ctx| app.ui(ctx));
    // Sin backend gráfico no hay quien suba las texturas (el atlas de fuentes): en
    // egui 0.38 hay que descartar explícitamente el delta antes de soltar la salida.
    output.textures_delta.clear();
    output
}

fn plain_frame(app: &mut KurufApp, ctx: &egui::Context) {
    let _ = frame(app, ctx, raw_input(1280.0, 800.0));
}

fn key_event(key: Key, modifiers: Modifiers, pressed: bool) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

// ---------------------------------------------------------------------------
// Dibujo sin ventana
// ---------------------------------------------------------------------------

#[test]
fn draws_several_frames_without_panics() {
    let env = TestEnv::new("frames");
    let mut app = env.app();
    let ctx = egui::Context::default();

    // Con RawInput por defecto (sin screen_rect) y con tamaños reales.
    for _ in 0..3 {
        let out = frame(&mut app, &ctx, RawInput::default());
        assert!(!out.shapes.is_empty(), "debería dibujarse algo");
    }
    for _ in 0..2 {
        plain_frame(&mut app, &ctx);
    }
    assert_eq!(app.tabs().len(), 1);
    assert_eq!(app.active_tab().unwrap().title, "Nueva pestaña");
    assert!(matches!(
        app.active_tab().unwrap().content,
        TabContent::NewTab
    ));

    // Navegar y dibujar la vista previa en 1280×800 y 900×600.
    app.navigate_active("example.com");
    for (w, h) in [(1280.0, 800.0), (900.0, 600.0)] {
        let _ = frame(&mut app, &ctx, raw_input(w, h));
    }

    // Panel del escudo abierto.
    app.toggle_shield_panel();
    assert!(app.shield_panel_open());
    for (w, h) in [(1280.0, 800.0), (900.0, 600.0)] {
        let _ = frame(&mut app, &ctx, raw_input(w, h));
    }
    app.toggle_shield_panel();
    assert!(!app.shield_panel_open());

    // Ajustes: todas las secciones.
    app.open_settings();
    for section in SettingsSection::ALL {
        app.settings_mut().expect("ajustes abiertos").section = section;
        let _ = frame(&mut app, &ctx, raw_input(900.0, 600.0));
        let _ = frame(&mut app, &ctx, raw_input(1280.0, 800.0));
    }
    app.discard_settings();
    assert!(!app.settings_open());

    // Historial, acerca de, marcadores y menú.
    app.open_history();
    plain_frame(&mut app, &ctx);
    app.open_about();
    plain_frame(&mut app, &ctx);
    app.open_bookmarks();
    plain_frame(&mut app, &ctx);
    app.toggle_menu();
    assert!(app.menu_open());
    plain_frame(&mut app, &ctx);
    app.toggle_menu();

    // Nada de esto debe haber escrito la configuración sin pedirlo.
    assert!(
        !env.config_path.exists(),
        "no se guarda config sin cambios explícitos"
    );
    assert!(
        !env.lists_dir().exists(),
        "no se crea carpeta de listas sin descargar"
    );
}

#[test]
fn new_tab_page_shows_brand_and_shield_state() {
    let env = TestEnv::new("newtab");
    let mut app = env.app();
    let ctx = egui::Context::default();
    let out = frame(&mut app, &ctx, raw_input(1280.0, 800.0));
    // La página de nueva pestaña dibuja textos (marca, lema, estado...).
    let texts: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
            _ => None,
        })
        .collect();
    let joined = texts.join("\n");
    assert!(joined.contains("Kürüf"), "falta la marca: {joined}");
    assert!(joined.contains("El viento no deja rastro"), "falta el lema");
    assert!(
        joined.contains("Escudo activo"),
        "falta el estado del escudo"
    );
}

/// Comprueba que todas las formas visibles (recortadas a su `clip_rect`) caben
/// dentro de la pantalla de `w`×`h`; devuelve una descripción de las que se salgan.
fn layout_violations(out: &egui::FullOutput, w: f32, h: f32) -> Vec<String> {
    let mut bad = Vec::new();
    for clipped in &out.shapes {
        let rect = match &clipped.shape {
            egui::Shape::Rect(r) => Some(r.rect),
            egui::Shape::Text(t) => Some(t.galley.rect.translate(t.pos.to_vec2())),
            _ => None,
        };
        let Some(rect) = rect else { continue };
        let visible = rect.intersect(clipped.clip_rect);
        if !visible.is_positive() {
            continue;
        }
        if visible.left() < -1.0
            || visible.top() < -1.0
            || visible.right() > w + 1.0
            || visible.bottom() > h + 1.0
        {
            bad.push(format!("{visible:?}"));
        }
    }
    bad
}

/// Recorre todas las pantallas y estados a 900×600 y 1280×800 y comprueba que
/// nada visible se sale de la ventana (sin solapamientos fuera de pantalla).
#[test]
fn layout_stays_within_bounds_at_supported_sizes() {
    let env = TestEnv::new("layout");
    let mut app = env.app();
    let ctx = egui::Context::default();
    app.apply_dynamic_rules("ads.example * * block")
        .expect("reglas");

    for (w, h) in [(900.0_f32, 600.0_f32), (1280.0, 800.0)] {
        // Nueva pestaña.
        for _ in 0..2 {
            let out = frame(&mut app, &ctx, raw_input(w, h));
            let bad = layout_violations(&out, w, h);
            assert!(bad.is_empty(), "newtab {w}x{h}: {bad:?}");
        }
        // Vista previa con y sin resultados de «Probar bloqueo».
        app.navigate_active("https://example.com/pagina");
        for _ in 0..2 {
            let out = frame(&mut app, &ctx, raw_input(w, h));
            assert!(layout_violations(&out, w, h).is_empty(), "preview {w}x{h}");
        }
        app.run_block_tests_active();
        for _ in 0..2 {
            let out = frame(&mut app, &ctx, raw_input(w, h));
            assert!(
                layout_violations(&out, w, h).is_empty(),
                "preview+tests {w}x{h}"
            );
        }
        // Panel del escudo.
        app.toggle_shield_panel();
        for _ in 0..2 {
            let out = frame(&mut app, &ctx, raw_input(w, h));
            assert!(layout_violations(&out, w, h).is_empty(), "shield {w}x{h}");
        }
        // Ajustes: todas las secciones.
        app.open_settings();
        for section in SettingsSection::ALL {
            app.settings_mut().expect("ajustes").section = section;
            for _ in 0..2 {
                let out = frame(&mut app, &ctx, raw_input(w, h));
                let bad = layout_violations(&out, w, h);
                assert!(bad.is_empty(), "settings {section:?} {w}x{h}: {bad:?}");
            }
        }
        app.discard_settings();
        app.toggle_shield_panel();
        // Historial, acerca de y menú.
        app.open_history();
        let out = frame(&mut app, &ctx, raw_input(w, h));
        assert!(layout_violations(&out, w, h).is_empty(), "history {w}x{h}");
        app.close_history();
        app.open_about();
        let out = frame(&mut app, &ctx, raw_input(w, h));
        assert!(layout_violations(&out, w, h).is_empty(), "about {w}x{h}");
        app.close_about();
        app.open_bookmarks();
        let out = frame(&mut app, &ctx, raw_input(w, h));
        assert!(
            layout_violations(&out, w, h).is_empty(),
            "bookmarks {w}x{h}"
        );
        app.close_bookmarks();
        app.toggle_menu();
        let out = frame(&mut app, &ctx, raw_input(w, h));
        assert!(layout_violations(&out, w, h).is_empty(), "menu {w}x{h}");
        app.toggle_menu();
    }
}

/// Textos dibujados en un frame (para comprobar contenidos de la interfaz).
fn frame_texts(out: &egui::FullOutput) -> Vec<String> {
    out.shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
            _ => None,
        })
        .collect()
}

/// La página de nueva pestaña muestra las métricas reales del escudo y las dos
/// estimaciones etiquetadas como «estimado», sin promos ni VPN.
#[test]
fn newtab_shows_real_blocked_stats_and_estimates() {
    let env = TestEnv::new("newtabstats");
    let mut app = env.app();
    let ctx = egui::Context::default();

    // Tres bloqueos reales con «Probar bloqueo» sobre la lista interna.
    app.navigate_active("https://ejemplo.test/articulo");
    app.run_block_tests_active();
    let blocked = app.shield().stats().blocked_total;
    assert_eq!(blocked, 3);
    app.go_home();
    assert!(app.active_tab().unwrap().is_new_tab());

    let out = frame(&mut app, &ctx, raw_input(1280.0, 800.0));
    let joined = frame_texts(&out).join("\n");
    for expected in [
        "Tu escudo en esta sesión",
        "Rastreadores y anuncios bloqueados",
        "Ancho de banda ahorrado",
        "Tiempo ahorrado",
        "estimado",
        "Acerca de Kürüf",
        "Abrir panel del escudo",
        "Escudo activo",
        // 3 bloqueos: 3 × 60 000 B = 175,8 KB; 3 × 0,3 s = 0,9 s.
        "175,8 KB",
        "0,9 s",
    ] {
        assert!(
            joined.contains(expected),
            "falta «{expected}» en la nueva pestaña:\n{joined}"
        );
    }
    // El contador real de bloqueos aparece como número grande.
    assert!(
        frame_texts(&out).iter().any(|t| t == "3"),
        "falta el contador de bloqueos"
    );
    // Sin promos, VPN, tokens ni cripto.
    let lower = joined.to_lowercase();
    for forbidden in ["vpn", "rewards", "token", "cripto", "wallet", "brave"] {
        assert!(
            !lower.contains(forbidden),
            "no debería aparecer «{forbidden}»"
        );
    }
}

#[test]
fn newtab_search_field_state_and_bookmarks_window() {
    let env = TestEnv::new("newtabsearch");
    let mut app = env.app();
    let ctx = egui::Context::default();

    app.newtab_query_mut().push_str("hola mundo");
    assert_eq!(app.newtab_query(), "hola mundo");
    plain_frame(&mut app, &ctx);

    assert!(!app.bookmarks_open());
    app.open_bookmarks();
    assert!(app.bookmarks_open());
    // Varios frames para que termine el fundido de entrada de la ventana.
    let mut joined = String::new();
    for _ in 0..3 {
        let out = frame(&mut app, &ctx, raw_input(900.0, 600.0));
        joined = frame_texts(&out).join("\n");
    }
    for expected in [
        "Marcadores",
        "DuckDuckGo",
        "Kürüf en GitHub",
        "uBlock Origin",
        "EasyList",
    ] {
        assert!(
            joined.contains(expected),
            "falta «{expected}» en marcadores:\n{joined}"
        );
    }
    app.close_bookmarks();
    assert!(!app.bookmarks_open());
}

/// Las métricas de la vista previa se colocan en filas completas de 4 tarjetas
/// (o de 2 en ventanas estrechas) sin desbordar la columna centrada.
#[test]
fn preview_metric_tiles_form_full_rows() {
    let env = TestEnv::new("tiles");
    let mut app = env.app();
    let ctx = egui::Context::default();
    app.navigate_active("https://example.com/");
    // (ancho, alto, columnas esperadas): 4 columnas a ancho normal y 2 columnas
    // en una ventana estrecha.
    for (w, h, cols) in [(1160.0_f32, 730.0_f32, 4usize), (700.0, 800.0, 2)] {
        let out = frame(&mut app, &ctx, raw_input(w, h));
        let labels = [
            "Selectores CSS",
            "Procedurales",
            "Scriptlets",
            "Filtros HTML",
            "CSS a inyectar",
            "JS a inyectar",
            "Excepciones aplicadas",
            "Reglas dinámicas",
        ];
        let mut found: Vec<(String, egui::Pos2)> = Vec::new();
        for clipped in &out.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                if labels.contains(&text.galley.job.text.as_str()) {
                    found.push((text.galley.job.text.clone(), text.pos));
                }
            }
        }
        assert_eq!(found.len(), 8, "deben verse las 8 métricas en {w}x{h}");
        // Agrupa por fila (misma coordenada y) y comprueba que cada fila tiene `cols`.
        let mut rows: Vec<(i32, Vec<f32>)> = Vec::new();
        for (_, pos) in &found {
            let key = pos.y.round() as i32;
            match rows.iter_mut().find(|(y, _)| *y == key) {
                Some((_, xs)) => xs.push(pos.x),
                None => rows.push((key, vec![pos.x])),
            }
        }
        assert_eq!(
            rows.len(),
            8 / cols,
            "filas de métricas en {w}x{h}: {rows:?}"
        );
        for (_, xs) in &rows {
            assert_eq!(
                xs.len(),
                cols,
                "cada fila debe tener {cols} métricas en {w}x{h}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Omnibox
// ---------------------------------------------------------------------------

#[test]
fn omnibox_normalizes_urls_and_searches_duckduckgo() {
    assert_eq!(
        normalize_input("example.com").as_deref(),
        Some("https://example.com/")
    );
    assert_eq!(
        normalize_input("  example.com  ").as_deref(),
        Some("https://example.com/")
    );
    assert_eq!(
        normalize_input("https://a.test/x").as_deref(),
        Some("https://a.test/x")
    );
    assert_eq!(
        normalize_input("hola mundo").as_deref(),
        Some("https://duckduckgo.com/?q=hola+mundo")
    );
    assert_eq!(normalize_input("   "), None);

    let env = TestEnv::new("omnibox");
    let mut app = env.app();

    app.navigate_active("example.com");
    let tab = app.active_tab().unwrap();
    assert_eq!(tab.url.as_deref(), Some("https://example.com/"));
    assert_eq!(tab.input, "https://example.com/");
    assert_eq!(tab.title, "example.com");
    assert!(matches!(tab.content, TabContent::Preview(_)));

    app.navigate_active("https://a.test/x");
    assert_eq!(
        app.active_tab().unwrap().url.as_deref(),
        Some("https://a.test/x")
    );
    assert_eq!(app.active_tab().unwrap().title, "a.test/x");

    app.navigate_active("  hola mundo  ");
    let url = app.active_tab().unwrap().url.clone().unwrap();
    assert_eq!(url, "https://duckduckgo.com/?q=hola+mundo");
    assert!(url.starts_with("https://duckduckgo.com/"));
    assert!(!url.to_lowercase().contains("google"));
    assert_eq!(app.active_tab().unwrap().input, url);
    assert_eq!(app.active_tab().unwrap().title, "Búsqueda: hola mundo");

    // Texto vacío: no hace nada (ni URL, ni historial, ni pila atrás).
    let before = app.active_tab().unwrap().clone();
    app.navigate_active("");
    app.navigate_active("    ");
    let after = app.active_tab().unwrap();
    assert_eq!(after.url, before.url);
    assert_eq!(after.title, before.title);
    assert_eq!(after.back.len(), before.back.len());
    assert_eq!(app.history().len(), 3);
}

// ---------------------------------------------------------------------------
// Pestañas
// ---------------------------------------------------------------------------

#[test]
fn tabs_new_close_switch_and_titles() {
    let env = TestEnv::new("tabs");
    let mut app = env.app();
    assert_eq!(app.tabs().len(), 1);
    assert_eq!(app.active_tab_index(), 0);

    app.new_tab(None);
    assert_eq!(app.tabs().len(), 2);
    assert_eq!(app.active_tab_index(), 1);
    assert_eq!(app.active_tab().unwrap().title, "Nueva pestaña");
    assert_ne!(app.tabs()[0].id, app.tabs()[1].id);

    app.navigate_active("https://a.test/x");
    assert_eq!(app.active_tab().unwrap().title, "a.test/x");

    // Nueva pestaña directamente con URL.
    app.new_tab(Some("example.com"));
    assert_eq!(app.tabs().len(), 3);
    assert_eq!(app.active_tab_index(), 2);
    assert_eq!(
        app.active_tab().unwrap().url.as_deref(),
        Some("https://example.com/")
    );

    // Cambiar de pestaña conserva su propio texto de omnibox.
    app.set_active_tab(0);
    assert_eq!(app.active_tab_index(), 0);
    assert!(app.active_tab().unwrap().is_new_tab());
    assert_eq!(app.active_tab().unwrap().input, "");
    app.set_active_tab(1);
    assert_eq!(app.active_tab().unwrap().input, "https://a.test/x");

    // Cerrar una pestaña anterior a la activa ajusta el índice.
    app.set_active_tab(2);
    app.close_tab(0);
    assert_eq!(app.tabs().len(), 2);
    assert_eq!(app.active_tab_index(), 1);
    assert_eq!(
        app.active_tab().unwrap().url.as_deref(),
        Some("https://example.com/")
    );

    // Cerrar la activa en el medio.
    app.close_tab(1);
    assert_eq!(app.tabs().len(), 1);
    assert_eq!(app.active_tab_index(), 0);
    assert_eq!(app.active_tab().unwrap().title, "a.test/x");

    // Cerrar la última crea una nueva «Nueva pestaña».
    app.close_tab(0);
    assert_eq!(app.tabs().len(), 1);
    assert_eq!(app.active_tab_index(), 0);
    assert!(app.active_tab().unwrap().is_new_tab());
    assert_eq!(app.active_tab().unwrap().title, "Nueva pestaña");

    // Índices fuera de rango se ignoran.
    app.close_tab(99);
    app.set_active_tab(42);
    assert_eq!(app.tabs().len(), 1);
    assert_eq!(app.active_tab_index(), 0);

    // Cerrar la última habiendo varias (índice final).
    app.new_tab(None);
    app.new_tab(None);
    assert_eq!(app.active_tab_index(), 2);
    app.close_tab(2);
    assert_eq!(app.tabs().len(), 2);
    assert_eq!(app.active_tab_index(), 1);
}

#[test]
fn back_and_forward_in_preview_mode() {
    let env = TestEnv::new("nav");
    let mut app = env.app();

    assert!(!app.go_back());
    assert!(!app.go_forward());

    app.navigate_active("https://a.test/one");
    app.navigate_active("https://b.test/two");
    app.navigate_active("https://c.test/three");
    let tab = app.active_tab().unwrap();
    assert_eq!(tab.back.len(), 3); // nueva pestaña + a.test + b.test
    assert!(tab.forward.is_empty());
    assert!(!tab.can_go_forward());
    assert!(tab.can_go_back());

    assert!(app.go_back());
    assert_eq!(
        app.active_tab().unwrap().url.as_deref(),
        Some("https://b.test/two")
    );
    assert_eq!(app.active_tab().unwrap().title, "b.test/two");
    assert_eq!(app.active_tab().unwrap().input, "https://b.test/two");
    assert!(app.active_tab().unwrap().can_go_forward());

    assert!(app.go_back());
    assert_eq!(
        app.active_tab().unwrap().url.as_deref(),
        Some("https://a.test/one")
    );

    // Atrás hasta la página de nueva pestaña.
    assert!(app.go_back());
    assert!(app.active_tab().unwrap().is_new_tab());
    assert_eq!(app.active_tab().unwrap().title, "Nueva pestaña");
    assert_eq!(app.active_tab().unwrap().url, None);
    assert_eq!(app.active_tab().unwrap().input, "");
    assert!(!app.go_back());

    // Adelante restaura la vista previa.
    assert!(app.go_forward());
    assert_eq!(
        app.active_tab().unwrap().url.as_deref(),
        Some("https://a.test/one")
    );
    assert!(matches!(
        app.active_tab().unwrap().content,
        TabContent::Preview(_)
    ));

    // Navegar tras retroceder limpia el forward.
    app.navigate_active("https://d.test/");
    assert!(app.active_tab().unwrap().forward.is_empty());
    assert_eq!(
        app.active_tab().unwrap().url.as_deref(),
        Some("https://d.test/")
    );

    // Recargar mantiene la URL y recalcula el plan de inyección.
    let before_pages = app.shield().stats().pages_total;
    app.reload_active();
    assert_eq!(
        app.active_tab().unwrap().url.as_deref(),
        Some("https://d.test/")
    );
    assert!(matches!(
        app.active_tab().unwrap().content,
        TabContent::Preview(_)
    ));
    assert!(app.shield().stats().pages_total > before_pages);

    // Inicio vuelve a la página de nueva pestaña y se puede deshacer con atrás.
    app.go_home();
    assert!(app.active_tab().unwrap().is_new_tab());
    assert!(app.go_back());
    assert_eq!(
        app.active_tab().unwrap().url.as_deref(),
        Some("https://d.test/")
    );

    // Recargar en nueva pestaña no hace nada.
    app.go_home();
    app.reload_active();
    assert!(app.active_tab().unwrap().is_new_tab());
}

// ---------------------------------------------------------------------------
// Escudo: sitio de confianza, reglas dinámicas y «Probar bloqueo»
// ---------------------------------------------------------------------------

#[test]
fn trusted_site_toggle_persists_and_rebuilds_shield() {
    let env = TestEnv::new("trusted");
    let mut app = env.app();
    let url = "https://ejemplo.test/pagina";

    app.navigate_active("ejemplo.test");
    assert!(!app.shield().is_trusted(url));
    assert_eq!(app.active_site_status(), SiteStatus::Protected);
    let summary = app.active_tab().unwrap().preview().unwrap().summary;
    assert!(!summary.trusted);

    // Marcar como sitio de confianza.
    app.set_trusted_site("ejemplo.test", true)
        .expect("marcar confianza");
    assert_eq!(
        app.config().filters.trusted_sites,
        vec!["ejemplo.test".to_string()]
    );
    let saved = Config::load(&env.config_path).expect("config guardada");
    assert_eq!(
        saved.filters.trusted_sites,
        vec!["ejemplo.test".to_string()]
    );
    assert!(app.shield().is_trusted(url));
    assert_eq!(app.active_site_status(), SiteStatus::Trusted);
    // La vista previa se refrescó con el escudo nuevo.
    let preview = app.active_tab().unwrap().preview().unwrap();
    assert!(preview.summary.trusted);
    assert!(preview.injection.trusted);
    assert!(preview.injection.css.is_empty());

    // Un subdominio también queda cubierto por la entrada padre.
    app.navigate_active("https://sub.ejemplo.test/otra");
    assert_eq!(app.active_site_status(), SiteStatus::Trusted);

    // Quitar la confianza lo revierte (se elimina la entrada que lo cubría).
    app.set_trusted_site("sub.ejemplo.test", false)
        .expect("quitar confianza");
    assert!(app.config().filters.trusted_sites.is_empty());
    let saved = Config::load(&env.config_path).expect("config guardada");
    assert!(saved.filters.trusted_sites.is_empty());
    assert!(!app.shield().is_trusted(url));
    assert!(!app.shield().is_trusted("https://sub.ejemplo.test/otra"));
    assert_eq!(app.active_site_status(), SiteStatus::Protected);
    let preview = app.active_tab().unwrap().preview().unwrap();
    assert!(!preview.summary.trusted);

    // Un sitio inválido no rompe nada y no guarda.
    assert!(app.set_trusted_site("   ", true).is_err());
    assert!(app.config().filters.trusted_sites.is_empty());
}

#[test]
fn dynamic_rules_apply_and_persist() {
    let env = TestEnv::new("dynamic");
    let mut app = env.app();
    assert!(app.shield().dynamic_rules().is_empty());

    let outcome = app
        .apply_dynamic_rules("ads.example * * block")
        .expect("aplicar");
    assert_eq!(outcome.applied, 1);
    assert!(outcome.errors.is_empty());
    assert_eq!(app.shield().dynamic_rules().len(), 1);
    assert_eq!(
        app.config().filters.dynamic_rules,
        vec!["ads.example * * block".to_string()]
    );
    let saved = Config::load(&env.config_path).expect("config guardada");
    assert_eq!(
        saved.filters.dynamic_rules,
        vec!["ads.example * * block".to_string()]
    );

    // El escudo bloquea la petición originada en ads.example.
    let verdict = app.shield().check(&ShieldRequest::get(
        "https://ads.example/x.js",
        Some("https://ads.example/".to_string()),
        RequestType::Script,
    ));
    assert_eq!(verdict.action, VerdictAction::Block);
    assert!(verdict.blocked_by.is_some());

    // Comentarios, líneas vacías y una línea inválida.
    let text = "! bloqueo de ejemplo\n\npermitir.test * * allow\nlinea invalida\n";
    let outcome = app.apply_dynamic_rules(text).expect("aplicar mixto");
    assert_eq!(outcome.errors.len(), 1);
    assert!(
        outcome.errors[0].contains("Línea 4"),
        "{:?}",
        outcome.errors
    );
    assert_eq!(outcome.applied, 1);
    assert_eq!(
        app.config().filters.dynamic_rules,
        vec!["permitir.test * * allow".to_string()]
    );
    // ads.example ya no está bloqueado; permitir.test tiene regla allow (1 activa).
    let verdict = app.shield().check(&ShieldRequest::get(
        "https://ads.example/x.js",
        Some("https://ads.example/".to_string()),
        RequestType::Script,
    ));
    assert_eq!(verdict.action, VerdictAction::Allow);
    let verdict = app.shield().check(&ShieldRequest::get(
        "https://permitir.test/x.js",
        Some("https://permitir.test/".to_string()),
        RequestType::Script,
    ));
    assert_eq!(verdict.action, VerdictAction::Allow);
    let matched = verdict
        .matched
        .iter()
        .any(|m| m.text == "permitir.test * * allow");
    assert!(matched, "la regla allow dinámica debe aparecer en matched");

    // Vaciar el texto quita todas las reglas y se guarda.
    let outcome = app.apply_dynamic_rules("  \n").expect("vaciar");
    assert_eq!(outcome.applied, 0);
    assert!(app.shield().dynamic_rules().is_empty());
    assert!(app.config().filters.dynamic_rules.is_empty());
    let saved = Config::load(&env.config_path).expect("config guardada");
    assert!(saved.filters.dynamic_rules.is_empty());

    // Tras recargar el escudo se relee la config (vacía) sin errores.
    app.reload_shield().expect("recargar escudo");
    assert!(app.shield().dynamic_rules().is_empty());
}

#[test]
fn block_tests_flag_known_trackers_using_internal_list() {
    let env = TestEnv::new("blocktests");
    let mut app = env.app();
    app.navigate_active("https://ejemplo.test/articulo");

    assert!(app
        .active_tab()
        .unwrap()
        .preview()
        .unwrap()
        .block_tests
        .is_none());
    let before = app.shield().stats();
    app.run_block_tests_active();
    let preview = app.active_tab().unwrap().preview().unwrap();
    let results = preview.block_tests.as_ref().expect("resultados de prueba");
    assert_eq!(results.len(), 3);
    for result in results {
        assert!(
            result.action != VerdictAction::Allow,
            "{} debería bloquearse: {:?}",
            result.url,
            result.action
        );
        assert!(
            result.blocked_by.is_some(),
            "falta el filtro causante en {}",
            result.url
        );
        assert!(!result.allowed());
    }
    let after = app.shield().stats();
    assert_eq!(after.requests_total, before.requests_total + 3);
    assert_eq!(after.blocked_total, before.blocked_total + 3);
    assert!(after.pages_total >= before.pages_total);

    // En un sitio de confianza las pruebas se permiten (no se filtra).
    app.set_trusted_site("ejemplo.test", true).expect("confiar");
    // La vista previa se refrescó: hay que volver a ejecutar las pruebas.
    assert!(app
        .active_tab()
        .unwrap()
        .preview()
        .unwrap()
        .block_tests
        .is_none());
    app.run_block_tests_active();
    let results = app
        .active_tab()
        .unwrap()
        .preview()
        .unwrap()
        .block_tests
        .clone()
        .unwrap();
    assert!(results.iter().all(|r| r.allowed()), "{results:?}");
}

#[test]
fn reload_shield_rereads_cached_lists_from_disk() {
    let env = TestEnv::new("reload");
    // Caché vacía al arrancar: solo la lista interna (sin reglas de red para ads.example).
    let mut app = env.app();
    let req = ShieldRequest::get(
        "https://anuncios.reload.test/pixel.js",
        Some("https://pagina.test/".to_string()),
        RequestType::Script,
    );
    assert_eq!(app.shield().check(&req).action, VerdictAction::Allow);

    // Escribir una lista cacheada en disco para una lista activa (easylist) y recargar.
    let store = kuruf_lists::ListStore::new(env.lists_dir());
    let text = "[Adblock Plus 2.0]\n||anuncios.reload.test^$third-party\n";
    let meta = kuruf_lists::ListMeta {
        id: "easylist".to_string(),
        url: Some("https://easylist.to/easylist/easylist.txt".to_string()),
        fetched_at_unix: kuruf_lists::now_unix(),
        sha256: kuruf_lists::sha256_hex(text.as_bytes()),
        bytes: text.len(),
        etag: None,
        last_modified: None,
    };
    store
        .save(&kuruf_lists::ListSnapshot {
            meta,
            text: text.to_string(),
        })
        .expect("guardar lista en caché");
    assert_eq!(app.shield().check(&req).action, VerdictAction::Allow);

    app.reload_shield().expect("recargar escudo");
    assert_eq!(app.shield().check(&req).action, VerdictAction::Block);
    let overview = kuruf_ui::shield_overview(app.shield());
    assert!(overview.lists_loaded >= 2);
    // Y una nueva app con la misma config también carga la lista cacheada al arrancar.
    let app2 = env.app();
    assert_eq!(app2.shield().check(&req).action, VerdictAction::Block);
}

// ---------------------------------------------------------------------------
// Temas
// ---------------------------------------------------------------------------

#[test]
fn theme_switch_changes_visuals_without_panics() {
    let env = TestEnv::new("theme");
    let mut app = env.app();
    let ctx = egui::Context::default();

    plain_frame(&mut app, &ctx);
    assert!(
        ctx.global_style().visuals.dark_mode,
        "por defecto kuruf-dark"
    );

    app.set_theme("kuruf-light");
    assert_eq!(app.config().general.theme, "kuruf-light");
    plain_frame(&mut app, &ctx);
    assert_eq!(ctx.theme(), egui::Theme::Light);
    assert!(!ctx.global_style().visuals.dark_mode);
    let light_panel = ctx.global_style().visuals.panel_fill;
    assert!(
        light_panel.r() > 200,
        "el tema claro debe tener fondos claros"
    );

    app.set_theme("kuruf-dark");
    plain_frame(&mut app, &ctx);
    assert_eq!(ctx.theme(), egui::Theme::Dark);
    assert!(ctx.global_style().visuals.dark_mode);
    assert_ne!(ctx.global_style().visuals.panel_fill, light_panel);

    // Valores raros no entran en pánico.
    app.set_theme("system");
    plain_frame(&mut app, &ctx);
    assert_eq!(app.config().general.theme, "system");
    app.set_theme("no-existe");
    assert_eq!(app.config().general.theme, "kuruf-dark");
    plain_frame(&mut app, &ctx);
    assert!(ctx.global_style().visuals.dark_mode);

    // set_theme no escribe la configuración en disco por sí solo.
    assert!(!env.config_path.exists());
}

// ---------------------------------------------------------------------------
// Ajustes
// ---------------------------------------------------------------------------

#[test]
fn settings_save_applies_and_discard_does_not() {
    let env = TestEnv::new("settings");
    let mut app = env.app();
    let ctx = egui::Context::default();

    assert!(!app.settings_open());
    app.open_settings();
    assert!(app.settings_open());
    assert_eq!(app.settings().unwrap().section, SettingsSection::Privacidad);

    // Modificar el borrador (sin guardar).
    {
        let settings = app.settings_mut().expect("borrador abierto");
        settings.draft.privacy.https_upgrade = true;
        settings.draft.privacy.extra_params = vec!["mi_extra".to_string()];
        settings.draft.privacy.referrer_policy = kuruf_engine::ReferrerPolicy::StripAll;
        settings.draft.privacy.disable_webrtc = true;
        settings.draft.filters.trusted_sites = vec!["confiado.test".to_string()];
        settings.draft.lists.auto_update = false;
        settings.draft.lists.update_interval_hours = 12;
        settings.draft.proxy.inject_cosmetics = false;
        settings.draft.general.theme = "kuruf-light".to_string();
        settings.draft.general.locale = "es".to_string();
    }
    // El borrador no toca ni la config activa, ni el escudo, ni el disco.
    assert!(app.config().privacy.strip_tracking_params);
    assert!(app.config().filters.trusted_sites.is_empty());
    assert!(!app.shield().is_trusted("https://confiado.test/"));
    assert!(!env.config_path.exists());
    plain_frame(&mut app, &ctx); // dibujar con el borrador modificado no rompe nada

    // Guardar cambios.
    app.save_settings();
    assert!(!app.settings_open());
    assert!(env.config_path.exists());
    let saved = Config::load(&env.config_path).expect("config guardada");
    assert!(saved.privacy.https_upgrade);
    assert_eq!(saved.privacy.extra_params, vec!["mi_extra".to_string()]);
    assert_eq!(
        saved.privacy.referrer_policy,
        kuruf_engine::ReferrerPolicy::StripAll
    );
    assert!(saved.privacy.disable_webrtc);
    assert_eq!(
        saved.filters.trusted_sites,
        vec!["confiado.test".to_string()]
    );
    assert!(!saved.lists.auto_update);
    assert_eq!(saved.lists.update_interval_hours, 12);
    assert!(!saved.proxy.inject_cosmetics);
    assert_eq!(saved.general.theme, "kuruf-light");
    assert_eq!(app.config(), &saved);
    assert_eq!(app.notice().map(|n| n.kind), Some(NoticeKind::Success));

    // El escudo se reconstruyó con la config nueva.
    assert!(app.shield().is_trusted("https://confiado.test/"));
    let verdict = app.shield().check(&ShieldRequest::get(
        "https://sitio.test/p?mi_extra=1&mi_extra2=2&keep=3",
        None,
        RequestType::Document,
    ));
    assert_eq!(verdict.url, "https://sitio.test/p?mi_extra2=2&keep=3");
    // Y el tema se aplicó al dibujar.
    plain_frame(&mut app, &ctx);
    assert_eq!(ctx.theme(), egui::Theme::Light);

    // Descartar no guarda ni aplica.
    app.open_settings();
    {
        let settings = app.settings_mut().unwrap();
        settings.draft.privacy.enabled = false;
        settings
            .draft
            .filters
            .trusted_sites
            .push("descartado.test".to_string());
        settings.draft.general.theme = "kuruf-dark".to_string();
    }
    app.discard_settings();
    assert!(!app.settings_open());
    assert!(app.config().privacy.enabled);
    assert!(!app
        .config()
        .filters
        .trusted_sites
        .iter()
        .any(|s| s == "descartado.test"));
    assert_eq!(app.config().general.theme, "kuruf-light");
    let reloaded = Config::load(&env.config_path).expect("config guardada");
    assert_eq!(reloaded, saved);
    assert!(!reloaded
        .filters
        .trusted_sites
        .iter()
        .any(|s| s == "descartado.test"));
    assert!(!app.shield().is_trusted("https://descartado.test/"));
}

#[test]
fn settings_invalid_values_are_validated_and_corrected() {
    let env = TestEnv::new("validate");
    let mut app = env.app();
    app.open_settings();
    {
        let settings = app.settings_mut().unwrap();
        settings.draft.proxy.listen = "no-es-una-direccion".to_string();
        settings.draft.lists.update_interval_hours = 0;
        settings.draft.general.theme = "tema-inventado".to_string();
        settings.draft.general.locale = "  ".to_string();
    }
    app.save_settings();
    assert!(!app.settings_open());
    let saved = Config::load(&env.config_path).expect("config guardada");
    assert_eq!(saved.proxy.listen, kuruf_config::DEFAULT_LISTEN);
    assert_eq!(saved.lists.update_interval_hours, 1);
    assert_eq!(saved.general.theme, kuruf_config::DEFAULT_THEME);
    assert_eq!(saved.general.locale, "es");
    assert_eq!(app.notice().map(|n| n.kind), Some(NoticeKind::Warning));
    let notice = app.notice().unwrap().text.clone();
    assert!(notice.contains("Avisos"), "{notice}");
    // No se queda con valores inválidos en memoria.
    assert_eq!(app.config().proxy.listen, kuruf_config::DEFAULT_LISTEN);
}

#[test]
fn settings_save_error_keeps_window_open() {
    let env = TestEnv::new("saveerr");
    let mut app = env.app();
    // Convertir la ruta de config en un directorio hace fallar el guardado.
    fs::create_dir_all(&env.config_path).unwrap();
    app.open_settings();
    app.settings_mut().unwrap().draft.privacy.send_dnt = true;
    app.save_settings();
    assert!(
        app.settings_open(),
        "la ventana sigue abierta si falla el guardado"
    );
    let err = app
        .settings()
        .unwrap()
        .save_error
        .clone()
        .expect("error visible");
    assert!(err.contains("No se pudo guardar"), "{err}");
    assert!(!app.config().privacy.send_dnt, "la config activa no cambia");
}

// ---------------------------------------------------------------------------
// Historial
// ---------------------------------------------------------------------------

#[test]
fn history_records_persists_and_clears() {
    let env = TestEnv::new("history");
    {
        let mut app = env.app();
        assert!(app.history().is_empty());
        app.navigate_active("https://uno.test/");
        app.navigate_active("https://dos.test/a");
        assert_eq!(app.history().len(), 2);
        assert_eq!(app.history()[0].url, "https://dos.test/a");
        assert_eq!(app.history()[0].title, "dos.test/a");
        assert_eq!(app.history()[1].url, "https://uno.test/");
        assert!(app.history()[0].visited_at_unix > 0);
        let history_path = app.history_path().to_path_buf();
        assert_eq!(history_path, env.dir.join("history.json"));
        assert!(history_path.exists(), "history.json debe existir");
        let raw = fs::read_to_string(&history_path).unwrap();
        assert!(raw.contains("https://dos.test/a"));

        // Misma URL otra vez: no duplica, se mueve al principio.
        app.navigate_active("https://uno.test/");
        assert_eq!(app.history().len(), 2);
        assert_eq!(app.history()[0].url, "https://uno.test/");
    }

    // Nueva app con el mismo data_dir carga el historial.
    {
        let mut app = env.app();
        assert_eq!(app.history().len(), 2);
        assert_eq!(app.history()[0].url, "https://uno.test/");
        app.open_history();
        assert!(app.history_open());
        app.clear_history();
        assert!(app.history().is_empty());
        assert!(!env.dir.join("history.json").exists());
    }

    // Persistencia del borrado.
    let app = env.app();
    assert!(app.history().is_empty());
}

#[test]
fn corrupt_history_file_is_tolerated() {
    let env = TestEnv::new("badhistory");
    fs::write(env.dir.join("history.json"), b"esto no es json").unwrap();
    let app = env.app();
    assert!(app.history().is_empty());
}

// ---------------------------------------------------------------------------
// Actualización de listas (hilo + canal, sin red)
// ---------------------------------------------------------------------------

#[test]
fn lists_update_runs_in_background_and_offers_reload() {
    let env = TestEnv::new("listsupdate");
    let mut app = env.app();
    let ctx = egui::Context::default();

    let (gate_tx, gate_rx) = mpsc::channel::<()>();
    app.start_lists_update_with(move || {
        let _ = gate_rx.recv();
        UpdateReport {
            updated: vec!["easylist".to_string()],
            failed: vec![("pgl".to_string(), "HTTP 503".to_string())],
            skipped: vec!["kuruf-internal".to_string()],
        }
    });
    assert!(app.is_updating_lists());
    assert!(app.last_update_report().is_none());

    // Mientras el hilo está bloqueado, la UI se dibuja sin bloquearse ni esperar.
    let start = Instant::now();
    for _ in 0..3 {
        plain_frame(&mut app, &ctx);
        assert!(!app.poll_lists_update());
    }
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "la UI no debe bloquearse"
    );
    assert!(app.is_updating_lists());
    assert!(!app.lists_reload_offered());

    // Soltar el hilo y esperar el informe sondeando (como hace la UI).
    gate_tx.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut arrived = false;
    while Instant::now() < deadline {
        plain_frame(&mut app, &ctx);
        if app.last_update_report().is_some() {
            arrived = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(arrived, "el informe debe llegar por el canal");
    assert!(!app.is_updating_lists());
    let report = app.last_update_report().unwrap();
    assert_eq!(report.updated, vec!["easylist".to_string()]);
    assert_eq!(report.failed.len(), 1);
    assert!(app.lists_reload_offered(), "se ofrece recargar el escudo");
    let notice = app.notice().expect("aviso de resultado");
    assert_eq!(notice.kind, NoticeKind::Warning);
    assert!(
        notice.text.contains("Listas actualizadas (1): easylist"),
        "{}",
        notice.text
    );
    assert!(notice.text.contains("Fallidas (1)"), "{}", notice.text);

    // Recargar el escudo atiende la oferta y no toca la red.
    app.reload_shield().expect("recargar escudo");
    assert!(!app.lists_reload_offered());
    assert!(app.poll_lists_update() == false);

    // Si no hay listas activas, no se lanza ningún hilo ni se toca la red.
    app.open_settings_at(SettingsSection::Listas);
    app.settings_mut().unwrap().draft.lists.enabled.clear();
    app.start_lists_update();
    assert!(!app.is_updating_lists());
    assert!(app
        .notice()
        .is_some_and(|n| n.text.contains("No hay listas activas")));
}

#[test]
fn panicking_update_job_is_reported_as_failure() {
    let env = TestEnv::new("panicupdate");
    let mut app = env.app();
    app.start_lists_update_with(|| panic!("fallo simulado"));
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut arrived = false;
    while Instant::now() < deadline {
        if app.poll_lists_update() {
            arrived = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(arrived);
    assert!(!app.is_updating_lists());
    let report = app.last_update_report().unwrap();
    assert!(report.failed.len() == 1);
    assert!(!app.lists_reload_offered());
}

// ---------------------------------------------------------------------------
// Atajos de teclado y menú
// ---------------------------------------------------------------------------

#[test]
fn keyboard_shortcuts_new_close_and_focus_omnibox() {
    let env = TestEnv::new("shortcuts");
    let mut app = env.app();
    let ctx = egui::Context::default();

    // Ctrl+T → nueva pestaña (con modificadores solo `CTRL`, como algunos backends).
    let input = RawInput {
        events: vec![key_event(Key::T, Modifiers::CTRL, true)],
        ..raw_input(1280.0, 800.0)
    };
    let _ = frame(&mut app, &ctx, input);
    assert_eq!(app.tabs().len(), 2);

    // Ctrl+L → enfoca la omnibox de la pestaña activa.
    let active_id = app.active_tab().unwrap().id;
    let input = RawInput {
        events: vec![key_event(
            Key::L,
            Modifiers::CTRL | Modifiers::COMMAND,
            true,
        )],
        ..raw_input(1280.0, 800.0)
    };
    let _ = frame(&mut app, &ctx, input);
    let omnibox_id = egui::Id::unique(("kuruf_omnibox", active_id));
    assert!(
        ctx.memory(|memory| memory.has_focus(omnibox_id)),
        "la omnibox debería tener el foco tras Ctrl+L"
    );
    plain_frame(&mut app, &ctx);

    // Ctrl+W → cierra la pestaña activa.
    let input = RawInput {
        events: vec![key_event(
            Key::W,
            Modifiers::CTRL | Modifiers::COMMAND,
            true,
        )],
        ..raw_input(1280.0, 800.0)
    };
    let _ = frame(&mut app, &ctx, input);
    assert_eq!(app.tabs().len(), 1);

    // Ctrl+W con una sola pestaña deja una nueva «Nueva pestaña».
    let input = RawInput {
        events: vec![key_event(Key::W, Modifiers::COMMAND, true)],
        ..raw_input(1280.0, 800.0)
    };
    let _ = frame(&mut app, &ctx, input);
    assert_eq!(app.tabs().len(), 1);
    assert!(app.active_tab().unwrap().is_new_tab());
}

#[test]
fn history_about_and_menu_render() {
    let env = TestEnv::new("windows");
    let mut app = env.app();
    let ctx = egui::Context::default();
    app.navigate_active("https://a.test/");
    app.navigate_active("https://b.test/");
    app.open_history();
    plain_frame(&mut app, &ctx);
    assert!(app.history_open());
    app.open_about();
    plain_frame(&mut app, &ctx);
    assert!(app.about_open());
    app.toggle_menu();
    plain_frame(&mut app, &ctx);
    // Abrir ajustes desde el menú cierra el menú.
    app.open_settings_at(SettingsSection::Listas);
    assert!(!app.menu_open());
    assert_eq!(app.settings().unwrap().section, SettingsSection::Listas);
    plain_frame(&mut app, &ctx);
}

#[test]
fn new_loads_toml_and_reports_errors() {
    let env = TestEnv::new("newtoml");
    // Sin archivo: defaults (con data_dir del entorno, así que usamos TOML propio).
    let toml = format!(
        "[storage]\ndata_dir = {:?}\n\n[general]\ntheme = \"kuruf-light\"\n",
        env.dir.to_string_lossy()
    );
    fs::write(&env.config_path, toml).unwrap();
    let app = KurufApp::new(Some(env.config_path.clone())).expect("cargar config");
    assert_eq!(app.config().general.theme, "kuruf-light");
    assert!(app.tabs().len() == 1);

    // TOML corrupto → Err con mensaje.
    fs::write(&env.config_path, "esto no es toml = [").unwrap();
    let err = KurufApp::new(Some(env.config_path.clone())).expect_err("debe fallar");
    assert!(err.contains("configuración"), "{err}");

    // Ruta vacía → Err.
    assert!(KurufApp::from_config(env.config(), PathBuf::new()).is_err());
}
