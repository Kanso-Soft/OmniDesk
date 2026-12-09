use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, SetInformationJobObject, TerminateJobObject,
    JobObjectExtendedLimitInformation, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateProcessW, ResetEvent, SetEvent, WaitForMultipleObjects, WaitForSingleObject, CREATE_NO_WINDOW,
    INFINITE, PROCESS_INFORMATION, STARTUPINFOW,
};

// Parent-side host for the input worker process (see input_worker.rs).
// The worker is a child process assigned to a KILL_ON_JOB_CLOSE job object, so
// it can never outlive us. A watchdog respawns it after a crash or an explicit
// restart (settings change, desktop deletion). Desk-switch requests come back
// from the worker via session-wide named kernel events (Local\OmniDesk_Switch_N).

static WORKER: Mutex<Option<isize>> = Mutex::new(None);
static JOB: Mutex<Option<isize>> = Mutex::new(None);
static WATCHDOG: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);
static APP_HANDLE: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

pub fn set_app_handle(app: tauri::AppHandle) {
    let _ = APP_HANDLE.set(app);
}

pub fn get_app_handle() -> Option<&'static tauri::AppHandle> {
    APP_HANDLE.get()
}

pub fn init() {
    SHUTTING_DOWN.store(false, Ordering::SeqCst);
    let _ = std::thread::Builder::new()
        .name("input-broker".into())
        .spawn(|| unsafe { broker_thread() });
    let mut wd = WATCHDOG.lock().unwrap();
    if wd.is_none() {
        *wd = std::thread::Builder::new()
            .name("input-watchdog".into())
            .spawn(|| loop {
                if SHUTTING_DOWN.load(Ordering::SeqCst) {
                    break;
                }
                let h = spawn_worker();
                if let Some(h) = h {
                    unsafe {
                        let _ = WaitForSingleObject(HANDLE(h as *mut c_void), INFINITE);
                        let _ = CloseHandle(HANDLE(h as *mut c_void));
                    }
                }
                if SHUTTING_DOWN.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(800));
            })
            .ok();
    }
}

// Kill the worker; the watchdog respawns it with fresh settings.
pub fn restart() {
    if SHUTTING_DOWN.load(Ordering::SeqCst) {
        return;
    }
    unsafe {
        let job = JOB.lock().unwrap();
        if let Some(j) = *job {
            let _ = TerminateJobObject(HANDLE(j as *mut c_void), 0);
        }
    }
}

pub fn shutdown() {
    SHUTTING_DOWN.store(true, Ordering::SeqCst);
    unsafe {
        let job = JOB.lock().unwrap();
        if let Some(j) = *job {
            let _ = TerminateJobObject(HANDLE(j as *mut c_void), 0);
        }
    }
    let wd = WATCHDOG.lock().unwrap().take();
    if let Some(h) = wd {
        let _ = h.join();
    }
}

fn ensure_job() -> Option<isize> {
    let mut lock = JOB.lock().unwrap();
    if let Some(j) = *lock {
        return Some(j);
    }
    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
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

fn spawn_worker() -> Option<isize> {
    if SHUTTING_DOWN.load(Ordering::SeqCst) {
        return None;
    }
    let job = ensure_job()?;
    let exe = std::env::current_exe().ok()?;

    let s = crate::desktop_manager::get_settings();
    let mut m = 0u32;
    if s.alt {
        m |= 0x1;
    }
    if s.control {
        m |= 0x2;
    }
    if s.shift {
        m |= 0x4;
    }
    if s.windows {
        m |= 0x8;
    }
    let fk = if s.use_function_keys { 1 } else { 0 };

    let lang_code = crate::i18n::current_lang().as_str();
    let cmd = format!(
        "\"{}\" --input-worker {:x} {} {} {:x} {:x} {} {:x} {:x} {}\0",
        exe.to_string_lossy(),
        m,
        fk,
        if s.taskbar_hotkey_enabled { 1 } else { 0 },
        s.taskbar_hotkey_mods,
        s.taskbar_hotkey_vk,
        if s.summon_hotkey_enabled { 1 } else { 0 },
        s.summon_hotkey_mods,
        s.summon_hotkey_vk,
        lang_code,
    );
    let mut cmd_utf16: Vec<u16> = cmd.encode_utf16().collect();
    let mut desk_utf16: Vec<u16> = "winsta0\\Default\0".encode_utf16().collect();

    let mut si = STARTUPINFOW::default();
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    si.lpDesktop = PWSTR(desk_utf16.as_mut_ptr());
    let mut pi = PROCESS_INFORMATION::default();

    unsafe {
        CreateProcessW(
            PCWSTR::null(),
            PWSTR(cmd_utf16.as_mut_ptr()),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            PCWSTR::null(),
            &si,
            &mut pi,
        )
        .ok()?;

        let job_h = HANDLE(job as *mut c_void);
        let _ = AssignProcessToJobObject(job_h, pi.hProcess);

        if !pi.hThread.is_invalid() {
            let _ = CloseHandle(pi.hThread);
        }
        *WORKER.lock().unwrap() = Some(pi.hProcess.0 as isize);
        Some(pi.hProcess.0 as isize)
    }
}

static PAUSE_EVENT_HANDLE: Mutex<Option<isize>> = Mutex::new(None);

pub fn set_hotkeys_paused(paused: bool) {
    let mut lock = PAUSE_EVENT_HANDLE.lock().unwrap();
    let h = match *lock {
        Some(val) => HANDLE(val as *mut c_void),
        None => {
            let name: Vec<u16> = "Local\\OmniDesk_Hotkeys_Paused\0".encode_utf16().collect();
            unsafe {
                let ev = CreateEventW(None, true, false, PCWSTR(name.as_ptr())).unwrap_or_default();
                if !ev.is_invalid() {
                    *lock = Some(ev.0 as isize);
                }
                ev
            }
        }
    };
    if !h.is_invalid() {
        if paused {
            unsafe {
                let _ = SetEvent(h);
            }
        } else {
            // User requested: 500ms cooldown after leaving settings
            let h_val = h.0 as isize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(500));
                unsafe {
                    let _ = ResetEvent(HANDLE(h_val as *mut c_void));
                }
            });
        }
    }
}

// Broker thread: receives desk-switch requests from the input worker via
// session-wide named kernel events (Local\OmniDesk_Switch_N), and single-instance
// wake-up requests via (Local\OmniDesk_Show_Window).
// Named kernel events are reachable cross-desktop, zero IPC overhead, zero failure.
unsafe fn broker_thread() {
    let mut events = [HANDLE::default(); 12];
    for i in 1..=10 {
        let name: Vec<u16> = format!("Local\\OmniDesk_Switch_{i}\0").encode_utf16().collect();
        events[i - 1] = CreateEventW(None, false, false, PCWSTR(name.as_ptr())).unwrap_or_default();
    }
    let show_name: Vec<u16> = "Local\\OmniDesk_Show_Window\0".encode_utf16().collect();
    events[10] = CreateEventW(None, false, false, PCWSTR(show_name.as_ptr())).unwrap_or_default();

    let summon_name: Vec<u16> = "Local\\OmniDesk_Summon_Toggle\0".encode_utf16().collect();
    events[11] = CreateEventW(None, false, false, PCWSTR(summon_name.as_ptr())).unwrap_or_default();

    loop {
        if SHUTTING_DOWN.load(Ordering::SeqCst) {
            break;
        }
        let res = WaitForMultipleObjects(&events, false, 250);
        let idx = res.0 as usize;
        if idx < 10 {
            let id = (idx + 1) as u32;
            let _ = crate::desktop_manager::switch_to_desktop(id);
        } else if idx == 10 {
            if let Some(app) = get_app_handle() {
                crate::show_main_window(app, Some("switcher"));
            }
        } else if idx == 11 {
            if let Some(app) = get_app_handle() {
                crate::toggle_omnidesk_peek(app);
            }
        }
    }

    for h in events {
        if !h.is_invalid() {
            let _ = CloseHandle(h);
        }
    }
}
