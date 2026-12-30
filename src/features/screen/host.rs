//! Servidor de transmisión PC → Teléfono (DXGI Desktop Duplication + H.264 de baja latencia).
//!
//! Usa `ffmpeg` (`ddagrab` + codificador GPU `h264_mf -hw_encoding 1 -rate_control ld_vbr`
//! con fallback a software) sobre TCP `49297` con cabecera binaria `SYNS` (16 bytes big-endian),
//! negociando la resolución nativa de la pantalla del teléfono (`SYNH`) y recibiendo teclado/ratón (`SYNI`).

use super::adb::{configure_hidden_command, remove_reverse_port, setup_reverse_port};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub const SCREEN_STREAM_PORT: u16 = 49297;
pub const STREAM_HEADER_MAGIC: &[u8; 4] = b"SYNS";
pub const CLIENT_HELLO_MAGIC: &[u8; 4] = b"SYNH";
pub const INPUT_HEADER_MAGIC: &[u8; 4] = b"SYNI";
const STREAM_VERSION: u16 = 1;

pub const MOD_CTRL: u8 = 0x01;
pub const MOD_ALT: u8 = 0x02;
pub const MOD_SHIFT: u8 = 0x04;
pub const MOD_WIN: u8 = 0x08;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientDisplaySpec {
    pub max_edge: u32,
    pub min_edge: u32,
    pub refresh_fps: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteTouchContact {
    pub id: u8,
    pub action: u8,
    pub x_norm: u16,
    pub y_norm: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteInputEvent {
    Text(String),
    VirtualKey { modifiers: u8, vk: u16 },
    MouseClick { button: u8, x_norm: u16, y_norm: u16 },
    TouchFrame(Vec<RemoteTouchContact>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayTarget {
    pub index: u32,
    pub name: String,
    pub device_string: String,
    pub left: i32,
    pub top: i32,
    pub logical_width: u32,
    pub logical_height: u32,
    pub width: u32,
    pub height: u32,
    pub is_primary: bool,
    pub is_virtual_idd: bool,
}

impl DisplayTarget {
    pub fn label(&self) -> String {
        format!("{} ({}×{})", self.name, self.width, self.height)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HostStreamOptions {
    pub display_index: u32,
    pub max_width: u32,
    pub fps: u16,
    pub bit_rate_mbps: u16,
    pub port: u16,
    pub mic_output_device: Option<String>,
    pub speaker_input_device: Option<String>,
}

impl Default for HostStreamOptions {
    fn default() -> Self {
        Self {
            display_index: 0,
            // 0 = Resolución física nativa (respetando la calidad original del teléfono).
            max_width: 0,
            fps: 60,
            bit_rate_mbps: 24,
            port: SCREEN_STREAM_PORT,
            mic_output_device: None,
            speaker_input_device: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostStreamState {
    pub running: bool,
    pub port: u16,
    pub listen_ip: Option<String>,
    pub display_name: String,
    pub width: u32,
    pub height: u32,
    pub usb_reverse_serial: Option<String>,
    pub clients_connected: usize,
    pub last_error: Option<String>,
}

impl Default for HostStreamState {
    fn default() -> Self {
        Self {
            running: false,
            port: SCREEN_STREAM_PORT,
            listen_ip: None,
            display_name: String::new(),
            width: 0,
            height: 0,
            usb_reverse_serial: None,
            clients_connected: 0,
            last_error: None,
        }
    }
}

struct ActiveMonitorHandle {
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl ActiveMonitorHandle {
    fn terminate(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut c) = guard.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

struct ServerHandle {
    stop_flag: Arc<AtomicBool>,
    state: Arc<Mutex<HostStreamState>>,
    active_monitor: Arc<Mutex<Option<ActiveMonitorHandle>>>,
    usb_serial: Option<String>,
    port: u16,
}

static HOST_SERVER: OnceLock<Mutex<Option<ServerHandle>>> = OnceLock::new();
static DDAGRAB_COOLDOWN_UNTIL: OnceLock<Mutex<Option<std::time::Instant>>> = OnceLock::new();

fn ddagrab_in_cooldown() -> bool {
    DDAGRAB_COOLDOWN_UNTIL
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| *g)
        .is_some_and(|until| std::time::Instant::now() < until)
}

fn mark_ddagrab_stalled() {
    if let Ok(mut g) = DDAGRAB_COOLDOWN_UNTIL.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(std::time::Instant::now() + Duration::from_secs(10));
    }
}

/// Convierte un fotograma BGRA (4 bytes/píxel, dimensiones pares) a NV12 (Y plano + UV intercalado)
/// usando aritmética entera BT.601 para reducir en un 63% el ancho de banda del pipe y eliminar `swscale`.
pub fn bgra_to_nv12(bgra: &[u8], width: usize, height: usize, out_nv12: &mut Vec<u8>) {
    let y_plane_len = width * height;
    let uv_plane_len = y_plane_len / 2;
    out_nv12.resize(y_plane_len + uv_plane_len, 0);
    let (y_plane, uv_plane) = out_nv12.split_at_mut(y_plane_len);
    let stride = width * 4;

    for row_pair in 0..(height / 2) {
        let y0 = row_pair * 2;
        let y1 = y0 + 1;
        let src0 = &bgra[y0 * stride..(y0 + 1) * stride];
        let src1 = &bgra[y1 * stride..(y1 + 1) * stride];
        let (dst_y0, dst_y1) = y_plane[y0 * width..(y0 + 2) * width].split_at_mut(width);
        let dst_uv = &mut uv_plane[row_pair * width..(row_pair + 1) * width];

        for col_pair in 0..(width / 2) {
            let x0 = col_pair * 2;
            let x1 = x0 + 1;
            let i0 = x0 * 4;
            let i1 = x1 * 4;

            let (b00, g00, r00) = (src0[i0] as i32, src0[i0 + 1] as i32, src0[i0 + 2] as i32);
            let (b01, g01, r01) = (src0[i1] as i32, src0[i1 + 1] as i32, src0[i1 + 2] as i32);
            let (b10, g10, r10) = (src1[i0] as i32, src1[i0 + 1] as i32, src1[i0 + 2] as i32);
            let (b11, g11, r11) = (src1[i1] as i32, src1[i1 + 1] as i32, src1[i1 + 2] as i32);

            dst_y0[x0] = (((66 * r00 + 129 * g00 + 25 * b00 + 128) >> 8) + 16) as u8;
            dst_y0[x1] = (((66 * r01 + 129 * g01 + 25 * b01 + 128) >> 8) + 16) as u8;
            dst_y1[x0] = (((66 * r10 + 129 * g10 + 25 * b10 + 128) >> 8) + 16) as u8;
            dst_y1[x1] = (((66 * r11 + 129 * g11 + 25 * b11 + 128) >> 8) + 16) as u8;

            let r_avg = (r00 + r01 + r10 + r11 + 2) >> 2;
            let g_avg = (g00 + g01 + g10 + g11 + 2) >> 2;
            let b_avg = (b00 + b01 + b10 + b11 + 2) >> 2;
            dst_uv[x0] = (((-38 * r_avg - 74 * g_avg + 112 * b_avg + 128) >> 8) + 128) as u8;
            dst_uv[x1] = (((112 * r_avg - 94 * g_avg - 18 * b_avg + 128) >> 8) + 128) as u8;
        }
    }
}

fn server_slot() -> &'static Mutex<Option<ServerHandle>> {
    HOST_SERVER.get_or_init(|| Mutex::new(None))
}

pub fn encode_stream_header(width: u32, height: u32) -> [u8; 16] {
    let mut header = [0u8; 16];
    header[0..4].copy_from_slice(STREAM_HEADER_MAGIC);
    header[4..6].copy_from_slice(&STREAM_VERSION.to_be_bytes());
    header[6..8].copy_from_slice(&0u16.to_be_bytes());
    header[8..12].copy_from_slice(&width.to_be_bytes());
    header[12..16].copy_from_slice(&height.to_be_bytes());
    header
}

pub fn is_virtual_idd_adapter(device_string: &str) -> bool {
    let lower = device_string.to_ascii_lowercase();
    [
        "virtual",
        "idd",
        "mtt",
        "spacedesk",
        "parsec",
        "sudomaker",
        "dummy",
        "indirect",
        "lenovo graphics adapter",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Selecciona el modo `(ancho, alto, hz)` más adecuado de un monitor virtual para la pantalla
/// del teléfono anunciado en `SYNH`:
/// 1) Coincidencia exacta `(max_edge, min_edge)` con refresco más cercano al objetivo (hasta 90 Hz).
/// 2) Relación de aspecto más cercana (`<= 0.08`) con resolución `<=` nativa del teléfono.
/// 3) Mejor resolución `>= 1280×720` disponible (evitando quedarse en 640×480).
pub fn pick_best_display_mode(
    modes: &[(u32, u32, u32)],
    spec: ClientDisplaySpec,
) -> Option<(u32, u32, u32)> {
    let target_w = spec.max_edge.max(spec.min_edge);
    let target_h = spec.max_edge.min(spec.min_edge);
    if target_w == 0 || target_h == 0 || modes.is_empty() {
        return None;
    }
    let target_hz = u32::from(spec.refresh_fps.clamp(60, 120));
    let target_aspect = f64::from(target_w) / f64::from(target_h);

    let hz_penalty = |hz: u32| -> u32 { hz.abs_diff(target_hz) };

    // 1. Coincidencia exacta de resolución nativa del teléfono.
    if let Some(&exact) = modes
        .iter()
        .filter(|&&(w, h, _)| w == target_w && h == target_h)
        .min_by_key(|&&(_, _, hz)| (hz < 59, hz_penalty(hz)))
    {
        return Some(exact);
    }

    // 2. Relación de aspecto prácticamente igual, prefiriendo la mayor resolución sin exceder al teléfono.
    let same_aspect_fit = modes
        .iter()
        .filter(|&&(w, h, _)| {
            w >= 1280
                && h >= 600
                && w <= target_w
                && h <= target_h
                && ((f64::from(w) / f64::from(h)) - target_aspect).abs() <= 0.08
        })
        .max_by(|&&(w1, h1, hz1), &&(w2, h2, hz2)| {
            let area1 = u64::from(w1) * u64::from(h1);
            let area2 = u64::from(w2) * u64::from(h2);
            area1
                .cmp(&area2)
                .then_with(|| (hz2 < 59).cmp(&(hz1 < 59)))
                .then_with(|| hz_penalty(hz2).cmp(&hz_penalty(hz1)))
        });
    if let Some(&best) = same_aspect_fit {
        return Some(best);
    }

    // 3. Cualquier modo >= 1280x720 priorizando cercanía de aspecto y 1920x1080/alta nitidez.
    modes
        .iter()
        .filter(|&&(w, h, _)| w >= 1280 && h >= 720)
        .min_by(|&&(w1, h1, hz1), &&(w2, h2, hz2)| {
            let a1 = (((f64::from(w1) / f64::from(h1)) - target_aspect).abs() * 1000.0) as u32;
            let a2 = (((f64::from(w2) / f64::from(h2)) - target_aspect).abs() * 1000.0) as u32;
            let d1 = w1.abs_diff(target_w.min(2560));
            let d2 = w2.abs_diff(target_w.min(2560));
            a1.cmp(&a2)
                .then_with(|| d1.cmp(&d2))
                .then_with(|| hz_penalty(hz1).cmp(&hz_penalty(hz2)))
        })
        .copied()
}

/// Si el archivo `vdd_settings.xml` existe y aún no contiene la resolución `(width, height)`,
/// devuelve el XML actualizado insertando el bloque `<resolution>` dentro de `<resolutions>`.
pub fn ensure_vdd_xml_has_resolution(xml: &str, width: u32, height: u32) -> Option<String> {
    if width < 800 || height < 600 || width > 7680 || height > 4320 {
        return None;
    }
    let w_tag = format!("<width>{width}</width>");
    let h_tag = format!("<height>{height}</height>");
    let mut rest = xml;
    while let Some(pos) = rest.find(&w_tag) {
        let after = &rest[pos..];
        let window_end = after.find("</resolution>").unwrap_or(after.len().min(200));
        if after[..window_end].contains(&h_tag) {
            return None; // Ya está registrada.
        }
        rest = &after[w_tag.len()..];
    }
    let close_idx = xml.find("</resolutions>")?;
    let entry = format!(
        "        <resolution>\n            <width>{width}</width>\n            <height>{height}</height>\n            <refresh_rate>60</refresh_rate>\n        </resolution>\n    "
    );
    let mut updated = String::with_capacity(xml.len() + entry.len());
    updated.push_str(&xml[..close_idx]);
    updated.push_str(&entry);
    updated.push_str(&xml[close_idx..]);
    Some(updated)
}

#[cfg(windows)]
fn apply_phone_resolution_to_virtual_display(
    display: &DisplayTarget,
    spec: ClientDisplaySpec,
) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::{
        CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
        EnumDisplaySettingsW,
    };

    if !display.is_virtual_idd {
        return false;
    }

    // Registrar también la resolución exacta del teléfono en vdd_settings.xml si está disponible.
    let target_w = spec.max_edge.max(spec.min_edge) & !1;
    let target_h = spec.max_edge.min(spec.min_edge) & !1;
    let vdd_xml_path = std::path::Path::new(r"C:\VirtualDisplayDriver\vdd_settings.xml");
    if let Ok(existing_xml) = std::fs::read_to_string(vdd_xml_path) {
        if let Some(next_xml) = ensure_vdd_xml_has_resolution(&existing_xml, target_w, target_h) {
            let _ = std::fs::write(vdd_xml_path, next_xml);
        }
    }

    let raw_dev = if display.name.starts_with(r"\\.\") {
        display.name.clone()
    } else {
        format!(r"\\.\{}", display.name)
    };
    let dev_wide: Vec<u16> = std::ffi::OsStr::new(&raw_dev)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut modes: Vec<(u32, u32, u32, DEVMODEW)> = Vec::new();
    let mut idx = 0u32;
    loop {
        let mut dm: DEVMODEW = unsafe { std::mem::zeroed() };
        dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if unsafe { EnumDisplaySettingsW(dev_wide.as_ptr(), idx, &mut dm) } == 0 {
            break;
        }
        if dm.dmBitsPerPel == 32 && dm.dmPelsWidth >= 640 && dm.dmPelsHeight >= 480 {
            modes.push((dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency, dm));
        }
        idx += 1;
        if idx > 2048 {
            break;
        }
    }

    let summary: Vec<(u32, u32, u32)> = modes.iter().map(|&(w, h, hz, _)| (w, h, hz)).collect();
    let Some((best_w, best_h, best_hz)) = pick_best_display_mode(&summary, spec) else {
        return false;
    };
    if best_w == display.width && best_h == display.height {
        return false;
    }

    let Some((_, _, _, mut chosen_dm)) = modes
        .into_iter()
        .find(|&(w, h, hz, _)| w == best_w && h == best_h && hz == best_hz)
    else {
        return false;
    };
    let rc = unsafe {
        ChangeDisplaySettingsExW(
            dev_wide.as_ptr(),
            &mut chosen_dm,
            std::ptr::null_mut(),
            CDS_UPDATEREGISTRY,
            std::ptr::null_mut(),
        )
    };
    rc == DISP_CHANGE_SUCCESSFUL
}

#[cfg(not(windows))]
fn apply_phone_resolution_to_virtual_display(
    _display: &DisplayTarget,
    _spec: ClientDisplaySpec,
) -> bool {
    false
}

pub fn effective_max_width(
    display: &DisplayTarget,
    configured_max_width: u32,
    client_spec: Option<ClientDisplaySpec>,
) -> u32 {
    if configured_max_width > 0 {
        return configured_max_width;
    }
    if let Some(spec) = client_spec {
        let phone_long = spec.max_edge.max(spec.min_edge);
        if phone_long >= 640 && display.width > phone_long {
            return phone_long;
        }
    }
    0
}

pub fn scaled_even_dimensions(display: &DisplayTarget, max_width: u32) -> (u32, u32) {
    let w = display.width.max(2);
    let h = display.height.max(2);
    let (out_w, out_h) = if max_width > 0 && w > max_width {
        let target_w = max_width.max(2);
        let target_h = ((u64::from(h) * u64::from(target_w)) / u64::from(w)) as u32;
        (target_w, target_h.max(2))
    } else {
        (w, h)
    };
    (out_w & !1, out_h & !1)
}

fn append_h264_encoder_args(
    args: &mut Vec<String>,
    encoder: &str,
    fps: u16,
    bitrate: u16,
) {
    let is_mf_hw = encoder == "h264_mf_hw" || encoder == "h264_mf_hw_cpu";
    let real_encoder = if is_mf_hw { "h264_mf" } else { encoder };
    args.extend(["-c:v".to_string(), real_encoder.to_string()]);

    if encoder == "h264_amf" {
        // Codificador nativo AMD AMF (ultralowlatency): evita el MFT `h264_mf` que en GPU
        // AMD Radeon 780M provoca BSOD `0x00000119` (VIDEO_SCHEDULER_INTERNAL_ERROR).
        args.extend([
            "-usage".to_string(),
            "ultralowlatency".to_string(),
            "-quality".to_string(),
            "speed".to_string(),
            "-rc".to_string(),
            "vbr_latency".to_string(),
            "-b:v".to_string(),
            format!("{bitrate}M"),
            "-maxrate".to_string(),
            format!("{}M", bitrate.saturating_add(4)),
            "-bufsize".to_string(),
            "8M".to_string(),
            "-g".to_string(),
            fps.to_string(),
            "-bf".to_string(),
            "0".to_string(),
        ]);
    } else if encoder == "h264_nvenc" {
        args.extend([
            "-preset".to_string(),
            "p1".to_string(),
            "-tune".to_string(),
            "ull".to_string(),
            "-rc".to_string(),
            "vbr".to_string(),
            "-b:v".to_string(),
            format!("{bitrate}M"),
            "-g".to_string(),
            fps.to_string(),
            "-bf".to_string(),
            "0".to_string(),
        ]);
    } else if encoder == "libx264" {
        args.extend([
            "-preset".to_string(),
            "ultrafast".to_string(),
            "-tune".to_string(),
            "zerolatency".to_string(),
            "-b:v".to_string(),
            format!("{bitrate}M"),
            "-g".to_string(),
            fps.to_string(),
            "-bf".to_string(),
            "0".to_string(),
        ]);
    } else if is_mf_hw {
        // `-quality 0` + `ld_vbr` + `display_remoting` activa el modo de velocidad máxima y
        // mínima latencia del codificador hardware Media Foundation (AMD/NVIDIA/Intel).
        args.extend([
            "-hw_encoding".to_string(),
            "1".to_string(),
            "-rate_control".to_string(),
            "ld_vbr".to_string(),
            "-quality".to_string(),
            "0".to_string(),
            "-b:v".to_string(),
            format!("{bitrate}M"),
            "-g".to_string(),
            fps.to_string(),
            "-bf".to_string(),
            "0".to_string(),
            "-scenario".to_string(),
            "display_remoting".to_string(),
        ]);
    } else if encoder == "h264_mf" {
        args.extend([
            "-rate_control".to_string(),
            "cbr".to_string(),
            "-b:v".to_string(),
            format!("{bitrate}M"),
            "-g".to_string(),
            fps.to_string(),
            "-bf".to_string(),
            "0".to_string(),
            "-scenario".to_string(),
            "display_remoting".to_string(),
        ]);
    } else {
        args.extend([
            "-b:v".to_string(),
            format!("{bitrate}M"),
            "-g".to_string(),
            fps.to_string(),
        ]);
    }

    if encoder == "libopenh264" {
        args.extend([
            "-bsf:v".to_string(),
            "h264_metadata=aud=insert,filter_units=remove_types=6|12".to_string(),
        ]);
    } else {
        // Eliminar NAL tipo 12 (Filler Data de CBR/VBR en cuadros pausados/estáticos) y SEI (6):
        // ahorra >95% de ancho de banda en reposo y evita que MediaCodec en Android parpadee al recibir filler.
        args.extend([
            "-bsf:v".to_string(),
            "filter_units=remove_types=6|12".to_string(),
        ]);
    }
    args.extend([
        "-flush_packets".to_string(),
        "1".to_string(),
        "-f".to_string(),
        "h264".to_string(),
        "pipe:1".to_string(),
    ]);
}

pub fn build_ffmpeg_capture_args(
    display: &DisplayTarget,
    opts: &HostStreamOptions,
    encoder: &str,
) -> Vec<String> {
    let fps = opts.fps.clamp(15, 120);
    let bitrate = opts.bit_rate_mbps.max(4);
    let filter = if encoder == "h264_mf_hw" {
        // Pipeline 100 % zero-copy en GPU D3D11 (sin hwdownload a RAM ni conversión NV12 por CPU).
        let scale_stage = if opts.max_width > 0 && display.width > opts.max_width {
            let (out_w, out_h) = scaled_even_dimensions(display, opts.max_width);
            format!("scale_d3d11=width={out_w}:height={out_h}:format=nv12")
        } else {
            "scale_d3d11=format=nv12".to_string()
        };
        format!(
            "ddagrab=output_idx={}:framerate={}:draw_mouse=1:allow_fallback=1:dup_frames=1,{scale_stage}",
            display.index, fps
        )
    } else {
        let scale_clause = if opts.max_width > 0 && display.width > opts.max_width {
            format!(",scale={}:-2:flags=lanczos", opts.max_width & !1)
        } else {
            String::new()
        };
        format!(
            "ddagrab=output_idx={}:framerate={}:draw_mouse=1:allow_fallback=1:dup_frames=1,hwdownload,format=bgra{scale_clause},format=nv12",
            display.index, fps
        )
    };

    let mut args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-fflags".to_string(),
        "nobuffer".to_string(),
        "-flags".to_string(),
        "low_delay".to_string(),
        "-max_delay".to_string(),
        "0".to_string(),
        "-filter_complex".to_string(),
        filter,
    ];
    append_h264_encoder_args(&mut args, encoder, fps, bitrate);
    args
}

pub fn build_ffmpeg_raw_pipe_args(
    src_w: u32,
    src_h: u32,
    out_w: u32,
    out_h: u32,
    opts: &HostStreamOptions,
    encoder: &str,
) -> Vec<String> {
    let fps = opts.fps.clamp(15, 60);
    let bitrate = opts.bit_rate_mbps.max(4);

    let mut args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-probesize".to_string(),
        "32".to_string(),
        "-analyzeduration".to_string(),
        "0".to_string(),
        "-fflags".to_string(),
        "nobuffer".to_string(),
        "-flags".to_string(),
        "low_delay".to_string(),
        "-avioflags".to_string(),
        "direct".to_string(),
        "-max_delay".to_string(),
        "0".to_string(),
        "-thread_queue_size".to_string(),
        "1".to_string(),
        "-f".to_string(),
        "rawvideo".to_string(),
        "-pix_fmt".to_string(),
        "nv12".to_string(),
        "-video_size".to_string(),
        format!("{src_w}x{src_h}"),
        "-framerate".to_string(),
        fps.to_string(),
        "-i".to_string(),
        "pipe:0".to_string(),
    ];
    if src_w != out_w || src_h != out_h {
        args.extend([
            "-vf".to_string(),
            format!("scale={out_w}:{out_h}:flags=fast_bilinear"),
        ]);
    }
    append_h264_encoder_args(&mut args, encoder, fps, bitrate);
    args
}

#[cfg(windows)]
pub fn enumerate_displays() -> Vec<DisplayTarget> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        DEVMODEW, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW, EnumDisplayMonitors,
        EnumDisplaySettingsW, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    };
    use windows_sys::core::BOOL;

    const MONITORINFOF_PRIMARY: u32 = 1;

    fn utf16_to_string(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        OsString::from_wide(&buf[..len])
            .to_string_lossy()
            .into_owned()
    }

    unsafe extern "system" fn callback(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = unsafe { &mut *(data as *mut Vec<DisplayTarget>) };
        let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(hmonitor, (&mut info.monitorInfo) as *mut MONITORINFO) } == 0 {
            return 1;
        }
        let r = info.monitorInfo.rcMonitor;
        let logical_width = (r.right - r.left).unsigned_abs().max(1);
        let logical_height = (r.bottom - r.top).unsigned_abs().max(1);
        let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
        let raw_name = utf16_to_string(&info.szDevice);

        // Obtener la resolución física real (sin virtualización DPI de Windows) para ddagrab 1:1.
        let mut devmode: DEVMODEW = unsafe { std::mem::zeroed() };
        devmode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        let (width, height) = if unsafe {
            EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut devmode)
        } != 0
            && devmode.dmPelsWidth > 0
            && devmode.dmPelsHeight > 0
        {
            (devmode.dmPelsWidth, devmode.dmPelsHeight)
        } else {
            (logical_width, logical_height)
        };

        let mut adapter_string = String::new();
        let mut adapter_id = String::new();
        for i in 0..32u32 {
            let mut adapter: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
            adapter.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut adapter, 0) } == 0 {
                break;
            }
            if utf16_to_string(&adapter.DeviceName).eq_ignore_ascii_case(&raw_name) {
                adapter_string = utf16_to_string(&adapter.DeviceString);
                adapter_id = utf16_to_string(&adapter.DeviceID);
                break;
            }
        }
        let mut dev: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        dev.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        let monitor_string =
            if unsafe { EnumDisplayDevicesW(info.szDevice.as_ptr(), 0, &mut dev, 0) } != 0 {
                utf16_to_string(&dev.DeviceString)
            } else {
                String::new()
            };
        let device_string = if !adapter_string.is_empty() {
            adapter_string.clone()
        } else {
            monitor_string.clone()
        };

        let index = list.len() as u32;
        let clean_name = raw_name.trim_start_matches(r"\\.\").to_string();
        let display_name = if clean_name.is_empty() {
            format!("Pantalla {}", index + 1)
        } else {
            clean_name
        };
        let is_virtual_idd = is_virtual_idd_adapter(&adapter_string)
            || is_virtual_idd_adapter(&adapter_id)
            || is_virtual_idd_adapter(&monitor_string);
        list.push(DisplayTarget {
            index,
            name: display_name,
            device_string,
            left: r.left,
            top: r.top,
            logical_width,
            logical_height,
            width,
            height,
            is_primary,
            is_virtual_idd,
        });
        1
    }

    let mut displays: Vec<DisplayTarget> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(callback),
            (&mut displays as *mut Vec<DisplayTarget>) as LPARAM,
        );
    }

    displays.sort_by_key(|d| (!d.is_primary, d.index));
    for (idx, d) in displays.iter_mut().enumerate() {
        d.index = idx as u32;
    }
    displays
}

#[cfg(not(windows))]
pub fn enumerate_displays() -> Vec<DisplayTarget> {
    Vec::new()
}

fn detect_local_lan_ip() -> Option<String> {
    crate::features::mcp::devices::primary_lan_ipv4().map(|ip| ip.to_string())
}

pub fn start_default_on_boot(opts: HostStreamOptions) {
    // Al arrancar con Windows (`--autostart`), los drivers de pantalla virtual (MttVDD),
    // la pila de red y `adb` pueden tardar varios segundos en quedar listos. Reintentamos
    // de forma acotada para que el puerto 49297 y el túnel USB nunca queden caídos al iniciar sesión.
    let mut attempt: u32 = 0;
    loop {
        let (ffmpeg_opt, adb_opt) = super::adb::detect_host_binaries();
        if let Some(ffmpeg_path) = ffmpeg_opt {
            let displays = enumerate_displays();
            let display = displays
                .iter()
                .find(|d| d.index == opts.display_index)
                .or_else(|| displays.first())
                .cloned()
                .unwrap_or_else(|| DisplayTarget {
                    index: opts.display_index,
                    name: "DISPLAY1".into(),
                    device_string: "Pantalla en inicialización".into(),
                    left: 0,
                    top: 0,
                    logical_width: 1920,
                    logical_height: 1080,
                    width: 1920,
                    height: 1080,
                    is_primary: true,
                    is_virtual_idd: false,
                });

            if start_host_stream(
                ffmpeg_path,
                adb_opt.as_deref(),
                None,
                display,
                opts.clone(),
            )
            .is_ok()
            {
                return;
            }
        }
        attempt = attempt.saturating_add(1);
        let delay = if attempt <= 15 {
            Duration::from_secs(2)
        } else {
            Duration::from_secs(8)
        };
        std::thread::sleep(delay);
    }
}

pub fn host_stream_state() -> HostStreamState {
    let Ok(slot) = server_slot().lock() else {
        return HostStreamState::default();
    };
    let Some(handle) = slot.as_ref() else {
        return HostStreamState::default();
    };
    handle.state.lock().map(|s| s.clone()).unwrap_or_default()
}

enum ClientHello {
    Monitor(Option<ClientDisplaySpec>),
    Mic(super::mic::MicStreamFormat),
    Speaker(super::mic::MicStreamFormat),
    FocusWatch,
    Clipboard,
    Webcam(super::webcam::WebcamHello),
}

fn try_read_client_hello(stream: &mut TcpStream) -> ClientHello {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(120)));
    let mut magic = [0u8; 4];
    let got_magic = stream.read_exact(&mut magic).is_ok();
    if !got_magic {
        let _ = stream.set_read_timeout(None);
        return ClientHello::Monitor(None);
    }
    if &magic == super::mic::FOCUS_HELLO_MAGIC {
        let _ = stream.set_read_timeout(None);
        return ClientHello::FocusWatch;
    }
    if &magic == super::clipboard::CLIPBOARD_HELLO_MAGIC {
        let mut payload = [0u8; 4];
        let got_payload = stream.read_exact(&mut payload).is_ok();
        let _ = stream.set_read_timeout(None);
        if got_payload && super::clipboard::parse_clipboard_hello(&payload) {
            return ClientHello::Clipboard;
        }
        return ClientHello::Monitor(None);
    }
    if &magic == super::webcam::WEBCAM_HELLO_MAGIC {
        let mut payload = [0u8; 8];
        let got_payload = stream.read_exact(&mut payload).is_ok();
        let _ = stream.set_read_timeout(None);
        if got_payload {
            if let Some(hello) = super::webcam::parse_webcam_hello(&payload) {
                return ClientHello::Webcam(hello);
            }
        }
        return ClientHello::Monitor(None);
    }
    if &magic == super::mic::MIC_HELLO_MAGIC {
        let mut payload = [0u8; 8];
        let got_payload = stream.read_exact(&mut payload).is_ok();
        let _ = stream.set_read_timeout(None);
        if got_payload {
            if let Some(fmt) = super::mic::parse_mic_hello(&payload) {
                return ClientHello::Mic(fmt);
            }
        }
        return ClientHello::Monitor(None);
    }
    if &magic == super::mic::SPEAKER_HELLO_MAGIC {
        let mut payload = [0u8; 8];
        let got_payload = stream.read_exact(&mut payload).is_ok();
        let _ = stream.set_read_timeout(None);
        if got_payload {
            if let Some(fmt) = super::mic::parse_mic_hello(&payload) {
                return ClientHello::Speaker(fmt);
            }
        }
        return ClientHello::Monitor(None);
    }
    if &magic == CLIENT_HELLO_MAGIC {
        let mut buf = [0u8; 6];
        let ok = stream.read_exact(&mut buf).is_ok();
        let _ = stream.set_read_timeout(None);
        if ok {
            let max_edge = u32::from(u16::from_be_bytes([buf[0], buf[1]]));
            let min_edge = u32::from(u16::from_be_bytes([buf[2], buf[3]]));
            let refresh_fps = u16::from_be_bytes([buf[4], buf[5]]);
            if max_edge >= 320 && min_edge >= 240 {
                return ClientHello::Monitor(Some(ClientDisplaySpec {
                    max_edge,
                    min_edge,
                    refresh_fps,
                }));
            }
        }
    }
    let _ = stream.set_read_timeout(None);
    ClientHello::Monitor(None)
}

#[derive(Default)]
struct TapProbeState {
    seq: u64,
    x: i32,
    y: i32,
}

pub fn start_host_stream(
    ffmpeg_path: PathBuf,
    adb_path: Option<&Path>,
    usb_serial: Option<&str>,
    display: DisplayTarget,
    opts: HostStreamOptions,
) -> Result<HostStreamState, String> {
    stop_host_stream(adb_path);

    let port = if opts.port == 0 {
        SCREEN_STREAM_PORT
    } else {
        opts.port
    };
    let listener = TcpListener::bind(("0.0.0.0", port))
        .map_err(|e| format!("No se pudo abrir el puerto TCP {port}: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("No se pudo configurar el socket TCP: {e}"))?;

    let usb_reverse_serial = match (adb_path, usb_serial) {
        (Some(adb), Some(serial)) if setup_reverse_port(adb, serial, port).is_ok() => {
            let _ = setup_reverse_port(adb, serial, 49295);
            Some(serial.to_string())
        }
        _ => None,
    };

    let (init_w, init_h) = scaled_even_dimensions(&display, opts.max_width);
    let initial_state = HostStreamState {
        running: true,
        port,
        listen_ip: detect_local_lan_ip(),
        display_name: display.label(),
        width: init_w,
        height: init_h,
        usb_reverse_serial: usb_reverse_serial.clone(),
        clients_connected: 0,
        last_error: None,
    };

    let stop_flag = Arc::new(AtomicBool::new(false));
    super::clipboard::ensure_watcher_started(Arc::clone(&stop_flag));
    let state = Arc::new(Mutex::new(initial_state.clone()));
    let active_monitor: Arc<Mutex<Option<ActiveMonitorHandle>>> = Arc::new(Mutex::new(None));
    let tap_probe = Arc::new(Mutex::new(TapProbeState::default()));

    // Hilo ligero que configura `adb reverse` automáticamente al conectar cualquier teléfono por USB
    // (aunque se enchufe después de arrancar Synapse), evitando ECONNREFUSED en modo USB.
    if let Some(adb_for_usb) = adb_path.map(Path::to_path_buf) {
        let usb_stop = Arc::clone(&stop_flag);
        let usb_state = Arc::clone(&state);
        std::thread::spawn(move || {
            let mut mapped: Option<(String, Option<String>)> = None;
            while !usb_stop.load(Ordering::Relaxed) {
                if let Ok(devs) = super::adb::list_devices(&adb_for_usb) {
                    let ready_usb = devs
                        .into_iter()
                        .find(|d| d.is_ready() && d.transport == super::TransportKind::Usb);
                    match ready_usb {
                        Some(dev) => {
                            let key = (dev.serial.clone(), dev.transport_id.clone());
                            if mapped.as_ref() != Some(&key) {
                                if setup_reverse_port(&adb_for_usb, &dev.serial, port).is_ok() {
                                    let _ = setup_reverse_port(&adb_for_usb, &dev.serial, 49295);
                                    mapped = Some(key);
                                    if let Ok(mut st) = usb_state.lock() {
                                        st.usb_reverse_serial = Some(dev.serial);
                                    }
                                }
                            }
                        }
                        None => {
                            if mapped.take().is_some() {
                                if let Ok(mut st) = usb_state.lock() {
                                    st.usb_reverse_serial = None;
                                }
                            }
                        }
                    }
                }
                for _ in 0..30 {
                    if usb_stop.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });
    }

    let stop_thread = Arc::clone(&stop_flag);
    let state_thread = Arc::clone(&state);
    let monitor_thread = Arc::clone(&active_monitor);
    let tap_probe_thread = Arc::clone(&tap_probe);

    std::thread::spawn(move || {
        let mut listener_opt = Some(listener);
        let mut consecutive_accept_errors: u32 = 0;
        while !stop_thread.load(Ordering::Relaxed) {
            let Some(active_listener) = listener_opt.as_ref() else {
                match TcpListener::bind(("0.0.0.0", port)) {
                    Ok(rebound) => {
                        let _ = rebound.set_nonblocking(true);
                        listener_opt = Some(rebound);
                        consecutive_accept_errors = 0;
                        if let Ok(mut st) = state_thread.lock() {
                            st.running = true;
                            st.listen_ip = detect_local_lan_ip();
                            st.last_error = None;
                        }
                    }
                    Err(err) => {
                        if let Ok(mut st) = state_thread.lock() {
                            st.last_error =
                                Some(format!("Reconectando puerto {port} tras cambio de red: {err}"));
                        }
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
                continue;
            };
            match active_listener.accept() {
                Ok((mut stream, addr)) => {
                    consecutive_accept_errors = 0;
                    if !crate::features::mcp::devices::local_address(addr.ip()) {
                        continue;
                    }
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_nodelay(true);
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

                    let hello = try_read_client_hello(&mut stream);
                    let client_spec = match hello {
                        ClientHello::Mic(fmt) => {
                            let mic_stop = Arc::clone(&stop_thread);
                            let pref_out = opts.mic_output_device.clone();
                            std::thread::spawn(move || {
                                super::mic::handle_mic_stream(
                                    stream,
                                    fmt,
                                    pref_out.as_deref(),
                                    &mic_stop,
                                );
                            });
                            continue;
                        }
                        ClientHello::Speaker(fmt) => {
                            let spk_stop = Arc::clone(&stop_thread);
                            let pref_in = opts.speaker_input_device.clone();
                            std::thread::spawn(move || {
                                super::mic::handle_speaker_stream(
                                    stream,
                                    fmt,
                                    pref_in.as_deref(),
                                    &spk_stop,
                                );
                            });
                            continue;
                        }
                        ClientHello::FocusWatch => {
                            let focus_stop = Arc::clone(&stop_thread);
                            let focus_probe = Arc::clone(&tap_probe_thread);
                            std::thread::spawn(move || {
                                serve_text_focus_watch(stream, &focus_stop, focus_probe);
                            });
                            continue;
                        }
                        ClientHello::Clipboard => {
                            let clip_stop = Arc::clone(&stop_thread);
                            std::thread::spawn(move || {
                                super::clipboard::handle_clipboard_stream(stream, &clip_stop);
                            });
                            continue;
                        }
                        ClientHello::Webcam(hello) => {
                            let cam_stop = Arc::clone(&stop_thread);
                            std::thread::spawn(move || {
                                super::webcam::handle_webcam_stream(stream, hello, &cam_stop);
                            });
                            continue;
                        }
                        ClientHello::Monitor(spec) => spec,
                    };

                    // Si había una sesión de monitor previa, la cerramos antes de iniciar la nueva
                    // sin bloquear jamás `listener.accept()` para audio/micrófono/foco.
                    if let Ok(mut guard) = monitor_thread.lock() {
                        if let Some(prev) = guard.take() {
                            prev.terminate();
                        }
                    }

                    // Releer geometría física actual del monitor por si cambió la resolución/orientación
                    // o si apareció/desapareció el monitor virtual Synapse.
                    let all_live = enumerate_displays();
                    let mut live_display = all_live
                        .iter()
                        .find(|d| d.index == display.index)
                        .or_else(|| all_live.first())
                        .cloned()
                        .unwrap_or_else(|| display.clone());
                    if live_display.width <= 800 {
                        if let Some(better) = all_live.iter().find(|d| d.width > 800) {
                            live_display = better.clone();
                        }
                    }
                    if let Some(spec) = client_spec {
                        if apply_phone_resolution_to_virtual_display(&live_display, spec) {
                            std::thread::sleep(Duration::from_millis(250));
                            let refreshed = enumerate_displays();
                            if let Some(updated) = refreshed
                                .iter()
                                .find(|d| d.name.eq_ignore_ascii_case(&live_display.name))
                                .or_else(|| refreshed.get(live_display.index as usize))
                            {
                                live_display = updated.clone();
                            }
                        }
                    }

                    let mut session_opts = opts.clone();
                    session_opts.max_width =
                        effective_max_width(&live_display, opts.max_width, client_spec);
                    let (out_w, out_h) =
                        scaled_even_dimensions(&live_display, session_opts.max_width);

                    let this_monitor_stop = Arc::new(AtomicBool::new(false));
                    let this_monitor_child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
                    if let Ok(mut guard) = monitor_thread.lock() {
                        *guard = Some(ActiveMonitorHandle {
                            stop: Arc::clone(&this_monitor_stop),
                            child: Arc::clone(&this_monitor_child),
                        });
                    }

                    if let Ok(mut input_stream) = stream.try_clone() {
                        let _ = input_stream.set_nonblocking(false);
                        let _ = input_stream.set_read_timeout(None);
                        let input_stop = Arc::clone(&stop_thread);
                        let session_input_stop = Arc::clone(&this_monitor_stop);
                        let session_input_child = Arc::clone(&this_monitor_child);
                        let input_display = live_display.clone();
                        let input_probe = Arc::clone(&tap_probe_thread);
                        std::thread::spawn(move || {
                            let mut touch_session = TouchSession::default();
                            while !input_stop.load(Ordering::Relaxed)
                                && !session_input_stop.load(Ordering::Relaxed)
                            {
                                match read_remote_input_event(&mut input_stream) {
                                    Ok(Some(ev)) => inject_remote_input(
                                        &ev,
                                        &input_display,
                                        &input_probe,
                                        &mut touch_session,
                                    ),
                                    Ok(None) | Err(_) => break,
                                }
                            }
                            touch_session.release_all();
                            // Al desconectarse el cliente TCP, detener inmediatamente ffmpeg
                            // aunque ddagrab estuviera esperando fotogramas (evita zombies).
                            session_input_stop.store(true, Ordering::Relaxed);
                            if let Ok(mut guard) = session_input_child.lock() {
                                if let Some(mut c) = guard.take() {
                                    let _ = c.kill();
                                }
                            }
                        });
                    }

                    if let Ok(mut st) = state_thread.lock() {
                        st.clients_connected = 1;
                        st.width = out_w;
                        st.height = out_h;
                        st.display_name = live_display.label();
                        st.last_error = None;
                    }

                    let ffmpeg_for_client = ffmpeg_path.clone();
                    let state_for_client = Arc::clone(&state_thread);
                    let server_stop_for_client = Arc::clone(&stop_thread);
                    std::thread::spawn(move || {
                        if let Err(err) = stream_to_client(
                            stream,
                            &ffmpeg_for_client,
                            &live_display,
                            &session_opts,
                            out_w,
                            out_h,
                            &this_monitor_stop,
                            &this_monitor_child,
                        ) {
                            if !server_stop_for_client.load(Ordering::Relaxed)
                                && !this_monitor_stop.load(Ordering::Relaxed)
                            {
                                if let Ok(mut st) = state_for_client.lock() {
                                    st.last_error = Some(err);
                                }
                            }
                        }
                        this_monitor_stop.store(true, Ordering::Relaxed);
                        if let Ok(mut guard) = this_monitor_child.lock() {
                            if let Some(mut c) = guard.take() {
                                let _ = c.kill();
                                let _ = c.wait();
                            }
                        }
                        if let Ok(mut st) = state_for_client.lock() {
                            if st.clients_connected > 0 {
                                st.clients_connected = st.clients_connected.saturating_sub(1);
                            }
                        }
                    });
                }
                Err(ref err)
                    if err.kind() == std::io::ErrorKind::WouldBlock
                        || err.kind() == std::io::ErrorKind::Interrupted =>
                {
                    std::thread::sleep(Duration::from_millis(40));
                }
                Err(err) => {
                    if stop_thread.load(Ordering::Relaxed) {
                        break;
                    }
                    consecutive_accept_errors = consecutive_accept_errors.saturating_add(1);
                    if let Ok(mut st) = state_thread.lock() {
                        st.last_error = Some(format!("Error aceptando conexión: {err}"));
                    }
                    if consecutive_accept_errors >= 5 {
                        // Soltar el socket previo y re-abrir el puerto (p. ej. tras suspensión o reconexión de VPN/Wi-Fi).
                        listener_opt = None;
                        std::thread::sleep(Duration::from_millis(400));
                    } else {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        }
        if let Ok(mut guard) = monitor_thread.lock() {
            if let Some(prev) = guard.take() {
                prev.terminate();
            }
        }
        if let Ok(mut st) = state_thread.lock() {
            st.running = false;
            st.clients_connected = 0;
        }
    });

    if let Ok(mut slot) = server_slot().lock() {
        *slot = Some(ServerHandle {
            stop_flag,
            state,
            active_monitor,
            usb_serial: usb_reverse_serial,
            port,
        });
    }

    Ok(initial_state)
}

#[cfg(windows)]
mod gdi_capture {
    use std::ffi::c_void;
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SRCCOPY,
        SelectObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, GetCursorInfo, GetIconInfo, ICONINFO,
    };

    pub struct GdiScreenCapturer {
        screen_dc: HDC,
        mem_dc: HDC,
        dib: HBITMAP,
        old_obj: HGDIOBJ,
        bits: *mut u8,
        left: i32,
        top: i32,
        width: u32,
        height: u32,
        byte_len: usize,
    }

    impl GdiScreenCapturer {
        pub fn new(left: i32, top: i32, width: u32, height: u32) -> Result<Self, String> {
            let screen_dc = unsafe { GetDC(std::ptr::null_mut()) };
            if screen_dc.is_null() {
                return Err("No se pudo abrir DC de pantalla (GDI)".into());
            }
            let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
            if mem_dc.is_null() {
                unsafe { ReleaseDC(std::ptr::null_mut(), screen_dc) };
                return Err("No se pudo crear DC compatible (GDI)".into());
            }

            let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // Top-down BGRA
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            };

            let mut bits_void: *mut c_void = std::ptr::null_mut();
            let dib = unsafe {
                CreateDIBSection(
                    mem_dc,
                    &bmi,
                    DIB_RGB_COLORS,
                    &mut bits_void,
                    std::ptr::null_mut(),
                    0,
                )
            };
            if dib.is_null() || bits_void.is_null() {
                unsafe {
                    DeleteDC(mem_dc);
                    ReleaseDC(std::ptr::null_mut(), screen_dc);
                }
                return Err("No se pudo crear DIBSection para captura GDI".into());
            }

            let old_obj = unsafe { SelectObject(mem_dc, dib) };
            let byte_len = (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(4);

            Ok(Self {
                screen_dc,
                mem_dc,
                dib,
                old_obj,
                bits: bits_void.cast::<u8>(),
                left,
                top,
                width,
                height,
                byte_len,
            })
        }

        pub fn capture_frame(&mut self) -> Result<&[u8], String> {
            let ok = unsafe {
                BitBlt(
                    self.mem_dc,
                    0,
                    0,
                    self.width as i32,
                    self.height as i32,
                    self.screen_dc,
                    self.left,
                    self.top,
                    SRCCOPY,
                )
            };
            if ok == 0 {
                return Err("BitBlt falló al capturar pantalla".into());
            }
            self.draw_cursor();
            Ok(unsafe { std::slice::from_raw_parts(self.bits, self.byte_len) })
        }

        fn draw_cursor(&self) {
            let mut ci: CURSORINFO = unsafe { std::mem::zeroed() };
            ci.cbSize = std::mem::size_of::<CURSORINFO>() as u32;
            if unsafe { GetCursorInfo(&mut ci) } == 0
                || (ci.flags & CURSOR_SHOWING) == 0
                || ci.hCursor.is_null()
            {
                return;
            }
            let mut hot_x = 0i32;
            let mut hot_y = 0i32;
            let mut ii: ICONINFO = unsafe { std::mem::zeroed() };
            if unsafe { GetIconInfo(ci.hCursor, &mut ii) } != 0 {
                hot_x = ii.xHotspot as i32;
                hot_y = ii.yHotspot as i32;
                if !ii.hbmMask.is_null() {
                    unsafe { DeleteObject(ii.hbmMask) };
                }
                if !ii.hbmColor.is_null() {
                    unsafe { DeleteObject(ii.hbmColor) };
                }
            }
            let x = ci.ptScreenPos.x - self.left - hot_x;
            let y = ci.ptScreenPos.y - self.top - hot_y;
            if x > -64 && y > -64 && x < self.width as i32 + 64 && y < self.height as i32 + 64 {
                unsafe {
                    let _ = DrawIconEx(
                        self.mem_dc,
                        x,
                        y,
                        ci.hCursor,
                        0,
                        0,
                        0,
                        std::ptr::null_mut(),
                        DI_NORMAL,
                    );
                }
            }
        }
    }

    impl Drop for GdiScreenCapturer {
        fn drop(&mut self) {
            unsafe {
                if !self.old_obj.is_null() {
                    let _ = SelectObject(self.mem_dc, self.old_obj);
                }
                if !self.dib.is_null() {
                    let _ = DeleteObject(self.dib);
                }
                if !self.mem_dc.is_null() {
                    let _ = DeleteDC(self.mem_dc);
                }
                if !self.screen_dc.is_null() {
                    let _ = ReleaseDC(std::ptr::null_mut(), self.screen_dc);
                }
            }
        }
    }
}

#[cfg(all(windows, test))]
pub(super) fn probe_gdi_capture_for_test() -> Result<(u32, u32, usize), String> {
    let displays = enumerate_displays();
    let d = displays
        .first()
        .ok_or_else(|| "No se encontraron pantallas activas".to_string())?;
    let w = (d.logical_width.max(2) & !1).min(320);
    let h = (d.logical_height.max(2) & !1).min(180);
    let mut cap = gdi_capture::GdiScreenCapturer::new(d.left, d.top, w, h)?;
    let frame = cap.capture_frame()?;
    Ok((w, h, frame.len()))
}

fn spawn_stderr_collector(
    stderr: Option<std::process::ChildStderr>,
) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut out = String::new();
        if let Some(mut se) = stderr {
            let mut chunk = [0u8; 1024];
            while let Ok(n) = se.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                if out.len() < 4096 {
                    out.push_str(&String::from_utf8_lossy(&chunk[..n]));
                }
            }
        }
        out
    })
}

fn kill_and_wait_child(child_slot: &Arc<Mutex<Option<Child>>>) {
    let finished_child = child_slot.lock().ok().and_then(|mut s| s.take());
    if let Some(mut c) = finished_child {
        let _ = c.kill();
        let _ = c.wait();
    }
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn stream_via_gdi_pipe(
    stream: &mut TcpStream,
    ffmpeg_path: &Path,
    display: &DisplayTarget,
    opts: &HostStreamOptions,
    out_w: u32,
    out_h: u32,
    stop_flag: &Arc<AtomicBool>,
    child_slot: &Arc<Mutex<Option<Child>>>,
) -> Result<(), String> {
    let cap_w = display.logical_width.max(2) & !1;
    let cap_h = display.logical_height.max(2) & !1;
    let fps = opts.fps.clamp(15, 60);
    let frame_interval = Duration::from_nanos(1_000_000_000u64 / u64::from(fps));

    let mut last_err = String::new();
    for encoder in ["h264_amf", "h264_nvenc", "h264_mf_hw_cpu", "h264_mf", "libx264", "libopenh264"] {
        if stop_flag.load(Ordering::Relaxed) {
            return Ok(());
        }
        let args = build_ffmpeg_raw_pipe_args(cap_w, cap_h, out_w, out_h, opts, encoder);
        let mut cmd = Command::new(ffmpeg_path);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        configure_hidden_command(&mut cmd);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("No se pudo iniciar ffmpeg (GDI): {e}"))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "ffmpeg (GDI) no expuso stdin".to_string())?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| "ffmpeg (GDI) no expuso stdout".to_string())?;
        let stderr_handle = spawn_stderr_collector(child.stderr.take());

        if let Ok(mut slot) = child_slot.lock() {
            *slot = Some(child);
        }

        let pipe_stop = Arc::new(AtomicBool::new(false));
        let feeder_stop = Arc::clone(&pipe_stop);
        let feeder_session_stop = Arc::clone(stop_flag);
        let left = display.left;
        let top = display.top;
        let feeder_handle = std::thread::spawn(move || {
            crate::platform::prelogin_service::attach_thread_to_active_input_desktop();
            let Ok(mut capturer) = gdi_capture::GdiScreenCapturer::new(left, top, cap_w, cap_h)
            else {
                return;
            };
            let mut nv12_buf = Vec::with_capacity((cap_w as usize) * (cap_h as usize) * 3 / 2);
            while !feeder_stop.load(Ordering::Relaxed)
                && !feeder_session_stop.load(Ordering::Relaxed)
            {
                let started = std::time::Instant::now();
                let Ok(frame) = capturer.capture_frame() else {
                    std::thread::sleep(Duration::from_millis(8));
                    continue;
                };
                bgra_to_nv12(frame, cap_w as usize, cap_h as usize, &mut nv12_buf);
                if stdin.write_all(&nv12_buf).is_err() {
                    break;
                }
                let elapsed = started.elapsed();
                if elapsed < frame_interval {
                    std::thread::sleep(frame_interval - elapsed);
                }
            }
            drop(stdin);
        });

        let mut buf = vec![0u8; 64 * 1024];
        let mut sent_any = false;
        let mut write_broken = false;
        loop {
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            match stdout.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    sent_any = true;
                    if stream.write_all(&buf[..n]).is_err() {
                        write_broken = true;
                        break;
                    }
                }
                Err(_) => break,
            }
        }

        pipe_stop.store(true, Ordering::Relaxed);
        kill_and_wait_child(child_slot);
        let _ = feeder_handle.join();
        let err_buf = stderr_handle.join().unwrap_or_default();

        if sent_any || write_broken || stop_flag.load(Ordering::Relaxed) {
            return Ok(());
        }
        last_err = if err_buf.trim().is_empty() {
            format!("El codificador {encoder} (GDI) no produjo fotogramas.")
        } else {
            err_buf.trim().to_string()
        };
    }

    Err(last_err)
}

/// Mantiene Windows despierto (sin apagar pantalla ni entrar en suspensión híbrida)
/// mientras una sesión activa de Monitor en el teléfono está conectada.
struct KeepAwakeGuard;

impl KeepAwakeGuard {
    fn acquire() -> Self {
        #[cfg(windows)]
        {
            const ES_CONTINUOUS: u32 = 0x8000_0000;
            const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
            const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn SetThreadExecutionState(es_flags: u32) -> u32;
            }
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
            }
        }
        Self
    }
}

impl Drop for KeepAwakeGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            const ES_CONTINUOUS: u32 = 0x8000_0000;
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn SetThreadExecutionState(es_flags: u32) -> u32;
            }
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stream_to_client(
    mut stream: TcpStream,
    ffmpeg_path: &Path,
    display: &DisplayTarget,
    opts: &HostStreamOptions,
    out_w: u32,
    out_h: u32,
    stop_flag: &Arc<AtomicBool>,
    child_slot: &Arc<Mutex<Option<Child>>>,
) -> Result<(), String> {
    let _keep_awake = KeepAwakeGuard::acquire();
    let header = encode_stream_header(out_w, out_h);
    stream
        .write_all(&header)
        .map_err(|e| format!("No se pudo enviar cabecera al cliente: {e}"))?;
    let _ = stream.flush();

    // Intentar siempre primero `ddagrab` GPU (60 fps y mínima latencia) con filtro anti-filler NAL 12.
    // Solo si `ddagrab` no entrega el primer cuadro a tiempo (o se bloquea a mitad de sesión),
    // saltar automáticamente a la captura GDI NV12 optimizada de baja latencia.
    #[cfg(windows)]
    if ddagrab_in_cooldown() {
        return stream_via_gdi_pipe(
            &mut stream,
            ffmpeg_path,
            display,
            opts,
            out_w,
            out_h,
            stop_flag,
            child_slot,
        );
    }

    let mut last_err = String::new();
    let mut ddagrab_stalled = false;
    // Priorizar codificadores nativos estables (`h264_amf`, `h264_nvenc`) antes que `h264_mf`
    // y evitar D3D11 zero-copy hacia `h264_mf` (provoca BSOD 0x00000119 en AMD Radeon 780M).
    for encoder in ["h264_amf", "h264_nvenc", "h264_mf_hw_cpu", "h264_mf", "libx264", "libopenh264"] {
        if stop_flag.load(Ordering::Relaxed) {
            return Ok(());
        }
        let args = build_ffmpeg_capture_args(display, opts, encoder);
        let mut cmd = Command::new(ffmpeg_path);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        configure_hidden_command(&mut cmd);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("No se pudo iniciar ffmpeg: {e}"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| "ffmpeg no expuso stdout".to_string())?;
        let stderr_handle = spawn_stderr_collector(child.stderr.take());

        if let Ok(mut slot) = child_slot.lock() {
            *slot = Some(child);
        }

        // Watchdog de actividad: detecta tanto bloqueo inicial (1.8 s) como congelamiento
        // a mitad de sesión (>2.5 s sin bytes) para saltar al fallback GDI sin colgar la imagen.
        let last_activity = Arc::new(Mutex::new(std::time::Instant::now()));
        let got_first_frame = Arc::new(AtomicBool::new(false));
        let watchdog_fired = Arc::new(AtomicBool::new(false));
        let watchdog_done = Arc::new(AtomicBool::new(false));
        let wd_last = Arc::clone(&last_activity);
        let wd_got = Arc::clone(&got_first_frame);
        let wd_fired = Arc::clone(&watchdog_fired);
        let wd_done = Arc::clone(&watchdog_done);
        let wd_stop = Arc::clone(stop_flag);
        let wd_child = Arc::clone(child_slot);
        let wd_first_limit_ms: u64 = if display.is_virtual_idd { 1000 } else { 1600 };
        let wd_handle = std::thread::spawn(move || {
            while !wd_done.load(Ordering::Relaxed) && !wd_stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(60));
                let elapsed = wd_last
                    .lock()
                    .map(|t| t.elapsed())
                    .unwrap_or_default();
                let limit = if wd_got.load(Ordering::Relaxed) {
                    Duration::from_millis(3000)
                } else {
                    Duration::from_millis(wd_first_limit_ms)
                };
                if elapsed >= limit {
                    wd_fired.store(true, Ordering::Relaxed);
                    if let Ok(mut guard) = wd_child.lock() {
                        if let Some(mut c) = guard.take() {
                            let _ = c.kill();
                        }
                    }
                    return;
                }
            }
        });

        let mut buf = vec![0u8; 64 * 1024];
        let mut sent_any = false;
        let mut write_broken = false;
        loop {
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            match stdout.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if !sent_any {
                        sent_any = true;
                        got_first_frame.store(true, Ordering::Relaxed);
                    }
                    if let Ok(mut t) = last_activity.lock() {
                        *t = std::time::Instant::now();
                    }
                    if stream.write_all(&buf[..n]).is_err() {
                        write_broken = true;
                        break;
                    }
                }
                Err(_) => break,
            }
        }

        watchdog_done.store(true, Ordering::Relaxed);
        kill_and_wait_child(child_slot);
        let _ = wd_handle.join();
        let err_buf = stderr_handle.join().unwrap_or_default();

        if watchdog_fired.load(Ordering::Relaxed) && !write_broken && !stop_flag.load(Ordering::Relaxed) {
            ddagrab_stalled = true;
            mark_ddagrab_stalled();
            break;
        }

        if sent_any || write_broken || stop_flag.load(Ordering::Relaxed) {
            return Ok(());
        }

        last_err = if err_buf.trim().is_empty() {
            format!("El codificador {encoder} no produjo fotogramas.")
        } else {
            err_buf.trim().to_string()
        };
    }

    #[cfg(windows)]
    if !stop_flag.load(Ordering::Relaxed) && (ddagrab_stalled || !last_err.is_empty()) {
        return stream_via_gdi_pipe(
            &mut stream,
            ffmpeg_path,
            display,
            opts,
            out_w,
            out_h,
            stop_flag,
            child_slot,
        );
    }

    Err(last_err)
}

pub fn read_remote_input_event<R: Read>(reader: &mut R) -> Result<Option<RemoteInputEvent>, String> {
    let mut head = [0u8; 5];
    match reader.read_exact(&mut head) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.to_string()),
    }
    if &head[0..4] != INPUT_HEADER_MAGIC {
        return Err("Cabecera de entrada inválida".into());
    }
    match head[4] {
        1 => {
            let mut len_bytes = [0u8; 2];
            reader
                .read_exact(&mut len_bytes)
                .map_err(|e| e.to_string())?;
            let len = u16::from_be_bytes(len_bytes) as usize;
            if len == 0 || len > 512 {
                return Err("Longitud de texto fuera de rango".into());
            }
            let mut text_buf = vec![0u8; len];
            reader
                .read_exact(&mut text_buf)
                .map_err(|e| e.to_string())?;
            let text = String::from_utf8(text_buf).map_err(|_| "UTF-8 inválido".to_string())?;
            Ok(Some(RemoteInputEvent::Text(text)))
        }
        2 => {
            let mut payload = [0u8; 3];
            reader.read_exact(&mut payload).map_err(|e| e.to_string())?;
            let modifiers = payload[0];
            let vk = u16::from_be_bytes([payload[1], payload[2]]);
            Ok(Some(RemoteInputEvent::VirtualKey { modifiers, vk }))
        }
        3 => {
            let mut payload = [0u8; 5];
            reader.read_exact(&mut payload).map_err(|e| e.to_string())?;
            let button = payload[0];
            let x_norm = u16::from_be_bytes([payload[1], payload[2]]);
            let y_norm = u16::from_be_bytes([payload[3], payload[4]]);
            Ok(Some(RemoteInputEvent::MouseClick {
                button,
                x_norm,
                y_norm,
            }))
        }
        4 => {
            let mut count_buf = [0u8; 1];
            reader
                .read_exact(&mut count_buf)
                .map_err(|e| e.to_string())?;
            let count = usize::from(count_buf[0]);
            if count == 0 || count > 10 {
                return Err(format!("Cantidad de contactos táctiles inválida: {count}"));
            }
            let mut buf = vec![0u8; count * 6];
            reader.read_exact(&mut buf).map_err(|e| e.to_string())?;
            let mut contacts = Vec::with_capacity(count);
            for chunk in buf.chunks_exact(6) {
                contacts.push(RemoteTouchContact {
                    id: chunk[0],
                    action: chunk[1],
                    x_norm: u16::from_be_bytes([chunk[2], chunk[3]]),
                    y_norm: u16::from_be_bytes([chunk[4], chunk[5]]),
                });
            }
            Ok(Some(RemoteInputEvent::TouchFrame(contacts)))
        }
        other => Err(format!("Tipo de evento desconocido: {other}")),
    }
}

#[derive(Default)]
struct TouchSession {
    #[cfg(windows)]
    active: std::collections::BTreeMap<u8, (i32, i32)>,
}

impl TouchSession {
    fn release_all(&mut self) {
        #[cfg(windows)]
        {
            if !self.active.is_empty() {
                touch_injection::cancel_all(&mut self.active);
            }
        }
    }
}

#[cfg(windows)]
mod touch_injection {
    use super::RemoteTouchContact;
    use std::collections::BTreeMap;
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::core::BOOL;

    const PT_TOUCH: u32 = 2;
    const TOUCH_FEEDBACK_DEFAULT: u32 = 0x1;
    const TOUCH_FLAG_NONE: u32 = 0x0;
    const TOUCH_MASK_CONTACTAREA: u32 = 0x0000_0001;
    const TOUCH_MASK_ORIENTATION: u32 = 0x0000_0002;
    const TOUCH_MASK_PRESSURE: u32 = 0x0000_0004;

    const POINTER_FLAG_INRANGE: u32 = 0x0000_0002;
    const POINTER_FLAG_INCONTACT: u32 = 0x0000_0004;
    const POINTER_FLAG_CANCELED: u32 = 0x0000_8000;
    const POINTER_FLAG_DOWN: u32 = 0x0001_0000;
    const POINTER_FLAG_UPDATE: u32 = 0x0002_0000;
    const POINTER_FLAG_UP: u32 = 0x0004_0000;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub(super) struct PointerInfo {
        pointer_type: u32,
        pointer_id: u32,
        frame_id: u32,
        pointer_flags: u32,
        source_device: *mut c_void,
        hwnd_target: *mut c_void,
        pt_pixel_location: POINT,
        pt_himetric_location: POINT,
        pt_pixel_location_raw: POINT,
        pt_himetric_location_raw: POINT,
        dw_time: u32,
        history_count: u32,
        input_data: i32,
        dw_key_states: u32,
        performance_count: u64,
        button_change_type: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub(super) struct PointerTouchInfo {
        pointer_info: PointerInfo,
        touch_flags: u32,
        touch_mask: u32,
        rc_contact: RECT,
        rc_contact_raw: RECT,
        orientation: u32,
        pressure: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn InitializeTouchInjection(max_count: u32, dw_mode: u32) -> BOOL;
        fn InjectTouchInput(count: u32, contacts: *const PointerTouchInfo) -> BOOL;
    }

    static TOUCH_READY: OnceLock<bool> = OnceLock::new();

    pub(super) fn ensure_initialized() -> bool {
        *TOUCH_READY.get_or_init(|| unsafe {
            InitializeTouchInjection(10, TOUCH_FEEDBACK_DEFAULT) != 0
        })
    }

    fn make_contact(id: u8, x: i32, y: i32, flags: u32) -> PointerTouchInfo {
        let mut info: PointerTouchInfo = unsafe { std::mem::zeroed() };
        info.pointer_info.pointer_type = PT_TOUCH;
        info.pointer_info.pointer_id = u32::from(id);
        info.pointer_info.pointer_flags = flags;
        info.pointer_info.pt_pixel_location = POINT { x, y };
        info.touch_flags = TOUCH_FLAG_NONE;
        info.touch_mask = TOUCH_MASK_CONTACTAREA | TOUCH_MASK_ORIENTATION | TOUCH_MASK_PRESSURE;
        info.rc_contact = RECT {
            left: x - 2,
            top: y - 2,
            right: x + 2,
            bottom: y + 2,
        };
        info.orientation = 90;
        info.pressure = 32_000;
        info
    }

    pub(super) fn inject_frame(
        active: &mut BTreeMap<u8, (i32, i32)>,
        contacts: &[(RemoteTouchContact, i32, i32)],
    ) -> bool {
        if !ensure_initialized() {
            return false;
        }

        let mut frame: Vec<PointerTouchInfo> = Vec::with_capacity(10);
        let mut seen: [bool; 16] = [false; 16];

        for &(c, px_x, px_y) in contacts {
            let id = c.id.min(9);
            seen[usize::from(id)] = true;
            let was_active = active.contains_key(&id);

            match c.action {
                // 1 = DOWN
                1 => {
                    let flags = if was_active {
                        POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT
                    } else {
                        POINTER_FLAG_DOWN | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT
                    };
                    active.insert(id, (px_x, px_y));
                    frame.push(make_contact(id, px_x, px_y, flags));
                }
                // 2 = UPDATE
                2 => {
                    let flags = if was_active {
                        POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT
                    } else {
                        POINTER_FLAG_DOWN | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT
                    };
                    active.insert(id, (px_x, px_y));
                    frame.push(make_contact(id, px_x, px_y, flags));
                }
                // 3 = UP
                3 => {
                    if was_active {
                        active.remove(&id);
                        frame.push(make_contact(id, px_x, px_y, POINTER_FLAG_UP));
                    }
                }
                // 4 = CANCEL
                4 => {
                    if was_active {
                        active.remove(&id);
                        frame.push(make_contact(
                            id,
                            px_x,
                            px_y,
                            POINTER_FLAG_UP | POINTER_FLAG_CANCELED,
                        ));
                    }
                }
                _ => {}
            }
        }

        // Windows exige que cada llamada a InjectTouchInput incluya todos los contactos aún activos.
        for (&id, &(ax, ay)) in active.iter() {
            if usize::from(id) < seen.len() && !seen[usize::from(id)] {
                frame.push(make_contact(
                    id,
                    ax,
                    ay,
                    POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
                ));
            }
        }

        if frame.is_empty() {
            return true;
        }

        let ok = unsafe { InjectTouchInput(frame.len() as u32, frame.as_ptr()) != 0 };
        if !ok {
            active.clear();
        }
        ok
    }

    pub(super) fn cancel_all(active: &mut BTreeMap<u8, (i32, i32)>) {
        if active.is_empty() || !ensure_initialized() {
            active.clear();
            return;
        }
        let frame: Vec<PointerTouchInfo> = active
            .iter()
            .map(|(&id, &(x, y))| make_contact(id, x, y, POINTER_FLAG_UP | POINTER_FLAG_CANCELED))
            .collect();
        unsafe {
            let _ = InjectTouchInput(frame.len() as u32, frame.as_ptr());
        }
        active.clear();
    }
}

#[cfg(all(windows, test))]
pub(super) fn probe_touch_injection_for_test() -> (bool, usize) {
    (
        touch_injection::ensure_initialized(),
        std::mem::size_of::<touch_injection::PointerTouchInfo>(),
    )
}

#[cfg(windows)]
fn inject_mouse_click_at(px_x: i32, px_y: i32, right_button: bool) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(1);
    let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(1);
    let abs_x = (((i64::from(px_x - vx)) * 65535) / i64::from(vw)).clamp(0, 65535) as i32;
    let abs_y = (((i64::from(px_y - vy)) * 65535) / i64::from(vh)).clamp(0, 65535) as i32;

    let base = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    let (down_flag, up_flag) = if right_button {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    } else {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    };
    let make = |flags: u32| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: abs_x,
                dy: abs_y,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };

    // Separar MOVE -> DOWN -> UP evita que apps modernas (Chrome, Electron, GPUI) descarten clics de 0 ms.
    let mv = [make(base)];
    let dn = [make(base | down_flag)];
    let up = [make(base | up_flag)];
    unsafe {
        let _ = SendInput(1, mv.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
    std::thread::sleep(Duration::from_millis(12));
    unsafe {
        let _ = SendInput(1, dn.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
    std::thread::sleep(Duration::from_millis(20));
    unsafe {
        let _ = SendInput(1, up.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(windows)]
fn inject_remote_input(
    event: &RemoteInputEvent,
    display: &DisplayTarget,
    tap_probe: &Arc<Mutex<TapProbeState>>,
    touch_session: &mut TouchSession,
) {
    crate::platform::prelogin_service::attach_thread_to_active_input_desktop();
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput,
        VK_CONTROL, VK_LWIN, VK_MENU, VK_SHIFT,
    };

    let map_point = |x_norm: u16, y_norm: u16| -> (i32, i32) {
        let log_w = if display.logical_width > 0 {
            display.logical_width
        } else {
            display.width
        };
        let log_h = if display.logical_height > 0 {
            display.logical_height
        } else {
            display.height
        };
        let px_x = display.left
            + ((i64::from(log_w.saturating_sub(1)) * i64::from(x_norm)) / 65535) as i32;
        let px_y = display.top
            + ((i64::from(log_h.saturating_sub(1)) * i64::from(y_norm)) / 65535) as i32;
        (px_x, px_y)
    };

    fn key_vk(vk: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn key_unicode(unit: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    match event {
        RemoteInputEvent::Text(text) => {
            let mut inputs = Vec::with_capacity(text.len() * 2);
            for unit in text.encode_utf16() {
                inputs.push(key_unicode(unit, false));
                inputs.push(key_unicode(unit, true));
            }
            if !inputs.is_empty() {
                unsafe {
                    let _ = SendInput(
                        inputs.len() as u32,
                        inputs.as_ptr(),
                        std::mem::size_of::<INPUT>() as i32,
                    );
                }
            }
        }
        RemoteInputEvent::VirtualKey { modifiers, vk } => {
            if *vk == 0 {
                return;
            }
            let mod_pairs = [
                (MOD_CTRL, VK_CONTROL),
                (MOD_ALT, VK_MENU),
                (MOD_SHIFT, VK_SHIFT),
                (MOD_WIN, VK_LWIN),
            ];
            let mut inputs = Vec::with_capacity(10);
            for (mask, mod_vk) in mod_pairs {
                if (modifiers & mask) != 0 {
                    inputs.push(key_vk(mod_vk, false));
                }
            }
            inputs.push(key_vk(*vk, false));
            inputs.push(key_vk(*vk, true));
            for (mask, mod_vk) in mod_pairs.into_iter().rev() {
                if (modifiers & mask) != 0 {
                    inputs.push(key_vk(mod_vk, true));
                }
            }
            unsafe {
                let _ = SendInput(
                    inputs.len() as u32,
                    inputs.as_ptr(),
                    std::mem::size_of::<INPUT>() as i32,
                );
            }
        }
        RemoteInputEvent::MouseClick {
            button,
            x_norm,
            y_norm,
        } => {
            let (px_x, px_y) = map_point(*x_norm, *y_norm);
            inject_mouse_click_at(px_x, px_y, *button == 2);
            if *button == 1 {
                if let Ok(mut probe) = tap_probe.lock() {
                    probe.seq = probe.seq.wrapping_add(1);
                    probe.x = px_x;
                    probe.y = px_y;
                }
            }
        }
        RemoteInputEvent::TouchFrame(contacts) => {
            let mapped: Vec<(RemoteTouchContact, i32, i32)> = contacts
                .iter()
                .map(|&c| {
                    let (px_x, px_y) = map_point(c.x_norm, c.y_norm);
                    (c, px_x, px_y)
                })
                .collect();
            let ok = touch_injection::inject_frame(&mut touch_session.active, &mapped);
            if let Some(&(_, px_x, px_y)) = mapped.iter().find(|(c, _, _)| c.action == 3) {
                if !ok && mapped.len() == 1 {
                    inject_mouse_click_at(px_x, px_y, false);
                }
                if let Ok(mut probe) = tap_probe.lock() {
                    probe.seq = probe.seq.wrapping_add(1);
                    probe.x = px_x;
                    probe.y = px_y;
                }
            }
        }
    }
}

#[cfg(not(windows))]
fn inject_remote_input(
    _event: &RemoteInputEvent,
    _display: &DisplayTarget,
    _tap_probe: &Arc<Mutex<TapProbeState>>,
    _touch_session: &mut TouchSession,
) {
}

fn serve_text_focus_watch(
    mut stream: TcpStream,
    stop_flag: &AtomicBool,
    tap_probe: Arc<Mutex<TapProbeState>>,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    #[cfg(windows)]
    let uia = UiaFocusDetector::new();

    let mut last_seq = tap_probe.lock().map(|g| g.seq).unwrap_or(0);
    let mut last_state = false;

    while !stop_flag.load(Ordering::Relaxed) {
        let next = tap_probe
            .lock()
            .ok()
            .filter(|g| g.seq != last_seq)
            .map(|g| (g.seq, g.x, g.y));

        let Some((seq, x, y)) = next else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        last_seq = seq;

        // Esperar asentamiento de foco en Windows tras el clic táctil izquierdo.
        std::thread::sleep(Duration::from_millis(70));
        if stop_flag.load(Ordering::Relaxed) {
            break;
        }

        #[cfg(windows)]
        let focused = uia
            .as_ref()
            .and_then(|d| d.is_strict_edit_at_point(x, y))
            .unwrap_or(false);
        #[cfg(not(windows))]
        let focused = {
            let _ = (x, y);
            false
        };

        if focused != last_state {
            last_state = focused;
            let byte = [u8::from(focused)];
            if stream.write_all(&byte).is_err() || stream.flush().is_err() {
                break;
            }
        }
    }
}

#[cfg(windows)]
struct UiaFocusDetector {
    automation: *mut std::ffi::c_void,
    co_init_owned: bool,
}

#[cfg(windows)]
impl UiaFocusDetector {
    fn new() -> Option<Self> {
        #[repr(C)]
        struct Guid {
            data1: u32,
            data2: u16,
            data3: u16,
            data4: [u8; 8],
        }
        const CLSID_CUI_AUTOMATION: Guid = Guid {
            data1: 0xff48dba4,
            data2: 0x60ef,
            data3: 0x4201,
            data4: [0xaa, 0x87, 0x54, 0x10, 0x3e, 0xef, 0x59, 0x4e],
        };
        const IID_IUI_AUTOMATION: Guid = Guid {
            data1: 0x30cbe57d,
            data2: 0xd9d0,
            data3: 0x452a,
            data4: [0xab, 0x13, 0x7a, 0xc5, 0xac, 0x48, 0x25, 0xee],
        };
        const COINIT_MULTITHREADED: u32 = 0x0;
        const CLSCTX_INPROC_SERVER: u32 = 0x1;

        #[link(name = "ole32")]
        unsafe extern "system" {
            fn CoInitializeEx(pv_reserved: *mut std::ffi::c_void, dw_co_init: u32) -> i32;
            fn CoCreateInstance(
                rclsid: *const Guid,
                p_unk_outer: *mut std::ffi::c_void,
                dw_cls_context: u32,
                riid: *const Guid,
                ppv: *mut *mut std::ffi::c_void,
            ) -> i32;
        }

        let hr_init = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) };
        let co_init_owned = hr_init >= 0;
        let mut automation: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_CUI_AUTOMATION,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_IUI_AUTOMATION,
                &mut automation,
            )
        };
        if hr < 0 || automation.is_null() {
            if co_init_owned {
                #[link(name = "ole32")]
                unsafe extern "system" {
                    fn CoUninitialize();
                }
                unsafe { CoUninitialize() };
            }
            return None;
        }
        Some(Self {
            automation,
            co_init_owned,
        })
    }

    fn is_strict_edit_at_point(&self, x: i32, y: i32) -> Option<bool> {
        use windows_sys::Win32::Foundation::POINT;

        type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
        type ElementFromPointFn = unsafe extern "system" fn(
            *mut std::ffi::c_void,
            POINT,
            *mut *mut std::ffi::c_void,
        ) -> i32;
        type GetI32Fn = unsafe extern "system" fn(*mut std::ffi::c_void, *mut i32) -> i32;

        // Slots verificados contra Windows SDK 10.0.26100.0 UIAutomationClient.h
        const UIA_RELEASE: usize = 2;
        const UIA_ELEMENT_FROM_POINT: usize = 7;
        const ELEM_GET_CONTROL_TYPE: usize = 21;
        const ELEM_GET_HAS_KEYBOARD_FOCUS: usize = 26;
        const ELEM_GET_IS_ENABLED: usize = 28;
        const ELEM_GET_IS_PASSWORD: usize = 35;

        const UIA_EDIT_CONTROL_TYPE_ID: i32 = 50004;

        unsafe {
            let auto_vtbl = *(self.automation as *const *const usize);
            let element_from_point: ElementFromPointFn =
                std::mem::transmute(*auto_vtbl.add(UIA_ELEMENT_FROM_POINT));
            let mut elem: *mut std::ffi::c_void = std::ptr::null_mut();
            if element_from_point(self.automation, POINT { x, y }, &mut elem) < 0 || elem.is_null()
            {
                return Some(false);
            }
            let elem_vtbl = *(elem as *const *const usize);
            let release: ReleaseFn = std::mem::transmute(*elem_vtbl.add(UIA_RELEASE));
            let get_type: GetI32Fn = std::mem::transmute(*elem_vtbl.add(ELEM_GET_CONTROL_TYPE));
            let get_has_focus: GetI32Fn =
                std::mem::transmute(*elem_vtbl.add(ELEM_GET_HAS_KEYBOARD_FOCUS));
            let get_enabled: GetI32Fn = std::mem::transmute(*elem_vtbl.add(ELEM_GET_IS_ENABLED));
            let get_password: GetI32Fn = std::mem::transmute(*elem_vtbl.add(ELEM_GET_IS_PASSWORD));

            let mut control_type: i32 = 0;
            let mut has_focus: i32 = 0;
            let mut is_enabled: i32 = 0;
            let mut is_password: i32 = 0;
            let ok_type = get_type(elem, &mut control_type) >= 0;
            let ok_focus = get_has_focus(elem, &mut has_focus) >= 0;
            let ok_enabled = get_enabled(elem, &mut is_enabled) >= 0;
            let _ = get_password(elem, &mut is_password);
            release(elem);

            let is_edit = (ok_type && control_type == UIA_EDIT_CONTROL_TYPE_ID) || is_password != 0;
            let enabled = !ok_enabled || is_enabled != 0;
            let has_kbd_focus = ok_focus && has_focus != 0;
            Some(is_edit && enabled && has_kbd_focus)
        }
    }
}

#[cfg(windows)]
impl Drop for UiaFocusDetector {
    fn drop(&mut self) {
        type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
        #[link(name = "ole32")]
        unsafe extern "system" {
            fn CoUninitialize();
        }
        unsafe {
            if !self.automation.is_null() {
                let vtbl = *(self.automation as *const *const usize);
                let release: ReleaseFn = std::mem::transmute(*vtbl.add(2));
                release(self.automation);
                self.automation = std::ptr::null_mut();
            }
            if self.co_init_owned {
                CoUninitialize();
            }
        }
    }
}

#[cfg(all(windows, test))]
pub(super) fn probe_text_input_focus_for_test() -> bool {
    UiaFocusDetector::new()
        .and_then(|d| d.is_strict_edit_at_point(0, 0))
        .unwrap_or(false)
}

pub fn stop_host_stream(adb_path: Option<&Path>) {
    super::webcam::stop_active_webcam_stream();
    let handle = server_slot().lock().ok().and_then(|mut slot| slot.take());
    let Some(handle) = handle else {
        return;
    };
    handle.stop_flag.store(true, Ordering::Relaxed);
    if let Ok(mut mon_opt) = handle.active_monitor.lock() {
        if let Some(mon) = mon_opt.take() {
            mon.terminate();
        }
    }
    if let (Some(adb), Some(serial)) = (adb_path, handle.usb_serial.as_deref()) {
        remove_reverse_port(adb, serial, handle.port);
    }
}
