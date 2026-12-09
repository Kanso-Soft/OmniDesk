use std::cell::RefCell;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint,
    FillRect, InvalidateRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DT_CENTER,
    DT_SINGLELINE, DT_VCENTER, FW_NORMAL, FW_SEMIBOLD, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, SRCCOPY, TRANSPARENT, VARIABLE_PITCH,
};
use windows::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, TrackMouseEvent, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, TME_LEAVE,
    TRACKMOUSEEVENT, keybd_event,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW, FindWindowW,
    GetClientRect, GetForegroundWindow, GetWindow, GetWindowRect,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, LoadCursorW, PostMessageW,
    RegisterClassExW, SetCursor, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    GWLP_HWNDPARENT, GW_OWNER, HWND_TOPMOST, IDC_ARROW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum HoverPart {
    None,
    Desk,
    Lang,
}

pub struct TaskbarWidget {
    pub desktop_id: u32,
    pub hwnd: HWND,
    pub current_label: &'static str,
    pub hovered: HoverPart,
    pub pressed: HoverPart,
    last_x: i32,
    last_y: i32,
    last_w: i32,
    last_h: i32,
}

thread_local! {
    static WIDGET_INSTANCE: RefCell<Option<TaskbarWidget>> = const { RefCell::new(None) };
}

pub fn init_taskbar_lang(desktop_id: u32) {
    if desktop_id < 1 || desktop_id > 10 {
        return;
    }
    unsafe {
        let hmod = HINSTANCE(
            windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                .unwrap_or_default()
                .0,
        );
        let class_name = format!("OmniDesk_TaskbarWidget_{desktop_id}\0");
        let class_utf16: Vec<u16> = class_name.encode_utf16().collect();

        let mut wcx = WNDCLASSEXW::default();
        wcx.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wcx.lpfnWndProc = Some(widget_wndproc);
        wcx.hInstance = hmod;
        wcx.hCursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        wcx.lpszClassName = PCWSTR(class_utf16.as_ptr());

        let _ = RegisterClassExW(&wcx);

        let tray = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
        let hwnd = match CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            PCWSTR(class_utf16.as_ptr()),
            w!("OmniDesk Taskbar Widget"),
            WS_POPUP,
            -10000,
            -10000,
            72,
            30,
            if !tray.0.is_null() { tray } else { HWND(std::ptr::null_mut()) },
            None,
            hmod,
            None,
        ) {
            Ok(h) => h,
            Err(_) => return,
        };

        let initial_label = get_active_layout_label();
        WIDGET_INSTANCE.with(|cell| {
            *cell.borrow_mut() = Some(TaskbarWidget {
                desktop_id,
                hwnd,
                current_label: initial_label,
                hovered: HoverPart::None,
                pressed: HoverPart::None,
                last_x: -10000,
                last_y: -10000,
                last_w: 72,
                last_h: 30,
            });
        });
    }
}

pub fn update_taskbar_lang() {
    WIDGET_INSTANCE.with(|cell| {
        if let Some(widget) = cell.borrow_mut().as_mut() {
            unsafe {
                widget.update();
            }
        }
    });
}

pub fn destroy_taskbar_lang() {
    WIDGET_INSTANCE.with(|cell| {
        if let Some(widget) = cell.borrow_mut().take() {
            widget.destroy();
        }
    });
}

impl TaskbarWidget {
    pub fn destroy(&self) {
        unsafe {
            if IsWindow(self.hwnd).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }

    pub unsafe fn update(&mut self) {
        if !IsWindow(self.hwnd).as_bool() {
            return;
        }

        // 1. Sync active keyboard layout
        let new_label = get_active_layout_label();
        if new_label != self.current_label {
            self.current_label = new_label;
            let _ = InvalidateRect(self.hwnd, None, false);
        }

        // 2. Locate Taskbar position
        let tray = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
        if tray.0.is_null() || !IsWindowVisible(tray).as_bool() {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            return;
        }

        // Set owner to Shell_TrayWnd so Windows maintains proper Z-order hierarchy
        let current_owner = GetWindow(self.hwnd, GW_OWNER);
        if current_owner != Ok(tray) {
            let _ = SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, tray.0 as isize);
        }

        let mut tray_rect = RECT::default();
        let _ = GetWindowRect(tray, &mut tray_rect);
        let tray_w = tray_rect.right - tray_rect.left;
        let tray_h = tray_rect.bottom - tray_rect.top;
        if tray_w <= 0 || tray_h <= 10 {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            return;
        }

        let dpi = GetDpiForWindow(self.hwnd);
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };

        let show_lang = self.desktop_id >= 2;
        let desk_w = (28.0 * scale).round() as i32;
        let gap = if show_lang { (3.0 * scale).round() as i32 } else { 0 };
        let lang_w = if show_lang { (38.0 * scale).round() as i32 } else { 0 };
        let total_w = desk_w + gap + lang_w;
        let btn_h = ((tray_h - 18).clamp(24, 30) as f32).round() as i32;

        let is_horizontal = tray_w >= tray_h;
        let (target_x, target_y) = if is_horizontal {
            let notify = FindWindowExW(tray, None, w!("TrayNotifyWnd"), PCWSTR::null()).unwrap_or_default();
            let mut notify_left = 0i32;
            let mut has_valid_notify = false;
            if !notify.0.is_null() && IsWindowVisible(notify).as_bool() {
                let mut notify_rect = RECT::default();
                let _ = GetWindowRect(notify, &mut notify_rect);
                let nw = notify_rect.right - notify_rect.left;
                if nw >= 10 && notify_rect.left > (tray_rect.left + 100) && notify_rect.left < tray_rect.right {
                    has_valid_notify = true;
                    notify_left = notify_rect.left;
                }
            }

            let x = if has_valid_notify {
                notify_left - total_w - (6.0 * scale).round() as i32
            } else {
                // Secondary desktops or absent notification tray: clock is at the far right (~85px wide)
                tray_rect.right - (90.0 * scale).round() as i32 - total_w
            };
            let y = tray_rect.top + (tray_h - btn_h) / 2;
            (x, y)
        } else {
            // Windows 10 vertical taskbar (left or right side of screen)
            let notify = FindWindowExW(tray, None, w!("TrayNotifyWnd"), PCWSTR::null()).unwrap_or_default();
            let mut notify_top = 0i32;
            let mut has_valid_notify = false;
            if !notify.0.is_null() && IsWindowVisible(notify).as_bool() {
                let mut notify_rect = RECT::default();
                let _ = GetWindowRect(notify, &mut notify_rect);
                let nh = notify_rect.bottom - notify_rect.top;
                if nh >= 10 && notify_rect.top > (tray_rect.top + 50) && notify_rect.top < tray_rect.bottom {
                    has_valid_notify = true;
                    notify_top = notify_rect.top;
                }
            }

            let x = tray_rect.left + (tray_w - total_w) / 2;
            let y = if has_valid_notify {
                notify_top - btn_h - (6.0 * scale).round() as i32
            } else {
                tray_rect.bottom - (90.0 * scale).round() as i32 - btn_h
            };
            (x, y)
        };

        let mut cur_rect = RECT::default();
        let _ = GetWindowRect(self.hwnd, &mut cur_rect);
        let cur_w = cur_rect.right - cur_rect.left;
        let cur_h = cur_rect.bottom - cur_rect.top;
        let is_visible = IsWindowVisible(self.hwnd).as_bool();

        let needs_move = target_x != self.last_x
            || target_y != self.last_y
            || total_w != self.last_w
            || btn_h != self.last_h
            || cur_rect.left != target_x
            || cur_rect.top != target_y
            || cur_w != total_w
            || cur_h != btn_h
            || !is_visible;

        if needs_move {
            self.last_x = target_x;
            self.last_y = target_y;
            if total_w != self.last_w || btn_h != self.last_h {
                self.last_w = total_w;
                self.last_h = btn_h;
                let rgn = CreateRoundRectRgn(0, 0, total_w + 1, btn_h + 1, 6, 6);
                let _ = SetWindowRgn(self.hwnd, rgn, true);
            }
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                target_x,
                target_y,
                total_w,
                btn_h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else {
            // Keep window continuously on top of the taskbar without visual flicker
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

pub unsafe fn get_active_layout_label() -> &'static str {
    let hwnd_fg = GetForegroundWindow();
    let thread_id = if !hwnd_fg.0.is_null() {
        GetWindowThreadProcessId(hwnd_fg, None)
    } else {
        0
    };
    let mut hkl = GetKeyboardLayout(thread_id);
    if hkl.0.is_null() {
        hkl = GetKeyboardLayout(0);
    }
    let lang_id = (hkl.0 as usize & 0xFFFF) as u16;
    let primary = lang_id & 0x03FF;
    crate::i18n::layout_label(crate::i18n::current_lang(), primary)
}

fn is_system_dark_mode() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") {
        let val: Result<u32, _> = key.get_value("SystemUsesLightTheme");
        return val.unwrap_or(0) == 0;
    }
    true
}

unsafe fn get_taskbar_bg_color(tray: HWND) -> COLORREF {
    let mut rc = RECT::default();
    let _ = GetWindowRect(tray, &mut rc);
    let hdc = windows::Win32::Graphics::Gdi::GetDC(windows::Win32::Foundation::HWND(std::ptr::null_mut()));
    if !hdc.0.is_null() {
        let col = windows::Win32::Graphics::Gdi::GetPixel(hdc, rc.left + 10, rc.top + (rc.bottom - rc.top) / 2);
        let _ = windows::Win32::Graphics::Gdi::ReleaseDC(windows::Win32::Foundation::HWND(std::ptr::null_mut()), hdc);
        if col.0 != 0xFFFFFFFF {
            return col;
        }
    }
    if is_system_dark_mode() {
        COLORREF(0x00281F21)
    } else {
        COLORREF(0x00F3F3F3)
    }
}

unsafe fn toggle_keyboard_layout(indicator_hwnd: HWND) {
    let hwnd_fg = GetForegroundWindow();
    const WM_INPUTLANGCHANGEREQUEST: u32 = 0x0050;
    if !hwnd_fg.0.is_null() && hwnd_fg != indicator_hwnd {
        let _ = PostMessageW(hwnd_fg, WM_INPUTLANGCHANGEREQUEST, WPARAM(1), LPARAM(0));
    }
    // Smooth layout rotation via Alt+Shift simulation (no intrusive popups)
    keybd_event(0x12 /* VK_MENU */, 0, KEYBD_EVENT_FLAGS(0), 0);
    keybd_event(0x10 /* VK_SHIFT */, 0, KEYBD_EVENT_FLAGS(0), 0);
    keybd_event(0x10 /* VK_SHIFT */, 0, KEYEVENTF_KEYUP, 0);
    keybd_event(0x12 /* VK_MENU */, 0, KEYEVENTF_KEYUP, 0);
}

unsafe fn signal_named_event(name: &str) {
    let name_utf16: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    if let Ok(event) = OpenEventW(
        EVENT_MODIFY_STATE,
        false,
        PCWSTR(name_utf16.as_ptr()),
    ) {
        let _ = SetEvent(event);
        let _ = windows::Win32::Foundation::CloseHandle(event);
    }
}

unsafe fn on_paint(
    hwnd: HWND,
    desktop_id: u32,
    hovered: HoverPart,
    pressed: HoverPart,
    label: &str,
) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    if hdc.0.is_null() {
        return;
    }

    let mut cr = RECT::default();
    let _ = GetClientRect(hwnd, &mut cr);
    let w = cr.right - cr.left;
    let h = cr.bottom - cr.top;

    let mem_dc = CreateCompatibleDC(hdc);
    let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, mem_bmp);

    let dark = is_system_dark_mode();

    // 1. Taskbar base background
    let tray = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
    let bg_color = get_taskbar_bg_color(tray);
    let bg_brush = CreateSolidBrush(bg_color);
    FillRect(mem_dc, &cr, bg_brush);
    let _ = DeleteObject(bg_brush);

    let dpi = GetDpiForWindow(hwnd);
    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };

    let show_lang = desktop_id >= 2;
    let desk_w = if show_lang {
        (28.0 * scale).round() as i32
    } else {
        w
    };
    let gap = if show_lang { (3.0 * scale).round() as i32 } else { 0 };

    // 2. Pill 1: Desktop Number Badge
    let desk_rect = RECT {
        left: 1,
        top: 1,
        right: desk_w - 1,
        bottom: h - 1,
    };

    let desk_bg = if pressed == HoverPart::Desk {
        if dark { COLORREF(0x003D3D45) } else { COLORREF(0x00C8C8C8) }
    } else if hovered == HoverPart::Desk {
        if dark { COLORREF(0x002E2E36) } else { COLORREF(0x00E0E0E0) }
    } else {
        // Subtle tinted badge background
        if dark { COLORREF(0x002D221E) } else { COLORREF(0x00EAEAEA) }
    };
    let brush_desk = CreateSolidBrush(desk_bg);
    FillRect(mem_dc, &desk_rect, brush_desk);
    let _ = DeleteObject(brush_desk);

    // Desktop number font: bold, sky-blue accent
    let font_desk_h = -((13.0 * scale).round() as i32);
    let font_desk = CreateFontW(
        font_desk_h,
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
    let old_font = SelectObject(mem_dc, font_desk);
    SetBkMode(mem_dc, TRANSPARENT);

    let desk_text_color = if dark {
        COLORREF(0x00F8BD38) // #38BDF8 Sky Blue (0x00BBGGRR)
    } else {
        COLORREF(0x00C78402) // #0284C7 Deep Sky Blue
    };
    SetTextColor(mem_dc, desk_text_color);

    let desk_text = format!("{desktop_id}");
    let mut desk_utf16: Vec<u16> = desk_text.encode_utf16().collect();
    let mut draw_desk_rect = desk_rect;
    DrawTextW(
        mem_dc,
        &mut desk_utf16,
        &mut draw_desk_rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    SelectObject(mem_dc, old_font);
    let _ = DeleteObject(font_desk);

    // 3. Pill 2: Language Badge (if secondary desktop)
    if show_lang {
        let lang_rect = RECT {
            left: desk_w + gap,
            top: 1,
            right: w - 1,
            bottom: h - 1,
        };

        if pressed == HoverPart::Lang {
            let brush = CreateSolidBrush(if dark { COLORREF(0x003D3D45) } else { COLORREF(0x00C8C8C8) });
            FillRect(mem_dc, &lang_rect, brush);
            let _ = DeleteObject(brush);
        } else if hovered == HoverPart::Lang {
            let brush = CreateSolidBrush(if dark { COLORREF(0x002E2E36) } else { COLORREF(0x00E0E0E0) });
            FillRect(mem_dc, &lang_rect, brush);
            let _ = DeleteObject(brush);
        }

        let font_lang_h = -((12.0 * scale).round() as i32);
        let font_lang = CreateFontW(
            font_lang_h,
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
        let old_font2 = SelectObject(mem_dc, font_lang);

        let lang_text_color = if dark {
            COLORREF(0x00DFDFE0)
        } else {
            COLORREF(0x001A1A1A)
        };
        SetTextColor(mem_dc, lang_text_color);

        let mut lang_utf16: Vec<u16> = label.encode_utf16().collect();
        let mut draw_lang_rect = lang_rect;
        DrawTextW(
            mem_dc,
            &mut lang_utf16,
            &mut draw_lang_rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        SelectObject(mem_dc, old_font2);
        let _ = DeleteObject(font_lang);
    }

    // 4. Blit to screen
    let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);

    SelectObject(mem_dc, old_bmp);
    let _ = DeleteObject(mem_bmp);
    let _ = DeleteDC(mem_dc);

    let _ = EndPaint(hwnd, &ps);
}

unsafe extern "system" fn widget_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR => {
            let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
            SetCursor(cursor);
            LRESULT(1)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            WIDGET_INSTANCE.with(|cell| {
                if let Some(indicator) = cell.borrow_mut().as_mut() {
                    let dpi = GetDpiForWindow(hwnd);
                    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
                    let show_lang = indicator.desktop_id >= 2;
                    let desk_w = if show_lang { (28.0 * scale).round() as i32 } else { 10000 };
                    let new_hover = if x < desk_w {
                        HoverPart::Desk
                    } else if show_lang {
                        HoverPart::Lang
                    } else {
                        HoverPart::None
                    };

                    if indicator.hovered != new_hover {
                        let was_none = indicator.hovered == HoverPart::None;
                        indicator.hovered = new_hover;
                        if was_none {
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            let _ = TrackMouseEvent(&mut tme);
                        }
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            WIDGET_INSTANCE.with(|cell| {
                if let Some(indicator) = cell.borrow_mut().as_mut() {
                    indicator.hovered = HoverPart::None;
                    indicator.pressed = HoverPart::None;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            WIDGET_INSTANCE.with(|cell| {
                if let Some(indicator) = cell.borrow_mut().as_mut() {
                    let dpi = GetDpiForWindow(hwnd);
                    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
                    let show_lang = indicator.desktop_id >= 2;
                    let desk_w = if show_lang { (28.0 * scale).round() as i32 } else { 10000 };
                    indicator.pressed = if x < desk_w {
                        HoverPart::Desk
                    } else if show_lang {
                        HoverPart::Lang
                    } else {
                        HoverPart::None
                    };
                    let _ = InvalidateRect(hwnd, None, false);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            WIDGET_INSTANCE.with(|cell| {
                if let Some(indicator) = cell.borrow_mut().as_mut() {
                    let dpi = GetDpiForWindow(hwnd);
                    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
                    let show_lang = indicator.desktop_id >= 2;
                    let desk_w = if show_lang { (28.0 * scale).round() as i32 } else { 10000 };
                    let click_part = if x < desk_w {
                        HoverPart::Desk
                    } else if show_lang {
                        HoverPart::Lang
                    } else {
                        HoverPart::None
                    };

                    if indicator.pressed == click_part && click_part != HoverPart::None {
                        indicator.pressed = HoverPart::None;
                        match click_part {
                            HoverPart::Desk => {
                                // Left click on desk badge: open 4-desktop switcher
                                signal_named_event("Local\\OmniDesk_Show_Window");
                            }
                            HoverPart::Lang => {
                                // Left click on lang badge: toggle keyboard layout
                                toggle_keyboard_layout(hwnd);
                                indicator.current_label = get_active_layout_label();
                            }
                            _ => {}
                        }
                        let _ = InvalidateRect(hwnd, None, false);
                    } else {
                        indicator.pressed = HoverPart::None;
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
            });
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            WIDGET_INSTANCE.with(|cell| {
                if let Some(indicator) = cell.borrow().as_ref() {
                    let dpi = GetDpiForWindow(hwnd);
                    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
                    let show_lang = indicator.desktop_id >= 2;
                    let desk_w = if show_lang { (28.0 * scale).round() as i32 } else { 10000 };
                    if x < desk_w && indicator.desktop_id > 1 {
                        // Right-click on desktop badge: quick jump back to Desktop 1
                        signal_named_event("Local\\OmniDesk_Switch_1");
                    }
                }
            });
            LRESULT(0)
        }
        WM_PAINT => {
            WIDGET_INSTANCE.with(|cell| {
                if let Some(indicator) = cell.borrow().as_ref() {
                    on_paint(
                        hwnd,
                        indicator.desktop_id,
                        indicator.hovered,
                        indicator.pressed,
                        indicator.current_label,
                    );
                }
            });
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
