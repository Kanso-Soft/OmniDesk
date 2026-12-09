// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[allow(dead_code)]
mod alt_tab;
mod companion;
mod desktop_manager;
mod i18n;
mod input_worker;
mod input_worker_host;
mod startup_gate;
mod taskbar_lang;
mod tray_ram_trim;
mod volume_osd;
mod window_geom;
mod session_manager;
mod sandbox_manager;

use desktop_manager::{AppSettings, DesktopInfo};
use tauri::command;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Emitter;
use tauri::Manager;
use tauri::WindowEvent;
use window_vibrancy::apply_mica;
use windows::core::{w, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub fn execute_elevated_audio_repair() {
    unsafe {
        let op = w!("runas");
        let file = w!("powershell.exe");
        let params = w!("-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command \"Restart-Service AudioEndpointBuilder, Audiosrv -Force; Stop-Process -Name explorer -Force; Start-Sleep -Milliseconds 600; if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }\"");
        let _ = ShellExecuteW(
            None,
            op,
            file,
            params,
            PCWSTR::null(),
            SW_HIDE,
        );
        let params_user = w!("-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command \"Stop-Process -Name explorer -Force; Start-Sleep -Milliseconds 600; if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }\"");
        let _ = ShellExecuteW(
            None,
            PCWSTR::null(),
            file,
            params_user,
            PCWSTR::null(),
            SW_HIDE,
        );
    }
}

#[command]
fn repair_audio_and_exit(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        window_geom::save_current(&w);
    }
    desktop_manager::cleanup_all_desktops_and_revert_system();
    execute_elevated_audio_repair();
    app.exit(0);
}

#[command]
fn save_desktop_session(desktop_id: u32) -> Result<usize, String> {
    session_manager::save_desktop_session(desktop_id)
}

#[command]
fn restore_desktop_session(desktop_id: u32) -> Result<usize, String> {
    session_manager::restore_desktop_session(desktop_id)
}

#[command]
fn get_desktop_sessions() -> std::collections::HashMap<u32, session_manager::SessionSummary> {
    session_manager::get_desktop_sessions_summary()
}

#[command]
fn clear_desktop_session(desktop_id: u32) -> Result<(), String> {
    session_manager::clear_desktop_session(desktop_id)
}

#[command]
fn get_desktops() -> Vec<DesktopInfo> {
    desktop_manager::get_desktops()
}

static RETURN_DESKTOP_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[command]
fn switch_to_desktop(id: u32) -> Result<(), String> {
    RETURN_DESKTOP_ID.store(0, std::sync::atomic::Ordering::SeqCst);
    desktop_manager::switch_to_desktop(id)
}

#[command]
fn create_desktop(id: u32, is_sandbox: Option<bool>, sandbox_type: Option<String>) -> Result<(), String> {
    let is_sb = is_sandbox.unwrap_or(false);
    desktop_manager::create_desktop(id, is_sb, sandbox_type.as_deref())
}

#[command]
fn wipe_sandbox(desktop_id: u32) -> Result<(), String> {
    let sb_type = desktop_manager::get_desktop_sandbox_type(desktop_id);
    if sb_type == "window" {
        return Err(i18n::err_window_sandbox_wipe(i18n::current_lang()).to_string());
    }
    sandbox_manager::wipe_desktop_sandbox(desktop_id)
}

#[command]
fn detect_native_virtual_desktops() -> bool {
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops") {
        if let Ok(bytes) = key.get_raw_value("VirtualDesktopIDs") {
            return bytes.bytes.len() > 16;
        }
    }
    false
}

#[command]
fn close_native_virtual_desktops() -> Result<bool, String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_CONTROL, VK_F4, VK_LWIN,
    };
    for _ in 0..15 {
        if !detect_native_virtual_desktops() {
            return Ok(true);
        }
        unsafe {
            keybd_event(VK_CONTROL.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            keybd_event(VK_LWIN.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            keybd_event(VK_F4.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            std::thread::sleep(std::time::Duration::from_millis(60));
            keybd_event(VK_F4.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            keybd_event(VK_LWIN.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            keybd_event(VK_CONTROL.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Ok(!detect_native_virtual_desktops())
}

#[command]
fn get_hotkey_creation_mode() -> String {
    desktop_manager::get_hotkey_creation_mode()
}

#[command]
fn set_hotkey_creation_mode(mode: String) -> Result<(), String> {
    desktop_manager::set_hotkey_creation_mode(mode);
    Ok(())
}

#[command]
fn delete_desktop(id: u32) -> Result<(), String> {
    desktop_manager::delete_desktop(id)
}

#[command]
fn get_settings() -> AppSettings {
    desktop_manager::get_settings()
}

#[command]
fn save_settings(settings: AppSettings) {
    desktop_manager::save_settings(settings);
    input_worker_host::restart();
}

struct TrayMenuHandles {
    options: MenuItem<tauri::Wry>,
    select: MenuItem<tauri::Wry>,
    exit: MenuItem<tauri::Wry>,
}

static TRAY_MENU_ITEMS: std::sync::Mutex<Option<TrayMenuHandles>> = std::sync::Mutex::new(None);

fn update_tray_menu_language(lang: i18n::Lang) {
    if let Ok(guard) = TRAY_MENU_ITEMS.lock() {
        if let Some(ref items) = *guard {
            let _ = items.options.set_text(i18n::tray_options(lang));
            let _ = items.select.set_text(i18n::tray_select_desktop(lang));
            let _ = items.exit.set_text(i18n::tray_exit(lang));
        }
    }
}

#[command]
fn get_language() -> String {
    desktop_manager::get_language()
}

#[command]
fn set_language(lang: String) -> String {
    let normalized = desktop_manager::set_language(&lang);
    update_tray_menu_language(i18n::Lang::from_code(&normalized));
    normalized
}

#[command]
fn hide_window(window: tauri::Window, app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        window_geom::save_current(&w);
    }
    let _ = window.hide();
    if let Ok(hwnd) = window.hwnd() {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                windows::Win32::Foundation::HWND(hwnd.0),
                windows::Win32::UI::WindowsAndMessaging::SW_HIDE,
            );
        }
    }
    let ret = RETURN_DESKTOP_ID.swap(0, std::sync::atomic::Ordering::SeqCst);
    if ret > 1 {
        let _ = desktop_manager::switch_to_desktop(ret);
    }
    tray_ram_trim::schedule_debounced_trim(&app);
}

#[command]
fn set_hotkeys_paused(paused: bool) {
    input_worker_host::set_hotkeys_paused(paused);
}

#[command]
fn minimize_window(window: tauri::Window, app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        window_geom::save_current(&w);
    }
    let _ = window.minimize();
}

#[command]
fn toggle_maximize_window(window: tauri::Window, app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        window_geom::save_current(&w);
    }
    if window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    } else {
        let _ = window.maximize();
    }
    if let Some(w) = app.get_webview_window("main") {
        window_geom::save_current(&w);
    }
}

#[command]
fn toggle_taskbar() -> Result<bool, String> {
    Ok(unsafe { crate::volume_osd::toggle_taskbar() })
}

#[command]
fn close_app(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        window_geom::save_current(&w);
    }
    desktop_manager::cleanup_all_desktops_and_revert_system();
    app.exit(0);
}

pub(crate) fn show_main_window(app: &tauri::AppHandle, view: Option<&str>) {
    tray_ram_trim::cancel_scheduled_trim();
    if let Some(window) = app.get_webview_window("main") {
        if window_geom::is_hidden(&window) {
            window_geom::restore_geometry(&window);
        } else {
            let _ = window.unminimize();
        }
        if window_geom::ensure_on_screen(&window) {
            let _ = window.show();
        }
        let _ = window.show();
        let _ = window.set_focus();
        if let Ok(hwnd) = window.hwnd() {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                    windows::Win32::Foundation::HWND(hwnd.0),
                    windows::Win32::UI::WindowsAndMessaging::SW_SHOW,
                );
                let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(
                    windows::Win32::Foundation::HWND(hwnd.0),
                );
            }
        }
        if let Some(v) = view {
            let _ = window.emit("navigate-view", v);
        }
    }
}

fn toggle_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if let Ok(visible) = window.is_visible() {
            if visible {
                window_geom::save_current(&window);
                let _ = window.hide();
                tray_ram_trim::schedule_debounced_trim(app);
            } else {
                show_main_window(app, Some("switcher"));
            }
        } else {
            show_main_window(app, Some("switcher"));
        }
    }
}

pub fn toggle_omnidesk_peek(app: &tauri::AppHandle) {
    let active = desktop_manager::active_desktop_id();
    if active > 1 {
        // User called peek from a secondary desktop!
        RETURN_DESKTOP_ID.store(active, std::sync::atomic::Ordering::SeqCst);
        let _ = desktop_manager::switch_to_desktop(1);
        show_main_window(app, Some("switcher"));
    } else {
        // User is currently on Desktop 1
        let ret = RETURN_DESKTOP_ID.swap(0, std::sync::atomic::Ordering::SeqCst);
        if ret > 1 {
            if let Some(w) = app.get_webview_window("main") {
                window_geom::save_current(&w);
                let _ = w.hide();
                tray_ram_trim::schedule_debounced_trim(app);
            }
            let _ = desktop_manager::switch_to_desktop(ret);
        } else {
            toggle_main_window(app);
        }
    }
}

unsafe extern "system" fn console_ctrl_handler(ctrl_type: u32) -> windows::Win32::Foundation::BOOL {
    match ctrl_type {
        0 | 1 | 2 => {
            desktop_manager::cleanup_all_desktops_and_revert_system();
            windows::Win32::Foundation::BOOL(0)
        }
        _ => windows::Win32::Foundation::BOOL(0),
    }
}

pub unsafe fn is_elevated() -> bool {
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let mut token = windows::Win32::Foundation::HANDLE::default();
    if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_ok() {
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        let _ = windows::Win32::Foundation::CloseHandle(token);
        if ok.is_ok() {
            return elevation.TokenIsElevated != 0;
        }
    }
    false
}

fn main() {
    // Input worker mode: plain Win32 child process hosting per-desktop LL hooks.
    // Dispatched before the single-instance gate and console handler — the
    // worker must not touch either.
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--input-worker") {
        let mods = args
            .get(pos + 1)
            .and_then(|s| u32::from_str_radix(s, 16).ok())
            .unwrap_or(0x3);
        let fkeys = args.get(pos + 2).map(|s| s == "1").unwrap_or(false);
        let tb_enabled = args.get(pos + 3).map(|s| s == "1").unwrap_or(true);
        let tb_mods = args
            .get(pos + 4)
            .and_then(|s| u32::from_str_radix(s, 16).ok())
            .unwrap_or(0x3);
        let tb_vk = args
            .get(pos + 5)
            .and_then(|s| u32::from_str_radix(s, 16).ok())
            .unwrap_or(0x42);
        let sm_enabled = args.get(pos + 6).map(|s| s == "1").unwrap_or(true);
        let sm_mods = args
            .get(pos + 7)
            .and_then(|s| u32::from_str_radix(s, 16).ok())
            .unwrap_or(0x3);
        let sm_vk = args
            .get(pos + 8)
            .and_then(|s| u32::from_str_radix(s, 16).ok())
            .unwrap_or(0x4F);
        let lang_code = args.get(pos + 9).map(|s| s.as_str()).unwrap_or("en");
        i18n::set_lang(i18n::Lang::from_code(lang_code));
        input_worker::run(mods, fkeys, tb_enabled, tb_mods, tb_vk, sm_enabled, sm_mods, sm_vk);
        return;
    }

    unsafe {
        let _ = windows::Win32::System::Console::SetConsoleCtrlHandler(Some(console_ctrl_handler), true);
    }
    // 1. Win32 Single-Instance Startup Gate (Mutex + PID protection, Mode 1)
    let _startup_gate = match startup_gate::StartupGate::acquire("OmniDesk", 500) {
        Some(gate) => gate,
        None => {
            // Another instance is already running! Restore and focus it, then exit cleanly
            startup_gate::focus_existing_instance();
            std::process::exit(0);
        }
    };

    // Clean up any zombie secondary explorer processes from previous abnormal terminations
    desktop_manager::cleanup_on_startup();
    desktop_manager::init_manager();
    input_worker_host::init();

    // Pre-create desktops 2-4 + explorer shells in background so the real
    // taskbar is ready before the first switch (no black-screen delay)
    std::thread::spawn(desktop_manager::prepare_all_desktops);

    let builder = tauri::Builder::default();
    let ctx = tauri::generate_context!();

    let builder = builder
        .setup(|app| {
            input_worker_host::set_app_handle(app.handle().clone());
            let icon = app.default_window_icon().cloned().or_else(|| {
                tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png")).ok()
            });

            // Tray Context Menu
            if let Some(tray_icon) = icon.clone() {
                let lang = i18n::current_lang();
                let options_i = MenuItem::with_id(app, "options", i18n::tray_options(lang), true, None::<&str>);
                let select_i = MenuItem::with_id(app, "select", i18n::tray_select_desktop(lang), true, None::<&str>);
                let sep = PredefinedMenuItem::separator(app);
                let exit_i = MenuItem::with_id(app, "exit", i18n::tray_exit(lang), true, None::<&str>);

                if let (Ok(options_i), Ok(select_i), Ok(sep), Ok(exit_i)) = (options_i, select_i, sep, exit_i) {
                    if let Ok(menu) = Menu::with_items(app, &[&options_i, &select_i, &sep, &exit_i]) {
                        *TRAY_MENU_ITEMS.lock().unwrap() = Some(TrayMenuHandles {
                            options: options_i.clone(),
                            select: select_i.clone(),
                            exit: exit_i.clone(),
                        });
                        match TrayIconBuilder::new()
                            .tooltip("OmniDesk")
                            .icon(tray_icon)
                            .menu(&menu)
                            .on_menu_event(|app, event| match event.id.as_ref() {
                                "options" => {
                                    show_main_window(app, Some("options"));
                                }
                                "select" => {
                                    show_main_window(app, Some("switcher"));
                                }
                                "exit" => {
                                    if let Some(w) = app.get_webview_window("main") {
                                        window_geom::save_current(&w);
                                    }
                                    desktop_manager::cleanup_all_desktops_and_revert_system();
                                    execute_elevated_audio_repair();
                                    app.exit(0);
                                }
                                _ => {}
                            })
                            .on_tray_icon_event(|tray, event| {
                                if let TrayIconEvent::Click {
                                    button: MouseButton::Left,
                                    button_state: MouseButtonState::Up,
                                    ..
                                } = event
                                {
                                    toggle_omnidesk_peek(tray.app_handle());
                                }
                            })
                            .build(app)
                        {
                            Ok(_) => {
                                eprintln!("[Tray] System tray icon registered successfully.");
                            }
                            Err(e) => {
                                eprintln!("[Tray] ERROR: Failed to register tray icon: {e:?}");
                            }
                        }
                    }
                }
            } else {
                eprintln!("[Tray] ERROR: No tray icon available.");
            }

            // Set window icon, restore saved geometry & mica vibrancy
            if let Some(window) = app.get_webview_window("main") {
                if let Some(w_icon) = icon {
                    let _ = window.set_icon(w_icon);
                }
                #[cfg(target_os = "windows")]
                {
                    let _ = apply_mica(&window, Some(true));
                }
                window_geom::restore_geometry(&window);
                let _ = window.show();
                let _ = window.set_focus();
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    if let Some(w) = window.app_handle().get_webview_window("main") {
                        window_geom::save_current(&w);
                    }
                    let _ = window.hide();
                    if let Ok(hwnd) = window.hwnd() {
                        unsafe {
                            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                                windows::Win32::Foundation::HWND(hwnd.0),
                                windows::Win32::UI::WindowsAndMessaging::SW_HIDE,
                            );
                        }
                    }
                    let app = window.app_handle();
                    let ret = RETURN_DESKTOP_ID.swap(0, std::sync::atomic::Ordering::SeqCst);
                    if ret > 1 {
                        let _ = desktop_manager::switch_to_desktop(ret);
                    }
                    tray_ram_trim::schedule_debounced_trim(&app);
                }
                WindowEvent::Focused(false) => {
                    if let Some(w) = window.app_handle().get_webview_window("main") {
                        window_geom::save_current(&w);
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_desktops,
            switch_to_desktop,
            create_desktop,
            delete_desktop,
            get_settings,
            save_settings,
            hide_window,
            minimize_window,
            toggle_maximize_window,
            close_app,
            repair_audio_and_exit,
            save_desktop_session,
            restore_desktop_session,
            get_desktop_sessions,
            clear_desktop_session,
            wipe_sandbox,
            get_hotkey_creation_mode,
            set_hotkey_creation_mode,
            toggle_taskbar,
            set_hotkeys_paused,
            detect_native_virtual_desktops,
            close_native_virtual_desktops,
            get_language,
            set_language,
        ]);

    let app = builder
        .build(ctx)
        .expect("error while building application");

    app.run(|_app_handle, event| match event {
        tauri::RunEvent::ExitRequested { code, api, .. } => {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        tauri::RunEvent::Exit => {
            desktop_manager::cleanup_all_desktops_and_revert_system();
        }
        _ => {}
    });
}
