//! Transporte del servidor MCP de Synapse.
//!
//! Dos transportes, un mismo núcleo:
//!
//! - **Streamable HTTP** sobre `127.0.0.1` (loopback, nunca `0.0.0.0`): es el que
//!   consume el cliente `SynapseBridge` de Ely Intelligence mediante
//!   `SYNAPSE_MCP_URL` / `AURORA_SYNAPSE_MCP_URL`.
//! - **stdio**: para agentes de terminal (Codex CLI, clientes MCP de consola) que
//!   lanzan el binario como subproceso y hablan JSON-RPC línea a línea.
//!
//! El servidor HTTP está escrito sobre `tokio` sin dependencias adicionales: el
//! protocolo que necesita es acotado (POST con cuerpo JSON y respuesta JSON), y
//! evitar crates nuevos mantiene `Cargo.lock` estable para el instalador.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::features::mcp::dispatch::UriOpener;
use crate::features::mcp::protocol::{
    self, JsonRpcRequest, JsonRpcResponse, SessionStore, INTERNAL_ERROR, INVALID_PARAMS,
    INVALID_REQUEST, METHOD_NOT_FOUND, PARSE_ERROR,
};
use crate::features::mcp::tools::ToolRegistry;

mod handlers;
#[cfg(test)]
mod tests;

pub use handlers::{handle_request, handle_rpc, serve_stdio};
/// Dirección por defecto del puente MCP. Solo loopback: el puente concede
/// control sobre todo el ecosistema y no debe quedar expuesto a la red local.
pub const DEFAULT_BIND_ADDR: &str = "127.0.0.1:49296";

/// Ruta del endpoint MCP.
pub const MCP_PATH: &str = "/mcp";

/// Descripción del puente para el agente.
///
/// El consumidor la inyecta en el prompt del modelo, así que tiene que ser
/// accionable: qué apps controla, con qué prefijo y qué límites tiene.
const INSTRUCTIONS: &str = "\
Synapse es el puente MCP del ecosistema Biglex: cada herramienta despacha \
una orden a una aplicación nativa de esta máquina.

Apps con superficie real:
- Super Galería del teléfono: gallery_devices descubre los beacons existentes; \
gallery_status comprueba conexión y autorización; gallery_list consulta medios; \
gallery_download trae un archivo por ID y gallery_send envía un archivo local. \
Requiere conexión por código temporal en Synapse. No hay acceso a la bóveda ni \
a carpetas excluidas. Las transferencias completadas comprueban tamaño y SHA-256.
- Luna Fetch (descargador): luna_status, luna_download, luna_analyze, \
luna_open_folder, luna_focus.
- Prisma (reproductor): prisma_status, prisma_playback, prisma_play, \
prisma_control (verbos: play_pause, next, previous, seek_forward, volume_up, \
toggle_mute, lyrics, queue, search…; la lista completa va en el esquema de la \
herramienta).
- Prisma Upscaler (imágenes): upscaler_status, upscaler_models, upscaler_scale.
- DaVinci Flow (edición y Resolve): davinciflow_status, davinciflow_templates, \
davinciflow_capture, davinciflow_fetch_media, davinciflow_create_fusion_effect, \
davinciflow_insert_native_title, davinciflow_write_subtitles.
- Genéricas: apps_list, classify_intent, dispatch (luna/<acción> y \
prisma/remote, nada más).

Límites que conviene conocer antes de prometer algo:
- Si la app destino no está corriendo, la herramienta falla con un error \
explícito que lo dice. Eso significa que la app no está en marcha, no que el \
puente esté roto: no afirmes que la orden surtió efecto. Interpreta el error de \
la propia llamada; y si tienes a mano la herramienta de estado de esa app \
(prisma_status, upscaler_status, luna_status), úsala antes de actuar.
- upscaler_scale usa el microservicio local o la CLI instalada y solo confirma \
completed cuando guarda un PNG nuevo. La GUI no es un transporte de escalado. \
NCNN local requiere PRISMA_UPSCALER_BIN y PRISMA_MODELS_DIR configurados.
- apps_list distingue supported, reachable y availability. cli_available solo \
confirma la existencia de la CLI, no la disponibilidad de GPU/modelos.
- delivery=sent confirma envío; accepted confirma recepción por la app; \
completed confirma el resultado guardado del escalado. Para reproducción usa \
prisma_playback después de actuar; para Luna no prometas una descarga terminada.
- Las herramientas de análisis y foco de Luna no devuelven acuse de recibo: \
confirman el envío, no la ejecución.
Apps sin superficie de invocación todavía, por tanto sin herramientas aquí: \
WinTTS, Ely-Tesia, LyraFlow, MouziFlow.";

/// Tamaño máximo de la cabecera HTTP aceptada.
const MAX_HEAD_BYTES: usize = 16 * 1024;

/// Tamaño máximo del cuerpo JSON aceptado.
const MAX_BODY_BYTES: usize = 1024 * 1024;

/// Estado compartido del servidor MCP.
pub struct McpState {
    pub sessions: Arc<SessionStore>,
    pub tools: ToolRegistry,
    pub api_key: Option<String>,
    pub opener: UriOpener,
}

impl McpState {
    /// Credencial opcional leída del entorno.
    ///
    /// `AURORA_SYNAPSE_MCP_KEY` activa la comprobación de `Authorization: Bearer`.
    pub fn api_key_from_env() -> Option<String> {
        std::env::var("SYNAPSE_MCP_KEY")
            .or_else(|_| std::env::var("AURORA_SYNAPSE_MCP_KEY"))
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    }
}

/// Arranca el servidor MCP sobre Streamable HTTP.
///
/// Devuelve el puerto realmente escucha.
pub async fn serve_http(state: Arc<McpState>, addr: &str) -> std::io::Result<u16> {
    let address = addr.parse::<std::net::SocketAddr>().map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "MCP requiere una dirección IP loopback",
        )
    })?;
    if !address.ip().is_loopback() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "MCP solo puede escuchar en loopback",
        ));
    }
    let listener = TcpListener::bind(addr).await?;
    let port = listener
        .local_addr()
        .map(|address| address.port())
        .unwrap_or(0);

    tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((socket, _peer)) => {
                    let state = state.clone();
                    tokio::spawn(async move {
                        if let Ok(Err(error)) = tokio::time::timeout(
                            Duration::from_secs(135),
                            handle_connection(state, socket),
                        )
                        .await
                        {
                            tracing_debug(&format!("mcp: conexión terminada con error: {error}"));
                        }
                    });
                }
                Err(error) => {
                    tracing_debug(&format!("mcp: no se pudo aceptar la conexión: {error}"));
                }
            }
        }
    });

    Ok(port)
}

/// Atiende una conexión HTTP completa.
async fn handle_connection(state: Arc<McpState>, mut socket: TcpStream) -> std::io::Result<()> {
    let Ok(Some((head, leftover))) =
        tokio::time::timeout(Duration::from_secs(5), read_head(&mut socket)).await
    else {
        return Ok(());
    };

    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();

    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }

    if let Some(origin) = headers.get("origin") {
        let allowed = reqwest::Url::parse(origin).ok().is_some_and(|url| {
            let host = url.host_str().unwrap_or("");
            (host == "localhost"
                || host
                    .trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback()))
                && matches!(url.scheme(), "http" | "https" | "tauri")
        });
        if !allowed {
            return write_response::<&str, &str>(
                &mut socket,
                "403 Forbidden",
                "application/json",
                "{\"error\":\"origin_denied\"}",
                &[],
            )
            .await;
        }
    }

    // Los clientes de agente usan HTTP nativo; nunca conceder CORS a sitios externos.
    if method == "OPTIONS" {
        return write_response(
            &mut socket,
            "204 No Content",
            "text/plain",
            "",
            &[
                ("Access-Control-Allow-Methods", "GET, POST, DELETE, OPTIONS"),
                (
                    "Access-Control-Allow-Headers",
                    "Content-Type, Authorization, Mcp-Session-Id, Mcp-Protocol-Version",
                ),
            ],
        )
        .await;
    }

    if path == "/mcp/status" || path == "/status" {
        let body = json!({
            "status": "online",
            "app": "Synapse",
            "component": "mcp-bridge",
            "protocol": protocol::PROTOCOL_VERSION,
            "transport": "streamable-http",
            "tools": state.tools.len(),
            "sessions": state.sessions.len(),
        })
        .to_string();
        return write_response::<&str, &str>(&mut socket, "200 OK", "application/json", &body, &[])
            .await;
    }

    // Autorización opcional por token.
    if let Some(expected) = &state.api_key {
        let provided = headers
            .get("authorization")
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(|value| value.trim().to_string());
        if provided.as_deref() != Some(expected.as_str()) {
            let body = json!({"error": "unauthorized"}).to_string();
            return write_response(
                &mut socket,
                "401 Unauthorized",
                "application/json",
                &body,
                &[("WWW-Authenticate", "Bearer")],
            )
            .await;
        }
    }

    match (method.as_str(), path.as_str()) {
        ("GET", MCP_PATH) => {
            let body = json!({
                "error": "method_not_allowed",
                "detail": "Este servidor MCP habla Streamable HTTP: usa POST /mcp para las llamadas JSON-RPC."
            })
            .to_string();
            write_response(
                &mut socket,
                "405 Method Not Allowed",
                "application/json",
                &body,
                &[("Allow", "POST, DELETE, OPTIONS")],
            )
            .await
        }
        ("DELETE", MCP_PATH) => {
            if let Some(session) = headers.get("mcp-session-id") {
                state.sessions.remove(session);
            }
            write_response::<&str, &str>(&mut socket, "204 No Content", "text/plain", "", &[]).await
        }
        ("POST", MCP_PATH) => {
            let length: usize = headers
                .get("content-length")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            if length > MAX_BODY_BYTES {
                let body = json!({"error": "payload_too_large"}).to_string();
                return write_response::<&str, &str>(
                    &mut socket,
                    "413 Payload Too Large",
                    "application/json",
                    &body,
                    &[],
                )
                .await;
            }

            let mut body = vec![0u8; length];
            if length > 0 {
                // El cuerpo puede haber llegado en el mismo segmento TCP que
                // las cabeceras: se consume primero lo que ya sobró.
                let from_leftover = leftover.len().min(length);
                body[..from_leftover].copy_from_slice(&leftover[..from_leftover]);
                if from_leftover < length
                    && !matches!(
                        tokio::time::timeout(
                            Duration::from_secs(10),
                            socket.read_exact(&mut body[from_leftover..])
                        )
                        .await,
                        Ok(Ok(_))
                    )
                {
                    return Ok(());
                }
            }
            let body = String::from_utf8_lossy(&body).to_string();

            let session_id = headers.get("mcp-session-id").cloned();

            // `initialize` es la vía de recuperación tras un 404: siempre puede
            // abrir una sesión nueva, incluso si el cliente reenvía la cabecera
            // con la sesión caducada. El resto de métodos sí exigen una sesión
            // viva, y esa comprobación NO renueva actividad: una petición que
            // después se rechaza no debe mantener viva la sesión.
            let parsed: Result<JsonRpcRequest, _> =
                serde_json::from_str(body.trim_start_matches('\u{feff}'));
            if let Ok(request) = &parsed {
                if request.method != "initialize" {
                    if let Some(session) = &session_id {
                        if !state.sessions.exists(session) {
                            let detail = json!({
                                "error": "session_not_found",
                                "detail": "La sesión caducó o nunca existió. Envía una petición initialize para abrir una sesión nueva; el servidor responderá con un Mcp-Session-Id nuevo.",
                                "idle_timeout_seconds": protocol::SESSION_IDLE_TIMEOUT.as_secs(),
                            })
                            .to_string();
                            return write_response::<&str, &str>(
                                &mut socket,
                                "404 Not Found",
                                "application/json",
                                &detail,
                                &[],
                            )
                            .await;
                        }
                    }
                }
            }

            let (payload, extra_headers) = match parsed {
                Ok(request) => handle_request(&state, request, session_id).await,
                Err(error) => {
                    let response =
                        JsonRpcResponse::err(Value::Null, PARSE_ERROR, format!("JSON inválido: {error}"));
                    (
                        serde_json::to_value(response).unwrap_or(Value::Null),
                        Vec::new(),
                    )
                }
            };

            // Una notificación no produce respuesta de contenido.
            if payload.is_null() {
                return write_response(
                    &mut socket,
                    "202 Accepted",
                    "text/plain",
                    "",
                    &extra_headers,
                )
                .await;
            }

            let body = payload.to_string();
            write_response(
                &mut socket,
                "200 OK",
                "application/json",
                &body,
                &extra_headers,
            )
            .await
        }
        _ => {
            let body = json!({"error": "not_found"}).to_string();
            write_response::<&str, &str>(
                &mut socket,
                "404 Not Found",
                "application/json",
                &body,
                &[],
            )
            .await
        }
    }
}

/// Lee la cabecera HTTP hasta `\r\n\r\n`.
///
/// Devuelve la cabecera y los bytes que ya se leyeron de más: el cuerpo de la
/// petición puede venir en el mismo segmento TCP, y descartarlo haría que la
/// lectura posterior del cuerpo se quedara esperando datos que nunca llegan.
async fn read_head(socket: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut buffer = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];

    loop {
        match socket.read(&mut chunk).await {
            Ok(0) => {
                if buffer.is_empty() {
                    return None;
                }
                break;
            }
            Ok(n) => {
                buffer.extend_from_slice(&chunk[..n]);
                if let Some(position) = find_subslice(&buffer, b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buffer[..position]).to_string();
                    let leftover = buffer[position + 4..].to_vec();
                    return Some((head, leftover));
                }
                if buffer.len() > MAX_HEAD_BYTES {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }

    Some((String::from_utf8_lossy(&buffer).to_string(), Vec::new()))
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Escribe una respuesta HTTP completa y cierra la conexión.
async fn write_response<S1, S2>(
    socket: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
    extra_headers: &[(S1, S2)],
) -> std::io::Result<()>
where
    S1: AsRef<str>,
    S2: AsRef<str>,
{
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in extra_headers {
        head.push_str(&format!("{}: {}\r\n", name.as_ref(), value.as_ref()));
    }
    head.push_str("\r\n");

    socket.write_all(head.as_bytes()).await?;
    socket.write_all(body.as_bytes()).await?;
    socket.flush().await?;
    let _ = socket.shutdown().await;
    Ok(())
}

/// Registro mínimo: evita arrastrar `tracing` como dependencia del módulo.
fn tracing_debug(message: &str) {
    if cfg!(debug_assertions) {
        eprintln!("[synapse mcp] {message}");
    }
}

/// Tiempo máximo de espera de una operación de despacho.
pub const DISPATCH_TIMEOUT: Duration = Duration::from_secs(8);

/// Marca de error de cliente MCP.
pub const MCP_CLIENT_ERROR: i32 = INTERNAL_ERROR;

