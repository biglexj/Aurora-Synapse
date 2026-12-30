//! Enrutado y autorización del receptor LAN de Synapse.

use serde_json::{Value, json};

/// Protocolo del canal emparejado. Se publica para que el teléfono y el frente
/// MCP distingan esta versión de las rutas LAN heredadas.
pub const PAIRED_PROTOCOL: &str = "synapse-lan-v1";

/// Rutas que atiende el receptor LAN de Synapse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanRoute {
    /// Intercambio de la invitación QR por una credencial de teléfono.
    PairClaim,
    /// Autoriza la biblioteca del teléfono que escanea la invitación del PC.
    GalleryPair,
    /// Consulta de estado del PC para un teléfono ya vinculado.
    PairedStatus,
    /// Despacho de una orden hacia una app del PC.
    Dispatch,
    /// Solicitud desde un teléfono vinculado para iniciar o detener el reflejo (`scrcpy`) en el PC.
    Mirror,
    /// Miniatura del fondo de pantalla activo del PC para la tarjeta de dispositivo en el móvil.
    Wallpaper,
    /// Estado informativo del PC. No ejecuta ninguna acción.
    Status,
    /// Sondeo CORS. No ejecuta ninguna acción.
    Options,
    /// Ruta desconocida.
    Unknown,
}

/// Ruta canónica del despacho hacia el PC.
///
/// Las rutas heredadas `/synapse` y `/dispatch` ejecutan exactamente lo mismo,
/// pero se marcan como obsoletas: un cliente que ya tiene credencial sigue
/// funcionando por ellas y recibe el aviso de migración en la respuesta.
pub const CANONICAL_DISPATCH_ROUTE: &str = "/paired/dispatch";

/// Rutas heredadas que ejecutaban el despacho sin autenticación.
pub fn is_legacy_dispatch_route(path: &str) -> bool {
    matches!(path, "/synapse" | "/dispatch")
}

/// Petición tal y como llega al receptor LAN.
#[derive(Debug, Clone, Copy)]
pub struct LanRequest<'a> {
    pub method: &'a str,
    pub path: &'a str,
    /// Cabecera `Origin`, presente cuando la petición viene de un navegador.
    pub origin: Option<&'a str>,
    /// Si el par está en la red local.
    pub local_peer: bool,
    /// Cabecera `Authorization` con la credencial del teléfono.
    pub authorization: Option<&'a str>,
}

/// Decisión del receptor frente a una petición.
#[derive(Debug, Clone, PartialEq)]
pub enum LanDecision {
    /// Ejecutar la ruta indicada.
    Allow(LanRoute),
    /// Responder sin ejecutar nada.
    Reject { status: u16, body: Value },
}

/// Decide la ruta y la autorización de una petición del receptor LAN.
///
/// Reglas, en orden:
/// 1. `OPTIONS` es siempre un sondeo sin efectos.
/// 2. Solo se atiende a direcciones de la red local.
/// 3. `GET /status` es informativo y no ejecuta acciones.
/// 4. El intercambio de invitación y las rutas del teléfono emparejado no
///    aceptan orígenes web: un navegador no puede suplantar al teléfono.
/// 5. El despacho exige la credencial del teléfono, también en las rutas
///    heredadas. Un cliente sin credencial no ejecuta acciones: recibe un
///    `401` con la ruta canónica y el motivo.
pub fn decide(request: LanRequest) -> LanDecision {
    let LanRequest {
        method,
        path,
        origin,
        local_peer,
        authorization,
    } = request;

    if method == "OPTIONS" {
        return LanDecision::Allow(LanRoute::Options);
    }
    if !local_peer {
        return LanDecision::Reject {
            status: 403,
            body: json!({"success": false, "error": "Solo se atiende a direcciones de la red local"}),
        };
    }

    let route = match (method, path) {
        ("POST", "/pair/claim") => LanRoute::PairClaim,
        ("POST", "/pair/gallery") => LanRoute::GalleryPair,
        ("GET", "/paired/status") => LanRoute::PairedStatus,
        ("POST", "/paired/dispatch") | ("POST", "/synapse") | ("POST", "/dispatch") => {
            LanRoute::Dispatch
        }
        ("POST", "/paired/mirror") => LanRoute::Mirror,
        ("GET", "/wallpaper") => LanRoute::Wallpaper,
        ("GET", "/status") => LanRoute::Status,
        _ => LanRoute::Unknown,
    };

    match route {
        LanRoute::Options | LanRoute::Status => LanDecision::Allow(route),
        LanRoute::Unknown => LanDecision::Reject {
            status: 404,
            body: json!({"success": false, "error": "Ruta desconocida"}),
        },
        LanRoute::PairClaim | LanRoute::GalleryPair | LanRoute::Wallpaper => {
            if origin.is_some() {
                return LanDecision::Reject {
                    status: 403,
                    body: json!({"success": false, "error": "No se aceptan orígenes web"}),
                };
            }
            LanDecision::Allow(route)
        }
        LanRoute::PairedStatus | LanRoute::Dispatch | LanRoute::Mirror => {
            if origin.is_some() {
                return LanDecision::Reject {
                    status: 403,
                    body: json!({"success": false, "error": "No se aceptan orígenes web"}),
                };
            }
            if !super::pairing::authorize(authorization) {
                return LanDecision::Reject {
                    status: 401,
                    body: json!({
                        "success": false,
                        "error": "Falta la credencial del teléfono emparejado",
                        "canonical_route": CANONICAL_DISPATCH_ROUTE,
                        "legacy_route": is_legacy_dispatch_route(path),
                        "hint": "Escanea de nuevo el QR del PC para vincular este teléfono",
                    }),
                };
            }
            LanDecision::Allow(route)
        }
    }
}
