//! Modal de Ajustes de Synapse: Conexiones, Apariencia, General y Acerca de.

pub mod about_tab;
pub mod appearance_general_tab;
pub mod connections_tab;

use about_tab::render_about;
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
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderImage, StatefulInteractiveElement, Styled, Window, div, px,
};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Connections,
    Appearance,
    General,
    About,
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
    pub qr_address: Option<String>,
    pub qr_expires_in: u64,
    pub qr_connected_device: Option<String>,
    pub qr_busy: bool,
    pub qr_error: Option<String>,
    pub pc_ip_input: Entity<InputState>,
    pub ping_status: PingStatus,
    pub autostart: bool,
    pub license_expanded: bool,
}

impl SettingsModalState {
    pub fn new(pc_ip: &str, autostart: bool, window: &mut Window, cx: &mut gpui_kit::App) -> Self {
        Self {
            open: false,
            tab: SettingsTab::Connections,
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
            license_expanded: false,
        }
    }
}

pub fn render(
    app: &SynapseApp,
    p: Palette,
    window: &Window,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::AnyElement {
    let view = cx.entity().clone();
    let close_btn = view.clone();

    let header = div()
        .px(px(18.0))
        .py(px(14.0))
        .border_b_1()
        .border_color(theme::hex(p.border_subtle))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    Icon::new(IconName::Settings)
                        .size(px(18.0))
                        .text_color(theme::hex(p.accent_foreground)),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Ajustes de Synapse"),
                ),
        )
        .child(
            ui::icon_btn("settings-close-btn", p, IconName::X).on_click(move |_, _, cx| {
                close_btn.update(cx, |this, cx| {
                    this.settings.open = false;
                    cx.notify();
                });
            }),
        );

    let tabs = [
        (SettingsTab::Connections, "Conexiones", IconName::Link),
        (SettingsTab::Appearance, "Apariencia", IconName::Palette),
        (SettingsTab::General, "General", IconName::SlidersHorizontal),
        (SettingsTab::About, "Acerca de", IconName::Info),
    ];

    let mut tab_bar = div()
        .px(px(18.0))
        .py(px(10.0))
        .border_b_1()
        .border_color(theme::hex(p.border_subtle))
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_wrap();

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
        SettingsTab::Connections => render_connections(app, p, cx),
        SettingsTab::Appearance => render_appearance(app, p, window, cx),
        SettingsTab::General => render_general(app, p, cx),
        SettingsTab::About => render_about(app, p, cx),
    };

    let close_backdrop = view;
    ui::modal_shell(
        "settings-modal-shell",
        p,
        640.0,
        app.modal_backdrop.as_ref(),
        move |_, cx| {
            close_backdrop.update(cx, |this, cx| {
                this.settings.open = false;
                this.modal_backdrop = None;
                cx.notify();
            });
        },
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(header)
            .child(tab_bar)
            .child(
                div()
                    .flex_1()
                    .p(px(18.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .overflow_y_scrollbar()
                    .child(tab_body),
            )
            .into_any_element(),
    )
    .into_any_element()
}
