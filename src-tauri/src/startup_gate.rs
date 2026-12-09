use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenEventW, ReleaseMutex, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
};

pub struct StartupGate {
    handle: HANDLE,
}

impl StartupGate {
    pub fn acquire(app_name: &str, timeout_ms: u32) -> Option<Self> {
        let mutex_name: Vec<u16> = format!("Local\\{app_name}_StartupGate")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        unsafe {
            let handle = CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())).ok()?;
            if handle.is_invalid() {
                return None;
            }

            let wait_res = WaitForSingleObject(handle, timeout_ms);
            if wait_res == WAIT_OBJECT_0 || wait_res == WAIT_ABANDONED {
                Some(Self { handle })
            } else {
                let _ = CloseHandle(handle);
                None
            }
        }
    }
}

impl Drop for StartupGate {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.handle);
            let _ = CloseHandle(self.handle);
        }
    }
}

pub fn focus_existing_instance() {
    unsafe {
        // Yield foreground activation permission to the target instance
        let _ = AllowSetForegroundWindow(0xFFFFFFFF);

        let name: Vec<u16> = "Local\\OmniDesk_Show_Window\0".encode_utf16().collect();
        let mut signaled = false;
        if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(name.as_ptr())) {
            if !event.is_invalid() {
                let _ = SetEvent(event);
                let _ = CloseHandle(event);
                signaled = true;
            }
        }

        // Fallback only if the primary process broker event couldn't be opened
        if !signaled {
            let hwnd = FindWindowW(None, w!("OmniDesk"))
                .or_else(|_| FindWindowW(None, w!("VibeDesk")))
                .or_else(|_| FindWindowW(None, w!("Desktops")));
            if let Ok(hwnd) = hwnd {
                if !hwnd.0.is_null() {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                }
            }
        }
    }
}
