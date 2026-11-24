use super::*;

/// Ejecuta una petición JSON-RPC y devuelve la respuesta más las cabeceras
/// que deben acompañarla (por ejemplo, el `Mcp-Session-Id` del handshake).
pub async fn handle_rpc(
    state: &Arc<McpState>,
    body: &str,
    session_id: Option<String>,
) -> (Value, Vec<(&'static str, String)>) {
    let parsed: Result<JsonRpcRequest, _> =
        serde_json::from_str(body.trim_start_matches('\u{feff}'));
    match parsed {
        Ok(request) => handle_request(state, request, session_id).await,
        Err(error) => {
            let response =
                JsonRpcResponse::err(Value::Null, PARSE_ERROR, format!("JSON inválido: {error}"));
            (
                serde_json::to_value(response).unwrap_or(Value::Null),
                Vec::new(),
            )
        }
    }
}

/// Atiende una petición JSON-RPC ya interpretada.
///
/// Separar el análisis del cuerpo permite al transporte HTTP comprobar la
/// sesión antes de ejecutar nada sin analizar dos veces el mismo JSON.
pub async fn handle_request(
    state: &Arc<McpState>,
    request: JsonRpcRequest,
    session_id: Option<String>,
) -> (Value, Vec<(&'static str, String)>) {
    let mut extra_headers: Vec<(&'static str, String)> = Vec::new();

    let id = request.id.clone().unwrap_or(Value::Null);

    // Las notificaciones no llevan id y no deben recibir respuesta.
    if request.id.is_none() && request.method.starts_with("notifications/") {
        // Una notificación válida es actividad: renueva la sesión.
        if let Some(session) = &session_id {
            state.sessions.touch(session);
        }
        return (Value::Null, extra_headers);
    }

    if request.jsonrpc != "2.0" {
        // Petición mal formada: no renueva la actividad de la sesión.
        let response = JsonRpcResponse::err(id, INVALID_REQUEST, "solo se admite JSON-RPC 2.0");
        return (
            serde_json::to_value(response).unwrap_or(Value::Null),
            extra_headers,
        );
    }

    // A partir de aquí la petición es válida y cuenta como actividad.
    //
    // `initialize` es la excepción: abre una sesión nueva y retira la que
    // traía la cabecera, para no dejar sesiones fantasma en el panel. El
    // cliente debe usar siempre el `Mcp-Session-Id` del último initialize.
    if request.method != "initialize" {
        if let Some(session) = &session_id {
            state.sessions.touch(session);
        }
    }

    match request.method.as_str() {
        "initialize" => {
            let params = request.params.unwrap_or(Value::Null);
            let client = params
                .get("clientInfo")
                .and_then(|info| info.get("name"))
                .and_then(|name| name.as_str())
                .unwrap_or("desconocido")
                .to_string();
            if let Some(previous) = &session_id {
                state.sessions.remove(previous);
            }
            let session = state.sessions.create(&client, protocol::PROTOCOL_VERSION);
            extra_headers.push(("Mcp-Session-Id", session));

            let result = json!({
                "protocolVersion": protocol::PROTOCOL_VERSION,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "listChanged": false, "subscribe": false }
                },
                "serverInfo": {
                    "name": "aurora-synapse",
                    "version": env!("CARGO_PKG_VERSION"),
                    "title": "Synapse — Puente MCP del ecosistema"
                },
                // Este texto lo inyecta el consumidor en el prompt del agente,
                // así que describe lo que el puente SÍ puede hacer y dónde están
                // sus límites. No prometer apps que no exponen superficie.
                "instructions": INSTRUCTIONS,
            });

            let response = JsonRpcResponse::ok(id, result);
            (
                serde_json::to_value(response).unwrap_or(Value::Null),
                extra_headers,
            )
        }
        "ping" => {
            let response = JsonRpcResponse::ok(id, json!({}));
            (
                serde_json::to_value(response).unwrap_or(Value::Null),
                extra_headers,
            )
        }
        "tools/list" => {
            let result = json!({ "tools": state.tools.list() });
            let response = JsonRpcResponse::ok(id, result);
            (
                serde_json::to_value(response).unwrap_or(Value::Null),
                extra_headers,
            )
        }
        "tools/call" => {
            let params = request.params.unwrap_or(Value::Null);
            let name = params.get("name").and_then(|value| value.as_str());
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            let Some(name) = name else {
                let response = JsonRpcResponse::err(
                    id,
                    INVALID_PARAMS,
                    "tools/call requiere el parámetro 'name'",
                );
                return (
                    serde_json::to_value(response).unwrap_or(Value::Null),
                    extra_headers,
                );
            };

            if !state.tools.exists(name) {
                let response = JsonRpcResponse::err(
                    id,
                    INVALID_PARAMS,
                    format!("herramienta desconocida: {name}"),
                );
                return (
                    serde_json::to_value(response).unwrap_or(Value::Null),
                    extra_headers,
                );
            }

            let result = state.tools.call(name, arguments).await;
            let response = JsonRpcResponse::ok(id, result);
            (
                serde_json::to_value(response).unwrap_or(Value::Null),
                extra_headers,
            )
        }
        "resources/list" => {
            let response = JsonRpcResponse::ok(id, json!({ "resources": [crate::features::mcp::capabilities::descriptor()] }));
            (
                serde_json::to_value(response).unwrap_or(Value::Null),
                extra_headers,
            )
        }
        "resources/read" => {
            let params = request.params.unwrap_or(Value::Null);
            let response = if params["uri"].as_str() == Some(crate::features::mcp::capabilities::URI) {
                JsonRpcResponse::ok(id, json!({ "contents": [{
                    "uri": crate::features::mcp::capabilities::URI,
                    "mimeType": "application/json",
                    "text": crate::features::mcp::capabilities::snapshot(&state.tools).to_string()
                }] }))
            } else {
                JsonRpcResponse::err(id, INVALID_PARAMS, "Recurso desconocido; consultar resources/list")
            };
            (
                serde_json::to_value(response).unwrap_or(Value::Null),
                extra_headers,
            )
        }
        "prompts/list" => {
            let response = JsonRpcResponse::ok(id, json!({ "prompts": [] }));
            (
                serde_json::to_value(response).unwrap_or(Value::Null),
                extra_headers,
            )
        }
        other => {
            let response = JsonRpcResponse::err(
                id,
                METHOD_NOT_FOUND,
                format!("método no soportado: {other}"),
            );
            (
                serde_json::to_value(response).unwrap_or(Value::Null),
                extra_headers,
            )
        }
    }
}

/// Transporte por stdio: una línea JSON-RPC por entrada, una respuesta por salida.
///
/// Pensado para agentes de terminal que lanzan el binario como subproceso.
pub async fn serve_stdio(state: Arc<McpState>) {
    use tokio::io::AsyncBufReadExt;

    let mut reader = tokio::io::BufReader::new(tokio::io::stdin());
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let (payload, _headers) = handle_rpc(&state, trimmed, None).await;
        if payload.is_null() {
            continue;
        }
        let mut out = payload.to_string();
        out.push('\n');
        let mut stdout = tokio::io::stdout();
        if stdout.write_all(out.as_bytes()).await.is_err() {
            break;
        }
        let _ = stdout.flush().await;
    }
}
