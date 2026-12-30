//! Pestaña de Conexiones del modal de Ajustes de Synapse.

use super::PingStatus;
use crate::ui::app::SynapseApp;
use crate::ui::theme::{self, Palette};
use crate::ui::{self, StatusTone};
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    ClipboardItem, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, img, px,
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
                        .py(px(5.0))
                        .rounded(px(9.0))
                        .bg(theme::hex(p.disabled_surface))
                        .border_1()
                        .border_color(theme::hex(p.border_subtle))
                        .text_color(theme::hex(p.disabled_foreground))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex()
                        .items_center()
                        .justify_center()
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

    // Bloque Vinculación persistente (Código de 6 dígitos + QR opcional)
    let gen_qr_entity = view.clone();
    let cancel_qr_entity = view.clone();
    let toggle_qr_img_entity = view.clone();
    let revoke_entity = view.clone();
    let ping_entity = view.clone();
    let saved_peers = crate::features::peer::paired_device_names();
    let has_active_invite = s.qr_code.is_some() || s.qr_image.is_some();

    let mut qr_card = ui::section_card(p)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Vincular teléfono"),
                )
                .when(!saved_peers.is_empty(), |el| {
                    el.child(ui::badge_chip(
                        format!("{} vinculado(s)", saved_peers.len()),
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
                .child("Genera un código de 6 dígitos o muestra el QR para vincular Synapse móvil. El vínculo se guarda aunque reinicies el PC."),
        );

    if !saved_peers.is_empty() {
        let mut peers_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .flex_wrap()
            .p(px(10.0))
            .rounded(px(10.0))
            .bg(theme::hex(p.background))
            .border_1()
            .border_color(theme::hex(p.border_subtle));
        let mut names_wrap = div().flex().items_center().gap(px(6.0)).flex_wrap();
        for name in &saved_peers {
            names_wrap = names_wrap.child(ui::badge_chip(
                name.clone(),
                p.accent,
                p.accent_foreground,
                Some(p.accent),
            ));
        }
        peers_row = peers_row.child(names_wrap).child(
            ui::secondary_btn("paired-revoke-all-btn", p, "Desvincular").on_click(
                move |_, _, cx| {
                    revoke_entity.update(cx, |this, cx| this.revoke_paired_devices(cx));
                },
            ),
        );
        qr_card = qr_card.child(peers_row);
    }

    if has_active_invite {
        let expired = s.qr_expires_in == 0;
        let addr_note = s.qr_address.clone().unwrap_or_default();
        let status_line = if expired {
            "El código caducó. Genera uno nuevo para vincular.".to_string()
        } else {
            format!("Caduca en {} s · {}", s.qr_expires_in, addr_note)
        };
        let formatted_code = s
            .qr_code
            .as_deref()
            .map(|c| {
                if c.len() == 6 {
                    format!("{} {}", &c[..3], &c[3..])
                } else {
                    c.to_string()
                }
            })
            .unwrap_or_default();

        let mut invite_box = div()
            .p(px(14.0))
            .rounded(px(12.0))
            .bg(theme::hex(p.background))
            .border_1()
            .border_color(theme::hex(p.border_subtle))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0));

        if !expired && !formatted_code.is_empty() {
            let raw_code = s.qr_code.clone().unwrap_or_default();
            let copy_entity = view.clone();
            invite_box = invite_box
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child("Código de vinculación"),
                )
                .child(
                    div()
                        .id("qr-code-copy-box")
                        .pl(px(20.0))
                        .pr(px(12.0))
                        .py(px(8.0))
                        .rounded(px(12.0))
                        .cursor_pointer()
                        .bg(theme::hexa(p.accent, 0.14))
                        .border_1()
                        .border_color(theme::hexa(p.accent, 0.45))
                        .hover(move |st| {
                            st.bg(theme::hexa(p.accent, 0.22))
                                .border_color(theme::hex(p.accent_foreground))
                        })
                        .active(move |st| st.bg(theme::hexa(p.accent, 0.28)))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_size(px(28.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::hex(p.foreground))
                                .child(formatted_code),
                        )
                        .child(
                            div()
                                .size(px(32.0))
                                .rounded(px(8.0))
                                .bg(theme::hexa(p.accent, 0.18))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    Icon::new(IconName::Copy)
                                        .size(px(16.0))
                                        .text_color(theme::hex(p.accent_foreground)),
                                ),
                        )
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(raw_code.clone()));
                            copy_entity.update(cx, |this, cx| {
                                this.show_toast(
                                    "Código copiado al portapapeles.",
                                    StatusTone::Success,
                                    cx,
                                );
                            });
                        }),
                );
        }

        if !expired && s.qr_show_image {
            if let Some(qr_img) = s.qr_image.clone() {
                invite_box = invite_box.child(
                    div()
                        .p(px(8.0))
                        .rounded(px(10.0))
                        .bg(theme::hex(0xFFFFFF))
                        .child(img(qr_img).size(px(184.0))),
                );
            }
        }

        invite_box = invite_box.child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child(status_line),
        );

        qr_card = qr_card.child(invite_box);
    }

    qr_card = qr_card.child(
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .flex_wrap()
            .child(
                ui::primary_btn(
                    "qr-generate-btn",
                    p,
                    if s.qr_busy {
                        "Generando…"
                    } else if has_active_invite {
                        "Generar otro código"
                    } else {
                        "Generar código de vinculación"
                    },
                )
                .on_click(move |_, _, cx| {
                    gen_qr_entity.update(cx, |this, cx| this.generate_pc_qr(cx));
                }),
            )
            .when(has_active_invite && s.qr_image.is_some(), |el| {
                let label = if s.qr_show_image {
                    "Ocultar QR"
                } else {
                    "Mostrar QR"
                };
                el.child(
                    ui::secondary_btn("qr-toggle-img-btn", p, label).on_click(move |_, _, cx| {
                        toggle_qr_img_entity.update(cx, |this, cx| {
                            this.settings.qr_show_image = !this.settings.qr_show_image;
                            cx.notify();
                        });
                    }),
                )
            })
            .when(has_active_invite, |el| {
                el.child(
                    ui::secondary_btn("qr-cancel-btn", p, "Cerrar").on_click(move |_, _, cx| {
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

    let host_running = app.screen.host_state.running;
    let lan_ip_text = app
        .screen
        .host_state
        .listen_ip
        .clone()
        .unwrap_or_else(|| "Red local".to_string());
    let usb_text = app
        .screen
        .host_state
        .usb_reverse_serial
        .as_deref()
        .map(|serial| format!("USB activo ({serial})"))
        .unwrap_or_else(|| "Sin cable USB activo".to_string());

    let lan_card = ui::section_card(p)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Enlace local y red de la PC (LAN / USB)"),
                )
                .child(ui::badge_chip(
                    if host_running {
                        "Puertos activos"
                    } else {
                        "Receptor inactivo"
                    },
                    if host_running { p.success } else { p.muted },
                    if host_running { p.success } else { p.muted },
                    Some(if host_running { p.success } else { p.muted }),
                )),
        )
        .child(
            div()
                .p(px(10.0))
                .rounded(px(10.0))
                .bg(theme::hex(p.background))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::hex(p.foreground))
                        .child(format!("{lan_ip_text} · Puertos 49295 / 49297")),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child(usb_text),
                ),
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
        .child(qr_card)
        .child(lan_card)
        .child(gallery_card)
}
