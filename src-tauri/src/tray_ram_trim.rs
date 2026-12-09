use std::mem::size_of;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32First, Process32Next, PROCESSENTRY32, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, SetProcessWorkingSetSize, PROCESS_QUERY_INFORMATION,
    PROCESS_SET_QUOTA,
};

static TRIM_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Cancel scheduled trim (called on window focus, restore, or tray click)
pub fn cancel_scheduled_trim() {
    TRIM_GENERATION.fetch_add(1, Ordering::SeqCst);
}

/// Schedule debounced trim (400ms delay)
pub fn schedule_debounced_trim(app: &AppHandle) {
    let gen = TRIM_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let app_handle = app.clone();

    let _ = app.emit("window-visibility-changed", false);

    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));

        if TRIM_GENERATION.load(Ordering::SeqCst) != gen {
            return;
        }

        if let Some(window) = app_handle.get_webview_window("main") {
            if let Ok(visible) = window.is_visible() {
                if visible {
                    return;
                }
            }
        }

        trim_webview2_memory_only();
    });
}

#[allow(dead_code)]
pub fn cancel_scheduled_trim_and_notify(app: &AppHandle) {
    cancel_scheduled_trim();
    let _ = app.emit("window-visibility-changed", true);
}

/// Trims only child/grandchild msedgewebview2.exe processes, shielding the host application
pub fn trim_webview2_memory_only() {
    unsafe {
        let current_pid = GetCurrentProcessId();
        let snapshot = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            Ok(h) => h,
            Err(_) => return,
        };
        if snapshot == INVALID_HANDLE_VALUE {
            return;
        }

        let mut entry: PROCESSENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32>() as u32;

        let mut all_procs: Vec<(u32, u32, String)> = Vec::new();
        if Process32First(snapshot, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                let ppid = entry.th32ParentProcessID;
                let name = {
                    let bytes: Vec<u8> = entry
                        .szExeFile
                        .iter()
                        .take_while(|&&c| c != 0)
                        .map(|&c| c as u8)
                        .collect();
                    String::from_utf8_lossy(&bytes).to_lowercase()
                };
                all_procs.push((pid, ppid, name));
                if Process32Next(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);

        let direct_children: Vec<u32> = all_procs
            .iter()
            .filter(|(_, ppid, _)| *ppid == current_pid)
            .map(|(pid, _, _)| *pid)
            .collect();

        let grandchildren: Vec<u32> = all_procs
            .iter()
            .filter(|(_, ppid, _)| direct_children.contains(ppid))
            .map(|(pid, _, _)| *pid)
            .collect();

        for (pid, _, name) in all_procs {
            if pid == current_pid {
                continue; // SHIELD ENGINE: Never touch host process!
            }
            if (direct_children.contains(&pid) || grandchildren.contains(&pid))
                && name.ends_with("msedgewebview2.exe")
            {
                if let Ok(h_proc) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_INFORMATION, false, pid) {
                    let _ = SetProcessWorkingSetSize(h_proc, usize::MAX, usize::MAX);
                    let _ = CloseHandle(h_proc);
                }
            }
        }
    }
}
