// SPDX-License-Identifier: GPL-3.0-or-later
//! Dibujo de la interfaz de Kürüf con `egui`.
//!
//! Cada submódulo dibuja una zona (`chrome`: pestañas compactas, barra con omnibox
//! en píldora, menú y estado; `newtab` con aurora; `preview`; `shield_panel`;
//! `settings_window`; `history_window`; `about_window`; `bookmarks_window`). El
//! dibujo es «puro»: solo lee el estado de [`KurufApp`] y emite
//! [`Action`], que se aplican justo después de cada zona para evitar préstamos
//! conflictivos y mantener el estado lógico testeable sin ventana.

use eframe::egui::{self, FontId, Sense, Ui, Vec2};

use crate::theme::Palette;
use crate::widgets::{fit_text, icon_button, paint_icon, Icon};
use crate::{KurufApp, NoticeKind, SettingsSection, TabContent};

mod about_window;
mod bookmarks_window;
mod chrome;
mod history_window;
mod newtab;
mod preview;
mod settings_window;
mod shield_panel;

/// Acción emitida por la interfaz y aplicada por [`KurufApp`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    /// Activar la pestaña indicada.
    SelectTab(usize),
    /// Cerrar la pestaña indicada.
    CloseTab(usize),
    /// Abrir una pestaña nueva.
    NewTab,
    /// Atrás en la pestaña activa.
    Back,
    /// Adelante en la pestaña activa.
    Forward,
    /// Recargar la pestaña activa.
    Reload,
    /// Ir a la página de nueva pestaña.
    Home,
    /// Navegar la pestaña activa como si se hubiera escrito en la omnibox.
    Navigate(String),
    /// Abrir o cerrar el panel del escudo.
    ToggleShieldPanel,
    /// Abrir Ajustes en una sección.
    OpenSettings(SettingsSection),
    /// Abrir el historial.
    OpenHistory,
    /// Abrir «Acerca de».
    OpenAbout,
    /// Cerrar el menú principal.
    CloseMenu,
    /// Cerrar la ventana de historial.
    CloseHistory,
    /// Cerrar la ventana «Acerca de».
    CloseAbout,
    /// Abrir la ventana de marcadores locales.
    OpenBookmarks,
    /// Cerrar la ventana de marcadores.
    CloseBookmarks,
    /// Marcar o desmarcar un sitio de confianza.
    SetTrusted { site: String, trusted: bool },
    /// Releer listas cacheadas y reconstruir el escudo.
    ReloadShield,
    /// Reiniciar los contadores del escudo.
    ResetStats,
    /// Aplicar el texto del editor de reglas dinámicas.
    ApplyDynamicRules(String),
    /// Guardar el borrador de ajustes.
    SaveSettings,
    /// Descartar el borrador de ajustes.
    DiscardSettings,
    /// Lanzar la actualización de listas en un hilo.
    StartListsUpdate,
    /// Evaluar los rastreadores de prueba en la página actual.
    RunBlockTests,
    /// Borrar el historial.
    ClearHistory,
    /// Cerrar el aviso visible.
    DismissNotice,
}

/// Aplica las acciones pendientes en orden.
fn apply_actions(app: &mut KurufApp, actions: &mut Vec<Action>) {
    for action in actions.drain(..) {
        app.apply_action(action);
    }
}

/// Punto de entrada del dibujo: construye todos los paneles y ventanas.
pub(crate) fn render_app(app: &mut KurufApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();

    // 1. Sondeo no bloqueante de la actualización de listas en segundo plano.
    app.poll_lists_update();
    if app.lists_update.is_updating() {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }

    // 2. Tema (barato e idempotente; también aplica en contextos sin ventana).
    let dark = crate::theme::apply(&ctx, &app.config.general.theme);
    let pal = Palette::new(dark);

    // 3. Atajos de teclado (Ctrl+T, Ctrl+W, Ctrl+L, Ctrl+R).
    chrome::handle_shortcuts(app, &ctx);

    let mut actions: Vec<Action> = Vec::new();

    // 4. Tira de pestañas, barra de herramientas y barra de estado.
    egui::Panel::top("kuruf_tabs")
        .frame(
            egui::Frame::new()
                .fill(pal.bg_deep)
                .inner_margin(egui::Margin {
                    left: 10,
                    right: 10,
                    top: 6,
                    bottom: 0,
                }),
        )
        .show(ui, |ui| chrome::tabs_bar(app, ui, &pal, &mut actions));

    egui::Panel::top("kuruf_toolbar")
        .frame(
            egui::Frame::new()
                .fill(pal.bg_panel)
                .inner_margin(egui::Margin::symmetric(10, 8)),
        )
        .show(ui, |ui| chrome::toolbar(app, ui, &pal, &mut actions));

    egui::Panel::bottom("kuruf_status")
        .frame(
            egui::Frame::new()
                .fill(pal.bg_panel)
                .inner_margin(egui::Margin::symmetric(12, 4)),
        )
        .show(ui, |ui| chrome::status_bar(app, ui, &pal, &mut actions));

    apply_actions(app, &mut actions);

    // 5. Panel lateral derecho del escudo.
    if app.shield_panel_open {
        egui::Panel::right("kuruf_shield_panel")
            .resizable(true)
            .default_size(348.0)
            .size_range(egui::Rangef::new(296.0, 480.0))
            .show_separator_line(true)
            .frame(egui::Frame::new().fill(pal.bg_panel))
            .show(ui, |ui| shield_panel::panel(app, ui, &pal, &mut actions));
        apply_actions(app, &mut actions);
    }

    // 6. Contenido de la pestaña activa (en el fork: WebContents de Chromium).
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(pal.bg))
        .show(ui, |ui| {
            content(app, ui, &pal, &mut actions);
        });
    apply_actions(app, &mut actions);

    // 7. Menú principal y ventanas flotantes.
    chrome::menu_popup(app, &ctx, &pal, &mut actions);
    settings_window::window(app, &ctx, &pal, &mut actions);
    history_window::window(app, &ctx, &pal, &mut actions);
    about_window::window(app, &ctx, &pal, &mut actions);
    bookmarks_window::window(app, &ctx, &pal, &mut actions);
    apply_actions(app, &mut actions);
}

/// Zona central: fondo (aurora en nueva pestaña) + banner de aviso + página activa.
fn content(app: &mut KurufApp, ui: &mut Ui, pal: &Palette, actions: &mut Vec<Action>) {
    let is_new_tab = app
        .tabs
        .get(app.active)
        .map(|tab| matches!(tab.content, TabContent::NewTab))
        .unwrap_or(true);
    if is_new_tab {
        newtab::paint_background(ui, pal);
    }
    notice_banner(app, ui, pal, actions);
    if is_new_tab {
        newtab::page(app, ui, pal, actions);
    } else {
        preview::page(app, ui, pal, actions);
    }
}

/// Banner de aviso en la parte superior del contenido (descartable).
fn notice_banner(app: &mut KurufApp, ui: &mut Ui, pal: &Palette, actions: &mut Vec<Action>) {
    let Some(notice) = app.notice.clone() else {
        return;
    };
    let (fg, bg, icon) = match notice.kind {
        NoticeKind::Info => (pal.accent, pal.accent_soft, Icon::Info),
        NoticeKind::Success => (pal.success, pal.success_soft, Icon::Check),
        NoticeKind::Warning => (pal.warning, pal.warning_soft, Icon::Warning),
        NoticeKind::Error => (pal.danger, pal.danger_soft, Icon::Warning),
    };
    let avail_w = ui.available_width();
    egui::Frame::new()
        .fill(bg)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(12, 6))
        .outer_margin(egui::Margin {
            left: 14,
            right: 14,
            top: 10,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                paint_icon(ui.painter(), icon_rect, icon, fg);
                ui.add_space(2.0);
                let max_text = (avail_w - 110.0).max(80.0);
                let shown = fit_text(ui, &notice.text, &FontId::proportional(13.0), max_text);
                ui.label(egui::RichText::new(shown).size(13.0).color(pal.text))
                    .on_hover_text(&notice.text);
                if icon_button(ui, Icon::Close, 22.0, false, true, "Cerrar aviso").clicked() {
                    actions.push(Action::DismissNotice);
                }
            });
        });
}

/// Columna centrada de ancho máximo `max_width` dentro de un `ScrollArea` vertical.
///
/// Devuelve el ancho real de la columna. Se usa en la página de nueva pestaña y en
/// la vista previa para que el diseño sea legible tanto en 1280×800 como en 900×600.
pub(crate) fn centered_scroll<R>(
    ui: &mut Ui,
    id_salt: &str,
    max_width: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    egui::ScrollArea::vertical()
        .id_salt(id_salt)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let avail = ui.available_width();
            let col_w = (avail - 32.0).clamp(240.0, max_width);
            let pad = ((avail - col_w) * 0.5).max(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(pad);
                let result = ui
                    .vertical(|ui| {
                        ui.set_width(col_w);
                        add(ui)
                    })
                    .inner;
                ui.add_space(pad);
                result
            })
            .inner
        })
        .inner
}

/// Encabezado grande de sección con subtítulo (para ajustes y páginas).
pub(crate) fn page_heading(ui: &mut Ui, title: &str, subtitle: &str, pal: &Palette) {
    ui.label(
        egui::RichText::new(title)
            .size(21.0)
            .strong()
            .color(pal.text),
    );
    if !subtitle.is_empty() {
        ui.add(
            egui::Label::new(
                egui::RichText::new(subtitle)
                    .size(12.5)
                    .color(pal.text_muted),
            )
            .wrap(),
        );
    }
    ui.add_space(8.0);
}

/// Fila de icono + texto auxiliar usada en notas y avisos.
pub(crate) fn icon_note(ui: &mut Ui, icon: Icon, color: egui::Color32, text: &str, pal: &Palette) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        paint_icon(ui.painter(), rect, icon, color);
        ui.add_space(2.0);
        ui.add(egui::Label::new(egui::RichText::new(text).size(12.0).color(pal.text_muted)).wrap());
    });
}

/// Bloque de código monoespaciado con fondo y borde.
pub(crate) fn code_block(ui: &mut Ui, pal: &Palette, code: &str, max_height: f32) {
    egui::Frame::new()
        .fill(pal.code_bg)
        .stroke(egui::Stroke::new(1.0, pal.border))
        .corner_radius(8)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical()
                .max_height(max_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(code)
                                .monospace()
                                .size(11.5)
                                .color(pal.text),
                        )
                        .wrap()
                        .selectable(true),
                    );
                });
        });
}
