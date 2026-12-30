//! Vista de Inicio de Synapse PC: columna lateral de dispositivos + espacio de trabajo
//! con barra superior de acciones rápidas, sección Imágenes a la izquierda (estilo Smart Connect)
//! y Portapapeles (30%) + Cámara web (70%) a la derecha.

use crate::features::screen::{AdbDevice, AdbDeviceState, TransportKind};
use crate::ui::app::{AppPage, SynapseApp};
use crate::ui::modals::settings::SettingsTab;
use crate::ui::theme::{self, Palette};
use crate::ui::{self, StatusTone};
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Context, FontWeight, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    StatefulInteractiveElement, Styled, StyledImage, div, img, px, relative,
};

struct HomeDeviceItem {
    id: String,
    name: String,
    subtitle: String,
    is_mobile: bool,
    online: bool,
}

fn adb_dedup_key(dev: &AdbDevice) -> String {
    if let Some(model) = dev.model.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
        let device_code = dev.device.as_deref().unwrap_or("").trim();
        return format!(
            "{}|{}",
            model.to_ascii_lowercase(),
            device_code.to_ascii_lowercase()
        );
    }
    dev.serial.to_ascii_lowercase()
}

fn adb_priority(dev: &AdbDevice) -> (u8, u8, u8) {
    let ready_rank = if dev.is_ready() { 2 } else { 1 };
    let transport_rank = match dev.transport {
        TransportKind::Usb => 2,
        TransportKind::Wifi => 1,
    };
    let serial_rank = if dev.serial.contains("._adb-tls-connect._tcp") {
        0
    } else {
        1
    };
    (ready_rank, transport_rank, serial_rank)
}

fn deduplicate_adb_devices(devices: &[AdbDevice]) -> Vec<&AdbDevice> {
    let mut best: Vec<(String, &AdbDevice)> = Vec::new();
    for dev in devices {
        if matches!(dev.state, AdbDeviceState::Offline) {
            continue;
        }
        let key = adb_dedup_key(dev);
        if let Some(existing) = best.iter_mut().find(|(k, _)| *k == key) {
            if adb_priority(dev) > adb_priority(existing.1) {
                existing.1 = dev;
            }
        } else {
            best.push((key, dev));
        }
    }
    best.into_iter().map(|(_, d)| d).collect()
}

fn clean_device_display_name(raw: &str) -> String {
    let base = raw.split('(').next().unwrap_or(raw).trim();
    let mut words: Vec<&str> = Vec::new();
    for word in base.split_whitespace() {
        if words
            .last()
            .is_some_and(|prev| prev.eq_ignore_ascii_case(word))
        {
            continue;
        }
        words.push(word);
    }
    if words.is_empty() {
        raw.trim().to_string()
    } else {
        words.join(" ")
    }
}

fn normalized_device_key(raw: &str) -> String {
    clean_device_display_name(raw).to_ascii_lowercase()
}

impl SynapseApp {
    fn collect_home_devices(&self) -> Vec<HomeDeviceItem> {
        let mut items = Vec::new();

        for dev in deduplicate_adb_devices(&self.screen.devices) {
            let transport = match dev.transport {
                TransportKind::Usb => "USB",
                TransportKind::Wifi => "Wi-Fi",
            };
            let ready = dev.is_ready();
            let subtitle = if ready {
                format!("{transport} · Conectado")
            } else {
                format!("{transport} · Sin autorizar")
            };
            items.push(HomeDeviceItem {
                id: format!("adb:{}", dev.serial),
                name: clean_device_display_name(&dev.display_name()),
                subtitle,
                is_mobile: true,
                online: ready,
            });
        }

        // Dispositivos emparejados por LAN / futuros nodos (Android, Linux, otros PCs)
        for node in self.devices.iter().filter(|d| !d.is_local) {
            let node_key = normalized_device_key(&node.name);
            let already_listed = items.iter().any(|it| {
                normalized_device_key(&it.name) == node_key || it.id.contains(&node.ip)
            });
            if already_listed {
                continue;
            }
            let os_label = if node.os.eq_ignore_ascii_case("linux") {
                "Linux · Red local"
            } else if node.device_type == "mobile" {
                "Red local"
            } else {
                "Equipo · Red local"
            };
            items.push(HomeDeviceItem {
                id: format!("lan:{}", node.id),
                name: clean_device_display_name(&node.name),
                subtitle: os_label.to_string(),
                is_mobile: node.device_type == "mobile",
                online: true,
            });
        }

        for paired_name in crate::features::peer::paired_device_names() {
            let paired_key = normalized_device_key(&paired_name);
            let already = items
                .iter()
                .any(|it| normalized_device_key(&it.name) == paired_key);
            if !already {
                items.push(HomeDeviceItem {
                    id: format!("paired:{paired_name}"),
                    name: clean_device_display_name(&paired_name),
                    subtitle: "Vinculado · Red local".to_string(),
                    is_mobile: true,
                    online: true,
                });
            }
        }

        items
    }

    pub(crate) fn render_home_page(&self, p: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let view = cx.entity().clone();
        let devices = self.collect_home_devices();
        let s = &self.screen;
        let mirror_active = !s.active_sessions.is_empty();
        let host_running = s.host_state.running;
        let mic_active = s.mic_state.active;
        let webcam_active = s.webcam_state.active;
        let clipboard_enabled = self.prefs.clipboard_sync;
        let clipboard_connected = s.clipboard_state.connected_clients > 0;
        let has_ready_adb = s.devices.iter().any(|d| d.is_ready());
        let has_virtual_display = s.displays.iter().any(|d| d.is_virtual_idd);
        let headless_low_res =
            !s.displays.is_empty() && s.displays.iter().all(|d| d.width <= 800);
        let has_any_virtual_audio = s.audio_outputs.iter().any(|o| o.is_virtual_cable);
        let has_virtual_cam = s.webcam_state.virtual_camera_backend.is_driver_installed();

        let selected_id = self
            .selected_home_device
            .as_deref()
            .filter(|id| devices.iter().any(|d| d.id == *id))
            .map(str::to_string)
            .or_else(|| devices.first().map(|d| d.id.clone()));

        let active_device = selected_id
            .as_deref()
            .and_then(|id| devices.iter().find(|d| d.id == id))
            .or_else(|| devices.first());

        let phone_img = self.screen.phone_preview.as_ref().map(|(_, ri)| ri.clone());

        // ═══════════════════════════════════════════════════════════════
        // PANEL IZQUIERDO DE INICIO: Columna estrecha de Dispositivos
        // ═══════════════════════════════════════════════════════════════
        let e_add_dev = view.clone();
        let mut devices_list = div().flex().flex_col().gap(px(10.0));

        if devices.is_empty() {
            let e_empty_link = view.clone();
            devices_list = devices_list.child(
                div()
                    .p(px(14.0))
                    .rounded(px(14.0))
                    .bg(theme::hex(p.surface))
                    .border_1()
                    .border_color(theme::hex(p.border_subtle))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::hex(p.foreground))
                            .child("Sin dispositivos"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::hex(p.muted))
                            .child("Conecta tu móvil por USB o vincúlalo en Ajustes."),
                    )
                    .child(
                        ui::primary_btn("home-left-pair-btn", p, "Vincular").on_click(
                            move |_, _, cx| {
                                e_empty_link.update(cx, |this, cx| {
                                    this.page = AppPage::Settings;
                                    this.settings.tab = SettingsTab::Connections;
                                    this.refresh_gallery_state(cx);
                                    this.refresh_screen_devices(cx);
                                    cx.notify();
                                });
                            },
                        ),
                    ),
            );
        } else {
            for (idx, item) in devices.iter().enumerate() {
                let is_selected = selected_id.as_deref() == Some(item.id.as_str());
                let dot_color = if item.online { p.success } else { p.warning };
                let thumb = if item.is_mobile {
                    let screen_inner = if let Some(ri) = &phone_img {
                        div()
                            .size_full()
                            .rounded(px(7.0))
                            .overflow_hidden()
                            .child(img(ri.clone()).size_full().object_fit(ObjectFit::Cover))
                    } else {
                        div()
                            .size_full()
                            .rounded(px(7.0))
                            .bg(theme::hexa(p.accent, 0.16))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(IconName::Smartphone)
                                    .size(px(16.0))
                                    .text_color(theme::hex(p.accent_foreground)),
                            )
                    };
                    div()
                        .w(px(36.0))
                        .h(px(66.0))
                        .flex_shrink_0()
                        .p(px(2.0))
                        .rounded(px(9.0))
                        .bg(theme::hex(0x111317))
                        .border_1()
                        .border_color(theme::hex(p.control_border))
                        .child(screen_inner)
                } else {
                    div()
                        .w(px(44.0))
                        .h(px(36.0))
                        .flex_shrink_0()
                        .rounded(px(9.0))
                        .bg(theme::hexa(p.accent, 0.16))
                        .border_1()
                        .border_color(theme::hex(p.control_border))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(IconName::Laptop)
                                .size(px(18.0))
                                .text_color(theme::hex(p.accent_foreground)),
                        )
                };

                let e_sel = view.clone();
                let item_id = item.id.clone();
                devices_list = devices_list.child(
                    div()
                        .id(format!("home-device-card-{idx}"))
                        .w_full()
                        .p(px(12.0))
                        .rounded(px(14.0))
                        .cursor_pointer()
                        .bg(theme::hex(if is_selected { p.selection } else { p.surface }))
                        .border_1()
                        .border_color(theme::hex(if is_selected {
                            p.accent_foreground
                        } else {
                            p.border_subtle
                        }))
                        .hover(move |st| {
                            st.bg(theme::hex(if is_selected {
                                p.selection
                            } else {
                                p.surface_hover
                            }))
                            .border_color(theme::hex(if is_selected {
                                p.accent_foreground
                            } else {
                                p.control_border
                            }))
                        })
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(thumb)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::hex(p.foreground))
                                        .truncate()
                                        .child(item.name.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(
                                            div()
                                                .size(px(7.0))
                                                .flex_shrink_0()
                                                .rounded_full()
                                                .bg(theme::hex(dot_color)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme::hex(p.muted))
                                                .truncate()
                                                .child(item.subtitle.clone()),
                                        ),
                                ),
                        )
                        .on_click(move |_, _, cx| {
                            let chosen = item_id.clone();
                            e_sel.update(cx, |this, cx| {
                                this.selected_home_device = Some(chosen);
                                this.refresh_home_photos(cx);
                                cx.notify();
                            });
                        }),
                );
            }
        }

        let any_service_running = mirror_active || host_running || mic_active || webcam_active;
        let e_toggle_svc = view.clone();
        let e_manage_conn = view.clone();

        let devices_rail = div()
            .w(px(236.0))
            .flex_shrink_0()
            .h_full()
            .border_r_1()
            .border_color(theme::hex(p.border_subtle))
            .bg(theme::hex(p.background))
            .px(px(14.0))
            .py(px(18.0))
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(14.0))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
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
                                    .child("Dispositivos"),
                            )
                            .child(
                                div()
                                    .id("home-add-device-btn")
                                    .size(px(28.0))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .bg(theme::hex(p.surface))
                                    .border_1()
                                    .border_color(theme::hex(p.border_subtle))
                                    .hover(move |st| {
                                        st.bg(theme::hex(p.surface_hover))
                                            .border_color(theme::hex(p.control_border))
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Icon::new(IconName::Plus)
                                            .size(px(14.0))
                                            .text_color(theme::hex(p.foreground)),
                                    )
                                    .on_click(move |_, _, cx| {
                                        e_add_dev.update(cx, |this, cx| {
                                            this.page = AppPage::Settings;
                                            this.settings.tab = SettingsTab::Connections;
                                            this.refresh_gallery_state(cx);
                                            this.refresh_screen_devices(cx);
                                            cx.notify();
                                        });
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("home-devices-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .child(devices_list),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .pt(px(10.0))
                    .border_t_1()
                    .border_color(theme::hex(p.border_subtle))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(if any_service_running {
                        ui::secondary_btn("home-disconnect-all-btn", p, "Desconectar servicios")
                            .w_full()
                            .justify_center()
                            .on_click(move |_, _, cx| {
                                e_toggle_svc.update(cx, |this, cx| {
                                    this.disconnect_all_home_sessions(cx);
                                });
                            })
                            .into_any_element()
                    } else {
                        ui::primary_btn("home-connect-all-btn", p, "Activar receptor")
                            .w_full()
                            .justify_center()
                            .on_click(move |_, _, cx| {
                                e_toggle_svc.update(cx, |this, cx| {
                                    this.refresh_screen_devices(cx);
                                    if !this.screen.host_state.running {
                                        this.start_host_monitor(cx);
                                    }
                                });
                            })
                            .into_any_element()
                    })
                    .child(
                        div()
                            .id("home-manage-devices-link")
                            .w_full()
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .cursor_pointer()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::hex(p.muted))
                            .hover(move |st| {
                                st.bg(theme::hex(p.surface_hover))
                                    .text_color(theme::hex(p.foreground))
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child("Gestionar conexiones")
                            .on_click(move |_, _, cx| {
                                e_manage_conn.update(cx, |this, cx| {
                                    this.page = AppPage::Settings;
                                    this.settings.tab = SettingsTab::Connections;
                                    this.refresh_gallery_state(cx);
                                    this.refresh_screen_devices(cx);
                                    cx.notify();
                                });
                            }),
                    ),
            );

        // ═══════════════════════════════════════════════════════════════
        // PANEL DERECHO A ANCHO COMPLETO: Acciones arriba + Bento 2 cols
        // ═══════════════════════════════════════════════════════════════
        let mirror_sub = if mirror_active {
            "Activo · Detener".to_string()
        } else if has_ready_adb {
            "Ver pantalla móvil".to_string()
        } else {
            "Auto-detectar".to_string()
        };

        let monitor_sub = if !has_virtual_display && headless_low_res {
            "Instalar monitor virtual".to_string()
        } else if host_running && s.host_state.clients_connected > 0 {
            format!("En vivo ({})", s.host_state.clients_connected)
        } else if host_running {
            "En espera".to_string()
        } else {
            "Detenido".to_string()
        };

        let webcam_sub = if webcam_active {
            if s.webcam_state.fps > 0 {
                format!(
                    "{}×{} · {} fps",
                    s.webcam_state.width, s.webcam_state.height, s.webcam_state.fps
                )
            } else {
                "En vivo · Detener".to_string()
            }
        } else if has_virtual_cam {
            "Driver listo".to_string()
        } else {
            "Vista previa lista".to_string()
        };

        let mic_sub = if mic_active {
            "En vivo · Detener".to_string()
        } else if !has_any_virtual_audio {
            "Instalar driver".to_string()
        } else {
            "Listo en móvil".to_string()
        };

        let audio_sub = match &self.prefs.host_stream.speaker_input_device {
            Some(dev) => dev.clone(),
            None => "WASAPI listo".to_string(),
        };

        let clipboard_sub = if !clipboard_enabled {
            "Pausado".to_string()
        } else if clipboard_connected {
            "Sincronizado".to_string()
        } else {
            "En espera".to_string()
        };

        let e_mirror = view.clone();
        let e_monitor = view.clone();
        let e_webcam = view.clone();
        let e_mic = view.clone();
        let e_audio = view.clone();
        let e_clipboard = view.clone();

        // Barra superior compacta de acciones rápidas (estilo Smart Connect, aprovechando ancho completo)
        let action_bar = div()
            .w_full()
            .pb(px(16.0))
            .border_b_1()
            .border_color(theme::hex(p.border_subtle))
            .flex()
            .flex_wrap()
            .gap(px(10.0))
            .child(
                home_action_pill(
                    "home-tile-mirror",
                    p,
                    IconName::Smartphone,
                    "Clonar teléfono",
                    mirror_sub,
                    mirror_active,
                )
                .on_click(move |_, _, cx| {
                    e_mirror.update(cx, |this, cx| {
                        this.quick_toggle_phone_mirror(cx);
                    });
                }),
            )
            .child(
                home_action_pill(
                    "home-tile-monitor",
                    p,
                    IconName::Monitor,
                    "Monitor",
                    monitor_sub,
                    host_running && s.host_state.clients_connected > 0,
                )
                .on_click(move |_, _, cx| {
                    e_monitor.update(cx, |this, cx| {
                        let needs_vdd = !this.screen.displays.iter().any(|d| d.is_virtual_idd)
                            && !this.screen.displays.is_empty()
                            && this.screen.displays.iter().all(|d| d.width <= 800);
                        if needs_vdd {
                            this.install_synapse_display_driver(cx);
                        } else if this.screen.host_state.running {
                            this.stop_host_monitor(cx);
                        } else {
                            this.start_host_monitor(cx);
                        }
                    });
                }),
            )
            .child(
                home_action_pill(
                    "home-tile-webcam",
                    p,
                    if webcam_active {
                        IconName::Webcam
                    } else {
                        IconName::WebcamOff
                    },
                    "Cámara web",
                    webcam_sub,
                    webcam_active,
                )
                .on_click(move |_, _, cx| {
                    e_webcam.update(cx, |this, cx| {
                        this.toggle_phone_webcam_from_pc(cx);
                    });
                }),
            )
            .child(
                home_action_pill(
                    "home-tile-mic",
                    p,
                    if mic_active {
                        IconName::Mic
                    } else {
                        IconName::MicOff
                    },
                    "Micrófono",
                    mic_sub,
                    mic_active,
                )
                .on_click(move |_, _, cx| {
                    e_mic.update(cx, |this, cx| {
                        this.toggle_phone_mic_from_pc(cx);
                    });
                }),
            )
            .child(
                home_action_pill(
                    "home-tile-speaker",
                    p,
                    IconName::Volume2,
                    "Audio PC",
                    audio_sub,
                    false,
                )
                .on_click(move |_, _, cx| {
                    e_audio.update(cx, |this, cx| {
                        this.toggle_phone_speaker_from_pc(cx);
                    });
                }),
            )
            .child(
                home_action_pill(
                    "home-tile-clipboard",
                    p,
                    IconName::Clipboard,
                    "Portapapeles",
                    clipboard_sub,
                    clipboard_enabled && clipboard_connected,
                )
                .on_click(move |_, _, cx| {
                    e_clipboard.update(cx, |this, cx| {
                        let next = !this.prefs.clipboard_sync;
                        this.toggle_clipboard_sync(next, cx);
                    });
                }),
            );

        // ── Columna Izquierda: Imágenes recientes del teléfono (estilo Smart Connect) ──
        let e_refresh_photos = view.clone();
        let e_open_photos_dir = view.clone();
        let e_photos_settings = view.clone();
        let e_photos_retry = view.clone();

        let source_badge = s.home_photos_source.map(|src| {
            status_pill(src.label(), p.accent_foreground)
        });

        let mut images_header_actions = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .when_some(source_badge, |el, badge| el.child(badge));

        if !s.home_photos.is_empty() {
            images_header_actions = images_header_actions.child(
                div()
                    .id("home-photos-open-folder")
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::hex(p.muted))
                    .hover(move |st| {
                        st.bg(theme::hex(p.surface_hover))
                            .text_color(theme::hex(p.foreground))
                    })
                    .child("Carpeta")
                    .on_click(move |_, _, cx| {
                        e_open_photos_dir.update(cx, |this, cx| {
                            this.open_home_photos_folder(cx);
                        });
                    }),
            );
        }

        images_header_actions = images_header_actions.child(
            div()
                .id("home-photos-refresh-btn")
                .size(px(28.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .bg(theme::hex(p.background))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .hover(move |st| {
                    st.bg(theme::hex(p.surface_hover))
                        .border_color(theme::hex(p.control_border))
                })
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::new(IconName::RefreshCw)
                        .size(px(13.0))
                        .text_color(theme::hex(if s.home_photos_loading {
                            p.accent_foreground
                        } else {
                            p.muted
                        })),
                )
                .on_click(move |_, _, cx| {
                    e_refresh_photos.update(cx, |this, cx| {
                        this.refresh_home_photos(cx);
                    });
                }),
        );

        let images_body = if s.home_photos_loading && s.home_photos.is_empty() {
            let mut skeleton = div().grid().grid_cols(3).gap(px(8.0));
            for _ in 0..6 {
                skeleton = skeleton.child(
                    div()
                        .w_full()
                        .h(px(118.0))
                        .rounded(px(10.0))
                        .bg(theme::hex(p.background))
                        .border_1()
                        .border_color(theme::hex(p.border_subtle)),
                );
            }
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(skeleton)
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child("Cargando imágenes recientes del teléfono…"),
                )
                .into_any_element()
        } else if !s.home_photos.is_empty() {
            let mut mosaic = div().grid().grid_cols(3).gap(px(8.0));
            for (idx, photo) in s.home_photos.iter().enumerate() {
                let e_open_photo = view.clone();
                let photo_clone = photo.clone();
                let thumb_img = photo.thumbnail.clone();
                let caption = photo.name.clone();
                mosaic = mosaic.child(
                    div()
                        .id(format!("home-photo-tile-{idx}"))
                        .w_full()
                        .h(px(122.0))
                        .rounded(px(10.0))
                        .overflow_hidden()
                        .relative()
                        .cursor_pointer()
                        .bg(theme::hex(p.background))
                        .border_1()
                        .border_color(theme::hex(p.border_subtle))
                        .hover(move |st| st.border_color(theme::hex(p.accent_foreground)))
                        .child(img(thumb_img).size_full().object_fit(ObjectFit::Cover))
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .px(px(6.0))
                                .py(px(4.0))
                                .bg(theme::hexa(0x0B0C0E, 0.62))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme::hex(0xF4F4F5))
                                        .truncate()
                                        .child(caption),
                                ),
                        )
                        .on_click(move |_, _, cx| {
                            let target = photo_clone.clone();
                            e_open_photo.update(cx, |this, cx| {
                                this.open_home_photo(target, cx);
                            });
                        }),
                );
            }
            let count = s.home_photos.len();
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(mosaic)
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child(format!(
                            "{count} imágenes recientes · Haz clic en cualquiera para guardarla y abrirla"
                        )),
                )
                .into_any_element()
        } else {
            let empty_msg = s.home_photos_note.clone().unwrap_or_else(|| {
                "Conecta tu teléfono por USB/Wi-Fi o vincula Super Galería en Ajustes para ver tus fotos recientes aquí.".to_string()
            });
            div()
                .p(px(18.0))
                .rounded(px(12.0))
                .bg(theme::hex(p.background))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .size(px(42.0))
                        .rounded(px(12.0))
                        .bg(theme::hexa(p.accent, 0.14))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(IconName::Image)
                                .size(px(20.0))
                                .text_color(theme::hex(p.accent_foreground)),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Sin imágenes disponibles"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child(empty_msg),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            ui::secondary_btn("home-photos-empty-retry", p, "Actualizar").on_click(
                                move |_, _, cx| {
                                    e_photos_retry.update(cx, |this, cx| {
                                        this.refresh_screen_devices(cx);
                                        this.refresh_home_photos(cx);
                                    });
                                },
                            ),
                        )
                        .child(
                            ui::secondary_btn("home-photos-empty-settings", p, "Conexiones")
                                .on_click(move |_, _, cx| {
                                    e_photos_settings.update(cx, |this, cx| {
                                        this.page = AppPage::Settings;
                                        this.settings.tab = SettingsTab::Connections;
                                        this.refresh_gallery_state(cx);
                                        this.refresh_screen_devices(cx);
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .into_any_element()
        };

        let images_bento_card = ui::section_card(p)
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                Icon::new(IconName::Image)
                                    .size(px(15.0))
                                    .text_color(theme::hex(p.accent_foreground)),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::hex(p.foreground))
                                    .child("Imágenes"),
                            ),
                    )
                    .child(images_header_actions),
            )
            .child(
                div()
                    .id("home-images-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scrollbar()
                    .child(images_body),
            );

        // ── Columna Derecha (30% superior): Portapapeles universal ──
        let e_clip_card_toggle = view.clone();
        let clip_badge = if !clipboard_enabled {
            ("Pausado", p.muted)
        } else if clipboard_connected {
            ("Sincronizado", p.success)
        } else {
            ("En espera", p.info)
        };
        let clip_detail = s
            .clipboard_state
            .last_activity
            .clone()
            .unwrap_or_else(|| {
                if clipboard_enabled {
                    "Copia texto o imágenes en el PC o el teléfono y pasarán automáticamente."
                        .to_string()
                } else {
                    "Sincronización desactivada. Actívala para compartir copias al instante."
                        .to_string()
                }
            });

        let clipboard_bento_card = ui::section_card(p)
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                Icon::new(IconName::Clipboard)
                                    .size(px(15.0))
                                    .text_color(theme::hex(p.accent_foreground)),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::hex(p.foreground))
                                    .child("Portapapeles universal"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(status_pill(clip_badge.0, clip_badge.1))
                            .child(
                                ui::secondary_btn(
                                    "home-bento-clip-toggle",
                                    p,
                                    if clipboard_enabled { "Pausar" } else { "Activar" },
                                )
                                .on_click(move |_, _, cx| {
                                    e_clip_card_toggle.update(cx, |this, cx| {
                                        let next = !this.prefs.clipboard_sync;
                                        this.toggle_clipboard_sync(next, cx);
                                    });
                                }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(12.0))
                    .bg(theme::hex(p.background))
                    .border_1()
                    .border_color(theme::hex(p.border_subtle))
                    .overflow_hidden()
                    .text_xs()
                    .text_color(theme::hex(p.muted))
                    .child(clip_detail),
            );

        // ── Columna Derecha (70% restante): Cámara web en vivo / controles Trasera y Frontal ──
        let e_cam_back = view.clone();
        let e_cam_front = view.clone();
        let e_stop_cam = view.clone();
        let e_idle_back = view.clone();
        let e_idle_front = view.clone();

        let cam_meta = if webcam_active {
            let side = if s.webcam_state.facing_front {
                "Frontal"
            } else {
                "Trasera"
            };
            format!(
                "{side} · {}×{} · {} fps · {}",
                s.webcam_state.width,
                s.webcam_state.height,
                s.webcam_state.fps,
                if s.webcam_state.virtual_camera_streaming {
                    "Cámara virtual activa"
                } else {
                    "Vista previa local"
                }
            )
        } else if has_virtual_cam {
            "Driver virtual listo · Elige trasera o frontal".to_string()
        } else {
            "Vista previa lista · Elige trasera o frontal".to_string()
        };

        let mut cam_controls = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_wrap()
            .child(
                ui::pill_chip(
                    "home-cam-back-chip",
                    p,
                    webcam_active && !s.webcam_state.facing_front,
                    "Trasera",
                )
                .on_click(move |_, _, cx| {
                    e_cam_back.update(cx, |this, cx| {
                        this.start_phone_webcam_facing(false, cx);
                    });
                }),
            )
            .child(
                ui::pill_chip(
                    "home-cam-front-chip",
                    p,
                    webcam_active && s.webcam_state.facing_front,
                    "Frontal",
                )
                .on_click(move |_, _, cx| {
                    e_cam_front.update(cx, |this, cx| {
                        this.start_phone_webcam_facing(true, cx);
                    });
                }),
            );

        if webcam_active {
            cam_controls = cam_controls.child(
                ui::secondary_btn("home-stop-webcam-btn", p, "Detener").on_click(
                    move |_, _, cx| {
                        e_stop_cam.update(cx, |this, cx| {
                            this.stop_phone_webcam_now(cx);
                        });
                    },
                ),
            );
        }

        let cam_canvas = if webcam_active {
            if let Some((_, ri)) = &s.webcam_preview {
                div()
                    .flex_1()
                    .min_h(px(180.0))
                    .w_full()
                    .rounded(px(12.0))
                    .overflow_hidden()
                    .bg(theme::hex(0x0B0C0E))
                    .child(img(ri.clone()).size_full().object_fit(ObjectFit::Contain))
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_h(px(180.0))
                    .w_full()
                    .rounded(px(12.0))
                    .bg(theme::hex(0x0B0C0E))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::hex(p.muted))
                            .child("Recibiendo primeros fotogramas de la cámara…"),
                    )
                    .into_any_element()
            }
        } else {
            div()
                .flex_1()
                .min_h(px(180.0))
                .w_full()
                .p(px(18.0))
                .rounded(px(12.0))
                .bg(theme::hex(p.background))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(
                    div()
                        .size(px(44.0))
                        .rounded(px(12.0))
                        .bg(theme::hexa(p.accent, 0.14))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(IconName::Webcam)
                                .size(px(22.0))
                                .text_color(theme::hex(p.accent_foreground)),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Cámara web del teléfono"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child("Inicia la cámara trasera o frontal desde aquí y cambia de lente en un clic."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_wrap()
                        .child(
                            ui::primary_btn("home-cam-start-back", p, "Iniciar trasera").on_click(
                                move |_, _, cx| {
                                    e_idle_back.update(cx, |this, cx| {
                                        this.start_phone_webcam_facing(false, cx);
                                    });
                                },
                            ),
                        )
                        .child(
                            ui::secondary_btn("home-cam-start-front", p, "Iniciar frontal")
                                .on_click(move |_, _, cx| {
                                    e_idle_front.update(cx, |this, cx| {
                                        this.start_phone_webcam_facing(true, cx);
                                    });
                                }),
                        ),
                )
                .into_any_element()
        };

        let webcam_bento_card = ui::section_card(p)
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex_none()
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
                                Icon::new(if webcam_active {
                                    IconName::Webcam
                                } else {
                                    IconName::WebcamOff
                                })
                                .size(px(15.0))
                                .text_color(theme::hex(p.accent_foreground)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.0))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme::hex(p.foreground))
                                            .child("Cámara web"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme::hex(p.muted))
                                            .child(cam_meta),
                                    ),
                            ),
                    )
                    .child(cam_controls),
            )
            .child(cam_canvas);

        let bento_grid = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_row()
            .gap(px(16.0))
            .child(div().flex_1().min_w_0().h_full().child(images_bento_card))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .w_full()
                            .h(relative(0.30))
                            .min_h(px(124.0))
                            .child(clipboard_bento_card),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(webcam_bento_card),
                    ),
            );

        let device_header_title = active_device
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "Synapse PC".to_string());
        let device_header_sub = active_device
            .map(|d| d.subtitle.clone())
            .unwrap_or_else(|| "Conecta o vincula un dispositivo para comenzar".to_string());

        let mut workspace_col = div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::hex(p.foreground))
                                    .child(device_header_title),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::hex(p.muted))
                                    .child(device_header_sub),
                            ),
                    ),
            )
            .child(div().flex_none().w_full().child(action_bar))
            .child(bento_grid);

        if let Some(msg) = &s.busy_message {
            workspace_col = workspace_col.child(
                div()
                    .flex_none()
                    .child(ui::status_banner(p, StatusTone::Info, msg.clone())),
            );
        } else if let Some((msg, tone)) = &s.feedback {
            workspace_col = workspace_col.child(
                div()
                    .flex_none()
                    .child(ui::status_banner(p, *tone, msg.clone())),
            );
        }

        let right_workspace = div()
            .id("synapse-home-workspace")
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(22.0))
            .py(px(18.0))
            .child(workspace_col);

        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_row()
            .child(devices_rail)
            .child(right_workspace)
    }
}

fn home_action_pill(
    id: &'static str,
    p: Palette,
    icon: IconName,
    title: &'static str,
    subtitle: String,
    active: bool,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .min_w(px(148.0))
        .flex_1()
        .px(px(12.0))
        .py(px(10.0))
        .rounded(px(13.0))
        .cursor_pointer()
        .bg(theme::hex(if active { p.selection } else { p.surface }))
        .border_1()
        .border_color(theme::hex(if active {
            p.accent_foreground
        } else {
            p.border_subtle
        }))
        .hover(move |s| {
            s.bg(theme::hex(if active {
                p.selection
            } else {
                p.surface_hover
            }))
            .border_color(theme::hex(if active {
                p.accent_foreground
            } else {
                p.control_border
            }))
        })
        .active(move |s| s.bg(theme::hex(p.surface_pressed)))
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .size(px(34.0))
                .flex_shrink_0()
                .rounded(px(10.0))
                .bg(theme::hexa(
                    if active { p.accent } else { p.muted },
                    if active { 0.22 } else { 0.12 },
                ))
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(icon).size(px(17.0)).text_color(theme::hex(
                    if active {
                        p.accent_foreground
                    } else {
                        p.foreground
                    },
                ))),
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
                        .truncate()
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(if active {
                            p.accent_foreground
                        } else {
                            p.muted
                        }))
                        .truncate()
                        .child(subtitle),
                ),
        )
}

fn status_pill(label: &'static str, color: u32) -> gpui_kit::Div {
    div()
        .px(px(10.0))
        .py(px(5.0))
        .rounded_full()
        .bg(theme::hexa(color, 0.16))
        .border_1()
        .border_color(theme::hexa(color, 0.35))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::hex(color))
        .flex()
        .items_center()
        .justify_center()
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(
        serial: &str,
        transport: TransportKind,
        state: AdbDeviceState,
        model: Option<&str>,
    ) -> AdbDevice {
        AdbDevice {
            serial: serial.into(),
            state,
            transport,
            model: model.map(str::to_string),
            product: None,
            device: model.map(|_| "scout".to_string()),
            transport_id: None,
        }
    }

    #[test]
    fn deduplicates_wifi_mdns_and_filters_offline_emulators() {
        let list = vec![
            mk(
                "adb-ZY22MNRV4G-nV7DK3._adb-tls-connect._tcp",
                TransportKind::Wifi,
                AdbDeviceState::Device,
                Some("motorola_edge_60_fusion"),
            ),
            mk(
                "192.168.1.103:37191",
                TransportKind::Wifi,
                AdbDeviceState::Device,
                Some("motorola_edge_60_fusion"),
            ),
            mk("emulator-5562", TransportKind::Usb, AdbDeviceState::Offline, None),
        ];
        let deduped = deduplicate_adb_devices(&list);
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].serial, "192.168.1.103:37191");
    }

    #[test]
    fn normalizes_supergallery_and_repeated_brand_device_names() {
        assert_eq!(
            clean_device_display_name("Motorola motorola edge 60 fusion (supergallery)"),
            "Motorola edge 60 fusion"
        );
        assert_eq!(
            normalized_device_key("Motorola motorola edge 60 fusion (supergallery)"),
            normalized_device_key("motorola motorola edge 60 fusion")
        );
    }
}
