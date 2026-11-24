//! Despacho local y hacia dispositivos LAN del catálogo del ecosistema.

use super::{AppTarget, DeviceNode, app_catalog, is_upcoming_status};
use crate::features::mcp;
use crate::platform;

fn is_local_machine(device: &mcp::devices::Device) -> bool {
    if device.address == "127.0.0.1" || device.address == "localhost" || device.address == "::1" {
        return true;
    }
    if let Ok(comp) = std::env::var("COMPUTERNAME") {
        if !comp.trim().is_empty() && device.device_name.eq_ignore_ascii_case(comp.trim()) {
            return true;
        }
    }
    if let Ok(hostname) = std::env::var("HOSTNAME") {
        if !hostname.trim().is_empty() && device.device_name.eq_ignore_ascii_case(hostname.trim()) {
            return true;
        }
    }
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        for target in ["1.1.1.1:80", "8.8.8.8:80", "192.168.1.1:80", "10.0.0.1:80"] {
            if socket.connect(target).is_ok() {
                if let Ok(addr) = socket.local_addr() {
                    if addr.ip().to_string() == device.address {
                        return true;
                    }
                }
                break;
            }
        }
    }
    false
}

pub fn get_paired_devices() -> Vec<DeviceNode> {
    let mut devices = vec![DeviceNode {
        id: "local_pc".into(),
        name: "Este equipo".into(),
        device_type: "desktop".into(),
        ip: "127.0.0.1".into(),
        is_local: true,
        os: "windows".into(),
    }];

    for device in mcp::devices::list() {
        if is_local_machine(&device) {
            continue;
        }

        devices.push(DeviceNode {
            id: device.device_id,
            name: format!("{} ({})", device.device_name, device.target_app),
            device_type: device.device_type,
            ip: device.address,
            is_local: false,
            os: device.os.to_lowercase(),
        });
    }

    devices
}

/// Despacha localmente en escritorio (abre URL/URI o reintenta vía endpoint local `/synapse`).
pub async fn dispatch_locally_desktop(
    target_app: &AppTarget,
    content: &str,
) -> Result<String, String> {
    if target_app.is_web_app {
        let url = target_app
            .web_url
            .as_deref()
            .unwrap_or(&target_app.uri_scheme);
        platform::open_url_or_uri(url)
            .map_err(|e| format!("Error al abrir portal web: {e}"))?;
        return Ok(format!(
            "Orden entregada al navegador para {} ({url})",
            target_app.name
        ));
    }

    let uri = if target_app.uri_scheme.ends_with('=') {
        if content.trim().is_empty() {
            if let Some(base) = target_app.uri_scheme.split('?').next() {
                base.to_string()
            } else {
                target_app.uri_scheme.clone()
            }
        } else {
            format!("{}{}", target_app.uri_scheme, urlencoding::encode(content))
        }
    } else {
        target_app.uri_scheme.clone()
    };

    match platform::open_url_or_uri(&uri) {
        Ok(()) => Ok(format!("Orden entregada a {} ({uri})", target_app.name)),
        Err(err) => {
            if target_app.port == 0 {
                return Err(format!(
                    "No se pudo abrir {}. Asegúrate de tener la app instalada ({err})",
                    target_app.name
                ));
            }
            let client = reqwest::Client::new();
            let endpoint = format!("http://127.0.0.1:{}/synapse", target_app.port);
            let payload = serde_json::json!({
                "action": if content.trim().is_empty() { "focus" } else { "download" },
                "url": content,
                "timestamp": 20260910
            });

            match client.post(&endpoint).json(&payload).send().await {
                Ok(resp) if resp.status().is_success() => Ok(format!(
                    "Orden entregada a {} por su endpoint local ({endpoint})",
                    target_app.name
                )),
                _ => Err(format!(
                    "No se pudo abrir {}. Asegúrate de tener la app instalada ({err})",
                    target_app.name
                )),
            }
        }
    }
}

pub async fn dispatch_content(
    app_id: &str,
    content: &str,
    target_device_id: Option<&str>,
) -> Result<String, String> {
    let apps = app_catalog();
    let target_app = apps
        .into_iter()
        .find(|a| a.id == app_id)
        .ok_or_else(|| "Aplicación no encontrada".to_string())?;

    if is_upcoming_status(&target_app.status) {
        return Err(if target_app.status == "INTERNO" {
            format!(
                "{} está en desarrollo interno y todavía no es pública.",
                target_app.name
            )
        } else {
            format!(
                "{} estará disponible próximamente en el ecosistema.",
                target_app.name
            )
        });
    }

    let dev_id = target_device_id.unwrap_or("local_pc");
    if dev_id == "local_pc" {
        return dispatch_locally_desktop(&target_app, content).await;
    }

    if target_app.id != "lienzo" {
        return Err(format!(
            "«{}» no admite órdenes remotas desde el PC: Android no permite abrir apps de otro dispositivo y no existe un contrato de apertura. Ábrela en el teléfono.",
            target_app.name
        ));
    }

    let device = mcp::devices::find(dev_id).ok_or_else(|| {
        format!("El destino {dev_id} ya no está anunciado en la red local; el descubrimiento se actualiza cada minuto")
    })?;
    if device.target_app != "supergallery" {
        return Err(format!(
            "El dispositivo elegido ({}) no es Super Galería; no se envió nada",
            device.device_name
        ));
    }

    let configured = mcp::gallery::configured_url().ok_or_else(|| {
        "Super Galería no está conectada desde este PC. Conéctala con su código temporal en Ajustes → Conexiones.".to_string()
    })?;
    let configured = mcp::gallery::validate_url(&configured)?;
    if configured.host_str() != Some(device.address.as_str()) {
        return Err(format!(
            "El dispositivo elegido ({}) no coincide con la Super Galería conectada ({}). Elige el destino correcto o vuelve a conectarla.",
            device.device_name,
            configured.host_str().unwrap_or("desconocido")
        ));
    }

    let path = std::path::Path::new(content.trim());
    if content.trim().is_empty() || !path.is_absolute() {
        return Err(
            "Android no permite abrir una app del teléfono desde el PC. Para enviar algo a Super Galería, elige un archivo con ruta absoluta.".into(),
        );
    }

    let result = mcp::gallery::send(content).await?;
    Ok(format!(
        "Archivo recibido por Super Galería ({} bytes, SHA-256 {}). La apertura remota de la app no es una operación soportada por Android.",
        result["bytes"], result["sha256"]
    ))
}
