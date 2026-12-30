// SPDX-License-Identifier: GPL-3.0-or-later
//! Ventana de ajustes: edita un borrador de `Config` con secciones laterales
//! (Privacidad, Filtros, Listas, Proxy, General) y lo aplica con «Guardar cambios».

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, RichText,
    Sense, Stroke, StrokeKind, Ui, Vec2,
};

use kuruf_engine::{ClientHintsMode, ReferrerPolicy};
use kuruf_lists::{Catalog, UpdateReport};

use crate::history::{format_age_compact, now_unix};
use crate::settings::{
    add_extra_subscription, add_trusted_site, parse_name_list, remove_extra_subscription, Feedback,
    SettingsSection, SettingsState,
};
use crate::theme::Palette;
use crate::update::ListsUpdateState;
use crate::widgets::{
    badge, format_bytes, paint_icon, paint_shield, popup_shadow, primary_button, secondary_button,
    section_title, switch, Icon,
};
use crate::KurufApp;

use super::{code_block, Action};

/// Dibuja la ventana de ajustes si está abierta.
pub(crate) fn window(
    app: &mut KurufApp,
    ctx: &egui::Context,
    pal: &Palette,
    actions: &mut Vec<Action>,
) {
    if app.settings.is_none() {
        return;
    }
    let lists_dir = app.config.lists_dir();
    let config_path = app.config_path.clone();
    let data_dir = app.config.data_dir();
    let history_path = app.history.path().to_path_buf();
    let update = &app.lists_update;
    let mut open = true;
    {
        let Some(settings) = app.settings.as_mut() else {
            return;
        };
        egui::Window::new("Ajustes")
            .id(egui::Id::unique("kuruf_settings_window"))
            .open(&mut open)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .collapsible(false)
            .resizable(true)
            .default_size([820.0, 566.0])
            .min_size([660.0, 480.0])
            .frame(
                egui::Frame::new()
                    .fill(pal.bg_panel)
                    .stroke(Stroke::new(1.0, pal.border_strong))
                    .corner_radius(14)
                    .inner_margin(Margin::same(14))
                    .shadow(popup_shadow(pal)),
            )
            .show(ctx, |ui| {
                settings_ui(
                    ui,
                    settings,
                    pal,
                    update,
                    &lists_dir,
                    &config_path,
                    &data_dir,
                    &history_path,
                    actions,
                );
            });
    }
    if !open {
        actions.push(Action::DiscardSettings);
    }
}

#[allow(clippy::too_many_arguments)]
fn settings_ui(
    ui: &mut Ui,
    settings: &mut SettingsState,
    pal: &Palette,
    update: &ListsUpdateState,
    lists_dir: &Path,
    config_path: &Path,
    data_dir: &Path,
    history_path: &Path,
    actions: &mut Vec<Action>,
) {
    let footer_h = 44.0;
    ui.horizontal(|ui| {
        // --- Panel lateral de secciones --------------------------------------
        ui.vertical(|ui| {
            ui.set_width(136.0);
            ui.add_space(2.0);
            for section in SettingsSection::ALL {
                let selected = settings.section == section;
                if nav_item(ui, section, selected, pal).clicked() {
                    settings.section = section;
                }
                ui.add_space(2.0);
            }
        });
        ui.separator();

        // --- Contenido de la sección -----------------------------------------
        // En el primer frame la ventana aún se está auto-dimensionando y
        // `available_height` es pequeño; el mínimo de 410 px garantiza que el área
        // con scroll tenga siempre un tamaño cómodo (~540 px de ventana exterior).
        let body_w = ui.available_width();
        let body_h = (ui.available_height() - footer_h).max(478.0);
        ui.allocate_ui_with_layout(vec2(body_w, body_h), Layout::top_down(Align::Min), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("kuruf_settings_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(Margin {
                            left: 12,
                            right: 8,
                            top: 2,
                            bottom: 4,
                        })
                        .show(ui, |ui| {
                            let w = (ui.available_width() - 6.0).max(200.0);
                            ui.set_width(w);
                            ui.set_max_width(w);
                            match settings.section {
                                SettingsSection::Privacidad => section_privacy(ui, settings, pal),
                                SettingsSection::Filtros => {
                                    section_filters(ui, settings, pal, actions)
                                }
                                SettingsSection::Listas => {
                                    section_lists(ui, settings, pal, update, lists_dir, actions)
                                }
                                SettingsSection::Proxy => {
                                    section_proxy(ui, settings, pal, data_dir)
                                }
                                SettingsSection::General => section_general(
                                    ui,
                                    settings,
                                    pal,
                                    config_path,
                                    data_dir,
                                    history_path,
                                ),
                                SettingsSection::AcercaDe => section_about(ui, pal),
                            }
                        });
                });
        });
    });

    ui.add_space(4.0);
    ui.separator();
    ui.add_space(2.0);

    // --- Pie: mensaje + Descartar / Guardar cambios ---------------------------
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if primary_button(ui, "Guardar cambios", pal).clicked() {
                actions.push(Action::SaveSettings);
            }
            if secondary_button(ui, "Descartar", pal)
                .on_hover_text("Cierra la ventana sin guardar ni aplicar cambios")
                .clicked()
            {
                actions.push(Action::DiscardSettings);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if let Some(err) = &settings.save_error {
                    ui.add(
                        egui::Label::new(RichText::new(err.clone()).size(12.0).color(pal.danger))
                            .truncate(),
                    )
                    .on_hover_text(err);
                } else {
                    ui.label(
                        RichText::new("Los cambios se aplican al pulsar «Guardar cambios».")
                            .size(11.5)
                            .color(pal.text_faint),
                    );
                }
            });
        });
    });
}

// ---------------------------------------------------------------------------
// Piezas reutilizables de ajustes
// ---------------------------------------------------------------------------

fn section_icon(section: SettingsSection) -> Icon {
    match section {
        SettingsSection::Privacidad => Icon::Lock,
        SettingsSection::Filtros => Icon::Shield,
        SettingsSection::Listas => Icon::Lists,
        SettingsSection::Proxy => Icon::Globe,
        SettingsSection::General => Icon::Settings,
        SettingsSection::AcercaDe => Icon::Info,
    }
}

fn nav_item(
    ui: &mut Ui,
    section: SettingsSection,
    selected: bool,
    pal: &Palette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(136.0, 34.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        if selected {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(9), pal.accent_soft);
        } else if hovered {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(9), pal.bg_card_hover);
        }
        let color = if selected {
            pal.accent
        } else if hovered {
            pal.text
        } else {
            pal.text_muted
        };
        let icon_rect = egui::Rect::from_center_size(
            pos2(rect.left() + 20.0, rect.center().y),
            Vec2::splat(16.0),
        );
        paint_icon(ui.painter(), icon_rect, section_icon(section), color);
        ui.painter().text(
            pos2(rect.left() + 38.0, rect.center().y - 0.5),
            Align2::LEFT_CENTER,
            section.label(),
            FontId::proportional(14.0),
            color,
        );
        if selected {
            ui.painter()
                .circle_filled(pos2(rect.right() - 10.0, rect.center().y), 2.5, pal.accent);
        }
    }
    response
}

fn group_title(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    section_title(ui, text);
    ui.add_space(4.0);
}

fn card_frame(pal: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.bg_card)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 9))
        .outer_margin(Margin {
            left: 0,
            right: 0,
            top: 0,
            bottom: 6,
        })
}

/// Fila con título + descripción a la izquierda y un control a la derecha.
fn setting_row(ui: &mut Ui, pal: &Palette, title: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
    card_frame(pal).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let control_w = 214.0;
            let text_w = (ui.available_width() - control_w - 10.0).max(100.0);
            ui.vertical(|ui| {
                ui.set_width(text_w);
                ui.set_max_width(text_w);
                ui.label(RichText::new(title).size(13.5).strong().color(pal.text));
                if !desc.is_empty() {
                    ui.add(
                        egui::Label::new(RichText::new(desc).size(12.0).color(pal.text_muted))
                            .wrap(),
                    );
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                control(ui);
            });
        });
    });
}

fn toggle_row(ui: &mut Ui, pal: &Palette, title: &str, desc: &str, value: &mut bool) {
    setting_row(ui, pal, title, desc, |ui| {
        switch(ui, value, true);
    });
}

fn input_frame(pal: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.bg_input)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(8, 6))
}

/// Campo de texto a ancho completo con título y descripción.
fn text_field_row(
    ui: &mut Ui,
    pal: &Palette,
    title: &str,
    desc: &str,
    hint: &str,
    value: &mut String,
) -> egui::Response {
    card_frame(pal)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(13.5).strong().color(pal.text));
            if !desc.is_empty() {
                ui.add(
                    egui::Label::new(RichText::new(desc).size(12.0).color(pal.text_muted)).wrap(),
                );
            }
            ui.add_space(5.0);
            ui.add(
                egui::TextEdit::singleline(value)
                    .hint_text(hint)
                    .desired_width(f32::INFINITY)
                    .text_color(pal.text)
                    .frame(input_frame(pal)),
            )
        })
        .inner
}

/// Fila con un desplegable (ComboBox).
fn combo_row<T: PartialEq + Copy>(
    ui: &mut Ui,
    pal: &Palette,
    title: &str,
    desc: &str,
    value: &mut T,
    options: &[(T, &str)],
) {
    let current = options
        .iter()
        .find(|(option, _)| option == value)
        .map(|(_, label)| *label)
        .unwrap_or("—");
    setting_row(ui, pal, title, desc, |ui| {
        egui::ComboBox::from_id_salt(egui::Id::unique(("kuruf_settings_combo", title)))
            .selected_text(RichText::new(current).size(13.0).color(pal.text))
            .width(198.0)
            .show_ui(ui, |ui| {
                for (option, label) in options {
                    ui.selectable_value(value, *option, *label);
                }
            });
    });
}

fn feedback_label(ui: &mut Ui, pal: &Palette, feedback: &Feedback) {
    ui.add(
        egui::Label::new(
            RichText::new(&feedback.text)
                .size(12.0)
                .color(if feedback.error {
                    pal.danger
                } else {
                    pal.success
                }),
        )
        .wrap(),
    );
}

fn small_muted(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.0).color(pal.text_muted)).wrap());
}

fn toggle_enabled_list(list: &mut Vec<String>, id: &str, on: bool) {
    if on {
        if !list.iter().any(|entry| entry.trim() == id) {
            list.push(id.to_string());
        }
    } else {
        list.retain(|entry| entry.trim() != id);
    }
}

// ---------------------------------------------------------------------------
// Sección: Privacidad
// ---------------------------------------------------------------------------

fn section_privacy(ui: &mut Ui, settings: &mut SettingsState, pal: &Palette) {
    super::page_heading(
        ui,
        "Privacidad",
        "Controla lo que Kürüf elimina o modifica en tus peticiones antes de que salgan a la red. Los cambios se aplican al guardar.",
        pal,
    );

    toggle_row(
        ui,
        pal,
        "Privacidad activa",
        "Si se desactiva, las peticiones salen tal cual (el escudo de filtros sigue funcionando).",
        &mut settings.draft.privacy.enabled,
    );

    group_title(ui, "Parámetros y cabeceras");
    toggle_row(
        ui,
        pal,
        "Eliminar parámetros de rastreo",
        "Quita utm_*, fbclid, gclid, msclkid y compañía de las URL.",
        &mut settings.draft.privacy.strip_tracking_params,
    );
    let response = text_field_row(
        ui,
        pal,
        "Parámetros adicionales a eliminar",
        "Nombres separados por comas o líneas; se suman a la lista integrada.",
        "utm_mi_parametro, mi_rastreador",
        &mut settings.extra_params_text,
    );
    if response.changed() {
        settings.draft.privacy.extra_params = parse_name_list(&settings.extra_params_text);
    }
    let response = text_field_row(
        ui,
        pal,
        "Parámetros permitidos (nunca se eliminan)",
        "Nombres que nunca se quitan, aunque aparezcan en la lista de rastreo.",
        "parametro_permitido",
        &mut settings.allow_params_text,
    );
    if response.changed() {
        settings.draft.privacy.allow_params = parse_name_list(&settings.allow_params_text);
    }
    toggle_row(
        ui,
        pal,
        "Eliminar cabeceras de rastreo",
        "X-Client-Data, X-Chrome-Connected y X-Chrome-Variations.",
        &mut settings.draft.privacy.strip_tracking_headers,
    );

    group_title(ui, "Referer y señales");
    combo_row(
        ui,
        pal,
        "Política de Referer",
        "Cuánta información de la página de origen se envía al navegar.",
        &mut settings.draft.privacy.referrer_policy,
        &[
            (ReferrerPolicy::Off, "Desactivada (no tocar)"),
            (ReferrerPolicy::CrossOriginStrict, "Estricta entre orígenes"),
            (ReferrerPolicy::SameOrigin, "Solo mismo origen"),
            (ReferrerPolicy::StripAll, "Eliminar siempre"),
        ],
    );
    toggle_row(
        ui,
        pal,
        "Enviar Global Privacy Control (GPC)",
        "Añade la cabecera Sec-GPC: 1 a las peticiones.",
        &mut settings.draft.privacy.send_gpc,
    );
    toggle_row(
        ui,
        pal,
        "Enviar Do Not Track (DNT)",
        "Añade la cabecera DNT: 1 a las peticiones.",
        &mut settings.draft.privacy.send_dnt,
    );
    combo_row(
        ui,
        pal,
        "Client Hints",
        "Control de las cabeceras sec-ch-ua del navegador.",
        &mut settings.draft.privacy.client_hints,
        &[
            (ClientHintsMode::Allow, "Permitir"),
            (ClientHintsMode::Minimize, "Minimizar"),
            (ClientHintsMode::Disable, "Desactivar"),
        ],
    );

    group_title(ui, "HTTPS y endurecimiento");
    toggle_row(
        ui,
        pal,
        "Actualizar http:// a https://",
        "Reescribe las peticiones http salvo en hosts locales (localhost, 127.0.0.1…).",
        &mut settings.draft.privacy.https_upgrade,
    );
    toggle_row(
        ui,
        pal,
        "Inyectar JS de endurecimiento",
        "Añade a las páginas el JS de GPC/DNT y bloqueo de WebRTC cuando corresponda.",
        &mut settings.draft.privacy.hardening_js,
    );
    toggle_row(
        ui,
        pal,
        "Bloquear WebRTC",
        "Anula RTCPeerConnection para evitar fugas de IP local.",
        &mut settings.draft.privacy.disable_webrtc,
    );
    ui.add_space(6.0);
}

// ---------------------------------------------------------------------------
// Sección: Filtros
// ---------------------------------------------------------------------------

fn section_filters(
    ui: &mut Ui,
    settings: &mut SettingsState,
    pal: &Palette,
    actions: &mut Vec<Action>,
) {
    super::page_heading(
        ui,
        "Filtros",
        "Bloqueo de red, cosmética y matriz dinámica. Los cambios se aplican al guardar.",
        pal,
    );

    toggle_row(
        ui,
        pal,
        "Filtrado activo",
        "Interruptor general de red y cosmética. Si se desactiva, solo actúa la capa de privacidad.",
        &mut settings.draft.filters.enabled,
    );

    group_title(ui, "Sitios de confianza");
    small_muted(
        ui,
        pal,
        "En estos dominios (y sus subdominios) no se aplica ningún filtro. Se guardan en config.filters.trusted_sites y también pueden alternarse desde el panel del escudo.",
    );
    ui.add_space(6.0);

    let sites = settings.draft.filters.trusted_sites.clone();
    if sites.is_empty() {
        ui.label(
            RichText::new("No hay sitios de confianza.")
                .size(12.5)
                .color(pal.text_faint),
        );
    } else {
        let mut remove_index: Option<usize> = None;
        for (index, site) in sites.iter().enumerate() {
            card_frame(pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    paint_shield(
                        ui.painter(),
                        icon_rect.center(),
                        7.0,
                        Some(pal.success),
                        None,
                        Some(pal.bg_panel),
                    );
                    let text_w = (ui.available_width() - 76.0).max(100.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(site).monospace().size(13.0).color(pal.text),
                        )
                        .truncate(),
                    );
                    let _ = text_w;
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Quitar").size(12.0).color(pal.danger),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(1.0, pal.border))
                                .corner_radius(7)
                                .min_size(vec2(62.0, 24.0)),
                            )
                            .clicked()
                        {
                            remove_index = Some(index);
                        }
                    });
                });
            });
        }
        if let Some(index) = remove_index {
            settings.draft.filters.trusted_sites.remove(index);
            settings.trusted_message = Some(Feedback::ok(
                "Sitio quitado de la lista (se aplicará al guardar).",
            ));
        }
    }

    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let btn_w = 82.0;
        let input_w = (ui.available_width() - btn_w - 8.0).max(120.0);
        let response = ui.add(
            egui::TextEdit::singleline(&mut settings.new_trusted)
                .hint_text("ejemplo.com")
                .desired_width(input_w)
                .text_color(pal.text)
                .frame(input_frame(pal)),
        );
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let clicked = secondary_button(ui, "Añadir", pal).clicked();
        if enter || clicked {
            match add_trusted_site(
                &mut settings.draft.filters.trusted_sites,
                &settings.new_trusted,
            ) {
                Ok(site) => {
                    settings.new_trusted.clear();
                    settings.trusted_message = Some(Feedback::ok(format!(
                        "Añadido «{site}» (se aplicará al guardar)."
                    )));
                }
                Err(err) => settings.trusted_message = Some(Feedback::error(err)),
            }
        }
    });
    if let Some(feedback) = &settings.trusted_message {
        feedback_label(ui, pal, feedback);
    }

    group_title(ui, "Reglas dinámicas (matriz)");
    card_frame(pal).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("My rules / matriz dinámica")
                .size(13.5)
                .strong()
                .color(pal.text),
        );
        ui.add(
            egui::Label::new(
                RichText::new(
                    "Las reglas dinámicas se editan, aplican y guardan desde el panel del escudo (formato «origen destino tipo acción»). «Guardar cambios» conserva las que ya estén activas.",
                )
                .size(12.0)
                .color(pal.text_muted),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        if secondary_button(ui, "Abrir panel del escudo", pal).clicked() {
            actions.push(Action::ToggleShieldPanel);
        }
    });
    ui.add_space(6.0);
}

// ---------------------------------------------------------------------------
// Sección: Listas
// ---------------------------------------------------------------------------

fn section_lists(
    ui: &mut Ui,
    settings: &mut SettingsState,
    pal: &Palette,
    update: &ListsUpdateState,
    lists_dir: &Path,
    actions: &mut Vec<Action>,
) {
    super::page_heading(
        ui,
        "Listas",
        "Catálogo de listas de filtros. Las activas se cargan desde la caché local; descargarlas es siempre una acción explícita.",
        pal,
    );
    let now = now_unix();

    // --- Caché y actualización ------------------------------------------------
    group_title(ui, "Caché y actualización");
    card_frame(pal).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Carpeta de listas")
                .size(12.0)
                .color(pal.text_muted),
        );
        ui.add(
            egui::Label::new(
                RichText::new(lists_dir.display().to_string())
                    .monospace()
                    .size(12.0)
                    .color(pal.text),
            )
            .wrap()
            .selectable(true),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if update.is_updating() {
                ui.spinner();
                ui.label(
                    RichText::new("Descargando listas…")
                        .size(13.0)
                        .color(pal.accent),
                );
            } else if primary_button(ui, "Actualizar listas ahora", pal).clicked() {
                actions.push(Action::StartListsUpdate);
            }
            if update.reload_offered() && secondary_button(ui, "Recargar escudo", pal).clicked() {
                actions.push(Action::ReloadShield);
            }
        });
        ui.add_space(4.0);
        small_muted(
            ui,
            pal,
            "Se descargan en un hilo aparte solo las listas marcadas (la lista interna va incluida en el binario). La interfaz sigue respondiendo mientras tanto.",
        );
        if let Some(report) = update.report() {
            ui.add_space(8.0);
            update_report_box(ui, pal, report);
        }
    });

    toggle_row(
        ui,
        pal,
        "Actualizar listas automáticamente",
        "Guarda la preferencia para el núcleo/proxy. Esta interfaz nunca descarga listas sin que pulses el botón.",
        &mut settings.draft.lists.auto_update,
    );
    setting_row(
        ui,
        pal,
        "Intervalo de actualización",
        "Cada cuántas horas se actualizan las listas (1–720).",
        |ui| {
            ui.add(
                egui::DragValue::new(&mut settings.draft.lists.update_interval_hours)
                    .range(1..=720)
                    .speed(1.0)
                    .suffix(" h"),
            );
        },
    );

    // --- Catálogo base ---------------------------------------------------------
    group_title(ui, "Catálogo de listas");
    let builtin = Catalog::builtin();
    for entry in builtin.entries() {
        let mut enabled = settings
            .draft
            .lists
            .enabled
            .iter()
            .any(|id| id.trim() == entry.id);
        let cached = settings.cache.get(&entry.id).copied();
        card_frame(pal).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let response = switch(ui, &mut enabled, true);
                if response.changed() {
                    toggle_enabled_list(&mut settings.draft.lists.enabled, &entry.id, enabled);
                }
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    let text_w = (ui.available_width() - 4.0).max(120.0);
                    ui.set_width(text_w);
                    ui.set_max_width(text_w);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(&entry.title)
                                .size(13.5)
                                .strong()
                                .color(pal.text),
                        );
                        if entry.internal {
                            badge(ui, "incluida", pal.accent, pal.accent_soft);
                        }
                        if entry.default_enabled {
                            badge(ui, "por defecto", pal.text_muted, pal.bg_card_hover);
                        }
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(&entry.description)
                                .size(12.0)
                                .color(pal.text_muted),
                        )
                        .wrap(),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} · {} · {}",
                                entry.id, entry.group, entry.license
                            ))
                            .size(11.0)
                            .color(pal.text_faint),
                        )
                        .wrap(),
                    );
                    let (cache_line, cache_color) = if entry.internal {
                        (
                            "Incluida en el binario (siempre disponible).".to_string(),
                            pal.success,
                        )
                    } else if let Some(info) = cached {
                        (
                            format!(
                                "En caché: {} · {}",
                                format_bytes(info.bytes),
                                format_age_compact(now, info.fetched_at_unix)
                            ),
                            pal.success,
                        )
                    } else {
                        (
                            "Sin descargar todavía: no aporta reglas hasta que la actualices."
                                .to_string(),
                            pal.text_faint,
                        )
                    };
                    ui.add(
                        egui::Label::new(RichText::new(cache_line).size(11.0).color(cache_color))
                            .wrap(),
                    );
                });
            });
        });
    }

    // --- Suscripciones adicionales -------------------------------------------
    group_title(ui, "Suscripciones adicionales");
    let extras = settings.draft.lists.extra_subscriptions.clone();
    if extras.is_empty() {
        ui.label(
            RichText::new("No hay suscripciones adicionales.")
                .size(12.5)
                .color(pal.text_faint),
        );
    } else {
        let mut remove_id: Option<String> = None;
        for subscription in &extras {
            let mut on = settings
                .draft
                .lists
                .enabled
                .iter()
                .any(|id| id.trim() == subscription.id);
            card_frame(pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let response = switch(ui, &mut on, true);
                    if response.changed() {
                        toggle_enabled_list(
                            &mut settings.draft.lists.enabled,
                            &subscription.id,
                            on,
                        );
                    }
                    ui.add_space(4.0);
                    let text_w = (ui.available_width() - 72.0).max(100.0);
                    ui.vertical(|ui| {
                        ui.set_width(text_w);
                        ui.set_max_width(text_w);
                        ui.label(
                            RichText::new(&subscription.title)
                                .size(13.0)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "{} · {}",
                                    subscription.id, subscription.url
                                ))
                                .monospace()
                                .size(11.0)
                                .color(pal.text_muted),
                            )
                            .truncate(),
                        );
                    });
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Quitar").size(12.0).color(pal.danger))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(1.0, pal.border))
                                .corner_radius(7)
                                .min_size(vec2(62.0, 24.0)),
                        )
                        .clicked()
                    {
                        remove_id = Some(subscription.id.clone());
                    }
                });
            });
        }
        if let Some(id) = remove_id {
            remove_extra_subscription(&mut settings.draft, &id);
            settings.sub_message = Some(Feedback::ok(format!(
                "Suscripción «{id}» eliminada (se aplicará al guardar)."
            )));
        }
    }

    ui.add_space(2.0);
    card_frame(pal).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Añadir suscripción")
                .size(13.0)
                .strong()
                .color(pal.text),
        );
        ui.add_space(4.0);
        let full = ui.available_width();
        ui.horizontal(|ui| {
            let id_w = (full * 0.3).clamp(110.0, 180.0);
            ui.add(
                egui::TextEdit::singleline(&mut settings.new_sub_id)
                    .hint_text("id (p. ej. mi-lista)")
                    .desired_width(id_w)
                    .text_color(pal.text)
                    .frame(input_frame(pal)),
            );
            ui.add(
                egui::TextEdit::singleline(&mut settings.new_sub_title)
                    .hint_text("Título")
                    .desired_width((ui.available_width() - 4.0).max(100.0))
                    .text_color(pal.text)
                    .frame(input_frame(pal)),
            );
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let btn_w = 86.0;
            let url_w = (ui.available_width() - btn_w - 8.0).max(120.0);
            let response = ui.add(
                egui::TextEdit::singleline(&mut settings.new_sub_url)
                    .hint_text("https://ejemplo.org/lista.txt")
                    .desired_width(url_w)
                    .text_color(pal.text)
                    .frame(input_frame(pal)),
            );
            let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = secondary_button(ui, "Añadir", pal).clicked();
            if enter || clicked {
                match add_extra_subscription(
                    &mut settings.draft,
                    &settings.new_sub_id,
                    &settings.new_sub_title,
                    &settings.new_sub_url,
                ) {
                    Ok(title) => {
                        settings.new_sub_id.clear();
                        settings.new_sub_title.clear();
                        settings.new_sub_url.clear();
                        settings.sub_message = Some(Feedback::ok(format!(
                            "Suscripción «{title}» añadida y activada (se aplicará al guardar)."
                        )));
                    }
                    Err(err) => settings.sub_message = Some(Feedback::error(err)),
                }
            }
        });
    });
    if let Some(feedback) = &settings.sub_message {
        feedback_label(ui, pal, feedback);
    }
    ui.add_space(6.0);
}

fn update_report_box(ui: &mut Ui, pal: &Palette, report: &UpdateReport) {
    egui::Frame::new()
        .fill(pal.bg_input)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(9)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !report.updated.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Actualizadas ({}): {}",
                            report.updated.len(),
                            report.updated.join(", ")
                        ))
                        .size(12.0)
                        .strong()
                        .color(pal.success),
                    )
                    .wrap(),
                );
            } else if report.failed.is_empty() {
                ui.label(
                    RichText::new("No se actualizó ninguna lista.")
                        .size(12.0)
                        .color(pal.text_muted),
                );
            }
            for (id, err) in &report.failed {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Fallida · {id}: {err}"))
                            .size(12.0)
                            .color(pal.danger),
                    )
                    .wrap(),
                );
            }
            if !report.skipped.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Omitidas ({}): {}",
                            report.skipped.len(),
                            report.skipped.join(", ")
                        ))
                        .size(11.5)
                        .color(pal.text_muted),
                    )
                    .wrap(),
                );
            }
            if !report.updated.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Pulsa «Recargar escudo» para aplicar las listas nuevas al escudo.",
                        )
                        .size(11.5)
                        .color(pal.text_muted),
                    )
                    .wrap(),
                );
            }
        });
}

// ---------------------------------------------------------------------------
// Sección: Proxy
// ---------------------------------------------------------------------------

fn effective_ca_dir(draft_ca: Option<&str>, data_dir: &Path) -> PathBuf {
    match draft_ca.map(str::trim) {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => data_dir.join("ca"),
    }
}

fn section_proxy(ui: &mut Ui, settings: &mut SettingsState, pal: &Palette, data_dir: &Path) {
    super::page_heading(
        ui,
        "Proxy",
        "Proxy local de Kürüf (kuruf-proxy). La interfaz solo guarda la configuración: no lanza el proxy ni Chromium.",
        pal,
    );

    let response = text_field_row(
        ui,
        pal,
        "Dirección de escucha",
        "Dirección IP:puerto donde escucha el proxy local.",
        "127.0.0.1:8787",
        &mut settings.draft.proxy.listen,
    );
    let _ = response;
    if settings
        .draft
        .proxy
        .listen
        .trim()
        .parse::<SocketAddr>()
        .is_ok()
    {
        ui.label(
            RichText::new("Dirección válida.")
                .size(11.5)
                .color(pal.success),
        );
    } else {
        ui.add(
            egui::Label::new(
                RichText::new(
                    "No es una dirección IP:puerto válida; al guardar se restablecerá a 127.0.0.1:8787.",
                )
                .size(11.5)
                .color(pal.warning),
            )
            .wrap(),
        );
    }
    ui.add_space(6.0);

    toggle_row(
        ui,
        pal,
        "Inyectar CSS cosmético",
        "Añade a las páginas el CSS que oculta anuncios y rastreadores.",
        &mut settings.draft.proxy.inject_cosmetics,
    );
    toggle_row(
        ui,
        pal,
        "Inyectar scriptlets",
        "Añade el JS de hardening, procedurales y scriptlets de las listas.",
        &mut settings.draft.proxy.inject_scriptlets,
    );

    let hint = data_dir.join("ca").display().to_string();
    let response = text_field_row(
        ui,
        pal,
        "Directorio de la CA local (opcional)",
        "Déjalo vacío para usar <data_dir>/ca.",
        &hint,
        &mut settings.ca_dir_text,
    );
    if response.changed() {
        let trimmed = settings.ca_dir_text.trim();
        settings.draft.proxy.ca_dir = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    let ca_eff = effective_ca_dir(settings.draft.proxy.ca_dir.as_deref(), data_dir);
    ui.label(
        RichText::new(format!("CA efectiva: {}", ca_eff.display()))
            .size(11.5)
            .color(pal.text_muted),
    );
    ui.add_space(10.0);

    group_title(ui, "Cómo usar el proxy con Chromium");
    let listen = {
        let value = settings.draft.proxy.listen.trim();
        if value.is_empty() {
            "127.0.0.1:8787"
        } else {
            value
        }
    };
    let command = format!(
        "chromium --proxy-server=\"http://{listen}\" --ignore-certificate-errors-spki-list=<huella SPKI de la CA>"
    );
    code_block(ui, pal, &command, 80.0);
    ui.add_space(6.0);
    small_muted(
        ui,
        pal,
        &format!(
            "El proxy crea su CA local (certificado y clave) en {} al arrancar. Su huella SPKI se pasa en --ignore-certificate-errors-spki-list; en el fork, el lanzador de Chromium añade estos parámetros automáticamente. Esta interfaz no ejecuta ningún proceso ni modifica el almacén de certificados.",
            ca_eff.display()
        ),
    );
    ui.add_space(6.0);
    small_muted(
        ui,
        pal,
        "En modo proxy, las estadísticas de tráfico las lleva el proceso que enruta las peticiones; el panel del escudo muestra las de este proceso.",
    );
    ui.add_space(6.0);
}

// ---------------------------------------------------------------------------
// Sección: Acerca de
// ---------------------------------------------------------------------------

fn section_about(ui: &mut Ui, pal: &Palette) {
    let width = ui.available_width();
    let (emblem_rect, _) = ui.allocate_exact_size(vec2(width, 96.0), Sense::hover());
    crate::widgets::paint_wind_emblem(ui.painter(), emblem_rect.center(), 34.0, pal);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(crate::APP_NAME)
                .size(38.0)
                .strong()
                .color(pal.text),
        );
        ui.label(RichText::new(crate::TAGLINE).size(15.5).color(pal.accent));
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let badges_w = 250.0;
        ui.add_space(((ui.available_width() - badges_w) * 0.5).max(0.0));
        badge(
            ui,
            &format!("Versión {}", crate::VERSION),
            pal.accent,
            pal.accent_soft,
        );
        badge(ui, "GPL-3.0-or-later", pal.text_muted, pal.bg_card_hover);
    });
    ui.add_space(12.0);

    card_frame(pal).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(
            egui::Label::new(
                RichText::new(
                    "Kürüf significa «viento» en mapudungun. Es un navegador privado: un fork de Chromium con un escudo propio escrito en Rust (filtros compatibles con uBlock Origin, privacidad de peticiones y listas cacheadas en local).",
                )
                .size(13.0)
                .color(pal.text),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(
                    "Créditos: Chromium y ungoogled-chromium · listas de uBlock Origin (uAssets), EasyList, Peter Lowe y URLhaus · Rust, egui y eframe.",
                )
                .size(11.5)
                .color(pal.text_muted),
            )
            .wrap(),
        );
    });

    egui::Frame::new()
        .fill(pal.success_soft)
        .corner_radius(12)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            super::icon_note(
                ui,
                Icon::Shield,
                pal.success,
                "Sin telemetría, sin cuentas y sin conexiones de red implícitas: Kürüf no envía nada a ningún servidor. Las listas solo se descargan si tú lo pides desde Ajustes → Listas.",
                pal,
            );
        });
    ui.add_space(10.0);
    small_muted(
        ui,
        pal,
        "El viento no deja rastro. Sin promos, sin VPN, sin tokens ni monederos: solo el navegador y su escudo.",
    );
}

// ---------------------------------------------------------------------------
// Sección: General
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn theme_option(
    ui: &mut Ui,
    width: f32,
    value: &str,
    label: &str,
    preview_dark: bool,
    selected: bool,
    pal: &Palette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width.max(120.0), 88.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let preview = Palette::new(preview_dark);
        let fill = if selected {
            pal.accent_soft
        } else if hovered {
            pal.bg_card_hover
        } else {
            pal.bg_card
        };
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(12), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(
                if selected { 2.0 } else { 1.0 },
                if selected { pal.accent } else { pal.border },
            ),
            StrokeKind::Inside,
        );
        // Miniatura del tema.
        let thumb = egui::Rect::from_min_size(
            pos2(rect.left() + 12.0, rect.top() + 12.0),
            vec2(rect.width() - 24.0, 34.0),
        );
        painter.rect_filled(thumb, CornerRadius::same(6), preview.bg);
        let bar = egui::Rect::from_min_size(thumb.left_top(), vec2(thumb.width(), 9.0));
        painter.rect_filled(
            bar,
            CornerRadius {
                nw: 6,
                ne: 6,
                sw: 0,
                se: 0,
            },
            preview.bg_panel,
        );
        painter.circle_filled(
            pos2(thumb.left() + 12.0, thumb.top() + 4.5),
            2.5,
            preview.accent,
        );
        painter.rect_filled(
            egui::Rect::from_min_size(
                pos2(thumb.left() + 10.0, thumb.top() + 17.0),
                vec2(thumb.width() * 0.42, 5.0),
            ),
            CornerRadius::same(2),
            preview.accent,
        );
        painter.rect_filled(
            egui::Rect::from_min_size(
                pos2(thumb.left() + 10.0, thumb.top() + 26.0),
                vec2(thumb.width() * 0.28, 4.0),
            ),
            CornerRadius::same(2),
            preview.text_muted,
        );
        painter.text(
            pos2(rect.left() + 12.0, rect.top() + 66.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            if selected { pal.accent } else { pal.text },
        );
        if selected {
            paint_icon(
                painter,
                egui::Rect::from_center_size(
                    pos2(rect.right() - 18.0, rect.top() + 66.0),
                    Vec2::splat(14.0),
                ),
                Icon::Check,
                pal.accent,
            );
        }
        let _ = value;
    }
    response
}

fn section_general(
    ui: &mut Ui,
    settings: &mut SettingsState,
    pal: &Palette,
    config_path: &Path,
    data_dir: &Path,
    history_path: &Path,
) {
    super::page_heading(
        ui,
        "General",
        "Apariencia e idioma de la interfaz. El tema se aplica al guardar los cambios.",
        pal,
    );

    group_title(ui, "Tema");
    let width = ui.available_width();
    let gap = 10.0;
    let option_w = ((width - gap * 2.0) / 3.0).floor() - 0.5;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.horizontal(|ui| {
            for (value, label, preview_dark) in [
                ("kuruf-dark", "Kürüf oscuro", true),
                ("kuruf-light", "Kürüf claro", false),
                ("system", "Seguir al sistema", pal.dark),
            ] {
                let selected = settings.draft.general.theme == value;
                if theme_option(ui, option_w, value, label, preview_dark, selected, pal).clicked() {
                    settings.draft.general.theme = value.to_string();
                }
            }
        });
    });
    ui.add_space(8.0);

    text_field_row(
        ui,
        pal,
        "Idioma (locale)",
        "Código de idioma. De momento la interfaz solo está traducida al español (es).",
        "es",
        &mut settings.draft.general.locale,
    );

    group_title(ui, "Rutas locales");
    card_frame(pal).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for (label, value) in [
            (
                "Archivo de configuración",
                config_path.display().to_string(),
            ),
            ("Directorio de datos", data_dir.display().to_string()),
            ("Historial", history_path.display().to_string()),
        ] {
            ui.label(RichText::new(label).size(11.5).color(pal.text_muted));
            ui.add(
                egui::Label::new(RichText::new(value).monospace().size(11.5).color(pal.text))
                    .wrap()
                    .selectable(true),
            );
            ui.add_space(4.0);
        }
    });
    ui.add_space(4.0);
    small_muted(
        ui,
        pal,
        &format!(
            "Kürüf v{} · El viento no deja rastro. La configuración se guarda en TOML; el historial y la caché de listas nunca salen de este equipo.",
            crate::VERSION
        ),
    );
    ui.add_space(6.0);
}
