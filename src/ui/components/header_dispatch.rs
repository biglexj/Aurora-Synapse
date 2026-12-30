//! Vista principal y controlador de estado de Synapse en GPUI.

use crate::features::updates::APP_CURRENT_VERSION;
use crate::ui::app::SynapseApp;
use crate::ui::modals::settings::SettingsTab;
use crate::ui::theme::{self, Palette};
use crate::ui;
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, img,
    px,
};

impl SynapseApp {
    #[allow(dead_code)]
    pub(crate) fn render_header(&self, p: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let view = cx.entity().clone();
        let screen_entity = view.clone();
        let mcp_entity = view.clone();
        let about_entity = view.clone();
        let settings_entity = view.clone();
        let upd_entity = view;

        let active_mirrors = self.screen.active_sessions.len();
        let screen_label = if active_mirrors > 0 {
            format!("Pantalla ({active_mirrors})")
        } else {
            "Pantalla".to_string()
        };

        div()
            .w_full()
            .px(px(20.0))
            .py(px(14.0))
            .bg(theme::hex(p.surface))
            .border_b_1()
            .border_color(theme::hex(p.border_subtle))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        img("branding/icon.webp")
                            .size(px(44.0))
                            .rounded(px(12.0)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::hex(p.accent_foreground))
                                    .child("ORQUESTADOR DEL ECOSISTEMA"),
                            )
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
                                    .child(
                                        div()
                                            .px(px(7.0))
                                            .py(px(1.5))
                                            .rounded_full()
                                            .bg(theme::hex(p.background))
                                            .border_1()
                                            .border_color(theme::hex(p.border_subtle))
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::hex(p.muted))
                                            .child(format!("v{APP_CURRENT_VERSION}")),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::hex(p.muted))
                                    .child("Tus dispositivos y aplicaciones, conectados."),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .when_some(self.pending_update.as_ref(), |el, upd| {
                        let e = upd_entity.clone();
                        el.child(
                            ui::primary_btn(
                                "header-update-badge",
                                p,
                                format!("v{} disponible", upd.latest_version),
                            )
                            .on_click(move |_, window, cx| {
                                e.update(cx, |this, cx| {
                                    this.capture_modal_backdrop_if_opening(window, cx);
                                    this.show_update_modal = true;
                                    cx.notify();
                                });
                            }),
                        )
                    })
                    .child(
                        ui::secondary_btn("header-screen-btn", p, screen_label)
                            .child(
                                Icon::new(IconName::Smartphone)
                                    .size(px(14.0))
                                    .text_color(theme::hex(p.accent_foreground)),
                            )
                            .on_click(move |_, window, cx| {
                                screen_entity.update(cx, |this, cx| {
                                    this.capture_modal_backdrop_if_opening(window, cx);
                                    this.mcp.open = false;
                                    this.about.open = false;
                                    this.settings.open = false;
                                    this.screen.open = true;
                                    this.refresh_screen_devices(cx);
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        ui::secondary_btn("header-mcp-btn", p, "MCP")
                            .child(
                                Icon::new(IconName::Plug)
                                    .size(px(14.0))
                                    .text_color(theme::hex(p.accent_foreground)),
                            )
                            .on_click(move |_, window, cx| {
                                mcp_entity.update(cx, |this, cx| {
                                    this.capture_modal_backdrop_if_opening(window, cx);
                                    this.screen.open = false;
                                    this.about.open = false;
                                    this.settings.open = false;
                                    this.mcp.open = true;
                                    this.refresh_mcp_status(cx);
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        ui::icon_btn("header-about-btn", p, IconName::Info).on_click(
                            move |_, window, cx| {
                                about_entity.update(cx, |this, cx| {
                                    this.capture_modal_backdrop_if_opening(window, cx);
                                    this.screen.open = false;
                                    this.settings.open = false;
                                    this.mcp.open = false;
                                    this.about.license_expanded = false;
                                    this.about.open = true;
                                    cx.notify();
                                });
                            },
                        ),
                    )
                    .child(
                        ui::icon_btn("header-settings-btn", p, IconName::Settings).on_click(
                            move |_, window, cx| {
                                settings_entity.update(cx, |this, cx| {
                                    this.capture_modal_backdrop_if_opening(window, cx);
                                    this.screen.open = false;
                                    this.about.open = false;
                                    this.mcp.open = false;
                                    this.settings.open = true;
                                    if this.settings.tab == SettingsTab::Connections {
                                        this.refresh_gallery_state(cx);
                                    }
                                    cx.notify();
                                });
                            },
                        ),
                    ),
            )
    }

    pub(crate) fn render_dispatch_card(&self, p: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let view = cx.entity().clone();
        let dispatch_entity = view.clone();
        let rec_entity = view.clone();

        let can_dispatch = !self.input_text.trim().is_empty() && !self.is_dispatching;

        let mut device_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
        for (idx, dev) in self.devices.iter().enumerate() {
            let active = self.selected_device == dev.id;
            let e = view.clone();
            let dev_id = dev.id.clone();
            let dev_os = dev.os.clone();
            let icon = if dev.device_type == "mobile" {
                IconName::Smartphone
            } else {
                IconName::Monitor
            };
            device_row = device_row.child(
                ui::pill_chip(format!("dev-pill-{idx}"), p, active, dev.name.clone())
                    .child(
                        Icon::new(icon).size(px(13.0)).text_color(theme::hex(if active {
                            p.accent_foreground
                        } else {
                            p.muted
                        })),
                    )
                    .on_click(move |_, _, cx| {
                        let id = dev_id.clone();
                        let os = dev_os.clone();
                        e.update(cx, |this, cx| {
                            this.selected_device = id;
                            if !os.is_empty() {
                                this.selected_platform = os;
                            }
                            cx.notify();
                        });
                    }),
            );
        }

        let mut card = ui::section_card(p)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .flex_wrap()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(260.0))
                            .child(Input::new(&self.dispatch_input)),
                    )
                    .child(if can_dispatch {
                        ui::primary_btn("dispatch-submit-btn", p, "Despachar")
                            .child(
                                Icon::new(IconName::Send)
                                    .size(px(14.0))
                                    .text_color(theme::hex(p.on_accent)),
                            )
                            .on_click(move |_, window, cx| {
                                dispatch_entity.update(cx, |this, cx| {
                                    this.dispatch(None, window, cx);
                                });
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
                            .child(if self.is_dispatching {
                                "Enviando..."
                            } else {
                                "Despachar"
                            })
                            .into_any_element()
                    }),
            )
            .child(device_row);

        if let Some(cls) = &self.classification {
            if let Some(rec_app) = self.apps.iter().find(|a| a.id == cls.recommended_app_id) {
                let accent = theme::parse_hex_color(&rec_app.accent_color).unwrap_or(p.accent);
                let rec_id = rec_app.id.clone();
                card = card.child(
                    div()
                        .p(px(10.0))
                        .rounded(px(10.0))
                        .bg(theme::hex(p.background))
                        .border_1()
                        .border_color(theme::hex(p.border_subtle))
                        .border_l_4()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .flex_wrap()
                                .child(
                                    div()
                                        .size(px(9.0))
                                        .rounded(px(999.0))
                                        .bg(theme::hex(accent)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::hex(p.foreground))
                                        .child(rec_app.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme::hex(p.muted))
                                        .child(cls.reason.clone()),
                                ),
                        )
                        .child(
                            ui::secondary_btn(
                                "rec-dispatch-btn",
                                p,
                                format!("Enviar a {}", rec_app.name),
                            )
                            .on_click(move |_, window, cx| {
                                let id = rec_id.clone();
                                rec_entity.update(cx, |this, cx| {
                                    this.dispatch(Some(id), window, cx);
                                });
                            }),
                        ),
                );
            }
        }

        if let Some((text, tone)) = &self.status_message {
            card = card.child(ui::status_banner(p, *tone, text.clone()));
        }

        card
    }
}
