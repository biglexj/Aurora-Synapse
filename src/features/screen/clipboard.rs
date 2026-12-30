//! Portapapeles universal bidireccional automático (PC ↔ Teléfono) sobre subcanal `SYNC` (TCP `49297`).
//!
//! Detecta copias locales en Windows mediante `GetClipboardSequenceNumber` (texto `CF_UNICODETEXT`
//! e imágenes `PNG` / `CF_DIB`) y aplica cambios remotos de Android evitando bucles de eco
//! mediante hash SHA-256 normalizado y supresión de secuencia.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;

pub const CLIPBOARD_HELLO_MAGIC: &[u8; 4] = b"SYNC";
pub const CLIPBOARD_PROTOCOL_VERSION: u16 = 1;

pub const KIND_HEARTBEAT: u8 = 0;
pub const KIND_TEXT: u8 = 1;
pub const KIND_IMAGE: u8 = 2;
pub const KIND_COMMAND: u8 = 3;

pub const MAX_TEXT_BYTES: usize = 1 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_COMMAND_BYTES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardPacket {
    pub kind: u8,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardSyncState {
    pub enabled: bool,
    pub connected_clients: usize,
    pub last_activity: Option<String>,
    pub last_error: Option<String>,
}

impl Default for ClipboardSyncState {
    fn default() -> Self {
        Self {
            enabled: true,
            connected_clients: 0,
            last_activity: None,
            last_error: None,
        }
    }
}

/// Protege contra bucles de eco PC ↔ Teléfono combinando digest SHA-256 y secuencia de Windows.
#[derive(Debug, Default)]
pub struct EchoGuard {
    suppressed_seq: Option<u32>,
    last_remote_digest: Option<[u8; 32]>,
    last_local_digest: Option<[u8; 32]>,
}

impl EchoGuard {
    pub fn should_apply_remote(&self, digest: [u8; 32]) -> bool {
        self.last_remote_digest != Some(digest) && self.last_local_digest != Some(digest)
    }

    pub fn record_remote_applied(&mut self, digest: [u8; 32], written_seq: Option<u32>) {
        self.last_remote_digest = Some(digest);
        self.last_local_digest = Some(digest);
        self.suppressed_seq = written_seq;
    }

    pub fn is_sequence_suppressed(&self, seq: u32) -> bool {
        self.suppressed_seq == Some(seq)
    }

    pub fn should_send_local(&mut self, digest: [u8; 32]) -> bool {
        if self.last_remote_digest == Some(digest) || self.last_local_digest == Some(digest) {
            return false;
        }
        self.last_local_digest = Some(digest);
        true
    }
}

static CLIPBOARD_ENABLED: AtomicBool = AtomicBool::new(true);
static WATCHER_STARTED: AtomicBool = AtomicBool::new(false);
static CLIPBOARD_STATE: OnceLock<Mutex<ClipboardSyncState>> = OnceLock::new();
static CLIPBOARD_CLIENTS: OnceLock<Mutex<Vec<(u64, mpsc::Sender<ClipboardPacket>)>>> =
    OnceLock::new();
static CLIPBOARD_ECHO: OnceLock<Mutex<EchoGuard>> = OnceLock::new();
static NEXT_CLIENT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn state_slot() -> &'static Mutex<ClipboardSyncState> {
    CLIPBOARD_STATE.get_or_init(|| Mutex::new(ClipboardSyncState::default()))
}

fn clients_slot() -> &'static Mutex<Vec<(u64, mpsc::Sender<ClipboardPacket>)>> {
    CLIPBOARD_CLIENTS.get_or_init(|| Mutex::new(Vec::new()))
}

fn echo_slot() -> &'static Mutex<EchoGuard> {
    CLIPBOARD_ECHO.get_or_init(|| Mutex::new(EchoGuard::default()))
}

pub fn set_enabled(enabled: bool) {
    CLIPBOARD_ENABLED.store(enabled, Ordering::SeqCst);
    if let Ok(mut st) = state_slot().lock() {
        st.enabled = enabled;
        if !enabled {
            st.last_activity = Some("Sincronización pausada".into());
        }
    }
}

pub fn is_enabled() -> bool {
    CLIPBOARD_ENABLED.load(Ordering::Relaxed)
}

pub fn clipboard_sync_state() -> ClipboardSyncState {
    state_slot()
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

pub fn parse_clipboard_hello(payload: &[u8; 4]) -> bool {
    let version = u16::from_be_bytes([payload[0], payload[1]]);
    version == CLIPBOARD_PROTOCOL_VERSION
}

pub fn max_payload_for_kind(kind: u8) -> Result<usize, String> {
    match kind {
        KIND_HEARTBEAT => Ok(0),
        KIND_TEXT => Ok(MAX_TEXT_BYTES),
        KIND_IMAGE => Ok(MAX_IMAGE_BYTES),
        KIND_COMMAND => Ok(MAX_COMMAND_BYTES),
        other => Err(format!("Tipo de paquete SYNC desconocido: {other}")),
    }
}

pub fn encode_packet(kind: u8, payload: &[u8]) -> Result<Vec<u8>, String> {
    let limit = max_payload_for_kind(kind)?;
    if payload.len() > limit {
        return Err(format!(
            "La carga del portapapeles supera el límite permitido ({limit} bytes)."
        ));
    }
    let mut out = Vec::with_capacity(5 + payload.len());
    out.push(kind);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

pub fn read_packet<R: Read>(reader: &mut R) -> Result<Option<ClipboardPacket>, String> {
    let mut head = [0u8; 5];
    match reader.read(&mut head[..1]) {
        Ok(0) => return Ok(None),
        Ok(_) => {}
        Err(err)
            if err.kind() == std::io::ErrorKind::UnexpectedEof
                || err.kind() == std::io::ErrorKind::ConnectionReset
                || err.kind() == std::io::ErrorKind::ConnectionAborted =>
        {
            return Ok(None);
        }
        Err(err) => return Err(format!("Error leyendo cabecera SYNC: {err}")),
    }
    if let Err(err) = reader.read_exact(&mut head[1..5]) {
        if err.kind() == std::io::ErrorKind::UnexpectedEof {
            return Ok(None);
        }
        return Err(format!("Error leyendo longitud SYNC: {err}"));
    }
    let kind = head[0];
    let len = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
    let limit = max_payload_for_kind(kind)?;
    if len > limit {
        return Err(format!(
            "Paquete SYNC excede el tamaño máximo ({len} > {limit} bytes)."
        ));
    }
    let mut payload = vec![0u8; len];
    if len > 0 {
        reader
            .read_exact(&mut payload)
            .map_err(|e| format!("Error leyendo datos SYNC: {e}"))?;
    }
    Ok(Some(ClipboardPacket { kind, payload }))
}

/// Calcula SHA-256 normalizando `\r\n` -> `\n` en texto para coincidir exactamente con Android.
pub fn compute_digest(kind: u8, payload: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update([kind]);
    if kind == KIND_TEXT {
        if let Ok(s) = std::str::from_utf8(payload) {
            if s.contains("\r\n") {
                hasher.update(s.replace("\r\n", "\n").as_bytes());
            } else {
                hasher.update(payload);
            }
        } else {
            hasher.update(payload);
        }
    } else {
        hasher.update(payload);
    }
    hasher.finalize().into()
}

/// Convierte un bloque `CF_DIB` (`BITMAPINFOHEADER` 24/32-bit `BI_RGB` / `BI_BITFIELDS`) a RGBA top-down.
pub fn dib_to_rgba(dib: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    if dib.len() < 40 {
        return Err("Cabecera DIB incompleta.".into());
    }
    let header_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]) as usize;
    if header_size < 40 || dib.len() < header_size {
        return Err("Tamaño de cabecera DIB inválido.".into());
    }
    let width_i = i32::from_le_bytes([dib[4], dib[5], dib[6], dib[7]]);
    let height_i = i32::from_le_bytes([dib[8], dib[9], dib[10], dib[11]]);
    let bit_count = u16::from_le_bytes([dib[14], dib[15]]);
    let compression = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
    let clr_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]) as usize;

    if width_i <= 0 || height_i == 0 || width_i > 8192 || height_i.unsigned_abs() > 8192 {
        return Err("Dimensiones DIB fuera de rango.".into());
    }
    if bit_count != 24 && bit_count != 32 {
        return Err(format!("Profundidad DIB no soportada: {bit_count} bpp."));
    }
    // 0 = BI_RGB, 3 = BI_BITFIELDS
    if compression != 0 && compression != 3 {
        return Err(format!("Compresión DIB no soportada: {compression}."));
    }

    let width = width_i as u32;
    let height = height_i.unsigned_abs();
    let top_down = height_i < 0;

    let extra_masks = if header_size == 40 && compression == 3 {
        12usize
    } else {
        0usize
    };
    let palette_bytes = if bit_count <= 8 {
        clr_used * 4
    } else {
        0
    };
    let pixel_offset = header_size + extra_masks + palette_bytes;
    let bytes_per_pixel = usize::from(bit_count / 8);
    let row_stride = ((width as usize * bytes_per_pixel) + 3) & !3;
    let required = pixel_offset
        .checked_add(row_stride.saturating_mul(height as usize))
        .ok_or_else(|| "Desbordamiento de tamaño DIB.".to_string())?;
    if dib.len() < required {
        return Err("Datos de píxeles DIB truncados.".into());
    }

    let pixels = &dib[pixel_offset..];
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    for y in 0..(height as usize) {
        let src_y = if top_down {
            y
        } else {
            (height as usize - 1) - y
        };
        let src_row = &pixels[src_y * row_stride..(src_y + 1) * row_stride];
        let dst_row = &mut rgba[y * (width as usize) * 4..(y + 1) * (width as usize) * 4];
        for x in 0..(width as usize) {
            let si = x * bytes_per_pixel;
            let di = x * 4;
            dst_row[di] = src_row[si + 2]; // R
            dst_row[di + 1] = src_row[si + 1]; // G
            dst_row[di + 2] = src_row[si]; // B
            dst_row[di + 3] = if bytes_per_pixel == 4 {
                let a = src_row[si + 3];
                if a == 0 { 255 } else { a }
            } else {
                255
            };
        }
    }
    Ok((width, height, rgba))
}

/// Construye un bloque `CF_DIB` bottom-up BGRA 32-bit estándar compatible con todas las apps Windows.
pub fn rgba_to_dib(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Dimensiones RGBA inválidas.".to_string())?;
    if width == 0 || height == 0 || rgba.len() < expected {
        return Err("Búfer RGBA incompleto para construir DIB.".into());
    }

    let image_size = expected as u32;
    let mut dib = Vec::with_capacity(40 + expected);
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(width as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&(height as i32).to_le_bytes()); // biHeight (>0 bottom-up)
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    dib.extend_from_slice(&image_size.to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    dib.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    let row_bytes = (width as usize) * 4;
    for y in (0..(height as usize)).rev() {
        let src = &rgba[y * row_bytes..(y + 1) * row_bytes];
        for px in src.chunks_exact(4) {
            dib.push(px[2]); // B
            dib.push(px[1]); // G
            dib.push(px[0]); // R
            dib.push(px[3]); // A
        }
    }
    Ok(dib)
}

fn encode_rgba_for_wire(width: u32, height: u32, rgba: Vec<u8>) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(width, height, rgba)?;
    let dyn_img = image::DynamicImage::ImageRgba8(img);

    let mut png_buf = std::io::Cursor::new(Vec::new());
    if dyn_img.write_to(&mut png_buf, image::ImageFormat::Png).is_ok() {
        let bytes = png_buf.into_inner();
        if bytes.len() <= MAX_IMAGE_BYTES {
            return Some(bytes);
        }
    }

    let mut jpg_buf = std::io::Cursor::new(Vec::new());
    if dyn_img
        .to_rgb8()
        .write_to(&mut jpg_buf, image::ImageFormat::Jpeg)
        .is_ok()
    {
        let bytes = jpg_buf.into_inner();
        if bytes.len() <= MAX_IMAGE_BYTES {
            return Some(bytes);
        }
    }
    None
}

#[cfg(windows)]
mod win_clipboard {
    use super::{
        ClipboardPacket, KIND_IMAGE, KIND_TEXT, MAX_IMAGE_BYTES, MAX_TEXT_BYTES, dib_to_rgba,
        encode_rgba_for_wire, rgba_to_dib,
    };
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::OnceLock;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
        IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
    };

    const CF_DIB: u32 = 8;
    const CF_UNICODETEXT: u32 = 13;

    fn png_clipboard_format() -> u32 {
        static FMT: OnceLock<u32> = OnceLock::new();
        *FMT.get_or_init(|| {
            let wide: Vec<u16> = OsStr::new("PNG")
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            unsafe { RegisterClipboardFormatW(wide.as_ptr()) }
        })
    }

    pub fn sequence_number() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    fn open_with_retry() -> bool {
        for _ in 0..5 {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        false
    }

    unsafe fn read_global_bytes(handle: HANDLE, max_len: usize) -> Option<Vec<u8>> {
        if handle.is_null() {
            return None;
        }
        let size = unsafe { GlobalSize(handle as HGLOBAL) };
        if size == 0 || size > max_len {
            return None;
        }
        let ptr = unsafe { GlobalLock(handle as HGLOBAL) };
        if ptr.is_null() {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), size) };
        let out = slice.to_vec();
        unsafe {
            GlobalUnlock(handle as HGLOBAL);
        }
        Some(out)
    }

    unsafe fn alloc_global_copy(bytes: &[u8]) -> Option<HGLOBAL> {
        let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
        if hmem.is_null() {
            return None;
        }
        let ptr = unsafe { GlobalLock(hmem) };
        if ptr.is_null() {
            unsafe {
                GlobalFree(hmem);
            }
            return None;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
            GlobalUnlock(hmem);
        }
        Some(hmem)
    }

    pub fn read_local_clipboard() -> Option<ClipboardPacket> {
        if !open_with_retry() {
            return None;
        }
        let png_fmt = png_clipboard_format();
        let result = unsafe {
            if png_fmt != 0 && IsClipboardFormatAvailable(png_fmt) != 0 {
                let handle = GetClipboardData(png_fmt);
                read_global_bytes(handle, MAX_IMAGE_BYTES).map(|bytes| ClipboardPacket {
                    kind: KIND_IMAGE,
                    payload: bytes,
                })
            } else if IsClipboardFormatAvailable(CF_DIB) != 0 {
                let handle = GetClipboardData(CF_DIB);
                // Permitir DIB crudo hasta 32 MiB en RAM que luego se comprime a PNG <= 8 MiB.
                read_global_bytes(handle, 32 * 1024 * 1024).and_then(|dib| {
                    let (w, h, rgba) = dib_to_rgba(&dib).ok()?;
                    let encoded = encode_rgba_for_wire(w, h, rgba)?;
                    Some(ClipboardPacket {
                        kind: KIND_IMAGE,
                        payload: encoded,
                    })
                })
            } else if IsClipboardFormatAvailable(CF_UNICODETEXT) != 0 {
                let handle = GetClipboardData(CF_UNICODETEXT);
                read_global_bytes(handle, MAX_TEXT_BYTES * 2 + 2).and_then(|raw| {
                    let units: Vec<u16> = raw
                        .chunks_exact(2)
                        .map(|c| u16::from_le_bytes([c[0], c[1]]))
                        .take_while(|&u| u != 0)
                        .collect();
                    let text = String::from_utf16(&units).ok()?;
                    if text.is_empty() || text.len() > MAX_TEXT_BYTES {
                        return None;
                    }
                    Some(ClipboardPacket {
                        kind: KIND_TEXT,
                        payload: text.into_bytes(),
                    })
                })
            } else {
                None
            }
        };
        unsafe {
            CloseClipboard();
        }
        result
    }

    pub fn write_text(text: &str) -> Result<u32, String> {
        let mut wide_bytes = Vec::with_capacity((text.len() + 1) * 2);
        for unit in text.encode_utf16().chain(std::iter::once(0u16)) {
            wide_bytes.extend_from_slice(&unit.to_le_bytes());
        }
        if !open_with_retry() {
            return Err("No se pudo abrir el portapapeles de Windows.".into());
        }
        let outcome: Result<(), String> = unsafe {
            let _ = EmptyClipboard();
            match alloc_global_copy(&wide_bytes) {
                Some(hmem) => {
                    if SetClipboardData(CF_UNICODETEXT, hmem as HANDLE).is_null() {
                        GlobalFree(hmem);
                        Err("Windows rechazó los datos de texto del portapapeles.".into())
                    } else {
                        Ok(())
                    }
                }
                None => Err("No se pudo reservar memoria para el portapapeles.".into()),
            }
        };
        unsafe {
            CloseClipboard();
        }
        outcome?;
        Ok(sequence_number())
    }

    pub fn write_image(bytes: &[u8]) -> Result<u32, String> {
        let decoded = image::load_from_memory(bytes)
            .map_err(|e| format!("No se pudo decodificar la imagen del portapapeles: {e}"))?;
        let rgba = decoded.to_rgba8();
        let (w, h) = rgba.dimensions();
        let dib = rgba_to_dib(w, h, rgba.as_raw())?;

        // Conservar PNG exacto si ya es PNG para que el formato registrado coincida byte a byte.
        let is_png = bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n";
        let png_bytes = if is_png {
            bytes.to_vec()
        } else {
            let mut cur = std::io::Cursor::new(Vec::new());
            decoded
                .write_to(&mut cur, image::ImageFormat::Png)
                .map_err(|e| format!("No se pudo preparar PNG para el portapapeles: {e}"))?;
            cur.into_inner()
        };

        if !open_with_retry() {
            return Err("No se pudo abrir el portapapeles de Windows.".into());
        }
        let png_fmt = png_clipboard_format();
        let outcome: Result<(), String> = unsafe {
            let _ = EmptyClipboard();
            let dib_ok = match alloc_global_copy(&dib) {
                Some(h_dib) => {
                    if SetClipboardData(CF_DIB, h_dib as HANDLE).is_null() {
                        GlobalFree(h_dib);
                        false
                    } else {
                        true
                    }
                }
                None => false,
            };
            if png_fmt != 0 {
                if let Some(h_png) = alloc_global_copy(&png_bytes) {
                    if SetClipboardData(png_fmt, h_png as HANDLE).is_null() {
                        GlobalFree(h_png);
                    }
                }
            }
            if dib_ok {
                Ok(())
            } else {
                Err("Windows rechazó la imagen en el portapapeles.".into())
            }
        };
        unsafe {
            CloseClipboard();
        }
        outcome?;
        Ok(sequence_number())
    }
}

#[cfg(not(windows))]
mod win_clipboard {
    use super::ClipboardPacket;

    pub fn sequence_number() -> u32 {
        0
    }
    pub fn read_local_clipboard() -> Option<ClipboardPacket> {
        None
    }
    pub fn write_text(_text: &str) -> Result<u32, String> {
        Err("Portapapeles nativo solo soportado en Windows.".into())
    }
    pub fn write_image(_bytes: &[u8]) -> Result<u32, String> {
        Err("Portapapeles nativo solo soportado en Windows.".into())
    }
}

fn broadcast_to_clients(packet: &ClipboardPacket) -> usize {
    if let Ok(mut clients) = clients_slot().lock() {
        clients.retain(|(_, tx)| tx.send(packet.clone()).is_ok());
        let count = clients.len();
        if let Ok(mut st) = state_slot().lock() {
            st.connected_clients = count;
        }
        count
    } else {
        0
    }
}

/// Envía una orden remota ligera al teléfono conectado sobre el canal vivo `SYNC`
/// (p. ej. `"webcam:start"`, `"webcam:stop"`, `"mic:start"`, `"speaker:toggle"`).
pub fn send_remote_command(cmd: &str) -> bool {
    let bytes = cmd.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_COMMAND_BYTES {
        return false;
    }
    let packet = ClipboardPacket {
        kind: KIND_COMMAND,
        payload: bytes.to_vec(),
    };
    broadcast_to_clients(&packet) > 0
}

fn has_connected_clients() -> bool {
    clients_slot()
        .lock()
        .map(|c| !c.is_empty())
        .unwrap_or(false)
}

/// Inicia el observador en segundo plano del portapapeles de Windows (una sola instancia).
/// Usa 0 % CPU en reposo mediante `GetClipboardSequenceNumber`.
pub fn ensure_watcher_started(stop_flag: Arc<AtomicBool>) {
    if WATCHER_STARTED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    std::thread::spawn(move || {
        let mut last_seq = win_clipboard::sequence_number();
        while !stop_flag.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(260));
            let seq = win_clipboard::sequence_number();
            if seq == last_seq {
                continue;
            }
            last_seq = seq;

            if !is_enabled() || !has_connected_clients() {
                continue;
            }
            let suppressed = echo_slot()
                .lock()
                .map(|g| g.is_sequence_suppressed(seq))
                .unwrap_or(false);
            if suppressed {
                continue;
            }

            let Some(packet) = win_clipboard::read_local_clipboard() else {
                continue;
            };
            let digest = compute_digest(packet.kind, &packet.payload);
            let should_send = echo_slot()
                .lock()
                .map(|mut g| g.should_send_local(digest))
                .unwrap_or(false);
            if !should_send {
                continue;
            }

            let activity = match packet.kind {
                KIND_IMAGE => format!("Imagen enviada al móvil ({} KB)", packet.payload.len() / 1024),
                KIND_TEXT => {
                    let text = String::from_utf8_lossy(&packet.payload);
                    let preview: String = text.trim().replace('\n', " ").chars().take(36).collect();
                    format!("Texto enviado al móvil: «{preview}»")
                }
                _ => String::new(),
            };
            if !activity.is_empty() {
                if let Ok(mut st) = state_slot().lock() {
                    st.last_activity = Some(activity);
                    st.last_error = None;
                }
            }
            broadcast_to_clients(&packet);
        }
        WATCHER_STARTED.store(false, Ordering::SeqCst);
    });
}

/// Atiende una conexión entrante `SYNC` desde el teléfono en TCP `49297`.
pub fn handle_clipboard_stream(mut stream: TcpStream, stop_flag: &AtomicBool) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_read_timeout(Some(Duration::from_secs(35)));

    if stream.write_all(&[1u8]).is_err() || stream.flush().is_err() {
        return;
    }

    let client_id = NEXT_CLIENT_ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel::<ClipboardPacket>();
    if let Ok(mut clients) = clients_slot().lock() {
        clients.push((client_id, tx));
        if let Ok(mut st) = state_slot().lock() {
            st.connected_clients = clients.len();
            st.enabled = is_enabled();
            st.last_error = None;
        }
    }

    let writer_stop = Arc::new(AtomicBool::new(false));
    let writer_stop_clone = Arc::clone(&writer_stop);
    let writer_handle = stream.try_clone().ok().map(|mut write_stream| {
        std::thread::spawn(move || {
            let _ = write_stream.set_write_timeout(Some(Duration::from_secs(10)));
            while !writer_stop_clone.load(Ordering::Relaxed) {
                match rx.recv_timeout(Duration::from_secs(15)) {
                    Ok(pkt) => {
                        let Ok(raw) = encode_packet(pkt.kind, &pkt.payload) else {
                            continue;
                        };
                        if write_stream.write_all(&raw).is_err() || write_stream.flush().is_err() {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Ok(hb) = encode_packet(KIND_HEARTBEAT, &[]) {
                            if write_stream.write_all(&hb).is_err() || write_stream.flush().is_err()
                            {
                                break;
                            }
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
    });

    while !stop_flag.load(Ordering::Relaxed) {
        match read_packet(&mut stream) {
            Ok(Some(packet)) => {
                if packet.kind == KIND_HEARTBEAT || !is_enabled() {
                    continue;
                }
                let digest = compute_digest(packet.kind, &packet.payload);
                let should_apply = echo_slot()
                    .lock()
                    .map(|g| g.should_apply_remote(digest))
                    .unwrap_or(false);
                if !should_apply {
                    continue;
                }

                let applied = match packet.kind {
                    KIND_TEXT => match std::str::from_utf8(&packet.payload) {
                        Ok(text) if !text.is_empty() => win_clipboard::write_text(text).map(|seq| {
                            let preview: String =
                                text.trim().replace('\n', " ").chars().take(36).collect();
                            (seq, format!("Texto recibido del móvil: «{preview}»"))
                        }),
                        _ => continue,
                    },
                    KIND_IMAGE => win_clipboard::write_image(&packet.payload).map(|seq| {
                        (
                            seq,
                            format!(
                                "Imagen recibida del móvil ({} KB)",
                                packet.payload.len() / 1024
                            ),
                        )
                    }),
                    _ => continue,
                };

                match applied {
                    Ok((seq, activity)) => {
                        if let Ok(mut g) = echo_slot().lock() {
                            g.record_remote_applied(digest, Some(seq));
                        }
                        if let Ok(mut st) = state_slot().lock() {
                            st.last_activity = Some(activity);
                            st.last_error = None;
                        }
                    }
                    Err(err) => {
                        if let Ok(mut st) = state_slot().lock() {
                            st.last_error = Some(err);
                        }
                    }
                }
            }
            Ok(None) => break,
            Err(_) => break,
        }
    }

    writer_stop.store(true, Ordering::Relaxed);
    if let Ok(mut clients) = clients_slot().lock() {
        clients.retain(|(id, _)| *id != client_id);
        if let Ok(mut st) = state_slot().lock() {
            st.connected_clients = clients.len();
        }
    }
    let _ = stream.shutdown(std::net::Shutdown::Both);
    if let Some(handle) = writer_handle {
        let _ = handle.join();
    }
}
