//! Integración de escritorio: apertura de URL/URI, instancia única, registro
//! de autostart, icono de ventana y bandeja del sistema en Windows.

use gpui_kit::{AnyWindowHandle, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub fn open_url_or_uri(target: &str) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("Destino vacío".into());
    }
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let wide_op: Vec<u16> = OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let wide_file: Vec<u16> = OsStr::new(trimmed)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        // ShellExecuteW abre URLs y esquemas URI registrados sin pasar por cmd.exe.
        let code = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                wide_op.as_ptr(),
                wide_file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        } as isize;
        if code <= 32 {
            return Err(format!("Error del sistema al abrir '{trimmed}' (código {code})"));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Error al abrir '{trimmed}': {e}"))
    }
}

#[cfg(windows)]
pub fn hwnd_from_window(window: &Window) -> Option<isize> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

#[cfg(not(windows))]
pub fn hwnd_from_window(_window: &Window) -> Option<isize> {
    None
}

#[cfg(windows)]
pub fn set_window_visible(hwnd: isize, visible: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };
    if hwnd == 0 {
        return;
    }
    unsafe {
        if visible {
            if IsIconic(hwnd as _) != 0 {
                ShowWindow(hwnd as _, SW_RESTORE);
            } else {
                ShowWindow(hwnd as _, SW_SHOW);
            }
            SetForegroundWindow(hwnd as _);
        } else {
            ShowWindow(hwnd as _, SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
pub fn set_window_visible(_hwnd: isize, _visible: bool) {}

#[cfg(windows)]
pub fn apply_window_icon(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, LoadImageW, SendMessageW,
        WM_SETICON,
    };
    if hwnd == 0 {
        return;
    }
    unsafe {
        // Recurso 1 incrustado por build.rs + app.rc
        let res_id = 1usize as *const u16;
        let big = LoadImageW(
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()),
            res_id,
            IMAGE_ICON,
            256,
            256,
            LR_DEFAULTSIZE | LR_SHARED,
        );
        let small = LoadImageW(
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()),
            res_id,
            IMAGE_ICON,
            32,
            32,
            LR_SHARED,
        );
        if !big.is_null() {
            SendMessageW(hwnd as _, WM_SETICON, ICON_BIG as usize, big as isize);
        }
        if !small.is_null() {
            SendMessageW(hwnd as _, WM_SETICON, ICON_SMALL as usize, small as isize);
        } else if !big.is_null() {
            SendMessageW(hwnd as _, WM_SETICON, ICON_SMALL as usize, big as isize);
        }
    }
}

#[cfg(not(windows))]
pub fn apply_window_icon(_hwnd: isize) {}

/// Mantiene el bloqueo de instancia única en Windows y activa la ventana existente si ya corre.
#[cfg(windows)]
pub struct SingleInstanceGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(windows)]
pub fn acquire_single_instance(window_title: &str) -> Option<SingleInstanceGuard> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };

    let name: Vec<u16> = OsStr::new("Global\\BiglexSynapseSingleInstance")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if !handle.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        let title_wide: Vec<u16> = OsStr::new(window_title)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let existing = FindWindowW(std::ptr::null(), title_wide.as_ptr());
            if !existing.is_null() {
                ShowWindow(existing, SW_SHOW);
                ShowWindow(existing, SW_RESTORE);
                SetForegroundWindow(existing);
            }
            windows_sys::Win32::Foundation::CloseHandle(handle);
        }
        return None;
    }
    Some(SingleInstanceGuard { handle })
}

pub fn get_autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("reg")
            .args([
                "query",
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                "/v",
                "Synapse",
            ])
            .creation_flags(0x0800_0000)
            .output();
        matches!(output, Ok(out) if out.status.success())
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn cleanup_legacy_autostart() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("reg")
            .args([
                "delete",
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                "/v",
                "Aurora Synapse",
                "/f",
            ])
            .creation_flags(0x0800_0000)
            .output();
    }
}

pub fn set_autostart_enabled(enable: bool) -> Result<bool, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cleanup_legacy_autostart();
        if enable {
            let exe = resolve_autostart_exe()?;
            let cmd_val = format!("\"{}\" --autostart", exe.to_string_lossy());
            let status = std::process::Command::new("reg")
                .args([
                    "add",
                    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                    "/v",
                    "Synapse",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &cmd_val,
                    "/f",
                ])
                .creation_flags(0x0800_0000)
                .status()
                .map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("No se pudo registrar el inicio automático en Windows".into());
            }
        } else {
            let _ = std::process::Command::new("reg")
                .args([
                    "delete",
                    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                    "/v",
                    "Synapse",
                    "/f",
                ])
                .creation_flags(0x0800_0000)
                .status();
        }
        Ok(enable)
    }
    #[cfg(not(windows))]
    {
        let _ = enable;
        Ok(false)
    }
}

#[cfg(windows)]
fn resolve_autostart_exe() -> Result<std::path::PathBuf, String> {
    if let Ok(current) = std::env::current_exe() {
        let lower = current.to_string_lossy().to_ascii_lowercase();
        if lower.contains("\\appdata\\local\\programs\\") && lower.ends_with("\\synapse.exe") {
            return Ok(current);
        }
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let candidates = [
            std::path::PathBuf::from(&local_app_data)
                .join("Programs")
                .join("Aurora Synapse")
                .join("synapse.exe"),
            std::path::PathBuf::from(&local_app_data)
                .join("Programs")
                .join("Synapse")
                .join("synapse.exe"),
        ];
        if let Some(found) = candidates.into_iter().find(|p| p.exists()) {
            return Ok(found);
        }
    }
    std::env::current_exe().map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    OpenSettings,
    Quit,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub struct TrayHandle {
    _tray: tray_icon::TrayIcon,
    pub show_id: tray_icon::menu::MenuId,
    pub settings_id: tray_icon::menu::MenuId,
    pub quit_id: tray_icon::menu::MenuId,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn create_tray(is_dev: bool, icon_bytes: &[u8]) -> Result<TrayHandle, String> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIconBuilder};

    let decoded = image::load_from_memory(icon_bytes)
        .map_err(|e| format!("No se pudo decodificar el icono de bandeja: {e}"))?
        .to_rgba8();
    let (width, height) = decoded.dimensions();
    let icon = Icon::from_rgba(decoded.into_raw(), width, height)
        .map_err(|e| format!("Icono de bandeja inválido: {e}"))?;

    let show_item = MenuItem::new("Abrir Synapse", true, None);
    let settings_item = MenuItem::new("Ajustes", true, None);
    let separator = PredefinedMenuItem::separator();
    let quit_item = MenuItem::new("Salir de Synapse", true, None);

    let show_id = show_item.id().clone();
    let settings_id = settings_item.id().clone();
    let quit_id = quit_item.id().clone();

    let menu = Menu::new();
    menu.append_items(&[&show_item, &settings_item, &separator, &quit_item])
        .map_err(|e| format!("No se pudo construir el menú de bandeja: {e}"))?;

    let tooltip = if is_dev {
        "Synapse (Dev) · Orquestador universal"
    } else {
        "Synapse · Orquestador universal"
    };

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(tooltip)
        .with_icon(icon)
        .with_menu_on_left_click(false)
        .build()
        .map_err(|e| format!("No se pudo registrar el icono en la bandeja: {e}"))?;

    Ok(TrayHandle {
        _tray: tray,
        show_id,
        settings_id,
        quit_id,
    })
}

pub fn poll_tray_action(handle: &TrayHandle) -> Option<TrayAction> {
    use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent, menu::MenuEvent};

    while let Ok(event) = MenuEvent::receiver().try_recv() {
        if event.id == handle.show_id {
            return Some(TrayAction::Show);
        }
        if event.id == handle.settings_id {
            return Some(TrayAction::OpenSettings);
        }
        if event.id == handle.quit_id {
            return Some(TrayAction::Quit);
        }
    }

    while let Ok(event) = TrayIconEvent::receiver().try_recv() {
        match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => return Some(TrayAction::Show),
            _ => {}
        }
    }

    None
}

pub fn save_window_bounds(prefs: &mut crate::platform::config::Preferences, window: &Window) {
    let maximized = window.is_maximized();
    if maximized {
        if let Some(ref mut existing) = prefs.window_bounds {
            existing.maximized = true;
        } else {
            prefs.window_bounds = Some(crate::platform::config::SavedWindowBounds {
                x: 0.0,
                y: 0.0,
                width: 960.0,
                height: 720.0,
                maximized: true,
            });
        }
    } else {
        let b = window.bounds();
        prefs.window_bounds = Some(crate::platform::config::SavedWindowBounds {
            x: f32::from(b.origin.x),
            y: f32::from(b.origin.y),
            width: f32::from(b.size.width).max(480.0),
            height: f32::from(b.size.height).max(520.0),
            maximized: false,
        });
    }
    let _ = prefs.save();
}

pub fn focus_gpui_window(handle: AnyWindowHandle, hwnd: isize, cx: &mut gpui_kit::App) {
    set_window_visible(hwnd, true);
    let _ = handle.update(cx, |_, window, _| {
        window.activate_window();
    });
}
