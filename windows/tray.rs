//! Keep Slint's main window alive while Windows hides its taskbar entry.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::ComponentHandle;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, SystemServices::{APPCOMMAND_MEDIA_NEXTTRACK, APPCOMMAND_MEDIA_PLAY_PAUSE, APPCOMMAND_MEDIA_PREVIOUSTRACK}},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const ICON: u32 = 1;
const TRAY: u32 = WM_APP + 0x412;
const MINIMIZED: u32 = TRAY + 1;

const HK_PREV: i32 = 1;
const HK_NEXT: i32 = 2;
const HK_PLAY: i32 = 3;
const HK_MEDIA_PREV: i32 = 4;
const HK_MEDIA_NEXT: i32 = 5;
const HK_MEDIA_PLAY: i32 = 6;

unsafe fn register_hotkeys(hwnd: HWND) {
    let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
    let _ = RegisterHotKey(hwnd, HK_PREV, mods, VK_LEFT as u32);
    let _ = RegisterHotKey(hwnd, HK_NEXT, mods, VK_RIGHT as u32);
    let _ = RegisterHotKey(hwnd, HK_PLAY, mods, VK_SPACE as u32);
    let _ = RegisterHotKey(hwnd, HK_MEDIA_PREV, MOD_NOREPEAT, VK_MEDIA_PREV_TRACK as u32);
    let _ = RegisterHotKey(hwnd, HK_MEDIA_NEXT, MOD_NOREPEAT, VK_MEDIA_NEXT_TRACK as u32);
    let _ = RegisterHotKey(hwnd, HK_MEDIA_PLAY, MOD_NOREPEAT, VK_MEDIA_PLAY_PAUSE as u32);
}

unsafe fn unregister_hotkeys(hwnd: HWND) {
    for id in [HK_PREV, HK_NEXT, HK_PLAY, HK_MEDIA_PREV, HK_MEDIA_NEXT, HK_MEDIA_PLAY] {
        let _ = UnregisterHotKey(hwnd, id);
    }
}

fn dispatch_hotkey(id: i32) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = crate::UI.get().and_then(|w| w.upgrade()) {
            if !app.get_logged_in() { return; }
            let now = app.global::<crate::Now>();
            match id {
                HK_PREV | HK_MEDIA_PREV => now.invoke_prev(),
                HK_NEXT | HK_MEDIA_NEXT => now.invoke_next(),
                HK_PLAY | HK_MEDIA_PLAY => now.invoke_play_pause(),
                _ => {}
            }
        }
    });
}

pub fn schedule(weak: slint::Weak<crate::App>, attempts: u32) {
    slint::Timer::single_shot(std::time::Duration::from_millis(50), move || {
        let Some(app) = weak.upgrade() else { return };
        if !attach(&app) && attempts > 0 { schedule(weak, attempts - 1); }
    });
}

fn attach(app: &crate::App) -> bool {
    let provider = app.window().window_handle();
    let Ok(handle) = provider.window_handle() else { return false };
    let RawWindowHandle::Win32(window) = handle.as_raw() else { return false };
    unsafe {
        let taskbar = RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"));
        let hwnd = window.hwnd.get() as HWND;
        if SetWindowSubclass(hwnd, Some(events), ICON as usize, taskbar as usize) == 0 { return false; }
        register_hotkeys(hwnd);
        if IsIconic(hwnd) != 0 { PostMessageW(hwnd, MINIMIZED, 0, 0); }
        true
    }
}

unsafe fn notify(hwnd: HWND, operation: u32) -> bool {
    let mut data = NOTIFYICONDATAW::default();
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = ICON;
    if operation == NIM_ADD {
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = TRAY;
        data.hIcon = LoadIconW(GetModuleHandleW(null()), 1usize as _);
        if data.hIcon.is_null() { data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION); }
        for (dst, src) in data.szTip.iter_mut().zip("Волна Expensive".encode_utf16()) {
            *dst = src;
        }
    }
    Shell_NotifyIconW(operation, &data) != 0
}

fn foreground(active: bool) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = crate::UI.get().and_then(|w| w.upgrade()) {
            ui.set_foreground_active(active);
            crate::profile::update_foreground(active);
        }
    });
}

unsafe fn restore(hwnd: HWND) {
    ShowWindow(hwnd, SW_RESTORE);
    SetForegroundWindow(hwnd);
    notify(hwnd, NIM_DELETE);
    foreground(true);
}

unsafe fn menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() { return; }
    AppendMenuW(menu, MF_STRING, 1, windows_sys::w!("Открыть Волну"));
    AppendMenuW(menu, MF_STRING, 2, windows_sys::w!("Выход"));
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null());
    DestroyMenu(menu);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    match id {
        1 => restore(hwnd),
        2 => { PostMessageW(hwnd, WM_CLOSE, 0, 0); }
        _ => {}
    }
}

unsafe extern "system" fn events(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM,
                               id: usize, taskbar: usize) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            dispatch_hotkey(wp as i32);
            return 0;
        }
        WM_APPCOMMAND => {
            let cmd = ((lp as usize >> 16) & 0x0fff) as u32;
            if matches!(cmd, APPCOMMAND_MEDIA_NEXTTRACK | APPCOMMAND_MEDIA_PREVIOUSTRACK | APPCOMMAND_MEDIA_PLAY_PAUSE) {
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = crate::UI.get().and_then(|w| w.upgrade()) {
                        let now = app.global::<crate::Now>();
                        if app.get_logged_in() {
                            match cmd {
                                APPCOMMAND_MEDIA_NEXTTRACK => now.invoke_next(),
                                APPCOMMAND_MEDIA_PREVIOUSTRACK => now.invoke_prev(),
                                _ => now.invoke_play_pause(),
                            }
                        }
                    }
                });
                return 1;
            }
        }
        WM_SIZE if wp == SIZE_MINIMIZED as usize => {
            // Complete the native minimize transition before hiding the window.
            PostMessageW(hwnd, MINIMIZED, 0, 0);
        }
        MINIMIZED => {
            if IsIconic(hwnd) != 0 && IsWindowVisible(hwnd) != 0 && notify(hwnd, NIM_ADD) {
                ShowWindow(hwnd, SW_HIDE);
                foreground(false);
            }
            return 0;
        }
        TRAY if wp == ICON as usize => {
            match lp as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_SELECT | NIN_KEYSELECT => restore(hwnd),
                WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
                _ => {}
            }
            return 0;
        }
        WM_NCDESTROY => {
            unregister_hotkeys(hwnd);
            notify(hwnd, NIM_DELETE);
            RemoveWindowSubclass(hwnd, Some(events), id);
        }
        _ if taskbar != 0 && msg as usize == taskbar => {
            if IsIconic(hwnd) != 0 && IsWindowVisible(hwnd) == 0 && !notify(hwnd, NIM_ADD) {
                restore(hwnd);
            }
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}
