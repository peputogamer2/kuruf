// SPDX-License-Identifier: GPL-3.0-or-later
//! «Chrome» del navegador al estilo Brave: atajos de teclado, tira de pestañas
//! compacta con favicon local, barra de herramientas con omnibox en forma de píldora
//! y badge del escudo dentro de ella, menú principal y barra de estado.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Layout, Rect, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2,
};

use crate::omnibox::{is_http_url, is_https_url};
use crate::tabs::shield_overview;
use crate::theme::Palette;
use crate::widgets::{
    fit_text, format_count, icon_button, lerp_color, menu_item, paint_favicon, paint_icon,
    paint_shield, popup_shadow, text_width, Icon,
};
use crate::{KurufApp, SettingsSection, SiteStatus, Tab};

/// Acciones de la interfaz que emite este módulo.
use super::Action;

/// Atajos de teclado del navegador.
///
/// - `Ctrl+T`: nueva pestaña.
/// - `Ctrl+W`: cerrar la pestaña activa.
/// - `Ctrl+L`: enfocar la omnibox.
/// - `Ctrl+R`: recargar la pestaña activa.
pub(crate) fn handle_shortcuts(app: &mut KurufApp, ctx: &egui::Context) {
    use egui::{InputState, Key, Modifiers};
    /// `Ctrl+tecla` (Cmd en macOS). Se acepta tanto `Modifiers::COMMAND` como
    /// `Modifiers::CTRL` para tolerar backends que solo marcan `ctrl`.
    fn consume_ctrl(input: &mut InputState, key: Key) -> bool {
        input.consume_key(Modifiers::COMMAND, key) || input.consume_key(Modifiers::CTRL, key)
    }
    let (new_tab, close_tab, focus_omnibox, reload) = ctx.input_mut(|input| {
        (
            consume_ctrl(input, Key::T),
            consume_ctrl(input, Key::W),
            consume_ctrl(input, Key::L),
            consume_ctrl(input, Key::R),
        )
    });
    if new_tab {
        app.new_tab(None);
    }
    if close_tab {
        let active = app.active;
        app.close_tab(active);
    }
    if focus_omnibox {
        app.focus_omnibox = true;
    }
    if reload {
        app.reload_active();
    }
}

/// Resultado de interactuar con una pestaña de la tira.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TabHit {
    Select,
    Close,
}

/// Tira de pestañas compacta con favicon local, scroll horizontal y botón «+» fijo.
pub(crate) fn tabs_bar(app: &mut KurufApp, ui: &mut Ui, pal: &Palette, actions: &mut Vec<Action>) {
    let scroll_target = app.scroll_to_tab.take();
    let active = app.active;
    let total_w = ui.available_width();
    let add_w = 32.0;
    let gap = 6.0;
    let strip_w = (total_w - add_w - gap).max(120.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(
            vec2(strip_w, 32.0),
            Layout::left_to_right(egui::Align::Center),
            |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("kuruf_tabs_scroll")
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for (index, tab) in app.tabs.iter().enumerate() {
                                let is_active = index == active;
                                let scroll_into_view = is_active && scroll_target == Some(tab.id);
                                match tab_widget(ui, tab, is_active, pal, scroll_into_view) {
                                    Some(TabHit::Close) => actions.push(Action::CloseTab(index)),
                                    Some(TabHit::Select) => {
                                        if !is_active {
                                            actions.push(Action::SelectTab(index));
                                        }
                                    }
                                    None => {}
                                }
                            }
                        });
                    });
            },
        );
        ui.add_space(gap);
        if icon_button(ui, Icon::Plus, 32.0, false, true, "Nueva pestaña (Ctrl+T)").clicked() {
            actions.push(Action::NewTab);
        }
    });
}

/// Dibuja una pestaña compacta (tipo Brave) con favicon local y cierre al hover.
fn tab_widget(
    ui: &mut Ui,
    tab: &Tab,
    active: bool,
    pal: &Palette,
    scroll_into_view: bool,
) -> Option<TabHit> {
    const TAB_H: f32 = 32.0;
    let font = FontId::proportional(12.5);
    let title = fit_text(ui, &tab.title, &font, 132.0);
    let title_w = text_width(ui, &title, &font);
    let width = (9.0 + 15.0 + 7.0 + title_w + 6.0 + 18.0 + 5.0).clamp(108.0, 192.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, TAB_H), Sense::click());
    if scroll_into_view {
        ui.scroll_to_rect(rect.expand2(vec2(24.0, 0.0)), None);
    }

    let hovered = response.hovered();
    let hover_t = ui.ctx().animate_bool_with_time(
        ui.scope_id().with(("kuruf_tab_hover", tab.id)),
        hovered && !active,
        0.1,
    );
    let radius = CornerRadius {
        nw: 9,
        ne: 9,
        sw: 0,
        se: 0,
    };
    if ui.is_rect_visible(rect) {
        // Fondo: activa elevada (#1a2735); inactiva con hover suave animado.
        let bg = if active {
            pal.tab_active
        } else {
            Color32::from_rgba_unmultiplied(
                pal.bg_card.r(),
                pal.bg_card.g(),
                pal.bg_card.b(),
                (hover_t * 190.0) as u8,
            )
        };
        ui.painter().rect_filled(rect, radius, bg);
        if active {
            let line = Rect::from_min_max(
                pos2(rect.left() + 12.0, rect.top()),
                pos2(rect.right() - 12.0, rect.top() + 2.0),
            );
            ui.painter().rect_filled(
                line,
                CornerRadius::same(1),
                Color32::from_rgba_unmultiplied(
                    pal.accent.r(),
                    pal.accent.g(),
                    pal.accent.b(),
                    190,
                ),
            );
        }

        // Favicon local (inicial del dominio o emblema Kürüf).
        let favicon = Rect::from_center_size(
            pos2(rect.left() + 9.0 + 7.5, rect.center().y),
            Vec2::splat(15.0),
        );
        paint_favicon(ui.painter(), favicon, tab.host(), pal);

        let text_color = lerp_color(pal.text_muted, pal.text, if active { 1.0 } else { hover_t });
        ui.painter().text(
            pos2(rect.left() + 31.0, rect.center().y - 0.5),
            Align2::LEFT_CENTER,
            &title,
            font,
            text_color,
        );

        // Botón cerrar (x): visible en la activa o al pasar el ratón.
        let close_rect = Rect::from_center_size(
            pos2(rect.right() - 14.5, rect.center().y),
            Vec2::splat(18.0),
        );
        let close_response = ui.interact(
            close_rect,
            ui.scope_id().with(("kuruf_tab_close", tab.id)),
            Sense::click(),
        );
        let show_close = active || hovered || close_response.hovered();
        if show_close {
            let close_t = ui.ctx().animate_bool_with_time(
                close_response.id.with("h"),
                close_response.hovered(),
                0.1,
            );
            let chip = Color32::from_rgba_unmultiplied(
                pal.bg_card_hover.r(),
                pal.bg_card_hover.g(),
                pal.bg_card_hover.b(),
                (close_t * 230.0) as u8,
            );
            if chip.a() > 2 {
                ui.painter()
                    .rect_filled(close_rect, CornerRadius::same(9), chip);
            }
            let close_color = lerp_color(
                if active {
                    pal.text_muted
                } else {
                    pal.text_faint
                },
                pal.text,
                close_t,
            );
            paint_icon(
                ui.painter(),
                close_rect.shrink(4.5),
                Icon::Close,
                close_color,
            );
        }
        if close_response.clicked() {
            let _ = response.on_hover_text(tab.url.clone().unwrap_or_else(|| tab.title.clone()));
            return Some(TabHit::Close);
        }
    }
    let hit = if response.clicked() {
        Some(TabHit::Select)
    } else {
        None
    };
    let _ = response.on_hover_text(tab.url.clone().unwrap_or_else(|| tab.title.clone()));
    hit
}

/// Resultado de dibujar la omnibox en forma de píldora.
struct PillResult {
    input_response: egui::Response,
    submitted: bool,
    badge_clicked: bool,
    pill_clicked: bool,
}

/// Barra de herramientas: navegación, omnibox-píldora con badge del escudo y accesos.
pub(crate) fn toolbar(app: &mut KurufApp, ui: &mut Ui, pal: &Palette, actions: &mut Vec<Action>) {
    let index = app.active;
    let Some(tab) = app.tabs.get(index) else {
        return;
    };
    let can_back = tab.can_go_back();
    let can_forward = tab.can_go_forward();
    let status = app.site_status_for(tab);
    let url = tab.url.clone();
    let tab_id = tab.id;
    let focus_now = std::mem::take(&mut app.focus_omnibox);
    let menu_open = app.menu_open;
    let panel_open = app.shield_panel_open;
    let blocked_total = app.shield.stats().blocked_total;
    let history_open = app.history_open;
    let bookmarks_open = app.bookmarks_open;
    let settings_open = app.settings.is_some();
    let lists_active = app
        .settings
        .as_ref()
        .map(|state| state.section == SettingsSection::Listas)
        .unwrap_or(false);

    let (omni_icon, omni_color) = if url.is_none() {
        (Icon::Search, pal.text_muted)
    } else {
        match status {
            SiteStatus::Trusted => (Icon::Shield, pal.success),
            SiteStatus::Paused => (Icon::Shield, pal.warning),
            _ => {
                let u = url.as_deref().unwrap_or("");
                if is_https_url(u) {
                    (Icon::Lock, pal.success)
                } else if is_http_url(u) {
                    (Icon::Warning, pal.warning)
                } else {
                    (Icon::Globe, pal.text_muted)
                }
            }
        }
    };

    let mut menu_rect: Option<Rect> = None;
    let mut menu_clicked = false;

    // Préstamo mutable de la pestaña activa sólo dentro de este bloque.
    let Some(tab) = app.tabs.get_mut(index) else {
        return;
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;

        if icon_button(ui, Icon::Back, 34.0, false, can_back, "Atrás").clicked() {
            actions.push(Action::Back);
        }
        if icon_button(ui, Icon::Forward, 34.0, false, can_forward, "Adelante").clicked() {
            actions.push(Action::Forward);
        }
        if icon_button(ui, Icon::Reload, 34.0, false, true, "Recargar (Ctrl+R)").clicked() {
            actions.push(Action::Reload);
        }
        if icon_button(ui, Icon::Home, 34.0, false, true, "Página de inicio").clicked() {
            actions.push(Action::Home);
        }
        ui.add_space(3.0);

        // Omnibox: ocupa el ancho restante menos los botones de la derecha.
        let right_reserved = 6.0 + 5.0 * 34.0 + 4.0 * 4.0;
        let pill_w = (ui.available_width() - right_reserved).max(150.0);
        let pill = omnibox_pill(
            ui,
            &mut tab.input,
            pill_w,
            tab_id,
            omni_icon,
            omni_color,
            status,
            blocked_total,
            panel_open,
            pal,
        );
        if focus_now || pill.pill_clicked {
            pill.input_response.request_focus();
        }
        if pill.submitted {
            actions.push(Action::Navigate(tab.input.clone()));
        }
        if pill.badge_clicked {
            actions.push(Action::ToggleShieldPanel);
        }

        ui.add_space(2.0);
        if icon_button(ui, Icon::Bookmark, 34.0, bookmarks_open, true, "Marcadores").clicked() {
            actions.push(Action::OpenBookmarks);
        }
        if icon_button(ui, Icon::History, 34.0, history_open, true, "Historial").clicked() {
            actions.push(Action::OpenHistory);
        }
        if icon_button(
            ui,
            Icon::Lists,
            34.0,
            lists_active,
            true,
            "Listas de filtros",
        )
        .clicked()
        {
            actions.push(Action::OpenSettings(SettingsSection::Listas));
        }
        if icon_button(
            ui,
            Icon::Settings,
            34.0,
            settings_open && !lists_active,
            true,
            "Ajustes",
        )
        .clicked()
        {
            actions.push(Action::OpenSettings(SettingsSection::Privacidad));
        }
        let menu_response = icon_button(ui, Icon::Menu, 34.0, menu_open, true, "Menú");
        menu_rect = Some(menu_response.rect);
        menu_clicked = menu_response.clicked();
    });

    app.menu_button_rect = menu_rect;
    if menu_clicked {
        app.menu_open = !menu_open;
    }
}

/// Omnibox en forma de píldora: icono a la izquierda, texto editable y badge del
/// escudo de Kürüf a la derecha (contador de bloqueos, clicable).
#[allow(clippy::too_many_arguments)]
fn omnibox_pill(
    ui: &mut Ui,
    input: &mut String,
    width: f32,
    tab_id: u64,
    icon: Icon,
    icon_color: Color32,
    status: SiteStatus,
    blocked_total: u64,
    panel_open: bool,
    pal: &Palette,
) -> PillResult {
    let id = egui::Id::unique(("kuruf_omnibox", tab_id));
    let focused = ui.memory(|memory| memory.has_focus(id));
    let (rect, pill_response) =
        ui.allocate_exact_size(vec2(width.max(150.0), 40.0), Sense::click());
    let hovered = response_hovered(ui, rect);
    let focus_t = ui
        .ctx()
        .animate_bool_with_time(id.with("focus"), focused, 0.12);
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), hovered && !focused, 0.12);

    // Fondo, halo de foco celeste y borde.
    {
        let painter = ui.painter();
        if focus_t > 0.01 {
            let glow = Color32::from_rgba_unmultiplied(
                pal.accent.r(),
                pal.accent.g(),
                pal.accent.b(),
                (36.0 * focus_t) as u8,
            );
            painter.rect_stroke(
                rect.expand(3.0),
                CornerRadius::same(23),
                Stroke::new(7.0, glow),
                StrokeKind::Middle,
            );
        }
        let fill = lerp_color(pal.bg_input, pal.bg_card, hover_t * 0.35);
        let border = lerp_color(
            lerp_color(pal.border, pal.border_strong, hover_t),
            pal.accent,
            focus_t,
        );
        painter.rect_filled(rect, CornerRadius::same(20), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(20),
            Stroke::new(1.0 + 0.6 * focus_t, border),
            StrokeKind::Inside,
        );
    }

    // Badge del escudo: ancho según el contador.
    let count_text = format_count(blocked_total as usize);
    let count_font = FontId::proportional(11.5);
    let badge_w = (15.0 + 7.0 + text_width(ui, &count_text, &count_font).min(46.0) + 9.0).max(56.0);

    let inner = rect.shrink2(vec2(14.0, 0.0));
    let mut content = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(egui::Align::Center)),
    );
    content.spacing_mut().item_spacing.x = 8.0;

    let (icon_rect, _) = content.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
    paint_icon(content.painter(), icon_rect, icon, icon_color);

    let edit_w = (content.available_width() - badge_w - 8.0).max(40.0);
    let input_response = content.add(
        egui::TextEdit::singleline(input)
            .id(id)
            .frame(egui::Frame::new())
            .desired_width(edit_w)
            .hint_text("Buscar con DuckDuckGo o escribir una dirección")
            .text_color(pal.text)
            .margin(egui::Margin::symmetric(0, 6)),
    );
    let submitted =
        input_response.lost_focus() && content.input(|i| i.key_pressed(egui::Key::Enter));
    let badge_clicked = shield_badge(&mut content, badge_w, status, &count_text, panel_open, pal);

    PillResult {
        input_response,
        submitted,
        badge_clicked,
        pill_clicked: pill_response.clicked() && !badge_clicked,
    }
}

fn response_hovered(ui: &Ui, rect: Rect) -> bool {
    ui.rect_contains_pointer(rect)
}

/// Badge del escudo dentro de la omnibox: escudo + contador de bloqueos.
fn shield_badge(
    ui: &mut Ui,
    width: f32,
    status: SiteStatus,
    count_text: &str,
    panel_open: bool,
    pal: &Palette,
) -> bool {
    let (color, soft, filled) = match status {
        SiteStatus::Trusted => (pal.success, pal.success_soft, true),
        SiteStatus::Paused => (pal.warning, pal.warning_soft, false),
        _ => (pal.accent, pal.accent_soft, true),
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("h"), response.hovered(), 0.1);
    let active_t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("a"), panel_open, 0.12);
    let bg = lerp_color(
        lerp_color(soft, color, hover_t * 0.26),
        color,
        active_t * 0.22,
    );
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(13), bg);
    let border = lerp_color(
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 90),
        color,
        hover_t.max(active_t),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(13),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let icon_center = pos2(rect.left() + 15.0, rect.center().y);
    if filled {
        paint_shield(
            painter,
            icon_center,
            6.5,
            Some(color),
            None,
            Some(pal.bg_panel),
        );
    } else {
        paint_shield(painter, icon_center, 6.5, None, Some((color, 1.6)), None);
    }
    let font = FontId::proportional(11.5);
    let shown = fit_text(ui, count_text, &font, width - 30.0);
    let text_color = lerp_color(pal.text, color, hover_t.max(active_t));
    ui.painter().text(
        pos2(rect.left() + 26.0, rect.center().y - 0.5),
        Align2::LEFT_CENTER,
        shown,
        font,
        text_color,
    );
    response
        .on_hover_text(format!(
            "Escudo de Kürüf · {} peticiones bloqueadas en esta sesión · clic para abrir el panel del escudo",
            format_count(count_as_usize(count_text))
        ))
        .clicked()
}

/// Convierte el texto del contador (con puntos de millar) de vuelta a número para el
/// tooltip; si no se puede, devuelve 0.
fn count_as_usize(text: &str) -> usize {
    text.chars()
        .filter(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}

/// Menú desplegable principal (☰).
pub(crate) fn menu_popup(
    app: &mut KurufApp,
    ctx: &egui::Context,
    pal: &Palette,
    actions: &mut Vec<Action>,
) {
    if !app.menu_open {
        return;
    }
    const MENU_W: f32 = 252.0;
    let anchor = match app.menu_button_rect {
        Some(rect) => pos2((rect.right() - MENU_W).max(8.0), rect.bottom() + 8.0),
        None => pos2(640.0, 96.0),
    };
    let mut item_clicked = false;
    let shown = egui::Area::new(egui::Id::unique("kuruf_main_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(anchor)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(pal.bg_panel)
                .stroke(Stroke::new(1.0, pal.border_strong))
                .corner_radius(14)
                .inner_margin(egui::Margin::same(6))
                .shadow(popup_shadow(pal))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                    if menu_item(
                        ui,
                        Icon::Shield,
                        "Panel del escudo",
                        pal,
                        app.shield_panel_open,
                    )
                    .clicked()
                    {
                        actions.push(Action::ToggleShieldPanel);
                        item_clicked = true;
                    }
                    if menu_item(ui, Icon::Settings, "Ajustes", pal, app.settings.is_some())
                        .clicked()
                    {
                        actions.push(Action::OpenSettings(SettingsSection::Privacidad));
                        item_clicked = true;
                    }
                    if menu_item(ui, Icon::Bookmark, "Marcadores", pal, app.bookmarks_open)
                        .clicked()
                    {
                        actions.push(Action::OpenBookmarks);
                        item_clicked = true;
                    }
                    if menu_item(ui, Icon::History, "Historial", pal, app.history_open).clicked() {
                        actions.push(Action::OpenHistory);
                        item_clicked = true;
                    }
                    if menu_item(ui, Icon::Lists, "Listas", pal, false).clicked() {
                        actions.push(Action::OpenSettings(SettingsSection::Listas));
                        item_clicked = true;
                    }
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(2.0);
                    if menu_item(ui, Icon::Info, "Acerca de", pal, app.about_open).clicked() {
                        actions.push(Action::OpenAbout);
                        item_clicked = true;
                    }
                });
        });
    let popup_rect = shown.response.rect;

    let mut close = item_clicked;
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    let pressed = ctx.input(|i| i.pointer.any_click());
    if pressed && !item_clicked {
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let on_button = match (pointer, app.menu_button_rect) {
            (Some(p), Some(rect)) => rect.contains(p),
            _ => false,
        };
        let inside = pointer.map(|p| popup_rect.contains(p)).unwrap_or(false);
        if !on_button && !inside {
            close = true;
        }
    }
    if close {
        actions.push(Action::CloseMenu);
    }
}

/// Barra de estado inferior: resumen del escudo, actualización en curso y aviso de
/// privacidad.
pub(crate) fn status_bar(
    app: &mut KurufApp,
    ui: &mut Ui,
    pal: &Palette,
    _actions: &mut Vec<Action>,
) {
    let status = app.active_site_status();
    let overview = shield_overview(&app.shield);
    let updating = app.lists_update.is_updating();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        let (color, filled) = match status {
            SiteStatus::Trusted => (pal.success, true),
            SiteStatus::Paused => (pal.warning, false),
            _ => (pal.accent, overview.filters_enabled),
        };
        if filled {
            paint_shield(
                ui.painter(),
                icon_rect.center(),
                6.5,
                Some(color),
                None,
                None,
            );
        } else {
            paint_shield(
                ui.painter(),
                icon_rect.center(),
                6.5,
                None,
                Some((color, 1.6)),
                None,
            );
        }
        let summary = if !overview.filters_enabled {
            "Filtrado en pausa · solo privacidad".to_string()
        } else if status == SiteStatus::Trusted {
            format!(
                "Sitio de confianza · {} · {} reglas de red",
                crate::widgets::count_phrase(overview.lists_loaded, "lista", "listas"),
                format_count(overview.network_filters)
            )
        } else {
            format!(
                "Escudo activo · {} · {} reglas de red · {} reglas dinámicas",
                crate::widgets::count_phrase(overview.lists_loaded, "lista", "listas"),
                format_count(overview.network_filters),
                overview.dynamic_rules
            )
        };
        ui.label(
            egui::RichText::new(summary)
                .size(11.5)
                .color(pal.text_muted),
        );

        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new("Sin telemetría · sin red implícita")
                    .size(11.0)
                    .color(pal.text_faint),
            );
            if updating {
                ui.label(
                    egui::RichText::new("Actualizando listas…")
                        .size(11.0)
                        .color(pal.accent),
                );
                ui.spinner();
            } else {
                let theme_label = match app.config.general.theme.as_str() {
                    crate::THEME_LIGHT => "Tema claro",
                    crate::THEME_SYSTEM | "sistema" => "Tema del sistema",
                    _ => "Tema oscuro",
                };
                ui.label(
                    egui::RichText::new(theme_label)
                        .size(11.0)
                        .color(pal.text_faint),
                );
            }
        });
    });
}
