//! Modal de Ajustes de Synapse: Conexiones, Apariencia, General y Acerca de.

use super::PingStatus;
use crate::ui::app::SynapseApp;
use crate::ui::theme::{self, Palette};
use crate::ui;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, img,
    px,
};

pub(super) fn render_connections(
    app: &SynapseApp,
    p: Palette,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let view = cx.entity().clone();
    let s = &app.settings;

    let (status_label, status_color) = if s.gallery_paired {
        ("Conectada y autorizada", p.success)
    } else if s.gallery_reachable {
        ("Disponible · falta autorizar", p.warning)
    } else {
        ("Sin conexión autorizada", p.muted)
    };

    let mut gallery_card = ui::section_card(p)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            img("assets/icons/lienzo-gallery/icon.webp")
                                .size(px(34.0))
                                .rounded(px(8.0)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme::hex(p.muted))
                                        .child("Conexión con el teléfono"),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::hex(p.foreground))
                                        .child("Super Galería"),
                                ),
                        ),
                )
                .child(ui::badge_chip(
                    status_label,
                    status_color,
                    status_color,
                    Some(status_color),
                )),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("Consulta y transfiere medios usando la misma red local que Prisma. En Super Galería, abre Ajustes → Conectar con Synapse y escanea el QR o usa un código manual."),
        );

    if !s.gallery_devices.is_empty() {
        let mut dev_row = div().flex().items_center().gap(px(6.0)).flex_wrap().child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::hex(p.muted))
                .child("Detectados:"),
        );
        let active_addr = s.gallery_address.read(cx).value().to_string();
        for (idx, device) in s.gallery_devices.iter().enumerate() {
            let url = format!("http://{}:{}", device.address, device.port);
            let is_selected = active_addr.trim() == url;
            let e = view.clone();
            let url_clone = url.clone();
            dev_row = dev_row.child(
                ui::pill_chip(
                    format!("gal-dev-{idx}"),
                    p,
                    is_selected,
                    format!("{} ({})", device.device_name, device.address),
                )
                .on_click(move |_, window, cx| {
                    let target = url_clone.clone();
                    e.update(cx, |this, cx| {
                        this.settings.gallery_address.update(cx, |state, cx| {
                            state.set_value(target, window, cx);
                        });
                        cx.notify();
                    });
                }),
            );
        }
        gallery_card = gallery_card.child(dev_row);
    }

    let pair_entity = view.clone();
    let code_len = s.gallery_code.read(cx).value().trim().len();
    let addr_non_empty = !s.gallery_address.read(cx).value().trim().is_empty();
    let can_pair = !s.gallery_busy && code_len == 6 && addr_non_empty;

    gallery_card = gallery_card
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Dirección de Super Galería"),
                )
                .child(Input::new(&s.gallery_address).disabled(s.gallery_busy)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Código temporal del teléfono (6 dígitos)"),
                )
                .child(Input::new(&s.gallery_code).disabled(s.gallery_busy)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(if can_pair {
                    ui::primary_btn(
                        "gallery-pair-btn",
                        p,
                        if s.gallery_paired {
                            "Renovar conexión"
                        } else {
                            "Conectar Super Galería"
                        },
                    )
                    .on_click(move |_, window, cx| {
                        pair_entity.update(cx, |this, cx| this.pair_gallery_action(window, cx));
                    })
                    .into_any_element()
                } else {
                    div()
                        .px(px(14.0))
                        .py(px(8.0))
                        .rounded(px(9.0))
                        .bg(theme::hex(p.disabled_surface))
                        .text_color(theme::hex(p.disabled_foreground))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(if s.gallery_busy {
                            "Conectando…"
                        } else if s.gallery_paired {
                            "Renovar conexión"
                        } else {
                            "Conectar Super Galería"
                        })
                        .into_any_element()
                }),
        );

    if let Some(msg) = &s.gallery_message {
        gallery_card = gallery_card.child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child(msg.clone()),
        );
    }

    // Bloque QR + IP LAN
    let gen_qr_entity = view.clone();
    let cancel_qr_entity = view.clone();
    let ping_entity = view.clone();

    let mut qr_card = ui::section_card(p)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Conectar un teléfono por QR"),
                )
                .when_some(s.qr_connected_device.clone(), |el, dev_name| {
                    el.child(ui::badge_chip(
                        format!("{dev_name} vinculado"),
                        p.success,
                        p.success,
                        Some(p.success),
                    ))
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("En Super Galería o Synapse móvil, abre Ajustes → Conectar con Synapse y escanea este código. El vínculo dura hasta 12 horas."),
        );

    if let Some(qr_img) = s.qr_image.clone() {
        let expired = s.qr_expires_in == 0;
        let addr_note = s.qr_address.clone().unwrap_or_default();
        let status_line = if expired {
            "El QR caducó. Genera otro para conectar.".to_string()
        } else {
            format!("Caduca en {} s · {}", s.qr_expires_in, addr_note)
        };
        qr_card = qr_card.child(
            div()
                .p(px(12.0))
                .rounded(px(10.0))
                .bg(theme::hex(p.background))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .when(!expired, |el| {
                    el.child(
                        div()
                            .p(px(8.0))
                            .rounded(px(10.0))
                            .bg(theme::hex(0xFFFFFF))
                            .child(img(qr_img).size(px(196.0))),
                    )
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child(status_line),
                ),
        );
    }

    qr_card = qr_card.child(
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                ui::secondary_btn(
                    "qr-generate-btn",
                    p,
                    if s.qr_busy {
                        "Generando…"
                    } else if s.qr_image.is_some() {
                        "Generar otro QR"
                    } else {
                        "Mostrar QR de conexión"
                    },
                )
                .on_click(move |_, _, cx| {
                    gen_qr_entity.update(cx, |this, cx| this.generate_pc_qr(cx));
                }),
            )
            .when(s.qr_image.is_some(), |el| {
                el.child(
                    ui::secondary_btn("qr-cancel-btn", p, "Volver").on_click(move |_, _, cx| {
                        cancel_qr_entity.update(cx, |this, cx| this.cancel_pc_qr(cx));
                    }),
                )
            }),
    );

    if let Some(err) = &s.qr_error {
        qr_card = qr_card.child(
            div()
                .text_xs()
                .text_color(theme::hex(p.error))
                .child(err.clone()),
        );
    }

    let ping_label = match s.ping_status {
        PingStatus::Idle => "Probar conexión",
        PingStatus::Testing => "Conectando…",
        PingStatus::Ok => "Conectado",
        PingStatus::Fail => "Sin conexión",
    };

    let lan_card = ui::section_card(p)
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(theme::hex(p.foreground))
                .child("Dirección IP de la PC (LAN)"),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("Permite comprobar la disponibilidad del receptor LAN de Synapse en el puerto 49295."),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().child(Input::new(&s.pc_ip_input)))
                .child(
                    ui::secondary_btn("lan-ping-btn", p, ping_label).on_click(move |_, _, cx| {
                        ping_entity.update(cx, |this, cx| this.test_pc_lan_connection(cx));
                    }),
                ),
        );

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(gallery_card)
        .child(qr_card)
        .child(lan_card)
}
