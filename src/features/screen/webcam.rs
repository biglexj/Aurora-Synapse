//! Receptor de cámara web del teléfono (`SYNV` sobre TCP `49297`) e integración con
//! cámara virtual de Windows (DirectShow Unity Video Capture / sonda Windows 11 Media Foundation)
//! más vista previa en vivo en Synapse PC.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const WEBCAM_HELLO_MAGIC: &[u8; 4] = b"SYNV";
pub const CODEC_MJPEG: u8 = 1;
pub const CODEC_H264: u8 = 2;

pub const FLAG_MIRROR: u16 = 0x01;
pub const FLAG_KEYFRAME: u16 = 0x02;
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebcamHello {
    pub codec: u8,
    pub facing_front: bool,
    pub width: u16,
    pub height: u16,
    pub fps: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebcamFrameHeader {
    pub payload_len: u32,
    pub rotation_deg: u16,
    pub flags: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VirtualCameraBackend {
    /// Driver DirectShow ligero (Unity Video Capture / Synapse Camera) accesible por memoria compartida.
    UnityCapture,
    /// Windows 11 dispone de `MFCreateVirtualCamera` (`mfsensorgroup.dll`), falta registrar fuente COM o instalar driver ligero.
    MediaFoundationReady,
    /// Sin driver de cámara virtual instalado (la vista previa integrada de Synapse funciona igual).
    #[default]
    None,
}

impl VirtualCameraBackend {
    pub fn is_driver_installed(self) -> bool {
        matches!(self, VirtualCameraBackend::UnityCapture)
    }

    pub fn label(self) -> &'static str {
        match self {
            VirtualCameraBackend::UnityCapture => "Cámara virtual lista (DirectShow)",
            VirtualCameraBackend::MediaFoundationReady => {
                "Windows 11 listo · Instala driver virtual para Zoom/OBS"
            }
            VirtualCameraBackend::None => "Solo vista previa · Sin driver virtual",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WebcamStreamState {
    pub active: bool,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub facing_front: bool,
    pub frames_received: u64,
    pub virtual_camera_backend: VirtualCameraBackend,
    pub virtual_camera_streaming: bool,
    pub last_error: Option<String>,
}

/// Fotograma BGRA listo para convertir a `gpui_kit::RenderImage` en el hilo de interfaz.
#[derive(Clone)]
pub struct WebcamPreviewFrame {
    pub generation: u64,
    pub width: u32,
    pub height: u32,
    pub bgra: Arc<Vec<u8>>,
}

static WEBCAM_STATE: OnceLock<Mutex<WebcamStreamState>> = OnceLock::new();
static WEBCAM_PREVIEW: OnceLock<Mutex<Option<WebcamPreviewFrame>>> = OnceLock::new();
static WEBCAM_STOP_REQUESTED: AtomicBool = AtomicBool::new(false);
static WEBCAM_SESSION_SEQ: AtomicU64 = AtomicU64::new(0);
static PREVIEW_GEN: AtomicU64 = AtomicU64::new(0);
static BACKEND_CACHE: OnceLock<Mutex<(Instant, VirtualCameraBackend)>> = OnceLock::new();

fn cached_virtual_camera_backend(force_refresh: bool) -> VirtualCameraBackend {
    let slot = BACKEND_CACHE.get_or_init(|| {
        Mutex::new((Instant::now(), detect_virtual_camera_backend()))
    });
    if let Ok(mut guard) = slot.lock() {
        if force_refresh || guard.0.elapsed() >= Duration::from_secs(10) {
            let fresh = detect_virtual_camera_backend();
            *guard = (Instant::now(), fresh);
        }
        guard.1
    } else {
        detect_virtual_camera_backend()
    }
}

fn state_slot() -> &'static Mutex<WebcamStreamState> {
    WEBCAM_STATE.get_or_init(|| {
        Mutex::new(WebcamStreamState {
            virtual_camera_backend: cached_virtual_camera_backend(true),
            ..WebcamStreamState::default()
        })
    })
}

fn preview_slot() -> &'static Mutex<Option<WebcamPreviewFrame>> {
    WEBCAM_PREVIEW.get_or_init(|| Mutex::new(None))
}

pub fn webcam_stream_state() -> WebcamStreamState {
    let backend = cached_virtual_camera_backend(false);
    if let Ok(mut st) = state_slot().lock() {
        st.virtual_camera_backend = backend;
        st.clone()
    } else {
        WebcamStreamState {
            virtual_camera_backend: backend,
            ..WebcamStreamState::default()
        }
    }
}

pub fn is_webcam_active() -> bool {
    state_slot()
        .lock()
        .map(|st| st.active)
        .unwrap_or(false)
}

pub fn latest_preview_frame(after_generation: u64) -> Option<WebcamPreviewFrame> {
    let guard = preview_slot().lock().ok()?;
    let frame = guard.as_ref()?;
    if frame.generation > after_generation {
        Some(frame.clone())
    } else {
        None
    }
}

pub fn stop_active_webcam_stream() {
    WEBCAM_STOP_REQUESTED.store(true, Ordering::SeqCst);
    WEBCAM_SESSION_SEQ.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut p) = preview_slot().lock() {
        *p = None;
    }
}

pub fn parse_webcam_hello(payload: &[u8; 8]) -> Option<WebcamHello> {
    let codec = payload[0];
    let facing = payload[1];
    let width = u16::from_be_bytes([payload[2], payload[3]]);
    let height = u16::from_be_bytes([payload[4], payload[5]]);
    let fps = u16::from_be_bytes([payload[6], payload[7]]);
    if (codec != CODEC_MJPEG && codec != CODEC_H264)
        || facing > 1
        || !(160..=4096).contains(&width)
        || !(120..=3072).contains(&height)
        || !(5..=60).contains(&fps)
    {
        return None;
    }
    Some(WebcamHello {
        codec,
        facing_front: facing == 1,
        width,
        height,
        fps,
    })
}

pub fn parse_frame_header(raw: &[u8; 8]) -> Result<WebcamFrameHeader, String> {
    let payload_len = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]);
    let rotation_deg = u16::from_be_bytes([raw[4], raw[5]]);
    let flags = u16::from_be_bytes([raw[6], raw[7]]);
    if (payload_len as usize) > MAX_FRAME_BYTES {
        return Err(format!(
            "Fotograma de cámara excede el máximo permitido ({payload_len} bytes)."
        ));
    }
    Ok(WebcamFrameHeader {
        payload_len,
        rotation_deg: rotation_deg % 360,
        flags,
    })
}

/// Orienta un fotograma RGBA según la rotación del sensor Camera2 y espejo opcional de cámara frontal.
pub fn orient_frame(
    img: image::RgbaImage,
    rotation_deg: u16,
    mirror: bool,
) -> image::RgbaImage {
    let rotated = match rotation_deg % 360 {
        90 => image::imageops::rotate90(&img),
        180 => image::imageops::rotate180(&img),
        270 => image::imageops::rotate270(&img),
        _ => img,
    };
    if mirror {
        image::imageops::flip_horizontal(&rotated)
    } else {
        rotated
    }
}

/// Convierte un `RgbaImage` a búfer BGRA compacto escalado para vista previa fluida en GPUI.
pub fn build_preview_bgra(img: &image::RgbaImage, max_width: u32) -> (u32, u32, Vec<u8>) {
    let (w, h) = img.dimensions();
    let scaled = if w > max_width && max_width >= 64 {
        let new_h = ((u64::from(h) * u64::from(max_width)) / u64::from(w)).max(2) as u32;
        image::imageops::resize(img, max_width, new_h, image::imageops::FilterType::Nearest)
    } else {
        img.clone()
    };
    let (sw, sh) = scaled.dimensions();
    let mut bgra = scaled.into_raw();
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255;
    }
    (sw, sh, bgra)
}

#[cfg(windows)]
mod win_vcam {
    use super::VirtualCameraBackend;
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;

    // CLSID de Unity Video Capture (DirectShow 64-bit, licencia MIT).
    const UNITY_CAPTURE_CLSID: &str = r"HKCR\CLSID\{5C2CD55C-92AD-4999-8666-912BD3E70010}";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // Layout exacto de SharedImageMemory en UnityCapture (schellingb/UnityCapture, MIT), hasta 4K UHD.
    const MAX_SHARED_IMAGE_BYTES: usize = 3840 * 2160 * 4;
    const SHARED_HEADER_BYTES: usize = 32;
    const TOTAL_MAP_BYTES: usize = SHARED_HEADER_BYTES + MAX_SHARED_IMAGE_BYTES;

    #[repr(C)]
    struct UnitySharedHeader {
        max_size: u32,
        width: i32,
        height: i32,
        stride: i32,
        format: i32,      // 0 = RGBA32
        resize_mode: i32, // 1 = Linear
        mirror_mode: i32, // 0 = Disabled
        timeout: i32,     // ms antes de mostrar sin señal
    }

    const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
    const PAGE_READWRITE: u32 = 0x04;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *mut c_void;
        fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
        fn CreateFileMappingW(
            h_file: isize,
            lp_attrs: *const c_void,
            fl_protect: u32,
            dw_max_size_high: u32,
            dw_max_size_low: u32,
            lp_name: *const u16,
        ) -> *mut c_void;
        fn MapViewOfFile(
            h_file_mapping_object: *mut c_void,
            dw_desired_access: u32,
            dw_file_offset_high: u32,
            dw_file_offset_low: u32,
            dw_number_of_bytes_to_map: usize,
        ) -> *mut c_void;
        fn UnmapViewOfFile(lp_base_address: *const c_void) -> i32;
        fn CreateMutexW(
            lp_attrs: *const c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        fn ReleaseMutex(h_mutex: *mut c_void) -> i32;
        fn CreateEventW(
            lp_attrs: *const c_void,
            b_manual_reset: i32,
            b_initial_state: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        fn SetEvent(h_event: *mut c_void) -> i32;
        fn WaitForSingleObject(h_handle: *mut c_void, dw_milliseconds: u32) -> u32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn has_mf_virtual_camera_api() -> bool {
        let dll = wide("mfsensorgroup.dll");
        unsafe {
            let h = LoadLibraryW(dll.as_ptr());
            if h.is_null() {
                return false;
            }
            let sym = GetProcAddress(h, b"MFCreateVirtualCamera\0".as_ptr());
            let ok = !sym.is_null();
            let _ = FreeLibrary(h);
            ok
        }
    }

    fn has_unity_capture_driver() -> bool {
        std::process::Command::new("reg")
            .args(["query", UNITY_CAPTURE_CLSID])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn detect_backend() -> VirtualCameraBackend {
        if has_unity_capture_driver() {
            VirtualCameraBackend::UnityCapture
        } else if has_mf_virtual_camera_api() {
            VirtualCameraBackend::MediaFoundationReady
        } else {
            VirtualCameraBackend::None
        }
    }

    /// Escritor de fotogramas RGBA32 hacia el filtro DirectShow `UnityCapture_Video0`.
    pub struct UnityCaptureSink {
        mapping: *mut c_void,
        view: *mut u8,
        mutex: *mut c_void,
        event: *mut c_void,
    }

    unsafe impl Send for UnityCaptureSink {}

    impl UnityCaptureSink {
        pub fn open() -> Option<Self> {
            let map_name = wide("UnityCapture_Video0");
            let mtx_name = wide("UnityCapture_Mutx0");
            let evt_name = wide("UnityCapture_Evnt0");
            unsafe {
                let mapping = CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    std::ptr::null(),
                    PAGE_READWRITE,
                    0,
                    TOTAL_MAP_BYTES as u32,
                    map_name.as_ptr(),
                );
                if mapping.is_null() {
                    return None;
                }
                let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, TOTAL_MAP_BYTES);
                if view.is_null() {
                    CloseHandle(mapping);
                    return None;
                }
                let mutex = CreateMutexW(std::ptr::null(), 0, mtx_name.as_ptr());
                let event = CreateEventW(std::ptr::null(), 0, 0, evt_name.as_ptr());
                if mutex.is_null() || event.is_null() {
                    if !mutex.is_null() {
                        CloseHandle(mutex);
                    }
                    if !event.is_null() {
                        CloseHandle(event);
                    }
                    UnmapViewOfFile(view);
                    CloseHandle(mapping);
                    return None;
                }
                Some(Self {
                    mapping,
                    view: view.cast::<u8>(),
                    mutex,
                    event,
                })
            }
        }

        pub fn push_rgba_frame(&mut self, width: u32, height: u32, rgba: &[u8]) -> bool {
            let byte_len = (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(4);
            if byte_len == 0 || byte_len > MAX_SHARED_IMAGE_BYTES || rgba.len() < byte_len {
                return false;
            }
            unsafe {
                let wait = WaitForSingleObject(self.mutex, 50);
                if wait != 0 && wait != 0x80 {
                    return false;
                }
                let hdr = UnitySharedHeader {
                    max_size: MAX_SHARED_IMAGE_BYTES as u32,
                    width: width as i32,
                    height: height as i32,
                    stride: (width * 4) as i32,
                    format: 0,
                    resize_mode: 1,
                    mirror_mode: 0,
                    timeout: 1000,
                };
                std::ptr::copy_nonoverlapping(
                    (&hdr as *const UnitySharedHeader).cast::<u8>(),
                    self.view,
                    std::mem::size_of::<UnitySharedHeader>(),
                );
                // DirectShow espera filas bottom-up en UnityCapture; invertimos filas al copiar.
                let row_bytes = (width as usize) * 4;
                let dst_base = self.view.add(SHARED_HEADER_BYTES);
                for y in 0..(height as usize) {
                    let src_row = rgba.as_ptr().add((height as usize - 1 - y) * row_bytes);
                    let dst_row = dst_base.add(y * row_bytes);
                    std::ptr::copy_nonoverlapping(src_row, dst_row, row_bytes);
                }
                ReleaseMutex(self.mutex);
                SetEvent(self.event);
            }
            true
        }
    }

    impl Drop for UnityCaptureSink {
        fn drop(&mut self) {
            unsafe {
                if !self.view.is_null() {
                    UnmapViewOfFile(self.view.cast::<c_void>());
                }
                if !self.mapping.is_null() {
                    CloseHandle(self.mapping);
                }
                if !self.mutex.is_null() {
                    CloseHandle(self.mutex);
                }
                if !self.event.is_null() {
                    CloseHandle(self.event);
                }
            }
        }
    }
}

pub fn detect_virtual_camera_backend() -> VirtualCameraBackend {
    #[cfg(windows)]
    {
        win_vcam::detect_backend()
    }
    #[cfg(not(windows))]
    {
        VirtualCameraBackend::None
    }
}

#[cfg(all(windows, test))]
pub(super) fn probe_mf_virtual_camera_api_for_test() -> bool {
    win_vcam::has_mf_virtual_camera_api()
}

/// Atiende una conexión entrante `SYNV` desde el teléfono en TCP `49297`.
pub fn handle_webcam_stream(mut stream: TcpStream, hello: WebcamHello, stop_flag: &AtomicBool) {
    let my_session = WEBCAM_SESSION_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    WEBCAM_STOP_REQUESTED.store(false, Ordering::SeqCst);

    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    if stream.write_all(&[1u8]).is_err() || stream.flush().is_err() {
        return;
    }

    let backend = detect_virtual_camera_backend();
    #[cfg(windows)]
    let mut vcam_sink = if backend == VirtualCameraBackend::UnityCapture {
        win_vcam::UnityCaptureSink::open()
    } else {
        None
    };

    if let Ok(mut st) = state_slot().lock() {
        st.active = true;
        st.width = u32::from(hello.width);
        st.height = u32::from(hello.height);
        st.fps = 0;
        st.facing_front = hello.facing_front;
        st.frames_received = 0;
        st.virtual_camera_backend = backend;
        #[cfg(windows)]
        {
            st.virtual_camera_streaming = vcam_sink.is_some();
        }
        #[cfg(not(windows))]
        {
            st.virtual_camera_streaming = false;
        }
        st.last_error = None;
    }

    let mut frame_hdr_buf = [0u8; 8];
    let mut payload_buf = Vec::with_capacity(64 * 1024);
    let mut fps_count: u32 = 0;
    let mut fps_window = Instant::now();
    let mut total_frames: u64 = 0;

    while !stop_flag.load(Ordering::Relaxed)
        && !WEBCAM_STOP_REQUESTED.load(Ordering::Relaxed)
        && WEBCAM_SESSION_SEQ.load(Ordering::Relaxed) == my_session
    {
        if let Err(err) = stream.read_exact(&mut frame_hdr_buf) {
            if err.kind() == std::io::ErrorKind::TimedOut
                || err.kind() == std::io::ErrorKind::WouldBlock
            {
                continue;
            }
            break;
        }

        let Ok(hdr) = parse_frame_header(&frame_hdr_buf) else {
            break;
        };
        if hdr.payload_len == 0 {
            continue;
        }

        payload_buf.resize(hdr.payload_len as usize, 0);
        if stream.read_exact(&mut payload_buf).is_err() {
            break;
        }

        if hello.codec != CODEC_MJPEG {
            continue;
        }

        let Ok(decoded) = image::load_from_memory_with_format(&payload_buf, image::ImageFormat::Jpeg)
        else {
            continue;
        };
        let mirror = (hdr.flags & FLAG_MIRROR) != 0;
        let oriented = orient_frame(decoded.to_rgba8(), hdr.rotation_deg, mirror);
        let (out_w, out_h) = oriented.dimensions();

        #[cfg(windows)]
        if let Some(sink) = vcam_sink.as_mut() {
            let _ = sink.push_rgba_frame(out_w, out_h, oriented.as_raw());
        }

        let (pw, ph, bgra) = build_preview_bgra(&oriented, 640);
        let next_gen = PREVIEW_GEN.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(mut prev) = preview_slot().lock() {
            *prev = Some(WebcamPreviewFrame {
                generation: next_gen,
                width: pw,
                height: ph,
                bgra: Arc::new(bgra),
            });
        }

        total_frames = total_frames.saturating_add(1);
        fps_count = fps_count.saturating_add(1);
        if fps_window.elapsed() >= Duration::from_secs(1) {
            let measured = fps_count;
            fps_count = 0;
            fps_window = Instant::now();
            if let Ok(mut st) = state_slot().lock() {
                st.width = out_w;
                st.height = out_h;
                st.fps = measured;
                st.frames_received = total_frames;
            }
        } else if total_frames == 1 {
            if let Ok(mut st) = state_slot().lock() {
                st.width = out_w;
                st.height = out_h;
                st.frames_received = 1;
            }
        }
    }

    if WEBCAM_SESSION_SEQ.load(Ordering::Relaxed) == my_session {
        if let Ok(mut st) = state_slot().lock() {
            st.active = false;
            st.fps = 0;
            st.virtual_camera_streaming = false;
        }
        if let Ok(mut prev) = preview_slot().lock() {
            *prev = None;
        }
    }
    let _ = stream.shutdown(std::net::Shutdown::Both);
}
