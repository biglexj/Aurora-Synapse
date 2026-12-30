//! Servicio de Windows opcional (`SynapsePreLogin`) para habilitar el monitor PC → Teléfono
//! **antes de iniciar sesión** (pantalla de bloqueo / login de Windows `WinSta0\Winlogon`),
//! tanto por **USB (`adb reverse`)** como por **Wi-Fi LAN (TCP `49297` + UDP `49289`)**.
//!
//! Arquitectura:
//! - `--prelogin-service`: punto de entrada Win32 SCM (`LocalSystem`) en Session 0. Supervisa
//!   el mutex `Global\BiglexSynapseSingleInstance` de la app de escritorio; mientras ningún
//!   usuario ha iniciado sesión (o la app de escritorio no está activa), lanza
//!   `synapse.exe --prelogin-host` dentro de la sesión de consola activa (`WTSGetActiveConsoleSessionId`)
//!   con token `SYSTEM` en `winsta0\winlogon`.
//! - `--prelogin-host`: proceso ligero sin ventana en la sesión de consola activa. Carga rutas
//!   guardadas en `C:\ProgramData\Biglex\Synapse\prelogin.json` (incluyendo `ANDROID_USER_HOME`
//!   con la clave `adbkey` ya autorizada por el usuario para que USB funcione antes del login),
//!   levanta el receptor TCP `49297` + beacon UDP `49289` + `adb reverse` automático, y cede el
//!   puerto inmediatamente cuando la app de escritorio del usuario arranca tras desbloquear Windows.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

pub const PRELOGIN_SERVICE_NAME: &str = "SynapsePreLogin";
pub const PRELOGIN_CONFIG_PATH: &str = r"C:\ProgramData\Biglex\Synapse\prelogin.json";
pub const DESKTOP_SINGLE_INSTANCE_MUTEX: &str = "Global\\BiglexSynapseSingleInstance";

static PRELOGIN_HOST_MODE: AtomicBool = AtomicBool::new(false);

pub fn is_prelogin_host_mode() -> bool {
    PRELOGIN_HOST_MODE.load(Ordering::Relaxed)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PreLoginConfig {
    pub ffmpeg_path: Option<String>,
    pub adb_path: Option<String>,
    pub android_user_home: Option<String>,
    pub fps: Option<u16>,
    pub bit_rate_mbps: Option<u16>,
}

pub fn load_prelogin_config() -> PreLoginConfig {
    let path = PathBuf::from(PRELOGIN_CONFIG_PATH);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| {
            let trimmed = raw.trim_start_matches('\u{feff}');
            serde_json::from_str::<PreLoginConfig>(trimmed).ok()
        })
        .unwrap_or_default()
}

/// Comprueba si el servicio `SynapsePreLogin` está registrado en Windows (sin abrir subprocesos).
pub fn is_service_installed() -> bool {
    #[cfg(windows)]
    {
        win_svc::is_service_registered()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Vincula el hilo actual al escritorio de entrada activo de Windows (`Winlogon` en pantalla de
/// bloqueo o `Default` tras iniciar sesión) cuando Synapse opera en modo `--prelogin-host`.
pub fn attach_thread_to_active_input_desktop() {
    #[cfg(windows)]
    if is_prelogin_host_mode() {
        win_svc::switch_thread_to_input_desktop();
    }
}

/// Ejecuta el despachador SCM de Windows para `--prelogin-service`.
pub fn run_service_dispatcher() -> Result<(), String> {
    #[cfg(windows)]
    {
        win_svc::run_service_dispatcher()
    }
    #[cfg(not(windows))]
    {
        Err("El servicio pre-inicio de sesión solo está disponible en Windows.".into())
    }
}

/// Ejecuta el host de monitor headless en la sesión de consola activa (`--prelogin-host`).
pub fn run_prelogin_host() {
    PRELOGIN_HOST_MODE.store(true, Ordering::SeqCst);
    attach_thread_to_active_input_desktop();

    let cfg = load_prelogin_config();
    if let Some(ff) = cfg.ffmpeg_path.as_deref().filter(|s| !s.trim().is_empty()) {
        unsafe {
            std::env::set_var("SYNAPSE_FFMPEG_PATH", ff);
        }
    }
    if let Some(adb) = cfg.adb_path.as_deref().filter(|s| !s.trim().is_empty()) {
        unsafe {
            std::env::set_var("SYNAPSE_ADB_PATH", adb);
        }
    }
    if let Some(home) = cfg
        .android_user_home
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        // Reutiliza la carpeta `.android` del usuario (donde vive `adbkey`) para que
        // `adb reverse` por USB funcione sin pedir nueva autorización antes del login.
        unsafe {
            std::env::set_var("ANDROID_USER_HOME", home);
            std::env::set_var("ANDROID_SDK_HOME", home);
            if let Some(parent) = PathBuf::from(home).parent() {
                std::env::set_var("USERPROFILE", parent);
                std::env::set_var("HOME", parent);
            }
        }
    }

    // Difusión LAN UDP (puerto 49289) para descubrimiento automático Wi-Fi antes de iniciar sesión.
    crate::features::mcp::devices::start_broadcaster();

    let mut opts = crate::features::screen::host::HostStreamOptions::default();
    if let Some(fps) = cfg.fps {
        opts.fps = fps.clamp(15, 120);
    }
    if let Some(br) = cfg.bit_rate_mbps {
        opts.bit_rate_mbps = br.clamp(4, 50);
    }

    std::thread::spawn(move || {
        attach_thread_to_active_input_desktop();
        crate::features::screen::host::start_default_on_boot(opts);
    });

    // Ceder el puerto 49297 en cuanto el usuario inicie sesión y arranque Synapse de escritorio.
    loop {
        std::thread::sleep(std::time::Duration::from_millis(250));
        if is_desktop_instance_running() {
            let (_, adb_opt) = crate::features::screen::adb::detect_host_binaries();
            crate::features::screen::host::stop_host_stream(adb_opt.as_deref());
            break;
        }
    }
}

pub fn is_desktop_instance_running() -> bool {
    #[cfg(windows)]
    {
        win_svc::mutex_exists(DESKTOP_SINGLE_INSTANCE_MUTEX)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
mod win_svc {
    use super::{DESKTOP_SINGLE_INSTANCE_MUTEX, PRELOGIN_SERVICE_NAME};
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    const SERVICE_WIN32_OWN_PROCESS: u32 = 0x0000_0010;
    const SERVICE_START_PENDING: u32 = 0x0000_0002;
    const SERVICE_STOP_PENDING: u32 = 0x0000_0003;
    const SERVICE_RUNNING: u32 = 0x0000_0004;
    const SERVICE_STOPPED: u32 = 0x0000_0001;
    const SERVICE_ACCEPT_STOP: u32 = 0x0000_0001;
    const SERVICE_ACCEPT_SHUTDOWN: u32 = 0x0000_0004;
    const SERVICE_CONTROL_STOP: u32 = 0x0000_0001;
    const SERVICE_CONTROL_SHUTDOWN: u32 = 0x0000_0005;

    const SC_MANAGER_CONNECT: u32 = 0x0001;
    const SERVICE_QUERY_STATUS: u32 = 0x0004;

    const SYNCHRONIZE: u32 = 0x0010_0000;
    const TOKEN_ALL_ACCESS: u32 = 0x000F_01FF;
    const SECURITY_IMPERSONATION: u32 = 2;
    const TOKEN_PRIMARY: u32 = 1;
    const TOKEN_SESSION_ID: u32 = 12;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const STILL_ACTIVE: u32 = 259;
    const DESKTOP_ACCESS_ALL: u32 = 0x000F_01FF;

    #[repr(C)]
    struct ServiceTableEntryW {
        lp_service_name: *mut u16,
        lp_service_proc: Option<unsafe extern "system" fn(u32, *mut *mut u16)>,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct ServiceStatus {
        dw_service_type: u32,
        dw_current_state: u32,
        dw_controls_accepted: u32,
        dw_win32_exit_code: u32,
        dw_service_specific_exit_code: u32,
        dw_check_point: u32,
        dw_wait_hint: u32,
    }

    #[repr(C)]
    struct StartupInfoW {
        cb: u32,
        lp_reserved: *mut u16,
        lp_desktop: *mut u16,
        lp_title: *mut u16,
        dw_x: u32,
        dw_y: u32,
        dw_x_size: u32,
        dw_y_size: u32,
        dw_x_count_chars: u32,
        dw_y_count_chars: u32,
        dw_fill_attribute: u32,
        dw_flags: u32,
        w_show_window: u16,
        cb_reserved2: u16,
        lp_reserved2: *mut u8,
        h_std_input: *mut c_void,
        h_std_output: *mut c_void,
        h_std_error: *mut c_void,
    }

    #[repr(C)]
    struct ProcessInformation {
        h_process: *mut c_void,
        h_thread: *mut c_void,
        dw_process_id: u32,
        dw_thread_id: u32,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn StartServiceCtrlDispatcherW(lp_service_start_table: *const ServiceTableEntryW) -> i32;
        fn RegisterServiceCtrlHandlerExW(
            lp_service_name: *const u16,
            lp_handler_proc: unsafe extern "system" fn(u32, u32, *mut c_void, *mut c_void) -> u32,
            lp_context: *mut c_void,
        ) -> *mut c_void;
        fn SetServiceStatus(h_service_status: *mut c_void, lp_service_status: *const ServiceStatus)
            -> i32;
        fn OpenSCManagerW(
            lp_machine_name: *const u16,
            lp_database_name: *const u16,
            dw_desired_access: u32,
        ) -> *mut c_void;
        fn OpenServiceW(
            h_sc_manager: *mut c_void,
            lp_service_name: *const u16,
            dw_desired_access: u32,
        ) -> *mut c_void;
        fn CloseServiceHandle(h_sc_object: *mut c_void) -> i32;
        fn OpenProcessToken(
            process_handle: *mut c_void,
            desired_access: u32,
            token_handle: *mut *mut c_void,
        ) -> i32;
        fn DuplicateTokenEx(
            h_existing_token: *mut c_void,
            dw_desired_access: u32,
            lp_token_attributes: *const c_void,
            impersonation_level: u32,
            token_type: u32,
            ph_new_token: *mut *mut c_void,
        ) -> i32;
        fn SetTokenInformation(
            token_handle: *mut c_void,
            token_information_class: u32,
            token_information: *const c_void,
            token_information_length: u32,
        ) -> i32;
        fn CreateProcessAsUserW(
            h_token: *mut c_void,
            lp_application_name: *const u16,
            lp_command_line: *mut u16,
            lp_process_attributes: *const c_void,
            lp_thread_attributes: *const c_void,
            b_inherit_handles: i32,
            dw_creation_flags: u32,
            lp_environment: *const c_void,
            lp_current_directory: *const u16,
            lp_startup_info: *const StartupInfoW,
            lp_process_information: *mut ProcessInformation,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn WTSGetActiveConsoleSessionId() -> u32;
        fn OpenMutexW(dw_desired_access: u32, b_inherit_handle: i32, lp_name: *const u16)
            -> *mut c_void;
        fn GetExitCodeProcess(h_process: *mut c_void, lp_exit_code: *mut u32) -> i32;
        fn TerminateProcess(h_process: *mut c_void, u_exit_code: u32) -> i32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenInputDesktop(dw_flags: u32, f_inherit: i32, dw_desired_access: u32) -> *mut c_void;
        fn SetThreadDesktop(h_desktop: *mut c_void) -> i32;
        fn CloseDesktop(h_desktop: *mut c_void) -> i32;
    }

    static SERVICE_STOP: AtomicBool = AtomicBool::new(false);
    static STATUS_HANDLE: AtomicUsize = AtomicUsize::new(0);

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn is_service_registered() -> bool {
        let name = wide(PRELOGIN_SERVICE_NAME);
        unsafe {
            let scm = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
            if scm.is_null() {
                return false;
            }
            let svc = OpenServiceW(scm, name.as_ptr(), SERVICE_QUERY_STATUS);
            let exists = !svc.is_null();
            if exists {
                CloseServiceHandle(svc);
            }
            CloseServiceHandle(scm);
            exists
        }
    }

    pub fn mutex_exists(name: &str) -> bool {
        let w = wide(name);
        unsafe {
            let h = OpenMutexW(SYNCHRONIZE, 0, w.as_ptr());
            if !h.is_null() {
                CloseHandle(h);
                true
            } else {
                false
            }
        }
    }

    pub fn switch_thread_to_input_desktop() {
        unsafe {
            let hdesk = OpenInputDesktop(0, 0, DESKTOP_ACCESS_ALL);
            if !hdesk.is_null() {
                let _ = SetThreadDesktop(hdesk);
                CloseDesktop(hdesk);
            }
        }
    }

    fn report_status(state: u32, controls: u32, wait_hint: u32) {
        let handle = STATUS_HANDLE.load(Ordering::SeqCst) as *mut c_void;
        if handle.is_null() {
            return;
        }
        let status = ServiceStatus {
            dw_service_type: SERVICE_WIN32_OWN_PROCESS,
            dw_current_state: state,
            dw_controls_accepted: controls,
            dw_win32_exit_code: 0,
            dw_service_specific_exit_code: 0,
            dw_check_point: 0,
            dw_wait_hint: wait_hint,
        };
        unsafe {
            SetServiceStatus(handle, &status);
        }
    }

    unsafe extern "system" fn ctrl_handler(
        control: u32,
        _event_type: u32,
        _event_data: *mut c_void,
        _context: *mut c_void,
    ) -> u32 {
        match control {
            SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
                SERVICE_STOP.store(true, Ordering::SeqCst);
                report_status(SERVICE_STOP_PENDING, 0, 5000);
                0
            }
            _ => 0,
        }
    }

    fn spawn_host_in_session(session_id: u32) -> Option<*mut c_void> {
        let exe = std::env::current_exe().ok()?;
        let mut cmd = wide(&format!("\"{}\" --prelogin-host", exe.to_string_lossy()));
        let mut desktop = wide(r"winsta0\winlogon");
        let work_dir = exe.parent().map(|p| wide(&p.to_string_lossy()));

        unsafe {
            let mut proc_token: *mut c_void = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut proc_token) == 0 {
                return None;
            }
            let mut dup_token: *mut c_void = std::ptr::null_mut();
            let dup_ok = DuplicateTokenEx(
                proc_token,
                TOKEN_ALL_ACCESS,
                std::ptr::null(),
                SECURITY_IMPERSONATION,
                TOKEN_PRIMARY,
                &mut dup_token,
            );
            CloseHandle(proc_token);
            if dup_ok == 0 || dup_token.is_null() {
                return None;
            }

            let set_ok = SetTokenInformation(
                dup_token,
                TOKEN_SESSION_ID,
                (&session_id as *const u32).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );
            if set_ok == 0 {
                CloseHandle(dup_token);
                return None;
            }

            let mut si: StartupInfoW = std::mem::zeroed();
            si.cb = std::mem::size_of::<StartupInfoW>() as u32;
            si.lp_desktop = desktop.as_mut_ptr();
            let mut pi: ProcessInformation = std::mem::zeroed();

            let created = CreateProcessAsUserW(
                dup_token,
                std::ptr::null(),
                cmd.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                CREATE_NO_WINDOW,
                std::ptr::null(),
                work_dir
                    .as_ref()
                    .map(|w| w.as_ptr())
                    .unwrap_or(std::ptr::null()),
                &si,
                &mut pi,
            );
            CloseHandle(dup_token);
            if created == 0 {
                return None;
            }
            if !pi.h_thread.is_null() {
                CloseHandle(pi.h_thread);
            }
            Some(pi.h_process)
        }
    }

    fn is_process_alive(handle: *mut c_void) -> bool {
        if handle.is_null() {
            return false;
        }
        let mut code: u32 = 0;
        unsafe { GetExitCodeProcess(handle, &mut code) != 0 && code == STILL_ACTIVE }
    }

    unsafe extern "system" fn service_main(_argc: u32, _argv: *mut *mut u16) {
        let name = wide(PRELOGIN_SERVICE_NAME);
        let handle = unsafe {
            RegisterServiceCtrlHandlerExW(name.as_ptr(), ctrl_handler, std::ptr::null_mut())
        };
        if handle.is_null() {
            return;
        }
        STATUS_HANDLE.store(handle as usize, Ordering::SeqCst);
        report_status(SERVICE_START_PENDING, 0, 3000);
        SERVICE_STOP.store(false, Ordering::SeqCst);
        report_status(
            SERVICE_RUNNING,
            SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN,
            0,
        );

        let mut child_handle: Option<*mut c_void> = None;
        let mut child_session: Option<u32> = None;

        while !SERVICE_STOP.load(Ordering::Relaxed) {
            if let Some(h) = child_handle {
                if !is_process_alive(h) {
                    unsafe { CloseHandle(h) };
                    child_handle = None;
                    child_session = None;
                }
            }

            let desktop_active = mutex_exists(DESKTOP_SINGLE_INSTANCE_MUTEX);
            let active_session = unsafe { WTSGetActiveConsoleSessionId() };

            if desktop_active {
                // La app de escritorio del usuario ya está corriendo: no interferir.
                if let Some(h) = child_handle.take() {
                    // Damos un margen para que el host salga limpio al detectar el mutex.
                    std::thread::sleep(std::time::Duration::from_millis(600));
                    if is_process_alive(h) {
                        unsafe { TerminateProcess(h, 0) };
                    }
                    unsafe { CloseHandle(h) };
                    child_session = None;
                }
            } else if active_session != 0xFFFF_FFFF {
                let need_spawn = match child_session {
                    Some(prev) if prev == active_session && child_handle.is_some() => false,
                    _ => true,
                };
                if need_spawn {
                    if let Some(h) = child_handle.take() {
                        unsafe {
                            TerminateProcess(h, 0);
                            CloseHandle(h);
                        }
                    }
                    if let Some(h) = spawn_host_in_session(active_session) {
                        child_handle = Some(h);
                        child_session = Some(active_session);
                    }
                }
            }

            std::thread::sleep(std::time::Duration::from_millis(800));
        }

        if let Some(h) = child_handle.take() {
            unsafe {
                TerminateProcess(h, 0);
                CloseHandle(h);
            }
        }
        report_status(SERVICE_STOPPED, 0, 0);
    }

    pub fn run_service_dispatcher() -> Result<(), String> {
        let mut name = wide(PRELOGIN_SERVICE_NAME);
        let table = [
            ServiceTableEntryW {
                lp_service_name: name.as_mut_ptr(),
                lp_service_proc: Some(service_main),
            },
            ServiceTableEntryW {
                lp_service_name: std::ptr::null_mut(),
                lp_service_proc: None,
            },
        ];
        let ok = unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) };
        if ok == 0 {
            Err("StartServiceCtrlDispatcherW falló (este modo debe ejecutarse como servicio de Windows).".into())
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prelogin_config_parses_with_optional_utf8_bom() {
        let raw = "\u{feff}{\"ffmpeg_path\":\"C:/ffmpeg.exe\",\"adb_path\":\"C:/adb.exe\",\"android_user_home\":\"C:/Users/u/.android\",\"fps\":60}";
        let parsed: PreLoginConfig =
            serde_json::from_str(raw.trim_start_matches('\u{feff}')).expect("valid config");
        assert_eq!(parsed.ffmpeg_path.as_deref(), Some("C:/ffmpeg.exe"));
        assert_eq!(parsed.adb_path.as_deref(), Some("C:/adb.exe"));
        assert_eq!(parsed.android_user_home.as_deref(), Some("C:/Users/u/.android"));
        assert_eq!(parsed.fps, Some(60));
    }
}
