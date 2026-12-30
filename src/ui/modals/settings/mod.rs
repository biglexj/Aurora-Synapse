//! Modal de Ajustes de Synapse: Conexiones, Apariencia y General.

pub mod appearance_general_tab;
pub mod connections_tab;

use appearance_general_tab::{render_appearance, render_general};
use connections_tab::render_connections;
use crate::features::mcp::devices::Device;
use crate::ui::app::SynapseApp;
use crate::ui::theme::{self, Palette};
use crate::ui;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::Icon;
use gpui_kit::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, RenderImage, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    px,
};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Connections,
    ScreenAudio,
    Mcp,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum PingStatus {
    #[default]
    Idle,
    Testing,
    Ok,
    Fail,
}

pub struct SettingsModalState {
    pub open: bool,
    pub tab: SettingsTab,
    pub gallery_devices: Vec<Device>,
    pub gallery_address: Entity<InputState>,
    pub gallery_code: Entity<InputState>,
    pub gallery_paired: bool,
    pub gallery_reachable: bool,
    pub gallery_url: Option<String>,
    pub gallery_busy: bool,
    pub gallery_message: Option<String>,
    pub qr_image: Option<Arc<RenderImage>>,
    pub qr_code: Option<String>,
    pub qr_show_image: bool,
    pub qr_address: Option<String>,
    pub qr_expires_in: u64,
    pub qr_connected_device: Option<String>,
    pub qr_busy: bool,
    pub qr_error: Option<String>,
    pub pc_ip_input: Entity<InputState>,
    pub ping_status: PingStatus,
    pub autostart: bool,
}

impl SettingsModalState {
    pub fn new(pc_ip: &str, autostart: bool, window: &mut Window, cx: &mut gpui_kit::App) -> Self {
        Self {
            open: false,
            tab: SettingsTab::General,
            gallery_devices: Vec::new(),
            gallery_address: cx.new(|cx| {
                InputState::new(window, cx).placeholder("http://IP-del-teléfono:49288")
            }),
            gallery_code: cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder("Código de 6 dígitos")
            }),
            gallery_paired: false,
            gallery_reachable: false,
            gallery_url: None,
            gallery_busy: false,
            gallery_message: None,
            qr_image: None,
            qr_code: None,
            qr_show_image: false,
            qr_address: None,
            qr_expires_in: 0,
            qr_connected_device: None,
            qr_busy: false,
            qr_error: None,
            pc_ip_input: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(pc_ip.to_string())
                    .placeholder("192.168.1.121")
            }),
            ping_status: PingStatus::Idle,
            autostart,
        }
    }
}

/// Página completa de Ajustes con pestañas (Conexiones, Pantalla y Audio, MCP, Apariencia, General).
pub fn render_page(
    app: &SynapseApp,
    p: Palette,
    window: &Window,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let view = cx.entity().clone();

    let tabs = [
        (SettingsTab::General, "General", IconName::SlidersHorizontal),
        (SettingsTab::Connections, "Conexiones", IconName::Link),
        (SettingsTab::ScreenAudio, "Pantalla y Audio", IconName::Monitor),
        (SettingsTab::Mcp, "MCP", IconName::Plug),
    ];

    let mut tab_bar = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_wrap()
        .flex_shrink_0();

    for (tab_id, label, icon) in tabs {
        let active = app.settings.tab == tab_id;
        let entity = view.clone();
        let btn_id = format!("settings-page-tab-{label}");
        let mut btn = div()
            .id(btn_id)
            .px(px(12.0))
            .py(px(5.0))
            .rounded(px(10.0))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_xs()
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .child(
                Icon::new(icon).size(px(14.0)).text_color(theme::hex(if active {
                    p.accent_foreground
                } else {
                    p.muted
                })),
            )
            .child(label);

        if active {
            btn = btn
                .bg(theme::hex(p.selection))
                .border_1()
                .border_color(theme::hex(p.accent_foreground))
                .text_color(theme::hex(p.foreground));
        } else {
            btn = btn
                .bg(theme::hex(p.surface))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .text_color(theme::hex(p.muted))
                .hover(move |s| {
                    s.bg(theme::hex(p.surface_hover))
                        .text_color(theme::hex(p.foreground))
                });
        }

        tab_bar = tab_bar.child(btn.on_click(move |_, _, cx| {
            entity.update(cx, |this, cx| {
                this.settings.tab = tab_id;
                match tab_id {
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
                }
                cx.notify();
            });
        }));
    }

    let wide_layout = window.viewport_size().width >= px(1080.0);

    let tab_body = match app.settings.tab {
        SettingsTab::General => {
            if wide_layout {
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(16.0))
                    .child(div().flex_1().min_w_0().child(render_appearance(app, p, window, cx)))
                    .child(div().flex_1().min_w_0().child(render_general(app, p, cx)))
            } else {
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(render_appearance(app, p, window, cx))
                    .child(render_general(app, p, cx))
            }
        }
        SettingsTab::Connections => {
            if wide_layout {
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(16.0))
                    .child(div().flex_1().min_w_0().child(render_connections(app, p, cx)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(crate::ui::modals::screen_modal::render_adb_connections_section(
                                app, p, cx,
                            )),
                    )
            } else {
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(render_connections(app, p, cx))
                    .child(crate::ui::modals::screen_modal::render_adb_connections_section(
                        app, p, cx,
                    ))
            }
        }
        SettingsTab::ScreenAudio => {
            crate::ui::modals::screen_modal::render_screen_audio_settings(
                app,
                p,
                wide_layout,
                cx,
            )
        }
        SettingsTab::Mcp => {
            crate::ui::modals::mcp_modal::render_embedded(app, p, wide_layout, cx)
        }
    };

    div()
        .size_full()
        .min_w_0()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            // Cabecera y barra de pestañas fijas: el contenido de cada pestaña hace scroll por dentro.
            div()
                .flex_none()
                .w_full()
                .px(px(24.0))
                .pt(px(20.0))
                .pb(px(14.0))
                .bg(theme::hex(p.background))
                .border_b_1()
                .border_color(theme::hex(p.border_subtle))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::hex(p.foreground))
                                .child("Ajustes"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::hex(p.muted))
                                .child("Conexiones de dispositivos, pantalla, audio, puente MCP y apariencia."),
                        ),
                )
                .child(tab_bar),
        )
        .child(
            div()
                .id("synapse-settings-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .px(px(24.0))
                .py(px(18.0))
                .overflow_y_scrollbar()
                .child(tab_body),
        )
}

#[allow(dead_code)]
pub fn render(
    app: &SynapseApp,
    p: Palette,
    window: &Window,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::AnyElement {
    let view = cx.entity().clone();
    let close_btn = view.clone();

    let viewport = window.viewport_size();
    let modal_w = px(660.0).min((viewport.width - px(48.0)).max(px(1.0)));
    let max_h = (viewport.height - px(40.0)).max(px(120.0));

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
                .items_center()
                .min_w_0()
                .flex_1()
                .gap(px(8.0))
                .child(
                    Icon::new(IconName::Settings)
                        .size(px(18.0))
                        .text_color(theme::hex(p.accent_foreground)),
                )
                .child(
                    div()
                        .text_size(px(18.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .truncate()
                        .child("Ajustes de Synapse"),
                ),
        )
        .child(
            ui::icon_btn("settings-close-btn", p, IconName::X)
                .flex_shrink_0()
                .on_click(move |_, window, cx| {
                    close_btn.update(cx, |this, cx| {
                        this.close_settings_modal(window, cx);
                    });
                }),
        );

    let tabs = [
        (SettingsTab::General, "General", IconName::SlidersHorizontal),
        (SettingsTab::Connections, "Conexiones", IconName::Link),
        (SettingsTab::ScreenAudio, "Pantalla y Audio", IconName::Monitor),
        (SettingsTab::Mcp, "MCP", IconName::Plug),
    ];

    let mut tab_bar = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_wrap()
        .flex_shrink_0();

    for (tab_id, label, icon) in tabs {
        let active = app.settings.tab == tab_id;
        let entity = view.clone();
        let btn_id = format!("settings-tab-{label}");
        let mut btn = div()
            .id(btn_id)
            .px(px(11.0))
            .py(px(6.0))
            .rounded(px(9.0))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_xs()
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .child(
                Icon::new(icon).size(px(14.0)).text_color(theme::hex(if active {
                    p.accent_foreground
                } else {
                    p.muted
                })),
            )
            .child(label);

        if active {
            btn = btn
                .bg(theme::hex(p.selection))
                .border_1()
                .border_color(theme::hex(p.accent_foreground))
                .text_color(theme::hex(p.foreground));
        } else {
            btn = btn
                .bg(theme::hex(p.surface))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .text_color(theme::hex(p.muted))
                .hover(move |s| {
                    s.bg(theme::hex(p.surface_hover))
                        .text_color(theme::hex(p.foreground))
                });
        }

        tab_bar = tab_bar.child(btn.on_click(move |_, _, cx| {
            entity.update(cx, |this, cx| {
                this.settings.tab = tab_id;
                if tab_id == SettingsTab::Connections {
                    this.refresh_gallery_state(cx);
                }
                cx.notify();
            });
        }));
    }

    let tab_body = match app.settings.tab {
        SettingsTab::General => div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(render_appearance(app, p, window, cx))
            .child(render_general(app, p, cx)),
        SettingsTab::Connections => render_connections(app, p, cx),
        SettingsTab::ScreenAudio => {
            crate::ui::modals::screen_modal::render_screen_audio_settings(app, p, false, cx)
        }
        SettingsTab::Mcp => crate::ui::modals::mcp_modal::render_embedded(app, p, false, cx),
    };

    let close_backdrop = view;
    div()
        .id("settings-modal-shell")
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
                this.close_settings_modal(window, cx);
            });
        })
        .child(
            div()
                .id("settings-modal-shell-card")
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
                .child(tab_bar)
                .child(
                    div()
                        .id("settings-modal-body")
                        .w_full()
                        .min_w_0()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .child(tab_body),
                ),
        )
        .into_any_element()
}
