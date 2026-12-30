//! Barra lateral fija de navegación de Synapse (PC).

use crate::features::updates::APP_CURRENT_VERSION;
use crate::ui::app::{AppPage, SynapseApp};
use crate::ui::modals::settings::SettingsTab;
use crate::ui::theme::{self, Palette};
use crate::ui;
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    div, img, px,
};

impl SynapseApp {
    pub(crate) fn render_sidebar(&self, p: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let view = cx.entity().clone();
        let about_entity = view.clone();
        let upd_entity = view.clone();

        let has_live_session = !self.screen.active_sessions.is_empty()
            || self.screen.host_state.clients_connected > 0
            || self.screen.mic_state.active
            || self.screen.webcam_state.active;

        let nav_items = [
            (AppPage::Home, "Inicio", IconName::House, has_live_session),
            (AppPage::Apps, "Apps", IconName::LayoutGrid, false),
            (AppPage::Settings, "Ajustes", IconName::Settings, false),
        ];

        let mut nav_list = div().flex().flex_col().gap(px(4.0));
        for (idx, (target_page, label, icon, show_dot)) in nav_items.into_iter().enumerate() {
            let active = self.page == target_page;
            let e = view.clone();
            let mut item = div()
                .id(format!("sidebar-nav-{idx}"))
                .w_full()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(11.0))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(Icon::new(icon).size(px(17.0)).text_color(theme::hex(
                            if active {
                                p.accent_foreground
                            } else {
                                p.muted
                            },
                        )))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(theme::hex(if active {
                                    p.foreground
                                } else {
                                    p.muted
                                }))
                                .child(label),
                        ),
                )
                .when(show_dot, |el| {
                    el.child(
                        div()
                            .size(px(7.0))
                            .rounded_full()
                            .bg(theme::hex(p.accent)),
                    )
                });

            if active {
                item = item
                    .bg(theme::hex(p.selection))
                    .border_1()
                    .border_color(theme::hexa(p.accent_foreground, 0.35));
            } else {
                item = item
                    .border_1()
                    .border_color(theme::hexa(p.surface, 0.0))
                    .hover(move |s| {
                        s.bg(theme::hex(p.surface_hover))
                            .text_color(theme::hex(p.foreground))
                    });
            }

            nav_list = nav_list.child(item.on_click(move |_, _, cx| {
                e.update(cx, |this, cx| {
                    this.page = target_page;
                    match target_page {
                        AppPage::Home => {
                            this.refresh_screen_devices(cx);
                        }
                        AppPage::Settings => match this.settings.tab {
                            SettingsTab::Connections => {
                                this.refresh_gallery_state(cx);
                                this.refresh_screen_devices(cx);
                            }
                            SettingsTab::ScreenAudio => {
                                this.refresh_screen_devices(cx);
                            }
                            SettingsTab::Mcp => {
                                this.refresh_mcp_status(cx);
                            }
                            _ => {}
                        },
                        AppPage::Apps => {}
                    }
                    cx.notify();
                });
            }));
        }

        let brand = div()
            .px(px(6.0))
            .pb(px(12.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                img("branding/icon.webp")
                    .size(px(36.0))
                    .rounded(px(10.0)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::hex(p.foreground))
                            .child("Synapse"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::hex(p.muted))
                            .child(format!("v{APP_CURRENT_VERSION}")),
                    ),
            );

        let bottom = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .pt(px(10.0))
            .border_t_1()
            .border_color(theme::hex(p.border_subtle))
            .when_some(self.pending_update.as_ref(), |el, upd| {
                let e = upd_entity.clone();
                el.child(
                    ui::primary_btn(
                        "sidebar-update-btn",
                        p,
                        format!("v{} disponible", upd.latest_version),
                    )
                    .w_full()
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
                div()
                    .id("sidebar-about-btn")
                    .w_full()
                    .px(px(12.0))
                    .py(px(9.0))
                    .rounded(px(10.0))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .hover(move |s| s.bg(theme::hex(p.surface_hover)))
                    .child(
                        Icon::new(IconName::Info)
                            .size(px(16.0))
                            .text_color(theme::hex(p.muted)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::hex(p.muted))
                            .child("Acerca de"),
                    )
                    .on_click(move |_, window, cx| {
                        about_entity.update(cx, |this, cx| {
                            this.capture_modal_backdrop_if_opening(window, cx);
                            this.about.license_expanded = false;
                            this.about.open = true;
                            cx.notify();
                        });
                    }),
            );

        div()
            .w(px(176.0))
            .flex_shrink_0()
            .h_full()
            .px(px(12.0))
            .py(px(16.0))
            .bg(theme::hex(p.surface))
            .border_r_1()
            .border_color(theme::hex(p.border_subtle))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(brand)
                    .child(nav_list),
            )
            .child(bottom)
    }
}
