// SPDX-License-Identifier: GPL-3.0-or-later
//! Panel lateral del escudo, de estilo moderno: cabecera del sitio con interruptor
//! de confianza, contadores de inyección en tarjetas, listas activas, editor de la
//! matriz dinámica y estadísticas del proceso.

use std::sync::Arc;

use eframe::egui::{self, vec2, Layout, Margin, RichText, Stroke, Ui};

use crate::omnibox::{host_in_sites, truncate_chars};
use crate::tabs::{shield_overview, InjectionSummary};
use crate::theme::Palette;
use crate::widgets::{
    badge, format_bytes, format_count, icon_button, paint_shield, primary_button, secondary_button,
    section_title, switch, Icon,
};
use crate::{KurufApp, SiteStatus};

use super::Action;

/// Dibuja el panel del escudo.
pub(crate) fn panel(app: &mut KurufApp, ui: &mut Ui, pal: &Palette, actions: &mut Vec<Action>) {
    let shield = Arc::clone(&app.shield);
    let status = app.active_site_status();
    let (host, url, summary) = match app.tabs.get(app.active).and_then(|tab| tab.preview()) {
        Some(preview) => (
            preview.host.clone(),
            Some(preview.url.clone()),
            Some(preview.summary),
        ),
        None => (None, None, None),
    };
    let trust_in_config = host
        .as_deref()
        .map(|h| host_in_sites(h, &app.config.filters.trusted_sites))
        .unwrap_or(false);
    let overview = shield_overview(&shield);
    let engine = shield.engine_stats();
    let stats = shield.stats();
    let rules: Vec<String> = shield
        .dynamic_rules()
        .iter()
        .map(|rule| rule.to_string())
        .collect();
    let lists: Vec<(String, usize, usize, usize, usize)> = engine
        .lists
        .iter()
        .map(|list| {
            let title = app
                .catalog
                .entry(&list.list_id)
                .map(|entry| entry.title.clone())
                .unwrap_or_else(|| list.list_id.clone());
            (
                title,
                list.network,
                list.cosmetic,
                list.scriptlets,
                list.lines,
            )
        })
        .collect();
    let filters_enabled = shield.filters_enabled();
    let dynamic_rules_text = &mut app.dynamic_rules_text;

    egui::Frame::new()
        .inner_margin(Margin {
            left: 14,
            right: 14,
            top: 12,
            bottom: 8,
        })
        .show(ui, |ui| {
            // --- Cabecera -----------------------------------------------------
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(vec2(30.0, 30.0), egui::Sense::hover());
                let color = if filters_enabled { pal.accent } else { pal.warning };
                let soft = if filters_enabled {
                    pal.accent_soft
                } else {
                    pal.warning_soft
                };
                ui.painter().circle_filled(icon_rect.center(), 15.0, soft);
                if filters_enabled {
                    paint_shield(
                        ui.painter(),
                        icon_rect.center(),
                        8.0,
                        Some(color),
                        None,
                        Some(pal.bg_panel),
                    );
                } else {
                    paint_shield(
                        ui.painter(),
                        icon_rect.center(),
                        8.0,
                        None,
                        Some((color, 1.8)),
                        None,
                    );
                }
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Escudo de Kürüf").size(16.0).strong().color(pal.text));
                    ui.label(
                        RichText::new("Protección en tiempo real")
                            .size(11.0)
                            .color(pal.text_muted),
                    );
                });
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, Icon::Close, 28.0, false, true, "Cerrar panel del escudo")
                        .clicked()
                    {
                        actions.push(Action::ToggleShieldPanel);
                    }
                });
            });
            ui.add_space(8.0);

            egui::ScrollArea::vertical()
                .id_salt("kuruf_shield_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());

                    // --- 1. Sitio actual --------------------------------------
                    panel_card(ui, pal, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
                            crate::widgets::paint_icon(ui.painter(), r, Icon::Globe, pal.text_muted);
                            section_title(ui, "Sitio actual");
                        });
                        ui.add_space(4.0);
                        if let Some(host) = &host {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(host).size(18.0).strong().color(pal.text),
                                )
                                .truncate(),
                            );
                            if let Some(url) = &url {
                                let shown = truncate_chars(url, 78);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(shown)
                                            .monospace()
                                            .size(11.5)
                                            .color(pal.text_muted),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(url);
                            }
                            ui.add_space(6.0);
                            let (tag, fg, bg) = match status {
                                SiteStatus::Trusted => ("De confianza", pal.success, pal.success_soft),
                                SiteStatus::Paused => ("Filtrado en pausa", pal.warning, pal.warning_soft),
                                _ => ("Protegido por el escudo", pal.accent, pal.accent_soft),
                            };
                            badge(ui, tag, fg, bg);
                            if status == SiteStatus::Trusted && !trust_in_config {
                                ui.add_space(4.0);
                                small_note(
                                    ui,
                                    pal,
                                    "La excepción viene de un filtro @@…$document de una lista, no de la lista de sitios de confianza.",
                                );
                            }
                            ui.add_space(10.0);
                            let mut trusted_toggle = trust_in_config;
                            let switch_response = egui::Frame::new()
                                .fill(pal.bg_input)
                                .stroke(Stroke::new(1.0, pal.border))
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let response =
                                            switch(ui, &mut trusted_toggle, filters_enabled);
                                        ui.add_space(2.0);
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new("Sitio de confianza")
                                                    .size(13.0)
                                                    .strong()
                                                    .color(pal.text),
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(
                                                        "No filtrar en este dominio ni en sus subdominios. Se guarda en la configuración y se reconstruye el escudo.",
                                                    )
                                                    .size(11.5)
                                                    .color(pal.text_muted),
                                                )
                                                .wrap(),
                                            );
                                        });
                                        response
                                    })
                                    .inner
                                })
                                .inner;
                            if switch_response.changed() {
                                actions.push(Action::SetTrusted {
                                    site: host.clone(),
                                    trusted: trusted_toggle,
                                });
                            }
                            if !filters_enabled {
                                ui.add_space(4.0);
                                small_note(
                                    ui,
                                    pal,
                                    "El filtrado está desactivado globalmente; el sitio de confianza no tendrá efecto hasta reactivarlo.",
                                );
                            }
                        } else {
                            ui.label(
                                RichText::new("Nueva pestaña: aún no hay un sitio abierto.")
                                    .size(12.5)
                                    .color(pal.text_muted),
                            );
                            ui.add_space(2.0);
                            small_note(
                                ui,
                                pal,
                                "Navega a una dirección para ver aquí su estado de confianza y las reglas que se le aplican.",
                            );
                        }
                    });

                    // --- 2. Inyección en esta página --------------------------
                    ui.add_space(12.0);
                    section_title(ui, "Inyección en esta página");
                    ui.add_space(5.0);
                    if let Some(summary) = summary {
                        injection_tiles(ui, &summary, pal);
                    } else {
                        small_note(
                            ui,
                            pal,
                            "Abre una página para ver el plan de inyección del escudo.",
                        );
                    }

                    // --- 3. Listas activas ------------------------------------
                    ui.add_space(12.0);
                    section_title(ui, "Listas activas");
                    ui.add_space(5.0);
                    if lists.is_empty() {
                        small_note(
                            ui,
                            pal,
                            "No hay listas cargadas en el motor (filtrado en pausa o sin caché).",
                        );
                    } else {
                        for (title, network, cosmetic, scriptlets, lines) in &lists {
                            egui::Frame::new()
                                .fill(pal.bg_card)
                                .stroke(Stroke::new(1.0, pal.border))
                                .corner_radius(11)
                                .inner_margin(Margin::symmetric(11, 8))
                                .outer_margin(Margin {
                                    left: 0,
                                    right: 0,
                                    top: 0,
                                    bottom: 5,
                                })
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new(title).size(12.5).strong().color(pal.text),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!(
                                                "{} reglas de red · {} cosméticas · {} scriptlets · {} líneas",
                                                format_count(*network),
                                                format_count(*cosmetic),
                                                format_count(*scriptlets),
                                                format_count(*lines)
                                            ))
                                            .size(11.0)
                                            .color(pal.text_muted),
                                        )
                                        .wrap(),
                                    );
                                });
                        }
                    }
                    ui.add_space(2.0);
                    small_note(
                        ui,
                        pal,
                        &format!(
                            "{} · {} reglas de red · {} filtros cosméticos · {} scriptlets.",
                            crate::widgets::count_phrase(
                                overview.lists_loaded,
                                "lista",
                                "listas"
                            ),
                            format_count(overview.network_filters),
                            format_count(overview.cosmetic_filters),
                            format_count(overview.scriptlet_filters)
                        ),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if secondary_button(ui, "Recargar escudo", pal)
                            .on_hover_text("Relee las listas cacheadas en disco y reconstruye el escudo (sin red)")
                            .clicked()
                        {
                            actions.push(Action::ReloadShield);
                        }
                        if secondary_button(ui, "Actualizar listas…", pal)
                            .on_hover_text("Abre Ajustes → Listas para descargar las listas activas")
                            .clicked()
                        {
                            actions.push(Action::OpenSettings(crate::SettingsSection::Listas));
                        }
                    });

                    // --- 4. Reglas dinámicas (matriz) -------------------------
                    ui.add_space(12.0);
                    section_title(ui, "Reglas dinámicas (matriz)");
                    ui.add_space(2.0);
                    small_note(
                        ui,
                        pal,
                        "Una por línea: origen destino tipo acción (p. ej. ads.example * * block). Los comentarios (! o #) y líneas vacías se ignoran y no se guardan.",
                    );
                    ui.add_space(6.0);
                    ui.add(
                        egui::TextEdit::multiline(dynamic_rules_text)
                            .code_editor()
                            .desired_rows(5)
                            .desired_width(f32::INFINITY)
                            .hint_text("ads.example * * block")
                            .text_color(pal.text)
                            .frame(
                                egui::Frame::new()
                                    .fill(pal.bg_input)
                                    .stroke(Stroke::new(1.0, pal.border))
                                    .corner_radius(10)
                                    .inner_margin(Margin::same(9)),
                            ),
                    );
                    ui.add_space(7.0);
                    ui.horizontal(|ui| {
                        if primary_button(ui, "Aplicar", pal).clicked() {
                            actions.push(Action::ApplyDynamicRules(dynamic_rules_text.clone()));
                        }
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!("{} activas en la matriz", rules.len()))
                                .size(12.0)
                                .color(pal.text_muted),
                        );
                    });
                    if !rules.is_empty() {
                        ui.add_space(5.0);
                        for rule in rules.iter().take(6) {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("· {rule}"))
                                        .monospace()
                                        .size(11.5)
                                        .color(pal.text_muted),
                                )
                                .truncate(),
                            );
                        }
                        if rules.len() > 6 {
                            small_note(ui, pal, &format!("… y {} reglas más", rules.len() - 6));
                        }
                    }

                    // --- 5. Estadísticas del proceso --------------------------
                    ui.add_space(12.0);
                    section_title(ui, "Estadísticas del proceso");
                    ui.add_space(5.0);
                    let tiles = [
                        ("Peticiones evaluadas", format_count(stats.requests_total as usize)),
                        ("Bloqueadas", format_count(stats.blocked_total as usize)),
                        ("Redirigidas", format_count(stats.redirected_total as usize)),
                        ("Modificadas", format_count(stats.modified_total as usize)),
                        ("Páginas analizadas", format_count(stats.pages_total as usize)),
                        (
                            "Ancho de banda ahorrado (estimado)",
                            crate::widgets::format_bytes(
                                stats.blocked_total.saturating_mul(60_000) as usize,
                            ),
                        ),
                    ];
                    let gap = 8.0;
                    let tile_w = ((ui.available_width() - gap) / 2.0).floor();
                    for row in tiles.chunks(2) {
                        ui.scope(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            ui.horizontal(|ui| {
                                for (label, value) in row {
                                    stat_tile(ui, tile_w, value, label, pal);
                                }
                            });
                        });
                        ui.add_space(gap);
                    }
                    if !stats.blocks_by_list.is_empty() {
                        ui.label(
                            RichText::new("Bloqueos por lista")
                                .size(12.0)
                                .strong()
                                .color(pal.text),
                        );
                        for (list_id, count) in &stats.blocks_by_list {
                            ui.label(
                                RichText::new(format!(
                                    "· {list_id}: {}",
                                    format_count(*count as usize)
                                ))
                                .size(11.5)
                                .color(pal.text_muted),
                            );
                        }
                        ui.add_space(4.0);
                    }
                    small_note(
                        ui,
                        pal,
                        "En modo standalone estas cifras solo cuentan lo evaluado desde esta interfaz (por ejemplo, «Probar bloqueo»). En modo proxy las cifras las lleva el proceso que enruta el tráfico.",
                    );
                    ui.add_space(6.0);
                    if secondary_button(ui, "Reiniciar contadores", pal).clicked() {
                        actions.push(Action::ResetStats);
                    }
                    ui.add_space(14.0);
                });
        });
}

/// Tarjeta de sección del panel (fondo superficie, borde y esquinas redondeadas).
fn panel_card(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(pal.bg_card)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(14)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Contadores de inyección en tarjetas pequeñas (2 columnas).
fn injection_tiles(ui: &mut Ui, summary: &InjectionSummary, pal: &Palette) {
    let tiles = [
        ("Selectores", format_count(summary.hide)),
        ("Procedurales", format_count(summary.procedural)),
        ("Scriptlets", format_count(summary.scriptlets)),
        ("HTML", format_count(summary.html)),
        ("CSS", format_bytes(summary.css_bytes)),
        ("JS", format_bytes(summary.js_bytes)),
    ];
    let gap = 8.0;
    let tile_w = ((ui.available_width() - gap) / 2.0).floor();
    for row in tiles.chunks(2) {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.horizontal(|ui| {
                for (label, value) in row {
                    stat_tile(ui, tile_w, value, label, pal);
                }
            });
        });
        ui.add_space(gap);
    }
    if summary.exceptions > 0 {
        small_note(
            ui,
            pal,
            &format!(
                "{} excepción(es) cosmética(s) aplicada(s).",
                summary.exceptions
            ),
        );
    }
    if summary.trusted {
        small_note(
            ui,
            pal,
            "Sitio de confianza: sin CSS cosmético ni scriptlets; solo hardening de privacidad.",
        );
    }
}

/// Tarjeta de métrica pequeña: valor grande + etiqueta.
fn stat_tile(ui: &mut Ui, width: f32, value: &str, label: &str, pal: &Palette) {
    egui::Frame::new()
        .fill(pal.bg_input)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width((width - 22.0).max(60.0));
            ui.vertical(|ui| {
                ui.label(RichText::new(value).size(16.0).strong().color(pal.text));
                ui.add(
                    egui::Label::new(RichText::new(label).size(10.5).color(pal.text_muted))
                        .truncate(),
                );
            });
        });
}

/// Nota pequeña en texto atenuado.
fn small_note(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(11.5).color(pal.text_muted)).wrap());
}
