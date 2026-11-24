//! Vista principal y controlador de estado de Synapse en GPUI.

use super::app::{SynapseApp, UpdateCheckStatus};
use crate::features::catalog::{self, is_upcoming_status};
use crate::features::mcp;
use crate::features::peer;
use crate::features::updates;
use crate::ui::StatusTone;
use crate::ui::modals::settings::PingStatus;
use gpui_kit::{Context, Image, ImageFormat, Window};
use std::time::Duration;

impl SynapseApp {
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

    pub(crate) fn check_updates_silent(&mut self, cx: &mut Context<Self>) {
        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let res = runtime.spawn(updates::check_for_updates()).await;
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
            let res = runtime.spawn(updates::check_for_updates()).await;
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

}
