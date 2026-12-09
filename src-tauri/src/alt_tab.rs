use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAKED, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateRoundRectRgn,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect, GetDC,
    InvalidateRect, ReleaseDC, SelectObject, SetBkMode, SetBrushOrgEx, SetStretchBltMode,
    SetTextColor, SetWindowRgn, StretchBlt, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_NORMAL, FW_SEMIBOLD,
    HALFTONE, HBITMAP, HDC, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
    VARIABLE_PITCH,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow,
    DrawIconEx, EnumWindows, GetClassNameW, GetClientRect, GetForegroundWindow,
    GetSystemMetrics, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsHungAppWindow, IsIconic,
    IsWindow, IsWindowVisible, KillTimer, LoadCursorW, LoadIconW, PostMessageW, RegisterClassExW,
    SendMessageTimeoutW, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow,
    DI_NORMAL, GWL_EXSTYLE, GWL_STYLE, GW_OWNER, HICON, HWND_TOPMOST, IDC_ARROW, IDI_APPLICATION,
    ICON_BIG, ICON_SMALL2, KBDLLHOOKSTRUCT, SMTO_ABORTIFHUNG, SMTO_BLOCK, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE,
    WNDCLASSEXW, WS_CHILD, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, WM_APP, WM_DESTROY, WM_ERASEBKGND, WM_GETICON, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
};

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, hdc_blt: HDC, n_flags: u32) -> BOOL;
    fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: BOOL) -> BOOL;
    fn SetFocus(hwnd: HWND) -> HWND;
    fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
}

const PW_RENDERFULLCONTENT: u32 = 0x00000002;

// Custom Alt-Tab messages
pub const WM_ALTTAB_STEP: u32 = WM_APP + 50;   // wparam: 1 = forward, 2 = backward
pub const WM_ALTTAB_COMMIT: u32 = WM_APP + 51; // release Alt -> activate selected
pub const WM_ALTTAB_CANCEL: u32 = WM_APP + 52; // Esc -> cancel

// Global registry of per-desktop Alt-Tab HWNDs (indices 1..=10).
static DESKTOP_ALTTAB_HWNDS: [AtomicIsize; 11] = [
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

// Active desktop where Alt-Tab is currently open (0 = none, 2..=4 = open on that desk)
static ALTTAB_ACTIVE_DESK: AtomicU32 = AtomicU32::new(0);
static ALTTAB_HELD: AtomicBool = AtomicBool::new(false);

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

pub struct WindowCandidate {
    pub hwnd: HWND,
    pub title: String,
    pub icon: Option<HICON>,
    pub own_icon: bool,
    pub thumbnail: Option<HBITMAP>,
}

impl Drop for WindowCandidate {
    fn drop(&mut self) {
        unsafe {
            if let Some(hbm) = self.thumbnail.take() {
                let _ = DeleteObject(hbm);
            }
            if self.own_icon {
                if let Some(icon) = self.icon.take() {
                    let _ = DestroyIcon(icon);
                }
            }
        }
    }
}

struct AltTabState {
    desktop_id: u32,
    hwnd: HWND,
    is_showing: bool,
    windows: Vec<WindowCandidate>,
    selected_index: usize,
    font_title: HFONT,
    font_empty: HFONT,
    dpi: u32,
}

thread_local! {
    static STATE: RefCell<Option<AltTabState>> = const { RefCell::new(None) };
}

pub struct AltTabOverlay {
    pub desktop_id: u32,
    pub hwnd: HWND,
}

impl AltTabOverlay {
    pub fn new(desktop_id: u32) -> Option<Self> {
        if desktop_id < 2 || desktop_id > 10 {
            return None;
        }

        unsafe {
            let hmod = HINSTANCE(
                windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                    .unwrap_or_default()
                    .0,
            );
            let class_name = format!("OmniDesk_AltTab_{desktop_id}\0");
            let class_utf16: Vec<u16> = class_name.encode_utf16().collect();

            let mut wcx = WNDCLASSEXW::default();
            wcx.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wcx.lpfnWndProc = Some(alttab_wndproc);
            wcx.hInstance = hmod;
            wcx.hCursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
            wcx.lpszClassName = PCWSTR(class_utf16.as_ptr());

            let _ = RegisterClassExW(&wcx);

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(class_utf16.as_ptr()),
                w!("OmniDesk AltTab"),
                WS_POPUP,
                -10000,
                -10000,
                100,
                100,
                None,
                None,
                hmod,
                None,
            );

            let hwnd = match hwnd {
                Ok(h) if !h.0.is_null() => h,
                _ => return None,
            };

            // Enable Windows 11 rounded corners on the popup window
            let corner_pref = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner_pref as *const _ as *const _,
                std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            );

            let dpi = GetDpiForWindow(hwnd);
            let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };

            let font_title = CreateFontW(
                -(13.0 * scale).round() as i32,
                0,
                0,
                0,
                FW_SEMIBOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                VARIABLE_PITCH.0 as u32,
                w!("Segoe UI"),
            );

            let font_empty = CreateFontW(
                -(14.0 * scale).round() as i32,
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                VARIABLE_PITCH.0 as u32,
                w!("Segoe UI"),
            );

            STATE.with(|slot| {
                *slot.borrow_mut() = Some(AltTabState {
                    desktop_id,
                    hwnd,
                    is_showing: false,
                    windows: Vec::new(),
                    selected_index: 0,
                    font_title,
                    font_empty,
                    dpi: if dpi == 0 { 96 } else { dpi },
                });
            });

            DESKTOP_ALTTAB_HWNDS[desktop_id as usize].store(hwnd.0 as isize, Ordering::SeqCst);
            Some(AltTabOverlay { desktop_id, hwnd })
        }
    }

    pub fn destroy(&mut self) {
        DESKTOP_ALTTAB_HWNDS[self.desktop_id as usize].store(0, Ordering::SeqCst);
        if ALTTAB_ACTIVE_DESK.load(Ordering::Relaxed) == self.desktop_id {
            ALTTAB_ACTIVE_DESK.store(0, Ordering::SeqCst);
        }

        STATE.with(|slot| {
            if let Some(state) = slot.borrow_mut().take() {
                unsafe {
                    let _ = DeleteObject(state.font_title);
                    let _ = DeleteObject(state.font_empty);
                    let _ = DestroyWindow(state.hwnd);
                }
            }
        });
    }
}

// Low-level hook dispatcher called from volume_osd's WH_KEYBOARD_LL hook.
// Returns true if the key event was intercepted and should be swallowed.
pub unsafe fn handle_ll_key(
    code: i32,
    wparam: WPARAM,
    kb: &KBDLLHOOKSTRUCT,
    active_desk: u32,
) -> bool {
    if code < 0 {
        return false;
    }

    let is_held = ALTTAB_HELD.load(Ordering::Relaxed);
    let held_desk = ALTTAB_ACTIVE_DESK.load(Ordering::Relaxed);

    let effective_desk = if is_held && (1..=10).contains(&held_desk) {
        held_desk
    } else {
        active_desk
    };

    if effective_desk < 1 || effective_desk > 10 {
        return false;
    }

    let target_hwnd = DESKTOP_ALTTAB_HWNDS[effective_desk as usize].load(Ordering::Relaxed);
    if target_hwnd == 0 {
        return false;
    }

    let is_active = ALTTAB_ACTIVE_DESK.load(Ordering::Relaxed) == effective_desk;
    let msg_type = wparam.0 as u32;
    let is_down = msg_type == WM_KEYDOWN || msg_type == WM_SYSKEYDOWN;
    let is_up = msg_type == WM_KEYUP || msg_type == WM_SYSKEYUP;

    if is_down {
        if kb.vkCode == 0x09 {
            // VK_TAB
            let alt_down = (crate::volume_osd::held_mods_mask(kb.flags.0) & 0x1 != 0)
                || (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x12) as u16 & 0x8000 != 0);
            if alt_down {
                ALTTAB_HELD.store(true, Ordering::SeqCst);
                ALTTAB_ACTIVE_DESK.store(effective_desk, Ordering::SeqCst);
                let shift_down = (crate::volume_osd::held_mods_mask(kb.flags.0) & 0x4) != 0;
                let step_val = if shift_down { 2usize } else { 1usize };
                let _ = PostMessageW(
                    HWND(target_hwnd as *mut _),
                    WM_ALTTAB_STEP,
                    WPARAM(step_val),
                    LPARAM(0),
                );
                return true; // Swallow Tab
            }
        } else if kb.vkCode == 0x1B && (is_active || is_held) {
            // VK_ESCAPE while switcher is open -> cancel
            ALTTAB_HELD.store(false, Ordering::SeqCst);
            ALTTAB_ACTIVE_DESK.store(0, Ordering::SeqCst);
            let _ = PostMessageW(
                HWND(target_hwnd as *mut _),
                WM_ALTTAB_CANCEL,
                WPARAM(0),
                LPARAM(0),
            );
            return true;
        }
    } else if is_up {
        // Alt key released: VK_MENU (0x12), VK_LMENU (0xA4), VK_RMENU (0xA5)
        if kb.vkCode == 0x12 || kb.vkCode == 0xA4 || kb.vkCode == 0xA5 {
            if ALTTAB_HELD.swap(false, Ordering::SeqCst) {
                let desk = ALTTAB_ACTIVE_DESK.swap(0, Ordering::SeqCst);
                let target = if (1..=10).contains(&desk) {
                    DESKTOP_ALTTAB_HWNDS[desk as usize].load(Ordering::Relaxed)
                } else {
                    target_hwnd
                };
                if target != 0 {
                    let _ = PostMessageW(
                        HWND(target as *mut _),
                        WM_ALTTAB_COMMIT,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }
    }

    false
}

unsafe extern "system" fn alttab_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER => {
            if wparam.0 == 999 {
                let alt_pressed = (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x12) as u16 & 0x8000) != 0;
                if !alt_pressed {
                    STATE.with(|slot| {
                        let mut guard = slot.borrow_mut();
                        if let Some(state) = guard.as_mut() {
                            handle_commit(state);
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_ALTTAB_STEP => {
            let direction = wparam.0 as usize; // 1 = forward, 2 = backward
            STATE.with(|slot| {
                let mut guard = slot.borrow_mut();
                if let Some(state) = guard.as_mut() {
                    handle_step(state, direction);
                }
            });
            LRESULT(0)
        }
        WM_ALTTAB_COMMIT => {
            STATE.with(|slot| {
                let mut guard = slot.borrow_mut();
                if let Some(state) = guard.as_mut() {
                    handle_commit(state);
                }
            });
            LRESULT(0)
        }
        WM_ALTTAB_CANCEL => {
            STATE.with(|slot| {
                let mut guard = slot.borrow_mut();
                if let Some(state) = guard.as_mut() {
                    handle_cancel(state);
                }
            });
            LRESULT(0)
        }
        WM_PAINT => {
            STATE.with(|slot| {
                let guard = slot.borrow();
                if let Some(state) = guard.as_ref() {
                    paint_alttab(state);
                }
            });
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1), // Anti-flicker double buffering
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            STATE.with(|slot| {
                let mut guard = slot.borrow_mut();
                if let Some(state) = guard.as_mut() {
                    if let Some(hovered) = hit_test_card(state, x, y) {
                        if hovered != state.selected_index {
                            state.selected_index = hovered;
                            let _ = InvalidateRect(hwnd, None, false);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            STATE.with(|slot| {
                let mut guard = slot.borrow_mut();
                if let Some(state) = guard.as_mut() {
                    if let Some(clicked) = hit_test_card(state, x, y) {
                        state.selected_index = clicked;
                        handle_commit(state);
                    }
                }
            });
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// Enumeration filter for genuine top-level windows on this desktop
unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<HWND>);

    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }

    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;

    if (style & WS_CHILD.0) != 0 {
        return BOOL(1);
    }

    let is_tool = (ex_style & WS_EX_TOOLWINDOW.0) != 0;
    let is_app = (ex_style & WS_EX_APPWINDOW.0) != 0;
    if is_tool && !is_app {
        return BOOL(1);
    }

    let owner = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
    if !owner.0.is_null() && !is_app {
        return BOOL(1);
    }

    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return BOOL(1);
    }

    let mut buf = vec![0u16; (len + 1) as usize];
    GetWindowTextW(hwnd, &mut buf);
    let title = String::from_utf16_lossy(&buf[..len as usize]);

    if title.is_empty()
        || title == "Program Manager"
        || title == "OmniDesk"
        || title == "OmniDesk Volume"
        || title == "OmniDesk AltTab"
    {
        return BOOL(1);
    }

    let mut cls_buf = [0u16; 128];
    let cls_len = GetClassNameW(hwnd, &mut cls_buf);
    let class_name = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
    if class_name == "Shell_TrayWnd"
        || class_name == "Progman"
        || class_name == "WorkerW"
        || class_name == "TopLevelWindowForOverflowXamlIsland"
    {
        return BOOL(1);
    }

    // Check DWM cloaked status (skips background/virtual suspended windows)
    let mut cloaked: u32 = 0;
    let _ = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut _ as *mut _,
        std::mem::size_of::<u32>() as u32,
    );
    if cloaked != 0 {
        return BOOL(1);
    }

    let is_minimized = IsIconic(hwnd).as_bool();
    if !is_minimized {
        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_ok() {
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if w < 50 || h < 50 {
                return BOOL(1);
            }
        }
    }

    list.push(hwnd);
    BOOL(1)
}

unsafe fn handle_step(state: &mut AltTabState, direction: usize) {
    if !state.is_showing {
        // Enumerate windows
        let mut raw_hwnds: Vec<HWND> = Vec::new();
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut raw_hwnds as *mut _ as isize));

        if raw_hwnds.is_empty() {
            return;
        }

        // Calculate layout & thumbnail dimensions for capture
        let layout = compute_layout(raw_hwnds.len(), state.dpi);
        let thumb_w = layout.thumb_w;
        let thumb_h = layout.thumb_h;

        let mut windows = Vec::new();
        for hwnd in raw_hwnds {
            let len = GetWindowTextLengthW(hwnd);
            let mut buf = vec![0u16; (len + 1) as usize];
            GetWindowTextW(hwnd, &mut buf);
            let title = String::from_utf16_lossy(&buf[..len as usize]);

            let (icon, own_icon) = get_window_icon(hwnd);
            let thumbnail = capture_window_thumbnail(hwnd, thumb_w, thumb_h);

            windows.push(WindowCandidate {
                hwnd,
                title,
                icon,
                own_icon,
                thumbnail,
            });
        }

        state.windows = windows;
        state.is_showing = true;
        ALTTAB_ACTIVE_DESK.store(state.desktop_id, Ordering::SeqCst);

        // Alt+Tab: if >= 2 windows, select index 1 (the previous active window)
        // If 1 window, select index 0
        state.selected_index = if state.windows.len() >= 2 { 1 } else { 0 };

        // Position and display window
        update_window_geometry(state);
        let _ = ShowWindow(state.hwnd, SW_SHOWNOACTIVATE);
        let _ = InvalidateRect(state.hwnd, None, false);
        let _ = SetTimer(state.hwnd, 999, 30, None);
    } else {
        if state.windows.is_empty() {
            return;
        }
        let count = state.windows.len();
        if direction == 1 {
            // Forward
            state.selected_index = (state.selected_index + 1) % count;
        } else {
            // Backward (Shift+Tab)
            state.selected_index = (state.selected_index + count - 1) % count;
        }
        let _ = InvalidateRect(state.hwnd, None, false);
    }
}

unsafe fn handle_commit(state: &mut AltTabState) {
    let _ = KillTimer(state.hwnd, 999);
    ALTTAB_HELD.store(false, Ordering::SeqCst);
    ALTTAB_ACTIVE_DESK.store(0, Ordering::SeqCst);
    if !state.is_showing {
        return;
    }
    state.is_showing = false;
    let _ = ShowWindow(state.hwnd, SW_HIDE);

    if !state.windows.is_empty() && state.selected_index < state.windows.len() {
        let target_hwnd = state.windows[state.selected_index].hwnd;
        activate_window(target_hwnd);
    }

    state.windows.clear();
}

unsafe fn handle_cancel(state: &mut AltTabState) {
    let _ = KillTimer(state.hwnd, 999);
    ALTTAB_HELD.store(false, Ordering::SeqCst);
    ALTTAB_ACTIVE_DESK.store(0, Ordering::SeqCst);
    if !state.is_showing {
        return;
    }
    state.is_showing = false;
    let _ = ShowWindow(state.hwnd, SW_HIDE);
    state.windows.clear();
}

extern "system" {
    fn SwitchToThisWindow(hwnd: HWND, f_alt_tab: BOOL);
}

unsafe fn activate_window(hwnd: HWND) {
    if !IsWindow(hwnd).as_bool() {
        return;
    }

    let cur_thread = windows::Win32::System::Threading::GetCurrentThreadId();
    let fg_hwnd = GetForegroundWindow();
    let fg_thread = if !fg_hwnd.0.is_null() {
        GetWindowThreadProcessId(fg_hwnd, None)
    } else {
        0
    };
    let target_thread = GetWindowThreadProcessId(hwnd, None);

    // 1. Attach to current foreground thread to borrow its foreground lock
    if fg_thread != 0 && fg_thread != cur_thread {
        let _ = AttachThreadInput(cur_thread, fg_thread, BOOL(1));
    }
    if target_thread != 0 && target_thread != cur_thread {
        let _ = AttachThreadInput(cur_thread, target_thread, BOOL(1));
    }

    // 2. Restore target window if minimized
    if IsIconic(hwnd).as_bool() {
        let _ = ShowWindow(hwnd, SW_RESTORE);
    } else {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }

    // 3. Official Windows Alt-Tab window switcher API (restores and brings to front)
    SwitchToThisWindow(hwnd, BOOL(1));
    let _ = BringWindowToTop(hwnd);
    let _ = SetForegroundWindow(hwnd);

    // 4. Detach threads
    if fg_thread != 0 && fg_thread != cur_thread {
        let _ = AttachThreadInput(cur_thread, fg_thread, BOOL(0));
    }
    if target_thread != 0 && target_thread != cur_thread {
        let _ = AttachThreadInput(cur_thread, target_thread, BOOL(0));
    }
}

struct LayoutMetrics {
    cols: usize,
    rows: usize,
    card_w: i32,
    card_h: i32,
    thumb_w: i32,
    thumb_h: i32,
    gap: i32,
    pad: i32,
    total_w: i32,
    total_h: i32,
}

fn compute_layout(count: usize, dpi: u32) -> LayoutMetrics {
    let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
    let count = count.max(1);

    let (cols, rows) = if count <= 5 {
        (count, 1)
    } else if count <= 10 {
        ((count + 1) / 2, 2)
    } else {
        (((count + 2) / 3).min(6), 3)
    };

    let card_w = (230.0 * scale).round() as i32;
    let card_h = (165.0 * scale).round() as i32;
    let thumb_w = card_w - (16.0 * scale).round() as i32;
    let thumb_h = (112.0 * scale).round() as i32;
    let gap = (12.0 * scale).round() as i32;
    let pad = (16.0 * scale).round() as i32;

    let total_w = pad * 2 + (cols as i32 * card_w) + ((cols as i32 - 1).max(0) * gap);
    let total_h = pad * 2 + (rows as i32 * card_h) + ((rows as i32 - 1).max(0) * gap);

    LayoutMetrics {
        cols,
        rows,
        card_w,
        card_h,
        thumb_w,
        thumb_h,
        gap,
        pad,
        total_w,
        total_h,
    }
}

unsafe fn update_window_geometry(state: &mut AltTabState) {
    let layout = compute_layout(state.windows.len(), state.dpi);
    let screen_w = GetSystemMetrics(SM_CXSCREEN);
    let screen_h = GetSystemMetrics(SM_CYSCREEN);

    let x = (screen_w - layout.total_w) / 2;
    let y = (screen_h - layout.total_h) / 2;

    let _ = SetWindowPos(
        state.hwnd,
        HWND_TOPMOST,
        x,
        y,
        layout.total_w,
        layout.total_h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );

    // Rounded region for main window
    let scale = state.dpi as f32 / 96.0;
    let corner_r = (16.0 * scale).round() as i32;
    let rgn = CreateRoundRectRgn(0, 0, layout.total_w + 1, layout.total_h + 1, corner_r, corner_r);
    let _ = SetWindowRgn(state.hwnd, rgn, true);
}

fn hit_test_card(state: &AltTabState, x: i32, y: i32) -> Option<usize> {
    let layout = compute_layout(state.windows.len(), state.dpi);
    for (i, _) in state.windows.iter().enumerate() {
        let col = i % layout.cols;
        let row = i / layout.cols;
        let card_x = layout.pad + col as i32 * (layout.card_w + layout.gap);
        let card_y = layout.pad + row as i32 * (layout.card_h + layout.gap);
        if x >= card_x && x <= card_x + layout.card_w && y >= card_y && y <= card_y + layout.card_h {
            return Some(i);
        }
    }
    None
}

unsafe fn get_window_icon(hwnd: HWND) -> (Option<HICON>, bool) {
    // 1. WM_GETICON (ICON_BIG)
    let mut res: usize = 0;
    let _ = SendMessageTimeoutW(
        hwnd,
        WM_GETICON,
        WPARAM(ICON_BIG as usize),
        LPARAM(0),
        SMTO_ABORTIFHUNG | SMTO_BLOCK,
        80,
        Some(&mut res as *mut _ as *mut _),
    );
    if res != 0 {
        return (Some(HICON(res as *mut _)), false);
    }

    // 2. WM_GETICON (ICON_SMALL2)
    let mut res2: usize = 0;
    let _ = SendMessageTimeoutW(
        hwnd,
        WM_GETICON,
        WPARAM(ICON_SMALL2 as usize),
        LPARAM(0),
        SMTO_ABORTIFHUNG | SMTO_BLOCK,
        80,
        Some(&mut res2 as *mut _ as *mut _),
    );
    if res2 != 0 {
        return (Some(HICON(res2 as *mut _)), false);
    }

    // 3. GetClassLongPtrW (GCLP_HICON = -14)
    let hicon = windows::Win32::UI::WindowsAndMessaging::GetClassLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GET_CLASS_LONG_INDEX(-14));
    if hicon != 0 {
        return (Some(HICON(hicon as *mut _)), false);
    }

    // 4. Default application icon
    if let Ok(icon) = LoadIconW(None, IDI_APPLICATION) {
        return (Some(icon), false);
    }

    (None, false)
}

unsafe fn capture_window_thumbnail(hwnd: HWND, target_w: i32, target_h: i32) -> Option<HBITMAP> {
    if IsIconic(hwnd).as_bool() || IsHungAppWindow(hwnd).as_bool() {
        return None;
    }

    let mut rc = RECT::default();
    if GetWindowRect(hwnd, &mut rc).is_err() {
        return None;
    }
    let src_w = rc.right - rc.left;
    let src_h = rc.bottom - rc.top;
    if src_w <= 20 || src_h <= 20 {
        return None;
    }

    let hdc_screen = GetDC(None);
    let hdc_mem_src = CreateCompatibleDC(hdc_screen);
    let hbm_src = CreateCompatibleBitmap(hdc_screen, src_w, src_h);
    let old_src = SelectObject(hdc_mem_src, hbm_src);

    let ok = PrintWindow(hwnd, hdc_mem_src, PW_RENDERFULLCONTENT).as_bool();
    if !ok {
        SelectObject(hdc_mem_src, old_src);
        let _ = DeleteObject(hbm_src);
        let _ = DeleteDC(hdc_mem_src);
        let _ = ReleaseDC(None, hdc_screen);
        return None;
    }

    // Scale aspect-fitted into target_w x target_h
    let hdc_mem_dst = CreateCompatibleDC(hdc_screen);
    let hbm_dst = CreateCompatibleBitmap(hdc_screen, target_w, target_h);
    let old_dst = SelectObject(hdc_mem_dst, hbm_dst);

    // Card thumbnail background: dark obsidian
    let bg_brush = CreateSolidBrush(rgb(20, 20, 23));
    let rc_dst = RECT {
        left: 0,
        top: 0,
        right: target_w,
        bottom: target_h,
    };
    FillRect(hdc_mem_dst, &rc_dst, bg_brush);
    let _ = DeleteObject(bg_brush);

    let aspect_src = src_w as f32 / src_h as f32;
    let aspect_dst = target_w as f32 / target_h as f32;
    let (fit_w, fit_h, off_x, off_y) = if aspect_src > aspect_dst {
        let fw = target_w;
        let fh = (target_w as f32 / aspect_src).round() as i32;
        (fw, fh, 0, (target_h - fh) / 2)
    } else {
        let fh = target_h;
        let fw = (target_h as f32 * aspect_src).round() as i32;
        (fw, fh, (target_w - fw) / 2, 0)
    };

    SetStretchBltMode(hdc_mem_dst, HALFTONE);
    let _ = SetBrushOrgEx(hdc_mem_dst, 0, 0, None);
    let _ = StretchBlt(
        hdc_mem_dst,
        off_x,
        off_y,
        fit_w,
        fit_h,
        hdc_mem_src,
        0,
        0,
        src_w,
        src_h,
        SRCCOPY,
    );

    SelectObject(hdc_mem_src, old_src);
    let _ = DeleteObject(hbm_src);
    let _ = DeleteDC(hdc_mem_src);

    SelectObject(hdc_mem_dst, old_dst);
    let _ = DeleteDC(hdc_mem_dst);
    let _ = ReleaseDC(None, hdc_screen);

    Some(hbm_dst)
}

unsafe fn paint_alttab(state: &AltTabState) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(state.hwnd, &mut ps);

    let mut rc_client = RECT::default();
    let _ = GetClientRect(state.hwnd, &mut rc_client);
    let w = rc_client.right - rc_client.left;
    let h = rc_client.bottom - rc_client.top;

    let mem_dc = CreateCompatibleDC(hdc);
    let mem_bm = CreateCompatibleBitmap(hdc, w, h);
    let old_bm = SelectObject(mem_dc, mem_bm);

    let scale = state.dpi as f32 / 96.0;

    // 1. Fluent acrylic dark slate background (#18181b = RGB 24, 24, 27)
    let bg_brush = CreateSolidBrush(rgb(24, 24, 27));
    FillRect(mem_dc, &rc_client, bg_brush);
    let _ = DeleteObject(bg_brush);

    // Subtle 1px outer border (#2e3440 = RGB 46, 52, 64)
    let border_brush = CreateSolidBrush(rgb(46, 52, 64));
    FrameRect(mem_dc, &rc_client, border_brush);
    let _ = DeleteObject(border_brush);

    let layout = compute_layout(state.windows.len(), state.dpi);

    if state.windows.is_empty() {
        // Empty state message
        SetBkMode(mem_dc, TRANSPARENT);
        SetTextColor(mem_dc, rgb(148, 163, 184)); // #94a3b8
        let old_font = SelectObject(mem_dc, state.font_empty);
        let mut msg_utf16: Vec<u16> = crate::i18n::no_open_windows(crate::i18n::current_lang())
            .encode_utf16()
            .collect();
        let _ = DrawTextW(
            mem_dc,
            &mut msg_utf16,
            &mut rc_client,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(mem_dc, old_font);
    } else {
        let old_font = SelectObject(mem_dc, state.font_title);
        SetBkMode(mem_dc, TRANSPARENT);

        let thumb_w = layout.thumb_w;
        let thumb_h = layout.thumb_h;
        let bar_h = layout.card_h - thumb_h - (12.0 * scale).round() as i32;

        for (i, win) in state.windows.iter().enumerate() {
            let col = i % layout.cols;
            let row = i / layout.cols;

            let card_x = layout.pad + col as i32 * (layout.card_w + layout.gap);
            let card_y = layout.pad + row as i32 * (layout.card_h + layout.gap);

            let is_selected = i == state.selected_index;

            let rc_card = RECT {
                left: card_x,
                top: card_y,
                right: card_x + layout.card_w,
                bottom: card_y + layout.card_h,
            };

            // Card background & border
            let (card_bg_color, card_border_color) = if is_selected {
                (rgb(39, 39, 44), rgb(56, 189, 248)) // #38bdf8 Windows 11 cyan accent
            } else {
                (rgb(32, 32, 35), rgb(48, 48, 54))
            };

            let card_bg_brush = CreateSolidBrush(card_bg_color);
            FillRect(mem_dc, &rc_card, card_bg_brush);
            let _ = DeleteObject(card_bg_brush);

            let card_border_brush = CreateSolidBrush(card_border_color);
            FrameRect(mem_dc, &rc_card, card_border_brush);
            if is_selected {
                // Thicker 2px accent frame for selected card
                let rc_inner = RECT {
                    left: rc_card.left + 1,
                    top: rc_card.top + 1,
                    right: rc_card.right - 1,
                    bottom: rc_card.bottom - 1,
                };
                FrameRect(mem_dc, &rc_inner, card_border_brush);
            }
            let _ = DeleteObject(card_border_brush);

            // Thumbnail area
            let thumb_x = card_x + ((layout.card_w - thumb_w) / 2);
            let thumb_y = card_y + (8.0 * scale).round() as i32;
            let rc_thumb = RECT {
                left: thumb_x,
                top: thumb_y,
                right: thumb_x + thumb_w,
                bottom: thumb_y + thumb_h,
            };

            if let Some(hbm) = win.thumbnail {
                let hdc_thumb = CreateCompatibleDC(mem_dc);
                let old_th_bm = SelectObject(hdc_thumb, hbm);
                let _ = BitBlt(mem_dc, thumb_x, thumb_y, thumb_w, thumb_h, hdc_thumb, 0, 0, SRCCOPY);
                SelectObject(hdc_thumb, old_th_bm);
                let _ = DeleteDC(hdc_thumb);
            } else {
                // Fallback: centered prominent application icon
                let placeholder_brush = CreateSolidBrush(rgb(20, 20, 23));
                FillRect(mem_dc, &rc_thumb, placeholder_brush);
                let _ = DeleteObject(placeholder_brush);

                if let Some(icon) = win.icon {
                    let icon_size = (48.0 * scale).round() as i32;
                    let icon_x = thumb_x + (thumb_w - icon_size) / 2;
                    let icon_y = thumb_y + (thumb_h - icon_size) / 2;
                    let _ = DrawIconEx(
                        mem_dc,
                        icon_x,
                        icon_y,
                        icon,
                        icon_size,
                        icon_size,
                        0,
                        None,
                        DI_NORMAL,
                    );
                }
            }

            // Thumbnail border
            let thumb_border_brush = CreateSolidBrush(rgb(40, 40, 46));
            FrameRect(mem_dc, &rc_thumb, thumb_border_brush);
            let _ = DeleteObject(thumb_border_brush);

            // Bottom bar: App icon (18x18) + Title text
            let bar_y = thumb_y + thumb_h + (4.0 * scale).round() as i32;
            let mini_icon_size = (18.0 * scale).round() as i32;
            let mini_icon_x = card_x + (10.0 * scale).round() as i32;
            let mini_icon_y = bar_y + (bar_h - mini_icon_size) / 2;

            if let Some(icon) = win.icon {
                let _ = DrawIconEx(
                    mem_dc,
                    mini_icon_x,
                    mini_icon_y,
                    icon,
                    mini_icon_size,
                    mini_icon_size,
                    0,
                    None,
                    DI_NORMAL,
                );
            }

            let text_x = mini_icon_x + mini_icon_size + (8.0 * scale).round() as i32;
            let text_w = (card_x + layout.card_w - (10.0 * scale).round() as i32) - text_x;
            let mut rc_text = RECT {
                left: text_x,
                top: bar_y,
                right: text_x + text_w,
                bottom: bar_y + bar_h,
            };

            let text_color = if is_selected {
                rgb(248, 250, 252) // #f8fafc
            } else {
                rgb(148, 163, 184) // #94a3b8
            };
            SetTextColor(mem_dc, text_color);

            let mut title_utf16: Vec<u16> = win.title.encode_utf16().collect();
            title_utf16.push(0);
            let _ = DrawTextW(
                mem_dc,
                &mut title_utf16,
                &mut rc_text,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }

        SelectObject(mem_dc, old_font);
    }

    // Blit to screen
    let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);

    SelectObject(mem_dc, old_bm);
    let _ = DeleteObject(mem_bm);
    let _ = DeleteDC(mem_dc);
    let _ = EndPaint(state.hwnd, &ps);
}
