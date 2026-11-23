//! Vista principal y controlador de estado de Synapse en GPUI.

use crate::catalog::{
    self, AppConnection, AppTarget, ClassificationResult, DeviceNode, is_upcoming_status,
};
use crate::config::{Preferences, ThemeFamily, ThemeMode};
use crate::mcp;
use crate::peer;
use crate::platform::{self, TrayAction, TrayHandle};
use crate::theme::{self, Palette};
use crate::ui::mcp_modal::{self, McpModalState};
use crate::ui::settings_modal::{self, PingStatus, SettingsModalState, SettingsTab};
use crate::ui::{self, StatusTone, update_modal};
use crate::updater::{self, UpdateCheckResult};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, scroll::ScrollableElement};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyWindowHandle, AppContext, Context, Entity, FocusHandle, FontWeight, Image, ImageFormat,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, img, px,
};
use std::collections::HashMap;
use std::time::Duration;

const CATEGORIES: &[&str] = &[
    "Aplicaciones",
    "Web",
    "Multimedia",
    "IA",
    "Desarrollo",
    "Utilidades",
    "Experimentos",
];

const PLATFORMS: &[(&str, &str)] = &[
    ("all", "Todos los S.O."),
    ("android", "Android (Móvil)"),
    ("windows", "Windows (PC)"),
    ("web", "Web Apps"),
    ("linux", "Linux"),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateCheckStatus {
    #[default]
    Idle,
    UpToDate,
    Ahead(String),
    Available,
    Error(String),
}

pub struct SynapseApp {
    pub runtime: tokio::runtime::Handle,
    pub prefs: Preferences,
    pub palette: Palette,
    pub apps: Vec<AppTarget>,
    pub devices: Vec<DeviceNode>,
    pub selected_device: String,
    pub selected_category: String,
    pub selected_platform: String,
    pub dispatch_input: Entity<InputState>,
    pub search_input: Entity<InputState>,
    pub input_text: String,
    pub search_query: String,
    pub classification: Option<ClassificationResult>,
    pub status_message: Option<(String, StatusTone)>,
    pub is_dispatching: bool,
    pub app_connections: HashMap<String, AppConnection>,
    pub pending_update: Option<UpdateCheckResult>,
    pub update_status: UpdateCheckStatus,
    pub is_checking_updates: bool,
    pub show_update_modal: bool,
    pub toast: Option<(String, StatusTone)>,
    pub mcp: McpModalState,
    pub settings: SettingsModalState,
    pub tray: Option<TrayHandle>,
    pub hwnd: isize,
    pub main_window: AnyWindowHandle,
    pub focus_handle: FocusHandle,
    toast_nonce: u64,
    status_nonce: u64,
    _subscriptions: Vec<gpui_kit::Subscription>,
}

impl SynapseApp {
    pub fn new(
        runtime: tokio::runtime::Handle,
        is_dev: bool,
        start_hidden: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let prefs = Preferences::load();
        let palette = theme::apply_gpui_theme(
            prefs.theme_family,
            prefs.theme_mode,
            window.appearance(),
            Some(window),
            cx,
        );
        let hwnd = platform::hwnd_from_window(window).unwrap_or(0);
        platform::apply_window_icon(hwnd);
        if start_hidden {
            platform::set_window_visible(hwnd, false);
        }

        let tray = platform::create_tray(is_dev, include_bytes!("../../assets/branding/icons/tray-icon.png")).ok();

        let dispatch_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Pega un enlace, archivo o texto para enrutar...")
        });
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Buscar aplicación..."));

        let autostart = platform::get_autostart_enabled();
        let settings = SettingsModalState::new(&prefs.pc_ip, autostart, window, cx);

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &dispatch_input,
            window,
            |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.input_text = state.read(cx).value().to_string();
                    if this.input_text.trim().is_empty() {
                        this.classification = None;
                    } else {
                        this.classification = Some(catalog::classify_intent_impl(&this.input_text));
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.dispatch(None, window, cx);
                }
                _ => {}
            },
        ));

        subscriptions.push(cx.subscribe(&search_input, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.search_query = state.read(cx).value().to_string();
                cx.notify();
            }
        }));

        subscriptions.push(cx.subscribe(&settings.pc_ip_input, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.prefs.pc_ip = state.read(cx).value().to_string();
                let _ = this.prefs.save();
                cx.notify();
            }
        }));

        subscriptions.push(cx.subscribe(&settings.gallery_code, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));

        subscriptions.push(cx.subscribe(&settings.gallery_address, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));

        subscriptions.push(window.observe_window_appearance(|window, cx| {
            let prefs = Preferences::load();
            if prefs.theme_mode == ThemeMode::System {
                theme::apply_gpui_theme(
                    prefs.theme_family,
                    prefs.theme_mode,
                    window.appearance(),
                    Some(window),
                    cx,
                );
                window.refresh();
            }
        }));

        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, _| {
                platform::save_window_bounds(&mut this.prefs, window);
                if this.prefs.minimize_to_tray && this.hwnd != 0 {
                    platform::set_window_visible(this.hwnd, false);
                    false
                } else {
                    true
                }
            })
            .unwrap_or(true)
        });

        let mut app = Self {
            runtime,
            prefs,
            palette,
            apps: catalog::app_catalog(),
            devices: catalog::get_paired_devices(),
            selected_device: "local_pc".into(),
            selected_category: "Aplicaciones".into(),
            selected_platform: "all".into(),
            dispatch_input,
            search_input,
            input_text: String::new(),
            search_query: String::new(),
            classification: None,
            status_message: None,
            is_dispatching: false,
            app_connections: HashMap::new(),
            pending_update: None,
            update_status: UpdateCheckStatus::Idle,
            is_checking_updates: false,
            show_update_modal: false,
            toast: None,
            mcp: McpModalState::default(),
            settings,
            tray,
            hwnd,
            main_window: window.window_handle(),
            focus_handle: cx.focus_handle(),
            toast_nonce: 0,
            status_nonce: 0,
            _subscriptions: subscriptions,
        };

        app.start_background_loops(window, cx);
        app.check_updates_silent(cx);
        app.refresh_app_connections(cx);
        app
    }

    fn start_background_loops(&self, window: &mut Window, cx: &mut Context<Self>) {
        // Sondeo de bandeja del sistema (150ms)
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let keep = this
                    .update_in(cx, |this, _, cx| {
                        if let Some(tray) = &this.tray {
                            if let Some(action) = platform::poll_tray_action(tray) {
                                match action {
                                    TrayAction::Show => {
                                        platform::focus_gpui_window(this.main_window, this.hwnd, cx);
                                    }
                                    TrayAction::OpenSettings => {
                                        this.settings.open = true;
                                        this.refresh_gallery_state(cx);
                                        platform::focus_gpui_window(this.main_window, this.hwnd, cx);
                                        cx.notify();
                                    }
                                    TrayAction::Quit => {
                                        cx.quit();
                                        return false;
                                    }
                                }
                            }
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();

        // Refresco de dispositivos LAN cada 5s y conexiones MCP cada 20s
        cx.spawn_in(window, async move |this, cx| {
            let mut tick: u64 = 0;
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                tick += 1;
                let ok = this
                    .update_in(cx, |this, _, cx| {
                        if tick % 5 == 0 {
                            let found = catalog::get_paired_devices();
                            if !found.iter().any(|d| d.id == this.selected_device) {
                                this.selected_device = "local_pc".into();
                            }
                            this.devices = found;
                            cx.notify();
                        }
                        if tick % 20 == 0 {
                            this.refresh_app_connections(cx);
                        }
                        if this.settings.open && this.settings.qr_image.is_some() {
                            let status = peer::status();
                            let connected = status["connected"].as_bool().unwrap_or(false);
                            let dev_name = status["device_name"].as_str().map(str::to_string);
                            let exp = status["expires_in"].as_u64().unwrap_or(0);
                            if connected {
                                this.settings.qr_connected_device = dev_name;
                            }
                            this.settings.qr_expires_in = exp;
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !ok {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn current_palette(&self, window: &Window) -> Palette {
        theme::resolve_palette(
            self.prefs.theme_family,
            self.prefs.theme_mode,
            window.appearance(),
        )
    }

    pub fn set_theme_family(
        &mut self,
        family: ThemeFamily,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prefs.theme_family = family;
        let _ = self.prefs.save();
        self.palette = theme::apply_gpui_theme(
            self.prefs.theme_family,
            self.prefs.theme_mode,
            window.appearance(),
            Some(window),
            cx,
        );
        cx.notify();
    }

    pub fn set_theme_mode(
        &mut self,
        mode: ThemeMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prefs.theme_mode = mode;
        let _ = self.prefs.save();
        self.palette = theme::apply_gpui_theme(
            self.prefs.theme_family,
            self.prefs.theme_mode,
            window.appearance(),
            Some(window),
            cx,
        );
        cx.notify();
    }

    pub fn toggle_autostart(&mut self, enable: bool, cx: &mut Context<Self>) {
        match platform::set_autostart_enabled(enable) {
            Ok(actual) => {
                self.settings.autostart = actual;
                self.show_toast(
                    if actual {
                        "Inicio automático con Windows activado"
                    } else {
                        "Inicio automático con Windows desactivado"
                    },
                    StatusTone::Info,
                    cx,
                );
            }
            Err(err) => self.show_toast(err, StatusTone::Error, cx),
        }
        cx.notify();
    }

    pub fn toggle_minimize_to_tray(&mut self, enable: bool, cx: &mut Context<Self>) {
        self.prefs.minimize_to_tray = enable;
        let _ = self.prefs.save();
        cx.notify();
    }

    fn show_toast(&mut self, msg: impl Into<String>, tone: StatusTone, cx: &mut Context<Self>) {
        self.toast_nonce += 1;
        let nonce = self.toast_nonce;
        self.toast = Some((msg.into(), tone));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |this, cx| {
                if this.toast_nonce == nonce {
                    this.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn set_status(&mut self, msg: impl Into<String>, tone: StatusTone, cx: &mut Context<Self>) {
        self.status_nonce += 1;
        let nonce = self.status_nonce;
        self.status_message = Some((msg.into(), tone));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            let _ = this.update(cx, |this, cx| {
                if this.status_nonce == nonce {
                    this.status_message = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn dispatch(
        &mut self,
        target_app_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(app_id) = target_app_id.or_else(|| {
            self.classification
                .as_ref()
                .map(|c| c.recommended_app_id.clone())
        }) else {
            return;
        };

        if let Some(target_app) = self.apps.iter().find(|a| a.id == app_id) {
            if is_upcoming_status(&target_app.status) {
                let msg = if target_app.status == "INTERNO" {
                    format!(
                        "{} está en desarrollo interno y todavía no es pública.",
                        target_app.name
                    )
                } else {
                    format!(
                        "{} estará disponible próximamente en el ecosistema.",
                        target_app.name
                    )
                };
                self.set_status(msg, StatusTone::Info, cx);
                return;
            }
        }

        self.is_dispatching = true;
        self.set_status("Despachando con Synapse...", StatusTone::Info, cx);
        let content = self.input_text.clone();
        let device_id = self.selected_device.clone();
        let runtime = self.runtime.clone();

        cx.spawn_in(window, async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    catalog::dispatch_content(&app_id, &content, Some(&device_id)).await
                })
                .await;

            let _ = this.update_in(cx, |this, window, cx| {
                this.is_dispatching = false;
                match result {
                    Ok(Ok(ok_msg)) => {
                        this.set_status(ok_msg, StatusTone::Success, cx);
                        this.input_text.clear();
                        this.classification = None;
                        this.dispatch_input.update(cx, |state, cx| {
                            state.set_value("", window, cx);
                        });
                    }
                    Ok(Err(err)) => this.set_status(err, StatusTone::Error, cx),
                    Err(join_err) => {
                        this.set_status(format!("Error interno: {join_err}"), StatusTone::Error, cx)
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn refresh_app_connections(&mut self, cx: &mut Context<Self>) {
        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime.spawn(async move { mcp::status::status().await }).await;
            if let Ok(status) = res {
                let conns = catalog::read_app_connections(&status);
                let _ = this.update(cx, |this, cx| {
                    this.app_connections = conns;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn refresh_mcp_status(&mut self, cx: &mut Context<Self>) {
        self.mcp.refreshing = true;
        self.mcp.error = None;
        cx.notify();
        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime.spawn(async move { mcp::status::status().await }).await;
            let _ = this.update(cx, |this, cx| {
                this.mcp.refreshing = false;
                match res {
                    Ok(status) => {
                        this.app_connections = catalog::read_app_connections(&status);
                        this.mcp.status = Some(status);
                    }
                    Err(e) => {
                        this.mcp.error = Some(format!("No se pudo consultar el estado del MCP: {e}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn refresh_gallery_state(&mut self, cx: &mut Context<Self>) {
        let found: Vec<_> = mcp::devices::list()
            .into_iter()
            .filter(|d| d.target_app == "supergallery")
            .collect();
        self.settings.gallery_devices = found;

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn(async move { mcp::gallery::status().await })
                .await;
            if let Ok(Ok(val)) = res {
                let paired = val["paired"].as_bool().unwrap_or(false);
                let reachable = val["reachable"].as_bool().unwrap_or(false);
                let url = val["url"].as_str().map(str::to_string);
                let _ = this.update(cx, |this, cx| {
                    this.settings.gallery_paired = paired;
                    this.settings.gallery_reachable = reachable;
                    if let Some(u) = url {
                        this.settings.gallery_url = Some(u);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn pair_gallery_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let address = self.settings.gallery_address.read(cx).value().trim().to_string();
        let code = self.settings.gallery_code.read(cx).value().trim().to_string();
        if address.is_empty() || code.len() != 6 {
            return;
        }
        self.settings.gallery_busy = true;
        self.settings.gallery_message = None;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = runtime
                .spawn(async move { mcp::gallery::pair(&address, &code).await })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.settings.gallery_busy = false;
                match res {
                    Ok(Ok(_)) => {
                        this.settings.gallery_code.update(cx, |state, cx| {
                            state.set_value("", window, cx);
                        });
                        this.settings.gallery_message = Some(
                            "Super Galería conectada. Los agentes ya pueden consultar y transferir medios.".into(),
                        );
                        this.refresh_gallery_state(cx);
                    }
                    Ok(Err(err)) => this.settings.gallery_message = Some(err),
                    Err(err) => this.settings.gallery_message = Some(err.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn generate_pc_qr(&mut self, cx: &mut Context<Self>) {
        self.settings.qr_busy = true;
        self.settings.qr_error = None;
        self.settings.qr_connected_device = None;
        cx.notify();

        match peer::create() {
            Ok(val) => {
                let svg = val["svg"].as_str().unwrap_or_default().to_string();
                let addr = val["address"].as_str().map(str::to_string);
                let exp = val["expires_in"].as_u64().unwrap_or(90);

                let img_data = Image::from_bytes(ImageFormat::Svg, svg.into_bytes());
                match img_data.to_image_data(cx.svg_renderer()) {
                    Ok(render_img) => {
                        self.settings.qr_image = Some(render_img);
                        self.settings.qr_address = addr;
                        self.settings.qr_expires_in = exp;
                    }
                    Err(err) => {
                        self.settings.qr_error =
                            Some(format!("No se pudo renderizar el QR: {err}"));
                    }
                }
            }
            Err(err) => {
                self.settings.qr_error = Some(err);
            }
        }
        self.settings.qr_busy = false;
        cx.notify();
    }

    pub fn cancel_pc_qr(&mut self, cx: &mut Context<Self>) {
        peer::cancel();
        self.settings.qr_image = None;
        self.settings.qr_address = None;
        self.settings.qr_expires_in = 0;
        self.settings.qr_error = None;
        cx.notify();
    }

    pub fn test_pc_lan_connection(&mut self, cx: &mut Context<Self>) {
        let ip = self.settings.pc_ip_input.read(cx).value().trim().to_string();
        if ip.is_empty() {
            return;
        }
        self.prefs.pc_ip = ip.clone();
        let _ = self.prefs.save();
        self.settings.ping_status = PingStatus::Testing;
        cx.notify();

        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime
                .spawn(async move {
                    let client = reqwest::Client::builder()
                        .timeout(Duration::from_secs(3))
                        .build()
                        .map_err(|e| e.to_string())?;
                    client
                        .get(format!("http://{ip}:49295/status"))
                        .send()
                        .await
                        .map(|r| r.status().is_success())
                        .map_err(|e| e.to_string())
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(Ok(true)) => {
                        this.settings.ping_status = PingStatus::Ok;
                        this.show_toast(
                            format!("PC Synapse Online en http://{}:49295", this.prefs.pc_ip),
                            StatusTone::Success,
                            cx,
                        );
                    }
                    _ => {
                        this.settings.ping_status = PingStatus::Fail;
                        this.show_toast(
                            format!("Sin conexión con {}:49295. Verifica Wi-Fi y firewall.", this.prefs.pc_ip),
                            StatusTone::Warning,
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn check_updates_silent(&mut self, cx: &mut Context<Self>) {
        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime.spawn(updater::check_for_updates()).await;
            if let Ok(Ok(update)) = res {
                let _ = this.update(cx, |this, cx| {
                    if update.available {
                        this.pending_update = Some(update);
                        this.update_status = UpdateCheckStatus::Available;
                    } else if cfg!(debug_assertions) && update.is_ahead {
                        this.update_status = UpdateCheckStatus::Ahead(update.latest_version);
                    } else {
                        this.update_status = UpdateCheckStatus::UpToDate;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn check_updates_manual(&mut self, cx: &mut Context<Self>) {
        if self.is_checking_updates {
            return;
        }
        self.is_checking_updates = true;
        cx.notify();
        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime.spawn(updater::check_for_updates()).await;
            let _ = this.update(cx, |this, cx| {
                this.is_checking_updates = false;
                match res {
                    Ok(Ok(update)) if update.available => {
                        this.settings.open = false;
                        this.pending_update = Some(update);
                        this.update_status = UpdateCheckStatus::Available;
                        this.show_update_modal = true;
                    }
                    Ok(Ok(update)) if cfg!(debug_assertions) && update.is_ahead => {
                        this.update_status = UpdateCheckStatus::Ahead(update.latest_version);
                    }
                    Ok(Ok(_)) => {
                        this.update_status = UpdateCheckStatus::UpToDate;
                        this.show_toast(
                            "No se han encontrado actualizaciones",
                            StatusTone::Success,
                            cx,
                        );
                    }
                    Ok(Err(err)) => {
                        this.update_status = UpdateCheckStatus::Error(err);
                        this.show_toast(
                            "No se pudo comprobar actualizaciones. Revisa tu conexión.",
                            StatusTone::Warning,
                            cx,
                        );
                    }
                    Err(_) => {
                        this.update_status = UpdateCheckStatus::Error(
                            "No se pudo completar la consulta de actualizaciones.".into(),
                        );
                        this.show_toast(
                            "No se pudo comprobar actualizaciones. Revisa tu conexión.",
                            StatusTone::Warning,
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn filtered_apps(&self) -> Vec<&AppTarget> {
        let query = self.search_query.trim().to_lowercase();
        self.apps
            .iter()
            .filter(|app| {
                let matches_search = query.is_empty()
                    || app.name.to_lowercase().contains(&query)
                    || app.description.to_lowercase().contains(&query)
                    || app.category.to_lowercase().contains(&query);

                let matches_cat = match self.selected_category.as_str() {
                    "Aplicaciones" => !app.is_web_app,
                    "Web" => app.is_web_app,
                    "Experimentos" => app.status == "EXPERIMENTAL",
                    other => app.category == other,
                };

                let matches_platform = match self.selected_platform.as_str() {
                    "all" => true,
                    "web" => app.is_web_app || app.platforms.iter().any(|p| p == "web"),
                    plat => app.platforms.iter().any(|p| p == plat),
                };

                matches_search && matches_cat && matches_platform
            })
            .collect()
    }

    fn grid_columns(width: f32) -> usize {
        if width >= 1560.0 {
            6
        } else if width >= 1280.0 {
            5
        } else if width >= 960.0 {
            4
        } else if width >= 680.0 {
            3
        } else {
            2
        }
    }

    fn card_action_label(&self, app: &AppTarget) -> &'static str {
        if is_upcoming_status(&app.status) {
            return "Próximamente";
        }
        let has_input = !self.input_text.trim().is_empty();
        let is_android_native = app.platforms.iter().any(|p| p == "android");
        if self.selected_device == "android_phone" && is_android_native {
            return if has_input {
                "Enviar a Móvil"
            } else {
                "Abrir en Móvil"
            };
        }
        if app.is_web_app {
            return if has_input { "Abrir Portal" } else { "Visitar" };
        }
        if has_input { "Enviar" } else { "Lanzar" }
    }

    fn render_header(&self, p: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let view = cx.entity().clone();
        let mcp_entity = view.clone();
        let about_entity = view.clone();
        let settings_entity = view.clone();
        let upd_entity = view;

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
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::hex(p.foreground))
                                    .child("Synapse"),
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
                            .on_click(move |_, _, cx| {
                                e.update(cx, |this, cx| {
                                    this.show_update_modal = true;
                                    cx.notify();
                                });
                            }),
                        )
                    })
                    .child(
                        ui::secondary_btn("header-mcp-btn", p, "MCP")
                            .child(
                                Icon::new(IconName::Plug)
                                    .size(px(14.0))
                                    .text_color(theme::hex(p.accent_foreground)),
                            )
                            .on_click(move |_, _, cx| {
                                mcp_entity.update(cx, |this, cx| {
                                    this.mcp.open = true;
                                    this.refresh_mcp_status(cx);
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        ui::icon_btn("header-about-btn", p, IconName::Info).on_click(
                            move |_, _, cx| {
                                about_entity.update(cx, |this, cx| {
                                    this.settings.tab = SettingsTab::About;
                                    this.settings.open = true;
                                    cx.notify();
                                });
                            },
                        ),
                    )
                    .child(
                        ui::icon_btn("header-settings-btn", p, IconName::Settings).on_click(
                            move |_, _, cx| {
                                settings_entity.update(cx, |this, cx| {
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

    fn render_dispatch_card(&self, p: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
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

    fn render_toolbar(&self, p: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let view = cx.entity().clone();

        let mut cat_row = div().flex().items_center().gap(px(6.0)).flex_wrap();
        for (idx, &cat) in CATEGORIES.iter().enumerate() {
            let active = self.selected_category == cat;
            let e = view.clone();
            cat_row = cat_row.child(
                ui::pill_chip(format!("cat-pill-{idx}"), p, active, cat).on_click(
                    move |_, _, cx| {
                        e.update(cx, |this, cx| {
                            this.selected_category = cat.to_string();
                            cx.notify();
                        });
                    },
                ),
            );
        }

        let mut plat_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_wrap()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::hex(p.muted))
                    .child("S.O. Compatible:"),
            );

        for (idx, &(pid, label)) in PLATFORMS.iter().enumerate() {
            let active = self.selected_platform == pid;
            let e = view.clone();
            plat_row = plat_row.child(
                ui::pill_chip(format!("plat-pill-{idx}"), p, active, label).on_click(
                    move |_, _, cx| {
                        e.update(cx, |this, cx| {
                            this.selected_platform = pid.to_string();
                            cx.notify();
                        });
                    },
                ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .flex_wrap()
                    .child(cat_row)
                    .child(div().w(px(240.0)).child(Input::new(&self.search_input))),
            )
            .child(plat_row)
    }

    fn render_catalog_grid(
        &self,
        p: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let filtered = self.filtered_apps();
        let view = cx.entity().clone();

        if filtered.is_empty() {
            let reset_entity = view;
            return ui::section_card(p)
                .items_center()
                .py(px(32.0))
                .child(
                    Icon::new(IconName::Search)
                        .size(px(28.0))
                        .text_color(theme::hex(p.muted)),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("No se encontraron aplicaciones"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child("Prueba seleccionando otro S.O. o cambiando la categoría activa."),
                )
                .child(
                    ui::secondary_btn("empty-reset-btn", p, "Restablecer Filtros").on_click(
                        move |_, window, cx| {
                            reset_entity.update(cx, |this, cx| {
                                this.selected_platform = "windows".into();
                                this.selected_category = "Aplicaciones".into();
                                this.search_query.clear();
                                this.search_input.update(cx, |s, cx| s.set_value("", window, cx));
                                cx.notify();
                            });
                        },
                    ),
                );
        }

        let cols = Self::grid_columns(f32::from(window.viewport_size().width));
        let mut grid = div().flex().flex_col().gap(px(12.0));

        for chunk in filtered.chunks(cols) {
            let mut row = div().flex().items_stretch().gap(px(12.0));
            for app in chunk {
                row = row.child(self.render_app_card(app, p, cx));
            }
            for _ in chunk.len()..cols {
                row = row.child(div().flex_1());
            }
            grid = grid.child(row);
        }

        grid
    }

    fn render_app_card(
        &self,
        app: &AppTarget,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let view = cx.entity().clone();
        let is_rec = self
            .classification
            .as_ref()
            .is_some_and(|c| c.recommended_app_id == app.id);
        let upcoming = is_upcoming_status(&app.status);
        let accent = theme::parse_hex_color(&app.accent_color).unwrap_or(p.accent);
        let connection = self.app_connections.get(&app.id);

        let platform_badge = if app.is_web_app {
            ("WEB", p.info)
        } else if app.platforms.iter().any(|pl| pl == "android")
            && app.platforms.iter().any(|pl| pl == "windows")
        {
            ("HÍBRIDO", p.accent_foreground)
        } else if app.platforms.iter().any(|pl| pl == "android") {
            ("ANDROID", p.success)
        } else {
            ("PC SOLO", p.muted)
        };

        let status_badge = match app.status.as_str() {
            "BETA" => Some(("BETA", p.info)),
            "EXPERIMENTAL" => Some(("EXPERIMENTAL", p.warning)),
            "PROXIMAMENTE" => Some(("PRÓXIMAMENTE", p.muted)),
            "INTERNO" => Some(("PRÓXIMAMENTE", p.muted)),
            _ => None,
        };

        let icon_el = if !app.icon_path.is_empty() {
            img(app.icon_path.clone())
                .size(px(42.0))
                .rounded(px(10.0))
                .into_any_element()
        } else {
            let initial = app.name.chars().next().unwrap_or('S').to_string();
            div()
                .size(px(42.0))
                .rounded(px(10.0))
                .bg(theme::hexa(accent, 0.18))
                .border_1()
                .border_color(theme::hexa(accent, 0.5))
                .flex()
                .items_center()
                .justify_center()
                .text_base()
                .font_weight(FontWeight::BOLD)
                .text_color(theme::hex(p.foreground))
                .child(initial)
                .into_any_element()
        };

        let mut badges = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(4.0))
            .flex_wrap()
            .child(ui::badge_chip(
                platform_badge.0,
                platform_badge.1,
                platform_badge.1,
                None,
            ));

        if let Some((label, color)) = status_badge {
            badges = badges.child(ui::badge_chip(label, color, color, None));
        }

        if let Some(conn) = connection.filter(|c| c.connected) {
            let label = if conn.mcp_tools { "MCP" } else { "EN LÍNEA" };
            let color = if conn.mcp_tools {
                p.accent_foreground
            } else {
                p.success
            };
            badges = badges.child(ui::badge_chip(label, color, color, Some(color)));
        }

        let mut platforms_label = Vec::new();
        if app.platforms.iter().any(|x| x == "windows") {
            platforms_label.push("Win");
        }
        if app.platforms.iter().any(|x| x == "android") {
            platforms_label.push("Android");
        }
        if app.platforms.iter().any(|x| x == "linux") {
            platforms_label.push("Linux");
        }
        if app.platforms.iter().any(|x| x == "web") {
            platforms_label.push("Web");
        }

        let action_label = self.card_action_label(app);
        let app_id_card = app.id.clone();
        let app_id_btn = app.id.clone();
        let btn_entity = view.clone();

        let mut card = div()
            .id(format!("app-card-{}", app.id))
            .flex_1()
            .min_w_0()
            .p(px(14.0))
            .rounded(px(14.0))
            .bg(theme::hex(if is_rec { p.selection } else { p.surface }))
            .border_1()
            .border_color(theme::hex(if is_rec {
                p.accent_foreground
            } else {
                p.border_subtle
            }))
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(10.0))
            .when(!upcoming, |el| {
                el.cursor_pointer()
                    .hover(move |s| {
                        s.bg(theme::hex(p.surface_hover))
                            .border_color(theme::hex(p.control_border))
                    })
                    .on_click(move |_, window, cx| {
                        let id = app_id_card.clone();
                        view.update(cx, |this, cx| this.dispatch(Some(id), window, cx));
                    })
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .justify_between()
                            .gap(px(8.0))
                            .child(icon_el)
                            .child(badges),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::hex(p.foreground))
                            .child(app.name.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::hex(p.muted))
                            .child(app.description.clone()),
                    ),
            )
            .child(
                div()
                    .pt(px(4.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::hex(p.muted))
                            .child(platforms_label.join(" · ")),
                    )
                    .child(if upcoming {
                        div()
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(8.0))
                            .bg(theme::hex(p.disabled_surface))
                            .text_color(theme::hex(p.disabled_foreground))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .child(action_label)
                            .into_any_element()
                    } else {
                        ui::secondary_btn(format!("card-btn-{}", app.id), p, action_label)
                            .px(px(10.0))
                            .py(px(5.0))
                            .text_xs()
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                let id = app_id_btn.clone();
                                btn_entity.update(cx, |this, cx| {
                                    this.dispatch(Some(id), window, cx);
                                });
                            })
                            .into_any_element()
                    }),
            );

        if upcoming {
            card = card.opacity(0.78);
        }
        card
    }
}

impl Render for SynapseApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.current_palette(window);
        let view = cx.entity().clone();

        let mut root = div()
            .id("synapse-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(theme::hex(p.background))
            .text_color(theme::hex(p.foreground))
            .flex()
            .flex_col()
            .relative()
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    view.update(cx, |this, cx| {
                        if this.show_update_modal {
                            this.show_update_modal = false;
                            cx.notify();
                        } else if this.mcp.open {
                            this.mcp.open = false;
                            cx.notify();
                        } else if this.settings.open {
                            this.settings.open = false;
                            cx.notify();
                        }
                    });
                }
            })
            .child(self.render_header(p, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .overflow_y_scrollbar()
                    .child(self.render_dispatch_card(p, cx))
                    .child(self.render_toolbar(p, cx))
                    .child(self.render_catalog_grid(p, window, cx)),
            );

        if let Some((toast_text, tone)) = &self.toast {
            root = root.child(
                div()
                    .absolute()
                    .top(px(16.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .px(px(20.0))
                    .child(
                        div()
                            .max_w(px(520.0))
                            .shadow_lg()
                            .child(ui::status_banner(p, *tone, toast_text.clone())),
                    ),
            );
        }

        if self.mcp.open {
            root = root.child(mcp_modal::render(self, p, cx));
        }

        if self.settings.open {
            root = root.child(settings_modal::render(self, p, window, cx));
        }

        if self.show_update_modal {
            if let Some(upd) = &self.pending_update {
                root = root.child(update_modal::render(upd, p, cx));
            }
        }

        root
    }
}
