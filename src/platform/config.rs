//! Preferencias persistentes de Synapse (tema, ventana, bandeja, autostart, IP LAN).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeFamily {
    #[default]
    Aurora,
    Classic,
}

impl ThemeFamily {
    pub fn id(self) -> &'static str {
        match self {
            ThemeFamily::Aurora => "aurora",
            ThemeFamily::Classic => "classic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SavedWindowBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub maximized: bool,
}

const WINDOW_ASPECT: f32 = 4.0 / 3.0;

pub fn tamano_inicial_4_3(
    alto_pantalla: gpui_kit::Pixels,
    area: gpui_kit::Size<gpui_kit::Pixels>,
    minimo: gpui_kit::Size<gpui_kit::Pixels>,
) -> gpui_kit::Size<gpui_kit::Pixels> {
    let alto_preferido = alto_pantalla * (2.0 / 3.0);
    let alto_minimo = minimo.height.max(minimo.width / WINDOW_ASPECT);
    let alto_maximo = area.height.min(area.width / WINDOW_ASPECT);
    let alto = alto_preferido.max(alto_minimo).min(alto_maximo);
    gpui_kit::size(
        (alto * WINDOW_ASPECT).max(minimo.width),
        alto.max(minimo.height),
    )
    .min(&area)
}

pub fn resolve_window_bounds(
    prefs: &Preferences,
    min_w: f32,
    min_h: f32,
    cx: &gpui_kit::App,
) -> (gpui_kit::WindowBounds, bool) {
    use gpui_kit::{Bounds, WindowBounds, point, px, size};
    let minimo = size(px(min_w), px(min_h));
    let default_bounds = cx.primary_display().map_or_else(
        || Bounds::centered(None, size(px(960.0_f32.max(min_w)), px(720.0_f32.max(min_h))), cx),
        |monitor| {
            let area = monitor.visible_bounds();
            let b = monitor.bounds().size;
            let tamano = tamano_inicial_4_3(b.width.min(b.height), area.size, minimo);
            Bounds::centered_at(area.center(), tamano)
        },
    );
    let Some(saved) = prefs.window_bounds else {
        return (WindowBounds::Windowed(default_bounds), true);
    };
    let w = saved.width.max(min_w);
    let h = saved.height.max(min_h);
    let restored = cx
        .displays()
        .into_iter()
        .find_map(|d| {
            let db = d.bounds();
            let dx = f32::from(db.origin.x);
            let dy = f32::from(db.origin.y);
            let dw = f32::from(db.size.width);
            let dh = f32::from(db.size.height);
            let ix0 = saved.x.max(dx);
            let iy0 = saved.y.max(dy);
            let ix1 = (saved.x + w).min(dx + dw);
            let iy1 = (saved.y + h).min(dy + dh);
            if saved.y >= dy && (ix1 - ix0) >= 120.0 && (iy1 - iy0) >= 80.0 {
                Some(Bounds {
                    origin: point(px(saved.x), px(saved.y)),
                    size: size(px(w.min(dw).max(min_w)), px(h.min(dh).max(min_h))),
                })
            } else {
                None
            }
        });

    if saved.maximized {
        (WindowBounds::Maximized(restored.unwrap_or(default_bounds)), false)
    } else {
        match restored {
            Some(bounds) => (WindowBounds::Windowed(bounds), false),
            None => (WindowBounds::Windowed(default_bounds), true),
        }
    }
}

#[cfg(windows)]
pub fn ajustar_marco_inicial(
    window: &gpui_kit::Window,
    cx: &gpui_kit::App,
    min_w: f32,
    min_h: f32,
) {
    use gpui_kit::{px, size};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    if window.is_maximized() {
        return;
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(hmonitor: isize, lpmi: *mut MonitorInfo) -> i32;
        fn GetWindowRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
        fn GetClientRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
        fn SetWindowPos(hwnd: isize, insert_after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmGetWindowAttribute(hwnd: isize, dw_attribute: u32, pv_attribute: *mut Rect, cb_attribute: u32) -> i32;
    }

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = handle.hwnd.get();
    let mut monitor = MonitorInfo {
        cb_size: std::mem::size_of::<MonitorInfo>() as u32,
        rc_monitor: Rect::default(),
        rc_work: Rect::default(),
        dw_flags: 0,
    };
    let mut exterior = Rect::default();
    let mut marco = Rect::default();
    let mut cliente = Rect::default();
    let escala = window.scale_factor();
    unsafe {
        let pantalla = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if pantalla == 0
            || GetMonitorInfoW(pantalla, &mut monitor) == 0
            || GetWindowRect(hwnd, &mut exterior) == 0
            || GetClientRect(hwnd, &mut cliente) == 0
            || DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut marco,
                std::mem::size_of::<Rect>() as u32,
            ) != 0
        {
            return;
        }
        let area = monitor.rc_work;
        let ancho_area = area.right - area.left;
        let alto_area = area.bottom - area.top;
        let ancho_marco = marco.right - marco.left;
        let alto_marco = marco.bottom - marco.top;
        let mon_w = monitor.rc_monitor.right - monitor.rc_monitor.left;
        let mon_h = monitor.rc_monitor.bottom - monitor.rc_monitor.top;
        let tamano = tamano_inicial_4_3(
            px(mon_w.min(mon_h) as f32),
            size(px(ancho_area as f32), px(alto_area as f32)),
            size(
                px(min_w) * escala + px((ancho_marco - cliente.right) as f32),
                px(min_h) * escala + px((alto_marco - cliente.bottom) as f32),
            ),
        );
        let ancho = f32::from(tamano.width).round() as i32;
        let alto = f32::from(tamano.height).round() as i32;
        let win_x = area.left + (ancho_area - ancho) / 2 + exterior.left - marco.left;
        let win_y = area.top + (alto_area - alto) / 2 + exterior.top - marco.top;
        let win_w = ancho + (exterior.right - exterior.left) - ancho_marco;
        let win_h = alto + (exterior.bottom - exterior.top) - alto_marco;
        cx.foreground_executor()
            .spawn(async move {
                let _ = SetWindowPos(
                    hwnd,
                    0,
                    win_x,
                    win_y,
                    win_w,
                    win_h,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            })
            .detach();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme_family: ThemeFamily,
    pub theme_mode: ThemeMode,
    pub minimize_to_tray: bool,
    pub lan_discovery: bool,
    pub clipboard_sync: bool,
    pub pc_ip: String,
    pub mirror: crate::features::screen::MirrorOptions,
    pub host_stream: crate::features::screen::host::HostStreamOptions,
    pub last_adb_wifi_addr: String,
    pub window_bounds: Option<SavedWindowBounds>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme_family: ThemeFamily::Aurora,
            theme_mode: ThemeMode::System,
            minimize_to_tray: true,
            lan_discovery: true,
            clipboard_sync: true,
            pc_ip: "192.168.1.121".into(),
            mirror: crate::features::screen::MirrorOptions::default(),
            host_stream: crate::features::screen::host::HostStreamOptions::default(),
            last_adb_wifi_addr: String::new(),
            window_bounds: None,
        }
    }
}

pub fn config_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("Synapse");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".config").join("synapse");
    }
    std::env::temp_dir().join("synapse")
}

fn prefs_path() -> PathBuf {
    config_dir().join("preferences.json")
}

impl Preferences {
    pub fn load() -> Self {
        let path = prefs_path();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut prefs: Self = serde_json::from_str(&raw).unwrap_or_default();
        // Migrar el perfil antiguo de 1280px / 8 Mbps a calidad nativa de baja latencia (24 Mbps).
        if prefs.host_stream.max_width == 1280 && prefs.host_stream.bit_rate_mbps == 8 {
            prefs.host_stream.max_width = 0;
            prefs.host_stream.bit_rate_mbps = 24;
            let _ = prefs.save();
        }
        prefs
    }

    pub fn save(&self) -> Result<(), String> {
        let path = prefs_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, body).map_err(|e| e.to_string())
    }
}
