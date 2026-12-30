//! Reflejo y control de pantalla Android (USB y Wi-Fi) mediante ADB y `scrcpy`,
//! más servidor PC → Teléfono (DXGI + H.264) sobre TCP `49297`.

pub mod adb;
pub mod clipboard;
pub mod host;
pub mod mic;
pub mod photos;
pub mod scrcpy;
pub mod webcam;

#[cfg(test)]
mod tests;

pub use adb::detect_toolchain;
pub use scrcpy::{active_sessions, start_mirror, stop_all_mirrors, stop_mirror};

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransportKind {
    Usb,
    Wifi,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdbDeviceState {
    Device,
    Unauthorized,
    Offline,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbDevice {
    pub serial: String,
    pub state: AdbDeviceState,
    pub transport: TransportKind,
    pub model: Option<String>,
    pub product: Option<String>,
    pub device: Option<String>,
    pub transport_id: Option<String>,
}

impl AdbDevice {
    pub fn display_name(&self) -> String {
        match self.model.as_deref().map(str::trim) {
            Some(model) if !model.is_empty() => model.replace('_', " "),
            _ => self.serial.clone(),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.state == AdbDeviceState::Device
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScreenToolchain {
    pub adb_path: Option<PathBuf>,
    pub scrcpy_path: Option<PathBuf>,
    pub scrcpy_version: Option<String>,
    pub ffmpeg_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MirrorOptions {
    pub max_size: u16,
    pub max_fps: u16,
    pub bit_rate_mbps: u16,
    pub audio: bool,
    pub turn_screen_off: bool,
    pub stay_awake: bool,
    pub always_on_top: bool,
    pub read_only: bool,
}

impl Default for MirrorOptions {
    fn default() -> Self {
        Self {
            max_size: 1600,
            max_fps: 60,
            bit_rate_mbps: 12,
            audio: true,
            turn_screen_off: false,
            stay_awake: true,
            always_on_top: false,
            read_only: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveMirrorSession {
    pub serial: String,
    pub device_label: String,
    pub transport: TransportKind,
    pub pid: u32,
}
