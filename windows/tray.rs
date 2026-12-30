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

use std::sync::{
    mpsc::{self, Sender, SyncSender},
    OnceLock,
};

const HK_PREV: i32 = 1;
const HK_NEXT: i32 = 2;
const HK_PLAY: i32 = 3;
const HK_MEDIA_PREV: i32 = 4;
const HK_MEDIA_NEXT: i32 = 5;
const HK_MEDIA_PLAY: i32 = 6;

enum HotkeyCmd {
    Apply(String, String, String, SyncSender<[bool; 3]>),
}

static HOTKEY_TX: OnceLock<Sender<HotkeyCmd>> = OnceLock::new();

/// Parses strings like `"Ctrl+Alt+Left"`, `"Ctrl+Shift+N"`, `"Alt+F9"`, `"MediaPlay"`.
pub fn parse_hotkey(raw: &str) -> Option<(u32, u32)> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let mut mods: u32 = MOD_NOREPEAT;
    let mut vk: Option<u32> = None;
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        let low = part.to_ascii_lowercase();
        match low.as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "meta" | "super" => mods |= MOD_WIN,
            "left" | "leftarrow" | "←" | "влево" => vk = Some(VK_LEFT as u32),
            "right" | "rightarrow" | "→" | "вправо" => vk = Some(VK_RIGHT as u32),
            "up" | "uparrow" | "↑" | "вверх" => vk = Some(VK_UP as u32),
            "down" | "downarrow" | "↓" | "вниз" => vk = Some(VK_DOWN as u32),
            "space" | "spacebar" | "пробел" => vk = Some(VK_SPACE as u32),
            "enter" | "return" => vk = Some(VK_RETURN as u32),
            "home" => vk = Some(VK_HOME as u32),
            "end" => vk = Some(VK_END as u32),
            "pgup" | "pageup" => vk = Some(VK_PRIOR as u32),
            "pgdn" | "pagedown" => vk = Some(VK_NEXT as u32),
            "ins" | "insert" => vk = Some(VK_INSERT as u32),
            "del" | "delete" => vk = Some(VK_DELETE as u32),
            "mediaprev" | "prev" => vk = Some(VK_MEDIA_PREV_TRACK as u32),
            "medianext" | "next" => vk = Some(VK_MEDIA_NEXT_TRACK as u32),
            "mediaplay" | "playpause" => vk = Some(VK_MEDIA_PLAY_PAUSE as u32),
            s if s.starts_with("numpad") && s.len() == 7 => {
                let d = s.as_bytes()[6];
                if d.is_ascii_digit() {
                    vk = Some(VK_NUMPAD0 as u32 + (d - b'0') as u32);
                } else {
                    return None;
                }
            }
            s if s.starts_with('f') && s.len() <= 3 => {
                let n = s[1..].parse::<u32>().ok()?;
                if (1..=24).contains(&n) {
                    vk = Some(VK_F1 as u32 + (n - 1));
                } else {
                    return None;
                }
            }
            s if s.len() == 1 => {
                let ch = s.as_bytes()[0];
                if ch.is_ascii_alphanumeric() {
                    vk = Some(ch.to_ascii_uppercase() as u32);
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some((mods, vk?))
}

unsafe fn register_user_hotkeys(prev: &str, next: &str, play: &str) -> [bool; 3] {
    let mut ok = [false; 3];
    for (i, (id, spec)) in [(HK_PREV, prev), (HK_NEXT, next), (HK_PLAY, play)].into_iter().enumerate() {
        let _ = UnregisterHotKey(null_mut(), id);
        if let Some((mods, vk)) = parse_hotkey(spec) {
            let res = RegisterHotKey(null_mut(), id, mods, vk);
            ok[i] = res != 0;
            if res == 0 {
                let err = windows_sys::Win32::Foundation::GetLastError();
                yamusic_core::config::log(format!("hotkey: RegisterHotKey id={id} spec='{spec}' failed err={err}"));
            } else {
                yamusic_core::config::log(format!("hotkey: registered id={id} spec='{spec}' (thread)"));
            }
        } else {
            yamusic_core::config::log(format!("hotkey: parse failed id={id} spec='{spec}'"));
        }
    }
    ok
}

fn ensure_hotkey_thread() -> &'static Sender<HotkeyCmd> {
    HOTKEY_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<HotkeyCmd>();
        std::thread::Builder::new()
            .name("volna-hotkeys".into())
            .spawn(move || unsafe {
                let [prev, next, play] = crate::storage::get_hotkeys();
                let _ = register_user_hotkeys(&prev, &next, &play);
                for (id, vk) in [
                    (HK_MEDIA_PREV, VK_MEDIA_PREV_TRACK as u32),
                    (HK_MEDIA_NEXT, VK_MEDIA_NEXT_TRACK as u32),
                    (HK_MEDIA_PLAY, VK_MEDIA_PLAY_PAUSE as u32),
                ] {
                    let _ = UnregisterHotKey(null_mut(), id);
                    if RegisterHotKey(null_mut(), id, MOD_NOREPEAT, vk) == 0 {
                        let err = windows_sys::Win32::Foundation::GetLastError();
                        yamusic_core::config::log(format!("hotkey: media id={id} vk={vk:#x} failed err={err}"));
                    }
                }
                let mut msg = MSG::default();
                loop {
                    while let Ok(cmd) = rx.try_recv() {
                        match cmd {
                            HotkeyCmd::Apply(p, n, pl, reply) => {
                                let res = register_user_hotkeys(&p, &n, &pl);
                                let _ = reply.send(res);
                            }
                        }
                    }
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if msg.message == WM_HOTKEY {
                            dispatch_hotkey(msg.wParam as i32);
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            })
            .expect("spawn volna-hotkeys thread");
        tx
    })
}

pub fn apply_hotkeys(prev: &str, next: &str, play: &str) -> [bool; 3] {
    let tx = ensure_hotkey_thread();
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    if tx.send(HotkeyCmd::Apply(prev.to_string(), next.to_string(), play.to_string(), reply_tx)).is_err() {
        return [false; 3];
    }
    reply_rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or([false; 3])
}

#[cfg(test)]
mod hotkey_tests {
    use super::*;
    #[test]
    fn parses_custom_global_hotkey_combos() {
        let (m, k) = parse_hotkey("Ctrl+Alt+Left").unwrap();
        assert_eq!(m, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT);
        assert_eq!(k, VK_LEFT as u32);
        let (m, k) = parse_hotkey("ctrl + shift + f9").unwrap();
        assert_eq!(m, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT);
        assert_eq!(k, VK_F9 as u32);
        let (m, k) = parse_hotkey("Alt+N").unwrap();
        assert_eq!(m, MOD_ALT | MOD_NOREPEAT);
        assert_eq!(k, b'N' as u32);
        assert!(parse_hotkey("").is_none());
        assert!(parse_hotkey("Ctrl+UnknownKey").is_none());
    }
}

fn dispatch_hotkey(id: i32) {
    yamusic_core::config::log(format!("hotkey: fired id={id}"));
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
    // Dedicated hotkey thread starts immediately without waiting for winit's HWND.
    let _ = ensure_hotkey_thread();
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
        if SetWindowSubclass(hwnd, Some(events), ICON as usize, taskbar as usize) == 0 {
            yamusic_core::config::log("hotkey: SetWindowSubclass failed");
            return false;
        }
        yamusic_core::config::log(format!("tray: attached hwnd={hwnd:?}"));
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
