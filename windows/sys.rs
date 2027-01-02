use std::{path::{Path, PathBuf}, ptr::{null, null_mut}};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use slint::ComponentHandle;
use windows_sys::Win32::{
    Foundation::LocalFree, Security::Cryptography::*,
    System::{DataExchange::*, Memory::*, Power::*}, UI::Shell::ShellExecuteW,
};
use yamusic_core::config::{self, Secrets};

pub fn init() {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        .expect("LOCALAPPDATA").join("VolnaExpressive");
    config::init(base.clone(), base.join("Cache"), Secrets {
        seal: |_,token| protect(token.as_bytes(), true).map(|d|STANDARD.encode(d)),
        open: |data| String::from_utf8(protect(&STANDARD.decode(data).ok()?, false)?).ok(),
        forget: |_| {},
    });
}

// The encrypted blob is stored directly in Config and scoped to this Windows user.
fn protect(data:&[u8], seal:bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData:data.len().try_into().ok()?, pbData:data.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if seal {
            CryptProtectData(&input,null(),null(),null(),null(),CRYPTPROTECT_UI_FORBIDDEN,&mut output)
        } else {
            CryptUnprotectData(&input,null_mut(),null(),null(),null(),CRYPTPROTECT_UI_FORBIDDEN,&mut output)
        };
        if ok == 0 || output.pbData.is_null() { return None; }
        let bytes = std::slice::from_raw_parts(output.pbData,output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Some(bytes)
    }
}
pub fn open_url(url:&str) {
    let Some(url) = yamusic_core::api::client::browser_url(url) else {return};
    let text:Vec<u16>=url.encode_utf16().chain([0]).collect();
    unsafe { ShellExecuteW(null_mut(),windows_sys::w!("open"),text.as_ptr(),null(),null(),1); }
}
fn copy(text:&str) -> bool {
    let wide:Vec<u16>=text.encode_utf16().chain([0]).collect();
    unsafe {
        let block=GlobalAlloc(GMEM_MOVEABLE,wide.len()*2);
        if block.is_null() {return false;}
        let dst=GlobalLock(block);
        if dst.is_null() {windows_sys::Win32::Foundation::GlobalFree(block);return false;}
        std::ptr::copy_nonoverlapping(wide.as_ptr(),dst.cast(),wide.len());
        GlobalUnlock(block);
        let mut ok=false;
        if OpenClipboard(windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow())!=0 {
            ok=EmptyClipboard()!=0 && !SetClipboardData(13,block).is_null();
            CloseClipboard();
        }
        if !ok { windows_sys::Win32::Foundation::GlobalFree(block); }
        ok
    }
}
pub fn copy_device_code(code:&str)->bool {
    !code.is_empty() && code.len()<=64 && code.is_ascii() && copy(code)
}
pub fn share(text:&str) {
    crate::toast(if copy(text) { "Ссылка скопирована" } else { "Не удалось скопировать ссылку" });
}
pub fn background_task() {
    if let Some(ui)=crate::UI.get().and_then(|w|w.upgrade()) {ui.window().set_minimized(true);}
}
pub fn set_keep_screen_on(keep:bool)->bool {
    unsafe {SetThreadExecutionState(if keep {ES_CONTINUOUS | ES_DISPLAY_REQUIRED} else {ES_CONTINUOUS}) != 0}
}
pub fn music_dir()->Option<PathBuf>{std::env::var_os("USERPROFILE").map(|v|PathBuf::from(v).join("Music"))}
pub fn downloads_dir()->Option<PathBuf>{std::env::var_os("USERPROFILE").map(|v|PathBuf::from(v).join("Downloads"))}
pub fn cache_base()->PathBuf {config::cache_dir()}
pub fn storage_permission()->bool {music_dir().is_some_and(|p|std::fs::create_dir_all(p).is_ok())}
pub fn scan_file(_: &Path) {} // Explorer observes filesystem changes without a MediaStore scan.
