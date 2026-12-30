//! Pestañas de Apariencia y General del modal de Ajustes de Synapse.

use crate::platform::config::{ThemeFamily, ThemeMode};
use crate::ui::app::SynapseApp;
use crate::ui::theme::{self, AURORA_DARK, AURORA_LIGHT, CLASSIC_DARK, CLASSIC_LIGHT, Palette};
use crate::ui;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, px,
};




pub(super) fn render_appearance(
    app: &SynapseApp,
    p: Palette,
    window: &Window,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let view = cx.entity().clone();
    let system_dark = theme::is_system_dark(window.appearance());
    let effective_dark = match app.prefs.theme_mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => system_dark,
    };

    let families = [
        (
            ThemeFamily::Aurora,
            "Aurora",
            Some("Ely turquesa"),
            "Base neutral del ecosistema con énfasis en Ely turquesa.",
            if effective_dark { AURORA_DARK } else { AURORA_LIGHT },
        ),
        (
            ThemeFamily::Classic,
            "Clásico",
            None,
            "La paleta azul original de Synapse en tonos pizarra.",
            if effective_dark { CLASSIC_DARK } else { CLASSIC_LIGHT },
        ),
    ];

    let mut family_grid = div().grid().grid_cols(2).gap(px(10.0));
    for (family, name, accent_tag, desc, preview) in families {
        let selected = app.prefs.theme_family == family;
        let e = view.clone();
        let mut card = div()
            .id(format!("theme-family-{}", family.id()))
            .p(px(12.0))
            .rounded(px(12.0))
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .bg(theme::hex(if selected { p.selection } else { p.surface }))
            .border_1()
            .border_color(theme::hex(if selected {
                p.accent_foreground
            } else {
                p.border_subtle
            }))
            .hover(move |s| {
                s.bg(theme::hex(if selected {
                    p.selection
                } else {
                    p.surface_hover
                }))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(swatch(preview.background, p.border_subtle))
                    .child(swatch(preview.surface, p.border_subtle))
                    .child(swatch(preview.accent, p.border_subtle)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::hex(p.foreground))
                            .child(name),
                    )
                    .when_some(accent_tag, |el, tag| {
                        el.child(ui::badge_chip(tag, p.accent, p.accent_foreground, None))
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::hex(p.muted))
                    .child(desc),
            );

        card = card.on_click(move |_, window, cx| {
            e.update(cx, |this, cx| {
                this.set_theme_family(family, window, cx);
            });
        });
        family_grid = family_grid.child(card);
    }

    let modes = [
        (ThemeMode::System, "Sistema".to_string()),
        (ThemeMode::Light, "Claro".to_string()),
        (ThemeMode::Dark, "Oscuro".to_string()),
    ];

    let mut mode_row = div().flex().items_center().gap(px(8.0)).flex_wrap();
    for (idx, (mode, label)) in modes.into_iter().enumerate() {
        let selected = app.prefs.theme_mode == mode;
        let e = view.clone();
        mode_row = mode_row.child(
            ui::pill_chip(format!("theme-mode-{idx}"), p, selected, label).on_click(
                move |_, window, cx| {
                    e.update(cx, |this, cx| {
                        this.set_theme_mode(mode, window, cx);
                    });
                },
            ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            ui::section_card(p)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Tema de la aplicación"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child("Elige entre el tema común del ecosistema o la paleta clásica de Synapse."),
                )
                .child(family_grid),
        )
        .child(
            ui::section_card(p)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Modo de color"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child("Sigue la apariencia del sistema o fija claro u oscuro."),
                )
                .child(mode_row),
        )
}

fn swatch(color: u32, border: u32) -> gpui_kit::Div {
    div()
        .size(px(20.0))
        .rounded(px(6.0))
        .bg(theme::hex(color))
        .border_1()
        .border_color(theme::hex(border))
}

pub(super) fn render_general(
    app: &SynapseApp,
    p: Palette,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let view = cx.entity().clone();
    let autostart_entity = view.clone();
    let tray_entity = view.clone();
    let clip_entity = view;
    let clip_state = &app.screen.clipboard_state;
    let clip_connected = clip_state.connected_clients > 0;
    let clip_badge = if !app.prefs.clipboard_sync {
        ("Pausado", p.muted)
    } else if clip_connected {
        ("Sincronizado", p.success)
    } else {
        ("En espera", p.info)
    };
    let clip_detail = clip_state
        .last_activity
        .clone()
        .unwrap_or_else(|| {
            "Copia texto o imágenes (hasta 8 MB) en Windows o Android y se sincronizan automáticamente."
                .to_string()
        });

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            ui::section_card(p).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::hex(p.foreground))
                                    .child("Iniciar con Windows"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::hex(p.muted))
                                    .child("Abre Synapse automáticamente en segundo plano al iniciar el sistema."),
                            ),
                    )
                    .child(
                        Switch::new("switch-autostart")
                            .checked(app.settings.autostart)
                            .accessibility_label("Iniciar con Windows")
                            .on_click(move |&next, _, cx| {
                                autostart_entity.update(cx, |this, cx| {
                                    this.toggle_autostart(next, cx);
                                });
                            }),
                    ),
            ),
        )
        .child(
            ui::section_card(p).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::hex(p.foreground))
                                    .child("Minimizar a la bandeja al cerrar"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::hex(p.muted))
                                    .child("Mantiene Synapse activo en segundo plano para responder al enrutamiento."),
                            ),
                    )
                    .child(
                        Switch::new("switch-minimize-tray")
                            .checked(app.prefs.minimize_to_tray)
                            .accessibility_label("Minimizar a la bandeja al cerrar")
                            .on_click(move |&next, _, cx| {
                                tray_entity.update(cx, |this, cx| {
                                    this.toggle_minimize_to_tray(next, cx);
                                });
                            }),
                    ),
            ),
        )
        .child(
            ui::section_card(p).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::hex(p.foreground))
                                            .child("Portapapeles universal (PC ↔ teléfono)"),
                                    )
                                    .child(ui::badge_chip(
                                        clip_badge.0,
                                        clip_badge.1,
                                        clip_badge.1,
                                        Some(clip_badge.1),
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::hex(p.muted))
                                    .child(clip_detail),
                            ),
                    )
                    .child(
                        Switch::new("switch-clipboard-sync")
                            .checked(app.prefs.clipboard_sync)
                            .accessibility_label("Portapapeles universal")
                            .on_click(move |&next, _, cx| {
                                clip_entity.update(cx, |this, cx| {
                                    this.toggle_clipboard_sync(next, cx);
                                });
                            }),
                    ),
            ),
        )
        .child(
            ui::section_card(p).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::hex(p.foreground))
                                    .child("Red local"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::hex(p.muted))
                                    .child("Conecta tus dispositivos cuando comparten la misma red."),
                            ),
                    )
                    .child(ui::badge_chip("LAN", p.accent, p.accent_foreground, Some(p.accent))),
            ),
        )
}
