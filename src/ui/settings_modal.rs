//! Modal de Ajustes de Synapse: Conexiones, Apariencia, General y Acerca de.

use crate::config::{ThemeFamily, ThemeMode};
use crate::mcp::devices::Device;
use crate::platform;
use crate::theme::{self, AURORA_DARK, AURORA_LIGHT, CLASSIC_DARK, CLASSIC_LIGHT, Palette};
use crate::ui::{self, app::{SynapseApp, UpdateCheckStatus}};
use crate::updater::APP_CURRENT_VERSION;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, scroll::ScrollableElement};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderImage, StatefulInteractiveElement, Styled, Window, div, img, px,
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
        move |_, cx| {
            close_backdrop.update(cx, |this, cx| {
                this.settings.open = false;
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

fn render_connections(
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

fn render_appearance(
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
            "Base común del ecosistema con matiz menta/esmeralda y Ely turquesa.",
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
        (
            ThemeMode::System,
            format!("Sistema ({})", if system_dark { "Oscuro" } else { "Claro" }),
        ),
        (ThemeMode::Dark, "Oscuro".to_string()),
        (ThemeMode::Light, "Claro".to_string()),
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
                        .child("Tema"),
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

fn render_general(
    app: &SynapseApp,
    p: Palette,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let view = cx.entity().clone();
    let autostart_entity = view.clone();
    let tray_entity = view;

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

fn render_about(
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
                .child(inline_link_btn(
                    "about-link-web",
                    p,
                    IconName::Globe,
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
        .child(
            Icon::new(icon)
                .size(px(13.0))
                .text_color(theme::hex(p.accent_foreground)),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::hex(p.foreground))
                .child(label),
        )
}
