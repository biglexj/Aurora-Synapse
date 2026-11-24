//! Modal de Ajustes de Synapse: Conexiones, Apariencia, General y Acerca de.

use crate::features::updates::APP_CURRENT_VERSION;
use crate::platform;
use crate::ui::theme::{self, Palette};
use crate::ui::{self, app::{SynapseApp, UpdateCheckStatus}};
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, img, px,
};




pub(super) fn render_about(
    app: &SynapseApp,
    p: Palette,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let view = cx.entity().clone();
    let check_entity = view.clone();
    let open_update_entity = view.clone();
    let license_entity = view;

    let hero = ui::section_card(p).child(
        div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(
                img("branding/icon.webp")
                    .size(px(58.0))
                    .rounded(px(14.0)),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::hex(p.foreground))
                                    .child("Synapse"),
                            )
                            .child(ui::badge_chip(
                                format!("v{APP_CURRENT_VERSION}"),
                                p.accent,
                                p.accent_foreground,
                                Some(p.accent),
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::hex(p.muted))
                            .child("Conecta tus dispositivos y dirige enlaces, texto y archivos hacia la aplicación adecuada."),
                    )
                    .child(
                        div()
                            .pt(px(2.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_wrap()
                            .child(ui::badge_chip("Windows 64-bit", p.muted, p.foreground, Some(p.border_subtle)))
                            .child(ui::badge_chip("GNU GPL v2.0", p.muted, p.foreground, Some(p.border_subtle)))
                            .child(ui::badge_chip("biglexj © 2026", p.muted, p.foreground, Some(p.border_subtle))),
                    ),
            ),
    );

    let update_message = if app.is_checking_updates {
        "Buscando actualizaciones…".to_string()
    } else if let Some(upd) = &app.pending_update {
        format!("v{} disponible · fuente oficial", upd.latest_version)
    } else {
        match &app.update_status {
            UpdateCheckStatus::Idle => format!("Versión instalada · v{APP_CURRENT_VERSION}"),
            UpdateCheckStatus::UpToDate => "No se han encontrado actualizaciones".to_string(),
            UpdateCheckStatus::Ahead(pub_ver) => {
                format!("Tu v{APP_CURRENT_VERSION} es más reciente que la publicada · v{pub_ver}")
            }
            UpdateCheckStatus::Available => format!("Versión instalada · v{APP_CURRENT_VERSION}"),
            UpdateCheckStatus::Error(err) => err.clone(),
        }
    };

    let update_card = ui::section_card(p).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                Icon::new(IconName::RefreshCw)
                                    .size(px(14.0))
                                    .text_color(theme::hex(p.accent_foreground)),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::hex(p.foreground))
                                    .child("Actualizaciones"),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::hex(p.muted))
                            .child(update_message),
                    ),
            )
            .child(if app.pending_update.is_some() {
                ui::primary_btn("about-view-update", p, "Actualizar")
                    .on_click(move |_, _, cx| {
                        open_update_entity.update(cx, |this, cx| {
                            this.settings.open = false;
                            this.show_update_modal = true;
                            cx.notify();
                        });
                    })
                    .into_any_element()
            } else {
                let btn_label = if app.is_checking_updates {
                    "Buscando…"
                } else if matches!(app.update_status, UpdateCheckStatus::Error(_)) {
                    "Reintentar"
                } else {
                    "Buscar actualizaciones"
                };
                ui::secondary_btn("about-check-updates", p, btn_label)
                    .when(app.is_checking_updates, |b| b.opacity(0.6))
                    .on_click(move |_, _, cx| {
                        check_entity.update(cx, |this, cx| this.check_updates_manual(cx));
                    })
                    .into_any_element()
            }),
    );

    let support_card = ui::section_card(p)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    Icon::new(IconName::Heart)
                        .size(px(15.0))
                        .text_color(theme::hex(0xEC4899)),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Apoyo Oficial & Canales de la Comunidad"),
                ),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("Synapse es un proyecto abierto de biglexj. Si te ayuda en tu flujo diario, puedes apoyar su desarrollo."),
        )
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap(px(8.0))
                .child(support_link_card(
                    "about-link-donations",
                    p,
                    IconName::Heart,
                    0xEC4899,
                    "Donaciones Oficiales",
                    "Yape, Plin y transferencias directas",
                    "https://www.biglexj.com/donaciones",
                ))
                .child(support_link_card(
                    "about-link-coffee",
                    p,
                    IconName::Coffee,
                    0xF59E0B,
                    "Buy Me a Coffee",
                    "Apoyo para café y servidores",
                    "https://buymeacoffee.com/biglexj",
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(inline_link_svg_btn(
                    "about-link-web",
                    p,
                    "icons/biglexj-symbol.svg",
                    "biglexj.com",
                    "https://biglexj.com/desarrollo/aurora-synapse",
                ))
                .child(inline_link_btn(
                    "about-link-gh-user",
                    p,
                    IconName::Github,
                    "@biglexj",
                    "https://github.com/biglexj",
                ))
                .child(inline_link_btn(
                    "about-link-repo",
                    p,
                    IconName::ExternalLink,
                    "Repositorio",
                    "https://github.com/biglexj/Aurora-Synapse",
                ))
                .child(inline_link_btn(
                    "about-link-issues",
                    p,
                    IconName::Bug,
                    "Reportar un problema",
                    "https://github.com/biglexj/Aurora-Synapse/issues",
                )),
        );

    let mut license_card = ui::section_card(p).child(
        div()
            .id("about-license-toggle")
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_between()
            .on_click(move |_, _, cx| {
                license_entity.update(cx, |this, cx| {
                    this.settings.license_expanded = !this.settings.license_expanded;
                    cx.notify();
                });
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Icon::new(IconName::Shield)
                            .size(px(15.0))
                            .text_color(theme::hex(p.accent_foreground)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::hex(p.foreground))
                            .child("Licencia e información técnica"),
                    ),
            )
            .child(
                Icon::new(if app.settings.license_expanded {
                    IconName::ChevronUp
                } else {
                    IconName::ChevronDown
                })
                .size(px(14.0))
                .text_color(theme::hex(p.muted)),
            ),
    );

    if app.settings.license_expanded {
        license_card = license_card
            .child(
                div()
                    .text_xs()
                    .text_color(theme::hex(p.muted))
                    .child("Synapse · GNU GPL v2.0 · Rust y GPUI Kit. Autor: biglexj."),
            )
            .child(inline_link_btn(
                "about-link-license",
                p,
                IconName::ExternalLink,
                "Consultar la licencia del proyecto",
                "https://github.com/biglexj/Aurora-Synapse/blob/main/LICENSE",
            ));
    }

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(hero)
        .child(update_card)
        .child(support_card)
        .child(license_card)
}

fn support_link_card(
    id: &'static str,
    p: Palette,
    icon: IconName,
    accent: u32,
    title: &'static str,
    sub: &'static str,
    url: &'static str,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .px(px(12.0))
        .py(px(10.0))
        .rounded(px(10.0))
        .bg(theme::hexa(accent, 0.14))
        .border_1()
        .border_color(theme::hexa(accent, 0.32))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(px(10.0))
        .hover(move |s| s.bg(theme::hexa(accent, 0.22)))
        .on_click(move |_, _, _| {
            let _ = platform::open_url_or_uri(url);
        })
        .child(
            div()
                .size(px(32.0))
                .rounded(px(999.0))
                .bg(theme::hexa(accent, 0.22))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(icon).size(px(15.0)).text_color(theme::hex(accent))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child(title),
                )
                .child(div().text_xs().text_color(theme::hex(p.muted)).child(sub)),
        )
        .child(
            Icon::new(IconName::ExternalLink)
                .size(px(13.0))
                .text_color(theme::hex(p.muted)),
        )
}

fn inline_link_btn(
    id: &'static str,
    p: Palette,
    icon: IconName,
    label: &'static str,
    url: &'static str,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    inline_link_inner(
        id,
        p,
        Icon::new(icon)
            .size(px(13.0))
            .text_color(theme::hex(p.accent_foreground))
            .into_any_element(),
        label,
        url,
    )
}

fn inline_link_svg_btn(
    id: &'static str,
    p: Palette,
    svg_path: &'static str,
    label: &'static str,
    url: &'static str,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    inline_link_inner(
        id,
        p,
        gpui_kit::svg()
            .path(svg_path)
            .size(px(13.0))
            .text_color(theme::hex(p.accent_foreground))
            .into_any_element(),
        label,
        url,
    )
}

fn inline_link_inner(
    id: &'static str,
    p: Palette,
    icon_el: gpui_kit::AnyElement,
    label: &'static str,
    url: &'static str,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .px(px(9.0))
        .py(px(5.0))
        .rounded(px(8.0))
        .bg(theme::hex(p.background))
        .border_1()
        .border_color(theme::hex(p.border_subtle))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(px(5.0))
        .hover(move |s| {
            s.bg(theme::hex(p.surface_hover))
                .border_color(theme::hex(p.control_border))
        })
        .on_click(move |_, _, _| {
            let _ = platform::open_url_or_uri(url);
        })
        .child(icon_el)
        .child(
            div()
                .text_xs()
                .text_color(theme::hex(p.foreground))
                .child(label),
        )
}
