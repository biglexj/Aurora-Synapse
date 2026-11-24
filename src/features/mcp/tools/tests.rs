use super::*;


    #[tokio::test]
    async fn rechaza_argumentos_invalidos_antes_de_producir_efectos() {
        let registry = ToolRegistry::with_opener(Arc::new(|_| panic!("no debe abrir la app")));
        for (name, arguments) in [
            (
                "prisma_play",
                json!({"file_path": "no-existe.mp3", "autoplay": "false"}),
            ),
            (
                "upscaler_scale",
                json!({"input_path": "no-existe.png", "scale": 8}),
            ),
            (
                "luna_download",
                json!({"url": "https://example.com", "media_type": "texto"}),
            ),
            ("luna_download", json!({"url": "file:///C:/private.txt"})),
            (
                "luna_download",
                json!({"url": "https://example.com", "extra": true}),
            ),
            ("luna_open_folder", json!({"path": "../../no-existe"})),
            (
                "dispatch",
                json!({"target_app": "luna", "action": "enqueue_download", "payload": {}}),
            ),
            (
                "dispatch",
                json!({"target_app": "prisma", "action": "remote", "payload": {"command": "mouse_click"}}),
            ),
        ] {
            assert_eq!(
                registry.call(name, arguments).await["isError"],
                true,
                "{name}"
            );
        }
    }

    #[tokio::test]
    async fn http_200_con_rechazo_de_app_no_es_exito() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let worker = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 4096];
            let _ = socket.read(&mut request).await.unwrap();
            let body = r#"{"success":false,"message":"cola bloqueada"}"#;
            socket
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
        });
        let result = http_post_json(port, "/reject", json!({})).await;
        assert!(result.unwrap_err().contains("cola bloqueada"));
        worker.await.unwrap();
    }

    #[test]
    fn el_catalogo_no_publica_herramientas_inexistentes() {
        let registry = ToolRegistry::new();
        for spec in &registry.specs {
            assert!(registry.exists(spec.name));
        }
        assert!(!registry.exists("wintts_speak"));
        assert!(!registry.exists("elytesia_practice"));
        assert!(!registry.exists("mouzi_organize"));
        assert!(!registry.exists("lyraflow_dictate"));
    }

    /// Contrato con el consumidor MCP de Ely Intelligence.
    ///
    /// Los nombres son públicos: el backend los publica como `synapse.<nombre>`
    /// y las skills los referencian por nombre. Si cambia uno, hay que
    /// recordinar el contrato antes de cambiarlo aquí.
    #[test]
    fn el_catalogo_publica_exactamente_el_contrato_acordado() {
        let registry = ToolRegistry::new();
        let listado = registry.list();
        let mut publicados: Vec<&str> = listado
            .iter()
            .map(|tool| tool["name"].as_str().unwrap_or_default())
            .collect();
        publicados.sort_unstable();

        let mut esperados = vec![
            "gallery_devices",
            "gallery_status",
            "gallery_list",
            "gallery_download",
            "gallery_send",
            "apps_list",
            "classify_intent",
            "luna_analyze",
            "luna_download",
            "luna_focus",
            "luna_open_folder",
            "luna_status",
            "prisma_control",
            "prisma_play",
            "prisma_playback",
            "prisma_status",
            "dispatch",
            "upscaler_models",
            "upscaler_status",
            "upscaler_scale",
            "davinciflow_status",
            "davinciflow_templates",
            "davinciflow_capture",
            "davinciflow_fetch_media",
            "davinciflow_create_fusion_effect",
            "davinciflow_insert_native_title",
            "davinciflow_write_subtitles",
        ];
        esperados.sort_unstable();

        assert_eq!(publicados, esperados);
    }

    /// Clasificación de solo lectura acordada con el consumidor.
    ///
    /// El cliente decide si pide confirmación a partir de `readOnlyHint`, así
    /// que mover una herramienta entre estos dos grupos cambia la experiencia
    /// del usuario: se avisa antes de tocarla.
    #[test]
    fn la_clasificacion_de_solo_lectura_es_la_acordada() {
        let registry = ToolRegistry::new();
        let listado = registry.list();

        let mut solo_lectura: Vec<&str> = listado
            .iter()
            .filter(|tool| tool["annotations"]["readOnlyHint"] == Value::Bool(true))
            .map(|tool| tool["name"].as_str().unwrap_or_default())
            .collect();
        solo_lectura.sort_unstable();

        let mut esperados = vec![
            "gallery_devices",
            "gallery_status",
            "gallery_list",
            "apps_list",
            "classify_intent",
            "luna_analyze",
            "luna_status",
            "prisma_playback",
            "prisma_status",
            "upscaler_models",
            "upscaler_status",
            "davinciflow_status",
            "davinciflow_templates",
            "davinciflow_capture",
        ];
        esperados.sort_unstable();

        assert_eq!(solo_lectura, esperados);
    }

    #[test]
    fn las_anotaciones_son_camel_case() {
        let registry = ToolRegistry::new();
        let tools = registry.list();
        let luna_download = tools
            .iter()
            .find(|tool| tool["name"] == "luna_download")
            .expect("luna_download está en el catálogo");
        assert_eq!(luna_download["annotations"]["readOnlyHint"], false);
        assert_eq!(luna_download["annotations"]["destructiveHint"], false);

        let luna_status = tools
            .iter()
            .find(|tool| tool["name"] == "luna_status")
            .expect("luna_status está en el catálogo");
        assert_eq!(luna_status["annotations"]["readOnlyHint"], true);
    }

    #[test]
    fn el_esquema_declara_campos_obligatorios() {
        let registry = ToolRegistry::new();
        let tools = registry.list();
        let luna_download = tools
            .iter()
            .find(|tool| tool["name"] == "luna_download")
            .expect("luna_download está en el catálogo");
        assert_eq!(luna_download["inputSchema"]["type"], "object");
        assert!(luna_download["inputSchema"]["required"]
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value == "url"));
    }

    #[tokio::test]
    async fn una_herramienta_inexistente_devuelve_error() {
        let registry = ToolRegistry::new();
        let result = registry.call("no_existe", json!({})).await;
        assert_eq!(result["isError"], true);
    }

    #[tokio::test]
    async fn prisma_control_rechaza_verbos_no_permitidos() {
        let registry = ToolRegistry::new();
        let result = registry
            .call("prisma_control", json!({ "command": "rm -rf" }))
            .await;
        assert_eq!(result["isError"], true);
    }

    #[tokio::test]
    async fn dispatch_rechaza_combinaciones_no_permitidas() {
        let registry = ToolRegistry::new();
        let result = registry
            .call(
                "dispatch",
                json!({ "target_app": "wintts", "action": "speak" }),
            )
            .await;
        assert_eq!(result["isError"], true);
    }
