use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateRoundRectRgn, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    FrameRect, InvalidateRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, DT_CENTER,
    DT_SINGLELINE, DT_VCENTER, FW_SEMIBOLD, HDC, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_ACCESS_FLAGS,
    DESKTOP_CONTROL_FLAGS, UOI_NAME,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW, FindWindowW,
    GetClientRect, GetSystemMetrics, GetWindowRect, IsWindowVisible, KillTimer, LoadCursorW, PostMessageW,
    RegisterClassExW, SetTimer, SetWindowPos, SetWindowsHookExW, ShowWindow,
    UnhookWindowsHookEx, HHOOK, HWND_TOPMOST, IDC_ARROW, KBDLLHOOKSTRUCT, SM_CXSCREEN,
    SM_CYSCREEN, SW_HIDE, SW_SHOW, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, WH_KEYBOARD_LL, WM_APP,
    WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_PAINT, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const OSD_TIMER_ID: usize = 2;
const OSD_HIDE_MS: i32 = 1500;
const BASE_W: f32 = 280.0;
const BASE_H: f32 = 48.0;

// ids relative to WM_APP: 0=up, 1=down, 2=mute
pub const VOL_UP: i32 = 0;
#[allow(dead_code)]
pub const VOL_DOWN: i32 = 1;
pub const VOL_MUTE: i32 = 2;

// Global registry of per-desktop volume OSD HWNDs (indices 1..=10).
// Because WH_KEYBOARD_LL is a session-wide hook, only thread 1 installs it,
// and queries the current active desktop to route WM_APP to that desktop's OSD.
static DESKTOP_OSD_HWNDS: [AtomicIsize; 11] = [
    AtomicIsize::new(0),
    AtomicIsize::new(0),
    AtomicIsize::new(0),
    AtomicIsize::new(0),
    AtomicIsize::new(0),
    AtomicIsize::new(0),
    AtomicIsize::new(0),
    AtomicIsize::new(0),
    AtomicIsize::new(0),
    AtomicIsize::new(0),
    AtomicIsize::new(0),
];

pub fn register_desktop_osd(id: u32, hwnd: HWND) {
    if (1..=10).contains(&id) {
        DESKTOP_OSD_HWNDS[id as usize].store(hwnd.0 as isize, Ordering::SeqCst);
    }
}

pub fn unregister_desktop_osd(id: u32) {
    if (1..=10).contains(&id) {
        DESKTOP_OSD_HWNDS[id as usize].store(0, Ordering::SeqCst);
    }
}

unsafe fn current_input_desktop_id() -> u32 {
    if let Ok(hdesk) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(0x0001)) {
        let mut buf = [0u16; 64];
        let mut len = 0u32;
        let ok = GetUserObjectInformationW(
            windows::Win32::Foundation::HANDLE(hdesk.0),
            UOI_NAME,
            Some(buf.as_mut_ptr() as *mut _),
            (buf.len() * 2) as u32,
            Some(&mut len),
        );
        let _ = CloseDesktop(hdesk);
        if ok.is_ok() && len > 2 {
            let name = String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]);
            if name.starts_with("Desktop_") {
                if let Ok(id) = name["Desktop_".len()..].parse::<u32>() {
                    return id.clamp(1, 10);
                }
            }
            return 1;
        }
    }
    1
}

// RegisterHotKey ownership is process-global, so per-desktop hotkeys are
// impossible — and LL hooks installed by the Tauri process never fire once its
// event loop runs. So both volume keys and desk-switch keys are handled here,
// in the input worker process, by per-desktop LL hooks.
static SWITCH_MODS: AtomicU32 = AtomicU32::new(0x3); // ctrl+alt
static SWITCH_FKEYS: AtomicBool = AtomicBool::new(false);
static LAST_SWITCH_TICK: AtomicU32 = AtomicU32::new(0);

static TASKBAR_HOTKEY_ENABLED: AtomicBool = AtomicBool::new(true);
static TASKBAR_HOTKEY_MODS: AtomicU32 = AtomicU32::new(0x3); // ctrl+alt
static TASKBAR_HOTKEY_VK: AtomicU32 = AtomicU32::new(0x42);   // 'B'
static TASKBAR_KEY_HELD: AtomicBool = AtomicBool::new(false);
static LAST_TASKBAR_TOGGLE_TICK: AtomicU32 = AtomicU32::new(0);

static SUMMON_HOTKEY_ENABLED: AtomicBool = AtomicBool::new(true);
static SUMMON_HOTKEY_MODS: AtomicU32 = AtomicU32::new(0x3); // ctrl+alt
static SUMMON_HOTKEY_VK: AtomicU32 = AtomicU32::new(0x4F);   // 'O'
static SUMMON_KEY_HELD: AtomicBool = AtomicBool::new(false);
static LAST_SUMMON_TOGGLE_TICK: AtomicU32 = AtomicU32::new(0);

static PAUSE_EVENT: AtomicIsize = AtomicIsize::new(0);

unsafe fn is_hotkeys_paused() -> bool {
    let mut h_val = PAUSE_EVENT.load(Ordering::Relaxed);
    if h_val == 0 {
        let name: Vec<u16> = "Local\\OmniDesk_Hotkeys_Paused\0".encode_utf16().collect();
        if let Ok(h) = OpenEventW(windows::Win32::System::Threading::EVENT_ALL_ACCESS, false, PCWSTR(name.as_ptr())) {
            PAUSE_EVENT.store(h.0 as isize, Ordering::Relaxed);
            h_val = h.0 as isize;
        }
    }
    if h_val != 0 {
        return windows::Win32::System::Threading::WaitForSingleObject(
            windows::Win32::Foundation::HANDLE(h_val as *mut _),
            0,
        ) == windows::Win32::Foundation::WAIT_OBJECT_0;
    }
    false
}

pub fn set_switch_config(mods: u32, use_fkeys: bool) {
    SWITCH_MODS.store(mods, Ordering::SeqCst);
    SWITCH_FKEYS.store(use_fkeys, Ordering::SeqCst);
}

pub fn set_taskbar_hotkey_config(enabled: bool, mods: u32, vk: u32) {
    TASKBAR_HOTKEY_ENABLED.store(enabled, Ordering::SeqCst);
    TASKBAR_HOTKEY_MODS.store(mods, Ordering::SeqCst);
    TASKBAR_HOTKEY_VK.store(vk, Ordering::SeqCst);
}

pub fn set_summon_hotkey_config(enabled: bool, mods: u32, vk: u32) {
    SUMMON_HOTKEY_ENABLED.store(enabled, Ordering::SeqCst);
    SUMMON_HOTKEY_MODS.store(mods, Ordering::SeqCst);
    SUMMON_HOTKEY_VK.store(vk, Ordering::SeqCst);
}

unsafe fn post_summon() {
    let name: Vec<u16> = "Local\\OmniDesk_Summon_Toggle\0".encode_utf16().collect();
    if let Ok(h) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(name.as_ptr())) {
        let _ = SetEvent(h);
        let _ = CloseHandle(h);
    }
}

pub unsafe fn toggle_taskbar() -> bool {
    let hwnd_primary = FindWindowW(windows::core::w!("Shell_TrayWnd"), None).unwrap_or_default();
    if hwnd_primary.0.is_null() {
        return false;
    }
    let is_vis = IsWindowVisible(hwnd_primary).as_bool();
    let cmd = if is_vis { SW_HIDE } else { SW_SHOW };

    let _ = ShowWindow(hwnd_primary, cmd);
    if !is_vis {
        let _ = SetWindowPos(
            hwnd_primary,
            HWND_TOPMOST,
            0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }

    // Multi-monitor: toggle secondary taskbars
    let mut hwnd_sec = FindWindowW(windows::core::w!("Shell_SecondaryTrayWnd"), None).unwrap_or_default();
    while !hwnd_sec.0.is_null() {
        let _ = ShowWindow(hwnd_sec, cmd);
        if !is_vis {
            let _ = SetWindowPos(
                hwnd_sec,
                HWND_TOPMOST,
                0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        hwnd_sec = FindWindowExW(HWND(std::ptr::null_mut()), hwnd_sec, windows::core::w!("Shell_SecondaryTrayWnd"), None).unwrap_or_default();
    }

    !is_vis
}

thread_local! {
    static ENDPOINT: RefCell<Option<IAudioEndpointVolume>> = const { RefCell::new(None) };
    static DPI: Cell<u32> = const { Cell::new(96) };
    static OSD_HWND: Cell<isize> = const { Cell::new(0) };
    static HOOK: Cell<isize> = const { Cell::new(0) };
}

pub unsafe fn install_volume_hook() {
    if HOOK.get() != 0 {
        return;
    }
    let hmod = HINSTANCE(
        windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
            .unwrap_or_default()
            .0,
    );
    match SetWindowsHookExW(WH_KEYBOARD_LL, Some(volume_key_hook_proc), hmod, 0) {
        Ok(h) => HOOK.set(h.0 as isize),
        Err(e) => eprintln!("[volhook] install failed: {e}"),
    }
}

pub unsafe fn uninstall_volume_hook() {
    let h = HOOK.replace(0);
    if h != 0 {
        let _ = UnhookWindowsHookEx(HHOOK(h as *mut _));
    }
}

// Modifier bitfield matches MOD_* flags: ALT=0x1, CONTROL=0x2, SHIFT=0x4, WIN=0x8
pub(crate) unsafe fn held_mods_mask(kb_flags: u32) -> u32 {
    let down = |vk: i32| (GetAsyncKeyState(vk) as u16 & 0x8000) != 0;
    let mut m = 0u32;
    if down(0x12) || down(0xA4) || down(0xA5) || (kb_flags & 0x20) != 0 { m |= 0x1; } // VK_MENU / Alt
    if down(0x11) || down(0xA2) || down(0xA3) { m |= 0x2; } // VK_CONTROL
    if down(0x10) || down(0xA0) || down(0xA1) { m |= 0x4; } // VK_SHIFT
    if down(0x5B) || down(0x5C) { m |= 0x8; } // LWIN/RWIN
    m
}

unsafe fn post_switch(desktop_id: u32) {
    let name: Vec<u16> = format!("Local\\OmniDesk_Switch_{desktop_id}\0").encode_utf16().collect();
    if let Ok(h) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(name.as_ptr())) {
        let _ = SetEvent(h);
        let _ = CloseHandle(h);
    }
}

unsafe extern "system" fn volume_key_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let active_desk = current_input_desktop_id();

        // Desktops (1..=4): unified modern Alt-Tab switcher with live previews
        if crate::alt_tab::handle_ll_key(code, wparam, kb, active_desk) {
            return LRESULT(1);
        }

        let msg = wparam.0 as u32;
        if msg == WM_KEYUP || msg == WM_SYSKEYUP {
            let want_tb_vk = TASKBAR_HOTKEY_VK.load(Ordering::Relaxed);
            let want_sm_vk = SUMMON_HOTKEY_VK.load(Ordering::Relaxed);
            let is_mod = [0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5].contains(&kb.vkCode);
            if kb.vkCode == want_tb_vk || is_mod {
                TASKBAR_KEY_HELD.store(false, Ordering::Relaxed);
            }
            if kb.vkCode == want_sm_vk || is_mod {
                SUMMON_KEY_HELD.store(false, Ordering::Relaxed);
            }
        }

        let kind = match kb.vkCode {
            0xAF => Some(VOL_UP),
            0xAE => Some(VOL_DOWN),
            0xAD => Some(VOL_MUTE),
            _ => None,
        };
        if let Some(kind) = kind {
            let mut hwnd = DESKTOP_OSD_HWNDS[active_desk as usize].load(Ordering::Relaxed);
            if hwnd == 0 {
                hwnd = DESKTOP_OSD_HWNDS[1].load(Ordering::Relaxed);
            }
            if hwnd != 0 {
                if wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN {
                    let _ = PostMessageW(
                        HWND(hwnd as *mut _),
                        WM_APP + kind as u32,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
                return LRESULT(1);
            }
        } else if wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN {
            // If user is currently in Settings or recording hotkeys, pause all global hotkeys
            if is_hotkeys_paused() {
                return CallNextHookEx(None, code, wparam, lparam);
            }

            // OmniDesk Window Summon / Peek Hotkey (Peek & Return)
            if SUMMON_HOTKEY_ENABLED.load(Ordering::Relaxed) {
                let want_mods = SUMMON_HOTKEY_MODS.load(Ordering::Relaxed);
                let want_vk = SUMMON_HOTKEY_VK.load(Ordering::Relaxed);
                if want_vk != 0 && kb.vkCode == want_vk {
                    let held = held_mods_mask(kb.flags.0);
                    if held == want_mods {
                        let now = windows::Win32::System::SystemInformation::GetTickCount();
                        let last = LAST_SUMMON_TOGGLE_TICK.load(Ordering::Relaxed);
                        if now.wrapping_sub(last) >= 30 && !SUMMON_KEY_HELD.swap(true, Ordering::Relaxed) {
                            LAST_SUMMON_TOGGLE_TICK.store(now, Ordering::Relaxed);
                            post_summon();
                        }
                        return LRESULT(1);
                    }
                }
            }

            // Taskbar Visibility Toggle Hotkey
            if TASKBAR_HOTKEY_ENABLED.load(Ordering::Relaxed) {
                let want_mods = TASKBAR_HOTKEY_MODS.load(Ordering::Relaxed);
                let want_vk = TASKBAR_HOTKEY_VK.load(Ordering::Relaxed);
                if want_vk != 0 && kb.vkCode == want_vk {
                    let held = held_mods_mask(kb.flags.0);
                    if held == want_mods {
                        let now = windows::Win32::System::SystemInformation::GetTickCount();
                        let last = LAST_TASKBAR_TOGGLE_TICK.load(Ordering::Relaxed);
                        // Instant 0ms toggle on keypress; 30ms guard to prevent typematic repeat and switch chatter
                        if now.wrapping_sub(last) >= 30 && !TASKBAR_KEY_HELD.swap(true, Ordering::Relaxed) {
                            LAST_TASKBAR_TOGGLE_TICK.store(now, Ordering::Relaxed);
                            toggle_taskbar();
                        }
                        return LRESULT(1);
                    }
                }
            }

            // desk-switch keys: configured digit/F-key with exactly the configured modifiers held
            let use_fk = SWITCH_FKEYS.load(Ordering::Relaxed);
            let n = if use_fk {
                if (0x70..=0x79).contains(&kb.vkCode) { Some((kb.vkCode - 0x70 + 1) as u32) } else { None }
            } else {
                if (0x31..=0x39).contains(&kb.vkCode) {
                    Some((kb.vkCode - 0x31 + 1) as u32)
                } else if kb.vkCode == 0x30 {
                    Some(10) // '0' key maps to Desktop 10
                } else {
                    None
                }
            };
            if let Some(n) = n {
                let want = SWITCH_MODS.load(Ordering::Relaxed) & 0xF;
                let held = held_mods_mask(kb.flags.0);
                if held == want {
                    // suppress key auto-repeat
                    let now = windows::Win32::System::SystemInformation::GetTickCount();
                    let last = LAST_SWITCH_TICK.load(Ordering::Relaxed);
                    if now.wrapping_sub(last) > 250 {
                        LAST_SWITCH_TICK.store(now, Ordering::Relaxed);
                        post_switch(n);
                    }
                    return LRESULT(1);
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

unsafe fn ensure_endpoint() -> Option<IAudioEndpointVolume> {
    ENDPOINT.with(|slot| {
        if let Some(ep) = slot.borrow().as_ref() {
            // stale device handle (default endpoint changed) — detect via a cheap call
            if ep.GetMasterVolumeLevelScalar().is_ok() {
                return Some(ep.clone());
            }
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()?;
        let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
        *slot.borrow_mut() = Some(ep.clone());
        Some(ep)
    })
}

unsafe fn apply_kind(kind: i32) {
    let Some(ep) = ensure_endpoint() else { return };
    if kind == VOL_MUTE {
        let muted = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        let _ = ep.SetMute(BOOL(!muted as i32), std::ptr::null());
    } else {
        let _ = ep.SetMute(BOOL(0), std::ptr::null());
        let cur = ep.GetMasterVolumeLevelScalar().unwrap_or(0.0);
        let delta = if kind == VOL_UP { 0.02 } else { -0.02 };
        let next = ((cur + delta) * 100.0).round() / 100.0;
        let next = next.clamp(0.0, 1.0);
        let _ = ep.SetMasterVolumeLevelScalar(next, std::ptr::null());
    }
}

pub struct VolumeOsd {
    hwnd: HWND,
    desktop_id: u32,
}

impl VolumeOsd {
    pub unsafe fn new(desktop_id: u32) -> Option<VolumeOsd> {
        let h_instance = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
            .unwrap_or_default()
            .into();
        let h_cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();

        let class_name = w!("OmniDesk_Volume_OSD");
        let mut wcx = WNDCLASSEXW::default();
        wcx.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wcx.lpfnWndProc = Some(volume_osd_wnd_proc);
        wcx.lpszClassName = class_name;
        wcx.hInstance = h_instance;
        wcx.hCursor = h_cursor;
        let _ = RegisterClassExW(&wcx);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!("OmniDesk Volume"),
            WS_POPUP,
            0, 0, 10, 10,
            HWND(std::ptr::null_mut()),
            None,
            None,
            None,
        )
        .ok()?;

        register_desktop_osd(desktop_id, hwnd);
        OSD_HWND.set(hwnd.0 as isize);
        let dpi = GetDpiForWindow(hwnd).max(96);
        DPI.set(dpi);
        let w = (BASE_W * dpi as f32 / 96.0).round() as i32;
        let h = (BASE_H * dpi as f32 / 96.0).round() as i32;
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, w, h, SWP_NOACTIVATE);

        Some(VolumeOsd { hwnd, desktop_id })
    }

    pub unsafe fn destroy(&mut self) {
        if !self.hwnd.0.is_null() {
            unregister_desktop_osd(self.desktop_id);
            OSD_HWND.set(0);
            let _ = DestroyWindow(self.hwnd);
            self.hwnd = HWND::default();
        }
    }
}

unsafe extern "system" fn volume_osd_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            paint_osd(hwnd, hdc);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == OSD_TIMER_ID => {
            let _ = KillTimer(hwnd, OSD_TIMER_ID);
            let _ = ShowWindow(hwnd, SW_HIDE);
            LRESULT(0)
        }
        m if (WM_APP..WM_APP + 3).contains(&m) => {
            apply_kind((m - WM_APP) as i32);
            show_osd(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_DESTROY => {
            let _ = KillTimer(hwnd, OSD_TIMER_ID);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_osd(hwnd: HWND) {
    let dpi = DPI.get();
    let w = (BASE_W * dpi as f32 / 96.0).round() as i32;
    let h = (BASE_H * dpi as f32 / 96.0).round() as i32;
    let screen_w = GetSystemMetrics(SM_CXSCREEN);
    let screen_h = GetSystemMetrics(SM_CYSCREEN);

    // Exact Windows 11 Center Flyout: horizontally centered on screen
    let x = (screen_w - w) / 2;
    let mut y = screen_h - h - 64;

    if let Ok(tb) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
        if !tb.0.is_null() {
            let mut tr = RECT::default();
            if GetWindowRect(tb, &mut tr).is_ok() && tr.bottom > tr.top {
                // Above the bottom taskbar
                if tr.top > 0 && tr.top < screen_h {
                    y = tr.top - h - 16;
                }
            }
        }
    }

    // Windows 11 Fluent rounded pill region
    let radius = (16.0 * dpi as f32 / 96.0).round() as i32;
    let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, radius * 2, radius * 2);
    let _ = SetWindowRgn(hwnd, rgn, true);

    let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    let _ = ShowWindow(hwnd, SW_SHOWNA);
    let _ = InvalidateRect(hwnd, None, false);
    let _ = SetTimer(hwnd, OSD_TIMER_ID, OSD_HIDE_MS as u32, None);
}

unsafe fn paint_osd(hwnd: HWND, hdc: HDC) {
    let mut crc = RECT::default();
    let _ = GetClientRect(hwnd, &mut crc);
    let w = crc.right;
    let h = crc.bottom;
    let dpi = DPI.get();
    let f = |v: f32| (v * dpi as f32 / 96.0).round() as i32;

    // Fluent dark background #1c1c1f
    let bg_rc = RECT { left: 0, top: 0, right: w, bottom: h };
    let bg = CreateSolidBrush(COLORREF(0x001F1C1C));
    let _ = FillRect(hdc, &bg_rc, bg);
    let _ = DeleteObject(bg);

    // 1px subtle rounded border #38383e
    let border = CreateSolidBrush(COLORREF(0x003E3838));
    let _ = FrameRect(hdc, &bg_rc, border);
    let _ = DeleteObject(border);

    let (level, muted) = ENDPOINT.with(|slot| {
        slot.borrow().as_ref().map(|ep| {
            let lvl = ep.GetMasterVolumeLevelScalar().unwrap_or(0.0);
            let mu = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            (lvl, mu)
        })
        .unwrap_or((0.0, false))
    });

    SetBkMode(hdc, TRANSPARENT);

    // Windows 11 Adaptive Volume Glyph
    let glyph: u16 = if muted || level <= 0.001 {
        0xE74F // Mute
    } else if level <= 0.33 {
        0xE993 // Low
    } else if level <= 0.66 {
        0xE994 // Medium
    } else {
        0xE995 // High
    };

    let mut glyph_txt: Vec<u16> = vec![glyph, 0];
    let font_name = w!("Segoe MDL2 Assets");
    let hfont_icon = CreateFontW(
        -f(18.0), 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, PCWSTR(font_name.as_ptr()),
    );
    let old_font = SelectObject(hdc, hfont_icon);
    SetTextColor(hdc, if muted { COLORREF(0x00807870) } else { COLORREF(0x00FFFFFF) });
    let mut grc = RECT { left: f(12.0), top: 0, right: f(42.0), bottom: h };
    let _ = DrawTextW(hdc, &mut glyph_txt, &mut grc, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
    let _ = SelectObject(hdc, old_font);
    let _ = DeleteObject(hfont_icon);

    // Track Bar: centered vertically in the 48px pill (thickness 6px)
    let bar_l = f(48.0);
    let bar_r = w - f(60.0);
    let bar_t = (h - f(6.0)) / 2;
    let bar_b = bar_t + f(6.0);

    let track = CreateSolidBrush(COLORREF(0x00383333));
    let track_rc = RECT { left: bar_l, top: bar_t, right: bar_r, bottom: bar_b };
    let _ = FillRect(hdc, &track_rc, track);
    let _ = DeleteObject(track);

    if level > 0.001 && !muted {
        let fill_w = ((bar_r - bar_l) as f32 * level).round() as i32;
        let fill = CreateSolidBrush(COLORREF(0x00F8BD38)); // Vivid Cyan Accent #38bdf8
        let fill_rc = RECT { left: bar_l, top: bar_t, right: bar_l + fill_w, bottom: bar_b };
        let _ = FillRect(hdc, &fill_rc, fill);
        let _ = DeleteObject(fill);
    }

    // Percent Text: Segoe UI Variable Text (semi-bold 13px)
    let pct = if muted { "0%".to_string() } else { format!("{}%", (level * 100.0).round() as i32) };
    let mut pct_txt: Vec<u16> = pct.encode_utf16().chain(std::iter::once(0)).collect();
    let font_name2 = w!("Segoe UI");
    let hfont_text = CreateFontW(
        -f(13.0), 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0, 0, 0, 0, 0, 0, PCWSTR(font_name2.as_ptr()),
    );
    let old_font2 = SelectObject(hdc, hfont_text);
    SetTextColor(hdc, COLORREF(0x00FFFFFF));
    let mut trc = RECT { left: w - f(56.0), top: 0, right: w - f(12.0), bottom: h };
    let _ = DrawTextW(hdc, &mut pct_txt, &mut trc, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
    let _ = SelectObject(hdc, old_font2);
    let _ = DeleteObject(hfont_text);
}
