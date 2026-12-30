// El receptor LAN y la validación del canal emparejado corren en el PC. En
// Android este módulo conserva el contrato compartido y las funciones del QR,
// pero el receptor no se compila en runtime: las funciones de solo escritorio
// no se marcan como error, solo se omiten.
#![cfg_attr(target_os = "android", allow(dead_code))]

//! Vinculación explícita teléfono ↔ PC y receptor LAN autenticado.
//!
//! El QR es efímero y nunca contiene claves MCP. El receptor atiende tres
//! cosas distintas, con reglas separadas: intercambio de invitación, consulta
//! de estado de solo lectura y despacho de una orden hacia una app del PC.
//! Ninguna orden se ejecuta sin la credencial del teléfono; el beacon solo
//! acredita que un dispositivo existe, nunca que esté autorizado.

mod pairing;
mod router;
mod server;
#[cfg(test)]
mod tests;

pub use pairing::{
    authorize, cancel, claim, claim_code, create, linked_remaining, listening,
    paired_device_names, parse_invitation, pc_name, revoke_all, status,
};
#[cfg(target_os = "android")]
pub use pairing::{connect, connected_status, dispatch, set_store};
pub use router::{
    CANONICAL_DISPATCH_ROUTE, LanDecision, LanRequest, LanRoute, PAIRED_PROTOCOL, decide,
    is_legacy_dispatch_route,
};
pub use server::{DispatchFuture, Dispatcher, read_request, serve};
