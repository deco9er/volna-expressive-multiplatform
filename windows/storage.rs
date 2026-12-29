use std::fs;
use yamusic_core::config::dir;

fn save(name: &str, value: &str) -> bool {
    fs::create_dir_all(dir()).is_ok() && fs::write(dir().join(name), value).is_ok()
}
pub fn get_theme() -> i32 {
    fs::read_to_string(dir().join("theme")).ok().and_then(|v| v.parse().ok())
        .filter(|v| (0..=14).contains(v)).unwrap_or(14)
}
pub fn set_theme(value: i32) -> bool {
    (0..=14).contains(&value) && save("theme", &value.to_string())
}
pub fn get_particle_background() -> bool {
    fs::read_to_string(dir().join("motion")).as_deref().map_or(true, |v| v != "0")
}
pub fn set_particle_background(value: bool) -> bool {
    save("motion", if value { "1" } else { "0" })
}

pub fn get_volume() -> f32 {
    fs::read_to_string(dir().join("volume")).ok().and_then(|v| v.parse::<f32>().ok())
        .filter(|v| (0.0..=1.0).contains(v)).unwrap_or(1.0)
}
pub fn set_volume(value: f32) {
    save("volume", &value.to_string());
}

pub const DEFAULT_HOTKEYS: [&str; 3] = ["Ctrl+Alt+Left", "Ctrl+Alt+Right", "Ctrl+Alt+Space"];

pub fn get_hotkeys() -> [String; 3] {
    if let Ok(raw) = fs::read_to_string(dir().join("hotkeys")) {
        let parts: Vec<String> = raw.lines().take(3).map(|s| s.trim().to_string()).collect();
        if parts.len() == 3 {
            return [parts[0].clone(), parts[1].clone(), parts[2].clone()];
        }
    }
    DEFAULT_HOTKEYS.map(String::from)
}

pub fn set_hotkeys(prev: &str, next: &str, play: &str) -> bool {
    save("hotkeys", &format!("{}\n{}\n{}", prev.trim(), next.trim(), play.trim()))
}
