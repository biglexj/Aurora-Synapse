//! Modal de Pantalla (Teléfono ↔ PC): reflejo `scrcpy` USB/Wi-Fi y vista de monitor PC → Teléfono.

use crate::features::screen::clipboard::ClipboardSyncState;
use crate::features::screen::host::{DisplayTarget, HostStreamState};
use crate::features::screen::mic::{AudioInputDevice, AudioOutputDevice, MicStreamState};
use crate::features::screen::photos::{PhonePhotoItem, PhonePhotoSource};
use crate::features::screen::webcam::WebcamStreamState;
use crate::features::screen::{
    ActiveMirrorSession, AdbDevice, AdbDeviceState, ScreenToolchain, TransportKind,
};
use crate::ui::theme::{self, Palette};
use crate::ui::{self, StatusTone, app::SynapseApp};
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenTab {
    #[default]
    PhoneToPc,
    PcToPhone,
}

pub struct ScreenModalState {
    pub open: bool,
    pub tab: ScreenTab,
    pub toolchain: ScreenToolchain,
    pub devices: Vec<AdbDevice>,
    pub active_sessions: Vec<ActiveMirrorSession>,
    pub displays: Vec<DisplayTarget>,
    pub host_state: HostStreamState,
    pub audio_outputs: Vec<AudioOutputDevice>,
    pub audio_inputs: Vec<AudioInputDevice>,
    pub mic_state: MicStreamState,
    pub webcam_state: WebcamStreamState,
    pub webcam_preview: Option<(u64, std::sync::Arc<gpui_kit::RenderImage>)>,
    pub clipboard_state: ClipboardSyncState,
    pub refreshing: bool,
    pub busy_message: Option<String>,
    pub feedback: Option<(String, StatusTone)>,
    pub wifi_addr_input: Entity<InputState>,
    pub pair_expanded: bool,
    pub pair_addr_input: Entity<InputState>,
    pub pair_code_input: Entity<InputState>,
    pub phone_preview: Option<(String, std::sync::Arc<gpui_kit::RenderImage>)>,
    pub home_photos: Vec<PhonePhotoItem>,
    pub home_photos_source: Option<PhonePhotoSource>,
    pub home_photos_loading: bool,
    pub home_photos_loaded_once: bool,
    pub home_photos_note: Option<String>,
    pub home_photos_serial: Option<String>,
}

impl ScreenModalState {
    pub fn new(last_wifi_addr: &str, window: &mut Window, cx: &mut gpui_kit::App) -> Self {
        let initial_wifi = last_wifi_addr.to_string();
        Self {
            open: false,
            tab: ScreenTab::PhoneToPc,
            toolchain: ScreenToolchain::default(),
            devices: Vec::new(),
            active_sessions: Vec::new(),
            displays: Vec::new(),
            host_state: HostStreamState::default(),
            audio_outputs: Vec::new(),
            audio_inputs: Vec::new(),
            mic_state: MicStreamState::default(),
            webcam_state: WebcamStreamState::default(),
            webcam_preview: None,
            clipboard_state: ClipboardSyncState::default(),
            refreshing: false,
            busy_message: None,
            feedback: None,
            wifi_addr_input: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(initial_wifi)
                    .placeholder("192.168.1.50:5555")
            }),
            pair_expanded: false,
            pair_addr_input: cx.new(|cx| {
                InputState::new(window, cx).placeholder("192.168.1.50:37123")
            }),
            pair_code_input: cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder("Código de 6 dígitos")
            }),
            phone_preview: None,
            home_photos: Vec::new(),
            home_photos_source: None,
            home_photos_loading: false,
            home_photos_loaded_once: false,
            home_photos_note: None,
            home_photos_serial: None,
        }
    }
}

/// Sección embebida de conexiones Android / ADB (USB y Wi-Fi) para Ajustes → Conexiones.
pub fn render_adb_connections_section(
    app: &SynapseApp,
    p: Palette,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let view = cx.entity().clone();
    let refresh_btn = view.clone();
    let s = &app.screen;
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Dispositivos Android y ADB (USB / Wi-Fi)"),
                )
                .child(
                    ui::secondary_btn(
                        "settings-adb-refresh-btn",
                        p,
                        if s.refreshing {
                            "Actualizando…"
                        } else {
                            "Actualizar"
                        },
                    )
                    .child(
                        Icon::new(IconName::RefreshCw)
                            .size(px(13.0))
                            .text_color(theme::hex(p.foreground)),
                    )
                    .on_click(move |_, _, cx| {
                        refresh_btn.update(cx, |this, cx| this.refresh_screen_devices(cx));
                    }),
                ),
        )
        .child(render_phone_to_pc_connections_only(app, p, cx))
}

/// Sección embebida de Pantalla (`scrcpy` + Monitor PC → Teléfono) y Audio para Ajustes → Pantalla y Audio.
pub fn render_screen_audio_settings(
    app: &SynapseApp,
    p: Palette,
    wide_layout: bool,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let view = cx.entity().clone();
    let refresh_btn = view.clone();
    let s = &app.screen;
    let opts = &app.prefs.mirror;
    let mirror_options_card = render_options_card(p, opts, &view);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child("Configura pantallas, calidad de reflejo, micrófono virtual y salida de audio."),
                )
                .child(
                    ui::secondary_btn(
                        "settings-screen-refresh-btn",
                        p,
                        if s.refreshing {
                            "Actualizando…"
                        } else {
                            "Actualizar dispositivos"
                        },
                    )
                    .child(
                        Icon::new(IconName::RefreshCw)
                            .size(px(13.0))
                            .text_color(theme::hex(p.foreground)),
                    )
                    .on_click(move |_, _, cx| {
                        refresh_btn.update(cx, |this, cx| this.refresh_screen_devices(cx));
                    }),
                ),
        )
        .child(render_pc_to_phone_layout(
            app,
            p,
            wide_layout,
            Some(mirror_options_card),
            cx,
        ))
}

fn render_phone_to_pc_connections_only(
    app: &SynapseApp,
    p: Palette,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let view = cx.entity().clone();
    let s = &app.screen;
    let has_adb = s.toolchain.adb_path.is_some();
    let has_scrcpy = s.toolchain.scrcpy_path.is_some();
    let busy = s.busy_message.is_some();

    let adb_label = if has_adb {
        "ADB listo"
    } else {
        "ADB no encontrado"
    };
    let adb_color = if has_adb { p.success } else { p.warning };
    let scrcpy_label = match (&s.toolchain.scrcpy_path, &s.toolchain.scrcpy_version) {
        (Some(_), Some(ver)) => format!("scrcpy v{ver}"),
        (Some(_), None) => "scrcpy listo".to_string(),
        (None, _) => "scrcpy no encontrado".to_string(),
    };
    let scrcpy_color = if has_scrcpy { p.success } else { p.warning };

    let mut tools_card = ui::section_card(p).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .flex_wrap()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Icon::new(IconName::Plug)
                            .size(px(14.0))
                            .text_color(theme::hex(p.accent_foreground)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::hex(p.foreground))
                            .child("Herramientas locales"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_wrap()
                    .child(ui::badge_chip(adb_label, adb_color, adb_color, Some(adb_color)))
                    .child(ui::badge_chip(
                        scrcpy_label,
                        scrcpy_color,
                        scrcpy_color,
                        Some(scrcpy_color),
                    )),
            ),
    );
    if !has_adb || !has_scrcpy {
        tools_card = tools_card.child(ui::status_banner(
            p,
            StatusTone::Warning,
            "Instala adb y scrcpy en PATH, o define SYNAPSE_ADB_PATH y SYNAPSE_SCRCPY_PATH para habilitar el reflejo.",
        ));
    }

    let mut devices_card = ui::section_card(p).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::hex(p.foreground))
                    .child("Dispositivos detectados (USB y Wi-Fi)"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::hex(p.muted))
                    .child(format!("{} detectados", s.devices.len())),
            ),
    );

    if s.devices.is_empty() {
        devices_card = devices_card.child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child(if !has_adb {
                    "ADB no está disponible para consultar dispositivos."
                } else if s.refreshing {
                    "Buscando dispositivos Android por USB y Wi-Fi…"
                } else {
                    "No hay dispositivos conectados. Conecta tu teléfono por USB con Depuración USB activa o usa la conexión por Wi-Fi abajo."
                }),
        );
    } else {
        for (idx, dev) in s.devices.iter().enumerate() {
            let is_live = s.active_sessions.iter().any(|sess| sess.serial == dev.serial);
            let transport_label = match dev.transport {
                TransportKind::Usb => "USB",
                TransportKind::Wifi => "Wi-Fi",
            };
            let transport_color = match dev.transport {
                TransportKind::Usb => p.info,
                TransportKind::Wifi => p.accent_foreground,
            };
            let (state_label, state_color) = match &dev.state {
                AdbDeviceState::Device => ("Listo", p.success),
                AdbDeviceState::Unauthorized => ("Sin autorizar", p.warning),
                AdbDeviceState::Offline => ("Desconectado", p.muted),
                AdbDeviceState::Other(other) => (other.as_str(), p.muted),
            };

            let mut actions = div().flex().items_center().gap(px(6.0)).flex_wrap();
            if is_live {
                let stop_entity = view.clone();
                let serial = dev.serial.clone();
                actions = actions
                    .child(ui::badge_chip("EN VIVO", p.accent, p.accent_foreground, Some(p.accent)))
                    .child(
                        ui::secondary_btn(format!("adb-stop-{idx}"), p, "Detener").on_click(
                            move |_, _, cx| {
                                let serial = serial.clone();
                                stop_entity.update(cx, |this, cx| this.stop_screen_mirror(serial, cx));
                            },
                        ),
                    );
            } else if dev.is_ready() && has_scrcpy {
                let start_entity = view.clone();
                let dev_clone = dev.clone();
                actions = actions.child(
                    ui::primary_btn(format!("adb-mirror-{idx}"), p, "Reflejar").on_click(
                        move |_, _, cx| {
                            let target = dev_clone.clone();
                            start_entity.update(cx, |this, cx| this.start_screen_mirror(target, cx));
                        },
                    ),
                );
            }
            if dev.transport == TransportKind::Usb && dev.is_ready() && has_adb && !busy {
                let wifi_entity = view.clone();
                let usb_serial = dev.serial.clone();
                actions = actions.child(
                    ui::secondary_btn(format!("adb-to-wifi-{idx}"), p, "Pasar a Wi-Fi")
                        .on_click(move |_, window, cx| {
                            let serial = usb_serial.clone();
                            wifi_entity.update(cx, |this, cx| {
                                this.switch_usb_device_to_wifi(serial, window, cx);
                            });
                        }),
                );
            } else if dev.transport == TransportKind::Wifi && has_adb && !busy {
                let disc_entity = view.clone();
                let wifi_serial = dev.serial.clone();
                actions = actions.child(
                    ui::secondary_btn(format!("adb-disc-{idx}"), p, "Desconectar").on_click(
                        move |_, _, cx| {
                            let serial = wifi_serial.clone();
                            disc_entity.update(cx, |this, cx| this.disconnect_screen_wifi(serial, cx));
                        },
                    ),
                );
            }

            devices_card = devices_card.child(
                div()
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(theme::hex(p.background))
                    .border_1()
                    .border_color(theme::hex(p.border_subtle))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::hex(p.foreground))
                                            .child(dev.display_name()),
                                    )
                                    .child(ui::badge_chip(transport_label, transport_color, transport_color, None))
                                    .child(ui::badge_chip(state_label, state_color, state_color, Some(state_color))),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::hex(p.muted))
                                    .child(dev.serial.clone()),
                            ),
                    )
                    .child(actions),
            );
        }
    }

    let connect_entity = view.clone();
    let scan_lan_entity = view.clone();
    let toggle_pair_entity = view.clone();
    let pair_entity = view.clone();
    let chevron = if s.pair_expanded {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };

    let mut wifi_card = ui::section_card(p)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            Icon::new(IconName::Link)
                                .size(px(14.0))
                                .text_color(theme::hex(p.accent_foreground)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::hex(p.foreground))
                                .child("Conectar por Wi-Fi (ADB inalámbrico)"),
                        ),
                )
                .child(if has_adb && !busy {
                    ui::secondary_btn("adb-wifi-scan-lan-btn", p, "Buscar en red local")
                        .on_click(move |_, window, cx| {
                            scan_lan_entity.update(cx, |this, cx| {
                                this.scan_screen_wifi_lan(window, cx);
                            });
                        })
                        .into_any_element()
                } else {
                    disabled_pill(p, "Buscar en red local").into_any_element()
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(220.0))
                        .child(Input::new(&s.wifi_addr_input).disabled(!has_adb || busy)),
                )
                .child(if has_adb && !busy {
                    ui::primary_btn("adb-wifi-connect-btn", p, "Conectar Wi-Fi")
                        .on_click(move |_, _, cx| {
                            connect_entity.update(cx, |this, cx| this.connect_screen_wifi(cx));
                        })
                        .into_any_element()
                } else {
                    disabled_pill(p, "Conectar Wi-Fi").into_any_element()
                }),
        )
        .child(
            div()
                .id("adb-pair-toggle")
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::hex(p.foreground))
                .hover(move |st| st.text_color(theme::hex(p.accent_foreground)))
                .on_click(move |_, _, cx| {
                    toggle_pair_entity.update(cx, |this, cx| {
                        this.screen.pair_expanded = !this.screen.pair_expanded;
                        cx.notify();
                    });
                })
                .child(Icon::new(chevron).size(px(14.0)).text_color(theme::hex(p.muted)))
                .child("Emparejar por código (Android 11+)"),
        );

    if s.pair_expanded {
        wifi_card = wifi_card.child(
            div()
                .p(px(10.0))
                .rounded(px(10.0))
                .bg(theme::hex(p.background))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child("En el teléfono: Opciones de desarrollador → Depuración inalámbrica → Emparejar con código."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .child(Input::new(&s.pair_addr_input).disabled(!has_adb || busy)),
                        )
                        .child(
                            div()
                                .w(px(160.0))
                                .child(Input::new(&s.pair_code_input).disabled(!has_adb || busy)),
                        )
                        .child(if has_adb && !busy {
                            ui::secondary_btn("adb-pair-btn", p, "Emparejar")
                                .on_click(move |_, window, cx| {
                                    pair_entity.update(cx, |this, cx| {
                                        this.pair_screen_wifi(window, cx);
                                    });
                                })
                                .into_any_element()
                        } else {
                            disabled_pill(p, "Emparejar").into_any_element()
                        }),
                ),
        );
    }

    let mut container = div().flex().flex_col().gap(px(12.0)).child(tools_card);
    if let Some(msg) = &s.busy_message {
        container = container.child(ui::status_banner(p, StatusTone::Info, msg.clone()));
    } else if let Some((msg, tone)) = &s.feedback {
        container = container.child(ui::status_banner(p, *tone, msg.clone()));
    }
    container.child(devices_card).child(wifi_card)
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
    let refresh_btn = view.clone();
    let close_backdrop = view.clone();

    let state = &app.screen;

    let header = div()
        .px(px(20.0))
        .py(px(14.0))
        .border_b_1()
        .border_color(theme::hex(p.border_subtle))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    Icon::new(IconName::Smartphone)
                        .size(px(18.0))
                        .text_color(theme::hex(p.accent_foreground)),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Pantalla (Teléfono ↔ PC)"),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    ui::secondary_btn(
                        "screen-refresh-btn",
                        p,
                        if state.refreshing {
                            "Actualizando…"
                        } else {
                            "Actualizar"
                        },
                    )
                    .child(
                        Icon::new(IconName::RefreshCw)
                            .size(px(14.0))
                            .text_color(theme::hex(p.foreground)),
                    )
                    .on_click(move |_, _, cx| {
                        refresh_btn.update(cx, |this, cx| this.refresh_screen_devices(cx));
                    }),
                )
                .child(
                    ui::icon_btn("screen-close-btn", p, IconName::X).on_click(
                        move |_, window, cx| {
                            close_btn.update(cx, |this, cx| {
                                this.close_screen_modal(window, cx);
                            });
                        },
                    ),
                ),
        );

    let tabs = [
        (ScreenTab::PhoneToPc, "Teléfono → PC (scrcpy)", IconName::Smartphone),
        (ScreenTab::PcToPhone, "PC → Teléfono (Monitor)", IconName::Monitor),
    ];

    let mut tab_bar = div()
        .px(px(20.0))
        .py(px(10.0))
        .border_b_1()
        .border_color(theme::hex(p.border_subtle))
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_wrap();

    for (tab_id, label, icon) in tabs {
        let active = state.tab == tab_id;
        let tab_entity = view.clone();
        tab_bar = tab_bar.child(
            ui::pill_chip(format!("screen-tab-{label}"), p, active, label)
                .child(
                    Icon::new(icon).size(px(13.0)).text_color(theme::hex(if active {
                        p.accent_foreground
                    } else {
                        p.muted
                    })),
                )
                .on_click(move |_, _, cx| {
                    tab_entity.update(cx, |this, cx| {
                        this.screen.tab = tab_id;
                        cx.notify();
                    });
                }),
        );
    }

    let body_content = match state.tab {
        ScreenTab::PhoneToPc => render_phone_to_pc(app, p, cx),
        ScreenTab::PcToPhone => render_pc_to_phone(app, p, cx),
    };

    let body = div()
        .id("screen-modal-body")
        .flex_1()
        .min_h_0()
        .p(px(20.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .overflow_y_scrollbar()
        .child(body_content);

    ui::modal_shell(
        "screen-modal-shell",
        p,
        700.0,
        window.viewport_size(),
        app.modal_backdrop.as_ref(),
        move |window, cx| {
            close_backdrop.update(cx, |this, cx| {
                this.close_screen_modal(window, cx);
            });
        },
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(header)
            .child(tab_bar)
            .child(body)
            .into_any_element(),
    )
    .into_any_element()
}

fn render_phone_to_pc(
    app: &SynapseApp,
    p: Palette,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let view = cx.entity().clone();
    let s = &app.screen;
    let has_adb = s.toolchain.adb_path.is_some();
    let has_scrcpy = s.toolchain.scrcpy_path.is_some();
    let busy = s.busy_message.is_some();

    let adb_label = if has_adb {
        "ADB listo"
    } else {
        "ADB no encontrado"
    };
    let adb_color = if has_adb { p.success } else { p.warning };

    let scrcpy_label = match (&s.toolchain.scrcpy_path, &s.toolchain.scrcpy_version) {
        (Some(_), Some(ver)) => format!("scrcpy v{ver}"),
        (Some(_), None) => "scrcpy listo".to_string(),
        (None, _) => "scrcpy no encontrado".to_string(),
    };
    let scrcpy_color = if has_scrcpy { p.success } else { p.warning };

    let mut tools_card = ui::section_card(p).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .flex_wrap()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Icon::new(IconName::Plug)
                            .size(px(14.0))
                            .text_color(theme::hex(p.accent_foreground)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::hex(p.foreground))
                            .child("Herramientas locales"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_wrap()
                    .child(ui::badge_chip(adb_label, adb_color, adb_color, Some(adb_color)))
                    .child(ui::badge_chip(
                        scrcpy_label,
                        scrcpy_color,
                        scrcpy_color,
                        Some(scrcpy_color),
                    )),
            ),
    );

    if !has_adb || !has_scrcpy {
        tools_card = tools_card.child(ui::status_banner(
            p,
            StatusTone::Warning,
            "Instala adb y scrcpy en PATH, o define SYNAPSE_ADB_PATH y SYNAPSE_SCRCPY_PATH para habilitar el reflejo.",
        ));
    }

    let mut devices_card = ui::section_card(p).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::hex(p.foreground))
                    .child("Dispositivos detectados (USB y Wi-Fi)"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::hex(p.muted))
                    .child(format!("{} detectados", s.devices.len())),
            ),
    );

    if s.devices.is_empty() {
        devices_card = devices_card.child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child(if !has_adb {
                    "ADB no está disponible para consultar dispositivos."
                } else if s.refreshing {
                    "Buscando dispositivos Android por USB y Wi-Fi…"
                } else {
                    "No hay dispositivos conectados. Conecta tu teléfono por USB con Depuración USB activa o usa la conexión por Wi-Fi abajo."
                }),
        );
    } else {
        for (idx, dev) in s.devices.iter().enumerate() {
            let is_live = s.active_sessions.iter().any(|sess| sess.serial == dev.serial);
            let transport_label = match dev.transport {
                TransportKind::Usb => "USB",
                TransportKind::Wifi => "Wi-Fi",
            };
            let transport_color = match dev.transport {
                TransportKind::Usb => p.info,
                TransportKind::Wifi => p.accent_foreground,
            };
            let (state_label, state_color) = match &dev.state {
                AdbDeviceState::Device => ("Listo", p.success),
                AdbDeviceState::Unauthorized => ("Sin autorizar", p.warning),
                AdbDeviceState::Offline => ("Desconectado", p.muted),
                AdbDeviceState::Other(other) => (other.as_str(), p.muted),
            };

            let mut actions = div().flex().items_center().gap(px(6.0)).flex_wrap();
            if is_live {
                let stop_entity = view.clone();
                let serial = dev.serial.clone();
                actions = actions
                    .child(ui::badge_chip(
                        "EN VIVO",
                        p.accent,
                        p.accent_foreground,
                        Some(p.accent),
                    ))
                    .child(
                        ui::secondary_btn(format!("screen-stop-{idx}"), p, "Detener").on_click(
                            move |_, _, cx| {
                                let serial = serial.clone();
                                stop_entity.update(cx, |this, cx| {
                                    this.stop_screen_mirror(serial, cx);
                                });
                            },
                        ),
                    );
            } else if dev.is_ready() && has_scrcpy {
                let start_entity = view.clone();
                let dev_clone = dev.clone();
                actions = actions.child(
                    ui::primary_btn(format!("screen-mirror-{idx}"), p, "Reflejar").on_click(
                        move |_, _, cx| {
                            let target = dev_clone.clone();
                            start_entity.update(cx, |this, cx| {
                                this.start_screen_mirror(target, cx);
                            });
                        },
                    ),
                );
            }

            if dev.transport == TransportKind::Usb && dev.is_ready() && has_adb && !busy {
                let wifi_entity = view.clone();
                let usb_serial = dev.serial.clone();
                actions = actions.child(
                    ui::secondary_btn(format!("screen-to-wifi-{idx}"), p, "Pasar a Wi-Fi")
                        .on_click(move |_, window, cx| {
                            let serial = usb_serial.clone();
                            wifi_entity.update(cx, |this, cx| {
                                this.switch_usb_device_to_wifi(serial, window, cx);
                            });
                        }),
                );
            } else if dev.transport == TransportKind::Wifi && has_adb && !busy {
                let disc_entity = view.clone();
                let wifi_serial = dev.serial.clone();
                actions = actions.child(
                    ui::secondary_btn(format!("screen-disc-{idx}"), p, "Desconectar").on_click(
                        move |_, _, cx| {
                            let serial = wifi_serial.clone();
                            disc_entity.update(cx, |this, cx| {
                                this.disconnect_screen_wifi(serial, cx);
                            });
                        },
                    ),
                );
            }

            devices_card = devices_card.child(
                div()
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .bg(theme::hex(p.background))
                    .border_1()
                    .border_color(theme::hex(p.border_subtle))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::hex(p.foreground))
                                            .child(dev.display_name()),
                                    )
                                    .child(ui::badge_chip(
                                        transport_label,
                                        transport_color,
                                        transport_color,
                                        None,
                                    ))
                                    .child(ui::badge_chip(
                                        state_label,
                                        state_color,
                                        state_color,
                                        Some(state_color),
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::hex(p.muted))
                                    .child(dev.serial.clone()),
                            ),
                    )
                    .child(actions),
            );
        }
    }

    let connect_entity = view.clone();
    let scan_lan_entity = view.clone();
    let toggle_pair_entity = view.clone();
    let pair_entity = view.clone();
    let chevron = if s.pair_expanded {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };

    let mut wifi_card = ui::section_card(p)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            Icon::new(IconName::Link)
                                .size(px(14.0))
                                .text_color(theme::hex(p.accent_foreground)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::hex(p.foreground))
                                .child("Conectar por Wi-Fi (ADB inalámbrico)"),
                        ),
                )
                .child(if has_adb && !busy {
                    ui::secondary_btn("screen-wifi-scan-lan-btn", p, "Buscar en red local")
                        .on_click(move |_, window, cx| {
                            scan_lan_entity.update(cx, |this, cx| {
                                this.scan_screen_wifi_lan(window, cx);
                            });
                        })
                        .into_any_element()
                } else {
                    disabled_pill(p, "Buscar en red local").into_any_element()
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(220.0))
                        .child(Input::new(&s.wifi_addr_input).disabled(!has_adb || busy)),
                )
                .child(if has_adb && !busy {
                    ui::primary_btn("screen-wifi-connect-btn", p, "Conectar Wi-Fi")
                        .on_click(move |_, _, cx| {
                            connect_entity.update(cx, |this, cx| this.connect_screen_wifi(cx));
                        })
                        .into_any_element()
                } else {
                    disabled_pill(p, "Conectar Wi-Fi").into_any_element()
                }),
        )
        .child(
            div()
                .id("screen-pair-toggle")
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::hex(p.foreground))
                .hover(move |st| st.text_color(theme::hex(p.accent_foreground)))
                .on_click(move |_, _, cx| {
                    toggle_pair_entity.update(cx, |this, cx| {
                        this.screen.pair_expanded = !this.screen.pair_expanded;
                        cx.notify();
                    });
                })
                .child(
                    Icon::new(chevron)
                        .size(px(14.0))
                        .text_color(theme::hex(p.muted)),
                )
                .child("Emparejar por código (Android 11+)"),
        );

    if s.pair_expanded {
        wifi_card = wifi_card.child(
            div()
                .p(px(10.0))
                .rounded(px(10.0))
                .bg(theme::hex(p.background))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child("En el teléfono: Opciones de desarrollador → Depuración inalámbrica → Emparejar con código."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .child(Input::new(&s.pair_addr_input).disabled(!has_adb || busy)),
                        )
                        .child(
                            div()
                                .w(px(160.0))
                                .child(Input::new(&s.pair_code_input).disabled(!has_adb || busy)),
                        )
                        .child(if has_adb && !busy {
                            ui::secondary_btn("screen-pair-btn", p, "Emparejar")
                                .on_click(move |_, window, cx| {
                                    pair_entity.update(cx, |this, cx| {
                                        this.pair_screen_wifi(window, cx);
                                    });
                                })
                                .into_any_element()
                        } else {
                            disabled_pill(p, "Emparejar").into_any_element()
                        }),
                ),
        );
    }

    let opts = &app.prefs.mirror;
    let options_card = render_options_card(p, opts, &view);

    let mut container = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(tools_card);

    if let Some(msg) = &s.busy_message {
        container = container.child(ui::status_banner(p, StatusTone::Info, msg.clone()));
    } else if let Some((msg, tone)) = &s.feedback {
        container = container.child(ui::status_banner(p, *tone, msg.clone()));
    }

    container
        .child(devices_card)
        .child(wifi_card)
        .child(options_card)
}

fn render_options_card(
    p: Palette,
    opts: &crate::features::screen::MirrorOptions,
    view: &Entity<SynapseApp>,
) -> gpui_kit::Div {
    let sizes = [(0u16, "Nativa"), (1080, "1080"), (1600, "1600"), (1920, "1920")];
    let mut size_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for (val, label) in sizes {
        let e = view.clone();
        size_row = size_row.child(
            ui::pill_chip(format!("screen-size-{val}"), p, opts.max_size == val, label).on_click(
                move |_, _, cx| {
                    e.update(cx, |this, cx| {
                        this.update_mirror_options(|m| m.max_size = val, cx);
                    });
                },
            ),
        );
    }

    let fps_list = [30u16, 60, 90, 120];
    let mut fps_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for val in fps_list {
        let e = view.clone();
        fps_row = fps_row.child(
            ui::pill_chip(
                format!("screen-fps-{val}"),
                p,
                opts.max_fps == val,
                format!("{val}"),
            )
            .on_click(move |_, _, cx| {
                e.update(cx, |this, cx| {
                    this.update_mirror_options(|m| m.max_fps = val, cx);
                });
            }),
        );
    }

    let bitrates = [4u16, 8, 12, 20];
    let mut bitrate_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for val in bitrates {
        let e = view.clone();
        bitrate_row = bitrate_row.child(
            ui::pill_chip(
                format!("screen-br-{val}"),
                p,
                opts.bit_rate_mbps == val,
                format!("{val}M"),
            )
            .on_click(move |_, _, cx| {
                e.update(cx, |this, cx| {
                    this.update_mirror_options(|m| m.bit_rate_mbps = val, cx);
                });
            }),
        );
    }

    let e_audio = view.clone();
    let e_off = view.clone();
    let e_awake = view.clone();
    let e_top = view.clone();
    let e_ro = view.clone();

    ui::section_card(p)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    Icon::new(IconName::SlidersHorizontal)
                        .size(px(14.0))
                        .text_color(theme::hex(p.accent_foreground)),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Opciones de reflejo (scrcpy)"),
                ),
        )
        .child(option_pills_row(p, "Resolución máx.", size_row))
        .child(option_pills_row(p, "FPS", fps_row))
        .child(option_pills_row(p, "Bitrate", bitrate_row))
        .child(switch_row(
            p,
            "screen-opt-audio",
            "Audio del teléfono",
            "Reenvía el audio del dispositivo hacia la PC.",
            opts.audio,
            move |next, cx| {
                e_audio.update(cx, |this, cx| {
                    this.update_mirror_options(|m| m.audio = next, cx);
                });
            },
        ))
        .child(switch_row(
            p,
            "screen-opt-screen-off",
            "Apagar pantalla del teléfono",
            "Ahorra batería manteniendo el reflejo activo en la PC.",
            opts.turn_screen_off,
            move |next, cx| {
                e_off.update(cx, |this, cx| {
                    this.update_mirror_options(|m| m.turn_screen_off = next, cx);
                });
            },
        ))
        .child(switch_row(
            p,
            "screen-opt-stay-awake",
            "Mantener despierto",
            "Evita que el teléfono se bloquee mientras se refleja.",
            opts.stay_awake,
            move |next, cx| {
                e_awake.update(cx, |this, cx| {
                    this.update_mirror_options(|m| m.stay_awake = next, cx);
                });
            },
        ))
        .child(switch_row(
            p,
            "screen-opt-top",
            "Siempre encima",
            "Mantiene la ventana de reflejo sobre otras ventanas.",
            opts.always_on_top,
            move |next, cx| {
                e_top.update(cx, |this, cx| {
                    this.update_mirror_options(|m| m.always_on_top = next, cx);
                });
            },
        ))
        .child(switch_row(
            p,
            "screen-opt-readonly",
            "Solo lectura (sin control)",
            "Muestra la pantalla sin enviar clics ni teclado.",
            opts.read_only,
            move |next, cx| {
                e_ro.update(cx, |this, cx| {
                    this.update_mirror_options(|m| m.read_only = next, cx);
                });
            },
        ))
}

#[allow(dead_code)]
fn render_pc_to_phone(
    app: &SynapseApp,
    p: Palette,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    render_pc_to_phone_layout(app, p, false, None, cx)
}

fn render_pc_to_phone_layout(
    app: &SynapseApp,
    p: Palette,
    wide_layout: bool,
    mirror_options_card: Option<gpui_kit::Div>,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let view = cx.entity().clone();
    let s = &app.screen;
    let has_ffmpeg = s.toolchain.ffmpeg_path.is_some();
    let running = s.host_state.running;
    let busy = s.busy_message.is_some();
    let has_idd = s.displays.iter().any(|d| d.is_virtual_idd);
    let opts = &app.prefs.host_stream;

    let status_label = if running {
        format!("Transmitiendo · :{}", s.host_state.port)
    } else {
        "Detenido".to_string()
    };
    let status_color = if running { p.success } else { p.muted };
    let ff_label = if has_ffmpeg {
        "ffmpeg listo"
    } else {
        "ffmpeg no encontrado"
    };
    let ff_color = if has_ffmpeg { p.success } else { p.warning };

    let mut status_card = ui::section_card(p).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .flex_wrap()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Icon::new(IconName::Monitor)
                            .size(px(15.0))
                            .text_color(theme::hex(p.accent_foreground)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::hex(p.foreground))
                            .child("Servidor de monitor PC → Teléfono"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_wrap()
                    .child(ui::badge_chip(ff_label, ff_color, ff_color, Some(ff_color)))
                    .child(ui::badge_chip(
                        status_label,
                        status_color,
                        status_color,
                        Some(status_color),
                    )),
            ),
    );

    if !has_ffmpeg {
        status_card = status_card.child(ui::status_banner(
            p,
            StatusTone::Warning,
            "Instala ffmpeg (con soporte ddagrab/h264) en PATH o define SYNAPSE_FFMPEG_PATH para transmitir la pantalla del PC.",
        ));
    }

    if running {
        let addr = match &s.host_state.listen_ip {
            Some(ip) => format!("Wi-Fi: {ip}:{}", s.host_state.port),
            None => format!("Puerto LAN: :{}", s.host_state.port),
        };
        let usb_info = match &s.host_state.usb_reverse_serial {
            Some(ser) => format!(" · USB adb reverse activo ({ser})"),
            None => String::new(),
        };
        status_card = status_card.child(ui::status_banner(
            p,
            StatusTone::Success,
            format!(
                "{} · {}×{} · {} cliente(s){usb_info}",
                addr, s.host_state.width, s.host_state.height, s.host_state.clients_connected
            ),
        ));
    } else if !has_idd {
        status_card = status_card.child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("Modo espejo DXGI listo. Si usas la PC sin monitor físico o sin internet, instala el monitor virtual en la sección Drivers virtuales."),
        );
    } else {
        status_card = status_card.child(ui::status_banner(
            p,
            StatusTone::Info,
            "Monitor virtual activo · Se adapta automáticamente a la resolución de tu teléfono sin internet.",
        ));
    }

    if let Some(err) = &s.host_state.last_error {
        status_card = status_card.child(ui::status_banner(p, StatusTone::Error, err.clone()));
    }

    let action_entity = view.clone();
    let toggle_btn = if running {
        ui::secondary_btn("host-stop-btn", p, "Detener monitor")
            .on_click(move |_, _, cx| {
                action_entity.update(cx, |this, cx| this.stop_host_monitor(cx));
            })
            .into_any_element()
    } else if has_ffmpeg && !s.displays.is_empty() && !busy {
        ui::primary_btn("host-start-btn", p, "Iniciar monitor")
            .on_click(move |_, _, cx| {
                action_entity.update(cx, |this, cx| this.start_host_monitor(cx));
            })
            .into_any_element()
    } else {
        disabled_pill(p, "Iniciar monitor").into_any_element()
    };

    status_card = status_card.child(div().flex().items_center().gap(px(8.0)).child(toggle_btn));

    let mut displays_card = ui::section_card(p).child(
        div()
            .text_sm()
            .font_weight(FontWeight::BOLD)
            .text_color(theme::hex(p.foreground))
            .child("Pantalla a transmitir"),
    );

    if s.displays.is_empty() {
        displays_card = displays_card.child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("Pulsa Actualizar para enumerar los monitores del equipo."),
        );
    } else {
        for disp in &s.displays {
            let selected = opts.display_index == disp.index;
            let e = view.clone();
            let idx = disp.index;
            let mut badges = div().flex().items_center().gap(px(6.0));
            if disp.is_primary {
                badges = badges.child(ui::badge_chip("Principal", p.info, p.info, None));
            }
            if disp.is_virtual_idd {
                badges = badges.child(ui::badge_chip(
                    "Virtual IDD",
                    p.accent,
                    p.accent_foreground,
                    Some(p.accent),
                ));
            }
            displays_card = displays_card.child(
                div()
                    .id(format!("host-disp-{idx}"))
                    .p(px(10.0))
                    .rounded(px(10.0))
                    .cursor_pointer()
                    .bg(theme::hex(if selected { p.selection } else { p.background }))
                    .border_1()
                    .border_color(theme::hex(if selected {
                        p.accent_foreground
                    } else {
                        p.border_subtle
                    }))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .on_click(move |_, _, cx| {
                        e.update(cx, |this, cx| {
                            this.update_host_stream_options(|o| o.display_index = idx, cx);
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::hex(p.foreground))
                                    .child(disp.label()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::hex(p.muted))
                                    .child(if disp.device_string.is_empty() {
                                        "Adaptador de pantalla".to_string()
                                    } else {
                                        disp.device_string.clone()
                                    }),
                            ),
                    )
                    .child(badges),
            );
        }
    }

    let widths = [
        (0u32, "Nativa (Teléfono)"),
        (1600, "1600"),
        (1920, "1920"),
        (2560, "2560"),
    ];
    let mut width_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for (val, label) in widths {
        let e = view.clone();
        width_row = width_row.child(
            ui::pill_chip(format!("host-w-{val}"), p, opts.max_width == val, label).on_click(
                move |_, _, cx| {
                    e.update(cx, |this, cx| {
                        this.update_host_stream_options(|o| o.max_width = val, cx);
                    });
                },
            ),
        );
    }

    let mut fps_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for val in [30u16, 60, 90, 120] {
        let e = view.clone();
        fps_row = fps_row.child(
            ui::pill_chip(format!("host-fps-{val}"), p, opts.fps == val, format!("{val}"))
                .on_click(move |_, _, cx| {
                    e.update(cx, |this, cx| {
                        this.update_host_stream_options(|o| o.fps = val, cx);
                    });
                }),
        );
    }

    let mut br_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
    for val in [8u16, 16, 24, 32] {
        let e = view.clone();
        br_row = br_row.child(
            ui::pill_chip(
                format!("host-br-{val}"),
                p,
                opts.bit_rate_mbps == val,
                format!("{val}M"),
            )
            .on_click(move |_, _, cx| {
                e.update(cx, |this, cx| {
                    this.update_host_stream_options(|o| o.bit_rate_mbps = val, cx);
                });
            }),
        );
    }

    let opts_card = ui::section_card(p)
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(theme::hex(p.foreground))
                .child("Calidad de transmisión (H.264)"),
        )
        .child(option_pills_row(p, "Ancho máx.", width_row))
        .child(option_pills_row(p, "FPS", fps_row))
        .child(option_pills_row(p, "Bitrate", br_row));

    let live_mic = crate::features::screen::mic::mic_stream_state();
    let has_synapse_audio = s
        .audio_outputs
        .iter()
        .any(|o| o.name.to_ascii_lowercase().contains("synapse"));
    let fallback_virtual_audio = s
        .audio_outputs
        .iter()
        .find(|o| o.is_virtual_cable && !o.name.to_ascii_lowercase().contains("synapse"));

    // ── Tarjeta unificada de Drivers virtuales (estado real: Instalado / No instalado) ──
    let virtual_disp_detail = s
        .displays
        .iter()
        .find(|d| d.is_virtual_idd)
        .map(|d| format!("{} · Adapta la resolución al teléfono sin internet.", d.label()))
        .unwrap_or_else(|| {
            "Permite usar tu teléfono como pantalla 100 % sin internet ni monitor físico."
                .to_string()
        });
    let audio_driver_detail = if has_synapse_audio {
        "Dispositivo «Synapse Microphone» listo en Windows.".to_string()
    } else if let Some(fb) = fallback_virtual_audio {
        format!(
            "Usando «{}» como respaldo. Instala el driver propio para tener «Synapse Microphone».",
            fb.name
        )
    } else {
        "Necesario para que Windows y tus apps reconozcan el teléfono como micrófono.".to_string()
    };

    let e_install_vdd = view.clone();
    let e_install_audio = view.clone();
    let e_install_webcam = view.clone();
    let e_install_prelogin = view.clone();
    let has_vcam_driver = s.webcam_state.virtual_camera_backend.is_driver_installed();
    let has_prelogin_svc = crate::platform::prelogin_service::is_service_installed();
    let webcam_driver_detail = if has_vcam_driver {
        "Filtro DirectShow «Synapse Camera» listo para Zoom, Teams, Discord y OBS.".to_string()
    } else {
        format!(
            "{}. Instálalo una vez para exponer el móvil como cámara web del sistema.",
            s.webcam_state.virtual_camera_backend.label()
        )
    };
    let prelogin_detail = if has_prelogin_svc {
        "Servicio activo: permite ver y desbloquear Windows desde el teléfono (USB o Wi-Fi) antes de poner la contraseña.".to_string()
    } else {
        "Permite usar el teléfono como monitor en la pantalla de inicio de sesión antes de escribir tu contraseña.".to_string()
    };
    let drivers_card = ui::section_card(p)
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(theme::hex(p.foreground))
                .child("Drivers virtuales de Synapse"),
        )
        .child(driver_status_row(
            p,
            "drv-vdd-install-btn",
            "Monitor virtual Synapse",
            virtual_disp_detail,
            has_idd,
            busy,
            move |cx| {
                e_install_vdd.update(cx, |this, cx| this.install_synapse_display_driver(cx));
            },
        ))
        .child(driver_status_row(
            p,
            "drv-audio-install-btn",
            "Micrófono virtual Synapse",
            audio_driver_detail,
            has_synapse_audio,
            busy,
            move |cx| {
                e_install_audio.update(cx, |this, cx| this.install_synapse_audio_driver(cx));
            },
        ))
        .child(driver_status_row(
            p,
            "drv-webcam-install-btn",
            "Cámara virtual Synapse",
            webcam_driver_detail,
            has_vcam_driver,
            busy,
            move |cx| {
                e_install_webcam.update(cx, |this, cx| this.install_synapse_webcam_driver(cx));
            },
        ))
        .child(driver_status_row(
            p,
            "drv-prelogin-install-btn",
            "Monitor antes de iniciar sesión",
            prelogin_detail,
            has_prelogin_svc,
            busy,
            move |cx| {
                e_install_prelogin.update(cx, |this, cx| this.install_synapse_prelogin_service(cx));
            },
        ));

    let mic_badge_label = if live_mic.active {
        format!("Activo · {} Hz", live_mic.sample_rate)
    } else if has_synapse_audio {
        "Instalado".to_string()
    } else {
        "En espera".to_string()
    };
    let mic_badge_color = if live_mic.active || has_synapse_audio {
        p.success
    } else {
        p.muted
    };
    let mut mic_header_actions = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_wrap()
        .child(ui::badge_chip(
            mic_badge_label,
            mic_badge_color,
            mic_badge_color,
            Some(mic_badge_color),
        ));
    if live_mic.active {
        let e_stop_mic = view.clone();
        mic_header_actions = mic_header_actions.child(
            ui::secondary_btn("btn-stop-mic", p, "Desactivar micrófono")
                .border_color(theme::hexa(p.error, 0.55))
                .text_color(theme::hex(p.error))
                .on_click(move |_, _, cx| {
                    e_stop_mic.update(cx, |this, cx| {
                        this.stop_phone_mic_now(cx);
                    });
                }),
        );
    }
    let mut mic_card = ui::section_card(p)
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
                        .child("Micrófono del teléfono → PC"),
                )
                .child(mic_header_actions),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("Prioriza automáticamente «Synapse», luego VB-Cable o Voicemod y lo establece como micrófono predeterminado de Windows mientras está activo."),
        );
    if !s.audio_outputs.is_empty() {
        let mut out_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
        for out in &s.audio_outputs {
            let selected = opts
                .mic_output_device
                .as_deref()
                .is_some_and(|name| name == out.name);
            let e = view.clone();
            let chosen_name = out.name.clone();
            let label = if out.is_virtual_cable {
                format!("{} ★", out.name)
            } else {
                out.name.clone()
            };
            out_row = out_row.child(
                ui::pill_chip(format!("mic-out-{}", out.id), p, selected, label).on_click(
                    move |_, _, cx| {
                        let name = chosen_name.clone();
                        e.update(cx, |this, cx| {
                            this.update_host_stream_options(|o| o.mic_output_device = Some(name), cx);
                        });
                    },
                ),
            );
        }
        mic_card = mic_card.child(out_row);
    }

    let mut speaker_card = ui::section_card(p)
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(theme::hex(p.foreground))
                .child("Parlante del teléfono (Audio PC → Teléfono)"),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("Por defecto captura el audio real de tu PC por WASAPI Loopback en estéreo 48 kHz sin necesidad de Mezcla estéreo ni apps extra."),
        );
    let wasapi_selected = opts.speaker_input_device.is_none();
    let e_wasapi = view.clone();
    let mut in_row = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .flex_wrap()
        .child(
            ui::pill_chip("spk-in-wasapi", p, wasapi_selected, "Audio del sistema (WASAPI) ★")
                .on_click(move |_, _, cx| {
                    e_wasapi.update(cx, |this, cx| {
                        this.update_host_stream_options(|o| o.speaker_input_device = None, cx);
                    });
                }),
        );
    for inp in &s.audio_inputs {
        let selected = opts
            .speaker_input_device
            .as_deref()
            .is_some_and(|name| name == inp.name);
        let e = view.clone();
        let chosen_name = inp.name.clone();
        let label = if inp.is_loopback_source {
            format!("{} ★", inp.name)
        } else {
            inp.name.clone()
        };
        in_row = in_row.child(
            ui::pill_chip(format!("spk-in-{}", inp.id), p, selected, label).on_click(
                move |_, _, cx| {
                    let name = chosen_name.clone();
                    e.update(cx, |this, cx| {
                        this.update_host_stream_options(
                            |o| o.speaker_input_device = Some(name),
                            cx,
                        );
                    });
                },
            ),
        );
    }
    speaker_card = speaker_card.child(in_row);

    // ── Tarjeta de Cámara web del teléfono → PC (SYNV) ──
    let live_cam = &s.webcam_state;
    let cam_badge_label = if live_cam.active {
        format!(
            "En vivo · {}×{} · {} fps",
            live_cam.width, live_cam.height, live_cam.fps
        )
    } else if has_vcam_driver {
        "Listo".to_string()
    } else {
        "En espera".to_string()
    };
    let cam_badge_color = if live_cam.active || has_vcam_driver {
        p.success
    } else {
        p.muted
    };
    let mut cam_header_actions = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_wrap()
        .child(ui::badge_chip(
            cam_badge_label,
            cam_badge_color,
            cam_badge_color,
            Some(cam_badge_color),
        ));
    if live_cam.active {
        let e_switch_cam = view.clone();
        let e_stop_cam = view.clone();
        cam_header_actions = cam_header_actions
            .child(
                ui::secondary_btn(
                    "btn-switch-webcam",
                    p,
                    if live_cam.facing_front {
                        "Cambiar a trasera"
                    } else {
                        "Cambiar a frontal"
                    },
                )
                .on_click(move |_, _, cx| {
                    e_switch_cam.update(cx, |this, cx| {
                        this.switch_phone_webcam_facing(cx);
                    });
                }),
            )
            .child(
                ui::secondary_btn("btn-stop-webcam", p, "Detener cámara")
                    .border_color(theme::hexa(p.error, 0.55))
                    .text_color(theme::hex(p.error))
                    .on_click(move |_, _, cx| {
                        e_stop_cam.update(cx, |this, cx| {
                            this.stop_phone_webcam_now(cx);
                        });
                    }),
            );
    }
    let mut webcam_card = ui::section_card(p)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            Icon::new(if live_cam.active {
                                IconName::Webcam
                            } else {
                                IconName::WebcamOff
                            })
                            .size(px(15.0))
                            .text_color(theme::hex(p.accent_foreground)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::hex(p.foreground))
                                .child("Cámara web del teléfono → PC"),
                        ),
                )
                .child(cam_header_actions),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("Abre «Cámara web» en el inicio de Synapse Android (720p/1080p a 30 fps, cámara trasera o frontal) para transmitir en vivo hacia el PC."),
        );

    if live_cam.active {
        let side = if live_cam.facing_front {
            "Frontal"
        } else {
            "Trasera"
        };
        let sink_note = if live_cam.virtual_camera_streaming {
            format!("Cámara {side} enviando fotogramas a «Synapse Camera» (DirectShow).")
        } else {
            format!("Cámara {side} en vista previa local. Instala «Cámara virtual Synapse» arriba para usarla en Zoom, Teams o OBS.")
        };
        webcam_card = webcam_card.child(ui::status_banner(
            p,
            if live_cam.virtual_camera_streaming {
                StatusTone::Success
            } else {
                StatusTone::Info
            },
            sink_note,
        ));
        if let Some((_, ri)) = &s.webcam_preview {
            webcam_card = webcam_card.child(
                div()
                    .w_full()
                    .h(px(240.0))
                    .rounded(px(12.0))
                    .overflow_hidden()
                    .bg(theme::hex(0x0B0C0E))
                    .child(img(ri.clone()).size_full().object_fit(ObjectFit::Contain)),
            );
        }
    }

    let mut container = div().w_full().flex().flex_col().gap(px(14.0));
    if let Some(msg) = &s.busy_message {
        container = container.child(ui::status_banner(p, StatusTone::Info, msg.clone()));
    } else if let Some((msg, tone)) = &s.feedback {
        container = container.child(ui::status_banner(p, *tone, msg.clone()));
    }
    if wide_layout {
        let mut left_col = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(status_card)
            .child(displays_card)
            .child(opts_card);
        if let Some(mirror_card) = mirror_options_card {
            left_col = left_col.child(mirror_card);
        }
        let right_col = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(drivers_card)
            .child(webcam_card)
            .child(mic_card)
            .child(speaker_card);
        container.child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(16.0))
                .child(left_col)
                .child(right_col),
        )
    } else {
        container = container
            .child(status_card)
            .child(drivers_card)
            .child(webcam_card)
            .child(displays_card)
            .child(opts_card)
            .child(mic_card)
            .child(speaker_card);
        if let Some(mirror_card) = mirror_options_card {
            container = container.child(mirror_card);
        }
        container
    }
}

fn driver_status_row(
    p: Palette,
    btn_id: &'static str,
    title: &'static str,
    subtitle: String,
    installed: bool,
    busy: bool,
    on_install: impl Fn(&mut gpui_kit::App) + 'static,
) -> gpui_kit::Div {
    let (badge_label, badge_color) = if installed {
        ("Instalado", p.success)
    } else {
        ("No instalado", p.warning)
    };
    let mut row = div()
        .p(px(10.0))
        .rounded(px(10.0))
        .bg(theme::hex(p.background))
        .border_1()
        .border_color(theme::hex(p.border_subtle))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .flex_wrap()
        .child(
            div()
                .flex_1()
                .min_w(px(200.0))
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
                                .child(title),
                        )
                        .child(ui::badge_chip(
                            badge_label,
                            badge_color,
                            badge_color,
                            Some(badge_color),
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child(subtitle),
                ),
        );

    if !installed {
        if busy {
            row = row.child(disabled_pill(p, "Instalar"));
        } else {
            row = row.child(
                ui::secondary_btn(btn_id, p, "Instalar").on_click(move |_, _, cx| {
                    on_install(cx);
                }),
            );
        }
    }
    row
}

fn option_pills_row(p: Palette, label: &'static str, row: gpui_kit::Div) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .flex_wrap()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::hex(p.foreground))
                .child(label),
        )
        .child(row)
}

fn switch_row(
    p: Palette,
    id: &'static str,
    title: &'static str,
    desc: &'static str,
    checked: bool,
    on_toggle: impl Fn(bool, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Div {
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
                .gap(px(1.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::hex(p.foreground))
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child(desc),
                ),
        )
        .child(
            Switch::new(id)
                .checked(checked)
                .accessibility_label(title)
                .on_click(move |&next, _, cx| {
                    on_toggle(next, cx);
                }),
        )
}

fn disabled_pill(p: Palette, label: &'static str) -> gpui_kit::Div {
    div()
        .px(px(14.0))
        .py(px(8.0))
        .rounded(px(9.0))
        .bg(theme::hex(p.disabled_surface))
        .text_color(theme::hex(p.disabled_foreground))
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}
