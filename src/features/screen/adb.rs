//! Detección y control de dispositivos Android vía ADB (USB y Wi-Fi).

use super::{AdbDevice, AdbDeviceState, ScreenToolchain, TransportKind};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::str::FromStr;
use std::time::Duration;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn configure_hidden_command(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

fn executable_name(bin_name: &str) -> String {
    #[cfg(windows)]
    {
        if bin_name.to_ascii_lowercase().ends_with(".exe") {
            bin_name.to_string()
        } else {
            format!("{bin_name}.exe")
        }
    }
    #[cfg(not(windows))]
    {
        bin_name.to_string()
    }
}

pub fn resolve_binary(bin_name: &str, env_override: &str, extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    if let Some(raw) = std::env::var_os(env_override) {
        let candidate = PathBuf::from(raw);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    let file_name = executable_name(bin_name);
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(&file_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    for dir in extra_dirs {
        let candidate = dir.join(&file_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

fn default_extra_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(base) = exe.parent() {
            dirs.push(base.join("tools"));
            dirs.push(base.join("tools").join("scrcpy"));
            dirs.push(base.join("tools").join("adb"));
        }
    }
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(sdk) = std::env::var_os(var) {
            dirs.push(PathBuf::from(sdk).join("platform-tools"));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("Android").join("Sdk").join("platform-tools"));
    }
    #[cfg(windows)]
    {
        dirs.push(PathBuf::from(r"C:\Program Files\Krita (x64)\bin"));
    }
    dirs
}

fn read_scrcpy_version(scrcpy_path: &Path) -> Option<String> {
    let mut cmd = Command::new(scrcpy_path);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_hidden_command(&mut cmd);

    let output = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let first = text.lines().next()?.trim();
    let version = first
        .strip_prefix("scrcpy ")
        .map(str::trim)
        .unwrap_or(first);
    (!version.is_empty()).then(|| version.to_string())
}

pub fn resolve_ffmpeg(extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    if let Some(raw) = std::env::var_os("SYNAPSE_FFMPEG_PATH") {
        let candidate = PathBuf::from(raw);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    // Priorizar FFmpeg completos del ecosistema (p. ej. Prisma, con `h264_amf`, `h264_nvenc`
    // y `libx264`) antes que compilaciones recortadas en PATH que solo exponen `h264_mf`.
    let mut preferred = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(base) = exe.parent() {
            preferred.push(base.join("tools").join("ffmpeg").join(executable_name("ffmpeg")));
            preferred.push(base.join("tools").join(executable_name("ffmpeg")));
        }
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        preferred.push(
            PathBuf::from(local)
                .join("Programs")
                .join("Prisma")
                .join("ffmpeg")
                .join("ffmpeg.exe"),
        );
    }
    for candidate in preferred {
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    resolve_binary("ffmpeg", "SYNAPSE_FFMPEG_PATH", extra_dirs)
}

pub fn detect_host_binaries() -> (Option<PathBuf>, Option<PathBuf>) {
    let extras = default_extra_dirs();
    let ffmpeg_path = resolve_ffmpeg(&extras);
    let adb_path = resolve_binary("adb", "SYNAPSE_ADB_PATH", &extras);
    (ffmpeg_path, adb_path)
}

pub fn detect_toolchain() -> ScreenToolchain {
    let extras = default_extra_dirs();
    let adb_path = resolve_binary("adb", "SYNAPSE_ADB_PATH", &extras);
    let scrcpy_path = resolve_binary("scrcpy", "SYNAPSE_SCRCPY_PATH", &extras);
    let scrcpy_version = scrcpy_path.as_deref().and_then(read_scrcpy_version);
    let ffmpeg_path = resolve_ffmpeg(&extras);
    ScreenToolchain {
        adb_path,
        scrcpy_path,
        scrcpy_version,
        ffmpeg_path,
    }
}

pub fn parse_adb_devices(output: &str) -> Vec<AdbDevice> {
    let mut devices = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("List of devices attached")
            || line.starts_with("* daemon")
        {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let Some(raw_state) = parts.next() else {
            continue;
        };
        let state = match raw_state {
            "device" => AdbDeviceState::Device,
            "unauthorized" => AdbDeviceState::Unauthorized,
            "offline" => AdbDeviceState::Offline,
            other => AdbDeviceState::Other(other.to_string()),
        };
        let transport = if serial.contains(':') || serial.contains("._adb-tls-connect._tcp") {
            TransportKind::Wifi
        } else {
            TransportKind::Usb
        };

        let mut model = None;
        let mut product = None;
        let mut device = None;
        let mut transport_id = None;
        for token in parts {
            if let Some(val) = token.strip_prefix("model:") {
                model = Some(val.to_string());
            } else if let Some(val) = token.strip_prefix("product:") {
                product = Some(val.to_string());
            } else if let Some(val) = token.strip_prefix("device:") {
                device = Some(val.to_string());
            } else if let Some(val) = token.strip_prefix("transport_id:") {
                transport_id = Some(val.to_string());
            }
        }

        devices.push(AdbDevice {
            serial: serial.to_string(),
            state,
            transport,
            model,
            product,
            device,
            transport_id,
        });
    }
    devices
}

pub fn normalize_wifi_endpoint(raw: &str, default_port: u16) -> Result<String, String> {
    let trimmed = raw
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("Ingresa una dirección IP (y opcionalmente el puerto).".into());
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("La dirección no debe contener espacios.".into());
    }
    if let Some((host, port_str)) = trimmed.rsplit_once(':') {
        if host.trim().is_empty() {
            return Err("La dirección IP está vacía.".into());
        }
        let port = port_str
            .parse::<u16>()
            .ok()
            .filter(|&p| p > 0)
            .ok_or_else(|| format!("Puerto inválido: «{port_str}»."))?;
        Ok(format!("{}:{port}", host.trim()))
    } else {
        Ok(format!("{trimmed}:{default_port}"))
    }
}

fn valid_lan_ipv4(raw: &str) -> Option<String> {
    let ip = Ipv4Addr::from_str(raw.trim()).ok()?;
    if ip.is_loopback() || ip.is_unspecified() {
        return None;
    }
    Some(ip.to_string())
}

pub fn parse_android_wifi_ip(route_output: &str, addr_output: &str) -> Option<String> {
    for line in route_output.lines() {
        let mut parts = line.split_whitespace();
        while let Some(tok) = parts.next() {
            if tok == "src" {
                if let Some(ip_str) = parts.next() {
                    if let Some(valid) = valid_lan_ipv4(ip_str) {
                        return Some(valid);
                    }
                }
            }
        }
    }

    for line in addr_output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("inet ") {
            if let Some(ip_cidr) = rest.split_whitespace().next() {
                let ip_str = ip_cidr.split('/').next().unwrap_or(ip_cidr);
                if let Some(valid) = valid_lan_ipv4(ip_str) {
                    return Some(valid);
                }
            }
        }
    }

    None
}

fn run_adb(adb_path: &Path, args: &[&str]) -> Result<(bool, String), String> {
    let mut cmd = Command::new(adb_path);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_hidden_command(&mut cmd);

    let output = cmd
        .output()
        .map_err(|e| format!("No se pudo ejecutar adb: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = match (stdout.trim().is_empty(), stderr.trim().is_empty()) {
        (true, true) => String::new(),
        (false, true) => stdout.trim().to_string(),
        (true, false) => stderr.trim().to_string(),
        (false, false) => format!("{}\n{}", stdout.trim(), stderr.trim()),
    };
    Ok((output.status.success(), combined))
}

fn adb_output_indicates_error(output: &str) -> bool {
    let lower = output.to_ascii_lowercase();
    lower.contains("failed")
        || lower.contains("cannot")
        || lower.contains("unable")
        || lower.contains("refused")
        || lower.contains("bad port")
        || lower.contains("error:")
}

pub fn parse_adb_mdns_services(output: &str) -> Vec<String> {
    let mut endpoints = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.contains("_adb-tls-connect._tcp") {
            continue;
        }
        if let Some(candidate) = trimmed.split_whitespace().last() {
            if let Ok(normalized) = normalize_wifi_endpoint(candidate, 5555) {
                if !endpoints.contains(&normalized) {
                    endpoints.push(normalized);
                }
            }
        }
    }
    endpoints
}

pub fn discover_and_connect_lan(adb_path: &Path) -> Result<Vec<String>, String> {
    use std::net::{SocketAddr, SocketAddrV4, TcpStream};
    use std::sync::{Arc, Mutex};

    let mut discovered = Vec::new();

    // 1. Android 11+ Wireless Debugging mDNS (_adb-tls-connect._tcp)
    if let Ok((true, mdns_out)) = run_adb(adb_path, &["mdns", "services"]) {
        for ep in parse_adb_mdns_services(&mdns_out) {
            if !discovered.contains(&ep) {
                discovered.push(ep);
            }
        }
    }

    // 2. Escaneo paralelo rápido /24 del puerto TCP 5555 (ADB clásico / tcpip)
    let lan_ips = crate::features::mcp::devices::lan_ipv4_addresses();
    let mut probe_targets = Vec::new();

    for dev in crate::features::mcp::devices::list() {
        if let Ok(v4) = Ipv4Addr::from_str(&dev.address) {
            if !lan_ips.contains(&v4) && !probe_targets.contains(&v4) {
                probe_targets.push(v4);
            }
        }
    }

    for local_ip in &lan_ips {
        let o = local_ip.octets();
        for host in 1..=254u8 {
            if host != o[3] {
                let target = Ipv4Addr::new(o[0], o[1], o[2], host);
                if !probe_targets.contains(&target) {
                    probe_targets.push(target);
                }
            }
        }
    }

    if !probe_targets.is_empty() {
        let open_endpoints = Arc::new(Mutex::new(Vec::<String>::new()));
        let chunk_size = probe_targets.len().div_ceil(32).max(1);
        std::thread::scope(|s| {
            for chunk in probe_targets.chunks(chunk_size) {
                let open_ref = Arc::clone(&open_endpoints);
                s.spawn(move || {
                    for &ip in chunk {
                        let addr = SocketAddr::V4(SocketAddrV4::new(ip, 5555));
                        if TcpStream::connect_timeout(&addr, Duration::from_millis(160)).is_ok() {
                            if let Ok(mut guard) = open_ref.lock() {
                                guard.push(format!("{ip}:5555"));
                            }
                        }
                    }
                });
            }
        });
        if let Ok(guard) = open_endpoints.lock() {
            for ep in guard.iter() {
                if !discovered.contains(ep) {
                    discovered.push(ep.clone());
                }
            }
        }
    }

    let mut connected = Vec::new();
    for ep in discovered {
        if let Ok(active) = connect_wifi(adb_path, &ep) {
            connected.push(active);
        }
    }
    Ok(connected)
}

pub fn list_devices(adb_path: &Path) -> Result<Vec<AdbDevice>, String> {
    if let Ok((true, mdns_out)) = run_adb(adb_path, &["mdns", "services"]) {
        for ep in parse_adb_mdns_services(&mdns_out) {
            let _ = run_adb(adb_path, &["connect", &ep]);
        }
    }
    let (ok, output) = run_adb(adb_path, &["devices", "-l"])?;
    if !ok {
        return Err(if output.is_empty() {
            "adb devices devolvió un error.".into()
        } else {
            output
        });
    }
    Ok(parse_adb_devices(&output))
}

pub fn connect_wifi(adb_path: &Path, raw_address: &str) -> Result<String, String> {
    let endpoint = normalize_wifi_endpoint(raw_address, 5555)?;
    let (ok, output) = run_adb(adb_path, &["connect", &endpoint])?;
    if !ok || adb_output_indicates_error(&output) {
        return Err(if output.is_empty() {
            format!("No se pudo conectar por Wi-Fi a {endpoint}.")
        } else {
            output
        });
    }
    Ok(endpoint)
}

pub fn disconnect_wifi(adb_path: &Path, address: &str) -> Result<String, String> {
    let (ok, output) = run_adb(adb_path, &["disconnect", address])?;
    if !ok {
        return Err(if output.is_empty() {
            format!("No se pudo desconectar {address}.")
        } else {
            output
        });
    }
    Ok(address.to_string())
}

pub fn pair_wifi(adb_path: &Path, raw_address: &str, raw_code: &str) -> Result<String, String> {
    let trimmed_addr = raw_address.trim();
    if !trimmed_addr.contains(':') {
        return Err(
            "Para emparejar en Android 11+ indica IP:puerto de emparejamiento (no el puerto 5555)."
                .into(),
        );
    }
    let endpoint = normalize_wifi_endpoint(trimmed_addr, 0)?;
    let code = raw_code.trim();
    if code.is_empty() {
        return Err("Ingresa el código de emparejamiento inalámbrico.".into());
    }
    let (ok, output) = run_adb(adb_path, &["pair", &endpoint, code])?;
    if !ok || !output.to_ascii_lowercase().contains("successfully paired") {
        return Err(if output.is_empty() {
            format!("No se pudo emparejar con {endpoint}.")
        } else {
            output
        });
    }
    Ok(endpoint)
}

pub fn enable_wifi_from_usb(adb_path: &Path, usb_serial: &str, port: u16) -> Result<String, String> {
    let (_, route_out) = run_adb(adb_path, &["-s", usb_serial, "shell", "ip", "route"])?;
    let addr_out = if parse_android_wifi_ip(&route_out, "").is_none() {
        run_adb(
            adb_path,
            &["-s", usb_serial, "shell", "ip", "-f", "inet", "addr", "show", "wlan0"],
        )
        .map(|(_, s)| s)
        .unwrap_or_default()
    } else {
        String::new()
    };

    let Some(ip) = parse_android_wifi_ip(&route_out, &addr_out) else {
        return Err(
            "No se detectó IP Wi-Fi en el teléfono. Conéctalo a la misma red Wi-Fi que la PC."
                .into(),
        );
    };

    let port_str = port.to_string();
    let (ok, tcpip_out) = run_adb(adb_path, &["-s", usb_serial, "tcpip", &port_str])?;
    if !ok {
        return Err(if tcpip_out.is_empty() {
            "No se pudo activar ADB sobre TCP/IP en el dispositivo.".into()
        } else {
            tcpip_out
        });
    }

    std::thread::sleep(Duration::from_millis(900));
    connect_wifi(adb_path, &format!("{ip}:{port}"))
}

pub fn setup_reverse_port(adb_path: &Path, usb_serial: &str, port: u16) -> Result<(), String> {
    let spec = format!("tcp:{port}");
    let (ok, output) = run_adb(adb_path, &["-s", usb_serial, "reverse", &spec, &spec])?;
    if !ok {
        return Err(if output.is_empty() {
            format!("No se pudo configurar adb reverse en {usb_serial} ({spec}).")
        } else {
            output
        });
    }
    Ok(())
}

pub fn remove_reverse_port(adb_path: &Path, usb_serial: &str, port: u16) {
    let spec = format!("tcp:{port}");
    let _ = run_adb(adb_path, &["-s", usb_serial, "reverse", "--remove", &spec]);
}
