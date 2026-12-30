//! Vista principal y controlador de estado de Synapse en GPUI.

use crate::features::catalog::{AppTarget, is_upcoming_status};
use crate::ui::app::SynapseApp;
use crate::ui::theme::{self, Palette};
use crate::ui;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, img, px,
};

const CATEGORIES: &[&str] = &[
    "Aplicaciones",
    "Web",
    "Multimedia",
    "IA",
    "Desarrollo",
    "Utilidades",
    "Experimentos",
];

const PLATFORMS: &[(&str, &str)] = &[
    ("all", "Todos los S.O."),
    ("android", "Android (Móvil)"),
    ("windows", "Windows (PC)"),
    ("web", "Web Apps"),
    ("linux", "Linux"),
];


impl SynapseApp {
    fn filtered_apps(&self) -> Vec<&AppTarget> {
        let query = self.search_query.trim().to_lowercase();
        self.apps
            .iter()
            .filter(|app| {
                let matches_search = query.is_empty()
                    || app.name.to_lowercase().contains(&query)
                    || app.description.to_lowercase().contains(&query)
                    || app.category.to_lowercase().contains(&query);

                let matches_cat = match self.selected_category.as_str() {
                    "Aplicaciones" => !app.is_web_app,
                    "Web" => app.is_web_app,
                    "Experimentos" => app.status == "EXPERIMENTAL",
                    other => app.category == other,
                };

                let matches_platform = match self.selected_platform.as_str() {
                    "all" => true,
                    "web" => app.is_web_app || app.platforms.iter().any(|p| p == "web"),
                    plat => app.platforms.iter().any(|p| p == plat),
                };

                matches_search && matches_cat && matches_platform
            })
            .collect()
    }

    fn grid_columns(width: f32) -> usize {
        if width >= 1560.0 {
            6
        } else if width >= 1280.0 {
            5
        } else if width >= 960.0 {
            4
        } else if width >= 680.0 {
            3
        } else {
            2
        }
    }

    fn card_action_label(&self, app: &AppTarget) -> &'static str {
        if is_upcoming_status(&app.status) {
            return "Próximamente";
        }
        let has_input = !self.input_text.trim().is_empty();
        let is_android_native = app.platforms.iter().any(|p| p == "android");
        if self.selected_device == "android_phone" && is_android_native {
            return if has_input {
                "Enviar a Móvil"
            } else {
                "Abrir en Móvil"
            };
        }
        if app.is_web_app {
            return if has_input { "Abrir Portal" } else { "Visitar" };
        }
        if has_input { "Enviar" } else { "Lanzar" }
    }


    pub(crate) fn render_toolbar(&self, p: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let view = cx.entity().clone();

        let mut cat_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
        for (idx, &cat) in CATEGORIES.iter().enumerate() {
            let active = self.selected_category == cat;
            let e = view.clone();
            cat_row = cat_row.child(
                ui::pill_chip(format!("cat-pill-{idx}"), p, active, cat).on_click(
                    move |_, _, cx| {
                        e.update(cx, |this, cx| {
                            this.selected_category = cat.to_string();
                            cx.notify();
                        });
                    },
                ),
            );
        }

        let mut plat_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_wrap()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::hex(p.muted))
                    .child("S.O. Compatible:"),
            );

        for (idx, &(pid, label)) in PLATFORMS.iter().enumerate() {
            let active = self.selected_platform == pid;
            let e = view.clone();
            plat_row = plat_row.child(
                ui::pill_chip(format!("plat-pill-{idx}"), p, active, label).on_click(
                    move |_, _, cx| {
                        e.update(cx, |this, cx| {
                            this.selected_platform = pid.to_string();
                            cx.notify();
                        });
                    },
                ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .flex_wrap()
                    .child(cat_row)
                    .child(div().w(px(240.0)).child(Input::new(&self.search_input))),
            )
            .child(plat_row)
    }

    pub(crate) fn render_catalog_grid(
        &self,
        p: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let filtered = self.filtered_apps();
        let view = cx.entity().clone();

        if filtered.is_empty() {
            let reset_entity = view;
            return ui::section_card(p)
                .items_center()
                .py(px(32.0))
                .child(
                    Icon::new(IconName::Search)
                        .size(px(28.0))
                        .text_color(theme::hex(p.muted)),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("No se encontraron aplicaciones"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child("Prueba seleccionando otro S.O. o cambiando la categoría activa."),
                )
                .child(
                    ui::secondary_btn("empty-reset-btn", p, "Restablecer Filtros").on_click(
                        move |_, window, cx| {
                            reset_entity.update(cx, |this, cx| {
                                this.selected_platform = "windows".into();
                                this.selected_category = "Aplicaciones".into();
                                this.search_query.clear();
                                this.search_input.update(cx, |s, cx| s.set_value("", window, cx));
                                cx.notify();
                            });
                        },
                    ),
                );
        }

        let cols = Self::grid_columns(f32::from(window.viewport_size().width));
        let mut grid = div().flex().flex_col().gap(px(12.0));

        for chunk in filtered.chunks(cols) {
            let mut row = div().flex().items_stretch().gap(px(12.0));
            for app in chunk {
                row = row.child(self.render_app_card(app, p, cx));
            }
            for _ in chunk.len()..cols {
                row = row.child(div().flex_1());
            }
            grid = grid.child(row);
        }

        grid
    }

    fn render_app_card(
        &self,
        app: &AppTarget,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let view = cx.entity().clone();
        let is_rec = self
            .classification
            .as_ref()
            .is_some_and(|c| c.recommended_app_id == app.id);
        let upcoming = is_upcoming_status(&app.status);
        let accent = theme::parse_hex_color(&app.accent_color).unwrap_or(p.accent);
        let connection = self.app_connections.get(&app.id);

        let platform_badge = if app.is_web_app {
            ("WEB", p.info)
        } else if app.platforms.iter().any(|pl| pl == "android")
            && app.platforms.iter().any(|pl| pl == "windows")
        {
            ("HÍBRIDO", p.accent_foreground)
        } else if app.platforms.iter().any(|pl| pl == "android") {
            ("ANDROID", p.success)
        } else {
            ("PC SOLO", p.muted)
        };

        let status_badge = match app.status.as_str() {
            "BETA" => Some(("BETA", p.info)),
            "EXPERIMENTAL" => Some(("EXPERIMENTAL", p.warning)),
            "PROXIMAMENTE" => Some(("PRÓXIMAMENTE", p.muted)),
            "INTERNO" => Some(("PRÓXIMAMENTE", p.muted)),
            _ => None,
        };

        let icon_el = if !app.icon_path.is_empty() {
            img(app.icon_path.clone())
                .size(px(42.0))
                .rounded(px(10.0))
                .into_any_element()
        } else {
            let initial = app.name.chars().next().unwrap_or('S').to_string();
            div()
                .size(px(42.0))
                .rounded(px(10.0))
                .bg(theme::hexa(accent, 0.18))
                .border_1()
                .border_color(theme::hexa(accent, 0.5))
                .flex()
                .items_center()
                .justify_center()
                .text_base()
                .font_weight(FontWeight::BOLD)
                .text_color(theme::hex(p.foreground))
                .child(initial)
                .into_any_element()
        };

        let mut badges = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(4.0))
            .flex_wrap()
            .child(ui::badge_chip(
                platform_badge.0,
                platform_badge.1,
                platform_badge.1,
                None,
            ));

        if let Some((label, color)) = status_badge {
            badges = badges.child(ui::badge_chip(label, color, color, None));
        }

        if let Some(conn) = connection.filter(|c| c.connected) {
            let label = if conn.mcp_tools { "MCP" } else { "EN LÍNEA" };
            let color = if conn.mcp_tools {
                p.accent_foreground
            } else {
                p.success
            };
            badges = badges.child(ui::badge_chip(label, color, color, Some(color)));
        }

        let mut platforms_label = Vec::new();
        if app.platforms.iter().any(|x| x == "windows") {
            platforms_label.push("Win");
        }
        if app.platforms.iter().any(|x| x == "android") {
            platforms_label.push("Android");
        }
        if app.platforms.iter().any(|x| x == "linux") {
            platforms_label.push("Linux");
        }
        if app.platforms.iter().any(|x| x == "web") {
            platforms_label.push("Web");
        }

        let action_label = self.card_action_label(app);
        let app_id_card = app.id.clone();
        let app_id_btn = app.id.clone();
        let btn_entity = view.clone();

        let mut card = div()
            .id(format!("app-card-{}", app.id))
            .flex_1()
            .min_w_0()
            .p(px(14.0))
            .rounded(px(14.0))
            .bg(theme::hex(if is_rec { p.selection } else { p.surface }))
            .border_1()
            .border_color(theme::hex(if is_rec {
                p.accent_foreground
            } else {
                p.border_subtle
            }))
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(10.0))
            .when(!upcoming, |el| {
                el.cursor_pointer()
                    .hover(move |s| {
                        s.bg(theme::hex(p.surface_hover))
                            .border_color(theme::hex(p.control_border))
                    })
                    .on_click(move |_, window, cx| {
                        let id = app_id_card.clone();
                        view.update(cx, |this, cx| this.dispatch(Some(id), window, cx));
                    })
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .justify_between()
                            .gap(px(8.0))
                            .child(icon_el)
                            .child(badges),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::hex(p.foreground))
                                    .child(app.name.clone()),
                            )
                            .when_some(app.version.as_ref(), |el, ver| {
                                el.child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(1.0))
                                        .rounded_full()
                                        .bg(theme::hex(p.background))
                                        .border_1()
                                        .border_color(theme::hex(p.border_subtle))
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme::hex(p.muted))
                                        .child(format!("v{ver}")),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::hex(p.muted))
                            .child(app.description.clone()),
                    ),
            )
            .child(
                div()
                    .pt(px(4.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::hex(p.muted))
                            .child(platforms_label.join(" · ")),
                    )
                    .child(if upcoming {
                        div()
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(8.0))
                            .bg(theme::hex(p.disabled_surface))
                            .text_color(theme::hex(p.disabled_foreground))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .child(action_label)
                            .into_any_element()
                    } else {
                        ui::secondary_btn(format!("card-btn-{}", app.id), p, action_label)
                            .px(px(10.0))
                            .py(px(5.0))
                            .text_xs()
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                let id = app_id_btn.clone();
                                btn_entity.update(cx, |this, cx| {
                                    this.dispatch(Some(id), window, cx);
                                });
                            })
                            .into_any_element()
                    }),
            );

        if upcoming {
            card = card.opacity(0.78);
        }
        card
    }
}
