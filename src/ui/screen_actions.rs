//! Controladores asíncronos de pantalla (ADB USB/Wi-Fi y `scrcpy`).

use super::app::SynapseApp;
use crate::features::screen::host::HostStreamOptions;
use crate::features::screen::{self, AdbDevice, MirrorOptions, TransportKind};
use crate::ui::StatusTone;
use gpui_kit::{Context, Window};

impl SynapseApp {
    pub fn close_screen_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.screen.open = false;
        self.drop_backdrop_if_all_closed(window, cx);
        cx.notify();
    }

    pub fn refresh_screen_devices(&mut self, cx: &mut Context<Self>) {
        self.screen.refreshing = true;
        self.screen.active_sessions = screen::active_sessions();
        cx.notify();

        let existing_preview_serial = self
            .screen
            .phone_preview
            .as_ref()
            .map(|(ser, _)| ser.clone());
        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || {
                    let toolchain = screen::detect_toolchain();
                    let devices_res = match &toolchain.adb_path {
                        Some(adb) => screen::adb::list_devices(adb),
                        None => Ok(Vec::new()),
                    };
                    let preview = if let (Some(adb), Ok(devs)) = (&toolchain.adb_path, &devices_res)
                    {
                        let best = devs
                            .iter()
                            .find(|d| d.is_ready() && d.transport == TransportKind::Usb)
                            .or_else(|| {
                                devs.iter().find(|d| {
                                    d.is_ready() && !d.serial.contains("._adb-tls-connect._tcp")
                                })
                            })
                            .or_else(|| devs.iter().find(|d| d.is_ready()));
                        if let Some(target) = best {
                            if existing_preview_serial.as_deref() != Some(target.serial.as_str()) {
                                capture_adb_phone_preview(adb, &target.serial)
                                    .map(|img| (target.serial.clone(), img))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let displays = screen::host::enumerate_displays();
                    let host_state = screen::host::host_stream_state();
                    let audio_outputs = screen::mic::enumerate_output_devices();
                    let audio_inputs = screen::mic::enumerate_input_devices();
                    let mic_state = screen::mic::mic_stream_state();
                    let webcam_state = screen::webcam::webcam_stream_state();
                    let clipboard_state = screen::clipboard::clipboard_sync_state();
                    (
                        toolchain,
                        devices_res,
                        displays,
                        host_state,
                        audio_outputs,
                        audio_inputs,
                        mic_state,
                        webcam_state,
                        clipboard_state,
                        preview,
                    )
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.screen.refreshing = false;
                this.screen.active_sessions = screen::active_sessions();
                match res {
                    Ok((
                        toolchain,
                        Ok(devices),
                        displays,
                        host_state,
                        audio_outputs,
                        audio_inputs,
                        mic_state,
                        webcam_state,
                        clipboard_state,
                        preview,
                    )) => {
                        this.screen.toolchain = toolchain;
                        this.screen.devices = devices;
                        this.screen.displays = displays;
                        this.screen.host_state = host_state;
                        this.screen.audio_outputs = audio_outputs;
                        this.screen.audio_inputs = audio_inputs;
                        this.screen.mic_state = mic_state;
                        this.screen.webcam_state = webcam_state;
                        this.screen.clipboard_state = clipboard_state;
                        if let Some(p) = preview {
                            this.screen.phone_preview = Some(p);
                        }
                        let preferred_serial = this.preferred_adb_photo_serial();
                        let should_load_photos = !this.screen.home_photos_loading
                            && (!this.screen.home_photos_loaded_once
                                || (preferred_serial.is_some()
                                    && this.screen.home_photos_serial != preferred_serial));
                        if should_load_photos {
                            this.refresh_home_photos(cx);
                        }
                    }
                    Ok((
                        toolchain,
                        Err(err),
                        displays,
                        host_state,
                        audio_outputs,
                        audio_inputs,
                        mic_state,
                        webcam_state,
                        clipboard_state,
                        _,
                    )) => {
                        this.screen.toolchain = toolchain;
                        this.screen.displays = displays;
                        this.screen.host_state = host_state;
                        this.screen.audio_outputs = audio_outputs;
                        this.screen.audio_inputs = audio_inputs;
                        this.screen.mic_state = mic_state;
                        this.screen.webcam_state = webcam_state;
                        this.screen.clipboard_state = clipboard_state;
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback =
                            Some((format!("No se pudo consultar ADB: {err}"), StatusTone::Error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn start_screen_mirror(&mut self, device: AdbDevice, cx: &mut Context<Self>) {
        let Some(scrcpy_path) = self.screen.toolchain.scrcpy_path.clone() else {
            self.screen.feedback = Some((
                "scrcpy no está disponible en este equipo.".into(),
                StatusTone::Warning,
            ));
            cx.notify();
            return;
        };
        let adb_path = self.screen.toolchain.adb_path.clone();
        let options = self.prefs.mirror.clone();
        let label = device.display_name();

        self.screen.busy_message = Some(format!("Iniciando reflejo de {label}…"));
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || {
                    screen::start_mirror(&scrcpy_path, adb_path.as_deref(), &device, &options)
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.screen.busy_message = None;
                this.screen.active_sessions = screen::active_sessions();
                match res {
                    Ok(Ok(session)) => {
                        let msg = format!("Reflejo activo: {}", session.device_label);
                        this.screen.feedback = Some((msg.clone(), StatusTone::Success));
                        this.show_toast(msg, StatusTone::Success, cx);
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback = Some((
                            format!("No se pudo iniciar scrcpy: {err}"),
                            StatusTone::Error,
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn stop_screen_mirror(&mut self, serial: String, cx: &mut Context<Self>) {
        match screen::stop_mirror(&serial) {
            Ok(()) => {
                self.screen.active_sessions = screen::active_sessions();
                self.screen.feedback = Some(("Sesión de reflejo detenida.".into(), StatusTone::Info));
            }
            Err(err) => {
                self.screen.feedback = Some((err, StatusTone::Error));
            }
        }
        cx.notify();
    }

    /// Alterna en 1 clic el reflejo del teléfono (`scrcpy`) desde el Inicio:
    /// si ya hay una sesión activa la detiene; si no, selecciona automáticamente el
    /// dispositivo seleccionado o el primer USB/Wi-Fi listo (intentando reconexión Wi-Fi si falta).
    pub fn quick_toggle_phone_mirror(&mut self, cx: &mut Context<Self>) {
        if let Some(active) = self.screen.active_sessions.first().cloned() {
            self.stop_screen_mirror(active.serial, cx);
            return;
        }

        let preferred_serial = self
            .selected_home_device
            .as_deref()
            .and_then(|id| id.strip_prefix("adb:"))
            .map(str::to_string);

        let chosen = preferred_serial
            .as_deref()
            .and_then(|ser| {
                self.screen
                    .devices
                    .iter()
                    .find(|d| d.serial == ser && d.is_ready())
            })
            .or_else(|| {
                self.screen
                    .devices
                    .iter()
                    .find(|d| d.transport == TransportKind::Usb && d.is_ready())
            })
            .or_else(|| self.screen.devices.iter().find(|d| d.is_ready()))
            .cloned();

        if let Some(dev) = chosen {
            self.start_screen_mirror(dev, cx);
            return;
        }

        let last_wifi = self.prefs.last_adb_wifi_addr.trim().to_string();
        let options = self.prefs.mirror.clone();
        self.screen.busy_message = Some("Buscando teléfono para clonar…".into());
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || {
                    let toolchain = screen::detect_toolchain();
                    let Some(scrcpy) = toolchain.scrcpy_path.clone() else {
                        return Err("scrcpy no está disponible en este equipo.".to_string());
                    };
                    let Some(adb) = toolchain.adb_path.clone() else {
                        return Err("ADB no está disponible en este equipo.".to_string());
                    };
                    let mut devices = screen::adb::list_devices(&adb).unwrap_or_default();
                    let pick = |list: &[AdbDevice]| {
                        list.iter()
                            .find(|d| d.transport == TransportKind::Usb && d.is_ready())
                            .or_else(|| list.iter().find(|d| d.is_ready()))
                            .cloned()
                    };
                    let mut target = pick(&devices);
                    if target.is_none() && !last_wifi.is_empty() {
                        let _ = screen::adb::connect_wifi(&adb, &last_wifi);
                        devices = screen::adb::list_devices(&adb).unwrap_or_default();
                        target = pick(&devices);
                    }
                    if target.is_none() {
                        let _ = screen::adb::discover_and_connect_lan(&adb);
                        devices = screen::adb::list_devices(&adb).unwrap_or_default();
                        target = pick(&devices);
                    }
                    let Some(dev) = target else {
                        return Err(
                            "No se encontró ningún teléfono listo por USB o Wi-Fi. Configúralo una vez en Ajustes → Conexiones."
                                .to_string(),
                        );
                    };
                    let session = screen::start_mirror(&scrcpy, Some(&adb), &dev, &options)?;
                    Ok((toolchain, devices, session))
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.screen.busy_message = None;
                this.screen.active_sessions = screen::active_sessions();
                match res {
                    Ok(Ok((toolchain, devices, session))) => {
                        this.screen.toolchain = toolchain;
                        this.screen.devices = devices;
                        let msg = format!("Reflejo activo: {}", session.device_label);
                        this.screen.feedback = Some((msg.clone(), StatusTone::Success));
                        this.show_toast(msg, StatusTone::Success, cx);
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Warning));
                    }
                    Err(err) => {
                        this.screen.feedback = Some((
                            format!("No se pudo iniciar el reflejo: {err}"),
                            StatusTone::Error,
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn scan_screen_wifi_lan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(adb_path) = self.screen.toolchain.adb_path.clone() else {
            self.screen.feedback = Some(("ADB no está disponible.".into(), StatusTone::Warning));
            cx.notify();
            return;
        };

        self.screen.busy_message =
            Some("Escaneando red local (mDNS y subred /24) para conectar teléfono…".into());
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || {
                    let connected = screen::adb::discover_and_connect_lan(&adb_path)?;
                    let devices = screen::adb::list_devices(&adb_path)?;
                    Ok::<_, String>((connected, devices))
                })
                .await;

            let _ = this.update_in(cx, |this, window, cx| {
                this.screen.busy_message = None;
                match res {
                    Ok(Ok((connected, devices))) => {
                        let wifi_ready: Vec<_> = devices
                            .iter()
                            .filter(|d| d.transport == TransportKind::Wifi)
                            .collect();
                        if let Some(first) = connected.first() {
                            this.prefs.last_adb_wifi_addr = first.clone();
                            let _ = this.prefs.save();
                            this.screen.wifi_addr_input.update(cx, |state, cx| {
                                state.set_value(first.clone(), window, cx);
                            });
                        }
                        let msg = if !connected.is_empty() {
                            format!("Teléfono detectado y conectado en red local: {}.", connected.join(", "))
                        } else if !wifi_ready.is_empty() {
                            format!(
                                "Teléfono ya conectado por Wi-Fi ({}).",
                                wifi_ready
                                    .iter()
                                    .map(|d| d.display_name())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        } else {
                            "No se detectaron teléfonos con Depuración inalámbrica abierta en la red local.".into()
                        };
                        let tone = if !connected.is_empty() || !wifi_ready.is_empty() {
                            StatusTone::Success
                        } else {
                            StatusTone::Info
                        };
                        this.screen.devices = devices;
                        this.screen.feedback = Some((msg, tone));
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback =
                            Some((format!("Error al escanear la red local: {err}"), StatusTone::Error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn connect_screen_wifi(&mut self, cx: &mut Context<Self>) {
        let Some(adb_path) = self.screen.toolchain.adb_path.clone() else {
            self.screen.feedback = Some(("ADB no está disponible.".into(), StatusTone::Warning));
            cx.notify();
            return;
        };
        let raw_addr = self.screen.wifi_addr_input.read(cx).value().trim().to_string();
        if raw_addr.is_empty() {
            self.screen.feedback = Some((
                "Ingresa la IP (y opcionalmente el puerto) del teléfono.".into(),
                StatusTone::Warning,
            ));
            cx.notify();
            return;
        }

        self.screen.busy_message = Some(format!("Conectando por Wi-Fi a {raw_addr}…"));
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || screen::adb::connect_wifi(&adb_path, &raw_addr))
                .await;

            let _ = this.update(cx, |this, cx| {
                this.screen.busy_message = None;
                match res {
                    Ok(Ok(endpoint)) => {
                        this.prefs.last_adb_wifi_addr = endpoint.clone();
                        let _ = this.prefs.save();
                        this.screen.feedback = Some((
                            format!("Conectado por Wi-Fi a {endpoint}."),
                            StatusTone::Success,
                        ));
                        this.refresh_screen_devices(cx);
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback =
                            Some((format!("Error de conexión Wi-Fi: {err}"), StatusTone::Error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn disconnect_screen_wifi(&mut self, serial: String, cx: &mut Context<Self>) {
        let Some(adb_path) = self.screen.toolchain.adb_path.clone() else {
            return;
        };
        self.screen.busy_message = Some(format!("Desconectando {serial}…"));
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || screen::adb::disconnect_wifi(&adb_path, &serial))
                .await;

            let _ = this.update(cx, |this, cx| {
                this.screen.busy_message = None;
                match res {
                    Ok(Ok(addr)) => {
                        this.screen.feedback =
                            Some((format!("Desconectado: {addr}."), StatusTone::Info));
                        this.refresh_screen_devices(cx);
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback =
                            Some((format!("Error al desconectar: {err}"), StatusTone::Error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pair_screen_wifi(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(adb_path) = self.screen.toolchain.adb_path.clone() else {
            self.screen.feedback = Some(("ADB no está disponible.".into(), StatusTone::Warning));
            cx.notify();
            return;
        };
        let addr = self.screen.pair_addr_input.read(cx).value().trim().to_string();
        let code = self.screen.pair_code_input.read(cx).value().trim().to_string();

        self.screen.busy_message = Some(format!("Emparejando con {addr}…"));
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || screen::adb::pair_wifi(&adb_path, &addr, &code))
                .await;

            let _ = this.update_in(cx, |this, window, cx| {
                this.screen.busy_message = None;
                match res {
                    Ok(Ok(endpoint)) => {
                        this.screen.pair_code_input.update(cx, |state, cx| {
                            state.set_value("", window, cx);
                        });
                        this.screen.feedback = Some((
                            format!("Emparejado correctamente con {endpoint}. Ahora conéctate usando la IP y puerto de depuración."),
                            StatusTone::Success,
                        ));
                        this.refresh_screen_devices(cx);
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback =
                            Some((format!("Error al emparejar: {err}"), StatusTone::Error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn switch_usb_device_to_wifi(
        &mut self,
        usb_serial: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(adb_path) = self.screen.toolchain.adb_path.clone() else {
            self.screen.feedback = Some(("ADB no está disponible.".into(), StatusTone::Warning));
            cx.notify();
            return;
        };
        self.screen.busy_message = Some("Activando ADB sobre Wi-Fi (puerto 5555)…".into());
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || screen::adb::enable_wifi_from_usb(&adb_path, &usb_serial, 5555))
                .await;

            let _ = this.update_in(cx, |this, window, cx| {
                this.screen.busy_message = None;
                match res {
                    Ok(Ok(endpoint)) => {
                        this.prefs.last_adb_wifi_addr = endpoint.clone();
                        let _ = this.prefs.save();
                        this.screen.wifi_addr_input.update(cx, |state, cx| {
                            state.set_value(endpoint.clone(), window, cx);
                        });
                        this.screen.feedback = Some((
                            format!("Wi-Fi activo en {endpoint}. Ya puedes desconectar el cable USB."),
                            StatusTone::Success,
                        ));
                        this.refresh_screen_devices(cx);
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback = Some((
                            format!("No se pudo pasar el dispositivo a Wi-Fi: {err}"),
                            StatusTone::Error,
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn update_mirror_options(
        &mut self,
        mutate: impl FnOnce(&mut MirrorOptions),
        cx: &mut Context<Self>,
    ) {
        mutate(&mut self.prefs.mirror);
        let _ = self.prefs.save();
        cx.notify();
    }

    pub fn update_host_stream_options(
        &mut self,
        mutate: impl FnOnce(&mut HostStreamOptions),
        cx: &mut Context<Self>,
    ) {
        mutate(&mut self.prefs.host_stream);
        let _ = self.prefs.save();
        cx.notify();
    }

    pub fn start_host_monitor(&mut self, cx: &mut Context<Self>) {
        let Some(ffmpeg_path) = self.screen.toolchain.ffmpeg_path.clone() else {
            self.screen.feedback = Some((
                "ffmpeg no está disponible en este equipo.".into(),
                StatusTone::Warning,
            ));
            cx.notify();
            return;
        };
        let Some(display) = self
            .screen
            .displays
            .iter()
            .find(|d| d.index == self.prefs.host_stream.display_index)
            .or_else(|| self.screen.displays.first())
            .cloned()
        else {
            self.screen.feedback = Some((
                "No se encontraron pantallas para transmitir.".into(),
                StatusTone::Warning,
            ));
            cx.notify();
            return;
        };
        let adb_path = self.screen.toolchain.adb_path.clone();
        let usb_serial = self
            .screen
            .devices
            .iter()
            .find(|d| d.transport == TransportKind::Usb && d.is_ready())
            .map(|d| d.serial.clone());
        let opts = self.prefs.host_stream.clone();

        self.screen.busy_message = Some("Iniciando servidor de monitor (DXGI/H.264)…".into());
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || {
                    screen::host::start_host_stream(
                        ffmpeg_path,
                        adb_path.as_deref(),
                        usb_serial.as_deref(),
                        display,
                        opts,
                    )
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.screen.busy_message = None;
                match res {
                    Ok(Ok(st)) => {
                        let msg = format!(
                            "Servidor de monitor activo en puerto {}.",
                            st.port
                        );
                        this.screen.host_state = st;
                        this.screen.feedback = Some((msg.clone(), StatusTone::Success));
                        this.show_toast(msg, StatusTone::Success, cx);
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback = Some((
                            format!("No se pudo iniciar el monitor: {err}"),
                            StatusTone::Error,
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn stop_host_monitor(&mut self, cx: &mut Context<Self>) {
        let adb_path = self.screen.toolchain.adb_path.clone();
        screen::host::stop_host_stream(adb_path.as_deref());
        self.screen.host_state = screen::host::host_stream_state();
        self.screen.feedback = Some(("Servidor de monitor detenido.".into(), StatusTone::Info));
        cx.notify();
    }

    pub fn stop_phone_mic_now(&mut self, cx: &mut Context<Self>) {
        let _ = screen::clipboard::send_remote_command("mic:stop");
        screen::mic::stop_active_mic_stream();
        self.screen.mic_state = screen::mic::mic_stream_state();
        self.screen.feedback = Some((
            "Deteniendo micrófono del teléfono en tiempo real…".into(),
            StatusTone::Info,
        ));
        cx.notify();
    }

    pub fn stop_phone_webcam_now(&mut self, cx: &mut Context<Self>) {
        let _ = screen::clipboard::send_remote_command("webcam:stop");
        screen::webcam::stop_active_webcam_stream();
        self.screen.webcam_state = screen::webcam::webcam_stream_state();
        self.screen.webcam_preview = None;
        self.screen.feedback = Some((
            "Cámara web del teléfono detenida.".into(),
            StatusTone::Info,
        ));
        cx.notify();
    }

    fn send_phone_remote_action(
        &mut self,
        action: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
    ) {
        if screen::clipboard::send_remote_command(action) {
            self.screen.feedback = Some((
                format!("Activando {label} en el teléfono…"),
                StatusTone::Info,
            ));
            cx.notify();
            return;
        }

        // Si el canal SYNC aún no está abierto (p. ej. app móvil cerrada), despertar Synapse por ADB.
        let adb_path = self.screen.toolchain.adb_path.clone();
        let ready_serial = self
            .screen
            .devices
            .iter()
            .find(|d| d.is_ready())
            .map(|d| d.serial.clone());

        if let (Some(adb), Some(serial)) = (adb_path, ready_serial) {
            self.screen.feedback = Some((
                format!("Abriendo Synapse en el teléfono para activar {label}…"),
                StatusTone::Info,
            ));
            cx.notify();
            let runtime = self.runtime.clone();
            let action_str = action.to_string();
            runtime.spawn_blocking(move || {
                let mut cmd = std::process::Command::new(adb);
                cmd.args([
                    "-s",
                    &serial,
                    "shell",
                    "am",
                    "start",
                    "-n",
                    "com.biglexj.synapse/.MainActivity",
                    "--es",
                    "remote_action",
                    &action_str,
                ]);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                let _ = cmd.output();
            });
            return;
        }

        self.screen.feedback = Some((
            format!("Abre Synapse en tu teléfono para activar {label}."),
            StatusTone::Info,
        ));
        cx.notify();
    }

    pub fn toggle_phone_webcam_from_pc(&mut self, cx: &mut Context<Self>) {
        if self.screen.webcam_state.active {
            self.stop_phone_webcam_now(cx);
        } else {
            self.send_phone_remote_action("webcam:start", "la cámara web", cx);
        }
    }

    pub fn start_phone_webcam_facing(&mut self, front: bool, cx: &mut Context<Self>) {
        let cmd = if front { "webcam:front" } else { "webcam:back" };
        let label = if front {
            "la cámara frontal"
        } else {
            "la cámara trasera"
        };
        self.send_phone_remote_action(cmd, label, cx);
    }

    pub fn switch_phone_webcam_facing(&mut self, cx: &mut Context<Self>) {
        let next_front = !self.screen.webcam_state.facing_front;
        self.start_phone_webcam_facing(next_front, cx);
    }

    pub fn toggle_phone_mic_from_pc(&mut self, cx: &mut Context<Self>) {
        let has_cable = self
            .screen
            .audio_outputs
            .iter()
            .any(|o| o.is_virtual_cable);
        if self.screen.mic_state.active {
            self.stop_phone_mic_now(cx);
        } else if !has_cable {
            self.install_synapse_audio_driver(cx);
        } else {
            self.send_phone_remote_action("mic:start", "el micrófono", cx);
        }
    }

    pub fn toggle_phone_speaker_from_pc(&mut self, cx: &mut Context<Self>) {
        self.send_phone_remote_action("speaker:toggle", "el audio en el teléfono", cx);
    }

    pub fn disconnect_all_home_sessions(&mut self, cx: &mut Context<Self>) {
        screen::stop_all_mirrors();
        let adb_path = self.screen.toolchain.adb_path.clone();
        screen::host::stop_host_stream(adb_path.as_deref());
        screen::mic::stop_active_mic_stream();
        screen::webcam::stop_active_webcam_stream();
        self.screen.active_sessions = screen::active_sessions();
        self.screen.host_state = screen::host::host_stream_state();
        self.screen.mic_state = screen::mic::mic_stream_state();
        self.screen.webcam_state = screen::webcam::webcam_stream_state();
        self.screen.webcam_preview = None;
        self.show_toast("Servicios desconectados.", StatusTone::Info, cx);
        cx.notify();
    }

    pub fn install_synapse_prelogin_service(&mut self, cx: &mut Context<Self>) {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let mut candidates = Vec::new();
        if let Some(dir) = exe_dir {
            candidates.push(dir.join("driver").join("install-synapse-prelogin.ps1"));
        }
        candidates.push(
            std::path::PathBuf::from("scripts")
                .join("driver")
                .join("install-synapse-prelogin.ps1"),
        );

        let Some(script_path) = candidates.into_iter().find(|p| p.exists()) else {
            self.screen.feedback = Some((
                "No se encontró scripts/driver/install-synapse-prelogin.ps1.".into(),
                StatusTone::Error,
            ));
            cx.notify();
            return;
        };

        self.screen.busy_message =
            Some("Instalando servicio «SynapsePreLogin» para acceso antes del inicio de sesión…".into());
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || {
                    let status = std::process::Command::new("powershell.exe")
                        .args([
                            "-NoProfile",
                            "-ExecutionPolicy",
                            "Bypass",
                            "-File",
                            &script_path.to_string_lossy(),
                        ])
                        .status()
                        .map_err(|e| format!("No se pudo lanzar PowerShell: {e}"))?;
                    if status.success() {
                        Ok(())
                    } else {
                        Err(format!(
                            "El instalador terminó con código {}. Revisa permisos de Administrador.",
                            status.code().unwrap_or(-1)
                        ))
                    }
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.screen.busy_message = None;
                match res {
                    Ok(Ok(())) => {
                        let msg =
                            "Servicio pre-inicio de sesión instalado. Ya podrás ver la pantalla de login por USB o Wi-Fi.";
                        this.screen.feedback = Some((msg.into(), StatusTone::Success));
                        this.show_toast(msg, StatusTone::Success, cx);
                        this.refresh_screen_devices(cx);
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback =
                            Some((format!("Error ejecutando instalador: {err}"), StatusTone::Error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn install_synapse_webcam_driver(&mut self, cx: &mut Context<Self>) {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let mut candidates = Vec::new();
        if let Some(dir) = exe_dir {
            candidates.push(dir.join("driver").join("install-synapse-webcam.ps1"));
        }
        candidates.push(
            std::path::PathBuf::from("scripts")
                .join("driver")
                .join("install-synapse-webcam.ps1"),
        );

        let Some(script_path) = candidates.into_iter().find(|p| p.exists()) else {
            self.screen.feedback = Some((
                "No se encontró scripts/driver/install-synapse-webcam.ps1.".into(),
                StatusTone::Error,
            ));
            cx.notify();
            return;
        };

        self.screen.busy_message =
            Some("Instalando cámara virtual «Synapse Camera» (DirectShow)…".into());
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || {
                    let status = std::process::Command::new("powershell.exe")
                        .args([
                            "-NoProfile",
                            "-ExecutionPolicy",
                            "Bypass",
                            "-File",
                            &script_path.to_string_lossy(),
                        ])
                        .status()
                        .map_err(|e| format!("No se pudo lanzar PowerShell: {e}"))?;
                    if status.success() {
                        Ok(())
                    } else {
                        Err(format!(
                            "El instalador terminó con código {}. Revisa permisos de Administrador.",
                            status.code().unwrap_or(-1)
                        ))
                    }
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.screen.busy_message = None;
                match res {
                    Ok(Ok(())) => {
                        let msg =
                            "Cámara virtual «Synapse Camera» instalada. Refrescando dispositivos…";
                        this.screen.feedback = Some((msg.into(), StatusTone::Success));
                        this.show_toast(msg, StatusTone::Success, cx);
                        this.refresh_screen_devices(cx);
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback = Some((
                            format!("Error al instalar cámara virtual: {err}"),
                            StatusTone::Error,
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn install_synapse_audio_driver(&mut self, cx: &mut Context<Self>) {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let mut candidates = Vec::new();
        if let Some(dir) = exe_dir {
            candidates.push(dir.join("driver").join("install-synapse-audio.ps1"));
        }
        candidates.push(
            std::path::PathBuf::from("scripts")
                .join("driver")
                .join("install-synapse-audio.ps1"),
        );

        let Some(script_path) = candidates.into_iter().find(|p| p.exists()) else {
            self.screen.feedback = Some((
                "No se encontró scripts/driver/install-synapse-audio.ps1.".into(),
                StatusTone::Error,
            ));
            cx.notify();
            return;
        };

        self.screen.busy_message =
            Some("Instalando y configurando micrófono virtual «Synapse»…".into());
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || {
                    let status = std::process::Command::new("powershell.exe")
                        .args([
                            "-NoProfile",
                            "-ExecutionPolicy",
                            "Bypass",
                            "-File",
                            &script_path.to_string_lossy(),
                        ])
                        .status()
                        .map_err(|e| format!("No se pudo lanzar PowerShell: {e}"))?;
                    if status.success() {
                        Ok(())
                    } else {
                        Err(format!(
                            "El instalador terminó con código {}. Revisa permisos de Administrador.",
                            status.code().unwrap_or(-1)
                        ))
                    }
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.screen.busy_message = None;
                match res {
                    Ok(Ok(())) => {
                        let msg =
                            "Micrófono virtual «Synapse» configurado. Refrescando dispositivos…";
                        this.screen.feedback = Some((msg.into(), StatusTone::Success));
                        this.show_toast(msg, StatusTone::Success, cx);
                        this.refresh_screen_devices(cx);
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback = Some((
                            format!("Error al instalar driver de audio: {err}"),
                            StatusTone::Error,
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn install_synapse_display_driver(&mut self, cx: &mut Context<Self>) {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let mut candidates = Vec::new();
        if let Some(dir) = exe_dir {
            candidates.push(dir.join("driver").join("install-synapse-display.ps1"));
        }
        candidates.push(
            std::path::PathBuf::from("scripts")
                .join("driver")
                .join("install-synapse-display.ps1"),
        );

        let Some(script_path) = candidates.into_iter().find(|p| p.exists()) else {
            self.screen.feedback = Some((
                "No se encontró scripts/driver/install-synapse-display.ps1.".into(),
                StatusTone::Error,
            ));
            cx.notify();
            return;
        };

        self.screen.busy_message =
            Some("Instalando monitor virtual Synapse (100 % offline)…".into());
        self.screen.feedback = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn_blocking(move || {
                    let status = std::process::Command::new("powershell.exe")
                        .args([
                            "-NoProfile",
                            "-ExecutionPolicy",
                            "Bypass",
                            "-File",
                            &script_path.to_string_lossy(),
                        ])
                        .status()
                        .map_err(|e| format!("No se pudo lanzar PowerShell: {e}"))?;
                    if status.success() {
                        Ok(())
                    } else {
                        Err(format!(
                            "El instalador terminó con código {}. Revisa permisos de Administrador.",
                            status.code().unwrap_or(-1)
                        ))
                    }
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.screen.busy_message = None;
                match res {
                    Ok(Ok(())) => {
                        let msg =
                            "Monitor virtual Synapse instalado. Ya adapta la pantalla a tu teléfono sin internet.";
                        this.screen.feedback = Some((msg.into(), StatusTone::Success));
                        this.show_toast(msg, StatusTone::Success, cx);
                        this.refresh_screen_devices(cx);
                    }
                    Ok(Err(err)) => {
                        this.screen.feedback = Some((err, StatusTone::Error));
                    }
                    Err(err) => {
                        this.screen.feedback = Some((
                            format!("Error al instalar monitor virtual: {err}"),
                            StatusTone::Error,
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn preferred_adb_photo_serial(&self) -> Option<String> {
        if let Some(sel) = self.selected_home_device.as_deref() {
            if let Some(serial) = sel.strip_prefix("adb:") {
                if self
                    .screen
                    .devices
                    .iter()
                    .any(|d| d.serial == serial && d.is_ready())
                {
                    return Some(serial.to_string());
                }
            }
        }
        self.screen
            .devices
            .iter()
            .find(|d| d.is_ready() && d.transport == TransportKind::Usb)
            .or_else(|| {
                self.screen
                    .devices
                    .iter()
                    .find(|d| d.is_ready() && !d.serial.contains("._adb-tls-connect._tcp"))
            })
            .or_else(|| self.screen.devices.iter().find(|d| d.is_ready()))
            .map(|d| d.serial.clone())
    }

    pub fn refresh_home_photos(&mut self, cx: &mut Context<Self>) {
        if self.screen.home_photos_loading {
            return;
        }
        let adb_path = self.screen.toolchain.adb_path.clone();
        let adb_serial = self.preferred_adb_photo_serial();
        self.screen.home_photos_loading = true;
        self.screen.home_photos_loaded_once = true;
        self.screen.home_photos_serial = adb_serial.clone();
        self.screen.home_photos_note = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let loaded = runtime
                .spawn(async move {
                    screen::photos::load_recent_phone_photos(adb_path, adb_serial, 12).await
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.screen.home_photos_loading = false;
                match loaded {
                    Ok(res) => {
                        this.screen.home_photos_source = res.source;
                        this.screen.home_photos = res.items;
                        this.screen.home_photos_note = res.note;
                    }
                    Err(err) => {
                        this.screen.home_photos_note =
                            Some(format!("No se pudieron cargar las imágenes: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_home_photo(
        &mut self,
        item: screen::photos::PhonePhotoItem,
        cx: &mut Context<Self>,
    ) {
        let adb_path = self.screen.toolchain.adb_path.clone();
        let name = item.name.clone();
        self.show_toast(format!("Abriendo {name}…"), StatusTone::Info, cx);

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn(async move {
                    screen::photos::materialize_and_open_photo(item, adb_path).await
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(Ok(_path)) => {
                        this.show_toast(
                            format!("Imagen guardada y abierta: {name}"),
                            StatusTone::Success,
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.show_toast(err, StatusTone::Error, cx);
                    }
                    Err(err) => {
                        this.show_toast(
                            format!("Error al abrir imagen: {err}"),
                            StatusTone::Error,
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_home_photos_folder(&mut self, cx: &mut Context<Self>) {
        let dir = screen::photos::photos_save_dir();
        let _ = std::fs::create_dir_all(&dir);
        let dir_str = dir.to_string_lossy().to_string();
        if let Err(err) = crate::platform::open_url_or_uri(&dir_str) {
            self.show_toast(err, StatusTone::Error, cx);
        }
    }
}

/// Captura una miniatura ligera de la pantalla del teléfono vía ADB (`screencap -p`)
/// y la convierte a BGRA para renderizarla dentro de la silueta del móvil en Inicio.
fn capture_adb_phone_preview(
    adb_path: &std::path::Path,
    serial: &str,
) -> Option<std::sync::Arc<gpui_kit::RenderImage>> {
    let mut cmd = std::process::Command::new(adb_path);
    cmd.args(["-s", serial, "exec-out", "screencap", "-p"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    if !out.status.success() || out.stdout.len() < 128 {
        return None;
    }
    let img = image::load_from_memory(&out.stdout).ok()?;
    let thumb = img.resize_to_fill(144, 300, image::imageops::FilterType::Triangle);
    let mut rgba = thumb.to_rgba8();
    // GPUI RenderImage espera orden de canales BGRA.
    for px in rgba.pixels_mut() {
        px.0.swap(0, 2);
        px.0[3] = 255;
    }
    Some(std::sync::Arc::new(gpui_kit::RenderImage::new(vec![
        image::Frame::new(rgba),
    ])))
}
