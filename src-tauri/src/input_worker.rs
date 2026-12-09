use crate::volume_osd::{install_volume_hook, set_switch_config, uninstall_volume_hook, VolumeOsd};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, OpenDesktopW, SetThreadDesktop, DESKTOP_CONTROL_FLAGS, HDESK,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowW, GetMessageW, KillTimer, SetTimer,
    SetWindowPos, ShowWindow, TranslateMessage, MSG, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOZORDER,
    SW_HIDE,
};

const DESKTOP_ALL_RIGHTS: u32 = 0x01FF;

// Input worker process (`OmniDesk.exe --input-worker <mods_hex> <fkeys>`).
// LL hooks installed by the main (Tauri) process stop receiving events once the
// Tauri event loop runs, so a separate plain Win32 process owns the per-desktop
// keyboard hooks: volume keys apply + draw the OSD locally, desk-switch keys
// signal session-wide named kernel events (Local\OmniDesk_Switch_N) to the main process.

pub fn run(
    mods: u32,
    use_fkeys: bool,
    tb_enabled: bool,
    tb_mods: u32,
    tb_vk: u32,
    sm_enabled: bool,
    sm_mods: u32,
    sm_vk: u32,
) {
    set_switch_config(mods, use_fkeys);
    crate::volume_osd::set_taskbar_hotkey_config(tb_enabled, tb_mods, tb_vk);
    crate::volume_osd::set_summon_hotkey_config(sm_enabled, sm_mods, sm_vk);

    let mut handles = Vec::new();
    for id in 1..=10u32 {
        handles.push(std::thread::spawn(move || unsafe { desktop_thread(id) }));
    }
    for h in handles {
        let _ = h.join();
    }
}

pub unsafe fn suppress_desktop_langbar() {
    // Target specific known floating LangBar / InputIndicator classes
    for cls in &[
        windows::core::w!("CiceroUIWndFrame"),
        windows::core::w!("UAC_InputIndicatorOverlayWnd"),
        windows::core::w!("UAC Input Indicator"),
    ] {
        if let Ok(bar) = FindWindowW(*cls, windows::core::PCWSTR::null()) {
            if !bar.0.is_null() {
                banish_window(bar);
            }
        }
    }
    if let Ok(bar) = FindWindowW(
        windows::core::w!("CiceroUIWndFrame"),
        windows::core::w!("TF_FloatingLangBar_WndTitle"),
    ) {
        if !bar.0.is_null() {
            banish_window(bar);
        }
    }
}

unsafe fn banish_window(hwnd: HWND) {
    let _ = ShowWindow(hwnd, SW_HIDE);
    let _ = SetWindowPos(
        hwnd,
        None,
        -32000,
        -32000,
        0,
        0,
        SWP_NOACTIVATE | SWP_HIDEWINDOW | SWP_NOZORDER,
    );
    let empty_rgn = CreateRectRgn(0, 0, 0, 0);
    let _ = SetWindowRgn(hwnd, empty_rgn, true);
}

unsafe extern "system" fn langbar_timer_callback(_hwnd: HWND, _msg: u32, _id: usize, _time: u32) {
    suppress_desktop_langbar();
    crate::taskbar_lang::update_taskbar_lang();
}

unsafe fn desktop_thread(id: u32) {
    let desk_name = if id == 1 {
        "Default\0".to_string()
    } else {
        format!("Desktop_{id}\0")
    };
    let name_utf16: Vec<u16> = desk_name.encode_utf16().collect();
    let hdesk: HDESK = loop {
        match OpenDesktopW(
            windows::core::PCWSTR(name_utf16.as_ptr()),
            DESKTOP_CONTROL_FLAGS(0),
            false,
            DESKTOP_ALL_RIGHTS,
        ) {
            Ok(h) => break h,
            Err(_) => {
                if id == 1 {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(400))
            }
        }
    };
    if SetThreadDesktop(hdesk).is_err() {
        let _ = CloseDesktop(hdesk);
        return;
    }
    let _ = CloseDesktop(hdesk);

    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let mut osd = VolumeOsd::new(id);
    let alttab = crate::alt_tab::AltTabOverlay::new(id);
    install_volume_hook();

    // Desktops: initialize taskbar indicator (Desk badge + Language badge)
    let timer_id = if id >= 1 {
        if id >= 2 {
            suppress_desktop_langbar();
        }
        crate::taskbar_lang::init_taskbar_lang(id);
        SetTimer(None, 0, 50, Some(langbar_timer_callback))
    } else {
        0
    };

    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    if timer_id != 0 {
        let _ = KillTimer(None, timer_id);
    }

    crate::taskbar_lang::destroy_taskbar_lang();

    uninstall_volume_hook();
    if let Some(mut a) = alttab {
        a.destroy();
    }
    if let Some(o) = osd.as_mut() {
        o.destroy();
    }
}
