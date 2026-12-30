// SPDX-License-Identifier: GPL-3.0-or-later
//! Widgets e iconos propios de Kürüf dibujados con el pintor de egui.
//!
//! Se dibujan a mano (trazos vectoriales) para no depender de fuentes de iconos ni
//! recursos externos: la interfaz se ve igual en cualquier máquina y no descarga nada.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Response, Sense,
    Shape, Stroke, StrokeKind, Ui, Vec2,
};

use crate::theme::Palette;

/// Interpola dos colores (RGBA sin premultiplicar) con el factor `t` en `0..=1`.
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    let (ar, ag, ab, aa) = (a.r(), a.g(), a.b(), a.a());
    let (br, bg, bb, ba) = (b.r(), b.g(), b.b(), b.a());
    Color32::from_rgba_unmultiplied(mix(ar, br), mix(ag, bg), mix(ab, bb), mix(aa, ba))
}

/// Iconos vectoriales disponibles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// Flecha atrás.
    Back,
    /// Flecha adelante.
    Forward,
    /// Recargar.
    Reload,
    /// Inicio.
    Home,
    /// Escudo.
    Shield,
    /// Menú hamburguesa.
    Menu,
    /// Cerrar (×).
    Close,
    /// Añadir (+).
    Plus,
    /// Candado.
    Lock,
    /// Aviso (triángulo con exclamación).
    Warning,
    /// Globo terráqueo.
    Globe,
    /// Lupa.
    Search,
    /// Engranaje de ajustes.
    Settings,
    /// Reloj de historial.
    History,
    /// Listas.
    Lists,
    /// Información.
    Info,
    /// Marca de verificación.
    Check,
    /// Marcador (cinta).
    Bookmark,
}

fn arc_points(center: Pos2, radius: f32, start_deg: f32, end_deg: f32, steps: usize) -> Vec<Pos2> {
    let steps = steps.max(2);
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = (start_deg + (end_deg - start_deg) * t).to_radians();
            pos2(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect()
}

/// Puntos del contorno de un escudo centrado en `c` con semiancho `r` (convexo).
fn shield_points(c: Pos2, r: f32) -> Vec<Pos2> {
    let p = |x: f32, y: f32| pos2(c.x + x * r, c.y + y * r);
    vec![
        p(0.0, -0.98),
        p(0.78, -0.74),
        p(0.86, -0.04),
        p(0.68, 0.46),
        p(0.0, 0.98),
        p(-0.68, 0.46),
        p(-0.86, -0.04),
        p(-0.78, -0.74),
    ]
}

/// Dibuja un escudo (contorno, relleno o ambos) con una marca de verificación opcional.
pub fn paint_shield(
    painter: &egui::Painter,
    center: Pos2,
    half_width: f32,
    fill: Option<Color32>,
    outline: Option<(Color32, f32)>,
    check: Option<Color32>,
) {
    let pts = shield_points(center, half_width);
    match (fill, outline) {
        (Some(fill), Some((color, width))) => {
            painter.add(Shape::convex_polygon(pts, fill, Stroke::new(width, color)));
        }
        (Some(fill), None) => {
            painter.add(Shape::convex_polygon(pts, fill, Stroke::NONE));
        }
        (None, Some((color, width))) => {
            painter.add(Shape::convex_polygon(
                pts,
                Color32::TRANSPARENT,
                Stroke::new(width, color),
            ));
        }
        (None, None) => {}
    }
    if let Some(check_color) = check {
        let r = half_width;
        let a = pos2(center.x - 0.34 * r, center.y + 0.02 * r);
        let b = pos2(center.x - 0.06 * r, center.y + 0.30 * r);
        let c = pos2(center.x + 0.40 * r, center.y - 0.24 * r);
        let w = (r * 0.24).clamp(1.6, 2.8);
        painter.add(Shape::line(vec![a, b, c], Stroke::new(w, check_color)));
    }
}

/// Dibuja el icono `icon` dentro de `rect` con el color `color`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()).max(4.0);
    let sw = (s * 0.1).clamp(1.35, 2.2);
    let stroke = Stroke::new(sw, color);
    let p = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    let line = |pts: Vec<Pos2>| {
        painter.add(Shape::line(pts, stroke));
    };
    match icon {
        Icon::Back => line(vec![p(0.16, -0.32), p(-0.16, 0.0), p(0.16, 0.32)]),
        Icon::Forward => line(vec![p(-0.16, -0.32), p(0.16, 0.0), p(-0.16, 0.32)]),
        Icon::Reload => {
            let r = 0.28 * s;
            let start = 42.0_f32;
            let end = 322.0_f32;
            let pts = arc_points(c, r, start, end, 22);
            let tip = *pts.last().unwrap_or(&c);
            line(pts);
            // Punta de flecha en el extremo (sentido horario).
            let tangent = (end + 90.0).to_radians();
            let wing = 0.2 * s;
            for delta in [-0.6_f32, 0.6_f32] {
                let a = tangent + std::f32::consts::PI + delta;
                painter.line_segment(
                    [tip, pos2(tip.x + wing * a.cos(), tip.y + wing * a.sin())],
                    stroke,
                );
            }
        }
        Icon::Home => {
            line(vec![p(-0.34, -0.02), p(0.0, -0.33), p(0.34, -0.02)]);
            line(vec![
                p(-0.27, -0.06),
                p(-0.27, 0.30),
                p(-0.09, 0.30),
                p(-0.09, 0.12),
                p(0.09, 0.12),
                p(0.09, 0.30),
                p(0.27, 0.30),
                p(0.27, -0.06),
            ]);
        }
        Icon::Shield => {
            let pts = shield_points(c, 0.36 * s);
            painter.add(Shape::convex_polygon(
                pts,
                Color32::TRANSPARENT,
                Stroke::new(sw, color),
            ));
        }
        Icon::Menu => {
            for dy in [-0.25_f32, 0.0, 0.25] {
                painter.line_segment([p(-0.32, dy), p(0.32, dy)], stroke);
            }
        }
        Icon::Close => {
            painter.line_segment([p(-0.26, -0.26), p(0.26, 0.26)], stroke);
            painter.line_segment([p(-0.26, 0.26), p(0.26, -0.26)], stroke);
        }
        Icon::Plus => {
            painter.line_segment([p(-0.3, 0.0), p(0.3, 0.0)], stroke);
            painter.line_segment([p(0.0, -0.3), p(0.0, 0.3)], stroke);
        }
        Icon::Lock => {
            let body = Rect::from_center_size(p(0.0, 0.11), vec2(0.52 * s, 0.40 * s));
            painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Middle);
            let arc = arc_points(p(0.0, -0.08), 0.17 * s, 180.0, 360.0, 14);
            line(arc);
            painter.circle_filled(p(0.0, 0.10), 0.055 * s, color);
        }
        Icon::Warning => {
            let pts = vec![p(0.0, -0.32), p(0.35, 0.29), p(-0.35, 0.29)];
            painter.add(Shape::closed_line(pts, stroke));
            painter.line_segment([p(0.0, -0.11), p(0.0, 0.10)], stroke);
            painter.circle_filled(p(0.0, 0.20), 0.045 * s, color);
        }
        Icon::Globe => {
            painter.circle_stroke(c, 0.32 * s, stroke);
            painter.line_segment([p(-0.32, 0.0), p(0.32, 0.0)], stroke);
            let meridian: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    p(0.14 * a.sin(), -0.32 * a.cos())
                })
                .collect();
            line(meridian);
        }
        Icon::Search => {
            painter.circle_stroke(p(-0.06, -0.06), 0.22 * s, stroke);
            painter.line_segment([p(0.10, 0.10), p(0.32, 0.32)], stroke);
        }
        Icon::Settings => {
            painter.circle_stroke(c, 0.13 * s, stroke);
            painter.circle_stroke(c, 0.24 * s, Stroke::new(sw * 0.85, color));
            for k in 0..8 {
                let a = (k as f32 * 45.0).to_radians();
                let dir = vec2(a.cos(), a.sin());
                painter.line_segment(
                    [
                        pos2(c.x + dir.x * 0.24 * s, c.y + dir.y * 0.24 * s),
                        pos2(c.x + dir.x * 0.35 * s, c.y + dir.y * 0.35 * s),
                    ],
                    stroke,
                );
            }
        }
        Icon::History => {
            painter.circle_stroke(c, 0.32 * s, stroke);
            line(vec![p(0.0, -0.18), p(0.0, 0.0), p(0.13, 0.07)]);
        }
        Icon::Lists => {
            for dy in [-0.24_f32, 0.0, 0.24] {
                painter.circle_filled(p(-0.28, dy), 0.05 * s, color);
                painter.line_segment([p(-0.13, dy), p(0.32, dy)], stroke);
            }
        }
        Icon::Info => {
            painter.circle_stroke(c, 0.32 * s, stroke);
            painter.line_segment([p(0.0, -0.02), p(0.0, 0.19)], stroke);
            painter.circle_filled(p(0.0, -0.17), 0.05 * s, color);
        }
        Icon::Check => line(vec![p(-0.28, 0.02), p(-0.08, 0.22), p(0.30, -0.22)]),
        Icon::Bookmark => {
            let pts = vec![
                p(-0.24, -0.32),
                p(0.24, -0.32),
                p(0.24, 0.33),
                p(0.0, 0.14),
                p(-0.24, 0.33),
            ];
            line(pts);
        }
    }
}

/// Botón de icono con hover circular animado y tooltip.
pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    active: bool,
    enabled: bool,
    tooltip: &str,
) -> Response {
    let pal = Palette::for_ui(ui);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), sense);
    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let hover_t =
            ui.ctx()
                .animate_bool_with_time(response.id.with("hover"), hovered && !active, 0.1);
        let active_t = ui
            .ctx()
            .animate_bool_with_time(response.id.with("active"), active, 0.12);
        let radius = CornerRadius::same((size * 0.5).round().clamp(4.0, 255.0) as u8);
        let hover_bg = pal.bg_card_hover;
        let base = Color32::from_rgba_unmultiplied(
            hover_bg.r(),
            hover_bg.g(),
            hover_bg.b(),
            (hover_t * hover_bg.a() as f32) as u8,
        );
        let bg = lerp_color(base, pal.accent_soft, active_t);
        if bg.a() > 2 {
            ui.painter().rect_filled(rect, radius, bg);
        }
        let idle_color = if enabled {
            pal.text_muted
        } else {
            pal.text_faint
        };
        let hover_color = if enabled { pal.text } else { pal.text_faint };
        let color = lerp_color(
            lerp_color(idle_color, hover_color, hover_t),
            pal.accent,
            active_t,
        );
        paint_icon(ui.painter(), rect.shrink(size * 0.27), icon, color);
    }
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

/// Interruptor deslizante (switch) de 40×22 px con animación suave.
pub fn switch(ui: &mut Ui, on: &mut bool, enabled: bool) -> Response {
    let pal = Palette::for_ui(ui);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(vec2(40.0, 22.0), sense);
    if enabled && response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let on_t = ui
            .ctx()
            .animate_bool_with_time(response.id.with("knob"), *on, 0.14);
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(response.id.with("hover"), hovered, 0.1);
        // Ranura: de borde apagado a acento celeste.
        let off_track = lerp_color(pal.border, pal.border_strong, hover_t);
        let on_track = lerp_color(pal.accent, pal.accent_strong, hover_t);
        let mut track = lerp_color(off_track, on_track, on_t);
        if !enabled {
            track = pal.border;
        }
        ui.painter()
            .rect_filled(rect, CornerRadius::same(11), track);
        let r = 8.0;
        let left_cx = rect.left() + r + 3.0;
        let right_cx = rect.right() - r - 3.0;
        let cx = left_cx + (right_cx - left_cx) * on_t;
        let off_knob = if enabled {
            pal.text_muted
        } else {
            pal.text_faint
        };
        let knob = if enabled {
            lerp_color(off_knob, pal.bg_panel, on_t)
        } else {
            pal.text_faint
        };
        ui.painter()
            .circle_filled(pos2(cx, rect.center().y), r, knob);
        if enabled && hovered {
            ui.painter().circle_stroke(
                pos2(cx, rect.center().y),
                r + 1.5,
                Stroke::new(1.0, pal.accent_ghost),
            );
        }
    }
    response
}

/// Mancha de luz radial suave (aurora) mediante un abanico de triángulos con
/// degradado de color; el borde se funde con el fondo.
pub fn paint_radial_glow(
    painter: &egui::Painter,
    center: Pos2,
    radii: Vec2,
    color: Color32,
    segments: usize,
) {
    let segments = segments.max(8);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    let edge = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
    for i in 0..segments {
        let a = i as f32 / segments as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(
            pos2(center.x + radii.x * a.cos(), center.y + radii.y * a.sin()),
            edge,
        );
    }
    for i in 0..segments {
        let next = (i + 1) % segments;
        mesh.add_triangle(0, 1 + i as u32, 1 + next as u32);
    }
    painter.add(Shape::mesh(mesh));
}

/// Dibuja un «favicon» local (sin red): cuadrado redondeado de color derivado del
/// dominio con su inicial, o el emblema de Kürüf para la página de nueva pestaña.
pub fn paint_favicon(painter: &egui::Painter, rect: Rect, host: Option<&str>, pal: &Palette) {
    let radius = CornerRadius::same((rect.width() * 0.3).round().clamp(2.0, 8.0) as u8);
    match host.filter(|h| !h.is_empty()) {
        Some(host) => {
            let clean = host.trim_start_matches("www.").to_ascii_lowercase();
            let label = clean
                .split('.')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(&clean);
            // Color determinista a partir del dominio.
            let mut hash: u32 = 2166136261;
            for b in clean.bytes() {
                hash ^= b as u32;
                hash = hash.wrapping_mul(16777619);
            }
            let palette: [(u8, u8, u8); 7] = [
                (66, 133, 214),
                (38, 166, 154),
                (124, 108, 224),
                (219, 138, 60),
                (196, 86, 130),
                (62, 150, 96),
                (86, 132, 168),
            ];
            let (r, g, b) = palette[(hash as usize) % palette.len()];
            let fill = if pal.dark {
                Color32::from_rgb(
                    (r as f32 * 0.82) as u8,
                    (g as f32 * 0.82) as u8,
                    (b as f32 * 0.82) as u8,
                )
            } else {
                Color32::from_rgb(r, g, b)
            };
            painter.rect_filled(rect, radius, fill);
            let letter: String = label
                .chars()
                .next()
                .map(|c| c.to_uppercase().collect())
                .unwrap_or_else(|| "?".to_string());
            let size = rect.height() * 0.68;
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                letter,
                FontId::proportional(size),
                Color32::from_rgb(245, 250, 255),
            );
        }
        None => {
            painter.rect_filled(rect, radius, pal.accent_soft);
            let c = rect.center();
            let r = rect.width() * 0.30;
            painter.circle_stroke(c, r * 1.25, Stroke::new(1.4, pal.accent));
            let sw = (r * 0.28).max(1.2);
            let p = |x: f32, y: f32| pos2(c.x + x * r, c.y + y * r);
            painter.line_segment(
                [p(-0.75, -0.15), p(0.45, -0.15)],
                Stroke::new(sw, pal.accent),
            );
            painter.line_segment([p(-0.55, 0.25), p(0.25, 0.25)], Stroke::new(sw, pal.accent));
        }
    }
}

/// Etiqueta tipo píldora (badge) con texto corto.
pub fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) -> Response {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(11.0).strong().color(fg));
        })
        .response
}

/// Tarjeta de ancho completo con fondo, borde y esquinas redondeadas.
pub fn card<R>(ui: &mut Ui, pal: &Palette, fill: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(12)
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            // La tarjeta ocupa todo el ancho disponible de la columna, aunque su
            // contenido sea corto.
            let full = ui.available_width();
            ui.set_min_width(full);
            add(ui)
        })
        .inner
}

/// Frase con concordancia singular/plural: `count_phrase(1, "lista activa",
/// "listas activas")` → «1 lista activa».
pub fn count_phrase(n: usize, singular: &str, plural: &str) -> String {
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{} {plural}", format_count(n))
    }
}

/// Encabezado de sección en mayúsculas pequeñas.
pub fn section_title(ui: &mut Ui, text: &str) {
    let pal = Palette::for_ui(ui);
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(11.0)
            .strong()
            .color(pal.text_muted),
    );
}

/// Mide el ancho de `text` con la fuente `font`.
pub fn text_width(ui: &Ui, text: &str, font: &FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x
}

/// Recorta `text` con `…` para que quepa en `max_width` píxeles con la fuente `font`.
pub fn fit_text(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    if text_width(ui, text, font) <= max_width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        if text_width(ui, &candidate, font) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut out: String = chars[..lo].iter().collect();
    out.push('…');
    out
}

/// Formatea un contador con separador de miles (`.`): `1234567` → `1.234.567`.
pub fn format_count(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Formatea un tamaño en bytes de forma legible (`1,2 KB`, `3,4 MB`, `1,1 GB`).
pub fn format_bytes(n: usize) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let nf = n as f64;
    if nf < KB {
        format!("{n} B")
    } else if nf < MB {
        format!("{:.1} KB", nf / KB).replace('.', ",")
    } else if nf < GB {
        format!("{:.1} MB", nf / MB).replace('.', ",")
    } else {
        format!("{:.1} GB", nf / GB).replace('.', ",")
    }
}

/// Elemento de menú desplegable (icono + texto, con resaltado al pasar el ratón).
pub fn menu_item(ui: &mut Ui, icon: Icon, label: &str, pal: &Palette, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(236.0, 32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        if hovered {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(8), pal.bg_card_hover);
        }
        let icon_rect =
            Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(16.0));
        paint_icon(
            ui.painter(),
            icon_rect,
            icon,
            if hovered { pal.accent } else { pal.text_muted },
        );
        ui.painter().text(
            pos2(rect.left() + 40.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(14.0),
            if hovered { pal.accent } else { pal.text },
        );
        if active {
            ui.painter()
                .circle_filled(pos2(rect.right() - 14.0, rect.center().y), 3.5, pal.accent);
        }
    }
    response
}

/// Dibuja el emblema del viento de Kürüf: círculo con tres rachas que se curvan.
pub fn paint_wind_emblem(painter: &egui::Painter, center: Pos2, radius: f32, pal: &Palette) {
    // Halo y disco.
    painter.circle_filled(center, radius + 7.0, pal.accent_ghost);
    painter.circle_filled(center, radius, pal.bg_card);
    painter.circle_stroke(center, radius, Stroke::new(2.0, pal.accent));
    let r = radius;
    let sw = (r * 0.085).clamp(1.8, 3.6);
    let stroke = Stroke::new(sw, pal.accent);
    let p = |x: f32, y: f32| pos2(center.x + x * r, center.y + y * r);

    // Racha superior: recta y rizo hacia arriba.
    let mut top: Vec<Pos2> = (-12..=4)
        .map(|i| p(-0.58 + i as f32 * 0.05, -0.24))
        .collect();
    top.extend(arc_points(p(0.22, -0.42), 0.18 * r, 90.0, -150.0, 14));
    painter.add(Shape::line(top, stroke));

    // Racha central: la más larga.
    let mut mid: Vec<Pos2> = (-14..=6)
        .map(|i| p(-0.70 + i as f32 * 0.05, 0.02))
        .collect();
    mid.extend(arc_points(p(0.34, -0.15), 0.17 * r, 90.0, -70.0, 14));
    painter.add(Shape::line(mid, stroke));

    // Racha inferior: corta.
    let mut bottom: Vec<Pos2> = (-10..=0)
        .map(|i| p(-0.50 + i as f32 * 0.05, 0.28))
        .collect();
    bottom.extend(arc_points(p(0.00, 0.13), 0.15 * r, 90.0, -35.0, 12));
    painter.add(Shape::line(
        bottom,
        Stroke::new(sw * 0.9, pal.accent_strong),
    ));
}

/// Botón principal (acento) con texto de alto contraste.
pub fn primary_button(ui: &mut Ui, label: &str, pal: &Palette) -> Response {
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .strong()
                .size(13.5)
                .color(pal.bg_panel),
        )
        .fill(pal.accent)
        .stroke(Stroke::NONE)
        .corner_radius(9)
        .min_size(vec2(0.0, 30.0)),
    )
}

/// Botón secundario (fondo de tarjeta con borde).
pub fn secondary_button(ui: &mut Ui, label: &str, pal: &Palette) -> Response {
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(13.0).color(pal.text))
            .fill(pal.bg_card)
            .stroke(Stroke::new(1.0, pal.border_strong))
            .corner_radius(9)
            .min_size(vec2(0.0, 30.0)),
    )
}

/// Botón de peligro (texto rojo sobre fondo suave).
pub fn danger_button(ui: &mut Ui, label: &str, pal: &Palette) -> Response {
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(13.0).color(pal.danger))
            .fill(pal.danger_soft)
            .stroke(Stroke::new(1.0, pal.danger))
            .corner_radius(9)
            .min_size(vec2(0.0, 30.0)),
    )
}

/// Sombra suave para menús y ventanas flotantes.
pub fn popup_shadow(pal: &Palette) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 5],
        blur: 18,
        spread: 0,
        color: pal.shadow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_helpers() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1000), "1.000");
        assert_eq!(format_count(1_234_567), "1.234.567");
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1,5 KB");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3,0 MB");
    }

    #[test]
    fn shield_points_are_convex_clockwise() {
        let pts = shield_points(pos2(0.0, 0.0), 10.0);
        assert_eq!(pts.len(), 8);
        for i in 0..pts.len() {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            let c = pts[(i + 2) % pts.len()];
            let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
            assert!(cross >= 0.0, "vértice {i} no convexo: {cross}");
        }
    }
}
