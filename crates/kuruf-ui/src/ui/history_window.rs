// SPDX-License-Identifier: GPL-3.0-or-later
//! Ventana de historial: entradas locales con título, URL y antigüedad; clic para
//! navegar en la pestaña activa y botón para borrar todo el historial.

use eframe::egui::{
    self, pos2, vec2, Align2, CornerRadius, FontId, Layout, Margin, RichText, Sense, Stroke,
};

use crate::history::{format_date, format_relative, now_unix};
use crate::theme::Palette;
use crate::widgets::{danger_button, fit_text, popup_shadow};
use crate::KurufApp;

use super::Action;

/// Dibuja la ventana de historial si está abierta.
pub(crate) fn window(
    app: &mut KurufApp,
    ctx: &egui::Context,
    pal: &Palette,
    actions: &mut Vec<Action>,
) {
    if !app.history_open {
        return;
    }
    let mut open = true;
    let now = now_unix();
    egui::Window::new("Historial")
        .id(egui::Id::unique("kuruf_history_window"))
        .open(&mut open)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(true)
        .default_size([660.0, 480.0])
        .min_size([440.0, 300.0])
        .frame(
            egui::Frame::new()
                .fill(pal.bg_panel)
                .stroke(Stroke::new(1.0, pal.border_strong))
                .corner_radius(14)
                .inner_margin(Margin::same(14))
                .shadow(popup_shadow(pal)),
        )
        .show(ctx, |ui| {
            let entries = app.history.entries();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} · guardadas solo en este equipo (history.json, máx. 500)",
                        crate::widgets::count_phrase(entries.len(), "entrada", "entradas")
                    ))
                    .size(12.0)
                    .color(pal.text_muted),
                );
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    let has_entries = !entries.is_empty();
                    let clicked = ui
                        .add_enabled_ui(has_entries, |ui| {
                            danger_button(ui, "Borrar historial", pal)
                        })
                        .inner
                        .clicked();
                    if clicked {
                        actions.push(Action::ClearHistory);
                    }
                });
            });
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(2.0);

            egui::ScrollArea::vertical()
                .id_salt("kuruf_history_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if entries.is_empty() {
                        ui.add_space(28.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("Aún no hay historial.")
                                    .size(15.0)
                                    .strong()
                                    .color(pal.text),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "Las páginas que visites aparecerán aquí, solo en tu equipo.",
                                )
                                .size(12.0)
                                .color(pal.text_muted),
                            );
                        });
                    } else {
                        let mut go: Option<String> = None;
                        for entry in entries {
                            let (rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 46.0),
                                Sense::click(),
                            );
                            if ui.is_rect_visible(rect) {
                                if response.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(8),
                                        pal.bg_card_hover,
                                    );
                                }
                                let title_font = FontId::proportional(13.5);
                                let title =
                                    fit_text(ui, &entry.title, &title_font, rect.width() - 140.0);
                                ui.painter().text(
                                    pos2(rect.left() + 10.0, rect.top() + 15.0),
                                    Align2::LEFT_CENTER,
                                    title,
                                    title_font,
                                    pal.text,
                                );
                                let url_font = FontId::monospace(11.0);
                                let url_shown =
                                    fit_text(ui, &entry.url, &url_font, rect.width() - 140.0);
                                ui.painter().text(
                                    pos2(rect.left() + 10.0, rect.top() + 33.0),
                                    Align2::LEFT_CENTER,
                                    url_shown,
                                    url_font,
                                    pal.text_muted,
                                );
                                ui.painter().text(
                                    pos2(rect.right() - 10.0, rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    format_relative(now, entry.visited_at_unix),
                                    FontId::proportional(11.0),
                                    pal.text_faint,
                                );
                            }
                            let response = response.on_hover_text(format!(
                                "{}\n{}\n{} · {} · Clic para abrir en la pestaña activa",
                                entry.url,
                                entry.title,
                                format_relative(now, entry.visited_at_unix),
                                format_date(entry.visited_at_unix)
                            ));
                            if response.clicked() {
                                go = Some(entry.url.clone());
                            }
                        }
                        if let Some(url) = go {
                            actions.push(Action::Navigate(url));
                            actions.push(Action::CloseHistory);
                        }
                    }
                });
        });
    if !open {
        actions.push(Action::CloseHistory);
    }
}
