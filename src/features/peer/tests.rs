use super::pairing::{
    Invitation, Peer, authorize, claim, digest, parse_invitation, random, state,
};
use super::router::{
    CANONICAL_DISPATCH_ROUTE, LanDecision, LanRequest, LanRoute, PAIRED_PROTOCOL, decide,
    is_legacy_dispatch_route,
};
use super::server::{
    DispatchFuture, Dispatcher, GalleryPairer, pair_gallery_from_invitation, read_request, serve,
    serve_with_gallery, status_body,
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Serializa las pruebas que mutan el estado global de emparejamiento.
static STATE_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn gallery_qr_rejects_web_origins_and_non_local_peers() {
    let base = LanRequest {
        method: "POST",
        path: "/pair/gallery",
        origin: None,
        local_peer: true,
        authorization: None,
    };
    assert_eq!(decide(base), LanDecision::Allow(LanRoute::GalleryPair));
    assert!(matches!(
        decide(LanRequest {
            origin: Some("http://ejemplo.test"),
            ..base
        }),
        LanDecision::Reject { status: 403, .. }
    ));
    assert!(matches!(
        decide(LanRequest {
            local_peer: false,
            ..base
        }),
        LanDecision::Reject { status: 403, .. }
    ));
    assert_eq!(status_body()["gallery_qr_pairing"], true);
}

#[test]
fn gallery_qr_http_is_one_use_and_targets_only_the_scanning_phone() {
    let _guard = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let ticket = random().unwrap();
        state().lock().unwrap().invitation = Some(Invitation {
            ticket: ticket.clone(),
            expires: Instant::now() + Duration::from_secs(60),
        });
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&calls);
        let pairer: GalleryPairer = Arc::new(move |address, code| {
            recorded
                .lock()
                .unwrap()
                .push((address.to_owned(), code.to_owned()));
            Box::pin(async { Ok(json!({"paired": true})) })
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(serve_with_gallery(
            listener,
            recording(Arc::new(Mutex::new(Vec::new())), None),
            pairer,
        ));
        let mut payload =
            json!({"ticket": ticket, "device_name": "Super Galería", "code": "123456"});
        // No se permite introducir una URL de devolución arbitraria.
        payload["address"] = json!("http://192.168.1.77:1234");
        assert_eq!(
            http(address, &order("/pair/gallery", None, &payload.to_string()))
                .await
                .0,
            400
        );
        assert!(calls.lock().unwrap().is_empty());
        payload.as_object_mut().unwrap().remove("address");
        let (status, body) = http(address, &order("/pair/gallery", None, &payload.to_string())).await;
        assert_eq!(status, 200);
        let response: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(response["gallery_paired"], true);
        assert!(response.get("token").is_none());
        assert_eq!(
            *calls.lock().unwrap(),
            vec![("http://127.0.0.1:49288".to_string(), "123456".to_string())]
        );
        assert_eq!(
            http(address, &order("/pair/gallery", None, &payload.to_string()))
                .await
                .0,
            400
        );
        assert_eq!(calls.lock().unwrap().len(), 1);
        server.abort();
    });
}

#[test]
fn gallery_qr_never_reports_success_without_library_authorization() {
    let _guard = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for result in [
            Err("El teléfono no responde".to_string()),
            Ok(json!({"paired": false})),
        ] {
            let ticket = random().unwrap();
            state().lock().unwrap().invitation = Some(Invitation {
                ticket: ticket.clone(),
                expires: Instant::now() + Duration::from_secs(60),
            });
            let pairer: GalleryPairer = Arc::new(move |_, _| {
                let result = result.clone();
                Box::pin(async move { result })
            });
            let payload =
                json!({"ticket": ticket, "device_name": "Super Galería", "code": "123456"});
            assert!(
                pair_gallery_from_invitation("127.0.0.1".parse().unwrap(), payload, &pairer)
                    .await
                    .is_err()
            );
        }
    });
}

#[test]
fn expired_gallery_qr_never_calls_the_phone() {
    let _guard = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let ticket = random().unwrap();
        state().lock().unwrap().invitation = Some(Invitation {
            ticket: ticket.clone(),
            expires: Instant::now() - Duration::from_secs(1),
        });
        let pairer: GalleryPairer =
            Arc::new(|_, _| panic!("Una invitación caducada no puede autorizar la galería"));
        let payload = json!({"ticket": ticket, "device_name": "Super Galería", "code": "123456"});
        assert!(
            pair_gallery_from_invitation("127.0.0.1".parse().unwrap(), payload, &pairer)
                .await
                .is_err()
        );
    });
}

#[test]
fn invitation_is_one_use_and_requires_bearer() {
    let _guard = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let ticket = random().unwrap();
    state().lock().unwrap().invitation = Some(Invitation {
        ticket: ticket.clone(),
        expires: Instant::now() + Duration::from_secs(60),
    });
    assert!(claim(&"0".repeat(64), "Phone").is_err());
    let accepted = claim(&ticket, "Phone").unwrap();
    assert!(claim(&ticket, "Phone").is_err());
    assert!(!authorize(None));
    assert!(authorize(Some(&format!(
        "Bearer {}",
        accepted["token"].as_str().unwrap()
    ))));
    state().lock().unwrap().invitation = Some(Invitation {
        ticket: ticket.clone(),
        expires: Instant::now() - Duration::from_secs(1),
    });
    assert!(claim(&ticket, "Phone").is_err());
}

#[test]
fn qr_only_accepts_our_protocol_and_private_receiver() {
    let ticket = "a".repeat(64);
    let raw = format!(
        "aurora-synapse://pair?v=1&address=http%3A%2F%2F192.168.1.4%3A49295&ticket={ticket}"
    );
    assert!(parse_invitation(&raw).is_ok());
    assert!(parse_invitation(&raw.replace("192.168.1.4", "8.8.8.8")).is_err());
    assert!(parse_invitation(&raw.replace("49295", "49296")).is_err());
    assert!(parse_invitation(&(raw.clone() + "&v=1")).is_err());
    assert!(parse_invitation(&raw.replace("aurora-synapse", "https")).is_err());
}

#[tokio::test]
async fn reads_fragmented_body_and_rejects_ambiguous_lengths() {
    use tokio::io::AsyncWriteExt;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let writer = tokio::spawn(async move {
        let mut client = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        client
            .write_all(b"POST /pair/claim HTTP/1.1\r\nContent-Length: 2\r\n\r\n{")
            .await
            .unwrap();
        tokio::task::yield_now().await;
        client.write_all(b"}").await.unwrap();
    });
    let (mut socket, _) = listener.accept().await.unwrap();
    assert!(read_request(&mut socket).await.unwrap().ends_with("{}"));
    writer.await.unwrap();
    let mut client = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    client
        .write_all(b"POST /pair/claim HTTP/1.1\r\nContent-Length: 0\r\nContent-Length: 2\r\n\r\n{}")
        .await
        .unwrap();
    let (mut socket, _) = listener.accept().await.unwrap();
    assert!(read_request(&mut socket).await.is_err());
}

fn request<'a>(method: &'a str, path: &'a str) -> LanRequest<'a> {
    LanRequest {
        method,
        path,
        origin: None,
        local_peer: true,
        authorization: None,
    }
}

#[test]
fn el_receptor_solo_atiende_a_la_red_local() {
    let decision = decide(LanRequest {
        local_peer: false,
        ..request("GET", "/status")
    });
    assert_eq!(
        decision,
        LanDecision::Reject {
            status: 403,
            body: serde_json::json!({"success": false, "error": "Solo se atiende a direcciones de la red local"})
        }
    );
}

#[test]
fn el_sondeo_y_el_estado_no_exigen_credencial() {
    assert_eq!(
        decide(request("OPTIONS", "/paired/dispatch")),
        LanDecision::Allow(LanRoute::Options)
    );
    assert_eq!(
        decide(request("GET", "/status")),
        LanDecision::Allow(LanRoute::Status)
    );
}

#[test]
fn las_rutas_del_telefono_no_aceptan_origen_web() {
    let decision = decide(LanRequest {
        origin: Some("http://ejemplo.test"),
        ..request("POST", "/pair/claim")
    });
    assert!(matches!(decision, LanDecision::Reject { status: 403, .. }));
    let decision = decide(LanRequest {
        origin: Some("http://ejemplo.test"),
        ..request("GET", "/paired/status")
    });
    assert!(matches!(decision, LanDecision::Reject { status: 403, .. }));
}

#[test]
fn el_despacho_exige_credencial_tambien_en_las_rutas_heredadas() {
    for path in ["/paired/dispatch", "/synapse", "/dispatch"] {
        let decision = decide(request("POST", path));
        match decision {
            LanDecision::Reject { status, body } => {
                assert_eq!(status, 401);
                assert_eq!(body["success"], false);
                assert_eq!(body["canonical_route"], CANONICAL_DISPATCH_ROUTE);
                assert_eq!(body["legacy_route"], is_legacy_dispatch_route(path));
            }
            other => panic!("{path} no debe ejecutar sin credencial: {other:?}"),
        }
    }
}

#[test]
fn con_credencial_valida_el_despacho_por_cualquier_ruta() {
    let _guard = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let ticket = random().unwrap();
    state().lock().unwrap().invitation = Some(Invitation {
        ticket: ticket.clone(),
        expires: Instant::now() + Duration::from_secs(60),
    });
    let accepted = claim(&ticket, "Phone").unwrap();
    let token = format!("Bearer {}", accepted["token"].as_str().unwrap());
    for path in ["/paired/dispatch", "/synapse", "/dispatch"] {
        let decision = decide(LanRequest {
            authorization: Some(&token),
            ..request("POST", path)
        });
        assert_eq!(
            decision,
            LanDecision::Allow(LanRoute::Dispatch),
            "{path} con credencial válida"
        );
    }
    let expired = format!("Bearer {}", "a".repeat(64));
    let decision = decide(LanRequest {
        authorization: Some(&expired),
        ..request("POST", "/paired/dispatch")
    });
    assert!(matches!(decision, LanDecision::Reject { status: 401, .. }));
}

#[test]
fn una_ruta_desconocida_no_ejecuta_nada() {
    let decision = decide(request("POST", "/apagar"));
    assert!(matches!(decision, LanDecision::Reject { status: 404, .. }));
}

// ── Receptor HTTP real: comprueba la transición de las rutas LAN ──

fn pairing_token() -> String {
    let _guard = STATE_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let ticket = random().unwrap();
    state().lock().unwrap().invitation = Some(Invitation {
        ticket: ticket.clone(),
        expires: Instant::now() + Duration::from_secs(60),
    });
    let accepted = claim(&ticket, "Phone").unwrap();
    accepted["token"].as_str().unwrap().to_string()
}

fn recording(
    calls: Arc<Mutex<Vec<(String, String)>>>,
    error: Option<&'static str>,
) -> Dispatcher {
    Arc::new(move |app_id: &str, content: &str| {
        let calls = Arc::clone(&calls);
        let app_id = app_id.to_string();
        let content = content.to_string();
        let future: DispatchFuture = Box::pin(async move {
            calls
                .lock()
                .unwrap_or_else(|lock| lock.into_inner())
                .push((app_id.clone(), content));
            match error {
                Some(error) => Err(error.to_string()),
                None => Ok(format!("{app_id} recibió la orden")),
            }
        });
        future
    })
}

async fn receiver(
    error: Option<&'static str>,
) -> (
    std::net::SocketAddr,
    Arc<Mutex<Vec<(String, String)>>>,
    tokio::task::JoinHandle<()>,
) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(serve(listener, recording(Arc::clone(&calls), error)));
    (address, calls, task)
}

async fn http(address: std::net::SocketAddr, raw: &str) -> (u16, String) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
    socket.write_all(raw.as_bytes()).await.unwrap();
    let mut data = Vec::new();
    socket.read_to_end(&mut data).await.unwrap();
    let text = String::from_utf8(data).unwrap();
    let status = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap()
        .parse()
        .unwrap();
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
        .unwrap_or_default();
    (status, body)
}

fn order(path: &str, authorization: Option<&str>, body: &str) -> String {
    let auth = authorization
        .map(|token| format!("Authorization: Bearer {token}\r\n"))
        .unwrap_or_default();
    format!(
        "POST {path} HTTP/1.1\r\nHost: receptor\r\nContent-Type: application/json\r\n{auth}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn el_receptor_http_exige_credencial_y_ejecuta_una_sola_vez() {
    let token = pairing_token();
    let (address, calls, task) = receiver(None).await;
    let body = r#"{"app_id":"prisma","content":"https://ejemplo.test/video"}"#;

    // Las rutas heredadas ya no ejecutan nada sin la credencial del teléfono.
    for path in ["/paired/dispatch", "/synapse", "/dispatch"] {
        let (status, response) = http(address, &order(path, None, body)).await;
        assert_eq!(status, 401, "{path} no debe ejecutar sin credencial");
        let response: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(response["canonical_route"], CANONICAL_DISPATCH_ROUTE);
        assert_eq!(response["legacy_route"], is_legacy_dispatch_route(path));
    }
    assert!(
        calls
            .lock()
            .unwrap_or_else(|lock| lock.into_inner())
            .is_empty(),
        "ninguna orden puede ejecutarse sin credencial"
    );

    // Con credencial: una llamada por orden y resultado real de la app.
    for (path, deprecated) in [
        ("/paired/dispatch", false),
        ("/synapse", true),
        ("/dispatch", true),
    ] {
        let (status, response) = http(address, &order(path, Some(&token), body)).await;
        assert_eq!(status, 200, "{path}");
        let response: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(response["status"], "ok");
        assert_eq!(response["app_id"], "prisma");
        assert_eq!(response["delivery"], "accepted");
        assert_eq!(response["verified"], false);
        assert_eq!(response["deprecated"], deprecated, "{path}");
    }
    let recorded = calls
        .lock()
        .unwrap_or_else(|lock| lock.into_inner())
        .clone();
    assert_eq!(
        recorded.len(),
        3,
        "cada petición autorizada produce exactamente una orden"
    );
    assert!(
        recorded
            .iter()
            .all(|(app, content)| app == "prisma" && content == "https://ejemplo.test/video")
    );

    // Un cliente heredado que ya tiene credencial conserva sus alias
    // `app`/`url`; no se le obliga a cambiar el cuerpo para seguir usando
    // la ruta antigua.
    let legacy_body = r#"{"app":"luna","url":"https://ejemplo.test/audio"}"#;
    let (status, response) = http(address, &order("/synapse", Some(&token), legacy_body)).await;
    assert_eq!(status, 200);
    let response: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(response["app_id"], "luna");
    assert_eq!(response["deprecated"], true);
    let recorded = calls
        .lock()
        .unwrap_or_else(|lock| lock.into_inner())
        .clone();
    assert_eq!(
        recorded.last(),
        Some(&(
            "luna".to_string(),
            "https://ejemplo.test/audio".to_string()
        ))
    );
    task.abort();
}

#[tokio::test]
async fn el_receptor_http_completa_el_intercambio_y_el_estado() {
    let guard = STATE_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let ticket = random().unwrap();
    state().lock().unwrap().invitation = Some(Invitation {
        ticket: ticket.clone(),
        expires: Instant::now() + Duration::from_secs(60),
    });
    let (address, calls, task) = receiver(None).await;

    let claim_body = format!(r#"{{"ticket":"{ticket}","device_name":"Motorola"}}"#);
    let (status, response) = http(address, &order("/pair/claim", None, &claim_body)).await;
    assert_eq!(status, 200);
    let response: Value = serde_json::from_str(&response).unwrap();
    let token = response["token"].as_str().unwrap().to_string();

    // El mismo ticket no se puede canjear dos veces.
    let (status, _) = http(address, &order("/pair/claim", None, &claim_body)).await;
    assert_eq!(status, 400);
    drop(guard);

    let (status, response) = http(
        address,
        &format!(
            "GET /paired/status HTTP/1.1\r\nHost: receptor\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        ),
    )
    .await;
    assert_eq!(status, 200);
    let response: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(response["success"], true);
    assert!(
        response["pc_name"]
            .as_str()
            .is_some_and(|name| !name.is_empty())
    );
    assert!(
        response["expires_in"]
            .as_u64()
            .is_some_and(|seconds| seconds > 0)
    );
    assert_eq!(response["protocol"], PAIRED_PROTOCOL);

    let (status, response) = http(
        address,
        "GET /status HTTP/1.1\r\nHost: receptor\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert_eq!(status, 200);
    let response: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(response["status"], "online");
    assert_eq!(response["version"], env!("CARGO_PKG_VERSION"));

    let (status, _) = http(
        address,
        "OPTIONS /paired/dispatch HTTP/1.1\r\nHost: receptor\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert_eq!(status, 204);
    let (status, _) = http(
        address,
        "GET /desconocida HTTP/1.1\r\nHost: receptor\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert_eq!(status, 404);
    assert!(
        calls
            .lock()
            .unwrap_or_else(|lock| lock.into_inner())
            .is_empty()
    );
    task.abort();
}

#[tokio::test]
async fn el_receptor_http_rechaza_origenes_web_y_ordenes_invalidas() {
    let token = pairing_token();
    let (address, calls, task) = receiver(None).await;
    let body = r#"{"app_id":"prisma","content":""}"#;
    let request = format!(
        "POST /paired/dispatch HTTP/1.1\r\nHost: receptor\r\nOrigin: http://malicioso.test\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let (status, _) = http(address, &request).await;
    assert_eq!(status, 403, "un navegador no puede suplantar al teléfono");

    let invalid = r#"{"content":"sin app"}"#;
    let (status, response) = http(
        address,
        &order("/paired/dispatch", Some(&token), invalid),
    )
    .await;
    assert_eq!(status, 400);
    let response: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(response["delivery"], "rejected");
    assert!(
        calls
            .lock()
            .unwrap_or_else(|lock| lock.into_inner())
            .is_empty()
    );
    task.abort();
}

#[tokio::test]
async fn un_rechazo_de_la_app_se_propaga_sin_segundo_intento() {
    let token = pairing_token();
    let (address, calls, task) =
        receiver(Some("Luna Fetch no está instalada en este equipo")).await;
    let body = r#"{"app_id":"luna","content":""}"#;
    let (status, response) = http(address, &order("/paired/dispatch", Some(&token), body)).await;
    assert_eq!(
        status, 200,
        "el rechazo de la app es un resultado, no un fallo de transporte"
    );
    let response: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(response["status"], "error");
    assert_eq!(response["delivery"], "rejected");
    assert_eq!(
        response["message"],
        "Luna Fetch no está instalada en este equipo"
    );
    assert_eq!(
        calls
            .lock()
            .unwrap_or_else(|lock| lock.into_inner())
            .len(),
        1,
        "un rechazo no se reintenta"
    );
    task.abort();
}

#[tokio::test]
async fn una_credencial_vencida_no_ejecuta() {
    let guard = STATE_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let token = "b".repeat(64);
    state().lock().unwrap().peers.insert(
        digest(&token),
        Peer {
            name: "Phone".into(),
            expires: Instant::now() - Duration::from_secs(1),
        },
    );
    drop(guard);
    let (address, calls, task) = receiver(None).await;
    let body = r#"{"app_id":"prisma","content":""}"#;
    let (status, _) = http(address, &order("/paired/dispatch", Some(&token), body)).await;
    assert_eq!(status, 401);
    assert!(
        calls
            .lock()
            .unwrap_or_else(|lock| lock.into_inner())
            .is_empty()
    );
    task.abort();
}

#[test]
fn paired_mirror_requires_local_peer_no_origin_and_valid_token() {
    let _guard = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let token = "c".repeat(64);
    state().lock().unwrap().peers.insert(
        digest(&token),
        Peer {
            name: "Phone".into(),
            expires: Instant::now() + Duration::from_secs(60),
        },
    );
    let bearer = format!("Bearer {token}");
    let base = LanRequest {
        method: "POST",
        path: "/paired/mirror",
        origin: None,
        local_peer: true,
        authorization: Some(&bearer),
    };
    assert_eq!(decide(base), LanDecision::Allow(LanRoute::Mirror));
    assert!(matches!(
        decide(LanRequest {
            authorization: None,
            ..base
        }),
        LanDecision::Reject { status: 401, .. }
    ));
    assert!(matches!(
        decide(LanRequest {
            origin: Some("http://malicioso.test"),
            ..base
        }),
        LanDecision::Reject { status: 403, .. }
    ));
    assert!(matches!(
        decide(LanRequest {
            local_peer: false,
            ..base
        }),
        LanDecision::Reject { status: 403, .. }
    ));
}

#[test]
fn pairing_by_six_digit_code_is_single_use_and_authorizes_peer() {
    let _guard = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let ticket = random().unwrap();
    {
        let mut s = state().lock().unwrap();
        s.invitation = Some(Invitation {
            ticket,
            expires: Instant::now() + Duration::from_secs(60),
        });
        s.invitation_code = Some("482915".into());
    }
    assert!(super::pairing::claim_code("000000", "Moto").is_err());
    let claimed = super::pairing::claim_code("482 915", "Moto").unwrap();
    let token = claimed["token"].as_str().unwrap();
    assert_eq!(token.len(), 64);
    assert!(authorize(Some(&format!("Bearer {token}"))));
    // Código de un solo uso
    assert!(super::pairing::claim_code("482915", "Moto").is_err());
}

#[test]
fn wallpaper_route_allows_local_native_peers_and_blocks_web_origins() {
    let base = LanRequest {
        method: "GET",
        path: "/wallpaper",
        origin: None,
        local_peer: true,
        authorization: None,
    };
    assert_eq!(decide(base), LanDecision::Allow(LanRoute::Wallpaper));
    assert!(matches!(
        decide(LanRequest {
            origin: Some("https://sitio.test"),
            ..base
        }),
        LanDecision::Reject { status: 403, .. }
    ));
    assert!(matches!(
        decide(LanRequest {
            local_peer: false,
            ..base
        }),
        LanDecision::Reject { status: 403, .. }
    ));
}
