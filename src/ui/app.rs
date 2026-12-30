//! Vista principal y controlador de estado de Synapse en GPUI.

use crate::features::catalog::{self, AppConnection, AppTarget, ClassificationResult, DeviceNode};
use crate::features::peer;
use crate::features::screen;
use crate::features::updates::UpdateCheckResult;
use crate::platform::config::{Preferences, ThemeFamily, ThemeMode};
use crate::platform::{self, TrayAction, TrayHandle};
use crate::ui::modals::about_modal::{self, AboutModalState};
use crate::ui::modals::mcp_modal::McpModalState;
use crate::ui::modals::screen_modal::ScreenModalState;
use crate::ui::modals::settings::{self, SettingsModalState};
use crate::ui::theme::{self, Palette};
use crate::ui::{self, StatusTone, modals::update_modal};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::{
    AnyWindowHandle, AppContext, Context, Entity, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Styled, Window, div, px,
};
use std::collections::HashMap;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum AppPage {
    #[default]
    Home,
    Apps,
    Settings,
}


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
    pub page: AppPage,
    pub selected_home_device: Option<String>,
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
    pub screen: ScreenModalState,
    pub about: AboutModalState,
    pub settings: SettingsModalState,
    pub modal_backdrop: Option<std::sync::Arc<gpui_kit::RenderImage>>,
    pub tray: Option<TrayHandle>,
    pub hwnd: isize,
    pub main_window: AnyWindowHandle,
    pub focus_handle: FocusHandle,
    pub(crate) toast_nonce: u64,
    pub(crate) status_nonce: u64,
    pub(crate) _subscriptions: Vec<gpui_kit::Subscription>,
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
        screen::clipboard::set_enabled(prefs.clipboard_sync);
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
        let screen_state = ScreenModalState::new(&prefs.last_adb_wifi_addr, window, cx);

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
            page: AppPage::Home,
            selected_home_device: None,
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
            screen: screen_state,
            about: AboutModalState::default(),
            settings,
            modal_backdrop: None,
            tray,
            hwnd,
            main_window: window.window_handle(),
            focus_handle: cx.focus_handle(),
            toast_nonce: 0,
            status_nonce: 0,
            _subscriptions: subscriptions,
        };

        app.start_background_loops(is_dev, window, cx);
        app.check_updates_silent(cx);
        app.refresh_app_connections(cx);
        app.refresh_screen_devices(cx);
        app
    }

    fn start_background_loops(&self, is_dev: bool, window: &mut Window, cx: &mut Context<Self>) {
        // Sondeo de bandeja del sistema (150ms) con reintento de registro si explorer.exe aún inicia.
        cx.spawn_in(window, async move |this, cx| {
            let mut tray_retry_ticks: u32 = 0;
            let mut tray_attempts: u8 = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let keep = this
                    .update_in(cx, |this, _window, cx| {
                        if this.tray.is_none() && tray_attempts < 15 {
                            tray_retry_ticks = tray_retry_ticks.saturating_add(1);
                            if tray_retry_ticks >= 14 {
                                tray_retry_ticks = 0;
                                tray_attempts = tray_attempts.saturating_add(1);
                                this.tray = platform::create_tray(
                                    is_dev,
                                    include_bytes!("../../assets/branding/icons/tray-icon.png"),
                                )
                                .ok();
                            }
                        }
                        if let Some(tray) = &this.tray {
                            if let Some(action) = platform::poll_tray_action(tray) {
                                match action {
                                    TrayAction::Show => {
                                        platform::focus_gpui_window(this.main_window, this.hwnd, cx);
                                    }
                                    TrayAction::OpenSettings => {
                                        this.about.open = false;
                                        this.page = AppPage::Settings;
                                        this.refresh_gallery_state(cx);
                                        this.refresh_screen_devices(cx);
                                        platform::focus_gpui_window(this.main_window, this.hwnd, cx);
                                        cx.notify();
                                    }
                                    TrayAction::Quit => {
                                        screen::stop_all_mirrors();
                                        screen::webcam::stop_active_webcam_stream();
                                        screen::host::stop_host_stream(
                                            this.screen.toolchain.adb_path.as_deref(),
                                        );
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

        // Refresco ligero de vista previa de cámara web (~120 ms cuando está activa, 0% en reposo)
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let active_cam = screen::webcam::is_webcam_active();
                let interval = if active_cam {
                    Duration::from_millis(33)
                } else {
                    Duration::from_millis(800)
                };
                cx.background_executor().timer(interval).await;
                let ok = this
                    .update_in(cx, |this, window, cx| {
                        let cam_state = screen::webcam::webcam_stream_state();
                        let mut changed = false;
                        if cam_state != this.screen.webcam_state {
                            this.screen.webcam_state = cam_state.clone();
                            changed = true;
                        }
                        if cam_state.active {
                            let last_gen =
                                this.screen.webcam_preview.as_ref().map(|(g, _)| *g).unwrap_or(0);
                            if let Some(frame) = screen::webcam::latest_preview_frame(last_gen) {
                                if let Some(rgba) = image::RgbaImage::from_raw(
                                    frame.width,
                                    frame.height,
                                    (*frame.bgra).clone(),
                                ) {
                                    let render_img = std::sync::Arc::new(
                                        gpui_kit::RenderImage::new(vec![image::Frame::new(rgba)]),
                                    );
                                    if let Some((_, old)) =
                                        this.screen.webcam_preview.replace((frame.generation, render_img))
                                    {
                                        cx.drop_image(old, Some(window));
                                    }
                                    changed = true;
                                }
                            }
                        } else if let Some((_, old)) = this.screen.webcam_preview.take() {
                            cx.drop_image(old, Some(window));
                            changed = true;
                        }
                        if changed {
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
                            let status = peer::status();
                            if status["connected"].as_bool().unwrap_or(false) {
                                this.settings.qr_connected_device =
                                    status["device_name"].as_str().map(str::to_string);
                            }
                            cx.notify();
                        }
                        if tick % 20 == 0 {
                            this.refresh_app_connections(cx);
                        }
                        if tick % 2 == 0 {
                            let live = screen::active_sessions();
                            let host = screen::host::host_stream_state();
                            let mic = screen::mic::mic_stream_state();
                            let clip = screen::clipboard::clipboard_sync_state();
                            if live != this.screen.active_sessions
                                || host != this.screen.host_state
                                || mic != this.screen.mic_state
                                || clip != this.screen.clipboard_state
                            {
                                this.screen.active_sessions = live;
                                this.screen.host_state = host;
                                this.screen.mic_state = mic;
                                this.screen.clipboard_state = clip;
                                cx.notify();
                            }
                        }
                        if this.page == AppPage::Settings
                            && (this.settings.qr_code.is_some() || this.settings.qr_image.is_some())
                        {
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

    pub fn toggle_clipboard_sync(&mut self, enable: bool, cx: &mut Context<Self>) {
        self.prefs.clipboard_sync = enable;
        let _ = self.prefs.save();
        screen::clipboard::set_enabled(enable);
        self.screen.clipboard_state = screen::clipboard::clipboard_sync_state();
        self.show_toast(
            if enable {
                "Portapapeles universal activado (PC ↔ teléfono)."
            } else {
                "Portapapeles universal pausado."
            },
            StatusTone::Info,
            cx,
        );
        cx.notify();
    }

    pub(crate) fn show_toast(&mut self, msg: impl Into<String>, tone: StatusTone, cx: &mut Context<Self>) {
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

    pub(crate) fn set_status(&mut self, msg: impl Into<String>, tone: StatusTone, cx: &mut Context<Self>) {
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

    pub fn has_modal_open(&self) -> bool {
        self.about.open || self.show_update_modal
    }

    pub fn capture_modal_backdrop_if_opening(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_modal_open() {
            return;
        }
        if let Some(old) = self.modal_backdrop.take() {
            cx.drop_image(old, Some(window));
        }
        self.modal_backdrop = crate::platform::modal_backdrop::capture(window);
    }

    pub fn drop_backdrop_if_all_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_modal_open() {
            if let Some(backdrop) = self.modal_backdrop.take() {
                cx.drop_image(backdrop, Some(window));
            }
        }
    }

    pub fn close_about_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.about.open = false;
        self.about.license_expanded = false;
        self.drop_backdrop_if_all_closed(window, cx);
        cx.notify();
    }

    pub fn close_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.open = false;
        self.drop_backdrop_if_all_closed(window, cx);
        cx.notify();
    }

    pub fn close_mcp_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mcp.open = false;
        self.drop_backdrop_if_all_closed(window, cx);
        cx.notify();
    }

    pub fn close_update_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_update_modal = false;
        self.drop_backdrop_if_all_closed(window, cx);
        cx.notify();
    }

}

impl Render for SynapseApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.current_palette(window);
        let view = cx.entity().clone();

        let main_viewport = match self.page {
            AppPage::Apps => div()
                .id("synapse-apps-viewport")
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .child(
                    // Barra superior fija: no se desplaza; las aplicaciones hacen scroll por debajo.
                    div()
                        .flex_none()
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
                                        .child("Apps y Sinergias"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme::hex(p.muted))
                                        .child("Enruta enlaces, archivos o abre aplicaciones del ecosistema."),
                                ),
                        )
                        .child(self.render_dispatch_card(p, cx))
                        .child(self.render_toolbar(p, cx)),
                )
                .child(
                    div()
                        .id("synapse-apps-scroll")
                        .flex_1()
                        .min_h_0()
                        .px(px(24.0))
                        .py(px(16.0))
                        .overflow_y_scrollbar()
                        .child(self.render_catalog_grid(p, window, cx)),
                )
                .into_any_element(),
            AppPage::Home => div()
                .id("synapse-main-viewport")
                .flex_1()
                .min_w_0()
                .h_full()
                .child(self.render_home_page(p, cx))
                .into_any_element(),
            AppPage::Settings => div()
                .id("synapse-settings-viewport")
                .flex_1()
                .min_w_0()
                .h_full()
                .child(settings::render_page(self, p, window, cx))
                .into_any_element(),
        };

        let mut root = div()
            .id("synapse-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(theme::hex(p.background))
            .text_color(theme::hex(p.foreground))
            .flex()
            .flex_row()
            .relative()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    view.update(cx, |this, cx| {
                        if this.show_update_modal {
                            this.close_update_modal(window, cx);
                        } else if this.about.open {
                            this.close_about_modal(window, cx);
                        }
                    });
                }
            })
            .child(self.render_sidebar(p, cx))
            .child(main_viewport);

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

        if self.about.open {
            root = root.child(about_modal::render(self, p, window, cx));
        }

        if self.show_update_modal {
            if let Some(upd) = &self.pending_update {
                root = root.child(update_modal::render(
                    upd,
                    self.modal_backdrop.as_ref(),
                    p,
                    window,
                    cx,
                ));
            }
        }

        root
    }
}
