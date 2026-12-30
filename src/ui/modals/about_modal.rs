//! Diálogo modal independiente «Acerca de Synapse».

use crate::features::updates::APP_CURRENT_VERSION;
use crate::platform;
use crate::ui::theme::{self, Palette};
use crate::ui::{
    self,
    app::{SynapseApp, UpdateCheckStatus},
};
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, Hsla, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px,
};

#[derive(Default)]
pub struct AboutModalState {
    pub open: bool,
    pub license_expanded: bool,
}

fn about_card(p: Palette) -> gpui_kit::Div {
    div()
        .w_full()
        .rounded(px(16.0))
        .border_1()
        .border_color(theme::hex(p.border_subtle))
        .bg(theme::hex(p.surface))
        .p(px(16.0))
        .flex()
        .flex_col()
}

fn section_heading(
    p: Palette,
    svg_path: &'static str,
    title: &'static str,
    icon_size: f32,
) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(14.0))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::hex(p.foreground))
        .child(
            gpui_kit::svg()
                .path(svg_path)
                .size(px(icon_size))
                .flex_shrink_0()
                .text_color(theme::hex(p.accent_foreground)),
        )
        .child(title)
}

fn about_pill(
    content: impl Into<SharedString>,
    bg: Hsla,
    text_color: Hsla,
    border: Option<Hsla>,
    bold: bool,
) -> gpui_kit::Div {
    div()
        .rounded_full()
        .bg(bg)
        .when_some(border, |d, c| d.border_1().border_color(c))
        .px(px(10.0))
        .py(px(2.0))
        .text_size(px(12.0))
        .font_weight(if bold {
            FontWeight::BOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(text_color)
        .child(content.into())
}

pub fn render(
    app: &SynapseApp,
    p: Palette,
    window: &Window,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::AnyElement {
    let view = cx.entity().clone();
    let close_btn = view.clone();
    let close_backdrop = view.clone();
    let check_entity = view.clone();
    let open_update_entity = view.clone();
    let license_entity = view;

    let viewport = window.viewport_size();
    let modal_w = px(660.0).min((viewport.width - px(48.0)).max(px(1.0)));
    let max_h = (viewport.height - px(40.0)).max(px(120.0));
    let compact = modal_w < px(480.0);

    let header = div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .flex_1()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .min_w_0()
                        .gap(px(8.0))
                        .child(
                            gpui_kit::svg()
                                .path("icons/about-info.svg")
                                .size(px(18.0))
                                .flex_shrink_0()
                                .text_color(theme::hex(p.accent_foreground)),
                        )
                        .child(
                            div()
                                .text_size(px(18.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::hex(p.foreground))
                                .truncate()
                                .child(if compact {
                                    "Acerca de"
                                } else {
                                    "Acerca de Synapse"
                                }),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme::hex(p.muted))
                        .child("Información del producto, licencia y canales oficiales"),
                ),
        )
        .child(
            ui::icon_btn("about-close-btn", p, IconName::X)
                .flex_shrink_0()
                .on_click(move |_, window, cx| {
                    close_btn.update(cx, |this, cx| {
                        this.close_about_modal(window, cx);
                    });
                }),
        );

    let hero = about_card(p).child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.0))
            .child(
                img("branding/icon.webp")
                    .size(px(56.0))
                    .flex_shrink_0()
                    .rounded(px(12.0)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::hex(p.foreground))
                            .truncate()
                            .child("Synapse"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme::hex(p.muted))
                            .child("Conecta tus dispositivos y dirige enlaces, texto y archivos hacia la aplicación adecuada."),
                    )
                    .child(
                        div()
                            .pt(px(4.0))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(about_pill(
                                format!("v{APP_CURRENT_VERSION}"),
                                theme::hexa(p.accent, 0.18),
                                theme::hex(p.accent_foreground),
                                None,
                                true,
                            ))
                            .child(about_pill(
                                "Windows 64-bit",
                                theme::hexa(p.info, 0.14),
                                theme::hex(p.info),
                                None,
                                false,
                            ))
                            .child(about_pill(
                                "GNU GPL v2.0",
                                theme::hexa(p.success, 0.15),
                                theme::hex(p.success),
                                None,
                                false,
                            ))
                            .child(about_pill(
                                "biglexj © 2026",
                                theme::hex(p.surface_raised),
                                theme::hex(p.muted),
                                Some(theme::hex(p.border_subtle)),
                                false,
                            )),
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
            UpdateCheckStatus::UpToDate => "Estás en la última versión".to_string(),
            UpdateCheckStatus::Ahead(pub_ver) => {
                if cfg!(debug_assertions) {
                    format!("Versión de desarrollo · publicada v{pub_ver}")
                } else {
                    format!("Estás en la última versión · v{APP_CURRENT_VERSION}")
                }
            }
            UpdateCheckStatus::Available => format!("Versión instalada · v{APP_CURRENT_VERSION}"),
            UpdateCheckStatus::Error(err) => err.clone(),
        }
    };

    let update_action = if app.pending_update.is_some() {
        ui::primary_btn("about-view-update", p, "Actualizar")
            .h(px(34.0))
            .px(px(12.0))
            .rounded(px(8.0))
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .flex_shrink_0()
            .on_click(move |_, _, cx| {
                open_update_entity.update(cx, |this, cx| {
                    this.about.open = false;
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
        let checking = app.is_checking_updates;
        let icon_color = if checking { p.muted } else { p.foreground };
        div()
            .id("about-check-updates")
            .h(px(34.0))
            .px(px(12.0))
            .rounded(px(8.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .text_size(px(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .border_1()
            .when(checking, |b| {
                b.bg(theme::hex(p.disabled_surface))
                    .border_color(theme::hex(p.border_subtle))
                    .text_color(theme::hex(p.disabled_foreground))
            })
            .when(!checking, |b| {
                b.bg(theme::hex(p.surface_raised))
                    .border_color(theme::hex(p.control_border))
                    .text_color(theme::hex(p.foreground))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme::hex(p.surface_hover)))
                    .active(move |s| s.bg(theme::hex(p.surface_pressed)))
                    .on_click(move |_, _, cx| {
                        check_entity.update(cx, |this, cx| this.check_updates_manual(cx));
                    })
            })
            .child(
                Icon::new(IconName::RefreshCw)
                    .size(px(14.0))
                    .text_color(theme::hex(icon_color)),
            )
            .child(btn_label)
            .into_any_element()
    };

    let update_card = about_card(p).gap(px(8.0)).child(
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(220.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(section_heading(
                        p,
                        "icons/about-clock.svg",
                        "Actualizaciones",
                        16.0,
                    ))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme::hex(p.muted))
                            .child(update_message),
                    ),
            )
            .child(update_action),
    );

    let pink_accent = if p.dark { 0xEC4899 } else { 0xDB2777 };
    let support_cards_row = if compact {
        div().w_full().flex().flex_col().gap(px(8.0))
    } else {
        div().w_full().flex().flex_row().gap(px(12.0))
    }
    .child(support_link_card(
        "about-link-donations",
        p,
        "icons/about-heart.svg",
        pink_accent,
        "Donaciones Oficiales",
        "Yape, Plin y transferencias directas",
        "https://www.biglexj.com/donaciones",
    ))
    .child(support_link_card(
        "about-link-coffee",
        p,
        "icons/about-coffee.svg",
        p.warning,
        "Buy Me a Coffee",
        "Apoyo para café y servidores",
        "https://buymeacoffee.com/biglexj",
    ));

    let support_card = about_card(p)
        .gap(px(12.0))
        .child(section_heading(
            p,
            "icons/about-heart.svg",
            "Apoyo y comunidad",
            15.0,
        ))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme::hex(p.muted))
                .child("Synapse es un proyecto abierto de biglexj. Si te ayuda en tu flujo diario, puedes apoyar su desarrollo."),
        )
        .child(support_cards_row)
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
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

    let chevron = if app.about.license_expanded {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };

    let mut license_footer = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .id("about-license-toggle")
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::hex(p.foreground))
                .hover(move |s| s.text_color(theme::hex(p.accent_foreground)))
                .on_click(move |_, _, cx| {
                    license_entity.update(cx, |this, cx| {
                        this.about.license_expanded = !this.about.license_expanded;
                        cx.notify();
                    });
                })
                .child(
                    Icon::new(chevron)
                        .size(px(14.0))
                        .text_color(theme::hex(p.muted)),
                )
                .child(
                    Icon::new(IconName::ShieldCheck)
                        .size(px(14.0))
                        .text_color(theme::hex(p.muted)),
                )
                .child("Licencias y componentes de terceros"),
        );

    if app.about.license_expanded {
        license_footer = license_footer.child(
            about_card(p)
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme::hex(p.muted))
                        .child("Synapse · GNU GPL v2.0 · Rust y GPUI Kit. Autor: biglexj."),
                )
                .child(
                    div().flex().items_center().child(inline_link_btn(
                        "about-link-license",
                        p,
                        IconName::ExternalLink,
                        "Consultar la licencia del proyecto",
                        "https://github.com/biglexj/Aurora-Synapse/blob/main/LICENSE",
                    )),
                ),
        );
    }

    let body = div()
        .id("about-modal-body")
        .w_full()
        .min_w_0()
        .flex_1()
        .min_h_0()
        .overflow_y_scrollbar()
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(hero)
                .child(update_card)
                .child(support_card)
                .child(license_footer),
        );

    div()
        .id("about-modal-shell")
        .absolute()
        .inset_0()
        .occlude()
        .child(
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .children(app.modal_backdrop.as_ref().cloned().map(|backdrop_img| {
                    img(backdrop_img)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                }))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(theme::hexa(p.background, 0.70)),
                ),
        )
        .flex()
        .items_center()
        .justify_center()
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            close_backdrop.update(cx, |this, cx| {
                this.close_about_modal(window, cx);
            });
        })
        .child(
            div()
                .id("about-modal-shell-card")
                .w(modal_w)
                .max_w_full()
                .max_h(max_h)
                .p(px(24.0))
                .gap(px(12.0))
                .rounded(px(24.0))
                .bg(theme::hex(p.surface_raised))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .shadow_lg()
                .overflow_hidden()
                .flex()
                .flex_col()
                .occlude()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .w_full()
                        .h(px(3.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(theme::hex(p.accent)),
                )
                .child(header)
                .child(
                    div()
                        .w_full()
                        .h(px(1.0))
                        .flex_shrink_0()
                        .bg(theme::hex(p.border_subtle)),
                )
                .child(body),
        )
        .into_any_element()
}

fn support_link_card(
    id: &'static str,
    p: Palette,
    svg_path: &'static str,
    accent: u32,
    title: &'static str,
    sub: &'static str,
    url: &'static str,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .cursor_pointer()
        .flex_1()
        .min_w_0()
        .rounded(px(12.0))
        .bg(theme::hexa(accent, 0.14))
        .border_1()
        .border_color(theme::hexa(accent, 0.32))
        .px(px(12.0))
        .py(px(12.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .hover(move |s| s.bg(theme::hexa(accent, 0.22)))
        .on_click(move |_, _, _| {
            let _ = platform::open_url_or_uri(url);
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(32.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(theme::hexa(accent, 0.18))
                        .child(
                            gpui_kit::svg()
                                .path(svg_path)
                                .size(px(16.0))
                                .flex_shrink_0()
                                .text_color(theme::hex(accent)),
                        ),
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
                                .text_size(px(12.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::hex(p.foreground))
                                .truncate()
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme::hex(p.muted))
                                .truncate()
                                .child(sub),
                        ),
                ),
        )
        .child(
            Icon::new(IconName::ExternalLink)
                .size(px(14.0))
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
            .size(px(14.0))
            .text_color(theme::hex(p.muted))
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
            .text_color(theme::hex(p.muted))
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
        .cursor_pointer()
        .h(px(30.0))
        .px(px(12.0))
        .rounded(px(8.0))
        .bg(theme::hex(p.surface_raised))
        .border_1()
        .border_color(theme::hex(p.border_subtle))
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::hex(p.foreground))
        .hover(move |s| {
            s.bg(theme::hex(p.surface_hover))
                .border_color(theme::hex(p.accent_foreground))
        })
        .on_click(move |_, _, _| {
            let _ = platform::open_url_or_uri(url);
        })
        .child(icon_el)
        .child(label)
}
