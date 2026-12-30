// SPDX-License-Identifier: GPL-3.0-or-later
//! Vista previa de página (modo standalone): «Kürüf Shell · vista previa».
//!
//! Muestra la URL, su estado de confianza y el plan real que devuelve
//! [`kuruf_engine::Shield::page_injection`] (contadores cosméticos, bytes de CSS/JS),
//! además de «Probar bloqueo» contra tres rastreadores conocidos. No simula navegar
//! por Internet ni descarga nada: el render web real lo aportará el `WebContents` de
//! Chromium en el fork.

use eframe::egui::{self, Margin, Sense, Stroke, Ui, Vec2};

use crate::omnibox::{is_http_url, is_https_url};
use crate::tabs::BlockTestResult;
use crate::theme::Palette;
use crate::widgets::{
    badge, card, format_bytes, format_count, primary_button, section_title, Icon,
};
use crate::KurufApp;

use super::{code_block, Action};

/// Dibuja la vista previa de la pestaña activa.
pub(crate) fn page(app: &mut KurufApp, ui: &mut Ui, pal: &Palette, actions: &mut Vec<Action>) {
    let Some(preview) = app.tabs.get(app.active).and_then(|tab| tab.preview()) else {
        return;
    };
    let summary = preview.summary;
    let url = preview.url.as_str();
    let trusted_config = app.shield.is_trusted(url);
    let filters_enabled = app.shield.filters_enabled();
    let dynamic_count = app.shield.dynamic_rules().len();
    let html_count = summary.html.max(preview.injection.html_filters.len());
    let is_trusted_now = preview.summary.trusted || trusted_config;

    super::centered_scroll(ui, "kuruf_preview_scroll", 920.0, |ui| {
        ui.add_space(14.0);

        // --- Cabecera: marca de shell + estado -------------------------------
        ui.horizontal_wrapped(|ui| {
            badge(
                ui,
                "Kürüf Shell · vista previa",
                pal.accent,
                pal.accent_soft,
            );
            if !filters_enabled {
                badge(ui, "Filtrado en pausa", pal.warning, pal.warning_soft);
            } else if is_trusted_now {
                badge(ui, "Sitio de confianza", pal.success, pal.success_soft);
            } else {
                badge(ui, "Protegido por el escudo", pal.accent, pal.accent_soft);
            }
        });
        ui.add_space(10.0);

        // --- Tarjeta de dirección --------------------------------------------
        card(ui, pal, pal.bg_card, |ui| {
            section_title(ui, "Dirección");
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(url)
                        .monospace()
                        .size(14.0)
                        .color(pal.text),
                )
                .wrap()
                .selectable(true),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(host) = &preview.host {
                    badge(ui, host, pal.text, pal.bg_card_hover);
                }
                if is_https_url(url) {
                    badge(
                        ui,
                        "https · conexión cifrada",
                        pal.success,
                        pal.success_soft,
                    );
                } else if is_http_url(url) {
                    badge(ui, "http · sin cifrar", pal.warning, pal.warning_soft);
                } else {
                    badge(ui, "esquema sin http(s)", pal.warning, pal.warning_soft);
                }
            });
        });
        ui.add_space(14.0);

        // --- Métricas del plan de inyección ----------------------------------
        section_title(ui, "Lo que el escudo inyectaría en esta página");
        ui.add_space(6.0);
        let width = ui.available_width();
        let gap = 10.0;
        let cols: usize = if width >= 720.0 { 4 } else { 2 };
        let tile_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let tiles: [(&str, String); 8] = [
            ("Selectores CSS", format_count(summary.hide)),
            ("Procedurales", format_count(summary.procedural)),
            ("Scriptlets", format_count(summary.scriptlets)),
            ("Filtros HTML", format_count(html_count)),
            ("CSS a inyectar", format_bytes(summary.css_bytes)),
            ("JS a inyectar", format_bytes(summary.js_bytes)),
            ("Excepciones aplicadas", format_count(summary.exceptions)),
            ("Reglas dinámicas", format_count(dynamic_count)),
        ];
        // Filas explícitas de `cols` tarjetas: el ancho de cada fila queda garantizado.
        for (row_index, row) in tiles.chunks(cols).enumerate() {
            if row_index > 0 {
                ui.add_space(gap);
            }
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.horizontal(|ui| {
                    for (label, value) in row {
                        stat_tile(ui, tile_w, value, label, pal);
                    }
                });
            });
        }

        if is_trusted_now {
            ui.add_space(8.0);
            card(ui, pal, pal.success_soft, |ui| {
                super::icon_note(
                    ui,
                    Icon::Shield,
                    pal.success,
                    if filters_enabled {
                        "Sitio de confianza: no se inyecta CSS cosmético ni scriptlets en esta página; solo el JS de endurecimiento de privacidad si está activo."
                    } else {
                        "El filtrado está en pausa: no se inyecta CSS cosmético ni scriptlets; solo el JS de endurecimiento de privacidad si está activo."
                    },
                    pal,
                );
            });
        }
        ui.add_space(14.0);

        // --- Probar bloqueo ---------------------------------------------------
        card(ui, pal, pal.bg_card, |ui| {
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                crate::widgets::paint_icon(ui.painter(), icon_rect, Icon::Shield, pal.accent);
                ui.label(
                    egui::RichText::new("Probar bloqueo")
                        .size(15.5)
                        .strong()
                        .color(pal.text),
                );
            });
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "Evalúa tres rastreadores conocidos contra el escudo real usando esta página como origen. No se hace ninguna petición de red.",
                    )
                    .size(12.5)
                    .color(pal.text_muted),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            if primary_button(ui, "Probar bloqueo", pal).clicked() {
                actions.push(Action::RunBlockTests);
            }
            if let Some(results) = &preview.block_tests {
                ui.add_space(10.0);
                for result in results {
                    block_result_row(ui, result, pal);
                    ui.add_space(6.0);
                }
            }
        });
        ui.add_space(14.0);

        // --- Plan de inyección (CSS/JS reales) --------------------------------
        card(ui, pal, pal.bg_card, |ui| {
            egui::CollapsingHeader::new(
                egui::RichText::new("Ver el CSS y el JS que se inyectarían")
                    .size(13.5)
                    .strong()
                    .color(pal.text),
            )
            .id_salt("kuruf_injection_plan")
            .default_open(false)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "CSS cosmético · {} bytes",
                        format_count(preview.injection.css.len())
                    ))
                    .size(12.5)
                    .strong()
                    .color(pal.text),
                );
                ui.add_space(4.0);
                if preview.injection.css.is_empty() {
                    ui.label(
                        egui::RichText::new("Sin CSS cosmético para esta página.")
                            .size(12.0)
                            .color(pal.text_muted),
                    );
                } else {
                    code_block(ui, pal, &preview.injection.css, 160.0);
                }
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(format!(
                        "JS de página (hardening + procedurales + scriptlets) · {} bytes",
                        format_count(preview.injection.js.len())
                    ))
                    .size(12.5)
                    .strong()
                    .color(pal.text),
                );
                ui.add_space(4.0);
                if preview.injection.js.is_empty() {
                    ui.label(
                        egui::RichText::new("Sin JS para esta página.")
                            .size(12.0)
                            .color(pal.text_muted),
                    );
                } else {
                    code_block(ui, pal, &preview.injection.js, 180.0);
                }
                if !preview.injection.html_filters.is_empty() {
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "Filtros HTML activos ({})",
                            preview.injection.html_filters.len()
                        ))
                        .size(12.5)
                        .strong()
                        .color(pal.text),
                    );
                    for filter in &preview.injection.html_filters {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&filter.selector)
                                    .monospace()
                                    .size(11.5)
                                    .color(pal.text_muted),
                            )
                            .wrap(),
                        );
                    }
                }
            });
        });
        ui.add_space(12.0);

        // --- Nota honesta -----------------------------------------------------
        egui::Frame::new()
            .fill(pal.accent_ghost)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(12)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                super::icon_note(
                    ui,
                    Icon::Info,
                    pal.accent,
                    "El render de páginas web (HTML, imágenes, vídeo) lo aporta el núcleo Chromium del fork de Kürüf en la fase de integración. Esta vista previa no descarga ni muestra contenido remoto: solo enseña lo que el escudo inyectaría. No se ha realizado ninguna petición de red.",
                    pal,
                );
            });
        ui.add_space(16.0);
    });
}

/// Tarjeta de métrica: valor grande + etiqueta.
fn stat_tile(ui: &mut Ui, width: f32, value: &str, label: &str, pal: &Palette) {
    egui::Frame::new()
        .fill(pal.bg_card)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width((width - 26.0).max(80.0));
            ui.set_min_height(44.0);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(value)
                        .size(22.0)
                        .strong()
                        .color(pal.text),
                );
                ui.add(
                    egui::Label::new(egui::RichText::new(label).size(11.5).color(pal.text_muted))
                        .truncate(),
                );
            });
        });
}

/// Fila con el resultado de una prueba de bloqueo.
fn block_result_row(ui: &mut Ui, result: &BlockTestResult, pal: &Palette) {
    use kuruf_engine::VerdictAction;
    let (tag, fg, bg) = match result.action {
        VerdictAction::Block => ("Bloqueado", pal.danger, pal.danger_soft),
        VerdictAction::Redirect => ("Redirigido", pal.warning, pal.warning_soft),
        VerdictAction::Allow => ("Permitido", pal.success, pal.success_soft),
    };
    egui::Frame::new()
        .fill(pal.bg_input)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(9)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                badge(ui, tag, fg, bg);
                ui.label(
                    egui::RichText::new(&result.label)
                        .size(13.0)
                        .strong()
                        .color(pal.text),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&result.url)
                            .monospace()
                            .size(11.5)
                            .color(pal.text_muted),
                    )
                    .truncate(),
                );
            });
            let detail = if result.allowed() {
                match &result.filter {
                    Some(filter) => format!("Sin bloqueo · filtro coincidente: {filter}"),
                    None => "Sin bloqueo · ningún filtro coincidió".to_string(),
                }
            } else {
                let cause = result
                    .blocked_by
                    .clone()
                    .or_else(|| result.filter.clone())
                    .unwrap_or_else(|| "filtro del escudo".to_string());
                match &result.redirect {
                    Some(token) => {
                        format!("Bloqueado y redirigido al recurso neutro «{token}» · {cause}")
                    }
                    None => format!("Bloqueado por: {cause}"),
                }
            };
            ui.add(
                egui::Label::new(egui::RichText::new(detail).size(11.5).color(pal.text_muted))
                    .wrap(),
            );
        });
}
