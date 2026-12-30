// SPDX-License-Identifier: GPL-3.0-or-later
//! Ventana «Acerca de»: marca, versión, licencia, créditos y recordatorio de
//! privacidad (sin telemetría).

use eframe::egui::{self, vec2, Margin, RichText, Sense, Stroke};

use crate::theme::Palette;
use crate::widgets::{badge, card, paint_wind_emblem, popup_shadow, secondary_button};
use crate::{KurufApp, APP_NAME, TAGLINE, VERSION};

use super::Action;

/// Dibuja la ventana «Acerca de» si está abierta.
pub(crate) fn window(
    app: &mut KurufApp,
    ctx: &egui::Context,
    pal: &Palette,
    actions: &mut Vec<Action>,
) {
    if !app.about_open {
        return;
    }
    let mut open = true;
    egui::Window::new("Acerca de")
        .id(egui::Id::unique("kuruf_about_window"))
        .open(&mut open)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(460.0)
        .frame(
            egui::Frame::new()
                .fill(pal.bg_panel)
                .stroke(Stroke::new(1.0, pal.border_strong))
                .corner_radius(14)
                .inner_margin(Margin::same(16))
                .shadow(popup_shadow(pal)),
        )
        .show(ctx, |ui| {
            ui.set_width(440.0);
            let (emblem_rect, _) = ui.allocate_exact_size(vec2(440.0, 104.0), Sense::hover());
            paint_wind_emblem(ui.painter(), emblem_rect.center(), 38.0, pal);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(APP_NAME)
                        .size(40.0)
                        .strong()
                        .color(pal.text),
                );
                ui.label(RichText::new(TAGLINE).size(16.0).color(pal.accent));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let badges_w = 260.0;
                ui.add_space(((ui.available_width() - badges_w) * 0.5).max(0.0));
                badge(ui, &format!("Versión {VERSION}"), pal.accent, pal.accent_soft);
                badge(ui, "GPL-3.0-or-later", pal.text_muted, pal.bg_card_hover);
            });
            ui.add_space(12.0);

            card(ui, pal, pal.bg_card, |ui| {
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
            ui.add_space(10.0);

            egui::Frame::new()
                .fill(pal.success_soft)
                .corner_radius(12)
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    super::icon_note(
                        ui,
                        crate::widgets::Icon::Shield,
                        pal.success,
                        "Sin telemetría, sin cuentas y sin conexiones de red implícitas: Kürüf no envía nada a ningún servidor. Las listas solo se descargan si tú lo pides desde Ajustes → Listas.",
                        pal,
                    );
                });
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                if secondary_button(ui, "Cerrar", pal).clicked() {
                    actions.push(Action::CloseAbout);
                }
            });
        });
    if !open {
        actions.push(Action::CloseAbout);
    }
}
