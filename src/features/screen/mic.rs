//! Receptor de audio del teléfono (micrófono) hacia dispositivos de salida de Windows (`winmm`).
//!
//! Cuando se selecciona un cable de audio virtual (p. ej. `Altavoces (MIXLINE)`,
//! `Line (Voicemod Virtual Audio Device)` o `CABLE Input`), cualquier aplicación de Windows
//! puede usar su micrófono emparejado como dispositivo de entrada real del sistema.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub const MIC_HELLO_MAGIC: &[u8; 4] = b"SYNM";
pub const SPEAKER_HELLO_MAGIC: &[u8; 4] = b"SYNA";
pub const FOCUS_HELLO_MAGIC: &[u8; 4] = b"SYNF";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOutputDevice {
    pub id: u32,
    pub name: String,
    pub is_virtual_cable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioInputDevice {
    pub id: u32,
    pub name: String,
    pub is_loopback_source: bool,
}

pub fn is_loopback_input_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["stereo mix", "mezcla estéreo", "what u hear", "mixline", "cable output", "loopback"]
        .iter()
        .any(|needle| lower.contains(needle))
}

pub fn pick_preferred_input_device(
    devices: &[AudioInputDevice],
    preferred_name: Option<&str>,
) -> Option<AudioInputDevice> {
    if let Some(pref) = preferred_name.map(str::trim).filter(|s| !s.is_empty()) {
        let pref_low = pref.to_ascii_lowercase();
        if let Some(exact) = devices
            .iter()
            .find(|d| d.name.to_ascii_lowercase() == pref_low || d.name.to_ascii_lowercase().contains(&pref_low))
        {
            return Some(exact.clone());
        }
    }
    for needle in ["stereo mix", "mezcla estéreo", "mixline stream", "mixline", "cable output"] {
        if let Some(dev) = devices
            .iter()
            .find(|d| d.name.to_ascii_lowercase().contains(needle))
        {
            return Some(dev.clone());
        }
    }
    devices.first().cloned()
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MicStreamState {
    pub active: bool,
    pub sample_rate: u32,
    pub device_name: String,
    pub last_error: Option<String>,
}

static MIC_STATE: OnceLock<Mutex<MicStreamState>> = OnceLock::new();
static MIC_STOP_REQUESTED: AtomicBool = AtomicBool::new(false);

fn state_slot() -> &'static Mutex<MicStreamState> {
    MIC_STATE.get_or_init(|| Mutex::new(MicStreamState::default()))
}

pub fn mic_stream_state() -> MicStreamState {
    state_slot()
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

pub fn stop_active_mic_stream() {
    MIC_STOP_REQUESTED.store(true, Ordering::SeqCst);
}

pub fn is_virtual_audio_cable(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "synapse",
        "cable input",
        "vb-audio",
        "voicemeeter",
        "voicemod",
        "mixline",
        "virtual",
        "line (",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MicStreamFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
}

pub fn parse_mic_hello(payload: &[u8; 8]) -> Option<MicStreamFormat> {
    let sample_rate = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
    let channels = u16::from_be_bytes([payload[4], payload[5]]);
    let bits_per_sample = u16::from_be_bytes([payload[6], payload[7]]);
    if !(8000..=96000).contains(&sample_rate) || !(1..=2).contains(&channels) || bits_per_sample != 16
    {
        return None;
    }
    Some(MicStreamFormat {
        sample_rate,
        channels,
        bits_per_sample,
    })
}

pub fn pick_preferred_output_device(
    devices: &[AudioOutputDevice],
    preferred_name: Option<&str>,
) -> Option<AudioOutputDevice> {
    if let Some(pref) = preferred_name.map(str::trim).filter(|s| !s.is_empty()) {
        let pref_low = pref.to_ascii_lowercase();
        if let Some(exact) = devices
            .iter()
            .find(|d| d.name.to_ascii_lowercase() == pref_low || d.name.to_ascii_lowercase().contains(&pref_low))
        {
            return Some(exact.clone());
        }
    }
    // Priorizar `Synapse` si el usuario renombró el cable virtual; luego VB-Cable / Voicemod
    // (verificado en vivo con audio real sin apps extra); MIXLINE queda al final porque silencia sin su app.
    for needle in ["synapse", "cable input", "voicemod", "voicemeeter", "mixline", "virtual"] {
        if let Some(dev) = devices
            .iter()
            .find(|d| d.name.to_ascii_lowercase().contains(needle))
        {
            return Some(dev.clone());
        }
    }
    devices.first().cloned()
}

/// Empareja un dispositivo de salida (`waveOut`, posiblemente truncado a 31 caracteres)
/// con su endpoint de captura (micrófono) activo de Windows Core Audio del mismo cable virtual.
pub fn find_paired_capture_endpoint<'a>(
    output_device_name: &str,
    capture_endpoints: &'a [(String, String)],
) -> Option<&'a (String, String)> {
    if !is_virtual_audio_cable(output_device_name) {
        return None;
    }
    let out_low = output_device_name.to_ascii_lowercase();
    let find_any = |needles: &[&str]| -> Option<&'a (String, String)> {
        for needle in needles {
            if let Some(found) = capture_endpoints
                .iter()
                .find(|(_, name)| name.to_ascii_lowercase().contains(needle))
            {
                return Some(found);
            }
        }
        None
    };

    if out_low.contains("synapse") {
        return find_any(&["synapse", "cable output", "vb-audio"]);
    }
    if out_low.contains("cable input") || out_low.contains("vb-audio") {
        return find_any(&["cable output", "synapse", "vb-audio"]);
    }
    if out_low.contains("voicemod") {
        return find_any(&["voicemod"]);
    }
    if out_low.contains("voicemeeter") {
        return find_any(&["voicemeeter"]);
    }
    if out_low.contains("mixline") {
        return find_any(&["mixline stream", "mixline"]);
    }

    if let Some((_, inside)) = out_low.split_once('(') {
        let token = inside.trim_end_matches(')').trim();
        if token.len() >= 5 {
            if let Some(found) = capture_endpoints.iter().find(|(_, name)| {
                let low = name.to_ascii_lowercase();
                !low.contains("stereo mix") && !low.contains("mezcla estéreo") && low.contains(token)
            }) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(windows)]
mod winmm {
    use super::{
        AudioInputDevice, AudioOutputDevice, MicStreamFormat, is_loopback_input_name,
        is_virtual_audio_cable,
    };
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;
    use std::time::Duration;

    pub type HWAVEOUT = *mut c_void;
    pub type HWAVEIN = *mut c_void;
    pub const MMSYSERR_NOERROR: u32 = 0;
    pub const WAVE_FORMAT_PCM: u16 = 1;
    pub const WAVE_MAPPER: u32 = u32::MAX;
    pub const WHDR_DONE: u32 = 0x0000_0001;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct WaveInCapsW {
        pub w_mid: u16,
        pub w_pid: u16,
        pub v_driver_version: u32,
        pub sz_pname: [u16; 32],
        pub dw_formats: u32,
        pub w_channels: u16,
        pub w_reserved1: u16,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct WaveOutCapsW {
        pub w_mid: u16,
        pub w_pid: u16,
        pub v_driver_version: u32,
        pub sz_pname: [u16; 32],
        pub dw_formats: u32,
        pub w_channels: u16,
        pub w_reserved1: u16,
        pub dw_support: u32,
    }

    #[repr(C, packed)]
    #[derive(Clone, Copy)]
    pub struct WaveFormatEx {
        pub w_format_tag: u16,
        pub n_channels: u16,
        pub n_samples_per_sec: u32,
        pub n_avg_bytes_per_sec: u32,
        pub n_block_align: u16,
        pub w_bits_per_sample: u16,
        pub cb_size: u16,
    }

    #[repr(C)]
    pub struct WaveHdr {
        pub lp_data: *mut u8,
        pub dw_buffer_length: u32,
        pub dw_bytes_recorded: u32,
        pub dw_user: usize,
        pub dw_flags: u32,
        pub dw_loops: u32,
        pub lp_next: *mut WaveHdr,
        pub reserved: usize,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        pub fn waveOutGetNumDevs() -> u32;
        pub fn waveOutGetDevCapsW(u_device_id: usize, pwoc: *mut WaveOutCapsW, cbwoc: u32) -> u32;
        pub fn waveOutOpen(
            phwo: *mut HWAVEOUT,
            u_device_id: u32,
            pwfx: *const WaveFormatEx,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> u32;
        pub fn waveOutPrepareHeader(hwo: HWAVEOUT, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        pub fn waveOutWrite(hwo: HWAVEOUT, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        pub fn waveOutUnprepareHeader(hwo: HWAVEOUT, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        pub fn waveOutReset(hwo: HWAVEOUT) -> u32;
        pub fn waveOutClose(hwo: HWAVEOUT) -> u32;
        pub fn waveInGetNumDevs() -> u32;
        pub fn waveInGetDevCapsW(u_device_id: usize, pwic: *mut WaveInCapsW, cbwic: u32) -> u32;
        pub fn waveInOpen(
            phwi: *mut HWAVEIN,
            u_device_id: u32,
            pwfx: *const WaveFormatEx,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> u32;
        pub fn waveInPrepareHeader(hwi: HWAVEIN, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        pub fn waveInAddBuffer(hwi: HWAVEIN, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        pub fn waveInStart(hwi: HWAVEIN) -> u32;
        pub fn waveInStop(hwi: HWAVEIN) -> u32;
        pub fn waveInReset(hwi: HWAVEIN) -> u32;
        pub fn waveInUnprepareHeader(hwi: HWAVEIN, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        pub fn waveInClose(hwi: HWAVEIN) -> u32;
    }

    pub fn enumerate_inputs() -> Vec<AudioInputDevice> {
        let count = unsafe { waveInGetNumDevs() };
        let mut out = Vec::with_capacity(count as usize);
        for id in 0..count {
            let mut caps: WaveInCapsW = unsafe { std::mem::zeroed() };
            let rc = unsafe {
                waveInGetDevCapsW(
                    id as usize,
                    &mut caps,
                    std::mem::size_of::<WaveInCapsW>() as u32,
                )
            };
            if rc != MMSYSERR_NOERROR {
                continue;
            }
            let len = caps.sz_pname.iter().position(|&c| c == 0).unwrap_or(caps.sz_pname.len());
            let name = OsString::from_wide(&caps.sz_pname[..len])
                .to_string_lossy()
                .trim()
                .to_string();
            if name.is_empty() {
                continue;
            }
            let is_loopback_source = is_loopback_input_name(&name);
            out.push(AudioInputDevice {
                id,
                name,
                is_loopback_source,
            });
        }
        out.sort_by_key(|d| (!d.is_loopback_source, d.id));
        out
    }

    pub struct WaveInRecorder {
        handle: HWAVEIN,
        buffers: Vec<Box<[u8]>>,
        headers: Vec<Box<WaveHdr>>,
        prepared: Vec<bool>,
        next_idx: usize,
    }

    impl WaveInRecorder {
        pub fn open(device_id: u32, fmt: MicStreamFormat) -> Result<Self, String> {
            let block_align = fmt.channels * (fmt.bits_per_sample / 8);
            let wfx = WaveFormatEx {
                w_format_tag: WAVE_FORMAT_PCM,
                n_channels: fmt.channels,
                n_samples_per_sec: fmt.sample_rate,
                n_avg_bytes_per_sec: fmt.sample_rate * u32::from(block_align),
                n_block_align: block_align,
                w_bits_per_sample: fmt.bits_per_sample,
                cb_size: 0,
            };
            let mut handle: HWAVEIN = std::ptr::null_mut();
            let rc = unsafe { waveInOpen(&mut handle, device_id, &wfx, 0, 0, 0) };
            if rc != MMSYSERR_NOERROR || handle.is_null() {
                return Err(format!("No se pudo abrir entrada de audio (código {rc})"));
            }

            let frames_per_chunk = (fmt.sample_rate / 50).max(256) as usize;
            let chunk_bytes = frames_per_chunk * usize::from(block_align);
            let count = 6;
            let mut buffers = Vec::with_capacity(count);
            let mut headers = Vec::with_capacity(count);
            let mut prepared = Vec::with_capacity(count);

            for _ in 0..count {
                let mut data = vec![0u8; chunk_bytes].into_boxed_slice();
                let ptr = data.as_mut_ptr();
                let mut hdr = Box::new(WaveHdr {
                    lp_data: ptr,
                    dw_buffer_length: chunk_bytes as u32,
                    dw_bytes_recorded: 0,
                    dw_user: 0,
                    dw_flags: 0,
                    dw_loops: 0,
                    lp_next: std::ptr::null_mut(),
                    reserved: 0,
                });
                let rc_prep = unsafe {
                    waveInPrepareHeader(handle, hdr.as_mut(), std::mem::size_of::<WaveHdr>() as u32)
                };
                if rc_prep != MMSYSERR_NOERROR {
                    unsafe {
                        let _ = waveInClose(handle);
                    }
                    return Err(format!("waveInPrepareHeader falló ({rc_prep})"));
                }
                let rc_add = unsafe {
                    waveInAddBuffer(handle, hdr.as_mut(), std::mem::size_of::<WaveHdr>() as u32)
                };
                if rc_add != MMSYSERR_NOERROR {
                    unsafe {
                        let _ = waveInUnprepareHeader(
                            handle,
                            hdr.as_mut(),
                            std::mem::size_of::<WaveHdr>() as u32,
                        );
                        let _ = waveInClose(handle);
                    }
                    return Err(format!("waveInAddBuffer falló ({rc_add})"));
                }
                buffers.push(data);
                headers.push(hdr);
                prepared.push(true);
            }

            let rc_start = unsafe { waveInStart(handle) };
            if rc_start != MMSYSERR_NOERROR {
                return Err(format!("waveInStart falló ({rc_start})"));
            }

            Ok(Self {
                handle,
                buffers,
                headers,
                prepared,
                next_idx: 0,
            })
        }

        pub fn read_next(&mut self, out: &mut Vec<u8>) -> Result<bool, String> {
            let idx = self.next_idx;
            if (self.headers[idx].dw_flags & WHDR_DONE) == 0 {
                std::thread::sleep(std::time::Duration::from_millis(4));
                return Ok(false);
            }
            let recorded = (self.headers[idx].dw_bytes_recorded as usize).min(self.buffers[idx].len());
            out.clear();
            if recorded > 0 {
                out.extend_from_slice(&self.buffers[idx][..recorded]);
            }
            self.headers[idx].dw_bytes_recorded = 0;
            self.headers[idx].dw_flags &= !WHDR_DONE;
            let rc = unsafe {
                waveInAddBuffer(
                    self.handle,
                    self.headers[idx].as_mut(),
                    std::mem::size_of::<WaveHdr>() as u32,
                )
            };
            if rc != MMSYSERR_NOERROR {
                return Err(format!("waveInAddBuffer falló ({rc})"));
            }
            self.next_idx = (idx + 1) % self.headers.len();
            Ok(recorded > 0)
        }
    }

    impl Drop for WaveInRecorder {
        fn drop(&mut self) {
            unsafe {
                let _ = waveInStop(self.handle);
                let _ = waveInReset(self.handle);
            }
            for idx in 0..self.headers.len() {
                if self.prepared[idx] {
                    unsafe {
                        let _ = waveInUnprepareHeader(
                            self.handle,
                            self.headers[idx].as_mut(),
                            std::mem::size_of::<WaveHdr>() as u32,
                        );
                    }
                    self.prepared[idx] = false;
                }
            }
            unsafe {
                let _ = waveInClose(self.handle);
            }
        }
    }

    pub fn enumerate_outputs() -> Vec<AudioOutputDevice> {
        let count = unsafe { waveOutGetNumDevs() };
        let mut out = Vec::with_capacity(count as usize);
        for id in 0..count {
            let mut caps: WaveOutCapsW = unsafe { std::mem::zeroed() };
            let rc = unsafe {
                waveOutGetDevCapsW(
                    id as usize,
                    &mut caps,
                    std::mem::size_of::<WaveOutCapsW>() as u32,
                )
            };
            if rc != MMSYSERR_NOERROR {
                continue;
            }
            let len = caps.sz_pname.iter().position(|&c| c == 0).unwrap_or(caps.sz_pname.len());
            let name = OsString::from_wide(&caps.sz_pname[..len])
                .to_string_lossy()
                .trim()
                .to_string();
            if name.is_empty() {
                continue;
            }
            let is_virtual_cable = is_virtual_audio_cable(&name);
            out.push(AudioOutputDevice {
                id,
                name,
                is_virtual_cable,
            });
        }
        out.sort_by_key(|d| (!d.is_virtual_cable, d.id));
        out
    }

    pub struct WaveOutPlayer {
        handle: HWAVEOUT,
        buffers: Vec<Box<[u8]>>,
        headers: Vec<Box<WaveHdr>>,
        prepared: Vec<bool>,
        next_idx: usize,
        pub chunk_bytes: usize,
    }

    impl WaveOutPlayer {
        pub fn open(device_id: u32, fmt: MicStreamFormat) -> Result<Self, String> {
            let block_align = fmt.channels * (fmt.bits_per_sample / 8);
            let wfx = WaveFormatEx {
                w_format_tag: WAVE_FORMAT_PCM,
                n_channels: fmt.channels,
                n_samples_per_sec: fmt.sample_rate,
                n_avg_bytes_per_sec: fmt.sample_rate * u32::from(block_align),
                n_block_align: block_align,
                w_bits_per_sample: fmt.bits_per_sample,
                cb_size: 0,
            };
            let mut handle: HWAVEOUT = std::ptr::null_mut();
            let rc = unsafe { waveOutOpen(&mut handle, device_id, &wfx, 0, 0, 0) };
            if rc != MMSYSERR_NOERROR || handle.is_null() {
                return Err(format!("No se pudo abrir salida de audio (código {rc})"));
            }

            // 8 búferes de 20 ms -> baja latencia y tolerancia a micro-variaciones Wi-Fi.
            let frames_per_chunk = (fmt.sample_rate / 50).max(256) as usize;
            let chunk_bytes = frames_per_chunk * usize::from(block_align);
            let count = 8;
            let mut buffers = Vec::with_capacity(count);
            let mut headers = Vec::with_capacity(count);
            let mut prepared = Vec::with_capacity(count);

            for _ in 0..count {
                let mut data = vec![0u8; chunk_bytes].into_boxed_slice();
                let ptr = data.as_mut_ptr();
                buffers.push(data);
                headers.push(Box::new(WaveHdr {
                    lp_data: ptr,
                    dw_buffer_length: chunk_bytes as u32,
                    dw_bytes_recorded: 0,
                    dw_user: 0,
                    dw_flags: WHDR_DONE,
                    dw_loops: 0,
                    lp_next: std::ptr::null_mut(),
                    reserved: 0,
                }));
                prepared.push(false);
            }

            Ok(Self {
                handle,
                buffers,
                headers,
                prepared,
                next_idx: 0,
                chunk_bytes,
            })
        }

        pub fn write_chunk(&mut self, pcm: &[u8]) -> Result<(), String> {
            let idx = self.next_idx;
            self.next_idx = (self.next_idx + 1) % self.headers.len();

            // Esperar de forma acotada a que el búfer actual termine de reproducirse.
            for _ in 0..40 {
                if !self.prepared[idx] || (self.headers[idx].dw_flags & WHDR_DONE) != 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            if self.prepared[idx] {
                let _ = unsafe {
                    waveOutUnprepareHeader(
                        self.handle,
                        self.headers[idx].as_mut(),
                        std::mem::size_of::<WaveHdr>() as u32,
                    )
                };
                self.prepared[idx] = false;
            }

            let len = pcm.len().min(self.buffers[idx].len());
            self.buffers[idx][..len].copy_from_slice(&pcm[..len]);
            self.headers[idx].lp_data = self.buffers[idx].as_mut_ptr();
            self.headers[idx].dw_buffer_length = len as u32;
            self.headers[idx].dw_flags = 0;

            let rc = unsafe {
                waveOutPrepareHeader(
                    self.handle,
                    self.headers[idx].as_mut(),
                    std::mem::size_of::<WaveHdr>() as u32,
                )
            };
            if rc != MMSYSERR_NOERROR {
                return Err(format!("waveOutPrepareHeader falló ({rc})"));
            }
            self.prepared[idx] = true;

            let rc = unsafe {
                waveOutWrite(
                    self.handle,
                    self.headers[idx].as_mut(),
                    std::mem::size_of::<WaveHdr>() as u32,
                )
            };
            if rc != MMSYSERR_NOERROR {
                return Err(format!("waveOutWrite falló ({rc})"));
            }
            Ok(())
        }
    }

    impl Drop for WaveOutPlayer {
        fn drop(&mut self) {
            unsafe {
                let _ = waveOutReset(self.handle);
            }
            for idx in 0..self.headers.len() {
                if self.prepared[idx] {
                    unsafe {
                        let _ = waveOutUnprepareHeader(
                            self.handle,
                            self.headers[idx].as_mut(),
                            std::mem::size_of::<WaveHdr>() as u32,
                        );
                    }
                    self.prepared[idx] = false;
                }
            }
            unsafe {
                let _ = waveOutClose(self.handle);
            }
        }
    }
}

pub fn enumerate_output_devices() -> Vec<AudioOutputDevice> {
    #[cfg(windows)]
    {
        winmm::enumerate_outputs()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn enumerate_input_devices() -> Vec<AudioInputDevice> {
    #[cfg(windows)]
    {
        winmm::enumerate_inputs()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
mod wasapi_loopback {
    use super::MicStreamFormat;
    use super::winmm::{WAVE_FORMAT_PCM, WaveFormatEx};
    use std::ffi::c_void;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xbcde0395,
        data2: 0xe52f,
        data3: 0x467c,
        data4: [0x8e, 0x3d, 0xc4, 0x57, 0x92, 0x91, 0x69, 0x2e],
    };
    const IID_IMM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xa95664d2,
        data2: 0x9614,
        data3: 0x4f35,
        data4: [0xa7, 0x46, 0xde, 0x8d, 0xb6, 0x36, 0x17, 0xe6],
    };
    const IID_IAUDIO_CLIENT: Guid = Guid {
        data1: 0x1cb9ad4c,
        data2: 0xdbfa,
        data3: 0x4c32,
        data4: [0xb1, 0x78, 0xc2, 0xf5, 0x68, 0xa7, 0x03, 0xb2],
    };
    const IID_IAUDIO_CAPTURE_CLIENT: Guid = Guid {
        data1: 0xc8adbd64,
        data2: 0xe71e,
        data3: 0x48a0,
        data4: [0xa4, 0xde, 0x18, 0x5c, 0x39, 0x5c, 0xd3, 0x17],
    };

    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_ALL: u32 = 23;
    const E_RENDER: i32 = 0;
    const E_CONSOLE: i32 = 0;
    const AUDCLNT_SHAREMODE_SHARED: i32 = 0;
    const AUDCLNT_STREAMFLAGS_LOOPBACK: u32 = 0x0002_0000;
    const AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY: u32 = 0x0800_0000;
    const AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM: u32 = 0x8000_0000;
    const AUDCLNT_BUFFERFLAGS_SILENT: u32 = 0x2;

    // Slots verificados contra Windows SDK 10.0.26100.0 (mmdeviceapi.h / Audioclient.h)
    const SLOT_RELEASE: usize = 2;
    const SLOT_ENUM_GET_DEFAULT_ENDPOINT: usize = 4;
    const SLOT_DEVICE_ACTIVATE: usize = 3;
    const SLOT_CLIENT_INITIALIZE: usize = 3;
    const SLOT_CLIENT_START: usize = 10;
    const SLOT_CLIENT_STOP: usize = 11;
    const SLOT_CLIENT_GET_SERVICE: usize = 14;
    const SLOT_CAPTURE_GET_BUFFER: usize = 3;
    const SLOT_CAPTURE_RELEASE_BUFFER: usize = 4;
    const SLOT_CAPTURE_GET_NEXT_PACKET_SIZE: usize = 5;

    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type GetDefaultEndpointFn =
        unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32;
    type ActivateFn =
        unsafe extern "system" fn(*mut c_void, *const Guid, u32, *mut c_void, *mut *mut c_void) -> i32;
    type InitializeFn = unsafe extern "system" fn(
        *mut c_void,
        i32,
        u32,
        i64,
        i64,
        *const WaveFormatEx,
        *const Guid,
    ) -> i32;
    type VoidHrFn = unsafe extern "system" fn(*mut c_void) -> i32;
    type GetServiceFn =
        unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32;
    type GetNextPacketSizeFn = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
    type GetBufferFn = unsafe extern "system" fn(
        *mut c_void,
        *mut *mut u8,
        *mut u32,
        *mut u32,
        *mut u64,
        *mut u64,
    ) -> i32;
    type ReleaseBufferFn = unsafe extern "system" fn(*mut c_void, u32) -> i32;

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
        fn CoUninitialize();
    }

    unsafe fn com_release(ptr: *mut c_void) {
        if !ptr.is_null() {
            unsafe {
                let vtbl = *(ptr as *const *const usize);
                let release: ReleaseFn = std::mem::transmute(*vtbl.add(SLOT_RELEASE));
                release(ptr);
            }
        }
    }

    pub struct WasapiLoopbackRecorder {
        audio_client: *mut c_void,
        capture_client: *mut c_void,
        block_align: usize,
        co_init_owned: bool,
    }

    impl WasapiLoopbackRecorder {
        pub fn open(fmt: MicStreamFormat) -> Result<Self, String> {
            let hr_co = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) };
            let co_init_owned = hr_co >= 0;

            let cleanup_co = |owned: bool| {
                if owned {
                    unsafe { CoUninitialize() };
                }
            };

            let mut enumerator: *mut c_void = std::ptr::null_mut();
            let hr = unsafe {
                CoCreateInstance(
                    &CLSID_MM_DEVICE_ENUMERATOR,
                    std::ptr::null_mut(),
                    CLSCTX_ALL,
                    &IID_IMM_DEVICE_ENUMERATOR,
                    &mut enumerator,
                )
            };
            if hr < 0 || enumerator.is_null() {
                cleanup_co(co_init_owned);
                return Err(format!("CoCreateInstance MMDeviceEnumerator falló (0x{:08X})", hr as u32));
            }

            let mut device: *mut c_void = std::ptr::null_mut();
            let hr = unsafe {
                let vtbl = *(enumerator as *const *const usize);
                let get_default: GetDefaultEndpointFn =
                    std::mem::transmute(*vtbl.add(SLOT_ENUM_GET_DEFAULT_ENDPOINT));
                get_default(enumerator, E_RENDER, E_CONSOLE, &mut device)
            };
            unsafe { com_release(enumerator) };
            if hr < 0 || device.is_null() {
                cleanup_co(co_init_owned);
                return Err(format!("GetDefaultAudioEndpoint falló (0x{:08X})", hr as u32));
            }

            let mut audio_client: *mut c_void = std::ptr::null_mut();
            let hr = unsafe {
                let vtbl = *(device as *const *const usize);
                let activate: ActivateFn = std::mem::transmute(*vtbl.add(SLOT_DEVICE_ACTIVATE));
                activate(
                    device,
                    &IID_IAUDIO_CLIENT,
                    CLSCTX_ALL,
                    std::ptr::null_mut(),
                    &mut audio_client,
                )
            };
            unsafe { com_release(device) };
            if hr < 0 || audio_client.is_null() {
                cleanup_co(co_init_owned);
                return Err(format!("IMMDevice::Activate IAudioClient falló (0x{:08X})", hr as u32));
            }

            let block_align = fmt.channels * (fmt.bits_per_sample / 8);
            let wfx = WaveFormatEx {
                w_format_tag: WAVE_FORMAT_PCM,
                n_channels: fmt.channels,
                n_samples_per_sec: fmt.sample_rate,
                n_avg_bytes_per_sec: fmt.sample_rate * u32::from(block_align),
                n_block_align: block_align,
                w_bits_per_sample: fmt.bits_per_sample,
                cb_size: 0,
            };
            let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            let hr = unsafe {
                let vtbl = *(audio_client as *const *const usize);
                let init: InitializeFn = std::mem::transmute(*vtbl.add(SLOT_CLIENT_INITIALIZE));
                init(
                    audio_client,
                    AUDCLNT_SHAREMODE_SHARED,
                    flags,
                    1_000_000, // 100 ms buffer
                    0,
                    &wfx,
                    std::ptr::null(),
                )
            };
            if hr < 0 {
                unsafe { com_release(audio_client) };
                cleanup_co(co_init_owned);
                return Err(format!("IAudioClient::Initialize loopback falló (0x{:08X})", hr as u32));
            }

            let mut capture_client: *mut c_void = std::ptr::null_mut();
            let hr = unsafe {
                let vtbl = *(audio_client as *const *const usize);
                let get_service: GetServiceFn =
                    std::mem::transmute(*vtbl.add(SLOT_CLIENT_GET_SERVICE));
                get_service(audio_client, &IID_IAUDIO_CAPTURE_CLIENT, &mut capture_client)
            };
            if hr < 0 || capture_client.is_null() {
                unsafe { com_release(audio_client) };
                cleanup_co(co_init_owned);
                return Err(format!(
                    "IAudioClient::GetService CaptureClient falló (0x{:08X})",
                    hr as u32
                ));
            }

            let hr = unsafe {
                let vtbl = *(audio_client as *const *const usize);
                let start: VoidHrFn = std::mem::transmute(*vtbl.add(SLOT_CLIENT_START));
                start(audio_client)
            };
            if hr < 0 {
                unsafe {
                    com_release(capture_client);
                    com_release(audio_client);
                }
                cleanup_co(co_init_owned);
                return Err(format!("IAudioClient::Start falló (0x{:08X})", hr as u32));
            }

            Ok(Self {
                audio_client,
                capture_client,
                block_align: usize::from(block_align),
                co_init_owned,
            })
        }

        pub fn read_chunk(&mut self, out: &mut Vec<u8>) -> Result<bool, String> {
            out.clear();
            let mut packet_size: u32 = 0;
            let hr = unsafe {
                let vtbl = *(self.capture_client as *const *const usize);
                let get_next: GetNextPacketSizeFn =
                    std::mem::transmute(*vtbl.add(SLOT_CAPTURE_GET_NEXT_PACKET_SIZE));
                get_next(self.capture_client, &mut packet_size)
            };
            if hr < 0 {
                return Err(format!("GetNextPacketSize falló (0x{:08X})", hr as u32));
            }
            if packet_size == 0 {
                return Ok(false);
            }

            while packet_size > 0 {
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut num_frames: u32 = 0;
                let mut flags: u32 = 0;
                let mut dev_pos: u64 = 0;
                let mut qpc_pos: u64 = 0;
                let hr = unsafe {
                    let vtbl = *(self.capture_client as *const *const usize);
                    let get_buf: GetBufferFn =
                        std::mem::transmute(*vtbl.add(SLOT_CAPTURE_GET_BUFFER));
                    get_buf(
                        self.capture_client,
                        &mut data_ptr,
                        &mut num_frames,
                        &mut flags,
                        &mut dev_pos,
                        &mut qpc_pos,
                    )
                };
                if hr < 0 {
                    return Err(format!("GetBuffer falló (0x{:08X})", hr as u32));
                }

                let byte_len = (num_frames as usize).saturating_mul(self.block_align);
                if byte_len > 0 {
                    if (flags & AUDCLNT_BUFFERFLAGS_SILENT) != 0 || data_ptr.is_null() {
                        out.resize(out.len() + byte_len, 0);
                    } else {
                        let slice = unsafe { std::slice::from_raw_parts(data_ptr, byte_len) };
                        out.extend_from_slice(slice);
                    }
                }

                unsafe {
                    let vtbl = *(self.capture_client as *const *const usize);
                    let rel_buf: ReleaseBufferFn =
                        std::mem::transmute(*vtbl.add(SLOT_CAPTURE_RELEASE_BUFFER));
                    let _ = rel_buf(self.capture_client, num_frames);
                }

                let hr_next = unsafe {
                    let vtbl = *(self.capture_client as *const *const usize);
                    let get_next: GetNextPacketSizeFn =
                        std::mem::transmute(*vtbl.add(SLOT_CAPTURE_GET_NEXT_PACKET_SIZE));
                    get_next(self.capture_client, &mut packet_size)
                };
                if hr_next < 0 {
                    break;
                }
            }

            Ok(!out.is_empty())
        }
    }

    impl Drop for WasapiLoopbackRecorder {
        fn drop(&mut self) {
            if !self.audio_client.is_null() {
                unsafe {
                    let vtbl = *(self.audio_client as *const *const usize);
                    let stop: VoidHrFn = std::mem::transmute(*vtbl.add(SLOT_CLIENT_STOP));
                    let _ = stop(self.audio_client);
                }
            }
            unsafe {
                com_release(self.capture_client);
                com_release(self.audio_client);
            }
            self.capture_client = std::ptr::null_mut();
            self.audio_client = std::ptr::null_mut();
            if self.co_init_owned {
                unsafe { CoUninitialize() };
            }
        }
    }
}

#[cfg(windows)]
mod default_mic {
    use super::{find_paired_capture_endpoint, is_virtual_audio_cable};
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::sync::{Mutex, OnceLock};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct PropertyKey {
        fmtid: Guid,
        pid: u32,
    }

    #[repr(C)]
    struct PropVariant {
        vt: u16,
        w_reserved1: u16,
        w_reserved2: u16,
        w_reserved3: u16,
        ptr: *mut u16,
        _pad: u64,
    }

    const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xbcde0395,
        data2: 0xe52f,
        data3: 0x467c,
        data4: [0x8e, 0x3d, 0xc4, 0x57, 0x92, 0x91, 0x69, 0x2e],
    };
    const IID_IMM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xa95664d2,
        data2: 0x9614,
        data3: 0x4f35,
        data4: [0xa7, 0x46, 0xde, 0x8d, 0xb6, 0x36, 0x17, 0xe6],
    };
    const CLSID_POLICY_CONFIG_CLIENT: Guid = Guid {
        data1: 0x870af99c,
        data2: 0x171d,
        data3: 0x4f9e,
        data4: [0xaf, 0x0d, 0xe6, 0x3d, 0xf4, 0x0c, 0x2b, 0xc9],
    };
    const IID_IPOLICY_CONFIG: Guid = Guid {
        data1: 0xf8679f50,
        data2: 0x850a,
        data3: 0x41cf,
        data4: [0x9c, 0x72, 0x43, 0x0f, 0x29, 0x02, 0x90, 0xc8],
    };
    const IID_IPOLICY_CONFIG_VISTA: Guid = Guid {
        data1: 0x568b9108,
        data2: 0x44bf,
        data3: 0x40b4,
        data4: [0x90, 0x06, 0x86, 0xaf, 0xe5, 0xb5, 0xa6, 0x20],
    };
    const PKEY_DEVICE_FRIENDLY_NAME: PropertyKey = PropertyKey {
        fmtid: Guid {
            data1: 0xa45c254e,
            data2: 0xdf1c,
            data3: 0x4efd,
            data4: [0x80, 0x20, 0x67, 0xd1, 0x46, 0xa8, 0x50, 0xe0],
        },
        pid: 14,
    };

    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_ALL: u32 = 23;
    const E_CAPTURE: i32 = 1;
    const DEVICE_STATE_ACTIVE: u32 = 0x0000_0001;
    const STGM_READ: u32 = 0;
    const VT_LPWSTR: u16 = 31;
    const ROLES: [i32; 3] = [0, 1, 2]; // eConsole, eMultimedia, eCommunications

    // Slots verificados contra Windows SDK 10.0.26100.0 (mmdeviceapi.h / propsys.h)
    const SLOT_RELEASE: usize = 2;
    const SLOT_ENUM_AUDIO_ENDPOINTS: usize = 3;
    const SLOT_ENUM_GET_DEFAULT_ENDPOINT: usize = 4;
    const SLOT_COLL_GET_COUNT: usize = 3;
    const SLOT_COLL_ITEM: usize = 4;
    const SLOT_DEVICE_OPEN_PROP_STORE: usize = 4;
    const SLOT_DEVICE_GET_ID: usize = 5;
    const SLOT_PROP_STORE_GET_VALUE: usize = 5;
    const SLOT_POLICY_SET_DEFAULT_ENDPOINT: usize = 13;
    const SLOT_POLICY_VISTA_SET_DEFAULT_ENDPOINT: usize = 12;

    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type EnumEndpointsFn =
        unsafe extern "system" fn(*mut c_void, i32, u32, *mut *mut c_void) -> i32;
    type GetDefaultEndpointFn =
        unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32;
    type GetCountFn = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
    type ItemFn = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
    type OpenPropStoreFn = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
    type GetIdFn = unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> i32;
    type GetValueFn =
        unsafe extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> i32;
    type SetDefaultEndpointFn = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
        fn CoUninitialize();
        fn CoTaskMemFree(pv: *mut c_void);
        fn PropVariantClear(pvar: *mut PropVariant) -> i32;
    }

    struct ComInitGuard {
        owned: bool,
    }

    impl ComInitGuard {
        fn enter() -> Self {
            let hr = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) };
            Self { owned: hr >= 0 }
        }
    }

    impl Drop for ComInitGuard {
        fn drop(&mut self) {
            if self.owned {
                unsafe { CoUninitialize() };
            }
        }
    }

    unsafe fn com_release(ptr: *mut c_void) {
        if !ptr.is_null() {
            unsafe {
                let vtbl = *(ptr as *const *const usize);
                let release: ReleaseFn = std::mem::transmute(*vtbl.add(SLOT_RELEASE));
                release(ptr);
            }
        }
    }

    unsafe fn pwstr_to_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while unsafe { *ptr.add(len) } != 0 {
            len += 1;
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        OsString::from_wide(slice).to_string_lossy().into_owned()
    }

    unsafe fn device_id(device: *mut c_void) -> Option<String> {
        let mut id_ptr: *mut u16 = std::ptr::null_mut();
        let hr = unsafe {
            let vtbl = *(device as *const *const usize);
            let get_id: GetIdFn = std::mem::transmute(*vtbl.add(SLOT_DEVICE_GET_ID));
            get_id(device, &mut id_ptr)
        };
        if hr < 0 || id_ptr.is_null() {
            return None;
        }
        let id = unsafe { pwstr_to_string(id_ptr) };
        unsafe { CoTaskMemFree(id_ptr.cast()) };
        if id.is_empty() { None } else { Some(id) }
    }

    unsafe fn device_friendly_name(device: *mut c_void) -> Option<String> {
        let mut store: *mut c_void = std::ptr::null_mut();
        let hr = unsafe {
            let vtbl = *(device as *const *const usize);
            let open_store: OpenPropStoreFn =
                std::mem::transmute(*vtbl.add(SLOT_DEVICE_OPEN_PROP_STORE));
            open_store(device, STGM_READ, &mut store)
        };
        if hr < 0 || store.is_null() {
            return None;
        }

        let mut pv = PropVariant {
            vt: 0,
            w_reserved1: 0,
            w_reserved2: 0,
            w_reserved3: 0,
            ptr: std::ptr::null_mut(),
            _pad: 0,
        };
        let hr = unsafe {
            let vtbl = *(store as *const *const usize);
            let get_val: GetValueFn = std::mem::transmute(*vtbl.add(SLOT_PROP_STORE_GET_VALUE));
            get_val(store, &PKEY_DEVICE_FRIENDLY_NAME, &mut pv)
        };
        unsafe { com_release(store) };
        if hr < 0 {
            return None;
        }
        let name = if pv.vt == VT_LPWSTR && !pv.ptr.is_null() {
            Some(unsafe { pwstr_to_string(pv.ptr) })
        } else {
            None
        };
        unsafe {
            let _ = PropVariantClear(&mut pv);
        }
        name.filter(|s| !s.trim().is_empty())
    }

    pub fn enumerate_active_capture_endpoints() -> Result<Vec<(String, String)>, String> {
        let _com = ComInitGuard::enter();
        let mut enumerator: *mut c_void = std::ptr::null_mut();
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_MM_DEVICE_ENUMERATOR,
                std::ptr::null_mut(),
                CLSCTX_ALL,
                &IID_IMM_DEVICE_ENUMERATOR,
                &mut enumerator,
            )
        };
        if hr < 0 || enumerator.is_null() {
            return Err(format!("MMDeviceEnumerator falló (0x{:08X})", hr as u32));
        }

        let mut collection: *mut c_void = std::ptr::null_mut();
        let hr = unsafe {
            let vtbl = *(enumerator as *const *const usize);
            let enum_eps: EnumEndpointsFn =
                std::mem::transmute(*vtbl.add(SLOT_ENUM_AUDIO_ENDPOINTS));
            enum_eps(enumerator, E_CAPTURE, DEVICE_STATE_ACTIVE, &mut collection)
        };
        unsafe { com_release(enumerator) };
        if hr < 0 || collection.is_null() {
            return Err(format!("EnumAudioEndpoints falló (0x{:08X})", hr as u32));
        }

        let mut count: u32 = 0;
        let hr = unsafe {
            let vtbl = *(collection as *const *const usize);
            let get_count: GetCountFn = std::mem::transmute(*vtbl.add(SLOT_COLL_GET_COUNT));
            get_count(collection, &mut count)
        };
        if hr < 0 {
            unsafe { com_release(collection) };
            return Err(format!("IMMDeviceCollection::GetCount falló (0x{:08X})", hr as u32));
        }

        let mut out = Vec::with_capacity(count as usize);
        for idx in 0..count {
            let mut dev: *mut c_void = std::ptr::null_mut();
            let hr = unsafe {
                let vtbl = *(collection as *const *const usize);
                let item: ItemFn = std::mem::transmute(*vtbl.add(SLOT_COLL_ITEM));
                item(collection, idx, &mut dev)
            };
            if hr < 0 || dev.is_null() {
                continue;
            }
            if let (Some(id), Some(name)) =
                (unsafe { device_id(dev) }, unsafe { device_friendly_name(dev) })
            {
                out.push((id, name));
            }
            unsafe { com_release(dev) };
        }
        unsafe { com_release(collection) };
        Ok(out)
    }

    pub fn get_default_capture_endpoint_id(role: i32) -> Option<String> {
        let _com = ComInitGuard::enter();
        let mut enumerator: *mut c_void = std::ptr::null_mut();
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_MM_DEVICE_ENUMERATOR,
                std::ptr::null_mut(),
                CLSCTX_ALL,
                &IID_IMM_DEVICE_ENUMERATOR,
                &mut enumerator,
            )
        };
        if hr < 0 || enumerator.is_null() {
            return None;
        }
        let mut dev: *mut c_void = std::ptr::null_mut();
        let hr = unsafe {
            let vtbl = *(enumerator as *const *const usize);
            let get_default: GetDefaultEndpointFn =
                std::mem::transmute(*vtbl.add(SLOT_ENUM_GET_DEFAULT_ENDPOINT));
            get_default(enumerator, E_CAPTURE, role, &mut dev)
        };
        unsafe { com_release(enumerator) };
        if hr < 0 || dev.is_null() {
            return None;
        }
        let id = unsafe { device_id(dev) };
        unsafe { com_release(dev) };
        id
    }

    pub fn set_default_endpoint(endpoint_id: &str, role: i32) -> Result<(), String> {
        let _com = ComInitGuard::enter();
        let wide: Vec<u16> = std::ffi::OsStr::new(endpoint_id)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut policy: *mut c_void = std::ptr::null_mut();
        let hr = unsafe {
            CoCreateInstance(
                &CLSID_POLICY_CONFIG_CLIENT,
                std::ptr::null_mut(),
                CLSCTX_ALL,
                &IID_IPOLICY_CONFIG,
                &mut policy,
            )
        };
        if hr >= 0 && !policy.is_null() {
            let res = unsafe {
                let vtbl = *(policy as *const *const usize);
                let set_def: SetDefaultEndpointFn =
                    std::mem::transmute(*vtbl.add(SLOT_POLICY_SET_DEFAULT_ENDPOINT));
                set_def(policy, wide.as_ptr(), role)
            };
            unsafe { com_release(policy) };
            if res >= 0 {
                return Ok(());
            }
            return Err(format!("IPolicyConfig::SetDefaultEndpoint falló (0x{:08X})", res as u32));
        }

        let mut policy_vista: *mut c_void = std::ptr::null_mut();
        let hr_v = unsafe {
            CoCreateInstance(
                &CLSID_POLICY_CONFIG_CLIENT,
                std::ptr::null_mut(),
                CLSCTX_ALL,
                &IID_IPOLICY_CONFIG_VISTA,
                &mut policy_vista,
            )
        };
        if hr_v < 0 || policy_vista.is_null() {
            return Err(format!(
                "CoCreateInstance PolicyConfigClient falló (0x{:08X} / 0x{:08X})",
                hr as u32, hr_v as u32
            ));
        }
        let res = unsafe {
            let vtbl = *(policy_vista as *const *const usize);
            let set_def: SetDefaultEndpointFn =
                std::mem::transmute(*vtbl.add(SLOT_POLICY_VISTA_SET_DEFAULT_ENDPOINT));
            set_def(policy_vista, wide.as_ptr(), role)
        };
        unsafe { com_release(policy_vista) };
        if res >= 0 {
            Ok(())
        } else {
            Err(format!(
                "IPolicyConfigVista::SetDefaultEndpoint falló (0x{:08X})",
                res as u32
            ))
        }
    }

    #[derive(Default)]
    struct DefaultMicRestoreState {
        active_count: usize,
        saved_defaults: Option<[Option<String>; 3]>,
    }

    static DEFAULT_MIC_RESTORE: OnceLock<Mutex<DefaultMicRestoreState>> = OnceLock::new();

    fn restore_slot() -> &'static Mutex<DefaultMicRestoreState> {
        DEFAULT_MIC_RESTORE.get_or_init(|| Mutex::new(DefaultMicRestoreState::default()))
    }

    pub struct DefaultMicGuard {
        active: bool,
    }

    impl DefaultMicGuard {
        pub fn activate_for_output(output_device_name: &str) -> (Self, Option<String>) {
            if !is_virtual_audio_cable(output_device_name) {
                return (Self { active: false }, None);
            }
            let Ok(endpoints) = enumerate_active_capture_endpoints() else {
                return (Self { active: false }, None);
            };
            let Some((target_id, friendly_name)) =
                find_paired_capture_endpoint(output_device_name, &endpoints)
            else {
                return (Self { active: false }, None);
            };
            let target_id = target_id.clone();
            let friendly_name = friendly_name.clone();

            let Ok(mut state) = restore_slot().lock() else {
                return (Self { active: false }, None);
            };
            if state.active_count == 0 {
                let prev = [
                    get_default_capture_endpoint_id(ROLES[0]),
                    get_default_capture_endpoint_id(ROLES[1]),
                    get_default_capture_endpoint_id(ROLES[2]),
                ];
                let differs = prev
                    .iter()
                    .any(|p| p.as_deref() != Some(target_id.as_str()));
                if differs {
                    state.saved_defaults = Some(prev);
                } else {
                    state.saved_defaults = None;
                }
            }

            let mut any_ok = false;
            for role in ROLES {
                if set_default_endpoint(&target_id, role).is_ok() {
                    any_ok = true;
                }
            }
            if !any_ok {
                if state.active_count == 0 {
                    state.saved_defaults = None;
                }
                return (Self { active: false }, None);
            }

            state.active_count += 1;
            (Self { active: true }, Some(friendly_name))
        }
    }

    impl Drop for DefaultMicGuard {
        fn drop(&mut self) {
            if !self.active {
                return;
            }
            if let Ok(mut state) = restore_slot().lock() {
                state.active_count = state.active_count.saturating_sub(1);
                if state.active_count == 0 {
                    if let Some(prev) = state.saved_defaults.take() {
                        for (idx, prev_id) in prev.into_iter().enumerate() {
                            if let Some(id) = prev_id {
                                let _ = set_default_endpoint(&id, ROLES[idx]);
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn restore_now_if_switched() {
        if let Ok(mut state) = restore_slot().lock() {
            state.active_count = 0;
            if let Some(prev) = state.saved_defaults.take() {
                for (idx, prev_id) in prev.into_iter().enumerate() {
                    if let Some(id) = prev_id {
                        let _ = set_default_endpoint(&id, ROLES[idx]);
                    }
                }
            }
        }
    }
}

pub fn restore_default_mic_if_switched() {
    #[cfg(windows)]
    default_mic::restore_now_if_switched();
}

#[cfg(all(windows, test))]
pub(super) fn probe_wasapi_loopback_for_test() -> Result<(), String> {
    let fmt = MicStreamFormat {
        sample_rate: 48_000,
        channels: 2,
        bits_per_sample: 16,
    };
    let mut rec = wasapi_loopback::WasapiLoopbackRecorder::open(fmt)?;
    let mut buf = Vec::new();
    let _ = rec.read_chunk(&mut buf)?;
    Ok(())
}

#[cfg(all(windows, test))]
pub(super) fn probe_default_capture_policy_for_test() -> Result<(usize, String), String> {
    let endpoints = default_mic::enumerate_active_capture_endpoints()?;
    if endpoints.is_empty() {
        return Err("No se encontraron endpoints de captura activos".into());
    }
    let current = default_mic::get_default_capture_endpoint_id(0)
        .ok_or_else(|| "No se pudo consultar el micrófono predeterminado actual".to_string())?;
    // Vuelve a aplicar el mismo endpoint actual para verificar COM/IPolicyConfig sin alterar el sistema.
    default_mic::set_default_endpoint(&current, 0)?;
    Ok((endpoints.len(), current))
}

pub fn handle_speaker_stream(
    mut stream: TcpStream,
    fmt: MicStreamFormat,
    preferred_input: Option<&str>,
    stop_flag: &AtomicBool,
) {
    #[cfg(not(windows))]
    {
        let _ = (&mut stream, fmt, preferred_input, stop_flag);
    }

    #[cfg(windows)]
    {
        enum SpeakerSource {
            Wasapi(wasapi_loopback::WasapiLoopbackRecorder),
            WaveIn(winmm::WaveInRecorder),
        }

        let explicit_pref = preferred_input.map(str::trim).filter(|s| !s.is_empty());
        let mut source = if explicit_pref.is_none() {
            match wasapi_loopback::WasapiLoopbackRecorder::open(fmt) {
                Ok(rec) => SpeakerSource::Wasapi(rec),
                Err(_) => {
                    let inputs = winmm::enumerate_inputs();
                    let chosen = pick_preferred_input_device(&inputs, None);
                    let device_id = chosen.map(|d| d.id).unwrap_or(winmm::WAVE_MAPPER);
                    let Ok(rec) = winmm::WaveInRecorder::open(device_id, fmt) else {
                        return;
                    };
                    SpeakerSource::WaveIn(rec)
                }
            }
        } else {
            let inputs = winmm::enumerate_inputs();
            let chosen = pick_preferred_input_device(&inputs, explicit_pref);
            let device_id = chosen.map(|d| d.id).unwrap_or(winmm::WAVE_MAPPER);
            let Ok(rec) = winmm::WaveInRecorder::open(device_id, fmt) else {
                return;
            };
            SpeakerSource::WaveIn(rec)
        };

        let _ = stream.set_nodelay(true);
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
        // Confirmación de 1 byte para el cliente Android (`AudioTrack` arranca solo si hubo fuente válida).
        if stream.write_all(&[1u8]).is_err() {
            return;
        }
        let _ = stream.flush();

        let silence_bytes = ((fmt.sample_rate / 50).max(256) as usize)
            * usize::from(fmt.channels)
            * usize::from(fmt.bits_per_sample / 8);
        let silence = vec![0u8; silence_bytes];
        let mut idle_since = std::time::Instant::now();
        let mut chunk = Vec::with_capacity(silence_bytes.max(4096));

        while !stop_flag.load(Ordering::Relaxed) {
            let read_res = match &mut source {
                SpeakerSource::Wasapi(rec) => rec.read_chunk(&mut chunk),
                SpeakerSource::WaveIn(rec) => rec.read_next(&mut chunk),
            };
            match read_res {
                Ok(true) => {
                    idle_since = std::time::Instant::now();
                    if stream.write_all(&chunk).is_err() {
                        break;
                    }
                }
                Ok(false) => {
                    if idle_since.elapsed() >= Duration::from_millis(40) {
                        if stream.write_all(&silence).is_err() {
                            break;
                        }
                        idle_since = std::time::Instant::now();
                    } else {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
                Err(_) => break,
            }
        }
    }
}

pub fn handle_mic_stream(
    mut stream: TcpStream,
    fmt: MicStreamFormat,
    preferred_output: Option<&str>,
    stop_flag: &AtomicBool,
) {
    #[cfg(not(windows))]
    {
        let _ = (&mut stream, fmt, preferred_output, stop_flag);
    }

    #[cfg(windows)]
    {
        let outputs = winmm::enumerate_outputs();
        let chosen = pick_preferred_output_device(&outputs, preferred_output);
        let (device_id, device_name) = match chosen {
            Some(dev) => (dev.id, dev.name),
            None => (winmm::WAVE_MAPPER, "Salida predeterminada".to_string()),
        };

        let mut player = match winmm::WaveOutPlayer::open(device_id, fmt) {
            Ok(p) => p,
            Err(err) => {
                if let Ok(mut st) = state_slot().lock() {
                    st.active = false;
                    st.last_error = Some(err);
                }
                return;
            }
        };

        let (_default_mic_guard, switched_capture_name) =
            default_mic::DefaultMicGuard::activate_for_output(&device_name);
        let reported_device_name = switched_capture_name.unwrap_or_else(|| device_name.clone());

        MIC_STOP_REQUESTED.store(false, Ordering::SeqCst);
        if let Ok(mut st) = state_slot().lock() {
            st.active = true;
            st.sample_rate = fmt.sample_rate;
            st.device_name = reported_device_name.clone();
            st.last_error = None;
        }

        // Enviar nombre real del destino de audio al teléfono (1 byte len + UTF-8).
        let name_bytes = reported_device_name.as_bytes();
        let capped = name_bytes.len().min(120);
        let mut ack = Vec::with_capacity(1 + capped);
        ack.push(capped as u8);
        ack.extend_from_slice(&name_bytes[..capped]);
        let _ = stream.write_all(&ack);
        let _ = stream.flush();

        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
        let mut buf = vec![0u8; player.chunk_bytes];
        let mut filled = 0usize;

        while !stop_flag.load(Ordering::Relaxed) && !MIC_STOP_REQUESTED.load(Ordering::Relaxed) {
            match stream.read(&mut buf[filled..]) {
                Ok(0) => break,
                Ok(n) => {
                    if MIC_STOP_REQUESTED.load(Ordering::Relaxed) {
                        break;
                    }
                    filled += n;
                    if filled >= player.chunk_bytes {
                        let aligned = filled & !1;
                        if player.write_chunk(&buf[..aligned]).is_err() {
                            break;
                        }
                        if filled > aligned {
                            buf.copy_within(aligned..filled, 0);
                            filled -= aligned;
                        } else {
                            filled = 0;
                        }
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
                    continue;
                }
                Err(_) => break,
            }
        }

        if let Ok(mut st) = state_slot().lock() {
            st.active = false;
            st.last_error = None;
        }
    }
}

pub fn reset_mic_state() {
    if let Ok(mut st) = state_slot().lock() {
        st.active = false;
    }
}

/// Referencia auxiliar para evitar advertencias cuando la feature de estado se consulta desde UI.
pub fn shared_state() -> Arc<Mutex<MicStreamState>> {
    Arc::new(Mutex::new(mic_stream_state()))
}
