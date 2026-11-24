use super::*;
use crate::features::mcp::tools::ToolRegistry;

    fn state() -> Arc<McpState> {
        Arc::new(McpState {
            sessions: Arc::new(SessionStore::default()),
            tools: ToolRegistry::new(),
            api_key: None,
            opener: Arc::new(|_uri| Ok(())),
        })
    }

    #[tokio::test]
    async fn nunca_escucha_mcp_en_toda_la_red() {
        assert!(serve_http(state(), "0.0.0.0:0").await.is_err());
    }

    #[tokio::test]
    async fn rechaza_origenes_web_ajenos_y_sesiones_caducadas() {
        let port = serve_http(state(), "127.0.0.1:0").await.unwrap();
        let client = reqwest::Client::new();
        let url = format!("http://127.0.0.1:{port}/mcp");
        let response = client
            .post(&url)
            .header("Origin", "https://example.com")
            .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 403);
        let response = client
            .post(&url)
            .header("Mcp-Session-Id", "sesion-inexistente")
            .json(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 404);
    }

    #[tokio::test]
    async fn initialize_devuelve_sesion_y_capacidades() {
        let state = state();
        let (payload, headers) = handle_rpc(
            &state,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"test"}}}"#,
            None,
        )
        .await;

        assert_eq!(payload["result"]["protocolVersion"], "2025-06-18");
        assert!(headers.iter().any(|(name, _)| *name == "Mcp-Session-Id"));
    }

    #[tokio::test]
    async fn tools_list_publica_el_catalogo() {
        let state = state();
        let (payload, _) = handle_rpc(
            &state,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            None,
        )
        .await;
        assert!(payload["result"]["tools"].as_array().unwrap().len() > 0);
    }

    #[tokio::test]
    async fn recursos_publican_el_mismo_contrato_por_http_y_rpc() {
        let state = state();
        let (listed, _) = handle_rpc(&state,
            r#"{"jsonrpc":"2.0","id":1,"method":"resources/list"}"#, None).await;
        assert_eq!(listed["result"]["resources"][0]["uri"], crate::features::mcp::capabilities::URI);
        let body = json!({"jsonrpc":"2.0","id":2,"method":"resources/read",
            "params":{"uri":crate::features::mcp::capabilities::URI}});
        let port = serve_http(state.clone(), "127.0.0.1:0").await.unwrap();
        let read: Value = reqwest::Client::new().post(format!("http://127.0.0.1:{port}/mcp"))
            .json(&body).send().await.unwrap().json().await.unwrap();
        let catalog: Value = serde_json::from_str(read["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(catalog, crate::features::mcp::capabilities::snapshot(&state.tools));
        let (unknown, _) = handle_rpc(&state,
            r#"{"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":"file:///secret"}}"#, None).await;
        assert_eq!(unknown["error"]["code"], INVALID_PARAMS);
    }

    #[tokio::test]
    async fn capacidades_respetan_la_clave_del_puente() {
        let mut state = state();
        Arc::get_mut(&mut state).unwrap().api_key = Some("test-only-key".into());
        let port = serve_http(state, "127.0.0.1:0").await.unwrap();
        let client = reqwest::Client::new();
        let url = format!("http://127.0.0.1:{port}/mcp");
        let body = json!({"jsonrpc":"2.0","id":1,"method":"resources/list"});
        assert_eq!(client.post(&url).json(&body).send().await.unwrap().status().as_u16(), 401);
        assert_eq!(client.post(&url).bearer_auth("test-only-key").json(&body).send().await.unwrap().status().as_u16(), 200);
    }

    #[tokio::test]
    async fn una_herramienta_inexistente_es_error_de_parametros() {
        let state = state();
        let (payload, _) = handle_rpc(
            &state,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"no_existe","arguments":{}}}"#,
            None,
        )
        .await;
        assert_eq!(payload["error"]["code"], INVALID_PARAMS);
    }

    #[tokio::test]
    async fn las_notificaciones_no_producen_respuesta() {
        let state = state();
        let (payload, _) = handle_rpc(
            &state,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            None,
        )
        .await;
        assert!(payload.is_null());
    }

    // ── Ciclo de vida de la sesión ─────────────────────────────────────────

    #[tokio::test]
    async fn una_peticion_valida_renueva_y_una_rechazada_no() {
        let state = state();
        let id = state.sessions.create("cliente", protocol::PROTOCOL_VERSION);

        // Petición mal formada: se rechaza y NO cuenta como actividad.
        assert!(state.sessions.backdate(&id, Duration::from_secs(120)));
        let (payload, _) = handle_rpc(
            &state,
            r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#,
            Some(id.clone()),
        )
        .await;
        assert_eq!(payload["error"]["code"], protocol::INVALID_REQUEST);
        assert!(state.sessions.get(&id).unwrap().idle_seconds() >= 120);

        // Petición válida: renueva la actividad.
        let (payload, _) = handle_rpc(
            &state,
            r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
            Some(id.clone()),
        )
        .await;
        assert!(payload["error"].is_null());
        assert!(state.sessions.get(&id).unwrap().idle_seconds() < 5);
    }

    #[tokio::test]
    async fn dos_clientes_no_comparten_sesion() {
        let state = state();
        let (first, _) = handle_rpc(
            &state,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"agente-terminal"}}}"#,
            None,
        )
        .await;
        let (second, _) = handle_rpc(
            &state,
            r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"Ely Intelligence"}}}"#,
            None,
        )
        .await;
        assert!(first["result"]["serverInfo"].is_object());
        assert!(second["result"]["serverInfo"].is_object());

        let listado = state.sessions.list();
        let mut clientes: Vec<&str> = listado
            .iter()
            .map(|meta| meta.client.as_str())
            .collect();
        clientes.sort_unstable();
        assert_eq!(clientes, vec!["Ely Intelligence", "agente-terminal"]);
    }

    #[tokio::test]
    async fn reinitialize_no_deja_sesiones_fantasma() {
        let state = state();
        let (_, headers) = handle_rpc(
            &state,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"agente"}}}"#,
            None,
        )
        .await;
        let primera = headers
            .iter()
            .find(|(name, _)| *name == "Mcp-Session-Id")
            .map(|(_, value)| value.clone())
            .unwrap();
        assert_eq!(state.sessions.list().len(), 1);

        // El cliente reenvía su cabecera al reinitialize: la sesión anterior se
        // retira en lugar de quedar viva hasta caducar.
        let (_, headers) = handle_rpc(
            &state,
            r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"agente"}}}"#,
            Some(primera.clone()),
        )
        .await;
        let segunda = headers
            .iter()
            .find(|(name, _)| *name == "Mcp-Session-Id")
            .map(|(_, value)| value.clone())
            .unwrap();
        assert_ne!(primera, segunda);
        assert_eq!(state.sessions.list().len(), 1);
        assert!(!state.sessions.exists(&primera));
        assert!(state.sessions.exists(&segunda));
    }

    #[tokio::test]
    async fn un_404_explica_como_reiniciar() {
        let state = state();
        let port = serve_http(state.clone(), "127.0.0.1:0").await.unwrap();
        let client = reqwest::Client::new();
        let url = format!("http://127.0.0.1:{port}/mcp");
        let response = client
            .post(&url)
            .header("Mcp-Session-Id", "syn-mcp-inexistente")
            .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 404);
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"], "session_not_found");
        assert!(body["detail"].as_str().unwrap().contains("initialize"));
    }

    #[tokio::test]
    async fn initialize_reabre_la_sesion_tras_un_404() {
        let state = state();
        let port = serve_http(state.clone(), "127.0.0.1:0").await.unwrap();
        let client = reqwest::Client::new();
        let url = format!("http://127.0.0.1:{port}/mcp");

        // El cliente conserva la cabecera de la sesión caducada y reintenta.
        let response = client
            .post(&url)
            .header("Mcp-Session-Id", "syn-mcp-caducada")
            .json(&json!({
                "jsonrpc":"2.0","id":1,"method":"initialize",
                "params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"reconector"}}
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        let nueva = response
            .headers()
            .get("mcp-session-id")
            .expect("el initialize debe devolver una sesión nueva")
            .to_str()
            .unwrap()
            .to_string();
        assert_ne!(nueva, "syn-mcp-caducada");

        // Con la sesión nueva el cliente sigue trabajando.
        let response = client
            .post(&url)
            .header("Mcp-Session-Id", &nueva)
            .json(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        let body: Value = response.json().await.unwrap();
        assert!(body["result"]["tools"].as_array().unwrap().len() > 0);
    }

    /// Las instrucciones se inyectan en el prompt del modelo.
    ///
    /// Si prometen una app que no tiene herramientas, el agente intenta usarla
    /// y falla. Este test ata el texto a la realidad del catálogo.
    #[test]
    fn las_instrucciones_solo_prometen_apps_con_herramientas() {
        let con_herramientas: Vec<&str> = crate::features::mcp::routes::BRIDGE_TARGETS
            .iter()
            .filter(|(_, _, _, tools)| !tools.is_empty())
            .map(|(_, name, _, _)| *name)
            .collect();

        for nombre in &con_herramientas {
            assert!(
                INSTRUCTIONS.contains(nombre),
                "las instrucciones no mencionan {nombre}, que sí tiene herramientas"
            );
        }

        // La lista final de apps sin superficie debe coincidir exactamente con
        // las que el catálogo declara sin herramientas.
        let marcador = "sin superficie de invocación todavía, por tanto sin herramientas aquí:";
        let cola = INSTRUCTIONS
            .split(marcador)
            .nth(1)
            .expect("las instrucciones declaran la lista de apps sin superficie");
        let declaradas: Vec<&str> = cola
            .trim_end_matches('.')
            .split(", ")
            .map(|nombre| nombre.trim())
            .collect();

        let sin_herramientas: Vec<&str> = crate::features::mcp::routes::BRIDGE_TARGETS
            .iter()
            .filter(|(_, _, _, tools)| tools.is_empty())
            .map(|(_, name, _, _)| *name)
            .collect();

        assert_eq!(declaradas, sin_herramientas);
    }
