use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Mutex;
use winreg::enums::*;
use winreg::RegKey;
use windows::core::{w, Interface, PCSTR, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateFontW, CreateSolidBrush, CreateCompatibleBitmap, CreateCompatibleDC,
    DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect, GetDC, GetObjectW,
    InvalidateRect, ReleaseDC, ScreenToClient, SelectObject, SetBkMode, SetBrushOrgEx,
    SetStretchBltMode, SetTextColor, StretchBlt,
    DT_CENTER, DT_END_ELLIPSIS, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FW_BOLD, FW_NORMAL,
    FW_SEMIBOLD, HALFTONE, HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromFile, GdipCreateHBITMAPFromBitmap, GdipDisposeImage, GdiplusStartup,
    GdiplusStartupInput, GpBitmap, Status,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    IPersistFile, STGM_READ,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW, GetProcAddress};
use windows::Win32::System::StationsAndDesktops::{EnumDesktopWindows, SetThreadDesktop, HDESK};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    CreateProcessW, GetCurrentThreadId, CREATE_NEW_CONSOLE, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, RegisterHotKey, TrackMouseEvent, UnregisterHotKey,
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, TME_LEAVE,
    TRACKMOUSEEVENT, VK_F1, VK_F2, VK_F3, VK_F4, VK_TAB,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_PublicDesktop, IShellLinkW, KNOWN_FOLDER_FLAG, SHFILEINFOW,
    SHGetFileInfoW, SHGetKnownFolderPath, SHGFI_ICON, SHGFI_LARGEICON, ShellLink, SLGP_UNCPRIORITY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, DrawIconEx,
    DI_NORMAL, FindWindowExW, FindWindowW, GetClientRect, GetForegroundWindow, GetMessageW,
    GetSystemMetrics, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, HICON, IsIconic, IsWindowVisible, KillTimer, LoadCursorW,
    PostQuitMessage, PostThreadMessageW, RegisterClassExW, SetForegroundWindow, SetParent,
    SetTimer, SetWindowPos, ShowWindow, GetWindowThreadProcessId, TranslateMessage, CS_DBLCLKS,
    GWL_EXSTYLE, GWL_STYLE, HWND_BOTTOM, HWND_TOP, HWND_TOPMOST, IDC_ARROW, SM_CXICON,
    SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_MINIMIZE, SW_RESTORE,
    SW_SHOW, WINDOWPOS, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_HOTKEY, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_TIMER, WM_WINDOWPOSCHANGING,
    WNDCLASSEXW, WS_CHILD, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, WS_VISIBLE,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SafeHwnd(pub isize);
unsafe impl Send for SafeHwnd {}
unsafe impl Sync for SafeHwnd {}

impl From<HWND> for SafeHwnd {
    fn from(h: HWND) -> Self {
        SafeHwnd(h.0 as isize)
    }
}

impl From<SafeHwnd> for HWND {
    fn from(s: SafeHwnd) -> Self {
        HWND(s.0 as *mut c_void)
    }
}

struct CompanionThreadEntry {
    desktop_id: u32,
    thread_id: u32,
    join_handle: Option<std::thread::JoinHandle<()>>,
}

static COMPANION_THREADS: Mutex<Vec<CompanionThreadEntry>> = Mutex::new(Vec::new());

const TASKBAR_H: i32 = 44;

#[derive(Clone)]
struct DesktopIcon {
    label: String,
    target: String,
    args: String,
    icon: isize,
}

struct WallpaperState {
    desktop_id: u32,
    hovered: i32,
    selected: i32,
    icons: Vec<DesktopIcon>,
    has_wall: bool,
    bg_dc: isize,
    bg_hbmp: isize,
    frame_dc: isize,
    frame_hbmp: isize,
    sw: i32,
    sh: i32,
}

static WALLPAPER_STATES: Mutex<Vec<(isize, WallpaperState)>> = Mutex::new(Vec::new());

#[derive(Clone)]
struct TaskWindow {
    hwnd: SafeHwnd,
    title: String,
    is_active: bool,
    is_minimized: bool,
}

struct TaskbarState {
    desktop_id: u32,
    hovered_elem: i32,
    tasks: Vec<TaskWindow>,
    clock_text: String,
    start_menu_open: bool,
    hwnd_start_menu: SafeHwnd,
}

static TASKBAR_STATES: Mutex<Vec<(isize, TaskbarState)>> = Mutex::new(Vec::new());

pub fn stop_companion(desktop_id: u32) {
    let entry = {
        let mut lock = COMPANION_THREADS.lock().unwrap();
        if let Some(pos) = lock.iter().position(|e| e.desktop_id == desktop_id) {
            Some(lock.remove(pos))
        } else {
            None
        }
    };
    if let Some(mut e) = entry {
        unsafe {
            let _ = PostThreadMessageW(e.thread_id, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(h) = e.join_handle.take() {
            let _ = h.join();
        }
    }
}

pub fn stop_all_companions() {
    let entries = {
        let mut lock = COMPANION_THREADS.lock().unwrap();
        std::mem::take(&mut *lock)
    };
    for e in entries.iter() {
        unsafe {
            let _ = PostThreadMessageW(e.thread_id, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    for mut e in entries {
        if let Some(h) = e.join_handle.take() {
            let _ = h.join();
        }
    }
}

// Desk-switcher pill (1 2 3 4 | РУС | ✕) — a child of the real Shell_TrayWnd
// taskbar on secondary desktops (left of TrayNotifyWnd), plus a janitor that
// keeps the floating CTF language bar hidden. Never floats as a fallback.
static SWITCHER_THREADS: Mutex<Vec<CompanionThreadEntry>> = Mutex::new(Vec::new());

pub fn spawn_switcher(desktop_id: u32, hdesk_val: isize) {
    {
        let lock = SWITCHER_THREADS.lock().unwrap();
        if lock.iter().any(|e| e.desktop_id == desktop_id) {
            return;
        }
    }

    let (tx, rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let hdesk = HDESK(hdesk_val as *mut c_void);
        unsafe {
            if SetThreadDesktop(hdesk).is_err() {
                let _ = tx.send(0);
                return;
            }
            let tid = GetCurrentThreadId();
            let _ = tx.send(tid);
            run_switcher_loop(desktop_id);
        }
    });

    let tid = rx.recv().unwrap_or(0);
    if tid != 0 {
        let mut lock = SWITCHER_THREADS.lock().unwrap();
        lock.push(CompanionThreadEntry {
            desktop_id,
            thread_id: tid,
            join_handle: Some(handle),
        });
    }
}

pub fn stop_switcher(desktop_id: u32) {
    let entry = {
        let mut lock = SWITCHER_THREADS.lock().unwrap();
        if let Some(pos) = lock.iter().position(|e| e.desktop_id == desktop_id) {
            Some(lock.remove(pos))
        } else {
            None
        }
    };
    if let Some(mut e) = entry {
        unsafe {
            let _ = PostThreadMessageW(e.thread_id, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(h) = e.join_handle.take() {
            let _ = h.join();
        }
    }
}

pub fn stop_all_switchers() {
    let entries = {
        let mut lock = SWITCHER_THREADS.lock().unwrap();
        std::mem::take(&mut *lock)
    };
    for e in entries.iter() {
        unsafe {
            let _ = PostThreadMessageW(e.thread_id, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    for mut e in entries {
        if let Some(h) = e.join_handle.take() {
            let _ = h.join();
        }
    }
}

pub fn spawn_companion(desktop_id: u32, hdesk_val: isize) {
    {
        let lock = COMPANION_THREADS.lock().unwrap();
        if lock.iter().any(|e| e.desktop_id == desktop_id) {
            return;
        }
    }

    let (tx, rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let hdesk = HDESK(hdesk_val as *mut c_void);
        unsafe {
            if SetThreadDesktop(hdesk).is_err() {
                let _ = tx.send(0);
                return;
            }
            // COM (STA) for IShellLink resolution on this thread
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let tid = GetCurrentThreadId();
            let _ = tx.send(tid);
            run_companion_loop(desktop_id);
        }
    });

    let tid = rx.recv().unwrap_or(0);
    if tid != 0 {
        let mut lock = COMPANION_THREADS.lock().unwrap();
        lock.push(CompanionThreadEntry {
            desktop_id,
            thread_id: tid,
            join_handle: Some(handle),
        });
    }
}

unsafe fn run_companion_loop(desktop_id: u32) {
    let screen_w = GetSystemMetrics(SM_CXSCREEN);
    let screen_h = GetSystemMetrics(SM_CYSCREEN);
    let h_instance = GetModuleHandleW(None).unwrap_or_default().into();
    let h_cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();

    // 1. Fullscreen Wallpaper Host Window
    let wall_class_name = w!("OmniDesk_Wallpaper_Host");
    let mut wcx_wall = WNDCLASSEXW::default();
    wcx_wall.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
    wcx_wall.lpfnWndProc = Some(wallpaper_wnd_proc);
    wcx_wall.lpszClassName = wall_class_name;
    wcx_wall.hInstance = h_instance;
    wcx_wall.hCursor = h_cursor;
    wcx_wall.style = CS_DBLCLKS;
    let _ = RegisterClassExW(&wcx_wall);

    let taskbar_h = TASKBAR_H;
    let hwnd_wall = CreateWindowExW(
        windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
        wall_class_name,
        w!("OmniDesk_Wallpaper"),
        WS_POPUP | WS_VISIBLE,
        0, 0, screen_w, screen_h - taskbar_h,
        HWND(std::ptr::null_mut()),
        None,
        None,
        Some(desktop_id as *const c_void),
    ).unwrap_or(HWND(std::ptr::null_mut()));

    if !hwnd_wall.0.is_null() {
        let _ = SetWindowPos(
            hwnd_wall,
            HWND_BOTTOM,
            0, 0, screen_w, screen_h - taskbar_h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }

    // 2. Start Menu Popup Window
    let start_class_name = w!("OmniDesk_StartMenu_Class");
    let mut wcx_start = WNDCLASSEXW::default();
    wcx_start.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
    wcx_start.lpfnWndProc = Some(start_menu_wnd_proc);
    wcx_start.lpszClassName = start_class_name;
    wcx_start.hInstance = h_instance;
    wcx_start.hCursor = h_cursor;
    let _ = RegisterClassExW(&wcx_start);

    let start_menu_w = 260i32;
    let start_menu_h = 310i32;
    let start_menu_x = 4i32;
    let start_menu_y = screen_h - taskbar_h - start_menu_h - 4;

    let hwnd_start_menu = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        start_class_name,
        w!("OmniDesk_StartMenu"),
        WS_POPUP,
        start_menu_x, start_menu_y, start_menu_w, start_menu_h,
        HWND(std::ptr::null_mut()),
        None,
        None,
        Some(desktop_id as *const c_void),
    ).unwrap_or(HWND(std::ptr::null_mut()));

    // 3. Full-Width Bottom Taskbar Window
    let taskbar_class_name = w!("OmniDesk_Taskbar_Class");
    let mut wcx_bar = WNDCLASSEXW::default();
    wcx_bar.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
    wcx_bar.lpfnWndProc = Some(taskbar_wnd_proc);
    wcx_bar.lpszClassName = taskbar_class_name;
    wcx_bar.hInstance = h_instance;
    wcx_bar.hCursor = h_cursor;
    let _ = RegisterClassExW(&wcx_bar);

    let hwnd_taskbar = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        taskbar_class_name,
        w!("OmniDesk_Taskbar"),
        WS_POPUP | WS_VISIBLE,
        0, screen_h - taskbar_h, screen_w, taskbar_h,
        HWND(std::ptr::null_mut()),
        None,
        None,
        Some(desktop_id as *const c_void),
    ).unwrap_or(HWND(std::ptr::null_mut()));

    if !hwnd_taskbar.0.is_null() {
        let _ = SetWindowPos(
            hwnd_taskbar,
            HWND_TOPMOST,
            0, screen_h - taskbar_h, screen_w, taskbar_h,
            SWP_SHOWWINDOW,
        );
        // Link start menu hwnd to taskbar state
        let hwnd_key = hwnd_taskbar.0 as isize;
        let mut lock = TASKBAR_STATES.lock().unwrap();
        if let Some((_, st)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
            st.hwnd_start_menu = SafeHwnd::from(hwnd_start_menu);
        }
    }

    // Register Alt+1..4 hotkeys for fast switching on this desktop thread
    let settings = crate::desktop_manager::get_settings();
    let mut mods = HOT_KEY_MODIFIERS(0);
    if settings.alt { mods |= MOD_ALT; }
    if settings.control { mods |= MOD_CONTROL; }
    if settings.shift { mods |= MOD_SHIFT; }
    if settings.windows { mods |= MOD_WIN; }
    mods |= MOD_NOREPEAT;

    let keys = if settings.use_function_keys {
        [VK_F1.0 as u32, VK_F2.0 as u32, VK_F3.0 as u32, VK_F4.0 as u32]
    } else {
        ['1' as u32, '2' as u32, '3' as u32, '4' as u32]
    };

    for i in 0..4 {
        let _ = RegisterHotKey(HWND(std::ptr::null_mut()), 101 + i as i32, mods, keys[i]);
    }

    // Register Alt+Tab hotkey for cycling windows on this secondary desktop!
    let _ = RegisterHotKey(HWND(std::ptr::null_mut()), 201, MOD_ALT, VK_TAB.0 as u32);

    // Message loop
    let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
    while GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0).as_bool() {
        if msg.message == WM_HOTKEY {
            let id = msg.wParam.0 as i32;
            if (101..=104).contains(&id) {
                let target_desk = (id - 100) as u32;
                let _ = crate::desktop_manager::switch_to_desktop(target_desk);
            } else if id == 201 {
                // Alt+Tab window cycling on this desktop!
                cycle_desktop_windows(hwnd_taskbar);
            }
        } else if msg.message == WM_CLOSE {
            break;
        }

        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    for i in 0..4 {
        let _ = UnregisterHotKey(HWND(std::ptr::null_mut()), 101 + i as i32);
    }
    let _ = UnregisterHotKey(HWND(std::ptr::null_mut()), 201);

    if !hwnd_start_menu.0.is_null() {
        let _ = DestroyWindow(hwnd_start_menu);
    }
    if !hwnd_taskbar.0.is_null() {
        let _ = DestroyWindow(hwnd_taskbar);
    }
    if !hwnd_wall.0.is_null() {
        let _ = DestroyWindow(hwnd_wall);
    }
}

// ---- Desk-switcher pill: child of the real Shell_TrayWnd taskbar ----

const SWITCHER_BASE_W: i32 = 240;
const SWITCHER_BASE_H: i32 = 40;

#[derive(Default)]
struct SwitcherRt {
    embedded: bool,
    hovered: i32,
}

static SWITCHER_RUNTIME: Mutex<Vec<(isize, SwitcherRt)>> = Mutex::new(Vec::new());

// Reparent the pill into the per-desktop explorer's Shell_TrayWnd, anchored
// just left of TrayNotifyWnd. Called every timer tick until it succeeds.
unsafe fn try_embed_pill(hwnd: HWND) -> bool {
    let taskbar = match FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
        Ok(h) if !h.0.is_null() => h,
        _ => return false,
    };
    let mut crc = RECT::default();
    if GetClientRect(taskbar, &mut crc).is_err() || crc.bottom < 32 {
        return false;
    }
    let h = (crc.bottom - 8).clamp(30, 44);
    let width = SWITCHER_BASE_W * h / SWITCHER_BASE_H;

    let mut anchor_x = crc.right - 12 - width;
    if let Ok(notify) = FindWindowExW(taskbar, HWND::default(), w!("TrayNotifyWnd"), PCWSTR::null()) {
        let mut wr = RECT::default();
        if GetWindowRect(notify, &mut wr).is_ok() {
            let mut p = POINT { x: wr.left, y: wr.top };
            if ScreenToClient(taskbar, &mut p).as_bool() && p.x > width + 12 {
                anchor_x = p.x - 8 - width;
            }
        }
    }

    if SetParent(hwnd, taskbar).is_err() {
        return false;
    }
    let _ = SetWindowPos(
        hwnd,
        HWND_TOP,
        anchor_x,
        (crc.bottom - h) / 2,
        width,
        h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    true
}

// The floating CTF language bar (CiceroUIWndFrame "TF_FloatingLangBar_WndTitle")
// appears because the secondary taskbar lacks an input indicator; our pill's
// РУС/ENG cell replaces it, so keep hiding the original on a timer.
unsafe fn hide_floating_langbar() {
    if let Ok(bar) = FindWindowW(w!("CiceroUIWndFrame"), w!("TF_FloatingLangBar_WndTitle")) {
        if IsWindowVisible(bar).as_bool() {
            let _ = ShowWindow(bar, SW_HIDE);
        }
    }
}

fn current_layout_label() -> &'static str {
    unsafe {
        // HKL of the foreground window's thread — the layout the user sees
        let fg = GetForegroundWindow();
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(fg, Some(&mut pid));
        let hkl = GetKeyboardLayout(tid);
        if !hkl.0.is_null() {
            let primary = (((hkl.0 as usize) & 0xFFFF) as u16) & 0x03FF;
            crate::i18n::companion_layout_label(crate::i18n::current_lang(), primary)
        } else {
            "??"
        }
    }
}

unsafe fn run_switcher_loop(desktop_id: u32) {
    let _ = desktop_id;
    let h_instance = GetModuleHandleW(None).unwrap_or_default().into();
    let h_cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();

    let class_name = w!("OmniDesk_Switcher_Pill");
    let mut wcx = WNDCLASSEXW::default();
    wcx.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
    wcx.lpfnWndProc = Some(switcher_wnd_proc);
    wcx.lpszClassName = class_name;
    wcx.hInstance = h_instance;
    wcx.hCursor = h_cursor;
    let _ = RegisterClassExW(&wcx);

    // Created hidden: shown only after being reparented into Shell_TrayWnd.
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class_name,
        w!("OmniDesk_Switcher"),
        WS_POPUP,
        0, 0, SWITCHER_BASE_W, SWITCHER_BASE_H,
        HWND(std::ptr::null_mut()),
        None,
        None,
        Some(desktop_id as *const c_void),
    ).unwrap_or(HWND(std::ptr::null_mut()));

    if hwnd.0.is_null() {
        return;
    }

    let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
    while GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0).as_bool() {
        if msg.message == WM_CLOSE {
            break;
        }
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    let _ = DestroyWindow(hwnd);
}

fn hit_test_switcher(x: i32, w: i32) -> i32 {
    let s = w as f32 / SWITCHER_BASE_W as f32;
    let f = |v: f32| (v * s).round() as i32;
    if (f(6.0)..=f(40.0)).contains(&x) { return 1; }
    if (f(44.0)..=f(78.0)).contains(&x) { return 2; }
    if (f(82.0)..=f(116.0)).contains(&x) { return 3; }
    if (f(120.0)..=f(154.0)).contains(&x) { return 4; }
    if (f(210.0)..=f(234.0)).contains(&x) { return 200; }
    -1
}

unsafe extern "system" fn switcher_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let hwnd_key = hwnd.0 as isize;
    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_CREATE => {
            SWITCHER_RUNTIME.lock().unwrap().push((hwnd_key, SwitcherRt::default()));
            let _ = SetTimer(hwnd, 1, 300, None);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == 1 {
                let mut embedded_now = false;
                {
                    let mut lock = SWITCHER_RUNTIME.lock().unwrap();
                    if let Some((_, rt)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                        if !rt.embedded {
                            rt.embedded = try_embed_pill(hwnd);
                            embedded_now = rt.embedded;
                        }
                    }
                }
                hide_floating_langbar();
                if embedded_now {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let mut crc = RECT::default();
            let _ = GetClientRect(hwnd, &mut crc);
            let hit = hit_test_switcher(x, crc.right);
            let mut changed = false;
            {
                let mut lock = SWITCHER_RUNTIME.lock().unwrap();
                if let Some((_, rt)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                    if rt.hovered != hit {
                        rt.hovered = hit;
                        changed = true;
                    }
                }
            }
            if changed {
                let _ = InvalidateRect(hwnd, None, false);
            }
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let mut changed = false;
            {
                let mut lock = SWITCHER_RUNTIME.lock().unwrap();
                if let Some((_, rt)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                    if rt.hovered != -1 {
                        rt.hovered = -1;
                        changed = true;
                    }
                }
            }
            if changed {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let mut crc = RECT::default();
            let _ = GetClientRect(hwnd, &mut crc);
            let hit = hit_test_switcher(x, crc.right);
            if (1..=4).contains(&hit) {
                let _ = crate::desktop_manager::switch_to_desktop(hit as u32);
            } else if hit == 200 {
                let _ = crate::desktop_manager::switch_to_desktop(1);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let hovered = SWITCHER_RUNTIME.lock().unwrap()
                .iter().find(|(h, _)| *h == hwnd_key)
                .map(|(_, rt)| rt.hovered)
                .unwrap_or(-1);
            paint_switcher_pill(hwnd, hdc, hovered);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, 1);
            SWITCHER_RUNTIME.lock().unwrap().retain(|(h, _)| *h != hwnd_key);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_switcher_pill(hwnd: HWND, hdc: HDC, hovered: i32) {
    let active = crate::desktop_manager::active_desktop_id() as i32;
    let mut crc = RECT::default();
    let _ = GetClientRect(hwnd, &mut crc);
    let w = crc.right;
    let h = crc.bottom;
    let s = w as f32 / SWITCHER_BASE_W as f32;
    let f = |v: f32| (v * s).round() as i32;
    let y_off = (h - f(40.0)) / 2;

    let bg_rc = RECT { left: 0, top: 0, right: w, bottom: h };
    let bg = CreateSolidBrush(COLORREF(0x001A130F));
    let _ = FillRect(hdc, &bg_rc, bg);
    let _ = DeleteObject(bg);
    let border = CreateSolidBrush(COLORREF(0x003E2F23));
    let _ = FrameRect(hdc, &bg_rc, border);
    let _ = DeleteObject(border);

    SetBkMode(hdc, TRANSPARENT);
    let font_h = f(13.0).max(9);
    let font_name = w!("Segoe UI Variable Text");
    let hfont = CreateFontW(
        -font_h, 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0,
        0, 0, 0, 0, 0, PCWSTR(font_name.as_ptr()),
    );
    let old_font = SelectObject(hdc, hfont);

    for i in 1..=4i32 {
        let left = f(6.0) + (i - 1) * f(38.0);
        let mut rc = RECT {
            left,
            top: y_off + f(6.0),
            right: left + f(34.0),
            bottom: y_off + f(34.0),
        };
        let is_active = i == active;
        let is_hov = hovered == i;
        let bg_color = if is_active {
            COLORREF(0x00C78402)
        } else if is_hov {
            COLORREF(0x003B2A1B)
        } else {
            COLORREF(0x00241A12)
        };
        let b = CreateSolidBrush(bg_color);
        let _ = FillRect(hdc, &rc, b);
        let _ = DeleteObject(b);

        SetTextColor(hdc, if is_active { COLORREF(0x00000000) } else { COLORREF(0x00FAF8F5) });
        let mut txt: Vec<u16> = format!("{}", i).encode_utf16().chain(std::iter::once(0)).collect();
        let _ = DrawTextW(hdc, &mut txt, &mut rc, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
    }

    let sep = CreateSolidBrush(COLORREF(0x0033261C));
    for sx in [f(156.0), f(206.0)] {
        let sep_rc = RECT { left: sx, top: y_off + f(8.0), right: sx + 1, bottom: y_off + f(32.0) };
        let _ = FillRect(hdc, &sep_rc, sep);
    }
    let _ = DeleteObject(sep);

    // Layout cell — live РУС/ENG, replaces the suppressed floating CTF bar
    {
        let mut rc = RECT {
            left: f(160.0),
            top: y_off + f(6.0),
            right: f(204.0),
            bottom: y_off + f(34.0),
        };
        SetTextColor(hdc, COLORREF(0x00D9CFCE));
        let mut txt: Vec<u16> = current_layout_label().encode_utf16().chain(std::iter::once(0)).collect();
        let _ = DrawTextW(hdc, &mut txt, &mut rc, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
    }

    {
        let mut rc = RECT {
            left: f(210.0),
            top: y_off + f(6.0),
            right: f(234.0),
            bottom: y_off + f(34.0),
        };
        let is_hov = hovered == 200;
        let b = CreateSolidBrush(if is_hov { COLORREF(0x002626DC) } else { COLORREF(0x00201610) });
        let _ = FillRect(hdc, &rc, b);
        let _ = DeleteObject(b);
        SetTextColor(hdc, if is_hov { COLORREF(0x00FFFFFF) } else { COLORREF(0x007171F8) });
        let mut txt: Vec<u16> = "✕".encode_utf16().chain(std::iter::once(0)).collect();
        let _ = DrawTextW(hdc, &mut txt, &mut rc, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
    }

    SelectObject(hdc, old_font);
    let _ = DeleteObject(hfont);
}

// Wallpaper Window Procedure (Background & subtle watermark)
unsafe extern "system" fn wallpaper_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let hwnd_key = hwnd.0 as isize;
    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_CREATE => {
            let create_struct = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            let desk_id = create_struct.lpCreateParams as usize as u32;
            let sw = GetSystemMetrics(SM_CXSCREEN);
            let sh = GetSystemMetrics(SM_CYSCREEN);
            let (bg_dc, bg_hbmp, frame_dc, frame_hbmp, has_wall) = build_wallpaper_buffers(sw, sh);
            let icons = load_desktop_icons();
            let mut lock = WALLPAPER_STATES.lock().unwrap();
            lock.push((hwnd_key, WallpaperState {
                desktop_id: if desk_id == 0 { 2 } else { desk_id },
                hovered: -1,
                selected: -1,
                icons,
                has_wall,
                bg_dc,
                bg_hbmp,
                frame_dc,
                frame_hbmp,
                sw,
                sh,
            }));
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_WINDOWPOSCHANGING => {
            let pos = &mut *(lparam.0 as *mut WINDOWPOS);
            pos.hwndInsertAfter = HWND_BOTTOM;
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let screen_h = GetSystemMetrics(SM_CYSCREEN);

            let need_redraw = {
                let mut lock = WALLPAPER_STATES.lock().unwrap();
                if let Some((_, st)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                    let hit = hit_test_wallpaper_icon(x, y, st.icons.len(), screen_h);
                    let changed = st.hovered != hit;
                    if changed {
                        st.hovered = hit;
                    }
                    changed
                } else {
                    false
                }
            };

            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);

            if need_redraw {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let need_redraw = {
                let mut lock = WALLPAPER_STATES.lock().unwrap();
                if let Some((_, st)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                    let changed = st.hovered != -1;
                    st.hovered = -1;
                    changed
                } else {
                    false
                }
            };
            if need_redraw {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let screen_h = GetSystemMetrics(SM_CYSCREEN);

            let need_redraw = {
                let mut lock = WALLPAPER_STATES.lock().unwrap();
                if let Some((_, st)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                    st.selected = hit_test_wallpaper_icon(x, y, st.icons.len(), screen_h);
                    st.hovered = st.selected;
                    true
                } else {
                    false
                }
            };

            // Clicking empty desktop hides the start menu
            hide_start_menu_for_desktop(
                WALLPAPER_STATES.lock().unwrap()
                    .iter().find(|(h, _)| *h == hwnd_key)
                    .map(|(_, st)| st.desktop_id)
                    .unwrap_or(2),
            );

            if need_redraw {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let screen_h = GetSystemMetrics(SM_CYSCREEN);

            let launch = {
                let lock = WALLPAPER_STATES.lock().unwrap();
                if let Some((_, st)) = lock.iter().find(|(h, _)| *h == hwnd_key) {
                    let hit = hit_test_wallpaper_icon(x, y, st.icons.len(), screen_h);
                    if hit >= 0 {
                        Some((st.desktop_id, st.icons[hit as usize].clone()))
                    } else {
                        None
                    }
                } else {
                    None
                }
            };

            if let Some((desk_id, ic)) = launch {
                launch_desktop_icon(desk_id, &ic);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);

            // Fully double-buffered frame: compose into memory DC, single BitBlt out
            {
                let lock = WALLPAPER_STATES.lock().unwrap();
                if let Some((_, st)) = lock.iter().find(|(h, _)| *h == hwnd_key) {
                    if st.bg_dc != 0 && st.frame_dc != 0 {
                        let bdc = HDC(st.bg_dc as *mut c_void);
                        let fdc = HDC(st.frame_dc as *mut c_void);
                        let _ = BitBlt(fdc, 0, 0, st.sw, st.sh, bdc, 0, 0, SRCCOPY);

                        // Desktop icons (DPI-scaled grid)
                        SetBkMode(fdc, TRANSPARENT);
                        let unit = GetSystemMetrics(SM_CXICON).max(32);
                        let cell_w = (76 * unit) / 32;
                        let cell_h = (92 * unit) / 32;
                        let margin = (14 * unit) / 32;
                        let font_h = (12 * unit) / 32;
                        let rows = (((st.sh - TASKBAR_H - 2 * margin) as f32) / cell_h as f32).floor().max(1.0) as i32;
                        let pad = (6 * unit) / 32;

                        let font_name = w!("Segoe UI Variable Text");
                        let hfont = CreateFontW(
                            font_h, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0,
                            0, 0, 0, 0, 0, PCWSTR(font_name.as_ptr()),
                        );
                        let old_font = SelectObject(fdc, hfont);

                        for (i, ic) in st.icons.iter().enumerate() {
                            let idx = i as i32;
                            let cx = margin + (idx / rows) * cell_w;
                            let cy = margin + (idx % rows) * cell_h;
                            let is_hov = st.hovered == idx;
                            let is_sel = st.selected == idx;

                            if is_hov || is_sel {
                                let cell = RECT { left: cx - pad, top: cy - pad, right: cx + cell_w - pad - 2, bottom: cy + cell_h - pad };
                                let fill = CreateSolidBrush(if is_sel { COLORREF(0x00A85D32) } else { COLORREF(0x00503F26) });
                                let _ = FillRect(fdc, &cell, fill);
                                let _ = DeleteObject(fill);
                                let border = CreateSolidBrush(COLORREF(0x00C78402));
                                let _ = FrameRect(fdc, &cell, border);
                                let _ = DeleteObject(border);
                            }

                            if ic.icon != 0 {
                                let _ = DrawIconEx(fdc, cx, cy, HICON(ic.icon as *mut c_void), unit, unit, 0, None, DI_NORMAL);
                            }

                            let label_top = cy + unit + 2;
                            let mut label_rc = RECT {
                                left: cx - (10 * unit) / 32,
                                top: label_top,
                                right: cx + cell_w - (10 * unit) / 32,
                                bottom: label_top + 2 * (font_h + 3),
                            };
                            let mut text: Vec<u16> = ic.label.encode_utf16().chain(std::iter::once(0)).collect();
                            let mut shadow_rc = label_rc;
                            shadow_rc.left += 1;
                            shadow_rc.top += 1;
                            shadow_rc.right += 1;
                            shadow_rc.bottom += 1;
                            SetTextColor(fdc, COLORREF(0x00000000));
                            let _ = DrawTextW(fdc, &mut text, &mut shadow_rc, DT_WORDBREAK | DT_CENTER | DT_END_ELLIPSIS);
                            SetTextColor(fdc, COLORREF(0x00FFFFFF));
                            let _ = DrawTextW(fdc, &mut text, &mut label_rc, DT_WORDBREAK | DT_CENTER | DT_END_ELLIPSIS);
                        }

                        SelectObject(fdc, old_font);
                        let _ = DeleteObject(hfont);

                        // Watermark only when there is no real wallpaper
                        if !st.has_wall {
                            paint_wallpaper_watermark(fdc, st.sw, st.sh, st.desktop_id);
                        }

                        let _ = BitBlt(hdc, 0, 0, st.sw, st.sh, fdc, 0, 0, SRCCOPY);
                    }
                }
            }

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            let mut lock = WALLPAPER_STATES.lock().unwrap();
            if let Some(pos) = lock.iter().position(|(h, _)| *h == hwnd_key) {
                let (_, st) = lock.remove(pos);
                unsafe {
                    if st.bg_dc != 0 {
                        let _ = DeleteDC(HDC(st.bg_dc as *mut c_void));
                    }
                    if st.bg_hbmp != 0 {
                        let _ = DeleteObject(HBITMAP(st.bg_hbmp as *mut c_void));
                    }
                    if st.frame_dc != 0 {
                        let _ = DeleteDC(HDC(st.frame_dc as *mut c_void));
                    }
                    if st.frame_hbmp != 0 {
                        let _ = DeleteObject(HBITMAP(st.frame_hbmp as *mut c_void));
                    }
                    for ic in st.icons {
                        if ic.icon != 0 {
                            let _ = DestroyIcon(HICON(ic.icon as *mut c_void));
                        }
                    }
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---- Wallpaper & desktop icons helpers ----

fn ensure_gdiplus() -> bool {
    static TOKEN: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *TOKEN.get_or_init(|| unsafe {
        let mut token: usize = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: windows::Win32::Foundation::BOOL(0),
            SuppressExternalCodecs: windows::Win32::Foundation::BOOL(0),
        };
        if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) == Status(0) {
            token
        } else {
            0
        }
    }) != 0
}

fn get_wallpaper_path() -> Option<PathBuf> {
    if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Control Panel\Desktop") {
        if let Ok(p) = key.get_value::<String, _>("Wallpaper") {
            let lower = p.to_lowercase();
            if p.len() > 4
                && (lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png") || lower.ends_with(".bmp"))
                && std::path::Path::new(&p).exists()
            {
                return Some(PathBuf::from(p));
            }
        }
    }
    let transcoded = std::env::var("APPDATA").ok()?;
    let p = PathBuf::from(transcoded).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
    if p.exists() {
        return Some(p);
    }
    None
}

unsafe fn build_wallpaper_buffers(sw: i32, sh: i32) -> (isize, isize, isize, isize, bool) {
    let hdc_screen = GetDC(HWND::default());
    let bg_dc = CreateCompatibleDC(hdc_screen);
    let bg_hbmp = CreateCompatibleBitmap(hdc_screen, sw, sh);
    SelectObject(bg_dc, HGDIOBJ(bg_hbmp.0));
    let frame_dc = CreateCompatibleDC(hdc_screen);
    let frame_hbmp = CreateCompatibleBitmap(hdc_screen, sw, sh);
    SelectObject(frame_dc, HGDIOBJ(frame_hbmp.0));
    let _ = ReleaseDC(HWND::default(), hdc_screen);

    // Flat fallback canvas
    let rc = RECT { left: 0, top: 0, right: sw, bottom: sh };
    let b = CreateSolidBrush(COLORREF(0x0017100D));
    let _ = FillRect(bg_dc, &rc, b);
    let _ = DeleteObject(b);

    let mut has_wall = false;
    if ensure_gdiplus() {
        if let Some(path) = get_wallpaper_path() {
            let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
            let mut bmp: *mut GpBitmap = std::ptr::null_mut();
            if GdipCreateBitmapFromFile(PCWSTR(wide.as_ptr()), &mut bmp) == Status(0) && !bmp.is_null() {
                let mut hbmp = HBITMAP::default();
                if GdipCreateHBITMAPFromBitmap(bmp, &mut hbmp, 0xFF000000) == Status(0) && !hbmp.is_invalid() {
                    let mut bm = windows::Win32::Graphics::Gdi::BITMAP::default();
                    if GetObjectW(
                        HGDIOBJ(hbmp.0),
                        std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAP>() as i32,
                        Some(&mut bm as *mut _ as *mut c_void),
                    ) != 0 && bm.bmWidth > 0 && bm.bmHeight > 0 {
                        // Aspect-fill composite, drawn once — never touched again during paints
                        let wall_dc = CreateCompatibleDC(bg_dc);
                        let old = SelectObject(wall_dc, HGDIOBJ(hbmp.0));
                        let scale = (sw as f32 / bm.bmWidth as f32).max(sh as f32 / bm.bmHeight as f32);
                        let dw = (bm.bmWidth as f32 * scale) as i32;
                        let dh = (bm.bmHeight as f32 * scale) as i32;
                        SetStretchBltMode(bg_dc, HALFTONE);
                        let _ = SetBrushOrgEx(bg_dc, 0, 0, None);
                        let _ = StretchBlt(bg_dc, (sw - dw) / 2, (sh - dh) / 2, dw, dh, wall_dc, 0, 0, bm.bmWidth, bm.bmHeight, SRCCOPY);
                        SelectObject(wall_dc, old);
                        let _ = DeleteDC(wall_dc);
                        has_wall = true;
                    }
                    let _ = DeleteObject(hbmp);
                }
                let _ = GdipDisposeImage(bmp as *mut windows::Win32::Graphics::GdiPlus::GpImage);
            }
        }
    }
    (bg_dc.0 as isize, bg_hbmp.0 as isize, frame_dc.0 as isize, frame_hbmp.0 as isize, has_wall)
}

unsafe fn paint_wallpaper_watermark(hdc: HDC, screen_w: i32, screen_h: i32, desk_id: u32) {
    SetBkMode(hdc, TRANSPARENT);
    let font_name = w!("Segoe UI Variable Display");
    let hfont_title = CreateFontW(
        32, 0, 0, 0, FW_BOLD.0 as i32, 0, 0, 0,
        0, 0, 0, 0, 0, PCWSTR(font_name.as_ptr()),
    );
    let old_font = SelectObject(hdc, hfont_title);
    SetTextColor(hdc, COLORREF(0x00473322));

    let lang = crate::i18n::current_lang();
    let mut rc_center = RECT { left: 0, top: screen_h / 2 - 50, right: screen_w, bottom: screen_h / 2 };
    let mut title_text: Vec<u16> = crate::i18n::wallpaper_title(lang, desk_id).encode_utf16().chain(std::iter::once(0)).collect();
    let _ = DrawTextW(hdc, &mut title_text, &mut rc_center, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

    let font_name_sub = w!("Segoe UI Variable Text");
    let hfont_sub = CreateFontW(
        15, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0,
        0, 0, 0, 0, 0, PCWSTR(font_name_sub.as_ptr()),
    );
    let _ = SelectObject(hdc, hfont_sub);
    let _ = DeleteObject(hfont_title);
    SetTextColor(hdc, COLORREF(0x00332418));
    let mut rc_sub = RECT { left: 0, top: screen_h / 2 + 5, right: screen_w, bottom: screen_h / 2 + 45 };
    let mut hint_text: Vec<u16> = crate::i18n::wallpaper_hint(lang).encode_utf16().chain(std::iter::once(0)).collect();
    let _ = DrawTextW(hdc, &mut hint_text, &mut rc_sub, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

    let _ = SelectObject(hdc, old_font);
    let _ = DeleteObject(hfont_sub);
}

fn utf16_buf_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

fn known_folder(fid: *const windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(fid, KNOWN_FOLDER_FLAG(0), None).ok()?;
        if p.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *p.0.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p.0, len));
        CoTaskMemFree(Some(p.0 as *const c_void));
        if s.is_empty() { None } else { Some(PathBuf::from(s)) }
    }
}

unsafe fn resolve_lnk(path: &str) -> Option<(String, String)> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let pf: IPersistFile = sl.cast().ok()?;
    pf.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;
    let mut path_buf = [0u16; 1024];
    let mut args_buf = [0u16; 1024];
    sl.GetPath(&mut path_buf, std::ptr::null_mut(), SLGP_UNCPRIORITY.0 as u32).ok()?;
    sl.GetArguments(&mut args_buf).ok()?;
    let target = utf16_buf_to_string(&path_buf);
    let args = utf16_buf_to_string(&args_buf);
    if target.is_empty() {
        None
    } else {
        Some((target, args))
    }
}

unsafe fn extract_icon(path: &str) -> isize {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut shfi = SHFILEINFOW::default();
    let res = SHGetFileInfoW(
        PCWSTR(wide.as_ptr()),
        FILE_FLAGS_AND_ATTRIBUTES(0x80),
        Some(&mut shfi),
        std::mem::size_of::<SHFILEINFOW>() as u32,
        SHGFI_ICON | SHGFI_LARGEICON,
    );
    if res == 0 {
        0
    } else {
        shfi.hIcon.0 as isize
    }
}

fn load_desktop_icons() -> Vec<DesktopIcon> {
    let mut icons = Vec::new();
    for dir in [known_folder(&FOLDERID_Desktop), known_folder(&FOLDERID_PublicDesktop)] {
        let Some(dir) = dir else { continue };
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
            let path_str = path.to_string_lossy().to_string();
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext == "lnk" {
                if let Some((target, args)) = unsafe { resolve_lnk(&path_str) } {
                    let icon = unsafe { extract_icon(&path_str) };
                    icons.push(DesktopIcon { label: name, target, args, icon });
                }
            } else if path.is_dir() {
                let icon = unsafe { extract_icon(&path_str) };
                icons.push(DesktopIcon { label: name, target: path_str, args: String::new(), icon });
            } else if path.is_file() && !ext.is_empty() {
                let icon = unsafe { extract_icon(&path_str) };
                icons.push(DesktopIcon { label: name, target: path_str, args: String::new(), icon });
            }
        }
    }
    icons
}

// Grid metrics in DPI-scaled pixels; unit = system icon size (32 at 96 DPI)
fn icon_metrics(screen_h: i32) -> (i32, i32, i32, i32, i32) {
    let unit = unsafe { GetSystemMetrics(SM_CXICON) }.max(32);
    let cell_w = (76 * unit) / 32;
    let cell_h = (92 * unit) / 32;
    let margin = (14 * unit) / 32;
    let rows = (((screen_h - TASKBAR_H - 2 * margin) as f32) / cell_h as f32).floor().max(1.0) as i32;
    (unit, cell_w, cell_h, margin, rows)
}

fn hit_test_wallpaper_icon(x: i32, y: i32, icon_count: usize, screen_h: i32) -> i32 {
    if x < 0 || y < 0 || icon_count == 0 {
        return -1;
    }
    let (_, cell_w, cell_h, margin, rows) = icon_metrics(screen_h);
    let pad = (6 * unsafe { GetSystemMetrics(SM_CXICON) }.max(32)) / 32;
    for i in 0..icon_count as i32 {
        let cx = margin + (i / rows) * cell_w;
        let cy = margin + (i % rows) * cell_h;
        if x >= cx - pad && x <= cx + cell_w - pad - 2 && y >= cy - pad && y <= cy + cell_h - pad {
            return i;
        }
    }
    -1
}

fn launch_desktop_icon(desktop_id: u32, ic: &DesktopIcon) {
    let lower = ic.target.to_lowercase();
    if lower.ends_with(".exe") {
        let exe = if ic.target.contains(' ') {
            format!("\"{}\"", ic.target)
        } else {
            ic.target.clone()
        };
        launch_tool(desktop_id, &exe, &ic.args);
    } else {
        // Folders and documents: separate explorer process keeps the window on this desktop
        launch_tool(desktop_id, "explorer.exe", &format!("/separate,\"{}\"", ic.target));
    }
}

fn hide_start_menu_for_desktop(desktop_id: u32) {
    let mut lock = TASKBAR_STATES.lock().unwrap();
    if let Some((_, st)) = lock.iter_mut().find(|(_, st)| st.desktop_id == desktop_id) {
        if st.start_menu_open {
            st.start_menu_open = false;
            let h = HWND::from(st.hwnd_start_menu);
            if !h.0.is_null() {
                unsafe {
                    let _ = ShowWindow(h, SW_HIDE);
                }
            }
        }
    }
}

// Full-Width Taskbar Window Procedure
unsafe extern "system" fn taskbar_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let hwnd_key = hwnd.0 as isize;

    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_CREATE => {
            let create_struct = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            let desk_id = create_struct.lpCreateParams as usize as u32;

            let mut lock = TASKBAR_STATES.lock().unwrap();
            lock.push((hwnd_key, TaskbarState {
                desktop_id: if desk_id == 0 { 2 } else { desk_id },
                hovered_elem: -1,
                tasks: Vec::new(),
                clock_text: format_clock(),
                start_menu_open: false,
                hwnd_start_menu: SafeHwnd(0),
            }));

            // Polling timer: 300ms for active windows and clock
            let _ = SetTimer(hwnd, 1, 300, None);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == 1 {
                let mut need_redraw = false;
                let active_tasks = enumerate_desktop_windows_for_taskbar(hwnd);
                let clk = format_clock();
                hide_floating_langbar();

                {
                    let mut lock = TASKBAR_STATES.lock().unwrap();
                    if let Some((_, st)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                        if st.clock_text != clk {
                            st.clock_text = clk;
                            need_redraw = true;
                        }
                        if tasks_changed(&st.tasks, &active_tasks) {
                            st.tasks = active_tasks;
                            need_redraw = true;
                        }
                    }
                }

                if need_redraw {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let screen_w = GetSystemMetrics(SM_CXSCREEN);

            let need_redraw = {
                let mut lock = TASKBAR_STATES.lock().unwrap();
                if let Some((_, st)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                    let hit = hit_test_taskbar(x, y, screen_w, st.tasks.len());
                    let changed = st.hovered_elem != hit;
                    if changed {
                        st.hovered_elem = hit;
                    }
                    changed
                } else {
                    false
                }
            };

            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);

            if need_redraw {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let mut need_redraw = false;
            {
                let mut lock = TASKBAR_STATES.lock().unwrap();
                if let Some((_, st)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                    if st.hovered_elem != -1 {
                        st.hovered_elem = -1;
                        need_redraw = true;
                    }
                }
            }
            if need_redraw {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let screen_w = GetSystemMetrics(SM_CXSCREEN);

            let (hit, my_desk, hwnd_menu, is_menu_open, tasks_snapshot) = {
                let mut lock = TASKBAR_STATES.lock().unwrap();
                if let Some((_, st)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                    let hit = hit_test_taskbar(x, y, screen_w, st.tasks.len());
                    (hit, st.desktop_id, HWND::from(st.hwnd_start_menu), st.start_menu_open, st.tasks.clone())
                } else {
                    (-1, 2, HWND(std::ptr::null_mut()), false, Vec::new())
                }
            };

            match hit {
                1 => {
                    // Toggle Start Menu
                    if !hwnd_menu.0.is_null() {
                        let will_open = !is_menu_open;
                        let _ = ShowWindow(hwnd_menu, if will_open { SW_SHOW } else { SW_HIDE });
                        let mut lock = TASKBAR_STATES.lock().unwrap();
                        if let Some((_, st)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                            st.start_menu_open = will_open;
                        }
                    }
                }
                2 => {
                    // CMD Prompt (forced conhost.exe to bypass Windows Terminal on Desktop 1)
                    launch_tool(my_desk, "cmd.exe", "");
                }
                3 => {
                    // PowerShell (forced conhost.exe)
                    launch_tool(my_desk, "powershell.exe", "");
                }
                4 => {
                    // Task Manager
                    launch_tool(my_desk, "taskmgr.exe", "");
                }
                5 => {
                    // Notepad
                    launch_tool(my_desk, "notepad.exe", "");
                }
                6 => {
                    // File Explorer (separate process mode to prevent cross-desktop DCOM stall)
                    launch_tool(my_desk, "explorer.exe", "/separate");
                }
                7 => {
                    // Run command prompt
                    launch_run_dialog(my_desk);
                }
                101..=104 => {
                    let target_id = (hit - 100) as u32;
                    let _ = crate::desktop_manager::switch_to_desktop(target_id);
                }
                200 => {
                    // Return safely to Desktop 1
                    let _ = crate::desktop_manager::switch_to_desktop(1);
                }
                1000.. => {
                    let tab_idx = (hit - 1000) as usize;
                    if tab_idx < tasks_snapshot.len() {
                        let t = &tasks_snapshot[tab_idx];
                        let real_hwnd = HWND::from(t.hwnd);
                        if t.is_active && !t.is_minimized {
                            let _ = ShowWindow(real_hwnd, SW_MINIMIZE);
                        } else {
                            let _ = ShowWindow(real_hwnd, SW_RESTORE);
                            let _ = SetForegroundWindow(real_hwnd);
                        }
                    }
                }
                _ => {}
            }

            // Clicking taskbar outside start menu hides the start menu
            if hit != 1 && !hwnd_menu.0.is_null() && is_menu_open {
                let _ = ShowWindow(hwnd_menu, SW_HIDE);
                let mut lock = TASKBAR_STATES.lock().unwrap();
                if let Some((_, st)) = lock.iter_mut().find(|(h, _)| *h == hwnd_key) {
                    st.start_menu_open = false;
                }
            }

            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let screen_w = GetSystemMetrics(SM_CXSCREEN);

            let (my_desk, hovered, clock_str, tasks) = {
                let lock = TASKBAR_STATES.lock().unwrap();
                lock.iter().find(|(h, _)| *h == hwnd_key)
                    .map(|(_, st)| (st.desktop_id, st.hovered_elem, st.clock_text.clone(), st.tasks.clone()))
                    .unwrap_or((2, -1, String::new(), Vec::new()))
            };

            paint_taskbar(hdc, screen_w, my_desk, hovered, &clock_str, &tasks);

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, 1);
            let mut lock = TASKBAR_STATES.lock().unwrap();
            if let Some(pos) = lock.iter().position(|(h, _)| *h == hwnd_key) {
                lock.remove(pos);
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// Start Menu Popup Window Procedure
static START_MENU_HOVERED: Mutex<i32> = Mutex::new(-1);

unsafe extern "system" fn start_menu_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let hit = hit_test_start_menu(y);
            let mut need_redraw = false;
            {
                let mut hov = START_MENU_HOVERED.lock().unwrap();
                if *hov != hit {
                    *hov = hit;
                    need_redraw = true;
                }
            }
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);

            if need_redraw {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            {
                let mut hov = START_MENU_HOVERED.lock().unwrap();
                *hov = -1;
            }
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let hit = hit_test_start_menu(y);

            let safe_h = SafeHwnd::from(hwnd);
            let desk_id = {
                let lock = TASKBAR_STATES.lock().unwrap();
                lock.iter().find(|(_, st)| st.hwnd_start_menu == safe_h).map(|(_, st)| st.desktop_id).unwrap_or(2)
            };

            let _ = ShowWindow(hwnd, SW_HIDE);
            {
                let mut lock = TASKBAR_STATES.lock().unwrap();
                if let Some((_, st)) = lock.iter_mut().find(|(_, st)| st.hwnd_start_menu == safe_h) {
                    st.start_menu_open = false;
                }
            }

            match hit {
                1 => launch_tool(desk_id, "explorer.exe", "/separate"),
                2 => launch_tool(desk_id, "cmd.exe", ""),
                3 => launch_tool(desk_id, "powershell.exe", ""),
                4 => launch_tool(desk_id, "taskmgr.exe", ""),
                5 => launch_tool(desk_id, "notepad.exe", ""),
                6 => launch_run_dialog(desk_id),
                10 => { let _ = crate::desktop_manager::switch_to_desktop(1); }
                20 => { let _ = crate::desktop_manager::delete_desktop(desk_id); }
                _ => {}
            }

            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let hov = *START_MENU_HOVERED.lock().unwrap();

            let safe_h = SafeHwnd::from(hwnd);
            let desk_id = {
                let lock = TASKBAR_STATES.lock().unwrap();
                lock.iter().find(|(_, st)| st.hwnd_start_menu == safe_h).map(|(_, st)| st.desktop_id).unwrap_or(2)
            };

            paint_start_menu(hdc, desk_id, hov);

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn hit_test_start_menu(y: i32) -> i32 {
    if (6..=36).contains(&y) { return 1; }  // Explorer
    if (38..=68).contains(&y) { return 2; } // CMD
    if (70..=100).contains(&y) { return 3; } // PS
    if (102..=132).contains(&y) { return 4; } // Task Manager
    if (134..=164).contains(&y) { return 5; } // Notepad
    if (166..=196).contains(&y) { return 6; } // Run...
    // 198..206: separator
    if (208..=238).contains(&y) { return 10; } // Desktop 1
    if (240..=270).contains(&y) { return 20; } // Close Desktop
    -1
}

unsafe fn paint_start_menu(hdc: HDC, desk_id: u32, hovered: i32) {
    let w = 260;
    let h = 310;

    let bg_brush = CreateSolidBrush(COLORREF(0x0015110E)); // #0e1115
    let border_brush = CreateSolidBrush(COLORREF(0x00453326)); // #263345
    let menu_rc = RECT { left: 0, top: 0, right: w, bottom: h };
    let _ = FillRect(hdc, &menu_rc, bg_brush);
    let _ = FrameRect(hdc, &menu_rc, border_brush);
    let _ = DeleteObject(bg_brush);
    let _ = DeleteObject(border_brush);

    SetBkMode(hdc, TRANSPARENT);
    let font_name = w!("Segoe UI Variable Text");
    let hfont = CreateFontW(
        13, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0,
        0, 0, 0, 0, 0, PCWSTR(font_name.as_ptr()),
    );
    let old_font = SelectObject(hdc, hfont);

    let lang = crate::i18n::current_lang();
    let items = [
        (1, 6, 36, crate::i18n::start_menu_explorer(lang)),
        (2, 38, 68, crate::i18n::start_menu_cmd(lang)),
        (3, 70, 100, crate::i18n::start_menu_ps(lang)),
        (4, 102, 132, crate::i18n::start_menu_taskmgr(lang)),
        (5, 134, 164, crate::i18n::start_menu_notepad(lang)),
        (6, 166, 196, crate::i18n::start_menu_run(lang)),
        (10, 208, 238, crate::i18n::start_menu_desk1(lang)),
        (20, 240, 270, crate::i18n::start_menu_close_desk(lang)),
    ];

    for (id, top, bottom, label) in items {
        let is_hov = hovered == id;
        let is_danger = id == 20;

        let item_rc = RECT { left: 6, top, right: w - 6, bottom };
        if is_hov {
            let hov_bg = if is_danger { COLORREF(0x002626DC) } else { COLORREF(0x003D2B1B) };
            let b = CreateSolidBrush(hov_bg);
            let _ = FillRect(hdc, &item_rc, b);
            let _ = DeleteObject(b);
        }

        let txt_color = if is_danger {
            if is_hov { COLORREF(0x00FFFFFF) } else { COLORREF(0x007171F8) }
        } else if is_hov {
            COLORREF(0x00F8BD38) // Cyan hover
        } else {
            COLORREF(0x00F1ECE8)
        };
        SetTextColor(hdc, txt_color);

        let mut draw_rc = RECT { left: 16, top, right: w - 16, bottom };
        let mut text_vec: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = DrawTextW(hdc, &mut text_vec, &mut draw_rc, DT_SINGLELINE | DT_VCENTER);
    }

    // Separator above Desktop 1 item
    let sep_brush = CreateSolidBrush(COLORREF(0x0033261C));
    let sep_rc = RECT { left: 12, top: 202, right: w - 12, bottom: 203 };
    let _ = FillRect(hdc, &sep_rc, sep_brush);
    let _ = DeleteObject(sep_brush);

    // Bottom branding header
    let hint_font = CreateFontW(
        11, 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0,
        0, 0, 0, 0, 0, PCWSTR(font_name.as_ptr()),
    );
    let _ = SelectObject(hdc, hint_font);
    SetTextColor(hdc, COLORREF(0x00665245));
    let mut brand_rc = RECT { left: 12, top: 280, right: w - 12, bottom: 304 };
    let mut brand_text: Vec<u16> = crate::i18n::start_menu_brand(lang, desk_id).encode_utf16().chain(std::iter::once(0)).collect();
    let _ = DrawTextW(hdc, &mut brand_text, &mut brand_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

    let _ = SelectObject(hdc, old_font);
    let _ = DeleteObject(hfont);
    let _ = DeleteObject(hint_font);
}

fn hit_test_taskbar(x: i32, y: i32, screen_w: i32, task_count: usize) -> i32 {
    if y < 0 || y > 44 || x < 0 || x > screen_w {
        return -1;
    }

    // Left Section
    if (4..=114).contains(&x) { return 1; }   // [ ❖ OmniDesk ] Start Button
    if (120..=176).contains(&x) { return 2; } // [ ⌨️ CMD ]
    if (180..=236).contains(&x) { return 3; } // [ 💻 PS ]
    if (240..=316).contains(&x) { return 4; } // [ ⚙️ Задачи ]
    if (320..=386).contains(&x) { return 5; } // [ 📝 Блокнот ]
    if (390..=466).contains(&x) { return 6; } // [ 📁 Файлы ]
    if (470..=536).contains(&x) { return 7; } // [ 🏃 Запуск ]

    // Right Section
    if (screen_w - 228..=screen_w - 200).contains(&x) { return 101; } // Desk 1
    if (screen_w - 196..=screen_w - 168).contains(&x) { return 102; } // Desk 2
    if (screen_w - 164..=screen_w - 136).contains(&x) { return 103; } // Desk 3
    if (screen_w - 132..=screen_w - 104).contains(&x) { return 104; } // Desk 4
    if (screen_w - 38..=screen_w - 8).contains(&x) { return 200; }    // [ ✕ ] Exit to Desk 1

    // Center Task Tabs
    let tabs_start = 544;
    let tabs_end = screen_w - 236;
    if task_count > 0 && x >= tabs_start && x < tabs_end {
        let avail_w = tabs_end - tabs_start;
        let tab_w = ((avail_w - (task_count as i32 - 1) * 4) / task_count as i32).clamp(70, 160);
        let total_tabs_w = task_count as i32 * (tab_w + 4);
        if x < tabs_start + total_tabs_w {
            let idx = (x - tabs_start) / (tab_w + 4);
            if idx < task_count as i32 {
                return 1000 + idx;
            }
        }
    }

    -1
}

unsafe fn paint_taskbar(hdc: HDC, screen_w: i32, current_desk: u32, hovered: i32, clock_str: &str, tasks: &[TaskWindow]) {
    // 1. Taskbar Bar Canvas #0f131a with 1px top border line #232f3e
    let bar_rect = RECT { left: 0, top: 0, right: screen_w, bottom: 44 };
    let bar_brush = CreateSolidBrush(COLORREF(0x001A130F));
    let _ = FillRect(hdc, &bar_rect, bar_brush);
    let _ = DeleteObject(bar_brush);

    let border_brush = CreateSolidBrush(COLORREF(0x003E2F23));
    let top_line_rc = RECT { left: 0, top: 0, right: screen_w, bottom: 1 };
    let _ = FillRect(hdc, &top_line_rc, border_brush);
    let _ = DeleteObject(border_brush);

    SetBkMode(hdc, TRANSPARENT);
    let font_name = w!("Segoe UI Variable Text");
    let hfont = CreateFontW(
        13, 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0,
        0, 0, 0, 0, 0, PCWSTR(font_name.as_ptr()),
    );
    let old_font = SelectObject(hdc, hfont);

    // Separator utility
    let draw_sep = |hdc: HDC, x: i32| {
        let b = CreateSolidBrush(COLORREF(0x0033261C));
        let rc = RECT { left: x, top: 8, right: x + 1, bottom: 36 };
        let _ = FillRect(hdc, &rc, b);
        let _ = DeleteObject(b);
    };

    // 2. Start Button [ ❖ OmniDesk ]
    {
        let is_hov = hovered == 1;
        let btn_rc = RECT { left: 4, top: 6, right: 114, bottom: 38 };
        let b = CreateSolidBrush(if is_hov { COLORREF(0x003D2B1B) } else { COLORREF(0x00261C14) });
        let _ = FillRect(hdc, &btn_rc, b);
        let _ = DeleteObject(b);

        SetTextColor(hdc, if is_hov { COLORREF(0x00FFFFFF) } else { COLORREF(0x00F8BD38) }); // Cyan accent
        let mut t_rc = btn_rc;
        let mut txt: Vec<u16> = "❖ OmniDesk".encode_utf16().chain(std::iter::once(0)).collect();
        let _ = DrawTextW(hdc, &mut txt, &mut t_rc, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
    }

    draw_sep(hdc, 117);

    // 3. Quick Launch Buttons
    let lang = crate::i18n::current_lang();
    let quick_tools = [
        (2, 120, 176, "⌨️ CMD"),
        (3, 180, 236, "💻 PS"),
        (4, 240, 316, crate::i18n::taskbar_tasks(lang)),
        (5, 320, 386, crate::i18n::taskbar_notepad(lang)),
        (6, 390, 466, crate::i18n::taskbar_files(lang)),
        (7, 470, 536, crate::i18n::taskbar_run(lang)),
    ];

    for (id, left, right, label) in quick_tools {
        let is_hov = hovered == id;
        let btn_rc = RECT { left, top: 6, right, bottom: 38 };
        let b = CreateSolidBrush(if is_hov { COLORREF(0x003B2A1B) } else { COLORREF(0x00201610) });
        let _ = FillRect(hdc, &btn_rc, b);
        let _ = DeleteObject(b);

        SetTextColor(hdc, if is_hov { COLORREF(0x00F8BD38) } else { COLORREF(0x00E2D8D0) });
        let mut t_rc = btn_rc;
        let mut txt: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = DrawTextW(hdc, &mut txt, &mut t_rc, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
    }

    draw_sep(hdc, 539);

    // 4. Center Area: Dynamic Running Window Tabs
    let tabs_start = 544;
    let tabs_end = screen_w - 236;
    let task_count = tasks.len();

    if task_count == 0 {
        let mut empty_rc = RECT { left: tabs_start + 12, top: 6, right: tabs_end - 12, bottom: 38 };
        SetTextColor(hdc, COLORREF(0x005E4D40));
        let mut empty_txt: Vec<u16> = crate::i18n::taskbar_empty(lang).encode_utf16().chain(std::iter::once(0)).collect();
        let _ = DrawTextW(hdc, &mut empty_txt, &mut empty_rc, DT_SINGLELINE | DT_VCENTER);
    } else {
        let avail_w = tabs_end - tabs_start;
        let tab_w = ((avail_w - (task_count as i32 - 1) * 4) / task_count as i32).clamp(70, 160);

        for (i, task) in tasks.iter().enumerate() {
            let left = tabs_start + (i as i32) * (tab_w + 4);
            let right = left + tab_w;
            let tab_id = 1000 + i as i32;
            let is_hov = hovered == tab_id;

            let tab_rc = RECT { left, top: 6, right, bottom: 38 };
            let bg_color = if task.is_active && !task.is_minimized {
                COLORREF(0x00402D1E) // Active tab slate
            } else if is_hov {
                COLORREF(0x00342518) // Hover tab
            } else {
                COLORREF(0x001B120B) // Inactive tab
            };

            let b = CreateSolidBrush(bg_color);
            let _ = FillRect(hdc, &tab_rc, b);
            let _ = DeleteObject(b);

            // Active underline indicator
            if task.is_active && !task.is_minimized {
                let u_brush = CreateSolidBrush(COLORREF(0x00F8BD38)); // Cyan underline
                let u_rc = RECT { left, top: 35, right, bottom: 38 };
                let _ = FillRect(hdc, &u_rc, u_brush);
                let _ = DeleteObject(u_brush);
            }

            SetTextColor(hdc, if task.is_active { COLORREF(0x00FFFFFF) } else { COLORREF(0x00B8AFA8) });
            let mut title_rc = RECT { left: left + 8, top: 6, right: right - 8, bottom: 36 };
            let display_title = if task.is_minimized {
                format!("— {}", task.title)
            } else {
                task.title.clone()
            };
            let mut title_vec: Vec<u16> = display_title.encode_utf16().chain(std::iter::once(0)).collect();
            let _ = DrawTextW(hdc, &mut title_vec, &mut title_rc, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
        }
    }

    draw_sep(hdc, screen_w - 232);

    // 5. Right Area: Desktops Switcher 1..4
    for i in 1..=4 {
        let left = screen_w - 228 + (i - 1) * 32;
        let right = left + 26;
        let is_active = i == current_desk as i32;
        let is_hov = hovered == (100 + i);

        let btn_rc = RECT { left, top: 8, right, bottom: 36 };
        let btn_bg = if is_active {
            COLORREF(0x00C78402) // Vivid active cyan
        } else if is_hov {
            COLORREF(0x003B2A1B)
        } else {
            COLORREF(0x00241A12)
        };

        let b = CreateSolidBrush(btn_bg);
        let _ = FillRect(hdc, &btn_rc, b);
        let _ = DeleteObject(b);

        SetTextColor(hdc, if is_active { COLORREF(0x00000000) } else { COLORREF(0x00FAF8F5) });
        let mut t_rc = btn_rc;
        let mut num_str: Vec<u16> = format!("{}", i).encode_utf16().chain(std::iter::once(0)).collect();
        let _ = DrawTextW(hdc, &mut num_str, &mut t_rc, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
    }

    draw_sep(hdc, screen_w - 96);

    // 6. Clock Display
    {
        SetTextColor(hdc, COLORREF(0x00D9CFCE));
        let mut clk_rc = RECT { left: screen_w - 92, top: 0, right: screen_w - 44, bottom: 44 };
        let mut clk_vec: Vec<u16> = clock_str.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = DrawTextW(hdc, &mut clk_vec, &mut clk_rc, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
    }

    draw_sep(hdc, screen_w - 42);

    // 7. Exit / Return Button [ ✕ ]
    {
        let is_hov = hovered == 200;
        let btn_rc = RECT { left: screen_w - 38, top: 8, right: screen_w - 8, bottom: 36 };
        let b = CreateSolidBrush(if is_hov { COLORREF(0x002626DC) } else { COLORREF(0x00201610) });
        let _ = FillRect(hdc, &btn_rc, b);
        let _ = DeleteObject(b);

        SetTextColor(hdc, if is_hov { COLORREF(0x00FFFFFF) } else { COLORREF(0x007171F8) });
        let mut t_rc = btn_rc;
        let mut txt: Vec<u16> = "✕".encode_utf16().chain(std::iter::once(0)).collect();
        let _ = DrawTextW(hdc, &mut txt, &mut t_rc, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
    }

    let _ = SelectObject(hdc, old_font);
    let _ = DeleteObject(hfont);
}

// Helpers for enumerating running windows on this secondary desktop
unsafe fn enumerate_desktop_windows_for_taskbar(hwnd_taskbar: HWND) -> Vec<TaskWindow> {
    let mut list = Vec::<HWND>::new();
    let ptr = &mut list as *mut Vec<HWND>;

    unsafe extern "system" fn enum_tasks(h: HWND, lparam: LPARAM) -> BOOL {
        let out = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        out.push(h);
        BOOL(1)
    }

    let _ = EnumDesktopWindows(HDESK(std::ptr::null_mut()), Some(enum_tasks), LPARAM(ptr as isize));

    let fg_hwnd = GetForegroundWindow();
    let mut tasks = Vec::new();

    for h in list {
        if h == hwnd_taskbar {
            continue;
        }

        // Style checks: top-level windows only, not tool windows unless app window
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        if (style & WS_CHILD.0) != 0 {
            continue;
        }

        let ex_style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0 {
            continue;
        }

        let is_visible = IsWindowVisible(h).as_bool();
        let is_minimized = IsIconic(h).as_bool();
        if !is_visible && !is_minimized {
            continue;
        }

        let len = GetWindowTextLengthW(h);
        if len <= 0 {
            continue;
        }

        let mut buf = vec![0u16; (len + 2) as usize];
        let read = GetWindowTextW(h, &mut buf);
        if read <= 0 {
            continue;
        }

        let title = String::from_utf16_lossy(&buf[..read as usize]).trim().to_string();
        if title.is_empty() || title == "OmniDesk_Wallpaper" || title == "OmniDesk_Taskbar" || title == "OmniDesk_StartMenu" {
            continue;
        }

        tasks.push(TaskWindow {
            hwnd: SafeHwnd::from(h),
            title,
            is_active: h == fg_hwnd,
            is_minimized,
        });
    }

    tasks
}

fn tasks_changed(old: &[TaskWindow], new: &[TaskWindow]) -> bool {
    if old.len() != new.len() {
        return true;
    }
    for (a, b) in old.iter().zip(new.iter()) {
        if a.hwnd != b.hwnd || a.is_active != b.is_active || a.is_minimized != b.is_minimized || a.title != b.title {
            return true;
        }
    }
    false
}

unsafe fn cycle_desktop_windows(hwnd_taskbar: HWND) {
    let tasks = enumerate_desktop_windows_for_taskbar(hwnd_taskbar);
    if tasks.is_empty() {
        return;
    }
    let fg = GetForegroundWindow();
    let safe_fg = SafeHwnd::from(fg);
    let curr_idx = tasks.iter().position(|t| t.hwnd == safe_fg).unwrap_or(0);
    let next_idx = (curr_idx + 1) % tasks.len();
    let target = &tasks[next_idx];
    let real_target = HWND::from(target.hwnd);
    let _ = ShowWindow(real_target, SW_RESTORE);
    let _ = SetForegroundWindow(real_target);
}

fn format_clock() -> String {
    let st = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", st.wHour, st.wMinute)
}

type RunFileDlgFn = unsafe extern "system" fn(HWND, HICON, PCWSTR, PCWSTR, PCWSTR, u32);

fn launch_run_dialog(desktop_id: u32) {
    // Native shell Run dialog (shell32 ordinal 61, RunFileDlg). The dialog is
    // created on the calling thread's current desktop — the companion thread is
    // already attached to Desktop_N via SetThreadDesktop, so desktop_id is
    // informational only. Spawning cmd.exe here would lose the window to the
    // Default desktop via Windows Terminal redirection.
    let _ = desktop_id;
    unsafe {
        let Ok(h_shell) = LoadLibraryW(w!("shell32.dll")) else { return };
        let Some(proc_addr) = GetProcAddress(h_shell, PCSTR(61 as *const u8)) else { return };
        let run_file_dlg: RunFileDlgFn = std::mem::transmute(proc_addr);
        let lang = crate::i18n::current_lang();
        let title: Vec<u16> = crate::i18n::run_dialog_title(lang).encode_utf16().collect();
        let desc: Vec<u16> = crate::i18n::run_dialog_desc(lang).encode_utf16().collect();
        run_file_dlg(
            HWND::default(),
            HICON::default(),
            PCWSTR::null(),
            PCWSTR(title.as_ptr()),
            PCWSTR(desc.as_ptr()),
            0,
        );
    }
}

fn launch_tool(desktop_id: u32, exe: &str, args: &str) {
    let desk_name = if desktop_id == 1 {
        "winsta0\\Default\0".to_string()
    } else {
        format!("winsta0\\Desktop_{}\0", desktop_id)
    };
    let mut desk_utf16: Vec<u16> = desk_name.encode_utf16().collect();

    // Critical Win11 Fix: Redirect cmd and powershell to raw Win32 conhost.exe
    // This completely bypasses Windows Terminal redirection to Desktop 1!
    let (target_exe, target_args) = if exe.eq_ignore_ascii_case("cmd.exe") || exe.eq_ignore_ascii_case("cmd") {
        ("C:\\Windows\\System32\\conhost.exe", "cmd.exe")
    } else if exe.eq_ignore_ascii_case("powershell.exe") || exe.eq_ignore_ascii_case("powershell") {
        ("C:\\Windows\\System32\\conhost.exe", "powershell.exe")
    } else {
        (exe, args)
    };

    let sb_type = crate::desktop_manager::get_desktop_sandbox_type(desktop_id);
    let effective_args = if sb_type == "isolated" {
        crate::sandbox_manager::wrap_process_args_for_sandbox(desktop_id, target_exe, target_args)
    } else if sb_type == "window" {
        crate::sandbox_manager::wrap_process_args_for_window_sandbox(desktop_id, target_exe, target_args)
    } else {
        target_args.to_string()
    };

    let cmd = if effective_args.is_empty() {
        format!("{}\0", target_exe)
    } else {
        format!("{} {}\0", target_exe, effective_args)
    };
    let mut cmd_utf16: Vec<u16> = cmd.encode_utf16().collect();

    let mut si = STARTUPINFOW::default();
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    si.lpDesktop = PWSTR(desk_utf16.as_mut_ptr());

    let mut pi = PROCESS_INFORMATION::default();

    let env_block = if sb_type == "isolated" {
        crate::sandbox_manager::create_sandbox_env_block(desktop_id)
    } else {
        None
    };

    let mut flags = CREATE_NEW_CONSOLE;
    let env_ptr = if let Some(ref env) = env_block {
        flags = PROCESS_CREATION_FLAGS(flags.0 | 0x00000400); // CREATE_UNICODE_ENVIRONMENT
        Some(env.as_ptr() as *const std::ffi::c_void)
    } else {
        None
    };

    unsafe {
        let ok = CreateProcessW(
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
        if ok.is_ok() {
            if pi.dwProcessId != 0 {
                crate::desktop_manager::register_desktop_process(desktop_id, pi.dwProcessId);
            }
            if !pi.hProcess.is_invalid() {
                let _ = CloseHandle(pi.hProcess);
            }
            if !pi.hThread.is_invalid() {
                let _ = CloseHandle(pi.hThread);
            }
        }
    }
}
