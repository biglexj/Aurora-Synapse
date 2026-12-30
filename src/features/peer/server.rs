//! Receptor HTTP LAN de Synapse y respuestas para dispositivos emparejados.

use super::pairing::{authorize, claim, claim_code, digest, linked_remaining, pc_name, state};
use super::router::{
    CANONICAL_DISPATCH_ROUTE, LanDecision, LanRequest, LanRoute, PAIRED_PROTOCOL, decide,
    is_legacy_dispatch_route,
};
use serde_json::{Value, json};
use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

/// Futuro que resuelve la orden de una app ya identificada.
///
/// El receptor no conoce las apps: recibe la orden y devuelve el mensaje real
/// de la capa que sí las conoce. Así el mismo receptor sirve en pruebas con un
/// despachador falso, sin ejecutar nada del ecosistema.
pub type DispatchFuture = Pin<Box<dyn Future<Output = Result<String, String>> + Send>>;
pub type Dispatcher = Arc<dyn Fn(&str, &str) -> DispatchFuture + Send + Sync>;
pub(super) type GalleryPairFuture = Pin<Box<dyn Future<Output = Result<Value, String>> + Send>>;
pub(super) type GalleryPairer = Arc<dyn Fn(&str, &str) -> GalleryPairFuture + Send + Sync>;

pub async fn read_request(socket: &mut tokio::net::TcpStream) -> Result<String, String> {
    use tokio::io::AsyncReadExt;
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let count = socket.read(&mut chunk).await.map_err(|e| e.to_string())?;
            if count == 0 {
                return Err("Solicitud incompleta".into());
            }
            bytes.extend_from_slice(&chunk[..count]);
            if bytes.len() > 65536 {
                return Err("Solicitud demasiado grande".into());
            }
            if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                let headers =
                    std::str::from_utf8(&bytes[..end]).map_err(|_| "Cabeceras inválidas")?;
                let mut length = None;
                for line in headers.lines().skip(1) {
                    if let Some((key, value)) = line.split_once(':') {
                        if key.eq_ignore_ascii_case("transfer-encoding") {
                            return Err("Codificación no admitida".into());
                        }
                        if key.eq_ignore_ascii_case("content-length") {
                            if length.is_some() {
                                return Err("Tamaño duplicado".into());
                            }
                            length =
                                Some(value.trim().parse::<usize>().map_err(|_| "Tamaño inválido")?);
                        }
                    }
                }
                let total = (end + 4)
                    .checked_add(length.unwrap_or(0))
                    .filter(|n| *n <= 65536)
                    .ok_or("Solicitud demasiado grande")?;
                if bytes.len() >= total {
                    return String::from_utf8(bytes[..total].to_vec())
                        .map_err(|_| "Solicitud inválida".into());
                }
            }
        }
    })
    .await
    .map_err(|_| "Solicitud caducada")?
}

pub(super) async fn pair_gallery_from_invitation(
    peer: std::net::IpAddr,
    payload: Value,
    pairer: &GalleryPairer,
) -> Result<Value, String> {
    let fields = payload.as_object().ok_or("Solicitud inválida")?;
    if fields.len() != 3
        || !fields
            .keys()
            .all(|key| matches!(key.as_str(), "ticket" | "device_name" | "code"))
    {
        return Err("Solicitud de galería inválida".into());
    }
    let code = payload["code"].as_str().unwrap_or("");
    if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("Código de galería inválido".into());
    }
    if !crate::features::mcp::devices::local_address(peer) {
        return Err("El teléfono debe estar en la red local".into());
    }
    let claimed = claim(
        payload["ticket"].as_str().unwrap_or(""),
        payload["device_name"].as_str().unwrap_or(""),
    )?;
    let token = claimed["token"]
        .as_str()
        .ok_or("No se pudo autorizar el teléfono")?;
    // El QR solo permite volver al mismo teléfono y al puerto conocido de Super Galería.
    let address = format!("http://{}", std::net::SocketAddr::new(peer, 49288));
    match pairer(&address, code).await {
        Ok(result) if result["paired"] == true => {
            if !authorize(Some(&format!("Bearer {token}"))) {
                return Err("La conexión caducó".into());
            }
            Ok(json!({"success": true, "gallery_paired": true, "pc_name": pc_name()}))
        }
        result => {
            if let Ok(mut state) = state().lock() {
                state.peers.remove(&digest(token));
            }
            Err(result
                .err()
                .unwrap_or_else(|| "Super Galería no confirmó la autorización".into()))
        }
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Response",
    }
}

fn split_request(request: &str) -> (&str, &str, &str, &str) {
    let (head, body) = request.split_once("\r\n\r\n").unwrap_or((request, ""));
    let mut parts = head.lines().next().unwrap_or("").split_whitespace();
    (
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
        head,
        body,
    )
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines()
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim())
}

pub(super) fn status_body() -> Value {
    json!({
        "status": "online",
        "app": "Synapse",
        "pc_name": pc_name(),
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": "synapse-v1",
        "paired_protocol": PAIRED_PROTOCOL,
        "gallery_qr_pairing": true
    })
}

fn paired_status_body() -> Value {
    let mirror_active = !crate::features::screen::active_sessions().is_empty();
    json!({
        "success": true,
        "pc_name": pc_name(),
        "linked": true,
        "expires_in": linked_remaining(),
        "protocol": PAIRED_PROTOCOL,
        "mirror_active": mirror_active
    })
}

async fn handle_paired_mirror(peer_ip: std::net::IpAddr, body: &str) -> Value {
    let action = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["action"].as_str().map(str::to_string))
        .unwrap_or_else(|| "toggle".to_string());

    tokio::task::spawn_blocking(move || {
        use crate::features::screen::{self, TransportKind};
        let active = !screen::active_sessions().is_empty();
        if action == "stop" || (action == "toggle" && active) {
            screen::stop_all_mirrors();
            return json!({
                "success": true,
                "active": false,
                "message": "Reflejo detenido en el PC."
            });
        }

        let toolchain = screen::detect_toolchain();
        let Some(scrcpy_path) = toolchain.scrcpy_path else {
            return json!({
                "success": false,
                "active": false,
                "error": "scrcpy no está disponible en este PC."
            });
        };
        let Some(adb_path) = toolchain.adb_path else {
            return json!({
                "success": false,
                "active": false,
                "error": "ADB no está disponible en este PC."
            });
        };

        let peer_prefix = format!("{peer_ip}:");
        let mut devices = screen::adb::list_devices(&adb_path).unwrap_or_default();
        let pick = |list: &[screen::AdbDevice]| {
            list.iter()
                .find(|d| d.is_ready() && d.serial.starts_with(&peer_prefix))
                .or_else(|| list.iter().find(|d| d.is_ready() && d.transport == TransportKind::Usb))
                .or_else(|| list.iter().find(|d| d.is_ready()))
                .cloned()
        };

        let mut target = pick(&devices);
        if target.is_none() {
            let _ = screen::adb::connect_wifi(&adb_path, &format!("{peer_ip}:5555"));
            devices = screen::adb::list_devices(&adb_path).unwrap_or_default();
            target = pick(&devices);
        }
        if target.is_none() {
            let _ = screen::adb::discover_and_connect_lan(&adb_path);
            devices = screen::adb::list_devices(&adb_path).unwrap_or_default();
            target = pick(&devices);
        }

        let Some(device) = target else {
            return json!({
                "success": false,
                "active": false,
                "error": "No se detectó un dispositivo Android listo por USB o ADB Wi-Fi. Configúralo una vez en Ajustes → Conexiones del PC."
            });
        };

        let opts = crate::platform::config::Preferences::load().mirror;
        match screen::start_mirror(&scrcpy_path, Some(&adb_path), &device, &opts) {
            Ok(session) => json!({
                "success": true,
                "active": true,
                "device": session.device_label,
                "message": format!("Clonando {} en el PC.", session.device_label)
            }),
            Err(error) => json!({
                "success": false,
                "active": false,
                "error": error
            }),
        }
    })
    .await
    .unwrap_or_else(|e| json!({
        "success": false,
        "active": false,
        "error": format!("No se pudo lanzar el reflejo: {e}")
    }))
}

fn dispatch_arguments(body: &str) -> Result<(String, String), String> {
    let payload: Value = serde_json::from_str(body).map_err(|_| "Solicitud inválida".to_string())?;
    // `app`/`url` son los alias que aceptaba el receptor heredado: un cliente
    // existente con credencial sigue funcionando sin cambiar su cuerpo.
    let app_id = payload["app_id"]
        .as_str()
        .or_else(|| payload["app"].as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if app_id.is_empty()
        || app_id.len() > 64
        || !app_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Falta app_id o no es un identificador válido".into());
    }
    let content = payload["content"]
        .as_str()
        .or_else(|| payload["url"].as_str())
        .unwrap_or("")
        .to_string();
    if content.len() > 8192 {
        return Err("El contenido supera el máximo del canal emparejado".into());
    }
    Ok((app_id, content))
}

/// Resultado de una orden hacia una app del PC.
///
/// `accepted` significa que el PC recibió la orden y la entregó al sistema; no
/// acredita que la ventana de la app esté visible (`verified: false`). Un fallo
/// de la app se devuelve como resultado de la orden, no como fallo de red.
fn dispatch_body(app_id: &str, legacy: bool, result: Result<String, String>) -> Value {
    match result {
        Ok(message) => json!({
            "success": true, "status": "ok", "message": message, "app_id": app_id,
            "delivery": "accepted", "verified": false,
            "canonical_route": CANONICAL_DISPATCH_ROUTE, "deprecated": legacy,
        }),
        Err(error) => json!({
            "success": false, "status": "error", "message": error, "app_id": app_id,
            "delivery": "rejected", "verified": false,
            "canonical_route": CANONICAL_DISPATCH_ROUTE, "deprecated": legacy,
        }),
    }
}

async fn respond_text(
    socket: &mut tokio::net::TcpStream,
    status: u16,
    content_type: &str,
    body: &str,
    cors: bool,
) {
    use tokio::io::AsyncWriteExt;
    let cors = if cors {
        "Access-Control-Allow-Origin: *\r\n"
    } else {
        ""
    };
    let response = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{cors}Connection: close\r\n\r\n{body}",
        reason(status),
        body.len()
    );
    let _ = socket.write_all(response.as_bytes()).await;
}

async fn respond_bytes(
    socket: &mut tokio::net::TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) {
    use tokio::io::AsyncWriteExt;
    let header = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        reason(status),
        body.len()
    );
    let _ = socket.write_all(header.as_bytes()).await;
    let _ = socket.write_all(body).await;
}

fn load_desktop_wallpaper_png() -> Option<Vec<u8>> {
    use std::sync::{Mutex, OnceLock};
    use std::time::SystemTime;

    static CACHE: OnceLock<Mutex<Option<(SystemTime, Vec<u8>)>>> = OnceLock::new();

    let path = {
        #[cfg(windows)]
        {
            std::env::var_os("APPDATA").map(|a| {
                std::path::PathBuf::from(a)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Themes")
                    .join("TranscodedWallpaper")
            })
        }
        #[cfg(not(windows))]
        {
            None::<std::path::PathBuf>
        }
    }?;

    let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((cached_time, bytes)) = guard.as_ref() {
            if *cached_time == modified {
                return Some(bytes.clone());
            }
        }
    }

    let raw = std::fs::read(&path).ok()?;
    let img = image::load_from_memory(&raw).ok()?;
    let thumb = img.resize_to_fill(360, 202, image::imageops::FilterType::Triangle);
    let mut out = std::io::Cursor::new(Vec::new());
    thumb.write_to(&mut out, image::ImageFormat::Png).ok()?;
    let png = out.into_inner();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((modified, png.clone()));
    }
    Some(png)
}

async fn respond_json(
    socket: &mut tokio::net::TcpStream,
    status: u16,
    body: Value,
    cors: bool,
) {
    respond_text(socket, status, "application/json", &body.to_string(), cors).await;
}

/// Sondeo CORS sin efectos. Conserva el contrato que ya usaban los clientes.
async fn respond_options(socket: &mut tokio::net::TcpStream) {
    use tokio::io::AsyncWriteExt;
    let response = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, *\r\nContent-Length: 0\r\n\r\n";
    let _ = socket.write_all(response.as_bytes()).await;
}

/// Atiende el receptor LAN de Synapse.
///
/// Cada conexión se decide con [`decide`] y se ejecuta una sola vez. No hay
/// reintentos ni rutas alternativas: una orden autorizada produce exactamente
/// una llamada al despachador y un rechazo no produce ninguna.
pub async fn serve(listener: tokio::net::TcpListener, dispatch: Dispatcher) {
    let pairer: GalleryPairer = Arc::new(|address, code| {
        let (address, code) = (address.to_owned(), code.to_owned());
        Box::pin(async move { crate::features::mcp::gallery::pair(&address, &code).await })
    });
    serve_with_gallery(listener, dispatch, pairer).await;
}

pub(super) async fn serve_with_gallery(
    listener: tokio::net::TcpListener,
    dispatch: Dispatcher,
    pairer: GalleryPairer,
) {
    while let Ok((mut socket, address)) = listener.accept().await {
        let dispatch = Arc::clone(&dispatch);
        let pairer = Arc::clone(&pairer);
        tokio::spawn(async move {
            let Ok(request) = read_request(&mut socket).await else {
                return;
            };
            let (method, path, head, body) = split_request(&request);
            let decision = decide(LanRequest {
                method,
                path,
                origin: header(head, "origin"),
                local_peer: crate::features::mcp::devices::local_address(address.ip()),
                authorization: header(head, "authorization"),
            });
            match decision {
                LanDecision::Reject { status, body } => {
                    respond_json(&mut socket, status, body, false).await
                }
                LanDecision::Allow(LanRoute::Options) => respond_options(&mut socket).await,
                LanDecision::Allow(LanRoute::Status) => {
                    respond_json(&mut socket, 200, status_body(), true).await
                }
                LanDecision::Allow(LanRoute::PairClaim) => {
                    let result = serde_json::from_str::<Value>(body)
                        .map_err(|_| "Solicitud inválida".to_string())
                        .and_then(|payload| {
                            let name = payload["device_name"].as_str().unwrap_or("");
                            if let Some(code) = payload["code"].as_str().filter(|c| !c.trim().is_empty()) {
                                claim_code(code, name)
                            } else {
                                claim(payload["ticket"].as_str().unwrap_or(""), name)
                            }
                        });
                    match result {
                        Ok(body) => respond_json(&mut socket, 200, body, false).await,
                        Err(error) => {
                            respond_json(
                                &mut socket,
                                400,
                                json!({"success": false, "error": error}),
                                false,
                            )
                            .await
                        }
                    }
                }
                LanDecision::Allow(LanRoute::PairedStatus) => {
                    respond_json(&mut socket, 200, paired_status_body(), false).await
                }
                LanDecision::Allow(LanRoute::GalleryPair) => {
                    let result = match serde_json::from_str::<Value>(body) {
                        Ok(payload) => {
                            pair_gallery_from_invitation(address.ip(), payload, &pairer).await
                        }
                        Err(_) => Err("Solicitud inválida".into()),
                    };
                    match result {
                        Ok(body) => respond_json(&mut socket, 200, body, false).await,
                        Err(error) => {
                            respond_json(
                                &mut socket,
                                400,
                                json!({"success": false, "error": error}),
                                false,
                            )
                            .await
                        }
                    }
                }
                LanDecision::Allow(LanRoute::Dispatch) => {
                    let legacy = is_legacy_dispatch_route(path);
                    match dispatch_arguments(body) {
                        Ok((app_id, content)) => {
                            let result = dispatch(&app_id, &content).await;
                            respond_json(
                                &mut socket,
                                200,
                                dispatch_body(&app_id, legacy, result),
                                true,
                            )
                            .await;
                        }
                        // La orden está mal formada: es un error del cliente, no
                        // un resultado de la app. No se llamó al despachador.
                        Err(error) => {
                            respond_json(
                                &mut socket,
                                400,
                                json!({
                                    "success": false, "status": "error", "error": error,
                                    "delivery": "rejected", "canonical_route": CANONICAL_DISPATCH_ROUTE,
                                }),
                                true,
                            )
                            .await
                        }
                    }
                }
                LanDecision::Allow(LanRoute::Mirror) => {
                    let result = handle_paired_mirror(address.ip(), body).await;
                    let status = if result["success"].as_bool().unwrap_or(false) {
                        200
                    } else {
                        400
                    };
                    respond_json(&mut socket, status, result, false).await;
                }
                LanDecision::Allow(LanRoute::Wallpaper) => {
                    let png = tokio::task::spawn_blocking(load_desktop_wallpaper_png)
                        .await
                        .ok()
                        .flatten();
                    match png {
                        Some(bytes) => {
                            respond_bytes(&mut socket, 200, "image/png", &bytes).await;
                        }
                        None => {
                            respond_json(
                                &mut socket,
                                404,
                                json!({"success": false, "error": "Fondo de pantalla no disponible"}),
                                false,
                            )
                            .await;
                        }
                    }
                }
                LanDecision::Allow(LanRoute::Unknown) => {
                    respond_json(
                        &mut socket,
                        404,
                        json!({"success": false, "error": "Ruta desconocida"}),
                        false,
                    )
                    .await
                }
            }
        });
    }
}
