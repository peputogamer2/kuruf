// SPDX-License-Identifier: GPL-3.0-or-later
//! Temas visuales de Kürüf: `kuruf-dark` (azul pizarra muy oscuro con acento celeste
//! viento) y `kuruf-light` (claro y limpio), más el modo `system`.
//!
//! Los temas son [`egui::Visuals`] personalizados; no se descarga ninguna fuente ni
//! recurso externo (se usan las fuentes por defecto de egui, que incluyen acentos y
//! diéresis).

use eframe::egui::style::{WidgetVisuals, Widgets};
use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Theme,
    Visuals,
};

/// Nombre del tema oscuro.
pub const THEME_DARK: &str = "kuruf-dark";
/// Nombre del tema claro.
pub const THEME_LIGHT: &str = "kuruf-light";
/// Nombre del tema que sigue al sistema.
pub const THEME_SYSTEM: &str = "system";

/// Paleta de color de la interfaz para un tema concreto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// `true` para el tema oscuro.
    pub dark: bool,
    /// Fondo de la zona de contenido.
    pub bg: Color32,
    /// Fondo más profundo (tira de pestañas, franjas).
    pub bg_deep: Color32,
    /// Fondo de barras y paneles.
    pub bg_panel: Color32,
    /// Fondo de tarjetas.
    pub bg_card: Color32,
    /// Fondo de tarjetas/elementos en hover.
    pub bg_card_hover: Color32,
    /// Fondo de campos de texto.
    pub bg_input: Color32,
    /// Borde normal.
    pub border: Color32,
    /// Borde resaltado.
    pub border_strong: Color32,
    /// Texto principal.
    pub text: Color32,
    /// Texto secundario.
    pub text_muted: Color32,
    /// Texto terciario / deshabilitado.
    pub text_faint: Color32,
    /// Acento celeste viento.
    pub accent: Color32,
    /// Acento resaltado (hover).
    pub accent_strong: Color32,
    /// Fondo suave con tinte de acento (selección).
    pub accent_soft: Color32,
    /// Halo casi transparente de acento.
    pub accent_ghost: Color32,
    /// Color de éxito / sitio de confianza.
    pub success: Color32,
    /// Fondo suave de éxito.
    pub success_soft: Color32,
    /// Color de aviso.
    pub warning: Color32,
    /// Fondo suave de aviso.
    pub warning_soft: Color32,
    /// Color de error / bloqueo.
    pub danger: Color32,
    /// Fondo suave de error.
    pub danger_soft: Color32,
    /// Sombra de ventanas y menús.
    pub shadow: Color32,
    /// Fondo de bloques de código.
    pub code_bg: Color32,
    /// Fondo elevado de la pestaña activa.
    pub tab_active: Color32,
}

impl Palette {
    /// Construye la paleta del tema oscuro (`true`) o claro (`false`).
    ///
    /// Tema oscuro «noche»: noche `#0b121a`, pizarra `#111c28`, superficie `#16273a`,
    /// acento celeste viento `#5cc8ff` y texto `#e6f1f7`.
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                bg: Color32::from_rgb(11, 18, 26),
                bg_deep: Color32::from_rgb(7, 12, 18),
                bg_panel: Color32::from_rgb(17, 28, 40),
                bg_card: Color32::from_rgb(22, 39, 58),
                bg_card_hover: Color32::from_rgb(29, 50, 72),
                bg_input: Color32::from_rgb(13, 22, 32),
                border: Color32::from_rgb(34, 56, 78),
                border_strong: Color32::from_rgb(47, 77, 107),
                text: Color32::from_rgb(230, 241, 247),
                text_muted: Color32::from_rgb(147, 169, 189),
                text_faint: Color32::from_rgb(95, 120, 145),
                accent: Color32::from_rgb(92, 200, 255),
                accent_strong: Color32::from_rgb(138, 217, 255),
                accent_soft: Color32::from_rgba_unmultiplied(92, 200, 255, 40),
                accent_ghost: Color32::from_rgba_unmultiplied(92, 200, 255, 15),
                success: Color32::from_rgb(79, 214, 180),
                success_soft: Color32::from_rgba_unmultiplied(79, 214, 180, 34),
                warning: Color32::from_rgb(242, 184, 92),
                warning_soft: Color32::from_rgba_unmultiplied(242, 184, 92, 30),
                danger: Color32::from_rgb(255, 107, 129),
                danger_soft: Color32::from_rgba_unmultiplied(255, 107, 129, 32),
                shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 170),
                code_bg: Color32::from_rgb(10, 18, 27),
                tab_active: Color32::from_rgb(26, 39, 53),
            }
        } else {
            Self {
                dark: false,
                bg: Color32::from_rgb(243, 247, 252),
                bg_deep: Color32::from_rgb(230, 238, 247),
                bg_panel: Color32::from_rgb(255, 255, 255),
                bg_card: Color32::from_rgb(255, 255, 255),
                bg_card_hover: Color32::from_rgb(238, 244, 251),
                bg_input: Color32::from_rgb(245, 249, 253),
                border: Color32::from_rgb(213, 224, 237),
                border_strong: Color32::from_rgb(179, 198, 218),
                text: Color32::from_rgb(19, 32, 46),
                text_muted: Color32::from_rgb(84, 105, 127),
                text_faint: Color32::from_rgb(135, 152, 171),
                accent: Color32::from_rgb(15, 143, 216),
                accent_strong: Color32::from_rgb(11, 116, 179),
                accent_soft: Color32::from_rgba_unmultiplied(15, 143, 216, 30),
                accent_ghost: Color32::from_rgba_unmultiplied(15, 143, 216, 14),
                success: Color32::from_rgb(14, 143, 114),
                success_soft: Color32::from_rgba_unmultiplied(14, 143, 114, 24),
                warning: Color32::from_rgb(168, 105, 11),
                warning_soft: Color32::from_rgba_unmultiplied(168, 105, 11, 22),
                danger: Color32::from_rgb(198, 44, 71),
                danger_soft: Color32::from_rgba_unmultiplied(198, 44, 71, 22),
                shadow: Color32::from_rgba_unmultiplied(20, 40, 70, 46),
                code_bg: Color32::from_rgb(237, 243, 249),
                tab_active: Color32::from_rgb(255, 255, 255),
            }
        }
    }

    /// Paleta correspondiente a la `Ui` actual (según `visuals().dark_mode`).
    pub fn for_ui(ui: &egui::Ui) -> Self {
        Self::new(ui.visuals().dark_mode)
    }
}

/// Resuelve si el tema efectivo es oscuro para el nombre dado y el contexto actual.
///
/// `"kuruf-light"` → claro; `"kuruf-dark"` → oscuro; cualquier otro valor (incluido
/// `"system"`) → sigue al tema del sistema (oscuro si no se conoce).
pub fn resolve_dark(ctx: &egui::Context, theme_name: &str) -> bool {
    match theme_name {
        THEME_LIGHT => false,
        THEME_DARK => true,
        _ => ctx.system_theme() != Some(Theme::Light),
    }
}

/// Devuelve los [`Visuals`] personalizados de Kürüf para el tema indicado.
pub fn visuals(dark: bool) -> Visuals {
    let p = Palette::new(dark);
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.dark_mode = dark;
    v.override_text_color = Some(p.text);
    v.weak_text_color = Some(p.text_muted);
    v.panel_fill = p.bg_panel;
    v.window_fill = p.bg_panel;
    v.window_stroke = Stroke::new(1.0, p.border_strong);
    v.window_corner_radius = CornerRadius::same(16);
    v.menu_corner_radius = CornerRadius::same(12);
    v.extreme_bg_color = p.bg_input;
    v.text_edit_bg_color = Some(p.bg_input);
    v.faint_bg_color = p.bg_card;
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;
    v.code.bg_color = p.code_bg;
    v.code.stroke = Stroke::new(1.0, p.border);
    v.code.text_color = Some(p.text);
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.window_shadow = Shadow {
        offset: [0, 10],
        blur: 30,
        spread: 0,
        color: p.shadow,
    };
    v.popup_shadow = Shadow {
        offset: [0, 5],
        blur: 18,
        spread: 0,
        color: p.shadow,
    };
    let radius = CornerRadius::same(8);
    v.widgets = Widgets {
        noninteractive: WidgetVisuals {
            bg_fill: p.bg_panel,
            weak_bg_fill: p.bg_panel,
            bg_stroke: Stroke::new(1.0, p.border),
            corner_radius: radius,
            fg_stroke: Stroke::new(1.0, p.text_muted),
            expansion: 0.0,
        },
        inactive: WidgetVisuals {
            bg_fill: p.bg_card,
            weak_bg_fill: p.bg_card,
            bg_stroke: Stroke::new(1.0, p.border),
            corner_radius: radius,
            fg_stroke: Stroke::new(1.0, p.text),
            expansion: 0.0,
        },
        hovered: WidgetVisuals {
            bg_fill: p.bg_card_hover,
            weak_bg_fill: p.bg_card_hover,
            bg_stroke: Stroke::new(1.0, p.border_strong),
            corner_radius: radius,
            fg_stroke: Stroke::new(1.0, p.text),
            expansion: 0.0,
        },
        active: WidgetVisuals {
            bg_fill: p.accent_soft,
            weak_bg_fill: p.accent_soft,
            bg_stroke: Stroke::new(1.0, p.accent),
            corner_radius: radius,
            fg_stroke: Stroke::new(1.0, p.text),
            expansion: 0.0,
        },
        open: WidgetVisuals {
            bg_fill: p.bg_card_hover,
            weak_bg_fill: p.bg_card_hover,
            bg_stroke: Stroke::new(1.0, p.border_strong),
            corner_radius: radius,
            fg_stroke: Stroke::new(1.0, p.text),
            expansion: 0.0,
        },
    };
    v
}

/// Aplica tipografía y espaciado jerárquicos al estilo.
fn apply_spacing(style: &mut egui::Style) {
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.menu_margin = Margin::same(8);
    style.spacing.interact_size = egui::vec2(36.0, 26.0);
    style.spacing.combo_width = 200.0;
    style.spacing.indent = 16.0;
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(26.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.5, FontFamily::Monospace),
    );
}

/// Aplica el tema `theme_name` al contexto egui y devuelve `true` si quedó oscuro.
///
/// Es idempotente y barato: se llama al principio de cada frame para que cualquier
/// `Context` (incluidos los de pruebas sin ventana) reciba siempre los `Visuals` de
/// Kürüf.
pub fn apply(ctx: &egui::Context, theme_name: &str) -> bool {
    let dark = resolve_dark(ctx, theme_name);
    let theme = if dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, visuals(dark));
    ctx.style_mut_of(theme, apply_spacing);
    dark
}

/// Color de fondo recomendado para la ventana nativa (evita destellos blancos).
pub fn clear_color(theme_name: &str, system_dark: bool) -> [f32; 4] {
    let dark = match theme_name {
        THEME_LIGHT => false,
        THEME_DARK => true,
        _ => system_dark,
    };
    Palette::new(dark).bg.to_normalized_gamma_f32()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_differ_and_visuals_match_theme() {
        let dark = visuals(true);
        let light = visuals(false);
        assert!(dark.dark_mode);
        assert!(!light.dark_mode);
        assert_ne!(dark.panel_fill, light.panel_fill);
        assert_eq!(dark.override_text_color, Some(Palette::new(true).text));
        assert_eq!(light.override_text_color, Some(Palette::new(false).text));
        assert_eq!(Palette::new(true).accent, Color32::from_rgb(92, 200, 255));
    }

    #[test]
    fn apply_switches_theme_on_context() {
        let ctx = egui::Context::default();
        assert!(apply(&ctx, "kuruf-dark"));
        assert_eq!(ctx.theme(), Theme::Dark);
        assert!(ctx.global_style().visuals.dark_mode);
        assert!(!apply(&ctx, "kuruf-light"));
        assert_eq!(ctx.theme(), Theme::Light);
        assert!(!ctx.global_style().visuals.dark_mode);
        // Cualquier valor desconocido se comporta como "system" (oscuro sin sistema).
        assert!(apply(&ctx, "otro"));
    }

    #[test]
    fn clear_color_follows_theme() {
        let c = clear_color("kuruf-light", true);
        assert!(c[0] > 0.8 && c[1] > 0.8 && c[2] > 0.8, "{c:?}");
        let d = clear_color("kuruf-dark", false);
        assert!(d[0] < 0.2 && d[1] < 0.2 && d[2] < 0.2, "{d:?}");
    }
}
