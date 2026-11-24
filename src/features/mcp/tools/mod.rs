//! Catálogo de herramientas MCP del puente de Aurora Synapse.
//!
//! Cada herramienta es una orden concreta contra una superficie que **existe
//! hoy** en el código de la app destino. No se publica ninguna herramienta para
//! WinTTS, Ely-Tesia, LyraFlow ni MouziFlow porque esas apps no aceptan
//! invocaciones externas; publicarlas sería anunciar capacidades rotas.
//!
//! Convenciones:
//!
//! - Las herramientas de solo lectura llevan `readOnlyHint: true`, de modo que
//!   el cliente MCP no exija confirmación (ver `synapse_bridge.rs` del backend
//!   de Ely Intelligence).
//! - Las operaciones masivas o destructivas llevan `destructiveHint: true`.
//! - Toda orden queda registrada en el log de auditoría local.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::features::mcp::dispatch::{self, AuditEntry, Transport, UriOpener};
use crate::features::mcp::routes;

/// Tiempo máximo de una llamada HTTP del puente.
mod catalog;
mod handlers;
#[cfg(test)]
mod tests;

use catalog::build_catalog;

const HTTP_TIMEOUT_MS: u64 = 6000;

/// Definición de una herramienta MCP.
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub read_only: bool,
    pub destructive: bool,
    pub schema: Value,
}

impl ToolSpec {
    /// Representación MCP de la herramienta (`tools/list`).
    pub fn to_mcp(&self) -> Value {
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": self.schema,
            "annotations": {
                "readOnlyHint": self.read_only,
                "destructiveHint": self.destructive,
                "idempotentHint": self.read_only,
                "openWorldHint": false,
            },
        })
    }
}

/// Registro vivo de herramientas del puente.
pub struct ToolRegistry {
    specs: Vec<ToolSpec>,
    opener: UriOpener,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self {
            specs: build_catalog(),
            opener: Arc::new(opener_del_sistema),
        }
    }

    /// Registro con un opener inyectado (el plugin `opener` de Tauri).
    pub fn with_opener(opener: UriOpener) -> Self {
        Self {
            specs: build_catalog(),
            opener,
        }
    }

    pub fn len(&self) -> usize {
        self.specs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }

    pub fn exists(&self, name: &str) -> bool {
        self.specs.iter().any(|spec| spec.name == name)
    }

    /// Lista MCP de todas las herramientas.
    pub fn list(&self) -> Vec<Value> {
        self.specs.iter().map(|spec| spec.to_mcp()).collect()
    }

    /// Ejecuta una herramienta y devuelve el resultado en formato MCP.
    pub async fn call(&self, name: &str, arguments: Value) -> Value {
        let validation = self
            .specs
            .iter()
            .find(|spec| spec.name == name)
            .ok_or_else(|| format!("herramienta desconocida: {name}"))
            .and_then(|spec| crate::features::mcp::validation::validate(&arguments, &spec.schema));
        if let Err(message) = validation {
            return json!({"content": [{"type": "text", "text": message}], "isError": true});
        }
        let gallery_arguments = name.starts_with("gallery_").then(|| arguments.clone());
        let davinci_arguments = name.starts_with("davinciflow_").then(|| arguments.clone());
        let outcome = match name {
            "apps_list" => self.apps_list().await,
            "classify_intent" => self.classify_intent(arguments),
            "luna_status" => self.luna_status().await,
            "luna_download" => self.luna_download(arguments).await,
            "luna_analyze" => self.luna_analyze(arguments).await,
            "luna_open_folder" => self.luna_open_folder(arguments).await,
            "luna_focus" => self.luna_focus().await,
            "prisma_status" => self.prisma_status().await,
            "prisma_playback" => self.prisma_playback().await,
            "prisma_play" => self.prisma_play(arguments).await,
            "prisma_control" => self.prisma_control(arguments).await,
            "upscaler_status" => self.upscaler_status().await,
            "upscaler_models" => self.upscaler_models().await,
            "upscaler_scale" => self.upscaler_scale(arguments).await,
            "gallery_devices" => Ok(
                json!({"devices": crate::features::mcp::devices::list().into_iter().filter(|d| d.target_app == "supergallery").collect::<Vec<_>>()}),
            ),
            "gallery_status" => crate::features::mcp::gallery::status().await,
            "gallery_list" => crate::features::mcp::gallery::list(&arguments).await,
            "gallery_download" => match (
                required_string(&arguments, "media_id"),
                required_string(&arguments, "output_path"),
            ) {
                (Ok(id), Ok(output)) => crate::features::mcp::gallery::download(&id, &output).await,
                _ => Err("gallery_download requiere media_id y output_path".into()),
            },
            "gallery_send" => match required_string(&arguments, "file_path") {
                Ok(path) => crate::features::mcp::gallery::send(&path).await,
                Err(error) => Err(error),
            },
            n if n.starts_with("davinciflow_") => crate::features::mcp::davinci::call_tool(n, &arguments).await,
            "dispatch" => self.dispatch(arguments).await,
            _ => Err(format!("herramienta desconocida: {name}")),
        };

        if let Some(arguments) = gallery_arguments.as_ref() {
            let transport = if name == "gallery_devices" {
                Transport::Udp
            } else {
                Transport::Http
            };
            match &outcome {
                Ok(payload) => record(
                    "supergallery",
                    name,
                    transport,
                    if payload["completed"] == true {
                        "completed"
                    } else {
                        "ok"
                    },
                    "operación de galería",
                    &arguments,
                ),
                Err(error) => record("supergallery", name, transport, "error", error, &arguments),
            }
        }

        if let Some(arguments) = davinci_arguments.as_ref() {
            let (status, detail) = match &outcome {
                Ok(payload) => (
                    if payload.get("éxito") == Some(&json!(true))
                        || payload.get("insertado") == Some(&json!(true))
                        || payload.get("escrito") == Some(&json!(true))
                    {
                        "completed"
                    } else {
                        "ok"
                    },
                    "operación de DaVinci Flow",
                ),
                Err(error) => ("error", error.as_str()),
            };
            record(
                "davinciflow",
                name,
                Transport::Stdio,
                status,
                detail,
                arguments,
            );
        }

        match outcome {
            Ok(payload) => json!({
                "content": [{ "type": "text", "text": payload.to_string() }],
                "isError": false,
                "structuredContent": payload,
            }),
            Err(message) => json!({
                "content": [{ "type": "text", "text": message }],
                "isError": true,
            }),
        }
    }

}

// --------------------------------------------------------------- Transporte

/// Envía una línea JSON al despachador de Luna Fetch (`127.0.0.1:49282`).
///
/// El protocolo es una línea terminada en `\n` y **no hay ACK**: el
/// despachador lee la línea y cierra el socket. Por eso la herramienta
/// informa "enviado", nunca "ejecutado".
async fn luna_dispatch(line: &str) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;

    tokio::time::timeout(Duration::from_millis(HTTP_TIMEOUT_MS), async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", routes::LUNA_DISPATCH_PORT))
            .await
            .map_err(|error| {
                format!("no se pudo conectar con el despachador de Luna Fetch: {error}")
            })?;
        stream
            .write_all(format!("{line}\n").as_bytes())
            .await
            .map_err(|error| error.to_string())?;
        stream.shutdown().await.map_err(|error| error.to_string())?;
        Ok(())
    })
    .await
    .map_err(|_| "el despachador de Luna superó el tiempo máximo".to_string())?
}

/// GET JSON contra un puerto local.
async fn http_get_json(port: u16, path: &str) -> Result<Value, String> {
    let url = format!("http://127.0.0.1:{port}{path}");
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(HTTP_TIMEOUT_MS))
        .build()
        .map_err(|error| error.to_string())?;

    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|error| format!("no se pudo conectar con {url}: {error}"))?;

    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!(
            "{url} respondió HTTP {status}: {}",
            dispatch::truncate(&body, 200)
        ));
    }
    let result: Value = serde_json::from_str(&body)
        .map_err(|error| format!("{url} devolvió JSON inválido: {error}"))?;
    check_app_response(&result)?;
    Ok(result)
}

/// POST JSON contra un puerto local.
async fn http_post_json(port: u16, path: &str, body: Value) -> Result<Value, String> {
    let url = format!("http://127.0.0.1:{port}{path}");
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(HTTP_TIMEOUT_MS))
        .build()
        .map_err(|error| error.to_string())?;

    let response = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .map_err(|error| format!("no se pudo conectar con {url}: {error}"))?;

    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!(
            "{url} respondió HTTP {status}: {}",
            dispatch::truncate(&text, 200)
        ));
    }
    if text.trim().is_empty() {
        return Ok(json!({ "status": status.as_u16() }));
    }
    let result: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{url} devolvió JSON inválido: {error}"))?;
    check_app_response(&result)?;
    Ok(result)
}

/// Sube una imagen al microservicio del upscaler (`multipart/form-data`).
///
/// El cuerpo se construye a mano para no añadir la característica `multipart`
/// de `reqwest` ni tocar `Cargo.lock`.
async fn upscale_via_server(
    input: &PathBuf,
    scale: u64,
    engine: &str,
    model: Option<&str>,
    sharpness: Option<f64>,
    output: Option<&str>,
) -> Result<Value, String> {
    let bytes = tokio::fs::read(input)
        .await
        .map_err(|error| format!("no se pudo leer {}: {error}", input.display()))?;

    let boundary = format!("----auroraSynapse{}", dispatch::idempotency_key());
    let mut body: Vec<u8> = Vec::with_capacity(bytes.len() + 1024);
    let field = |name: &str, value: &str, body: &mut Vec<u8>| {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    };

    field("scale", &scale.to_string(), &mut body);
    field("engine", engine, &mut body);
    if let Some(model) = model {
        field("model", model, &mut body);
    }
    if let Some(sharpness) = sharpness {
        field("sharpness", &sharpness.to_string(), &mut body);
    }

    let file_name = "input-image";
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"image\"; filename=\"{file_name}\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let url = format!(
        "http://127.0.0.1:{}{}",
        routes::UPSCALER_HTTP_PORT,
        routes::UPSCALER_UPSCALE
    );
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|error| error.to_string())?;

    let response = client
        .post(&url)
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|error| format!("no se pudo conectar con {url}: {error}"))?;

    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(format!(
            "{url} respondió HTTP {status}: {}",
            dispatch::truncate(&text, 200)
        ));
    }

    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("image/png")
    {
        return Err(format!(
            "el upscaler respondió {content_type}, se esperaba image/png"
        ));
    }
    let payload = response.bytes().await.map_err(|error| error.to_string())?;
    let target = output.ok_or("falta la ruta de salida del escalado")?;
    crate::features::mcp::upscaler::save_new(std::path::Path::new(target), &payload).await
}

/// Abre un esquema URI usando el registro del sistema operativo.
fn opener_del_sistema(uri: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = std::process::Command::new("cmd");
        command
            .raw_arg("/C")
            .raw_arg(format!("start \"\" \"{uri}\""));
        command
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("no se pudo abrir {uri}: {error}"))
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(uri)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("no se pudo abrir {uri}: {error}"))
    }
}

// -------------------------------------------------------------- Utilidades

fn required_url(arguments: &Value) -> Result<String, String> {
    let raw = required_string(arguments, "url")?;
    let url = reqwest::Url::parse(&raw).map_err(|_| "URL inválida".to_string())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("la URL debe usar http o https y tener un host".into());
    }
    Ok(raw)
}

fn check_app_response(response: &Value) -> Result<(), String> {
    if response.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(format!(
            "la app rechazó la orden: {}",
            response["message"].as_str().unwrap_or("sin detalle")
        ));
    }
    Ok(())
}

fn required_string(arguments: &Value, key: &str) -> Result<String, String> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("falta el parámetro '{key}'"))
}

fn optional_string(arguments: &Value, key: &str) -> Option<String> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Nombre del dispositivo según el estándar del ecosistema: **hostname**, nunca
/// el nombre de usuario de la sesión.
fn device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "desconocido".to_string())
}

/// Registra la orden en el log de auditoría local.
fn record(
    target_app: &str,
    action: &str,
    transport: Transport,
    status: &str,
    detail: &str,
    arguments: &Value,
) {
    dispatch::audit(&AuditEntry {
        timestamp_utc: crate::features::mcp::protocol::iso8601_utc(std::time::SystemTime::now()),
        source_app: dispatch::MCP_SOURCE_APP.to_string(),
        target_app: target_app.to_string(),
        action: action.to_string(),
        transport: transport.as_str().to_string(),
        status: status.to_string(),
        detail: detail.to_string(),
        payload_preview: dispatch::payload_preview(arguments),
    });
}

