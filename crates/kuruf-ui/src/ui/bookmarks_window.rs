// SPDX-License-Identifier: GPL-3.0-or-later
//! Ventana de marcadores locales: atajos estáticos a sitios conocidos.
//!
//! Los marcadores son solo datos locales; al pulsar uno se navega en la pestaña
//! activa en modo vista previa (sin descargar nada de la red).

use eframe::egui::{
    self, pos2, vec2, Align2, CornerRadius, FontId, Margin, RichText, Sense, Stroke, StrokeKind,
};

use crate::theme::Palette;
use crate::widgets::{lerp_color, popup_shadow};
use crate::KurufApp;

use super::Action;

/// Marcador local estático.
pub(crate) struct LocalBookmark {
    /// Nombre visible.
    pub title: &'static str,
    /// URL que se abre en la vista previa.
    pub url: &'static str,
    /// Descripción breve.
    pub note: &'static str,
    /// Monograma local (sin favicons remotos).
    pub monogram: &'static str,
    /// Color del monograma.
    pub color: (u8, u8, u8),
}

/// Marcadores estáticos incluidos en Kürüf.
pub(crate) const BOOKMARKS: &[LocalBookmark] = &[
    LocalBookmark {
        title: "DuckDuckGo",
        url: "https://duckduckgo.com/",
        note: "Buscador privado predeterminado de Kürüf.",
        monogram: "DDG",
        color: (222, 102, 34),
    },
    LocalBookmark {
        title: "Kürüf en GitHub",
        url: "https://github.com/peputogamer2/kuruf",
        note: "Código fuente, documentación y notas de versión.",
        monogram: "GH",
        color: (96, 106, 128),
    },
    LocalBookmark {
        title: "uBlock Origin",
        url: "https://github.com/gorhill/uBlock",
        note: "Origen de la sintaxis de filtros que entiende el escudo.",
        monogram: "uB",
        color: (196, 86, 130),
    },
    LocalBookmark {
        title: "EasyList",
        url: "https://easylist.to/",
        note: "Lista de filtros de anuncios incluida en el catálogo.",
        monogram: "EL",
        color: (38, 166, 154),
    },
];

/// Dibuja la ventana de marcadores si está abierta.
pub(crate) fn window(
    app: &mut KurufApp,
    ctx: &egui::Context,
    pal: &Palette,
    actions: &mut Vec<Action>,
) {
    if !app.bookmarks_open {
        return;
    }
    let mut open = true;
    egui::Window::new("Marcadores")
        .id(egui::Id::unique("kuruf_bookmarks_window"))
        .open(&mut open)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(true)
        .default_size([620.0, 430.0])
        .min_size([440.0, 300.0])
        .frame(
            egui::Frame::new()
                .fill(pal.bg_panel)
                .stroke(Stroke::new(1.0, pal.border_strong))
                .corner_radius(16)
                .inner_margin(Margin::same(14))
                .shadow(popup_shadow(pal)),
        )
        .show(ctx, |ui| {
            ui.label(
                RichText::new(
                    "Atajos locales de Kürüf. Al pulsar uno se abre en la vista previa de la pestaña activa, sin descargar nada de la red.",
                )
                .size(12.0)
                .color(pal.text_muted),
            );
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .id_salt("kuruf_bookmarks_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut go: Option<&'static str> = None;
                    for bookmark in BOOKMARKS {
                        let (rect, response) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 58.0),
                            Sense::click(),
                        );
                        let hover_t = ui.ctx().animate_bool_with_time(
                            response.id.with("h"),
                            response.hovered(),
                            0.12,
                        );
                        if ui.is_rect_visible(rect) {
                            let fill = lerp_color(
                                pal.bg_panel,
                                pal.bg_card_hover,
                                hover_t,
                            );
                            let painter = ui.painter();
                            painter.rect_filled(rect, CornerRadius::same(10), fill);
                            if hover_t > 0.01 {
                                painter.rect_stroke(
                                    rect,
                                    CornerRadius::same(10),
                                    Stroke::new(
                                        1.0,
                                        lerp_color(pal.border, pal.border_strong, hover_t),
                                    ),
                                    StrokeKind::Inside,
                                );
                            }
                            let (r, g, b) = bookmark.color;
                            let box_rect = egui::Rect::from_center_size(
                                pos2(rect.left() + 28.0, rect.center().y),
                                vec2(32.0, 32.0),
                            );
                            painter.rect_filled(
                                box_rect,
                                CornerRadius::same(9),
                                egui::Color32::from_rgb(r, g, b),
                            );
                            painter.text(
                                box_rect.center(),
                                Align2::CENTER_CENTER,
                                bookmark.monogram,
                                FontId::proportional(if bookmark.monogram.len() > 2 { 10.0 } else { 12.0 }),
                                egui::Color32::from_rgb(245, 250, 255),
                            );
                            painter.text(
                                pos2(rect.left() + 56.0, rect.top() + 19.0),
                                Align2::LEFT_CENTER,
                                bookmark.title,
                                FontId::proportional(14.0),
                                pal.text,
                            );
                            painter.text(
                                pos2(rect.left() + 56.0, rect.top() + 38.0),
                                Align2::LEFT_CENTER,
                                format!("{} · {}", bookmark.url, bookmark.note),
                                FontId::proportional(11.0),
                                pal.text_muted,
                            );
                        }
                        if response.clicked() {
                            go = Some(bookmark.url);
                        }
                    }
                    if let Some(url) = go {
                        actions.push(Action::Navigate(url.to_string()));
                        actions.push(Action::CloseBookmarks);
                    }
                });
        });
    if !open {
        actions.push(Action::CloseBookmarks);
    }
}
