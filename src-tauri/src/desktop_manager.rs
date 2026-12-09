use base64::Engine;
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::sync::Mutex;
use winreg::enums::*;
use winreg::RegKey;
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, COLORREF, HANDLE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, CreateRectRgn, CreateSolidBrush, DeleteDC, DeleteObject,
    FillRect, GetDC, GetDIBits, ReleaseDC, SelectObject, SetBrushOrgEx, SetStretchBltMode, SetWindowRgn,
    StretchBlt, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HALFTONE, HBITMAP,
    HGDIOBJ, SRCCOPY,
};
use windows::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromFile, GdipCreateHBITMAPFromBitmap, GdipDisposeImage, GdiplusStartup,
    GdiplusStartupInput, GpBitmap, Status,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, SetInformationJobObject, TerminateJobObject,
    JobObjectExtendedLimitInformation, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
};
use windows::Win32::Security::{
    InitializeSecurityDescriptor, SetSecurityDescriptorDacl,
    PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR,
};

const SECURITY_DESCRIPTOR_REVISION: u32 = 1;
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, CreateDesktopW, EnumDesktopWindows, OpenDesktopW, OpenInputDesktop, SetThreadDesktop, SwitchDesktop,
    DESKTOP_ACCESS_FLAGS, DESKTOP_CONTROL_FLAGS, HDESK,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    CreateProcessW, CreateProcessWithTokenW, GetCurrentProcessId, OpenProcess, TerminateProcess,
    LOGON_WITH_PROFILE, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION,
    PROCESS_QUERY_INFORMATION, PROCESS_TERMINATE, STARTF_USESHOWWINDOW, STARTUPINFOW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, KEYEVENTF_KEYUP, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetShellWindow, GetSystemMetrics, GetWindowThreadProcessId, PostMessageW,
    SetForegroundWindow, ShowWindow, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WM_CLOSE, WM_NULL,
};

const DESKTOP_ALL_RIGHTS: u32 = 0x01FF;

static DESKTOP_CHILD_PIDS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new()); // (desktop_id, pid)
static SECONDARY_JOB: Mutex<Option<isize>> = Mutex::new(None);

fn ensure_secondary_job() -> Option<isize> {
    let mut lock = SECONDARY_JOB.lock().unwrap();
    if let Some(j) = *lock {
        return Some(j);
    }
    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .ok()?;
        *lock = Some(job.0 as isize);
        Some(job.0 as isize)
    }
}

pub fn register_desktop_process(desktop_id: u32, pid: u32) {
    let mut lock = DESKTOP_CHILD_PIDS.lock().unwrap();
    if !lock.iter().any(|(d, p)| *d == desktop_id && *p == pid) {
        lock.push((desktop_id, pid));
    }
}

pub fn drain_desktop_processes(desktop_id: u32) -> Vec<u32> {
    let mut lock = DESKTOP_CHILD_PIDS.lock().unwrap();
    let mut matching = Vec::new();
    lock.retain(|(d, p)| {
        if *d == desktop_id {
            matching.push(*p);
            false
        } else {
            true
        }
    });
    matching
}

fn release_all_modifier_keys() {
    unsafe {
        keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_TAB.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_CONTROL.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_SHIFT.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_LWIN.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_RWIN.0 as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}

fn restore_primary_shell_focus() {
    unsafe {
        let hwnd_shell = GetShellWindow();
        if !hwnd_shell.0.is_null() {
            let _ = SetForegroundWindow(hwnd_shell);
            let _ = PostMessageW(hwnd_shell, WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopInfo {
    pub id: u32,
    pub name: String,
    pub is_created: bool,
    pub is_sandbox: bool,
    pub sandbox_type: String, // "none", "isolated", "window"
    pub is_active: bool,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub alt: bool,
    pub control: bool,
    pub shift: bool,
    pub windows: bool,
    pub use_function_keys: bool, // false: 1,2,3,4; true: F1,F2,F3,F4
    pub autostart: bool,
    pub taskbar_hotkey_enabled: bool,
    pub taskbar_hotkey_mods: u32,
    pub taskbar_hotkey_vk: u32,
    pub taskbar_hotkey_text: String,
    pub summon_hotkey_enabled: bool,
    pub summon_hotkey_mods: u32,
    pub summon_hotkey_vk: u32,
    pub summon_hotkey_text: String,
    #[serde(default)]
    pub suppress_native_vdesks_warning: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            alt: true,
            control: false,
            shift: false,
            windows: false,
            use_function_keys: false,
            autostart: false,
            taskbar_hotkey_enabled: true,
            taskbar_hotkey_mods: 0x3,
            taskbar_hotkey_vk: 0x42,
            taskbar_hotkey_text: "Ctrl + Alt + B".to_string(),
            summon_hotkey_enabled: true,
            summon_hotkey_mods: 0x3,
            summon_hotkey_vk: 0x4F, // 'O'
            summon_hotkey_text: "Ctrl + Alt + O".to_string(),
            suppress_native_vdesks_warning: false,
        }
    }
}

struct DesktopSlot {
    id: u32,
    name: String,
    hdesk: Option<isize>,
    is_created: bool,
    is_sandbox: bool,
    sandbox_type: String, // "none", "isolated", "window"
    explorer_pid: u32,
    thumbnail: Option<String>,
}

struct ManagerState {
    active_id: u32,
    slots: Vec<DesktopSlot>,
    settings: AppSettings,
    hotkey_creation_mode: String,
}

static STATE: Mutex<Option<ManagerState>> = Mutex::new(None);

pub fn restore_modern_alttab() {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Explorer", KEY_SET_VALUE) {
        let _ = key.delete_value("AltTabSettings");
    }
}

pub unsafe fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code);
        let _ = CloseHandle(h);
        if ok.is_ok() {
            return code == 0x103; // STILL_ACTIVE (259)
        }
    }
    false
}

pub fn ensure_separate_process_registry() {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced") {
        let _ = key.set_value("SeparateProcess", &1u32);
    }
}

pub fn cleanup_zombie_explorers() {
    unsafe {
        let shell_hwnd = GetShellWindow();
        let mut shell_pid = 0u32;
        if !shell_hwnd.0.is_null() {
            GetWindowThreadProcessId(shell_hwnd, Some(&mut shell_pid));
        }

        let active_shell_pids: Vec<u32> = {
            let lock = STATE.lock().unwrap();
            if let Some(st) = lock.as_ref() {
                st.slots.iter().map(|s| s.explorer_pid).filter(|p| *p != 0).collect()
            } else {
                Vec::new()
            }
        };

        let mut pid_window_counts: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();

        unsafe extern "system" fn count_wins(hwnd: HWND, lp: LPARAM) -> BOOL {
            let c = unsafe { &mut *(lp.0 as *mut std::collections::HashMap<u32, usize>) };
            let mut wpid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut wpid));
            if wpid != 0 {
                *c.entry(wpid).or_insert(0) += 1;
            }
            BOOL(1)
        }

        let desk_names: Vec<Vec<u16>> = (1..=10)
            .map(|id| {
                if id == 1 {
                    "Default\0".encode_utf16().collect()
                } else {
                    format!("Desktop_{id}\0").encode_utf16().collect()
                }
            })
            .collect();

        for name_utf16 in &desk_names {
            if let Ok(hd) = OpenDesktopW(PCWSTR(name_utf16.as_ptr()), DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ALL_RIGHTS) {
                let _ = EnumDesktopWindows(hd, Some(count_wins), LPARAM(&mut pid_window_counts as *mut _ as isize));
                let _ = CloseDesktop(hd);
            }
        }

        if let Ok(h_snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W::default();
            pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(h_snap, &mut pe).is_ok() {
                loop {
                    let name = String::from_utf16_lossy(&pe.szExeFile)
                        .trim_matches('\0')
                        .to_lowercase();
                    if name == "explorer.exe" {
                        let pid = pe.th32ProcessID;
                        if pid != 0 && pid != shell_pid && !active_shell_pids.contains(&pid) {
                            let count = pid_window_counts.get(&pid).copied().unwrap_or(0);
                            if count == 0 {
                                if let Ok(h_proc) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                                    let _ = TerminateProcess(h_proc, 1);
                                    let _ = CloseHandle(h_proc);
                                }
                            }
                        }
                    }
                    if Process32NextW(h_snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(h_snap);
        }
    }
}

pub fn cleanup_secondary_and_zombie_explorers() {
    unsafe {
        let shell_hwnd = GetShellWindow();
        let mut shell_pid = 0u32;
        if !shell_hwnd.0.is_null() {
            GetWindowThreadProcessId(shell_hwnd, Some(&mut shell_pid));
        }

        let mut default_pids: Vec<u32> = Vec::new();
        unsafe extern "system" fn collect_default(hwnd: HWND, lp: LPARAM) -> BOOL {
            let pids = unsafe { &mut *(lp.0 as *mut Vec<u32>) };
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != 0 && !pids.contains(&pid) {
                pids.push(pid);
            }
            BOOL(1)
        }

        if let Ok(h_def) = OpenDesktopW(w!("Default"), DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ALL_RIGHTS) {
            let _ = EnumDesktopWindows(h_def, Some(collect_default), LPARAM(&mut default_pids as *mut _ as isize));
            let _ = CloseDesktop(h_def);
        }

        if let Ok(h_snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut pe = PROCESSENTRY32W::default();
            pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(h_snap, &mut pe).is_ok() {
                loop {
                    let name = String::from_utf16_lossy(&pe.szExeFile)
                        .trim_matches('\0')
                        .to_lowercase();
                    if name == "explorer.exe" {
                        let pid = pe.th32ProcessID;
                        if pid != 0 && pid != shell_pid && !default_pids.contains(&pid) {
                            if let Ok(h_proc) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                                let _ = TerminateProcess(h_proc, 1);
                                let _ = CloseHandle(h_proc);
                            }
                        }
                    }
                    if Process32NextW(h_snap, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(h_snap);
        }
    }
}

pub fn cleanup_on_startup() {
    cleanup_zombie_explorers();
}

pub fn ensure_langbar_registry() {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey(r"Software\Microsoft\CTF\LangBar") {
        let _ = key.set_value("ShowStatus", &4u32); // 4 = Docked in taskbar
        let _ = key.set_value("ExtraIconsOnMinimized", &0u32);
    }
    if let Ok((key, _)) = hkcu.create_subkey(r"Control Panel\Input Method") {
        let _ = key.set_value("EnableInputIndicator", &1u32);
    }
}

fn desktops_file_path() -> Option<std::path::PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let mut path = std::path::PathBuf::from(local);
    path.push("OmniDesk");
    let _ = std::fs::create_dir_all(&path);
    path.push("desktops.json");
    Some(path)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DesktopConfigEntry {
    pub id: u32,
    #[serde(default)]
    pub is_sandbox: bool,
    #[serde(default = "default_sandbox_type")]
    pub sandbox_type: String,
}

fn default_sandbox_type() -> String {
    "none".to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DesktopsConfig {
    #[serde(default)]
    pub desktops: Vec<DesktopConfigEntry>,
    #[serde(default)]
    pub hotkey_creation_mode: String,
    #[serde(default)]
    pub created_ids: Vec<u32>,
}

pub fn load_created_desktops() -> (Vec<DesktopConfigEntry>, String) {
    if let Some(p) = desktops_file_path() {
        if let Ok(data) = std::fs::read_to_string(&p) {
            if let Ok(cfg) = serde_json::from_str::<DesktopsConfig>(&data) {
                let mut list = cfg.desktops;
                if list.is_empty() && !cfg.created_ids.is_empty() {
                    for id in cfg.created_ids {
                        list.push(DesktopConfigEntry { id, is_sandbox: false, sandbox_type: "none".to_string() });
                    }
                }
                for d in &mut list {
                    if d.is_sandbox && (d.sandbox_type.is_empty() || d.sandbox_type == "none") {
                        d.sandbox_type = "isolated".to_string();
                    }
                }
                if !list.iter().any(|d| d.id == 1) {
                    list.insert(0, DesktopConfigEntry { id: 1, is_sandbox: false, sandbox_type: "none".to_string() });
                }
                let mode = if cfg.hotkey_creation_mode.is_empty() {
                    "prompt".to_string()
                } else {
                    cfg.hotkey_creation_mode
                };
                return (list, mode);
            }
        }
    }
    (vec![DesktopConfigEntry { id: 1, is_sandbox: false, sandbox_type: "none".to_string() }], "prompt".to_string())
}

pub fn persist_created_desktops(entries: &[DesktopConfigEntry], hotkey_mode: &str) {
    if let Some(p) = desktops_file_path() {
        let cfg = DesktopsConfig {
            desktops: entries.to_vec(),
            hotkey_creation_mode: hotkey_mode.to_string(),
            created_ids: entries.iter().map(|e| e.id).collect(),
        };
        if let Ok(data) = serde_json::to_string_pretty(&cfg) {
            let _ = std::fs::write(&p, data);
        }
    }
}

pub fn is_desktop_sandbox(id: u32) -> bool {
    init_manager();
    let lock = STATE.lock().unwrap();
    lock.as_ref()
        .and_then(|s| s.slots.iter().find(|slot| slot.id == id).map(|s| s.is_sandbox))
        .unwrap_or(false)
}

pub fn get_desktop_sandbox_type(id: u32) -> String {
    init_manager();
    let lock = STATE.lock().unwrap();
    lock.as_ref()
        .and_then(|s| s.slots.iter().find(|slot| slot.id == id).map(|s| {
            if s.is_sandbox {
                if s.sandbox_type == "window" {
                    "window".to_string()
                } else {
                    "isolated".to_string()
                }
            } else {
                "none".to_string()
            }
        }))
        .unwrap_or_else(|| "none".to_string())
}

pub fn get_hotkey_creation_mode() -> String {
    init_manager();
    let lock = STATE.lock().unwrap();
    lock.as_ref().map(|s| s.hotkey_creation_mode.clone()).unwrap_or_else(|| "prompt".to_string())
}

pub fn set_hotkey_creation_mode(mode: String) {
    init_manager();
    let mut lock = STATE.lock().unwrap();
    if let Some(state) = lock.as_mut() {
        state.hotkey_creation_mode = mode;
        let entries: Vec<DesktopConfigEntry> = state.slots.iter()
            .filter(|s| s.is_created)
            .map(|s| DesktopConfigEntry {
                id: s.id,
                is_sandbox: s.is_sandbox,
                sandbox_type: s.sandbox_type.clone(),
            })
            .collect();
        persist_created_desktops(&entries, &state.hotkey_creation_mode);
    }
}

pub fn mark_desktop_created(id: u32) {
    init_manager();
    let mut lock = STATE.lock().unwrap();
    if let Some(state) = lock.as_mut() {
        if let Some(slot) = state.slots.iter_mut().find(|s| s.id == id) {
            slot.is_created = true;
        }
        let entries: Vec<DesktopConfigEntry> = state.slots.iter()
            .filter(|s| s.is_created)
            .map(|s| DesktopConfigEntry {
                id: s.id,
                is_sandbox: s.is_sandbox,
                sandbox_type: s.sandbox_type.clone(),
            })
            .collect();
        persist_created_desktops(&entries, &state.hotkey_creation_mode);
    }
}

pub fn load_language() -> crate::i18n::Lang {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey(r"Software\OmniDesk") {
        if let Ok(code) = key.get_value::<String, _>("Language") {
            return crate::i18n::Lang::from_code(&code);
        }
    }
    crate::i18n::Lang::En
}

pub fn save_language(lang: crate::i18n::Lang) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey(r"Software\OmniDesk") {
        let _ = key.set_value("Language", &lang.as_str());
    }
}

pub fn get_language() -> String {
    init_manager();
    crate::i18n::current_lang().as_str().to_string()
}

pub fn set_language(code: &str) -> String {
    init_manager();
    let lang = crate::i18n::Lang::from_code(code);
    let prev = crate::i18n::current_lang();
    crate::i18n::set_lang(lang);
    save_language(lang);
    if lang != prev {
        crate::input_worker_host::restart();
    }
    lang.as_str().to_string()
}

pub fn init_manager() {
    restore_modern_alttab();
    ensure_langbar_registry();
    ensure_separate_process_registry();
    let mut lock = STATE.lock().unwrap();
    if lock.is_none() {
        crate::i18n::set_lang(load_language());
        unsafe {
            let h_def = OpenDesktopW(w!("Default"), DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ALL_RIGHTS).ok();
            let settings = load_settings();
            let (saved_desktops, hotkey_creation_mode) = load_created_desktops();
            let mut slots = Vec::with_capacity(10);
            slots.push(DesktopSlot {
                id: 1,
                name: "Default".to_string(),
                hdesk: h_def.map(|h| h.0 as isize),
                is_created: true,
                is_sandbox: false,
                sandbox_type: "none".to_string(),
                explorer_pid: 0,
                thumbnail: None,
            });
            for id in 2..=10u32 {
                let saved_entry = saved_desktops.iter().find(|d| d.id == id);
                let is_created = saved_entry.is_some();
                let is_sandbox = saved_entry.map(|e| e.is_sandbox).unwrap_or(false);
                let sandbox_type = saved_entry
                    .map(|e| {
                        if !e.sandbox_type.is_empty() && e.sandbox_type != "none" {
                            e.sandbox_type.clone()
                        } else if e.is_sandbox {
                            "isolated".to_string()
                        } else {
                            "none".to_string()
                        }
                    })
                    .unwrap_or_else(|| "none".to_string());
                if is_created && is_sandbox && sandbox_type == "isolated" {
                    let _ = crate::sandbox_manager::ensure_desktop_sandbox(id);
                }
                slots.push(DesktopSlot {
                    id,
                    name: format!("Desktop_{id}"),
                    hdesk: None,
                    is_created,
                    is_sandbox,
                    sandbox_type,
                    explorer_pid: 0,
                    thumbnail: None,
                });
            }

            *lock = Some(ManagerState {
                active_id: 1,
                slots,
                settings,
                hotkey_creation_mode,
            });
        }
    }
}

pub fn active_desktop_id() -> u32 {
    init_manager();
    let lock = STATE.lock().unwrap();
    lock.as_ref().map(|s| s.active_id).unwrap_or(1)
}

// Pre-create secondary desktops and their explorer shells in the background so
// the real taskbar is already up before the user's first switch (no black-screen lag)
pub fn prepare_all_desktops() {
    init_manager();
    let created_ids: Vec<u32> = {
        let lock = STATE.lock().unwrap();
        if let Some(state) = lock.as_ref() {
            state.slots.iter().filter(|s| s.id > 1 && s.is_created).map(|s| s.id).collect()
        } else {
            Vec::new()
        }
    };
    for id in created_ids {
        let mut lock = STATE.lock().unwrap();
        let state = lock.as_mut().unwrap();
        if let Some(slot) = state.slots.iter_mut().find(|s| s.id == id) {
            if slot.hdesk.is_none() {
                let _ = open_or_create_slot(slot);
            }
            if let Some(hdesk) = slot.hdesk {
                ensure_desktop_shell(slot, hdesk);
            }
        }
        drop(lock);
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}

pub fn load_settings() -> AppSettings {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key_res = hkcu.open_subkey(r"Software\OmniDesk")
        .or_else(|_| hkcu.open_subkey(r"Software\VibeDesk"))
        .or_else(|_| hkcu.open_subkey(r"Software\Sysinternals\Desktops"));
    if let Ok(key) = key_res {
        let alt: u32 = key.get_value("Alt").unwrap_or(1);
        let control: u32 = key.get_value("Control").unwrap_or(0);
        let shift: u32 = key.get_value("Shift").unwrap_or(0);
        let windows_mod: u32 = key.get_value("Windows").unwrap_or(0);
        let function: u32 = key.get_value("Function").unwrap_or(0);
        let autostart: u32 = key.get_value("Autostart").unwrap_or(0);

        let tb_enabled: u32 = key.get_value("TaskbarHotkeyEnabled").unwrap_or(1);
        let tb_mods: u32 = key.get_value("TaskbarHotkeyMods").unwrap_or(0x3);
        let tb_vk: u32 = key.get_value("TaskbarHotkeyVK").unwrap_or(0x42);
        let tb_text: String = key.get_value("TaskbarHotkeyText").unwrap_or_else(|_| "Ctrl + Alt + B".to_string());

        let sm_enabled: u32 = key.get_value("SummonHotkeyEnabled").unwrap_or(1);
        let sm_mods: u32 = key.get_value("SummonHotkeyMods").unwrap_or(0x3);
        let sm_vk: u32 = key.get_value("SummonHotkeyVK").unwrap_or(0x4F);
        let sm_text: String = key.get_value("SummonHotkeyText").unwrap_or_else(|_| "Ctrl + Alt + O".to_string());

        let suppress_vdesks: u32 = key.get_value("SuppressNativeVDesksWarning").unwrap_or(0);

        return AppSettings {
            alt: alt != 0,
            control: control != 0,
            shift: shift != 0,
            windows: windows_mod != 0,
            use_function_keys: function != 0,
            autostart: autostart != 0,
            taskbar_hotkey_enabled: tb_enabled != 0,
            taskbar_hotkey_mods: tb_mods,
            taskbar_hotkey_vk: tb_vk,
            taskbar_hotkey_text: tb_text,
            summon_hotkey_enabled: sm_enabled != 0,
            summon_hotkey_mods: sm_mods,
            summon_hotkey_vk: sm_vk,
            summon_hotkey_text: sm_text,
            suppress_native_vdesks_warning: suppress_vdesks != 0,
        };
    }
    AppSettings::default()
}

pub fn save_settings(settings: AppSettings) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey(r"Software\OmniDesk") {
        let _ = key.set_value("Alt", &(if settings.alt { 1u32 } else { 0u32 }));
        let _ = key.set_value("Control", &(if settings.control { 1u32 } else { 0u32 }));
        let _ = key.set_value("Shift", &(if settings.shift { 1u32 } else { 0u32 }));
        let _ = key.set_value("Windows", &(if settings.windows { 1u32 } else { 0u32 }));
        let _ = key.set_value("Function", &(if settings.use_function_keys { 1u32 } else { 0u32 }));
        let _ = key.set_value("Autostart", &(if settings.autostart { 1u32 } else { 0u32 }));
        let _ = key.set_value("TaskbarHotkeyEnabled", &(if settings.taskbar_hotkey_enabled { 1u32 } else { 0u32 }));
        let _ = key.set_value("TaskbarHotkeyMods", &settings.taskbar_hotkey_mods);
        let _ = key.set_value("TaskbarHotkeyVK", &settings.taskbar_hotkey_vk);
        let _ = key.set_value("TaskbarHotkeyText", &settings.taskbar_hotkey_text);
        let _ = key.set_value("SummonHotkeyEnabled", &(if settings.summon_hotkey_enabled { 1u32 } else { 0u32 }));
        let _ = key.set_value("SummonHotkeyMods", &settings.summon_hotkey_mods);
        let _ = key.set_value("SummonHotkeyVK", &settings.summon_hotkey_vk);
        let _ = key.set_value("SummonHotkeyText", &settings.summon_hotkey_text);
        let _ = key.set_value("SuppressNativeVDesksWarning", &(if settings.suppress_native_vdesks_warning { 1u32 } else { 0u32 }));
    }

    // Configure Autostart in Run key
    if let Ok(run_key) = hkcu.open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", KEY_SET_VALUE) {
        if settings.autostart {
            if let Ok(exe) = std::env::current_exe() {
                let path = format!("\"{}\"", exe.to_string_lossy());
                let _ = run_key.set_value("OmniDesk", &path);
            }
        } else {
            let _ = run_key.delete_value("OmniDesk");
            let _ = run_key.delete_value("VibeDesk");
            let _ = run_key.delete_value("Desktops");
        }
    }

    {
        let mut lock = STATE.lock().unwrap();
        if let Some(st) = lock.as_mut() {
            st.settings = settings;
        }
    }

    crate::input_worker_host::restart();
}

pub fn get_settings() -> AppSettings {
    init_manager();
    let lock = STATE.lock().unwrap();
    lock.as_ref().unwrap().settings.clone()
}

pub fn get_desktops() -> Vec<DesktopInfo> {
    init_manager();

    // 1. Live refresh active desktop preview if visible
    if let Some(thumb) = capture_screen_base64() {
        let mut lock = STATE.lock().unwrap();
        if let Some(state) = lock.as_mut() {
            let active_id = state.active_id;
            if let Some(s) = state.slots.iter_mut().find(|s| s.id == active_id) {
                s.thumbnail = Some(thumb);
            }
        }
    }

    // 2. For any created desktop that has no preview yet, provide default wallpaper preview
    let default_thumb = get_wallpaper_thumbnail();
    if let Some(def) = default_thumb {
        let mut lock = STATE.lock().unwrap();
        if let Some(state) = lock.as_mut() {
            for slot in state.slots.iter_mut() {
                if slot.is_created && slot.thumbnail.is_none() {
                    slot.thumbnail = Some(def.clone());
                }
            }
        }
    }

    let lock = STATE.lock().unwrap();
    let state = lock.as_ref().unwrap();

    let lang = crate::i18n::current_lang();
    state.slots
        .iter()
        .map(|s| DesktopInfo {
            id: s.id,
            name: crate::i18n::desktop_name(lang, s.id),
            is_created: s.is_created,
            is_sandbox: s.is_sandbox,
            sandbox_type: s.sandbox_type.clone(),
            is_active: s.id == state.active_id,
            thumbnail: s.thumbnail.clone(),
        })
        .collect()
}

fn get_wallpaper_thumbnail() -> Option<String> {
    static CACHED_WALLPAPER_THUMB: Mutex<Option<String>> = Mutex::new(None);
    {
        let lock = CACHED_WALLPAPER_THUMB.lock().unwrap();
        if let Some(t) = lock.as_ref() {
            return Some(t.clone());
        }
    }

    let thumb = std::thread::spawn(|| unsafe {
        let mut token: usize = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: BOOL(0),
            SuppressExternalCodecs: BOOL(0),
        };
        if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) != Status(0) {
            return None;
        }

        let wallpaper_path = {
            let transcoded = std::env::var("APPDATA").ok().map(|a| {
                std::path::PathBuf::from(a).join(r"Microsoft\Windows\Themes\TranscodedWallpaper")
            });
            if let Some(p) = transcoded.filter(|p| p.exists()) {
                Some(p)
            } else {
                let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
                if let Ok(key) = hkcu.open_subkey(r"Control Panel\Desktop") {
                    key.get_value::<String, _>("Wallpaper").ok().map(std::path::PathBuf::from)
                } else {
                    None
                }
            }
        }?;

        let wide: Vec<u16> = wallpaper_path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let mut gp_bmp: *mut GpBitmap = std::ptr::null_mut();
        if GdipCreateBitmapFromFile(PCWSTR(wide.as_ptr()), &mut gp_bmp) != Status(0) || gp_bmp.is_null() {
            return None;
        }

        let mut hbmp_wall = HBITMAP::default();
        if GdipCreateHBITMAPFromBitmap(gp_bmp, &mut hbmp_wall, 0xFF000000) != Status(0) || hbmp_wall.is_invalid() {
            let _ = GdipDisposeImage(gp_bmp as *mut _);
            return None;
        }
        let _ = GdipDisposeImage(gp_bmp as *mut _);

        let mut bm = windows::Win32::Graphics::Gdi::BITMAP::default();
        if windows::Win32::Graphics::Gdi::GetObjectW(
            HGDIOBJ(hbmp_wall.0),
            std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut c_void),
        ) == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            let _ = DeleteObject(HGDIOBJ(hbmp_wall.0));
            return None;
        }

        let target_w = 640i32;
        let target_h = 360i32;

        let hdc_screen = GetDC(HWND(std::ptr::null_mut()));
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbmp_target = CreateCompatibleBitmap(hdc_screen, target_w, target_h);
        let old_target = SelectObject(hdc_mem, HGDIOBJ(hbmp_target.0));

        let hdc_wall = CreateCompatibleDC(hdc_screen);
        let old_wall = SelectObject(hdc_wall, HGDIOBJ(hbmp_wall.0));

        SetStretchBltMode(hdc_mem, HALFTONE);
        let _ = SetBrushOrgEx(hdc_mem, 0, 0, None);
        let _ = StretchBlt(
            hdc_mem, 0, 0, target_w, target_h - 14,
            hdc_wall, 0, 0, bm.bmWidth, bm.bmHeight,
            SRCCOPY,
        );

        // Simulated taskbar strip at bottom
        let taskbar_rect = RECT {
            left: 0,
            top: target_h - 14,
            right: target_w,
            bottom: target_h,
        };
        let tb_brush = CreateSolidBrush(COLORREF(0x001F1F24));
        FillRect(hdc_mem, &taskbar_rect, tb_brush);
        let _ = DeleteObject(HGDIOBJ(tb_brush.0));

        SelectObject(hdc_wall, old_wall);
        let _ = DeleteDC(hdc_wall);
        let _ = DeleteObject(HGDIOBJ(hbmp_wall.0));

        let row_stride = (target_w * 3 + 3) & !3;
        let image_size = (row_stride * target_h) as usize;

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: target_w,
                biHeight: target_h,
                biPlanes: 1,
                biBitCount: 24,
                biCompression: BI_RGB.0,
                biSizeImage: image_size as u32,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [windows::Win32::Graphics::Gdi::RGBQUAD::default()],
        };

        let mut pixel_bytes = vec![0u8; image_size];
        GetDIBits(
            hdc_screen,
            hbmp_target,
            0,
            target_h as u32,
            Some(pixel_bytes.as_mut_ptr() as *mut c_void),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old_target);
        let _ = DeleteObject(HGDIOBJ(hbmp_target.0));
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(HWND(std::ptr::null_mut()), hdc_screen);

        let file_header_size = 14u32;
        let info_header_size = 40u32;
        let total_file_size = file_header_size + info_header_size + (image_size as u32);

        let mut bmp_buffer = Vec::with_capacity(total_file_size as usize);
        bmp_buffer.extend_from_slice(&[0x42, 0x4D]);
        bmp_buffer.extend_from_slice(&total_file_size.to_le_bytes());
        bmp_buffer.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);
        bmp_buffer.extend_from_slice(&(file_header_size + info_header_size).to_le_bytes());

        let bih_slice = std::slice::from_raw_parts(
            &bmi.bmiHeader as *const BITMAPINFOHEADER as *const u8,
            std::mem::size_of::<BITMAPINFOHEADER>(),
        );
        bmp_buffer.extend_from_slice(bih_slice);
        bmp_buffer.extend_from_slice(&pixel_bytes);

        let b64 = base64::engine::general_purpose::STANDARD.encode(&bmp_buffer);
        Some(format!("data:image/bmp;base64,{}", b64))
    }).join().ok().flatten();

    if let Some(t) = thumb.as_ref() {
        let mut lock = CACHED_WALLPAPER_THUMB.lock().unwrap();
        *lock = Some(t.clone());
    }

    thumb
}

fn is_mostly_black(pixel_bytes: &[u8]) -> bool {
    let mut bright_pixels = 0usize;
    let total_pixels = pixel_bytes.len() / 3;
    if total_pixels == 0 {
        return true;
    }
    for chunk in pixel_bytes.chunks_exact(3) {
        let b = chunk[0];
        let g = chunk[1];
        let r = chunk[2];
        if r > 18 || g > 18 || b > 18 {
            bright_pixels += 1;
        }
    }
    // If less than 1.5% of pixels have any luminance, it's a black/unpainted transition frame
    (bright_pixels as f32 / total_pixels as f32) < 0.015
}

fn capture_screen_base64() -> Option<String> {
    // Run in a clean dedicated thread so SetThreadDesktop succeeds (SetThreadDesktop fails if thread has windows)
    std::thread::spawn(|| unsafe {
        let h_input = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(DESKTOP_ALL_RIGHTS));
        let hdesk = match h_input {
            Ok(h) => h,
            Err(_) => return None,
        };

        let ok = SetThreadDesktop(hdesk);
        if ok.is_err() {
            let _ = CloseDesktop(hdesk);
            return None;
        }

        let hdc_screen = GetDC(HWND(std::ptr::null_mut()));
        if hdc_screen.0.is_null() {
            let _ = CloseDesktop(hdesk);
            return None;
        }

        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);

        let target_w = 640i32;
        let target_h = 360i32;

        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbmp = CreateCompatibleBitmap(hdc_screen, target_w, target_h);
        let old_bmp = SelectObject(hdc_mem, HGDIOBJ(hbmp.0));

        SetStretchBltMode(hdc_mem, HALFTONE);
        let _ = SetBrushOrgEx(hdc_mem, 0, 0, None);
        let blt_res = StretchBlt(
            hdc_mem, 0, 0, target_w, target_h,
            hdc_screen, 0, 0, w, h,
            SRCCOPY,
        );

        SelectObject(hdc_mem, old_bmp);
        let _ = DeleteDC(hdc_mem);

        if !blt_res.as_bool() {
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            let _ = ReleaseDC(HWND(std::ptr::null_mut()), hdc_screen);
            let _ = CloseDesktop(hdesk);
            return None;
        }

        let row_stride = (target_w * 3 + 3) & !3;
        let image_size = (row_stride * target_h) as usize;

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: target_w,
                biHeight: target_h,
                biPlanes: 1,
                biBitCount: 24,
                biCompression: BI_RGB.0,
                biSizeImage: image_size as u32,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [windows::Win32::Graphics::Gdi::RGBQUAD::default()],
        };

        let mut pixel_bytes = vec![0u8; image_size];
        GetDIBits(
            hdc_screen,
            hbmp,
            0,
            target_h as u32,
            Some(pixel_bytes.as_mut_ptr() as *mut c_void),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = ReleaseDC(HWND(std::ptr::null_mut()), hdc_screen);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        let _ = CloseDesktop(hdesk);

        if is_mostly_black(&pixel_bytes) {
            return None;
        }

        let file_header_size = 14u32;
        let info_header_size = 40u32;
        let total_file_size = file_header_size + info_header_size + (image_size as u32);

        let mut bmp_buffer = Vec::with_capacity(total_file_size as usize);
        bmp_buffer.extend_from_slice(&[0x42, 0x4D]);
        bmp_buffer.extend_from_slice(&total_file_size.to_le_bytes());
        bmp_buffer.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);
        bmp_buffer.extend_from_slice(&(file_header_size + info_header_size).to_le_bytes());

        let bih_slice = std::slice::from_raw_parts(
            &bmi.bmiHeader as *const BITMAPINFOHEADER as *const u8,
            std::mem::size_of::<BITMAPINFOHEADER>(),
        );
        bmp_buffer.extend_from_slice(bih_slice);
        bmp_buffer.extend_from_slice(&pixel_bytes);

        let b64 = base64::engine::general_purpose::STANDARD.encode(&bmp_buffer);
        Some(format!("data:image/bmp;base64,{}", b64))
    }).join().ok().flatten()
}

fn open_or_create_slot(slot: &mut DesktopSlot) -> Result<HDESK, String> {
    if let Some(h) = slot.hdesk {
        return Ok(HDESK(h as *mut c_void));
    }

    let name_utf16: Vec<u16> = slot.name.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let opened = OpenDesktopW(
            PCWSTR(name_utf16.as_ptr()),
            DESKTOP_CONTROL_FLAGS(0),
            false,
            DESKTOP_ALL_RIGHTS,
        );

        let h_desk = match opened {
            Ok(h) => h,
            Err(_) => {
                let mut sd = SECURITY_DESCRIPTOR::default();
                let _ = InitializeSecurityDescriptor(
                    PSECURITY_DESCRIPTOR(&mut sd as *mut _ as *mut _),
                    SECURITY_DESCRIPTOR_REVISION,
                );
                let _ = SetSecurityDescriptorDacl(
                    PSECURITY_DESCRIPTOR(&mut sd as *mut _ as *mut _),
                    true,
                    None,
                    false,
                );
                let sa = SECURITY_ATTRIBUTES {
                    nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: &mut sd as *mut _ as *mut _,
                    bInheritHandle: windows::Win32::Foundation::BOOL(1),
                };

                let created = CreateDesktopW(
                    PCWSTR(name_utf16.as_ptr()),
                    PCWSTR::null(),
                    None,
                    DESKTOP_CONTROL_FLAGS(0),
                    DESKTOP_ALL_RIGHTS,
                    Some(&sa),
                );
                created.map_err(|e| crate::i18n::err_create_desktop(crate::i18n::current_lang(), slot.id, &e))?
            }
        };

        slot.hdesk = Some(h_desk.0 as isize);
        slot.is_created = true;
        Ok(h_desk)
    }
}

// Spawns the genuine Microsoft explorer.exe shell for secondary desktops.
// No custom docks or switcher pills are spawned: only the real Microsoft Windows taskbar runs.
fn ensure_desktop_shell(slot: &mut DesktopSlot, _hdesk_val: isize) {
    if slot.id <= 1 {
        return;
    }
    if slot.explorer_pid != 0 && unsafe { is_pid_alive(slot.explorer_pid) } {
        return;
    }
    if let Some(pid) = spawn_explorer_shell(slot.id, slot.is_sandbox, &slot.sandbox_type) {
        slot.explorer_pid = pid;
    }
}

unsafe fn get_medium_integrity_shell_token() -> Option<HANDLE> {
    use windows::Win32::Security::{
        DuplicateTokenEx, SecurityImpersonation, TokenPrimary, TOKEN_ACCESS_MASK,
        TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::OpenProcessToken;

    let shell_hwnd = GetShellWindow();
    if shell_hwnd.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(shell_hwnd, Some(&mut pid));
    if pid == 0 {
        return None;
    }
    let h_proc = OpenProcess(PROCESS_QUERY_INFORMATION, false, pid).ok()?;
    let mut h_tok = HANDLE::default();
    let tok_ok = OpenProcessToken(h_proc, TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_QUERY, &mut h_tok);
    let _ = CloseHandle(h_proc);
    if tok_ok.is_err() {
        return None;
    }
    let mut h_new_tok = HANDLE::default();
    let dup_ok = DuplicateTokenEx(
        h_tok,
        TOKEN_ACCESS_MASK(0x02000000 | 0x000F0000 | 0x001F0FFF),
        None,
        SecurityImpersonation,
        TokenPrimary,
        &mut h_new_tok,
    );
    let _ = CloseHandle(h_tok);
    if dup_ok.is_ok() && !h_new_tok.0.is_null() {
        Some(h_new_tok)
    } else {
        None
    }
}

fn spawn_explorer_shell(desktop_id: u32, is_sandbox: bool, sandbox_type: &str) -> Option<u32> {
    let desk_name = format!("winsta0\\Desktop_{}\0", desktop_id);
    let mut desk_utf16: Vec<u16> = desk_name.encode_utf16().collect();
    let app_utf16: Vec<u16> = "C:\\Windows\\explorer.exe\0".encode_utf16().collect();
    let mut cmd_utf16: Vec<u16> = "C:\\Windows\\explorer.exe\0".encode_utf16().collect();

    let mut si = STARTUPINFOW::default();
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    si.lpDesktop = PWSTR(desk_utf16.as_mut_ptr());
    si.dwFlags = STARTF_USESHOWWINDOW;
    si.wShowWindow = windows::Win32::UI::WindowsAndMessaging::SW_SHOW.0 as u16;

    let mut pi = PROCESS_INFORMATION::default();
    let mut spawned = false;

    let env_block = if is_sandbox && sandbox_type == "isolated" {
        crate::sandbox_manager::create_sandbox_env_block(desktop_id)
    } else {
        None
    };

    // Use HIGH_PRIORITY_CLASS to accelerate explorer taskbar initialization
    let mut flags = PROCESS_CREATION_FLAGS(0x00000080);
    let env_ptr = if let Some(ref env) = env_block {
        flags = PROCESS_CREATION_FLAGS(flags.0 | 0x00000400); // CREATE_UNICODE_ENVIRONMENT
        Some(env.as_ptr() as *const c_void)
    } else {
        None
    };

    // If OmniDesk is elevated (Admin), explorer.exe terminates with ExitCode 1
    // unless spawned at Medium Integrity. Drop token using the primary shell token.
    if unsafe { crate::is_elevated() } {
        if let Some(token) = unsafe { get_medium_integrity_shell_token() } {
            let ok = unsafe {
                CreateProcessWithTokenW(
                    token,
                    LOGON_WITH_PROFILE,
                    PCWSTR(app_utf16.as_ptr()),
                    PWSTR(cmd_utf16.as_mut_ptr()),
                    flags,
                    env_ptr,
                    PCWSTR::null(),
                    &si,
                    &mut pi,
                )
            };
            let _ = unsafe { CloseHandle(token) };
            if ok.is_ok() {
                spawned = true;
            }
        }
    }

    if !spawned {
        let ok = unsafe {
            CreateProcessW(
                PCWSTR(app_utf16.as_ptr()),
                PWSTR(cmd_utf16.as_mut_ptr()),
                None,
                None,
                false,
                flags,
                env_ptr,
                PCWSTR::null(),
                &si,
                &mut pi,
            )
        };
        if ok.is_ok() {
            spawned = true;
        }
    }

    if spawned {
        let pid = pi.dwProcessId;
        if let Some(job) = ensure_secondary_job() {
            unsafe {
                let _ = AssignProcessToJobObject(HANDLE(job as *mut c_void), pi.hProcess);
            }
        }
        if pid != 0 {
            register_desktop_process(desktop_id, pid);
        }
        unsafe {
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
        }
        Some(pid)
    } else {
        None
    }
}

pub fn switch_to_desktop(id: u32) -> Result<(), String> {
    init_manager();

    // Snapshot current desktop BEFORE switching away
    let thumb = capture_screen_base64();

    let mut lock = STATE.lock().unwrap();
    let state = lock.as_mut().unwrap();

    let curr_id = state.active_id;
    if let Some(s) = state.slots.iter_mut().find(|s| s.id == curr_id) {
        if thumb.is_some() {
            s.thumbnail = thumb;
        }
    }

    let is_already_created = state.slots.iter().find(|s| s.id == id).map(|s| s.is_created).unwrap_or(false);
    if id > 1 && !is_already_created {
        if state.hotkey_creation_mode == "prompt" {
            drop(lock);
            if let Some(app) = crate::input_worker_host::get_app_handle() {
                crate::show_main_window(&app, Some("switcher"));
                use tauri::Emitter;
                let _ = app.emit("prompt-create-desktop", id);
            }
            return Ok(());
        } else if state.hotkey_creation_mode == "sandbox" {
            if let Some(slot) = state.slots.iter_mut().find(|s| s.id == id) {
                slot.is_sandbox = true;
                slot.sandbox_type = "isolated".to_string();
                let _ = crate::sandbox_manager::ensure_desktop_sandbox(id);
            }
        } else if state.hotkey_creation_mode == "sandbox_window" {
            if let Some(slot) = state.slots.iter_mut().find(|s| s.id == id) {
                slot.is_sandbox = true;
                slot.sandbox_type = "window".to_string();
            }
        }
    }

    let lang = crate::i18n::current_lang();
    let slot = state.slots.iter_mut().find(|s| s.id == id).ok_or_else(|| crate::i18n::err_desktop_not_found(lang).to_string())?;
    let hdesk = open_or_create_slot(slot)?;
    let hdesk_val = hdesk.0 as isize;

    unsafe {
        SwitchDesktop(hdesk).map_err(|e| crate::i18n::err_switch_desktop(lang, &e))?;
        if id >= 2 {
            for cls in &[w!("CiceroUIWndFrame"), w!("UAC_InputIndicatorOverlayWnd"), w!("UAC Input Indicator")] {
                if let Ok(bar) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(*cls, PCWSTR::null()) {
                    if !bar.0.is_null() {
                        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(bar, windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
                        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
                            bar, None, -32000, -32000, 0, 0,
                            windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE
                                | windows::Win32::UI::WindowsAndMessaging::SWP_HIDEWINDOW
                                | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER,
                        );
                        let empty_rgn = CreateRectRgn(0, 0, 0, 0);
                        let _ = SetWindowRgn(bar, empty_rgn, true);
                    }
                }
            }
        }
        if id == 1 {
            release_all_modifier_keys();
            restore_primary_shell_focus();
            cleanup_zombie_explorers();
        }
    }
    state.active_id = id;

    // Genuine Microsoft taskbar shell is spawned only once the desktop is actively on screen
    if id > 1 {
        if let Some(slot) = state.slots.iter_mut().find(|s| s.id == id) {
            ensure_desktop_shell(slot, hdesk_val);
        }
    }

    let entries: Vec<DesktopConfigEntry> = state.slots.iter()
        .filter(|s| s.is_created)
        .map(|s| DesktopConfigEntry {
            id: s.id,
            is_sandbox: s.is_sandbox,
            sandbox_type: s.sandbox_type.clone(),
        })
        .collect();
    persist_created_desktops(&entries, &state.hotkey_creation_mode);

    // Capture destination desktop thumbnail after switch once rendered
    let target_id = id;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(350));
        if let Some(target_thumb) = capture_screen_base64() {
            let mut lock = STATE.lock().unwrap();
            if let Some(state) = lock.as_mut() {
                if state.active_id == target_id {
                    if let Some(s) = state.slots.iter_mut().find(|s| s.id == target_id) {
                        s.thumbnail = Some(target_thumb);
                    }
                }
            }
        }
    });

    Ok(())
}

pub fn create_desktop(id: u32, is_sandbox: bool, sandbox_type: Option<&str>) -> Result<(), String> {
    let lang = crate::i18n::current_lang();
    if id < 1 || id > 10 {
        return Err(crate::i18n::err_invalid_desktop_id(lang).to_string());
    }
    init_manager();

    let mut lock = STATE.lock().unwrap();
    let state = lock.as_mut().ok_or_else(|| crate::i18n::err_manager_not_initialized(lang).to_string())?;

    let slot = state.slots.iter_mut().find(|s| s.id == id).ok_or_else(|| crate::i18n::err_desktop_not_found(lang).to_string())?;
    slot.is_created = true;
    slot.is_sandbox = is_sandbox;
    let effective_type = if is_sandbox {
        match sandbox_type {
            Some("window") => "window".to_string(),
            _ => "isolated".to_string(),
        }
    } else {
        "none".to_string()
    };
    slot.sandbox_type = effective_type.clone();

    if is_sandbox && effective_type == "isolated" {
        let _ = crate::sandbox_manager::ensure_desktop_sandbox(id);
    }

    if slot.hdesk.is_none() {
        let _ = open_or_create_slot(slot);
    }
    if let Some(hdesk) = slot.hdesk {
        ensure_desktop_shell(slot, hdesk);
    }

    let entries: Vec<DesktopConfigEntry> = state.slots.iter()
        .filter(|s| s.is_created)
        .map(|s| DesktopConfigEntry {
            id: s.id,
            is_sandbox: s.is_sandbox,
            sandbox_type: s.sandbox_type.clone(),
        })
        .collect();
    persist_created_desktops(&entries, &state.hotkey_creation_mode);

    Ok(())
}

struct CloseEnumContext {
    pids: Vec<u32>,
    my_pid: u32,
}

unsafe extern "system" fn safe_enum_close(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam.0 as *mut CloseEnumContext) };
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid != 0 && pid != ctx.my_pid && !ctx.pids.contains(&pid) {
        ctx.pids.push(pid);
    }
    let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
    BOOL(1)
}

pub fn delete_desktop(id: u32) -> Result<(), String> {
    if id == 1 {
        return Err(crate::i18n::err_cannot_delete_primary(crate::i18n::current_lang()).to_string());
    }

    init_manager();

    // If currently on this desktop, switch to Desktop 1 first!
    {
        let lock = STATE.lock().unwrap();
        let state = lock.as_ref().unwrap();
        if state.active_id == id {
            let h_def = state.slots[0].hdesk.map(|h| HDESK(h as *mut c_void));
            if let Some(h) = h_def {
                unsafe {
                    let _ = SwitchDesktop(h);
                    release_all_modifier_keys();
                    restore_primary_shell_focus();
                }
            }
        }
    }

    let mut lock = STATE.lock().unwrap();
    let state = lock.as_mut().unwrap();
    if state.active_id == id {
        state.active_id = 1;
    }

    let slot = state.slots.iter_mut().find(|s| s.id == id).ok_or_else(|| crate::i18n::err_desktop_not_found(crate::i18n::current_lang()).to_string())?;
    if let Some(h) = slot.hdesk.take() {
        // Synchronously stop and join companion thread before closing desktop
        crate::companion::stop_companion(id);
        crate::companion::stop_switcher(id);
        // Kill + respawn the input worker: its threads hold desktop
        // attachments that would keep this desktop object alive after
        // CloseDesktop, and the fresh worker re-attaches only to existing ones.
        crate::input_worker_host::restart();

        let hdesk = HDESK(h as *mut c_void);
        let my_pid = unsafe { GetCurrentProcessId() };

        unsafe {
            let mut ctx = CloseEnumContext {
                pids: Vec::new(),
                my_pid,
            };

            let _ = EnumDesktopWindows(hdesk, Some(safe_enum_close), LPARAM(&mut ctx as *mut CloseEnumContext as isize));
            std::thread::sleep(std::time::Duration::from_millis(60));

            // Also terminate any tracked child processes spawned on this desktop
            let tracked = drain_desktop_processes(id);
            for p in tracked {
                if p != my_pid && !ctx.pids.contains(&p) {
                    ctx.pids.push(p);
                }
            }

            for pid in ctx.pids {
                if pid != my_pid {
                    if let Ok(h_proc) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                        let _ = TerminateProcess(h_proc, 1);
                        let _ = CloseHandle(h_proc);
                    }
                }
            }

            let _ = CloseDesktop(hdesk);
        }

        if slot.explorer_pid != 0 {
            if let Ok(h_proc) = unsafe { OpenProcess(PROCESS_TERMINATE, false, slot.explorer_pid) } {
                let _ = unsafe { TerminateProcess(h_proc, 1) };
                let _ = unsafe { CloseHandle(h_proc) };
            }
        }

        let was_sandbox = slot.is_sandbox;
        let was_isolated = slot.sandbox_type == "isolated";
        slot.is_created = false;
        slot.is_sandbox = false;
        slot.sandbox_type = "none".to_string();
        slot.explorer_pid = 0;
        slot.thumbnail = None;
        if was_sandbox && was_isolated {
            let _ = crate::sandbox_manager::wipe_desktop_sandbox(id);
        }
    } else {
        let was_sandbox = slot.is_sandbox;
        let was_isolated = slot.sandbox_type == "isolated";
        slot.is_created = false;
        slot.is_sandbox = false;
        slot.sandbox_type = "none".to_string();
        slot.explorer_pid = 0;
        slot.thumbnail = None;
        if was_sandbox && was_isolated {
            let _ = crate::sandbox_manager::wipe_desktop_sandbox(id);
        }
    }

    let entries: Vec<DesktopConfigEntry> = state.slots.iter()
        .filter(|s| s.is_created)
        .map(|s| DesktopConfigEntry {
            id: s.id,
            is_sandbox: s.is_sandbox,
            sandbox_type: s.sandbox_type.clone(),
        })
        .collect();
    persist_created_desktops(&entries, &state.hotkey_creation_mode);

    let _ = crate::session_manager::clear_desktop_session(id);

    cleanup_secondary_and_zombie_explorers();

    Ok(())
}

pub fn cleanup_all_desktops_and_revert_system() {
    init_manager();

    // 0. Kill the input worker first — its threads hold attachments to the
    // secondary desktops that would keep them alive past CloseDesktop.
    crate::input_worker_host::shutdown();

    // 1. Revert active desktop to Default (Desktop 1) immediately with modifier key reset
    {
        let lock = STATE.lock().unwrap();
        if let Some(state) = lock.as_ref() {
            if let Some(h_def) = state.slots[0].hdesk {
                unsafe {
                    let _ = SwitchDesktop(HDESK(h_def as *mut c_void));
                    release_all_modifier_keys();
                    restore_primary_shell_focus();
                }
            }
        }
    }

    // 2. Stop all secondary desktop companion docks, switcher pills & wallpaper hosts synchronously
    crate::companion::stop_all_companions();
    crate::companion::stop_all_switchers();

    // 3. Terminate all secondary explorer processes via Job Object and close secondary desktops
    {
        let mut lock = SECONDARY_JOB.lock().unwrap();
        if let Some(j) = lock.take() {
            unsafe {
                let _ = TerminateJobObject(HANDLE(j as *mut c_void), 0);
                let _ = CloseHandle(HANDLE(j as *mut c_void));
            }
        }
    }

    let my_pid = unsafe { GetCurrentProcessId() };

    let mut lock = STATE.lock().unwrap();
    if let Some(state) = lock.as_mut() {
        state.active_id = 1;
        for slot in state.slots.iter_mut().skip(1) {
            if slot.explorer_pid != 0 {
                if let Ok(h_proc) = unsafe { OpenProcess(PROCESS_TERMINATE, false, slot.explorer_pid) } {
                    let _ = unsafe { TerminateProcess(h_proc, 1) };
                    let _ = unsafe { CloseHandle(h_proc) };
                }
                slot.explorer_pid = 0;
            }

            if let Some(h) = slot.hdesk.take() {
                let hdesk = HDESK(h as *mut c_void);

                unsafe {
                    let mut ctx = CloseEnumContext {
                        pids: Vec::new(),
                        my_pid,
                    };

                    let _ = EnumDesktopWindows(hdesk, Some(safe_enum_close), LPARAM(&mut ctx as *mut CloseEnumContext as isize));
                    std::thread::sleep(std::time::Duration::from_millis(60));

                    // Add tracked processes spawned on this desktop
                    let tracked = drain_desktop_processes(slot.id);
                    for p in tracked {
                        if p != my_pid && !ctx.pids.contains(&p) {
                            ctx.pids.push(p);
                        }
                    }

                    for pid in ctx.pids {
                        if pid != my_pid {
                            if let Ok(h_proc) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                                let _ = TerminateProcess(h_proc, 1);
                                let _ = CloseHandle(h_proc);
                            }
                        }
                    }

                    let _ = CloseDesktop(hdesk);
                }

                slot.is_created = false;
                slot.explorer_pid = 0;
                slot.thumbnail = None;
            }
        }
    }

    // Terminate any lingering secondary or headless zombie explorer processes,
    // guaranteeing that the primary desktop's taskbar and File Explorer work seamlessly.
    cleanup_secondary_and_zombie_explorers();

    // 4. Final safety release of modifier keys, modern Alt-Tab restoration and shell focus
    restore_modern_alttab();
    release_all_modifier_keys();
    restore_primary_shell_focus();

    // 5. Ensure primary taskbar is visible upon exit
    unsafe {
        let hwnd_primary = FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default();
        if !hwnd_primary.0.is_null() {
            let _ = ShowWindow(hwnd_primary, SW_SHOW);
        }
    }
}
