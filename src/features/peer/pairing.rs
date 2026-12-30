//! Estado de vinculación por código/QR y credenciales persistentes de teléfonos en LAN.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
#[cfg(not(test))]
use std::path::PathBuf;
use std::{
    collections::HashMap,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Duración de un vínculo persistente (365 días, revocable en cualquier momento desde Ajustes).
const PERSISTENT_PAIR_SECS: u64 = 365 * 24 * 3600;

static LISTENING: AtomicBool = AtomicBool::new(false);

pub(super) struct Invitation {
    pub(super) ticket: String,
    pub(super) expires: Instant,
}

pub(super) struct Peer {
    pub(super) name: String,
    pub(super) expires: Instant,
}

#[derive(Serialize, Deserialize)]
struct PersistedPeer {
    token_hash: String,
    name: String,
    expires_epoch: u64,
}

#[derive(Default)]
pub(super) struct Pairing {
    pub(super) invitation: Option<Invitation>,
    pub(super) invitation_code: Option<String>,
    pub(super) peers: HashMap<String, Peer>,
    pub(super) connected: Option<String>,
}

static STATE: OnceLock<Mutex<Pairing>> = OnceLock::new();

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(not(test))]
fn persisted_peers_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("biglexj").join("synapse").join("paired_peers.json"))
}

#[cfg(not(test))]
fn load_persisted_peers() -> HashMap<String, Peer> {
    let mut map = HashMap::new();
    let Some(path) = persisted_peers_path() else {
        return map;
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return map;
    };
    let Ok(entries) = serde_json::from_str::<Vec<PersistedPeer>>(&raw) else {
        return map;
    };
    let now_epoch = now_epoch_secs();
    let now_inst = Instant::now();
    for entry in entries {
        if entry.token_hash.len() == 64 && entry.expires_epoch > now_epoch {
            let remaining = entry.expires_epoch - now_epoch;
            map.insert(
                entry.token_hash,
                Peer {
                    name: entry.name,
                    expires: now_inst + Duration::from_secs(remaining),
                },
            );
        }
    }
    map
}

#[cfg(not(test))]
fn save_persisted_peers(peers: &HashMap<String, Peer>) {
    let Some(path) = persisted_peers_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let now_epoch = now_epoch_secs();
    let now_inst = Instant::now();
    let entries: Vec<PersistedPeer> = peers
        .iter()
        .filter_map(|(hash, peer)| {
            let rem = peer.expires.checked_duration_since(now_inst)?.as_secs();
            (rem > 0).then(|| PersistedPeer {
                token_hash: hash.clone(),
                name: peer.name.clone(),
                expires_epoch: now_epoch.saturating_add(rem),
            })
        })
        .collect();
    if let Ok(json) = serde_json::to_string_pretty(&entries) {
        let _ = std::fs::write(&path, json);
    }
}

#[cfg(test)]
fn load_persisted_peers() -> HashMap<String, Peer> {
    HashMap::new()
}

#[cfg(test)]
fn save_persisted_peers(_peers: &HashMap<String, Peer>) {}

pub(super) fn state() -> &'static Mutex<Pairing> {
    STATE.get_or_init(|| {
        let peers = load_persisted_peers();
        let connected = peers.keys().next().cloned();
        Mutex::new(Pairing {
            invitation: None,
            invitation_code: None,
            peers,
            connected,
        })
    })
}

fn random_six_digit_code() -> Result<String, String> {
    let mut bytes = [0u8; 4];
    getrandom::getrandom(&mut bytes).map_err(|_| "No se pudo generar código seguro")?;
    let val = u32::from_be_bytes(bytes) % 1_000_000;
    Ok(format!("{val:06}"))
}

pub fn listening() {
    LISTENING.store(true, Ordering::Relaxed);
}

pub(super) fn random() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|_| "No se pudo generar una conexión segura")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub(super) fn digest(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

pub fn pc_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC Synapse".into())
}

pub fn create() -> Result<Value, String> {
    if !LISTENING.load(Ordering::Relaxed) {
        return Err("El receptor LAN de este Synapse no está activo".into());
    }
    let ip = if let Some(lan_v4) = crate::features::mcp::devices::primary_lan_ipv4() {
        std::net::IpAddr::V4(lan_v4)
    } else {
        let socket = std::net::UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
        socket
            .connect("192.168.1.1:80")
            .map_err(|e| e.to_string())?;
        socket.local_addr().map_err(|e| e.to_string())?.ip()
    };
    if !crate::features::mcp::devices::local_address(ip) || ip.is_loopback() {
        return Err("Conecta el PC a una red local antes de generar el QR".into());
    }
    let ticket = random()?;
    let code = random_six_digit_code()?;
    let address = format!("http://{ip}:49295");
    let payload = format!(
        "aurora-synapse://pair?v=1&address={}&ticket={ticket}",
        urlencoding::encode(&address)
    );
    let svg = qrcode::QrCode::new(payload.as_bytes())
        .map_err(|e| e.to_string())?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(256, 256)
        .build();
    let mut state = state().lock().map_err(|_| "Conexión ocupada")?;
    state.invitation = Some(Invitation {
        ticket,
        expires: Instant::now() + Duration::from_secs(90),
    });
    state.invitation_code = Some(code.clone());
    Ok(json!({"svg": svg, "address": address, "code": code, "expires_in": 90}))
}

pub fn cancel() {
    if let Ok(mut state) = state().lock() {
        state.invitation = None;
        state.invitation_code = None;
    }
}

pub fn paired_device_names() -> Vec<String> {
    let Ok(state) = state().lock() else {
        return Vec::new();
    };
    let now = Instant::now();
    let mut names: Vec<String> = state
        .peers
        .values()
        .filter(|peer| peer.expires > now)
        .map(|peer| peer.name.clone())
        .collect();
    names.sort();
    names.dedup();
    names
}

pub fn revoke_all() {
    if let Ok(mut state) = state().lock() {
        state.peers.clear();
        state.connected = None;
        save_persisted_peers(&state.peers);
    }
}

pub fn status() -> Value {
    let state = state().lock().unwrap_or_else(|e| e.into_inner());
    let connected = state
        .connected
        .as_ref()
        .and_then(|key| state.peers.get(key))
        .filter(|peer| peer.expires > Instant::now());
    json!({
        "connected": connected.is_some(),
        "device_name": connected.map(|peer| &peer.name),
        "expires_in": state
            .invitation
            .as_ref()
            .map(|i| i.expires.saturating_duration_since(Instant::now()).as_secs())
            .unwrap_or(0)
    })
}

/// Segundos que le quedan a la credencial más reciente que llegó autenticada.
///
/// Es un dato informativo para el teléfono: permite avisar antes de reemparejar
/// en lugar de aparecer desconectado sin explicación.
pub fn linked_remaining() -> Option<u64> {
    let state = state().lock().ok()?;
    let key = state.connected.as_ref()?;
    let peer = state.peers.get(key)?;
    let now = Instant::now();
    (peer.expires > now).then(|| peer.expires.saturating_duration_since(now).as_secs())
}

fn finalize_claim(state: &mut Pairing, name: &str) -> Result<Value, String> {
    let token = random()?;
    let now = Instant::now();
    state.peers.retain(|_, peer| peer.expires > now);
    if state.peers.len() >= 16 {
        return Err("Hay demasiados teléfonos vinculados; desvincula dispositivos desde Ajustes → Conexiones".into());
    }
    let key = digest(&token);
    state.peers.insert(
        key,
        Peer {
            name: name.into(),
            expires: now + Duration::from_secs(PERSISTENT_PAIR_SECS),
        },
    );
    state.invitation = None;
    state.invitation_code = None;
    // Se muestra vinculado solo tras una petición autenticada del teléfono.
    state.connected = None;
    save_persisted_peers(&state.peers);
    Ok(json!({
        "success": true,
        "token": token,
        "pc_name": pc_name(),
        "expires_in": PERSISTENT_PAIR_SECS
    }))
}

pub fn claim(ticket: &str, name: &str) -> Result<Value, String> {
    if ticket.len() != 64 || name.is_empty() || name.len() > 80 || name.chars().any(char::is_control)
    {
        return Err("Solicitud inválida".into());
    }
    let mut state = state().lock().map_err(|_| "Conexión ocupada")?;
    let invitation = state
        .invitation
        .as_ref()
        .ok_or("Genera un código o QR nuevo en el PC")?;
    if invitation.expires <= Instant::now() || invitation.ticket != ticket {
        return Err("La invitación caducó o no corresponde a este PC".into());
    }
    finalize_claim(&mut state, name)
}

pub fn claim_code(code: &str, name: &str) -> Result<Value, String> {
    let clean: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.len() != 6 || name.is_empty() || name.len() > 80 || name.chars().any(char::is_control)
    {
        return Err("Código inválido (deben ser 6 dígitos)".into());
    }
    let mut state = state().lock().map_err(|_| "Conexión ocupada")?;
    let invitation = state
        .invitation
        .as_ref()
        .ok_or("Genera un código de vinculación en el PC")?;
    if invitation.expires <= Instant::now() {
        return Err("El código caducó; genera uno nuevo en el PC".into());
    }
    if state.invitation_code.as_deref() != Some(clean.as_str()) {
        return Err("Código incorrecto".into());
    }
    finalize_claim(&mut state, name)
}

pub fn authorize(header: Option<&str>) -> bool {
    let Some(token) = header.and_then(|h| h.strip_prefix("Bearer ")) else {
        return false;
    };
    if token.len() != 64 {
        return false;
    }
    state()
        .lock()
        .map(|mut state| {
            let key = digest(token);
            let valid = state
                .peers
                .get(&key)
                .is_some_and(|peer| peer.expires > Instant::now());
            if valid {
                state.connected = Some(key);
            }
            valid
        })
        .unwrap_or(false)
}

#[cfg(target_os = "android")]
fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())
}

/// Interpreta el QR de invitación del PC.
///
/// Solo lo usa el teléfono; en escritorio se conserva compilado para las
/// pruebas del contrato.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn parse_invitation(raw: &str) -> Result<(String, String), String> {
    if raw.len() > 1024 {
        return Err("QR inválido".into());
    }
    let qr = reqwest::Url::parse(raw).map_err(|_| "QR inválido")?;
    if !matches!(qr.scheme(), "synapse" | "aurora-synapse")
        || qr.host_str() != Some("pair")
        || !qr.username().is_empty()
        || qr.password().is_some()
        || qr.fragment().is_some()
        || !matches!(qr.path(), "" | "/")
    {
        return Err("Este QR no es de conexión con Synapse".into());
    }
    let fields: Vec<_> = qr.query_pairs().collect();
    if fields.len() != 3 || fields.iter().filter(|(k, v)| k == "v" && v == "1").count() != 1 {
        return Err("Versión de QR no compatible".into());
    }
    let address = fields
        .iter()
        .find(|(k, _)| k == "address")
        .ok_or("Falta dirección")?
        .1
        .to_string();
    let url = crate::features::mcp::gallery::validate_url(&address)?;
    if url.port() != Some(49295) {
        return Err("El QR debe apuntar al receptor local de Synapse".into());
    }
    let ticket = fields
        .iter()
        .find(|(k, _)| k == "ticket")
        .ok_or("Falta invitación")?
        .1
        .to_string();
    if ticket.len() != 64 || !ticket.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invitación inválida".into());
    }
    Ok((url.to_string().trim_end_matches('/').into(), ticket))
}

#[cfg(target_os = "android")]
type Store = std::sync::Arc<dyn Fn(Option<String>) -> Result<String, String> + Send + Sync>;
#[cfg(target_os = "android")]
static STORE: OnceLock<Store> = OnceLock::new();
#[cfg(target_os = "android")]
pub fn set_store(store: Store) {
    let _ = STORE.set(store);
}
#[cfg(target_os = "android")]
fn load() -> Result<Value, String> {
    serde_json::from_str(&STORE.get().ok_or("Almacén Android no disponible")?(None)?)
        .map_err(|_| "Escanea el QR del PC para conectar".into())
}
#[cfg(target_os = "android")]
pub async fn connect(raw: &str) -> Result<Value, String> {
    let (address, ticket) = parse_invitation(raw)?;
    let response = client()?
        .post(format!("{address}/pair/claim"))
        .json(&json!({"ticket": ticket, "device_name": "Synapse Android"}))
        .send()
        .await
        .map_err(|_| "No responde el PC; comprueba la red local y el firewall")?;
    if !response.status().is_success() {
        return Err("El PC rechazó el QR; genera uno nuevo".into());
    }
    let response: Value = response
        .json()
        .await
        .map_err(|_| "Respuesta del PC inválida")?;
    let token = response["token"]
        .as_str()
        .filter(|s| s.len() == 64)
        .ok_or("El PC no confirmó la conexión")?;
    STORE.get().ok_or("Almacén Android no disponible")?(Some(
        json!({"address": address, "token": token, "pc_name": response["pc_name"]}).to_string(),
    ))?;
    connected_status().await
}
#[cfg(target_os = "android")]
pub async fn connected_status() -> Result<Value, String> {
    let config = load()?;
    let address = config["address"].as_str().ok_or("Dirección inválida")?;
    let url = crate::features::mcp::gallery::validate_url(address)?;
    let response = client()?
        .get(url.join("paired/status").unwrap())
        .bearer_auth(config["token"].as_str().ok_or("Conexión inválida")?)
        .send()
        .await
        .map_err(|_| "PC sin conexión")?;
    if !response.status().is_success() {
        return Err("La conexión caducó; escanea un QR nuevo".into());
    }
    let response: Value = response
        .json()
        .await
        .map_err(|_| "Respuesta del PC inválida")?;
    if response["success"] != true {
        return Err("El PC no confirmó la conexión".into());
    }
    Ok(
        json!({"connected": true, "pc_name": response["pc_name"], "ip": url.host_str(), "address": address, "expires_in": response["expires_in"]}),
    )
}
#[cfg(target_os = "android")]
pub async fn dispatch(app_id: &str, content: &str, ip: &str) -> Result<Option<String>, String> {
    let Ok(config) = load() else {
        return Ok(None);
    };
    let address = config["address"].as_str().ok_or("Dirección inválida")?;
    let url = crate::features::mcp::gallery::validate_url(address)?;
    let requested = ip.trim();
    let diverges = !requested.is_empty() && url.host_str() != Some(requested);
    let token = config["token"].as_str().ok_or("Conexión inválida")?;
    let response = client()?
        .post(url.join("paired/dispatch").unwrap())
        .bearer_auth(token)
        .json(&json!({"app_id": app_id, "content": content}))
        .send()
        .await
        .map_err(|_| "No responde el PC vinculado")?;
    if response.status() == 401 {
        return Err("El PC no reconoce esta conexión: escanea de nuevo su QR".into());
    }
    if !response.status().is_success() {
        return Err("No se pudo enviar al PC vinculado; comprueba la conexión QR".into());
    }
    let response: Value = response
        .json()
        .await
        .map_err(|_| "Respuesta del PC inválida")?;
    if response["status"] != "ok" {
        return Err(response["message"]
            .as_str()
            .unwrap_or("El PC rechazó la operación")
            .into());
    }
    let mut message = response["message"]
        .as_str()
        .unwrap_or("Recibido en el PC")
        .to_string();
    if diverges {
        message.push_str(&format!(" (destino real: {address})"));
    }
    Ok(Some(message))
}
