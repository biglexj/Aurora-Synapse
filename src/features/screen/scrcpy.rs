//! Gestión de procesos y argumentos de `scrcpy` para reflejo Teléfono → PC.

use super::adb::configure_hidden_command;
use super::{ActiveMirrorSession, AdbDevice, MirrorOptions};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

struct ManagedSession {
    info: ActiveMirrorSession,
    child: Child,
}

static SESSIONS: OnceLock<Mutex<HashMap<String, ManagedSession>>> = OnceLock::new();

fn sessions_map() -> &'static Mutex<HashMap<String, ManagedSession>> {
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn prune_finished(map: &mut HashMap<String, ManagedSession>) {
    map.retain(|_, session| matches!(session.child.try_wait(), Ok(None)));
}

pub fn build_scrcpy_args(serial: &str, device_label: &str, options: &MirrorOptions) -> Vec<String> {
    let mut args = vec![
        "--serial".to_string(),
        serial.to_string(),
        "--window-title".to_string(),
        format!("Synapse · {device_label}"),
    ];
    if options.max_size > 0 {
        args.push("--max-size".to_string());
        args.push(options.max_size.to_string());
    }
    if options.max_fps > 0 {
        args.push("--max-fps".to_string());
        args.push(options.max_fps.to_string());
    }
    if options.bit_rate_mbps > 0 {
        args.push("--video-bit-rate".to_string());
        args.push(format!("{}M", options.bit_rate_mbps));
    }
    if !options.audio {
        args.push("--no-audio".to_string());
    }
    if options.turn_screen_off {
        args.push("--turn-screen-off".to_string());
    }
    if options.stay_awake {
        args.push("--stay-awake".to_string());
    }
    if options.always_on_top {
        args.push("--always-on-top".to_string());
    }
    if options.read_only {
        args.push("--no-control".to_string());
    }
    args
}

pub fn active_sessions() -> Vec<ActiveMirrorSession> {
    let Ok(mut map) = sessions_map().lock() else {
        return Vec::new();
    };
    prune_finished(&mut map);
    let mut list: Vec<_> = map.values().map(|s| s.info.clone()).collect();
    list.sort_by(|a, b| a.serial.cmp(&b.serial));
    list
}

pub fn start_mirror(
    scrcpy_path: &Path,
    adb_path: Option<&Path>,
    device: &AdbDevice,
    options: &MirrorOptions,
) -> Result<ActiveMirrorSession, String> {
    {
        let mut map = sessions_map()
            .lock()
            .map_err(|_| "No se pudo bloquear el registro de sesiones.".to_string())?;
        prune_finished(&mut map);
        if map.contains_key(&device.serial) {
            return Err("Este dispositivo ya tiene una sesión de reflejo activa.".into());
        }
    }

    let label = device.display_name();
    let args = build_scrcpy_args(&device.serial, &label, options);

    let mut cmd = Command::new(scrcpy_path);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some(adb) = adb_path {
        cmd.env("ADB", adb);
    }
    configure_hidden_command(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo iniciar scrcpy: {e}"))?;

    std::thread::sleep(Duration::from_millis(180));
    match child.try_wait() {
        Ok(Some(status)) => {
            let mut err_buf = String::new();
            if let Some(mut stderr) = child.stderr.take() {
                let _ = stderr.read_to_string(&mut err_buf);
            }
            let detail = err_buf.trim();
            if detail.is_empty() {
                Err(format!("scrcpy terminó al iniciar ({status})."))
            } else {
                Err(detail.to_string())
            }
        }
        Ok(None) => {
            let info = ActiveMirrorSession {
                serial: device.serial.clone(),
                device_label: label,
                transport: device.transport,
                pid: child.id(),
            };
            let mut map = sessions_map()
                .lock()
                .map_err(|_| "No se pudo registrar la sesión activa.".to_string())?;
            map.insert(
                device.serial.clone(),
                ManagedSession {
                    info: info.clone(),
                    child,
                },
            );
            Ok(info)
        }
        Err(e) => Err(format!("No se pudo comprobar el estado de scrcpy: {e}")),
    }
}

pub fn stop_mirror(serial: &str) -> Result<(), String> {
    let session = {
        let mut map = sessions_map()
            .lock()
            .map_err(|_| "No se pudo bloquear el registro de sesiones.".to_string())?;
        map.remove(serial)
    };
    if let Some(mut managed) = session {
        let _ = managed.child.kill();
        let _ = managed.child.wait();
    }
    Ok(())
}

pub fn stop_all_mirrors() {
    let drained: Vec<_> = match sessions_map().lock() {
        Ok(mut map) => map.drain().map(|(_, s)| s).collect(),
        Err(_) => return,
    };
    for mut managed in drained {
        let _ = managed.child.kill();
        let _ = managed.child.wait();
    }
}
