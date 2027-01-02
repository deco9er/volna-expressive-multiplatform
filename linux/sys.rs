use std::{io::Write, path::{Path, PathBuf}, process::{Command, Stdio}};
use slint::ComponentHandle;
use yamusic_core::config::{self, Secrets};

fn home() -> PathBuf { std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir) }

pub fn init() {
    let dir = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config"));
    let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".cache"));
    config::init(dir.join("volna-expensive"), cache.join("volna-expensive"), Secrets::noop());
}
pub fn open_url(url: &str) {
    if let Some(url) = yamusic_core::api::client::browser_url(url) {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}
pub fn background_task() {
    if let Some(ui) = crate::UI.get().and_then(|w| w.upgrade()) { ui.window().set_minimized(true); }
}
pub fn set_keep_screen_on(_: bool) -> bool { false }

pub fn music_dir() -> Option<PathBuf> {
    let output = Command::new("xdg-user-dir").arg("MUSIC").output().ok();
    output.filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok())
        .filter(|s| !s.trim().is_empty()).map(|s| PathBuf::from(s.trim())).or_else(|| Some(home().join("Music")))
}
pub fn downloads_dir() -> Option<PathBuf> {
    let output = Command::new("xdg-user-dir").arg("DOWNLOAD").output().ok();
    output.filter(|o| o.status.success()).and_then(|o| String::from_utf8(o.stdout).ok())
        .filter(|s| !s.trim().is_empty()).map(|s| PathBuf::from(s.trim())).or_else(|| Some(home().join("Downloads")))
}
pub fn cache_base() -> PathBuf { config::cache_dir() }
pub fn storage_permission() -> bool { music_dir().is_some_and(|p| std::fs::create_dir_all(p).is_ok()) }
pub fn scan_file(_: &Path) {}

fn copy(text: &str) -> bool {
    let commands: [(&str, &[&str]); 2] = [("wl-copy", &[]), ("xclip", &["-selection", "clipboard"])];
    for (name, args) in commands {
        if let Ok(mut child) = Command::new(name).args(args).stdin(Stdio::piped()).spawn() {
            if child.stdin.take().is_some_and(|mut input| input.write_all(text.as_bytes()).is_ok()) &&
                child.wait().is_ok_and(|status| status.success()) { return true; }
        }
    }
    false
}

pub fn copy_device_code(code: &str) -> bool { !code.is_empty() && code.len() <= 64 && code.is_ascii() && copy(code) }
pub fn share(text: &str) {
    crate::toast(if copy(text) { "Ссылка скопирована" } else { "Не удалось скопировать ссылку" });
}
