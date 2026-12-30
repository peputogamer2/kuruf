// SPDX-License-Identifier: GPL-3.0-or-later
//! Página de nueva pestaña de Kürüf, al estilo Brave: fondo degradado con aurora
//! celeste (viento), marca grande con lema, buscador central en píldora, fila de
//! accesos locales (sin red), tarjeta de estadísticas reales del escudo y tarjeta
//! sobria «Acerca de Kürüf» (sin promos, sin VPN, sin tokens).

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Mesh, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2,
};

use crate::tabs::shield_overview;
use crate::theme::Palette;
use crate::widgets::{
    badge, fit_text, format_bytes, format_count, lerp_color, paint_icon, paint_radial_glow,
    paint_wind_emblem, primary_button, text_width, Icon,
};
use crate::{KurufApp, SettingsSection, APP_NAME, TAGLINE, VERSION};

use super::Action;

/// Estimación honesta de ancho de banda ahorrado por petición bloqueada (60 KB).
pub const ESTIMATED_BYTES_PER_BLOCK: u64 = 60_000;
/// Estimación honesta de tiempo ahorrado por petición bloqueada (0,3 s).
pub const ESTIMATED_SECS_PER_BLOCK_X10: u64 = 3;

/// Pinta el fondo de la página de nueva pestaña: degradado noche y «aurora» con
/// manchas de luz celeste/azul verdoso y rachas de viento tenues. Todo procedural,
/// sin texturas ni red.
pub(crate) fn paint_background(ui: &Ui, pal: &Palette) {
    let rect = ui.max_rect();
    if rect.width() < 4.0 || rect.height() < 4.0 {
        return;
    }
    let painter = ui.painter();
    let w = rect.width();
    let h = rect.height();

    // Degradado vertical base.
    let (top, bottom) = if pal.dark {
        (Color32::from_rgb(12, 21, 34), Color32::from_rgb(7, 12, 19))
    } else {
        (
            Color32::from_rgb(245, 249, 254),
            Color32::from_rgb(230, 239, 249),
        )
    };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));

    // Aurora: manchas de luz radiales suaves.
    let k = if pal.dark { 1.0 } else { 0.5 };
    let glow = |r: u8, g: u8, b: u8, a: f32| {
        Color32::from_rgba_unmultiplied(r, g, b, (a * k).clamp(0.0, 255.0) as u8)
    };
    paint_radial_glow(
        painter,
        pos2(rect.left() + w * 0.20, rect.top() + h * 0.08),
        vec2(w * 0.46, h * 0.46),
        glow(66, 140, 255, 54.0),
        44,
    );
    paint_radial_glow(
        painter,
        pos2(rect.left() + w * 0.62, rect.top() + h * 0.00),
        vec2(w * 0.42, h * 0.40),
        glow(92, 200, 255, 62.0),
        44,
    );
    paint_radial_glow(
        painter,
        pos2(rect.left() + w * 0.92, rect.top() + h * 0.28),
        vec2(w * 0.36, h * 0.42),
        glow(64, 214, 190, 36.0),
        40,
    );
    paint_radial_glow(
        painter,
        pos2(rect.left() + w * 0.06, rect.top() + h * 0.62),
        vec2(w * 0.34, h * 0.44),
        glow(58, 110, 224, 28.0),
        36,
    );

    // Rachas de viento: tres curvas tenues cruzando la parte alta.
    let ribbons: [(f32, f32, u8); 3] = [(0.15, 0.045, 46), (0.22, 0.06, 30), (0.29, 0.04, 18)];
    for (i, (y, amp, alpha)) in ribbons.iter().enumerate() {
        let pts: Vec<_> = (0..=56)
            .map(|k| {
                let t = k as f32 / 56.0;
                let x = rect.left() + w * (0.04 + 0.92 * t);
                let yy = rect.top()
                    + h * (y + amp
                        * 0.5
                        * (t * std::f32::consts::TAU * 0.9 + i as f32 * 0.8).sin());
                pos2(x, yy)
            })
            .collect();
        painter.add(Shape::line(
            pts,
            Stroke::new(
                1.4,
                Color32::from_rgba_unmultiplied(
                    pal.accent.r(),
                    pal.accent.g(),
                    pal.accent.b(),
                    *alpha,
                ),
            ),
        ));
    }
}

/// Qué hace un acceso rápido de la página de nueva pestaña.
enum TileAction {
    Navigate(&'static str),
    Settings(SettingsSection),
    History,
}

/// Aspecto local (sin red) del icono de un acceso.
enum TileVisual {
    Monogram(&'static str, (u8, u8, u8)),
    Vector(Icon, (u8, u8, u8)),
}

/// Dibuja la página de nueva pestaña.
pub(crate) fn page(app: &mut KurufApp, ui: &mut Ui, pal: &Palette, actions: &mut Vec<Action>) {
    let overview = shield_overview(&app.shield);
    let blocked = app.shield.stats().blocked_total;
    let history_count = app.history.entries().len();
    let lite = !app.shield.filters_enabled();
    let query = &mut app.newtab_query;
    // Altura visible de la zona central (antes de entrar en el ScrollArea, donde
    // `available_height` ya no representa el viewport).
    let viewport_h = ui.available_height().clamp(220.0, 2200.0);

    egui::ScrollArea::vertical()
        .id_salt("kuruf_newtab_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let avail_w = ui.available_width();
            let col_w = (avail_w - 32.0).clamp(276.0, 940.0);
            let pad = ((avail_w - col_w) * 0.5).max(10.0);

            // Presupuesto vertical para repartir el espacio sobrante con holgura.
            let base_h = 430.0_f32;
            let extra = (viewport_h - base_h).max(0.0);
            let top = 10.0 + extra * 0.14;
            let gap_search = 14.0 + extra * 0.05;
            let gap_tiles = 16.0 + extra * 0.14;
            let gap_bottom = 14.0 + extra * 0.30;
            let bottom_pad = 10.0 + extra * 0.08;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    ui.add_space(top);

                    // --- Marca: emblema + «Kürüf» + lema ----------------------
                    let brand_font = FontId::proportional(46.0);
                    let brand_w = text_width(ui, APP_NAME, &brand_font);
                    let brand_total = 56.0 + 12.0 + brand_w;
                    ui.horizontal(|ui| {
                        ui.add_space(((col_w - brand_total) * 0.5).max(0.0));
                        let (emblem_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
                        paint_wind_emblem(ui.painter(), emblem_rect.center(), 27.0, pal);
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new(APP_NAME)
                                .size(46.0)
                                .strong()
                                .color(pal.text),
                        );
                    });
                    ui.add_space(2.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new(TAGLINE).size(16.0).color(pal.accent));
                    });
                    ui.add_space(gap_search);

                    // --- Buscador central en píldora ---------------------------
                    let search_w = (col_w * 0.72).clamp(300.0, 640.0);
                    if newtab_search(ui, query, search_w, pal) {
                        let text = query.trim().to_string();
                        if !text.is_empty() {
                            query.clear();
                            actions.push(Action::Navigate(text));
                        }
                    }
                    ui.add_space(gap_tiles);

                    // --- Accesos tipo tiles grandes ---------------------------
                    let tiles: Vec<(TileVisual, &'static str, TileAction)> = vec![
                        (
                            TileVisual::Monogram("GH", (96, 106, 128)),
                            "GitHub",
                            TileAction::Navigate("https://github.com/peputogamer2/kuruf"),
                        ),
                        (
                            TileVisual::Monogram("DDG", (222, 102, 34)),
                            "DuckDuckGo",
                            TileAction::Navigate("https://duckduckgo.com/"),
                        ),
                        (
                            TileVisual::Vector(Icon::Shield, (79, 214, 180)),
                            "Privacidad",
                            TileAction::Settings(SettingsSection::Privacidad),
                        ),
                        (
                            TileVisual::Vector(Icon::Lists, (92, 200, 255)),
                            "Listas",
                            TileAction::Settings(SettingsSection::Listas),
                        ),
                        (
                            TileVisual::Vector(Icon::History, (139, 157, 255)),
                            "Historial",
                            TileAction::History,
                        ),
                        (
                            TileVisual::Vector(Icon::Settings, (242, 184, 92)),
                            "Ajustes",
                            TileAction::Settings(SettingsSection::General),
                        ),
                    ];
                    let gap = 10.0;
                    let cols: usize = if col_w >= 720.0 {
                        6
                    } else if col_w >= 470.0 {
                        3
                    } else {
                        2
                    };
                    let tile_w = ((col_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                    for row in tiles.chunks(cols) {
                        ui.scope(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            ui.horizontal(|ui| {
                                for (visual, label, action) in row {
                                    if tile(ui, tile_w, visual, label, pal).clicked() {
                                        match action {
                                            TileAction::Navigate(url) => {
                                                actions.push(Action::Navigate((*url).to_string()));
                                            }
                                            TileAction::Settings(section) => {
                                                actions.push(Action::OpenSettings(*section));
                                            }
                                            TileAction::History => {
                                                actions.push(Action::OpenHistory)
                                            }
                                        }
                                    }
                                }
                            });
                        });
                        ui.add_space(gap);
                    }

                    ui.add_space((gap_bottom - gap).max(0.0));

                    // --- Fila inferior: estadísticas + «Acerca de Kürüf» ------
                    let gap = 12.0;
                    let stats_w = ((col_w - gap) * 0.60).floor();
                    let about_w = (col_w - gap - stats_w).max(160.0);
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.horizontal_top(|ui| {
                            stats_card(ui, stats_w, blocked, pal);
                            about_card(ui, about_w, &overview, lite, history_count, pal, actions);
                        });
                    });
                    ui.add_space(bottom_pad);
                });
                ui.add_space(pad);
            });
        });
}

/// Buscador central de la página de nueva pestaña. Devuelve `true` si se pulsó Intro.
fn newtab_search(ui: &mut Ui, query: &mut String, width: f32, pal: &Palette) -> bool {
    let id = egui::Id::unique("kuruf_newtab_search");
    let focused = ui.memory(|m| m.has_focus(id));
    let height = 46.0;
    let left = ((ui.available_width() - width) * 0.5).max(0.0);
    let mut submitted = false;
    ui.horizontal(|ui| {
        ui.add_space(left);
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        let hovered = ui.rect_contains_pointer(rect);
        let focus_t = ui
            .ctx()
            .animate_bool_with_time(id.with("focus"), focused, 0.14);
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(id.with("hover"), hovered && !focused, 0.12);
        {
            let painter = ui.painter();
            if focus_t > 0.01 || hover_t > 0.01 {
                let glow = Color32::from_rgba_unmultiplied(
                    pal.accent.r(),
                    pal.accent.g(),
                    pal.accent.b(),
                    (34.0 * focus_t + 10.0 * hover_t) as u8,
                );
                painter.rect_stroke(
                    rect.expand(4.0),
                    CornerRadius::same(27),
                    Stroke::new(9.0, glow),
                    StrokeKind::Middle,
                );
            }
            let fill = lerp_color(pal.bg_input, pal.bg_card, hover_t * 0.4);
            let border = lerp_color(
                lerp_color(pal.border, pal.border_strong, hover_t),
                pal.accent,
                focus_t,
            );
            painter.rect_filled(rect, CornerRadius::same(23), fill);
            painter.rect_stroke(
                rect,
                CornerRadius::same(23),
                Stroke::new(1.0 + 0.5 * focus_t, border),
                StrokeKind::Inside,
            );
        }
        let inner = rect.shrink2(vec2(18.0, 0.0));
        let mut content = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        content.spacing_mut().item_spacing.x = 10.0;
        let (icon_rect, _) = content.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
        paint_icon(content.painter(), icon_rect, Icon::Search, pal.text_muted);
        let edit = content.add(
            egui::TextEdit::singleline(query)
                .id(id)
                .frame(egui::Frame::new())
                .desired_width(content.available_width())
                .hint_text("Buscar con DuckDuckGo o escribe una dirección")
                .text_color(pal.text)
                .margin(egui::Margin::symmetric(0, 8)),
        );
        submitted = edit.lost_focus() && content.input(|i| i.key_pressed(egui::Key::Enter));
        if response.clicked() {
            edit.request_focus();
        }
    });
    submitted
}

/// Acceso rápido grande y redondeado, con hover animado y elevación sutil.
fn tile(
    ui: &mut Ui,
    width: f32,
    visual: &TileVisual,
    label: &str,
    pal: &Palette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width.max(96.0), 84.0), Sense::click());
    let hover_t =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    if ui.is_rect_visible(rect) {
        let (fill, border) = if pal.dark {
            (
                lerp_color(
                    Color32::from_rgba_unmultiplied(22, 39, 58, 190),
                    Color32::from_rgba_unmultiplied(34, 58, 84, 235),
                    hover_t,
                ),
                lerp_color(pal.border, pal.border_strong, hover_t),
            )
        } else {
            (
                lerp_color(pal.bg_card, pal.bg_card_hover, hover_t),
                lerp_color(pal.border, pal.border_strong, hover_t),
            )
        };
        let lift = 2.0 * hover_t;
        let card = rect.translate(vec2(0.0, -lift));
        let painter = ui.painter();
        // Sombra suave al elevarse.
        if hover_t > 0.01 {
            painter.rect_filled(
                rect.translate(vec2(0.0, 2.0)),
                CornerRadius::same(14),
                Color32::from_rgba_unmultiplied(0, 0, 0, (70.0 * hover_t) as u8),
            );
        }
        painter.rect_filled(card, CornerRadius::same(14), fill);
        painter.rect_stroke(
            card,
            CornerRadius::same(14),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        // Icono local.
        let ic = pos2(card.center().x, card.top() + 29.0);
        match visual {
            TileVisual::Monogram(text, (r, g, b)) => {
                let color = Color32::from_rgb(*r, *g, *b);
                let box_rect = Rect::from_center_size(ic, Vec2::splat(30.0));
                painter.rect_filled(box_rect, CornerRadius::same(9), color);
                let size = if text.len() > 2 { 9.5 } else { 12.0 };
                painter.text(
                    box_rect.center(),
                    Align2::CENTER_CENTER,
                    *text,
                    FontId::proportional(size),
                    Color32::from_rgb(245, 250, 255),
                );
            }
            TileVisual::Vector(icon, (r, g, b)) => {
                let color = Color32::from_rgb(*r, *g, *b);
                let soft = Color32::from_rgba_unmultiplied(*r, *g, *b, 42);
                painter.circle_filled(ic, 19.0, soft);
                paint_icon(
                    painter,
                    Rect::from_center_size(ic, Vec2::splat(20.0)),
                    *icon,
                    color,
                );
            }
        }
        let font = FontId::proportional(12.0);
        let shown = fit_text(ui, label, &font, card.width() - 14.0);
        ui.painter().text(
            pos2(card.center().x, card.top() + 63.0),
            Align2::CENTER_CENTER,
            shown,
            font,
            lerp_color(pal.text_muted, pal.text, hover_t),
        );
    }
    response.on_hover_text(match visual {
        TileVisual::Monogram(_, _) => format!("Abrir {label} en vista previa (sin red)"),
        TileVisual::Vector(_, _) => format!("{label}"),
    })
}

/// Tarjeta de estadísticas de la sesión: peticiones bloqueadas reales y dos
/// estimaciones honestas (ancho de banda y tiempo) etiquetadas como «estimado».
fn stats_card(ui: &mut Ui, width: f32, blocked: u64, pal: &Palette) {
    let bw = blocked.saturating_mul(ESTIMATED_BYTES_PER_BLOCK);
    let time = format_estimated_time(blocked);
    let bandwidth = format_estimated_bytes(bw);
    let frame = egui::Frame::new()
        .fill(stats_fill(pal))
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(16)
        .inner_margin(egui::Margin::symmetric(16, 14));
    frame
        .show(ui, |ui| {
            // `Frame` hereda el layout horizontal de la fila de tarjetas: se fuerza
            // una columna vertical para el contenido.
            ui.vertical(|ui| {
                ui.set_width((width - 34.0).max(120.0));
                ui.set_min_height(124.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    crate::widgets::paint_shield(
                        ui.painter(),
                        r.center(),
                        7.0,
                        Some(pal.accent),
                        None,
                        Some(pal.bg_panel),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new("Tu escudo en esta sesión")
                            .size(12.5)
                            .strong()
                            .color(pal.text),
                    );
                });
                ui.add_space(10.0);
                let inner_w = ui.available_width();
                ui.columns(3, |cols| {
                    metric_column(
                        &mut cols[0],
                        &format_count(blocked as usize),
                        "Rastreadores y anuncios bloqueados",
                        pal,
                    );
                    metric_column(
                        &mut cols[1],
                        &bandwidth,
                        "Ancho de banda ahorrado (estimado)",
                        pal,
                    );
                    metric_column(
                        &mut cols[2],
                        &time,
                        "Tiempo ahorrado (estimado)",
                        pal,
                    );
                });
                ui.add_space(6.0);
                let note = "Estimación orientativa: 60 KB y 0,3 s por petición bloqueada.";
                let shown = fit_text(ui, note, &FontId::proportional(10.5), inner_w);
                ui.label(
                    egui::RichText::new(shown)
                        .size(10.5)
                        .color(pal.text_faint),
                )
                .on_hover_text(note);
            });
        })
        .response
        .on_hover_text(
            "Cifras reales del escudo en este proceso. El ancho de banda y el tiempo son estimaciones orientativas (60 KB y 0,3 s por bloqueo).",
        );
}

fn stats_fill(pal: &Palette) -> Color32 {
    if pal.dark {
        Color32::from_rgba_unmultiplied(18, 32, 49, 225)
    } else {
        pal.bg_card
    }
}

fn metric_column(ui: &mut Ui, value: &str, label: &str, pal: &Palette) {
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        ui.label(
            egui::RichText::new(value)
                .size(25.0)
                .strong()
                .color(pal.text),
        );
        ui.add_space(3.0);
        ui.add(
            egui::Label::new(egui::RichText::new(label).size(11.0).color(pal.text_muted)).wrap(),
        );
    });
}

/// Tarjeta sobria «Acerca de Kürüf» con el estado del escudo (en lugar de promos).
#[allow(clippy::too_many_arguments)]
fn about_card(
    ui: &mut Ui,
    width: f32,
    overview: &crate::ShieldOverview,
    lite: bool,
    history_count: usize,
    pal: &Palette,
    actions: &mut Vec<Action>,
) {
    let frame = egui::Frame::new()
        .fill(stats_fill(pal))
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(16)
        .inner_margin(egui::Margin::symmetric(16, 14));
    frame.show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width((width - 34.0).max(120.0));
            ui.set_min_height(124.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                crate::widgets::paint_icon(ui.painter(), r, Icon::Info, pal.accent);
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("Acerca de Kürüf")
                        .size(13.0)
                        .strong()
                        .color(pal.text),
                );
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if lite {
                    badge(ui, "Filtrado en pausa", pal.warning, pal.warning_soft);
                } else {
                    badge(ui, "Escudo activo", pal.success, pal.success_soft);
                }
                badge(
                    ui,
                    &format!("v{VERSION}"),
                    pal.text_muted,
                    pal.bg_card_hover,
                );
            });
            ui.add_space(8.0);
            let lists_line = format!(
                "{} · {} reglas cargadas",
                crate::widgets::count_phrase(
                    overview.lists_loaded,
                    "lista activa",
                    "listas activas"
                ),
                format_count(
                    overview.network_filters
                        + overview.cosmetic_filters
                        + overview.scriptlet_filters
                        + overview.html_filters
                )
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(lists_line)
                        .size(12.0)
                        .color(pal.text_muted),
                )
                .wrap(),
            );
            let hist_line = if history_count == 1 {
                "1 visita en el historial local".to_string()
            } else {
                format!("{history_count} visitas en el historial local")
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(hist_line)
                        .size(11.5)
                        .color(pal.text_faint),
                )
                .wrap(),
            );
            ui.add_space(10.0);
            if primary_button(ui, "Abrir panel del escudo", pal).clicked() {
                actions.push(Action::ToggleShieldPanel);
            }
        });
    });
}

/// Formatea los bytes estimados ahorrados (60 KB por bloqueo) de forma legible.
pub fn format_estimated_bytes(bytes: u64) -> String {
    format_bytes(bytes.min(usize::MAX as u64) as usize)
}

/// Formatea el tiempo estimado ahorrado (0,3 s por bloqueo): «0 s», «45 s»,
/// «12,5 min», «1,4 h».
pub fn format_estimated_time(blocked: u64) -> String {
    // Décimas de segundo para evitar errores de coma flotante.
    let tenths = blocked.saturating_mul(ESTIMATED_SECS_PER_BLOCK_X10);
    let secs = tenths as f64 / 10.0;
    if secs < 60.0 {
        if tenths % 10 == 0 {
            format!("{} s", tenths / 10)
        } else {
            format!("{secs:.1} s").replace('.', ",")
        }
    } else if secs < 3600.0 {
        format!("{:.1} min", secs / 60.0).replace('.', ",")
    } else {
        format!("{:.1} h", secs / 3600.0).replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_are_honest_and_formatted() {
        assert_eq!(format_estimated_time(0), "0 s");
        assert_eq!(format_estimated_time(10), "3 s");
        assert_eq!(format_estimated_time(1), "0,3 s");
        assert_eq!(format_estimated_time(200), "1,0 min");
        assert_eq!(format_estimated_time(12_000), "1,0 h");
        assert_eq!(format_estimated_bytes(0), "0 B");
        assert_eq!(format_estimated_bytes(60_000), "58,6 KB");
        assert_eq!(format_estimated_bytes(60_000 * 100), "5,7 MB");
    }
}
