//! Escucha los mismos beacons que Prisma, sin reclamar el puerto en exclusiva.
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddrV4, ToSocketAddrs, UdpSocket},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Device {
    pub device_id: String,
    pub device_name: String,
    pub device_type: String,
    pub port: u16,
    pub os: String,
    pub target_app: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub address: String,
}

static DEVICES: OnceLock<Mutex<Vec<(Device, Instant)>>> = OnceLock::new();
static BROADCASTER: OnceLock<()> = OnceLock::new();

pub fn local_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || (ip.segments()[0] & 0xfe00 == 0xfc00),
    }
}

fn ipv4_priority(ip: Ipv4Addr) -> u8 {
    let octets = ip.octets();
    if octets == [172, 16, 0, 2] {
        // Adaptador virtual Cloudflare WARP (/32): dejar como último recurso.
        9
    } else if octets[0] == 192 && octets[1] == 168 {
        0
    } else if octets[0] == 10 {
        1
    } else {
        2
    }
}

pub fn lan_ipv4_addresses() -> Vec<Ipv4Addr> {
    let mut candidates = Vec::new();
    let host = crate::features::peer::pc_name();
    if let Ok(addrs) = (host.as_str(), 0u16).to_socket_addrs() {
        for addr in addrs {
            if let IpAddr::V4(v4) = addr.ip() {
                if v4.is_private() && !v4.is_loopback() && !v4.is_link_local() {
                    candidates.push(v4);
                }
            }
        }
    }
    for probe in [
        "192.168.1.1:80",
        "192.168.0.1:80",
        "10.0.0.1:80",
        "172.20.10.1:80",
    ] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(probe).is_ok() {
                if let Ok(local) = sock.local_addr() {
                    if let IpAddr::V4(v4) = local.ip() {
                        if v4.is_private() && !v4.is_loopback() && !v4.is_link_local() {
                            candidates.push(v4);
                        }
                    }
                }
            }
        }
    }
    candidates.sort_by_key(|ip| (ipv4_priority(*ip), ip.octets()));
    candidates.dedup();
    if candidates.iter().any(|ip| ipv4_priority(*ip) < 9) {
        candidates.retain(|ip| ipv4_priority(*ip) < 9);
    }
    candidates
}

pub fn primary_lan_ipv4() -> Option<Ipv4Addr> {
    lan_ipv4_addresses().into_iter().next()
}

pub fn start_broadcaster() {
    BROADCASTER.get_or_init(|| {
        std::thread::spawn(|| {
            let fallback_socket = UdpSocket::bind("0.0.0.0:0")
                .ok()
                .filter(|s| s.set_broadcast(true).is_ok());
            let pc_name = crate::features::peer::pc_name();
            let device_id = format!("synapse_desktop_{}", pc_name.to_lowercase());
            let payload = serde_json::json!({
                "synapse_version": "1.0",
                "device_id": device_id,
                "device_name": pc_name,
                "device_type": "desktop",
                "port": 49295,
                "os": "windows",
                "target_app": "synapse",
                "capabilities": ["dispatch", "screen-stream"]
            })
            .to_string();
            loop {
                let lan_ips = lan_ipv4_addresses();
                if lan_ips.is_empty() {
                    if let Some(sock) = &fallback_socket {
                        let _ = sock.send_to(payload.as_bytes(), "255.255.255.255:49289");
                    }
                } else {
                    for ip in lan_ips {
                        if let Ok(iface_sock) = UdpSocket::bind(SocketAddrV4::new(ip, 0)) {
                            if iface_sock.set_broadcast(true).is_ok() {
                                let o = ip.octets();
                                let directed = SocketAddrV4::new(
                                    Ipv4Addr::new(o[0], o[1], o[2], 255),
                                    49289,
                                );
                                let _ = iface_sock.send_to(payload.as_bytes(), directed);
                                let _ = iface_sock
                                    .send_to(payload.as_bytes(), "255.255.255.255:49289");
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(2500));
            }
        });
    });
}

pub fn start() {
    DEVICES.get_or_init(|| {
        std::thread::spawn(|| {
            let socket = socket2::Socket::new(
                socket2::Domain::IPV4,
                socket2::Type::DGRAM,
                Some(socket2::Protocol::UDP),
            );
            let Ok(socket) = socket.and_then(|socket| {
                socket.set_reuse_address(true)?;
                socket.bind(
                    &"0.0.0.0:49289"
                        .parse::<std::net::SocketAddr>()
                        .unwrap()
                        .into(),
                )?;
                Ok(UdpSocket::from(socket))
            }) else {
                return;
            };
            let mut buffer = [0; 8192];
            while let Ok((size, sender)) = socket.recv_from(&mut buffer) {
                if !local_address(sender.ip()) {
                    continue;
                }
                let Ok(mut device) = serde_json::from_slice::<Device>(&buffer[..size]) else {
                    continue;
                };
                if device.port == 0
                    || device.device_id.len() > 200
                    || device.device_name.len() > 200
                {
                    continue;
                }
                device.address = sender.ip().to_string();
                if let Some(devices) = DEVICES.get() {
                    if let Ok(mut devices) = devices.lock() {
                        devices.retain(|(_, seen)| seen.elapsed() < Duration::from_secs(60));
                        devices.retain(|(known, _)| {
                            !(known.device_id == device.device_id
                                && known.target_app == device.target_app)
                        });
                        if devices.len() < 256 {
                            devices.push((device, Instant::now()));
                        }
                    }
                }
            }
        });
        Mutex::new(Vec::new())
    });
}

pub fn list() -> Vec<Device> {
    start();
    DEVICES
        .get()
        .and_then(|registry| registry.lock().ok())
        .map(|mut devices| {
            devices.retain(|(_, seen)| seen.elapsed() < Duration::from_secs(60));
            devices.iter().map(|(device, _)| device.clone()).collect()
        })
        .unwrap_or_default()
}

/// Dispositivos anunciados por una app concreta.
///
/// El beacon acredita que el dispositivo existe y por dónde se le alcanza.
/// No acredita autorización: la credencial se comprueba aparte.
pub fn list_for(target_app: &str) -> Vec<Device> {
    list()
        .into_iter()
        .filter(|device| device.target_app == target_app)
        .collect()
}

/// Busca un dispositivo por su identidad estable.
///
/// Permite resolver de nuevo la dirección de un dispositivo ya emparejado
/// cuando cambia su IP, en lugar de depender de una dirección congelada.
pub fn find(device_id: &str) -> Option<Device> {
    list()
        .into_iter()
        .find(|device| device.device_id == device_id)
}
