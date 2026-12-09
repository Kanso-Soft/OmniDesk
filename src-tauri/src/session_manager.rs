use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, EnumDesktopWindows, OpenDesktopW, DESKTOP_CONTROL_FLAGS,
};
use windows::Win32::System::Threading::{
    CreateProcessW, OpenProcess, QueryFullProcessImageNameW, CREATE_NEW_PROCESS_GROUP,
    PROCESS_INFORMATION, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION, STARTF_USESHOWWINDOW, STARTUPINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, IsZoomed, GWL_EXSTYLE, GW_OWNER, SW_MAXIMIZE,
    SW_SHOWNORMAL, WS_EX_TOOLWINDOW,
};

const DESKTOP_ALL_RIGHTS: u32 = 0x01FF;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowSessionItem {
    pub exe_path: String,
    pub title: String,
    pub class_name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub is_maximized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DesktopSession {
    pub desktop_id: u32,
    pub items: Vec<WindowSessionItem>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSummary {
    pub desktop_id: u32,
    pub count: usize,
    pub updated_at: u64,
}

static SESSIONS_CACHE: Mutex<Option<HashMap<u32, DesktopSession>>> = Mutex::new(None);

fn sessions_file_path() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let mut path = PathBuf::from(local);
    path.push("OmniDesk");
    let _ = fs::create_dir_all(&path);
    path.push("sessions.json");
    Some(path)
}

fn load_sessions_from_disk() -> HashMap<u32, DesktopSession> {
    if let Some(p) = sessions_file_path() {
        if let Ok(data) = fs::read_to_string(&p) {
            if let Ok(map) = serde_json::from_str::<HashMap<u32, DesktopSession>>(&data) {
                return map;
            }
        }
    }
    HashMap::new()
}

fn persist_sessions_to_disk(sessions: &HashMap<u32, DesktopSession>) {
    if let Some(p) = sessions_file_path() {
        if let Ok(data) = serde_json::to_string_pretty(sessions) {
            let _ = fs::write(&p, data);
        }
    }
}

unsafe extern "system" fn enum_session_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let items = &mut *(lparam.0 as *mut Vec<WindowSessionItem>);

    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }

    // Must be top-level application window without owner window
    if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
        if !owner.0.is_null() {
            return BOOL(1);
        }
    }

    // Filter out tool windows
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
    if (ex_style as u32 & WS_EX_TOOLWINDOW.0) != 0 {
        return BOOL(1);
    }

    let mut rect = RECT::default();
    let _ = GetWindowRect(hwnd, &mut rect);
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    if w < 100 || h < 100 || rect.left <= -30000 {
        return BOOL(1);
    }

    let title_len = GetWindowTextLengthW(hwnd);
    if title_len == 0 {
        return BOOL(1);
    }

    let mut title_buf = vec![0u16; (title_len + 1) as usize];
    GetWindowTextW(hwnd, &mut title_buf);
    let title = String::from_utf16_lossy(&title_buf)
        .trim_matches('\0')
        .to_string();

    let mut cls_buf = [0u16; 256];
    let len = GetClassNameW(hwnd, &mut cls_buf);
    let class_name = String::from_utf16_lossy(&cls_buf[..len as usize]);

    // Skip known shell / background classes
    match class_name.as_str() {
        "Shell_TrayWnd"
        | "Shell_SecondaryTrayWnd"
        | "Progman"
        | "WorkerW"
        | "CiceroUIWndFrame"
        | "Windows.UI.Core.CoreWindow"
        | "TopLevelWindowForOverflowXamlIsland"
        | "TrayDummySearchControl" => return BOOL(1),
        _ => {}
    }

    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return BOOL(1);
    }

    let h_proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
    if let Ok(handle) = h_proc {
        let mut exe_buf = [0u16; 1024];
        let mut size = exe_buf.len() as u32;
        let query_res = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(exe_buf.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(handle);

        if query_res.is_ok() && size > 0 {
            let exe_path = String::from_utf16_lossy(&exe_buf[..size as usize]);
            let exe_lower = exe_path.to_lowercase();
            if exe_lower.ends_with("explorer.exe") || exe_lower.ends_with("omnidesk.exe") {
                return BOOL(1);
            }

            let is_maximized = IsZoomed(hwnd).as_bool();

            // Check if this exe is already recorded in items (avoid duplicates of same app)
            if !items.iter().any(|i| i.exe_path.eq_ignore_ascii_case(&exe_path)) {
                items.push(WindowSessionItem {
                    exe_path,
                    title,
                    class_name,
                    x: rect.left,
                    y: rect.top,
                    width: w,
                    height: h,
                    is_maximized,
                });
            }
        }
    }

    BOOL(1)
}

pub fn save_desktop_session(desktop_id: u32) -> Result<usize, String> {
    let desk_name = if desktop_id == 1 {
        "Default\0".to_string()
    } else {
        format!("Desktop_{desktop_id}\0")
    };
    let name_utf16: Vec<u16> = desk_name.encode_utf16().collect();

    let mut captured_items: Vec<WindowSessionItem> = Vec::new();

    unsafe {
        let hdesk = OpenDesktopW(
            PCWSTR(name_utf16.as_ptr()),
            DESKTOP_CONTROL_FLAGS(0),
            false,
            DESKTOP_ALL_RIGHTS,
        )
        .map_err(|e| crate::i18n::err_open_desktop(crate::i18n::current_lang(), desktop_id, &e))?;

        let _ = EnumDesktopWindows(
            hdesk,
            Some(enum_session_windows),
            LPARAM(&mut captured_items as *mut _ as isize),
        );
        let _ = CloseDesktop(hdesk);
    }

    let count = captured_items.len();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let mut cache = SESSIONS_CACHE.lock().unwrap();
    if cache.is_none() {
        *cache = Some(load_sessions_from_disk());
    }

    if let Some(ref mut map) = *cache {
        map.insert(
            desktop_id,
            DesktopSession {
                desktop_id,
                items: captured_items,
                updated_at: now,
            },
        );
        persist_sessions_to_disk(map);
    }

    crate::desktop_manager::mark_desktop_created(desktop_id);

    Ok(count)
}

pub fn restore_desktop_session(desktop_id: u32) -> Result<usize, String> {
    let mut cache = SESSIONS_CACHE.lock().unwrap();
    if cache.is_none() {
        *cache = Some(load_sessions_from_disk());
    }

    let items_to_launch = match *cache {
        Some(ref map) => match map.get(&desktop_id) {
            Some(session) => session.items.clone(),
            None => return Ok(0),
        },
        None => return Ok(0),
    };

    if items_to_launch.is_empty() {
        return Ok(0);
    }

    // Enumerate already open windows on this desktop so we don't spawn duplicates
    let mut current_open: Vec<WindowSessionItem> = Vec::new();
    let desk_name = if desktop_id == 1 {
        "Default\0".to_string()
    } else {
        format!("Desktop_{desktop_id}\0")
    };
    let name_utf16: Vec<u16> = desk_name.encode_utf16().collect();

    unsafe {
        if let Ok(hdesk) = OpenDesktopW(
            PCWSTR(name_utf16.as_ptr()),
            DESKTOP_CONTROL_FLAGS(0),
            false,
            DESKTOP_ALL_RIGHTS,
        ) {
            let _ = EnumDesktopWindows(
                hdesk,
                Some(enum_session_windows),
                LPARAM(&mut current_open as *mut _ as isize),
            );
            let _ = CloseDesktop(hdesk);
        }
    }

    let mut launched = 0usize;
    for item in items_to_launch {
        // Skip if already running on this desktop
        if current_open
            .iter()
            .any(|c| c.exe_path.eq_ignore_ascii_case(&item.exe_path))
        {
            continue;
        }

        // Spawn application on target desktop with sandbox wrapping if enabled
        let sb_type = if desktop_id > 1 {
            crate::desktop_manager::get_desktop_sandbox_type(desktop_id)
        } else {
            "none".to_string()
        };

        let final_cmd = if sb_type == "isolated" {
            let wrapped = crate::sandbox_manager::wrap_process_args_for_sandbox(desktop_id, &item.exe_path, "");
            if wrapped.is_empty() {
                format!("\"{}\"", item.exe_path)
            } else {
                format!("\"{}\" {}", item.exe_path, wrapped)
            }
        } else if sb_type == "window" {
            let wrapped = crate::sandbox_manager::wrap_process_args_for_window_sandbox(desktop_id, &item.exe_path, "");
            if wrapped.is_empty() {
                format!("\"{}\"", item.exe_path)
            } else {
                format!("\"{}\" {}", item.exe_path, wrapped)
            }
        } else {
            format!("\"{}\"", item.exe_path)
        };

        let mut cmd_utf16: Vec<u16> = format!("{}\0", final_cmd).encode_utf16().collect();
        let desk_param = if desktop_id == 1 {
            "winsta0\\Default\0".to_string()
        } else {
            format!("winsta0\\Desktop_{desktop_id}\0")
        };
        let mut desk_param_utf16: Vec<u16> = desk_param.encode_utf16().collect();

        let env_block = if sb_type == "isolated" {
            crate::sandbox_manager::create_sandbox_env_block(desktop_id)
        } else {
            None
        };

        let mut flags = CREATE_NEW_PROCESS_GROUP;
        let env_ptr = if let Some(ref env) = env_block {
            flags = windows::Win32::System::Threading::PROCESS_CREATION_FLAGS(flags.0 | 0x00000400);
            Some(env.as_ptr() as *const std::ffi::c_void)
        } else {
            None
        };

        unsafe {
            let mut si = STARTUPINFOW::default();
            si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            si.lpDesktop = PWSTR(desk_param_utf16.as_mut_ptr());

            if item.is_maximized {
                si.dwFlags |= STARTF_USESHOWWINDOW;
                si.wShowWindow = SW_MAXIMIZE.0 as u16;
            } else {
                si.dwFlags |= STARTF_USESHOWWINDOW;
                si.wShowWindow = SW_SHOWNORMAL.0 as u16;
            }

            let mut pi = PROCESS_INFORMATION::default();
            let res = CreateProcessW(
                PCWSTR::null(),
                PWSTR(cmd_utf16.as_mut_ptr()),
                None,
                None,
                false,
                flags,
                env_ptr,
                PCWSTR::null(),
                &si,
                &mut pi,
            );

            if res.is_ok() {
                launched += 1;
                crate::desktop_manager::register_desktop_process(desktop_id, pi.dwProcessId);
                let _ = CloseHandle(pi.hProcess);
                let _ = CloseHandle(pi.hThread);
            }
        }
    }

    Ok(launched)
}

pub fn get_desktop_sessions_summary() -> HashMap<u32, SessionSummary> {
    let mut cache = SESSIONS_CACHE.lock().unwrap();
    if cache.is_none() {
        *cache = Some(load_sessions_from_disk());
    }

    let mut summaries = HashMap::new();
    if let Some(ref map) = *cache {
        for (id, session) in map {
            summaries.insert(
                *id,
                SessionSummary {
                    desktop_id: *id,
                    count: session.items.len(),
                    updated_at: session.updated_at,
                },
            );
        }
    }
    summaries
}

pub fn clear_desktop_session(desktop_id: u32) -> Result<(), String> {
    let mut cache = SESSIONS_CACHE.lock().unwrap();
    if cache.is_none() {
        *cache = Some(load_sessions_from_disk());
    }

    if let Some(ref mut map) = *cache {
        map.remove(&desktop_id);
        persist_sessions_to_disk(map);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_save_and_load_session() {
        let res = save_desktop_session(1);
        println!("Save session desktop 1 res: {res:?}");
        assert!(res.is_ok());
        let count = res.unwrap();
        println!("Saved items count: {count}");

        let summaries = get_desktop_sessions_summary();
        println!("Summaries: {summaries:?}");
        assert!(summaries.contains_key(&1));
        assert_eq!(summaries.get(&1).unwrap().count, count);

        let clear_res = clear_desktop_session(1);
        assert!(clear_res.is_ok());
    }
}
