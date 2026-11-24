use super::*;

impl ToolRegistry {
    // ---------------------------------------------------------------- Luna

    pub async fn luna_status(&self) -> Result<Value, String> {
        let ping = http_get_json(routes::LUNA_LAN_PORT, routes::LUNA_PING).await?;
        let status = http_get_json(routes::LUNA_LAN_PORT, routes::LUNA_STATUS).await?;
        Ok(json!({
            "app": "Luna Fetch",
            "reachable": true,
            "ping": ping,
            "status": status,
            "dispatch_port": routes::LUNA_DISPATCH_PORT,
        }))
    }

    pub(super) async fn luna_download(&self, arguments: Value) -> Result<Value, String> {
        let url = required_url(&arguments)?;
        let media_type =
            optional_string(&arguments, "media_type").unwrap_or_else(|| "video".to_string());
        let source_device = device_name();

        let mut body = json!({
            "url": url,
            "media_type": media_type,
            "source_device": source_device,
        });
        if let Some(quality) = optional_string(&arguments, "quality") {
            body["quality"] = json!(quality);
        }
        if let Some(auto_play) = arguments.get("auto_play").and_then(Value::as_bool) {
            body["auto_play"] = json!(auto_play);
        }

        let response =
            http_post_json(routes::LUNA_LAN_PORT, routes::LUNA_PUSH_DOWNLOAD, body).await?;
        record(
            "luna",
            "enqueue_download",
            Transport::Http,
            "accepted",
            "solicitud de descarga recibida",
            &arguments,
        );

        Ok(json!({
            "app": "Luna Fetch",
            "action": "enqueue_download",
            "delivery": "accepted",
            "completed": false,
            "url": url,
            "media_type": media_type,
            "source_device": source_device,
            "response": response,
        }))
    }

    pub(super) async fn luna_analyze(&self, arguments: Value) -> Result<Value, String> {
        let url = required_url(&arguments)?;
        let envelope = dispatch::build_envelope(
            "luna",
            "analyze_url",
            json!({ "url": url, "silent": arguments.get("silent").and_then(Value::as_bool).unwrap_or(true) }),
        );
        let line = envelope.to_string();
        luna_dispatch(&line).await?;
        record(
            "luna",
            "analyze_url",
            Transport::Tcp,
            "sent",
            "análisis solicitado",
            &arguments,
        );
        Ok(json!({
            "app": "Luna Fetch",
            "action": "analyze_url",
            "url": url,
            "delivery": "sent",
            "note": "El despachador de Luna no confirma con ACK: se registró la orden, no su resultado.",
        }))
    }

    pub(super) async fn luna_open_folder(&self, arguments: Value) -> Result<Value, String> {
        let raw = required_string(&arguments, "path")?;
        let path = dispatch::sanitize_path(&raw)?;
        if !path.is_absolute() || !path.is_dir() {
            return Err("path debe ser una carpeta existente con ruta absoluta".into());
        }
        let envelope = dispatch::build_envelope(
            "luna",
            "open_folder",
            json!({ "path": path.to_string_lossy() }),
        );
        luna_dispatch(&envelope.to_string()).await?;
        record(
            "luna",
            "open_folder",
            Transport::Tcp,
            "sent",
            "apertura de carpeta solicitada",
            &arguments,
        );
        Ok(json!({
            "app": "Luna Fetch",
            "action": "open_folder",
            "path": path.to_string_lossy(),
            "delivery": "sent",
        }))
    }

    pub(super) async fn luna_focus(&self) -> Result<Value, String> {
        let envelope = dispatch::build_envelope("luna", "focus", json!({}));
        luna_dispatch(&envelope.to_string()).await?;
        record(
            "luna",
            "focus",
            Transport::Tcp,
            "sent",
            "foco solicitado",
            &json!({}),
        );
        Ok(json!({
            "app": "Luna Fetch",
            "action": "focus",
            "delivery": "sent",
        }))
    }

    // -------------------------------------------------------------- Prisma

    pub async fn prisma_status(&self) -> Result<Value, String> {
        let status = http_get_json(routes::PRISMA_HTTP_PORT, routes::PRISMA_STATUS).await?;
        Ok(json!({
            "app": "Prisma",
            "reachable": true,
            "status": status,
        }))
    }

    pub(super) async fn prisma_playback(&self) -> Result<Value, String> {
        let playback = http_get_json(routes::PRISMA_HTTP_PORT, routes::PRISMA_PLAYBACK).await?;
        Ok(json!({
            "app": "Prisma",
            "reachable": true,
            "playback": playback,
        }))
    }

    pub(super) async fn prisma_play(&self, arguments: Value) -> Result<Value, String> {
        let raw = required_string(&arguments, "file_path")?;
        let path = dispatch::sanitize_path(&raw)?;
        if !path.is_absolute() || !path.is_file() {
            return Err("file_path debe ser un archivo existente con ruta absoluta".into());
        }
        let autoplay = arguments
            .get("autoplay")
            .and_then(Value::as_bool)
            .unwrap_or(true);

        // Prisma registra el esquema `prisma://` en Windows, así que la vía
        // natural es el deep link con la ruta codificada.
        let uri = format!(
            "prisma://open?path={}&autoplay={}",
            urlencoding::encode(&path.to_string_lossy()),
            autoplay
        );

        let mut attempts: Vec<String> = Vec::new();
        match dispatch::open_uri(&self.opener, &uri) {
            Ok(detail) => {
                record(
                    "prisma",
                    "open_media",
                    Transport::Uri,
                    "sent",
                    &detail,
                    &arguments,
                );
                return Ok(json!({
                    "app": "Prisma",
                    "action": "open_media",
                    "file_path": path.to_string_lossy(),
                    "autoplay": autoplay,
                    "transport": "uri",
                    "delivery": "sent",
                    "completed": false,
                    "uri": uri,
                }));
            }
            Err(error) => attempts.push(format!("uri: {error}")),
        }

        // Respaldo: handoff por HTTP, solo funciona si Prisma ya está corriendo.
        let body = json!({
            "path": path.to_string_lossy(),
            "is_playing": autoplay,
        });
        match http_post_json(routes::PRISMA_HTTP_PORT, routes::PRISMA_HANDOFF, body).await {
            Ok(response) => {
                record(
                    "prisma",
                    "open_media",
                    Transport::Http,
                    "accepted",
                    "handoff recibido",
                    &arguments,
                );
                Ok(json!({
                    "app": "Prisma",
                    "action": "open_media",
                    "file_path": path.to_string_lossy(),
                    "autoplay": autoplay,
                    "transport": "http",
                    "delivery": "accepted",
                    "completed": false,
                    "response": response,
                }))
            }
            Err(error) => {
                attempts.push(format!("handoff: {error}"));
                record(
                    "prisma",
                    "open_media",
                    Transport::Uri,
                    "error",
                    &error,
                    &arguments,
                );
                Err(format!(
                    "No se pudo abrir el archivo en Prisma. Intentos: {}",
                    attempts.join(" | ")
                ))
            }
        }
    }

    pub(super) async fn prisma_control(&self, arguments: Value) -> Result<Value, String> {
        let command = required_string(&arguments, "command")?;
        if !routes::PRISMA_COMMANDS.contains(&command.as_str()) {
            return Err(format!(
                "comando no permitido: {command}. Admitidos: {}",
                routes::PRISMA_COMMANDS.join(", ")
            ));
        }

        let mut body = json!({ "command": command });
        if let Some(value) = arguments.get("value") {
            body["value"] = value.clone();
        }
        if let Some(text) = optional_string(&arguments, "text") {
            body["text"] = json!(text);
        }

        let response =
            http_post_json(routes::PRISMA_HTTP_PORT, routes::PRISMA_REMOTE, body).await?;
        record(
            "prisma",
            "playback_control",
            Transport::Http,
            "accepted",
            &command,
            &arguments,
        );
        Ok(json!({
            "app": "Prisma",
            "action": "playback_control",
            "delivery": "accepted",
            "completed": false,
            "command": command,
            "response": response,
        }))
    }

    // ------------------------------------------------------------ Upscaler

    pub async fn upscaler_status(&self) -> Result<Value, String> {
        match http_get_json(routes::UPSCALER_HTTP_PORT, routes::UPSCALER_HEALTH).await {
            Ok(health) => Ok(json!({
                "app": "Prisma Upscaler",
                "server_reachable": true,
                "server_port": routes::UPSCALER_HTTP_PORT,
                "health": health,
                "desktop_executable": routes::executable_exists(&routes::upscaler_desktop_exe()),
                "cli_executable": routes::executable_exists(&routes::upscaler_cli_exe()),
            })),
            Err(error) => Ok(json!({
                "app": "Prisma Upscaler",
                "server_reachable": false,
                "server_port": routes::UPSCALER_HTTP_PORT,
                "server_error": error,
                "desktop_executable": routes::executable_exists(&routes::upscaler_desktop_exe()),
                "cli_executable": routes::executable_exists(&routes::upscaler_cli_exe()),
                "note": "Sin microservicio, el puente utiliza la CLI local. La GUI instalada no implica capacidad de escalado por MCP.",
            })),
        }
    }

    pub(super) async fn upscaler_models(&self) -> Result<Value, String> {
        let models = http_get_json(routes::UPSCALER_HTTP_PORT, routes::UPSCALER_MODELS).await?;
        Ok(json!({
            "app": "Prisma Upscaler",
            "models": models,
        }))
    }

    pub(super) async fn upscaler_scale(&self, arguments: Value) -> Result<Value, String> {
        let raw = required_string(&arguments, "input_path")?;
        let input = dispatch::sanitize_path(&raw)?;
        if !input.is_absolute() || !input.is_file() {
            return Err(format!(
                "input_path debe ser un archivo existente con ruta absoluta: {}",
                input.display()
            ));
        }
        let scale = arguments.get("scale").and_then(Value::as_u64).unwrap_or(4);
        let engine = optional_string(&arguments, "engine").unwrap_or_else(|| "ncnn".to_string());
        let model = optional_string(&arguments, "model");
        let sharpness = arguments
            .get("sharpness")
            .and_then(Value::as_f64)
            .unwrap_or(0.5);
        crate::features::mcp::upscaler::validate_options(scale, &engine, sharpness)?;
        let requested = optional_string(&arguments, "output_path");
        let output = crate::features::mcp::upscaler::output_path(&input, requested.as_deref())?;
        // Elegir antes del POST; nunca repetir tras un error de procesamiento.
        let server_available = http_get_json(routes::UPSCALER_HTTP_PORT, routes::UPSCALER_HEALTH)
            .await
            .is_ok();
        let transport = if server_available {
            Transport::Http
        } else {
            Transport::Cli
        };
        let outcome = if server_available {
            upscale_via_server(
                &input,
                scale,
                &engine,
                model.as_deref(),
                Some(sharpness),
                Some(&output.to_string_lossy()),
            )
            .await
        } else {
            crate::features::mcp::upscaler::via_cli(&input, &output, scale, &engine, model.as_deref(), sharpness)
                .await
        };
        match outcome {
            Ok(result) => {
                record(
                    "prisma-upscaler",
                    "upscale",
                    transport,
                    "completed",
                    transport.as_str(),
                    &arguments,
                );
                Ok(json!({
                    "app": "Prisma Upscaler", "action": "upscale",
                    "transport": transport.as_str(), "delivery": "completed", "completed": true,
                    "input_path": input, "scale": scale, "engine": engine, "result": result,
                }))
            }
            Err(error) => {
                record(
                    "prisma-upscaler",
                    "upscale",
                    transport,
                    "error",
                    &error,
                    &arguments,
                );
                Err(error)
            }
        }
    }

    // ------------------------------------------------------------ Locales

    pub(super) async fn apps_list(&self) -> Result<Value, String> {
        let launchpad: Vec<Value> = crate::features::catalog::app_catalog()
            .iter()
            .map(|app| {
                json!({
                    "id": app.id,
                    "name": app.name,
                    "category": app.category,
                    "is_web_app": app.is_web_app,
                    "platforms": app.platforms,
                    "uri_scheme": app.uri_scheme,
                    "port": app.port,
                })
            })
            .collect();

        let (luna, prisma, upscaler, gallery) = tokio::join!(
            self.luna_status(),
            self.prisma_status(),
            self.upscaler_status(),
            crate::features::mcp::gallery::status()
        );
        let checked_at = crate::features::mcp::protocol::iso8601_utc(std::time::SystemTime::now());
        let targets: Vec<Value> = routes::BRIDGE_TARGETS
            .iter()
            .map(|(id, name, surface, tools)| {
                let probe = match *id {
                    "luna" => Some(&luna),
                    "prisma" => Some(&prisma),
                    "prisma-upscaler" => Some(&upscaler),
                    "supergallery" => Some(&gallery),
                    _ => None,
                };
                let mut target = json!({
                    "id": id, "name": name, "surface": surface, "tools": tools,
                    "supported": !tools.is_empty(), "reachable": false,
                    "availability": "unsupported",
                });
                if let Some(probe) = probe {
                    target["checked_at_utc"] = json!(checked_at);
                    match probe {
                        Ok(status) => {
                            let reachable = status
                                .get("reachable")
                                .or_else(|| status.get("server_reachable"))
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            target["reachable"] = json!(reachable);
                            target["availability"] =
                                json!(if reachable { "online" } else { "offline" });
                            target["status"] = status.clone();
                            if *id == "prisma-upscaler"
                                && !reachable
                                && status["cli_executable"] == true
                            {
                                target["availability"] = json!("cli_available");
                            }
                        }
                        Err(error) => {
                            target["availability"] = json!("offline");
                            target["error"] = json!(error);
                        }
                    }
                }
                target
            })
            .collect();

        Ok(json!({
            "ecosistema": launchpad,
            "capacidades_del_puente": targets,
        }))
    }

    pub(super) fn classify_intent(&self, arguments: Value) -> Result<Value, String> {
        let input = required_string(&arguments, "input")?;
        let result = crate::features::catalog::classify_intent_impl(&input);
        Ok(json!({
            "detected_type": result.detected_type,
            "recommended_app_id": result.recommended_app_id,
            "reason": result.reason,
        }))
    }

    // ------------------------------------------------------------ Genérica

    /// Despacho genérico **acotado**: solo acepta combinaciones
    /// (app, acción) que el puente ya sabe traducir. No hay forma de
    /// ejecutar procesos arbitrarios.
    pub(super) async fn dispatch(&self, arguments: Value) -> Result<Value, String> {
        let target = required_string(&arguments, "target_app")?;
        let action = required_string(&arguments, "action")?;
        let payload = arguments
            .get("payload")
            .cloned()
            .unwrap_or_else(|| json!({}));

        let tool = match (target.as_str(), action.as_str()) {
            ("luna", "enqueue_download") => "luna_download",
            ("luna", "analyze_url") => "luna_analyze",
            ("luna", "open_folder") => "luna_open_folder",
            ("luna", "focus") => "luna_focus",
            ("prisma", "remote") => "prisma_control",
            _ => return Err(format!("Combinación no permitida: {target}/{action}")),
        };
        let spec = self.specs.iter().find(|spec| spec.name == tool).unwrap();
        crate::features::mcp::validation::validate(&payload, &spec.schema)?;
        match tool {
            "luna_download" => self.luna_download(payload).await,
            "luna_analyze" => self.luna_analyze(payload).await,
            "luna_open_folder" => self.luna_open_folder(payload).await,
            "luna_focus" => self.luna_focus().await,
            "prisma_control" => self.prisma_control(payload).await,
            _ => unreachable!(),
        }
    }
}
